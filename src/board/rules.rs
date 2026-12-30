//! Reglas de Isla Aventura, sin nada de 3D: el camino, las casillas, los obstáculos, la
//! erupción y el Inframundo. `Island` guarda la situación de todos y la misma lógica
//! sirve para el juego, las pruebas y las simulaciones.

use std::collections::VecDeque;

/// Casilla de la cima, donde espera el Guardián. La 0 es la salida.
pub const GOAL: usize = 76;
/// Primer Muro: hace falta un 4 o más, y quien lo rompe lo rompe para todos.
pub const WALL: usize = 19;
/// Orilla del río: ¿barriles o cajas?
pub const RIVER: usize = 35;
/// Puente roto: hace falta un 3 o más para saltar.
pub const CLIFF: usize = 49;
/// Boca del Dragón: al primero que llega le pide un 5; a cada uno que llega después, uno menos.
pub const DRAGON: usize = 62;
pub const DRAGON_NEED: i32 = 5;
/// Primera casilla tras el puente roto: ahí acaban todos los que corren delante de la bola.
pub const REFUGE: usize = CLIFF + 1;
/// Con un vuelo de tantas casillas se pasa por encima de cualquier obstáculo.
const SOAR: i32 = 10;
/// Casillas de la gruta del Inframundo.
pub const UNDER_LEN: usize = 10;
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
/// El dado del dinosaurio no lleva números: tres caras de pterodáctilo, que son las de hasta
/// este valor, y tres de T-Rex.
pub const PTERO: i32 = 3;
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
            12 | 60 => Tile::Ufo,
            31 | 56 => Tile::Volcano,
            44 | 59 | 71 => Tile::Skull,
            23 => Tile::Rocket,
            68 => Tile::Totem,
            16 | 38 => Tile::Dino,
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
    /// El de cada puesto, si nadie más lo ocupa: los empates se deshacen antes, en `playoff`.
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

    /// «oro», «plata» o «bronce».
    pub fn metal(self) -> &'static str {
        match self {
            Medal::None => "",
            Medal::Gold => "oro",
            Medal::Silver => "plata",
            Medal::Bronze => "bronce",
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
    /// Con dado de premio o, si la medalla es `None`, sin él.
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
    /// Casilla desde la que cayó al Inframundo: al salir, se vuelve a ella.
    pub fell: usize,
}

impl Default for Runner {
    fn default() -> Self {
        Self { place: Place::Isle(0), river: false, cliff: false, dragon: false, tries: 0, fell: 0 }
    }
}

impl Runner {
    /// Avance equivalente en la isla, para comparar a todos entre sí. En la gruta se cuenta lo
    /// que falta para volver a la casilla de la que se cayó.
    pub fn progress(&self) -> usize {
        match self.place {
            Place::Isle(n) => n,
            Place::Under(k) => (self.fell + k).saturating_sub(UNDER_LEN + 1),
        }
    }

    /// Casilla vecina, hacia delante o hacia atrás.
    fn step(&self, forward: bool) -> Place {
        match (self.place, forward) {
            (Place::Isle(n), true) => Place::Isle((n + 1).min(GOAL)),
            (Place::Isle(n), false) => Place::Isle(n.saturating_sub(1)),
            (Place::Under(UNDER_LEN), true) => Place::Isle(self.fell),
            (Place::Under(k), true) => Place::Under(k + 1),
            (Place::Under(k), false) => Place::Under(k.max(2) - 1),
        }
    }
}

/// Cómo se desplaza una ficha.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    Walk,
    /// Un muelle lo lanza varias casillas hacia delante.
    Launch,
    /// En las garras de un pterodáctilo.
    Soar,
    /// Lanzado por un tótem: el azul, hacia delante; el rojo, hacia atrás.
    Toss,
    /// Rodando hacia atrás por el suelo.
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
    /// Huye cuesta abajo de la bola del dragón y se aparta ante el puente roto.
    Bolt(Flight),
}

/// Puesto de cada uno en la estampida delante de la bola.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Flight {
    /// Orden de llegada al puente: 0 es quien estaba más cerca.
    pub rank: u8,
    /// Sitio en la casilla al terminar, y cuántos se la reparten.
    pub seat: u8,
    pub of: u8,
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
    /// Veces que alguien ha llegado a la Boca del Dragón sin haberla superado aún.
    pub dragon_visits: u8,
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

    /// ¿Le toca un solo dado este turno? En los obstáculos del mapa, el de premio no vale;
    /// contra el Guardián, sí.
    pub fn one_die(&self, who: usize) -> bool {
        self.blocked(who) && self.runners[who].place != Place::Isle(GOAL)
    }

    /// Lo que pedirá el dragón al próximo que llegue: 5, 4, 3, 2, 1 y ahí se queda.
    pub fn dragon_next(&self) -> i32 {
        (DRAGON_NEED - self.dragon_visits as i32).max(1)
    }

    /// Mínimo que hace falta sacar ahora mismo en un obstáculo. El del dragón es el de la
    /// última llegada: a quien sigue plantado también le baja cuando llega otro.
    pub fn need(&self, who: usize, t: Tile) -> i32 {
        match t {
            Tile::Wall => 4,
            Tile::Cliff => 3,
            Tile::Dragon => (DRAGON_NEED + 1 - self.dragon_visits.max(1) as i32).max(1),
            Tile::River => 0,
            _ => (6 - self.runners[who].tries as i32).max(1),
        }
    }

    /// Apunta la llegada si se ha parado ante el dragón.
    fn arrive(&mut self, who: usize) {
        if self.runners[who].place == Place::Isle(DRAGON) && self.blocked(who) {
            self.dragon_visits = self.dragon_visits.saturating_add(1);
        }
    }

    /// Mueve hasta `steps` casillas y se detiene ante el primer obstáculo sin superar. Los
    /// premios de avance vuelan por encima del puente roto, que queda superado, y los más
    /// largos, por encima de todo. Devuelve las casillas pisadas; las que falten son pasos
    /// sobrantes.
    fn walk(&mut self, who: usize, steps: i32, style: Style) -> Vec<Place> {
        let prize = matches!(style, Style::Launch | Style::Soar | Style::Toss) && steps > 0;
        let mut path = Vec::new();
        for _ in 0..steps.abs() {
            let here = self.runners[who].place;
            let next = self.runners[who].step(steps > 0);
            if next == here {
                break;
            }
            self.runners[who].place = next;
            path.push(next);
            // Quien sale de la gruta ante el puente tiene que saltarlo, aunque venga volando.
            if prize && next == Place::Isle(CLIFF) && matches!(here, Place::Isle(_)) {
                self.runners[who].cliff = true;
            }
            if steps > 0 && !(prize && steps >= SOAR) && self.blocked(who) {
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
            let at = self.runners[who].place;
            let tile = tile(at);
            let event = Landing { who, tile, other: None, rolled: Some(total), need: self.need(who, tile), hot, left: total, at };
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
        let from = self.runners[who].place;
        let path = self.walk(who, steps, style);
        if !path.is_empty() {
            self.arrive(who);
        }
        let left = (steps.abs() - path.len() as i32).max(0);
        let at = self.runners[who].place;
        let t = Self::tile_when(at, hot);
        let on_foot = matches!(style, Style::Walk | Style::Leap | Style::Cross(_));
        let counts = if on_foot { !matches!(t, Tile::Normal | Tile::Start) } else { hot && t == Tile::Minus };
        let passed = match t {
            Tile::Wall | Tile::Cliff | Tile::Dragon => !self.blocked(who),
            // Al río solo se le hace frente si quedan pasos para cruzarlo.
            Tile::River => !self.blocked(who) || left == 0,
            // De vuelta del Inframundo, la calavera por la que se cayó no se vuelve a abrir.
            Tile::Skull => matches!(path.iter().rev().nth(1).copied().unwrap_or(from), Place::Under(_)),
            _ => false,
        };
        if counts && !passed && !path.is_empty() {
            let event = Landing { who, tile: t, other: None, rolled: None, need: self.need(who, t), hot, left, at };
            if first { self.queue.push_front(event) } else { self.queue.push_back(event) }
        }
        Move { who, path, style }
    }

    /// Al Inframundo desde donde esté, que es adonde volverá al salir.
    fn fall(&mut self, who: usize) -> Move {
        let r = &mut self.runners[who];
        if let Place::Isle(n) = r.place {
            r.fell = n;
        }
        r.place = Place::Under(1);
        Move { who, path: vec![r.place], style: Style::Fall }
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
        let at = |j: usize| self.runners[j].progress() as i32;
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
            Tile::Rocket => push(self, luck(16, 18), Style::Toss),
            Tile::Totem => push(self, -luck(16, 18), Style::Toss),
            Tile::Dino => {
                if die <= PTERO { push(self, 10, Style::Soar) } else { push(self, -luck(4, 9), Style::Flee) }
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
                    self.arrive(who);
                    self.arrive(j);
                    for (who, to) in [(who, b), (j, a)] {
                        r.moves.push(Move { who, path: vec![to], style: Style::Beam });
                    }
                }
            }
            Tile::Volcano => {
                self.volcano_rolls_remaining = VOLCANO_ROLLS;
                self.lit = true;
            }
            Tile::Skull => r.moves.push(self.fall(who)),
            Tile::Escape => {
                // Se activa al pararse justo en ella: aquí nunca quedan pasos por andar.
                let me = &mut self.runners[who];
                me.place = Place::Isle(me.fell);
                r.moves.push(Move { who, path: vec![me.place], style: Style::Rise });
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
                    r.moves = self.stampede(who);
                    return r;
                }
                let me = &mut self.runners[who];
                match (e.tile, r.success) {
                    (Tile::Goal, true) => self.winner = Some(who),
                    (Tile::Goal, false) => me.tries += 1,
                    (Tile::Cliff, false) => r.moves.push(self.fall(who)),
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

    /// La bola barre la cuesta: quien ha fallado y todos los que están entre el puente roto y
    /// el dragón acaban en la primera casilla tras el puente, que no se activa.
    fn stampede(&mut self, who: usize) -> Vec<Move> {
        let from = |w: &Self, i: usize| match w.runners[i].place {
            Place::Isle(k) if (REFUGE..=DRAGON).contains(&k) => Some(k),
            _ => None,
        };
        let seats: Vec<usize> = (0..self.runners.len()).filter(|i| from(self, *i).is_some()).collect();
        // Llega antes quien estaba más cerca; a quien ha despertado al dragón le toca el último.
        let mut order = seats.clone();
        order.sort_by_key(|i| (from(self, *i), *i == who));
        let mut moves: Vec<Move> = order.iter().enumerate().map(|(rank, &i)| {
            let k = from(self, i).unwrap_or(REFUGE);
            let path = if k == REFUGE { vec![Place::Isle(REFUGE)] } else { (REFUGE..k).rev().map(Place::Isle).collect() };
            let seat = seats.iter().position(|j| *j == i).unwrap_or(0);
            Move { who: i, path, style: Style::Bolt(Flight { rank: rank as u8, seat: seat as u8, of: seats.len() as u8 }) }
        }).collect();
        seats.iter().for_each(|i| self.runners[*i].place = Place::Isle(REFUGE));
        moves.sort_by_key(|m| m.who != who);
        moves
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
        v.sort_by_key(|i| (self.winner != Some(*i), std::cmp::Reverse(self.runners[*i].progress())));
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

/// Qué hace una casilla, para quien la toca en el minimapa del móvil. En la del dragón, el
/// móvil cambia `{n}` por el número que toque (`Island::dragon_next`).
pub fn describe(t: Tile) -> String {
    match t {
        Tile::Start => "Salida: aquí empieza la aventura".into(),
        Tile::Normal => "Casilla tranquila: no pasa nada".into(),
        Tile::Plus(n) => format!("Muelle: avanzas {n} casillas"),
        Tile::Minus => "Retrocedes 4 casillas. Con el volcán en erupción, encadena".into(),
        Tile::Tornado => "Tornado: un rival al azar tira y retrocede de 1 a 6".into(),
        Tile::Ufo => "OVNI: intercambias el sitio con un rival al azar".into(),
        Tile::Volcano => format!("Volcán: erupción de {VOLCANO_ROLLS} tiradas; casi todo pasa a ser «-4»"),
        Tile::Skull => "Calavera: caes al Inframundo. Al salir, vuelves aquí".into(),
        Tile::Rocket => "Tótem Azul: te lanza de 16 a 18 casillas hacia delante".into(),
        Tile::Totem => "Tótem Rojo: te lanza de 16 a 18 casillas hacia atrás".into(),
        Tile::Dino => "Dinosaurio: su dado decide entre pterodáctilo (+10) y T-Rex (de -4 a -9)".into(),
        Tile::Versus => format!("Uno contra todos: si ganas avanzas {}; si pierdes, retrocedes {}", VERSUS.0, -VERSUS.1),
        Tile::Duel => format!("Duelo con el rival más cercano: quien gana avanza {DUEL}"),
        Tile::Wall => "Primer Muro: un 4 o más, con un solo dado. Quien lo rompe, lo rompe para todos".into(),
        Tile::River => "Río: elige barriles o cajas. Una pasarela aguanta y la otra se hunde. Aquí no vale el dado de premio".into(),
        Tile::Dragon => format!("Boca del Dragón: un {{n}} o más, con un solo dado. Baja uno con cada llegada. Si fallas, su bola barre la cuesta hasta la {REFUGE}"),
        Tile::Cliff => "Puente roto: un 3 o más, con un solo dado; si no, al Inframundo. Con un premio de avance se pasa volando".into(),
        Tile::Escape => "Salida de emergencia: vuelves a la casilla de la que caíste".into(),
        Tile::Goal => "El Guardián: un 6 o más para ganar, y aquí sí suma el dado de premio. Se cansa con cada intento".into(),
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
        (Tile::Dragon, _) if e.need <= 1 => "El dragón está agotado: ¡cualquier tirada vale!".into(),
        (Tile::Dragon, _) => format!("Necesitas un {} o más. ¡Si no, el dragón suelta su bola!", e.need),
        (Tile::Cliff, _) => format!("Necesitas un {} o más para saltar. ¡Si no, al Inframundo!", e.need),
        (Tile::Goal, _) if e.need <= 1 => "El Guardián está agotado: ¡cualquier tirada lo vence!".into(),
        (Tile::Goal, _) => format!("Necesitas un {} o más para vencerlo", e.need),
        (Tile::Plus(n), _) => format!("¡El muelle te lanza {n} casillas!"),
        (Tile::Minus, _) => "¡Resbalas hacia atrás!".into(),
        (Tile::Rocket, _) => "El tótem alarga las manos…".into(),
        (Tile::Totem, _) => "El tótem abre los ojos…".into(),
        (Tile::Ufo, Some(o)) => format!("Los marcianos buscan a {o}…"),
        (Tile::Volcano, _) => "¡El volcán despierta!".into(),
        (Tile::Skull, _) => "El suelo se abre bajo tus pies…".into(),
        (Tile::Escape, _) => "¡Has encontrado un atajo!".into(),
        _ => "Aquí no hay nadie más…".into(),
    }
}

/// Frase lista para que la siga otra: con su punto, salvo que ya acabe en signo.
pub fn sentence(text: &str) -> String {
    if text.ends_with(['.', '!', '?', '…']) { text.into() } else { format!("{text}.") }
}

/// Lo que se juega quien empieza el turno plantado ante un obstáculo. `medal` es el dado de
/// premio que traía: solo le sirve contra el Guardián.
pub fn trial(t: Tile, need: i32, medal: Medal) -> String {
    let goal = match t {
        Tile::Wall => format!("Necesitas un {need} o más para romperlo"),
        Tile::Cliff => format!("Necesitas un {need} o más para saltar"),
        Tile::Dragon | Tile::Goal if need <= 1 => "¡Cualquier tirada vale!".into(),
        Tile::Dragon => format!("Necesitas un {need} o más para pasar"),
        Tile::River => "Tira y elige: ¿barriles o cajas?".into(),
        _ if medal != Medal::None => format!("Necesitas un {need} o más entre los dos dados"),
        _ => format!("Necesitas un {need} o más para vencerlo"),
    };
    match medal.metal() {
        "" => goal,
        _ if t == Tile::Goal => goal,
        m => format!("{} Aquí se tira un solo dado: el de {m} no vale", sentence(&goal)),
    }
}

/// Coletilla de los premios que vuelan por encima del puente roto o acaban en él.
fn bridge(r: &Report) -> &'static str {
    let at = Place::Isle(CLIFF);
    match r.moves.iter().find(|m| matches!(m.style, Style::Launch | Style::Toss) && m.path.contains(&at)) {
        Some(m) if m.path.last() == Some(&at) => ". ¡Y el puente roto, superado!",
        Some(_) => ", ¡por encima del puente roto!",
        None => "",
    }
}

/// Qué ha pasado, contado a quien ha caído en la casilla.
pub fn outcome(r: &Report, name: &dyn Fn(usize) -> String) -> String {
    let other = r.other.map(name);
    match (r.tile, other) {
        (Tile::Plus(_), _) => format!("Sales disparado {} hacia delante{}", plural(r.steps), bridge(r)),
        (Tile::Minus, _) => if r.hot { "Retrocedes 4 casillas. ¡Con el volcán, encadena!".into() } else { "Retrocedes 4 casillas".into() },
        (Tile::Rocket, _) => format!("¡El tótem te lanza {} hacia delante!", plural(r.steps)),
        (Tile::Totem, _) => format!("¡El tótem te lanza {} hacia atrás!", plural(r.steps)),
        (Tile::Dino, _) if r.steps > 0 => format!("¡Un pterodáctilo te lleva {} volando!", plural(r.steps)),
        (Tile::Dino, _) => format!("¡Un T-Rex te persigue {} hacia atrás!", plural(r.steps)),
        (Tile::Versus, _) if r.success => format!("¡Has podido con todos! Avanzas {}{}", plural(r.steps), bridge(r)),
        (Tile::Versus, _) => format!("Eran demasiados… Retrocedes {}", plural(r.steps)),
        (Tile::Duel, Some(o)) if r.steps == 0 => format!("{o} y tú empatáis: nadie se mueve"),
        (Tile::Duel, Some(o)) if r.success => format!("¡Ganas a {o}! Avanzas {}{}", plural(r.steps), bridge(r)),
        (Tile::Duel, Some(o)) => format!("{o} te gana el duelo y avanza {}{}", plural(r.steps), bridge(r)),
        (Tile::Duel, None) => "No hay nadie a quien retar".into(),
        (Tile::Tornado, Some(o)) => format!("{o} retrocede {}", plural(r.steps)),
        (Tile::Tornado, None) => "No hay nadie a quien llevarse. ¡Qué suerte tienen!".into(),
        (Tile::Ufo, Some(o)) => format!("Intercambias posición con {o}"),
        (Tile::Ufo, None) => "Los marcianos no encuentran a nadie y se van".into(),
        (Tile::Volcano, _) => format!("Durante {VOLCANO_ROLLS} tiradas, casi todas las especiales son «-4» y encadenan"),
        (Tile::Skull, _) => "Caes de cabeza al Inframundo".into(),
        (Tile::Escape, _) => match r.moves.first().and_then(|m| m.path.last()) {
            Some(Place::Isle(n)) => format!("¡Vuelves directo a la isla, a la casilla {n}!"),
            _ => "¡Vuelves directo a la isla!".into(),
        },
        (Tile::Wall, _) if r.success && r.steps == 0 => "Pasas entre los escombros y sigues".into(),
        (Tile::Wall, _) if r.success => format!("¡Un {}! El muro cae para siempre y sigues avanzando", r.steps),
        (Tile::Wall, _) => format!("Un {}… El muro aguanta. Te quedas aquí", r.steps),
        (Tile::River, _) if r.success => format!("¡Aguanta! Cruzas y sigues {}", plural(r.steps)),
        (Tile::River, _) => "¡Al agua! Llegas a la otra orilla a remojo y sin pasos".into(),
        (Tile::Dragon, _) if r.success => format!("¡Un {}! Pasas ante el dragón sin despertarlo", r.steps),
        (Tile::Dragon, _) if r.moves.len() > 1 => format!("Un {}… ¡A correr los {}! La bola os echa hasta el puente roto", r.steps, r.moves.len()),
        (Tile::Dragon, _) => format!("Un {}… ¡A correr! La bola te echa hasta el puente roto", r.steps),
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
        Tile::Duel if r.success => format!("{} gana el duelo y avanza {}{}", name(r.who), plural(r.steps), bridge(r)),
        Tile::Duel => format!("¡Ganas el duelo a {}! Avanzas {}{}", name(r.who), plural(r.steps), bridge(r)),
        Tile::Tornado => format!("El tornado de {} te hace retroceder {}", name(r.who), plural(r.steps)),
        Tile::Dragon => format!("¡{} despierta al dragón! Corres hasta la casilla {REFUGE}", name(r.who)),
        _ => format!("{} intercambia su posición contigo", name(r.who)),
    }
}

#[cfg(test)]
mod tests {
    use super::Place::*;
    use super::*;

    fn world(places: &[Place]) -> Island {
        let mut w = Island::new(places.len());
        for (r, p) in w.runners.iter_mut().zip(places) {
            (r.place, r.fell) = (*p, 44);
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
        w.runners[who] = Runner { place: Isle(at - 1), river: at > RIVER, cliff: at > CLIFF, dragon: at > DRAGON, ..Runner::default() };
        assert!(w.play(who, 1).is_some());
    }

    #[test]
    fn path_has_every_kind_of_tile() {
        let count = |t: fn(Tile) -> bool| (0..=GOAL).filter(|i| t(tile(Isle(*i)))).count();
        assert_eq!(count(|t| t == Tile::Volcano), 2, "exactamente dos volcanes");
        assert_eq!(count(|t| t == Tile::Rocket), 1, "un solo Tótem Azul");
        assert_eq!(count(|t| t == Tile::Totem), 1, "un solo Tótem Rojo");
        let ufos: Vec<usize> = (0..=GOAL).filter(|i| tile(Isle(*i)) == Tile::Ufo).collect();
        assert!(ufos.len() == 2 && ufos[1] - ufos[0] >= 40, "dos OVNI bien separados: {ufos:?}");
        let dinos: Vec<usize> = (0..=GOAL).filter(|i| tile(Isle(*i)) == Tile::Dino).collect();
        assert!(dinos.len() == 2 && dinos[1] < GOAL / 2 + 1, "dos dinosaurios, y ninguno cerca de la cima: {dinos:?}");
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
    }

    /// Un premio de avance pasa volando por encima del puente roto, suma todas sus casillas y
    /// lo deja superado. Con el dado, el puente corta el paso como siempre.
    #[test]
    fn prizes_fly_over_the_broken_bridge() {
        let mut w = world(&[Isle(0)]);
        put(&mut w, 0, 47);
        let r = settle(&mut w, 6);
        assert_eq!((r.len(), w.runners[0].place, w.runners[0].cliff), (1, Isle(52), true));
        assert_eq!((r[0].moves[0].style, r[0].moves[0].path.len()), (Style::Launch, 5));
        assert_eq!(outcome(&r[0], &|_| String::new()), "Sales disparado 5 casillas hacia delante, ¡por encima del puente roto!");
        // Si más tarde retrocede, ya no le corta el paso.
        w.runners[0].place = Isle(CLIFF - 2);
        assert_eq!(w.play(0, 4).unwrap().path.len(), 4);
        // Ganar un duelo desde cualquier casilla de antes, también para el rival.
        for at in CLIFF - 5..=CLIFF {
            let (w, _, r) = challenge(28, &[Isle(at)], LOST);
            assert_eq!((w.runners[1].place, w.runners[1].cliff, w.blocked(1)), (Isle(at + 5), true, false), "desde {at}");
            assert_eq!(r.moves[0].path.len(), 5);
        }
        // «Contra todos» de la 43: seis casillas justas dejan en el puente, y cuenta como superado.
        let (mut w, _, r) = challenge(43, &[Isle(5)], WON);
        assert_eq!((w.runners[0].place, w.blocked(0)), (Isle(CLIFF), false));
        assert!(outcome(&r, &|_| String::new()).ends_with("¡Y el puente roto, superado!"));
        assert_eq!((w.next(&mut low), w.play(0, 3).unwrap().path.len()), (None, 3));
        // Con el dado, el puente sigue parando a quien llega; y hacia atrás no se supera nada.
        let mut w = world(&[Isle(47), Isle(51)]);
        assert_eq!(w.play(0, 6).unwrap().path, [Isle(48), Isle(CLIFF)]);
        w.shift(1, -4, Style::Drag, false, false);
        assert!(w.blocked(0) && !w.runners[0].cliff && !w.runners[1].cliff);
        // Ni el muro ni el dragón cambian: un premio corto se para ante ellos.
        let mut w = world(&[Isle(WALL - 2)]);
        w.advance(0, DUEL, false);
        assert_eq!((w.runners[0].place, w.wall_broken), (Isle(WALL), false));
        let (w, _, _) = challenge(54, &[Isle(DRAGON - 3)], LOST);
        assert_eq!((w.runners[1].place, w.blocked(1)), (Isle(DRAGON), true));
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
        // En el turno siguiente se tira de nuevo, sin casillas por andar de antes.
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
    fn dragon_ball_sweeps_the_slope_down_to_the_bridge() {
        for die in 1..=6 {
            let mut w = world(&[Isle(60), Isle(55), Isle(DRAGON), Isle(REFUGE), Isle(CLIFF), Isle(63), Under(3), Isle(57)]);
            w.runners[0].cliff = true;
            w.play(0, 4);
            let e = w.next(&mut low).unwrap();
            assert_eq!((e.tile, e.need, e.left()), (Tile::Dragon, 5, 2));
            let r = w.apply(&e, die, &mut low);
            assert_eq!(r.success, die >= 5);
            let at: Vec<Place> = w.runners.iter().map(|r| r.place).collect();
            if r.success {
                assert_eq!(at[..2], [Isle(64), Isle(55)], "con un 5 o más nadie corre");
                continue;
            }
            // Todos los de la cuesta, a la primera casilla tras el puente; ni los de antes ni
            // los de después ni los del Inframundo se mueven.
            assert_eq!(at, [Isle(50), Isle(50), Isle(50), Isle(50), Isle(CLIFF), Isle(63), Under(3), Isle(50)]);
            assert_eq!(r.moves.iter().map(|m| m.who).collect::<Vec<_>>(), [0, 3, 1, 7, 2]);
            assert!(r.moves.iter().all(|m| m.path.last() == Some(&Isle(REFUGE))));
            // Corren por orden de cercanía, con quien ha fallado el último, y nadie comparte sitio.
            let spot = |m: &Move| match m.style { Style::Bolt(f) => (f.rank, f.seat, f.of), s => panic!("{s:?}") };
            assert_eq!(r.moves.iter().map(spot).collect::<Vec<_>>(), [(4, 0, 5), (0, 3, 5), (1, 1, 5), (2, 4, 5), (3, 2, 5)]);
            assert_eq!(w.next(&mut low), None, "y sin activar donde caen");
            assert!(!w.runners[0].dragon, "tendrá que volver a enfrentarse a él");
        }
    }

    /// Cada llegada baja el número en uno, para todos y para toda la partida, y nunca de 1.
    #[test]
    fn every_arrival_tires_the_dragon() {
        let mut w = world(&[Isle(50); 3]);
        let step_up = |w: &mut Island, i: usize| {
            w.runners[i].place = Isle(DRAGON - 1);
            w.play(i, 1);
            w.next(&mut low).unwrap()
        };
        assert_eq!(w.dragon_next(), 5);
        for (i, need) in [(0, 5), (1, 4), (0, 3), (2, 2), (1, 1), (2, 1), (0, 1)] {
            assert_eq!(w.dragon_next(), need);
            let e = step_up(&mut w, i);
            assert_eq!(e.need, need);
            assert!(intro(&e, &|_| String::new()).contains(if need > 1 { "Necesitas un" } else { "cualquier tirada" }));
            // Fallar o intentarlo no cuenta: solo llegar.
            let r = w.apply(&e, need - 1, &mut low);
            assert_eq!((r.success, w.runners[i].place), (false, Isle(REFUGE)));
        }
        // Con un 1 ya se pasa siempre.
        let e = step_up(&mut w, 0);
        assert!(w.apply(&e, 1, &mut low).success);
        // Quien ya lo ha superado no vuelve a llegar.
        let visits = w.dragon_visits;
        w.runners[0].place = Isle(DRAGON + 4);
        w.shift(0, -4, Style::Drag, false, false);
        assert_eq!((w.runners[0].place, w.dragon_visits), (Isle(DRAGON), visits));
    }

    /// Los casos raros: dos a la vez, dejado allí por un premio o un OVNI, y quien sigue plantado.
    #[test]
    fn odd_ways_of_reaching_the_dragon_count_too() {
        // En paralelo llegan dos: el primero necesita un 5 y el segundo, un 4.
        let mut w = world(&[Isle(60), Isle(61)]);
        w.play(0, 3);
        w.play(1, 4);
        let e = w.next(&mut low).unwrap();
        assert_eq!((e.who, e.need), (0, 5));
        assert!(w.apply(&e, 5, &mut low).success);
        let e = w.next(&mut low).unwrap();
        assert_eq!((e.who, e.need), (1, 4));
        // Si el primero falla, la bola se lleva también al segundo, que ya no tira.
        let mut w = world(&[Isle(60), Isle(61)]);
        w.play(0, 4);
        w.play(1, 4);
        let e = w.next(&mut low).unwrap();
        w.apply(&e, 4, &mut low);
        assert_eq!((w.next(&mut low), w.runners[1].place, w.dragon_next()), (None, Isle(REFUGE), 3));
        // Un premio deja delante sin tirar: cuenta la llegada, y tira en su turno, con un dado.
        let (mut w, _, _) = challenge(54, &[Isle(DRAGON - 5)], LOST);
        assert_eq!((w.dragon_visits, w.runners[1].place, w.one_die(1)), (1, Isle(DRAGON), true));
        assert!(w.play(1, 3).is_none());
        let e = w.next(&mut low).unwrap();
        assert_eq!((e.need, e.rolled), (5, Some(3)));
        // Mientras sigue plantado no baja; si llega otro, le baja también a él.
        w.runners[0] = Runner { place: Isle(DRAGON - 1), cliff: true, ..Runner::default() };
        w.play(0, 1);
        assert_eq!((w.need(0, Tile::Dragon), w.need(1, Tile::Dragon)), (4, 4));
        // Y un OVNI que lo deja allí, igual.
        let mut w = world(&[Isle(0), Isle(DRAGON)]);
        put(&mut w, 0, 12);
        let e = w.next(&mut low).unwrap();
        w.apply(&e, 1, &mut low);
        assert_eq!((w.runners[0].place, w.dragon_visits), (Isle(DRAGON), 1));
    }

    /// Ante los obstáculos del mapa va un solo dado; ante el Guardián, los dos.
    #[test]
    fn the_prize_die_only_counts_against_the_guardian() {
        for at in 0..=GOAL {
            let w = world(&[Isle(at)]);
            assert_eq!(w.one_die(0), [WALL, RIVER, CLIFF, DRAGON].contains(&at), "{at}");
        }
        // Ya superados, tampoco quitan nada.
        let mut w = world(&[Isle(WALL), Isle(CLIFF), Under(4)]);
        w.wall_broken = true;
        w.runners[1].cliff = true;
        assert!((0..3).all(|i| !w.one_die(i)));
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
        // Diez casillas y la undécima ya es la de la calavera; los pasos continúan fuera.
        assert_eq!((w.runners[0].progress(), w.runners[0].fell), (38, 44));
        w.play(0, 7);
        assert_eq!(w.runners[0].place, Isle(45));
    }

    /// Al salir andando se vuelve a la casilla de la que se cayó. Si es una calavera y no
    /// quedan pasos, no se abre otra vez; si quedan, se siguen andando.
    #[test]
    fn leaving_the_cave_returns_to_the_tile_you_fell_from() {
        for skull in [44, 59, 71] {
            assert_eq!(tile(Isle(skull)), Tile::Skull);
            for spare in 0..=2 {
                let mut w = world(&[Isle(0)]);
                put(&mut w, 0, skull);
                settle(&mut w, 1);
                w.runners[0].place = Under(9);
                let m = w.play(0, 2 + spare).unwrap();
                assert_eq!(m.path[..2], [Under(10), Isle(skull)]);
                assert_eq!(w.runners[0].place, Isle(skull + spare as usize), "desde la {skull}, con {spare} de sobra");
                if spare == 0 {
                    assert_eq!(w.next(&mut low), None, "la calavera no se vuelve a activar");
                }
            }
            // Desde la última casilla de la gruta, con un solo paso, tampoco.
            let mut w = world(&[Under(10)]);
            w.runners[0].fell = skull;
            w.play(0, 1);
            assert_eq!((w.next(&mut low), w.runners[0].place), (None, Isle(skull)));
            // Pero quien llegue a ella por la isla cae como siempre.
            w.runners[0].place = Isle(skull - 1);
            w.play(0, 1);
            assert_eq!(settle(&mut w, 1)[0].tile, Tile::Skull);
        }
    }

    /// Quien cayó por el puente roto vuelve antes del salto y tiene que intentarlo otra vez.
    #[test]
    fn leaving_the_cave_after_the_bridge_means_jumping_again() {
        let fallen = |at: usize| {
            let mut w = world(&[Isle(47)]);
            w.play(0, 6);
            let e = w.next(&mut low).unwrap();
            assert!(!w.apply(&e, 1, &mut low).success);
            assert_eq!((w.runners[0].place, w.runners[0].fell), (Under(1), CLIFF));
            w.runners[0].place = Under(at);
            w
        };
        // Justo o con pasos de sobra, se para ante el puente y lo reta en el acto.
        for steps in 1..=5 {
            let mut w = fallen(UNDER_LEN);
            assert_eq!(w.play(0, steps).unwrap().path, [Isle(CLIFF)]);
            let e = w.next(&mut low).unwrap();
            assert_eq!((e.tile, e.left()), (Tile::Cliff, steps - 1));
            assert!(w.apply(&e, 3, &mut low).success);
            assert_eq!(w.runners[0].place, Isle(CLIFF + (steps as usize - 1).max(1)));
        }
        // Por la salida de emergencia, lo intenta en su siguiente turno.
        let mut w = fallen(ESCAPE - 1);
        w.play(0, 1);
        assert_eq!(settle(&mut w, 1)[0].tile, Tile::Escape);
        assert!(w.runners[0].place == Isle(CLIFF) && w.blocked(0) && w.one_die(0));
        // Ni un premio de duelo se lo ahorra.
        let mut w = fallen(8);
        w.advance(0, DUEL, false);
        assert!(w.runners[0].place == Isle(CLIFF) && w.blocked(0));
    }

    #[test]
    fn escape_tile_returns_early() {
        for from in [44, 59, 71] {
            let mut w = world(&[Under(1)]);
            w.runners[0].fell = from;
            w.play(0, 5);
            let r = settle(&mut w, 1);
            assert_eq!((r.len(), r[0].tile), (1, Tile::Escape));
            assert_eq!(w.runners[0].place, Isle(from));
            assert!(outcome(&r[0], &|_| String::new()).contains(&from.to_string()));
        }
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
        assert_eq!((w.runners[1].place, w.need(1, Tile::Goal), w.winner), (Isle(GOAL), 5, None));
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
            assert_eq!(w.need(0, Tile::Goal), need);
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

    /// Quien está plantado sabe por qué tira un solo dado, y con el Guardián suman los dos.
    #[test]
    fn trials_explain_the_single_die() {
        assert_eq!(trial(Tile::Wall, 4, Medal::Gold), "Necesitas un 4 o más para romperlo. Aquí se tira un solo dado: el de oro no vale");
        assert_eq!(trial(Tile::Cliff, 3, Medal::None), "Necesitas un 3 o más para saltar");
        assert_eq!(trial(Tile::Goal, 5, Medal::Bronze), "Necesitas un 5 o más entre los dos dados");
        for t in [Tile::Wall, Tile::River, Tile::Cliff, Tile::Dragon] {
            assert!(trial(t, 1, Medal::Silver).ends_with("un solo dado: el de plata no vale"), "{t:?}");
            assert!(!trial(t, 3, Medal::None).contains("dado"));
        }
        assert!(!trial(Tile::River, 0, Medal::None).contains('0'));
        // Al unir frases, ningún punto detrás de otro signo.
        assert_eq!(trial(Tile::River, 0, Medal::Gold), "Tira y elige: ¿barriles o cajas? Aquí se tira un solo dado: el de oro no vale");
        for t in [Tile::Wall, Tile::River, Tile::Cliff, Tile::Dragon, Tile::Goal] {
            for (need, medal) in [(0, Medal::Gold), (1, Medal::Silver), (4, Medal::Bronze)] {
                let e = Landing { who: 0, tile: t, other: None, rolled: Some(1), need, hot: false, left: 2, at: Place::Isle(5) };
                for text in [trial(t, need, medal), sentence(&intro(&e, &|_| "Leo".into()))] {
                    assert!(!["!.", "?.", "…."].iter().any(|bad| text.contains(bad)), "{text}");
                }
            }
        }
    }

    #[test]
    fn standings_break_ties_by_turn_order() {
        let order = [1, 2, 0, 3];
        let mut w = world(&[Isle(44), Under(10), Isle(44), Isle(12)]);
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
                    let medal = Medal::for_place(1 + (i + round) % n);
                    let first = Roll::random(if w.one_die(i) { Medal::None } else { medal });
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
