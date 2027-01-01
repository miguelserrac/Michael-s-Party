//! El gigante dormilón: ronca como un trueno y duerme encima de un dineral. El grupo corre por
//! su cuerpo, que respira y se mueve de verdad, recogiendo oro para el saco; quien va solo es
//! el gigante y suelta sacudidas en sueños, siempre con aviso.

use std::f32::consts::{PI, TAU};

use super::decor::*;
use super::shared::*;
use super::table::*;
use super::*;
use crate::avatar::spec::{HAIR_COLORS, SKINS};
use crate::avatar::{Anim, AvatarAnim, AvatarSpec};
use crate::booth::dressed;
use crate::network::{Pad, Power};
use crate::props;
use crate::textures::Tex;

pub const LOOK: Look = Look::INDOOR;

// ---------------------------------------------------------------- Medidas

/// Lo que tarda en despertarse.
const LIMIT: f32 = 50.0;
/// Los últimos segundos, con el sueño ya ligero.
const LATE: f32 = 15.0;
/// Alto del jergón.
const BED: f32 = 0.28;
/// El saco del grupo y desde qué distancia se vacían los bolsillos.
const SACK: Vec2 = Vec2::new(1.3, 3.95);
const BANK: f32 = 1.3;
const RUN: f32 = 3.4;
/// Monedas que caben en brazos.
const CARRY: u32 = 6;
/// Por donde se puede correr.
const LOW: Vec2 = Vec2::new(-4.9, -1.75);
const HIGH: Vec2 = Vec2::new(7.1, 4.6);
/// La cabeza con su almohada, y los pies: por ahí no se pasa.
const HEAD: Vec3 = Vec3::new(-5.75, BED + 1.6, 0.0);
const HEAD_WIDE: f32 = 1.75;
const FEET: f32 = 6.5;

const BELLY: Vec3 = Vec3::new(-0.7, 0.35, 0.0);
const BELLY_R: Vec3 = Vec3::new(2.55, 2.3, 2.15);
const HIP: Vec3 = Vec3::new(1.35, BED + 0.86, 0.98);
const THIGH: f32 = 2.45;
const SHIN: f32 = 2.3;
const LEG_R: [f32; 4] = [0.92, 0.74, 0.7, 0.46];
/// Ángulos del muslo y de la espinilla en reposo.
const LEG_REST: [f32; 2] = [-0.045, -0.115];

const SHOULDER: Vec3 = Vec3::new(-3.55, BED + 0.95, 2.05);
const HAND: Vec3 = Vec3::new(-0.15, BED + 0.4, 2.95);
const UPPER: f32 = 2.4;
const FORE: f32 = 2.3;

/// Perfil del tronco: dónde, qué alto y qué medio ancho.
const TRUNK: [[f32; 3]; 8] = [
    [-5.2, 0.5, 1.0], [-4.4, 1.3, 1.75], [-3.4, 1.75, 2.12], [-2.2, 1.72, 2.1], [-0.8, 1.5, 2.0], [0.6, 1.5, 1.98], [1.7, 1.25, 1.55], [2.5, 0.3, 0.8],
];

fn smooth(k: f32) -> f32 {
    let k = k.clamp(0.0, 1.0);
    k * k * (3.0 - 2.0 * k)
}

/// Alto y medio ancho del tronco en `x`, en una curva sin picos.
fn trunk(x: f32) -> Option<(f32, f32)> {
    let last = TRUNK.len() - 1;
    if !(TRUNK[0][0]..=TRUNK[last][0]).contains(&x) {
        return None;
    }
    let k = (0..last).rev().find(|k| TRUNK[*k][0] <= x)?;
    let (a, b) = (TRUNK[k], TRUNK[k + 1]);
    let t = (x - a[0]) / (b[0] - a[0]);
    let curve = |j: usize| {
        // Hermite con la pendiente de los vecinos.
        let slope = |i: usize| {
            let (p, q) = (TRUNK[i.saturating_sub(1)], TRUNK[(i + 1).min(last)]);
            (q[j] - p[j]) / (q[0] - p[0])
        };
        let (w, t2, t3) = (b[0] - a[0], t * t, t * t * t);
        (2.0 * t3 - 3.0 * t2 + 1.0) * a[j] + (t3 - 2.0 * t2 + t) * w * slope(k) + (3.0 * t2 - 2.0 * t3) * b[j] + (t3 - t2) * w * slope(k + 1)
    };
    Some((curve(1), curve(2)))
}

/// Lomo de una sección: plano arriba y redondo en los costados.
fn loaf(q: f32) -> f32 {
    (1.0 - q.abs().powf(2.4)).max(0.0).powf(1.0 / 2.4)
}

/// El codo de un brazo de dos huesos que va de `s` a `h`, doblado hacia `pole`.
fn elbow(s: Vec3, h: Vec3, pole: Vec3) -> (Vec3, Vec3) {
    let far = (h - s).length().clamp(0.4, UPPER + FORE - 0.03);
    let dir = (h - s).normalize_or(Vec3::X);
    let a = (UPPER * UPPER - FORE * FORE + far * far) / (2.0 * far);
    let out = (UPPER * UPPER - a * a).max(0.0).sqrt();
    let side = (pole - dir * pole.dot(dir)).normalize_or(Vec3::Y);
    (s + dir * a + side * out, s + dir * far)
}

/// Cómo está el cuerpo en un instante. De aquí salen tanto lo que se ve como el suelo que se pisa.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Pose {
    /// Lo hinchada que está la barriga y lo que sube el pecho.
    belly: f32,
    chest: f32,
    /// Muslo y espinilla de cada pierna, en radianes sobre la horizontal: la de delante y la de detrás.
    legs: [[f32; 2]; 2],
    /// El brazo de delante descansa en el jergón y se puede trepar por él.
    arm: bool,
}

const REST: Pose = Pose { belly: 1.0, chest: 1.0, legs: [LEG_REST; 2], arm: true };

impl Pose {
    /// Cadera, rodilla y tobillo.
    fn leg(&self, k: usize) -> [Vec3; 3] {
        let hip = Vec3::new(HIP.x, HIP.y, if k == 0 { HIP.z } else { -HIP.z });
        let [a, b] = self.legs[k];
        let knee = hip + Vec3::new(a.cos(), a.sin(), 0.0) * THIGH;
        [hip, knee, knee + Vec3::new(b.cos(), b.sin(), 0.0) * SHIN]
    }

    /// Altura del suelo que se pisa en un punto: el gigante, el jergón o las losas.
    fn height(&self, p: Vec2) -> f32 {
        // El jergón acaba en un borde redondeado.
        let edge = (3.35 - p.y).min(p.x + 8.0).min(7.6 - p.x);
        let mut y = BED * smooth(edge / 0.3);
        let mut add = |h: f32| {
            // Lo que no pasa por aquí no levanta el suelo.
            if h <= 0.0 {
                return;
            }
            let blend = (0.3 - (y - h).abs()).max(0.0) / 0.3;
            y = y.max(h) + blend * blend * 0.075;
        };
        if let Some((top, wide)) = trunk(p.x) && p.y.abs() < wide {
            add(BED + top * loaf(p.y / wide) * self.chest);
        }
        let r = (Vec2::new(p.x - BELLY.x, p.y) / Vec2::new(BELLY_R.x, BELLY_R.z)).length_squared();
        if r < 1.0 {
            add(BED + (BELLY.y + BELLY_R.y * (1.0 - r).sqrt()) * self.belly);
        }
        for k in 0..2 {
            let j = self.leg(k);
            for (s, r) in [[0, 1], [2, 3]].into_iter().enumerate() {
                add(limb(p, j[s], j[s + 1], [LEG_R[r[0]], LEG_R[r[1]]]));
            }
        }
        if self.arm {
            let (e, h) = elbow(SHOULDER, HAND, Vec3::new(0.0, 0.5, 1.0));
            add(limb(p, SHOULDER, e, [0.6, 0.5]));
            add(limb(p, e, h, [0.46, 0.36]));
        }
        y
    }

    /// Hacia dónde mira la piel en ese punto.
    fn normal(&self, p: Vec2) -> Vec3 {
        const D: f32 = 0.16;
        let h = |x: f32, z: f32| self.height(p + Vec2::new(x, z));
        Vec3::new(h(-D, 0.0) - h(D, 0.0), 2.0 * D, h(0.0, -D) - h(0.0, D)).normalize()
    }
}

/// Lo alto que queda el lomo de un brazo o una pierna justo encima (o debajo) de `p`.
fn limb(p: Vec2, a: Vec3, b: Vec3, r: [f32; 2]) -> f32 {
    let (a2, b2) = (Vec2::new(a.x, a.z), Vec2::new(b.x, b.z));
    let d = b2 - a2;
    let k = ((p - a2).dot(d) / d.length_squared().max(1e-4)).clamp(0.0, 1.0);
    let wide = r[0] + (r[1] - r[0]) * k;
    let off = p.distance(a2 + d * k) / wide;
    if off < 1.0 { a.y + (b.y - a.y) * k + wide * (1.0 - off * off).sqrt() } else { 0.0 }
}

/// Si cae en la cabeza o en los pies, lo aparta.
fn keep_off(p: Vec2) -> Vec2 {
    let mut p = p.clamp(LOW, HIGH);
    for (c, r) in [(Vec2::new(HEAD.x, HEAD.z), HEAD_WIDE), (Vec2::new(FEET, HIP.z), 0.78), (Vec2::new(FEET, -HIP.z), 0.78)] {
        let d = p - c;
        if d.length() < r {
            p = c + d.normalize_or(Vec2::Y) * r;
        }
    }
    p.clamp(LOW, HIGH)
}

// ---------------------------------------------------------------- Sacudidas

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Fit {
    Snore,
    Slap,
    Belly,
    Kick,
}

const FITS: [Fit; 4] = [Fit::Snore, Fit::Slap, Fit::Belly, Fit::Kick];

impl Fit {
    fn name(self) -> &'static str {
        ["Ronquido", "Manotazo", "Barrigazo", "Patada"][self as usize]
    }

    /// Segundos de aviso: siempre se ve venir.
    fn warn(self) -> f32 {
        [1.0, 0.82, 0.92, 0.75][self as usize]
    }

    /// Cuánto dura el golpe en sí.
    fn bite(self) -> f32 {
        [0.8, 0.14, 0.22, 0.3][self as usize]
    }

    /// Lo que tarda en poder repetirla, contando desde que se pide.
    fn rest(self) -> f32 {
        [5.4, 3.8, 5.6, 4.4][self as usize]
    }
}

/// Lo que tarda el cuerpo en volver a su sitio tras una sacudida.
const SETTLE: f32 = 1.1;
/// Encadenar cansa: cada sacudida suma uno de cansancio, que se pasa poco a poco, y a partir
/// de `FRESH` todo tarda más en recargarse. Por eso no vale soltarlas al tuntún.
const TIRING: f32 = 0.9;
const FRESH: f32 = 0.7;
const REFRESH: f32 = 0.4;

#[derive(Clone, Copy, Debug)]
struct Shake {
    fit: Fit,
    /// Centro del manotazo.
    at: Vec2,
    /// Brazo o pierna: 0 el de delante, 1 el de detrás.
    side: usize,
    t: f32,
    id: u32,
}

/// Radio del manotazo.
const SLAP: f32 = 1.4;

impl Shake {
    /// Lo que falta para el golpe, de 0 a 1.
    fn charge(&self) -> f32 {
        (self.t / self.fit.warn()).min(1.0)
    }

    /// Segundos desde el golpe.
    fn after(&self) -> f32 {
        self.t - self.fit.warn()
    }

    fn biting(&self) -> bool {
        (0.0..self.fit.bite()).contains(&self.after())
    }

    fn done(&self) -> bool {
        self.after() > self.fit.bite() + SETTLE
    }

    /// Cuánto se ha metido alguien en la zona de peligro: positivo, dentro.
    fn depth(&self, p: Vec2) -> f32 {
        match self.fit {
            Fit::Slap => SLAP - p.distance(self.at),
            Fit::Belly => (1.0 - ((p - Vec2::new(BELLY.x, 0.0)) / Vec2::new(2.35, 1.95)).length()) * 1.95,
            Fit::Snore => (breath(p.x) - p.y.abs()).min(p.x + 5.0).min(1.4 - p.x),
            Fit::Kick => (0.95 - (p.y - self.lane()).abs()).min(p.x - 1.7).min(6.6 - p.x),
        }
    }

    fn lane(&self) -> f32 {
        if self.side == 0 { HIP.z } else { -HIP.z }
    }

    /// Por dónde se sale antes.
    fn exit(&self, p: Vec2) -> Vec2 {
        match self.fit {
            Fit::Slap => (p - self.at).normalize_or(Vec2::Y),
            Fit::Belly => ((p - Vec2::new(BELLY.x, 0.0)) / Vec2::new(2.35, 1.95) + Vec2::new(0.0, 0.3)).normalize_or(Vec2::Y),
            Fit::Snore => Vec2::new(0.0, if p.y > -0.7 { 1.0 } else { -1.0 }),
            // Por detrás de la pierna del fondo no hay sitio: se pasa a la otra.
            Fit::Kick => Vec2::new(if p.x < 2.4 { -0.8 } else { 0.0 }, if self.side == 1 || p.y > 0.7 { 1.0 } else { -1.0 }).normalize(),
        }
    }

    /// Hasta dónde manda a quien pilla.
    fn toss(&self, p: Vec2, dice: f32) -> (Vec2, f32) {
        let spread = dice * 2.0 - 1.0;
        match self.fit {
            Fit::Slap => (Vec2::new(p.x + (p.x - self.at.x).signum() * (1.2 + dice), 4.0 + 0.4 * spread), 2.0),
            Fit::Belly => (Vec2::new(p.x + 2.4 * spread, 4.0 + 0.5 * dice), 3.3),
            Fit::Snore => (Vec2::new(p.x + 4.2 + 1.4 * dice, 3.9 + 0.5 * spread), 1.9),
            Fit::Kick => (Vec2::new(p.x - 1.0 + 2.6 * spread, 4.1 + 0.4 * spread), 2.8),
        }
    }
}

/// Medio ancho del soplido, que se va abriendo.
fn breath(x: f32) -> f32 {
    0.85 + 0.11 * (x + 5.0).max(0.0)
}

// ---------------------------------------------------------------- Partida

#[derive(Clone, Copy, Debug, Default)]
struct Loot {
    /// 0, el hueco está libre; 1, moneda; 3, copa.
    worth: u32,
    at: Vec2,
    /// De dónde sale volando y lo que falta para poder cogerla.
    from: Vec3,
    air: f32,
    air_for: f32,
}

#[derive(Clone, Copy, Debug)]
struct Flight {
    from: Vec3,
    to: Vec2,
    high: f32,
    t: f32,
}

/// Segundos por los aires.
const FLY: f32 = 1.05;

#[derive(Clone, Debug, Default)]
struct Thief {
    m: Mover,
    y: f32,
    coins: u32,
    cups: u32,
    banked: u32,
    /// Veces que lo han hecho volar.
    tosses: u32,
    fly: Option<Flight>,
    /// Recién aterrizado, un respiro.
    safe: f32,
}

impl Thief {
    fn load(&self) -> u32 {
        self.coins + 3 * self.cups
    }
}

#[derive(Default, Debug)]
struct Events {
    /// El golpe acaba de caer.
    strikes: Vec<Shake>,
    hit: Vec<usize>,
    picked: Vec<(usize, u32)>,
    banked: Vec<(usize, u32)>,
    landed: Vec<usize>,
}

/// La siesta entera, sin escena.
#[derive(Clone, Debug)]
struct Nap {
    solo: usize,
    all: Vec<Thief>,
    loot: Vec<Loot>,
    shakes: Vec<Shake>,
    /// Lo que falta para poder repetir cada sacudida, y de cuánto partía.
    rest: [f32; 4],
    full: [f32; 4],
    sack: u32,
    goal: u32,
    /// Segundos desde la última sacudida.
    idle: f32,
    /// Cansancio de quien hace de gigante.
    tired: f32,
    /// Ya se ha despertado: el brazo está en alto y no hay codo que pisar.
    awake: bool,
    grow: f32,
    count: u32,
    /// Recta final: salen más copas, para que se pueda remontar.
    late: bool,
    seed: u32,
}

const SLOTS: usize = 60;

/// Oro que hay que juntar entre `h`.
fn goal(h: usize) -> u32 {
    [20, 51, 83, 111, 132, 149, 166][h.clamp(1, 7) - 1]
}

impl Nap {
    fn new(n: usize, solo: usize, seed: u32) -> Self {
        let mut k = 0;
        let all = (0..n)
            .map(|i| {
                let mut m = Mover::new(Vec2::new(90.0, 90.0));
                if i == solo {
                    m.out = true;
                } else {
                    // En la fila de delante, a los dos lados del saco.
                    let side = if k % 2 == 0 { 1.0 } else { -1.0 };
                    m.at = Vec2::new(SACK.x + side * (1.45 + 0.95 * (k / 2) as f32), 4.05 + 0.25 * ((k / 2) % 2) as f32);
                    m.face = std::f32::consts::PI;
                    k += 1;
                }
                Thief { m, ..Default::default() }
            })
            .collect();
        let mut nap = Self { solo, all, loot: vec![Loot::default(); SLOTS], shakes: vec![], rest: [1.2, 1.2, 1.2, 1.2], full: [1.2; 4], sack: 0, goal: goal(n - 1), idle: 0.0, tired: 0.0, awake: false, grow: 0.0, count: 0, late: false, seed: seed | 1 };
        while nap.lying() < nap.wealth() {
            nap.sprout(None);
        }
        nap
    }

    fn dice(&mut self) -> f32 {
        self.seed = self.seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (self.seed >> 8) as f32 / (1u32 << 24) as f32
    }

    fn thieves(&self) -> impl Iterator<Item = usize> + '_ {
        (0..self.all.len()).filter(|i| *i != self.solo)
    }

    /// Oro a la vista, contando las copas por tres.
    fn lying(&self) -> u32 {
        self.loot.iter().map(|l| l.worth).sum()
    }

    /// El que tiene siempre encima.
    fn wealth(&self) -> u32 {
        (5.5 + self.all.len() as f32) as u32
    }

    /// Un sitio encima del gigante; con `near`, por los alrededores.
    fn spot(&mut self, near: Option<Vec2>) -> Vec2 {
        let mut best = Vec2::new(-0.7, 0.4);
        for k in 0..30 {
            let (a, b) = (self.dice(), self.dice());
            let p = match near {
                Some(c) => c + Vec2::from_angle(a * std::f32::consts::TAU) * (0.5 + (1.2 + 0.06 * k as f32) * b),
                None => Vec2::new(-3.9 + 9.6 * a, -1.6 + 3.3 * b),
            };
            let on = p.x > -4.0 && p.x < 5.6 && p.y.abs() < 1.75 && (near.is_some() || p.distance(SACK) > 2.9) && REST.height(p) > BED + 0.6;
            let room = self.loot.iter().filter(|l| l.worth > 0).all(|l| l.at.distance(p) > 0.75);
            if on {
                best = p;
                if room {
                    break;
                }
            }
        }
        best
    }

    /// Sale oro nuevo: del bolsillo del camisón o, con `from`, de las manos de alguien.
    fn sprout(&mut self, from: Option<(Vec3, u32)>) {
        let Some(k) = self.loot.iter().position(|l| l.worth == 0) else { return };
        let (worth, start) = match from {
            Some((p, w)) => (w, p),
            None => {
                let cups = self.loot.iter().filter(|l| l.worth == 3).count();
                let rare = cups < 1 + self.all.len() / 4 && self.dice() < if self.late { 0.5 } else { 0.2 };
                (if rare { 3 } else { 1 }, Vec3::new(-2.6, BED + 2.0, 0.9))
            }
        };
        let near = from.map(|f| Vec2::new(f.0.x, f.0.z.clamp(-1.4, 1.5)));
        let at = self.spot(near);
        self.loot[k] = Loot { worth, at, from: start, air: 0.9, air_for: 0.9 };
    }

    /// Dónde cae el manotazo si se pide ahora: donde más pica.
    fn itch(&self, lead: f32) -> (Vec2, usize) {
        let mut best = (Vec2::new(-1.9, 1.0), 0.0f32);
        for i in self.thieves().filter(|i| self.all[*i].fly.is_none() && self.all[*i].safe <= 0.0) {
            let c = (self.all[i].m.at + self.all[i].m.vel * lead).clamp(Vec2::new(-3.6, -1.6), Vec2::new(0.6, 3.3));
            let v: f32 = self.thieves().filter(|j| self.all[*j].fly.is_none()).map(|j| {
                let near = 1.0 - (self.all[j].m.at + self.all[j].m.vel * lead).distance(c) / SLAP;
                near.clamp(0.0, 0.6) * (1.0 + 0.5 * self.all[j].load() as f32)
            }).sum();
            if v > best.1 {
                best = (c, v);
            }
        }
        (best.0, usize::from(best.0.y < 0.2))
    }

    /// La pierna con más gente encima.
    fn busy_leg(&self) -> usize {
        let on = |side: f32| self.thieves().map(|i| self.all[i].m.at).filter(|p| p.x > 1.7 && p.y * side > 0.0 && p.y < 2.0).count();
        usize::from(on(-1.0) > on(1.0))
    }

    /// Pide una sacudida. Si aún se recarga, no pasa nada.
    fn press(&mut self, fit: Fit, lead: f32) -> bool {
        let k = fit as usize;
        if self.rest[k] > 0.0 {
            return false;
        }
        let (at, side) = match fit {
            Fit::Slap => self.itch(lead),
            _ => (Vec2::ZERO, self.busy_leg()),
        };
        self.full[k] = fit.rest() * self.weary();
        self.rest[k] = self.full[k];
        // Entre dos sacudidas hay que coger aire: no se puede soltar todo de golpe.
        for r in &mut self.rest {
            *r = r.max(0.55);
        }
        self.count += 1;
        self.idle = 0.0;
        self.tired += 1.0;
        self.shakes.push(Shake { fit, at, side, t: 0.0, id: self.count });
        true
    }

    /// Cuánto se alarga ahora mismo una recarga por el cansancio.
    fn weary(&self) -> f32 {
        1.06 * (1.0 + TIRING * (self.tired - FRESH).max(0.0))
    }

    /// De 0 a 1: lo recargada que está cada una.
    fn ready(&self, fit: Fit) -> f32 {
        let k = fit as usize;
        1.0 - (self.rest[k] / self.full[k].max(0.7)).clamp(0.0, 1.0)
    }

    /// El cuerpo, respirando y con lo que le hagan las sacudidas.
    fn pose(&self, t: f32) -> Pose {
        let mut p = Pose { belly: 1.0 + 0.03 * (t * 1.75).sin(), chest: 1.0 + 0.025 * (t * 1.75 + 0.7).sin(), arm: !self.awake, ..REST };
        for s in &self.shakes {
            let (c, a) = (s.charge(), s.after());
            let tremble = (s.t * 58.0).sin() * c * c * f32::from(a < 0.0);
            match s.fit {
                // Se hunde, tiembla y sube de golpe.
                Fit::Belly if a < 0.0 => p.belly = 1.0 - 0.3 * smooth(c) + 0.014 * tremble,
                Fit::Belly if a < 0.09 => p.belly = 0.7 + 0.66 * a / 0.09,
                Fit::Belly => p.belly = 1.0 + 0.36 * (-3.6 * (a - 0.09)).exp() * ((a - 0.09) * 13.0).cos(),
                // Encoge la rodilla y suelta la pierna.
                Fit::Kick => {
                    let cocked = [0.27, -0.5];
                    let mix = |k: f32, a: [f32; 2], b: [f32; 2]| [0, 1].map(|j| a[j] + (b[j] - a[j]) * k);
                    p.legs[s.side] = if a < 0.0 {
                        mix(smooth(c * 1.15), LEG_REST, [cocked[0] + 0.012 * tremble, cocked[1]])
                    } else if a < 0.1 {
                        mix(a / 0.1, cocked, [0.44, 0.78])
                    } else {
                        mix(smooth((a - 0.24) / 0.75), [0.44, 0.78], LEG_REST)
                    };
                }
                Fit::Snore => p.chest += if a < 0.0 { 0.2 * smooth(c) } else { 0.2 * (1.0 - smooth(a / 0.8)) },
                Fit::Slap => p.arm &= s.side == 1,
            }
        }
        p
    }

    fn step(&mut self, sticks: &[Vec2], t: f32, dt: f32) -> Events {
        let mut ev = Events::default();
        self.idle += dt;
        self.tired = (self.tired - REFRESH * dt).max(0.0);
        self.late = t > LIMIT - LATE;
        self.rest.iter_mut().for_each(|r| *r = (*r - dt).max(0.0));
        for l in &mut self.loot {
            l.air = (l.air - dt).max(0.0);
        }
        // Lo que se guarda en el saco lo repone el gigante, poco a poco.
        self.grow += dt;
        if self.grow > 0.35 && self.lying() < self.wealth() {
            self.grow = 0.0;
            self.sprout(None);
        }
        for s in &mut self.shakes {
            let before = s.t;
            s.t += dt;
            if before < s.fit.warn() && s.t >= s.fit.warn() {
                ev.strikes.push(*s);
            }
        }
        let pose = self.pose(t);
        // Con la partida resuelta ya no se coge ni se guarda nada.
        let open = self.over(t).is_none();
        for i in 0..self.all.len() {
            if i == self.solo {
                continue;
            }
            self.walk(i, sticks[i], &pose, open, dt, &mut ev);
        }
        // Codazos entre quienes van a pie.
        let mut crowd: Vec<Mover> = self.all.iter().map(|a| Mover { out: a.m.out || a.fly.is_some(), ..a.m.clone() }).collect();
        jostle(&mut crowd, 0.27);
        for (a, c) in self.all.iter_mut().zip(crowd) {
            if a.fly.is_none() && !a.m.out {
                a.m.at = keep_off(c.at);
            }
        }
        for k in 0..self.shakes.len() {
            let s = self.shakes[k];
            // Un golpe de refilón, si el fotograma se lo salta entero, también cuenta.
            let now = s.biting() || (s.after() >= 0.0 && s.after() - dt < 0.0);
            if now {
                for i in self.thieves().filter(|i| s.depth(self.all[*i].m.at) > 0.0).collect::<Vec<_>>() {
                    if self.all[i].fly.is_none() && self.all[i].safe <= 0.0 {
                        self.throw(i, &s);
                        ev.hit.push(i);
                    }
                }
            }
        }
        self.shakes.retain(|s| !s.done());
        ev
    }

    fn walk(&mut self, i: usize, stick: Vec2, pose: &Pose, open: bool, dt: f32, ev: &mut Events) {
        let a = &mut self.all[i];
        a.safe = (a.safe - dt).max(0.0);
        if let Some(f) = &mut a.fly {
            f.t += dt;
            let k = (f.t / FLY).min(1.0);
            let p = f.from.lerp(Vec3::new(f.to.x, 0.0, f.to.y), k) + Vec3::Y * f.high * 4.0 * k * (1.0 - k);
            (a.m.at, a.y) = (Vec2::new(p.x, p.z), p.y);
            if k >= 1.0 {
                a.fly = None;
                a.m.vel = Vec2::ZERO;
                a.m.stun = 0.45;
                a.safe = 1.5;
                ev.landed.push(i);
            }
            return;
        }
        let from = a.m.at;
        // En el desenlace se corre de verdad: hay que llegar al saco antes de cortar.
        let speed = RUN * if open { 1.0 - 0.06 * a.load().min(CARRY) as f32 } else { 1.8 };
        a.m.drive(stick, speed, 10.0, dt);
        // Cuesta arriba se avanza menos, y la bajada tampoco es gratis.
        let go = a.m.at - from;
        let ahead = go.normalize_or_zero() * 0.3;
        let grade = (pose.height(from + ahead) - pose.height(from)) / 0.3;
        let slow = if grade > 0.0 { (1.0 / (1.0 + 0.5 * grade)).max(0.42) } else { (1.0 / (1.0 - 0.18 * grade)).max(0.75) };
        a.m.at = keep_off(from + go * slow);
        let ground = pose.height(a.m.at);
        // Se cae con su peso y se sube sin tirones.
        a.y = if a.y > ground { (a.y - 9.0 * dt).max(ground) } else { a.y + (ground - a.y) * (1.0 - (-20.0 * dt).exp()) };
        let (at, y) = (a.m.at, a.y);
        if open && a.m.stun <= 0.0 {
            for l in self.loot.iter_mut().filter(|l| l.worth > 0 && l.air <= 0.0) {
                if l.at.distance(at) < 0.5 && a.load() + l.worth <= CARRY.max(3) && (REST.height(l.at) - y).abs() < 1.2 {
                    if l.worth == 3 { a.cups += 1 } else { a.coins += 1 }
                    ev.picked.push((i, l.worth));
                    l.worth = 0;
                }
            }
            if a.load() > 0 && at.distance(SACK) < BANK {
                let v = a.load();
                (a.coins, a.cups) = (0, 0);
                a.banked += v;
                self.sack += v;
                ev.banked.push((i, v));
            }
        }
        if a.m.at.distance(SACK) < 0.75 {
            a.m.at = SACK + (a.m.at - SACK).normalize_or(Vec2::Y) * 0.75;
        }
    }

    /// Sale volando y se le cae todo.
    fn throw(&mut self, i: usize, s: &Shake) {
        let dice = self.dice();
        let from = Vec3::new(self.all[i].m.at.x, self.all[i].y, self.all[i].m.at.y);
        let (to, high) = s.toss(self.all[i].m.at, dice);
        let mut to = Vec2::new(to.x.clamp(-4.4, 6.6), to.y.clamp(3.6, HIGH.y));
        if to.distance(SACK) < 1.0 {
            to.x = SACK.x + if to.x < SACK.x { -1.15 } else { 1.15 };
        }
        let (coins, cups) = (self.all[i].coins, self.all[i].cups);
        for w in std::iter::repeat_n(1, coins as usize).chain(std::iter::repeat_n(3, cups as usize)) {
            self.sprout(Some((from + Vec3::Y * 0.6, w)));
        }
        let a = &mut self.all[i];
        (a.coins, a.cups) = (0, 0);
        a.tosses += 1;
        a.m.vel = Vec2::ZERO;
        a.fly = Some(Flight { from, to, high, t: 0.0 });
    }

    /// `Some(true)`: el gigante se despierta con su oro. `Some(false)`: saco lleno.
    fn over(&self, t: f32) -> Option<bool> {
        if self.sack >= self.goal { Some(false) } else if t >= LIMIT { Some(true) } else { None }
    }

    // ------------------------------------------------------------ CPU

    /// La CPU del gigante: cuánta gente (y cuánto oro) caería ahora con cada sacudida.
    fn dream(&self, level: Difficulty) -> Option<Fit> {
        let lead = by_level(level, [0.0, 0.3, 0.55]);
        let worth = |fit: Fit| {
            let (at, side) = if fit == Fit::Slap { self.itch(lead) } else { (Vec2::ZERO, self.busy_leg()) };
            let s = Shake { fit, at, side, t: 0.0, id: 0 };
            self.thieves()
                .map(|i| &self.all[i])
                .filter(|a| a.fly.is_none() && a.safe < 0.5)
                .map(|a| {
                    // Quien está muy dentro no llega a salir; del borde solo cae quien se despista.
                    let d = s.depth(a.m.at + a.m.vel * lead);
                    if d > 0.0 { (0.2 + 0.8 * ((d - 0.3) / 0.4).clamp(0.0, 1.0)) * (0.4 + 0.6 * a.load() as f32) } else { 0.0 }
                })
                .sum::<f32>()
        };
        let ready: Vec<Fit> = FITS.into_iter().filter(|f| self.rest[*f as usize] <= 0.0).collect();
        let h = self.all.len() as f32 - 1.0;
        // Cansado, se guarda la sacudida para una ocasión mejor.
        let bar = 0.8 * (0.75 + 0.3 * h) * (1.0 + 0.7 * self.tired) * (1.0 - 0.13 * (self.idle - 1.5).clamp(0.0, 4.0));
        ready.into_iter().map(|f| (f, worth(f))).filter(|(_, v)| *v > bar).max_by(|a, b| a.1.total_cmp(&b.1)).map(|(f, _)| f)
    }

    /// La CPU del grupo: esquivar lo que ve venir, llevar el oro al saco y coger más.
    fn steal(&self, i: usize, t: f32, level: Difficulty) -> Vec2 {
        let a = &self.all[i];
        let me = a.m.at;
        if a.fly.is_some() {
            return Vec2::ZERO;
        }
        // Un dado fijo por sacudida y jugador: el mismo despiste de principio a fin.
        let luck = |id: u32, k: u32| (id.wrapping_mul(2_654_435_761).wrapping_add((i as u32 + 1).wrapping_mul(40_503 + k * 9_973)) >> 7 & 1023) as f32 / 1023.0;
        let seen = |s: &&Shake| s.after() < s.fit.bite() && s.t > by_level(level, [0.39, 0.35, 0.31]) + 0.2 * luck(s.id, 1) && luck(s.id, 2) > by_level(level, [0.2, 0.17, 0.175]);
        let mut flee = Vec2::ZERO;
        for s in self.shakes.iter().filter(seen) {
            if s.depth(me) > -0.2 {
                flee += s.exit(me);
            }
        }
        if flee != Vec2::ZERO {
            return flee.normalize_or(Vec2::Y);
        }
        let left = LIMIT - t;
        let home = me.distance(SACK);
        let want = by_level(level, [5, 4, 4]);
        let enough = self.sack + self.thieves().map(|j| self.all[j].load()).sum::<u32>() >= self.goal;
        let full = a.load() >= want || (a.load() > 0 && (left < home / 2.2 + 1.5 || (enough && a.load() * 2 >= want))) || (a.load() >= 2 && home < 2.3);
        let to = if full {
            SACK + (me - SACK).normalize_or(Vec2::Y) * 0.9
        } else {
            let cost = |k: usize| {
                let l = &self.loot[k];
                let rivals = self.thieves().filter(|j| *j != i && self.all[*j].m.at.distance(l.at) < me.distance(l.at)).count() as f32;
                let odd = ((k * 37 + i * 101) % 17) as f32 / 17.0;
                me.distance(l.at) + 0.35 * l.at.distance(SACK) - 0.8 * (l.worth as f32 - 1.0) + 0.9 * rivals + 0.8 * odd + 2.0 * l.air
            };
            let fits = |k: &usize| self.loot[*k].worth > 0 && a.load() + self.loot[*k].worth <= CARRY;
            match (0..SLOTS).filter(fits).min_by(|x, y| cost(*x).total_cmp(&cost(*y))) {
                Some(k) => self.loot[k].at,
                None => SACK,
            }
        };
        let dir = to - me;
        let go = dir.normalize_or_zero() * (dir.length() / 0.25).min(1.0);
        // Ni un paso hacia donde va a caer algo.
        if self.shakes.iter().filter(seen).any(|s| s.depth(me + go * 0.8) > -0.1) {
            return Vec2::ZERO;
        }
        go
    }
}

// ---------------------------------------------------------------- El gigante

const SKULL: f32 = 1.38;
const NIGHTIE: Color = hex(0xfff0d2);
const DENIM: Color = hex(0x4a5f96);
const PATCH: [Color; 4] = [hex(0xd9774f), hex(0x6fae6a), hex(0xe0b04c), hex(0xb0628c)];

/// Todas las piezas que se mueven. Se colocan juntas en cada fotograma, siempre desde `Pose`.
struct Giant {
    trunk: Entity,
    belly: Entity,
    head: Entity,
    nose: Entity,
    cheeks: [Entity; 2],
    mouth: Entity,
    lids: Entity,
    eyes: Entity,
    brows: [Entity; 2],
    whiskers: [Entity; 2],
    tail: Entity,
    bubble: Entity,
    /// Brazo, antebrazo, mano y dedos: el de delante y el de detrás.
    arms: [[Entity; 4]; 2],
    /// Muslo, espinilla, pie y dedos.
    legs: [[Entity; 4]; 2],
}

impl Giant {
    fn all(&self) -> Vec<Entity> {
        let mut v = vec![self.trunk, self.belly, self.head];
        v.extend(self.arms.iter().chain(&self.legs).flatten());
        v
    }
}

/// Lo que hace además de respirar.
#[derive(Clone, Copy, Default)]
struct Act {
    t: f32,
    /// Coge aire y lo suelta, de 0 a 1.
    inhale: f32,
    blow: f32,
    /// Manotazo de cada brazo: dónde, cuánto lleva cargado y cuánto hace que cayó.
    slap: [Option<(Vec3, f32, f32)>; 2],
    /// Lo despierto que está: 0 dormido, 1 despierto del todo.
    wake: f32,
    /// Sonríe entre sueños.
    glad: f32,
}

/// Giro que pone la cara hacia `face` y la coronilla hacia `crown`.
fn facing(face: Vec3, crown: Vec3) -> Quat {
    let z = face.normalize();
    let y = (crown - z * crown.dot(z)).normalize();
    Quat::from_mat3(&Mat3::from_cols(y.cross(z), y, z))
}

/// Cara dormida: mira al techo y un poco a la cámara.
fn asleep() -> Quat {
    facing(Vec3::new(0.3, 0.46, 0.84), Vec3::new(-0.93, 0.34, 0.1))
}

fn shirt(x: f32, c: Color) -> Color {
    if (x * 7.2).sin() > 0.1 { c } else { mix(c, NIGHTIE, 0.8) }
}

/// Camiseta que se le queda corta, carne, cinturón y pantalón.
fn wear(p: Vec3, c: Color, skin: Color) -> Color {
    if p.x < 0.12 + 0.1 * (p.z * 3.1).sin() { shirt(p.x, c) } else if p.x < 0.98 { skin } else if p.x < 1.24 { hex(0x7a4a2c) } else { DENIM }
}

/// Tronco y barriga, tal cual los pisa el grupo.
fn torso(c: Color, skin: Color) -> Geo {
    let mut g = Geo::new();
    let (from, to) = (TRUNK[0][0], TRUNK[TRUNK.len() - 1][0]);
    g.tex(Tex::Cloth).surface(140, 30, false, |u, v| {
        let x = (from + (to - from) * u).clamp(from, to);
        let (top, wide) = trunk(x).unwrap_or((0.1, 1.0));
        let q = (v * PI).cos();
        Vec3::new(x, top * loaf(q), wide * q)
    }, |p, _| wear(p, c, skin));
    // Barba desparramada por el pecho, botonadura y bolsillo a rebosar.
    for k in 0..3usize {
        let x = -2.55 + 0.62 * k as f32;
        g.tex(Tex::Wood).ellipsoid_res(Vec3::new(x, REST.height(Vec2::new(x, 0.0)) - BED + 0.02, 0.0), Vec3::new(0.13, 0.06, 0.13), WALNUT, 14, 6);
    }
    let q = Quat::from_rotation_arc(Vec3::Y, REST.normal(Vec2::new(-2.75, 1.05)));
    let at = Vec3::new(-2.75, REST.height(Vec2::new(-2.75, 1.05)) - BED + 0.02, 1.05);
    g.tex(Tex::Cloth).rounded_box_q(at, q, Vec3::new(0.42, 0.07, 0.4), 0.06, darken(c, 0.18));
    for k in 0..5usize {
        let p = at + q * Vec3::new(-0.42 - 0.05 * (k % 2) as f32, 0.05 + 0.05 * (k % 3) as f32, -0.28 + 0.14 * k as f32);
        g.append(&coin(), Transform::from_translation(p).with_rotation(q * Quat::from_rotation_y(0.4 * k as f32) * Quat::from_rotation_x(0.5 + 0.3 * k as f32)).with_scale(Vec3::splat(0.75)));
    }
    g
}

fn paunch(c: Color, skin: Color) -> Geo {
    let mut g = Geo::new();
    // En rodajas a lo largo de X, para que las rayas salgan limpias.
    g.tex(Tex::Cloth).surface(150, 34, false, |u, v| {
        let (x, a) = (-(u * PI).cos(), (v * 1.24 - 0.12) * PI);
        let r = (1.0 - x * x).max(0.0).sqrt();
        BELLY + Vec3::new(x, a.sin() * r, a.cos() * r) * BELLY_R
    }, |p, _| wear(p, c, skin));
    // Ombligo, vello y la hebilla del cinturón.
    let on = |x: f32, z: f32| REST.height(Vec2::new(x, z)) - BED;
    let turn = |x: f32, z: f32| Quat::from_rotation_arc(Vec3::Y, REST.normal(Vec2::new(x, z)));
    let lay = |g: &mut Geo, x: f32, z: f32, r: Vec3, c: Color| {
        let mut b = Geo::new();
        b.tex(Tex::Skin).ellipsoid_res(Vec3::ZERO, r, c, 16, 8);
        g.append(&b, Transform::from_xyz(x, on(x, z), z).with_rotation(turn(x, z)));
    };
    lay(&mut g, 0.52, 0.42, Vec3::new(0.24, 0.05, 0.27), darken(skin, 0.1));
    lay(&mut g, 0.52, 0.42, Vec3::new(0.13, 0.08, 0.15), darken(skin, 0.5));
    let mut b = Geo::new();
    b.tex(Tex::Metal).rounded_box(Vec3::ZERO, Vec3::new(0.2, 0.05, 0.3), 0.05, GOLD).rounded_box(Vec3::Y * 0.03, Vec3::new(0.11, 0.04, 0.19), 0.03, hex(0x7a4a2c));
    g.append(&b, Transform::from_xyz(1.11, on(1.11, 0.0), 0.0).with_rotation(turn(1.11, 0.0)));
    // Tirantes, por encima de todo.
    for s in [-1.0f32, 1.0] {
        let line: Vec<Vec3> = (0..=26).map(|k| {
            let x = 1.05 - 4.6 * k as f32 / 26.0;
            let z = s * (1.02 + 0.12 * (k as f32 / 26.0));
            Vec3::new(x, on(x, z) + 0.015, z)
        }).collect();
        for w in line.windows(2) {
            let d = w[1] - w[0];
            let n = REST.normal(Vec2::new(w[0].x, w[0].z));
            let q = facing(d.cross(n), n);
            g.tex(Tex::Cloth).rounded_box_q((w[0] + w[1]) / 2.0, q, Vec3::new(d.length() * 0.56, 0.035, 0.15), 0.03, hex(0xd8453e));
        }
        let (x, z) = (1.0, s * 1.02);
        let mut b = Geo::new();
        b.tex(Tex::Metal).cylinder(Vec3::ZERO, 0.17, 0.08, 0.03, GOLD);
        g.append(&b, Transform::from_xyz(x, on(x, z), z).with_rotation(turn(x, z)));
    }
    g
}

/// Cabeza de radio 1, con la cara hacia +Z y la coronilla hacia +Y, sin lo que gesticula.
fn skull(skin: Color, hair: Color, cap: Color) -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Skin).surface(48, 30, true, |u, v| sphere_dir(u, v) * Vec3::new(1.0, 1.04, 0.98), |_, _| skin);
    g.surface(40, 24, true, |u, v| Vec3::new(0.0, -0.4, 0.2) + sphere_dir(u, v) * Vec3::new(0.84, 0.64, 0.76), |_, _| skin);
    for s in [-1.0f32, 1.0] {
        g.ellipsoid(Vec3::new(s * 1.0, -0.08, -0.05), Vec3::new(0.15, 0.27, 0.21), skin).ellipsoid(Vec3::new(s * 1.08, -0.08, 0.02), Vec3::new(0.09, 0.17, 0.13), darken(skin, 0.18));
        // Patillas pobladas.
        g.tex(Tex::Hair);
        for k in 0..5 {
            let y = 0.32 - 0.15 * k as f32;
            g.ellipsoid_res(Vec3::new(s * (0.9 + 0.04 * (k % 2) as f32), y, 0.22 + 0.03 * k as f32), Vec3::new(0.14, 0.15, 0.19), if k % 2 == 0 { hair } else { lighten(hair, 0.08) }, 14, 9);
        }
        g.tex(Tex::Skin);
    }
    // Barba: un buen volumen y, encima, cuatro capas de mechones ondulados.
    g.tex(Tex::Hair).surface(36, 20, true, |u, v| Vec3::new(0.0, -0.98, 0.3) + sphere_dir(u, v) * Vec3::new(0.74, 0.5, 0.5), |_, _| darken(hair, 0.12));
    for row in 0..4usize {
        let many = 17 - 2 * row;
        for k in 0..many {
            let a = (k as f32 / (many - 1) as f32 - 0.5) * 2.9;
            let (sin, cos) = a.sin_cos();
            let r = 0.86 - 0.13 * row as f32;
            let from = Vec3::new(sin * r, -0.5 - 0.42 * cos - 0.13 * row as f32, 0.16 + cos * (0.74 - 0.05 * row as f32));
            let long = (0.42 + 0.4 * cos) * (0.85 + 0.3 * dice(k + row * 19));
            let curl = if (k + row) % 2 == 0 { 0.09 } else { -0.09 };
            let line = [from, from + Vec3::new(sin * 0.12 + curl, -long * 0.4, 0.1 - 0.03 * row as f32), from + Vec3::new(sin * 0.16 - curl * 0.6, -long * 0.8, 0.02), from + Vec3::new(sin * 0.12 + curl * 1.4, -long, 0.06)];
            g.tube_tapered(&line, |q| 0.125 * (1.0 - q * q * 0.8), mix(darken(hair, 0.06), lighten(hair, 0.26), dice(k * 3 + row * 5)));
        }
    }
    // Gorro de dormir: vuelta gruesa y copa a rayas.
    g.tex(Tex::Cloth).torus(Vec3::new(0.0, 0.7, -0.06), 0.76, 0.15, CREAM);
    g.surface(48, 26, true, |u, v| {
        let a = -u * TAU;
        let r = 0.8 * (1.0 - v).powf(0.6);
        Vec3::new(a.cos() * r, 0.7 + 0.86 * v, a.sin() * r - 0.06)
    }, |p, _| if (p.y * 13.0).sin() > 0.0 { cap } else { lighten(cap, 0.6) });
    g
}

/// La punta del gorro, que cuelga por el lado de la almohada. Nace en la coronilla.
fn cap_tail(cap: Color) -> Geo {
    let down = |v: Vec3| asleep().inverse() * v;
    let line: Vec<Vec3> = [Vec3::new(0.45, 0.0, 0.0), Vec3::new(-0.05, 0.04, 0.05), Vec3::new(-0.45, -0.12, 0.2), Vec3::new(-0.7, -0.5, 0.42), Vec3::new(-0.74, -0.95, 0.6)].map(down).to_vec();
    let mut g = Geo::new();
    g.tex(Tex::Cloth).tube_tapered(&line, |q| 0.34 * (1.0 - 0.72 * q), cap);
    g.sphere(line[4], 0.21, CREAM);
    for k in 0..12usize {
        g.ball(line[4] + sphere_dir(dice(k), dice(k + 20)) * 0.17, 0.09, if k % 2 == 0 { Color::WHITE } else { CREAM });
    }
    g
}

fn hand(skin: Color, side: usize) -> [Geo; 2] {
    // El pulgar, hacia el cuerpo.
    let s = if side == 0 { -1.0 } else { 1.0 };
    let mut g = Geo::new();
    g.tex(Tex::Skin).ellipsoid(Vec3::new(0.42, 0.0, 0.0), Vec3::new(0.56, 0.25, 0.5), skin).capsule(Vec3::ZERO, Vec3::X * 0.3, 0.34, 0.36, skin);
    g.capsule(Vec3::new(0.25, 0.0, s * 0.35), Vec3::new(0.62, -0.04, s * 0.72), 0.17, 0.14, skin);
    let mut f = Geo::new();
    f.tex(Tex::Skin);
    for k in 0..4usize {
        let z = -0.36 + 0.24 * k as f32;
        let long = [0.52, 0.62, 0.6, 0.46][k];
        f.capsule(Vec3::new(-0.05, 0.02, z), Vec3::new(long * 0.55, 0.05, z * 1.1), 0.15, 0.14, skin);
        f.capsule(Vec3::new(long * 0.55, 0.05, z * 1.1), Vec3::new(long, -0.05, z * 1.16), 0.14, 0.12, skin);
        f.ellipsoid_res(Vec3::new(long + 0.05, 0.03, z * 1.16), Vec3::new(0.08, 0.06, 0.08), lighten(skin, 0.45), 10, 6);
    }
    [g, f]
}

/// Pierna de pantalón remendado: muslo y espinilla, cada una desde su articulación hacia +X.
fn leg(skin: Color, side: usize) -> [Geo; 2] {
    let mut a = Geo::new();
    a.tex(Tex::Cloth).capsule(Vec3::ZERO, Vec3::X * THIGH, LEG_R[0], LEG_R[1], DENIM);
    let mut b = Geo::new();
    b.tex(Tex::Cloth).capsule(Vec3::ZERO, Vec3::X * SHIN * 0.72, LEG_R[2], 0.55, DENIM);
    b.torus_oriented(Vec3::X * SHIN * 0.74, Quat::from_rotation_z(PI / 2.0), 0.47, 0.13, lighten(DENIM, 0.2));
    b.tex(Tex::Skin).capsule(Vec3::X * SHIN * 0.7, Vec3::X * SHIN, 0.44, 0.42, if side == 0 { skin } else { hex(0xf0ead8) });
    // Remiendos con sus puntadas, por la cara que se ve.
    let patch = |g: &mut Geo, x: f32, r: f32, a: f32, s: f32, c: Color| {
        let n = Vec3::new(0.0, a.cos(), a.sin());
        let q = Quat::from_rotation_arc(Vec3::Y, n);
        let mut p = Geo::new();
        p.tex(Tex::Cloth).surface(8, 8, false, |u, v| {
            let (x, z) = ((u - 0.5) * 2.0 * s, (0.5 - v) * 2.0 * s);
            Vec3::new(x, (r * r - z * z).max(0.0).sqrt() + 0.035, z)
        }, |_, _| c);
        for k in 0..12 {
            let e = k as f32 / 12.0 * 8.0;
            let (i, f) = (e as usize / 2, (e % 2.0) - 1.0);
            let (x, z) = [(f, 1.0), (1.0, -f), (-f, -1.0), (-1.0, f)][i];
            let z = z * s * 0.88;
            p.capsule(Vec3::new(x * s * 0.88 - 0.04, (r * r - z * z).max(0.0).sqrt() + 0.05, z), Vec3::new(x * s * 0.88 + 0.04, (r * r - z * z).max(0.0).sqrt() + 0.05, z), 0.02, 0.02, CREAM);
        }
        g.append(&p, Transform::from_xyz(x, 0.0, 0.0).with_rotation(q));
    };
    patch(&mut a, 1.0 + 0.4 * side as f32, 0.86, 0.35, 0.36, PATCH[side]);
    patch(&mut b, 0.0, 0.73, 0.2 - 0.3 * side as f32, 0.4, PATCH[2 + side]);
    [a, b]
}

/// Pie de punta hacia arriba, desde el tobillo; el de detrás, con calcetín y un tomate.
fn foot(skin: Color, side: usize) -> [Geo; 2] {
    let mut g = Geo::new();
    let sock = |p: Vec3| if side == 0 { skin } else if (p.y * 9.0).sin() > 0.0 { hex(0x4fa99a) } else { hex(0xf0ead8) };
    let t = if side == 0 { Tex::Skin } else { Tex::Cloth };
    g.tex(t).surface(26, 18, true, |u, v| Vec3::new(0.12, -0.02, 0.0) + sphere_dir(u, v) * Vec3::new(0.46, 0.5, 0.46), |p, _| sock(p));
    g.surface(30, 24, true, |u, v| Vec3::new(0.22, 0.66, 0.0) + sphere_dir(u, v) * Vec3::new(0.32, 0.86, 0.45), |p, _| sock(p));
    g.surface(26, 16, true, |u, v| Vec3::new(0.24, 1.16, 0.0) + sphere_dir(u, v) * Vec3::new(0.3, 0.36, 0.54), |p, _| sock(p));
    if side == 0 {
        // La planta, algo más rosada.
        let sole = mix(skin, hex(0xff9a8a), 0.35);
        g.ellipsoid(Vec3::new(0.36, 1.12, 0.0), Vec3::new(0.24, 0.27, 0.42), sole).ellipsoid(Vec3::new(0.4, 0.0, 0.0), Vec3::new(0.24, 0.32, 0.32), sole);
    }
    let mut f = Geo::new();
    f.tex(Tex::Skin);
    for k in 0..5usize {
        let z = (-0.4 + 0.2 * k as f32) * if side == 0 { -1.0 } else { 1.0 };
        let r = [0.19, 0.14, 0.13, 0.12, 0.1][k];
        // Al calcetín solo le asoma el dedo gordo.
        let c = if side == 0 || k == 0 { skin } else { hex(0x4fa99a) };
        let h = 0.2 - 0.045 * k as f32;
        f.capsule(Vec3::new(0.0, -0.1, z), Vec3::new(-0.02, h, z), r, r, c);
        if side == 0 || k == 0 {
            f.ellipsoid_res(Vec3::new(-0.1 - r * 0.45, h + 0.08, z), Vec3::new(r * 0.5, r * 0.62, r * 0.66), lighten(skin, 0.5), 10, 6);
        }
    }
    [g, f]
}

fn coin() -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Metal).cylinder(Vec3::NEG_Y * 0.05, 0.3, 0.1, 0.03, hex(0xffc21f));
    for s in [-1.0f32, 1.0] {
        g.torus(Vec3::Y * 0.045 * s, 0.24, 0.028, hex(0xffdf6b));
        g.cylinder(Vec3::Y * (0.045 * s - 0.012), 0.1, 0.024, 0.008, hex(0xffe58a));
    }
    g
}

fn goblet() -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Metal).lathe(Vec3::ZERO, &[(0.24, 0.0), (0.24, 0.05), (0.08, 0.12), (0.06, 0.3), (0.2, 0.4), (0.31, 0.56), (0.33, 0.8), (0.28, 0.8), (0.24, 0.6), (0.0, 0.5)], 26, hex(0xffc21f));
    g.torus(Vec3::Y * 0.78, 0.31, 0.035, hex(0xffe58a));
    for k in 0..6 {
        let a = k as f32 / 6.0 * TAU;
        g.tex(Tex::Plain).ball(Vec3::new(a.cos() * 0.3, 0.6, a.sin() * 0.3), 0.065, [hex(0xf0434c), hex(0x35c065), hex(0x4aa8ff)][k % 3]);
    }
    g
}

/// El gigante entero, tumbado en su sitio.
fn giant(kit: &mut Kit, skin: Color, hair: Color, cap: Color) -> Giant {
    let spot = Transform::IDENTITY;
    let torso = kit.toy(torso(cap, skin), spot);
    let belly = kit.toy(paunch(cap, skin), spot);
    let head = kit.toy(skull(skin, hair, cap), spot);
    let ruddy = mix(skin, hex(0xff6a55), 0.32);
    let mut n = Geo::new();
    n.tex(Tex::Skin).ellipsoid(Vec3::new(0.0, 0.0, 0.1), Vec3::new(0.29, 0.25, 0.3), ruddy).ellipsoid(Vec3::new(0.0, 0.2, -0.05), Vec3::new(0.15, 0.26, 0.2), skin);
    for s in [-1.0f32, 1.0] {
        n.ellipsoid(Vec3::new(s * 0.2, -0.06, 0.04), Vec3::new(0.15, 0.14, 0.17), ruddy).ball(Vec3::new(s * 0.12, -0.19, 0.17), 0.07, darken(skin, 0.72));
    }
    let nose = kit.toy(n, spot);
    let cheeks = [0, 1].map(|_| {
        let mut g = Geo::new();
        g.tex(Tex::Skin).ellipsoid(Vec3::ZERO, Vec3::new(0.32, 0.29, 0.24), mix(skin, hex(0xff7a66), 0.22));
        kit.toy(g, spot)
    });
    let mut m = Geo::new();
    m.tex(Tex::Plain).ellipsoid(Vec3::new(0.0, 0.0, -0.02), Vec3::new(0.27, 0.22, 0.12), hex(0x5a1626)).ellipsoid(Vec3::new(0.0, -0.1, 0.05), Vec3::new(0.16, 0.09, 0.08), hex(0xe8707a));
    m.tex(Tex::Skin).torus_oriented(Vec3::ZERO, Quat::from_rotation_x(PI / 2.0), 0.26, 0.06, mix(skin, hex(0xd8505a), 0.45));
    for s in [-0.09f32, 0.1] {
        m.tex(Tex::Plain).rounded_box(Vec3::new(s, 0.15, 0.06), Vec3::new(0.075, 0.075, 0.04), 0.025, hex(0xfff6e0));
    }
    let mouth = kit.toy(m, spot);
    let mut l = Geo::new();
    let mut e = Geo::new();
    for s in [-1.0f32, 1.0] {
        let c = Vec3::new(s * 0.38, 0.17, 0.8);
        l.tex(Tex::Skin).ellipsoid(c, Vec3::new(0.27, 0.22, 0.2), darken(skin, 0.07));
        let arc: Vec<Vec3> = (0..=10).map(|k| { let a = PI * (1.08 + 0.84 * k as f32 / 10.0); c + Vec3::new(a.cos() * 0.255, a.sin() * 0.15 + 0.03, 0.165 + 0.035 * a.sin().abs()) }).collect();
        l.tex(Tex::Hair).tube(&arc, 0.034, hex(0x3a2420));
        for k in [1usize, 3, 5, 7, 9] {
            l.capsule(arc[k], arc[k] + Vec3::new((arc[k].x - c.x) * 0.4, -0.1, 0.05), 0.022, 0.012, hex(0x3a2420));
        }
        e.tex(Tex::Plain).ellipsoid(c + Vec3::Z * 0.02, Vec3::new(0.26, 0.27, 0.2), Color::WHITE);
        e.ellipsoid(c + Vec3::new(0.02, -0.02, 0.17), Vec3::new(0.12, 0.13, 0.06), hex(0x4a9a5a)).ellipsoid(c + Vec3::new(0.02, -0.02, 0.21), Vec3::new(0.06, 0.07, 0.035), COAL).ball(c + Vec3::new(0.06, 0.04, 0.235), 0.025, Color::WHITE);
    }
    let (lids, eyes) = (kit.toy(l, spot), kit.toy(e, spot));
    let brows = [-1.0f32, 1.0].map(|s| {
        let mut g = Geo::new();
        g.tex(Tex::Hair);
        for k in 0..7usize {
            let x = (-0.26 + 0.087 * k as f32) * s;
            g.capsule(Vec3::new(x, -0.02, 0.0), Vec3::new(x + s * 0.1, 0.09 + 0.05 * dice(k), 0.06), 0.085 - 0.004 * k as f32, 0.03, mix(hair, lighten(hair, 0.2), dice(k + 4)));
        }
        kit.toy(g, spot)
    });
    let whiskers = [-1.0f32, 1.0].map(|s| {
        let mut g = Geo::new();
        g.tex(Tex::Hair);
        for k in 0..3usize {
            let j = k as f32;
            let line = [Vec3::new(0.0, 0.05 - 0.06 * j, 0.0), Vec3::new(s * 0.26, 0.0 - 0.07 * j, 0.04), Vec3::new(s * (0.58 - 0.05 * j), -0.02 - 0.05 * j, -0.16), Vec3::new(s * (0.84 - 0.1 * j), 0.2 - 0.09 * j, -0.3)];
            g.tube_tapered(&line, |q| 0.12 * (1.0 - 0.85 * q * q), mix(hair, lighten(hair, 0.3), j / 2.0));
        }
        kit.toy(g, spot)
    });
    let tail = kit.toy(cap_tail(cap), spot);
    let clear = kit.material("pompa del gigante", hex(0xd8f2ff), |c| StandardMaterial { base_color: c.with_alpha(0.32), alpha_mode: AlphaMode::Blend, perceptual_roughness: 0.75, ..default() });
    let ball = kit.ball();
    let bubble = kit.commands.spawn((Mesh3d(ball), MeshMaterial3d(clear), Transform::from_scale(HIDDEN), NotShadowCaster)).id();
    kit.adopt(head, &[nose, cheeks[0], cheeks[1], mouth, lids, eyes, brows[0], brows[1], whiskers[0], whiskers[1], tail, bubble]);
    let arms = [0, 1].map(|k| {
        let mut u = Geo::new();
        u.tex(Tex::Cloth).surface(28, 40, true, |a, v| {
            let (x, th) = (UPPER * (v * 1.12 - 0.12), a * TAU);
            let r = (0.62 - 0.1 * v) * (1.0 - (1.0 - (v / 0.18).min(1.0)).powi(2)).max(0.0).sqrt();
            Vec3::new(x, th.cos() * r, th.sin() * r)
        }, |p, _| shirt(p.x - 0.1, cap));
        u.torus_oriented(Vec3::X * UPPER, Quat::from_rotation_z(PI / 2.0), 0.42, 0.13, cap);
        let mut f = Geo::new();
        f.tex(Tex::Skin).capsule(Vec3::ZERO, Vec3::X * FORE, 0.45, 0.35, skin);
        let [h, d] = hand(skin, k);
        [kit.toy(u, spot), kit.toy(f, spot), kit.toy(h, spot), kit.toy(d, spot)]
    });
    let legs = [0, 1].map(|k| {
        let [a, b] = leg(skin, k);
        let [f, d] = foot(skin, k);
        [kit.toy(a, spot), kit.toy(b, spot), kit.toy(f, spot), kit.toy(d, spot)]
    });
    Giant { trunk: torso, belly, head, nose, cheeks, mouth, lids, eyes, brows, whiskers, tail, bubble, arms, legs }
}

/// Coloca todas las piezas. Sirve igual para la partida y para la foto de la tarjeta.
fn pose_giant(g: &Giant, p: &Pose, a: &Act, mut set: impl FnMut(Entity, Transform)) {
    let t = a.t;
    let flat = |s: f32| Transform::from_xyz(0.0, BED, 0.0).with_scale(Vec3::new(1.0, s, 1.0));
    set(g.trunk, flat(p.chest));
    // Al encogerse a lo alto, la barriga se ensancha: parece un flan.
    set(g.belly, flat(p.belly));
    // Respiración: sube al coger aire y vibra al soltarlo.
    let wave = (t * 1.75).sin();
    let out = (-(t * 1.75).cos()).max(0.0) * (1.0 - a.inhale) * (1.0 - a.wake);
    let rattle = (t * 46.0).sin() * out;
    let (rest, blow) = (asleep(), facing(Vec3::new(0.66, 0.36, 0.66), Vec3::new(-0.72, 0.68, 0.14)));
    let awake = facing(Vec3::new(0.42, 0.04, 0.9), Vec3::new(-0.24, 0.97, 0.0));
    let back = facing(Vec3::new(-0.1, 0.82, 0.56), Vec3::new(-0.98, -0.1, 0.1));
    let mut q = rest.slerp(back, 0.8 * smooth(a.inhale) * (1.0 - a.blow)).slerp(blow, smooth(a.blow)).slerp(awake, smooth(a.wake));
    q *= Quat::from_rotation_x(0.035 * wave + 0.006 * rattle);
    let up = Vec3::new(0.35, 0.75, 0.35) * smooth(a.wake) + Vec3::new(0.25, 0.25, 0.1) * smooth(a.blow);
    set(g.head, Transform::from_translation(HEAD + up + Vec3::Y * 0.05 * wave).with_rotation(q).with_scale(Vec3::splat(SKULL)));
    // La nariz se arruga de vez en cuando, y antes de soplar se abre.
    let itch = pulse(t % 6.3, 2.0, 1.1);
    let nose = Vec3::new(1.0 + 0.16 * a.inhale + 0.1 * itch * (t * 26.0).sin(), 1.0 - 0.16 * itch, 1.0 + 0.1 * itch);
    set(g.nose, Transform::from_xyz(0.05 * itch * (t * 19.0).sin(), -0.08 + 0.05 * itch, 0.97).with_scale(nose).with_rotation(Quat::from_rotation_z(0.16 * itch * (t * 19.0).sin())));
    for (k, s) in [-1.0f32, 1.0].into_iter().enumerate() {
        let puff = 1.0 + 0.75 * smooth(a.inhale) * (1.0 - a.blow) + 0.1 * out + 0.08 * a.glad;
        set(g.cheeks[k], Transform::from_xyz(s * (0.5 + 0.06 * (puff - 1.0)), -0.27 + 0.05 * a.glad, 0.68).with_scale(Vec3::splat(puff)));
        let lift = 0.05 * itch + 0.1 * a.inhale + 0.14 * a.glad + if a.wake > 0.5 { 0.02 } else { 0.0 };
        let frown = -0.42 * a.wake * (1.0 - a.glad) + 0.16 * a.inhale + 0.1 * itch;
        set(g.brows[k], Transform::from_xyz(s * 0.4, 0.44 + lift, 0.9).with_rotation(Quat::from_rotation_z(-s * frown)));
        let flap = 0.1 * rattle + 0.5 * a.blow * (0.6 + 0.4 * (t * 40.0 + k as f32).sin()) + 0.16 * a.glad;
        set(g.whiskers[k], Transform::from_xyz(s * 0.05, -0.31, 1.04).with_rotation(Quat::from_rotation_y(-s * 0.3 * a.blow) * Quat::from_rotation_z(s * flap)));
    }
    // Boca: entreabierta al roncar, cerrada al coger aire, en «o» al soplar y de par en par al despertar.
    let open = (0.36 + 0.5 * out + 0.1 * rattle) * (1.0 - a.inhale) + 1.15 * a.blow + 1.75 * a.wake * (1.0 - 0.65 * a.glad);
    let wide = 0.9 - 0.3 * a.inhale + 0.05 * a.blow + 0.45 * a.wake + 0.4 * a.glad;
    set(g.mouth, Transform::from_xyz(0.0, -0.72 - 0.06 * a.wake, 0.88).with_scale(Vec3::new(wide, open.max(0.16), 1.0 + 0.4 * a.blow)));
    set(g.lids, Transform::from_scale(if a.wake > 0.55 { HIDDEN } else { Vec3::ONE }));
    set(g.eyes, Transform::from_scale(if a.wake > 0.55 { Vec3::ONE } else { HIDDEN }));
    set(g.tail, Transform::from_xyz(0.0, 1.3, -0.06).with_rotation(Quat::from_rotation_x(0.06 * wave) * Quat::from_rotation_z(0.05 * (t * 0.9).sin())));
    // Pompa en la nariz, que crece y mengua con el aire.
    let swell = (0.06 + 0.12 * (0.5 - 0.5 * (t * 1.75 + 0.5).cos())) * (1.0 - a.inhale) * (1.0 - a.blow) * (1.0 - a.wake) * (1.0 - itch);
    set(g.bubble, Transform::from_xyz(0.2 + swell * 0.7, -0.24, 1.22 + swell * 0.6).with_scale(Vec3::splat(swell.max(1e-3))));
    for (k, s) in [1.0f32, -1.0].into_iter().enumerate() {
        let shoulder = SHOULDER * Vec3::new(1.0, 1.0, s);
        let mut rest = HAND * Vec3::new(1.0, 1.0, s);
        let mut curl = 0.25 + 0.06 * wave;
        // De vez en cuando se rasca el costado.
        if k == 0 {
            let r = pulse(t % 11.0, 5.2, 2.4) * (1.0 - a.wake);
            rest = rest.lerp(Vec3::new(0.15 + 0.16 * (t * 17.0).sin(), 1.35, 2.42), r);
            curl += r * (0.35 + 0.35 * (t * 17.0).cos());
        }
        let mut lift = 0.0;
        let mut at = rest;
        if let Some((aim, c, after)) = a.slap[k] {
            let over = aim + Vec3::new(-0.75, 1.95, 0.25 * s);
            let hit = aim + Vec3::new(-0.6, 0.2, 0.0);
            if after < 0.0 {
                let shiver = Vec3::new(0.0, 0.05 * (t * 50.0).sin() * c, 0.0);
                at = rest.lerp(over, smooth(c * 2.0)) + shiver;
                // El último instante, a plomo.
                at = at.lerp(hit, ((c - 0.88) / 0.12).clamp(0.0, 1.0).powi(2));
                lift = 0.75 * smooth(c * 2.0) * (1.0 - ((c - 0.88) / 0.12).clamp(0.0, 1.0));
                curl = -0.15;
            } else {
                at = hit.lerp(rest, smooth((after - 0.35) / 0.7));
                curl = -0.1 + 0.35 * smooth((after - 0.35) / 0.7);
            }
        }
        let stretch = if k == 0 { Vec3::new(-1.9, 5.4, 3.4) } else { Vec3::new(-4.4, 5.6, -3.0) } + Vec3::Y * 0.12 * (t * 9.0).sin();
        at = at.lerp(stretch, smooth(a.wake));
        lift += 1.1 * smooth(a.wake);
        let pole = Vec3::new(-0.2, 0.55 + 0.4 * lift, s);
        let (e, h) = elbow(shoulder, at, pole);
        let along = |a: Vec3, b: Vec3| Transform::from_translation(a).with_rotation(Quat::from_rotation_arc(Vec3::X, (b - a).normalize_or(Vec3::X)));
        set(g.arms[k][0], along(shoulder, e));
        set(g.arms[k][1], along(e, h));
        let dir = h - e;
        let ahead = Vec3::new(dir.x, 0.0, dir.z).normalize_or(Vec3::X);
        // La palma, hacia abajo.
        let palm = facing(ahead.cross(Vec3::Y), Vec3::Y) * Quat::from_rotation_z(lift);
        let size = Vec3::splat(1.12);
        set(g.arms[k][2], Transform::from_translation(h).with_rotation(palm).with_scale(size));
        set(g.arms[k][3], Transform::from_translation(h + palm * Vec3::X * 0.92).with_rotation(palm * Quat::from_rotation_z(-curl)).with_scale(size));
        let [hip, knee, ankle] = p.leg(k);
        let [u, v] = p.legs[k];
        set(g.legs[k][0], Transform::from_translation(hip).with_rotation(Quat::from_rotation_z(u)));
        set(g.legs[k][1], Transform::from_translation(knee).with_rotation(Quat::from_rotation_z(v)));
        let splay = Quat::from_rotation_z(v * 0.8) * Quat::from_rotation_x(0.22 * s);
        set(g.legs[k][2], Transform::from_translation(ankle).with_rotation(splay));
        // Mueve los dedos de los pies en sueños.
        let wiggle = 0.12 + 0.3 * pulse((t + 2.3 * k as f32) % 5.2, 1.0, 1.6) * (0.5 + 0.5 * (t * 11.0).sin()) + 0.7 * f32::from(v < -0.3);
        set(g.legs[k][3], Transform::from_translation(ankle + splay * Vec3::new(0.24, 1.46, 0.0)).with_rotation(splay * Quat::from_rotation_z(wiggle)));
    }
}

/// Sube y baja con suavidad entre `from` y `from + long`; fuera, 0.
fn pulse(t: f32, from: f32, long: f32) -> f32 {
    let k = (t - from) / long;
    smooth(k * 5.0) * smooth((1.0 - k) * 5.0)
}

// ---------------------------------------------------------------- La guarida

/// Pared de cueva que abraza la cama por detrás y por los lados.
fn cave(g: &mut Geo) {
    let bump = |x: f32, y: f32| 0.35 * (x * 0.9 + (y * 0.7).sin() * 1.3).sin() + 0.28 * (y * 1.3 + x * 0.5).cos() + 0.12 * (x * 2.7 + y * 2.1).sin();
    g.tex(Tex::Rock).surface(96, 30, false, |u, v| {
        let a = (u - 0.5) * 2.0;
        let y = v * 13.0 - 0.3;
        let bend = (a.abs() - 0.5).max(0.0) * 2.0;
        let lean = 0.05 * y * y * 0.35;
        Vec3::new(a * 15.5 - a.signum() * bend * 1.8, y, -5.7 + bend * bend * 10.0 + bump(a * 15.5, y) + lean)
    }, |p, _| {
        let k = 0.5 + 0.5 * (p.x * 0.6 + p.y * 1.1).sin();
        mix(mix(hex(0xb98e6c), hex(0xd2a883), k), hex(0x8a6a5c), (p.y / 13.0).clamp(0.0, 1.0) * 0.7)
    });
    // Suelo de losas y tierra.
    ground(g, Tex::Cobble, 0.0, 19.0, hex(0xd9b48e));
}

/// Ventana redonda abierta en la roca, con la mañana al otro lado.
fn porthole() -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Lamp).disc_z(Vec3::Z * 0.02, 1.25, hex(0xa9defa));
    let mut hill = Geo::new();
    hill.tex(Tex::Lamp).ellipsoid_res(Vec3::new(-0.45, -1.15, 0.0), Vec3::new(0.95, 0.75, 0.02), hex(0x86cf7a), 24, 12).ellipsoid_res(Vec3::new(0.62, -1.2, 0.01), Vec3::new(0.8, 0.62, 0.02), hex(0x6bbd6e), 24, 12);
    hill.ellipsoid_res(Vec3::new(0.4, 0.42, 0.0), Vec3::new(0.3, 0.3, 0.02), hex(0xfff0a8), 24, 12);
    g.append(&hill, xyz(0.0, 0.2, 0.05));
    g.tex(Tex::Masonry);
    for k in 0..14 {
        let a = k as f32 / 14.0 * TAU;
        g.stone(Vec3::new(a.cos() * 1.42, a.sin() * 1.42, 0.1), Quat::from_rotation_z(a), Vec3::new(0.24, 0.3, 0.3), 0.08, mix(hex(0xcdb7a0), hex(0xe6d5c0), dice(k)));
    }
    g.tex(Tex::Wood).capsule(Vec3::new(0.0, -1.25, 0.16), Vec3::new(0.0, 1.25, 0.16), 0.06, 0.06, WALNUT).capsule(Vec3::new(-1.25, 0.0, 0.16), Vec3::new(1.25, 0.0, 0.16), 0.06, 0.06, WALNUT);
    for (s, c) in [(-1.0f32, hex(0xd8453e)), (1.0, hex(0xd8453e))] {
        g.tex(Tex::Cloth).surface(18, 10, false, |u, v| Vec3::new(s * 1.75 + (u - 0.5) * 0.85 * (1.0 - 0.25 * (v * PI).sin()), 1.75 - (1.0 - v) * 3.1, 0.35 + 0.07 * (u * 19.0).sin()), move |p, _| if (p.y * 4.0).sin() > 0.55 { lighten(c, 0.45) } else { c });
    }
    g.tex(Tex::Wood).capsule(Vec3::new(-2.4, 1.8, 0.36), Vec3::new(2.4, 1.8, 0.36), 0.07, 0.07, OAK).ball(Vec3::new(-2.45, 1.8, 0.36), 0.14, GOLD).ball(Vec3::new(2.45, 1.8, 0.36), 0.14, GOLD);
    g
}

/// Chimenea de piedra con caldero; el fuego va aparte.
fn hearth() -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Masonry);
    for s in [-1.0f32, 1.0] {
        for k in 0..4 {
            g.stone(Vec3::new(s * 1.45, 0.38 + 0.72 * k as f32, 0.0), Quat::from_rotation_y(0.08 * (k as f32 * 2.3 + s).sin()), Vec3::new(0.42, 0.35, 0.6), 0.1, mix(hex(0xb8a08c), hex(0xd8c6b2), dice(k + 7)));
        }
    }
    g.tex(Tex::Basalt).block(Vec3::new(0.0, 1.3, -0.45), Vec3::new(1.1, 1.4, 0.1), hex(0x4a3a38));
    g.tex(Tex::Wood).rounded_box(Vec3::new(0.0, 3.05, 0.1), Vec3::new(2.15, 0.17, 0.75), 0.08, OAK);
    g.tex(Tex::Masonry);
    for k in 0..5 {
        let w = 1.55 - 0.13 * k as f32;
        g.stone(Vec3::new(0.0, 3.55 + 0.66 * k as f32, -0.1), Quat::IDENTITY, Vec3::new(w, 0.33, 0.5), 0.12, mix(hex(0xb8a08c), hex(0xd8c6b2), dice(k + 17)));
    }
    // Leña, y un caldero colgado de su cadena.
    for (x, a) in [(-0.35f32, 0.35f32), (0.35, -0.35), (0.0, 0.0)] {
        g.tex(Tex::Bark).capsule(Vec3::new(x - 0.55, 0.16, a), Vec3::new(x + 0.55, 0.2 + a.abs() * 0.5, -a), 0.14, 0.13, hex(0x7a5236));
    }
    g.tex(Tex::Metal).lathe(Vec3::new(0.0, 1.05, 0.0), &[(0.0, 0.0), (0.42, 0.05), (0.62, 0.35), (0.58, 0.68), (0.64, 0.76), (0.54, 0.76), (0.48, 0.6), (0.0, 0.6)], 26, hex(0x4c4a58));
    g.tex(Tex::Plain).disc(Vec3::new(0.0, 1.69, 0.0), 0.52, hex(0x9ac45a));
    g.tex(Tex::Metal).tube(&[Vec3::new(-0.56, 1.75, 0.0), Vec3::new(-0.3, 2.25, 0.0), Vec3::new(0.0, 2.4, 0.0), Vec3::new(0.3, 2.25, 0.0), Vec3::new(0.56, 1.75, 0.0)], 0.035, hex(0x4c4a58)).capsule(Vec3::new(0.0, 2.4, 0.0), Vec3::new(0.0, 3.0, 0.0), 0.03, 0.03, hex(0x4c4a58));
    // En la repisa, tarros con sus tapas de corcho.
    for (x, c) in [(-1.6f32, hex(0x7fc4a8)), (-1.05, hex(0xe08a5a)), (1.5, hex(0x8a9ae0))] {
        g.tex(Tex::Plain).lathe(Vec3::new(x, 3.22, 0.2), &[(0.0, 0.0), (0.2, 0.0), (0.25, 0.2), (0.2, 0.44), (0.14, 0.5), (0.16, 0.56), (0.0, 0.56)], 20, c);
        g.tex(Tex::Wood).cylinder(Vec3::new(x, 3.77, 0.2), 0.14, 0.1, 0.02, OAK);
    }
    g
}

/// Bota del tamaño de un coche, con la caña caída.
fn boot(c: Color) -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Skin).surface(28, 18, true, |u, v| {
        let d = sphere_dir(u, v);
        Vec3::new(d.x * 1.15 + 0.35, 0.5 + d.y * (0.42 + 0.12 * (d.x + 0.3)), d.z * 0.5)
    }, |_, _| c);
    g.tube_tapered(&[Vec3::new(-0.3, 0.45, 0.0), Vec3::new(-0.36, 1.2, 0.0), Vec3::new(-0.3, 1.85, 0.05)], |q| 0.5 + 0.06 * q, c);
    g.tex(Tex::Cloth).torus(Vec3::new(-0.3, 1.9, 0.05), 0.46, 0.13, lighten(c, 0.35)).tex(Tex::Plain).disc(Vec3::new(-0.3, 1.93, 0.05), 0.42, darken(c, 0.65));
    g.tex(Tex::Bark).rounded_box(Vec3::new(0.35, 0.09, 0.0), Vec3::new(1.22, 0.11, 0.54), 0.08, hex(0x4a342a)).rounded_box(Vec3::new(-0.55, 0.05, 0.0), Vec3::new(0.35, 0.18, 0.46), 0.06, hex(0x4a342a));
    for k in 0..4 {
        let y = 0.98 + 0.2 * k as f32;
        g.tex(Tex::Cloth).capsule(Vec3::new(0.15 - 0.02 * k as f32, y, -0.22), Vec3::new(0.15 - 0.02 * k as f32, y + 0.1, 0.22), 0.04, 0.04, CREAM);
    }
    g
}

/// Gata enroscada que también echa la siesta.
fn cat(c: Color) -> Geo {
    let mut g = Geo::new();
    let stripe = move |p: Vec3, _: Vec3| if (p.x * 7.0 + p.z * 2.0).sin() > 0.45 { darken(c, 0.22) } else { c };
    g.tex(Tex::Hair).surface(34, 18, true, |u, v| Vec3::new(0.0, 0.42, 0.0) + sphere_dir(u, v) * Vec3::new(0.95, 0.5, 0.72), stripe);
    let h = Vec3::new(0.62, 0.42, 0.5);
    g.ellipsoid(h, Vec3::new(0.4, 0.34, 0.35), c).ellipsoid(h + Vec3::new(0.06, -0.1, 0.28), Vec3::new(0.18, 0.13, 0.12), lighten(c, 0.6));
    for s in [-1.0f32, 1.0] {
        g.cone(h + Vec3::new(s * 0.22, 0.24, 0.0), 0.14, 0.26, darken(c, 0.1));
        g.tex(Tex::Plain).tube(&[h + Vec3::new(s * 0.16 - 0.08, 0.05, 0.33), h + Vec3::new(s * 0.16, 0.01, 0.36), h + Vec3::new(s * 0.16 + 0.08, 0.05, 0.33)], 0.018, COAL).tex(Tex::Hair);
    }
    g.tex(Tex::Plain).ball(h + Vec3::new(0.06, -0.03, 0.4), 0.045, hex(0xff8a9a));
    let tail: Vec<Vec3> = (0..=12).map(|k| { let a = 2.6 + 3.0 * k as f32 / 12.0; Vec3::new(-a.cos() * 0.98, 0.17, -a.sin() * 0.86) }).collect();
    g.tex(Tex::Hair).tube_tapered(&tail, |q| 0.14 - 0.04 * q, darken(c, 0.12));
    g
}

/// Montón de monedas en cúpula.
fn hoard(g: &mut Geo, at: Vec3, r: f32, n: usize, seed: usize) {
    g.tex(Tex::Metal).ellipsoid_res(at, Vec3::new(r, r * 0.5, r), hex(0xf0ae1a), 26, 10);
    for k in 0..n {
        let (a, d) = (k as f32 * 2.4, (k as f32 / n as f32).sqrt());
        let p = at + Vec3::new(a.cos() * d * r, r * 0.5 * (1.0 - d * d).max(0.0).sqrt() + 0.03, a.sin() * d * r);
        let q = Quat::from_rotation_y(a) * Quat::from_rotation_x(0.9 * d + 0.5 * (dice(k + seed) - 0.5));
        g.append(&coin(), Transform::from_translation(p).with_rotation(q).with_scale(Vec3::splat(0.8)));
    }
}

/// Todo lo que no se mueve, más las llamas, el polvo y la gata.
fn lair(kit: &mut Kit) -> Vec<Entity> {
    let mut kids = vec![kit.scenery("guarida del gigante", 0, || {
        let mut g = Geo::new();
        cave(&mut g);
        // Jergón relleno de paja, con almohadón de rayas.
        g.tex(Tex::Cloth).rounded_box(Vec3::new(-0.2, 0.06, 0.0), Vec3::new(7.8, 0.22, 3.3), 0.18, hex(0xe8d3a2));
        for k in 0..15 {
            let x = -7.6 + 1.05 * k as f32;
            g.capsule(Vec3::new(x, 0.265, -3.1), Vec3::new(x, 0.265, 3.12), 0.035, 0.035, hex(0x86a7c4));
            g.capsule(Vec3::new(x, 0.2, 3.27), Vec3::new(x, 0.02, 3.3), 0.03, 0.03, hex(0x86a7c4));
        }
        for k in 0..46usize {
            let (x, s) = (-7.7 + 15.0 * dice(k), if k % 5 == 0 { -1.0 } else { 1.0f32 });
            let from = Vec3::new(x, 0.08 + 0.1 * dice(k + 9), s * 3.25);
            g.tex(Tex::Leaf).capsule(from, from + Vec3::new(0.5 * dice(k + 3) - 0.25, 0.12 * dice(k + 5) - 0.06, s * (0.18 + 0.2 * dice(k + 7))), 0.025, 0.012, hex(0xf0c65a));
        }
        for (y, r, c) in [(0.62, Vec3::new(1.95, 0.62, 2.35), hex(0xf6ead2)), (1.02, Vec3::new(1.6, 0.5, 1.95), hex(0xf9f0de))] {
            g.tex(Tex::Cloth).surface(40, 22, true, |u, v| {
                let d = sphere_dir(u, v);
                // Esquinas de almohada: cuadrado de cantos redondos.
                let k = 1.0 / (d.x.abs().powi(4) + d.z.abs().powi(4) + d.y.abs().powi(4)).powf(0.25);
                Vec3::new(-6.45, BED + y, 0.0) + d * r * (0.35 + 0.65 * k)
            }, move |p, _| if (p.z * 5.5).sin() > 0.82 { hex(0xd8786a) } else { c });
        }
        // Colcha de retales, a los pies de la cama.
        for i in 0..6usize {
            for j in 0..5usize {
                let (x, z) = (6.75 + 0.42 * i as f32, -3.0 + 0.62 * j as f32);
                let y = |x: f32, z: f32| 0.36 + 0.34 * (x * 2.1 + z * 0.9).sin().powi(2) + 0.2 * (z * 2.6).cos() * (x * 1.7).sin();
                g.tex(Tex::Cloth).surface(5, 5, false, |u, v| { let (a, b) = (x + 0.43 * u, z + 0.63 * (1.0 - v)); Vec3::new(a, y(a, b), b) }, |_, _| [PATCH[(i + 2 * j) % 4], CREAM][(i + j) % 2]);
            }
        }
        // Alfombra redonda bajo el saco.
        for (k, c) in [hex(0xb5485a), CREAM, hex(0x4f8f9a), CREAM, hex(0xe0a04a)].into_iter().enumerate() {
            g.tex(Tex::Cloth).cylinder(Vec3::new(SACK.x, 0.004, SACK.y), 1.5 - 0.27 * k as f32, 0.012 + 0.006 * k as f32, 0.004, c);
        }
        g.append(&porthole(), xyz(3.05, 4.25, -4.75));
        g.append(&hearth(), xyz(7.35, 0.0, -4.35));
        // Estante con lo que necesita un gigante a mano.
        g.tex(Tex::Wood).rounded_box(Vec3::new(-2.2, 3.35, -4.6), Vec3::new(1.9, 0.12, 0.6), 0.05, OAK);
        for s in [-1.0f32, 1.0] {
            g.capsule(Vec3::new(-2.2 + s * 1.5, 3.25, -4.2), Vec3::new(-2.2 + s * 1.5, 2.6, -4.95), 0.09, 0.09, WALNUT);
        }
        let mut mug = Geo::new();
        mug.tex(Tex::Wood).lathe(Vec3::ZERO, &[(0.0, 0.0), (0.42, 0.0), (0.38, 0.95), (0.3, 0.95), (0.3, 0.8), (0.0, 0.8)], 24, OAK);
        mug.tex(Tex::Metal).torus(Vec3::Y * 0.2, 0.41, 0.045, hex(0x8a8f9c)).torus(Vec3::Y * 0.75, 0.4, 0.045, hex(0x8a8f9c));
        mug.tex(Tex::Wood).torus_oriented(Vec3::new(0.5, 0.48, 0.0), Quat::from_rotation_x(PI / 2.0), 0.24, 0.06, OAK);
        mug.tex(Tex::Snow).ellipsoid(Vec3::Y * 0.93, Vec3::new(0.36, 0.16, 0.36), Color::WHITE);
        g.append(&mug, put(-0.85, 3.47, -4.5, 0.4, 1.0));
        // Cofre abierto, monedas por el suelo y setas en los rincones húmedos.
        hoard(&mut g, Vec3::new(8.9, 0.0, 2.5), 0.9, 40, 3);
        hoard(&mut g, Vec3::new(-8.9, 0.0, 1.3), 0.7, 26, 8);
        g.append(&boot(hex(0x9a5a36)), put(9.3, 0.0, -1.5, -0.5, 0.95));
        g.append(&boot(hex(0x9a5a36)), put(10.2, 0.0, -0.3, -0.75, 0.95));
        for k in 0..9usize {
            let (x, z) = ([-9.6, -9.0, -8.3, -10.2, 9.2, 10.4, 4.9, 5.4, 0.7][k], [-1.6, -2.6, -3.4, -0.6, 0.9, 1.4, -4.3, -4.5, -4.6][k]);
            let s = 0.5 + 0.5 * dice(k + 30);
            let mut m = Geo::new();
            m.tex(Tex::Plain).capsule(Vec3::ZERO, Vec3::Y * 0.7, 0.16, 0.12, CREAM).lathe(Vec3::Y * 0.6, &[(0.1, 0.0), (0.48, 0.02), (0.44, 0.2), (0.24, 0.38), (0.0, 0.44)], 22, [hex(0xd8584e), hex(0x8f7ae0), hex(0xe89a4a)][k % 3]);
            for j in 0..5 {
                let a = j as f32 * 1.3;
                m.ball(Vec3::new(a.cos() * 0.3, 0.9, a.sin() * 0.3), 0.06, Color::WHITE);
            }
            g.append(&m, put(x, 0.0, z, k as f32, s * 1.5));
        }
        for k in 0..10usize {
            let (x, z, s) = (-10.5 + 21.0 * dice(k + 2), -4.7 + 0.5 * dice(k), 0.3 + 0.4 * dice(k + 60));
            g.append(&props::rock(mix(hex(0xa8876c), hex(0xc4a488), dice(k + 8)), k as f32), put(x, 0.0, z, k as f32, s));
        }
        // Calcetines puestos a secar en la repisa de la chimenea.
        for (k, x) in [5.75f32, 6.3, 8.75].into_iter().enumerate() {
            let (p, c) = (Vec3::new(x, 2.9, -3.5), [hex(0xd8584e), hex(0x4fa99a), hex(0xe0b04c)][k]);
            g.tex(Tex::Cloth).tube_tapered(&[p, p - Vec3::Y * 0.5, p + Vec3::new(0.08, -0.72, 0.0), p + Vec3::new(0.42, -0.78, 0.0)], |q| 0.15 + 0.03 * (q * 3.0).sin(), c).ball(p + Vec3::new(0.42, -0.78, 0.0), 0.16, lighten(c, 0.5));
            g.torus(p - Vec3::Y * 0.02, 0.13, 0.05, lighten(c, 0.5));
        }
        g
    })];
    flame(kit, Vec3::new(7.35, 0.25, -4.15), 1.15, 900_000.0, &mut kids);
    flame(kit, Vec3::new(6.95, 0.2, -4.0), 0.75, 0.0, &mut kids);
    flame(kit, Vec3::new(7.8, 0.2, -4.0), 0.8, 0.0, &mut kids);
    kids.push(lamp(kit, Vec3::new(3.0, 4.0, -3.2), hex(0xcfeaff), 500_000.0, 9.0));
    let pet = kit.toy(cat(hex(0xf0a052)), put(-7.0, 0.0, 4.0, 0.25, 1.0));
    kit.commands.entity(pet).insert(Doze(Vec3::ONE, 0.6));
    kids.push(pet);
    // Motas de polvo que flotan en la luz.
    kids.extend(flurry(kit, 26, hex(0xffe9b0), Vec3::new(8.0, 6.5, 4.0), 0.12, 0.035));
    kids
}

/// Respira dormido: se hincha y se deshincha.
#[derive(Component)]
struct Doze(Vec3, f32);

/// Saco de arpillera con la boca abierta y el oro asomando.
fn sack_geo() -> Geo {
    let mut g = Geo::new();
    let c = hex(0xc9a066);
    g.tex(Tex::Cloth).surface(40, 20, true, |u, v| {
        let a = -u * TAU;
        let r = 0.5 + 0.32 * (v * PI * 0.92 + 0.25).sin() + 0.035 * (a * 7.0).sin() * v;
        let r = if v < 0.06 { r * (v / 0.06).sqrt() } else { r };
        Vec3::new(a.cos() * r, 1.12 * v, a.sin() * r)
    }, |p, _| if (p.y - 0.55).abs() < 0.09 { hex(0xb5485a) } else { c });
    g.torus(Vec3::Y * 1.12, 0.62, 0.09, lighten(c, 0.2));
    g.tex(Tex::Metal).torus_oriented(Vec3::new(0.0, 0.55, 0.84), Quat::from_rotation_x(PI / 2.0), 0.15, 0.03, GOLD);
    g
}

/// Letra Z de tela, para los ronquidos.
fn zed() -> Geo {
    let mut g = Geo::new();
    let c = Color::WHITE;
    g.tex(Tex::Plain).rounded_box(Vec3::Y * 0.4, Vec3::new(0.38, 0.1, 0.09), 0.06, c).rounded_box(Vec3::NEG_Y * 0.4, Vec3::new(0.38, 0.1, 0.09), 0.06, c);
    g.rounded_box_q(Vec3::ZERO, Quat::from_rotation_z(0.86), Vec3::new(0.46, 0.1, 0.085), 0.06, c);
    g
}

/// Nube del sueño donde vive quien hace de gigante, con sus dos burbujas.
fn dream_cloud(k: &mut Kit) -> Entity {
    let mut g = Geo::new();
    g.tex(Tex::Snow);
    for (x, y, z, r) in [(0.0f32, 0.0f32, 0.0f32, 0.72f32), (-0.78, 0.05, 0.05, 0.55), (0.8, 0.04, 0.05, 0.56), (-0.4, -0.18, 0.4, 0.5), (0.42, -0.18, 0.4, 0.5), (-1.25, -0.06, 0.0, 0.36), (1.28, -0.06, 0.0, 0.36)] {
        g.ellipsoid(Vec3::new(x, y - 0.35, z), Vec3::new(r, r * 0.72, r * 0.8), Color::WHITE);
    }
    g.sphere(Vec3::new(1.15, -0.85, 0.45), 0.17, Color::WHITE).sphere(Vec3::new(1.25, -1.2, 0.7), 0.11, Color::WHITE);
    k.toy(g, Transform::from_translation(DREAM))
}

const DREAM: Vec3 = Vec3::new(-6.7, 4.2, -1.9);

// ---------------------------------------------------------------- Escena

/// Tamaño del grupo al lado del gigante.
const TINY: f32 = 0.7;
const DOTS: usize = 170;
/// Cada cuánto se lo piensa la CPU que hace de gigante y con cuánto adelanto apunta.
const PONDER: [f32; 3] = [0.3, 0.25, 0.12];
const LEAD: [f32; 3] = [0.12, 0.2, 0.35];
/// Lo que dura el desenlace antes del podio.
const CODA: f32 = 3.8;
const CUPS: usize = 8;

#[derive(Resource)]
struct Siesta {
    nap: Nap,
    body: Giant,
    coins: Vec<Entity>,
    cups: Vec<Entity>,
    /// Lunares rojos que se pegan a la piel donde va a caer algo.
    dots: Vec<Entity>,
    lit: usize,
    packs: Vec<Option<Entity>>,
    zeds: [Entity; 3],
    sack: Entity,
    pile: Entity,
    ray: Entity,
    needle: Entity,
    cloud: Entity,
    clock: Entity,
    moth: Entity,
    /// Lo que falta para que la CPU se lo piense otra vez, y para el siguiente soplo de aire.
    wait: f32,
    gust: f32,
    /// Alegría del gigante tras pillar a alguien.
    glee: f32,
    snores: u32,
    ticks: u32,
    /// Lo que está haciendo en sueños.
    mime: Option<(Fit, f32)>,
    bump: f32,
    ended: Option<(f32, bool)>,
    /// Sitio de cada cual en el desenlace, a los lados del saco.
    posts: Vec<Vec2>,
}

pub fn plugin(app: &mut App) {
    install(app, MinigameId::SleepingGiant, setup, play);
    app.add_systems(Update, doze.run_if(in_state(Screen::Minigame)));
}

fn doze(time: Res<Time>, mut q: Query<(&Doze, &mut Transform)>) {
    for (d, mut t) in &mut q {
        let k = 0.035 * (time.elapsed_secs() * TAU * d.1 * 0.5).sin();
        t.scale = d.0 * Vec3::new(1.0 - k * 0.4, 1.0 + k, 1.0 - k * 0.4);
    }
}

/// Piel y pelo de quien hace de gigante, para que se le reconozca.
fn looks(spec: &AvatarSpec) -> (Color, Color) {
    (hex(SKINS[spec.skin as usize % SKINS.len()]), hex(HAIR_COLORS[spec.hair_color as usize % HAIR_COLORS.len()]))
}

fn wind_clock(kit: &mut Kit, kids: &mut Vec<Entity>) -> (Entity, Entity) {
    let at = xyz(-2.95, 4.52, -4.5).with_scale(Vec3::splat(0.36));
    let c = kit.toy(props::clock(), at);
    let h = kit.toy(props::clock_hand(), at);
    kids.extend([c, h]);
    (c, h)
}

fn setup(mut kit: Kit, session: Res<Session>, run: Res<Run>, mut rig: ResMut<CameraRig>) {
    let root = scene_root(&mut kit);
    let (n, solo) = (session.len(), run.solo());
    let nap = Nap::new(n, solo, rand::random());
    let mut kids = lair(&mut kit);
    let (skin, hair) = looks(&session.players[solo].spec);
    let body = giant(&mut kit, skin, hair, mix(PLAYER_COLORS[solo], hex(0x3a3560), 0.16));
    kids.extend(body.all());
    let cloud = dream_cloud(&mut kit);
    kids.push(cloud);
    let pouch = kit.cached("hatillo", || {
        let mut g = Geo::new();
        g.tex(Tex::Cloth).ellipsoid(Vec3::ZERO, Vec3::new(0.34, 0.36, 0.26), hex(0xd9b277)).torus(Vec3::Y * 0.32, 0.15, 0.05, hex(0xb5485a));
        for k in 0..5usize {
            g.append(&coin(), Transform::from_translation(Vec3::new(0.08 * (k as f32 - 2.0), 0.42 + 0.04 * (k % 2) as f32, 0.03 * (k % 3) as f32)).with_rotation(Quat::from_rotation_x(1.0 + 0.4 * k as f32)).with_scale(Vec3::splat(0.5)));
        }
        g
    });
    let toy = kit.mats.toy.clone();
    let mut packs = vec![None; n];
    for i in 0..n {
        let at = if i == solo { Transform::from_translation(DREAM).with_scale(Vec3::splat(0.72)) } else { put(nap.all[i].m.at.x, 0.0, nap.all[i].m.at.y, 0.0, TINY) };
        let e = player(&mut kit, &session, i, at, Anim::Idle);
        name_over(&mut kit, e, i, &session, if i == solo { 1.62 } else { 1.72 });
        if i != solo {
            let p = kit.commands.spawn((Mesh3d(pouch.clone()), MeshMaterial3d(toy.clone()), Transform::from_scale(HIDDEN))).id();
            kit.adopt(e, &[p]);
            packs[i] = Some(p);
        }
        kids.push(e);
    }
    let mut pool = |kit: &mut Kit, n: usize, mesh: Handle<Mesh>, shadow: bool| -> Vec<Entity> {
        let m = kit.mats.toy.clone();
        (0..n).map(|_| {
            let e = kit.commands.spawn((Mesh3d(mesh.clone()), MeshMaterial3d(m.clone()), Transform::from_scale(HIDDEN))).id();
            if !shadow {
                kit.commands.entity(e).insert(NotShadowCaster);
            }
            kids.push(e);
            e
        }).collect()
    };
    let (gold, cup, z) = (kit.cached("moneda del gigante", coin), kit.cached("copa del gigante", goblet), kit.cached("zeta", zed));
    let coins = pool(&mut kit, SLOTS, gold, true);
    let cups = pool(&mut kit, CUPS, cup, true);
    let zeds = pool(&mut kit, 3, z, false);
    let spot = kit.cached("lunar de aviso", || {
        let mut g = Geo::new();
        g.tex(Tex::Lamp).lathe(Vec3::ZERO, &[(1.0, -0.12), (0.92, 0.1), (0.0, 0.14)], 16, hex(0xe00f1f));
        g
    });
    let dots = pool(&mut kit, DOTS, spot, false);
    let sack = kit.toy(sack_geo(), put(SACK.x, 0.02, SACK.y, 0.0, 0.8));
    let mut p = Geo::new();
    hoard(&mut p, Vec3::ZERO, 0.56, 24, 0);
    let pile = kit.toy(p, Transform::from_scale(HIDDEN));
    kit.adopt(sack, &[pile]);
    let light = light_material(&mut kit);
    let ray = kit.geo(beam(hex(0xffdf9a).with_alpha(1.0), 12.0, 1.7), &light, xyz(3.05, 4.3, -4.5));
    kit.commands.entity(ray).insert(NotShadowCaster);
    let mut m = Geo::new();
    m.tex(Tex::Hair).capsule(Vec3::Z * -0.08, Vec3::Z * 0.08, 0.035, 0.03, hex(0x6a5a78));
    for s in [-1.0f32, 1.0] {
        m.tex(Tex::Cloth).ellipsoid_res(Vec3::new(s * 0.13, 0.03, 0.03), Vec3::new(0.12, 0.012, 0.1), hex(0xe6d6f6), 12, 6).ellipsoid_res(Vec3::new(s * 0.1, 0.03, -0.08), Vec3::new(0.08, 0.012, 0.07), hex(0xc6b0e6), 12, 6);
    }
    let moth = kit.toy(m, Transform::IDENTITY);
    kids.extend([sack, ray, moth]);
    let (clock, needle) = wind_clock(&mut kit, &mut kids);
    kit.adopt(root, &kids);
    let pose = nap.pose(0.0);
    pose_giant(&body, &pose, &Act::default(), |e, t| { kit.commands.entity(e).insert(t); });
    let home = (Vec3::new(0.1, 8.5, 15.5), Vec3::new(0.1, 1.5, 0.2), 0.62);
    // De la nariz que ronca, a lo largo de la barriga y hasta el encuadre de juego.
    premiere(&mut kit, &mut rig, &[(Vec3::new(-3.2, 3.6, 6.4), Vec3::new(-5.3, 2.0, 0.4), 0.6), (Vec3::new(1.6, 3.1, 8.6), Vec3::new(-1.6, 1.9, 0.0), 0.66)], home);
    kit.commands.insert_resource(Siesta {
        nap, body, coins, cups, dots, lit: 0, packs, zeds: [zeds[0], zeds[1], zeds[2]], sack, pile, ray, needle, clock, moth, cloud,
        wait: 1.0, gust: 0.0, glee: 0.0, snores: 0, ticks: 0, mime: None, bump: 0.0, ended: None, posts: vec![],
    });
}

/// Mando del gigante, con lo recargada que está cada sacudida.
fn powers(charge: impl Fn(Fit) -> u8) -> Pad {
    Pad::Powers { list: FITS.into_iter().map(|f| Power { label: f.name(), icon: ["soplo", "mano", "barriga", "pie"][f as usize], charge: charge(f) }).collect() }
}

/// El mismo, durante la cuenta atrás.
pub fn resting_pad() -> Pad {
    powers(|_| 100)
}

/// Titular del desenlace: a la derecha y bajo la tira de teclas, donde no tapa ni la cara ni
/// al grupo.
fn headline(kit: &mut Kit, text: &str, color: Color) {
    let e = canvas(&mut kit.commands, 20, |p| {
        p.spawn((centered(at(770.0, 172.0, 500.0, 100.0)), Spring::from(0.35))).with_children(|p| stroked(p, text, Stroke::hero(50.0, color)));
    });
    kit.commands.entity(e).insert((Ttl(CODA), SceneRoot));
}

/// Reparte el desenlace: en arco a los dos lados del saco, cada cual al hueco que le pilla más
/// cerca, para que nadie se cruce ni quede detrás de nadie.
fn posts(nap: &Nap) -> Vec<Vec2> {
    let mut who: Vec<usize> = nap.thieves().collect();
    who.sort_by(|a, b| nap.all[*a].m.at.x.total_cmp(&nap.all[*b].m.at.x));
    let left = who.len().div_ceil(2);
    let mut out = vec![SACK; nap.all.len()];
    for (k, i) in who.into_iter().enumerate() {
        // Hueco contado desde el saco: 0 es el más cercano.
        let (side, j) = if k < left { (-1.0, left - 1 - k) } else { (1.0, k - left) };
        out[i] = SACK + Vec2::new(side * (1.45 + 0.8 * j as f32), 0.5 - 0.05 * j as f32);
    }
    out
}

/// Puntos con los que se dibuja en la piel la zona de una sacudida.
fn stain(s: &Shake) -> Vec<Vec2> {
    const GAP: f32 = 0.47;
    let mut v = vec![];
    for i in -11..=15 {
        for j in -5..=8 {
            let p = Vec2::new(i as f32 * GAP + if j % 2 == 0 { 0.0 } else { GAP / 2.0 }, j as f32 * GAP * 0.9);
            if s.depth(p) > 0.1 && p.y > -2.1 {
                v.push(p);
            }
        }
    }
    v
}

/// Dónde queda la boca, en el mundo.
fn lips(head: &Transform) -> Vec3 {
    head.transform_point(Vec3::new(0.0, -0.72, 1.15))
}

fn play(mut kit: Kit, mut table: Table, mut s: ResMut<Siesta>, mut actors: Query<(&Actor, &mut Transform, &mut AvatarAnim)>, mut tf: Query<&mut Transform, Without<Actor>>) {
    let s = &mut *s;
    let (n, t, dt, level, solo) = (table.n(), table.t(), table.dt(), table.level(), s.nap.solo);
    let live = s.ended.is_none();
    let clock = s.ended.map_or(t, |e| e.0);
    let mut pushed = None;
    if live {
        if table.bot(solo) {
            table.picked();
            s.wait -= dt;
            if s.wait <= 0.0 {
                s.wait = by_level(level, PONDER) * (0.6 + 0.8 * rand::random::<f32>());
                pushed = s.nap.dream(level).map(|f| (f, by_level(level, LEAD)));
            }
        } else if let Some((_, k)) = table.picked().into_iter().find(|p| p.0 == solo && p.1 < 4) {
            pushed = Some((FITS[k as usize], 0.2));
        }
        if let Some((f, lead)) = pushed && s.nap.press(f, lead) {
            s.mime = Some((f, 0.0));
            sfx(&mut kit.commands, match f { Fit::Snore => Sfx::Snore, Fit::Slap => Sfx::Whoosh, Fit::Belly => Sfx::Volcano, Fit::Kick => Sfx::Skid });
        }
    }
    // Al acabar, el grupo corre junto al saco: a celebrarlo o a temblar.
    let sticks: Vec<Vec2> = (0..n)
        .map(|i| match s.ended {
            _ if i == solo => Vec2::ZERO,
            Some(_) => seek(s.nap.all[i].m.at, s.posts[i]),
            None if table.bot(i) => s.nap.steal(i, t, level),
            None => table.stick(i),
        })
        .collect();
    let ev = s.nap.step(&sticks, clock, dt);
    let pose = s.nap.pose(t);
    for k in &ev.strikes {
        match k.fit {
            Fit::Slap => {
                let p = Vec3::new(k.at.x, pose.height(k.at) + 0.2, k.at.y);
                smoke(&mut kit, p, hex(0xfff0d8), 0.9);
                sfx(&mut kit.commands, Sfx::Quake);
                table.rig.shake = 0.16;
            }
            Fit::Belly => {
                for a in 0..6 {
                    let d = Vec2::from_angle(a as f32 / 6.0 * TAU);
                    burst(&mut kit, Vec3::new(BELLY.x + 1.6 * d.x, 2.4, 1.3 * d.y), hex(0xfff0d8), 5, 0.16, 3.4);
                }
                sfx(&mut kit.commands, Sfx::Bonk);
                table.rig.shake = 0.14;
            }
            Fit::Kick => {
                smoke(&mut kit, Vec3::new(5.6, 1.0, k.lane()), hex(0xf0c65a), 0.8);
                sfx(&mut kit.commands, Sfx::Quake);
                table.rig.shake = 0.12;
            }
            Fit::Snore => sfx(&mut kit.commands, Sfx::Wind),
        }
    }
    for i in &ev.hit {
        let p = Vec3::new(s.nap.all[*i].m.at.x, s.nap.all[*i].y + 1.2, s.nap.all[*i].m.at.y);
        burst(&mut kit, p, hex(0xffd23f), 9, 0.13, 3.6);
        jolt(&mut kit, *i);
        sfx(&mut kit.commands, Sfx::Hop);
        s.glee = 1.6;
    }
    if !ev.hit.is_empty() {
        jolt(&mut kit, solo);
        if ev.hit.len() > 1 {
            pop_text(&mut kit, DREAM + Vec3::new(1.7, 0.5, 0.5), &format!("¡{} de golpe!", ev.hit.len()), 34.0, accent(solo), 1.3);
        }
    }
    for i in &ev.landed {
        smoke(&mut kit, Vec3::new(s.nap.all[*i].m.at.x, 0.15, s.nap.all[*i].m.at.y), hex(0xe8d3b2), 0.45);
        sfx(&mut kit.commands, Sfx::Land);
    }
    for (i, v) in &ev.picked {
        let a = &s.nap.all[*i];
        burst(&mut kit, Vec3::new(a.m.at.x, a.y + 0.6, a.m.at.y), hex(0xffe58a), if *v > 1 { 9 } else { 4 }, 0.08, 2.2);
        sfx(&mut kit.commands, Sfx::Coin);
    }
    let gold = kit.cached("moneda del gigante", coin);
    let toy = kit.mats.toy.clone();
    for (i, v) in &ev.banked {
        let a = &s.nap.all[*i];
        let from = Vec3::new(a.m.at.x, a.y + 0.9, a.m.at.y);
        for k in 0..*v {
            let jit = Vec3::new(0.12 * (k % 3) as f32 - 0.12, 0.1 * k as f32, 0.08 * (k % 2) as f32);
            let toss = Toss { from: from + jit, to: Vec3::new(SACK.x, 1.25, SACK.y), height: 0.9 + 0.12 * k as f32, spin: Vec3::new(9.0, 3.0, 5.0), t: -0.05 * k as f32, seconds: 0.42, vanish: true };
            let e = kit.commands.spawn((Mesh3d(gold.clone()), MeshMaterial3d(toy.clone()), Transform::from_translation(from + jit).with_scale(Vec3::splat(0.8)), toss)).id();
            loose(&mut kit, e);
        }
        pop_text(&mut kit, Vec3::new(SACK.x, 2.0, SACK.y + 0.4), &format!("+{v}"), 34.0, accent(*i), 0.9);
        s.bump = 1.0;
        sfx(&mut kit.commands, Sfx::Good);
    }
    // Lo que hace el cuerpo ahora mismo.
    let mut act = Act { t, wake: s.ended.map_or(0.0, |(e, won)| if won { ((t - e) / 0.55).min(1.0) } else { 0.0 }), ..default() };
    s.glee = (s.glee - dt).max(0.0);
    act.glad = (s.glee / 0.5).min(1.0);
    if matches!(s.ended, Some((_, false))) {
        act.glad = 1.0;
    }
    let mut stains = vec![];
    for k in &s.nap.shakes {
        let (c, a) = (k.charge(), k.after());
        match k.fit {
            Fit::Snore if a < 0.0 => act.inhale = c,
            Fit::Snore => (act.inhale, act.blow) = ((1.0 - a / 0.12).max(0.0), (a / 0.1).min(1.0) * (1.0 - smooth((a - k.fit.bite()) / 0.4))),
            Fit::Slap => act.slap[k.side] = Some((Vec3::new(k.at.x, pose.height(k.at), k.at.y), c, a)),
            _ => {}
        }
        // El aviso late cada vez más deprisa y se queda un instante después del golpe.
        if a < 0.06 && live {
            let beat = 0.88 + 0.12 * (k.t * (16.0 + 22.0 * c)).sin();
            stains.push((stain(k), (0.09 + 0.11 * smooth(c)) * beat));
        }
    }
    let mut set = |e: Entity, to: Transform| if let Ok(mut p) = tf.get_mut(e) { *p = to };
    let mut head = Transform::IDENTITY;
    pose_giant(&s.body, &pose, &act, |e, to| {
        if e == s.body.head {
            head = to;
        }
        set(e, to);
    });
    let mouth = lips(&head);
    // Soplo: primero se lleva el aire hacia la boca y luego lo suelta todo.
    s.gust -= dt;
    if s.gust <= 0.0 && (act.inhale > 0.1 || act.blow > 0.3) {
        s.gust = if act.blow > 0.3 { 0.022 } else { 0.05 };
        let (ball, white) = (kit.ball(), kit.paint(hex(0xf4fbff), true));
        let r = rand::random::<f32>;
        let x = 1.6 * r() + if act.blow > 0.3 { 0.6 } else { -3.0 };
        let far = Vec3::new(x, 0.0, (r() * 2.0 - 1.0) * breath(x));
        let far = Vec3::new(far.x, pose.height(Vec2::new(far.x, far.z)) + 0.2 + 0.9 * r(), far.z);
        let (from, to, seconds, size) = if act.blow > 0.3 { (mouth, far + Vec3::X * 1.2, 0.34, 0.1 + 0.16 * r()) } else { (far, mouth, 0.4, 0.05 + 0.05 * r()) };
        let e = kit.commands.spawn((Mesh3d(ball), MeshMaterial3d(white), Transform::from_translation(from).with_scale(Vec3::splat(size)), Toss { from, to, height: 0.15, spin: Vec3::ZERO, t: 0.0, seconds, vanish: true }, NotShadowCaster)).id();
        loose(&mut kit, e);
    }
    // Lunares de aviso, pegados a la piel aunque se mueva.
    let mut used = 0;
    for (points, r) in &stains {
        for p in points {
            if used < s.dots.len() {
                let up = pose.normal(*p);
                set(s.dots[used], Transform::from_xyz(p.x, pose.height(*p), p.y).with_translation(Vec3::new(p.x, pose.height(*p), p.y) + up * 0.05).with_rotation(Quat::from_rotation_arc(Vec3::Y, up)).with_scale(Vec3::splat(*r)));
                used += 1;
            }
        }
    }
    for e in s.dots.iter().take(s.lit).skip(used) {
        set(*e, Transform::from_scale(HIDDEN));
    }
    s.lit = used;
    // Monedas y copas: giran sobre el cuerpo y saltan con él.
    let mut goblets = s.cups.iter();
    for (k, l) in s.nap.loot.iter().enumerate() {
        let mut to = Transform::from_scale(HIDDEN);
        if l.worth > 0 {
            let y = pose.height(l.at);
            let fly = 1.0 - l.air / l.air_for.max(0.01);
            let ground = Vec3::new(l.at.x, y + if l.worth == 3 { 0.12 } else { 0.36 } + 0.05 * (t * 2.6 + k as f32).sin(), l.at.y);
            let at = if l.air > 0.0 { l.from.lerp(ground, fly) + Vec3::Y * 1.5 * 4.0 * fly * (1.0 - fly) } else { ground };
            let spin = t * 2.2 + k as f32 * 1.7;
            to = Transform::from_translation(at);
            if l.worth == 3 {
                to = to.with_rotation(Quat::from_rotation_y(spin)).with_scale(Vec3::splat(0.95));
                if let Some(c) = goblets.next() {
                    set(*c, to);
                }
                to.scale = HIDDEN;
            } else {
                to = to.with_rotation(Quat::from_rotation_y(spin) * Quat::from_rotation_x(PI / 2.0)).with_scale(Vec3::splat(0.92));
            }
        }
        set(s.coins[k], to);
    }
    goblets.for_each(|c| set(*c, Transform::from_scale(HIDDEN)));
    // El saco engorda y da un bote con cada entrega.
    let share = (s.nap.sack as f32 / s.nap.goal as f32).min(1.0);
    s.bump = (s.bump - 3.0 * dt).max(0.0);
    let jump = 0.12 * s.bump * (s.bump * 14.0).sin();
    set(s.sack, put(SACK.x, 0.02, SACK.y, 0.0, 0.0).with_scale((0.74 + 0.4 * share) * Vec3::new(1.0 + jump, 1.0 - jump, 1.0 + jump)));
    set(s.pile, Transform::from_xyz(0.0, 0.78 + 0.34 * share, 0.0).with_scale(if s.nap.sack == 0 { HIDDEN } else { Vec3::new(1.0, 0.6 + 0.9 * share, 1.0) }));
    for (i, p) in s.packs.iter().enumerate() {
        let load = s.nap.all[i].load() as f32;
        if let Some(p) = p {
            set(*p, Transform::from_xyz(0.0, 1.0, -0.3 - 0.03 * load).with_scale(if load == 0.0 { HIDDEN } else { Vec3::splat(0.62 + 0.13 * load) }));
        }
    }
    // Zetas que suben de la nariz mientras ronca tranquilo.
    let calm = act.inhale == 0.0 && act.blow < 0.05 && act.wake == 0.0;
    for (k, e) in s.zeds.iter().enumerate() {
        let q = (t * 0.34 + k as f32 / 3.0).fract();
        let at = mouth + Vec3::new(0.2 + 1.5 * q + 0.18 * (q * 9.0).sin(), 0.6 + 2.6 * q, 0.2);
        let size = (q * 6.0).min(1.0) * ((1.0 - q) * 4.0).min(1.0) * (0.42 + 0.4 * q) * f32::from(calm);
        set(*e, Transform::from_translation(at).with_rotation(Quat::from_rotation_z(0.25 * (t * 1.4 + k as f32 * 2.0).sin() - 0.1)).with_scale(Vec3::splat(size.max(1e-3))));
    }
    // El rayo de sol busca la cara: cuando la alcance, se acabó la siesta.
    let window = Vec3::new(3.05, 4.3, -4.5);
    let dawn = (clock / LIMIT).min(1.0);
    let aim = Vec3::new(4.6, 0.6, 1.6).lerp(HEAD + Vec3::new(0.6, 0.4, 0.6), dawn);
    set(s.ray, Transform::from_translation(window).with_rotation(Quat::from_rotation_arc(Vec3::NEG_Y, (aim - window).normalize())));
    let ring = if matches!(s.ended, Some((_, true))) { 0.22 * (t * 60.0).sin() } else if LIMIT - clock < 5.0 && live { 0.03 * (t * 40.0).sin() } else { 0.0 };
    let base = xyz(-2.95, 4.52, -4.5).with_scale(Vec3::splat(0.36)).with_rotation(Quat::from_rotation_z(ring));
    set(s.clock, base);
    set(s.needle, base * Transform::from_xyz(0.0, 0.0, 0.52).with_rotation(Quat::from_rotation_z(-dawn * TAU)));
    if matches!(s.ended, Some((_, true))) {
        set(s.cloud, Transform::from_scale(HIDDEN));
    }
    // La polilla que le hace arrugar la nariz.
    let near = pulse(t % 6.3, 1.4, 1.9);
    let nose = head.transform_point(Vec3::new(0.0, 0.0, 1.5));
    let loop_at = nose + Vec3::new(1.0 * (t * 1.3).sin() + 0.8, 1.2 + 0.4 * (t * 2.1).sin(), 0.8 * (t * 1.7).cos()).lerp(Vec3::new(0.16 * (t * 7.0).sin(), 0.14, 0.1), near);
    set(s.moth, Transform::from_translation(loop_at).with_rotation(Quat::from_rotation_y(t * 1.3)).with_scale(Vec3::new(1.5 * (0.45 + 0.55 * (t * 30.0).sin().abs()), 1.5, 1.5)));

    // El ronquido de fondo, con cada bocanada; y el reloj, en los últimos segundos.
    let breaths = (t * 1.75 / TAU + 0.25) as u32;
    if breaths != s.snores && calm && live {
        s.snores = breaths;
        sfx(&mut kit.commands, Sfx::Snore);
    }
    let left = (LIMIT - clock).max(0.0);
    if live && left < 5.0 && left.ceil() as u32 != s.ticks {
        s.ticks = left.ceil() as u32;
        sfx(&mut kit.commands, Sfx::Tick);
    }
    if live && let Some(won) = s.nap.over(t) {
        s.ended = Some((t, won));
        s.posts = posts(&s.nap);
        s.nap.awake = won;
        s.nap.shakes.clear();
        if won {
            headline(&mut kit, "¡Se ha despertado!", accent(solo));
            // El sueño se esfuma y quien lo soñaba aparece encima de la barriga.
            smoke(&mut kit, DREAM, Color::WHITE, 1.2);
            sfx(&mut kit.commands, Sfx::Bell);
            sfx(&mut kit.commands, Sfx::Volcano);
            table.rig.shake = 0.2;
            (0..n).for_each(|i| jolt(&mut kit, i));
        } else {
            headline(&mut kit, "¡Saco lleno!", hex(0xffc21f));
            hooray(&mut kit, Vec3::new(SACK.x, 2.4, SACK.y));
        }
        // En el mismo plano: la cara del gigante, su sueño y todo el grupo por encima del marcador.
        table.rig.speed = 2.4;
        table.rig.aim(Vec3::new(-0.6, 5.6, 15.0), Vec3::new(-1.0, 1.6, 0.8), 0.62);
    }
    if let Some(m) = &mut s.mime {
        m.1 += dt;
        if m.1 > m.0.warn() + 0.9 {
            s.mime = None;
        }
    }
    let ended = s.ended;
    for (a, mut p, mut anim) in &mut actors {
        let i = a.0;
        if i == solo {
            // En su sueño, encima de la nube, hace lo mismo que el gigante.
            p.translation = DREAM + Vec3::new(0.0, 0.08 + 0.06 * (t * 1.3).sin(), 0.2);
            p.rotation = Quat::from_rotation_y(0.35);
            if matches!(ended, Some((_, true))) {
                let crest = Vec2::new(-0.75, 0.3);
                p.translation = Vec3::new(crest.x, pose.height(crest), crest.y);
                p.rotation = Quat::IDENTITY;
            }
            anim.eyes = if ended.is_some() || s.mime.is_some() || s.glee > 0.0 { None } else { Some(false) };
            anim.play(match (ended, s.mime) {
                (Some((_, true)), _) => Anim::Party,
                (Some(_), _) => Anim::Sad,
                (_, Some((Fit::Slap, _))) => Anim::Chop,
                (_, Some((Fit::Kick, _))) => Anim::Run,
                (_, Some((Fit::Snore, _))) => Anim::Aim,
                (_, Some((Fit::Belly, _))) => Anim::Jump,
                _ if s.glee > 0.0 => Anim::Cheer,
                _ => Anim::Idle,
            });
            continue;
        }
        let r = &s.nap.all[i];
        if let Some(f) = &r.fly {
            p.translation = Vec3::new(r.m.at.x, r.y, r.m.at.y);
            p.rotation = Quat::from_rotation_y(r.m.face + 7.0 * f.t) * Quat::from_rotation_x(-0.6);
            anim.play(Anim::Tumble);
            continue;
        }
        r.m.pose(&mut p, &mut anim, r.y);
        // Se inclina con la cuesta, y si es muy empinada, trepa.
        let up = pose.normal(r.m.at);
        let ahead = Vec2::new(r.m.face.sin(), r.m.face.cos());
        let grade = -Vec2::new(up.x, up.z).dot(ahead) / up.y.max(0.1);
        let climbing = grade > 1.15 && r.m.vel.length() > 0.5;
        if climbing {
            anim.play(Anim::Climb);
        }
        let lean = Quat::from_rotation_arc(Vec3::Y, Vec3::Y.lerp(up, if climbing { 0.2 } else { 0.4 }).normalize());
        p.rotation = lean * p.rotation;
        anim.speed = if r.load() >= 5 { 0.85 } else { 1.05 };
        match ended {
            Some((_, false)) if r.m.vel.length() < 0.6 => {
                p.rotation = Quat::IDENTITY;
                anim.play(Anim::Party);
            }
            Some((_, true)) if r.m.vel.length() < 0.6 => {
                // De reojo al gigante, sin dar la espalda a la cámara.
                p.rotation = Quat::from_rotation_y(-0.95);
                anim.play(Anim::Fright);
            }
            _ => {}
        }
    }

    let (sack, goal) = (s.nap.sack, s.nap.goal);
    table.clock(format!("Saco: {} de {goal}  ·  {} s", sack.min(goal), left.ceil()));
    table.score(solo, format!("Faltan {}", goal.saturating_sub(sack)));
    let powers = powers(|f| (s.nap.ready(f) * 10.0) as u8 * 10);
    let text = if s.nap.shakes.iter().any(|k| k.after() < 0.0) { "¡Ahí va!" } else if s.nap.tired > 1.6 { "Te pesa el sueño: si encadenas sacudidas, se recargan más despacio" } else { "Espera a tenerlos encima. ¡Encadenar sacudidas cansa!" };
    table.pad(solo, text, ended.is_none(), powers);
    for i in (0..n).filter(|i| *i != solo) {
        let r = &s.nap.all[i];
        let load = r.load();
        table.score(i, if r.fly.is_some() { "¡Aaah!".into() } else if load > 0 { format!("Lleva {load}") } else { format!("{} al saco", r.banked) });
        let text = if r.fly.is_some() {
            "¡A volar!".to_string()
        } else if load >= CARRY {
            "¡Vas hasta arriba! Corre al saco".into()
        } else if load > 0 {
            format!("Llevas {load} de {CARRY}. Si te pillan, las pierdes")
        } else {
            "¡A por monedas! Huye de los lunares rojos".into()
        };
        table.joystick(i, text, ended.is_none(), None);
    }
    if let Some((_, won)) = ended.filter(|e| t > e.0 + CODA) {
        for i in (0..n).filter(|i| *i != solo) {
            table.record(i, s.nap.all[i].banked as f32);
        }
        let mine: Vec<u32> = s.nap.all.iter().map(|a| a.banked).collect();
        let alone = if won { format!("Faltaron {} monedas", goal - sack) } else { "Se quedó sin tesoro".into() };
        let out = versus(n, solo, won, alone, |i| if mine[i] == 1 { "1 moneda".into() } else { format!("{} monedas", mine[i]) });
        table.run.finish(out);
    }
}

/// Para las capturas: fuerza una sacudida (0 a 3), el saco lleno (4) o el despertar (5).
#[cfg(test)]
pub fn rehearse(world: &mut World, k: usize) {
    let end = world.resource::<Run>().t.max(LIMIT);
    let mut s = world.resource_mut::<Siesta>();
    match k {
        0..4 => {
            s.nap.shakes.clear();
            s.nap.rest = [0.0; 4];
            s.nap.press(FITS[k], 0.2);
            s.mime = Some((FITS[k], 0.0));
        }
        4 => s.nap.sack = s.nap.goal,
        _ => world.resource_mut::<Run>().t = end,
    }
}

pub fn miniature(kit: &mut Kit, kids: &mut Vec<Entity>) -> (Vec3, Vec3, f32, Color) {
    kids.extend(lair(kit));
    let body = giant(kit, hex(SKINS[1]), hex(0xb5562c), hex(0x3f8f86));
    kids.extend(body.all());
    let act = Act { t: 1.35, slap: [Some((Vec3::new(-0.2, 3.6, 0.4), 0.6, -0.3)), None], ..default() };
    let pose = Pose { belly: 1.02, chest: 1.0, legs: [LEG_REST; 2], arm: false };
    pose_giant(&body, &pose, &act, |e, t| { kit.commands.entity(e).insert(t); });
    let gold = kit.cached("moneda del gigante", coin);
    let toy = kit.mats.toy.clone();
    for (k, (x, z)) in [(-3.1f32, 1.0f32), (-2.2, 0.2), (0.6, 1.1), (1.2, 0.0), (2.6, 1.0), (0.2, -0.6), (-1.6, 1.6)].into_iter().enumerate() {
        let at = Vec3::new(x, pose.height(Vec2::new(x, z)) + 0.42, z);
        kids.push(kit.commands.spawn((Mesh3d(gold.clone()), MeshMaterial3d(toy.clone()), Transform::from_translation(at).with_rotation(Quat::from_rotation_y(0.5 * k as f32 - 1.0) * Quat::from_rotation_x(PI / 2.0)).with_scale(Vec3::splat(1.15)))).id());
    }
    for (i, (x, z, yaw, anim)) in [(0.2f32, 1.0f32, 0.9f32, Anim::Fright), (3.7, 1.0, 0.7, Anim::Run), (2.0, 1.0, 1.0, Anim::Run)].into_iter().enumerate() {
        let y = pose.height(Vec2::new(x, z));
        kids.push(kit.avatar_playing(&dressed([0, 3, 2][i], [0, 5, 1][i]), put(x, y, z, yaw, 0.95), anim, 0.3 + i as f32 * 0.4));
    }
    let z = kit.cached("zeta", zed);
    for (k, s) in [0.45f32, 0.62, 0.8].into_iter().enumerate() {
        let at = Vec3::new(-3.9 + 0.55 * k as f32, 3.3 + 0.75 * k as f32, 0.9);
        kids.push(kit.commands.spawn((Mesh3d(z.clone()), MeshMaterial3d(toy.clone()), Transform::from_translation(at).with_rotation(Quat::from_rotation_z(0.2 - 0.2 * k as f32)).with_scale(Vec3::splat(s)))).id());
    }
    (Vec3::new(-1.0, 5.6, 12.4), Vec3::new(-1.9, 2.5, 0.0), 0.6, hex(0xe8c49a))
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 1.0 / 30.0;

    #[derive(Clone, Copy, Debug, PartialEq)]
    enum Alone {
        Bot(Difficulty),
        /// Aporrea los cuatro botones sin mirar.
        Masher,
        /// Una al azar cada tantos segundos, sin mirar tampoco.
        Beat(f32),
        /// Siempre la misma, en cuanto se carga.
        Same(Fit),
        Idle,
    }

    /// Una partida entera: si gana el gigante, cuánto dura y si el grupo iba perdiendo a la mitad.
    fn game(n: usize, alone: Alone, group: Difficulty, seed: u32) -> (bool, f32, bool) {
        let mut nap = Nap::new(n, 0, seed.wrapping_mul(7919) + 13);
        let (mut t, mut wait, mut behind) = (0.0f32, 0.8f32, false);
        let mut r = seed.wrapping_mul(48_271) | 1;
        let mut roll = || {
            r = r.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (r >> 8) as f32 / (1u32 << 24) as f32
        };
        loop {
            if let Some(won) = nap.over(t) {
                return (won, t, behind);
            }
            if t < LIMIT * 0.5 {
                behind = (nap.sack as f32) < nap.goal as f32 * 0.45;
            }
            match alone {
                Alone::Bot(level) => {
                    wait -= DT;
                    if wait <= 0.0 {
                        wait = by_level(level, PONDER) * (0.6 + 0.8 * roll());
                        if let Some(f) = nap.dream(level) {
                            nap.press(f, by_level(level, LEAD));
                        }
                    }
                }
                Alone::Masher => FITS.into_iter().for_each(|f| { nap.press(f, 0.0); }),
                Alone::Beat(every) => {
                    wait -= DT;
                    if wait <= 0.0 {
                        wait = every;
                        nap.press(FITS[(roll() * 4.0) as usize % 4], 0.2);
                    }
                }
                Alone::Same(f) => {
                    nap.press(f, 0.2);
                }
                Alone::Idle => {}
            }
            let sticks: Vec<Vec2> = (0..n).map(|i| if i == 0 { Vec2::ZERO } else { nap.steal(i, t, group) }).collect();
            nap.step(&sticks, t, DT);
            t += DT;
        }
    }

    /// Victorias del gigante, en tanto por ciento. Semillas fijas: siempre las mismas partidas.
    fn wins(n: usize, alone: Alone, group: Difficulty, games: u32) -> u32 {
        (1..=games).filter(|s| game(n, alone, group, *s).0).count() as u32 * 100 / games
    }

    const LEVELS: [Difficulty; 3] = [Difficulty::Easy, Difficulty::Medium, Difficulty::Hard];
    const CROWDS: [usize; 4] = [2, 3, 5, 8];

    #[test]
    fn an_even_match_can_go_either_way() {
        std::thread::scope(|s| {
            for n in CROWDS {
                s.spawn(move || {
                    for level in LEVELS {
                        let w = wins(n, Alone::Bot(level), level, 400);
                        assert!((35..=65).contains(&w), "{level:?} con {n}: el gigante gana el {w} %");
                    }
                });
            }
        });
    }

    #[test]
    fn mashing_never_wins() {
        std::thread::scope(|s| {
            for n in CROWDS {
                s.spawn(move || {
                    for level in LEVELS {
                        let w = wins(n, Alone::Masher, level, 400);
                        assert!(w < 35, "aporrear contra {level:?} con {n}: {w} %");
                    }
                    for blind in [Alone::Beat(0.7), Alone::Beat(1.5), Alone::Same(Fit::Snore), Alone::Same(Fit::Slap), Alone::Same(Fit::Belly), Alone::Same(Fit::Kick)] {
                        let w = wins(n, blind, Difficulty::Easy, 150);
                        assert!(w < 35, "{blind:?} con {n}: {w} %");
                    }
                });
            }
        });
    }

    #[test]
    fn skill_beats_luck() {
        for n in CROWDS {
            assert!(wins(n, Alone::Bot(Difficulty::Hard), Difficulty::Easy, 100) >= 70, "un gigante difícil gana a novatos ({n})");
            assert!(wins(n, Alone::Bot(Difficulty::Easy), Difficulty::Hard, 100) <= 25, "un gigante novato pierde con los difíciles ({n})");
            assert_eq!(wins(n, Alone::Idle, Difficulty::Easy, 20), 0, "sin sacudidas, el saco se llena ({n})");
        }
    }

    #[test]
    fn chaining_shakes_slows_the_recharge() {
        let mut nap = Nap::new(5, 0, 7);
        nap.rest = [0.0; 4];
        nap.press(Fit::Kick, 0.0);
        let fresh = nap.full[Fit::Kick as usize];
        nap.rest = [0.0; 4];
        nap.press(Fit::Kick, 0.0);
        assert!(nap.full[Fit::Kick as usize] > fresh * 1.2);
        for k in 0..180 {
            nap.step(&[Vec2::ZERO; 5], k as f32 * DT, DT);
        }
        nap.rest = [0.0; 4];
        nap.press(Fit::Kick, 0.0);
        assert!((nap.full[Fit::Kick as usize] - fresh).abs() < 0.01, "con un respiro, como al principio");
    }

    /// Vaya como vaya la partida, todo el grupo llega a su sitio antes de que corte la escena.
    #[test]
    fn everybody_reaches_the_sack_before_the_cut() {
        for n in 2..=8 {
            for (x, z) in [(-4.6, -1.6), (-1.0, 0.0), (3.0, -1.6), (6.9, -1.6), (6.9, 4.4), (-4.6, 4.4)] {
                let mut nap = Nap::new(n, 0, 11);
                for i in 1..n {
                    nap.all[i].m.at = Vec2::new(x, z + 0.05 * i as f32);
                }
                let to = posts(&nap);
                assert!((1..n).all(|i| (1..i).all(|j| (to[i].x - to[j].x).abs() > 0.7)), "nadie detrás de nadie");
                let mut t = 0.0;
                while t < CODA - 0.8 {
                    let sticks: Vec<Vec2> = (0..n).map(|i| if i == 0 { Vec2::ZERO } else { seek(nap.all[i].m.at, to[i]) }).collect();
                    nap.step(&sticks, LIMIT, DT);
                    t += DT;
                }
                for i in 1..n {
                    let off = nap.all[i].m.at.distance(to[i]);
                    assert!(off < 0.4, "{n} jugadores, desde ({x}, {z}): el {i} se queda a {off}");
                    assert!(nap.all[i].y < 0.1, "{n} jugadores: el {i} acaba con los pies a {}", nap.all[i].y);
                }
            }
        }
    }

    #[test]
    fn every_game_ends_in_time_and_can_be_turned_around() {
        let all: Vec<_> = (1..=120).map(|s| game(5, Alone::Bot(Difficulty::Medium), Difficulty::Medium, s)).collect();
        assert!(all.iter().all(|g| g.1 <= LIMIT + 2.0 * DT));
        assert!(all.iter().any(|g| g.2 && !g.0), "se puede remontar");
        assert!(all.iter().any(|g| !g.2 && g.0), "y también se puede perder yendo por delante");
    }

    #[test]
    fn every_shake_warns_before_it_bites_and_has_to_recharge() {
        for f in FITS {
            assert!(f.warn() >= 0.7, "{}: hay que poder verla venir", f.name());
            let mut nap = Nap::new(3, 0, 5);
            nap.rest = [0.0; 4];
            assert!(nap.press(f, 0.0));
            assert!(!nap.press(f, 0.0), "todavía no se ha recargado");
            // Alguien justo en el centro: a salvo mientras dura el aviso, y por los aires después.
            let spot = match f {
                Fit::Slap => nap.shakes[0].at,
                Fit::Snore => Vec2::new(0.0, 0.0),
                Fit::Belly => Vec2::new(BELLY.x, 0.0),
                Fit::Kick => Vec2::new(3.6, nap.shakes[0].lane()),
            };
            let mut t = 0.0;
            let mut hit = None;
            while t < 2.5 && hit.is_none() {
                if nap.all[1].fly.is_none() {
                    nap.all[1].m.at = spot;
                    nap.all[1].coins = 3;
                }
                nap.step(&[Vec2::ZERO; 3], t, DT);
                t += DT;
                if nap.all[1].fly.is_some() {
                    hit = Some(t);
                }
            }
            let hit = hit.unwrap_or_else(|| panic!("{} no alcanza a nadie", f.name()));
            assert!(hit >= f.warn() - DT && hit < f.warn() + 0.5, "{}: a los {hit} s", f.name());
            assert_eq!(nap.all[1].load(), 0, "se le cae todo");
        }
    }

    #[test]
    fn the_body_underfoot_is_smooth_and_moves_with_the_shakes() {
        let mut nap = Nap::new(4, 0, 9);
        let calm = nap.pose(0.0);
        assert!(calm.height(Vec2::new(BELLY.x, 0.0)) > 2.3, "la barriga es la cumbre");
        assert!(calm.height(SACK) < 0.1, "el saco está en el suelo");
        for i in 0..60 {
            for j in 0..40 {
                let p = Vec2::new(LOW.x + 0.2 * i as f32, LOW.y + 0.16 * j as f32);
                let n = calm.normal(p);
                assert!(n.is_finite() && n.y > 0.0 && calm.height(p) >= 0.0);
            }
        }
        nap.rest = [0.0; 4];
        nap.press(Fit::Belly, 0.0);
        nap.shakes[0].t = Fit::Belly.warn() * 0.95;
        assert!(nap.pose(0.0).height(Vec2::new(BELLY.x, 0.0)) < calm.height(Vec2::new(BELLY.x, 0.0)) - 0.4, "se hunde antes de saltar");
    }

    #[test]
    fn the_sack_asks_more_of_a_bigger_crowd() {
        assert!((1..7).all(|h| goal(h) < goal(h + 1)));
    }

    #[test]
    fn once_it_is_over_the_sack_is_closed() {
        let mut nap = Nap::new(3, 0, 4);
        nap.all[1].m.at = SACK + Vec2::X;
        nap.all[1].coins = 3;
        nap.step(&[Vec2::ZERO; 3], LIMIT, DT);
        assert_eq!((nap.sack, nap.all[1].load()), (0, 3));
        nap.step(&[Vec2::ZERO; 3], LIMIT - 1.0, DT);
        assert_eq!((nap.sack, nap.all[1].load()), (3, 0));
    }

    #[test]
    fn the_warning_always_fits_in_the_dots() {
        let mut nap = Nap::new(8, 0, 3);
        for f in FITS {
            nap.shakes.clear();
            nap.rest = [0.0; 4];
            nap.press(f, 0.0);
            let dots = stain(&nap.shakes[0]).len();
            assert!((8..=DOTS).contains(&dots), "{}: {dots}", f.name());
        }
    }
}
