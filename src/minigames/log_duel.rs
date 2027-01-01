//! Pelea en el tronco: empujar, esquivar o hacer una finta, y el agua esperando abajo.

use std::f32::consts::{PI, TAU};

use super::decor::*;
use super::shared::*;
use super::table::*;
use super::*;
use crate::avatar::{Anim, AvatarAnim};
use crate::booth::dressed;
use crate::network::{Choice, Pad};
use crate::props;
use crate::textures::Tex;

const WINS: u32 = 2;
const CHOOSE: f32 = 6.0;
const CLASH: f32 = 2.6;
/// Tablas seguidas que se aguantan antes de que el tronco decida.
const TIES: u32 = 4;
const TOP: f32 = 0.0;
const SEA: f32 = -3.4;

pub const NAMES: [&str; 3] = ["Empujar", "Esquivar", "Finta"];
const PUSH: u8 = 0;
const DODGE: u8 = 1;
const FEINT: u8 = 2;

pub fn moves() -> Vec<Choice> {
    vec![Choice::new("Empujar", "#f0535a"), Choice::new("Esquivar", "#3f9df5"), Choice::new("Finta", "#ffb627")]
}

/// Empujar > Finta > Esquivar > Empujar. Dice quién gana, o nadie si repiten.
pub fn beats(a: u8, b: u8) -> Option<usize> {
    let wins = |x: u8, y: u8| matches!((x, y), (PUSH, FEINT) | (FEINT, DODGE) | (DODGE, PUSH));
    if wins(a, b) { Some(0) } else if wins(b, a) { Some(1) } else { None }
}

/// La CPU mira lo que más repite el rival y, según el nivel, le gana la partida.
fn guess(level: Difficulty, past: &[u8], dice: impl Fn() -> f32) -> u8 {
    let any = (dice() * 3.0) as u8 % 3;
    if past.is_empty() || dice() > by_level(level, [0.0, 0.3, 0.55]) {
        return any;
    }
    let usual = (0..3u8).max_by_key(|k| past.iter().filter(|p| *p == k).count()).unwrap_or(any);
    (0..3u8).find(|k| beats(*k, usual) == Some(0)).unwrap_or(any)
}

enum Stage {
    Choose,
    Clash { winner: Option<usize>, slip: bool },
    End(usize),
}

#[derive(Resource)]
struct Bridge {
    pair: [usize; 2],
    stage: Stage,
    since: f32,
    pick: [Option<u8>; 2],
    due: [f32; 2],
    past: [Vec<u8>; 2],
    wins: [u32; 2],
    ties: u32,
    log: Entity,
    splashed: bool,
    told: bool,
}

pub fn plugin(app: &mut App) {
    install(app, MinigameId::LogDuel, setup, play);
}

/// Paso suave de 0 a 1 entre `a` y `b`.
fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn log() -> Geo {
    let mut g = Geo::new();
    // El musgo ha crecido por arriba, a manchas.
    let moss = |p: Vec3| smooth(0.1, 0.7, (p.x * 1.7).sin() * (p.x * 0.63 + 1.0).cos() + 0.35 * (p.z * 7.0 + p.x * 3.0).sin()) * smooth(TOP - 0.42, TOP - 0.05, p.y);
    g.tex(Tex::Bark).surface(90, 34, false, |u, v| {
        let a = v * TAU;
        let x = -5.2 + 10.4 * u;
        let r = 0.56 + 0.03 * (a * 7.0 + x * 0.6).sin() + 0.02 * (x * 3.1).sin();
        Vec3::new(x, TOP - 0.54 + a.cos() * r, -a.sin() * r)
    }, |p, _| mix(mix(hex(0x7d4f2c), hex(0xc98f5a), smooth(TOP - 1.0, TOP, p.y)), hex(0x6fae3c), 0.85 * moss(p)));
    for s in [-1.0f32, 1.0] {
        let q = Quat::from_rotation_z(-s * PI / 2.0);
        let mut e = Geo::new();
        for (k, r) in [0.56f32, 0.43, 0.3, 0.17].into_iter().enumerate() {
            e.tex(Tex::Wood).cylinder(Vec3::Y * (0.012 * k as f32), r, 0.02, 0.005, if k % 2 == 0 { hex(0xe8bf86) } else { hex(0xcf9a5e) });
        }
        g.append(&e, Transform::from_xyz(s * 5.2, TOP - 0.54, 0.0).with_rotation(q));
        // Una rama tronchada con sus hojas y setas.
        g.tex(Tex::Bark).tube_tapered(&[Vec3::new(s * 3.5, TOP - 0.45, 0.3), Vec3::new(s * 3.9, TOP - 0.1, 0.85), Vec3::new(s * 4.1, TOP + 0.35, 1.0)], |t| 0.17 - 0.08 * t, hex(0x9a6538));
        for k in 0..5 {
            let a = k as f32 * 1.3;
            g.tex(Tex::Leaf).ellipsoid_res(Vec3::new(s * 4.1 + 0.2 * a.cos(), TOP + 0.4 + 0.05 * k as f32, 1.0 + 0.2 * a.sin()), Vec3::new(0.2, 0.05, 0.13), mix(hex(0x6cc24f), hex(0xa4dc5a), dice(k)), 10, 6);
        }
        for (k, x) in [2.55f32, 2.8, 3.0].into_iter().enumerate() {
            let at = Vec3::new(s * x, TOP - 0.16 - 0.06 * k as f32, 0.42);
            let h = [0.2, 0.28, 0.16][k];
            g.tex(Tex::Plain).capsule(at, at + Vec3::Y * h, 0.035, 0.03, CREAM);
            g.lathe(at + Vec3::Y * h, &[(0.0, -0.01), (h * 0.62, 0.0), (h * 0.5, h * 0.32), (0.0, h * 0.5)], 16, hex(0xe8503c));
            g.ball(at + Vec3::new(0.02, h * 1.38, h * 0.3), 0.022, Color::WHITE).ball(at + Vec3::new(-0.05, h * 1.25, h * 0.45), 0.018, Color::WHITE);
        }
        for x in [4.68f32, 4.8, 4.92] {
            // Sogas que sujetan el tronco, con tres vueltas.
            g.tex(Tex::Cloth).torus_oriented(Vec3::new(s * x, TOP - 0.54, 0.0), Quat::from_rotation_z(PI / 2.0), 0.61, 0.055, hex(0xe2c088));
        }
        for z in [-0.5f32, 0.5] {
            g.capsule(Vec3::new(s * 4.8, TOP - 0.3, z), Vec3::new(s * 5.6, TOP + 4.4, z * 1.6), 0.055, 0.055, hex(0xe2c088));
        }
    }
    // Lianas que cuelgan hacia el agua.
    for k in 0..11usize {
        let x = -4.3 + 0.86 * k as f32 + 0.4 * dice(k);
        let l = 0.5 + 1.0 * dice(k + 20);
        let at = |t: f32| Vec3::new(x + 0.08 * (t * 5.0 + k as f32).sin(), TOP - 0.4 - l * t, 0.56 + 0.06 * (t * PI).sin());
        g.tex(Tex::Leaf).tube(&(0..=5).map(|j| at(j as f32 / 5.0)).collect::<Vec<_>>(), 0.018, hex(0x4f8a38));
        for j in 1..5 {
            let side = if j % 2 == 0 { 1.0 } else { -1.0 };
            g.ellipsoid_res(at(j as f32 / 4.6) + Vec3::new(side * 0.07, 0.0, 0.03), Vec3::new(0.09, 0.055, 0.02), mix(hex(0x5fae45), hex(0x9bd968), dice(k * 5 + j)), 8, 5);
        }
    }
    g
}

/// Medio ancho del cañón a la altura de los duelistas, y dónde queda el fondo.
const GORGE: f32 = 5.1;
const BACK: f32 = -12.5;

/// Contorno del cañón, de la izquierda de la cámara a la derecha pasando por el fondo: el punto
/// del borde y hacia dónde queda la tierra.
fn rim(u: f32) -> (Vec2, Vec2) {
    let (l, e) = (0.34, Vec2::new(-GORGE, -6.0));
    if u < l {
        return (Vec2::new(-9.4, 9.0).lerp(e, u / l), Vec2::new(-0.97, -0.25));
    }
    if u > 1.0 - l {
        let (p, n) = rim(1.0 - u);
        return (p * Vec2::new(-1.0, 1.0), n * Vec2::new(-1.0, 1.0));
    }
    let a = (u - l) / (1.0 - 2.0 * l) * PI;
    (Vec2::new(-GORGE * a.cos(), -6.0 + (BACK + 6.0) * a.sin()), Vec2::new(-a.cos(), -a.sin()).normalize())
}

/// Altura del borde sobre el agua: baja junto al público, alta al fondo y con una muesca por
/// la que se descuelga la cascada.
fn crest(p: Vec2) -> f32 {
    let far = smooth(6.4, 10.5, -p.y);
    4.7 + far * (4.0 - 1.5 * (1.0 - smooth(1.7, 2.6, p.x.abs()))) + 0.18 * (p.x * 1.3 + p.y * 0.9).sin()
}

/// Cocodrilo a flor de agua: ojos, morro y sierra del lomo.
fn croc() -> Geo {
    let mut g = Geo::new();
    let (green, belly) = (hex(0x5d9a4a), hex(0xc8d88a));
    g.tex(Tex::Bark).ellipsoid(Vec3::new(-0.2, -0.05, 0.0), Vec3::new(1.05, 0.2, 0.36), green);
    g.ellipsoid(Vec3::new(1.15, -0.02, 0.0), Vec3::new(0.62, 0.13, 0.21), green).ellipsoid(Vec3::new(1.15, -0.09, 0.0), Vec3::new(0.6, 0.1, 0.2), belly);
    g.tube_tapered(&[Vec3::new(-1.0, 0.0, 0.0), Vec3::new(-1.7, 0.02, 0.18), Vec3::new(-2.3, 0.0, -0.05)], |t| 0.2 * (1.0 - 0.85 * t), green);
    for k in 0..9 {
        g.cone(Vec3::new(0.55 - 0.26 * k as f32, 0.1 - 0.012 * k as f32, 0.0), 0.075, 0.15, darken(green, 0.18));
    }
    g.tex(Tex::Plain);
    for s in [-1.0f32, 1.0] {
        g.ball(Vec3::new(0.72, 0.17, s * 0.16), 0.115, green).ball(Vec3::new(0.78, 0.2, s * 0.18), 0.085, hex(0xfff2b0)).ball(Vec3::new(0.85, 0.21, s * 0.19), 0.045, COAL);
        g.ball(Vec3::new(1.68, 0.09, s * 0.08), 0.05, darken(green, 0.15));
        for k in 0..4 {
            g.cone(Vec3::new(1.05 + 0.17 * k as f32, 0.0, s * 0.2), 0.03, -0.08, Color::WHITE);
        }
    }
    g
}

/// Cabezón de piedra que escupe agua por la boca.
fn idol() -> Geo {
    let mut g = Geo::new();
    let (stone, dark) = (hex(0xb8aa92), hex(0x6a5f52));
    g.tex(Tex::Masonry).rounded_box(Vec3::Y * 1.5, Vec3::new(1.0, 1.5, 0.7), 0.25, stone);
    g.rounded_box(Vec3::new(0.0, 2.32, 0.72), Vec3::new(0.95, 0.17, 0.2), 0.08, lighten(stone, 0.12));
    g.rounded_box(Vec3::new(0.0, 1.62, 0.8), Vec3::new(0.2, 0.5, 0.2), 0.1, lighten(stone, 0.08));
    g.tex(Tex::Plain).rounded_box(Vec3::new(0.0, 0.78, 0.68), Vec3::new(0.56, 0.24, 0.1), 0.08, dark);
    g.tex(Tex::Masonry).torus_oriented(Vec3::new(0.0, 0.78, 0.7), Quat::from_rotation_x(PI / 2.0), 0.42, 0.1, lighten(stone, 0.1));
    for s in [-1.0f32, 1.0] {
        g.tex(Tex::Plain).cylinder_z(Vec3::new(s * 0.48, 1.95, 0.68), 0.24, 0.08, dark);
        g.tex(Tex::Lamp).cylinder_z(Vec3::new(s * 0.48, 1.95, 0.74), 0.13, 0.06, hex(0xffc85a));
        g.tex(Tex::Masonry).rounded_box(Vec3::new(s * 1.08, 1.6, 0.0), Vec3::new(0.16, 0.6, 0.35), 0.1, stone);
    }
    for k in 0..5 {
        g.tex(Tex::Masonry).rounded_box(Vec3::new((k as f32 - 2.0) * 0.42, 3.1 + 0.12 * (2.0 - (k as f32 - 2.0).abs()), 0.1), Vec3::new(0.17, 0.32, 0.4), 0.06, if k % 2 == 0 { hex(0xd8694a) } else { hex(0x3f9f8f) });
    }
    g
}

fn scenery(kit: &mut Kit) -> Vec<Entity> {
    let set = kit.scenery("log_duel", 0, || {
        let mut g = Geo::new();
        // Paredes del cañón, en capas, y la pradera de arriba con su borde descolgado.
        let strata = [hex(0xa07a5c), hex(0xc79a70), hex(0x8e6e58), hex(0xd8b184), hex(0xb08564)];
        let wall = |u: f32, h: f32| {
            let (p, out) = rim(u);
            let b = 0.32 * (h * 2.3 + (u * 21.0).sin()).sin() + 0.3 * (u * 57.0 + h * 0.7).sin() * (h * 0.9 + u * 13.0).cos() + 0.16 * (u * 131.0 + h * 3.0).sin();
            p + out * (b + 0.11 * h - 0.3)
        };
        g.tex(Tex::Rock).surface(150, 26, false, |u, v| {
            let h = -0.6 + (crest(rim(u).0) + 0.6) * v;
            let p = wall(u, h);
            Vec3::new(p.x, SEA + h, p.y)
        }, |p, _| {
            let band = (p.y + 0.25 * (p.x * 0.8 + p.z * 0.6).sin()) * 1.15 + 20.0;
            let (i, f) = (band as usize, smooth(0.35, 0.65, band.fract()));
            let c = mix(strata[i % 5], strata[(i + 1) % 5], f);
            // Húmeda y verdosa al pie; dorada arriba.
            mix(mix(c, hex(0x5f7d58), 0.75 * smooth(SEA + 0.9, SEA + 0.1, p.y)), lighten(c, 0.2), smooth(SEA + 3.0, SEA + 7.0, p.y))
        });
        g.tex(Tex::Grass).surface(150, 14, false, |u, v| {
            let (p, out) = rim(u);
            let h = crest(p);
            let drip = 0.32 + 0.28 * (u * 173.0).sin().abs();
            if v < 0.16 {
                // El borde, que cuelga un poco.
                let k = v / 0.16;
                let q = p + out * (0.11 * h - 0.85 + 0.35 * k * k);
                return Vec3::new(q.x, SEA + h + 0.12 - drip * (1.0 - k) * (1.0 - k), q.y);
            }
            let d = ((v - 0.16) / 0.84).powi(2) * 34.0;
            let q = p + out * (0.11 * h - 0.5 + d);
            Vec3::new(q.x, SEA + h + 0.12 + 0.05 * d + 0.3 * (d * 0.5 + u * 40.0).sin() * smooth(1.5, 5.0, d), q.y)
        }, |p, _| mix(hex(0x9cc454), hex(0xdcec86), 0.5 + 0.5 * (p.x * 0.7 + (p.z * 0.6).sin() * 2.0).sin()));
        let ledge = |u: f32, d: f32| {
            let (p, out) = rim(u);
            let (h, q) = (crest(p), p + out * (0.11 * crest(p) + d));
            Vec3::new(q.x, SEA + h + 0.12 + 0.05 * d, q.y)
        };
        // Selva: árboles y palmeras detrás, matas y flores asomadas al borde, lianas por la pared.
        for k in 0..46usize {
            let u = 0.05 + 0.9 * (k as f32 + 0.6 * dice(k)) / 46.0;
            if (u - 0.5).abs() < 0.035 {
                continue;
            }
            let at = |d: f32, yaw: f32, s: f32| Transform::from_translation(ledge(u, d)).with_rotation(Quat::from_rotation_y(yaw)).with_scale(Vec3::splat(s));
            let s = 1.5 + 0.9 * dice(k + 8);
            match k % 4 {
                0 => { g.append(&props::palm(0.35 * (0.5 - u).signum()), at(2.3 + 1.6 * dice(k + 3), k as f32, s * 0.9)); }
                _ => { g.append(&props::tree(mix(hex(0x3a9448), hex(0xa4d64e), dice(k + 2)), k as f32), at(2.8 + 4.5 * dice(k + 5), k as f32, s)); }
            }
            g.append(&props::bush(mix(hex(0x449a42), hex(0x86c84c), dice(k + 12)), k as f32), at(1.7 + 0.5 * dice(k), k as f32, 0.75));
            if k % 2 == 0 {
                g.append(&props::flowers([hex(0xff6fa5), hex(0xffd23a), hex(0xff8a3c), hex(0xc58cff)][k / 2 % 4], k as f32), at(0.25, 0.0, 1.3));
            }
            // Liana: cuelga del borde pegada a la roca.
            let (p, out) = rim(u);
            let h = crest(p);
            let l = 1.2 + 2.4 * dice(k + 31);
            let line = |t: f32| {
                let q = wall(u, h - l * t) - out * 0.16;
                Vec3::new(q.x, SEA + h - l * t, q.y)
            };
            g.tex(Tex::Leaf).tube(&(0..=6).map(|j| line(j as f32 / 6.0)).collect::<Vec<_>>(), 0.035, hex(0x4a8436));
            for j in 1..7usize {
                g.ellipsoid_res(line(j as f32 / 6.2) - (out * 0.06).extend(0.0).xzy(), Vec3::new(0.19, 0.11, 0.19), mix(hex(0x4f9e3e), hex(0x9edb58), dice(k * 7 + j)), 9, 6);
            }
        }
        for k in 0..26usize {
            let u = 0.06 + 0.88 * k as f32 / 25.0;
            let (p, out) = rim(u);
            let q = p - out * (0.15 + 0.5 * dice(k + 6));
            g.append(&props::rock(mix(hex(0x8f8574), hex(0xc4b59c), dice(k)), k as f32), put(q.x, SEA - 0.15, q.y, k as f32, 0.45 + 0.6 * dice(k + 2)));
        }
        // Dos cabezones de piedra flanquean la cascada.
        for s in [-1.0f32, 1.0] {
            g.append(&idol(), put(s * 3.25, SEA - 0.15, -9.4, -s * 0.42, 1.05));
            // Postes que aguantan las sogas.
            for z in [-0.9f32, 0.9] {
                g.tex(Tex::Bark).capsule(Vec3::new(s * 5.7, SEA - 0.5, z), Vec3::new(s * 5.6, TOP + 4.7, z), 0.24, 0.18, hex(0xa87446));
                for y in [-1.6f32, 0.9, 3.4] {
                    g.tex(Tex::Cloth).torus(Vec3::new(s * 5.65, TOP + y, z), 0.21, 0.05, hex(0xe2c088));
                }
            }
            g.tex(Tex::Bark).capsule(Vec3::new(s * 5.6, TOP + 4.5, -1.2), Vec3::new(s * 5.6, TOP + 4.5, 1.2), 0.14, 0.14, hex(0xa87446));
            g.append(&flag(if s < 0.0 { SKY } else { TEAM[0] }, 1.6), put(s * 5.6, TOP + 4.5, 0.0, if s < 0.0 { 0.0 } else { PI }, 1.0));
            // Hojas enormes en primer plano, a los lados.
            for k in 0..7usize {
                let a = 0.25 + 0.36 * k as f32;
                let root = Vec3::new(s * 4.6, -2.7, 4.6);
                let d = Vec3::new(-s * a.cos(), a.sin() * 1.15, 0.12 * (k as f32 - 3.0));
                let len = 1.35 + 0.35 * dice(k);
                g.tex(Tex::Leaf).surface(7, 14, false, |u, v| {
                    let w = 0.24 * (v * PI).sin().max(0.0).powf(0.7) * (1.0 - 0.35 * (v * 26.0).sin().abs());
                    let side = Vec3::new(-d.y, d.x, 0.0).normalize();
                    root + d * len * v + side * (u * 2.0 - 1.0) * w + Vec3::new(0.0, -0.5 * v * v, 0.09 * (1.0 - (u * 2.0 - 1.0).abs()))
                }, |_, _| mix(hex(0x2f7a3c), hex(0x5fb04a), dice(k + 3)));
                g.surface(7, 14, false, |u, v| {
                    let w = 0.24 * (v * PI).sin().max(0.0).powf(0.7) * (1.0 - 0.35 * (v * 26.0).sin().abs());
                    let side = Vec3::new(-d.y, d.x, 0.0).normalize();
                    root + d * len * v - side * (u * 2.0 - 1.0) * w + Vec3::new(0.0, -0.5 * v * v, 0.085 * (1.0 - (u * 2.0 - 1.0).abs()))
                }, |_, _| mix(hex(0x2f7a3c), hex(0x5fb04a), dice(k + 3)));
            }
        }
        g
    });
    let mut kids = vec![set];
    // La cascada se descuelga por la muesca, con hebras y espuma en los bordes.
    let fall = kit.mats.waterfall.clone();
    let drop = |kit: &mut Kit, at: Vec3, yaw: f32, w: f32, h: f32, bulge: f32| {
        let mut f = Geo::new();
        f.tex(Tex::Water).surface(12, 34, false, |u, v| Vec3::new((u * 2.0 - 1.0) * w * (1.12 - 0.12 * v), h * v, bulge * (1.0 - v * v) - 1.6 * v.powi(12) + 0.1 * (u * 13.0).sin()), |_, _| Color::WHITE);
        f.weigh(|p, _| Vec4::new(0.62, (p.x / w).abs().min(1.0) * 0.8, 0.0, 1.0));
        f.map_uv(|p| Vec2::new(p.x * 1.5, p.y * 1.9));
        kit.geo(f, &fall, Transform::from_translation(at).with_rotation(Quat::from_rotation_y(yaw)))
    };
    kids.push(drop(kit, Vec3::new(0.0, SEA - 0.1, BACK + 0.9), 0.0, 1.75, 7.35, 0.7));
    for s in [-1.0f32, 1.0] {
        kids.push(drop(kit, Vec3::new(s * 2.95, SEA - 0.1, -8.72), -s * 0.42, 0.3, 0.85, 0.35));
    }
    // Poza: honda en el centro, orilla con espuma y rizos bajo la cascada.
    let mut w = Geo::new();
    w.tex(Tex::Water).surface(48, 60, false, |u, v| Vec3::new((u * 2.0 - 1.0) * 10.0, SEA, 12.0 - 26.0 * v), |_, _| Color::WHITE);
    w.weigh(|p, _| {
        let half = if p.z > -6.0 { GORGE + (p.z + 6.0) * 0.287 } else { GORGE * (1.0 - ((p.z + 6.0) / (BACK + 6.0)).powi(2)).max(0.0).sqrt() };
        let shore = ((half - p.x.abs()) / 5.0).clamp(0.03, 1.0);
        let foot = Vec2::new(p.x / 2.6, (p.z - BACK - 1.6) / 2.0).length();
        Vec4::new(shore * 0.62, 0.0, 0.85 * (1.0 - foot).clamp(0.0, 1.0), 1.0)
    });
    let sea = kit.mats.sea.clone();
    kids.push(kit.geo(w, &sea, Transform::IDENTITY));
    for k in 0..9 {
        let mut f = Geo::new();
        f.tex(Tex::Plain).ellipsoid(Vec3::ZERO, Vec3::new(0.6, 0.38, 0.45), Color::WHITE);
        let at = Vec3::new(-2.0 + 0.5 * k as f32, SEA + 0.02, BACK + 1.7 + 0.35 * dice(k));
        let e = kit.toy(f, Transform::from_translation(at));
        kit.commands.entity(e).insert(Bob { base: at, amp: 0.14, speed: 3.0, phase: k as f32 * 1.4 });
        kids.push(e);
    }
    // Arcoíris en la bruma y rayos de sol que se cuelan entre los árboles.
    let light = light_material(kit);
    let mut arc = Geo::new();
    let hues = [hex(0xff4a4a), hex(0xff9a3a), hex(0xffe24a), hex(0x5fe06a), hex(0x4aa8ff), hex(0x9a6aff)];
    arc.surface(40, 12, false, |u, v| {
        let (a, r) = (PI * (1.0 - u), 3.3 - 0.75 * v);
        Vec3::new(a.cos() * r, a.sin() * r, 0.0)
    }, |p, _| {
        let v = ((3.3 - p.length()) / 0.75).clamp(0.0, 1.0);
        let i = v * 5.0;
        let c = mix(hues[i as usize % 6], hues[(i as usize + 1).min(5)], i.fract());
        c.with_alpha(0.34 * (v * PI).sin().max(0.0) * smooth(0.0, 1.6, p.y))
    });
    kids.push(kit.geo(arc, &light, xyz(0.9, SEA + 0.2, -8.3)));
    for (k, x) in [-3.6f32, -1.2, 2.6].into_iter().enumerate() {
        let e = kit.geo(beam(hex(0x8a7a48), 11.0, 0.9 + 0.3 * k as f32), &light, xyz(x + 3.4, 6.4, -7.0 + k as f32));
        kit.commands.entity(e).insert(Sway { base: Quat::from_rotation_z(-0.42), axis: Vec3::Z, amp: 0.03, speed: 0.4, phase: k as f32 * 2.0 });
        kids.push(e);
    }
    for e in kids.iter().skip(1) {
        kit.commands.entity(*e).insert(NotShadowCaster);
    }
    // Dos cocodrilos dan vueltas, esperando el postre; loros que cruzan y polen al sol.
    for k in 0..2usize {
        let pivot = kit.root(xyz(0.0, SEA + 0.02, -1.6).with_rotation(Quat::from_rotation_y(k as f32 * PI + 0.6)));
        kit.commands.entity(pivot).insert(Spin(Vec3::Y * -0.32));
        let c = kit.toy(croc(), put(0.0, 0.0, 3.1 - 0.4 * k as f32, PI, 0.95));
        kit.adopt(pivot, &[c]);
        kids.push(pivot);
    }
    for k in 0..4usize {
        let mut b = Geo::new();
        b.append(gull().paint(|p, _| if p.z.abs() > 0.3 { [hex(0xf0434c), hex(0x2f9bff), hex(0x35c065), hex(0xffb02e)][k] } else { [hex(0xffd23a), hex(0xff8a3c)][k % 2] }), Transform::IDENTITY);
        let way = if k % 2 == 0 { 1.0 } else { -1.0 };
        let e = kit.toy(b, put(-9.0 + 5.0 * k as f32, 2.6 + 0.8 * dice(k), -8.5 + 1.6 * k as f32, if way > 0.0 { 0.0 } else { PI }, 0.8));
        kit.commands.entity(e).insert(Cross { velocity: Vec3::X * way * (1.5 + dice(k + 4)), limit: 12.0 });
        kids.push(e);
    }
    kids.extend(flurry(kit, 36, hex(0xfff0b0), Vec3::new(6.0, 7.0, 6.0), 0.12, 0.028));
    kids.extend(flurry(kit, 26, hex(0xf2fbff), Vec3::new(2.4, 2.6, 0.9), -0.5, 0.06).into_iter().inspect(|e| {
        kit.commands.entity(*e).entry::<Transform>().and_modify(|mut t| t.translation.z += BACK + 2.6);
    }));
    kids.extend(crate::sky::spawn(kit, hex(0xc4eaff), hex(0x2f90f0)));
    kids
}

const POST: f32 = 0.95;

fn setup(mut kit: Kit, session: Res<Session>, run: Res<Run>, mut rig: ResMut<CameraRig>) {
    let root = scene_root(&mut kit);
    let pair = run.duelists();
    let mut kids = scenery(&mut kit);
    let log = kit.toy(log(), Transform::IDENTITY);
    kids.push(log);
    for (k, i) in pair.into_iter().enumerate() {
        let s = k as f32 * 2.0 - 1.0;
        let e = player(&mut kit, &session, i, put(s * POST, TOP, 0.0, -s * 1.35, 1.25), Anim::Idle);
        name_over(&mut kit, e, i, &session, 2.7);
        kids.push(e);
    }
    kids.extend(audience(&mut kit, &session, pair, |k| {
        let s = if k % 2 == 0 { -1.0 } else { 1.0 };
        // Asomados al borde del cañón, donde los coge la cámara.
        let z = -3.4 - 1.5 * (k / 2) as f32;
        put(s * (GORGE + 0.35 + (z + 6.0) * 0.287), SEA + crest(Vec2::new(5.5, z)) + 0.12, z, -s * 0.55, 1.05)
    }));
    kit.adopt(root, &kids);
    rig.cut_to(Vec3::new(0.0, 2.7, 9.8), Vec3::new(0.0, 0.75, 0.0), 0.62);
    // Baja con la cascada, roza el agua y se planta ante el tronco.
    opening(&mut kit, &rig, vec![(Vec3::new(1.6, 5.4, 0.4), Vec3::new(0.0, 3.6, -9.0), 0.66), (Vec3::new(-4.0, -0.4, 5.2), Vec3::new(0.0, 1.2, -1.0), 0.7)], 0.025);
    let mut s = Bridge { pair, stage: Stage::Choose, since: 0.0, pick: [None; 2], due: [0.0; 2], past: default(), wins: [0; 2], ties: 0, log, splashed: false, told: false };
    s.plan(0.0);
    kit.commands.insert_resource(s);
}

impl Bridge {
    fn plan(&mut self, t: f32) {
        self.stage = Stage::Choose;
        self.since = t;
        self.pick = [None; 2];
        self.due = [0, 1].map(|_| t + 1.2 + 1.4 * rand::random::<f32>());
        self.splashed = false;
        self.told = false;
    }
}

fn play(mut kit: Kit, mut table: Table, mut s: ResMut<Bridge>, mut actors: Query<(&Actor, &mut Transform, &mut AvatarAnim)>, mut tf: Query<&mut Transform, Without<Actor>>) {
    let s = &mut *s;
    let (n, t, level) = (table.n(), table.t(), table.level());
    let age = t - s.since;
    let mut finish = None;
    match s.stage {
        Stage::Choose => {
            for (i, key) in table.picked() {
                if let Some(k) = s.pair.iter().position(|p| *p == i).filter(|_| key < 3) {
                    // Se puede cambiar de idea hasta que el otro se decida.
                    s.pick[k] = Some(key);
                }
            }
            for k in 0..2 {
                if s.pick[k].is_none() && (age > CHOOSE || table.bot(s.pair[k]) && t > s.due[k]) {
                    let wise = if table.bot(s.pair[k]) { level } else { Difficulty::Easy };
                    s.pick[k] = Some(guess(wise, &s.past[1 - k], rand::random));
                }
            }
            if let ([Some(a), Some(b)], true) = (s.pick, age > 1.6) {
                s.past[0].push(a);
                s.past[1].push(b);
                let mut winner = beats(a, b);
                let mut slip = false;
                s.ties = if winner.is_none() { s.ties + 1 } else { 0 };
                if s.ties >= TIES {
                    // El tronco se cansa de tablas y tira a uno al azar.
                    winner = Some(rand::random_range(0..2));
                    slip = true;
                    s.ties = 0;
                }
                s.stage = Stage::Clash { winner, slip };
                s.since = t;
                sfx(&mut kit.commands, Sfx::Whoosh);
            }
        }
        Stage::Clash { winner, slip } => {
            if age > 0.35 && !s.told {
                s.told = true;
                sfx(&mut kit.commands, if winner.is_some() { Sfx::Bonk } else { Sfx::Pop });
                for k in 0..2 {
                    let x = (k as f32 * 2.0 - 1.0) * 2.0;
                    pop_text(&mut kit, Vec3::new(x, TOP + 3.5, 0.0), NAMES[s.pick[k].unwrap_or(0) as usize], 40.0, PLAYER_COLORS[s.pair[k]], 1.7);
                }
                let text = match winner {
                    None => "¡Tablas! Otra vez",
                    Some(_) if slip => "¡El tronco se ha cansado!",
                    Some(w) => match s.pick[w] { Some(PUSH) => "¡Menudo empujón!", Some(DODGE) => "¡Esquivado! ¡Al agua!", _ => "¡Ha picado con la finta!" },
                };
                shout(&mut kit.commands, text, if winner.is_some() { PINK } else { SKY }, 1.7);
                if let Some(w) = winner {
                    s.wins[w] += 1;
                    jolt(&mut kit, s.pair[1 - w]);
                }
            }
            if let Some(w) = winner && age > 1.35 && !s.splashed {
                s.splashed = true;
                sfx(&mut kit.commands, Sfx::Splash);
                splash(&mut kit, Vec3::new((1.0 - 2.0 * w as f32) * 1.9, SEA, 1.5));
            }
            if age > if winner.is_some() { CLASH } else { 1.9 } {
                match (0..2).find(|k| s.wins[*k] >= WINS) {
                    Some(w) => {
                        s.stage = Stage::End(w);
                        s.since = t;
                        let at = Vec3::new((w as f32 * 2.0 - 1.0) * POST, TOP, 0.0);
                        hooray(&mut kit, at + Vec3::new(0.0, 2.8, 0.4));
                        close_up(&mut table.rig, at + Vec3::Y * 1.15, 5.8);
                        sfx(&mut kit.commands, Sfx::Fanfare);
                    }
                    None => s.plan(t),
                }
            }
        }
        Stage::End(w) if age > 2.4 => finish = Some(w),
        _ => {}
    }
    let age = t - s.since;
    if let Ok(mut p) = tf.get_mut(s.log) {
        let hit = if matches!(s.stage, Stage::Clash { .. }) { (-2.0 * age).exp() } else { 0.0 };
        p.rotation = Quat::from_rotation_z(0.012 * (t * 1.4).sin() + 0.03 * hit * (age * 14.0).sin());
        p.translation.y = 0.04 * (t * 1.7).sin();
    }
    for (a, mut p, mut anim) in &mut actors {
        let Some(k) = s.pair.iter().position(|i| *i == a.0) else { continue };
        let side = k as f32 * 2.0 - 1.0;
        let home = Vec3::new(side * POST, TOP + 0.04 * (t * 1.7).sin(), 0.0);
        let mut yaw = -side * 1.35;
        p.translation = home;
        p.scale = Vec3::splat(1.25);
        anim.play(match s.stage {
            Stage::Choose => if s.pick[k].is_some() { Anim::HoldHands } else { Anim::Think },
            Stage::Clash { winner, .. } => {
                let mine = s.pick[k].unwrap_or(0);
                let lost = winner.is_some_and(|w| w != k);
                // Del gesto de cada uno al chapuzón de quien pierde.
                let fall = ((age - 0.6) / 0.75).clamp(0.0, 1.0);
                if lost && fall > 0.0 {
                    p.translation = home + Vec3::new(side * 0.95 * fall, 1.1 * 4.0 * fall * (1.0 - fall) + (SEA - 1.6 - TOP) * fall * fall, 1.5 * fall);
                    if age > 2.0 {
                        // Vuelve a subir para la siguiente.
                        p.scale = HIDDEN;
                    }
                    Anim::Tumble
                } else if winner == Some(k) && age > 1.3 {
                    yaw = 0.0;
                    Anim::Cheer
                } else {
                    let q = (age / 0.5).min(1.0);
                    match mine {
                        PUSH => {
                            p.translation.x -= side * 0.4 * (q * std::f32::consts::PI).sin();
                            Anim::Slam
                        }
                        DODGE => {
                            p.translation += Vec3::new(side * 0.35, 0.0, 0.0) * (q * std::f32::consts::PI).sin();
                            Anim::Slip
                        }
                        _ => {
                            p.translation.x -= side * 0.22 * (age * 12.0).sin() * (1.0 - q * 0.6);
                            Anim::Wave
                        }
                    }
                }
            }
            Stage::End(w) => {
                yaw = 0.0;
                if w == k { Anim::Party } else { Anim::Sad }
            }
        });
        p.rotation = Quat::from_rotation_y(yaw);
    }
    let choosing = matches!(s.stage, Stage::Choose);
    table.clock(match s.stage {
        Stage::Choose => format!("{} a {} · {}", s.wins[0], s.wins[1], (CHOOSE - age).max(0.0).ceil()),
        Stage::End(w) => format!("¡Gana {}!", table.session.name(s.pair[w])),
        _ => format!("{} a {}", s.wins[0], s.wins[1]),
    });
    for i in 0..n {
        let Some(k) = s.pair.iter().position(|p| *p == i) else {
            table.score(i, "Animando");
            table.button(i, "¡Anima a los duelistas!", false);
            continue;
        };
        table.score(i, format!("{} de {WINS}", s.wins[k]));
        let text = match (choosing, s.pick[k]) {
            (true, None) => "¿Qué haces? Nadie más lo ve",
            (true, _) => "Elegido. Aún puedes cambiar…",
            _ => "¡Mira la tele!",
        };
        table.pad(i, text, choosing, Pad::Secret { options: moves(), picked: s.pick[k].filter(|_| choosing) });
    }
    if let Some(w) = finish {
        for k in 0..2 {
            table.record(s.pair[k], s.wins[k] as f32);
        }
        table.run.finish(duel(n, s.pair, Some(w), s.wins.map(|w| match w { 1 => "1 ronda".into(), w => format!("{w} rondas") })));
    }
}

pub fn miniature(kit: &mut Kit, kids: &mut Vec<Entity>) -> (Vec3, Vec3, f32, Color) {
    kids.extend(scenery(kit));
    kids.push(kit.toy(log(), Transform::IDENTITY));
    kids.push(kit.avatar_playing(&dressed(0, 5), put(-0.95, TOP, 0.0, 1.2, 1.35), Anim::Slam, 0.35));
    kids.push(kit.avatar_playing(&dressed(3, 1), put(1.35, TOP + 0.35, 0.3, -1.2, 1.35).with_rotation(Quat::from_rotation_z(-0.5) * Quat::from_rotation_y(-1.0)), Anim::Shock, 0.3));
    (Vec3::new(-0.8, 2.6, 7.6), Vec3::new(0.0, 0.8, 0.0), 0.62, hex(0x58c8a8))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn push_beats_feint_beats_dodge_beats_push() {
        assert_eq!(beats(PUSH, FEINT), Some(0));
        assert_eq!(beats(FEINT, DODGE), Some(0));
        assert_eq!(beats(DODGE, PUSH), Some(0));
        for a in 0..3 {
            assert_eq!(beats(a, a), None);
            for b in 0..3 {
                // Al revés, gana el otro.
                assert_eq!(beats(a, b), beats(b, a).map(|w| 1 - w));
            }
            assert_eq!((0..3).filter(|b| beats(a, *b) == Some(0)).count(), 1);
        }
        assert_eq!(moves().len(), NAMES.len());
    }

    #[test]
    fn the_smart_one_reads_you() {
        let hits = |level| (0..600).filter(|_| beats(guess(level, &[PUSH, PUSH, PUSH], rand::random), PUSH) == Some(0)).count();
        assert!(hits(Difficulty::Hard) > hits(Difficulty::Easy) + 100);
    }

    #[test]
    fn ties_cannot_go_on_forever() {
        // Peor caso: cada ronda se decide tras apurar el tiempo y todas las tablas.
        let round = (TIES - 1) as f32 * (CHOOSE + 1.9) + CHOOSE + CLASH;
        assert!(3.0 * round < 115.0, "{}", 3.0 * round);
    }
}
