//! El mapa de Gira mundial: 75 casillas en anillos por continente, unidos por puentes sobre el
//! mar, con sus doce países, tres aeropuertos y tres puertos. Aquí están el grafo, el relieve
//! y los monumentos.

use std::f32::consts::{PI, TAU};
use std::sync::OnceLock;

use bevy::prelude::*;

use crate::geo::*;
use crate::minigames::decor::*;
use crate::props;
use crate::textures::Tex;

pub const COUNTRIES: usize = 12;

/// Categorías de recuerdos.
pub const TOPICS: [&str; 3] = ["Compras", "Turismo", "Degustación"];

pub struct Country {
    pub name: &'static str,
    /// Un recuerdo por categoría.
    pub souvenirs: [&'static str; 3],
    pub icon: &'static str,
    pub color: Color,
}

const fn country(name: &'static str, souvenirs: [&'static str; 3], icon: &'static str, color: Color) -> Country {
    Country { name, souvenirs, icon, color }
}

pub const WORLD: [Country; COUNTRIES] = [
    country("Alemania", ["Juego de té", "Castillo de Neuschwanstein", "Salchichas"], "🏰", hex(0x4a5a8a)),
    country("Australia", ["Ópalo", "Abrazar un koala", "Pastel de carne"], "🐨", hex(0xc8632a)),
    country("Brasil", ["Granos de café", "Partido de fútbol", "Churrasco"], "⚽", hex(0x1f9a4a)),
    country("Canadá", ["Sirope de arce", "Montaña Whistler", "Salmón"], "🍁", hex(0xd6303a)),
    country("Egipto", ["Perfume", "Pirámides", "Pichón asado"], "🐫", hex(0xc99a2e)),
    country("Estados Unidos", ["Botas vaqueras", "Partido de béisbol", "Hamburguesa"], "⚾", hex(0x2f62c0)),
    country("India", ["Incienso", "Taj Mahal", "Curry"], "🕌", hex(0xe0782a)),
    country("Japón", ["Abanico", "Monte Fuji", "Sushi"], "🗻", hex(0xe05a8a)),
    country("Madagascar", ["Piedras preciosas", "Safari", "Ravitoto"], "🌳", hex(0x3a8a5a)),
    country("Marruecos", ["Babuchas", "Travesía del Sáhara", "Cuscús"], "🏜️", hex(0xb0522a)),
    country("México", ["Sombrero", "Mariachis", "Taco"], "🌮", hex(0x0f8a6a)),
    country("Singapur", ["Bolso", "Isla de Sentosa", "Arroz con pollo"], "🌴", hex(0x8a4ac0)),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Place {
    /// Da una carta de transporte.
    Start,
    Country(usize),
    Shop,
    Airport(&'static str),
    Port(&'static str),
    Versus,
    Job,
    Train,
    Surprise,
}

impl Place {
    pub fn label(self) -> &'static str {
        match self {
            Place::Start => "Salida",
            Place::Country(c) => WORLD[c].name,
            Place::Shop => "Tienda",
            Place::Airport(n) | Place::Port(n) => n,
            Place::Versus => "1 contra todos",
            Place::Job => "Trabajillo",
            Place::Train => "Tren",
            Place::Surprise => "Sorpresa",
        }
    }

    pub fn color(self) -> Color {
        match self {
            Place::Start => hex(0xff5f9e),
            Place::Country(c) => WORLD[c].color,
            Place::Shop => hex(0x18a08a),
            Place::Airport(_) => hex(0x2f86e8),
            Place::Port(_) => hex(0x1a4f9a),
            Place::Versus => hex(0xd6249a),
            Place::Job => hex(0xf0a81a),
            Place::Train => hex(0x8a5a34),
            Place::Surprise => hex(0x7a4ce0),
        }
    }
}

pub struct Node {
    pub at: Vec2,
    pub place: Place,
    pub next: Vec<usize>,
    pub region: usize,
}

#[cfg(test)]
const REGIONS: [&str; 7] = ["América del Norte", "América del Sur", "Europa", "África", "Asia", "Oceanía", "el mar"];

/// Anillos: centro, radios y número de casillas. La primera está al este y siguen hacia el sur.
const RINGS: [(Vec2, Vec2, usize); 6] = [
    (Vec2::new(-21.0, -7.0), Vec2::new(5.4, 3.8), 11),
    (Vec2::new(-14.5, 7.6), Vec2::new(2.8, 3.8), 8),
    (Vec2::new(0.5, -8.4), Vec2::new(3.9, 2.8), 8),
    (Vec2::new(2.5, 4.4), Vec2::new(4.2, 4.6), 11),
    (Vec2::new(17.5, -6.4), Vec2::new(6.6, 4.0), 13),
    (Vec2::new(25.0, 9.2), Vec2::new(3.9, 2.9), 8),
];

/// Casillas con sitio fijo: anillo, posición y qué hay.
const FIXED: [(usize, usize, Place); 18] = [
    (0, 1, Place::Country(5)),
    (0, 4, Place::Country(10)),
    (0, 6, Place::Airport("Oeste de EE. UU.")),
    (0, 8, Place::Country(3)),
    (1, 7, Place::Country(2)),
    (2, 2, Place::Start),
    (2, 3, Place::Country(0)),
    (2, 7, Place::Airport("Finlandia")),
    (3, 1, Place::Country(8)),
    (3, 3, Place::Port("Sudáfrica")),
    (3, 7, Place::Country(9)),
    (3, 10, Place::Country(4)),
    (4, 1, Place::Airport("Hong Kong")),
    (4, 2, Place::Country(11)),
    (4, 4, Place::Country(6)),
    (4, 12, Place::Country(7)),
    (5, 1, Place::Port("Nueva Zelanda")),
    (5, 3, Place::Country(1)),
];

/// Puentes entre continentes: de (anillo, casilla) a (anillo, casilla) con tantas casillas.
const LINKS: [((usize, usize), (usize, usize), usize); 8] = [
    ((0, 0), (2, 4), 3),
    ((0, 3), (1, 6), 1),
    ((1, 0), (3, 6), 2),
    ((2, 2), (3, 8), 1),
    ((2, 0), (4, 7), 1),
    ((3, 10), (4, 5), 2),
    ((4, 2), (5, 6), 2),
    ((3, 1), (5, 4), 4),
];

pub fn map() -> &'static [Node] {
    static MAP: OnceLock<Vec<Node>> = OnceLock::new();
    MAP.get_or_init(|| {
        let mut v: Vec<Node> = vec![];
        let first: Vec<usize> = RINGS.iter().scan(0, |a, r| { let i = *a; *a += r.2; Some(i) }).collect();
        // Lo que no tiene sitio fijo se reparte siempre en este orden, así no se amontona.
        let filler = [Place::Surprise, Place::Job, Place::Train, Place::Surprise, Place::Shop, Place::Job, Place::Versus];
        let mut fill = filler.iter().cycle().copied();
        for (r, (c, size, n)) in RINGS.iter().enumerate() {
            for i in 0..*n {
                let at = *c + Vec2::from_angle(i as f32 / *n as f32 * TAU) * *size;
                let fixed = FIXED.iter().find(|f| (f.0, f.1) == (r, i)).map(|f| f.2);
                let ring = |k: usize| first[r] + k % n;
                v.push(Node { at, place: fixed.unwrap_or_else(|| fill.next().unwrap_or(Place::Job)), next: vec![ring(i + 1), ring(i + n - 1)], region: r });
            }
        }
        for ((ra, a), (rb, b), k) in LINKS {
            let (a, b) = (first[ra] + a, first[rb] + b);
            let mut last = a;
            for j in 0..k {
                let t = (j + 1) as f32 / (k + 1) as f32;
                let line = v[b].at - v[a].at;
                let bow = Vec2::new(-line.y, line.x) * 0.1 * (t * PI).sin();
                // El canal de Panamá es, cómo no, un puerto.
                let place = if (ra, rb) == (0, 1) { Place::Port("Panamá") } else { fill.next().unwrap_or(Place::Job) };
                let at = v[a].at.lerp(v[b].at, t) + bow;
                let id = v.len();
                v.push(Node { at, place, next: vec![last], region: 6 });
                v[last].next.push(id);
                last = id;
            }
            v[last].next.push(b);
            v[b].next.push(last);
        }
        v
    })
}

/// Casilla de cada país.
pub fn country_node(c: usize) -> usize {
    map().iter().position(|n| n.place == Place::Country(c)).unwrap_or(0)
}

/// Los otros aeropuertos (o puertos) a los que se puede ir desde uno.
pub fn sisters(node: usize) -> Vec<usize> {
    let same = |a: Place, b: Place| matches!((a, b), (Place::Airport(_), Place::Airport(_)) | (Place::Port(_), Place::Port(_)));
    (0..map().len()).filter(|i| *i != node && same(map()[*i].place, map()[node].place)).collect()
}

pub fn airports() -> Vec<usize> {
    (0..map().len()).filter(|i| matches!(map()[*i].place, Place::Airport(_))).collect()
}

/// Por dónde se puede seguir viniendo de `prev`: nunca se da media vuelta a mitad de camino.
pub fn exits(node: usize, prev: Option<usize>) -> Vec<usize> {
    let v: Vec<usize> = map()[node].next.iter().copied().filter(|n| Some(*n) != prev).collect();
    if v.is_empty() { map()[node].next.clone() } else { v }
}

/// Casillas de distancia de todas a `goal`.
pub fn distances(goal: usize) -> Vec<usize> {
    let mut d = vec![usize::MAX; map().len()];
    d[goal] = 0;
    let mut queue = std::collections::VecDeque::from([goal]);
    while let Some(i) = queue.pop_front() {
        for j in &map()[i].next {
            if d[*j] == usize::MAX {
                d[*j] = d[i] + 1;
                queue.push_back(*j);
            }
        }
    }
    d
}

/// Distancias desde `to`, sin poder volver a pasar por `from`: lo que se gana yendo por ahí.
pub fn beyond(from: usize, to: usize) -> Vec<usize> {
    let mut d = vec![usize::MAX; map().len()];
    d[to] = 1;
    let mut queue = std::collections::VecDeque::from([to]);
    while let Some(i) = queue.pop_front() {
        for j in map()[i].next.iter().filter(|j| **j != from) {
            if d[*j] == usize::MAX {
                d[*j] = d[i] + 1;
                queue.push_back(*j);
            }
        }
    }
    d
}

/// Todos los caminos de exactamente `steps` casillas, sin medias vueltas.
pub fn walks(from: usize, prev: Option<usize>, steps: usize) -> Vec<Vec<usize>> {
    let mut all: Vec<Vec<usize>> = vec![vec![]];
    for _ in 0..steps {
        all = all
            .into_iter()
            .flat_map(|p| {
                let now = p.last().copied().unwrap_or(from);
                let before = if p.len() > 1 { Some(p[p.len() - 2]) } else if p.len() == 1 { Some(from) } else { prev };
                exits(now, before).into_iter().map(move |n| p.iter().copied().chain([n]).collect::<Vec<_>>())
            })
            .collect();
    }
    all
}

// ---------------------------------------------------------------- Relieve

/// Tierra firme: óvalos (centro y radios) que, unidos y con la costa mordida, hacen de mapa.
const LAND: [[f32; 4]; 25] = [
    [-21.0, -7.4, 7.3, 5.4], [-27.6, -11.2, 4.2, 2.6], [-17.6, -1.6, 2.4, 2.4], [-10.4, -14.0, 3.0, 2.3], [-16.4, 1.6, 1.3, 2.7],
    [-14.4, 7.2, 4.3, 5.2], [-15.0, 12.9, 1.8, 3.0],
    [0.5, -8.4, 5.4, 4.1], [2.6, -13.0, 2.6, 2.7], [-6.2, -10.6, 1.2, 1.5], [-3.2, -5.8, 2.0, 1.3],
    [2.4, 3.6, 6.0, 5.0], [3.2, 8.4, 3.9, 3.6], [8.7, 10.9, 1.7, 2.3],
    [17.5, -7.0, 8.7, 5.8], [15.4, -12.4, 9.8, 2.7], [13.6, -1.4, 2.0, 2.7], [20.8, -1.5, 2.2, 2.2], [27.6, -9.0, 1.3, 2.7], [9.0, -4.4, 2.8, 2.0], [20.4, 4.6, 1.7, 0.8],
    [25.0, 9.2, 5.3, 4.2], [32.0, 12.8, 1.1, 2.0], [-29.5, 3.6, 0.9, 0.7], [-4.8, 14.0, 0.9, 0.7],
];

/// Cuánto se adentra un punto en tierra: positivo dentro, negativo en el mar.
pub fn shore(p: Vec2) -> f32 {
    let wave = 0.3 * (p.x * 1.3 + p.y * 0.7).sin() + 0.24 * (p.x * 0.6 - p.y * 1.9).sin() + 0.14 * (p.x * 3.1 + p.y * 2.3).sin();
    LAND.iter()
        .map(|[x, z, rx, rz]| {
            let q = (p - Vec2::new(*x, *z)) / Vec2::new(*rx, *rz);
            (1.0 - q.length()) * rx.min(*rz)
        })
        .fold(f32::MIN, f32::max)
        + wave * 0.55
}

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Lo lejos que queda la casilla más cercana.
fn clear(p: Vec2) -> f32 {
    map().iter().map(|n| n.at.distance(p)).fold(f32::MAX, f32::min)
}

/// Altura del suelo; el mar está a cero.
pub fn height(p: Vec2) -> f32 {
    let s = shore(p);
    if s <= 0.0 {
        return (s * 0.55).max(-1.2);
    }
    let hills = 0.5 + 0.5 * ((p.x * 0.9).sin() * (p.y * 1.1).cos()) + 0.25 * (p.x * 2.3 + p.y * 1.7).sin();
    0.42 * smooth(0.0, 0.7, s) + hills.max(0.0) * 0.75 * smooth(1.2, 2.6, clear(p)) * smooth(0.4, 1.8, s)
}

/// Altura a la que se pisa una casilla, sobre tierra o sobre su pontón.
pub fn floor(node: usize) -> Vec3 {
    let p = map()[node].at;
    Vec3::new(p.x, height(p).max(0.2) + 0.13, p.y)
}

fn ground_color(p: Vec2, h: f32, s: f32) -> Color {
    let sand = hex(0xf2dca4);
    let base = if p.y < -12.0 {
        hex(0xf4f8fc)
    } else if (-3.0..9.0).contains(&p.x) && (-1.6..4.4).contains(&p.y) {
        hex(0xf0c878)
    } else if p.x > 20.0 && p.y > 5.0 {
        hex(0xe2a45a)
    } else if p.x < -10.0 && p.y > 1.0 {
        hex(0x46a03e)
    } else {
        hex(0x79bd4c)
    };
    let north = mix(base, hex(0xf4f8fc), smooth(-10.4, -12.2, p.y));
    let high = mix(north, darken(north, 0.12), smooth(0.7, 1.2, h));
    mix(sand, high, smooth(0.35, 0.8, s))
}

/// Los continentes, en una sola malla.
pub fn land() -> Geo {
    let mut g = Geo::new();
    let (half, cells) = (Vec2::new(37.0, 20.0), (230, 126));
    let at = |u: f32, v: f32| Vec2::new((u * 2.0 - 1.0) * half.x, (1.0 - v * 2.0) * half.y);
    // Con grano fino manda el color de cada región: desierto, selva, nieve…
    g.tex(Tex::Sand).surface(cells.0, cells.1, false, |u, v| {
        let p = at(u, v);
        Vec3::new(p.x, height(p), p.y)
    }, |q, _| {
        let p = Vec2::new(q.x, q.z);
        ground_color(p, q.y, shore(p))
    });
    g
}

/// Árboles, nieve, barcos y pontones: todo lo que no se mueve.
pub fn dressing() -> Geo {
    let mut g = Geo::new();
    let mut k = 0;
    let mut placed = 0;
    while placed < 190 && k < 4000 {
        k += 1;
        let p = Vec2::new(dice(k * 3) * 72.0 - 36.0, dice(k * 3 + 1) * 36.0 - 18.0);
        let s = shore(p);
        if s < 0.7 || clear(p) < 1.35 || (0..COUNTRIES).any(|c| monument_at(c).distance(p) < 1.7) {
            continue;
        }
        placed += 1;
        let at = put(p.x, height(p) - 0.04, p.y, k as f32, 0.3 + 0.16 * dice(k + 9));
        let desert = (-3.0..9.0).contains(&p.x) && (-1.6..4.4).contains(&p.y);
        let hot = p.y > -1.0;
        let piece = if p.y < -9.5 || (p.x < -15.0 && p.y < -7.5) {
            props::pine(if p.y < -12.0 { hex(0xcfe4ea) } else { hex(0x2f8a4a) }, k as f32)
        } else if desert || (p.x > 20.0 && p.y > 5.0) {
            if k.is_multiple_of(3) { cactus(k as f32) } else { props::rock(hex(0xd8a060), k as f32) }
        } else if hot && k.is_multiple_of(2) {
            props::palm(0.4)
        } else {
            props::tree(if hot { hex(0x3a9a3c) } else { hex(0x5cb548) }, k as f32)
        };
        g.append(&piece, at);
    }
    // Montañas: Rocosas, Andes, Alpes, Himalaya.
    for (x, z, s) in [(-24.6f32, -6.4f32, 1.3f32), (-23.4, -8.0, 1.0), (-15.4, 8.6, 1.0), (-15.0, 6.6, 0.8), (0.8, -8.8, 0.9), (16.2, -6.8, 1.5), (18.4, -7.4, 1.8), (20.0, -6.2, 1.2), (25.0, 9.6, 0.8)] {
        mountain(&mut g, Vec3::new(x, height(Vec2::new(x, z)) - 0.1, z), s, hex(0x9a8a7c), 0.62);
    }
    for n in map().iter().filter(|n| shore(n.at) < 0.35) {
        g.tex(Tex::Wood).cylinder(Vec3::new(n.at.x, -0.5, n.at.y), 1.02, 0.68, 0.08, hex(0xb98350));
        for j in 0..4 {
            let a = j as f32 * PI / 2.0 + 0.8;
            g.tex(Tex::Plain).sphere(Vec3::new(n.at.x + a.cos() * 1.02, 0.05, n.at.y + a.sin() * 1.02), 0.17, if j % 2 == 0 { hex(0xe5404a) } else { Color::WHITE });
        }
    }
    for (x, z, yaw) in [(-8.5f32, -3.6f32, 0.4f32), (-24.5, 10.0, 2.0), (12.6, 11.6, 1.0), (31.0, 1.0, 2.6), (-5.0, 10.0, 0.0), (11.0, 3.6, 1.9)] {
        g.append(&ship(), put(x, 0.0, z, yaw, 0.7));
    }
    for (x, z) in [(-33.0f32, -14.5f32), (33.6, -14.0), (-3.6, -16.4), (28.0, -16.0)] {
        g.append(&iceberg((x + 50.0) as usize), put(x, -0.2, z, x, 0.5));
    }
    g
}

/// Línea de puntos entre casillas vecinas.
pub fn trail() -> Geo {
    let mut g = Geo::new();
    for (i, n) in map().iter().enumerate() {
        for j in n.next.iter().filter(|j| **j > i) {
            let (a, b) = (floor(i), floor(*j));
            for k in 1..6 {
                let t = k as f32 / 6.0;
                let p = a.lerp(b, t);
                if p.distance(a) < 0.95 || p.distance(b) < 0.95 {
                    continue;
                }
                let y = height(Vec2::new(p.x, p.z)).max(0.0) + 0.09;
                g.tex(Tex::Plain).ellipsoid_res(Vec3::new(p.x, y, p.z), Vec3::new(0.14, 0.07, 0.14), Color::WHITE, 10, 6);
            }
        }
    }
    g
}

fn mountain(g: &mut Geo, at: Vec3, s: f32, c: Color, snow: f32) {
    g.tex(Tex::Rock).surface(18, 8, true, |u, v| {
        let a = -u * TAU;
        let r = (1.0 - v).powf(0.85) * (1.0 + 0.16 * (a * 5.0).sin() * (1.0 - v));
        at + Vec3::new(a.cos() * r, v * 1.5, a.sin() * r) * s
    }, |p, _| if (p.y - at.y) / (1.5 * s) > snow { hex(0xfbfdff) } else { c });
}

// ---------------------------------------------------------------- Monumentos

/// Dónde está el monumento de un país: dentro de su anillo, junto a la casilla.
pub fn monument_at(c: usize) -> Vec2 {
    // Los que tienen isla o punta propias se salen del anillo.
    match c {
        7 => return Vec2::new(27.3, -9.0),
        8 => return Vec2::new(8.7, 11.1),
        _ => {}
    }
    let n = &map()[country_node(c)];
    let to = RINGS[n.region].0 - n.at;
    n.at + to.normalize_or_zero() * (to.length() * 0.62).min(1.95)
}

pub fn monument(c: usize) -> Geo {
    let mut g = Geo::new();
    let v = Vec3::new;
    match c {
        0 => {
            // Castillo de torres blancas y tejados azules.
            let (wall, roof) = (hex(0xf5f0e6), hex(0x4a6aa8));
            mountain(&mut g, v(0.0, -0.15, 0.0), 0.9, hex(0x6a9a52), 2.0);
            g.tex(Tex::Masonry).rounded_box(v(0.0, 0.85, 0.0), v(0.5, 0.5, 0.3), 0.03, wall);
            g.prism(&[Vec2::new(-0.56, 0.0), Vec2::new(0.56, 0.0), Vec2::new(0.0, 0.42)], 0.32, Transform::from_xyz(0.0, 1.34, 0.0), roof);
            for (x, z, h) in [(-0.55f32, 0.2f32, 1.5f32), (0.55, 0.2, 1.3), (0.38, -0.3, 1.9), (-0.3, -0.3, 1.1)] {
                g.tex(Tex::Masonry).cylinder(v(x, 0.4, z), 0.15, h, 0.02, wall);
                g.tex(Tex::Tiles).cone(v(x, 0.4 + h, z), 0.21, 0.5, roof);
            }
        }
        1 => {
            // Gran roca roja y un koala abrazado a su eucalipto.
            g.tex(Tex::Rock).ellipsoid(v(-0.25, 0.1, -0.3), v(1.15, 0.62, 0.6), hex(0xc8562a));
            g.append(&props::tree(hex(0x7fae6a), 3.0), put(0.75, 0.0, 0.3, 0.0, 0.55));
            koala(&mut g, v(0.42, 0.0, 0.62));
        }
        2 => {
            // Estadio con su césped y una portería.
            g.tex(Tex::Concrete).torus(v(0.0, 0.32, 0.0), 0.92, 0.3, hex(0xf3efe6));
            g.tex(Tex::Plain).torus(v(0.0, 0.62, 0.0), 1.0, 0.09, hex(0x2f9a4a));
            g.tex(Tex::Grass).cylinder(Vec3::ZERO, 0.75, 0.2, 0.01, hex(0x4fc05a));
            g.tex(Tex::Metal);
            g.tube(&[v(-0.3, 0.2, -0.3), v(-0.3, 0.62, -0.3), v(0.3, 0.62, -0.3), v(0.3, 0.2, -0.3)], 0.03, Color::WHITE);
            g.tex(Tex::Plain).sphere(v(0.12, 0.33, 0.22), 0.12, Color::WHITE);
            g.sphere(v(0.15, 0.36, 0.3), 0.05, hex(0x2a2a30));
        }
        3 => {
            mountain(&mut g, v(-0.2, 0.0, -0.2), 1.15, hex(0x7f8a96), 0.5);
            mountain(&mut g, v(0.75, 0.0, 0.1), 0.7, hex(0x8a94a0), 0.55);
            g.append(&props::pine(hex(0x2f8a4a), 1.0), put(-0.85, 0.0, 0.7, 0.0, 0.4));
            g.append(&props::pine(hex(0x36944e), 2.0), put(0.3, 0.0, 0.9, 0.0, 0.34));
            // Telesilla.
            g.tex(Tex::Metal).tube(&[v(-0.9, 0.7, 0.5), v(0.1, 1.5, 0.25)], 0.02, hex(0x3a3f4a));
            g.tex(Tex::Plain).rounded_box(v(-0.45, 0.93, 0.4), v(0.12, 0.1, 0.08), 0.03, hex(0xe5303a));
        }
        4 => {
            for (x, z, s) in [(-0.35f32, -0.2f32, 1.0f32), (0.7, 0.25, 0.62), (-0.95, 0.55, 0.42)] {
                pyramid(&mut g, v(x, 0.0, z), s, 9, hex(0xe8bf68));
            }
            g.append(&props::palm(0.3), put(0.3, 0.0, 0.95, 0.0, 0.26));
        }
        5 => {
            // Estadio de béisbol: rombo, bases y un bate con su pelota.
            g.tex(Tex::Grass).cylinder(Vec3::ZERO, 1.05, 0.1, 0.02, hex(0x55b84e));
            g.tex(Tex::Sand).block_q(v(0.0, 0.11, 0.1), Quat::from_rotation_y(PI / 4.0), v(0.5, 0.02, 0.5), hex(0xd9955a));
            g.tex(Tex::Concrete);
            for k in 0..7 {
                let a = PI + 0.35 + k as f32 / 6.0 * (PI - 0.7);
                g.rounded_box_q(v(a.cos() * 1.05, 0.28, a.sin() * 1.05), Quat::from_rotation_y(-a), v(0.14, 0.3, 0.24), 0.03, if k % 2 == 0 { hex(0x2f62c0) } else { hex(0xe8ecf4) });
            }
            g.tex(Tex::Wood).capsule(v(0.35, 0.2, 0.4), v(0.75, 1.15, 0.2), 0.05, 0.12, hex(0xd59a5e));
            g.tex(Tex::Plain).sphere(v(0.15, 0.3, 0.55), 0.15, Color::WHITE);
        }
        6 => {
            // Mausoleo de mármol con cúpula y minaretes.
            let w = hex(0xfdf8f0);
            g.tex(Tex::Masonry).rounded_box(v(0.0, 0.1, 0.0), v(0.95, 0.1, 0.75), 0.02, w);
            g.rounded_box(v(0.0, 0.52, 0.0), v(0.5, 0.36, 0.42), 0.04, w);
            g.tex(Tex::Plain).lathe(v(0.0, 0.88, 0.0), &[(0.26, 0.0), (0.26, 0.1), (0.36, 0.26), (0.32, 0.46), (0.14, 0.66), (0.03, 0.82), (0.0, 0.9)], 24, w);
            g.rounded_box(v(0.0, 0.44, 0.42), v(0.16, 0.24, 0.02), 0.02, hex(0x8a6a5a));
            for (x, z) in [(-0.82f32, 0.6f32), (0.82, 0.6), (-0.82, -0.6), (0.82, -0.6)] {
                g.tex(Tex::Plain).cylinder(v(x, 0.1, z), 0.07, 1.15, 0.02, w);
                g.sphere(v(x, 1.3, z), 0.09, w);
            }
        }
        7 => {
            mountain(&mut g, v(0.0, 0.0, -0.5), 1.25, hex(0x5f7fae), 0.56);
            // Puerta roja.
            let red = hex(0xd8382a);
            g.tex(Tex::Wood);
            for x in [-0.36f32, 0.36] {
                g.cylinder(v(x, 0.0, 0.85), 0.06, 0.86, 0.01, red);
            }
            g.block(v(0.0, 0.68, 0.85), v(0.44, 0.04, 0.045), red);
            g.block(v(0.0, 0.9, 0.85), v(0.56, 0.055, 0.07), darken(red, 0.15));
        }
        8 => {
            for (x, z, s) in [(-0.2f32, -0.5f32, 1.0f32), (0.3, 0.6, 0.8)] {
                baobab(&mut g, v(x, 0.0, z), s);
            }
        }
        9 => {
            // Arco de adobe entre dunas y un camello.
            let c = hex(0xd98a52);
            g.tex(Tex::Sand).ellipsoid(v(-0.7, 0.0, -0.3), v(0.9, 0.4, 0.6), hex(0xf0c070));
            g.ellipsoid(v(0.75, 0.0, -0.45), v(0.8, 0.32, 0.5), hex(0xeab862));
            g.tex(Tex::Masonry);
            for x in [-0.48f32, 0.48] {
                g.rounded_box(v(x, 0.5, 0.0), v(0.2, 0.5, 0.2), 0.03, c);
            }
            g.rounded_box(v(0.0, 1.08, 0.0), v(0.7, 0.16, 0.22), 0.03, c);
            for k in 0..5 {
                g.block(v(-0.56 + k as f32 * 0.28, 1.3, 0.0), v(0.08, 0.08, 0.2), lighten(c, 0.1));
            }
            camel(&mut g, v(0.1, 0.0, 0.75));
        }
        10 => {
            for k in 0..5 {
                let s = 0.95 - k as f32 * 0.17;
                g.tex(Tex::Masonry).rounded_box(v(0.0, 0.12 + k as f32 * 0.24, -0.1), v(s, 0.12, s * 0.9), 0.02, if k % 2 == 0 { hex(0xe2c89a) } else { hex(0xd4b482) });
            }
            g.block(v(0.0, 1.36, -0.1), v(0.2, 0.18, 0.18), hex(0xc99a68));
            g.block_q(v(0.0, 0.5, 0.75), Quat::from_rotation_x(-0.86), v(0.17, 0.03, 0.74), hex(0xf0dcb4));
            g.append(&cactus(2.0), put(1.0, 0.0, 0.75, 0.0, 0.34));
            sombrero(&mut g, v(-0.9, 0.02, 0.85));
        }
        _ => {
            // Tres torres con un barco encima y árboles gigantes de luces.
            g.tex(Tex::Concrete);
            for x in [-0.5f32, 0.0, 0.5] {
                g.rounded_box(v(x, 0.6, -0.25), v(0.14, 0.6, 0.2), 0.04, hex(0xdfe8f2));
            }
            g.tex(Tex::Plain).ellipsoid(v(0.0, 1.28, -0.25), v(0.86, 0.1, 0.24), hex(0x5a8ab0));
            for (x, h, c) in [(-0.7f32, 0.8f32, hex(0xc04ac0)), (0.75, 0.95, hex(0x4a9a4a)), (0.1, 0.6, hex(0xe05a8a))] {
                g.tex(Tex::Bark).cylinder(v(x, 0.0, 0.55), 0.06, h, 0.01, c);
                g.tex(Tex::Leaf).lathe(v(x, h - 0.1, 0.55), &[(0.06, 0.0), (0.14, 0.12), (0.4, 0.26), (0.36, 0.3), (0.0, 0.22)], 14, c);
            }
        }
    }
    g
}

fn pyramid(g: &mut Geo, at: Vec3, s: f32, steps: usize, c: Color) {
    for k in 0..steps {
        let t = k as f32 / steps as f32;
        let half = (1.0 - t) * 0.72 * s;
        let h = s / steps as f32 * 0.55;
        g.tex(Tex::Masonry).block(at + Vec3::Y * (t * 1.1 * s + h), Vec3::new(half, h, half), mix(c, darken(c, 0.12), dice(k + 3)));
    }
}

fn koala(g: &mut Geo, at: Vec3) {
    let c = hex(0x9aa0aa);
    g.tex(Tex::Cloth).ellipsoid(at + Vec3::Y * 0.24, Vec3::new(0.2, 0.25, 0.17), c);
    g.ellipsoid(at + Vec3::new(0.0, 0.6, 0.04), Vec3::new(0.21, 0.19, 0.18), c);
    for s in [-1.0f32, 1.0] {
        g.ellipsoid(at + Vec3::new(s * 0.21, 0.72, 0.0), Vec3::new(0.12, 0.12, 0.05), lighten(c, 0.25));
        g.tex(Tex::Plain).sphere(at + Vec3::new(s * 0.08, 0.63, 0.2), 0.026, hex(0x20202a));
        g.tex(Tex::Cloth).capsule(at + Vec3::new(s * 0.17, 0.36, 0.05), at + Vec3::new(s * 0.26, 0.2, 0.14), 0.06, 0.05, c);
    }
    g.tex(Tex::Plain).ellipsoid(at + Vec3::new(0.0, 0.57, 0.22), Vec3::new(0.045, 0.065, 0.03), hex(0x2a2630));
}

fn baobab(g: &mut Geo, at: Vec3, s: f32) {
    let bark = hex(0xb58a68);
    g.tex(Tex::Bark).lathe(at, &[(0.3 * s, 0.0), (0.24 * s, 0.2 * s), (0.22 * s, 0.9 * s), (0.14 * s, 1.2 * s), (0.0, 1.22 * s)], 16, bark);
    for k in 0..7 {
        let a = k as f32 / 7.0 * TAU;
        let tip = at + Vec3::new(a.cos() * 0.5, 1.45 + 0.1 * (k % 2) as f32, a.sin() * 0.5) * s;
        g.tex(Tex::Bark).capsule(at + Vec3::Y * 1.12 * s, tip, 0.06 * s, 0.03 * s, bark);
        g.tex(Tex::Leaf).ellipsoid(tip + Vec3::Y * 0.05 * s, Vec3::new(0.24, 0.12, 0.24) * s, hex(0x4f9a3f));
    }
}

fn camel(g: &mut Geo, at: Vec3) {
    let c = hex(0xc99a5a);
    g.tex(Tex::Cloth).ellipsoid(at + Vec3::Y * 0.42, Vec3::new(0.32, 0.15, 0.14), c);
    for x in [-0.12f32, 0.14] {
        g.ellipsoid(at + Vec3::new(x, 0.58, 0.0), Vec3::new(0.1, 0.12, 0.08), darken(c, 0.1));
    }
    for (x, z) in [(-0.22f32, 0.07f32), (0.22, 0.07), (-0.22, -0.07), (0.22, -0.07)] {
        g.capsule(at + Vec3::new(x, 0.36, z), at + Vec3::new(x, 0.03, z), 0.035, 0.028, c);
    }
    g.capsule(at + Vec3::new(0.28, 0.46, 0.0), at + Vec3::new(0.46, 0.74, 0.0), 0.055, 0.045, c);
    g.ellipsoid(at + Vec3::new(0.53, 0.77, 0.0), Vec3::new(0.11, 0.065, 0.06), c);
}

fn sombrero(g: &mut Geo, at: Vec3) {
    let c = hex(0xf0c050);
    g.tex(Tex::Cloth).lathe(at, &[(0.42, 0.1), (0.4, 0.05), (0.2, 0.02), (0.17, 0.06), (0.13, 0.32), (0.0, 0.38)], 24, c);
    g.torus(at + Vec3::Y * 0.08, 0.17, 0.03, hex(0xd6303a));
}

// ---------------------------------------------------------------- Vehículos

pub fn ship() -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Wood).surface(16, 6, true, |u, v| {
        let a = -u * TAU;
        let r = 0.45 + 0.55 * v;
        Vec3::new(a.cos() * 1.1 * r, -0.2 + v * 0.5, a.sin() * 0.45 * r)
    }, |_, _| hex(0xe8ecf4));
    g.tex(Tex::Plain).ellipsoid(Vec3::Y * 0.28, Vec3::new(1.0, 0.05, 0.4), hex(0xc99a68));
    g.rounded_box(Vec3::new(-0.15, 0.5, 0.0), Vec3::new(0.45, 0.2, 0.24), 0.05, Color::WHITE);
    g.cylinder(Vec3::new(-0.2, 0.68, 0.0), 0.13, 0.4, 0.02, hex(0xe5404a));
    g
}

/// Avioneta, con el morro hacia +Z.
pub fn plane() -> Geo {
    let (body, trim) = (hex(0xf6f8fc), hex(0x2f86e8));
    let mut g = Geo::new();
    g.tex(Tex::Plain).ellipsoid(Vec3::Y * -0.1, Vec3::new(0.32, 0.32, 1.1), body);
    g.rounded_box(Vec3::new(0.0, -0.08, 0.15), Vec3::new(1.4, 0.05, 0.26), 0.05, trim);
    g.rounded_box(Vec3::new(0.0, 0.0, -0.95), Vec3::new(0.5, 0.04, 0.15), 0.04, trim);
    g.rounded_box(Vec3::new(0.0, 0.25, -0.98), Vec3::new(0.04, 0.26, 0.15), 0.04, trim);
    g.tex(Tex::Metal).rounded_box(Vec3::new(0.0, -0.1, 1.1), Vec3::new(0.4, 0.05, 0.03), 0.02, hex(0x3a3f4a));
    g
}

pub fn helicopter() -> Geo {
    let c = hex(0xe5404a);
    let mut g = Geo::new();
    g.tex(Tex::Plain).ellipsoid(Vec3::Y * -0.05, Vec3::new(0.42, 0.36, 0.6), c);
    g.capsule(Vec3::new(0.0, 0.0, -0.4), Vec3::new(0.0, 0.15, -1.3), 0.12, 0.06, c);
    g.rounded_box(Vec3::new(0.0, 0.3, -1.3), Vec3::new(0.03, 0.2, 0.1), 0.02, darken(c, 0.2));
    g.tex(Tex::Metal);
    for s in [-1.0f32, 1.0] {
        g.capsule(Vec3::new(s * 0.32, -0.46, -0.45), Vec3::new(s * 0.32, -0.46, 0.5), 0.04, 0.04, hex(0x3a3f4a));
        // Las aspas pasan por encima de la cabeza.
        g.capsule(Vec3::new(s * 0.5, -0.2, 0.1), Vec3::new(s * 0.62, 2.25, 0.0), 0.03, 0.03, hex(0x3a3f4a));
    }
    g.rounded_box_q(Vec3::Y * 2.3, Quat::from_rotation_y(0.5), Vec3::new(1.6, 0.03, 0.1), 0.02, hex(0x4a5060));
    g.rounded_box_q(Vec3::Y * 2.3, Quat::from_rotation_y(2.07), Vec3::new(1.6, 0.03, 0.1), 0.02, hex(0x4a5060));
    g
}

pub fn hot_air() -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Cloth).surface(24, 14, true, |u, v| {
        let p = sphere_dir(-u, v);
        Vec3::new(p.x * 1.15, 3.35 + p.y * 1.3, p.z * 1.15)
    }, |p, _| if (((p.z.atan2(p.x) / TAU + 1.0) * 8.0) as usize).is_multiple_of(2) { hex(0xff6a5a) } else { hex(0xffe08a) });
    g.tex(Tex::Wood).rounded_box(Vec3::Y * 0.2, Vec3::new(0.46, 0.24, 0.46), 0.05, hex(0xb0743c));
    for (x, z) in [(-1.0f32, -1.0f32), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
        g.tex(Tex::Metal).tube(&[Vec3::new(x * 0.42, 0.4, z * 0.42), Vec3::new(x * 0.5, 2.4, z * 0.5)], 0.02, hex(0x6a5a4a));
    }
    g
}

pub fn taxi() -> Geo {
    let c = hex(0xf6c21a);
    let mut g = Geo::new();
    g.tex(Tex::Plain).rounded_box(Vec3::new(0.0, 0.28, 0.0), Vec3::new(0.44, 0.2, 0.85), 0.1, c);
    g.rounded_box(Vec3::new(0.0, 0.52, 0.72), Vec3::new(0.3, 0.05, 0.02), 0.02, hex(0xfff6d8));
    for k in 0..6 {
        g.block(Vec3::new(0.445, 0.34, -0.5 + k as f32 * 0.2), Vec3::new(0.01, 0.05, 0.05), hex(0x24262e));
        g.block(Vec3::new(-0.445, 0.34, -0.4 + k as f32 * 0.2), Vec3::new(0.01, 0.05, 0.05), hex(0x24262e));
    }
    wheels(&mut g, 0.5);
    g
}

pub fn locomotive() -> Geo {
    let c = hex(0xc23a34);
    let mut g = Geo::new();
    g.tex(Tex::Metal).rounded_box(Vec3::new(0.0, 0.3, 0.0), Vec3::new(0.42, 0.12, 0.95), 0.04, hex(0x2c3040));
    g.capsule(Vec3::new(0.0, 0.62, 0.3), Vec3::new(0.0, 0.62, 0.85), 0.28, 0.28, c);
    g.cylinder(Vec3::new(0.0, 0.85, 0.85), 0.1, 0.34, 0.02, hex(0x2c3040));
    g.tex(Tex::Plain).sphere(Vec3::new(0.0, 0.62, 1.15), 0.1, hex(0xffe27a));
    wheels(&mut g, 0.55);
    g
}

fn wheels(g: &mut Geo, z: f32) {
    for (x, z) in [(-0.44f32, z), (0.44, z), (-0.44, -z), (0.44, -z)] {
        g.tex(Tex::Metal).torus_oriented(Vec3::new(x, 0.16, z), Quat::from_rotation_z(PI / 2.0), 0.12, 0.05, hex(0x24262e));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_map_is_a_walkable_graph() {
        let m = map();
        assert!((65..=75).contains(&m.len()), "{} casillas", m.len());
        for (i, n) in m.iter().enumerate() {
            assert!((2..=4).contains(&n.next.len()), "la {i} tiene {} salidas", n.next.len());
            // Los caminos van en los dos sentidos y no se repiten.
            assert!(n.next.iter().all(|j| *j != i && m[*j].next.contains(&i)));
            let mut u = n.next.clone();
            u.sort();
            u.dedup();
            assert_eq!(u.len(), n.next.len());
        }
        // Desde cualquier sitio se llega a cualquier otro.
        assert!(distances(0).iter().all(|d| *d < 40));
        // Cada continente tiene dos o tres conexiones.
        for r in 0..6 {
            let doors = LINKS.iter().filter(|l| l.0.0 == r || l.1.0 == r).count();
            assert!((2..=4).contains(&doors), "{}: {doors}", REGIONS[r]);
        }
    }

    #[test]
    fn twelve_countries_with_three_souvenirs_each() {
        assert_eq!(WORLD.len() * TOPICS.len(), 36);
        let mut all: Vec<&str> = WORLD.iter().flat_map(|c| c.souvenirs).collect();
        all.sort();
        all.dedup();
        assert_eq!(all.len(), 36);
        for c in 0..COUNTRIES {
            assert_eq!(map()[country_node(c)].place, Place::Country(c));
        }
        assert_eq!(WORLD[0].souvenirs[1], "Castillo de Neuschwanstein");
        assert_eq!(WORLD[7].souvenirs, ["Abanico", "Monte Fuji", "Sushi"]);
    }

    #[test]
    fn three_airports_and_three_ports() {
        assert_eq!(airports().len(), 3);
        for i in 0..map().len() {
            match map()[i].place {
                Place::Airport(_) | Place::Port(_) => assert_eq!(sisters(i).len(), 2),
                _ => {}
            }
        }
        let count = |f: fn(Place) -> bool| map().iter().filter(|n| f(n.place)).count();
        assert_eq!(count(|p| matches!(p, Place::Port(_))), 3);
        assert_eq!(count(|p| p == Place::Start), 1);
        for (p, least) in [(Place::Shop, 5), (Place::Versus, 5), (Place::Job, 10), (Place::Train, 5), (Place::Surprise, 10)] {
            assert!(map().iter().filter(|n| n.place == p).count() >= least, "{p:?}");
        }
    }

    #[test]
    fn tiles_do_not_touch_each_other() {
        let m = map();
        for i in 0..m.len() {
            for j in 0..i {
                assert!(m[i].at.distance(m[j].at) > 1.85, "{i} y {j}: {}", m[i].at.distance(m[j].at));
            }
            // Los países, en tierra.
            if let Place::Country(c) = m[i].place {
                assert!(shore(m[i].at) > 0.3, "{}: {}", WORLD[c].name, shore(m[i].at));
                assert!(shore(monument_at(c)) > 0.2, "{}", WORLD[c].name);
                assert!(clear(monument_at(c)) > 1.2, "{}: {}", WORLD[c].name, clear(monument_at(c)));
            }
        }
    }

    #[test]
    fn nobody_turns_back_halfway() {
        for w in walks(0, None, 6) {
            assert_eq!(w.len(), 6);
            let mut path = vec![0];
            path.extend(w);
            assert!(path.windows(3).all(|p| p[0] != p[2]));
        }
        assert_eq!(exits(1, Some(0)), [2]);
    }
}

