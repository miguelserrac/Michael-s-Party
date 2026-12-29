//! El mapa de Gira mundial: 75 casillas en anillos por continente, unidos por puentes sobre el
//! mar, con sus doce países, tres aeropuertos y tres puertos. Aquí están el grafo y los caminos,
//! rutas aéreas y marítimas incluidas; el relieve vive en `globe_atlas`.

use std::f32::consts::PI;
use std::sync::OnceLock;

use bevy::prelude::*;

use super::globe_atlas::{height, project, shore};
use crate::geo::*;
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
}

#[cfg(test)]
const REGIONS: [&str; 7] = ["América del Norte", "América del Sur", "Europa", "África", "Asia", "Oceanía", "el mar"];

/// Anillos de cada continente, en (longitud, latitud). La primera casilla está al este y siguen
/// hacia el sur.
const RINGS: [&[(f32, f32)]; 6] = [
    &[(-62.0, 55.3), (-77.5, 39.7), (-83.0, 33.0), (-92.0, 16.4), (-103.0, 23.2), (-107.5, 31.0), (-118.0, 37.8), (-119.6, 46.0), (-117.5, 54.4), (-104.0, 57.6), (-90.0, 52.0)],
    &[(-39.5, -7.6), (-45.0, -19.0), (-54.0, -28.5), (-66.5, -37.0), (-69.0, -26.5), (-73.5, -13.0), (-74.6, 3.0), (-58.0, -1.5)],
    &[(37.5, 51.5), (24.4, 45.0), (12.3, 43.4), (10.4, 51.2), (-4.5, 40.6), (-2.2, 52.4), (9.0, 60.7), (26.0, 63.8)],
    &[(41.6, 7.0), (49.5, -22.0), (33.0, -16.4), (23.4, -31.2), (17.0, -18.6), (14.4, -5.0), (-7.5, 8.8), (-5.6, 32.4), (6.0, 33.4), (16.0, 28.4), (29.6, 28.3)],
    &[(118.0, 31.6), (111.4, 24.8), (102.6, 14.6), (95.4, 24.6), (78.4, 20.0), (61.4, 29.6), (61.4, 41.0), (59.0, 53.4), (74.0, 59.0), (92.0, 60.6), (111.0, 58.4), (128.6, 50.4), (138.6, 35.6)],
    &[(150.6, -23.6), (172.8, -43.6), (146.8, -36.4), (136.0, -30.0), (118.6, -32.0), (118.8, -23.6), (132.4, -15.4), (143.4, -15.6)],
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

/// Un puente: de (anillo, casilla) a (anillo, casilla) y por dónde pasa.
type Link = ((usize, usize), (usize, usize), &'static [(f32, f32)]);
const LINKS: [Link; 8] = [
    ((0, 0), (2, 4), &[(-50.0, 50.4), (-34.0, 47.4), (-18.0, 43.6)]),
    ((0, 3), (1, 6), &[(-81.4, 8.2)]),
    ((1, 0), (3, 6), &[(-28.0, -2.0), (-17.6, 3.4)]),
    ((2, 2), (3, 8), &[(5.0, 39.4)]),
    ((2, 0), (4, 7), &[(48.4, 54.0)]),
    ((3, 10), (4, 5), &[(40.4, 27.2), (50.6, 33.4)]),
    ((4, 2), (5, 6), &[(113.4, -1.4), (122.6, -8.6)]),
    ((3, 1), (5, 4), &[(62.0, -22.6), (76.0, -25.6), (90.0, -27.4), (104.4, -29.4)]),
];

/// Dónde se levanta el monumento de cada país, sin tapar casillas ni caminos.
const SIGHTS: [(f32, f32); COUNTRIES] = [
    (17.6, 49.4), (145.5, -29.4), (-50.0, -10.4), (-108.5, 51.3), (23.0, 24.4), (-96.0, 40.4),
    (86.4, 26.4), (142.6, 39.4), (51.6, -14.6), (-1.5, 27.4), (-99.5, 28.5), (110.4, 7.6),
];

/// Tamaño de los monumentos sobre el mapa.
pub const MONUMENT: f32 = 1.0;

pub fn map() -> &'static [Node] {
    static MAP: OnceLock<Vec<Node>> = OnceLock::new();
    MAP.get_or_init(|| {
        let mut v: Vec<Node> = vec![];
        let first: Vec<usize> = RINGS.iter().scan(0, |a, r| { let i = *a; *a += r.len(); Some(i) }).collect();
        // Lo que no tiene sitio fijo se reparte siempre en este orden, así no se amontona.
        let filler = [Place::Surprise, Place::Job, Place::Train, Place::Surprise, Place::Shop, Place::Job, Place::Versus];
        let mut fill = filler.iter().cycle().copied();
        for (r, spots) in RINGS.iter().enumerate() {
            let n = spots.len();
            for (i, d) in spots.iter().enumerate() {
                let fixed = FIXED.iter().find(|f| (f.0, f.1) == (r, i)).map(|f| f.2);
                let ring = |k: usize| first[r] + k % n;
                v.push(Node { at: project(*d), place: fixed.unwrap_or_else(|| fill.next().unwrap_or(Place::Job)), next: vec![ring(i + 1), ring(i + n - 1)] });
            }
        }
        for ((ra, a), (rb, b), spots) in LINKS {
            let (a, b) = (first[ra] + a, first[rb] + b);
            let mut last = a;
            for d in spots {
                // El canal de Panamá es, cómo no, un puerto.
                let place = if (ra, rb) == (0, 1) { Place::Port("Panamá") } else { fill.next().unwrap_or(Place::Job) };
                let id = v.len();
                v.push(Node { at: project(*d), place, next: vec![last] });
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
// ---------------------------------------------------------------- Sobre el terreno

/// Lo lejos que queda la casilla más cercana.
pub fn clear(p: Vec2) -> f32 {
    map().iter().map(|n| n.at.distance(p)).fold(f32::MAX, f32::min)
}

/// Dónde está el monumento de un país.
pub fn monument_at(c: usize) -> Vec2 {
    project(SIGHTS[c])
}

/// ¿Está la casilla en el agua?
pub fn afloat(node: usize) -> bool {
    shore(map()[node].at) < 0.3
}

/// Altura a la que se pisa una casilla, sobre tierra o sobre su flotador.
pub fn floor(node: usize) -> Vec3 {
    let p = map()[node].at;
    Vec3::new(p.x, height(p).max(0.14) + 0.15, p.y)
}

/// Radio de una casilla.
pub const TILE: f32 = 0.74;

/// Las peanas de todas las casillas: piedra clara en tierra, con el canto dorado si es un país,
/// y un salvavidas en el mar.
pub fn stands() -> Geo {
    let mut g = Geo::new();
    for (i, n) in map().iter().enumerate() {
        let at = floor(i);
        let rim = if matches!(n.place, Place::Country(_)) { hex(0xf6bf38) } else { hex(0xfffaf0) };
        g.tex(Tex::Plain).lathe(at, &[(TILE + 0.05, -0.5), (TILE + 0.05, -0.05), (TILE + 0.01, 0.015), (TILE - 0.08, 0.03), (TILE - 0.12, 0.0), (0.0, 0.0)], 30, rim);
        if afloat(i) {
            for k in 0..8 {
                let arc = |j: usize| (k as f32 + j as f32 / 4.0) * PI / 4.0;
                let pts: Vec<Vec3> = (0..=4).map(|j| Vec3::new(at.x + arc(j).cos() * 0.9, 0.07, at.z + arc(j).sin() * 0.9)).collect();
                g.tube(&pts, 0.17, if k % 2 == 0 { hex(0xf0483e) } else { Color::WHITE });
            }
        }
    }
    g
}

// ---------------------------------------------------------------- Caminos

/// Curva suave por unos puntos, en `n` tramos del mismo largo.
pub fn curve(pts: &[Vec3], n: usize) -> Vec<Vec3> {
    let p = |i: isize| pts[i.clamp(0, pts.len() as isize - 1) as usize];
    let mut fine = vec![pts[0]];
    for i in 0..pts.len() as isize - 1 {
        for k in 1..=12 {
            let t = k as f32 / 12.0;
            let (a, b, c, d) = (p(i - 1), p(i), p(i + 1), p(i + 2));
            fine.push(0.5 * (2.0 * b + (c - a) * t + (2.0 * a - 5.0 * b + 4.0 * c - d) * t * t + (3.0 * b - a - 3.0 * c + d) * t * t * t));
        }
    }
    let total = length(&fine);
    let (mut out, mut i, mut before) = (vec![fine[0]], 0, 0.0);
    for k in 1..n {
        let want = total * k as f32 / n as f32;
        while i + 2 < fine.len() && before + fine[i].distance(fine[i + 1]) < want {
            before += fine[i].distance(fine[i + 1]);
            i += 1;
        }
        out.push(fine[i].lerp(fine[i + 1], ((want - before) / fine[i].distance(fine[i + 1]).max(1e-5)).clamp(0.0, 1.0)));
    }
    out.push(p(pts.len() as isize - 1));
    out
}

pub fn length(path: &[Vec3]) -> f32 {
    path.windows(2).map(|w| w[0].distance(w[1])).sum()
}

/// Punto y rumbo a una fracción de un camino de tramos iguales.
pub fn along(path: &[Vec3], t: f32) -> (Vec3, Vec3) {
    let last = path.len() - 1;
    let q = t.clamp(0.0, 1.0) * last as f32;
    let i = (q as usize).min(last - 1);
    let dir = |i: usize| path[(i + 1).min(last)] - path[i.min(last - 1)];
    let f = q - i as f32;
    (path[i].lerp(path[i + 1], f), dir(i).lerp(dir(i + 1), f).normalize_or(Vec3::Z))
}

/// Camino entre dos casillas vecinas, con una curva suave y pegado al suelo.
pub fn road(a: usize, b: usize) -> Vec<Vec3> {
    let (lo, hi) = (a.min(b), a.max(b));
    let (p, q) = (map()[lo].at, map()[hi].at);
    let side = (q - p).perp() * if (lo * 7 + hi).is_multiple_of(2) { 0.07 } else { -0.07 };
    let n = 12;
    let mut v: Vec<Vec3> = (0..=n)
        .map(|k| {
            let t = k as f32 / n as f32;
            let at = p.lerp(q, t) + side * (t * PI).sin();
            Vec3::new(at.x, height(at).max(0.0) + 0.1, at.y)
        })
        .collect();
    (v[0], v[n]) = (floor(lo), floor(hi));
    if a > b {
        v.reverse();
    }
    v
}

/// Vuelo entre dos casillas: sube, se curva hacia el polo más cercano y baja.
pub fn airway(a: usize, b: usize) -> Vec<Vec3> {
    let (p, q) = (floor(a), floor(b));
    let far = p.distance(q);
    let bend = if p.z + q.z > 12.0 { 0.1 } else { -0.1 } * far;
    let pts: Vec<Vec3> = (0..=8)
        .map(|k| {
            let t = k as f32 / 8.0;
            let arc = (t * PI).sin().max(0.0);
            p.lerp(q, t) + Vec3::new(0.0, (1.2 + far * 0.085) * arc.powf(0.8), bend * arc)
        })
        .collect();
    curve(&pts, 48)
}

/// Travesía entre dos puertos, por mar abierto.
pub fn seaway(a: usize, b: usize) -> Vec<Vec3> {
    const PANAMA: &[(f32, f32)] = &[(-79.6, 11.6), (-68.0, 14.6), (-52.0, 10.0), (-35.0, 1.0), (-29.0, -12.0), (-20.0, -26.0), (4.0, -35.0)];
    const INDIAN: &[(f32, f32)] = &[(31.0, -36.6), (56.0, -39.0), (90.0, -40.0), (120.0, -41.6), (146.0, -47.0), (162.0, -49.0)];
    const SOUTHERN: &[(f32, f32)] = &[(162.0, -50.0), (130.0, -46.0), (90.0, -44.0), (40.0, -43.0), (0.0, -45.0), (-40.0, -52.0), (-66.0, -59.5), (-83.0, -52.0), (-88.0, -30.0), (-88.0, -6.0), (-84.0, 4.0)];
    let name = |n: usize| if let Place::Port(p) = map()[n].place { p } else { "" };
    let (way, back) = match (name(a), name(b)) {
        ("Panamá", "Sudáfrica") => (PANAMA, false),
        ("Sudáfrica", "Panamá") => (PANAMA, true),
        ("Sudáfrica", _) => (INDIAN, false),
        (_, "Sudáfrica") => (INDIAN, true),
        (_, "Panamá") => (SOUTHERN, false),
        _ => (SOUTHERN, true),
    };
    let mut mid: Vec<Vec3> = way.iter().map(|d| project(*d)).map(|p| Vec3::new(p.x, 0.0, p.y)).collect();
    if back {
        mid.reverse();
    }
    let (p, q) = (floor(a), floor(b));
    let pts: Vec<Vec3> = [p].into_iter().chain(mid).chain([q]).collect();
    curve(&pts, 96)
}

/// Senderos punteados entre casillas y rutas de aviones y barcos.
pub fn trail() -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Plain);
    for (i, n) in map().iter().enumerate() {
        for j in n.next.iter().filter(|j| **j > i) {
            let way = road(i, *j);
            let far = length(&way);
            let gaps = ((far - 2.0 * TILE) / 0.36).round().max(1.0) as usize;
            for k in 1..gaps {
                let d = TILE + (far - 2.0 * TILE) * k as f32 / gaps as f32;
                let (p, _) = along(&way, d / far);
                let q = Vec2::new(p.x, p.z);
                let (y, c) = if shore(q) > 0.1 { (height(q) + 0.03, Color::WHITE) } else { (0.06, hex(0xfff0b8)) };
                g.lathe(Vec3::new(q.x, y, q.y), &[(0.125, -0.06), (0.125, 0.01), (0.09, 0.045), (0.0, 0.05)], 10, c);
            }
        }
    }
    g
}

/// Rayas de una ruta: tramos cortos y planos que la siguen.
fn dashes(g: &mut Geo, way: &[Vec3], step: f32, half: f32, wide: f32, c: Color) {
    let far = length(way);
    let n = (far / step) as usize;
    for k in 1..n {
        let (p, d) = along(way, k as f32 / n as f32);
        if k as f32 * step < 1.0 || far - (k as f32 * step) < 1.0 {
            continue;
        }
        g.block_q(p, Quat::from_rotation_arc(Vec3::Z, d), Vec3::new(wide, 0.012, half), c);
    }
}

pub fn routes() -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Lamp);
    let ports: Vec<usize> = (0..map().len()).filter(|i| matches!(map()[*i].place, Place::Port(_))).collect();
    let air = airports();
    for (i, j) in [(0, 1), (0, 2), (1, 2)] {
        dashes(&mut g, &airway(air[i], air[j]), 0.62, 0.17, 0.05, hex(0xffffff));
        let sea: Vec<Vec3> = seaway(ports[i], ports[j]).into_iter().map(|p| p.with_y(0.05)).collect();
        dashes(&mut g, &sea, 0.8, 0.2, 0.055, hex(0xbfeaff));
    }
    g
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

    /// Los barcos no cruzan continentes y todos los caminos empiezan y acaban en su sitio.
    #[test]
    fn routes_go_where_they_should() {
        let ports: Vec<usize> = (0..map().len()).filter(|i| matches!(map()[*i].place, Place::Port(_))).collect();
        for a in &ports {
            for b in sisters(*a) {
                let way = seaway(*a, b);
                assert!(way[0].distance(floor(*a)) < 0.01 && way[way.len() - 1].distance(floor(b)) < 0.01);
                let dry: Vec<Vec3> = way.iter().copied().filter(|p| shore(p.xz()) > 0.15 && p.distance(floor(*a)) > 1.6 && p.distance(floor(b)) > 1.6).collect();
                assert!(dry.is_empty(), "{a} → {b} encalla en {dry:?}");
            }
        }
        for a in airports() {
            for b in sisters(a) {
                assert!(airway(a, b).iter().any(|p| p.y > 2.5));
            }
        }
        let (p, d) = along(&road(3, 4), 0.5);
        assert!(p.distance(floor(3)) > 0.5 && d.is_normalized());
    }
}

