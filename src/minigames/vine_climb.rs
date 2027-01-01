//! Liana trepadora: cada hoja está a un lado y hay que pulsar el suyo.

use super::decor::*;
use super::race::{Race, Tapper};
use super::shared::flurry;
use super::table::*;
use super::*;
use crate::avatar::{Anim, AvatarAnim};
use crate::booth::dressed;
use crate::network::Pad;
use crate::props;
use crate::textures::Tex;

const LEAVES: u32 = 30;
const GAP: f32 = 2.2;
/// Metros entre hojas y altura de la primera.
const RISE: f32 = 0.64;
const FIRST: f32 = 1.75;
const TOP: f32 = FIRST + RISE * LEAVES as f32;

#[derive(Resource)]
struct Jungle {
    race: Race,
    /// Lado de cada hoja: 0 izquierda, 1 derecha.
    sides: Vec<Vec<u8>>,
    bots: Vec<Tapper>,
    slip: Vec<f32>,
    grab: Vec<f32>,
    height: Vec<f32>,
}

/// Aplica una pulsación: `Some(true)` si trepa, `Some(false)` si resbala.
fn climb(race: &mut Race, sides: &[u8], i: usize, key: u8) -> Option<bool> {
    if !race.active(i) {
        return None;
    }
    let right = sides[race.steps[i] as usize] == key;
    if right {
        race.hit(i);
    } else {
        race.miss(i);
    }
    Some(right)
}

/// Señala la hoja que toca.
#[derive(Component)]
struct Cue(usize);

pub fn plugin(app: &mut App) {
    install(app, MinigameId::VineClimb, setup, play);
}

fn vine_x(y: f32, i: usize) -> f32 {
    0.1 * (y * 0.7 + i as f32).sin()
}

fn leaf_at(k: usize, side: u8, i: usize) -> Vec3 {
    let y = FIRST + k as f32 * RISE;
    Vec3::new(vine_x(y, i) + if side == 0 { -0.46 } else { 0.46 }, y, 0.12)
}

/// Tronco verde con sus hojas a los lados y una flor gigante arriba.
fn vine(sides: &[u8], i: usize) -> Geo {
    let mut g = Geo::new();
    let pts: Vec<Vec3> = (0..=70).map(|k| { let y = k as f32 / 70.0 * (TOP + 0.4); Vec3::new(vine_x(y, i), y, 0.0) }).collect();
    g.tex(Tex::Bark).tube_tapered(&pts, |v| 0.2 - 0.05 * v + 0.12 * (1.0 - v).powi(12), hex(0x6fae4a));
    // Una segunda liana, más fina, enroscada.
    let twist: Vec<Vec3> = (0..=260).map(|k| { let y = k as f32 / 260.0 * TOP; let a = y * 2.6; Vec3::new(vine_x(y, i) + a.cos() * 0.21, y, a.sin() * 0.21) }).collect();
    g.tube(&twist, 0.045, hex(0x93cf5c));
    for (k, s) in sides.iter().enumerate() {
        let p = leaf_at(k, *s, i);
        let out = if *s == 0 { -1.0f32 } else { 1.0 };
        let c = if k % 2 == 0 { hex(0x7ed957) } else { hex(0xa4e85c) };
        g.tex(Tex::Bark).capsule(Vec3::new(p.x - out * 0.38, p.y - 0.12, 0.05), p - Vec3::X * out * 0.1, 0.045, 0.035, hex(0x6fae4a));
        let mut l = Geo::new();
        l.tex(Tex::Leaf).surface(16, 10, false, |u, v| {
            let (a, w) = (u, (v - 0.5) * 2.0);
            let half = 0.26 * (a * std::f32::consts::PI).sin().max(0.0).powf(0.7);
            Vec3::new(a * 0.82, 0.13 * (a * 2.6).sin() - 0.05 * a, 0.0) + Vec3::new(0.0, 0.0, -w * half) + Vec3::Y * -0.05 * w * w
        }, |p, _| if p.z.abs() < 0.018 { lighten(c, 0.5) } else { c });
        // Se inclinan hacia la cámara para que se distinga bien el lado.
        g.append(&l, Transform::from_translation(p - Vec3::X * out * 0.12).with_rotation(Quat::from_rotation_y(if out < 0.0 { std::f32::consts::PI } else { 0.0 }) * Quat::from_rotation_x(0.95 * out)));
    }
    let top = Vec3::new(vine_x(TOP, i), TOP + 0.5, 0.0);
    for k in 0..9 {
        let a = k as f32 / 9.0 * std::f32::consts::TAU;
        g.tex(Tex::Cloth).ellipsoid_res(top + Vec3::new(a.cos() * 0.5, 0.08, a.sin() * 0.5), Vec3::new(0.32, 0.1, 0.32), lighten(PLAYER_COLORS[i], 0.15), 16, 9);
    }
    g.tex(Tex::Hair).ellipsoid(top + Vec3::Y * 0.1, Vec3::new(0.33, 0.2, 0.33), hex(0xffd23a));
    g
}

/// Árbol gigantesco de selva: raíces como aletas, tronco y copas a varias alturas.
fn giant(k: usize) -> Geo {
    let mut g = Geo::new();
    let r = 1.3 + 0.8 * dice(k);
    let bark = mix(hex(0x8a6242), hex(0xb08a5e), dice(k + 2));
    g.tex(Tex::Bark).surface(30, 26, true, |u, v| {
        let a = -u * std::f32::consts::TAU;
        let fin = 1.0 + 1.5 * (1.0 - v * 5.0).max(0.0).powi(2) * (0.6 + 0.5 * (a * 5.0).cos()) + 0.07 * (a * 9.0).sin();
        Vec3::new(a.cos() * r * fin + 0.8 * (v * 3.0 + k as f32).sin(), v * 34.0 - 0.5, a.sin() * r * fin)
    }, |p, _| mix(bark, hex(0x7d9a4e), (0.5 - p.y * 0.06).clamp(0.0, 0.4)));
    for j in 0..12 {
        let a = j as f32 * 2.4 + k as f32;
        let y = 5.0 + j as f32 * 2.3;
        let far = r + 1.2 + dice(j + k);
        let c = mix(hex(0x3f8f45), hex(0x86c950), dice(j * 3 + k));
        g.tex(Tex::Leaf);
        for m in 0..4 {
            let b = a + (m as f32 - 1.5) * 0.35;
            g.ellipsoid_res(Vec3::new(b.cos() * far, y + 0.3 * m as f32, b.sin() * far), Vec3::new(1.4, 0.55, 1.4) * (0.8 + 0.4 * dice(j + m)), c, 13, 7);
        }
        // Lianas colgando y alguna flor.
        let h = Vec3::new(a.cos() * far * 1.2, y, a.sin() * far * 1.2);
        g.tex(Tex::Bark).tube(&[h, h - Vec3::Y * (1.8 + dice(j)) + Vec3::X * 0.2, h - Vec3::Y * (3.6 + 2.0 * dice(j + 9))], 0.05, hex(0x6fa048));
        if j % 2 == 0 {
            g.append(&bloom(PLAYER_COLORS[(j + k) % 8]), Transform::from_translation(h * Vec3::new(1.0, 1.0, 1.0) + Vec3::new(0.0, 0.4, 0.3)).with_scale(Vec3::splat(1.3)));
        }
    }
    g
}

/// Flor exótica de cinco pétalos mirando a +Z.
fn bloom(c: Color) -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Cloth);
    for k in 0..5 {
        let d = Vec2::from_angle(k as f32 * 1.257 + 0.3) * 0.17;
        g.ellipsoid_res(d.extend(0.0), Vec3::new(0.15, 0.15, 0.05), c, 14, 9);
    }
    g.tex(Tex::Plain).ellipsoid_res(Vec3::Z * 0.05, Vec3::new(0.07, 0.07, 0.09), hex(0xffe07a), 12, 8);
    g
}

fn fern(k: usize) -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Leaf);
    for j in 0..9 {
        let a = j as f32 * 0.698 + k as f32;
        let d = Vec3::new(a.cos(), 0.0, a.sin());
        let c = mix(hex(0x4a9c46), hex(0x8fd458), dice(j + k));
        let pts: Vec<Vec3> = (0..=6).map(|i| { let v = i as f32 / 6.0; d * v * 1.1 + Vec3::Y * (1.1 * v - 0.95 * v * v) }).collect();
        for w in pts.windows(2) {
            let mid = (w[0] + w[1]) / 2.0;
            let r = 0.16 * (1.15 - mid.length() / 1.3);
            g.ellipsoid_res(mid, Vec3::new(r, 0.03, r), c, 8, 5);
        }
        g.tube(&pts, 0.022, darken(c, 0.2));
    }
    g
}

/// Loro de colores en pleno vuelo hacia +X.
fn parrot(c: Color, wing: Color) -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Hair).ellipsoid(Vec3::ZERO, Vec3::new(0.3, 0.14, 0.14), c).ellipsoid(Vec3::new(0.3, 0.09, 0.0), Vec3::new(0.14, 0.13, 0.12), c);
    for s in [-1.0f32, 1.0] {
        for k in 0..4 {
            let f = k as f32;
            g.ellipsoid_res(Vec3::new(0.08 - 0.06 * f, 0.08 + 0.1 * f, s * (0.18 + 0.17 * f)), Vec3::new(0.2 - 0.025 * f, 0.03, 0.14), if k < 2 { wing } else { lighten(wing, 0.3) }, 10, 6);
        }
        g.tex(Tex::Plain).ball(Vec3::new(0.38, 0.13, s * 0.085), 0.035, Color::WHITE).ball(Vec3::new(0.395, 0.135, s * 0.105), 0.02, COAL).tex(Tex::Hair);
    }
    for k in 0..3 {
        g.capsule(Vec3::new(-0.25, 0.0, 0.0), Vec3::new(-0.72, -0.05, 0.07 * (k as f32 - 1.0)), 0.05, 0.02, if k == 1 { hex(0xffc83a) } else { wing });
    }
    g.tex(Tex::Plain).capsule(Vec3::new(0.42, 0.08, 0.0), Vec3::new(0.5, 0.0, 0.0), 0.05, 0.015, hex(0xffa52e));
    g
}

/// Mono colgado de su cola: el origen está en la rama de la que cuelga.
fn monkey(c: Color) -> Geo {
    let mut g = Geo::new();
    let face = hex(0xf6d2a8);
    g.tex(Tex::Hair).tube(&[Vec3::ZERO, Vec3::new(0.1, -0.35, 0.0), Vec3::new(-0.06, -0.7, 0.0), Vec3::new(0.0, -0.95, -0.05)], 0.04, c);
    g.ellipsoid(Vec3::new(0.0, -1.2, 0.0), Vec3::new(0.2, 0.3, 0.17), c).ellipsoid_res(Vec3::new(0.0, -1.24, 0.1), Vec3::new(0.13, 0.2, 0.09), face, 14, 9);
    g.ellipsoid(Vec3::new(0.0, -1.66, 0.04), Vec3::new(0.24, 0.22, 0.2), c).ellipsoid_res(Vec3::new(0.0, -1.67, 0.15), Vec3::new(0.18, 0.16, 0.11), face, 16, 10);
    for s in [-1.0f32, 1.0] {
        g.tex(Tex::Hair).ball(Vec3::new(s * 0.25, -1.64, 0.02), 0.08, face);
        g.capsule(Vec3::new(s * 0.16, -1.38, 0.03), Vec3::new(s * 0.42, -1.75 + 0.1 * s, 0.1), 0.06, 0.05, c).ball(Vec3::new(s * 0.44, -1.79 + 0.1 * s, 0.11), 0.065, face);
        g.capsule(Vec3::new(s * 0.12, -0.98, 0.0), Vec3::new(s * 0.24, -0.72, 0.12), 0.07, 0.055, c);
        g.tex(Tex::Plain).ellipsoid_res(Vec3::new(s * 0.075, -1.7, 0.245), Vec3::new(0.03, 0.04, 0.018), COAL, 10, 7);
    }
    g.tex(Tex::Plain).tube(&[Vec3::new(-0.07, -1.58, 0.255), Vec3::new(0.0, -1.555, 0.265), Vec3::new(0.07, -1.58, 0.255)], 0.012, hex(0x9a4a40));
    g
}

fn scenery(kit: &mut Kit) -> Vec<Entity> {
    let set = kit.scenery("vine_climb", 0, || {
        let mut g = Geo::new();
        ground(&mut g, Tex::Grass, 0.0, 60.0, hex(0xb9d98a));
        for k in 0..15usize {
            let x = (k as f32 - 7.0) * 5.4 + 2.0 * dice(k + 3);
            g.append(&giant(k), put(x, 0.0, -9.0 - 11.0 * dice(k + 60), k as f32, 1.0 + 0.3 * dice(k)));
        }
        for k in 0..46usize {
            let x = (dice(k + 5) - 0.5) * 44.0;
            let z = if k % 3 == 0 { 1.6 + 1.6 * dice(k) } else { -1.8 - 6.0 * dice(k + 8) };
            match k % 4 {
                0 => g.append(&fern(k), put(x, 0.0, z, 0.0, 0.9 + 0.6 * dice(k))),
                1 => g.append(&props::bush(mix(hex(0x4f9b45), hex(0x9bd65a), dice(k)), k as f32), put(x, 0.0, z, 0.0, 1.1 + 0.6 * dice(k))),
                2 => {
                    g.append(&fern(k + 2), put(x, 0.0, z, 0.0, 1.1));
                    g.append(&bloom(PLAYER_COLORS[k % 8]), put(x, 0.85, z + 0.4, 0.0, 1.5))
                }
                _ => g.append(&props::rock(hex(0xa7a48e), k as f32), put(x, 0.0, z, 0.0, 1.3)),
            };
        }
        // Setas.
        for k in 0..12usize {
            let at = Vec3::new((dice(k + 90) - 0.5) * 26.0, 0.0, 2.0 + dice(k + 91));
            g.tex(Tex::Plain).cylinder(at, 0.06, 0.2, 0.02, CREAM);
            g.lathe(at + Vec3::Y * 0.17, &[(0.0, 0.0), (0.19, 0.0), (0.15, 0.11), (0.0, 0.16)], 20, hex(0xe8483f));
        }
        // Pasarelas y casetas de madera entre los árboles, a varias alturas.
        for (x, y, z, c) in [(-8.2f32, 6.4f32, -7.4f32, hex(0xffb04a)), (8.6, 11.0, -7.8, hex(0xff7f8d)), (-7.6, 16.2, -7.6, hex(0x5fc8c0))] {
            let mut hut = Geo::new();
            hut.tex(Tex::Wood).cylinder(Vec3::ZERO, 1.7, 0.2, 0.04, OAK).cylinder(Vec3::Y * 0.2, 1.05, 1.5, 0.03, hex(0xc98a52));
            hut.tex(Tex::Leaf).lathe(Vec3::Y * 1.55, &[(1.75, 0.0), (1.0, 0.65), (0.0, 1.25)], 22, hex(0xd8c06a));
            hut.tex(Tex::Lamp).ellipsoid(Vec3::new(0.0, 1.0, 0.98), Vec3::new(0.34, 0.45, 0.12), hex(0xffd888));
            for k in 0..12 {
                let d = Vec2::from_angle(k as f32 * std::f32::consts::FRAC_PI_6) * 1.6;
                hut.tex(Tex::Wood).capsule(Vec3::new(d.x, 0.2, d.y), Vec3::new(d.x, 0.75, d.y), 0.04, 0.04, WALNUT);
            }
            hut.torus(Vec3::Y * 0.75, 1.6, 0.045, WALNUT);
            bunting(&mut hut, Vec3::new(-1.6, 0.75, 0.5), Vec3::new(1.6, 0.75, 0.5), -0.25);
            hut.tex(Tex::Cloth).ellipsoid(Vec3::Y * 2.85, Vec3::splat(0.2), c);
            g.append(&hut, put(x, y, z, -x * 0.04, 1.0));
            // La liana que la une con el otro lado.
            let far = Vec3::new(-x * 1.5, y + 3.2, z - 1.4);
            let near = Vec3::new(x, y + 0.2, z);
            let rope: Vec<Vec3> = (0..=16).map(|i| { let v = i as f32 / 16.0; near.lerp(far, v) - Vec3::Y * 7.0 * v * (1.0 - v) }).collect();
            g.tex(Tex::Bark).tube(&rope, 0.07, hex(0x7fae4e));
            for (i, p) in rope.iter().enumerate().skip(2).step_by(3) {
                g.append(&bloom(PLAYER_COLORS[(i + 3) % 8]), Transform::from_translation(*p + Vec3::Z * 0.12).with_scale(Vec3::splat(1.6)));
            }
        }
        g
    });
    let mut kids = vec![set];
    // Cascada entre los troncos, de arriba del todo a su charca.
    let sea = kit.mats.sea.clone();
    let mut f = Geo::new();
    f.tex(Tex::Water).surface(10, 40, false, |u, v| {
        let d = 1.0 - v;
        Vec3::new((u - 0.5) * (2.6 + 1.2 * d), 0.1 + 33.0 * v, 0.25 * (u * 11.0).sin() + 1.2 * d.powi(6))
    }, |_, _| Color::WHITE);
    f.disc(Vec3::new(0.0, 0.06, 1.6), 3.2, Color::WHITE);
    f.weigh(|_, _| Vec4::new(0.2, 0.0, 0.0, 1.0));
    // Hilos de espuma sobre la cortina de agua y un hervor al pie.
    let foam = kit.paint(hex(0xf4fdff), false);
    for (x, z) in [(4.4f32, -8.0f32), (-13.0, -9.0)] {
        let mut w = Geo::new();
        for k in 0..16usize {
            let (u, y, len) = ((k as f32 + 0.5) / 16.0 - 0.5, 31.0 * dice(k * 3 + 1), 3.0 + 7.0 * dice(k + 8));
            let at = |y: f32| { let d = 1.0 - y / 33.0; Vec3::new(u * (2.6 + 1.2 * d), y, 0.3 + 1.2 * d.max(0.0).powi(6)) };
            w.tube_tapered(&[at(y), at(y + len * 0.5), at((y + len).min(33.0))], |t| 0.02 + 0.07 * (1.0 - t), Color::WHITE);
            let d = Vec2::from_angle(k as f32 * 2.4) * Vec2::new(1.9, 0.6);
            w.ellipsoid_res(Vec3::new(d.x, 0.1, 1.5 + d.y), Vec3::new(0.5, 0.3 + 0.25 * dice(k), 0.4), Color::WHITE, 12, 8);
        }
        kids.push(kit.geo(w, &foam, xyz(x, 0.0, z)));
        let copy = { let mut c = Geo::new(); c.append(&f, Transform::IDENTITY); c };
        kids.push(kit.geo(copy, &sea, xyz(x, 0.0, z)));
    }
    // Loros que cruzan y monos que se columpian.
    for k in 0..7usize {
        let (c, w) = [(hex(0xe8402f), hex(0x3f8fe8)), (hex(0x3fb85a), hex(0xffc83a)), (hex(0x3f7fe8), hex(0xffb03a))][k % 3];
        let e = kit.toy(parrot(c, w), xyz(-14.0 + 4.6 * k as f32, 3.0 + 2.7 * k as f32, -2.6 - 1.6 * dice(k)).with_scale(Vec3::splat(1.5)));
        kit.commands.entity(e).insert(Cross { velocity: Vec3::X * (1.5 + 1.1 * dice(k + 3)), limit: 16.0 });
        kids.push(e);
    }
    for (k, (x, y)) in [(-6.4f32, 5.4f32), (6.9, 8.2), (-6.7, 12.6), (6.2, 16.8), (7.4, 4.6)].into_iter().enumerate() {
        let e = kit.toy(monkey([hex(0x9a6238), hex(0xc08a4c)][k % 2]), xyz(x, y, -2.4).with_scale(Vec3::splat(1.15)));
        kit.commands.entity(e).insert(Sway { base: Quat::IDENTITY, axis: Vec3::Z, amp: 0.36, speed: 1.6 + 0.3 * dice(k), phase: k as f32 * 1.4 });
        // La rama de la que cuelga.
        let mut r = Geo::new();
        r.tex(Tex::Bark).capsule(Vec3::new(-x.signum() * 0.9, 0.05, 0.0), Vec3::new(x.signum() * 5.0, 0.7, -2.0), 0.09, 0.22, hex(0xa07a4e));
        for j in 0..5 {
            r.tex(Tex::Leaf).ellipsoid_res(Vec3::new(x.signum() * (-0.7 + 0.8 * j as f32), 0.32 + 0.1 * j as f32, 0.1 - 0.3 * j as f32), Vec3::new(0.55, 0.24, 0.42), mix(hex(0x4f9b45), hex(0x9bd65a), dice(j + k)), 12, 7);
        }
        let r = kit.toy(r, xyz(x, y, -2.4));
        kids.extend([e, r]);
    }
    kids.extend(flurry(kit, 60, hex(0xfff3a0), Vec3::new(9.0, 22.0, 3.0), -0.25, 0.035));
    kids.extend(crate::sky::spawn(kit, hex(0xd9f5dc), hex(0x4fb0d8)));
    // Rayos de sol entre las copas.
    let light = light_material(kit);
    for k in 0..7usize {
        let e = kit.geo(beam(hex(0x4a4020), 30.0, 2.6), &light, Transform::from_xyz((k as f32 - 3.0) * 6.0 + 2.0, 27.0, -5.0 - 3.0 * dice(k)).with_rotation(Quat::from_rotation_z(-0.42)));
        kit.commands.entity(e).insert((NotShadowCaster, Sway { base: Quat::from_rotation_z(-0.42), axis: Vec3::Z, amp: 0.03, speed: 0.4, phase: k as f32 }));
        kids.push(e);
    }
    // Nubes en altura y mariposas.
    for k in 0..12usize {
        let at = Vec3::new((dice(k) - 0.5) * 40.0, 11.0 + 11.0 * dice(k + 1), -5.0 - 4.0 * dice(k + 2));
        let e = kit.toy(props::cloud(k), Transform::from_translation(at).with_scale(Vec3::splat(1.0 + 1.2 * dice(k + 3))));
        kit.commands.entity(e).insert(Cross { velocity: Vec3::X * (0.2 + 0.3 * dice(k)), limit: 24.0 });
        kids.push(e);
    }
    for k in 0..9usize {
        let mut b = Geo::new();
        for s in [-1.0f32, 1.0] {
            b.tex(Tex::Cloth).ellipsoid_res(Vec3::new(s * 0.11, 0.03, 0.0), Vec3::new(0.11, 0.09, 0.012), PLAYER_COLORS[(k * 3) % 8], 12, 7);
        }
        b.tex(Tex::Plain).capsule(Vec3::NEG_Y * 0.07, Vec3::Y * 0.09, 0.016, 0.016, COAL);
        let at = Vec3::new((k as f32 - 4.0) * 2.6, 1.0 + 9.0 * dice(k + 4), 0.8 + dice(k));
        let e = kit.toy(b, Transform::from_translation(at));
        kit.commands.entity(e).insert(Bob { base: at, amp: 0.35, speed: 1.6 + dice(k), phase: k as f32 });
        kids.push(e);
    }
    kids
}

fn setup(mut kit: Kit, session: Res<Session>, lobby: Res<Lobby>, mut rig: ResMut<CameraRig>) {
    let root = scene_root(&mut kit);
    let n = session.len();
    let mut kids = scenery(&mut kit);
    let sides: Vec<Vec<u8>> = (0..n).map(|_| (0..LEAVES).map(|_| rand::random_range(0..2)).collect()).collect();
    let glow = kit.mats.glow.clone();
    for (i, x) in row(n, GAP).into_iter().enumerate() {
        kids.push(kit.toy(vine(&sides[i], i), xyz(x, 0.0, 0.0)));
        kids.push(player(&mut kit, &session, i, put(x, 0.0, 0.42, std::f32::consts::PI, 0.9), Anim::Climb));
        let mut c = Geo::new();
        c.torus_oriented(Vec3::ZERO, Quat::from_rotation_x(std::f32::consts::FRAC_PI_2), 0.42, 0.04, hex(0xfff27a));
        let c = kit.geo(c, &glow, xyz(x, FIRST, 0.6));
        kit.commands.entity(c).insert(Cue(i));
        kids.push(c);
    }
    kit.adopt(root, &kids);
    let (eye, look) = frame(&vec![0.0; n]);
    rig.cut_to(eye, look, 0.62);
    // Baja en picado desde la flor de la cima, por donde luego hay que subir.
    opening(&mut kit, &rig, vec![
        (Vec3::new(3.6, TOP + 2.2, 6.4), Vec3::new(0.0, TOP + 0.2, 0.0), 0.75),
        (Vec3::new(1.4, TOP * 0.45, 9.6), Vec3::new(0.0, TOP * 0.4, 0.0), 0.7),
    ], 0.0);
    let rate = by_level(lobby.difficulty, [2.1, 3.1, 4.3]);
    kit.commands.insert_resource(Jungle { race: Race::new(n, LEAVES, 45.0), sides, bots: (0..n).map(|_| Tapper::new(rate)).collect(), slip: vec![-9.0; n], grab: vec![-9.0; n], height: vec![0.0; n] });
}

/// Encuadre que abarca del último al primero y las hojas que les vienen.
fn frame(heights: &[f32]) -> (Vec3, Vec3) {
    let lo = heights.iter().copied().fold(f32::INFINITY, f32::min);
    let hi = heights.iter().copied().fold(0.0, f32::max);
    let (bottom, top) = (lo - 1.4, hi + FIRST + RISE * 6.6);
    let tall = (top - bottom) / 2.0 / 0.32;
    let wide = (heights.len() as f32 * GAP + 1.0) / 2.0 / (0.32 * 16.0 / 9.0);
    let look = Vec3::new(0.0, (bottom + top) / 2.0, 0.0);
    (look + Vec3::new(0.0, 0.6, tall.max(wide).max(11.0)), look)
}

fn play(mut kit: Kit, mut table: Table, mut s: ResMut<Jungle>, mut cues: Query<(&Cue, &mut Transform), Without<Actor>>, mut actors: Query<(&Actor, &mut Transform, &mut AvatarAnim), Without<Cue>>) {
    let s = &mut *s;
    let (n, t, dt, level) = (table.n(), table.t(), table.dt(), table.level());
    s.race.t = t;
    let xs = row(n, GAP);
    let mut taps = table.picked();
    for i in 0..n {
        if table.bot(i) && s.race.active(i) && s.bots[i].tap(t) {
            let right = s.sides[i][s.race.steps[i] as usize];
            taps.push((i, if rand::random::<f32>() < by_level(level, [0.12, 0.07, 0.03]) { 1 - right } else { right }));
        }
    }
    for (i, key) in taps {
        // Tras un resbalón cuesta un momento volver a agarrarse.
        if t - s.slip[i] < 0.28 {
            continue;
        }
        let k = s.race.steps[i] as usize;
        match climb(&mut s.race, &s.sides[i], i, key) {
            Some(true) => {
                s.grab[i] = t;
                let p = leaf_at(k, s.sides[i][k], i) + Vec3::X * xs[i];
                burst(&mut kit, p, hex(0xb8f07a), 4, 0.05, 1.2);
                if !table.bot(i) {
                    sfx(&mut kit.commands, Sfx::Hop);
                }
                if !s.race.active(i) {
                    table.record(i, t);
                    hooray(&mut kit, Vec3::new(xs[i], TOP + 1.5, 0.6));
                    pop_text(&mut kit, Vec3::new(xs[i], TOP + 2.8, 0.0), "¡Arriba!", 38.0, accent(i), 3.0);
                }
            }
            Some(false) => {
                s.slip[i] = t;
                s.bots[i].stumble(0.3);
                burst(&mut kit, Vec3::new(xs[i], s.height[i] + 1.2, 0.8), hex(0xff6a5a), 7, 0.07, 2.0);
                if !table.bot(i) {
                    sfx(&mut kit.commands, Sfx::Bad);
                    jolt(&mut kit, i);
                }
            }
            None => {}
        }
    }
    for i in 0..n {
        let goal = s.race.steps[i] as f32 * RISE;
        s.height[i] += (goal - s.height[i]) * (1.0 - (-13.0 * dt).exp());
    }
    for (a, mut at, mut anim) in &mut actors {
        let i = a.0;
        let up = !s.race.active(i);
        let y = s.height[i];
        let wobble = if t - s.slip[i] < 0.3 { 0.09 * (t * 50.0).sin() } else { 0.0 };
        at.translation = Vec3::new(xs[i] + vine_x(y + 1.0, i) + wobble, y + if up { 0.75 } else { 0.0 }, if up { 0.0 } else { 0.42 });
        at.rotation = Quat::from_rotation_y(if up { 0.0 } else { std::f32::consts::PI });
        anim.speed = if t - s.grab[i] < 0.4 { 1.7 } else { 0.35 };
        anim.play(if up { Anim::Party } else if t - s.slip[i] < 0.35 { Anim::Slip } else { Anim::Climb });
        if up {
            anim.speed = 1.0;
        }
    }
    for (c, mut at) in &mut cues {
        let i = c.0;
        match s.sides[i].get(s.race.steps[i] as usize) {
            Some(side) => {
                at.translation = leaf_at(s.race.steps[i] as usize, *side, i) + Vec3::new(xs[i] + if *side == 0 { -0.18 } else { 0.18 }, 0.0, 0.32);
                at.scale = Vec3::splat(1.0 + 0.1 * (t * 9.0).sin());
            }
            None => at.scale = Vec3::splat(0.001),
        }
    }
    let (eye, look) = frame(&s.height);
    table.rig.aim(eye, look, 0.62);
    table.rig.speed = 3.0;
    table.clock(decimal(t, 1));
    for i in 0..n {
        let k = s.race.steps[i];
        table.score(i, format!("{k}/{LEAVES}"));
        let on = s.race.active(i);
        table.pad(i, if on { format!("Te quedan {} hojas", LEAVES - k) } else { "¡Has coronado!".into() }, on, Pad::Sides);
    }
    if s.race.over() {
        let o = s.race.outcomes("hojas");
        table.run.finish(o);
    }
}

pub fn miniature(kit: &mut Kit, kids: &mut Vec<Entity>) -> (Vec3, Vec3, f32, Color) {
    kids.extend(scenery(kit));
    for (i, x) in row(3, 2.4).into_iter().enumerate() {
        let sides: Vec<u8> = (0..LEAVES as usize).map(|k| (dice(k * 3 + i) > 0.5) as u8).collect();
        kids.push(kit.toy(vine(&sides, i), xyz(x, 0.0, 0.0)));
        let y = [2.6, 4.2, 1.6][i];
        kids.push(kit.avatar_playing(&dressed(i + 3, [5, 0, 2][i]), put(x + 0.05, y, 0.42, 2.5, 0.9), Anim::Climb, i as f32 * 0.4));
    }
    (Vec3::new(0.0, 4.1, 10.8), Vec3::new(0.0, 4.0, 0.0), 0.62, hex(0xb9e8c4))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_right_side_climbs_and_the_wrong_one_slips() {
        let mut r = Race::new(1, LEAVES, 45.0);
        let sides: Vec<u8> = (0..LEAVES).map(|k| (k % 3 == 0) as u8).collect();
        assert_eq!(climb(&mut r, &sides, 0, 0), Some(false));
        assert_eq!(r.steps[0], 0, "del suelo no se baja");
        assert_eq!(climb(&mut r, &sides, 0, 1), Some(true));
        assert_eq!(climb(&mut r, &sides, 0, 0), Some(true));
        assert_eq!(r.steps[0], 2);
        assert_eq!(climb(&mut r, &sides, 0, 1), Some(false));
        assert_eq!(r.steps[0], 1);
        for k in 1..LEAVES as usize {
            r.t = k as f32;
            assert_eq!(climb(&mut r, &sides, 0, sides[k]), Some(true));
        }
        assert!(!r.active(0) && climb(&mut r, &sides, 0, 0).is_none(), "arriba ya no se resbala");
    }

    #[test]
    fn the_camera_shows_the_next_leaves_to_everybody() {
        for h in [vec![0.0], vec![0.0, 9.0], vec![3.0; 8]] {
            let (eye, look) = frame(&h);
            let half = (eye.z - look.z) * 0.32;
            for y in &h {
                let next = y + FIRST + RISE * 5.5;
                assert!(next < look.y + half && y - 0.2 > look.y - half, "{h:?}");
            }
        }
    }
}
