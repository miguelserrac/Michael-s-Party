//! Laberinto Inclinado: un tablero de artesano con una bola dorada. Uno lo inclina de lado a lado
//! y el otro, de arriba abajo.

use std::f32::consts::{FRAC_PI_2, TAU};

use super::decor::*;
use super::shared::HIDDEN;
use super::table::*;
use super::*;
use crate::avatar::{Anim, AvatarAnim};
use crate::booth::dressed;
use crate::network::Pad;
use crate::textures::Tex;

// ---------------------------------------------------------------- Tablero

const COLS: usize = 10;
const ROWS: usize = 6;
/// Lado de cada casilla.
const CELL: f32 = 1.2;
/// Medio grosor de las paredes.
const WALL: f32 = 0.085;
const BALL: f32 = 0.27;
const HOLE: f32 = 0.4;

type Cell = (usize, usize);

/// El buen camino, de la salida a la meta. La fila 0 es la más cercana a la cámara.
const PATH: [Cell; 35] = [
    (0, 5), (1, 5), (2, 5), (2, 4), (2, 3), (1, 3), (0, 3), (0, 2), (0, 1), (1, 1), (2, 1), (3, 1), (3, 2), (3, 3), (4, 3), (4, 4), (5, 4), (6, 4),
    (6, 3), (6, 2), (5, 2), (5, 1), (5, 0), (6, 0), (7, 0), (7, 1), (8, 1), (8, 2), (8, 3), (8, 4), (9, 4), (9, 3), (9, 2), (9, 1), (9, 0),
];
/// Agujeros, y las casillas desde las que se cae en ellos.
const HOLES: [(Cell, &[Cell]); 14] = [
    ((3, 5), &[(2, 5)]), ((0, 4), &[(0, 3)]), ((0, 0), &[(0, 1)]), ((2, 0), &[(2, 1), (1, 0)]), ((4, 1), &[(3, 1)]), ((4, 2), &[(3, 2)]), ((5, 3), &[(4, 3)]),
    ((4, 5), &[(4, 4)]), ((6, 5), &[(6, 4), (5, 5)]), ((7, 4), &[(6, 4)]), ((4, 0), &[(5, 0)]), ((8, 0), &[(7, 0)]), ((7, 2), &[(8, 2), (7, 3)]), ((8, 5), &[(8, 4)]),
];
/// Rincones con moneda y por dónde se entra.
const NOOKS: [(Cell, Cell); 6] = [((1, 4), (1, 3)), ((1, 0), (1, 1)), ((5, 5), (5, 4)), ((7, 3), (8, 3)), ((9, 5), (9, 4)), ((6, 1), (6, 0))];
/// Monedas que pillan de paso.
const EASY_COINS: [Cell; 2] = [(1, 5), (6, 3)];
/// Puntos seguros, como lugar del camino.
const SAFE: [usize; 6] = [0, 6, 12, 18, 25, 30];
/// Lo que descuenta cada moneda.
const COIN: f32 = 1.5;

/// Tiempo, ya con las monedas descontadas, para A, B y C.
const BARS: [f32; 3] = [23.5, 33.0, 47.0];
const LIMIT: f32 = 58.0;

fn center(c: Cell) -> Vec2 {
    Vec2::new((c.0 as f32 - (COLS - 1) as f32 / 2.0) * CELL, (c.1 as f32 - (ROWS - 1) as f32 / 2.0) * CELL)
}

fn cell_of(p: Vec2) -> Cell {
    let f = |v: f32, n: usize| ((v / CELL + n as f32 / 2.0).floor().max(0.0) as usize).min(n - 1);
    (f(p.x, COLS), f(p.y, ROWS))
}

fn is_hole(c: Cell) -> bool {
    HOLES.iter().any(|h| h.0 == c)
}

/// Pasos abiertos entre casillas vecinas.
fn links() -> Vec<(Cell, Cell)> {
    let mut v: Vec<(Cell, Cell)> = PATH.windows(2).map(|w| (w[0], w[1])).collect();
    v.extend(HOLES.iter().flat_map(|(h, from)| from.iter().map(|f| (*h, *f))));
    v.extend(NOOKS);
    v
}

/// Paredes, como centro y medio tamaño, y casillas macizas.
fn build() -> (Vec<(Vec2, Vec2)>, Vec<Cell>) {
    let open = links();
    let joined = |a: Cell, b: Cell| open.contains(&(a, b)) || open.contains(&(b, a));
    let used = |c: Cell| PATH.contains(&c) || is_hole(c) || NOOKS.iter().any(|n| n.0 == c);
    let mut walls = vec![];
    let mut solid = vec![];
    for y in 0..ROWS {
        for x in 0..COLS {
            if !used((x, y)) {
                solid.push((x, y));
            }
            let c = center((x, y));
            if x + 1 < COLS && !joined((x, y), (x + 1, y)) && (used((x, y)) || used((x + 1, y))) {
                walls.push((c + Vec2::X * CELL / 2.0, Vec2::new(WALL, CELL / 2.0 + WALL)));
            }
            if y + 1 < ROWS && !joined((x, y), (x, y + 1)) && (used((x, y)) || used((x, y + 1))) {
                walls.push((c + Vec2::Y * CELL / 2.0, Vec2::new(CELL / 2.0 + WALL, WALL)));
            }
        }
    }
    (walls, solid)
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Event {
    /// Golpe contra una pared, con su fuerza.
    Knock(f32),
    Coin(usize),
    Safe(usize),
    Fall,
    Goal,
}

#[derive(Clone, Debug)]
struct Maze {
    walls: Vec<(Vec2, Vec2)>,
    /// Siguiente casilla hacia la meta desde cada una.
    next: Vec<Option<Cell>>,
    at: Vec2,
    v: Vec2,
    /// Inclinación real del tablero, que sigue a los mandos con algo de peso.
    tilt: Vec2,
    /// Agujero por el que cae y lo que lleva cayendo.
    drop: Option<(Vec2, f32)>,
    /// Descanso antes de volver a rodar.
    hold: f32,
    safe: usize,
    coins: Vec<(Vec2, bool)>,
    falls: u32,
    done: bool,
}

const FALLING: f32 = 0.75;

impl Maze {
    fn new() -> Self {
        // De la meta hacia atrás: así se sabe volver desde cualquier rincón.
        let open = links();
        let mut next = vec![None; COLS * ROWS];
        let mut queue = vec![PATH[34]];
        let mut k = 0;
        while let Some(&c) = queue.get(k) {
            k += 1;
            for (a, b) in open.iter().flat_map(|(a, b)| [(*a, *b), (*b, *a)]) {
                if a == c && !is_hole(b) && !queue.contains(&b) {
                    next[b.1 * COLS + b.0] = Some(c);
                    queue.push(b);
                }
            }
        }
        let coins = NOOKS.iter().map(|n| n.0).chain(EASY_COINS).map(|c| (center(c), false)).collect();
        Self { walls: build().0, next, at: center(PATH[0]), v: Vec2::ZERO, tilt: Vec2::ZERO, drop: None, hold: 0.0, safe: 0, coins, falls: 0, done: false }
    }

    /// `want` es lo que pide cada mando: `x`, a la derecha; `y`, hacia el fondo.
    fn step(&mut self, want: Vec2, dt: f32) -> Vec<Event> {
        let mut out = vec![];
        let want = want.clamp(-Vec2::ONE, Vec2::ONE);
        self.tilt = self.tilt.lerp(if self.done { Vec2::ZERO } else { want }, 1.0 - (-9.0 * dt).exp());
        if self.done {
            return out;
        }
        if let Some((_, t)) = &mut self.drop {
            *t += dt;
            if *t >= FALLING {
                self.drop = None;
                self.at = center(PATH[SAFE[self.safe]]);
                self.v = Vec2::ZERO;
                self.hold = 0.45;
            }
            return out;
        }
        if self.hold > 0.0 {
            self.hold -= dt;
            return out;
        }
        // Trocitos cortos: ni a toda velocidad atraviesa una pared.
        let n = (dt / 0.006).ceil().max(1.0);
        let h = dt / n;
        for _ in 0..n as usize {
            self.v += self.tilt * 5.4 * h;
            self.v *= (-0.55 * h).exp();
            self.at += self.v * h;
            let edge = Vec2::new(COLS as f32, ROWS as f32) * CELL / 2.0 - WALL - BALL;
            for k in 0..2 {
                if self.at[k].abs() > edge[k] {
                    let s = self.at[k].signum();
                    self.at[k] = s * edge[k];
                    if self.v[k] * s > 0.0 {
                        out.push(Event::Knock(self.v[k].abs()));
                        self.v[k] *= -0.32;
                    }
                }
            }
            for (c, half) in &self.walls {
                let near = (self.at - c).clamp(-*half, *half) + c;
                let d = self.at - near;
                let l = d.length();
                if l < BALL && l > 1e-5 {
                    let normal = d / l;
                    self.at = near + normal * BALL;
                    let hit = -self.v.dot(normal);
                    if hit > 0.0 {
                        self.v += normal * hit * 1.32;
                        out.push(Event::Knock(hit));
                    }
                }
            }
            for (hole, _) in &HOLES {
                let to = center(*hole) - self.at;
                let l = to.length();
                if l < HOLE * 0.8 {
                    self.drop = Some((center(*hole), 0.0));
                    self.falls += 1;
                    out.push(Event::Fall);
                    return out;
                }
                if l < HOLE {
                    // El borde ya vence hacia dentro.
                    self.v += to / l * 7.0 * h;
                }
            }
        }
        for (k, (c, taken)) in self.coins.iter_mut().enumerate() {
            if !*taken && c.distance(self.at) < BALL + 0.24 {
                *taken = true;
                out.push(Event::Coin(k));
            }
        }
        for k in self.safe + 1..SAFE.len() {
            if center(PATH[SAFE[k]]).distance(self.at) < 0.5 {
                self.safe = k;
                out.push(Event::Safe(k));
            }
        }
        if center(PATH[34]).distance(self.at) < 0.42 {
            self.done = true;
            out.push(Event::Goal);
        }
        out
    }

    fn purse(&self) -> usize {
        self.coins.iter().filter(|c| c.1).count()
    }

    /// Hasta dónde se puede rodar en línea recta hacia la meta.
    fn aim(&self) -> Vec2 {
        let go = |c: Cell| self.next[c.1 * COLS + c.0];
        let at = cell_of(self.at);
        let Some(mut to) = go(at) else { return center(at) };
        let straight = |a: Cell, b: Cell| (b.0 as i32 - a.0 as i32, b.1 as i32 - a.1 as i32);
        let d = straight(at, to);
        while let Some(n) = go(to).filter(|n| straight(to, *n) == d) {
            to = n;
        }
        center(to)
    }
}

/// Manos de la CPU: llevan solo su eje, con pulso más o menos firme.
#[derive(Clone, Debug)]
struct Hand {
    level: Difficulty,
    axis: usize,
    shake: f32,
    /// Lo que ve, con retraso.
    seen: Vec<(Vec2, Vec2)>,
    out: f32,
}

impl Hand {
    fn new(level: Difficulty, axis: usize) -> Self {
        Self { level, axis, shake: 0.0, seen: vec![], out: 0.0 }
    }

    fn drive(&mut self, m: &Maze, dt: f32) -> f32 {
        // Pulso tembloroso, que va y viene despacio.
        let sway = by_level(self.level, [0.55, 0.4, 0.12]);
        self.shake += (-self.shake * 1.6 * dt) + gauss(0.0, sway * (3.2 * dt).sqrt());
        self.seen.push((m.at, m.v));
        let late = (by_level(self.level, [0.16, 0.11, 0.05]) / dt.max(1e-3)) as usize;
        if self.seen.len() > late + 1 {
            self.seen.drain(..self.seen.len() - late - 1);
        }
        let (at, v) = self.seen[0];
        let (k, o) = (self.axis, 1 - self.axis);
        let to = m.aim();
        let top = by_level(self.level, [1.55, 1.9, 2.9]);
        // Si la bola va torcida, primero se centra y luego se corre.
        let off = (to - at)[o].abs().min((center(cell_of(at)) - at)[o].abs());
        let calm = if (to - at)[k].abs() > 0.5 { (1.15 - off / 0.45).clamp(0.12, 1.0) } else { 1.0 };
        let want = ((to - at)[k] * 2.6).clamp(-top, top) * calm;
        let push = ((want - v[k]) * 0.85 + self.shake * 0.55).clamp(-1.0, 1.0);
        self.out += (push - self.out) * (1.0 - (-14.0 * dt).exp());
        self.out
    }
}

// ---------------------------------------------------------------- Escena

const WALNUT: Color = hex(0x8a4f2c);
const CHERRY: Color = hex(0xb5562f);
const MAPLE: Color = hex(0xf6d6a0);
const BRASS: Color = hex(0xf2b838);
/// Altura del eje del tablero.
const AXIS: f32 = 2.35;
/// Inclinación máxima que se ve.
const LEAN: f32 = 0.115;

#[derive(Component, Clone, Copy)]
enum Part {
    Board,
    Wheel(usize),
    Coin(usize),
    Safe(usize),
    Ring,
}

#[derive(Component)]
struct GoldBall;

#[derive(Resource)]
struct Bench {
    maze: Maze,
    hands: [Hand; 2],
    want: Vec2,
    knock: f32,
    /// Último momento bueno o malo, para las caras.
    mood: (f32, bool),
    end: Option<f32>,
}

fn on_board(p: Vec2, y: f32) -> Vec3 {
    Vec3::new(p.x, y, -p.y)
}

/// Tablero entero: suelo con sus agujeros, paredes, ruta incrustada y marco.
fn board() -> Geo {
    let mut g = Geo::new();
    let (walls, solid) = build();
    let half = Vec2::new(COLS as f32, ROWS as f32) * CELL / 2.0;
    for y in 0..ROWS {
        for x in 0..COLS {
            let p = on_board(center((x, y)), 0.0);
            // Damero muy suave de dos maderas claras.
            let c = if (x + y) % 2 == 0 { MAPLE } else { hex(0xecc286) };
            if solid.contains(&(x, y)) {
                continue;
            }
            if !is_hole((x, y)) {
                g.tex(Tex::Wood).block(p - Vec3::Y * 0.1, Vec3::new(CELL / 2.0, 0.1, CELL / 2.0), c);
                continue;
            }
            g.tex(Tex::Wood).surface(48, 1, true, |u, v| {
                let d = Vec2::from_angle(u * TAU);
                let r = if v < 0.5 { HOLE } else { CELL / 2.0 / d.abs().max_element() };
                p + Vec3::new(d.x, 0.0, d.y) * r
            }, |_, _| c);
            g.tex(Tex::Plain).surface(40, 1, true, |u, v| {
                let d = Vec2::from_angle(u * TAU) * HOLE;
                p + Vec3::new(d.x, (v - 1.0) * 0.5, d.y)
            }, |_, _| hex(0x3a2118));
            g.disc(p - Vec3::Y * 0.5, HOLE, hex(0x120a0a));
            g.tex(Tex::Metal).torus(p, HOLE + 0.025, 0.04, hex(0xd5453c));
        }
    }
    // Ruta incrustada en madera oscura, con un punto en cada recodo.
    for w in PATH.windows(2) {
        let (a, b) = (center(w[0]), center(w[1]));
        let d = (b - a).abs() / 2.0;
        g.tex(Tex::Plain).block(on_board((a + b) / 2.0, 0.004), Vec3::new(d.x + 0.035, 0.008, d.y + 0.035), hex(0x3f8f9c));
    }
    for w in PATH.windows(3) {
        if w[2].0 != w[0].0 && w[2].1 != w[0].1 {
            g.tex(Tex::Plain).cylinder(on_board(center(w[1]), -0.01), 0.1, 0.026, 0.005, hex(0x2f6f86));
        }
    }
    // Paredes de cerezo con el canto claro.
    for (c, h) in walls {
        g.tex(Tex::Wood).rounded_box(on_board(c, 0.2), Vec3::new(h.x, 0.24, h.y), 0.05, CHERRY);
        g.tex(Tex::Plain).block(on_board(c, 0.442), Vec3::new((h.x - 0.05).max(0.028), 0.006, (h.y - 0.05).max(0.028)), hex(0xf0a468));
    }
    // Las casillas que sobran son taraceas: nogal con su estrella.
    for (k, s) in solid.into_iter().enumerate() {
        let p = on_board(center(s), 0.0);
        g.tex(Tex::Wood).rounded_box(p + Vec3::Y * 0.17, Vec3::new(CELL / 2.0 - 0.02, 0.27, CELL / 2.0 - 0.02), 0.05, WALNUT);
        g.tex(Tex::Plain).cylinder(p + Vec3::Y * 0.43, 0.42, 0.02, 0.005, MAPLE);
        g.prism(&star_outline(5 + k % 3, 0.36, 0.18), 0.03, Transform::from_translation(p + Vec3::Y * 0.455).with_rotation(Quat::from_rotation_x(-FRAC_PI_2)), [hex(0xd5453c), hex(0x3f8f9c), BRASS][k % 3]);
    }
    // Salida y meta.
    g.tex(Tex::Plain).cylinder(on_board(center(PATH[0]), -0.01), 0.42, 0.025, 0.005, hex(0x4fae6a));
    g.tex(Tex::Metal).torus(on_board(center(PATH[0]), 0.012), 0.42, 0.03, BRASS);
    let goal = on_board(center(PATH[34]), 0.0);
    g.tex(Tex::Plain).cylinder(goal - Vec3::Y * 0.01, 0.5, 0.025, 0.005, hex(0x2c2a36));
    for k in 0..12 {
        let q = Quat::from_rotation_y(k as f32 / 12.0 * TAU);
        g.tex(Tex::Plain).block_q(goal + q * Vec3::X * if k % 2 == 0 { 0.44 } else { 0.34 } + Vec3::Y * 0.018, q, Vec3::new(0.05, 0.006, 0.065), Color::WHITE);
    }
    g.tex(Tex::Metal).torus(goal + Vec3::Y * 0.02, 0.53, 0.06, BRASS);
    g.tex(Tex::Plain).prism(&star_outline(5, 0.27, 0.12), 0.03, Transform::from_translation(goal + Vec3::Y * 0.03).with_rotation(Quat::from_rotation_x(-FRAC_PI_2)), BRASS);
    // Marco de nogal con cantoneras de latón.
    for s in [-1.0f32, 1.0] {
        g.tex(Tex::Wood).rounded_box(Vec3::new(s * (half.x + 0.16), 0.06, 0.0), Vec3::new(0.2, 0.44, half.y + 0.36), 0.09, WALNUT);
        g.rounded_box(Vec3::new(0.0, 0.06, s * (half.y + 0.16)), Vec3::new(half.x + 0.36, 0.44, 0.2), 0.09, WALNUT);
        for z in [-1.0f32, 1.0] {
            let p = Vec3::new(s * (half.x + 0.16), 0.2, z * (half.y + 0.16));
            g.tex(Tex::Metal).rounded_box(p, Vec3::new(0.3, 0.34, 0.3), 0.1, BRASS).ball(p + Vec3::Y * 0.34, 0.14, lighten(BRASS, 0.2));
        }
    }
    g.tex(Tex::Wood).block(Vec3::Y * -0.62, Vec3::new(half.x + 0.1, 0.08, half.y + 0.1), darken(WALNUT, 0.3));
    g
}

fn gold_ball() -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Metal).sphere(Vec3::ZERO, BALL, hex(0xffa800));
    // Un par de aros grabados, para que se vea rodar.
    g.torus(Vec3::ZERO, BALL - 0.006, 0.03, hex(0x7a3d08)).torus_oriented(Vec3::ZERO, Quat::from_rotation_x(FRAC_PI_2), BALL - 0.006, 0.03, hex(0xfff2b0));
    g
}

fn coin() -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Metal).cylinder_z(Vec3::ZERO, 0.21, 0.035, hex(0xc4d2e6)).torus_oriented(Vec3::ZERO, Quat::from_rotation_x(FRAC_PI_2), 0.2, 0.035, hex(0xf2f7ff));
    g.tex(Tex::Plain).prism(&star_outline(5, 0.12, 0.055), 0.1, Transform::IDENTITY, hex(0x7a4fd0));
    g
}

/// Volante de latón con radios, en el plano YZ.
fn hand_wheel(c: Color) -> Geo {
    let mut g = Geo::new();
    let q = Quat::from_rotation_z(FRAC_PI_2);
    g.tex(Tex::Metal).torus_oriented(Vec3::ZERO, q, 0.56, 0.075, c);
    for k in 0..6 {
        let d = Vec3::new(0.0, (k as f32 / 6.0 * TAU).cos(), (k as f32 / 6.0 * TAU).sin());
        g.tex(Tex::Metal).capsule(Vec3::ZERO, d * 0.7, 0.04, 0.035, BRASS);
        g.tex(Tex::Wood).ball(d * 0.74, 0.085, if k == 0 { Color::WHITE } else { WALNUT });
    }
    g.tex(Tex::Metal).ball(Vec3::ZERO, 0.15, lighten(BRASS, 0.2));
    g
}

/// Caballito de madera, de los que aguantan generaciones.
fn rocking_horse(c: Color) -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Wood).ellipsoid(Vec3::Y * 0.95, Vec3::new(0.3, 0.33, 0.62), c);
    g.capsule(Vec3::new(0.0, 1.1, 0.42), Vec3::new(0.0, 1.62, 0.72), 0.2, 0.15, c).capsule(Vec3::new(0.0, 1.64, 0.7), Vec3::new(0.0, 1.5, 1.06), 0.17, 0.12, lighten(c, 0.12));
    for s in [-1.0f32, 1.0] {
        for z in [-0.38f32, 0.38] {
            g.tex(Tex::Wood).capsule(Vec3::new(s * 0.2, 0.85, z), Vec3::new(s * 0.28, 0.22, z * 1.5), 0.09, 0.07, darken(c, 0.12));
        }
        let arc: Vec<Vec3> = (0..=10).map(|k| { let a = (k as f32 / 10.0 - 0.5) * 1.9; Vec3::new(s * 0.28, 1.45 - 1.38 * a.cos(), 1.3 * a.sin()) }).collect();
        g.tex(Tex::Wood).tube(&arc, 0.07, hex(0xd5453c));
        g.tex(Tex::Plain).ball(Vec3::new(s * 0.13, 1.66, 0.84), 0.035, COAL);
        g.tex(Tex::Wood).cone(Vec3::new(s * 0.09, 1.74, 0.62), 0.05, 0.16, c);
    }
    for k in 0..6 {
        let u = k as f32 / 5.0;
        g.tex(Tex::Hair).ball(Vec3::new(0.0, 1.78 - 0.55 * u, 0.56 - 0.26 * u), 0.12, hex(0x5a3420));
    }
    g.tex(Tex::Velvet).ellipsoid(Vec3::new(0.0, 1.24, -0.05), Vec3::new(0.29, 0.1, 0.32), hex(0x3f8f9c));
    g
}

/// Taller de juguetes, alrededor de la mesa.
fn scenery(kit: &mut Kit) -> Vec<Entity> {
    let set = kit.scenery("coop_tilt_maze", 0, || {
        let mut g = Geo::new();
        ground(&mut g, Tex::Parquet, 0.0, 30.0, hex(0xc98f5e));
        // Alfombra redonda bajo la mesa.
        for (r, y, c) in [(10.6f32, 0.0f32, hex(0x9c3a3e)), (10.0, 0.012, hex(0xf0d3a0)), (9.6, 0.024, hex(0x5f9a94))] {
            g.tex(Tex::Cloth).cylinder(Vec3::Y * y, r, 0.02, 0.005, c);
        }
        // Pared del fondo: tablas, zócalo, ventanas y baldas llenas.
        let back = -10.4;
        g.tex(Tex::Wood).block(Vec3::new(0.0, 5.0, back - 0.2), Vec3::new(18.0, 5.0, 0.2), hex(0xd9a26a));
        for k in 0..30 {
            g.tex(Tex::Wood).block(Vec3::new((k as f32 - 14.5) * 1.2, 5.0, back + 0.01), Vec3::new(0.03, 5.0, 0.03), hex(0xa8713f));
        }
        g.block(Vec3::new(0.0, 0.35, back + 0.08), Vec3::new(18.0, 0.35, 0.1), WALNUT);
        for s in [-1.0f32, 1.0] {
            g.tex(Tex::Wood).block(Vec3::new(s * 14.0, 5.0, -3.0), Vec3::new(0.2, 5.0, 7.6), hex(0xcf965e));
            let x = s * 3.1;
            g.tex(Tex::Lamp).block(Vec3::new(x, 3.3, back + 0.05), Vec3::new(1.35, 1.25, 0.03), hex(0xffe3a8));
            for (c, h) in [(Vec3::new(x, 3.3, back + 0.12), Vec3::new(0.06, 1.3, 0.07)), (Vec3::new(x, 3.3, back + 0.12), Vec3::new(1.4, 0.06, 0.07)), (Vec3::new(x, 4.6, back + 0.12), Vec3::new(1.55, 0.12, 0.12)), (Vec3::new(x, 2.0, back + 0.2), Vec3::new(1.65, 0.1, 0.24)), (Vec3::new(x - 1.4, 3.3, back + 0.12), Vec3::new(0.1, 1.3, 0.1)), (Vec3::new(x + 1.4, 3.3, back + 0.12), Vec3::new(0.1, 1.3, 0.1))] {
                g.tex(Tex::Wood).block(c, h, hex(0xfff1da));
            }
        }
        let toy = |k: usize| -> Geo {
            let c = [hex(0xd5453c), hex(0x3f8f9c), BRASS, hex(0x6fae5a), hex(0x8a5fb0)][k % 5];
            let mut t = Geo::new();
            match k % 6 {
                0 => { t.append(&teddy(c), xyz(0.0, 0.0, 0.0).with_scale(Vec3::splat(0.7))); }
                1 => { for j in 0..4 { t.tex(Tex::Wood).cylinder(Vec3::Y * 0.17 * j as f32, 0.34 - 0.07 * j as f32, 0.16, 0.05, [c, BRASS, hex(0x3f8f9c), hex(0xd5453c)][j]); } t.ball(Vec3::Y * 0.76, 0.11, Color::WHITE); }
                2 => { t.tex(Tex::Wood).rounded_box(Vec3::Y * 0.3, Vec3::new(0.5, 0.17, 0.22), 0.06, c).rounded_box(Vec3::new(-0.2, 0.6, 0.0), Vec3::new(0.22, 0.2, 0.2), 0.05, lighten(c, 0.3)).cylinder(Vec3::new(0.3, 0.42, 0.0), 0.09, 0.32, 0.03, COAL); for (x, z) in [(-0.3, 0.24), (0.3, 0.24)] { t.cylinder_z(Vec3::new(x, 0.15, z), 0.15, 0.05, WALNUT); } }
                3 => { for j in 0..3 { t.tex(Tex::Wood).rounded_box_q(Vec3::new([-0.24, 0.24, 0.0][j], [0.2, 0.2, 0.6][j], 0.0), Quat::from_rotation_y(j as f32 * 0.3), Vec3::splat(0.2), 0.04, [c, BRASS, hex(0xd5453c)][j]); } }
                4 => { t.append(&gift(Vec3::new(0.3, 0.26, 0.26), c, BRASS), xyz(0.0, 0.26, 0.0)); }
                _ => { t.tex(Tex::Plain).cylinder(Vec3::ZERO, 0.24, 0.46, 0.04, hex(0xe9e6e0)).cylinder(Vec3::Y * 0.44, 0.21, 0.04, 0.01, c); for a in [0.0f32, 2.0, 4.0] { t.tex(Tex::Wood).capsule(Vec3::new(a.cos() * 0.05, 0.4, a.sin() * 0.05), Vec3::new(a.cos() * 0.16, 1.0, a.sin() * 0.16), 0.022, 0.022, OAK); } }
            }
            t
        };
        for (s, x) in [(-1.0f32, 8.2f32), (0.0, 0.0), (1.0, 8.2)] {
            let w = if s == 0.0 { 1.35 } else { 3.2 };
            for y in [1.5f32, 3.0, 4.5] {
                g.tex(Tex::Wood).block(Vec3::new(s * x, y, back + 0.5), Vec3::new(w, 0.07, 0.42), WALNUT);
                let n = (w * 1.7) as usize;
                for k in 0..n {
                    let id = k * 5 + (y * 2.0) as usize + (s + 2.0) as usize * 3;
                    g.append(&toy(id), put(s * x - w + (k as f32 + 0.5) * 2.0 * w / n as f32, y + 0.07, back + 0.55, 0.5 * (dice(id) - 0.5), 1.0));
                }
            }
        }
        // Mesa de trabajo y caja del juego.
        let half = Vec2::new(COLS as f32, ROWS as f32) * CELL / 2.0;
        g.tex(Tex::Wood).rounded_box(Vec3::new(0.0, 0.3, 0.0), Vec3::new(half.x + 1.0, 0.3, half.y + 0.95), 0.12, hex(0xa86a3c));
        g.tex(Tex::Cloth).block(Vec3::Y * 0.61, Vec3::new(half.x + 0.62, 0.012, half.y + 0.58), hex(0x2f5a62));
        for s in [-1.0f32, 1.0] {
            // Soportes de latón de cada volante.
            let p = Vec3::new(s * (half.x + 0.62), 0.0, 0.0);
            g.tex(Tex::Metal).capsule(p + Vec3::Y * 0.6, p + Vec3::Y * AXIS, 0.12, 0.1, BRASS).ball(p + Vec3::Y * AXIS, 0.19, lighten(BRASS, 0.15));
            g.capsule(p + Vec3::Y * AXIS - Vec3::X * s * 0.2, p + Vec3::new(s * 0.55, AXIS, 0.0), 0.07, 0.07, STEEL_ROD);
            // Banquetas de los jugadores, con el canto de su color.
            let i = (s > 0.0) as usize;
            let f = post(i);
            g.tex(Tex::Wood).cylinder(Vec3::new(f.x, 0.0, f.z), 0.78, f.y - 0.06, 0.05, OAK);
            g.tex(Tex::Lamp).cylinder(Vec3::new(f.x, f.y - 0.08, f.z), 0.82, 0.06, 0.02, PLAYER_COLORS[i]);
            g.tex(Tex::Wood).cylinder(Vec3::new(f.x, f.y - 0.03, f.z), 0.76, 0.03, 0.01, MAPLE);
        }
        // Primer término: herramientas, virutas, botes, tablones y el caballito.
        g.append(&rocking_horse(hex(0xf0dcc0)), put(-9.3, 0.0, 3.9, 0.9, 1.15));
        g.append(&rocking_horse(hex(0xb56a3a)), put(9.5, 0.0, -5.4, -0.7, 1.2));
        for k in 0..5usize {
            g.append(&toy(5 + 6 * k), put(8.6 + 0.62 * (k % 3) as f32, 0.0, 3.9 + 0.7 * (k / 3) as f32, k as f32, 1.1));
            g.append(&toy(3 + k * 7), put(-9.7 + 1.0 * k as f32, 0.0, -6.9 - 0.3 * dice(k), dice(k + 3), 1.25));
            g.tex(Tex::Wood).block_q(Vec3::new(4.2 + 0.25 * k as f32, 0.1 + 0.16 * (k % 3) as f32, -6.9), Quat::from_rotation_y(0.05 * k as f32), Vec3::new(1.7, 0.07, 0.24), [OAK, MAPLE, CHERRY][k % 3]);
        }
        for k in 0..46usize {
            // Virutas rizadas.
            let a = dice(k) * TAU;
            let p = Vec3::new(a.cos() * (8.7 + 1.6 * dice(k + 50)), 0.09, a.sin() * (5.9 + 1.5 * dice(k + 90)));
            g.tex(Tex::Wood).torus_oriented(p, Quat::from_euler(EulerRot::YXZ, dice(k + 7) * TAU, 1.2, 0.0), 0.075 + 0.05 * dice(k + 13), 0.022, [MAPLE, hex(0xf0b878)][k % 2]);
        }
        // Martillo, escuadra y lápiz, en el borde de la mesa.
        let y = 0.68;
        let z = half.y + 0.74;
        g.tex(Tex::Wood).capsule(Vec3::new(-4.4, y, z), Vec3::new(-2.9, y, z + 0.05), 0.055, 0.065, OAK);
        g.tex(Tex::Metal).rounded_box(Vec3::new(-2.85, y + 0.02, z + 0.05), Vec3::new(0.1, 0.1, 0.27), 0.04, STEEL_ROD);
        g.tex(Tex::Plain).capsule(Vec3::new(2.4, y - 0.02, z), Vec3::new(3.6, y - 0.02, z + 0.08), 0.05, 0.05, BRASS).ball(Vec3::new(2.36, y - 0.02, z), 0.06, hex(0xf07a90));
        g.tex(Tex::Metal).block(Vec3::new(5.2, y - 0.04, z), Vec3::new(0.75, 0.02, 0.09), STEEL_ROD);
        let mut bulbs = Geo::new();
        string_lights(&mut bulbs, Vec3::new(-13.5, 6.4, -9.6), Vec3::new(0.0, 6.6, -9.6), 0.9);
        string_lights(&mut bulbs, Vec3::new(0.0, 6.6, -9.6), Vec3::new(13.5, 6.4, -9.6), 0.9);
        g.append(&bulbs, Transform::IDENTITY);
        g
    });
    vec![set, crate::sky::dome(kit, hex(0x7a5236), hex(0x4a3226)), lamp(kit, Vec3::new(-6.5, 6.5, 3.0), hex(0xffd09a), 700_000.0, 18.0), lamp(kit, Vec3::new(6.5, 6.5, 3.0), hex(0xffd09a), 700_000.0, 18.0)]
}

const STEEL_ROD: Color = hex(0xaab2c0);

/// Banqueta de cada uno: a la izquierda y a la derecha del tablero.
fn post(i: usize) -> Vec3 {
    Vec3::new(if i == 0 { -7.95 } else { 7.95 }, 1.15, 0.35)
}

/// Tablero con sus monedas, sus puntos seguros y los dos volantes.
fn toybox(kit: &mut Kit, kids: &mut Vec<Entity>) -> (Entity, Vec<Entity>) {
    let b = kit.toy(board(), Transform::from_xyz(0.0, AXIS, 0.0));
    kit.commands.entity(b).insert(Part::Board);
    let mut on = vec![];
    for (k, c) in NOOKS.iter().map(|n| n.0).chain(EASY_COINS).enumerate() {
        let mesh = kit.cached("laberinto-moneda", coin);
        let m = kit.mats.toy.clone();
        let e = kit.commands.spawn((Mesh3d(mesh), MeshMaterial3d(m), Transform::from_translation(on_board(center(c), 0.34)), Part::Coin(k))).id();
        on.push(e);
    }
    for (k, s) in SAFE.into_iter().enumerate().skip(1) {
        // Banderín en la esquina de la casilla: se levanta al llegar.
        let mut g = Geo::new();
        g.tex(Tex::Metal).capsule(Vec3::ZERO, Vec3::Y * 0.85, 0.028, 0.024, BRASS).ball(Vec3::Y * 0.88, 0.05, BRASS);
        g.tex(Tex::Plain).prism(&[Vec2::new(0.02, 0.84), Vec2::new(0.5, 0.66), Vec2::new(0.02, 0.48)], 0.04, Transform::IDENTITY, hex(0x4fae6a));
        let e = kit.toy(g, Transform::from_translation(on_board(center(PATH[s]), 0.0) + Vec3::new(-0.44, 0.0, -0.44)).with_scale(Vec3::splat(0.55)));
        kit.commands.entity(e).insert(Part::Safe(k));
        let mut g = Geo::new();
        g.tex(Tex::Metal).torus(Vec3::Y * 0.01, 0.36, 0.028, hex(0x4fae6a));
        on.push(e);
        on.push(kit.toy(g, Transform::from_translation(on_board(center(PATH[s]), 0.0))));
    }
    kit.adopt(b, &on);
    for i in 0..2 {
        let x = post(i).x * 0.9;
        let w = kit.toy(hand_wheel(PLAYER_COLORS[i]), xyz(x, AXIS, 0.0));
        kit.commands.entity(w).insert(Part::Wheel(i));
        kids.push(w);
    }
    kids.push(b);
    (b, on)
}

pub fn plugin(app: &mut App) {
    install(app, MinigameId::CoopTiltMaze, setup, play);
}

fn setup(mut kit: Kit, session: Res<Session>, lobby: Res<Lobby>, mut rig: ResMut<CameraRig>) {
    let root = scene_root(&mut kit);
    let mut kids = scenery(&mut kit);
    let (board, _) = toybox(&mut kit, &mut kids);
    let maze = Maze::new();
    let ball = kit.toy(gold_ball(), Transform::from_translation(on_board(maze.at, BALL)));
    kit.commands.entity(ball).insert(GoldBall);
    // Aro claro bajo la bola: se la encuentra de un vistazo.
    let mut g = Geo::new();
    g.tex(Tex::Lamp).lathe(Vec3::ZERO, &[(BALL + 0.13, 0.0), (BALL + 0.05, 0.0)], 32, Color::WHITE);
    let ring = kit.toy(g, Transform::from_scale(HIDDEN));
    kit.commands.entity(ring).insert((Part::Ring, NotShadowCaster));
    kit.adopt(board, &[ball, ring]);
    for i in 0..session.len().min(2) {
        let p = post(i);
        let e = player(&mut kit, &session, i, put(p.x, p.y, p.z, if i == 0 { 0.75 } else { -0.75 }, 1.05), Anim::Rock);
        name_over(&mut kit, e, i, &session, 2.15);
        kids.push(e);
    }
    kit.adopt(root, &kids);
    rig.cut_to(Vec3::new(0.0, 16.0, 10.8), Vec3::new(0.0, 1.35, 0.25), 0.61);
    kit.commands.insert_resource(Bench {
        maze,
        hands: [Hand::new(lobby.difficulty, 0), Hand::new(lobby.difficulty, 1)],
        want: Vec2::ZERO,
        knock: -1.0,
        mood: (-9.0, true),
        end: None,
    });
}

fn play(
    mut kit: Kit,
    mut table: Table,
    mut s: ResMut<Bench>,
    mut parts: Query<(&Part, &mut Transform, &mut Visibility)>,
    mut ball: Query<&mut Transform, (With<GoldBall>, Without<Part>)>,
    mut actors: Query<(&Actor, &mut AvatarAnim)>,
) {
    let s = &mut *s;
    let (t, dt) = (table.t(), table.dt());
    for i in 0..2 {
        s.want[i] = if table.bot(i) { s.hands[i].drive(&s.maze, dt) } else { table.tilt(i)[i] };
    }
    let from = s.maze.at;
    let spin = Quat::from_euler(EulerRot::XYZ, -s.maze.tilt.y * LEAN, 0.0, -s.maze.tilt.x * LEAN);
    let world = |p: Vec2, y: f32| Vec3::Y * AXIS + spin * on_board(p, y);
    if s.end.is_none() {
        for e in s.maze.step(s.want, dt) {
            match e {
                Event::Knock(v) => {
                    if v > 0.9 && t - s.knock > 0.12 {
                        s.knock = t;
                        sfx(&mut kit.commands, Sfx::Land);
                    }
                }
                Event::Coin(k) => {
                    s.mood = (t, true);
                    let at = world(s.maze.coins[k].0, 0.6);
                    burst(&mut kit, at, hex(0xffd34a), 14, 0.1, 3.0);
                    pop_text(&mut kit, at + Vec3::Y * 0.5, "-1,5 s", 34.0, GOLD, 0.9);
                    sfx(&mut kit.commands, Sfx::Note((k % 4) as u8));
                }
                Event::Safe(_) => {
                    let at = world(s.maze.at, 0.8);
                    pop_text(&mut kit, at + Vec3::Y * 0.5, "Punto seguro", 30.0, hex(0x3fae5a), 0.9);
                    sfx(&mut kit.commands, Sfx::Good);
                    (0..2).for_each(|i| { kit.commands.write_message(Buzz(i, Haptic::Good)); });
                }
                Event::Fall => {
                    s.mood = (t, false);
                    pop_text(&mut kit, world(s.maze.at, 1.3), "¡Al hoyo!", 42.0, hex(0xe0303a), 1.0);
                    sfx(&mut kit.commands, Sfx::Bad);
                    table.rig.shake = 0.18;
                    (0..2).for_each(|i| jolt(&mut kit, i));
                }
                Event::Goal => {
                    s.end = Some(t);
                    hooray(&mut kit, world(s.maze.at, 1.2));
                    shout(&mut kit.commands, "¡A la meta!", GOLD, 1.6);
                    sfx(&mut kit.commands, Sfx::Bell);
                }
            }
        }
        if s.end.is_none() && t >= LIMIT {
            s.end = Some(t);
            shout(&mut kit.commands, "¡Se acabó el tiempo!", GOLD, 1.6);
            sfx(&mut kit.commands, Sfx::Bell);
        }
    } else {
        s.maze.done = true;
        s.maze.step(Vec2::ZERO, dt);
    }
    for mut b in &mut ball {
        let mut y = BALL;
        let mut at = s.maze.at;
        let mut size = 1.0;
        if let Some((hole, k)) = s.maze.drop {
            // Se asoma, cae y desaparece en lo oscuro.
            at = at.lerp(hole, (k * 8.0).min(1.0));
            y = BALL - 7.0 * k * k;
            size = if k > 0.42 { 0.0 } else { 1.0 };
        } else if s.maze.hold > 0.0 {
            let k = s.maze.hold / 0.45;
            y = BALL + 1.1 * k * k;
            size = 1.0 - 0.5 * k;
        } else {
            let d = s.maze.at - from;
            if d.length() > 1e-5 && d.length() < 0.6 {
                let axis = Vec3::Y.cross(on_board(d, 0.0)).normalize();
                b.rotation = (Quat::from_axis_angle(axis, d.length() / BALL) * b.rotation).normalize();
            }
        }
        b.translation = on_board(at, y);
        b.scale = Vec3::splat(size);
    }
    let ease = 1.0 - (-14.0 * dt).exp();
    for (p, mut at, mut see) in &mut parts {
        match *p {
            Part::Board => at.rotation = spin,
            Part::Ring => {
                let out = s.maze.drop.is_some() || s.maze.hold > 0.0;
                *at = Transform::from_translation(on_board(s.maze.at, 0.022)).with_scale(if out { HIDDEN } else { Vec3::splat(1.0 + 0.08 * (t * 6.0).sin()) });
            }
            Part::Wheel(i) => at.rotation = at.rotation.slerp(Quat::from_rotation_x(-s.want[i] * 1.15), ease),
            Part::Coin(k) => {
                at.rotation = Quat::from_rotation_y(t * 2.6 + k as f32);
                if s.maze.coins[k].1 {
                    *see = Visibility::Hidden;
                }
            }
            Part::Safe(k) => {
                let on = s.maze.safe >= k;
                at.scale = at.scale.lerp(Vec3::splat(if on { 1.15 } else { 0.55 }), ease * 0.6);
            }
        }
    }
    
    for (a, mut anim) in &mut actors {
        let i = a.0.min(1);
        anim.play(match s.end {
            Some(_) => if s.maze.done && s.maze.at.distance(center(PATH[34])) < 0.6 { Anim::Party } else { Anim::Sad },
            None if t - s.mood.0 < 0.9 => if s.mood.1 { Anim::Cheer } else { Anim::Fright },
            None if s.want[i].abs() > 0.15 => Anim::Pump,
            None => Anim::Rock,
        });
    }
    table.clock(if s.end.is_some() { "¡Fin!".into() } else { format!("{}", (LIMIT - t).max(0.0).ceil()) });
    let coins = s.maze.purse();
    for i in 0..2 {
        table.score(i, format!("{coins} de {} monedas", s.maze.coins.len()));
        let text = if s.maze.drop.is_some() || s.maze.hold > 0.0 {
            "Vuelve al último punto seguro".to_string()
        } else if i == 0 {
            "Tú, izquierda y derecha".into()
        } else {
            "Tú, arriba y abajo".into()
        };
        table.pad(i, text, s.end.is_none(), if i == 0 { Pad::Tilt { flat: true } } else { Pad::Upright });
    }
    if let Some(e) = s.end && t > e + 2.0 {
        let home = s.maze.at.distance(center(PATH[34])) < 0.6;
        if home {
            let net = mark(e, coins);
            table.record_pair(net);
            table.finish_coop(Rank::below(net, BARS), format!("{net:.1} s con {coins} {} y {} {}", if coins == 1 { "moneda" } else { "monedas" }, s.maze.falls, if s.maze.falls == 1 { "caída" } else { "caídas" }).replace('.', ","));
        } else {
            let part = PATH.iter().position(|c| *c == cell_of(s.maze.at)).unwrap_or(SAFE[s.maze.safe]);
            table.finish_coop(Rank::D, format!("Os quedasteis al {} %", part * 100 / 34));
        }
    }
}

/// Tiempo que cuenta: cada moneda descuenta un poco.
fn mark(t: f32, coins: usize) -> f32 {
    (t - COIN * coins as f32).max(1.0)
}

pub fn miniature(kit: &mut Kit, kids: &mut Vec<Entity>) -> (Vec3, Vec3, f32, Color) {
    kids.extend(scenery(kit));
    let (b, _) = toybox(kit, kids);
    kit.commands.entity(b).insert(Transform::from_xyz(0.0, AXIS, 0.0).with_rotation(Quat::from_euler(EulerRot::XYZ, 0.1, 0.0, -0.1)));
    let ball = kit.toy(gold_ball(), Transform::from_translation(on_board(center((8, 1)) + Vec2::new(-0.1, 0.1), BALL * 1.5)).with_scale(Vec3::splat(1.5)));
    kit.adopt(b, &[ball]);
    let p = post(1);
    kids.push(kit.avatar_playing(&dressed(1, 2), put(p.x - 0.1, p.y, p.z, -0.55, 1.25), Anim::Cheer, 0.4));
    (Vec3::new(5.2, 8.2, 8.9), Vec3::new(4.3, 2.0, 0.0), 0.6, hex(0xb07a4c))
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 1.0 / 60.0;

    #[test]
    fn the_board_makes_sense() {
        for w in PATH.windows(2) {
            assert_eq!(w[0].0.abs_diff(w[1].0) + w[0].1.abs_diff(w[1].1), 1, "{w:?}");
        }
        let mut all: Vec<Cell> = PATH.into_iter().chain(HOLES.map(|h| h.0)).chain(NOOKS.map(|n| n.0)).collect();
        let n = all.len();
        all.sort();
        all.dedup();
        assert_eq!(all.len(), n, "una casilla hace dos papeles");
        for (a, b) in links() {
            assert_eq!(a.0.abs_diff(b.0) + a.1.abs_diff(b.1), 1, "{a:?} {b:?}");
        }
        // Desde cualquier casilla sin agujero se llega a la meta.
        let m = Maze::new();
        for c in PATH[..34].iter().copied().chain(NOOKS.map(|n| n.0)) {
            assert!(m.next[c.1 * COLS + c.0].is_some(), "{c:?}");
        }
        assert!(EASY_COINS.iter().all(|c| PATH.contains(c)));
    }

    #[test]
    fn the_ball_rolls_bounces_and_falls() {
        // Rueda hacia donde se inclina y las paredes la paran.
        let mut m = Maze::new();
        for _ in 0..20 {
            m.step(Vec2::X, DT);
        }
        assert!(m.at.x > center(PATH[0]).x + 0.1 && (m.at.y - center(PATH[0]).y).abs() < 1e-3);
        let mut m = Maze::new();
        let hits = (0..90).flat_map(|_| m.step(Vec2::NEG_Y, DT)).filter(|e| matches!(e, Event::Knock(_))).count();
        assert!(hits > 0 && cell_of(m.at) == PATH[0], "{:?}", m.at);
        // Sin freno, al agujero de la primera curva; y de vuelta al último punto seguro.
        let mut m = Maze::new();
        let mut fell = false;
        for _ in 0..240 {
            fell |= m.step(Vec2::X, DT).contains(&Event::Fall);
            if fell && m.drop.is_none() {
                break;
            }
        }
        assert!(fell && m.falls == 1);
        assert_eq!(m.at, center(PATH[0]));
    }

    #[test]
    fn no_shaking_gets_through_a_wall() {
        for _ in 0..20 {
            let mut m = Maze::new();
            let mut want = Vec2::ZERO;
            let mut before = cell_of(m.at);
            let open = links();
            for k in 0..3000 {
                if k % 25 == 0 {
                    want = Vec2::new(rand::random_range(-1.0..1.0), rand::random_range(-1.0..1.0)).signum();
                }
                m.step(want, DT);
                let now = cell_of(m.at);
                if m.drop.is_none() && m.hold <= 0.0 && now != before {
                    let ok = |a: Cell, b: Cell| open.contains(&(a, b)) || open.contains(&(b, a));
                    // En un ensanche se puede cruzar en diagonal, si los dos rodeos están abiertos.
                    let (p, q) = ((before.0, now.1), (now.0, before.1));
                    let around = before.0 != now.0 && before.1 != now.1 && ok(before, p) && ok(p, now) && ok(before, q) && ok(q, now);
                    assert!(ok(before, now) || around, "{before:?} {now:?}");
                }
                before = now;
            }
        }
    }

    fn run(level: Difficulty) -> (f32, u32, usize) {
        let mut m = Maze::new();
        let mut h = [Hand::new(level, 0), Hand::new(level, 1)];
        let mut t = 0.0;
        while !m.done && t < LIMIT {
            t += DT;
            let want = Vec2::new(h[0].drive(&m, DT), h[1].drive(&m, DT));
            m.step(want, DT);
        }
        (if m.done { mark(t, m.purse()) } else { 99.0 }, m.falls, m.purse())
    }

    #[test]
    fn two_bots_get_a_fair_mark() {
        let all = [Difficulty::Easy, Difficulty::Medium, Difficulty::Hard].map(|level| {
            let mut v: Vec<_> = (0..80).map(|_| run(level)).collect();
            v.sort_by(|a, b| a.0.total_cmp(&b.0));
            println!("{level:?} {:?} {:?} {:?}", v[4], v[40], v[75]);
            v
        });
        assert!(all[1].iter().filter(|r| matches!(Rank::below(r.0, BARS), Rank::B | Rank::C)).count() >= 68);
        assert!(all[2].iter().filter(|r| Rank::below(r.0, BARS) == Rank::A).count() >= 50);
    }
}
