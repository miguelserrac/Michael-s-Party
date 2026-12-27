//! Objetos 3D reutilizables construidos con `Geo`.

use std::f32::consts::{PI, TAU};

use bevy::prelude::*;

use crate::geo::*;

const WOOD: Color = hex(0xc98b4e);

/// Barril de 1,1 de alto y 0,5 de radio, con la base en `y = 0`.
pub fn barrel(band: Color) -> Geo {
    let mut g = Geo::new();
    let n = 14;
    for i in 0..n {
        // Cada duela tiene su tono: se nota que gira.
        let c = if i % 2 == 0 { WOOD } else { darken(WOOD, 0.09) };
        let (a0, a1) = (i as f32 / n as f32 * TAU, (i as f32 + 1.0) / n as f32 * TAU);
        g.surface(
            3,
            10,
            false,
            |u, v| {
                let a = -(a0 + (a1 - a0) * u);
                let r = 0.4 + 0.1 * (v * PI).sin();
                Vec3::new(r * a.cos(), v * 1.1, r * a.sin())
            },
            |_, _| c,
        );
    }
    for (y, r) in [(0.0, 0.4), (1.1, 0.4)] {
        g.cylinder(Vec3::Y * (y - 0.03), r - 0.02, 0.06, 0.01, darken(WOOD, 0.2));
    }
    for y in [0.08, 0.36, 0.74, 1.02] {
        let r = 0.4 + 0.1 * (y / 1.1 * PI).sin();
        g.lathe(Vec3::Y * (y - 0.045), &[(r - 0.02, 0.0), (r + 0.022, 0.01), (r + 0.022, 0.08), (r - 0.02, 0.09)], 28, band);
    }
    g
}

/// Una duela suelta, para cuando el barril se rompe.
pub fn plank() -> Geo {
    let mut g = Geo::new();
    g.rounded_box(Vec3::ZERO, Vec3::new(0.1, 0.5, 0.03), 0.02, WOOD);
    g
}

pub fn cloud() -> Geo {
    let mut g = Geo::new();
    for (x, y, z, r) in [
        (0.0, 0.0, 0.0, 0.62), (0.62, -0.1, 0.05, 0.46), (-0.62, -0.08, 0.02, 0.48), (0.28, 0.3, -0.05, 0.42),
        (-0.3, 0.28, 0.05, 0.4), (1.02, -0.2, 0.0, 0.28), (-1.04, -0.2, 0.0, 0.3), (0.1, -0.12, 0.3, 0.44),
    ] {
        g.ellipsoid(Vec3::new(x, y, z), Vec3::new(r, r * 0.86, r), Color::WHITE);
    }
    g.paint(|p, _| mix(hex(0xdfe9fb), Color::WHITE, ((p.y + 0.5) / 0.6).clamp(0.0, 1.0)));
    g
}

pub fn palm(lean: f32) -> Geo {
    let mut g = Geo::new();
    let pts: Vec<Vec3> = (0..=8)
        .map(|i| {
            let t = i as f32 / 8.0;
            Vec3::new(lean * t * t, t * 1.7, 0.0)
        })
        .collect();
    g.tube_tapered(&pts, |v| 0.1 - 0.045 * v, hex(0xb98552));
    let top = pts[8];
    for i in 0..8 {
        let a = i as f32 / 8.0 * TAU + 0.2;
        let d = Vec3::new(a.cos(), 0.0, a.sin());
        let side = Vec3::new(-a.sin(), 0.0, a.cos());
        let green = if i % 2 == 0 { hex(0x3fb55a) } else { hex(0x57c868) };
        let leaf = |t: f32| top + d * (0.95 * t) + Vec3::Y * (0.32 * (t * PI * 0.9).sin() - 0.42 * t * t);
        for up in [1.0, -1.0] {
            g.surface(
                4,
                8,
                false,
                |u, v| {
                    let w = 0.17 * (v * PI).sin().powf(0.7) * (1.0 - 0.3 * v);
                    leaf(v) + side * (up * (u - 0.5) * 2.0 * w) - Vec3::Y * ((u - 0.5).abs() * 0.12)
                },
                |_, _| green,
            );
        }
    }
    for i in 0..3 {
        let a = i as f32 * 2.1;
        g.ball(top + Vec3::new(a.cos() * 0.09, -0.08, a.sin() * 0.09), 0.075, hex(0x8a5a34));
    }
    g
}

pub fn tree(c: Color) -> Geo {
    let mut g = Geo::new();
    g.capsule(Vec3::ZERO, Vec3::Y * 0.5, 0.09, 0.07, hex(0xa87446));
    for (x, y, z, r) in [(0.0, 0.85, 0.0, 0.42), (0.26, 0.68, 0.08, 0.28), (-0.24, 0.7, -0.06, 0.3), (0.02, 1.16, 0.0, 0.27)] {
        g.sphere(Vec3::new(x, y, z), r, c);
    }
    g.paint(move |p, _| if p.y < 0.42 { hex(0xa87446) } else { mix(darken(c, 0.12), lighten(c, 0.2), ((p.y - 0.4) / 0.9).clamp(0.0, 1.0)) });
    g
}

pub fn rock(c: Color, seed: f32) -> Geo {
    let mut g = Geo::new();
    g.surface(
        10,
        7,
        true,
        |u, v| {
            let d = sphere_dir(u, v);
            d * Vec3::new(0.4, 0.3, 0.36) * (1.0 + 0.18 * ((d.x * 5.0 + seed).sin() * (d.z * 4.0 + seed * 2.0).cos()))
        },
        |_, n| lighten(c, n.y.max(0.0) * 0.25),
    );
    g
}

/// Dado de lado 1 con cantos redondeados. El 1 mira a +Z y el 6 a -Z.
pub fn die(body: Color, pips: Color) -> Geo {
    let mut g = Geo::new();
    g.rounded_box(Vec3::ZERO, Vec3::splat(0.5), 0.14, body);
    for v in 1..=6u8 {
        let q = die_face(v).inverse();
        let d = 0.24;
        let spots: &[(f32, f32)] = match v {
            1 => &[(0.0, 0.0)],
            2 => &[(-1.0, -1.0), (1.0, 1.0)],
            3 => &[(-1.0, -1.0), (0.0, 0.0), (1.0, 1.0)],
            4 => &[(-1.0, -1.0), (1.0, 1.0), (-1.0, 1.0), (1.0, -1.0)],
            5 => &[(-1.0, -1.0), (1.0, 1.0), (-1.0, 1.0), (1.0, -1.0), (0.0, 0.0)],
            _ => &[(-1.0, -1.0), (1.0, 1.0), (-1.0, 1.0), (1.0, -1.0), (-1.0, 0.0), (1.0, 0.0)],
        };
        let r = if v == 1 { 0.15 } else { 0.095 };
        let c = if v == 1 { hex(0xff4f6d) } else { pips };
        for (x, y) in spots {
            g.append(
                Geo::new().ellipsoid_res(Vec3::ZERO, Vec3::new(r, r, 0.025), c, 16, 8),
                Transform::from_translation(q * Vec3::new(x * d, y * d, 0.497)).with_rotation(q),
            );
        }
    }
    g
}

/// Rotación que pone la cara `v` mirando a +Z.
pub fn die_face(v: u8) -> Quat {
    match v {
        1 => Quat::IDENTITY,
        2 => Quat::from_rotation_y(-PI / 2.0),
        3 => Quat::from_rotation_x(PI / 2.0),
        4 => Quat::from_rotation_x(-PI / 2.0),
        5 => Quat::from_rotation_y(PI / 2.0),
        _ => Quat::from_rotation_y(PI),
    }
}

/// Peana redonda blanca con aro de color; la cara superior queda en `y = h`.
pub fn pedestal(r: f32, h: f32, ring: Color) -> Geo {
    let mut g = Geo::new();
    g.cylinder(Vec3::ZERO, r, h, 0.05, ring);
    g.cylinder(Vec3::Y * (h - 0.05), r * 0.82, 0.055, 0.02, Color::WHITE);
    g
}

pub fn chest() -> Geo {
    let (wood, gold) = (hex(0xa4603a), hex(0xffcf40));
    let mut g = Geo::new();
    g.rounded_box(Vec3::new(0.0, 0.3, 0.0), Vec3::new(0.6, 0.3, 0.4), 0.06, wood);
    let mut lid = Geo::new();
    lid.surface(
        14,
        2,
        false,
        |u, v| Vec3::new(1.2 * (0.5 - v), 0.36 * (u * PI).sin(), 0.4 * (u * PI).cos()),
        |_, _| lighten(wood, 0.1),
    );
    for x in [-0.6, 0.6] {
        let rim: Vec<Vec3> = (0..=14)
            .map(|i| {
                let a = i as f32 / 14.0 * PI;
                Vec3::new(x, 0.36 * a.sin(), 0.4 * a.cos() * -x.signum())
            })
            .collect();
        lid.fan(Vec3::new(x, 0.0, 0.0), &rim, |_| Vec3::X * x.signum(), wood);
    }
    g.append(&lid, Transform::from_xyz(0.0, 0.62, -0.12).with_rotation(Quat::from_rotation_x(-0.75)));
    for x in [-0.42, 0.42] {
        g.rounded_box(Vec3::new(x, 0.3, 0.0), Vec3::new(0.05, 0.31, 0.42), 0.02, gold);
    }
    g.rounded_box(Vec3::new(0.0, 0.42, 0.4), Vec3::new(0.09, 0.11, 0.04), 0.03, gold);
    for i in 0..26 {
        let a = i as f32 * 2.4;
        let r = 0.09 * (i as f32).sqrt();
        g.append(
            Geo::new().cylinder(Vec3::ZERO, 0.1, 0.035, 0.012, if i % 7 == 3 { hex(0xff5f7e) } else { gold }),
            Transform::from_xyz(a.cos() * r * 1.05, 0.6 + 0.12 * (1.0 - r / 0.5), a.sin() * r * 0.68)
                .with_rotation(Quat::from_euler(EulerRot::XYZ, a.sin() * 0.7, 0.0, a.cos() * 0.7)),
        );
    }
    g
}

pub fn phone(c: Color) -> Geo {
    let mut g = Geo::new();
    g.rounded_box(Vec3::ZERO, Vec3::new(0.32, 0.6, 0.05), 0.05, hex(0x3a3b48));
    g.rounded_box(Vec3::new(0.0, 0.0, 0.03), Vec3::new(0.28, 0.53, 0.03), 0.02, c);
    g
}

pub fn bomb() -> Geo {
    let mut g = Geo::new();
    g.sphere(Vec3::ZERO, 0.5, hex(0x34364a));
    g.cylinder(Vec3::Y * 0.44, 0.15, 0.14, 0.03, hex(0x7b7f97));
    g.tube(&[Vec3::Y * 0.55, Vec3::new(0.05, 0.72, 0.0), Vec3::new(0.2, 0.82, 0.0)], 0.03, hex(0xe8d9b8));
    g.prism(&star_outline(8, 0.2, 0.09), 0.06, Transform::from_xyz(0.24, 0.86, 0.0), hex(0xffb020));
    g
}

/// Reloj gigante sin manecillas (la aguja es una entidad aparte). Radio 2,4.
pub fn clock() -> Geo {
    let mut g = Geo::new();
    let q = Quat::from_rotation_x(PI / 2.0);
    let mut disc = Geo::new();
    disc.cylinder(Vec3::ZERO, 2.4, 0.4, 0.14, hex(0xff5f8f));
    disc.cylinder(Vec3::Y * 0.36, 2.1, 0.08, 0.02, Color::WHITE);
    g.append(&disc, Transform::from_rotation(q));
    for i in 0..12 {
        let a = i as f32 / 12.0 * TAU;
        let big = i % 3 == 0;
        g.rounded_box_q(
            Vec3::new(a.sin() * 1.78, a.cos() * 1.78, 0.45),
            Quat::from_rotation_z(-a),
            Vec3::new(if big { 0.07 } else { 0.04 }, if big { 0.2 } else { 0.12 }, 0.03),
            0.03,
            if big { hex(0x7a4fe0) } else { hex(0xc3b6e8) },
        );
    }
    for sx in [-1.0, 1.0] {
        g.sphere(Vec3::new(sx * 1.5, 2.25, 0.1), 0.62, hex(0xffc93a));
        g.capsule(Vec3::new(sx * 1.3, -1.9, 0.15), Vec3::new(sx * 1.75, -2.9, 0.15), 0.16, 0.13, hex(0xffc93a));
    }
    g.capsule(Vec3::new(0.0, 2.4, 0.1), Vec3::new(0.0, 2.85, 0.1), 0.12, 0.2, hex(0x7a4fe0));
    g
}

/// Ring circular con borde acolchado. La lona queda en `y = 0`.
pub fn ring(r: f32) -> Geo {
    let mut g = Geo::new();
    g.lathe(
        Vec3::ZERO,
        &[(0.0, -1.6), (r * 0.55, -1.5), (r * 0.9, -0.75), (r + 0.25, -0.4), (r + 0.3, -0.1), (r + 0.1, -0.005), (r, 0.0)],
        64,
        hex(0x8d6be8),
    );
    let bands = [(0.0, hex(0xffd24a)), (0.2, hex(0xfff3d2)), (0.45, hex(0xffe3a6)), (0.72, hex(0xfff3d2)), (1.0, hex(0xffd98c))];
    for w in bands.windows(2) {
        g.lathe(Vec3::ZERO, &[(w[1].0 * r, 0.0), (w[0].0 * r, 0.0)], 64, w[1].1);
    }
    // El torno anterior va de fuera a dentro: su cara mira hacia arriba.
    g.torus(Vec3::Y * 0.02, r + 0.12, 0.16, hex(0xff5f8f));
    g
}

/// Onda de adorno para la miniatura del ring; radio 1.
pub fn wave() -> Geo {
    let mut g = Geo::new();
    g.lathe(Vec3::ZERO, &[(1.05, 0.0), (1.02, 0.6), (0.98, 0.75), (0.94, 0.6), (0.8, 0.0)], 72, Color::WHITE);
    g
}

pub fn heart(c: Color) -> Geo {
    let mut g = Geo::new();
    g.prism(&heart_outline(1.0), 0.35, Transform::IDENTITY, c);
    g
}

/// Aguja del reloj apuntando a las 12, con el eje en el origen.
pub fn clock_hand() -> Geo {
    let mut g = Geo::new();
    g.capsule(Vec3::NEG_Y * 0.3, Vec3::Y * 1.45, 0.09, 0.05, hex(0x3d2f66));
    g.sphere(Vec3::ZERO, 0.2, hex(0x3d2f66));
    g
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn die_faces_are_consistent() {
        // Las caras opuestas suman 7 y ninguna rotación se repite.
        let normal = |v| die_face(v).inverse() * Vec3::Z;
        for v in 1..=3u8 {
            assert!((normal(v) + normal(7 - v)).length() < 1e-4, "{v}");
        }
        for a in 1..=6u8 {
            for b in a + 1..=6 {
                assert!(normal(a).distance(normal(b)) > 1.0);
            }
        }
    }

    #[test]
    fn props_build() {
        for g in [barrel(WOOD), plank(), cloud(), palm(0.4), tree(WOOD), rock(WOOD, 1.0), die(WOOD, WOOD),
            pedestal(1.0, 0.2, WOOD), chest(), phone(WOOD), bomb(), clock(), ring(6.0), wave(), heart(WOOD), clock_hand()]
        {
            assert!(g.vertex_count() > 0);
        }
    }
}
