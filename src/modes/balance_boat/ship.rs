//! El velero, visto de frente: casco a tingladillo, mascarón dorado, jarcias, velas de rayas
//! y las tres vergas de colores en las que se sube la tripulación.

use super::rules::{Boat, SLOTS, Spot, YARDS, position};
use super::*;
use crate::minigames::decor::{CREAM, OAK, WALNUT, bunting, dice};
use crate::props;

/// Color de cada verga, de abajo arriba, y la ropa de su gente (`spec::OUTFITS`).
pub const YARD: [Color; YARDS] = [hex(0x2fbf62), hex(0xffc21a), hex(0x9b5cf0)];
pub const YARD_NAME: [&str; YARDS] = ["verde", "amarilla", "morada"];
pub const OUTFIT: [u8; YARDS] = [2, 3, 4];
/// Altura de cada verga sobre el agua.
pub const YARD_Y: [f32; YARDS] = [4.35, 7.0, 9.65];
/// Lo que se separa un hueco del siguiente. La posición 0, la del palo, no se usa.
pub const STEP: f32 = 1.13;
const DECK: f32 = 2.0;
const GOLD_LEAF: Color = hex(0xf0b93a);

/// Donde pone los pies quien ocupa un hueco.
pub fn slot_at(yard: usize, slot: usize) -> Vec3 {
    Vec3::new(position(slot) as f32 * STEP, YARD_Y[yard] + 0.18, 0.5)
}

/// Tamaño de un personaje según su peso: a más peso, más alto y más ancho.
pub fn size(weight: u8) -> Vec3 {
    match weight {
        1 => Vec3::splat(0.64),
        2 => Vec3::new(0.94, 0.9, 0.94),
        _ => Vec3::new(1.42, 1.14, 1.36),
    }
}

/// Trazos de los números del 1 al 4, en una caja de 1 de alto.
fn strokes(n: usize) -> &'static [&'static [(f32, f32)]] {
    match n {
        1 => &[&[(-0.2, 0.28), (0.05, 0.5), (0.05, -0.5)]],
        2 => &[&[(-0.29, 0.26), (-0.18, 0.44), (0.02, 0.5), (0.22, 0.42), (0.29, 0.22), (0.18, 0.0), (-0.29, -0.5), (0.31, -0.5)]],
        3 => &[&[(-0.28, 0.42), (0.0, 0.5), (0.25, 0.37), (0.24, 0.14), (0.0, 0.03)], &[(0.0, 0.03), (0.27, -0.1), (0.29, -0.33), (0.06, -0.5), (-0.28, -0.4)]],
        _ => &[&[(0.14, -0.5), (0.14, 0.5), (-0.32, -0.2), (0.34, -0.2)]],
    }
}

fn digit(g: &mut Geo, n: usize, at: Vec3, h: f32, thick: f32, c: Color) {
    for s in strokes(n) {
        g.tube(&s.iter().map(|p| at + Vec3::new(p.0, p.1, 0.0) * h).collect::<Vec<_>>(), thick, c);
    }
}

/// Medalla con el peso, del mismo tamaño para todos: lo que cambia es la cifra y el metal.
pub fn medal(kit: &mut Kit, weight: u8) -> Handle<Mesh> {
    kit.cached_kind("medalla de peso", weight as usize, || {
        let mut g = Geo::new();
        let rim = [hex(0xc9814a), hex(0xb9c4d6), GOLD_LEAF][weight as usize - 1];
        let face = [hex(0xf0b184), hex(0xe9eef6), hex(0xffdf70)][weight as usize - 1];
        g.tex(Tex::Metal).cylinder_z(Vec3::ZERO, 0.3, 0.05, darken(rim, 0.12));
        g.tex(Tex::Plain).cylinder_z(Vec3::Z * 0.03, 0.245, 0.045, face);
        digit(&mut g, weight as usize, Vec3::Z * 0.09, 0.32, 0.038, INK);
        g
    })
}

/// Media manga del casco a la altura `v` (0 la quilla, 1 la regala), a `s` del camino de proa
/// a popa.
fn hull(s: f32, v: f32, side: f32) -> Vec3 {
    let beam = 3.35 * (1.0 - (1.0 - (s / 0.62).min(1.0)).powf(2.1)).max(0.0).powf(0.62) * (1.0 - 0.16 * ((s - 0.62) / 0.38).max(0.0));
    let flare = 0.12 + 0.88 * v.powf(0.62);
    let top = 2.75 + 0.85 * (1.0 - s).powi(3);
    let y = -1.5 + (top + 1.5) * v;
    Vec3::new(side * (beam * flare + 0.06), y, 4.6 - 11.6 * s + 1.2 * v * (1.0 - s).powi(2))
}

fn hull_geo(g: &mut Geo) {
    const STRAKES: usize = 13;
    for k in 0..STRAKES {
        let (a, b) = (k as f32 / STRAKES as f32, (k + 1) as f32 / STRAKES as f32);
        let c = match k {
            0..=4 => darken(hex(0x9a3b33), 0.06 * (k % 2) as f32),
            11 => hex(0x1f8f96),
            12 => hex(0xfff0d2),
            _ => mix(hex(0xb87440), hex(0xa06032), (k % 2) as f32),
        };
        g.tex(Tex::Wood);
        for side in [1.0f32, -1.0] {
            // A tingladillo: cada tabla monta un poco sobre la de abajo.
            g.surface(26, 2, false, |u, v| {
                let s = if side > 0.0 { u } else { 1.0 - u };
                let p = hull(s, a + (b - a) * v, side);
                p + Vec3::new(side * 0.075 * (1.0 - v), 0.0, 0.06 * (1.0 - v) * (1.0 - s))
            }, |_, _| c);
            g.surface(26, 1, false, |u, v| {
                let s = if side > 0.0 { u } else { 1.0 - u };
                hull(s, a, side) + Vec3::new(side * 0.075 * v, 0.0, 0.06 * v * (1.0 - s))
            }, |_, _| darken(c, 0.5));
        }
    }
    // Roda, regala y cintón dorado.
    g.tex(Tex::Wood).tube(&(0..=10).map(|k| hull(0.0, k as f32 / 10.0, 0.0) + Vec3::Z * 0.06).collect::<Vec<_>>(), 0.17, darken(WALNUT, 0.12));
    for side in [-1.0f32, 1.0] {
        let line = |v: f32, out: f32| (0..=24).map(|k| hull(k as f32 / 24.0, v, side) + Vec3::X * side * out).collect::<Vec<_>>();
        g.tex(Tex::Wood).tube(&line(1.0, 0.0), 0.13, WALNUT);
        g.tex(Tex::Metal).tube(&line(0.845, 0.05), 0.055, GOLD_LEAF);
        // Escobén con su ancla.
        let p = hull(0.13, 0.66, side) + Vec3::new(side * 0.1, 0.0, 0.16);
        g.torus_oriented(p, Quat::from_rotation_y(side * 0.9) * Quat::from_rotation_x(PI / 2.0), 0.2, 0.06, GOLD_LEAF);
        let iron = hex(0x3a4250);
        let a = p + Vec3::new(side * 0.12, -0.05, 0.14);
        g.capsule(a, a - Vec3::Y * 1.0, 0.06, 0.07, iron).capsule(a + Vec3::new(-0.26, -0.2, 0.0), a + Vec3::new(0.26, -0.2, 0.0), 0.05, 0.05, iron);
        g.tube(&[a + Vec3::new(-0.42, -0.66, 0.0), a + Vec3::new(-0.25, -0.95, 0.0), a - Vec3::Y * 1.04, a + Vec3::new(0.25, -0.95, 0.0), a + Vec3::new(0.42, -0.66, 0.0)], 0.07, iron);
        // Portillas de latón, encendidas.
        for s in [0.27f32, 0.42] {
            let p = hull(s, 0.68, side) + Vec3::X * side * 0.07;
            let q = Quat::from_rotation_arc(Vec3::Y, Vec3::new(side, 0.0, if s < 0.3 { 0.75 } else { 0.35 }).normalize());
            g.tex(Tex::Metal).torus_oriented(p, q, 0.21, 0.06, GOLD_LEAF);
            g.tex(Tex::Lamp).ellipsoid_res(p, Vec3::new(0.1, 0.18, 0.17), hex(0xffd27a), 12, 8);
        }
    }
    // Cubierta de tablas y un poco de carga.
    for k in 0..13usize {
        let x = (k as f32 - 6.0) * 0.46;
        // Cada tabla llega hasta donde le deja el casco.
        let front = (0..40).map(|j| hull(j as f32 / 40.0, 0.78, 1.0)).find(|p| p.x > x.abs() + 0.4).map_or(-3.0, |p| p.z);
        let half = (front + 6.4) / 2.0;
        g.tex(Tex::Wood).block(Vec3::new(x, DECK - 0.06, front - half), Vec3::new(0.225, 0.06, half), if k % 2 == 0 { hex(0xd9a869) } else { hex(0xcf9a58) });
    }
    for x in [-2.2f32, 2.2] {
        g.append(&props::barrel(hex(0x2c84a8)), Transform::from_xyz(x, DECK, -1.2).with_scale(Vec3::splat(0.95)));
        g.append(&crate::minigames::decor::crate_box(0.8, Some(hex(0xff9a2e))), Transform::from_xyz(x, DECK, -2.4));
    }
}

/// Sirena de proa tallada en madera dorada: melena al viento, un farol en las manos y la cola
/// pegada a la roda.
fn figurehead(g: &mut Geo) {
    let base = Vec3::new(0.0, 2.08, 6.0);
    let (skin, hair, tail) = (hex(0xf3cf8e), hex(0xb5522e), hex(0x1fa39a));
    let at = |x: f32, y: f32, z: f32| base + Vec3::new(x, y, z);
    g.tex(Tex::Wood);
    // Cola con escamas y su aleta.
    g.tube_tapered(&[at(0.0, 0.12, 0.08), at(0.0, -0.4, 0.05), at(0.0, -0.9, -0.2), at(0.08, -1.35, -0.42), at(-0.1, -1.75, -0.55)], |t| 0.33 * (1.0 - t * 0.72), tail);
    for k in 0..6 {
        let y = 0.02 - 0.24 * k as f32;
        for j in 0..3 {
            let x = (j as f32 - 1.0) * (0.17 - 0.017 * k as f32) + 0.05 * (k % 2) as f32;
            g.ellipsoid_res(at(x, y, 0.36 - 0.045 * (k * k) as f32 * 0.55 - x * x), Vec3::new(0.1, 0.12, 0.04), if (j + k) % 2 == 0 { hex(0x5fd3bf) } else { hex(0x178a86) }, 10, 6);
        }
    }
    for s in [-1.0f32, 1.0] {
        g.prism(&[Vec2::ZERO, Vec2::new(s * 0.62, 0.12), Vec2::new(s * 0.72, -0.28), Vec2::new(s * 0.2, -0.22)], 0.09, Transform::from_translation(at(-0.1, -1.76, -0.44)), hex(0x5fd3bf));
        // Hombros y brazos recogidos, con el farol delante del pecho.
        g.tube_tapered(&[at(s * 0.23, 0.72, 0.1), at(s * 0.42, 0.46, 0.16), at(s * 0.32, 0.26, 0.4), at(s * 0.1, 0.34, 0.56)], |t| 0.1 - 0.035 * t, skin);
        // Melena en ondas, más larga por detrás.
        for k in 0..4 {
            let f = k as f32;
            g.tube_tapered(&[at(s * 0.1, 1.3, 0.02 - 0.04 * f), at(s * (0.27 + 0.05 * f), 1.08, 0.0 - 0.05 * f), at(s * (0.3 + 0.1 * f), 0.72 - 0.05 * f, -0.06), at(s * (0.44 + 0.13 * f), 0.36 - 0.03 * f, -0.12), at(s * (0.4 + 0.2 * f), 0.1 - 0.02 * f, -0.16)], |t| 0.13 * (1.0 - 0.75 * t * t), if k % 2 == 0 { hair } else { lighten(hair, 0.12) });
        }
        // Ojos cerrados y mofletes.
        g.tex(Tex::Plain).tube(&[at(s * 0.13, 1.04, 0.365), at(s * 0.085, 1.015, 0.39), at(s * 0.04, 1.035, 0.392)], 0.012, hex(0x5a3320));
        g.ellipsoid_res(at(s * 0.14, 0.95, 0.335), Vec3::new(0.045, 0.03, 0.03), hex(0xf29a80), 8, 6);
        g.tex(Tex::Wood);
    }
    // Túnica con cinturón y collar de perlas.
    g.ellipsoid(at(0.0, 0.44, 0.1), Vec3::new(0.29, 0.38, 0.25), hex(0x2c6fb0));
    g.tex(Tex::Metal).torus(at(0.0, 0.16, 0.09), 0.285, 0.045, GOLD_LEAF);
    for k in 0..9 {
        let a = (k as f32 - 4.0) * 0.26;
        g.ball(at(a.sin() * 0.19, 0.75 - 0.09 * a.cos(), 0.12 + a.cos() * 0.17), 0.028, Color::WHITE);
    }
    g.tex(Tex::Wood);
    g.capsule(at(0.0, 0.7, 0.12), at(0.0, 0.88, 0.15), 0.09, 0.08, skin);
    g.ellipsoid(at(0.0, 1.03, 0.17), Vec3::new(0.21, 0.24, 0.22), skin);
    g.tex(Tex::Plain).ball(at(0.0, 0.985, 0.395), 0.026, skin).tube(&[at(-0.055, 0.91, 0.37), at(0.0, 0.89, 0.385), at(0.055, 0.91, 0.37)], 0.013, hex(0xc4453c));
    g.tex(Tex::Wood).ellipsoid(at(0.0, 1.16, 0.06), Vec3::new(0.25, 0.2, 0.22), hair);
    // Corona de coral y perlas.
    g.tex(Tex::Metal).torus_oriented(at(0.0, 1.24, 0.09), Quat::from_rotation_x(0.2), 0.2, 0.03, GOLD_LEAF);
    for k in 0..5 {
        let x = (k as f32 - 2.0) * 0.095;
        g.cone(at(x, 1.24, 0.27 - x * x * 2.4), 0.04, 0.15 + 0.07 * (k % 2 == 0) as u8 as f32, GOLD_LEAF);
    }
    // El farol, que es lo que se ve de lejos.
    g.torus_oriented(at(0.0, 0.52, 0.62), Quat::from_rotation_x(PI / 2.0), 0.07, 0.018, GOLD_LEAF).cone(at(0.0, 0.36, 0.62), 0.14, 0.12, GOLD_LEAF).cylinder(at(0.0, 0.08, 0.62), 0.12, 0.05, 0.01, GOLD_LEAF);
    g.tex(Tex::Lamp).ellipsoid_res(at(0.0, 0.24, 0.62), Vec3::new(0.11, 0.14, 0.11), hex(0xffd98a), 12, 8);
}

/// Lo que mide una verga por cada lado: las partidas, un hueco menos.
fn reach(row: &[Spot; SLOTS]) -> [f32; 2] {
    let full = 4.0 * STEP + 0.62;
    [0, SLOTS - 1].map(|k| if row[k] == Spot::Broken { full - STEP - 0.12 } else { full })
}

fn yard_geo(g: &mut Geo, y: usize, row: &[Spot; SLOTS], storm: bool) {
    let (h, c, [l, r]) = (YARD_Y[y], YARD[y], reach(row));
    let mid = Vec3::new((r - l) / 2.0, h, 0.0);
    let half = (l + r) / 2.0;
    // El palo, pintado de su color, y la pasarela con el canto igual.
    g.tex(Tex::Wood).tube_tapered(&(0..=12).map(|k| Vec3::new(-l + (l + r) * k as f32 / 12.0, h - 0.06, 0.02)).collect::<Vec<_>>(), |t| 0.2 - 0.07 * (t * 2.0 - 1.0).abs(), darken(c, 0.12));
    let n = ((l + r) / 0.62).round() as usize;
    for k in 0..n {
        let x = -l + (l + r) * (k as f32 + 0.5) / n as f32;
        g.block(Vec3::new(x, h + 0.12, 0.5), Vec3::new((l + r) / n as f32 / 2.0 - 0.012, 0.055, 0.4), if k % 2 == 0 { hex(0xdcae70) } else { hex(0xcf9c5b) });
    }
    g.tex(Tex::Plain).rounded_box(mid + Vec3::new(0.0, 0.03, 0.92), Vec3::new(half, 0.17, 0.045), 0.04, c);
    for s in [-1.0f32, 1.0] {
        let tip = if s < 0.0 { l } else { r };
        let broken = row[if s < 0.0 { 0 } else { SLOTS - 1 }] == Spot::Broken;
        if broken {
            // Astillas y un cabo que cuelga donde se partió.
            for k in 0..6 {
                let (a, b) = (dice(k * 7 + y), dice(k * 5 + 11));
                let from = Vec3::new(s * (tip - 0.1), h - 0.1 + 0.26 * a, 0.02 + 0.75 * b);
                g.tex(Tex::Wood).append(Geo::new().tex(Tex::Wood).cone(Vec3::ZERO, 0.085, 0.35 + 0.4 * a, hex(0xf0cf96)), Transform::from_translation(from).with_rotation(Quat::from_rotation_z(-s * (PI / 2.0 + 0.4 * (b - 0.5)))));
            }
            g.tex(Tex::Bark).tube(&[Vec3::new(s * tip, h, 0.1), Vec3::new(s * (tip + 0.18), h - 0.5, 0.1), Vec3::new(s * (tip + 0.08), h - 1.15, 0.12), Vec3::new(s * (tip + 0.2), h - 1.5, 0.1)], 0.035, hex(0xcdb28a));
        } else {
            g.tex(Tex::Metal).ball(Vec3::new(s * tip, h - 0.06, 0.02), 0.18, GOLD_LEAF);
            // Farolillo en la punta.
            let p = Vec3::new(s * (tip - 0.08), h - 0.34, 0.92);
            g.capsule(p + Vec3::Y * 0.22, p + Vec3::Y * 0.08, 0.015, 0.015, COAL).cylinder(p - Vec3::Y * 0.2, 0.1, 0.05, 0.01, COAL).cone(p + Vec3::Y * 0.02, 0.12, 0.12, COAL);
            g.tex(Tex::Lamp).ellipsoid_res(p - Vec3::Y * 0.07, Vec3::new(0.085, 0.11, 0.085), hex(0xffd98a), 10, 8);
        }
        // Amantillos: de la punta al palo.
        g.tex(Tex::Bark).tube(&[Vec3::new(s * (tip - 0.15), h + 0.05, -0.08), Vec3::new(s * 0.16, h + 2.45, -0.08)], 0.022, hex(0xcdb28a));
    }
    // Distancia al palo de cada hueco: con ella y la medalla se saca el par.
    for k in (0..SLOTS).filter(|k| row[*k] != Spot::Broken) {
        let at = slot_at(y, k);
        // Chapa cuadrada y oscura: que no se confunda con las medallas del peso.
        g.tex(Tex::Plain).rounded_box(Vec3::new(at.x, h + 0.03, 0.965), Vec3::new(0.21, 0.17, 0.025), 0.06, darken(c, 0.62));
        digit(g, position(k).unsigned_abs() as usize, Vec3::new(at.x, h + 0.03, 1.0), 0.22, 0.026, Color::WHITE);
        if row[k] == Spot::Barrel {
            let skull = if y == 1 { hex(0xc2452f) } else { hex(0x39506e) };
            g.append(&props::barrel(skull), Transform::from_translation(at - Vec3::Z * 0.02).with_scale(Vec3::new(1.0, 1.05, 0.85)).with_rotation(Quat::from_rotation_y(k as f32)));
            // Bien amarrado: no se mueve de ahí.
            g.tex(Tex::Bark).torus_oriented(at + Vec3::Y * 0.6, Quat::from_rotation_z(0.35), 0.5, 0.04, CREAM);
        }
    }
    if storm {
        // Remiendos de cuerda.
        for k in 0..5 {
            g.tex(Tex::Bark).torus_oriented(Vec3::new(if y == 1 { -0.5 } else { 0.42 } + 0.07 * k as f32, h - 0.06, 0.02), Quat::from_rotation_z(PI / 2.0), 0.21, 0.035, hex(0xd9c39a));
        }
    }
}

/// Vela de rayas de su color que cuelga de la verga de encima: hace de fondo a la fila.
fn sail(y: usize, torn: bool) -> Geo {
    let (top, bottom) = (if y == 2 { 12.35 } else { YARD_Y[y + 1] - 0.12 }, YARD_Y[y] + 0.14);
    let (wide, narrow) = (4.55, if y == 2 { 3.0 } else { 4.2 });
    let mut g = Geo::new();
    g.tex(Tex::Cloth);
    const BANDS: usize = 11;
    for k in 0..BANDS {
        // Rota: jirones de distinto largo y algún hueco entero.
        let tear = if torn { [0.0, 0.18, 0.62, 0.3, 0.0, 0.08, 0.0, 0.42, 0.12, 0.72, 0.22][(k + y * 4) % BANDS] } else { 0.0 };
        let c = if k % 2 == 1 { mix(YARD[y], CREAM, 0.45) } else { hex(0xfff6e4) };
        let c = if torn { mix(c, hex(0x9a9484), 0.35) } else { c };
        for back in [false, true] {
            g.surface(3, 9, false, |u, v| {
                let u = if back { 1.0 - u } else { u };
                let x = (k as f32 + u) / BANDS as f32 * 2.0 - 1.0;
                let jag = if tear > 0.0 { 0.1 * (u * 9.0 + k as f32).sin() } else { 0.0 };
                let v = 1.0 - (1.0 - v) * (1.0 - tear + jag).min(1.0);
                let w = wide + (narrow - wide) * v;
                let belly = (v * PI).sin() * (1.0 - 0.75 * x * x) * 0.6;
                Vec3::new(x * w, bottom + 0.14 * (1.0 - x * x) * (1.0 - v) + (top - bottom) * v, -0.32 - belly - if back { 0.02 } else { 0.0 })
            }, |p, _| mix(c, darken(c, 0.16), ((p.y - bottom) / (top - bottom)).powi(3).clamp(0.0, 1.0)));
        }
    }
    if torn {
        // Parches cosidos.
        for (x, dy, s) in [(-1.7f32, 1.5f32, 0.34f32), (2.2, 1.2, 0.28)] {
            g.rounded_box_q(Vec3::new(x, bottom + dy, -0.72), Quat::from_rotation_z(x), Vec3::new(s, s, 0.02), 0.02, hex(0xb98d5e));
        }
    }
    g
}

/// Casco, palo, vergas y jarcias.
fn rigged(boat: &Boat, storm: bool) -> Geo {
    let mut g = Geo::new();
    hull_geo(&mut g);
    figurehead(&mut g);
    // Castillo de proa, donde van los capitanes.
    for k in 0..7usize {
        let x = (k as f32 - 3.0) * 0.62;
        let back = 1.1 + 0.05 * (k % 2) as f32;
        g.tex(Tex::Wood).block(Vec3::new(x, 2.86, 2.4), Vec3::new(0.3, 0.06, back), if k % 2 == 0 { hex(0xd9a869) } else { hex(0xcf9a58) });
    }
    // Bauprés, corto para no tapar a nadie.
    g.tex(Tex::Wood).capsule(Vec3::new(0.0, 3.3, 4.4), Vec3::new(0.0, 4.3, 6.7), 0.17, 0.1, OAK);
    g.tex(Tex::Metal).ball(Vec3::new(0.0, 4.32, 6.75), 0.15, GOLD_LEAF);
    // Palo mayor con sus zunchos, cofa y perilla.
    g.tex(Tex::Wood).tube_tapered(&(0..=10).map(|k| Vec3::new(0.0, 1.6 + 11.3 * k as f32 / 10.0, -0.1)).collect::<Vec<_>>(), |t| 0.3 - 0.13 * t, hex(0xb87b45));
    for y in YARD_Y {
        g.tex(Tex::Metal).cylinder(Vec3::new(0.0, y - 0.34, -0.1), 0.33, 0.14, 0.03, hex(0x3f4857)).cylinder(Vec3::new(0.0, y + 0.42, -0.1), 0.31, 0.12, 0.03, hex(0x3f4857));
    }
    g.tex(Tex::Wood).capsule(Vec3::new(-3.2, 12.4, -0.2), Vec3::new(3.2, 12.4, -0.2), 0.11, 0.11, WALNUT);
    g.tex(Tex::Metal).ball(Vec3::new(0.0, 13.0, -0.1), 0.17, GOLD_LEAF);
    // Obenques con sus flechastes.
    for side in [-1.0f32, 1.0] {
        let foot = |k: usize| Vec3::new(side * 3.2, 2.7, -1.9 - 0.6 * k as f32);
        let head = Vec3::new(side * 0.22, 12.2, -1.75);
        for k in 0..4 {
            g.tex(Tex::Bark).tube(&[foot(k), head], 0.03, hex(0x6b5138));
        }
        for j in 1..16 {
            let t = j as f32 / 17.0;
            g.tube(&[foot(0).lerp(head, t), foot(3).lerp(head, t)], 0.018, hex(0x9a7c58));
        }
        // Estay de proa a cada banda.
        g.tube(&[Vec3::new(side * 0.1, 12.7, 0.0), Vec3::new(side * 0.1, 4.25, 6.6)], 0.02, hex(0x6b5138));
        // Fanales de proa, que son los que se ven de lejos.
        let p = hull(0.3, 1.0, side) + Vec3::new(side * 0.02, 0.1, 0.0);
        g.tex(Tex::Metal).capsule(p, p + Vec3::Y * 0.45, 0.045, 0.04, COAL).cylinder(p + Vec3::Y * 0.45, 0.17, 0.05, 0.01, COAL).cone(p + Vec3::Y * 0.92, 0.2, 0.22, COAL);
        g.tex(Tex::Lamp).lathe(p + Vec3::Y * 0.5, &[(0.12, 0.0), (0.16, 0.2), (0.12, 0.42), (0.0, 0.42)], 8, hex(0xffd27a));
        if !storm {
            bunting(&mut g, Vec3::new(side * 0.2, 12.85, 0.15), Vec3::new(side * 5.1, YARD_Y[2] - 0.05, 0.95), 0.35);
            bunting(&mut g, Vec3::new(side * 5.1, YARD_Y[0] - 0.1, 0.95), hull(0.22, 1.0, side) + Vec3::Y * 0.9, 0.3);
        }
    }
    for (y, row) in boat.yards.iter().enumerate() {
        yard_geo(&mut g, y, row, storm);
    }
    // Vela recogida bajo la verga verde.
    for k in 0..9 {
        let x = (k as f32 - 4.0) * 0.92;
        g.tex(Tex::Cloth).ellipsoid_res(Vec3::new(x, YARD_Y[0] - 0.36, -0.12), Vec3::new(0.52, 0.2 + 0.03 * (k % 2) as f32, 0.26), if storm { hex(0xc4bcaa) } else { hex(0xfff3dc) }, 14, 9);
        g.tex(Tex::Bark).torus_oriented(Vec3::new(x + 0.46, YARD_Y[0] - 0.33, -0.12), Quat::from_rotation_z(PI / 2.0), 0.2, 0.025, hex(0xa98a5e));
    }
    g
}

/// El barco entero, colgado de una sola raíz con el eje en la línea de flotación.
pub fn spawn(kit: &mut Kit, boat: &Boat, v: Voyage) -> Entity {
    let storm = v == Voyage::Storm;
    // Cada reparto de barriles y vergas partidas es otro barco.
    let kind = boat.yards.iter().flatten().fold(usize::from(storm), |k, s| k * 3 + match s { Spot::Barrel => 1, Spot::Broken => 2, _ => 0 });
    let hull = kit.scenery("barco", kind, || rigged(boat, storm));
    let mut kids = vec![hull];
    for y in 0..YARDS {
        let e = kit.scenery("vela del barco", y * 2 + usize::from(storm), || sail(y, storm));
        kit.commands.entity(e).insert(Cloth(y as f32 * 1.3));
        kids.push(e);
    }
    let flag = kit.toy(crate::minigames::shared::flag(if storm { hex(0x39455c) } else { hex(0xef3e7f) }, 2.2), Transform::from_xyz(0.0, 12.95, -0.1));
    kit.commands.entity(flag).insert(Pennant);
    kids.push(flag);
    let root = kit.root(Transform::IDENTITY);
    kit.commands.entity(root).insert(Ship);
    kit.adopt(root, &kids);
    root
}

/// La vela respira con el viento.
#[derive(Component)]
pub struct Cloth(f32);
#[derive(Component)]
pub struct Pennant;
/// Raíz del barco: gira con el par.
#[derive(Component)]
pub struct Ship;

pub fn breeze(time: Res<Time>, g: Res<Sailing>, mut sails: Query<(&Cloth, &mut Transform)>, mut flags: Query<&mut Transform, (With<Pennant>, Without<Cloth>)>) {
    let (t, gale) = (time.elapsed_secs(), if g.voyage == Voyage::Storm { 1.0 } else { 0.0 });
    for (c, mut at) in &mut sails {
        at.scale.z = 1.0 + 0.14 * (t * 0.9 + c.0).sin() + gale * (0.3 + 0.28 * (t * 5.3 + c.0 * 2.0).sin() + 0.12 * (t * 13.0 + c.0).sin());
    }
    for mut at in &mut flags {
        at.rotation = Quat::from_rotation_y(0.18 * (t * 2.3).sin() + gale * 0.2 * (t * 9.0).sin());
    }
}
