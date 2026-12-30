//! Piezas únicas de Isla Aventura: templo, Guardián, muralla, puentes, gruta, estatuas y
//! los personajes que aparecen en las casillas especiales.

use std::f32::consts::{PI, TAU};

use bevy::prelude::*;

use crate::geo::*;
use crate::props;
use crate::textures::Tex;

fn v(x: f32, y: f32, z: f32) -> Vec3 {
    Vec3::new(x, y, z)
}

/// Superficie de casilla: un cuadrado de esquinas redondeadas con su textura.
pub fn tile_top(half: f32) -> Geo {
    let mut g = Geo::new();
    let r = half * 0.17;
    let rim: Vec<Vec3> = (0..32)
        .map(|i| {
            let a = -(i as f32 + 0.5) / 32.0 * TAU;
            let q = Vec2::from_angle(a);
            let c = Vec2::new(q.x.signum(), q.y.signum()) * (half - r);
            // Cada cuarto de vuelta recorre una esquina entera.
            let k = (i % 8) as f32 / 7.0 * PI / 2.0;
            let start = -((i / 8) as f32) * PI / 2.0;
            let e = Vec2::from_angle(start - k) * r;
            v(c.x + e.x, 0.0, c.y + e.y)
        })
        .collect();
    g.fan(Vec3::ZERO, &rim, |_| Vec3::Y, Color::WHITE);
    g.map_uv(|p| Vec2::new(0.5 + p.x / half / 2.0, 0.5 + p.z / half / 2.0));
    g
}

/// Losa de piedra que hay bajo cada casilla.
pub fn slab(half: f32, c: Color) -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Rock).rounded_box(Vec3::NEG_Y * 0.21, v(half + 0.05, 0.2, half + 0.05), 0.09, c);
    g
}

/// Puente de tablas sobre los puntos dados, con postes y cuerdas.
pub fn bridge(pts: &[Vec3]) -> Geo {
    let mut g = Geo::new();
    let wide = 1.35;
    let side = |i: usize| {
        let d = pts[(i + 1).min(pts.len() - 1)] - pts[i.saturating_sub(1)];
        v(-d.z, 0.0, d.x).normalize_or(Vec3::X)
    };
    for (i, p) in pts.iter().enumerate() {
        let s = side(i);
        let q = Quat::from_rotation_arc(Vec3::X, s);
        let tone = mix(hex(0xb98552), hex(0xe0ad74), 0.5 + 0.5 * (i as f32 * 2.7).sin());
        g.tex(Tex::Wood).rounded_box_q(*p - Vec3::Y * 0.24, q * Quat::from_rotation_y(0.03 * (i as f32 * 1.9).sin()), v(wide, 0.06, 0.15), 0.03, tone);
    }
    for k in [-1.0, 1.0] {
        let rail: Vec<Vec3> = (0..pts.len()).map(|i| pts[i] + side(i) * (k * wide * 0.96)).collect();
        g.tex(Tex::Wood).tube(&rail.iter().map(|p| *p - Vec3::Y * 0.34).collect::<Vec<_>>(), 0.08, hex(0x9a6c42));
        let every = 6;
        let posts: Vec<Vec3> = rail.iter().copied().step_by(every).chain(rail.last().copied()).collect();
        for p in &posts {
            g.tex(Tex::Bark).capsule(*p - Vec3::Y * 1.6, *p + Vec3::Y * 0.72, 0.085, 0.075, hex(0xa87a4e));
        }
        for w in posts.windows(2) {
            for y in [0.64, 0.3] {
                let rope: Vec<Vec3> = (0..=8).map(|i| {
                    let t = i as f32 / 8.0;
                    w[0].lerp(w[1], t) + Vec3::Y * (y - 0.16 * (t * PI).sin())
                }).collect();
                g.tex(Tex::Cloth).tube(&rope, 0.026, hex(0xe8cf9c));
            }
        }
    }
    g
}

/// Extremo de un puente partido, que avanza hacia -Z y termina en tablas rotas.
pub fn broken_end() -> Geo {
    let mut g = Geo::new();
    for i in 0..4 {
        let f = i as f32;
        let droop = 0.09 * f * f;
        let q = Quat::from_rotation_x(-0.2 * f) * Quat::from_rotation_y(0.12 * (f * 2.3).sin()) * Quat::from_rotation_z(0.05 * (f * 3.1).cos());
        let w = 1.25 - 0.13 * f * (0.6 + 0.4 * (f * 2.0).sin());
        g.tex(Tex::Wood).rounded_box_q(v(0.16 * (f * 1.7).sin(), -0.2 - droop, -f * 0.3), q, v(w, 0.055, 0.14), 0.03, mix(hex(0xb07c4a), hex(0xdba76c), (f * 1.3).sin().abs()));
    }
    for s in [-1.0, 1.0] {
        g.tex(Tex::Bark).capsule(v(s * 1.25, -1.0, 0.15), v(s * 1.25, 1.05, 0.15), 0.12, 0.1, hex(0x9a6c42));
        // Cuerda rota colgando en el vacío.
        let rope: Vec<Vec3> = (0..=10).map(|i| {
            let t = i as f32 / 10.0;
            v(s * (1.25 - 0.1 * t), 0.85 - 2.5 * t * t, 0.15 - 1.1 * t.sqrt())
        }).collect();
        g.tex(Tex::Cloth).tube(&rope, 0.035, hex(0xe8cf9c));
    }
    g
}

/// Hilada de sillares desiguales, de `x0` a `x1`, con alguno que falta.
fn course(g: &mut Geo, x0: f32, x1: f32, y: f32, high: f32, deep: f32, gaps: f32, seed: f32) {
    let (mut x, mut k) = (x0, 0.0);
    while x < x1 - 0.12 {
        let n = |f: f32| 0.5 + 0.5 * ((seed + k) * f).sin();
        let w = (0.5 + 0.45 * n(2.3)).min(x1 - x);
        if n(5.7) >= gaps {
            let c = mix(hex(0xc9b896), hex(0xeadcc0), n(3.1));
            let at = v(x + w / 2.0, y + high / 2.0, 0.07 * (n(7.9) - 0.5));
            g.tex(Tex::Rock).stone(at, Quat::from_rotation_y(0.06 * (n(4.4) - 0.5)) * Quat::from_rotation_z(0.035 * (n(6.1) - 0.5)), v(w / 2.0 - 0.015, high / 2.0 - 0.012, deep * (0.92 + 0.12 * n(1.9))), 0.06, c);
        }
        x += w;
        k += 1.0;
    }
}

/// Primer Muro: hiladas de piedra vieja con las almenas mordidas por el tiempo, un puño
/// grabado y hiedra. Es la parte que se viene abajo.
pub fn wall() -> Geo {
    let mut g = Geo::new();
    // Relleno oscuro, para que no se vea a través de las juntas.
    g.tex(Tex::Rock).rounded_box(v(0.0, 0.5, 0.0), v(1.72, 2.0, 0.26), 0.05, hex(0x8d7f6a));
    for i in 0..7 {
        course(&mut g, -1.85, 1.85, -1.1 + 0.55 * i as f32, 0.55, 0.4, 0.0, i as f32 * 3.3);
    }
    course(&mut g, -1.85, 1.85, 2.75, 0.42, 0.42, 0.34, 8.0);
    // Losa central con el puño: hay que romperla a golpes.
    for s in [1.0, -1.0] {
        g.tex(Tex::Rock).stone(v(0.0, 1.35, 0.42 * s), Quat::IDENTITY, v(0.62, 0.62, 0.1), 0.05, hex(0xf0e4c8));
        g.tex(Tex::Plain).rounded_box(v(0.0, 1.3, 0.52 * s), v(0.3, 0.24, 0.05), 0.05, hex(0xb0563a));
        for k in 0..4 {
            g.rounded_box(v(-0.225 + 0.15 * k as f32, 1.52, 0.54 * s), v(0.066, 0.1, 0.06), 0.04, hex(0xc4684a));
        }
    }
    ivy(&mut g, &[(-1.35, 2.7, 0.5), (1.2, 2.2, 0.48), (0.75, 3.0, 0.45), (-0.8, 0.4, 0.5)]);
    ivy(&mut g, &[(-1.0, 2.9, -0.5), (1.4, 1.9, -0.48)]);
    g
}

/// Matas de hiedra que cuelgan de una pared.
fn ivy(g: &mut Geo, spots: &[(f32, f32, f32)]) {
    for (i, (x, y, z)) in spots.iter().enumerate() {
        for k in 0..5 {
            let f = k as f32;
            let r = 0.24 - 0.03 * f;
            g.tex(Tex::Leaf).ellipsoid_res(v(x + 0.12 * (f * 2.1 + i as f32).sin(), y - 0.22 * f, *z), v(r, r * 1.05, 0.12), mix(hex(0x4c8f34), hex(0x86bb4a), f / 5.0), 9, 6);
        }
    }
}

/// Las dos torres del Primer Muro, una entera y otra medio caída, con columnas y sillares
/// por el suelo: esto sigue en pie cuando el muro se rompe.
pub fn wall_towers() -> Geo {
    let mut g = Geo::new();
    for (s, floors) in [(-1.0f32, 9), (1.0, 6)] {
        let c = v(s * 2.45, -1.6, 0.0);
        for f in 0..floors {
            let n = 9;
            for k in 0..n {
                let j = (k * 7 + f * 5) % 11;
                // Las últimas hiladas están desmoronadas.
                if f + 2 > floors && j < 5 || f + 1 == floors && j % 2 == 0 {
                    continue;
                }
                let a = (k as f32 + 0.5 * (f % 2) as f32) / n as f32 * TAU;
                let tone = mix(hex(0xbfae8c), hex(0xe6d8bc), j as f32 / 10.0);
                let r = 0.78 - 0.012 * f as f32;
                g.tex(Tex::Rock).stone(c + v(a.sin() * r, 0.3 + 0.6 * f as f32, a.cos() * r), Quat::from_rotation_y(a), v(0.29, 0.292, 0.2 + 0.012 * (j % 4) as f32), 0.06, tone);
            }
        }
        g.tex(Tex::Rock).cylinder(c, 0.68, 0.6 * (floors as f32 - 1.6), 0.05, hex(0x86785f));
        ivy(&mut g, &[(s * 2.45 + 0.2, 1.2 + 0.2 * floors as f32, 0.86), (s * 2.45 - 0.35, 0.9, 0.84)]);
        ivy(&mut g, &[(s * 2.45, 1.8, -0.86)]);
    }
    g
}

/// Cascote para la muralla rota y la erupción.
pub fn chunk() -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Masonry).rounded_box(Vec3::ZERO, v(0.2, 0.14, 0.16), 0.04, hex(0xd9cdbb));
    g
}

/// Templo redondo de la cima, de sillares dorados: dos terrazas, escalinata al frente,
/// pilastras con nichos en sombra y un tambor bajo la cúpula, que va aparte.
pub fn temple() -> Geo {
    let mut g = Geo::new();
    let c = hex(0xead0a0);
    let trim = hex(0xf7e4bd);
    let shade = hex(0x54432f);
    g.tex(Tex::Masonry);
    g.lathe(Vec3::NEG_Y * 0.6, &[(4.35, 0.0), (4.25, 1.3), (4.42, 1.36), (4.42, 1.58), (0.0, 1.58)], 48, c);
    g.lathe(Vec3::Y * 0.98, &[(3.3, 0.0), (3.2, 1.75), (3.5, 1.85), (3.5, 2.12), (3.3, 2.2), (0.0, 2.2)], 48, c);
    g.lathe(Vec3::Y * 3.15, &[(2.75, 0.0), (2.7, 0.62), (2.9, 0.7), (2.9, 0.9), (0.0, 0.9)], 48, c);
    // Escalinata.
    for i in 0..5 {
        let f = i as f32;
        g.stone(v(0.0, 0.1 + 0.2 * f - 0.35, 4.9 - 0.26 * f), Quat::IDENTITY, v(1.05, 0.38, 0.3), 0.03, lighten(c, 0.12));
    }
    for s in [-1.0, 1.0] {
        g.stone(v(s * 1.28, 0.25, 4.55), Quat::IDENTITY, v(0.2, 0.75, 0.75), 0.05, trim);
        g.lathe(v(s * 1.28, 1.0, 5.0), &[(0.2, 0.0), (0.12, 0.14), (0.26, 0.42), (0.2, 0.46), (0.0, 0.4)], 14, trim);
    }
    // Pilastras, nichos y sillares sueltos en la cornisa.
    for i in 0..16 {
        let a = (i as f32 + 0.5) / 16.0 * TAU;
        let (q, d) = (Quat::from_rotation_y(a), v(a.sin(), 0.0, a.cos()));
        g.tex(Tex::Rock).stone(d * 3.3 + Vec3::Y * 1.95, q, v(0.17, 0.92, 0.16), 0.05, trim);
        g.stone(d * 4.38 + Vec3::Y * 1.1, q, v(0.3, 0.14, 0.16), 0.05, trim);
        let b = i as f32 / 16.0 * TAU;
        if i > 0 {
            let (q, d) = (Quat::from_rotation_y(b), v(b.sin(), 0.0, b.cos()));
            g.tex(Tex::Plain).stone(d * 3.24 + Vec3::Y * 1.85, q, v(0.26, 0.55, 0.05), 0.04, shade);
            g.tex(Tex::Plain).stone(d * 2.72 + Vec3::Y * 3.5, q, v(0.18, 0.2, 0.05), 0.04, shade);
        }
    }
    // Puerta con dintel, en sombra y con el tesoro a la entrada.
    g.tex(Tex::Plain).stone(v(0.0, 1.85, 3.22), Quat::IDENTITY, v(0.62, 0.88, 0.1), 0.04, shade);
    g.tex(Tex::Rock).stone(v(0.0, 2.82, 3.4), Quat::IDENTITY, v(0.95, 0.16, 0.24), 0.05, trim);
    ivy(&mut g, &[(-2.6, 0.95, 3.4), (2.9, 0.95, 3.15)]);
    g
}

/// Cúpula por gajos, remate y adornos del templo, en oro.
pub fn temple_gold() -> Geo {
    let mut g = Geo::new();
    let c = hex(0xffc22e);
    let dome: Vec<(f32, f32)> = (0..=12).map(|i| { let a = i as f32 / 12.0 * PI / 2.0; (2.62 * a.cos().max(0.05), 2.0 * a.sin()) }).collect();
    g.lathe(Vec3::Y * 4.02, &dome, 48, c);
    for i in 0..16 {
        let a = i as f32 / 16.0 * TAU;
        let rib: Vec<Vec3> = (0..=8).map(|k| { let b = k as f32 / 8.0 * PI / 2.0; v(a.cos() * 2.64 * b.cos(), 4.02 + 2.02 * b.sin(), a.sin() * 2.64 * b.cos()) }).collect();
        g.tube(&rib, 0.06, hex(0xffe08a));
    }
    for (r, y) in [(2.7, 4.06), (2.22, 5.1), (1.35, 5.76)] {
        g.torus(Vec3::Y * y, r, 0.075, hex(0xffe08a));
    }
    g.lathe(Vec3::Y * 5.95, &[(0.62, 0.0), (0.5, 0.12), (0.34, 0.2), (0.34, 0.6), (0.5, 0.68), (0.2, 0.95), (0.05, 1.15), (0.03, 1.4)], 20, c);
    g.prism(&star_outline(5, 0.5, 0.22), 0.16, Transform::from_xyz(0.0, 7.7, 0.0), hex(0xffe08a));
    // Sol sobre la puerta.
    g.prism(&star_outline(12, 0.42, 0.28), 0.1, Transform::from_xyz(0.0, 3.55, 2.85), hex(0xffe08a));
    g
}

/// Pasarela flotante de barriles, a lo largo de Z y de `long` de punta a punta. Se pisa a
/// la altura 0.
pub fn barrel_raft(long: f32) -> Geo {
    let mut g = Geo::new();
    let n = 5;
    for i in 0..n {
        let k = i as f32;
        let z = (k / (n - 1) as f32 - 0.5) * (long - 0.9);
        for s in [-1.0, 1.0] {
            // Tumbados de lado a lado, con las tapas hacia fuera.
            let q = Quat::from_rotation_y(0.1 * (k * 2.1 + s).sin()) * Quat::from_rotation_z(-s * PI / 2.0) * Quat::from_rotation_y(k * 1.3 + s);
            let b = crate::props::barrel([hex(0xf0543c), hex(0x2f86e8), hex(0xffc62e)][(i + usize::from(s > 0.0)) % 3]);
            g.append(&b, Transform::from_xyz(s * 0.06, -0.47 + 0.04 * (k * 1.7 + s).sin(), z).with_rotation(q).with_scale(Vec3::splat(0.92)));
        }
    }
    deck(&mut g, long, hex(0xc48f58), hex(0xe6b87c));
    ropes(&mut g, long, hex(0xe8432e));
    g
}

/// Lo mismo con cajas de madera.
pub fn crate_raft(long: f32) -> Geo {
    let mut g = Geo::new();
    let n = 5;
    for i in 0..n {
        let k = i as f32;
        let z = (k / (n - 1) as f32 - 0.5) * (long - 0.9);
        for s in [-1.0, 1.0] {
            let q = Quat::from_rotation_y(0.12 * (k * 1.9 + s).sin()) * Quat::from_rotation_z(0.04 * (k * 2.3 + s).cos());
            let mut b = Geo::new();
            b.tex(Tex::Wood).rounded_box(Vec3::ZERO, v(0.44, 0.4, 0.42), 0.03, mix(hex(0xd9a566), hex(0xbd8748), 0.5 + 0.5 * (k * 1.7 + s * 2.0).sin()));
            // Marco y aspa en la tapa y en los costados que se ven.
            for (turn, r) in [(Quat::IDENTITY, 0.42), (Quat::from_rotation_z(-s * PI / 2.0), 0.46), (Quat::from_rotation_x(PI / 2.0), 0.43)] {
                for (x, z, a, c) in [(-0.38, 0.0, 0.06, 0.42), (0.38, 0.0, 0.06, 0.42), (0.0, -0.36, 0.44, 0.06), (0.0, 0.36, 0.44, 0.06)] {
                    b.block_q(turn * v(x, r, z), turn, v(a, 0.035, c), hex(0x9a6433));
                }
                b.block_q(turn * v(0.0, r - 0.005, 0.0), turn * Quat::from_rotation_y(PI / 4.0), v(0.055, 0.03, 0.5), hex(0xb0763f));
            }
            g.append(&b, Transform::from_xyz(s * 0.5, -0.5 + 0.04 * (k * 1.3 + s).cos(), z).with_rotation(q));
        }
    }
    deck(&mut g, long, hex(0xa9774a), hex(0xcf9d66));
    ropes(&mut g, long, hex(0x2f86e8));
    g
}

/// Tablones por los que se pisa, algo torcidos y con sus clavos.
fn deck(g: &mut Geo, long: f32, a: Color, b: Color) {
    let n = (long / 0.36) as usize;
    for i in 0..=n {
        let k = i as f32;
        let z = (k / n as f32 - 0.5) * (long + 0.3);
        let q = Quat::from_rotation_y(0.05 * (k * 2.9).sin());
        let w = 0.62 + 0.05 * (k * 1.7).sin();
        g.tex(Tex::Wood).rounded_box_q(v(0.03 * (k * 4.1).sin(), -0.04, z), q, v(w, 0.045, 0.15), 0.025, mix(a, b, 0.5 + 0.5 * (k * 2.3).sin()));
        for s in [-1.0, 1.0] {
            g.tex(Tex::Plain).block(v(s * (w - 0.1), 0.006, z), v(0.022, 0.012, 0.022), hex(0x59606e));
        }
    }
}

/// Largueros atados, postes en las puntas y banderines de colores a los lados.
fn ropes(g: &mut Geo, long: f32, flag: Color) {
    let end = (long + 0.7) / 2.0;
    for s in [-1.0, 1.0] {
        g.tex(Tex::Bark).capsule(v(s * 0.72, -0.1, -end), v(s * 0.72, -0.1, end), 0.075, 0.07, hex(0x9a6c42));
        for z in [-0.36, 0.0, 0.36] {
            g.tex(Tex::Cloth).capsule(v(s * 0.72, -0.1, z * long - 0.07), v(s * 0.72, -0.1, z * long + 0.07), 0.1, 0.1, hex(0xe8cf9c));
        }
        for z in [-end, end] {
            g.tex(Tex::Bark).capsule(v(s * 0.95, -1.4, z), v(s * 0.95, 0.75, z), 0.1, 0.08, hex(0xa87a4e));
            g.tex(Tex::Cloth).capsule(v(s * 0.95, 0.5, z), v(s * 0.95, 0.62, z), 0.12, 0.12, hex(0xe8cf9c));
        }
        let hang = |t: f32| v(s * 0.95, 0.56 - 0.34 * (t * PI).sin(), (t - 0.5) * 2.0 * end);
        g.tex(Tex::Cloth).tube(&(0..=14).map(|i| hang(i as f32 / 14.0)).collect::<Vec<_>>(), 0.03, hex(0xe8cf9c));
        for i in 1..8 {
            let p = hang(i as f32 / 8.0);
            let c = if i % 2 == 0 { flag } else { hex(0xfff4dc) };
            let peak = [Vec2::new(-0.1, 0.0), Vec2::new(0.0, -0.22), Vec2::new(0.1, 0.0)];
            g.tex(Tex::Cloth).prism(&peak, 0.02, Transform::from_translation(p).with_rotation(Quat::from_rotation_y(PI / 2.0)), c);
        }
    }
}

/// Cartel de madera con un barril (0) o una caja (1) pintados.
pub fn raft_sign(which: usize) -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Bark).capsule(v(0.0, -0.6, 0.0), v(0.0, 1.2, 0.0), 0.07, 0.06, hex(0x9a6c42));
    g.tex(Tex::Wood).rounded_box(v(0.0, 1.35, 0.03), v(0.48, 0.34, 0.05), 0.05, hex(0xd9a869));
    if which == 0 {
        g.tex(Tex::Plain).ellipsoid_res(v(0.0, 1.35, 0.09), v(0.19, 0.24, 0.03), hex(0x8a4b22), 16, 8);
        for y in [1.24, 1.46] {
            g.rounded_box(v(0.0, y, 0.115), v(0.18, 0.022, 0.012), 0.008, hex(0x39415a));
        }
    } else {
        g.tex(Tex::Plain).rounded_box(v(0.0, 1.35, 0.09), v(0.21, 0.21, 0.02), 0.02, hex(0x8a4b22));
        for a in [PI / 4.0, -PI / 4.0] {
            g.rounded_box_q(v(0.0, 1.35, 0.115), Quat::from_rotation_z(a), v(0.25, 0.026, 0.01), 0.008, hex(0xf3d9a8));
        }
    }
    g
}

/// Cabeza colosal de la Boca del Dragón, tallada en la roca y mirando a +Z. La mandíbula y
/// el fuego de la garganta van aparte.
pub fn gate_head() -> Geo {
    let mut g = Geo::new();
    let c = hex(0xe2d6c6);
    let dark = darken(c, 0.16);
    g.tex(Tex::Rock);
    // Cuello que sale del monte, con sus placas.
    g.tube_tapered(&[v(0.0, -0.8, -2.8), v(0.0, 0.9, -2.5), v(0.0, 2.1, -1.6), v(0.0, 2.7, -0.6)], |t| 1.5 - 0.15 * t, c);
    for i in 0..6 {
        let t = i as f32 / 5.0;
        g.cone(v(0.0, 1.5 + 2.4 * t, -3.5 + 2.7 * t), 0.4, 0.95, dark);
    }
    // Cráneo, hocico y pómulos.
    g.ellipsoid(v(0.0, 2.75, -0.35), v(1.55, 1.15, 1.45), c);
    g.rounded_box(v(0.0, 2.55, 1.15), v(1.02, 0.52, 1.15), 0.4, c);
    g.rounded_box(v(0.0, 2.95, 0.7), v(0.42, 0.34, 1.35), 0.26, lighten(c, 0.07));
    for s in [-1.0, 1.0] {
        g.ellipsoid(v(s * 1.05, 2.25, 0.25), v(0.62, 0.6, 0.85), c);
        g.ball(v(s * 0.48, 2.98, 2.12), 0.2, c);
        g.ellipsoid_res(v(s * 0.5, 2.98, 2.3), v(0.08, 0.055, 0.04), hex(0x2a1c1c), 12, 8);
        // Cejas de roca, cuernos y púas de la mandíbula.
        g.rounded_box_q(v(s * 0.86, 3.5, 0.82), Quat::from_rotation_z(s * 0.42) * Quat::from_rotation_y(-s * 0.3), v(0.62, 0.17, 0.42), 0.12, dark);
        g.tex(Tex::Plain).tube_tapered(&[v(s * 0.95, 3.4, -0.5), v(s * 1.6, 4.3, -1.1), v(s * 1.75, 5.2, -1.9), v(s * 1.45, 5.9, -2.8)], |t| 0.42 * (1.0 - 0.88 * t), hex(0xeadcc2));
        g.tube_tapered(&[v(s * 1.45, 2.4, -0.3), v(s * 2.2, 2.5, -0.9), v(s * 2.6, 2.9, -1.6)], |t| 0.26 * (1.0 - 0.85 * t), hex(0xeadcc2));
        g.tex(Tex::Rock);
        for k in 0..5 {
            let z = 0.35 + k as f32 * 0.42;
            let long = if k == 4 { 0.72 } else { 0.42 };
            g.tex(Tex::Plain).lathe(v(s * (0.84 - 0.05 * k as f32), 2.2, z), &[(0.15, 0.0), (0.0, -long)], 10, hex(0xfffaf0)).tex(Tex::Rock);
        }
    }
    for k in -1..=1 {
        g.tex(Tex::Plain).lathe(v(k as f32 * 0.36, 2.2, 2.16), &[(0.13, 0.0), (0.0, -0.46)], 10, hex(0xfffaf0)).tex(Tex::Rock);
    }
    // Peñasco del que nace, con musgo.
    for (x, y, z, r) in [(-1.3, 0.1, -2.2, 0.75), (1.7, 0.1, -2.2, 1.1), (-1.4, -0.1, -0.6, 0.6), (1.6, -0.3, -0.5, 0.9), (0.3, 0.2, -3.2, 0.8)] {
        g.append(&crate::props::rock(darken(c, 0.05), r * 3.0), Transform::from_xyz(x, y, z).with_scale(Vec3::splat(r * 1.5)));
    }
    // Escamas por el lomo del hocico y cresta de púas tras los cuernos.
    for k in 0..5 {
        let f = k as f32;
        g.tex(Tex::Rock).cone(v(0.0, 3.2 - 0.02 * f, 1.75 - 0.42 * f), 0.17 + 0.03 * f, 0.34 + 0.12 * f, dark);
    }
    for s in [-1.0, 1.0] {
        for k in 0..4 {
            let f = k as f32;
            g.cone(v(s * (1.15 + 0.16 * f), 2.95 - 0.4 * f, -0.75 - 0.15 * f), 0.3, 0.95 - 0.12 * f, dark);
        }
    }
    for (x, y, z) in [(0.6, 3.75, -0.7), (-0.9, 3.5, -0.9), (-0.3, 3.86, -0.2)] {
        g.tex(Tex::Leaf).ellipsoid_res(v(x, y, z), v(0.42, 0.13, 0.34), hex(0x7da653), 14, 8);
    }
    g
}

/// Mandíbula: gira por su bisagra al abrir la boca.
pub fn gate_jaw() -> Geo {
    let mut g = Geo::new();
    let c = hex(0xd6c9b8);
    g.tex(Tex::Rock).rounded_box(v(0.0, -0.28, 1.2), v(0.86, 0.24, 1.2), 0.2, c);
    g.tex(Tex::Velvet).rounded_box(v(0.0, -0.02, 1.1), v(0.42, 0.07, 0.95), 0.06, hex(0xc4373a));
    for s in [-1.0, 1.0] {
        g.tex(Tex::Rock).ellipsoid(v(s * 0.86, -0.1, 0.1), v(0.3, 0.42, 0.42), c);
        for k in 0..4 {
            g.tex(Tex::Plain).cone(v(s * 0.68, -0.06, 0.65 + k as f32 * 0.45), 0.12, 0.36, hex(0xfffaf0));
        }
    }
    g
}

/// Ojos y garganta encendidos de la Boca del Dragón.
pub fn gate_glow() -> Geo {
    let mut g = Geo::new();
    g.ellipsoid_res(v(0.0, 1.95, 0.35), v(0.72, 0.4, 0.9), hex(0xff7a1a), 18, 12);
    for s in [-1.0, 1.0] {
        g.ellipsoid_res(v(s * 0.9, 3.12, 1.02), v(0.33, 0.24, 0.3), hex(0xffc62e), 16, 10);
        g.ellipsoid_res(v(s * 0.97, 3.12, 1.3), v(0.06, 0.2, 0.05), hex(0x501000), 10, 8);
    }
    g
}

/// Bola de roca con vetas al rojo que rueda cuesta abajo.
pub fn boulder() -> Geo {
    let mut g = Geo::new();
    g.append(&crate::props::rock(hex(0x9a8078), 4.0), Transform::from_xyz(0.0, -0.62, 0.0).with_scale(Vec3::new(1.55, 1.7, 1.55)));
    g.tex(Tex::Basalt).sphere(Vec3::ZERO, 0.94, hex(0x9a8078));
    g.tex(Tex::Lamp);
    for k in 0..5 {
        let q = Quat::from_euler(EulerRot::XYZ, k as f32 * 1.3, k as f32 * 2.1, k as f32 * 0.7);
        let crack: Vec<Vec3> = (0..=14).map(|i| { let a = i as f32 / 14.0 * 3.6; q * (v(a.cos(), 0.16 * (a * 6.0).sin(), a.sin()) * 0.99) }).collect();
        g.tube_tapered(&crack, |t| 0.05 * (t * PI).sin() + 0.012, hex(0xff8a1f));
    }
    g
}

/// Restos de un templo: columnas partidas, un arco y sillares por el suelo.
pub fn ruin(seed: usize) -> Geo {
    let mut g = Geo::new();
    let c = [hex(0xe6dcc6), hex(0xdccfb6), hex(0xefe6d4)][seed % 3];
    let column = |g: &mut Geo, x: f32, z: f32, h: f32| {
        g.tex(Tex::Rock).rounded_box(v(x, 0.1, z), v(0.42, 0.14, 0.42), 0.04, c);
        g.lathe(v(x, 0.2, z), &[(0.32, 0.0), (0.28, 0.12), (0.26, h * 0.5), (0.24, h), (0.12, h + 0.08), (0.0, h + 0.02)], 14, c);
    };
    match seed % 4 {
        0 => {
            column(&mut g, -0.95, 0.0, 2.3);
            column(&mut g, 0.95, 0.0, 2.3);
            g.tex(Tex::Masonry).rounded_box(v(0.0, 2.72, 0.0), v(1.45, 0.2, 0.42), 0.05, c);
            g.prism(&[Vec2::new(-1.4, 0.0), Vec2::new(1.4, 0.0), Vec2::new(0.35, 0.62), Vec2::new(-0.2, 0.52)], 0.6, Transform::from_xyz(0.0, 2.92, 0.0), lighten(c, 0.1));
        }
        1 => {
            column(&mut g, 0.0, 0.0, 1.5);
            g.tex(Tex::Rock).capsule(v(0.7, 0.24, 0.5), v(2.0, 0.24, 0.2), 0.25, 0.25, c);
        }
        2 => {
            column(&mut g, -0.6, 0.1, 2.0);
            column(&mut g, 0.6, -0.1, 0.8);
        }
        _ => {
            for (i, (x, y, z)) in [(0.0, 0.2, 0.0), (0.75, 0.2, 0.25), (0.35, 0.6, 0.1), (-0.8, 0.18, 0.4)].into_iter().enumerate() {
                g.tex(Tex::Masonry).rounded_box_q(v(x, y, z), Quat::from_rotation_y(i as f32 * 0.7), v(0.34, 0.2, 0.26), 0.05, c);
            }
        }
    }
    for i in 0..3 {
        g.tex(Tex::Leaf).ellipsoid_res(v((i as f32 * 2.1).sin() * 0.9, 0.12, 0.4 + 0.2 * i as f32), v(0.28, 0.1, 0.2), hex(0x7da653), 10, 6);
    }
    g
}

/// Farolillo de papel en un poste, para señalar el camino.
pub fn lantern(c: Color) -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Bark).capsule(v(0.0, -0.2, 0.0), v(0.0, 1.5, 0.0), 0.06, 0.05, hex(0x8a5a34));
    g.capsule(v(0.0, 1.45, 0.0), v(0.34, 1.52, 0.0), 0.04, 0.035, hex(0x8a5a34));
    g.tex(Tex::Lamp).lathe(v(0.34, 0.98, 0.0), &[(0.07, 0.0), (0.18, 0.08), (0.22, 0.2), (0.18, 0.34), (0.07, 0.42), (0.0, 0.42)], 14, c);
    g.tex(Tex::Wood).cylinder(v(0.34, 0.96, 0.0), 0.09, 0.03, 0.01, hex(0x5a3a22)).cylinder(v(0.34, 1.42, 0.0), 0.09, 0.03, 0.01, hex(0x5a3a22));
    g
}

const STONE: Color = hex(0xb9b6b0);

/// Dragón Guardián de piedra, sentado y mirando a +Z. La cabeza va aparte.
pub fn dragon() -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Masonry).rounded_box(v(0.0, 0.05, 0.0), v(1.05, 0.25, 0.95), 0.06, hex(0xe6d8bf));
    g.tex(Tex::Rock);
    // Cuerpo erguido con el pecho marcado.
    g.tube_tapered(&[v(0.0, 0.55, -0.35), v(0.0, 1.0, -0.2), v(0.0, 1.55, 0.02), v(0.0, 2.0, 0.12), v(0.0, 2.45, 0.02)], |t| 0.55 - 0.34 * t, STONE);
    for i in 0..5 {
        let t = i as f32 / 4.0;
        g.ellipsoid_res(v(0.0, 0.85 + t * 1.1, 0.23 + 0.1 * t), v(0.34 - 0.13 * t, 0.15, 0.2), lighten(STONE, 0.28), 16, 8);
    }
    for s in [-1.0, 1.0] {
        // Patas traseras, delanteras y garras.
        g.ellipsoid(v(s * 0.48, 0.62, -0.2), v(0.3, 0.42, 0.46), STONE);
        g.capsule(v(s * 0.3, 1.45, 0.12), v(s * 0.36, 0.85, 0.52), 0.17, 0.12, STONE).capsule(v(s * 0.36, 0.85, 0.52), v(s * 0.34, 0.38, 0.56), 0.12, 0.12, STONE);
        for k in -1..=1 {
            let x = s * 0.34 + k as f32 * 0.1;
            g.cone(v(x, 0.3, 0.64), 0.055, 0.2, lighten(STONE, 0.4)).ellipsoid_res(v(s * 0.5 + k as f32 * 0.11, 0.35, 0.25), v(0.07, 0.07, 0.15), lighten(STONE, 0.2), 10, 6);
        }
        // Alas plegadas en alto, con tres varillas.
        let root = v(s * 0.3, 1.75, -0.22);
        let tip = v(s * 1.25, 3.0, -0.6);
        g.capsule(root, tip, 0.1, 0.06, STONE);
        let ends = [v(s * 1.75, 1.75, -0.7), v(s * 1.3, 1.25, -0.7), v(s * 0.75, 1.05, -0.62)];
        for e in ends {
            g.capsule(tip, e, 0.05, 0.03, STONE);
        }
        let pts = [root, ends[2], ends[1], ends[0]];
        for w in pts.windows(2) {
            for flip in [0.03, -0.03] {
                let (a, b) = if (flip > 0.0) == (s > 0.0) { (w[0], w[1]) } else { (w[1], w[0]) };
                let mid = tip.lerp((a + b) / 2.0, 0.93);
                g.fan(tip + Vec3::Z * flip, &[a + Vec3::Z * flip, mid + Vec3::Z * flip, b + Vec3::Z * flip], |_| Vec3::Z * flip.signum(), darken(STONE, 0.18));
            }
        }
    }
    // Cola enroscada en la base y placas del lomo.
    let tail: Vec<Vec3> = (0..=12).map(|i| { let a = -PI / 2.0 - i as f32 / 12.0 * 3.4; v(a.cos() * 0.92, 0.42, a.sin() * 0.85) }).collect();
    g.tube_tapered(&tail, |t| 0.2 * (1.0 - 0.75 * t), STONE);
    for i in 0..6 {
        let t = i as f32 / 5.0;
        g.cone(v(0.0, 1.0 + 1.3 * t, -0.62 + 0.5 * t), 0.12, 0.32, darken(STONE, 0.12));
    }
    g
}

pub fn dragon_head() -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Rock).ellipsoid(v(0.0, 0.1, 0.05), v(0.33, 0.29, 0.36), STONE);
    g.rounded_box(v(0.0, 0.06, 0.42), v(0.21, 0.13, 0.3), 0.1, STONE);
    g.rounded_box_q(v(0.0, -0.14, 0.36), Quat::from_rotation_x(0.18), v(0.18, 0.06, 0.28), 0.05, darken(STONE, 0.1));
    for s in [-1.0, 1.0] {
        g.tube_tapered(&[v(s * 0.2, 0.3, -0.05), v(s * 0.34, 0.5, -0.25), v(s * 0.36, 0.72, -0.5)], |t| 0.09 * (1.0 - 0.85 * t), lighten(STONE, 0.35));
        g.rounded_box_q(v(s * 0.17, 0.27, 0.26), Quat::from_rotation_z(s * 0.35), v(0.13, 0.04, 0.12), 0.03, darken(STONE, 0.15));
        g.ball(v(s * 0.1, 0.17, 0.69), 0.05, STONE);
        g.cone(v(s * 0.33, 0.05, -0.1), 0.1, 0.25, STONE);
        for k in 0..4 {
            let z = 0.28 + k as f32 * 0.12;
            g.lathe(v(s * 0.17, -0.16, z), &[(0.0, 0.0), (0.035, 0.12)], 8, Color::WHITE);
        }
    }
    g
}

/// Ojos encendidos del Guardián.
pub fn dragon_eyes() -> Geo {
    let mut g = Geo::new();
    for s in [-1.0, 1.0] {
        g.ellipsoid_res(v(s * 0.2, 0.18, 0.31), v(0.06, 0.05, 0.05), hex(0xffc21a), 12, 8);
        g.ellipsoid_res(v(s * 0.21, 0.18, 0.355), v(0.016, 0.04, 0.012), hex(0x501000), 8, 6);
    }
    g
}

/// Estatua mágica junto a su casilla: la azul sonríe y la roja da miedo.
/// Tótem de piedra. Los brazos y las manos van aparte, porque los mueve `stunts`.
pub fn idol(good: bool) -> Geo {
    let mut g = Geo::new();
    let c = idol_color(good);
    g.tex(Tex::Masonry).rounded_box(v(0.0, 0.05, 0.0), v(0.52, 0.2, 0.46), 0.06, hex(0xd8cdbb));
    g.tex(Tex::Rock).rounded_box(v(0.0, 1.0, 0.0), v(0.42, 0.82, 0.34), 0.2, c);
    g.rounded_box(v(0.0, 1.36, 0.3), v(0.4, 0.09, 0.12), 0.06, darken(c, 0.15));
    g.rounded_box(v(0.0, 1.05, 0.36), v(0.09, 0.26, 0.1), 0.06, lighten(c, 0.1));
    for s in [-1.0, 1.0] {
        g.ball(v(s * 0.46, 1.32, 0.0), 0.2, darken(c, 0.1));
        if good {
            g.cone(v(s * 0.2, 1.75, 0.0), 0.12, 0.42, hex(0xffd23a));
        } else {
            g.tube_tapered(&[v(s * 0.28, 1.7, 0.0), v(s * 0.5, 1.95, 0.0), v(s * 0.5, 2.3, 0.05)], |t| 0.11 * (1.0 - 0.8 * t), hex(0xf2dcc0));
        }
        g.tex(Tex::Plain).ball(v(s * 0.2, 1.2, 0.32), 0.085, if good { Color::WHITE } else { hex(0xffe14a) }).ball(v(s * 0.2, 1.2, 0.385), 0.04, hex(0x201028)).tex(Tex::Rock);
    }
    let mouth: Vec<Vec3> = (0..=8).map(|i| { let x = i as f32 / 4.0 - 1.0; v(x * 0.2, 0.62 + if good { 0.12 } else { -0.1 } * x * x, 0.36) }).collect();
    g.tex(Tex::Plain).tube(&mouth, 0.035, hex(0x201028));
    g
}

/// Paredes de la gruta: un anfiteatro de basalto con estalagmitas y un arco.
pub fn cavern() -> Geo {
    let mut g = Geo::new();
    let c = hex(0xb7a6ac);
    let spike = |g: &mut Geo, at: Vec3, r: f32, h: f32, lean: Vec2, k: f32| {
        g.tex(Tex::Basalt).surface(
            9,
            6,
            true,
            |u, t| {
                let a = -u * TAU;
                let w = r * (1.0 - t).powf(0.75) * (1.0 + 0.22 * (a * 3.0 + k).sin() + 0.1 * (t * 9.0 + k).sin());
                at + v(a.cos() * w + lean.x * t * t, h * t, a.sin() * w + lean.y * t * t)
            },
            |p, _| mix(darken(c, 0.35), c, ((p.y - at.y) / h).clamp(0.0, 1.0)),
        );
    };
    for i in 0..17 {
        let k = i as f32;
        // De un lado al otro por detrás, dejando libre el frente.
        let a = PI + (k / 16.0) * PI;
        let (r, h) = (1.35 + 0.4 * (k * 2.1).sin(), 3.6 + 1.7 * (k * 1.7).sin() + 1.4 * (k / 16.0 * PI).sin());
        let at = v(a.cos() * (9.5 + 0.5 * (k * 3.3).cos()), -0.8, a.sin() * 8.7 + 0.4);
        spike(&mut g, at, r, h, Vec2::new(-a.cos(), -a.sin()) * 1.3, k);
    }
    for (i, (x, z)) in [(-2.9, 4.4), (3.1, 4.2), (-8.4, 2.6), (8.3, 2.4), (-7.6, 5.0), (7.4, 5.2), (0.6, -7.2)].into_iter().enumerate() {
        spike(&mut g, v(x, -0.3, z), 0.42 + 0.1 * (i % 3) as f32, 1.0 + 0.35 * (i % 4) as f32, Vec2::ZERO, i as f32 * 2.0);
    }
    // Arco de roca sobre el lago.
    let arch: Vec<Vec3> = (0..=16).map(|i| { let a = i as f32 / 16.0 * PI; v(a.cos() * 9.2, a.sin() * 6.6 - 0.6, -4.6 + 0.7 * (a * 3.0).sin()) }).collect();
    g.tex(Tex::Basalt).tube_tapered(&arch, |t| 1.05 + 0.3 * (t * 17.0).sin() * (t * PI).sin(), c);
    for i in 0..9 {
        let a = (0.2 + 0.075 * i as f32) * PI;
        let top = v(a.cos() * 9.2, a.sin() * 6.6 - 1.2, -4.6);
        let h = 0.9 + 0.7 * (i as f32 * 2.3).sin().abs();
        g.surface(8, 4, true, |u, t| { let b = u * TAU; let w = 0.3 * (1.0 - t); top + v(b.cos() * w, -h * t, b.sin() * w) }, |_, _| c);
    }
    g
}

/// Puerta verde de la salida de emergencia.
pub fn escape_door() -> Geo {
    let mut g = Geo::new();
    let arch: Vec<Vec3> = [v(-0.62, 0.0, 0.0), v(-0.62, 1.1, 0.0)].into_iter().chain((1..12).map(|i| { let a = PI - i as f32 / 12.0 * PI; v(a.cos() * 0.62, 1.1 + a.sin() * 0.62, 0.0) })).chain([v(0.62, 1.1, 0.0), v(0.62, 0.0, 0.0)]).collect();
    g.tube(&arch, 0.1, hex(0x4dffa0));
    g
}

/// Tornado: capas de viento que se ensanchan hacia arriba.
pub fn tornado() -> Geo {
    let mut g = Geo::new();
    g.surface(
        36,
        40,
        true,
        |u, t| {
            let a = -u * TAU;
            let r = 0.16 + 1.25 * t.powf(1.5) + 0.07 * (t * 42.0 + a * 2.0).sin();
            v(a.cos() * r + 0.18 * (t * 7.0).sin(), t * 3.4, a.sin() * r + 0.18 * (t * 5.0).cos())
        },
        |p, _| {
            let a = p.z.atan2(p.x);
            mix(hex(0xb9a57c), hex(0xf7f2e4), 0.5 + 0.5 * (p.y * 7.0 + a * 2.0).sin())
        },
    );
    for i in 0..14 {
        let (a, t) = (i as f32 * 2.4, i as f32 / 14.0);
        let r = 0.45 + 1.35 * t.powf(1.5);
        g.tex(Tex::Leaf).ball(v(a.cos() * r, t * 3.3, a.sin() * r), 0.06 + 0.04 * (a * 2.0).sin().abs(), if i % 2 == 0 { hex(0x8a6a44) } else { hex(0x6fa844) });
    }
    g
}

pub fn ufo() -> Geo {
    let mut g = Geo::new();
    g.lathe(Vec3::ZERO, &[(0.35, -0.22), (0.95, -0.1), (1.25, 0.0), (0.95, 0.13), (0.5, 0.24)], 40, hex(0xc9c3e8));
    g.torus(Vec3::ZERO, 1.2, 0.06, hex(0x8a4ff0));
    for i in 0..10 {
        let a = i as f32 / 10.0 * TAU;
        g.ball(v(a.cos() * 1.0, -0.1, a.sin() * 1.0), 0.085, if i % 2 == 0 { hex(0xffe14a) } else { hex(0xff4f8d) });
    }
    // Marciano al volante.
    g.ellipsoid_res(v(0.0, 0.42, 0.0), v(0.2, 0.24, 0.19), hex(0x7be05a), 16, 10);
    for s in [-1.0, 1.0] {
        g.ellipsoid_res(v(s * 0.09, 0.45, 0.15), v(0.055, 0.075, 0.05), hex(0x1c1030), 10, 8);
        g.capsule(v(s * 0.07, 0.62, 0.0), v(s * 0.13, 0.78, 0.0), 0.015, 0.015, hex(0x7be05a)).ball(v(s * 0.13, 0.79, 0.0), 0.035, hex(0xffe14a));
    }
    g
}

/// Cúpula de cristal y haz de luz del platillo.
pub fn ufo_light() -> Geo {
    let mut g = Geo::new();
    let dome: Vec<(f32, f32)> = (0..=8).map(|i| { let a = i as f32 / 8.0 * PI / 2.0; (0.52 * a.cos(), 0.22 + 0.75 * a.sin()) }).collect();
    g.lathe(Vec3::ZERO, &dome, 28, hex(0xaef2ff));
    g.lathe(Vec3::NEG_Y * 3.4, &[(1.15, 0.0), (0.4, 3.25)], 36, hex(0xfff27a));
    g
}

/// Cuerpo de T-Rex mirando a +Z; las patas van aparte.
/// Dado del dinosaurio: sin números, con tres pterodáctilos (1 a 3) y tres T-Rex (4 a 6).
pub fn dino_die() -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Plain).rounded_box(Vec3::ZERO, Vec3::splat(0.5), 0.14, hex(0x2f9e3f));
    for v in 1..=6u8 {
        let q = props::die_face(v).inverse();
        let lucky = i32::from(v) <= super::rules::PTERO;
        let plate = if lucky { hex(0xd6f0ff) } else { hex(0xfff0c9) };
        g.append(Geo::new().tex(Tex::Plain).ellipsoid_res(Vec3::ZERO, Vec3::new(0.405, 0.405, 0.022), plate, 28, 8), Transform::from_translation(q * (Vec3::Z * 0.495)).with_rotation(q));
        g.append(&if lucky { ptero_badge() } else { trex_badge() }, Transform::from_translation(q * (Vec3::Z * 0.52)).with_rotation(q).with_scale(Vec3::new(0.4, 0.4, 1.0)));
    }
    g
}

/// Pieza plana de un dibujo en relieve, a la altura `z`.
fn cutout(g: &mut Geo, pts: &[(f32, f32)], z: f32, c: Color) {
    let pts: Vec<Vec2> = pts.iter().map(|p| Vec2::new(p.0, p.1)).collect();
    g.prism(&pts, 0.022, Transform::from_xyz(0.0, 0.0, z), c);
}

/// Pterodáctilo con las alas abiertas, visto desde abajo.
fn ptero_badge() -> Geo {
    let (body, wing, beak) = (hex(0x1f5fae), hex(0x2f86e0), hex(0xff9a2e));
    let mut g = Geo::new();
    g.tex(Tex::Plain);
    for s in [-1.0, 1.0] {
        // Cada ala, en dos trozos convexos: el brazo y la punta.
        cutout(&mut g, &[(0.0, 0.24), (s * 0.42, 0.44), (s * 0.5, 0.02), (s * 0.24, -0.16), (0.0, -0.2)], 0.0, wing);
        cutout(&mut g, &[(s * 0.42, 0.44), (s * 0.9, 0.0), (s * 0.86, -0.1), (s * 0.5, 0.02)], 0.0, wing);
        cutout(&mut g, &[(s * 0.04, -0.3), (s * 0.14, -0.3), (s * 0.2, -0.66), (s * 0.1, -0.62)], 0.0, body);
    }
    cutout(&mut g, &[(-0.13, 0.26), (0.13, 0.26), (0.12, -0.2), (0.0, -0.46), (-0.12, -0.2)], 0.012, body);
    // La cabeza de perfil, con su cresta.
    cutout(&mut g, &[(-0.12, 0.24), (0.1, 0.24), (0.18, 0.5), (0.02, 0.62), (-0.1, 0.5)], 0.012, body);
    cutout(&mut g, &[(0.02, 0.62), (-0.1, 0.48), (-0.42, 0.74)], 0.012, beak);
    cutout(&mut g, &[(0.08, 0.6), (0.14, 0.42), (0.6, 0.5)], 0.012, beak);
    g.ellipsoid_res(v(0.05, 0.52, 0.026), v(0.035, 0.035, 0.01), Color::WHITE, 10, 6);
    g
}

/// Cabeza de T-Rex de perfil, con la boca abierta.
fn trex_badge() -> Geo {
    let (skin, dark) = (hex(0xe8542a), hex(0xb93a17));
    let mut g = Geo::new();
    g.tex(Tex::Plain);
    cutout(&mut g, &[(-0.62, -0.6), (-0.6, 0.14), (-0.42, 0.5), (-0.04, 0.6), (0.06, 0.04), (-0.08, -0.6)], 0.0, skin);
    cutout(&mut g, &[(-0.06, 0.59), (0.32, 0.46), (0.68, 0.36), (0.74, 0.08), (0.0, 0.02)], 0.0, skin);
    cutout(&mut g, &[(-0.12, -0.16), (0.56, -0.24), (0.55, -0.42), (0.04, -0.52), (-0.12, -0.6)], 0.0, skin);
    cutout(&mut g, &[(-0.62, -0.6), (-0.6, 0.1), (-0.42, -0.1), (-0.38, -0.6)], 0.012, dark);
    for i in 0..4 {
        let x = 0.2 + i as f32 * 0.135;
        cutout(&mut g, &[(x - 0.06, 0.05), (x + 0.06, 0.06), (x, -0.1)], 0.012, Color::WHITE);
    }
    for i in 0..3 {
        let x = 0.16 + i as f32 * 0.145;
        cutout(&mut g, &[(x - 0.05, -0.2), (x + 0.05, -0.215), (x, -0.08)], 0.012, Color::WHITE);
    }
    for (r, z, c) in [(0.12, 0.012, hex(0xfff1a0)), (0.055, 0.02, hex(0x231a2e))] {
        g.ellipsoid_res(v(-0.06, 0.33, z), v(r, r, 0.012), c, 14, 6);
    }
    g
}

fn idol_color(good: bool) -> Color {
    // La textura de roca lo oscurece bastante: se parte de un tono claro.
    if good { hex(0x9fe2ff) } else { hex(0xff7466) }
}

/// Tramo de brazo de un tótem, de 0 a 1 hacia arriba: se estira hasta donde haga falta.
pub fn idol_arm(good: bool) -> Geo {
    let mut g = Geo::new();
    let c = idol_color(good);
    g.tex(Tex::Rock).capsule(v(0.0, 0.06, 0.0), v(0.0, 0.94, 0.0), 0.14, 0.15, darken(c, 0.06));
    // Un anillo de piedra tallada en mitad del tramo.
    g.cylinder(v(0.0, 0.43, 0.0), 0.19, 0.14, 0.03, darken(c, 0.24));
    g.ball(Vec3::ZERO, 0.17, darken(c, 0.12));
    g
}

/// Manaza de tótem: la palma mira a −X y los dedos van hacia +Z y se cierran.
pub fn idol_hand(good: bool) -> Geo {
    let mut g = Geo::new();
    let c = idol_color(good);
    g.tex(Tex::Rock).rounded_box(v(0.05, 0.0, 0.02), v(0.13, 0.32, 0.27), 0.1, lighten(c, 0.08));
    g.cylinder_z(v(0.03, 0.0, -0.27), 0.19, 0.07, darken(c, 0.24));
    for k in [-1.0, 0.0, 1.0] {
        let y = k * 0.225;
        g.tube_tapered(&[v(0.06, y, 0.2), v(0.05, y, 0.42), v(-0.07, y * 0.94, 0.58), v(-0.25, y * 0.86, 0.6)], |t| 0.115 - 0.025 * t, lighten(c, 0.08));
        g.ball(v(-0.25, y * 0.86, 0.6), 0.09, lighten(c, 0.08));
        g.ball(v(0.17, y, 0.22), 0.07, darken(c, 0.1));
    }
    // El pulgar, por dentro.
    g.tube_tapered(&[v(-0.02, 0.0, -0.08), v(-0.2, 0.0, 0.02), v(-0.27, 0.0, 0.2)], |t| 0.115 - 0.02 * t, lighten(c, 0.08));
    g.ball(v(-0.27, 0.0, 0.2), 0.095, lighten(c, 0.08));
    g
}

/// Espiral del muelle, de 0 a 1 de alto: se comprime y se estira entera.
pub fn coil() -> Geo {
    let mut g = Geo::new();
    const TURNS: usize = 5;
    let n = TURNS * 16;
    let pts: Vec<Vec3> = (0..=n).map(|i| {
        let k = i as f32 / n as f32;
        let a = k * TURNS as f32 * TAU;
        v(a.cos() * 0.46, 0.04 + 0.92 * k, a.sin() * 0.46)
    }).collect();
    g.tex(Tex::Metal).tube(&pts, 0.062, hex(0xdfe7f2));
    g
}

/// Tapa del muelle, donde se pisa.
pub fn coil_cap() -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Wood).cylinder(v(0.0, -0.06, 0.0), 0.66, 0.11, 0.04, hex(0x2f86e0));
    g.tex(Tex::Plain).torus(v(0.0, 0.0, 0.0), 0.64, 0.05, hex(0xffd23a));
    g
}

/// Agujero que se abre en el suelo: un borde de losas rotas y, dentro, cada vez más negro.
pub fn pit() -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Plain);
    for (i, (r, c)) in [(0.93, hex(0x6b35a8)), (0.84, hex(0x3b1b63)), (0.72, hex(0x1b0b30)), (0.55, hex(0x09040f))].into_iter().enumerate() {
        g.disc(Vec3::Y * 0.004 * (i + 1) as f32, r, c);
    }
    g.tex(Tex::Rock);
    for i in 0..15 {
        let a = i as f32 / 15.0 * TAU;
        let r = 0.94 + 0.05 * (i as f32 * 2.3).sin();
        let size = 0.12 + 0.04 * (i as f32 * 1.7).cos();
        g.stone(v(a.cos() * r, 0.02, a.sin() * r), Quat::from_euler(EulerRot::YXZ, -a, 0.3 * (i as f32).sin(), 0.35), v(size * 0.8, 0.055, size), 0.03, hex(0x6d5f7c));
    }
    g
}

pub fn trex() -> Geo {
    let mut g = Geo::new();
    let c = hex(0x5cb04a);
    let belly = hex(0xf0e2a0);
    g.tex(Tex::Skin).tube_tapered(&[v(0.0, 1.35, -1.9), v(0.0, 1.2, -1.2), v(0.0, 1.15, -0.5), v(0.0, 1.35, 0.1), v(0.0, 1.8, 0.45)], |t| if t < 0.6 { 0.08 + 0.75 * t } else { 0.53 - 0.55 * (t - 0.6) }, c);
    g.ellipsoid(v(0.0, 1.15, 0.05), v(0.36, 0.42, 0.42), belly);
    g.ellipsoid(v(0.0, 2.1, 0.55), v(0.36, 0.34, 0.4), c);
    g.rounded_box(v(0.0, 2.1, 0.98), v(0.27, 0.17, 0.36), 0.12, c);
    g.rounded_box_q(v(0.0, 1.78, 0.88), Quat::from_rotation_x(0.35), v(0.23, 0.08, 0.36), 0.07, darken(c, 0.12));
    g.tex(Tex::Plain);
    for s in [-1.0, 1.0] {
        g.ball(v(s * 0.24, 2.3, 0.72), 0.1, Color::WHITE).ball(v(s * 0.27, 2.3, 0.79), 0.05, hex(0x2a1010));
        g.rounded_box_q(v(s * 0.22, 2.42, 0.72), Quat::from_rotation_z(s * 0.45), v(0.13, 0.035, 0.1), 0.03, darken(c, 0.3));
        for k in 0..5 {
            let z = 0.78 + k as f32 * 0.12;
            g.lathe(v(s * 0.2, 1.84, z), &[(0.0, 0.0), (0.045, 0.13)], 8, Color::WHITE);
        }
        g.tex(Tex::Skin).capsule(v(s * 0.3, 1.5, 0.45), v(s * 0.36, 1.32, 0.68), 0.075, 0.05, c).tex(Tex::Plain);
    }
    for i in 0..9 {
        let t = i as f32 / 8.0;
        g.cone(v(0.0, 1.62 + 0.25 * (t * PI).sin() * t + 0.7 * (t - 0.7).max(0.0), -1.2 + 1.55 * t), 0.08, 0.22, hex(0xff9a2e));
    }
    g
}

pub fn trex_leg() -> Geo {
    let mut g = Geo::new();
    let c = hex(0x54a344);
    g.tex(Tex::Skin).ellipsoid(v(0.0, -0.18, 0.0), v(0.2, 0.36, 0.27), c);
    g.capsule(v(0.0, -0.45, 0.02), v(0.0, -0.95, -0.08), 0.12, 0.09, c);
    g.rounded_box(v(0.0, -1.04, 0.08), v(0.15, 0.07, 0.24), 0.06, c);
    g
}

/// Cuerpo de pterodáctilo mirando a +Z; las alas van aparte.
pub fn ptero() -> Geo {
    let mut g = Geo::new();
    let c = hex(0xe0803a);
    g.tex(Tex::Skin).ellipsoid(v(0.0, 0.0, 0.0), v(0.24, 0.23, 0.55), c).ellipsoid(v(0.0, -0.07, 0.05), v(0.19, 0.19, 0.45), hex(0xffe3b8));
    g.capsule(v(0.0, 0.08, 0.45), v(0.0, 0.28, 0.75), 0.13, 0.12, c).ellipsoid(v(0.0, 0.32, 0.85), v(0.17, 0.16, 0.22), c);
    g.tube_tapered(&[v(0.0, 0.3, 1.0), v(0.0, 0.24, 1.55)], |t| 0.1 * (1.0 - 0.8 * t), hex(0xffc94a));
    g.tube_tapered(&[v(0.0, 0.4, 0.8), v(0.0, 0.62, 0.4)], |t| 0.1 * (1.0 - 0.8 * t), hex(0xc0392b));
    g.tex(Tex::Plain);
    for s in [-1.0, 1.0] {
        g.ball(v(s * 0.13, 0.38, 0.95), 0.055, Color::WHITE).ball(v(s * 0.15, 0.38, 0.985), 0.028, hex(0x201010));
        g.capsule(v(s * 0.13, -0.12, -0.2), v(s * 0.17, -0.6, -0.04), 0.06, 0.045, hex(0xffc94a));
        // Las garras, abiertas hacia abajo.
        for (x, z) in [(0.07, 0.12), (-0.07, 0.12), (0.0, -0.13)] {
            g.tube_tapered(&[v(s * 0.17, -0.6, -0.04), v(s * 0.17 + x, -0.66, -0.04 + z), v(s * 0.17 + x * 0.8, -0.78, -0.04 + z * 0.8)], |t| 0.045 - 0.025 * t, hex(0xffb02e));
        }
    }
    g
}

/// Ala extendida hacia +X (la otra se refleja girándola).
pub fn wing() -> Geo {
    let mut g = Geo::new();
    let c = hex(0xf09a4e);
    g.tex(Tex::Skin).capsule(v(0.0, 0.0, 0.25), v(0.9, 0.05, 0.4), 0.07, 0.05, darken(c, 0.2)).capsule(v(0.9, 0.05, 0.4), v(2.1, 0.0, -0.1), 0.05, 0.02, darken(c, 0.2));
    let rim = [v(0.0, 0.0, 0.25), v(0.9, 0.05, 0.4), v(2.1, 0.0, -0.1), v(1.3, 0.0, -0.25), v(0.65, 0.0, -0.5), v(0.0, 0.0, -0.4)];
    let back: Vec<Vec3> = rim.iter().rev().map(|p| *p - Vec3::Y * 0.02).collect();
    g.fan(v(0.8, 0.02, 0.0), &rim, |_| Vec3::Y, c);
    g.fan(v(0.8, 0.0, 0.0), &back, |_| Vec3::NEG_Y, darken(c, 0.12));
    g
}

/// Gaviota con las alas arqueadas, de una pieza por ala.
pub fn gull_body() -> Geo {
    let mut g = Geo::new();
    g.ellipsoid_res(Vec3::ZERO, v(0.12, 0.11, 0.32), Color::WHITE, 12, 8).ball(v(0.0, 0.08, 0.3), 0.1, Color::WHITE);
    g.tube_tapered(&[v(0.0, 0.07, 0.38), v(0.0, 0.05, 0.52)], |t| 0.035 * (1.0 - 0.8 * t), hex(0xffa51f));
    g
}

pub fn gull_wing() -> Geo {
    let mut g = Geo::new();
    for y in [1.0, -1.0] {
        let f = move |x: f32, z: f32| v(x, 0.16 * (x * 2.4).sin() + y * 0.012, z);
        g.surface(2, 8, false, |a, b| { let x = b * 0.95; let w = 0.17 * (1.0 - b * 0.8); f(x, if y > 0.0 { (a - 0.5) * 2.0 * w } else { (0.5 - a) * 2.0 * w } - 0.12 * b * b) }, |p, _| if p.x > 0.75 { hex(0x5a6070) } else { hex(0xf2f5fa) });
    }
    g
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn models_build() {
        let pts: Vec<Vec3> = (0..20).map(|i| v(i as f32 * 0.35, 1.0, 0.0)).collect();
        for (i, g) in [
            tile_top(1.0), slab(1.0, Color::WHITE), bridge(&pts), broken_end(), wall(), wall_towers(), chunk(), temple(), temple_gold(), dragon(), dragon_head(), dragon_eyes(),
            idol(true), idol(false), idol_arm(true), idol_hand(true), idol_hand(false), coil(), coil_cap(), pit(), dino_die(), cavern(), escape_door(), tornado(), ufo(), ufo_light(), trex(), trex_leg(), ptero(), wing(), gull_body(), gull_wing(),
        ].into_iter().enumerate() {
            assert!((8..40_000).contains(&g.vertex_count()), "{i}: {}", g.vertex_count());
        }
    }

    #[test]
    fn tile_top_faces_up_and_covers_the_tile() {
        let m = tile_top(1.0).build();
        let pos = m.attribute(Mesh::ATTRIBUTE_POSITION).and_then(|a| a.as_float3()).unwrap();
        let idx: Vec<usize> = m.indices().unwrap().iter().collect();
        let mut area = 0.0;
        for t in idx.chunks(3) {
            let [a, b, c] = [t[0], t[1], t[2]].map(|i| Vec3::from(pos[i]));
            let n = (b - a).cross(c - a);
            assert!(n.y >= -1e-6, "cara hacia abajo");
            area += n.y / 2.0;
        }
        assert!((3.8..4.0).contains(&area), "{area}");
    }
}
