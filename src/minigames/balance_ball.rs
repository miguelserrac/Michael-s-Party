//! Bola en equilibrio: un circuito sobre las nubes, cada cual dentro de su esfera.

use super::decor::*;
use super::shared::{blimp, flag, gull};
use super::table::*;
use crate::props;
use super::*;
use crate::avatar::{Anim, AvatarAnim};
use crate::booth::dressed;
use crate::network::Pad;
use crate::textures::Tex;

const R: f32 = 0.5;
const PUSH: f32 = 9.5;
const DRAG: f32 = 1.5;
const LIMIT: f32 = 55.0;
const GRACE: f32 = 8.0;
/// Lo que se tarda en volver tras una caída.
const BACK: f32 = 1.1;

/// Tramo de suelo: x0, x1, z0, z1 y si tiene barandillas a lo largo.
#[derive(Clone, Copy)]
struct Deck(f32, f32, f32, f32, Tex, bool);

const DECKS: [Deck; 9] = [
    // Salida, ancha para ocho.
    Deck(-11.6, -7.4, 3.2, 6.8, Tex::Masonry, true),
    Deck(-7.4, 7.6, 3.8, 6.2, Tex::Wood, true),
    Deck(7.6, 10.6, -1.4, 6.4, Tex::Masonry, false),
    // La pasarela estrecha, sin barandilla.
    Deck(3.4, 7.6, -1.2, 1.2, Tex::Wood, true),
    Deck(-4.0, 3.4, -0.72, 0.72, Tex::Wood, false),
    Deck(-7.6, -4.0, -1.2, 1.2, Tex::Wood, true),
    Deck(-10.6, -7.6, -6.4, 1.4, Tex::Masonry, false),
    Deck(-7.6, 7.4, -6.9, -3.3, Tex::Wood, false),
    Deck(7.4, 11.4, -7.0, -3.2, Tex::Masonry, true),
];

/// Bloques fijos, por su centro; miden `BLOCK` de lado.
const BLOCKS: [Vec2; 3] = [Vec2::new(-1.4, 5.65), Vec2::new(3.2, 4.35), Vec2::new(0.0, -5.9)];
const BLOCK: f32 = 0.42;
/// Aspas que giran: centro y velocidad.
const ARMS: [(Vec2, f32); 2] = [(Vec2::new(-3.8, -5.1), 1.5), (Vec2::new(3.9, -5.1), -1.8)];
const ARM: f32 = 0.78;
/// Camino que sigue la CPU y con el que se mide el avance.
const PATH: [Vec2; 14] = [
    Vec2::new(-10.0, 5.0),
    Vec2::new(-3.0, 5.0),
    Vec2::new(-1.4, 4.4),
    Vec2::new(1.2, 5.0),
    Vec2::new(3.2, 5.55),
    Vec2::new(8.8, 5.0),
    Vec2::new(9.1, 0.0),
    Vec2::new(4.0, 0.0),
    Vec2::new(-9.1, 0.0),
    Vec2::new(-9.1, -5.0),
    Vec2::new(-3.8, -3.72),
    Vec2::new(0.0, -4.5),
    Vec2::new(3.9, -3.72),
    Vec2::new(9.4, -5.1),
];
/// Arcos de control: distancia recorrida a la que están y dónde se reaparece.
const GATES: [Vec2; 4] = [Vec2::new(-10.0, 5.0), Vec2::new(9.1, 2.2), Vec2::new(-5.8, 0.0), Vec2::new(-9.1, -3.6)];
/// Desde aquí se ha llegado.
const FINISH: f32 = 8.4;

fn on_deck(p: Vec2) -> bool {
    DECKS.iter().any(|d| (d.0..=d.1).contains(&p.x) && (d.2..=d.3).contains(&p.y))
}

/// Metros de camino hasta el punto más cercano, sin saltar de una pasarela a otra.
fn progress(p: Vec2, near: f32) -> f32 {
    let (mut run, mut best) = (0.0, (f32::INFINITY, near));
    for w in PATH.windows(2) {
        let (d, len) = (w[1] - w[0], w[0].distance(w[1]));
        let k = ((p - w[0]).dot(d) / (len * len)).clamp(0.0, 1.0);
        let s = run + k * len;
        let far = p.distance(w[0] + d * k);
        if far < best.0 && (s - near).abs() < 4.0 {
            best = (far, s);
        }
        run += len;
    }
    best.1
}

fn length() -> f32 {
    PATH.windows(2).map(|w| w[0].distance(w[1])).sum()
}

/// Punto del camino a `s` metros de la salida.
fn along(mut s: f32) -> Vec2 {
    for w in PATH.windows(2) {
        let len = w[0].distance(w[1]);
        if s <= len {
            return w[0].lerp(w[1], s / len);
        }
        s -= len;
    }
    PATH[PATH.len() - 1]
}

#[derive(Clone, Debug)]
struct Ball {
    p: Vec2,
    v: Vec2,
    /// Altura del centro mientras cae y su velocidad.
    y: f32,
    vy: f32,
    /// Segundos que faltan para reaparecer.
    lost: Option<f32>,
    gate: usize,
    s: f32,
    done: Option<f32>,
}

impl Ball {
    fn new(i: usize, n: usize) -> Self {
        let (row, k) = (i / 3, i % 3);
        let side = (n - row * 3).min(3) as f32;
        let p = Vec2::new(-8.6 - row as f32 * 1.12, 5.0 + (k as f32 - (side - 1.0) / 2.0) * 1.12);
        Self { p, v: Vec2::ZERO, y: R, vy: 0.0, lost: None, gate: 0, s: 0.0, done: None }
    }
}

fn arm_angle(k: usize, t: f32) -> f32 {
    ARMS[k].1 * t + k as f32
}

/// Aleja la bola de un obstáculo cuyo punto más cercano es `q`, que se mueve a `drag`.
fn bounce(b: &mut Ball, q: Vec2, reach: f32, drag: Vec2, spring: f32) -> bool {
    let d = b.p - q;
    let far = d.length();
    if far >= reach || far < 1e-4 {
        return false;
    }
    let out = d / far;
    b.p = q + out * reach;
    let into = (b.v - drag).dot(out);
    if into < 0.0 {
        b.v -= out * into * (1.0 + spring);
    }
    into < -1.5
}

/// Un instante de física para todas. Devuelve quién se ha caído y quién se ha golpeado.
fn step(balls: &mut [Ball], input: &[Vec2], t: f32, dt: f32) -> (Vec<usize>, Vec<usize>) {
    let (mut fell, mut hit) = (vec![], vec![]);
    for (i, b) in balls.iter_mut().enumerate() {
        if let Some(left) = &mut b.lost {
            *left -= dt;
            b.vy -= 16.0 * dt;
            b.y += b.vy * dt;
            b.p += b.v * dt;
            if *left <= 0.0 {
                // De vuelta al último arco, sin caer encima de nadie.
                let k = (i % 4) as f32 - 1.5;
                let gate = GATES[b.gate];
                let across = if b.gate == 2 { Vec2::Y * 0.4 } else { Vec2::X * 0.6 };
                *b = Ball { p: gate + across * k, v: Vec2::ZERO, y: R, vy: 0.0, lost: None, ..b.clone() };
                b.s = progress(b.p, progress(gate, [0.0, 21.5, 38.0, 48.0][b.gate]));
            }
            continue;
        }
        let want = if b.done.is_some() { Vec2::ZERO } else { input[i].clamp_length_max(1.0) };
        b.v += Vec2::new(want.x, -want.y) * PUSH * dt;
        b.v *= (-(if b.done.is_some() { 4.0 } else { DRAG }) * dt).exp();
        b.p += b.v * dt;
        for c in BLOCKS {
            let q = b.p.clamp(c - BLOCK, c + BLOCK);
            if bounce(b, q, R, Vec2::ZERO, 0.4) {
                hit.push(i);
            }
        }
        for (k, (c, w)) in ARMS.into_iter().enumerate() {
            let dir = Vec2::from_angle(arm_angle(k, t));
            let along = (b.p - c).dot(dir).clamp(-ARM, ARM);
            // El plano del suelo es XZ, así que el giro va al revés que en XY.
            let spin = Vec2::new(-dir.y, dir.x) * along * w;
            if bounce(b, c + dir * along, R + 0.13, spin, 0.7) {
                hit.push(i);
            }
        }
        for d in DECKS.iter().filter(|d| d.5) {
            for z in [d.2, d.3] {
                if (d.0..=d.1).contains(&b.p.x) && (b.p.y - z).abs() < R {
                    let q = Vec2::new(b.p.x, z);
                    // Solo frena a quien está dentro.
                    if (b.p.y - z).signum() == ((d.2 + d.3) / 2.0 - z).signum() {
                        bounce(b, q, R, Vec2::ZERO, 0.3);
                    }
                }
            }
        }
        // Topes en el fondo de la salida y de la meta.
        b.p.x = b.p.x.clamp(-11.6 + R, 11.4 - R);
        if !on_deck(b.p) {
            b.lost = Some(BACK);
            b.vy = 0.0;
            fell.push(i);
            continue;
        }
        b.s = progress(b.p, b.s);
        while GATES.get(b.gate + 1).is_some_and(|g| b.s > progress(*g, [21.5, 38.0, 48.0][b.gate]) - 0.3) {
            b.gate += 1;
        }
        if b.done.is_none() && b.p.x > FINISH && b.s > length() - 3.0 {
            b.done = Some(t);
        }
    }
    // Choques entre bolas.
    for i in 1..balls.len() {
        let (a, rest) = balls.split_at_mut(i);
        let b = &mut rest[0];
        for (j, a) in a.iter_mut().enumerate() {
            let d = b.p - a.p;
            let far = d.length();
            if far >= 2.0 * R || far < 1e-4 || a.lost.is_some() || b.lost.is_some() {
                continue;
            }
            let out = d / far;
            let gap = (2.0 * R - far) / 2.0;
            a.p -= out * gap;
            b.p += out * gap;
            let into = (b.v - a.v).dot(out);
            if into < 0.0 {
                a.v += out * into * 0.9;
                b.v -= out * into * 0.9;
                if into < -2.0 {
                    hit.extend([i, j]);
                }
            }
        }
    }
    (fell, hit)
}

/// Cómo conduce una CPU.
#[derive(Clone, Copy)]
struct Driver {
    pace: f32,
    wander: f32,
    phase: f32,
}

impl Driver {
    fn new(level: Difficulty) -> Self {
        Self { pace: by_level(level, [2.7, 3.7, 4.7]) * gauss(1.0, 0.06), wander: by_level(level, [0.55, 0.36, 0.2]), phase: 6.0 * rand::random::<f32>() }
    }

    fn input(&self, b: &Ball, t: f32) -> Vec2 {
        let goal = along(b.s + 1.25);
        let tight = (goal.y.abs() < 0.8 && goal.x.abs() < 4.6) as u8 as f32;
        let dir = (goal - b.p).normalize_or_zero();
        // Ante un aspa que viene hacia su lado, afloja y la deja pasar.
        let wait = ARMS.into_iter().enumerate().any(|(k, (c, w))| {
            let near = (0.3..1.9).contains(&(c.x - b.p.x)) && (b.p.y - c.y).abs() < 1.7;
            near && (0..4).any(|j| Vec2::from_angle(arm_angle(k, t) + w * 0.12 * j as f32).y.abs() > 0.86)
        });
        let want = dir * self.pace * (1.0 - 0.3 * tight) * if wait { 0.12 } else { 1.0 };
        let v = (want - b.v) * 0.62 + dir * self.pace * DRAG / PUSH;
        let sway = Vec2::new((t * 1.3 + self.phase).sin(), (t * 1.7 + self.phase * 2.0).sin()) * self.wander;
        Vec2::new(v.x + sway.x, -(v.y + sway.y))
    }
}

#[derive(Resource)]
struct Circuit {
    balls: Vec<Ball>,
    drivers: Vec<Driver>,
    knock: f32,
}

#[derive(Component)]
struct Shell(usize);
#[derive(Component)]
struct Arm(usize);

pub fn plugin(app: &mut App) {
    install(app, MinigameId::BalanceBall, setup, play);
}

/// Pasarelas de tabla y piedra, barandillas, arcos y banderines sobre un mar de nubes.
/// Suelo del valle que se ve muy abajo, entre las pasarelas.
const FLOOR: f32 = -27.0;

/// El valle, a vista de pájaro: huertas de colores, un río, bosquecillos y aldeas de juguete.
fn valley() -> Geo {
    let mut g = Geo::new();
    let river = |z: f32| 5.0 * (z * 0.12).sin() + 2.0 * (z * 0.31).cos();
    let crops = [hex(0x6fae3c), hex(0xc9a63a), hex(0x4b9440), hex(0xb8893a), hex(0x8cbc48), hex(0x589f4c), hex(0xc87a48)];
    g.tex(Tex::Plain).surface(190, 140, false, |u, v| {
        let p = Vec2::new((u - 0.5) * 130.0, 26.0 - v * 96.0);
        let far = ((-p.y - 34.0) / 30.0).clamp(0.0, 1.0);
        let bed = 1.0 - ((p.x - river(p.y)).abs() / 4.2).min(1.0);
        Vec3::new(p.x, FLOOR + 9.0 * far * (0.6 + 0.4 * (p.x * 0.14).sin()) + 0.5 * (p.x * 0.3).sin() * (p.y * 0.25).cos() - 1.6 * bed * bed, p.y)
    }, move |p, _| {
        let d = (p.x - river(p.z)).abs();
        if d < 3.4 {
            return hex(0xd8bc7c);
        }
        // Parcelas torcidas, cada una con su cultivo a surcos.
        let q = Vec2::from_angle(0.32).rotate(Vec2::new(p.x, p.z)) / Vec2::new(8.5, 6.4);
        let id = (q.x.floor() * 7.0 + q.y.floor() * 13.0) as i32;
        let c = crops[id.rem_euclid(7) as usize];
        if (q.x * if id % 2 == 0 { 3.0 } else { 0.0 } + q.y * if id % 2 == 0 { 0.0 } else { 3.0 }).fract().abs() < 0.5 { c } else { darken(c, 0.12) }
    });
    g.tex(Tex::Plain).surface(4, 60, false, |u, v| {
        let z = 26.0 - v * 90.0;
        Vec3::new(river(z) + (u - 0.5) * 4.6, FLOOR - 0.35, z)
    }, |_, _| hex(0x2f96cc));
    for k in 0..150usize {
        let p = Vec2::new((dice(k) - 0.5) * 92.0, 16.0 - 62.0 * dice(k + 500));
        // A corros, y lejos del río.
        if (p.x * 0.21).sin() * (p.y * 0.19).cos() > -0.1 && (p.x - river(p.y)).abs() > 4.4 {
            let r = 0.8 + 0.7 * dice(k + 90);
            g.tex(Tex::Leaf).ellipsoid_res(Vec3::new(p.x, FLOOR + r, p.y), Vec3::new(r, r * 1.15, r), mix(hex(0x4f9f48), hex(0x9ccf58), dice(k + 41)), 9, 6);
        }
    }
    for (x, z) in [(-20.0f32, 2.0f32), (17.0, -4.0), (-15.0, -18.0), (22.0, -22.0), (13.0, 9.0)] {
        for k in 0..6usize {
            let d = Vec2::from_angle(k as f32 * 1.1 + x) * (1.4 + 2.2 * dice(k + x.abs() as usize));
            let mut h = Geo::new();
            h.tex(Tex::Concrete).block(Vec3::Y * 0.5, Vec3::new(0.8, 0.5, 0.6), CREAM);
            h.tex(Tex::Brick).prism(&[Vec2::new(-0.95, 0.0), Vec2::new(0.95, 0.0), Vec2::new(0.0, 0.8)], 1.4, xyz(0.0, 1.0, 0.0), [hex(0xff8f70), hex(0xf0b060), hex(0xc87a9a)][k % 3]);
            g.append(&h, put(x + d.x, FLOOR + 0.2, z + d.y, k as f32, 1.3));
        }
        g.tex(Tex::Concrete).block(Vec3::new(x, FLOOR + 2.0, z), Vec3::new(0.6, 2.0, 0.6), Color::WHITE);
        g.tex(Tex::Brick).cone(Vec3::new(x, FLOOR + 4.0, z), 1.0, 1.7, hex(0xff8f70));
    }
    g
}

fn scenery(kit: &mut Kit) -> Vec<Entity> {
    let set = kit.scenery("balance_ball", 0, || {
        let mut g = Geo::new();
        for d in DECKS {
            let (cx, cz) = ((d.0 + d.1) / 2.0, (d.2 + d.3) / 2.0);
            let (hx, hz) = ((d.1 - d.0) / 2.0, (d.3 - d.2) / 2.0);
            if d.4 == Tex::Wood {
                // Tablones atravesados, con sus largueros por debajo.
                let k = (hx * 2.0 / 0.42).round() as usize;
                for i in 0..k {
                    let x = d.0 + (i as f32 + 0.5) * hx * 2.0 / k as f32;
                    g.tex(Tex::Wood).block(Vec3::new(x, -0.07, cz), Vec3::new(hx / k as f32 - 0.015, 0.07, hz), mix(hex(0xd7a068), hex(0xf0c58e), dice(i * 3 + d.0 as i32 as usize % 11)));
                }
                for s in [-0.7, 0.7] {
                    g.block(Vec3::new(cx, -0.24, cz + s * hz), Vec3::new(hx, 0.11, 0.09), WALNUT);
                }
            } else {
                g.tex(Tex::Masonry).rounded_box(Vec3::new(cx, -0.2, cz), Vec3::new(hx, 0.2, hz), 0.06, hex(0xf6ead6));
                // Peñasco flotante debajo.
                g.tex(Tex::Rock);
                let mut rock = Geo::new();
                rock.tex(Tex::Rock).surface(28, 12, true, |u, v| {
                    let a = u * std::f32::consts::TAU;
                    let r = (v.sqrt()) * (0.9 + 0.12 * (a * 5.0).sin() + 0.08 * (a * 9.0 + 1.0).cos());
                    Vec3::new(a.cos() * r, -1.0 + v * 0.85, a.sin() * r)
                }, |p, _| mix(hex(0x9c8877), hex(0xd9c3a8), p.y + 1.0));
                g.append(&rock, Transform::from_xyz(cx, -0.3, cz).with_scale(Vec3::new(hx * 0.98, 2.6, hz * 0.98)));
                for (k, (x, z)) in [(d.0 + 0.35, d.2 + 0.35), (d.1 - 0.35, d.2 + 0.35)].into_iter().enumerate() {
                    g.append(&props::bush(hex(0x7cc255), k as f32 + d.0), put(x, 0.0, z, 0.0, 0.42));
                    g.append(&props::flowers(PLAYER_COLORS[(k * 3 + 7) % 8], d.0), put(x + 0.3, 0.0, z - 0.1, 0.0, 0.8));
                }
            }
            if d.5 {
                for z in [d.2, d.3] {
                    let k = (hx * 2.0 / 1.2).ceil() as usize;
                    for i in 0..=k {
                        let x = d.0 + i as f32 * hx * 2.0 / k as f32;
                        g.tex(Tex::Wood).capsule(Vec3::new(x, 0.0, z), Vec3::new(x, 0.52, z), 0.055, 0.05, Color::WHITE);
                    }
                    g.tube(&[Vec3::new(d.0, 0.5, z), Vec3::new(d.1, 0.5, z)], 0.045, hex(0xff7f8d));
                    g.tube(&[Vec3::new(d.0, 0.27, z), Vec3::new(d.1, 0.27, z)], 0.03, Color::WHITE);
                }
            }
        }
        for x in [-11.6, 11.4] {
            let (z0, z1) = if x < 0.0 { (3.2, 6.8) } else { (-7.0, -3.2) };
            g.tex(Tex::Wood).tube(&[Vec3::new(x, 0.5, z0), Vec3::new(x, 0.5, z1)], 0.045, hex(0xff7f8d));
        }
        for c in BLOCKS {
            g.tex(Tex::Wood).rounded_box(Vec3::new(c.x, BLOCK, c.y), Vec3::splat(BLOCK), 0.05, hex(0xe0793c));
            for s in [-1.0f32, 1.0] {
                g.block_q(Vec3::new(c.x, BLOCK, c.y + BLOCK), Quat::from_rotation_z(s * 0.785), Vec3::new(0.5, 0.05, 0.02), hex(0xffe0b0));
            }
        }
        // Arcos de control: el camino cruza a lo largo de Z en 1 y 3, y de X en 2.
        for (k, c) in GATES.iter().enumerate().skip(1) {
            let turn = if k == 2 { std::f32::consts::FRAC_PI_2 } else { 0.0 };
            let w = if k == 2 { 1.2 } else { 1.5 };
            let mut a = Geo::new();
            for s in [-1.0f32, 1.0] {
                a.tex(Tex::Stripes).cylinder(Vec3::new(s * w, 0.0, 0.0), 0.1, 1.9, 0.02, Color::WHITE);
                a.tex(Tex::Plain).ball(Vec3::new(s * w, 1.98, 0.0), 0.15, GOLD);
            }
            bunting(&mut a, Vec3::new(-w, 1.85, 0.0), Vec3::new(w, 1.85, 0.0), 0.12);
            g.append(&a, put(c.x, 0.0, c.y, turn, 1.0));
        }
        // Meta.
        let mut a = Geo::new();
        checkers(&mut a, Vec3::ZERO, 9, 2, 0.4);
        g.append(&a, put(FINISH, 0.0, -5.1, std::f32::consts::FRAC_PI_2, 1.0));
        g.append(&finish_arch(3.7, 2.9), put(FINISH, 0.0, -5.1, std::f32::consts::FRAC_PI_2, 1.0));
        g.append(&trophy(), put(10.7, 0.0, -6.3, 0.0, 0.8));
        // Arcos de piedra e islitas flotando al fondo.
        for (k, (x, y, z, s)) in [(-13.5, 1.5, -13.0, 2.4), (13.0, 2.4, -15.0, 2.8), (1.0, 4.0, -21.0, 3.4), (-18.5, -1.5, 1.0, 1.7), (18.5, -2.0, 2.0, 1.7)].into_iter().enumerate() {
            let mut isle = Geo::new();
            isle.tex(Tex::Grass).ellipsoid(Vec3::ZERO, Vec3::new(1.5, 0.28, 1.1), hex(0xd2e6a0));
            isle.tex(Tex::Rock).surface(24, 10, true, |u, v| {
                let a = u * std::f32::consts::TAU;
                let r = v.sqrt() * (0.92 + 0.12 * (a * 4.0 + k as f32).sin());
                Vec3::new(a.cos() * r * 1.4, -1.6 + v * 1.6, a.sin() * r)
            }, |p, _| mix(hex(0x94806f), hex(0xd2bca0), (p.y + 1.6) / 1.6));
            if k < 3 {
                let arc: Vec<Vec3> = (0..=14).map(|i| { let a = i as f32 / 14.0 * std::f32::consts::PI; Vec3::new(a.cos() * 0.85, a.sin() * 1.3 + 0.1, 0.0) }).collect();
                isle.tex(Tex::Masonry).tube(&arc, 0.2, hex(0xfff0d8));
            } else {
                isle.append(&props::tree(hex(0x86c653), k as f32), put(0.1, 0.2, 0.0, 0.0, 0.55));
            }
            isle.append(&props::bush(hex(0x72b84a), k as f32), put(1.0, 0.2, 0.3, 0.0, 0.4));
            g.append(&isle, put(x, y, z, 0.3 * k as f32, s));
        }
        // Banderas en las esquinas y tiestos en los rellanos.
        for (k, (x, z)) in [(-11.4f32, 6.6f32), (11.2, 6.6), (-11.4, -6.8), (11.2, -3.4)].into_iter().enumerate() {
            g.append(&flag(PLAYER_COLORS[(k * 3 + 1) % 8], 2.3), put(x, 0.0, z, if x > 0.0 { std::f32::consts::PI } else { 0.0 }, 1.0));
        }
        g
    });
    let mut kids = vec![set, kit.toy(valley(), Transform::IDENTITY)];
    kids.extend(crate::sky::spawn(kit, hex(0xf6fbff), hex(0x4aa6f2)));
    // Cascadas que caen de los rellanos al valle.
    let sea = kit.mats.sea.clone();
    for (x, z, w) in [(-11.2f32, 4.4f32, 1.1f32), (10.6, -4.2, 1.2), (-10.2, -5.6, 0.9)] {
        let out = x.signum();
        let mut f = Geo::new();
        f.tex(Tex::Water).surface(6, 22, false, |u, v| {
            let d = 1.0 - v;
            Vec3::new(x + out * (0.55 + 2.4 * d.sqrt()), -0.45 - 24.0 * d, z + out * (0.5 - u) * w * (1.0 + 1.6 * d))
        }, |_, _| Color::WHITE);
        f.weigh(|_, _| Vec4::new(0.15, 0.0, 0.0, 1.0));
        let e = kit.geo(f, &sea, Transform::IDENTITY);
        kit.commands.entity(e).insert(NotShadowCaster);
        kids.push(e);
    }
    // Nubes sueltas a media altura: dejan ver el valle.
    let soft = kit.materials.add(StandardMaterial { perceptual_roughness: 1.0, reflectance: 0.0, emissive: LinearRgba::rgb(0.1, 0.1, 0.14), ..default() });
    let shapes = [0, 1, 2].map(|i| kit.meshes.add(props::cloud(i).build()));
    for k in 0..26usize {
        let at = Vec3::new((k as f32 / 25.0 - 0.5) * 72.0, -9.0 - 6.0 * dice(k + 100), 10.0 - 40.0 * dice(k + 200));
        let s = 1.3 + 1.7 * dice(k + 300);
        kids.push(kit.commands.spawn((
            Mesh3d(shapes[k % 3].clone()),
            MeshMaterial3d(soft.clone()),
            Transform::from_translation(at).with_scale(Vec3::new(s, s * 0.7, s)).with_rotation(Quat::from_rotation_y(k as f32)),
            NotShadowCaster,
            Cross { velocity: Vec3::X * (0.35 + 0.3 * dice(k + 7)), limit: 37.0 },
        )).id());
    }
    // Dirigibles y gaviotas, por debajo de las pasarelas.
    for (k, (x, y, z, c)) in [(-16.0f32, -5.0f32, 2.4f32, hex(0xff7a6a)), (9.0, -6.5, -2.4, hex(0xffc83a)), (-3.0, -4.6, -11.0, hex(0x8a7af0))].into_iter().enumerate() {
        let e = kit.toy(blimp(c), put(x, y, z, std::f32::consts::PI, 0.95));
        kit.commands.entity(e).insert(Cross { velocity: Vec3::X * (0.7 + 0.2 * k as f32), limit: 21.0 });
        kids.push(e);
    }
    for k in 0..6usize {
        let e = kit.toy(gull(), xyz(-19.0 + 6.5 * k as f32, -3.4 - 1.5 * dice(k), 7.0 - 3.4 * k as f32));
        kit.commands.entity(e).insert(Cross { velocity: Vec3::X * (1.7 + 0.8 * dice(k + 3)), limit: 21.0 });
        kids.push(e);
    }
    for (k, (c, _)) in ARMS.into_iter().enumerate() {
        let mut a = Geo::new();
        a.tex(Tex::Stripes).capsule(Vec3::X * -ARM, Vec3::X * ARM, 0.15, 0.15, Color::WHITE);
        a.tex(Tex::Metal).cylinder(Vec3::NEG_Y * 0.42, 0.13, 0.75, 0.05, hex(0x8a93a6));
        a.tex(Tex::Plain).ball(Vec3::Y * 0.38, 0.17, hex(0xff5a6a));
        let e = kit.toy(a, xyz(c.x, 0.45, c.y));
        kit.commands.entity(e).insert(Arm(k));
        kids.push(e);
    }
    kids
}

/// La esfera translúcida de un jugador, con dos aros para que se note que rueda.
fn shell(kit: &mut Kit, c: Color, at: Transform) -> Entity {
    let clear = kit.materials.add(StandardMaterial { base_color: lighten(c, 0.35).with_alpha(0.4), alpha_mode: AlphaMode::Blend, perceptual_roughness: 0.18, reflectance: 0.55, ..default() });
    let mut g = Geo::new();
    g.ellipsoid(Vec3::ZERO, Vec3::splat(R), Color::WHITE);
    let ball = kit.geo(g, &clear, at);
    let mut rings = Geo::new();
    for q in [Quat::IDENTITY, Quat::from_rotation_x(std::f32::consts::FRAC_PI_2), Quat::from_rotation_z(std::f32::consts::FRAC_PI_2)] {
        rings.tex(Tex::Plain).torus_oriented(Vec3::ZERO, q, R, 0.022, c);
    }
    let r = kit.toy(rings, Transform::IDENTITY);
    kit.commands.entity(ball).insert(NotShadowCaster);
    kit.adopt(ball, &[r]);
    ball
}

const INSIDE: f32 = 0.47;

fn setup(mut kit: Kit, session: Res<Session>, lobby: Res<Lobby>, mut rig: ResMut<CameraRig>) {
    let root = scene_root(&mut kit);
    let n = session.len();
    let mut kids = scenery(&mut kit);
    let balls: Vec<Ball> = (0..n).map(|i| Ball::new(i, n)).collect();
    for (i, b) in balls.iter().enumerate() {
        let at = xyz(b.p.x, 0.05, b.p.y).with_scale(Vec3::splat(INSIDE)).with_rotation(Quat::from_rotation_y(1.57));
        let a = player(&mut kit, &session, i, at, Anim::Idle);
        name_over(&mut kit, a, i, &session, 1.35);
        let s = shell(&mut kit, PLAYER_COLORS[i], xyz(b.p.x, R, b.p.y));
        kit.commands.entity(s).insert(Shell(i));
        kids.extend([a, s]);
    }
    kit.adopt(root, &kids);
    rig.cut_to(Vec3::new(0.0, 18.6, 16.8), Vec3::new(0.0, 0.0, 0.6), 0.6);
    // De la copa de la meta, marcha atrás por el circuito, hasta la salida.
    opening(&mut kit, &rig, vec![
        (Vec3::new(13.6, 3.4, -1.2), Vec3::new(8.6, 0.9, -5.4), 0.7),
        (Vec3::new(-2.0, 6.0, 5.4), Vec3::new(-3.4, 0.0, -1.6), 0.8),
        (Vec3::new(-7.4, 7.6, 14.0), Vec3::new(-5.0, 0.0, 3.6), 0.7),
    ], 0.0);
    kit.commands.insert_resource(Circuit { balls, drivers: (0..n).map(|_| Driver::new(lobby.difficulty)).collect(), knock: 0.0 });
}

fn play(
    mut kit: Kit,
    mut table: Table,
    mut s: ResMut<Circuit>,
    mut shells: Query<(&Shell, &mut Transform), (Without<Actor>, Without<Arm>)>,
    mut arms: Query<(&Arm, &mut Transform), (Without<Actor>, Without<Shell>)>,
    mut actors: Query<(&Actor, &mut Transform, &mut AvatarAnim), (Without<Shell>, Without<Arm>)>,
) {
    let s = &mut *s;
    let (n, t, dt) = (table.n(), table.t(), table.dt());
    let input: Vec<Vec2> = (0..n).map(|i| if table.bot(i) { s.drivers[i].input(&s.balls[i], t) } else { table.tilt(i) }).collect();
    let before: Vec<bool> = s.balls.iter().map(|b| b.done.is_some()).collect();
    // Pasos cortos: así nadie atraviesa una barandilla en un tirón.
    let steps = (dt / 0.012).ceil().max(1.0) as usize;
    let (mut fell, mut hit) = (vec![], vec![]);
    for k in 0..steps {
        let h = dt / steps as f32;
        let (f, b) = step(&mut s.balls, &input, t - dt + h * (k + 1) as f32, h);
        fell.extend(f);
        hit.extend(b);
    }
    for i in fell {
        sfx(&mut kit.commands, Sfx::Whoosh);
        jolt(&mut kit, i);
        let p = s.balls[i].p;
        burst(&mut kit, Vec3::new(p.x, -1.5, p.y), Color::WHITE, 12, 0.22, 2.0);
    }
    if !hit.is_empty() && t - s.knock > 0.16 {
        s.knock = t;
        sfx(&mut kit.commands, Sfx::Hop);
    }
    for i in 0..n {
        if s.balls[i].done.is_some() && !before[i] {
            table.record(i, t);
            hooray(&mut kit, Vec3::new(FINISH, 2.4, -5.1));
            pop_text(&mut kit, Vec3::new(9.4, 3.6, -5.1), &format!("¡{}!", table.session.name(i)), 34.0, accent(i), 2.0);
        }
    }
    for (b, mut at) in &mut shells {
        let b = &s.balls[b.0];
        let axis = Vec3::new(b.v.y, 0.0, -b.v.x);
        at.rotation = (Quat::from_scaled_axis(axis * dt / R) * at.rotation).normalize();
        at.translation = Vec3::new(b.p.x, b.y, b.p.y);
    }
    for (a, mut at, mut anim) in &mut actors {
        let b = &s.balls[a.0];
        at.translation = Vec3::new(b.p.x, b.y - R + 0.04, b.p.y);
        let v = b.v.length();
        if v > 0.4 && b.done.is_none() {
            let turn = Quat::from_rotation_y(b.v.x.atan2(b.v.y));
            at.rotation = at.rotation.slerp(turn, 1.0 - (-10.0 * dt).exp());
        }
        anim.speed = (v / 2.6).clamp(0.6, 2.2);
        anim.play(if b.lost.is_some() { Anim::Tumble } else if b.done.is_some() { Anim::Party } else if v > 0.5 { Anim::Run } else { Anim::Idle });
    }
    for (a, mut at) in &mut arms {
        at.rotation = Quat::from_rotation_y(-arm_angle(a.0, t));
    }
    table.clock(decimal((LIMIT - t).max(0.0), 0));
    let total = length() - 1.0;
    for i in 0..n {
        let b = &s.balls[i];
        table.score(i, match b.done {
            Some(at) => format!("{} s", decimal(at, 1)),
            None => format!("{:.0} %", (b.s / total * 100.0).clamp(0.0, 99.0)),
        });
        let text = if b.done.is_some() { "¡Has llegado!" } else if b.lost.is_some() { "¡A las nubes! Vuelves enseguida" } else { "Inclina hacia donde quieras rodar" };
        table.pad(i, text, b.done.is_none(), Pad::Tilt { flat: false });
    }
    let first = s.balls.iter().filter_map(|b| b.done).fold(f32::INFINITY, f32::min);
    if t > LIMIT || t > first + GRACE || s.balls.iter().all(|b| b.done.is_some()) {
        table.run.finish(outcomes(&s.balls));
    }
}

fn outcomes(balls: &[Ball]) -> Vec<Outcome> {
    let score: Vec<f32> = balls.iter().map(|b| b.done.unwrap_or(1000.0 - b.s.round())).collect();
    places(&score)
        .into_iter()
        .zip(balls)
        .map(|(place, b)| Outcome { place, detail: b.done.map_or_else(|| format!("{:.0} m de {:.0}", b.s, length()), |t| format!("{} s", decimal(t, 2))) })
        .collect()
}

pub fn miniature(kit: &mut Kit, kids: &mut Vec<Entity>) -> (Vec3, Vec3, f32, Color) {
    kids.extend(scenery(kit));
    for (i, (x, z)) in [(-2.9, 4.9), (0.9, 4.6), (5.4, 5.3)].into_iter().enumerate() {
        kids.push(kit.avatar_playing(&dressed(i + 2, [0, 5, 1][i]), put(x, 0.04, z, 1.2, INSIDE), Anim::Run, i as f32 * 0.3));
        kids.push(shell(kit, PLAYER_COLORS[i], xyz(x, R, z).with_rotation(Quat::from_rotation_z(i as f32))));
    }
    (Vec3::new(1.6, 8.4, 12.4), Vec3::new(0.9, -0.6, 1.5), 0.62, hex(0x9fd6ff))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_whole_path_is_on_solid_ground() {
        let mut last = 0.0;
        for k in 0..=(length() * 10.0) as usize {
            let s = k as f32 / 10.0;
            let p = along(s);
            assert!(on_deck(p), "{p} a {s} m");
            last = progress(p, last);
            assert!((last - s).abs() < 0.8, "{p}: {last} y no {s}");
            assert!(BLOCKS.iter().all(|c| (p - *c).abs().max_element() > BLOCK + 0.1), "bloque en {p}");
        }
        assert!(GATES.iter().all(|g| on_deck(*g)));
        for n in 1..=8 {
            assert!((0..n).all(|i| on_deck(Ball::new(i, n).p)));
        }
    }

    #[test]
    fn falling_costs_a_second_and_returns_to_the_last_gate() {
        let mut b = vec![Ball::new(0, 1)];
        b[0].p = Vec2::new(0.0, 0.0);
        b[0].s = progress(b[0].p, 34.0);
        b[0].gate = 1;
        b[0].v = Vec2::new(0.0, 6.0);
        let mut fell = 0;
        for k in 0..200 {
            fell += step(&mut b, &[Vec2::ZERO], k as f32 * 0.01, 0.01).0.len();
        }
        assert_eq!(fell, 1);
        assert!(b[0].lost.is_none() && b[0].p.distance(GATES[1]) < 1.2, "{:?}", b[0]);
    }

    fn race(level: Difficulty) -> f32 {
        let mut b: Vec<Ball> = (0..8).map(|i| Ball::new(i, 8)).collect();
        let d: Vec<Driver> = (0..8).map(|_| Driver::new(level)).collect();
        for k in 0..(LIMIT * 100.0) as usize {
            let t = k as f32 * 0.01;
            let input: Vec<Vec2> = b.iter().zip(&d).map(|(b, d)| d.input(b, t)).collect();
            step(&mut b, &input, t, 0.01);
        }
        assert!(b.iter().filter(|b| b.done.is_some()).count() >= 4, "{level:?}: {:?}", b.iter().map(|b| (b.s, b.done)).collect::<Vec<_>>());
        b.iter().filter_map(|b| b.done).fold(f32::INFINITY, f32::min)
    }

    #[test]
    fn bots_reach_the_finish() {
        let [easy, medium, hard] = [Difficulty::Easy, Difficulty::Medium, Difficulty::Hard].map(|l| (0..5).map(|_| race(l)).sum::<f32>() / 5.0);
        assert!(hard < medium && medium < easy, "{hard} {medium} {easy}");
        assert!(hard > 12.0, "{hard}");
    }
}
