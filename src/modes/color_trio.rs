//! Trío de colores: cada cual tiene seis personajes en dos filas y quiere que cada fila vista
//! de un solo color. Los nuevos se reparten por orden de clasificación en un minijuego.

use std::f32::consts::TAU;

use bevy::prelude::*;
use rand::Rng;
use rand::seq::{IndexedRandom, SliceRandom};

use super::*;
use crate::network::{PhoneView, PhoneViews, Section};
use crate::sky::{Look, Mood};
use crate::ui::world::WorldLabel;

const ZONE: usize = 6;
/// Turnos como mucho en cada serie.
pub const TURNS: usize = 15;

// ---------------------------------------------------------------- Reglas

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Shirt {
    Blue,
    Red,
    Green,
    Yellow,
    Purple,
    Platinum,
    /// Se la queda quien sufre un intercambio: no forma trío.
    White,
}

impl Shirt {
    const PLAIN: [Shirt; 5] = [Shirt::Blue, Shirt::Red, Shirt::Green, Shirt::Yellow, Shirt::Purple];

    /// 19 % cada color y 5 % platino.
    fn random(rng: &mut impl Rng) -> Self {
        match rng.random_range(0..100) {
            k @ 0..95 => Self::PLAIN[k as usize / 19],
            _ => Shirt::Platinum,
        }
    }

    /// Color «propio» de cada jugador. Son cinco: del sexto en adelante se repiten.
    fn of_player(i: usize) -> Self {
        Self::PLAIN[i % 5]
    }

    fn label(self) -> &'static str {
        match self {
            Shirt::Blue => "Azul",
            Shirt::Red => "Rojo",
            Shirt::Green => "Verde",
            Shirt::Yellow => "Amarillo",
            Shirt::Purple => "Morado",
            Shirt::Platinum => "Platino",
            Shirt::White => "Blanco",
        }
    }

    /// Número de la ropa en `spec::OUTFITS`.
    fn outfit(self) -> u8 {
        match self {
            Shirt::Blue => 0,
            Shirt::Red => 1,
            Shirt::Green => 2,
            Shirt::Yellow => 3,
            Shirt::Purple => 4,
            Shirt::White => 9,
            Shirt::Platinum => 12,
        }
    }

    fn color(self) -> Color {
        hex(spec::OUTFITS[self.outfit() as usize])
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Person {
    pub shirt: Shirt,
    pub girl: bool,
    /// Quién es, en el reparto de la partida.
    pub look: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Special {
    /// Vacía una de tus filas y trae gente nueva.
    Cleaner,
    /// Te llevas a uno de un rival, que recibe a uno de blanco.
    Swap,
    /// Se viste del color que elijas, menos platino.
    Wild,
}

impl Special {
    const ALL: [Special; 3] = [Special::Cleaner, Special::Swap, Special::Wild];

    fn label(self) -> &'static str {
        match self {
            Special::Cleaner => "Limpiador",
            Special::Swap => "Intercambio",
            Special::Wild => "Comodín",
        }
    }

    fn help(self) -> &'static str {
        match self {
            Special::Cleaner => "Cambia una fila entera",
            Special::Swap => "Quita uno a un rival",
            Special::Wild => "Del color que quieras",
        }
    }

    fn color(self) -> Color {
        match self {
            Special::Cleaner => hex(0x1ba9c4),
            Special::Swap => hex(0xe0662a),
            Special::Wild => hex(0xd6249a),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Item {
    Person(Person),
    Special(Special),
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Slot {
    item: Item,
    hidden: bool,
    taken: bool,
}

pub type Zone = [Person; ZONE];

/// ¿De qué color es el trío de esa fila (0 o 1), si lo hay?
fn trio(z: &Zone, row: usize) -> Option<Shirt> {
    let r = &z[row * 3..row * 3 + 3];
    (r[0].shirt != Shirt::White && r.iter().all(|p| p.shirt == r[0].shirt)).then_some(r[0].shirt)
}

fn closed(z: &Zone) -> bool {
    trio(z, 0).is_some() && trio(z, 1).is_some()
}

fn same_sex(row: &[Person]) -> bool {
    row.iter().all(|p| p.girl == row[0].girl)
}

/// ¿Le falta un solo personaje para cerrar la serie?
fn one_away(z: &Zone) -> bool {
    !closed(z)
        && (0..ZONE).any(|k| {
            Shirt::PLAIN.iter().chain(&[Shirt::Platinum]).any(|s| {
                let mut w = *z;
                w[k].shirt = *s;
                closed(&w)
            })
        })
}

/// Puntos de un jugador al acabar la serie, con su porqué. `first`: es quien la ha cerrado.
fn score(z: &Zone, mine: Shirt, first: bool) -> Vec<(String, i32)> {
    let mut v = vec![];
    let rows = [trio(z, 0), trio(z, 1)];
    for (r, t) in rows.iter().enumerate() {
        let Some(t) = t else { continue };
        v.push((format!("Trío {}", t.label().to_lowercase()), 1));
        let people = &z[r * 3..r * 3 + 3];
        if same_sex(people) {
            v.push((if people[0].girl { "Chicas" } else { "Chicos" }.into(), 1));
        }
        if *t == mine {
            v.push(("Mi color".into(), 2));
        }
        if *t == Shirt::Platinum {
            v.push(("Platino".into(), 3));
        }
    }
    if rows.iter().all(Option::is_some) && same_sex(z) {
        v.push((if z[0].girl { "Todo chicas" } else { "Todo chicos" }.into(), 2));
    }
    if first {
        v.push(("Cerrar la serie".into(), 3));
        if rows[0] == rows[1] {
            v.push(("Un solo color".into(), 5));
        }
    }
    v
}

fn total(v: &[(String, i32)]) -> i32 {
    v.iter().map(|x| x.1).sum()
}

/// Lo prometedora que es una zona, para la CPU.
fn worth(z: &Zone, mine: Shirt) -> i32 {
    let mut v = 0;
    for r in 0..2 {
        let row = &z[r * 3..r * 3 + 3];
        if trio(z, r).is_some() {
            v += 100;
        } else {
            let best = row.iter().filter(|p| p.shirt != Shirt::White).map(|p| row.iter().filter(|q| q.shirt == p.shirt).count() as i32 * 12 + (p.shirt == mine) as i32 * 2).max().unwrap_or(0);
            v += best;
        }
    }
    v + total(&score(z, mine, closed(z))) * 4
}

/// El mejor sitio para alguien nuevo y lo que se gana; `ZONE` es descartarlo.
fn best_spot(z: &Zone, mine: Shirt, p: Person) -> (usize, i32) {
    let now = worth(z, mine);
    (0..ZONE)
        .map(|k| {
            let mut w = *z;
            w[k] = p;
            (k, worth(&w, mine) - now)
        })
        .max_by_key(|x| x.1)
        .filter(|x| x.1 > 0)
        .unwrap_or((ZONE, 0))
}

/// El color que más ayuda, para el comodín.
fn best_shirt(z: &Zone, mine: Shirt, p: Person) -> usize {
    (0..5).max_by_key(|k| best_spot(z, mine, Person { shirt: Shirt::PLAIN[*k], ..p }).1).unwrap_or(0)
}

/// La fila que menos vale.
fn worst_row(z: &Zone) -> usize {
    let same = |r: usize| (0..3).map(|k| (0..3).filter(|j| z[r * 3 + k].shirt != Shirt::White && z[r * 3 + j].shirt == z[r * 3 + k].shirt).count()).max().unwrap_or(0);
    if same(0) <= same(1) { 0 } else { 1 }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spot {
    Centre(usize),
    Zone(usize, usize),
}

#[derive(Clone, Copy, Debug, PartialEq, Default)]
enum Step {
    #[default]
    Intro,
    Arrive,
    Launch,
    /// Le toca elegir al siguiente de la clasificación.
    Pick,
    Reveal,
    Place,
    Row,
    Rival,
    Theirs,
    Color,
    Moved,
    Score,
}

#[derive(Resource, Default)]
pub struct Trio {
    cast: Vec<AvatarSpec>,
    pub zones: Vec<Zone>,
    centre: Vec<Slot>,
    pub points: Vec<i32>,
    /// Puntos de la serie que acaba de terminar.
    gained: Vec<Vec<(String, i32)>>,
    pub series: usize,
    pub of: usize,
    turn: usize,
    /// Turnos que faltan para el próximo especial.
    next_special: usize,
    order: Vec<usize>,
    at: usize,
    chosen: usize,
    /// Quién espera sitio y de dónde sale.
    hand: Option<(Person, Spot)>,
    rival: usize,
    closer: Option<usize>,
    step: Step,
    t: f32,
    /// Personajes que cambian de sitio en la escena: de, a.
    moves: Vec<(Spot, Spot)>,
}

impl Trio {
    fn new(players: &[AvatarSpec], of: usize, mut rng: impl Rng) -> Self {
        let n = players.len();
        let mut g = Self { cast: crowd(players, 40, &mut rng), points: vec![0; n], of, series: 1, ..default() };
        g.deal(n, &mut rng);
        g
    }

    fn someone(&self, rng: &mut impl Rng) -> Person {
        let look = rng.random_range(0..self.cast.len());
        Person { shirt: Shirt::random(rng), girl: self.cast[look].is_girl(), look: look as u8 }
    }

    /// Seis personajes para cada uno, sin tríos hechos.
    fn deal(&mut self, n: usize, rng: &mut impl Rng) {
        self.zones = (0..n)
            .map(|_| loop {
                let z: Zone = std::array::from_fn(|_| self.someone(rng));
                if trio(&z, 0).is_none() && trio(&z, 1).is_none() {
                    return z;
                }
            })
            .collect();
        (self.turn, self.closer, self.gained) = (0, None, vec![]);
        self.next_special = rng.random_range(4..=5);
        self.centre.clear();
    }

    /// Un personaje por jugador, la mitad con el color tapado. Cada cuatro o cinco turnos, uno
    /// es especial.
    fn arrive(&mut self, rng: &mut impl Rng) {
        let n = self.zones.len();
        self.turn += 1;
        self.centre = (0..n).map(|_| Slot { item: Item::Person(self.someone(rng)), hidden: false, taken: false }).collect();
        let mut dark: Vec<usize> = (0..n).collect();
        dark.shuffle(rng);
        dark.iter().take(n / 2).for_each(|k| self.centre[*k].hidden = true);
        self.next_special -= 1;
        if self.next_special == 0 {
            self.next_special = rng.random_range(4..=5);
            let k = rng.random_range(0..n);
            self.centre[k] = Slot { item: Item::Special(*Special::ALL.choose(rng).unwrap_or(&Special::Wild)), hidden: false, taken: false };
        }
    }

    fn go(&mut self, s: Step) {
        (self.step, self.t) = (s, 0.0);
    }

    fn who(&self) -> usize {
        self.order[self.at.min(self.order.len() - 1)]
    }

    fn left(&self) -> Vec<usize> {
        (0..self.centre.len()).filter(|k| !self.centre[*k].taken).collect()
    }

    /// Qué personaje del centro prefiere la CPU.
    fn favourite(&self, i: usize) -> usize {
        let (z, mine) = (&self.zones[i], Shirt::of_player(i));
        self.left()
            .into_iter()
            .max_by_key(|k| match self.centre[*k] {
                Slot { hidden: true, .. } => 9,
                Slot { item: Item::Person(p), .. } => best_spot(z, mine, p).1,
                Slot { item: Item::Special(Special::Wild), .. } => 60,
                Slot { item: Item::Special(Special::Swap), .. } => 45,
                Slot { item: Item::Special(Special::Cleaner), .. } => 8,
            })
            .unwrap_or(0)
    }

    /// El personaje ocupa el hueco `k` de `i`.
    fn settle(&mut self, i: usize, k: usize) {
        if let Some((p, from)) = self.hand.take()
            && k < ZONE
        {
            self.zones[i][k] = p;
            self.moves.push((from, Spot::Zone(i, k)));
        }
    }

    /// Limpiador: gente nueva en toda una fila, sin regalar un trío.
    fn clean(&mut self, i: usize, row: usize, rng: &mut impl Rng) {
        loop {
            for k in 0..3 {
                self.zones[i][row * 3 + k] = self.someone(rng);
            }
            if trio(&self.zones[i], row).is_none() {
                return;
            }
        }
    }

    /// Intercambio: `i` se lleva a `k` de `rival`, que recibe a alguien de blanco.
    fn steal(&mut self, rival: usize, k: usize, rng: &mut impl Rng) {
        let p = self.zones[rival][k];
        let new = self.someone(rng);
        self.zones[rival][k] = Person { shirt: Shirt::White, ..new };
        self.hand = Some((p, Spot::Zone(rival, k)));
    }

    /// Reparte los puntos de la serie.
    fn settle_series(&mut self) {
        self.gained = (0..self.zones.len()).map(|i| score(&self.zones[i], Shirt::of_player(i), self.closer == Some(i))).collect();
        for (p, v) in self.points.iter_mut().zip(&self.gained) {
            *p += total(v);
        }
    }

    fn finale(&self) -> Finale {
        Finale {
            places: places_by(&self.points),
            details: self.points.iter().map(|p| format!("{} en {} series", plural(*p as usize, "punto"), self.of)).collect(),
        }
    }

    /// Alguien está a un personaje de cerrar.
    fn close_call(&self) -> bool {
        self.zones.iter().any(one_away)
    }

    fn dressed(&self, p: Person) -> AvatarSpec {
        AvatarSpec { outfit: p.shirt.outfit(), height: 2, hat: 0, ..self.cast[p.look as usize].clone() }
    }

    /// Lo que lleva puesto quien se ve en la plaza, con el color tapado o sin tapar.
    fn worn(&self, (look, shirt, hidden): (u8, Shirt, bool)) -> AvatarSpec {
        if hidden { AvatarSpec { outfit: 8, hat: 0, height: 2, ..self.cast[look as usize].clone() } } else { self.dressed(Person { shirt, girl: false, look }) }
    }

    /// Celda de un personaje, para las preguntas y el móvil.
    fn cell(&self, p: Person) -> Cell {
        Cell::face(&self.dressed(p)).label(p.shirt.label()).sub(if p.girl { "Chica" } else { "Chico" }).color(p.shirt.color())
    }

    fn slot_cell(&self, k: usize) -> Cell {
        let s = &self.centre[k];
        let mut c = match s.item {
            Item::Special(x) => Cell::new(x.label()).sub(x.help()).color(x.color()).icon(match x {
                Special::Cleaner => "🧹",
                Special::Swap => "🔀",
                Special::Wild => "🌈",
            }),
            Item::Person(p) if s.hidden => Cell::face(&AvatarSpec { outfit: 8, hat: 0, ..self.cast[p.look as usize].clone() }).label("¿Color?").sub(if p.girl { "Chica" } else { "Chico" }).color(hex(0x3a2a6a)),
            Item::Person(p) => self.cell(p),
        };
        c.off = s.taken;
        c
    }
}

// ---------------------------------------------------------------- Escena

/// Personaje en la escena: dónde está y con qué pinta.
#[derive(Component)]
struct Doll {
    at: Spot,
    look: Pinta,
}

/// Lo que se ve de un personaje. Si cambia, se vuelve a vestir.
type Pinta = Option<(u8, Shirt, bool)>;

/// Con más de cuatro, dos filas lo más parejas posible.
fn grid(n: usize) -> (usize, f32) {
    if n > 4 { (n.div_ceil(2), 0.58) } else { (n, 0.8) }
}

/// Centro de la zona de cada jugador.
fn zone_at(i: usize, n: usize) -> Vec3 {
    let (cols, s) = grid(n);
    let (row, col) = (i / cols, i % cols);
    let count = if row == 0 { cols } else { n - cols };
    let x = (col as f32 - (count as f32 - 1.0) / 2.0) * if n > 4 { 4.1 } else { 5.4 * s };
    // Las dos filas y sus placas caben enteras entre el cartel de arriba y el panel de elegir.
    if n > 4 { Vec3::new(x, if row == 0 { 2.7 } else { 0.85 }, if row == 0 { -7.0 } else { -3.2 }) } else { Vec3::new(x, 0.6, -3.4) }
}

fn spot_at(s: Spot, n: usize) -> Transform {
    match s {
        Spot::Centre(k) => {
            let a = (k as f32 - (n as f32 - 1.0) / 2.0) * 0.98;
            Transform::from_xyz(a, 0.62, 3.0 + 0.045 * a * a).with_scale(Vec3::splat(0.72)).with_rotation(Quat::from_rotation_y(-a * 0.05))
        }
        Spot::Zone(i, k) => {
            let scale = grid(n).1;
            let c = zone_at(i, n);
            let (row, col) = (k / 3, k % 3);
            // La primera fila, la de delante.
            Transform::from_translation(c + Vec3::new((col as f32 - 1.0) * 1.12, 0.22 + if row == 1 { 0.5 } else { 0.0 }, if row == 0 { 0.62 } else { -0.62 }) * scale).with_scale(Vec3::splat(scale))
        }
    }
}

fn setup(mut s: Stage, mut g: ResMut<Trio>, mut mood: ResMut<Mood>) {
    if std::mem::take(&mut s.party.fresh) {
        let players: Vec<AvatarSpec> = s.session.players.iter().map(|p| p.spec.clone()).collect();
        *g = Trio::new(&players, s.lobby.series, s.party.dice());
    }
    mood.cut(Look::DAY);
    let root = s.root();
    let n = s.n();
    let kit = &mut s.kit;
    let mut kids = crate::sky::spawn(kit, hex(0xd8f0ff), hex(0x5aa8f0));
    // Con dos filas, la guirnalda de delante cruzaría a los de atrás.
    kids.extend(plaza(kit, if n > 4 { 2 } else { 3 }));
    kit.backstage(wanted(&g).into_iter().filter_map(|w| w.1).map(|p| g.worn(p)));
    let scale = grid(n).1;
    for i in 0..n {
        let c = zone_at(i, n);
        let color = PLAYER_COLORS[i];
        let mut z = Geo::new();
        z.tex(Tex::Masonry).rounded_box(Vec3::new(0.0, -c.y / 2.0 + 0.02, 0.0), Vec3::new(2.0 * scale, c.y / 2.0, 1.35 * scale), 0.06, hex(0xe9dcc6));
        z.tex(Tex::Cloth).rounded_box(Vec3::Y * 0.1 * scale, Vec3::new(1.9, 0.1, 1.24) * scale, 0.05, color);
        z.rounded_box(Vec3::new(0.0, 0.42, -0.62) * scale, Vec3::new(1.9, 0.28, 0.6) * scale, 0.05, darken(color, 0.12));
        for k in 0..ZONE {
            let at = (spot_at(Spot::Zone(i, k), n).translation - c) + Vec3::Y * 0.005;
            z.tex(Tex::Plain).cylinder(at, 0.42 * scale, 0.03, 0.01, lighten(color, 0.62));
        }
        kids.push(kit.toy(z, Transform::from_translation(c)));
        // Con dos filas, el nombre va en la placa del marcador.
        if n <= 4 {
            sign(kit, WorldLabel::point(c + Vec3::new(0.0, 2.95, -0.6) * scale), &s.session.players[i].spec.name, 26.0, Color::WHITE, darken(color, 0.35));
        }
    }
    kit.adopt(root, &kids);
    let (eye, look) = view(n);
    if g.step == Step::Intro {
        s.rig.cut_to(Vec3::new(11.0, 9.0, 12.0), Vec3::new(0.0, 0.6, 0.0), 0.6);
        s.rig.speed = 0.8;
        s.rig.aim(eye, look, 0.6);
    } else {
        s.rig.cut_to(eye, look, 0.6);
        s.rig.speed = 2.6;
    }
}

fn view(n: usize) -> (Vec3, Vec3) {
    if n > 4 { (Vec3::new(0.0, 9.6, 16.4), Vec3::new(0.0, 2.0, -1.9)) } else { (Vec3::new(0.0, 7.4, 14.0), Vec3::new(0.0, 1.7, -0.8)) }
}

/// Plaza mayor en fiestas: adoquines, casas de colores, árboles, guirnaldas y tarima.
fn plaza(kit: &mut Kit, garlands: usize) -> Vec<Entity> {
    use crate::minigames::decor::*;
    vec![kit.scenery("trío: plaza", garlands, || {
        let mut g = Geo::new();
        ground(&mut g, Tex::Cobble, 0.0, 17.0, hex(0xe6d6bd));
        ground(&mut g, Tex::Grass, -0.06, 90.0, hex(0x86c95a));
        let walls = [0xffb3a0, 0xffe0a0, 0xa8dcc0, 0xb0c8f8, 0xf6b8d8, 0xffd0a0, 0xc8e8a0, 0xd8c0f8];
        for k in 0..15 {
            let a = -1.42 + k as f32 * 0.203;
            let r = 17.0 + (k % 3) as f32 * 0.7;
            let h = 4.2 + 1.6 * dice(k + 40);
            g.append(&house(3.4, h, hex(walls[k % 8]), k), Transform::from_xyz(a.sin() * r, 0.0, -a.cos() * r + 1.0).with_rotation(Quat::from_rotation_y(-a)));
        }
        for (x, z) in [(-9.6f32, -5.0f32), (9.6, -5.0), (-11.5, 0.5), (11.5, 0.5), (-8.6, 5.6), (8.6, 5.6)] {
            g.tex(Tex::Masonry).cylinder(Vec3::new(x, 0.0, z), 0.85, 0.4, 0.06, hex(0xd9c8ae));
            g.append(&crate::props::tree(hex(0x5dbb4a), x + z), put(x, 0.32, z, x, 0.82));
            g.append(&crate::props::flowers(hex(0xff7fb5), x), put(x + 0.4, 0.38, z + 0.5, 0.0, 0.7));
        }
        for x in [-6.6f32, 6.6] {
            g.append(&lamp_post(), put(x, 0.0, 1.6, 0.0, 1.0));
            g.append(&bench(), put(x * 1.18, 0.0, 3.2, -x.signum() * 1.1, 1.0));
        }
        for k in 0..garlands {
            let z = -7.4 + k as f32 * 3.4;
            bunting(&mut g, Vec3::new(-10.5, 6.2, z), Vec3::new(0.0, 6.6, z - 0.8), 0.9);
            bunting(&mut g, Vec3::new(0.0, 6.6, z - 0.8), Vec3::new(10.5, 6.2, z), 0.9);
        }
        // La tarima, con su alfombra y su borde de bombillas.
        g.tex(Tex::Wood).rounded_box(Vec3::new(0.0, 0.26, 3.3), Vec3::new(4.5, 0.26, 1.35), 0.16, hex(0xb9743f));
        g.tex(Tex::Velvet).rounded_box(Vec3::new(0.0, 0.55, 3.3), Vec3::new(4.25, 0.05, 1.12), 0.04, hex(0xb8264f));
        for k in 0..19 {
            g.tex(Tex::Lamp).sphere(Vec3::new(-4.32 + k as f32 * 0.48, 0.3, 4.66), 0.075, [hex(0xffe27a), hex(0xff9ac8), hex(0x9ae0ff)][k % 3]);
        }
        g
    })]
}

/// Lo que debería verse en cada sitio.
fn wanted(g: &Trio) -> Vec<(Spot, Pinta, Option<Special>)> {
    let mut v = vec![];
    for (i, z) in g.zones.iter().enumerate() {
        v.extend(z.iter().enumerate().map(|(k, p)| (Spot::Zone(i, k), Some((p.look, p.shirt, false)), None)));
    }
    for (k, s) in g.centre.iter().enumerate().filter(|(_, s)| !s.taken) {
        v.push(match s.item {
            Item::Person(p) => (Spot::Centre(k), Some((p.look, p.shirt, s.hidden)), None),
            Item::Special(x) => (Spot::Centre(k), None, Some(x)),
        });
    }
    v
}

/// Pone en la escena a quien falte, mueve a quien cambia de sitio y retira a quien sobra.
fn dolls(mut kit: Kit, mut g: ResMut<Trio>, session: Res<Session>, mut q: Query<(Entity, &mut Doll, &Transform, &mut AvatarAnim, Has<Fly>)>) {
    let n = session.len();
    if g.zones.is_empty() {
        return;
    }
    let moves = std::mem::take(&mut g.bypass_change_detection().moves);
    let mut gone = vec![];
    for (from, to) in moves {
        // Quien estaba en el hueco sale por los aires.
        for (e, d, t, ..) in &mut q {
            if d.at == to {
                let mut away = *t;
                away.translation += Vec3::new(if t.translation.x < 0.0 { -5.0 } else { 5.0 }, 3.0, 5.0);
                away.scale *= 0.2;
                kit.commands.entity(e).remove::<Doll>().insert(Fly::new(*t, away, 0.8, 1.2).vanish());
                gone.push(e);
            }
        }
        let mut found = false;
        for (e, mut d, t, ..) in &mut q {
            if d.at == from && !gone.contains(&e) {
                d.at = to;
                kit.commands.entity(e).insert(Fly::new(*t, spot_at(to, n), 0.9, 1.5));
                found = true;
            }
        }
        if found {
            sfx(&mut kit.commands, Sfx::Whoosh);
        }
    }
    let want = wanted(&g);
    let mut have = vec![false; want.len()];
    for (e, d, _, mut anim, flying) in &mut q {
        if gone.contains(&e) {
            continue;
        }
        match want.iter().position(|w| w.0 == d.at && w.1 == d.look) {
            Some(k) if !have[k] => {
                have[k] = true;
                if !flying {
                    let party = matches!(d.at, Spot::Zone(i, k) if trio(&g.zones[i], k / 3).is_some());
                    anim.play(if party { Anim::Party } else if matches!(d.at, Spot::Centre(_)) && g.step == Step::Arrive { Anim::Wave } else { Anim::Idle });
                }
            }
            _ => kit.commands.entity(e).despawn(),
        }
    }
    for (k, (spot, look, special)) in want.into_iter().enumerate().filter(|(k, _)| !have[*k]) {
        let to = spot_at(spot, n);
        let e = match (look, special) {
            (Some((l, shirt, hidden)), _) => {
                let spec = g.worn((l, shirt, hidden));
                let e = kit.avatar_playing(&spec, to, Anim::Idle, k as f32 * 0.37);
                if hidden {
                    let c = kit.toy(cloak(), Transform::IDENTITY);
                    kit.adopt(e, &[c]);
                }
                if shirt == Shirt::Platinum && !hidden {
                    let glow = kit.mats.glow.clone();
                    let mut r = Geo::new();
                    r.torus(Vec3::Y * 0.04, 0.42, 0.045, hex(0xdff4ff));
                    for j in 0..6 {
                        let a = j as f32 / 6.0 * TAU;
                        r.append(&crate::minigames::decor::star(0.07, hex(0xffffff)), Transform::from_xyz(a.cos() * 0.5, 0.3 + 0.25 * j as f32, a.sin() * 0.3));
                    }
                    let c = kit.geo(r, &glow, Transform::IDENTITY);
                    kit.adopt(e, &[c]);
                }
                e
            }
            (_, x) => {
                let e = kit.avatar_playing(&AvatarSpec { height: 2, ..AvatarSpec::michael() }, to, Anim::Wave, 0.0);
                let c = x.map_or(PINK, Special::color);
                let mut sign = Geo::new();
                sign.tex(Tex::Plain).torus(Vec3::Y * 0.05, 0.5, 0.07, c);
                sign.append(&crate::minigames::decor::star(0.34, c), Transform::from_xyz(0.0, 2.55, 0.0));
                let sign = kit.toy(sign, Transform::IDENTITY);
                kit.adopt(e, &[sign]);
                e
            }
        };
        let start = Transform { scale: to.scale * 0.05, translation: to.translation + Vec3::Y * 1.2, ..to };
        kit.commands.entity(e).insert((Doll { at: spot, look }, start, SceneRoot, DespawnOnExit(Screen::Party), Fly::new(start, to, 0.4, 0.0).after(0.04 * (k % 12) as f32)));
    }
}

/// Capa misteriosa con su interrogación.
fn cloak() -> Geo {
    let c = hex(0x4a2f9a);
    let mut g = Geo::new();
    g.tex(Tex::Velvet).lathe(Vec3::ZERO, &[(0.52, 0.02), (0.5, 0.05), (0.42, 0.5), (0.33, 1.0), (0.2, 1.3), (0.13, 1.36)], 26, c);
    g.tex(Tex::Lamp);
    let hook: Vec<Vec3> = (0..=9).map(|k| {
        let a = 2.9 - k as f32 * 0.46;
        Vec3::new(a.cos() * 0.13, 0.86 + a.sin() * 0.13, 0.43)
    }).chain([Vec3::new(0.0, 0.66, 0.47), Vec3::new(0.0, 0.58, 0.49)]).collect();
    g.tube(&hook, 0.035, hex(0xffd84a));
    g.sphere(Vec3::new(0.0, 0.44, 0.5), 0.045, hex(0xffd84a));
    g
}

// ---------------------------------------------------------------- Partida

fn play(mut s: Stage, mut g: ResMut<Trio>) {
    let dt = s.time.delta_secs();
    g.t += dt;
    let first = g.t <= dt * 1.5;
    let n = s.n();
    let mut rng = rand::rng();
    if let Some(o) = s.back() {
        // Los empatados se sortean el turno.
        let mut order: Vec<usize> = (0..n).collect();
        order.shuffle(&mut rng);
        order.sort_by_key(|i| o[*i].place);
        (g.order, g.at) = (order, 0);
        g.go(Step::Pick);
        return;
    }
    let tune = if g.close_call() && g.step != Step::Score { Tune::ColorTrioClose } else { Tune::ColorTrio };
    if s.party.tune != tune {
        s.party.tune = tune;
    }
    match g.step {
        Step::Intro => {
            if first {
                s.say(None, "Trío de colores", "Viste cada una de tus dos filas de un solo color. ¡Con las dos hechas, cierras la serie!", hex(0x7857ea), 6.0);
            }
            if g.t > 6.2 {
                s.rig.speed = 2.6;
                g.go(Step::Arrive);
            }
        }
        Step::Arrive => {
            if first {
                g.arrive(&mut rng);
                s.sound(Sfx::Bell);
                let special = g.centre.iter().find_map(|x| if let Item::Special(k) = x.item { Some(k) } else { None });
                let (title, text) = match special {
                    Some(k) => (format!("¡Hay un {}!", k.label()), format!("{}. Quien gane el minijuego elige primero", k.help())),
                    None => (format!("Turno {} de {TURNS}", g.turn), "Llegan nuevos personajes. ¡Quien gane el minijuego elige primero!".into()),
                };
                s.say(None, title, text, special.map_or(VIOLET, Special::color), 4.0);
            }
            if g.t > 4.2 {
                g.go(Step::Launch);
            }
        }
        Step::Launch => {
            if first {
                let id = s.any(Filter::Everyone);
                s.launch(id, None);
            }
        }
        Step::Pick => {
            let who = g.who();
            let left = g.left();
            if first {
                if left.len() > 1 {
                    let cells = (0..n).map(|k| g.slot_cell(k)).collect();
                    let bot = g.favourite(who);
                    let zone = Section::new("caras", "Tu zona", 3, g.zones[who].iter().map(|p| g.cell(*p)).collect());
                    let text = format!("Tu color es el {}", Shirt::of_player(who).label().to_lowercase());
                    s.ask(Ask::new(who, format!("{}.º en elegir", g.at + 1), text, cells, bot).look("caras", 4.min(n)).extra(vec![zone]));
                } else {
                    g.chosen = left[0];
                    s.say(Some(who), "El que queda", format!("{} se lleva a quien nadie quiso", s.name(who)), tint(who), 1.8);
                }
                let (eye, look) = view(n);
                // Con dos filas la vista va justa: ni se acerca ni se mueve.
                if n <= 4 {
                    s.rig.aim(eye.lerp(look, 0.07) + Vec3::Y * 0.4, look + Vec3::Z * 0.8, 0.6);
                }
            }
            let pick = if left.len() > 1 { s.answer() } else { (g.t > 1.6).then_some(left[0]) };
            if let Some(k) = pick {
                g.chosen = k;
                g.go(Step::Reveal);
            }
        }
        Step::Reveal => {
            let (who, k) = (g.who(), g.chosen);
            let slot = g.centre[k];
            if first {
                match slot.item {
                    Item::Person(p) if slot.hidden => {
                        g.centre[k].hidden = false;
                        s.say(Some(who), format!("¡Es {}!", p.shirt.label().to_lowercase()), if p.shirt == Shirt::Platinum { "¡Platino! Vale muchísimo" } else { "Bajo la capa estaba esto" }, darken(p.shirt.color(), 0.1), 1.6);
                        s.sound(if p.shirt == Shirt::Platinum { Sfx::Fanfare } else { Sfx::Puff });
                    }
                    Item::Special(x) => {
                        s.say(Some(who), format!("¡{}!", x.label()), x.help(), x.color(), 1.6);
                        s.sound(Sfx::Good);
                    }
                    Item::Person(_) => g.t = 9.0,
                }
            }
            if g.t > 1.6 {
                g.centre[k].taken = true;
                let from = Spot::Centre(k);
                match slot.item {
                    Item::Person(p) => {
                        // Sigue en la tarima hasta que tenga sitio.
                        g.centre[k].taken = false;
                        g.hand = Some((p, from));
                        g.go(Step::Place);
                    }
                    Item::Special(Special::Cleaner) => g.go(Step::Row),
                    Item::Special(Special::Swap) => g.go(Step::Rival),
                    Item::Special(Special::Wild) => {
                        let p = g.someone(&mut rng);
                        g.hand = Some((p, from));
                        g.go(Step::Color);
                    }
                }
            }
        }
        Step::Place => {
            let who = g.who();
            let Some((p, _)) = g.hand else { return g.go(Step::Moved) };
            if first {
                let mut cells: Vec<Cell> = g.zones[who].iter().map(|p| g.cell(*p)).collect();
                cells.push(Cell::new("Descartar").sub("No lo quiero").icon("✕").color(hex(0x5a6078)));
                let bot = best_spot(&g.zones[who], Shirt::of_player(who), p).0;
                let title = format!("¿Dónde pones a {}?", if p.girl { format!("esta chica de {}", p.shirt.label().to_lowercase()) } else { format!("este chico de {}", p.shirt.label().to_lowercase()) });
                s.ask(Ask::new(who, title, "Los tres primeros son una fila; los otros tres, la otra", cells, bot).look("caras", 3));
            }
            if let Some(k) = s.answer() {
                let from = g.hand.map(|h| h.1);
                g.settle(who, k);
                if let Some(Spot::Centre(c)) = from {
                    g.centre[c].taken = true;
                }
                s.sound(if k == ZONE { Sfx::Pop } else { Sfx::Hop });
                g.go(Step::Moved);
            }
        }
        Step::Row => {
            let who = g.who();
            if first {
                let cells = [0, 1].map(|r| {
                    let names: Vec<&str> = g.zones[who][r * 3..r * 3 + 3].iter().map(|p| p.shirt.label()).collect();
                    Cell::new(if r == 0 { "Fila de delante" } else { "Fila de atrás" }).sub(names.join(", ")).color(Special::Cleaner.color())
                });
                let bot = worst_row(&g.zones[who]);
                s.ask(Ask::new(who, "¿Qué fila limpias?", "Se van los tres y vienen otros", cells.into(), bot));
            }
            if let Some(r) = s.answer() {
                g.clean(who, r, &mut rng);
                s.sound(Sfx::Puff);
                g.go(Step::Moved);
            }
        }
        Step::Rival => {
            let who = g.who();
            let rivals: Vec<usize> = (0..n).filter(|i| *i != who).collect();
            if first {
                let cells = rivals.iter().map(|i| Cell::new(s.name(*i)).sub(g.zones[*i].iter().map(|p| &p.shirt.label()[..2]).collect::<Vec<_>>().join(" ")).color(PLAYER_COLORS[*i])).collect();
                // La CPU le quita el que más le sirve a ella y más duele.
                let mine = Shirt::of_player(who);
                let bot = rivals.iter().enumerate().max_by_key(|(_, i)| g.zones[**i].iter().map(|p| best_spot(&g.zones[who], mine, *p).1).max()).map_or(0, |x| x.0);
                s.ask(Ask::new(who, "¿A quién le quitas uno?", "Recibirá a alguien de blanco", cells, bot));
            }
            if let Some(k) = s.answer() {
                g.rival = rivals[k];
                g.go(Step::Theirs);
            }
        }
        Step::Theirs => {
            let (who, rival) = (g.who(), g.rival);
            if first {
                let cells = g.zones[rival].iter().map(|p| g.cell(*p)).collect();
                let mine = Shirt::of_player(who);
                let bot = (0..ZONE).max_by_key(|k| best_spot(&g.zones[who], mine, g.zones[rival][*k]).1).unwrap_or(0);
                s.ask(Ask::new(who, "¿A quién te llevas?", format!("De la zona de {}", s.name(rival)), cells, bot).look("caras", 3));
            }
            if let Some(k) = s.answer() {
                g.steal(rival, k, &mut rng);
                // Primero vuela a su sitio nuevo; el de blanco aparece en el hueco.
                s.buzz(rival, Haptic::Bad);
                g.go(Step::Place);
            }
        }
        Step::Color => {
            let who = g.who();
            let Some((p, from)) = g.hand else { return g.go(Step::Moved) };
            if first {
                let cells = Shirt::PLAIN.iter().map(|c| Cell::new(c.label()).color(c.color())).collect();
                let bot = best_shirt(&g.zones[who], Shirt::of_player(who), p);
                s.ask(Ask::new(who, "¿De qué color se viste?", "Cualquiera menos platino", cells, bot));
            }
            if let Some(k) = s.answer() {
                g.hand = Some((Person { shirt: Shirt::PLAIN[k], ..p }, from));
                g.go(Step::Place);
            }
        }
        Step::Moved => {
            let who = g.who();
            if first {
                if closed(&g.zones[who]) {
                    g.closer = Some(who);
                    s.say(Some(who), "¡Serie cerrada!", format!("{} tiene sus dos tríos", s.name(who)), GOLD, 4.0);
                    s.sound(Sfx::Fanfare);
                    s.buzz(who, Haptic::Volcano);
                    let at = zone_at(who, n) + Vec3::Y * 2.0;
                    let bits = crate::podium::confetti(&mut s.kit, at, 70, false);
                    bits.into_iter().for_each(|e| { s.kit.commands.entity(e).insert((SceneRoot, DespawnOnExit(Screen::Party))); });
                    let (eye, _) = view(n);
                    s.rig.aim(eye.lerp(at, 0.45), at - Vec3::Y * 0.8, 0.6);
                } else if one_away(&g.zones[who]) {
                    s.say(Some(who), "¡A uno de cerrar!", format!("A {} solo le falta un personaje", s.name(who)), CORAL, 1.7);
                }
            }
            let wait = if g.closer.is_some() { 4.2 } else if s.party.line().is_some() { 1.8 } else { 1.1 };
            if g.t > wait {
                g.at += 1;
                if g.closer.is_some() || (g.at >= n && g.turn >= TURNS) {
                    g.settle_series();
                    g.go(Step::Score);
                } else if g.at >= n {
                    g.go(Step::Arrive);
                } else {
                    g.go(Step::Pick);
                }
                let (eye, look) = view(n);
                s.rig.aim(eye, look, 0.6);
            }
        }
        Step::Score => {
            if first {
                s.hush();
                s.sound(Sfx::Good);
            }
            if g.t > 6.0 + 0.9 * n as f32 {
                if g.series >= g.of {
                    let f = g.finale();
                    s.finish(f);
                } else {
                    g.series += 1;
                    g.deal(n, &mut rng);
                    g.go(Step::Arrive);
                }
            }
        }
    }
}

fn hud(mut commands: Commands, g: Res<Trio>, session: Res<Session>, question: Res<Question>, mut photos: Photos, old: Query<Entity, With<PartyHud>>, mut last: Local<String>) {
    let scoring = g.step == Step::Score;
    let shown = if scoring { ((g.t / 0.9) as usize).min(session.len()) } else { 0 };
    let active = matches!(g.step, Step::Pick | Step::Reveal | Step::Place | Step::Row | Step::Rival | Step::Theirs | Step::Color | Step::Moved).then(|| g.order.get(g.at).copied()).flatten();
    let key = format!("{:?}{:?}{scoring}{shown}{active:?}{}{}{}", g.points, g.zones, g.series, g.turn, question.open());
    redraw(&mut commands, &mut last, key, &old, |p| {
        corner(p, format!("Serie {} de {}\nTurno {}", g.series, g.of, g.turn.max(1)));
        if scoring {
            table(p, &g, &session, &mut photos, shown);
            return;
        }
        // Cada marcador va al pie de su zona: a un lado taparía la del último.
        let n = session.len();
        for i in 0..n {
            let (c, on) = (PLAYER_COLORS[i], active == Some(i));
            let crowd = n > 4;
            let foot = zone_at(i, n) + if crowd { Vec3::new(0.0, -0.72, 1.36) } else { Vec3::new(0.0, -0.3, 1.45) } * grid(n).1;
            let rows = (0..2).filter(|r| trio(&g.zones[i], *r).is_some()).count();
            // Con dos filas de zonas, nombre y marcador van juntos: así no hay duda de quién es cada uno.
            let (w, h) = if crowd { (190.0, 50.0) } else { (250.0, 46.0) };
            let sub = if one_away(&g.zones[i]) { "¡A uno de cerrar!".into() } else { format!("{rows} de 2 tríos") };
            // Mide siempre lo mismo, diga lo que diga y le toque o no: solo se mueve su dato.
            p.spawn((
                Keyed("marcador", i),
                WorldLabel::point(foot),
                Visibility::Hidden,
                Node { position_type: PositionType::Absolute, width: px(w), height: px(h), align_items: AlignItems::Center, border: UiRect::all(px(3.0)), border_radius: BorderRadius::all(px(14.0)), ..default() },
                BackgroundColor(if on { Color::WHITE } else { alpha(NIGHT, 0.84) }),
                BorderColor::all(c),
            ))
            .with_children(|p| {
                p.spawn(centered(Node { width: px(if crowd { 46.0 } else { 60.0 }), flex_shrink: 0.0, ..default() }))
                    .with_children(|p| figure(p, g.points[i].to_string(), if crowd { 28.0 } else { 31.0 }, if on { darken(c, 0.25) } else { hex(0xffe08a) }));
                p.spawn(centered(Node { flex_grow: 1.0, flex_direction: FlexDirection::Column, ..default() })).with_children(|p| {
                    if crowd {
                        let name = session.name(i);
                        let size = (225.0 / name.chars().count() as f32).clamp(13.0, 20.0);
                        p.spawn(centered(Node { height: px(23.0), ..default() })).with_children(|p| label(p, name, size, if on { darken(c, 0.3) } else { lighten(c, 0.45) }));
                    }
                    p.spawn(centered(Node { height: px(20.0), ..default() })).with_children(|p| figure(p, sub, if crowd { 16.0 } else { 20.0 }, if on { INK } else { Color::WHITE }));
                });
            });
        }
    });
}

/// Los puntos de la serie, jugador a jugador.
fn table(p: &mut Ui, g: &Trio, session: &Session, photos: &mut Photos, shown: usize) {
    let n = session.len();
    let row = if n > 5 { 60.0 } else { 78.0 };
    let tall = 96.0 + row * n as f32 + 14.0;
    window(p, 130.0, (720.0 - tall) / 2.0, 1020.0, tall, |p| {
        p.spawn(centered(at(0.0, 8.0, 1017.0, 78.0))).with_children(|p| {
            let title = match g.closer {
                Some(i) => format!("{} cierra la serie {}", session.name(i), g.series),
                None => format!("Se acabaron los turnos de la serie {}", g.series),
            };
            stroked(p, &title, Stroke::title(42.0, INK));
        });
        for i in 0..shown {
            let v = &g.gained[i];
            let face = photos.portrait(&session.players[i].spec);
            p.spawn((
                Spring::from(0.8),
                Node { align_items: AlignItems::Center, column_gap: px(10.0), padding: UiRect::horizontal(px(12.0)), border: UiRect::left(px(7.0)), border_radius: BorderRadius::all(px(16.0)), ..at(22.0, 90.0 + row * i as f32, 973.0, row - 7.0) },
                BackgroundColor(alpha(PLAYER_COLORS[i], 0.14)),
                BorderColor::all(PLAYER_COLORS[i]),
            ))
            .with_children(|p| {
                portrait(p, row - 18.0, PLAYER_COLORS[i], face);
                p.spawn(Node { width: px(150.0), flex_shrink: 0.0, ..default() }).with_children(|p| label(p, session.name(i), 22.0, INK));
                p.spawn(Node { flex_grow: 1.0, flex_wrap: FlexWrap::Wrap, column_gap: px(6.0), row_gap: px(3.0), ..default() }).with_children(|p| {
                    if v.is_empty() {
                        label(p, "Ningún trío esta vez", 20.0, GREY);
                    }
                    let small = v.len() > 4;
                    for (name, pts) in v {
                        chip(p, format!("{name} +{pts}"), if small { 15.0 } else { 19.0 }, if *pts > 2 { GOLD } else { VIOLET }, if *pts > 2 { INK } else { Color::WHITE });
                    }
                });
                label(p, format!("+{}", total(v)), 30.0, darken(MINT, 0.2));
                p.spawn(Node { width: px(74.0), justify_content: JustifyContent::End, flex_shrink: 0.0, ..default() }).with_children(|p| label(p, g.points[i].to_string(), 34.0, INK));
            });
        }
    });
}

fn phones(g: Res<Trio>, party: Res<Party>, session: Res<Session>, seats: Res<Seats>, mut views: ResMut<PhoneViews>) {
    if g.zones.is_empty() {
        return;
    }
    for i in (0..session.len()).filter(|i| seats.0[*i].online()) {
        let zone = Section::new("caras", "Tu zona: dos filas de tres", 3, g.zones[i].iter().enumerate().map(|(k, p)| {
            let mut c = g.cell(*p);
            c.hot = trio(&g.zones[i], k / 3).is_some();
            c
        }).collect());
        let mut sections = vec![zone];
        if !g.centre.is_empty() && g.step != Step::Score {
            sections.push(Section::new("caras", "En la tarima", 4.min(session.len()), (0..g.centre.len()).map(|k| g.slot_cell(k)).collect()));
        }
        let text = if g.step == Step::Score {
            let v = &g.gained[i];
            if v.is_empty() { "Esta serie no has hecho ningún trío".into() } else { v.iter().map(|x| format!("{} +{}", x.0, x.1)).collect::<Vec<_>>().join(" · ") }
        } else {
            party.line().unwrap_or("Mira la pantalla".into())
        };
        views.0[i] = Some(PhoneView::Party {
            title: if one_away(&g.zones[i]) { "¡A uno de cerrar!".into() } else { "Trío de colores".into() },
            text,
            stats: vec![format!("Puntos: {}", g.points[i]), format!("Serie {} de {}", g.series, g.of), format!("Tu color: {}", Shirt::of_player(i).label().to_lowercase())],
            sections,
            action: None,
        });
    }
}

/// Flecha gorda y recta de rótulo luminoso, a lo largo de X: `way` es 1 a la derecha y −1 a la izquierda.
fn arrow(way: f32, half: f32, c: Color) -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Lamp).block(Vec3::X * -0.24 * way, Vec3::new(half - 0.25, 0.1, 0.05), c);
    g.prism(&[(half - 0.5, -0.22), (half, 0.0), (half - 0.5, 0.22)].map(|(x, y)| Vec2::new(x * way, y)), 0.1, Transform::IDENTITY, c);
    g
}

/// La portada: un trío de rojo celebrándolo en lo alto y, a los lados, dos zonas a las que les
/// sobra uno, que se cambian el sitio. Las flechas van abajo, donde no las tapa la duración.
pub fn miniature(kit: &mut Kit, kids: &mut Vec<Entity>) -> crate::booth::View {
    use crate::booth::dressed;
    use crate::minigames::decor::*;
    let (blue, red, yellow) = (Shirt::Blue.color(), Shirt::Red.color(), Shirt::Yellow.color());
    let mut g = Geo::new();
    // Escenario de madera, telón y guirnalda.
    g.tex(Tex::Wood).rounded_box(Vec3::new(0.0, -0.3, 1.0), Vec3::new(11.0, 0.3, 6.0), 0.05, hex(0xc98850));
    g.append(&curtain(20.0, 9.5, hex(0x9a70ff)), xyz(0.0, -0.1, -3.6));
    for s in [-1.0f32, 1.0] {
        g.append(&curtain(3.0, 9.5, hex(0x6a3fd0)), Transform::from_xyz(s * 6.6, -0.1, -1.6).with_rotation(Quat::from_rotation_y(-s * 0.5)));
        string_lights(&mut g, Vec3::new(s * 6.6, 5.6, -2.4), Vec3::new(0.0, 5.9, -2.4), 0.7);
    }
    // Las dos zonas de los lados, del color que les toca.
    for (s, c) in [(-1.0f32, blue), (1.0, yellow)] {
        g.tex(Tex::Masonry).rounded_box(Vec3::new(s * 4.4, 0.16, 0.4), Vec3::new(1.9, 0.16, 1.0), 0.06, hex(0xf2e6d2));
        g.tex(Tex::Cloth).rounded_box(Vec3::new(s * 4.4, 0.33, 0.4), Vec3::new(1.84, 0.08, 0.94), 0.05, c);
    }
    // La tarima del trío, con su alfombra, sus bombillas y el rótulo del intercambio delante.
    g.tex(Tex::Wood).rounded_box(Vec3::new(0.0, 0.58, 1.6), Vec3::new(2.5, 0.58, 1.0), 0.1, hex(0x4a2a6a));
    g.tex(Tex::Velvet).rounded_box(Vec3::new(0.0, 1.17, 1.6), Vec3::new(2.45, 0.06, 0.95), 0.04, red);
    for k in 0..13 {
        g.tex(Tex::Lamp).sphere(Vec3::new(-2.34 + k as f32 * 0.39, 1.14, 2.6), 0.075, hex(0xffe9a0));
    }
    g.append(&arrow(1.0, 2.1, yellow), xyz(0.0, 0.88, 2.64));
    g.append(&arrow(-1.0, 2.1, blue), xyz(0.0, 0.43, 2.64));
    // Confeti por el suelo y por el aire.
    for k in 0..40usize {
        let c = [blue, red, yellow, hex(0x35c065), Color::WHITE][k % 5];
        let (x, air) = (dice(k) * 11.0 - 5.5, k % 3 != 0);
        let at = Vec3::new(x, if air { 3.2 + 2.6 * dice(k + 60) } else { 0.02 }, if air { -1.6 + 1.4 * dice(k + 9) } else { 1.8 + 2.0 * dice(k + 9) });
        g.tex(Tex::Plain).block_q(at, Quat::from_euler(EulerRot::XYZ, dice(k + 5) * if air { 3.0 } else { 0.2 }, dice(k + 7) * 6.0, 0.0), Vec3::new(0.085, 0.012, 0.06), c);
    }
    kids.push(kit.toy(g, Transform::IDENTITY));
    // El trío, en el centro y en grande.
    for (i, who) in [1usize, 12, 3].into_iter().enumerate() {
        let x = i as f32 - 1.0;
        let at = Transform::from_xyz(x * 1.38, 1.22, if i == 1 { 1.9 } else { 1.6 }).with_scale(Vec3::splat(1.5)).with_rotation(Quat::from_rotation_y(-x * 0.16));
        kids.push(kit.avatar_playing(&AvatarSpec { hat: 0, ..dressed(who, Shirt::Red.outfit()) }, at, Anim::Cheer, 0.35 + i as f32 * 0.4));
    }
    // En cada zona, uno de su color y otro que se va de un salto. Pocos y grandes: la tarjeta es pequeña.
    for (s, own, other, cast) in [(-1.0f32, Shirt::Blue, Shirt::Yellow, [8usize, 6]), (1.0, Shirt::Yellow, Shirt::Blue, [11, 13])] {
        for (k, who) in cast.into_iter().enumerate() {
            let away = k == 1;
            let at = Transform::from_xyz(s * [4.55, 3.4][k], if away { 0.75 } else { 0.41 }, if away { 0.7 } else { 0.3 }).with_rotation(Quat::from_rotation_y(-s * if away { 0.9 } else { 0.25 }));
            let shirt = if away { other } else { own };
            kids.push(kit.avatar_playing(&AvatarSpec { hat: 0, ..dressed(who, shirt.outfit()) }, at.with_scale(Vec3::splat(1.35)), if away { Anim::Jump } else { Anim::Wave }, 0.3 + k as f32 * 0.5));
        }
    }
    let light = light_material(kit);
    for (x, lean) in [(-3.4f32, 0.42f32), (3.4, -0.42)] {
        let at = Transform::from_xyz(x, 7.6, -0.4).with_rotation(Quat::from_rotation_z(lean));
        let b = kit.geo(beam(hex(0xffd890), 8.0, 1.7), &light, at);
        kit.commands.entity(b).insert(NotShadowCaster);
        kids.push(b);
    }
    (Vec3::new(0.4, 2.9, 12.2), Vec3::new(0.4, 2.36, 0.0), 0.56, hex(0x3a1f8a))
}

pub fn plugin(app: &mut App) {
    app.init_resource::<Trio>();
    crate::rehearsal::prop::<Trio>(app);
    install(app, Mode::ColorTrio, setup, play, (dolls, hud, phones).chain());
}

#[cfg(test)]
impl Trio {
    /// Salta a la elección tras un minijuego, para las capturas.
    pub fn choose_now(&mut self) {
        let n = self.zones.len();
        self.next_special = 1;
        self.arrive(&mut rand::rng());
        self.zones[1][..3].iter_mut().for_each(|p| p.shirt = Shirt::Platinum);
        self.order = (0..n).rev().collect();
        self.at = 0;
        self.go(Step::Pick);
    }

    /// La pregunta con más opciones de texto: a qué rival quitarle uno.
    pub fn rival_now(&mut self) {
        self.choose_now();
        self.go(Step::Rival);
    }

    /// Al jugador 2 le cambian de golpe los puntos y los tríos, para ver cómo reacciona su letrero.
    pub fn bump(&mut self) {
        self.points[1] += 3;
        self.zones[1][3..].iter_mut().for_each(|p| p.shirt = Shirt::Green);
    }

    pub fn score_now(&mut self) {
        self.zones[1].iter_mut().for_each(|p| p.shirt = Shirt::Red);
        self.closer = Some(1);
        self.settle_series();
        self.go(Step::Score);
    }
}

#[cfg(test)]
mod tests {
    use super::Shirt::*;
    use super::*;

    fn zone(shirts: [Shirt; 6], girls: [bool; 6]) -> Zone {
        std::array::from_fn(|k| Person { shirt: shirts[k], girl: girls[k], look: k as u8 })
    }
    const MIXED: [bool; 6] = [true, false, true, false, true, false];

    #[test]
    fn two_trios_close_the_series() {
        let z = zone([Red, Red, Red, Blue, Blue, Blue], MIXED);
        assert_eq!((trio(&z, 0), trio(&z, 1), closed(&z)), (Some(Red), Some(Blue), true));
        let almost = zone([Red, Red, Red, Blue, Blue, Green], MIXED);
        assert!(!closed(&almost) && one_away(&almost) && !one_away(&z));
        assert!(!one_away(&zone([Red, Red, Green, Blue, Blue, Green], MIXED)));
        // Tres de blanco no son un trío.
        let white = zone([White, White, White, Blue, Blue, Blue], MIXED);
        assert!(trio(&white, 0).is_none() && !closed(&white));
    }

    #[test]
    fn every_bonus_scores_what_it_should() {
        let has = |v: &[(String, i32)], name: &str| v.iter().filter(|x| x.0 == name).map(|x| x.1).sum::<i32>();
        // Un trío suelto, sin cerrar.
        let loose = score(&zone([Green, Green, Green, Blue, Red, Red], MIXED), Blue, false);
        assert_eq!(total(&loose), 1);
        // Cerrar: dos tríos y tres puntos más.
        let v = score(&zone([Green, Green, Green, Red, Red, Red], MIXED), Blue, true);
        assert_eq!((total(&v), has(&v, "Cerrar la serie")), (5, 3));
        // Chicas en una fila y mi color en la otra.
        let v = score(&zone([Green, Green, Green, Blue, Blue, Blue], [true, true, true, false, true, false]), Blue, false);
        assert_eq!((has(&v, "Chicas"), has(&v, "Mi color"), total(&v)), (1, 2, 5));
        // Las dos filas de chicos.
        let v = score(&zone([Green, Green, Green, Red, Red, Red], [false; 6]), Blue, true);
        assert_eq!((has(&v, "Chicos"), has(&v, "Todo chicos"), total(&v)), (2, 2, 9));
        // Platino.
        let v = score(&zone([Platinum, Platinum, Platinum, Red, Blue, Red], MIXED), Blue, false);
        assert_eq!((has(&v, "Platino"), total(&v)), (3, 4));
        // Un solo color, solo al cerrar: 2 tríos + 2 × mi color + cerrar + un solo color.
        let all = zone([Blue; 6], MIXED);
        assert_eq!(total(&score(&all, Blue, true)), 2 + 4 + 3 + 5);
        assert_eq!(total(&score(&all, Blue, false)), 2 + 4);
        assert_eq!([0, 1, 2, 3, 4].map(Shirt::of_player), [Blue, Red, Green, Yellow, Purple]);
    }

    #[test]
    fn deals_have_no_trios_and_half_the_newcomers_are_hidden() {
        let mut rng = rand::rng();
        for n in 2..=8 {
            let mut g = Trio::new(&spec::presets()[..n], 3, rand::rng());
            for _ in 0..30 {
                g.deal(n, &mut rng);
                assert!(g.zones.iter().all(|z| trio(z, 0).is_none() && trio(z, 1).is_none()));
            }
            let mut specials = vec![];
            for turn in 1..=TURNS {
                g.arrive(&mut rng);
                assert_eq!((g.turn, g.centre.len()), (turn, n));
                let hidden = g.centre.iter().filter(|s| s.hidden).count();
                let special = g.centre.iter().filter(|s| matches!(s.item, Item::Special(_))).count();
                assert!(hidden == n / 2 || hidden + special == n / 2);
                if special == 1 {
                    specials.push(turn);
                }
            }
            assert!((3..=3).contains(&specials.len()), "{specials:?}");
            assert!(specials.windows(2).all(|w| (4..=5).contains(&(w[1] - w[0]))));
        }
    }

    #[test]
    fn specials_do_their_job() {
        let mut rng = rand::rng();
        let mut g = Trio::new(&spec::presets()[..3], 3, rand::rng());
        g.zones[0] = zone([Red, Red, Green, Blue, Blue, Blue], MIXED);
        let before = g.zones[0];
        g.clean(0, 0, &mut rng);
        assert_eq!(g.zones[0][3..], before[3..], "la otra fila no se toca");
        assert!(trio(&g.zones[0], 0).is_none());
        // Intercambio: la víctima se queda con alguien de blanco.
        g.zones[0] = before;
        g.zones[1] = zone([Yellow, Red, Green, Blue, Blue, Green], MIXED);
        g.steal(1, 1, &mut rng);
        assert_eq!(g.zones[1][1].shirt, White);
        g.settle(0, 2);
        assert_eq!(trio(&g.zones[0], 0), Some(Red));
        assert!(closed(&g.zones[0]) && g.moves == [(Spot::Zone(1, 1), Spot::Zone(0, 2))]);
        // Comodín: el color que cierra, y nunca platino.
        let z = zone([Red, Red, Green, Blue, Blue, Blue], MIXED);
        let k = best_shirt(&z, Green, z[0]);
        assert_eq!(Shirt::PLAIN[k], Red);
        assert!(!Shirt::PLAIN.contains(&Platinum) && !Shirt::PLAIN.contains(&White));
    }

    #[test]
    fn discarding_changes_nothing_and_bots_complete_rows() {
        let mut g = Trio::new(&spec::presets()[..2], 3, rand::rng());
        let before = g.zones[0];
        g.hand = Some((before[1], Spot::Centre(0)));
        g.settle(0, ZONE);
        assert_eq!((g.zones[0], g.moves.len()), (before, 0));
        let z = zone([Red, Red, Green, Blue, Yellow, Green], MIXED);
        assert_eq!(best_spot(&z, Purple, Person { shirt: Red, girl: true, look: 0 }).0, 2);
        assert_eq!(worst_row(&z), 1);
    }

    #[test]
    fn colours_follow_their_odds() {
        let mut rng = rand::rng();
        let all: Vec<Shirt> = (0..20_000).map(|_| Shirt::random(&mut rng)).collect();
        let share = |s: Shirt| all.iter().filter(|x| **x == s).count() as f32 / 200.0;
        assert!((share(Platinum) - 5.0).abs() < 1.0);
        assert!(Shirt::PLAIN.iter().all(|s| (share(*s) - 19.0).abs() < 1.6));
        assert_eq!(share(White), 0.0);
    }
}
