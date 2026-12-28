//! Gira mundial: diez rondas por el mapa, con cartas de movimiento, transportes y tiendas.
//! Gana quien vuelva a casa con más fotos.

use std::collections::HashMap;
use std::f32::consts::{PI, TAU};

use bevy::light::NotShadowCaster;
use bevy::prelude::*;
use rand::Rng;
use rand::seq::{IndexedRandom, SliceRandom};

use super::globe_map::{self as globe, COUNTRIES, Place, TOPICS, WORLD, map};
use super::*;
use crate::minigames::{Actor, burst};
use crate::network::{PhoneView, PhoneViews, Section};
use crate::sky::{Look, Mood};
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
        let v: Vec<i64> = places.iter().map(|p| PRIZES.get(p - 1).copied().unwrap_or(1)).collect();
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

/// Camino de un avatar entre dos puntos.
#[derive(Clone, Copy, Debug)]
struct Motion {
    from: Vec3,
    to: Vec3,
    t: f32,
    dur: f32,
    arc: f32,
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

    /// Lleva a alguien a otra casilla.
    fn send(&mut self, i: usize, from: usize, to: usize, dur: f32, arc: f32) {
        self.tour.people[i].at = to;
        let far = from != to;
        self.motion[i] = far.then(|| Motion { from: globe::floor(from) + if arc > 1.0 { self.place(i, from) } else { Vec3::ZERO }, to: globe::floor(to), t: 0.0, dur, arc });
    }

    /// Hueco de cada cual cuando comparten casilla.
    fn place(&self, i: usize, node: usize) -> Vec3 {
        let here: Vec<usize> = (0..self.tour.people.len()).filter(|k| self.tour.people[*k].at == node && self.motion[*k].is_none()).collect();
        if here.len() < 2 {
            return Vec3::ZERO;
        }
        let k = here.iter().position(|k| *k == i).unwrap_or(0) as f32;
        let a = k / here.len() as f32 * TAU + 0.5;
        Vec3::new(a.cos(), 0.0, a.sin()) * if here.len() > 4 { 0.68 } else { 0.48 }
    }

    fn tune(&self) -> Tune {
        if self.tour.overtime() { Tune::WorldTourOvertime } else { Tune::WorldTour }
    }
}

const SCALE: f32 = 0.6;
const WIDE: (Vec3, Vec3) = (Vec3::new(0.0, 53.0, 31.0), Vec3::new(0.0, 0.0, -2.0));

fn follow(at: Vec3) -> (Vec3, Vec3) {
    (at + Vec3::new(0.0, 9.6, 8.4), at + Vec3::new(0.0, 0.6, -0.6))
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
                s.say(None, "Gira mundial", "Consigue 10 monedas, llega a un destino y hazte la foto. ¡Gana quien tenga más!", hex(0x1583b5), 6.6);
            }
            if g.t > 6.8 {
                g.resume = Step::Choose;
                g.go(Step::Targets);
            }
        }
        Step::Targets => {
            if first {
                s.rig.speed = 2.2;
                s.rig.aim(WIDE.0, WIDE.1, 0.6);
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
                s.rig.aim(WIDE.0, WIDE.1, 0.6);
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
                let (e, l) = follow(globe::floor(g.tour.people[who].at));
                s.rig.aim(e, l, 0.6);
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
            if !g.still() {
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
                let at = globe::floor(at);
                s.rig.aim(at + Vec3::new(0.0, 12.5, 9.5), at, 0.6);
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
            if let Some(Some(m)) = g.motion.get(who).copied() {
                let k = (m.t / m.dur).clamp(0.0, 1.0);
                let p = m.from.lerp(m.to, k) + Vec3::Y * m.arc * 4.0 * k * (1.0 - k);
                s.rig.aim(p + Vec3::new(0.0, 6.5, 11.0), p, 0.6);
            } else {
                s.sound(Sfx::Land);
                let (e, l) = follow(globe::floor(g.tour.people[who].at));
                s.rig.aim(e, l, 0.6);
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
                let at = globe::floor(globe::country_node(c));
                let m = globe::monument_at(c);
                let m = Vec3::new(m.x, globe::height(m), m.y);
                // De frente a los dos: el monumento detrás y quien posa delante.
                let back = (at - m).with_y(0.0).normalize_or(Vec3::Z);
                let side = Vec3::new(back.z, 0.0, -back.x);
                s.rig.speed = 3.0;
                s.rig.aim(at + back * 4.6 + side * 0.9 + Vec3::Y * 1.7, m.lerp(at, 0.45) + Vec3::Y * 0.75, 0.6);
                s.party.tune = Tune::Photo;
                let extra = if g.tour.over { ". ¡Y una foto extra!" } else { "" };
                s.say(Some(who), format!("¡Foto en {}!", WORLD[c].name), format!("{}{extra}", WORLD[c].souvenirs[topic]), MINT, 5.6);
                s.buzz(who, Haptic::Good);
            }
            if g.t >= 2.0 && g.t - dt < 2.0 {
                s.sound(Sfx::Shutter);
                burst_here(&mut s, globe::floor(globe::country_node(c)) + Vec3::Y * 1.5, GOLD);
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
                    let to = g.tour.people[i].at;
                    if to != from {
                        g.send(i, from, to, 2.4, 5.0);
                    }
                }
                if !g.still() {
                    s.rig.aim(WIDE.0, WIDE.1, 0.6);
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
                s.rig.aim(WIDE.0, WIDE.1, 0.6);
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
    let dur = if g.ride.is_some() { 0.34 } else { 0.42 };
    g.send(who, from, to, dur, 0.0);
    s.sound(Sfx::Hop);
    s.rig.speed = 3.0;
    let (e, l) = follow(globe::floor(to));
    s.rig.aim(e, l, 0.6);
}

fn fly_to(s: &mut Stage, g: &mut Game, who: usize, from: usize, to: usize, ride: Ride) {
    g.ride = Some(ride);
    let far = globe::floor(from).distance(globe::floor(to));
    g.send(who, from, to, 1.6 + far * 0.05, if ride == Ride::Ship { 0.0 } else { 1.5 + far * 0.1 });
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

/// Faro sobre un destino activo.
#[derive(Component)]
struct Beacon(usize);
#[derive(Component)]
struct Vehicle(Ride);
/// Rótulos de los países y de quien tiene el turno.
#[derive(Component)]
struct Sign;

/// Dibujo de una casilla.
fn paint(p: Place) -> Image {
    let c = p.color();
    let ink = darken(c, 0.55);
    let v = Vec2::new;
    let mut a = Painter::new(224, Color::srgb(0.98, 0.96, 0.92));
    a.circle(Vec2::ZERO, 0.9, c).fill(lighten(c, 0.14).with_alpha(0.7), |q| q.length() - 0.62);
    let word = |a: &mut Painter, t: &str, y: f32| {
        let h = (1.5 / (t.chars().count() as f32 * 0.92)).min(0.4);
        a.text(t, v(0.012, y - 0.02), 0.0, h, ink).text(t, v(0.0, y), 0.0, h, Color::WHITE);
    };
    let w = Color::WHITE;
    match p {
        Place::Country(5) => word(&mut a, "EE. UU.", 0.0),
        Place::Country(c) => word(&mut a, &WORLD[c].name.to_uppercase(), 0.0),
        Place::Start => word(&mut a, "SALIDA", 0.0),
        Place::Versus => {
            word(&mut a, "1 VS", 0.22);
            word(&mut a, "TODOS", -0.28);
        }
        Place::Surprise => {
            a.text("?", v(0.03, -0.04), 0.0, 0.98, ink).text("?", Vec2::ZERO, 0.0, 0.98, w);
        }
        Place::Job => {
            a.circle(v(0.03, -0.04), 0.52, ink).circle(Vec2::ZERO, 0.52, hex(0xffe48a)).circle(Vec2::ZERO, 0.42, hex(0xf6c02c));
            a.text("10", Vec2::ZERO, 0.0, 0.36, hex(0x8a5a08));
        }
        Place::Shop => {
            a.polygon(&[v(-0.5, 0.2), v(0.5, 0.2), v(0.58, -0.55), v(-0.58, -0.55)], w);
            a.line(&[v(-0.24, 0.2), v(-0.2, 0.48), v(0.0, 0.58), v(0.2, 0.48), v(0.24, 0.2)], 0.055, w);
            a.circle(v(0.0, -0.16), 0.17, c);
        }
        Place::Train => {
            a.rect(v(0.0, 0.08), v(0.4, 0.46), 0.14, w).rect(v(0.0, 0.24), v(0.28, 0.16), 0.05, ink);
            a.circle(v(-0.2, -0.18), 0.075, hex(0xffc83a)).circle(v(0.2, -0.18), 0.075, hex(0xffc83a));
            a.line(&[v(-0.22, -0.42), v(-0.42, -0.66)], 0.05, w).line(&[v(0.22, -0.42), v(0.42, -0.66)], 0.05, w).line(&[v(-0.32, -0.55), v(0.32, -0.55)], 0.035, w);
        }
        Place::Airport(_) => {
            a.ellipse(Vec2::ZERO, v(0.13, 0.66), w);
            a.polygon(&[v(0.0, 0.22), v(0.68, -0.16), v(0.68, -0.32), v(0.0, -0.1), v(-0.68, -0.32), v(-0.68, -0.16)], w);
            a.polygon(&[v(0.0, -0.36), v(0.28, -0.56), v(0.28, -0.66), v(-0.28, -0.66), v(-0.28, -0.56)], w);
        }
        Place::Port(_) => {
            a.circle(v(0.0, 0.5), 0.17, w).circle(v(0.0, 0.5), 0.08, c);
            a.line(&[v(0.0, 0.36), v(0.0, -0.6)], 0.065, w).line(&[v(-0.28, 0.16), v(0.28, 0.16)], 0.055, w);
            let hook: Vec<Vec2> = (0..=12).map(|k| Vec2::from_angle(PI + k as f32 / 12.0 * PI) * 0.52 + v(0.0, -0.1)).collect();
            a.line(&hook, 0.065, w);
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
        let art = std::mem::take(&mut g.art);
        let order: Vec<usize> = (0..n).collect();
        *g = Game { tour: Tour::new(n, &mut rand::rng()), order, art, motion: vec![None; n], ..default() };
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
    }
    mood.cut(Look::DAY);
    let root = s.root();
    let kit = &mut s.kit;
    let (toy, sea) = (kit.mats.toy.clone(), kit.mats.sea.clone());
    let mut kids = vec![];
    let parts: [(&'static str, fn() -> Geo, bool); 4] = [("gira: tierra", globe::land, true), ("gira: decorado", globe::dressing, true), ("gira: caminos", globe::trail, false), ("gira: monumentos", monuments, true)];
    for (name, make, shadow) in parts {
        let mesh = kit.cached(name, make);
        let mut e = kit.commands.spawn((Mesh3d(mesh), MeshMaterial3d(toy.clone()), Transform::IDENTITY));
        if !shadow {
            e.insert(NotShadowCaster);
        }
        kids.push(e.id());
    }
    let mesh = kit.cached("gira: mar", || {
        let mut w = Geo::new();
        w.tex(Tex::Water).surface(120, 80, false, |u, v| Vec3::new((u * 2.0 - 1.0) * 62.0, 0.0, (1.0 - 2.0 * v) * 42.0), |_, _| Color::WHITE);
        // Turquesa junto a la costa y más hondo mar adentro.
        w.weigh(|p, _| Vec4::new((-globe::shore(Vec2::new(p.x, p.z)) / 7.0).clamp(0.05, 0.62), 0.0, 0.0, 1.0));
        w
    });
    kids.push(kit.commands.spawn((Mesh3d(mesh), MeshMaterial3d(sea), Transform::IDENTITY, NotShadowCaster)).id());
    let top = kit.cached("gira: casilla", || {
        let mut t = Geo::new();
        t.disc(Vec3::ZERO, 0.8, Color::WHITE);
        t.map_uv(|p| Vec2::new(0.5 + p.x / 1.7, 0.5 + p.z / 1.7));
        t
    });
    let base = kit.cached("gira: peana", || {
        let mut t = Geo::new();
        t.tex(Tex::Masonry).cylinder(Vec3::NEG_Y * 0.4, 0.92, 0.395, 0.06, hex(0xf6efe2));
        t
    });
    for (i, node) in map().iter().enumerate() {
        let at = globe::floor(i);
        let m = g.art[&kind(node.place)].clone();
        kids.push(kit.commands.spawn((Mesh3d(base.clone()), MeshMaterial3d(toy.clone()), Transform::from_translation(at))).id());
        kids.push(kit.commands.spawn((Mesh3d(top.clone()), MeshMaterial3d(m), Transform::from_translation(at + Vec3::Y * 0.012), NotShadowCaster)).id());
    }
    let glow = kit.paint(hex(0xffd23a), true);
    let mark = kit.cached("gira: faro", || {
        let mut m = Geo::new();
        m.prism(&[Vec2::new(-0.42, 0.5), Vec2::new(0.0, -0.4), Vec2::new(0.42, 0.5)], 0.3, Transform::IDENTITY, Color::WHITE);
        m
    });
    for k in 0..3 {
        kids.push(kit.commands.spawn((Mesh3d(mark.clone()), MeshMaterial3d(glow.clone()), Transform::from_scale(Vec3::splat(1e-3)), NotShadowCaster, Beacon(k))).id());
    }
    kit.adopt(root, &kids);
    for i in 0..n {
        let at = globe::floor(g.tour.people[i].at) + g.place(i, g.tour.people[i].at);
        s.player(root, i, Transform::from_translation(at).with_scale(Vec3::splat(SCALE)), Anim::Idle);
    }
    if g.step == Step::Intro {
        let home = globe::floor(g.tour.people[0].at);
        s.rig.cut_to(home + Vec3::new(1.0, 2.6, 5.4), home + Vec3::Y * 0.7, 0.6);
        s.rig.speed = 0.8;
        s.rig.aim(WIDE.0, WIDE.1, 0.6);
    } else {
        let (e, l) = follow(globe::floor(g.tour.people[g.who()].at));
        s.rig.cut_to(e, l, 0.6);
    }
}

fn monuments() -> Geo {
    let mut g = Geo::new();
    for c in 0..COUNTRIES {
        let p = globe::monument_at(c);
        g.append(&globe::monument(c), Transform::from_xyz(p.x, globe::height(p) - 0.03, p.y).with_scale(Vec3::splat(1.05)));
    }
    g
}

/// Avatares, transportes, faros y rótulos.
fn alive(
    time: Res<Time>,
    g: Res<Game>,
    session: Res<Session>,
    mut kit: Kit,
    mut actors: Query<(Entity, &Actor, &mut Transform, &mut AvatarAnim), (Without<Vehicle>, Without<Beacon>)>,
    mut vehicles: Query<(Entity, &Vehicle, &mut Transform), Without<Beacon>>,
    mut beacons: Query<(&Beacon, &mut Transform)>,
    signs: Query<Entity, With<Sign>>,
    mut shown: Local<String>,
) {
    let (now, dt) = (time.elapsed_secs(), time.delta_secs());
    if g.tour.people.is_empty() {
        return;
    }
    let who = g.who();
    let mut active = None;
    let mut spot = Transform::IDENTITY;
    for (e, a, mut t, mut anim) in &mut actors {
        let i = a.0;
        let Some(p) = g.tour.people.get(i) else { continue };
        let mine = i == who;
        if let Some(m) = g.motion[i] {
            let k = (m.t / m.dur).clamp(0.0, 1.0);
            t.translation = m.from.lerp(m.to, k) + Vec3::Y * m.arc * 4.0 * k * (1.0 - k);
            let d = m.to - m.from;
            let yaw = d.x.atan2(d.z);
            t.rotation = t.rotation.slerp(Quat::from_rotation_y(yaw), (dt * 12.0).min(1.0));
            anim.play(if mine && g.ride.is_some() { Anim::Sit } else if m.arc > 1.0 { Anim::Tumble } else { Anim::Run });
        } else {
            let want = globe::floor(p.at) + g.place(i, p.at);
            t.translation = t.translation.lerp(want, (dt * 10.0).min(1.0));
            // En el cruce sigue de cara a donde iba; al parar, saluda a la cámara.
            let moving = mine && matches!(g.step, Step::Walk | Step::Fork | Step::Number);
            if !moving {
                let face = match g.photo {
                    Some((w, c, _)) if w == i => {
                        let m = globe::monument_at(c);
                        let d = map()[p.at].at - m;
                        d.x.atan2(d.y) + 0.2
                    }
                    _ => 0.0,
                };
                t.rotation = t.rotation.slerp(Quat::from_rotation_y(face), (dt * 6.0).min(1.0));
            }
            anim.play(match g.step {
                Step::Photo if mine => if g.t > 1.0 { Anim::Cheer } else { Anim::Wave },
                Step::Walk if mine => Anim::Run,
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
    // El transporte va pegado a quien viaja.
    let mut found = false;
    for (e, v, mut t) in &mut vehicles {
        if Some(v.0) != g.ride {
            kit.commands.entity(e).despawn();
            continue;
        }
        found = true;
        (t.translation, t.rotation) = (spot.translation, spot.rotation);
    }
    if let Some(r) = g.ride.filter(|_| !found) {
        let mesh = match r {
            Ride::Train => kit.cached("gira: tren", globe::locomotive),
            Ride::Balloon => kit.cached("gira: globo", globe::hot_air),
            Ride::Taxi => kit.cached("gira: taxi", globe::taxi),
            Ride::Copter => kit.cached("gira: helicóptero", globe::helicopter),
            Ride::Ship => kit.cached("gira: barco", || {
                let mut b = Geo::new();
                b.append(&globe::ship(), Transform::from_rotation(Quat::from_rotation_y(-PI / 2.0)));
                b
            }),
            Ride::Plane | Ride::Super => kit.cached("gira: avión", globe::plane),
        };
        let m = kit.mats.toy.clone();
        kit.commands.spawn((Mesh3d(mesh), MeshMaterial3d(m), Transform { scale: Vec3::splat(0.8), ..spot }, Vehicle(r), SceneRoot, DespawnOnExit(Screen::Party)));
    }
    for (b, mut t) in &mut beacons {
        let on = g.tour.targets.get(b.0).filter(|x| !x.1);
        let size = if let Some((c, _)) = on {
            let at = globe::floor(globe::country_node(*c));
            t.translation = at + Vec3::Y * (2.3 + 0.16 * (now * 3.0 + b.0 as f32).sin());
            t.rotation = Quat::from_rotation_y(now * 1.6);
            1.0
        } else {
            0.0
        };
        t.scale = Vec3::splat((t.scale.x + (size - t.scale.x) * (dt * 6.0).min(1.0)).max(1e-3));
    }
    let key = format!("{:?}{who}{}", g.tour.targets, active.is_some());
    if *shown != key || signs.is_empty() {
        *shown = key;
        signs.iter().for_each(|e| kit.commands.entity(e).despawn());
        let mut put = |at: WorldLabel, text: &str, size: f32, fill: Color, edge: Color| {
            let e = sign(&mut kit, at, text, size, fill, edge);
            kit.commands.entity(e).insert(Sign);
        };
        for (c, w) in WORLD.iter().enumerate() {
            let on = g.tour.active(c);
            let at = globe::floor(globe::country_node(c)) + Vec3::Y * if on { 3.25 } else { 0.0 };
            if on {
                put(WorldLabel::point(at), w.name, 25.0, hex(0xffe27a), hex(0x4a2a08));
            }
        }
        if let Some(e) = active {
            put(WorldLabel::over(e, 1.5), session.name(who), 22.0, Color::WHITE, darken(PLAYER_COLORS[who], 0.35));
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
        // Los tres destinos, siempre a la vista.
        p.spawn((Node { border: UiRect::all(px(RIM)), border_radius: BorderRadius::all(px(18.0)), ..at(20.0, 74.0, 206.0, 226.0) }, dark_glass(0.68))).with_children(|p| {
            p.spawn(centered(at(0.0, 6.0, 204.0, 32.0))).with_children(|p| label(p, TOPICS[t.topic], 21.0, hex(0xffe08a)));
            for (k, (c, done)) in t.targets.iter().enumerate() {
                let w = &WORLD[*c];
                p.spawn((
                    Node { border: UiRect::left(px(6.0)), border_radius: BorderRadius::all(px(12.0)), flex_direction: FlexDirection::Column, justify_content: JustifyContent::Center, padding: UiRect::left(px(10.0)), ..at(8.0, 42.0 + 60.0 * k as f32, 188.0, 54.0) },
                    BackgroundColor(alpha(Color::WHITE, if *done { 0.08 } else { 0.94 })),
                    BorderColor::all(w.color),
                ))
                .with_children(|p| {
                    label(p, if *done { format!("✓ {}", w.name) } else { w.name.to_string() }, 20.0, if *done { alpha(Color::WHITE, 0.6) } else { INK });
                    let s = w.souvenirs[t.topic];
                    p.spawn((Text::new(s), font((290.0 / s.chars().count() as f32).clamp(11.5, 15.5)), TextColor(if *done { alpha(Color::WHITE, 0.5) } else { GREY }), TextLayout::new_with_no_wrap()));
                });
            }
        });
        let mut order: Vec<usize> = (0..session.len()).collect();
        order.sort_by_key(|i| (std::cmp::Reverse(t.score(*i)), *i));
        let lines: Vec<Line> = order
            .into_iter()
            .map(|i| Line { who: i, main: plural(t.people[i].photos.len(), "foto"), sub: coins(t.people[i].coins) })
            .collect();
        scores(p, &session, &mut photos, &lines, Some(g.who()));
        if let Some(b) = g.big.as_ref().filter(|_| !question.open()) {
            p.spawn((Node { border: UiRect::all(px(5.0)), border_radius: BorderRadius::all(px(30.0)), ..centered(at(565.0, 540.0, 150.0, 130.0)) }, BackgroundColor(alpha(Color::WHITE, 0.96)), BorderColor::all(PLAYER_COLORS[g.who()]), soft_shadow(0.4)))
                .with_children(|p| label(p, b.clone(), 84.0, darken(PLAYER_COLORS[g.who()], 0.25)));
        }
    });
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
    install(app, Mode::WorldTour, setup, play, (alive, hud, phones).chain());
}

#[cfg(test)]
impl Game {
    /// Prepara un momento concreto, para las capturas: 0 mapa, 1 cruce, 2 foto, 3 turno.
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
                self.tour.people[1].at = globe::country_node(4);
                self.tour.people[1].coins = 30;
                self.go(Step::Land);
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
