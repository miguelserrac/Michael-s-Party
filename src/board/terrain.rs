//! Relieve de la isla: el recorrido, las terrazas que se tallan a su alrededor, los ríos, el
//! volcán, la gruta, el mar y las islas del horizonte.
//!
//! El camino entra recto por la playa del sur, rodea la montaña por el oeste y el norte, hace
//! un quiebro en la esquina noreste y se enrosca hacia dentro hasta la cumbre: casi dos
//! vueltas completas, siempre cuesta arriba.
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
/// Altura de la salida y de la explanada de la cima.
const BEACH: f32 = 0.95;
pub const SUMMIT: f32 = 16.0;
/// Eje de la espiral: el templo de la cumbre.
pub const HUB: Vec2 = Vec2::new(-0.6, -3.4);
/// Radio de la explanada del templo.
const CROWN: f32 = 6.2;
pub const VOLCANO: Vec2 = Vec2::new(40.0, -23.5);
/// Boca del cráter.
pub const CRATER: Vec3 = Vec3::new(40.0, 14.6, -23.5);
const CRATER_R: f32 = 2.9;
/// Centro de la gruta del Inframundo.
pub const CAVE: Vec3 = Vec3::new(44.5, 0.75, 9.5);
pub const POOL_R: f32 = 3.0;
const SEABED: f32 = -2.6;
/// Casillas sobre puentes de madera, en unidades de casilla.
pub const BRIDGES: [(f32, f32); 1] = [(9.4, 11.6)];
/// Casilla bajo la que pasa el arroyo que cae en cascada a la laguna.
pub const STREAM: f32 = 46.0;

pub fn smooth(a: f32, b: f32, x: f32) -> f32 {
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

/// El trazado, visto desde arriba (X al este y Z al sur).
const ROUTE: [(f32, f32); 41] = [
    // Entrada recta desde la playa sur.
    (-7.0, 33.0), (-6.9, 28.8), (-7.0, 24.6), (-8.3, 20.6),
    // La gran curva: ladera oeste y vuelta por el norte.
    (-12.0, 17.2), (-17.2, 14.4), (-22.0, 10.9), (-25.2, 5.6), (-26.2, -0.8), (-25.6, -7.4), (-23.4, -13.8), (-19.4, -19.4), (-13.6, -23.0), (-7.0, -24.8), (-0.4, -25.4), (6.0, -25.2),
    // Quiebro del noreste, donde el río corta el camino.
    (11.2, -23.4), (15.4, -20.2), (20.2, -17.8), (23.6, -13.8),
    // Baja por el este y dobla por el sur, ya en lo alto del acantilado.
    (24.8, -8.4), (24.2, -2.4), (22.0, 3.4), (18.4, 8.6), (13.4, 12.4), (7.2, 14.2), (0.8, 14.0), (-5.0, 11.8), (-9.4, 7.8),
    // La espiral de dentro, hasta la cumbre.
    (-11.6, 2.4), (-11.8, -3.4), (-9.8, -8.8), (-5.6, -12.2), (-0.2, -13.2), (4.4, -11.8), (6.6, -8.4), (9.8, -5.2), (11.0, -0.8), (9.0, 3.4), (4.6, 5.6), (0.6, 5.8),
];

/// Altura del camino según lo recorrido, de 0 a 1: arranca llano en la playa y sube siempre
/// al mismo ritmo.
fn climb(u: f32) -> f32 {
    let (a, b) = (0.09, 0.03);
    let y = if u < a { u * u / (2.0 * a) } else if u > 1.0 - b { 1.0 - a / 2.0 - b / 2.0 - (1.0 - u) * (1.0 - u) / (2.0 * b) } else { u - a / 2.0 };
    BEACH + (SUMMIT - BEACH) * y / (1.0 - a / 2.0 - b / 2.0)
}

static PATH: LazyLock<Path> = LazyLock::new(|| {
    let mut flat = Vec::new();
    for i in 0..ROUTE.len() - 1 {
        let get = |k: isize| Vec2::from(ROUTE[(i as isize + k).clamp(0, ROUTE.len() as isize - 1) as usize]);
        let (a, b, c, d) = (get(-1), get(0), get(1), get(2));
        for k in 0..12 {
            let t = k as f32 / 12.0;
            flat.push(b + 0.5 * t * (c - a + t * (2.0 * a - 5.0 * b + 4.0 * c - d + t * (3.0 * (b - c) + d - a))));
        }
    }
    flat.push(ROUTE[ROUTE.len() - 1].into());
    let mut length = vec![0.0];
    for w in flat.windows(2) {
        length.push(length[length.len() - 1] + w[0].distance(w[1]));
    }
    let whole = length[length.len() - 1];
    let dense = flat.iter().zip(&length).map(|(p, l)| Vec3::new(p.x, climb(l / whole), p.y)).collect();
    let total: f32 = (0..GOAL).map(gap).sum();
    let mut stops = vec![0.0];
    for i in 0..GOAL {
        stops.push(stops[i] + gap(i) * whole / total);
    }
    Path { dense, length, stops }
});

/// Longitud recorrida al llegar a la casilla `at` (admite decimales).
pub fn length_at(at: f32) -> f32 {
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

/// Hacia dónde queda el mar: la cámara mira cada punto desde ese lado, con la montaña detrás,
/// y así la ladera nunca se interpone. La gruta se ve de frente.
pub fn outward(p: Vec3) -> Vec3 {
    if p.xz().distance(CAVE.xz()) < 13.0 {
        return Vec3::Z;
    }
    let d = p.xz() - HUB;
    let k = smooth(1.0, 5.0, d.length());
    let d = d.normalize_or(Vec2::Y) * k + Vec2::Y * (1.0 - k);
    Vec3::new(d.x, 0.0, d.y).normalize_or(Vec3::Z)
}

/// Punto de un cauce: por dónde pasa el eje, a qué altura va el agua y su semiancho.
type Bend = (Vec2, f32, f32);

struct Waters {
    /// El río del norte, el de las pasarelas, y el arroyo del sur, el de la laguna.
    courses: [Vec<Bend>; 2],
}

static WATERS: LazyLock<Waters> = LazyLock::new(|| {
    let r = isle(RIVER as f32 + 0.5);
    let down = { let d = heading(RIVER as f32 + 0.5).xz().perp(); if d.dot(r.xz() - HUB) > 0.0 { d } else { -d } };
    let spring = isle(66.6);
    let q = |t: f32| spring.xz().lerp(r.xz(), t);
    let l = r.y - 1.42;
    let north = vec![
        (q(0.23), spring.y - 1.3, 0.75),
        (q(0.31), spring.y - 1.4, 0.95),
        (q(0.44), l + 0.5, 1.7),
        (q(0.6), l + 0.34, 2.7),
        (q(0.8), l + 0.12, 2.3),
        (r.xz(), l, 2.45),
        (r.xz() + down * 3.4, l - 0.2, 2.2),
        (r.xz() + down * 5.6, l - 0.5, 2.0),
        (r.xz() + down * 7.6, 2.3, 2.3),
        (r.xz() + down * 9.4, 2.0, 2.5),
        (r.xz() + down * 12.5, 0.02, 3.6),
    ];
    let s = isle(STREAM);
    let down = outward(s).xz();
    let spring = isle(73.2);
    let q = |t: f32| spring.xz().lerp(s.xz(), t);
    let south = vec![
        (q(0.24), spring.y - 1.2, 0.7),
        (q(0.32), spring.y - 1.3, 0.85),
        (q(0.5), s.y - 0.72, 1.45),
        (q(0.72), s.y - 0.8, 1.35),
        (s.xz(), s.y - 0.88, 0.95),
        (s.xz() + down * 2.3, s.y - 1.0, 1.15),
        (s.xz() + down * 4.1, LEDGE - 0.35, 2.1),
        (s.xz() + down * 6.4, LEDGE - 0.45, 2.7),
        (s.xz() + down * 8.3, LEDGE - 0.6, 1.9),
        (s.xz() + down * 10.2, 0.02, 2.8),
        (s.xz() + down * 13.0, 0.0, 3.8),
    ];
    Waters { courses: [north, south] }
});

/// Altura de la repisa del sureste, con la poza en la que se remansa el arroyo.
const LEDGE: f32 = 4.9;

/// Altura del agua bajo las pasarelas de barriles y cajas.
pub fn river_level() -> f32 {
    WATERS.courses[0][5].1
}

/// Punto del cauce más cercano: distancia al eje, altura del agua y semiancho.
fn stream_at(p: Vec2, course: &[Bend]) -> (f32, f32, f32) {
    course
        .windows(2)
        .map(|w| {
            let (a, b) = (w[0], w[1]);
            let d = b.0 - a.0;
            let t = ((p - a.0).dot(d) / d.length_squared()).clamp(0.0, 1.0);
            // La caída es casi a plomo: se concentra en la mitad de su tramo.
            let fall = if a.1 - b.1 > 1.0 { smooth(0.12, 0.62, t) } else { t };
            (p.distance(a.0 + d * t), a.1 + (b.1 - a.1) * fall, a.2 + (b.2 - a.2) * t)
        })
        .min_by(|a, b| (a.0 - a.2).total_cmp(&(b.0 - b.2)))
        .unwrap_or((f32::MAX, 0.0, 1.0))
}

/// Lo que separa un punto de la orilla del río más cercano; negativo, dentro del agua.
pub fn off_stream(p: Vec2) -> f32 {
    WATERS.courses.iter().map(|c| { let (d, _, half) = stream_at(p, c); d - half }).fold(f32::MAX, f32::min)
}

/// Contorno de la isla, en el sentido de las agujas del reloj desde la playa de salida.
const COAST: [(f32, f32); 41] = [
    // Playa del sur.
    (-5.0, 41.0), (-11.0, 40.6), (-15.6, 36.0), (-15.0, 30.0), (-18.0, 26.4), (-22.6, 24.4),
    // Cala del puente y ladera oeste.
    (-25.6, 20.0), (-24.4, 15.8), (-29.6, 14.4), (-34.0, 8.0), (-33.0, 0.6), (-35.4, -7.0), (-32.0, -15.6),
    // Cala del noroeste y costa norte.
    (-27.0, -20.0), (-26.4, -27.0), (-19.0, -31.4), (-12.4, -30.8), (-6.0, -34.8), (3.0, -35.0), (8.6, -31.8), (15.0, -32.6), (22.0, -30.0), (28.6, -25.4),
    // Este: estrecho frente al volcán.
    (31.2, -18.0), (33.4, -11.0), (31.6, -4.0), (32.4, 3.0), (31.4, 9.4),
    // Brazo que abraza la laguna.
    (34.4, 16.0), (35.0, 24.4), (30.6, 31.4), (24.2, 28.8), (25.2, 20.4), (22.4, 17.4), (16.4, 19.8), (11.4, 21.4), (7.6, 17.0), (4.6, 20.8), (1.4, 25.0), (0.6, 31.0), (-0.4, 37.6),
];

/// Repisas y cerros sueltos: centro, altura y radio de su parte llana.
const SHELVES: [(f32, f32, f32, f32); 15] = [
    // Repisa de la poza y brazo de la laguna.
    (22.0, 14.4, LEDGE, 2.6), (28.0, 13.0, 4.4, 1.8), (30.0, 17.6, 3.5, 1.7), (30.0, 22.4, 2.8, 1.8), (28.2, 25.8, 1.9, 1.2),
    // Terrazas del oeste.
    (-30.6, 6.6, 2.3, 1.8), (-30.4, -7.0, 2.2, 2.0), (-29.6, -13.6, 3.2, 1.2),
    // Norte.
    (-22.6, -27.0, 2.6, 1.8), (-8.0, -31.0, 3.4, 1.8), (3.4, -31.6, 4.6, 1.6), (12.6, -29.6, 3.0, 1.6),
    // Este.
    (30.0, -9.0, 5.4, 1.4), (29.2, 1.0, 5.8, 1.4), (4.6, 18.6, 3.0, 0.8),
];

/// Farallones e islotes cercanos: centro, radio y altura.
const STACKS: [(f32, f32, f32, f32); 13] = [
    (-38.5, 19.0, 2.6, 4.2), (-31.0, 28.5, 1.7, 2.5), (-41.0, 0.5, 1.6, 3.2), (-39.0, -18.0, 2.4, 5.0), (-31.5, -33.0, 1.9, 3.4), (14.5, 31.5, 1.7, 2.0), (17.4, 34.0, 1.0, 1.1),
    (-20.0, 35.0, 1.6, 2.1), (24.5, 38.0, 2.3, 3.4), (-3.0, -40.5, 1.6, 3.0), (21.0, -37.5, 2.0, 4.4), (57.0, -6.0, 1.8, 3.4), (37.0, 30.0, 1.4, 1.9),
];

/// Distancia con signo a la costa: negativa tierra adentro.
fn coast(p: Vec2) -> f32 {
    let n = COAST.len();
    let (mut d, mut inside) = (f32::MAX, false);
    for i in 0..n {
        let (a, b) = (Vec2::from(COAST[i]), Vec2::from(COAST[(i + 1) % n]));
        let t = ((p - a).dot(b - a) / (b - a).length_squared()).clamp(0.0, 1.0);
        d = d.min(p.distance_squared(a + (b - a) * t));
        if (a.y > p.y) != (b.y > p.y) && p.x < a.x + (p.y - a.y) / (b.y - a.y) * (b.x - a.x) {
            inside = !inside;
        }
    }
    if inside { -d.sqrt() } else { d.sqrt() }
}

struct Land {
    height: Vec<f32>,
    /// 0 tierra adentro y 1 en el fondo del mar.
    shore: Vec<f32>,
}

const LO: Vec2 = Vec2::new(-46.0, -46.0);
const SIZE: Vec2 = Vec2::new(108.0, 94.0);
const NX: usize = 400;
const NZ: usize = 348;

/// Molde del relieve: puntos con su altura y el radio de su parte llana.
struct Mold {
    trail: Vec<(Vec2, f32)>,
    shelves: Vec<(Vec2, f32, f32)>,
}

fn sculpt(p: Vec2, mold: &Mold) -> (f32, f32) {
    // Media de las alturas del camino y las repisas, dominada por lo más cercano: entre
    // vuelta y vuelta el salto se concentra en un cortado.
    let (near, near_y) = mold.trail.iter().map(|(q, y)| (p.distance_squared(*q), *y)).fold((f32::MAX, 0.0), |a, b| if b.0 < a.0 { b } else { a });
    let d = near.sqrt();
    // Lejos del camino la roca se retuerce para que los cortados no sean redondos.
    let bend = |f: f32, s: u32| Vec2::new(wobble(p * f, s), wobble(p * f, s + 1));
    let w = p + (bend(0.7, 61) * 2.4 + bend(2.4, 63) * 0.9) * smooth(1.7, 3.6, d);
    let (mut sum, mut total) = (0.0f32, 0.0f32);
    let mut add = |away: f32, y: f32| {
        // A lo bajo se le da ventaja: el cortado queda pegado a la vuelta de arriba y la de
        // abajo se lleva una terraza ancha.
        let k = (away * away * 0.05 + 0.02).powi(-7) * (-0.5 * y).exp();
        sum += k * y;
        total += k;
    };
    for (q, y) in &mold.trail {
        add(w.distance(*q), *y);
    }
    for (q, y, r) in &mold.shelves {
        add((w.distance(*q) - r).max(0.0) + 0.6, *y);
    }
    let mut h = sum / total;
    h += 0.4 * wobble(p * 1.2, 5) * smooth(1.8, 3.0, d);
    // Lejos del camino, las terrazas ondulan.
    h += 0.9 * wobble(p * 0.6, 71) * smooth(2.6, 6.0, d);
    h += (near_y - h) * smooth(2.1, 1.5, d);

    // Costa: acantilado donde la tierra es alta y playa donde es baja.
    let sea = coast(p) + 3.4 * wobble(p * 0.9, 9) + 1.5 * wobble(p * 2.8, 10);
    let sandy = smooth(2.9, 1.7, h).max(smooth(14.0, 24.0, p.y) * smooth(6.0, 0.0, p.x));
    let slope = 1.5 + 4.3 * sandy;
    let shore = smooth(-slope, 0.35, sea) * smooth(1.6, 2.7, d);
    // Fuera, un bajío que se hunde poco a poco; la laguna, siempre poco honda.
    let lagoon = smooth(15.0, 8.0, p.distance(Vec2::new(16.0, 27.0)));
    let shelf = -0.32 + (SEABED + 0.32) * smooth(0.5, 17.0, sea + 7.0 * wobble(p * 0.6, 12)) * (1.0 - 0.72 * lagoon);
    h += (shelf - h) * shore;

    // Un canal de mar pasa bajo cada puente, desde la cala.
    for (a, b) in BRIDGES {
        let m = (a + b) / 2.0;
        let q = p - isle(m).xz();
        let (x, z) = (q.dot(heading(m).xz()).abs(), q.dot(outward(isle(m)).xz()));
        let half = isle(a).distance(isle(b)) / 2.0;
        let cut = smooth(half * 0.95, half * 0.35, x + 0.3 * wobble(p * 0.9, 8) - 0.12 * z.max(0.0)) * smooth(-5.0, -3.2, z) * smooth(11.0, 8.0, z);
        h = h.min(h + (-0.75 - h) * cut);
    }

    // Barranco del puente roto: un tajo hacia el mar con lava en el fondo.
    let broken = isle(CLIFF as f32 + 0.5);
    let (out, along) = (outward(broken).xz(), heading(CLIFF as f32 + 0.5).xz());
    let q = p - broken.xz();
    let (x, z) = (q.dot(along).abs() + 0.35 * wobble(p * 1.1, 3), q.dot(out));
    let cut = smooth(2.0, 1.35, x) * smooth(-3.4, -2.6, z) * smooth(9.0, 6.0, z);
    h += (RAVINE - h) * cut * f32::from(h > RAVINE);

    // Cauces: hondos por el eje y con orillas suaves.
    for course in &WATERS.courses {
        let (x, level, half) = stream_at(p, course);
        if x > half + 5.0 {
            continue;
        }
        let x = x + 0.22 * wobble(p * 1.2, 33);
        let bed = level - 0.75 * smooth(half * 1.05, half * 0.5, x) - 0.12;
        let bank = smooth(half * 1.05, half * 1.05 + 1.0 + 0.2 * (h - level).max(0.0), x);
        // Las casillas de la orilla no se las lleva el agua.
        let firm = [RIVER, RIVER + 1, 66, 67, 73, 74].into_iter().map(|n| isle(n as f32).xz().distance(p)).fold(f32::MAX, f32::min);
        let bank = bank.max(smooth(1.75, 1.3, firm));
        if h > bed {
            h = bed + (h - bed) * bank;
        }
    }

    // Volcán, con costillas, cráter y un reguero hacia la gruta.
    let v = p - VOLCANO;
    let va = v.y.atan2(v.x);
    let ribs = 1.0 + 0.03 * (va * 7.0).sin() + 0.02 * (va * 13.0 + 1.0).sin() + 0.2 * wobble(p * 1.1, 21) + 0.08 * wobble(p * 3.0, 22);
    let vd = v.length() * ribs;
    let cone = |d: f32| SEABED + 23.0 * (1.0 - d / 16.5).max(0.0).powf(1.7);
    let lip = cone(CRATER_R);
    let vh = if vd < CRATER_R { lip - 2.4 * (1.0 - (vd / CRATER_R).powi(2)) } else { cone(vd) };
    let run = (CAVE.xz() - VOLCANO).normalize();
    let (x, z) = (v.dot(run.perp()).abs(), v.dot(run));
    // Una lengua de roca negra une el volcán con la gruta.
    // Al llegar abajo se hunde, para no enterrar las casillas del fondo.
    let tongue = 1.5 - 0.16 * (x + 0.9 * wobble(p * 0.5, 23)).powi(2) - 8.0 * smooth(0.0, -4.0, z) - 1.1 * smooth(23.5, 26.6, z);
    let vh = vh.max(if (0.0..CAVE.xz().distance(VOLCANO)).contains(&z) { tongue } else { SEABED });
    let (axis, half) = rill(z);
    let channel = 0.7 * smooth(half + 0.45, half - 0.1, p.distance(axis)) * smooth(1.5, 3.0, z) * smooth(0.0, 2.0, (p - CAVE.xz()).dot(-run));
    let vh = vh - channel;

    // Explanada de la gruta y su lago.
    let c = (p - CAVE.xz()) * Vec2::new(0.9, 1.0);
    let cd = c.length() + 0.7 * wobble(p * 0.9, 31);
    let edge = smooth(7.9, 11.0, cd);
    let ch = CAVE.y + (SEABED - CAVE.y) * edge - 1.3 * smooth(POOL_R + 0.5, POOL_R - 0.4, (p - CAVE.xz()).length()) - channel;

    let mut shore = shore;
    for (other, sea) in [(vh, smooth(0.8, SEABED, vh)), (ch, edge)] {
        if other > h {
            (h, shore) = (other, sea);
        }
    }
    for (x, z, rad, top) in STACKS {
        let d = p.distance(Vec2::new(x, z)) + rad * (0.9 * wobble(p * 1.6, 41) + 0.4 * wobble(p * 4.0, 42));
        // Paredes casi a plomo con la cima llana, sobre un zócalo de bajío.
        let s = (-0.5 + (top + 0.5) * smooth(rad * 1.25, rad * 0.86, d)).min(SEABED + (top - SEABED) * smooth(rad * 4.0, rad * 0.9, d));
        if s > h {
            (h, shore) = (s, smooth(0.6, -0.4, s));
        }
    }
    (h, shore)
}

/// Fondo del barranco, donde corre la lava.
const RAVINE: f32 = 3.4;

static LAND: LazyLock<Land> = LazyLock::new(|| {
    let bridged = |l: f32| BRIDGES.iter().any(|(a, b)| l > length_at(*a) && l < length_at(*b));
    let trail = PATH.dense.iter().zip(&PATH.length).step_by(4).filter(|(_, l)| !bridged(**l)).map(|(p, _)| (p.xz(), p.y)).collect();
    let mut shelves: Vec<_> = SHELVES.iter().map(|(x, z, y, r)| (Vec2::new(*x, *z), *y, *r)).collect();
    shelves.push((HUB, SUMMIT, CROWN));
    let mold = &Mold { trail, shelves };
    let row = |j: usize| -> Vec<(f32, f32)> { (0..=NX).map(|i| sculpt(LO + SIZE * Vec2::new(i as f32 / NX as f32, j as f32 / NZ as f32), mold)).collect() };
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
    slope(p).length()
}

/// Hacia dónde sube el terreno, y cuánto.
pub fn slope(p: Vec2) -> Vec2 {
    let e = 0.4;
    let d = |v: Vec2| (height(p + v) - height(p - v)) / (2.0 * e);
    Vec2::new(d(Vec2::X * e), d(Vec2::Y * e))
}

/// Distancia al recorrido más cercano, gruta incluida.
pub fn clearance(p: Vec2) -> f32 {
    let isle = PATH.dense.iter().step_by(4).map(|q| q.xz().distance_squared(p)).fold(f32::MAX, f32::min);
    let cave = (1..=UNDER_LEN).map(|k| point(Place::Under(k)).xz().distance_squared(p)).fold(f32::MAX, f32::min);
    isle.min(cave).sqrt()
}

/// Zona de ceniza: volcán y gruta.
pub fn ash(p: Vec2) -> f32 {
    let run = (CAVE.xz() - VOLCANO).normalize();
    let along = (p - VOLCANO).dot(run).clamp(0.0, CAVE.xz().distance(VOLCANO));
    let tongue = smooth(5.4, 3.4, p.distance(VOLCANO + run * along));
    smooth(15.5, 12.0, p.distance(VOLCANO)).max(smooth(12.0, 9.0, p.distance(CAVE.xz()))).max(tongue)
}

/// Lo cerrada que es la espesura en un punto, de 0 a 1.
pub fn grove(p: Vec2) -> f32 {
    smooth(-0.3, 0.25, wobble(p * 0.8, 77))
}

/// El punto más bajo del relieve en todo lo que ocupa, visto desde arriba, un triángulo. Mira los
/// vértices de la propia malla, así que no se equivoca: el suelo no baja de ahí.
fn lowest_over(t: [Vec3; 3]) -> f32 {
    let of = |p: Vec3| (p.xz() - LO) / SIZE * Vec2::new(NX as f32, NZ as f32);
    let (lo, hi) = (t.map(of).into_iter().fold(Vec2::MAX, Vec2::min).floor(), t.map(of).into_iter().fold(Vec2::MIN, Vec2::max).ceil());
    if lo.x < 0.0 || lo.y < 0.0 || hi.x > NX as f32 || hi.y > NZ as f32 {
        return f32::MIN;
    }
    (lo.y as usize..=hi.y as usize).flat_map(|j| (lo.x as usize..=hi.x as usize).map(move |i| LAND.height[j * (NX + 1) + i])).fold(f32::MAX, f32::min)
}

/// ¿Queda un triángulo enterrado del todo? Entonces no se ve ni da sombra que no dé ya el suelo.
pub fn buried(t: [Vec3; 3]) -> bool {
    let top = t[0].y.max(t[1].y).max(t[2].y);
    lowest_over(t) > top + 0.01
}

/// ¿Queda bajo el mar, que es opaco?
pub fn sunk(t: [Vec3; 3]) -> bool {
    t.iter().all(|p| p.y < -0.01)
}

pub fn ground() -> Geo {
    let mut g = Geo::new();
    let at = |u: f32, v: f32| LO + SIZE * Vec2::new(u, 1.0 - v);
    g.surface(NX, NZ, false, |u, v| { let p = at(u, v); Vec3::new(p.x, height(p), p.y) }, |_, _| Color::WHITE);
    g.weigh(|p, _| {
        let q = p.xz();
        // Sombra al pie de las paredes, de cerca y de lejos.
        let ring = |r: f32| (0..8).map(|k| (height(q + Vec2::from_angle(k as f32 * PI / 4.0) * r) - p.y).max(-0.4)).sum::<f32>() / 8.0;
        let shade = 0.6 * smooth(0.1, 1.5, ring(0.9)) + 0.4 * smooth(0.2, 2.6, ring(2.2));
        let sand = smooth(0.04, 0.3, lookup(&LAND.shore, q, 1.0)).max(smooth(1.0, 0.6, p.y)) * smooth(2.5, 1.5, p.y);
        Vec4::new(sand, ash(q), shade, 0.5 + 0.5 * wobble(q * 0.5, 77))
    });
    // En U, lo pisada que está la tierra junto al camino; en V, lo cerrada que es la espesura.
    g.map_uv(|p| Vec2::new(smooth(2.5, 1.0, clearance(p.xz()) + 0.5 * wobble(p.xz() * 0.9, 79)), grove(p.xz())));
    g.cull(|t| !sunk(t));
    g
}

/// Superficie del mar: fina alrededor de la isla y enorme hasta el horizonte.
pub fn sea() -> Geo {
    let mut g = Geo::new();
    // El centro de la malla cubre la rejilla del relieve; los bordes se estiran.
    let spread = |t: f32, lo: f32, size: f32| {
        let k = 0.06;
        if t < k { lo - 420.0 * (1.0 - t / k).powi(2) } else if t > 1.0 - k { lo + size + 420.0 * (1.0 - (1.0 - t) / k).powi(2) } else { lo + size * (t - k) / (1.0 - 2.0 * k) }
    };
    g.surface(340, 290, false, |u, v| Vec3::new(spread(u, LO.x, SIZE.x), 0.0, spread(1.0 - v, LO.y, SIZE.y)), |_, _| Color::WHITE);
    g.weigh(|p, _| {
        let q = p.xz();
        let h = height(q);
        // Al borde de la rejilla ya es mar abierto: el bajío se pierde antes de llegar.
        let rim = (q - LO).min(LO + SIZE - q).min_element();
        let depth = 1.0 - (1.0 - (-h / -SEABED).clamp(0.0, 1.0)) * smooth(0.0, 11.0, rim);
        // Cuánta tierra hay alrededor: ahí rompe la espuma, también al pie de los cortados.
        let land = |r: f32| (0..10).filter(|k| height(q + Vec2::from_angle(*k as f32 * TAU / 10.0) * r) > 0.0).count() as f32 / 10.0;
        let surf = if depth > 0.95 { 0.0 } else { (0.9 * land(0.7) + 0.7 * land(1.5) + 0.5 * land(2.6)).min(1.0) };
        // Arrecifes: manchas de coral en el bajío.
        let reef = smooth(0.02, 0.3, wobble(q * 1.2, 14) + 0.5 * wobble(q * 3.6, 15)) * smooth(0.14, 0.3, depth) * smooth(0.92, 0.6, depth);
        Vec4::new(depth, reef, surf, 1.0)
    });
    // Bajo la isla no hay mar que ver.
    g.cull(|t| !buried(t));
    g
}

/// Cintas de agua de los dos cauces: pozas, saltos, rápidos y desembocaduras.
pub fn waterfall() -> Geo {
    let mut g = Geo::new();
    for c in &WATERS.courses {
        ribbon(&mut g, c);
    }
    g
}

/// Eje de un cauce: punto, altura del agua, semiancho y lo recorrido.
fn axis(course: &[Bend], n: usize) -> Vec<(Vec2, f32, f32, f32)> {
    // Puntos seguidos a lo largo del eje, con curvas suaves.
    let at = |v: f32| {
        let x = v.clamp(0.0, 1.0) * (course.len() - 1) as f32;
        let i = (x as usize).min(course.len() - 2);
        let t = x - i as f32;
        let get = |k: isize| course[(i as isize + k).clamp(0, course.len() as isize - 1) as usize];
        let (a, b, c, d) = (get(-1).0, get(0), get(1), get(2).0);
        let p = b.0 + 0.5 * t * (c.0 - a + t * (2.0 * a - 5.0 * b.0 + 4.0 * c.0 - d + t * (3.0 * (b.0 - c.0) + d - a)));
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
    rows
}

fn ribbon(all: &mut Geo, course: &[Bend]) {
    let n = 190;
    let rows = axis(course, n);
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
            // Abombada en los saltos, como una cortina.
            let bulge = 0.05 + 0.28 * smooth(0.6, 2.0, steep(i));
            Vec3::new(q.x, y + bulge * (1.0 - x * x), q.y)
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
        // El agua sigue revuelta un trecho después de caer.
        let after = (0..14).map(|k| smooth(0.5, 1.6, steep(i.saturating_sub(k))) * (1.0 - k as f32 / 14.0)).fold(0.0, f32::max);
        let foam = after.max(0.85 * smooth(0.5, 0.1, rows[i].1));
        // En verde, lo cerca que está de la orilla: ahí hace espuma.
        let bank = ((p.xz() - rows[i].0).dot(side(i)) / (rows[i].2 + 0.35)).abs().min(1.0);
        Vec4::new(0.12 + 0.8 * foam, bank, 0.0, 1.0)
    });
    g.map_uv(|p| {
        let i = near(p);
        Vec2::new((p.xz() - rows[i].0).dot(side(i)), -rows[i].3)
    });
    all.append(&g, Transform::IDENTITY);
}

/// Dónde rompe cada cascada y lo ancha que cae.
pub fn splashes() -> Vec<(Vec3, f32)> {
    WATERS
        .courses
        .iter()
        .flat_map(|c| c.windows(2).filter(|w| w[0].1 - w[1].1 > 1.0))
        .map(|w| {
            let p = w[0].0.lerp(w[1].0, 0.66);
            (Vec3::new(p.x, w[1].1 + 0.1, p.y), w[1].2)
        })
        .collect()
}

/// Orilla de cada pasarela del río: por dónde se cruza con barriles (0) o con cajas (1).
pub fn raft(which: usize, t: f32) -> Vec3 {
    let at = RIVER as f32 + 0.5;
    let (c, d) = (isle(at), heading(at));
    let side = Vec3::new(d.z, 0.0, -d.x) * if which == 0 { 1.55 } else { -1.55 };
    let long = isle(RIVER as f32).distance(isle(RIVER as f32 + 1.0)) - 2.3;
    Vec3::new(c.x, river_level() + 0.32, c.z) + side + d * ((t - 0.5) * long)
}

/// Dónde asoma la cabeza del dragón y hacia dónde escupe: a la cuesta por la que se sube.
pub fn dragon_den() -> (Vec3, Vec3) {
    let p = isle(DRAGON as f32 + 0.75);
    let back = heading(DRAGON as f32 - 2.0);
    let at = p - outward(p) * 5.0;
    (Vec3::new(at.x, p.y - LIFT, at.z), (-back + outward(p) * 1.1).normalize())
}

/// Lava: cráter, reguero, lago de la gruta y fondo del barranco.
pub fn lava() -> Geo {
    let mut g = Geo::new();
    let disc = |g: &mut Geo, c: Vec3, r: f32| {
        g.lathe(c, &[(r, 0.0), (0.0, 0.0)], 40, Color::WHITE);
    };
    disc(&mut g, CRATER - Vec3::Y * 0.9, CRATER_R * 0.95);
    disc(&mut g, CAVE - Vec3::Y * 0.28, POOL_R + 0.35);
    let broken = isle(CLIFF as f32 + 0.5);
    disc(&mut g, broken.with_y(RAVINE + 0.35) + outward(broken) * 0.4, 3.1);
    let run = (CAVE.xz() - VOLCANO).normalize();
    let len = CAVE.xz().distance(VOLCANO) - POOL_R;
    g.surface(
        6,
        130,
        false,
        |u, v| {
            let z = CRATER_R - 1.2 + (len - CRATER_R + 1.2) * (1.0 - v);
            let (axis, half) = rill(z);
            let p = axis + run.perp() * (u * 2.0 - 1.0) * -half;
            Vec3::new(p.x, height(axis).max(height(p).min(height(axis) + 0.25)) + 0.2, p.y)
        },
        |_, _| Color::WHITE,
    );
    g
}

/// Reguero que baja del volcán a la gruta: por dónde pasa a `z` metros del cráter y su
/// semiancho. Al llegar abajo se estrecha y se mete entre las casillas 5 y 6, que son las que
/// quedan a cada lado del lago; en línea recta tapaba la 5.
fn rill(z: f32) -> (Vec2, f32) {
    let run = (CAVE.xz() - VOLCANO).normalize();
    let near = smooth(17.0, 25.5, z);
    let p = VOLCANO + run * z;
    (Vec2::new(p.x + (CAVE.x - p.x) * near, p.y), (0.72 + 0.14 * (z * 1.9).sin()) * (1.0 - near) + 0.46 * near)
}

/// ¿Se ve `to` desde `from` sin que el terreno se interponga?
pub fn visible(from: Vec3, to: Vec3) -> bool {
    (1..36).all(|i| {
        let p = to.lerp(from, i as f32 / 36.0);
        height(p.xz()) + 0.35 < p.y + 0.6 * f32::from(i < 4)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tiles() -> Vec<Vec3> {
        (0..=GOAL).map(|i| isle(i as f32)).collect()
    }

    #[test]
    fn tiles_are_evenly_spaced_and_do_not_overlap() {
        let all: Vec<Vec3> = tiles().into_iter().chain((1..=UNDER_LEN).map(|k| point(Place::Under(k)))).collect();
        for (i, a) in all.iter().enumerate() {
            for (j, b) in all.iter().enumerate().skip(i + 1) {
                let d = a.xz().distance(b.xz());
                assert!(d > 2.2, "{i}-{j}: {d}");
            }
        }
        for i in 0..GOAL {
            let d = all[i].distance(all[i + 1]);
            let normal = gap(i) == 1.0;
            // El río es lo más ancho que se cruza de una vez.
            assert!(if normal { (2.6..3.0).contains(&d) } else { (3.0..7.6).contains(&d) }, "{i}: {d}");
        }
    }

    /// Entre una vuelta y la siguiente queda sitio de sobra: el camino no se cruza consigo mismo.
    #[test]
    fn turns_never_touch() {
        let p: Vec<Vec3> = (0..=GOAL * 4).map(|i| isle(i as f32 / 4.0)).collect();
        for (i, a) in p.iter().enumerate() {
            for b in p.iter().skip(i + 14) {
                assert!(a.xz().distance(b.xz()) > 6.5, "{a} y {b}");
            }
        }
    }

    /// De la playa a la cumbre, siempre hacia arriba y sin escalones.
    #[test]
    fn path_climbs_gently_from_the_beach_to_the_summit() {
        let t = tiles();
        assert!((0.9..1.3).contains(&t[0].y));
        assert!((t[GOAL].y - SUMMIT - LIFT).abs() < 0.05);
        for i in 0..GOAL {
            let up = (t[i + 1].y - t[i].y) / t[i].xz().distance(t[i + 1].xz());
            assert!((0.0..0.09).contains(&up), "{i}: sube {up}");
        }
    }

    /// Una espiral, no unas eses: entra recta, da casi dos vueltas a la cumbre siempre hacia
    /// el mismo lado y cada vuelta queda por dentro de la anterior.
    #[test]
    fn route_is_a_spiral_around_the_summit() {
        let start = heading(0.0).dot(heading(3.0));
        assert!(start > 0.95, "la entrada no es recta: {start}");
        let turn = |a: Vec2, b: Vec2| a.perp_dot(b).atan2(a.dot(b));
        let p: Vec<Vec2> = (0..=GOAL * 4).map(|i| isle(i as f32 / 4.0).xz() - HUB).collect();
        let around: f32 = p.windows(2).map(|w| turn(w[0], w[1])).sum();
        assert!((1.75..2.2).contains(&(around / TAU)), "{} vueltas", around / TAU);
        // El rumbo solo se desvía al revés en la entrada y en los dos quiebros.
        let back: f32 = (4..GOAL).map(|i| turn(heading(i as f32).xz(), heading(i as f32 + 1.0).xz())).filter(|t| *t < 0.0).sum();
        assert!(back > -2.6, "demasiadas curvas al revés: {back}");
        for (a, b) in [(14, 59), (28, 65), (40, 71)] {
            assert!(p[a * 4].length() > p[b * 4].length() + 7.0, "{b} no queda por dentro de {a}");
        }
        // Primero el oeste, luego el norte y después el este.
        assert!(isle(14.0).x < -20.0 && isle(28.0).z < -20.0 && isle(40.0).x > 20.0);
    }

    /// Bajo las pasarelas hay agua, y las dos van de orilla a orilla sin tocarse.
    #[test]
    fn river_runs_under_both_rafts() {
        for which in 0..2 {
            for k in 0..=8 {
                let p = raft(which, 0.2 + 0.6 * k as f32 / 8.0);
                assert!(height(p.xz()) < river_level(), "{which}, {k}: {}", height(p.xz()));
            }
        }
        assert!(raft(0, 0.5).distance(raft(1, 0.5)) > 2.5);
        let g = waterfall();
        let folded = (0..g.vertex_count()).filter(|i| g.normal(*i).y < -0.05).count();
        // Al pie del salto la cinta se pliega un poco, bajo la espuma.
        assert!(folded * 50 < g.vertex_count(), "{folded} de {}", g.vertex_count());
        // Dos saltos por cauce, y los dos cauces acaban en el mar.
        assert!(splashes().len() >= 5, "{:?}", splashes());
        for c in &WATERS.courses {
            let end = c[c.len() - 1].0;
            assert!(height(end) < 0.0, "no llega al mar: {end} a {}", height(end));
        }
    }

    #[test]
    fn tiles_rest_on_the_ground_except_on_bridges() {
        for i in 0..=GOAL {
            let p = isle(i as f32);
            let bridge = BRIDGES.iter().any(|(a, b)| i as f32 > *a - 0.6 && (i as f32) < *b + 0.6) || (i as f32 - STREAM).abs() < 0.6;
            // En el centro y en las cuatro esquinas: ni enterrada, ni bajo el agua, ni en el aire.
            for c in [Vec2::ZERO, Vec2::ONE, Vec2::NEG_ONE, Vec2::new(1.0, -1.0), Vec2::new(-1.0, 1.0)] {
                let h = height(p.xz() + c * 0.8);
                assert!(h < p.y + 0.03, "{i} enterrada: {h} > {}", p.y);
                assert!(bridge || p.y - h < 0.8, "{i} flota {}", p.y - h);
            }
            assert!(p.y > 1.0, "{i} se moja");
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
    }

    #[test]
    fn terrain_faces_up() {
        let g = ground();
        assert!((0..g.vertex_count()).all(|i| g.normal(i).y > 0.0));
    }

    /// Mapa del relieve en una imagen, para retocarlo: `RELIEF=mapa.ppm cargo test relief -- --ignored`.
    #[test]
    #[ignore = "solo dibuja"]
    fn relief() {
        let Ok(path) = std::env::var("RELIEF") else { return };
        let (w, h) = (1080usize, 940usize);
        let spots: Vec<Vec2> = tiles().iter().map(|t| t.xz()).collect();
        let mut out = format!("P6 {w} {h} 255\n").into_bytes();
        for j in 0..h {
            for i in 0..w {
                let p = LO + Vec2::new(i as f32, j as f32) * 0.1;
                let (y, s) = (height(p), slope(p));
                let light = (0.75 - 0.35 * s.x.clamp(-1.0, 1.0) - 0.25 * s.y.clamp(-1.0, 1.0)).clamp(0.15, 1.3);
                let c = if off_stream(p) < 0.0 && y > -0.1 { Vec3::new(0.3, 0.6, 1.0) } else if y < 0.0 { Vec3::new(0.2, 0.75, 0.8) * (1.0 + y / 4.0) } else if s.length() > 1.2 { Vec3::new(0.6, 0.5, 0.4) * light } else { Vec3::new(0.3 + y / 25.0, 0.5 + y / 40.0, 0.25) * light };
                let on = spots.iter().any(|t| (p - *t).abs().max_element() < 0.9);
                let c = if on { Vec3::ONE } else { c };
                out.extend(c.to_array().map(|v| (v.clamp(0.0, 1.0) * 255.0) as u8));
            }
        }
        std::fs::write(path, out).unwrap();
    }
}
