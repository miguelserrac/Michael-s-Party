//! Lo que crece y lo que asoma en la isla: vegetación por zonas, peñascos de los acantilados
//! y la selva de las islas del horizonte.
//!
//! Cada planta tiene unas pocas variantes de malla que comparten todas sus copias, así que la
//! tarjeta gráfica las dibuja de una vez; los peñascos van fundidos en una sola malla.

use std::f32::consts::{PI, TAU};

use bevy::prelude::*;

use super::rules::*;
use super::scene::{Random, guardian};
use super::terrain::*;
use crate::geo::*;
use crate::textures::{Tex, wobble};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Plant {
    Palm,
    Tree,
    Pine,
    Bush,
    Fern,
    /// Mata de hojas anchas, de selva.
    Broad,
    Flowers,
    Tuft,
    Rock,
    Ember,
    Coral,
}

impl Plant {
    /// Variantes de malla de cada planta.
    pub const KINDS: usize = 4;

    pub fn name(self) -> &'static str {
        match self {
            Plant::Palm => "isla-palmera",
            Plant::Tree => "isla-arbol",
            Plant::Pine => "isla-pino",
            Plant::Bush => "isla-arbusto",
            Plant::Fern => "isla-helecho",
            Plant::Broad => "isla-hojas",
            Plant::Flowers => "isla-flores",
            Plant::Tuft => "isla-hierba",
            Plant::Rock => "isla-roca",
            Plant::Ember => "isla-ascua",
            Plant::Coral => "isla-coral",
        }
    }

    /// Lo que levanta del suelo con tamaño 1.
    fn tall(self) -> f32 {
        match self {
            Plant::Palm => 2.2,
            Plant::Tree => 1.9,
            Plant::Pine => 2.0,
            Plant::Bush | Plant::Fern | Plant::Broad => 0.55,
            Plant::Rock | Plant::Ember => 0.4,
            _ => 0.25,
        }
    }

    pub fn build(self, k: usize) -> Geo {
        let s = k as f32 * 2.3 + 0.7;
        let green = [hex(0x4c9c38), hex(0x5fae3a), hex(0x3f8f42), hex(0x79b63e)][k % 4];
        match self {
            Plant::Palm => palm(0.25 + 0.2 * k as f32, s),
            Plant::Tree => tree(green, s),
            Plant::Pine => pine([hex(0x2f8450), hex(0x3a8f4c), hex(0x2c7a55), hex(0x4b9a48)][k % 4], s),
            Plant::Bush => bush(green, s),
            Plant::Fern => fern(mix(green, hex(0x8fd04a), 0.35), s, 0.16, 11),
            Plant::Broad => fern(mix(green, hex(0x2f8a4a), 0.4), s, 0.34, 8),
            Plant::Flowers => flowers([hex(0xff5f8f), hex(0xffd23a), hex(0xfff6ee), hex(0xb984ff)][k % 4], s),
            Plant::Tuft => tuft(mix(green, hex(0xb5d84e), 0.4), s),
            Plant::Rock => boulder(Tex::Plain, hex(0x9a8e80), s),
            Plant::Ember => boulder(Tex::Basalt, hex(0x6a5a5c), s),
            Plant::Coral => coral([hex(0xff8f7a), hex(0xffc46a), hex(0xd98ae0), hex(0x7fd6c0)][k % 4], s),
        }
    }
}

/// Tronco sencillo de siete caras.
fn stem(g: &mut Geo, pts: &[Vec3], r: impl Fn(f32) -> f32, c: Color) {
    let n = pts.len() - 1;
    g.tex(Tex::Bark).surface(7, n, true, |u, v| { let i = (v * n as f32).round() as usize; let a = -u * TAU; pts[i] + Vec3::new(a.cos(), 0.0, a.sin()) * r(v) }, |_, _| c);
}

/// Hoja arqueada con las dos caras: `along` da el nervio y `wide`, el semiancho en cada punto.
fn blade(g: &mut Geo, along: impl Fn(f32) -> Vec3, side: Vec3, wide: impl Fn(f32) -> f32, sag: f32, nv: usize, c: impl Fn(f32) -> Color) {
    let root = along(0.0);
    let reach = along(1.0).distance(root).max(0.01);
    for up in [1.0, -1.0] {
        g.surface(
            2,
            nv,
            false,
            |u, v| {
                let x = (u - 0.5) * 2.0;
                along(v) + side * (up * x * wide(v)) - Vec3::Y * (x.abs() * sag * wide(v) + 0.004 * (1.0 - up))
            },
            |p, _| { let k = (p.distance(root) / reach).min(1.0); if up > 0.0 { c(k) } else { darken(c(k), 0.25) } },
        );
    }
}

/// Palma: un nervio arqueado del que cuelgan foliolos a los dos lados, con sus dos caras.
fn frond(g: &mut Geo, spine: impl Fn(f32) -> Vec3, side: Vec3, wide: f32, n: usize, c: Color) {
    let (tip, root) = (lighten(mix(c, hex(0xc8dc50), 0.3), 0.06), darken(c, 0.32));
    for k in 0..n * 2 {
        let s = if k % 2 == 0 { 1.0 } else { -1.0 };
        let t = 0.12 + 0.86 * (k / 2) as f32 / (n - 1) as f32;
        let (p, q) = (spine(t), spine((t + 0.075).min(1.0)));
        let along = (q - p).normalize_or(Vec3::Y);
        let long = wide * (t * PI * 0.86 + 0.25).sin().max(0.12);
        let end = p + (side * s * 0.9 + along * 0.62 - Vec3::Y * 0.42) * long;
        for up in [s, -s] {
            g.surface(1, 1, false, |u, v| {
                let along = if up > 0.0 { u } else { 1.0 - u };
                let base = p.lerp(q, along);
                base.lerp(end + (q - p) * (along - 0.5) * 0.25, v)
            }, |x, _| if x.distance(end) < long * 0.5 { tip } else { root });
        }
    }
}

/// Palmera de tronco curvado y copa de palmas que caen por las puntas.
fn palm(lean: f32, s: f32) -> Geo {
    let mut g = Geo::new();
    let pts: Vec<Vec3> = (0..=7).map(|i| { let t = i as f32 / 7.0; Vec3::new(lean * t * t, t * 1.8 - 0.1, 0.1 * (t * 3.0 + s).sin() * t) }).collect();
    stem(&mut g, &pts, |t| 0.065 + 0.05 * (1.0 - t).powi(4) + 0.008 * (t * 40.0).sin(), hex(0xbf9468));
    let top = pts[7];
    g.tex(Tex::Velvet);
    for i in 0..13 {
        let a = i as f32 / 13.0 * TAU + s + 0.25 * (i as f32 * 2.1).sin();
        let d = Vec3::new(a.cos(), 0.0, a.sin());
        let high = i % 3 == 0;
        let (len, droop, rise) = (0.98 + 0.16 * (i as f32 * 1.7 + s).sin(), if high { 0.42 } else { 0.85 }, if high { 0.62 } else { 0.4 });
        let green = mix(hex(0x3d9440), hex(0x86c644), 0.5 + 0.5 * (i as f32 * 1.9 + s).sin());
        let spine = |t: f32| top + d * (len * (t - 0.18 * t * t * t)) + Vec3::Y * (rise * (t * PI * 0.8).sin() - droop * t * t);
        frond(&mut g, spine, Vec3::new(-a.sin(), 0.0, a.cos()), 0.34, 9, green);
    }
    for i in 0..3 {
        let a = i as f32 * 2.1 + s;
        g.tex(Tex::Bark).ellipsoid_res(top + Vec3::new(a.cos() * 0.09, -0.08, a.sin() * 0.09), Vec3::splat(0.07), hex(0x7d5230), 8, 6);
    }
    g
}

/// Masa de hojas con bultos, oscura por debajo y clara por arriba.
fn lobe(g: &mut Geo, at: Vec3, r: Vec3, c: Color, s: f32, nu: usize, nv: usize) {
    g.tex(Tex::Leaf).surface(
        nu,
        nv,
        true,
        |u, v| {
            let d = sphere_dir(u, v);
            let lump = (d.x * 6.0 + s).sin() * (d.y * 5.0 + s * 1.7).cos() + (d.z * 7.0 + s * 2.3).sin() * (d.x * 4.0 - d.y * 3.0).cos();
            at + d * r * (1.0 + 0.11 * lump)
        },
        |p, n| {
            let k = (0.45 + 0.5 * n.y + 0.12 * (p.y - at.y) / r.y).clamp(0.0, 1.0);
            mix(darken(c, 0.5), lighten(mix(c, hex(0xc8dc50), 0.25), 0.05), k)
        },
    );
}

/// Árbol de selva: tronco con raíces y una copa ancha de muchas masas de hojas.
fn tree(c: Color, s: f32) -> Geo {
    let mut g = Geo::new();
    let w = |k: f32| (s * k).sin();
    let bark = hex(0x8f6a4a);
    let fork = Vec3::new(0.08 * w(1.0), 0.8, 0.07 * w(2.0));
    stem(&mut g, &[Vec3::NEG_Y * 0.12, Vec3::Y * 0.08, Vec3::new(0.02, 0.35, 0.0), fork, fork + Vec3::Y * 0.4], |t| 0.1 + 0.12 * (1.0 - t).powi(5), bark);
    for i in 0..6 {
        let a = i as f32 / 6.0 * TAU + s;
        let out = Vec3::new(a.cos() * 0.52, 1.02 + 0.13 * w(i as f32 + 3.0), a.sin() * 0.52);
        if i % 2 == 0 {
            stem(&mut g, &[fork - Vec3::Y * 0.1, out - Vec3::Y * 0.08], |t| 0.06 - 0.03 * t, bark);
        }
        let r = 0.36 + 0.06 * w(i as f32 * 1.3 + 1.0);
        lobe(&mut g, out, Vec3::new(r, r * 0.72, r), mix(c, hex(0x9fcb45), 0.22 * (i % 3) as f32 / 2.0), s + i as f32, 11, 7);
    }
    for i in 0..3 {
        let a = i as f32 / 3.0 * TAU + s * 1.7;
        lobe(&mut g, Vec3::new(a.cos() * 0.25, 1.38 + 0.07 * w(i as f32), a.sin() * 0.25), Vec3::new(0.38, 0.3, 0.38), lighten(c, 0.05), s * 2.0 + i as f32, 12, 8);
    }
    g.finer(1.8);
    g
}

fn pine(c: Color, s: f32) -> Geo {
    let mut g = Geo::new();
    stem(&mut g, &[Vec3::NEG_Y * 0.1, Vec3::Y * 0.5], |t| 0.1 - 0.03 * t, hex(0x7b5a3c));
    g.tex(Tex::Leaf);
    for i in 0..5 {
        let k = i as f32;
        let (y, r, h) = (0.32 + k * 0.3, 0.52 - k * 0.088, 0.52 - k * 0.03);
        g.surface(
            16,
            4,
            true,
            |u, v| {
                let a = -u * TAU;
                let (rr, yy) = [(r * 0.25, 0.1), (r, 0.0), (r * 0.72, h * 0.3), (r * 0.34, h * 0.68), (0.0, h)][(v * 4.0).round() as usize];
                // Una rama sí y otra no: las puntas cuelgan.
                let tip = if (u * 16.0).round() % 2.0 == 0.0 { 1.0 } else { 0.76 };
                let edge = rr / r;
                Vec3::new((a + 0.3 * k).cos() * rr * (1.0 + (tip - 1.0) * edge), y + yy - 0.1 * edge * (tip - 0.76) * 4.0 + 0.02 * (s + a * 3.0).sin(), (a + 0.3 * k).sin() * rr * (1.0 + (tip - 1.0) * edge))
            },
            |p, _| mix(darken(c, 0.42), lighten(c, 0.12), ((p.xz().length() / r) * 0.8 + 0.1 * k).clamp(0.0, 1.0)),
        );
    }
    g.finer(1.6);
    g
}

fn bush(c: Color, s: f32) -> Geo {
    let mut g = Geo::new();
    for i in 0..4 {
        let a = i as f32 * 1.7 + s;
        let r = 0.23 + 0.07 * (s + i as f32 * 2.0).sin();
        lobe(&mut g, Vec3::new(a.cos() * 0.2, r * 0.7, a.sin() * 0.2), Vec3::new(r, r * 0.88, r), mix(c, hex(0xa8d048), 0.2 * (i % 2) as f32), s + i as f32, 9, 6);
    }
    g.finer(1.7);
    g
}

/// Roseta de hojas arqueadas: estrechas son un helecho y anchas, una planta de selva.
fn fern(c: Color, s: f32, wide: f32, n: usize) -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Velvet);
    for i in 0..n {
        let a = i as f32 / n as f32 * TAU + s;
        let d = Vec3::new(a.cos(), 0.0, a.sin());
        let (len, high) = (0.5 + 0.1 * (i as f32 * 2.7 + s).sin(), if i % 2 == 0 { 0.5 } else { 0.32 });
        blade(
            &mut g,
            |t| d * (len * t) + Vec3::Y * (high * (t * PI * 0.72).sin() - 0.18 * t * t),
            Vec3::new(-a.sin(), 0.0, a.cos()),
            |t| wide * len * (t * PI * 0.95 + 0.1).sin().max(0.0) * if wide < 0.2 && (t * 8.0).round() % 2.0 == 1.0 { 0.62 } else { 1.0 },
            0.5,
            8,
            |k| mix(darken(c, 0.45), lighten(c, 0.1), k),
        );
    }
    g
}

fn flowers(c: Color, s: f32) -> Geo {
    let mut g = tuft(hex(0x6fb340), s);
    for i in 0..7 {
        let a = i as f32 * 2.4 + s;
        let r = 0.12 * (i as f32).sqrt();
        let top = Vec3::new(a.cos() * r, 0.2 + 0.08 * (a * 1.3).sin().abs(), a.sin() * r);
        g.tex(Tex::Plain).surface(10, 1, true, |u, v| { let b = -u * TAU; let q = (1.0 - v) * if (u * 10.0).round() % 2.0 == 0.0 { 0.075 } else { 0.042 }; top + Vec3::new(b.cos() * q, 0.03 * (1.0 - v), b.sin() * q) }, |_, _| c);
        g.ellipsoid_res(top + Vec3::Y * 0.012, Vec3::splat(0.022), hex(0xffc22e), 6, 4);
    }
    g
}

fn tuft(c: Color, s: f32) -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Velvet);
    for i in 0..9 {
        let a = i as f32 * 2.4 + s;
        let d = Vec3::new(a.cos(), 0.0, a.sin());
        let h = 0.24 + 0.08 * (a * 1.9).sin();
        blade(&mut g, |t| d * (0.05 + 0.15 * t * t) + Vec3::Y * h * t, Vec3::new(-a.sin(), 0.0, a.cos()), |t| 0.028 * (1.0 - t), 0.0, 2, |k| mix(darken(c, 0.35), lighten(c, 0.12), k));
    }
    g
}

/// Bloque de roca de cantos romos: medio caja, medio bola, con caras algo torcidas.
fn block(g: &mut Geo, at: Transform, half: Vec3, tex: Tex, c: Color, s: f32) {
    let mut b = Geo::new();
    b.tex(tex).surface(
        12,
        8,
        true,
        |u, v| {
            let d = sphere_dir(u, v);
            let q = d.abs().powf(0.42) * d.signum();
            let bump = 1.0 + 0.09 * (q.x * 3.1 + s).sin() * (q.y * 2.7 + s * 1.3).cos() + 0.07 * (q.z * 4.3 + s * 2.1).sin();
            q * half * bump
        },
        |_, n| {
            // Musgo por arriba y sombra por debajo.
            let pale = c.to_linear().red;
            let stone = mix(c, hex(0xcdb596), pale * (0.3 + 0.3 * (s * 5.0).sin()));
            if n.y > 0.0 { mix(lighten(stone, 0.12), hex(0xb4dc78), smooth(0.8, 1.0, n.y) * 0.4 * smooth(0.14, 0.2, pale)) } else { darken(stone, 0.35 * -n.y) }
        },
    );
    g.append(&b, at);
}

fn boulder(tex: Tex, c: Color, s: f32) -> Geo {
    let mut g = Geo::new();
    block(&mut g, Transform::from_xyz(0.0, 0.18, 0.0).with_rotation(Quat::from_euler(EulerRot::XYZ, 0.25 * s.sin(), s, 0.2 * (s * 1.7).cos())), Vec3::new(0.42, 0.3, 0.36), tex, c, s);
    if s.sin() > 0.0 {
        block(&mut g, Transform::from_xyz(0.42, 0.08, 0.16).with_rotation(Quat::from_rotation_y(s * 2.0)), Vec3::new(0.2, 0.15, 0.18), tex, c, s + 1.0);
    }
    g
}

/// Ramas de coral que asoman a ras de agua.
fn coral(c: Color, s: f32) -> Geo {
    let mut g = Geo::new();
    for i in 0..6 {
        let a = i as f32 * 2.4 + s;
        let r = 0.12 * (i as f32).sqrt();
        g.tex(Tex::Plain).ellipsoid_res(Vec3::new(a.cos() * r, 0.03, a.sin() * r), Vec3::new(0.12, 0.12 + 0.05 * (a * 2.0).sin(), 0.12), mix(c, hex(0x2f8f98), 0.35), 8, 5);
    }
    g
}

pub struct Sprout {
    pub kind: Plant,
    pub variant: usize,
    pub at: Transform,
}

/// Reparto fijo de la vegetación: la isla es siempre la misma.
pub fn garden() -> Vec<Sprout> {
    let mut r = Random(11);
    let trail: Vec<(Vec3, Vec3)> = (0..=GOAL * 2).map(|i| isle(i as f32 / 2.0)).map(|q| (q, outward(q))).collect();
    let busy = [(isle(CLIFF as f32 + 0.5), 3.6), (isle(WALL as f32 + 0.62), 3.4), (dragon_den().0, 6.0), (guardian().0, 3.0), (isle(RIVER as f32 + 0.5), 4.0)];
    let idols = [23, 68].map(|n| { let p = isle(n as f32); p - outward(p) * 1.95 });
    let mut out: Vec<(Sprout, f32)> = Vec::new();
    // Primero lo grande, por la isla entera; luego lo menudo rellena los huecos.
    for (count, tries, big) in [(330, 12000, true), (760, 9000, false)] {
        let full = out.len() + count;
        for _ in 0..tries {
            if out.len() >= full {
                break;
            }
            let p = Vec2::new(r.range(-37.0, 36.0), r.range(-37.0, 42.0));
            let (dice, spin, size, coin) = (r.next(), r.next() * TAU, r.next(), r.next());
            let y = height(p);
            if y < 0.45 {
                continue;
            }
            let (free, shade) = (clearance(p), grove(p));
            if free < if big { 2.3 } else { 1.55 } || ash(p) > 0.05 || p.distance(HUB) < if big && p.y > HUB.y - 3.0 { 8.8 } else { 5.4 } || off_stream(p) < 0.5 {
                continue;
            }
            let at = Vec3::new(p.x, y, p.y);
            let steep = steepness(p);
            if steep > if big { 0.9 } else { 1.5 } || busy.iter().any(|(q, d)| q.xz().distance(p) < *d) || idols.iter().any(|q| q.xz().distance(p) < 1.5) {
                continue;
            }
            let wet = off_stream(p) < 2.6;
            let kind = if big {
                // Claros y espesuras: donde no hay sombra, casi no nacen árboles.
                if coin > 0.25 + 0.75 * shade {
                    continue;
                }
                let palms = smooth(6.5, 2.0, y);
                match dice {
                    d if d < 0.12 + 0.72 * palms => Plant::Palm,
                    d if y > 7.0 && p.y < 2.0 && d < 0.62 => Plant::Pine,
                    _ if y < 1.3 => Plant::Palm,
                    _ => Plant::Tree,
                }
            } else {
                match dice {
                    d if y < 1.5 => if d < 0.4 { Plant::Tuft } else if d < 0.7 { Plant::Rock } else { Plant::Broad },
                    d if wet || shade > 0.5 => if d < 0.36 { Plant::Fern } else if d < 0.62 { Plant::Broad } else if d < 0.85 { Plant::Bush } else if d < 0.93 { Plant::Rock } else { Plant::Flowers },
                    d => if d < 0.34 { Plant::Tuft } else if d < 0.62 { Plant::Flowers } else if d < 0.82 { Plant::Bush } else if d < 0.9 { Plant::Fern } else { Plant::Rock },
                }
            };
            let scale = match kind {
                Plant::Palm => 1.6 + 0.8 * size,
                Plant::Tree => 1.6 + 0.9 * size,
                Plant::Pine => 1.4 + 0.9 * size,
                Plant::Rock => 0.7 + 1.1 * size * size,
                Plant::Fern | Plant::Broad => 1.1 + 0.8 * size,
                _ => 1.2 + 0.7 * size,
            };
            // Nada que asome por encima de la línea entre la cámara y una casilla.
            let top = y + kind.tall() * scale;
            let hides = trail.iter().any(|(q, o)| {
                let d = at - *q;
                let ahead = d.dot(*o);
                ahead > 0.2 && ahead < 12.0 && top > q.y + 0.2 + 0.52 * ahead && (d - *o * ahead).xz().length() < 2.1 + 0.06 * ahead + if kind == Plant::Palm { 0.7 * scale } else { 0.0 }
            });
            let room = match kind { Plant::Palm | Plant::Tree | Plant::Pine => 0.85 * scale, _ => 0.42 * scale };
            if hides || out.iter().any(|(t, w)| t.at.translation.xz().distance(p) < if big { room.max(*w) } else { room.min(0.7) }) {
                continue;
            }
            let sink = if kind == Plant::Rock { 0.1 } else { 0.05 + 0.12 * steep };
            out.push((Sprout { kind, variant: (dice * 97.0) as usize % Plant::KINDS, at: Transform::from_translation(at - Vec3::Y * sink).with_rotation(Quat::from_rotation_y(spin)).with_scale(Vec3::splat(scale)) }, room));
        }
    }
    let mut out: Vec<Sprout> = out.into_iter().map(|s| s.0).collect();
    // Palmeras y matas en los farallones, y rocas y corales a ras de agua.
    let mut shore = 0;
    for _ in 0..9000 {
        let p = Vec2::new(r.range(-44.0, 60.0), r.range(-44.0, 44.0));
        let (y, spin, size, variant) = (height(p), r.next() * TAU, r.next(), (r.next() * 97.0) as usize % Plant::KINDS);
        let stack = y > 0.9 && p.x.abs() > 36.0 || p.y > 27.0 && p.x > 5.0 && y > 0.9 || p.y < -36.0 && y > 0.9;
        let (kind, scale) = if stack && steepness(p) < 1.0 && ash(p) < 0.05 {
            if size > 0.55 { (Plant::Palm, 1.3 + size) } else { (Plant::Broad, 1.2 + size) }
        } else if (-0.7..0.1).contains(&y) && shore < 150 && clearance(p) > 2.3 && off_stream(p) > 0.6 && ash(p) < 0.4 {
            shore += 1;
            // Las rocas, pegadas a la orilla; mar adentro, coral.
            let near = (0..8).any(|k| height(p + Vec2::from_angle(k as f32 * TAU / 8.0) * 1.8) > 0.3);
            if size > 0.5 && near { (Plant::Rock, 0.8 + 2.4 * (size - 0.5)) } else { (Plant::Coral, 1.0 + size) }
        } else {
            continue;
        };
        if out.iter().any(|t| t.at.translation.xz().distance(p) < 0.6 * scale) {
            continue;
        }
        let base = if kind == Plant::Coral { -0.05 } else { y - 0.12 };
        out.push(Sprout { kind, variant, at: Transform::from_xyz(p.x, base, p.y).with_rotation(Quat::from_rotation_y(spin)).with_scale(Vec3::splat(scale)) });
    }
    // Rocas quemadas en la falda del volcán y junto a la gruta.
    for i in 0..46 {
        let p = VOLCANO + Vec2::from_angle(r.next() * TAU) * r.range(8.0, 15.0);
        let y = height(p);
        if y > 0.2 && clearance(p) > 2.2 && p.distance(CAVE.xz()) > 9.5 {
            out.push(Sprout { kind: Plant::Ember, variant: i % Plant::KINDS, at: Transform::from_xyz(p.x, y - 0.15, p.y).with_rotation(Quat::from_rotation_y(r.next() * TAU)).with_scale(Vec3::splat(r.range(0.8, 2.6))) });
        }
    }
    // La boca del barranco, despejada: ahí se estrella la bola del dragón.
    out.retain(|t| !super::chase::in_the_way(t.at.translation.xz(), 0.5 * t.at.scale.x, t.at.translation.y + t.kind.tall() * t.at.scale.x));
    out
}

/// Los acantilados: pilares de bloques apilados contra las paredes del relieve, con hiedra
/// que cuelga del borde.
pub fn crags() -> Geo {
    let mut g = Geo::new();
    let mut r = Random(77);
    let step = 0.95;
    for j in 0..98 {
        for i in 0..96 {
            let p = Vec2::new(-43.0 + i as f32 * step, -43.0 + j as f32 * step) + Vec2::new(r.range(-0.4, 0.4), r.range(-0.4, 0.4));
            let (a, b, c) = (r.next(), r.next(), r.next());
            let y = height(p);
            if y < -0.5 || ash(p) > 0.03 {
                continue;
            }
            let up = slope(p);
            if up.length() < 1.5 {
                continue;
            }
            let dir = up.normalize();
            let (top, low) = (height(p + dir * 1.1), height(p - dir * 1.1));
            let tall = top - low.max(-0.7);
            // Solo en mitad de la pared, para que asomen sin comerse el llano de arriba.
            if tall < 1.5 || y < low + 0.2 * tall || y > top - 0.12 * tall {
                continue;
            }
            let free = clearance(p);
            let wide = (0.62 + 0.42 * a).min(free - 1.45);
            if wide < 0.42 || off_stream(p) < wide * 0.7 + 0.1 {
                continue;
            }
            if super::chase::in_the_way(p, wide, top) {
                continue;
            }
            let turn = Quat::from_rotation_y((-dir.x).atan2(-dir.y) + (b - 0.5) * 0.7);
            let n = (tall / 2.1).ceil().max(1.0) as usize;
            let mut base = low.max(-0.7) - 0.35;
            let full = top - 0.12 - 0.4 * c - base;
            for k in 0..n {
                let h = full / n as f32 * (1.0 + 0.24 * ((b * 9.0 + k as f32 * 2.0).sin()));
                // Cada piso se retranquea un poco sobre el de abajo.
                let back = dir * (0.16 * k as f32 + 0.12 * (a * 7.0 + k as f32).sin() - 0.1);
                let q = p + back;
                block(&mut g, Transform::from_xyz(q.x, base + h * 0.5, q.y).with_rotation(turn * Quat::from_rotation_z(0.05 * (c * 9.0 + k as f32).sin())), Vec3::new(wide * (1.0 - 0.06 * k as f32), h * 0.56, wide * 0.8), Tex::Rock, hex(0xfff0dc), a * 20.0 + k as f32);
                base += h * 0.97;
            }
            if c < 0.2 {
                let long = 0.5 + 0.9 * b;
                let q = p - dir * wide * 0.78;
                lobe(&mut g, Vec3::new(q.x, top - 0.2 - long * 0.5, q.y), Vec3::new(0.32, long * 0.62, 0.3), hex(0x5aa03a), a * 9.0, 8, 6);
            }
        }
    }
    // Más de la mitad de cada bloque está metida en la ladera.
    g.cull(|t| !buried(t) && !sunk(t));
    g
}

/// Islas del horizonte: un anillo de selva con su playa, con pasos abiertos al mar.
fn rim(a: f32) -> (f32, f32) {
    let q = Vec2::from_angle(a) * 24.0;
    let near = 128.0 + 26.0 * wobble(q, 91) + 9.0 * wobble(q * 3.1, 92);
    let wide = 34.0 * smooth(-0.42, 0.1, wobble(q * 1.25, 93) + 0.15 * (a * 2.0).cos());
    (near, wide)
}

/// Copas de los árboles del horizonte: cúpulas apretadas de distinto tamaño, de 0 a 1.
fn canopy(p: Vec2) -> f32 {
    let c = p / 5.2;
    let cell = c.floor();
    let mut best: f32 = 0.0;
    for (i, j) in (-1..=1).flat_map(|j| (-1..=1).map(move |i| (i, j))) {
        let o = cell + Vec2::new(i as f32, j as f32);
        let h = |s: f32| ((o.x * 12.71 + o.y * 31.17 + s).sin() * 437.58).rem_euclid(1.0);
        let m = o + Vec2::new(0.2 + 0.6 * h(0.0), 0.2 + 0.6 * h(3.0));
        best = best.max((1.0 - (c.distance(m) / 0.7).powi(2)).max(0.0).sqrt() * (0.6 + 0.4 * h(5.0)));
    }
    best
}

pub fn atoll() -> Geo {
    let mut g = Geo::new();
    let n = 1000;
    let strip = |g: &mut Geo, nv: usize, f: &dyn Fn(f32, f32) -> Vec3| {
        g.surface(n, nv, true, |u, v| f(u * TAU, v), |_, _| Color::WHITE);
    };
    // Playa: del agua a los primeros árboles.
    g.tex(Tex::Sand);
    strip(&mut g, 3, &|a, v| {
        let (near, wide) = rim(a);
        let k = (wide / 12.0).min(1.0);
        let d = Vec2::from_angle(a) * (near + 7.0 * v * k);
        Vec3::new(d.x, -0.6 + 1.9 * v.powf(0.7) * k, d.y)
    });
    // Copas: cúpulas de distinto tamaño, más altas hacia el interior y con algún cerro.
    let mut wood = Geo::new();
    wood.tex(Tex::Leaf);
    strip(&mut wood, 34, &|a, v| {
        let (near, wide) = rim(a);
        let k = (wide / 14.0).min(1.0);
        let r = near + 5.0 * k + wide * v;
        let d = Vec2::from_angle(a) * r;
        let dome = canopy(d);
        let hill = 9.0 * smooth(0.12, 0.42, wobble(d * 0.32, 94)) + 4.0 * (v * PI).sin();
        let edge = smooth(0.0, 0.06, v) * smooth(1.0, 0.94, v);
        Vec3::new(d.x, -1.0 + (2.2 + hill * (v * PI).sin() + 4.6 * dome) * k * edge, d.y)
    });
    wood.paint(|p, n| {
        let c = mix(hex(0x3f8a3a), hex(0x86b84a), 0.5 + 0.9 * wobble(p.xz() * 0.9, 95));
        mix(darken(c, 0.62), lighten(c, 0.06), smooth(0.15, 0.85, canopy(p.xz())) * smooth(0.0, 0.6, n.y))
    });
    g.append(&wood, Transform::IDENTITY);
    g.cull(|t| !sunk(t));
    g
}

/// Bajío turquesa y espuma alrededor de las islas del horizonte.
pub fn shallows() -> Geo {
    let mut g = Geo::new();
    g.surface(400, 4, true, |u, v| {
        let a = u * TAU;
        let (near, wide) = rim(a);
        let d = Vec2::from_angle(a) * (near + 1.4 - 17.0 * (1.0 - v) * (wide / 12.0).min(1.0));
        Vec3::new(d.x, 0.05, d.y)
    }, |_, _| Color::WHITE);
    g.weigh(|p, _| {
        let a = p.z.atan2(p.x);
        let (near, wide) = rim(a);
        let away = (near - p.xz().length()) / 15.6;
        let k = (wide / 12.0).min(1.0);
        Vec4::new((1.0 - k * (1.0 - away)).clamp(0.0, 1.0), 0.0, k * smooth(0.22, 0.0, away), 0.0)
    });
    g
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn island_is_lush_and_keeps_the_path_clear() {
        let g = garden();
        let count = |k: &[Plant]| g.iter().filter(|p| k.contains(&p.kind)).count();
        let trees = count(&[Plant::Palm, Plant::Tree, Plant::Pine]);
        println!("{trees} árboles de {}: {} palmeras, {} pinos", g.len(), count(&[Plant::Palm]), count(&[Plant::Pine]));
        assert!((180..=460).contains(&trees), "{trees} árboles");
        assert!(count(&[Plant::Palm]) > 50 && count(&[Plant::Tree]) > 50 && count(&[Plant::Pine]) > 8);
        assert!(count(&[Plant::Fern, Plant::Broad]) > 60 && count(&[Plant::Flowers, Plant::Bush]) > 100 && count(&[Plant::Rock]) > 40);
        for p in &g {
            assert!(clearance(p.at.translation.xz()) > 1.5, "{:?} encima del camino", p.kind);
        }
    }

    /// Muchas copias de mallas pequeñas: la selva entera cabe de sobra en 60 imágenes por segundo.
    #[test]
    fn vegetation_is_cheap_to_draw() {
        let cost = |k: Plant| k.build(1).vertex_count();
        let all: usize = garden().iter().map(|p| cost(p.kind)).sum();
        let fixed = crags().vertex_count() + atoll().vertex_count();
        println!("{all} vértices de plantas y {fixed} de roca y horizonte");
        assert!(all < 900_000 && fixed < 420_000, "{all} y {fixed}");
    }
}
