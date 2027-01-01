//! Gira mundial: diez rondas por el mapa, con cartas de movimiento, transportes y tiendas.
//! Gana quien vuelva a casa con más fotos.

use std::collections::HashMap;
use std::f32::consts::{PI, TAU};

use bevy::light::NotShadowCaster;
use bevy::prelude::*;
use rand::Rng;
use rand::seq::{IndexedRandom, SliceRandom};

use super::globe_life::{self as life, live};
use super::globe_map::{self as globe, COUNTRIES, Place, TOPICS, WORLD, map};
use super::{globe_atlas as atlas, globe_sights as sights};
use super::*;
use crate::minigames::{Actor, burst};
use crate::network::{PhoneView, PhoneViews, Section};
use crate::props;
use crate::sky::{self, Look, Mood};
use crate::surface::Surface;
use crate::textures::{Painter, grain};
use crate::ui::world::WorldLabel;

pub const ROUNDS: usize = 10;
/// Rondas de prórroga, como mucho.
const EXTRA: usize = 10;
const HAND: usize = 5;
const FARE: i64 = 5;
const PHOTO: i64 = 10;
/// Por puesto en el minijuego; del cuarto en adelante, una moneda.
const PRIZES: [i64; 3] = [10, 5, 3];

pub fn prize(place: usize) -> i64 {
    PRIZES.get(place - 1).copied().unwrap_or(1)
}

// ---------------------------------------------------------------- Reglas

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Card {
    /// Boca abajo: nadie sabe si mueve 1, 2 o 3.
    Normal(u8),
    /// 4, 5 o 6, a la vista.
    Train(u8),
    /// De 3 a 8, a suertes.
    Balloon,
    /// 1, 2 o 3, a elegir.
    Taxi,
    /// 8 casillas.
    Copter,
    /// A cualquier aeropuerto.
    Plane,
    /// Directo a un destino activo.
    Super,
}

impl Card {
    fn price(self) -> i64 {
        match self {
            Card::Normal(_) => 0,
            Card::Train(_) | Card::Balloon => 5,
            Card::Taxi | Card::Copter | Card::Plane => 10,
            Card::Super => 20,
        }
    }

    fn name(self) -> String {
        match self {
            Card::Normal(_) => "Carta".into(),
            Card::Train(k) => format!("Tren {k}"),
            Card::Balloon => "Globo".into(),
            Card::Taxi => "Taxi".into(),
            Card::Copter => "Helicóptero".into(),
            Card::Plane => "Avión".into(),
            Card::Super => "Supercarta".into(),
        }
    }

    fn text(self) -> &'static str {
        match self {
            Card::Normal(_) => "de 1 a 3",
            Card::Train(_) => "avanza eso",
            Card::Balloon => "de 3 a 8",
            Card::Taxi => "1, 2 o 3: eliges",
            Card::Copter => "8 casillas",
            Card::Plane => "a un aeropuerto",
            Card::Super => "a un destino",
        }
    }

    fn icon(self) -> &'static str {
        match self {
            Card::Normal(_) => "?",
            Card::Train(_) => "🚂",
            Card::Balloon => "🎈",
            Card::Taxi => "🚕",
            Card::Copter => "🚁",
            Card::Plane => "✈️",
            Card::Super => "⭐",
        }
    }

    fn color(self) -> Color {
        match self {
            Card::Normal(_) => hex(0x4b3fb8),
            Card::Train(_) => hex(0xa8432c),
            Card::Balloon => hex(0xe0568a),
            Card::Taxi => hex(0xc98a08),
            Card::Copter => hex(0x18906e),
            Card::Plane => hex(0x2374d8),
            Card::Super => hex(0xd6249a),
        }
    }

    /// Celda de la carta; `shop` enseña el precio.
    fn cell(self, shop: bool) -> Cell {
        let mut c = Cell::new(self.name()).icon(self.icon()).color(self.color());
        c.sub = if shop { format!("{} · {} monedas", self.text(), self.price()) } else { self.text().into() };
        c.back = matches!(self, Card::Normal(_));
        c
    }

    fn normal(rng: &mut impl Rng) -> Self {
        Card::Normal(rng.random_range(1..=3))
    }

    /// Los seis transportes, con el tren a suertes.
    fn vehicles(rng: &mut impl Rng) -> [Card; 6] {
        [Card::Train(rng.random_range(4..=6)), Card::Balloon, Card::Taxi, Card::Copter, Card::Plane, Card::Super]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    Ufo,
    Fleet,
    Thief,
    Snatch,
    Toll,
    Gift,
    Presents,
    Share,
    Balloons,
    Tornado,
    Belly,
    Meeting,
}

impl Event {
    pub const ALL: [Event; 12] = [
        Event::Ufo, Event::Fleet, Event::Thief, Event::Snatch, Event::Toll, Event::Gift, Event::Presents, Event::Share, Event::Balloons,
        Event::Tornado, Event::Belly, Event::Meeting,
    ];

    fn name(self) -> &'static str {
        match self {
            Event::Ufo => "¡Un ovni!",
            Event::Fleet => "¡Flota de ovnis!",
            Event::Thief => "¡Al ladrón!",
            Event::Snatch => "Atrapacartas",
            Event::Toll => "Cobro de monedas",
            Event::Gift => "Regalo de monedas",
            Event::Presents => "¡Hora de los regalos!",
            Event::Share => "Reparto",
            Event::Balloons => "Lluvia de globos",
            Event::Tornado => "¡Tornado!",
            Event::Belly => "Dolor de barriga",
            Event::Meeting => "Punto de encuentro",
        }
    }

    /// Algunos solo salen en ciertas rondas.
    fn fits(self, round: usize) -> bool {
        match self {
            Event::Share => round >= 7,
            Event::Belly => (4..=6).contains(&round),
            _ => true,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Traveller {
    pub at: usize,
    pub coins: i64,
    pub cards: Vec<Card>,
    /// (país, categoría) de cada recuerdo.
    pub photos: Vec<(usize, usize)>,
    /// Pierde el próximo turno.
    ill: bool,
}

/// Todo lo que cuenta de la partida, sin nada que ver con cómo se dibuja.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tour {
    pub people: Vec<Traveller>,
    pub round: usize,
    /// Categoría de los tres destinos en juego.
    pub topic: usize,
    /// País y si ya se ha visitado.
    pub targets: Vec<(usize, bool)>,
    /// La primera foto de la prórroga vale por dos y termina la partida.
    pub over: bool,
}

impl Tour {
    fn new(n: usize, rng: &mut impl Rng) -> Self {
        let start = map().iter().position(|n| n.place == Place::Start).unwrap_or(0);
        let people = (0..n).map(|_| Traveller { at: start, coins: 10, cards: (0..HAND).map(|_| Card::normal(rng)).collect(), photos: vec![], ill: false }).collect();
        let mut t = Self { people, round: 1, topic: rng.random_range(0..3), ..default() };
        t.draw(rng);
        t
    }

    pub fn overtime(&self) -> bool {
        self.round > ROUNDS
    }

    /// Tres destinos nuevos de otra categoría, lejos de donde ya hay gente.
    fn draw(&mut self, rng: &mut impl Rng) {
        if !self.targets.is_empty() {
            self.topic = (self.topic + rng.random_range(1..3)) % TOPICS.len();
        }
        let old: Vec<usize> = self.targets.iter().map(|t| t.0).collect();
        let mut all: Vec<usize> = (0..COUNTRIES).collect();
        all.shuffle(rng);
        all.sort_by_key(|c| old.contains(c) || self.people.iter().any(|p| p.at == globe::country_node(*c)));
        self.targets = all[..3].iter().map(|c| (*c, false)).collect();
    }

    /// Países que aún dan foto.
    fn open(&self) -> Vec<usize> {
        self.targets.iter().filter(|t| !t.1).map(|t| t.0).collect()
    }

    fn active(&self, c: usize) -> bool {
        self.targets.contains(&(c, false))
    }

    /// Compra la foto del país donde está. En la prórroga vale por dos y se acaba.
    fn photograph(&mut self, who: usize) -> Option<(usize, usize)> {
        let Place::Country(c) = map()[self.people[who].at].place else { return None };
        if !self.active(c) || self.people[who].coins < PHOTO {
            return None;
        }
        self.targets.iter_mut().filter(|t| t.0 == c).for_each(|t| t.1 = true);
        let p = &mut self.people[who];
        p.coins -= PHOTO;
        p.photos.push((c, self.topic));
        if self.overtime() {
            self.people[who].photos.push((c, self.topic));
            self.over = true;
        }
        Some((c, self.topic))
    }

    /// Monedas por el minijuego. Devuelve lo que gana cada cual.
    fn reward(&mut self, places: &[usize]) -> Vec<i64> {
        let v: Vec<i64> = places.iter().map(|p| prize(*p)).collect();
        self.people.iter_mut().zip(&v).for_each(|(p, c)| p.coins += c);
        v
    }

    /// Uno contra todos: 15 para quien va solo o 5 para cada rival.
    fn versus(&mut self, solo: usize, places: &[usize]) -> bool {
        let won = places[solo] == 1 && places.iter().enumerate().any(|(i, p)| i != solo && *p != 1);
        for (i, p) in self.people.iter_mut().enumerate() {
            p.coins += if won && i == solo { 15 } else if !won && i != solo { 5 } else { 0 };
        }
        won
    }

    /// Gasta la carta; con la mano vacía, cinco nuevas.
    fn spend(&mut self, who: usize, k: usize, rng: &mut impl Rng) -> Card {
        let hand = &mut self.people[who].cards;
        let c = hand.remove(k);
        self.refill(who, rng);
        c
    }

    fn refill(&mut self, who: usize, rng: &mut impl Rng) {
        let hand = &mut self.people[who].cards;
        if hand.is_empty() {
            hand.extend((0..HAND).map(|_| Card::normal(rng)));
        }
    }

    fn buy(&mut self, who: usize, card: Card) -> bool {
        let p = &mut self.people[who];
        let ok = p.coins >= card.price();
        if ok {
            p.coins -= card.price();
            p.cards.push(card);
        }
        ok
    }

    /// Aplica un suceso. Devuelve a quién ha tocado y qué se cuenta de ello.
    fn event(&mut self, e: Event, who: usize, name: impl Fn(usize) -> String, rng: &mut impl Rng) -> (Option<usize>, String) {
        let n = self.people.len();
        let me = name(who);
        let rival = (who + rng.random_range(1..n)) % n;
        let any = rng.random_range(0..n);
        let (r, a) = (name(rival), name(any));
        match e {
            Event::Ufo => {
                let (x, y) = (self.people[who].at, self.people[rival].at);
                (self.people[who].at, self.people[rival].at) = (y, x);
                (Some(rival), format!("{me} y {r} se cambian el sitio"))
            }
            Event::Fleet => {
                // Todos acaban donde estaba otro.
                let at: Vec<usize> = self.people.iter().map(|p| p.at).collect();
                let k = rng.random_range(1..n);
                self.people.iter_mut().enumerate().for_each(|(i, p)| p.at = at[(i + k) % n]);
                (None, "¡Todo el mundo cambia de sitio!".into())
            }
            Event::Thief => {
                let (stolen, kept): (Vec<Card>, Vec<Card>) = self.people[rival].cards.iter().partition(|c| !matches!(c, Card::Normal(_)));
                self.people[rival].cards = kept;
                self.refill(rival, rng);
                let text = if stolen.is_empty() { format!("{r} no llevaba ningún transporte: ¡chasco!") } else { format!("{me} le roba a {r} {}", plural(stolen.len(), "transporte")) };
                self.people[who].cards.extend(stolen);
                (Some(rival), text)
            }
            Event::Snatch => {
                let k = rng.random_range(0..self.people[rival].cards.len());
                let c = self.spend(rival, k, rng);
                self.people[who].cards.push(c);
                (Some(rival), format!("{me} le quita una carta a {r}"))
            }
            Event::Toll => {
                let lost = self.people[any].coins.min(5);
                self.people[any].coins -= lost;
                (Some(any), format!("{a} paga {}", coins(lost)))
            }
            Event::Gift => {
                let got = self.people[rival].coins.min(10);
                self.people[rival].coins -= got;
                self.people[who].coins += got;
                (Some(rival), format!("{r} le da {} a {me}", coins(got)))
            }
            Event::Presents => {
                let mut total = 0;
                for i in (0..n).filter(|i| *i != who) {
                    let v = rng.random_range(1..=6).min(self.people[i].coins);
                    self.people[i].coins -= v;
                    total += v;
                }
                self.people[who].coins += total;
                (Some(who), format!("Entre todos le dan {} a {me}", coins(total)))
            }
            Event::Share => {
                let all: i64 = self.people.iter().map(|p| p.coins).sum();
                let each = all / n as i64;
                self.people.iter_mut().for_each(|p| p.coins = each);
                (None, format!("Se junta todo y toca a {} por cabeza", coins(each)))
            }
            Event::Balloons => {
                self.people[any].cards.iter_mut().for_each(|c| *c = Card::Balloon);
                (Some(any), format!("Todas las cartas de {a} se vuelven globos"))
            }
            Event::Tornado => {
                let to = rng.random_range(0..map().len());
                self.people[any].at = to;
                (Some(any), format!("{a} sale volando y cae en {}", map()[to].place.label()))
            }
            Event::Belly => {
                self.people[any].ill = true;
                (Some(any), format!("{a} pierde su próximo turno"))
            }
            Event::Meeting => {
                let to = self.people[any].at;
                self.people.iter_mut().for_each(|p| p.at = to);
                (Some(any), format!("¡Todos con {a}!"))
            }
        }
    }

    fn score(&self, i: usize) -> (usize, i64) {
        (self.people[i].photos.len(), self.people[i].coins)
    }

    fn last(&self) -> usize {
        (0..self.people.len()).min_by_key(|i| (self.score(*i), std::cmp::Reverse(*i))).unwrap_or(0)
    }

    fn finale(&self) -> Finale {
        let scores: Vec<(usize, i64)> = (0..self.people.len()).map(|i| self.score(i)).collect();
        Finale { places: places_by(&scores), details: scores.iter().map(|(p, c)| format!("{} y {}", plural(*p, "foto"), coins(*c))).collect() }
    }

    // ---- Lo que piensa la CPU

    /// Lo bueno que es acabar en una casilla.
    fn worth(&self, who: usize, node: usize) -> f32 {
        let p = &self.people[who];
        let rich = p.coins >= PHOTO;
        if let Place::Country(c) = map()[node].place
            && self.active(c)
            && rich
        {
            return 100.0;
        }
        let far = self.open().iter().map(|c| globe::distances(globe::country_node(*c))[node]).min().unwrap_or(0) as f32;
        let perk = match map()[node].place {
            Place::Job | Place::Versus => if rich { 3.0 } else { 9.0 },
            Place::Train | Place::Start => 4.0,
            Place::Surprise => 2.5,
            Place::Shop | Place::Country(_) if rich => 3.0,
            Place::Airport(_) | Place::Port(_) if rich => 3.5,
            _ => 1.0,
        };
        perk - far * if rich { 2.0 } else { 0.8 }
    }

    /// Mejor sitio al que se llega con esos pasos, y por dónde se empieza.
    fn best_walk(&self, who: usize, prev: Option<usize>, steps: usize) -> (f32, usize) {
        // De lejos basta con mirar unos pocos caminos por salida.
        let all = globe::walks(self.people[who].at, prev, steps);
        let mut ends: HashMap<usize, f32> = HashMap::new();
        all.iter()
            .map(|w| (*ends.entry(w[steps - 1]).or_insert_with(|| self.worth(who, w[steps - 1])), w[0]))
            .max_by(|a, b| a.0.total_cmp(&b.0))
            .unwrap_or((0.0, 0))
    }

    fn bot_card(&self, who: usize) -> usize {
        let p = &self.people[who];
        let mean = |r: std::ops::RangeInclusive<usize>| {
            let n = r.clone().count() as f32;
            r.map(|k| self.best_walk(who, None, k).0).sum::<f32>() / n
        };
        let worth = |c: Card| match c {
            Card::Normal(_) => mean(1..=3),
            Card::Train(k) => self.best_walk(who, None, k as usize).0,
            Card::Balloon => mean(3..=8) - 1.0,
            Card::Taxi => (1..=3).map(|k| self.best_walk(who, None, k).0).fold(f32::MIN, f32::max) - 1.0,
            Card::Copter => self.best_walk(who, None, 8).0 - 1.0,
            Card::Plane => globe::airports().into_iter().map(|a| self.worth(who, a)).fold(f32::MIN, f32::max) - 2.0,
            Card::Super => if p.coins >= PHOTO { 90.0 } else { -50.0 },
        };
        (0..p.cards.len()).max_by(|a, b| worth(p.cards[*a]).total_cmp(&worth(p.cards[*b]))).unwrap_or(0)
    }

    /// Qué compra la CPU: solo si después le queda para una foto.
    fn bot_shop(&self, who: usize, offer: &[Card]) -> Option<usize> {
        let p = &self.people[who];
        (0..offer.len()).filter(|k| p.cards.len() < 8 && p.coins >= offer[*k].price() + PHOTO).max_by_key(|k| offer[*k].price())
    }

    /// ¿Merece la pena pagar por saltar de aquí a otro aeropuerto o puerto?
    fn bot_trip(&self, who: usize, to: &[usize]) -> Option<usize> {
        let here = self.worth(who, self.people[who].at);
        let best = (0..to.len()).max_by(|a, b| self.worth(who, to[*a]).total_cmp(&self.worth(who, to[*b])))?;
        (self.people[who].coins >= FARE + PHOTO && self.worth(who, to[best]) > here + 7.0).then_some(best)
    }
}

fn coins(v: i64) -> String {
    plural(v.max(0) as usize, "moneda")
}

// ---------------------------------------------------------------- Partida

#[derive(Clone, Copy, Debug, PartialEq, Default)]
enum Step {
    #[default]
    Intro,
    Targets,
    Overtime,
    Choose,
    Launch,
    Prizes,
    Turn,
    Card,
    Taxi,
    Plane,
    Super,
    Number,
    Walk,
    Fork,
    Flight,
    Land,
    Photo,
    Shop,
    Trip,
    Job,
    Surprise,
    Event,
    /// Un cartel a la vista antes de pasar al siguiente.
    Pause,
    Over,
}

/// En qué se viaja.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ride {
    Train,
    Balloon,
    Taxi,
    Copter,
    Plane,
    Ship,
    Super,
}

/// Camino de un avatar: puntos a la misma distancia, y cuánto tarda en recorrerlos.
#[derive(Clone, Debug)]
struct Motion {
    path: Vec<Vec3>,
    t: f32,
    dur: f32,
    /// Por los aires y sin vehículo: dando tumbos.
    tossed: bool,
}

impl Motion {
    /// Dónde está y hacia dónde va. Los viajes largos arrancan y frenan con calma.
    fn now(&self) -> (Vec3, Vec3) {
        let k = (self.t / self.dur).clamp(0.0, 1.0);
        globe::along(&self.path, if self.dur > 1.4 { atlas::smooth(0.0, 1.0, k) } else { k })
    }
}

#[derive(Resource, Default)]
pub struct Game {
    pub tour: Tour,
    step: Step,
    t: f32,
    /// Adónde se sigue después de enseñar los destinos.
    resume: Step,
    order: Vec<usize>,
    turn: usize,
    steps: usize,
    prev: Option<usize>,
    options: Vec<usize>,
    shop: Vec<Card>,
    events: Vec<Event>,
    offer: Vec<MinigameId>,
    game: Option<MinigameId>,
    versus: bool,
    motion: Vec<Option<Motion>>,
    ride: Option<Ride>,
    /// Cifra gigante: lo que mueve la carta o la ruleta del trabajillo.
    big: Option<String>,
    photo: Option<(usize, usize, usize)>,
    pause: f32,
    art: HashMap<Place, Handle<Surface>>,
    rose: Option<Handle<StandardMaterial>>,
}

impl Game {
    fn go(&mut self, s: Step) {
        (self.step, self.t) = (s, 0.0);
    }

    fn who(&self) -> usize {
        self.order.get(self.turn).copied().unwrap_or(0)
    }

    fn rest(&mut self, seconds: f32) {
        self.pause = seconds;
        self.go(Step::Pause);
    }

    fn still(&self) -> bool {
        self.motion.iter().all(Option::is_none)
    }

    /// Lleva a alguien a otra casilla por un camino.
    fn send(&mut self, i: usize, to: usize, mut path: Vec<Vec3>, dur: f32, tossed: bool) {
        let from = self.tour.people[i].at;
        if tossed {
            // Sale de su hueco en la casilla, no del centro.
            let (off, n) = (self.place(i, from), path.len() as f32 - 1.0);
            path.iter_mut().enumerate().for_each(|(k, p)| *p += off * (1.0 - k as f32 / n));
        }
        self.tour.people[i].at = to;
        self.motion[i] = (from != to).then_some(Motion { path, t: 0.0, dur, tossed });
    }

    /// Hueco de cada cual cuando comparten casilla.
    fn place(&self, i: usize, node: usize) -> Vec3 {
        let here: Vec<usize> = (0..self.tour.people.len()).filter(|k| self.tour.people[*k].at == node && self.motion[*k].is_none()).collect();
        if here.len() < 2 {
            return Vec3::ZERO;
        }
        let k = here.iter().position(|k| *k == i).unwrap_or(0) as f32;
        let a = k / here.len() as f32 * TAU + 0.5;
        Vec3::new(a.cos(), 0.0, a.sin()) * if here.len() > 4 { 0.56 } else { 0.4 }
    }

    fn tune(&self) -> Tune {
        if self.tour.overtime() { Tune::WorldTourOvertime } else { Tune::WorldTour }
    }
}

const SCALE: f32 = 0.62;
const FOV: f32 = 0.6;
/// El mundo entero, por encima de la barra del marcador.
const WIDE: (Vec3, Vec3) = (Vec3::new(1.5, 59.5, 36.6), Vec3::new(1.5, 0.0, 2.3));
/// Lo que dura el vuelo de presentación, y cuándo deja paso al plano general.
const INTRO: (f32, f32) = (10.0, 7.6);

fn follow(at: Vec3) -> (Vec3, Vec3) {
    (at + Vec3::new(0.0, 9.0, 9.0), at + Vec3::new(0.0, 0.6, 0.5))
}

/// Con una pregunta abierta: quien contesta queda en la mitad de arriba.
fn above(at: Vec3) -> (Vec3, Vec3) {
    (at + Vec3::new(0.0, 11.0, 11.6), at + Vec3::new(0.0, 0.0, 0.3))
}

/// Dónde se posa para la foto: delante del monumento, a un lado.
fn pose(c: usize) -> Vec3 {
    // En Alemania, a la derecha: a la izquierda está la Salida, casi siempre llena.
    let p = globe::monument_at(c) + Vec2::new(if c == 0 { 1.0 } else { -1.0 }, 1.75);
    let y = atlas::height(p).max(0.1);
    let near = (0..map().len()).filter(|i| map()[*i].at.distance(p) < globe::TILE).map(|i| globe::floor(i).y).fold(y, f32::max);
    Vec3::new(p.x, near, p.y)
}

/// El vuelo de presentación: de las Rocosas al Amazonas, África, el Himalaya y Japón.
fn grand_tour() -> &'static [Vec3] {
    static TOUR: std::sync::OnceLock<Vec<Vec3>> = std::sync::OnceLock::new();
    TOUR.get_or_init(|| {
        let way = [((-128.0f32, 53.0f32), 3.4f32), ((-102.0, 45.0), 3.8), ((-78.0, 24.0), 3.4), ((-52.0, 1.0), 3.6), ((-16.0, 8.0), 3.2), ((14.0, 21.0), 3.4), ((38.0, 36.0), 3.8), ((70.0, 22.0), 4.0), ((100.0, 27.0), 4.4), ((128.0, 38.0), 4.6), ((160.0, 44.0), 6.0)];
        let pts: Vec<Vec3> = way.iter().map(|(d, y)| { let p = atlas::project(*d); Vec3::new(p.x, *y, p.y) }).collect();
        globe::curve(&pts, 120)
    })
}

fn play(mut s: Stage, mut g: ResMut<Game>) {
    let dt = s.time.delta_secs();
    g.t += dt;
    let first = g.t <= dt * 1.5;
    let n = s.n();
    let who = g.who();
    let pressed = s.presses();
    let bot = s.bot(who);
    let rng = &mut rand::rng();
    for m in &mut g.motion {
        if let Some(x) = m {
            x.t += dt;
            if x.t >= x.dur {
                *m = None;
            }
        }
    }
    if let Some(o) = s.back() {
        let places: Vec<usize> = o.iter().map(|o| o.place).collect();
        if std::mem::take(&mut g.versus) {
            let won = g.tour.versus(who, &places);
            let text = if won { "Se lleva 15 monedas" } else { "Cada rival se lleva 5 monedas" };
            s.say(Some(who), if won { format!("¡{} puede con todos!", s.name(who)) } else { "¡Gana el grupo!".into() }, text, if won { MINT } else { CORAL }, 3.4);
            s.sound(if won { Sfx::Good } else { Sfx::Bad });
            g.rest(3.4);
        } else {
            let prize = g.tour.reward(&places);
            g.order = crate::minigames::ranking(&o);
            g.turn = 0;
            let list: Vec<String> = g.order.iter().take(4).map(|i| format!("{} +{}", s.name(*i), prize[*i])).collect();
            s.say(Some(g.order[0]), "¡Monedas para todos!", format!("{}. Se juega en este orden", list.join(", ")), GOLD, 4.0);
            s.sound(Sfx::Good);
            g.go(Step::Prizes);
        }
        return;
    }
    match g.step {
        Step::Intro => {
            if first {
                s.say(None, "Gira mundial", "Consigue 10 monedas, llega a un destino y hazte la foto. ¡Gana quien tenga más!", hex(0x1583b5), 7.4);
            }
            // La cámara persigue a la avioneta y, al final, sube a ver el mundo entero.
            if g.t < INTRO.1 {
                let (p, d) = globe::along(grand_tour(), g.t / INTRO.1);
                s.rig.speed = 3.4;
                s.rig.aim(p + Vec3::new(-d.x * 6.5, 4.6, 6.2 - d.z * 2.0), p + d.with_y(0.0) * 3.5 + Vec3::Y * 0.5, FOV);
            } else {
                s.rig.speed = 1.5;
                s.rig.aim(WIDE.0, WIDE.1, FOV);
            }
            if g.t > INTRO.0 {
                g.resume = Step::Choose;
                g.go(Step::Targets);
            }
        }
        Step::Targets => {
            if first {
                s.rig.speed = 2.2;
                s.rig.aim(WIDE.0, WIDE.1, FOV);
                let names: Vec<&str> = g.tour.targets.iter().map(|t| WORLD[t.0].name).collect();
                s.say(None, format!("Destinos: {}", TOPICS[g.tour.topic]), format!("{}, {} y {}. La foto cuesta 10 monedas", names[0], names[1], names[2]), hex(0xd8701a), 4.6);
                s.sound(Sfx::Bell);
            }
            if g.t > 4.8 {
                let r = g.resume;
                g.go(r);
            }
        }
        Step::Overtime => {
            if first {
                s.say(None, "¡Prórroga!", "La primera foto vale por dos y termina la partida", hex(0xd6249a), 4.4);
                s.sound(Sfx::Fanfare);
                s.party.tune = g.tune();
                s.rig.aim(WIDE.0, WIDE.1, FOV);
            }
            if g.t > 4.6 {
                g.go(Step::Choose);
            }
        }
        Step::Choose => {
            if first {
                s.party.tune = g.tune();
                if g.tour.round >= 8 {
                    let last = g.tour.last();
                    g.offer = s.ask_minigame(last, "Quien va último decide a qué se juega");
                } else {
                    s.say(None, if g.tour.overtime() { format!("Prórroga, ronda {}", g.tour.round - ROUNDS) } else { format!("Ronda {}", g.tour.round) }, "¡Primero, un minijuego!", VIOLET, 2.4);
                }
            }
            let id = match s.answer() {
                Some(k) => Some(g.offer[k]),
                None => (g.tour.round < 8 && g.t > 2.4).then(|| s.any(Filter::Everyone)),
            };
            if let Some(id) = id {
                g.game = Some(id);
                g.go(Step::Launch);
            }
        }
        Step::Launch => {
            if let Some(id) = g.game.take() {
                let roles = g.versus.then_some((who, (who + 1) % n));
                s.launch(id, roles);
            }
        }
        Step::Prizes => {
            if g.t > 4.2 {
                g.go(Step::Turn);
            }
        }
        Step::Turn => {
            if first {
                g.big = None;
                g.ride = None;
                g.prev = None;
                s.party.tune = g.tune();
                s.rig.speed = 2.6;
                let (e, l) = above(globe::floor(g.tour.people[who].at));
                s.rig.aim(e, l, FOV);
                if g.tour.people[who].ill {
                    g.tour.people[who].ill = false;
                    s.say(Some(who), "¡Ay, la barriga!", format!("{} descansa este turno", s.name(who)), GREY, 2.6);
                    s.sound(Sfx::Bad);
                    g.rest(2.6);
                    return;
                }
                s.say(Some(who), format!("Turno de {}", s.name(who)), if bot { "Está mirando sus cartas" } else { "Elige una carta para moverte" }, tint(who), 3.0);
            }
            if g.t > 1.0 {
                let p = &g.tour.people[who];
                let cells = p.cards.iter().map(|c| c.cell(false)).collect();
                let k = if bot { g.tour.bot_card(who) } else { 0 };
                let cols = if p.cards.len() > 4 { 3 } else { 2 };
                let ask = Ask::new(who, "Elige una carta", goals(&g.tour), cells, k).look("cartas", cols).stats(stats(&g.tour, who)).extra(vec![targets(&g.tour)]);
                s.ask(ask);
                g.go(Step::Card);
            }
        }
        Step::Card => {
            let Some(k) = s.answer() else { return };
            let card = g.tour.spend(who, k, rng);
            s.sound(Sfx::Pop);
            match card {
                Card::Normal(k) => (g.steps, g.ride) = (k as usize, None),
                Card::Train(k) => (g.steps, g.ride) = (k as usize, Some(Ride::Train)),
                Card::Balloon => (g.steps, g.ride) = (rng.random_range(3..=8), Some(Ride::Balloon)),
                Card::Copter => (g.steps, g.ride) = (8, Some(Ride::Copter)),
                Card::Taxi => {
                    g.ride = Some(Ride::Taxi);
                    let k = (1..=3).max_by(|a, b| g.tour.best_walk(who, None, *a).0.total_cmp(&g.tour.best_walk(who, None, *b).0)).unwrap_or(1);
                    let cells = (1..=3).map(|k| Cell::new(plural(k, "casilla")).icon(k.to_string()).color(Card::Taxi.color())).collect();
                    s.ask(Ask::new(who, "¿Adónde vamos?", "El taxi te lleva 1, 2 o 3 casillas", cells, k - 1));
                    return g.go(Step::Taxi);
                }
                Card::Plane => {
                    g.options = globe::airports();
                    let k = (0..3).max_by(|a, b| g.tour.worth(who, g.options[*a]).total_cmp(&g.tour.worth(who, g.options[*b]))).unwrap_or(0);
                    let cells = g.options.iter().map(|a| place_cell(&g.tour, *a)).collect();
                    s.ask(Ask::new(who, "Elige aeropuerto", "El avión te deja en la pista", cells, k));
                    return g.go(Step::Plane);
                }
                Card::Super => {
                    g.options = g.tour.open().into_iter().map(globe::country_node).collect();
                    let cells = g.options.iter().map(|a| place_cell(&g.tour, *a)).collect();
                    s.ask(Ask::new(who, "¿A qué destino?", goals(&g.tour), cells, 0));
                    return g.go(Step::Super);
                }
            }
            g.go(Step::Number);
        }
        Step::Taxi => {
            if let Some(k) = s.answer() {
                g.steps = k + 1;
                g.go(Step::Number);
            }
        }
        Step::Plane | Step::Super => {
            if let Some(k) = s.answer() {
                let (from, to) = (g.tour.people[who].at, g.options[k]);
                let ride = if g.step == Step::Plane { Ride::Plane } else { Ride::Super };
                fly_to(&mut s, &mut g, who, from, to, ride);
            }
        }
        Step::Number => {
            if first {
                g.big = Some(g.steps.to_string());
                let (e, l) = follow(globe::floor(g.tour.people[who].at));
                s.rig.aim(e, l, FOV);
                s.sound(if g.ride.is_some() { Sfx::Go } else { Sfx::Dice });
                if g.ride == Some(Ride::Train) {
                    s.sound(Sfx::Train);
                }
            }
            if g.t > 1.2 {
                g.go(Step::Walk);
            }
        }
        Step::Walk => {
            if let Some(Some(m)) = g.motion.get(who) {
                let (e, l) = follow(m.now().0.with_y(0.5));
                s.rig.aim(e, l, FOV);
                return;
            }
            let at = g.tour.people[who].at;
            if g.steps == 0 {
                g.big = None;
                return g.go(Step::Land);
            }
            g.big = Some(g.steps.to_string());
            g.options = globe::exits(at, g.prev);
            if g.options.len() == 1 {
                let to = g.options[0];
                advance(&mut s, &mut g, who, to);
            } else {
                let (_, to) = g.tour.best_walk(who, g.prev, g.steps);
                if bot {
                    // La CPU no se para en cada cruce: ya sabe por dónde va.
                    return advance(&mut s, &mut g, who, to);
                }
                // A quien se le acabe el tiempo le lleva la CPU por el mejor camino.
                let k = g.options.iter().position(|o| *o == to).unwrap_or(0);
                let cells = g.options.iter().map(|o| fork_cell(&g.tour, at, *o)).collect();
                let title = if g.steps == 1 { "Te queda 1 casilla".to_string() } else { format!("Te quedan {} casillas", g.steps) };
                let ask = Ask::new(who, title, "¿Por dónde sigues?", cells, k).look("lista", 1).stats(stats(&g.tour, who)).extra(vec![targets(&g.tour)]);
                s.ask(ask);
                let (e, l) = above(globe::floor(at));
                s.rig.aim(e, l, FOV);
                g.go(Step::Fork);
            }
        }
        Step::Fork => {
            if let Some(k) = s.answer() {
                let to = g.options[k];
                g.go(Step::Walk);
                advance(&mut s, &mut g, who, to);
            }
        }
        Step::Flight => {
            if let Some(Some(m)) = g.motion.get(who) {
                let (p, d) = m.now();
                s.rig.aim(p + Vec3::new(-d.x * 4.5, 5.4, 8.4 - d.z * 1.5), p + d.with_y(0.0) * 2.4 - Vec3::Y * 0.3, FOV);
            } else {
                s.sound(Sfx::Land);
                let (e, l) = follow(globe::floor(g.tour.people[who].at));
                s.rig.aim(e, l, FOV);
                g.ride = None;
                // Quien paga el billete ya ha usado la casilla: su turno acaba al llegar.
                if g.pause > 0.0 { g.rest(1.2) } else { g.go(Step::Land) }
            }
        }
        Step::Land => {
            if first {
                g.ride = None;
                g.pause = 0.0;
            }
            if g.t > 0.4 {
                land(&mut s, &mut g, who);
            }
        }
        Step::Photo => {
            let Some((who, c, topic)) = g.photo else { return g.rest(0.1) };
            if first {
                let m = globe::monument_at(c);
                let m = Vec3::new(m.x, atlas::height(m), m.y);
                // De frente, a ras de suelo: quien posa delante y el monumento detrás.
                s.rig.speed = 2.4;
                // Castillo, Cristo, rascacielos, baobabs y alminar piden un paso atrás.
                let (back, up) = if matches!(c, 0 | 2 | 5 | 8 | 9) { (9.4, 1.38) } else { (8.0, 1.08) };
                s.rig.aim(m + Vec3::new(0.7, 2.7, back), m + Vec3::new(-0.15, up, 0.4), 0.58);
                s.party.tune = Tune::Photo;
                let extra = if g.tour.over { ". ¡Y una foto extra!" } else { "" };
                s.say(Some(who), format!("¡Foto en {}!", WORLD[c].name), format!("{}{extra}", WORLD[c].souvenirs[topic]), MINT, 5.6);
                s.buzz(who, Haptic::Good);
            }
            if g.t >= 2.0 && g.t - dt < 2.0 {
                s.sound(Sfx::Shutter);
                burst_here(&mut s, pose(c) + Vec3::Y * 1.5, GOLD);
                // Un pelín más cerca después del disparo.
                let look = s.rig.look;
                let eye = look + (s.rig.eye - look) * 0.93;
                (s.rig.speed, s.rig.eye) = (0.7, eye);
            }
            if g.t > 5.6 {
                g.photo = None;
                s.party.tune = g.tune();
                if g.tour.over { g.go(Step::Over) } else { g.rest(0.1) }
            }
        }
        Step::Shop => {
            if let Some(k) = s.answer() {
                if let Some(card) = g.shop.get(k).copied()
                    && g.tour.buy(who, card)
                {
                    s.say(Some(who), format!("¡{} compra {}!", s.name(who), card.name()), format!("Le quedan {}", coins(g.tour.people[who].coins)), card.color(), 2.2);
                    s.sound(Sfx::Good);
                    g.rest(2.2);
                } else {
                    g.rest(0.2);
                }
            }
        }
        Step::Trip => {
            if let Some(k) = s.answer() {
                if k >= g.options.len() {
                    return g.rest(0.2);
                }
                let (from, to) = (g.tour.people[who].at, g.options[k]);
                g.tour.people[who].coins -= FARE;
                g.pause = 1.0;
                let ship = matches!(map()[from].place, Place::Port(_));
                fly_to(&mut s, &mut g, who, from, to, if ship { Ride::Ship } else { Ride::Plane });
            }
        }
        Step::Job => {
            if first {
                s.say(Some(who), "¡Trabajillo!", if bot { "Una ruleta decide cuánto le pagan" } else { "Pulsa tu botón para parar la ruleta: de 1 a 10 monedas" }, Place::Job.color(), 9.0);
                s.buzz(who, Haptic::Turn);
            }
            let tick = (g.t / 0.09) as usize;
            if tick != ((g.t - dt) / 0.09) as usize {
                g.big = Some((1 + (tick * 7) % 10).to_string());
                s.sound(Sfx::Tick);
            }
            if g.t > 0.7 && pressed.contains(&who) || g.t > if bot { 1.6 } else { 7.0 } {
                let v = rng.random_range(1..=10);
                g.tour.people[who].coins += v;
                g.big = Some(format!("+{v}"));
                s.say(Some(who), format!("¡{} de sueldo!", coins(v)), format!("{} tiene ahora {}", s.name(who), coins(g.tour.people[who].coins)), GOLD, 2.4);
                s.sound(Sfx::Good);
                g.rest(2.4);
            }
        }
        Step::Surprise => {
            if let Some(k) = s.answer() {
                let e = g.events[k];
                let before: Vec<usize> = g.tour.people.iter().map(|p| p.at).collect();
                let names: Vec<String> = (0..n).map(|i| s.name(i)).collect();
                let (hit, text) = g.tour.event(e, who, |i| names[i].clone(), rng);
                s.say(hit.or(Some(who)), e.name(), text, Place::Surprise.color(), 4.2);
                s.sound(match e {
                    Event::Ufo | Event::Fleet => Sfx::Ufo,
                    Event::Tornado => Sfx::Wind,
                    Event::Belly | Event::Toll | Event::Thief => Sfx::Bad,
                    _ => Sfx::Good,
                });
                if let Some(h) = hit {
                    s.buzz(h, if h == who { Haptic::Good } else { Haptic::Bad });
                }
                for (i, from) in before.into_iter().enumerate() {
                    let to = std::mem::replace(&mut g.tour.people[i].at, from);
                    if to != from {
                        g.send(i, to, globe::airway(from, to), 2.6, true);
                    }
                }
                if !g.still() {
                    s.rig.aim(WIDE.0, WIDE.1, FOV);
                }
                g.go(Step::Event);
            }
        }
        Step::Event => {
            if g.t > 4.2 {
                g.rest(0.1);
            }
        }
        Step::Pause => {
            if g.t > g.pause {
                g.big = None;
                next(&mut s, &mut g, rng);
            }
        }
        Step::Over => {
            if first {
                let f = g.tour.finale();
                let best = f.order()[0];
                s.rig.aim(WIDE.0, WIDE.1, FOV);
                s.say(Some(best), "¡Fin del viaje!", format!("{} vuelve a casa con {}", s.name(best), f.details[best]), GOLD, 4.6);
                s.sound(Sfx::Fanfare);
            }
            if g.t > 4.8 {
                let f = g.tour.finale();
                s.finish(f);
            }
        }
    }
}

fn burst_here(s: &mut Stage, at: Vec3, c: Color) {
    burst(&mut s.kit, at, c, 22, 0.1, 3.0);
}

/// Un paso más hacia `to`.
fn advance(s: &mut Stage, g: &mut Game, who: usize, to: usize) {
    let from = g.tour.people[who].at;
    g.steps -= 1;
    g.prev = Some(from);
    let path = globe::road(from, to);
    // Los saltos sobre el mar son más largos: van algo más deprisa, pero no de golpe.
    let dur = (0.24 + 0.085 * globe::length(&path)) * if g.ride.is_some() { 0.82 } else { 1.0 };
    g.send(who, to, path, dur, false);
    s.sound(Sfx::Hop);
    s.rig.speed = 3.0;
}

fn fly_to(s: &mut Stage, g: &mut Game, who: usize, from: usize, to: usize, ride: Ride) {
    g.ride = Some(ride);
    let path = if ride == Ride::Ship { globe::seaway(from, to) } else { globe::airway(from, to) };
    let dur = (2.0 + 0.055 * globe::length(&path)).min(5.0);
    g.send(who, to, path, dur, false);
    s.sound(match ride {
        Ride::Ship => Sfx::Splash,
        Ride::Super => Sfx::Rocket,
        _ => Sfx::Whoosh,
    });
    s.rig.speed = 3.2;
    g.go(Step::Flight);
}

/// Qué pasa al acabar en una casilla.
fn land(s: &mut Stage, g: &mut Game, who: usize) {
    let rng = &mut rand::rng();
    let at = g.tour.people[who].at;
    let bot = s.bot(who);
    let name = s.name(who);
    let place = map()[at].place;
    match place {
        Place::Country(c) if g.tour.active(c) => {
            if let Some((c, topic)) = g.tour.photograph(who) {
                g.photo = Some((who, c, topic));
                g.go(Step::Photo);
            } else {
                s.say(Some(who), "¡Sin monedas para la foto!", format!("Cuesta {PHOTO} y {name} tiene {}", g.tour.people[who].coins), CORAL, 3.0);
                s.sound(Sfx::Bad);
                s.buzz(who, Haptic::Bad);
                g.rest(3.0);
            }
        }
        Place::Country(_) | Place::Shop => {
            let mut all = Card::vehicles(rng);
            all.shuffle(rng);
            g.shop = all[..3].to_vec();
            g.shop.sort_by_key(|c| c.price());
            let mine = g.tour.people[who].coins;
            if g.shop.iter().all(|c| c.price() > mine) {
                s.say(Some(who), "Tienda", "Con esas monedas solo da para mirar el escaparate", place.color(), 2.6);
                return g.rest(2.6);
            }
            let mut cells: Vec<Cell> = g.shop.iter().map(|c| c.cell(true).off(c.price() > mine)).collect();
            cells.push(Cell::new("Nada, gracias").icon("👋").color(GREY));
            let k = if bot { g.tour.bot_shop(who, &g.shop).unwrap_or(3) } else { 3 };
            s.ask(Ask::new(who, "Tienda", "Los transportes se guardan en tu mano", cells, k).look("cartas", 2).stats(stats(&g.tour, who)));
            g.go(Step::Shop);
        }
        Place::Airport(_) | Place::Port(_) => {
            let port = matches!(place, Place::Port(_));
            g.options = globe::sisters(at);
            if g.tour.people[who].coins < FARE {
                s.say(Some(who), if port { "Puerto" } else { "Aeropuerto" }, format!("El billete cuesta {FARE} monedas. ¡Otra vez será!"), place.color(), 2.6);
                return g.rest(2.6);
            }
            let mut cells: Vec<Cell> = g.options.iter().map(|o| place_cell(&g.tour, *o)).collect();
            cells.push(Cell::new("Me quedo aquí").icon("👋").color(GREY));
            let k = if bot { g.tour.bot_trip(who, &g.options).unwrap_or(2) } else { 2 };
            let title = if port { "¿Zarpamos?" } else { "¿Volamos?" };
            s.ask(Ask::new(who, title, format!("El billete cuesta {FARE} monedas"), cells, k).stats(stats(&g.tour, who)).extra(vec![targets(&g.tour)]));
            g.go(Step::Trip);
        }
        Place::Start | Place::Train => {
            let card = if place == Place::Train { Card::Train(rng.random_range(4..=6)) } else { *Card::vehicles(rng).choose(rng).unwrap_or(&Card::Taxi) };
            g.tour.people[who].cards.push(card);
            s.say(Some(who), format!("¡{} gratis!", card.name()), format!("{name} se guarda el transporte: {}", card.text()), card.color(), 2.8);
            s.sound(Sfx::Good);
            s.buzz(who, Haptic::Good);
            g.rest(2.8);
        }
        Place::Versus => {
            g.game = Some(s.any(Filter::OneVsAll));
            g.versus = true;
            s.say(Some(who), "¡1 contra todos!", format!("Si gana {name}, 15 monedas. Si no, 5 para cada rival"), place.color(), 3.2);
            s.sound(Sfx::Bell);
            // Un respiro para leerlo antes de empezar.
            g.pause = 3.2;
            g.go(Step::Pause);
        }
        Place::Job => g.go(Step::Job),
        Place::Surprise => {
            let mut all: Vec<Event> = Event::ALL.into_iter().filter(|e| e.fits(g.tour.round)).collect();
            all.shuffle(rng);
            g.events = all[..3].to_vec();
            let cells = (0..3)
                .map(|_| {
                    let mut c = Cell::new("Sorpresa").icon("❔").color(Place::Surprise.color());
                    c.back = true;
                    c
                })
                .collect();
            s.ask(Ask::new(who, "Elige una sorpresa", "Tres cartas boca abajo: buena suerte", cells, rng.random_range(0..3)));
            g.go(Step::Surprise);
        }
    }
}

/// Acaba el turno: el siguiente, otra ronda o el final.
fn next(s: &mut Stage, g: &mut Game, rng: &mut impl Rng) {
    if g.versus && g.game.is_some() {
        return g.go(Step::Launch);
    }
    s.hush();
    g.turn += 1;
    let mut resume = Step::Turn;
    if g.turn >= g.tour.people.len() {
        g.turn = 0;
        g.tour.round += 1;
        resume = Step::Choose;
        if g.tour.round > ROUNDS + EXTRA {
            return g.go(Step::Over);
        }
        if g.tour.round == ROUNDS + 1 {
            resume = Step::Overtime;
        }
    }
    if g.tour.open().is_empty() {
        g.tour.draw(rng);
        g.resume = resume;
        g.go(Step::Targets);
    } else {
        g.go(resume);
    }
}

// ---------------------------------------------------------------- Textos y celdas

fn goals(t: &Tour) -> String {
    let list: Vec<&str> = t.open().iter().map(|c| WORLD[*c].name).collect();
    format!("{}: {}", TOPICS[t.topic], list.join(", "))
}

fn stats(t: &Tour, i: usize) -> Vec<String> {
    let p = &t.people[i];
    vec![format!("🪙 {}", p.coins), format!("📷 {}", p.photos.len()), format!("🃏 {}", p.cards.len())]
}

fn targets(t: &Tour) -> Section {
    let cells = t
        .targets
        .iter()
        .map(|(c, done)| {
            let mut x = Cell::new(WORLD[*c].name).icon(WORLD[*c].icon).sub(WORLD[*c].souvenirs[t.topic]).color(WORLD[*c].color).off(*done);
            x.marked = *done;
            x
        })
        .collect();
    Section::new("lista", format!("Destinos · {}", TOPICS[t.topic]), 1, cells)
}

/// A cuánto queda el destino más cercano.
fn nearest(t: &Tour, d: &[usize]) -> String {
    let best = t.open().into_iter().map(|c| (d[globe::country_node(c)], c)).min();
    best.map_or(String::new(), |(k, c)| if k == 0 { format!("¡{}!", WORLD[c].name) } else { format!("{}, a {k}", WORLD[c].name) })
}

fn place_cell(t: &Tour, node: usize) -> Cell {
    let p = map()[node].place;
    let near = t.open().into_iter().map(|c| (globe::distances(globe::country_node(c))[node], c)).min();
    let sub = match (p, near) {
        (Place::Country(c), _) => WORLD[c].souvenirs[t.topic].to_string(),
        (_, Some((k, c))) => format!("{}, a {k}", WORLD[c].name),
        _ => String::new(),
    };
    Cell::new(p.label()).sub(sub).color(p.color())
}

fn fork_cell(t: &Tour, from: usize, to: usize) -> Cell {
    let d = map()[to].at - map()[from].at;
    let arrow = if d.x.abs() > d.y.abs() { if d.x > 0.0 { "→" } else { "←" } } else if d.y > 0.0 { "↓" } else { "↑" };
    let p = map()[to].place;
    Cell::new(format!("{arrow} {}", p.label())).sub(nearest(t, &globe::beyond(from, to))).color(p.color())
}

// ---------------------------------------------------------------- Escena

/// Señal sobre un destino activo: la flecha, la columna de luz o el aro que late.
#[derive(Component)]
struct Beacon(usize, Mark);
#[derive(Clone, Copy, PartialEq)]
enum Mark {
    Arrow,
    Beam,
    Ring,
}
#[derive(Component)]
struct Vehicle(Ride);
/// El monumento de un país.
#[derive(Component)]
struct Sight(usize);
/// Las rutas de aviones y barcos, que en las fotos sobran.
#[derive(Component)]
struct Lines;
/// La avioneta de la presentación.
#[derive(Component)]
struct Guide;
/// Rótulos de los países y de quien tiene el turno.
#[derive(Component)]
struct Sign(String);

/// Bandera de un país en redondo: se reconoce de un vistazo, sin letras.
fn flag(a: &mut Painter, c: usize) {
    let v = Vec2::new;
    let w = Color::WHITE;
    let star = |a: &mut Painter, at: Vec2, r: f32, n: usize, c: Color| {
        let pts: Vec<Vec2> = star_outline(n, r, r * 0.45).into_iter().map(|p| at + p).collect();
        a.polygon(&pts, c);
    };
    let rows = |a: &mut Painter, c: [Color; 3]| {
        for (k, c) in c.into_iter().enumerate() {
            a.rect(v(0.0, 0.667 - k as f32 * 0.667), v(1.1, 0.336), 0.0, c);
        }
    };
    let columns = |a: &mut Painter, c: [Color; 3], half: f32| {
        a.rect(Vec2::ZERO, v(half, 1.1), 0.0, c[1]);
        a.rect(v(-half - 0.5, 0.0), v(0.5, 1.1), 0.0, c[0]).rect(v(half + 0.5, 0.0), v(0.5, 1.1), 0.0, c[2]);
    };
    match c {
        0 => rows(a, [hex(0x2a2a30), hex(0xe0303a), hex(0xffc928)]),
        1 => {
            a.rect(Vec2::ZERO, v(1.1, 1.1), 0.0, hex(0x1f3f9a));
            // Cuartel de aspas y cruz.
            a.line(&[v(-1.0, 0.9), v(-0.1, 0.1)], 0.07, w).line(&[v(-1.0, 0.1), v(-0.1, 0.9)], 0.07, w);
            a.rect(v(-0.55, 0.5), v(0.12, 0.5), 0.0, w).rect(v(-0.55, 0.5), v(0.5, 0.12), 0.0, w);
            a.rect(v(-0.55, 0.5), v(0.065, 0.5), 0.0, hex(0xe0303a)).rect(v(-0.55, 0.5), v(0.5, 0.065), 0.0, hex(0xe0303a));
            star(a, v(-0.42, -0.42), 0.24, 7, w);
            for (x, y) in [(0.42f32, 0.56f32), (0.2, 0.08), (0.66, 0.18), (0.42, -0.5)] {
                star(a, v(x, y), 0.15, 7, w);
            }
        }
        2 => {
            a.rect(Vec2::ZERO, v(1.1, 1.1), 0.0, hex(0x18a04a));
            a.polygon(&[v(-0.8, 0.0), v(0.0, 0.62), v(0.8, 0.0), v(0.0, -0.62)], hex(0xffd52e)).circle(Vec2::ZERO, 0.32, hex(0x2450b0));
            a.line(&[v(-0.31, 0.06), v(0.0, 0.07), v(0.3, -0.08)], 0.045, w);
        }
        3 => {
            columns(a, [hex(0xe0303a), w, hex(0xe0303a)], 0.52);
            let leaf: Vec<Vec2> = sights::maple().into_iter().map(|p| p * 0.46).collect();
            a.polygon(&leaf, hex(0xe0303a));
        }
        4 => {
            rows(a, [hex(0xd8303a), w, hex(0x2a2a30)]);
            // Una pirámide con su sol, que se lee mejor que un escudo.
            a.polygon(&[v(-0.34, -0.26), v(0.34, -0.26), v(0.0, 0.26)], hex(0xe0a42a)).polygon(&[v(0.34, -0.26), v(0.0, 0.26), v(0.12, -0.26)], hex(0xb87a18));
        }
        5 => {
            for k in 0..9 {
                a.rect(v(0.0, 0.8 - k as f32 * 0.2), v(1.1, 0.101), 0.0, if k % 2 == 0 { hex(0xd8303a) } else { w });
            }
            a.rect(v(-0.5, 0.55), v(0.6, 0.45), 0.0, hex(0x24489a));
            for (x, y) in [(-0.36f32, 0.66f32), (-0.02, 0.66), (-0.62, 0.42), (-0.2, 0.34), (-0.56, 0.2)] {
                star(a, v(x, y), 0.12, 5, w);
            }
        }
        6 => {
            rows(a, [hex(0xff9030), w, hex(0x1f9a4a)]);
            a.circle(Vec2::ZERO, 0.27, hex(0x2450b0)).circle(Vec2::ZERO, 0.215, w).circle(Vec2::ZERO, 0.05, hex(0x2450b0));
            for k in 0..8 {
                let d = Vec2::from_angle(k as f32 * PI / 4.0) * 0.23;
                a.line(&[Vec2::ZERO, d], 0.016, hex(0x2450b0));
            }
        }
        7 => {
            a.rect(Vec2::ZERO, v(1.1, 1.1), 0.0, w).circle(Vec2::ZERO, 0.46, hex(0xe0304a));
        }
        8 => {
            a.rect(v(0.0, 0.5), v(1.1, 0.5), 0.0, hex(0xf0403a)).rect(v(0.0, -0.5), v(1.1, 0.5), 0.0, hex(0x1f9a4a)).rect(v(-0.68, 0.0), v(0.4, 1.1), 0.0, w);
        }
        9 => {
            a.rect(Vec2::ZERO, v(1.1, 1.1), 0.0, hex(0xd0303a));
            let p: Vec<Vec2> = (0..=5).map(|k| Vec2::from_angle(PI / 2.0 + k as f32 * TAU * 2.0 / 5.0) * 0.52).collect();
            a.line(&p, 0.055, hex(0x128a4a));
        }
        10 => {
            columns(a, [hex(0x128a5a), w, hex(0xd8303a)], 0.36);
            a.ellipse(v(0.0, 0.05), v(0.17, 0.23), hex(0x9a6a34)).line(&[v(-0.24, -0.14), v(0.0, -0.28), v(0.24, -0.14)], 0.05, hex(0x3fa04a));
        }
        _ => {
            a.rect(v(0.0, 0.5), v(1.1, 0.5), 0.0, hex(0xe8303e)).rect(v(0.0, -0.5), v(1.1, 0.5), 0.0, w);
            a.circle(v(-0.3, 0.42), 0.27, w).circle(v(-0.19, 0.42), 0.24, hex(0xe8303e));
            for k in 0..5 {
                let d = Vec2::from_angle(PI / 2.0 + k as f32 * TAU / 5.0) * 0.17;
                star(a, v(0.22, 0.42) + d, 0.085, 5, w);
            }
        }
    }
}

/// Dibujo de una casilla. Los países llevan su bandera; lo demás, un icono grande.
fn paint(p: Place) -> Image {
    let c = p.color();
    let ink = darken(c, 0.5);
    let v = Vec2::new;
    let mut a = Painter::new(224, c);
    // Un poco de luz arriba, para que el esmalte no quede plano.
    a.fill(lighten(c, 0.12), |q| (q - v(-0.12, 0.2)).length() - 0.62);
    let word = |a: &mut Painter, t: &str, y: f32, h: f32| {
        a.text(t, v(0.02, y - 0.03), 0.0, h, ink).text(t, v(0.0, y), 0.0, h, Color::WHITE);
    };
    let w = Color::WHITE;
    match p {
        Place::Country(c) => flag(&mut a, c),
        Place::Start => {
            // Casa: el viaje empieza y acaba aquí.
            a.polygon(&[v(-0.64, 0.06), v(0.0, 0.64), v(0.64, 0.06)], w).rect(v(0.0, -0.2), v(0.44, 0.34), 0.04, w);
            a.rect(v(0.0, -0.3), v(0.13, 0.24), 0.03, c).rect(v(0.36, 0.4), v(0.07, 0.17), 0.0, w);
        }
        Place::Versus => {
            word(&mut a, "1", 0.2, 0.74);
            word(&mut a, "VS TODOS", -0.42, 0.195);
        }
        Place::Surprise => word(&mut a, "?", 0.0, 1.25),
        Place::Job => {
            a.circle(v(0.03, -0.05), 0.6, ink).circle(Vec2::ZERO, 0.6, hex(0xffe48a)).circle(Vec2::ZERO, 0.49, hex(0xf6b81c));
            a.text("10", Vec2::ZERO, 0.0, 0.52, hex(0x7a4c04));
        }
        Place::Shop => {
            a.line(&[v(-0.25, 0.16), v(-0.22, 0.48), v(0.0, 0.64), v(0.22, 0.48), v(0.25, 0.16)], 0.065, w);
            a.polygon(&[v(-0.52, 0.24), v(0.52, 0.24), v(0.62, -0.58), v(-0.62, -0.58)], w);
            a.polygon(&heart_outline(0.36).into_iter().map(|q| q + v(0.0, -0.18)).collect::<Vec<_>>(), c);
        }
        Place::Train => {
            a.rect(v(0.0, 0.1), v(0.46, 0.5), 0.16, w).rect(v(0.0, 0.27), v(0.32, 0.18), 0.05, ink);
            a.circle(v(-0.23, -0.19), 0.09, hex(0xffc83a)).circle(v(0.23, -0.19), 0.09, hex(0xffc83a));
            a.line(&[v(-0.24, -0.44), v(-0.46, -0.72)], 0.055, w).line(&[v(0.24, -0.44), v(0.46, -0.72)], 0.055, w).line(&[v(-0.34, -0.58), v(0.34, -0.58)], 0.04, w);
        }
        Place::Airport(_) => {
            a.ellipse(Vec2::ZERO, v(0.14, 0.74), w);
            a.polygon(&[v(0.0, 0.26), v(0.76, -0.16), v(0.76, -0.34), v(0.0, -0.1), v(-0.76, -0.34), v(-0.76, -0.16)], w);
            a.polygon(&[v(0.0, -0.4), v(0.32, -0.62), v(0.32, -0.74), v(-0.32, -0.74), v(-0.32, -0.62)], w);
        }
        Place::Port(_) => {
            a.circle(v(0.0, 0.56), 0.19, w).circle(v(0.0, 0.56), 0.085, c);
            a.line(&[v(0.0, 0.4), v(0.0, -0.64)], 0.075, w).line(&[v(-0.32, 0.18), v(0.32, 0.18)], 0.065, w);
            let hook: Vec<Vec2> = (0..=12).map(|k| Vec2::from_angle(PI + k as f32 / 12.0 * PI) * 0.56 + v(0.0, -0.1)).collect();
            a.line(&hook, 0.075, w);
        }
    }
    a.tint(grain);
    a.image()
}

fn kinds() -> Vec<Place> {
    // Todos los aeropuertos comparten dibujo, y los puertos también.
    let mut v = vec![Place::Start, Place::Shop, Place::Airport(""), Place::Port(""), Place::Versus, Place::Job, Place::Train, Place::Surprise];
    v.extend((0..COUNTRIES).map(Place::Country));
    v
}

fn kind(p: Place) -> Place {
    match p {
        Place::Airport(_) => Place::Airport(""),
        Place::Port(_) => Place::Port(""),
        p => p,
    }
}

fn setup(mut s: Stage, mut g: ResMut<Game>, mut mood: ResMut<Mood>) {
    let n = s.n();
    if std::mem::take(&mut s.party.fresh) {
        // Los dibujos se guardan de una partida a otra.
        let (art, rose) = (std::mem::take(&mut g.art), g.rose.take());
        let order: Vec<usize> = (0..n).collect();
        *g = Game { tour: Tour::new(n, &mut s.party.dice()), order, art, rose, motion: vec![None; n], ..default() };
    }
    if g.art.is_empty() {
        let images: Vec<(Place, Image)> = std::thread::scope(|t| {
            let jobs: Vec<_> = kinds().into_iter().map(|p| t.spawn(move || (p, paint(p)))).collect();
            jobs.into_iter().map(|j| j.join().expect("los dibujos no fallan")).collect()
        });
        for (p, i) in images {
            let image = s.kit.images.add(i);
            let m = s.kit.mats.painted(image, false);
            let m = s.kit.surfaces.add(m);
            g.art.insert(p, m);
        }
        g.rose = Some(life::rose(&mut s.kit));
    }
    mood.cut(SKY);
    let root = s.root();
    let kit = &mut s.kit;
    let mut kids = sky::spawn(kit, hex(0xc4ecff), hex(0x3a94ee));
    kids.extend(world(kit));
    kids.extend(life::spawn(kit, g.rose.clone().unwrap_or_default()));
    let top = kit.cached("gira: casilla", || {
        let mut t = Geo::new();
        t.disc(Vec3::ZERO, globe::TILE - 0.1, Color::WHITE);
        t.map_uv(|p| Vec2::new(0.5 + p.x / 1.36, 0.5 + p.z / 1.36));
        t
    });
    for (i, node) in map().iter().enumerate() {
        let m = g.art[&kind(node.place)].clone();
        kids.push(kit.commands.spawn((Mesh3d(top.clone()), MeshMaterial3d(m), Transform::from_translation(globe::floor(i) + Vec3::Y * 0.012), NotShadowCaster)).id());
    }
    let glow = kit.paint(hex(0xffc414), true);
    let light = light_material(kit);
    let toy = kit.mats.toy.clone();
    let arrow = kit.cached("gira: flecha", || {
        let mut m = Geo::new();
        // Una punta que se lee igual desde cualquier lado.
        m.tex(Tex::Plain).lathe(Vec3::ZERO, &[(0.0, -0.46), (0.42, 0.26), (0.36, 0.38), (0.0, 0.42)], 4, hex(0xffc414));
        m
    });
    let beam = kit.cached("gira: haz", || {
        let mut m = Geo::new();
        m.surface(28, 6, true, |u, v| Vec3::new((-u * TAU).cos() * 0.72, v * 3.4, (-u * TAU).sin() * 0.72), |p, _| hex(0xffd04a).with_alpha(0.5 * (1.0 - p.y / 3.4).max(0.0).powf(1.5)));
        m
    });
    let ring = kit.cached("gira: aro", || {
        let mut m = Geo::new();
        m.torus(Vec3::ZERO, 0.84, 0.055, Color::WHITE);
        m
    });
    for k in 0..3 {
        for (mark, mesh) in [(Mark::Arrow, &arrow), (Mark::Beam, &beam), (Mark::Ring, &ring)] {
            let mut e = kit.commands.spawn((Mesh3d(mesh.clone()), Transform::from_scale(Vec3::splat(1e-3)), NotShadowCaster, Beacon(k, mark)));
            match mark {
                Mark::Arrow => e.insert(MeshMaterial3d(toy.clone())),
                Mark::Beam => e.insert(MeshMaterial3d(light.clone())),
                Mark::Ring => e.insert(MeshMaterial3d(glow.clone())),
            };
            kids.push(e.id());
        }
    }
    if g.step == Step::Intro {
        // Abre camino una avioneta, con su piloto.
        let e = vehicle(kit, Ride::Plane, Transform::from_translation(grand_tour()[0]));
        let pilot = kit.cached("gira: piloto", || crate::minigames::decor::penguin(hex(0xe5404a)));
        let pilot = kit.commands.spawn((Mesh3d(pilot), MeshMaterial3d(toy), Transform::from_xyz(0.0, 0.05, -0.14).with_scale(Vec3::splat(0.62)))).id();
        kit.adopt(e, &[pilot]);
        kit.commands.entity(e).insert(Guide);
        kids.push(e);
    }
    kit.adopt(root, &kids);
    for i in 0..n {
        let at = globe::floor(g.tour.people[i].at) + g.place(i, g.tour.people[i].at);
        s.player(root, i, Transform::from_translation(at).with_scale(Vec3::splat(SCALE)), Anim::Idle);
    }
    if g.step == Step::Intro {
        let p = grand_tour()[0];
        s.rig.cut_to(p + Vec3::new(-5.0, 4.0, 6.5), p, FOV);
    } else {
        let (e, l) = follow(globe::floor(g.tour.people[g.who()].at));
        s.rig.cut_to(e, l, FOV);
    }
}

/// Un día muy claro: la bruma empieza más allá del mapa. Con menos sol que en la isla, que desde
/// tan arriba la arena y la nieve se queman.
const SKY: Look = Look { lux: 8_600.0, brightness: 640.0, fog: (110.0, 330.0), ..Look::DAY };

/// Lo que no se mueve: tierra, bosques, mar, monumentos, peanas y rutas.
pub fn world(kit: &mut Kit) -> Vec<Entity> {
    let (toy, sea) = (kit.mats.toy.clone(), kit.mats.sea.clone());
    let parts: [(&'static str, fn() -> Geo, bool); 7] = [
        ("gira: tierra", atlas::land, true),
        ("gira: bosques", atlas::woods, true),
        ("gira: hielo", atlas::ice, true),
        ("gira: curiosidades", sights::curiosities, true),
        ("gira: peanas", globe::stands, true),
        ("gira: senderos", globe::trail, false),
        ("gira: rutas", globe::routes, false),
    ];
    let mut kids = vec![];
    for (name, make, shadow) in parts {
        for mesh in kit.cached_parts(name, 0, make) {
            let mut e = kit.commands.spawn((Mesh3d(mesh), MeshMaterial3d(toy.clone()), Transform::IDENTITY));
            if !shadow {
                e.insert(NotShadowCaster);
            }
            if name == "gira: rutas" {
                e.insert(Lines);
            }
            kids.push(e.id());
        }
    }
    for mesh in kit.cached_parts("gira: mar", 0, atlas::sea) {
        kids.push(kit.commands.spawn((Mesh3d(mesh), MeshMaterial3d(sea.clone()), Transform::IDENTITY, NotShadowCaster)).id());
    }
    for c in 0..COUNTRIES {
        let mesh = kit.cached_kind("gira: monumento", c, || sights::monument(c));
        let p = globe::monument_at(c);
        kids.push(kit.commands.spawn((Mesh3d(mesh), MeshMaterial3d(toy.clone()), Transform::from_xyz(p.x, atlas::height(p) - 0.03, p.y), Sight(c))).id());
    }
    kids
}

/// Los monumentos crecen en el plano general, y aún más los de los destinos: así se ven desde
/// el sofá. De cerca vuelven a su tamaño y dejan sitio a las casillas.
fn grow(time: Res<Time>, g: Res<Game>, rig: Res<CameraRig>, mut q: Query<(&Sight, &mut Transform)>, mut lines: Query<&mut Visibility, With<Lines>>) {
    for mut v in &mut lines {
        v.set_if_neq(if g.photo.is_some() { Visibility::Hidden } else { Visibility::Inherited });
    }
    for (s, mut t) in &mut q {
        // Los que quedan entre la cámara de fotos y el que se fotografía se quitan de en medio.
        let blocks = g.photo.is_some_and(|(_, c, _)| {
            let d = globe::monument_at(s.0) - globe::monument_at(c);
            (0.5..11.0).contains(&d.y) && d.x.abs() < 3.6
        });
        let want = match (rig.eye.y > 30.0, g.tour.active(s.0)) {
            _ if blocks => 1e-3,
            (true, true) => 1.9 + 0.06 * (time.elapsed_secs() * 3.0).sin(),
            (true, false) => 1.3,
            _ => 1.1,
        };
        let now = t.scale.x + (want - t.scale.x) * (time.delta_secs() * 4.0).min(1.0);
        t.scale = Vec3::splat(now);
    }
}

/// La tarjeta del modo: el mapa de verdad, con monumentos de gigante y alguien de viaje.
pub fn miniature(kit: &mut Kit, kids: &mut Vec<Entity>) -> crate::booth::View {
    let (toy, sea) = (kit.mats.toy.clone(), kit.mats.sea.clone());
    let parts: [(&'static str, fn() -> Geo); 3] = [("gira: tierra", atlas::land), ("gira: bosques", atlas::woods), ("gira: tarjeta", || {
        let mut g = Geo::new();
        // País, (longitud, latitud) y tamaño.
        for (c, d, size) in [(4, (22.0f32, 23.0f32), 2.7f32), (0, (12.0, 48.6), 2.1), (2, (-52.0, -8.0), 2.7), (6, (76.0, 24.0), 2.6), (5, (-92.0, 40.0), 2.6), (8, (46.0, -19.0), 1.7), (7, (112.0, 40.0), 2.6), (10, (-100.0, 22.0), 1.6)] {
            let p = atlas::project(d);
            g.append(&sights::monument(c), Transform::from_xyz(p.x, atlas::height(p) - 0.05, p.y).with_scale(Vec3::splat(size)));
        }
        g
    })];
    for (name, make) in parts {
        for mesh in kit.cached_parts(name, 0, make) {
            kids.push(kit.commands.spawn((Mesh3d(mesh), MeshMaterial3d(toy.clone()), Transform::IDENTITY)).id());
        }
    }
    for mesh in kit.cached_parts("gira: mar", 0, atlas::sea) {
        kids.push(kit.commands.spawn((Mesh3d(mesh), MeshMaterial3d(sea.clone()), Transform::IDENTITY, NotShadowCaster)).id());
    }
    // La avioneta, en primer plano, con su estela y quien la pilota.
    let at = Transform::from_xyz(-6.0, 9.0, 14.0).with_rotation(Quat::from_rotation_y(1.0) * Quat::from_rotation_x(-0.16) * Quat::from_rotation_z(-0.62));
    let e = vehicle(kit, Ride::Plane, at);
    kit.commands.entity(e).insert(at.with_scale(Vec3::splat(2.2)));
    life::wake(kit, e, false);
    kids.push(e);
    kids.push(kit.avatar_playing(&crate::booth::cast(1), at.with_scale(Vec3::splat(1.9)), Anim::Sit, 0.3));
    for (k, (x, y, z, s)) in [(-19.0f32, 5.4f32, 3.0f32, 2.2f32), (17.0, 6.0, 5.0, 1.9), (-27.0, 5.0, -14.0, 2.4), (6.0, 5.0, -17.0, 2.0)].into_iter().enumerate() {
        kids.push(kit.toy(props::cloud(k), Transform::from_xyz(x, y, z).with_scale(Vec3::splat(s))));
    }
    (Vec3::new(-2.0, 21.0, 31.0), Vec3::new(-1.0, 0.5, -1.0), 0.62, hex(0xa8e0ff))
}

/// Un transporte con sus hélices en marcha.
fn vehicle(kit: &mut Kit, r: Ride, at: Transform) -> Entity {
    let mesh = match r {
        Ride::Train => kit.cached("gira: tren", sights::locomotive),
        Ride::Balloon => kit.cached("gira: globo", sights::hot_air),
        Ride::Taxi => kit.cached("gira: taxi", sights::taxi),
        Ride::Copter => kit.cached("gira: helicóptero", sights::helicopter),
        Ride::Ship => kit.cached("gira: barco", sights::ship),
        Ride::Plane | Ride::Super => kit.cached("gira: avión", sights::plane),
    };
    let m = kit.mats.toy.clone();
    let e = kit.commands.spawn((Mesh3d(mesh), MeshMaterial3d(m), Transform { scale: Vec3::splat(0.8), ..at })).id();
    match r {
        Ride::Copter => life::spinner(kit, e, true),
        Ride::Plane | Ride::Super => life::spinner(kit, e, false),
        Ride::Ship => life::wake(kit, e, true),
        _ => {}
    }
    e
}

type Still = (Without<Vehicle>, Without<Beacon>, Without<Guide>);

/// Avatares, transportes, faros y rótulos.
fn alive(
    time: Res<Time>,
    g: Res<Game>,
    session: Res<Session>,
    rig: Res<CameraRig>,
    mut kit: Kit,
    mut actors: Query<(Entity, &Actor, &mut Transform, &mut AvatarAnim), Still>,
    mut vehicles: Query<(Entity, &Vehicle, &mut Transform), (Without<Beacon>, Without<Guide>)>,
    mut beacons: Query<(&Beacon, &mut Transform), Without<Guide>>,
    mut guide: Query<(Entity, &mut Transform), With<Guide>>,
    mut signs: Query<(Entity, &Sign, &mut WorldLabel)>,
    mut shown: Local<String>,
    mut lift: Local<f32>,
) {
    let (now, dt) = (time.elapsed_secs(), time.delta_secs());
    if g.tour.people.is_empty() {
        return;
    }
    let who = g.who();
    let mut active = None;
    let mut spot = Transform::IDENTITY;
    // El globo y el helicóptero van por el aire; lo demás, por el suelo.
    let high = matches!(g.ride, Some(Ride::Balloon | Ride::Copter)) && matches!(g.step, Step::Walk | Step::Fork);
    *lift += (if high { 1.5 } else { 0.0 } - *lift) * (dt * 3.5).min(1.0);
    let mut wet = false;
    for (e, a, mut t, mut anim) in &mut actors {
        let i = a.0;
        let Some(p) = g.tour.people.get(i) else { continue };
        let mine = i == who;
        let up = if mine { Vec3::Y * *lift } else { Vec3::ZERO };
        if let Some(m) = &g.motion[i] {
            let (at, d) = m.now();
            t.translation = at + up;
            wet |= mine && !m.tossed && atlas::shore(at.xz()) < -0.1 && at.y < 1.0;
            let yaw = Quat::from_rotation_y(d.x.atan2(d.z));
            // Lo que vuela cabecea y se inclina hacia donde gira.
            let turn = (yaw.inverse() * (t.rotation * Vec3::Z)).x;
            let tilt = if mine && matches!(g.ride, Some(Ride::Plane | Ride::Super | Ride::Copter)) { Quat::from_rotation_x(-d.y.clamp(-0.6, 0.6)) * Quat::from_rotation_z((turn * 2.4).clamp(-0.5, 0.5)) } else { Quat::IDENTITY };
            t.rotation = t.rotation.slerp(yaw * tilt, (dt * 9.0).min(1.0));
            let seated = mine && (g.ride.is_some() || wet);
            anim.play(if seated { Anim::Sit } else if m.tossed { Anim::Tumble } else { Anim::Run });
        } else {
            let posing = g.photo.filter(|x| x.0 == i).map(|x| pose(x.1));
            let want = posing.unwrap_or_else(|| globe::floor(p.at) + g.place(i, p.at)) + up;
            t.translation = t.translation.lerp(want, (dt * if posing.is_some() { 5.0 } else { 10.0 }).min(1.0));
            // En el cruce sigue de cara a donde iba; al parar, saluda a la cámara.
            let moving = mine && matches!(g.step, Step::Walk | Step::Fork | Step::Number);
            if !moving {
                t.rotation = t.rotation.slerp(Quat::from_rotation_y(if posing.is_some() { 0.2 } else { 0.0 }), (dt * 6.0).min(1.0));
            }
            anim.play(match g.step {
                Step::Photo if mine => if g.t > 1.0 { Anim::Cheer } else { Anim::Wave },
                Step::Walk if mine => if g.ride.is_some() { Anim::Sit } else { Anim::Run },
                Step::Fork if mine && g.ride.is_some() => Anim::Sit,
                Step::Fork | Step::Card | Step::Shop | Step::Trip | Step::Surprise | Step::Taxi | Step::Plane | Step::Super if mine => Anim::Think,
                Step::Job if mine => Anim::Chop,
                Step::Over if g.tour.finale().places[i] == 1 => Anim::Party,
                _ if p.ill => Anim::Sad,
                _ => Anim::Idle,
            });
        }
        if mine {
            active = Some(e);
            spot = *t;
        }
    }
    // El transporte va pegado a quien viaja. Sobre el mar, lo de tierra se cambia por un barco.
    let ride = if wet && !matches!(g.ride, Some(Ride::Balloon | Ride::Copter | Ride::Plane | Ride::Super)) { Some(Ride::Ship) } else { g.ride };
    let mut found = false;
    for (e, v, mut t) in &mut vehicles {
        if Some(v.0) != ride {
            kit.commands.entity(e).despawn();
            continue;
        }
        found = true;
        (t.translation, t.rotation) = (spot.translation, spot.rotation);
    }
    if let Some(r) = ride.filter(|_| !found) {
        let e = vehicle(&mut kit, r, spot);
        kit.commands.entity(e).insert((Vehicle(r), SceneRoot, DespawnOnExit(Screen::Party)));
    }
    for (e, mut t) in &mut guide {
        if g.step != Step::Intro {
            kit.commands.entity(e).despawn();
            continue;
        }
        let k = g.t / INTRO.1;
        let (p, d) = globe::along(grand_tour(), k);
        // Al acabar el recorrido sigue recto hasta perderse.
        t.translation = p + d * (k - 1.0).max(0.0) * 60.0;
        let (_, next) = globe::along(grand_tour(), k + 0.05);
        let yaw = d.x.atan2(d.z);
        let bank = (next.x.atan2(next.z) - yaw) * 1.6;
        t.rotation = Quat::from_rotation_y(yaw) * Quat::from_rotation_x(-d.y) * Quat::from_rotation_z(-bank.clamp(-0.6, 0.6));
    }
    let (wide, photo) = (rig.eye.y > 30.0, g.photo.is_some());
    for (b, mut t) in &mut beacons {
        let on = g.tour.targets.get(b.0).filter(|x| !x.1 && !photo && g.step != Step::Intro);
        // De lejos, más grandes: se tienen que ver desde el plano general.
        let mut size = 0.0;
        if let Some((c, _)) = on {
            let at = globe::floor(globe::country_node(*c));
            size = if wide { 1.55 } else { 1.0 };
            let beat = now * 3.0 + b.0 as f32;
            match b.1 {
                Mark::Arrow => {
                    // De lejos señala al monumento, que es lo que se ve.
                    let from = if wide { globe::monument_at(*c).extend(4.9).xzy() } else { at + Vec3::Y * 1.95 };
                    t.translation = from + Vec3::Y * 0.16 * beat.sin();
                    t.rotation = Quat::from_rotation_y(now * 1.6);
                }
                Mark::Beam => {
                    t.translation = at;
                    size = 1.0;
                }
                Mark::Ring => {
                    t.translation = at + Vec3::Y * 0.02;
                    size = 1.05 + 0.13 * beat.sin();
                }
            }
        }
        t.scale = Vec3::splat((t.scale.x + (size - t.scale.x) * (dt * 6.0).min(1.0)).max(1e-3));
    }
    // De cerca se rotulan los países que se tienen alrededor; de lejos, solo los destinos.
    let here = map()[g.tour.people[who].at].at;
    let near: Vec<usize> = (0..COUNTRIES)
        .filter(|c| !photo && g.step != Step::Intro && (g.tour.active(*c) || !wide && g.step != Step::Flight && globe::floor(globe::country_node(*c)).distance(rig.look) < 7.5 && (map()[globe::country_node(*c)].at + Vec2::Y).distance(here) > 2.4))
        .collect();
    let key = format!("{near:?}{:?}{who}{wide}{photo}{}{}", g.tour.targets, active.is_some(), g.step == Step::Intro);
    if *shown != key || signs.is_empty() {
        *shown = key;
        let mut wanted: Vec<(WorldLabel, &str, f32, Color, Color)> = vec![];
        let mut put = |at: WorldLabel, text: &'static str, size: f32, fill: Color, edge: Color| wanted.push((at, text, size, fill, edge));
        for c in near {
            let at = globe::floor(globe::country_node(c));
            if g.tour.active(c) {
                let top = if wide { globe::monument_at(c).min(Vec2::new(27.5, f32::MAX)).extend(6.4).xzy() } else { at + Vec3::Y * 2.75 };
                put(WorldLabel::point(top), WORLD[c].name, 26.0, hex(0xffe27a), hex(0x4a2a08));
            } else {
                put(WorldLabel::point(at + Vec3::new(0.0, 0.0, 1.05)), WORLD[c].name, 20.0, Color::WHITE, darken(WORLD[c].color, 0.45));
            }
        }
        if let Some(e) = active.filter(|_| !photo && !wide && g.step != Step::Intro) {
            wanted.push((WorldLabel::over(e, 1.5), session.name(who), 22.0, Color::WHITE, darken(PLAYER_COLORS[who], 0.35)));
        }
        // Los que ya estaban se quedan, sin volver a aparecer: solo entran y salen los que cambian.
        for (e, s, mut at) in &mut signs {
            match wanted.iter().position(|w| s.0 == format!("{}{}", w.1, w.2)) {
                Some(k) => { at.set_if_neq(wanted.swap_remove(k).0); }
                None => kit.commands.entity(e).despawn(),
            }
        }
        for (at, text, size, fill, edge) in wanted {
            let e = sign(&mut kit, at, text, size, fill, edge);
            kit.commands.entity(e).insert(Sign(format!("{text}{size}")));
        }
    }
}

fn hud(mut commands: Commands, g: Res<Game>, session: Res<Session>, question: Res<Question>, mut photos: Photos, old: Query<Entity, With<PartyHud>>, mut last: Local<String>) {
    let t = &g.tour;
    let flash = g.step == Step::Photo && (2.0..2.18).contains(&g.t);
    let frame = g.step == Step::Photo && g.t > 2.0;
    let hidden = g.step == Step::Intro;
    let key = format!("{:?}{:?}{}{hidden}{flash}{frame}{}{:?}", t, g.big, g.turn, question.open(), g.order);
    redraw(&mut commands, &mut last, key, &old, |p| {
        if hidden {
            return;
        }
        if let Some((_, c, topic)) = g.photo.filter(|_| frame) {
            // Marco de postal: cuatro bandas blancas y el título abajo.
            let paper = hex(0xfffaf0);
            for (x, y, w, h) in [(120.0, 156.0, 1040.0, 26.0), (120.0, 156.0, 26.0, 520.0), (1134.0, 156.0, 26.0, 520.0), (120.0, 590.0, 1040.0, 100.0)] {
                p.spawn((at(x, y, w, h), BackgroundColor(paper)));
            }
            p.spawn(centered(at(120.0, 596.0, 1040.0, 88.0))).with_children(|p| {
                label(p, WORLD[c].souvenirs[topic], 40.0, INK);
                label(p, format!("    {}", WORLD[c].name), 28.0, darken(WORLD[c].color, 0.1));
            });
            if flash {
                p.spawn((at(-400.0, -300.0, 2080.0, 1320.0), BackgroundColor(alpha(Color::WHITE, 0.92))));
            }
            return;
        }
        corner(p, if t.overtime() { format!("Prórroga {} de {EXTRA}", t.round - ROUNDS) } else { format!("Ronda {} de {ROUNDS}", t.round) });
        // Todo en una barra al pie, para no tapar el mapa. Si se pregunta algo, sube a la cabecera
        // de una vez: deslizándose cruzaría el mapa por encima de quien juega.
        let top = if question.open() { 74.0 } else { 612.0 };
        p.spawn((Node { border: UiRect::all(px(RIM)), border_radius: BorderRadius::all(px(20.0)), ..at(20.0, top, 566.0, 92.0) }, dark_glass(0.74))).with_children(|p| {
            p.spawn(centered(at(6.0, 6.0, 118.0, 78.0))).with_children(|p| {
                p.spawn(Node { flex_direction: FlexDirection::Column, align_items: AlignItems::Center, row_gap: px(5.0), ..default() }).with_children(|p| {
                    camera(p, 38.0);
                    label(p, TOPICS[t.topic], 20.0, hex(0xffe08a));
                });
            });
            for (k, (c, done)) in t.targets.iter().enumerate() {
                let w = &WORLD[*c];
                p.spawn((
                    Node { border: UiRect::left(px(7.0)), border_radius: BorderRadius::all(px(14.0)), flex_direction: FlexDirection::Column, justify_content: JustifyContent::Center, padding: UiRect::left(px(9.0)), ..at(128.0 + 144.0 * k as f32, 8.0, 138.0, 72.0) },
                    BackgroundColor(alpha(Color::WHITE, if *done { 0.1 } else { 0.95 })),
                    BorderColor::all(w.color),
                ))
                .with_children(|p| {
                    let name = if *c == 5 { "EE. UU." } else { w.name };
                    let size = (200.0 / name.chars().count() as f32).clamp(15.0, 21.0);
                    p.spawn((Text::new(name), bold(size), TextColor(if *done { alpha(Color::WHITE, 0.55) } else { INK }), TextLayout::new_with_no_wrap()));
                    let s = if *done { "¡Hecha!" } else { w.souvenirs[t.topic] };
                    p.spawn((Text::new(s), font(if s.chars().count() > 14 { 15.0 } else { 17.0 }), TextColor(if *done { hex(0x8ff0b8) } else { GREY }), Node { max_width: px(116.0), ..default() }));
                });
            }
        });
        let n = session.len();
        let (rows, wide) = if n > 4 { (2, 165.0) } else { (1, (660.0 / n as f32).min(216.0)) };
        let lead = (0..n).max_by_key(|i| (t.score(*i), std::cmp::Reverse(*i))).unwrap_or(0);
        p.spawn((Node { border: UiRect::all(px(RIM)), border_radius: BorderRadius::all(px(20.0)), ..at(594.0, top, 666.0, 92.0) }, dark_glass(0.74))).with_children(|p| {
            for i in 0..n {
                let (c, on) = (PLAYER_COLORS[i], g.who() == i);
                let face = photos.portrait(&session.players[i].spec);
                let tall = if rows == 2 { 40.0 } else { 80.0 };
                let (col, row) = if rows == 2 { (i % 4, i / 4) } else { (i, 0) };
                p.spawn((
                    Node { border: UiRect::left(px(5.0)), border_radius: BorderRadius::all(px(13.0)), align_items: AlignItems::Center, column_gap: px(5.0), padding: UiRect::horizontal(px(3.0)), overflow: Overflow::clip(), ..at(3.0 + wide * col as f32, 4.0 + 42.0 * row as f32, wide - 4.0, tall) },
                    BackgroundColor(alpha(Color::WHITE, if on { 0.97 } else { 0.1 })),
                    BorderColor::all(c),
                ))
                .with_children(|p| {
                    let ink = if on { INK } else { Color::WHITE };
                    if rows == 2 {
                        label(p, (i + 1).to_string(), 16.0, if on { darken(c, 0.2) } else { Color::WHITE });
                    }
                    portrait(p, if rows == 2 { 28.0 } else { 46.0 }, c, face);
                    let score = |p: &mut Ui, size: f32| {
                        p.spawn(Node { align_items: AlignItems::Center, column_gap: px(4.0), ..default() }).with_children(|p| {
                            camera(p, size * 1.05);
                            figure(p, t.people[i].photos.len().to_string(), size, if i == lead && !t.people[i].photos.is_empty() { hex(if on { 0xd07a00 } else { 0xffe08a }) } else { ink });
                                                        coin(p, size * 0.92);
                            figure(p, t.people[i].coins.to_string(), size, ink);
                        });
                    };
                    if rows == 2 {
                        score(p, 20.0);
                    } else {
                        p.spawn(Node { flex_direction: FlexDirection::Column, row_gap: px(3.0), ..default() }).with_children(|p| {
                            let name = session.name(i);
                            let size = ((wide - 66.0) * 1.7 / name.chars().count().max(5) as f32).clamp(13.0, 20.0);
                            p.spawn((Text::new(name), bold(size), TextColor(if on { darken(c, 0.2) } else { Color::WHITE }), TextLayout::new_with_no_wrap()));
                            score(p, 21.0);
                        });
                    }
                });
            }
        });
        if let Some(b) = g.big.as_ref().filter(|_| !question.open()) {
            p.spawn((Keyed("número", 0), Tally(b.clone()), Node { border: UiRect::all(px(5.0)), border_radius: BorderRadius::all(px(30.0)), ..centered(at(565.0, 462.0, 150.0, 130.0)) }, BackgroundColor(alpha(Color::WHITE, 0.96)), BorderColor::all(PLAYER_COLORS[g.who()]), soft_shadow(0.4)))
                .with_children(|p| label(p, b.clone(), 84.0, darken(PLAYER_COLORS[g.who()], 0.25)));
        }
    });
}

/// Cámara de fotos dibujada con la interfaz, que la letra no trae ninguna.
fn camera(p: &mut Ui, s: f32) {
    p.spawn(Node { width: px(s * 1.2), height: px(s), flex_shrink: 0.0, ..default() }).with_children(|p| {
        p.spawn((Node { border_radius: BorderRadius::all(px(s * 0.08)), ..at(s * 0.4, s * 0.08, s * 0.4, s * 0.24) }, BackgroundColor(hex(0x46507a))));
        p.spawn((Node { border_radius: BorderRadius::all(px(s * 0.16)), ..at(0.0, s * 0.2, s * 1.2, s * 0.74) }, BackgroundColor(hex(0x5a67a0))));
        p.spawn((Node { border_radius: BorderRadius::MAX, border: UiRect::all(px(s * 0.09)), ..at(s * 0.32, s * 0.29, s * 0.56, s * 0.56) }, BackgroundColor(hex(0x7fd4ff)), BorderColor::all(Color::WHITE)));
        p.spawn((Node { border_radius: BorderRadius::MAX, ..at(s * 0.96, s * 0.3, s * 0.13, s * 0.13) }, BackgroundColor(hex(0xffd23a))));
    });
}

fn coin(p: &mut Ui, s: f32) {
    p.spawn((Node { width: px(s), height: px(s), flex_shrink: 0.0, border_radius: BorderRadius::MAX, border: UiRect::all(px(s * 0.14)), ..default() }, BackgroundColor(hex(0xf6b81c)), BorderColor::all(hex(0xffe48a))));
}

fn phones(g: Res<Game>, party: Res<Party>, session: Res<Session>, seats: Res<Seats>, mut views: ResMut<PhoneViews>) {
    let t = &g.tour;
    for i in (0..t.people.len().min(session.len())).filter(|i| seats.0[*i].online()) {
        let mine = i == g.who() && !matches!(g.step, Step::Intro | Step::Targets | Step::Overtime | Step::Choose | Step::Prizes);
        let hand = t.people[i].cards.iter().map(|c| c.cell(false)).collect();
        let mut sections = vec![Section::new("cartas", "Tu mano", 3, hand), targets(t)];
        if !t.people[i].photos.is_empty() {
            let album = t.people[i].photos.iter().map(|(c, k)| Cell::new(WORLD[*c].name).icon("📷").sub(WORLD[*c].souvenirs[*k]).color(WORLD[*c].color)).collect();
            sections.push(Section::new("lista", "Tu álbum", 1, album));
        }
        let job = mine && g.step == Step::Job;
        views.0[i] = Some(PhoneView::Party {
            title: if mine { "¡Tu turno!".into() } else { "Gira mundial".into() },
            text: party.line().unwrap_or_else(|| format!("Juega {}", session.name(g.who()))),
            stats: stats(t, i),
            sections: if job { vec![] } else { sections },
            action: job.then(|| "¡Parar!".into()),
        });
    }
}

pub fn plugin(app: &mut App) {
    app.init_resource::<Game>();
    crate::rehearsal::prop::<Game>(app);
    install(app, Mode::WorldTour, setup, play, (alive, grow, live, hud, phones).chain());
}

#[cfg(test)]
impl Game {
    /// Prepara un momento concreto, para las capturas: 0 mapa, 1 cruce, 2 foto, 3 turno,
    /// 4 vuelo, 5 travesía y de 6 a 9 en globo, tren, helicóptero y taxi.
    pub fn show(&mut self, what: usize) {
        self.tour.targets = vec![(4, false), (7, false), (0, true)];
        self.tour.topic = 1;
        self.turn = 1;
        match what {
            0 => {
                self.resume = Step::Targets;
                self.go(Step::Targets);
            }
            1 => {
                self.tour.people[1].at = 2;
                self.steps = 3;
                self.turn = 0;
                self.go(Step::Walk);
            }
            2 => {
                let c = std::env::var("COUNTRY").ok().and_then(|c| c.parse().ok()).unwrap_or(4);
                self.tour.targets[0].0 = c;
                self.tour.people[1].at = globe::country_node(c);
                self.tour.people[1].coins = 30;
                self.go(Step::Land);
            }
            4 | 5 => {
                // De un aeropuerto a otro, o de un puerto a otro.
                let ship = what == 5;
                let from = map().iter().position(|n| n.place == if ship { Place::Port("Sudáfrica") } else { Place::Airport("Oeste de EE. UU.") }).unwrap_or(0);
                let to = globe::sisters(from)[if ship { 0 } else { 1 }];
                self.tour.people[1].at = from;
                let path = if ship { globe::seaway(from, to) } else { globe::airway(from, to) };
                self.send(1, to, path, 5.0, false);
                self.ride = Some(if ship { Ride::Ship } else { Ride::Plane });
                self.go(Step::Flight);
            }
            6..=9 => {
                // De camino, en cada transporte de casilla a casilla.
                self.tour.people[1].at = 1;
                self.send(1, 2, globe::road(1, 2), 6.0, false);
                self.ride = Some([Ride::Balloon, Ride::Train, Ride::Copter, Ride::Taxi][what - 6]);
                self.steps = 3;
                self.go(Step::Walk);
            }
            _ => {
                self.tour.people[0].cards.extend([Card::Copter, Card::Super, Card::Train(5)]);
                self.turn = 0;
                self.go(Step::Turn);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tour(n: usize) -> Tour {
        Tour::new(n, &mut rand::rng())
    }

    #[test]
    fn everybody_starts_in_germany_with_ten_coins_and_five_cards() {
        let t = tour(8);
        assert_eq!((t.targets.len(), t.open().len()), (3, 3));
        for p in &t.people {
            assert_eq!((p.coins, p.cards.len(), p.photos.len()), (10, 5, 0));
            assert!(map()[p.at].next.contains(&globe::country_node(0)), "la salida está al lado de Alemania");
            assert!(p.cards.iter().all(|c| matches!(c, Card::Normal(1..=3))));
        }
    }

    #[test]
    fn six_transport_cards_with_their_prices() {
        let v = Card::vehicles(&mut rand::rng());
        assert_eq!(v.len(), 6);
        assert_eq!(v.map(Card::price), [5, 5, 10, 10, 10, 20]);
        assert!(matches!(v[0], Card::Train(4..=6)));
        let mut t = tour(2);
        t.people[0].coins = 12;
        assert!(t.buy(0, Card::Copter));
        assert!(!t.buy(0, Card::Train(4)), "con 2 monedas no llega");
        assert_eq!((t.people[0].coins, t.people[0].cards.len()), (2, 6));
    }

    #[test]
    fn photos_cost_ten_and_close_the_destination() {
        let mut t = tour(2);
        t.targets = vec![(4, false), (7, false), (2, false)];
        t.topic = 1;
        t.people[0].at = globe::country_node(4);
        t.people[0].coins = 9;
        assert_eq!(t.photograph(0), None);
        t.people[0].coins = 25;
        assert_eq!(t.photograph(0), Some((4, 1)));
        assert_eq!((t.people[0].coins, t.people[0].photos.clone()), (15, vec![(4, 1)]));
        // Ya visitado: no vale para nadie más.
        t.people[1].at = t.people[0].at;
        t.people[1].coins = 50;
        assert_eq!(t.photograph(1), None);
        assert_eq!(t.open(), [7, 2]);
        assert!(!t.over);
    }

    #[test]
    fn new_destinations_change_topic_and_countries() {
        let mut t = tour(4);
        for _ in 0..50 {
            let (topic, old) = (t.topic, t.targets.clone());
            t.draw(&mut rand::rng());
            assert_ne!(t.topic, topic);
            assert!(t.targets.iter().all(|x| !x.1 && old.iter().all(|o| o.0 != x.0)));
        }
    }

    #[test]
    fn the_first_overtime_photo_counts_twice_and_ends_the_game() {
        let mut t = tour(3);
        t.round = ROUNDS + 1;
        let c = t.targets[0].0;
        t.people[2].at = globe::country_node(c);
        t.people[2].coins = 10;
        assert!(t.photograph(2).is_some());
        assert_eq!((t.people[2].photos.len(), t.over), (2, true));
        assert_eq!(t.finale().places, [2, 2, 1]);
    }

    #[test]
    fn prizes_and_ties() {
        let mut t = tour(5);
        assert_eq!(t.reward(&[1, 2, 3, 4, 5]), [10, 5, 3, 1, 1]);
        assert!(t.versus(4, &[2, 2, 2, 2, 1]));
        assert_eq!(t.people[4].coins, 26);
        assert!(!t.versus(4, &[1, 1, 1, 1, 2]));
        assert_eq!(t.people[0].coins, 25);
        // Mismas fotos: desempatan las monedas.
        assert_eq!(t.finale().places, [2, 3, 4, 5, 1]);
        assert_eq!(t.last(), 3);
    }

    #[test]
    fn empty_hands_are_dealt_again() {
        let mut t = tour(2);
        let rng = &mut rand::rng();
        for left in [4, 3, 2, 1, 5] {
            t.spend(0, 0, rng);
            assert_eq!(t.people[0].cards.len(), left);
        }
    }

    #[test]
    fn events_do_what_they_say() {
        let rng = &mut rand::rng();
        let name = |i: usize| format!("J{}", i + 1);
        for _ in 0..200 {
            let mut t = tour(4);
            for (i, p) in t.people.iter_mut().enumerate() {
                p.at = 10 + i;
                p.cards.push(Card::Taxi);
            }
            let old = t.clone();
            let total = |t: &Tour| t.people.iter().map(|p| p.coins).sum::<i64>();
            for e in Event::ALL {
                let mut t = old.clone();
                let (hit, text) = t.event(e, 1, name, rng);
                assert!(!text.is_empty());
                assert!(t.people.iter().all(|p| p.coins >= 0 && !p.cards.is_empty()));
                match e {
                    Event::Ufo => assert_eq!((t.people[1].at, t.people[hit.unwrap()].at), (10 + hit.unwrap(), 11)),
                    Event::Fleet => assert!((0..4).all(|i| t.people[i].at != old.people[i].at)),
                    Event::Thief => assert_eq!((t.people[1].cards.len(), t.people[hit.unwrap()].cards.len()), (7, 5)),
                    Event::Snatch => assert_eq!((t.people[1].cards.len(), t.people[hit.unwrap()].cards.len()), (7, 5)),
                    Event::Toll => assert_eq!(total(&t), 35),
                    // Con 10 o menos lo pierde todo.
                    Event::Gift => assert_eq!((t.people[1].coins, t.people[hit.unwrap()].coins), (20, 0)),
                    Event::Presents => assert!((13..=28).contains(&t.people[1].coins) && total(&t) == 40),
                    Event::Share => assert!(t.people.iter().all(|p| p.coins == 10)),
                    Event::Balloons => assert!(t.people[hit.unwrap()].cards.iter().all(|c| *c == Card::Balloon)),
                    Event::Tornado => assert!(t.people[hit.unwrap()].at < map().len()),
                    Event::Belly => assert!(t.people[hit.unwrap()].ill),
                    Event::Meeting => assert!(t.people.iter().all(|p| p.at == t.people[0].at)),
                }
            }
        }
        // Reparto, desde la ronda 7; dolor de barriga, de la 4 a la 6.
        assert_eq!([6, 7].map(|r| Event::Share.fits(r)), [false, true]);
        assert_eq!([3, 4, 6, 7].map(|r| Event::Belly.fits(r)), [false, true, true, false]);
    }

    /// Solo con CPU se consiguen fotos a buen ritmo: ni una eternidad ni un paseo.
    #[test]
    fn bots_travel_well() {
        let rng = &mut rand::rng();
        let mut photos = 0;
        for _ in 0..80 {
            let mut t = tour(4);
            for _ in 0..ROUNDS {
                t.reward(&[1, 2, 3, 4]);
                for who in 0..4 {
                    let k = t.bot_card(who);
                    let steps = match t.spend(who, k, rng) {
                        Card::Normal(k) | Card::Train(k) => k as usize,
                        Card::Balloon => rng.random_range(3..=8),
                        Card::Taxi => 2,
                        Card::Copter => 8,
                        Card::Plane => 0,
                        Card::Super => {
                            t.people[who].at = globe::country_node(t.open()[0]);
                            0
                        }
                    };
                    let mut prev = None;
                    for left in (1..=steps).rev() {
                        let (_, to) = t.best_walk(who, prev, left);
                        prev = Some(t.people[who].at);
                        t.people[who].at = to;
                    }
                    t.photograph(who);
                    if t.open().is_empty() {
                        t.draw(rng);
                    }
                    // Lo que da la casilla, como en la partida de verdad.
                    match map()[t.people[who].at].place {
                        Place::Job => t.people[who].coins += 5,
                        Place::Train => t.people[who].cards.push(Card::Train(5)),
                        Place::Shop | Place::Country(_) => {
                            let offer = Card::vehicles(rng);
                            if let Some(k) = t.bot_shop(who, &offer[..3]) {
                                t.people[who].coins -= offer[k].price();
                                t.people[who].cards.push(offer[k]);
                            }
                        }
                        _ => {}
                    }
                }
            }
            photos += t.people.iter().map(|p| p.photos.len()).sum::<usize>();
        }
        assert!((3 * 80..=24 * 80).contains(&photos), "{photos} fotos en 80 partidas");
    }
}
