//! Cortar verduras: una rodaja por sacudida y gana quien antes termine las 35.

use super::decor::*;
use super::race::{Race, Tapper};
use super::shared::flame;
use super::table::*;
use crate::props;
use super::*;
use crate::avatar::{Anim, AvatarAnim};
use crate::booth::dressed;
use crate::network::Pad;
use crate::textures::Tex;

pub const SLICES: u32 = 35;
const GAP: f32 = 1.95;
/// Altura de la encimera.
const TOP: f32 = 0.98;
/// Tarima de los cocineros: así se les ve bien detrás de la encimera.
const STEP: f32 = 0.36;
/// Largo de la verdura entera, sin contar la punta.
const LENGTH: f32 = 0.98;
/// Dos sacudidas más seguidas que esto son la misma.
const REST: f32 = 0.06;

/// Piel, pulpa y pepitas de cada verdura.
const VEG: [(Color, Color, Color); 4] = [
    (hex(0x3f9a45), hex(0xd9f2b4), hex(0xf4f7d2)),
    (hex(0xff8a2e), hex(0xffb765), hex(0xffd08c)),
    (hex(0x6d3a8c), hex(0xf6ecd2), hex(0xcfae7a)),
    (hex(0xe8c33a), hex(0xfff0b4), hex(0xf0d98a)),
];

#[derive(Resource)]
struct Chop {
    race: Race,
    bots: Vec<Tapper>,
    /// Cuándo cortó cada uno por última vez.
    last: Vec<f32>,
    slices: [Handle<Mesh>; 4],
    sound: f32,
}

#[derive(Component, Clone, Copy)]
enum Part {
    Veg(usize),
    Knife(usize),
}

pub fn plugin(app: &mut App) {
    install(app, MinigameId::ChopVeggies, setup, play);
}

/// Cocina rústica: azulejos, estantes con tarros, sartenes, ventana y cajas de verdura.
/// Olla de cobre con sus asas. La tapa va aparte, para que baile con el hervor.
fn pot(r: f32, c: Color) -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Metal).lathe(Vec3::ZERO, &[(0.0, 0.0), (r * 0.94, 0.0), (r, 0.06), (r, r * 1.2), (r * 1.06, r * 1.24), (r * 0.9, r * 1.2), (0.0, r * 1.05)], 28, c);
    for s in [-1.0f32, 1.0] {
        g.tube(&[Vec3::new(s * r, r * 0.95, -0.08), Vec3::new(s * r * 1.3, r, 0.0), Vec3::new(s * r, r * 0.95, 0.08)], 0.028, darken(c, 0.3));
    }
    g
}

fn lid(r: f32, c: Color) -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Metal).lathe(Vec3::ZERO, &[(r * 1.08, 0.0), (r * 1.05, 0.04), (r * 0.5, 0.13), (0.0, 0.15)], 28, lighten(c, 0.15));
    g.tex(Tex::Wood).ball(Vec3::Y * 0.2, 0.06, WALNUT);
    g
}

/// Cesta de mimbre a rebosar de hortalizas.
fn basket(seed: usize) -> Geo {
    let mut g = Geo::new();
    for k in 0..7 {
        let v = k as f32 / 6.0;
        g.tex(Tex::Bark).torus(Vec3::Y * (0.06 + 0.5 * v), 0.52 + 0.14 * v, 0.055, if k % 2 == 0 { hex(0xe0b070) } else { hex(0xc08a4c) });
    }
    g.tex(Tex::Bark).disc(Vec3::Y * 0.34, 0.6, hex(0x8a5f34));
    let arch: Vec<Vec3> = (0..=14).map(|i| { let a = i as f32 / 14.0 * std::f32::consts::PI; Vec3::new(a.cos() * 0.64, 0.55 + a.sin() * 0.72, 0.0) }).collect();
    g.tube(&arch, 0.045, hex(0xc08a4c));
    for k in 0..9usize {
        let d = Vec2::from_angle(k as f32 * 2.4) * 0.42 * (k as f32 / 9.0).sqrt();
        let at = Vec3::new(d.x, 0.58 + 0.12 * (1.0 - d.length()), d.y);
        match (k + seed) % 4 {
            0 => { g.tex(Tex::Plain).ellipsoid(at, Vec3::new(0.2, 0.17, 0.2), hex(0xe8402f)); g.append(&star(0.09, hex(0x4f9b45)), Transform::from_translation(at + Vec3::Y * 0.17).with_rotation(Quat::from_rotation_x(-1.571))); }
            1 => {
                let tip = at + Vec3::new(d.x * 0.8, 0.45, d.y * 0.6);
                g.tex(Tex::Bark).capsule(at, tip, 0.05, 0.11, hex(0xff8f2e));
                for j in 0..4 { let a = Vec2::from_angle(j as f32 * 1.571) * 0.1; g.tex(Tex::Leaf).capsule(tip, tip + Vec3::new(a.x, 0.3, a.y), 0.025, 0.035, hex(0x5fae4e)); }
            }
            2 => { g.tex(Tex::Plain).capsule(at, at + Vec3::new(-0.1, 0.3, 0.08), 0.14, 0.09, hex(0x7a3f98)).capsule(at + Vec3::new(-0.1, 0.34, 0.08), at + Vec3::new(-0.12, 0.44, 0.08), 0.05, 0.03, hex(0x5fae4e)); }
            _ => { g.append(&props::bush(hex(0x8fd458), k as f32), put(at.x, at.y - 0.05, at.z, 0.0, 0.42)); }
        }
    }
    g
}

/// Gato de la casa, sentado de cara a +Z. La cola va aparte.
fn cat(c: Color) -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Hair).ellipsoid(Vec3::new(0.0, 0.3, 0.0), Vec3::new(0.24, 0.32, 0.26), c).ellipsoid(Vec3::new(0.0, 0.72, 0.06), Vec3::new(0.23, 0.2, 0.2), c);
    g.ellipsoid_res(Vec3::new(0.0, 0.32, 0.16), Vec3::new(0.14, 0.22, 0.13), CREAM, 14, 9).ellipsoid_res(Vec3::new(0.0, 0.66, 0.2), Vec3::new(0.11, 0.075, 0.08), CREAM, 14, 9);
    for s in [-1.0f32, 1.0] {
        g.tex(Tex::Hair).append(Geo::new().tex(Tex::Hair).cone(Vec3::ZERO, 0.09, 0.17, c), xyz(s * 0.14, 0.85, 0.05).with_rotation(Quat::from_rotation_z(-s * 0.25)));
        g.capsule(Vec3::new(s * 0.1, 0.3, 0.17), Vec3::new(s * 0.1, 0.05, 0.24), 0.06, 0.065, c);
        g.tex(Tex::Plain).ellipsoid_res(Vec3::new(s * 0.09, 0.75, 0.235), Vec3::new(0.035, 0.045, 0.02), COAL, 10, 7);
        for j in 0..2 { g.capsule(Vec3::new(s * 0.08, 0.665 - 0.02 * j as f32, 0.27), Vec3::new(s * 0.26, 0.69 - 0.05 * j as f32, 0.24), 0.005, 0.003, Color::WHITE); }
    }
    for k in 0..3 { g.tex(Tex::Hair).ellipsoid_res(Vec3::new(0.0, 0.86 - 0.02 * k as f32, 0.1 - 0.09 * k as f32), Vec3::new(0.12, 0.05, 0.03), darken(c, 0.28), 10, 6); }
    g.tex(Tex::Plain).ball(Vec3::new(0.0, 0.695, 0.275), 0.022, hex(0xff8a9a));
    g
}

fn scenery(kit: &mut Kit, n: usize) -> Vec<Entity> {
    let w = (n as f32 * GAP + 7.0).max(17.0);
    let half = n as f32 * GAP / 2.0 + 0.5;
    let ginger = hex(0xf0a050);
    let perch = Vec3::new(half + 0.62, 1.34, -1.5);
    // Entre cocinero y cocinero, para que se vean.
    let spots: Vec<f32> = (0..=n).map(|k| (k as f32 - n as f32 / 2.0) * GAP).collect();
    const POT: f32 = 1.42;
    let pot_look = |k: usize| (0.27 + 0.05 * dice(k + 2), [hex(0xd07a45), hex(0xe5533d), hex(0x4f8fc8), hex(0xf0b23a)][k % 4]);
    let mut kids = vec![kit.scenery("cocina", n, || {
        let mut g = Geo::new();
        ground(&mut g, Tex::Tiles, 0.0, 30.0, hex(0xd8895e));
        wall(&mut g, Tex::Tiles, Color::WHITE, 0.0, 0.0, -2.2, w + 14.0, 2.7);
        wall(&mut g, Tex::Concrete, hex(0xffe9c4), 0.0, 2.7, -2.2, w + 14.0, 4.5);
        g.tex(Tex::Wood).block(Vec3::new(0.0, 2.72, -2.1), Vec3::new(w / 2.0 + 7.0, 0.07, 0.12), WALNUT);
        // Vigas del techo, de las que cuelgan las lámparas.
        for i in 0..9 {
            g.block(Vec3::new((i as f32 - 4.0) * w / 8.0, 5.4, -0.6), Vec3::new(0.14, 0.17, 2.6), WALNUT);
        }
        // Encimera con puertas, tiradores y manteles a cuadros.
        g.tex(Tex::Wood).rounded_box(Vec3::new(0.0, TOP - 0.06, 0.74), Vec3::new(half + 0.1, 0.06, 0.5), 0.03, OAK);
        g.block(Vec3::new(0.0, 0.46, 0.72), Vec3::new(half, 0.46, 0.4), hex(0x7fb8a4));
        for (i, x) in row(n, GAP).into_iter().enumerate() {
            g.tex(Tex::Wood).block(Vec3::new(x, 0.43, 1.14), Vec3::new(0.86, 0.34, 0.03), hex(0x93cbb6));
            g.block(Vec3::new(x, 0.43, 1.17), Vec3::new(0.72, 0.24, 0.02), hex(0x7fb8a4));
            g.tex(Tex::Metal).ball(Vec3::new(x + 0.6, 0.6, 1.22), 0.045, hex(0xe0b45a));
            g.tex(Tex::Gingham).block(Vec3::new(x, TOP + 0.008, 0.74), Vec3::new(0.84, 0.01, 0.47), Color::WHITE);
            g.block(Vec3::new(x, TOP - 0.13, 1.255), Vec3::new(0.84, 0.15, 0.012), Color::WHITE);
            // Tabla de cortar con su agujero y su asa.
            g.tex(Tex::Wood).rounded_box(Vec3::new(x, TOP + 0.045, 0.76), Vec3::new(0.76, 0.03, 0.27), 0.03, hex(0xe8b878));
            g.tex(Tex::Plain).torus(Vec3::new(x - 0.68, TOP + 0.07, 0.95), 0.035, 0.012, WALNUT);
            g.tex(Tex::Lamp).block(Vec3::new(x, 0.09, 1.19), Vec3::new(0.72, 0.03, 0.015), PLAYER_COLORS[i]);
        }
        g.tex(Tex::Wood).rounded_box(Vec3::new(0.0, STEP / 2.0, -0.2), Vec3::new(half, STEP / 2.0, 0.5), 0.04, WALNUT);
        // Estantes con tarros, cuencos y plantas.
        for (side, y) in [(-1.0f32, 3.25), (-1.0, 4.15), (1.0, 3.25), (1.0, 4.15)] {
            let x0 = side * w * 0.31;
            g.tex(Tex::Wood).block(Vec3::new(x0, y, -1.95), Vec3::new(w * 0.14, 0.05, 0.24), OAK);
            for k in 0..7 {
                let id = k + (y * 10.0) as usize + side as i32 as usize % 7;
                let x = x0 + (k as f32 - 3.0) * w * 0.037;
                let c = [hex(0xc8553d), hex(0xe9a13b), hex(0x6a994e), hex(0x8d5a97), hex(0xf2e8cf), hex(0x4f8fc8)][(dice(id) * 6.0) as usize % 6];
                let at = Vec3::new(x, y + 0.05, -1.93);
                match (dice(id + 31) * 3.0) as usize {
                    0 => {
                        g.tex(Tex::Plain).cylinder(at, 0.13, 0.3, 0.04, c);
                        g.tex(Tex::Gingham).cylinder(at + Vec3::Y * 0.29, 0.14, 0.06, 0.02, Color::WHITE);
                    }
                    1 => {
                        g.tex(Tex::Concrete).lathe(at, &[(0.0, 0.0), (0.1, 0.0), (0.2, 0.17), (0.18, 0.17), (0.0, 0.05)], 20, c);
                    }
                    _ => {
                        g.tex(Tex::Concrete).lathe(at, &[(0.0, 0.0), (0.1, 0.0), (0.14, 0.2), (0.0, 0.18)], 18, hex(0xc9744c));
                        g.append(&props::bush(hex(0x5fae4e), id as f32), put(at.x, at.y + 0.2, at.z, 0.0, 0.2));
                    }
                }
            }
        }
        // Barra con sartenes y cazos de cobre.
        let bar = w * 0.13;
        g.tex(Tex::Metal).capsule(Vec3::new(-bar, 4.5, -1.6), Vec3::new(bar, 4.5, -1.6), 0.035, 0.035, hex(0x4a4f5a));
        for k in 0..6 {
            let x = (k as f32 - 2.5) * bar * 0.36;
            let r = 0.2 + 0.05 * dice(k + 3);
            let c = if k % 2 == 0 { hex(0xd07a45) } else { hex(0x565c68) };
            g.tex(Tex::Metal).capsule(Vec3::new(x, 4.46, -1.6), Vec3::new(x, 4.02, -1.6), 0.025, 0.03, c);
            let mut pan = Geo::new();
            pan.tex(Tex::Metal).lathe(Vec3::ZERO, &[(0.0, 0.0), (r * 0.9, 0.0), (r, 0.09), (r * 0.94, 0.09), (r * 0.84, 0.02), (0.0, 0.02)], 26, c);
            g.append(&pan, Transform::from_xyz(x, 4.02 - r, -1.62).with_rotation(Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)));
        }
        // Ventana al huerto, con cortinillas.
        g.tex(Tex::Wood).block(Vec3::new(0.0, 3.55, -2.08), Vec3::new(1.5, 0.8, 0.06), Color::WHITE);
        g.tex(Tex::Lamp).block(Vec3::new(0.0, 3.55, -2.02), Vec3::new(1.38, 0.68, 0.03), hex(0x9fdcf5));
        g.tex(Tex::Wood).block(Vec3::new(0.0, 3.55, -1.98), Vec3::new(0.04, 0.68, 0.02), Color::WHITE);
        for s in [-1.0f32, 1.0] {
            g.tex(Tex::Gingham).block_q(Vec3::new(s * 1.24, 3.6, -1.9), Quat::from_rotation_z(s * 0.06), Vec3::new(0.26, 0.78, 0.03), Color::WHITE);
            // Montones de cajas a los lados y un barril.
            let x = s * (half + 1.35);
            for (k, (dx, y, z, c)) in [(0.0, 0.0, 0.9, 0xe2402f), (0.95, 0.0, 0.6, 0x63b04a), (0.4, 0.57, 0.65, 0xff9a33), (1.9, 0.0, 1.0, 0x8b4fa8), (1.45, 0.57, 0.7, 0xf1d04b)].into_iter().enumerate() {
                g.append(&crate_box(0.88, Some(hex(c))), put(x + s * dx, y, z, 0.12 * (k as f32 - 2.0), 1.0));
            }
            g.append(&props::barrel(hex(0xb0663a)), put(s * (half + 2.7), 0.0, -0.9, 0.4, 0.95));
            // Ristras de ajos y guindillas.
            for (j, c) in [(0, hex(0xfbf3e4)), (1, hex(0xd8342c))] {
                let rx = s * (w * 0.31 - w * 0.17 - j as f32 * 0.45);
                for k in 0..8 {
                    let p = Vec3::new(rx + 0.07 * if k % 2 == 0 { 1.0 } else { -1.0 }, 4.3 - k as f32 * 0.15, -1.98);
                    g.tex(Tex::Plain).ellipsoid_res(p, Vec3::new(0.09, if j == 0 { 0.08 } else { 0.12 }, 0.08), c, 10, 7);
                }
            }
        }
        // Cocina de hierro contra la pared, con las brasas a la vista y las ollas hirviendo.
        let back = half + 0.6;
        g.tex(Tex::Wood).rounded_box(Vec3::new(0.0, 0.62, -1.68), Vec3::new(back, 0.62, 0.46), 0.05, hex(0x4f8f86));
        g.tex(Tex::Concrete).rounded_box(Vec3::new(0.0, 1.28, -1.66), Vec3::new(back + 0.08, 0.06, 0.52), 0.03, hex(0xf6ead8));
        for (k, x) in spots.iter().copied().enumerate() {
            let (r, c) = pot_look(k);
            g.tex(Tex::Metal).cylinder(Vec3::new(x, 1.33, -1.62), 0.3, 0.05, 0.02, hex(0x3f434d));
            if k % 2 == 0 {
                g.append(&pot(r, c), xyz(x, POT, -1.62));
            } else {
                // Tarro con cucharones y un pan recién hecho.
                g.tex(Tex::Concrete).lathe(Vec3::new(x - 0.2, 1.34, -1.62), &[(0.0, 0.0), (0.15, 0.0), (0.17, 0.3), (0.14, 0.34), (0.0, 0.3)], 22, c);
                for j in 0..4 {
                    let d = Vec2::from_angle(j as f32 * 1.7) * 0.12;
                    let top = Vec3::new(x - 0.2 + d.x * 1.8, 1.98 + 0.08 * dice(j), -1.62 + d.y);
                    g.tex(Tex::Wood).capsule(Vec3::new(x - 0.2 + d.x * 0.5, 1.5, -1.62 + d.y * 0.5), top, 0.02, 0.022, OAK).ellipsoid_res(top, Vec3::new(0.07, 0.1, 0.03), OAK, 12, 8);
                }
                g.tex(Tex::Skin).ellipsoid(Vec3::new(x + 0.28, 1.46, -1.5), Vec3::new(0.27, 0.16, 0.17), hex(0xd8914a));
                for j in 0..3 { g.ellipsoid_res(Vec3::new(x + 0.16 + 0.12 * j as f32, 1.605, -1.48), Vec3::new(0.03, 0.02, 0.1), hex(0xf6d9a0), 10, 6); }
            }
        }
        for s in [-1.0f32, 1.0] {
            // Cestas y sacos en primer plano, en las esquinas de la imagen.
            let x = s * ((((n as f32 * GAP + 1.4) / 1.1).max(8.4) - 2.35) * 0.55 - 0.3);
            g.append(&basket((s > 0.0) as usize * 2), put(x, 0.0, 2.35, 0.5 * s, 0.85));
            g.append(&basket(1), put(s * (half + 1.3), 0.0, 1.7, -0.5 * s, 1.1));
        }
        g.append(&cat(ginger), put(perch.x - 0.45, perch.y, perch.z, -0.35, 1.0));
        g
    })];
    for (k, x) in spots.iter().copied().enumerate().step_by(2) {
        let (r, c) = pot_look(k);
        let base = Quat::from_rotation_z(0.05);
        let e = kit.toy(lid(r, c), Transform::from_xyz(x, POT + r * 1.24, -1.62).with_rotation(base));
        kit.commands.entity(e).insert(Sway { base, axis: Vec3::Z, amp: 0.07, speed: 17.0 + 2.0 * k as f32, phase: k as f32 });
        kids.push(e);
        flame(kit, Vec3::new(x, 1.36, -1.3), 0.5, 0.0, &mut kids);
    }
    let mut tail = Geo::new();
    tail.tex(Tex::Hair).tube_tapered(&[Vec3::ZERO, Vec3::new(0.25, 0.05, 0.0), Vec3::new(0.4, 0.3, 0.0), Vec3::new(0.32, 0.55, 0.0)], |t| 0.06 - 0.02 * t, ginger);
    let e = kit.toy(tail, xyz(perch.x - 0.32, perch.y + 0.08, perch.z - 0.08));
    kit.commands.entity(e).insert(Sway { base: Quat::IDENTITY, axis: Vec3::Z, amp: 0.28, speed: 2.1, phase: 0.0 });
    kids.push(e);
    // Lámparas de campana.
    for (i, x) in row(3, w * 0.3).into_iter().enumerate() {
        let mut l = Geo::new();
        l.tex(Tex::Plain).capsule(Vec3::Y * 0.4, Vec3::Y * 1.4, 0.02, 0.02, COAL);
        l.tex(Tex::Metal).lathe(Vec3::ZERO, &[(0.42, 0.0), (0.36, 0.14), (0.12, 0.36), (0.0, 0.42)], 28, hex(0x3f8f86));
        l.lathe(Vec3::ZERO, &[(0.1, 0.34), (0.34, 0.13), (0.4, 0.0)], 28, CREAM);
        l.tex(Tex::Lamp).ball(Vec3::Y * 0.08, 0.13, hex(0xffe2a0));
        kids.push(kit.toy(l, xyz(x, 4.0, 0.3)));
        kids.push(lamp(kit, Vec3::new(x, 3.7, 0.9), hex(0xffd9a0), 260_000.0, 9.0 + i as f32 * 0.01));
    }
    kids
}

/// La verdura tumbada, con el corte mirando a +X y la punta aparte.
fn veg(k: usize) -> (Geo, Geo) {
    let (rind, flesh, _) = VEG[k % 4];
    let lay = Quat::from_rotation_z(-std::f32::consts::FRAC_PI_2);
    let (mut body, mut b) = (Geo::new(), Geo::new());
    b.tex(Tex::Bark).lathe(Vec3::ZERO, &[(0.135, 0.0), (0.142, 0.3), (0.145, 0.7), (0.14, 1.0)], 24, rind);
    b.tex(Tex::Plain).lathe(Vec3::Y, &[(0.14, 0.0), (0.122, 0.002), (0.0, 0.002)], 24, flesh);
    body.append(&b, Transform::from_rotation(lay));
    let (mut tip, mut t) = (Geo::new(), Geo::new());
    t.tex(Tex::Bark).lathe(Vec3::ZERO, &[(0.0, -0.2), (0.06, -0.18), (0.11, -0.1), (0.135, 0.0)], 24, rind);
    t.tex(Tex::Leaf);
    for a in 0..5 {
        let d = Vec2::from_angle(a as f32 * 1.26) * 0.09;
        t.capsule(Vec3::Y * -0.17, Vec3::new(d.x, -0.34 - 0.06 * dice(a), d.y), 0.022, 0.03, hex(0x57a83f));
    }
    tip.append(&t, Transform::from_rotation(lay));
    (body, tip)
}

fn slice(k: usize) -> Geo {
    let (rind, flesh, seed) = VEG[k % 4];
    let mut g = Geo::new();
    g.tex(Tex::Plain).lathe(Vec3::ZERO, &[(0.0, 0.0), (0.13, 0.0)], 20, flesh);
    g.tex(Tex::Bark).lathe(Vec3::ZERO, &[(0.135, 0.0), (0.135, 0.032)], 20, rind);
    g.tex(Tex::Plain).lathe(Vec3::ZERO, &[(0.135, 0.032), (0.12, 0.034), (0.0, 0.034)], 20, flesh);
    for a in 0..6 {
        let d = Vec2::from_angle(a as f32 * 1.047) * 0.062;
        g.ellipsoid_res(Vec3::new(d.x, 0.034, d.y), Vec3::new(0.014, 0.006, 0.014), seed, 8, 5);
    }
    g
}

fn knife() -> Geo {
    let mut g = Geo::new();
    // Hoja en el plano YZ, con el filo hacia abajo y el mango hacia el cocinero.
    let turn = Transform::from_rotation(Quat::from_rotation_y(-std::f32::consts::FRAC_PI_2));
    g.tex(Tex::Metal).prism(&[Vec2::new(-0.18, 0.0), Vec2::new(0.2, 0.0), Vec2::new(0.27, 0.08), Vec2::new(0.24, 0.15), Vec2::new(-0.18, 0.15)], 0.014, turn, hex(0xe6ebf2));
    g.tex(Tex::Wood).capsule(Vec3::new(0.0, 0.11, -0.2), Vec3::new(0.0, 0.13, -0.42), 0.035, 0.04, WALNUT);
    g
}

/// Sitio de la rodaja `k` en el montón de la derecha.
fn heap(x: f32, k: u32) -> Vec3 {
    let (layer, j) = (k / 9, k % 9);
    let a = j as f32 * 0.785 + layer as f32 * 0.4;
    let r = if j == 8 { 0.0 } else { 0.15 - layer as f32 * 0.012 };
    Vec3::new(x + 0.62 + a.cos() * r * 0.8, TOP + 0.08 + layer as f32 * 0.036 + 0.008 * dice(k as usize), 0.78 + a.sin() * r)
}

fn station(kit: &mut Kit, i: usize, x: f32) -> [(Entity, Option<Part>); 3] {
    let (body, tip) = veg(i);
    let at = Vec3::new(x - 0.62, TOP + 0.21, 0.76);
    let t = kit.toy(tip, Transform::from_translation(at));
    let v = kit.toy(body, Transform::from_translation(at).with_scale(Vec3::new(LENGTH, 1.0, 1.0)));
    let k = kit.toy(knife(), xyz(at.x + LENGTH, TOP + 0.4, 0.8));
    [(t, None), (v, Some(Part::Veg(i))), (k, Some(Part::Knife(i)))]
}

fn setup(mut kit: Kit, session: Res<Session>, lobby: Res<Lobby>, mut rig: ResMut<CameraRig>) {
    let root = scene_root(&mut kit);
    let n = session.len();
    let mut kids = scenery(&mut kit, n);
    for (i, x) in row(n, GAP).into_iter().enumerate() {
        kids.push(player(&mut kit, &session, i, xyz(x, STEP, 0.02), Anim::Idle));
        for (e, part) in station(&mut kit, i, x) {
            if let Some(part) = part {
                kit.commands.entity(e).insert(part);
            }
            kids.push(e);
        }
    }
    kit.adopt(root, &kids);
    front_camera(&mut rig, n as f32 * GAP + 1.4, 8.4, Vec3::new(0.0, 1.5 + 0.13 * n.saturating_sub(4) as f32, 0.0), 1.9);
    // De las ollas humeantes a los cuchillos.
    let x = n as f32 * GAP / 2.0;
    opening(&mut kit, &rig, vec![
        (Vec3::new(x - 1.0, 2.1, 4.4), Vec3::new(x - 2.2, 1.5, -1.6), 0.7),
        (Vec3::new(x * 0.6, 2.7, 5.0), Vec3::new(0.0, 1.5, 0.0), 0.7),
    ], 0.012);
    let rate = by_level(lobby.difficulty, [3.6, 5.0, 6.6]);
    let slices = [0, 1, 2, 3].map(|k| kit.meshes.add(slice(k).build()));
    kit.commands.insert_resource(Chop { race: Race::new(n, SLICES, 40.0), bots: (0..n).map(|_| Tapper::new(rate)).collect(), last: vec![-1.0; n], slices, sound: 0.0 });
}

fn play(mut kit: Kit, mut table: Table, mut s: ResMut<Chop>, mut parts: Query<(&Part, &mut Transform)>, mut actors: Query<(&Actor, &mut AvatarAnim)>) {
    let s = &mut *s;
    let (n, t) = (table.n(), table.t());
    s.race.t = t;
    let xs = row(n, GAP);
    let mut cuts = table.pressed();
    cuts.extend((0..n).filter(|i| table.bot(*i) && s.bots[*i].tap(t)));
    for i in cuts {
        if !s.race.active(i) || t - s.last[i] < REST {
            continue;
        }
        s.last[i] = t;
        let done = s.race.hit(i);
        let k = s.race.steps[i];
        let left = 1.0 - k as f32 / SLICES as f32;
        let from = Vec3::new(xs[i] - 0.62 + LENGTH * left, TOP + 0.21, 0.76);
        let mat = kit.mats.toy.clone();
        let flip = Vec3::new(0.12 * (dice(k as usize) - 0.5), dice(k as usize + 5) * 3.0, -std::f32::consts::TAU);
        let e = kit.commands.spawn((Mesh3d(s.slices[i % 4].clone()), MeshMaterial3d(mat), Transform::from_translation(from))).id();
        kit.commands.entity(e).insert(Toss { from, to: heap(xs[i], k), height: 0.34 + 0.2 * dice(k as usize + 9), spin: flip, t: 0.0, seconds: 0.36, vanish: false });
        loose(&mut kit, e);
        burst(&mut kit, from, VEG[i % 4].1, 4, 0.035, 1.3);
        // Con ocho cuchillos a la vez, basta con oír unos cuantos.
        if t - s.sound > 0.05 {
            s.sound = t;
            sfx(&mut kit.commands, Sfx::Chop);
        }
        if done {
            table.record(i, t);
            hooray(&mut kit, Vec3::new(xs[i], 2.2, 0.6));
            pop_text(&mut kit, Vec3::new(xs[i], 2.45, 0.0), "¡Listo!", 40.0, accent(i), 3.0);
        }
    }
    for (p, mut at) in &mut parts {
        match *p {
            Part::Veg(i) => {
                let left = 1.0 - s.race.steps[i] as f32 / SLICES as f32;
                at.scale.x = (LENGTH * left).max(0.001);
            }
            Part::Knife(i) => {
                let left = 1.0 - s.race.steps[i] as f32 / SLICES as f32;
                // Baja de golpe al cortar y vuelve a subir.
                let k = ((t - s.last[i]) / 0.13).clamp(0.0, 1.0);
                let up = if s.last[i] < 0.0 { 1.0 } else { k * k };
                at.translation = Vec3::new(xs[i] - 0.62 + LENGTH * left, TOP + 0.09 + 0.3 * up, 0.8);
                at.rotation = Quat::from_rotation_x(-0.25 * up);
            }
        }
    }
    for (a, mut anim) in &mut actors {
        let busy = t - s.last[a.0] < 0.5 && s.last[a.0] >= 0.0;
        anim.play(if !s.race.active(a.0) { Anim::Party } else if busy { Anim::Chop } else { Anim::Idle });
    }
    table.clock(decimal(t, 1));
    for i in 0..n {
        let k = s.race.steps[i];
        table.score(i, format!("{k}/{SLICES}"));
        let on = s.race.active(i);
        table.pad(i, if on { format!("Te quedan {}", SLICES - k) } else { "¡Todo cortado!".into() }, on, Pad::Shake { rhythm: None });
    }
    if s.race.over() {
        let o = s.race.outcomes("rodajas");
        table.run.finish(o);
    }
}

pub fn miniature(kit: &mut Kit, kids: &mut Vec<Entity>) -> (Vec3, Vec3, f32, Color) {
    kids.extend(scenery(kit, 2));
    for (i, x) in row(2, GAP).into_iter().enumerate() {
        kids.push(kit.avatar_playing(&dressed(i + 1, 0), xyz(x, STEP, 0.02), Anim::Chop, i as f32 * 0.2));
        kids.extend(station(kit, i, x).map(|(e, _)| e));
        for k in 1..18 {
            kids.push(kit.toy(slice(i), Transform::from_translation(heap(x, k))));
        }
    }
    (Vec3::new(1.2, 2.7, 5.6), Vec3::new(0.0, 1.5, 0.0), 0.62, hex(0xffe9c4))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slices_stay_on_the_board() {
        for k in 1..=SLICES {
            let p = heap(0.0, k);
            assert!((0.45..0.8).contains(&p.x) && (0.6..0.96).contains(&p.z) && p.y < TOP + 0.3, "{p}");
        }
    }

    #[test]
    fn first_to_cut_everything_wins() {
        let mut r = Race::new(2, SLICES, 40.0);
        for k in 0..SLICES {
            r.t = k as f32 * 0.2;
            assert_eq!(r.hit(1), k + 1 == SLICES);
            if k % 2 == 0 {
                r.hit(0);
            }
        }
        assert_eq!(r.outcomes("rodajas").iter().map(|o| o.place).collect::<Vec<_>>(), [2, 1]);
    }
}
