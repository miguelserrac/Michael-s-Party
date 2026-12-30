//! El recinto de «Sube la carpa»: un prado de feria al atardecer, con su noria, sus carromatos,
//! el oso del bombo y el nubarrón que sopla.

use std::f32::consts::{PI, TAU};

use bevy::light::NotShadowCaster;
use bevy::prelude::*;

use crate::geo::*;
use crate::kit::Kit;
use crate::minigames::decor::*;
use crate::minigames::shared::{TEAM, blimp, fence, gull, meadow};
use crate::minigames::table::{Bob, Cross, Spin, Sway};
use crate::props;
use crate::state::PLAYER_COLORS;
use crate::textures::Tex;
use crate::ui::widgets::GOLD;

const RED: Color = hex(0xd8343c);
const TEAL: Color = hex(0x2aa198);
const PLUM: Color = hex(0x8a4ab0);

/// Carromato de circo: caja pintada, techo de medio punto, ventanitas con luz y ruedas de radios.
pub fn wagon(c: Color, trim: Color) -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Wood).rounded_box(Vec3::new(0.0, 1.55, 0.0), Vec3::new(1.75, 0.85, 0.85), 0.06, c);
    for k in 0..8 {
        g.block(Vec3::new(-1.53 + k as f32 * 0.437, 1.55, 0.86), Vec3::new(0.025, 0.8, 0.02), darken(c, 0.16));
    }
    for y in [0.74, 2.36] {
        g.rounded_box(Vec3::new(0.0, y, 0.0), Vec3::new(1.86, 0.08, 0.95), 0.04, trim);
    }
    // Techo curvo con su alero.
    g.tex(Tex::Wood).surface(6, 14, false, |u, v| {
        let a = v * PI;
        Vec3::new((u - 0.5) * 4.0, 2.4 + a.sin() * 0.55, a.cos() * 1.08)
    }, |_, _| trim);
    for s in [-1.0f32, 1.0] {
        let rim: Vec<Vec3> = (0..=14).map(|k| { let a = k as f32 / 14.0 * PI; Vec3::new(s * 1.99, 2.4 + a.sin() * 0.55, a.cos() * 1.08 * -s) }).collect();
        g.fan(Vec3::new(s * 1.99, 2.4, 0.0), &rim, |_| Vec3::X * s, darken(trim, 0.12));
    }
    for x in [-0.95f32, 0.95] {
        g.tex(Tex::Wood).rounded_box(Vec3::new(x, 1.7, 0.88), Vec3::new(0.34, 0.4, 0.04), 0.03, CREAM);
        g.tex(Tex::Lamp).block(Vec3::new(x, 1.7, 0.92), Vec3::new(0.26, 0.31, 0.015), hex(0xffd98a));
        g.tex(Tex::Wood).block(Vec3::new(x, 1.7, 0.94), Vec3::new(0.02, 0.31, 0.012), CREAM).block(Vec3::new(x, 1.7, 0.94), Vec3::new(0.26, 0.02, 0.012), CREAM);
        g.rounded_box(Vec3::new(x, 1.22, 0.97), Vec3::new(0.36, 0.09, 0.1), 0.03, darken(trim, 0.2));
        g.append(&props::flowers(PLAYER_COLORS[(x > 0.0) as usize * 3 + 3], x), put(x, 1.26, 0.97, 0.0, 0.55));
    }
    g.tex(Tex::Lamp).prism(&star_outline(5, 0.3, 0.14), 0.06, xyz(0.0, 1.7, 0.9), GOLD);
    for x in [-1.15f32, 1.15] {
        for z in [-0.8f32, 0.95] {
            g.tex(Tex::Wood).torus_oriented(Vec3::new(x, 0.5, z), Quat::from_rotation_x(PI / 2.0), 0.44, 0.07, darken(OAK, 0.1));
            for k in 0..4 {
                let d = Vec2::from_angle(k as f32 * PI / 4.0).extend(0.0) * 0.42;
                g.capsule(Vec3::new(x, 0.5, z) - d, Vec3::new(x, 0.5, z) + d, 0.035, 0.035, trim);
            }
            g.ball(Vec3::new(x, 0.5, z + 0.05), 0.1, GOLD);
        }
    }
    // Escalerilla.
    for k in 0..3 {
        g.tex(Tex::Wood).block(Vec3::new(0.0, 0.2 + 0.2 * k as f32, 1.5 - 0.2 * k as f32), Vec3::new(0.3, 0.04, 0.12), OAK);
    }
    g
}

/// Puesto de palomitas con su toldo.
fn popcorn_cart() -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Wood).rounded_box(Vec3::new(0.0, 0.85, 0.0), Vec3::new(0.7, 0.42, 0.45), 0.06, RED);
    g.rounded_box(Vec3::new(0.0, 1.3, 0.0), Vec3::new(0.78, 0.05, 0.52), 0.04, GOLD);
    for (x, z) in [(-0.62, -0.4), (0.62, -0.4), (-0.62, 0.4), (0.62, 0.4)] {
        g.capsule(Vec3::new(x, 1.3, z), Vec3::new(x, 2.35, z), 0.035, 0.035, CREAM);
    }
    for k in 0..60 {
        let p = Vec3::new((dice(k) - 0.5) * 1.1, 1.36 + 0.34 * dice(k + 60) * (1.0 - (dice(k) - 0.5).abs()), (dice(k + 120) - 0.5) * 0.7);
        g.tex(Tex::Plain).ellipsoid_res(p, Vec3::splat(0.075), mix(hex(0xfff6d8), hex(0xffd86a), dice(k + 7)), 7, 5);
    }
    for k in 0..8 {
        let x = -0.77 + k as f32 * 0.22;
        g.tex(Tex::Cloth).block_q(Vec3::new(x, 2.5, 0.28), Quat::from_rotation_x(0.45), Vec3::new(0.11, 0.025, 0.42), if k % 2 == 0 { RED } else { CREAM });
        g.block_q(Vec3::new(x, 2.5, -0.28), Quat::from_rotation_x(-0.45), Vec3::new(0.11, 0.025, 0.42), if k % 2 == 0 { RED } else { CREAM });
    }
    for x in [-0.55f32, 0.55] {
        g.tex(Tex::Wood).torus_oriented(Vec3::new(x, 0.4, 0.5), Quat::from_rotation_x(PI / 2.0), 0.36, 0.05, GOLD);
        for k in 0..4 {
            let d = Vec2::from_angle(k as f32 * PI / 4.0).extend(0.0) * 0.34;
            g.capsule(Vec3::new(x, 0.4, 0.5) - d, Vec3::new(x, 0.4, 0.5) + d, 0.025, 0.025, GOLD);
        }
    }
    g
}

/// Cañón del hombre bala.
fn cannon() -> Geo {
    let mut g = Geo::new();
    let mut tube = Geo::new();
    tube.tex(Tex::Wood).lathe(Vec3::ZERO, &[(0.0, -0.5), (0.4, -0.42), (0.52, 0.0), (0.46, 1.5), (0.56, 1.55), (0.56, 1.8), (0.42, 1.8), (0.4, 1.2), (0.0, 1.2)], 26, hex(0x3a5fc0));
    for y in [0.15f32, 1.05] {
        tube.torus(Vec3::Y * y, 0.5, 0.05, GOLD);
    }
    tube.tex(Tex::Lamp).prism(&star_outline(5, 0.26, 0.12), 0.05, xyz(0.0, 0.6, 0.5), GOLD);
    g.append(&tube, xyz(0.0, 0.95, 0.0).with_rotation(Quat::from_rotation_z(-0.85)));
    for z in [-0.6f32, 0.6] {
        g.tex(Tex::Wood).torus_oriented(Vec3::new(-0.05, 0.6, z), Quat::from_rotation_x(PI / 2.0), 0.52, 0.09, RED);
        for k in 0..4 {
            let d = Vec2::from_angle(k as f32 * PI / 4.0).extend(0.0) * 0.5;
            g.capsule(Vec3::new(-0.05, 0.6, z) - d, Vec3::new(-0.05, 0.6, z) + d, 0.045, 0.045, CREAM);
        }
    }
    g
}

/// Foca con su pelota: el cuerpo, sobre un tambor.
fn seal() -> Geo {
    let mut g = Geo::new();
    let c = hex(0x55688c);
    tub(&mut g, Vec3::ZERO, 0.62, 0.55, TEAL);
    g.tex(Tex::Skin).tube_tapered(&[Vec3::new(-0.62, 0.62, 0.0), Vec3::new(-0.25, 0.75, 0.0), Vec3::new(0.12, 1.0, 0.0), Vec3::new(0.22, 1.42, 0.0), Vec3::new(0.3, 1.62, 0.0)], |t| 0.1 + 0.24 * (t * PI).sin() + 0.06 * t, c);
    g.ellipsoid(Vec3::new(0.34, 1.68, 0.0), Vec3::new(0.22, 0.18, 0.18), c).ellipsoid(Vec3::new(0.52, 1.7, 0.0), Vec3::new(0.12, 0.09, 0.11), lighten(c, 0.2));
    g.tex(Tex::Plain).ball(Vec3::new(0.62, 1.74, 0.0), 0.045, COAL);
    for s in [-1.0f32, 1.0] {
        g.ball(Vec3::new(0.42, 1.76, s * 0.14), 0.03, COAL);
        g.tex(Tex::Skin).ellipsoid(Vec3::new(0.16, 0.68, s * 0.36), Vec3::new(0.12, 0.05, 0.24), darken(c, 0.12)).ellipsoid(Vec3::new(-0.72, 0.62, s * 0.16), Vec3::new(0.2, 0.04, 0.12), darken(c, 0.12)).tex(Tex::Plain);
    }
    // Cuello de payaso.
    for k in 0..12 {
        let a = k as f32 / 12.0 * TAU;
        g.tex(Tex::Cloth).ball(Vec3::new(0.21, 1.36, 0.0) + Vec3::new(a.cos() * 0.24, -0.05 * a.cos(), a.sin() * 0.24), 0.09, if k % 2 == 0 { CREAM } else { RED });
    }
    g
}

/// Pedestal de circo con estrellas y cenefa.
fn tub(g: &mut Geo, at: Vec3, r: f32, h: f32, c: Color) {
    g.tex(Tex::Wood).lathe(at, &[(0.0, 0.0), (r * 1.08, 0.0), (r * 0.92, h), (0.0, h)], 30, c);
    g.torus(at + Vec3::Y * 0.05, r * 1.08, 0.05, GOLD).torus(at + Vec3::Y * h, r * 0.94, 0.05, GOLD);
    for k in 0..7 {
        let q = Quat::from_rotation_y(k as f32 / 7.0 * TAU);
        g.tex(Tex::Plain).prism(&star_outline(5, h * 0.27, h * 0.12), 0.05, Transform::from_translation(at + q * Vec3::new(0.0, h * 0.5, r * 1.0)).with_rotation(q * Quat::from_rotation_x(-0.1)), CREAM);
    }
}

/// Noria: la rueda gira y sus cestas cuelgan siempre derechas.
fn ferris(kit: &mut Kit, at: Vec3, r: f32) -> Vec<Entity> {
    let mut g = Geo::new();
    g.tex(Tex::Metal);
    for z in [-0.5f32, 0.5] {
        g.torus_oriented(Vec3::Z * z, Quat::from_rotation_x(PI / 2.0), r, 0.09, CREAM).torus_oriented(Vec3::Z * z, Quat::from_rotation_x(PI / 2.0), r * 0.55, 0.06, hex(0xf2a24a));
        for k in 0..10 {
            let d = Vec2::from_angle(k as f32 / 10.0 * TAU).extend(0.0) * r;
            g.capsule(Vec3::Z * z, d + Vec3::Z * z, 0.07, 0.05, if k % 2 == 0 { RED } else { CREAM });
        }
    }
    for k in 0..40 {
        let d = Vec2::from_angle(k as f32 / 40.0 * TAU).extend(0.0) * r;
        g.tex(Tex::Lamp).ellipsoid_res(d + Vec3::Z * 0.62, Vec3::splat(0.12), [hex(0xffe08a), hex(0xff9ac0), hex(0x9ae8ff)][k % 3], 8, 6);
    }
    g.cylinder_z(Vec3::ZERO, 0.55, 0.7, GOLD);
    let wheel = kit.toy(g, Transform::from_translation(at + Vec3::Y * (r + 1.7)));
    let turn = 0.16;
    kit.commands.entity(wheel).insert(Spin(Vec3::Z * turn));
    let cabins: Vec<Entity> = (0..10)
        .map(|k| {
            let mut c = Geo::new();
            let color = PLAYER_COLORS[k % 8];
            c.tex(Tex::Wood).lathe(Vec3::Y * -1.35, &[(0.0, 0.0), (0.5, 0.05), (0.62, 0.55), (0.56, 0.55), (0.0, 0.3)], 18, color);
            c.tex(Tex::Cloth).lathe(Vec3::Y * -0.35, &[(0.72, 0.0), (0.4, 0.22), (0.0, 0.38)], 18, lighten(color, 0.25));
            for x in [-0.45f32, 0.45] {
                c.tex(Tex::Metal).capsule(Vec3::new(x, -0.85, 0.0), Vec3::new(x, -0.3, 0.0), 0.03, 0.03, CREAM);
            }
            let d = Vec2::from_angle(k as f32 / 10.0 * TAU).extend(0.0) * r;
            let e = kit.toy(c, Transform::from_translation(d));
            kit.commands.entity(e).insert(Spin(Vec3::Z * -turn));
            e
        })
        .collect();
    kit.adopt(wheel, &cabins);
    let mut legs = Geo::new();
    for z in [-1.1f32, 1.1] {
        for x in [-1.0f32, 1.0] {
            legs.tex(Tex::Metal).capsule(at + Vec3::new(x * r * 0.62, 0.0, z * 1.5), at + Vec3::new(0.0, r + 1.7, z * 0.8), 0.18, 0.13, hex(0x4a6fd0));
        }
    }
    vec![wheel, kit.toy(legs, Transform::IDENTITY)]
}

/// Altura del centro del bombo y su radio.
pub const DRUM: (f32, f32) = (1.72, 0.92);

/// El oso del bombo, con su tambor. Devuelve el conjunto y sus dos brazos con la maza.
pub fn drummer(kit: &mut Kit, at: Vec3) -> (Entity, [Entity; 2]) {
    let fur = hex(0x9a6a42);
    let pale = hex(0xe8c79a);
    let coat = RED;
    let mut g = Geo::new();
    tub(&mut g, Vec3::ZERO, 1.55, 0.7, PLUM);
    // Bombo de pie, mirando al público.
    let (y, r) = DRUM;
    let c = Vec3::new(0.0, y, 0.55);
    g.tex(Tex::Wood).cylinder_z(c, r, 0.42, RED);
    for z in [-0.4f32, 0.4] {
        g.torus_oriented(c + Vec3::Z * z, Quat::from_rotation_x(PI / 2.0), r, 0.075, GOLD);
    }
    for k in 0..12 {
        let d = Vec2::from_angle((k as f32 + 0.5) / 12.0 * TAU).extend(0.0) * (r + 0.02);
        let e = Vec2::from_angle((k as f32 + 1.0) / 12.0 * TAU).extend(0.0) * (r + 0.02);
        g.tex(Tex::Cloth).capsule(c + d - Vec3::Z * 0.36, c + e + Vec3::Z * 0.36, 0.025, 0.025, CREAM);
    }
    g.tex(Tex::Skin).disc_z(c + Vec3::Z * 0.44, r * 0.94, hex(0xfff1d6));
    g.tex(Tex::Plain).prism(&star_outline(5, r * 0.5, r * 0.23), 0.02, Transform::from_translation(c + Vec3::Z * 0.45), hex(0xf2b632));
    for x in [-0.55f32, 0.55] {
        g.tex(Tex::Wood).capsule(Vec3::new(x, 0.7, 0.55), Vec3::new(x * 0.8, 1.2, 0.55), 0.08, 0.08, WALNUT);
    }
    // Oso con casaca y chistera, que asoma por encima.
    let mut b = Geo::new();
    b.tex(Tex::Velvet).ellipsoid(Vec3::new(0.0, 1.35, -0.55), Vec3::new(0.78, 0.98, 0.62), coat);
    b.tex(Tex::Hair).ellipsoid(Vec3::new(0.0, 2.05, -0.48), Vec3::new(0.62, 0.45, 0.5), fur);
    b.ellipsoid(Vec3::new(0.0, 2.78, -0.45), Vec3::new(0.6, 0.55, 0.52), fur);
    b.ellipsoid(Vec3::new(0.0, 2.62, 0.0), Vec3::new(0.27, 0.2, 0.2), pale);
    b.tex(Tex::Plain).ellipsoid(Vec3::new(0.0, 2.72, 0.17), Vec3::new(0.1, 0.07, 0.06), COAL).ellipsoid(Vec3::new(0.0, 2.53, 0.16), Vec3::new(0.1, 0.045, 0.04), hex(0x8a2f3a));
    for s in [-1.0f32, 1.0] {
        b.tex(Tex::Hair).ball(Vec3::new(s * 0.46, 3.2, -0.5), 0.2, fur).ellipsoid(Vec3::new(s * 0.46, 3.2, -0.38), Vec3::new(0.12, 0.12, 0.1), pale);
        b.tex(Tex::Plain).ellipsoid(Vec3::new(s * 0.23, 2.88, 0.02), Vec3::new(0.09, 0.11, 0.05), Color::WHITE).ball(Vec3::new(s * 0.22, 2.87, 0.06), 0.055, COAL);
        b.tex(Tex::Hair).capsule(Vec3::new(s * 0.33, 3.04, 0.02), Vec3::new(s * 0.14, 3.06, 0.05), 0.035, 0.03, darken(fur, 0.4));
        b.tex(Tex::Cloth).ball(Vec3::new(s * 0.62, 1.98, -0.5), 0.22, GOLD);
    }
    // Pajarita y chistera.
    for s in [-1.0f32, 1.0] {
        b.tex(Tex::Cloth).ellipsoid(Vec3::new(s * 0.17, 2.24, 0.02), Vec3::new(0.18, 0.12, 0.06), hex(0x2f7bf0));
    }
    b.ball(Vec3::new(0.0, 2.24, 0.06), 0.07, GOLD);
    b.tex(Tex::Velvet).lathe(Vec3::new(0.08, 3.22, -0.5), &[(0.0, 0.0), (0.52, 0.0), (0.52, 0.05), (0.31, 0.07), (0.35, 0.6), (0.0, 0.62)], 26, COAL);
    b.tex(Tex::Cloth).lathe(Vec3::new(0.08, 3.29, -0.5), &[(0.33, 0.0), (0.335, 0.14)], 26, coat);
    g.append(&b, xyz(0.0, 0.72, 0.0));
    let body = kit.toy(g, Transform::from_translation(at));
    let arms = [-1.0f32, 1.0].map(|s| {
        let mut a = Geo::new();
        a.tex(Tex::Velvet).capsule(Vec3::ZERO, Vec3::new(s * 0.36, 0.1, 0.42), 0.19, 0.16, coat);
        a.tex(Tex::Hair).capsule(Vec3::new(s * 0.36, 0.1, 0.42), Vec3::new(s * 0.34, 0.0, 0.92), 0.15, 0.15, fur);
        a.tex(Tex::Wood).capsule(Vec3::new(s * 0.52, 0.05, 0.95), Vec3::new(s * 0.02, -0.2, 1.4), 0.045, 0.045, OAK);
        a.tex(Tex::Hair).sphere(Vec3::new(s * -0.02, -0.22, 1.44), 0.2, CREAM);
        kit.toy(a, arm_pose(s, 0.0))
    });
    kit.adopt(body, &arms);
    (body, arms)
}

/// Brazo del oso; `up` va de 0 (maza en el parche) a 1 (en alto).
pub fn arm_pose(s: f32, up: f32) -> Transform {
    Transform::from_xyz(s * 0.6, 2.86, -0.2).with_rotation(Quat::from_rotation_x(0.6 - 1.3 * up) * Quat::from_rotation_y(-s * 0.25 * up))
}

/// Nubarrón con cara. La boca y los mofletes van aparte, para que coja aire y sople.
pub fn cloud(kit: &mut Kit) -> (Entity, [Entity; 3]) {
    let (grey, dark) = (hex(0xe4e6f4), hex(0xb2b8d6));
    let mut g = Geo::new();
    g.tex(Tex::Snow);
    for (p, r) in [((0.0, 0.0, 0.0), 1.15), ((-1.1, -0.1, -0.1), 0.85), ((1.05, -0.12, -0.1), 0.8), ((-0.55, 0.65, -0.15), 0.8), ((0.5, 0.7, -0.2), 0.85), ((-1.75, -0.35, -0.2), 0.5), ((1.7, -0.35, -0.2), 0.48), ((0.0, 0.95, -0.35), 0.7)] {
        g.ellipsoid(Vec3::from(p), Vec3::new(r, r * 0.9, r * 0.85), grey);
    }
    g.paint(|p, n| mix(dark, grey, (0.55 + 0.4 * n.y + 0.2 * p.y).clamp(0.0, 1.0)));
    g.tex(Tex::Plain);
    for s in [-1.0f32, 1.0] {
        g.ellipsoid(Vec3::new(s * 0.4, 0.3, 0.92), Vec3::new(0.2, 0.26, 0.1), Color::WHITE).ball(Vec3::new(s * 0.36, 0.26, 0.99), 0.11, COAL);
        g.tex(Tex::Hair).capsule(Vec3::new(s * 0.66, 0.68, 0.86), Vec3::new(s * 0.2, 0.5, 0.98), 0.07, 0.06, darken(dark, 0.4)).tex(Tex::Plain);
    }
    let body = kit.toy(g, Transform::IDENTITY);
    let cheeks = [-1.0f32, 1.0].map(|s| {
        let mut c = Geo::new();
        c.tex(Tex::Snow).ellipsoid(Vec3::ZERO, Vec3::new(0.34, 0.3, 0.26), hex(0xffb3c4));
        kit.toy(c, xyz(s * 0.66, -0.2, 0.9))
    });
    let mut m = Geo::new();
    m.tex(Tex::Hair).torus_oriented(Vec3::ZERO, Quat::from_rotation_x(PI / 2.0), 0.17, 0.07, hex(0xf08aa0));
    m.tex(Tex::Plain).disc_z(Vec3::Z * 0.01, 0.16, hex(0x5a2f4a));
    let mouth = kit.toy(m, xyz(0.0, -0.32, 1.08));
    let parts = [cheeks[0], cheeks[1], mouth];
    kit.adopt(body, &parts);
    for e in [body, cheeks[0], cheeks[1], mouth] {
        kit.commands.entity(e).insert(NotShadowCaster);
    }
    (body, parts)
}

/// Todo lo que rodea a las carpas; `gap` es la distancia de cada una al centro y `wheel`, dónde
/// queda la noria.
pub fn scenery(kit: &mut Kit, gap: f32, wheel: f32) -> Vec<Entity> {
    let mut g = Geo::new();
    meadow(&mut g, Tex::Grass, 0.0, 24.0, 70.0, hex(0xa6cc62));
    // Pista de serrín para los dos circos.
    g.tex(Tex::Sand).surface(72, 4, true, |u, v| {
        let a = -u * TAU;
        let q = (1.0 - v) * (1.0 + 0.035 * (a * 7.0).sin() + 0.025 * (a * 13.0).cos());
        Vec3::new(a.cos() * q * (gap + 5.0), 0.02 + 0.015 * v, a.sin() * q * 5.3 + 0.1)
    }, |_, _| hex(0xe8c48a));
    for s in [-1.0f32, 1.0] {
        // Pista de cada circo: bordillo a trozos y una alfombra de estrella.
        for k in 0..20 {
            let a = k as f32 / 20.0 * TAU;
            let q = Quat::from_rotation_y(-a);
            g.tex(Tex::Wood).rounded_box_q(Vec3::new(s * gap + a.cos() * 1.75, 0.13, a.sin() * 1.75), q, Vec3::new(0.13, 0.13, 0.27), 0.05, if k % 2 == 0 { CREAM } else { TEAM[(s > 0.0) as usize] });
        }
        g.tex(Tex::Velvet).cylinder(Vec3::new(s * gap, 0.02, 0.0), 1.6, 0.04, 0.02, hex(0x7a3f6a));
        g.tex(Tex::Cloth).prism(&star_outline(8, 1.35, 0.85), 0.03, xyz(s * gap, 0.08, 0.0).with_rotation(Quat::from_rotation_x(-PI / 2.0)), hex(0xf6d27a));
    }
    // Carromatos en corro, por detrás.
    for (k, (x, z, yaw, c, t)) in [(-13.2f32, -6.8f32, 0.55f32, TEAL, CREAM), (-7.4, -10.2, 0.18, hex(0xe8743c), GOLD), (7.0, -10.4, -0.16, hex(0x3a6fc8), CREAM), (13.4, -6.6, -0.6, PLUM, GOLD)].into_iter().enumerate() {
        g.append(&wagon(c, t), put(x, 0.0, z, yaw, 1.05));
        g.append(&crate_box(0.8, Some(PLAYER_COLORS[k * 2])), put(x + 2.6, 0.0, z + 1.2, k as f32, 1.0));
    }
    // Gradas con público, a los dos lados del bombo.
    for s in [-1.0f32, 1.0] {
        g.append(&stand(5.4, 3, 40 + (s > 0.0) as usize * 90), put(s * 4.3, 0.0, -7.2, -s * 0.12, 0.95));
    }
    g.append(&popcorn_cart(), put(-(gap + 6.0), 0.0, -2.6, 0.5, 1.15));
    g.append(&cannon(), put(gap + 5.9, 0.0, -2.4, PI + 0.4, 1.1));
    // Farolas con guirnaldas de luces y banderines que cruzan el recinto.
    let posts = [Vec3::new(-gap - 4.6, 0.0, -4.6), Vec3::new(-2.9, 0.0, -5.2), Vec3::new(2.9, 0.0, -5.2), Vec3::new(gap + 4.6, 0.0, -4.6)];
    for p in posts {
        g.tex(Tex::Wood).capsule(p, p + Vec3::Y * 5.0, 0.13, 0.1, CREAM);
        for k in 0..7 {
            g.torus(p + Vec3::Y * (0.5 + 0.7 * k as f32), 0.125, 0.035, RED);
        }
        g.tex(Tex::Plain).ball(p + Vec3::Y * 5.12, 0.2, GOLD);
    }
    for w in posts.windows(2) {
        string_lights(&mut g, w[0] + Vec3::Y * 4.9, w[1] + Vec3::Y * 4.9, 0.8);
        bunting(&mut g, w[0] + Vec3::Y * 4.3, w[1] + Vec3::Y * 4.3, 0.7);
    }
    // Trastos: pacas, pesas de forzudo, mazas y aros.
    for (x, z, a) in [(-gap - 5.2, 1.7, 0.3), (-gap - 5.9, 0.7, 1.2), (gap + 5.4, 1.5, -0.4), (0.9, -4.3, 0.2)] {
        g.append(&hay(), put(x, 0.0, z, a, 1.0));
    }
    for s in [-1.0f32, 1.0] {
        let at = Vec3::new(s * (gap + 4.7), 0.0, 3.3);
        g.tex(Tex::Metal).capsule(at + Vec3::new(-0.5, 0.26, 0.0), at + Vec3::new(0.5, 0.26, 0.0), 0.05, 0.05, hex(0x9aa4b8));
        for q in [-1.0f32, 1.0] {
            g.sphere(at + Vec3::new(q * 0.55, 0.27, 0.0), 0.27, hex(0x3a3f52));
        }
        g.append(&props::flowers(PLAYER_COLORS[3], s), put(s * (gap + 3.4), 0.0, 4.4, 0.0, 1.4));
    }
    for k in 0..26usize {
        let s = if k % 2 == 0 { -1.0f32 } else { 1.0 };
        let (x, z) = (s * (1.0 + 13.0 * dice(k + 30)), 4.7 + 2.0 * dice(k + 60));
        if k % 3 == 0 {
            g.append(&props::flowers(PLAYER_COLORS[(k * 5) % 8], k as f32), put(x, 0.0, z, k as f32, 1.1));
        } else {
            g.append(&tuft(hex(0x7fb24a), k), put(x, 0.0, z, k as f32, 1.2));
        }
    }
    fence(&mut g, Vec3::new(-24.0, 0.0, -12.6), Vec3::new(24.0, 0.0, -12.6), 1.0, CREAM);
    grove(&mut g, 26, 900, [-34.0, 34.0, -26.0, -15.0], 2.3, false, |p| p.x.abs() < 3.0 || (p.x - 0.5 - wheel).abs() < 5.0);
    hills(&mut g, Tex::Grass, 0.0, -44.0, hex(0xa9b85e));
    hills(&mut g, Tex::Rock, 5.0, -78.0, hex(0xc9a0b8));
    let mut kids = vec![kit.toy(g, Transform::IDENTITY)];
    kids.extend(ferris(kit, Vec3::new(wheel, 0.0, -20.0), 7.2));
    // La foca y su pelota, que no se le cae nunca.
    let at = Vec3::new(-2.6, 0.0, -3.9);
    kids.push(kit.toy(seal(), put(at.x, 0.0, at.z, 0.5, 0.92)));
    let mut b = Geo::new();
    b.tex(Tex::Plain).surface(24, 14, true, |u, v| sphere_dir(u, v) * 0.27, |p, _| if ((p.z.atan2(p.x) / TAU + 0.5) * 6.0) as i32 % 2 == 0 { hex(0xff6a5a) } else { CREAM });
    let nose = at + Quat::from_rotation_y(0.5) * Vec3::new(0.56, 1.72, 0.0);
    let ball = kit.toy(b, Transform::from_translation(nose + Vec3::Y * 0.42));
    kit.commands.entity(ball).insert(Bob { base: nose + Vec3::Y * 0.5, amp: 0.2, speed: 4.2, phase: 0.0 });
    kids.push(ball);
    // Ramo de globos atado a un carromato.
    let bunch = kit.root(xyz(-gap - 5.3, 0.6, -2.0));
    kit.commands.entity(bunch).insert(Sway { base: Quat::IDENTITY, axis: Vec3::Z, amp: 0.08, speed: 1.1, phase: 0.0 });
    let list: Vec<Entity> = (0..6usize)
        .map(|k| {
            let a = k as f32 / 6.0 * TAU;
            let top = Vec3::new(a.cos() * 0.5, 2.5 + 0.5 * dice(k + 3), a.sin() * 0.4);
            let mut g = balloon(PLAYER_COLORS[k]);
            g.tex(Tex::Plain).capsule(Vec3::ZERO, -top / 0.32, 0.03, 0.03, CREAM);
            kit.toy(g, Transform::from_translation(top).with_scale(Vec3::splat(0.32)))
        })
        .collect();
    kit.adopt(bunch, &list);
    kids.push(bunch);
    for k in 0..6 {
        kids.push(pennant(kit, k, Vec3::new([-5.9f32, -4.4, -2.9, 2.9, 4.4, 5.9][k], 1.5 + 0.55 * (k % 2) as f32, -7.0 - 0.9 * (k % 2) as f32)));
    }
    let e = kit.toy(blimp(hex(0xff8a5a)), xyz(-9.0, 13.0, -34.0).with_scale(Vec3::splat(1.8)));
    kit.commands.entity(e).insert(Cross { velocity: Vec3::X * 0.7, limit: 34.0 });
    kids.push(e);
    for k in 0..4usize {
        let e = kit.toy(gull(), put(-9.0 + 5.0 * k as f32, 9.5 + 1.5 * dice(k), -18.0 - 3.0 * k as f32, 0.0, 0.9));
        kit.commands.entity(e).insert(Cross { velocity: Vec3::X * (1.2 + dice(k)), limit: 26.0 });
        kids.push(e);
    }
    kids.extend(crate::sky::spawn(kit, hex(0xffbf94), hex(0x7a5fe0)));
    kids
}
