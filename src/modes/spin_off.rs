//! La rueda de la suerte: 22 sectores, un banco común y mucha cara dura. Cada cual gira una
//! vez por ronda; gana quien acabe con más medallas. El plató se monta en `spin_stage`.

use std::f32::consts::TAU;

use bevy::prelude::*;

use super::spin_stage::{self, CLOSE, DECK, FACADE, GALA, LUCKY, LUCKY_SECTORS, Plate, Show, WIDE};
use super::*;
use crate::network::{PhoneView, PhoneViews, Section};
use crate::sky::Mood;
use crate::ui::world::WorldLabel;

pub const SECTORS: usize = 22;
pub const ROUNDS: usize = 10;
/// Rondas de prórroga, como mucho.
const EXTRA: usize = 10;
const START: i64 = 500;
pub const CAP: i64 = 99_999;
/// Lo que se espera a quien tiene que girar.
const WAIT: f32 = 8.0;

// ---------------------------------------------------------------- Reglas

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Sector {
    /// El banco crece.
    Bank(i64),
    /// El banco se multiplica.
    Times(i64),
    Win,
    Lose,
    Half,
    Lucky,
    /// Todos contra todos por el banco.
    Battle,
    /// Uno contra todos por el banco.
    Versus,
    Duel,
}

use Sector::*;

impl Sector {
    /// Lo que se lee en la cara de arriba del tambor y en la de delante, con `n` jugadores.
    fn plate(self, n: usize) -> Plate {
        let (top, front): (String, Vec<String>) = match self {
            Bank(v) => ("Bote".into(), vec![format!("+{v}")]),
            Times(k) => ("Bote".into(), vec![format!("×{k}")]),
            Win => ("Medallas".into(), vec!["+300".into()]),
            Lose => ("Medallas".into(), vec!["−300".into()]),
            Half => ("Medallas".into(), vec!["1/2".into()]),
            Lucky => ("Suerte".into(), vec!["Suerte".into()]),
            Battle => ("Batalla".into(), vec!["Batalla".into(), "del banco".into()]),
            Versus => (format!("1 vs {}", n - 1), vec![format!("1 vs {}", n - 1)]),
            Duel => ("Duelo".into(), vec!["Duelo".into(), "1 vs 1".into()]),
        };
        Plate { top, front, color: self.color(), rainbow: self == Lucky }
    }

    fn color(self) -> Color {
        match self {
            Bank(500) => hex(0xe2a42a),
            Bank(600) => hex(0xe88a1a),
            Bank(_) => hex(0xe0651a),
            Times(2) => hex(0x8a4cf0),
            Times(_) => hex(0xb432e0),
            Win => hex(0x2492e8),
            Lose => hex(0xd8243c),
            Half => hex(0xa0143a),
            Lucky => hex(0xf0b010),
            Battle => hex(0x1c9a50),
            Versus => hex(0xe0308c),
            Duel => hex(0x0f98a8),
        }
    }
}

/// Fase de la partida: rondas 1–4, 5–7, 8–10 y prórroga.
fn stage(round: usize) -> usize {
    match round {
        0..=4 => 0,
        5..=7 => 1,
        8..=ROUNDS => 2,
        _ => 3,
    }
}

/// Cuántos sectores hay de cada clase en cada fase.
const MIX: [(Sector, [usize; 4]); 12] = [
    (Bank(500), [8, 3, 0, 0]),
    (Win, [5, 5, 2, 6]),
    (Bank(600), [0, 3, 2, 3]),
    (Battle, [3, 3, 3, 4]),
    (Half, [0, 3, 4, 5]),
    (Lose, [3, 0, 0, 0]),
    (Bank(800), [0, 0, 2, 4]),
    (Times(2), [2, 1, 3, 0]),
    (Duel, [0, 1, 3, 0]),
    (Times(3), [1, 1, 1, 0]),
    (Lucky, [0, 1, 1, 0]),
    (Versus, [0, 1, 1, 0]),
];

/// Los 22 sectores de una fase, con cada clase repartida por toda la rueda.
pub fn wheel(stage: usize) -> Vec<Sector> {
    let mut v: Vec<(f32, Sector)> = vec![];
    for (i, (s, counts)) in MIX.iter().enumerate() {
        let n = counts[stage];
        v.extend((0..n).map(|k| (((k as f32 + 0.5) / n as f32 + i as f32 * 0.137).fract(), *s)));
    }
    v.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut v: Vec<Sector> = v.into_iter().map(|x| x.1).collect();
    // Dos iguales nunca van juntos: se cambia el segundo por otro que no moleste.
    let n = v.len();
    let ok = |v: &[Sector], i: usize| v[i] != v[(i + 1) % n] && v[i] != v[(i + n - 1) % n];
    for i in 0..n {
        if !ok(&v, i) {
            for j in 0..n {
                let mut w = v.clone();
                w.swap(i, j);
                if ok(&w, i) && ok(&w, j) {
                    v = w;
                    break;
                }
            }
        }
    }
    v
}

/// Casilla del arcoíris en la lámina.
pub const LUCKY_CELL: usize = 10;

/// Todo lo que hay que pintar: un rótulo por clase de sector y los tres del tambor dorado.
pub fn plates(n: usize) -> Vec<Plate> {
    let gift = |text: &str, c: u32| Plate { top: "Bote".into(), front: vec![text.into()], color: hex(c), rainbow: false };
    MIX.iter().map(|(s, _)| s.plate(n.max(2))).chain([gift("Todo", 0x1fae58), gift("Mitad", 0xf08a18), gift("Nada", 0x565c78)]).collect()
}

/// Qué rótulo lleva cada sector del tambor `kind`: las cuatro fases o el del golpe de suerte.
pub fn cells(kind: usize) -> Vec<usize> {
    if kind == LUCKY {
        return (0..LUCKY_SECTORS).map(|k| MIX.len() + LUCK[k % LUCK.len()] as usize).collect();
    }
    wheel(kind).iter().map(|s| MIX.iter().position(|m| m.0 == *s).unwrap_or(0)).collect()
}

/// Las medallas de cada cual y el banco de todos.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Money {
    pub bank: i64,
    pub medals: Vec<i64>,
}

impl Money {
    fn new(n: usize) -> Self {
        Self { bank: START, medals: vec![START; n] }
    }

    fn grow(&mut self, by: i64) {
        self.bank = (self.bank + by).min(CAP);
    }

    /// Lo que pasa al caer en un sector sin minijuego. Devuelve lo que gana o pierde quien
    /// gira y lo que cambia el banco.
    fn apply(&mut self, i: usize, s: Sector) -> (i64, i64) {
        let (m, b) = (self.medals[i], self.bank);
        match s {
            Bank(n) => self.grow(n),
            Times(k) => self.grow(b * (k - 1)),
            Win if b > 300 => {
                self.bank -= 300;
                self.medals[i] += 300;
            }
            // Si no llega, se lo lleva todo y el banco vuelve a empezar.
            Win => {
                self.medals[i] += b;
                self.bank = START;
            }
            Lose => self.pay(i, 300.min(m)),
            Half => self.pay(i, (m + 1) / 2),
            _ => {}
        }
        (self.medals[i] - m, self.bank - b)
    }

    fn pay(&mut self, i: usize, v: i64) {
        self.medals[i] -= v;
        self.grow(v);
    }

    /// Los ganadores se reparten el banco, que se queda con `left`.
    fn share(&mut self, winners: &[usize], left: i64) -> i64 {
        let each = self.bank / winners.len().max(1) as i64;
        winners.iter().for_each(|i| self.medals[*i] += each);
        self.bank = left;
        each
    }

    /// Batalla por el banco: si empatan todos, no se lo lleva nadie.
    fn battle(&mut self, places: &[usize], round: usize) -> (Vec<usize>, i64) {
        let winners: Vec<usize> = (0..places.len()).filter(|i| places[*i] == 1).collect();
        if winners.len() == places.len() {
            return (vec![], 0);
        }
        let each = self.share(&winners, if round >= 5 { 1000 } else { START });
        (winners, each)
    }

    /// Uno contra todos: se lo lleva quien va solo o se lo reparten los demás.
    fn versus(&mut self, solo: usize, places: &[usize]) -> (Vec<usize>, i64) {
        let alone = places[solo] == 1 && places.iter().enumerate().any(|(i, p)| i != solo && *p != 1);
        let winners: Vec<usize> = if alone { vec![solo] } else { (0..places.len()).filter(|i| *i != solo).collect() };
        let each = self.share(&winners, 1000);
        (winners, each)
    }

    /// Duelo: solo gana algo quien reta, y es la mitad de lo del otro.
    fn duel(&mut self, who: usize, rival: usize, places: &[usize]) -> i64 {
        if places[who] != 1 || places[rival] == 1 {
            return 0;
        }
        let prize = self.medals[rival] / 2;
        self.medals[rival] -= prize;
        self.medals[who] += prize;
        prize
    }

    /// Golpe de suerte: el banco entero, la mitad o nada.
    fn lucky(&mut self, i: usize, l: Luck) -> i64 {
        let prize = match l {
            Luck::All => self.bank,
            Luck::Half => self.bank / 2,
            Luck::Nothing => 0,
        };
        self.medals[i] += prize;
        self.bank = if l == Luck::All { 1000 } else { self.bank - prize };
        prize
    }

    fn last(&self) -> usize {
        (0..self.medals.len()).min_by_key(|i| (self.medals[*i], std::cmp::Reverse(*i))).unwrap_or(0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Luck {
    All,
    Half,
    Nothing,
}

/// El tambor dorado: seis sectores, dos de cada, que se repiten hasta dar la vuelta.
const LUCK: [Luck; 6] = [Luck::All, Luck::Nothing, Luck::Half, Luck::All, Luck::Nothing, Luck::Half];

/// Giro de una rueda: ya se sabe dónde va a parar, y frena como una de verdad.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Spin {
    from: f32,
    turn: f32,
    dur: f32,
    /// Sectores de la rueda.
    n: usize,
}

impl Spin {
    /// Que acabe con el sector `k` de `n` bajo la flecha; `edge` (0 a 1) es en qué parte.
    fn to(now: f32, k: usize, n: usize, edge: f32, laps: f32, dur: f32) -> Self {
        let goal = (k as f32 + 0.06 + 0.88 * edge) / n as f32 * TAU;
        let from = now.rem_euclid(TAU);
        Self { from, turn: laps * TAU + (goal - from).rem_euclid(TAU), dur, n }
    }

    fn at(&self, t: f32) -> f32 {
        let x = (t / self.dur).clamp(0.0, 1.0);
        // Sale lanzada y se pasa mucho rato frenando.
        let a = self.from + self.turn * (1.0 - (1.0 - x).powf(3.4));
        // Al final le cuesta pasar cada clavija: remolonea delante y, al saltarla, corre.
        let slice = TAU / self.n.max(1) as f32;
        let grip = ((x - 0.45) / 0.3).clamp(0.0, 1.0) * 0.8;
        a - grip * slice * (a / slice * TAU).sin() / TAU
    }
}

/// Qué sector está bajo la flecha con la rueda girada `angle`.
fn under(angle: f32, n: usize) -> usize {
    ((angle.rem_euclid(TAU) / TAU * n as f32) as usize).min(n - 1)
}

#[derive(Clone, Copy, Debug, PartialEq, Default)]
enum Step {
    #[default]
    Intro,
    Change,
    /// «Ronda 5»: el plató de frente, antes del primer giro.
    Round,
    Turn,
    Spinning,
    Result,
    /// Desde la ronda 8 elige minijuego quien va último.
    Choose,
    Rival,
    Launch,
    Lucky,
    Luck,
    After,
    Over,
}

#[derive(Resource, Default)]
pub struct Wheel {
    pub money: Money,
    pub round: usize,
    turn: usize,
    sectors: Vec<Sector>,
    angle: f32,
    small: f32,
    spin: Spin,
    landed: usize,
    /// Sector del tambor dorado.
    luck: usize,
    step: Step,
    t: f32,
    offer: Vec<MinigameId>,
    game: Option<MinigameId>,
    rival: usize,
    /// Minijuego que no viene de un sector: banco a rebosar o fin de la prórroga.
    forced: bool,
    over: bool,
}

impl Wheel {
    fn new(n: usize) -> Self {
        Self { money: Money::new(n), round: 1, sectors: wheel(0), angle: TAU / SECTORS as f32 / 2.0, small: TAU / LUCKY_SECTORS as f32 / 2.0, ..default() }
    }

    fn go(&mut self, s: Step) {
        (self.step, self.t) = (s, 0.0);
    }

    fn sector(&self) -> Sector {
        self.sectors[self.landed]
    }

    /// Pasa el turno. Devuelve `true` si cambia la composición de la rueda.
    fn pass(&mut self) -> bool {
        self.turn += 1;
        if self.turn < self.money.medals.len() {
            return false;
        }
        self.turn = 0;
        self.round += 1;
        let changed = stage(self.round) != stage(self.round - 1);
        if changed {
            self.sectors = wheel(stage(self.round));
        }
        changed
    }

    fn overtime(&self) -> bool {
        self.round > ROUNDS
    }

    fn finale(&self) -> Finale {
        Finale { places: places_by(&self.money.medals), details: self.money.medals.iter().map(|m| format!("{} medallas", thousands(*m))).collect() }
    }
}

/// «12 500».
pub fn thousands(v: i64) -> String {
    let s = v.abs().to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) && s.len() > 4 {
            out.push(' ');
        }
        out.push(c);
    }
    if v < 0 { format!("−{out}") } else { out }
}

// ---------------------------------------------------------------- Escena

/// Los avatares, algo más grandes: el tambor es enorme.
const SIZE: f32 = 1.4;

/// Peana de luz de un jugador, que va con él.
#[derive(Component)]
struct Pad(usize);
/// Pila de medallas de un jugador, sobre su peana.
#[derive(Component)]
struct Heap(usize);

/// Sitio de cada cual sobre la tarima: delante y en el centro, quien gira; los demás, detrás en
/// dos alas que dejan libre el hueco del medio.
fn spot(i: usize, turn: usize, n: usize) -> Vec3 {
    if i == turn {
        return Vec3::new(0.0, DECK, 2.5);
    }
    // Puesto entre los que esperan, siempre en el mismo orden.
    let k = (i + n - turn - 1) % n;
    let (side, wing) = if k.is_multiple_of(2) { (-1.0, n / 2) } else { (1.0, (n - 1) / 2) };
    let a = side * (1.25 + 1.5 * ((k / 2) as f32 + 0.5) / wing as f32);
    Vec3::new(a.sin() * 3.5, DECK, a.cos() * 3.4)
}

fn setup(mut s: Stage, mut g: ResMut<Wheel>, mut show: ResMut<Show>, mut mood: ResMut<Mood>, mut painted: Local<usize>) {
    if std::mem::take(&mut s.party.fresh) {
        *g = Wheel::new(s.n());
    }
    mood.cut(GALA);
    let root = s.root();
    let n = s.n();
    *show = Show::new(stage(g.round), g.money.bank);
    (show.angle, show.small) = (g.angle, g.small);
    let mut kids = spin_stage::build(&mut s.kit, &show, n, *painted != n, true);
    *painted = n;
    let kit = &mut s.kit;
    let (glow, gold) = (kit.mats.glow.clone(), kit.mats.gold.clone());
    let pile = kit.cached("pila de medallas", || {
        let mut p = Geo::new();
        for k in 0..12 {
            p.tex(Tex::Metal).cylinder(Vec3::new(0.02 * (k as f32 * 2.1).sin(), k as f32 / 12.0, 0.02 * (k as f32 * 1.3).cos()), 0.2, 1.0 / 13.0, 0.012, if k % 2 == 0 { hex(0xffc83a) } else { hex(0xf0a818) });
        }
        p
    });
    for i in 0..n {
        let c = PLAYER_COLORS[i];
        let ring = kit.cached_kind("peana de luz", i, || {
            let mut d = Geo::new();
            d.lathe(Vec3::ZERO, &[(0.66, 0.0), (0.66, 0.05), (0.52, 0.05), (0.52, 0.0)], 40, c);
            d.lathe(Vec3::ZERO, &[(0.52, 0.02), (0.0, 0.02)], 40, lighten(c, 0.55));
            d
        });
        let pad = kit.commands.spawn((Mesh3d(ring), MeshMaterial3d(glow.clone()), Transform::from_translation(spot(i, g.turn, n)), Pad(i))).id();
        let e = kit.commands.spawn((Mesh3d(pile.clone()), MeshMaterial3d(gold.clone()), Transform::from_xyz(0.78, 0.0, 0.05), Heap(i))).id();
        kit.adopt(pad, &[e]);
        kids.push(pad);
    }
    kit.adopt(root, &kids);
    for i in 0..n {
        s.player(root, i, Transform::from_translation(spot(i, g.turn, n)).with_scale(Vec3::splat(SIZE)), Anim::Idle);
    }
    let (eye, look) = if g.step == Step::Intro { spin_stage::flight(0.0) } else { (WIDE.0, WIDE.1) };
    s.rig.cut_to(eye, look, WIDE.2);
}

/// Monedas que vuelan de un sitio a otro: lo que se gana y lo que se paga.
fn coins(s: &mut Stage, from: Vec3, to: Vec3, n: usize) {
    let mesh = s.kit.cached("moneda del bote", || {
        let mut c = Geo::new();
        c.tex(Tex::Metal).cylinder(Vec3::NEG_Y * 0.03, 0.2, 0.06, 0.015, hex(0xffc83a));
        c
    });
    let gold = s.kit.mats.gold.clone();
    for k in 0..n {
        let r = |x: f32| (rand::random::<f32>() - 0.5) * x;
        let at = |p: Vec3, wide: f32, spin: f32| Transform::from_translation(p + Vec3::new(r(wide), r(wide * 0.6), r(wide))).with_rotation(Quat::from_euler(EulerRot::XYZ, spin + r(2.0), r(6.0), r(3.0)));
        let fly = Fly::new(at(from, 1.0, 0.0), at(to, 0.5, 3.0), 0.75 + r(0.2), 0.45).after(k as f32 * 0.045).vanish();
        s.kit.commands.spawn((Mesh3d(mesh.clone()), MeshMaterial3d(gold.clone()), at(from, 1.0, 0.0), fly, SceneRoot, DespawnOnExit(Screen::Party)));
    }
}

/// De donde salen y adonde van las monedas del bote: la panza de la marquesina.
const VAULT: Vec3 = Vec3::new(0.0, 8.2, 1.2);

/// Pecho de un jugador.
fn chest(i: usize, g: &Wheel) -> Vec3 {
    spot(i, g.turn, g.money.medals.len()) + Vec3::Y * 1.4
}

// ---------------------------------------------------------------- Partida

fn play(mut s: Stage, mut g: ResMut<Wheel>, mut show: ResMut<Show>, mut ticks: Local<(usize, f32)>) {
    let dt = s.time.delta_secs();
    g.t += dt;
    let first = g.t <= dt * 1.5;
    let n = s.n();
    let who = g.turn;
    let pressed = s.presses();
    let tune = Tune::LuckyWheel;
    if let Some(o) = s.back() {
        after(&mut s, &mut g, &o.iter().map(|o| o.place).collect::<Vec<_>>());
        return;
    }
    match g.step {
        Step::Intro => {
            if first {
                s.say(None, "La rueda de la suerte", "Llena el bote, llévatelo y acaba con más medallas", hex(0xd8248c), 6.8);
            }
            // De los rascacielos a la puerta del plató.
            let (eye, look) = spin_stage::flight(g.t / 7.2);
            s.rig.speed = 5.0;
            s.rig.aim(eye, look, FACADE.2);
            if g.t > 7.4 {
                g.go(Step::Round);
            }
        }
        Step::Change => {
            if first {
                let text = match stage(g.round) {
                    1 => "Aparecen el duelo, el golpe de suerte y la mitad. El bote renace con 1000",
                    2 => "Más duelos y más mitades. Ahora elige los minijuegos quien va último",
                    _ => "¡Prórroga! La primera batalla por el banco con ganador termina la partida",
                };
                s.say(None, if g.overtime() { "¡Prórroga!" } else { "¡Cambia la rueda!" }, text, VIOLET, 4.4);
                s.sound(Sfx::Fanfare);
                s.rig.speed = 1.1;
                s.rig.aim(Vec3::new(-6.5, 8.2, 15.0), Vec3::new(0.0, 3.0, 2.0), 0.6);
            }
            if g.t > 4.4 {
                g.go(Step::Round);
            }
        }
        Step::Round => {
            if first {
                s.party.tune = tune;
                s.hush();
                s.sound(Sfx::Bell);
                s.rig.speed = 1.7;
            }
            s.rig.aim(FACADE.0 + Vec3::new(0.0, 0.12, -0.7) * g.t, FACADE.1, FACADE.2);
            if g.t > 2.7 {
                g.go(Step::Turn);
            }
        }
        Step::Turn => {
            if first {
                s.party.tune = tune;
                s.rig.speed = 1.6;
                s.rig.aim(WIDE.0, WIDE.1, WIDE.2);
                s.buzz(who, Haptic::Turn);
s.hush();
            }
            let auto = s.bot(who);
            if g.t > 0.4 && (pressed.contains(&who) || (auto && g.t > 1.3) || g.t > WAIT) {
                // Primero se decide el sector, a partes iguales; luego se gira hasta él.
                g.landed = rand::random_range(0..SECTORS);
                g.spin = Spin::to(g.angle, g.landed, SECTORS, rand::random(), rand::random_range(4..7) as f32, rand::random_range(5.6..7.0));
                s.hush();
                s.sound(Sfx::Whoosh);
                g.go(Step::Spinning);
            }
        }
        Step::Spinning => {
            g.angle = g.spin.at(g.t);
            tick(&mut s, &mut ticks, under(g.angle, SECTORS));
            let k = g.t / g.spin.dur;
            if k < 0.42 {
                // Lanzada: la cámara barre el tambor desde un lado.
                s.rig.speed = 1.3;
                s.rig.aim(Vec3::new(3.6 - 6.0 * k, 7.8, 21.6), Vec3::new(0.0, 5.0, 1.0), 0.7);
            } else {
                // Y luego se va pegando al puntero, para ver si salta la última clavija.
                s.rig.speed = 1.0;
                s.rig.aim(CLOSE.0 - Vec3::new(0.0, 0.7, 2.4) * k.min(1.1), CLOSE.1, CLOSE.2);
            }
            if g.t > g.spin.dur + 0.5 {
                g.angle = g.spin.at(g.spin.dur);
                g.go(Step::Result);
            }
        }
        Step::Result => result(&mut s, &mut g, first),
        Step::Choose => {
            if first {
                let last = g.money.last();
                g.offer = s.ask_minigame(last, "Quien va último decide a qué se juega por el bote");
            }
            if let Some(k) = s.answer() {
                g.game = Some(g.offer[k]);
                g.go(Step::Launch);
            }
        }
        Step::Rival => {
            let rivals: Vec<usize> = (0..n).filter(|i| *i != who).collect();
            if first {
                let cells = rivals.iter().map(|i| Cell::new(s.name(*i)).sub(format!("{} medallas", thousands(g.money.medals[*i]))).color(PLAYER_COLORS[*i])).collect();
                let bot = rivals.iter().enumerate().max_by_key(|(_, i)| g.money.medals[**i]).map_or(0, |x| x.0);
                s.ask(Ask::new(who, "¿A quién retas?", "Si ganas, te llevas la mitad de sus medallas", cells, bot));
            }
            if let Some(k) = s.answer() {
                g.rival = rivals[k];
                let id = s.any(Filter::Duels);
                g.game = Some(id);
                s.launch(id, Some((who, g.rival)));
                g.go(Step::Launch);
                g.t = 1.0;
            }
        }
        Step::Launch => {
            // Lo que llega sin avisar se explica antes.
            let at = if g.forced { 2.6 } else { 0.0 };
            if g.t > at && g.t - dt <= at {
                let versus = !g.forced && g.sector() == Versus;
                let id = match g.game.take() {
                    Some(id) => id,
                    None => s.any(if versus { Filter::OneVsAll } else { Filter::Everyone }),
                };
                s.launch(id, versus.then_some((who, (who + 1) % n)));
            }
        }
        Step::Lucky => {
            if first {
                s.say(Some(who), "¡Golpe de suerte!", "Todo el bote, la mitad… o nada. ¡Gira el tambor dorado!", hex(0xd89a00), 9.0);
                s.sound(Sfx::Fanfare);
                s.buzz(who, Haptic::Turn);
                s.rig.speed = 1.6;
                s.rig.aim(WIDE.0, WIDE.1, WIDE.2);
            }
            if g.t > 0.9 && (pressed.contains(&who) || (s.bot(who) && g.t > 2.0) || g.t > WAIT) {
                g.luck = rand::random_range(0..LUCKY_SECTORS);
                g.spin = Spin::to(g.small, g.luck, LUCKY_SECTORS, rand::random(), 4.0, 5.2);
                s.hush();
                s.sound(Sfx::Whoosh);
                g.go(Step::Luck);
            }
        }
        Step::Luck => {
            g.small = g.spin.at(g.t);
            tick(&mut s, &mut ticks, under(g.small, LUCKY_SECTORS));
            if g.t < g.spin.dur {
                s.rig.speed = 1.0;
                s.rig.aim(CLOSE.0 - Vec3::new(0.0, 0.7, 2.4) * (g.t / g.spin.dur), CLOSE.1, CLOSE.2);
            }
            let end = g.spin.dur + 0.4;
            if g.t >= end && g.t - dt < end {
                let l = LUCK[g.luck % LUCK.len()];
                portrait_shot(&mut s, who);
                let prize = g.money.lucky(who, l);
                let text = match l {
                    Luck::All => format!("{} se lleva el bote entero: {} medallas", s.name(who), thousands(prize)),
                    Luck::Half => format!("{} se lleva medio bote: {} medallas", s.name(who), thousands(prize)),
                    Luck::Nothing => "Esta vez no ha habido suerte".into(),
                };
                s.say(Some(who), if prize > 0 { "¡Qué suerte!" } else { "¡Nada!" }, text, if prize > 0 { MINT } else { GREY }, 3.4);
                s.sound(if prize > 0 { Sfx::Fanfare } else { Sfx::Bad });
                s.buzz(who, if prize > 0 { Haptic::Good } else { Haptic::Bad });
                if prize > 0 {
                    s.party.tune = Tune::Prize(tier(prize));
                    coins(&mut s, VAULT, chest(who, &g), 34);
                }
            }
            if g.t > end + 3.4 {
                next(&mut s, &mut g);
            }
        }
        Step::After => {
            if g.t > 5.0 {
                if g.over { g.go(Step::Over) } else { next(&mut s, &mut g) }
            }
        }
        Step::Over => {
            if first {
                let best = places_by(&g.money.medals).iter().position(|p| *p == 1).unwrap_or(0);
                s.say(Some(best), "¡Se acabó!", format!("{} tiene más medallas que nadie", s.name(best)), GOLD, 5.0);
                s.party.tune = Tune::WheelResults;
                s.sound(Sfx::Fanfare);
            }
            s.rig.speed = 0.8;
            s.rig.aim(Vec3::new(4.0 * (g.t * 0.4).sin(), 7.0, 18.5), Vec3::new(0.0, 5.8, 0.0), 0.66);
            if g.t > 4.6 {
                let f = g.finale();
                s.finish(f);
            }
        }
    }
    let lucky = matches!(g.step, Step::Lucky | Step::Luck);
    show.drum = if lucky { LUCKY } else { stage(g.round) };
    (show.angle, show.small, show.pot) = (g.angle, g.small, g.money.bank);
    let stopped = g.t > g.spin.dur + 0.1;
    show.spinning = matches!(g.step, Step::Spinning | Step::Luck) && !stopped;
    show.flash = match g.step {
        Step::Spinning if stopped => Some(g.landed),
        Step::Result => Some(g.landed),
        Step::Luck if stopped => Some(g.luck),
        _ => None,
    };
    show.big = g.step == Step::Result || g.step == Step::Luck && stopped;
    show.party = matches!(g.step, Step::After | Step::Over) || g.step == Step::Result && g.sector() == Lucky;
}

/// Las clavijas contra la lengüeta: un traqueteo al principio y, al frenar, clacs sueltos.
fn tick(s: &mut Stage, last: &mut (usize, f32), now: usize) {
    let t = s.time.elapsed_secs();
    if last.0 != now && !(0.0..0.05).contains(&(t - last.1)) {
        s.sound(if t - last.1 > 0.2 { Sfx::Shot } else { Sfx::Tick });
        *last = (now, t);
    }
}

/// Contraplano de quien ha girado.
fn portrait_shot(s: &mut Stage, who: usize) {
    let side = if who.is_multiple_of(2) { 1.0 } else { -1.0 };
    s.rig.speed = 2.0;
    s.rig.aim(Vec3::new(side * 2.3, 6.1, 11.4), Vec3::new(-side * 0.15, 5.65, 2.3), 0.52);
}

/// Tamaño del premio, para su fanfarria.
fn tier(prize: i64) -> u8 {
    match prize {
        0..1500 => 0,
        1500..5000 => 1,
        _ => 2,
    }
}

/// Lo que pasa al parar la rueda.
fn result(s: &mut Stage, g: &mut Wheel, first: bool) {
    let who = g.turn;
    let sector = g.sector();
    if first {
        let (mine, bank) = g.money.apply(who, sector);
        if matches!(sector, Bank(_) | Times(_)) {
            // De abajo arriba: quien gira y, detrás, el bote que sube.
            s.rig.speed = 1.8;
            s.rig.aim(Vec3::new(-2.4, 4.9, 14.4), Vec3::new(0.3, 6.9, -4.0), 0.62);
            coins(s, chest(who, g) + Vec3::Y * 1.2, VAULT, (bank / 60).clamp(8, 36) as usize);
        } else {
            portrait_shot(s, who);
        }
        if mine != 0 {
            let (a, b, k) = (VAULT, chest(who, g), (mine.abs() / 14).clamp(6, 30) as usize);
            if mine > 0 { coins(s, a, b, k) } else { coins(s, b, a, k) }
        }
        let name = s.name(who);
        let (title, text) = match sector {
            Bank(v) => (format!("Bote +{v}"), format!("El bote sube a {}", thousands(g.money.bank))),
            Times(k) => (format!("¡Bote ×{k}!"), format!("El bote se dispara hasta {}", thousands(g.money.bank))),
            Win => (format!("+{mine} medallas"), format!("{name} las coge del bote")),
            Lose => (format!("−{} medallas", -mine), format!("{name} paga al bote")),
            Half => ("¡La mitad!".into(), format!("{name} deja {} medallas en el bote", thousands(-mine))),
            Lucky => ("¡Golpe de suerte!".into(), format!("{name} se la juega en el tambor dorado")),
            Battle => ("¡Batalla del banco!".into(), format!("¡Todos a por las {} medallas!", thousands(g.money.bank))),
            Versus => ("¡1 contra todos!".into(), format!("{name} contra el resto por {} medallas", thousands(g.money.bank))),
            Duel => ("¡Duelo!".into(), format!("{name} reta a quien quiera por la mitad de sus medallas")),
        };
        s.say(Some(who), title, text, darken(sector.color(), 0.05), 3.2);
        let good = mine > 0 || bank > 0 && mine == 0;
        s.sound(match sector {
            Battle | Versus | Duel | Lucky => Sfx::Bell,
            _ if good => Sfx::Good,
            _ => Sfx::Bad,
        });
        s.buzz(who, if mine < 0 { Haptic::Bad } else { Haptic::Good });
        if sector == Battle {
            s.party.tune = Tune::BankBattle;
        }
    }
    if g.t < 3.0 {
        return;
    }
    // Banco a rebosar: se juega por él sin esperar.
    if g.money.bank >= CAP && !matches!(sector, Battle | Versus) {
        g.forced = true;
        s.say(None, "¡El bote está a rebosar!", "Minijuego inmediato para vaciarlo", GOLD, 3.0);
        g.go(Step::Launch);
        return;
    }
    match sector {
        Battle if g.round >= 8 => g.go(Step::Choose),
        Battle | Versus => g.go(Step::Launch),
        Duel => g.go(Step::Rival),
        Lucky => g.go(Step::Lucky),
        _ => next(s, g),
    }
}

/// Vuelta de un minijuego: quién se lleva qué.
fn after(s: &mut Stage, g: &mut Wheel, places: &[usize]) {
    let who = g.turn;
    let forced = std::mem::take(&mut g.forced);
    let sector = if forced { Battle } else { g.sector() };
    let names = |s: &Stage, v: &[usize]| v.iter().map(|i| s.name(*i)).collect::<Vec<_>>().join(", ");
    let (title, text, winners, prize) = match sector {
        Duel => {
            let prize = g.money.duel(who, g.rival, places);
            let (a, b) = (s.name(who), s.name(g.rival));
            if prize > 0 {
                (format!("¡Gana {a}!"), format!("Le quita {} medallas a {b}", thousands(prize)), vec![who], prize)
            } else {
                (format!("{b} resiste"), "Todo se queda como estaba".into(), vec![], 0)
            }
        }
        Versus => {
            let (w, each) = g.money.versus(who, places);
            let text = if w == [who] { format!("Se lleva el bote: {} medallas", thousands(each)) } else { format!("Se reparten el bote: {} medallas cada uno", thousands(each)) };
            (if w == [who] { format!("¡{} puede con todos!", s.name(who)) } else { format!("¡El equipo gana a {}!", s.name(who)) }, text, w, each)
        }
        _ => {
            let (w, each) = g.money.battle(places, g.round);
            if w.is_empty() {
                ("¡Empate total!".into(), "Nadie se lleva el bote".into(), w, 0)
            } else {
                // En la prórroga, una batalla con ganador lo decide todo.
                g.over = g.overtime();
                (format!("¡Bote para {}!", names(s, &w)), format!("{} medallas{}", thousands(each), if w.len() > 1 { " cada uno" } else { "" }), w, each)
            }
        }
    };
    if g.round > ROUNDS + EXTRA {
        g.over = true;
    }
    s.rig.speed = 0.7;
    s.rig.aim(Vec3::new(2.6, 8.0, 20.0), Vec3::new(0.0, 5.9, 0.0), 0.66);
    s.say(winners.first().copied().filter(|_| winners.len() == 1), title, text, if winners.is_empty() { GREY } else { MINT }, 4.6);
    s.sound(if winners.is_empty() { Sfx::Bad } else { Sfx::Fanfare });
    if prize > 0 {
        s.party.tune = Tune::Prize(tier(prize));
    }
    for i in winners {
        s.buzz(i, Haptic::Good);
        let to = chest(i, g);
        crate::minigames::burst(&mut s.kit, to + Vec3::Y, hex(0xffc83a), 20, 0.13, 3.6);
        if sector != Duel {
            coins(s, VAULT, to, 22);
        }
    }
    g.go(Step::After);
}

fn next(s: &mut Stage, g: &mut Wheel) {
    let changed = g.pass();
    if g.round > ROUNDS + EXTRA {
        // Diez rondas de prórroga sin batalla: un minijuego reparte lo que queda.
        g.forced = true;
        s.say(None, "¡Última jugada!", "Un minijuego decide quién se lleva el bote", GOLD, 3.0);
        g.go(Step::Launch);
    } else if changed {
        g.go(Step::Change);
    } else {
        g.go(if g.turn == 0 { Step::Round } else { Step::Turn });
    }
}

/// Los jugadores: van a su sitio andando y ponen la cara que toca.
fn alive(
    time: Res<Time>,
    g: Res<Wheel>,
    mut actors: Query<(&crate::minigames::Actor, &mut Transform, &mut AvatarAnim), (Without<Pad>, Without<Heap>)>,
    mut pads: Query<(&Pad, &mut Transform), Without<Heap>>,
    mut heaps: Query<(&Heap, &mut Transform)>,
) {
    let (dt, n) = (time.delta_secs(), g.money.medals.len());
    if n == 0 {
        return;
    }
    for (h, mut t) in &mut heaps {
        let k = g.money.medals.get(h.0).map_or(0.0, |m| (*m as f32 / 2600.0).powf(0.6)).clamp(0.02, 2.2);
        t.scale.y += (k - t.scale.y) * (dt * 5.0).min(1.0);
    }
    let best = places_by(&g.money.medals);
    for (a, mut at, mut anim) in &mut actors {
        let i = a.0;
        let way = spot(i, g.turn, n) - at.translation;
        let far = way.length();
        if far > 0.04 {
            at.translation += way * ((3.4 + far) * dt / far).min(1.0);
        }
        let face = if far > 0.25 { way.x.atan2(way.z) } else { -at.translation.x * 0.06 };
        at.rotation = at.rotation.slerp(Quat::from_rotation_y(face), (dt * 9.0).min(1.0));
        if let Some((_, mut p)) = pads.iter_mut().find(|p| p.0.0 == i) {
            p.translation = at.translation;
        }
        let mine = i == g.turn;
        anim.play(match g.step {
            _ if far > 0.25 => Anim::Run,
            Step::Turn | Step::Lucky if mine => Anim::Wave,
            Step::Spinning | Step::Luck => {
                let k = g.t / g.spin.dur.max(0.1);
                if mine && k < 0.12 { Anim::Slam } else if mine && k > 0.45 { Anim::Fright } else if mine { Anim::LookUp } else { Anim::Think }
            }
            Step::Result if mine => match g.sector() {
                Lose | Half => Anim::Sad,
                _ => Anim::Cheer,
            },
            Step::Round | Step::Intro => if i % 2 == 0 { Anim::Wave } else { Anim::Cheer },
            Step::Over => if best[i] == 1 { Anim::Party } else { Anim::Idle },
            _ => Anim::Idle,
        });
    }
}

#[derive(Component)]
struct NameTag;

/// Los nombres sobre las cabezas, menos en los planos cortos y de presentación. Si son muchos,
/// solo el de quien gira: los demás se reconocen por el color de su peana.
fn names(mut kit: Kit, g: Res<Wheel>, session: Res<Session>, actors: Query<(Entity, &crate::minigames::Actor)>, tags: Query<Entity, With<NameTag>>, mut last: Local<usize>) {
    let show = matches!(g.step, Step::Turn | Step::Spinning | Step::Lucky | Step::Rival | Step::After | Step::Over);
    if show != tags.is_empty() && (!show || *last == g.turn) {
        return;
    }
    *last = g.turn;
    tags.iter().for_each(|e| kit.commands.entity(e).despawn());
    let crowded = session.len() > 4;
    for (e, a) in actors.iter().filter(|(_, a)| show && (!crowded || a.0 == g.turn)) {
        let spec = &session.players[a.0].spec;
        let at = WorldLabel::over(e, 2.1 * SIZE * spec.scale() + 0.12 + 0.42 * (a.0 / 2 % 2) as f32);
        let tag = sign(&mut kit, at, &spec.name, 21.0, Color::WHITE, darken(PLAYER_COLORS[a.0], 0.35));
        kit.commands.entity(tag).insert(NameTag);
    }
}

/// Los diez círculos de las rondas: jugadas, la de ahora y las que faltan.
fn rounds(p: &mut Ui, round: usize, s: f32) {
    p.spawn(Node { column_gap: px(s * 0.34), align_items: AlignItems::Center, ..default() }).with_children(|p| {
        for k in 1..=ROUNDS {
            let (fill, edge) = match k.cmp(&round) {
                std::cmp::Ordering::Less => (hex(0xff8a1e), Color::WHITE),
                std::cmp::Ordering::Equal => (hex(0xffd23a), Color::WHITE),
                std::cmp::Ordering::Greater => (hex(0x2a2f4e), hex(0xaab2d6)),
            };
            p.spawn((
                Node { width: px(s), height: px(s), border: UiRect::all(px(s * 0.13)), border_radius: BorderRadius::MAX, ..default() },
                BackgroundColor(fill),
                BorderColor::all(edge),
            ));
        }
    });
}

fn hud(mut commands: Commands, g: Res<Wheel>, session: Res<Session>, seats: Res<Seats>, question: Res<Question>, mut photos: Photos, old: Query<Entity, With<PartyHud>>, mut last: Local<String>) {
    let waiting = matches!(g.step, Step::Turn | Step::Lucky) && !session.automatic(&seats, g.turn);
    let (hidden, opening) = (g.step == Step::Intro, g.step == Step::Round);
    let key = format!("{:?}{}{}{waiting}{hidden}{opening}{}{}", g.money, g.round, g.turn, question.open(), g.step == Step::Turn);
    redraw(&mut commands, &mut last, key, &old, |p| {
        if hidden {
            return;
        }
        let title = if g.overtime() { format!("Prórroga {} de {EXTRA}", (g.round - ROUNDS).min(EXTRA)) } else { format!("Ronda {}", g.round) };
        if opening {
            // Banda de lado a lado, como la de los concursos.
            p.spawn((Node { border: UiRect::vertical(px(4.0)), flex_direction: FlexDirection::Column, row_gap: px(10.0), ..centered(at(-800.0, 432.0, 2880.0, 158.0)) }, vertical(alpha(Color::WHITE, 0.9), alpha(hex(0xd9dcf6), 0.84)), BorderColor::all(alpha(Color::WHITE, 0.95)), soft_shadow(0.5), Spring::from(0.6))).with_children(|p| {
                stroked(p, &title, Stroke { size: 64.0, fill: hex(0x2f6df2), outline: Color::WHITE, width: 4.0, shadow: Some(alpha(NIGHT, 0.4)) });
                rounds(p, g.round, 34.0);
            });
            return;
        }
        p.spawn((Node { border: UiRect::all(px(RIM)), border_radius: BorderRadius::all(px(18.0)), flex_direction: FlexDirection::Column, row_gap: px(5.0), ..centered(at(20.0, 14.0, 206.0, 76.0)) }, dark_glass(0.78))).with_children(|p| {
            label(p, title, 24.0, Color::WHITE);
            rounds(p, g.round, 14.0);
        });
        // El bote, bien grande.
        p.spawn((Node { border: UiRect::all(px(3.0)), border_radius: BorderRadius::all(px(20.0)), flex_direction: FlexDirection::Column, ..centered(at(20.0, 98.0, 206.0, 92.0)) }, BackgroundColor(alpha(NIGHT, 0.82)), BorderColor::all(GOLD), soft_shadow(0.4))).with_children(|p| {
            label(p, "BOTE", 20.0, hex(0xffe08a));
            label(p, thousands(g.money.bank), 40.0, Color::WHITE);
        });
        // A quién le toca, debajo y no arriba en medio: ahí están la corona y el marcador.
        if g.step == Step::Turn && !question.open() {
            let c = PLAYER_COLORS[g.turn];
            let face = photos.portrait(&session.players[g.turn].spec);
            let name = session.name(g.turn);
            p.spawn((Node { border: UiRect::left(px(8.0)), border_radius: BorderRadius::all(px(20.0)), align_items: AlignItems::Center, column_gap: px(10.0), padding: UiRect::horizontal(px(10.0)), ..at(20.0, 202.0, 252.0, 84.0) }, BackgroundColor(alpha(Color::WHITE, 0.96)), BorderColor::all(c), soft_shadow(0.45), Spring::from(0.5))).with_children(|p| {
                portrait(p, 58.0, c, face);
                p.spawn(Node { flex_direction: FlexDirection::Column, ..default() }).with_children(|p| {
                    p.spawn((Text::new(format!("Gira {name}")), bold((250.0 / (name.chars().count() + 5) as f32).clamp(15.0, 25.0)), TextColor(darken(c, 0.25)), TextLayout::new_with_no_wrap()));
                    p.spawn((Text::new(if waiting { "¡Pulsa tu botón!" } else { "¡A ver qué sale!" }), font(20.0), TextColor(INK), TextLayout::new_with_no_wrap()));
                });
            });
        }
        let mut order: Vec<usize> = (0..session.len()).collect();
        order.sort_by_key(|i| (-g.money.medals[*i], *i));
        let lines: Vec<Line> = order.into_iter().map(|i| Line { who: i, main: thousands(g.money.medals[i]), sub: String::new() }).collect();
        scores(p, &session, &mut photos, &lines, Some(g.turn));
    });
}

fn phones(g: Res<Wheel>, party: Res<Party>, session: Res<Session>, seats: Res<Seats>, mut views: ResMut<PhoneViews>) {
    if g.money.medals.is_empty() {
        return;
    }
    let n = session.len();
    for i in (0..n).filter(|i| seats.0[*i].online()) {
        let mine = i == g.turn && matches!(g.step, Step::Turn | Step::Lucky);
        let mut order: Vec<usize> = (0..n).collect();
        order.sort_by_key(|k| (-g.money.medals[*k], *k));
        let place = order.iter().position(|k| *k == i).map_or(0, |k| k + 1);
        let list = order.iter().map(|k| Cell::new(session.name(*k)).sub(format!("{} medallas", thousands(g.money.medals[*k]))).color(PLAYER_COLORS[*k])).collect();
        views.0[i] = Some(PhoneView::Party {
            title: if mine { "¡Te toca girar!".into() } else { "La rueda de la suerte".into() },
            text: if mine { "Toca el botón o agita el móvil".into() } else { party.line().unwrap_or(format!("Gira {}", session.name(g.turn))) },
            stats: vec![format!("Medallas: {}", thousands(g.money.medals[i])), format!("Vas {place}.º"), format!("Bote: {}", thousands(g.money.bank))],
            sections: if mine { vec![] } else { vec![Section::new("lista", "Clasificación", 1, list)] },
            action: mine.then(|| "¡Girar!".into()),
        });
    }
}

pub fn plugin(app: &mut App) {
    app.init_resource::<Wheel>().init_resource::<Show>();
    install(app, Mode::LuckyWheel, setup, play, (alive, spin_stage::animate, names, hud, phones).chain());
}

#[cfg(test)]
impl Wheel {
    /// Prepara un momento concreto, para las capturas.
    pub fn show(&mut self, round: usize, lucky: bool) {
        (self.round, self.turn) = (round, 1);
        self.sectors = wheel(stage(round));
        (self.money.bank, self.money.medals[0]) = (4300, 2800);
        self.go(if lucky { Step::Lucky } else { Step::Turn });
    }

    pub fn show_round(&mut self, round: usize) {
        self.show(round, false);
        self.turn = 0;
        self.go(Step::Round);
    }

    /// Un giro que acaba en el primer sector de esa clase.
    pub fn show_spin(&mut self, round: usize, s: Sector) {
        self.show(round, false);
        self.landed = self.sectors.iter().position(|x| *x == s).unwrap_or(0);
        self.spin = Spin::to(0.0, self.landed, SECTORS, 0.7, 5.0, 6.0);
        self.go(Step::Spinning);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wheel_has_22_sectors_in_every_stage() {
        for st in 0..4 {
            let w = wheel(st);
            assert_eq!(w.len(), SECTORS, "fase {st}");
            for (s, counts) in MIX {
                assert_eq!(w.iter().filter(|x| **x == s).count(), counts[st], "{s:?} en la fase {st}");
            }
            // Bien intercalada: nunca dos iguales juntos, tampoco al dar la vuelta.
            assert!((0..SECTORS).all(|i| w[i] != w[(i + 1) % SECTORS]), "fase {st}: {w:?}");
        }
        assert_eq!([1, 4, 5, 7, 8, 10, 11, 20].map(stage), [0, 0, 1, 1, 2, 2, 3, 3]);
    }

    #[test]
    fn the_bank_stops_at_99999() {
        let mut m = Money { bank: 40_000, medals: vec![500, 100_000] };
        assert_eq!(m.apply(0, Times(3)), (0, 59_999));
        assert_eq!(m.bank, CAP);
        m.apply(0, Bank(800));
        m.apply(1, Half);
        assert_eq!((m.bank, m.medals[1]), (CAP, 50_000));
    }

    #[test]
    fn sectors_move_the_right_medals() {
        let mut m = Money::new(2);
        assert_eq!(m.apply(0, Win), (300, -300));
        // Con 200 en el banco se los lleva todos y vuelve a 500.
        assert_eq!((m.apply(0, Win), m.bank), ((200, 300), 500));
        m.medals[1] = 120;
        assert_eq!((m.apply(1, Lose), m.medals[1], m.bank), ((-120, 120), 0, 620));
        // La mitad, redondeando hacia arriba.
        m.medals[1] = 301;
        assert_eq!((m.apply(1, Half).0, m.medals[1], m.bank), (-151, 150, 771));
        assert_eq!((m.apply(1, Times(2)).1, m.bank), (771, 1542));
    }

    #[test]
    fn battles_split_the_bank() {
        let mut m = Money { bank: 901, medals: vec![0; 3] };
        assert_eq!(m.battle(&[1, 1, 3], 2), (vec![0, 1], 450));
        assert_eq!((m.bank, m.medals.clone()), (500, vec![450, 450, 0]));
        assert_eq!(m.battle(&[1, 1, 1], 2), (vec![], 0));
        assert_eq!(m.bank, 500, "si empatan todos, no se toca");
        m.battle(&[2, 2, 1], 5);
        assert_eq!((m.bank, m.medals[2]), (1000, 500));
        // Uno contra todos.
        assert_eq!(m.versus(0, &[1, 2, 2]), (vec![0], 1000));
        assert_eq!(m.versus(0, &[2, 1, 1]), (vec![1, 2], 500));
        assert_eq!(m.bank, 1000);
    }

    #[test]
    fn duels_and_luck() {
        let mut m = Money { bank: 900, medals: vec![100, 801] };
        assert_eq!((m.duel(0, 1, &[2, 1]), m.duel(0, 1, &[1, 1])), (0, 0));
        assert_eq!(m.duel(0, 1, &[1, 2]), 400);
        assert_eq!(m.medals, [500, 401]);
        assert_eq!((m.lucky(0, Luck::Half), m.bank), (450, 450));
        assert_eq!((m.lucky(0, Luck::Nothing), m.bank), (0, 450));
        assert_eq!((m.lucky(0, Luck::All), m.bank), (450, 1000));
        assert_eq!(m.last(), 1);
    }

    #[test]
    fn overtime_starts_after_ten_rounds() {
        let mut g = Wheel::new(3);
        let mut changes = vec![];
        while !g.overtime() {
            if g.pass() {
                changes.push(g.round);
            }
        }
        assert_eq!(changes, [5, 8, 11]);
        assert_eq!(g.sectors, wheel(3));
        assert!(!g.sectors.contains(&Duel) && g.sectors.iter().filter(|s| **s == Battle).count() == 4);
    }

    /// El giro acaba justo en el sector decidido y nunca va hacia atrás.
    #[test]
    fn spins_land_where_they_should() {
        for k in 0..SECTORS {
            for edge in [0.0, 0.5, 1.0] {
                let s = Spin::to(37.2, k, SECTORS, edge, 5.0, 6.0);
                assert_eq!(under(s.at(6.0), SECTORS), k);
                let path: Vec<f32> = (0..=120).map(|i| s.at(i as f32 * 0.05)).collect();
                assert!(path.windows(2).all(|w| w[1] >= w[0] - 1e-4));
                // Frena: el último segundo avanza mucho menos que el primero.
                assert!(path[120] - path[100] < (path[20] - path[0]) * 0.1);
            }
        }
    }

    #[test]
    fn numbers_read_well() {
        assert_eq!([500, 1000, 12_500, 99_999].map(thousands), ["500", "1000", "12 500", "99 999"]);
    }
}
