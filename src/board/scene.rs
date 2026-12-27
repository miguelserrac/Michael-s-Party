//! La isla en 3D: un monte con el camino en espiral desde la playa hasta la cima dorada.
//!
//! El terreno sale de una sola función, `height`, que el camino y la vegetación
//! consultan para apoyarse justo encima.

use std::f32::consts::{FRAC_PI_2, PI, TAU};
use std::sync::LazyLock;

use bevy::light::NotShadowCaster;
use bevy::prelude::*;

use super::rules::{GOAL, Tile, tile};
use crate::geo::*;
use crate::kit::Kit;
use crate::props;

/// Radio del camino en la salida.
const R0: f32 = 14.4;
/// Separación entre vueltas de la espiral.
const GAP: f32 = 5.4;
const TURNS: f32 = 2.36;
const TOP: f32 = 9.0;
const SHORE: f32 = 0.85;
/// Semianchura llana del camino.
const FLAT: f32 = 1.3;
const EXTENT: f32 = 24.0;
/// Grosor visible de una casilla.
const LIFT: f32 = 0.12;

fn radius(phi: f32) -> f32 {
    R0 - GAP * phi / TAU
}

fn altitude(phi: f32) -> f32 {
    // La cima es llana a partir de aquí.
    let end = (R0 - 3.4) / GAP * TAU;
    if phi < 0.0 { (SHORE + phi * 1.5).max(-2.6) } else { SHORE + (TOP - SHORE) * (phi / end).min(1.0).powf(1.1) }
}

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn height(x: f32, z: f32) -> f32 {
    let r = x.hypot(z);
    let phi0 = (z.atan2(x) - FRAC_PI_2).rem_euclid(TAU);
    // Vuelta exterior más próxima a este punto.
    let k = ((R0 - r) / GAP - phi0 / TAU).floor();
    let outer = phi0 + k * TAU;
    let into = radius(outer) - r;
    let t = smooth((into - FLAT) / (GAP - 2.0 * FLAT));
    let h = altitude(outer) + (altitude(outer + TAU) - altitude(outer)) * t;
    h + (TOP - h) * smooth((2.4 - r) / 1.4)
}

/// Ángulo de cada casilla, a distancias iguales a lo largo del camino.
static ANGLES: LazyLock<Vec<f32>> = LazyLock::new(|| {
    const STEPS: usize = 4000;
    let end = TURNS * TAU;
    let at = |i: usize| {
        let phi = end * i as f32 / STEPS as f32;
        Vec2::from_angle(phi) * radius(phi)
    };
    let mut lengths = vec![0.0f32];
    for i in 1..=STEPS {
        lengths.push(lengths[i - 1] + at(i).distance(at(i - 1)));
    }
    (0..=GOAL)
        .map(|k| {
            let want = lengths[STEPS] * k as f32 / GOAL as f32;
            let i = lengths.partition_point(|l| *l < want).min(STEPS);
            end * i as f32 / STEPS as f32
        })
        .collect()
});

fn angle(at: f32) -> f32 {
    let at = at.clamp(0.0, GOAL as f32);
    let i = (at as usize).min(GOAL - 1);
    ANGLES[i] + (ANGLES[i + 1] - ANGLES[i]) * (at - i as f32)
}

/// Punto del camino; `at` puede estar entre dos casillas.
pub fn point(at: f32) -> Vec3 {
    let phi = angle(at);
    let p = Vec2::from_angle(phi + FRAC_PI_2) * radius(phi);
    Vec3::new(p.x, height(p.x, p.y) + LIFT, p.y)
}

/// Sentido de la marcha en ese punto.
pub fn heading(at: f32) -> Vec3 {
    let (a, b) = (point((at - 0.2).max(0.0)), point((at + 0.2).min(GOAL as f32)));
    ((b - a) * Vec3::new(1.0, 0.0, 1.0)).normalize_or(Vec3::Z)
}

pub fn tile_color(t: Tile) -> Color {
    match t {
        Tile::Start => hex(0xff7fae),
        Tile::Normal => hex(0xfff6e6),
        Tile::Forward => hex(0x35c46a),
        Tile::Back => hex(0xf5505a),
        Tile::Luck => hex(0xffc21a),
        Tile::Duel => hex(0x9b5cf0),
        Tile::Goal => hex(0xffcf33),
    }
}

/// Casilla con su dibujo; el "arriba" del dibujo apunta a -Z.
fn tile_geo(t: Tile) -> Geo {
    let c = tile_color(t);
    let r = match t {
        Tile::Start | Tile::Goal => 1.35,
        _ => 0.98,
    };
    let mut g = Geo::new();
    g.cylinder(Vec3::NEG_Y * 0.4, r, 0.5, 0.06, if t == Tile::Normal { hex(0xe9c79a) } else { darken(c, 0.14) });
    g.cylinder(Vec3::Y * 0.06, r * 0.84, 0.06, 0.02, c);
    let flat = |y: f32, z: f32, turn: f32| {
        Transform::from_xyz(0.0, y, z).with_rotation(Quat::from_rotation_y(turn) * Quat::from_rotation_x(-FRAC_PI_2))
    };
    let chevron = [Vec2::new(-0.42, -0.1), Vec2::new(0.0, 0.2), Vec2::new(0.42, -0.1), Vec2::new(0.42, 0.1), Vec2::new(0.0, 0.4), Vec2::new(-0.42, 0.1)];
    // Un galón no es convexo: se dibuja en dos mitades.
    let mut arrow = |z: f32, turn: f32| {
        for half in [[5, 0, 1, 4], [4, 1, 2, 3]] {
            g.prism(&half.map(|k: usize| chevron[k]), 0.05, flat(0.13, z, turn), Color::WHITE);
        }
    };
    match t {
        Tile::Forward => {
            arrow(0.3, 0.0);
            arrow(-0.08, 0.0);
        }
        Tile::Back => {
            arrow(-0.3, PI);
            arrow(0.08, PI);
        }
        Tile::Luck | Tile::Goal => {
            g.prism(&star_outline(5, r * 0.6, r * 0.27), 0.05, flat(0.13, 0.0, 0.0), Color::WHITE);
        }
        Tile::Duel => {
            for turn in [PI / 4.0, -PI / 4.0] {
                let q = Quat::from_rotation_y(turn);
                g.rounded_box_q(Vec3::Y * 0.14, q, Vec3::new(0.08, 0.03, 0.52), 0.02, Color::WHITE);
                g.rounded_box_q(Vec3::Y * 0.15 + q * Vec3::Z * 0.24, q, Vec3::new(0.2, 0.03, 0.06), 0.02, Color::WHITE);
            }
        }
        Tile::Start | Tile::Normal => {}
    }
    g
}

fn terrain() -> Geo {
    let mut g = Geo::new();
    g.surface(
        220,
        130,
        true,
        |u, v| {
            let p = Vec2::from_angle(-u * TAU) * (1.0 - v) * EXTENT;
            Vec3::new(p.x, height(p.x, p.y), p.y)
        },
        |p, n| {
            let sand = hex(0xffe2a6);
            let grass = mix(hex(0x6fd35f), hex(0x9be36a), (p.y / TOP).clamp(0.0, 1.0));
            let cliff = mix(hex(0xc98f5c), hex(0xe0ab74), (p.y / TOP).clamp(0.0, 1.0));
            let slope = smooth((0.9 - n.y) / 0.22);
            let ground = mix(grass, cliff, slope * 0.85);
            let c = mix(sand, ground, smooth((p.y - 0.95) / 0.35));
            // Cima dorada.
            mix(c, hex(0xffd75a), smooth((p.y - TOP + 0.25) / 0.2) * smooth((4.0 - p.x.hypot(p.z)) / 1.0))
        },
    );
    g
}

fn sea() -> Geo {
    let mut g = Geo::new();
    let ring = |v: f32| if v < 0.2 { 170.0 - 145.0 * v / 0.2 } else { 25.0 * (1.0 - (v - 0.2) / 0.8) };
    g.surface(
        180,
        100,
        true,
        |u, v| {
            let p = Vec2::from_angle(-u * TAU) * ring(v);
            Vec3::new(p.x, 0.0, p.y)
        },
        |p, _| {
            let r = p.x.hypot(p.z);
            let depth = if r < EXTENT { -height(p.x, p.z) } else { 4.0 };
            let c = mix(hex(0x5fe3e0), hex(0x2ba4ee), smooth(depth / 2.2));
            let c = if depth < 0.16 { Color::WHITE } else { c };
            mix(c, hex(0xa9e4ff), smooth((r - 30.0) / 110.0))
        },
    );
    g
}

/// Añade a `kids` toda la isla, sin jugadores ni cielo.
pub fn spawn_island(kit: &mut Kit, kids: &mut Vec<Entity>) {
    let (matte, water, gold) = (kit.mats.matte.clone(), kit.mats.water.clone(), kit.mats.gold.clone());
    kids.push(kit.geo(terrain(), &matte, Transform::IDENTITY));
    let s = kit.geo(sea(), &water, Transform::IDENTITY);
    kit.commands.entity(s).insert(NotShadowCaster);
    kids.push(s);

    let mut tiles = Geo::new();
    for i in 0..=GOAL {
        let dir = heading(i as f32);
        let at = Transform::from_translation(point(i as f32) - Vec3::Y * LIFT).with_rotation(Quat::from_rotation_y((-dir.x).atan2(-dir.z)));
        tiles.append(&tile_geo(tile(i)), at);
    }
    kids.push(kit.toy(tiles, Transform::IDENTITY));

    // Vegetación repartida con un azar fijo: la isla es siempre la misma.
    let mut plants = Geo::new();
    let mut seed = 7u32;
    let mut rnd = || {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 8) as f32 / (1u32 << 24) as f32
    };
    let mut placed: Vec<Vec3> = Vec::new();
    for _ in 0..900 {
        let p = Vec2::from_angle(rnd() * TAU) * (2.5 + 15.0 * rnd());
        let at = Vec3::new(p.x, height(p.x, p.y), p.y);
        let (spin, size, kind) = (rnd() * TAU, 0.85 + 0.4 * rnd(), rnd());
        let clear = (0..=GOAL * 2).all(|i| point(i as f32 / 2.0).xz().distance(p) > 1.75);
        if at.y < 0.35 || !clear || placed.iter().any(|q| q.distance(at) < 1.7) || placed.len() >= 46 {
            continue;
        }
        placed.push(at);
        let t = Transform::from_translation(at - Vec3::Y * 0.08).with_rotation(Quat::from_rotation_y(spin)).with_scale(Vec3::splat(size));
        if kind < 0.18 {
            plants.append(&props::rock(hex(0xa39aa8), spin), t.with_scale(Vec3::splat(size * 1.4)));
        } else if at.y < 2.8 {
            plants.append(&props::palm(0.3 + 0.3 * kind), t.with_scale(Vec3::splat(size * 1.15)));
        } else {
            plants.append(&props::tree(if kind < 0.6 { hex(0x4cbf5e) } else { hex(0x7fd05a) }), t);
        }
    }
    kids.push(kit.toy(plants, Transform::IDENTITY));

    // Tesoro en la cima, mirando a la última casilla.
    let goal = point(GOAL as f32);
    let chest = Vec3::new(-goal.x * 0.75, TOP, -goal.z * 0.75);
    let look = goal - chest;
    kids.push(kit.geo(
        props::chest(),
        &gold,
        Transform::from_translation(chest).with_rotation(Quat::from_rotation_y(look.x.atan2(look.z))).with_scale(Vec3::splat(1.5)),
    ));
    for i in 0..7 {
        let a = i as f32 / 7.0 * TAU + 0.4;
        let r = 21.0 + 5.0 * (i as f32 * 2.1).sin();
        let at = Vec3::new(a.cos() * r, 7.0 + 2.0 * (i as f32 * 1.7).cos(), a.sin() * r - 6.0);
        // Solo detrás y a los lados: no deben tapar la vista.
        if at.z < 6.0 {
            let c = kit.toy(props::cloud(), Transform::from_translation(at).with_scale(Vec3::splat(1.7)));
            kit.commands.entity(c).insert(NotShadowCaster);
            kids.push(c);
        }
    }
}

/// Cúpula de cielo visible en todas direcciones.
pub fn spawn_sky(kit: &mut Kit) -> Entity {
    let mut g = Geo::new();
    g.surface(
        40,
        24,
        true,
        |u, v| sphere_dir(-u, v) * 160.0,
        |p, _| mix(hex(0xcdf1ff), hex(0x3fa9f5), smooth(p.y / 110.0)),
    );
    let glow = kit.mats.glow.clone();
    let e = kit.geo(g, &glow, Transform::IDENTITY);
    kit.commands.entity(e).insert(NotShadowCaster);
    e
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tiles_are_evenly_spaced_and_do_not_overlap() {
        for i in 0..GOAL {
            let d = point(i as f32).xz().distance(point(i as f32 + 1.0).xz());
            assert!((2.0..3.6).contains(&d), "{i}: {d}");
            for j in i + 2..=GOAL {
                let d = point(i as f32).xz().distance(point(j as f32).xz());
                assert!(d > 2.4, "{i}-{j}: {d}");
            }
        }
    }

    #[test]
    fn path_climbs_from_beach_to_summit() {
        assert!((0.5..1.4).contains(&point(0.0).y));
        assert!((point(GOAL as f32).y - TOP - LIFT).abs() < 0.05);
        for i in 0..GOAL {
            assert!(point(i as f32 + 1.0).y >= point(i as f32).y - 0.02, "{i}");
        }
    }

    #[test]
    fn terrain_is_continuous_and_sinks_into_the_sea() {
        for i in 0..720 {
            let a = i as f32 / 720.0 * TAU;
            let edge = Vec2::from_angle(a) * EXTENT;
            assert!(height(edge.x, edge.y) < -0.3);
            for k in 1..240 {
                let r = k as f32 * 0.1;
                let (p, q) = (Vec2::from_angle(a) * r, Vec2::from_angle(a + TAU / 720.0) * r);
                assert!((height(p.x, p.y) - height(q.x, q.y)).abs() < 0.35, "salto en {p}");
            }
        }
    }

    #[test]
    fn terrain_faces_up() {
        let g = terrain();
        let up = (0..g.vertex_count()).filter(|i| g.normal(*i).y > 0.0).count();
        assert_eq!(up, g.vertex_count());
    }
}
