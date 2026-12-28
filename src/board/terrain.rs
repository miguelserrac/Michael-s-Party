//! Relieve de la isla: el recorrido, las terrazas que se tallan a su alrededor, los dos
//! islotes, el volcán, la gruta y el mar.
//!
//! El recorrido manda: el terreno se calcula a partir de él y se guarda en una rejilla
//! que consultan la vegetación, el agua y la cámara para apoyarse en el suelo.

use std::f32::consts::{PI, TAU};
use std::sync::LazyLock;

use bevy::prelude::*;

use super::rules::{CLIFF, GOAL, Place, UNDER_LEN, WALL};
use crate::geo::*;
use crate::textures::wobble;

/// Lo que sobresale una casilla del suelo.
pub const LIFT: f32 = 0.16;
/// Altura de la explanada de la cima.
pub const SUMMIT: f32 = 13.2;
pub const VOLCANO: Vec2 = Vec2::new(-34.0, -15.0);
/// Boca del cráter.
pub const CRATER: Vec3 = Vec3::new(-34.0, 13.2, -15.0);
const CRATER_R: f32 = 2.9;
/// Centro de la gruta del Inframundo.
pub const CAVE: Vec3 = Vec3::new(-32.5, 0.75, 8.5);
pub const POOL_R: f32 = 3.0;
const SEABED: f32 = -2.6;
/// Casillas sobre puentes de madera, en unidades de casilla.
pub const BRIDGES: [(f32, f32); 2] = [(7.5, 10.4), (19.4, 21.55)];
/// Casilla bajo la que pasa el arroyo que cae en cascada.
pub const STREAM: f32 = 44.0;

const START_ANGLE: f32 = 54.0 / 360.0 * TAU;
const TURNS: f32 = 2.1;
const R0: f32 = 19.4;
const R1: f32 = 5.6;

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

struct Path {
    dense: Vec<Vec3>,
    /// Longitud acumulada en cada punto.
    length: Vec<f32>,
    /// Longitud a la que está cada casilla.
    stops: Vec<f32>,
}

/// Separación hasta la casilla siguiente, en relación con la normal.
fn gap(i: usize) -> f32 {
    match i {
        WALL => 1.35,
        CLIFF => 2.0,
        i if i + 1 == GOAL => 1.25,
        _ => 1.0,
    }
}

static PATH: LazyLock<Path> = LazyLock::new(|| {
    let v = Vec3::new;
    let mut control = vec![
        // Islote de la salida, puente, islote de las palmeras y puente a la montaña.
        v(-20.5, 1.0, 23.5), v(-19.8, 1.05, 28.0), v(-15.5, 1.15, 30.6), v(-11.0, 1.25, 29.2), v(-7.4, 1.35, 26.2), v(-3.6, 1.5, 25.2),
        v(0.4, 1.5, 25.4), v(4.2, 1.35, 27.2), v(8.0, 1.3, 29.8), v(12.8, 1.35, 30.0), v(16.4, 1.45, 27.0), v(15.8, 1.6, 22.8), v(12.8, 1.85, 18.4),
    ];
    const SPIRAL: usize = 72;
    for i in 0..=SPIRAL {
        let t = i as f32 / SPIRAL as f32;
        let a = START_ANGLE + t * TURNS * TAU;
        let r = R0 + (R1 - R0) * t;
        // Un repecho suave al principio y la cumbre llana.
        control.push(v(a.cos() * r, 2.2 + (SUMMIT - 2.2) * (t * 1.03).min(1.0), a.sin() * r));
    }
    let mut dense = Vec::new();
    for i in 0..control.len() - 1 {
        let get = |k: isize| control[(i as isize + k).clamp(0, control.len() as isize - 1) as usize];
        let (a, b, c, d) = (get(-1), get(0), get(1), get(2));
        for k in 0..12 {
            let t = k as f32 / 12.0;
            dense.push(b + 0.5 * t * (c - a + t * (2.0 * a - 5.0 * b + 4.0 * c - d + t * (3.0 * (b - c) + d - a))));
        }
    }
    dense.push(control[control.len() - 1]);
    let mut length = vec![0.0];
    for w in dense.windows(2) {
        length.push(length[length.len() - 1] + w[0].xz().distance(w[1].xz()));
    }
    let total: f32 = (0..GOAL).map(gap).sum();
    let unit = length[length.len() - 1] / total;
    let mut stops = vec![0.0];
    for i in 0..GOAL {
        stops.push(stops[i] + gap(i) * unit);
    }
    Path { dense, length, stops }
});

/// Longitud recorrida al llegar a la casilla `at` (admite decimales).
fn length_at(at: f32) -> f32 {
    let at = at.clamp(0.0, GOAL as f32);
    let i = (at as usize).min(GOAL - 1);
    PATH.stops[i] + (PATH.stops[i + 1] - PATH.stops[i]) * (at - i as f32)
}

/// Punto del recorrido de la isla a ras de casilla; admite decimales.
pub fn isle(at: f32) -> Vec3 {
    let want = length_at(at);
    let i = PATH.length.partition_point(|l| *l < want).clamp(1, PATH.dense.len() - 1);
    let (l0, l1) = (PATH.length[i - 1], PATH.length[i]);
    PATH.dense[i - 1].lerp(PATH.dense[i], ((want - l0) / (l1 - l0).max(1e-6)).clamp(0.0, 1.0)) + Vec3::Y * LIFT
}

/// Sentido de la marcha en la isla.
pub fn heading(at: f32) -> Vec3 {
    let d = isle((at + 0.15).min(GOAL as f32)) - isle((at - 0.15).max(0.0));
    Vec3::new(d.x, 0.0, d.z).normalize_or(Vec3::Z)
}

/// Punto de una casilla, sea de la isla o de la gruta.
pub fn point(p: Place) -> Vec3 {
    match p {
        Place::Isle(n) => isle(n as f32),
        Place::Under(k) => {
            // Herradura alrededor del lago de lava, abierta hacia el frente.
            let t = (k as f32 - 1.0) / (UNDER_LEN as f32 - 1.0);
            let a = 0.36 * TAU + t * 0.78 * TAU;
            CAVE + Vec3::new(a.cos() * 6.1, LIFT, a.sin() * 5.2)
        }
    }
}

/// Dirección desde la que mejor se ve un punto: desde fuera de la isla.
pub fn outward(p: Vec3) -> Vec3 {
    let radial = Vec3::new(p.x, 0.0, p.z).normalize_or(Vec3::Z);
    // Los islotes y la gruta se miran de frente.
    let front = smooth(18.0, 23.0, p.z).max(smooth(-20.0, -23.0, p.x));
    radial.lerp(Vec3::Z, front).normalize_or(Vec3::Z)
}

struct Land {
    height: Vec<f32>,
    /// 0 tierra adentro y 1 en el fondo del mar.
    shore: Vec<f32>,
}

const LO: Vec2 = Vec2::new(-53.0, -38.0);
const SIZE: Vec2 = Vec2::new(88.0, 82.0);
const NX: usize = 330;
const NZ: usize = 308;

fn sculpt(p: Vec2, samples: &[(Vec2, f32)]) -> (f32, f32) {
    let r = p.length();
    // Media de las alturas del camino, dominada por el tramo más cercano: entre vuelta y
    // vuelta el salto se concentra en un cortado.
    let (near, near_y) = samples.iter().map(|(q, y)| (p.distance_squared(*q), *y)).fold(((r - 3.6).max(0.0).powi(2), SUMMIT), |a, b| if b.0 < a.0 { b } else { a });
    let d = near.sqrt();
    // Lejos del camino la roca se retuerce para que los cortados no sean redondos.
    let bend = |f: f32, s: u32| Vec2::new(wobble(p * f, s), wobble(p * f, s + 1));
    let w = p + (bend(0.3, 61) * 1.5 + bend(1.1, 63) * 0.4) * smooth(1.6, 3.2, d);
    let (mut sum, mut total) = (0.0f32, 0.0f32);
    let mut add = |d2: f32, y: f32| {
        let k = (d2 + 0.4).powi(-6);
        sum += k * y;
        total += k;
    };
    for (q, y) in samples {
        // En la montaña el llano se ensancha hacia dentro: ahí crecen los árboles.
        let q = if q.length() < R0 + 0.5 { *q * (1.0 - 0.75 / q.length()) } else { *q };
        add(w.distance_squared(q), *y);
    }
    add((w.length() - 3.6).max(0.0).powi(2), SUMMIT);
    let rough = wobble(p * 0.55, 5);
    let mut h = sum / total;
    h += rough * 0.45 * smooth(1.7, 2.6, d);
    h += (near_y - h) * smooth(2.0, 1.45, d);

    // Costa. Dentro de la espiral no hay mar, aunque el camino quede lejos.
    let a = (p.y.atan2(p.x) - START_ANGLE).rem_euclid(TAU);
    let first = R0 + (R1 - R0) * a / TAU / TURNS;
    let seam = smooth(TAU - 0.75, TAU, a);
    let rim = first + (R0 - first) * seam;
    let inland = r < rim;
    let mut shore = 0.0;
    if !inland {
        let islet = smooth(20.0, 24.0, p.y);
        let margin = 1.75 + 0.3 * islet + 0.7 * wobble(p * 0.8, 9);
        // Playas anchas, salvo bajo los puentes.
        let gap = BRIDGES.iter().map(|(a, b)| isle((a + b) / 2.0).xz().distance(p)).fold(f32::MAX, f32::min);
        let beach = 2.0 + 4.0 * smooth(4.0, 8.0, gap);
        let slope = beach + (1.7 - beach) * smooth(1.9, 4.2, h);
        shore = smooth(margin, margin + slope, d);
        h += (SEABED - h) * shore;
    }
    // Un canal de mar pasa bajo cada puente.
    for (a, b) in BRIDGES {
        let m = (a + b) / 2.0;
        let q = p - isle(m).xz();
        let (x, z) = (q.dot(heading(m).xz()).abs(), q.length());
        let half = isle(a).distance(isle(b)) / 2.0;
        let cut = smooth(half * 0.8, half * 0.35, x + 0.2 * wobble(p * 1.3, 8)) * smooth(4.5, 2.6, z);
        h = h.min(h + (-0.9 - h) * cut);
    }

    // Barranco del puente roto: un tajo hacia el mar con lava en el fondo.
    let broken = isle(CLIFF as f32 + 0.5);
    let (out, along) = (outward(broken).xz(), heading(CLIFF as f32 + 0.5).xz());
    let q = p - broken.xz();
    let (x, z) = (q.dot(along).abs() + 0.25 * wobble(p * 1.4, 3), q.dot(out));
    let cut = smooth(1.95, 1.25, x) * smooth(-2.9, -2.1, z) * smooth(4.0, 3.2, z);
    h += (broken.y - 5.2 - h) * cut;

    // Cauce del arroyo, desde la terraza de arriba hasta el mar.
    let s = isle(STREAM).xz();
    let dir = s.normalize();
    let (x, z) = ((p.dot(dir.perp())).abs(), p.dot(dir) - s.length());
    h -= 1.0 * smooth(1.5, 0.8, x) * smooth(-3.6, -3.0, z) * (1.0 - shore);

    // Volcán, con costillas, cráter y un reguero hacia la gruta.
    let v = p - VOLCANO;
    let va = v.y.atan2(v.x);
    let ribs = 1.0 + 0.055 * (va * 7.0).sin() + 0.04 * (va * 13.0 + 1.0).sin() + 0.07 * wobble(p * 0.7, 21);
    let vd = v.length() * ribs;
    let cone = |d: f32| SEABED + 21.5 * (1.0 - d / 17.0).max(0.0).powf(1.75);
    let lip = cone(CRATER_R);
    let vh = if vd < CRATER_R { lip - 2.4 * (1.0 - (vd / CRATER_R).powi(2)) } else { cone(vd) };
    let run = (CAVE.xz() - VOLCANO).normalize();
    let (x, z) = (v.dot(run.perp()).abs(), v.dot(run));
    let channel = 0.7 * smooth(1.25, 0.6, x) * smooth(1.5, 3.0, z) * smooth(0.0, 2.0, (p - CAVE.xz()).dot(-run));
    let vh = vh - channel;

    // Explanada de la gruta y su lago.
    let c = (p - CAVE.xz()) * Vec2::new(0.9, 1.0);
    let cd = c.length() + 0.7 * wobble(p * 0.9, 31);
    let edge = smooth(7.9, 11.0, cd);
    let ch = CAVE.y + (SEABED - CAVE.y) * edge - 1.3 * smooth(POOL_R + 0.5, POOL_R - 0.4, (p - CAVE.xz()).length()) - channel;

    for (other, sea) in [(vh, smooth(0.8, SEABED, vh)), (ch, edge)] {
        if other > h {
            (h, shore) = (other, sea);
        }
    }
    // Farallones sueltos que asoman del agua.
    for (x, z, rad, top) in [(29.0, 12.0, 1.7, 3.4), (27.5, -14.0, 2.3, 4.6), (-23.0, 36.5, 1.3, 1.9), (22.5, 35.0, 1.5, 2.3), (-45.0, 22.0, 1.6, 2.6)] {
        let d = p.distance(Vec2::new(x, z)) + 0.5 * wobble(p * 1.7, 41);
        let s = SEABED + (top - SEABED) * smooth(rad * 1.7, rad * 0.55, d);
        h = h.max(s);
    }
    (h, shore)
}

static LAND: LazyLock<Land> = LazyLock::new(|| {
    let bridged = |l: f32| BRIDGES.iter().any(|(a, b)| l > length_at(*a) && l < length_at(*b));
    let samples: Vec<(Vec2, f32)> = PATH
        .dense
        .iter()
        .zip(&PATH.length)
        .step_by(3)
        .filter(|(_, l)| !bridged(**l))
        .map(|(p, _)| (p.xz(), p.y))
        .collect();
    let row = |j: usize| -> Vec<(f32, f32)> {
        (0..=NX).map(|i| sculpt(LO + SIZE * Vec2::new(i as f32 / NX as f32, j as f32 / NZ as f32), &samples)).collect()
    };
    let rows: Vec<usize> = (0..=NZ).collect();
    let done: Vec<(f32, f32)> = std::thread::scope(|s| {
        let jobs: Vec<_> = rows.chunks(NZ / 8 + 1).map(|part| s.spawn(move || part.iter().flat_map(|j| row(*j)).collect::<Vec<_>>())).collect();
        jobs.into_iter().flat_map(|j| j.join().expect("el relieve no falla")).collect()
    });
    let (height, shore) = done.into_iter().unzip();
    Land { height, shore }
});

fn lookup(grid: &[f32], p: Vec2, outside: f32) -> f32 {
    let g = (p - LO) / SIZE * Vec2::new(NX as f32, NZ as f32);
    if g.x < 0.0 || g.y < 0.0 || g.x > NX as f32 || g.y > NZ as f32 {
        return outside;
    }
    let (i, j) = ((g.x as usize).min(NX - 1), (g.y as usize).min(NZ - 1));
    let (u, v) = (g.x - i as f32, g.y - j as f32);
    let at = |i: usize, j: usize| grid[j * (NX + 1) + i];
    (at(i, j) * (1.0 - u) + at(i + 1, j) * u) * (1.0 - v) + (at(i, j + 1) * (1.0 - u) + at(i + 1, j + 1) * u) * v
}

/// Altura del suelo.
pub fn height(p: Vec2) -> f32 {
    lookup(&LAND.height, p, SEABED)
}

/// Lo que cambia la altura alrededor de un punto: grande en los cortados.
pub fn steepness(p: Vec2) -> f32 {
    let e = 0.4;
    let d = |v: Vec2| (height(p + v) - height(p - v)) / (2.0 * e);
    d(Vec2::X * e).hypot(d(Vec2::Y * e))
}

/// Distancia al recorrido más cercano, gruta incluida.
pub fn clearance(p: Vec2) -> f32 {
    let isle = PATH.dense.iter().step_by(4).map(|q| q.xz().distance_squared(p)).fold(f32::MAX, f32::min);
    let cave = (1..=UNDER_LEN).map(|k| point(Place::Under(k)).xz().distance_squared(p)).fold(f32::MAX, f32::min);
    isle.min(cave).sqrt()
}

/// Zona de ceniza: volcán y gruta.
pub fn ash(p: Vec2) -> f32 {
    smooth(17.0, 12.5, p.distance(VOLCANO)).max(smooth(12.0, 9.0, p.distance(CAVE.xz())))
}

pub fn ground() -> Geo {
    let mut g = Geo::new();
    let at = |u: f32, v: f32| LO + SIZE * Vec2::new(u, 1.0 - v);
    g.surface(NX, NZ, false, |u, v| { let p = at(u, v); Vec3::new(p.x, height(p), p.y) }, |_, _| Color::WHITE);
    g.weigh(|p, _| {
        let q = p.xz();
        let around = (0..8).map(|k| height(q + Vec2::from_angle(k as f32 * PI / 4.0) * 0.9)).sum::<f32>() / 8.0;
        let sand = smooth(0.04, 0.3, lookup(&LAND.shore, q, 1.0)).max(smooth(1.0, 0.6, p.y)) * smooth(2.7, 1.7, p.y);
        Vec4::new(sand, ash(q), smooth(0.15, 1.6, around - p.y), 0.5 + 0.5 * wobble(q * 0.5, 77))
    });
    g
}

/// Superficie del mar: fina cerca de la costa y enorme hasta el horizonte.
pub fn sea() -> Geo {
    let mut g = Geo::new();
    let center = Vec2::new(-9.0, 3.0);
    let ring = |v: f32| if v < 0.12 { 420.0 - 370.0 * (v / 0.12).powf(0.35) } else { 50.0 * (1.0 - (v - 0.12) / 0.88) };
    let at = |u: f32, v: f32| center + Vec2::from_angle(-u * TAU) * ring(v);
    g.surface(260, 170, true, |u, v| { let p = at(u, v); Vec3::new(p.x, 0.0, p.y) }, |_, _| Color::WHITE);
    g.weigh(|p, _| Vec4::new((-height(p.xz()) / -SEABED).clamp(0.0, 1.0), 0.0, 0.0, 1.0));
    g
}

/// Cinta de agua que baja por el cauce: cascada de arriba, arroyo y salto al mar.
pub fn waterfall() -> Geo {
    let s = isle(STREAM).xz();
    let dir = s.normalize();
    let mut rows: Vec<(f32, f32, f32)> = Vec::new();
    let (mut r, mut travelled) = (s.length() - 3.3, 0.0f32);
    while r < s.length() + 9.0 {
        let y = height(dir * r).max(-0.25) + 0.24;
        let y = rows.last().map_or(y, |l| y.min(l.1));
        travelled += rows.last().map_or(0.0, |l| (r - l.0).hypot(y - l.1));
        rows.push((r, y, travelled));
        if y < 0.02 {
            break;
        }
        r += 0.12;
    }
    let mut g = Geo::new();
    let n = rows.len() - 1;
    let long = rows[n].2;
    let pick = |v: f32| rows[(v * n as f32).round() as usize];
    let side = Vec3::new(-dir.y, 0.0, dir.x);
    g.surface(
        10,
        n,
        false,
        |u, v| {
            let (r, y, t) = pick(v);
            let x = u * 2.0 - 1.0;
            let wide = 0.95 + 0.35 * t / long;
            Vec3::new(dir.x * r, y + 0.1 * (1.0 - x * x), dir.y * r) + side * x * wide
        },
        |p, _| if p.y < 1.4 { Color::srgb(0.9, 0.0, 0.0) } else { Color::srgb(0.25, 0.0, 0.0) },
    );
    // La textura baja con el agua: V es la distancia recorrida.
    g.map_uv(|p| {
        let r = p.xz().dot(dir);
        let k = rows.partition_point(|x| x.0 < r - 1e-3).min(n);
        Vec2::new(p.xz().dot(side.xz()), -rows[k].2)
    });
    g
}

/// Dónde rompe la cascada contra el mar.
pub fn splash() -> Vec3 {
    let dir = isle(STREAM).xz().normalize();
    let mut r = isle(STREAM).xz().length();
    while height(dir * r) > -0.1 && r < 40.0 {
        r += 0.1;
    }
    Vec3::new(dir.x * r, 0.1, dir.y * r)
}

/// Lava: cráter, reguero, lago de la gruta y fondo del barranco.
pub fn lava() -> Geo {
    let mut g = Geo::new();
    let disc = |g: &mut Geo, c: Vec3, r: f32| {
        g.lathe(c, &[(r, 0.0), (0.0, 0.0)], 40, Color::WHITE);
    };
    disc(&mut g, CRATER - Vec3::Y * 0.55, CRATER_R * 0.95);
    disc(&mut g, CAVE - Vec3::Y * 0.28, POOL_R + 0.35);
    let broken = isle(CLIFF as f32 + 0.5);
    disc(&mut g, broken + outward(broken) * 0.6 - Vec3::Y * 4.6, 3.0);
    let run = (CAVE.xz() - VOLCANO).normalize();
    let len = CAVE.xz().distance(VOLCANO) - POOL_R;
    g.surface(
        6,
        90,
        false,
        |u, v| {
            let z = CRATER_R - 1.2 + (len - CRATER_R + 1.2) * (1.0 - v);
            let p = VOLCANO + run * z + run.perp() * (u * 2.0 - 1.0) * -(0.72 + 0.14 * (z * 1.9).sin());
            Vec3::new(p.x, height(VOLCANO + run * z).max(height(p).min(height(VOLCANO + run * z) + 0.25)) + 0.2, p.y)
        },
        |_, _| Color::WHITE,
    );
    g
}

/// ¿Se ve `to` desde `from` sin que el terreno se interponga?
pub fn visible(from: Vec3, to: Vec3) -> bool {
    (1..24).all(|i| {
        let p = to.lerp(from, i as f32 / 24.0);
        height(p.xz()) + 0.35 < p.y + 0.6 * f32::from(i < 3)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tiles_are_spaced_and_do_not_overlap() {
        let all: Vec<Vec3> = (0..=GOAL).map(|i| point(Place::Isle(i))).chain((1..=UNDER_LEN).map(|k| point(Place::Under(k)))).collect();
        for (i, a) in all.iter().enumerate() {
            for (j, b) in all.iter().enumerate().skip(i + 1) {
                let d = a.xz().distance(b.xz());
                assert!(d > 2.2, "{i}-{j}: {d}");
            }
        }
        for i in 0..GOAL {
            let d = all[i].distance(all[i + 1]);
            assert!((2.2..6.2).contains(&d), "{i}: {d}");
        }
    }

    #[test]
    fn path_climbs_from_the_beach_to_the_summit() {
        assert!((0.9..1.5).contains(&isle(0.0).y));
        assert!((isle(GOAL as f32).y - SUMMIT - LIFT).abs() < 0.05);
        assert!(isle(WALL as f32).y < isle(CLIFF as f32).y);
    }

    #[test]
    fn tiles_rest_on_the_ground_except_on_bridges() {
        for i in 0..=GOAL {
            let p = isle(i as f32);
            let h = height(p.xz());
            let bridge = BRIDGES.iter().any(|(a, b)| i as f32 > *a - 0.6 && (i as f32) < *b + 0.6) || (i as f32 - STREAM).abs() < 0.6;
            assert!(h < p.y + 0.02, "{i} enterrada: {h} > {}", p.y);
            assert!(bridge || p.y - h < 0.75, "{i} flota {}", p.y - h);
        }
        // Bajo los puentes hay agua, y en el puente roto, vacío.
        for (a, b) in BRIDGES {
            let h = height(isle((a + b) / 2.0).xz());
            assert!(h < 0.0, "puente {a}-{b}: {h}");
        }
        assert!(isle(CLIFF as f32 + 0.5).y - height(isle(CLIFF as f32 + 0.5).xz()) > 3.0);
    }

    #[test]
    fn island_is_surrounded_by_sea_and_has_a_volcano() {
        for i in 0..=100 {
            let t = i as f32 / 100.0;
            for p in [Vec2::new(LO.x + SIZE.x * t, LO.y), Vec2::new(LO.x + SIZE.x * t, LO.y + SIZE.y), Vec2::new(LO.x, LO.y + SIZE.y * t), Vec2::new(LO.x + SIZE.x, LO.y + SIZE.y * t)] {
                assert!(height(p) < -0.3, "{p}: {}", height(p));
            }
        }
        assert!(height(VOLCANO + Vec2::X * CRATER_R * 1.05) > 10.0);
        assert!(splash().xz().length() > isle(STREAM).xz().length());
    }

    #[test]
    fn terrain_faces_up() {
        let g = ground();
        assert!((0..g.vertex_count()).all(|i| g.normal(i).y > 0.0));
    }
}
