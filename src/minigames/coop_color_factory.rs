//! Fábrica de Colores: una cinta que se parte en dos, y cada mitad en otras dos. Uno manda en la
//! primera compuerta y el otro, en las dos del final, que se mueven a la vez.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use super::decor::*;
use super::shared::*;
use super::table::*;
use super::*;
use crate::avatar::{Anim, AvatarAnim};
use crate::booth::dressed;
use crate::network::Pad;
use crate::textures::Tex;

// ---------------------------------------------------------------- Reglas

/// Cajas bien puestas menos las equivocadas, para A, B y C.
const BARS: [f32; 3] = [24.0, 16.0, 8.0];
/// Cuánto tiempo sigue saliendo género.
const SHIFT: f32 = 43.0;
/// Tope por si acaso.
const LIMIT: f32 = 58.0;

/// Tolvas de izquierda a derecha: roja, azul, dorada y otra roja.
const HOPPER: [u8; 4] = [0, 1, 2, 0];
const NAME: [&str; 3] = ["roja", "azul", "dorada"];

/// Tolva a la que va una caja según por dónde la manda cada compuerta (`true`, a la derecha).
fn hopper(turn: [bool; 2]) -> usize {
    turn[0] as usize * 2 + turn[1] as usize
}

/// Hacia dónde debe mandarla la compuerta `gate`. La roja tiene tolva en las dos puntas: vale
/// cualquier lado, mientras el segundo siga al primero.
fn wanted(color: u8, gate: usize, first: bool) -> Option<bool> {
    match (color, gate) {
        (0, 0) => None,
        (0, _) => Some(first),
        (1, 0) | (2, 1) => Some(false),
        _ => Some(true),
    }
}

/// Segundos entre caja y caja: cada vez menos.
fn pace(t: f32) -> f32 {
    2.35 - 1.35 * (t / SHIFT).clamp(0.0, 1.0)
}

/// Metros por segundo de la cinta.
fn haste(t: f32) -> f32 {
    2.5 + 1.9 * (t / SHIFT).clamp(0.0, 1.0)
}

const START: Vec3 = Vec3::new(0.0, 3.5, -5.4);
const FORK: Vec3 = Vec3::new(0.0, 2.75, -2.1);

/// Punta de cada tramo: de la máquina a la primera compuerta, de ahí a una de las segundas, y
/// de ahí a su tolva.
fn leg(k: usize, turn: [bool; 2]) -> (Vec3, Vec3) {
    let side = if turn[0] { 1.0 } else { -1.0 };
    let second = Vec3::new(side * 3.5, 1.95, 0.7);
    match k {
        0 => (START, FORK),
        1 => (FORK, second),
        _ => (second, Vec3::new([-5.5, -1.75, 1.75, 5.5][hopper(turn)], 1.35, 3.3)),
    }
}

#[derive(Clone, Debug)]
struct Parcel {
    id: usize,
    color: u8,
    leg: usize,
    /// Metros recorridos en su tramo.
    run: f32,
    turn: [bool; 2],
}

impl Parcel {
    fn at(&self) -> Vec3 {
        let (a, b) = leg(self.leg, self.turn);
        a.lerp(b, (self.run / a.distance(b)).min(1.0))
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Event {
    New(usize, u8),
    /// Caja, tolva y si era la suya.
    In(usize, usize, bool),
}

#[derive(Clone, Debug, Default)]
struct Line {
    /// Compuertas: `true`, a la derecha. La segunda vale para las dos ramas.
    gate: [bool; 2],
    parcels: Vec<Parcel>,
    made: usize,
    next: f32,
    colors: Vec<u8>,
    good: u32,
    bad: u32,
}

impl Line {
    /// `dice` da un color de 0 a 2: nunca salen tres iguales seguidas.
    fn step(&mut self, t: f32, dt: f32, dice: u8) -> Vec<Event> {
        let mut out = vec![];
        if t >= self.next && t < SHIFT {
            let twice = self.colors.len() > 1 && self.colors[self.colors.len() - 2..].iter().all(|c| *c == dice);
            let color = if twice { (dice + 1) % 3 } else { dice };
            self.colors.push(color);
            self.parcels.push(Parcel { id: self.made, color, leg: 0, run: 0.0, turn: self.gate });
            out.push(Event::New(self.made, color));
            self.made += 1;
            self.next = t + pace(t);
        }
        let v = haste(t);
        let gate = self.gate;
        self.parcels.retain_mut(|p| {
            p.run += v * dt;
            let (a, b) = leg(p.leg, p.turn);
            let len = a.distance(b);
            if p.run < len {
                return true;
            }
            if p.leg < 2 {
                // Pasa por donde esté la compuerta en ese instante.
                p.turn[p.leg] = gate[p.leg];
                p.run -= len;
                p.leg += 1;
                return true;
            }
            let h = hopper(p.turn);
            out.push(Event::In(p.id, h, HOPPER[h] == p.color));
            false
        });
        for e in &out {
            if let Event::In(_, _, ok) = e {
                *(if *ok { &mut self.good } else { &mut self.bad }) += 1;
            }
        }
        out
    }

    /// La próxima caja que decide cada compuerta.
    fn coming(&self, gate: usize) -> Option<&Parcel> {
        self.parcels.iter().filter(|p| p.leg == gate).max_by(|a, b| a.run.total_cmp(&b.run))
    }

    fn net(&self) -> f32 {
        (self.good as f32 - self.bad as f32).max(0.0)
    }

    fn over(&self, t: f32) -> bool {
        t >= SHIFT && self.parcels.is_empty()
    }
}

/// Operaria de la CPU: mira la caja que viene, se lo piensa y, a veces, se lía.
#[derive(Clone, Debug)]
struct Worker {
    level: Difficulty,
    seen: Option<usize>,
    think: f32,
    slip: bool,
}

impl Worker {
    fn new(level: Difficulty) -> Self {
        Self { level, seen: None, think: 0.0, slip: false }
    }

    /// Lado que quiere poner ahora, si quiere cambiar.
    fn decide(&mut self, line: &Line, gate: usize, dt: f32) -> Option<bool> {
        let p = line.coming(gate)?;
        if self.seen != Some(p.id) {
            self.seen = Some(p.id);
            self.think = gauss(by_level(self.level, [0.5, 0.36, 0.2]), 0.1).max(0.08);
            self.slip = rand::random::<f32>() < by_level(self.level, [0.24, 0.12, 0.012]);
        }
        self.think -= dt;
        let want = wanted(p.color, gate, p.turn[0])? != self.slip;
        (self.think <= 0.0 && want != line.gate[gate]).then_some(want)
    }
}

// ---------------------------------------------------------------- Escena

const COLOR: [Color; 3] = [hex(0xee3f45), hex(0x2f86f2), hex(0xffc021)];
const STEEL: Color = hex(0x8c97a8);
const COPPER: Color = hex(0xd98a55);
const BOX: f32 = 0.38;
/// Donde está cada uno, con su palanca.
const POST: [Vec3; 2] = [Vec3::new(-2.55, 2.45, -3.4), Vec3::new(0.0, 1.15, 1.0)];

#[derive(Component, Clone, Copy)]
enum Part {
    /// Compuerta: de quién es y hacia qué lado mira en reposo.
    Arm(usize),
    /// Flecha luminosa: de quién y si es la derecha.
    Sign(usize, bool),
    Lever(usize),
    Slat { leg: usize, turn: [bool; 2], from: f32 },
    Press,
    Hopper(usize),
}

#[derive(Component)]
struct Goods(usize);

#[derive(Resource)]
struct Plant {
    line: Line,
    workers: [Worker; 2],
    root: Entity,
    roll: f32,
    moved: [f32; 2],
    bump: [f32; 4],
    mood: (f32, bool),
    end: Option<f32>,
}

/// Dibujo de cada color, para no fiarlo todo al color: triángulo, aro y estrella.
fn emblem(c: u8, tone: Color) -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Plain);
    match c {
        0 => { g.prism(&[Vec2::new(-0.42, -0.32), Vec2::new(0.42, -0.32), Vec2::new(0.0, 0.42)], 0.1, Transform::IDENTITY, tone); }
        1 => { g.torus_oriented(Vec3::ZERO, Quat::from_rotation_x(FRAC_PI_2), 0.31, 0.1, tone); }
        _ => { g.prism(&star_outline(5, 0.48, 0.21), 0.1, Transform::IDENTITY, tone); }
    }
    g
}

fn goods(c: u8) -> Geo {
    let color = COLOR[c as usize];
    let mut g = Geo::new();
    g.tex(Tex::Wood).rounded_box(Vec3::ZERO, Vec3::splat(BOX), 0.05, color);
    for s in [-1.0f32, 1.0] {
        for (x, y) in [(s * (BOX - 0.05), 0.0), (0.0, s * (BOX - 0.05))] {
            let half = if x == 0.0 { Vec3::new(BOX, 0.055, BOX + 0.02) } else { Vec3::new(0.055, BOX, BOX + 0.02) };
            g.tex(Tex::Wood).rounded_box(Vec3::new(x, y, 0.0), half, 0.02, lighten(color, 0.3));
        }
    }
    let e = emblem(c, Color::WHITE);
    g.append(&e, xyz(0.0, 0.0, BOX + 0.02).with_scale(Vec3::splat(0.55)));
    g.append(&e, xyz(0.0, BOX + 0.02, 0.0).with_rotation(Quat::from_rotation_x(-FRAC_PI_2)).with_scale(Vec3::splat(0.62)));
    g
}

/// Rueda dentada en el plano XY.
fn gear(r: f32, teeth: usize, c: Color) -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Metal).torus_oriented(Vec3::ZERO, Quat::from_rotation_x(FRAC_PI_2), r * 0.84, r * 0.13, c);
    for k in 0..teeth {
        let a = k as f32 / teeth as f32 * TAU;
        g.block_q(Vec3::new(a.cos(), a.sin(), 0.0) * r * 1.0, Quat::from_rotation_z(a), Vec3::new(r * 0.12, PI * r / teeth as f32 * 0.52, r * 0.1), c);
    }
    for k in 0..5 {
        let d = Vec2::from_angle(k as f32 / 5.0 * TAU).extend(0.0);
        g.capsule(d * r * 0.15, d * r * 0.8, r * 0.09, r * 0.06, darken(c, 0.1));
    }
    g.cylinder_z(Vec3::ZERO, r * 0.24, r * 0.16, lighten(c, 0.25));
    g
}

/// Tramo de cinta con sus barandillas y patas.
fn conveyor(g: &mut Geo, a: Vec3, b: Vec3) {
    let d = b - a;
    let q = Quat::from_rotation_y(-d.z.atan2(d.x)) * Quat::from_rotation_z((d.y / d.length()).asin());
    let (mid, half) = ((a + b) / 2.0, d.length() / 2.0);
    g.tex(Tex::Metal).block_q(mid + q * Vec3::new(0.0, -0.16, 0.0), q, Vec3::new(half, 0.12, 0.52), hex(0x353a48));
    for s in [-1.0f32, 1.0] {
        g.tex(Tex::Metal).block_q(mid + q * Vec3::new(0.0, -0.08, s * 0.58), q, Vec3::new(half, 0.13, 0.07), hex(0xe8a23a));
        for k in 0..(half * 3.0) as usize {
            let x = -half + (k as f32 + 0.5) * 2.0 * half / (half * 3.0).floor();
            g.tex(Tex::Metal).ball(mid + q * Vec3::new(x, -0.08, s * 0.65), 0.055, hex(0x6a4a2a));
        }
    }
    for k in [0.2, 0.8] {
        let p = a.lerp(b, k);
        for s in [-1.0f32, 1.0] {
            let top = p + q * Vec3::new(0.0, -0.2, s * 0.5);
            g.tex(Tex::Metal).capsule(Vec3::new(top.x, 0.0, top.z), top, 0.07, 0.07, STEEL);
        }
    }
}

/// Tubería con codos y sus bridas.
fn pipe(g: &mut Geo, pts: &[Vec3], r: f32, c: Color) {
    g.tex(Tex::Metal);
    for w in pts.windows(2) {
        g.capsule(w[0], w[1], r, r, c);
        let q = Quat::from_rotation_arc(Vec3::Y, (w[1] - w[0]).normalize_or(Vec3::Y));
        for k in [0.12, 0.88] {
            g.torus_oriented(w[0].lerp(w[1], k), q, r, r * 0.35, lighten(c, 0.25));
        }
    }
}

/// Robot de mantenimiento, con su lucecita.
fn robot(c: Color) -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Metal).rounded_box(Vec3::Y * 0.72, Vec3::new(0.36, 0.36, 0.28), 0.1, c).rounded_box(Vec3::Y * 1.36, Vec3::new(0.32, 0.22, 0.25), 0.1, lighten(c, 0.35));
    g.capsule(Vec3::Y * 1.05, Vec3::Y * 1.2, 0.09, 0.09, STEEL).capsule(Vec3::Y * 1.55, Vec3::Y * 1.8, 0.025, 0.025, STEEL);
    g.tex(Tex::Lamp).ball(Vec3::Y * 1.85, 0.075, hex(0xff5a4a));
    for s in [-1.0f32, 1.0] {
        g.tex(Tex::Plain).ball(Vec3::new(s * 0.13, 1.4, 0.24), 0.085, Color::WHITE).ball(Vec3::new(s * 0.12, 1.4, 0.31), 0.04, COAL);
        g.tex(Tex::Metal).tube(&[Vec3::new(s * 0.36, 0.92, 0.0), Vec3::new(s * 0.58, 0.72, 0.08), Vec3::new(s * 0.52, 0.5, 0.26)], 0.055, STEEL);
        g.tex(Tex::Plain).cylinder_z(Vec3::new(s * 0.3, 0.2, 0.0), 0.2, 0.24, hex(0x343846));
    }
    g.tex(Tex::Plain).tube(&[Vec3::new(-0.1, 1.27, 0.26), Vec3::new(0.0, 1.24, 0.265), Vec3::new(0.1, 1.27, 0.26)], 0.018, COAL);
    g
}

fn scenery(kit: &mut Kit) -> Vec<Entity> {
    let back = -9.0;
    let set = kit.scenery("coop_color_factory", 0, || {
        let mut g = Geo::new();
        // Suelo de cemento con sus franjas de seguridad.
        ground(&mut g, Tex::Concrete, 0.0, 34.0, hex(0xb9a893));
        for k in 0..40 {
            let x = (k as f32 - 19.5) * 0.62;
            g.tex(Tex::Plain).block(Vec3::new(x, 0.012, 5.35), Vec3::new(0.31, 0.012, 0.2), if k % 2 == 0 { hex(0xffc021) } else { hex(0x34343c) });
        }
        // Nave: ladrillo, zócalo, pilares, ventanales y cerchas.
        g.tex(Tex::Brick).block(Vec3::new(0.0, 5.5, back - 0.3), Vec3::new(19.0, 5.6, 0.3), hex(0xf2c6a4));
        g.tex(Tex::Metal).block(Vec3::new(0.0, 0.6, back + 0.04), Vec3::new(19.0, 0.6, 0.06), hex(0x3f7f86));
        for s in [-1.0f32, 1.0] {
            g.tex(Tex::Brick).block(Vec3::new(s * 13.5, 5.5, -2.0), Vec3::new(0.3, 5.6, 7.4), hex(0xe2b08c));
            for z in [-6.5f32, -2.5, 1.5] {
                g.tex(Tex::Metal).block(Vec3::new(s * 13.1, 5.0, z), Vec3::new(0.2, 5.0, 0.24), hex(0x4a6f7c));
            }
        }
        for k in 0..6 {
            let x = (k as f32 - 2.5) * 5.2;
            g.tex(Tex::Metal).block(Vec3::new(x, 5.4, back + 0.15), Vec3::new(0.22, 5.4, 0.2), hex(0x4a6f7c));
            for j in 0..9 {
                g.ball(Vec3::new(x, 0.8 + j as f32 * 1.1, back + 0.36), 0.06, hex(0x7fa0aa));
            }
        }
        for k in 0..5 {
            let x = (k as f32 - 2.0) * 5.2;
            g.tex(Tex::Metal).block(Vec3::new(x, 7.4, back + 0.05), Vec3::new(1.75, 1.75, 0.08), hex(0x3a4a56));
            for i in 0..12 {
                let p = Vec3::new(x - 1.2 + (i % 4) as f32 * 0.8, 6.3 + (i / 4) as f32 * 1.1, back + 0.14);
                g.tex(Tex::Lamp).block(p, Vec3::new(0.36, 0.49, 0.02), mix(hex(0xffc877), hex(0x9fdcf0), dice(k * 12 + i) * 0.75));
            }
        }
        // Tuberías de cobre y de color, a varias alturas.
        pipe(&mut g, &[Vec3::new(-13.0, 4.6, back + 0.7), Vec3::new(-5.0, 4.6, back + 0.7), Vec3::new(-5.0, 9.6, back + 0.7)], 0.26, COPPER);
        pipe(&mut g, &[Vec3::new(13.0, 3.9, back + 0.8), Vec3::new(4.4, 3.9, back + 0.8), Vec3::new(4.4, 9.6, back + 0.8)], 0.3, hex(0x4fa394));
        pipe(&mut g, &[Vec3::new(-12.7, 0.0, -5.6), Vec3::new(-12.7, 6.2, -5.6), Vec3::new(-12.7, 6.2, 3.0)], 0.24, hex(0xc85a4a));
        pipe(&mut g, &[Vec3::new(12.7, 0.0, -4.6), Vec3::new(12.7, 5.4, -4.6), Vec3::new(12.7, 5.4, 3.0)], 0.24, COPPER);
        // Dos calderas con sus manómetros.
        for (s, c) in [(-1.0f32, hex(0xc9604a)), (1.0, hex(0x3f8f9c))] {
            let at = Vec3::new(s * 9.6, 0.0, -6.2);
            g.tex(Tex::Metal).cylinder(at, 1.55, 3.7, 0.2, c).lathe(at + Vec3::Y * 3.7, &[(1.5, 0.0), (1.2, 0.5), (0.5, 0.85), (0.0, 0.9)], 32, lighten(c, 0.12));
            for y in [0.6, 1.9, 3.2] {
                g.torus(at + Vec3::Y * y, 1.56, 0.075, COPPER);
            }
            g.capsule(at + Vec3::Y * 4.5, at + Vec3::Y * 9.4, 0.3, 0.3, STEEL);
            g.tex(Tex::Plain).cylinder_z(at + Vec3::new(-s * 0.4, 2.55, 1.52), 0.44, 0.09, COPPER).cylinder_z(at + Vec3::new(-s * 0.4, 2.55, 1.58), 0.36, 0.06, Color::WHITE);
            g.block_q(at + Vec3::new(-s * 0.32, 2.62, 1.66), Quat::from_rotation_z(-0.8), Vec3::new(0.025, 0.2, 0.015), hex(0xe03a3a));
            g.tex(Tex::Lamp).rounded_box(at + Vec3::new(-s * 0.4, 1.15, 1.48), Vec3::new(0.46, 0.3, 0.09), 0.08, hex(0xff9a34));
            for k in 0..4 {
                g.tex(Tex::Metal).block(at + Vec3::new(-s * 0.4 - 0.3 + 0.2 * k as f32, 1.15, 1.58), Vec3::new(0.035, 0.3, 0.02), hex(0x3a3a44));
            }
        }
        // La máquina que fabrica cajas.
        let m = START - Vec3::Z * 1.3;
        g.tex(Tex::Metal).rounded_box(Vec3::new(m.x, 2.2, m.z - 0.1), Vec3::new(2.1, 2.2, 1.15), 0.18, hex(0x4a7fa6));
        g.rounded_box(Vec3::new(m.x, 4.9, m.z - 0.1), Vec3::new(1.55, 0.65, 0.95), 0.2, hex(0x5f97bd));
        g.tex(Tex::Plain).rounded_box(Vec3::new(m.x, 3.95, m.z + 1.06), Vec3::new(0.68, 0.62, 0.06), 0.08, hex(0x1c1f2c));
        for k in 0..3 {
            g.tex(Tex::Lamp).ball(Vec3::new(m.x - 0.55 + 0.55 * k as f32, 5.05, m.z + 0.86), 0.17, COLOR[k]);
        }
        for s in [-1.0f32, 1.0] {
            for (k, y) in [0.8f32, 2.1, 3.4].into_iter().enumerate() {
                g.tex(Tex::Metal).torus_oriented(Vec3::new(m.x + s * 1.45, y, m.z + 1.06), Quat::from_rotation_x(FRAC_PI_2), 0.34, 0.07, COPPER);
                g.tex(Tex::Plain).cylinder_z(Vec3::new(m.x + s * 1.45, y, m.z + 1.05), 0.3, 0.04, [hex(0xfff3dc), hex(0x2a2e3c), hex(0xfff3dc)][k]);
            }
        }
        // Cintas.
        for (k, turn) in [(0, [false, false]), (1, [false, false]), (1, [true, false]), (2, [false, false]), (2, [false, true]), (2, [true, false]), (2, [true, true])] {
            let (a, b) = leg(k, turn);
            conveyor(&mut g, a, b);
        }
        // Mesas giratorias bajo las compuertas.
        for p in [FORK, leg(1, [false; 2]).1, leg(1, [true, false]).1] {
            g.tex(Tex::Metal).cylinder(p - Vec3::Y * 0.3, 0.8, 0.29, 0.05, hex(0x4a5266)).cylinder(Vec3::new(p.x, 0.0, p.z), 0.34, p.y - 0.3, 0.02, STEEL);
            g.tex(Tex::Metal).torus(p - Vec3::Y * 0.02, 0.74, 0.05, hex(0xe8a23a));
        }
        // Plataformas de los dos puestos.
        for (i, p) in POST.into_iter().enumerate() {
            g.tex(Tex::Metal).rounded_box(p - Vec3::Y * 0.1, Vec3::new(0.95, 0.1, 0.72), 0.05, STEEL);
            g.tex(Tex::Lamp).block(p + Vec3::new(0.0, -0.1, 0.73), Vec3::new(0.93, 0.06, 0.02), PLAYER_COLORS[i]);
            for (x, z) in [(-0.8, -0.55), (0.8, -0.55), (-0.8, 0.55), (0.8, 0.55)] {
                g.tex(Tex::Metal).capsule(Vec3::new(p.x + x, 0.0, p.z + z), Vec3::new(p.x + x, p.y - 0.15, p.z + z), 0.07, 0.07, hex(0x5a6474));
            }
            let b = p + LEVER;
            g.tex(Tex::Metal).rounded_box(b + Vec3::Y * 0.36, Vec3::new(0.2, 0.36, 0.17), 0.06, lighten(PLAYER_COLORS[i], 0.15));
        }
        // Lámparas de techo.
        for x in [-7.5f32, -2.5, 2.5, 7.5] {
            g.tex(Tex::Metal).capsule(Vec3::new(x, 7.8, -3.4), Vec3::new(x, 11.0, -3.4), 0.03, 0.03, hex(0x3a3a44));
            g.lathe(Vec3::new(x, 7.3, -3.4), &[(0.72, 0.0), (0.5, 0.28), (0.16, 0.46), (0.0, 0.5)], 24, hex(0x3f7f86));
            g.tex(Tex::Lamp).ellipsoid_res(Vec3::new(x, 7.3, -3.4), Vec3::new(0.42, 0.16, 0.42), hex(0xffe0a0), 16, 8);
        }
        // Primer término y rincones: palés, cajas, bidones y el robot.
        for (s, z) in [(-1.0f32, 3.4f32), (1.0, 3.0), (-1.0, -1.2), (1.0, -1.6)] {
            let x = s * (9.4 + 0.5 * (z - 3.0).abs() * 0.3);
            for k in 0..5 {
                g.tex(Tex::Wood).block(Vec3::new(x, 0.18, z - 0.8 + 0.4 * k as f32), Vec3::new(1.1, 0.05, 0.15), OAK);
            }
            for k in 0..5usize {
                let (i, j) = (k % 3, k / 3);
                let c = ((k as f32 + z).abs() as usize + (s > 0.0) as usize) % 3;
                g.append(&goods(c as u8), put(x - 0.75 + 0.76 * i as f32 + 0.38 * j as f32, 0.62 + 0.77 * j as f32, z + 0.1 * dice(k), 0.12 * (dice(k + 5) - 0.5), 1.0));
            }
            for k in 0..2 {
                g.append(&crate::props::barrel([hex(0x4fa394), COPPER][k]), put(x + s * (1.7 + 0.3 * k as f32), 0.0, z - 0.9 + 1.1 * k as f32, k as f32, 0.95));
            }
        }
        g.append(&robot(hex(0xf2b23a)), put(-7.7, 0.0, 4.2, 0.5, 1.05));
        g.append(&robot(hex(0x6fc0b8)), put(7.6, 0.0, 4.4, -0.5, 1.0));
        g
    });
    let mut kids = vec![set, crate::sky::dome(kit, hex(0x6f5a4e), hex(0x2c2a36))];
    // Engranajes que se muerden entre sí.
    for (x, y, r, teeth, c, dir) in [(-1.95f32, 6.0f32, 1.0f32, 14usize, COPPER, 1.0f32), (-3.6, 5.05, 0.8, 11, hex(0x4fa394), -1.0), (1.95, 6.0, 1.0, 14, hex(0xe8a23a), -1.0), (3.55, 5.0, 0.8, 11, hex(0xc85a4a), 1.0), (-7.4, 7.0, 1.5, 20, hex(0xb98a5a), 1.0), (7.4, 7.0, 1.5, 20, COPPER, -1.0), (-10.2, 6.3, 1.2, 16, hex(0xe8a23a), -1.0), (10.2, 6.3, 1.2, 16, hex(0x4fa394), 1.0)] {
        let e = kit.toy(gear(r, teeth, c), xyz(x, y, if x.abs() < 4.0 { -7.0 } else { back + 0.9 }));
        kit.commands.entity(e).insert(Spin(Vec3::Z * dir * 1.0 / r));
        kids.push(e);
    }
    // Vapor de calderas y máquina.
    let soft = kit.material("fabrica-vapor", Color::WHITE, |c| StandardMaterial { base_color: c.with_alpha(0.2), alpha_mode: AlphaMode::Blend, perceptual_roughness: 1.0, reflectance: 0.0, ..default() });
    let ball = kit.ball();
    for k in 0..26usize {
        let (x, z) = [(-9.6, -4.8), (9.6, -4.8), (-1.4, -6.4), (1.4, -6.4)][k % 4];
        let low = [4.2, 4.2, 5.4, 5.4][k % 4];
        kids.push(kit.commands.spawn((Mesh3d(ball.clone()), MeshMaterial3d(soft.clone()), xyz(x + 0.8 * (dice(k) - 0.5), low + 4.6 * dice(k + 30), z).with_scale(Vec3::splat(0.28 + 0.34 * dice(k + 60))), Flake { velocity: Vec3::Y * (0.7 + 0.6 * dice(k + 9)), low, high: low + 4.6 }, NotShadowCaster)).id());
    }
    kids.push(lamp(kit, Vec3::new(-5.0, 6.6, -1.6), hex(0xffc98a), 900_000.0, 17.0));
    kids.push(lamp(kit, Vec3::new(5.0, 6.6, -1.6), hex(0xffc98a), 900_000.0, 17.0));
    kids
}

/// La palanca, respecto a los pies de quien la lleva.
const LEVER: Vec3 = Vec3::new(0.74, 0.0, 0.36);

/// Compuertas, flechas, tolvas, tablillas de la cinta y prensa.
fn machinery(kit: &mut Kit) -> Vec<Entity> {
    let mut kids = vec![];
    for (i, p) in [(0, FORK), (1, leg(1, [false; 2]).1), (1, leg(1, [true, false]).1)] {
        let c = PLAYER_COLORS[i];
        let mut g = Geo::new();
        // Pala desviadora: nace en el poste de atrás y cruza la cinta.
        g.tex(Tex::Metal).cylinder(Vec3::NEG_Y * 0.05, 0.17, 1.15, 0.04, hex(0xf3f3f8));
        g.rounded_box(Vec3::new(0.0, 0.42, 0.72), Vec3::new(0.085, 0.3, 0.72), 0.05, c);
        for k in 0..3 {
            g.tex(Tex::Plain).block_q(Vec3::new(0.0, 0.42, 0.3 + 0.42 * k as f32), Quat::from_rotation_x(0.6), Vec3::new(0.095, 0.3, 0.06), Color::WHITE);
        }
        g.tex(Tex::Lamp).ball(Vec3::Y * 1.2, 0.15, lighten(c, 0.3));
        let e = kit.toy(g, Transform::from_translation(p + Vec3::new(0.0, 0.0, -0.55)));
        kit.commands.entity(e).insert(Part::Arm(i));
        kids.push(e);
        // Dos flechas junto a la compuerta: se enciende la que manda.
        for right in [false, true] {
            let s = if right { 1.0 } else { -1.0 };
            let mut g = Geo::new();
            g.tex(Tex::Plain).prism(&[Vec2::new(-0.42, -0.13), Vec2::new(0.02, -0.13), Vec2::new(0.02, 0.13), Vec2::new(-0.42, 0.13)], 0.12, Transform::IDENTITY, Color::WHITE);
            g.prism(&[Vec2::new(0.0, -0.32), Vec2::new(0.45, 0.0), Vec2::new(0.0, 0.32)], 0.12, Transform::IDENTITY, Color::WHITE);
            g.paint(|_, _| lighten(c, 0.12));
            let glow = kit.mats.glow.clone();
            let q = Quat::from_rotation_x(-0.45) * Quat::from_rotation_z(if right { 0.0 } else { PI });
            let e = kit.geo(g, &glow, Transform::from_translation(p + Vec3::new(s * 0.62, 1.45, -0.6)).with_rotation(q));
            kit.commands.entity(e).insert((Part::Sign(i, right), NotShadowCaster));
            kids.push(e);
        }
    }
    for (i, p) in POST.into_iter().enumerate() {
        let mut g = Geo::new();
        g.tex(Tex::Metal).capsule(Vec3::ZERO, Vec3::Y * 0.6, 0.045, 0.04, hex(0xf3f3f8));
        g.tex(Tex::Plain).ball(Vec3::Y * 0.68, 0.13, hex(0xee3f45));
        let e = kit.toy(g, Transform::from_translation(p + LEVER + Vec3::Y * 0.68));
        kit.commands.entity(e).insert(Part::Lever(i));
        kids.push(e);
    }
    for (h, c) in HOPPER.into_iter().enumerate() {
        let color = COLOR[c as usize];
        let turn = [h > 1, h % 2 == 1];
        let end = leg(2, turn).1;
        let mut g = Geo::new();
        // Embudo hondo con el borde bien gordo y su cartel delante.
        g.tex(Tex::Metal).lathe(Vec3::ZERO, &[(0.42, -1.1), (0.5, -0.55), (1.12, 0.1)], 28, color);
        g.lathe(Vec3::ZERO, &[(1.02, 0.1), (0.7, -0.28), (0.0, -0.3)], 28, darken(color, 0.45));
        // El dibujo también en el fondo: el marcador puede tapar el cartel.
        g.tex(Tex::Plain).append(&emblem(c, lighten(color, 0.55)), xyz(0.0, -0.24, 0.0).with_rotation(Quat::from_rotation_x(-FRAC_PI_2)).with_scale(Vec3::splat(1.15)));
        g.torus(Vec3::Y * 0.1, 1.08, 0.12, lighten(color, 0.35));
        g.tex(Tex::Metal).cylinder(Vec3::NEG_Y * 1.12, 0.52, 0.2, 0.04, STEEL);
        g.tex(Tex::Plain).rounded_box_q(Vec3::new(0.0, -0.42, 1.12), Quat::from_rotation_x(-0.35), Vec3::new(0.8, 0.52, 0.07), 0.08, color);
        g.append(&emblem(c, Color::WHITE), xyz(0.0, -0.4, 1.23).with_rotation(Quat::from_rotation_x(-0.35)).with_scale(Vec3::splat(0.95)));
        let e = kit.toy(g, Transform::from_translation(Vec3::new(end.x, 1.12, 4.05)));
        kit.commands.entity(e).insert(Part::Hopper(h));
        kids.push(e);
    }
    let slat = kit.cached("fabrica-tablilla", || {
        let mut g = Geo::new();
        g.tex(Tex::Plain).block(Vec3::ZERO, Vec3::new(0.035, 0.012, 0.47), hex(0x707a90));
        g
    });
    let m = kit.mats.toy.clone();
    for (k, turn) in [(0, [false, false]), (1, [false, false]), (1, [true, false]), (2, [false, false]), (2, [false, true]), (2, [true, false]), (2, [true, true])] {
        let (a, b) = leg(k, turn);
        let n = (a.distance(b) / 0.5) as usize;
        for j in 0..n {
            kids.push(kit.commands.spawn((Mesh3d(slat.clone()), MeshMaterial3d(m.clone()), slat_at(k, turn, j as f32 / n as f32), Part::Slat { leg: k, turn, from: j as f32 / n as f32 }, NotShadowCaster)).id());
        }
    }
    // Pistón de la máquina.
    let mut g = Geo::new();
    g.tex(Tex::Metal).cylinder(Vec3::ZERO, 0.34, 1.0, 0.05, hex(0xe6e9f0)).cylinder(Vec3::Y * 0.9, 0.62, 0.26, 0.06, hex(0xe8a23a));
    let e = kit.toy(g, xyz(0.0, 5.3, START.z - 1.4));
    kit.commands.entity(e).insert(Part::Press);
    kids.push(e);
    kids
}

fn slat_at(k: usize, turn: [bool; 2], u: f32) -> Transform {
    let (a, b) = leg(k, turn);
    let d = b - a;
    Transform::from_translation(a.lerp(b, u) - Vec3::Y * 0.03).with_rotation(Quat::from_rotation_y(-d.z.atan2(d.x)) * Quat::from_rotation_z((d.y / d.length()).asin()))
}

pub fn plugin(app: &mut App) {
    install(app, MinigameId::CoopColorFactory, setup, play);
}

fn stance(i: usize) -> Transform {
    let p = POST[i];
    put(p.x, p.y, p.z, 0.3, 1.15)
}

fn setup(mut kit: Kit, session: Res<Session>, lobby: Res<Lobby>, mut rig: ResMut<CameraRig>) {
    let root = scene_root(&mut kit);
    let mut kids = scenery(&mut kit);
    kids.extend(machinery(&mut kit));
    for i in 0..session.len().min(2) {
        let e = player(&mut kit, &session, i, stance(i), Anim::Idle);
        name_over(&mut kit, e, i, &session, 2.15);
        kids.push(e);
    }
    kit.adopt(root, &kids);
    rig.cut_to(Vec3::new(0.0, 10.4, 14.8), Vec3::new(0.0, 1.45, -1.0), 0.63);
    kit.commands.insert_resource(Plant {
        line: Line { next: 0.5, ..default() },
        workers: [Worker::new(lobby.difficulty), Worker::new(lobby.difficulty)],
        root,
        roll: 0.0,
        moved: [-9.0; 2],
        bump: [-9.0; 4],
        mood: (-9.0, true),
        end: None,
    });
}

fn play(
    mut kit: Kit,
    mut table: Table,
    mut s: ResMut<Plant>,
    mut parts: Query<(&Part, &mut Transform)>,
    mut boxes: Query<(Entity, &Goods, &mut Transform), Without<Part>>,
    mut actors: Query<(&Actor, &mut AvatarAnim)>,
) {
    let s = &mut *s;
    let (t, dt) = (table.t(), table.dt());
    let mut turn: Vec<(usize, bool)> = table.picked().into_iter().filter(|(i, _)| *i < 2).map(|(i, k)| (i, k == 1)).collect();
    for i in 0..2 {
        if table.bot(i) {
            turn.extend(s.workers[i].decide(&s.line, i, dt).map(|k| (i, k)));
        }
    }
    for (i, right) in turn {
        if s.line.gate[i] != right {
            s.line.gate[i] = right;
            s.moved[i] = t;
            sfx(&mut kit.commands, Sfx::Land);
        }
    }
    for e in s.line.step(t, dt, rand::random_range(0..3)) {
        match e {
            Event::New(id, c) => {
                let mesh = kit.cached_kind("fabrica-caja", c as usize, || goods(c));
                let m = kit.mats.toy.clone();
                let b = kit.commands.spawn((Mesh3d(mesh), MeshMaterial3d(m), Transform::from_translation(START), Goods(id))).id();
                kit.adopt(s.root, &[b]);
                sfx(&mut kit.commands, Sfx::Puff);
            }
            Event::In(id, h, ok) => {
                s.bump[h] = t;
                s.mood = (t, ok);
                let end = leg(2, [h > 1, h % 2 == 1]).1;
                let (at, c) = (end + Vec3::new(0.0, 0.5, 0.7), COLOR[HOPPER[h] as usize]);
                if ok {
                    burst(&mut kit, at, lighten(c, 0.2), 12, 0.11, 3.2);
                    pop_text(&mut kit, at + Vec3::Y * 0.9, "+1", 40.0, c, 0.7);
                    sfx(&mut kit.commands, Sfx::Note((s.line.good % 4) as u8));
                } else {
                    smoke(&mut kit, at, hex(0x5a5560), 0.7);
                    pop_text(&mut kit, at + Vec3::Y * 0.9, "¡Ahí no!", 34.0, hex(0xe0303a), 0.9);
                    sfx(&mut kit.commands, Sfx::Bad);
                    table.rig.shake = 0.2;
                    (0..2).for_each(|i| jolt(&mut kit, i));
                }
                if let Some((e, _, p)) = boxes.iter().find(|b| b.1.0 == id) {
                    // Dentro, o de rebote hacia el suelo de la fábrica.
                    let to = if ok { Vec3::new(end.x, 0.3, 4.05) } else { Vec3::new(end.x * 1.25, BOX, 7.2) };
                    kit.commands.entity(e).remove::<Goods>().insert((Toss { from: p.translation, to, height: if ok { 0.5 } else { 2.2 }, spin: if ok { Vec3::X } else { Vec3::new(7.0, 3.0, 2.0) }, t: 0.0, seconds: if ok { 0.32 } else { 0.8 }, vanish: ok }, Ttl(if ok { 0.6 } else { 1.8 })));
                }
            }
        }
    }
    for (_, b, mut at) in &mut boxes {
        if let Some(p) = s.line.parcels.iter().find(|p| p.id == b.0) {
            let (a, c) = leg(p.leg, p.turn);
            let d = c - a;
            let want = Quat::from_rotation_arc(Vec3::Z, Vec3::new(d.x * 0.7, d.y, d.z).normalize());
            at.translation = p.at() + Vec3::Y * (BOX + 0.02);
            at.rotation = at.rotation.slerp(want, 1.0 - (-9.0 * dt).exp());
        }
    }
    s.roll += haste(t) * dt;
    let ease = 1.0 - (-18.0 * dt).exp();
    for (p, mut at) in &mut parts {
        match *p {
            // La pala cruza hacia el lado contrario: así desvía.
            Part::Arm(i) => at.rotation = at.rotation.slerp(Quat::from_rotation_y(if s.line.gate[i] { -0.75 } else { 0.75 }), ease),
            Part::Sign(i, right) => {
                let on = s.line.gate[i] == right;
                at.scale = at.scale.lerp(Vec3::splat(if on { 1.12 + 0.1 * (t * 8.0).sin() } else { 0.3 }), ease);
            }
            Part::Lever(i) => at.rotation = at.rotation.slerp(Quat::from_rotation_z(if s.line.gate[i] { -0.6 } else { 0.6 }), ease),
            Part::Slat { leg: k, turn, from } => {
                let (a, b) = leg(k, turn);
                *at = slat_at(k, turn, (from + s.roll / a.distance(b)).fract());
            }
            Part::Press => {
                // Baja de golpe justo antes de cada caja.
                let left = s.line.next - t;
                at.translation.y = 5.3 + 0.5 * if left < 0.0 { 0.0 } else { (left * 2.5).min(1.0) };
            }
            Part::Hopper(h) => {
                let k = ((t - s.bump[h]) / 0.35).clamp(0.0, 1.0);
                let q = (k * PI).sin() * 0.14;
                at.scale = Vec3::new(1.0 + q, 1.0 - q, 1.0 + q);
            }
        }
    }
    let over = s.line.over(t) || t > LIMIT;
    if over && s.end.is_none() {
        s.end = Some(t);
        if s.line.net() >= BARS[2] {
            hooray(&mut kit, Vec3::new(0.0, 4.4, 1.0));
        }
        shout(&mut kit.commands, "¡Fin del turno!", GOLD, 1.5);
        sfx(&mut kit.commands, Sfx::Bell);
    }
    for (a, mut anim) in &mut actors {
        let i = a.0.min(1);
        anim.play(match s.end {
            Some(_) => if s.line.net() >= BARS[2] { Anim::Party } else { Anim::Sad },
            None if t - s.moved[i] < 0.35 => Anim::Point(if s.line.gate[i] { 3 } else { 2 }),
            None if t - s.mood.0 < 0.8 => if s.mood.1 { Anim::Cheer } else { Anim::Fright },
            None => Anim::Idle,
        });
    }
    table.clock(if s.end.is_some() { "¡Fin!".into() } else { format!("{}", (SHIFT - t).max(0.0).ceil()) });
    for i in 0..2 {
        let n = s.line.net();
        table.score(i, format!("{n:.0} {}", if n == 1.0 { "caja" } else { "cajas" }));
        let side = if s.line.gate[i] { "DERECHA" } else { "IZQUIERDA" };
        let text = match s.line.coming(i) {
            Some(p) => format!("Viene una {}. Ahora mandas a la {side}", NAME[p.color as usize]),
            None => format!("Ahora mandas a la {side}"),
        };
        table.pad(i, text, s.end.is_none(), Pad::Sides);
    }
    if s.end.is_some_and(|e| t > e + 2.0) {
        table.record_pair(s.line.net());
        table.finish_coop(Rank::above(s.line.net(), BARS), format!("{} bien y {} mal", s.line.good, s.line.bad));
    }
}

pub fn miniature(kit: &mut Kit, kids: &mut Vec<Entity>) -> (Vec3, Vec3, f32, Color) {
    kids.extend(scenery(kit));
    kids.extend(machinery(kit));
    for (c, k, turn, u) in [(2u8, 0, [false; 2], 0.5f32), (0, 1, [false; 2], 0.45), (1, 1, [true, false], 0.55), (0, 2, [false; 2], 0.45), (2, 2, [true, false], 0.5)] {
        let (a, b) = leg(k, turn);
        let p = a.lerp(b, u) + Vec3::Y * (BOX * 1.25);
        kids.push(kit.toy(goods(c), put(p.x, p.y, p.z, 0.3, 1.25)));
    }
    for (i, at) in [put(-2.4, 2.45, -3.2, 0.5, 1.15), put(0.0, 1.15, 1.2, -0.1, 1.3)].into_iter().enumerate() {
        kids.push(kit.avatar_playing(&dressed(i + 2, [3, 1][i]), at, [Anim::Point(3), Anim::Cheer][i], 0.5));
    }
    (Vec3::new(1.6, 7.2, 12.4), Vec3::new(0.1, 2.5, -0.4), 0.58, hex(0xb98a6a))
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 1.0 / 60.0;

    #[test]
    fn every_colour_has_its_way() {
        for color in 0..3u8 {
            for first in [false, true] {
                // La primera compuerta puede fallar; si acierta, la segunda siempre tiene salida.
                let one = wanted(color, 0, first).unwrap_or(first);
                let two = wanted(color, 1, one).unwrap();
                assert_eq!(HOPPER[hopper([one, two])], color);
            }
        }
        // Cada tramo empieza donde acaba el anterior.
        for a in [false, true] {
            assert_eq!(leg(0, [a, a]).1, leg(1, [a, a]).0);
            assert_eq!(leg(1, [a, a]).1, leg(2, [a, !a]).0);
        }
    }

    #[test]
    fn a_parcel_follows_the_gates_as_they_are_when_it_passes() {
        let mut l = Line { next: 0.0, gate: [false, true], ..default() };
        l.step(0.0, DT, 1);
        l.next = 1e9;
        let mut t = 0.0;
        while l.parcels[0].leg == 0 {
            t += DT;
            l.step(t, DT, 0);
        }
        // Ya ha pasado: mover la primera compuerta no la cambia de rama.
        l.gate[0] = true;
        let mut out = vec![];
        while out.is_empty() {
            t += DT;
            out = l.step(t, DT, 0);
        }
        assert_eq!(out, [Event::In(0, 1, true)]);
        assert_eq!((l.good, l.bad), (1, 0));
    }

    fn shift(mut hands: impl FnMut(&Line, usize) -> Option<bool>) -> Line {
        let mut l = Line { next: 0.5, ..default() };
        let mut t = 0.0;
        while !l.over(t) {
            t += DT;
            assert!(t < LIMIT, "la jornada no acaba");
            for i in 0..2 {
                if let Some(k) = hands(&l, i) {
                    l.gate[i] = k;
                }
            }
            l.step(t, DT, rand::random_range(0..3));
        }
        assert!(l.colors.windows(3).all(|c| c[0] != c[1] || c[1] != c[2]));
        l
    }

    #[test]
    fn two_careful_people_sort_everything() {
        let l = shift(|l, i| l.coming(i).and_then(|p| wanted(p.color, i, p.turn[0])));
        assert!(l.bad == 0 && l.good as f32 >= BARS[0] + 2.0, "{} {}", l.good, l.bad);
        assert!((27..36).contains(&l.good), "{}", l.good);
        // Y sin tocar nada, ni una C.
        assert_eq!(Rank::above(shift(|_, _| None).net(), BARS), Rank::D);
    }

    #[test]
    fn two_bots_get_a_fair_mark() {
        let marks = |level| {
            let mut v: Vec<f32> = (0..80).map(|_| { let mut w = [Worker::new(level), Worker::new(level)]; shift(|l, i| w[i].decide(l, i, DT)).net() }).collect();
            v.sort_by(f32::total_cmp);
            v
        };
        let [easy, medium, hard] = [Difficulty::Easy, Difficulty::Medium, Difficulty::Hard].map(marks);
        println!("fácil {:?} medio {:?} difícil {:?}", (easy[4], easy[40], easy[75]), (medium[4], medium[40], medium[75]), (hard[4], hard[40], hard[75]));
        assert!(medium.iter().filter(|h| matches!(Rank::above(**h, BARS), Rank::B | Rank::C)).count() >= 68);
        assert!(hard.iter().filter(|h| Rank::above(**h, BARS) == Rank::A).count() >= 60);
    }
}
