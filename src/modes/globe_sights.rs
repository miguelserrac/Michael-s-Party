//! Lo que se fotografía en Gira mundial: los monumentos de los doce países, otras curiosidades
//! repartidas por el mapa, la fauna y los transportes.

use std::f32::consts::{PI, TAU};

use bevy::prelude::*;

use super::globe_atlas::{height, little_palm, project};
use super::globe_map::COUNTRIES;
use crate::geo::*;
use crate::minigames::decor::*;
use crate::props;
use crate::textures::Tex;

const V: fn(f32, f32, f32) -> Vec3 = Vec3::new;

/// Columna o tronco de cono de pocos lados, con tapa.
fn post(g: &mut Geo, base: Vec3, r0: f32, r1: f32, h: f32, sides: usize, c: Color) {
    g.lathe(base, &[(r0, 0.0), (r1, h), (0.0, h)], sides, c);
}

fn spire(g: &mut Geo, base: Vec3, r: f32, h: f32, sides: usize, c: Color) {
    g.lathe(base, &[(r * 0.8, -0.02), (r, 0.0), (0.0, h)], sides, c);
}

/// Contorno de arco apuntado, con la base centrada en el origen.
fn arch(w: f32, h: f32) -> Vec<Vec2> {
    let side = |s: f32| (0..=6).map(move |k| {
        let t = k as f32 / 6.0;
        Vec2::new(s * w * (1.0 - t * t), h * (0.45 + 0.55 * (t * PI / 2.0).sin()))
    });
    [Vec2::new(-w, 0.0), Vec2::new(w, 0.0)].into_iter().chain(side(1.0)).chain(side(-1.0).collect::<Vec<_>>().into_iter().rev().skip(1)).collect()
}

/// Hueco oscuro en una pared que mira hacia `yaw`.
fn niche(g: &mut Geo, at: Vec3, yaw: f32, w: f32, h: f32, c: Color) {
    g.tex(Tex::Plain).prism(&arch(w, h), 0.03, Transform::from_translation(at).with_rotation(Quat::from_rotation_y(yaw)), c);
}

/// Pico con aristas y la cumbre nevada desde la fracción `snow` de su altura.
fn peak(g: &mut Geo, at: Vec3, r: f32, h: f32, c: Color, snow: f32, seed: f32) {
    g.tex(Tex::Rock).surface(30, 12, true, |u, v| {
        let a = -u * TAU;
        let folds = 0.16 * (a * 5.0 + seed).sin() + 0.09 * (a * 11.0 + seed * 2.0 + v * 3.0).sin();
        let k = (1.0 - v).max(0.0).powf(0.92) * (1.0 + folds * (1.0 - v * 0.7));
        at + V(a.cos() * r * k, v * h + 0.05 * h * (a * 3.0 + v * 9.0 + seed).sin() * v * (1.0 - v) * 4.0, a.sin() * r * k)
    }, |p, n| {
        let t = (p.y - at.y) / h;
        let edge = snow + 0.09 * (p.x * 9.0 + seed).sin() + 0.07 * (p.z * 11.0).cos();
        if t > edge { hex(0xfbfdff) } else { mix(darken(c, 0.12), lighten(c, 0.18), (n.y * 1.3).clamp(0.0, 1.0)) }
    });
}

pub fn monument(c: usize) -> Geo {
    let mut g = Geo::new();
    match c {
        0 => castle(&mut g),
        1 => opera(&mut g),
        2 => corcovado(&mut g),
        3 => rockies(&mut g),
        4 => pyramids(&mut g),
        5 => skyline(&mut g),
        6 => taj(&mut g),
        7 => fuji(&mut g),
        8 => baobabs(&mut g),
        9 => gate(&mut g),
        10 => maya(&mut g),
        _ => marina(&mut g),
    }
    g
}

/// Los doce, cada uno en su sitio.
pub fn monuments() -> Geo {
    let mut g = Geo::new();
    for c in 0..COUNTRIES {
        let p = super::globe_map::monument_at(c);
        g.append(&monument(c), Transform::from_xyz(p.x, height(p) - 0.03, p.y).with_scale(Vec3::splat(super::globe_map::MONUMENT)));
    }
    g
}

// ---------------------------------------------------------------- Los doce países

/// Castillo de cuento sobre su peñasco: palacio largo, torres finas y tejados azul pizarra.
fn castle(g: &mut Geo) {
    let (wall, roof, brick) = (hex(0xfbf6ec), hex(0x4f6c9c), hex(0xc9583e));
    g.tex(Tex::Rock).surface(22, 6, true, |u, v| {
        let a = -u * TAU;
        let r = [1.12, 1.08, 1.0, 0.9, 0.8, 0.72, 0.0][(v * 6.0).round() as usize] * (1.0 + 0.08 * (a * 5.0).sin());
        V(a.cos() * r, [0.0, 0.16, 0.3, 0.42, 0.5, 0.52, 0.53][(v * 6.0).round() as usize], a.sin() * r * 0.72)
    }, |_, n| if n.y > 0.75 { hex(0x86b85a) } else { hex(0xb5a690) });
    // Palacio con su tejado a dos aguas.
    g.tex(Tex::Plain).block(V(0.08, 0.98, -0.04), V(0.46, 0.5, 0.2), wall);
    g.tex(Tex::Tiles).prism(&[Vec2::new(-0.25, 0.0), Vec2::new(0.25, 0.0), Vec2::new(0.0, 0.42)], 0.96, Transform::from_xyz(0.08, 1.47, -0.04).with_rotation(Quat::from_rotation_y(PI / 2.0)), roof);
    // Portería de ladrillo.
    g.tex(Tex::Plain).block(V(-0.6, 0.72, 0.08), V(0.16, 0.24, 0.18), brick);
    niche(g, V(-0.6, 0.5, 0.265), 0.0, 0.07, 0.24, hex(0x5a3a2c));
    // Torres: (x, z, radio, base, alto).
    for (x, z, r, y, h) in [(0.5f32, 0.16f32, 0.13f32, 0.45f32, 1.35f32), (-0.34, -0.12, 0.12, 0.45, 1.75), (0.3, -0.24, 0.1, 0.9, 1.55), (-0.38, 0.2, 0.09, 0.45, 0.95), (-0.76, 0.24, 0.07, 0.45, 0.62), (-0.44, 0.26, 0.07, 0.45, 0.62)] {
        g.tex(Tex::Plain);
        post(g, V(x, y, z), r, r, h, 14, wall);
        post(g, V(x, y + h - 0.16, z), r, r * 1.28, 0.08, 14, wall);
        post(g, V(x, y + h - 0.08, z), r * 1.28, r * 1.28, 0.1, 14, wall);
        spire(g.tex(Tex::Tiles), V(x, y + h + 0.02, z), r * 1.42, r * 4.2, 14, roof);
        g.tex(Tex::Plain).ball(V(x, y + h + 0.02 + r * 4.2, z), 0.022, hex(0xf0c050));
        for k in 0..2 {
            g.block(V(x, y + h - 0.36 - k as f32 * 0.3, z + r), V(0.022, 0.055, 0.008), hex(0x4a5a7a));
        }
    }
    for i in 0..5 {
        for j in 0..3 {
            g.tex(Tex::Plain).block(V(-0.24 + i as f32 * 0.16, 0.74 + j as f32 * 0.24, 0.162), V(0.028, 0.06, 0.008), hex(0x4a5a7a));
        }
    }
    for (x, z, s) in [(-0.95f32, 0.5f32, 0.36f32), (0.95, 0.42, 0.42), (0.75, -0.62, 0.4), (-0.8, -0.6, 0.44), (0.1, 0.72, 0.3)] {
        g.append(&props::pine(hex(0x2f7f4a), x * 5.0), put(x, 0.06, z, x, s));
    }
}

/// Una vela de la ópera: dos cascarones que se tocan en la arista.
fn sail(g: &mut Geo, at: Vec3, yaw: f32, len: f32, h: f32, w: f32) {
    let q = Quat::from_rotation_y(yaw);
    let f = move |s: f32, u: f32, v: f32| {
        let k = (v * PI / 2.0).sin();
        at + q * V(s * w * (0.3 + 0.7 * k) * (1.0 - u.powf(1.7)), h * (0.1 + 0.9 * k) * (u * PI / 2.0).sin(), len * (v - 0.5) + 0.42 * len * u * u * v)
    };
    let shell = hex(0xfffaf0);
    for s in [-1.0f32, 1.0] {
        for flip in [false, true] {
            g.tex(Tex::Tiles).surface(8, 9, false, |u, v| f(s, if flip { 1.0 - u } else { u }, v), |_, _| if (s > 0.0) == flip { shell } else { hex(0xe6dccb) });
        }
    }
    // Cristalera de la boca, un poco metida.
    let rim: Vec<Vec3> = (0..=8).map(|k| f(1.0, k as f32 / 8.0, 0.93)).chain((0..8).map(|k| f(-1.0, 1.0 - k as f32 / 8.0, 0.93))).chain([f(-1.0, 0.0, 0.93)]).collect();
    let mid = rim.iter().sum::<Vec3>() / rim.len() as f32;
    let n = q * Vec3::Z;
    g.tex(Tex::Plain).fan(mid, &rim, |_| n, hex(0x3d5f7c));
    let back: Vec<Vec3> = rim.into_iter().rev().collect();
    g.fan(mid, &back, |_| -n, hex(0x3d5f7c));
}

/// Ópera de velas blancas junto al agua, con un koala en su eucalipto.
fn opera(g: &mut Geo) {
    g.tex(Tex::Plain).rounded_box(V(0.0, 0.0, 0.18), V(1.3, 0.05, 0.92), 0.04, hex(0x49a9d8));
    g.tex(Tex::Concrete).rounded_box(V(0.0, 0.14, 0.05), V(1.12, 0.14, 0.62), 0.06, hex(0xe2b99a));
    g.rounded_box(V(0.0, 0.3, 0.0), V(1.0, 0.06, 0.5), 0.04, hex(0xf0d3b8));
    for k in 0..4 {
        g.block(V(-1.14 - k as f32 * 0.05, 0.24 - k as f32 * 0.06, 0.05), V(0.06, 0.03, 0.4), hex(0xf0d3b8));
    }
    // Dos naves en fila: las velas crecen hacia el puerto.
    for (z, s) in [(-0.2f32, 1.0f32), (0.26, 0.74)] {
        for (x, len, h, yaw) in [(-0.56f32, 0.6f32, 0.72f32, 1.0f32), (-0.1, 0.72, 1.12, 1.0), (0.36, 0.74, 1.42, 1.0), (0.72, 0.42, 0.62, -1.0)] {
            sail(g, V(x * (0.8 + 0.2 * s), 0.34, z), yaw * PI / 2.0, len * s, h * s, 0.32 * s);
        }
    }
    g.append(&props::tree(hex(0x86b070), 3.0), put(1.18, 0.0, -0.42, 0.0, 0.66));
    koala(g, V(1.12, 0.1, 0.42), 0.95);
}

fn koala(g: &mut Geo, at: Vec3, k: f32) {
    let mut m = Geo::new();
    let c = hex(0x9aa0aa);
    m.tex(Tex::Cloth).ellipsoid_res(Vec3::Y * 0.24, V(0.2, 0.25, 0.17), c, 14, 9);
    m.ellipsoid_res(V(0.0, 0.2, 0.09), V(0.13, 0.17, 0.1), hex(0xe4e6ea), 12, 8);
    m.ellipsoid_res(V(0.0, 0.6, 0.04), V(0.21, 0.19, 0.18), c, 16, 10);
    for s in [-1.0f32, 1.0] {
        m.tex(Tex::Cloth).ellipsoid_res(V(s * 0.21, 0.72, 0.0), V(0.12, 0.12, 0.05), lighten(c, 0.1), 10, 7);
        m.ellipsoid_res(V(s * 0.21, 0.72, 0.03), V(0.07, 0.07, 0.04), hex(0xf3cfd4), 10, 7);
        m.capsule(V(s * 0.17, 0.36, 0.05), V(s * 0.26, 0.2, 0.14), 0.06, 0.05, c);
        m.capsule(V(s * 0.12, 0.08, 0.05), V(s * 0.15, 0.05, 0.2), 0.07, 0.06, c);
        m.tex(Tex::Plain).ball(V(s * 0.08, 0.63, 0.2), 0.028, COAL);
    }
    m.tex(Tex::Plain).ellipsoid_res(V(0.0, 0.57, 0.22), V(0.045, 0.065, 0.03), hex(0x2a2630), 10, 7);
    g.append(&m, Transform::from_translation(at).with_scale(Vec3::splat(k)));
}

/// Cristo de brazos abiertos sobre su cerro y, al pie, un estadio lleno de fútbol.
fn corcovado(g: &mut Geo) {
    let stone = hex(0xf6f1e6);
    let hill = |a: f32, v: f32| {
        let r = (1.0 - v).max(0.0).powf(0.62) * 0.95 * (1.0 + 0.1 * (a * 4.0).sin()) + 0.13;
        V(-0.35 + a.cos() * r, v * 1.25, -0.35 + a.sin() * r * 0.85)
    };
    g.tex(Tex::Rock).surface(26, 12, true, |u, v| hill(-u * TAU, v), |p, n| if n.y > 0.42 && p.y < 1.1 { hex(0x4f9a3f) } else { hex(0x9c8a78) });
    for k in 0..26 {
        let (a, v) = (k as f32 * 2.4, 0.06 + 0.6 * dice(k + 3));
        g.append(&bushy(k), Transform::from_translation(hill(a, v)).with_scale(Vec3::splat(0.5 + 0.3 * dice(k))));
    }
    let top = V(-0.35, 1.25, -0.35);
    g.tex(Tex::Concrete).cylinder(top - Vec3::Y * 0.06, 0.24, 0.1, 0.01, hex(0xd8cdbb)).block(top + Vec3::Y * 0.13, V(0.12, 0.12, 0.12), hex(0xe6dccb));
    let b = top + Vec3::Y * 0.24;
    g.tex(Tex::Plain).lathe(b, &[(0.15, 0.0), (0.14, 0.05), (0.105, 0.4), (0.115, 0.62), (0.13, 0.72), (0.06, 0.8), (0.0, 0.82)], 16, stone);
    // Mangas anchas que cuelgan de los brazos.
    for s in [-1.0f32, 1.0] {
        g.capsule(b + V(s * 0.08, 0.69, 0.0), b + V(s * 0.6, 0.69, 0.0), 0.06, 0.04, stone);
        g.prism(&[Vec2::new(0.06 * s, 0.7), Vec2::new(0.52 * s, 0.7), Vec2::new(0.5 * s, 0.58), Vec2::new(0.1 * s, 0.42)], 0.07, Transform::from_translation(b), stone);
        g.ball(b + V(s * 0.66, 0.69, 0.0), 0.05, stone);
        g.tube(&[b + V(s * 0.05, 0.66, 0.11), b + V(s * 0.045, 0.3, 0.13), b + V(s * 0.07, 0.03, 0.15)], 0.014, hex(0xe2d9c8));
    }
    g.ellipsoid_res(b + V(0.0, 0.92, 0.01), V(0.08, 0.1, 0.085), stone, 14, 10);
    g.ellipsoid_res(b + V(0.0, 0.92, -0.035), V(0.095, 0.115, 0.075), hex(0xe2d9c8), 12, 8);
    // Estadio.
    let at = V(0.62, 0.0, 0.5);
    let bowl = |g: &mut Geo, r0: f32, y0: f32, r1: f32, y1: f32, c: Color| {
        for flip in [false, true] {
            g.surface(30, 1, true, |u, v| {
                let (a, k) = (-u * TAU, if flip { 1.0 - v } else { v });
                let r = r0 + (r1 - r0) * k;
                at + V(a.cos() * r * 1.18, y0 + (y1 - y0) * k, a.sin() * r)
            }, |_, _| c);
        }
    };
    g.tex(Tex::Concrete);
    bowl(g, 0.6, 0.0, 0.64, 0.34, hex(0xf6f0e2));
    bowl(g.tex(Tex::Plain), 0.4, 0.08, 0.62, 0.36, hex(0xffd23a));
    bowl(g, 0.52, 0.26, 0.66, 0.4, hex(0x2f7fd0));
    bowl(g, 0.64, 0.42, 0.5, 0.46, hex(0xffffff));
    g.tex(Tex::Grass).lathe(at + Vec3::Y * 0.07, &[(0.5, 0.0), (0.0, 0.0)], 24, hex(0xe6ffc8));
    g.tex(Tex::Plain).torus(at + Vec3::Y * 0.075, 0.09, 0.008, Color::WHITE).block(at + Vec3::Y * 0.075, V(0.006, 0.006, 0.36), Color::WHITE);
    let ball = at + V(0.12, 0.24, 0.12);
    g.sphere(ball, 0.15, Color::WHITE);
    for k in 0..7 {
        let d = if k == 6 { Vec3::Y } else { V((k as f32 * 1.05).cos(), 0.25, (k as f32 * 1.05).sin()).normalize() };
        g.ellipsoid_res(ball + d * 0.118, Vec3::splat(0.045), COAL, 8, 6);
    }
}

fn bushy(k: usize) -> Geo {
    let mut g = Geo::new();
    let c = mix(hex(0x2f8a3a), hex(0x6cba48), dice(k + 21));
    g.tex(Tex::Leaf).surface(9, 6, true, |u, v| sphere_dir(u, v) * 0.24 * (1.0 + 0.12 * (u * 25.0 + k as f32).sin()), |_, n| mix(darken(c, 0.3), c, (n.y * 0.6 + 0.5).clamp(0.0, 1.0)));
    g
}

/// Picos nevados, lago turquesa, cabaña y la hoja de arce.
fn rockies(g: &mut Geo) {
    peak(g, V(-0.25, 0.0, -0.45), 0.95, 1.95, hex(0x8390a0), 0.5, 1.0);
    peak(g, V(0.6, 0.0, -0.35), 0.72, 1.4, hex(0x8f9aa8), 0.52, 4.0);
    peak(g, V(-0.95, 0.0, -0.2), 0.55, 1.0, hex(0x7c8898), 0.55, 7.0);
    g.tex(Tex::Plain).lathe(V(0.12, 0.05, 0.55), &[(0.62, 0.0), (0.56, 0.02), (0.0, 0.02)], 26, hex(0x35c4cf));
    g.tex(Tex::Rock);
    for k in 0..9 {
        let a = k as f32 * 0.7;
        g.append(&props::rock(hex(0xb4b9be), k as f32), put(0.12 + a.cos() * 0.62, 0.03, 0.55 + a.sin() * 0.6, a, 0.2));
    }
    // Cabaña de troncos.
    let (wood, at) = (hex(0xa86a3c), V(0.92, 0.0, 0.5));
    for k in 0..5 {
        for z in [-0.17f32, 0.17] {
            g.tex(Tex::Wood).capsule(at + V(-0.24, 0.05 + k as f32 * 0.07, z), at + V(0.24, 0.05 + k as f32 * 0.07, z), 0.038, 0.038, wood);
        }
        for x in [-0.2f32, 0.2] {
            g.capsule(at + V(x, 0.07 + k as f32 * 0.065, -0.2), at + V(x, 0.07 + k as f32 * 0.065, 0.2), 0.034, 0.034, darken(wood, 0.12));
        }
    }
    g.tex(Tex::Snow).prism(&[Vec2::new(-0.3, 0.0), Vec2::new(0.3, 0.0), Vec2::new(0.0, 0.26)], 0.58, Transform::from_translation(at + Vec3::Y * 0.37).with_rotation(Quat::from_rotation_y(PI / 2.0)), hex(0xf6faff));
    g.tex(Tex::Plain).block(at + V(0.0, 0.14, 0.205), V(0.06, 0.12, 0.02), hex(0xc23a34));
    // Bandera con la hoja.
    let pole = V(-0.72, 0.0, 0.62);
    g.tex(Tex::Metal);
    post(g, pole, 0.025, 0.02, 1.25, 8, hex(0xe8edf2));
    g.tex(Tex::Cloth).block(pole + V(0.4, 1.0, 0.0), V(0.38, 0.23, 0.015), Color::WHITE);
    for x in [0.11f32, 0.69] {
        g.block(pole + V(x, 1.0, 0.0), V(0.1, 0.232, 0.019), hex(0xe0303a));
    }
    let leaf: Vec<Vec2> = maple().into_iter().map(|p| p * 0.17).collect();
    g.tex(Tex::Plain).prism(&leaf, 0.05, Transform::from_translation(pole + V(0.4, 0.99, 0.0)), hex(0xe0303a));
    for (x, z, s) in [(-0.95f32, 0.35f32, 0.46f32), (-0.35, 0.95, 0.4), (0.55, 1.0, 0.36), (1.12, 0.1, 0.44), (-1.15, 0.7, 0.36), (0.75, 0.12, 0.34)] {
        g.append(&props::pine(hex(0x2f7f52), z * 7.0), put(x, -0.02, z, x, s));
    }
}

/// Hoja de arce dentro de un círculo de radio 1.
pub fn maple() -> Vec<Vec2> {
    let half = [(0.0f32, 1.0f32), (0.17, 0.66), (0.36, 0.74), (0.27, 0.24), (0.5, 0.46), (0.58, 0.32), (0.9, 0.38), (0.78, 0.1), (0.9, 0.02), (0.44, -0.34), (0.5, -0.52), (0.05, -0.44), (0.05, -0.95)];
    half.iter().map(|(x, y)| Vec2::new(*x, *y)).chain(half.iter().rev().take(12).map(|(x, y)| Vec2::new(-x, *y))).collect()
}

/// Tres pirámides con su esfinge, palmeras y un camello.
fn pyramids(g: &mut Geo) {
    let c = hex(0xf0c877);
    for (x, z, s) in [(-0.4f32, -0.42f32, 1.28f32), (0.62, -0.2, 0.9), (1.18, 0.34, 0.5)] {
        const N: usize = 12;
        for k in 0..N {
            let t = k as f32 / N as f32;
            let (half, h) = ((1.0 - t) * 0.72 * s, 1.08 * s / N as f32 / 2.0);
            let tone = if k >= N - 3 { hex(0xfff0c4) } else { mix(c, darken(c, 0.13), dice(k + x.abs() as usize * 5)) };
            g.tex(Tex::Masonry).block(V(x, t * 1.08 * s + h, z), V(half, h * 1.02, half), tone);
        }
    }
    // Esfinge tumbada, de cara a quien mira.
    let (s, at) = (hex(0xe2b266), V(-0.35, 0.0, 0.82));
    g.tex(Tex::Sand).rounded_box(at + V(0.0, 0.06, -0.12), V(0.24, 0.06, 0.5), 0.03, darken(s, 0.12));
    g.ellipsoid_res(at + V(0.0, 0.24, -0.3), V(0.17, 0.15, 0.3), s, 16, 10);
    for x in [-0.12f32, 0.12] {
        g.capsule(at + V(x, 0.16, -0.05), at + V(x, 0.15, 0.34), 0.055, 0.05, s);
    }
    g.ellipsoid_res(at + V(0.0, 0.36, -0.08), V(0.14, 0.2, 0.13), s, 14, 9);
    g.prism(&[Vec2::new(-0.2, 0.0), Vec2::new(0.2, 0.0), Vec2::new(0.15, 0.3), Vec2::new(0.07, 0.38), Vec2::new(-0.07, 0.38), Vec2::new(-0.15, 0.3)], 0.14, Transform::from_translation(at + V(0.0, 0.4, -0.08)), hex(0x3f7fb8));
    for k in 0..3 {
        g.tex(Tex::Plain).block(at + V(0.0, 0.46 + k as f32 * 0.1, -0.005), V(0.185 - k as f32 * 0.025, 0.018, 0.01), hex(0xf6cf52));
    }
    g.tex(Tex::Sand).ellipsoid_res(at + V(0.0, 0.58, 0.02), V(0.095, 0.115, 0.08), hex(0xf0c67c), 14, 9);
    for x in [-0.035f32, 0.035] {
        g.tex(Tex::Plain).ellipsoid_res(at + V(x, 0.6, 0.092), V(0.018, 0.012, 0.01), COAL, 8, 5);
    }
    for (k, (x, z)) in [(0.25f32, 0.62f32), (0.42, 0.9), (-1.15, 0.45)].into_iter().enumerate() {
        little_palm(g, V(x, 0.0, z), 1.0 + 0.15 * k as f32, k);
    }
    camel(g, V(0.78, 0.0, 0.86), 0.9);
}

fn camel(g: &mut Geo, at: Vec3, k: f32) {
    let c = hex(0xc9955a);
    let mut m = Geo::new();
    m.tex(Tex::Cloth).ellipsoid_res(Vec3::Y * 0.42, V(0.32, 0.15, 0.14), c, 14, 9);
    for x in [-0.12f32, 0.14] {
        m.ellipsoid_res(V(x, 0.58, 0.0), V(0.1, 0.12, 0.08), darken(c, 0.1), 10, 7);
    }
    m.rounded_box(V(0.01, 0.52, 0.0), V(0.07, 0.05, 0.16), 0.02, hex(0xd23a4a));
    for (x, z) in [(-0.22f32, 0.07f32), (0.22, 0.07), (-0.22, -0.07), (0.22, -0.07)] {
        m.capsule(V(x, 0.36, z), V(x, 0.03, z), 0.035, 0.028, c);
    }
    m.capsule(V(0.28, 0.46, 0.0), V(0.46, 0.74, 0.0), 0.055, 0.045, c);
    m.ellipsoid_res(V(0.53, 0.77, 0.0), V(0.11, 0.065, 0.06), c, 10, 7);
    m.tex(Tex::Plain).ball(V(0.55, 0.8, 0.05), 0.016, COAL).ball(V(0.55, 0.8, -0.05), 0.016, COAL);
    g.append(&m, Transform::from_translation(at).with_scale(Vec3::splat(k)));
}

/// Rascacielos de varias épocas y una dama con antorcha.
fn skyline(g: &mut Geo) {
    g.tex(Tex::Concrete).rounded_box(V(0.0, 0.03, -0.1), V(1.2, 0.05, 0.8), 0.04, hex(0xc9ccd2));
    // (x, z, ancho, fondo, alto, color, ventanas).
    for (k, (x, z, w, d, h, c)) in [
        (-0.88f32, -0.34f32, 0.2f32, 0.2f32, 1.05f32, hex(0xc87a56)), (-0.42, -0.5, 0.18, 0.18, 1.5, hex(0x8fb4d6)), (0.48, -0.5, 0.21, 0.2, 1.75, hex(0x5f8fc2)), (0.94, -0.3, 0.2, 0.2, 1.2, hex(0xe6d3b0)),
        (-0.8, 0.16, 0.17, 0.17, 0.62, hex(0xd9b48a)), (0.66, 0.06, 0.18, 0.16, 0.8, hex(0xb9563f)), (1.0, 0.24, 0.13, 0.15, 0.5, hex(0x9db0c4)),
    ].into_iter().enumerate() {
        tower(g, V(x, 0.06, z), w, d, h, c);
        match k {
            0 | 5 => {
                // Depósito de agua.
                g.tex(Tex::Wood);
                post(g, V(x + 0.05, 0.12 + h, z), 0.07, 0.07, 0.12, 10, hex(0x9a6a44));
                spire(g, V(x + 0.05, 0.24 + h, z), 0.085, 0.07, 10, hex(0x6a4a34));
            }
            1 => {
                g.tex(Tex::Plain).prism(&[Vec2::new(-w, 0.0), Vec2::new(w, 0.0), Vec2::new(w, 0.3)], d * 2.0, Transform::from_xyz(x, 0.06 + h, z), hex(0xb8d4ea));
            }
            2 => {
                g.tex(Tex::Metal);
                post(g, V(x, 0.06 + h, z), 0.03, 0.008, 0.42, 6, hex(0xe6ebf2));
            }
            _ => {}
        }
    }
    // La torre escalonada del centro, con su aguja.
    let stone = hex(0xe9dcc4);
    for (w, y, h) in [(0.34f32, 0.0f32, 0.55f32), (0.26, 0.55, 0.6), (0.2, 1.15, 0.75), (0.13, 1.9, 0.18), (0.08, 2.08, 0.12)] {
        tower(g, V(0.02, 0.06 + y, -0.22), w, w * 0.85, h, stone);
    }
    g.tex(Tex::Metal);
    post(g, V(0.02, 2.26, -0.22), 0.045, 0.01, 0.42, 8, hex(0xd8dfe8));
    // La estatua, en su isleta.
    let (green, at) = (hex(0x7fc4ab), V(-0.12, 0.06, 0.62));
    g.tex(Tex::Plain).lathe(at - Vec3::Y * 0.05, &[(0.42, 0.0), (0.4, 0.03), (0.0, 0.03)], 20, hex(0x49a9d8));
    g.tex(Tex::Masonry).lathe(at - Vec3::Y * 0.04, &[(0.27, 0.0), (0.24, 0.09), (0.0, 0.09)], 8, hex(0xd9c9ac));
    g.block(at + Vec3::Y * 0.19, V(0.12, 0.15, 0.12), hex(0xe6d8bd)).block(at + Vec3::Y * 0.35, V(0.145, 0.025, 0.145), hex(0xf2e7d0));
    let b = at + Vec3::Y * 0.37;
    g.tex(Tex::Plain).lathe(b, &[(0.13, 0.0), (0.1, 0.12), (0.085, 0.34), (0.1, 0.44), (0.05, 0.52), (0.0, 0.53)], 14, green);
    g.capsule(b + V(-0.08, 0.46, 0.0), b + V(-0.17, 0.8, 0.02), 0.04, 0.03, green);
    g.tex(Tex::Metal).cone(b + V(-0.17, 0.82, 0.02), 0.045, 0.02, hex(0xe8b83a)).tex(Tex::Lamp).ellipsoid_res(b + V(-0.17, 0.9, 0.02), V(0.045, 0.075, 0.045), hex(0xffc23a), 10, 7);
    g.tex(Tex::Plain).capsule(b + V(0.08, 0.44, 0.0), b + V(0.12, 0.3, 0.09), 0.04, 0.03, green).block_q(b + V(0.12, 0.33, 0.11), Quat::from_rotation_x(-0.3), V(0.05, 0.075, 0.015), lighten(green, 0.2));
    g.ellipsoid_res(b + V(0.0, 0.6, 0.0), V(0.06, 0.075, 0.062), green, 12, 8);
    for k in 0..7 {
        let a = (k as f32 - 3.0) * 0.42;
        g.capsule(b + V(a.sin() * 0.05, 0.65, 0.02), b + V(a.sin() * 0.15, 0.68 + 0.1 * a.cos(), 0.02), 0.012, 0.004, green);
    }
    // Taxis en fila.
    for (k, x) in [0.36f32, 0.66].into_iter().enumerate() {
        g.append(&taxi(), put(x, 0.08, 0.44 + 0.02 * k as f32, PI / 2.0, 0.16));
    }
}

/// Edificio con filas de ventanas: bandas claras y oscuras alrededor.
fn tower(g: &mut Geo, at: Vec3, w: f32, d: f32, h: f32, c: Color) {
    g.tex(Tex::Plain).block(at + Vec3::Y * h / 2.0, V(w, h / 2.0, d), c);
    let floors = (h / 0.11) as usize;
    for k in 0..floors {
        let y = at.y + 0.07 + k as f32 * 0.11;
        if y > at.y + h - 0.04 {
            break;
        }
        g.block(V(at.x, y, at.z), V(w + 0.004, 0.024, d + 0.004), if dice(k + (h * 90.0) as usize) > 0.8 { hex(0xffe29a) } else { hex(0x35506e) });
    }
    // Pilares que parten las ventanas.
    for i in 0..4 {
        let x = -w + w * 2.0 * i as f32 / 3.0;
        g.block(V(at.x + x, at.y + h / 2.0, at.z), V(0.018, h / 2.0, d + 0.012), c);
        let z = -d + d * 2.0 * i as f32 / 3.0;
        g.block(V(at.x, at.y + h / 2.0, at.z + z), V(w + 0.012, h / 2.0, 0.018), c);
    }
    g.block(at + Vec3::Y * h, V(w + 0.02, 0.025, d + 0.02), lighten(c, 0.2));
}

fn onion(g: &mut Geo, at: Vec3, r: f32, c: Color) {
    let p: Vec<(f32, f32)> = [(0.72f32, 0.0f32), (0.74, 0.16), (0.96, 0.4), (1.0, 0.62), (0.9, 0.88), (0.62, 1.14), (0.28, 1.34), (0.09, 1.5), (0.0, 1.62)].iter().map(|(x, y)| (x * r, y * r)).collect();
    g.tex(Tex::Plain).lathe(at, &p, 22, c);
    g.tex(Tex::Metal);
    post(g, at + Vec3::Y * r * 1.55, r * 0.05, r * 0.02, r * 0.4, 6, hex(0xf0bf3e));
    g.tex(Tex::Plain).ball(at + Vec3::Y * r * 1.72, r * 0.09, hex(0xf0bf3e));
}

/// Mausoleo de mármol: cúpula, cuatro minaretes, arcos hondos y estanque.
fn taj(g: &mut Geo) {
    let (w, dark) = (hex(0xfffaf1), hex(0x8b7f86));
    g.tex(Tex::Masonry).rounded_box(V(0.0, 0.06, -0.3), V(1.18, 0.08, 0.86), 0.02, hex(0xd98a62));
    g.tex(Tex::Plain).rounded_box(V(0.0, 0.2, -0.3), V(1.02, 0.09, 0.72), 0.02, w);
    // Cuerpo ochavado.
    let q = Quat::from_rotation_y(PI / 8.0);
    let ring: Vec<Vec2> = (0..8).map(|k| (q * V((k as f32 * PI / 4.0).cos(), 0.0, (k as f32 * PI / 4.0).sin())).xz() * V(0.62, 0.0, 0.54).xz()).collect();
    let up = Transform::from_xyz(0.0, 0.62, -0.3).with_rotation(Quat::from_rotation_x(-PI / 2.0));
    g.prism(&ring, 0.7, up, w);
    let cornice: Vec<Vec2> = ring.iter().map(|p| *p * 1.05).collect();
    g.prism(&cornice, 0.05, up.with_translation(V(0.0, 0.98, -0.3)), hex(0xf0e4d2));
    // Portadas: un marco que sobresale y dentro el arco.
    for (at, yaw, k) in [(V(0.0, 0.0, 0.2), 0.0f32, 1.0f32), (V(0.58, 0.0, -0.3), PI / 2.0, 1.0), (V(-0.58, 0.0, -0.3), -PI / 2.0, 1.0)] {
        let r = Quat::from_rotation_y(yaw);
        g.tex(Tex::Plain).block_q(at + Vec3::Y * 0.68, r, V(0.25 * k, 0.4, 0.04), w);
        niche(g, at + Vec3::Y * 0.29 + r * Vec3::Z * 0.03, yaw, 0.155, 0.6, dark);
        niche(g, at + Vec3::Y * 0.29 + r * Vec3::Z * 0.04, yaw, 0.07, 0.3, hex(0x4a3f4c));
        for s in [-1.0f32, 1.0] {
            g.tex(Tex::Plain);
            post(g, at + r * V(s * 0.25, 0.28, 0.03), 0.02, 0.016, 0.9, 6, w);
        }
    }
    for s in [-1.0f32, 1.0] {
        for y in [0.3f32, 0.64] {
            niche(g, V(s * 0.41, y, 0.14), s * 0.62, 0.075, 0.27, dark);
        }
    }
    g.tex(Tex::Plain);
    post(g, V(0.0, 0.98, -0.3), 0.29, 0.28, 0.2, 24, w);
    onion(g, V(0.0, 1.16, -0.3), 0.37, w);
    for (x, z) in [(-0.4f32, -0.02f32), (0.4, -0.02), (-0.4, -0.58), (0.4, -0.58)] {
        g.tex(Tex::Plain);
        for k in 0..6 {
            let a = k as f32 * TAU / 6.0;
            post(g, V(x + a.cos() * 0.085, 1.0, z + a.sin() * 0.085), 0.014, 0.014, 0.16, 5, w);
        }
        onion(g, V(x, 1.15, z), 0.12, w);
    }
    for (x, z) in [(-0.95f32, 0.34f32), (0.95, 0.34), (-0.95, -0.94), (0.95, -0.94)] {
        g.tex(Tex::Plain);
        post(g, V(x, 0.26, z), 0.075, 0.052, 1.35, 12, w);
        for y in [0.7f32, 1.14, 1.58] {
            post(g, V(x, y, z), 0.06, 0.1, 0.04, 12, hex(0xf0e4d2));
        }
        onion(g, V(x, 1.62, z), 0.075, w);
    }
    // Estanque con cipreses.
    g.tex(Tex::Masonry).rounded_box(V(0.0, 0.03, 0.98), V(0.2, 0.05, 0.42), 0.02, hex(0xf2e6d2));
    g.tex(Tex::Plain).block(V(0.0, 0.06, 0.98), V(0.13, 0.03, 0.36), hex(0x3fb7dc));
    for k in 0..6 {
        let (x, z) = (if k % 2 == 0 { -0.36 } else { 0.36 }, 0.72 + (k / 2) as f32 * 0.26);
        g.tex(Tex::Leaf).lathe(V(x, 0.0, z), &[(0.05, 0.0), (0.085, 0.12), (0.06, 0.3), (0.0, 0.46)], 8, hex(0x2f8a4a));
    }
}

/// El volcán nevado, el arco rojo, una pagoda y cerezos en flor.
fn fuji(g: &mut Geo) {
    let blue = hex(0x6b86bd);
    g.tex(Tex::Snow).surface(40, 14, true, |u, v| {
        let a = -u * TAU;
        // Falda cóncava y cráter plano.
        let r = 0.16 + 0.98 * (1.0 - v).max(0.0).powf(1.75);
        let gully = 1.0 + 0.035 * (a * 12.0).sin() * (1.0 - v);
        V(a.cos() * r * gully, 1.7 * v, -0.5 + a.sin() * r * gully * 0.86)
    }, |p, _| {
        let a = (p.z + 0.5).atan2(p.x);
        let edge = 1.05 + 0.16 * (a * 6.0).sin() + 0.08 * (a * 13.0).cos();
        if p.y > edge { hex(0xffffff) } else { mix(hex(0x4f8a5c), blue, (p.y / 0.45).clamp(0.0, 1.0)) }
    });
    g.tex(Tex::Rock).lathe(V(0.0, 1.62, -0.5), &[(0.17, 0.08), (0.1, 0.0), (0.0, 0.0)], 20, hex(0x7f8fb4));
    // Arco rojo sobre un espejo de agua.
    let red = hex(0xe23b2c);
    g.tex(Tex::Plain).lathe(V(0.1, 0.02, 0.72), &[(0.6, 0.0), (0.56, 0.025), (0.0, 0.025)], 26, hex(0x45aee0));
    for x in [-0.3f32, 0.3] {
        g.tex(Tex::Plain);
        post(g, V(0.1 + x, 0.0, 0.72), 0.06, 0.048, 0.86, 12, red);
        post(g, V(0.1 + x, 0.0, 0.72), 0.075, 0.075, 0.12, 12, COAL);
    }
    g.block(V(0.1, 0.62, 0.72), V(0.4, 0.035, 0.035), red);
    let curve = |y: f32, w: f32, lift: f32| -> Vec<Vec3> { (0..=8).map(|k| { let t = k as f32 / 4.0 - 1.0; V(0.1 + t * w, y + lift * t * t, 0.72) }).collect() };
    g.tube(&curve(0.86, 0.5, 0.06), 0.045, red).tube(&curve(0.94, 0.56, 0.08), 0.04, COAL);
    // Pagoda.
    for k in 0..4 {
        let (y, s) = (0.02 + k as f32 * 0.27, 1.0 - k as f32 * 0.14);
        g.tex(Tex::Plain).block(V(-0.82, y + 0.09, 0.42), V(0.13 * s, 0.1, 0.13 * s), if k == 0 { hex(0xf4ead8) } else { red });
        g.tex(Tex::Tiles).lathe(V(-0.82, y + 0.17, 0.42), &[(0.18 * s, 0.03), (0.32 * s, 0.0), (0.18 * s, 0.07), (0.1 * s, 0.13), (0.0, 0.13)], 4, hex(0x3f5a6a));
    }
    g.tex(Tex::Metal);
    post(g, V(-0.82, 1.1, 0.42), 0.02, 0.008, 0.26, 6, hex(0xf0bf3e));
    for (x, z, s) in [(0.86f32, 0.5f32, 0.52f32), (-0.4, 0.82, 0.42), (0.72, 0.98, 0.4), (1.0, 0.02, 0.46)] {
        g.append(&props::tree(hex(0xffb3d1), x * 9.0), put(x, 0.0, z, x, s));
    }
}

/// Avenida de baobabs, con un lémur de cola anillada.
fn baobabs(g: &mut Geo) {
    let bark = hex(0xc39272);
    for (n, (x, z, s)) in [(-0.45f32, -0.5f32, 1.35f32), (0.45, -0.3, 1.12), (0.02, 0.2, 0.86), (-0.8, 0.18, 0.7)].into_iter().enumerate() {
        let at = V(x, 0.0, z);
        g.tex(Tex::Bark).surface(14, 9, true, |u, v| {
            let a = -u * TAU;
            let r = [0.34, 0.27, 0.25, 0.26, 0.26, 0.24, 0.21, 0.17, 0.11, 0.0][(v * 9.0).round() as usize] * (1.0 + 0.06 * (a * 6.0).sin());
            at + V(a.cos() * r, [0.0, 0.08, 0.3, 0.55, 0.8, 1.0, 1.12, 1.22, 1.3, 1.32][(v * 9.0).round() as usize], a.sin() * r) * s
        }, |_, _| bark);
        for k in 0..8 {
            let a = k as f32 / 8.0 * TAU + n as f32;
            let reach = 0.42 + 0.16 * dice(k + n * 9);
            let mid = at + V(a.cos() * 0.24, 1.34, a.sin() * 0.24) * s;
            let tip = at + V(a.cos() * reach, 1.5 + 0.18 * dice(k * 3 + n), a.sin() * reach) * s;
            g.tex(Tex::Bark).tube_tapered(&[at + V(a.cos() * 0.1, 1.18, a.sin() * 0.1) * s, mid, tip], |t| (0.07 - 0.045 * t) * s, bark);
            let c = mix(hex(0x4f9a3f), hex(0x86c04a), dice(k + 40));
            g.tex(Tex::Leaf).ellipsoid_res(tip + Vec3::Y * 0.05 * s, V(0.22, 0.1, 0.22) * s, c, 10, 6);
        }
        g.ellipsoid_res(at + Vec3::Y * 1.58 * s, V(0.28, 0.12, 0.28) * s, hex(0x5fa844), 12, 7);
    }
    // Lémur sentado.
    let at = V(0.62, 0.0, 0.55);
    let grey = hex(0xa9adb8);
    g.tex(Tex::Cloth).ellipsoid_res(at + Vec3::Y * 0.17, V(0.11, 0.17, 0.1), grey, 12, 8);
    g.ellipsoid_res(at + V(0.0, 0.4, 0.02), V(0.1, 0.09, 0.09), Color::WHITE, 12, 8);
    for s in [-1.0f32, 1.0] {
        g.ellipsoid_res(at + V(s * 0.045, 0.42, 0.09), V(0.034, 0.034, 0.02), COAL, 8, 6);
        g.tex(Tex::Plain).ball(at + V(s * 0.045, 0.42, 0.105), 0.014, hex(0xffb52e)).tex(Tex::Cloth);
        g.ellipsoid_res(at + V(s * 0.085, 0.49, 0.0), V(0.03, 0.05, 0.02), Color::WHITE, 8, 6);
    }
    g.ellipsoid_res(at + V(0.0, 0.385, 0.11), V(0.028, 0.022, 0.03), COAL, 8, 6);
    for k in 0..9 {
        let t = k as f32 / 8.0;
        g.ellipsoid_res(at + V(0.12 + 0.12 * (t * 2.6).sin(), 0.06 + 0.62 * t, -0.08), Vec3::splat(0.05), if k % 2 == 0 { COAL } else { Color::WHITE }, 9, 6);
    }
}

/// Puerta de medina con arco de herradura y azulejos, alminar, dunas y caravana.
fn gate(g: &mut Geo) {
    let (clay, tile) = (hex(0xe08a54), hex(0x1f9a92));
    let (r, y0, top) = (0.34f32, 0.5f32, 1.42f32);
    // El muro, a tiras verticales que siguen la herradura.
    let half = |y: f32| if y < y0 - 0.2 { 0.26 } else { (r * r - (y - y0).powi(2)).max(0.0).sqrt() };
    g.tex(Tex::Plain);
    const N: usize = 22;
    for k in 0..N {
        let (a, b) = (k as f32 / N as f32 * top, (k + 1) as f32 / N as f32 * top);
        let gap = half((a + b) / 2.0);
        let h = (b - a) / 2.0 + 0.002;
        if gap <= 0.02 {
            g.block(V(0.0, (a + b) / 2.0, -0.2), V(0.72, h, 0.16), clay);
        } else {
            for s in [-1.0f32, 1.0] {
                g.block(V(s * (gap + 0.72) / 2.0, (a + b) / 2.0, -0.2), V((0.72 - gap) / 2.0, h, 0.16), clay);
            }
        }
    }
    // Dovelas de azulejo alrededor del hueco y friso.
    for k in 0..19 {
        let a = -0.55 + (PI + 1.1) * k as f32 / 18.0;
        g.block_q(V(a.cos() * (r + 0.07), y0 + a.sin() * (r + 0.07), -0.03), Quat::from_rotation_z(a), V(0.065, 0.045, 0.03), if k % 2 == 0 { tile } else { hex(0xfff3dc) });
    }
    g.tex(Tex::Tiles).block(V(0.0, 1.16, -0.035), V(0.62, 0.07, 0.02), hex(0x2f7fd0));
    for k in 0..8 {
        g.tex(Tex::Plain).block_q(V(-0.52 + k as f32 * 0.149, 1.16, -0.012), Quat::from_rotation_z(PI / 4.0), V(0.04, 0.04, 0.012), if k % 2 == 0 { hex(0xffd23a) } else { Color::WHITE });
    }
    for k in 0..7 {
        g.block(V(-0.62 + k as f32 * 0.207, top + 0.06, -0.2), V(0.06, 0.07, 0.14), lighten(clay, 0.12));
    }
    for s in [-1.0f32, 1.0] {
        g.block(V(s * 0.86, 0.82, -0.2), V(0.17, 0.82, 0.2), darken(clay, 0.06));
        for (x, z) in [(-0.11f32, -0.12f32), (0.11, -0.12), (-0.11, 0.12), (0.11, 0.12)] {
            g.block(V(s * 0.86 + x, 1.7, -0.2 + z), V(0.05, 0.08, 0.05), lighten(clay, 0.12));
        }
        niche(g, V(s * 0.86, 0.95, 0.005), 0.0, 0.07, 0.3, tile);
    }
    // Alminar.
    g.tex(Tex::Plain).block(V(0.45, 1.05, -0.72), V(0.2, 1.05, 0.2), hex(0xe9a26a));
    g.tex(Tex::Tiles).block(V(0.45, 1.92, -0.72), V(0.21, 0.1, 0.21), tile);
    g.tex(Tex::Plain).block(V(0.45, 2.26, -0.72), V(0.11, 0.2, 0.11), hex(0xe9a26a));
    niche(g, V(0.45, 1.35, -0.515), 0.0, 0.07, 0.36, hex(0x7a4a34));
    onion(g, V(0.45, 2.45, -0.72), 0.11, hex(0x35a87a));
    // Dunas.
    for (x, z, rx, h) in [(-0.95f32, 0.6f32, 0.6f32, 0.26f32), (1.05, 0.55, 0.55, 0.22), (-0.6, -0.95, 0.7, 0.3)] {
        g.tex(Tex::Sand).ellipsoid_res(V(x, -0.02, z), V(rx, h, 0.36), hex(0xf6c878), 20, 9);
    }
    camel(g, V(-0.42, 0.0, 0.55), 0.85);
    camel(g, V(0.42, 0.0, 0.78), 0.72);
    little_palm(g, V(-1.12, 0.0, 0.12), 1.2, 3);
    little_palm(g, V(1.18, 0.0, 0.05), 1.05, 6);
}

/// Pirámide escalonada con sus cuatro escalinatas y el templo arriba.
fn maya(g: &mut Geo) {
    let stone = hex(0xeadcb8);
    const N: usize = 9;
    for k in 0..N {
        let half = 1.0 - k as f32 * 0.085;
        g.tex(Tex::Masonry).block(V(0.0, 0.08 + k as f32 * 0.155, -0.15), V(half, 0.082, half * 0.92), if k % 2 == 0 { stone } else { darken(stone, 0.1) });
        g.tex(Tex::Plain).block(V(0.0, 0.155 + k as f32 * 0.155, -0.15), V(half + 0.012, 0.012, half * 0.92 + 0.012), lighten(stone, 0.4));
    }
    // Escalinatas por los cuatro lados.
    let slope = (1.4f32 / 0.72).atan();
    for (k, reach) in [0.92f32, 1.0, 0.92, 1.0].into_iter().enumerate() {
        let q = Quat::from_rotation_y(k as f32 * PI / 2.0);
        let mid = V(0.0, 0.7, -0.15) + q * V(0.0, 0.0, reach - 0.34 + 0.05);
        let tilt = q * Quat::from_rotation_x(-slope);
        g.tex(Tex::Plain).block_q(mid, tilt, V(0.18, 0.04, 0.8), hex(0xfff2d2));
        for s in 0..12 {
            g.block_q(mid + tilt * V(0.0, 0.045, -0.74 + s as f32 * 0.135), tilt, V(0.15, 0.012, 0.03), hex(0xd2bd8f));
        }
        for x in [-0.2f32, 0.2] {
            g.block_q(mid + q * V(x, 0.0, 0.0), tilt, V(0.03, 0.06, 0.82), hex(0xe2cfa2));
        }
    }
    g.tex(Tex::Masonry).block(V(0.0, 1.6, -0.15), V(0.27, 0.17, 0.24), hex(0xf2e4c2));
    g.tex(Tex::Plain).block(V(0.0, 1.8, -0.15), V(0.3, 0.035, 0.27), hex(0xd05a3a)).block(V(0.0, 1.92, -0.15), V(0.22, 0.1, 0.06), hex(0xf2e4c2));
    g.block(V(0.0, 1.56, 0.09), V(0.08, 0.12, 0.012), hex(0x4a3430));
    for x in [-0.17f32, 0.17] {
        g.block(V(x, 1.58, 0.09), V(0.03, 0.09, 0.012), hex(0xd05a3a));
    }
    // Cabezas de serpiente al pie.
    for x in [-0.24f32, 0.24] {
        g.ellipsoid_res(V(x, 0.08, 0.98), V(0.06, 0.07, 0.12), hex(0x4fb07a), 10, 7);
    }
    g.append(&cactus(2.0), put(1.12, 0.0, 0.72, 0.0, 0.42));
    g.append(&cactus(5.0), put(-1.1, 0.0, -0.75, 1.0, 0.36));
    sombrero(g, V(-0.86, 0.02, 0.98));
}

fn sombrero(g: &mut Geo, at: Vec3) {
    let c = hex(0xf6c64a);
    g.tex(Tex::Cloth).lathe(at, &[(0.0, 0.0), (0.36, 0.01), (0.42, 0.1), (0.39, 0.12), (0.2, 0.05), (0.17, 0.08), (0.12, 0.32), (0.0, 0.38)], 24, c);
    g.torus(at + Vec3::Y * 0.1, 0.165, 0.028, hex(0xd6303a)).torus(at + Vec3::Y * 0.11, 0.405, 0.018, hex(0x1f9a6a));
}

/// Tres torres con un barco encima y, delante, los superárboles.
fn marina(g: &mut Geo) {
    g.tex(Tex::Plain).lathe(V(0.0, 0.03, 0.55), &[(0.95, 0.0), (0.9, 0.025), (0.0, 0.025)], 30, hex(0x3fb7dc));
    g.tex(Tex::Concrete).rounded_box(V(0.0, 0.09, -0.4), V(1.1, 0.09, 0.4), 0.05, hex(0xe9e4da));
    for x in [-0.7f32, 0.0, 0.7] {
        // Dos hojas que se juntan arriba.
        for (z, lean) in [(0.13f32, -0.1f32), (-0.13, 0.05)] {
            let q = Quat::from_rotation_x(lean);
            let at = V(x, 0.86, -0.42 + z);
            g.tex(Tex::Plain).block_q(at, q, V(0.19, 0.72, 0.075), hex(0xf3f0ea));
            for k in 0..11 {
                g.block_q(at + q * V(0.0, -0.62 + k as f32 * 0.12, 0.0), q, V(0.18, 0.034, 0.081), if (k + x.to_bits() as usize).is_multiple_of(4) { hex(0xffe29a) } else { hex(0x4a86b4) });
            }
        }
    }
    // El barco: casco, jardín y piscina.
    let hull = |t: f32| (1.0 - (t * 2.0 - 1.0).abs().powi(4)).max(0.0).sqrt();
    g.surface(26, 8, false, |u, v| {
        let (w, a) = (0.27 * hull(u) + 0.004, PI + v * PI);
        V(-1.12 + 2.3 * u, 1.72 + 0.17 * a.sin() * (0.35 + 0.65 * hull(u)), -0.42 - a.cos() * -w)
    }, |_, _| hex(0xf6f3ee));
    g.surface(26, 2, false, |u, v| V(-1.12 + 2.3 * u, 1.72, -0.42 + (0.5 - v) * 2.0 * (0.27 * hull(u) + 0.004)), |_, _| hex(0xe2c79a));
    g.block(V(0.15, 1.73, -0.3), V(0.62, 0.015, 0.06), hex(0x35c4e8));
    for k in 0..9 {
        g.append(&bushy(k), put(-0.9 + k as f32 * 0.22, 1.76, -0.52, k as f32, 0.36));
    }
    // Superárboles: tronco de celosía y copa de varillas.
    for (k, (x, z, h, c)) in [(-0.62f32, 0.42f32, 0.95f32, hex(0xc94ac8)), (-0.12, 0.66, 0.72, hex(0xff6fa8)), (0.4, 0.4, 1.1, hex(0x8a5ae8)), (0.82, 0.72, 0.66, hex(0xe85ac0))].into_iter().enumerate() {
        g.tex(Tex::Leaf);
        post(g, V(x, 0.0, z), 0.085, 0.055, h, 10, hex(0x4aa858));
        for j in 0..12 {
            let a = j as f32 / 12.0 * TAU + k as f32;
            let d = V(a.cos(), 0.0, a.sin());
            let p = V(x, h, z);
            g.tex(Tex::Plain).tube_tapered(&[p + d * 0.05 - Vec3::Y * 0.2, p + d * 0.13 + Vec3::Y * 0.02, p + d * 0.34 + Vec3::Y * 0.12], |_| 0.014, c);
        }
        g.torus(V(x, h + 0.115, z), 0.33, 0.016, lighten(c, 0.2)).torus(V(x, h + 0.05, z), 0.2, 0.012, c);
        g.tex(Tex::Leaf).lathe(V(x, h + 0.03, z), &[(0.05, 0.0), (0.28, 0.09), (0.0, 0.05)], 14, mix(c, hex(0x5fc05a), 0.35));
        g.tex(Tex::Lamp).ball(V(x, h + 0.09, z), 0.05, hex(0xffd6f2));
    }
}

// ---------------------------------------------------------------- Curiosidades

/// Lo que hay por el resto del mundo, para quien mire con atención.
pub fn curiosities() -> Geo {
    let mut g = Geo::new();
    let mut set = |d: (f32, f32), yaw: f32, s: f32, piece: Geo| {
        let p = project(d);
        g.append(&piece, put(p.x, height(p) - 0.02, p.y, yaw, s));
    };
    set((1.8, 47.6), 0.3, 1.0, iron_tower());
    set((5.2, 53.4), 0.5, 0.62, windmill());
    set((32.0, 56.4), 0.2, 0.86, domes());
    set((-109.4, -27.2), 0.5, 0.9, moais());
    set((128.4, -25.6), 0.3, 1.0, red_rock());
    set((-76.5, 67.5), 0.4, 0.42, igloo());
    set((-100.0, 65.5), 0.6, 0.62, bear(Color::WHITE));
    set((-36.0, 77.0), -0.4, 0.75, bear(Color::WHITE));
    set((103.0, 32.4), 0.3, 0.6, panda());
    set((27.0, 3.0), 0.5, 0.8, elephant());
    set((31.5, -8.5), -0.5, 0.62, elephant());
    set((26.0, -10.0), 0.2, 0.95, giraffe());
    set((22.5, 12.6), 0.9, 0.85, giraffe());
    set((125.0, -29.0), 0.5, 0.7, kangaroo());
    set((139.0, -22.4), -0.6, 0.6, kangaroo());
    set((-69.5, -44.0), 0.4, 0.6, llama());
    set((-65.4, -14.6), -0.4, 0.62, llama());
    for (k, d) in [(-52.0f32, -70.0f32), (-47.0, -72.0), (-49.0, -68.5), (60.0, -68.6), (66.0, -70.0), (112.0, -69.0)].into_iter().enumerate() {
        set(d, k as f32 * 0.6 - 1.0, 0.5, penguin([hex(0xe0303a), hex(0x2f86e8), hex(0xffc928)][k % 3]));
    }
    wall_of_stone(&mut g);
    g
}

fn iron_tower() -> Geo {
    let c = hex(0xa9764e);
    let mut g = Geo::new();
    g.tex(Tex::Metal);
    let w = |y: f32| 0.36 * (1.0 - y / 1.9).max(0.0).powf(1.9) + 0.02;
    for (x, z) in [(-1.0f32, -1.0f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
        let leg: Vec<Vec3> = (0..=9).map(|k| { let y = k as f32 * 0.2; V(x * w(y), y, z * w(y)) }).collect();
        g.tube_tapered(&leg, |t| 0.036 - 0.018 * t, c);
    }
    for k in 0..8 {
        let (a, b) = (0.34 + k as f32 * 0.16, 0.5 + k as f32 * 0.16);
        for q in [0.0f32, PI / 2.0, PI, -PI / 2.0] {
            let r = Quat::from_rotation_y(q);
            g.block_q((r * V(0.0, a, w(a))).lerp(r * V(0.0, b, w(b)), 0.5), r * Quat::from_rotation_z(if k % 2 == 0 { 0.7 } else { -0.7 }), V(w(a) * 1.1, 0.01, 0.01), c);
        }
    }
    for y in [0.38f32, 0.78] {
        g.block(Vec3::Y * y, V(w(y) + 0.05, 0.03, w(y) + 0.05), lighten(c, 0.12));
    }
    g.block(Vec3::Y * 1.72, V(0.05, 0.03, 0.05), lighten(c, 0.12));
    post(&mut g, Vec3::Y * 1.72, 0.018, 0.005, 0.3, 5, c);
    g
}

fn windmill() -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Plain);
    post(&mut g, Vec3::ZERO, 0.42, 0.27, 1.1, 8, hex(0xf6ead2));
    spire(g.tex(Tex::Tiles), Vec3::Y * 1.1, 0.34, 0.36, 8, hex(0xb5523a));
    niche(&mut g, V(0.0, 0.0, 0.39), 0.0, 0.1, 0.34, hex(0x3f7f5a));
    for k in 0..4 {
        let q = Quat::from_rotation_z(k as f32 * PI / 2.0 + 0.4);
        g.tex(Tex::Wood).block_q(V(0.0, 1.12, 0.42) + q * V(0.0, 0.42, 0.0), q, V(0.02, 0.42, 0.015), hex(0x7a5232));
        g.tex(Tex::Cloth).block_q(V(0.0, 1.12, 0.41) + q * V(0.085, 0.46, 0.0), q, V(0.075, 0.34, 0.01), hex(0xfffaf0));
    }
    for (k, c) in [hex(0xf5464f), hex(0xffc928), hex(0xff7fc0)].into_iter().enumerate() {
        for j in 0..6 {
            g.tex(Tex::Plain).ball(V(-0.4 + j as f32 * 0.16, 0.06, 0.7 + k as f32 * 0.13), 0.05, c);
        }
    }
    g
}

/// Catedral de cúpulas de colores.
fn domes() -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Plain).block(Vec3::Y * 0.2, V(0.42, 0.2, 0.36), hex(0xc9583e));
    for (k, (x, z, h, r)) in [(0.0f32, 0.0f32, 0.95f32, 0.17f32), (-0.32, 0.2, 0.55, 0.13), (0.32, 0.2, 0.6, 0.13), (-0.3, -0.2, 0.7, 0.12), (0.3, -0.2, 0.66, 0.12)].into_iter().enumerate() {
        g.tex(Tex::Plain);
        post(&mut g, V(x, 0.1, z), r * 0.85, r * 0.7, h, 12, if k == 0 { hex(0xfff3dc) } else { hex(0xd96a4a) });
        post(&mut g, V(x, h, z), r * 0.95, r * 0.95, 0.05, 12, Color::WHITE);
        onion(&mut g, V(x, 0.1 + h, z), r, [hex(0xf0bf3e), hex(0x2f86e8), hex(0x35b06a), hex(0xe5404a), hex(0x8a5ae8)][k]);
    }
    g
}

fn moais() -> Geo {
    let mut g = Geo::new();
    for (x, z, s) in [(-0.35f32, 0.0f32, 1.0f32), (0.1, 0.12, 0.84), (0.46, -0.06, 0.7)] {
        let c = hex(0x9a9288);
        let mut m = Geo::new();
        m.tex(Tex::Rock).rounded_box(V(0.0, 0.2, 0.0), V(0.17, 0.24, 0.12), 0.06, c);
        m.rounded_box(V(0.0, 0.68, 0.02), V(0.135, 0.3, 0.12), 0.05, lighten(c, 0.08));
        m.rounded_box(V(0.0, 0.8, 0.13), V(0.14, 0.035, 0.05), 0.02, c).rounded_box(V(0.0, 0.66, 0.16), V(0.035, 0.12, 0.05), 0.02, c);
        m.rounded_box(V(0.0, 0.48, 0.13), V(0.07, 0.022, 0.03), 0.01, darken(c, 0.25));
        g.append(&m, put(x, -0.04, z, 0.0, s));
    }
    g
}

fn red_rock() -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Rock).surface(40, 10, true, |u, v| {
        let a = -u * TAU;
        let r = (1.0 - v * v * v).max(0.0).sqrt() * (1.0 + 0.05 * (a * 14.0).sin() * (1.0 - v));
        V(a.cos() * r * 1.0, 0.52 * (v * PI / 2.0).sin(), a.sin() * r * 0.5)
    }, |_, n| mix(hex(0xb8432a), hex(0xf0804a), (n.y * 0.9).clamp(0.0, 1.0)));
    g
}

/// Cuerpo de cuadrúpedo: largo, ancho y alto de patas.
fn beast(g: &mut Geo, long: f32, wide: f32, legs: f32, thick: f32, c: Color) {
    g.tex(Tex::Cloth).ellipsoid_res(V(0.0, legs + wide * 0.6, 0.0), V(wide, wide, long), c, 14, 9);
    for (x, z) in [(-1.0f32, -1.0f32), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
        g.capsule(V(x * wide * 0.6, legs + wide * 0.3, z * long * 0.62), V(x * wide * 0.62, thick * 0.7, z * long * 0.66), thick, thick * 0.9, c);
    }
}

fn eyes(g: &mut Geo, at: Vec3, gap: f32, r: f32) {
    for s in [-1.0f32, 1.0] {
        g.tex(Tex::Plain).ball(at + Vec3::X * s * gap, r, COAL);
    }
}

fn bear(c: Color) -> Geo {
    let mut g = Geo::new();
    beast(&mut g, 0.42, 0.24, 0.2, 0.1, c);
    g.ellipsoid_res(V(0.0, 0.5, 0.48), V(0.15, 0.14, 0.17), c, 12, 8).ellipsoid_res(V(0.0, 0.46, 0.63), V(0.075, 0.065, 0.08), lighten(c, 0.3), 10, 7);
    for s in [-1.0f32, 1.0] {
        g.ellipsoid_res(V(s * 0.11, 0.62, 0.42), Vec3::splat(0.045), c, 8, 6);
    }
    g.tex(Tex::Plain).ball(V(0.0, 0.48, 0.7), 0.028, COAL);
    eyes(&mut g, V(0.0, 0.54, 0.61), 0.065, 0.02);
    g
}

fn panda() -> Geo {
    let mut g = Geo::new();
    let w = Color::WHITE;
    g.tex(Tex::Cloth).ellipsoid_res(Vec3::Y * 0.34, V(0.32, 0.36, 0.28), w, 14, 10).ellipsoid_res(V(0.0, 0.84, 0.04), V(0.27, 0.23, 0.23), w, 14, 10);
    for s in [-1.0f32, 1.0] {
        g.ellipsoid_res(V(s * 0.21, 1.03, 0.0), Vec3::splat(0.085), COAL, 9, 6).ellipsoid_res(V(s * 0.1, 0.87, 0.225), V(0.06, 0.075, 0.03), COAL, 9, 6);
        g.capsule(V(s * 0.26, 0.56, 0.05), V(s * 0.16, 0.42, 0.3), 0.09, 0.08, COAL).capsule(V(s * 0.2, 0.1, 0.12), V(s * 0.26, 0.1, 0.36), 0.12, 0.11, COAL);
        g.tex(Tex::Plain).ball(V(s * 0.1, 0.88, 0.255), 0.02, w).tex(Tex::Cloth);
    }
    g.tex(Tex::Plain).ellipsoid_res(V(0.0, 0.79, 0.265), V(0.04, 0.03, 0.03), COAL, 8, 6);
    g.tex(Tex::Wood).capsule(V(0.0, 0.3, 0.38), V(0.12, 0.72, 0.36), 0.025, 0.02, hex(0x6fb84a));
    for k in 0..6 {
        let (x, z) = (-0.7 + 0.18 * (k % 3) as f32, -0.35 - 0.2 * (k / 3) as f32);
        g.capsule(V(x, 0.0, z), V(x + 0.05, 1.1 + 0.2 * dice(k), z), 0.03, 0.02, hex(0x7cc04e));
        g.tex(Tex::Leaf).ellipsoid_res(V(x + 0.05, 1.1, z), V(0.14, 0.12, 0.14), hex(0x5fae3e), 8, 6).tex(Tex::Wood);
    }
    g
}

fn elephant() -> Geo {
    let mut g = Geo::new();
    let c = hex(0x9ba4b2);
    beast(&mut g, 0.42, 0.3, 0.26, 0.1, c);
    g.ellipsoid_res(V(0.0, 0.66, 0.46), V(0.2, 0.21, 0.2), c, 14, 9);
    g.tube_tapered(&[V(0.0, 0.62, 0.62), V(0.0, 0.42, 0.74), V(0.0, 0.2, 0.74), V(0.0, 0.12, 0.84)], |t| 0.075 - 0.04 * t, c);
    for s in [-1.0f32, 1.0] {
        g.append(Geo::new().tex(Tex::Cloth).ellipsoid_res(Vec3::ZERO, V(0.19, 0.22, 0.035), lighten(c, 0.12), 12, 8), Transform::from_xyz(s * 0.3, 0.68, 0.38).with_rotation(Quat::from_rotation_y(-s * 0.5)));
        g.tex(Tex::Plain).capsule(V(s * 0.09, 0.54, 0.6), V(s * 0.12, 0.44, 0.76), 0.025, 0.01, hex(0xfffaf0)).tex(Tex::Cloth);
    }
    eyes(&mut g, V(0.0, 0.7, 0.62), 0.1, 0.022);
    g
}

fn giraffe() -> Geo {
    let mut g = Geo::new();
    let (c, spot) = (hex(0xf6c65a), hex(0xb0682c));
    beast(&mut g, 0.27, 0.15, 0.44, 0.045, c);
    g.capsule(V(0.0, 0.62, 0.2), V(0.0, 1.22, 0.36), 0.085, 0.055, c).ellipsoid_res(V(0.0, 1.27, 0.43), V(0.065, 0.065, 0.13), c, 10, 7);
    for k in 0..16 {
        let (a, z) = (k as f32 * 2.4, -0.2 + 0.4 * dice(k));
        let r = 0.146 * (1.0 - (z / 0.27).powi(2)).max(0.0).sqrt();
        g.ellipsoid_res(V(a.cos() * r, 0.53 + a.sin() * r, z), Vec3::splat(0.032), spot, 7, 5);
    }
    for k in 0..7 {
        let p = V(0.0, 0.68, 0.215).lerp(V(0.0, 1.18, 0.35), k as f32 / 6.0);
        g.ellipsoid_res(p + V(if k % 2 == 0 { 0.055 } else { -0.055 }, 0.0, 0.0), Vec3::splat(0.03), spot, 7, 5);
    }
    for s in [-1.0f32, 1.0] {
        g.capsule(V(s * 0.03, 1.32, 0.38), V(s * 0.035, 1.42, 0.37), 0.012, 0.018, spot);
    }
    eyes(&mut g, V(0.0, 1.3, 0.46), 0.058, 0.016);
    g
}

fn kangaroo() -> Geo {
    let mut g = Geo::new();
    let c = hex(0xc27a48);
    g.tex(Tex::Cloth).ellipsoid_res(V(0.0, 0.42, 0.0), V(0.17, 0.27, 0.19), c, 12, 9).ellipsoid_res(V(0.0, 0.4, 0.08), V(0.12, 0.2, 0.13), hex(0xf0c79a), 10, 8);
    g.capsule(V(0.0, 0.6, 0.04), V(0.0, 0.84, 0.1), 0.09, 0.06, c).ellipsoid_res(V(0.0, 0.92, 0.17), V(0.08, 0.08, 0.13), c, 10, 7);
    g.tube_tapered(&[V(0.0, 0.3, -0.12), V(0.0, 0.1, -0.36), V(0.0, 0.05, -0.72)], |t| 0.085 - 0.06 * t, c);
    for s in [-1.0f32, 1.0] {
        g.ellipsoid_res(V(s * 0.06, 1.05, 0.1), V(0.03, 0.1, 0.02), c, 8, 6);
        g.ellipsoid_res(V(s * 0.14, 0.26, 0.05), V(0.08, 0.16, 0.12), c, 10, 7).capsule(V(s * 0.14, 0.04, -0.05), V(s * 0.14, 0.04, 0.26), 0.045, 0.035, c);
        g.capsule(V(s * 0.12, 0.58, 0.1), V(s * 0.09, 0.46, 0.26), 0.035, 0.028, c);
    }
    eyes(&mut g, V(0.0, 0.95, 0.23), 0.055, 0.018);
    g
}

fn llama() -> Geo {
    let mut g = Geo::new();
    let c = hex(0xfff1dc);
    beast(&mut g, 0.3, 0.2, 0.28, 0.05, c);
    g.capsule(V(0.0, 0.5, 0.22), V(0.0, 0.92, 0.32), 0.1, 0.07, c).ellipsoid_res(V(0.0, 0.98, 0.39), V(0.075, 0.075, 0.12), c, 10, 7);
    for s in [-1.0f32, 1.0] {
        g.capsule(V(s * 0.05, 1.03, 0.32), V(s * 0.055, 1.14, 0.32), 0.022, 0.012, c);
    }
    g.rounded_box(V(0.0, 0.58, -0.02), V(0.19, 0.05, 0.13), 0.04, hex(0xe0407a));
    g.block(V(0.0, 0.635, -0.02), V(0.17, 0.008, 0.03), hex(0xffd23a));
    eyes(&mut g, V(0.0, 1.0, 0.46), 0.05, 0.016);
    g
}

/// La muralla que serpentea por las montañas.
fn wall_of_stone(g: &mut Geo) {
    let pts: Vec<Vec2> = [(96.0, 38.6), (99.0, 40.4), (102.6, 38.8), (106.0, 40.6), (109.6, 39.4), (113.4, 41.0), (117.0, 40.2)].map(project).to_vec();
    let c = hex(0xe2cba0);
    for (k, w) in pts.windows(2).enumerate() {
        let n = 6;
        for j in 0..n {
            let (a, b) = (w[0].lerp(w[1], j as f32 / n as f32), w[0].lerp(w[1], (j + 1) as f32 / n as f32));
            let (m, d) = ((a + b) / 2.0, b - a);
            let y = height(m) + 0.1;
            let q = Quat::from_rotation_y((-d.y).atan2(d.x));
            g.tex(Tex::Plain).block_q(V(m.x, y, m.y), q, V(d.length() / 2.0 + 0.02, 0.17, 0.07), c);
            for s in [-1.0f32, 1.0] {
                g.block_q(V(m.x, y + 0.19, m.y) + q * V(0.0, 0.0, s * 0.055), q, V(d.length() / 5.0, 0.03, 0.014), lighten(c, 0.15));
            }
        }
        let p = w[0];
        g.tex(Tex::Masonry).block(V(p.x, height(p) + 0.2, p.y), V(0.13, 0.3, 0.13), if k % 2 == 0 { c } else { darken(c, 0.06) });
        spire(g.tex(Tex::Tiles), V(p.x, height(p) + 0.5, p.y), 0.21, 0.16, 4, hex(0x4a6a5a));
    }
}

// ---------------------------------------------------------------- Transportes

/// Barquito de vapor con el morro hacia +Z; quien viaja va en la cubierta de proa.
pub fn ship() -> Geo {
    let mut g = Geo::new();
    let hull = |v: f32| (1.0 - (2.0 * v - 1.0).abs().powf(2.6)).max(0.0).powf(0.62);
    // Casco: de popa a proa, con dos bandas de color.
    g.tex(Tex::Plain).surface(14, 16, false, |u, v| {
        let (a, w) = (PI * u, hull(v * 0.93 + 0.05));
        let z = -1.15 + 2.5 * v;
        V(-a.cos() * 0.5 * w, 0.26 - 0.52 * a.sin().max(0.0).powf(0.6) * (0.5 + 0.5 * w) + 0.16 * (v * 2.0 - 1.0).powi(2), z)
    }, |p, _| if p.y > 0.2 { Color::WHITE } else if p.y > -0.02 { hex(0x2468b8) } else { hex(0xc8323c) });
    g.tex(Tex::Wood).surface(2, 16, false, |u, v| {
        let w = hull(v * 0.93 + 0.05);
        V((0.5 - u) * w * 0.96, 0.2 + 0.16 * (v * 2.0 - 1.0).powi(2), -1.15 + 2.5 * v)
    }, |_, _| hex(0xe0ad72));
    g.tex(Tex::Plain).rounded_box(V(0.0, 0.42, -0.5), V(0.3, 0.2, 0.38), 0.06, Color::WHITE).rounded_box(V(0.0, 0.72, -0.42), V(0.2, 0.12, 0.2), 0.04, hex(0xfff3dc));
    g.rounded_box(V(0.0, 0.85, -0.42), V(0.25, 0.025, 0.25), 0.02, hex(0x2468b8));
    for z in [-0.76f32, -0.5, -0.24] {
        for s in [-1.0f32, 1.0] {
            g.ball(V(s * 0.295, 0.45, z), 0.05, hex(0x5fb8e0));
        }
    }
    post(&mut g, V(0.0, 0.82, -0.62), 0.1, 0.11, 0.42, 14, hex(0xe5404a));
    post(&mut g, V(0.0, 1.08, -0.62), 0.115, 0.115, 0.1, 14, Color::WHITE);
    for s in [-1.0f32, 1.0] {
        g.append(Geo::new().tex(Tex::Plain).torus(Vec3::ZERO, 0.09, 0.032, hex(0xff6a3a)), Transform::from_xyz(s * 0.43, 0.3, 0.3).with_rotation(Quat::from_rotation_z(PI / 2.0)));
    }
    g
}

/// Avioneta de cabina abierta, con el morro hacia +Z. La hélice va aparte: `propeller`.
pub fn plane() -> Geo {
    let (body, trim) = (hex(0xffd23a), hex(0xe5404a));
    let mut g = Geo::new();
    // Fuselaje: a lo largo de Z, más gordo delante.
    let r = |v: f32| [0.03, 0.12, 0.19, 0.27, 0.35, 0.38, 0.38, 0.36, 0.3][(v * 8.0).round() as usize];
    g.tex(Tex::Plain).surface(18, 8, true, |u, v| {
        let a = u * TAU;
        V(a.cos() * r(v) * 0.92, a.sin() * r(v) + 0.1 * (1.0 - v), -1.5 + 2.6 * v)
    }, |p, _| if p.z > 0.86 { trim } else { body });
    g.ellipsoid_res(V(0.0, 0.0, 1.08), V(0.27, 0.29, 0.1), hex(0xb8c0cc), 16, 9).ball(V(0.0, 0.0, 1.2), 0.1, trim);
    // Alas dobles con sus montantes.
    for y in [-0.12f32, 0.0] {
        let high = y == 0.0;
        g.rounded_box(V(0.0, if high { 1.12 } else { -0.1 }, 0.42), V(1.62, 0.045, 0.27), 0.04, body);
        for s in [-1.0f32, 1.0] {
            g.rounded_box(V(s * 1.36, if high { 1.12 } else { -0.1 }, 0.42), V(0.15, 0.049, 0.274), 0.04, trim);
        }
    }
    for s in [-1.0f32, 1.0] {
        for z in [0.26f32, 0.58] {
            g.tex(Tex::Metal).capsule(V(s * 1.05, -0.08, z), V(s * 1.05, 1.1, z), 0.022, 0.022, hex(0x6a5a4a));
        }
        g.capsule(V(s * 0.24, 0.22, 0.62), V(s * 0.3, 1.1, 0.5), 0.02, 0.02, hex(0x6a5a4a));
        g.capsule(V(s * 0.2, -0.28, 0.6), V(s * 0.36, -0.56, 0.6), 0.03, 0.03, hex(0x3a3f4a));
        g.torus_oriented(V(s * 0.38, -0.58, 0.6), Quat::from_rotation_z(PI / 2.0), 0.1, 0.05, hex(0x2c3040));
    }
    g.tex(Tex::Plain).rounded_box(V(0.0, 0.14, -1.32), V(0.56, 0.035, 0.18), 0.03, trim).rounded_box(V(0.0, 0.36, -1.36), V(0.035, 0.27, 0.17), 0.03, trim);
    // Parabrisas y borde de la cabina.
    g.append(Geo::new().tex(Tex::Plain).torus(Vec3::ZERO, 0.25, 0.035, hex(0x8a5a34)), Transform::from_xyz(0.0, 0.3, -0.12).with_scale(V(0.95, 1.0, 1.25)));
    g.block_q(V(0.0, 0.44, 0.24), Quat::from_rotation_x(-0.5), V(0.2, 0.11, 0.012), hex(0xbfe6fa));
    g
}

pub fn propeller() -> Geo {
    let mut g = Geo::new();
    for k in 0..3 {
        g.tex(Tex::Wood).rounded_box_q(Quat::from_rotation_z(k as f32 * TAU / 3.0) * V(0.0, 0.3, 0.0), Quat::from_rotation_z(k as f32 * TAU / 3.0), V(0.055, 0.3, 0.018), 0.015, hex(0x8a5a34));
    }
    g
}

/// Avión de línea, para el tráfico de fondo.
pub fn airliner() -> Geo {
    let (body, trim) = (hex(0xffffff), hex(0x2f86e8));
    let mut g = Geo::new();
    g.tex(Tex::Plain).capsule(V(0.0, 0.0, -0.9), V(0.0, 0.0, 0.9), 0.17, 0.2, body);
    g.block(V(0.0, 0.05, 0.0), V(0.198, 0.02, 0.8), trim);
    for s in [-1.0f32, 1.0] {
        g.prism(&[Vec2::new(0.0, 0.3), Vec2::new(s * 1.25, -0.28), Vec2::new(s * 1.25, -0.44), Vec2::new(0.0, -0.18)], 0.045, Transform::from_xyz(0.0, -0.05, 0.0).with_rotation(Quat::from_rotation_x(PI / 2.0)), body);
        g.prism(&[Vec2::new(0.0, -0.8), Vec2::new(s * 0.45, -1.0), Vec2::new(s * 0.45, -1.1), Vec2::new(0.0, -1.02)], 0.035, Transform::from_xyz(0.0, 0.05, 0.0).with_rotation(Quat::from_rotation_x(PI / 2.0)), body);
        g.capsule(V(s * 0.5, -0.14, -0.06), V(s * 0.5, -0.14, 0.2), 0.065, 0.075, trim);
    }
    g.prism(&[Vec2::new(-0.72, 0.1), Vec2::new(-1.05, 0.55), Vec2::new(-1.2, 0.55), Vec2::new(-1.08, 0.1)], 0.04, Transform::from_rotation(Quat::from_rotation_y(-PI / 2.0)), trim);
    g
}

/// Helicóptero sin el rotor: `rotor`.
pub fn helicopter() -> Geo {
    let c = hex(0xe5404a);
    let mut g = Geo::new();
    g.tex(Tex::Plain).ellipsoid(Vec3::Y * -0.05, V(0.46, 0.38, 0.66), c).ellipsoid_res(V(0.0, 0.02, 0.36), V(0.36, 0.28, 0.36), hex(0xbfe6fa), 16, 9);
    g.capsule(V(0.0, 0.0, -0.4), V(0.0, 0.18, -1.45), 0.14, 0.06, c);
    g.rounded_box(V(0.0, 0.34, -1.45), V(0.03, 0.24, 0.12), 0.02, Color::WHITE).rounded_box(V(0.0, 0.16, -1.2), V(0.3, 0.02, 0.09), 0.02, Color::WHITE);
    g.block(V(0.0, -0.1, -0.05), V(0.462, 0.035, 0.42), Color::WHITE);
    g.tex(Tex::Metal);
    for s in [-1.0f32, 1.0] {
        g.capsule(V(s * 0.36, -0.52, -0.5), V(s * 0.36, -0.52, 0.56), 0.04, 0.04, hex(0x3a3f4a));
        for z in [-0.25f32, 0.28] {
            g.capsule(V(s * 0.26, -0.3, z), V(s * 0.36, -0.52, z), 0.025, 0.025, hex(0x3a3f4a));
        }
        // El eje pasa por encima de la cabeza.
        g.capsule(V(s * 0.36, 0.1, -0.25), V(s * 0.05, 2.1, -0.1), 0.03, 0.03, hex(0x3a3f4a));
    }
    g
}

pub fn rotor() -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Metal).cylinder(Vec3::NEG_Y * 0.05, 0.1, 0.12, 0.02, hex(0x3a3f4a));
    for k in 0..4 {
        let q = Quat::from_rotation_y(k as f32 * PI / 2.0);
        g.rounded_box_q(q * V(0.85, 0.03, 0.0), q, V(0.8, 0.02, 0.085), 0.015, if k % 2 == 0 { hex(0x4a5060) } else { hex(0xffc928) });
    }
    g
}

pub fn hot_air() -> Geo {
    let mut g = Geo::new();
    let r = |v: f32| if v < 0.25 { 0.28 + 2.9 * v } else { 1.2 * ((v - 0.44) / 0.56 * PI / 2.0).cos().max(0.0) };
    let color = |p: Vec3| {
        let k = ((p.z.atan2(p.x) / TAU + 1.0) * 12.0) as usize;
        if (2.95..3.4).contains(&p.y) { hex(0xffffff) } else { [hex(0xff5a4f), hex(0xffd23a), hex(0x35b0e8)][k % 3] }
    };
    g.tex(Tex::Cloth).surface(36, 16, true, |u, v| {
        let a = -u * TAU;
        let bulge = r(v) * (1.0 + 0.03 * (a * 12.0).cos().abs());
        V(a.cos() * bulge, 1.95 + v * 2.7, a.sin() * bulge)
    }, |p, _| color(p));
    g.tex(Tex::Wood).rounded_box(Vec3::Y * 0.2, V(0.46, 0.24, 0.46), 0.05, hex(0xc98a4a)).rounded_box(Vec3::Y * 0.44, V(0.5, 0.04, 0.5), 0.03, hex(0x8a5a34));
    for (x, z) in [(-1.0f32, -1.0f32), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
        g.tex(Tex::Metal).tube(&[V(x * 0.42, 0.4, z * 0.42), V(x * 0.24, 2.05, z * 0.24)], 0.02, hex(0x6a5a4a));
        g.tex(Tex::Cloth).ellipsoid_res(V(x * 0.52, 0.12, z * 0.3), V(0.07, 0.12, 0.07), hex(0xe8dcc0), 8, 6);
    }
    g
}

pub fn taxi() -> Geo {
    let c = hex(0xf6c21a);
    let mut g = Geo::new();
    g.tex(Tex::Plain).rounded_box(V(0.0, 0.28, 0.0), V(0.44, 0.18, 0.9), 0.1, c);
    g.rounded_box(V(0.0, 0.56, 0.36), V(0.38, 0.16, 0.03), 0.03, hex(0xbfe6fa));
    g.rounded_box(V(0.0, 0.76, 0.36), V(0.2, 0.06, 0.05), 0.03, hex(0xfff6d8));
    for k in 0..8 {
        for s in [-1.0f32, 1.0] {
            let up = (k % 2) as f32 * 0.05;
            g.block(V(s * 0.445, 0.3 + up, -0.42 + k as f32 * 0.12), V(0.008, 0.025, 0.06), COAL);
        }
    }
    for s in [-1.0f32, 1.0] {
        g.tex(Tex::Lamp).ball(V(s * 0.28, 0.3, 0.88), 0.07, hex(0xfff2c0)).ball(V(s * 0.3, 0.3, -0.88), 0.055, hex(0xff5a4a));
    }
    g.tex(Tex::Metal).rounded_box(V(0.0, 0.16, 0.9), V(0.42, 0.045, 0.04), 0.03, hex(0xd8dfe8));
    wheels(&mut g, 0.52);
    g
}

pub fn locomotive() -> Geo {
    let (c, dark) = (hex(0xd23a34), hex(0x2c3040));
    let mut g = Geo::new();
    g.tex(Tex::Metal).rounded_box(V(0.0, 0.3, 0.0), V(0.42, 0.1, 1.05), 0.04, dark);
    g.tex(Tex::Plain).capsule(V(0.0, 0.64, 0.3), V(0.0, 0.64, 0.9), 0.28, 0.28, c);
    for z in [0.34f32, 0.66, 0.94] {
        g.append(Geo::new().tex(Tex::Metal).torus(Vec3::ZERO, 0.285, 0.02, hex(0xf0bf3e)), Transform::from_xyz(0.0, 0.64, z).with_rotation(Quat::from_rotation_x(PI / 2.0)));
    }
    g.tex(Tex::Metal).lathe(V(0.0, 0.85, 0.85), &[(0.09, 0.0), (0.08, 0.2), (0.16, 0.36), (0.16, 0.42), (0.0, 0.42)], 16, dark);
    g.ellipsoid_res(V(0.0, 0.92, 0.46), V(0.11, 0.12, 0.11), hex(0xf0bf3e), 14, 8);
    g.tex(Tex::Lamp).ball(V(0.0, 0.7, 1.18), 0.09, hex(0xffe27a));
    g.tex(Tex::Metal).prism(&[Vec2::new(-0.4, 0.0), Vec2::new(0.4, 0.0), Vec2::new(0.24, 0.24), Vec2::new(-0.24, 0.24)], 0.16, Transform::from_xyz(0.0, 0.08, 1.12), hex(0xf0bf3e));
    // Cabina abierta con su techo.
    g.tex(Tex::Plain).rounded_box(V(0.0, 0.52, -0.9), V(0.4, 0.2, 0.06), 0.03, c);
    for s in [-1.0f32, 1.0] {
        g.rounded_box(V(s * 0.4, 0.5, -0.45), V(0.03, 0.16, 0.48), 0.03, c);
        for z in [-0.86f32, 0.0] {
            g.tex(Tex::Metal).capsule(V(s * 0.38, 0.6, z), V(s * 0.38, 1.6, z), 0.025, 0.025, hex(0xf0bf3e)).tex(Tex::Plain);
        }
    }
    g.rounded_box(V(0.0, 1.64, -0.43), V(0.5, 0.045, 0.56), 0.04, dark);
    wheels(&mut g, 0.62);
    wheels(&mut g, 0.0);
    g
}

fn wheels(g: &mut Geo, z: f32) {
    for (x, z) in [(-0.44f32, z), (0.44, z), (-0.44, -z), (0.44, -z)] {
        g.tex(Tex::Metal).torus_oriented(V(x, 0.16, z), Quat::from_rotation_z(PI / 2.0), 0.12, 0.05, COAL);
        g.ellipsoid_res(V(x, 0.16, z), V(0.03, 0.09, 0.09), hex(0xd8dfe8), 10, 6);
    }
}

// ---------------------------------------------------------------- Vida

/// Ballena jorobada, con la cabeza hacia +Z.
pub fn whale() -> Geo {
    let mut g = Geo::new();
    let (top, belly) = (hex(0x35557f), hex(0xe6eef5));
    let r = |v: f32| (v * PI).sin().max(0.0).powf(0.7) * (0.5 + 0.5 * v) * 0.42 + 0.02;
    g.tex(Tex::Skin).surface(18, 14, true, |u, v| {
        let a = u * TAU;
        V(a.cos() * r(v), a.sin() * r(v) * 0.86 + 0.35 * (1.0 - v).powi(3), -1.25 + 2.3 * v)
    }, |_, n| if n.y < -0.25 { belly } else { top });
    for s in [-1.0f32, 1.0] {
        g.append(Geo::new().tex(Tex::Skin).ellipsoid_res(V(0.34, 0.0, 0.0), V(0.4, 0.035, 0.13), top, 12, 6), Transform::from_xyz(s * 0.3, -0.12, 0.35).with_rotation(Quat::from_rotation_y(if s > 0.0 { 0.5 } else { PI - 0.5 }) * Quat::from_rotation_z(-0.3)));
        g.append(Geo::new().tex(Tex::Skin).ellipsoid_res(V(0.22, 0.0, 0.0), V(0.28, 0.03, 0.12), top, 12, 6), Transform::from_xyz(0.0, 0.36, -1.28).with_rotation(Quat::from_rotation_y(if s > 0.0 { 0.5 } else { PI - 0.5 })));
        g.tex(Tex::Plain).ball(V(s * 0.32, 0.02, 0.66), 0.035, COAL);
    }
    g
}

/// Un ala de gaviota, desde el cuerpo hacia +X; la otra es la misma girada.
pub fn gull(right: bool) -> Geo {
    let s = if right { 1.0 } else { -1.0 };
    let mut g = Geo::new();
    for up in [1.0f32, -1.0] {
        g.tex(Tex::Plain).surface(6, 2, false, |u, v| {
            let w = 0.13 * (1.0 - u * 0.75);
            V(s * u * 0.62, 0.1 * (u * PI).sin(), 0.05 - 0.14 * u + (v - 0.5) * 2.0 * w * up * s)
        }, |p, _| if p.x.abs() > 0.5 { hex(0x4a5060) } else { Color::WHITE });
    }
    if right {
        g.ellipsoid_res(V(0.0, -0.01, 0.0), V(0.055, 0.055, 0.2), Color::WHITE, 10, 7).ellipsoid_res(V(0.0, 0.0, 0.21), V(0.02, 0.016, 0.05), hex(0xffa62a), 7, 5);
    }
    g
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Cada monumento cabe en su parcela, levanta lo bastante para verse y no cuesta un mundo.
    #[test]
    fn monuments_are_big_but_affordable() {
        let mut total = 0;
        for c in 0..COUNTRIES {
            let g = monument(c);
            let (lo, hi) = g.bounds();
            assert!(hi.y > 1.3 && hi.y < 3.0, "el {c} mide {}", hi.y);
            assert!(lo.x > -1.8 && hi.x < 1.8 && lo.z > -1.8 && hi.z < 1.8, "el {c} se sale: {lo} {hi}");
            assert!(g.vertex_count() < 60_000, "el {c} tiene {} vértices", g.vertex_count());
            total += g.vertex_count();
        }
        println!("{total} vértices en monumentos, {} en curiosidades", curiosities().vertex_count());
        assert!(total < 260_000, "{total}");
    }
}
