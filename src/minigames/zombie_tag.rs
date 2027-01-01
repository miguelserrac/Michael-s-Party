//! Pilla-pilla zombi: el patio de una mansión y mucha gente con ganas de abrazos.

use super::decor::*;
use super::shared::*;
use super::table::*;
use super::*;
use crate::avatar::{Anim, AvatarAnim};
use crate::booth::dressed;
use crate::props;
use crate::textures::Tex;

const SECONDS: f32 = 30.0;
const HALF: Vec2 = Vec2::new(7.4, 4.5);
const RUN: f32 = 4.7;
const TOUCH: f32 = 0.72;
/// Puertas por las que entran.
const DOORS: [Vec2; 4] = [Vec2::new(-9.2, 0.0), Vec2::new(9.2, 0.0), Vec2::new(-3.4, -6.2), Vec2::new(3.4, -6.2)];

/// Velocidad de los zombis: empiezan arrastrando los pies.
fn haste(t: f32) -> f32 {
    1.7 + 2.3 * (t / SECONDS).min(1.0)
}

/// Cuántos debe haber ya en el patio.
fn crowd(t: f32) -> usize {
    if t < 1.2 { 0 } else { (2.0 + (t - 1.2) / 2.6) as usize }.min(13)
}

#[derive(Clone, Debug)]
struct Zombie {
    m: Mover,
    /// Cada uno corre a su manera.
    pace: f32,
    body: Entity,
}

/// Hacia dónde tira un zombi: a por el vivo más cercano.
fn chase(at: Vec2, all: &[Mover]) -> Option<Vec2> {
    all.iter().filter(|m| !m.out).map(|m| m.at).min_by(|a, b| a.distance(at).total_cmp(&b.distance(at)))
}

/// La CPU huye de todos los zombis a la vez, sin dejarse arrinconar.
fn flee(me: Vec2, zombies: impl Iterator<Item = (Vec2, Vec2)>, sight: f32) -> Vec2 {
    let mut away = Vec2::ZERO;
    for (at, vel) in zombies {
        let d = me - (at + vel * 0.25);
        let far = d.length().max(0.1);
        if far < sight {
            // De lado: rodearlos funciona mejor que salir corriendo en línea recta.
            let side = d.perp() * d.perp().dot(-me).signum();
            away += (d * 0.75 + side * 0.65) / (far * far * far);
        }
    }
    let wall = Vec2::new(1.0 / (HALF.x + 0.6 - me.x) - 1.0 / (HALF.x + 0.6 + me.x), 1.0 / (HALF.y + 0.6 - me.y) - 1.0 / (HALF.y + 0.6 + me.y));
    (away - wall * 0.55 - me * 0.03) * 3.0
}

#[derive(Resource)]
struct Yard {
    all: Vec<Mover>,
    lost: Vec<Option<f32>>,
    zombies: Vec<Zombie>,
    root: Entity,
    ended: Option<f32>,
}

pub fn plugin(app: &mut App) {
    install(app, MinigameId::ZombieTag, setup, play);
}

/// Zombi de trapo: ojos saltones, un diente y los brazos por delante.
fn zombie(k: usize) -> Geo {
    let skin = [hex(0x8fc98a), hex(0x7fbfae), hex(0xa8c77a)][k % 3];
    let coat = [hex(0x6a4a7c), hex(0x4a6a8c), hex(0x8c5a3c), hex(0x5a7a4a)][k % 4];
    let mut g = Geo::new();
    g.tex(Tex::Cloth);
    for s in [-1.0f32, 1.0] {
        g.capsule(Vec3::new(s * 0.14, 0.12, 0.03 * s), Vec3::new(s * 0.13, 0.72, 0.0), 0.1, 0.12, darken(coat, 0.35));
        g.tex(Tex::Plain).ellipsoid(Vec3::new(s * 0.15, 0.08, 0.06 + 0.04 * s), Vec3::new(0.12, 0.08, 0.19), hex(0x4a3a34));
        g.tex(Tex::Cloth).capsule(Vec3::new(s * 0.3, 1.2, 0.0), Vec3::new(s * 0.26, 1.16 + 0.05 * s, 0.44), 0.1, 0.085, coat);
        g.tex(Tex::Skin).capsule(Vec3::new(s * 0.26, 1.16 + 0.05 * s, 0.44), Vec3::new(s * 0.22, 1.1 + 0.05 * s, 0.72), 0.06, 0.055, skin);
        g.ball(Vec3::new(s * 0.22, 1.09 + 0.05 * s, 0.77), 0.085, skin);
    }
    g.tex(Tex::Cloth).lathe(Vec3::Y * 0.62, &[(0.27, 0.0), (0.3, 0.1), (0.3, 0.5), (0.2, 0.68), (0.0, 0.7)], 20, coat);
    // Parche y desgarrones.
    g.block_q(Vec3::new(0.12, 0.92, 0.29), Quat::from_rotation_z(0.2), Vec3::new(0.09, 0.08, 0.02), lighten(coat, 0.4));
    for j in 0..5 {
        g.prism(&[Vec2::new(-0.07, 0.0), Vec2::new(0.0, -0.14), Vec2::new(0.07, 0.0)], 0.03, Transform::from_xyz(-0.22 + j as f32 * 0.11, 0.64, 0.25), coat);
    }
    g.tex(Tex::Skin).ellipsoid(Vec3::new(0.02, 1.62, 0.04), Vec3::new(0.29, 0.31, 0.27), skin);
    for (s, r) in [(-1.0f32, 0.105f32), (1.0, 0.08)] {
        g.tex(Tex::Plain).ball(Vec3::new(0.02 + s * 0.12, 1.68, 0.25), r, Color::WHITE);
        g.ball(Vec3::new(0.04 + s * 0.12, 1.67, 0.25 + r * 0.78), r * 0.4, COAL);
        g.tex(Tex::Skin).ellipsoid(Vec3::new(0.02 + s * 0.3, 1.6, 0.02), Vec3::new(0.04, 0.08, 0.06), darken(skin, 0.1));
    }
    g.tex(Tex::Plain).ellipsoid(Vec3::new(0.03, 1.47, 0.25), Vec3::new(0.13, 0.055, 0.05), hex(0x4a2a34)).block(Vec3::new(0.07, 1.5, 0.29), Vec3::new(0.025, 0.03, 0.01), CREAM);
    for j in 0..5 {
        let a = -0.7 + j as f32 * 0.35;
        g.tex(Tex::Hair).capsule(Vec3::new(a.sin() * 0.2, 1.86, 0.0), Vec3::new(a.sin() * 0.34, 2.03, -0.04), 0.045, 0.015, hex(0x4a4a3a));
    }
    g
}

/// Calabaza con cara, encendida por dentro.
fn pumpkin(s: usize) -> Geo {
    let mut g = Geo::new();
    for k in 0..9 {
        let a = k as f32 / 9.0 * std::f32::consts::TAU;
        g.tex(Tex::Plain).ellipsoid(Vec3::new(a.cos() * 0.22, 0.36, a.sin() * 0.22), Vec3::new(0.27, 0.36, 0.27), if k % 2 == 0 { hex(0xf08a24) } else { hex(0xe57a1a) });
    }
    g.tex(Tex::Bark).capsule(Vec3::Y * 0.68, Vec3::new(0.07, 0.9, 0.0), 0.07, 0.045, hex(0x5f7a3a));
    g.tex(Tex::Lamp);
    for x in [-0.17f32, 0.17] {
        g.prism(&[Vec2::new(-0.09, 0.0), Vec2::new(0.09, 0.0), Vec2::new(0.02 * x.signum(), 0.15)], 0.06, Transform::from_xyz(x, 0.42, 0.45), hex(0xffe27a));
    }
    let grin = if s.is_multiple_of(2) { 0.12 } else { 0.07 };
    g.prism(&[Vec2::new(-0.24, 0.05), Vec2::new(-0.12, -0.03), Vec2::new(-0.06, 0.02), Vec2::new(0.0, -grin), Vec2::new(0.06, 0.02), Vec2::new(0.12, -0.03), Vec2::new(0.24, 0.05), Vec2::new(0.0, -grin - 0.05)], 0.06, Transform::from_xyz(0.0, 0.27, 0.45), hex(0xffe27a));
    g
}

/// Árbol pelado y retorcido.
fn twisted(seed: usize) -> Geo {
    let mut g = Geo::new();
    let c = hex(0x5a4454);
    g.tex(Tex::Bark);
    let lean = dice(seed) - 0.5;
    let trunk = [Vec3::ZERO, Vec3::new(0.25 * lean, 0.9, 0.1), Vec3::new(-0.3 * lean, 1.8, -0.1), Vec3::new(0.5 * lean, 2.8, 0.0)];
    g.tube_tapered(&trunk, |k| 0.34 - 0.2 * k, c);
    for k in 0..7 {
        let a = k as f32 * 2.1 + seed as f32;
        let from = trunk[2].lerp(trunk[3], (k as f32 * 0.17).min(1.0));
        let out = Vec3::new(a.cos(), 0.35 + 0.3 * dice(seed + k), a.sin());
        g.tube_tapered(&[from, from + out * 0.7, from + out * 1.2 + Vec3::Y * 0.35, from + out * 1.5 - Vec3::Y * 0.05], |k| 0.13 * (1.0 - 0.85 * k), c);
    }
    g
}

fn tomb(k: usize) -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Rock).rounded_box(Vec3::Y * 0.4, Vec3::new(0.36, 0.42, 0.1), 0.08, hex(0x9a9aae));
    g.append(&{ let mut c = Geo::new(); c.tex(Tex::Rock).cylinder_z(Vec3::ZERO, 0.36, 0.1, hex(0x9a9aae)); c }, xyz(0.0, 0.8, 0.0));
    g.tex(Tex::Rock).rounded_box(Vec3::Y * 0.06, Vec3::new(0.5, 0.08, 0.22), 0.05, hex(0x7f7f95));
    if k.is_multiple_of(2) {
        g.tex(Tex::Plain).append(&props::heart(hex(0x6a6a80)), xyz(0.0, 0.75, 0.1).with_scale(Vec3::splat(0.26)));
    } else {
        g.tex(Tex::Plain).block(Vec3::new(0.0, 0.82, 0.11), Vec3::new(0.05, 0.18, 0.02), hex(0x6a6a80)).block(Vec3::new(0.0, 0.88, 0.11), Vec3::new(0.14, 0.045, 0.02), hex(0x6a6a80));
    }
    g
}

/// Fantasmita de sábana, de 1,1 de alto.
fn ghost() -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Cloth).surface(30, 14, true, |u, v| {
        let (a, y) = (-u * std::f32::consts::TAU, 1.0 - v);
        let r = 0.3 * (1.0 - (1.0 - y).powi(6)).max(0.0).sqrt() + 0.13 * y * y + 0.05 * (a * 5.0).sin() * y;
        Vec3::new(a.cos() * r, 1.1 * (1.0 - y), a.sin() * r)
    }, |p, _| mix(hex(0xc9c4f4), Color::WHITE, p.y));
    for s in [-1.0f32, 1.0] {
        g.tex(Tex::Plain).ellipsoid(Vec3::new(s * 0.1, 0.8, 0.27), Vec3::new(0.05, 0.08, 0.04), COAL);
        g.tex(Tex::Cloth).capsule(Vec3::new(s * 0.24, 0.62, 0.1), Vec3::new(s * 0.44, 0.76, 0.2), 0.09, 0.06, Color::WHITE);
    }
    g.tex(Tex::Plain).ellipsoid(Vec3::new(0.0, 0.62, 0.3), Vec3::new(0.05, 0.07, 0.04), hex(0x5a3a5a));
    g
}

/// Mano que sale de la tierra pidiendo compañía.
fn grave_hand() -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Sand).ellipsoid(Vec3::ZERO, Vec3::new(0.36, 0.13, 0.3), hex(0x5a4a58));
    g.tex(Tex::Cloth).capsule(Vec3::ZERO, Vec3::Y * 0.26, 0.1, 0.11, hex(0x6a4a7c));
    g.tex(Tex::Skin).capsule(Vec3::Y * 0.2, Vec3::Y * 0.5, 0.06, 0.065, hex(0x8fc98a)).ellipsoid(Vec3::Y * 0.58, Vec3::new(0.12, 0.12, 0.07), hex(0x8fc98a));
    for k in 0..4 {
        let x = -0.09 + k as f32 * 0.06;
        g.tube(&[Vec3::new(x, 0.64, 0.0), Vec3::new(x * 1.5, 0.76, 0.02), Vec3::new(x * 1.7, 0.82, 0.09)], 0.026, hex(0x8fc98a));
    }
    g
}

/// Velas a medio derretir.
fn candles(k: usize) -> Geo {
    let mut g = Geo::new();
    for j in 0..3 {
        let a = j as f32 * 2.1 + k as f32;
        let (at, h) = (Vec3::new(a.cos() * 0.13, 0.0, a.sin() * 0.13), 0.16 + 0.16 * dice(k * 3 + j));
        g.tex(Tex::Plain).cylinder(at, 0.065, h, 0.02, hex(0xf3e6cf)).ellipsoid_res(at, Vec3::new(0.12, 0.03, 0.12), hex(0xf3e6cf), 10, 5);
        g.tex(Tex::Lamp).ellipsoid_res(at + Vec3::Y * (h + 0.07), Vec3::new(0.03, 0.07, 0.03), hex(0xffc04a), 8, 6);
    }
    g
}

fn scenery(kit: &mut Kit) -> Vec<Entity> {
    let set = kit.scenery("zombie_tag", 0, || {
        let mut g = Geo::new();
        g.tex(Tex::Cobble).block(Vec3::new(0.0, -0.1, -0.2), Vec3::new(HALF.x + 0.9, 0.1, HALF.y + 1.0), hex(0x9c97b8));
        g.tex(Tex::Grass).disc(Vec3::Y * -0.12, 70.0, hex(0x6a8a6a));
        // Un sello en el centro del patio.
        g.tex(Tex::Cobble).lathe(Vec3::Y * 0.012, &[(2.1, 0.0), (1.75, 0.0)], 44, hex(0xc3b6dd));
        g.tex(Tex::Rock).prism(&star_outline(5, 1.5, 0.7), 0.012, Transform::from_xyz(0.0, 0.008, 0.0).with_rotation(Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2)), hex(0xb4a5d2));
        // Musgo entre las losas y hojas secas que nadie barre.
        for k in 0..16usize {
            let (x, z) = ((dice(k) * 2.0 - 1.0) * HALF.x, (dice(k + 40) * 2.0 - 1.0) * HALF.y);
            g.tex(Tex::Grass).ellipsoid_res(Vec3::new(x, -0.012, z), Vec3::new(0.25 + 0.45 * dice(k + 7), 0.02, 0.16 + 0.26 * dice(k + 9)), hex(0x7a9484), 16, 4);
        }
        for k in 0..90usize {
            let (x, z) = ((dice(k + 100) * 2.0 - 1.0) * (HALF.x + 0.6), (dice(k + 300) * 2.0 - 1.0) * (HALF.y + 0.5));
            let q = Quat::from_rotation_y(k as f32) * Quat::from_rotation_x(-1.45 + 0.3 * dice(k));
            g.tex(Tex::Leaf).prism(&[Vec2::new(0.0, -0.12), Vec2::new(0.07, 0.0), Vec2::new(0.0, 0.14), Vec2::new(-0.07, 0.0)], 0.008, xyz(x, 0.02, z).with_rotation(q), [hex(0xd9772e), hex(0xc24a3a), hex(0xe0a83a), hex(0x8a4a6a)][k % 4]);
        }
        // Verja de hierro con huecos por donde entran.
        let mut post = |x: f32, z: f32| {
            if DOORS.iter().any(|d| (d.x - x).abs() < 1.3 && (d.y - z).abs() < 1.6) {
                return;
            }
            g.tex(Tex::Metal).capsule(Vec3::new(x, 0.0, z), Vec3::new(x, 1.35, z), 0.045, 0.045, hex(0x3a3450)).cone(Vec3::new(x, 1.38, z), 0.09, 0.22, hex(0x3a3450));
        };
        for k in 0..36 {
            post(-8.4 + k as f32 * 0.48, -5.4);
        }
        for k in 0..18 {
            for x in [-8.6, 8.6] {
                post(x, -5.0 + k as f32 * 0.55);
            }
        }
        for d in DOORS {
            let across = if d.y == 0.0 { Vec2::Y } else { Vec2::X };
            for s in [-1.0f32, 1.0] {
                let p = d * Vec2::new(0.935, 0.87) + across * s * 1.35;
                g.tex(Tex::Masonry).rounded_box(Vec3::new(p.x, 0.85, p.y), Vec3::new(0.28, 0.85, 0.28), 0.05, hex(0xa79fc4));
                g.append(&candles((d.x * 3.0 + s) as i32 as usize & 15), xyz(p.x - 0.42 * p.x.signum() * (d.y == 0.0) as i32 as f32, 0.0, p.y + 0.42));
                g.append(&pumpkin(s as i32 as usize), put(p.x, 1.7, p.y, if d.y == 0.0 { -d.x.signum() * 1.2 } else { 0.0 }, 0.62));
            }
        }
        // La mansión del fondo, con ventanas encendidas y torreones torcidos.
        let wall_c = hex(0x7a6a96);
        g.tex(Tex::Masonry).block(Vec3::new(0.0, 3.0, -13.0), Vec3::new(8.0, 3.2, 1.6), wall_c);
        for (x, h, r) in [(-8.2f32, 8.4, 1.5f32), (8.2, 7.4, 1.6), (0.0, 9.6, 1.3)] {
            g.tex(Tex::Masonry).cylinder(Vec3::new(x, 0.0, -12.4), r, h, 0.05, lighten(wall_c, 0.08));
            g.tex(Tex::Tiles).lathe(Vec3::new(x, h, -12.4), &[(r + 0.5, 0.0), (r * 0.5, 1.6), (0.12, 3.4), (0.0, 3.5)], 24, hex(0x4a3a6c));
            for y in [2.2, 4.6, 6.6] {
                if y + 1.0 < h {
                    g.tex(Tex::Lamp).rounded_box(Vec3::new(x, y, -12.4 + r), Vec3::new(0.34, 0.6, 0.06), 0.05, hex(0xffcf5a));
                    g.tex(Tex::Wood).block(Vec3::new(x, y, -12.32 + r), Vec3::new(0.04, 0.6, 0.03), COAL).block(Vec3::new(x, y, -12.32 + r), Vec3::new(0.34, 0.04, 0.03), COAL);
                }
            }
        }
        for x in [-5.0f32, -2.7, 2.7, 5.0] {
            for y in [1.9, 4.4] {
                g.tex(Tex::Lamp).rounded_box(Vec3::new(x, y, -11.38), Vec3::new(0.5, 0.72, 0.05), 0.05, if dice((x * 3.0 + y) as i32 as usize & 63) < 0.75 { hex(0xffcf5a) } else { hex(0x4a4a72) });
                g.tex(Tex::Wood).block(Vec3::new(x, y, -11.32), Vec3::new(0.05, 0.72, 0.03), COAL).block(Vec3::new(x, y, -11.32), Vec3::new(0.5, 0.05, 0.03), COAL);
            }
        }
        // Portón entre columnas, con su escalinata y luz dentro.
        for k in 0..3 {
            g.tex(Tex::Masonry).block(Vec3::new(0.0, 0.12 + 0.2 * k as f32, -9.6 - 0.45 * k as f32), Vec3::new(2.2 - 0.3 * k as f32, 0.12, 0.5), hex(0xa79fc4));
        }
        g.tex(Tex::Wood).rounded_box(Vec3::new(0.0, 1.75, -11.0), Vec3::new(0.95, 1.35, 0.1), 0.08, hex(0x5a3448));
        g.tex(Tex::Lamp).prism(&[Vec2::new(-0.95, 0.0), Vec2::new(0.95, 0.0), Vec2::new(0.6, 0.55), Vec2::new(0.0, 0.78), Vec2::new(-0.6, 0.55)], 0.12, xyz(0.0, 3.1, -11.0), hex(0xffb84a));
        for s in [-1.0f32, 1.0] {
            g.tex(Tex::Metal).torus_oriented(Vec3::new(s * 0.25, 1.7, -10.88), Quat::from_rotation_x(std::f32::consts::FRAC_PI_2), 0.12, 0.03, GOLD);
            g.append(&column(3.3, 0.26, hex(0xb4abcf)), xyz(s * 1.55, 0.4, -10.4));
            g.append(&pumpkin(1), put(s * 1.75, 0.2, -9.5, -s * 0.4, 0.8));
            // Hiedra que trepa por la fachada.
            for k in 0..22usize {
                let (x, y) = (s * (6.6 - 1.1 * dice(k) - 0.6 * dice(k + 3)), 0.3 + 5.2 * dice(k + 60));
                g.tex(Tex::Leaf).ellipsoid_res(Vec3::new(x, y, -11.36), Vec3::new(0.42, 0.32, 0.12), mix(hex(0x3f6a52), hex(0x5f8f5a), dice(k + 80)), 10, 6);
            }
        }
        g.tex(Tex::Cobble).block(Vec3::new(0.0, -0.1, -7.6), Vec3::new(1.5, 0.06, 2.0), hex(0x8f89ac));
        let roof = [Vec2::new(-8.6, 0.0), Vec2::new(8.6, 0.0), Vec2::new(5.6, 2.6), Vec2::new(-5.6, 2.6)];
        g.tex(Tex::Tiles).prism(&roof, 4.0, xyz(0.0, 6.1, -13.0), hex(0x4a3a6c));
        for k in 0..15usize {
            let s = if k % 2 == 0 { -1.0f32 } else { 1.0 };
            g.append(&twisted(k), put(s * (10.6 + 7.0 * dice(k)), -0.1, 2.0 - 13.0 * dice(k + 31), k as f32, 1.1 + 0.6 * dice(k + 4)));
            g.append(&tomb(k), put(s * (10.2 + 3.6 * dice(k + 50)), -0.1, 4.0 - 8.0 * dice(k + 60), -s * 0.5 + dice(k) * 0.4, 1.0));
            if k % 2 == 0 {
                g.append(&pumpkin(k), put(s * (9.8 + 2.0 * dice(k + 70)), -0.1, 5.2 - 9.0 * dice(k + 80), -s * 0.6, 0.6 + 0.5 * dice(k + 90)));
            }
        }
        g.append(&moon(hex(0xfff0c0)), put(9.5, 15.5, -30.0, 0.0, 3.0));
        for (x, z) in [(-8.2f32, 4.9f32), (8.2, 4.9), (-6.6, -5.6), (6.6, -5.6), (0.0, -5.8)] {
            // La del centro es la luz del porche: una farola ahí taparía la puerta.
            if x != 0.0 {
                g.append(&lamp_post(), xyz(x, -0.1, z));
            }
        }
        g
    });
    let mut kids = vec![];
    for (x, z) in [(-8.2f32, 4.9f32), (8.2, 4.9), (-6.6, -5.6), (6.6, -5.6), (0.0, -5.8)] {
        kids.push(lamp(kit, Vec3::new(x, 3.0, z), hex(0xffc070), 700_000.0, 13.0));
    }
    kids.push(set);
    kids.push(crate::sky::dome(kit, hex(0x6a5aa8), hex(0x1c1744)));
    // Murciélagos y luciérnagas.
    let mut bat = Geo::new();
    bat.tex(Tex::Plain).ball(Vec3::ZERO, 0.13, hex(0x2c2440));
    for s in [-1.0f32, 1.0] {
        bat.prism(&[Vec2::new(0.0, 0.0), Vec2::new(s * 0.5, 0.2), Vec2::new(s * 0.42, -0.08), Vec2::new(s * 0.24, 0.0), Vec2::new(s * 0.1, -0.1)], 0.02, Transform::IDENTITY, hex(0x2c2440));
        bat.cone(Vec3::new(s * 0.06, 0.1, 0.0), 0.04, 0.1, hex(0x2c2440));
    }
    let mesh = kit.meshes.add(bat.build());
    let m = kit.mats.toy.clone();
    for k in 0..7usize {
        let dir = if k % 2 == 0 { 1.0 } else { -1.0 };
        kids.push(kit.commands.spawn((Mesh3d(mesh.clone()), MeshMaterial3d(m.clone()), put(-12.0 + 4.0 * k as f32, 6.5 + 4.0 * dice(k), -9.0 - 4.0 * dice(k + 3), 0.0, 1.5), Cross { velocity: Vec3::X * dir * (2.0 + 2.0 * dice(k)), limit: 17.0 })).id());
    }
    // Manos que asoman entre las tumbas y fantasmas de paseo por el jardín.
    let hand = kit.cached("mano de tumba", grave_hand);
    for (k, (x, z)) in [(-9.6f32, -3.0f32), (9.7, -2.4), (-10.2, 2.6), (10.1, 3.0), (-5.0, -6.9), (5.4, -7.0), (1.9, -6.8)].into_iter().enumerate() {
        let base = Quat::from_rotation_y(-x * 0.08);
        kids.push(kit.commands.spawn((Mesh3d(hand.clone()), MeshMaterial3d(m.clone()), xyz(x, -0.1, z).with_scale(Vec3::splat(1.5)), Sway { base, axis: Vec3::Z, amp: 0.32, speed: 2.2 + dice(k), phase: k as f32 * 2.0 })).id());
    }
    let sheet = kit.cached("fantasma", ghost);
    for (k, (x, z)) in [(-9.0f32, -7.6f32), (2.0, -8.4), (11.0, -7.2)].into_iter().enumerate() {
        let e = kit.root(xyz(x, 0.7, z));
        kit.commands.entity(e).insert(Cross { velocity: Vec3::X * if k == 1 { -0.9 } else { 0.7 }, limit: 14.0 });
        let g = kit.commands.spawn((Mesh3d(sheet.clone()), MeshMaterial3d(m.clone()), put(0.0, 0.0, 0.0, if k == 1 { -0.5 } else { 0.5 }, 1.25), Bob { base: Vec3::ZERO, amp: 0.22, speed: 1.7, phase: k as f32 * 2.0 })).id();
        kit.adopt(e, &[g]);
        kids.push(e);
    }
    // Niebla baja y un resplandor verdoso donde se abren las puertas.
    kids.extend(mist(kit, 12, hex(0x5a5aa8), Vec3::new(13.0, 0.35, 7.5)));
    for x in [-9.4f32, 9.4] {
        kids.push(lamp(kit, Vec3::new(x, 1.0, 0.0), hex(0x8aff9a), 320_000.0, 6.0));
    }
    kids.push(lamp(kit, Vec3::new(0.0, 2.6, -9.2), hex(0xffb050), 500_000.0, 9.0));
    kids.extend(flurry(kit, 45, hex(0xd8ff8a), Vec3::new(11.0, 3.5, 7.0), -0.2, 0.035));
    kids
}

fn setup(mut kit: Kit, session: Res<Session>, mut rig: ResMut<CameraRig>) {
    let root = scene_root(&mut kit);
    let n = session.len();
    let mut kids = scenery(&mut kit);
    let all: Vec<Mover> = ring(n, 1.8).into_iter().map(Mover::new).collect();
    for (i, m) in all.iter().enumerate() {
        let e = player(&mut kit, &session, i, put(m.at.x, 0.0, m.at.y, 0.0, 0.8), Anim::Idle);
        name_over(&mut kit, e, i, &session, 2.2);
        kids.push(e);
    }
    kit.adopt(root, &kids);
    rig.cut_to(Vec3::new(0.0, 10.5, 13.5), Vec3::new(0.0, 0.2, -0.9), 0.62);
    // Del portón de la mansión al patio, saltando la verja.
    opening(&mut kit, &rig, vec![(Vec3::new(3.4, 2.0, -5.2), Vec3::new(-0.4, 2.6, -11.0), 0.8), (Vec3::new(7.4, 4.2, 5.4), Vec3::new(0.0, 1.2, -3.0), 0.72)], 0.0);
    kit.commands.insert_resource(Yard { all, lost: vec![None; n], zombies: vec![], root, ended: None });
}

fn play(mut kit: Kit, mut table: Table, mut s: ResMut<Yard>, mut actors: Query<(&Actor, &mut Transform, &mut AvatarAnim)>, mut tf: Query<&mut Transform, Without<Actor>>) {
    let s = &mut *s;
    let (n, t, dt, level) = (table.n(), table.t(), table.dt(), table.level());
    let live = s.ended.is_none();
    if live && s.zombies.len() < crowd(t) {
        let k = s.zombies.len();
        let door = DOORS[(k * 3 + rand::random_range(0..2)) % 4];
        let body = kit.toy(zombie(k), put(door.x, 0.0, door.y, 0.0, 0.95));
        kit.adopt(s.root, &[body]);
        s.zombies.push(Zombie { m: Mover::new(door), pace: gauss(1.0, 0.09), body });
        smoke(&mut kit, Vec3::new(door.x, 0.5, door.y), hex(0x8f86b8), 0.8);
        sfx(&mut kit.commands, Sfx::Puff);
    }
    for i in 0..n {
        if s.all[i].out {
            continue;
        }
        let stick = if !live {
            Vec2::ZERO
        } else if table.bot(i) {
            let me = s.all[i].at;
            let drift = Vec2::from_angle(t * 1.1 + i as f32 * 1.7) * by_level(level, [0.75, 0.4, 0.2]);
            flee(me, s.zombies.iter().map(|z| (z.m.at, z.m.vel)), by_level(level, [2.6, 3.6, 5.0])) + drift
        } else {
            table.stick(i)
        };
        s.all[i].drive(stick, RUN * if table.bot(i) { by_level(level, [0.86, 0.94, 1.0]) } else { 1.0 }, 10.0, dt);
        s.all[i].at = s.all[i].at.clamp(-HALF, HALF);
    }
    jostle(&mut s.all, 0.32);
    // Los zombis se estorban entre ellos, que para eso son zombis.
    let mut herd: Vec<Mover> = s.zombies.iter().map(|z| z.m.clone()).collect();
    jostle(&mut herd, 0.42);
    for (k, z) in s.zombies.iter_mut().enumerate() {
        z.m.at = herd[k].at;
        let go = if live { chase(z.m.at, &s.all).map(|p| (p - z.m.at).normalize_or_zero()) } else { None };
        let wander = Vec2::from_angle(t * 0.9 + k as f32 * 2.0) * 0.3;
        z.m.drive(go.map_or(Vec2::ZERO, |g| (g + wander).normalize_or_zero()), haste(t) * z.pace, 3.2, dt);
        if let Ok(mut p) = tf.get_mut(z.body) {
            // Andares de lado a lado.
            let w = (t * (5.0 + haste(t)) + k as f32).sin();
            *p = put(z.m.at.x, 0.06 * w.abs(), z.m.at.y, z.m.face, 0.95) * Transform::from_rotation(Quat::from_rotation_z(0.13 * w) * Quat::from_rotation_x(0.08));
        }
    }
    for i in 0..n {
        if live && !s.all[i].out && s.zombies.iter().any(|z| z.m.at.distance(s.all[i].at) < TOUCH) {
            s.all[i].out = true;
            s.lost[i] = Some(t);
            let at = Vec3::new(s.all[i].at.x, 1.0, s.all[i].at.y);
            smoke(&mut kit, at, hex(0x9fe08a), 0.9);
            pop_text(&mut kit, at + Vec3::Y, "¡Pillado!", 36.0, accent(i), 1.2);
            sfx(&mut kit.commands, Sfx::Bad);
            jolt(&mut kit, i);
        }
    }
    for (a, mut p, mut anim) in &mut actors {
        let m = &s.all[a.0];
        if m.out {
            // Se sienta en el murete a mirar, con cara de circunstancias.
            let x = row(n, 1.5)[a.0];
            let k = ((t - s.lost[a.0].unwrap_or(t)) * 1.6).min(1.0);
            let from = Vec3::new(m.at.x, 0.0, m.at.y);
            p.translation = from.lerp(Vec3::new(x, 0.0, 6.1), k) + Vec3::Y * 3.0 * 4.0 * k * (1.0 - k);
            p.rotation = Quat::from_rotation_y(std::f32::consts::PI * k);
            anim.play(if k < 1.0 { Anim::Tumble } else { Anim::Sad });
        } else {
            m.pose(&mut p, &mut anim, 0.0);
            if !live {
                anim.play(Anim::Party);
            }
        }
    }
    let alive = s.all.iter().filter(|m| !m.out).count();
    if live && (t >= SECONDS || alive == 0 || (n > 1 && alive == 1)) {
        s.ended = Some(t);
        for m in s.all.iter().filter(|m| !m.out) {
            hooray(&mut kit, Vec3::new(m.at.x, 2.0, m.at.y));
        }
        // Con un único superviviente, la cámara baja a verle la cara.
        if let (1, Some(m)) = (alive, s.all.iter().find(|m| !m.out)) {
            close_up(&mut table.rig, Vec3::new(m.at.x, 1.0, m.at.y), 7.5);
        }
        for z in &s.zombies {
            smoke(&mut kit, Vec3::new(z.m.at.x, 0.8, z.m.at.y), hex(0xcfc4f0), 0.7);
            kit.commands.entity(z.body).insert(Transform::from_scale(HIDDEN));
        }
        s.zombies.clear();
    }
    table.clock(format!("{}", (SECONDS - s.ended.unwrap_or(t)).max(0.0).ceil()));
    for i in 0..n {
        let out = s.all[i].out;
        table.score(i, if out { "Pillado" } else { "A salvo" });
        table.joystick(i, if out { "¡Te han pillado!" } else { "¡Corre, que te abrazan!" }, !out && live, None);
    }
    if let Some(e) = s.ended.filter(|e| t > e + 2.0) {
        (0..n).for_each(|i| table.record(i, s.lost[i].unwrap_or(e)));
        table.run.finish(last_standing(&s.lost));
    }
}

pub fn miniature(kit: &mut Kit, kids: &mut Vec<Entity>) -> (Vec3, Vec3, f32, Color) {
    kids.extend(scenery(kit));
    for (k, (x, z, yaw)) in [(-1.9, -0.6, 0.5f32), (1.6, -1.0, -0.2), (3.4, 0.8, -0.9)].into_iter().enumerate() {
        kids.push(kit.toy(zombie(k), put(x, 0.0, z, yaw, 1.05)));
    }
    for (i, (x, z, yaw)) in [(-0.9, 1.6, -0.3f32), (1.1, 1.9, 0.5)].into_iter().enumerate() {
        kids.push(kit.avatar_playing(&dressed(i, [0, 5][i]), put(x, 0.0, z, yaw, 0.95), Anim::Run, i as f32 * 0.4));
    }
    (Vec3::new(0.4, 3.2, 8.8), Vec3::new(0.3, 1.6, 0.0), 0.6, hex(0x4a3a88))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zombies_start_slow_and_pile_up() {
        assert!(haste(0.0) < RUN * 0.5 && haste(SECONDS) < RUN, "siempre se puede correr más que ellos");
        assert!(crowd(0.0) == 0 && crowd(1.3) == 2 && crowd(30.0) >= 10);
        let mut all = vec![Mover::new(Vec2::X * 3.0), Mover::new(Vec2::X)];
        assert_eq!(chase(Vec2::ZERO, &all), Some(Vec2::X));
        all[1].out = true;
        assert_eq!(chase(Vec2::ZERO, &all), Some(Vec2::X * 3.0), "a los pillados ya no los siguen");
        all[0].out = true;
        assert_eq!(chase(Vec2::ZERO, &all), None);
    }

    #[test]
    fn running_away_means_away() {
        let v = flee(Vec2::ZERO, [(Vec2::X, Vec2::ZERO)].into_iter(), 4.0);
        assert!(v.x < 0.0);
        assert!(flee(Vec2::new(HALF.x, 0.0), std::iter::empty(), 4.0).x < 0.0, "se aparta de la valla");
    }
}
