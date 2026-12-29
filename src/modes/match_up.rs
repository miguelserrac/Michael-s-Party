//! Emparejados: juego de memoria en una plaza con 24 paseantes de camiseta negra. Se destapan de
//! dos en dos; si casan los colores, puntos y se sigue; si no, un corazón menos.

use std::f32::consts::PI;

use bevy::window::PrimaryWindow;
use rand::seq::IndexedRandom;

use super::friend_connection::{HeartIcon, heart_node, puffy};
use super::*;
use crate::avatar::anim::AvatarParts;
use crate::input::{KEYS, Nav, Pick};
use crate::minigames::decor::*;
use crate::network::{PhoneView, PhoneViews, Section};
use crate::sky::{Look, Mood};
use crate::storage::{Records, improve};
use crate::ui::scenery::MainCamera;

// ---------------------------------------------------------------- Reglas

pub const CARDS: usize = 24;
const PAIRS: usize = CARDS / 2;
/// Azul, rojo, verde, amarillo, morado y platino: dos parejas de cada.
const COLORS: usize = 6;
const PLATINUM: u8 = 5;
const HEARTS: u32 = 3;
/// Con estas parejas por formar, la cosa se pone seria.
const LAST: usize = 3;

fn color_name(c: u8) -> &'static str {
    ["azul", "rojo", "verde", "amarillo", "morado", "platino"][c as usize % COLORS]
}

/// Ropa de cada color en `spec::OUTFITS`.
fn outfit(c: u8) -> u8 {
    [0, 1, 2, 3, 4, 12][c as usize % COLORS]
}
/// Sin destapar: camiseta negra con interrogación. No es ropa del probador: se cose encima.
const HIDDEN: u8 = u8::MAX;
/// Lo que llevan debajo, y su aspecto en los retratos, donde no hay costura que valga.
const UNDER: u8 = 12;
const SHADE: u8 = 8;

fn tone(c: u8) -> Color {
    if c == PLATINUM { hex(0x9fc4e6) } else { hex(spec::OUTFITS[outfit(c) as usize]) }
}

/// Puntos de una pareja: lo que vale y el extra por ir encadenada a la anterior.
fn worth(color: u8, last: Option<u8>) -> (u32, u32) {
    let base = if color == PLATINUM { 4 } else { 2 };
    let extra = match last {
        None => 0,
        Some(l) if l == color => 4,
        Some(_) => 1,
    };
    (base, extra)
}

/// Rondas que se abren con un duelo.
fn duel_round(r: u32) -> bool {
    matches!(r, 3 | 6 | 9)
}

/// Lo que recuerda la CPU de cada color que ve, según su nivel.
fn memory(d: Difficulty) -> f32 {
    d.pick(0.30, 0.55, 0.85)
}

/// Qué ha salido al destapar a la segunda persona.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Verdict {
    Pair { base: u32, extra: u32 },
    Miss { left: u32 },
}

type Known = [Option<u8>; CARDS];

/// La partida, sin nada de la escena.
#[derive(Clone, Default)]
struct Match {
    colors: Vec<u8>,
    /// Quién se llevó a cada personaje.
    taken: Vec<Option<usize>>,
    /// Destapados ahora mismo, por orden.
    up: Vec<usize>,
    turn: usize,
    /// Quién empieza cada ronda.
    lead: usize,
    round: u32,
    hearts: u32,
    extra: [u32; 2],
    score: [u32; 2],
    pairs: [usize; 2],
    /// Color de la pareja que se acaba de formar en este turno.
    last: Option<u8>,
    /// Lo que recuerda cada uno, si es una CPU.
    known: Vec<Known>,
}

impl Match {
    fn deal(rng: &mut impl Rng) -> Self {
        let mut colors: Vec<u8> = (0..CARDS).map(|k| (k / 4) as u8).collect();
        colors.shuffle(rng);
        let lead = rng.random_range(0..2);
        Self { colors, taken: vec![None; CARDS], turn: lead, lead, round: 1, hearts: HEARTS, known: vec![[None; CARDS]; 2], ..default() }
    }

    fn left(&self) -> usize {
        PAIRS - self.pairs[0] - self.pairs[1]
    }

    fn free(&self, k: usize) -> bool {
        k < CARDS && self.taken[k].is_none() && !self.up.contains(&k)
    }

    fn choices(&self) -> Vec<usize> {
        (0..CARDS).filter(|k| self.free(*k)).collect()
    }

    /// Destapa a alguien. Las CPU lo recuerdan, o no, según su memoria.
    fn uncover(&mut self, k: usize, recall: f32, rng: &mut impl Rng) -> bool {
        if self.up.len() >= 2 || !self.free(k) {
            return false;
        }
        self.up.push(k);
        for m in &mut self.known {
            if rng.random::<f32>() < recall {
                m[k] = Some(self.colors[k]);
            }
        }
        true
    }

    /// ¿Casan los dos destapados? Reparte puntos o quita un corazón.
    fn resolve(&mut self) -> Verdict {
        let [a, b] = self.up[..] else { return Verdict::Miss { left: self.hearts } };
        self.up.clear();
        let c = self.colors[a];
        if c != self.colors[b] {
            self.last = None;
            self.hearts = self.hearts.saturating_sub(1);
            return Verdict::Miss { left: self.hearts };
        }
        let (base, extra) = worth(c, self.last);
        (self.taken[a], self.taken[b]) = (Some(self.turn), Some(self.turn));
        self.score[self.turn] += base + extra;
        self.pairs[self.turn] += 1;
        self.last = Some(c);
        Verdict::Pair { base, extra }
    }

    /// Pasa el turno. Devuelve si empieza otra ronda.
    fn pass(&mut self) -> bool {
        self.turn = 1 - self.turn;
        let new = self.turn == self.lead;
        self.round += new as u32;
        self.refill();
        new
    }

    fn refill(&mut self) {
        (self.hearts, self.last) = (HEARTS + self.extra[self.turn], None);
        self.up.clear();
    }

    /// A quién destapa la CPU: si recuerda una pareja, la mejor; si no, a alguien nuevo.
    fn choose(&self, who: usize, rng: &mut impl Rng) -> usize {
        let m = &self.known[who];
        let free = self.choices();
        let fresh: Vec<usize> = free.iter().copied().filter(|k| m[*k].is_none()).collect();
        let sure = match self.up.first() {
            Some(first) => free.iter().copied().find(|k| m[*k] == Some(self.colors[*first])),
            None => free
                .iter()
                .copied()
                .filter(|k| m[*k].is_some() && free.iter().any(|j| j != k && m[*j] == m[*k]))
                .max_by_key(|k| m[*k].map(|c| { let (a, b) = worth(c, self.last); a + b })),
        };
        sure.or_else(|| fresh.choose(rng).copied()).or_else(|| free.choose(rng).copied()).unwrap_or(0)
    }

    fn finale(&self) -> Finale {
        Finale { places: places_by(&self.score), details: [0, 1].map(|i| format!("{} y {}", plural(self.score[i] as usize, "punto"), plural(self.pairs[i], "pareja"))).into() }
    }
}

// ---------------------------------------------------------------- Paseo

/// Sitios de la plaza, al tresbolillo: hay seis más que paseantes, y se pasa de uno a otro
/// vecino que esté libre. Así nadie choca ni tapa a nadie.
const ROWS: [usize; 4] = [8, 7, 8, 7];
const SPOTS: usize = 30;
const STEP_X: f32 = 1.66;
const STEP_Z: f32 = 1.75;
/// Distancia entre vecinos: el de al lado y los de las filas contiguas.
const NEAR: f32 = 2.0;
const PACE: f32 = 0.8;
/// Cuántos andan a la vez.
const MOVERS: usize = 7;
const SIZE: f32 = 1.22;

fn spot_at(k: usize) -> Vec3 {
    let mut k = k;
    for (r, n) in ROWS.into_iter().enumerate() {
        if k < n {
            return Vec3::new((k as f32 - (n as f32 - 1.0) / 2.0) * STEP_X, 0.0, (r as f32 - 1.5) * STEP_Z);
        }
        k -= n;
    }
    Vec3::ZERO
}

#[derive(Clone, Debug)]
struct Walk {
    at: usize,
    to: Option<usize>,
    /// Parte del camino ya andada.
    k: f32,
    wait: f32,
    yaw: f32,
}

impl Walk {
    fn place(&self) -> Vec3 {
        let a = spot_at(self.at);
        self.to.map_or(a, |b| a.lerp(spot_at(b), self.k))
    }
}

fn spread(rng: &mut impl Rng) -> Vec<Walk> {
    let mut spots: Vec<usize> = (0..SPOTS).collect();
    spots.shuffle(rng);
    spots.into_iter().take(CARDS).map(|at| Walk { at, to: None, k: 0.0, wait: rng.random_range(0.3..4.0), yaw: 0.0 }).collect()
}

/// Un instante de paseo. `gone`: ya no están en la plaza; `still`: se paran a que los miren.
fn stroll(walks: &mut [Walk], gone: &[bool], still: &[bool], dt: f32, rng: &mut impl Rng) {
    for i in 0..walks.len() {
        if gone[i] {
            continue;
        }
        let mut facing = 0.0;
        if !still[i] {
            if let Some(b) = walks[i].to {
                let d = spot_at(b) - spot_at(walks[i].at);
                facing = d.x.atan2(d.z);
                walks[i].k += PACE * dt / d.length();
                if walks[i].k >= 1.0 {
                    walks[i] = Walk { at: b, to: None, k: 0.0, wait: rng.random_range(1.4..5.5), yaw: walks[i].yaw };
                }
            } else {
                walks[i].wait -= dt;
                if walks[i].wait <= 0.0 {
                    let busy = |s: usize| (0..walks.len()).any(|j| !gone[j] && (walks[j].at == s || walks[j].to == Some(s)));
                    let here = spot_at(walks[i].at);
                    let open: Vec<usize> = (0..SPOTS).filter(|s| spot_at(*s).distance(here) < NEAR && !busy(*s)).collect();
                    let moving = walks.iter().zip(gone).filter(|(w, g)| !**g && w.to.is_some()).count();
                    if moving < MOVERS && let Some(s) = open.choose(rng) {
                        walks[i].to = Some(*s);
                    } else {
                        walks[i].wait = rng.random_range(0.4..1.5);
                    }
                }
            }
        }
        // Gira por el lado corto.
        let turn = (facing - walks[i].yaw + PI).rem_euclid(TAU) - PI;
        walks[i].yaw += turn * (1.0 - (-7.0 * dt).exp());
    }
}

/// Grada de cada jugador, donde celebran sus parejas: de cuatro en cuatro.
fn seat_at(who: usize, j: usize) -> Transform {
    let side = if who == 0 { -1.0 } else { 1.0 };
    let (row, col) = ((j / 4) as f32, (j % 4) as f32);
    let local = Vec3::new((col - 1.5) * 0.72, 0.34 + 0.34 * row, 1.55 - 0.68 * row);
    stand_at(who) * Transform::from_translation(local).with_rotation(Quat::from_rotation_y(-side * 0.1)).with_scale(Vec3::splat(0.72))
}

fn stand_at(who: usize) -> Transform {
    let side = if who == 0 { -1.0 } else { 1.0 };
    Transform::from_xyz(side * 8.55, 0.0, -2.2).with_rotation(Quat::from_rotation_y(-side * 0.42))
}

// ---------------------------------------------------------------- Partida

/// Lo que tiene una persona para señalar, y lo que se espera a quien ya dejó pasar una.
const LIMIT: f32 = 25.0;
const NAP: f32 = 6.0;

#[derive(Clone, Copy, Debug, PartialEq, Default)]
enum Step {
    #[default]
    Intro,
    /// Se anuncia el duelo de las rondas 3, 6 y 9.
    Duel,
    Launch,
    Prize,
    Turn,
    /// Señala a alguien: al primero o al segundo.
    Choose,
    /// Se le ve la camiseta.
    Show,
    Verdict,
    /// Sin corazones.
    Pass,
    End,
}

#[derive(Resource, Default)]
pub struct Plaza {
    m: Match,
    cast: Vec<AvatarSpec>,
    walks: Vec<Walk>,
    /// Personajes con el color a la vista.
    bare: Vec<usize>,
    /// Orden de llegada a cada grada.
    seated: [Vec<usize>; 2],
    cursor: usize,
    /// Mostrar el cursor: señala alguien desde el PC.
    pointing: bool,
    due: f32,
    asleep: [bool; 2],
    verdict: Option<(Verdict, [usize; 2])>,
    record: bool,
    step: Step,
    t: f32,
}

impl Plaza {
    fn new(players: &[AvatarSpec], rng: &mut impl Rng) -> Self {
        // Los de la mesa miran desde fuera: en la plaza sería un lío.
        let cast = crowd(players, players.len() + CARDS, rng).split_off(players.len());
        Self { m: Match::deal(rng), cast, walks: spread(rng), ..default() }
    }

    fn go(&mut self, s: Step) {
        (self.step, self.t) = (s, 0.0);
    }

    /// Color que se le ve, o `HIDDEN`.
    fn shirt(&self, k: usize) -> u8 {
        if self.bare.contains(&k) || self.m.taken[k].is_some() { self.m.colors[k] } else { HIDDEN }
    }

    /// Su retrato, para la tele y el móvil.
    fn look(&self, k: usize) -> AvatarSpec {
        let c = self.shirt(k);
        AvatarSpec { outfit: if c == HIDDEN { SHADE } else { outfit(c) }, height: 2, ..self.cast[k].clone() }
    }

    fn name(&self, k: usize) -> &str {
        &self.cast[k].name
    }

    fn limit(&self) -> f32 {
        if self.asleep[self.m.turn] { NAP } else { LIMIT }
    }

    /// Vecino más natural del cursor en una dirección de la pantalla.
    fn nudge(&self, dir: Vec2) -> usize {
        let flat = |k: usize| { let p = self.walks[k].place(); Vec2::new(p.x, p.z) };
        let from = flat(self.cursor);
        self.m.choices().into_iter().filter(|k| *k != self.cursor).filter_map(|k| {
            let d = flat(k) - from;
            let ahead = d.dot(dir);
            (ahead > 0.35).then_some((k, ahead + 2.2 * d.perp_dot(dir).abs()))
        }).min_by(|a, b| a.1.total_cmp(&b.1)).map_or(self.cursor, |x| x.0)
    }
}

// ---------------------------------------------------------------- Escena

/// Personaje de la plaza, con el color que lleva a la vista.
#[derive(Component)]
struct Doll {
    card: usize,
    shirt: u8,
}
/// Recién llegado: falta coserle la camiseta de su color.
#[derive(Component)]
struct Sew {
    shirt: u8,
    girl: bool,
}
/// Aro y flecha sobre quien se señala.
#[derive(Component)]
struct Cursor;
/// Paloma que da vueltas sobre la plaza.
#[derive(Component)]
struct Dove(f32);

/// Los huesos que llevan la camiseta: el torso y los dos brazos.
fn bones(p: &AvatarParts) -> [Entity; 3] {
    [p.torso, p.arms[0], p.arms[1]]
}

const EYE: Vec3 = Vec3::new(0.0, 9.6, 13.4);
const LOOK: Vec3 = Vec3::new(0.0, 1.0, -0.75);
const FOV: f32 = 0.6;

/// Cuerpo de la camiseta, algo más holgado que la ropa de debajo. `y`, ancho y fondo.
fn tee(girl: bool, c: Color) -> Geo {
    const ROWS: [(f32, f32, f32); 9] = [
        (0.466, 0.086, 0.086), (0.444, 0.126, 0.106), (0.400, 0.192, 0.130), (0.335, 0.210, 0.147), (0.25, 0.196, 0.150),
        (0.16, 0.174, 0.138), (0.09, 0.178, 0.141), (0.02, 0.188, 0.147), (-0.035, 0.186, 0.146),
    ];
    let mut g = Geo::new();
    g.tex(Tex::Cloth).surface(
        36,
        24,
        true,
        |u, v| {
            let k = v * 8.0;
            let i = (k as usize).min(7);
            let ((y0, x0, z0), (y1, x1, z1)) = (ROWS[i], ROWS[i + 1]);
            let mix = |a: f32, b: f32| a + (b - a) * (k - i as f32);
            // Las chicas, con la cintura más marcada, como su cuerpo.
            let slim = if girl { 0.95 } else { 1.0 };
            let a = u * TAU;
            Vec3::new(a.cos() * mix(x0, x1) * slim, mix(y0, y1), a.sin() * mix(z0, z1))
        },
        |_, _| c,
    );
    g.torus_oriented(Vec3::new(0.0, 0.458, 0.004), Quat::from_rotation_x(0.16), 0.086, 0.014, lighten(c, 0.1));
    g
}

fn sleeve(c: Color) -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Cloth).capsule(Vec3::ZERO, Vec3::NEG_Y * 0.10, 0.075, 0.074, c);
    g.lathe(Vec3::NEG_Y * 0.19, &[(0.055, 0.006), (0.078, 0.0), (0.081, 0.012), (0.074, 0.09)], 24, c);
    g
}

/// Lo que va pintado en la camiseta: interrogación, estrella de platino o corazón.
fn badge(shirt: u8) -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Lamp);
    if shirt == HIDDEN {
        for back in [false, true] {
            let mut q = Geo::new();
            q.tex(Tex::Lamp);
            let hook: Vec<Vec3> = (0..=10).map(|k| {
                let a = 2.95 - k as f32 * 0.42;
                Vec3::new(a.cos() * 0.074, 0.305 + a.sin() * 0.068, 0.149)
            }).chain([Vec3::new(0.0, 0.205, 0.145), Vec3::new(0.0, 0.168, 0.141)]).collect();
            q.tube(&hook, 0.024, Color::WHITE);
            q.sphere(Vec3::new(0.0, 0.095, 0.136), 0.032, Color::WHITE);
            g.append(&q, Transform::from_rotation(Quat::from_rotation_y(if back { PI } else { 0.0 })));
        }
    } else if shirt == PLATINUM {
        g.prism(&star_outline(5, 0.1, 0.047), 0.03, Transform::from_xyz(0.0, 0.265, 0.148), Color::WHITE);
    } else {
        g.prism(&heart_outline(0.07), 0.03, Transform::from_xyz(0.0, 0.265, 0.13), Color::WHITE);
    }
    g
}

/// Cose la camiseta a los recién llegados. Las mallas se hacen una sola vez.
fn sew(mut kit: Kit, fresh: Query<(Entity, &Sew, &AvatarParts)>) {
    let toy = kit.mats.toy.clone();
    for (e, &Sew { shirt, girl }, parts) in &fresh {
        let [torso, left, right] = bones(parts);
        let mut sewn = vec![(torso, kit.cached_kind("dibujo de camiseta", shirt.min(PLATINUM + 1) as usize, || badge(shirt)))];
        if matches!(shirt, HIDDEN | PLATINUM) {
            let (kind, c) = if shirt == HIDDEN { (0, hex(0x1f2029)) } else { (1, hex(0xb4cce2)) };
            sewn.push((torso, kit.cached_kind("camiseta", kind * 2 + girl as usize, || tee(girl, c))));
            let m = kit.cached_kind("manga", kind, || sleeve(c));
            sewn.extend([(left, m.clone()), (right, m)]);
        }
        for (bone, m) in sewn {
            let piece = kit.commands.spawn((Mesh3d(m), MeshMaterial3d(toy.clone()), Transform::IDENTITY)).id();
            kit.adopt(bone, &[piece]);
        }
        kit.commands.entity(e).remove::<Sew>();
    }
}

/// Un personaje con su camiseta, listo para coser.
fn doll(kit: &mut Kit, spec: &AvatarSpec, shirt: u8, at: Transform, anim: Anim, phase: f32) -> Entity {
    let spec = AvatarSpec { outfit: if shirt == HIDDEN { UNDER } else { outfit(shirt) }, height: 2, ..spec.clone() };
    let e = kit.avatar_playing(&spec, at, anim, phase);
    kit.commands.entity(e).insert(Sew { shirt, girl: spec.is_girl() });
    e
}

/// Fuente de tres tazas con el agua cayendo.
fn fountain(g: &mut Geo, at: Vec3) {
    let stone = hex(0xf0dfc6);
    let mut f = Geo::new();
    f.tex(Tex::Masonry);
    f.lathe(Vec3::ZERO, &[(0.0, 0.0), (1.75, 0.0), (1.82, 0.1), (1.7, 0.18), (1.72, 0.5), (1.86, 0.58), (1.86, 0.68), (1.6, 0.68), (1.56, 0.42), (0.0, 0.4)], 40, stone);
    f.lathe(Vec3::Y * 0.4, &[(0.42, 0.0), (0.24, 0.2), (0.18, 0.9), (0.95, 1.3), (1.02, 1.42), (0.9, 1.42), (0.16, 1.24), (0.13, 1.95), (0.5, 2.2), (0.55, 2.3), (0.46, 2.3), (0.0, 2.15)], 32, stone);
    f.tex(Tex::Plain);
    f.cylinder(Vec3::Y * 0.42, 1.62, 0.17, 0.01, hex(0x6fcdee));
    f.cylinder(Vec3::Y * 1.68, 0.93, 0.1, 0.01, hex(0x86d8f2));
    for k in 0..14 {
        let a = k as f32 / 14.0 * TAU;
        let d = Vec3::new(a.sin(), 0.0, a.cos());
        f.tube_tapered(&[d * 0.96 + Vec3::Y * 1.78, d * 1.2 + Vec3::Y * 1.65, d * 1.33 + Vec3::Y * 1.2, d * 1.38 + Vec3::Y * 0.6], |t| 0.035 + 0.02 * t, hex(0xcdf2ff));
        if k % 2 == 0 {
            f.tube_tapered(&[Vec3::Y * 2.65, d * 0.2 + Vec3::Y * 3.0, d * 0.44 + Vec3::Y * 2.85, d * 0.52 + Vec3::Y * 2.6], |t| 0.03 + 0.015 * t, hex(0xe2f8ff));
        }
    }
    g.append(&f, Transform::from_translation(at));
}

/// Puesto de mercado con su toldo a rayas y fruta.
fn stall(c: Color, seed: usize) -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Wood).rounded_box(Vec3::new(0.0, 0.5, 0.0), Vec3::new(1.05, 0.5, 0.45), 0.04, OAK);
    for x in [-1.0f32, 1.0] {
        g.capsule(Vec3::new(x, 0.0, 0.42), Vec3::new(x, 2.05, 0.42), 0.045, 0.045, WALNUT);
        g.capsule(Vec3::new(x, 0.0, -0.45), Vec3::new(x, 2.45, -0.45), 0.045, 0.045, WALNUT);
    }
    g.tex(Tex::Cloth);
    for k in 0..8 {
        let x = -1.05 + k as f32 * 0.3;
        g.block_q(Vec3::new(x, 2.24, 0.08), Quat::from_rotation_x(0.38), Vec3::new(0.15, 0.025, 0.68), if k % 2 == 0 { c } else { Color::WHITE });
        g.block(Vec3::new(x, 1.92, 0.7), Vec3::new(0.15, 0.1, 0.015), if k % 2 == 0 { c } else { Color::WHITE });
    }
    for k in 0..21 {
        let fruit = [hex(0xff8a2a), hex(0xe8404a), hex(0x9ccf3c), hex(0xffd23f)][(k % 7 / 2 + seed) % 4];
        g.tex(Tex::Plain).ellipsoid_res(Vec3::new(-0.85 + (k % 7) as f32 * 0.283, 1.07 + 0.05 * dice(k), -0.24 + (k / 7) as f32 * 0.24), Vec3::splat(0.125), fruit, 10, 7);
    }
    g
}

/// Plaza del pueblo un domingo al sol: casas, fuente, mercado, terrazas y las dos gradas.
fn plaza(kit: &mut Kit) -> Vec<Entity> {
    let mut g = Geo::new();
    ground(&mut g, Tex::Grass, -0.06, 90.0, hex(0x86c95a));
    ground(&mut g, Tex::Cobble, 0.0, 18.5, hex(0xe9d3b0));
    // Dibujo del suelo donde se pasea: baldosas claras con su cenefa.
    for (half, c) in [(Vec2::new(7.05, 3.95), hex(0xc9795a)), (Vec2::new(6.85, 3.75), hex(0xf6e6cb))] {
        let y = if half.x > 7.0 { 0.012 } else { 0.02 };
        g.tex(Tex::Tiles).rounded_box(Vec3::Y * (y - 0.03), Vec3::new(half.x, 0.03, half.y), 0.02, c);
    }
    let walls = [0xffb39a, 0xffe2a4, 0xa9dcc4, 0xb4cbf6, 0xf7bcd6, 0xffd1a0, 0xcbe6a6, 0xdac6f6];
    for k in 0..15 {
        let a = -1.42 + k as f32 * 0.203;
        let r = 17.2 + (k % 3) as f32 * 0.7;
        let h = 4.4 + 1.9 * dice(k + 90);
        g.append(&house(3.4, h, hex(walls[(k * 3 + 1) % 8]), k + 2), Transform::from_xyz(a.sin() * r, 0.0, -a.cos() * r + 1.0).with_rotation(Quat::from_rotation_y(-a)));
    }
    fountain(&mut g, Vec3::new(0.0, 0.0, -7.2));
    for (k, (x, z, yaw)) in [(-4.4f32, -8.4f32, 0.35f32), (4.4, -8.4, -0.35), (-7.6, -9.4, 0.5), (7.6, -9.4, -0.5)].into_iter().enumerate() {
        g.append(&stall([hex(0xe8504f), hex(0x3f9fe0), hex(0x3fae68), hex(0xf09a2c)][k], k), put(x, 0.0, z, yaw, 1.15));
    }
    for (x, z) in [(-12.0f32, -5.6f32), (12.0, -5.6), (-11.6, 1.4), (11.6, 1.4), (-9.4, 6.2), (9.4, 6.2)] {
        g.tex(Tex::Masonry).cylinder(Vec3::new(x, 0.0, z), 0.9, 0.4, 0.06, hex(0xe0cdb0));
        g.append(&crate::props::tree(hex(0x66bf4a), x + z), put(x, 0.32, z, x, 1.7));
        for k in 0..5 {
            let a = k as f32 * 1.26;
            g.append(&crate::props::flowers([hex(0xff7fb5), hex(0xffd257), Color::WHITE][k % 3], x + k as f32), put(x + a.cos() * 0.62, 0.38, z + a.sin() * 0.62, 0.0, 1.1));
        }
    }
    for x in [-1.0f32, 1.0] {
        g.append(&lamp_post(), put(x * 7.5, 0.0, 3.6, 0.0, 1.0));
        g.append(&bench(), put(x * 9.0, 0.0, 3.4, -x * 0.9, 1.1));
        // Macetones delante: el primer plano.
        for k in 0..3 {
            let at = Vec3::new(x * (4.4 + 1.7 * k as f32), 0.0, 5.5 - 0.35 * k as f32);
            g.tex(Tex::Brick).lathe(at, &[(0.3, 0.0), (0.42, 0.42), (0.47, 0.44), (0.47, 0.52), (0.0, 0.5)], 20, hex(0xe08a60));
            g.append(&crate::props::bush(hex(0x5aa848), at.x), Transform::from_translation(at + Vec3::Y * 0.42).with_scale(Vec3::splat(1.25)));
            for j in 0..4 {
                g.append(&crate::props::flowers([hex(0xff6f8f), hex(0xffc93a), hex(0xb48aff)][k], j as f32 + at.x), Transform::from_translation(at + Vec3::new((j as f32 - 1.5) * 0.2, 0.68, 0.16)).with_scale(Vec3::splat(1.3)));
            }
        }
        for k in 0..2 {
            let z = -9.6 + 4.4 * k as f32;
            bunting(&mut g, Vec3::new(x * 11.5, 6.4, z), Vec3::new(0.0, 7.0, z - 0.6), 1.0);
        }
    }
    // Gradas: seis peldaños con la alfombra de cada jugador.
    for who in 0..2 {
        let c = PLAYER_COLORS[who];
        let mut s = Geo::new();
        for r in 0..6 {
            let (y, z) = (0.34 + 0.34 * r as f32, 1.55 - 0.68 * r as f32);
            s.tex(Tex::Wood).block(Vec3::new(0.0, y / 2.0 - 0.02, z), Vec3::new(1.62, y / 2.0 - 0.02, 0.34), if r % 2 == 0 { hex(0xe2b27c) } else { hex(0xd9a468) });
            s.tex(Tex::Velvet).block(Vec3::new(0.0, y - 0.02, z), Vec3::new(1.48, 0.022, 0.33), if r % 2 == 0 { c } else { lighten(c, 0.18) });
        }
        for x in [-1.72f32, 1.72] {
            s.tex(Tex::Wood).capsule(Vec3::new(x, 0.0, 1.9), Vec3::new(x, 1.1, 1.9), 0.07, 0.07, Color::WHITE);
            s.capsule(Vec3::new(x, 0.0, -2.1), Vec3::new(x, 3.1, -2.1), 0.07, 0.07, Color::WHITE);
            s.capsule(Vec3::new(x, 1.05, 1.9), Vec3::new(x, 3.0, -2.1), 0.055, 0.055, Color::WHITE);
            let mut b = Geo::new();
            swell_heart(&mut b, c);
            s.append(&b, Transform::from_xyz(x, 1.42, 1.9).with_scale(Vec3::splat(0.9)));
        }
        g.append(&s, stand_at(who));
    }
    vec![kit.toy(g, Transform::IDENTITY)]
}

fn swell_heart(g: &mut Geo, c: Color) {
    g.append(&puffy(0.3, 0.15, c), Transform::IDENTITY);
}

/// Paloma en vuelo, de alas abiertas.
fn dove() -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Plain).ellipsoid(Vec3::ZERO, Vec3::new(0.09, 0.08, 0.2), Color::WHITE);
    g.sphere(Vec3::new(0.0, 0.07, 0.19), 0.065, Color::WHITE);
    g.cone(Vec3::new(0.0, 0.06, 0.25), 0.02, 0.04, hex(0xffa23a));
    for s in [-1.0f32, 1.0] {
        g.ellipsoid(Vec3::new(s * 0.26, 0.05, -0.02), Vec3::new(0.24, 0.018, 0.1), hex(0xeaf0fa));
    }
    g.ellipsoid(Vec3::new(0.0, 0.0, -0.24), Vec3::new(0.07, 0.014, 0.1), hex(0xeaf0fa));
    g
}

fn setup(mut s: Stage, mut g: ResMut<Plaza>, mut mood: ResMut<Mood>) {
    if std::mem::take(&mut s.party.fresh) {
        let players: Vec<AvatarSpec> = s.session.players.iter().map(|p| p.spec.clone()).collect();
        *g = Plaza::new(&players, &mut rand::rng());
    }
    mood.cut(Look::DAY);
    let root = s.root();
    let kit = &mut s.kit;
    let mut kids = crate::sky::spawn(kit, hex(0xdcf1ff), hex(0x4fa8f4));
    kids.extend(plaza(kit));
    let toy = kit.mats.toy.clone();
    let bird = kit.cached("paloma", dove);
    for k in 0..7 {
        kids.push(kit.commands.spawn((Mesh3d(bird.clone()), MeshMaterial3d(toy.clone()), Transform::default(), Dove(k as f32))).id());
    }
    let mut mark = Geo::new();
    mark.torus(Vec3::Y * 0.06, 0.62, 0.06, Color::WHITE);
    mark.append(Geo::new().cone(Vec3::ZERO, 0.24, 0.42, Color::WHITE), Transform::from_xyz(0.0, 3.3, 0.0).with_rotation(Quat::from_rotation_x(PI)));
    let paint = kit.paint(Color::WHITE, true);
    let mark = kit.geo(mark, &paint, Transform::IDENTITY);
    kit.commands.entity(mark).insert((Cursor, NotShadowCaster, Visibility::Hidden));
    kids.push(mark);
    kit.adopt(root, &kids);
    for i in 0..s.n().min(2) {
        let side = if i == 0 { -1.0 } else { 1.0 };
        s.player(root, i, Transform::from_xyz(side * 7.75, 0.0, 1.5).with_rotation(Quat::from_rotation_y(-side * 0.45)).with_scale(Vec3::splat(1.3)), Anim::Idle);
    }
    if g.step == Step::Intro {
        s.rig.cut_to(Vec3::new(0.0, 2.6, 7.6), Vec3::new(0.0, 1.6, -1.0), 0.7);
    } else {
        s.rig.cut_to(EYE, LOOK, FOV);
    }
}

type Loose = (Without<Doll>, Without<Cursor>, Without<Dove>);

/// Pone a cada uno donde está y con la ropa que lleva.
#[allow(clippy::type_complexity)]
fn dolls(
    mut kit: Kit,
    time: Res<Time>,
    mut g: ResMut<Plaza>,
    mut q: Query<(Entity, &Doll, &mut Transform, &mut AvatarAnim, Has<Fly>)>,
    mut cursor: Query<(&mut Transform, &mut Visibility, &mut MeshMaterial3d<StandardMaterial>), (With<Cursor>, Without<Doll>)>,
    mut doves: Query<(&mut Transform, &Dove), (Without<Doll>, Without<Cursor>)>,
    mut players: Query<(&crate::minigames::Actor, &mut AvatarAnim), Loose>,
) {
    if g.walks.is_empty() || g.m.colors.is_empty() {
        return;
    }
    let now = time.elapsed_secs();
    let dt = time.delta_secs();
    let g = g.bypass_change_detection();
    let gone: Vec<bool> = g.m.taken.iter().map(|t| t.is_some()).collect();
    let still: Vec<bool> = (0..CARDS).map(|k| g.m.up.contains(&k) || g.bare.contains(&k) || (g.pointing && g.cursor == k)).collect();
    if g.step != Step::Launch {
        stroll(&mut g.walks, &gone, &still, dt, &mut rand::rng());
    }
    let mut have = [false; CARDS];
    for (e, d, mut t, mut anim, flying) in &mut q {
        let k = d.card;
        if d.shirt != g.shirt(k) {
            kit.commands.entity(e).despawn();
            continue;
        }
        have[k] = true;
        if flying {
            continue;
        }
        anim.speed = 1.0;
        if let Some(who) = g.m.taken[k] {
            let j = g.seated[who].iter().position(|x| *x == k).unwrap_or(0);
            let to = seat_at(who, j);
            if t.translation.distance(to.translation) > 0.05 {
                // Quien acaba de casar sube a la grada.
                if g.step == Step::Verdict && g.t < 1.5 {
                    anim.play(Anim::Party);
                } else {
                    kit.commands.entity(e).insert(Fly::new(*t, to, 1.1, 1.3).after(0.12 * (j % 2) as f32));
                    sfx(&mut kit.commands, Sfx::Whoosh);
                }
            } else {
                let beat = ((now * 0.4) as usize + j * 5) % 9;
                anim.play(if g.step == Step::End || beat < 2 { Anim::Party } else if beat == 4 { Anim::Wave } else { Anim::Idle });
            }
            continue;
        }
        let w = &g.walks[k];
        t.translation = w.place();
        let mut yaw = w.yaw;
        let open = g.bare.contains(&k);
        if open {
            // Da una vuelta con la camiseta nueva.
            let since = if g.step == Step::Show && g.m.up.last() == Some(&k) { g.t - UNVEIL } else { 9.0 };
            let s = (since / 0.6).clamp(0.0, 1.0);
            yaw += TAU * (s * s * (3.0 - 2.0 * s) - 1.0);
            t.translation.y = 0.55 * (since / 0.6 * PI).clamp(0.0, PI).sin();
            anim.play(match g.step {
                Step::Verdict => Anim::Sad,
                _ if since < 0.6 => Anim::Jump,
                _ => Anim::Present,
            });
        } else if w.to.is_some() && !still[k] {
            anim.play(Anim::Run);
            anim.speed = 0.46;
        } else {
            anim.play(if still[k] { Anim::LookUp } else { [Anim::Idle, Anim::Idle, Anim::Distracted, Anim::Idle, Anim::Think][(k + (now * 0.15) as usize) % 5] });
        }
        t.rotation = Quat::from_rotation_y(yaw);
        t.scale = Vec3::splat(SIZE);
    }
    for k in (0..CARDS).filter(|k| !have[*k]) {
        let shirt = g.shirt(k);
        let at = match g.m.taken[k] {
            Some(who) if g.step != Step::Verdict => seat_at(who, g.seated[who].iter().position(|x| *x == k).unwrap_or(0)),
            _ => Transform::from_translation(g.walks[k].place()).with_scale(Vec3::splat(SIZE)),
        };
        let e = doll(&mut kit, &g.cast[k], shirt, at, Anim::Idle, k as f32 * 0.53);
        kit.commands.entity(e).insert((Doll { card: k, shirt }, SceneRoot, DespawnOnExit(Screen::Party)));
    }
    if let Ok((mut t, mut v, mut m)) = cursor.single_mut() {
        let on = g.step == Step::Choose && g.pointing;
        v.set_if_neq(if on { Visibility::Inherited } else { Visibility::Hidden });
        let c = kit.paint(PLAYER_COLORS[g.m.turn], true);
        if m.0 != c {
            m.0 = c;
        }
        t.translation = g.walks[g.cursor].place();
        t.scale = Vec3::new(1.0, 1.0 + 0.05 * (now * 6.0).sin(), 1.0);
    }
    for (mut t, d) in &mut doves {
        let a = now * (0.22 + 0.02 * d.0) + d.0 * 0.9;
        t.translation = Vec3::new(a.sin() * (9.0 + d.0), 5.6 + 0.5 * d.0 + 0.4 * (now * 1.3 + d.0).sin(), -8.0 + a.cos() * 4.5);
        t.rotation = Quat::from_rotation_y(a + PI / 2.0) * Quat::from_rotation_z(-0.3);
        t.scale = Vec3::new(1.5 * (0.72 + 0.28 * (now * 9.0 + d.0 * 2.0).sin()), 1.5, 1.5);
    }
    for (a, mut anim) in &mut players {
        let mine = g.m.turn == a.0;
        anim.play(match (g.step, g.verdict) {
            (Step::Verdict, Some((Verdict::Pair { .. }, _))) if mine => Anim::Cheer,
            (Step::Verdict | Step::Pass, _) if mine => Anim::Sad,
            (Step::Choose, _) if mine => Anim::Think,
            (Step::End, _) if g.m.score[a.0] >= g.m.score[1 - a.0] => Anim::Party,
            (Step::Intro, _) => Anim::Wave,
            _ => Anim::Idle,
        });
    }
}

/// Bolitas del color que se acaba de descubrir.
fn reveal(s: &mut Stage, at: Vec3, c: Color) {
    let (ball, m) = (s.kit.ball(), s.kit.paint(lighten(c, 0.15), false));
    for k in 0..12 {
        let a = k as f32 / 12.0 * TAU;
        let from = Transform::from_translation(at + Vec3::Y * 1.3).with_scale(Vec3::splat(0.17));
        let to = Transform::from_translation(at + Vec3::new(a.sin() * 1.15, 1.3 + a.cos() * 0.95, 0.5)).with_scale(Vec3::splat(0.015));
        s.kit.commands.spawn((Mesh3d(ball.clone()), MeshMaterial3d(m.clone()), from, NotShadowCaster, SceneRoot, DespawnOnExit(Screen::Party), Fly::new(from, to, 0.65, 0.0).vanish()));
    }
}

fn party_bits(s: &mut Stage, at: Vec3, n: usize) {
    let bits = crate::podium::confetti(&mut s.kit, at, n, false);
    bits.into_iter().for_each(|e| { s.kit.commands.entity(e).insert((SceneRoot, DespawnOnExit(Screen::Party))); });
}

// ---------------------------------------------------------------- Pasos

/// Lo que tarda en verse la camiseta desde que se elige a alguien.
const UNVEIL: f32 = 0.35;

#[derive(SystemParam)]
struct Hands<'w, 's> {
    picks: MessageReader<'w, 's, Pick>,
    navs: MessageReader<'w, 's, Nav>,
    mouse: Res<'w, ButtonInput<MouseButton>>,
    windows: Query<'w, 's, &'static Window, With<PrimaryWindow>>,
    camera: Query<'w, 's, (&'static Camera, &'static GlobalTransform), With<MainCamera>>,
    last: Local<'s, Option<Vec2>>,
}

impl Hands<'_, '_> {
    /// Personaje bajo el ratón, y si el ratón se ha movido.
    fn hover(&mut self, g: &Plaza) -> (Option<usize>, bool) {
        let at = self.windows.iter().next().and_then(|w| w.cursor_position());
        let moved = at.is_some() && at != *self.last;
        *self.last = at;
        let (Some(at), Ok((camera, view))) = (at, self.camera.single()) else { return (None, false) };
        let near = g.m.choices().into_iter().filter_map(|k| {
            let foot = g.walks[k].place();
            let [a, b] = [0.0, 2.2].map(|y| camera.world_to_viewport(view, foot + Vec3::Y * y).ok());
            let (a, b) = (a?, b?);
            // Distancia al cuerpo, de los pies a la cabeza, en alturas suyas.
            let h = ((at - a).dot(b - a) / (b - a).length_squared().max(1.0)).clamp(0.0, 1.0);
            let d = (at - a.lerp(b, h)).length() / a.distance(b).max(1.0);
            (d < 0.34).then_some((k, d))
        }).min_by(|a, b| a.1.total_cmp(&b.1));
        (near.map(|x| x.0), moved)
    }
}

fn play(mut s: Stage, mut g: ResMut<Plaza>, mut hands: Hands, mut records: ResMut<Records>) {
    let dt = s.time.delta_secs();
    if s.n() < 2 {
        return s.finish(Finale { places: vec![1; s.n()], details: vec![String::new(); s.n()] });
    }
    g.t += dt;
    let first = g.t <= dt * 1.5;
    let clock = g.t;
    let now = |at: f32| clock >= at && clock - dt < at;
    let mut rng = rand::rng();
    let picks: Vec<Pick> = hands.picks.read().copied().collect();
    let navs: Vec<Nav> = hands.navs.read().copied().collect();
    let presses = s.presses();
    let clicked = hands.mouse.just_pressed(MouseButton::Left) && presses.contains(&0);
    let who = g.m.turn;
    let tune = if g.step == Step::End { Tune::PairsResult } else if g.m.left() <= LAST { Tune::PairsLast } else { Tune::Pairs };
    if s.party.tune != tune {
        s.party.tune = tune;
    }
    match g.step {
        Step::Intro => {
            if first {
                s.say(None, "Emparejados", "Bajo cada interrogación hay un color. ¡Recuerda las caras y junta las doce parejas!", hex(0x2f8f5b), 6.4);
            }
            if g.t > 0.5 && s.rig.eye != EYE {
                s.rig.speed = 0.62;
                s.rig.aim(EYE, LOOK, FOV);
            }
            if g.t > 6.6 {
                g.m.refill();
                g.go(Step::Turn);
            }
        }
        Step::Duel => {
            if first {
                let r = g.m.round;
                s.say(None, format!("Ronda {r}: ¡cara a cara!"), "Quien gane el duelo se lleva un corazón extra para el resto de la partida", CORAL, 3.6);
                s.sound(Sfx::Fanfare);
            }
            if g.t > 3.8 {
                g.go(Step::Launch);
            }
        }
        Step::Launch => {
            if let Some(o) = s.back() {
                for i in 0..2 {
                    g.m.extra[i] += (o[i].place == 1) as u32;
                }
                g.m.refill();
                let won: Vec<usize> = (0..2).filter(|i| o[*i].place == 1).collect();
                match won[..] {
                    [i] => s.say(Some(i), format!("¡{} gana un corazón!", s.name(i)), format!("Desde ahora, {} por turno", plural((HEARTS + g.m.extra[i]) as usize, "corazón").replace("corazóns", "corazones")), tint(i), 3.0),
                    _ => s.say(None, "¡Empate!", "Un corazón extra para cada uno, y todos contentos", CORAL, 3.0),
                }
                won.into_iter().for_each(|i| s.buzz(i, Haptic::Good));
                s.sound(Sfx::Good);
                g.go(Step::Prize);
            } else if first {
                let id = s.any(Filter::Duels);
                s.launch(id, Some((0, 1)));
            } else if g.t > 3.0 {
                g.go(Step::Turn);
            }
        }
        Step::Prize => {
            if g.t > 3.1 {
                g.go(Step::Turn);
            }
        }
        Step::Turn => {
            if first {
                s.rig.speed = 1.5;
                s.rig.aim(EYE, LOOK, FOV);
                let left = g.m.left();
                let text = match left {
                    1 => "¡Queda la última pareja!".to_string(),
                    2..=LAST => format!("¡Solo quedan {left} parejas! Ahora, a no fallar"),
                    _ => format!("Tienes {} corazones. Busca dos del mismo color", g.m.hearts),
                };
                s.say(Some(who), format!("Le toca a {}", s.name(who)), text, tint(who), 2.4);
                s.sound(Sfx::Bell);
                s.buzz(who, Haptic::Turn);
                g.cursor = *g.m.choices().choose(&mut rng).unwrap_or(&0);
            }
            if g.t > 1.9 {
                g.go(Step::Choose);
            }
        }
        Step::Choose => {
            let bot = s.bot(who);
            let phone = s.seats.0[who].online();
            if first {
                g.due = rng.random_range(1.0..1.9);
                s.rig.speed = 1.6;
                s.rig.aim(EYE + Vec3::X * if who == 0 { -0.8 } else { 0.8 }, LOOK, FOV);
            }
            if !g.m.free(g.cursor) {
                // Alguien cercano que sí se pueda destapar.
                let from = g.walks[g.cursor].place();
                g.cursor = g.m.choices().into_iter().min_by(|a, b| g.walks[*a].place().distance(from).total_cmp(&g.walks[*b].place().distance(from))).unwrap_or(0);
            }
            let mut pick = None;
            if bot {
                g.pointing = false;
                if g.t > g.due {
                    pick = Some(g.m.choose(who, &mut rng));
                }
            } else {
                // Quien juega en el PC señala con las flechas o el ratón, sea quien sea.
                let local = !phone || who == 0;
                g.pointing = !phone || (g.pointing && local);
                if local {
                    let (under, moved) = hands.hover(&g);
                    for n in &navs {
                        let dir = match n {
                            Nav::Left => Vec2::NEG_X,
                            Nav::Right => Vec2::X,
                            Nav::Up => Vec2::NEG_Y,
                            Nav::Down => Vec2::Y,
                            Nav::Ok => {
                                pick = g.pointing.then_some(g.cursor);
                                continue;
                            }
                            Nav::Back => continue,
                        };
                        let to = g.nudge(dir);
                        (g.cursor, g.pointing) = (to, true);
                    }
                    if moved && let Some(k) = under {
                        (g.cursor, g.pointing) = (k, true);
                    }
                    if clicked {
                        pick = pick.or(under);
                    } else if !phone && presses.contains(&who) {
                        pick = pick.or(Some(g.cursor));
                    }
                }
                pick = pick.or(picks.iter().filter(|p| p.0 == who).map(|p| p.1 as usize).next_back()).filter(|k| g.m.free(*k));
                // Lo pulsado antes de que diera tiempo a mirar no cuenta.
                pick = pick.filter(|_| g.t > 0.25);
                if pick.is_some() {
                    g.asleep[who] = false;
                }
                let left = g.limit() - g.t;
                if (0.0..5.0).contains(&left) && left.ceil() != (left + dt).ceil() {
                    s.sound(Sfx::Tick);
                }
                if pick.is_none() && left <= 0.0 {
                    // Nadie se queda parado: sale alguien al azar.
                    g.asleep[who] = true;
                    pick = g.m.choices().choose(&mut rng).copied();
                }
            }
            if let Some(k) = pick {
                let recall = memory(s.lobby.difficulty);
                if g.m.uncover(k, recall, &mut rng) {
                    g.cursor = k;
                    g.pointing = false;
                    s.sound(Sfx::Pop);
                    s.hush();
                    g.go(Step::Show);
                }
            }
        }
        Step::Show => {
            let k = *g.m.up.last().unwrap_or(&0);
            let c = g.m.colors[k];
            let second = g.m.up.len() == 2;
            let at = g.walks[k].place();
            if first {
                s.rig.speed = 2.6;
                // Con dos, se ven los dos: cuanto más separados, de más lejos.
                let other = g.walks[g.m.up[0]].place();
                let zoom = (0.42 - 0.035 * other.distance(at)).max(0.06);
                s.rig.aim(EYE.lerp((at + other) / 2.0, zoom) + Vec3::Y * 0.4, LOOK.lerp((at + other) / 2.0 + Vec3::Y * 1.6, 0.4 + zoom), FOV);
            }
            if now(UNVEIL) {
                g.bare.push(k);
                reveal(&mut s, at, tone(c));
                s.sound(if c == PLATINUM { Sfx::Fanfare } else { Sfx::Puff });
                if !second {
                    let text = if c == PLATINUM { "¡Vale el doble! ¿Y su media naranja?".to_string() } else { format!("¿Quién más iba de {}?", color_name(c)) };
                    let title = format!("{} va de {}", g.name(k), color_name(c));
                    s.say(Some(who), title, text, darken(tone(c), 0.1), 2.6);
                }
            }
            if g.t > if second { 1.15 } else { 1.5 } {
                g.go(if second { Step::Verdict } else { Step::Choose });
            }
        }
        Step::Verdict => {
            if first {
                let [a, b] = g.m.up[..] else { return g.go(Step::Pass) };
                let (ca, cb) = (g.m.colors[a], g.m.colors[b]);
                let v = g.m.resolve();
                g.verdict = Some((v, [a, b]));
                let mid = (g.walks[a].place() + g.walks[b].place()) / 2.0;
                match v {
                    Verdict::Pair { base, extra } => {
                        g.seated[who].extend([a, b]);
                        let title = if ca == PLATINUM { format!("¡Pareja platino! +{}", base + extra) } else { format!("¡Pareja de {}! +{}", color_name(ca), base + extra) };
                        let text = match extra {
                            0 => format!("{} y {} suben a tu grada. ¡Sigues!", g.name(a), g.name(b)),
                            1 => "Encadenada: 1 punto de regalo. ¡Sigues!".into(),
                            _ => "¡El mismo color dos veces seguidas! 4 de regalo".into(),
                        };
                        s.say(Some(who), title, text, darken(tone(ca), 0.12), 2.6);
                        s.sound(if extra > 1 { Sfx::Fanfare } else { Sfx::Good });
                        s.buzz(who, if extra > 1 { Haptic::Volcano } else { Haptic::Good });
                        for k in [a, b] {
                            let at = g.walks[k].place() + Vec3::Y * 2.0;
                            party_bits(&mut s, at, if extra > 1 { 40 } else { 22 });
                        }
                        s.rig.speed = 2.0;
                        s.rig.aim(EYE.lerp(mid, 0.2), LOOK.lerp(mid + Vec3::Y * 1.2, 0.5), FOV);
                    }
                    Verdict::Miss { left } => {
                        let text = match left {
                            0 => "Era tu último corazón".to_string(),
                            1 => "Te queda 1 corazón. Vuelven a taparse".into(),
                            n => format!("Te quedan {n} corazones. Vuelven a taparse"),
                        };
                        s.say(Some(who), format!("{} y {}: no casan", color_name(ca), color_name(cb)).replacen(&color_name(ca)[..1], &color_name(ca)[..1].to_uppercase(), 1), text, hex(0x6c5fb8), 2.4);
                        s.sound(Sfx::Bad);
                        s.buzz(who, Haptic::Bad);
                        // Los dos a la vista un momento más: es cuando se memoriza.
                        s.rig.speed = 1.8;
                        s.rig.aim(EYE.lerp(mid, 0.12), LOOK.lerp(mid + Vec3::Y, 0.35), FOV);
                    }
                }
            }
            let hit = matches!(g.verdict, Some((Verdict::Pair { .. }, _)));
            if !hit && now(1.7) {
                g.bare.clear();
                s.sound(Sfx::Puff);
            }
            if g.t > if hit { 2.8 } else { 2.2 } {
                g.bare.clear();
                let (left, hearts) = (g.m.left(), g.m.hearts);
                g.go(if left == 0 { Step::End } else if hearts == 0 { Step::Pass } else { Step::Choose });
            }
        }
        Step::Pass => {
            if first {
                s.say(Some(who), "Sin corazones", format!("Turno para {}", s.name(1 - who)), hex(0x6c7590), 1.5);
                s.sound(Sfx::Land);
            }
            if g.t > 1.5 {
                let new = g.m.pass();
                let duel = new && duel_round(g.m.round);
                g.go(if duel { Step::Duel } else { Step::Turn });
            }
        }
        Step::End => {
            let [a, b] = g.m.score;
            if first {
                let marks: Vec<(String, u32)> = (0..2).filter(|i| !s.bot(*i)).map(|i| (s.name(i), g.m.score[i])).collect();
                for (name, n) in marks {
                    g.record |= improve(&mut records.pairs, &name, n as f32, false);
                }
                let tail = if g.record { ". ¡Y es récord!" } else { "" };
                if a == b {
                    s.say(None, "¡Empate!", format!("{a} puntos cada uno: ganáis los dos{tail}"), GOLD, 6.0);
                } else {
                    let w = (b > a) as usize;
                    s.say(Some(w), format!("¡Gana {}!", s.name(w)), format!("{} a {}{tail}", a.max(b), a.min(b)), tint(w), 6.0);
                    let at = stand_at(w).translation;
                    s.rig.speed = 1.1;
                    s.rig.aim(Vec3::new(at.x * 0.45, 4.6, 8.4), at + Vec3::Y * 1.7, FOV);
                }
                s.sound(Sfx::Fanfare);
                (0..2).for_each(|i| s.buzz(i, Haptic::Good));
            }
            for (k, at) in [0.4, 1.4, 2.6].into_iter().enumerate() {
                if now(at) {
                    for w in (0..2).filter(|w| g.m.score[*w] == a.max(b)) {
                        party_bits(&mut s, stand_at(w).translation + Vec3::Y * (3.0 + k as f32 * 0.4), 55);
                    }
                    s.sound(Sfx::Burst);
                }
            }
            if g.t > 5.6 {
                s.party.finale_tune = Some(Tune::PairsResult);
                let f = g.m.finale();
                s.finish(f);
            }
        }
    }
}

// ---------------------------------------------------------------- Tele

fn hud(mut commands: Commands, g: Res<Plaza>, session: Res<Session>, seats: Res<Seats>, icon: Res<HeartIcon>, mut photos: Photos, old: Query<Entity, With<PartyHud>>, mut last: Local<String>) {
    if session.len() < 2 || g.m.colors.is_empty() {
        return;
    }
    let who = g.m.turn;
    let busy = matches!(g.step, Step::Choose | Step::Show | Step::Verdict);
    let duo: Vec<usize> = match (g.step, g.verdict) {
        (Step::Verdict, Some((_, d))) => d.into(),
        _ => g.m.up.clone(),
    };
    let bot = session.automatic(&seats, who);
    let left = (g.limit() - g.t).ceil().max(0.0) as u32;
    let rush = if g.step == Step::Choose && !bot && left <= 9 { left } else { 0 };
    let key = format!("{:?}{:?}{}{who}{:?}{}{duo:?}{:?}{rush}{bot}", g.step, g.m.score, g.m.hearts, g.m.extra, g.m.round, g.bare);
    redraw(&mut commands, &mut last, key, &old, |p| {
        let n = g.m.left();
        corner(p, format!("Ronda {}\n{}", g.m.round, if n == 1 { "Queda 1 pareja".into() } else { format!("Quedan {n}") }));
        for i in 0..2 {
            let on = i == who && g.step != Step::End;
            let c = PLAYER_COLORS[i];
            let face = photos.portrait(&session.players[i].spec);
            let x = if i == 0 { 20.0 } else { 940.0 };
            p.spawn((
                Node { border: UiRect::all(px(if on { 4.0 } else { 2.0 })), border_radius: BorderRadius::all(px(22.0)), ..at(x, 594.0, 320.0, 108.0) },
                BackgroundColor(if on { alpha(Color::WHITE, 0.97) } else { alpha(NIGHT, 0.82) }),
                BorderColor::all(c),
                soft_shadow(0.4),
            ))
            .with_children(|p| {
                p.spawn(centered(at(10.0, 14.0, 74.0, 74.0))).with_children(|p| portrait(p, 72.0, c, face));
                p.spawn(Node { align_items: AlignItems::Center, overflow: Overflow::clip(), ..at(94.0, 8.0, 150.0, 40.0) }).with_children(|p| {
                    let name = session.name(i);
                    label(p, name, (250.0 / name.chars().count().max(8) as f32).min(27.0), if on { darken(c, 0.25) } else { Color::WHITE });
                });
                p.spawn(centered(at(226.0, 8.0, 80.0, 88.0))).with_children(|p| {
                    p.spawn(Node { flex_direction: FlexDirection::Column, align_items: AlignItems::Center, ..default() }).with_children(|p| {
                        label(p, g.m.score[i].to_string(), 48.0, if on { INK } else { hex(0xffe08a) });
                        label(p, if g.m.score[i] == 1 { "punto" } else { "puntos" }, 20.0, if on { GREY } else { hex(0xc3cbe8) });
                    });
                });
                // Los corazones del turno; a quien espera, los que tendrá.
                let full = HEARTS + g.m.extra[i];
                let have = if on { g.m.hearts } else { full };
                p.spawn(Node { column_gap: px(3.0), align_items: AlignItems::Center, ..at(94.0, 52.0, 136.0, 34.0) }).with_children(|p| {
                    for k in 0..full {
                        let gone = k >= have;
                        let c = if gone { alpha(hex(0x8d95ac), 0.4) } else if k >= HEARTS { hex(0xffb020) } else { hex(0xff3f6a) };
                        heart_node(p, &icon, if full > 5 { 21.0 } else { 26.0 }, if on || gone { c } else { alpha(c, 0.6) });
                    }
                });
            });
        }
        if !busy {
            return;
        }
        // Los dos elegidos, en grande.
        p.spawn((Node { border_radius: BorderRadius::all(px(24.0)), ..at(360.0, 574.0, 560.0, 128.0) }, dark_glass(0.8))).with_children(|p| {
            for j in 0..2 {
                let x = if j == 0 { 12.0 } else { 428.0 };
                let slot = duo.get(j).copied();
                let shown = slot.filter(|k| g.bare.contains(k) || g.step == Step::Verdict);
                let back = shown.map_or(hex(0x23232e), |k| tone(g.m.colors[k]));
                let mut e = p.spawn((Node { border: UiRect::all(px(3.0)), border_radius: BorderRadius::all(px(18.0)), flex_direction: FlexDirection::Column, ..centered(at(x, 8.0, 120.0, 112.0)) }, BackgroundColor(back), BorderColor::all(if slot.is_some() { Color::WHITE } else { alpha(Color::WHITE, 0.35) })));
                if shown.is_some() && g.step == Step::Show {
                    e.insert(Spring::from(0.6));
                }
                e.with_children(|p| match slot {
                    Some(k) => {
                        let mut look = g.look(k);
                        if shown.is_some() {
                            look.outfit = outfit(g.m.colors[k]);
                        }
                        p.spawn((Node { width: px(82.0), height: px(82.0), ..default() }, ImageNode::new(photos.portrait(&look))));
                        // El nombre de pila: entero no cabe.
                        label(p, g.name(k).split(' ').next().unwrap_or_default(), 20.0, if shown.is_some() { on(back) } else { Color::WHITE });
                    }
                    None => stroked(p, "?", Stroke::title(64.0, alpha(Color::WHITE, 0.6))),
                });
            }
            p.spawn(Node { flex_direction: FlexDirection::Column, row_gap: px(4.0), ..centered(at(138.0, 8.0, 284.0, 112.0)) }).with_children(|p| {
                let (head, sub) = match (g.step, g.verdict) {
                    (Step::Verdict, Some((Verdict::Pair { base, extra }, _))) => (format!("+{}", base + extra), if extra > 0 { format!("{base} y {extra} de extra") } else { "¡Pareja!".into() }),
                    (Step::Verdict, _) => ("No casan".into(), "Quédate con sus caras".into()),
                    _ if duo.len() == 2 => ("¿Casarán?".into(), "Redoble de tambores…".into()),
                    _ if bot => (if duo.is_empty() { "A ver, a ver…".into() } else { "¿Y la pareja?".into() }, format!("Elige {}", session.name(who))),
                    _ => (
                        if duo.is_empty() { "¿A quién destapas?".into() } else { "¿Quién le va?".into() },
                        if rush > 0 { format!("¡Quedan {rush} segundos!") } else if seats.0[who].online() { "Toca una cara en el móvil".into() } else { format!("Flechas {}, o ratón", if who == 0 { "e Intro".to_string() } else { format!("y {}", KEYS[1].1) }) },
                    ),
                };
                label(p, head, 28.0, Color::WHITE);
                label(p, sub, 21.0, if rush > 0 { hex(0xffb0b0) } else { hex(0xc9d1f0) });
            });
        });
        // El nombre, sobre quien está a la vista. Al elegir no: taparía a los de detrás.
        for k in duo.iter().filter(|k| g.step != Step::Choose && g.bare.contains(k) && g.m.taken[**k].is_none()) {
            p.spawn((WorldLabel::point(g.walks[*k].place() + Vec3::Y * 2.75), Visibility::Hidden, Node { position_type: PositionType::Absolute, ..default() }))
                .with_children(|p| chip(p, format!("{}: {}", g.name(*k), color_name(g.m.colors[*k])), 24.0, darken(tone(g.m.colors[*k]), 0.12), on(darken(tone(g.m.colors[*k]), 0.12))));
        }
    });
}

// ---------------------------------------------------------------- Móvil

fn phones(g: Res<Plaza>, party: Res<Party>, session: Res<Session>, seats: Res<Seats>, mut views: ResMut<PhoneViews>) {
    if session.len() < 2 || g.m.colors.is_empty() {
        return;
    }
    let who = g.m.turn;
    for i in (0..2).filter(|i| seats.0[*i].online()) {
        let mine = i == who;
        let choosing = mine && g.step == Step::Choose;
        let cells = (0..CARDS).filter(|k| g.m.taken[*k].is_none()).map(|k| {
            let bare = g.bare.contains(&k);
            let mut c = Cell::face(&g.look(k)).label(g.name(k)).color(if bare { tone(g.m.colors[k]) } else { hex(0x2b2d3e) });
            c.hot = bare;
            if choosing {
                c = c.key(k).off(!g.m.free(k));
            }
            c
        }).collect();
        let hearts = HEARTS + g.m.extra[i];
        let (title, text) = if choosing {
            if g.m.up.is_empty() { ("¡Te toca!".into(), "Toca una cara para ver su color".into()) } else { ("¿Quién le va?".into(), format!("Busca a otra persona de {}", color_name(g.m.colors[g.m.up[0]]))) }
        } else if mine || matches!(g.step, Step::End | Step::Duel | Step::Launch | Step::Prize | Step::Intro) {
            ("Emparejados".into(), party.line().unwrap_or("Mira la pantalla".into()))
        } else {
            (format!("Juega {}", session.name(who)), "Fíjate bien en quién va de cada color".into())
        };
        views.0[i] = Some(PhoneView::Party {
            title,
            text,
            stats: vec![format!("{} a {}", g.m.score[i], g.m.score[1 - i]), format!("❤️ {}", if mine { g.m.hearts } else { hearts }), format!("Ronda {}", g.m.round)],
            sections: vec![Section::new("caras", format!("Quedan {} parejas", g.m.left()), 4, cells)],
            action: None,
        });
    }
}

// ---------------------------------------------------------------- Tarjeta

/// La foto de su tarjeta: una pareja de azul celebra entre paseantes de negro.
pub fn miniature(kit: &mut Kit, kids: &mut Vec<Entity>) -> crate::booth::View {
    use crate::booth::cast;
    kids.extend(plaza(kit));
    for (i, (who, shirt, x, z, s, anim)) in [
        (0usize, 0u8, -1.15f32, 2.6f32, 1.5f32, Anim::Party), (3, 0, 1.15, 2.6, 1.5, Anim::Cheer),
        (1, HIDDEN, -3.0, 0.6, 1.4, Anim::Idle), (2, HIDDEN, 0.0, 0.2, 1.4, Anim::Think), (5, HIDDEN, 3.0, 0.6, 1.4, Anim::Idle), (6, HIDDEN, -1.7, -1.9, 1.4, Anim::Wave), (4, HIDDEN, 1.7, -1.9, 1.4, Anim::Idle),
    ].into_iter().enumerate() {
        let at = Transform::from_xyz(x, 0.0, z).with_scale(Vec3::splat(s)).with_rotation(Quat::from_rotation_y(-x * 0.09));
        kids.push(doll(kit, &cast(who), shirt, at, anim, 0.3 + i as f32 * 0.5));
    }
    (Vec3::new(0.0, 3.9, 9.4), Vec3::new(0.0, 1.55, 0.0), 0.56, hex(0xa8dcff))
}

pub fn plugin(app: &mut App) {
    // La costura vale también para la foto de la tarjeta, fuera de la partida.
    app.init_resource::<Plaza>().add_systems(Update, sew);
    install(app, Mode::Pairs, setup, play, (dolls, hud, phones).chain());
}

#[cfg(test)]
impl Plaza {
    /// Prepara un momento de la partida, para las capturas: a mitad, con el turno del jugador 1.
    pub fn show(&mut self, what: u8) {
        let mut rng = rand::rng();
        let pair = |g: &Plaza, c: u8| -> [usize; 2] { let v: Vec<usize> = (0..CARDS).filter(|k| g.m.colors[*k] == c && g.m.taken[*k].is_none()).collect(); [v[0], v[1]] };
        for (who, c) in [(0, 1), (1, 2), (0, 4), (1, 1), (0, 3)].into_iter().take(if what == 3 { 0 } else { 5 }) {
            self.m.turn = who;
            self.m.up = pair(self, c).into();
            let up = self.m.up.clone();
            self.m.resolve();
            self.seated[who].extend(up);
        }
        if what == 2 {
            while self.m.left() > 0 {
                let k = self.m.choices()[0];
                let c = self.m.colors[k];
                self.m.up = pair(self, c).into();
                self.m.turn = self.m.left() % 2;
                let (who, up) = (self.m.turn, self.m.up.clone());
                self.m.resolve();
                self.seated[who].extend(up);
            }
            return self.go(Step::End);
        }
        self.m.turn = 0;
        self.m.lead = 0;
        (self.m.round, self.m.extra) = (4, [1, 0]);
        self.m.refill();
        let [a, b] = pair(self, PLATINUM);
        self.m.uncover(a, 0.0, &mut rng);
        self.bare.push(a);
        if what == 1 {
            self.m.uncover(b, 0.0, &mut rng);
            self.go(Step::Show);
        } else {
            self.cursor = b;
            self.go(Step::Choose);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[test]
    fn there_are_twenty_four_different_people_and_twelve_pairs() {
        let mut rng = rand::rng();
        let players = spec::presets()[..2].to_vec();
        let g = Plaza::new(&players, &mut rng);
        assert_eq!((g.cast.len(), g.walks.len(), g.m.colors.len()), (CARDS, CARDS, CARDS));
        let face = |s: &AvatarSpec| AvatarSpec { outfit: 0, height: 0, ..s.clone() }.look_key();
        for i in 0..CARDS {
            assert!(g.cast[..i].iter().chain(&players).all(|o| o.name != g.cast[i].name && face(o) != face(&g.cast[i])));
        }
        for c in 0..COLORS as u8 {
            assert_eq!(g.m.colors.iter().filter(|x| **x == c).count(), 4, "dos parejas de {}", color_name(c));
        }
        assert_eq!((g.m.left(), COLORS * 2), (12, PAIRS));
    }

    /// El mejor orden posible, probándolos todos: 20 + 8 + 6×4 + 5×1.
    #[test]
    fn the_best_possible_score_is_fifty_seven() {
        fn best(left: [u8; COLORS], last: Option<u8>, seen: &mut HashMap<([u8; COLORS], Option<u8>), u32>) -> u32 {
            if let Some(v) = seen.get(&(left, last)) {
                return *v;
            }
            let v = (0..COLORS).filter(|c| left[*c] > 0).map(|c| {
                let mut l = left;
                l[c] -= 1;
                let (a, b) = worth(c as u8, last);
                a + b + best(l, Some(c as u8), seen)
            }).max().unwrap_or(0);
            seen.insert((left, last), v);
            v
        }
        assert_eq!(best([2; COLORS], None, &mut HashMap::new()), 57);
        assert_eq!(20 + 8 + 6 * 4 + 5, 57);
        // Y la partida de verdad lo da: doce parejas seguidas, color a color.
        let mut m = Match::deal(&mut rand::rng());
        let who = m.turn;
        for c in 0..COLORS as u8 {
            for _ in 0..2 {
                let two: Vec<usize> = m.choices().into_iter().filter(|k| m.colors[*k] == c).take(2).collect();
                assert!(two.iter().all(|k| m.uncover(*k, 0.0, &mut rand::rng())));
                assert!(matches!(m.resolve(), Verdict::Pair { .. }));
            }
        }
        assert_eq!((m.score[who], m.score[1 - who], m.left()), (57, 0, 0));
        assert_eq!(m.finale().places[who], 1);
    }

    #[test]
    fn misses_cost_hearts_break_the_chain_and_pass_the_turn() {
        let mut rng = rand::rng();
        let mut m = Match::deal(&mut rng);
        m.refill();
        let who = m.turn;
        let of = |m: &Match, c: u8| m.choices().into_iter().find(|k| m.colors[*k] == c).unwrap();
        m.last = Some(3);
        for left in [2, 1, 0] {
            let (a, b) = (of(&m, 0), of(&m, 1));
            assert!(m.uncover(a, 0.0, &mut rng) && !m.uncover(a, 0.0, &mut rng) && m.uncover(b, 0.0, &mut rng));
            assert_eq!(m.resolve(), Verdict::Miss { left });
            assert_eq!((m.last, m.score, m.left()), (None, [0, 0], 12));
        }
        m.extra[1 - who] = 2;
        assert!(!m.pass());
        assert_eq!((m.turn, m.hearts, m.round), (1 - who, 5, 1));
        assert!(m.pass());
        assert_eq!((m.turn, m.hearts, m.round), (who, 3, 2));
    }

    #[test]
    fn duels_open_rounds_three_six_and_nine_only() {
        assert_eq!((1..=30).filter(|r| duel_round(*r)).collect::<Vec<_>>(), [3, 6, 9]);
    }

    #[test]
    fn the_cpu_remembers_as_much_as_its_level() {
        let mut rng = rand::rng();
        for (d, want) in Difficulty::ALL.into_iter().zip([0.30, 0.55, 0.85]) {
            assert_eq!(memory(d), want);
            let mut kept = 0;
            for _ in 0..4000 {
                let mut m = Match::deal(&mut rng);
                m.uncover(3, memory(d), &mut rng);
                kept += m.known[0][3].is_some() as u32;
            }
            assert!((kept as f32 / 4000.0 - want).abs() < 0.04, "{d:?}: {kept}");
        }
    }

    #[test]
    fn the_cpu_takes_the_pair_it_knows_and_chains_the_same_color() {
        let mut rng = rand::rng();
        let mut m = Match::deal(&mut rng);
        let of = |m: &Match, c: u8| -> Vec<usize> { (0..CARDS).filter(|k| m.colors[*k] == c).collect() };
        for k in of(&m, 1).into_iter().chain(of(&m, 2)) {
            m.known[0][k] = Some(m.colors[k]);
        }
        m.last = Some(2);
        let a = m.choose(0, &mut rng);
        assert_eq!(m.colors[a], 2);
        m.uncover(a, 0.0, &mut rng);
        let b = m.choose(0, &mut rng);
        assert!(b != a && m.colors[b] == 2);
        // Sin recuerdos, prueba con alguien que se pueda destapar.
        let mut blank = Match::deal(&mut rng);
        blank.uncover(5, 0.0, &mut rng);
        assert!((0..50).all(|_| blank.free(blank.choose(1, &mut rng))));
    }

    #[test]
    fn a_whole_game_between_cpus_ends_at_every_level() {
        let mut rng = rand::rng();
        for d in Difficulty::ALL {
            let mut m = Match::deal(&mut rng);
            m.refill();
            let mut plays = 0;
            while m.left() > 0 {
                for _ in 0..2 {
                    let k = m.choose(m.turn, &mut rng);
                    assert!(m.uncover(k, memory(d), &mut rng));
                }
                if m.resolve() == (Verdict::Miss { left: 0 }) {
                    m.pass();
                }
                plays += 1;
                assert!(plays < 3000, "{d:?} no termina");
            }
            assert!(m.score.iter().sum::<u32>() <= 57);
        }
    }

    #[test]
    fn walkers_never_bump_and_stay_in_the_plaza() {
        let mut rng = rand::rng();
        let mut w = spread(&mut rng);
        let (mut gone, still) = (vec![false; CARDS], vec![false; CARDS]);
        let mut walked = 0.0;
        for f in 0..6000 {
            if f == 3000 {
                (0..8).for_each(|k| gone[k] = true);
            }
            let before: Vec<Vec3> = w.iter().map(Walk::place).collect();
            stroll(&mut w, &gone, &still, 1.0 / 30.0, &mut rng);
            for i in (0..CARDS).filter(|i| !gone[*i]) {
                let p = w[i].place();
                walked += p.distance(before[i]);
                assert!(p.x.abs() < 6.0 && p.z.abs() < 2.8);
                assert!((0..i).filter(|j| !gone[*j]).all(|j| w[j].place().distance(p) > 1.2), "{i} choca");
            }
        }
        assert!(walked > 300.0, "apenas pasean: {walked}");
    }
}
