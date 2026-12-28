//! La rueda de la suerte: 22 sectores, un banco común y mucha cara dura. Cada cual gira una
//! vez por ronda; gana quien acabe con más medallas.

use std::f32::consts::{PI, TAU};

use bevy::light::NotShadowCaster;
use bevy::prelude::*;

use super::*;
use crate::minigames::places;
use crate::network::{PhoneView, PhoneViews, Section};
use crate::sky::{Look, Mood};
use crate::textures::Painter;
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
    fn label(self) -> String {
        match self {
            Bank(n) => format!("BANCO +{n}"),
            Times(k) => format!("BANCO ×{k}"),
            Win => "+300".into(),
            Lose => "−300".into(),
            Half => "MITAD".into(),
            Lucky => "SUERTE".into(),
            Battle => "BATALLA".into(),
            Versus => "1 VS TODOS".into(),
            Duel => "DUELO".into(),
        }
    }

    fn color(self) -> Color {
        match self {
            Bank(500) => hex(0x2f8df0),
            Bank(600) => hex(0x2374d8),
            Bank(_) => hex(0x1a58b8),
            Times(2) => hex(0x7a4ce0),
            Times(_) => hex(0x9a32d0),
            Win => hex(0x28a860),
            Lose => hex(0xe0344a),
            Half => hex(0xa81e3c),
            Lucky => hex(0xf0b010),
            Battle => hex(0xf27a1c),
            Versus => hex(0xd8248c),
            Duel => hex(0x0f98a0),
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

/// La rueda pequeña: seis sectores, dos de cada.
const LUCK: [Luck; 6] = [Luck::All, Luck::Nothing, Luck::Half, Luck::All, Luck::Nothing, Luck::Half];

/// Giro de una rueda: ya se sabe dónde va a parar, y frena como una de verdad.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Spin {
    from: f32,
    turn: f32,
    dur: f32,
}

impl Spin {
    /// Que acabe con el sector `k` de `n` bajo la flecha; `edge` (0 a 1) es en qué parte.
    fn to(now: f32, k: usize, n: usize, edge: f32, laps: f32, dur: f32) -> Self {
        let goal = (k as f32 + 0.06 + 0.88 * edge) / n as f32 * TAU;
        let from = now.rem_euclid(TAU);
        Self { from, turn: laps * TAU + (goal - from).rem_euclid(TAU), dur }
    }

    fn at(&self, t: f32) -> f32 {
        let x = (t / self.dur).clamp(0.0, 1.0);
        // Sale lanzada y se pasa mucho rato frenando.
        self.from + self.turn * (1.0 - (1.0 - x).powf(3.4))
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
    step: Step,
    t: f32,
    offer: Vec<MinigameId>,
    game: Option<MinigameId>,
    rival: usize,
    /// Minijuego que no viene de un sector: banco a rebosar o fin de la prórroga.
    forced: bool,
    over: bool,
    faces: [Option<Handle<Image>>; 5],
}

impl Wheel {
    fn new(n: usize) -> Self {
        Self { money: Money::new(n), round: 1, sectors: wheel(0), ..default() }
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

#[derive(Component)]
struct Big;
#[derive(Component)]
struct Small;
/// Montón de medallas: del banco (`None`) o de un jugador.
#[derive(Component)]
struct Heap(Option<usize>);
#[derive(Component)]
struct Pointer;
/// Medallas de cada cual, en la pantalla de su atril.
#[derive(Component)]
struct Screenful;
/// Bombilla del marco: parpadea.
#[derive(Component)]
struct Bulbs(usize);

const HUB: Vec3 = Vec3::new(0.0, 5.0, -3.2);
const RADIUS: f32 = 3.9;

/// Pinta la rueda: sectores de colores con su texto a lo largo del radio.
fn paint(sectors: &[(String, Color)], side: usize) -> Image {
    let n = sectors.len();
    let mut p = Painter::new(side, Color::srgba(1.0, 1.0, 1.0, 0.0));
    let slice = TAU / n as f32;
    let angle = |q: Vec2| q.x.atan2(q.y).rem_euclid(TAU);
    for (k, (_, c)) in sectors.iter().enumerate() {
        // Ángulo desde arriba, en el sentido de las agujas del reloj.
        let mid = (k as f32 + 0.5) * slice;
        let dir = Vec2::new(mid.sin(), mid.cos());
        p.fill_in(dir * 0.5, (dir.abs() * 0.5 + Vec2::splat(slice * 0.55)).min(Vec2::ONE), *c, |q| {
            let off = (angle(q) - mid + PI).rem_euclid(TAU) - PI;
            let r = q.length();
            ((off.abs() - slice / 2.0) * r).max(r - 0.985)
        });
    }
    for (k, (text, c)) in sectors.iter().enumerate() {
        let edge = k as f32 * slice;
        let e = Vec2::new(edge.sin(), edge.cos());
        p.line(&[e * 0.2, e * 0.98], 0.006, Color::srgba(1.0, 1.0, 1.0, 0.85));
        let mid = (k as f32 + 0.5) * slice;
        let dir = Vec2::new(mid.sin(), mid.cos());
        // Se lee de fuera hacia dentro.
        let h = (0.55 / (text.chars().count().max(5) as f32 * 0.8)).min(slice * 0.33).min(0.13);
        let at = dir * 0.66;
        let tilt = PI / 2.0 - mid + PI;
        p.text(text, at + Vec2::new(0.006, -0.008), tilt, h, darken(*c, 0.55));
        p.text(text, at, tilt, h, Color::WHITE);
    }
    p.image()
}

fn spot(i: usize) -> Transform {
    let side = if i.is_multiple_of(2) { -1.0 } else { 1.0 };
    let k = (i / 2) as f32;
    Transform::from_xyz(side * (3.95 + k * 1.22), 0.32, 1.0 + k * 0.3).with_rotation(Quat::from_rotation_y(-side * (0.25 + 0.08 * k)))
}

fn setup(mut s: Stage, mut g: ResMut<Wheel>, mut mood: ResMut<Mood>) {
    if std::mem::take(&mut s.party.fresh) {
        *g = Wheel::new(s.n());
    }
    mood.cut(Look::STAGE);
    let root = s.root();
    let n = s.n();
    let mut kids = studio(&mut s.kit, hex(0x2a3f9a), [hex(0xe9b8d8), hex(0xc987c4)]);
    let now = stage(g.round);
    for k in [now, 4] {
        if g.faces[k].is_none() {
            let list: Vec<(String, Color)> = if k == 4 {
                LUCK.iter().map(|l| match l { Luck::All => ("TODO".into(), hex(0x28a860)), Luck::Half => ("MITAD".into(), hex(0xe08a08)), Luck::Nothing => ("NADA".into(), hex(0x5a6078)) }).collect()
            } else {
                g.sectors.iter().map(|s| (s.label(), s.color())).collect()
            };
            g.faces[k] = Some(s.kit.images.add(paint(&list, if k == 4 { 512 } else { 1024 })));
        }
    }
    let kit = &mut s.kit;
    let mut frame = Geo::new();
    // Marco, poste y peana.
    frame.tex(Tex::Metal).torus_oriented(HUB, Quat::from_rotation_x(PI / 2.0), RADIUS + 0.17, 0.24, hex(0xe8b23c));
    frame.tex(Tex::Wood).cylinder_z(HUB - Vec3::Z * 0.42, RADIUS + 0.3, 0.2, hex(0x7a2f6f));
    for x in [-1.0f32, 1.0] {
        frame.tex(Tex::Metal).tube(&[HUB + Vec3::new(x * 1.4, -1.0, -0.8), Vec3::new(x * 3.4, 0.2, HUB.z - 1.0)], 0.26, hex(0xd99a2c));
    }
    frame.tex(Tex::Velvet).rounded_box(Vec3::new(0.0, 0.2, HUB.z), Vec3::new(4.6, 0.2, 1.7), 0.08, hex(0x8f2a7a));
    kids.push(kit.toy(frame, Transform::IDENTITY));
    let glow = kit.mats.glow.clone();
    for part in 0..2 {
        let mut b = Geo::new();
        for k in (part..36).step_by(2) {
            let a = k as f32 / 36.0 * TAU;
            b.sphere(HUB + Vec3::new(a.sin(), a.cos(), 0.0) * (RADIUS + 0.17) + Vec3::Z * 0.22, 0.1, if part == 0 { hex(0xfff0a8) } else { hex(0xffb0d8) });
        }
        let e = kit.geo(b, &glow, Transform::IDENTITY);
        kit.commands.entity(e).insert((Bulbs(part), NotShadowCaster));
        kids.push(e);
    }
    for (k, r, at) in [(now, RADIUS, HUB), (4, 1.55, Vec3::new(0.0, 2.35, 3.2))] {
        let m = kit.materials.add(StandardMaterial { base_color_texture: g.faces[k].clone(), perceptual_roughness: 0.85, reflectance: 0.15, alpha_mode: AlphaMode::Mask(0.5), ..default() });
        let mesh = kit.meshes.add(Circle::new(r).mesh().resolution(96));
        let e = kit.commands.spawn((Mesh3d(mesh), MeshMaterial3d(m), Transform::from_translation(at))).id();
        let mut hub = Geo::new();
        hub.tex(Tex::Metal).cylinder_z(Vec3::Z * 0.06, r * 0.19, 0.1, hex(0xe8b23c));
        hub.append(&crate::minigames::decor::star(r * 0.13, Color::WHITE), Transform::from_xyz(0.0, 0.0, 0.2));
        // Clavijas entre sector y sector.
        let count = if k == 4 { LUCK.len() } else { SECTORS };
        for j in 0..count {
            let a = j as f32 / count as f32 * TAU;
            hub.tex(Tex::Metal).sphere(Vec3::new(a.sin(), a.cos(), 0.0) * r * 0.965 + Vec3::Z * 0.07, r * 0.017 + 0.02, Color::WHITE);
        }
        let hub = kit.toy(hub, Transform::IDENTITY);
        kit.adopt(e, &[hub]);
        if k == 4 {
            let mut back = Geo::new();
            back.tex(Tex::Metal).torus_oriented(Vec3::ZERO, Quat::from_rotation_x(PI / 2.0), r + 0.08, 0.1, hex(0xe8b23c));
            back.prism(&[Vec2::new(-0.2, r + 0.42), Vec2::new(0.0, r - 0.12), Vec2::new(0.2, r + 0.42)], 0.12, Transform::from_xyz(0.0, 0.0, 0.16), hex(0xe5203c));
            let back = kit.toy(back, Transform::IDENTITY);
            // El marco y la flecha no giran: la rueda va dentro de un soporte.
            let stand = kit.root(Transform::from_translation(at).with_scale(Vec3::splat(1e-3)));
            kit.commands.entity(stand).insert(Small);
            kit.commands.entity(e).insert(Transform::IDENTITY);
            kit.adopt(stand, &[e, back]);
            kids.push(stand);
        } else {
            kit.commands.entity(e).insert(Big);
            kids.push(e);
        }
    }
    let mut arrow = Geo::new();
    arrow.tex(Tex::Plain).prism(&[Vec2::new(-0.36, 0.55), Vec2::new(0.0, -0.45), Vec2::new(0.36, 0.55)], 0.22, Transform::IDENTITY, hex(0xe5203c));
    arrow.sphere(Vec3::new(0.0, 0.5, 0.0), 0.2, hex(0xffd84a));
    let e = kit.toy(arrow, Transform::from_translation(HUB + Vec3::new(0.0, RADIUS + 0.28, 0.42)));
    kit.commands.entity(e).insert(Pointer);
    kids.push(e);
    // Medallas: el montón del banco y una pila por jugador.
    let mut coins = Geo::new();
    for k in 0..70 {
        let (a, r) = (k as f32 * 2.4, (k as f32 / 70.0).sqrt() * 1.15);
        let y = (1.0 - r / 1.2) * 0.85 * (0.6 + 0.4 * (k as f32 * 1.7).sin().abs());
        let mut c = Geo::new();
        c.tex(Tex::Metal).cylinder(Vec3::ZERO, 0.24, 0.07, 0.015, [hex(0xffc83a), hex(0xf4b020), hex(0xffd968)][k % 3]);
        coins.append(&c, Transform::from_xyz(a.cos() * r, y, a.sin() * r).with_rotation(Quat::from_euler(EulerRot::XYZ, 0.5 * (k as f32).sin(), a, 0.5 * (k as f32 * 1.3).cos())));
    }
    let gold = kit.mats.gold.clone();
    let heap = kit.geo(coins, &gold, Transform::from_xyz(0.0, 0.4, HUB.z + 1.9));
    kit.commands.entity(heap).insert(Heap(None));
    kids.push(heap);
    let pile = kit.cached("pila de medallas", || {
        let mut p = Geo::new();
        for k in 0..12 {
            p.tex(Tex::Metal).cylinder(Vec3::new(0.02 * (k as f32 * 2.1).sin(), k as f32 / 12.0, 0.02 * (k as f32 * 1.3).cos()), 0.21, 1.0 / 13.0, 0.012, if k % 2 == 0 { hex(0xffc83a) } else { hex(0xf0a818) });
        }
        p
    });
    for i in 0..n {
        let at = spot(i);
        let c = PLAYER_COLORS[i];
        let mut d = Geo::new();
        d.tex(Tex::Cloth).cylinder(Vec3::NEG_Y * 0.32, 0.72, 0.3, 0.06, c);
        d.tex(Tex::Metal).torus(Vec3::Y * -0.03, 0.68, 0.04, hex(0xe8b23c));
        d.tex(Tex::Wood).rounded_box(Vec3::new(0.0, 0.12, 0.86), Vec3::new(0.5, 0.42, 0.24), 0.06, darken(c, 0.15));
        d.tex(Tex::Plain).rounded_box(Vec3::new(0.0, 0.16, 1.1), Vec3::new(0.34, 0.24, 0.02), 0.02, lighten(c, 0.55));
        kids.push(kit.toy(d, at));
        let e = kit.commands.spawn((Mesh3d(pile.clone()), MeshMaterial3d(gold.clone()), at * Transform::from_xyz(0.18, 0.54, 0.86), Heap(Some(i)))).id();
        kids.push(e);
        sign(kit, WorldLabel::point(at.translation + Vec3::Y * 2.15), &s.session.players[i].spec.name, if n > 4 { 18.0 } else { 23.0 }, Color::WHITE, darken(c, 0.35));
    }
    kit.adopt(root, &kids);
    for i in 0..n {
        s.player(root, i, spot(i), Anim::Idle);
    }
    let (eye, look) = VIEW;
    if g.step == Step::Intro {
        s.rig.cut_to(Vec3::new(-7.0, 2.0, 7.0), HUB, 0.6);
        s.rig.speed = 0.9;
        s.rig.aim(eye, look, 0.6);
    } else {
        s.rig.cut_to(eye, look, 0.6);
        s.rig.speed = 2.6;
    }
}

const VIEW: (Vec3, Vec3) = (Vec3::new(0.0, 5.6, 17.6), Vec3::new(0.0, 4.9, -1.0));

// ---------------------------------------------------------------- Partida

fn play(mut s: Stage, mut g: ResMut<Wheel>, mut ticks: Local<usize>) {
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
                s.say(None, "La rueda de la suerte", "Llena el banco, gánalo en los minijuegos y acaba con más medallas que nadie", hex(0xd8248c), 5.6);
            }
            if g.t > 5.8 {
                s.rig.speed = 2.6;
                g.go(Step::Turn);
            }
        }
        Step::Change => {
            if first {
                let text = match stage(g.round) {
                    1 => "Aparecen el duelo, el golpe de suerte y la mitad. El banco renace con 1000",
                    2 => "Más duelos y más mitades. Ahora elige los minijuegos quien va último",
                    _ => "¡Prórroga! La primera batalla por el banco con ganador termina la partida",
                };
                s.say(None, if g.overtime() { "¡Prórroga!" } else { "¡Cambia la rueda!" }, text, VIOLET, 4.4);
                s.sound(Sfx::Fanfare);
            }
            if g.t > 4.6 {
                g.go(Step::Turn);
            }
        }
        Step::Turn => {
            if first {
                s.party.tune = tune;
                s.rig.aim(VIEW.0, VIEW.1, 0.6);
                s.buzz(who, Haptic::Turn);
                s.say(Some(who), format!("Gira {}", s.name(who)), if s.bot(who) { "¡A ver qué sale!".to_string() } else { "Pulsa tu botón o agita el móvil".into() }, tint(who), 9.0);
            }
            let auto = s.bot(who);
            if g.t > 0.4 && (pressed.contains(&who) || (auto && g.t > 1.3) || g.t > WAIT) {
                // Primero se decide el sector, a partes iguales; luego se gira hasta él.
                g.landed = rand::random_range(0..SECTORS);
                g.spin = Spin::to(g.angle, g.landed, SECTORS, rand::random(), rand::random_range(4..7) as f32, rand::random_range(5.2..6.6));
                s.hush();
                s.sound(Sfx::Whoosh);
                g.go(Step::Spinning);
            }
        }
        Step::Spinning => {
            g.angle = g.spin.at(g.t);
            tick(&mut s, &mut ticks, under(g.angle, SECTORS));
            if g.t > g.spin.dur * 0.55 {
                // De cerca, para ver si salta la última clavija.
                s.rig.aim(Vec3::new(0.0, 6.4, 8.2), HUB + Vec3::Y * 2.1, 0.6);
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
                g.offer = s.ask_minigame(last, "Quien va último decide a qué se juega por el banco");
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
                s.say(Some(who), "¡Golpe de suerte!", "Todo el banco, la mitad… o nada. ¡Gira la rueda pequeña!", hex(0xd89a00), 9.0);
                s.sound(Sfx::Fanfare);
                s.buzz(who, Haptic::Turn);
                s.rig.aim(Vec3::new(0.0, 3.4, 10.4), Vec3::new(0.0, 2.7, 0.0), 0.6);
            }
            if g.t > 0.6 && (pressed.contains(&who) || (s.bot(who) && g.t > 2.0) || g.t > WAIT) {
                g.landed = rand::random_range(0..LUCK.len());
                g.spin = Spin::to(g.small, g.landed, LUCK.len(), rand::random(), 4.0, 4.6);
                s.hush();
                s.sound(Sfx::Whoosh);
                g.go(Step::Luck);
            }
        }
        Step::Luck => {
            g.small = g.spin.at(g.t);
            tick(&mut s, &mut ticks, under(g.small, LUCK.len()));
            let end = g.spin.dur + 0.4;
            if g.t >= end && g.t - dt < end {
                let l = LUCK[g.landed];
                let prize = g.money.lucky(who, l);
                let text = match l {
                    Luck::All => format!("{} se lleva el banco entero: {} medallas", s.name(who), thousands(prize)),
                    Luck::Half => format!("{} se lleva medio banco: {} medallas", s.name(who), thousands(prize)),
                    Luck::Nothing => "Esta vez no ha habido suerte".into(),
                };
                s.say(Some(who), if prize > 0 { "¡Qué suerte!" } else { "¡Nada!" }, text, if prize > 0 { MINT } else { GREY }, 3.4);
                s.sound(if prize > 0 { Sfx::Fanfare } else { Sfx::Bad });
                s.buzz(who, if prize > 0 { Haptic::Good } else { Haptic::Bad });
                if prize > 0 {
                    s.party.tune = Tune::Prize(tier(prize));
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
            if g.t > 4.6 {
                let f = g.finale();
                s.finish(f);
            }
        }
    }
}

/// Las clavijas contra la lengüeta.
fn tick(s: &mut Stage, last: &mut usize, now: usize) {
    if *last != now {
        *last = now;
        s.sound(Sfx::Tick);
    }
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
        s.rig.aim(VIEW.0, VIEW.1, 0.6);
        let (mine, bank) = g.money.apply(who, sector);
        let name = s.name(who);
        let (title, text) = match sector {
            Bank(v) => (format!("Banco +{v}"), format!("El banco sube a {}", thousands(g.money.bank))),
            Times(k) => (format!("¡Banco ×{k}!"), format!("El banco se dispara hasta {}", thousands(g.money.bank))),
            Win => (format!("+{mine} medallas"), format!("{name} las coge del banco")),
            Lose => (format!("−{} medallas", -mine), format!("{name} paga al banco")),
            Half => ("¡La mitad!".into(), format!("{name} deja {} medallas en el banco", thousands(-mine))),
            Lucky => ("¡Golpe de suerte!".into(), format!("{name} se la juega en la rueda pequeña")),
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
        s.say(None, "¡El banco está a rebosar!", "Minijuego inmediato para vaciarlo", GOLD, 3.0);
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
            let text = if w == [who] { format!("Se lleva el banco: {} medallas", thousands(each)) } else { format!("Se reparten el banco: {} medallas cada uno", thousands(each)) };
            (if w == [who] { format!("¡{} puede con todos!", s.name(who)) } else { format!("¡El equipo gana a {}!", s.name(who)) }, text, w, each)
        }
        _ => {
            let (w, each) = g.money.battle(places, g.round);
            if w.is_empty() {
                ("¡Empate total!".into(), "Nadie se lleva el banco".into(), w, 0)
            } else {
                // En la prórroga, una batalla con ganador lo decide todo.
                g.over = g.overtime();
                (format!("¡Banco para {}!", names(s, &w)), format!("{} medallas{}", thousands(each), if w.len() > 1 { " cada uno" } else { "" }), w, each)
            }
        }
    };
    if g.round > ROUNDS + EXTRA {
        g.over = true;
    }
    s.say(winners.first().copied().filter(|_| winners.len() == 1), title, text, if winners.is_empty() { GREY } else { MINT }, 4.6);
    s.sound(if winners.is_empty() { Sfx::Bad } else { Sfx::Fanfare });
    if prize > 0 {
        s.party.tune = Tune::Prize(tier(prize));
    }
    for i in winners {
        s.buzz(i, Haptic::Good);
        crate::minigames::burst(&mut s.kit, spot(i).translation + Vec3::Y * 2.2, hex(0xffc83a), 26, 0.13, 3.6);
    }
    g.go(Step::After);
}

fn next(s: &mut Stage, g: &mut Wheel) {
    let changed = g.pass();
    if g.round > ROUNDS + EXTRA {
        // Diez rondas de prórroga sin batalla: un minijuego reparte lo que queda.
        g.forced = true;
        s.say(None, "¡Última jugada!", "Un minijuego decide quién se lleva el banco", GOLD, 3.0);
        g.go(Step::Launch);
    } else if changed {
        g.go(Step::Change);
        s.restage();
    } else {
        g.go(Step::Turn);
    }
}

fn alive(
    time: Res<Time>,
    g: Res<Wheel>,
    mut parts: Query<(&mut Transform, Has<Big>, Option<&Heap>, Option<&Bulbs>, Option<&Children>), Or<(With<Big>, With<Heap>, With<Bulbs>, With<Small>)>>,
    mut pointer: Query<&mut Transform, (With<Pointer>, Without<Big>, Without<Heap>, Without<Bulbs>, Without<Small>)>,
    mut inner: Query<&mut Transform, (Without<Pointer>, Without<Big>, Without<Heap>, Without<Bulbs>, Without<Small>, With<ChildOf>)>,
    mut actors: Query<(&crate::minigames::Actor, &mut AvatarAnim)>,
    screens: Query<Entity, With<Screenful>>,
    mut kit: Kit,
    mut shown: Local<Vec<i64>>,
) {
    if *shown != g.money.medals || screens.is_empty() {
        shown.clone_from(&g.money.medals);
        screens.iter().for_each(|e| kit.commands.entity(e).despawn());
        for (i, m) in shown.iter().enumerate() {
            let at = spot(i).transform_point(Vec3::new(0.0, 0.16, 1.13));
            let e = sign(&mut kit, WorldLabel::point(at), &thousands(*m), if shown.len() > 4 { 17.0 } else { 21.0 }, darken(PLAYER_COLORS[i], 0.4), Color::WHITE);
            kit.commands.entity(e).insert(Screenful);
        }
    }
    let (now, dt) = (time.elapsed_secs(), time.delta_secs());
    let near = (dt * 5.0).min(1.0);
    for (mut t, big, heap, bulbs, kids) in &mut parts {
        if big {
            t.rotation = Quat::from_rotation_z(g.angle);
        } else if let Some(h) = heap {
            let k = match h.0 {
                None => (g.money.bank as f32 / 1200.0).cbrt().clamp(0.25, 3.2),
                Some(i) => g.money.medals.get(i).map_or(0.0, |m| (*m as f32 / 2600.0).powf(0.6)).clamp(0.02, 2.4),
            };
            let want = if h.0.is_none() { Vec3::splat(k) } else { Vec3::new(1.0, k, 1.0) };
            t.scale = t.scale.lerp(want, near);
        } else if let Some(b) = bulbs {
            let speed = if g.step == Step::Spinning { 9.0 } else { 2.4 };
            t.scale = Vec3::splat(if (now * speed) as usize % 2 == b.0 { 1.0 } else { 0.985 });
            t.translation.z = if (now * speed) as usize % 2 == b.0 { 0.06 } else { -0.12 };
        } else {
            let show = matches!(g.step, Step::Lucky | Step::Luck);
            t.scale = t.scale.lerp(Vec3::splat(if show { 1.0 } else { 1e-3 }), near);
            if let Some(wheel) = kids.and_then(|k| k.first())
                && let Ok(mut w) = inner.get_mut(*wheel)
            {
                w.rotation = Quat::from_rotation_z(g.small);
            }
        }
    }
    if let Ok(mut p) = pointer.single_mut() {
        // La lengüeta salta con cada clavija.
        let f = (g.angle.rem_euclid(TAU) / TAU * SECTORS as f32).fract();
        let kick = if g.step == Step::Spinning { (1.0 - f * 4.0).max(0.0) * 0.45 } else { 0.0 };
        p.rotation = Quat::from_rotation_z(kick);
    }
    for (a, mut anim) in &mut actors {
        let mine = a.0 == g.turn;
        anim.play(match g.step {
            Step::Turn | Step::Lucky if mine => Anim::Wave,
            Step::Spinning | Step::Luck => if mine { Anim::Fright } else { Anim::LookUp },
            Step::Result if mine => match g.sector() {
                Lose | Half => Anim::Sad,
                _ => Anim::Cheer,
            },
            Step::Over => if places(&g.money.medals.iter().map(|m| -m).collect::<Vec<_>>())[a.0] == 1 { Anim::Party } else { Anim::Idle },
            _ => Anim::Idle,
        });
    }
}

fn hud(mut commands: Commands, g: Res<Wheel>, session: Res<Session>, seats: Res<Seats>, question: Res<Question>, mut photos: Photos, old: Query<Entity, With<PartyHud>>, mut last: Local<String>) {
    let waiting = matches!(g.step, Step::Turn | Step::Lucky) && !session.automatic(&seats, g.turn);
    let hidden = g.step == Step::Intro;
    let key = format!("{:?}{}{}{waiting}{hidden}{}", g.money, g.round, g.turn, question.open());
    redraw(&mut commands, &mut last, key, &old, |p| {
        if hidden {
            return;
        }
        corner(p, if g.overtime() { format!("Prórroga {} de {EXTRA}", (g.round - ROUNDS).min(EXTRA)) } else { format!("Ronda {} de {ROUNDS}", g.round) });
        // El banco, bien grande.
        p.spawn((Node { border: UiRect::all(px(3.0)), border_radius: BorderRadius::all(px(20.0)), flex_direction: FlexDirection::Column, ..centered(at(20.0, 76.0, 206.0, 96.0)) }, BackgroundColor(alpha(NIGHT, 0.82)), BorderColor::all(GOLD), soft_shadow(0.4))).with_children(|p| {
            label(p, "BANCO", 21.0, hex(0xffe08a));
            label(p, thousands(g.money.bank), 42.0, Color::WHITE);
        });
        let mut order: Vec<usize> = (0..session.len()).collect();
        order.sort_by_key(|i| (-g.money.medals[*i], *i));
        let lines: Vec<Line> = order.into_iter().map(|i| Line { who: i, main: thousands(g.money.medals[i]), sub: String::new() }).collect();
        scores(p, &session, &mut photos, &lines, Some(g.turn));
        if waiting && !question.open() {
            hint(p, "¡Pulsa tu botón para girar la rueda!");
        }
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
            stats: vec![format!("Medallas: {}", thousands(g.money.medals[i])), format!("Vas {place}.º"), format!("Banco: {}", thousands(g.money.bank))],
            sections: if mine { vec![] } else { vec![Section::new("lista", "Clasificación", 1, list)] },
            action: mine.then(|| "¡Girar!".into()),
        });
    }
}

pub fn plugin(app: &mut App) {
    app.init_resource::<Wheel>();
    install(app, Mode::LuckyWheel, setup, play, (alive, hud, phones).chain());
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
                assert!(path.windows(2).all(|w| w[1] >= w[0]));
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
