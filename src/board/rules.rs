//! Reglas de Isla Aventura, sin nada de 3D: el camino, las casillas, los obstáculos, la
//! erupción y el Inframundo. `Island` guarda la situación de todos y la misma lógica
//! sirve para el juego, las pruebas y las simulaciones.

use std::collections::VecDeque;

use crate::minigames::Outcome;

/// Casilla de la cima, donde espera el Guardián. La 0 es la salida.
pub const GOAL: usize = 73;
/// Muralla: hace falta un 4 o más para romperla.
pub const WALL: usize = 22;
/// Puente roto: hace falta un 3 o más para saltar.
pub const CLIFF: usize = 46;
/// Casillas de la gruta del Inframundo.
pub const UNDER_LEN: usize = 10;
/// Casilla de la isla a la que se vuelve desde la gruta.
pub const UNDER_EXIT: usize = 38;
/// Casilla de la gruta con la salida de emergencia.
pub const ESCAPE: usize = 6;
/// Turnos que dura una erupción en el clásico; en paralelo dura una ronda.
pub const ERUPTION_TURNS: u8 = 3;

/// Sitio del recorrido.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Place {
    /// De 0 a `GOAL`.
    Isle(usize),
    /// De 1 a `UNDER_LEN`.
    Under(usize),
}

impl Place {
    /// Avance equivalente en la isla, para comparar a todos entre sí.
    pub fn progress(self) -> usize {
        match self {
            Place::Isle(n) => n,
            Place::Under(k) => UNDER_EXIT + k - UNDER_LEN - 1,
        }
    }

    fn step(self, forward: bool) -> Place {
        match (self, forward) {
            (Place::Isle(n), true) => Place::Isle((n + 1).min(GOAL)),
            (Place::Isle(n), false) => Place::Isle(n.saturating_sub(1)),
            (Place::Under(UNDER_LEN), true) => Place::Isle(UNDER_EXIT),
            (Place::Under(k), true) => Place::Under(k + 1),
            (Place::Under(k), false) => Place::Under(k.max(2) - 1),
        }
    }

    pub fn label(self) -> String {
        match self {
            Place::Isle(0) => "Salida".into(),
            Place::Isle(GOAL) => "¡Cima!".into(),
            Place::Isle(n) => format!("{n} / {GOAL}"),
            Place::Under(k) => format!("Gruta {k} / {UNDER_LEN}"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Tile {
    Start,
    Normal,
    /// Lanza 4, 5 o 6 casillas hacia delante.
    Plus(u8),
    /// Cuatro hacia atrás, y encadena.
    Minus,
    Tornado,
    Ufo,
    Volcano,
    Skull,
    /// Estatua azul: de 16 a 18 hacia delante.
    Rocket,
    /// Estatua roja: de 16 a 18 hacia atrás.
    Totem,
    Dino,
    Wall,
    Cliff,
    /// Salida de emergencia de la gruta.
    Escape,
    Goal,
}

/// Casilla de un sitio, sin tener en cuenta la erupción.
pub fn tile(p: Place) -> Tile {
    match p {
        Place::Under(ESCAPE) => Tile::Escape,
        Place::Under(_) => Tile::Normal,
        Place::Isle(n) => match n {
            0 => Tile::Start,
            3 | 48 => Tile::Plus(4),
            10 | 35 => Tile::Plus(5),
            24 | 60 => Tile::Plus(6),
            12 | 16 | 28 | 32 | 45 | 53 | 57 | 64 | 70 => Tile::Minus,
            5 | 25 | 49 | 67 => Tile::Tornado,
            14 | 34 | 54 => Tile::Ufo,
            31 | 56 => Tile::Volcano,
            43 | 59 | 69 => Tile::Skull,
            26 | 50 => Tile::Rocket,
            41 | 65 => Tile::Totem,
            18 | 37 | 62 => Tile::Dino,
            WALL => Tile::Wall,
            CLIFF => Tile::Cliff,
            _ if n >= GOAL => Tile::Goal,
            _ => Tile::Normal,
        },
    }
}

/// Durante la erupción casi todas las casillas especiales se vuelven «-4».
pub fn erupted(t: Tile) -> Tile {
    match t {
        Tile::Plus(_) | Tile::Tornado | Tile::Ufo | Tile::Rocket | Tile::Totem | Tile::Dino => Tile::Minus,
        t => t,
    }
}

/// Dado extra que se gana en el minijuego.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Medal {
    #[default]
    None,
    /// De 1 a 6.
    Gold,
    /// De 1 a 3.
    Silver,
    /// De 1 a 2.
    Bronze,
}

impl Medal {
    pub fn for_place(place: usize) -> Self {
        match place {
            1 => Medal::Gold,
            2 => Medal::Silver,
            3 => Medal::Bronze,
            _ => Medal::None,
        }
    }

    pub fn faces(self) -> u8 {
        match self {
            Medal::None => 0,
            Medal::Gold => 6,
            Medal::Silver => 3,
            Medal::Bronze => 2,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Medal::None => "",
            Medal::Gold => "Dado de oro",
            Medal::Silver => "Dado de plata",
            Medal::Bronze => "Dado de bronce",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Roll {
    pub die: u8,
    /// Dado de premio; 0 si no hay.
    pub bonus: u8,
}

impl Roll {
    pub fn random(m: Medal) -> Self {
        let bonus = if m == Medal::None { 0 } else { rand::random_range(1..=m.faces()) };
        Self { die: rand::random_range(1..=6), bonus }
    }

    pub fn total(self) -> i32 {
        self.die as i32 + self.bonus as i32
    }

    /// Dos dados iguales dan otra tirada.
    pub fn doubles(self) -> bool {
        self.bonus == self.die
    }

    /// "4" o, con premio, "3 + 2 = 5".
    pub fn label(self) -> String {
        if self.bonus == 0 { self.die.to_string() } else { format!("{} + {} = {}", self.die, self.bonus, self.total()) }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Runner {
    pub place: Place,
    pub wall: bool,
    pub cliff: bool,
    /// Intentos fallidos contra el Guardián.
    pub tries: u8,
}

impl Default for Runner {
    fn default() -> Self {
        Self { place: Place::Isle(0), wall: false, cliff: false, tries: 0 }
    }
}

impl Runner {
    /// ¿Está ante un obstáculo que aún no ha superado?
    pub fn blocked(&self) -> bool {
        match self.place {
            Place::Isle(WALL) => !self.wall,
            Place::Isle(CLIFF) => !self.cliff,
            Place::Isle(GOAL) => true,
            _ => false,
        }
    }

    /// Mínimo que hace falta sacar en un obstáculo.
    pub fn need(&self, t: Tile) -> i32 {
        match t {
            Tile::Wall => 4,
            Tile::Cliff => 3,
            _ => (6 - self.tries as i32).max(1),
        }
    }

    /// Camina hasta `steps` casillas y se detiene ante el primer obstáculo sin superar.
    /// Devuelve las casillas pisadas; las que falten son pasos sobrantes.
    fn walk(&mut self, steps: i32) -> Vec<Place> {
        let mut path = Vec::new();
        for _ in 0..steps.abs() {
            let next = self.place.step(steps > 0);
            if next == self.place {
                break;
            }
            self.place = next;
            path.push(next);
            if steps > 0 && self.blocked() {
                break;
            }
        }
        path
    }
}

/// Cómo se desplaza una ficha.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    Walk,
    /// Impulso de muelle o cohete, saltando varias casillas.
    Launch,
    /// Arrastrado hacia atrás.
    Drag,
    /// Corriendo delante de un T-Rex.
    Flee,
    /// Por los aires en un tornado.
    Whirl,
    /// Caída al Inframundo.
    Fall,
    /// Teletransporte de los OVNI.
    Beam,
    /// Salto sobre el precipicio.
    Leap,
    /// Ascensor de la salida de emergencia.
    Rise,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Move {
    pub who: usize,
    pub path: Vec<Place>,
    pub style: Style,
}

/// Casilla por resolver.
#[derive(Clone, Debug, PartialEq)]
pub struct Landing {
    pub who: usize,
    pub tile: Tile,
    /// Rival elegido por el tornado o el OVNI.
    pub other: Option<usize>,
    /// Tirada del turno, si ya se ha usado para superar el obstáculo.
    pub rolled: Option<i32>,
    /// Mínimo necesario, en los obstáculos.
    pub need: i32,
    /// Pasos que quedaban al detenerse.
    left: i32,
    at: Place,
}

impl Landing {
    /// ¿Hay que lanzar un dado para resolverlo?
    pub fn wants_die(&self) -> bool {
        self.rolled.is_none()
            && match self.tile {
                Tile::Tornado => self.other.is_some(),
                Tile::Dino | Tile::Wall | Tile::Cliff | Tile::Goal => true,
                _ => false,
            }
    }
}

/// Lo que ha pasado al resolver una casilla.
#[derive(Clone, Debug, PartialEq)]
pub struct Report {
    pub who: usize,
    pub tile: Tile,
    pub other: Option<usize>,
    /// En los obstáculos, si se ha superado.
    pub success: bool,
    /// Casillas de avance o retroceso.
    pub steps: i32,
    pub moves: Vec<Move>,
}

#[derive(Clone, Debug, Default)]
pub struct Island {
    pub runners: Vec<Runner>,
    pub classic: bool,
    pub winner: Option<usize>,
    /// Turnos (o rondas) que le quedan a la erupción.
    pub eruption: u8,
    /// La erupción ha empezado en este mismo turno, que no cuenta.
    fresh: bool,
    queue: VecDeque<Landing>,
}

/// Azar: entero entre los dos extremos, incluidos.
pub type Luck<'a> = &'a mut dyn FnMut(i32, i32) -> i32;

pub fn random(lo: i32, hi: i32) -> i32 {
    rand::random_range(lo..=hi)
}

impl Island {
    pub fn new(n: usize, classic: bool) -> Self {
        Self { runners: vec![Runner::default(); n], classic, ..Default::default() }
    }

    /// Casilla tal y como está ahora, erupción incluida.
    pub fn tile(&self, p: Place) -> Tile {
        if self.eruption > 0 { erupted(tile(p)) } else { tile(p) }
    }

    /// Usa una tirada: avanza o, ante un obstáculo pendiente, intenta superarlo.
    pub fn play(&mut self, who: usize, total: i32) -> Option<Move> {
        let r = &self.runners[who];
        if r.blocked() {
            let tile = tile(r.place);
            let event = Landing { who, tile, other: None, rolled: Some(total), need: r.need(tile), left: total, at: r.place };
            self.queue.push_back(event);
            return None;
        }
        Some(self.shift(who, total, Style::Walk, false))
    }

    /// Mueve a alguien y apunta la casilla en la que cae.
    fn shift(&mut self, who: usize, steps: i32, style: Style, first: bool) -> Move {
        let path = self.runners[who].walk(steps);
        let left = (steps.abs() - path.len() as i32).max(0);
        let at = self.runners[who].place;
        let t = self.tile(at);
        // Al ir hacia atrás solo afectan las «-4», que encadenan.
        let counts = if steps > 0 { !matches!(t, Tile::Normal | Tile::Start) } else { t == Tile::Minus };
        let passed = matches!(t, Tile::Wall | Tile::Cliff) && !self.runners[who].blocked();
        if counts && !passed && !path.is_empty() {
            let event = Landing { who, tile: t, other: None, rolled: None, need: self.runners[who].need(t), left, at };
            if first { self.queue.push_front(event) } else { self.queue.push_back(event) }
        }
        Move { who, path, style }
    }

    /// Rivales a los que puede afectar un tornado o un OVNI.
    fn targets(&self, who: usize, t: Tile) -> Vec<usize> {
        let here = self.runners[who].place;
        (0..self.runners.len())
            .filter(|j| *j != who)
            .filter(|j| match self.runners[*j].place {
                Place::Isle(0) => t == Tile::Ufo && here != Place::Isle(0),
                p @ Place::Isle(_) => t == Tile::Tornado || p != here,
                Place::Under(_) => false,
            })
            .collect()
    }

    /// Siguiente casilla por resolver. Descarta las de quien ya no esté en ella y tiene
    /// en cuenta que la erupción puede haberla cambiado.
    pub fn next(&mut self, luck: Luck) -> Option<Landing> {
        if self.winner.is_some() {
            self.queue.clear();
        }
        while let Some(mut e) = self.queue.pop_front() {
            if self.runners[e.who].place != e.at {
                continue;
            }
            e.tile = self.tile(e.at);
            if matches!(e.tile, Tile::Tornado | Tile::Ufo) {
                let t = self.targets(e.who, e.tile);
                e.other = (!t.is_empty()).then(|| t[luck(0, t.len() as i32 - 1) as usize]);
            }
            return Some(e);
        }
        None
    }

    /// Aplica una casilla. `die` es el dado del evento (si lo pide) y `luck`, el azar.
    pub fn apply(&mut self, e: &Landing, die: i32, luck: Luck) -> Report {
        let who = e.who;
        let mut r = Report { who, tile: e.tile, other: e.other, success: true, steps: 0, moves: vec![] };
        let mut push = |w: &mut Self, steps: i32, style: Style| {
            r.steps = steps;
            r.moves.push(w.shift(who, steps, style, true));
        };
        match e.tile {
            Tile::Plus(n) => push(self, n as i32, Style::Launch),
            Tile::Minus => push(self, -4, Style::Drag),
            Tile::Rocket => push(self, luck(16, 18), Style::Launch),
            Tile::Totem => push(self, -luck(16, 18), Style::Drag),
            Tile::Dino => {
                // Dado especial: pterodáctilo de 1 a 3 y T-Rex de 4 a 6.
                if die <= 3 { push(self, 10, Style::Launch) } else { push(self, -luck(4, 9), Style::Flee) }
            }
            Tile::Tornado => {
                if let Some(j) = e.other {
                    r.steps = -die;
                    r.moves.push(self.shift(j, -die, Style::Whirl, true));
                }
            }
            Tile::Ufo => {
                if let Some(j) = e.other {
                    let (a, b) = (self.runners[who].place, self.runners[j].place);
                    self.runners[who].place = b;
                    self.runners[j].place = a;
                    for (who, to) in [(who, b), (j, a)] {
                        r.moves.push(Move { who, path: vec![to], style: Style::Beam });
                    }
                }
            }
            Tile::Volcano => {
                self.eruption = if self.classic { ERUPTION_TURNS } else { 1 };
                self.fresh = true;
            }
            Tile::Skull => {
                self.runners[who].place = Place::Under(1);
                r.moves.push(Move { who, path: vec![Place::Under(1)], style: Style::Fall });
            }
            Tile::Escape => {
                self.runners[who].place = Place::Isle(UNDER_EXIT);
                r.moves.push(Move { who, path: vec![Place::Isle(UNDER_EXIT)], style: Style::Rise });
            }
            Tile::Wall | Tile::Cliff | Tile::Goal => {
                let value = e.rolled.unwrap_or(die);
                r.steps = value;
                r.success = value >= e.need;
                let me = &mut self.runners[who];
                match (e.tile, r.success) {
                    (Tile::Goal, true) => self.winner = Some(who),
                    (Tile::Goal, false) => me.tries += 1,
                    (Tile::Cliff, false) => {
                        me.place = Place::Under(1);
                        r.moves.push(Move { who, path: vec![Place::Under(1)], style: Style::Fall });
                    }
                    (_, false) => {}
                    (t, true) => {
                        if t == Tile::Wall { me.wall = true } else { me.cliff = true }
                        // Sigue con los pasos que le quedaban; como poco, uno.
                        let style = if t == Tile::Wall { Style::Walk } else { Style::Leap };
                        r.moves.push(self.shift(who, e.left.max(1), style, true));
                    }
                }
            }
            Tile::Start | Tile::Normal => {}
        }
        r
    }

    /// Fin de un turno (clásico) o de una ronda (paralelo). Devuelve si se apaga el volcán.
    pub fn end_turn(&mut self) -> bool {
        if self.fresh {
            self.fresh = false;
            return false;
        }
        let was = self.eruption;
        self.eruption = was.saturating_sub(1);
        was > 0 && self.eruption == 0
    }

    /// Clasificación: quien ha ganado, y luego el más avanzado. A igualdad, manda el
    /// orden de juego del último minijuego.
    pub fn standings(&self, order: &[usize]) -> Vec<usize> {
        let mut v = order.to_vec();
        v.sort_by_key(|i| (self.winner != Some(*i), std::cmp::Reverse(self.runners[*i].place.progress())));
        v
    }
}

/// Título de cada casilla en el cartel.
pub fn title(t: Tile) -> String {
    match t {
        Tile::Plus(n) => format!("¡+{n}!"),
        Tile::Minus => "¡-4!".into(),
        Tile::Tornado => "¡Tornado!".into(),
        Tile::Ufo => "¡OVNI!".into(),
        Tile::Volcano => "¡Erupción!".into(),
        Tile::Skull => "¡Calavera!".into(),
        Tile::Rocket => "¡Estatua azul!".into(),
        Tile::Totem => "¡Estatua maldita!".into(),
        Tile::Dino => "¡Dinosaurio!".into(),
        Tile::Wall => "¡Muralla!".into(),
        Tile::Cliff => "¡Puente roto!".into(),
        Tile::Escape => "¡Salida de emergencia!".into(),
        Tile::Goal => "¡El Guardián!".into(),
        Tile::Start | Tile::Normal => String::new(),
    }
}

fn plural(n: i32) -> String {
    if n.abs() == 1 { "1 casilla".into() } else { format!("{} casillas", n.abs()) }
}

/// Lo que se anuncia al caer, antes de saber cómo acaba. En segunda persona.
pub fn intro(e: &Landing, name: &dyn Fn(usize) -> String) -> String {
    let other = e.other.map(name);
    match (e.tile, other) {
        (Tile::Tornado, Some(o)) => format!("El tornado va a por {o}. ¡Tira para ver cuánto retrocede!"),
        (Tile::Dino, _) => "Tira el dado: ¿pterodáctilo o T-Rex?".into(),
        (Tile::Wall, _) => format!("Necesitas un {} o más para romperla", e.need),
        (Tile::Cliff, _) => format!("Necesitas un {} o más para saltar. ¡Si no, al Inframundo!", e.need),
        (Tile::Goal, _) if e.need <= 1 => "El Guardián está agotado: ¡cualquier tirada lo vence!".into(),
        (Tile::Goal, _) => format!("Necesitas un {} o más para vencerlo", e.need),
        (Tile::Plus(n), _) => format!("¡El muelle te lanza {n} casillas!"),
        (Tile::Minus, _) => "¡Resbalas hacia atrás!".into(),
        (Tile::Rocket, _) => "La estatua enciende los motores…".into(),
        (Tile::Totem, _) => "La estatua abre los ojos…".into(),
        (Tile::Ufo, Some(o)) => format!("Los marcianos buscan a {o}…"),
        (Tile::Volcano, _) => "¡El volcán despierta!".into(),
        (Tile::Skull, _) => "El suelo se abre bajo tus pies…".into(),
        (Tile::Escape, _) => "¡Has encontrado un atajo!".into(),
        _ => "Aquí no hay nadie más…".into(),
    }
}

/// Qué ha pasado, contado a quien ha caído en la casilla.
pub fn outcome(r: &Report, name: &dyn Fn(usize) -> String) -> String {
    let other = r.other.map(name);
    match (r.tile, other) {
        (Tile::Plus(_), _) => format!("Sales disparado {} hacia delante", plural(r.steps)),
        (Tile::Minus, _) => "Retrocedes 4 casillas. ¡Cuidado, que encadena!".into(),
        (Tile::Rocket, _) => format!("¡La estatua te lanza {} hacia delante!", plural(r.steps)),
        (Tile::Totem, _) => format!("La estatua te manda {} hacia atrás", plural(r.steps)),
        (Tile::Dino, _) if r.steps > 0 => format!("¡Un pterodáctilo te lleva {} volando!", plural(r.steps)),
        (Tile::Dino, _) => format!("¡Un T-Rex te persigue {} hacia atrás!", plural(r.steps)),
        (Tile::Tornado, Some(o)) => format!("{o} retrocede {}", plural(r.steps)),
        (Tile::Tornado, None) => "No hay nadie a quien llevarse. ¡Qué suerte tienen!".into(),
        (Tile::Ufo, Some(o)) => format!("Intercambias posición con {o}"),
        (Tile::Ufo, None) => "Los marcianos no encuentran a nadie y se van".into(),
        (Tile::Volcano, _) => "Casi todas las casillas especiales pasan a ser «-4»".into(),
        (Tile::Skull, _) => "Caes de cabeza al Inframundo".into(),
        (Tile::Escape, _) => format!("¡Vuelves directo a la isla, a la casilla {UNDER_EXIT}!"),
        (Tile::Wall, _) if r.success => format!("¡Un {}! La muralla salta en pedazos", r.steps),
        (Tile::Wall, _) => format!("Un {}… La muralla aguanta. Te quedas aquí", r.steps),
        (Tile::Cliff, _) if r.success => format!("¡Un {}! Menudo salto", r.steps),
        (Tile::Cliff, _) => format!("Un {}… ¡Te caes al Inframundo!", r.steps),
        (Tile::Goal, _) if r.success => format!("¡Un {}! Has vencido al Guardián", r.steps),
        (Tile::Goal, _) => format!("Un {}… El Guardián resiste, pero se cansa", r.steps),
        (Tile::Start | Tile::Normal, _) => String::new(),
    }
}

/// Lo que ve en su móvil el rival afectado.
pub fn victim(r: &Report, name: &dyn Fn(usize) -> String) -> String {
    match r.tile {
        Tile::Tornado => format!("El tornado de {} te hace retroceder {}", name(r.who), plural(r.steps)),
        _ => format!("{} intercambia su posición contigo", name(r.who)),
    }
}

/// Orden de juego tras un minijuego; los empates conservan el orden anterior.
pub fn turn_order(outcomes: &[Outcome], previous: &[usize]) -> Vec<usize> {
    let mut v = previous.to_vec();
    v.sort_by_key(|i| outcomes[*i].place);
    v
}

#[cfg(test)]
mod tests {
    use super::Place::*;
    use super::*;

    fn world(places: &[Place]) -> Island {
        let mut w = Island::new(places.len(), true);
        for (r, p) in w.runners.iter_mut().zip(places) {
            r.place = *p;
        }
        w
    }

    /// Azar siempre mínimo.
    fn low(lo: i32, _: i32) -> i32 {
        lo
    }

    /// Resuelve la cola entera con ese dado y devuelve las casillas aplicadas.
    fn settle(w: &mut Island, die: i32) -> Vec<Report> {
        let mut v = Vec::new();
        while let Some(e) = w.next(&mut low) {
            v.push(w.apply(&e, die, &mut low));
            assert!(v.len() < 30, "la cadena no termina");
        }
        v
    }

    fn put(w: &mut Island, who: usize, at: usize) {
        // Se coloca justo antes y avanza una para caer en la casilla.
        w.runners[who] = Runner { place: Isle(at - 1), wall: at > WALL, cliff: at > CLIFF, tries: 0 };
        assert!(w.play(who, 1).is_some());
    }

    #[test]
    fn path_has_every_kind_of_tile() {
        let count = |t: fn(Tile) -> bool| (0..=GOAL).filter(|i| t(tile(Isle(*i)))).count();
        assert_eq!(count(|t| t == Tile::Volcano), 2, "exactamente dos volcanes");
        assert_eq!(tile(Isle(GOAL)), Tile::Goal);
        for t in [Tile::Plus(4), Tile::Plus(5), Tile::Plus(6), Tile::Minus, Tile::Tornado, Tile::Ufo, Tile::Skull, Tile::Rocket, Tile::Totem, Tile::Dino, Tile::Wall, Tile::Cliff] {
            assert!((1..GOAL).any(|i| tile(Isle(i)) == t), "{t:?}");
        }
        assert_eq!((1..=UNDER_LEN).filter(|k| tile(Under(*k)) == Tile::Escape).count(), 1);
        assert!(count(|t| t == Tile::Normal) > 30, "también hay que poder descansar");
    }

    #[test]
    fn plus_tiles_launch_forward() {
        for (at, n) in [(3, 4), (48, 4), (10, 5), (35, 5), (24, 6), (60, 6)] {
            let mut w = world(&[Isle(0)]);
            put(&mut w, 0, at);
            let r = settle(&mut w, 1);
            assert_eq!(r[0].moves[0].style, Style::Launch);
            assert_eq!(w.runners[0].place, Isle(at + n), "desde {at}");
        }
    }

    #[test]
    fn minus_four_chains_backwards() {
        let mut w = world(&[Isle(0)]);
        put(&mut w, 0, 16);
        let r = settle(&mut w, 1);
        // 16 → 12 (otra -4) → 8.
        assert_eq!(r.len(), 2);
        assert_eq!(w.runners[0].place, Isle(8));
    }

    #[test]
    fn retreating_only_minds_the_minus_tiles() {
        // La -4 de la 28 deja en la 24 (+6): al ir hacia atrás no hace nada.
        let mut w = world(&[Isle(0)]);
        put(&mut w, 0, 28);
        assert_eq!(settle(&mut w, 1).len(), 1);
        assert_eq!(w.runners[0].place, Isle(24));
    }

    #[test]
    fn volcano_turns_specials_into_chained_minus_four() {
        let mut w = world(&[Isle(0), Isle(0)]);
        put(&mut w, 0, 31);
        let r = settle(&mut w, 1);
        assert_eq!((r[0].tile, w.eruption), (Tile::Volcano, 3));
        assert_eq!(w.runners[0].place, Isle(31));
        for t in [Tile::Plus(4), Tile::Tornado, Tile::Ufo, Tile::Rocket, Tile::Totem, Tile::Dino, Tile::Minus] {
            assert_eq!(erupted(t), Tile::Minus);
        }
        for t in [Tile::Wall, Tile::Cliff, Tile::Goal, Tile::Skull, Tile::Volcano, Tile::Escape, Tile::Normal] {
            assert_eq!(erupted(t), t);
        }
        // 50 era la estatua azul: ahora 50 → 46 (ya superado, sin efecto).
        put(&mut w, 1, 50);
        assert!(settle(&mut w, 1).iter().all(|r| r.tile == Tile::Minus));
        assert_eq!(w.runners[1].place, Isle(46));
        // 18 → 14 → 10 → 6: todas eran especiales y se encadenan.
        put(&mut w, 1, 18);
        assert_eq!(settle(&mut w, 1).len(), 3);
        assert_eq!(w.runners[1].place, Isle(6));
    }

    #[test]
    fn eruption_lasts_three_turns_or_one_round() {
        for (classic, turns) in [(true, 3), (false, 1)] {
            let mut w = Island::new(2, classic);
            put(&mut w, 0, 56);
            settle(&mut w, 1);
            // El turno en que estalla no cuenta.
            assert!(!w.end_turn());
            for k in 0..turns {
                assert_eq!(w.tile(Isle(3)), Tile::Minus, "turno {k}");
                assert_eq!(w.end_turn(), k + 1 == turns);
            }
            assert_eq!(w.tile(Isle(3)), Tile::Plus(4));
            assert!(!w.end_turn());
        }
    }

    #[test]
    fn wall_stops_everyone_and_needs_a_four() {
        let mut w = world(&[Isle(20)]);
        let m = w.play(0, 9).unwrap();
        assert_eq!(m.path, [Isle(21), Isle(22)]);
        let r = settle(&mut w, 3);
        assert!(!r[0].success);
        assert_eq!(w.runners[0].place, Isle(WALL));
        // En el turno siguiente vale la tirada entera, con premio incluido.
        assert!(w.play(0, 3).is_none());
        assert!(!settle(&mut w, 6)[0].success, "manda la tirada del turno, no el dado");
        assert!(w.play(0, 5).is_none());
        assert!(settle(&mut w, 1)[0].success);
        assert_eq!(w.runners[0].place, Isle(27));
        // Ya rota, no vuelve a detener.
        w.runners[0].place = Isle(20);
        w.play(0, 3);
        assert_eq!(w.runners[0].place, Isle(23));
    }

    #[test]
    fn breaking_the_wall_on_arrival_spends_the_remaining_steps() {
        for (steps, end) in [(8, 28), (2, 23)] {
            let mut w = world(&[Isle(20)]);
            w.play(0, steps);
            let e = w.next(&mut low).unwrap();
            assert!(e.wants_die() && e.need == 4);
            assert!(w.apply(&e, 4, &mut low).success);
            assert_eq!(w.runners[0].place, Isle(end));
        }
    }

    #[test]
    fn cliff_needs_a_three_or_drops_to_the_underworld() {
        for die in 1..=6 {
            let mut w = world(&[Isle(44)]);
            w.runners[0].wall = true;
            w.play(0, 6);
            let e = w.next(&mut low).unwrap();
            assert_eq!((e.tile, e.need), (Tile::Cliff, 3));
            let r = w.apply(&e, die, &mut low);
            assert_eq!(r.success, die >= 3);
            if die < 3 {
                assert_eq!(w.runners[0].place, Under(1));
                assert!(!w.runners[0].cliff, "tendrá que volver a saltar");
            } else {
                assert_eq!(w.runners[0].place, Isle(50));
            }
        }
    }

    #[test]
    fn skull_drops_and_the_cave_leads_back() {
        let mut w = world(&[Isle(0)]);
        put(&mut w, 0, 43);
        settle(&mut w, 1);
        assert_eq!(w.runners[0].place, Under(1));
        w.play(0, 4);
        assert!(settle(&mut w, 1).is_empty());
        assert_eq!(w.runners[0].place, Under(5));
        // Diez casillas y la undécima ya es la isla; los pasos continúan fuera.
        w.play(0, 7);
        assert_eq!(w.runners[0].place, Isle(UNDER_EXIT + 1));
        assert_eq!(Under(UNDER_LEN).progress(), UNDER_EXIT - 1);
    }

    #[test]
    fn escape_tile_returns_early() {
        let mut w = world(&[Under(1)]);
        w.play(0, 5);
        assert_eq!(settle(&mut w, 1)[0].tile, Tile::Escape);
        assert_eq!(w.runners[0].place, Isle(UNDER_EXIT));
    }

    #[test]
    fn tornado_blows_a_valid_rival_back() {
        let mut w = world(&[Isle(0), Isle(0), Under(4), Isle(20)]);
        put(&mut w, 0, 5);
        let e = w.next(&mut low).unwrap();
        assert_eq!(e.other, Some(3), "ni en la salida ni en la gruta");
        let r = w.apply(&e, 6, &mut low);
        assert_eq!((w.runners[3].place, w.runners[0].place), (Isle(14), Isle(5)));
        assert_eq!(r.moves[0].style, Style::Whirl);
        // Sin rivales posibles, no pasa nada.
        let mut w = world(&[Isle(0), Isle(0)]);
        put(&mut w, 0, 5);
        let e = w.next(&mut low).unwrap();
        assert!(!e.wants_die() && e.other.is_none());
        assert!(w.apply(&e, 6, &mut low).moves.is_empty());
    }

    #[test]
    fn tornado_victims_chain_too() {
        let mut w = world(&[Isle(0), Isle(19)]);
        put(&mut w, 0, 5);
        let r = settle(&mut w, 3);
        // 19 - 3 = 16 (-4) → 12 (-4) → 8.
        assert_eq!((r.len(), w.runners[1].place), (3, Isle(8)));
    }

    #[test]
    fn ufo_swaps_places_with_someone_on_the_island() {
        let mut w = world(&[Isle(0), Under(3), Isle(40)]);
        put(&mut w, 0, 14);
        let e = w.next(&mut low).unwrap();
        assert_eq!(e.other, Some(2));
        let r = w.apply(&e, 1, &mut low);
        assert_eq!((w.runners[0].place, w.runners[2].place), (Isle(40), Isle(14)));
        let names = |i: usize| ["Leo", "Teo", "Ana"][i].to_string();
        assert_eq!(format!("{} {}", title(r.tile), outcome(&r, &names)), "¡OVNI! Intercambias posición con Ana");
        assert_eq!(victim(&r, &names), "Leo intercambia su posición contigo");
        assert!(w.next(&mut low).is_none(), "el intercambio no activa más casillas");
    }

    #[test]
    fn statues_move_sixteen_to_eighteen() {
        for extra in 0..=2 {
            let mut luck = |lo: i32, _: i32| lo + extra;
            let mut w = world(&[Isle(0)]);
            w.runners[0].cliff = true;
            put(&mut w, 0, 50);
            let e = w.next(&mut luck).unwrap();
            w.apply(&e, 1, &mut luck);
            assert_eq!(w.runners[0].place, Isle(66 + extra as usize));
            put(&mut w, 0, 65);
            w.queue.retain(|e| e.tile == Tile::Totem);
            let e = w.next(&mut luck).unwrap();
            w.apply(&e, 1, &mut luck);
            assert_eq!(w.runners[0].place, Isle(49 - extra as usize));
        }
    }

    #[test]
    fn dinosaurs() {
        for die in 1..=6 {
            let mut w = world(&[Isle(0)]);
            w.runners[0].wall = true;
            put(&mut w, 0, 62);
            let e = w.next(&mut low).unwrap();
            assert!(e.wants_die());
            let r = w.apply(&e, die, &mut random);
            assert!(if die <= 3 { r.steps == 10 } else { (-9..=-4).contains(&r.steps) });
        }
    }

    #[test]
    fn guardian_gets_tired_with_each_attempt() {
        let mut w = world(&[Isle(70)]);
        w.runners[0].cliff = true;
        w.play(0, 12);
        assert_eq!(w.runners[0].place, Isle(GOAL));
        let mut need = 6;
        assert!(!settle(&mut w, need - 1)[0].success);
        while need > 2 {
            need -= 1;
            assert_eq!(w.runners[0].need(Tile::Goal), need);
            w.play(0, need - 1);
            settle(&mut w, 1);
            assert_eq!(w.winner, None);
        }
        // El premio del minijuego se suma a la tirada.
        w.play(0, Roll { die: 1, bonus: 3 }.total());
        settle(&mut w, 1);
        assert_eq!(w.winner, Some(0));
        assert_eq!(w.standings(&[1, 0][1..]), [0]);
    }

    #[test]
    fn medals_and_doubles() {
        let range = |m: Medal| {
            let v: Vec<Roll> = (0..2000).map(|_| Roll::random(m)).collect();
            (v.iter().map(|r| r.bonus).min().unwrap(), v.iter().map(|r| r.bonus).max().unwrap())
        };
        assert_eq!([1, 2, 3, 4].map(|p| range(Medal::for_place(p))), [(1, 6), (1, 3), (1, 2), (0, 0)]);
        assert!(Roll { die: 2, bonus: 2 }.doubles() && !Roll { die: 2, bonus: 1 }.doubles());
        assert!((0..200).all(|_| !Roll::random(Medal::None).doubles()));
        assert_eq!(Roll { die: 3, bonus: 2 }.label(), "3 + 2 = 5");
        assert_eq!(Roll { die: 4, bonus: 0 }.label(), "4");
    }

    #[test]
    fn order_and_standings_break_ties() {
        let o: Vec<Outcome> = [2, 1, 2, 4].map(|place| Outcome { place, detail: String::new() }).into();
        let order = turn_order(&o, &[3, 2, 1, 0]);
        assert_eq!(order, [1, 2, 0, 3]);
        let mut w = world(&[Isle(40), Under(10), Isle(40), Isle(12)]);
        assert_eq!(w.standings(&order), [2, 0, 1, 3]);
        w.winner = Some(3);
        assert_eq!(w.standings(&order)[0], 3);
    }

    /// Partidas simuladas completas: siempre acaban y duran un número sensato de rondas.
    #[test]
    fn games_finish_in_a_sensible_number_of_rounds() {
        let mut rounds = Vec::new();
        for g in 0..400 {
            let n = 2 + g % 7;
            let mut w = Island::new(n, n < 5);
            let mut round = 0;
            while w.winner.is_none() {
                round += 1;
                assert!(round < 120, "partida eterna");
                for i in 0..n {
                    let first = Roll::random(Medal::for_place(1 + (i + round) % n));
                    let again = first.doubles().then(|| Roll::random(Medal::None));
                    for r in std::iter::once(first).chain(again) {
                        w.play(i, r.total());
                        let mut chain = 0;
                        while let Some(e) = w.next(&mut random) {
                            w.apply(&e, random(1, 6), &mut random);
                            chain += 1;
                            assert!(chain < 40, "cadena sin fin");
                        }
                    }
                    if w.classic { w.end_turn(); }
                }
                if !w.classic { w.end_turn(); }
            }
            rounds.push(round);
        }
        rounds.sort();
        let (mid, long) = (rounds[200], rounds[380]);
        println!("rondas: mediana {mid}, percentil 95 {long}");
        assert!((8..=20).contains(&mid) && long <= 40, "mediana {mid}, percentil 95 {long}");
    }
}
