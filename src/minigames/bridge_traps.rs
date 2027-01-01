//! Puente de Trampillas: cinco tramos de dos carriles, un cañón muy hondo y alguien con los botones.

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

const LIMIT: f32 = 30.0;
const SEGMENTS: usize = 5;
/// Largo de cada tramo, con el travesaño firme que lo separa del siguiente.
const LEN: f32 = 3.3;
const BEAM: f32 = 0.3;
/// Ancho de cada carril.
const WIDE: f32 = 1.7;
const GOAL: f32 = LEN * SEGMENTS as f32;
const RUN: f32 = 2.6;
/// Lo que tiembla una trampilla antes de abrirse, y lo que tarda en cerrarse.
const WARN: f32 = 0.7;
const OPEN: f32 = 1.2;
const CYCLE: f32 = WARN + OPEN;
/// Segundos hasta volver a la salida, si quedan vidas.
const BACK: f32 = 1.5;
const RIVER: f32 = -17.0;

/// Segundos que tarda en recuperarse cada carga: con más gente, antes.
fn reload(h: usize) -> f32 {
    [1.5, 1.4, 1.3, 1.15, 1.0, 0.9, 0.8][h.clamp(1, 7) - 1]
}

/// Trampillas que puede tener listas a la vez: contra pocos, solo una, y así siempre queda
/// un carril por donde pasar.
fn charges(h: usize) -> f32 {
    if h < 4 { 1.0 } else { 2.0 }
}

/// Las veces que puede caer cada uno: cuando son pocos, alguna más.
fn lives(h: usize) -> u32 {
    if h < 3 { 3 } else { 2 }
}

/// Casilla del mando: la fila de arriba es el tramo más lejano, como en la tele.
fn cell(segment: usize, lane: usize) -> usize {
    (SEGMENTS - 1 - segment) * 2 + lane
}

/// Tramo y carril de una casilla.
fn spot(cell: usize) -> (usize, usize) {
    (SEGMENTS - 1 - cell / 2, cell % 2)
}

/// El puente, sin escena. Se avanza hacia -z, desde 0.
#[derive(Clone, Debug)]
struct Span {
    all: Vec<Mover>,
    solo: usize,
    lives: Vec<u32>,
    /// Segundos desde que cayó.
    fallen: Vec<Option<f32>>,
    /// Edad de cada trampilla activada.
    traps: [Option<f32>; SEGMENTS * 2],
    charge: f32,
    winner: Option<usize>,
    /// Caídas de toda la partida.
    falls: usize,
}

#[derive(Default, Debug)]
struct Events {
    opened: Vec<usize>,
    fell: Vec<usize>,
    back: Vec<usize>,
    /// Tramos superados en este instante.
    arrived: Option<usize>,
}

impl Span {
    fn new(n: usize, solo: usize) -> Self {
        let xs = row((n - 1).min(4), 0.8);
        let mut k = 0;
        let all = (0..n)
            .map(|i| {
                if i == solo {
                    return Mover { out: true, ..Mover::new(Vec2::splat(99.0)) };
                }
                k += 1;
                Mover { face: PI, ..Mover::new(Vec2::new(xs[(k - 1) % 4 % xs.len()], 0.7 + 0.8 * ((k - 1) / 4) as f32)) }
            })
            .collect();
        Self { all, solo, lives: vec![lives(n - 1); n], fallen: vec![None; n], traps: [None; SEGMENTS * 2], charge: 1.0, winner: None, falls: 0 }
    }

    /// Quien sigue corriendo ahora mismo.
    fn alive(&self) -> Vec<usize> {
        (0..self.all.len()).filter(|i| *i != self.solo && !self.all[*i].out).collect()
    }

    /// A quien aún le queda alguna vida.
    fn left(&self) -> usize {
        (0..self.all.len()).filter(|i| *i != self.solo && self.lives[*i] > 0).count()
    }

    fn press(&mut self, k: usize) -> bool {
        if self.charge < 1.0 || k >= self.traps.len() || self.traps[k].is_some() {
            return false;
        }
        self.charge -= 1.0;
        self.traps[k] = Some(0.0);
        true
    }

    /// ¿Hay suelo bajo ese punto cuando la trampilla `k` está abierta? Con un pie en el hueco
    /// ya se cae: ir justo por la raya de en medio no libra de nada.
    fn inside(k: usize, at: Vec2) -> bool {
        let (seg, lane) = spot(k);
        let into = -at.y - seg as f32 * LEN;
        let side = at.x * (lane as f32 * 2.0 - 1.0);
        (BEAM..LEN - BEAM).contains(&into) && side > -0.2
    }

    fn step(&mut self, sticks: &[Vec2], dt: f32) -> Events {
        let mut ev = Events::default();
        self.charge = (self.charge + dt / reload(self.all.len() - 1)).min(charges(self.all.len() - 1));
        for (k, t) in self.traps.iter_mut().enumerate() {
            if let Some(age) = t {
                let before = *age;
                *age += dt;
                if before < WARN && *age >= WARN {
                    ev.opened.push(k);
                }
                if *age >= CYCLE {
                    *t = None;
                }
            }
        }
        for i in self.alive() {
            self.all[i].drive(sticks[i], RUN, 12.0, dt);
        }
        jostle(&mut self.all, 0.27);
        for i in self.alive() {
            let m = &mut self.all[i];
            // En tierra firme hay más sitio que en el puente.
            let wide = if m.at.y > 0.0 { 2.6 } else { WIDE - 0.2 };
            m.at = m.at.clamp(Vec2::new(-wide, -GOAL - 1.5), Vec2::new(wide, 2.4));
            if -m.at.y >= GOAL {
                self.winner.get_or_insert(i);
                ev.arrived.get_or_insert(i);
                continue;
            }
            let at = m.at;
            // El último instante, mientras se cierra, ya se puede pisar.
            if (0..self.traps.len()).any(|k| self.traps[k].is_some_and(|a| (WARN..CYCLE - 0.2).contains(&a)) && Self::inside(k, at)) {
                m.out = true;
                self.lives[i] -= 1;
                self.falls += 1;
                self.fallen[i] = Some(0.0);
                ev.fell.push(i);
            }
        }
        for i in 0..self.all.len() {
            let Some(t) = &mut self.fallen[i] else { continue };
            *t += dt;
            if *t > BACK && self.lives[i] > 0 {
                self.fallen[i] = None;
                self.all[i] = Mover { face: PI, ..Mover::new(Vec2::new(0.9 * (i as f32 * 2.3).sin(), 1.0)) };
                ev.back.push(i);
            }
        }
        ev
    }

    /// `Some(true)`: gana quien lleva las trampillas.
    fn over(&self, t: f32) -> Option<bool> {
        if self.winner.is_some() { Some(false) } else if self.left() == 0 || t >= LIMIT { Some(true) } else { None }
    }

    /// La CPU de los botones: la trampilla bajo la que habrá más gente cuando se abra.
    fn trapper(&self, level: Difficulty, dice: impl Fn() -> f32) -> Option<usize> {
        let ahead = (WARN + 0.1) * by_level(level, [0.35, 0.75, 1.0]);
        let score = |k: usize| {
            let (seg, _) = spot(k);
            let sum: f32 = self
                .alive()
                .into_iter()
                .map(|i| {
                    let p = self.all[i].at + self.all[i].vel * ahead;
                    if !Self::inside(k, p) {
                        return 0.0;
                    }
                    // Mejor lejos de los travesaños: desde ahí no da tiempo a salir.
                    let into = -p.y - seg as f32 * LEN;
                    0.55 + 0.5 * (into.min(LEN - into) / (LEN / 2.0)) + seg as f32 * 0.07
                })
                .sum();
            sum + by_level(level, [0.7, 0.35, 0.12]) * dice()
        };
        let best = (0..self.traps.len()).filter(|k| self.traps[*k].is_none()).map(|k| (k, score(k))).max_by(|a, b| a.1.total_cmp(&b.1))?;
        (best.1 > 0.85).then_some(best.0)
    }

    /// La CPU que cruza: elige carril, amaga y, si algo tiembla, sale por donde quede más cerca.
    fn runner(&self, i: usize, t: f32, level: Difficulty) -> Vec2 {
        let me = self.all[i].at;
        let go = -me.y;
        let react = by_level(level, [0.38, 0.34, 0.31]) + 0.05 * (i as f32 * 3.1 + t.floor()).sin();
        let bad = |k: usize| self.traps[k].is_some_and(|a| a > react && a < CYCLE - 0.2);
        // Cada tramo le apetece un carril distinto, y a veces cambia de idea.
        let seg = ((go + BEAM) / LEN).floor().clamp(0.0, SEGMENTS as f32 - 1.0) as usize;
        let mood = (i as f32 * 5.3 + seg as f32 * 2.7 + (t * 0.55 + i as f32).floor() * 1.9).sin();
        let mut lane = usize::from(mood > 0.0);
        if go < -0.2 {
            // En la salida se abren en abanico.
            let wait = if t < 0.35 * (i % 4) as f32 { 0.0 } else { -1.0 };
            return Vec2::new((lane as f32 * 2.0 - 1.0) * 0.8 - me.x, wait);
        }
        let here = usize::from(me.x > 0.0);
        let into = go - seg as f32 * LEN;
        if into > BEAM && into < LEN - BEAM {
            if bad(cell(seg, here)) {
                let age = self.traps[cell(seg, here)].unwrap_or(0.0);
                let out = [LEN - BEAM + 0.05 - into, into - BEAM + 0.05, me.x.abs() + 0.25];
                // Si el otro carril también tiembla, por ahí no hay escapatoria.
                let other = bad(cell(seg, 1 - here));
                let exit = (0..3).filter(|k| *k < 2 || !other).min_by(|a, b| out[*a].total_cmp(&out[*b])).unwrap_or(0);
                // Con la trampilla ya abierta, da igual.
                return if age > WARN { Vec2::NEG_Y } else { [Vec2::NEG_Y, Vec2::Y, Vec2::X * (1.0 - 2.0 * here as f32)][exit] };
            }
            if bad(cell(seg, 1 - here)) {
                lane = here;
            }
        } else {
            // En el travesaño: si el carril está mal, al otro; si lo están los dos, esperar.
            let next = if into >= LEN - BEAM { seg + 1 } else { seg };
            if next < SEGMENTS {
                match [bad(cell(next, 0)), bad(cell(next, 1))] {
                    [true, true] => return Vec2::ZERO,
                    [true, false] => lane = 1,
                    [false, true] => lane = 0,
                    _ => {}
                }
                let x = (lane as f32 * 2.0 - 1.0) * 0.85;
                if bad(cell(next, here)) && me.x * x < 0.25 {
                    return Vec2::X * x.signum();
                }
            }
        }
        // Amagos: se frenan un instante para que la trampilla se abra en vano.
        let feint = (t * 1.7 + i as f32 * 2.2).sin() > by_level(level, [0.97, 0.86, 0.78]);
        let x = (lane as f32 * 2.0 - 1.0) * (0.75 + 0.2 * (i as f32).sin());
        Vec2::new((x - me.x).clamp(-0.9, 0.9), if feint { 0.25 } else { -1.0 })
    }
}

// ---------------------------------------------------------------- Escena

#[derive(Resource)]
struct Canyon {
    span: Span,
    /// Las dos hojas de cada trampilla y su aviso.
    flaps: Vec<[Entity; 2]>,
    alarms: Vec<Entity>,
    lever: Entity,
    wait: f32,
    /// Hace cuánto apretó un botón.
    slam: f32,
    lead: f32,
    /// Cuándo volvió cada uno a la salida.
    dropped: Vec<f32>,
    ended: Option<(f32, bool)>,
}

pub fn plugin(app: &mut App) {
    install(app, MinigameId::BridgeTraps, setup, play);
}

/// Estratos del cañón: bandas de ocres, rojos y cremas según la altura.
fn strata(p: Vec3) -> Color {
    let y = p.y + 0.5 * (p.x * 0.21).sin() + 0.35 * (p.z * 0.3 + p.x * 0.07).sin();
    let bands = [hex(0xd9774a), hex(0xf0b070), hex(0xc25a3c), hex(0xe89358), hex(0xf6cf98), hex(0xb84f3a), hex(0xdf8650)];
    let k = (y * 0.62).rem_euclid(7.0);
    let (a, b) = (bands[k as usize % 7], bands[(k as usize + 1) % 7]);
    mix(a, b, ((k.fract() - 0.78) / 0.22).clamp(0.0, 1.0))
}

/// Pared de roca escalonada, de cara a +Z.
fn cliff(g: &mut Geo, x: (f32, f32), y: (f32, f32), z: f32) {
    g.tex(Tex::Rock).surface(
        90,
        34,
        false,
        |u, v| {
            let px = x.0 + (x.1 - x.0) * u;
            let py = y.0 + (y.1 - y.0) * v;
            // Repisas: la pared sale hacia fuera cuanto más abajo, a saltos.
            let depth = (y.1 - py) / (y.1 - y.0);
            let ledge = (depth * 6.0).floor() / 6.0 * 2.6 + 0.35 * (depth * 6.0).fract();
            let rough = 0.55 * (px * 0.7).sin() + 0.4 * (px * 1.9 + py).sin() + 0.25 * (px * 4.3 - py * 1.7).sin();
            Vec3::new(px, py, z + ledge + rough * (depth * 9.0).min(1.0))
        },
        |p, n| mix(darken(strata(p), 0.3), strata(p), (0.55 + 0.6 * n.z).clamp(0.0, 1.0)),
    );
}

/// Águila que planea entre las paredes, hacia +X.
fn eagle() -> Geo {
    let mut g = Geo::new();
    let brown = hex(0x7a4a2c);
    g.tex(Tex::Plain).ellipsoid(Vec3::ZERO, Vec3::new(0.42, 0.12, 0.13), brown).ball(Vec3::new(0.42, 0.05, 0.0), 0.11, CREAM);
    g.cone(Vec3::new(0.52, 0.02, 0.0), 0.045, 0.09, GOLD);
    let flat = |yaw: f32, roll: f32| Quat::from_rotation_y(yaw) * Quat::from_rotation_x(-PI / 2.0 + roll);
    for s in [-1.0f32, 1.0] {
        let wing = [Vec2::new(-0.2, 0.0), Vec2::new(0.22, 0.0), Vec2::new(0.16, 0.7), Vec2::new(-0.05, 1.15), Vec2::new(-0.24, 0.8)].map(|p| Vec2::new(p.x, p.y * s));
        g.prism(&if s > 0.0 { wing } else { [wing[0], wing[4], wing[3], wing[2], wing[1]] }, 0.025, Transform::from_xyz(0.02, 0.05, 0.0).with_rotation(flat(0.0, 0.2 * s)), darken(brown, 0.12));
    }
    g.prism(&[Vec2::new(-0.75, -0.2), Vec2::new(-0.3, -0.07), Vec2::new(-0.3, 0.07), Vec2::new(-0.75, 0.2)], 0.02, Transform::from_rotation(flat(0.0, 0.0)), CREAM);
    g
}

/// Aguja de roca con la cima plana.
fn butte(g: &mut Geo, at: Vec3, r: f32, h: f32, seed: f32) {
    let mut b = Geo::new();
    b.tex(Tex::Rock).surface(
        30,
        22,
        true,
        |u, v| {
            let a = -u * TAU;
            let step = (v * 5.0).floor() / 5.0;
            let taper = 1.35 - 0.5 * step - 0.08 * (v * 5.0).fract();
            let rr = r * taper * (1.0 + 0.13 * (a * 3.0 + seed).sin() + 0.07 * (a * 7.0 + seed * 2.0 + v * 3.0).sin());
            Vec3::new(a.cos() * rr, v * h, a.sin() * rr)
        },
        |p, _| strata(p + at),
    );
    let top = r * 0.8;
    b.tex(Tex::Rock).ellipsoid(Vec3::Y * h, Vec3::new(top, 0.28, top), hex(0xe9a064));
    g.append(&b, Transform::from_translation(at));
}

fn board(k: usize) -> Color {
    mix(hex(0xb87a44), hex(0xe0a867), dice(k))
}

/// Media trampilla: tablas desde la bisagra hacia +X.
fn flap() -> Geo {
    let mut g = Geo::new();
    let long = LEN - 2.0 * BEAM - 0.06;
    for k in 0..6usize {
        let z = -long / 2.0 + (k as f32 + 0.5) * long / 6.0;
        g.tex(Tex::Wood).block(Vec3::new(WIDE / 4.0, -0.06, z), Vec3::new(WIDE / 4.0 - 0.015, 0.05, long / 12.0 - 0.025), board(k * 3 + 1));
    }
    g.tex(Tex::Metal);
    for z in [-long * 0.3, long * 0.3] {
        g.block(Vec3::new(0.2, 0.005, z), Vec3::new(0.18, 0.015, 0.05), hex(0x5b5560));
    }
    g
}

/// El puente quieto: travesaños, postes, sogas y farolillos.
fn bridge(g: &mut Geo) {
    for k in 0..=SEGMENTS {
        let z = -(k as f32) * LEN;
        g.tex(Tex::Wood).rounded_box(Vec3::new(0.0, -0.1, z), Vec3::new(WIDE + 0.3, 0.13, BEAM), 0.06, hex(0x8d5a34));
        // Las puntas, pintadas: ahí se está a salvo.
        g.tex(Tex::Plain).block(Vec3::new(0.0, 0.035, z), Vec3::new(WIDE, 0.012, BEAM * 0.55), CREAM);
        for s in [-1.0f32, 1.0] {
            let x = s * (WIDE + 0.16);
            g.tex(Tex::Bark).capsule(Vec3::new(x, -0.4, z), Vec3::new(x, 1.05, z), 0.1, 0.085, hex(0x8f5c38));
            g.tex(Tex::Plain).ball(Vec3::new(x, 1.12, z), 0.12, GOLD);
            g.tex(Tex::Cloth).torus(Vec3::new(x, 0.88, z), 0.1, 0.035, CREAM);
            if k < SEGMENTS {
                for (y, sag) in [(0.9f32, 0.2f32), (0.45, 0.14), (-0.12, 0.05)] {
                    let line: Vec<Vec3> = (0..=8).map(|j| { let q = j as f32 / 8.0; Vec3::new(x, y - sag * 4.0 * q * (1.0 - q), z - q * LEN) }).collect();
                    g.tex(Tex::Cloth).tube(&line, 0.035, hex(0xe8cf9c));
                }
                for j in 1..4 {
                    let q = j as f32 / 4.0;
                    g.tex(Tex::Cloth).capsule(Vec3::new(x, -0.12, z - q * LEN), Vec3::new(x, 0.9 - 0.8 * q * (1.0 - q), z - q * LEN), 0.018, 0.018, hex(0xd9bb82));
                }
                // Farolillo colgando a media soga.
                let at = Vec3::new(x + s * 0.02, 0.42, z - LEN / 2.0);
                g.tex(Tex::Lamp).ellipsoid_res(at, Vec3::new(0.12, 0.15, 0.12), [hex(0xffb83f), hex(0xff6f5a)][(k + (s > 0.0) as usize) % 2], 12, 8);
                g.tex(Tex::Wood).cylinder(at + Vec3::Y * 0.12, 0.07, 0.05, 0.01, WALNUT).cylinder(at - Vec3::Y * 0.18, 0.06, 0.04, 0.01, WALNUT);
            }
        }
    }
    // Sogas maestras por debajo.
    for s in [-0.9f32, 0.0, 0.9] {
        let line: Vec<Vec3> = (0..=12).map(|j| { let q = j as f32 / 12.0; Vec3::new(s * WIDE, -0.32 - 0.5 * 4.0 * q * (1.0 - q), -q * GOAL) }).collect();
        g.tex(Tex::Bark).tube(&line, 0.06, hex(0xb08a56));
    }
}

/// Puerta de piedra de la otra orilla, con su ídolo dorado encima.
fn gate(g: &mut Geo) {
    let z = -GOAL - 2.6;
    for s in [-1.0f32, 1.0] {
        g.append(&column(3.4, 0.5, hex(0xf0cf98)), xyz(s * 2.7, 0.0, z));
        g.append(&props::torch(), xyz(s * 2.05, 0.0, z + 0.9));
        g.append(&cactus(s), put(s * 6.6, 0.0, z - 1.0, s, 1.15));
        g.append(&props::rock(hex(0xd98a58), s), put(s * 8.2, 0.0, z + 1.2, 0.0, 1.2));
    }
    g.tex(Tex::Masonry).rounded_box(Vec3::new(0.0, 3.75, z), Vec3::new(3.7, 0.42, 0.75), 0.08, hex(0xe8bd80));
    g.rounded_box(Vec3::new(0.0, 4.3, z), Vec3::new(2.7, 0.24, 0.6), 0.08, hex(0xf3d6a2));
    for k in 0..7 {
        let x = -3.0 + k as f32;
        g.tex(Tex::Plain).prism(&[Vec2::new(-0.3, 0.2), Vec2::new(0.3, 0.2), Vec2::new(0.0, -0.22)], 0.08, xyz(x, 3.75, z + 0.77), [hex(0x2fa8a0), hex(0xd8443c)][k % 2]);
    }
    // Sol con cara.
    let gold = hex(0xffc93a);
    g.tex(Tex::Plain).cylinder_z(Vec3::new(0.0, 5.45, z), 0.72, 0.16, gold);
    for k in 0..12 {
        let a = k as f32 / 12.0 * TAU;
        g.prism(&[Vec2::new(-0.17, 0.0), Vec2::new(0.17, 0.0), Vec2::new(0.0, 0.42)], 0.14, Transform::from_xyz(a.cos() * 0.78, 5.45 + a.sin() * 0.78, z).with_rotation(Quat::from_rotation_z(a - PI / 2.0)), if k % 2 == 0 { hex(0xff9a2e) } else { gold });
    }
    for s in [-1.0f32, 1.0] {
        g.ellipsoid_res(Vec3::new(s * 0.24, 5.55, z + 0.17), Vec3::new(0.09, 0.12, 0.05), COAL, 10, 7);
    }
    let smile: Vec<Vec3> = (0..=8).map(|k| { let a = PI * (1.15 + 0.7 * k as f32 / 8.0); Vec3::new(a.cos() * 0.36, 5.5 + a.sin() * 0.36, z + 0.17) }).collect();
    g.tube(&smile, 0.04, COAL);
    checkers(g, Vec3::new(0.0, 0.0, -GOAL - 0.85), 8, 2, 0.45);
    bunting(g, Vec3::new(-6.0, 3.2, z + 0.4), Vec3::new(-2.9, 3.5, z + 0.6), 0.35);
    bunting(g, Vec3::new(2.9, 3.5, z + 0.6), Vec3::new(6.0, 3.2, z + 0.4), 0.35);
}

/// Balcón de quien lleva los botones.
const PERCH: Vec3 = Vec3::new(-5.3, 1.1, -GOAL * 0.58);

fn scenery(kit: &mut Kit) -> Vec<Entity> {
    let set = kit.scenery("bridge_traps", 0, || {
        let mut g = Geo::new();
        bridge(&mut g);
        gate(&mut g);
        // La otra orilla: farallón de estratos y meseta por arriba.
        cliff(&mut g, (-46.0, 46.0), (RIVER - 1.0, -0.12), -GOAL - 0.35);
        g.tex(Tex::Sand).surface(40, 16, false, |u, v| {
            let (x, z) = (-46.0 + 92.0 * u, -GOAL - 0.1 - 34.0 * v);
            let flat = ((x.abs() - 7.0) / 9.0).clamp(0.0, 1.0);
            Vec3::new(x, -0.05 + flat * (0.5 + 0.7 * (x * 0.35).sin() * (z * 0.3).cos()), z)
        }, |p, _| mix(hex(0xf6d6a0), hex(0xe9b478), 0.5 + 0.5 * (p.x * 0.4 + p.z * 0.6).sin()));
        // La orilla de salida.
        g.tex(Tex::Sand).block(Vec3::new(0.0, -0.75, 9.0), Vec3::new(30.0, 0.72, 8.75), hex(0xf0c88c));
        for s in [-1.0f32, 1.0] {
            g.tex(Tex::Rock).rounded_box(Vec3::new(s * 12.0, -2.0, 0.6), Vec3::new(8.0, 2.1, 1.5), 0.6, hex(0xcf7a4c));
            g.append(&props::barrel(hex(0xd8443c)), put(s * 3.4, 0.0, 1.5, s, 0.8));
            g.append(&cactus(s * 2.0), put(s * 4.8, 0.0, 0.9, s, 0.9));
            g.append(&props::flowers(hex(0xff7aa8), s), put(s * 2.9, 0.0, 0.7, 0.0, 1.0));
            // Agujas del cañón, de cerca a lejos.
            for (k, (x, z, r, h)) in [(8.4f32, -5.0f32, 1.5f32, 14.6f32), (13.5, -10.5, 2.3, 16.4), (20.0, -5.5, 2.8, 17.6), (28.0, -11.0, 3.6, 18.6)].into_iter().enumerate() {
                let x = x + if s > 0.0 { 1.3 } else { 0.0 };
                butte(&mut g, Vec3::new(s * x, RIVER, z), r, h, k as f32 * 1.7 + s);
                if k < 3 {
                    g.append(&if k % 2 == 0 { props::bush(hex(0x7fa84e), k as f32) } else { cactus(k as f32) }, put(s * x, RIVER + h + 0.15, z, k as f32, 0.9));
                }
            }
            // Mesas en el horizonte.
            for (k, (x, z, r, h)) in [(17.0f32, -34.0f32, 5.0f32, 9.0f32), (31.0, -40.0, 7.0, 12.0), (9.5, -47.0, 4.2, 7.5)].into_iter().enumerate() {
                butte(&mut g, Vec3::new(s * x + 2.0 * s.min(0.0), -1.0, z), r, h * (1.0 + 0.12 * s), k as f32 + s * 3.0);
            }
        }
        // Balcón de madera sobre un peñasco.
        butte(&mut g, Vec3::new(PERCH.x, RIVER, PERCH.z - 0.2), 1.5, PERCH.y - RIVER - 0.35, 4.0);
        g.tex(Tex::Wood).rounded_box(PERCH - Vec3::Y * 0.1, Vec3::new(1.35, 0.1, 1.05), 0.05, OAK);
        for s in [-1.0f32, 1.0] {
            g.tex(Tex::Bark).capsule(PERCH + Vec3::new(s * 1.2, -0.1, -0.9), PERCH + Vec3::new(s * 1.2, 2.5, -0.9), 0.08, 0.07, WALNUT);
        }
        g.tex(Tex::Stripes).block_q(PERCH + Vec3::new(0.0, 2.6, -0.3), Quat::from_rotation_x(0.22), Vec3::new(1.5, 0.05, 1.0), Color::WHITE);
        // Pupitre de mandos con sus diez luces.
        g.tex(Tex::Metal).rounded_box(PERCH + Vec3::new(0.25, 0.32, 0.72), Vec3::new(0.62, 0.32, 0.2), 0.06, hex(0x4c5a6a));
        for k in 0..10usize {
            g.tex(Tex::Lamp).ball(PERCH + Vec3::new(-0.12 + 0.18 * (k % 5) as f32, 0.6 - 0.14 * (k / 5) as f32, 0.9), 0.05, [hex(0xff4a4a), hex(0x59e07a)][(k * 7 / 3) % 2]);
        }
        g
    });
    let mut kids = vec![set];
    // Cascadas por el farallón, y el río.
    let fall = kit.mats.waterfall.clone();
    for (x, w) in [(9.6f32, 1.7f32), (-13.0, 2.3), (21.0, 1.6)] {
        let mut f = Geo::new();
        f.tex(Tex::Water).surface(10, 30, false, |u, v| Vec3::new(x - w + 2.0 * w * u, RIVER + (0.25 - RIVER) * v, -GOAL + 2.0 + 3.0 * (1.0 - v) - 2.6 * v.powi(8) + 0.12 * (u * 11.0).sin()), |_, _| Color::WHITE);
        // En rojo, lo que cae; en verde, la orilla, donde hace espuma. La textura baja con el agua.
        f.weigh(|p, _| Vec4::new(0.62, ((p.x - x) / w).abs().min(1.0) * 0.86, 0.0, 1.0));
        f.map_uv(|p| Vec2::new(p.x, p.y * 1.4));
        kids.push(kit.geo(f, &fall, Transform::IDENTITY));
        for k in 0..4 {
            let mut b = Geo::new();
            b.tex(Tex::Plain).ball(Vec3::ZERO, 0.9, Color::WHITE);
            let at = Vec3::new(x - w + 2.0 * w * (k as f32 + 0.5) / 4.0, RIVER + 0.1, -GOAL + 5.2);
            let e = kit.toy(b, Transform::from_translation(at));
            kit.commands.entity(e).insert(Bob { base: at, amp: 0.25, speed: 3.0, phase: k as f32 * 1.4 });
            kids.push(e);
        }
    }
    let river = water(kit, RIVER, Vec2::new(70.0, 14.0), 5.0);
    kit.commands.entity(river).insert(xyz(0.0, 0.0, -7.0));
    kids.push(river);
    for s in [-1.0f32, 1.0] {
        flame(kit, Vec3::new(s * 2.05, 1.25, -GOAL - 1.7), 0.9, 260_000.0, &mut kids);
    }
    for k in 0..5usize {
        let e = kit.toy(eagle(), put(-18.0 + 8.0 * k as f32, -3.0 + 7.0 * dice(k + 3), -6.0 - 9.0 * dice(k), 0.0, 1.3));
        kit.commands.entity(e).insert(Cross { velocity: Vec3::X * (1.6 + dice(k + 8)), limit: 24.0 });
        kids.push(e);
    }
    let balloon = kit.toy(blimp(hex(0xe85a4a)), xyz(12.0, 8.0, -26.0));
    kit.commands.entity(balloon).insert(Cross { velocity: Vec3::X * -0.5, limit: 26.0 });
    kids.push(balloon);
    kids.extend(crate::sky::spawn(kit, hex(0xffc58c), hex(0x5a7fd0)));
    kids.extend(flurry(kit, 40, hex(0xffe2b0), Vec3::new(8.0, 6.0, 9.0), 0.1, 0.028));
    kids
}

/// Postura de las dos hojas de una trampilla, abiertas `a` radianes.
fn hinge(k: usize, a: f32) -> [Transform; 2] {
    let (seg, lane) = spot(k);
    let z = -(seg as f32 + 0.5) * LEN;
    let x0 = if lane == 0 { -WIDE } else { 0.0 };
    [
        xyz(x0, 0.0, z).with_rotation(Quat::from_rotation_z(-a)),
        xyz(x0 + WIDE, 0.0, z).with_rotation(Quat::from_rotation_z(a) * Quat::from_rotation_y(PI)),
    ]
}

/// Las hojas de las diez trampillas y sus luces de aviso.
fn trapdoors(kit: &mut Kit) -> (Vec<[Entity; 2]>, Vec<Entity>) {
    let mesh = kit.cached("puente: hoja", flap);
    let toy = kit.mats.toy.clone();
    let flaps = (0..SEGMENTS * 2).map(|k| hinge(k, 0.0).map(|t| kit.commands.spawn((Mesh3d(mesh.clone()), MeshMaterial3d(toy.clone()), t)).id())).collect();
    let red = kit.material("aviso", hex(0xff3a2f), |c| StandardMaterial { base_color: c.with_alpha(0.6), unlit: true, alpha_mode: AlphaMode::Blend, ..default() });
    let alarm = kit.cached("puente: aviso", || {
        let mut g = Geo::new();
        g.block(Vec3::Y * 0.03, Vec3::new(WIDE / 2.0 - 0.06, 0.008, LEN / 2.0 - BEAM - 0.05), Color::WHITE);
        g
    });
    let alarms = (0..SEGMENTS * 2).map(|_| kit.commands.spawn((Mesh3d(alarm.clone()), MeshMaterial3d(red.clone()), Transform::from_scale(HIDDEN), NotShadowCaster)).id()).collect();
    (flaps, alarms)
}

fn lever() -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Metal).capsule(Vec3::ZERO, Vec3::Y * 0.55, 0.04, 0.035, hex(0xd8dce4));
    g.tex(Tex::Plain).ball(Vec3::Y * 0.6, 0.1, hex(0xf0434c));
    g
}

/// Cuánto avanza la cámara, según por dónde vaya cada uno.
fn follow(ahead: &[f32]) -> f32 {
    let (last, first) = ahead.iter().fold((f32::MAX, 0.0f32), |(a, b), x| (a.min(*x), b.max(*x)));
    (first.min(GOAL - 3.0) * 0.72).min(last + 0.4).max(0.0)
}

fn view(lead: f32) -> (Vec3, Vec3, f32) {
    let z = -lead;
    (Vec3::new(0.0, 5.7, z + 10.0), Vec3::new(0.0, 0.2, z - 6.0), 0.68)
}

fn setup(mut kit: Kit, session: Res<Session>, run: Res<Run>, mut rig: ResMut<CameraRig>) {
    let root = scene_root(&mut kit);
    let n = session.len();
    let span = Span::new(n, run.solo());
    let mut kids = scenery(&mut kit);
    for (i, m) in span.all.iter().enumerate() {
        let at = if i == span.solo { Transform::from_translation(PERCH + Vec3::new(0.2, 0.0, 0.0)) } else { put(m.at.x, 0.0, m.at.y, PI, 0.92) };
        let e = player(&mut kit, &session, i, at, Anim::Idle);
        name_over(&mut kit, e, i, &session, 2.1);
        kids.push(e);
    }
    let (flaps, alarms) = trapdoors(&mut kit);
    let lever = kit.toy(lever(), Transform::from_translation(PERCH + Vec3::new(0.25, 0.6, 0.72)));
    kids.extend(flaps.iter().flatten());
    kids.extend(&alarms);
    kids.push(lever);
    kit.adopt(root, &kids);
    let (eye, look, fov) = view(0.0);
    rig.cut_to(eye, look, fov);
    rig.speed = 2.6;
    kit.commands.insert_resource(Canyon { span, flaps, alarms, lever, wait: 0.9, slam: 9.0, lead: 0.0, dropped: vec![-9.0; n], ended: None });
}

fn play(mut kit: Kit, mut table: Table, mut s: ResMut<Canyon>, mut actors: Query<(&Actor, &mut Transform, &mut AvatarAnim)>, mut tf: Query<&mut Transform, Without<Actor>>) {
    let s = &mut *s;
    let (n, t, dt, level, solo) = (table.n(), table.t(), table.dt(), table.level(), s.span.solo);
    s.slam += dt;
    let live = s.ended.is_none();
    let picks = table.picked();
    if live {
        let mut keys: Vec<usize> = picks.iter().filter(|p| p.0 == solo).map(|p| p.1 as usize).collect();
        if table.bot(solo) {
            s.wait -= dt;
            if s.wait <= 0.0 && s.span.charge >= 1.0 && let Some(k) = s.span.trapper(level, rand::random) {
                keys.push(k);
                s.wait = by_level(level, [0.75, 0.5, 0.18]) * (0.6 + 0.8 * rand::random::<f32>());
            }
        }
        for k in keys {
            if s.span.press(k) {
                s.slam = 0.0;
                sfx(&mut kit.commands, Sfx::Tick);
                kit.commands.write_message(Buzz(solo, Haptic::Good));
                // Quien está encima lo nota en la mano.
                for i in s.span.alive().into_iter().filter(|i| Span::inside(k, s.span.all[*i].at)) {
                    kit.commands.write_message(Buzz(i, Haptic::Turn));
                }
            }
        }
        let sticks: Vec<Vec2> = (0..n).map(|i| if i == solo { Vec2::ZERO } else if table.bot(i) { s.span.runner(i, t, level) } else { table.stick(i) }).collect();
        let ev = s.span.step(&sticks, dt);
        for k in ev.opened {
            let (seg, lane) = spot(k);
            let at = Vec3::new((lane as f32 - 0.5) * WIDE, 0.0, -(seg as f32 + 0.5) * LEN);
            burst(&mut kit, at, hex(0xe8c79a), 10, 0.13, 2.4);
            sfx(&mut kit.commands, Sfx::Chop);
            table.rig.shake = 0.08;
        }
        for i in ev.fell {
            let at = s.span.all[i].at;
            let left = s.span.lives[i];
            pop_text(&mut kit, Vec3::new(at.x, 1.6, at.y), if left > 0 { "¡Aaah!" } else { "¡Adiooós!" }, 30.0, accent(i), 1.3);
            sfx(&mut kit.commands, Sfx::Whoosh);
            jolt(&mut kit, i);
        }
        for i in ev.back {
            s.dropped[i] = t;
            sfx(&mut kit.commands, Sfx::Land);
            kit.commands.write_message(Buzz(i, Haptic::Turn));
        }
        if let Some(won) = s.span.over(t) {
            s.ended = Some((t, won));
            let at = if won { PERCH + Vec3::Y * 2.6 } else { Vec3::new(0.0, 2.2, -GOAL - 0.8) };
            hooray(&mut kit, at);
            sfx(&mut kit.commands, Sfx::Fanfare);
            let (text, c) = if !won { ("¡Han cruzado!", MINT) } else if s.span.left() == 0 { ("¡Todos al hoyo!", PINK) } else { ("¡Se acabó el tiempo!", PINK) };
            shout(&mut kit.commands, text, c, 2.0);
        }
    }
    for k in 0..s.flaps.len() {
        let age = s.span.traps[k];
        let a = match age {
            None => 0.0,
            Some(a) if a < WARN => 0.05 * (a * 70.0).sin().abs() * (0.4 + a / WARN),
            Some(a) => (((a - WARN) / 0.13).min(1.0) * ((CYCLE - a) / 0.22).clamp(0.0, 1.0)) * 1.5,
        };
        for (e, at) in s.flaps[k].iter().zip(hinge(k, a)) {
            if let Ok(mut p) = tf.get_mut(*e) {
                p.set_if_neq(at);
            }
        }
        if let Ok(mut p) = tf.get_mut(s.alarms[k]) {
            let (seg, lane) = spot(k);
            let on = age.is_some_and(|a| a < WARN && (a * 11.0).fract() < 0.65);
            p.set_if_neq(if on { xyz((lane as f32 - 0.5) * WIDE, 0.0, -(seg as f32 + 0.5) * LEN) } else { Transform::from_scale(HIDDEN) });
        }
    }
    if let Ok(mut p) = tf.get_mut(s.lever) {
        p.rotation = Quat::from_rotation_x(if s.slam < 0.35 { 0.9 * (1.0 - s.slam / 0.35) } else { -0.35 });
    }
    // La cámara acompaña a quien va en cabeza, sin dejar a nadie detrás del marcador.
    let ahead: Vec<f32> = s.span.alive().into_iter().map(|i| -s.span.all[i].at.y).collect();
    let lead = follow(&ahead);
    s.lead += (lead - s.lead) * (1.0 - (-1.6 * dt).exp());
    let (eye, look, fov) = view(s.lead);
    table.rig.aim(eye, look, fov);

    let ended = s.ended;
    for (a, mut p, mut anim) in &mut actors {
        let i = a.0;
        if i == solo {
            anim.play(match ended {
                Some((_, true)) => Anim::Party,
                Some(_) => Anim::Sad,
                None => if s.slam < 0.35 { Anim::Slam } else { Anim::Pump },
            });
            continue;
        }
        if let Some(f) = s.span.fallen[i] {
            let m = &s.span.all[i];
            let y = -8.5 * f * f;
            p.translation = Vec3::new(m.at.x, y, m.at.y);
            p.scale = Vec3::splat(if y > RIVER { 0.92 } else { 1e-3 });
            anim.play(Anim::Tumble);
            if y < RIVER && y + 17.0 * f * dt * 1.2 >= RIVER {
                burst(&mut kit, Vec3::new(m.at.x, RIVER + 0.3, m.at.y), Color::WHITE, 16, 0.5, 5.0);
                sfx(&mut kit.commands, Sfx::Splash);
            }
            continue;
        }
        p.scale = Vec3::splat(0.92);
        // Vuelve a la salida cayendo del cielo.
        let drop = (1.0 - (t - s.dropped[i]) / 0.4).clamp(0.0, 1.0);
        s.span.all[i].pose(&mut p, &mut anim, 5.0 * drop * drop);
        if drop > 0.0 {
            anim.play(Anim::Slam);
        }
        match ended {
            Some((_, false)) => {
                p.rotation = Quat::IDENTITY;
                anim.play(Anim::Party);
            }
            Some(_) => anim.play(Anim::Sad),
            None => {}
        }
    }
    let left = s.span.left();
    table.clock(format!("{}", (LIMIT - ended.map_or(t, |e| e.0)).max(0.0).ceil()));
    table.score(solo, format!("Quedan {left}"));
    let ready = s.span.charge as u32;
    let cells = (0..SEGMENTS * 2)
        .map(|k| {
            let (seg, lane) = spot(k);
            let busy = s.span.traps[k].is_some();
            Square::new(format!("{}{}", ["I", "D"][lane], seg + 1), if busy { "#8a5a34" } else if ready > 0 { "#f0535a" } else { "#c98a6a" }).off(busy).lit(!busy && ready > 0)
        })
        .collect();
    let hint = match ready { 0 => "Recargando…".to_string(), 1 => "1 trampilla lista".into(), k => format!("{k} trampillas listas") };
    let on = ended.is_none();
    table.pad(solo, "Abre el suelo justo por donde vayan a pisar", on, Pad::Grid { cols: 2, cells, hint });
    for i in (0..n).filter(|i| *i != solo) {
        let seg = (-s.span.all[i].at.y / LEN).floor() as i32 + 1;
        let v = s.span.lives[i];
        let falling = s.span.fallen[i].is_some();
        table.score(i, match (v, falling) {
            _ if s.span.winner == Some(i) => "¡Ha cruzado!".into(),
            (0, _) => "Al hoyo".to_string(),
            (_, true) => "¡Aaah!".into(),
            _ if s.span.lives[i] > 0 && (-s.span.all[i].at.y) < 0.0 => format!("{v} {}", if v == 1 { "vida" } else { "vidas" }),
            _ => format!("Tramo {} de {SEGMENTS}", seg.clamp(1, SEGMENTS as i32)),
        });
        let text = match (v, falling) {
            (0, _) => "¡Qué caída! Anima a los que quedan",
            (_, true) => "¡Vuelves a la salida!",
            _ => "¡Corre! Si el suelo tiembla, cambia de carril o salta al travesaño",
        };
        table.joystick(i, text, v > 0 && on, None);
    }
    if let Some((e, won)) = ended.filter(|e| t > e.0 + 2.4) {
        if let Some(w) = s.span.winner {
            table.record(w, e);
        }
        let (winner, lives) = (s.span.winner, s.span.lives.clone());
        let alone = match s.span.falls { 0 => "Ninguna caída".into(), 1 => "1 caída al cañón".into(), k => format!("{k} caídas al cañón") };
        table.run.finish(versus(n, solo, won, alone, |i| {
            if winner == Some(i) { format!("Cruzó en {} s", decimal(e, 1)) } else if lives[i] == 0 { "Al fondo del cañón".into() } else { "Seguía en el puente".into() }
        }));
    }
}

pub fn miniature(kit: &mut Kit, kids: &mut Vec<Entity>) -> (Vec3, Vec3, f32, Color) {
    kids.extend(scenery(kit));
    let (flaps, _) = trapdoors(kit);
    // La primera de la derecha, abierta de par en par bajo los pies de alguien.
    let open = cell(1, 1);
    for (e, at) in flaps[open].iter().zip(hinge(open, 1.45)) {
        kit.commands.entity(*e).insert(at);
    }
    kids.extend(flaps.iter().flatten());
    kids.push(kit.avatar_playing(&dressed(1, 1), xyz(0.85, 0.35, -1.5 * LEN), Anim::Fright, 0.4));
    kids.push(kit.avatar_playing(&dressed(0, 0), put(-0.85, 0.0, -1.15 * LEN, 0.25, 1.0), Anim::Run, 0.2));
    kids.push(kit.avatar_playing(&dressed(3, 6), Transform::from_translation(PERCH), Anim::Cheer, 0.2));
    (Vec3::new(2.6, 3.9, 3.6), Vec3::new(-0.35, 0.35, -5.6), 0.6, hex(0xffb27a))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pad_matches_the_bridge_on_the_tv() {
        assert_eq!(cell(4, 0), 0, "arriba a la izquierda, el tramo más lejano");
        assert_eq!(cell(0, 1), 9);
        for k in 0..10 {
            let (s, l) = spot(k);
            assert_eq!(cell(s, l), k);
            let mid = Vec2::new((l as f32 - 0.5) * WIDE, -(s as f32 + 0.5) * LEN);
            assert!(Span::inside(k, mid));
            assert_eq!((0..10).filter(|j| Span::inside(*j, mid)).count(), 1);
        }
        // Los travesaños son terreno firme, y la raya de en medio no salva.
        assert!((0..10).all(|k| !Span::inside(k, Vec2::new(0.8, -LEN))));
        assert!(Span::inside(cell(0, 0), Vec2::new(0.05, -1.6)) && Span::inside(cell(0, 1), Vec2::new(0.05, -1.6)));
    }

    #[test]
    fn a_trap_warns_opens_and_recharges() {
        let mut s = Span::new(2, 1);
        s.all[0].at = Vec2::new(-0.85, -1.6);
        s.charge = 1.0;
        assert!(s.press(cell(0, 0)));
        assert!(!s.press(cell(1, 0)), "sin carga no se abre nada");
        let still = [Vec2::ZERO; 2];
        let mut t = 0.0;
        let mut when = None;
        while t < 1.0 {
            if s.step(&still, 0.02).fell == [0] {
                when = Some(t);
            }
            t += 0.02;
        }
        assert!((WARN - 0.04..WARN + 0.04).contains(&when.unwrap()));
        assert_eq!(s.lives[0], lives(1) - 1);
        for _ in 0..100 {
            s.step(&still, 0.02);
        }
        assert!(!s.all[0].out && s.all[0].at.y > 0.0, "vuelve a la salida");
        assert!(s.press(cell(1, 0)));
        // Desde el centro da tiempo a llegar al travesaño corriendo.
        let mut s = Span::new(2, 1);
        s.all[0].at = Vec2::new(-0.85, -1.65);
        s.press(cell(0, 0));
        (0..90).for_each(|_| assert!(s.step(&[Vec2::NEG_Y; 2], 0.02).fell.is_empty()));
    }

    #[test]
    fn the_camera_never_leaves_anyone_behind() {
        assert_eq!(follow(&[]), 0.0);
        assert_eq!(follow(&[12.0, -0.5]), 0.0, "si alguien sigue en la salida, no se mueve");
        assert!((follow(&[12.0, 4.0]) - 4.4).abs() < 1e-4);
        assert!(follow(&[12.0]) > 8.0);
    }

    #[test]
    fn somebody_wins_before_the_bell() {
        let mut s = Span::new(3, 0);
        assert_eq!(s.over(LIMIT), Some(true), "parados en la salida, gana quien lleva los botones");
        let mut t = 0.0;
        while s.over(t).is_none() {
            s.step(&[Vec2::NEG_Y; 3], 0.02);
            t += 0.02;
        }
        assert!(s.over(t) == Some(false) && t < 8.0, "sin trampas se cruza en un momento: {t}");
    }

    #[test]
    fn neither_side_always_wins_from_one_to_seven() {
        for level in [Difficulty::Easy, Difficulty::Medium, Difficulty::Hard] {
            let mut total = 0.0;
            let wins: Vec<usize> = (2..=8)
                .map(|n| {
                    (0..60)
                        .filter(|_| {
                            let mut s = Span::new(n, 0);
                            let (mut t, mut wait) = (3.0 * rand::random::<f32>(), 0.9);
                            let start = t;
                            while s.over(t - start).is_none() {
                                wait -= 0.03;
                                if wait <= 0.0 && s.charge >= 1.0 && let Some(k) = s.trapper(level, rand::random) {
                                    s.press(k);
                                    wait = by_level(level, [0.75, 0.5, 0.18]) * (0.6 + 0.8 * rand::random::<f32>());
                                }
                                let sticks: Vec<_> = (0..n).map(|i| if i == 0 { Vec2::ZERO } else { s.runner(i, t, level) }).collect();
                                s.step(&sticks, 0.03);
                                t += 0.03;
                            }
                            total += t - start;
                            s.over(t - start) == Some(true)
                        })
                        .count()
                })
                .collect();
            println!("{level:?}: {wins:?} de 60, {:.1} s de media", total / 420.0);
            assert!(wins.iter().all(|w| (3..=57).contains(w)), "{level:?}: {wins:?}");
        }
    }
}
