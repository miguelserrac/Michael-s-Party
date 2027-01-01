//! Templo en Dos Niveles: una casa de muñecas de piedra. Quien va por arriba le abre el paso a
//! quien va por abajo y al revés, sala a sala, hasta el gran cofre.

use std::collections::VecDeque;
use std::f32::consts::{FRAC_PI_2, PI, TAU};

use super::decor::*;
use super::shared::*;
use super::table::*;
use super::*;
use crate::avatar::{Anim, AvatarAnim};
use crate::booth::dressed;
use crate::props;
use crate::textures::Tex;

// ---------------------------------------------------------------- Reglas

const LIMIT: f32 = 60.0;
/// Con el cofre abierto antes de estos segundos: A, B y C. Sin abrir, D.
const BARS: [f32; 3] = [31.0, 43.0, LIMIT];
const ROWS: usize = 5;
const COLS: usize = 41;
/// Columnas de las tres puertas que separan las salas.
const DOORS: [usize; 3] = [10, 21, 32];
const SPEED: f32 = 4.7;
const BODY: f32 = 0.32;
const ROCK: f32 = 0.46;
/// La roca, en su surco: dónde empieza, dónde la para la trampilla cerrada y dónde cae.
const ROCK_FROM: f32 = 13.5;
const ROCK_STOP: f32 = 17.5;
const ROCK_HOLE: f32 = 18.5;
/// Lo que tarda en caer, rodar por la boca de la serpiente y reventar el muro.
const TUMBLE: f32 = 1.3;
const LOCKS: u8 = 2;
/// Vueltas de manivela que da cada uno al cofre.
const TURNS: u8 = 5;

/// Los dos pisos, de la pared del fondo hacia la cámara. `#` muro, `P` losa, `F` llamas,
/// `L` palanca, `~` foso, `=` foso con plataforma, `O` roca, `T` trampilla, `X` muro agrietado,
/// `D` puerta, de `a` a `d` runas, `K` manivela y `C` el cofre.
const MAP: [[&str; ROWS]; 2] = [
    [
        "...#P.~~..#.#.....#..#..a.#.b...#........",
        "...#..~~..#...#####..#....#.....#........",
        "...#..==..D..O....T..D....#.....D....K...",
        "......==..#...#####..#..........#........",
        "...#..~~..#.#.....#..#..c.#.d...#........",
    ],
    [
        "...F..#.L.#.#P..#..#.#..b.#.d...#...CCCC.",
        "...F..#...#.#...#..#.#....#.....#...CCCC.",
        "...F......D........X.D....#.....D.K.CCCC.",
        "...F..#...#.#...#..#.#..........#...CCCC.",
        "...F..#...#.#...#..#.#..a.#.c...#........",
    ],
];

type Cell = (usize, usize);

fn tile(floor: usize, (c, r): Cell) -> u8 {
    MAP[floor][r].as_bytes()[c]
}

fn cell(p: Vec2) -> Cell {
    ((p.x.max(0.0) as usize).min(COLS - 1), (p.y.max(0.0) as usize).min(ROWS - 1))
}

fn middle((c, r): Cell) -> Vec2 {
    Vec2::new(c as f32 + 0.5, r as f32 + 0.5)
}

/// Dónde está lo que se dibuja con `what` en un piso.
fn find(floor: usize, what: u8) -> Vec2 {
    (0..COLS * ROWS).map(|k| (k % COLS, k / COLS)).find(|c| tile(floor, *c) == what).map_or(Vec2::ZERO, middle)
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Boulder {
    /// En el surco de arriba.
    Groove(f32),
    /// Cayendo, desde hace tantos segundos.
    Falling(f32),
    /// Abajo, entre los cascotes del muro.
    Down,
}

/// Lo que acaba de pasar, para el ruido y los fuegos artificiales.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Event {
    FlamesOut,
    Lever,
    Trap(bool),
    Drop,
    Wall,
    Lock(u8),
    Door(usize),
    Fell(usize),
    Burnt(usize),
    Crank(usize),
    Chest,
}

/// Todo el templo. El jugador 0 va por arriba y el 1, por abajo.
#[derive(Clone, Debug)]
struct Temple {
    who: [Mover; 2],
    /// Último suelo firme y segundos que faltan para volver a él.
    safe: [Vec2; 2],
    lost: [f32; 2],
    flames: bool,
    lever: bool,
    /// Plataforma de arriba: 0 hundida, 1 a ras de suelo.
    lift: f32,
    trap: bool,
    boulder: Boulder,
    /// Runa que enseña el tótem de cada piso: la tiene que pisar quien va por el otro.
    show: [u8; 2],
    twin: f32,
    locks: u8,
    doors: [bool; 3],
    turns: [u8; 2],
    rest: [f32; 2],
    won: Option<f32>,
}

impl Temple {
    fn new(show: [u8; 2]) -> Self {
        let start = Vec2::new(1.0, 2.5);
        Self {
            who: [Mover { face: FRAC_PI_2, ..Mover::new(start) }, Mover { face: FRAC_PI_2, ..Mover::new(start) }],
            safe: [start; 2],
            lost: [0.0; 2],
            flames: true,
            lever: false,
            lift: 0.0,
            trap: false,
            boulder: Boulder::Groove(ROCK_FROM),
            show,
            twin: 0.0,
            locks: 0,
            doors: [false; 3],
            turns: [0; 2],
            rest: [0.0; 2],
            won: None,
        }
    }

    /// Sala por la que van: 0, 1, 2 y, con todo abierto, 3.
    fn room(&self) -> usize {
        self.doors.iter().take_while(|d| **d).count()
    }

    /// Lo que no se puede atravesar ahora mismo.
    fn solid(&self, floor: usize, c: Cell) -> bool {
        match tile(floor, c) {
            b'#' | b'C' => true,
            b'D' => !DOORS.iter().position(|d| *d == c.0).is_some_and(|k| self.doors[k]),
            b'X' => self.boulder != Boulder::Down,
            _ => false,
        }
    }

    /// Donde se cae uno.
    fn hole(&self, floor: usize, c: Cell) -> bool {
        match tile(floor, c) {
            b'~' => true,
            b'=' => self.lift < 0.95,
            b'T' => self.trap && self.boulder != Boulder::Down,
            _ => false,
        }
    }

    fn fire(&self, floor: usize, c: Cell) -> bool {
        self.flames && tile(floor, c) == b'F'
    }

    /// ¿Qué runa pisa?
    fn rune(&self, floor: usize) -> Option<u8> {
        let k = tile(floor, cell(self.who[floor].at));
        (self.lost[floor] <= 0.0 && (b'a'..=b'd').contains(&k)).then(|| k - b'a')
    }

    fn on_plate(&self, floor: usize) -> bool {
        self.lost[floor] <= 0.0 && tile(floor, cell(self.who[floor].at)) == b'P'
    }

    /// ¿Tiene al lado algo que se usa con el botón?
    fn usable(&self, floor: usize) -> bool {
        let at = self.who[floor].at;
        (floor == 1 && !self.lever && at.distance(find(1, b'L')) < 1.25) || (self.turns[floor] < TURNS && at.distance(find(floor, b'K')) < 1.3)
    }

    /// Un instante: palancas de los dos, quién usa el botón y las dos runas siguientes, por si
    /// se abre un cerrojo.
    fn step(&mut self, stick: [Vec2; 2], act: [bool; 2], next: [u8; 2], t: f32, dt: f32) -> Vec<Event> {
        let mut out = vec![];
        for f in 0..2 {
            self.rest[f] = (self.rest[f] - dt).max(0.0);
            if self.lost[f] > 0.0 {
                self.lost[f] -= dt;
                if self.lost[f] <= 0.0 {
                    self.who[f] = Mover { face: self.who[f].face, ..Mover::new(self.safe[f]) };
                }
                continue;
            }
            self.who[f].drive(stick[f], SPEED, 14.0, dt);
            self.block(f, stick[f], dt);
            let c = cell(self.who[f].at);
            if self.fire(f, c) {
                self.who[f].vel = Vec2::X * -7.0;
                self.who[f].stun = 0.55;
                out.push(Event::Burnt(f));
            }
            if self.hole(f, c) {
                self.lost[f] = 0.9;
                out.push(Event::Fell(f));
                continue;
            }
            let calm = (-1..=1).all(|x| (-1..=1).all(|z| { let k = cell(self.who[f].at + Vec2::new(x as f32, z as f32)); !matches!(tile(f, k), b'~' | b'=' | b'T' | b'F') }));
            if calm {
                self.safe[f] = self.who[f].at;
            }
            if act[f] && self.usable(f) && self.rest[f] <= 0.0 {
                self.rest[f] = 0.17;
                if self.who[f].at.x < DOORS[0] as f32 {
                    self.lever = true;
                    out.push(Event::Lever);
                } else {
                    self.turns[f] += 1;
                    out.push(Event::Crank(f));
                }
            }
        }
        // Arriba → abajo: la losa apaga las llamas. Abajo → arriba: la palanca sube el puente.
        if self.flames && self.on_plate(0) {
            self.flames = false;
            out.push(Event::FlamesOut);
        }
        if self.lever {
            self.lift = (self.lift + dt / 0.9).min(1.0);
        }
        // Abajo → arriba: mientras se pisa la losa, la trampilla sigue abierta. Arriba → abajo:
        // la roca cae por ella y tira el muro.
        let open = self.on_plate(1);
        if self.trap != open && matches!(self.boulder, Boulder::Groove(_)) {
            self.trap = open;
            out.push(Event::Trap(open));
        }
        match &mut self.boulder {
            Boulder::Groove(x) if *x >= ROCK_HOLE - 0.3 => {
                self.boulder = Boulder::Falling(0.0);
                out.push(Event::Drop);
            }
            Boulder::Falling(at) => {
                *at += dt;
                if *at >= TUMBLE {
                    self.boulder = Boulder::Down;
                    self.trap = false;
                    out.push(Event::Wall);
                }
            }
            _ => {}
        }
        // Runas gemelas: cada uno pisa, a la vez, la que enseña el otro piso.
        let twins = (0..2).all(|f| self.rune(f) == Some(self.show[1 - f]));
        self.twin = if self.locks < LOCKS && twins { self.twin + dt } else { 0.0 };
        if self.twin >= 0.3 {
            self.twin = 0.0;
            self.locks += 1;
            self.show = next;
            out.push(Event::Lock(self.locks));
        }
        // Las puertas esperan a los dos: nadie se queda atrás.
        for (k, d) in DOORS.into_iter().enumerate() {
            let near = self.who.iter().all(|m| m.at.x > d as f32 - 1.6);
            if !self.doors[k] && (if k == 2 { self.locks >= LOCKS } else { near }) {
                self.doors[k] = true;
                out.push(Event::Door(k));
            }
        }
        if self.won.is_none() && self.turns == [TURNS; 2] {
            self.won = Some(t);
            out.push(Event::Chest);
        }
        out
    }

    /// Paredes y roca. Empujarla solo la lleva hacia la trampilla: no hay forma de atascarla.
    fn block(&mut self, f: usize, stick: Vec2, dt: f32) {
        if let (0, Boulder::Groove(x)) = (f, self.boulder) {
            let rock = Vec2::new(x, 2.5);
            let gap = BODY + ROCK - self.who[0].at.distance(rock);
            if gap > 0.0 {
                let behind = self.who[0].at.x < x - 0.3 && stick.x > 0.35;
                let push = if behind { gap.min(2.7 * dt) } else { 0.0 };
                let end = if self.trap { ROCK_HOLE } else { ROCK_STOP };
                let to = (x + push).min(end);
                self.boulder = Boulder::Groove(to);
                let rock = Vec2::new(to, 2.5);
                let d = (self.who[0].at - rock).normalize_or(Vec2::NEG_X);
                self.who[0].at = rock + d * (BODY + ROCK);
            }
        }
        for _ in 0..2 {
            let p = self.who[f].at;
            let c = cell(p);
            for dc in -1i32..=1 {
                for dr in -1i32..=1 {
                    let (x, z) = (c.0 as i32 + dc, c.1 as i32 + dr);
                    if x < 0 || z < 0 || x >= COLS as i32 || z >= ROWS as i32 || !self.solid(f, (x as usize, z as usize)) {
                        continue;
                    }
                    let lo = Vec2::new(x as f32, z as f32);
                    let q = self.who[f].at.clamp(lo, lo + Vec2::ONE);
                    let d = self.who[f].at - q;
                    let far = d.length();
                    if far < BODY && far > 1e-4 {
                        self.who[f].at = q + d / far * BODY;
                    } else if far <= 1e-4 {
                        // Una puerta que se cierra o un tirón: a la izquierda, por donde se vino.
                        self.who[f].at.x = lo.x - BODY;
                    }
                }
            }
        }
        self.who[f].at = self.who[f].at.clamp(Vec2::splat(BODY), Vec2::new(COLS as f32, ROWS as f32) - BODY);
    }

    /// Lo siguiente que le toca hacer a cada uno. Es lo que persigue la CPU y lo que señala la
    /// flecha.
    fn goal(&self, f: usize) -> Goal {
        let exit = |k: usize| Goal::Reach(Vec2::new(DOORS[k] as f32 - 0.7, 2.5));
        match (self.room(), f) {
            (0, 0) if self.flames => Goal::Reach(find(0, b'P')),
            (0, 1) if !self.lever => Goal::Use(find(1, b'L')),
            (1, 0) if matches!(self.boulder, Boulder::Groove(_)) => Goal::Push,
            (1, 1) if matches!(self.boulder, Boulder::Groove(_)) => Goal::Reach(find(1, b'P')),
            (2, _) => Goal::Reach(find(f, b'a' + self.show[1 - f])),
            (3, _) => Goal::Use(find(f, b'K')),
            (k, _) => exit(k.min(2)),
        }
    }

    /// Camino por las casillas: la siguiente a la que ir y si se llega hasta el final. Si no
    /// hay paso, se queda en lo más cercano que alcance.
    fn way(&self, f: usize, to: Vec2) -> (Vec2, bool) {
        let from = cell(self.who[f].at);
        let goal = cell(to);
        let mut back = vec![None; COLS * ROWS];
        let id = |c: Cell| c.1 * COLS + c.0;
        let rock = |c: Cell| f == 0 && matches!(self.boulder, Boulder::Groove(x) if c == cell(Vec2::new(x, 2.5)));
        back[id(from)] = Some(from);
        let mut queue = VecDeque::from([from]);
        let mut best = from;
        while let Some(c) = queue.pop_front() {
            if middle(c).distance_squared(to) < middle(best).distance_squared(to) {
                best = c;
            }
            for (dx, dz) in [(1i32, 0i32), (0, 1), (0, -1), (-1, 0)] {
                let (x, z) = (c.0 as i32 + dx, c.1 as i32 + dz);
                if x < 0 || z < 0 || x >= COLS as i32 || z >= ROWS as i32 {
                    continue;
                }
                let k = (x as usize, z as usize);
                if back[id(k)].is_none() && !self.solid(f, k) && !self.hole(f, k) && !self.fire(f, k) && !rock(k) && (tile(f, k) != b'T' || self.boulder == Boulder::Down) {
                    back[id(k)] = Some(c);
                    queue.push_back(k);
                }
            }
        }
        let mut c = best;
        while c != from && back[id(c)] != Some(from) {
            c = back[id(c)].unwrap_or(from);
        }
        (middle(c), best == goal)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Goal {
    Reach(Vec2),
    Use(Vec2),
    Push,
}

/// Cabeza de una CPU: se lo piensa un poco cada vez que cambia lo que hay que hacer.
#[derive(Clone, Debug)]
struct Guide {
    now: Option<Goal>,
    think: f32,
    pace: f32,
    tap: f32,
    delay: f32,
}

impl Guide {
    fn new(level: Difficulty) -> Self {
        Self { now: None, think: 0.0, pace: by_level(level, [0.6, 0.7, 0.92]), tap: 0.0, delay: by_level(level, [2.4, 1.75, 0.45]) }
    }

    /// Palanca y botón.
    fn drive(&mut self, s: &Temple, f: usize, dt: f32) -> (Vec2, bool) {
        let goal = s.goal(f);
        let same = matches!((self.now, goal), (Some(Goal::Push), Goal::Push)) || self.now == Some(goal);
        if !same {
            self.now = Some(goal);
            self.think = gauss(self.delay, self.delay * 0.35).max(0.15);
        }
        self.think -= dt;
        self.tap -= dt;
        if self.think > 0.0 {
            return (Vec2::ZERO, false);
        }
        let at = s.who[f].at;
        let to = match goal {
            Goal::Reach(p) | Goal::Use(p) => p,
            Goal::Push => match s.boulder {
                Boulder::Groove(x) => Vec2::new(x - 1.05, 2.5),
                _ => at,
            },
        };
        if goal == Goal::Push && (at.y - 2.5).abs() < 0.3 && at.distance(to) < 0.6 {
            // Con la trampilla cerrada no hace falta dejarse la espalda.
            let blocked = !s.trap && matches!(s.boulder, Boulder::Groove(x) if x > ROCK_STOP - 0.05);
            return (Vec2::new(if blocked { 0.0 } else { 1.0 }, (2.5 - at.y) * 2.0), false);
        }
        let (step, _) = s.way(f, to);
        let last = cell(at) == cell(to) || step == middle(cell(at));
        let stick = seek(at, if last && cell(at) == cell(to) { to } else { step });
        let press = matches!(goal, Goal::Use(p) if at.distance(p) < 0.7) && self.tap <= 0.0;
        if press {
            self.tap = 0.34 / self.pace;
        }
        (if stick == Vec2::ZERO { stick } else { stick.normalize() * self.pace * stick.length().max(0.45) }, press)
    }
}

/// Dos runas nuevas, distintas de las que ya estaban.
fn fresh(old: [u8; 2]) -> [u8; 2] {
    old.map(|o| (o + rand::random_range(1..4)) % 4)
}

fn verdict(s: &Temple) -> (Rank, String) {
    match s.won {
        Some(t) => (Rank::below(t, BARS), format!("Cofre abierto en {} s", decimal(t, 1))),
        None if s.room() == 3 => (Rank::D, "¡A un paso del cofre!".into()),
        None => (Rank::D, format!("Hasta la sala {} de 3", s.room() + 1)),
    }
}

// ---------------------------------------------------------------- Escena

/// Altura del piso de arriba y lo que se retranquea.
const HIGH: f32 = 2.95;
const SET: f32 = 5.7;
const STONE: Color = hex(0xe9cc97);
const MOSS: Color = hex(0x9fae62);
const AMBER: Color = hex(0xffb636);
const TEAL: Color = hex(0x35dcc8);
/// Sol, luna, serpiente y ojo.
const RUNE: [Color; 4] = [hex(0xffb020), hex(0xb58cff), hex(0x6fd65a), hex(0x35cfe8)];

/// Del plano de un piso al mundo.
fn spot(f: usize, p: Vec2, y: f32) -> Vec3 {
    if f == 0 { Vec3::new(p.x, HIGH + y, p.y - SET) } else { Vec3::new(p.x, y, p.y) }
}

#[derive(Component, Clone, Copy, Debug)]
enum Part {
    Plate(usize),
    Flame(usize),
    Lever,
    Lift,
    Boulder,
    Leaf(f32),
    Cracked,
    Door(usize, usize),
    /// Símbolo del tótem de un piso.
    Totem(usize, u8),
    /// Brillo de una runa pisada.
    Rune(usize, u8),
    Gem(u8),
    Crank(usize),
    Lid,
    Shine,
    /// Surco de luz del muro central: une cada causa con su efecto en el otro piso.
    Vein(usize),
    /// Flecha que señala lo siguiente que hay que hacer.
    Arrow(usize),
}

#[derive(Resource)]
struct Ruins {
    s: Temple,
    guides: [Guide; 2],
    seen: [f32; 2],
    camera: f32,
}

/// Jeroglíficos inventados, en el plano XY y de un metro de alto. Los cuatro primeros son las
/// runas.
fn glyph(k: usize, c: Color, tex: Tex) -> Geo {
    let mut g = Geo::new();
    g.tex(tex);
    match k {
        0 => {
            g.cylinder_z(Vec3::ZERO, 0.22, 0.05, c);
            for i in 0..8 {
                let a = i as f32 / 8.0 * TAU;
                g.block_q(Vec3::new(a.cos(), a.sin(), 0.0) * 0.39, Quat::from_rotation_z(a), Vec3::new(0.1, 0.045, 0.045), c);
            }
        }
        1 => {
            let n = 14;
            let arc = |i: usize, r: f32, dx: f32| { let a = FRAC_PI_2 * 1.25 - i as f32 / n as f32 * PI * 1.25 + PI; Vec2::new(a.cos() * r + dx, a.sin() * r) };
            for i in 0..n {
                g.prism(&[arc(i, 0.45, 0.1), arc(i + 1, 0.45, 0.1), arc(i + 1, 0.34, 0.26), arc(i, 0.34, 0.26)], 0.1, Transform::IDENTITY, c);
            }
            g.ball(Vec3::new(0.27, 0.02, 0.0), 0.1, c);
        }
        2 => {
            let body: Vec<Vec3> = (0..=22).map(|i| { let u = i as f32 / 22.0; Vec3::new((u * TAU * 1.25).sin() * 0.3, 0.42 - u * 0.84, 0.0) }).collect();
            g.tube_tapered(&body, |k| 0.085 - 0.05 * k, c);
            g.ellipsoid_res(Vec3::new(-0.05, 0.45, 0.0), Vec3::new(0.16, 0.1, 0.08), c, 12, 8);
        }
        3 => {
            for s in [-1.0f32, 1.0] {
                let lid: Vec<Vec3> = (0..=12).map(|i| { let u = i as f32 / 6.0 - 1.0; Vec3::new(u * 0.48, s * 0.27 * (1.0 - u * u), 0.0) }).collect();
                g.tube(&lid, 0.05, c);
            }
            g.cylinder_z(Vec3::ZERO, 0.14, 0.05, c);
            g.tube(&[Vec3::new(0.1, -0.25, 0.0), Vec3::new(0.06, -0.42, 0.0), Vec3::new(0.2, -0.46, 0.0)], 0.045, c);
        }
        4 => {
            for i in 0..4 {
                g.block(Vec3::new(0.0, -0.36 + i as f32 * 0.22, 0.0), Vec3::new(0.46 - i as f32 * 0.12, 0.09, 0.045), c);
            }
        }
        5 => {
            let curl: Vec<Vec3> = (0..=26).map(|i| { let a = i as f32 * 0.42; Vec3::new(a.cos(), a.sin(), 0.0) * (0.05 + 0.4 * i as f32 / 26.0) }).collect();
            g.tube(&curl, 0.05, c);
        }
        6 => {
            g.prism(&[Vec2::new(-0.42, -0.1), Vec2::new(0.1, -0.22), Vec2::new(0.24, 0.12), Vec2::new(-0.1, 0.16)], 0.09, Transform::IDENTITY, c);
            g.prism(&[Vec2::new(0.1, 0.05), Vec2::new(0.26, 0.02), Vec2::new(0.3, 0.4), Vec2::new(0.16, 0.4)], 0.09, Transform::IDENTITY, c);
            g.prism(&[Vec2::new(0.28, 0.4), Vec2::new(0.28, 0.27), Vec2::new(0.48, 0.3)], 0.08, Transform::IDENTITY, c);
            for x in [-0.08, 0.06] {
                g.block(Vec3::new(x, -0.32, 0.0), Vec3::new(0.025, 0.13, 0.03), c);
            }
        }
        _ => {
            for (y, a) in [(0.24, 0.1), (0.0, 0.1), (-0.24, 0.1)] {
                let w: Vec<Vec3> = (0..=14).map(|i| { let u = i as f32 / 14.0; Vec3::new(u * 0.9 - 0.45, y + a * (u * TAU * 1.5).sin(), 0.0) }).collect();
                g.tube(&w, 0.045, c);
            }
        }
    }
    g
}

/// Liana que cuelga de `at`, con sus hojas.
fn vine(g: &mut Geo, at: Vec3, len: f32, k: usize) {
    let n = (len / 0.2).ceil() as usize;
    let p = |i: usize| { let u = i as f32 / n as f32; at + Vec3::new(0.09 * (u * 5.0 + k as f32).sin(), -u * len, 0.05 + 0.05 * (u * 7.0 + k as f32 * 2.0).cos()) };
    g.tex(Tex::Bark).tube_tapered(&(0..=n).map(p).collect::<Vec<_>>(), |u| 0.035 - 0.02 * u, hex(0x6d8a3e));
    g.tex(Tex::Leaf);
    for i in 1..=n {
        let s = if i % 2 == 0 { 1.0 } else { -1.0 };
        let c = mix(hex(0x4f9e3c), hex(0x9fd05a), dice(k * 31 + i));
        g.ellipsoid_res(p(i) + Vec3::new(s * 0.09, 0.0, 0.05), Vec3::new(0.1, 0.055, 0.025), c, 7, 5);
    }
}

/// Mata de hojas largas y caídas.
fn fern(k: usize) -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Leaf);
    for i in 0..11 {
        let a = i as f32 * 2.4 + k as f32;
        let (out, l) = (Vec3::new(a.cos(), 0.0, a.sin()), 0.75 + 0.5 * dice(k * 7 + i));
        let c = mix(hex(0x3f8f3c), hex(0x9ccf55), dice(k * 5 + i));
        let side = Vec3::new(-a.sin(), 0.0, a.cos());
        for flip in [false, true] {
            g.surface(2, 6, false, |u, v| {
                let u = if flip { 1.0 - u } else { u };
                out * v * l + Vec3::Y * (l * 0.95 * v - 0.75 * l * v * v) + side * (u - 0.5) * 0.3 * (v * (1.05 - v) * 3.6).max(0.02)
            }, |p, _| mix(darken(c, 0.3), c, (p.length() / l).min(1.0)));
        }
    }
    g
}

/// Cabeza de piedra de un guardián, con cara de pocos amigos y musgo en el tocado.
fn idol(c: Color) -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Concrete).rounded_box(Vec3::Y * 0.75, Vec3::new(0.62, 0.75, 0.5), 0.16, c);
    g.rounded_box(Vec3::new(0.0, 1.1, 0.42), Vec3::new(0.56, 0.1, 0.18), 0.06, darken(c, 0.06));
    g.rounded_box(Vec3::new(0.0, 0.82, 0.55), Vec3::new(0.12, 0.24, 0.14), 0.07, lighten(c, 0.08));
    g.rounded_box(Vec3::new(0.0, 0.36, 0.48), Vec3::new(0.34, 0.09, 0.1), 0.05, darken(c, 0.3));
    for s in [-1.0f32, 1.0] {
        g.tex(Tex::Plain).ellipsoid_res(Vec3::new(s * 0.29, 0.9, 0.48), Vec3::new(0.13, 0.08, 0.06), hex(0x4a3428), 14, 8);
        g.tex(Tex::Lamp).ball(Vec3::new(s * 0.29, 0.9, 0.53), 0.045, TEAL);
        g.tex(Tex::Concrete).rounded_box(Vec3::new(s * 0.7, 0.8, 0.0), Vec3::new(0.12, 0.34, 0.22), 0.08, darken(c, 0.05));
        g.tex(Tex::Plain).torus_oriented(Vec3::new(s * 0.72, 0.42, 0.05), Quat::from_rotation_z(FRAC_PI_2), 0.13, 0.04, GOLD);
    }
    for i in 0..5 {
        g.tex(Tex::Concrete).rounded_box_q(Vec3::new((i as f32 - 2.0) * 0.26, 1.72 - 0.06 * (i as f32 - 2.0).abs(), 0.05), Quat::from_rotation_z((2.0 - i as f32) * 0.16), Vec3::new(0.11, 0.3, 0.2), 0.06, if i % 2 == 0 { MOSS } else { lighten(c, 0.05) });
    }
    g
}

/// Suelo, muros y decorado quieto, en una sola malla por piso.
fn masonry(kit: &mut Kit) -> Vec<Entity> {
    let mut kids = vec![];
    for f in 0..2 {
        let mut g = Geo::new();
        let tone = [hex(0x9db4a4), hex(0x8296a6)][f];
        for k in 0..COLS * ROWS {
            let c = (k % COLS, k / COLS);
            let p = middle(c);
            let d = dice(k + f * 900);
            let what = tile(f, c);
            if matches!(what, b'~' | b'=' | b'T') {
                continue;
            }
            // Losa, con la junta hundida y alguna mancha de musgo.
            let color = if d > 0.86 { mix(tone, MOSS, 0.55) } else { mix(tone, darken(tone, 0.16), d) };
            g.tex(Tex::Concrete).block(spot(f, p, -0.1 - 0.02 * dice(k + 7)), Vec3::new(0.485, 0.1, 0.485), color);
            if what == b'#' {
                let gate = DOORS.contains(&c.0);
                let h = if gate { 1.35 } else { 0.62 };
                let wall = mix(STONE, hex(0xcf9f68), dice(k + 40));
                g.tex(Tex::Masonry).block(spot(f, p, h / 2.0), Vec3::new(if gate { 0.34 } else { 0.5 }, h / 2.0, 0.5), wall);
                g.tex(Tex::Concrete).block(spot(f, p, h + 0.05), Vec3::new(if gate { 0.42 } else { 0.53 }, 0.06, 0.53), if dice(k + 80) > 0.6 { MOSS } else { lighten(STONE, 0.18) });
                if !gate && dice(k + 3) > 0.55 {
                    g.append(&fern(k), { let q = spot(f, p, h + 0.06); put(q.x, q.y, q.z, d * 6.0, 0.34) });
                }
            }
        }
        // Marco de cada puerta: dos pilares y un dintel con su jeroglífico.
        for (k, d) in DOORS.into_iter().enumerate() {
            let x = d as f32 + 0.5;
            for z in [1.9, 3.1] {
                g.tex(Tex::Masonry).block(spot(f, Vec2::new(x, z), 1.0), Vec3::new(0.44, 1.0, 0.14), lighten(STONE, 0.12));
            }
            g.tex(Tex::Concrete).rounded_box(spot(f, Vec2::new(x, 2.5), 2.08), Vec3::new(0.52, 0.16, 0.84), 0.06, hex(0xd7a25e));
            g.append(&glyph(4 + k, GOLD, Tex::Plain), Transform::from_translation(spot(f, Vec2::new(x, 3.35), 2.08)).with_scale(Vec3::splat(0.3)));
        }
        kids.push(kit.toy(g, Transform::IDENTITY));
    }
    kids
}

/// Muro central, columnas, selva, antorchas y todo lo que enmarca los dos pisos.
fn scenery(kit: &mut Kit) -> Vec<Entity> {
    let mut kids = masonry(kit);
    let back = -SET - 0.55;
    let mid = COLS as f32 / 2.0;
    let set = kit.scenery("coop_two_level_temple", 0, || {
        let mut g = Geo::new();
        // Muro que separa los dos pisos, en hiladas, con una cenefa de jeroglíficos.
        g.tex(Tex::Masonry).block(Vec3::new(mid, HIGH / 2.0 - 0.15, -0.4), Vec3::new(mid + 6.0, HIGH / 2.0 + 0.1, 0.3), hex(0xd6a874));
        g.tex(Tex::Concrete).block(Vec3::new(mid, HIGH - 0.12, -0.3), Vec3::new(mid + 6.0, 0.13, 0.42), lighten(STONE, 0.15));
        g.block(Vec3::new(mid, 0.14, -0.1), Vec3::new(mid + 6.0, 0.16, 0.12), hex(0xc4935c));
        for k in 0..COLS {
            let x = k as f32 + 0.5;
            if k % 3 == 1 && ![17, 18, 19].contains(&k) {
                g.tex(Tex::Concrete).rounded_box(Vec3::new(x, 1.62, -0.1), Vec3::new(0.52, 0.62, 0.06), 0.05, hex(0xc08a55));
                g.append(&glyph((k / 3 * 5 + 1) % 8, [hex(0x7f4f2e), hex(0x2f8f86), hex(0xb8502e)][k / 3 % 3], Tex::Plain), xyz(x, 1.62, -0.02).with_scale(Vec3::splat(0.78)));
            }
            if dice(k + 500) > 0.35 {
                vine(&mut g, Vec3::new(x + 0.4 * dice(k), HIGH + 0.05, 0.12), 0.5 + 1.6 * dice(k + 520), k);
            }
        }
        // Bajos de los fosos: agua verdosa y estacas.
        for (x0, x1, z0, z1) in [(6.0f32, 8.0f32, 0.0f32, 5.0f32), (18.0, 19.0, 2.0, 3.0)] {
            let (a, b) = (spot(0, Vec2::new(x0, z0), -2.2), spot(0, Vec2::new(x1, z1), 0.0));
            let c = (a + b) / 2.0;
            let h = (b - a) / 2.0;
            g.tex(Tex::Masonry).block(Vec3::new(c.x, c.y, a.z - 0.05), Vec3::new(h.x, h.y, 0.06), hex(0x9a7048));
            g.block(Vec3::new(a.x - 0.05, c.y, c.z), Vec3::new(0.06, h.y, h.z), hex(0x7f5a3c)).block(Vec3::new(b.x + 0.05, c.y, c.z), Vec3::new(0.06, h.y, h.z), hex(0x7f5a3c));
            g.tex(Tex::Plain).block(Vec3::new(c.x, a.y, c.z), Vec3::new(h.x, 0.05, h.z), hex(0x2f5f52));
            if x1 - x0 > 1.5 {
                for k in 0..16 {
                    let p = Vec3::new(x0 + 0.3 + (k % 4) as f32 * 0.46, a.y, a.z + 0.5 + (k / 4) as f32 * 1.25);
                    g.tex(Tex::Wood).cone(p, 0.13, 1.1 + 0.3 * dice(k), hex(0xb98352));
                }
            }
        }
        // Pared del fondo: columnas, dinteles y, entre medias, la selva.
        for k in 0..13 {
            let x = -2.5 + k as f32 * 3.8;
            g.append(&column(4.4, 0.36, if k % 3 == 2 { hex(0xd9b684) } else { STONE }), xyz(x, HIGH - 0.1, back));
            if k % 3 != 1 {
                g.tex(Tex::Masonry).block(Vec3::new(x + 1.9, HIGH + 0.65, back - 0.1), Vec3::new(1.5, 0.75, 0.2), hex(0xe0bb83));
                g.tex(Tex::Concrete).block(Vec3::new(x + 1.9, HIGH + 1.44, back - 0.05), Vec3::new(1.56, 0.07, 0.3), MOSS);
                for s in [-0.75f32, 0.75] {
                    g.append(&glyph((k * 3 + s as i32 as usize % 5) % 8, hex(0x9a5a34), Tex::Plain), xyz(x + 1.9 + s, HIGH + 0.72, back + 0.12).with_scale(Vec3::splat(0.82)));
                }
            } else {
                g.append(&idol(hex(0xc9b294)), put(x + 1.9, HIGH, back + 0.1, 0.0, 0.92));
            }
            g.tex(Tex::Concrete).rounded_box(Vec3::new(x + 1.9, HIGH + 4.42, back), Vec3::new(1.96, 0.26, 0.5), 0.08, if k % 2 == 0 { hex(0xd9b684) } else { STONE });
            for j in 0..3 {
                vine(&mut g, Vec3::new(x + 0.6 + j as f32 * 1.1, HIGH + 4.2, back + 0.45), 0.8 + 1.5 * dice(k * 9 + j), k * 5 + j);
            }
            g.append(&fern(k + 60), put(x + 0.75, HIGH, back + 0.35, k as f32, 0.6));
        }
        // Primer término: escalones rotos, helechos, un ídolo caído y columnas tumbadas.
        g.tex(Tex::Masonry).block(Vec3::new(mid, -0.45, 5.45), Vec3::new(mid + 6.0, 0.3, 0.45), hex(0xc79a63));
        g.block(Vec3::new(mid, -0.95, 6.4), Vec3::new(mid + 6.0, 0.3, 0.6), hex(0xb08552));
        for k in 0..26 {
            let x = -3.0 + k as f32 * 1.85;
            g.append(&fern(k), put(x, -0.35 - 0.4 * dice(k + 11), 5.9 + 0.7 * dice(k + 21), k as f32, 0.62 + 0.3 * dice(k + 31)));
            if k % 5 == 2 {
                g.append(&props::rock(hex(0xc7a477), k as f32), put(x + 0.8, -0.2, 5.7, k as f32, 0.9));
            }
            if k % 4 == 1 {
                g.append(&props::flowers([hex(0xff6f8f), hex(0xffd24a), hex(0xff8a3a)][k / 4 % 3], k as f32), put(x + 0.6, -0.15, 5.5, 0.0, 1.0));
            }
        }
        g.tex(Tex::Grass).block(Vec3::new(mid, -1.5, 10.0), Vec3::new(mid + 20.0, 0.3, 5.0), hex(0x7fae52));
        // Cierres laterales: muros altos con su escalinata.
        for (x, s) in [(-0.6f32, -1.0f32), (COLS as f32 + 0.6, 1.0)] {
            g.tex(Tex::Masonry).block(Vec3::new(x, 1.2, 2.5), Vec3::new(0.5, 1.4, 2.6), hex(0xd6a874));
            g.block(Vec3::new(x, HIGH + 1.0, 2.5 - SET), Vec3::new(0.5, 1.2, 2.6), hex(0xe0bb83));
            g.append(&idol(hex(0xc9a87c)), put(x + s * 0.2, 2.6, 3.6, -s * 0.5, 0.9));
            for k in 0..5 {
                g.append(&props::tree(mix(hex(0x4f9b3c), hex(0x86c24a), dice(k)), k as f32), put(x + s * (3.0 + 2.2 * dice(k + 4)), -1.0, 4.0 - 4.0 * k as f32, k as f32, 1.7));
            }
        }
        g
    });
    kids.push(set);
    // La selva, detrás, y una pirámide escalonada entre la bruma.
    let mut j = Geo::new();
    grove(&mut j, 46, 7, [-14.0, COLS as f32 + 14.0, -22.0, -8.5], 2.6, false, |_| false);
    for k in 0..10 {
        j.append(&props::palm(0.4 * (dice(k) - 0.5)), put(-8.0 + k as f32 * 6.4, HIGH - 3.0, -8.0 - 3.0 * dice(k + 2), k as f32, 1.7));
    }
    for (x, z, s) in [(9.0, -34.0, 1.0f32), (33.0, -40.0, 1.35)] {
        for k in 0..6 {
            let w = (8.0 - k as f32 * 1.2) * s;
            j.tex(Tex::Masonry).block(Vec3::new(x, (k as f32 * 2.0 + 1.0) * s, z), Vec3::new(w, 1.0 * s, w), mix(STONE, MOSS, 0.12 * k as f32));
        }
        j.block(Vec3::new(x, 13.2 * s, z), Vec3::new(1.2, 1.3, 1.2) * s, STONE);
    }
    j.tex(Tex::Grass).disc(Vec3::new(mid, -1.6, -10.0), 90.0, hex(0x7fae52));
    kids.push(kit.toy(j, Transform::IDENTITY));
    kids.extend(crate::sky::spawn(kit, hex(0xe6f6d8), hex(0x5cb6e8)));
    // Antorchas: dos por sala en cada piso, con luz solo en unas cuantas.
    for k in 0..8 {
        let x = 1.6 + k as f32 * 5.4;
        for f in 0..2 {
            let at = if f == 0 { Vec3::new(x, HIGH + 1.7, back + 0.55) } else { Vec3::new(x + 1.5, 1.55, 0.06) };
            let q = Quat::from_rotation_x(0.35);
            let t = kit.cached("templo-antorcha", props::torch);
            let m = kit.mats.toy.clone();
            kids.push(kit.commands.spawn((Mesh3d(t), MeshMaterial3d(m), Transform::from_translation(at).with_rotation(q).with_scale(Vec3::splat(0.85)))).id());
            flame(kit, at + q * Vec3::Y * 0.9, 1.25, if f == 1 && k % 2 == 0 { 260_000.0 } else { 0.0 }, &mut kids);
        }
    }
    // Rayos de sol entre las columnas, con su polvo.
    let light = light_material(kit);
    let ray = kit.cached("templo-rayo", || beam(hex(0x8f8052), 9.5, 1.3));
    for k in 0..6 {
        let x = 4.0 + k as f32 * 7.4;
        let e = kit.commands.spawn((Mesh3d(ray.clone()), MeshMaterial3d(light.clone()), Transform::from_xyz(x + 2.4, HIGH + 5.4, -5.4).with_rotation(Quat::from_rotation_z(-0.3) * Quat::from_rotation_x(-0.42)), NotShadowCaster)).id();
        kit.commands.entity(e).insert(Sway { base: Quat::from_rotation_z(-0.3) * Quat::from_rotation_x(-0.42), axis: Vec3::Z, amp: 0.025, speed: 0.4, phase: k as f32 });
        kids.push(e);
    }
    let dust = flurry(kit, 90, hex(0xffedb8), Vec3::new(mid + 2.0, 7.5, 5.0), 0.12, 0.024);
    let cloud = kit.root(xyz(mid, 0.0, -1.0));
    kit.adopt(cloud, &dust);
    kids.push(cloud);
    // Loros que cruzan el templo.
    let bird = kit.cached("templo-loro", || {
        let mut g = gull();
        g.paint(|p, _| if p.x > 0.36 { hex(0xffc23a) } else if p.z.abs() > 0.4 { hex(0x2f8fe8) } else { hex(0xf0453a) });
        g
    });
    let m = kit.mats.toy.clone();
    for k in 0..4usize {
        kids.push(kit.commands.spawn((Mesh3d(bird.clone()), MeshMaterial3d(m.clone()), put(5.0 + k as f32 * 9.0, HIGH + 3.3 + 0.5 * dice(k), -7.6 - k as f32, 0.0, 1.0), Cross { velocity: Vec3::X * (1.6 + dice(k)), limit: 48.0 })).id());
    }
    kids
}

fn stone_door() -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Concrete).rounded_box(Vec3::Y * 0.95, Vec3::new(0.2, 0.95, 0.5), 0.05, hex(0xb77f4c));
    for s in [-1.0f32, 1.0] {
        let q = Quat::from_rotation_y(s * FRAC_PI_2);
        g.append(&glyph(3, GOLD, Tex::Plain), Transform::from_xyz(s * 0.21, 1.25, 0.0).with_rotation(q).with_scale(Vec3::splat(0.62)));
    }
    g
}

/// Llamarada: cada capa va algo más cerca de la cámara, que mira desde arriba.
fn blaze(g: &mut Geo, at: Vec3, s: f32) {
    for (k, (r, h, c)) in [(0.3f32, 1.35f32, hex(0xff5a14)), (0.22, 1.02, hex(0xff9320)), (0.15, 0.7, hex(0xffcf3a)), (0.08, 0.42, hex(0xfff6c0))].into_iter().enumerate() {
        let near = Vec3::new(0.0, 0.05, 0.13) * k as f32;
        g.lathe(at + near * s, &[(0.0, 0.0), (r * 0.75, h * 0.06), (r, h * 0.24), (r * 0.72, h * 0.5), (r * 0.3, h * 0.8), (0.0, h)].map(|(r, y)| (r * s, y * s)), 12, c);
    }
}

/// Roca redonda con una cara tallada.
fn boulder() -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Rock).surface(22, 14, true, |u, v| {
        let d = crate::geo::sphere_dir(u, v);
        d * ROCK * (1.0 + 0.045 * (d.x * 9.0).sin() * (d.y * 8.0 + 1.0).cos())
    }, |_, n| mix(hex(0x9b8268), hex(0xd6bd98), 0.5 + 0.5 * n.y));
    for s in [-1.0f32, 1.0] {
        g.append(&glyph(5, hex(0x5d4632), Tex::Plain), Transform::from_xyz(0.0, 0.0, s * ROCK * 0.97).with_scale(Vec3::splat(0.55)));
    }
    g.tex(Tex::Plain).torus_oriented(Vec3::ZERO, Quat::from_rotation_x(FRAC_PI_2), ROCK, 0.035, hex(0x6d9e4a));
    g
}

/// Timón dorado con el que se abre el cofre.
fn wheel_geo() -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Metal).torus_oriented(Vec3::ZERO, Quat::from_rotation_x(FRAC_PI_2), 0.56, 0.075, hex(0xffc23a));
    for k in 0..6 {
        let d = Vec2::from_angle(k as f32 / 6.0 * TAU).extend(0.0);
        g.capsule(Vec3::ZERO, d * 0.72, 0.05, 0.045, hex(0xe89a2a));
        g.ball(d * 0.76, 0.085, hex(0xc8502e));
    }
    g.cylinder_z(Vec3::ZERO, 0.16, 0.1, hex(0xfff0b0));
    g
}

/// El cofre: caja y tapa por separado, con el eje de la tapa en la bisagra.
fn coffer() -> (Geo, Geo) {
    let (wood, gold) = (hex(0xa4562e), hex(0xffc93a));
    let mut b = Geo::new();
    b.tex(Tex::Wood).rounded_box(Vec3::Y * 0.6, Vec3::new(1.5, 0.6, 0.85), 0.08, wood);
    b.tex(Tex::Metal);
    for x in [-1.18f32, 0.0, 1.18] {
        b.rounded_box(Vec3::new(x, 0.6, 0.0), Vec3::new(0.12, 0.62, 0.88), 0.03, gold);
    }
    b.rounded_box(Vec3::Y * 1.14, Vec3::new(1.54, 0.08, 0.89), 0.04, gold).rounded_box(Vec3::Y * 0.09, Vec3::new(1.54, 0.09, 0.89), 0.04, gold);
    for x in [-0.6f32, 0.6] {
        b.append(&glyph(0, gold, Tex::Metal), xyz(x, 0.6, 0.86).with_scale(Vec3::splat(0.62)));
    }
    // El tesoro asoma en cuanto se levanta la tapa.
    b.tex(Tex::Lamp).ellipsoid(Vec3::Y * 1.05, Vec3::new(1.35, 0.35, 0.7), hex(0xffc93a));
    for i in 0..40 {
        let (a, r) = (i as f32 * 2.4, (i as f32 / 40.0).sqrt());
        b.append(Geo::new().tex(Tex::Metal).cylinder(Vec3::ZERO, 0.15, 0.05, 0.015, if i % 6 == 2 { [hex(0xff4f78), hex(0x35dcc8)][i / 6 % 2] } else { lighten(gold, 0.2) }),
            Transform::from_xyz(a.cos() * r * 1.2, 1.4 - 0.32 * r * r, a.sin() * r * 0.62).with_rotation(Quat::from_euler(EulerRot::XYZ, a.sin() * 0.8, 0.0, a.cos() * 0.8)));
    }
    let mut l = Geo::new();
    l.tex(Tex::Wood).surface(18, 2, false, |u, v| Vec3::new(3.0 * (0.5 - v), 0.72 * (u * PI).sin(), 0.85 + 0.85 * (u * PI).cos()), |_, _| lighten(wood, 0.08));
    for x in [-1.5f32, 1.5] {
        let rim: Vec<Vec3> = (0..=16).map(|i| { let a = i as f32 / 16.0 * PI; Vec3::new(x, 0.72 * a.sin(), 0.85 - 0.85 * a.cos() * x.signum()) }).collect();
        l.fan(Vec3::new(x, 0.0, 0.85), &rim, |_| Vec3::X * x.signum(), wood);
    }
    l.tex(Tex::Metal);
    for x in [-1.18f32, 0.0, 1.18] {
        l.tube(&(0..=14).map(|i| { let a = i as f32 / 14.0 * PI; Vec3::new(x, 0.74 * a.sin(), 0.85 + 0.87 * a.cos()) }).collect::<Vec<_>>(), 0.1, gold);
    }
    l.rounded_box(Vec3::new(0.0, -0.02, 1.74), Vec3::new(0.24, 0.26, 0.07), 0.05, gold);
    l.append(&glyph(3, hex(0x8f3a22), Tex::Plain), xyz(0.0, 0.0, 1.82).with_scale(Vec3::splat(0.36)));
    (b, l)
}

/// Centro del cofre en el suelo de abajo.
const COFFER: Vec3 = Vec3::new(38.0, 0.22, 1.9);

/// Todo lo que se mueve.
fn machinery(kit: &mut Kit) -> Vec<Entity> {
    let mut kids = vec![];
    let toy = kit.mats.toy.clone();
    let glow = kit.mats.glow.clone();
    let mut add = |kit: &mut Kit, g: Geo, m: bool, at: Transform, p: Part| {
        let e = if m { let e = kit.geo(g, &glow, at); kit.commands.entity(e).insert(NotShadowCaster); e } else { kit.geo(g, &toy, at) };
        kit.commands.entity(e).insert(p);
        kids.push(e);
        e
    };
    for f in 0..2 {
        let mut g = Geo::new();
        g.tex(Tex::Metal).rounded_box(Vec3::Y * 0.05, Vec3::new(0.43, 0.09, 0.43), 0.04, [AMBER, TEAL][f]);
        g.append(&glyph([0, 7][f], hex(0x6b3c1c), Tex::Plain), xyz(0.0, 0.14, 0.0).with_rotation(Quat::from_rotation_x(-FRAC_PI_2)).with_scale(Vec3::splat(0.66)));
        add(kit, g, false, Transform::from_translation(spot(f, find(f, b'P'), 0.0)), Part::Plate(f));
    }
    for k in 0..ROWS {
        let mut g = Geo::new();
        let p = spot(1, Vec2::new(3.5, k as f32 + 0.5), 0.0);
        for (x, z, s) in [(0.0, 0.1, 1.0f32), (0.2, -0.22, 0.72), (-0.2, -0.12, 0.62)] {
            blaze(&mut g, Vec3::new(x, 0.0, z), s);
        }
        add(kit, g, true, Transform::from_translation(p), Part::Flame(k));
    }
    // Rejillas de donde salen las llamas.
    let mut g = Geo::new();
    for k in 0..ROWS {
        let p = spot(1, Vec2::new(3.5, k as f32 + 0.5), 0.015);
        g.tex(Tex::Metal).cylinder(p - Vec3::Y * 0.04, 0.42, 0.07, 0.02, hex(0x5b4438));
        for j in 0..3 {
            g.block(p + Vec3::new((j as f32 - 1.0) * 0.22, 0.045, 0.0), Vec3::new(0.05, 0.015, 0.3), hex(0x2f2320));
        }
    }
    // Bases de la palanca y de las manivelas, y la peana del cofre.
    let l = spot(1, find(1, b'L'), 0.0) - Vec3::Z * 0.32;
    g.tex(Tex::Concrete).rounded_box(l + Vec3::Y * 0.22, Vec3::new(0.36, 0.24, 0.17), 0.06, hex(0xa9784a));
    g.tex(Tex::Metal).cylinder_z(l + Vec3::new(0.0, 0.42, 0.0), 0.17, 0.2, TEAL);
    for f in 0..2 {
        let k = spot(f, find(f, b'K'), 0.0) - Vec3::Z * 0.55;
        g.tex(Tex::Masonry).block(k + Vec3::Y * 0.5, Vec3::new(0.24, 0.5, 0.2), STONE);
        g.tex(Tex::Metal).cylinder_z(k + Vec3::new(0.0, 1.15, 0.12), 0.1, 0.2, hex(0xb07a2a));
    }
    g.tex(Tex::Masonry).block(COFFER - Vec3::Y * 0.12, Vec3::new(2.0, 0.12, 1.5), lighten(STONE, 0.2));
    // Cadenas del cofre al piso de arriba.
    for x in [-1.18f32, 1.18] {
        let (a, b) = (COFFER + Vec3::new(x, 1.95, 0.0), Vec3::new(COFFER.x + x, HIGH + 0.3, -0.75));
        for i in 0..14 {
            let q = Quat::from_rotation_arc(Vec3::Y, (b - a).normalize()) * Quat::from_rotation_y(FRAC_PI_2 * (i % 2) as f32) * Quat::from_rotation_x(FRAC_PI_2);
            g.tex(Tex::Metal).torus_oriented(a.lerp(b, i as f32 / 13.0), q, 0.1, 0.03, hex(0xe0a83a));
        }
    }
    // Boca de serpiente por la que sale la roca.
    let mouth = Vec3::new(ROCK_HOLE, 1.35, -0.05);
    g.tex(Tex::Concrete).torus_oriented(mouth, Quat::from_rotation_x(FRAC_PI_2), 0.72, 0.24, hex(0x7fae5a));
    g.tex(Tex::Plain).disc_z(mouth + Vec3::Z * 0.02, 0.62, hex(0x2a1c18));
    for s in [-1.0f32, 1.0] {
        g.tex(Tex::Concrete).ellipsoid(mouth + Vec3::new(s * 0.45, 0.85, 0.1), Vec3::new(0.27, 0.27, 0.24), hex(0x93c266));
        g.tex(Tex::Lamp).ball(mouth + Vec3::new(s * 0.45, 0.88, 0.3), 0.12, hex(0xffd23f));
        g.append(Geo::new().tex(Tex::Plain).cone(Vec3::ZERO, 0.1, 0.34, CREAM), Transform::from_translation(mouth + Vec3::new(s * 0.36, 0.52, 0.2)).with_rotation(Quat::from_rotation_x(PI)));
    }
    // Tótems de las runas, uno por piso, al fondo de la tercera sala.
    for f in 0..2 {
        let p = totem_at(f);
        g.tex(Tex::Masonry).block(p - Vec3::Y * 0.85, Vec3::new(0.5, 0.35, 0.2), hex(0xb98552));
        g.tex(Tex::Concrete).rounded_box(p, Vec3::new(0.72, 0.72, 0.12), 0.1, hex(0x6b4a34));
        // El aro lleva el color de quien tiene que pisarla, y un triángulo señala su piso.
        let who = PLAYER_COLORS[1 - f];
        g.tex(Tex::Plain).torus_oriented(p + Vec3::Z * 0.1, Quat::from_rotation_x(FRAC_PI_2), 0.7, 0.085, who);
        let tip = if f == 0 { -1.0 } else { 1.0 };
        g.prism(&[Vec2::new(-0.2, 0.0), Vec2::new(0.2, 0.0), Vec2::new(0.0, tip * 0.3)], 0.12, Transform::from_translation(p + Vec3::new(1.05, -tip * 0.15, 0.1)), who);
    }
    add(kit, g, false, Transform::IDENTITY, Part::Gem(u8::MAX));
    let mut g = Geo::new();
    g.tex(Tex::Wood).capsule(Vec3::ZERO, Vec3::Y * 0.85, 0.055, 0.05, hex(0x8f5c38));
    g.tex(Tex::Plain).ball(Vec3::Y * 0.92, 0.14, hex(0xf0453a));
    add(kit, g, false, Transform::from_translation(l + Vec3::new(0.0, 0.42, 0.1)), Part::Lever);
    let mut g = Geo::new();
    g.tex(Tex::Masonry).block(Vec3::new(0.0, -1.0, 0.0), Vec3::new(0.7, 0.95, 0.7), hex(0xb98552));
    for (x, z) in [(-0.5, -0.5), (0.5, -0.5), (-0.5, 0.5), (0.5, 0.5)] {
        g.tex(Tex::Concrete).block(Vec3::new(x, -0.09, z), Vec3::new(0.49, 0.1, 0.49), lighten(TEAL, 0.45));
    }
    g.append(&glyph(7, hex(0x1f8f86), Tex::Plain), xyz(0.0, 0.02, 0.0).with_rotation(Quat::from_rotation_x(-FRAC_PI_2)).with_scale(Vec3::splat(1.3)));
    add(kit, g, false, Transform::from_translation(spot(0, Vec2::new(7.0, 3.0), -1.9)), Part::Lift);
    add(kit, boulder(), false, Transform::from_translation(spot(0, Vec2::new(ROCK_FROM, 2.5), ROCK)), Part::Boulder);
    for s in [-1.0f32, 1.0] {
        let mut g = Geo::new();
        for j in 0..3 {
            g.tex(Tex::Wood).block(Vec3::new(-s * (0.08 + 0.17 * j as f32), -0.05, 0.0), Vec3::new(0.075, 0.05, 0.48), mix(OAK, WALNUT, 0.3 * j as f32));
        }
        for z in [-0.3, 0.3] {
            g.tex(Tex::Metal).block(Vec3::new(-s * 0.25, 0.01, z), Vec3::new(0.24, 0.02, 0.05), hex(0x6b5a50));
        }
        add(kit, g, false, Transform::from_translation(spot(0, Vec2::new(ROCK_HOLE + s * 0.5, 2.5), 0.0)), Part::Leaf(s));
    }
    let mut g = Geo::new();
    for j in 0..12 {
        let (z, y) = ((j % 3) as f32 * 0.33 - 0.33, (j / 3) as f32 * 0.36 + 0.18);
        g.tex(Tex::Brick).block_q(Vec3::new(0.03 * (dice(j) - 0.5), y, z), Quat::from_rotation_y(0.2 * (dice(j + 5) - 0.5)), Vec3::new(0.3, 0.165, 0.155), lighten(hex(0xd98a5a), 0.3 * dice(j)));
    }
    g.tex(Tex::Plain).tube(&[Vec3::new(0.32, 1.3, 0.2), Vec3::new(0.33, 0.95, 0.0), Vec3::new(0.33, 0.8, 0.25), Vec3::new(0.33, 0.3, -0.1)], 0.03, hex(0x4a2f22));
    add(kit, g, false, Transform::from_translation(spot(1, find(1, b'X'), 0.0)), Part::Cracked);
    for (k, d) in DOORS.into_iter().enumerate() {
        for f in 0..2 {
            add(kit, stone_door(), false, Transform::from_translation(spot(f, Vec2::new(d as f32 + 0.5, 2.5), 0.0)), Part::Door(k, f));
        }
    }
    for f in 0..2 {
        for k in 0..4u8 {
            let c = RUNE[k as usize];
            // Losa de la runa: siempre se ve; el brillo, solo al pisarla.
            let at = spot(f, find(f, b'a' + k), 0.0);
            let flat = Quat::from_rotation_x(-FRAC_PI_2);
            let mut g = Geo::new();
            g.tex(Tex::Concrete).rounded_box(Vec3::Y * 0.03, Vec3::new(0.46, 0.05, 0.46), 0.03, hex(0x5f4636));
            g.append(&glyph(k as usize, c, Tex::Plain), xyz(0.0, 0.09, 0.0).with_rotation(flat).with_scale(Vec3::splat(0.84)));
            add(kit, g, false, Transform::from_translation(at), Part::Gem(u8::MAX));
            let mut g = Geo::new();
            g.torus(Vec3::Y * 0.1, 0.56, 0.05, lighten(c, 0.3));
            add(kit, g, true, Transform::from_translation(at), Part::Rune(f, k));
            add(kit, glyph(k as usize, c, Tex::Plain), false, Transform::from_translation(totem_at(f) + Vec3::Z * 0.17).with_scale(Vec3::splat(1.05)), Part::Totem(f, k));
        }
        add(kit, wheel_geo(), false, Transform::from_translation(spot(f, find(f, b'K'), 1.15) - Vec3::Z * 0.3), Part::Crank(f));
        let mut g = Geo::new();
        let c = [AMBER, TEAL][f];
        g.prism(&[Vec2::new(-0.3, 0.32), Vec2::new(0.3, 0.32), Vec2::new(0.0, -0.12)], 0.16, Transform::IDENTITY, c).prism(&[Vec2::new(-0.13, 0.68), Vec2::new(0.13, 0.68), Vec2::new(0.13, 0.3), Vec2::new(-0.13, 0.3)], 0.16, Transform::IDENTITY, c);
        add(kit, g, true, Transform::from_scale(HIDDEN), Part::Arrow(f));
    }
    for k in 0..LOCKS {
        let mut g = Geo::new();
        g.ellipsoid_res(Vec3::ZERO, Vec3::new(0.15, 0.2, 0.1), hex(0x9affc0), 6, 4);
        add(kit, g, true, xyz(DOORS[2] as f32 + 0.28 + 0.44 * k as f32, 2.1, 3.48), Part::Gem(k));
    }
    let (b, l) = coffer();
    add(kit, b, false, Transform::from_translation(COFFER), Part::Gem(u8::MAX));
    add(kit, l, false, Transform::from_translation(COFFER + Vec3::new(0.0, 1.2, -0.85)), Part::Lid);
    let light = light_material(kit);
    let shine = kit.cached("templo-tesoro", || beam(hex(0xffd23f), 4.6, 2.3));
    // Surcos encendidos: losa → llamas, palanca → plataforma, losa → trampilla.
    for (k, c, from, to) in [(0, AMBER, Vec2::new(4.5, HIGH - 0.3), Vec2::new(3.5, 0.32)), (1, TEAL, Vec2::new(8.5, 0.95), Vec2::new(7.0, HIGH - 0.3)), (2, TEAL, Vec2::new(13.5, 0.32), Vec2::new(17.6, HIGH - 0.3))] {
        for lit in [false, true] {
            let mut g = Geo::new();
            let y = 0.5 * (from.y + to.y) + 0.72;
            let z = if lit { 0.0 } else { -0.03 };
            let c = if lit { lighten(c, 0.25) } else { mix(c, hex(0x5a3f2a), 0.72) };
            let path = [from, Vec2::new(from.x, y), Vec2::new(to.x, y), to].map(|p| p.extend(z));
            for w in path.windows(2) {
                g.tube(w, 0.055, c);
            }
            for p in [from, to] {
                g.cylinder_z(p.extend(z), 0.13, 0.05, c);
            }
            add(kit, g, lit, Transform::IDENTITY, if lit { Part::Vein(k) } else { Part::Gem(u8::MAX) });
        }
    }
    kids.push(kit.commands.spawn((Mesh3d(shine), MeshMaterial3d(light), Transform::from_scale(HIDDEN), NotShadowCaster, Part::Shine)).id());
    kids
}

/// Centro del disco de cada tótem.
fn totem_at(f: usize) -> Vec3 {
    if f == 0 { Vec3::new(30.4, HIGH + 1.35, -SET + 0.15) } else { Vec3::new(30.4, 1.55, 0.2) }
}

/// Encuadre: los dos pisos enteros y algo más de una sala de ancho.
fn frame(x: f32) -> (Vec3, Vec3, f32) {
    let look = Vec3::new(x, 1.75, -0.55);
    (look + Vec3::new(0.0, 14.1, 16.4), look, 0.6)
}

pub fn plugin(app: &mut App) {
    install(app, MinigameId::CoopTwoLevelTemple, setup, play);
}

fn setup(mut kit: Kit, session: Res<Session>, lobby: Res<Lobby>, mut rig: ResMut<CameraRig>) {
    let root = scene_root(&mut kit);
    let s = Temple::new([rand::random_range(0..4), rand::random_range(0..4)]);
    let mut kids = scenery(&mut kit);
    kids.extend(machinery(&mut kit));
    for i in 0..session.len().min(2) {
        let e = player(&mut kit, &session, i, Transform::from_translation(spot(i, s.who[i].at, 0.0)).with_rotation(Quat::from_rotation_y(0.6)).with_scale(Vec3::splat(0.96)), Anim::Idle);
        name_over(&mut kit, e, i, &session, 2.0);
        // Aro de su color a los pies: se le encuentra de un vistazo.
        let mut g = Geo::new();
        g.lathe(Vec3::Y * 0.035, &[(0.56, 0.0), (0.38, 0.0)], 30, PLAYER_COLORS[i]);
        let glow = kit.mats.glow.clone();
        let ring = kit.geo(g, &glow, Transform::IDENTITY);
        kit.commands.entity(ring).insert(NotShadowCaster);
        kit.adopt(e, &[ring]);
        kids.push(e);
    }
    kit.adopt(root, &kids);
    let (eye, look, fov) = frame(6.4);
    rig.cut_to(eye, look, fov);
    kit.commands.insert_resource(Ruins { s, guides: [Guide::new(lobby.difficulty), Guide::new(lobby.difficulty)], seen: [0.0; 2], camera: 6.4 });
}

/// Lo que se le dice a cada uno en su móvil.
fn hint(s: &Temple, f: usize) -> &'static str {
    if s.lost[f] > 0.0 {
        return "¡Al foso! Vuelves enseguida";
    }
    if s.won.is_some() {
        return "¡Sois ricos!";
    }
    match (s.room(), f) {
        (0, 0) if s.flames => "Pisa la losa dorada: apaga las llamas de abajo",
        (0, 0) if s.lift < 1.0 => "Espera: tu pareja te sube el puente con la palanca",
        (0, 1) if s.flames => "¡Quema! Espera a que apaguen las llamas",
        (0, 1) if !s.lever => "Ve a la palanca y pulsa ¡USAR!",
        (1, 0) if matches!(s.boulder, Boulder::Groove(_)) => if s.trap { "¡Trampilla abierta! Empuja la roca" } else { "Empuja la roca hacia la trampilla" },
        (1, 1) if matches!(s.boulder, Boulder::Groove(_)) => "Quédate en la losa turquesa: abre la trampilla de arriba",
        (1, 1) if s.boulder != Boulder::Down => "¡Cuidado ahí abajo!",
        (2, _) => "Pisa a la vez el símbolo que enseña el OTRO piso",
        (3, _) if s.turns[f] >= TURNS => "¡Lo tuyo ya está! Anima a tu pareja",
        (3, _) => "¡A la manivela! Púlsala sin parar",
        _ => "¡A la puerta! Se abre cuando lleguéis los dos",
    }
}

fn react(kit: &mut Kit, table: &mut Table, s: &Temple, e: Event) {
    let c = &mut kit.commands;
    match e {
        Event::FlamesOut => {
            sfx(c, Sfx::Puff);
            sfx(c, Sfx::Good);
            for k in 0..ROWS {
                smoke(kit, spot(1, Vec2::new(3.5, k as f32 + 0.5), 0.5), hex(0x9a8f88), 0.5);
            }
            pop_text(kit, spot(1, Vec2::new(4.0, 2.0), 2.0), "¡Apagadas!", 36.0, AMBER, 1.3);
        }
        Event::Lever => {
            sfx(c, Sfx::Crumble);
            table.rig.shake = 0.25;
            jolt(kit, 1);
            pop_text(kit, spot(0, Vec2::new(7.0, 2.4), 1.6), "¡Arriba el puente!", 36.0, TEAL, 1.4);
        }
        Event::Trap(open) => {
            sfx(c, if open { Sfx::Bell } else { Sfx::Land });
        }
        Event::Drop => {
            sfx(c, Sfx::Whoosh);
        }
        Event::Wall => {
            table.rig.shake = 0.55;
            let at = spot(1, find(1, b'X'), 0.6);
            burst(kit, at, hex(0xd98a5a), 20, 0.17, 3.6);
            smoke(kit, at, hex(0xd8bd98), 1.0);
            sfx(&mut kit.commands, Sfx::Crumble);
            sfx(&mut kit.commands, Sfx::Quake);
            pop_text(kit, at + Vec3::Y * 1.6, "¡Muro abierto!", 40.0, AMBER, 1.4);
            (0..2).for_each(|i| jolt(kit, i));
        }
        Event::Lock(n) => {
            sfx(c, Sfx::Note(n));
            sfx(c, Sfx::Good);
            for f in 0..2 {
                let m = &s.who[f];
                burst(kit, spot(f, m.at, 0.6), hex(0x9affc0), 14, 0.1, 2.6);
                kit.commands.write_message(Buzz(f, Haptic::Good));
            }
            pop_text(kit, Vec3::new(27.0, 3.6, 0.0), if n < LOCKS { "¡Cerrojo 1 de 2!" } else { "¡Runas gemelas!" }, 42.0, hex(0x2fbf62), 1.4);
        }
        Event::Door(k) => {
            sfx(c, Sfx::Crumble);
            table.rig.shake = 0.3;
            for f in 0..2 {
                smoke(kit, spot(f, Vec2::new(DOORS[k] as f32 + 0.5, 2.5), 0.2), hex(0xdcc7a0), 0.6);
                kit.commands.write_message(Buzz(f, Haptic::Turn));
            }
            shout(&mut kit.commands, ["¡Sala 2!", "¡Sala 3!", "¡El cofre!"][k], [AMBER, TEAL, GOLD][k], 1.0);
        }
        Event::Fell(f) => {
            sfx(c, Sfx::Splash);
            burst(kit, spot(f, s.who[f].at, -0.8), hex(0x8fd0a8), 12, 0.13, 3.2);
            jolt(kit, f);
        }
        Event::Burnt(f) => {
            sfx(c, Sfx::Zap);
            pop_text(kit, spot(f, s.who[f].at, 2.2), "¡Ay, ay, ay!", 32.0, hex(0xff6a3a), 0.9);
            burst(kit, spot(f, s.who[f].at, 0.5), hex(0xff8a2a), 8, 0.1, 2.0);
            jolt(kit, f);
        }
        Event::Crank(f) => {
            sfx(c, Sfx::Dice);
            burst(kit, spot(f, find(f, b'K'), 1.2), hex(0xffe08a), 5, 0.06, 1.6);
        }
        Event::Chest => {
            table.rig.shake = 0.5;
            sfx(c, Sfx::Fanfare);
            hooray(kit, COFFER + Vec3::Y * 3.0);
            burst(kit, COFFER + Vec3::Y * 1.6, hex(0xffc93a), 40, 0.14, 5.5);
            shout(&mut kit.commands, "¡TESORO!", GOLD, 1.8);
            for i in 0..2 {
                kit.commands.write_message(Buzz(i, Haptic::Turn));
            }
        }
    }
}

fn play(mut kit: Kit, mut table: Table, mut r: ResMut<Ruins>, mut actors: Query<(&Actor, &mut Transform, &mut AvatarAnim), Without<Part>>, mut parts: Query<(&Part, &mut Transform, &mut Visibility)>) {
    let r = &mut *r;
    let (t, dt) = (table.t(), table.dt());
    let pressed = table.pressed();
    let (mut stick, mut act) = ([Vec2::ZERO; 2], [false; 2]);
    let live = r.s.won.is_none() && t < LIMIT;
    if live {
        for f in 0..2 {
            (stick[f], act[f]) = if table.bot(f) { r.guides[f].drive(&r.s, f, dt) } else { (table.stick(f), pressed.contains(&f)) };
        }
    }
    let next = fresh(r.s.show);
    // Pasos cortos: nadie cruza un muro en un tirón.
    let steps = (dt / 0.02).ceil().max(1.0) as usize;
    let mut events = vec![];
    for k in 0..steps {
        events.extend(r.s.step(stick, if k == 0 { act } else { [false; 2] }, next, t, dt / steps as f32));
    }
    for e in events {
        react(&mut kit, &mut table, &r.s, e);
    }
    let s = &r.s;
    for (a, mut at, mut anim) in &mut actors {
        let f = a.0.min(1);
        let m = &s.who[f];
        if s.lost[f] > 0.0 {
            let k = 0.9 - s.lost[f];
            at.translation = spot(f, m.at, 0.6 * k - 6.0 * k * k);
            anim.play(Anim::Tumble);
            continue;
        }
        let y = if tile(f, cell(m.at)) == b'P' { 0.05 } else { 0.0 };
        m.pose(&mut at, &mut anim, y);
        at.translation = spot(f, m.at, y);
        if s.won.is_some() {
            anim.play(Anim::Party);
            at.rotation = at.rotation.slerp(Quat::IDENTITY, 0.15);
        } else if t >= LIMIT {
            anim.play(Anim::Sad);
        } else if m.stun <= 0.0 && s.room() == 3 && s.turns[f] > 0 && m.vel.length() < 0.8 && s.usable(f) {
            anim.play(Anim::Pump);
        }
        r.seen[f] = if m.vel.length() > 0.5 { t } else { r.seen[f] };
    }
    for (p, mut at, mut seen) in &mut parts {
        let mut show = |on: bool| { seen.set_if_neq(if on { Visibility::Inherited } else { Visibility::Hidden }); };
        let ease = 1.0 - (-9.0 * dt).exp();
        match *p {
            Part::Plate(f) => {
                let down = s.on_plate(f) || (f == 0 && !s.flames);
                let y = spot(f, Vec2::ZERO, if down { -0.06 } else { 0.03 }).y;
                at.translation.y += (y - at.translation.y) * ease;
            }
            Part::Flame(k) => {
                let beat = 1.0 + 0.16 * (t * 13.0 + k as f32 * 2.1).sin() + 0.08 * (t * 29.0 + k as f32).sin();
                let want = if s.flames { Vec3::new(1.0, beat, 1.0) } else { HIDDEN };
                at.scale = at.scale.lerp(want, 1.0 - (-14.0 * dt).exp());
            }
            Part::Lever => at.rotation = at.rotation.slerp(Quat::from_rotation_z(if s.lever { -0.75 } else { 0.75 }), ease),
            Part::Lift => at.translation.y = HIGH - 1.9 * (1.0 - s.lift * s.lift * (3.0 - 2.0 * s.lift)),
            Part::Boulder => match s.boulder {
                Boulder::Groove(x) => {
                    at.translation = spot(0, Vec2::new(x, 2.5), ROCK);
                    at.rotation = Quat::from_rotation_z(-(x - ROCK_FROM) / ROCK);
                }
                Boulder::Falling(k) => {
                    // Cae, sale por la boca y rueda hasta el muro.
                    let wall = find(1, b'X');
                    at.translation = if k < 0.45 {
                        spot(0, Vec2::new(ROCK_HOLE, 2.5), ROCK - 18.0 * k * k)
                    } else {
                        let u = ((k - 0.45) / (TUMBLE - 0.45)).min(1.0);
                        let (a, b) = (Vec3::new(ROCK_HOLE, 1.3, 0.1), Vec3::new(ROCK_HOLE - 0.35, ROCK, 2.5));
                        if u < 0.6 { let v = u / 0.6; a.lerp(b, v) + Vec3::Y * (0.5 * v * (1.0 - v)) } else { b.lerp(Vec3::new(wall.x - 0.2, ROCK, 2.5), (u - 0.6) / 0.4) }
                    };
                    at.rotation = Quat::from_rotation_z(-k * 9.0) * Quat::from_rotation_x(k * 5.0);
                }
                Boulder::Down => {
                    // Se aparta a un rincón: por ahí hay que pasar.
                    let to = Vec3::new(18.45, ROCK, 0.62);
                    at.translation = at.translation.lerp(to, 1.0 - (-6.0 * dt).exp());
                }
            },
            Part::Leaf(side) => at.rotation = at.rotation.slerp(Quat::from_rotation_z(if s.trap { side * 1.45 } else { 0.0 }), ease),
            Part::Cracked => show(s.boulder != Boulder::Down),
            Part::Door(k, f) => {
                let y = spot(f, Vec2::ZERO, if s.doors[k] { -2.05 } else { 0.0 }).y;
                at.translation.y += (y - at.translation.y) * (1.0 - (-5.0 * dt).exp());
            }
            Part::Totem(f, k) => {
                show(s.show[f] == k && s.locks < LOCKS);
                at.scale = Vec3::splat(1.05 + 0.06 * (t * 4.0).sin());
            }
            Part::Rune(f, k) => {
                let on = s.rune(f) == Some(k);
                show(on);
                let good = on && k == s.show[1 - f];
                at.scale = Vec3::splat(if good { 1.0 + 0.1 * (t * 14.0).sin() } else { 0.85 });
            }
            Part::Gem(k) if k < LOCKS => at.scale = at.scale.lerp(if s.locks > k { Vec3::ONE } else { HIDDEN }, ease),
            Part::Gem(_) => {}
            Part::Crank(f) => at.rotation = at.rotation.slerp(Quat::from_rotation_z(-(s.turns[f] as f32) * 1.05), ease),
            Part::Lid => {
                // Con cada vuelta cruje un poco; al final se abre del todo.
                let half = 0.035 * (s.turns[0] + s.turns[1]) as f32;
                at.rotation = at.rotation.slerp(Quat::from_rotation_x(-if s.won.is_some() { 1.75 } else { half }), 1.0 - (-6.0 * dt).exp());
            }
            Part::Shine => {
                let k = s.won.map_or(0.0, |w| ((t - w) * 2.0).min(1.0));
                *at = Transform::from_translation(COFFER + Vec3::Y * 1.1).with_rotation(Quat::from_rotation_y(t * 0.7) * Quat::from_rotation_x(PI)).with_scale(Vec3::splat(k.max(1e-3)));
            }
            Part::Vein(k) => show([!s.flames, s.lever, s.trap][k]),
            Part::Arrow(f) => {
                // Las runas no se chivan: hay que mirar el otro piso.
                let to = match s.goal(f) {
                    _ if s.won.is_some() || s.room() == 2 => None,
                    Goal::Push => match s.boulder { Boulder::Groove(x) => Some((Vec2::new(x, 2.5), 1.3)), _ => None },
                    Goal::Use(p) => Some((p, if s.room() == 3 { 2.1 } else { 1.7 })),
                    Goal::Reach(p) => Some((p, 1.1)),
                }.filter(|(p, _)| p.distance(s.who[f].at) > 0.8);
                match to {
                    Some((p, y)) => {
                        at.translation = spot(f, p, y + 0.16 * (t * 5.0).sin());
                        at.rotation = Quat::from_rotation_y(0.5 * (t * 2.4).sin());
                        at.scale = Vec3::splat(0.85);
                    }
                    None => at.scale = HIDDEN,
                }
            }
        }
    }
    // La cámara acompaña a los dos; al final se acerca al cofre.
    let x = (s.who[0].at.x + s.who[1].at.x) / 2.0;
    r.camera += (x.clamp(6.4, COLS as f32 - 6.0) - r.camera) * (1.0 - (-2.2 * dt).exp());
    if s.won.is_some() {
        table.rig.speed = 2.6;
        table.rig.aim(Vec3::new(37.2, 7.6, 13.0), Vec3::new(37.4, 2.6, 0.0), 0.56);
    } else {
        let (eye, look, fov) = frame(r.camera);
        table.rig.speed = 6.0;
        table.rig.aim(eye, look, fov);
    }
    table.clock(format!("{}", (LIMIT - s.won.unwrap_or(t)).max(0.0).ceil()));
    for f in 0..2 {
        table.score(f, if s.won.is_some() { "¡Cofre!".into() } else if s.room() == 3 { format!("Cofre {}/{TURNS}", s.turns[f]) } else { format!("Sala {} de 3", s.room() + 1) });
        let ready = s.usable(f) && live;
        table.joystick(f, hint(s, f), live, Some(("¡USAR!", ready)));
    }
    if s.won.is_some_and(|w| t > w + 2.8) || (s.won.is_none() && t > LIMIT + 1.4) {
        if let Some(w) = s.won {
            table.record_pair(w);
        }
        let (rank, detail) = verdict(s);
        table.finish_coop(rank, detail);
    }
}

pub fn miniature(kit: &mut Kit, kids: &mut Vec<Entity>) -> (Vec3, Vec3, f32, Color) {
    kids.extend(scenery(kit));
    kids.extend(machinery(kit));
    for (i, (f, p, yaw, anim)) in [(0, Vec2::new(4.5, 3.4), 0.9, Anim::Run), (1, Vec2::new(2.2, 2.6), 0.7, Anim::Fright)].into_iter().enumerate() {
        let at = spot(f, p, 0.0);
        kids.push(kit.avatar_playing(&dressed(i, [0, 5][i]), put(at.x, at.y, at.z, yaw, 1.15), anim, 0.4));
    }
    (Vec3::new(6.2, 8.4, 13.0), Vec3::new(5.4, 1.9, -0.6), 0.6, hex(0xbfe8c0))
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 1.0 / 60.0;

    fn walk(s: &mut Temple, f: usize, to: Vec2) {
        for _ in 0..600 {
            if s.who[f].at.distance(to) < 0.2 {
                return;
            }
            let mut stick = [Vec2::ZERO; 2];
            stick[f] = seek(s.who[f].at, if cell(s.who[f].at) == cell(to) { to } else { s.way(f, to).0 });
            s.step(stick, [false; 2], [1, 2], 0.0, DT);
        }
        panic!("no llega a {to}: {:?}", s.who[f].at);
    }

    fn wait(s: &mut Temple, seconds: f32) -> Vec<Event> {
        (0..(seconds / DT) as usize).flat_map(|_| s.step([Vec2::ZERO; 2], [false; 2], [1, 2], 0.0, DT)).collect()
    }

    #[test]
    fn both_floors_are_drawn_alike() {
        for floor in MAP {
            assert!(floor.iter().all(|r| r.len() == COLS));
            assert!(DOORS.iter().all(|d| floor[2].as_bytes()[*d] == b'D'));
        }
        for f in 0..2 {
            for k in b"abcdK" {
                assert_ne!(find(f, *k), Vec2::ZERO, "falta {} en el piso {f}", *k as char);
            }
        }
    }

    #[test]
    fn a_plate_upstairs_puts_out_the_fire_downstairs() {
        let mut s = Temple::new([0, 1]);
        // Con las llamas encendidas, abajo no se pasa: se sale rebotado.
        let mut burnt = 0;
        for _ in 0..180 {
            burnt += s.step([Vec2::ZERO, Vec2::X], [false; 2], [1, 2], 0.0, DT).iter().filter(|e| **e == Event::Burnt(1)).count();
        }
        assert!(burnt > 0 && s.who[1].at.x < 3.2);
        walk(&mut s, 0, find(0, b'P'));
        assert!(!s.flames);
        walk(&mut s, 1, find(1, b'L'));
        // Y la palanca de abajo sube el puente de arriba.
        assert!(s.hole(0, (6, 2)) && !s.way(0, Vec2::new(9.3, 2.5)).1);
        assert!(s.step([Vec2::ZERO; 2], [false, true], [1, 2], 0.0, DT).contains(&Event::Lever));
        wait(&mut s, 1.0);
        assert!(!s.hole(0, (6, 2)) && s.way(0, Vec2::new(9.3, 2.5)).1);
        // La puerta espera a los dos.
        walk(&mut s, 1, Vec2::new(9.3, 2.5));
        wait(&mut s, 0.5);
        assert!(!s.doors[0]);
        walk(&mut s, 0, Vec2::new(9.3, 2.5));
        assert!(s.doors[0]);
    }

    #[test]
    fn the_boulder_needs_the_plate_below_and_opens_the_wall_below() {
        let mut s = Temple::new([0, 1]);
        s.doors[0] = true;
        s.who[0].at = Vec2::new(12.0, 2.5);
        s.who[1].at = Vec2::new(12.0, 2.5);
        let push = |s: &mut Temple, n: usize| (0..n).for_each(|_| { s.step([Vec2::X, Vec2::ZERO], [false; 2], [1, 2], 0.0, DT); });
        push(&mut s, 400);
        assert_eq!(s.boulder, Boulder::Groove(ROCK_STOP), "la trampilla cerrada la para");
        assert!(s.solid(1, (19, 2)));
        walk(&mut s, 1, find(1, b'P'));
        assert!(s.trap);
        // Si se baja de la losa, se vuelve a cerrar; al volver, se abre otra vez.
        walk(&mut s, 1, Vec2::new(14.5, 2.5));
        assert!(!s.trap);
        walk(&mut s, 1, find(1, b'P'));
        push(&mut s, 120);
        wait(&mut s, TUMBLE + 0.1);
        assert!(s.boulder == Boulder::Down && !s.solid(1, (19, 2)) && !s.hole(0, (18, 2)));
    }

    #[test]
    fn twin_runes_only_count_together() {
        let mut s = Temple::new([2, 0]);
        s.doors = [true, true, false];
        s.who[0].at = find(0, b'a');
        s.who[1].at = find(1, b'a');
        wait(&mut s, 1.0);
        assert_eq!(s.locks, 0, "cada uno pisa la del otro piso, no la suya");
        s.who[1].at = find(1, b'c');
        assert!(wait(&mut s, 0.5).contains(&Event::Lock(1)));
        assert_eq!(s.show, [1, 2]);
    }

    /// Dos CPU juntas hasta el cofre, tras `chaos` segundos de palancas a lo loco.
    fn run(level: Difficulty, chaos: f32) -> f32 {
        let mut s = Temple::new([rand::random_range(0..4), rand::random_range(0..4)]);
        let mut g = [Guide::new(level), Guide::new(level)];
        let (mut t, mut wild) = (0.0, [Vec2::ZERO; 2]);
        while s.won.is_none() && t < 200.0 {
            t += DT;
            let (mut stick, mut act) = ([Vec2::ZERO; 2], [false; 2]);
            for f in 0..2 {
                if t < chaos {
                    if rand::random::<f32>() < 0.03 {
                        wild[f] = Vec2::from_angle(rand::random::<f32>() * TAU) + Vec2::X * 0.4;
                    }
                    (stick[f], act[f]) = (wild[f], rand::random::<f32>() < 0.1);
                } else {
                    (stick[f], act[f]) = g[f].drive(&s, f, DT);
                }
            }
            let next = fresh(s.show);
            s.step(stick, act, next, t, DT);
        }
        assert!(s.won.is_some(), "atascados: {s:?}");
        t
    }

    #[test]
    fn nobody_can_ever_be_locked_in() {
        for k in 0..60 {
            run(Difficulty::Hard, k as f32 * 1.5);
        }
    }

    #[test]
    fn two_bots_get_a_fair_mark() {
        let times = |level| { let mut v: Vec<f32> = (0..60).map(|_| run(level, 0.0)).collect(); v.sort_by(f32::total_cmp); v };
        let [easy, medium, hard] = [Difficulty::Easy, Difficulty::Medium, Difficulty::Hard].map(times);
        println!("fácil {:.1} {:.1} {:.1}  medio {:.1} {:.1} {:.1}  difícil {:.1} {:.1} {:.1}", easy[3], easy[30], easy[56], medium[3], medium[30], medium[56], hard[3], hard[30], hard[56]);
        let ranks = |v: &[f32], r: &[Rank]| v.iter().filter(|t| r.contains(&Rank::below(**t, BARS))).count();
        assert!(ranks(&medium, &[Rank::B, Rank::C]) >= 54, "{medium:?}");
        assert!(ranks(&hard, &[Rank::A]) >= 40, "{hard:?}");
        assert!(easy[30] > medium[30] && medium[30] > hard[30]);
    }
}
