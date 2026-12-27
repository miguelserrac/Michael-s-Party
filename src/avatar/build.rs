//! Construye la malla de un avatar a partir de su `AvatarSpec`.
//!
//! Un avatar mide ~1,55 unidades, apoya los pies en `y = 0` y mira hacia `+Z`.

use std::f32::consts::{PI, TAU};

use bevy::prelude::*;

use super::anim::{AvatarAnim, AvatarParts};
use super::spec::*;
use crate::geo::*;
use crate::kit::Kit;

const HEAD: Vec3 = Vec3::new(0.345, 0.36, 0.33);
/// Centro de la cabeza respecto al cuello.
const HEAD_UP: f32 = 0.33;
pub const HIP: f32 = 0.445;
const SHOULDER: Vec3 = Vec3::new(0.175, 0.36, 0.0);
/// Altura aproximada de la coronilla con escala 1.
pub const TOP: f32 = 1.56;

const INK: Color = hex(0x2a2024);

/// Proyecta un punto 2D de la cara sobre la superficie frontal de la cabeza.
fn on_head(x: f32, y: f32, lift: f32) -> Vec3 {
    let k = (1.0 - (x / HEAD.x).powi(2) - (y / HEAD.y).powi(2)).max(0.0).sqrt();
    Vec3::new(x, y, k * HEAD.z) * (1.0 + lift)
}

fn patch(g: &mut Geo, outline: &[Vec2], lift: f32, color: Color) {
    let mid = outline.iter().sum::<Vec2>() / outline.len() as f32;
    let rim: Vec<Vec3> = outline.iter().map(|p| on_head(p.x, p.y, lift)).collect();
    g.fan(on_head(mid.x, mid.y, lift + 0.004), &rim, |p| p / (HEAD * HEAD), color);
}

fn disc(g: &mut Geo, c: Vec2, r: Vec2, lift: f32, color: Color) {
    let o: Vec<Vec2> = (0..24)
        .map(|i| c + Vec2::from_angle(i as f32 / 24.0 * TAU) * r)
        .collect();
    patch(g, &o, lift, color);
}

fn stroke(g: &mut Geo, pts: impl Iterator<Item = Vec2>, w: f32, color: Color) {
    let p: Vec<Vec3> = pts.map(|p| on_head(p.x, p.y, 0.005)).collect();
    g.tube(&p, w, color);
}

/// Arco de `x0` a `x1` cuya flecha es `sag` (positiva hacia arriba).
fn arc(x0: f32, x1: f32, y0: f32, y1: f32, sag: f32) -> impl Iterator<Item = Vec2> {
    (0..=10).map(move |i| {
        let t = i as f32 / 10.0;
        Vec2::new(x0 + (x1 - x0) * t, y0 + (y1 - y0) * t + sag * 4.0 * t * (1.0 - t))
    })
}

/// Boca abierta: borde superior recto y curva inferior.
fn bowl(w: f32, h: f32, y: f32) -> Vec<Vec2> {
    (0..=16)
        .map(|i| {
            let a = PI + PI * i as f32 / 16.0;
            Vec2::new(w * a.cos(), y + h * a.sin())
        })
        .collect()
}

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Casquete de pelo: una esfera que asoma sobre la cabeza solo donde `region > 0`.
fn hair_shell(g: &mut Geo, color: Color, thick: impl Fn(Vec3) -> f32, region: impl Fn(Vec3) -> f32) {
    g.surface(
        56,
        36,
        true,
        |u, v| {
            let d = sphere_dir(u, v);
            let k = smooth(-0.07, 0.07, region(d));
            d * HEAD * (0.93 + (0.07 + thick(d)) * k)
        },
        |_, _| color,
    );
}

/// Línea de nacimiento del pelo: alta en la frente, baja en la nuca.
fn hairline(d: Vec3, front: f32, back: f32) -> f32 {
    d.y - (back + (front - back) * smooth(-0.35, 0.55, d.z))
}

fn hair(g: &mut Geo, s: &AvatarSpec) {
    let c = hex(HAIR_COLORS[s.hair_color as usize]);
    let dark = darken(c, 0.12);
    // Con chistera, gorra o corona se simplifica lo que atravesaría el sombrero.
    let covered = matches!(s.hat, 1..=3);
    let cap = |g: &mut Geo, t: f32| hair_shell(g, c, |_| t, |d| hairline(d, 0.52, -0.42));
    match s.hair {
        1 => cap(g, 0.08),
        2 => hair_shell(
            g,
            c,
            |d| 0.08 + 0.06 * smooth(0.0, 0.9, d.z),
            |d| hairline(d, 0.36 + 0.28 * d.x, -0.5),
        ),
        3 => {
            cap(g, 0.05);
            if !covered {
                for i in 0..26 {
                    let y = 1.0 - i as f32 / 26.0 * 0.85;
                    let a = i as f32 * 2.399;
                    let r = (1.0 - y * y).sqrt();
                    let d = Vec3::new(r * a.cos(), y, r * a.sin());
                    if hairline(d, 0.55, -0.1) < 0.05 {
                        continue;
                    }
                    let tip = (d + Vec3::Y * 0.35).normalize();
                    g.tube_tapered(
                        &[d * HEAD * 0.9, d * HEAD * 1.12 + tip * 0.04, d * HEAD * 1.1 + tip * 0.17],
                        |v| 0.085 * (1.0 - v) + 0.008,
                        c,
                    );
                }
            }
        }
        4 => {
            cap(g, 0.06);
            for i in 0..90 {
                let y = 1.0 - (i as f32 + 0.5) / 90.0 * 1.6;
                let a = i as f32 * 2.399;
                let r = (1.0 - y * y).max(0.0).sqrt();
                let d = Vec3::new(r * a.cos(), y, r * a.sin());
                if hairline(d, 0.5, -0.45) > 0.0 && !(covered && y > 0.3) {
                    let col = if i % 3 == 0 { dark } else { c };
                    g.ball(d * HEAD * 1.12, 0.085 + 0.015 * (i % 4) as f32, col);
                }
            }
        }
        5 => {
            hair_shell(g, c, |_| 0.09, |d| hairline(d, 0.42 - 0.22 * d.x.abs(), -0.8));
            g.ellipsoid(Vec3::new(0.0, -0.13, -0.13), Vec3::new(0.37, 0.4, 0.22), c);
            for sx in [-1.0, 1.0] {
                g.capsule(Vec3::new(sx * 0.31, 0.02, -0.02), Vec3::new(sx * 0.3, -0.36, 0.02), 0.085, 0.055, c);
            }
        }
        6 => {
            cap(g, 0.07);
            for sx in [-1.0, 1.0] {
                g.ball(Vec3::new(sx * 0.35, 0.06, -0.06), 0.06, hex(OUTFITS[s.outfit as usize]));
                g.capsule(Vec3::new(sx * 0.43, 0.05, -0.07), Vec3::new(sx * 0.5, -0.22, -0.05), 0.095, 0.045, c);
            }
        }
        7 => {
            cap(g, 0.08);
            if !covered {
                g.torus(Vec3::new(0.0, 0.4, -0.06), 0.085, 0.03, hex(OUTFITS[s.outfit as usize]));
                g.sphere(Vec3::new(0.0, 0.5, -0.07), 0.14, c);
            }
        }
        8 => {
            hair_shell(g, dark, |_| 0.015, |d| hairline(d, 0.6, -0.3));
            if !covered {
                for i in 0..9 {
                    let a = 0.75 - i as f32 * 0.24;
                    let d = Vec3::new(0.0, a.cos(), a.sin());
                    let h = 0.2 - 0.012 * (i as f32 - 3.0).powi(2);
                    g.tube_tapered(
                        &[d * HEAD * 0.95, d * (HEAD + h * 0.55), d * (HEAD + h) - Vec3::Z * 0.05],
                        |v| 0.075 * (1.0 - v) + 0.02,
                        c,
                    );
                }
            }
        }
        _ => {}
    }
}

fn hat(g: &mut Geo, s: &AvatarSpec) {
    let accent = hex(OUTFITS[s.outfit as usize]);
    let mut h = Geo::new();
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
            let frame = if s.outfit == 8 { hex(0xff5f7e) } else { hex(0x33384d) };
            for sx in [-1.0, 1.0] {
                let ring: Vec<Vec3> = (0..=28)
                    .map(|i| {
                        let p = Vec2::new(sx * 0.13, -0.005) + Vec2::from_angle(i as f32 / 28.0 * TAU) * 0.098;
                        on_head(p.x, p.y, 0.0) * Vec3::new(1.0, 1.0, 0.0) + Vec3::Z * (HEAD.z + 0.012 - p.x.abs() * 0.28)
                    })
                    .collect();
                h.tube(&ring, 0.014, frame);
                h.tube(&[Vec3::new(sx * 0.225, 0.02, 0.28), Vec3::new(sx * 0.35, 0.03, 0.12), Vec3::new(sx * 0.36, 0.02, -0.02)], 0.012, frame);
            }
            h.tube(&[Vec3::new(-0.04, 0.02, 0.335), Vec3::new(0.0, 0.035, 0.345), Vec3::new(0.04, 0.02, 0.335)], 0.012, frame);
            g.append(&h, Transform::IDENTITY);
        }
        5 => {
            let c = if s.outfit == 1 { hex(0xffc928) } else { hex(0xff4f6d) };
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
        _ => {}
    }
}

fn head_geo(s: &AvatarSpec) -> Geo {
    let mut g = Geo::new();
    let skin = hex(SKINS[s.skin as usize]);
    let shade = mix(skin, hex(0xc8553d), 0.22);
    g.ellipsoid_res(Vec3::ZERO, HEAD, skin, 40, 26);
    for sx in [-1.0, 1.0] {
        g.ellipsoid(Vec3::new(sx * 0.342, -0.02, -0.01), Vec3::new(0.045, 0.075, 0.055), skin);
        disc(&mut g, Vec2::new(sx * 0.2, -0.095), Vec2::new(0.045, 0.03), 0.006, mix(skin, hex(0xff6f6f), 0.28));
    }
    match s.nose {
        0 => { g.sphere(Vec3::new(0.0, -0.065, 0.325), 0.034, shade); }
        1 => { g.sphere(Vec3::new(0.0, -0.065, 0.325), 0.055, shade); }
        2 => { g.ellipsoid(Vec3::new(0.0, -0.055, 0.33), Vec3::new(0.036, 0.072, 0.075), shade); }
        _ => { g.ellipsoid(Vec3::new(0.0, -0.07, 0.32), Vec3::new(0.066, 0.034, 0.045), shade); }
    }
    let brow = darken(hex(HAIR_COLORS[s.hair_color as usize]), 0.25);
    for sx in [-1.0f32, 1.0] {
        let (inner, outer) = (sx * 0.075, sx * 0.185);
        let (yi, yo, sag, w) = match s.brows {
            0 => (0.125, 0.12, 0.02, 0.011),
            1 => (0.125, 0.125, 0.0, 0.013),
            2 => (0.1, 0.15, 0.008, 0.015),
            3 => (0.15, 0.105, 0.01, 0.012),
            _ => (0.128, 0.122, 0.018, 0.024),
        };
        stroke(&mut g, arc(inner, outer, yi, yo, sag), w, brow);
    }
    let red = hex(0x9c2f3c);
    match s.mouth {
        0 => stroke(&mut g, arc(-0.09, 0.09, -0.15, -0.15, -0.045), 0.011, INK),
        1 => {
            patch(&mut g, &bowl(0.1, 0.095, -0.14), 0.01, red);
            disc(&mut g, Vec2::new(0.0, -0.207), Vec2::new(0.05, 0.022), 0.018, hex(0xff8a94));
            patch(&mut g, &[Vec2::new(-0.082, -0.143), Vec2::new(-0.07, -0.163), Vec2::new(0.07, -0.163), Vec2::new(0.082, -0.143)], 0.018, Color::WHITE);
        }
        2 => stroke(&mut g, arc(-0.06, 0.1, -0.172, -0.138, -0.03), 0.011, INK),
        3 => stroke(&mut g, arc(-0.055, 0.055, -0.165, -0.165, -0.006), 0.011, INK),
        4 => {
            disc(&mut g, Vec2::new(0.0, -0.175), Vec2::new(0.036, 0.044), 0.01, INK);
            disc(&mut g, Vec2::new(0.0, -0.186), Vec2::new(0.02, 0.022), 0.018, red);
        }
        _ => {
            patch(&mut g, &bowl(0.1, 0.07, -0.14), 0.01, Color::WHITE);
            let rim = bowl(0.1, 0.07, -0.14);
            stroke(&mut g, rim.iter().copied().chain(std::iter::once(rim[0])), 0.008, INK);
        }
    }
    hair(&mut g, s);
    hat(&mut g, s);
    g
}

fn eyes_geo(s: &AvatarSpec) -> Geo {
    let mut g = Geo::new();
    for sx in [-1.0f32, 1.0] {
        let c = Vec2::new(sx * 0.128, 0.0);
        let glint = |g: &mut Geo, dx: f32, dy: f32, r: f32| {
            disc(g, c + Vec2::new(dx, dy), Vec2::splat(r), 0.034, Color::WHITE)
        };
        match s.eyes {
            0 => {
                disc(&mut g, c, Vec2::splat(0.044), 0.014, INK);
                glint(&mut g, 0.014, 0.016, 0.013);
            }
            1 => {
                disc(&mut g, c, Vec2::new(0.036, 0.064), 0.014, INK);
                glint(&mut g, 0.01, 0.028, 0.013);
            }
            2 => {
                disc(&mut g, c, Vec2::splat(0.083), 0.01, INK);
                disc(&mut g, c, Vec2::splat(0.074), 0.016, Color::WHITE);
                disc(&mut g, c - Vec2::new(sx * 0.012, 0.0), Vec2::splat(0.044), 0.023, hex(0x3b9ad9));
                disc(&mut g, c - Vec2::new(sx * 0.012, 0.0), Vec2::splat(0.026), 0.029, INK);
                glint(&mut g, 0.006, 0.022, 0.013);
            }
            3 => stroke(&mut g, arc(c.x - 0.052, c.x + 0.052, -0.02, -0.02, 0.05), 0.012, INK),
            4 => {
                let half: Vec<Vec2> = (0..=16)
                    .map(|i| c + Vec2::from_angle(PI + PI * i as f32 / 16.0) * Vec2::new(0.052, 0.05))
                    .collect();
                patch(&mut g, &half, 0.014, INK);
                stroke(&mut g, arc(c.x - 0.062, c.x + 0.062, 0.002, 0.002, 0.008), 0.01, INK);
                glint(&mut g, 0.014, -0.014, 0.01);
            }
            _ => {
                disc(&mut g, c, Vec2::new(0.056, 0.072), 0.014, INK);
                disc(&mut g, c - Vec2::Y * 0.022, Vec2::new(0.036, 0.034), 0.021, hex(0x7a4fd0));
                glint(&mut g, 0.018, 0.026, 0.02);
                glint(&mut g, -0.018, -0.026, 0.01);
                stroke(&mut g, arc(c.x + sx * 0.05, c.x + sx * 0.085, 0.04, 0.066, 0.0), 0.007, INK);
            }
        }
    }
    g
}

fn torso_geo(s: &AvatarSpec) -> Geo {
    let main = hex(OUTFITS[s.outfit as usize]);
    let mut g = Geo::new();
    g.lathe(
        Vec3::ZERO,
        &[
            (0.0, -0.045), (0.09, -0.035), (0.15, -0.005), (0.185, 0.05), (0.196, 0.12), (0.19, 0.2),
            (0.176, 0.28), (0.156, 0.35), (0.12, 0.405), (0.07, 0.435), (0.0, 0.44),
        ],
        32,
        main,
    );
    let pants = pants_color(s);
    if s.is_michael() {
        g.paint(|p, _| {
            if p.y < 0.03 {
                pants
            } else if p.z > 0.04 && p.x.abs() < 0.035 + (p.y - 0.03) * 0.26 {
                Color::WHITE
            } else {
                hex(0x6a3fd0)
            }
        });
        for sx in [-1.0, 1.0] {
            g.append(
                Geo::new().ellipsoid(Vec3::ZERO, Vec3::new(0.075, 0.05, 0.03), hex(0xff2f92)),
                Transform::from_xyz(sx * 0.065, 0.39, 0.13).with_rotation(Quat::from_rotation_z(sx * 0.25)),
            );
        }
        g.ball(Vec3::new(0.0, 0.39, 0.145), 0.03, hex(0xd61f77));
        for y in [0.13, 0.22] {
            g.ball(Vec3::new(0.0, y, 0.186), 0.014, INK);
        }
    } else {
        // Un ribete claro en el cuello y una chapa en el pecho rompen el color plano.
        g.paint(|p, _| if p.y < 0.03 { pants } else { main });
        g.torus(Vec3::new(0.0, 0.415, 0.0), 0.1, 0.022, lighten(main, 0.72));
        g.append(
            Geo::new().cylinder(Vec3::ZERO, 0.04, 0.02, 0.008, lighten(main, 0.72)),
            Transform::from_xyz(0.075, 0.27, 0.155)
                .with_rotation(Quat::from_euler(EulerRot::YXZ, 0.45, PI / 2.0 - 0.18, 0.0)),
        );
    }
    g
}

fn pants_color(s: &AvatarSpec) -> Color {
    if matches!(s.outfit, 8) { hex(0x8b93a8) } else { hex(0x3b4058) }
}

fn arm_geo(s: &AvatarSpec) -> Geo {
    let main = if s.is_michael() { hex(0x6a3fd0) } else { hex(OUTFITS[s.outfit as usize]) };
    let mut g = Geo::new();
    g.capsule(Vec3::ZERO, Vec3::NEG_Y * 0.26, 0.066, 0.052, main);
    g.torus(Vec3::NEG_Y * 0.275, 0.044, 0.018, lighten(main, 0.72));
    let hand = if s.is_michael() { Color::WHITE } else { hex(SKINS[s.skin as usize]) };
    g.ellipsoid(Vec3::new(0.0, -0.345, 0.0), Vec3::new(0.066, 0.074, 0.066), hand);
    g
}

fn leg_geo(s: &AvatarSpec) -> Geo {
    let mut g = Geo::new();
    g.capsule(Vec3::ZERO, Vec3::NEG_Y * 0.34, 0.083, 0.062, pants_color(s));
    let shoe = if s.is_michael() { INK } else { hex(0xf4f5fa) };
    g.surface(
        20,
        12,
        true,
        |u, v| {
            let p = sphere_dir(u, v) * Vec3::new(0.086, 0.085, 0.135) + Vec3::new(0.0, -0.385, 0.04);
            Vec3::new(p.x, p.y.max(-HIP), p.z)
        },
        |p, _| if p.y < -HIP + 0.022 { darken(shoe, 0.25) } else { shoe },
    );
    g
}

/// Crea la jerarquía de entidades del avatar. `mirrored` lo prepara para dibujarse
/// boca abajo como reflejo en el suelo brillante.
pub fn spawn(kit: &mut Kit, spec: &AvatarSpec, at: Transform, mirrored: bool) -> Entity {
    let mat = if mirrored { kit.mats.mirror.clone() } else { kit.mats.toy.clone() };
    let parts = [
        torso_geo(spec), head_geo(spec), eyes_geo(spec), arm_geo(spec), leg_geo(spec),
    ]
    .map(|g| kit.meshes.add(g.build()));
    let [torso_m, head_m, eyes_m, arm_m, leg_m] = parts;
    let c = &mut kit.commands;
    let up = Vec3::Y * HEAD_UP;
    let eyes = c.spawn((Mesh3d(eyes_m), MeshMaterial3d(mat.clone()), Transform::IDENTITY)).id();
    let head = c
        .spawn((Mesh3d(head_m), MeshMaterial3d(mat.clone()), Transform::from_translation(up)))
        .add_child(eyes)
        .id();
    let neck = c.spawn((Transform::from_xyz(0.0, 0.42, 0.0), Visibility::default())).add_child(head).id();
    let arms = [1.0, -1.0].map(|sx| {
        c.spawn((
            Mesh3d(arm_m.clone()),
            MeshMaterial3d(mat.clone()),
            Transform::from_translation(SHOULDER * Vec3::new(sx, 1.0, 1.0)),
        ))
        .id()
    });
    let torso = c
        .spawn((Mesh3d(torso_m), MeshMaterial3d(mat.clone()), Transform::from_xyz(0.0, HIP, 0.0)))
        .add_children(&[neck, arms[0], arms[1]])
        .id();
    let legs = [1.0, -1.0].map(|sx| {
        c.spawn((
            Mesh3d(leg_m.clone()),
            MeshMaterial3d(mat.clone()),
            Transform::from_xyz(sx * 0.09, HIP, 0.0),
        ))
        .id()
    });
    let body = c
        .spawn((Transform::IDENTITY, Visibility::default()))
        .add_children(&[torso, legs[0], legs[1]])
        .id();
    c.spawn((
        at,
        Visibility::default(),
        AvatarParts { body, torso, neck, eyes, arms, legs, scale: spec.scale() },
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
                for hat in 0..HAT_NAMES.len() {
                    s.hat = if f == Field::Hat { v as u8 } else { hat as u8 };
                    let total: usize = [head_geo(&s), eyes_geo(&s), torso_geo(&s), arm_geo(&s), leg_geo(&s)]
                        .iter()
                        .map(Geo::vertex_count)
                        .sum();
                    assert!((2_000..40_000).contains(&total), "{f:?}={v}: {total} vértices");
                }
            }
        }
        head_geo(&AvatarSpec::michael());
    }
}
