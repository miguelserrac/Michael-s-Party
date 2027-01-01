//! Batalla Naval Exprés: dos mares de cuatro por cuatro, tres barquitos y mucha pólvora.

use std::f32::consts::{PI, TAU};

use super::decor::*;
use super::shared::*;
use super::table::*;
use super::*;
use crate::avatar::{Anim, AvatarAnim};
use crate::booth::dressed;
use crate::network::{Pad, Square};
use crate::props;
use crate::textures::Tex;

const SIDE: usize = 4;
const CELLS: usize = SIDE * SIDE;
/// Lo que ocupa cada barco de la flota.
const FLEET: [usize; 3] = [2, 2, 1];
const PLACE: f32 = 8.0;
/// Segundos para disparar; al agotarse, el cañón elige solo.
const TURN: f32 = 4.0;
const FLIGHT: f32 = 0.85;
const RESULT: f32 = 0.65;
/// Tope de la batalla, sin contar la colocación.
const LIMIT: f32 = 68.0;

/// El mar de un jugador: sus barcos y los disparos que ha recibido.
#[derive(Clone, Debug, Default)]
struct Sea {
    ships: Vec<Vec<usize>>,
    shots: [bool; CELLS],
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Shot {
    Water,
    Hit,
    /// Hundido, y cuál.
    Sunk(usize),
}

impl Sea {
    fn at(&self, cell: usize) -> Option<usize> {
        self.ships.iter().position(|s| s.contains(&cell))
    }

    /// Tamaño del siguiente barco por colocar.
    fn missing(&self) -> Option<usize> {
        let pairs = self.ships.iter().filter(|s| s.len() == 2).count();
        if pairs < 2 { Some(2) } else if self.ships.len() < FLEET.len() { Some(1) } else { None }
    }

    /// Barcos posibles con la proa en `cell`: derecha, abajo, izquierda y arriba.
    fn options(&self, cell: usize, size: usize) -> Vec<Vec<usize>> {
        if self.at(cell).is_some() {
            return vec![];
        }
        if size == 1 {
            return vec![vec![cell]];
        }
        let (r, c) = (cell / SIDE, cell % SIDE);
        [(c + 1 < SIDE, 1), (r + 1 < SIDE, SIDE as i32), (c > 0, -1), (r > 0, -(SIDE as i32))]
            .into_iter()
            .filter(|(fits, _)| *fits)
            .map(|(_, d)| (cell as i32 + d) as usize)
            .filter(|other| self.at(*other).is_none())
            .map(|other| vec![cell, other])
            .collect()
    }

    /// Toque al colocar: en agua pone el siguiente barco; sobre uno propio, lo gira y, cuando ya
    /// ha dado la vuelta entera, lo recoge.
    fn tap(&mut self, cell: usize) -> bool {
        if cell >= CELLS {
            return false;
        }
        if let Some(k) = self.at(cell) {
            let old = self.ships.remove(k);
            let turns = self.options(old[0], old.len());
            let next = turns.iter().position(|s| *s == old).map_or(0, |p| p + 1);
            if old.len() > 1 && next < turns.len() {
                self.ships.insert(k, turns[next].clone());
            }
            return true;
        }
        let Some(size) = self.missing() else { return false };
        match self.options(cell, size).into_iter().next() {
            Some(ship) => {
                self.ships.push(ship);
                true
            }
            None => false,
        }
    }

    /// Coloca al azar lo que falte.
    fn fill(&mut self, mut dice: impl FnMut(usize) -> usize) {
        while let Some(size) = self.missing() {
            let all: Vec<Vec<usize>> = (0..CELLS).flat_map(|c| self.options(c, size)).collect();
            if all.is_empty() {
                // Solo pasaría con un mar imposible: se empieza de nuevo antes que esperar.
                self.ships.clear();
                continue;
            }
            self.ships.push(all[dice(all.len()) % all.len()].clone());
        }
    }

    fn sunk(&self, k: usize) -> bool {
        self.ships[k].iter().all(|c| self.shots[*c])
    }

    fn afloat(&self) -> usize {
        (0..self.ships.len()).filter(|k| !self.sunk(*k)).count()
    }

    fn hits(&self) -> usize {
        self.ships.iter().flatten().filter(|c| self.shots[**c]).count()
    }

    /// `None` si ahí ya se había disparado.
    fn shoot(&mut self, cell: usize) -> Option<Shot> {
        if cell >= CELLS || self.shots[cell] {
            return None;
        }
        self.shots[cell] = true;
        Some(match self.at(cell) {
            Some(k) if self.sunk(k) => Shot::Sunk(k),
            Some(_) => Shot::Hit,
            None => Shot::Water,
        })
    }

    /// Lo que sabe quien dispara, sin mirar los barcos enteros: busca junto a lo tocado y, si no
    /// hay nada a medias, prueba en damero.
    fn hunt(&self, level: Difficulty, mut dice: impl FnMut() -> f32) -> usize {
        let free: Vec<usize> = (0..CELLS).filter(|c| !self.shots[*c]).collect();
        let hurt: Vec<usize> = (0..self.ships.len()).filter(|k| !self.sunk(*k)).flat_map(|k| self.ships[k].iter().copied().filter(|c| self.shots[*c])).collect();
        let beside: Vec<usize> = free.iter().copied().filter(|c| hurt.iter().any(|h| touching(*c, *h))).collect();
        let odd: Vec<usize> = free.iter().copied().filter(|c| (c / SIDE + c % SIDE) % 2 == 1).collect();
        let clever = dice() < by_level(level, [0.55, 0.85, 1.0]);
        let from = if clever && !beside.is_empty() { &beside } else if clever && !odd.is_empty() { &odd } else { &free };
        from.get((dice() * from.len() as f32) as usize).or(free.first()).copied().unwrap_or(0)
    }
}

fn touching(a: usize, b: usize) -> bool {
    (a / SIDE).abs_diff(b / SIDE) + (a % SIDE).abs_diff(b % SIDE) == 1
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Stage {
    Place,
    Aim,
    Fly { cell: usize },
    Show,
    /// Gana ese bando, o nadie.
    Over(Option<usize>),
}

/// La batalla, sin escena. `seas[k]` es el mar del duelista `k`.
#[derive(Clone, Debug)]
struct Battle {
    seas: [Sea; 2],
    stage: Stage,
    since: f32,
    /// A quién le toca.
    turn: usize,
    fired: [u32; 2],
    /// Segundos de batalla.
    t: f32,
}

#[derive(Default, Debug)]
struct Events {
    started: bool,
    /// Se le acabó el tiempo y dispara el cañón solo.
    late: bool,
    landed: Option<(usize, Shot)>,
    turned: bool,
}

impl Battle {
    fn new(first: usize) -> Self {
        Self { seas: Default::default(), stage: Stage::Place, since: 0.0, turn: first, fired: [0; 2], t: 0.0 }
    }

    fn enter(&mut self, s: Stage) {
        (self.stage, self.since) = (s, 0.0);
    }

    fn fire(&mut self, k: usize, cell: usize) -> bool {
        if self.stage != Stage::Aim || self.turn != k || cell >= CELLS || self.seas[1 - k].shots[cell] {
            return false;
        }
        self.fired[k] += 1;
        self.enter(Stage::Fly { cell });
        true
    }

    fn step(&mut self, dt: f32) -> Events {
        let mut ev = Events::default();
        self.since += dt;
        if self.stage != Stage::Place {
            self.t += dt;
        }
        match self.stage {
            Stage::Place => {
                let ready = self.seas.iter().all(|s| s.missing().is_none());
                // Un respiro para girar el último barco.
                if self.since >= PLACE || (ready && self.since > 3.0) {
                    self.seas.iter_mut().for_each(|s| s.fill(|n| rand::random_range(0..n)));
                    self.enter(Stage::Aim);
                    ev.started = true;
                }
            }
            Stage::Aim if self.t >= LIMIT => {
                let hits = [self.seas[1].hits(), self.seas[0].hits()];
                self.enter(Stage::Over(match hits[0].cmp(&hits[1]) { std::cmp::Ordering::Equal => None, o => Some(usize::from(o.is_lt())) }));
            }
            Stage::Aim if self.since >= TURN => {
                let cell = self.seas[1 - self.turn].hunt(Difficulty::Easy, rand::random);
                ev.late = self.fire(self.turn, cell);
            }
            Stage::Fly { cell } if self.since >= FLIGHT => {
                let shot = self.seas[1 - self.turn].shoot(cell).unwrap_or(Shot::Water);
                ev.landed = Some((cell, shot));
                self.enter(Stage::Show);
                // Si da, repite; si no, turno del rival.
                if shot == Shot::Water {
                    self.turn = 1 - self.turn;
                    ev.turned = true;
                }
            }
            Stage::Show if self.since >= RESULT => {
                match (0..2).find(|k| self.seas[*k].afloat() == 0) {
                    Some(k) => self.enter(Stage::Over(Some(1 - k))),
                    None => self.enter(Stage::Aim),
                }
            }
            _ => {}
        }
        ev
    }
}

// ---------------------------------------------------------------- Escena

/// Lado de cada casilla y centro de cada mar.
const STEP: f32 = 1.3;
const MID: f32 = 3.35;
const SEA_Z: f32 = 0.1;

fn cell_at(k: usize, cell: usize) -> Vec3 {
    let x = if k == 0 { -MID } else { MID };
    Vec3::new(x + (cell % SIDE) as f32 * STEP - 1.5 * STEP, 0.0, SEA_Z + (cell / SIDE) as f32 * STEP - 1.5 * STEP)
}

/// Islote de cada duelista, por fuera de su mar.
fn islet(k: usize) -> Vec3 {
    Vec3::new(if k == 0 { -7.75 } else { 7.75 }, 0.55, 0.9)
}

fn muzzle(k: usize) -> Vec3 {
    islet(k) + Vec3::new(if k == 0 { 0.8 } else { -0.8 }, 1.1, 1.5)
}

#[derive(Resource)]
struct Waters {
    pair: [usize; 2],
    battle: Battle,
    guns: [Entity; 2],
    reticle: Entity,
    beacons: [Entity; 2],
    fog: Vec<(Entity, Vec3, f32)>,
    kick: [f32; 2],
    /// Lo que tarda la CPU en decidirse.
    wait: f32,
    placed: [f32; 2],
    ended: Option<(f32, Option<usize>)>,
    root: Entity,
}

pub fn plugin(app: &mut App) {
    install(app, MinigameId::MiniBattleship, setup, play);
}

/// Barquito de una o dos casillas, con la proa hacia +X.
fn boat(size: usize, c: Color) -> Geo {
    let mut g = Geo::new();
    let l = if size == 1 { 0.5 } else { 1.12 };
    let w = 0.36;
    g.tex(Tex::Wood).surface(
        26,
        10,
        false,
        |u, v| {
            // Casco: se estrecha hacia la proa y sube un poco en las puntas.
            let x = -l + 2.0 * l * u;
            let q = x / l;
            let half = w * (1.0 - (0.5 + 0.5 * q).powi(4)).max(0.0).sqrt() * (0.86 + 0.14 * (1.0 - q * q));
            let a = PI * (1.0 - v);
            let rise = 0.1 * q * q;
            Vec3::new(x, 0.3 + rise - a.sin() * 0.34, a.cos() * half)
        },
        |p, _| if p.y > 0.2 { CREAM } else { c },
    );
    g.tex(Tex::Wood).block(Vec3::new(-l * 0.22, 0.25, 0.0), Vec3::new(l * 0.62, 0.03, w * 0.72), OAK);
    // Cabina con ventanas, chimenea y bandera.
    let cab = -l * 0.3;
    g.tex(Tex::Plain).rounded_box(Vec3::new(cab, 0.45, 0.0), Vec3::new(0.2, 0.19, 0.2), 0.05, hex(0xfffaf0));
    g.rounded_box(Vec3::new(cab, 0.66, 0.0), Vec3::new(0.25, 0.04, 0.25), 0.03, c);
    for s in [-1.0f32, 1.0] {
        g.ellipsoid_res(Vec3::new(cab, 0.48, s * 0.2), Vec3::new(0.08, 0.08, 0.02), hex(0x6fc8f0), 10, 6);
    }
    g.tex(Tex::Metal).cylinder(Vec3::new(cab, 0.8, 0.0), 0.07, 0.14, 0.02, COAL).cylinder(Vec3::new(cab, 0.85, 0.0), 0.075, 0.03, 0.01, GOLD);
    if size == 2 {
        g.capsule(Vec3::new(0.42, 0.28, 0.0), Vec3::new(0.42, 0.42, 0.0), 0.13, 0.12, hex(0x6a7486));
        g.capsule(Vec3::new(0.42, 0.44, 0.0), Vec3::new(0.86, 0.54, 0.0), 0.06, 0.05, COAL);
    } else {
        g.capsule(Vec3::new(0.16, 0.3, 0.0), Vec3::new(0.16, 0.8, 0.0), 0.02, 0.02, WALNUT);
        g.tex(Tex::Cloth).prism(&[Vec2::new(0.0, 0.0), Vec2::new(0.26, 0.08), Vec2::new(0.0, 0.2)], 0.015, xyz(0.17, 0.6, 0.0), c);
    }
    g
}

fn ship_pose(k: usize, ship: &[usize]) -> Transform {
    let a = cell_at(k, ship[0]);
    let b = cell_at(k, *ship.last().unwrap_or(&ship[0]));
    let d = b - a;
    // En la tele siempre de lado o de frente, nunca con la proa hacia el fondo.
    let yaw = if d.z.abs() > 0.1 { -PI / 2.0 } else if k == 0 { 0.0 } else { PI };
    Transform::from_translation((a + b) / 2.0).with_rotation(Quat::from_rotation_y(yaw))
}

/// Cañón de barco, apuntando a +X.
fn gun(c: Color) -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Metal).lathe(Vec3::ZERO, &[(0.0, -0.45), (0.2, -0.42), (0.3, -0.25), (0.28, 0.1), (0.22, 0.75), (0.28, 0.82), (0.28, 0.98), (0.17, 1.0), (0.15, 0.7), (0.0, 0.7)], 24, hex(0x3d4456));
    g.torus(Vec3::Y * 0.02, 0.295, 0.04, GOLD).torus(Vec3::Y * 0.42, 0.265, 0.035, c);
    let mut out = Geo::new();
    out.append(&g, Transform::from_rotation(Quat::from_rotation_z(-PI / 2.0)));
    out
}

fn scenery(kit: &mut Kit, c: [Color; 2]) -> Vec<Entity> {
    let set = kit.scenery("mini_battleship", tint(&c), || {
        let mut g = Geo::new();
        for (k, c) in c.into_iter().enumerate() {
            let x = if k == 0 { -MID } else { MID };
            let h = SIDE as f32 * STEP / 2.0;
            // Marco de madera flotante del color de su dueño, con farolas en las esquinas.
            for s in [-1.0f32, 1.0] {
                g.tex(Tex::Wood).rounded_box(Vec3::new(x, 0.1, SEA_Z + s * (h + 0.13)), Vec3::new(h + 0.26, 0.13, 0.13), 0.05, c);
                g.rounded_box(Vec3::new(x + s * (h + 0.13), 0.1, SEA_Z), Vec3::new(0.13, 0.13, h + 0.1), 0.05, c);
                for z in [-1.0f32, 1.0] {
                    let at = Vec3::new(x + s * (h + 0.13), 0.0, SEA_Z + z * (h + 0.13));
                    g.tex(Tex::Wood).cylinder(at + Vec3::Y * 0.3, 0.17, 0.36, 0.05, CREAM);
                    g.tex(Tex::Lamp).ball(at + Vec3::Y * 0.78, 0.15, hex(0xffd35a));
                }
            }
            // Corcheras: cuerda con boyas blancas y rojas.
            for j in 1..SIDE {
                let o = j as f32 * STEP - h;
                for q in 0..13 {
                    let p = -h + 2.0 * h * (q as f32 + 0.5) / 13.0;
                    let tint = if q % 2 == 0 { Color::WHITE } else { lighten(c, 0.25) };
                    g.tex(Tex::Plain).ellipsoid_res(Vec3::new(x + p, 0.05, SEA_Z + o), Vec3::new(0.15, 0.055, 0.055), tint, 10, 6);
                    g.ellipsoid_res(Vec3::new(x + o, 0.05, SEA_Z + p), Vec3::new(0.055, 0.055, 0.15), tint, 10, 6);
                }
            }
            // Islote con su fuerte, su bandera y su palmera.
            let at = islet(k);
            let s = if k == 0 { -1.0f32 } else { 1.0 };
            g.tex(Tex::Sand).ellipsoid(at + Vec3::new(s * 0.3, -0.62, 0.0), Vec3::new(1.55, 0.62, 2.7), hex(0xf4d9a0));
            g.tex(Tex::Masonry).rounded_box(muzzle(k) + Vec3::new(s * 0.1, -0.85, 0.0), Vec3::new(0.62, 0.42, 0.6), 0.08, hex(0xd8c8b0));
            for q in 0..3 {
                g.rounded_box(muzzle(k) + Vec3::new(s * (0.6 - 0.5 * q as f32), -0.36, 0.52), Vec3::new(0.14, 0.12, 0.1), 0.03, hex(0xe8dac4));
            }
            g.append(&props::palm(0.35 * s), put(at.x + s * 0.8, -0.1, -0.9, 0.4 * s, 0.95));
            g.append(&props::palm(-0.2 * s), put(at.x + s * 1.3, -0.2, -0.3, 1.8 * s, 0.75));
            g.append(&props::barrel(c), put(at.x + s * 0.95, 0.0, 1.9, 0.4, 0.62));
            g.append(&flag(c, 2.6), put(at.x - s * 0.1, -0.05, -1.3, if k == 0 { 0.0 } else { PI }, 1.0));
            // Balas apiladas.
            for (dx, dy, dz) in [(0.0f32, 0.0f32, 0.0f32), (0.32, 0.0, 0.0), (0.16, 0.0, 0.28), (0.16, 0.26, 0.1)] {
                g.tex(Tex::Metal).ball(Vec3::new(at.x - s * (0.5 - dx), 0.05 + dy, 2.35 + dz), 0.16, COAL);
            }
            g.append(&props::rock(hex(0xa8a4a0), k as f32), put(at.x - s * 0.9, -0.1, 3.3, 0.0, 0.7));
        }
        // Muelle de la grada, al fondo.
        for k in 0..15 {
            g.tex(Tex::Wood).block(Vec3::new(-4.9 + 0.7 * k as f32, 0.5, PIER), Vec3::new(0.33, 0.07, 0.95), mix(hex(0xb8804c), hex(0xdca868), dice(k)));
        }
        for k in 0..6 {
            for z in [-0.8f32, 0.8] {
                let x = -4.9 + 1.96 * k as f32;
                g.tex(Tex::Bark).capsule(Vec3::new(x, -0.4, PIER + z), Vec3::new(x, 0.75 + if z < 0.0 { 1.5 } else { 0.0 }, PIER + z), 0.12, 0.11, WALNUT);
            }
        }
        bunting(&mut g, Vec3::new(-4.9, 2.2, PIER - 0.8), Vec3::new(0.0, 2.2, PIER - 0.8), 0.45);
        bunting(&mut g, Vec3::new(0.0, 2.2, PIER - 0.8), Vec3::new(4.9, 2.2, PIER - 0.8), 0.45);
        // Islas del horizonte: faro, volcán dormido y pueblito.
        for (x, z, r, h) in [(-11.0f32, -11.0f32, 3.6f32, 1.5f32), (10.5, -12.5, 4.4, 2.0), (0.8, -21.0, 6.0, 2.6), (-22.0, -20.0, 6.5, 3.4), (22.0, -22.0, 7.0, 3.8)] {
            g.tex(Tex::Sand).ellipsoid(Vec3::new(x, -0.25, z), Vec3::new(r * 1.18, 0.5, r * 0.85), hex(0xf4d9a0));
            g.tex(Tex::Grass).ellipsoid(Vec3::new(x, -0.1, z), Vec3::new(r, h, r * 0.7), hex(0x7ccb55));
            for k in 0..5usize {
                let a = k as f32 * 1.3 + x;
                let d = 0.62 * r;
                g.append(&if k % 2 == 0 { props::palm(0.3 * a.sin()) } else { props::tree(hex(0x5fb84c), k as f32) }, put(x + a.cos() * d, h * 0.6, z + a.sin() * d * 0.6, a, 1.0 + 0.3 * dice(k)));
            }
        }
        g.append(&lighthouse(), put(-11.4, 1.0, -10.6, 0.3, 1.15));
        for k in 0..3usize {
            g.append(&house(1.3, 1.2, [CORAL, hex(0xffd36b), SKY][k], k), put(9.0 + 1.7 * k as f32, 1.45, -11.2 - 0.4 * k as f32, -0.2, 0.9));
        }
        for k in 0..8usize {
            let s = if k % 2 == 0 { 1.0f32 } else { -1.0 };
            g.append(&props::rock(hex(0x9a9690), k as f32), put(s * (10.5 + 3.0 * dice(k)), -0.15, -6.5 + 1.6 * k as f32, k as f32, 0.6 + 0.4 * dice(k + 3)));
        }
        g
    });
    let mut kids = vec![set];
    kids.push(water(kit, -0.02, Vec2::new(80.0, 60.0), 1.0));
    // Fondo de cada mar: un azul más claro, para que la cuadrícula se lea de lejos.
    for k in 0..2 {
        let tint = kit.material("batalla: fondo", Color::WHITE, |c| StandardMaterial { base_color: c.with_alpha(0.78), perceptual_roughness: 0.9, alpha_mode: AlphaMode::Blend, ..default() });
        let mut f = Geo::new();
        for c in 0..CELLS {
            let p = cell_at(k, c);
            let shade = if (c / SIDE + c % SIDE).is_multiple_of(2) { hex(0x3fb4e4) } else { hex(0x2a92cf) };
            f.block(Vec3::new(p.x, 0.012, p.z), Vec3::new(STEP / 2.0, 0.004, STEP / 2.0), shade);
        }
        let e = kit.geo(f, &tint, Transform::IDENTITY);
        kit.commands.entity(e).insert(NotShadowCaster);
        kids.push(e);
    }
    for k in 0..6usize {
        let at = Vec3::new(-14.0 + 5.6 * k as f32, 3.6 + 1.6 * dice(k), -7.0 - 3.0 * dice(k + 4));
        let e = kit.toy(gull(), Transform::from_translation(at));
        kit.commands.entity(e).insert(Cross { velocity: Vec3::X * (1.0 + dice(k + 2)), limit: 17.0 });
        kids.push(e);
    }
    // Veleros a lo lejos.
    for (k, (x, z)) in [(-5.0f32, -14.5f32), (6.0, -16.5), (15.0, -9.0)].into_iter().enumerate() {
        let mut v = Geo::new();
        v.append(&boat(2, PLAYER_COLORS[k + 2]), Transform::from_scale(Vec3::splat(1.5)));
        v.tex(Tex::Bark).capsule(Vec3::new(0.2, 0.4, 0.0), Vec3::new(0.2, 3.4, 0.0), 0.05, 0.04, WALNUT);
        v.tex(Tex::Cloth).prism(&[Vec2::new(0.0, 0.0), Vec2::new(1.4, 0.1), Vec2::new(0.0, 2.3)], 0.02, xyz(0.28, 1.0, 0.0), Color::WHITE);
        v.prism(&[Vec2::new(0.0, 0.0), Vec2::new(0.0, 1.9), Vec2::new(-1.0, 0.1)], 0.02, xyz(0.12, 1.0, 0.0), PLAYER_COLORS[k + 2]);
        let e = kit.toy(v, xyz(x, 0.0, z));
        kit.commands.entity(e).insert(Cross { velocity: Vec3::X * (0.35 + 0.1 * k as f32), limit: 20.0 });
        kids.push(e);
    }
    kids.extend(crate::sky::spawn(kit, hex(0xc6ecff), hex(0x3f9df0)));
    kids
}

const PIER: f32 = -5.0;

fn fleet(kit: &mut Kit, k: usize, ship: &[usize], who: usize, parent: Entity, wreck: bool) {
    let size = ship.len();
    let mesh = kit.cached_kind(if size == 1 { "batalla: bote" } else { "batalla: barco" }, who, || boat(size, PLAYER_COLORS[who % 8]));
    let toy = kit.mats.toy.clone();
    let mut at = ship_pose(k, ship);
    if wreck {
        // Medio hundido y escorado.
        at.translation.y -= 0.16;
        at.rotation *= Quat::from_rotation_x(0.45) * Quat::from_rotation_z(-0.24);
    }
    let from = at.translation - Vec3::Y * 1.2;
    let to = at.translation;
    let e = kit.commands.spawn((Mesh3d(mesh), MeshMaterial3d(toy), at, Toss { from, to, height: 0.35, spin: Vec3::ZERO, t: 0.0, seconds: 0.6, vanish: false })).id();
    kit.adopt(parent, &[e]);
}

fn setup(mut kit: Kit, session: Res<Session>, run: Res<Run>, mut rig: ResMut<CameraRig>) {
    let root = scene_root(&mut kit);
    let pair = run.duelists();
    let c = pair.map(|i| PLAYER_COLORS[i % 8]);
    let mut kids = scenery(&mut kit, c);
    for (k, i) in pair.into_iter().enumerate() {
        let s = if k == 0 { -1.0f32 } else { 1.0 };
        let at = islet(k);
        let e = player(&mut kit, &session, i, put(at.x - s * 0.2, 0.0, -0.05, -s * 0.8, 1.15), Anim::Idle);
        name_over(&mut kit, e, i, &session, 2.15);
        kids.push(e);
    }
    let xs = row(session.len().saturating_sub(2), 1.5);
    kids.extend(audience(&mut kit, &session, pair, |k| xyz(xs[k], 0.57, PIER)));
    let guns = [0, 1].map(|k| kit.toy(gun(c[k]), gun_pose(k, 0.0)));
    let reticle = target_ring(&mut kit, hex(0xff4a3c));
    kit.commands.entity(reticle).insert(Transform::from_scale(HIDDEN));
    // Flecha que dice a quién le toca.
    let beacons = [0, 1].map(|k| {
        let mut g = Geo::new();
        g.tex(Tex::Plain).cone(Vec3::ZERO, 0.42, 0.62, c[k]);
        let e = kit.toy(g, Transform::from_scale(HIDDEN));
        kit.commands.entity(e).insert(NotShadowCaster);
        e
    });
    // Niebla de guerra mientras se colocan los barcos.
    let mist = kit.mats.toy.clone();
    let puff = kit.cached("batalla: niebla", || {
        let mut g = Geo::new();
        g.tex(Tex::Plain).ellipsoid_res(Vec3::ZERO, Vec3::new(0.95, 0.42, 0.8), Color::WHITE, 18, 12);
        g.ellipsoid_res(Vec3::new(-0.5, 0.12, 0.25), Vec3::splat(0.42), Color::WHITE, 14, 10);
        g.ellipsoid_res(Vec3::new(0.35, 0.2, -0.1), Vec3::splat(0.5), Color::WHITE, 14, 10);
        g
    });
    let fog: Vec<(Entity, Vec3, f32)> = (0..2usize)
        .flat_map(|k| (0..CELLS).map(move |c| (k, c)))
        .map(|(k, c)| {
            let at = cell_at(k, c) + Vec3::new(0.3 * dice(c + 20) - 0.15, 0.5 + 0.2 * dice(c), 0.0);
            let e = kit.commands.spawn((Mesh3d(puff.clone()), MeshMaterial3d(mist.clone()), Transform::from_translation(at), NotShadowCaster)).id();
            (e, at, dice(c + k * 16) * TAU)
        })
        .collect();
    kids.extend(guns);
    kids.push(reticle);
    kids.extend(beacons);
    kids.extend(fog.iter().map(|f| f.0));
    kit.adopt(root, &kids);
    rig.cut_to(EYE, LOOK, FOV);
    let battle = Battle::new(rand::random_range(0..2));
    kit.commands.insert_resource(Waters { pair, battle, guns, reticle, beacons, fog, kick: [9.0; 2], wait: 1.0, placed: [1.0, 1.4], ended: None, root });
}

const EYE: Vec3 = Vec3::new(0.0, 11.4, 12.4);
const LOOK: Vec3 = Vec3::new(0.0, 0.0, -0.75);
const FOV: f32 = 0.65;

/// `kick`: segundos desde el último disparo.
fn gun_pose(k: usize, kick: f32) -> Transform {
    let s = if k == 0 { 1.0f32 } else { -1.0 };
    let back = 0.35 * (1.0 - kick / 0.4).clamp(0.0, 1.0);
    let q = Quat::from_rotation_y(if k == 0 { 0.0 } else { PI }) * Quat::from_rotation_z(0.6);
    Transform::from_translation(muzzle(k) + Vec3::new(-s * (0.35 + back), -0.25, 0.0)).with_rotation(q).with_scale(Vec3::splat(1.1))
}

/// Boya de agua o restos ardiendo, donde ha caído el disparo.
fn mark(kit: &mut Kit, root: Entity, at: Vec3, hit: bool) {
    let toy = kit.mats.toy.clone();
    let mesh = kit.cached(if hit { "batalla: tocado" } else { "batalla: agua" }, || {
        let mut g = Geo::new();
        if hit {
            for k in 0..4 {
                let a = k as f32 * 1.7;
                g.tex(Tex::Wood).block_q(Vec3::new(a.cos() * 0.24, 0.07, a.sin() * 0.22), Quat::from_rotation_y(a * 2.0), Vec3::new(0.26, 0.04, 0.07), mix(WALNUT, COAL, 0.4));
            }
            g.tex(Tex::Plain).torus(Vec3::Y * 0.05, 0.5, 0.055, hex(0xf0363c));
        } else {
            g.tex(Tex::Plain).torus(Vec3::Y * 0.04, 0.4, 0.04, Color::WHITE).torus(Vec3::Y * 0.03, 0.24, 0.025, hex(0xdff6ff));
            g.ball(Vec3::Y * 0.09, 0.14, Color::WHITE);
        }
        g
    });
    let e = kit.commands.spawn((Mesh3d(mesh), MeshMaterial3d(toy), Transform::from_translation(at), Bob { base: at, amp: 0.035, speed: 2.0, phase: at.x + at.z })).id();
    let mut kids = vec![e];
    if hit {
        flame(kit, at + Vec3::Y * 0.1, 0.95, 0.0, &mut kids);
    }
    kit.adopt(root, &kids);
}

fn play(mut kit: Kit, mut table: Table, mut s: ResMut<Waters>, mut actors: Query<(&Actor, &mut Transform, &mut AvatarAnim)>, mut tf: Query<&mut Transform, Without<Actor>>) {
    let s = &mut *s;
    let (n, t, dt, level, pair, root) = (table.n(), table.t(), table.dt(), table.level(), s.pair, s.root);
    let picks = table.picked();
    s.kick.iter_mut().for_each(|k| *k += dt);
    let mut fired = None;
    match s.battle.stage {
        Stage::Place => {
            for (k, i) in pair.into_iter().enumerate() {
                if table.bot(i) {
                    s.placed[k] -= dt;
                    if s.placed[k] <= 0.0 && s.battle.seas[k].missing().is_some() {
                        s.placed[k] = 0.7 + 0.8 * rand::random::<f32>();
                        s.battle.seas[k].tap(rand::random_range(0..CELLS));
                    }
                }
                for (_, cell) in picks.iter().filter(|p| p.0 == i) {
                    if s.battle.seas[k].tap(*cell as usize) {
                        sfx(&mut kit.commands, Sfx::Pop);
                        kit.commands.write_message(Buzz(i, Haptic::Good));
                    } else {
                        kit.commands.write_message(Buzz(i, Haptic::Bad));
                    }
                }
            }
        }
        Stage::Aim => {
            let k = s.battle.turn;
            let mut cell = picks.iter().find(|p| p.0 == pair[k]).map(|p| p.1 as usize);
            if table.bot(pair[k]) {
                s.wait -= dt;
                if s.wait <= 0.0 {
                    cell = Some(s.battle.seas[1 - k].hunt(level, rand::random));
                }
            }
            if let Some(c) = cell && s.battle.fire(k, c) {
                fired = Some((k, c));
            }
        }
        _ => {}
    }
    let shooter = s.battle.turn;
    let ev = s.battle.step(dt);
    if ev.late && let Stage::Fly { cell } = s.battle.stage {
        fired = Some((shooter, cell));
        pop_text(&mut kit, islet(shooter) + Vec3::Y * 3.0, "¡Se disparó solo!", 26.0, hex(0xffd35a), 1.0);
    }
    if ev.started {
        shout(&mut kit.commands, "¡Fuego!", CORAL, 1.1);
        sfx(&mut kit.commands, Sfx::Bell);
        s.wait = 0.9;
    }
    if let Some((k, cell)) = fired {
        s.kick[k] = 0.0;
        s.wait = 0.6 + 0.7 * rand::random::<f32>();
        let ball = kit.cached("batalla: bala", || {
            let mut g = Geo::new();
            g.tex(Tex::Metal).ball(Vec3::ZERO, 0.24, COAL);
            g
        });
        let toy = kit.mats.toy.clone();
        let to = cell_at(1 - k, cell);
        let e = kit.commands.spawn((Mesh3d(ball), MeshMaterial3d(toy), Transform::from_translation(muzzle(k)), Toss { from: muzzle(k), to, height: 4.2, spin: Vec3::new(5.0, 0.0, 3.0), t: 0.0, seconds: FLIGHT, vanish: true })).id();
        kit.adopt(root, &[e]);
        smoke(&mut kit, muzzle(k) + Vec3::Y * 0.3, Color::WHITE, 0.9);
        burst(&mut kit, muzzle(k) + Vec3::Y * 0.2, hex(0xffb03a), 10, 0.13, 4.0);
        sfx(&mut kit.commands, Sfx::Shot);
        table.rig.shake = 0.14;
        kit.commands.write_message(Buzz(pair[k], Haptic::Hit));
    }
    if let Some((cell, shot)) = ev.landed {
        let foe = 1 - shooter;
        let at = cell_at(foe, cell);
        // Columna de agua.
        splash(&mut kit, at);
        for j in 0..3 {
            burst(&mut kit, at + Vec3::Y * (0.3 + 0.7 * j as f32), Color::WHITE, 8, 0.2 - 0.04 * j as f32, 2.0 + 1.6 * j as f32);
        }
        sfx(&mut kit.commands, Sfx::Splash);
        mark(&mut kit, root, at, shot != Shot::Water);
        match shot {
            Shot::Water => {
                pop_text(&mut kit, at + Vec3::Y * 1.3, "¡Agua!", 32.0, hex(0xbfeaff), 0.9);
            }
            Shot::Hit => {
                boom(&mut kit, at + Vec3::Y * 0.3, 0.8);
                pop_text(&mut kit, at + Vec3::Y * 1.5, "¡Tocado!", 38.0, hex(0xffb03a), 1.0);
                jolt(&mut kit, pair[foe]);
                table.rig.shake = 0.28;
            }
            Shot::Sunk(k) => {
                boom(&mut kit, at + Vec3::Y * 0.3, 1.2);
                pop_text(&mut kit, at + Vec3::Y * 1.6, "¡Hundido!", 46.0, hex(0xff5a4a), 1.3);
                let ship = s.battle.seas[foe].ships[k].clone();
                fleet(&mut kit, foe, &ship, pair[foe], root, true);
                sfx(&mut kit.commands, Sfx::Crumble);
                jolt(&mut kit, pair[foe]);
                kit.commands.write_message(Buzz(pair[shooter], Haptic::Good));
                table.rig.shake = 0.4;
            }
        }
        if ev.turned {
            kit.commands.write_message(Buzz(pair[foe], Haptic::Turn));
        }
    }
    if s.ended.is_none() && let Stage::Over(w) = s.battle.stage {
        s.ended = Some((t, w));
        // Terminada la batalla, asoman los barcos que seguían a flote.
        for k in 0..2 {
            for j in 0..s.battle.seas[k].ships.len() {
                if !s.battle.seas[k].sunk(j) {
                    let ship = s.battle.seas[k].ships[j].clone();
                    fleet(&mut kit, k, &ship, pair[k], root, false);
                }
            }
        }
        match w {
            Some(k) => {
                hooray(&mut kit, islet(k) + Vec3::Y * 2.4);
                shout(&mut kit.commands, if s.battle.seas[1 - k].afloat() == 0 { "¡Flota hundida!" } else { "¡Se acabó la pólvora!" }, accent(pair[k]), 2.0);
            }
            None => shout(&mut kit.commands, "¡Tablas en alta mar!", GOLD, 2.0),
        }
        sfx(&mut kit.commands, Sfx::Fanfare);
    }
    // Niebla, retícula, cañones y flecha del turno.
    let stage = s.battle.stage;
    let clear = if stage == Stage::Place { 0.0 } else { (s.battle.t / 1.0).min(1.0) };
    for (e, at, phase) in &s.fog {
        if let Ok(mut p) = tf.get_mut(*e) {
            if clear >= 1.0 {
                p.set_if_neq(Transform::from_scale(HIDDEN));
            } else {
                let drift = Vec3::new((t * 0.7 + phase).sin() * 0.22, (t * 1.1 + phase).cos() * 0.08 + clear * 1.6, 0.0);
                *p = Transform::from_translation(*at + drift).with_scale(Vec3::splat((1.0 + 0.08 * (t * 1.3 + phase).sin()) * (1.0 - clear).max(1e-3)));
            }
        }
    }
    if let Ok(mut p) = tf.get_mut(s.reticle) {
        *p = match stage {
            Stage::Fly { cell } => Transform::from_translation(cell_at(1 - s.battle.turn, cell) + Vec3::Y * 0.12).with_scale(Vec3::splat(0.95 - 0.3 * s.battle.since)),
            _ => Transform::from_scale(HIDDEN),
        };
    }
    for k in 0..2 {
        if let Ok(mut p) = tf.get_mut(s.guns[k]) {
            p.set_if_neq(gun_pose(k, s.kick[k]));
        }
        if let Ok(mut p) = tf.get_mut(s.beacons[k]) {
            let on = stage == Stage::Aim && s.battle.turn == k;
            *p = if on { Transform::from_translation(muzzle(k) + Vec3::Y * (1.5 + 0.18 * (t * 7.0).sin())).with_rotation(Quat::from_rotation_x(PI)) } else { Transform::from_scale(HIDDEN) };
        }
    }
    // La cámara se inclina hacia el mar que está bajo fuego.
    let lean = match stage {
        Stage::Place | Stage::Over(_) => 0.0,
        Stage::Show => 0.0,
        _ => if s.battle.turn == 0 { 0.5 } else { -0.5 },
    };
    table.rig.speed = 1.6;
    table.rig.aim(EYE + Vec3::X * lean, LOOK + Vec3::X * lean * 0.6, FOV);

    let ended = s.ended;
    for (a, _, mut anim) in &mut actors {
        let Some(k) = pair.iter().position(|i| *i == a.0) else {
            anim.play(if ended.is_some() || stage == Stage::Show { Anim::Party } else if a.0 % 2 == 0 { Anim::Cheer } else { Anim::Wave });
            continue;
        };
        let mine = s.battle.turn == k;
        anim.play(match (ended, stage) {
            (Some((_, Some(w))), _) => if w == k { Anim::Party } else { Anim::Sad },
            (Some(_), _) | (_, Stage::Place) => Anim::Think,
            _ if s.kick[k] < 0.5 => Anim::Slam,
            (_, Stage::Fly { .. }) => if mine { Anim::LookUp } else { Anim::Fright },
            _ => if mine { Anim::Aim } else { Anim::Idle },
        });
    }
    // Marcador y mandos.
    table.clock(match stage {
        Stage::Place => format!("Colocad la flota · {}", (PLACE - s.battle.since).max(0.0).ceil()),
        Stage::Over(_) => "¡Alto el fuego!".into(),
        Stage::Aim => format!("Dispara {} · {}", table.session.name(pair[s.battle.turn]), (TURN - s.battle.since).max(0.0).ceil()),
        _ => format!("Quedan {} s", (LIMIT - s.battle.t).max(0.0).ceil()),
    });
    for (k, i) in pair.into_iter().enumerate() {
        let (sea, foe) = (&s.battle.seas[k], &s.battle.seas[1 - k]);
        let left = sea.afloat();
        table.score(i, match stage {
            Stage::Place => format!("{} de 3", sea.ships.len()),
            _ => format!("{left} {}", if left == 1 { "barco" } else { "barcos" }),
        });
        let shooting = stage == Stage::Aim && s.battle.turn == k;
        // Con el turno se ve el mar rival; el resto del tiempo, la flota propia.
        let cells: Vec<Square> = (0..CELLS)
            .map(|c| {
                if shooting {
                    return match (foe.shots[c], foe.at(c)) {
                        (true, Some(q)) => Square::new(if foe.sunk(q) { "Hundido" } else { "Tocado" }, "#e8323c").off(true),
                        (true, None) => Square::new("Agua", "#a9cfe6").off(true),
                        _ => Square::new("", "#2f86d8"),
                    };
                }
                match (sea.shots[c], sea.at(c)) {
                    (true, Some(_)) => Square::new("Tocado", "#e8323c").off(true),
                    (true, None) => Square::new("Agua", "#a9cfe6").off(true),
                    (_, Some(q)) => Square::new(if sea.ships[q].len() == 2 { "Barco" } else { "Bote" }, "#f7a928").lit(true),
                    _ => Square::new("", "#2f86d8"),
                }
            })
            .collect();
        let (text, hint) = match stage {
            Stage::Place => (
                match sea.missing() {
                    Some(2) => "Toca el agua para poner un barco de 2 casillas",
                    Some(_) => "Ahora, el bote de 1 casilla",
                    None => "¡Flota lista! Toca un barco para girarlo",
                }.to_string(),
                "Tu flota. ¡Que no te vean la pantalla!".to_string(),
            ),
            Stage::Aim if shooting => ("¡Te toca! Elige dónde disparar".into(), "Mar de tu rival. Si das, repites".into()),
            Stage::Over(_) => ("¡Fin de la batalla!".into(), "Así ha quedado tu flota".into()),
            _ => (if s.battle.turn == k { "¡Va por el aire!" } else { "Dispara tu rival. ¡Cruza los dedos!" }.into(), "Tu flota".into()),
        };
        table.pad(i, text, shooting || stage == Stage::Place, Pad::Grid { cols: SIDE as u8, cells, hint });
    }
    for i in (0..n).filter(|i| !pair.contains(i)) {
        table.score(i, "En el muelle");
        table.button(i, "¡Anima desde el muelle!", false);
    }
    if let Some((_, w)) = ended.filter(|e| t > e.0 + 2.8) {
        if let Some(k) = w && s.battle.seas[1 - k].afloat() == 0 {
            table.record(pair[k], s.battle.fired[k] as f32);
        }
        let detail = [0, 1].map(|k| {
            let hits = s.battle.seas[1 - k].hits();
            format!("{hits} {} en {} disparos", if hits == 1 { "acierto" } else { "aciertos" }, s.battle.fired[k])
        });
        table.run.finish(duel(n, pair, w, detail));
    }
}

pub fn miniature(kit: &mut Kit, kids: &mut Vec<Entity>) -> (Vec3, Vec3, f32, Color) {
    let c = [PLAYER_COLORS[0], PLAYER_COLORS[1]];
    kids.extend(scenery(kit, c));
    let root = kit.commands.spawn((Transform::IDENTITY, Visibility::default())).id();
    for k in 0..2 {
        kids.push(kit.toy(gun(c[k]), gun_pose(k, 9.0)));
    }
    // Un barco tocado, otro que huye y una columna de agua entre los dos.
    for (size, who, at, tilt) in [(2usize, 1usize, Vec3::new(3.0, 0.1, 1.2), 0.3f32), (2, 0, Vec3::new(-2.4, 0.05, 1.5), 0.0), (1, 1, Vec3::new(4.6, 0.05, -0.8), 0.0)] {
        kids.push(kit.toy(boat(size, c[who]), Transform::from_translation(at).with_rotation(Quat::from_rotation_y(if who == 0 { -0.3 } else { PI + 0.35 }) * Quat::from_rotation_z(tilt)).with_scale(Vec3::splat(1.7))));
    }
    let mut g = Geo::new();
    for k in 0..26usize {
        let q = k as f32 / 26.0;
        let a = k as f32 * 2.4;
        let r = 0.15 + 0.55 * q * q;
        g.tex(Tex::Plain).ball(Vec3::new(0.35 + a.cos() * r, 0.1 + 2.6 * q, 1.2 + a.sin() * r), 0.3 - 0.17 * q, mix(Color::WHITE, hex(0xaee6ff), dice(k)));
    }
    g.tex(Tex::Metal).ball(Vec3::new(1.0, 3.5, 0.6), 0.32, COAL);
    kids.push(kit.toy(g, Transform::IDENTITY));
    let mut fire = vec![];
    flame(kit, Vec3::new(3.3, 0.8, 1.2), 1.7, 0.0, &mut fire);
    kit.adopt(root, &fire);
    kids.push(root);
    kids.push(kit.avatar_playing(&dressed(0, 0), put(-4.6, 0.3, 0.2, 0.7, 1.35), Anim::Cheer, 0.2));
    (Vec3::new(0.3, 4.4, 9.4), Vec3::new(0.0, 1.0, 0.0), 0.62, hex(0x9fdcff))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sea(ships: &[&[usize]]) -> Sea {
        Sea { ships: ships.iter().map(|s| s.to_vec()).collect(), ..default() }
    }

    #[test]
    fn placing_never_leaves_the_grid_nor_overlaps() {
        let mut s = Sea::default();
        assert!(s.tap(3), "en la esquina, el barco se pone hacia abajo");
        assert_eq!(s.ships[0], [3, 7]);
        assert!(s.tap(0));
        assert_eq!(s.ships[1], [0, 1]);
        assert_eq!(s.missing(), Some(1));
        assert!(s.tap(15) && s.missing().is_none());
        assert!(!s.tap(10), "con la flota completa no caben más");
        assert!(!s.tap(99));
        // Tocar un barco lo gira; tras la última postura, lo recoge.
        assert!(s.tap(1));
        assert_eq!(s.ships[1], [0, 4]);
        assert!(s.tap(0));
        assert_eq!((s.ships.len(), s.missing()), (2, Some(2)));
    }

    #[test]
    fn whatever_you_leave_is_filled_at_random() {
        for seed in 0..400usize {
            let mut s = Sea::default();
            for k in 0..seed % 7 {
                s.tap((seed * 7 + k * 5) % CELLS);
            }
            let mut j = seed;
            s.fill(|n| { j = j * 31 + 17; j % n });
            let mut cells: Vec<usize> = s.ships.concat();
            let mut sizes: Vec<usize> = s.ships.iter().map(Vec::len).collect();
            sizes.sort();
            cells.sort();
            cells.dedup();
            assert_eq!((cells.len(), sizes), (5, vec![1, 2, 2]));
            assert!(s.ships.iter().filter(|s| s.len() == 2).all(|s| touching(s[0], s[1])));
        }
    }

    #[test]
    fn water_hit_and_sunk() {
        let mut s = sea(&[&[0, 1], &[8, 12], &[15]]);
        assert_eq!(s.shoot(5), Some(Shot::Water));
        assert_eq!(s.shoot(5), None, "ahí ya se disparó");
        assert_eq!(s.shoot(0), Some(Shot::Hit));
        // La CPU remata al lado de lo tocado.
        assert!([1, 4].contains(&s.hunt(Difficulty::Hard, || 0.4)));
        assert_eq!(s.shoot(1), Some(Shot::Sunk(0)));
        assert_eq!(s.shoot(15), Some(Shot::Sunk(2)));
        assert_eq!((s.afloat(), s.hits()), (1, 3));
    }

    #[test]
    fn a_hit_repeats_and_water_passes_the_turn() {
        let mut b = Battle::new(0);
        b.seas = [sea(&[&[0, 1], &[8, 12], &[15]]), sea(&[&[0, 1], &[8, 12], &[15]])];
        b.stage = Stage::Aim;
        assert!(!b.fire(1, 0), "no es su turno");
        let shoot = |b: &mut Battle, k, c| {
            assert!(b.fire(k, c));
            while b.stage != Stage::Aim && !matches!(b.stage, Stage::Over(_)) {
                b.step(0.05);
            }
        };
        shoot(&mut b, 0, 0);
        assert_eq!(b.turn, 0);
        shoot(&mut b, 0, 5);
        assert_eq!(b.turn, 1);
        for c in [0, 1, 8, 12, 15] {
            shoot(&mut b, 1, c);
        }
        assert_eq!(b.stage, Stage::Over(Some(1)));
        assert_eq!(b.fired, [2, 5]);
    }

    #[test]
    fn nobody_touches_anything_and_it_still_ends() {
        let mut b = Battle::new(1);
        let mut t = 0.0;
        while !matches!(b.stage, Stage::Over(_)) {
            b.step(0.05);
            t += 0.05;
            assert!(t < 85.0);
        }
    }

    #[test]
    fn robots_finish_in_time_and_share_the_wins() {
        for level in [Difficulty::Easy, Difficulty::Medium, Difficulty::Hard] {
            let (mut wins, mut secs, mut short) = ([0; 2], 0.0, 0);
            for g in 0..200 {
                let mut b = Battle::new(g % 2);
                b.since = PLACE;
                let mut wait = 0.9;
                while !matches!(b.stage, Stage::Over(_)) {
                    b.step(0.03);
                    if b.stage == Stage::Aim {
                        wait -= 0.03;
                        if wait <= 0.0 {
                            wait = 0.6 + 0.7 * rand::random::<f32>();
                            b.fire(b.turn, b.seas[1 - b.turn].hunt(level, rand::random));
                        }
                    }
                }
                if let Stage::Over(Some(k)) = b.stage {
                    wins[k] += 1;
                }
                secs += b.t;
                short += usize::from(b.t >= LIMIT);
            }
            println!("{level:?}: {wins:?} de 200, {:.1} s de batalla, {short} por tiempo", secs / 200.0);
            assert!(wins.iter().all(|w| *w >= 65), "{level:?}: {wins:?}");
        }
    }
}
