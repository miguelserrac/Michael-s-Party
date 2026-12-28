//! Reglas de Isla Aventura, sin nada de 3D: el camino, las casillas, los obstáculos, la
//! erupción y el Inframundo. `Island` guarda la situación de todos y la misma lógica
//! sirve para el juego, las pruebas y las simulaciones.

use std::collections::VecDeque;

use crate::minigames::Outcome;

/// Casilla de la cima, donde espera el Guardián. La 0 es la salida.
pub const GOAL: usize = 76;
/// Primer Muro: hace falta un 4 o más, y quien lo rompe lo rompe para todos.
pub const WALL: usize = 19;
/// Orilla del río: ¿barriles o cajas?
pub const RIVER: usize = 35;
/// Puente roto: hace falta un 3 o más para saltar.
pub const CLIFF: usize = 49;
/// Boca del Dragón: hace falta un 5 o más para pasar por delante.
pub const DRAGON: usize = 62;
/// Lo que rueda la bola del dragón cuesta abajo, y lo que se lleva a quien pilla.
pub const SLOPE: usize = 10;
/// Casillas de la gruta del Inframundo.
pub const UNDER_LEN: usize = 10;
/// Casilla de la isla a la que se vuelve desde la gruta.
pub const UNDER_EXIT: usize = 40;
/// Casilla de la gruta con la salida de emergencia.
pub const ESCAPE: usize = 6;
/// Lo que se avanza al ganar un «1 contra todos» y lo que se retrocede al perderlo.
pub const VERSUS: (i32, i32) = (6, -3);
/// Lo que avanza quien gana un duelo.
pub const DUEL: i32 = 5;
/// Las dos maneras de cruzar el río.
pub const BARRELS: i32 = 0;
pub const CRATES: i32 = 1;
/// Resultado de un reto, visto desde quien ha caído en la casilla. Ocupa el sitio del dado.
pub const LOST: i32 = 0;
pub const WON: i32 = 1;
pub const DRAW: i32 = 2;
/// Tiradas que dura una erupción, contando las de toda la partida.
pub const VOLCANO_ROLLS: u8 = 3;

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

    pub fn step(self, forward: bool) -> Place {
        match (self, forward) {
            (Place::Isle(n), true) => Place::Isle((n + 1).min(GOAL)),
            (Place::Isle(n), false) => Place::Isle(n.saturating_sub(1)),
            (Place::Under(UNDER_LEN), true) => Place::Isle(UNDER_EXIT),
            (Place::Under(k), true) => Place::Under(k + 1),
            (Place::Under(k), false) => Place::Under(k.max(2) - 1),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Tile {
    Start,
    Normal,
    /// Lanza 4, 5 o 6 casillas hacia delante.
    Plus(u8),
    /// Cuatro hacia atrás. Solo encadena con el volcán en erupción.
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
    /// Minijuego de uno contra todos.
    Versus,
    /// Duelo con el rival más cercano.
    Duel,
    Wall,
    /// Dos pasarelas flotantes: una aguanta y la otra se hunde.
    River,
    Cliff,
    /// La gran cabeza de piedra que escupe bolas cuesta abajo.
    Dragon,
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
            3 | 37 | 51 => Tile::Plus(4),
            10 | 47 | 64 => Tile::Plus(5),
            27 => Tile::Plus(6),
            8 | 14 | 22 | 29 | 34 | 42 | 57 | 61 | 67 | 74 => Tile::Minus,
            5 | 25 | 53 | 70 => Tile::Tornado,
            12 | 45 | 60 => Tile::Ufo,
            31 | 56 => Tile::Volcano,
            44 | 59 | 71 => Tile::Skull,
            23 => Tile::Rocket,
            68 => Tile::Totem,
            16 | 38 | 66 => Tile::Dino,
            21 | 43 | 65 => Tile::Versus,
            28 | 54 => Tile::Duel,
            WALL => Tile::Wall,
            RIVER => Tile::River,
            CLIFF => Tile::Cliff,
            DRAGON => Tile::Dragon,
            _ if n >= GOAL => Tile::Goal,
            _ => Tile::Normal,
        },
    }
}

/// Durante la erupción casi todas las casillas especiales se vuelven «-4».
pub fn erupted(t: Tile) -> Tile {
    match t {
        Tile::Plus(_) | Tile::Tornado | Tile::Ufo | Tile::Rocket | Tile::Totem | Tile::Dino | Tile::Versus | Tile::Duel => Tile::Minus,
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
    /// Obstáculos que ya ha superado: no vuelven a detenerle. El muro es cosa de todos y
    /// lo guarda `Island`.
    pub river: bool,
    pub cliff: bool,
    pub dragon: bool,
    /// Intentos fallidos contra el Guardián.
    pub tries: u8,
}

impl Default for Runner {
    fn default() -> Self {
        Self { place: Place::Isle(0), river: false, cliff: false, dragon: false, tries: 0 }
    }
}

impl Runner {
    /// Mínimo que hace falta sacar en un obstáculo.
    pub fn need(&self, t: Tile) -> i32 {
        match t {
            Tile::Wall => 4,
            Tile::Cliff => 3,
            Tile::Dragon => 5,
            Tile::River => 0,
            _ => (6 - self.tries as i32).max(1),
        }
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
    /// Cruza el río a saltos por una pasarela (`BARRELS` o `CRATES`) y sigue andando.
    Cross(i32),
    /// Chapuzón: esa pasarela se hunde y se llega a la otra orilla a nado.
    Splash(i32),
    /// Arrollado cuesta abajo por la bola del dragón.
    Bowl,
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
    /// Rival elegido por el tornado, el OVNI o el duelo.
    pub other: Option<usize>,
    /// Tirada del turno, si ya se ha usado para superar el obstáculo.
    pub rolled: Option<i32>,
    /// Mínimo necesario, en los obstáculos.
    pub need: i32,
    /// La tirada se hizo con el volcán en erupción: sus reglas valen hasta que se resuelva
    /// del todo, aunque entre medias se agote la cuenta.
    pub hot: bool,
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
                // Si otro ha roto el muro entre medias, se pasa sin más.
                Tile::Wall => self.need > 0,
                Tile::Dino | Tile::Cliff | Tile::Dragon | Tile::Goal => true,
                _ => false,
            }
    }

    /// ¿Hay que elegir entre barriles y cajas?
    pub fn wants_choice(&self) -> bool {
        self.tile == Tile::River
    }

    pub fn left(&self) -> i32 {
        self.left
    }

    /// ¿Se decide jugando un minijuego?
    pub fn wants_game(&self) -> bool {
        self.tile == Tile::Versus || self.tile == Tile::Duel && self.other.is_some()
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
    /// Resuelta con las reglas de la erupción.
    pub hot: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Island {
    pub runners: Vec<Runner>,
    pub winner: Option<usize>,
    /// Alguien ha roto el Primer Muro: ya no está para nadie.
    pub wall_broken: bool,
    /// Tiradas de avance que le quedan a la erupción, entre todos los jugadores.
    pub volcano_rolls_remaining: u8,
    /// El volcán sigue encendido. Tras la última tirada lo está hasta que se resuelven
    /// sus casillas; lo apaga `cool`.
    pub lit: bool,
    queue: VecDeque<Landing>,
}

/// Azar: entero entre los dos extremos, incluidos.
pub type Luck<'a> = &'a mut dyn FnMut(i32, i32) -> i32;

pub fn random(lo: i32, hi: i32) -> i32 {
    rand::random_range(lo..=hi)
}

impl Island {
    pub fn new(n: usize) -> Self {
        Self { runners: vec![Runner::default(); n], ..Default::default() }
    }

    /// Casilla tal y como está ahora, erupción incluida.
    pub fn tile(&self, p: Place) -> Tile {
        Self::tile_when(p, self.lit)
    }

    fn tile_when(p: Place, hot: bool) -> Tile {
        if hot { erupted(tile(p)) } else { tile(p) }
    }

    /// ¿Está ante un obstáculo que aún no ha superado?
    pub fn blocked(&self, who: usize) -> bool {
        let r = &self.runners[who];
        match r.place {
            Place::Isle(WALL) => !self.wall_broken,
            Place::Isle(RIVER) => !r.river,
            Place::Isle(CLIFF) => !r.cliff,
            Place::Isle(DRAGON) => !r.dragon,
            Place::Isle(GOAL) => true,
            _ => false,
        }
    }

    /// Mueve hasta `steps` casillas y se detiene ante el primer obstáculo sin superar, salvo
    /// si va volando. Devuelve las casillas pisadas; las que falten son pasos sobrantes.
    fn walk(&mut self, who: usize, steps: i32, flying: bool) -> Vec<Place> {
        let mut path = Vec::new();
        for _ in 0..steps.abs() {
            let here = self.runners[who].place;
            let next = here.step(steps > 0);
            if next == here {
                break;
            }
            self.runners[who].place = next;
            path.push(next);
            if steps > 0 && !flying && self.blocked(who) {
                break;
            }
        }
        path
    }

    /// Usa una tirada: avanza o, ante un obstáculo pendiente, intenta superarlo. Con el
    /// volcán en erupción gasta una de las tiradas que le quedan.
    pub fn play(&mut self, who: usize, total: i32) -> Option<Move> {
        let hot = self.volcano_rolls_remaining > 0;
        self.volcano_rolls_remaining = self.volcano_rolls_remaining.saturating_sub(1);
        if self.blocked(who) {
            let r = &self.runners[who];
            let tile = tile(r.place);
            let event = Landing { who, tile, other: None, rolled: Some(total), need: r.need(tile), hot, left: total, at: r.place };
            self.queue.push_back(event);
            return None;
        }
        Some(self.shift(who, total, Style::Walk, false, hot))
    }

    /// Mueve a alguien y apunta la casilla en la que cae.
    ///
    /// Solo se activa la casilla a la que se llega andando. Quien aterriza empujado por otra
    /// (estatua, muelle, «-4», tornado, dinosaurio, bola…) termina ahí, sea la que sea. La
    /// única excepción son las «-4» durante la erupción, que encadenan.
    fn shift(&mut self, who: usize, steps: i32, style: Style, first: bool, hot: bool) -> Move {
        // La estatua azul y el pterodáctilo pasan por encima de los obstáculos.
        let flying = style == Style::Launch && steps >= SLOPE as i32;
        let path = self.walk(who, steps, flying);
        let left = (steps.abs() - path.len() as i32).max(0);
        let at = self.runners[who].place;
        let t = Self::tile_when(at, hot);
        let on_foot = matches!(style, Style::Walk | Style::Leap | Style::Cross(_));
        let counts = if on_foot { !matches!(t, Tile::Normal | Tile::Start) } else { hot && t == Tile::Minus };
        let passed = match t {
            Tile::Wall | Tile::Cliff | Tile::Dragon => !self.blocked(who),
            // Al río solo se le hace frente si quedan pasos para cruzarlo.
            Tile::River => !self.blocked(who) || left == 0,
            _ => false,
        };
        if counts && !passed && !path.is_empty() {
            let event = Landing { who, tile: t, other: None, rolled: None, need: self.runners[who].need(t), hot, left, at };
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

    /// A quién se reta en un duelo: al más cercano y, a igual distancia, al que va delante.
    fn challenger(&self, who: usize) -> Option<usize> {
        let at = |j: usize| self.runners[j].place.progress() as i32;
        (0..self.runners.len()).filter(|j| *j != who).min_by_key(|j| ((at(*j) - at(who)).abs(), -at(*j)))
    }

    /// Avance ganado en un reto. Si el premio pilla ante un obstáculo, sirve para superarlo;
    /// ante el Guardián, lo cansa un poco.
    fn advance(&mut self, who: usize, steps: i32, hot: bool) -> Move {
        if self.blocked(who) {
            let r = &mut self.runners[who];
            match r.place {
                Place::Isle(WALL) => self.wall_broken = true,
                Place::Isle(RIVER) => r.river = true,
                Place::Isle(CLIFF) => r.cliff = true,
                Place::Isle(DRAGON) => r.dragon = true,
                _ => r.tries += 1,
            }
        }
        self.shift(who, steps, Style::Launch, true, hot)
    }

    /// Siguiente casilla por resolver. Descarta las de quien ya no esté en ella.
    pub fn next(&mut self, luck: Luck) -> Option<Landing> {
        if self.winner.is_some() {
            self.queue.clear();
        }
        while let Some(mut e) = self.queue.pop_front() {
            if self.runners[e.who].place != e.at {
                continue;
            }
            if e.tile == Tile::Wall && self.wall_broken {
                e.need = 0;
            }
            if matches!(e.tile, Tile::Tornado | Tile::Ufo) {
                let t = self.targets(e.who, e.tile);
                e.other = (!t.is_empty()).then(|| t[luck(0, t.len() as i32 - 1) as usize]);
            } else if e.tile == Tile::Duel {
                e.other = self.challenger(e.who);
            }
            return Some(e);
        }
        None
    }

    /// Aplica una casilla. `die` es el dado del evento (si lo pide) o el resultado del reto
    /// (`WON`, `LOST` o `DRAW`), y `luck`, el azar.
    pub fn apply(&mut self, e: &Landing, die: i32, luck: Luck) -> Report {
        let who = e.who;
        let mut r = Report { who, tile: e.tile, other: e.other, success: true, steps: 0, moves: vec![], hot: e.hot };
        let mut push = |w: &mut Self, steps: i32, style: Style| {
            r.steps = steps;
            r.moves.push(w.shift(who, steps, style, true, e.hot));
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
            Tile::Versus => {
                r.success = die == WON;
                if r.success {
                    r.steps = VERSUS.0;
                    r.moves.push(self.advance(who, VERSUS.0, e.hot));
                } else {
                    push(self, VERSUS.1, Style::Drag);
                }
            }
            Tile::Duel => {
                r.success = die == WON;
                if let Some(j) = e.other.filter(|_| die != DRAW) {
                    r.steps = DUEL;
                    r.moves.push(self.advance(if r.success { who } else { j }, DUEL, e.hot));
                }
            }
            Tile::Tornado => {
                if let Some(j) = e.other {
                    r.steps = -die;
                    r.moves.push(self.shift(j, -die, Style::Whirl, true, e.hot));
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
                self.volcano_rolls_remaining = VOLCANO_ROLLS;
                self.lit = true;
            }
            Tile::Skull => {
                self.runners[who].place = Place::Under(1);
                r.moves.push(Move { who, path: vec![Place::Under(1)], style: Style::Fall });
            }
            Tile::Escape => {
                self.runners[who].place = Place::Isle(UNDER_EXIT);
                r.moves.push(Move { who, path: vec![Place::Isle(UNDER_EXIT)], style: Style::Rise });
            }
            Tile::River => {
                // En cada intento aguanta una de las dos, al azar.
                r.success = die == luck(BARRELS, CRATES);
                if r.success {
                    self.runners[who].river = true;
                    r.steps = e.left.max(1);
                    r.moves.push(self.shift(who, r.steps, Style::Cross(die), true, e.hot));
                } else {
                    // A remojo: se llega a la otra orilla, pero los pasos se los lleva la corriente.
                    let shore = Place::Isle(RIVER + 1);
                    self.runners[who].place = shore;
                    r.moves.push(Move { who, path: vec![shore], style: Style::Splash(die) });
                }
            }
            Tile::Wall | Tile::Cliff | Tile::Dragon | Tile::Goal => {
                let value = e.rolled.unwrap_or(die);
                r.steps = value;
                r.success = value >= e.need;
                if e.tile == Tile::Dragon && !r.success {
                    // La bola arrolla a quien ha fallado y a todos los que suben por la cuesta.
                    r.steps = -(SLOPE as i32);
                    let hit = |p: Place| matches!(p, Place::Isle(k) if (DRAGON - SLOPE..=DRAGON).contains(&k));
                    let mut victims: Vec<usize> = (0..self.runners.len()).filter(|i| hit(self.runners[*i].place)).collect();
                    victims.sort_by_key(|i| (*i != who, std::cmp::Reverse(self.runners[*i].place.progress())));
                    for i in victims {
                        r.moves.push(self.shift(i, r.steps, Style::Bowl, true, false));
                    }
                    return r;
                }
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
                        // Sigue con los pasos que le quedaban; como poco, uno.
                        let mut left = e.left.max(1);
                        match t {
                            Tile::Wall => {
                                // Lo que sobra del golpe se suma a los pasos pendientes. Si se
                                // ha roto con la tirada del turno, sus pasos ya son esos.
                                if e.rolled.is_none() && e.need > 0 {
                                    left = (e.left + value - e.need).max(1);
                                }
                                self.wall_broken = true;
                            }
                            Tile::Cliff => me.cliff = true,
                            _ => me.dragon = true,
                        }
                        let style = if t == Tile::Cliff { Style::Leap } else { Style::Walk };
                        r.moves.push(self.shift(who, left, style, true, e.hot));
                    }
                }
            }
            Tile::Start | Tile::Normal => {}
        }
        r
    }

    /// Apaga el volcán si se han gastado sus tiradas y no queda ninguna de sus casillas
    /// por resolver. Devuelve si se acaba de apagar.
    pub fn cool(&mut self) -> bool {
        let runners = &self.runners;
        self.queue.retain(|e| runners[e.who].place == e.at);
        let out = self.lit && self.volcano_rolls_remaining == 0 && !self.queue.front().is_some_and(|e| e.hot);
        self.lit &= !out;
        out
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
        Tile::Plus(n) => format!("¡Salto de {n}!"),
        Tile::Minus => "¡4 atrás!".into(),
        Tile::Tornado => "¡Tornado!".into(),
        Tile::Ufo => "¡OVNI!".into(),
        Tile::Volcano => "¡Erupción!".into(),
        Tile::Skull => "¡Calavera!".into(),
        Tile::Rocket => "¡Tótem Azul!".into(),
        Tile::Totem => "¡Tótem Rojo!".into(),
        Tile::Dino => "¡Dinosaurio!".into(),
        Tile::Versus => "¡Contra todos!".into(),
        Tile::Duel => "¡Duelo!".into(),
        Tile::Wall => "¡El Primer Muro!".into(),
        Tile::River => "¡Cruza el río!".into(),
        Tile::Cliff => "¡Puente roto!".into(),
        Tile::Dragon => "¡Boca del Dragón!".into(),
        Tile::Escape => "¡Salida de emergencia!".into(),
        Tile::Goal => "¡El Guardián!".into(),
        Tile::Start | Tile::Normal => String::new(),
    }
}

/// Qué hace una casilla, para quien la toca en el minimapa del móvil.
pub fn describe(t: Tile) -> String {
    match t {
        Tile::Start => "Salida: aquí empieza la aventura".into(),
        Tile::Normal => "Casilla tranquila: no pasa nada".into(),
        Tile::Plus(n) => format!("Muelle: avanzas {n} casillas"),
        Tile::Minus => "Retrocedes 4 casillas. Con el volcán en erupción, encadena".into(),
        Tile::Tornado => "Tornado: un rival al azar tira y retrocede de 1 a 6".into(),
        Tile::Ufo => "OVNI: intercambias el sitio con un rival al azar".into(),
        Tile::Volcano => format!("Volcán: erupción de {VOLCANO_ROLLS} tiradas; casi todo pasa a ser «-4»"),
        Tile::Skull => "Calavera: caes al Inframundo".into(),
        Tile::Rocket => "Tótem Azul: avanzas de 16 a 18 casillas".into(),
        Tile::Totem => "Tótem Rojo: retrocedes de 16 a 18 casillas".into(),
        Tile::Dino => "Dinosaurio: el dado decide entre pterodáctilo (+10) y T-Rex (de -4 a -9)".into(),
        Tile::Versus => format!("Uno contra todos: si ganas avanzas {}; si pierdes, retrocedes {}", VERSUS.0, -VERSUS.1),
        Tile::Duel => format!("Duelo con el rival más cercano: quien gana avanza {DUEL}"),
        Tile::Wall => "Primer Muro: un 4 o más para romperlo. Quien lo rompe, lo rompe para todos".into(),
        Tile::River => "Río: elige barriles o cajas. Una pasarela aguanta y la otra se hunde".into(),
        Tile::Dragon => format!("Boca del Dragón: un 5 o más para pasar; si no, su bola se lleva {SLOPE} casillas atrás a toda la cuesta"),
        Tile::Cliff => "Puente roto: un 3 o más para saltar; si no, al Inframundo".into(),
        Tile::Escape => format!("Salida de emergencia: vuelves a la casilla {UNDER_EXIT}"),
        Tile::Goal => "El Guardián: un 6 o más para ganar. Se cansa con cada intento".into(),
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
        (Tile::Versus, _) => format!("Si ganas, avanzas {}; si pierdes, retrocedes {}", VERSUS.0, -VERSUS.1),
        (Tile::Duel, Some(o)) => format!("Retas a {o}: quien gane avanza {DUEL} casillas"),
        (Tile::Wall, _) if e.need == 0 => "El muro ya está roto: ¡vía libre!".into(),
        (Tile::Wall, _) => format!("Necesitas un {} o más para romperlo", e.need),
        (Tile::River, _) => "¿Barriles o cajas? Una pasarela aguanta y la otra se hunde".into(),
        (Tile::Dragon, _) => format!("Necesitas un {} o más. ¡Si no, el dragón suelta su bola!", e.need),
        (Tile::Cliff, _) => format!("Necesitas un {} o más para saltar. ¡Si no, al Inframundo!", e.need),
        (Tile::Goal, _) if e.need <= 1 => "El Guardián está agotado: ¡cualquier tirada lo vence!".into(),
        (Tile::Goal, _) => format!("Necesitas un {} o más para vencerlo", e.need),
        (Tile::Plus(n), _) => format!("¡El muelle te lanza {n} casillas!"),
        (Tile::Minus, _) => "¡Resbalas hacia atrás!".into(),
        (Tile::Rocket, _) => "El tótem enciende los motores…".into(),
        (Tile::Totem, _) => "El tótem abre los ojos…".into(),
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
        (Tile::Minus, _) => if r.hot { "Retrocedes 4 casillas. ¡Con el volcán, encadena!".into() } else { "Retrocedes 4 casillas".into() },
        (Tile::Rocket, _) => format!("¡El tótem te lanza {} hacia delante!", plural(r.steps)),
        (Tile::Totem, _) => format!("El tótem te manda {} hacia atrás", plural(r.steps)),
        (Tile::Dino, _) if r.steps > 0 => format!("¡Un pterodáctilo te lleva {} volando!", plural(r.steps)),
        (Tile::Dino, _) => format!("¡Un T-Rex te persigue {} hacia atrás!", plural(r.steps)),
        (Tile::Versus, _) if r.success => format!("¡Has podido con todos! Avanzas {}", plural(r.steps)),
        (Tile::Versus, _) => format!("Eran demasiados… Retrocedes {}", plural(r.steps)),
        (Tile::Duel, Some(o)) if r.steps == 0 => format!("{o} y tú empatáis: nadie se mueve"),
        (Tile::Duel, Some(o)) if r.success => format!("¡Ganas a {o}! Avanzas {}", plural(r.steps)),
        (Tile::Duel, Some(o)) => format!("{o} te gana el duelo y avanza {}", plural(r.steps)),
        (Tile::Duel, None) => "No hay nadie a quien retar".into(),
        (Tile::Tornado, Some(o)) => format!("{o} retrocede {}", plural(r.steps)),
        (Tile::Tornado, None) => "No hay nadie a quien llevarse. ¡Qué suerte tienen!".into(),
        (Tile::Ufo, Some(o)) => format!("Intercambias posición con {o}"),
        (Tile::Ufo, None) => "Los marcianos no encuentran a nadie y se van".into(),
        (Tile::Volcano, _) => format!("Durante {VOLCANO_ROLLS} tiradas, casi todas las especiales son «-4» y encadenan"),
        (Tile::Skull, _) => "Caes de cabeza al Inframundo".into(),
        (Tile::Escape, _) => format!("¡Vuelves directo a la isla, a la casilla {UNDER_EXIT}!"),
        (Tile::Wall, _) if r.success && r.steps == 0 => "Pasas entre los escombros y sigues".into(),
        (Tile::Wall, _) if r.success => format!("¡Un {}! El muro cae para siempre y sigues avanzando", r.steps),
        (Tile::Wall, _) => format!("Un {}… El muro aguanta. Te quedas aquí", r.steps),
        (Tile::River, _) if r.success => format!("¡Aguanta! Cruzas y sigues {}", plural(r.steps)),
        (Tile::River, _) => "¡Al agua! Llegas a la otra orilla a remojo y sin pasos".into(),
        (Tile::Dragon, _) if r.success => format!("¡Un {}! Pasas ante el dragón sin despertarlo", r.steps),
        (Tile::Dragon, _) if r.moves.len() > 1 => format!("¡La bola se os lleva a {} cuesta abajo!", r.moves.len()),
        (Tile::Dragon, _) => format!("¡La bola te arrolla {} cuesta abajo!", plural(r.steps)),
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
        Tile::Duel if r.steps == 0 => format!("{} y tú empatáis: nadie se mueve", name(r.who)),
        Tile::Duel if r.success => format!("{} gana el duelo y avanza {}", name(r.who), plural(r.steps)),
        Tile::Duel => format!("¡Ganas el duelo a {}! Avanzas {}", name(r.who), plural(r.steps)),
        Tile::Tornado => format!("El tornado de {} te hace retroceder {}", name(r.who), plural(r.steps)),
        Tile::Dragon => format!("¡{} despierta al dragón! La bola te lleva {} atrás", name(r.who), plural(r.steps)),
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
        let mut w = Island::new(places.len());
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
            let die = if e.wants_game() { DRAW } else { die };
            v.push(w.apply(&e, die, &mut low));
            assert!(v.len() < 30, "la cadena no termina");
        }
        v
    }

    fn put(w: &mut Island, who: usize, at: usize) {
        // Se coloca justo antes y avanza una para caer en la casilla.
        w.wall_broken |= at > WALL;
        w.runners[who] = Runner { place: Isle(at - 1), river: at > RIVER, cliff: at > CLIFF, dragon: at > DRAGON, tries: 0 };
        assert!(w.play(who, 1).is_some());
    }

    #[test]
    fn path_has_every_kind_of_tile() {
        let count = |t: fn(Tile) -> bool| (0..=GOAL).filter(|i| t(tile(Isle(*i)))).count();
        assert_eq!(count(|t| t == Tile::Volcano), 2, "exactamente dos volcanes");
        assert_eq!(count(|t| t == Tile::Rocket), 1, "un solo Tótem Azul");
        assert_eq!(count(|t| t == Tile::Totem), 1, "un solo Tótem Rojo");
        assert_eq!(tile(Isle(GOAL)), Tile::Goal);
        for t in [Tile::Plus(4), Tile::Plus(5), Tile::Plus(6), Tile::Minus, Tile::Tornado, Tile::Ufo, Tile::Skull, Tile::Dino, Tile::Versus, Tile::Duel, Tile::Wall, Tile::River, Tile::Cliff, Tile::Dragon] {
            assert!((1..GOAL).any(|i| tile(Isle(i)) == t), "{t:?}");
        }
        assert_eq!((1..=UNDER_LEN).filter(|k| tile(Under(*k)) == Tile::Escape).count(), 1);
        for t in [|t| t == Tile::Versus, |t| t == Tile::Duel] as [fn(Tile) -> bool; 2] {
            assert!((2..=3).contains(&count(t)), "dos o tres casillas de cada reto");
        }
        assert!(count(|t| t == Tile::Normal) > 30, "también hay que poder descansar");
        assert!((73..=80).contains(&GOAL));
    }

    #[test]
    fn the_five_obstacles_come_in_order() {
        assert!((18..=20).contains(&WALL) && (34..=38).contains(&RIVER) && (48..=50).contains(&CLIFF) && (58..=62).contains(&DRAGON));
        assert!(UNDER_EXIT > RIVER && UNDER_EXIT < CLIFF, "de la gruta se sale antes del acantilado");
    }

    #[test]
    fn plus_tiles_launch_forward() {
        for (at, n) in [(3, 4), (37, 4), (51, 4), (10, 5), (64, 5), (27, 6)] {
            let mut w = world(&[Isle(0)]);
            put(&mut w, 0, at);
            let r = settle(&mut w, 1);
            assert_eq!(r[0].moves[0].style, Style::Launch);
            assert_eq!((r.len(), w.runners[0].place), (1, Isle(at + n)), "desde {at}");
        }
        // El muelle de la 47 deja ante el puente roto: ahí se queda hasta su próximo turno.
        let mut w = world(&[Isle(0)]);
        put(&mut w, 0, 47);
        assert_eq!((settle(&mut w, 6).len(), w.runners[0].place), (1, Isle(CLIFF)));
        assert!(w.blocked(0));
    }

    /// Nadie se encadena: la casilla en la que aterrizas empujado por otra no se activa.
    #[test]
    fn landing_after_a_special_tile_never_activates_it() {
        for at in 1..GOAL {
            let t = tile(Isle(at));
            if !matches!(t, Tile::Plus(_) | Tile::Minus | Tile::Rocket | Tile::Totem | Tile::Dino | Tile::Tornado | Tile::Ufo | Tile::Versus | Tile::Duel) {
                continue;
            }
            for luck in 0..3 {
                for die in 1..=6 {
                    let mut w = world(&[Isle(0), Isle(30), Isle(46)]);
                    put(&mut w, 0, at);
                    let mut fate = |lo: i32, hi: i32| (lo + luck).min(hi);
                    let e = w.next(&mut fate).unwrap();
                    let die = if e.wants_game() { die % 3 } else { die };
                    w.apply(&e, die, &mut fate);
                    assert_eq!(w.next(&mut fate), None, "{t:?} en la {at} ha encadenado");
                }
            }
        }
    }

    #[test]
    fn without_volcano_minus_four_never_chains() {
        // 74 → 70 (tornado), 42 → 38 (dinosaurio), 29 → 25 (tornado) y 61 → 57 (otra «-4»).
        for (at, end) in [(74, 70), (42, 38), (29, 25), (61, 57)] {
            let mut w = world(&[Isle(0)]);
            put(&mut w, 0, at);
            let r = settle(&mut w, 1);
            assert_ne!(tile(Isle(end)), Tile::Normal);
            assert_eq!((r.len(), w.runners[0].place), (1, Isle(end)), "desde {at}");
            assert!(!outcome(&r[0], &|_| String::new()).contains("encadena"));
        }
    }

    /// Enciende el volcán con el primer jugador, como en la partida.
    fn ignite(w: &mut Island) {
        put(w, 0, 31);
        assert_eq!(settle(w, 1)[0].tile, Tile::Volcano);
        assert!(!w.cool());
        assert_eq!((w.volcano_rolls_remaining, w.lit), (3, true), "la tirada que lo enciende no cuenta");
    }

    #[test]
    fn volcano_turns_specials_into_chained_minus_four() {
        for t in [Tile::Plus(4), Tile::Tornado, Tile::Ufo, Tile::Rocket, Tile::Totem, Tile::Dino, Tile::Versus, Tile::Duel, Tile::Minus] {
            assert_eq!(erupted(t), Tile::Minus);
        }
        for t in [Tile::Wall, Tile::River, Tile::Cliff, Tile::Dragon, Tile::Goal, Tile::Skull, Tile::Volcano, Tile::Escape, Tile::Normal] {
            assert_eq!(erupted(t), t);
        }
        let mut w = world(&[Isle(0), Isle(0)]);
        ignite(&mut w);
        // 53 era un tornado: ahora 53 → 49 (el puente roto no se activa hacia atrás).
        put(&mut w, 1, 53);
        assert!(settle(&mut w, 1).iter().all(|r| r.tile == Tile::Minus && r.hot));
        assert_eq!(w.runners[1].place, Isle(49));
        // 16 → 12 → 8 → 4: todas eran especiales y se encadenan.
        put(&mut w, 1, 16);
        assert_eq!(settle(&mut w, 1).len(), 3);
        assert_eq!(w.runners[1].place, Isle(4));
        // La cadena no pasa nunca de la salida.
        put(&mut w, 1, 3);
        settle(&mut w, 1);
        assert_eq!(w.runners[1].place, Isle(0));
    }

    #[test]
    fn eruption_lasts_exactly_three_rolls_for_everybody() {
        let mut w = Island::new(4);
        ignite(&mut w);
        // Cada tirada es de alguien distinto: la cuenta es de todos, no de cada uno.
        for (who, left) in [(1, 2), (2, 1), (3, 0)] {
            assert_eq!(w.tile(Isle(3)), Tile::Minus);
            // La tercera también se juega con las reglas del volcán, cadena incluida.
            put(&mut w, who, 12);
            assert_eq!(w.volcano_rolls_remaining, left);
            assert!(!w.cool(), "aún hay una casilla suya por resolver");
            assert_eq!(settle(&mut w, 1).len(), 2, "12 → 8 → 4");
            assert_eq!(w.runners[who].place, Isle(4));
            assert_eq!(w.cool(), left == 0);
        }
        // Apagado: todo vuelve a su sitio y nada encadena.
        assert!(!w.lit && !w.cool());
        assert_eq!((w.tile(Isle(3)), w.tile(Isle(5)), w.tile(Isle(23))), (Tile::Plus(4), Tile::Tornado, Tile::Rocket));
        put(&mut w, 1, 29);
        assert_eq!(settle(&mut w, 1).len(), 1);
        assert_eq!(w.runners[1].place, Isle(25));
    }

    #[test]
    fn parallel_rolls_spend_the_eruption_one_by_one() {
        let mut w = Island::new(6);
        ignite(&mut w);
        // Cinco tiradas a la vez hacia la casilla 3: tres con volcán y dos sin él.
        for who in 1..6 {
            w.play(who, 3);
        }
        assert_eq!(w.volcano_rolls_remaining, 0);
        for who in 1..6 {
            assert_eq!(w.cool(), who == 4, "se apaga justo antes de la cuarta");
            let e = w.next(&mut low).unwrap();
            assert_eq!((e.who, e.tile), (who, if who <= 3 { Tile::Minus } else { Tile::Plus(4) }));
            w.apply(&e, 1, &mut low);
            assert_eq!(w.runners[who].place, Isle(if who <= 3 { 0 } else { 7 }));
        }
        assert!(!w.lit);
    }

    #[test]
    fn a_second_volcano_restarts_the_count() {
        let mut w = Island::new(2);
        ignite(&mut w);
        for _ in 0..2 {
            w.runners[1].place = Isle(0);
            w.play(1, 1);
        }
        assert_eq!(w.volcano_rolls_remaining, 1);
        put(&mut w, 1, 56);
        assert_eq!(settle(&mut w, 1)[0].tile, Tile::Volcano);
        assert!(!w.cool());
        assert_eq!(w.volcano_rolls_remaining, 3);
    }

    #[test]
    fn wall_needs_a_four_and_falls_once_for_everybody() {
        let mut w = world(&[Isle(17), Isle(17), Isle(WALL)]);
        let m = w.play(0, 9).unwrap();
        assert_eq!(m.path, [Isle(18), Isle(19)]);
        let r = settle(&mut w, 3);
        assert!(!r[0].success);
        assert_eq!((w.runners[0].place, w.wall_broken), (Isle(WALL), false));
        // En el turno siguiente vale la tirada entera, con premio incluido.
        assert!(w.play(0, 3).is_none());
        assert!(!settle(&mut w, 6)[0].success, "manda la tirada del turno, no el dado");
        assert!(w.play(0, 5).is_none());
        assert!(settle(&mut w, 1)[0].success);
        assert_eq!((w.runners[0].place, w.wall_broken), (Isle(24), true));
        // Roto para siempre: los demás pasan de largo, también quien esperaba delante.
        assert_eq!(w.play(1, 3).unwrap().path.len(), 3);
        assert_eq!(w.play(2, 1).unwrap().path, [Isle(20)]);
        assert!(settle(&mut w, 1).is_empty());
        assert_eq!((w.runners[1].place, w.runners[2].place), (Isle(20), Isle(20)));
    }

    #[test]
    fn breaking_the_wall_adds_the_remaining_steps_and_the_surplus() {
        // Pasos que quedaban al llegar + lo que sobra del dado por encima del 4.
        for (steps, die, end) in [(8, 4, 25), (8, 6, 27), (2, 4, 20), (2, 6, 21), (5, 5, 23)] {
            let mut w = world(&[Isle(17)]);
            w.play(0, steps);
            let e = w.next(&mut low).unwrap();
            assert!(e.wants_die() && e.need == 4);
            assert!(w.apply(&e, die, &mut low).success);
            assert_eq!(w.runners[0].place, Isle(end), "{steps} y {die}");
        }
    }

    /// En paralelo, dos llegan a la vez: si el primero lo rompe, el segundo sigue sin tirar.
    #[test]
    fn a_broken_wall_frees_those_who_were_about_to_try() {
        let mut w = world(&[Isle(17), Isle(17)]);
        w.play(0, 4);
        w.play(1, 6);
        let e = w.next(&mut low).unwrap();
        w.apply(&e, 4, &mut low);
        w.queue.retain(|e| e.who == 1);
        let e = w.next(&mut low).unwrap();
        assert!(!e.wants_die() && e.need == 0);
        let r = w.apply(&e, 0, &mut low);
        assert!(r.success);
        assert_eq!(w.runners[1].place, Isle(23));
    }

    #[test]
    fn river_keeps_the_steps_on_the_good_bridge_and_drowns_them_on_the_bad_one() {
        for (choice, good) in [(BARRELS, BARRELS), (CRATES, CRATES), (BARRELS, CRATES), (CRATES, BARRELS)] {
            let mut w = world(&[Isle(33)]);
            assert_eq!(w.play(0, 6).unwrap().path, [Isle(34), Isle(35)]);
            let e = w.next(&mut low).unwrap();
            assert!(e.wants_choice() && !e.wants_die() && !e.wants_game());
            assert_eq!((e.tile, e.left()), (Tile::River, 4));
            let r = w.apply(&e, choice, &mut |_, _| good);
            assert_eq!(r.success, choice == good);
            // Cruza y anda los 4 que le quedaban, o llega empapado y los pierde.
            assert_eq!(w.runners[0].place, Isle(if r.success { 39 } else { RIVER + 1 }));
            assert_eq!(r.moves[0].style, if r.success { Style::Cross(choice) } else { Style::Splash(choice) });
            assert_eq!(w.next(&mut low), None);
        }
    }

    #[test]
    fn river_waits_for_the_next_roll_when_no_steps_are_left() {
        let mut w = world(&[Isle(33)]);
        w.play(0, 2);
        assert_eq!((w.next(&mut low), w.runners[0].place), (None, Isle(RIVER)));
        assert!(w.blocked(0) && w.play(0, 5).is_none());
        let e = w.next(&mut low).unwrap();
        assert_eq!((e.tile, e.left()), (Tile::River, 5));
        assert!(w.apply(&e, BARRELS, &mut low).success);
        assert_eq!(w.runners[0].place, Isle(40));
    }

    #[test]
    fn cliff_needs_a_three_or_drops_to_the_underworld() {
        for die in 1..=6 {
            let mut w = world(&[Isle(47)]);
            w.play(0, 6);
            let e = w.next(&mut low).unwrap();
            assert_eq!((e.tile, e.need), (Tile::Cliff, 3));
            let r = w.apply(&e, die, &mut low);
            assert_eq!(r.success, die >= 3);
            if die < 3 {
                assert_eq!(w.runners[0].place, Under(1));
                assert!(!w.runners[0].cliff, "tendrá que volver a saltar");
            } else {
                assert_eq!(w.runners[0].place, Isle(53));
            }
        }
    }

    #[test]
    fn dragon_rolls_its_ball_over_everybody_on_the_slope() {
        for die in 1..=6 {
            let mut w = world(&[Isle(60), Isle(55), Isle(DRAGON), Isle(DRAGON - SLOPE), Isle(51), Isle(63), Under(3)]);
            w.runners[0].cliff = true;
            w.play(0, 4);
            let e = w.next(&mut low).unwrap();
            assert_eq!((e.tile, e.need, e.left()), (Tile::Dragon, 5, 2));
            let r = w.apply(&e, die, &mut low);
            assert_eq!(r.success, die >= 5);
            let at: Vec<Place> = w.runners.iter().map(|r| r.place).collect();
            if r.success {
                assert_eq!(at[..2], [Isle(64), Isle(55)], "con un 5 o más nadie rueda");
            } else {
                // Diez atrás quien falla y todos los de la cuesta; ni los de antes ni los de después.
                assert_eq!(at, [Isle(52), Isle(45), Isle(52), Isle(42), Isle(51), Isle(63), Under(3)]);
                assert_eq!(r.moves.len(), 4);
                assert!(r.moves.iter().all(|m| m.style == Style::Bowl && m.path.len() == SLOPE));
                assert_eq!(r.moves[0].who, 0);
                assert_eq!(w.next(&mut low), None, "y sin activar donde caen");
            }
        }
    }

    #[test]
    fn skull_drops_and_the_cave_leads_back() {
        let mut w = world(&[Isle(0)]);
        put(&mut w, 0, 44);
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
        assert_eq!(w.next(&mut low), None, "la 14 es una «-4», pero no encadena");
        // Sin rivales posibles, no pasa nada.
        let mut w = world(&[Isle(0), Isle(0)]);
        put(&mut w, 0, 5);
        let e = w.next(&mut low).unwrap();
        assert!(!e.wants_die() && e.other.is_none());
        assert!(w.apply(&e, 6, &mut low).moves.is_empty());
    }

    #[test]
    fn every_tile_explains_itself() {
        for p in (0..=GOAL).map(Isle).chain((1..=UNDER_LEN).map(Under)) {
            assert!(describe(tile(p)).len() > 10);
        }
    }

    #[test]
    fn ufo_swaps_places_with_someone_on_the_island() {
        let mut w = world(&[Isle(0), Under(3), Isle(40)]);
        put(&mut w, 0, 12);
        let e = w.next(&mut low).unwrap();
        assert_eq!(e.other, Some(2));
        let r = w.apply(&e, 1, &mut low);
        assert_eq!((w.runners[0].place, w.runners[2].place), (Isle(40), Isle(12)));
        let names = |i: usize| ["Leo", "Teo", "Ana"][i].to_string();
        assert_eq!(format!("{} {}", title(r.tile), outcome(&r, &names)), "¡OVNI! Intercambias posición con Ana");
        assert_eq!(victim(&r, &names), "Leo intercambia su posición contigo");
        assert!(w.next(&mut low).is_none(), "el intercambio no activa más casillas");
    }

    #[test]
    fn totems_move_sixteen_to_eighteen_and_the_blue_one_is_safe() {
        let blue = (1..GOAL).find(|n| tile(Isle(*n)) == Tile::Rocket).unwrap();
        let red = (1..GOAL).find(|n| tile(Isle(*n)) == Tile::Totem).unwrap();
        for extra in 0..=2 {
            let mut luck = |lo: i32, _: i32| lo + extra;
            for (at, end) in [(blue, blue + 16 + extra as usize), (red, red - 16 - extra as usize)] {
                let mut w = world(&[Isle(0)]);
                put(&mut w, 0, at);
                let e = w.next(&mut luck).unwrap();
                w.apply(&e, 1, &mut luck);
                assert_eq!(w.runners[0].place, Isle(end));
                assert_eq!(w.next(&mut luck), None, "el turno termina ahí");
            }
            assert_eq!(tile(Isle(blue + 16 + extra as usize)), Tile::Normal, "el Tótem Azul deja en sitio seguro");
        }
    }

    #[test]
    fn dinosaurs() {
        for die in 1..=6 {
            let mut w = world(&[Isle(0)]);
            put(&mut w, 0, 38);
            let e = w.next(&mut low).unwrap();
            assert!(e.wants_die());
            let r = w.apply(&e, die, &mut random);
            assert!(if die <= 3 { r.steps == 10 } else { (-9..=-4).contains(&r.steps) });
        }
    }

    /// Cae en `at`, con los rivales en su sitio, y resuelve el reto con ese resultado.
    fn challenge(at: usize, rivals: &[Place], result: i32) -> (Island, Landing, Report) {
        let mut w = world(&[&[Isle(0)], rivals].concat());
        put(&mut w, 0, at);
        let e = w.next(&mut low).unwrap();
        assert!(e.wants_game() && !e.wants_die());
        let r = w.apply(&e, result, &mut low);
        (w, e, r)
    }

    #[test]
    fn one_against_all_gives_six_or_takes_three() {
        for at in (1..GOAL).filter(|n| tile(Isle(*n)) == Tile::Versus) {
            let (w, e, r) = challenge(at, &[Isle(5), Isle(9)], WON);
            assert_eq!((e.other, r.success, w.runners[0].place), (None, true, Isle(at + 6)));
            let (w, _, r) = challenge(at, &[Isle(5), Isle(9)], LOST);
            assert_eq!((r.success, w.runners[0].place), (false, Isle(at - 3)));
            // Los demás no se mueven, pase lo que pase.
            assert_eq!([w.runners[1].place, w.runners[2].place], [Isle(5), Isle(9)]);
        }
    }

    #[test]
    fn duels_pick_the_closest_rival_and_only_the_winner_moves() {
        let rivals = [Isle(3), Isle(31), Isle(25), Under(9)];
        // A igual distancia (31 y 25), se reta al que va delante.
        let (w, e, r) = challenge(28, &rivals, WON);
        assert_eq!((e.other, r.steps), (Some(2), 5));
        assert_eq!((w.runners[0].place, w.runners[2].place), (Isle(33), Isle(31)));
        let (w, _, r) = challenge(28, &rivals, LOST);
        assert_eq!((r.success, w.runners[0].place, w.runners[2].place), (false, Isle(28), Isle(RIVER)), "el río le corta el paso");
        let names = |i: usize| ["Leo", "Teo", "Ana", "Eva", "Gus"][i].to_string();
        assert_eq!(outcome(&r, &names), "Ana te gana el duelo y avanza 5 casillas");
        assert_eq!(victim(&r, &names), "¡Ganas el duelo a Leo! Avanzas 5 casillas");
        let (w, _, r) = challenge(28, &rivals, DRAW);
        assert!(r.moves.is_empty() && w.runners[0].place == Isle(28) && w.runners[2].place == Isle(31));
    }

    /// Un premio que llega ante un obstáculo lo supera; ante el Guardián, lo cansa.
    #[test]
    fn duel_prizes_break_the_obstacle_in_front() {
        let (mut w, _, _) = challenge(28, &[Isle(CLIFF)], LOST);
        assert_eq!((w.runners[1].place, w.runners[1].cliff), (Isle(CLIFF + 5), true));
        w.runners[1] = Runner { place: Isle(GOAL), ..Runner::default() };
        put(&mut w, 0, 54);
        let e = w.next(&mut low).unwrap();
        w.apply(&e, LOST, &mut low);
        assert_eq!((w.runners[1].place, w.runners[1].need(Tile::Goal), w.winner), (Isle(GOAL), 5, None));
    }

    #[test]
    fn guardian_gets_tired_with_each_attempt() {
        let mut w = world(&[Isle(73)]);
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
            let mut w = Island::new(n);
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
                        while let Some(e) = { w.cool(); w.next(&mut random) } {
                            let die = if e.wants_game() || e.wants_choice() { random(LOST, WON) } else { random(1, 6) };
                            w.apply(&e, die, &mut random);
                            chain += 1;
                            assert!(chain < 60, "cadena sin fin");
                        }
                    }
                }
            }
            rounds.push(round);
        }
        rounds.sort();
        let (mid, long) = (rounds[200], rounds[380]);
        println!("rondas: mediana {mid}, percentil 95 {long}");
        assert!((12..=26).contains(&mid) && long <= 50, "mediana {mid}, percentil 95 {long}");
    }
}
