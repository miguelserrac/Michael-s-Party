//! Relieve de la isla: el recorrido, las terrazas que se tallan a su alrededor, el río, el
//! volcán, la gruta y el mar.
//!
//! El camino sube en zigzag de la playa, al frente, a la cumbre, al fondo: cada zona queda
//! más alta y más lejos que la anterior, y desde el frente se ven todas.
//!
//! El recorrido manda: el terreno se calcula a partir de él y se guarda en una rejilla
//! que consultan la vegetación, el agua y la cámara para apoyarse en el suelo.

use std::f32::consts::{PI, TAU};
use std::sync::LazyLock;

use bevy::prelude::*;

use super::rules::{CLIFF, DRAGON, GOAL, Place, RIVER, UNDER_LEN, WALL};
use crate::geo::*;
use crate::textures::wobble;

/// Lo que sobresale una casilla del suelo.
pub const LIFT: f32 = 0.16;
/// Altura de la explanada de la cima.
pub const SUMMIT: f32 = 14.4;
pub const VOLCANO: Vec2 = Vec2::new(-34.0, -15.0);
/// Boca del cráter.
pub const CRATER: Vec3 = Vec3::new(-34.0, 13.2, -15.0);
const CRATER_R: f32 = 2.9;
/// Centro de la gruta del Inframundo.
pub const CAVE: Vec3 = Vec3::new(-32.5, 0.75, 8.5);
pub const POOL_R: f32 = 3.0;
const SEABED: f32 = -2.6;
/// Casillas sobre puentes de madera, en unidades de casilla.
pub const BRIDGES: [(f32, f32); 2] = [(3.5, 5.6), (11.4, 13.55)];
/// Casilla bajo la que pasa el arroyo que cae en cascada.
pub const STREAM: f32 = 42.0;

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
        RIVER => 2.5,
        CLIFF => 2.0,
        DRAGON => 1.5,
        i if i + 1 == GOAL => 1.25,
        _ => 1.0,
    }
}

static PATH: LazyLock<Path> = LazyLock::new(|| {
    let v = Vec3::new;
    let control = [
        // Playa de salida, con su palmeral y dos puentes entre islotes.
        v(-25.5, 1.0, 26.5), v(-22.0, 1.05, 30.8), v(-16.0, 1.15, 31.6), v(-10.2, 1.3, 29.6), v(-4.4, 1.35, 28.4), v(1.6, 1.4, 30.2), v(7.6, 1.4, 32.4),
        v(13.6, 1.45, 31.2), v(19.0, 1.55, 28.6), v(24.6, 1.75, 27.8),
        // Ruinas de piedra: el Primer Muro.
        v(27.8, 2.0, 24.0), v(26.0, 2.3, 20.0), v(20.8, 2.5, 18.6), v(15.4, 2.6, 20.8), v(9.6, 2.65, 21.0),
        // Valle del Río.
        v(4.0, 2.65, 18.2), v(-2.0, 2.6, 17.0), v(-8.0, 2.4, 18.4), v(-14.0, 2.3, 19.0), v(-19.2, 2.9, 16.8), v(-20.2, 4.2, 12.4), v(-16.6, 5.2, 8.8),
        // Meseta rocosa y puente roto.
        v(-11.0, 5.7, 7.4), v(-5.0, 6.0, 9.6), v(1.0, 6.2, 9.4), v(7.0, 6.5, 7.2), v(13.0, 6.8, 7.4), v(18.6, 7.1, 8.4), v(23.2, 7.4, 5.8), v(24.0, 7.9, 1.2), v(20.4, 8.4, -1.8),
        // Cuesta del Dragón, con el volcán enfrente.
        v(14.8, 8.9, -2.2), v(9.0, 9.6, -3.2), v(3.0, 10.4, -2.4), v(-3.0, 11.2, -2.4), v(-8.8, 11.9, -4.0), v(-13.0, 12.5, -7.6), v(-12.0, 13.0, -12.2),
        // Cumbre Dorada.
        v(-7.0, 13.5, -14.4), v(-1.2, 13.9, -13.2), v(4.6, 14.2, -14.0), v(10.2, 14.4, -13.0),
    ];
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

/// Dirección desde la que mejor se ve un punto: de frente, algo ladeada en los extremos.
pub fn outward(p: Vec3) -> Vec3 {
    let side = if p.x < -20.0 { 0.0 } else { 0.022 * p.x };
    Vec3::new(side, 0.0, 1.0).normalize()
}

/// Cauce del río: por dónde baja, a qué altura va el agua y lo ancho que es. Nace en una poza
/// de la meseta, cae en cascada al valle, pasa bajo las pasarelas y llega al mar.
fn river() -> [(Vec2, f32, f32); 9] {
    let s = isle(STREAM);
    let r = isle(RIVER as f32 + 0.5);
    let d = heading(STREAM).xz().perp();
    let up = if d.y > 0.0 { -d } else { d };
    let top = s.y - 0.85;
    [
        (s.xz() + up * 3.2, top + 0.02, 1.7),
        (s.xz() + up * 1.6, top, 1.0),
        (s.xz(), top - 0.03, 0.95),
        (s.xz() - up * 1.9, top - 0.08, 1.0),
        (s.xz().lerp(r.xz(), 0.42), r.y - 0.72, 1.5),
        (s.xz().lerp(r.xz(), 0.72), r.y - 0.85, 2.3),
        (r.xz(), RIVER_LEVEL, 2.45),
        (r.xz() + Vec2::new(0.6, 3.2), RIVER_LEVEL - 0.3, 2.5),
        (r.xz() + Vec2::new(1.8, 7.4), 0.02, 3.4),
    ]
}

/// Altura del agua bajo las pasarelas de barriles y cajas.
pub const RIVER_LEVEL: f32 = 1.55;

/// Punto del río más cercano: distancia al eje, altura del agua, semiancho y lo recorrido.
fn stream_at(p: Vec2, course: &[(Vec2, f32, f32)]) -> (f32, f32, f32) {
    course
        .windows(2)
        .map(|w| {
            let (a, b) = (w[0], w[1]);
            let d = b.0 - a.0;
            let t = ((p - a.0).dot(d) / d.length_squared()).clamp(0.0, 1.0);
            (p.distance(a.0 + d * t), a.1 + (b.1 - a.1) * t, a.2 + (b.2 - a.2) * t)
        })
        .min_by(|a, b| (a.0 - a.2).total_cmp(&(b.0 - b.2)))
        .unwrap_or((f32::MAX, 0.0, 1.0))
}

/// Lo que separa un punto de la orilla del río; negativo, dentro del agua.
pub fn off_stream(p: Vec2) -> f32 {
    let (d, _, half) = stream_at(p, &river());
    d - half
}

/// Contorno de la tierra firme; la playa y sus islotes van aparte, pegados al camino.
const COAST: [Vec2; 15] = [
    Vec2::new(-20.5, 20.5), Vec2::new(-23.5, 13.0), Vec2::new(-22.0, 2.0), Vec2::new(-18.0, -8.0), Vec2::new(-16.0, -17.5), Vec2::new(-7.0, -21.0), Vec2::new(4.0, -24.0),
    Vec2::new(15.0, -24.0), Vec2::new(20.0, -12.0), Vec2::new(26.0, -4.5), Vec2::new(28.5, 4.0), Vec2::new(27.5, 13.0), Vec2::new(29.5, 24.0), Vec2::new(13.0, 27.0), Vec2::new(-5.0, 23.5),
];

/// Distancia con signo a la costa: negativa tierra adentro.
fn coast(p: Vec2) -> f32 {
    let n = COAST.len();
    let (mut d, mut inside) = (f32::MAX, false);
    for i in 0..n {
        let (a, b) = (COAST[i], COAST[(i + 1) % n]);
        let t = ((p - a).dot(b - a) / (b - a).length_squared()).clamp(0.0, 1.0);
        d = d.min(p.distance(a + (b - a) * t));
        if (a.y > p.y) != (b.y > p.y) && p.x < a.x + (p.y - a.y) / (b.y - a.y) * (b.x - a.x) {
            inside = !inside;
        }
    }
    if inside { -d } else { d }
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

/// Centro de la explanada de la cima, algo por detrás de la última casilla.
fn peak() -> Vec2 {
    isle(GOAL as f32).xz() + Vec2::new(0.0, -3.4)
}

fn sculpt(p: Vec2, samples: &[(Vec2, f32)], course: &[(Vec2, f32, f32)], peak: Vec2) -> (f32, f32) {
    let r = p.distance(peak);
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
        // El llano se ensancha hacia el fondo: ahí crecen los árboles.
        add(w.distance_squared(*q - Vec2::Y * 0.7), *y);
    }
    add((w.distance(peak) - 3.6).max(0.0).powi(2), SUMMIT);
    let rough = wobble(p * 0.55, 5);
    let mut h = sum / total;
    h += rough * 0.45 * smooth(1.7, 2.6, d);
    h += (near_y - h) * smooth(2.0, 1.45, d);

    // Costa: tierra firme dentro del contorno y, fuera, lo que rodea al camino de la playa.
    let sea = coast(p) + 0.9 * wobble(p * 0.55, 9);
    let islet = smooth(23.0, 26.0, p.y);
    let margin = 1.75 + 0.3 * islet + 0.7 * wobble(p * 0.8, 9);
    let gap = BRIDGES.iter().map(|(a, b)| isle((a + b) / 2.0).xz().distance(p)).fold(f32::MAX, f32::min);
    // Playas anchas, salvo bajo los puentes.
    let beach = 2.0 + 3.6 * smooth(4.0, 8.0, gap);
    let slope = beach + (1.7 - beach) * smooth(1.9, 4.2, h);
    // Tierra adentro no hay orilla; fuera del contorno manda lo más cercano, costa o camino.
    let mut shore = if sea < 0.0 { 0.0 } else { smooth(margin, margin + slope, d.min(sea + margin)) };
    // Tierra adentro y lejos del camino, las terrazas bajas ondulan un poco.
    h += 0.5 * wobble(p * 0.23, 71) * smooth(2.4, 5.0, d) * (1.0 - shore);
    h += (SEABED - h) * shore;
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

    // Cauce del río: hondo por el eje y con orillas suaves.
    let (x, level, half) = stream_at(p, course);
    let x = x + 0.22 * wobble(p * 1.2, 33);
    let bed = level - 0.75 * smooth(half * 1.05, half * 0.5, x) - 0.12;
    let bank = smooth(half * 1.05, half * 1.05 + 1.1 + 0.25 * (h - level).max(0.0), x);
    // Las dos casillas de la orilla no se las lleva el agua.
    let firm = [RIVER, RIVER + 1].map(|n| isle(n as f32).xz().distance(p)).into_iter().fold(f32::MAX, f32::min);
    let bank = bank.max(smooth(1.75, 1.3, firm));
    if h > bed {
        h = bed + (h - bed) * bank;
    }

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
    for (x, z, rad, top) in [(32.0, 13.0, 1.4, 3.4), (25.5, -14.5, 2.3, 5.6), (-28.0, 34.5, 1.3, 1.9), (24.0, 36.0, 1.5, 2.3), (-45.0, 24.0, 1.6, 2.6), (3.0, 37.0, 1.1, 1.3)] {
        let d = p.distance(Vec2::new(x, z)) + 0.5 * wobble(p * 1.7, 41);
        let s = SEABED + (top - SEABED) * smooth(rad * 1.7, rad * 0.55, d);
        h = h.max(s);
    }
    (h, shore)
}

static LAND: LazyLock<Land> = LazyLock::new(|| {
    let (course, peak) = (river(), peak());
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
        (0..=NX).map(|i| sculpt(LO + SIZE * Vec2::new(i as f32 / NX as f32, j as f32 / NZ as f32), &samples, &course, peak)).collect()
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

/// Cinta de agua del río: poza, arroyo, cascada, rápidos y desembocadura.
pub fn waterfall() -> Geo {
    let course = river();
    // Puntos seguidos a lo largo del eje, con curvas suaves.
    let n = 150;
    let at = |v: f32| {
        let x = v.clamp(0.0, 1.0) * (course.len() - 1) as f32;
        let i = (x as usize).min(course.len() - 2);
        let t = x - i as f32;
        let get = |k: isize| course[(i as isize + k).clamp(0, course.len() as isize - 1) as usize];
        let (a, b, c, d) = (get(-1).0, get(0), get(1), get(2).0);
        let p = b.0 + 0.5 * t * (c.0 - a + t * (2.0 * a - 5.0 * b.0 + 4.0 * c.0 - d + t * (3.0 * (b.0 - c.0) + d - a)));
        // La caída es casi a plomo: se concentra en la mitad de su tramo.
        let fall = if b.1 - c.1 > 1.0 { smooth(0.12, 0.62, t) } else { t };
        (p, b.1 + (c.1 - b.1) * fall, b.2 + (c.2 - b.2) * t)
    };
    let mut rows: Vec<(Vec2, f32, f32, f32)> = Vec::new();
    for i in 0..=n {
        let (p, y, w) = at(i as f32 / n as f32);
        let y = y.max(height(p) + 0.1).min(rows.last().map_or(f32::MAX, |r| r.1));
        let run = rows.last().map_or(0.0, |r| r.3 + r.0.distance(p).hypot(r.1 - y));
        rows.push((p, y, w, run));
    }
    let mut g = Geo::new();
    let pick = |v: f32| (v * n as f32).round() as usize;
    let side = |i: usize| (rows[(i + 1).min(n)].0 - rows[i.saturating_sub(1)].0).normalize_or(Vec2::Y).perp();
    let steep = |i: usize| (rows[i.saturating_sub(1)].1 - rows[(i + 1).min(n)].1) / rows[(i + 1).min(n)].0.distance(rows[i.saturating_sub(1)].0).max(0.05);
    g.surface(
        10,
        n,
        false,
        |u, v| {
            let i = pick(v);
            let (p, y, w, _) = rows[i];
            let x = u * 2.0 - 1.0;
            let q = p + side(i) * x * (w + 0.35);
            Vec3::new(q.x, y + 0.05 * (1.0 - x * x), q.y)
        },
        |_, _| Color::WHITE,
    );
    // La textura baja con el agua: V es la distancia recorrida. Espuma donde cae y en la boca.
    let near = |p: Vec3| {
        let q = p.xz();
        (0..=n).min_by(|a, b| (rows[*a].0.distance_squared(q) + (rows[*a].1 - p.y).powi(2)).total_cmp(&(rows[*b].0.distance_squared(q) + (rows[*b].1 - p.y).powi(2)))).unwrap_or(0)
    };
    g.weigh(|p, _| {
        let i = near(p);
        let foam = smooth(0.4, 1.5, steep(i)).max(0.85 * smooth(0.5, 0.1, rows[i].1));
        // En verde, lo cerca que está de la orilla: ahí hace espuma.
        let bank = ((p.xz() - rows[i].0).dot(side(i)) / (rows[i].2 + 0.35)).abs().min(1.0);
        Vec4::new(0.12 + 0.8 * foam, bank, 0.0, 1.0)
    });
    g.map_uv(|p| {
        let i = near(p);
        Vec2::new((p.xz() - rows[i].0).dot(side(i)), -rows[i].3)
    });
    g
}

/// Dónde rompe la cascada: al pie del salto, en el valle.
pub fn splash() -> Vec3 {
    let c = river();
    let p = c[3].0.lerp(c[4].0, 0.62);
    Vec3::new(p.x, c[4].1 + 0.1, p.y)
}

/// Orilla de cada pasarela del río: por dónde se cruza con barriles (0) o con cajas (1).
pub fn raft(which: usize, t: f32) -> Vec3 {
    let at = RIVER as f32 + 0.5;
    let (c, d) = (isle(at), heading(at));
    let side = Vec3::new(d.z, 0.0, -d.x) * if which == 0 { 1.55 } else { -1.55 };
    let long = isle(RIVER as f32).distance(isle(RIVER as f32 + 1.0)) - 2.3;
    Vec3::new(c.x, RIVER_LEVEL + 0.32, c.z) + side + d * ((t - 0.5) * long)
}

/// Dónde asoma la cabeza del dragón y hacia dónde escupe: a la cuesta por la que se sube.
pub fn dragon_den() -> (Vec3, Vec3) {
    let p = isle(DRAGON as f32 + 0.75);
    let back = heading(DRAGON as f32 - 2.0);
    let at = p - outward(p) * 3.1;
    (Vec3::new(at.x, p.y - LIFT, at.z), (-back + outward(p) * 0.75).normalize())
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
            // El río es lo más ancho que se cruza de una vez.
            assert!((2.2..if i == RIVER { 7.6 } else { 6.2 }).contains(&d), "{i}: {d}");
        }
    }

    #[test]
    fn path_climbs_from_the_beach_to_the_summit() {
        assert!((0.9..1.5).contains(&isle(0.0).y));
        assert!((isle(GOAL as f32).y - SUMMIT - LIFT).abs() < 0.05);
        let heights = [WALL, RIVER, CLIFF, DRAGON, GOAL].map(|n| isle(n as f32).y);
        assert!(heights.windows(2).all(|w| w[0] < w[1] + 0.6), "{heights:?}");
    }

    /// Ya no es una espiral: el camino gira a un lado y al otro varias veces.
    #[test]
    fn route_winds_both_ways() {
        let turn = |i: usize| heading(i as f32).cross(heading(i as f32 + 1.0)).y;
        let (left, right): (Vec<f32>, Vec<f32>) = (0..GOAL).map(turn).filter(|t| t.abs() > 0.05).partition(|t| *t > 0.0);
        assert!(left.len() > 15 && right.len() > 15, "{} y {}", left.len(), right.len());
    }

    /// Bajo las pasarelas hay agua, y las dos van de orilla a orilla sin tocarse.
    #[test]
    fn river_runs_under_both_rafts() {
        for which in 0..2 {
            for k in 0..=8 {
                let p = raft(which, 0.2 + 0.6 * k as f32 / 8.0);
                assert!(height(p.xz()) < RIVER_LEVEL, "{which}, {k}: {}", height(p.xz()));
            }
        }
        assert!(raft(0, 0.5).distance(raft(1, 0.5)) > 2.5);
        let g = waterfall();
        let folded = (0..g.vertex_count()).filter(|i| g.normal(*i).y < -0.05).count();
        // Al pie del salto la cinta se pliega un poco, bajo la espuma.
        assert!(folded * 50 < g.vertex_count(), "{folded} de {}", g.vertex_count());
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
        assert!(splash().y < isle(STREAM).y - 1.5, "la cascada cae de la meseta al valle");
    }

    #[test]
    fn terrain_faces_up() {
        let g = ground();
        assert!((0..g.vertex_count()).all(|i| g.normal(i).y > 0.0));
    }
}
