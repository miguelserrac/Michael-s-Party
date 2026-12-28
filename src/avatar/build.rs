//! Construye la malla de un avatar a partir de su `AvatarSpec`.
//!
//! Un avatar mide ~1,8 unidades (casi cuatro cabezas), apoya los pies en `y = 0` y mira
//! hacia `+Z`. La cara se pinta aparte, en `face`.

use std::f32::consts::{PI, TAU};

use bevy::prelude::*;

use super::anim::{AvatarAnim, AvatarParts, Face};
use super::face;
use super::spec::*;
use crate::geo::*;
use crate::kit::Kit;
use crate::textures::Tex;

/// Semiejes de la cabeza.
pub const HEAD: Vec3 = Vec3::new(0.205, 0.24, 0.215);
/// Peinados y complementos se modelan sobre esta cabeza y se ajustan a la real.
const BASE: Vec3 = Vec3::new(0.345, 0.36, 0.33);
pub const HIP: f32 = 0.76;
/// Del cuello al centro de la cabeza.
const HEAD_UP: f32 = 0.29;
const NECK: f32 = 0.47;
const SHOULDER: Vec3 = Vec3::new(0.187, 0.378, 0.0);
const UPPER_ARM: f32 = 0.225;
const THIGH: f32 = 0.35;
const SHIN: f32 = 0.31;
const LEG_X: f32 = 0.092;
/// Altura aproximada de la coronilla con escala 1.
pub const TOP: f32 = 1.80;

const INK: Color = hex(0x2a2024);

/// Prendas de cada color de ropa.
#[derive(Clone, Copy, PartialEq)]
enum Top {
    Tee,
    /// Camiseta con franja en el pecho.
    Band,
    Stripes,
    Hoodie,
    /// Chaqueta abierta sobre camiseta clara.
    Jacket,
}

#[derive(Clone, Copy, PartialEq)]
enum Bottom {
    Long,
    Shorts,
    Skirt,
}

struct Style {
    top: Top,
    bottom: Bottom,
    main: Color,
    accent: Color,
    pants: Color,
    shoes: Color,
}

impl Style {
    fn of(s: &AvatarSpec) -> Self {
        let main = hex(OUTFITS[s.outfit as usize]);
        let (jeans, navy, sand, grey) = (hex(0x44638f), hex(0x343c58), hex(0xcdb28a), hex(0x666c7c));
        let (white, cream) = (hex(0xf6f4ef), hex(0xfff1d6));
        if s.is_michael() {
            let main = hex(0x6a3fd0);
            return Self { top: Top::Jacket, bottom: Bottom::Long, main, accent: white, pants: hex(0x37314f), shoes: INK };
        }
        let (top, bottom, accent, pants, shoes) = match s.outfit {
            0 => (Top::Band, Bottom::Long, white, jeans, hex(0xf0efe9)),
            1 => (Top::Hoodie, Bottom::Long, cream, navy, white),
            2 => (Top::Stripes, Bottom::Shorts, white, sand, hex(0x3b8f5a)),
            3 => (Top::Tee, Bottom::Long, hex(0xff7a3c), jeans, hex(0xe8523f)),
            4 => (Top::Hoodie, Bottom::Long, hex(0xffd76a), grey, white),
            5 => (Top::Band, Bottom::Shorts, white, navy, white),
            6 => (Top::Tee, Bottom::Skirt, white, hex(0x2b5f86), hex(0xf0efe9)),
            7 => (Top::Tee, Bottom::Skirt, white, hex(0x7a4aa8), hex(0xf0efe9)),
            8 => (Top::Jacket, Bottom::Long, white, hex(0x8b93a8), hex(0x9c6a42)),
            9 => (Top::Stripes, Bottom::Long, hex(0x3b62b8), jeans, hex(0xd9473f)),
            10 => (Top::Jacket, Bottom::Long, cream, jeans, hex(0x6b452b)),
            _ => (Top::Tee, Bottom::Shorts, hex(0x3f7f34), hex(0x4a5168), white),
        };
        Self { top, bottom, main, accent, pants, shoes }
    }

    fn long_sleeves(&self) -> bool {
        matches!(self.top, Top::Hoodie | Top::Jacket)
    }
}

/// Prendas y colores de un color de ropa, para que el móvil dibuje lo mismo que la tele.
#[derive(Clone, Debug, serde::Serialize)]
pub struct OutfitLook {
    top: &'static str,
    bottom: &'static str,
    accent: String,
    pants: String,
    shoes: String,
    /// Color del lazo y de la montura de las gafas con esta ropa.
    bow: String,
    frame: String,
}

pub fn css(c: Color) -> String {
    c.to_srgba().with_alpha(1.0).to_hex().to_lowercase()
}

fn bow(outfit: u8) -> Color {
    if outfit == 1 { hex(0xffc928) } else { hex(0xff4f6d) }
}

fn frame(outfit: u8) -> Color {
    if outfit == 8 { hex(0xff5f7e) } else { hex(0x33384d) }
}

pub fn outfit_looks() -> Vec<OutfitLook> {
    (0..OUTFITS.len() as u8)
        .map(|outfit| {
            let s = Style::of(&AvatarSpec { outfit, ..default() });
            OutfitLook {
                top: match s.top {
                    Top::Tee => "tee",
                    Top::Band => "band",
                    Top::Stripes => "stripes",
                    Top::Hoodie => "hoodie",
                    Top::Jacket => "jacket",
                },
                bottom: match s.bottom {
                    Bottom::Long => "long",
                    Bottom::Shorts => "shorts",
                    Bottom::Skirt => "skirt",
                },
                accent: css(s.accent),
                pants: css(s.pants),
                shoes: css(s.shoes),
                bow: css(bow(outfit)),
                frame: css(frame(outfit)),
            }
        })
        .collect()
}

/// Forma de la cabeza: óvalo con mofletes que se afina hacia la barbilla.
fn skull(d: Vec3) -> Vec3 {
    let low = smooth(0.0, 0.9, -d.y);
    let n = 2.0 + 0.75 * low;
    let a = d.abs();
    let full = (a.x.powf(n) + a.y.powf(n) + a.z.powf(n)).powf(-1.0 / n);
    Vec3::new(d.x * (1.0 - 0.17 * low), d.y * (1.0 - 0.03 * low), d.z * (1.0 - 0.06 * low)) * full * HEAD
}

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Casquete de pelo: una esfera que asoma sobre la cabeza solo donde `region > 0`,
/// con surcos que marcan los mechones.
fn hair_shell(g: &mut Geo, color: Color, thick: impl Fn(Vec3) -> f32, region: impl Fn(Vec3) -> f32) {
    g.surface(
        72,
        36,
        true,
        |u, v| {
            let d = sphere_dir(u, v);
            let k = smooth(-0.07, 0.07, region(d));
            let groove = 0.022 * ((d.x.atan2(d.z) * 11.0 + d.y * 5.0).sin().abs() - 0.6) * (1.0 - d.y.max(0.0).powi(4));
            d * BASE * (0.93 + (0.07 + thick(d) + groove * k) * k)
        },
        |p, _| mix(darken(color, 0.16), color, smooth(-0.3, 0.32, p.y)),
    );
}

/// Mechón que recorre la cabeza de una dirección a otra, más grueso en el centro.
fn lock(g: &mut Geo, from: Vec3, to: Vec3, lift: f32, w: f32, color: Color) {
    let (a, b) = (from.normalize(), to.normalize());
    let q = Quat::from_rotation_arc(a, b);
    let pts: Vec<Vec3> = (0..=9)
        .map(|i| {
            let t = i as f32 / 9.0;
            (Quat::IDENTITY.slerp(q, t) * a) * BASE * (1.03 + lift * (0.35 + 0.65 * (t * PI).sin()))
        })
        .collect();
    g.tube_tapered(&pts, |t| w * (0.3 + 0.7 * ((t * 0.86 + 0.1) * PI).sin()), color);
}

/// Línea de nacimiento del pelo: alta en la frente, baja en la nuca.
fn hairline(d: Vec3, front: f32, back: f32) -> f32 {
    d.y - (back + (front - back) * smooth(-0.35, 0.55, d.z))
}

fn hair(g: &mut Geo, s: &AvatarSpec) {
    let c = hex(HAIR_COLORS[s.hair_color as usize]);
    let (dark, light) = (darken(c, 0.14), lighten(c, 0.1));
    let tone = |i: usize| [c, dark, light][i % 3];
    // Con chistera, gorra o corona se simplifica lo que atravesaría el sombrero.
    let covered = matches!(s.hat, 1..=3 | 8);
    let tie = hex(OUTFITS[s.outfit as usize]);
    let v = Vec3::new;
    let cap = |g: &mut Geo, t: f32| hair_shell(g, c, |_| t, |d| hairline(d, 0.52, -0.42));
    match s.hair {
        1 => {
            cap(g, 0.07);
            // Flequillo corto peinado de lado y remolino en la coronilla.
            for i in 0..if s.hat == 2 { 0 } else { 7usize } {
                let x = -0.75 + i as f32 * 0.23;
                lock(g, v(x * 0.7 + 0.25, 1.0, 0.35), v(x - 0.12, 0.5 + 0.05 * (i % 2) as f32, 0.85), 0.12, 0.075, tone(i));
            }
            if !covered {
                for i in 0..6usize {
                    let a = i as f32 * 1.05;
                    lock(g, v(0.1, 1.0, -0.1), v(a.cos() * 0.75, 0.75, a.sin() * 0.7 - 0.25), 0.13, 0.085, tone(i));
                }
            }
        }
        2 => {
            hair_shell(g, c, |d| 0.07 + 0.05 * smooth(0.0, 0.9, d.z), |d| hairline(d, 0.4 + 0.26 * d.x, -0.5));
            for i in 0..if s.hat == 2 { 0 } else { 8usize } {
                let t = i as f32 / 7.0;
                let to = v(-0.95 + 1.5 * t, 0.22 + 0.3 * t, 0.75 + 0.2 * (t * PI).sin());
                lock(g, v(0.45, 1.0, 0.1 + 0.05 * t), to, 0.15 + 0.03 * (i % 2) as f32, 0.085, tone(i));
            }
            for sx in [-1.0, 1.0] {
                lock(g, v(sx, 0.6, 0.1), v(sx, -0.25, 0.28), 0.1, 0.06, dark);
            }
        }
        3 => {
            cap(g, 0.05);
            if !covered {
                for i in 0..34 {
                    let y = 1.0 - i as f32 / 34.0 * 0.85;
                    let a = i as f32 * 2.399;
                    let r = (1.0 - y * y).sqrt();
                    let d = v(r * a.cos(), y, r * a.sin());
                    if hairline(d, 0.55, -0.1) < 0.05 {
                        continue;
                    }
                    let tip = (d + v(0.12, 0.35, 0.1)).normalize();
                    g.tube_tapered(
                        &[d * BASE * 0.9, d * BASE * 1.1 + tip * 0.03, d * BASE * 1.12 + tip * 0.09, d * BASE * 1.1 + tip * 0.18],
                        |t| 0.085 * (1.0 - t).powf(0.8) + 0.006,
                        tone(i),
                    );
                }
            }
        }
        4 => {
            cap(g, 0.06);
            for i in 0..110 {
                let y = 1.0 - (i as f32 + 0.5) / 110.0 * 1.6;
                let a = i as f32 * 2.399;
                let r = (1.0 - y * y).max(0.0).sqrt();
                let d = v(r * a.cos(), y, r * a.sin());
                if hairline(d, 0.5, -0.45) > 0.0 && !(covered && y > 0.3) {
                    // Rizos: aros pequeños pegados a la cabeza, cada uno a su aire.
                    let q = Quat::from_rotation_arc(Vec3::Y, d) * Quat::from_rotation_x((i as f32 * 1.7).sin() * 0.7);
                    let at = d * BASE * 1.1;
                    g.ball(at, 0.066, dark);
                    let coil: Vec<Vec3> = (0..=8)
                        .map(|k| {
                            let t = k as f32 / 8.0 * TAU * 0.9 + i as f32;
                            at + q * v(0.052 * t.cos(), 0.03 + 0.03 * k as f32 / 8.0, 0.052 * t.sin())
                        })
                        .collect();
                    g.tube(&coil, 0.031, tone(i));
                }
            }
        }
        5 => {
            hair_shell(g, c, |_| 0.08, |d| hairline(d, 0.42 - 0.22 * d.x.abs(), -0.8));
            // Raya en medio y melena en capas hasta los hombros.
            for sx in [-1.0f32, 1.0] {
                for i in 0..5usize {
                    let t = i as f32 / 4.0;
                    lock(g, v(sx * 0.06, 1.0, 0.45 - 0.7 * t), v(sx, 0.34 - 0.3 * t, 0.42 - 0.9 * t), 0.12, 0.09, tone(i));
                }
                for i in 0..6usize {
                    let a = 1.2 + i as f32 * 0.36;
                    let (x, z) = (sx * a.sin() * 0.36, a.cos() * 0.3 - 0.06);
                    let end = v(x * 1.04, -0.52 - 0.05 * (i % 2) as f32, z * 1.05 - 0.03);
                    g.tube_tapered(
                        &[v(x * 0.95, 0.1, z * 0.95), v(x * 1.1, -0.15, z * 1.08), v(x * 1.12, -0.36, z * 1.1), end],
                        |t| 0.1 * (1.0 - 0.75 * t * t),
                        tone(i),
                    );
                }
            }
        }
        6 => {
            cap(g, 0.06);
            for sx in [-1.0f32, 1.0] {
                for i in 0..5usize {
                    let t = i as f32 / 4.0;
                    lock(g, v(sx * 0.05, 1.0, 0.5 - 0.9 * t), v(sx * 1.0, 0.1, 0.25 - 0.45 * t), 0.1, 0.085, tone(i));
                }
                g.ball(v(sx * 0.37, 0.06, -0.06), 0.065, tie);
                for (i, (dx, dz)) in [(0.0f32, 0.0f32), (0.05, 0.05), (0.03, -0.06)].into_iter().enumerate() {
                    let root = v(sx * 0.39, 0.06, -0.06);
                    g.tube_tapered(
                        &[root, root + v(sx * (0.1 + dx), -0.04, dz), root + v(sx * (0.15 + dx), -0.2, dz), root + v(sx * (0.09 + dx), -0.4, dz * 0.5)],
                        |t| 0.085 * (0.55 + 0.6 * (t * PI).sin()) * (1.0 - 0.5 * t * t),
                        tone(i),
                    );
                }
            }
        }
        7 => {
            cap(g, 0.06);
            for i in 0..12usize {
                let a = i as f32 / 12.0 * TAU + 0.2;
                let front = a.sin().max(0.0);
                lock(g, v(a.cos(), 0.1 + 0.5 * front, a.sin()), v(a.cos() * 0.12, 1.0, a.sin() * 0.12 - 0.12), 0.07, 0.085, tone(i));
            }
            if !covered {
                g.torus(v(0.0, 0.42, -0.06), 0.085, 0.032, tie);
                g.sphere(v(0.0, 0.53, -0.07), 0.13, c);
                for i in 0..5usize {
                    let a = i as f32 * 1.256;
                    let ring: Vec<Vec3> = (0..=8)
                        .map(|k| {
                            let t = k as f32 / 8.0 * PI;
                            v(0.0, 0.53, -0.07) + Quat::from_rotation_y(a) * v(0.135 * t.sin(), 0.135 * t.cos(), 0.05 * t.sin())
                        })
                        .collect();
                    g.tube(&ring, 0.035, tone(i));
                }
            }
        }
        8 => {
            hair_shell(g, dark, |_| 0.012, |d| hairline(d, 0.6, -0.3));
            if !covered {
                for i in 0..22usize {
                    let a = 0.8 - (i / 2) as f32 * 0.2;
                    let d = v(if i % 2 == 0 { 0.05 } else { -0.05 }, a.cos(), a.sin());
                    let h = 0.22 - 0.008 * ((i / 2) as f32 - 4.0).powi(2);
                    g.tube_tapered(
                        &[d * BASE * 0.95, d * (BASE + h * 0.55), d * (BASE + h) - v(d.x * 0.6, 0.0, 0.07)],
                        |t| 0.07 * (1.0 - t) + 0.014,
                        tone(i),
                    );
                }
            }
        }
        9 => {
            // Tupé: lados cortos y todo el volumen hacia arriba y hacia atrás.
            hair_shell(g, dark, |d| 0.025 + 0.05 * smooth(0.5, 0.95, d.y), |d| hairline(d, 0.56, -0.38));
            for i in 0..if covered { 0 } else { 11usize } {
                let x = -0.6 + i as f32 * 0.12;
                // Más alto en el centro y cerrado por los lados, como peinado con peine y secador.
                let dome = (1.0 - (x / 0.72).powi(2)).max(0.0).sqrt();
                let a = v(x, 0.60 + 0.06 * dome, 0.80).normalize() * BASE;
                let lift = 0.20 * dome + 0.02 * (i as f32 * 1.7).sin();
                g.tube_tapered(
                    &[a * 0.98, a * 1.06 + v(0.0, 0.05 + lift * 0.4, 0.07), v(x * 0.36, BASE.y + lift, 0.20), v(x * 0.35, BASE.y + lift * 0.72, 0.0), v(x * 0.30, BASE.y * 0.93, -0.18)],
                    |t| 0.07 * (0.55 + 0.6 * (t * PI).sin()) * (1.0 - 0.35 * t),
                    tone(i),
                );
            }
        }
        10 => {
            // Media melena a la altura de la barbilla, con flequillo ladeado.
            hair_shell(g, c, |d| 0.08 + 0.05 * smooth(0.2, -0.6, d.y), |d| hairline(d, 0.44 - 0.16 * d.x.abs(), -0.72));
            for i in 0..if s.hat == 2 { 0 } else { 7usize } {
                let t = i as f32 / 6.0;
                lock(g, v(0.5, 1.0, 0.1), v(-1.0 + 1.5 * t, 0.28 + 0.24 * t, 0.8 + 0.1 * (t * PI).sin()), 0.13, 0.082, tone(i));
            }
            for sx in [-1.0f32, 1.0] {
                for i in 0..6usize {
                    let a = 0.95 + i as f32 * 0.38;
                    let (x, z) = (sx * a.sin() * 0.36, a.cos() * 0.32 - 0.04);
                    g.tube_tapered(
                        &[v(x * 0.92, 0.18, z * 0.92), v(x * 1.12, -0.06, z * 1.1), v(x * 1.14, -0.26, z * 1.12), v(x * 0.94, -0.40, z * 0.98)],
                        |t| 0.098 * (1.0 - 0.5 * t * t),
                        tone(i),
                    );
                }
            }
        }
        11 => {
            // Coleta alta que cae por la espalda.
            cap(g, 0.05);
            for i in 0..12usize {
                let a = i as f32 / 12.0 * TAU + 0.26;
                lock(g, v(a.cos(), 0.12 + 0.46 * a.sin().max(0.0), a.sin()), v(a.cos() * 0.12, 1.0, a.sin() * 0.1 - 0.5), 0.07, 0.08, tone(i));
            }
            if !covered {
                let root = v(0.0, 0.33, -0.23);
                g.torus_oriented(root, Quat::from_rotation_x(-0.8), 0.07, 0.03, tie);
                for i in 0..6usize {
                    let a = i as f32 / 6.0 * TAU;
                    let (dx, dz) = (a.cos() * 0.055, a.sin() * 0.045);
                    g.tube_tapered(
                        &[root, root + v(dx, 0.12, -0.10 + dz), root + v(dx * 2.0, 0.03, -0.24 + dz), root + v(dx * 2.2, -0.26, -0.25 + dz), root + v(dx * 1.2, -0.56, -0.17)],
                        |t| 0.075 * (0.6 + 0.6 * (t * PI).sin()) * (1.0 - 0.6 * t * t),
                        tone(i),
                    );
                }
            }
        }
        12 => {
            // Afro: una nube de rizo apretado.
            hair_shell(g, dark, |d| 0.2 * smooth(0.95, 0.1, d.z.max(0.0)), |d| hairline(d, 0.44, -0.5));
            for i in 0..120usize {
                let y = 1.0 - (i as f32 + 0.5) / 120.0 * 1.55;
                let a = i as f32 * 2.399;
                let r = (1.0 - y * y).max(0.0).sqrt();
                let d = v(r * a.cos(), y, r * a.sin());
                if hairline(d, 0.46, -0.45) > 0.0 && !(covered && y > 0.3) {
                    g.sphere(d * (BASE + 0.13 + 0.02 * (i as f32 * 1.3).sin()), 0.098, tone(i));
                }
            }
        }
        13 => {
            // Melena ondulada: mechones largos que serpentean.
            hair_shell(g, c, |_| 0.1, |d| hairline(d, 0.46 - 0.2 * d.x.abs(), -0.8));
            for sx in [-1.0f32, 1.0] {
                for i in 0..if s.hat == 2 { 1 } else { 5usize } {
                    let t = i as f32 / 4.0;
                    lock(g, v(sx * 0.12 + 0.1, 1.0, 0.45 - 0.7 * t), v(sx, 0.36 - 0.3 * t, 0.5 - 0.95 * t), 0.15, 0.1, tone(i));
                }
                for i in 0..7usize {
                    let a = 1.05 + i as f32 * 0.33;
                    let (x, z) = (sx * a.sin() * 0.37, a.cos() * 0.31 - 0.06);
                    let pts: Vec<Vec3> = (0..=9)
                        .map(|k| {
                            let t = k as f32 / 9.0;
                            let wave = 0.045 * (t * TAU * 1.5 + i as f32 * 1.1).sin() * (0.3 + t);
                            v(x * (0.95 + 0.24 * t) + wave * sx, 0.12 - 0.78 * t, z * (0.95 + 0.2 * t) + wave)
                        })
                        .collect();
                    g.tube_tapered(&pts, |t| 0.098 * (1.0 - 0.6 * t * t), tone(i));
                }
            }
        }
        14 => {
            // Pañuelo anudado atrás, con el pelo asomando por la frente.
            hair_shell(g, c, |_| 0.03, |d| hairline(d, 0.44, -0.5));
            for i in 0..5usize {
                let x = -0.5 + i as f32 * 0.25;
                lock(g, v(x * 0.8, 0.85, 0.6), v(x - 0.14, 0.38, 0.9), 0.08, 0.06, tone(i));
            }
            g.tex(Tex::Cloth);
            hair_shell(g, tie, |_| 0.1, |d| d.y - (0.62 * smooth(-0.3, 0.9, d.z)) + 0.02);
            if !covered {
                for sx in [-1.0f32, 1.0] {
                    g.tube_tapered(&[v(0.0, 0.0, -0.37), v(sx * 0.07, -0.06, -0.45), v(sx * 0.13, -0.22, -0.46)], |t| 0.035 + 0.035 * t, darken(tie, 0.08));
                }
                g.ball(v(0.0, 0.0, -0.385), 0.05, darken(tie, 0.12));
                for i in 0..14 {
                    let (y, a) = (0.95 - 0.045 * i as f32, i as f32 * 2.399);
                    let d = v((1.0 - y * y).sqrt() * a.cos(), y, (1.0 - y * y).sqrt() * a.sin());
                    if d.y > 0.62 * smooth(-0.3, 0.9, d.z) + 0.12 {
                        g.ellipsoid(d * BASE * 1.17, Vec3::splat(0.022), Color::WHITE);
                    }
                }
            }
            g.tex(Tex::Hair);
        }
        15 => {
            // Gorro de lana con vuelta y pompón.
            hair_shell(g, c, |_| 0.05, |d| hairline(d, 0.4, -0.5));
            for i in 0..5usize {
                let x = -0.55 + i as f32 * 0.24;
                lock(g, v(x, 0.7, 0.75), v(x - 0.1, 0.3, 0.95), 0.07, 0.06, tone(i));
            }
            g.tex(Tex::Cloth);
            hair_shell(g, tie, |d| 0.14 + 0.03 * d.y.max(0.0), |d| d.y - 0.36);
            let fold: Vec<Vec3> = (0..=36).map(|i| { let a = i as f32 / 36.0 * TAU; v(a.cos() * 0.375, 0.155 + 0.03 * a.sin(), a.sin() * 0.36) }).collect();
            g.tube(&fold, 0.06, darken(tie, 0.12));
            if !covered {
                g.sphere(v(0.0, 0.47, -0.02), 0.1, hex(0xfdf6e8));
            }
            g.tex(Tex::Hair);
        }
        16 => hair_shell(g, mix(dark, hex(SKINS[s.skin as usize]), 0.25), |_| -0.035, |d| hairline(d, 0.56, -0.4)),
        _ => {}
    }
}

/// Punto de la cara de `BASE` a partir de su proyección frontal.
fn on_head(x: f32, y: f32, lift: f32) -> Vec3 {
    let k = (1.0 - (x / BASE.x).powi(2) - (y / BASE.y).powi(2)).max(0.0).sqrt();
    Vec3::new(x, y, k * BASE.z) * (1.0 + lift)
}

fn hat(g: &mut Geo, s: &AvatarSpec) {
    let accent = hex(OUTFITS[s.outfit as usize]);
    let mut h = Geo::new();
    h.tex(if matches!(s.hat, 1 | 2 | 5 | 9) { Tex::Cloth } else { Tex::Plain });
    match s.hat {
        1 => {
            let k = hex(0x2b2a3a);
            h.lathe(
                Vec3::ZERO,
                &[
                    (0.0, 0.0), (0.43, 0.0), (0.46, 0.015), (0.46, 0.035), (0.43, 0.045), (0.28, 0.05),
                    (0.265, 0.09), (0.27, 0.28), (0.3, 0.43), (0.29, 0.455), (0.0, 0.46),
                ],
                40,
                k,
            );
            let band = if s.is_michael() { hex(0xff2f92) } else { accent };
            h.lathe(Vec3::ZERO, &[(0.262, 0.05), (0.276, 0.06), (0.277, 0.13), (0.262, 0.14)], 40, band);
            g.append(
                &h,
                Transform::from_xyz(0.03, 0.2, -0.03)
                    .with_rotation(Quat::from_euler(EulerRot::XYZ, -0.12, 0.0, -0.1)),
            );
        }
        2 => {
            g.tex(Tex::Cloth);
            hair_shell(g, accent, |_| 0.13, |d| d.y - 0.32);
            h.ellipsoid(Vec3::new(0.0, 0.0, 0.17), Vec3::new(0.25, 0.022, 0.24), darken(accent, 0.12));
            g.append(&h, Transform::from_xyz(0.0, 0.15, 0.2).with_rotation(Quat::from_rotation_x(0.12)));
            g.ball(Vec3::new(0.0, 0.41, 0.0), 0.03, Color::WHITE);
        }
        3 => {
            let gold = hex(0xffc93a);
            h.lathe(Vec3::ZERO, &[(0.23, 0.0), (0.27, 0.0), (0.275, 0.05), (0.27, 0.1), (0.24, 0.1), (0.23, 0.0)], 40, gold);
            for i in 0..7 {
                let a = i as f32 / 7.0 * TAU + PI / 2.0;
                let d = Vec3::new(a.cos(), 0.0, a.sin()) * 0.258;
                h.capsule(d + Vec3::Y * 0.07, d * 1.1 + Vec3::Y * 0.2, 0.05, 0.012, gold);
                h.ball(d * 1.12 + Vec3::Y * 0.225, 0.028, hex(0xff5f7e));
                h.ball(d * 1.07 + Vec3::Y * 0.05, 0.02, hex(0x49b8ff));
            }
            g.append(&h, Transform::from_xyz(0.0, 0.23, -0.01).with_rotation(Quat::from_rotation_x(-0.06)));
        }
        4 => {
            let frame = frame(s.outfit);
            for sx in [-1.0, 1.0] {
                let ring: Vec<Vec3> = (0..=28)
                    .map(|i| {
                        let p = Vec2::new(sx * 0.13, -0.005) + Vec2::from_angle(i as f32 / 28.0 * TAU) * 0.098;
                        on_head(p.x, p.y, 0.0) * Vec3::new(1.0, 1.0, 0.0) + Vec3::Z * (BASE.z + 0.012 - p.x.abs() * 0.28)
                    })
                    .collect();
                h.tube(&ring, 0.014, frame);
                h.tube(&[Vec3::new(sx * 0.225, 0.02, 0.28), Vec3::new(sx * 0.35, 0.03, 0.12), Vec3::new(sx * 0.36, 0.02, -0.02)], 0.012, frame);
            }
            h.tube(&[Vec3::new(-0.04, 0.02, 0.335), Vec3::new(0.0, 0.035, 0.345), Vec3::new(0.04, 0.02, 0.335)], 0.012, frame);
            g.append(&h, Transform::IDENTITY);
        }
        5 => {
            let c = bow(s.outfit);
            for sx in [-1.0, 1.0] {
                h.append(
                    Geo::new().ellipsoid(Vec3::ZERO, Vec3::new(0.12, 0.085, 0.05), c),
                    Transform::from_xyz(sx * 0.11, 0.02, 0.0).with_rotation(Quat::from_rotation_z(sx * 0.35)),
                );
            }
            h.sphere(Vec3::ZERO, 0.05, darken(c, 0.12));
            g.append(&h, Transform::from_xyz(0.13, 0.37, 0.12).with_rotation(Quat::from_rotation_z(-0.3)));
        }
        6 => {
            let c = hex(0x3a3f58);
            let band: Vec<Vec3> = (0..=16)
                .map(|i| {
                    let a = i as f32 / 16.0 * PI;
                    Vec3::new(a.cos() * 0.4, 0.02 + a.sin() * 0.44, 0.0)
                })
                .collect();
            h.tube(&band, 0.026, c);
            for sx in [-1.0, 1.0] {
                h.ellipsoid(Vec3::new(sx * 0.385, -0.01, 0.0), Vec3::new(0.06, 0.12, 0.115), c);
                h.ellipsoid(Vec3::new(sx * 0.415, -0.01, 0.0), Vec3::new(0.045, 0.085, 0.08), accent);
            }
            g.append(&h, Transform::IDENTITY);
        }
        7 => {
            // Gafas de sol: lentes oscuras y montura de color.
            let c = frame(s.outfit);
            for sx in [-1.0f32, 1.0] {
                let lens: Vec<Vec3> = (0..=24)
                    .map(|i| {
                        let p = Vec2::new(sx * 0.13, -0.008) + Vec2::from_angle(i as f32 / 24.0 * TAU) * Vec2::new(0.104, 0.082);
                        Vec3::new(p.x, p.y, BASE.z + 0.012 - p.x.abs() * 0.28)
                    })
                    .collect();
                h.tube(&lens, 0.015, c);
                h.append(
                    Geo::new().ellipsoid(Vec3::ZERO, Vec3::new(0.1, 0.078, 0.014), hex(0x1c2136)),
                    Transform::from_xyz(sx * 0.13, -0.008, BASE.z - 0.022).with_rotation(Quat::from_rotation_y(sx * 0.27)),
                );
                h.tube(&[Vec3::new(sx * 0.225, 0.02, 0.28), Vec3::new(sx * 0.35, 0.03, 0.12), Vec3::new(sx * 0.36, 0.02, -0.02)], 0.014, c);
            }
            h.tube(&[Vec3::new(-0.04, 0.02, 0.335), Vec3::new(0.0, 0.035, 0.345), Vec3::new(0.04, 0.02, 0.335)], 0.014, c);
            g.append(&h, Transform::IDENTITY);
        }
        8 => {
            // Sombrero de paja con cinta.
            let straw = hex(0xe8c57a);
            h.tex(Tex::Cloth);
            h.lathe(
                Vec3::ZERO,
                &[(0.0, 0.0), (0.56, -0.05), (0.62, -0.03), (0.615, -0.01), (0.55, -0.022), (0.36, 0.03), (0.335, 0.08), (0.31, 0.24), (0.24, 0.3), (0.0, 0.31)],
                44,
                straw,
            );
            h.tex(Tex::Cloth).lathe(Vec3::ZERO, &[(0.33, 0.04), (0.352, 0.045), (0.340, 0.12), (0.32, 0.125)], 40, accent);
            g.append(&h, Transform::from_xyz(0.0, 0.17, -0.02).with_rotation(Quat::from_rotation_x(-0.1)));
        }
        9 => {
            let band: Vec<Vec3> = (0..=20)
                .map(|i| {
                    let a = i as f32 / 20.0 * PI;
                    Vec3::new(a.cos() * 0.385, 0.03 + a.sin() * 0.41, 0.06 + 0.05 * a.sin())
                })
                .collect();
            h.tube(&band, 0.034, accent);
            g.append(&h, Transform::IDENTITY);
        }
        _ => {}
    }
}

/// Cabeza lisa sobre la que se proyecta la cara pintada.
fn skull_geo() -> Geo {
    let mut g = Geo::new();
    g.surface(48, 32, true, |u, v| skull(sphere_dir(u, v)), |_, _| Color::WHITE);
    g.map_uv(face::uv);
    g
}

/// Orejas, nariz, cuello, pelo y complementos.
fn head_geo(s: &AvatarSpec) -> Geo {
    let mut g = Geo::new();
    let skin = hex(SKINS[s.skin as usize]);
    let warm = mix(skin, hex(0xc8553d), 0.14);
    g.tex(Tex::Skin);
    for sx in [-1.0, 1.0] {
        let q = Quat::from_rotation_y(sx * 0.35);
        g.append(Geo::new().tex(Tex::Skin).ellipsoid(Vec3::ZERO, Vec3::new(0.02, 0.05, 0.034), skin), Transform::from_xyz(sx * 0.203, -0.012, -0.012).with_rotation(q));
        g.append(Geo::new().tex(Tex::Skin).ellipsoid(Vec3::ZERO, Vec3::new(0.012, 0.03, 0.019), warm), Transform::from_xyz(sx * 0.217, -0.01, -0.002).with_rotation(q));
    }
    let nose = mix(skin, hex(0xc8553d), 0.1);
    match s.nose {
        0 => { g.ellipsoid(Vec3::new(0.0, -0.043, 0.212), Vec3::new(0.018, 0.015, 0.017), nose); }
        1 => { g.ellipsoid(Vec3::new(0.0, -0.045, 0.212), Vec3::new(0.030, 0.025, 0.026), nose); }
        2 => { g.capsule(Vec3::new(0.0, 0.0, 0.207), Vec3::new(0.0, -0.045, 0.222), 0.010, 0.019, nose); }
        _ => { g.ellipsoid(Vec3::new(0.0, -0.048, 0.208), Vec3::new(0.037, 0.016, 0.02), nose); }
    }
    if s.detail == 3 {
        let c = darken(hex(HAIR_COLORS[s.hair_color as usize]), 0.12);
        g.tex(Tex::Hair);
        for sx in [-1.0f32, 1.0] {
            let at = |x: f32, y: f32, out: f32| {
                let k = (1.0 - (x / HEAD.x).powi(2) - (y / HEAD.y).powi(2)).max(0.0).sqrt();
                Vec3::new(sx * x, y, k * HEAD.z + out)
            };
            g.tube_tapered(&[at(0.0, -0.070, 0.004), at(0.028, -0.073, 0.007), at(0.058, -0.084, 0.006), at(0.082, -0.076, 0.004)], |t| 0.0145 * (1.0 - t * 0.8) + 0.002, c);
        }
        g.tex(Tex::Skin);
    }
    let mut worn = Geo::new();
    worn.tex(Tex::Hair);
    hair(&mut worn, s);
    worn.tex(Tex::Plain);
    hat(&mut worn, s);
    g.append(&worn, Transform::from_scale(HEAD / BASE));
    g
}

/// Tronco de sección ovalada: `rows` son `(altura, semiancho, semifondo)`.
fn oval(g: &mut Geo, rows: &[(f32, f32, f32)], color: impl Fn(Vec3, Vec3) -> Color) {
    let n = rows.len() - 1;
    let at = |v: f32| {
        let x = v * n as f32;
        let i = (x as usize).min(n - 1);
        let t = x - i as f32;
        let get = |k: isize| {
            let (a, b, c) = rows[(i as isize + k).clamp(0, n as isize) as usize];
            Vec3::new(a, b, c)
        };
        let (p0, p1, p2, p3) = (get(-1), get(0), get(1), get(2));
        // Catmull-Rom entre secciones.
        p1 + 0.5 * t * (p2 - p0 + t * (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3 + t * (3.0 * (p1 - p2) + p3 - p0)))
    };
    g.surface(
        32,
        n * 4,
        true,
        |u, v| {
            let r = at(v);
            let a = -u * TAU;
            // Algo más cuadrado que una elipse: hombros y pecho con cuerpo.
            let sq = |x: f32| x.signum() * x.abs().powf(0.86);
            Vec3::new(sq(a.cos()) * r.y.max(0.0), r.x, sq(a.sin()) * r.z.max(0.0))
        },
        color,
    );
}

fn torso_geo(s: &AvatarSpec) -> Geo {
    let style = Style::of(s);
    let skin = hex(SKINS[s.skin as usize]);
    let Style { main, accent, pants, .. } = style;
    let mut g = Geo::new();
    g.tex(Tex::Cloth);
    // Cadera del pantalón, cintura con cinturilla, pecho y caída de los hombros.
    let girl = if s.is_girl() { 1.0 } else { 0.0 };
    // Cintura más marcada y hombros algo más estrechos.
    let (waist, broad) = (1.0 - 0.09 * girl, 1.0 - 0.055 * girl);
    oval(&mut g, &[(-0.10, 0.0, 0.0), (-0.09, 0.10, 0.08), (-0.03, 0.165 + 0.006 * girl, 0.118), (0.05, 0.16, 0.115), (0.1, 0.14, 0.1), (0.1, 0.0, 0.0)], |_, _| pants);
    let open = move |p: Vec3| p.z > 0.0 && p.x.abs() < 0.030 + (p.y - 0.02).max(0.0) * 0.11;
    let shirt = move |p: Vec3, _: Vec3| match style.top {
        Top::Band if (0.225..0.305).contains(&p.y) => accent,
        Top::Stripes if (p.y * 15.5).rem_euclid(1.0) < 0.42 && p.y < 0.41 => accent,
        Top::Jacket if open(p) => accent,
        _ => main,
    };
    oval(
        &mut g,
        &[
            (0.015, 0.0, 0.0), (0.012, 0.150, 0.110), (0.022, 0.172, 0.130), (0.09, 0.160 * waist, 0.122 * waist), (0.16, 0.156 * waist, 0.118 * waist),
            (0.25, 0.180 * broad, 0.133), (0.335, 0.196 * broad, 0.131), (0.395, 0.178 * broad, 0.115), (0.435, 0.118, 0.094), (0.455, 0.074, 0.074), (0.46, 0.0, 0.0),
        ],
        shirt,
    );
    // Cuello y su ribete.
    g.tex(Tex::Skin).capsule(Vec3::new(0.0, 0.42, 0.0), Vec3::new(0.0, 0.57, 0.004), 0.066, 0.062, skin);
    g.tex(Tex::Cloth);
    let tilt = Quat::from_rotation_x(0.22);
    match style.top {
        Top::Hoodie => {
            // Capucha caída a la espalda, bolsillo y cordones.
            g.torus_oriented(Vec3::new(0.0, 0.452, -0.012), tilt, 0.088, 0.034, main);
            g.ellipsoid(Vec3::new(0.0, 0.415, -0.105), Vec3::new(0.115, 0.075, 0.055), darken(main, 0.06));
            g.rounded_box(Vec3::new(0.0, 0.105, 0.108), Vec3::new(0.092, 0.045, 0.022), 0.018, darken(main, 0.1));
            for sx in [-1.0, 1.0] {
                g.tube(&[Vec3::new(sx * 0.03, 0.43, 0.09), Vec3::new(sx * 0.036, 0.37, 0.128), Vec3::new(sx * 0.034, 0.31, 0.142)], 0.006, accent);
            }
        }
        Top::Jacket => {
            for sx in [-1.0f32, 1.0] {
                // Solapas.
                g.tube_tapered(
                    &[Vec3::new(sx * 0.062, 0.46, 0.03), Vec3::new(sx * 0.076, 0.40, 0.108), Vec3::new(sx * 0.052, 0.24, 0.140), Vec3::new(sx * 0.034, 0.05, 0.132)],
                    |t| 0.021 * (1.0 - 0.55 * t),
                    darken(main, 0.14),
                );
            }
            if s.is_michael() {
                let pink = hex(0xff2f92);
                for sx in [-1.0, 1.0] {
                    g.append(
                        Geo::new().tex(Tex::Cloth).ellipsoid(Vec3::ZERO, Vec3::new(0.05, 0.032, 0.02), pink),
                        Transform::from_xyz(sx * 0.044, 0.425, 0.112).with_rotation(Quat::from_rotation_z(sx * 0.25)),
                    );
                }
                g.ball(Vec3::new(0.0, 0.425, 0.12), 0.019, hex(0xd61f77));
                for y in [0.12, 0.2, 0.28] {
                    g.ball(Vec3::new(0.0, y, 0.128), 0.009, INK);
                }
            } else {
                g.torus_oriented(Vec3::new(0.0, 0.45, 0.004), tilt, 0.076, 0.012, accent);
            }
        }
        _ => {
            g.torus_oriented(Vec3::new(0.0, 0.45, 0.006), tilt, 0.078, 0.0125, if style.top == Top::Tee { darken(main, 0.14) } else { accent });
            if style.top == Top::Stripes {
                // Cuello de polo y tapeta con botones.
                for sx in [-1.0f32, 1.0] {
                    g.tube_tapered(&[Vec3::new(sx * 0.078, 0.462, -0.01), Vec3::new(sx * 0.074, 0.452, 0.06), Vec3::new(sx * 0.030, 0.405, 0.118)], |t| 0.017 + 0.007 * t, accent);
                }
                g.rounded_box(Vec3::new(0.0, 0.365, 0.127), Vec3::new(0.012, 0.04, 0.006), 0.005, accent);
                for y in [0.35, 0.385] {
                    g.ball(Vec3::new(0.0, y, 0.134), 0.006, darken(main, 0.25));
                }
            }
            if style.top == Top::Tee {
                // Bolsillo en el pecho.
                g.rounded_box_q(Vec3::new(0.085, 0.27, 0.121), Quat::from_rotation_y(0.38), Vec3::new(0.034, 0.036, 0.008), 0.007, accent);
            }
        }
    }
    if style.bottom == Bottom::Skirt {
        g.surface(
            60,
            6,
            true,
            |u, v| {
                // De la cintura al borde, con tablas; se cierra por dentro.
                let a = u * TAU;
                let (t, inner) = if v < 0.8 { (v / 0.8, 1.0) } else { (1.0, 1.0 - (v - 0.8) * 4.0) };
                let pleat = 1.0 + 0.045 * t * (a * 15.0).sin();
                Vec3::new(a.cos() * (0.158 + 0.095 * t) * pleat * inner, 0.055 - 0.27 * t, a.sin() * (0.118 + 0.095 * t) * pleat * inner)
            },
            |p, _| if p.y < -0.17 { lighten(pants, 0.25) } else { pants },
        );
    }
    g
}

/// Brazo superior: hombro redondeado y manga.
fn upper_arm_geo(s: &AvatarSpec) -> Geo {
    let style = Style::of(s);
    let mut g = Geo::new();
    g.tex(Tex::Cloth);
    let end = Vec3::NEG_Y * UPPER_ARM;
    if style.long_sleeves() {
        g.capsule(Vec3::ZERO, end, 0.067, 0.054, style.main);
    } else {
        g.capsule(Vec3::ZERO, Vec3::NEG_Y * 0.10, 0.067, 0.066, style.main);
        g.lathe(Vec3::NEG_Y * 0.175, &[(0.05, 0.004), (0.070, 0.0), (0.073, 0.012), (0.067, 0.075)], 24, style.main);
        g.torus(Vec3::NEG_Y * 0.168, 0.068, 0.007, if style.top == Top::Tee { darken(style.main, 0.14) } else { style.accent });
        g.tex(Tex::Skin).capsule(Vec3::NEG_Y * 0.10, end, 0.055, 0.047, hex(SKINS[s.skin as usize]));
    }
    g
}

/// Antebrazo y mano, con el codo en el origen. La palma mira al cuerpo.
fn forearm_geo(s: &AvatarSpec, side: f32) -> Geo {
    let style = Style::of(s);
    let skin = hex(SKINS[s.skin as usize]);
    let hand = if s.is_michael() { hex(0xfaf8f4) } else { skin };
    let mut g = Geo::new();
    if style.long_sleeves() {
        g.tex(Tex::Cloth).capsule(Vec3::ZERO, Vec3::NEG_Y * 0.16, 0.056, 0.047, style.main);
        g.torus(Vec3::NEG_Y * 0.18, 0.036, 0.014, darken(style.main, 0.12));
        g.tex(Tex::Skin).capsule(Vec3::NEG_Y * 0.15, Vec3::NEG_Y * 0.21, 0.034, 0.032, skin);
    } else {
        g.tex(Tex::Skin).capsule(Vec3::ZERO, Vec3::NEG_Y * 0.20, 0.047, 0.034, skin);
    }
    g.tex(if s.is_michael() { Tex::Cloth } else { Tex::Skin });
    g.ellipsoid(Vec3::NEG_Y * 0.243, Vec3::new(0.026, 0.045, 0.041), hand);
    for i in 0..4 {
        let z = (i as f32 - 1.5) * 0.0195;
        let len = 0.042 - 0.006 * (i as f32 - 1.6).abs();
        let a = Vec3::new(0.0, -0.268, z);
        g.capsule(a, a + Vec3::new(-side * 0.012, -len, z * 0.08), 0.0135, 0.0115, hand);
    }
    g.capsule(Vec3::new(-side * 0.008, -0.228, 0.032), Vec3::new(-side * 0.014, -0.262, 0.060), 0.016, 0.0125, hand);
    g
}

fn thigh_geo(s: &AvatarSpec) -> Geo {
    let style = Style::of(s);
    let end = Vec3::NEG_Y * THIGH;
    let mut g = Geo::new();
    g.tex(Tex::Cloth);
    match style.bottom {
        Bottom::Long => { g.capsule(Vec3::ZERO, end, 0.090, 0.071, style.pants); }
        Bottom::Shorts => {
            g.capsule(Vec3::ZERO, Vec3::NEG_Y * 0.17, 0.090, 0.088, style.pants);
            g.lathe(Vec3::NEG_Y * 0.285, &[(0.05, 0.006), (0.092, 0.0), (0.095, 0.015), (0.088, 0.12)], 24, style.pants);
            g.tex(Tex::Skin).capsule(Vec3::NEG_Y * 0.18, end, 0.070, 0.057, hex(SKINS[s.skin as usize]));
        }
        Bottom::Skirt => {
            g.tex(Tex::Skin).capsule(Vec3::ZERO, end, 0.076, 0.056, hex(SKINS[s.skin as usize]));
        }
    }
    g
}

/// Pierna de la rodilla (origen) al zapato.
fn shin_geo(s: &AvatarSpec) -> Geo {
    let style = Style::of(s);
    let skin = hex(SKINS[s.skin as usize]);
    let floor = -(HIP - THIGH);
    let mut g = Geo::new();
    if style.bottom == Bottom::Long {
        g.tex(Tex::Cloth).capsule(Vec3::ZERO, Vec3::NEG_Y * (SHIN - 0.03), 0.071, 0.058, style.pants);
        g.lathe(Vec3::NEG_Y * (SHIN + 0.012), &[(0.04, 0.004), (0.063, 0.0), (0.067, 0.01), (0.066, 0.036), (0.056, 0.042)], 24, lighten(style.pants, 0.12));
    } else {
        g.tex(Tex::Skin).capsule(Vec3::ZERO, Vec3::NEG_Y * SHIN, 0.057, 0.040, skin);
        g.ellipsoid(Vec3::new(0.0, -0.10, -0.012), Vec3::new(0.052, 0.085, 0.050), skin);
        g.tex(Tex::Cloth).lathe(Vec3::NEG_Y * SHIN, &[(0.044, 0.0), (0.046, 0.02), (0.050, 0.075), (0.053, 0.09), (0.043, 0.098)], 24, hex(0xf6f4ef));
    }
    // Zapatilla: suela, puntera, empeine y cordones.
    let sole = if style.shoes == hex(0xf6f4ef) { hex(0xd9d4cc) } else { hex(0xf6f4ef) };
    let foot = |h: f32, grow: f32| {
        move |u: f32, v: f32| {
            let d = sphere_dir(u, v);
            let z = d.z * (0.122 + grow);
            // Más ancha por delante.
            let x = d.x * (0.060 + grow + 0.012 * d.z);
            Vec3::new(x, d.y * h, z + 0.042)
        }
    };
    g.tex(Tex::Plain);
    g.surface(28, 10, true, |u, v| { let p = foot(0.024, 0.006)(u, v); Vec3::new(p.x, (p.y * 3.0).clamp(-0.018, 0.018) + floor + 0.018, p.z) }, |_, _| sole);
    g.tex(Tex::Cloth);
    g.surface(28, 14, true, |u, v| { let p = foot(0.088, 0.0)(u, v); Vec3::new(p.x, floor + 0.028 + p.y.max(-0.01) * (1.0 - 0.42 * smooth(0.02, 0.14, p.z)), p.z) }, |_, _| style.shoes);
    g.capsule(Vec3::new(0.0, floor + 0.07, 0.0), Vec3::new(0.0, floor + 0.115, 0.0), 0.053, 0.049, style.shoes);
    for i in 0..3 {
        let z = 0.062 + i as f32 * 0.024;
        let y = floor + 0.108 - i as f32 * 0.013;
        g.tube(&[Vec3::new(-0.026, y - 0.008, z), Vec3::new(0.0, y, z), Vec3::new(0.026, y - 0.008, z)], 0.0055, sole);
    }
    g
}

/// Crea la jerarquía de entidades del avatar. `mirrored` lo prepara para dibujarse
/// boca abajo como reflejo en el suelo brillante.
pub fn spawn(kit: &mut Kit, spec: &AvatarSpec, at: Transform, mirrored: bool) -> Entity {
    let mat = if mirrored { kit.mats.mirror.clone() } else { kit.mats.toy.clone() };
    let blink = face::materials(kit, spec, mirrored);
    let key = (AvatarSpec { height: 0, ..spec.clone() }.look_key(), spec.is_michael());
    if kit.faces.bodies.len() >= face::KEEP {
        kit.faces.bodies.clear();
    }
    let meshes = &mut kit.meshes;
    let [skull_m, head_m, torso_m, upper_m, fore_r, fore_l, thigh_m, shin_m] = kit
        .faces
        .bodies
        .entry(key)
        .or_insert_with(|| {
            [
                skull_geo(), head_geo(spec), torso_geo(spec), upper_arm_geo(spec), forearm_geo(spec, 1.0), forearm_geo(spec, -1.0),
                thigh_geo(spec), shin_geo(spec),
            ]
            .map(|g| meshes.add(g.build()))
        })
        .clone();
    let c = &mut kit.commands;
    let mut part = |m: &Handle<Mesh>, at: Vec3, kids: &[Entity]| {
        c.spawn((Mesh3d(m.clone()), MeshMaterial3d(mat.clone()), Transform::from_translation(at))).add_children(kids).id()
    };
    let elbows = [&fore_r, &fore_l].map(|m| part(m, Vec3::NEG_Y * UPPER_ARM, &[]));
    let knees = [0, 1].map(|_| part(&shin_m, Vec3::NEG_Y * THIGH, &[]));
    let sides = [(0, 1.0), (1, -1.0)];
    let arms = sides.map(|(i, sx)| part(&upper_m, SHOULDER * Vec3::new(sx, 1.0, 1.0), &[elbows[i]]));
    let legs = sides.map(|(i, sx)| part(&thigh_m, Vec3::new(sx * LEG_X, HIP, 0.0), &[knees[i]]));
    let head = part(&head_m, Vec3::Y * HEAD_UP, &[]);
    let torso = part(&torso_m, Vec3::Y * HIP, &[]);
    let skull = c.spawn((Mesh3d(skull_m), MeshMaterial3d(blink[0].clone()), Transform::IDENTITY)).id();
    c.entity(head).add_child(skull);
    let neck = c.spawn((Transform::from_xyz(0.0, NECK, 0.0), Visibility::default())).add_child(head).id();
    c.entity(torso).add_children(&[neck, arms[0], arms[1]]);
    let body = c
        .spawn((Transform::IDENTITY, Visibility::default()))
        .add_children(&[torso, legs[0], legs[1]])
        .id();
    c.spawn((
        at,
        Visibility::default(),
        AvatarParts { body, torso, neck, arms, elbows, legs, knees, face: Face { skull, blink, open: true }, scale: spec.scale() },
        AvatarAnim::default(),
    ))
    .add_child(body)
    .id()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Todas las combinaciones de un rasgo deben producir geometría finita y ligera.
    #[test]
    fn every_look_builds() {
        for f in Field::ALL {
            for v in 0..f.count() {
                let mut s = AvatarSpec::default();
                *s.field_mut(f) = v as u8;
                for hat in if f == Field::Hair { 0..HAT_NAMES.len() } else { 0..1 } {
                    s.hat = if f == Field::Hat { v as u8 } else { hat as u8 };
                    let total: usize = [
                        skull_geo(), head_geo(&s), torso_geo(&s), upper_arm_geo(&s), forearm_geo(&s, 1.0), thigh_geo(&s), shin_geo(&s),
                    ]
                    .iter()
                    .map(Geo::vertex_count)
                    .sum();
                    assert!((4_000..60_000).contains(&total), "{f:?}={v}: {total} vértices");
                }
            }
        }
        head_geo(&AvatarSpec::michael());
    }

    /// Proporciones de persona: casi cuatro cabezas de alto y piernas largas.
    #[test]
    fn proportions_are_human() {
        let head = 2.0 * HEAD.y;
        let crown = HIP + NECK + HEAD_UP + HEAD.y;
        assert!((1.7..1.82).contains(&crown) && (crown - TOP).abs() < 0.08);
        assert!((3.4..4.2).contains(&(crown / head)));
        assert!(HIP / crown > 0.4);
        // El cuello se ve entre la barbilla y los hombros.
        let chin = NECK + HEAD_UP - HEAD.y;
        assert!(chin > SHOULDER.y + 0.08, "{chin}");
    }
}
