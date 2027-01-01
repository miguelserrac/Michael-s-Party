//! Triples en pareja: una cancha de barrio, una canasta que no se está quieta y dos balones
//! que se odian. El balón va adonde está el aro al soltarlo: hay que tirar justo antes de que
//! frene para dar la vuelta, y nunca los dos a la vez.

use std::f32::consts::{PI, TAU};

use super::decor::*;
use super::shared::HIDDEN;
use super::table::*;
use super::*;
use crate::avatar::{Anim, AvatarAnim};
use crate::booth::dressed;
use crate::network::Pad;
use crate::props;
use crate::textures::Tex;

const SECONDS: f32 = 30.0;
/// Lo que tarda el balón en llegar al aro.
const FLIGHT: f32 = 0.8;
/// Con menos diferencia que esta, los balones chocan en el aire.
const GAP: f32 = 0.35;
/// Lo que tarda cada cual en coger otro balón.
const RELOAD: f32 = 1.0;
/// Desvío con el que entra limpio y con el que entra tras bailar en el aro.
const CLEAN: f32 = 0.24;
const IN: f32 = 0.5;
/// Cuándo chocan los dos balones, desde que salió el primero.
const CRASH: f32 = 0.62;
const RANKS: [f32; 3] = [15.0, 10.0, 6.0];

/// ¿Chocan dos tiros soltados en esos segundos?
fn clash(a: f32, b: f32) -> bool {
    (a - b).abs() < GAP
}

/// Vaivén de la canasta: en qué momento del viaje va. Cada diez segundos aprieta el paso.
fn phase(t: f32) -> f32 {
    let speed = [1.75, 2.0, 2.35];
    (0..3).map(|k| speed[k] * if k == 2 { (t - 20.0).max(0.0) } else { (t - 10.0 * k as f32).clamp(0.0, 10.0) }).sum()
}

/// Dónde está el centro del aro, a lo ancho de la pista.
fn hoop(t: f32) -> f32 {
    (1.6 + 0.55 * (t * 0.42).sin()) * phase(t).sin()
}

/// ¿Entraría un tiro soltado ahora mismo?
fn open(t: f32) -> bool {
    (hoop(t + FLIGHT) - hoop(t)).abs() < IN
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Fate {
    Flying,
    Swish,
    /// Entra después de dar vueltas por el aro.
    Rattle,
    Miss,
    Clash,
}

#[derive(Clone, Copy, Debug)]
struct Shot {
    who: usize,
    at: f32,
    /// Sitio del aro al soltar el balón: allá que va.
    aim: f32,
    fate: Fate,
}

/// La pista, sin escena.
#[derive(Clone, Debug, Default)]
struct Court {
    shots: Vec<Shot>,
    points: [u32; 2],
    clashes: u32,
}

impl Court {
    fn total(&self) -> u32 {
        self.points[0] + self.points[1]
    }

    fn last(&self, i: usize) -> f32 {
        self.shots.iter().rev().find(|s| s.who == i).map_or(-9.0, |s| s.at)
    }

    fn ready(&self, i: usize, t: f32) -> bool {
        t < SECONDS && t - self.last(i) >= RELOAD
    }

    /// Suelta el balón. Devuelve el número del tiro y, si choca, el del otro.
    fn shoot(&mut self, i: usize, t: f32) -> Option<(usize, Option<usize>)> {
        if !self.ready(i, t) {
            return None;
        }
        let mine = self.shots.len();
        let rival = self.shots.iter().position(|s| s.who != i && s.fate == Fate::Flying && clash(s.at, t));
        self.shots.push(Shot { who: i, at: t, aim: hoop(t), fate: Fate::Flying });
        if let Some(k) = rival {
            self.shots[k].fate = Fate::Clash;
            self.shots[mine].fate = Fate::Clash;
            self.clashes += 1;
        }
        Some((mine, rival))
    }

    /// Los balones que llegan al aro en este momento.
    fn land(&mut self, t: f32) -> Vec<usize> {
        let mut out = vec![];
        for (k, s) in self.shots.iter_mut().enumerate().filter(|(_, s)| s.fate == Fate::Flying && t >= s.at + FLIGHT) {
            let miss = (hoop(s.at + FLIGHT) - s.aim).abs();
            s.fate = if miss < CLEAN { Fate::Swish } else if miss < IN { Fate::Rattle } else { Fate::Miss };
            if s.fate != Fate::Miss {
                self.points[s.who] += 1;
            }
            out.push(k);
        }
        out
    }
}

/// Un tirador de la CPU: se queda con las paradas de su lado y deja las otras a su pareja.
#[derive(Clone, Debug, Default)]
struct Shooter {
    seen: i32,
    due: Option<f32>,
}

impl Shooter {
    /// `mate`: la pareja es una persona, y a las personas no se les pisa el turno.
    fn think(&mut self, i: usize, c: &Court, t: f32, mate: bool, lv: Difficulty) -> bool {
        const LEAD: f32 = 0.4;
        // El aro da la vuelta una vez cada media oscilación: a la derecha en las pares.
        let k = ((phase(t + LEAD + FLIGHT / 2.0) - PI / 2.0) / PI).floor() as i32;
        if k != self.seen {
            self.seen = k;
            let own = k.rem_euclid(2) == 1 - i as i32;
            let greedy = !mate && rand::random::<f32>() < by_level(lv, [0.22, 0.14, 0.06]);
            if own || greedy {
                self.due = Some(t + LEAD + gauss(0.0, by_level(lv, [0.2, 0.14, 0.08])));
            }
        }
        let Some(due) = self.due.filter(|d| t >= *d) else { return false };
        // Si la pareja acaba de tirar, espera un pelín a que pase el peligro.
        let danger = clash(c.last(1 - i), t);
        if danger && t < due + 0.2 && (mate || rand::random::<f32>() < by_level(lv, [0.75, 0.9, 0.98])) {
            return false;
        }
        self.due = None;
        !(danger && mate) && c.ready(i, t)
    }
}

// ---------------------------------------------------------------- Escena

const RIM_Y: f32 = 3.25;
const RIM_Z: f32 = -2.6;
const RIM_R: f32 = 0.44;
const BALL: f32 = 0.23;
const LINE: f32 = 3.9;

fn stand_at(i: usize) -> Vec3 {
    Vec3::new(i as f32 * 3.1 - 1.55, 0.0, LINE)
}

fn hand(i: usize) -> Vec3 {
    stand_at(i) + Vec3::new(0.0, 2.15, -0.25)
}

/// Un balón de camino a algún sitio.
struct Flight {
    shot: usize,
    e: Entity,
    from: Vec3,
    to: Vec3,
    height: f32,
    start: f32,
    end: f32,
}

#[derive(Resource)]
struct Street {
    court: Court,
    minds: [Shooter; 2],
    flights: Vec<Flight>,
    held: [Entity; 2],
    cart: Entity,
    net: Entity,
    lights: Entity,
    pupils: Entity,
    /// Último meneo de la red y última novedad de cada tirador.
    shaken: f32,
    mood: [(f32, Fate); 2],
}

pub fn plugin(app: &mut App) {
    install(app, MinigameId::CoopTripleShots, setup, play);
}

fn basketball() -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Plain).sphere(Vec3::ZERO, BALL, hex(0xf08030));
    let r = BALL * 1.004;
    for q in [Quat::IDENTITY, Quat::from_rotation_x(PI / 2.0), Quat::from_rotation_z(PI / 2.0)] {
        g.torus_oriented(Vec3::ZERO, q, r, 0.009, COAL);
    }
    for s in [-1.0f32, 1.0] {
        g.torus_oriented(Vec3::X * s * r * 0.62, Quat::from_rotation_z(PI / 2.0), r * 0.785, 0.009, COAL);
    }
    g
}

/// Carrito con ruedas, poste, tablero con cara y aro. El centro del aro queda en
/// (0, `RIM_Y`, `RIM_Z`).
fn hoop_cart() -> Geo {
    let mut g = Geo::new();
    let back = RIM_Z - RIM_R - 0.32;
    let (red, steel) = (hex(0xf0434c), hex(0x5b6478));
    // Vagoneta sobre raíles.
    g.tex(Tex::Metal).rounded_box(Vec3::new(0.0, 0.42, back - 0.75), Vec3::new(0.95, 0.24, 0.55), 0.1, hex(0xffc02e));
    g.rounded_box(Vec3::new(0.0, 0.42, back - 0.19), Vec3::new(0.8, 0.07, 0.03), 0.03, COAL);
    for x in [-0.6f32, 0.6] {
        for z in [-0.4f32, 0.4] {
            g.cylinder_z(Vec3::new(x, 0.2, back - 0.75 + z), 0.2, 0.06, steel).cylinder_z(Vec3::new(x, 0.2, back - 0.75 + z * 1.18), 0.08, 0.03, hex(0xffc02e));
        }
    }
    g.tex(Tex::Concrete).rounded_box(Vec3::new(0.0, 0.78, back - 0.85), Vec3::new(0.5, 0.16, 0.36), 0.08, hex(0xbfc4cc));
    g.tex(Tex::Metal).tube(&[Vec3::new(0.0, 0.8, back - 0.85), Vec3::new(0.0, 2.9, back - 0.85), Vec3::new(0.0, 3.5, back - 0.5), Vec3::new(0.0, 3.6, back - 0.1)], 0.11, steel);
    g.capsule(Vec3::new(0.0, 2.4, back - 0.85), Vec3::new(0.0, 3.1, back - 0.08), 0.06, 0.06, steel);
    // Tablero: la canasta tiene ojos y su boca es el aro.
    let mid = Vec3::new(0.0, RIM_Y + 0.62, back);
    g.tex(Tex::Wood).rounded_box(mid, Vec3::new(1.12, 0.8, 0.055), 0.09, red).rounded_box(mid + Vec3::Z * 0.03, Vec3::new(1.02, 0.7, 0.045), 0.07, CREAM);
    g.tex(Tex::Plain);
    for (c, h) in [(Vec3::new(0.0, -0.28, 0.0), Vec3::new(0.4, 0.022, 0.012)), (Vec3::new(0.0, 0.24, 0.0), Vec3::new(0.4, 0.022, 0.012)), (Vec3::new(-0.38, -0.02, 0.0), Vec3::new(0.022, 0.28, 0.012)), (Vec3::new(0.38, -0.02, 0.0), Vec3::new(0.022, 0.28, 0.012))] {
        g.block(mid + c + Vec3::Z * 0.08, h, red);
    }
    for s in [-1.0f32, 1.0] {
        g.ellipsoid(mid + Vec3::new(s * 0.66, 0.24, 0.06), Vec3::new(0.24, 0.29, 0.07), Color::WHITE);
        g.block_q(mid + Vec3::new(s * 0.68, 0.61, 0.09), Quat::from_rotation_z(-s * 0.22), Vec3::new(0.21, 0.045, 0.025), COAL);
        g.ellipsoid(mid + Vec3::new(s * 0.84, -0.22, 0.06), Vec3::new(0.12, 0.08, 0.03), hex(0xff9a9a));
    }
    g.tex(Tex::Metal).torus(Vec3::new(0.0, RIM_Y, RIM_Z), RIM_R, 0.035, hex(0xff6a1f));
    g.block(Vec3::new(0.0, RIM_Y - 0.03, RIM_Z - RIM_R - 0.13), Vec3::new(0.13, 0.05, 0.17), hex(0xff6a1f));
    g
}

/// Red con rombos, colgando del origen.
fn net() -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Cloth);
    const N: usize = 12;
    let r = |y: f32| RIM_R * (1.0 - 0.42 * (y / 0.62).powf(0.7));
    for k in 0..N {
        for way in [-1.0f32, 1.0] {
            let line: Vec<Vec3> = (0..=5).map(|j| {
                let y = j as f32 / 5.0 * 0.62;
                let a = (k as f32 + way * j as f32 * 0.5) / N as f32 * TAU;
                Vec3::new(a.cos() * r(y), -y, a.sin() * r(y))
            }).collect();
            g.tube(&line, 0.011, Color::WHITE);
        }
    }
    g
}

/// Marco del tablero: se enciende cuando es buen momento para tirar.
fn led_frame() -> Geo {
    let mut g = Geo::new();
    let mid = Vec3::new(0.0, RIM_Y + 0.62, RIM_Z - RIM_R - 0.32);
    g.tex(Tex::Lamp);
    for s in [-1.0f32, 1.0] {
        g.rounded_box(mid + Vec3::new(s * 1.13, 0.0, 0.05), Vec3::new(0.06, 0.84, 0.05), 0.04, hex(0x3dff7a));
        g.rounded_box(mid + Vec3::new(0.0, s * 0.81, 0.05), Vec3::new(1.18, 0.06, 0.05), 0.04, hex(0x3dff7a));
    }
    g
}

/// Bloque de ladrillo con ventanas, cornisa y escalera de incendios.
fn tenement(w: f32, floors: usize, c: Color, seed: usize) -> Geo {
    let mut g = Geo::new();
    let (h, d) = (floors as f32 * 2.7 + 0.9, 3.0);
    g.tex(Tex::Brick).block(Vec3::new(0.0, h / 2.0, -d / 2.0), Vec3::new(w / 2.0, h / 2.0, d / 2.0), c);
    g.tex(Tex::Concrete).block(Vec3::new(0.0, h + 0.1, -d / 2.0 + 0.1), Vec3::new(w / 2.0 + 0.2, 0.22, d / 2.0 + 0.15), CREAM);
    g.block(Vec3::new(0.0, 0.3, 0.02), Vec3::new(w / 2.0 + 0.04, 0.3, 0.08), hex(0xcfc4b4));
    let cols = (w / 1.7) as usize;
    for f in 0..floors {
        for k in 0..cols {
            let (x, y) = ((k as f32 + 0.5) / cols as f32 * w - w / 2.0, 1.9 + f as f32 * 2.7);
            let id = seed * 31 + f * 7 + k;
            g.tex(Tex::Concrete).block(Vec3::new(x, y - 0.95, 0.1), Vec3::new(0.58, 0.07, 0.14), CREAM).block(Vec3::new(x, y + 0.92, 0.04), Vec3::new(0.58, 0.1, 0.08), CREAM);
            g.tex(Tex::Wood).block(Vec3::new(x, y, 0.0), Vec3::new(0.5, 0.86, 0.05), Color::WHITE);
            g.tex(Tex::Plain).block(Vec3::new(x, y, 0.04), Vec3::new(0.42, 0.77, 0.03), mix(hex(0x5f9cc4), hex(0xb9e2f5), dice(id)));
            g.tex(Tex::Wood).block(Vec3::new(x, y, 0.07), Vec3::new(0.42, 0.03, 0.02), Color::WHITE);
            if dice(id + 3) > 0.55 {
                g.tex(Tex::Cloth).block(Vec3::new(x, y + 0.45, 0.075), Vec3::new(0.42, 0.32, 0.01), PLAYER_COLORS[id % 8]);
            }
            if dice(id + 9) > 0.6 {
                g.tex(Tex::Wood).block(Vec3::new(x, y - 0.78, 0.25), Vec3::new(0.46, 0.1, 0.13), WALNUT);
                for j in 0..4 {
                    g.tex(Tex::Leaf).ball(Vec3::new(x - 0.3 + 0.2 * j as f32, y - 0.6, 0.26), 0.12, hex(0x5cae4c));
                    g.tex(Tex::Plain).ball(Vec3::new(x - 0.3 + 0.2 * j as f32, y - 0.5, 0.33), 0.06, PLAYER_COLORS[(id + j) % 8]);
                }
            }
        }
    }
    g
}

/// Furgoneta de helados con toldo a rayas.
fn ice_cream_van() -> Geo {
    let mut g = Geo::new();
    let c = hex(0xffb3cf);
    g.tex(Tex::Metal).rounded_box(Vec3::new(-0.35, 1.35, 0.0), Vec3::new(1.75, 1.0, 0.95), 0.22, CREAM).rounded_box(Vec3::new(-0.2, 0.75, 0.0), Vec3::new(2.2, 0.42, 1.0), 0.2, c);
    g.rounded_box(Vec3::new(1.65, 1.2, 0.0), Vec3::new(0.55, 0.6, 0.9), 0.22, c);
    g.tex(Tex::Plain).rounded_box(Vec3::new(1.78, 1.45, 0.0), Vec3::new(0.46, 0.3, 0.82), 0.12, hex(0x8fd0ee));
    g.rounded_box(Vec3::new(-0.5, 1.6, 0.93), Vec3::new(0.95, 0.42, 0.06), 0.04, hex(0x6a4a5a));
    g.tex(Tex::Wood).rounded_box(Vec3::new(-0.5, 1.16, 1.08), Vec3::new(1.1, 0.05, 0.2), 0.04, OAK);
    for k in 0..8 {
        let x = -1.6 + k as f32 * 0.315;
        g.tex(Tex::Cloth).block_q(Vec3::new(x, 2.13, 1.25), Quat::from_rotation_x(0.45), Vec3::new(0.157, 0.02, 0.36), if k % 2 == 0 { hex(0xf0434c) } else { Color::WHITE });
    }
    for (x, z) in [(-1.4, 0.9), (1.2, 0.9), (-1.4, -0.9), (1.2, -0.9)] {
        g.tex(Tex::Plain).cylinder_z(Vec3::new(x, 0.36, z), 0.36, 0.13, COAL).cylinder_z(Vec3::new(x, 0.36, z * 1.1), 0.17, 0.08, CREAM);
    }
    // Un cucurucho enorme en el techo.
    g.tex(Tex::Wood).append(Geo::new().tex(Tex::Wood).cone(Vec3::ZERO, 0.36, 1.0, hex(0xe0a050)), xyz(-0.5, 3.3, 0.0).with_rotation(Quat::from_rotation_x(PI)));
    g.tex(Tex::Plain).ball(Vec3::new(-0.5, 3.45, 0.0), 0.44, hex(0xff8fc0)).ball(Vec3::new(-0.5, 3.92, 0.0), 0.32, CREAM).ball(Vec3::new(-0.5, 4.24, 0.0), 0.1, hex(0xe0242f));
    g
}

fn boombox() -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Plain).rounded_box(Vec3::Y * 0.36, Vec3::new(0.72, 0.36, 0.2), 0.08, hex(0x3a4560));
    for s in [-1.0f32, 1.0] {
        g.tex(Tex::Metal).cylinder_z(Vec3::new(s * 0.42, 0.33, 0.2), 0.25, 0.03, hex(0xffc02e)).cylinder_z(Vec3::new(s * 0.42, 0.33, 0.23), 0.17, 0.03, COAL).tex(Tex::Plain).ball(Vec3::new(s * 0.42, 0.33, 0.25), 0.07, hex(0xf0434c));
        g.capsule(Vec3::new(s * 0.5, 0.7, 0.0), Vec3::new(s * 0.5, 0.92, 0.0), 0.03, 0.03, hex(0xc0c8d4));
    }
    g.capsule(Vec3::new(-0.5, 0.92, 0.0), Vec3::new(0.5, 0.92, 0.0), 0.045, 0.045, hex(0xc0c8d4));
    g.tex(Tex::Lamp).block(Vec3::new(0.0, 0.5, 0.21), Vec3::new(0.12, 0.05, 0.02), hex(0x56e0ff));
    g
}

/// Suelo pintado: figura plana a un pelo del suelo.
fn paint_flat(g: &mut Geo, y: f32, outline: &[Vec2], c: Color) {
    let rim: Vec<Vec3> = outline.iter().rev().map(|p| Vec3::new(p.x, y, p.y)).collect();
    let mid = rim.iter().sum::<Vec3>() / rim.len() as f32;
    g.tex(Tex::Concrete).fan(mid, &rim, |_| Vec3::Y, c);
}

/// Raya curva pintada en el suelo, entre dos ángulos.
fn arc_line(g: &mut Geo, c: Vec2, r: f32, w: f32, a: [f32; 2], y: f32, color: Color) {
    g.tex(Tex::Concrete).surface(48, 1, false, |u, v| {
        let q = a[0] + (a[1] - a[0]) * u;
        let rr = r - w * v;
        Vec3::new(c.x + q.cos() * rr, y, c.y + q.sin() * rr)
    }, |_, _| color);
}

fn scenery(kit: &mut Kit) -> Vec<Entity> {
    let set = kit.scenery("coop_triple_shots", 0, || {
        let mut g = Geo::new();
        // Acera, calzada y pista pintada de colores.
        ground(&mut g, Tex::Concrete, -0.12, 90.0, hex(0xc9bfae));
        g.tex(Tex::Concrete).block(Vec3::new(0.0, -0.06, 1.8), Vec3::new(8.4, 0.06, 8.6), hex(0x2fb3a6));
        let circle = |c: Vec2, r: f32| (0..48).map(|k| c + Vec2::from_angle(k as f32 / 48.0 * TAU) * r).collect::<Vec<_>>();
        let square = |x: f32, z0: f32, z1: f32| vec![Vec2::new(-x, z0), Vec2::new(x, z0), Vec2::new(x, z1), Vec2::new(-x, z1)];
        let (white, coral, sun) = (hex(0xfffaf0), hex(0xff7a5c), hex(0xffc94a));
        paint_flat(&mut g, 0.004, &circle(Vec2::new(0.0, RIM_Z), 6.0).into_iter().filter(|p| p.y > RIM_Z - 0.9).collect::<Vec<_>>(), hex(0x3a78d8));
        paint_flat(&mut g, 0.008, &square(1.75, RIM_Z - 0.9, 1.4), coral);
        paint_flat(&mut g, 0.012, &circle(Vec2::new(0.0, 1.4), 1.3), sun);
        arc_line(&mut g, Vec2::new(0.0, RIM_Z), 6.0, 0.1, [PI, 0.0], 0.016, white);
        arc_line(&mut g, Vec2::new(0.0, 1.4), 1.3, 0.09, [PI, -PI], 0.016, white);
        for (x, z, hx, hz) in [(-8.2, 1.8, 0.05, 8.4), (8.2, 1.8, 0.05, 8.4), (0.0, RIM_Z - 0.95, 8.2, 0.05), (-1.75, -1.05, 0.05, 2.45), (1.75, -1.05, 0.05, 2.45), (0.0, 1.4, 1.75, 0.05)] {
            g.tex(Tex::Concrete).block(Vec3::new(x, 0.004, z), Vec3::new(hx, 0.014, hz), white);
        }
        // Raíles por los que se pasea la canasta.
        let rail = RIM_Z - RIM_R - 1.07;
        for z in [-0.4f32, 0.4] {
            g.tex(Tex::Metal).block(Vec3::new(0.0, 0.02, rail + z), Vec3::new(3.7, 0.035, 0.05), hex(0x7a8496));
        }
        for k in 0..15 {
            g.tex(Tex::Wood).block(Vec3::new(-3.5 + 0.5 * k as f32, -0.005, rail), Vec3::new(0.1, 0.03, 0.62), WALNUT);
        }
        for s in [-1.0f32, 1.0] {
            g.tex(Tex::Stripes).rounded_box(Vec3::new(s * 3.95, 0.35, rail), Vec3::new(0.16, 0.35, 0.6), 0.08, Color::WHITE);
        }
        // Muro con mural y, encima, la valla de rombos.
        let wall_z = -6.6;
        g.tex(Tex::Brick).block(Vec3::new(0.0, 0.75, wall_z), Vec3::new(9.4, 0.85, 0.16), hex(0xf2d9c4));
        for k in 0..9usize {
            let (x, c) = (-8.2 + 2.05 * k as f32, PLAYER_COLORS[(k * 3 + 1) % 8]);
            let at = xyz(x, 0.8, wall_z + 0.17);
            match k % 4 {
                0 => { g.tex(Tex::Cloth).prism(&star_outline(5, 0.62, 0.3), 0.03, at, c); }
                1 => { g.tex(Tex::Cloth).append(Geo::new().disc_z(Vec3::ZERO, 0.6, c).disc_z(Vec3::Z * 0.015, 0.42, lighten(c, 0.5)).disc_z(Vec3::Z * 0.03, 0.22, c), at); }
                2 => { g.tex(Tex::Cloth).prism(&heart_outline(0.6), 0.03, at, c); }
                _ => { g.tex(Tex::Cloth).prism(&[Vec2::new(-0.35, 0.62), Vec2::new(0.25, 0.62), Vec2::new(0.02, 0.12), Vec2::new(0.4, 0.12), Vec2::new(-0.25, -0.65), Vec2::new(-0.05, -0.08), Vec2::new(-0.42, -0.08)], 0.03, at, c); }
            }
        }
        let steel = hex(0x8d99a8);
        for k in 0..=8 {
            let x = -9.2 + 2.3 * k as f32;
            g.tex(Tex::Metal).capsule(Vec3::new(x, 1.5, wall_z), Vec3::new(x, 4.9, wall_z), 0.06, 0.06, steel);
        }
        for y in [1.65f32, 4.85] {
            g.capsule(Vec3::new(-9.2, y, wall_z), Vec3::new(9.2, y, wall_z), 0.045, 0.045, steel);
        }
        for k in 0..52 {
            for way in [-1.0f32, 1.0] {
                let mid = Vec3::new(-9.2 + 0.36 * k as f32, 3.25, wall_z);
                g.tex(Tex::Metal).block_q(mid, Quat::from_rotation_z(way * 0.5), Vec3::new(0.012, 1.8, 0.012), lighten(steel, 0.25));
            }
        }
        // El barrio: bloques de ladrillo, árboles y ropa tendida.
        for (k, (x, w, floors, c)) in [(-19.5f32, 7.4f32, 4usize, 0xffd7bcu32), (-11.4, 7.6, 3, 0xffc9a8), (-3.4, 7.2, 4, 0xfff0d8), (4.6, 7.6, 3, 0xffd0c8), (12.4, 7.2, 4, 0xf6e4c8), (20.4, 7.6, 3, 0xffd7bc)].into_iter().enumerate() {
            g.append(&tenement(w, floors, hex(c), k), xyz(x, -0.1, -13.0 - 1.2 * dice(k)));
            // Toldos de los comercios.
            g.tex(Tex::Stripes).surface(16, 4, false, |u, v| Vec3::new(x + (u - 0.5) * w * 0.7, 3.0 - 0.75 * v, -12.6 + 1.3 * v), |_, _| [Color::WHITE, hex(0xd8ffe0), hex(0xd8ecff)][k % 3]);
        }
        for (a, b, y) in [(-15.0f32, -7.2f32, 7.4f32), (0.6, 8.2, 8.0)] {
            let (p, q) = (Vec3::new(a, y, -11.4), Vec3::new(b, y - 0.3, -11.4));
            let line: Vec<Vec3> = (0..=12).map(|k| p.lerp(q, k as f32 / 12.0) - Vec3::Y * 2.0 * (k as f32 / 12.0) * (1.0 - k as f32 / 12.0)).collect();
            for (k, at) in line.iter().enumerate().skip(1).take(11) {
                g.tex(Tex::Cloth).rounded_box(*at - Vec3::Y * 0.42, Vec3::new(0.25, 0.4 - 0.12 * (k % 3) as f32, 0.02), 0.02, PLAYER_COLORS[(k * 3) % 8]);
            }
            g.tex(Tex::Plain).tube(&line, 0.02, CREAM);
        }
        for (k, x) in [-13.5f32, -8.8, 8.6, 13.8, 17.5, -17.0].into_iter().enumerate() {
            g.append(&props::tree(mix(hex(0x55b04a), hex(0x9bd04e), dice(k)), k as f32), put(x, -0.1, -8.6 - 1.2 * dice(k + 3), k as f32, 2.9 + 0.7 * dice(k)));
        }
        // Público, puestos y trastos a los lados.
        for s in [-1.0f32, 1.0] {
            g.append(&stand(6.4, 3, if s < 0.0 { 11 } else { 140 }), put(s * 10.6, 0.0, 0.2, -s * 1.25, 1.0));
            g.append(&lamp_post(), put(s * 8.9, 0.0, -5.2, 0.0, 1.4));
            bunting(&mut g, Vec3::new(s * 8.9, 4.7, -5.2), Vec3::new(s * 9.6, 4.4, 5.0), 0.7);
            g.append(&bench(), put(s * 5.6, 0.0, -5.6, 0.0, 1.0));
        }
        string_lights(&mut g, Vec3::new(-8.9, 4.75, -5.2), Vec3::new(8.9, 4.75, -5.2), 0.55);
        g.append(&ice_cream_van(), put(7.4, 0.0, -9.6, 0.12, 1.15));
        g.append(&boombox(), put(-5.0, 0.0, -4.6, 0.35, 1.25));
        g.append(&crate_box(0.9, Some(hex(0xf08030))), put(4.6, 0.0, -4.7, 0.3, 1.0));
        for (k, (x, z)) in [(-6.0f32, -3.9f32), (5.9, -4.1), (6.4, -3.5)].into_iter().enumerate() {
            g.append(&basketball(), put(x, BALL, z, k as f32, 1.0));
        }
        let bike = put(-7.2, 0.0, -5.7, 0.15, 1.15);
        g.append(&bicycle(), bike);
        for x in [-0.55, 0.55] {
            g.append(&wheel(), bike * xyz(x, 0.36, 0.0));
        }
        g
    });
    let mut kids = vec![set];
    // Palomas que picotean y amigos que animan de pie.
    for k in 0..6usize {
        let at = Vec3::new(-7.4 + 0.7 * (k % 3) as f32 + if k > 2 { 12.6 } else { 0.0 }, 0.0, 3.1 + 0.8 * dice(k));
        let mut p = Geo::new();
        p.tex(Tex::Plain).ellipsoid(Vec3::new(0.0, 0.16, 0.0), Vec3::new(0.1, 0.1, 0.19), hex(0x8f98ac)).ball(Vec3::new(0.0, 0.3, 0.14), 0.07, hex(0x5f8a92)).cone(Vec3::new(0.0, 0.28, 0.2), 0.02, 0.05, hex(0xf0a050));
        let e = kit.toy(p, Transform::from_translation(at).with_rotation(Quat::from_rotation_y(k as f32 * 2.0)));
        kit.commands.entity(e).insert(Sway { base: Quat::from_rotation_y(k as f32 * 2.0), axis: Vec3::X, amp: 0.3, speed: 3.0 + k as f32 * 0.4, phase: k as f32 });
        kids.push(e);
    }
    for (k, (x, z, a)) in [(-6.7f32, -1.2f32, Anim::Cheer), (6.8, -0.8, Anim::Wave), (-7.0, 0.8, Anim::Party)].into_iter().enumerate() {
        kids.push(kit.avatar_playing(&dressed(k + 9, [2, 7, 4][k]), put(x, 0.0, z, -x.signum() * 0.9, 0.95), a, k as f32 * 0.7));
    }
    kids.extend(crate::sky::spawn(kit, hex(0xffeed2), hex(0x42aef2)));
    kids
}

/// La canasta entera: carrito, red, luces y pupilas.
fn build_hoop(kit: &mut Kit) -> [Entity; 4] {
    let cart = kit.toy(hoop_cart(), Transform::IDENTITY);
    let net = kit.toy(net(), xyz(0.0, RIM_Y, RIM_Z));
    let lights = kit.toy(led_frame(), Transform::from_scale(HIDDEN));
    let mut p = Geo::new();
    for s in [-1.0f32, 1.0] {
        let at = Vec3::new(s * 0.66, RIM_Y + 0.84, RIM_Z - RIM_R - 0.2);
        p.tex(Tex::Plain).ellipsoid(at, Vec3::new(0.12, 0.15, 0.03), COAL).ball(at + Vec3::new(0.035, 0.06, 0.025), 0.035, Color::WHITE);
    }
    let pupils = kit.toy(p, Transform::IDENTITY);
    kit.commands.entity(lights).insert(NotShadowCaster);
    kit.adopt(cart, &[net, lights, pupils]);
    [cart, net, lights, pupils]
}

fn setup(mut kit: Kit, session: Res<Session>, mut rig: ResMut<CameraRig>) {
    let root = scene_root(&mut kit);
    let mut kids = scenery(&mut kit);
    let [cart, net, lights, pupils] = build_hoop(&mut kit);
    kids.push(cart);
    let mut held = [Entity::PLACEHOLDER; 2];
    for i in 0..session.len() {
        let p = stand_at(i);
        // De espaldas, pero lo bastante ladeados para verles la cara.
        let e = player(&mut kit, &session, i, put(p.x, 0.0, p.z, PI + p.x.signum() * 0.5, 0.98), Anim::Carry);
        name_over(&mut kit, e, i, &session, 2.2);
        kids.push(e);
        let mut h = Geo::new();
        halo(&mut h, p, 0.62, i);
        kids.push(kit.toy(h, Transform::IDENTITY));
        let ball = kit.cached("balon", basketball);
        let m = kit.mats.toy.clone();
        let b = kit.commands.spawn((Mesh3d(ball), MeshMaterial3d(m), Transform::from_translation(hand(i)))).id();
        if i < 2 {
            held[i] = b;
        }
        kids.push(b);
    }
    kit.adopt(root, &kids);
    rig.cut_to(EYE, LOOK, 0.62);
    kit.commands.insert_resource(Street { court: default(), minds: default(), flights: vec![], held, cart, net, lights, pupils, shaken: -9.0, mood: [(-9.0, Fate::Flying); 2] });
}

const EYE: Vec3 = Vec3::new(0.0, 4.1, 12.3);
const LOOK: Vec3 = Vec3::new(0.0, 1.3, -1.5);

fn play(mut kit: Kit, mut table: Table, mut s: ResMut<Street>, mut actors: Query<(&Actor, &mut Transform, &mut AvatarAnim)>, mut tf: Query<&mut Transform, Without<Actor>>) {
    let s = &mut *s;
    let (t, lv) = (table.t(), table.level());
    let bots = [0, 1].map(|i| table.bot(i));
    let mut fired = table.pressed();
    for i in (0..2).filter(|i| bots[*i]) {
        if s.minds[i].think(i, &s.court, t, !bots[1 - i], lv) {
            fired.push(i);
        }
    }
    let x = hoop(t);
    for i in fired {
        let Some((shot, rival)) = s.court.shoot(i, t) else { continue };
        sfx(&mut kit.commands, Sfx::Whoosh);
        let ball = kit.cached("balon", basketball);
        let m = kit.mats.toy.clone();
        let from = hand(i);
        let e = kit.commands.spawn((Mesh3d(ball), MeshMaterial3d(m), Transform::from_translation(from))).id();
        loose(&mut kit, e);
        let mut f = Flight { shot, e, from, to: Vec3::new(x, RIM_Y + 0.12, RIM_Z), height: 1.55, start: t, end: t + FLIGHT };
        if let Some(k) = rival {
            // Los dos se desvían hacia el punto del porrazo, un pelo por delante del aro.
            let first = s.court.shots[k].at;
            let spot = Vec3::new(x * 0.6, RIM_Y + 1.15, RIM_Z + 2.0);
            if let Some(o) = s.flights.iter_mut().find(|o| o.shot == k) {
                o.from = tf.get(o.e).map_or(o.from, |p| p.translation);
                (o.to, o.height, o.start, o.end) = (spot + Vec3::X * BALL * (s.court.shots[k].who as f32 * 2.0 - 1.0), 0.35, t, first + CRASH);
            }
            (f.to, f.height, f.end) = (spot + Vec3::X * BALL * (i as f32 * 2.0 - 1.0), 0.7, first + CRASH);
        }
        s.flights.push(f);
    }
    // Marcador: lo que dice la pista; los balones solo lo escenifican.
    for k in s.court.land(t) {
        let shot = s.court.shots[k];
        s.mood[shot.who] = (t, shot.fate);
        let rim = Vec3::new(x, RIM_Y, RIM_Z);
        match shot.fate {
            Fate::Swish | Fate::Rattle => {
                s.shaken = t;
                burst(&mut kit, rim, GOLD, 12, 0.08, 2.4);
                pop_text(&mut kit, rim + Vec3::Y * 0.9, if shot.fate == Fate::Swish { "¡Limpio!" } else { "¡Dentro!" }, 44.0, accent(shot.who), 0.9);
                sfx(&mut kit.commands, Sfx::Good);
                kit.commands.write_message(Buzz(shot.who, Haptic::Good));
            }
            _ => {
                pop_text(&mut kit, rim + Vec3::new((shot.aim - x) * 0.5, 0.8, 0.0), if (shot.aim - x).abs() < 1.0 { "¡Uy!" } else { "¡Al aire!" }, 34.0, GREY, 0.8);
                sfx(&mut kit.commands, Sfx::Bonk);
            }
        }
    }
    let shots = &s.court.shots;
    let mood = &mut s.mood;
    s.flights.retain(|f| {
        let k = ((t - f.start) / (f.end - f.start).max(0.05)).clamp(0.0, 1.0);
        let at = f.from.lerp(f.to, k) + Vec3::Y * f.height * 4.0 * k * (1.0 - k);
        if let Ok(mut p) = tf.get_mut(f.e) {
            p.translation = at;
            p.rotate_x(0.35);
        }
        if k < 1.0 {
            return true;
        }
        let shot = shots[f.shot];
        let r = rand::random::<f32>;
        let (velocity, spin) = match shot.fate {
            Fate::Swish => (Vec3::new(0.0, -2.2, 0.35), Vec3::X * 5.0),
            Fate::Rattle => (Vec3::new(0.0, -1.0, 0.25), Vec3::X * 9.0),
            Fate::Miss | Fate::Flying => (Vec3::new((shot.aim - x).signum() * (1.2 + r()), 2.4, 1.6 + 1.2 * r()), Vec3::new(8.0, 0.0, 6.0)),
            // Cada balón sale despedido hacia la cabeza de quien lo tiró, más o menos.
            Fate::Clash => {
                let side = shot.who as f32 * 2.0 - 1.0;
                if side < 0.0 {
                    burst(&mut kit, at, hex(0xffd23f), 18, 0.13, 4.6);
                    burst(&mut kit, at, hex(0xff7a2f), 12, 0.17, 3.2);
                    pop_text(&mut kit, at - Vec3::Y * 0.35, "¡PUMBA!", 78.0, CORAL, 1.1);
                    sfx(&mut kit.commands, Sfx::Bonk);
                    sfx(&mut kit.commands, Sfx::Bell);
                }
                jolt(&mut kit, shot.who);
                mood[shot.who] = (t, Fate::Clash);
                (Vec3::new(side * (2.0 + 1.6 * r()), 4.2, 3.2), Vec3::new(12.0, 7.0, side * 14.0))
            }
        };
        kit.commands.entity(f.e).insert((Debris { velocity, spin, floor: Some(BALL) }, Ttl(2.4)));
        false
    });
    for i in 0..table.n().min(2) {
        // El siguiente balón aparece en las manos a punto para tirar.
        let k = ((t - s.court.last(i) - RELOAD + 0.35) / 0.3).clamp(0.0, 1.0);
        if let Ok(mut p) = tf.get_mut(s.held[i]) {
            let low = stand_at(i) + Vec3::new(-0.23 * stand_at(i).x.signum(), 1.04, -0.42);
            *p = Transform::from_translation(low + Vec3::Y * 0.03 * (t * 5.0 + i as f32).sin()).with_scale(Vec3::splat(k.max(1e-3)));
        }
    }
    let lit = t < SECONDS && open(t + 0.06);
    let squash = (1.0 - (t - s.shaken) / 0.5).clamp(0.0, 1.0);
    for (e, to) in [
        (s.cart, xyz(x, 0.0, 0.0).with_rotation(Quat::from_rotation_z(-0.02 * phase(t).cos()))),
        (s.net, xyz(0.0, RIM_Y, RIM_Z).with_scale(Vec3::new(1.0 + 0.3 * squash, 1.0 + 0.45 * squash * (t * 22.0).sin(), 1.0 + 0.3 * squash))),
        (s.lights, Transform::from_scale(if lit { Vec3::ONE } else { HIDDEN })),
        (s.pupils, xyz(0.09 * phase(t).cos(), if s.flights.is_empty() { -0.06 } else { 0.05 }, 0.0)),
    ] {
        if let Ok(mut p) = tf.get_mut(e) {
            *p = to;
        }
    }
    let total = s.court.total();
    let over = t >= SECONDS + FLIGHT;
    for (a, mut p, mut anim) in &mut actors {
        let i = a.0.min(1);
        let since = t - s.court.last(i);
        let hop = (since / 0.5).clamp(0.0, 1.0);
        p.translation.y = 0.55 * 4.0 * hop * (1.0 - hop);
        let (when, what) = s.mood[i];
        anim.play(if over {
            if total as f32 >= RANKS[2] { Anim::Party } else { Anim::Sad }
        } else if since < 0.5 {
            Anim::Jump
        } else if t - when < 0.7 && what != Fate::Flying {
            match what {
                Fate::Swish | Fate::Rattle => Anim::Cheer,
                Fate::Clash => Anim::Shock,
                _ => Anim::Sad,
            }
        } else {
            Anim::Carry
        });
    }
    table.clock(format!("{} · {total} {}", (SECONDS - t).max(0.0).ceil(), if total == 1 { "triple" } else { "triples" }));
    for i in 0..table.n() {
        let mine = i.min(1);
        let n = s.court.points[mine];
        table.score(i, format!("{n} {}", if n == 1 { "triple" } else { "triples" }));
        let (when, what) = s.mood[mine];
        let text = if t >= SECONDS {
            "¡Se acabó!"
        } else if what == Fate::Clash && t - when < 1.4 {
            "¡Habéis chocado! De uno en uno"
        } else if mine == 0 {
            "Tira cuando el aro vaya a frenar. Prueba con la izquierda"
        } else {
            "Tira cuando el aro vaya a frenar. Prueba con la derecha"
        };
        let ready = t < SECONDS;
        table.pad(i, text, ready, Pad::Flick { label: "¡TIRA!".into(), balance: false });
    }
    // Los tiros que ya iban por el aire al sonar la bocina también cuentan.
    if t >= SECONDS + 2.6 {
        table.record_pair(total as f32);
        let bumps = match s.court.clashes {
            0 => "sin chocar".into(),
            1 => "1 choque".into(),
            n => format!("{n} choques"),
        };
        table.finish_coop(Rank::above(total as f32, RANKS), format!("{total} {} · {bumps}", if total == 1 { "triple" } else { "triples" }));
    }
}

pub fn miniature(kit: &mut Kit, kids: &mut Vec<Entity>) -> (Vec3, Vec3, f32, Color) {
    kids.extend(scenery(kit));
    let [cart, _, lights, _] = build_hoop(kit);
    kit.commands.entity(cart).insert(xyz(0.35, 0.0, 0.0));
    kit.commands.entity(lights).insert(Transform::IDENTITY);
    kids.push(cart);
    for i in 0..2usize {
        let s = i as f32 * 2.0 - 1.0;
        kids.push(kit.avatar_playing(&dressed(i, [2, 4][i]), put(s * 1.7, 0.45 - 0.3 * i as f32, 1.4, s * 0.25, 1.05), Anim::Jump, i as f32));
        kids.push(kit.toy(basketball(), put(0.12 + s * 0.29, 4.75, -0.2, i as f32, 1.35)));
    }
    // El porrazo, dibujado.
    let glow = kit.mats.glow.clone();
    let mut pow = Geo::new();
    pow.prism(&star_outline(11, 0.95, 0.52), 0.04, Transform::IDENTITY, hex(0xffd23f)).prism(&star_outline(11, 0.66, 0.36), 0.04, xyz(0.0, 0.0, 0.05), hex(0xff7a2f));
    let e = kit.geo(pow, &glow, xyz(0.12, 4.75, -0.6));
    kit.commands.entity(e).insert(NotShadowCaster);
    kids.push(e);
    (Vec3::new(0.0, 2.7, 7.4), Vec3::new(0.0, 2.75, 0.0), 0.66, hex(0x7cc8f4))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// El mejor momento para tirar a partir de `t`.
    fn best(from: f32) -> f32 {
        (0..200).map(|k| from + k as f32 * 0.01).find(|t| (hoop(t + FLIGHT) - hoop(*t)).abs() < 0.05).unwrap()
    }

    #[test]
    fn two_balls_at_once_never_go_in() {
        let t = best(1.0);
        for gap in [0.0, 0.1, 0.3] {
            let mut c = Court::default();
            assert!(c.shoot(0, t).unwrap().1.is_none());
            assert_eq!(c.shoot(1, t + gap).unwrap(), (1, Some(0)), "chocan con {gap} s");
            c.land(t + 5.0);
            assert_eq!((c.total(), c.clashes), (0, 1));
            assert!(c.shots.iter().all(|s| s.fate == Fate::Clash));
        }
        // El mismo tiro, sin el otro en medio, entra.
        let mut c = Court::default();
        c.shoot(0, t);
        c.land(t + FLIGHT);
        assert_eq!(c.points, [1, 0]);
        // Y con algo más de margen ya no se tocan.
        let mut c = Court::default();
        c.shoot(0, t);
        c.shoot(1, t + GAP + 0.01);
        c.land(t + 5.0);
        assert!(c.clashes == 0 && c.points[0] == 1);
        assert!(clash(2.0, 1.8) && clash(1.8, 2.0) && !clash(1.0, 1.4));
    }

    #[test]
    fn the_right_moment_matters() {
        // Con el aro lanzado, el balón llega tarde.
        let wrong = (0..100).map(|k| k as f32 * 0.02).find(|t| (hoop(t + FLIGHT) - hoop(*t)).abs() > 1.5).unwrap();
        let mut c = Court::default();
        c.shoot(0, wrong);
        c.land(wrong + FLIGHT);
        assert!(c.total() == 0 && c.shots[0].fate == Fate::Miss && !open(wrong) && open(best(0.0)));
        assert!(c.shoot(0, wrong + 0.5).is_none(), "aún va a por otro balón");
        // Buenos momentos hay de sobra, pero no todo el rato.
        let good = (0..3000).filter(|k| open(*k as f32 * 0.01)).count() as f32 / 3000.0;
        assert!((0.12..0.45).contains(&good), "{good}");
        assert!(c.shoot(1, SECONDS + 0.1).is_none());
    }

    fn game(lv: Difficulty, dt: f32) -> (u32, u32) {
        let (mut c, mut minds, mut t) = (Court::default(), [Shooter::default(), Shooter::default()], 0.0);
        while t < SECONDS + 1.0 {
            for i in 0..2 {
                if minds[i].think(i, &c, t, false, lv) {
                    c.shoot(i, t);
                }
            }
            c.land(t);
            t += dt;
        }
        (c.total(), c.clashes)
    }

    #[test]
    fn two_bots_do_fine_and_the_ranks_fit() {
        // También con la imagen a tirones: el resultado no puede depender del ordenador.
        for (lv, dt) in [(Difficulty::Easy, 1.0 / 60.0), (Difficulty::Medium, 1.0 / 60.0), (Difficulty::Hard, 1.0 / 60.0), (Difficulty::Medium, 0.1)] {
            let all: Vec<_> = (0..200).map(|_| game(lv, dt)).collect();
            let ranks = [Rank::A, Rank::B, Rank::C, Rank::D].map(|k| all.iter().filter(|x| Rank::above(x.0 as f32, RANKS) == k).count());
            println!("{lv:?}: media {:.1}, choques {:.1}, A-D {ranks:?}", all.iter().map(|x| x.0).sum::<u32>() as f32 / 200.0, all.iter().map(|x| x.1).sum::<u32>() as f32 / 200.0);
            if lv == Difficulty::Medium {
                assert!(ranks[1] + ranks[2] >= 160, "{ranks:?}");
            }
        }
        // Repartirse los lados y clavar el momento da para una A de sobra.
        let (mut c, mut t) = (Court::default(), 0.0);
        let mut who = 0;
        while t < SECONDS {
            if (hoop(t + FLIGHT) - hoop(t)).abs() < 0.2 && t - c.last(1 - who) > GAP && c.shoot(who, t).is_some() {
                who = 1 - who;
            }
            c.land(t);
            t += 1.0 / 60.0;
        }
        c.land(t + 1.0);
        println!("perfecto: {}", c.total());
        assert!(c.total() as f32 >= RANKS[0] + 2.0, "{}", c.total());
    }
}
