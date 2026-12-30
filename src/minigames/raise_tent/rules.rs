//! Reglas de «Sube la carpa», sin escena: el tambor, las cuerdas, el mástil y el viento.
//!
//! Cada carpa cuelga de dos cuerdas. Un tirón a compás sube su lado; si los dos lados tiran en
//! el mismo golpe, hay premio. Un lado que se adelanta tuerce el mástil y no sube más hasta que
//! el otro lo alcance; muy torcido, la lona resbala. El oso se calla algún golpe para pillar a
//! quien tire sin mirar. Antes de cada racha la lona se hincha y los tirones valen más, pero a
//! quien la racha pille sin aguantar se lo lleva volando.

use crate::minigames::gauss;
use crate::minigames::table::by_level;
use crate::state::Difficulty;

/// Segundos entre golpes de tambor.
pub const PERIOD: f32 = 0.75;
/// Pasado este tiempo, gana la carpa más alta.
pub const LIMIT: f32 = 60.0;
/// Alturas en las que se clava una estaca: de ahí ya no se baja.
pub const STAKES: [f32; 2] = [0.34, 0.68];
/// Lo que sube un lado con un tirón redondo de toda su gente.
const STEP: f32 = 0.043;
/// Premio para los dos lados cuando tiran en el mismo golpe.
const TOGETHER: f32 = 0.011;
/// Quien lleva las dos cuerdas nunca se descoordina consigo mismo: tira un pelín menos.
const ALONE: f32 = 0.98;
/// A quien va por detrás le anima el público: tira más fuerte, hasta este tope.
const CHEERED: f32 = 0.3;
/// Antes de la racha, la lona hinchada ayuda.
const PUFFED: f32 = 1.5;
/// Lo que resbala la cuerda por tirar cuando el oso se calla el golpe, en tirones.
const FOOLED: f32 = 1.5;
/// Y lo que se suma cada vez que se pica en uno detrás de otro: ya no es un despiste.
const STUBBORN: f32 = 1.0;
/// Quien viene de aguantar tiene que soltar este rato para volver a tirar con fuerza.
const RESTED: f32 = 0.3;
const STIFF: f32 = 0.25;
/// Desfase, desde el golpe, para un tirón redondo y para uno que aún vale.
const CRISP: f32 = 0.13;
const FAIR: f32 = 0.24;
/// La gente (y los móviles) van siempre un pelín tarde.
const LAG: f32 = 0.03;
/// Con esta ventaja, un lado va alto: tirar más de él no sirve.
pub const HIGH: f32 = 0.045;
/// Y con esta, la lona resbala.
pub const SLIP: f32 = 0.16;
/// Lo que se lleva el viento cada segundo de quien no se agarra.
const LOOSE: f32 = 0.10;
/// Lo que se tarda en clavar los talones.
const DIG: f32 = 0.2;
/// Un toque algo largo sigue siendo un tirón; más, ya es estar agarrado.
const STUCK: f32 = 0.45;
/// Quien ha salido volando cae sentado y tarda esto en levantarse; hasta entonces no tira.
const TUMBLE: f32 = 0.9;
/// Lo que se recoge en cada golpe del aviso por estar ya agarrado, en tirones: agarrarse
/// pronto rinde menos que apurar, pero no es tiempo perdido.
const HUDDLE: f32 = 0.6;
/// Cuánto se ayuda a las personas según el nivel de la CPU. No se dice en pantalla.
pub const AID: [f32; 3] = [1.0, 0.5, 0.0];
/// Empieza a notarse cuando la carpa va esto por detrás, y llega entera el doble de lejos.
const BEHIND: f32 = 0.04;
/// Si las dos carpas van tan lentas que no estarían en pie en estos segundos, los tirones de las
/// personas rinden más, hasta este tope. Entero en fácil y media.
const PACE: f32 = 50.0;
const NUDGE: f32 = 0.8;
/// Con la ayuda completa: margen de más en el golpe, y lo que se perdona del golpe callado y
/// del viento.
const LEEWAY: f32 = 0.08;
const SPARED: f32 = 0.9;
const SHELTER: f32 = 0.6;

/// El sitio de cada cual: su carpa y cuánto pesa su tirón en cada cuerda.
#[derive(Clone, Copy, Debug)]
pub struct Post {
    pub team: usize,
    /// La cuerda que lleva; quien está solo lleva las dos.
    pub side: Option<usize>,
    pub share: [f32; 2],
}

/// Reparte las cuerdas de una carpa entre su gente.
pub fn posts(team_of: &[usize]) -> Vec<Post> {
    let size = |t: usize| team_of.iter().filter(|x| **x == t).count();
    (0..team_of.len())
        .map(|i| {
            let team = team_of[i];
            let seat = team_of[..i].iter().filter(|t| **t == team).count();
            let n = size(team);
            if n == 1 {
                return Post { team, side: None, share: [1.0; 2] };
            }
            let side = seat % 2;
            let mates = if side == 0 { n.div_ceil(2) } else { n / 2 };
            let mut share = [0.0; 2];
            share[side] = 1.0 / mates as f32;
            Post { team, side: Some(side), share }
        })
        .collect()
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gust {
    /// Empieza a hincharse el nubarrón, sopla y amaina.
    pub warn: f32,
    pub hit: f32,
    pub end: f32,
    /// De dónde viene: −1 de la izquierda y 1 de la derecha.
    pub from: f32,
}

/// Las rachas de una partida: cada vez más largas, y nunca se sabe del todo cuándo rompen.
pub fn forecast(mut luck: impl FnMut() -> f32) -> Vec<Gust> {
    let mut t = 6.0;
    let mut out = vec![];
    while t < LIMIT {
        let k = out.len() as f32;
        let hit = t + 1.6 + 0.9 * luck();
        let end = hit + 1.3 + (0.1 * k).min(0.4) + 0.6 * luck();
        out.push(Gust { warn: t, hit, end, from: if luck() < 0.5 { -1.0 } else { 1.0 } });
        t = end + 4.2 + 2.2 * luck();
    }
    out
}

/// Golpes que el oso se va a callar: nunca los primeros, para coger el compás, ni dos seguidos.
pub fn rests(mut luck: impl FnMut() -> f32) -> Vec<bool> {
    let mut out: Vec<bool> = vec![];
    while (out.len() as f32) < LIMIT / PERIOD + 2.0 {
        let hush = out.len() > 5 && !out[out.len() - 1] && luck() < 0.46;
        out.push(hush);
    }
    out
}

/// Qué tiempo hace, con lo que va de aviso o de racha (de 0 a 1).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Air {
    Calm,
    Warn(f32),
    Blow(f32),
}

#[derive(Clone, Debug, Default)]
pub struct Tent {
    /// Cuerda recogida de cada lado, de 0 a 1.
    pub rope: [f32; 2],
    /// Estacas clavadas.
    pub stakes: usize,
    /// Fuerza junta de cada lado en el golpe `beat`.
    pull: [f32; 2],
    beat: i32,
    paid: bool,
    /// Está resbalando ahora mismo.
    pub sliding: bool,
    pub done: Option<f32>,
}

impl Tent {
    pub fn height(&self) -> f32 {
        (self.rope[0] + self.rope[1]) / 2.0
    }

    /// Inclinación: positiva, hacia la derecha.
    pub fn tilt(&self) -> f32 {
        self.rope[1] - self.rope[0]
    }

    /// Cuánto se ha adelantado ese lado al otro.
    pub fn lead(&self, side: usize) -> f32 {
        self.rope[side] - self.rope[1 - side]
    }

    fn floor(&self) -> f32 {
        if self.stakes == 0 { 0.0 } else { STAKES[self.stakes - 1] }
    }

    fn haul(&mut self, side: usize, by: f32) {
        self.rope[side] = (self.rope[side] + by).clamp(self.floor().min(self.rope[side]), 1.0);
    }
}

/// Las manos de cada jugador.
#[derive(Clone, Debug)]
pub struct Hand {
    /// Desde cuándo aguanta.
    held: Option<f32>,
    /// Cuándo soltó la última vez que estuvo aguantando.
    eased: f32,
    /// Hasta cuándo no puede volver a tirar de cada cuerda, y último golpe usado.
    lock: [f32; 2],
    beat: [i32; 2],
    last: [f32; 2],
    /// Golpes callados seguidos en los que ha picado, y el último que ya se le ha contado.
    fooled: u32,
    heard: i32,
    /// Se lo está llevando el viento.
    pub kite: bool,
    /// Hasta cuándo está en el suelo, levantándose.
    down: f32,
    pub good: u32,
    /// Ayuda callada, de 0 a 1. La CPU nunca la lleva.
    pub aid: f32,
}

/// Lo que acaba de pasar, para contarlo en la escena.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    /// Tirón de `who` en una cuerda, con su acierto de 0 a 1.
    Tug { who: usize, side: usize, crisp: bool },
    Miss { who: usize },
    /// Ha tirado en un golpe callado.
    Fooled { who: usize },
    /// Ha tirado del lado que ya iba alto.
    Skew { who: usize, side: usize },
    Together { team: usize },
    Stake { team: usize, k: usize },
    Slide { team: usize },
    Warn,
    Blow,
    Calm,
    /// La racha levanta a alguien del suelo.
    Kite { who: usize },
    Up { team: usize },
}

#[derive(Clone, Debug)]
pub struct Show {
    pub t: f32,
    pub posts: Vec<Post>,
    pub hands: Vec<Hand>,
    pub tents: [Tent; 2],
    pub gusts: Vec<Gust>,
    rests: Vec<bool>,
    pub ended: Option<f32>,
}

/// Golpe de tambor más cercano y desfase con él.
pub fn beat_at(t: f32) -> (i32, f32) {
    let k = ((t - LAG) / PERIOD).round();
    (k as i32, t - LAG - k * PERIOD)
}

impl Show {
    pub fn new(posts: Vec<Post>, gusts: Vec<Gust>) -> Self {
        let hands = posts.iter().map(|_| Hand { held: None, eased: -9.0, lock: [0.0; 2], beat: [-1; 2], last: [-9.0; 2], fooled: 0, heard: -1, kite: false, down: -9.0, good: 0, aid: 0.0 }).collect();
        Self { t: 0.0, posts, hands, tents: Default::default(), gusts, rests: vec![], ended: None }
    }

    pub fn with_rests(self, rests: Vec<bool>) -> Self {
        Self { rests, ..self }
    }

    /// ¿Se calla el oso el golpe `k`?
    pub fn hush(&self, k: i32) -> bool {
        usize::try_from(k).is_ok_and(|k| self.rests.get(k) == Some(&true))
    }

    /// La racha que toca ahora o la siguiente.
    pub fn gust(&self) -> Option<Gust> {
        self.gusts.iter().copied().find(|g| self.t < g.end)
    }

    pub fn air(&self) -> Air {
        match self.gust() {
            Some(g) if self.t >= g.hit => Air::Blow((self.t - g.hit) / (g.end - g.hit)),
            Some(g) if self.t >= g.warn => Air::Warn((self.t - g.warn) / (g.hit - g.warn)),
            _ => Air::Calm,
        }
    }

    pub fn braced(&self, i: usize) -> bool {
        self.hands[i].held.is_some_and(|h| self.t - h >= DIG)
    }

    /// ¿Va alto el lado de este jugador? Quien lleva las dos, `side`.
    pub fn must_wait(&self, i: usize, side: usize) -> bool {
        self.tents[self.posts[i].team].lead(side) > HIGH
    }

    /// De qué cuerdas tira la tecla (o el gesto) de cada cual: quien va solo, de las dos, menos
    /// de la que vaya alta.
    pub fn ropes(&self, i: usize) -> Vec<usize> {
        match self.posts[i].side {
            Some(side) => vec![side],
            None => (0..2).filter(|k| !self.must_wait(i, *k)).collect(),
        }
    }

    /// Fuerza que da el público: 1 si se va por delante y algo más cuanto más atrás.
    pub fn cheer(&self, team: usize) -> f32 {
        let behind = self.tents[1 - team].height() - self.tents[team].height();
        1.0 + ((behind - 0.04) * 2.2).clamp(0.0, CHEERED)
    }

    /// ¿Está en el suelo, después de volar?
    pub fn fallen(&self, i: usize) -> bool {
        !self.hands[i].kite && self.t < self.hands[i].down
    }

    /// Segundos que le faltan para volver a tirar.
    pub fn getting_up(&self, i: usize) -> f32 {
        (self.hands[i].down - self.t).max(0.0)
    }

    /// Lo lenta que va la partida, de 0 a 1: cuenta la carpa más alta, así que vale lo mismo para
    /// los dos equipos.
    fn slow(&self) -> f32 {
        let top = self.tents[0].height().max(self.tents[1].height());
        ((self.t / PACE - top) / 0.1).clamp(0.0, 1.0)
    }

    /// Ayuda que le toca ahora a este jugador: entera si su carpa va por detrás, y nada si va
    /// igualada o ganando.
    fn mercy(&self, i: usize) -> f32 {
        let team = self.posts[i].team;
        let behind = self.tents[1 - team].height() - self.tents[team].height();
        self.hands[i].aid * (behind / BEHIND - 1.0).clamp(0.0, 1.0)
    }

    /// Tirón de `who` en la cuerda `side`.
    pub fn tug(&mut self, who: usize, side: usize) -> Vec<Event> {
        let (t, post) = (self.t, self.posts[who]);
        let air = self.air();
        let mercy = self.mercy(who);
        let cheer = self.cheer(post.team) * (1.0 + NUDGE * self.slow() * (2.0 * self.hands[who].aid).min(1.0));
        let (k, off) = beat_at(t);
        let hush = self.hush(k);
        let tent = &mut self.tents[post.team];
        let hand = &mut self.hands[who];
        let share = post.share[side];
        // Con la racha encima no se tira: se aguanta. Y aguantando no se tira.
        if self.ended.is_some() || share == 0.0 || matches!(air, Air::Blow(_)) || hand.held.is_some_and(|h| t - h > STUCK) || t < hand.down {
            return vec![];
        }
        if t < hand.lock[side] || hand.beat[side] == k {
            // Un rebote del dedo no cuenta, pero aporrear enreda la cuerda.
            if t - hand.last[side] > 0.22 {
                hand.lock[side] = t + 0.4;
            }
            return vec![];
        }
        hand.last[side] = t;
        if hush {
            hand.beat[side] = k;
            hand.lock[side] = t + 0.36;
            // Quien va solo pica con las dos cuerdas a la vez: es el mismo despiste.
            if hand.heard != k {
                (hand.heard, hand.fooled) = (k, hand.fooled + 1);
            }
            let again = (hand.fooled - 1).min(2) as f32;
            tent.haul(side, -(FOOLED * (1.0 - SPARED * mercy) + STUBBORN * again) * STEP * share);
            return vec![Event::Fooled { who }];
        }
        if off.abs() > FAIR + LEEWAY * mercy {
            hand.lock[side] = t + 0.5;
            tent.haul(side, -0.3 * STEP * share);
            return vec![Event::Miss { who }];
        }
        hand.beat[side] = k;
        hand.lock[side] = t + 0.36;
        let crisp = off.abs() <= CRISP + LEEWAY * mercy;
        hand.good += crisp as u32;
        let lead = tent.lead(side);
        if lead > HIGH {
            // Tirar del lado que ya va alto no sirve de nada: hay que esperar al otro.
            return vec![Event::Skew { who, side }];
        }
        // Lo que se ha quedado bajo recupera antes.
        let ease = if lead < -HIGH { 1.35 } else { 1.0 };
        let puff = if matches!(air, Air::Warn(_)) { PUFFED } else { 1.0 };
        let stiff = if t - hand.eased < RESTED { STIFF } else { 1.0 };
        let q = if crisp { 1.0 } else { 0.6 } * stiff;
        let alone = if post.side.is_none() { ALONE } else { 1.0 };
        tent.haul(side, STEP * share * q * ease * puff * cheer * alone);
        let mut out = vec![Event::Tug { who, side, crisp }];
        if tent.beat != k {
            (tent.beat, tent.pull, tent.paid) = (k, [0.0; 2], false);
        }
        tent.pull[side] += share * q;
        let both = tent.pull[0].min(tent.pull[1]);
        if !tent.paid && both >= 0.5 {
            tent.paid = true;
            for s in 0..2 {
                tent.haul(s, TOGETHER * puff * cheer);
            }
            out.push(Event::Together { team: post.team });
        }
        out
    }

    /// En el golpe `k` del aviso, quien ya está agarrado recoge algo de cuerda sin tirar.
    fn huddle(&mut self, k: i32) {
        for i in 0..self.posts.len() {
            let (post, cheer) = (self.posts[i], self.cheer(self.posts[i].team));
            for side in 0..2 {
                if self.braced(i) && post.share[side] > 0.0 && self.hands[i].beat[side] != k && self.tents[post.team].lead(side) <= HIGH {
                    self.tents[post.team].haul(side, HUDDLE * STEP * post.share[side] * cheer);
                }
            }
        }
    }

    /// Avanza `dt` con quien esté aguantando.
    pub fn step(&mut self, dt: f32, holding: &[bool]) -> Vec<Event> {
        let mut out = vec![];
        let before = self.air();
        // Un golpe callado que se deja pasar entero borra los despistes.
        let past = beat_at(self.t).0;
        self.t += dt;
        if beat_at(self.t).0 != past && self.hush(past) {
            self.hands.iter_mut().filter(|h| h.heard != past).for_each(|h| h.fooled = 0);
        }
        for (h, on) in self.hands.iter_mut().zip(holding) {
            if !on && h.held.is_some_and(|s| self.t - s >= DIG) {
                h.eased = self.t;
            }
            h.held = on.then(|| h.held.unwrap_or(self.t));
        }
        if self.ended.is_some() {
            return out;
        }
        let air = self.air();
        match (before, air) {
            (Air::Calm, Air::Warn(_)) => out.push(Event::Warn),
            (Air::Warn(_), Air::Blow(_)) => out.push(Event::Blow),
            (Air::Blow(_), Air::Calm | Air::Warn(_)) => out.push(Event::Calm),
            _ => {}
        }
        if matches!(air, Air::Warn(_)) && beat_at(self.t).0 != past && !self.hush(past) {
            self.huddle(past);
        }
        let blow = matches!(air, Air::Blow(_)).then(|| self.gust()).flatten();
        for i in 0..self.posts.len() {
            let loose = blow.is_some_and(|g| self.t > g.hit + 0.3) && !self.braced(i);
            if loose && !self.hands[i].kite {
                out.push(Event::Kite { who: i });
            }
            self.hands[i].kite = loose;
            if loose {
                self.hands[i].down = self.t + TUMBLE;
            }
        }
        for team in 0..2 {
            // Cuánta cuerda de cada lado anda suelta.
            let loose = [0usize, 1].map(|s| {
                (0..self.posts.len()).filter(|i| self.posts[*i].team == team && !self.braced(*i)).map(|i| self.posts[i].share[s] * (1.0 - SHELTER * self.mercy(i))).sum::<f32>()
            });
            let tent = &mut self.tents[team];
            if let Some(g) = blow {
                // Cuanta más lona arriba, más coge el viento. Y el lado de donde sopla cede algo
                // aunque se aguante: al amainar hay que enderezar.
                let sail = 0.55 + 0.75 * tent.height();
                for s in 0..2 {
                    let windward = (s as f32 * 2.0 - 1.0) == g.from;
                    let loss = LOOSE * loose[s] + if windward { 0.06 } else { 0.0 };
                    tent.haul(s, -loss * sail * dt);
                }
            }
            let tilt = tent.tilt();
            let sliding = tilt.abs() > SLIP;
            if sliding {
                let high = (tilt > 0.0) as usize;
                let much = 1.0 + (tilt.abs() - SLIP) * 6.0;
                tent.haul(high, -0.11 * much * dt);
                tent.haul(1 - high, -0.035 * much * dt);
                if !tent.sliding {
                    out.push(Event::Slide { team });
                }
            }
            tent.sliding = sliding;
            if let Some(s) = STAKES.get(tent.stakes) && tent.rope[0].min(tent.rope[1]) >= *s {
                tent.stakes += 1;
                out.push(Event::Stake { team, k: tent.stakes });
            }
            if tent.done.is_none() && tent.rope[0].min(tent.rope[1]) >= 0.999 {
                tent.done = Some(self.t);
                out.push(Event::Up { team });
            }
        }
        if self.tents.iter().any(|t| t.done.is_some()) || self.t >= LIMIT {
            self.ended = Some(self.t);
        }
        out
    }

    /// Quién gana, o nadie si llegan a la vez.
    pub fn winner(&self) -> Option<usize> {
        let [a, b] = &self.tents;
        match (a.done, b.done) {
            (Some(_), None) => Some(0),
            (None, Some(_)) => Some(1),
            (Some(_), Some(_)) => None,
            _ => ((a.height() - b.height()).abs() > 0.004).then_some((b.height() > a.height()) as usize),
        }
    }
}

// ---------------------------------------------------------------- CPU

/// La cabeza de una CPU: cuándo piensa tirar en el próximo golpe y cuándo aguantar.
#[derive(Clone, Debug)]
pub struct Brain {
    beat: i32,
    at: [f32; 2],
    go: [bool; 2],
    /// Racha para la que ya ha echado cuentas, y desde y hasta cuándo aguanta.
    gust: f32,
    dig: f32,
    free: f32,
}

impl Default for Brain {
    fn default() -> Self {
        Self { beat: -1, at: [0.0; 2], go: [false; 2], gust: -1.0, dig: f32::MAX, free: 0.0 }
    }
}

impl Brain {
    /// Cuerdas de las que tira ahora mismo y si está aguantando.
    pub fn think(&mut self, show: &Show, i: usize, level: Difficulty, luck: &mut impl FnMut() -> f32) -> (Vec<usize>, bool) {
        let (t, post) = (show.t, show.posts[i]);
        if let Some(g) = show.gust() && t >= g.warn && self.gust != g.warn {
            self.gust = g.warn;
            // Quien sabe apura el último tirón; quien no, se asusta pronto o llega tarde.
            self.dig = g.hit - DIG + gauss(by_level(level, [0.05, -0.04, -0.12]), by_level(level, [0.27, 0.21, 0.13]));
            self.free = g.end + by_level(level, [0.45, 0.25, 0.1]) + 0.2 * luck();
        }
        let holding = t >= self.dig && t < self.free;
        let next = (t / PERIOD + 0.45).floor() as i32;
        if next != self.beat {
            self.beat = next;
            let late = gauss(LAG, by_level(level, [0.1, 0.08, 0.055]));
            let fooled = by_level(level, [0.10, 0.08, 0.03]);
            let hush = show.hush(next);
            let skip = by_level(level, [0.07, 0.05, 0.02]);
            for s in 0..2 {
                self.at[s] = next as f32 * PERIOD + late + gauss(0.0, by_level(level, [0.05, 0.03, 0.015]));
                self.go[s] = post.share[s] > 0.0 && if hush { luck() < fooled } else { luck() > skip };
            }
        }
        let mut out = vec![];
        for s in 0..2 {
            if self.go[s] && t >= self.at[s] && !holding {
                self.go[s] = false;
                // ¿Se da cuenta de que su lado va alto?
                let sees = luck() < by_level(level, [0.72, 0.85, 0.95]);
                if !(sees && show.must_wait(i, s)) {
                    out.push(s);
                }
            }
        }
        (out, holding)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 1.0 / 60.0;

    fn calm(n: &[usize]) -> Show {
        Show::new(posts(n), vec![])
    }

    /// Cómo juega cada equipo en las simulaciones.
    #[derive(Clone, Copy)]
    enum Style {
        Cpu(Difficulty),
        /// Pulsa sin mirar, tantas veces por segundo, y nunca aguanta.
        Mash(f32),
        /// Un metrónomo, sin mirar nada: cada cuánto, con qué desfase (o uno al azar por
        /// jugador) y qué parte del tiempo deja el dedo puesto.
        Steady(f32, Option<f32>, f32),
        /// Juega como la CPU media, pero se deja ganar hasta el segundo que se diga.
        Sandbag(f32),
        /// Tira igual de bien que la CPU media, pero se agarra en cuanto avisa el viento.
        Timid,
        /// Tampoco aguanta nunca.
        Reckless,
        /// Ni espera cuando su lado va alto.
        Blind,
        /// Una persona: todo el equipo, o solo su primer puesto y los demás, CPU del nivel rival.
        Person(Person),
        Among(Person),
    }

    /// Unas manos de verdad, sin la precisión de la CPU.
    #[derive(Clone, Copy)]
    struct Person {
        /// Retraso medio del toque y lo que baila.
        late: f32,
        wobble: f32,
        /// Golpes que se le pasan, y callados en los que pica.
        skip: f32,
        fooled: f32,
        /// Lo que tarda en agarrarse desde que rompe la racha, y lo que baila; a veces se
        /// agarra ya con el aviso, y a veces ni se acuerda.
        react: (f32, f32),
        early: f32,
        forget: f32,
        /// Lo que tarda en soltar al amainar.
        ease: f32,
    }

    /// Un adulto normal y otro con buena mano.
    const ADULT: Person = Person { late: 0.05, wobble: 0.06, skip: 0.04, fooled: 0.08, react: (0.35, 0.15), early: 0.4, forget: 0.02, ease: 0.35 };
    const ABLE: Person = Person { late: 0.04, wobble: 0.045, skip: 0.02, fooled: 0.04, react: (0.25, 0.08), early: 0.3, forget: 0.0, ease: 0.25 };
    /// De 9 a 10 años y de 6 a 7.
    const TEN: Person = Person { late: 0.06, wobble: 0.085, skip: 0.065, fooled: 0.2, react: (0.45, 0.2), early: 0.4, forget: 0.05, ease: 0.5 };
    const SIX: Person = Person { late: 0.08, wobble: 0.12, skip: 0.12, fooled: 0.45, react: (0.8, 0.3), early: 0.4, forget: 0.15, ease: 0.8 };

    /// Lo que lleva entre manos: próximo tirón y desde y hasta cuándo se agarra.
    #[derive(Clone, Copy, Default)]
    struct Mind {
        beat: i32,
        at: f32,
        go: bool,
        gust: f32,
        on: f32,
        off: f32,
        held: bool,
    }

    impl Mind {
        fn think(&mut self, p: &Person, show: &Show, i: usize, luck: &mut impl FnMut() -> f32) -> (Vec<usize>, bool) {
            let t = show.t;
            if let Some(g) = show.gust() && t >= g.warn && self.gust != g.warn {
                self.gust = g.warn;
                self.on = if luck() < p.forget {
                    f32::MAX
                } else if luck() < p.early {
                    g.warn + 0.5 + 0.6 * luck()
                } else {
                    g.hit + gauss(p.react.0, p.react.1).max(0.15)
                };
                self.off = g.end + p.ease * (0.6 + 0.8 * luck());
            }
            let hold = t >= self.on && t < self.off;
            // Al poner el dedo para agarrarse también se da un tirón.
            let mut go = hold && !self.held;
            self.held = hold;
            let next = (t / PERIOD + 0.45).floor() as i32;
            if next != self.beat {
                self.beat = next;
                self.at = next as f32 * PERIOD + gauss(p.late, p.wobble);
                self.go = if show.hush(next) { luck() < p.fooled } else { luck() > p.skip };
            }
            if self.go && t >= self.at && !hold {
                self.go = false;
                go = true;
            }
            (if go { show.ropes(i) } else { vec![] }, hold)
        }
    }

    struct Tally {
        winner: Option<usize>,
        time: f32,
        /// El que iba por detrás a mitad de partida.
        behind: Option<usize>,
        up: bool,
        high: f32,
    }

    /// Con `aid`, la ayuda que lleva quien no juega como la CPU.
    fn play(team_of: &[usize], styles: [Style; 2], aid: f32) -> Tally {
        let mut luck = rand::random::<f32>;
        let mut show = Show::new(posts(team_of), forecast(&mut luck)).with_rests(rests(&mut luck));
        let n = team_of.len();
        let mut brains = vec![Brain::default(); n];
        let mut minds = vec![Mind::default(); n];
        let mates = styles.iter().find_map(|s| if let Style::Cpu(l) = s { Some(*l) } else { None }).unwrap_or(Difficulty::Easy);
        let first = |i: usize| !team_of[..i].contains(&team_of[i]);
        for i in 0..n {
            let mate = matches!(styles[team_of[i]], Style::Among(_)) && !first(i);
            show.hands[i].aid = if mate || matches!(styles[team_of[i]], Style::Cpu(_)) { 0.0 } else { aid };
        }
        let mut next = vec![0.0f32; n];
        let mut half = None;
        let phases: Vec<f32> = (0..n).map(|_| luck()).collect();
        while show.ended.is_none() {
            let mut hold = vec![false; n];
            for i in 0..n {
                let (tugs, h) = match styles[team_of[i]] {
                    Style::Cpu(l) => brains[i].think(&show, i, l, &mut luck),
                    Style::Among(_) if !first(i) => brains[i].think(&show, i, mates, &mut luck),
                    Style::Person(p) | Style::Among(p) => minds[i].think(&p, &show, i, &mut luck),
                    Style::Timid => {
                        let (tugs, h) = brains[i].think(&show, i, Difficulty::Medium, &mut luck);
                        let early = matches!(show.air(), Air::Warn(_));
                        (if early { vec![] } else { tugs }, h || early)
                    }
                    Style::Reckless => {
                        let (tugs, _) = brains[i].think(&show, i, Difficulty::Medium, &mut luck);
                        (tugs, false)
                    }
                    Style::Blind => {
                        // La misma CPU, convencida de que su mástil siempre está derecho.
                        let mut blind = show.clone();
                        blind.tents.iter_mut().for_each(|t| t.rope = [t.height(); 2]);
                        brains[i].think(&blind, i, Difficulty::Medium, &mut luck)
                    }
                    Style::Mash(rate) => {
                        let go = show.t >= next[i];
                        if go {
                            next[i] = show.t + (0.6 + 0.8 * luck()) / rate;
                        }
                        (if go { show.ropes(i) } else { vec![] }, false)
                    }
                    Style::Steady(every, phase, duty) => {
                        let c = (show.t + every - phase.unwrap_or(phases[i] * every)) % every;
                        (if c < DT { show.ropes(i) } else { vec![] }, c < every * duty)
                    }
                    Style::Sandbag(until) => {
                        let (tugs, h) = brains[i].think(&show, i, Difficulty::Medium, &mut luck);
                        (if show.t < until { vec![] } else { tugs }, h)
                    }
                };
                hold[i] = h;
                for s in tugs {
                    show.tug(i, s);
                }
            }
            show.step(DT, &hold);
            let h = [0, 1].map(|k| show.tents[k].height());
            if half.is_none() && h[0].max(h[1]) > 0.5 {
                half = Some(if (h[0] - h[1]).abs() > 0.03 { Some((h[0] > h[1]) as usize) } else { None });
            }
        }
        Tally { winner: show.winner(), time: show.t, behind: half.flatten(), up: show.tents.iter().any(|t| t.done.is_some()), high: show.tents[0].height() }
    }

    fn split(n: usize) -> Vec<usize> {
        (0..n).map(|i| i % 2).collect()
    }

    /// (gana el rojo, duración media, la peor, remontadas, acaban con bandera, altura del rojo)
    fn season(team_of: &[usize], styles: [Style; 2], aid: f32, games: usize) -> [f32; 6] {
        let all: Vec<Tally> = (0..games).map(|_| play(team_of, styles, aid)).collect();
        let n = games as f32;
        let red = all.iter().map(|g| g.winner.map_or(0.5, |w| (w == 0) as u8 as f32)).sum::<f32>() / n;
        let worst = all.iter().map(|g| g.time).fold(0.0, f32::max);
        let led = all.iter().filter(|g| g.behind.is_some()).count().max(1) as f32;
        let back = all.iter().filter(|g| g.behind.is_some() && g.behind == g.winner).count() as f32 / led;
        [red, all.iter().map(|g| g.time).sum::<f32>() / n, worst, back, all.iter().filter(|g| g.up).count() as f32 / n, all.iter().map(|g| g.high).sum::<f32>() / n]
    }

    #[test]
    fn matches_are_fair_short_and_reward_skill() {
        use Difficulty::*;
        let mut wrong = vec![];
        for level in [Easy, Medium, Hard] {
            for n in [2usize, 3, 4, 5, 8] {
                let [red, mean, worst, back, up, _] = season(&split(n), [Style::Cpu(level); 2], 0.0, 600);
                println!("{level:?} con {n}: rojo {red:.2}, {mean:.1} s de media y {worst:.1} s como mucho, remontadas {back:.2}, en pie {up:.2}");
                if !(0.38..=0.62).contains(&red) || worst > LIMIT + 0.1 || mean < 18.0 || up < 0.9 {
                    wrong.push(format!("{level:?} con {n}: {red}, bandera {up}"));
                }
            }
        }
        for n in [2usize, 3, 5, 8] {
            let better = [(Medium, Easy), (Hard, Medium), (Hard, Easy)].map(|(a, b)| season(&split(n), [Style::Cpu(a), Style::Cpu(b)], 0.0, 300)[0]);
            println!("con {n}: medio a fácil {:.2}, difícil a medio {:.2}, difícil a fácil {:.2}", better[0], better[1], better[2]);
            if better[0] < 0.7 || better[1] < 0.7 || better[2] < 0.9 {
                wrong.push(format!("{n}: {better:?}"));
            }
            for style in [Style::Mash(1.3), Style::Mash(2.5), Style::Mash(6.0)] {
                let luck = season(&split(n), [style, Style::Cpu(Easy)], AID[0], 200)[0];
                println!("   al tuntún {luck:.2}");
                if luck > 0.12 {
                    wrong.push(format!("al tuntún no se gana: {luck}"));
                }
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    #[test]
    fn clumsy_hands_have_a_chance_against_the_easy_cpu() {
        let easy = Style::Cpu(Difficulty::Easy);
        let mut wrong = vec![];
        for n in [2usize, 4, 8] {
            for alone in [true, false] {
                let [ten, six] = [TEN, SIX].map(|p| season(&split(n), [if alone { Style::Among(p) } else { Style::Person(p) }, easy], AID[0], if n == 2 { 4000 } else { 1500 }));
                println!("con {n}, {}: de 9 a 10 años gana {:.2}, bandera {:.2}, {:.0} s, al {:.2}; de 6 a 7, {:.2}, bandera {:.2}, {:.0} s, al {:.2}", if alone { "uno" } else { "todo el equipo" }, ten[0], ten[4], ten[1], ten[5], six[0], six[4], six[1], six[5]);
                // Un equipo entero de peques lo tiene más difícil, pero nunca se queda en el suelo.
                let ok = ten[4] >= 0.9 && (n > 2 || (0.4..=0.6).contains(&ten[0])) && six[5] > 0.5 && (!alone || six[0] >= 0.15 && six[4] >= 0.9);
                if !ok {
                    wrong.push(format!("con {n}, {alone}: {ten:?} {six:?}"));
                }
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    #[test]
    fn people_can_beat_the_medium_and_hard_cpu() {
        use Difficulty::*;
        let mut wrong = vec![];
        for (level, aid, hands) in [(Medium, AID[1], [("adulto", ADULT, 0.40..=0.55), ("de 9 a 10 años", TEN, 0.18..=0.35)]), (Hard, AID[2], [("adulto hábil", ABLE, 0.25..=0.45), ("adulto", ADULT, 0.0..=0.45)])] {
            for (name, p, band) in hands {
                for n in [2usize, 4, 8] {
                    let win = season(&split(n), [Style::Among(p), Style::Cpu(level)], aid, if n == 4 { 4000 } else { 1000 })[0];
                    println!("{level:?} con {n}: {name} gana {win:.2}");
                    if n == 4 && !band.contains(&win) {
                        wrong.push(format!("{level:?} con {n}: {name} {win}"));
                    }
                }
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    #[test]
    fn minding_the_wind_pays_off() {
        let mut wrong = vec![];
        for (level, aid) in [("fácil", AID[0]), ("media", AID[1]), ("difícil", AID[2])] {
            for (name, p) in [("adulto", ADULT), ("de 9 a 10 años", TEN)] {
                let never = Style::Person(Person { forget: 1.0, ..p });
                let late = Style::Person(Person { forget: 0.0, early: 0.0, ..p });
                let early = Style::Person(Person { forget: 0.0, early: 1.0, ..p });
                for n in [2usize, 4] {
                    let [usual, soon, apart] = [([Style::Person(p), never], 4000), ([early, never], 4000), ([early, late], 500)].map(|(s, games)| season(&split(n), s, aid, games)[0]);
                    println!("ayuda {level} con {n}, {name}: agarrarse gana {usual:.2} a no hacerlo; con el aviso, {soon:.2}, y {apart:.2} a quien apura");
                    if usual < 0.52 || soon < 0.45 {
                        wrong.push(format!("{level} con {n}, {name}: {usual} {soon}"));
                    }
                }
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    #[test]
    fn two_little_ones_also_get_their_flag() {
        for (level, aid) in [("fácil", AID[0]), ("media", AID[1])] {
            for n in [2usize, 4] {
                let [red, mean, _, _, up, _] = season(&split(n), [Style::Person(SIX); 2], aid, 1000);
                println!("ayuda {level} con {n}, de 6 a 7 años entre sí: rojo {red:.2}, bandera {up:.2}, {mean:.0} s");
                assert!(up >= 0.7 && (0.38..=0.62).contains(&red), "{up} {red}");
            }
        }
    }

    #[test]
    fn whoever_flies_takes_a_moment_to_get_up() {
        let mut s = Show::new(posts(&[0, 1]), vec![Gust { warn: 0.2, hit: 0.5, end: 2.0, from: 1.0 }]);
        while s.t < 2.0 * PERIOD * 1.5 {
            s.step(DT, &[false, true]);
        }
        // Acaba de amainar: uno en el suelo y el otro ya puede tirar.
        assert!(s.fallen(0) && !s.fallen(1) && s.tug(0, 0).is_empty());
        s.step(4.0 * PERIOD + LAG - s.t, &[false; 2]);
        assert!(!s.fallen(0) && matches!(s.tug(0, 0)[..], [Event::Tug { .. }]));
    }

    #[test]
    fn a_blind_metronome_does_not_win() {
        let mut wrong = vec![];
        for n in [2usize, 3, 5, 8] {
            for every in [0.25, 0.375, 0.5, 0.6, PERIOD, 1.0, 2.0 * PERIOD] {
                for phase in [None, Some(LAG), Some(0.1)] {
                    for duty in [0.0, 0.3, 0.45, 0.6, 0.9] {
                        let luck = season(&split(n), [Style::Steady(every, phase, duty), Style::Cpu(Difficulty::Easy)], AID[0], if every == PERIOD { 400 } else { 40 })[0];
                        if luck > 0.05 {
                            println!("con {n}, cada {every} s, desfase {phase:?}, dedo {duty}: {luck:.2}");
                        }
                        if luck >= 0.4 {
                            wrong.push(format!("con {n}, cada {every} s, desfase {phase:?}, dedo {duty}: {luck}"));
                        }
                    }
                }
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    #[test]
    fn losing_on_purpose_does_not_pay() {
        // Con ayuda y sin ella, quien se deja ganar al principio sale perdiendo.
        for aid in [0.0, AID[1]] {
            for n in [2usize, 3, 5, 8] {
                let late = [0.0, 3.0, 6.0, 10.0].map(|t| season(&split(n), [Style::Sandbag(t), Style::Cpu(Difficulty::Medium)], aid, 500)[0]);
                println!("con {n} y ayuda {aid}: quien espera 0, 3, 6 y 10 s {late:.2?}");
                assert!(late[1] < late[0] && late[2] < late[0] - 0.08 && late[3] < late[0] - 0.12, "{late:?}");
            }
        }
    }

    #[test]
    fn nerve_is_worth_it() {
        let medium = Style::Cpu(Difficulty::Medium);
        for n in [2usize, 4, 8] {
            let [timid, reckless, blind] = [Style::Timid, Style::Reckless, Style::Blind].map(|s| season(&split(n), [s, medium], 0.0, 400)[0]);
            println!("con {n}: quien se agarra pronto {timid:.2}, quien no aguanta {reckless:.2}, quien no mira el mástil {blind:.2}");
            assert!(timid < 0.4 && reckless < 0.4, "{timid} {reckless}");
            // Tirar del lado alto no sirve, pero tampoco castiga ni da ventaja.
            assert!(blind < 0.6, "{blind}");
        }
    }

    #[test]
    fn help_forgives_but_never_pulls() {
        let tug = |aid: f32, off: f32, hush: bool| {
            let mut s = calm(&[0, 1]).with_rests(vec![false, hush]);
            s.hands[0].aid = aid;
            s.tents[0].rope = [0.2; 2];
            s.tents[1].rope = [0.3; 2];
            s.step(PERIOD + LAG + off, &[false; 2]);
            s.tug(0, 0);
            s.tents[0].rope[0] - 0.2
        };
        assert_eq!(tug(1.0, 0.0, false), tug(0.0, 0.0, false));
        assert!(tug(1.0, FAIR + 0.02, false) > 0.0 && tug(0.0, FAIR + 0.02, false) < 0.0);
        assert!(tug(1.0, 0.0, true) < 0.0 && tug(1.0, 0.0, true) > tug(0.0, 0.0, true));
        // Del lado alto no se sube, pero tampoco se pierde nada.
        let mut s = calm(&[0, 1]);
        s.tents[0].rope = [0.2, 0.26];
        s.step(PERIOD + LAG, &[false; 2]);
        let from = s.tents[0].rope;
        assert_eq!(s.tug(0, 1), [Event::Skew { who: 0, side: 1 }]);
        assert_eq!(s.tents[0].rope, from);
    }

    #[test]
    fn pulling_when_the_drum_is_silent_costs_rope() {
        let mut s = calm(&[0, 1]).with_rests(vec![false, false, true, false]);
        s.tents[0].rope = [0.2; 2];
        s.step(2.0 * PERIOD + LAG, &[false; 2]);
        assert_eq!(s.tug(0, 0), [Event::Fooled { who: 0 }]);
        assert!(s.tents[0].rope[0] < 0.2 - STEP);
        // Y quien no ha soltado del todo la cuerda, apenas tira.
        let pull = |hold: bool| {
            let mut s = calm(&[0, 1]);
            s.step(PERIOD - 0.4, &[hold; 2]);
            s.step(0.3, &[hold; 2]);
            s.step(0.1 + LAG, &[false; 2]);
            s.tug(0, 0);
            s.tents[0].rope[0]
        };
        assert!(pull(true) < 0.4 * pull(false));
        // Los primeros golpes suenan siempre, y nunca se calla dos seguidos.
        for _ in 0..50 {
            let all = rests(rand::random::<f32>);
            assert!(all[..6].iter().all(|r| !r) && all.windows(2).all(|w| !(w[0] && w[1])));
            assert!(all.iter().filter(|r| **r).count() > 8);
        }
    }

    #[test]
    fn both_ropes_together_climb_faster_than_one_by_one() {
        let climb = |alternate: bool| {
            let mut s = calm(&[0, 0, 1]);
            for k in 0..12 {
                s.step(k as f32 * PERIOD + LAG - s.t, &[false; 3]);
                for side in 0..2 {
                    if !alternate || k % 2 == side {
                        s.tug(side, side);
                    }
                }
            }
            s.tents[0].height()
        };
        assert!(climb(false) > 2.2 * climb(true), "{} {}", climb(false), climb(true));
    }

    #[test]
    fn a_crooked_mast_makes_the_canvas_slide() {
        let mut s = calm(&[0, 0, 1]);
        s.tents[0].rope = [0.3, 0.5];
        assert!(s.must_wait(1, 1) && !s.must_wait(0, 0));
        assert_eq!(s.step(DT, &[false; 3]), [Event::Slide { team: 0 }]);
        let from = s.tents[0].clone();
        for _ in 0..60 {
            s.step(DT, &[false; 3]);
        }
        assert!(s.tents[0].rope[0] < from.rope[0] && s.tents[0].rope[1] < from.rope[1] && s.tents[0].tilt() < from.tilt());
        // Con las estacas clavadas, lo ganado ya no se pierde.
        s.tents[0].rope = [0.36, 0.36];
        s.step(DT, &[false; 3]);
        assert_eq!(s.tents[0].stakes, 1);
        s.tents[0].rope = [0.36, 0.7];
        for _ in 0..600 {
            s.step(DT, &[false; 3]);
        }
        assert!(s.tents[0].rope[0] >= STAKES[0]);
    }

    #[test]
    fn whoever_does_not_brace_flies_away() {
        let gust = Gust { warn: 0.5, hit: 1.0, end: 3.0, from: -1.0 };
        let blow = |hold: bool| {
            let mut s = Show::new(posts(&[0, 0, 1]), vec![gust]);
            s.tents[0].rope = [0.3; 2];
            let mut kites = 0;
            while s.t < 3.0 {
                kites += s.step(DT, &[hold, hold, true]).iter().filter(|e| matches!(e, Event::Kite { .. })).count();
            }
            (s.tents[0].height(), kites)
        };
        let ((firm, none), (loose, two)) = (blow(true), blow(false));
        assert!(none == 0 && two == 2 && firm > 0.24 && loose < 0.15, "{firm} {loose}");
        // Hinchada por el aviso, la lona sube más con cada tirón; en plena racha, nada.
        let lift = |t: f32| {
            let mut s = Show::new(posts(&[0, 1]), vec![Gust { warn: 1.4, hit: 2.9, end: 4.0, from: 1.0 }]);
            s.step(t + LAG, &[false; 2]);
            s.tug(0, 0);
            s.tents[0].rope[0]
        };
        assert!(lift(PERIOD * 2.0) > 1.4 * lift(PERIOD) && lift(PERIOD * 4.0) == 0.0);
    }

    #[test]
    fn hammering_the_button_tangles_the_rope() {
        let mut s = calm(&[0, 1]);
        let mut good = 0;
        for k in 0..600 {
            s.step(DT, &[false; 2]);
            if k % 9 == 0 {
                good += s.tug(0, 0).iter().filter(|e| matches!(e, Event::Tug { .. })).count();
            }
        }
        assert!(good <= 1, "{good}");
        // Tampoco vale tirar mientras se aguanta.
        let mut s = calm(&[0, 1]);
        s.step(PERIOD - 0.5, &[true; 2]);
        s.step(0.5 + LAG, &[true; 2]);
        assert!(s.tug(0, 0).is_empty());
    }

    #[test]
    fn every_rope_is_pulled_with_the_same_strength() {
        for n in 2..=8 {
            let all = posts(&split(n));
            for team in 0..2 {
                for side in 0..2 {
                    let sum: f32 = all.iter().filter(|p| p.team == team).map(|p| p.share[side]).sum();
                    assert!((sum - 1.0).abs() < 1e-5);
                }
            }
        }
    }
}
