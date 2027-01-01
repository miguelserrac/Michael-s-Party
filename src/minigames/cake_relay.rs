//! Relevos con tarta: dos mostradores, cinco tramos y una tarta de cinco pisos que no quiere
//! llegar entera. Quien la lleva corre y la equilibra; quien espera echa nata o merengue.

use std::collections::VecDeque;
use std::f32::consts::{FRAC_PI_2, PI, TAU};

use super::decor::*;
use super::shared::*;
use super::table::*;
use super::*;
use crate::avatar::{Anim, AvatarAnim};
use crate::booth::dressed;
use crate::network::{Choice, Pad};
use crate::textures::Tex;

/// Obrador al amanecer: luz de horno, cálida y suave.
pub const LOOK: Look = Look {
    sun: hex(0xffe6c4),
    lux: 7_600.0,
    ambient: hex(0xffeede),
    brightness: 900.0,
    haze: hex(0xffe2c8),
    fog: (70.0, 180.0),
    ..Look::INDOOR
};

// ---------------------------------------------------------------- Reglas

/// Donde se entrega la tarta, a cada lado; quien la recibe espera `REACH` más allá.
const HALF: f32 = 6.2;
const REACH: f32 = 1.25;
const TRACK: f32 = 2.0 * HALF + REACH;
const LEGS: usize = 5;
const TIERS: usize = 5;
/// Pisos de la tarta de repuesto: uno solo, para que tirar la tuya a posta nunca salga a cuenta.
const SPARE: usize = 1;
/// Pisos que vale llegar antes, y segundos que se espera al otro equipo.
const BONUS: usize = 1;
const CHASE: f32 = 8.0;
const LIMIT: f32 = 58.0;
const RUN: f32 = 3.5;
const WALK: f32 = 1.15;
/// Fuerza de inclinar el móvil, y lo que se endereza ella sola al ir despacio. Lo segundo no
/// basta: sin mirar la tarta ni inclinar no se llega lejos.
const CONTROL: f32 = 4.2;
const SETTLE: f32 = 4.0;
/// Tirón hacia atrás de cada arranque: ir a golpecitos la acaba venciendo.
const KICK: f32 = 0.5;
/// Segundos que alguien aguanta con la tarta en la mano antes de soltarla sin mirar.
const PATIENCE: f32 = 2.4;
const PASS: f32 = 0.45;
/// Lo que tarda cada pinche en rellenar su manga pastelera: a destiempo, y en el momento justo.
const REFILL: [f32; 2] = [7.0, 4.0];
/// Cuánto hace un golpe de nata o de merengue, según se lance a destiempo o en el momento justo.
const PUNCH: [f32; 2] = [0.2, 1.2];
/// Segundos que se puede correr sin soltar antes de que la tarta empiece a protestar.
const HASTE: f32 = 1.5;

/// Obstáculos del mostrador.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Trap {
    /// Charco de caramelo: corriendo, se patina.
    Syrup,
    /// Montaña de tortitas: corriendo, se salta y se aterriza mal.
    Pancakes,
    /// Barrera de barquillos que sube y baja.
    Wafers,
}

const SPOTS: [f32; 3] = [-3.5, 0.0, 3.5];
const PUDDLE: f32 = 1.05;

/// Altura de la barrera, de 0 a 1.
fn gate(t: f32) -> f32 {
    let k = (t / 2.7).fract() * 2.7;
    if k < 1.25 { 0.0 } else if k < 1.45 { (k - 1.25) / 0.2 } else if k < 2.5 { 1.0 } else { 1.0 - (k - 2.5) / 0.2 }
}

/// ¿Está a punto de subir? Tiembla para avisar.
fn gate_warns(t: f32) -> bool {
    (0.75..1.25).contains(&((t / 2.7).fract() * 2.7))
}

/// Altura del suelo sobre las tortitas, a `d` de su centro.
fn hump(d: f32) -> f32 {
    let k = (1.0 - d.abs() / 1.15).clamp(0.0, 1.0);
    0.46 * k * k * (3.0 - 2.0 * k)
}

fn way(leg: usize) -> f32 {
    if leg.is_multiple_of(2) { 1.0 } else { -1.0 }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum State {
    Carry,
    /// En la entrega, esperando a que alguien la coja.
    Offer(f32),
    /// De mano en mano.
    Pass(f32),
    /// Sin tarta: vuelve corriendo a por la de repuesto.
    Back,
    Done(f32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Grade {
    Perfect,
    Good,
    Clumsy,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Event {
    /// Se caen pisos: cuántos y hacia dónde.
    Fall { side: usize, tiers: usize, to: f32 },
    /// Ha caído el último.
    Ruin(usize),
    /// Tarta de repuesto en las manos.
    Fresh(usize),
    Trip(usize),
    Hop(usize),
    Skid(usize),
    Offer(usize),
    Taken(usize, Grade),
    Finish(usize),
}

#[derive(Clone, Copy, Debug, Default)]
struct Input {
    run: bool,
    tilt: f32,
    grab: bool,
    /// Ayuda callada a una persona, de 0 a 1. La CPU nunca la lleva.
    aid: f32,
}

/// Cuánto se ayuda a las personas según el nivel de la CPU. No se dice en pantalla.
const AID: [f32; 3] = [1.0, 0.85, 0.0];

/// Un equipo en carrera, sin escena.
#[derive(Clone, Debug)]
struct Crew {
    people: Vec<usize>,
    leg: usize,
    /// Metros recorridos del tramo.
    p: f32,
    speed: f32,
    state: State,
    tiers: usize,
    /// Cuánto se vence la tarta, hacia la derecha en positivo: a 1 se cae un piso.
    lean: f32,
    rate: f32,
    /// Segundos sin que pueda caer otro piso.
    grace: f32,
    /// Segundos de nata que la pega.
    glue: f32,
    /// Segundos de subidón de azúcar.
    sugar: f32,
    /// Segundos trastabillando.
    stun: f32,
    /// Cuánto se nota que mira la tarta y la corrige, de 0 a 1. Quien sacude el móvil a ciegas no lo sube.
    trust: f32,
    /// Hacia dónde inclinaba la última vez.
    lately: f32,
    /// Cuánto rato lleva corriendo sin soltar.
    haste: f32,
    /// ¿Ya venía corriendo?
    pressing: bool,
    /// Desfase de sus pasos.
    seed: f32,
}

impl Crew {
    fn new(people: Vec<usize>, seed: f32) -> Self {
        Self { people, leg: 0, p: 0.0, speed: 0.0, state: State::Carry, tiers: TIERS, lean: 0.0, rate: 0.0, grace: 0.0, glue: 0.0, sugar: 0.0, stun: 0.0, haste: 0.0, trust: 0.0, lately: 0.0, pressing: false, seed }
    }

    /// Quién lleva la tarta en el tramo `leg`.
    fn who(&self, leg: usize) -> usize {
        self.people[leg % self.people.len()]
    }

    fn carrier(&self) -> usize {
        self.who(self.leg)
    }

    /// Quién la coge en la próxima entrega: con el equipo entero en una sola persona, ella misma.
    fn next(&self) -> Option<usize> {
        (self.leg + 1 < LEGS).then(|| self.who(self.leg + 1))
    }

    fn x(&self) -> f32 {
        way(self.leg) * (self.p - HALF - REACH)
    }

    /// Metros recorridos en total.
    fn far(&self) -> f32 {
        self.leg as f32 * TRACK + self.p
    }

    /// Lo que de verdad cuenta: la inclinación y el latigazo que lleva.
    fn whip(&self) -> f32 {
        self.lean + 0.16 * self.rate
    }

    /// Cuanta más tarta, más se tambalea.
    fn height(&self) -> f32 {
        [0.0, 0.34, 0.52, 0.7, 0.86, 1.0][self.tiers.min(TIERS)]
    }

    fn done(&self) -> Option<f32> {
        if let State::Done(t) = self.state { Some(t) } else { None }
    }

    /// ¿Tiene delante un obstáculo, y a cuánto?
    fn ahead(&self, course: &[Trap; 3]) -> Option<(Trap, f32)> {
        let dir = way(self.leg);
        SPOTS.iter().zip(course).map(|(s, k)| (*k, (s - self.x()) * dir)).filter(|(_, d)| *d > -0.2).min_by(|a, b| a.1.total_cmp(&b.1))
    }

    fn step(&mut self, side: usize, input: Input, course: &[Trap; 3], t: f32, dt: f32, out: &mut Vec<Event>) {
        for v in [&mut self.grace, &mut self.glue, &mut self.sugar, &mut self.stun] {
            *v = (*v - dt).max(0.0);
        }
        if input.tilt.abs() > 0.2 {
            if self.lately * input.tilt < 0.0 {
                self.trust -= 0.7;
            }
            self.lately = input.tilt;
            if self.lean.abs() > 0.15 {
                self.trust += if input.tilt * self.lean < 0.0 { 5.0 } else { -3.0 } * dt;
            }
            self.trust = self.trust.clamp(0.0, 1.0);
        }
        let rushing = input.run && self.state == State::Carry;
        self.haste = (self.haste + if rushing { dt } else { -3.0 * dt }).clamp(0.0, 10.0);
        let aid = input.aid * self.trust;
        // Los obstáculos perdonan del todo solo con la ayuda completa.
        let mercy = ((2.0 * input.aid - 1.0) * self.trust).max(0.0);
        let dir = way(self.leg);
        let mut shove = 0.0;
        match self.state {
            State::Carry => {
                let x = self.x();
                let slippery = SPOTS.iter().zip(course).any(|(s, k)| *k == Trap::Syrup && (s - x).abs() < PUDDLE);
                let mut goal = if self.stun > 0.0 { 0.0 } else if input.run { RUN * if self.sugar > 0.0 { 1.22 } else { 1.0 } } else { WALK };
                if slippery && input.run {
                    goal *= 0.8;
                }
                // Frena solo un poco antes de lo que le haría tropezar.
                if goal > 1.8 && mercy > 0.0 && self.ahead(course).is_some_and(|(k, d)| match k {
                    Trap::Wafers => (0.3..1.7).contains(&d) && (gate_warns(t) || gate(t) > 0.1),
                    _ => d < 1.2,
                }) {
                    goal += (1.8 - goal) * mercy;
                }
                let was = self.speed;
                self.speed += (goal - was) * (1.0 - (-if goal > was { 3.0 } else { 5.0 } * dt).exp());
                if slippery && self.speed > WALK * 1.5 {
                    shove = 4.4 * (1.0 - mercy) * (t * 5.0 + self.seed).sin().signum();
                    if (t * 2.0) as i32 != ((t - dt) * 2.0) as i32 {
                        out.push(Event::Skid(side));
                    }
                }
                let before = self.p;
                self.p += self.speed * dt;
                for (s, k) in SPOTS.iter().zip(course) {
                    let at = dir * s + HALF + REACH;
                    match k {
                        // Un paso antes de la barrera: corriendo se tropieza; andando, se espera.
                        Trap::Wafers if gate(t) > 0.45 && before <= at - 0.55 && self.p > at - 0.55 => {
                            self.p = at - 0.55;
                            if self.speed > 1.9 {
                                self.p -= 0.35;
                                self.stun = 0.8;
                                self.rate += dir * 2.6 * (1.0 - mercy);
                                out.push(Event::Trip(side));
                            }
                            self.speed = 0.0;
                        }
                        Trap::Pancakes if before < at && self.p >= at => {
                            if self.speed > 2.2 {
                                self.rate += dir * 1.7 * (1.0 - mercy);
                                out.push(Event::Hop(side));
                            } else {
                                self.rate += dir * 0.35;
                            }
                        }
                        _ => {}
                    }
                }
                // Al acelerar, la tarta se queda atrás; al frenar, se va hacia delante.
                self.rate -= dir * (self.speed - was) * 0.2;
                if input.run && !self.pressing && self.stun <= 0.0 {
                    self.rate -= dir * KICK;
                }
                self.pressing = input.run;
                if self.p >= TRACK {
                    // El instante exacto de llegada, sin redondear al fotograma.
                    let t = t - (self.p - TRACK) / self.speed.max(0.5);
                    self.p = TRACK;
                    self.rate += dir * self.speed * 0.42;
                    self.speed = 0.0;
                    self.state = if self.leg + 1 == LEGS { State::Done(t) } else { State::Offer(0.0) };
                    out.push(if self.leg + 1 == LEGS { Event::Finish(side) } else { Event::Offer(side) });
                }
            }
            State::Offer(since) => {
                let late = since >= PATIENCE;
                self.state = State::Offer(since + dt);
                if since > 0.2 && (input.grab || late) {
                    let w = self.whip();
                    let grade = if w.abs() < 0.17 && !late { Grade::Perfect } else if w.abs() < 0.5 { Grade::Good } else { Grade::Clumsy };
                    match grade {
                        Grade::Perfect => (self.lean, self.rate, self.sugar, self.glue) = (0.0, 0.0, 2.4 + PASS, self.glue.max(0.9 + PASS)),
                        Grade::Good => self.rate *= 0.5,
                        Grade::Clumsy => self.rate += w.signum() * 2.4,
                    }
                    self.state = State::Pass(0.0);
                    out.push(Event::Taken(side, grade));
                }
            }
            State::Pass(since) => {
                self.state = State::Pass(since + dt);
                if since >= PASS {
                    self.leg += 1;
                    self.p = 0.0;
                    self.speed = 0.0;
                    self.state = State::Carry;
                }
            }
            State::Back => {
                self.p -= 6.5 * dt;
                if self.p <= 0.0 {
                    (self.p, self.speed, self.tiers) = (0.0, 0.0, SPARE);
                    (self.lean, self.rate, self.grace) = (0.0, 0.0, 1.0);
                    self.state = State::Carry;
                    out.push(Event::Fresh(side));
                }
                return;
            }
            State::Done(_) => {
                self.lean *= 1.0 - 3.0 * dt;
                self.rate = 0.0;
                return;
            }
        }
        // Péndulo del revés: parado se endereza solo; corriendo, cada vez se vence más.
        let v = (self.speed / RUN).clamp(0.0, 1.2);
        let h = self.height();
        let mut firm = SETTLE + (-(0.3 + 2.4 * h) - SETTLE) * (v * v * (3.0 - 2.0 * v.min(1.0))).min(1.0);
        let mut damp = 0.75;
        let mut pull = CONTROL * input.tilt.clamp(-1.0, 1.0);
        if input.tilt.abs() > 0.05 {
            if input.tilt * self.lean < 0.0 {
                damp += 0.7 * aid;
                if firm < 0.0 {
                    firm *= 1.0 - 0.7 * aid;
                }
            } else {
                // Pasarse corrigiendo cuesta menos.
                pull *= 1.0 - aid;
            }
        }
        if self.glue > 0.0 {
            (firm, damp) = (firm.max(5.0), 4.5);
            shove *= 0.4;
        }
        // Quien no suelta nunca lo paga: el paso le retumba cada vez más.
        let steps = v * h * 1.5 * (1.0 + 0.65 * (self.haste - HASTE).max(0.0)) * ((t * 2.3 + self.seed).sin() + 0.7 * (t * 3.9 + self.seed * 2.0).sin());
        self.rate += (-firm * self.lean - damp * self.rate + pull + steps + shove) * dt;
        self.lean += self.rate * dt;
        let whip = self.whip();
        if self.grace > 0.0 {
            // Un respiro después de cada susto: no se cae todo de golpe.
            self.lean = self.lean.clamp(-0.85, 0.85);
        } else if whip.abs() > 1.0 {
            let tiers = if whip.abs() > 1.35 { 2 } else { 1 }.min(self.tiers);
            self.tiers -= tiers;
            out.push(Event::Fall { side, tiers, to: whip.signum() });
            self.lean *= 0.4;
            self.rate *= -0.15;
            self.grace = 0.9 + 1.5 * aid;
            self.speed *= 0.5;
            if self.tiers == 0 {
                (self.speed, self.lean, self.rate) = (0.0, 0.0, 0.0);
                self.state = State::Back;
                out.push(Event::Ruin(side));
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Treat {
    /// Nata para pegar la tarta propia.
    Cream,
    /// Merengue para la ajena.
    Meringue,
}

/// La carrera de los dos equipos.
#[derive(Clone, Debug)]
struct Race {
    crews: [Crew; 2],
    course: [Trap; 3],
    /// Quién ha llegado antes.
    first: Option<usize>,
}

impl Race {
    fn new(people: [Vec<usize>; 2], order: usize, seeds: [f32; 2]) -> Self {
        use Trap::*;
        let course = [[Syrup, Wafers, Pancakes], [Pancakes, Syrup, Wafers], [Wafers, Pancakes, Syrup], [Syrup, Pancakes, Wafers], [Pancakes, Wafers, Syrup], [Wafers, Syrup, Pancakes]][order % 6];
        let [a, b] = people;
        Self { crews: [Crew::new(a, seeds[0] * 9.0), Crew::new(b, seeds[1] * 9.0)], course, first: None }
    }

    fn step(&mut self, input: [Input; 2], t: f32, dt: f32) -> Vec<Event> {
        let mut out = vec![];
        // A pasitos: el tambaleo es el mismo con pocos fotogramas que con muchos.
        let n = (dt / 0.017).ceil().max(1.0);
        for k in 0..n as usize {
            for side in 0..2 {
                let grab = input[side].grab && k == 0;
                self.crews[side].step(side, Input { grab, ..input[side] }, &self.course, t + k as f32 * dt / n, dt / n, &mut out);
            }
        }
        if self.first.is_none() {
            self.first = match [0, 1].map(|s: usize| self.crews[s].done()) {
                [Some(a), Some(b)] if a != b => Some((b < a) as usize),
                [Some(_), None] => Some(0),
                [None, Some(_)] => Some(1),
                _ => None,
            };
        }
        out
    }

    /// Cuántos esperan en un equipo; a quien va solo le echa una mano el ratón pinche.
    fn helpers(&self, side: usize) -> usize {
        (self.crews[side].people.len() - 1).max(1)
    }

    /// ¿Es buen momento? La nata, si la tarta propia se tambalea; el merengue, si la rival corre.
    fn ripe(&self, side: usize, treat: Treat) -> bool {
        let c = &self.crews[if treat == Treat::Cream { side } else { 1 - side }];
        c.state == State::Carry && c.glue <= 0.0 && match treat {
            Treat::Cream => c.whip().abs() > 0.3,
            Treat::Meringue => c.speed > 1.9,
        }
    }

    /// Cae un golpe de nata o de merengue. Entre todos los que esperan suman siempre lo mismo.
    fn land(&mut self, from: usize, treat: Treat, dir: f32, punch: f32) {
        let power = punch / self.helpers(from) as f32;
        let side = if treat == Treat::Cream { from } else { 1 - from };
        let c = &mut self.crews[side];
        if c.tiers == 0 || c.done().is_some() {
            return;
        }
        match treat {
            Treat::Cream => {
                c.glue = (c.glue + 1.2 * power).min(3.0);
                c.rate *= 1.0 - 0.6 * power;
            }
            Treat::Meringue => {
                let bite = if c.glue > 0.0 { 0.25 } else if c.speed > 1.9 { 1.0 } else { 0.4 };
                c.rate += dir * 1.6 * power * bite;
            }
        }
    }

    /// Segundos que le quedan al que falta por llegar.
    fn hurry(&self, t: f32) -> Option<f32> {
        let f = self.first?;
        (self.crews[1 - f].done().is_none()).then(|| self.crews[f].done().unwrap_or(t) + CHASE - t)
    }

    fn points(&self, side: usize) -> usize {
        self.crews[side].tiers + if self.leader() == Some(side) { BONUS } else { 0 }
    }

    /// Quien llegó antes o, si nadie ha llegado, quien va por delante.
    fn leader(&self) -> Option<usize> {
        let far = [self.crews[0].far(), self.crews[1].far()];
        self.first.or((far[0] != far[1]).then_some((far[1] > far[0]) as usize))
    }

    /// Quién va ganando ahora mismo en puntos, haya llegado o no.
    fn ahead(&self) -> Option<usize> {
        let score = |s: usize| (self.points(s), self.crews[s].tiers);
        (score(0) != score(1)).then(|| (score(1) > score(0)) as usize)
    }

    /// Con los mismos puntos, gana la tarta más entera.
    fn winner(&self) -> Option<usize> {
        // Quien no llega a la mesa se queda sin fiesta, salvo que no llegue nadie.
        let score = |s: usize| (self.first.is_none() || self.crews[s].done().is_some(), self.points(s), self.crews[s].tiers);
        match score(0).cmp(&score(1)) {
            std::cmp::Ordering::Greater => Some(0),
            std::cmp::Ordering::Less => Some(1),
            std::cmp::Ordering::Equal => None,
        }
    }

    /// Se acaba cuando el que falta por llegar ya no puede ganar.
    fn over(&self, t: f32) -> bool {
        t >= LIMIT || self.crews.iter().all(|c| c.done().is_some()) || self.first.is_some_and(|f| {
            self.hurry(t).is_some_and(|s| s <= 0.0) || self.crews[1 - f].tiers < self.crews[f].tiers + BONUS
        })
    }
}

// ---------------------------------------------------------------- La CPU

/// Cómo lleva, recibe y ayuda la CPU, según su nivel: 0, 1 o 2.
#[derive(Clone, Debug)]
struct Brain {
    level: usize,
    /// Lo que ha visto de la tarta: siempre va un poco por detrás.
    seen: VecDeque<(f32, f32, f32)>,
    running: bool,
    /// Mano temblorosa.
    shake: f32,
    /// En qué tramo está y ante qué obstáculos se acordará de frenar.
    leg: usize,
    wary: [bool; 4],
    /// Cuándo volverá a mirar si hace falta una mano.
    look: f32,
}

impl Brain {
    fn new(level: usize) -> Self {
        Self { level, seen: default(), running: false, shake: 0.0, leg: usize::MAX, wary: [false; 4], look: 1.0 + 2.0 * rand::random::<f32>() }
    }

    fn watch(&mut self, c: &Crew, t: f32) -> (f32, f32) {
        self.seen.push_back((t, c.lean, c.rate));
        let lag = [0.3, 0.27, 0.24][self.level];
        while self.seen.len() > 1 && self.seen[1].0 <= t - lag {
            self.seen.pop_front();
        }
        // Entre dos fotogramas, a medias: la CPU juega igual de bien con 30 por segundo que con 60.
        let a = self.seen[0];
        let b = self.seen.get(1).copied().unwrap_or(a);
        let k = ((t - lag - a.0) / (b.0 - a.0).max(1e-4)).clamp(0.0, 1.0);
        (a.1 + (b.1 - a.1) * k, a.2 + (b.2 - a.2) * k)
    }

    /// Llevar la tarta.
    fn drive(&mut self, c: &Crew, course: &[Trap; 3], t: f32, dt: f32) -> Input {
        if self.leg != c.leg {
            self.leg = c.leg;
            self.wary = std::array::from_fn(|_| rand::random::<f32>() < [0.56, 0.66, 0.76][self.level]);
            self.running = false;
        }
        let (lean, rate) = self.watch(c, t);
        self.shake += (-self.shake * 2.0 + (rand::random::<f32>() - 0.5) * [11.0, 11.2, 11.4][self.level] * (0.02 / dt.max(1e-3)).sqrt()) * dt;
        let tilt = (-([1.6, 1.8, 2.0][self.level] * lean + [0.8, 0.76, 0.72][self.level] * rate) + self.shake).clamp(-1.0, 1.0);
        let (stop, go) = ([0.4, 0.48, 0.55][self.level], [0.12, 0.17, 0.22][self.level]);
        let danger = (lean + 0.16 * rate).abs();
        self.running = if self.running { danger < stop } else { danger < go };
        let mut run = self.running;
        if let Some((trap, d)) = c.ahead(course) {
            let spot = SPOTS.iter().position(|s| ((s - c.x()) * way(c.leg) - d).abs() < 0.01).unwrap_or(0);
            let brake = match trap {
                Trap::Syrup => d < PUDDLE + 0.7,
                Trap::Pancakes => (0.0..0.95).contains(&d),
                // Si no le va a dar tiempo a pasar, frena.
                Trap::Wafers => (0.3..1.7).contains(&d) && { let at = t + d / RUN; gate(at) > 0.1 || gate(at + 0.15) > 0.1 },
            };
            run &= !(brake && self.wary[spot]);
        }
        // Y llega a la entrega sin derrapar.
        run &= !(self.wary[3] && c.leg + 1 < LEGS && TRACK - c.p < 0.9);
        Input { run, tilt, ..default() }
    }

    /// Coger la tarta en la entrega.
    fn grab(&mut self, c: &Crew, t: f32, dt: f32) -> bool {
        let (lean, rate) = self.watch(c, t);
        let window = [0.42, 0.33, 0.24][self.level];
        matches!(c.state, State::Offer(s) if s > 0.3) && (lean + 0.16 * rate).abs() < window && rand::random::<f32>() < 9.0 * dt
    }

    /// Echar una mano, o un merengue.
    fn help(&mut self, race: &Race, side: usize, from: f32, t: f32) -> Option<Treat> {
        if t < self.look {
            return None;
        }
        self.look = t + [0.6, 0.48, 0.36][self.level];
        let (own, foe) = (&race.crews[side], &race.crews[1 - side]);
        let sharp = rand::random::<f32>() < [0.35, 0.48, 0.6][self.level];
        if own.state == State::Carry && own.whip().abs() > 0.55 && own.glue <= 0.0 && sharp {
            return Some(Treat::Cream);
        }
        let push = (foe.x() - from).signum();
        if foe.state == State::Carry && foe.glue <= 0.0 && foe.speed > 2.0 && foe.whip() * push > 0.2 && sharp {
            return Some(Treat::Meringue);
        }
        // Y de vez en cuando, porque sí.
        (rand::random::<f32>() < [0.12, 0.085, 0.05][self.level]).then(|| if rand::random::<f32>() < 0.5 { Treat::Cream } else { Treat::Meringue })
    }
}

/// Una nata o un merengue por el aire.
#[derive(Clone, Copy, Debug)]
struct Shot {
    id: usize,
    who: usize,
    side: usize,
    treat: Treat,
    from: f32,
    left: f32,
    /// ¿Se ha lanzado en buen momento?
    ripe: bool,
}

impl Shot {
    fn flight(treat: Treat) -> f32 {
        if treat == Treat::Cream { 0.55 } else { 0.95 }
    }

    /// Por dónde va, de 0 a 1.
    fn k(&self) -> f32 {
        (1.0 - self.left / Self::flight(self.treat)).clamp(0.0, 1.0)
    }
}

/// Las mangas pasteleras de quienes esperan, y las cabezas de la CPU. Los dos últimos
/// puestos son los ratones pinche, que solo ayudan a quien no tiene a nadie.
#[derive(Clone, Debug)]
struct Kitchen {
    brains: Vec<Brain>,
    /// Lo que le falta a cada cual para poder lanzar.
    rest: Vec<f32>,
    air: Vec<Shot>,
    thrown: usize,
}

impl Kitchen {
    fn new(n: usize, level: impl Fn(usize) -> usize) -> Self {
        Self { brains: (0..n + 2).map(|i| Brain::new(level(i))).collect(), rest: (0..n + 2).map(|_| 2.0 + 2.0 * rand::random::<f32>()).collect(), air: vec![], thrown: 0 }
    }

    fn side(race: &Race, i: usize, n: usize) -> usize {
        if i < n { race.crews[1].people.contains(&i) as usize } else { i - n }
    }

    /// ¿Está esperando turno, con las manos libres?
    fn idle(&self, race: &Race, i: usize) -> bool {
        let n = self.brains.len() - 2;
        let c = &race.crews[Self::side(race, i, n)];
        if i >= n {
            return c.people.len() == 1;
        }
        c.carrier() != i && !(matches!(c.state, State::Offer(_) | State::Pass(_)) && c.next() == Some(i))
    }

    /// Lanza, si puede.
    fn throw(&mut self, race: &Race, who: usize, treat: Treat, from: f32) -> bool {
        if self.rest[who] > 0.0 || !self.idle(race, who) {
            return false;
        }
        let side = Self::side(race, who, self.brains.len() - 2);
        let ripe = race.ripe(side, treat);
        self.rest[who] = REFILL[ripe as usize];
        self.thrown += 1;
        self.air.push(Shot { id: self.thrown, who, side, treat, from, left: Shot::flight(treat), ripe });
        true
    }

    /// Llevar la tarta, o recibirla, cuando lo hace la CPU.
    fn lead(&mut self, race: &Race, side: usize, t: f32, dt: f32) -> Input {
        let c = &race.crews[side];
        self.brains[c.carrier()].drive(c, &race.course, t, dt)
    }

    fn grab(&mut self, race: &Race, side: usize, t: f32, dt: f32) -> bool {
        let c = &race.crews[side];
        c.next().is_some_and(|next| self.brains[next].grab(c, t, dt))
    }

    /// Los que esperan y lleva la CPU, y los ratones.
    fn help(&mut self, race: &Race, bot: impl Fn(usize) -> bool, place: impl Fn(usize) -> f32, t: f32) {
        let n = self.brains.len() - 2;
        for i in 0..n + 2 {
            if self.rest[i] <= 0.0 && self.idle(race, i) && (i >= n || bot(i)) {
                let side = Self::side(race, i, n);
                if let Some(treat) = self.brains[i].help(race, side, place(i), t) {
                    self.throw(race, i, treat, place(i));
                }
            }
        }
    }

    /// Vuela lo que hay por el aire. Devuelve lo que acaba de caer.
    fn fly(&mut self, race: &mut Race, dt: f32) -> Vec<Shot> {
        self.rest.iter_mut().for_each(|r| *r = (*r - dt).max(0.0));
        self.air.iter_mut().for_each(|s| s.left -= dt);
        let (down, up) = self.air.iter().partition::<Vec<Shot>, _>(|s| s.left <= 0.0);
        self.air = up;
        for s in &down {
            let at = race.crews[1 - s.side].x();
            race.land(s.side, s.treat, (at - s.from).signum(), PUNCH[s.ripe as usize]);
        }
        down
    }
}

// ---------------------------------------------------------------- Escena

/// El mostrador rojo, delante y abajo; el azul, detrás y arriba.
const LANE_Y: [f32; 2] = [0.0, 4.15];
const LANE_Z: [f32; 2] = [1.9, -1.0];
/// Carril del fondo, por donde vuelve quien ya ha entregado.
const BACK: f32 = -1.05;
/// Dónde quedan las manos que agarran el pie: hacia delante y hacia arriba, para 1,8 de alto.
const GRIP: Vec2 = Vec2::new(0.47, 1.66);
/// Del agarre al plato.
const STEM: f32 = 0.56;
const SIZE: f32 = 1.06;
/// Radio y alto de cada piso.
const TIER: [(f32, f32); TIERS] = [(0.72, 0.41), (0.6, 0.38), (0.48, 0.35), (0.37, 0.32), (0.27, 0.29)];
const SPONGE: [Color; TIERS] = [hex(0x8a5234), hex(0xff9dbb), hex(0x9fe0c4), hex(0xffe08a), hex(0xfff6e8)];
const ICING: [Color; TIERS] = [hex(0xfff3e0), hex(0xfffafa), hex(0xff8fae), hex(0x8a5234), hex(0xffc2d6)];
/// La mesa de la fiesta y el alto de su tablero, y los terrones del ratón.
const TABLE: Vec3 = Vec3::new(8.75, 0.0, -1.2);
const TABLE_TOP: f32 = 0.72;
const MOUSE: Vec3 = Vec3::new(1.75, 0.42, -1.72);

/// Cómo está un jugador en el mostrador.
#[derive(Clone, Copy, Debug)]
struct Body {
    /// (x, desplazamiento desde el centro de su carril).
    at: Vec2,
    yaw: f32,
    /// Segundos que le quedan de lanzar y de celebrar.
    toss: f32,
    joy: f32,
    /// Su tamaño: aquí los altos y los bajos se llevan menos.
    size: f32,
}

impl Body {
    /// Dónde agarra el pie de la tarta, respecto a sus zapatos.
    fn grip(&self) -> Vec3 {
        Vec3::Y * GRIP.y * self.size + Quat::from_rotation_y(self.yaw) * Vec3::Z * GRIP.x * self.size
    }
}

/// Bamboleo a la vista: cada piso va a remolque del de abajo.
#[derive(Clone, Copy, Debug, Default)]
struct Wobble {
    lag: [(f32, f32); TIERS],
    /// Aplastón al caer o al cambiar de manos.
    squash: (f32, f32),
}

impl Wobble {
    fn step(&mut self, lean: f32, dt: f32) {
        let n = (dt / 0.02).ceil().max(1.0);
        let h = dt / n;
        for _ in 0..n as usize {
            let mut below = lean;
            for (k, (x, v)) in self.lag.iter_mut().enumerate() {
                *v += ((below - *x) * (190.0 - 24.0 * k as f32) - *v * 9.0) * h;
                *x += *v * h;
                below = *x;
            }
            let (x, v) = &mut self.squash;
            *v += (-*x * 260.0 - *v * 11.0) * h;
            *x += *v * h;
        }
    }

    /// Dónde va cada piso respecto a las manos, sin contar lo que se inclina el plato.
    fn layout(&self) -> [Transform; TIERS] {
        let (mut p, mut angle) = (Vec3::Y * (STEM + 0.07), 0.0f32);
        let flat = 1.0 + self.squash.0.clamp(-0.22, 0.22);
        std::array::from_fn(|k| {
            let x = self.lag[k].0;
            angle += 0.045 * (k + 1) as f32 * x;
            // Además de girar, cada piso patina un poco sobre el de abajo.
            p += Vec3::new(angle.cos(), -angle.sin(), 0.0) * 0.055 * k as f32 * x;
            let t = Transform { translation: p, rotation: Quat::from_rotation_z(-angle), scale: Vec3::new(2.0 - flat, flat, 2.0 - flat) };
            p += t.rotation * Vec3::Y * TIER[k].1 * flat;
            t
        })
    }
}

#[derive(Resource)]
pub(crate) struct Bakery {
    teams: Teams,
    race: Race,
    kitchen: Kitchen,
    /// Ayuda para las personas, según el nivel de la partida.
    aid: f32,
    bodies: Vec<Body>,
    /// Lo que sigue el rótulo de cada jugador.
    marks: Vec<Entity>,
    trays: [Entity; 2],
    tiers: [Vec<Entity>; 2],
    wobble: [Wobble; 2],
    /// Dónde está cada bandeja.
    tray_at: [Vec3; 2],
    gates: [Entity; 2],
    mice: [Entity; 2],
    /// Segundos de brazo en alto de cada ratón.
    squeak: [f32; 2],
    shots: Vec<(usize, Entity, Vec3)>,
    /// Lo último que ha lanzado cada uno.
    last: Vec<Option<u8>>,
    /// ¿Tenía el botón pulsado en el fotograma anterior?
    held: Vec<bool>,
    /// Plastas por caer: cuándo, dónde y de qué piso.
    splats: Vec<(f32, Vec3, usize)>,
    hop: [f32; 2],
    beat: f32,
    ended: Option<f32>,
}

pub fn plugin(app: &mut App) {
    install(app, MinigameId::CakeRelay, setup, (play, marker).chain());
}

/// El marcador de arriba: una mitad por equipo, con su color.
#[derive(Component)]
struct Marker;
#[derive(Component)]
struct Half(usize);
#[derive(Component)]
enum Line {
    Tiers(usize),
    Leg(usize),
}
/// El «1.º» dorado de quien va ganando en puntos.
#[derive(Component)]
struct First(usize);

/// Quién va ganando a ojos de la tele: cambia solo si dura, para que no parpadee.
#[derive(Default)]
struct Ahead {
    shown: Option<usize>,
    since: f32,
    now: f32,
}

impl Ahead {
    fn follow(&mut self, side: Option<usize>, t: f32) -> Option<usize> {
        if t < self.now {
            *self = default();
        }
        self.now = t;
        if side == self.shown {
            self.since = t;
        } else if t - self.since > 0.5 {
            (self.shown, self.since) = (side, t);
        }
        self.shown
    }
}

#[allow(clippy::type_complexity)]
fn marker(
    mut commands: Commands,
    s: Res<Bakery>,
    run: Res<Run>,
    old: Query<Entity, With<Marker>>,
    mut halves: Query<(&Half, &mut BackgroundColor, &mut BorderColor)>,
    mut lines: Query<(&Line, &mut Text)>,
    mut firsts: Query<(&First, &mut Visibility)>,
    mut ahead: Local<Ahead>,
) {
    if s.ended.is_some() {
        old.iter().for_each(|e| commands.entity(e).despawn());
        return;
    }
    if old.is_empty() {
        let e = canvas(&mut commands, 9, |p| {
            p.spawn(Node { column_gap: px(8.0), ..centered(at(0.0, 10.0, 1280.0, 60.0)) }).with_children(|p| {
                for side in 0..2 {
                    let row = if side == 0 { FlexDirection::Row } else { FlexDirection::RowReverse };
                    p.spawn((
                        Node { width: px(344.0), height: px(58.0), flex_direction: row, column_gap: px(12.0), padding: UiRect::horizontal(px(14.0)), border: UiRect::all(px(4.0)), border_radius: BorderRadius::all(px(18.0)), ..centered(Node::default()) },
                        BackgroundColor(TEAM[side]),
                        BorderColor::all(Color::WHITE),
                        soft_shadow(0.3),
                        Half(side),
                    ))
                    .with_children(|p| {
                        p.spawn((Text::new(""), bold(30.0), TextColor(Color::WHITE), TextLayout::new_with_no_wrap(), Line::Tiers(side)));
                        p.spawn((Text::new(""), bold(20.0), TextColor(Color::WHITE), TextLayout::new_with_no_wrap(), Line::Leg(side)));
                        p.spawn((Node { width: px(46.0), height: px(34.0), border_radius: BorderRadius::all(px(12.0)), ..centered(Node::default()) }, BackgroundColor(GOLD), Visibility::Hidden, First(side)))
                            .with_children(|p| {
                                p.spawn((Text::new("1.º"), bold(24.0), TextColor(NIGHT), TextLayout::new_with_no_wrap()));
                            });
                    });
                }
            });
        });
        commands.entity(e).insert((Marker, SceneRoot, DespawnOnExit(Screen::Minigame)));
        return;
    }
    let top = ahead.follow(s.race.ahead(), run.t);
    for (h, mut back, mut rim) in &mut halves {
        let first = top == Some(h.0);
        back.set_if_neq(BackgroundColor(if first { TEAM[h.0] } else { mix(TEAM[h.0], NIGHT, 0.42) }));
        rim.set_if_neq(BorderColor::all(if first { GOLD } else { alpha(Color::WHITE, 0.3) }));
    }
    for (f, mut v) in &mut firsts {
        v.set_if_neq(if top == Some(f.0) { Visibility::Inherited } else { Visibility::Hidden });
    }
    for (line, mut text) in &mut lines {
        let now = match *line {
            Line::Tiers(side) => pisos(s.race.crews[side].tiers),
            Line::Leg(side) => {
                let c = &s.race.crews[side];
                match (c.state, s.race.hurry(run.t)) {
                    (State::Done(_), _) if s.race.first == Some(side) => "¡ha llegado antes!".into(),
                    (State::Done(_), _) => "¡en la mesa!".into(),
                    (_, Some(left)) => format!("¡le quedan {} s!", left.max(0.0).ceil()),
                    (State::Back, _) => format!("repite el {}", c.leg + 1),
                    _ => format!("tramo {} de {LEGS}", c.leg + 1),
                }
            }
        };
        if text.0 != now {
            text.0 = now;
        }
    }
}

/// Churrito de nata en espiral.
fn dollop(g: &mut Geo, at: Vec3, s: f32, c: Color) {
    g.tex(Tex::Plain).lathe(at, &[(0.0, -0.1 * s), (0.9 * s, 0.0), (s, 0.28 * s), (0.72 * s, 0.62 * s), (0.78 * s, 0.78 * s), (0.44 * s, 1.15 * s), (0.46 * s, 1.26 * s), (0.0, 1.8 * s)], 10, c);
}

fn cherry(g: &mut Geo, at: Vec3, s: f32) {
    g.tex(Tex::Skin).ball(at + Vec3::Y * s * 0.85, s, hex(0xe0243c));
    g.tex(Tex::Plain).tube(&[at + Vec3::Y * s * 1.7, at + Vec3::new(0.25 * s, 2.6 * s, 0.0), at + Vec3::new(0.95 * s, 3.3 * s, 0.0)], 0.12 * s, hex(0x5c8a3a));
}

/// Un piso de la tarta: bizcocho, glaseado que chorrea, puntilla de nata y la cinta del equipo.
fn tier(k: usize, side: usize) -> Geo {
    let (r, h) = TIER[k];
    let (sponge, icing) = (SPONGE[k], ICING[k]);
    let mut g = Geo::new();
    g.tex(Tex::Sand).lathe(Vec3::ZERO, &[(0.0, 0.0), (r * 0.96, 0.0), (r, 0.03), (r, h * 0.84), (r * 0.97, h * 0.9)], 40, sponge);
    // Relleno a media altura.
    g.tex(Tex::Plain).torus(Vec3::Y * h * 0.27, r * 0.985, 0.028, lighten(icing, 0.2));
    // Glaseado: tapa abombada y goterones desiguales.
    g.lathe(Vec3::ZERO, &[(r * 1.02, h * 0.74), (r * 1.045, h * 0.86), (r * 1.0, h * 0.97), (r * 0.9, h), (0.0, h)], 40, icing);
    let drips = (r * 22.0) as usize;
    for j in 0..drips {
        let a = j as f32 / drips as f32 * TAU;
        let d = h * (0.16 + 0.26 * dice(j * 3 + k * 41));
        let p = Vec3::new(a.cos() * r * 1.02, h * 0.76, a.sin() * r * 1.02);
        g.capsule(p, p - Vec3::Y * d, 0.042, 0.05, icing);
    }
    // Cinta del equipo y perlas en el pie.
    g.tex(Tex::Cloth).lathe(Vec3::ZERO, &[(r * 1.012, h * 0.08), (r * 1.02, h * 0.1), (r * 1.02, h * 0.3), (r * 1.012, h * 0.32)], 40, TEAM[side]);
    let pearls = (r * 30.0) as usize;
    for j in 0..pearls {
        let a = j as f32 / pearls as f32 * TAU;
        g.tex(Tex::Plain).ellipsoid_res(Vec3::new(a.cos() * r * 1.02, 0.03, a.sin() * r * 1.02), Vec3::splat(0.045), CREAM, 8, 6);
    }
    // Corona de nata alrededor del piso siguiente; así también queda bonita sin él.
    let crown = (r * 15.0) as usize + 1;
    for j in 0..crown {
        let a = (j as f32 + 0.5) / crown as f32 * TAU;
        dollop(&mut g, Vec3::new(a.cos() * r * 0.88, h, a.sin() * r * 0.88), 0.066, lighten(icing, 0.35));
    }
    if k + 1 == TIERS {
        cherry(&mut g, Vec3::Y * h, 0.12);
    }
    g
}

fn tier_mesh(kit: &mut Kit, k: usize, side: usize) -> Handle<Mesh> {
    kit.cached_kind("piso de tarta", k * 2 + side, || tier(k, side))
}

/// Pieza suelta que solo se construye la primera vez.
fn piece(kit: &mut Kit, name: &'static str, kind: usize, at: Transform, make: impl FnOnce() -> Geo) -> Entity {
    let (mesh, m) = (kit.cached_kind(name, kind, make), kit.mats.toy.clone());
    kit.commands.spawn((Mesh3d(mesh), MeshMaterial3d(m), at)).id()
}

fn tier_toy(kit: &mut Kit, k: usize, side: usize, at: Transform) -> Entity {
    let (mesh, m) = (tier_mesh(kit, k, side), kit.mats.toy.clone());
    kit.commands.spawn((Mesh3d(mesh), MeshMaterial3d(m), at)).id()
}

/// Plato dorado con su pie, por donde se agarra: el origen son las manos.
fn tray() -> Geo {
    let mut g = Geo::new();
    let top = Vec3::Y * STEM;
    g.tex(Tex::Metal).lathe(Vec3::Y * -0.2, &[(0.0, 0.0), (0.24, 0.0), (0.22, 0.05), (0.07, 0.12), (0.055, 0.3), (0.075, 0.42), (0.055, 0.56), (0.1, STEM + 0.12), (0.34, STEM + 0.2)], 26, GOLD);
    g.lathe(top, &[(0.0, 0.0), (0.72, 0.0), (0.96, 0.05), (0.98, 0.09), (0.9, 0.07), (0.0, 0.05)], 44, GOLD);
    g.tex(Tex::Cloth).lathe(top, &[(0.86, 0.066), (0.0, 0.07)], 24, Color::WHITE);
    g
}

/// Plasta de tarta en el suelo.
fn splat(k: usize) -> Geo {
    let mut g = Geo::new();
    for j in 0..9usize {
        let (a, d) = (j as f32 * 2.4, 0.5 * dice(j + k * 7).sqrt());
        let r = 0.2 + 0.2 * dice(j + k * 5 + 3);
        g.tex(Tex::Plain).ellipsoid(Vec3::new(a.cos() * d, 0.01, a.sin() * d * 0.7), Vec3::new(r, 0.05 + 0.05 * dice(j), r * 0.8), if j % 3 == 1 { ICING[k] } else { SPONGE[k] });
    }
    for j in 0..3usize {
        g.tex(Tex::Sand).ellipsoid(Vec3::new(-0.25 + 0.25 * j as f32, 0.09, 0.1 * dice(j + k) - 0.05), Vec3::new(0.17, 0.12, 0.14), SPONGE[k]);
    }
    g
}

fn cupcake(cup: Color, cream: Color) -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Cloth).lathe(Vec3::ZERO, &[(0.0, 0.0), (0.36, 0.0), (0.52, 0.5), (0.0, 0.5)], 16, cup);
    for j in 0..16 {
        let a = j as f32 / 16.0 * TAU;
        g.capsule(Vec3::new(a.cos() * 0.37, 0.02, a.sin() * 0.37), Vec3::new(a.cos() * 0.53, 0.5, a.sin() * 0.53), 0.03, 0.035, lighten(cup, 0.3));
    }
    for (r, y, t) in [(0.4f32, 0.56f32, 0.17f32), (0.27, 0.77, 0.15), (0.13, 0.95, 0.13)] {
        g.tex(Tex::Plain).torus(Vec3::Y * y, r, t, cream);
        g.ellipsoid(Vec3::Y * y, Vec3::new(r, t, r), cream);
    }
    cherry(&mut g, Vec3::Y * 1.02, 0.12);
    g
}

fn doughnut(icing: Color, seed: usize) -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Sand).torus(Vec3::Y * 0.2, 0.42, 0.2, hex(0xdc9a55));
    g.tex(Tex::Plain).torus(Vec3::Y * 0.245, 0.42, 0.185, icing);
    for j in 0..22usize {
        let (a, b) = (j as f32 * 2.4, 0.42 + 0.26 * (dice(j + seed) - 0.5));
        let up = 0.245 + (0.185f32.powi(2) - (b - 0.42).powi(2)).sqrt();
        let p = Vec3::new(a.cos() * b, up, a.sin() * b);
        let d = Vec3::new((a * 3.0).cos(), 0.0, (a * 3.0).sin()) * 0.045;
        g.capsule(p - d, p + d, 0.018, 0.018, PLAYER_COLORS[(j + seed) % 8]);
    }
    g
}

fn macarons(n: usize, seed: usize) -> Geo {
    let mut g = Geo::new();
    for j in 0..n {
        let c = [hex(0xff9dbb), hex(0x9fe0c4), hex(0xffdf8c), hex(0xc7a8f0), hex(0xffb48a)][(j + seed) % 5];
        let at = Vec3::new(0.05 * (dice(j + seed) - 0.5), j as f32 * 0.34, 0.05 * (dice(j + seed + 9) - 0.5));
        for y in [0.09f32, 0.25] {
            g.tex(Tex::Sand).ellipsoid(at + Vec3::Y * y, Vec3::new(0.38, 0.1, 0.38), c);
        }
        g.tex(Tex::Plain).cylinder(at + Vec3::Y * 0.12, 0.35, 0.1, 0.03, lighten(c, 0.6));
    }
    g
}

fn strawberry() -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Skin).lathe(Vec3::ZERO, &[(0.0, 0.0), (0.16, 0.06), (0.36, 0.38), (0.4, 0.62), (0.3, 0.82), (0.0, 0.88)], 24, hex(0xec3350));
    for j in 0..26usize {
        let (a, y) = (j as f32 * 2.4, 0.16 + 0.58 * (j as f32 / 26.0));
        let r = if y < 0.38 { 0.16 + (y - 0.06) / 0.32 * 0.2 } else { 0.36 + 0.05 * ((y - 0.38) / 0.24).min(1.0) };
        g.tex(Tex::Plain).ellipsoid_res(Vec3::new(a.cos() * r, y, a.sin() * r), Vec3::new(0.022, 0.035, 0.022), hex(0xffe08a), 6, 5);
    }
    for j in 0..6 {
        let a = j as f32 / 6.0 * TAU;
        g.tex(Tex::Leaf).capsule(Vec3::Y * 0.86, Vec3::new(a.cos() * 0.3, 0.88, a.sin() * 0.3), 0.07, 0.02, hex(0x5cb04a));
    }
    g
}

/// Batidor de varillas, de pie y con el mango arriba.
fn whisk() -> Geo {
    let mut g = Geo::new();
    for j in 0..5 {
        let a = j as f32 / 5.0 * PI;
        let line: Vec<Vec3> = (0..=16).map(|i| { let b = i as f32 / 16.0 * TAU; let r = 0.42 * b.sin(); Vec3::new(a.cos() * r, 0.72 - 0.72 * b.cos(), a.sin() * r) }).collect();
        g.tex(Tex::Metal).tube(&line, 0.022, hex(0xcfd6e2));
    }
    g.lathe(Vec3::Y * 1.3, &[(0.05, 0.0), (0.12, 0.1), (0.1, 0.24), (0.0, 0.26)], 16, hex(0xb8c0d0));
    g.tex(Tex::Wood).capsule(Vec3::Y * 1.55, Vec3::Y * 2.35, 0.1, 0.13, hex(0xc9824a));
    g
}

/// Cazo de cobre colgado por el mango.
fn pan(c: Color) -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Metal).capsule(Vec3::Y * -1.1, Vec3::ZERO, 0.045, 0.05, darken(c, 0.25)).torus_oriented(Vec3::Y * 0.09, Quat::from_rotation_x(FRAC_PI_2), 0.08, 0.025, darken(c, 0.25));
    g.cylinder_z(Vec3::new(0.0, -1.62, 0.0), 0.55, 0.16, c);
    g.disc_z(Vec3::new(0.0, -1.62, 0.165), 0.47, darken(c, 0.18));
    g
}

/// Tarro de cristal lleno de caramelos, con su tapa.
fn jar(kit: &mut Kit, seed: usize, at: Transform, kids: &mut Vec<Entity>) {
    let candy = kit.cached_kind("caramelos del tarro", seed % 5, || {
        let mut g = Geo::new();
        for j in 0..64usize {
            let (a, r, y) = (j as f32 * 2.4, 0.5 * dice(j + seed).sqrt(), 0.13 + 1.15 * (j as f32 / 64.0));
            let c = [[hex(0xff5f7a), hex(0xffd2dc)], [hex(0x44b8a0), hex(0xf6fff0)], [hex(0xffa53c), hex(0xffe39a)], [hex(0x9a6ae0), hex(0xe6d6ff)], [hex(0x7a4630), hex(0xd8a070)]][seed % 5][j % 2];
            g.tex(Tex::Plain).ellipsoid_res(Vec3::new(a.cos() * r, y, a.sin() * r), Vec3::splat(0.15), c, 9, 7);
        }
        g.tex(Tex::Wood).lathe(Vec3::Y * 1.68, &[(0.0, 0.0), (0.5, 0.0), (0.52, 0.16), (0.2, 0.22), (0.13, 0.3), (0.16, 0.42), (0.0, 0.48)], 24, OAK);
        g
    });
    let glass = kit.cached("cristal del tarro", || {
        let mut g = Geo::new();
        g.lathe(Vec3::ZERO, &[(0.0, 0.0), (0.6, 0.0), (0.68, 0.08), (0.68, 1.35), (0.5, 1.6), (0.5, 1.7)], 30, Color::WHITE);
        g
    });
    let (toy, clear) = (kit.mats.toy.clone(), kit.material("cristal de tarro", hex(0xdff4ff), |c| StandardMaterial { base_color: c.with_alpha(0.22), alpha_mode: AlphaMode::Blend, perceptual_roughness: 0.75, ..default() }));
    kids.push(kit.commands.spawn((Mesh3d(candy), MeshMaterial3d(toy), at)).id());
    kids.push(kit.commands.spawn((Mesh3d(glass), MeshMaterial3d(clear), at, NotShadowCaster)).id());
}

/// Horno esmaltado, con la puerta al rojo; mira hacia +X.
fn oven(c: Color) -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Plain).rounded_box(Vec3::new(0.0, 1.62, 0.0), Vec3::new(1.0, 1.62, 1.35), 0.2, c);
    g.rounded_box(Vec3::new(0.86, 1.3, 0.0), Vec3::new(0.2, 0.92, 1.08), 0.12, darken(c, 0.28));
    g.tex(Tex::Lamp).rounded_box(Vec3::new(1.0, 1.3, 0.0), Vec3::new(0.09, 0.7, 0.86), 0.08, hex(0xffa03c));
    for j in 0..3 {
        g.tex(Tex::Metal).capsule(Vec3::new(1.1, 0.86 + 0.42 * j as f32, -0.84), Vec3::new(1.1, 0.86 + 0.42 * j as f32, 0.84), 0.025, 0.025, hex(0x6a3420));
    }
    g.capsule(Vec3::new(1.17, 2.3, -0.8), Vec3::new(1.17, 2.3, 0.8), 0.06, 0.06, GOLD);
    for j in 0..4 {
        g.tex(Tex::Plain).ball(Vec3::new(1.02, 2.78, -0.75 + 0.5 * j as f32), 0.13, [CREAM, hex(0xff8f6a)][j % 2]);
    }
    g.tex(Tex::Metal).cylinder(Vec3::new(-0.2, 3.2, 0.0), 0.3, 1.0, 0.05, darken(c, 0.15));
    g
}

/// Mesa redonda con puntilla, donde espera la fiesta.
fn cake_table(c: Color) -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Plain).lathe(Vec3::ZERO, &[(0.0, 0.0), (0.5, 0.0), (0.46, 0.08), (0.14, 0.2), (0.11, 0.62), (0.2, 0.74), (1.02, 0.82), (1.04, 0.9), (0.0, 0.9)], 40, c);
    for j in 0..22 {
        let a = j as f32 / 22.0 * TAU;
        g.ball(Vec3::new(a.cos() * 1.03, 0.82, a.sin() * 1.03), 0.075, lighten(c, 0.35));
    }
    g
}

/// Bastón de caramelo que sostiene la balda.
fn candy_post(g: &mut Geo, base: Vec3, h: f32, r: f32) {
    let n = (h / 0.34) as usize;
    let line = |a: f32| (0..=n * 4).map(|i| { let k = i as f32 / (n * 4) as f32; let b = a + k * h * 2.6; base + Vec3::new(b.cos() * r * 0.8, k * h, b.sin() * r * 0.8) }).collect::<Vec<_>>();
    g.tex(Tex::Plain).cylinder(base, r, h, 0.02, Color::WHITE);
    for j in 0..3 {
        g.tube(&line(j as f32 * TAU / 3.0), r * 0.42, hex(0xe8405a));
    }
}

/// Barrera de tres barquillos; sube y baja entera.
fn wafers(c: Color) -> Geo {
    let mut g = Geo::new();
    for (j, z) in [-0.5f32, 0.0, 0.5].into_iter().enumerate() {
        g.tex(Tex::Sand).rounded_box(Vec3::new(0.0, 0.5, z), Vec3::new(0.17, 0.58, 0.22), 0.08, hex(0xe8b368));
        for y in 0..4 {
            g.block_q(Vec3::new(0.172, 0.12 + 0.24 * y as f32, z), Quat::from_rotation_x(0.6), Vec3::new(0.012, 0.018, 0.22), hex(0xb97a3a));
            g.block_q(Vec3::new(-0.172, 0.12 + 0.24 * y as f32, z), Quat::from_rotation_x(-0.6), Vec3::new(0.012, 0.018, 0.22), hex(0xb97a3a));
            g.block_q(Vec3::new(0.0, 0.12 + 0.24 * y as f32, z + 0.222), Quat::from_rotation_z(0.6), Vec3::new(0.17, 0.018, 0.012), hex(0xb97a3a));
        }
        g.tex(Tex::Plain).rounded_box(Vec3::new(0.0, 0.98, z), Vec3::new(0.2, 0.14, 0.24), 0.09, if j == 1 { c } else { hex(0x7a4630) });
    }
    g
}

/// Ratón pinche con su gorro, de cara a +Z.
fn mouse(scarf: Color) -> Geo {
    let fur = hex(0xb9a6a0);
    let mut g = Geo::new();
    g.tex(Tex::Hair).ellipsoid(Vec3::Y * 0.36, Vec3::new(0.3, 0.36, 0.27), fur);
    g.tex(Tex::Cloth).ellipsoid(Vec3::new(0.0, 0.33, 0.07), Vec3::new(0.25, 0.29, 0.23), Color::WHITE).torus(Vec3::Y * 0.62, 0.17, 0.06, scarf);
    g.tex(Tex::Hair).ellipsoid(Vec3::new(0.0, 0.86, 0.03), Vec3::new(0.26, 0.24, 0.25), fur).ellipsoid(Vec3::new(0.0, 0.8, 0.24), Vec3::new(0.12, 0.1, 0.14), lighten(fur, 0.35));
    g.tex(Tex::Plain).ball(Vec3::new(0.0, 0.84, 0.37), 0.045, hex(0xff7f9f));
    for s in [-1.0f32, 1.0] {
        g.tex(Tex::Hair).cylinder_z(Vec3::new(s * 0.26, 1.06, -0.03), 0.17, 0.035, fur);
        g.tex(Tex::Skin).disc_z(Vec3::new(s * 0.26, 1.06, 0.01), 0.115, hex(0xffb3c4));
        g.tex(Tex::Plain).ball(Vec3::new(s * 0.1, 0.92, 0.23), 0.042, COAL).ball(Vec3::new(s * 0.1 + 0.013, 0.94, 0.265), 0.014, Color::WHITE);
        g.tex(Tex::Hair).capsule(Vec3::new(s * 0.24, 0.5, 0.05), Vec3::new(s * 0.3, 0.36, 0.26), 0.075, 0.065, fur);
        g.ellipsoid(Vec3::new(s * 0.14, 0.05, 0.1), Vec3::new(0.11, 0.06, 0.17), hex(0xffb3c4));
    }
    g.tex(Tex::Cloth).cylinder(Vec3::Y * 1.04, 0.18, 0.17, 0.02, Color::WHITE);
    for j in 0..6 {
        let a = j as f32 / 6.0 * TAU;
        g.ball(Vec3::new(a.cos() * 0.14, 1.28, a.sin() * 0.14), 0.13, Color::WHITE);
    }
    g.ball(Vec3::Y * 1.35, 0.15, Color::WHITE);
    g.tex(Tex::Skin).tube(&[Vec3::new(0.0, 0.08, -0.22), Vec3::new(0.3, 0.06, -0.4), Vec3::new(0.55, 0.16, -0.3)], 0.03, hex(0xffb3c4));
    g
}

/// Un mostrador con su mármol, su puntilla y sus obstáculos. El origen es el centro del carril.
fn counter(g: &mut Geo, side: usize, course: &[Trap; 3]) {
    let at = Vec3::new(0.0, LANE_Y[side], LANE_Z[side]);
    let c = TEAM[side];
    let (back, front) = (-2.05, 1.12);
    let mid = Vec3::new(0.0, 0.0, (back + front) / 2.0);
    g.tex(Tex::Wood).rounded_box(at + mid - Vec3::Y * 0.27, Vec3::new(12.6, 0.2, (front - back) / 2.0 - 0.05), 0.06, WALNUT);
    g.tex(Tex::Concrete).rounded_box(at + mid - Vec3::Y * 0.07, Vec3::new(12.7, 0.07, (front - back) / 2.0), 0.05, hex(0xf2e6da));
    // El carril es un mantel largo con las orillas del color del equipo.
    g.tex(Tex::Cloth).block(at + Vec3::Y * 0.006, Vec3::new(12.6, 0.008, 0.78), mix(c, Color::WHITE, 0.72));
    for z in [-0.8f32, 0.8] {
        g.block(at + Vec3::new(0.0, 0.01, z), Vec3::new(12.6, 0.01, 0.05), c);
    }
    for j in 0..42usize {
        // Festón de glaseado en el canto.
        let x = -12.3 + 0.6 * j as f32;
        g.tex(Tex::Plain).ellipsoid_res(at + Vec3::new(x, -0.2, front), Vec3::new(0.31, 0.2 + 0.1 * dice(j + side * 50), 0.075), if j % 2 == 0 { c } else { CREAM }, 14, 9);
    }
    // Zonas de entrega.
    for s in [-1.0f32, 1.0] {
        let p = at + Vec3::new(s * (HALF + REACH / 2.0), 0.016, 0.0);
        g.tex(Tex::Cloth).rounded_box(p, Vec3::new(1.2, 0.008, 0.7), 0.008, mix(c, Color::WHITE, 0.25));
        for j in 0..2 {
            g.tex(Tex::Plain).lathe(p + Vec3::new((j as f32 - 0.5) * 1.25, 0.012, 0.0), &[(0.46, 0.0), (0.36, 0.0)], 30, Color::WHITE);
        }
    }
    for (x, k) in SPOTS.iter().zip(course) {
        let p = at + Vec3::X * *x;
        match k {
            Trap::Syrup => {
                let syrup = hex(0xd9821e);
                for (dx, dz, r) in [(0.0f32, 0.0f32, 0.82f32), (-0.6, 0.22, 0.42), (0.62, -0.16, 0.46), (0.35, 0.42, 0.36), (-0.35, -0.42, 0.4)] {
                    g.tex(Tex::Plain).lathe(p + Vec3::new(dx, 0.012, dz), &[(r, 0.0), (r * 0.94, 0.03), (0.0, 0.034)], 32, syrup);
                    g.ellipsoid_res(p + Vec3::new(dx - r * 0.35, 0.045, dz - r * 0.2), Vec3::new(r * 0.24, 0.008, r * 0.1), hex(0xffd488), 10, 6);
                }
                // El bote del que se ha escapado.
                let mut pot = Geo::new();
                pot.tex(Tex::Plain).lathe(Vec3::ZERO, &[(0.0, 0.0), (0.4, 0.0), (0.46, 0.1), (0.46, 0.72), (0.3, 0.9), (0.3, 1.02), (0.24, 1.02), (0.24, 0.9), (0.0, 0.9)], 26, hex(0xc4701a));
                pot.tex(Tex::Cloth).lathe(Vec3::ZERO, &[(0.468, 0.22), (0.47, 0.6)], 26, CREAM);
                pot.tex(Tex::Plain).torus(Vec3::Y * 1.0, 0.29, 0.05, syrup);
                g.append(&pot, Transform::from_translation(p + Vec3::new(-0.72, 0.44, -1.62)).with_rotation(Quat::from_rotation_y(-0.5) * Quat::from_rotation_z(-FRAC_PI_2 * 0.96)));
                g.tex(Tex::Plain).capsule(p + Vec3::new(0.25, 0.03, -1.2), p + Vec3::new(0.0, 0.02, -0.4), 0.13, 0.2, syrup);
            }
            Trap::Pancakes => {
                for (j, r) in [1.2f32, 1.0, 0.76].into_iter().enumerate() {
                    let o = p + Vec3::new(0.05 * (dice(j + 3) - 0.5), 0.15 * j as f32, 0.0);
                    let mut one = Geo::new();
                    one.tex(Tex::Sand).lathe(Vec3::ZERO, &[(0.0, 0.0), (0.93, 0.0), (1.0, 0.07), (0.94, 0.15), (0.0, 0.16)], 40, hex(0xe9b464));
                    one.lathe(Vec3::Y * 0.003, &[(0.88, 0.152), (0.0, 0.162)], 40, hex(0xc27a34));
                    g.append(&one, Transform::from_translation(o).with_scale(Vec3::new(r, 1.0, r * 0.62)));
                }
                g.tex(Tex::Plain).ellipsoid(p + Vec3::new(0.0, 0.47, 0.0), Vec3::new(0.5, 0.025, 0.32), hex(0xd9821e));
                for (dx, dz) in [(-0.4f32, 0.27f32), (0.1, 0.36), (0.46, 0.22)] {
                    g.capsule(p + Vec3::new(dx, 0.46, dz * 0.7), p + Vec3::new(dx * 1.35, 0.2, dz * 1.55), 0.05, 0.065, hex(0xd9821e));
                }
            }
            Trap::Wafers => {
                g.tex(Tex::Plain).rounded_box(p + Vec3::Y * 0.02, Vec3::new(0.34, 0.03, 0.84), 0.03, hex(0x7a4630));
                g.block(p + Vec3::Y * 0.048, Vec3::new(0.2, 0.004, 0.76), hex(0x3a2016));
                for z in [-0.88f32, 0.86] {
                    g.rounded_box(p + Vec3::new(0.0, 0.12, z), Vec3::new(0.28, 0.14, 0.1), 0.06, CREAM);
                }
            }
        }
    }
}

/// Vitrina de detrás, encimeras, horno, mesa de la fiesta y todo lo que cuelga.
/// Pared del fondo del obrador.
const REAR: f32 = -4.6;
/// Vitrina, tras el mostrador rojo.
const CASE: f32 = -2.9;

/// Todo lo que no se mueve ni da luz, de una pieza.
fn bakery(course: &[Trap; 3]) -> Geo {
    let mut g = Geo::new();
    // Suelo y pared: azulejo abajo y papel pintado arriba.
    ground(&mut g, Tex::Parquet, -4.2, 60.0, hex(0xd9a878));
    let zw = REAR;
    wall(&mut g, Tex::Plain, hex(0x7fbcae), 0.0, 3.0, zw, 44.0, 16.0);
    wall(&mut g, Tex::Tiles, hex(0xe6d2bd), 0.0, -4.2, zw, 44.0, 7.2);
    for j in 0..38 {
        let x = -20.35 + 1.1 * j as f32;
        g.tex(Tex::Plain).block(Vec3::new(x, 10.0, zw + 0.012), Vec3::new(0.26, 6.0, 0.012), hex(0x8cc8ba));
    }
    g.tex(Tex::Wood).rounded_box(Vec3::new(0.0, 4.7, zw + 0.1), Vec3::new(22.0, 0.14, 0.14), 0.05, CREAM);
    // Vitrina iluminada, tras el mostrador rojo.
    let zv = CASE;
    g.tex(Tex::Wood).block(Vec3::new(0.0, 1.6, zv - 0.1), Vec3::new(13.0, 2.5, 0.1), hex(0x6a4032));
    for x in [-12.0f32, -7.2, -2.4, 2.4, 7.2, 12.0] {
        g.rounded_box(Vec3::new(x, 1.8, zv + 0.45), Vec3::new(0.11, 2.2, 0.5), 0.04, hex(0x8f5c42));
    }
    for y in [0.42f32, 1.9] {
        g.rounded_box(Vec3::new(0.0, y - 0.08, zv + 0.45), Vec3::new(12.6, 0.08, 0.55), 0.04, hex(0xa86f4e));
        g.tex(Tex::Lamp).block(Vec3::new(0.0, y + 1.34, zv + 0.06), Vec3::new(12.0, 0.025, 0.04), hex(0xffc878));
        g.tex(Tex::Wood);
    }
    for j in 0..20usize {
        let x = -11.3 + 1.19 * j as f32;
        if (x.abs() - 7.2).abs() < 0.45 || (x.abs() - 2.4).abs() < 0.45 {
            continue;
        }
        let z = zv + 0.5;
        for (row, y) in [0.42f32, 1.9].into_iter().enumerate() {
            let id = j * 2 + row * 7;
            let c = [hex(0xff9dbb), hex(0x9fe0c4), hex(0xffdf8c), hex(0xc7a8f0), hex(0x8a5234)][id % 5];
            match (j + row * 2) % 5 {
                0 => { g.append(&cupcake(c, CREAM), put(x, y, z, 0.0, 0.72)); }
                1 => { g.append(&macarons(3, id), put(x, y, z, 0.3, 0.95)); }
                2 => { g.append(&doughnut(c, id), Transform::from_xyz(x, y + 0.52, z - 0.05).with_rotation(Quat::from_rotation_x(1.25)).with_scale(Vec3::splat(0.8))); }
                3 => { g.append(&cupcake(hex(0x8a5234), c), put(x, y, z, 0.0, 0.72)); }
                _ => {
                    let mut roll = Geo::new();
                    roll.tex(Tex::Sand).cylinder_z(Vec3::Y * 0.42, 0.42, 0.42, c);
                    roll.tex(Tex::Plain);
                    for q in 0..3 {
                        roll.torus_oriented(Vec3::new(0.0, 0.42, 0.42), Quat::from_rotation_x(FRAC_PI_2), 0.36 - 0.12 * q as f32, 0.03, CREAM);
                    }
                    g.append(&roll, put(x, y, z - 0.1, 0.25, 0.9));
                }
            }
        }
    }
    for side in 0..2 {
        counter(&mut g, side, course);
    }
    // Frente del mostrador de abajo: cajones con tirador.
    for j in 0..8 {
        let x = -10.5 + 3.0 * j as f32;
        g.tex(Tex::Wood).rounded_box(Vec3::new(x, -1.75, LANE_Z[0] + 0.9), Vec3::new(1.42, 1.15, 0.12), 0.06, hex(0xf0dcc4));
        g.tex(Tex::Plain).ball(Vec3::new(x, -1.2, LANE_Z[0] + 1.08), 0.13, GOLD);
    }
    for s in [-1.0f32, 1.0] {
        candy_post(&mut g, Vec3::new(s * 10.7, 0.0, LANE_Z[1] + 0.75), 3.75, 0.2);
        candy_post(&mut g, Vec3::new(s * 10.7, LANE_Y[1], LANE_Z[1] - 1.75), 6.6, 0.16);
    }
    // Hornos a la izquierda; a la derecha, la mesa con la que sueña la tarta.
    for side in 0..2 {
        let at = Vec3::new(0.0, LANE_Y[side], LANE_Z[side]);
        g.append(&oven([hex(0xf6d6c6), hex(0xcfe0ee)][side]), put(-10.75, at.y, at.z - 0.75, 0.0, 0.98));
        g.append(&cake_table([hex(0xffc4d0), hex(0xc0dcff)][side]), Transform::from_translation(at + TABLE).with_scale(Vec3::splat(TABLE_TOP / 0.9)));
        for j in 0..3usize {
            let p = at + Vec3::new(10.1 + 0.55 * j as f32, 0.0, -1.35 + 0.4 * (j % 2) as f32);
            g.append(&gift(Vec3::splat(0.3 + 0.06 * dice(j + side)), PLAYER_COLORS[(j * 3 + side + 2) % 8], CREAM), Transform::from_translation(p).with_rotation(Quat::from_rotation_y(j as f32)));
        }
        // Terrones de azúcar donde se sube el ratón.
        for (dx, dy, dz) in [(-0.22f32, 0.0f32, 0.0f32), (0.22, 0.0, 0.03), (0.0, 0.0, -0.32)] {
            g.tex(Tex::Snow).rounded_box(at + MOUSE + Vec3::new(dx, dy - 0.21, dz), Vec3::new(0.21, 0.21, 0.21), 0.04, Color::WHITE);
        }
    }
    // Cosas gigantes al fondo de cada mostrador, donde no estorban.
    let (low, high) = (Vec3::new(0.0, LANE_Y[0], LANE_Z[0] - 1.72), Vec3::new(0.0, LANE_Y[1], LANE_Z[1] - 1.7));
    for (p, x, s, yaw) in [(low, -5.4f32, 0.95f32, 0.3f32), (low, 5.55, 0.9, 1.4), (high, -5.3, 1.05, 2.2), (high, 5.6, 0.95, 0.8)] {
        g.append(&strawberry(), Transform::from_translation(p + Vec3::X * x).with_rotation(Quat::from_rotation_y(yaw)).with_scale(Vec3::splat(s)));
        g.append(&strawberry(), Transform::from_translation(p + Vec3::new(x + 0.72, 0.3, 0.1)).with_rotation(Quat::from_rotation_y(yaw) * Quat::from_rotation_z(1.35)).with_scale(Vec3::splat(s * 0.8)));
    }
    g.append(&macarons(5, 2), Transform::from_translation(high + Vec3::new(-7.2, 0.0, 0.0)).with_scale(Vec3::splat(1.2)));
    g.append(&cupcake(hex(0xc7a8f0), hex(0xfff0f4)), Transform::from_translation(high + Vec3::new(7.05, 0.0, 0.0)).with_scale(Vec3::splat(1.1)));
    // Barra con cacharros de cobre, por encima de todo.
    let (bar, zb) = (9.75, zw + 0.55);
    g.tex(Tex::Metal).capsule(Vec3::new(-9.6, bar, zb), Vec3::new(9.6, bar, zb), 0.06, 0.06, GOLD);
    string_lights(&mut g, Vec3::new(-10.6, 10.0, zw + 0.9), Vec3::new(0.0, 9.6, zw + 0.9), 0.55);
    string_lights(&mut g, Vec3::new(0.0, 9.6, zw + 0.9), Vec3::new(10.6, 10.0, zw + 0.9), 0.55);
    // Balda de los tarros, en el centro.
    g.tex(Tex::Wood).rounded_box(Vec3::new(0.0, 7.35, zw + 0.62), Vec3::new(3.9, 0.09, 0.6), 0.04, OAK);
    for s in [-1.0f32, 1.0] {
        g.tex(Tex::Metal).tube(&[Vec3::new(s * 3.2, 7.3, zw + 1.1), Vec3::new(s * 3.2, 6.95, zw + 0.5), Vec3::new(s * 3.2, 6.6, zw + 0.05)], 0.05, GOLD);
    }
    g
}

fn scenery(kit: &mut Kit, course: &[Trap; 3]) -> Vec<Entity> {
    let (zw, zv) = (REAR, CASE);
    let kind = course.iter().fold(0, |k, t| k * 3 + *t as usize);
    let mut kids = vec![kit.scenery("relevos: obrador", kind, || bakery(course))];
    for side in 0..2 {
        let at = Vec3::new(0.0, LANE_Y[side], LANE_Z[side]);
        kids.push(lamp(kit, at + Vec3::new(-8.8, 1.4, -0.4), hex(0xff9a48), 260_000.0, 5.5));
        for j in 0..5usize {
            let e = kit.cached_kind("globo de la fiesta", j + side * 5, || {
                let mut b = Geo::new();
                b.append(&balloon(PLAYER_COLORS[(j * 2 + side) % 8]), Transform::from_scale(Vec3::splat(0.36)));
                b.tex(Tex::Plain).tube(&[Vec3::ZERO, Vec3::new(0.05, -0.7, 0.0), Vec3::new(-0.04, -1.5, 0.0)], 0.012, CREAM);
                b
            });
            let m = kit.mats.toy.clone();
            let p = at + Vec3::new(9.5 + 0.55 * (j as f32 - 1.0) * 0.8, 2.3 + 0.35 * dice(j + side * 9), -1.6 - 0.25 * (j % 2) as f32);
            kids.push(kit.commands.spawn((Mesh3d(e), MeshMaterial3d(m), Transform::from_translation(p), Sway { base: Quat::IDENTITY, axis: Vec3::Z, amp: 0.09, speed: 1.1 + 0.3 * dice(j), phase: j as f32 })).id());
        }
    }
    let (bar, zb) = (9.75, zw + 0.55);
    for (j, x) in [-8.4f32, -6.9, -5.4, 5.4, 6.9, 8.4].into_iter().enumerate() {
        let mut one = Geo::new();
        if j % 2 == 0 {
            one.append(&pan([hex(0xd8794a), hex(0xe09a5c), hex(0xc86a48)][j / 2]), Transform::IDENTITY);
        } else {
            one.append(&whisk(), xyz(0.0, -1.95, 0.0).with_scale(Vec3::splat(0.82)));
        }
        let e = kit.toy(one, xyz(x, bar - 0.1, zb));
        kit.commands.entity(e).insert(Sway { base: Quat::IDENTITY, axis: Vec3::Z, amp: 0.05, speed: 1.2 + 0.4 * dice(j), phase: j as f32 * 1.7 });
        kids.push(e);
    }
    for j in 0..4usize {
        jar(kit, j, put(-2.85 + 1.9 * j as f32, 7.44, zw + 0.62, 0.0, 0.72), &mut kids);
    }
    // Luna ahumada: los dulces de dentro no compiten con la tarta que pasa por delante.
    let smoked = kit.material("luna de vitrina", hex(0x4a2a20), |c| StandardMaterial { base_color: c.with_alpha(0.42), alpha_mode: AlphaMode::Blend, perceptual_roughness: 1.0, reflectance: 0.0, ..default() });
    let mut pane = Geo::new();
    pane.block(Vec3::new(0.0, 1.8, zv + 1.02), Vec3::new(12.9, 1.8, 0.01), Color::WHITE);
    let pane = kit.geo(pane, &smoked, Transform::IDENTITY);
    kit.commands.entity(pane).insert(NotShadowCaster);
    kids.push(pane);
    kids.push(lamp(kit, Vec3::new(-5.0, 3.0, 0.9), hex(0xffd8a4), 620_000.0, 11.0));
    kids.push(lamp(kit, Vec3::new(5.0, 3.0, 0.9), hex(0xffd8a4), 620_000.0, 11.0));
    // Harina que flota en el aire.
    kids.extend(flurry(kit, 34, hex(0xfff6e4), Vec3::new(11.0, 10.0, 3.4), 0.28, 0.026));
    kids
}

const HOME: (Vec3, Vec3, f32) = (Vec3::new(0.0, 6.2, 22.6), Vec3::new(0.0, 3.72, 0.0), 0.532);

fn setup(mut kit: Kit, session: Res<Session>, lobby: Res<Lobby>, run: Res<Run>, mut rig: ResMut<CameraRig>) {
    let root = scene_root(&mut kit);
    let n = session.len();
    let teams = run.teams(n);
    // Que no empiecen siempre los mismos.
    let people = [0usize, 1].map(|s| {
        let mut v = teams.members(s);
        let first = rand::random_range(0..v.len());
        v.rotate_left(first);
        v
    });
    let race = Race::new(people, (run.luck % 6) as usize, [rand::random(), rand::random()]);
    let level = by_level(lobby.difficulty, [0, 1, 2]);
    let mut kids = scenery(&mut kit, &race.course);
    let mut marks = vec![];
    let mut bodies = vec![];
    for i in 0..n {
        let side = teams.side(i);
        let (x, dz) = post(&race, side, i);
        let yaw = if x < 0.0 { 1.0 } else { -1.0 };
        let tall = session.players[i].spec.scale();
        bodies.push(Body { at: Vec2::new(x, dz), yaw, toss: 0.0, joy: 0.0, size: SIZE * tall.sqrt() });
        let at = Vec3::new(x, LANE_Y[side], LANE_Z[side] + dz);
        let e = player(&mut kit, &session, i, Transform::from_translation(at).with_rotation(Quat::from_rotation_y(yaw)).with_scale(Vec3::splat(SIZE / tall.sqrt())), Anim::Idle);
        let mut g = Geo::new();
        g.tex(Tex::Lamp).lathe(Vec3::Y * 0.03, &[(0.56, 0.0), (0.42, 0.0)], 30, TEAM[side]);
        let ring = kit.toy(g, Transform::IDENTITY);
        kit.commands.entity(ring).insert(NotShadowCaster);
        kit.adopt(e, &[ring]);
        let mark = kit.root(Transform::from_translation(at + Vec3::Y * 2.3));
        marks.push(mark);
        let tag = crate::ui::world::tag(&mut kit.commands, crate::ui::world::WorldLabel::over(mark, 0.0), session.name(i), if n > 5 { 16.0 } else { 19.0 }, TEAM[side], Color::WHITE);
        kit.commands.entity(tag).insert(DespawnOnExit(Screen::Minigame));
        kids.extend([e, mark]);
    }
    let tray_at = [0usize, 1].map(|s| Vec3::new(-HALF - REACH, LANE_Y[s], LANE_Z[s]) + bodies[race.crews[s].carrier()].grip());
    let trays = tray_at.map(|p| piece(&mut kit, "bandeja", 0, Transform::from_translation(p), tray));
    let tiers = [0usize, 1].map(|s| (0..TIERS).map(|k| tier_toy(&mut kit, k, s, Transform::IDENTITY)).collect::<Vec<_>>());
    let rest = Wobble::default().layout();
    for s in 0..2 {
        for (e, t) in tiers[s].iter().zip(rest) {
            kit.commands.entity(*e).insert(t);
        }
        kit.adopt(trays[s], &tiers[s]);
    }
    let gates = [0usize, 1].map(|s| {
        let at = race.course.iter().position(|k| *k == Trap::Wafers).map_or(0.0, |k| SPOTS[k]);
        piece(&mut kit, "barquillos", s, xyz(at, LANE_Y[s], LANE_Z[s]), || wafers(TEAM[s]))
    });
    let mice = [0usize, 1].map(|s| piece(&mut kit, "ratón", s, Transform::from_translation(Vec3::new(0.0, LANE_Y[s], LANE_Z[s]) + MOUSE), || mouse(TEAM[s])));
    for list in [trays, gates, mice] {
        kids.extend(list);
    }
    kit.adopt(root, &kids);
    // De la mesa vacía de la fiesta a las tartas recién salidas del horno, y hacia atrás.
    premiere(&mut kit, &mut rig, &[
        (Vec3::new(6.2, 2.5, 8.6), Vec3::new(8.7, 1.7, 0.4), 0.5),
        (Vec3::new(-1.5, 3.4, 9.2), Vec3::new(-2.0, 2.4, 0.6), 0.52),
        (Vec3::new(-5.6, 4.6, 14.4), Vec3::new(-6.0, 3.7, 0.6), 0.56),
    ], HOME);
    let kitchen = Kitchen::new(n, |_| level);
    kit.commands.insert_resource(Bakery {
        teams, race, aid: AID[level],
        kitchen, bodies, marks, trays, tiers, wobble: default(), tray_at, gates, mice, squeak: [0.0; 2], shots: vec![], last: vec![None; n], held: vec![false; n], splats: vec![], hop: [0.0; 2], beat: 0.0, ended: None,
    });
}

/// Próximo tramo en el que lleva la tarta alguien que ahora no la lleva.
fn upcoming(c: &Crew, i: usize) -> Option<usize> {
    (c.leg..LEGS).find(|j| c.who(*j) == i && (*j > c.leg || !matches!(c.state, State::Pass(_) | State::Done(_))))
}

/// Dónde espera cada uno: x y desplazamiento de fondo.
fn post(race: &Race, side: usize, i: usize) -> (f32, f32) {
    let c = &race.crews[side];
    let goal = |i: usize| upcoming(c, i).map(|j| (-way(j), j));
    match goal(i) {
        Some((s, j)) if j == c.leg || j == c.leg + 1 => (s * (HALF + REACH), 0.0),
        Some((s, j)) => {
            // Los que comparten extremo hacen cola, por orden de turno.
            let line = c.people.iter().filter(|o| goal(**o).is_some_and(|(z, k)| z == s && k < j && k > c.leg)).count().max(1);
            (s * (HALF + REACH + 0.98 * line as f32), if line % 2 == 1 { 0.2 } else { 0.7 })
        }
        // Ya no le toca más: a guardar sitio en la fiesta.
        None => {
            let last = |o: usize| (0..LEGS).rev().find(|l| c.who(*l) == o);
            let line = c.people.iter().filter(|o| last(**o) < last(i)).count().min(3);
            if c.done().is_none() {
                // Ni en la llegada, que ha de quedar libre, ni donde se hace el relevo.
                [(HALF + 2.35, 0.4), (HALF - 1.0, -0.85), (HALF - 1.95, -0.85), (HALF + 0.3, 0.25)][line]
            } else if last(i) == Some(LEGS - 1) {
                (HALF + 0.35, 0.3)
            } else {
                [(HALF + 3.1, 0.1), (HALF - 0.65, 0.1), (HALF - 1.65, 0.3), (HALF + 0.35, 0.3)][line]
            }
        }
    }
}

/// Lo que se le dice a quien lleva la tarta.
fn advice(c: &Crew, course: &[Trap; 3]) -> &'static str {
    if c.stun > 0.0 {
        return "¡Ay! Vaya tropezón…";
    }
    if c.whip().abs() > 0.62 {
        return "¡QUE SE CAE! Inclina hacia el otro lado";
    }
    if c.haste > HASTE + 0.3 {
        return "¡Suelta un poco! Cada vez se bambolea más";
    }
    match c.ahead(course) {
        Some((Trap::Syrup, d)) if d < 2.2 => "Caramelo: corriendo se patina",
        Some((Trap::Pancakes, d)) if d < 2.2 => "Tortitas: pásalas despacio",
        Some((Trap::Wafers, d)) if d < 2.4 => "Barquillos: que no te pillen corriendo",
        _ => "Mantén para correr e inclina para equilibrar",
    }
}

fn play(mut kit: Kit, mut table: Table, mut s: ResMut<Bakery>, mut actors: Query<(&Actor, &mut Transform, &mut AvatarAnim)>, mut tf: Query<&mut Transform, Without<Actor>>) {
    let s = &mut *s;
    let (n, t, dt) = (table.n(), table.t(), table.dt());
    let live = s.ended.is_none();
    let bots: Vec<bool> = (0..n).map(|i| table.bot(i)).collect();
    let picked = table.picked();
    let floor = |side: usize, x: f32, dz: f32| Vec3::new(x, LANE_Y[side], LANE_Z[side] + dz);
    if live {
        // Quien lleva la tarta, y quien la coge.
        let input = [0usize, 1].map(|side| {
            let c = &s.race.crews[side];
            let who = c.carrier();
            let mut input = if bots[who] { s.kitchen.lead(&s.race, side, t, dt) } else { Input { run: table.holding(who), tilt: table.tilt(who).x, grab: false, aid: s.aid } };
            if let (State::Offer(_), Some(next)) = (c.state, c.next()) {
                input.grab = if bots[next] {
                    s.kitchen.grab(&s.race, side, t, dt)
                } else if next == who {
                    // A solas, media vuelta: hay que volver a pulsar el botón de correr.
                    table.holding(who) && !s.held[who]
                } else {
                    picked.iter().any(|p| p.0 == next)
                };
            }
            input
        });
        for i in 0..n {
            s.held[i] = table.holding(i);
        }
        // Nata y merengue.
        for &(i, key) in &picked {
            if !bots[i] && key < 2 && s.kitchen.throw(&s.race, i, [Treat::Cream, Treat::Meringue][key as usize], s.bodies[i].at.x) {
                s.last[i] = Some(key);
            }
        }
        let place: Vec<f32> = s.bodies.iter().map(|b| b.at.x).collect();
        s.kitchen.help(&s.race, |i| bots[i], |i| place.get(i).copied().unwrap_or(MOUSE.x), t);
        for e in s.race.step(input, t, dt) {
            happens(&mut kit, &mut table, s, e, t);
        }
        let new: Vec<Shot> = s.kitchen.air.iter().filter(|a| !s.shots.iter().any(|(id, ..)| *id == a.id)).copied().collect();
        for a in new {
            // Sale de la mano de quien lo lanza, o de la del ratón.
            let from = if a.who < n {
                s.bodies[a.who].toss = 0.5;
                floor(a.side, s.bodies[a.who].at.x, s.bodies[a.who].at.y + 0.2) + Vec3::Y * 1.9
            } else {
                s.squeak[a.side] = 0.5;
                floor(a.side, 0.0, 0.0) + MOUSE + Vec3::Y * 1.3
            };
            let cream = a.treat == Treat::Cream;
            let mesh = kit.cached_kind("pegote", cream as usize, || {
                let mut g = Geo::new();
                dollop(&mut g, Vec3::Y * -0.7, 1.0, if cream { hex(0xfffaf0) } else { hex(0xffb0cc) });
                g
            });
            let m = kit.mats.toy.clone();
            let size = (0.24 + 0.1 / s.race.helpers(a.side) as f32) * if a.ripe { 1.2 } else { 0.75 };
            let e = kit.commands.spawn((Mesh3d(mesh), MeshMaterial3d(m), Transform::from_translation(from).with_scale(Vec3::splat(size)))).id();
            loose(&mut kit, e);
            s.shots.push((a.id, e, from));
            sfx(&mut kit.commands, if cream { Sfx::Puff } else { Sfx::Whoosh });
        }
        for a in s.kitchen.fly(&mut s.race, dt) {
            let side = if a.treat == Treat::Cream { a.side } else { 1 - a.side };
            let at = s.tray_at[side] + Vec3::Y * 1.3;
            let power = PUNCH[a.ripe as usize] / s.race.helpers(a.side) as f32;
            if a.treat == Treat::Cream {
                burst(&mut kit, at, hex(0xfffaf0), 14, 0.11, 2.2);
                sfx(&mut kit.commands, Sfx::Pop);
                s.wobble[side].squash.1 -= 1.6 * power;
            } else {
                burst(&mut kit, at, hex(0xffb0cc), 18, 0.13, 3.0);
                sfx(&mut kit.commands, Sfx::Splash);
                s.wobble[side].squash.1 -= 2.6 * power;
                jolt(&mut kit, s.race.crews[side].carrier());
            }
        }
        if s.race.over(t) {
            s.ended = Some(t);
            sfx(&mut kit.commands, Sfx::Fanfare);
            for side in 0..2 {
                let (tiers, bonus) = (s.race.crews[side].tiers, s.race.leader() == Some(side));
                let text = if bonus { format!("{tiers} + {BONUS} por llegar antes") } else { pisos(tiers) };
                pop_text(&mut kit, floor(side, 5.6, 0.0) + Vec3::Y * 3.05, &text, 30.0, TEAM[side], 3.2);
            }
        }
    }
    // Lo que va por el aire persigue a su tarta.
    let flying = &s.kitchen.air;
    s.shots.retain(|(id, e, from)| {
        let shot = flying.iter().find(|a| a.id == *id).filter(|_| live);
        let Some(a) = shot else {
            kit.commands.entity(*e).despawn();
            return false;
        };
        let to = s.tray_at[if a.treat == Treat::Cream { a.side } else { 1 - a.side }] + Vec3::Y * 1.3;
        if let Ok(mut p) = tf.get_mut(*e) {
            let k = a.k();
            p.translation = from.lerp(to, k) + Vec3::new(0.0, 3.6, 1.4) * k * (1.0 - k);
            p.rotation = Quat::from_rotation_z(-9.0 * k) * Quat::from_rotation_x(4.0 * k);
        }
        true
    });
    // Los pisos caídos acaban hechos una plasta.
    let (now, later): (Vec<_>, Vec<_>) = s.splats.drain(..).partition(|(at, ..)| t >= *at);
    s.splats = later;
    for (_, at, k) in now {
        let mesh = kit.cached_kind("plasta de tarta", k, || splat(k));
        let m = kit.mats.toy.clone();
        let e = kit.commands.spawn((Mesh3d(mesh), MeshMaterial3d(m), Transform::from_translation(at).with_rotation(Quat::from_rotation_y(at.x * 7.0)).with_scale(Vec3::splat(0.6 + 0.9 * TIER[k].0)), Ttl(6.0))).id();
        loose(&mut kit, e);
        burst(&mut kit, at + Vec3::Y * 0.2, ICING[k], 14, 0.12, 2.8);
        burst(&mut kit, at + Vec3::Y * 0.2, SPONGE[k], 10, 0.1, 2.0);
        sfx(&mut kit.commands, Sfx::Splash);
    }
    let winner = s.race.winner();
    // La barrera, igual para los dos: tiembla antes de subir.
    for e in &s.gates {
        if let Ok(mut p) = tf.get_mut(*e) {
            let shiver = if gate_warns(t) { 0.07 + 0.045 * (t * 46.0).sin() } else { 0.0 };
            // Crece desde la ranura: por debajo de la balda azul no puede asomar.
            p.scale.y = (0.03 + 0.97 * gate(t) + shiver).max(0.03);
        }
    }
    for (side, e) in s.mice.iter().enumerate() {
        s.squeak[side] = (s.squeak[side] - dt).max(0.0);
        if let Ok(mut p) = tf.get_mut(*e) {
            let up = (s.squeak[side] / 0.5 * PI).sin().max(0.0);
            let glad = if s.ended.is_some() && winner == Some(side) { (t * 9.0).sin().abs() * 0.3 } else { 0.03 * (t * 3.0 + side as f32).sin().abs() };
            let look = ((s.tray_at[side].x - MOUSE.x) * 0.25).clamp(-0.9, 0.9);
            p.translation = floor(side, 0.0, 0.0) + MOUSE + Vec3::Y * (0.4 * up + glad);
            p.rotation = Quat::from_rotation_y(look) * Quat::from_rotation_x(-0.35 * up);
        }
    }
    // Cada cual a su sitio.
    let over = s.ended.map(|e| t - e);
    for i in 0..n {
        let side = s.teams.side(i);
        let c = &s.race.crews[side];
        let b = &mut s.bodies[i];
        (b.toss, b.joy) = ((b.toss - dt).max(0.0), (b.joy - dt).max(0.0));
        let dir = way(c.leg);
        let holds = c.carrier() == i && !matches!(c.state, State::Done(_));
        if holds && !(matches!(c.state, State::Pass(k) if k > PASS * 0.5) && c.people.len() > 1) {
            // A solas, en la entrega gira en redondo mientras avanza lo que mide el hueco.
            let (x, face) = match c.state {
                State::Pass(k) if c.people.len() == 1 => (c.x() + dir * REACH * smooth(k / PASS), dir * (1.0 - 2.0 * smooth(k / PASS))),
                State::Back => (c.x(), -dir),
                _ => (c.x(), dir),
            };
            b.at = Vec2::new(x, 0.0);
            b.yaw = turn_to(b.yaw, face * 1.2, 14.0 * dt);
            continue;
        }
        let (x, z) = post(&s.race, side, i);
        let near = (x - b.at.x).abs() < 0.9;
        // Los viajes largos, por detrás, para no cruzarse con la tarta.
        let goal = Vec2::new(x, if near || b.at.x.abs() > HALF + 0.4 { z } else { BACK });
        let wait = if b.joy > 0.55 { 0.0 } else { 1.0 };
        let step = Vec2::new(goal.x - b.at.x, 0.0).clamp_length_max(5.4 * dt * wait) + Vec2::new(0.0, goal.y - b.at.y).clamp_length_max(5.0 * dt);
        b.at += step;
        let face = if step.x.abs() > 1.5 * dt { step.x.signum() * 1.45 } else if over.is_some() { 0.0 } else { ((s.tray_at[side].x - b.at.x).signum()) * 0.95 };
        b.yaw = turn_to(b.yaw, face, 10.0 * dt);
    }
    // Nombres de quienes esperan: los vecinos, a dos alturas; y ninguno sobre una tarta que pasa.
    let mut high = vec![0.0; n];
    let mut clear = vec![true; n];
    for side in 0..2 {
        let c = &s.race.crews[side];
        let mut row: Vec<usize> = (0..n).filter(|i| s.teams.side(*i) == side && (c.done().is_some() || c.carrier() != *i)).collect();
        row.sort_by(|a, b| s.bodies[*a].at.x.total_cmp(&s.bodies[*b].at.x));
        for &i in &row {
            clear[i] = over.is_some() || c.tiers == 0 || (s.bodies[i].at.x - s.tray_at[side].x).abs() > 1.75;
        }
        // Solo sube quien tiene al lado un nombre a la vista; si no, parecería de otro.
        row.retain(|i| clear[*i]);
        for k in 1..row.len() {
            if over.is_none() && s.bodies[row[k]].at.x - s.bodies[row[k - 1]].at.x < 1.8 && high[row[k - 1]] == 0.0 {
                high[row[k]] = 0.44;
            }
        }
    }
    for (a, mut p, mut anim) in &mut actors {
        let i = a.0;
        let side = s.teams.side(i);
        let c = &s.race.crews[side];
        let b = &s.bodies[i];
        let next = c.next() == Some(i) && c.people.len() > 1;
        let holds = c.carrier() == i && !matches!(c.state, State::Done(_) | State::Back);
        let before = p.translation.x;
        let mut at = floor(side, b.at.x, b.at.y);
        if c.carrier() == i {
            at.y += ground_at(&s.race.course, b.at.x) + hop(s.hop[side]);
        }
        p.translation = at;
        // Al correr con la tarta, el cuerpo entero compensa.
        let roll = if holds { (-0.13 * c.lean).clamp(-0.16, 0.16) } else { 0.0 };
        p.rotation = Quat::from_rotation_z(roll) * Quat::from_rotation_y(b.yaw);
        let moving = (b.at.x - before).abs() > 1.6 * dt;
        anim.speed = if holds && c.speed > 0.4 { (c.speed / RUN).clamp(0.55, 1.2) } else { 1.0 };
        let won = winner.is_none_or(|w| w == side);
        anim.play(match (c.state, over) {
            // Quien se queda con la tarta en las manos no la va a soltar ahora.
            (State::Carry | State::Offer(_) | State::Pass(_), Some(_)) if holds => Anim::Tray(false),
            (_, Some(_)) if moving => Anim::Run,
            (_, Some(k)) if k > 0.25 => if won { Anim::Party } else { Anim::Sad },
            (State::Back, _) if c.carrier() == i => Anim::Run,
            (State::Offer(_) | State::Carry, _) if holds => if c.stun > 0.0 { Anim::Shock } else if c.speed > 0.4 { Anim::Tray(true) } else { Anim::Tray(false) },
            (State::Pass(k), _) if holds && k < PASS * 0.7 => Anim::Tray(false),
            (State::Offer(_) | State::Pass(_), _) if next => Anim::Tray(false),
            (State::Done(_), _) if c.carrier() == i => Anim::Party,
            _ if moving => Anim::Run,
            _ if b.toss > 0.0 => Anim::Toss,
            _ if b.joy > 0.0 => Anim::Cheer,
            _ if c.grace > 0.3 && c.tiers < TIERS => Anim::Fright,
            _ if c.whip().abs() > 0.6 => Anim::LookUp,
            _ if next && c.p > TRACK * 0.55 => Anim::HoldHands,
            _ => [Anim::Cheer, Anim::Idle, Anim::Wave][(i + (t / 3.0) as usize) % 3],
        });
        // El nombre, sobre la cabeza; a quien lleva la tarta, a los pies. En la entrega, solo el
        // de quien la coge: juntos se pisarían.
        if let Ok(mut m) = tf.get_mut(s.marks[i]) {
            let handing = c.people.len() > 1 && matches!(c.state, State::Offer(_) | State::Pass(_));
            let done = c.done().is_some();
            let below = !done && over.is_none() && (c.carrier() == i || next && handing);
            m.translation = if handing && c.carrier() == i || !below && !clear[i] {
                Vec3::Y * -60.0
            } else if below {
                floor(side, b.at.x, 1.05) - Vec3::Y * 0.05
            } else {
                at + Vec3::Y * (2.35 + high[i])
            };
        }
    }
    // Las tartas.
    for side in 0..2 {
        s.hop[side] = (s.hop[side] - dt).max(0.0);
        let c = &s.race.crews[side];
        // En las manos de quien la lleva, vaya hacia donde vaya.
        let held = |who: usize| {
            let b = &s.bodies[who];
            floor(side, b.at.x, b.at.y) + b.grip()
        };
        let bounce = Vec3::Y * (ground_at(&s.race.course, c.x()) + hop(s.hop[side]) + 0.035 * (c.speed / RUN) * (t * 17.0).sin().abs());
        let mut spin = 0.0;
        let (at, seen) = match c.state {
            State::Pass(k) if c.people.len() > 1 => {
                // Un saltito y media vuelta de lucimiento de unas manos a otras.
                let k = smooth(k / PASS);
                let to = &s.bodies[c.next().unwrap_or(c.carrier())];
                let from = floor(side, c.x(), 0.0) + Body { yaw: 1.2 * way(c.leg), at: Vec2::ZERO, ..s.bodies[c.carrier()] }.grip();
                spin = k * PI;
                (from.lerp(floor(side, to.at.x, to.at.y) + to.grip(), k) + Vec3::Y * 0.42 * (k * PI).sin(), true)
            }
            State::Back => (held(c.carrier()), false),
            State::Done(at) => {
                let who = Body { yaw: 1.2, at: Vec2::ZERO, ..s.bodies[c.carrier()] };
                let (from, k) = (floor(side, HALF, 0.0) + who.grip(), smooth((t - at) / 0.75));
                (from.lerp(floor(side, 0.0, 0.0) + TABLE + Vec3::Y * (TABLE_TOP + 0.2), k) + Vec3::Y * 1.0 * (k * PI).sin(), true)
            }
            _ => (held(c.carrier()) + bounce, true),
        };
        s.tray_at[side] = at;
        s.wobble[side].step(c.whip() * 0.5 + c.lean * 0.5, dt);
        let tip = if matches!(c.state, State::Done(_)) { 0.0 } else { (0.1 * c.lean).clamp(-0.14, 0.14) };
        if let Ok(mut p) = tf.get_mut(s.trays[side]) {
            p.translation = at;
            p.rotation = Quat::from_rotation_z(-tip) * Quat::from_rotation_y(spin);
            p.scale = if seen { Vec3::ONE } else { HIDDEN };
        }
        for (k, (e, q)) in s.tiers[side].iter().zip(s.wobble[side].layout()).enumerate() {
            if let Ok(mut p) = tf.get_mut(*e) {
                *p = Transform { scale: if k < c.tiers { q.scale } else { HIDDEN }, ..q };
            }
        }
    }
    // El corazón en un puño cuando alguna está a punto de caerse.
    s.beat -= dt;
    if live && s.beat <= 0.0 && s.race.crews.iter().any(|c| c.state == State::Carry && c.whip().abs() > 0.66 && c.grace <= 0.0) {
        s.beat = 0.42;
        sfx(&mut kit.commands, Sfx::Heart);
    }
    for (side, c) in s.race.crews.iter().enumerate() {
        // El subidón deja un reguero de azúcar.
        if live && c.sugar > 0.0 && c.speed > 2.0 && (t * 9.0) as i32 != ((t - dt) * 9.0) as i32 {
            burst(&mut kit, floor(side, c.x() - way(c.leg) * 0.5, 0.1) + Vec3::Y * 0.4, hex(0xfff2b0), 4, 0.07, 1.3);
        }
    }
    // La cámara apenas se mueve: lo justo para acompañar. Al final, a la mesa de quien gana.
    if let (Some(k), Some(w)) = (over, winner) {
        if k > 0.35 {
            table.rig.speed = 1.7;
            table.rig.aim(floor(w, 6.6, 0.0) + Vec3::new(0.0, 2.5, 9.4), floor(w, 8.0, 0.0) + Vec3::Y * 1.75, 0.5);
        }
    } else {
        let mean = (s.tray_at[0].x + s.tray_at[1].x) / 2.0;
        let (eye, look, fov) = HOME;
        table.rig.speed = 1.4;
        table.rig.aim(eye + Vec3::X * 0.09 * mean, look + Vec3::X * 0.05 * mean, fov);
    }
    // En carrera, el marcador es el de `marker`.
    table.clock(match (over, winner) {
        (Some(_), Some(w)) => format!("¡Gana el equipo {}!", TEAM_NAME[w].to_lowercase()),
        (Some(_), None) => "¡Empate!".into(),
        _ => String::new(),
    });
    for i in 0..n {
        phone(&mut table, s, i, live);
    }
    if over.is_some_and(|k| k > 3.6) {
        for i in 0..n {
            let c = &s.race.crews[s.teams.side(i)];
            if c.done().is_some() {
                table.record(i, c.tiers as f32);
            }
        }
        let detail = [0usize, 1].map(|side| {
            let c = &s.race.crews[side];
            let tail = if s.race.first == Some(side) { " y llega antes" } else if c.done().is_none() { ", sin llegar" } else { "" };
            format!("{}{tail}", pisos(c.tiers))
        });
        let o = s.teams.outcomes(winner, detail);
        table.run.finish(o);
    }
}

/// Para las capturas: los dos equipos en la recta final o, con `topple`, el rojo perdiendo el
/// último piso.
#[cfg(test)]
pub(crate) fn stage(s: &mut Bakery, topple: bool) {
    for c in &mut s.race.crews {
        if topple {
            // Junto a la mesa, donde enseguida aparece la bandeja nueva.
            (c.p, c.tiers, c.lean, c.rate, c.grace, c.state) = (TRACK * 0.1, 1, 0.9, 1.0, 0.0, State::Carry);
            break;
        }
        (c.leg, c.p, c.state) = (LEGS - 1, 7.5, State::Carry);
    }
    if !topple {
        // El rojo llega antes, pero va perdiendo.
        (s.race.crews[0].p, s.race.crews[0].tiers, s.race.crews[1].p, s.race.crews[1].tiers) = (TRACK - 0.2, 2, 5.0, 5);
    }
}

fn pisos(n: usize) -> String {
    match n {
        0 => "sin tarta".into(),
        1 => "1 piso".into(),
        _ => format!("{n} pisos"),
    }
}

fn smooth(k: f32) -> f32 {
    let k = k.clamp(0.0, 1.0);
    k * k * (3.0 - 2.0 * k)
}

/// Salto sobre las tortitas, según lo que le queda.
fn hop(left: f32) -> f32 {
    0.55 * (left / 0.42 * PI).sin().max(0.0)
}

fn ground_at(course: &[Trap; 3], x: f32) -> f32 {
    SPOTS.iter().zip(course).filter(|(_, k)| **k == Trap::Pancakes).map(|(s, _)| hump(x - s)).sum()
}

/// Mando y marcador de un jugador.
fn phone(table: &mut Table, s: &Bakery, i: usize, live: bool) {
    let side = s.teams.side(i);
    let c = &s.race.crews[side];
    let (carrier, next) = (c.carrier(), c.next());
    let alone = c.people.len() == 1;
    let wheel = |label: &str, ready: bool| Pad::Steer { action: Some(label.into()), ready, hold: true, flat: true, gauge: None };
    if !live || c.done().is_some() {
        table.score(i, pisos(c.tiers));
        table.pad(i, "¡Mira la tele!", false, wheel("¡CORRE!", false));
        return;
    }
    if carrier == i {
        table.score(i, if c.state == State::Back { "¡Vuelve!" } else { "¡Corre!" });
        match c.state {
            State::Offer(_) if alone => table.pad(i, "¡Media vuelta cuando la tarta esté recta!", true, wheel("¡GIRA!", true)),
            State::Offer(_) => {
                let text = format!("Endereza la tarta: {} la va a coger", next.map_or("tu relevo", |n| table.session.name(n)));
                table.pad(i, text, true, wheel("¡QUIETO!", false));
            }
            State::Back => table.pad(i, "¡Sin tarta! A repetir el tramo con una de un piso", false, wheel("¡CORRE!", false)),
            _ => table.pad(i, advice(c, &s.race.course), true, wheel("¡CORRE!", true)),
        }
        return;
    }
    if next == Some(i) && matches!(c.state, State::Offer(_) | State::Pass(_)) {
        table.score(i, "¡Coge!");
        let on = matches!(c.state, State::Offer(_));
        table.pad(i, "¡Cógela cuando esté recta!", on, Pad::Secret { options: vec![Choice::new("¡COGE!", "#35c065")], picked: None });
        return;
    }
    let rest = s.kitchen.rest[i];
    let ready = rest <= 0.0;
    // Corto, para que se lea desde el sofá aunque sean ocho.
    table.score(i, if ready { "¡Lanza!".to_string() } else { format!("en {} s", rest.ceil()) });
    let text = if next == Some(i) && c.p > TRACK * 0.5 {
        "¡Prepárate, que te toca!".to_string()
    } else if ready {
        "Nata si tu tarta se tambalea; merengue si la rival corre".into()
    } else {
        format!("Rellenando la manga… {} s", rest.ceil())
    };
    let options = vec![Choice::new("Nata", "#ffd35c").off(!ready), Choice::new("Merengue", "#ff7fb0").off(!ready)];
    table.pad(i, text, true, Pad::Secret { options, picked: s.last[i].filter(|_| !ready) });
}

/// Lo que se ve y se oye de cada cosa que pasa en la carrera.
fn happens(kit: &mut Kit, table: &mut Table, s: &mut Bakery, e: Event, t: f32) {
    let feet = |side: usize, c: &Crew| Vec3::new(c.x(), LANE_Y[side], LANE_Z[side]);
    match e {
        Event::Fall { side, tiers, to } => {
            let c = &s.race.crews[side];
            let layout = s.wobble[side].layout();
            let drift = way(c.leg) * c.speed;
            for (k, q) in layout.iter().enumerate().skip(c.tiers).take(tiers) {
                let from = s.tray_at[side] + q.translation;
                let velocity = Vec3::new(to * (1.5 + 0.35 * k as f32) + 0.5 * drift, 1.5, 1.1 + 0.2 * k as f32);
                let e = tier_toy(kit, k, side, Transform { translation: from, ..*q });
                loose(kit, e);
                // Lo que tarda en llegar al mostrador: ahí se convierte en plasta.
                let drop = from.y - LANE_Y[side] - 0.1;
                let fall = (velocity.y + (velocity.y.powi(2) + 26.0 * drop).sqrt()) / 13.0;
                let end = from + Vec3::new(velocity.x, 0.0, velocity.z).clamp_length_max(9.0) * fall;
                let end = Vec3::new(end.x, LANE_Y[side] + 0.02, end.z.min(LANE_Z[side] + 0.85));
                let velocity = Vec3::new(velocity.x, velocity.y, (end.z - from.z) / fall);
                kit.commands.entity(e).insert((Debris { velocity, spin: Vec3::new(1.6, 0.5, -to * 4.2), floor: None }, Ttl(fall)));
                s.splats.push((t + fall, end, k));
            }
            let text = match tiers { 1 => "¡Un piso menos!", _ => "¡Dos de golpe!" };
            let mut at = s.tray_at[side] + Vec3::new(-to * 2.1, 1.2, 0.8);
            at.x = at.x.clamp(-7.2, 7.2);
            // Si era el último, ya lo dice «¡Adiós, tarta!».
            if c.tiers > 0 {
                // Menos que el respiro entre piso y piso: así nunca hay dos a la vez.
                pop_text(kit, at, text, 32.0, TEAM[side], 0.85);
            }
            sfx(&mut kit.commands, Sfx::Bad);
            s.wobble[side].squash.1 += 2.4;
            table.rig.shake = table.rig.shake.max(0.12);
            jolt(kit, c.carrier());
        }
        Event::Ruin(side) => {
            // Lejos de la mesa de salida: de ahí sale enseguida la bandeja nueva.
            let c = &s.race.crews[side];
            let mut at = feet(side, c) + Vec3::Y * 2.7;
            at.x += way(c.leg) * (c.p.clamp(5.6, TRACK - 2.0) - c.p);
            pop_text(kit, at, "¡Adiós, tarta!", 38.0, TEAM[side], 1.1);
            sfx(&mut kit.commands, Sfx::Crumble);
        }
        Event::Fresh(side) => {
            s.wobble[side] = Wobble { squash: (-0.2, 0.0), ..default() };
            burst(kit, feet(side, &s.race.crews[side]) + Vec3::Y * 2.7, hex(0xfffaf0), 20, 0.14, 2.6);
            sfx(&mut kit.commands, Sfx::Pop);
        }
        Event::Trip(side) => {
            let c = &s.race.crews[side];
            burst(kit, feet(side, c) + Vec3::new(way(c.leg) * 0.5, 0.7, 0.2), hex(0xe8b368), 14, 0.1, 2.6);
            sfx(&mut kit.commands, Sfx::Bonk);
            table.rig.shake = table.rig.shake.max(0.1);
            jolt(kit, c.carrier());
        }
        Event::Hop(side) => {
            s.hop[side] = 0.42;
            s.wobble[side].squash.1 -= 2.2;
            sfx(&mut kit.commands, Sfx::Hop);
        }
        Event::Skid(side) => {
            burst(kit, feet(side, &s.race.crews[side]) + Vec3::Y * 0.1, hex(0xe8962c), 6, 0.08, 1.8);
            sfx(&mut kit.commands, Sfx::Skid);
        }
        Event::Offer(side) => {
            if let Some(next) = s.race.crews[side].next() {
                kit.commands.write_message(Buzz(next, Haptic::Turn));
            }
        }
        Event::Taken(side, grade) => {
            let c = &s.race.crews[side];
            // Hacia dentro, para no tapar la tarta justo cuando cambia de manos.
            let at = feet(side, c) + Vec3::new(way(c.leg) * (REACH * 0.5 - 2.7), 3.0, 0.6);
            let alone = c.people.len() == 1;
            if !alone {
                s.bodies[c.carrier()].joy = 1.0;
            }
            match grade {
                Grade::Perfect => {
                    pop_text(kit, at, if alone { "¡Giro perfecto!" } else { "¡Entrega perfecta!" }, 32.0, hex(0xf0a000), 1.0);
                    let cake = s.tray_at[side] + Vec3::Y * 0.6;
                    burst(kit, cake, hex(0xffe08a), 18, 0.1, 3.0);
                    sfx(&mut kit.commands, Sfx::Good);
                }
                Grade::Good => sfx(&mut kit.commands, Sfx::Land),
                Grade::Clumsy => {
                    // Más abajo: a la vez puede salir «¡Un piso menos!».
                    pop_text(kit, at - Vec3::Y * 1.0, "¡Uy, casi!", 30.0, TEAM[side], 0.9);
                    sfx(&mut kit.commands, Sfx::Bonk);
                    jolt(kit, c.next().unwrap_or(c.carrier()));
                }
            }
            s.wobble[side].squash.1 -= 1.4;
        }
        Event::Finish(side) => hooray(kit, Vec3::new(TABLE.x, LANE_Y[side] + 2.8, LANE_Z[side])),
    }
}

/// Un trozo de mostrador en plena carrera: la tarta a punto de caerse y el relevo esperando.
pub fn miniature(kit: &mut Kit, kids: &mut Vec<Entity>) -> (Vec3, Vec3, f32, Color) {
    kids.extend(scenery(kit, &[Trap::Wafers, Trap::Pancakes, Trap::Syrup]));
    let z = LANE_Z[0];
    let who = |kit: &mut Kit, i: usize, outfit: u8, x: f32, dz: f32, yaw: f32, anim: Anim, k: f32| {
        kit.avatar_playing(&dressed(i, outfit), put(x, 0.0, z + dz, yaw, SIZE), anim, k)
    };
    kids.push(who(kit, 0, 5, 4.0, 0.0, 1.1, Anim::Tray(true), 0.32));
    kids.push(who(kit, 3, 1, 6.6, 0.0, -0.9, Anim::HoldHands, 0.0));
    let base = kit.toy(tray(), Transform::from_translation(Vec3::new(4.0, 0.0, z) + Body { at: Vec2::ZERO, yaw: 1.1, toss: 0.0, joy: 0.0, size: SIZE }.grip()).with_rotation(Quat::from_rotation_z(-0.1)));
    let w = Wobble { lag: [(0.55, 0.0), (0.7, 0.0), (0.85, 0.0), (0.95, 0.0), (1.0, 0.0)], ..default() };
    let parts: Vec<Entity> = w.layout().into_iter().enumerate().map(|(k, t)| tier_toy(kit, k, 0, t)).collect();
    kit.adopt(base, &parts);
    kids.push(base);
    (Vec3::new(4.4, 3.0, 9.6), Vec3::new(5.05, 2.05, z), 0.56, hex(0x7fbcae))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Cómo lleva su equipo cada bando en la simulación.
    #[derive(Clone, Copy, Debug)]
    enum Hand {
        Cpu(usize),
        /// Siempre corriendo y sin mirar la tarta.
        Rush,
        /// Botones al tuntún.
        Random,
        /// Siempre andando.
        Stroll,
        /// A ritmo fijo y sin mirar: tantos segundos corriendo de cada tantos.
        Beat(f32, f32),
        /// Lo mismo, sacudiendo el móvil de lado a lado: con qué periodo.
        Shake(f32, f32, f32),
        /// Una persona de verdad, con su torpeza.
        Person(Person),
        /// Lo mismo, pero sin soltar nunca el botón de correr.
        Glued(Person),
        /// Como la CPU, pero tira a posta lo que le queda en cuanto es un piso.
        Dump(usize),
    }

    /// Alguien con el mando en la mano: ve tarde, corrige a golpes y a veces se equivoca de lado.
    #[derive(Clone, Copy, Debug)]
    struct Person {
        /// Segundos que tarda en ver lo que pasa, y cada cuánto cambia de idea.
        see: f32,
        every: f32,
        /// Cuántas veces inclina hacia donde no es.
        wrong: f32,
        /// ¿Inclina con medida, o todo o nada?
        gentle: bool,
        /// ¿Suelta al ver un obstáculo?
        careful: bool,
        /// Cuánto le pesan la inclinación y el impulso, y desde dónde reacciona.
        lean: f32,
        rate: f32,
        dead: f32,
        /// Con qué bamboleo deja de correr.
        calm: f32,
        /// ¿Tira a posta el último piso?
        dump: bool,
    }

    const ADULT: Person = Person { see: 0.35, every: 0.15, wrong: 0.02, gentle: true, careful: true, lean: 0.5, rate: 0.4, dead: 0.1, calm: 0.4, dump: false };
    /// Quien ya le ha cogido el punto.
    const SKILLED: Person = Person { see: 0.25, every: 0.1, wrong: 0.0, rate: 0.8, dead: 0.25, ..ADULT };
    /// De 9 a 10 años.
    const CHILD: Person = Person { see: 0.45, every: 0.2, wrong: 0.05, ..ADULT };
    /// De 6 a 7 años.
    const TINY: Person = Person { see: 0.55, every: 0.3, wrong: 0.1, gentle: false, careful: false, lean: 0.0, rate: 0.4, dead: 0.4, calm: 0.25, dump: false };

    /// Lo que está haciendo esa persona.
    #[derive(Default)]
    struct Grip {
        next: f32,
        want: f32,
        tilt: f32,
        still: bool,
        seen: VecDeque<(f32, f32, f32, f32)>,
    }

    impl Grip {
        fn drive(&mut self, who: Person, race: &Race, side: usize, t: f32, dt: f32) -> Input {
            let c = &race.crews[side];
            self.seen.push_back((t, c.lean, c.whip(), c.rate));
            while self.seen.len() > 1 && self.seen[1].0 <= t - who.see {
                self.seen.pop_front();
            }
            let (_, lean, whip, rate) = self.seen[0];
            if t >= self.next {
                self.next = t + who.every * (0.7 + 0.6 * rand::random::<f32>());
                let u = who.lean * lean + who.rate * rate;
                self.want = if u.abs() < who.dead { 0.0 } else if who.gentle { (-u).clamp(-1.0, 1.0) } else { -u.signum() };
                if rand::random::<f32>() < who.wrong {
                    self.want = -self.want;
                }
                self.still = whip.abs() >= who.calm * if self.still { 0.5 } else { 1.0 };
            }
            self.tilt += (self.want - self.tilt) * (1.0 - (-dt / 0.1).exp());
            let near = who.careful && c.ahead(&race.course).is_some_and(|(k, d)| match k {
                Trap::Wafers => (0.3..1.9).contains(&d) && gate_warns(t) || (0.3..1.5).contains(&d) && gate(t) > 0.1,
                _ => d < 1.2,
            });
            Input { run: !self.still && !near, tilt: self.tilt, grab: matches!(c.state, State::Offer(x) if x > 0.6), ..default() }
        }
    }

    #[derive(Default)]
    struct Tally {
        wins: [usize; 2],
        seconds: f32,
        longest: f32,
        /// Gana quien iba perdiendo a mitad de carrera.
        turned: usize,
        /// Gana quien llega después, con más tarta.
        whole: usize,
        tiers: [usize; 2],
        /// Tartas enteras perdidas.
        ruined: [usize; 2],
    }

    impl Tally {
        /// Qué parte gana el equipo rojo.
        fn share(&self) -> f32 {
            self.wins[0] as f32 / self.wins.iter().sum::<usize>().max(1) as f32
        }
    }

    /// ¿Le queda un solo piso? En la recta final ya no compensa ni pensar en tirarlo.
    fn spoil(c: &Crew) -> bool {
        c.tiers == 1 && !(c.leg + 1 == LEGS && c.p > TRACK * 0.6)
    }

    fn ditch(c: &Crew, input: Input) -> Input {
        Input { run: true, tilt: if c.whip() < 0.0 { -1.0 } else { 1.0 }, ..input }
    }

    /// Partidas enteras, con las mismas reglas y las mismas cabezas que el juego.
    fn play_out(n: usize, hands: [Hand; 2], runs: usize) -> Tally {
        play_at(0, n, hands, runs)
    }

    /// Igual, y si no hay CPU enfrente, con la ayuda y los pinches del nivel `level`.
    fn play_at(level: usize, n: usize, hands: [Hand; 2], runs: usize) -> Tally {
        let mut all = Tally::default();
        for r in 0..runs {
            let teams = Teams::new(n, r);
            let mut race = Race::new([teams.members(0), teams.members(1)], r / 7, [rand::random(), rand::random()]);
            let level = |side: usize| if let Hand::Cpu(l) | Hand::Dump(l) = hands[side] { l } else { level };
            // Como en el juego: las personas llevan la ayuda del nivel de la CPU.
            let aid = AID[level(1)];
            let mut grips: [Grip; 2] = default();
            let beat = 3.0 * rand::random::<f32>();
            let mut kitchen = Kitchen::new(n, |i| level(if i < n { teams.side(i) } else { i - n }));
            let (mut t, dt, mut half) = (0.0f32, 1.0 / 60.0, None);
            while !race.over(t) {
                let input = [0usize, 1].map(|s| match hands[s] {
                    Hand::Cpu(_) => Input { grab: kitchen.grab(&race, s, t, dt), ..kitchen.lead(&race, s, t, dt) },
                    Hand::Beat(on, of) => Input { run: (t + beat) % of < on, tilt: 0.0, grab: true, aid },
                    Hand::Shake(on, of, w) => Input { run: (t + beat) % of < on, tilt: if (t + 0.7 * beat) % w < 0.5 * w { 1.0 } else { -1.0 }, grab: true, aid },
                    Hand::Glued(p) => Input { aid, ..grips[s].drive(Person { calm: 9.0, careful: false, ..p }, &race, s, t, dt) },
                    Hand::Person(p) => {
                        let input = Input { aid, ..grips[s].drive(p, &race, s, t, dt) };
                        if p.dump && spoil(&race.crews[s]) { ditch(&race.crews[s], input) } else { input }
                    }
                    Hand::Dump(_) => {
                        let input = Input { grab: kitchen.grab(&race, s, t, dt), ..kitchen.lead(&race, s, t, dt) };
                        if spoil(&race.crews[s]) { ditch(&race.crews[s], input) } else { input }
                    }
                    Hand::Rush => Input { run: true, tilt: 0.0, grab: true, aid },
                    Hand::Stroll => Input { run: false, tilt: 0.0, grab: true, aid },
                    Hand::Random => {
                        let k = (t * 1.7) as usize * 3 + r;
                        Input { run: dice(k) < 0.6, tilt: 2.0 * dice(k + 50) - 1.0, grab: dice(k + 90) < 0.3, aid }
                    }
                });
                kitchen.help(&race, |_| true, |_| 0.0, t);
                for e in race.step(input, t, dt) {
                    if let Event::Ruin(side) = e {
                        all.ruined[side] += 1;
                    }
                }
                kitchen.fly(&mut race, dt);
                if half.is_none() && race.crews[0].leg + race.crews[1].leg >= 4 {
                    half = race.winner();
                }
                t += dt;
                assert!(t < LIMIT + 1.0 && race.crews.iter().all(|c| c.lean.is_finite() && c.tiers <= TIERS));
            }
            if let Some(w) = race.winner() {
                all.wins[w] += 1;
                all.turned += (half == Some(1 - w)) as usize;
                all.whole += (race.first == Some(1 - w)) as usize;
            }
            all.seconds += t / runs as f32;
            all.longest = all.longest.max(t);
            (0..2).for_each(|s| all.tiers[s] += race.crews[s].tiers);
        }
        all
    }

    #[test]
    fn the_race_is_fair_for_any_party() {
        let runs = 400;
        for n in [2, 3, 5, 8] {
            for level in 0..3 {
                let a = play_out(n, [Hand::Cpu(level); 2], runs);
                let share = a.wins[0] as f32 / a.wins.iter().sum::<usize>().max(1) as f32;
                println!("{n} jugadores, nivel {level}: rojo {:.0} %, {:.1} s de media y {:.1} como mucho, {:.1} pisos, remontadas {:.0} %, gana la más entera {:.0} %", share * 100.0, a.seconds, a.longest, (a.tiers[0] + a.tiers[1]) as f32 / runs as f32 / 2.0, a.turned as f32 / runs as f32 * 100.0, a.whole as f32 / runs as f32 * 100.0);
                assert!((0.35..0.65).contains(&share), "{n} jugadores, nivel {level}: {share}");
                assert!((28.0..52.0).contains(&a.seconds) && a.longest < LIMIT + 1.0, "{} {}", a.seconds, a.longest);
                assert!(a.turned * 10 > runs, "sin remontadas: {}", a.turned);
            }
        }
    }

    #[test]
    fn dropping_the_cake_on_purpose_never_pays() {
        for level in 0..3 {
            let a = play_out(4, [Hand::Dump(level), Hand::Cpu(level)], 1500);
            let share = a.wins[0] as f32 / a.wins.iter().sum::<usize>() as f32;
            println!("tirarla a posta, nivel {level}: {:.1} %", share * 100.0);
            assert!(share < 0.54, "nivel {level}: {share}");
        }
        // Ni con la ayuda puesta.
        for (p, level) in [(ADULT, 0), (CHILD, 0), (TINY, 0), (ADULT, 1), (CHILD, 1)] {
            let [fair, dump] = [false, true].map(|dump| play_at(level, 4, [Hand::Person(Person { dump, ..p }), Hand::Cpu(level)], 1500).share());
            println!("nivel {level}, con {} s de reacción: {:.1} %, y tirándola {:.1} %", p.see, fair * 100.0, dump * 100.0);
            assert!(dump < fair + 0.06, "{dump} contra {fair}");
        }
    }

    #[test]
    fn a_family_can_play_against_the_easy_cpu() {
        let [adult, child, tiny] = [ADULT, CHILD, TINY].map(|p| {
            let a = play_out(4, [Hand::Person(p), Hand::Cpu(0)], 1500);
            println!("con {} s de reacción: gana el {:.1} %, con {:.2} tartas perdidas y {:.1} pisos", p.see, a.share() * 100.0, a.ruined[0] as f32 / 1500.0, a.tiers[0] as f32 / 1500.0);
            a
        });
        // Listones con 4 puntos de margen para el azar de 1500 partidas.
        assert!((0.36..0.64).contains(&child.share()), "de 9 a 10 años: {}", child.share());
        assert!(adult.share() < 0.79 && adult.share() > child.share(), "adulto: {}", adult.share());
        assert!(tiny.ruined[0] < 1650, "de 6 a 7 años pierde {} tartas en 1500 partidas", tiny.ruined[0]);
    }

    #[test]
    fn the_medium_cpu_is_an_even_race_and_the_hard_one_can_be_beaten() {
        let race = |name: &str, hand: Hand, level: usize| {
            let a = play_at(level, 4, [hand, Hand::Cpu(level)], 1500);
            println!("{name}, nivel {level}: {:.1} %, {:.2} tartas perdidas", a.share() * 100.0, a.ruined[0] as f32 / 1500.0);
            (a.share(), a.ruined[0] as f32 / 1500.0)
        };
        // Los listones dejan unos 4 puntos para el azar de 1500 partidas.
        let adult = race("adulto", Hand::Person(ADULT), 1).0;
        assert!((0.4..0.57).contains(&adult), "{adult}");
        let child = race("de 9 a 10 años", Hand::Person(CHILD), 1).0;
        assert!((0.14..0.39).contains(&child), "{child}");
        assert!(race("de 6 a 7 años", Hand::Person(TINY), 1).1 < 1.6);
        assert!(race("a ciegas", Hand::Shake(0.45, 1.5, 0.6), 1).0 < 0.22);
        let skilled = race("adulto hábil", Hand::Person(SKILLED), 2).0;
        assert!((0.23..0.49).contains(&skilled), "{skilled}");
        let adult = race("adulto", Hand::Person(Person { lean: 0.0, calm: 0.25, ..ADULT }), 2).0;
        assert!((0.06..0.24).contains(&adult), "{adult}");
    }

    #[test]
    fn never_letting_go_of_the_run_button_does_not_pay() {
        for level in 0..3 {
            for (name, p) in [("hábil", SKILLED), ("adulto", ADULT), ("de 9 a 10 años", CHILD)] {
                // Sin ayuda, quien tarda en reaccionar corrige antes de que vaya a más.
                let p = if level == 2 && p.see > 0.3 { Person { lean: 0.0, calm: 0.25, ..p } } else { p };
                let [fair, glued] = [Hand::Person(p), Hand::Glued(p)].map(|h| play_at(level, 4, [h, Hand::Cpu(level)], 1000).share());
                let duel = play_at(level, 4, [Hand::Glued(p), Hand::Person(p)], 1000).share();
                println!("nivel {level}, {name}: {:.0} %, y sin soltar {:.0} %; contra su propia mano, {:.0} %", fair * 100.0, glued * 100.0, duel * 100.0);
                assert!(glued < fair + 0.02, "nivel {level}, {name}: {glued} contra {fair}");
                assert!(duel < 0.5, "nivel {level}, {name}: {duel}");
            }
        }
    }

    #[test]
    fn toppings_work_when_they_are_needed() {
        let mut race = Race::new([vec![0, 1], vec![2, 3]], 0, [0.0; 2]);
        let mut k = Kitchen::new(4, |_| 1);
        for (whip, speed, treat, wait) in [(0.0, WALK, Treat::Cream, REFILL[0]), (0.6, WALK, Treat::Cream, REFILL[1]), (0.0, WALK, Treat::Meringue, REFILL[0]), (0.0, RUN, Treat::Meringue, REFILL[1])] {
            race.crews[0].lean = whip;
            race.crews[1].speed = speed;
            k.rest.fill(0.0);
            assert!(k.throw(&race, 1, treat, 0.0) && k.rest[1] == wait);
        }
        // A destiempo, casi no se nota.
        let rate = |punch: f32| {
            let mut r = race.clone();
            r.land(0, Treat::Meringue, 1.0, punch);
            r.crews[1].rate
        };
        assert!(rate(PUNCH[1]) > 4.0 * rate(PUNCH[0]));
    }

    #[test]
    fn skill_beats_luck_and_button_mashing() {
        // Sin mirar ni inclinar, ningún ritmo le gana a la CPU más floja.
        for (on, of) in [(0.15, 0.5), (0.2, 0.4), (0.25, 0.75), (0.3, 0.9), (0.3, 1.2), (0.4, 0.8), (0.42, 1.2), (0.6, 1.5), (0.8, 1.6), (1.2, 2.7)] {
            let a = play_out(4, [Hand::Beat(on, of), Hand::Cpu(0)], 400);
            println!("a ciegas, {on} de cada {of} s: {:.0} %", a.wins[0] as f32 / 4.0);
            assert!(a.wins[0] < 160, "{on} de cada {of} s: {:?}", a.wins);
        }
        // Ni sacudiendo el móvil sin mirar: la ayuda es para quien corrige. La mejor ronda el 37 %.
        for (on, of, w) in [(0.27, 0.9, 0.3), (0.45, 1.5, 0.3), (0.27, 0.9, 0.6), (0.36, 1.2, 0.6), (0.45, 1.5, 0.6), (0.48, 1.2, 1.0), (0.45, 1.5, 1.0), (1.0, 1.0, 0.3), (1.0, 1.0, 0.6), (1.0, 1.0, 1.0), (1.0, 1.0, 2.4)] {
            let a = play_out(4, [Hand::Shake(on, of, w), Hand::Cpu(0)], 2000);
            println!("sacudiendo cada {w} s, {on} de cada {of} s: {:.0} %", a.share() * 100.0);
            assert!(a.share() < 0.42, "cada {w} s, {on} de cada {of} s: {}", a.share());
        }
        for (better, worse, least) in [
            // Rondan el 77, el 64 y el 64 %: tres niveles, pero ninguno es una pared.
            (Hand::Cpu(2), Hand::Cpu(0), 0.7),
            (Hand::Cpu(1), Hand::Cpu(0), 0.58),
            (Hand::Cpu(2), Hand::Cpu(1), 0.58),
            (Hand::Cpu(0), Hand::Random, 0.75),
            (Hand::Cpu(1), Hand::Rush, 0.8),
            (Hand::Cpu(1), Hand::Stroll, 0.8),
        ] {
            let a = play_out(4, [better, worse], 1500);
            println!("{better:?} contra {worse:?}: {:?}", a.wins);
            assert!(a.wins[0] as f32 >= least * 1500.0, "{better:?} contra {worse:?}: {:?}", a.wins);
        }
    }

    fn crew() -> Crew {
        Crew::new(vec![0, 1], 0.0)
    }

    const PLAIN: [Trap; 3] = [Trap::Syrup; 3];

    #[test]
    fn running_topples_the_cake_and_walking_steadies_it() {
        let mut c = crew();
        let mut out = vec![];
        c.lean = 0.3;
        let mut t = 0.0;
        while c.tiers == TIERS && t < 6.0 {
            c.step(0, Input { run: true, ..default() }, &PLAIN, t, 0.016, &mut out);
            t += 0.016;
        }
        assert!(c.tiers < TIERS && out.iter().any(|e| matches!(e, Event::Fall { .. })), "corriendo sin equilibrar, se cae");
        let mut c = crew();
        (c.lean, out) = (0.7, vec![]);
        for k in 0..400 {
            c.step(0, default(), &PLAIN, k as f32 * 0.016, 0.016, &mut out);
        }
        assert!(c.lean.abs() < 0.2 && c.tiers == TIERS && out.is_empty(), "andando se endereza: {}", c.lean);
    }

    #[test]
    fn losing_everything_repeats_the_leg_with_the_spare_cake() {
        let mut c = crew();
        let mut out = vec![];
        (c.leg, c.p, c.tiers, c.lean, c.speed) = (2, 9.0, 1, 1.4, RUN);
        c.step(0, default(), &PLAIN, 0.0, 0.016, &mut out);
        assert!(c.tiers == 0 && c.state == State::Back && out.contains(&Event::Ruin(0)));
        for k in 0..120 {
            c.step(0, default(), &PLAIN, k as f32 * 0.016, 0.016, &mut out);
        }
        assert!(c.leg == 2 && c.tiers == SPARE && c.p < 1.0 && out.contains(&Event::Fresh(0)), "{c:?}");
    }

    #[test]
    fn the_cake_is_best_taken_upright() {
        let take = |lean: f32| {
            let mut c = crew();
            (c.state, c.lean, c.p) = (State::Offer(1.0), lean, TRACK);
            let mut out = vec![];
            c.step(0, Input { grab: true, ..default() }, &PLAIN, 1.0, 0.016, &mut out);
            let Some(Event::Taken(0, grade)) = out.first().copied() else { panic!("{out:?}") };
            (grade, c)
        };
        assert_eq!(take(0.05).0, Grade::Perfect);
        assert_eq!(take(-0.35).0, Grade::Good);
        assert_eq!(take(0.8).0, Grade::Clumsy);
        let mut c = take(0.0).1;
        assert!(c.sugar > PASS && c.carrier() == 0 && c.next() == Some(1));
        let mut out = vec![];
        for k in 0..40 {
            c.step(0, default(), &PLAIN, k as f32 * 0.016, 0.016, &mut out);
        }
        assert!(c.leg == 1 && c.carrier() == 1 && c.state == State::Carry);
        // Si nadie la coge, no se espera para siempre.
        let mut c = crew();
        c.state = State::Offer(0.0);
        for k in 0..260 {
            c.step(0, default(), &PLAIN, k as f32 * 0.016, 0.016, &mut out);
        }
        assert_eq!(c.leg, 1);
    }

    #[test]
    fn everyone_carries_and_always_has_a_place_to_wait() {
        for n in 2..=8 {
            for seed in 0..6 {
                let t = Teams::new(n, seed);
                let mut race = Race::new([t.members(0), t.members(1)], seed, [0.1, 0.6]);
                for leg in 0..=LEGS {
                    for side in 0..2 {
                        // La vuelta de más es la fiesta, con la tarta ya en la mesa.
                        race.crews[side].leg = leg.min(LEGS - 1);
                        if leg == LEGS {
                            race.crews[side].state = State::Done(30.0);
                        }
                        let posts: Vec<_> = t.members(side).into_iter().filter(|i| leg == LEGS || race.crews[side].carrier() != *i).map(|i| post(&race, side, i)).collect();
                        for (k, a) in posts.iter().enumerate() {
                            assert!(a.0.abs() < 9.8 && a.1.abs() < 1.3, "{a:?}");
                            assert!(leg != LEGS || a.0 > 3.0, "la fiesta está a la derecha: {a:?}");
                            assert!(leg != LEGS - 1 || a.0 < HALF - 0.8 || a.0 > HALF + 0.8, "estorba en la meta: {a:?}");
                            assert!(posts[k + 1..].iter().all(|b| Vec2::from(*a).distance(Vec2::from(*b)) > 0.6), "{n} en el tramo {leg}: {posts:?}");
                        }
                    }
                }
                for side in 0..2 {
                    let c = &race.crews[side];
                    assert!(c.people.iter().all(|i| (0..LEGS).any(|l| c.who(l) == *i)), "todos la llevan alguna vez");
                }
            }
        }
    }

    #[test]
    fn arriving_first_is_worth_one_tier() {
        let mut race = Race::new([vec![0], vec![1]], 0, [0.0; 2]);
        (race.crews[0].tiers, race.crews[0].state, race.first) = (3, State::Done(30.0), Some(0));
        race.crews[1].tiers = 5;
        assert!(!race.over(31.0), "el azul aún puede ganar");
        assert!(race.over(30.0 + CHASE), "pero no se le espera toda la noche");
        assert_eq!(race.winner(), Some(0), "sin llegar no hay fiesta");
        race.crews[1].state = State::Done(35.0);
        assert!(race.over(35.0) && race.winner() == Some(1));
        // A igualdad de puntos, la más entera.
        race.crews[1].tiers = 4;
        assert_eq!(race.winner(), Some(1));
        race.crews[1].tiers = 3;
        assert_eq!(race.winner(), Some(0));
        race.crews[1].state = State::Carry;
        assert!(race.over(31.0), "ya no puede ganar");
    }

    #[test]
    fn the_first_place_follows_the_points() {
        let mut race = Race::new([vec![0], vec![1]], 0, [0.0; 2]);
        (race.crews[0].tiers, race.crews[0].state, race.first) = (2, State::Done(30.0), Some(0));
        race.crews[1].tiers = 5;
        assert_eq!(race.ahead(), Some(1), "ha llegado antes, pero va perdiendo");
        race.crews[1].tiers = 3;
        assert_eq!(race.ahead(), Some(1), "a igualdad, la más entera");
        race.crews[1].tiers = 2;
        assert_eq!(race.ahead(), Some(0));
    }

    #[test]
    fn a_topping_never_decides_the_race_alone() {
        for (n, side) in [(2, 0), (8, 1)] {
            let t = Teams::new(n, 0);
            let mut race = Race::new([t.members(0), t.members(1)], 0, [0.0; 2]);
            race.crews[1 - side].speed = RUN;
            let helpers = race.helpers(side);
            for _ in 0..helpers {
                race.land(side, Treat::Meringue, 1.0, 1.0);
            }
            let foe = &race.crews[1 - side];
            assert!(foe.tiers == TIERS && foe.whip() < 0.3, "entre todos, un buen susto y nada más: {}", foe.whip());
            assert!((foe.rate - 1.6).abs() < 0.01, "lo mismo sean uno o tres");
        }
        // La manga tarda en rellenarse, y quien lleva la tarta no lanza.
        let race = Race::new([vec![0, 1], vec![2, 3]], 0, [0.0; 2]);
        let mut k = Kitchen::new(4, |_| 1);
        k.rest.fill(0.0);
        assert!(!k.throw(&race, 0, Treat::Cream, 0.0) && k.throw(&race, 1, Treat::Cream, 0.0) && !k.throw(&race, 1, Treat::Cream, 0.0));
        assert!(!k.throw(&race, 4, Treat::Cream, 0.0), "el ratón solo ayuda a quien va solo");
    }

    #[test]
    fn the_gate_stops_runners_and_walkers_wait() {
        assert!(gate(0.5) == 0.0 && gate(2.0) == 1.0 && gate_warns(1.0));
        let course = [Trap::Wafers, Trap::Syrup, Trap::Syrup];
        let at = SPOTS[0] + HALF + REACH - 0.55;
        for (speed, trips) in [(RUN, true), (WALK, false)] {
            let mut c = crew();
            (c.p, c.speed) = (at - 0.01, speed);
            let mut out = vec![];
            c.step(0, Input { run: trips, ..default() }, &course, 2.0, 0.016, &mut out);
            assert_eq!(out.contains(&Event::Trip(0)), trips);
            assert!(c.p <= at && c.speed == 0.0);
        }
    }

    #[test]
    fn the_scoreboard_does_not_flicker() {
        let mut a = Ahead::default();
        assert_eq!(a.follow(Some(0), 0.1), None);
        assert_eq!(a.follow(Some(0), 0.7), Some(0));
        for k in 0..20 {
            assert_eq!(a.follow(Some(k % 2), 0.8 + 0.1 * k as f32), Some(0), "codo con codo no salta");
        }
        assert_eq!(a.follow(Some(1), 5.0), Some(1));
        assert_eq!(a.follow(None, 0.0), None, "partida nueva");
    }

    #[test]
    fn the_wobble_travels_up_the_cake() {
        let mut w = Wobble::default();
        for _ in 0..6 {
            w.step(1.0, 0.016);
        }
        assert!(w.lag[0].0 > w.lag[2].0 && w.lag[2].0 > w.lag[4].0, "el de abajo tira de los demás: {:?}", w.lag);
        for _ in 0..400 {
            w.step(1.0, 0.016);
        }
        let l = w.layout();
        assert!(l.windows(2).all(|p| p[1].translation.x > p[0].translation.x && p[1].translation.y > p[0].translation.y));
        assert!((0.4..1.3).contains(&l[4].translation.x), "{}", l[4].translation.x);
    }
}
