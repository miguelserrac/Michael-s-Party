//! Sumo de gelatina: dos luchadores con traje de gelatina sobre una tarta que tiembla de verdad.
//!
//! La tarta (`Jelly`) es una membrana con muelles: se hunde bajo el peso, se inclina, se mece y
//! lleva las ondas de los botes. Las mismas cuentas mueven la malla, la fruta de dentro y los pies
//! de los luchadores, así que nada flota ni se hunde de más. `Bout` son las reglas del asalto.

use std::f32::consts::{PI, TAU};

use bevy::asset::RenderAssetUsages;
use bevy::camera::visibility::NoFrustumCulling;
use bevy::mesh::{Indices, PrimitiveTopology};

use super::decor::*;
use super::shared::*;
use super::table::*;
use super::*;
use crate::avatar::anim::AvatarParts;
use crate::avatar::{Anim, AvatarAnim};
use crate::booth::dressed;
use crate::network::Pad;
use crate::props;
use crate::textures::Tex;

/// Merienda en el jardín: sol suave y bruma de azúcar.
pub const LOOK: Look = Look { sun: hex(0xfff0d6), lux: 10_600.0, ambient: hex(0xfff0f4), brightness: 900.0, haze: hex(0xffe6ea), fog: (38.0, 190.0), ..Look::DAY };

const WINS: u32 = 2;
/// Radio de la tarta entera y altura de su cara de arriba.
const R0: f32 = 4.7;
const H: f32 = 2.0;
/// Medio cuerpo de un luchador, con su barriga.
const BODY: f32 = 0.66;
const SPEED: f32 = 3.5;
const GRAVITY: f32 = 14.0;
const LEAP: f32 = 4.5;
/// Por encima de esta altura, una embestida pasa por debajo.
const CLEAR: f32 = 0.42;
const WINDUP: f32 = 0.33;
const DASH: f32 = 0.22;
const DASH_SPEED: f32 = 7.2;
const RAM_WAIT: f32 = 1.7;
const HOP_WAIT: f32 = 2.6;
/// Quien acierta se planta firme y recarga antes.
const HIT_WAIT: f32 = 1.2;
/// Fallar es resbalar sin mandar y recargar más: poca cosa en mitad de la tarta, mucha en el borde.
const SLIP: [f32; 2] = [0.3, 0.7];
const SLIP_GRIP: [f32; 2] = [8.0, 4.2];
const MISS_WAIT: [f32; 2] = [1.9, 2.4];
/// Plantarse hunde: sin salir de este corro durante este rato, la gelatina se lo va tragando.
const SPOT: f32 = 0.5;
const PLANT: f32 = 0.8;
/// Lo que tarda en hundirse del todo y lo deprisa que sale al moverse.
const SINK: f32 = 1.3;
const RISE: f32 = 4.0;
/// Hundido del todo, cuánto más lejos sale despedido.
const DEEP: f32 = 1.1;
/// Botar retrasa la embestida, para que aporrear los dos botones no encadene golpes; pero pasar
/// por encima de una onda devuelve el bote enseguida.
const LAND_WAIT: f32 = 0.8;
const DODGE_WAIT: f32 = 0.6;
/// Lo que se puede tardar en caer para que la culpa sea de la embestida fallada.
const BLAME: f32 = 1.4;
/// Lista no es a tope: recién recargada, la embestida sale floja, y coge fuerza en este rato.
const LOAD: f32 = 1.5;
const WEAK: f32 = 0.36;
/// Con esta ventaja de fuerza, un choque de embestidas lo gana la más cargada.
const EDGE: f32 = 0.15;
/// Lo que lanza una embestida a tope.
const KICK: f32 = 13.0;
const WAVE_SPEED: f32 = 5.6;
const WAVE_REACH: f32 = 5.0;
/// Cucharadas: la primera, cada cuánto y con cuánto aviso.
const FIRST_BITE: f32 = 4.0;
const NEXT_BITE: f32 = 3.0;
const WARN: f32 = 1.5;
/// A veces la cuchara va al centro: no abre hueco en el borde, pero lanza a quien pille dentro.
const CORE: f32 = 1.45;
const FLING: f32 = 5.6;
/// Lo que tarda en rellenarse el hoyo de una cucharada en el centro.
const PIT: f32 = 3.2;
/// Desde aquí, además, se derrite: ningún asalto se eterniza.
const MELT: f32 = 12.0;
/// Un toque con este adelanto, como mucho, vale: la jugada sale en cuanto se puede.
const EARLY: f32 = 0.18;
/// Aporrear un botón que aún se recarga lo retrasa: por toque y como mucho.
const FRET: f32 = 0.35;
const FRET_MAX: f32 = 3.0;

// ---------------------------------------------------------------- La gelatina

const RAYS: usize = 96;

/// Borde de la tarta: a qué distancia del centro acaba en cada dirección.
#[derive(Clone)]
struct Rim([f32; RAYS]);

impl Rim {
    fn along(&self, a: f32) -> f32 {
        let k = a.rem_euclid(TAU) / TAU * RAYS as f32;
        let i = k as usize % RAYS;
        self.0[i] + (self.0[(i + 1) % RAYS] - self.0[i]) * k.fract()
    }

    fn at(&self, p: Vec2) -> f32 {
        self.along(p.y.atan2(p.x))
    }

    /// Lo que falta para caerse; negativo, ya está fuera.
    fn margin(&self, p: Vec2) -> f32 {
        self.at(p) - p.length()
    }

    fn mean(&self) -> f32 {
        self.0.iter().sum::<f32>() / RAYS as f32
    }
}

/// Bocado de cuchara: un círculo que se lleva parte del borde.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Bite {
    at: Vec2,
    r: f32,
}

impl Bite {
    fn new(rim: &Rim, a: f32) -> Self {
        Self { at: Vec2::from_angle(a) * (rim.along(a) + 0.3), r: 1.75 }
    }

    /// Cucharada en pleno centro.
    fn middle(at: Vec2) -> Self {
        Self { at, r: CORE }
    }

    fn deep(&self) -> bool {
        self.at.length() < 1.0
    }

    fn holds(&self, p: Vec2) -> bool {
        p.distance(self.at) < self.r
    }

    /// Distancia a la que un rayo desde el centro entra en el bocado.
    fn cut(&self, a: f32) -> Option<f32> {
        let along = self.at.dot(Vec2::from_angle(a));
        let side = self.at.length_squared() - along * along;
        (along > 0.0 && side < self.r * self.r).then(|| along - (self.r * self.r - side).sqrt())
    }
}

/// Onda que nace de un bote y se abre en círculo.
#[derive(Clone, Copy, Debug)]
struct Ring {
    from: Vec2,
    r: f32,
    owner: usize,
    hit: bool,
    force: f32,
}

impl Ring {
    fn strength(&self) -> f32 {
        (1.0 - self.r / WAVE_REACH).max(0.0) * self.force
    }
}

const CELLS: usize = 27;
const SPAN: f32 = 5.46;
const CELL: f32 = 2.0 * SPAN / (CELLS - 1) as f32;

#[derive(Clone)]
struct Jelly {
    rim: Rim,
    /// Hacia dónde va el borde: los bocados y el deshielo no son de golpe.
    goal: Rim,
    /// Membrana: cuánto sube o baja cada punto y a qué velocidad.
    lift: Vec<f32>,
    speed: Vec<f32>,
    inside: Vec<bool>,
    /// La tarta entera se inclina, se mece de lado y se comprime.
    tilt: Vec2,
    tilt_v: Vec2,
    sway: Vec2,
    sway_v: Vec2,
    puff: f32,
    puff_v: f32,
    rings: Vec<Ring>,
    /// Hoyo de una cucharada en el centro, y lo que le queda para rellenarse.
    pit: (Vec2, f32),
    t: f32,
}

impl Jelly {
    fn new() -> Self {
        let rim = Rim([R0; RAYS]);
        let mut j = Self {
            goal: rim.clone(), rim, lift: vec![0.0; CELLS * CELLS], speed: vec![0.0; CELLS * CELLS], inside: vec![true; CELLS * CELLS],
            tilt: Vec2::ZERO, tilt_v: Vec2::ZERO, sway: Vec2::ZERO, sway_v: Vec2::ZERO, puff: 0.0, puff_v: 0.0, rings: vec![], pit: (Vec2::ZERO, 0.0), t: 0.0,
        };
        j.reach();
        j
    }

    fn spot(i: usize, j: usize) -> Vec2 {
        Vec2::new(i as f32, j as f32) * CELL - Vec2::splat(SPAN)
    }

    /// Qué puntos de la membrana siguen siendo tarta.
    fn reach(&mut self) {
        for j in 0..CELLS {
            for i in 0..CELLS {
                self.inside[j * CELLS + i] = self.rim.margin(Self::spot(i, j)) > -CELL * 0.8;
            }
        }
    }

    /// Un instante. `loads` es quién pisa dónde y con cuánto peso.
    fn step(&mut self, loads: &[(Vec2, f32)], dt: f32) {
        self.t += dt;
        let mut moved = false;
        for (r, g) in self.rim.0.iter_mut().zip(&self.goal.0) {
            if (*r - g).abs() > 1e-3 {
                // Se come deprisa y vuelve a cuajar despacio.
                *r += (g - *r).clamp(-6.5 * dt, 3.0 * dt);
                moved = true;
            }
        }
        if moved {
            self.reach();
        }
        const C2: f32 = 26.0;
        const STIFF: f32 = 52.0;
        const DRAG: f32 = 2.3;
        self.pit.1 = (self.pit.1 - dt).max(0.0);
        let hole = 46.0 * (self.pit.1 / PIT).sqrt();
        for j in 0..CELLS {
            for i in 0..CELLS {
                let k = j * CELLS + i;
                if !self.inside[k] {
                    self.speed[k] = -self.lift[k] * 4.0;
                    continue;
                }
                let here = self.lift[k];
                // En el borde no tira nadie desde fuera: la onda rebota.
                let near = |ok: bool, q: usize| if ok && self.inside[q] { self.lift[q] - here } else { 0.0 };
                let pull = near(i > 0, k.wrapping_sub(1)) + near(i + 1 < CELLS, k + 1) + near(j > 0, k.wrapping_sub(CELLS)) + near(j + 1 < CELLS, k + CELLS);
                let p = Self::spot(i, j);
                let push: f32 = loads.iter().map(|(at, w)| w * (-p.distance_squared(*at) / 0.62).exp()).sum::<f32>() + hole * (-p.distance_squared(self.pit.0)).exp();
                self.speed[k] += (pull * C2 / (CELL * CELL) - here * STIFF - self.speed[k] * DRAG - push) * dt;
            }
        }
        for (h, v) in self.lift.iter_mut().zip(&self.speed) {
            *h = (*h + v * dt).clamp(-0.95, 0.75);
        }
        // Se vence hacia donde está el peso, y se pasa de largo al volver.
        let want = loads.iter().map(|(at, w)| -*at * w * 0.00052).sum::<Vec2>();
        self.tilt_v += ((want - self.tilt) * 46.0 - self.tilt_v * 2.4) * dt;
        self.tilt = (self.tilt + self.tilt_v * dt).clamp_length_max(0.2);
        self.sway_v += (-self.sway * 62.0 - self.sway_v * 2.1) * dt;
        self.sway = (self.sway + self.sway_v * dt).clamp_length_max(0.42);
        self.puff_v += (-self.puff * 74.0 - self.puff_v * 2.6) * dt;
        self.puff = (self.puff + self.puff_v * dt).clamp(-0.3, 0.3);
        for r in &mut self.rings {
            r.r += WAVE_SPEED * dt;
        }
        self.rings.retain(|r| r.r < WAVE_REACH);
    }

    /// Golpe hacia abajo en un punto: hoyo, onda y rebote.
    fn thump(&mut self, at: Vec2, power: f32) {
        for j in 0..CELLS {
            for i in 0..CELLS {
                let k = j * CELLS + i;
                if self.inside[k] {
                    self.speed[k] -= power * (-Self::spot(i, j).distance_squared(at) / 0.7).exp();
                }
            }
        }
        self.puff_v -= power * 0.16;
    }

    fn dent(&self, p: Vec2) -> f32 {
        let q = ((p + Vec2::splat(SPAN)) / CELL).clamp(Vec2::ZERO, Vec2::splat(CELLS as f32 - 1.001));
        let (i, j) = (q.x as usize, q.y as usize);
        let (u, v) = (q.x.fract(), q.y.fract());
        let k = j * CELLS + i;
        let [a, b, c, d] = [k, k + 1, k + CELLS, k + CELLS + 1].map(|k| self.lift[k]);
        (a + (b - a) * u) * (1.0 - v) + (c + (d - c) * u) * v
    }

    /// Cresta de las ondas que pasan por un punto.
    fn crest(&self, p: Vec2) -> f32 {
        self.rings
            .iter()
            .map(|r| {
                let x = (p.distance(r.from) - r.r) / 0.34;
                // Una cresta con su valle detrás, que nace y muere sin saltos.
                0.42 * (0.25 + 0.75 * r.strength()) * (r.r / 0.5).min(1.0) * (r.strength() * 6.0).min(1.0) * ((-x * x).exp() - 0.45 * (-(x + 1.9).powi(2) * 0.7).exp())
            })
            .sum()
    }

    /// Cuánto sube o baja la cara de arriba en un punto.
    fn top(&self, p: Vec2) -> f32 {
        let shiver = 0.014 * ((self.t * 7.3 + p.x * 1.9).sin() + (self.t * 6.1 - p.y * 2.3).sin());
        self.dent(p) + self.tilt.dot(p) + self.puff + self.crest(p) + shiver
    }

    /// Cuesta de la cara de arriba, sin el hoyo de quien pisa.
    fn slope(&self, p: Vec2) -> Vec2 {
        let e = 0.5;
        let d = |v: Vec2| (self.dent(p + v) - self.dent(p - v)) / (2.0 * e);
        self.tilt + Vec2::new(d(Vec2::X * e), d(Vec2::Y * e)) * 0.35
    }

    /// Lleva un punto de la tarta en reposo a donde está ahora.
    fn warp(&self, p: Vec3) -> Vec3 {
        let q = (p.y / H).clamp(0.0, 1.15);
        let flat = Vec2::new(p.x, p.z);
        let up = self.top(flat);
        // Al hundirse, los lados se abultan.
        let far = (flat.length() / self.rim.at(flat).max(0.4)).min(1.0);
        let bulge = -(up * 0.4 + self.puff * 0.6) * (q.min(1.0) * PI).sin() * far;
        let side = flat.normalize_or_zero() * bulge + self.sway * q.powf(1.5);
        Vec3::new(p.x + side.x, p.y + up * q.powf(1.3), p.z + side.y)
    }

    fn normal(&self, p: Vec2) -> Vec3 {
        let e = 0.45;
        let d = |v: Vec2| (self.top(p + v) - self.top(p - v)) / (2.0 * e);
        Vec3::new(-d(Vec2::X * e), 1.0, -d(Vec2::Y * e)).normalize()
    }

    fn bite(&mut self, b: Bite) {
        if b.deep() {
            self.pit = (b.at, PIT);
            self.thump(b.at, 9.0);
            return;
        }
        for k in 0..RAYS {
            if let Some(d) = b.cut(k as f32 / RAYS as f32 * TAU) {
                self.goal.0[k] = self.goal.0[k].min(d.max(1.2));
            }
        }
        // El canto del bocado, sin dientes de sierra: los picos que quedan entre dos se liman.
        for _ in 0..10 {
            let was = self.goal.0;
            for k in 0..RAYS {
                self.goal.0[k] = was[k].min((was[(k + RAYS - 1) % RAYS] + was[k] * 2.0 + was[(k + 1) % RAYS]) / 4.0);
            }
        }
        let out = b.at.normalize_or(Vec2::X);
        self.sway_v += out * 2.6;
        self.tilt_v += out * 0.3;
    }
}

// ---------------------------------------------------------------- El asalto

#[derive(Clone, Debug, Default)]
struct Wrestler {
    at: Vec2,
    vel: Vec2,
    /// Altura sobre la gelatina.
    y: f32,
    vy: f32,
    face: f32,
    stun: f32,
    windup: f32,
    dash: f32,
    /// Fuerza con la que sale su embestida: aporreando, floja.
    force: f32,
    /// Resbalón de quien falla una embestida: ni frena, ni gira, ni se defiende.
    skid: f32,
    /// Cuánto agarra al resbalar.
    slick: f32,
    /// Dónde se ha parado, cuánto lleva ahí y lo hundido que está, de 0 a 1.
    spot: Vec2,
    still: f32,
    sunk: f32,
    /// Lo que queda para poder achacarle a su embestida que se caiga.
    missed: f32,
    ram_wait: f32,
    /// Lo cargada que está la embestida, de 0 (recién lista) a 1 (a tope).
    load: f32,
    hop_wait: f32,
    /// Quien pulsa un pelo antes de tiempo no se queda sin su jugada: embestir y botar.
    early: [f32; 2],
    /// Recarga que se ha ganado por aporrear cada botón.
    fret: [f32; 2],
    dir: Vec2,
}

impl Wrestler {
    fn new(at: Vec2) -> Self {
        Self { at, spot: at, face: (-at.x).atan2(-at.y), ..default() }
    }

    fn grounded(&self) -> bool {
        self.y <= 0.0 && self.vy <= 0.0
    }

    /// Quien se queda plantado se hunde; en cuanto echa a andar, sale. Que le empujen no cuenta.
    fn settle(&mut self, stick: Vec2, live: bool, dt: f32) {
        let moved = self.at.distance(self.spot) > SPOT;
        if !live || !self.grounded() || self.stun > 0.0 || self.dash > 0.0 || moved && stick.length() > 0.5 {
            (self.spot, self.still) = (self.at, 0.0);
        } else {
            self.still += dt;
        }
        if moved {
            self.spot = self.at;
        }
        self.sunk = (self.sunk + if self.still > PLANT { dt / SINK } else { -RISE * dt }).clamp(0.0, 1.0);
    }

    /// Con qué fuerza saldría su embestida ahora mismo.
    fn punch(&self) -> f32 {
        WEAK + (1.0 - WEAK) * self.load
    }

    /// Cuánto más lejos sale despedido por estar hundido.
    fn stuck_in(&self) -> f32 {
        1.0 + DEEP * self.sunk
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct Orders {
    stick: Vec2,
    ram: bool,
    hop: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Event {
    /// Coge impulso para embestir.
    Coil,
    Dash(usize),
    Leap(usize),
    Land(usize),
    /// Barrigazo sin más.
    Bump(f32),
    /// `by` ha estampado a `to`.
    Slam { by: usize, to: usize },
    /// Los dos embisten a la vez.
    Clash,
    /// La onda pilla a este.
    Wave(usize),
    /// La cuchara del centro lanza a este.
    Flung(usize),
    /// Nadie delante: este se va resbalando.
    Slip(usize),
    /// La embestida pasa por debajo de este.
    Dodge(usize),
    Warn(Bite),
    Bite(Bite),
    Fall(usize),
}

struct Bout {
    jelly: Jelly,
    who: [Wrestler; 2],
    t: f32,
    next: f32,
    spoon: Option<(Bite, f32)>,
    dodged: [bool; 2],
    over: Option<usize>,
    /// Quien ha caído se ha tirado solo, con una embestida fallada.
    overshot: bool,
}

/// Dónde empieza cada uno.
fn home(k: usize) -> Vec2 {
    Vec2::new((k as f32 * 2.0 - 1.0) * 1.9, 0.0)
}

/// Lo que queda de tarta, como poco, al empezar cada asalto.
fn floor(round: u32) -> f32 {
    [R0, 3.9, 3.5][round.min(2) as usize]
}

impl Bout {
    fn new() -> Self {
        Self { jelly: Jelly::new(), who: [0, 1].map(|k| Wrestler::new(home(k))), t: 0.0, next: FIRST_BITE, spoon: None, dodged: [false; 2], over: None, overshot: false }
    }

    /// Asalto nuevo sobre la tarta que haya quedado, que cuaja lo justo para poder pelear.
    fn again(&mut self, round: u32) {
        self.who = [0, 1].map(|k| Wrestler::new(home(k)));
        (self.t, self.next, self.spoon, self.over, self.overshot, self.dodged) = (0.0, FIRST_BITE, None, None, false, [false; 2]);
        self.jelly.goal.0.iter_mut().for_each(|r| *r = r.max(floor(round)));
    }

    /// Pasa el tiempo, a trozos cortos para que los muelles no se disparen.
    fn advance(&mut self, orders: &[Orders; 2], dt: f32, dice: &mut impl FnMut() -> f32) -> Vec<Event> {
        let n = (dt * 60.0).ceil().max(1.0) as usize;
        let mut out = vec![];
        for k in 0..n {
            // Los botones cuentan una vez.
            let now = if k == 0 { *orders } else { orders.map(|o| Orders { ram: false, hop: false, ..o }) };
            self.step(&now, dt / n as f32, dice, &mut out);
        }
        out
    }

    fn step(&mut self, orders: &[Orders; 2], dt: f32, dice: &mut impl FnMut() -> f32, out: &mut Vec<Event>) {
        self.t += dt;
        let live = self.over.is_none();
        for k in 0..2 {
            let foe = self.who[1 - k].at;
            let slope = self.jelly.slope(self.who[k].at);
            let margin = self.jelly.rim.margin(self.who[k].at);
            let w = &mut self.who[k];
            let o = if live { orders[k] } else { Orders::default() };
            for (k, on) in [o.ram, o.hop].into_iter().enumerate() {
                w.early[k] = if on { EARLY } else { (w.early[k] - dt).max(0.0) };
                // Aporrear en plena recarga la alarga, hasta un tope.
                let wait = if k == 0 { &mut w.ram_wait } else { &mut w.hop_wait };
                if on && *wait > EARLY && w.fret[k] < FRET_MAX {
                    *wait += FRET;
                    w.fret[k] += FRET;
                }
                if *wait <= 0.0 {
                    w.fret[k] = 0.0;
                }
            }
            // Un toque, una embestida: seguir aporreando mientras coge impulso la deja en nada.
            if (o.ram || o.hop) && (w.windup > 0.0 && w.windup < WINDUP - 0.05 || !w.grounded()) {
                w.force = w.force.min(0.25);
            }
            let stick = o.stick.clamp_length_max(1.0);
            for x in [&mut w.stun, &mut w.skid, &mut w.missed, &mut w.ram_wait, &mut w.hop_wait] {
                *x = (*x - dt).max(0.0);
            }
            if w.ram_wait <= 0.0 && w.stun <= 0.0 {
                w.load = (w.load + dt / LOAD).min(1.0);
            }
            let ready = w.grounded() && w.stun <= 0.0 && w.skid <= 0.0 && w.windup <= 0.0 && w.dash <= 0.0;
            if ready && w.early[0] > 0.0 && w.ram_wait <= 0.0 {
                let to = (foe - w.at).normalize_or(Vec2::X);
                let aim = if stick.length() > 0.25 { stick.normalize() } else { Vec2::new(w.face.sin(), w.face.cos()) };
                // Apuntando más o menos bien, se le va el cuerpo hacia el rival.
                w.dir = if aim.dot(to) > 0.0 || (foe - w.at).length() < 2.8 { (aim + to * 4.0).normalize_or(to) } else { aim };
                (w.windup, w.force) = (WINDUP, w.punch());
                (w.ram_wait, w.load) = (RAM_WAIT, 0.0);
                w.early[0] = 0.0;
                out.push(Event::Coil);
            } else if ready && w.early[1] > 0.0 && w.hop_wait <= 0.0 {
                // Hundido, casi no levanta los pies.
                w.vy = LEAP * (1.0 - 0.4 * w.sunk);
                w.y = 0.01;
                (w.hop_wait, w.force) = (HOP_WAIT, 1.0);
                w.early[1] = 0.0;
                out.push(Event::Leap(k));
            }
            if w.windup > 0.0 {
                w.windup -= dt;
                w.vel *= (-9.0 * dt).exp();
                // Cogiendo impulso no pierde de vista a quien tiene delante.
                let to = (foe - w.at).normalize_or(w.dir);
                if w.dir.dot(to) > 0.5 {
                    w.dir = (w.dir + to * 8.0 * dt).normalize_or(to);
                }
                w.face = turn_to(w.face, w.dir.x.atan2(w.dir.y), 16.0 * dt);
                if w.windup <= 0.0 {
                    w.windup = 0.0;
                    w.dash = DASH;
                    w.vel = w.dir * DASH_SPEED;
                    self.dodged[k] = false;
                    self.jelly.sway_v -= w.dir * 1.5;
                    out.push(Event::Dash(k));
                }
            } else if w.dash > 0.0 {
                w.dash -= dt;
                // Se puede corregir un poco sobre la marcha, y el cuerpo se va solo hacia el rival.
                let to = (foe - w.at).normalize_or(w.dir);
                let lure = if w.vel.dot(to) > 0.6 * DASH_SPEED { to * 12.0 } else { Vec2::ZERO };
                w.vel = (w.vel + (stick * 5.0 + lure) * dt).normalize_or(w.dir) * DASH_SPEED;
                if w.dash <= 0.0 {
                    // Nadie delante: a resbalar.
                    w.dash = 0.0;
                    let edge = (1.0 - (self.jelly.rim.margin(w.at) - 0.5) / 1.3).clamp(0.0, 1.0);
                    let by = |[mid, end]: [f32; 2]| mid + (end - mid) * edge;
                    (w.skid, w.slick) = (by(SLIP), by(SLIP_GRIP));
                    w.missed = BLAME;
                    w.ram_wait = w.ram_wait.max(by(MISS_WAIT));
                    out.push(Event::Slip(k));
                }
            } else {
                let mut want = if w.stun > 0.0 || w.skid > 0.0 { Vec2::ZERO } else { stick * SPEED };
                // Andando, nadie se tira solo: junto al borde se frena.
                let out = w.at.normalize_or_zero();
                want -= out * want.dot(out).max(0.0) * (1.0 - margin / 0.8).clamp(0.0, 1.0);
                let grip = if !w.grounded() || w.stun > 0.0 { 2.4 } else if w.skid > 0.0 { w.slick } else { 6.5 };
                w.vel += (want - w.vel) * (1.0 - (-grip * dt).exp());
                if w.stun <= 0.0 && w.skid <= 0.0 {
                    // Se camina hacia donde sea, pero sin perder de vista al rival.
                    let look = foe - w.at;
                    w.face = turn_to(w.face, look.x.atan2(look.y), 9.0 * dt);
                }
            }
            if w.grounded() && w.dash <= 0.0 {
                // La cuesta arrastra, y el borde, que se vence, más.
                let brink = (1.0 - margin / 0.75).clamp(0.0, 1.0);
                w.vel += (-slope * 13.0 + w.at.normalize_or_zero() * 2.0 * brink * brink) * dt;
            }
            w.at += w.vel * dt;
            w.settle(stick, live, dt);
            if !w.grounded() {
                w.vy -= GRAVITY * dt;
                w.y += w.vy * dt;
                if w.y <= 0.0 && w.vy < 0.0 {
                    (w.y, w.vy) = (0.0, 0.0);
                    if self.jelly.rim.margin(w.at) > 0.0 {
                        w.vel *= 0.45;
                        w.ram_wait = w.ram_wait.max(LAND_WAIT);
                        self.jelly.thump(w.at, 7.0);
                        self.jelly.rings.push(Ring { from: w.at, r: 0.3, owner: k, hit: false, force: w.force });
                        out.push(Event::Land(k));
                    }
                }
            }
        }
        self.touch(out);
        self.ripple(out);
        if live {
            self.eat(dt, dice, out);
        }
        let loads: Vec<(Vec2, f32)> = self.who.iter().filter(|w| w.grounded() && self.jelly.rim.margin(w.at) > -0.3).map(|w| (w.at, if w.windup > 0.0 { 58.0 } else { 40.0 + 46.0 * w.sunk })).collect();
        self.jelly.step(&loads, dt);
        // Fuera de la tarta no hay dónde pisar. Si caen a la vez, pierde quien esté más fuera.
        let past = [0, 1].map(|k| if self.who[k].grounded() { -self.jelly.rim.margin(self.who[k].at) - 0.12 } else { -1.0 });
        if live && past[0].max(past[1]) > 0.0 {
            let k = usize::from(past[1] > past[0]);
            self.over = Some(k);
            self.overshot = self.who[k].missed > 0.0 || self.who[k].dash > 0.0;
            self.spoon = None;
            out.push(Event::Fall(k));
        }
        if let Some(k) = self.over {
            // Quien queda en pie se frena antes del borde.
            let w = &mut self.who[1 - k];
            let room = (self.jelly.rim.at(w.at) - 0.5).max(0.0);
            if w.at.length() > room {
                w.at = w.at.normalize() * room;
                w.vel *= 0.5;
            }
        }
    }

    /// Barrigas que chocan.
    fn touch(&mut self, out: &mut Vec<Event>) {
        let d = self.who[1].at - self.who[0].at;
        let far = d.length();
        if far >= 2.0 * BODY || self.over.is_some() {
            return;
        }
        for k in 0..2 {
            if self.who[k].dash > 0.0 && self.who[1 - k].y > CLEAR && !self.dodged[k] {
                self.dodged[k] = true;
                out.push(Event::Dodge(1 - k));
            }
        }
        if (self.who[0].y - self.who[1].y).abs() > CLEAR {
            return;
        }
        let n = if far > 1e-3 { d / far } else { Vec2::X };
        let gap = (2.0 * BODY - far) / 2.0;
        // Andando no se saca a nadie: quien se echa encima es quien rebota.
        let push = [self.who[0].vel.dot(n).max(0.0), (-self.who[1].vel.dot(n)).max(0.0)];
        let give = if push[0] + push[1] > 0.05 { push[0] / (push[0] + push[1]) } else { 0.5 };
        self.who[0].at -= n * gap * 2.0 * give;
        self.who[1].at += n * gap * 2.0 * (1.0 - give);
        let into = (self.who[0].vel - self.who[1].vel).dot(n);
        // Una embestida solo vale si va hacia el otro.
        let ram = [0, 1].map(|k| self.who[k].dash > 0.0 && self.who[k].vel.dot(if k == 0 { n } else { -n }) > 2.0);
        let away = |k: usize| if k == 0 { -n } else { n };
        // Si chocan dos, gana la más cargada.
        let lead = self.who[0].force - self.who[1].force;
        let ram = if ram == [true; 2] && lead.abs() > EDGE { [lead > 0.0, lead < 0.0] } else { ram };
        match ram {
            [true, true] => {
                for k in 0..2 {
                    let w = &mut self.who[k];
                    (w.dash, w.skid, w.missed, w.stun) = (0.0, 0.0, 0.0, 0.34);
                    w.vel = away(k) * 5.2;
                }
                self.jelly.thump((self.who[0].at + self.who[1].at) / 2.0, 5.0);
                out.push(Event::Clash);
            }
            [false, false] => {
                if into > 0.0 {
                    self.who[0].vel -= n * into * 1.7 * give;
                    self.who[1].vel += n * into * 1.7 * (1.0 - give);
                    if into > 1.2 {
                        self.jelly.sway_v += n * into * 0.12;
                        out.push(Event::Bump(into));
                    }
                }
            }
            _ => {
                let by = usize::from(ram[1]);
                let to = 1 - by;
                let go = (away(to) + self.who[by].dir * 0.8).normalize();
                let force = self.who[by].force;
                let w = &mut self.who[to];
                w.vel = go * KICK * force * w.stuck_in() * if w.skid > 0.0 { 1.4 } else { 1.0 };
                w.missed = 0.0;
                (w.stun, w.windup, w.dash, w.skid) = (0.34 + 0.2 * w.sunk, 0.0, 0.0, 0.0);
                let w = &mut self.who[by];
                // Quien acierta gana el sitio y se queda firme, sin seguir hacia el borde.
                w.vel = go * 0.5;
                (w.dash, w.skid, w.ram_wait) = (0.0, 0.0, w.ram_wait.min(HIT_WAIT));
                self.jelly.sway_v += go * 3.4;
                self.jelly.thump(self.who[to].at, 4.0);
                out.push(Event::Slam { by, to });
            }
        }
    }

    /// Las ondas empujan a quien pillan con los pies en el suelo.
    fn ripple(&mut self, out: &mut Vec<Event>) {
        for r in &mut self.jelly.rings {
            let w = &mut self.who[1 - r.owner];
            let d = w.at - r.from;
            if r.hit || d.length() > r.r + 0.2 {
                continue;
            }
            r.hit = true;
            // Botando a tiempo, pasa por debajo.
            if w.y > 0.1 || self.over.is_some() {
                // Esquivar tiene premio: el bote vuelve antes.
                w.hop_wait = w.hop_wait.min(DODGE_WAIT);
                continue;
            }
            // Pegado al otro, la onda no ha cogido cuerpo: hay que buscar el sitio.
            let s = r.strength() * (0.3 + 0.7 * (d.length() - 1.4).clamp(0.0, 1.0));
            w.vel = w.vel * 0.3 + d.normalize_or(Vec2::X) * (r.force + 3.6 * s) * w.stuck_in();
            w.stun = w.stun.max(0.15 + 0.2 * s);
            w.missed = 0.0;
            (w.windup, w.dash) = (0.0, 0.0);
            out.push(Event::Wave(1 - r.owner));
        }
    }

    /// La cuchara avisa y come; al final, la tarta se derrite.
    fn eat(&mut self, dt: f32, dice: &mut impl FnMut() -> f32, out: &mut Vec<Event>) {
        if let Some((b, left)) = &mut self.spoon {
            *left -= dt;
            if *left <= 0.0 {
                let b = *b;
                self.spoon = None;
                self.jelly.bite(b);
                out.push(Event::Bite(b));
                for (k, w) in self.who.iter_mut().enumerate().filter(|(_, w)| b.deep() && w.y < 0.2 && b.holds(w.at)) {
                    w.vel = (w.at - b.at).normalize_or(Vec2::from_angle(dice() * TAU)) * FLING * w.stuck_in();
                    (w.stun, w.windup, w.dash, w.skid, w.missed) = (0.4, 0.0, 0.0, 0.0, 0.0);
                    out.push(Event::Flung(k));
                }
            }
        } else if self.t > self.next {
            self.next = self.t + NEXT_BITE;
            // Donde más queda, sin apuntar a nadie.
            let score = |b: &Bite, r: f32| r - self.who.iter().map(|w| if b.at.distance(w.at) < b.r + 0.7 { 2.0 } else { 0.0 }).sum::<f32>();
            let best = (0..12)
                .map(|k| {
                    let a = (k as f32 + dice()) / 12.0 * TAU;
                    let b = Bite::new(&self.jelly.goal, a);
                    (b, score(&b, self.jelly.goal.along(a) + 0.9 * dice()), a)
                })
                .max_by(|a, b| a.1.total_cmp(&b.1));
            // De vez en cuando, al centro; más si alguien se ha acomodado ahí.
            let cosy = self.who.iter().any(|w| w.still > 0.4 && w.at.length() < CORE);
            let core = self.t > 6.0 && dice() < if cosy { 0.8 } else { 0.2 };
            if let Some((b, ..)) = best.filter(|b| core || self.jelly.goal.along(b.2) > 2.5) {
                let b = if core { Bite::middle(Vec2::from_angle(b.at.to_angle()) * 0.3) } else { b };
                self.spoon = Some((b, WARN));
                out.push(Event::Warn(b));
            }
        }
        if self.t > MELT {
            self.jelly.goal.0.iter_mut().for_each(|r| *r = (*r - 0.34 * dt).max(0.45));
        }
    }
}

// ---------------------------------------------------------------- La CPU

/// Lo que tiene en la cabeza un luchador de la CPU.
#[derive(Clone, Copy, Default)]
struct Brain {
    /// Cuándo vuelve a pensar.
    next: f32,
    stick: Vec2,
    /// Ya ha decidido qué hacer ante la embestida o la onda que viene.
    seen: [bool; 2],
    side: f32,
    /// Golpes que ha encajado el rival con el bote listo, y si ha botado alguna vez.
    naive: u32,
    struck: bool,
    hops: bool,
}

impl Brain {
    fn think(&mut self, b: &Bout, me: usize, level: Difficulty, dice: &mut impl FnMut() -> f32) -> Orders {
        let (w, foe) = (&b.who[me], &b.who[1 - me]);
        self.hops |= foe.hop_wait > 0.0;
        let struck = foe.stun > 0.0;
        if struck && !self.struck && foe.hop_wait <= 0.0 {
            self.naive += 1;
        }
        self.struck = struck;
        let rim = &b.jelly.rim;
        let (margin, room) = (rim.margin(w.at), rim.margin(foe.at));
        let d = foe.at - w.at;
        let (far, to) = (d.length(), d.normalize_or(Vec2::X));
        let mut o = Orders { stick: self.stick, ..default() };
        // Quien sabe no salta si el impulso le va a dejar fuera.
        let clear = level != Difficulty::Hard || rim.margin(w.at + w.vel * 0.55) > 0.15;
        // Reflejos: ver venir una embestida o una onda. Se decide una vez por cada una.
        let coming = (foe.windup > 0.0 || foe.dash > 0.0) && far < 4.2 && foe.dir.dot(-to) > 0.8;
        // Botar antes de tiempo es caer justo encima: quien sabe espera al arranque.
        let now = foe.windup < by_level(level, [0.25, 0.2, 0.14]);
        if coming && !self.seen[0] && now && (foe.dash > 0.0 || far < 2.8) {
            self.seen[0] = true;
            if dice() < by_level(level, [0.4, 0.69, 0.86]) {
                if w.hop_wait <= 0.0 && clear {
                    o.hop = true;
                } else {
                    // Sin bote: si hay sitio detrás, recular hasta que se quede corta; si no, de lado.
                    let back = rim.margin(w.at - to * 1.9) > 0.5 && far > 1.6 && level != Difficulty::Easy;
                    self.stick = if back { -to } else { Vec2::new(-to.y, to.x) * if (Vec2::new(-to.y, to.x)).dot(w.at) > 0.0 { -1.0 } else { 1.0 } };
                    self.next = b.t + 0.4;
                    o.stick = self.stick;
                }
            }
        }
        self.seen[0] &= coming;
        let wave = b.jelly.rings.iter().any(|r| r.owner != me && !r.hit && (w.at.distance(r.from) - r.r) < 0.22 * WAVE_SPEED);
        if wave && !self.seen[1] {
            self.seen[1] = true;
            o.hop |= clear && dice() < by_level(level, [0.2, 0.2, 0.9]);
        }
        self.seen[1] &= wave;
        if b.t < self.next {
            return o;
        }
        self.next = b.t + by_level(level, [0.44, 0.32, 0.13]) * (0.7 + 0.6 * dice());
        let scooped = b.spoon.is_some_and(|(s, _)| s.at.distance(w.at + w.vel * 0.3) < s.r + 0.5);
        let fear = by_level(level, [0.7, 1.05, 1.8]);
        let jitter = Vec2::from_angle(dice() * TAU) * by_level(level, [0.6, 0.28, 0.1]);
        let pace = by_level(level, [0.7, 0.84, 1.0]);
        if self.side == 0.0 || dice() < 0.08 {
            self.side = if dice() < 0.5 { -1.0 } else { 1.0 };
        }
        // Cuánto espera a que su embestida coja fuerza.
        let hold = by_level(level, [0.0, 0.65, 0.9]);
        // Hacia dónde: al centro si peligra; si no, a ponerse entre el rival y el centro.
        let soon = rim.margin(w.at + w.vel * 0.25);
        self.stick = if scooped || margin.min(soon) < fear {
            // Al centro, rodeando al rival si está en medio; si la cuchara va al centro, fuera de ahí.
            let home = match b.spoon {
                Some((s, _)) if s.deep() && scooped => (w.at - s.at).normalize_or(-to),
                _ => (-w.at).normalize_or_zero(),
            };
            let block = far < 2.4 && to.dot(home) > 0.5 && rim.mean() > 2.6;
            if block && dice() < by_level(level, [0.5, 0.8, 1.0]) {
                let round = Vec2::new(-to.y, to.x);
                let round = if round.dot(home) + 0.05 * self.side >= 0.0 { round } else { -round };
                (round + home * 0.25).normalize_or_zero()
            } else {
                home
            }
        } else {
            let inside = foe.at * by_level(level, [0.95, 0.6, 0.5]);
            let ring = Vec2::new(-to.y, to.x) * self.side * 0.5;
            // Con la embestida lista, a distancia de lanzarse; si no, a rodear. Sin bote y con el rival listo para embestir, fuera de su alcance.
            let naked = w.hop_wait > 0.2 && foe.ram_wait < 0.3 && foe.stun.max(foe.skid) < 0.2;
            let gap = if naked { by_level(level, [2.3, 3.2, 3.8]) } else if w.ram_wait <= 0.4 && w.load > hold - 0.3 { by_level(level, [2.3, 2.3, 2.6]) } else { by_level(level, [2.9, 2.9, 3.6]) };
            let step = if far > gap {
                (inside - w.at).normalize_or_zero() * ((far - gap) * 0.9).min(1.0) + ring
            } else {
                // Hacer sitio sin recular hacia el borde: de lado y volviendo al centro.
                let out = w.at.normalize_or_zero();
                let edge = (-to).dot(out).max(0.0) * (1.0 - (margin - fear) / 2.6).clamp(0.0, 1.0);
                -to * ((gap - far) * 0.9).min(0.8) * (1.0 - edge) + ring * (1.0 + edge) - out * edge * 0.5
            };
            step * pace + jitter
        };
        o.stick = self.stick;
        // Embestir: que llegue, que el rival no pueda saltar y que, si falla, no acabe fuera.
        if w.ram_wait <= 0.0 && far < 3.3 && foe.y <= 0.0 {
            // Quien sabe mira todo el camino, con lo que está a punto de comerse la cuchara.
            let reach = by_level(level, [4.2, 4.2, 3.9]);
            let lands = |s: f32| {
                let p = w.at + to * s;
                rim.margin(p).min(b.jelly.goal.margin(p)) > 0.2 && !b.spoon.is_some_and(|(bite, _)| bite.holds(p))
            };
            let safe = if level == Difficulty::Hard { [0.4, 0.6, 0.8, 1.0].iter().all(|k| lands(k * reach)) } else { rim.margin(w.at + to * reach) > 0.2 };
            // ¿Saldría volando de la tarta? También cruzándola, cuando ya queda poca.
            let deadly = rim.margin(foe.at + to * 2.6 * w.punch()) < 0.2;
            let stuck = foe.stun > 0.1 || foe.skid > 0.0;
            // Quien encaja y no bota nunca, no sabe: no hay nada que temer.
            let lazy = !self.hops && self.naive >= 2;
            let pinned = stuck || foe.hop_wait > 0.35 || lazy;
            // Pegado y sin bote no se le escapa a nadie.
            let slow = foe.stun.max(foe.skid).max(foe.hop_wait) > 0.4 || lazy;
            let sure = slow && far < 1.9 && foe.vel.dot(to) < 2.0;
            // Empujar hacia el centro no saca a nadie: solo para quitárselo de encima en el borde.
            let inward = !deadly && foe.sunk < 0.3 && foe.at.dot(to) < 0.25 && margin > 1.4;
            let mut odds = by_level(level, [0.15, 0.38, 0.35]);
            odds += match (safe, sure) {
                (true, _) => by_level(level, [0.0, 0.1, 0.18]),
                (false, true) => 0.0,
                // Jugársela al borde es de principiante: quien sabe, ni lo intenta.
                (false, false) => by_level(level, [0.0, if far < 1.9 { -0.2 } else { -0.5 }, -1.0]),
            };
            // Recién recargada empuja poco: se guarda, salvo que el otro esté vendido o vaya fuera.
            if w.load < hold && !stuck && !deadly {
                odds -= by_level(level, [0.0, 0.4, 2.0]);
            }
            for (on, more) in [(foe.sunk > 0.3, [0.1, 0.3, 0.6]), (w.load > 0.9, [0.1, 0.25, 0.25]), (deadly, [0.05, 0.2, 0.45]), (pinned, [0.3, 0.4, 0.45]), (inward, [0.0, 0.0, -0.6])] {
                if on {
                    odds += by_level(level, more);
                }
            }
            if dice() < odds {
                o.ram = true;
                o.stick = (to + foe.vel * by_level(level, [0.0, 0.05, 0.1]) + jitter * 0.3).normalize_or(to);
            }
        }
        // Botar cerca de un rival asomado al borde.
        // Con la tarta en las últimas, mejor guardar la embestida: botar la retrasa.
        let spare = rim.mean() > 3.4;
        if !o.ram && clear && spare && w.hop_wait <= 0.0 && far < 3.4 && foe.y <= 0.0 && margin > 0.6 {
            let odds = by_level(level, [0.1, 0.0, 0.0]) + if rim.margin(foe.at + to * 1.6) < 0.2 && (room < margin || far < 2.0) { by_level(level, [0.08, 0.24, 0.36]) } else { 0.0 };
            o.hop |= dice() < odds;
        }
        o
    }
}

/// Mando: `load` es lo cargada que está la embestida, de 0 a 1, y llena su botón.
pub fn pad(ready: [bool; 2], load: f32) -> Pad {
    // A pasos, para no mandar un mensaje por fotograma.
    Pad::Twin { actions: ["¡EMBISTE!".into(), "¡BOTA!".into()], ready, charge: Some((load * 10.0) as u8 * 10) }
}

// ---------------------------------------------------------------- Mallas que tiemblan

/// Fila de la malla, de abajo por fuera a arriba por el centro.
#[derive(Clone, Copy)]
struct Row {
    /// Radio: `(borde + off) * k`.
    off: f32,
    k: f32,
    y: f32,
    /// Gallones de flan en la pared.
    flute: f32,
    /// Cordón de nata que marca el borde.
    icing: f32,
}

/// Perfil de la tarta, metido `inset` hacia dentro.
fn profile(inset: f32, icing: bool) -> Vec<Row> {
    const EDGE: f32 = 0.36;
    let mut v = vec![];
    for i in 0..=11 {
        let q = i as f32 / 11.0;
        v.push(Row { off: 0.5 * (1.0 - q).powf(1.7) - inset, k: 1.0, y: (H - EDGE) * q, flute: 1.0 - 0.75 * smooth(0.55, 1.0, q), icing: 0.0 });
    }
    for i in 1..=5 {
        let a = i as f32 / 5.0 * PI / 2.0;
        v.push(Row { off: EDGE * (a.cos() - 1.0) - inset, k: 1.0, y: H - EDGE + EDGE * a.sin(), flute: 0.25 * (1.0 - i as f32 / 5.0), icing: 0.0 });
    }
    for (off, bead) in [(0.42, 0.0), (0.44, 0.75), (0.5, 1.0), (0.56, 1.0), (0.62, 0.75), (0.64, 0.0)] {
        v.push(Row { off: -off - inset, k: 1.0, y: H, flute: 0.0, icing: if icing { bead } else { 0.0 } });
    }
    for i in 1..=19 {
        v.push(Row { off: -0.64 - inset, k: 1.0 - i as f32 / 19.0, y: H, flute: 0.0, icing: 0.0 });
    }
    // Por arriba la piel es más gruesa: ahí flota la fruta.
    v.iter_mut().for_each(|r| r.y *= 1.0 - 1.9 * inset / H);
    v
}

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn lin(c: Color) -> Vec4 {
    Vec4::from_array(c.to_linear().to_f32_array())
}

/// Colores de la tarta, ya en lineal: fresa arriba, leche en medio y naranja abajo.
struct Flavour {
    top: Vec4,
    milk: Vec4,
    base: Vec4,
}

impl Flavour {
    fn new(core: bool) -> Self {
        if core {
            Self { top: lin(hex(0xe01f4a)), milk: lin(hex(0xffe3dc)), base: lin(hex(0xf07a12)) }
        } else {
            Self { top: lin(hex(0xff5474)).with_w(0.5), milk: lin(hex(0xfff0ea)).with_w(0.62), base: lin(hex(0xffa53a)).with_w(0.5) }
        }
    }

    fn at(&self, q: f32) -> Vec4 {
        let m = smooth(0.36, 0.4, q) * (1.0 - smooth(0.5, 0.54, q));
        let c = if q < 0.45 { self.base } else { self.top };
        c.lerp(self.milk, m)
    }
}

/// Grosor de la piel translúcida.
const INSET: f32 = 0.2;

/// Malla viva: la piel translúcida de la tarta o su corazón opaco.
struct Skin {
    mesh: Handle<Mesh>,
    rows: Vec<Row>,
    rays: usize,
    core: bool,
}

/// Dónde está cada punto de la malla, su normal y su color, tal como tiembla ahora mismo.
fn mould(j: &Jelly, rows: &[Row], rays: usize, core: bool, warn: Option<(Bite, f32)>) -> [Vec<Vec4>; 3] {
    let n = rows.len() * rays;
    let (mut pos, mut nor, mut col) = (Vec::with_capacity(n), vec![Vec4::ZERO; n], Vec::with_capacity(n));
    let flavour = Flavour::new(core);
    let (cream, alarm, light) = (lin(hex(0xfff6e6)), lin(hex(0xfff04a)), lin(hex(0xffd9e2)));
    for r in rows {
        for i in 0..rays {
            let a = i as f32 / rays as f32 * TAU;
            let dir = Vec2::from_angle(a);
            let rim = j.rim.along(a);
            let ridge = 0.17 * (a * 9.0).sin().abs() * r.flute * smooth(R0 - 0.45, R0 - 0.05, rim);
            let p = dir * (((rim + r.off) * r.k).max(0.0) + ridge);
            pos.push(j.warp(Vec3::new(p.x, r.y + 0.07 * r.icing, p.y)).extend(1.0));
            let mut c = flavour.at(r.y / H);
            // La cresta de una onda clarea: se ve venir.
            let wave = (j.crest(p) * 2.6).clamp(0.0, 0.8) * smooth(0.5, 0.9, r.y / H);
            let deep = (-j.dent(p) * 0.55).clamp(0.0, 0.35);
            c = (c * Vec3::splat(1.0 - deep).extend(1.0)).lerp(light.with_w(0.9), wave);
            if r.icing > 0.0 {
                c = c.lerp(cream, r.icing);
            }
            if let Some((b, blink)) = warn.filter(|w| w.0.holds(p)) {
                let near = smooth(b.r, b.r - 0.25, p.distance(b.at));
                c = c.lerp(alarm.with_w(0.92), near * (0.5 + 0.45 * blink));
            }
            col.push(c);
        }
    }
    let glint = Vec3::new(0.38, 0.72, 0.58).normalize();
    for (k, row) in rows.iter().enumerate() {
        for i in 0..rays {
            let at = |i: usize, k: usize| pos[k * rays + i % rays].truncate();
            let du = at(i + 1, k) - at(i + rays - 1, k);
            let dv = at(i, (k + 1).min(rows.len() - 1)) - at(i, k.saturating_sub(1));
            let n = if row.k < 1e-3 { Vec3::Y } else { dv.cross(du).normalize_or(Vec3::Y) };
            let id = k * rays + i;
            nor[id] = n.extend(0.0);
            if !core {
                // Reflejo ancho y pintado, sin brillo de plástico: baila con cada temblor.
                let g = 0.5 * n.dot(glint).max(0.0).powi(14);
                col[id] = col[id].lerp(Vec4::new(1.0, 0.94, 0.94, (col[id].w + 0.25).min(1.0)), g);
            }
        }
    }
    [pos, nor, col]
}

/// Caras de una rejilla cerrada en `u`, con el exterior hacia fuera.
fn faces(rows: usize, rays: usize) -> Vec<u32> {
    let mut idx = Vec::with_capacity(rows * rays * 6);
    for k in 0..rows - 1 {
        for i in 0..rays {
            let [a, b, c, d] = [k * rays + i, k * rays + (i + 1) % rays, (k + 1) * rays + i, (k + 1) * rays + (i + 1) % rays].map(|v| v as u32);
            idx.extend([a, c, b, b, c, d]);
        }
    }
    idx
}

/// Malla que se retoca en cada fotograma sin crear otra.
fn living(pos: &[Vec4], nor: &[Vec4], col: &[Vec4], idx: Vec<u32>) -> Mesh {
    let grain = Tex::Plain.finish().scale;
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos.iter().map(|p| p.truncate().to_array()).collect::<Vec<_>>())
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, nor.iter().map(|p| p.truncate().to_array()).collect::<Vec<_>>())
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, pos.iter().map(|p| [p.x * grain, p.y * grain]).collect::<Vec<_>>())
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_1, pos.iter().map(|p| [p.z * grain, Tex::Plain.layer()]).collect::<Vec<_>>())
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, col.iter().map(|c| c.to_array()).collect::<Vec<_>>())
        .with_inserted_indices(Indices::U32(idx))
}

fn refresh(meshes: &mut Assets<Mesh>, mesh: &Handle<Mesh>, [pos, nor, col]: [Vec<Vec4>; 3]) {
    let Some(m) = meshes.get_mut(mesh) else { return };
    let flat = |v: Vec<Vec4>| v.into_iter().map(|p| p.truncate().to_array()).collect::<Vec<_>>();
    m.insert_attribute(Mesh::ATTRIBUTE_POSITION, flat(pos));
    m.insert_attribute(Mesh::ATTRIBUTE_NORMAL, flat(nor));
    if !col.is_empty() {
        m.insert_attribute(Mesh::ATTRIBUTE_COLOR, col.into_iter().map(|c| c.to_array()).collect::<Vec<_>>());
    }
}

/// Gelatina translúcida y mate. `after`: se dibuja encima de la otra gelatina.
fn gummy(kit: &mut Kit, after: bool) -> Handle<StandardMaterial> {
    kit.material(if after { "gelatina de traje" } else { "gelatina" }, Color::WHITE, |c| StandardMaterial {
        base_color: c, alpha_mode: AlphaMode::Blend, perceptual_roughness: 0.74, reflectance: 0.22, depth_bias: if after { 60.0 } else { 0.0 }, ..default()
    })
}

impl Skin {
    fn new(kit: &mut Kit, j: &Jelly, core: bool) -> (Self, Entity) {
        let (rows, rays) = (profile(if core { INSET } else { 0.0 }, !core), if core { 72 } else { 144 });
        let [pos, nor, col] = mould(j, &rows, rays, core, None);
        let mesh = kit.meshes.add(living(&pos, &nor, &col, faces(rows.len(), rays)));
        let e = if core {
            let m = kit.mats.toy.clone();
            kit.commands.spawn((Mesh3d(mesh.clone()), MeshMaterial3d(m), Transform::IDENTITY, NoFrustumCulling)).id()
        } else {
            let m = gummy(kit, false);
            kit.commands.spawn((Mesh3d(mesh.clone()), MeshMaterial3d(m), Transform::IDENTITY, NoFrustumCulling, NotShadowCaster)).id()
        };
        (Self { mesh, rows, rays, core }, e)
    }

    fn shake(&self, meshes: &mut Assets<Mesh>, j: &Jelly, warn: Option<(Bite, f32)>) {
        refresh(meshes, &self.mesh, mould(j, &self.rows, self.rays, self.core, warn));
    }
}

// ---------------------------------------------------------------- Los luchadores

const BELLY: [usize; 2] = [34, 22];
/// Tamaño de los luchadores sobre la tarta.
const SIZE: f32 = 1.36;

/// Traje de gelatina recién nacido: en cuanto el avatar tenga huesos, se cuelga de su tronco.
#[derive(Component)]
struct Suit(Entity);

fn dress(mut commands: Commands, q: Query<(Entity, &Suit)>, avatars: Query<&AvatarParts>) {
    for (e, s) in &q {
        if let Ok(p) = avatars.get(s.0) {
            commands.entity(p.joints[crate::avatar::rig::TORSO]).add_child(e);
            commands.entity(e).remove::<Suit>().insert(Visibility::Inherited);
        }
    }
}

/// Muelles del cuerpo: la barriga va siempre un poco tarde.
#[derive(Default)]
struct Body {
    belly: Handle<Mesh>,
    suit: Option<Entity>,
    /// Lo hinchado que va: según se carga su embestida, de 0 a 1.
    puff: f32,
    /// Lo que brilla, y lo que brillaba la última vez que se pintó.
    glow: [f32; 2],
    /// Cuándo suelta la próxima chispa.
    spark: f32,
    lag: Vec3,
    lag_v: Vec3,
    /// Onda que recorre la barriga tras un golpe.
    ripple: f32,
    ripple_v: f32,
    squash: f32,
    squash_v: f32,
    last: Vec3,
    last_v: Vec3,
}

/// La barriga: redonda, con ombligo y su faja de sumo, deformada por lo que arrastra.
/// `paint`: también el color, con lo que brille de 0 a 1.
fn belly(c: Color, lag: Vec3, ripple: f32, paint: Option<f32>) -> [Vec<Vec4>; 3] {
    let [nu, nv] = BELLY;
    let (mut pos, mut nor, mut col) = (vec![], vec![], vec![]);
    // A tope, la faja crece y se vuelve de oro.
    let hem = -0.44 + 0.4 * paint.unwrap_or(0.0);
    let (body, band, trim) = (lin(lighten(c, 0.12)), lin(hex(0xfffaf0)), lin(darken(c, 0.35)));
    for k in 0..=nv {
        for i in 0..nu {
            let d = sphere_dir(i as f32 / nu as f32, k as f32 / nv as f32);
            // Lo de delante y a media altura se mueve más.
            let loose = (0.35 + 0.65 * (0.5 + 0.5 * d.z).powi(2)) * (1.0 - 0.55 * d.y.abs());
            let belt = smooth(-0.78, -0.72, d.y) * (1.0 - smooth(-0.44, -0.38, d.y));
            let navel = 0.07 * (-(d.xy() - Vec2::new(0.0, -0.06)).length_squared() * 90.0).exp() * f32::from(d.z > 0.0);
            let wave = ripple * 0.13 * (d.y * 5.0 + d.x * 2.0).cos() * loose;
            let r = Vec3::new(0.47, 0.41, 0.45) * (1.0 + wave + 0.05 * belt - navel);
            pos.push((Vec3::new(0.0, 0.1, 0.03) + d * r + lag * loose).extend(1.0));
            nor.push((d / Vec3::new(0.47, 0.41, 0.45)).normalize().extend(0.0));
            if let Some(hot) = paint {
                let shine = 0.55 * d.dot(Vec3::new(0.35, 0.75, 0.55).normalize()).max(0.0).powi(9);
                let glow = body.lerp(Vec4::ONE, shine).with_w(0.8) * Vec3::splat(0.86 + 0.2 * (0.5 - 0.5 * d.y)).extend(1.0);
                let sash = smooth(-0.78, -0.72, d.y) * (1.0 - smooth(hem, hem + 0.06, d.y));
                let edge = smooth(-0.78, -0.72, d.y) * (1.0 - smooth(-0.7, -0.66, d.y)) + smooth(hem - 0.06, hem - 0.02, d.y) * (1.0 - smooth(hem + 0.02, hem + 0.06, d.y));
                // A tope, el color se aviva.
                let glow = glow.lerp((lin(lighten(c, 0.3)) * 1.25).min(Vec4::ONE).with_w(1.0), 0.8 * hot);
                let band = band.lerp(lin(hex(0xffc21a)), hot);
                col.push(glow.lerp(band.lerp(trim, edge), sash));
            }
        }
    }
    [pos, nor, col]
}

/// Viste a un avatar de luchador. Devuelve su traje y la malla de su barriga.
fn suit_up(kit: &mut Kit, avatar: Entity, c: Color) -> (Entity, Handle<Mesh>) {
    let [pos, nor, col] = belly(c, Vec3::ZERO, 0.0, Some(0.0));
    // En `sphere_dir`, `u` avanza al revés que los ángulos de la tarta.
    let idx = faces(BELLY[1] + 1, BELLY[0]).chunks(3).flat_map(|t| [t[0], t[2], t[1]]).collect();
    let mesh = kit.meshes.add(living(&pos, &nor, &col, idx));
    let m = gummy(kit, true);
    let e = kit.commands.spawn((Mesh3d(mesh.clone()), MeshMaterial3d(m), Transform::IDENTITY, Visibility::Hidden, NoFrustumCulling, Suit(avatar))).id();
    // El nudo de la faja, por detrás, y sus flecos por delante.
    let mut g = Geo::new();
    g.tex(Tex::Cloth).rounded_box(Vec3::new(0.0, -0.13, -0.39), Vec3::new(0.11, 0.09, 0.05), 0.04, hex(0xfffaf0));
    for k in 0..5 {
        let x = (k as f32 - 2.0) * 0.07;
        g.capsule(Vec3::new(x, -0.19, 0.36 - x * x), Vec3::new(x * 1.2, -0.38, 0.35 - x * x), 0.022, 0.026, if k % 2 == 0 { hex(0xfffaf0) } else { darken(c, 0.25) });
    }
    let knot = kit.toy(g, Transform::IDENTITY);
    kit.adopt(e, &[knot]);
    kit.adopt(avatar, &[e]);
    (e, mesh)
}

impl Body {
    /// Un golpe seco: la barriga tiembla.
    fn slap(&mut self, k: f32) {
        self.ripple_v += k * 20.0;
    }

    fn step(&mut self, at: Vec3, yaw: f32, squat: f32, dt: f32) {
        let v = (at - self.last) / dt.max(1e-3);
        // Un cambio de sitio de golpe no es un tirón.
        let pull = if v.length() < 24.0 { (v - self.last_v) / dt.max(1e-3) } else { Vec3::ZERO };
        (self.last, self.last_v) = (at, if v.length() < 24.0 { v } else { Vec3::ZERO });
        let pull = Quat::from_rotation_y(-yaw) * pull.clamp_length_max(60.0);
        for _ in 0..3 {
            let h = dt / 3.0;
            self.lag_v += (-self.lag * 150.0 - self.lag_v * 4.6 - pull * 0.5) * h;
            self.lag = (self.lag + self.lag_v * h).clamp_length_max(0.2);
            self.ripple_v += (-self.ripple * 260.0 - self.ripple_v * 4.2) * h;
            self.ripple = (self.ripple + self.ripple_v * h).clamp(-1.4, 1.4);
            self.squash_v += ((squat - self.squash) * 210.0 - self.squash_v * 8.0 - pull.y * 0.12) * h;
            self.squash = (self.squash + self.squash_v * h).clamp(-0.34, 0.26);
        }
    }

    /// Estirado y aplastado, conservando el volumen.
    fn scale(&self) -> Vec3 {
        let y = 1.0 + self.squash;
        Vec3::new(1.0 / y.sqrt(), y, 1.0 / y.sqrt()) * SIZE
    }
}

// ---------------------------------------------------------------- Decorado

/// La nata que rodea la tarta y dónde se queda clavado quien cae.
const CREAM_Y: f32 = 0.34;
const POOL: f32 = 5.95;
const TABLE: f32 = -1.1;

fn macaron(c: Color) -> Geo {
    let mut g = Geo::new();
    let fill = lighten(c, 0.62);
    g.tex(Tex::Sand);
    for (y, flip) in [(0.0, false), (0.52, true)] {
        let q = |r: f32, h: f32| if flip { (r, y + h) } else { (r, 0.34 - h) };
        let mut p = vec![q(1.0, 0.0), q(1.04, 0.05), q(1.02, 0.1), q(0.98, 0.13), q(0.97, 0.18), q(0.86, 0.27), q(0.6, 0.33), q(0.0, 0.36)];
        if !flip {
            p.reverse();
        }
        g.lathe(Vec3::ZERO, &p, 40, c);
    }
    g.tex(Tex::Plain).lathe(Vec3::ZERO, &[(0.9, 0.32), (0.96, 0.38), (0.96, 0.48), (0.9, 0.54)], 36, fill);
    for k in 0..34 {
        // El «pie» rugoso de cada tapa.
        let a = k as f32 / 34.0 * TAU;
        let d = Vec3::new(a.cos(), 0.0, a.sin()) * 0.99;
        g.tex(Tex::Sand).ellipsoid_res(d + Vec3::Y * 0.31, Vec3::new(0.09, 0.055, 0.09), lighten(c, 0.12), 7, 5).ellipsoid_res(d + Vec3::Y * 0.55, Vec3::new(0.09, 0.055, 0.09), lighten(c, 0.12), 7, 5);
    }
    g
}

/// Rosetón de nata de manga pastelera.
fn rosette(g: &mut Geo, at: Vec3, r: f32, c: Color) {
    g.tex(Tex::Snow).surface(30, 9, true, |u, v| {
        let a = -u * TAU;
        let w = r * (1.0 - v).powf(0.72) * (1.0 + 0.13 * ((a + v * 2.6) * 6.0).cos());
        at + Vec3::new(a.cos() * w, r * 1.15 * v, a.sin() * w)
    }, |_, _| c);
}

fn cherry(c: Color) -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Plain).ellipsoid(Vec3::Y * 0.3, Vec3::new(0.34, 0.31, 0.34), c).ellipsoid_res(Vec3::new(0.12, 0.47, 0.17), Vec3::new(0.07, 0.05, 0.05), lighten(c, 0.55), 8, 6);
    g.tex(Tex::Bark).tube(&[Vec3::Y * 0.56, Vec3::new(0.04, 0.8, 0.0), Vec3::new(0.18, 1.02, 0.02)], 0.028, hex(0x6f8f3a));
    g
}

fn cupcake(wrap: Color, top: Color) -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Cloth).surface(48, 4, true, |u, v| {
        let a = -u * TAU;
        let r = (0.72 + 0.3 * v) * (1.0 + 0.035 * (a * 24.0).cos());
        Vec3::new(a.cos() * r, v * 0.95, a.sin() * r)
    }, |p, _| mix(darken(wrap, 0.12), lighten(wrap, 0.12), (p.y / 0.95).clamp(0.0, 1.0)));
    g.tex(Tex::Sand).ellipsoid(Vec3::Y * 0.95, Vec3::new(1.06, 0.3, 1.06), hex(0xe2a765));
    g.tex(Tex::Snow).surface(40, 26, true, |u, v| {
        // Espiral de crema, vuelta a vuelta.
        let a = -u * TAU;
        let turn = (v * 3.4 + u).fract();
        let r = 0.98 * (1.0 - v).powf(0.8) * (0.86 + 0.16 * (turn * PI).sin()) + 0.02;
        Vec3::new(a.cos() * r, 1.02 + 1.0 * v, a.sin() * r)
    }, |_, _| top);
    for k in 0..26usize {
        let (a, v) = (dice(k) * TAU, 0.1 + 0.6 * dice(k + 30));
        let r = 0.96 * (1.0 - v).powf(0.8);
        g.tex(Tex::Plain).capsule(Vec3::new(a.cos() * r, 1.06 + v, a.sin() * r), Vec3::new(a.cos() * r + 0.08 * dice(k + 60), 1.13 + v, a.sin() * r - 0.06), 0.022, 0.022, PLAYER_COLORS[k % 8]);
    }
    g
}

fn teapot(c: Color) -> Geo {
    let mut g = Geo::new();
    let gold = hex(0xf2c458);
    g.tex(Tex::Plain).lathe(Vec3::ZERO, &[(0.0, 0.0), (0.62, 0.0), (0.66, 0.08), (0.95, 0.42), (1.08, 0.8), (1.02, 1.2), (0.74, 1.5), (0.5, 1.6)], 44, c);
    g.lathe(Vec3::Y * 1.58, &[(0.52, 0.0), (0.54, 0.05), (0.4, 0.2), (0.12, 0.3), (0.0, 0.3)], 40, lighten(c, 0.2)).ball(Vec3::Y * 1.98, 0.13, gold);
    g.torus(Vec3::Y * 1.6, 0.53, 0.035, gold).torus(Vec3::Y * 0.06, 0.65, 0.04, gold);
    g.tube_tapered(&[Vec3::new(0.85, 0.6, 0.0), Vec3::new(1.3, 0.75, 0.0), Vec3::new(1.5, 1.15, 0.0), Vec3::new(1.78, 1.45, 0.0)], |t| 0.24 - 0.13 * t, c);
    g.tube(&(0..=10).map(|k| { let a = -1.25 + 2.5 * k as f32 / 10.0; Vec3::new(-0.92 - 0.55 * a.cos(), 0.85 + 0.5 * a.sin(), 0.0) }).collect::<Vec<_>>(), 0.09, gold);
    for k in 0..9 {
        // Ramilletes pintados alrededor.
        let a = k as f32 / 9.0 * TAU;
        let d = Vec3::new(a.cos(), 0.0, a.sin());
        for p in 0..5 {
            let b = p as f32 / 5.0 * TAU;
            g.ellipsoid_res(d * 1.06 + Vec3::new(-a.sin() * b.cos() * 0.11, 0.84 + 0.11 * b.sin(), a.cos() * b.cos() * 0.11), Vec3::splat(0.065), hex(0xff7fae), 8, 6);
        }
        g.ball(d * 1.09 + Vec3::Y * 0.84, 0.05, gold);
    }
    g
}

fn teacup(c: Color) -> Geo {
    let mut g = Geo::new();
    let gold = hex(0xf2c458);
    g.tex(Tex::Plain).lathe(Vec3::ZERO, &[(0.0, 0.0), (0.7, 0.0), (1.35, 0.16), (1.4, 0.2), (1.35, 0.22), (0.7, 0.08), (0.0, 0.08)], 44, lighten(c, 0.35));
    g.lathe(Vec3::Y * 0.08, &[(0.0, 0.0), (0.4, 0.0), (0.45, 0.08), (0.8, 0.4), (0.92, 0.95), (0.88, 0.95), (0.76, 0.42), (0.0, 0.2)], 44, c);
    g.lathe(Vec3::Y * 0.86, &[(0.86, 0.0), (0.0, 0.0)], 40, hex(0xa8602c));
    g.torus(Vec3::Y * 1.03, 0.9, 0.03, gold).torus(Vec3::Y * 0.2, 1.38, 0.03, gold);
    g.tube(&(0..=10).map(|k| { let a = -1.3 + 2.6 * k as f32 / 10.0; Vec3::new(0.82 + 0.4 * a.cos(), 0.6 + 0.28 * a.sin(), 0.0) }).collect::<Vec<_>>(), 0.07, c);
    g
}

/// Bastón de caramelo a rayas de altura `h`.
fn candy_cane(h: f32, r: f32, c: Color) -> Geo {
    let mut g = Geo::new();
    let line = |t: f32| if t < 0.7 { Vec3::Y * h * t / 0.7 } else { let a = (t - 0.7) / 0.3 * PI * 1.05; Vec3::new(h * 0.13 * (1.0 - a.cos()), h + h * 0.13 * a.sin(), 0.0) };
    let n = 60;
    let pts: Vec<Vec3> = (0..=n).map(|k| line(k as f32 / n as f32)).collect();
    let mut t = Geo::new();
    t.tex(Tex::Plain).tube(&pts, r, Color::WHITE);
    t.paint(|p, _| if ((p.y * 1.1 + p.x.atan2(p.z) / TAU) * 1.1).rem_euclid(1.0) < 0.5 { c } else { hex(0xfffaf4) });
    g.append(&t, Transform::IDENTITY);
    g
}

/// Cucharón de postre: el hueco mira arriba y el mango sale hacia +X.
fn spoon() -> Geo {
    let mut bowl = Geo::new();
    let c = hex(0xe4e9f4);
    bowl.tex(Tex::Metal).lathe(Vec3::ZERO, &[(0.0, -0.46), (0.42, -0.41), (0.76, -0.22), (0.95, 0.03), (0.89, 0.05), (0.7, -0.14), (0.38, -0.31), (0.0, -0.36)], 40, c);
    let mut g = Geo::new();
    g.append(&bowl, Transform::from_scale(Vec3::new(1.42, 1.0, 1.08)));
    let line: Vec<Vec3> = (0..=16).map(|k| { let t = k as f32 / 16.0; Vec3::new(1.22 + 5.8 * t, 0.02 + 0.55 * (t * PI).sin() + 0.25 * t, 0.0) }).collect();
    let mut stem = Geo::new();
    stem.tex(Tex::Metal).tube_tapered(&line, |t| 0.12 + 0.15 * t * t, c);
    stem.ellipsoid(line[16], Vec3::new(0.62, 0.17, 0.42), c).ellipsoid(line[16] + Vec3::Y * 0.13, Vec3::new(0.34, 0.09, 0.22), hex(0xf2c458));
    g.append(&stem, Transform::IDENTITY);
    g
}

/// Por dónde anda la cuchara, `t` segundos después del aviso: sitio y cabeceo.
fn spoon_path(b: &Bite, t: f32) -> Option<(Vec3, f32)> {
    let up = |p: Vec2, y: f32| Vec3::new(p.x, y, p.y);
    let out = handle_way(b);
    // En los bocados de delante espera baja y a un lado, para no taparle la pelea a la cámara.
    let front = smooth(0.0, 3.0, b.at.y);
    let (wide, tall) = (1.9 + 1.9 * front, 3.1 - 2.2 * front);
    let over = up(b.at + out * wide, H + tall);
    let keys = [
        (0.0, over + up(out * 6.0, 7.5), 0.9),
        (0.6, over, 0.75),
        (WARN - 0.3, over + Vec3::Y * 0.35, 0.95),
        (WARN - 0.04, up(b.at + out * 1.0, H + 0.1), 0.95),
        (WARN + 0.16, up(b.at - out * 0.1, H - 0.75), 0.55),
        (WARN + 0.5, up(b.at + out * (0.2 + 1.2 * front), H + 1.7 - 1.0 * front), 0.3),
        (WARN + 1.0, up(b.at + out * (1.4 + 2.6 * front), H + 3.4 - 2.0 * front), 0.4),
        (WARN + 1.7, over + up(out * 7.0, 9.0), 0.7),
    ];
    let i = keys.iter().rposition(|k| k.0 <= t)?;
    let (a, b) = (keys.get(i)?, keys.get(i + 1)?);
    let k = smooth(0.0, 1.0, (t - a.0) / (b.0 - a.0));
    let bob = 0.09 * (t * 9.0).sin() * smooth(0.5, 0.8, t) * smooth(WARN - 0.2, WARN - 0.5, t);
    Some((a.1.lerp(b.1, k) + Vec3::Y * bob, a.2 + (b.2 - a.2) * k))
}

/// Hacia dónde sale el mango: hacia fuera, pero sin cruzarse por delante de la cámara.
fn handle_way(b: &Bite) -> Vec2 {
    let d = b.at.normalize_or(Vec2::X);
    let x = if d.x.abs() < 0.5 { 0.9 * if d.x < 0.0 { -1.0 } else { 1.0 } } else { d.x };
    Vec2::new(x, d.y.min(-0.15)).normalize()
}

/// Pisos de las torres de macarons del público.
const FLOORS: usize = 2;

/// Sitio del público: torres de macarons a los lados.
fn perch(k: usize) -> Vec3 {
    let s = if k.is_multiple_of(2) { -1.0 } else { 1.0 };
    let row = (k / 2) as f32;
    Vec3::new(s * (7.95 - 0.7 * row), TABLE + FLOORS as f32 * 0.88 * 1.05, -3.2 - 2.3 * row)
}

/// La merienda. En la foto de la tarjeta (`photo`) el jardín es un seto y un cielo de cartón.
fn scenery(kit: &mut Kit, photo: bool) -> Vec<Entity> {
    let set = kit.scenery("jelly_sumo", usize::from(photo), || {
        let mut g = Geo::new();
        // Mantel de cuadros sobre una mesa enorme, con puntilla en el borde del fondo.
        g.tex(Tex::Gingham).block(Vec3::new(0.0, TABLE - 0.5, 4.0), Vec3::new(34.0, 0.5, 22.0), hex(0xffc9d4));
        for k in 0..46 {
            g.tex(Tex::Cloth).ellipsoid_res(Vec3::new(k as f32 * 1.5 - 33.7, TABLE - 0.25, -18.1), Vec3::new(0.78, 0.5, 0.12), Color::WHITE, 14, 8);
        }
        // Plato de porcelana con ribete dorado y lunares, y su pie.
        let china = hex(0xdcecf5);
        g.tex(Tex::Plain).lathe(Vec3::ZERO, &[(3.4, TABLE), (3.6, TABLE + 0.1), (2.2, -0.62), (5.2, -0.42), (7.6, -0.02), (7.75, 0.1), (7.62, 0.14), (6.6, -0.05), (0.0, -0.05)], 72, china);
        g.torus(Vec3::Y * 0.1, 7.7, 0.07, hex(0xf2c458));
        for k in 0..30 {
            let a = k as f32 / 30.0 * TAU;
            g.ellipsoid_res(Vec3::new(a.cos() * 7.2, 0.06, a.sin() * 7.2), Vec3::new(0.16, 0.03, 0.16), if k % 2 == 0 { hex(0x7fd0f0) } else { hex(0xff9ac0) }, 10, 5);
        }
        // El foso de nata, batido a cucharadas.
        g.tex(Tex::Snow).surface(230, 22, true, |u, v| {
            let a = -u * TAU;
            let r = 1.0 + 5.9 * (1.0 - v) + 0.12 * (a * 11.0).sin() * (1.0 - v);
            let dome = (v * 4.0).min(1.0).powf(0.6);
            Vec3::new(a.cos() * r, -0.05 + dome * (CREAM_Y - 0.02 + 0.13 * (a * 19.0 + v * 20.0).sin() + 0.05 * (a * 7.0 - v * 26.0).cos()), a.sin() * r)
        }, |p, _| mix(hex(0xe2bd96), hex(0xfbf0e0), smooth(0.1, 0.42, p.y)));
        for k in 0..26 {
            let a = (k as f32 + 0.5) / 26.0 * TAU;
            rosette(&mut g, Vec3::new(a.cos() * 6.72, 0.1, a.sin() * 6.72), 0.36, if k % 2 == 0 { hex(0xfffcf5) } else { hex(0xffd3e0) });
        }
        // Merienda alrededor: tetera, tazas, magdalenas, macarons, bastones de caramelo.
        g.append(&teapot(hex(0x8fd6e8)), put(-11.6, TABLE, -11.0, 0.35, 3.3));
        g.append(&teacup(hex(0xffb4cc)), put(11.8, TABLE, -10.4, 0.5, 2.5));
        g.append(&teacup(hex(0xa8e0b4)), put(-14.6, TABLE, -2.6, 2.6, 1.9));
        for (x, z, s, w, t) in [(14.8, -4.2, 1.8, 0x6cc870, 0xffe08a), (-13.0, 4.6, 1.3, 0xff8a5c, 0xffd0e0), (13.6, 3.8, 1.4, 0x5fa8f5, 0xfff4e4)] {
            g.append(&cupcake(hex(w), hex(t)), put(x, TABLE, z, x, s));
            g.append(&cherry(hex(0xd8203c)), put(x, TABLE + 1.92 * s, z, x * 2.0, s * 0.8));
        }
        for s in [-1.0f32, 1.0] {
            g.append(&candy_cane(6.4, 0.34, if s < 0.0 { hex(0xf0485c) } else { hex(0x35b89a) }), put(s * 9.6, TABLE, -8.2, if s < 0.0 { PI } else { 0.0 }, 1.0));
            rosette(&mut g, Vec3::new(s * 9.6, TABLE, -8.2), 0.95, hex(0xfffcf5));
        }
        bunting(&mut g, Vec3::new(-9.6, 5.1, -8.2), Vec3::new(0.0, 5.9, -9.6), 0.55);
        bunting(&mut g, Vec3::new(0.0, 5.9, -9.6), Vec3::new(9.6, 5.1, -8.2), 0.55);
        // Las seis torres están siempre, haya público o no.
        for k in 0..6 {
            let at = perch(k);
            for f in 0..FLOORS {
                let c = [0xffa9c8, 0xb7e3a4, 0xffd37a, 0xc6b0f5, 0x9adcf0][(k * 2 + f) % 5];
                g.append(&macaron(hex(c)), put(at.x + 0.09 * (f as f32 * 2.1).sin(), TABLE + f as f32 * 0.88 * 1.05, at.z, k as f32 + f as f32, 1.05));
            }
        }
        // Azucarillos, fresas y grageas sueltas por el mantel.
        for k in 0..46usize {
            let (x, z) = ((dice(k + 3) * 2.0 - 1.0) * 17.0, -16.0 + 27.0 * dice(k + 50));
            if Vec2::new(x, z).length() < 8.6 || (0..6).any(|c| perch(c).xz().distance(Vec2::new(x, z)) < 1.7) {
                continue;
            }
            match k % 4 {
                0 => { g.tex(Tex::Snow).rounded_box_q(Vec3::new(x, TABLE + 0.3, z), Quat::from_rotation_y(k as f32), Vec3::splat(0.32), 0.07, hex(0xfffaf4)); }
                1 => { g.append(&cherry(hex(0xd8203c)), put(x, TABLE, z, k as f32, 1.2)); }
                _ => { g.tex(Tex::Plain).capsule(Vec3::new(x, TABLE + 0.1, z), Vec3::new(x + 0.42 * (k as f32).cos(), TABLE + 0.1, z + 0.42 * (k as f32).sin()), 0.11, 0.11, PLAYER_COLORS[k % 8]); }
            }
        }
        // El jardín, visto desde la mesa: seto, árboles y flores enormes.
        if photo {
            g.tex(Tex::Plain).block(Vec3::new(0.0, 8.0, -34.0), Vec3::new(60.0, 22.0, 0.2), hex(0x9fdcff));
            for k in 0..15usize {
                g.append(&props::bush([hex(0x5fb04c), hex(0x8ccb58)][k % 2], k as f32), put((k as f32 - 7.0) * 4.6, -4.0, -27.0 - 3.0 * dice(k), k as f32, 5.0 + 2.0 * dice(k + 4)));
            }
        } else {
            ground(&mut g, Tex::Grass, -15.0, 190.0, hex(0xb9e07e));
            hills(&mut g, Tex::Grass, -16.0, -96.0, hex(0x9ed06c));
            for k in 0..11usize {
                let x = (k as f32 - 5.0) * 11.0 + 5.0 * dice(k);
                g.append(&props::tree(mix(hex(0x5fb04c), hex(0xb8dc5c), dice(k + 5)), k as f32), put(x, -15.0, -52.0 - 16.0 * dice(k + 9), k as f32, 8.0 + 3.5 * dice(k + 13)));
                g.append(&props::bush([hex(0x4fa348), hex(0x78bf4e)][k % 2], k as f32), put(x + 4.0, -15.0, -38.0, k as f32, 7.0));
                g.append(&props::flowers([hex(0xff7fb0), hex(0xffd24a), hex(0xffffff), hex(0xc08cff)][k % 4], k as f32), put(x - 2.0, -14.6, -33.0, k as f32, 15.0));
            }
        }
        g
    });
    let mut kids = vec![set];
    kids.extend(mist(kit, 5, hex(0x3c3230), Vec3::new(13.0, 4.0, 11.0)));
    // Mariposas que cruzan por el fondo.
    for k in 0..5usize {
        let way = if k % 2 == 0 { 1.0 } else { -1.0 };
        let mut b = Geo::new();
        b.tex(Tex::Plain).capsule(Vec3::X * -0.2, Vec3::X * 0.2, 0.05, 0.05, COAL);
        for s in [-1.0f32, 1.0] {
            let q = Quat::from_rotation_x(-s * 0.7);
            for (x, r) in [(0.14, 0.32), (-0.16, 0.23)] {
                b.append(Geo::new().tex(Tex::Cloth).ellipsoid_res(Vec3::new(x, 0.0, s * r), Vec3::new(r * 0.85, 0.03, r), [hex(0xffb03a), hex(0x7fb8ff), hex(0xff86b8)][k % 3], 14, 6), Transform::from_rotation(q));
            }
        }
        let e = kit.toy(b, put(-12.0 + 6.0 * k as f32, 4.2 + 1.8 * dice(k), -7.0 - 3.0 * dice(k + 4), if way > 0.0 { 0.0 } else { PI }, 1.0));
        kit.commands.entity(e).insert(Cross { velocity: Vec3::X * way * (0.8 + dice(k)), limit: 17.0 });
        kids.push(e);
    }
    if !photo {
        kids.extend(crate::sky::spawn(kit, hex(0xffe9ee), hex(0x5cb4f2)));
    }
    kids
}

/// Fruta en suspensión: dónde está en reposo y cómo va girada.
type Fruit = (Entity, Vec3, Quat);

fn fruit(kit: &mut Kit) -> Vec<Fruit> {
    let m = kit.mats.toy.clone();
    (0..120usize)
        .map(|k| {
            let kind = k % 4;
            let mesh = kit.cached_kind("fruta de gelatina", kind, || {
                let mut g = Geo::new();
                match kind {
                    // Arándano, rodaja de kiwi, gajo de naranja y dado de piña.
                    0 => { g.tex(Tex::Plain).ball(Vec3::ZERO, 0.17, hex(0x3b3f9a)).ball(Vec3::Y * 0.14, 0.06, hex(0x6a70c8)); }
                    1 => {
                        g.tex(Tex::Plain).cylinder(Vec3::Y * -0.04, 0.25, 0.08, 0.03, hex(0x7cc23c)).cylinder(Vec3::Y * -0.05, 0.09, 0.1, 0.02, hex(0xf2f7cf));
                        for i in 0..9 {
                            let a = i as f32 / 9.0 * TAU;
                            g.ball(Vec3::new(a.cos() * 0.13, 0.04, a.sin() * 0.13), 0.018, COAL).ball(Vec3::new(a.cos() * 0.13, -0.04, a.sin() * 0.13), 0.018, COAL);
                        }
                    }
                    2 => { g.tex(Tex::Plain).ellipsoid(Vec3::ZERO, Vec3::new(0.27, 0.11, 0.13), hex(0xffc23a)).ellipsoid(Vec3::Y * 0.03, Vec3::new(0.25, 0.09, 0.11), hex(0xffdf7a)); }
                    _ => { g.tex(Tex::Plain).rounded_box(Vec3::ZERO, Vec3::new(0.15, 0.11, 0.13), 0.05, hex(0xfff0a0)); }
                }
                g
            });
            let a = dice(k) * TAU;
            // Repartida por todo el volumen: al comerse un trozo asoma la de más adentro.
            let r = (R0 + 0.12) * (0.03 + 0.97 * dice(k + 200)).sqrt();
            let shallow = 0.17 + 0.12 * dice(k + 300);
            let y = if r < R0 - 0.5 && k % 3 != 0 { H - shallow } else { 0.25 + (H - 0.55) * dice(k + 400) };
            let q = Quat::from_euler(EulerRot::YXZ, dice(k + 500) * TAU, (dice(k + 600) - 0.5) * 1.6, 0.0);
            let e = kit.commands.spawn((Mesh3d(mesh), MeshMaterial3d(m.clone()), Transform::from_scale(HIDDEN), NotShadowCaster)).id();
            (e, Vec3::new(a.cos() * r, y, a.sin() * r), q)
        })
        .collect()
}

/// La fruta va con la gelatina; la que se han comido, desaparece.
fn fruit_at(j: &Jelly, rest: Vec3, q: Quat) -> Transform {
    let flat = Vec2::new(rest.x, rest.z);
    let room = j.rim.margin(flat) + if rest.y < H * 0.5 { 0.12 } else { -0.05 };
    let s = smooth(0.0, 0.16, room);
    Transform { translation: j.warp(rest), rotation: q * Quat::from_rotation_z(j.tilt.x * 2.0), scale: Vec3::splat(s.max(1e-3)) }
}

/// Trozo de tarta que se lleva la cuchara.
fn mouthful() -> Geo {
    let mut g = Geo::new();
    g.ellipsoid(Vec3::Y * 0.14, Vec3::new(1.12, 0.62, 0.84), Color::WHITE);
    let f = Flavour::new(false);
    g.weigh(|p, n| f.at((p.y + 0.5) / 1.25).with_w(0.88).lerp(Vec4::ONE, 0.35 * n.dot(Vec3::new(0.4, 0.75, 0.5)).max(0.0).powi(8)));
    g
}

// ---------------------------------------------------------------- La partida

#[derive(Clone, Copy, PartialEq, Debug)]
enum Stage {
    Fight,
    /// Alguien está en la nata.
    Fell(usize),
    /// Vuelven a su sitio. Quien cayó, de un salto.
    Back(Option<usize>),
    End(usize),
}

const FELL: f32 = 2.5;
const FLIGHT: f32 = 0.72;
const BACK: f32 = 1.15;

#[derive(Resource)]
struct Dohyo {
    pair: [usize; 2],
    bout: Bout,
    brains: [Brain; 2],
    stage: Stage,
    since: f32,
    wins: [u32; 2],
    skins: [Skin; 2],
    fruit: Vec<Fruit>,
    bodies: [Body; 2],
    spoon: Entity,
    chunk: Entity,
    /// Último bocado y cuándo se avisó.
    bite: Option<(Bite, f32)>,
    /// Caída más rápida que ha logrado cada uno.
    best: [f32; 2],
    /// De dónde sale volando, o de dónde vuelve, cada uno.
    from: [Vec3; 2],
    splashed: bool,
    beat: u32,
    quiet: f32,
    /// Para no repetir «¡Por encima!» a cada bote.
    hushed: f32,
    /// En las capturas, lo que tiene que hacer cada uno.
    #[cfg(test)]
    script: Option<[Orders; 2]>,
    #[cfg(test)]
    now: f32,
}

pub fn plugin(app: &mut App) {
    install(app, MinigameId::JellySumo, setup, play);
    app.add_systems(Update, dress);
}

/// Encuadre del combate: desde arriba para ver el borde, pero con cuerpos de verdad.
const HOME: (Vec3, Vec3, f32) = (Vec3::new(0.0, 9.0, 14.0), Vec3::new(0.0, 2.75, -0.4), 0.68);

fn setup(mut kit: Kit, session: Res<Session>, run: Res<Run>, mut rig: ResMut<CameraRig>) {
    let root = scene_root(&mut kit);
    let pair = run.duelists();
    let mut kids = scenery(&mut kit, false);
    let bout = Bout::new();
    let (shell, a) = Skin::new(&mut kit, &bout.jelly, false);
    let (core, b) = Skin::new(&mut kit, &bout.jelly, true);
    kids.extend([a, b]);
    let fruit = fruit(&mut kit);
    for (e, rest, q) in &fruit {
        kit.commands.entity(*e).insert(fruit_at(&bout.jelly, *rest, *q));
        kids.push(*e);
    }
    let mut bodies = [Body::default(), Body::default()];
    for (k, i) in pair.into_iter().enumerate() {
        let at = home(k);
        let e = player(&mut kit, &session, i, put(at.x, H, at.y, bout.who[k].face, SIZE), Anim::Sumo);
        let (suit, belly) = suit_up(&mut kit, e, PLAYER_COLORS[i]);
        (bodies[k].suit, bodies[k].belly) = (Some(suit), belly);
        bodies[k].last = Vec3::new(at.x, H, at.y);
        name_over(&mut kit, e, i, &session, 3.0);
        kids.push(e);
        for w in 0..WINS {
            kids.push(kit.toy(cupcake(PLAYER_COLORS[i], hex(0xfffcf5)), stand(k, w)));
        }
    }
    kids.extend(audience(&mut kit, &session, pair, |k| {
        let at = perch(k);
        put(at.x, at.y, at.z, (-at.x).atan2(-at.z), 1.1)
    }));
    let spoon = kit.toy(spoon(), Transform::from_scale(HIDDEN));
    let m = gummy(&mut kit, true);
    let chunk = kit.geo(mouthful(), &m, Transform::from_scale(HIDDEN));
    kit.adopt(spoon, &[chunk]);
    kids.push(spoon);
    kit.adopt(root, &kids);
    rig.cut_to(HOME.0, HOME.1, HOME.2);
    // A ras de nata, viendo la fruta al trasluz, y arriba con los luchadores.
    opening(&mut kit, &rig, vec![(Vec3::new(-8.2, 2.0, 8.8), Vec3::new(-0.5, 1.9, 0.0), 0.6), (Vec3::new(1.5, 2.9, 9.4), Vec3::new(0.0, 2.6, 0.0), 0.62)], 0.015);
    kit.commands.insert_resource(Dohyo {
        pair, bout, brains: default(), stage: Stage::Fight, since: 0.0, wins: [0; 2], skins: [shell, core], fruit, bodies, spoon, chunk, bite: None,
        best: [f32::MAX; 2], from: [Vec3::ZERO; 2], splashed: false, beat: 0, quiet: 0.0, hushed: 0.0,
        #[cfg(test)]
        script: None,
        #[cfg(test)]
        now: 0.0,
    });
}

/// Magdalenas del marcador, detrás de cada luchador: a cada caída, su guinda.
fn stand(k: usize, w: u32) -> Transform {
    let s = k as f32 * 2.0 - 1.0;
    put(s * (2.7 + 3.3 * w as f32), TABLE, -12.4 + 0.5 * w as f32, s + w as f32, 1.55)
}

/// Un grito del color de `i`. Los colores claros, sobre la nata, llevan el borde oscuro.
fn yell(kit: &mut Kit, at: Vec3, text: &str, size: f32, i: usize, seconds: f32) {
    let c = accent(i);
    let edge = if c.luminance() > 0.45 { darken(PLAYER_COLORS[i], 0.72) } else { Color::WHITE };
    let e = crate::ui::world::tag(&mut kit.commands, crate::ui::world::WorldLabel::point(at), text, size, c, edge);
    kit.commands.entity(e).insert((Ttl(seconds), SceneRoot, DespawnOnExit(Screen::Minigame)));
}

fn play(mut kit: Kit, mut table: Table, mut s: ResMut<Dohyo>, mut actors: Query<(&Actor, &mut Transform, &mut AvatarAnim)>, mut tf: Query<&mut Transform, Without<Actor>>) {
    let s = &mut *s;
    let (n, t, dt, level) = (table.n(), table.t(), table.dt(), table.level());
    let picks = table.picked();
    s.quiet -= dt;
    s.hushed -= dt;
    let mut finish = None;
    // Reglas.
    let orders = [0, 1].map(|k| {
        let i = s.pair[k];
        if s.stage != Stage::Fight {
            Orders::default()
        } else if table.bot(i) {
            s.brains[k].think(&s.bout, k, level, &mut rand::random)
        } else {
            let hit = |key: u8| picks.contains(&(i, key));
            Orders { stick: table.stick(i), ram: hit(0), hop: hit(1) }
        }
    });
    #[cfg(test)]
    {
        s.now = t;
    }
    #[cfg(test)]
    let orders = match &mut s.script {
        // Los botones, una vez.
        Some(o) => std::mem::replace(o, o.map(|o| Orders { ram: false, hop: false, ..o })),
        None => orders,
    };
    let top = |j: &Jelly, p: Vec2| j.warp(Vec3::new(p.x, H, p.y));
    let sunk = [0, 1].map(|k| s.bout.who[k].sunk);
    let load = [0, 1].map(|k| s.bout.who[k].load);
    if let Stage::Back(_) = s.stage {
        // Los pies los ponen los saltos de vuelta; aquí solo tiembla la tarta.
        for _ in 0..3 {
            s.bout.jelly.step(&[], dt / 3.0);
        }
    } else {
        for e in s.bout.advance(&orders, dt, &mut rand::random) {
            let j = &s.bout.jelly;
            let at = |k: usize| top(j, s.bout.who[k].at);
            match e {
                Event::Coil => sfx(&mut kit.commands, Sfx::Hop),
                Event::Dash(k) => {
                    sfx(&mut kit.commands, Sfx::Whoosh);
                    s.bodies[k].slap(0.5);
                }
                Event::Leap(k) => {
                    sfx(&mut kit.commands, Sfx::Boing);
                    s.bodies[k].squash_v += 3.0;
                }
                Event::Land(k) => {
                    let p = at(k);
                    s.bodies[k].squash_v -= 5.5;
                    s.bodies[k].slap(1.0);
                    sfx(&mut kit.commands, Sfx::Boing);
                    burst(&mut kit, p + Vec3::Y * 0.1, hex(0xffa0b4), 12, 0.12, 2.6);
                    table.rig.shake = table.rig.shake.max(0.05);
                }
                Event::Bump(v) => {
                    (0..2).for_each(|k| s.bodies[k].slap(0.12 * v));
                    if s.quiet <= 0.0 {
                        sfx(&mut kit.commands, Sfx::Puff);
                        s.quiet = 0.25;
                    }
                }
                Event::Slam { by, to } => {
                    let p = (at(by) + at(to)) / 2.0 + Vec3::Y * 1.2;
                    (0..2).for_each(|k| s.bodies[k].slap(1.4));
                    s.bodies[to].squash_v += 2.0;
                    burst(&mut kit, p, Color::WHITE, 14, 0.13, 3.4);
                    burst(&mut kit, p, accent(s.pair[by]), 10, 0.12, 2.8);
                    // Los gritos, a los pies: arriba están los nombres.
                    yell(&mut kit, p + Vec3::new(0.0, -1.0, 1.7), "¡PLOF!", 40.0, s.pair[by], 0.7);
                    sfx(&mut kit.commands, Sfx::Bonk);
                    sfx(&mut kit.commands, Sfx::Boing);
                    jolt(&mut kit, s.pair[to]);
                    table.rig.shake = table.rig.shake.max(0.13);
                }
                Event::Clash => {
                    let p = (at(0) + at(1)) / 2.0 + Vec3::Y * 1.2;
                    (0..2).for_each(|k| s.bodies[k].slap(1.6));
                    burst(&mut kit, p, hex(0xffe27a), 20, 0.14, 3.8);
                    pop_text(&mut kit, p + Vec3::new(0.0, -1.0, 1.7), "¡BARRIGAZO!", 40.0, hex(0xff8a1f), 0.8);
                    sfx(&mut kit.commands, Sfx::Bonk);
                    sfx(&mut kit.commands, Sfx::Boing);
                    s.pair.iter().for_each(|i| jolt(&mut kit, *i));
                    table.rig.shake = table.rig.shake.max(0.13);
                }
                Event::Wave(k) => {
                    s.bodies[k].slap(0.9);
                    burst(&mut kit, at(k) + Vec3::Y * 0.1, hex(0xffc6d2), 9, 0.1, 2.2);
                    jolt(&mut kit, s.pair[k]);
                }
                // De vez en cuando y pequeño.
                Event::Dodge(k) => {
                    if s.hushed <= 0.0 {
                        s.hushed = 9.0;
                        yell(&mut kit, at(k) + Vec3::new(0.0, 0.1, 1.5), "¡Por encima!", 22.0, s.pair[k], 0.7);
                    }
                }
                Event::Slip(k) => {
                    // Patinazo: se queda atrás el grito y salta gelatina.
                    let w = &s.bout.who[k];
                    let back = Vec3::new(w.dir.x, 0.0, w.dir.y) * -1.5;
                    burst(&mut kit, at(k) + Vec3::Y * 0.15, hex(0xffa0b4), 10, 0.12, 2.8);
                    yell(&mut kit, at(k) + back + Vec3::Y * 1.3, "¡Uy!", 34.0, s.pair[k], 0.8);
                    s.bodies[k].slap(1.0);
                    sfx(&mut kit.commands, Sfx::Puff);
                }
                Event::Flung(k) => {
                    s.bodies[k].slap(1.6);
                    s.bodies[k].squash_v += 3.0;
                    yell(&mut kit, at(k) + Vec3::new(0.0, 0.1, 2.5), "¡Cucharazo!", 34.0, s.pair[k], 0.8);
                    sfx(&mut kit.commands, Sfx::Boing);
                    jolt(&mut kit, s.pair[k]);
                }
                Event::Warn(b) => {
                    s.bite = Some((b, t));
                    sfx(&mut kit.commands, Sfx::Bell);
                }
                Event::Bite(b) => {
                    let p = Vec3::new(b.at.x, H, b.at.y) * Vec3::new(0.92, 1.0, 0.92);
                    burst(&mut kit, p, hex(0xff5474), 18, 0.2, 3.6);
                    burst(&mut kit, p - Vec3::Y * 0.8, hex(0xffa53a), 12, 0.17, 2.8);
                    sfx(&mut kit.commands, Sfx::Splat);
                    table.rig.shake = table.rig.shake.max(0.07);
                }
                Event::Fall(k) => {
                    s.wins[1 - k] += 1;
                    s.best[1 - k] = s.best[1 - k].min(s.bout.t);
                    s.from[k] = at(k);
                    // La cuchara que aún no ha comido se retira.
                    s.bite = s.bite.map(|(b, since)| (b, if t - since < WARN { t - WARN - 0.85 } else { since }));
                    s.stage = Stage::Fell(k);
                    s.since = t;
                    s.splashed = false;
                    sfx(&mut kit.commands, Sfx::Whoosh);
                }
            }
        }
    }
    // Se nota en la mano y se oye que uno empieza a hundirse.
    for k in (0..2).filter(|k| sunk[*k] < 0.12 && s.bout.who[*k].sunk >= 0.12) {
        let p = top(&s.bout.jelly, s.bout.who[k].at);
        yell(&mut kit, p + Vec3::new(0.0, 0.1, 1.5), "¡Se hunde!", 26.0, s.pair[k], 1.0);
        burst(&mut kit, p + Vec3::Y * 0.1, hex(0xffa0b4), 8, 0.12, 1.8);
        sfx(&mut kit.commands, Sfx::Puff);
        jolt(&mut kit, s.pair[k]);
    }
    // Se ve y se oye que la embestida está a tope.
    for k in (0..2).filter(|k| load[*k] < 1.0 && s.bout.who[*k].load >= 1.0) {
        let p = top(&s.bout.jelly, s.bout.who[k].at);
        burst(&mut kit, p + Vec3::Y * 1.3, hex(0xffe27a), 9, 0.1, 2.4);
        s.bodies[k].slap(0.5);
        sfx(&mut kit.commands, Sfx::Pop);
    }
    // Entre asalto y asalto.
    let age = t - s.since;
    let sink = |k: usize, from: Vec3| {
        let d = Vec2::new(from.x, from.z).normalize_or(Vec2::X * (k as f32 * 2.0 - 1.0)) * POOL;
        Vec3::new(d.x, CREAM_Y - 1.02, d.y)
    };
    match s.stage {
        Stage::Fell(k) => {
            if age > FLIGHT && !s.splashed {
                s.splashed = true;
                let p = sink(k, s.from[k]).with_y(CREAM_Y);
                burst(&mut kit, p, hex(0xfffcf5), 34, 0.19, 5.4);
                burst(&mut kit, p, hex(0xffe9cc), 20, 0.15, 3.4);
                yell(&mut kit, p + Vec3::Y * 3.0, if s.bout.overshot { "¡Se ha pasado!" } else { "¡A la nata!" }, 46.0, s.pair[k], 1.6);
                sfx(&mut kit.commands, Sfx::Splat);
                s.bodies[k].slap(1.5);
                s.bodies[k].squash_v -= 4.0;
                s.bout.jelly.sway_v += Vec2::new(p.x, p.z).normalize_or_zero() * 1.2;
                jolt(&mut kit, s.pair[k]);
                // La guinda del ganador.
                let w = 1 - k;
                let to = stand(w, s.wins[w] - 1);
                let to = to.translation + Vec3::Y * 1.9 * to.scale.y;
                let e = kit.toy(cherry(hex(0xe0203e)), Transform::from_translation(to + Vec3::Y * 6.0).with_scale(Vec3::splat(1.35)));
                loose(&mut kit, e);
                kit.commands.entity(e).insert(Toss { from: to + Vec3::Y * 6.0, to, height: 0.0, spin: Vec3::Y * 9.0, t: 0.0, seconds: 0.5, vanish: false });
            }
            if age > FELL {
                (s.stage, s.since) = if s.wins[1 - k] >= WINS { (Stage::End(1 - k), t) } else { (Stage::Back(Some(k)), t) };
                if let Stage::End(w) = s.stage {
                    let p = top(&s.bout.jelly, s.bout.who[w].at);
                    hooray(&mut kit, p + Vec3::Y * 2.6);
                    sfx(&mut kit.commands, Sfx::Fanfare);
                } else {
                    s.from[1 - k] = top(&s.bout.jelly, s.bout.who[1 - k].at);
                    s.from[k] = sink(k, s.from[k]);
                    s.bout.again(s.wins[0] + s.wins[1]);
                    s.bite = None;
                    s.brains = default();
                    sfx(&mut kit.commands, Sfx::Boing);
                    burst(&mut kit, s.from[k].with_y(CREAM_Y), hex(0xfffcf5), 14, 0.2, 3.6);
                }
            }
        }
        Stage::Back(who) if age > BACK => {
            if let Some(k) = who {
                s.bout.jelly.thump(home(k), 7.0);
                s.bodies[k].squash_v -= 5.0;
                s.bodies[k].slap(1.0);
                sfx(&mut kit.commands, Sfx::Boing);
            }
            (s.stage, s.since) = (Stage::Fight, t);
        }
        Stage::End(w) => {
            // El ganador lo celebra botando, y la tarta con él.
            let beat = (age * 1.7) as u32;
            if beat != s.beat {
                s.beat = beat;
                s.bout.jelly.thump(s.bout.who[w].at, 4.5);
                s.bodies[w].slap(0.6);
            }
            if age > 2.8 {
                finish = Some(w);
            }
        }
        _ => {}
    }
    let age = t - s.since;
    // Luchadores: pegados a la gelatina, siguiendo su cuesta.
    let margins = [0, 1].map(|k| s.bout.jelly.rim.margin(s.bout.who[k].at));
    for (a, mut p, mut anim) in &mut actors {
        let Some(k) = s.pair.iter().position(|i| *i == a.0) else {
            anim.play(match s.stage {
                Stage::Fell(_) | Stage::End(_) if age > 0.5 => Anim::Party,
                Stage::Fight if margins[0].min(margins[1]) < 0.7 => Anim::Fright,
                _ if a.0 % 2 == 0 => Anim::Cheer,
                _ => Anim::Wave,
            });
            continue;
        };
        let j = &s.bout.jelly;
        let w = &s.bout.who[k];
        let ground = top(j, w.at);
        // Plantado, la gelatina se lo traga hasta la barriga.
        let mut at = ground + Vec3::Y * (w.y - 0.05 - 0.62 * smooth(0.0, 1.0, w.sunk));
        let mut up = Vec3::Y.lerp(j.normal(w.at), if w.y > 0.0 { 0.2 } else { 0.8 });
        // El patinazo se ve más de lo que dura: echado hacia atrás y con los brazos al aire.
        let slide = w.y <= 0.0 && w.stun <= 0.0 && (w.skid > 0.0 || w.missed > BLAME - 0.6);
        if slide && s.stage == Stage::Fight {
            up -= Vec3::new(w.dir.x, 0.0, w.dir.y) * 0.45 * smooth(BLAME - 0.6, BLAME - 0.25, w.missed);
        }
        let mut face = w.face;
        let mut squat = if w.windup > 0.0 { -0.2 } else { 0.0 };
        let speed = w.vel.length();
        let mut show = if w.y > 0.0 {
            if w.vy > 0.0 { Anim::Jump } else { Anim::Slam }
        } else if w.dash > 0.0 || w.windup > 0.0 {
            Anim::Ram
        } else if w.stun > 0.05 || margins[k] < 0.45 || slide || w.sunk > 0.15 {
            Anim::Teeter
        } else if speed > 0.5 {
            Anim::Waddle
        } else {
            Anim::Sumo
        };
        anim.speed = if show == Anim::Waddle { 0.7 + speed * 0.22 } else { 1.0 };
        match s.stage {
            Stage::Fell(l) if l == k => {
                // Por los aires y, de cabeza, a la nata.
                let q = (age / FLIGHT).min(1.0);
                let to = sink(k, s.from[k]);
                at = s.from[k].lerp(to, q) + Vec3::Y * 2.1 * 4.0 * q * (1.0 - q);
                up = Vec3::Y;
                face = turn_to(w.face, 0.0, q);
                show = if q < 1.0 { Anim::Tumble } else if age < 1.7 { Anim::Teeter } else { Anim::Fright };
                if q >= 1.0 {
                    at.y += 0.05 * (t * 5.0).sin();
                }
            }
            Stage::Fell(_) => {
                face = turn_to(w.face, 0.0, smooth(0.3, 0.9, age));
                show = if age > 0.35 { Anim::Cheer } else { Anim::Sumo };
            }
            Stage::Back(who) => {
                let q = (age / BACK).min(1.0);
                let to = top(j, home(k)) - Vec3::Y * 0.05;
                at = s.from[k].lerp(to, smooth(0.0, 1.0, q));
                up = Vec3::Y;
                face = turn_to(0.0, s.bout.who[k].face, q);
                show = Anim::Waddle;
                if who == Some(k) {
                    at.y = s.from[k].y + (to.y - s.from[k].y) * q + 2.3 * 4.0 * q * (1.0 - q);
                    show = if q < 0.6 { Anim::Jump } else { Anim::Slam };
                }
            }
            Stage::End(w) if w == k => {
                face = 0.0;
                show = Anim::Party;
                squat = 0.08 * (age * 1.7 * TAU).cos();
            }
            Stage::End(_) => {
                at = sink(k, s.from[k]) + Vec3::Y * 0.05 * (t * 5.0).sin();
                up = Vec3::Y;
                face = 0.0;
                show = Anim::Fright;
            }
            Stage::Fight => {}
        }
        anim.play(show);
        let b = &mut s.bodies[k];
        b.step(at, face, squat, dt);
        p.translation = at;
        // Se vence hacia donde le lleva la inercia.
        let lean = Quat::from_scaled_axis(Vec3::new(b.lag.z, 0.0, -b.lag.x) * 1.1);
        p.rotation = Quat::from_rotation_arc(Vec3::Y, up.normalize_or(Vec3::Y)) * Quat::from_rotation_y(face) * lean;
        p.scale = b.scale();
        // Se hincha según carga, y a tope late y brilla. Al embestir, va soltando el aire.
        let charge = if s.stage != Stage::Fight { 0.0 } else if w.windup > 0.0 || w.dash > 0.0 { ((w.force - WEAK) / (1.0 - WEAK)).max(0.0) } else { w.load };
        b.puff += (charge - b.puff) * (1.0 - (-10.0 * dt).exp());
        let full = f32::from(charge >= 1.0);
        let beat = 0.5 + 0.5 * (t * 11.0).sin();
        b.glow[0] += (full * (0.65 + 0.35 * beat) - b.glow[0]) * (1.0 - (-14.0 * dt).exp());
        if let Some(mut suit) = b.suit.and_then(|e| tf.get_mut(e).ok()) {
            suit.scale = Vec3::splat(1.0 + 0.26 * b.puff + 0.06 * full * beat);
        }
        if full > 0.0 && t > b.spark {
            b.spark = t + 0.22;
            burst(&mut kit, at + Vec3::Y * 1.0, hex(0xffcf33), 3, 0.13, 2.1);
        }
        let paint = ((b.glow[0] - b.glow[1]).abs() > 0.02).then_some(b.glow[0]);
        b.glow[1] = paint.unwrap_or(b.glow[1]);
        refresh(&mut kit.meshes, &b.belly, belly(PLAYER_COLORS[a.0], b.lag, b.ripple, paint));
    }
    // La tarta entera, con su fruta.
    let warn = s.bout.spoon.map(|(b, left)| (b, 0.5 + 0.5 * ((WARN - left) * (9.0 + 9.0 * (WARN - left))).sin()));
    for skin in &s.skins {
        skin.shake(&mut kit.meshes, &s.bout.jelly, warn);
    }
    for (e, rest, q) in &s.fruit {
        if let Ok(mut p) = tf.get_mut(*e) {
            *p = fruit_at(&s.bout.jelly, *rest, *q);
        }
    }
    // La cuchara.
    let pose = s.bite.and_then(|(b, since)| spoon_path(&b, t - since).map(|p| (b, p, t - since)));
    if let Ok(mut p) = tf.get_mut(s.spoon) {
        *p = match pose {
            Some((b, (at, pitch), _)) => Transform::from_translation(at).with_rotation(Quat::from_rotation_y((-handle_way(&b).y).atan2(handle_way(&b).x)) * Quat::from_rotation_z(pitch)),
            None => Transform::from_scale(HIDDEN),
        };
    }
    if let Ok(mut p) = tf.get_mut(s.chunk) {
        let full = pose.is_some_and(|(b, _, age)| age > WARN + 0.06 && (b.deep() || s.bout.jelly.goal.margin(b.at) < 0.0));
        let w = 1.0 + 0.09 * (t * 17.0).sin();
        p.scale = if full { Vec3::new(1.0 / w, w, 1.0 / w) } else { HIDDEN };
    }
    // Cámara: se cierra según mengua la tarta, y mira el desenlace.
    match s.stage {
        // Antes de que salga de la nata, la cámara ya está en su sitio para verle volver. Si ha
        // caído por delante espera al salto, que si no lo taparía el marcador.
        Stage::Fell(k) if age > FELL - 0.55 && s.wins[1 - k] < WINS && s.from[k].z < 1.5 => {
            table.rig.speed = 2.6;
            table.rig.aim(HOME.0, HOME.1, HOME.2);
        }
        Stage::Fight | Stage::Back(_) => {
            if t > 0.3 {
                let near = ((R0 - s.bout.jelly.goal.mean()) / 2.4).clamp(0.0, 1.0) * 0.1;
                let mid = (s.bout.who[0].at + s.bout.who[1].at) * 0.5;
                let look = HOME.1 + Vec3::new(mid.x * 0.16, 0.25 * near, mid.y * 0.1);
                table.rig.speed = if s.stage == Stage::Fight { 1.1 } else { 2.6 };
                table.rig.aim(look + (HOME.0 - HOME.1) * (1.0 - near), look, HOME.2);
            }
        }
        Stage::Fell(k) => {
            let to = sink(k, s.from[k]).with_y(1.2);
            let look = Vec3::new(to.x * 0.5, 1.8, to.z * 0.42);
            table.rig.speed = 1.7;
            // Si cae por detrás, la cámara se asoma por encima de la tarta.
            let peek = Vec3::Y * 2.6 * smooth(0.5, -3.0, to.z);
            table.rig.aim(look + (HOME.0 - HOME.1) * 0.9 + peek, look, HOME.2);
        }
        Stage::End(w) => {
            // Quien gana, entero y por debajo del reloj; quien pierde, con la nata hasta el cuello.
            let (p, other) = (s.bout.who[w].at, sink(1 - w, s.from[1 - w]));
            let look = Vec3::new(p.x * 0.5 + other.x * 0.3, 2.3, p.y * 0.25 + other.z * 0.3);
            table.rig.speed = 1.6;
            table.rig.aim(look + (HOME.0 - HOME.1) * 0.8, look, HOME.2);
        }
    }
    // Marcador y mandos.
    let score = format!("{} a {}", s.wins[0], s.wins[1]);
    table.clock(match s.stage {
        Stage::End(w) => format!("¡Gana {}!", table.session.name(s.pair[w])),
        // Aquí arriba, que un cartel en medio taparía a quien vuelve de la nata.
        Stage::Back(Some(_)) => format!("{score} · {}", if s.wins == [1, 1] { "¡Asalto decisivo!" } else { "¡A por el segundo!" }),
        Stage::Fight if s.bout.spoon.is_some_and(|(b, _)| b.deep()) => format!("{score} · ¡Cuchara al centro!"),
        Stage::Fight if warn.is_some() => format!("{score} · ¡Que viene la cuchara!"),
        Stage::Fight if s.bout.t > MELT => format!("{score} · ¡Se derrite!"),
        _ => score,
    });
    for i in 0..n {
        let Some(k) = s.pair.iter().position(|p| *p == i) else {
            table.score(i, "Animando");
            table.button(i, "¡Anima a los luchadores!", false);
            continue;
        };
        table.score(i, format!("{} de {WINS}", s.wins[k]));
        let w = &s.bout.who[k];
        let danger = warn.is_some_and(|(b, _)| b.at.distance(w.at) < b.r + 0.4);
        let text = match s.stage {
            Stage::Fight if danger => "¡Sal de ahí, que viene la cuchara!",
            Stage::Fight if w.skid > 0.0 => "¡Has fallado y resbalas!",
            Stage::Fight if w.sunk > 0.0 => "¡Muévete, que te hundes!",
            Stage::Fight if margins[k] < 0.8 => "¡Cuidado con el borde!",
            Stage::Fight if w.fret[0] > 0.7 || w.force <= 0.25 && w.windup > 0.0 => "Un toque basta: aporrear lo retrasa",
            Stage::Fight if w.load >= 1.0 => "¡A tope! Busca tu momento y embiste",
            Stage::Fight if w.ram_wait <= 0.0 => "Cargando: a tope empuja de verdad",
            Stage::Fight => "Échale de la tarta. Botando esquivas",
            Stage::Fell(l) if l == k => if s.bout.overshot { "¡Te has pasado de largo!" } else { "¡A la nata!" },
            Stage::Fell(_) => "¡Asalto para ti!",
            Stage::Back(_) => "¡Prepárate!",
            Stage::End(w) if w == k => "¡Has ganado!",
            Stage::End(_) => "Te has quedado en la nata",
        };
        table.pad(i, text, s.stage == Stage::Fight, pad([w.ram_wait <= 0.0, w.hop_wait <= 0.0 && w.skid <= 0.0], w.load));
    }
    if let Some(w) = finish {
        for k in (0..2).filter(|k| s.wins[*k] > 0) {
            table.record(s.pair[k], s.best[k]);
        }
        table.run.finish(duel(n, s.pair, Some(w), s.wins.map(|w| if w == 1 { "1 asalto".into() } else { format!("{w} asaltos") })));
    }
}

/// Para las capturas: coloca a los dos y les dice qué hacer.
#[cfg(test)]
pub fn rehearse(world: &mut World, place: Option<[Vec2; 2]>, acts: [(Vec2, char); 2]) {
    let mut s = world.resource_mut::<Dohyo>();
    if let Some(p) = place {
        s.bout.who = p.map(Wrestler::new);
        for k in 0..2 {
            let d = p[1 - k] - p[k];
            s.bout.who[k].face = d.x.atan2(d.y);
            // 'f': aún floja; 'x': sin recargar.
            s.bout.who[k].load = f32::from(!['f', 'x'].contains(&acts[k].1));
            s.bout.who[k].ram_wait = if acts[k].1 == 'x' { 9.0 } else { 0.0 };
        }
        (s.bout.t, s.bout.next, s.bout.spoon) = (0.0, 99.0, None);
    }
    s.script = Some(acts.map(|(stick, key)| Orders { stick, ram: key == 'r', hop: key == 'h' }));
    if acts.iter().any(|a| a.1 == 'c') {
        let b = Bite::middle(Vec2::X * 0.3);
        s.bout.spoon = Some((b, WARN));
        s.bite = Some((b, s.now));
    }
}

pub fn miniature(kit: &mut Kit, kids: &mut Vec<Entity>) -> (Vec3, Vec3, f32, Color) {
    // Va en alto: así no se cuela en la foto el mar de otra tarjeta.
    let shelf = kit.root(Transform::from_xyz(0.0, 60.0, 0.0));
    let mut on = scenery(kit, true);
    for (k, w) in [(0, 0), (0, 1), (1, 0), (1, 1)] {
        on.push(kit.toy(cupcake(PLAYER_COLORS[[0, 3][k]], hex(0xfffcf5)), stand(k, w)));
    }
    let won = stand(0, 0);
    on.push(kit.toy(cherry(hex(0xe0203e)), Transform::from_translation(won.translation + Vec3::Y * 1.9 * 1.55).with_scale(Vec3::splat(1.35))));
    // Un instante de verdad: uno embiste y al otro se le va el cuerpo por el borde.
    let mut j = Jelly::new();
    let at = [Vec2::new(0.1, 0.7), Vec2::new(2.2, 1.0)];
    j.thump(at[1], 5.0);
    for _ in 0..13 {
        j.step(&[(at[0], 48.0), (at[1], 44.0)], 1.0 / 60.0);
    }
    j.rings.push(Ring { from: Vec2::new(-1.6, -0.4), r: 1.5, owner: 0, hit: false, force: 1.0 });
    for core in [false, true] {
        on.push(Skin::new(kit, &j, core).1);
    }
    for (e, rest, q) in fruit(kit) {
        kit.commands.entity(e).insert(fruit_at(&j, rest, q));
        on.push(e);
    }
    for (k, (yaw, anim, phase, roll)) in [(1.35f32, Anim::Ram, 0.3, 0.0f32), (-0.7, Anim::Teeter, 0.35, -0.3)].into_iter().enumerate() {
        let p = j.warp(Vec3::new(at[k].x, H - 0.05, at[k].y));
        let e = kit.avatar_playing(&dressed([0, 3][k], [5, 1][k]), Transform::from_translation(p).with_rotation(Quat::from_rotation_z(roll) * Quat::from_rotation_y(yaw)).with_scale(Vec3::splat(1.6)), anim, phase);
        suit_up(kit, e, PLAYER_COLORS[[0, 3][k]]);
        on.push(e);
    }
    for k in 0..2 {
        let p = perch(k);
        on.push(kit.avatar_playing(&dressed(5 + k, 2), put(p.x, p.y, p.z, (-p.x).atan2(-p.z), 1.1), Anim::Cheer, k as f32));
    }
    let b = Bite::new(&j.rim, 3.9);
    on.push(kit.toy(spoon(), Transform::from_translation(Vec3::new(b.at.x - 0.6, H + 2.3, b.at.y)).with_rotation(Quat::from_rotation_y(2.6) * Quat::from_rotation_z(0.6))));
    kit.adopt(shelf, &on);
    kids.push(shelf);
    let up = Vec3::Y * 60.0;
    (up + Vec3::new(-2.4, 5.9, 10.2), up + Vec3::new(0.4, 1.95, 0.0), 0.58, hex(0x8fd4ff))
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand::{Rng, SeedableRng, rngs::StdRng};

    #[derive(Clone, Copy, PartialEq)]
    enum Who {
        Bot(Difficulty),
        /// Va siempre hacia el rival y aporrea, unas ocho veces por segundo: solo embestir, o los dos botones.
        Masher(bool),
        /// Aporrea los dos botones y mueve la palanca sin mirar.
        Blind,
        /// No toca nada.
        Asleep,
        /// La CPU avanzada, pero sin embestir.
        Gentle,
        /// Una persona, con sus reflejos y su manera de jugar.
        Hand(Hand, Plan),
    }

    /// Manos de verdad: ven tarde, corrigen de vez en cuando y apuntan regular.
    #[derive(Clone, Copy, PartialEq)]
    struct Hand {
        /// Retraso en fotogramas de 1/30 s, a lo que se suma lo que tarda en volver a decidir.
        lag: usize,
        every: f32,
        noise: f32,
        /// Con qué frecuencia esquiva, se aparta de la cuchara, mira antes de lanzarse y embiste.
        dodge: f32,
        wary: f32,
        looks: f32,
        ram: f32,
        fear: f32,
    }

    const SKILLED: Hand = Hand { lag: 8, every: 0.15, noise: 0.1, dodge: 0.7, wary: 1.0, looks: 0.9, ram: 0.4, fear: 1.1 };
    const ADULT: Hand = Hand { lag: 8, every: 0.2, noise: 0.15, dodge: 0.55, wary: 0.95, looks: 0.8, ram: 0.3, fear: 1.0 };
    const CHILD: Hand = Hand { lag: 11, every: 0.28, noise: 0.3, dodge: 0.35, wary: 0.8, looks: 0.5, ram: 0.35, fear: 0.8 };

    #[derive(Clone, Copy, PartialEq)]
    enum Plan {
        /// Solo va a por el rival y embiste.
        Charge,
        /// Busca el sitio entre el rival y el centro, embiste con cabeza y bota cuando toca.
        Clever,
        /// En el centro: castiga los fallos.
        Wait,
        /// En el centro: castiga los fallos y a quien se ha quedado sin bote.
        Counter,
        /// En el centro, sin tocar un botón.
        Centre,
        /// En el centro y con pasitos, para no hundirse, sin tocar un botón.
        Shuffle,
        /// A ciegas: camina hacia el rival y embiste en cuanto se recarga, sin mirar nada.
        Rush,
        /// Usa los dos botones en cuanto se cargan, y esquiva y se aparta del borde.
        Both,
    }

    /// Lo que ve y recuerda una persona.
    #[derive(Default)]
    struct Eyes {
        past: std::collections::VecDeque<([Wrestler; 2], f32, Option<Bite>)>,
        next: f32,
        stick: Vec2,
        seen: [bool; 2],
    }

    fn play_by_hand(e: &mut Eyes, b: &Bout, k: usize, h: Hand, plan: Plan, dice: &mut impl FnMut() -> f32) -> Orders {
        e.past.push_back((b.who.clone(), b.jelly.rim.margin(b.who[k].at), b.spoon.map(|s| s.0)));
        if e.past.len() > h.lag + 1 {
            e.past.pop_front();
        }
        let (who, margin, spoon) = e.past[0].clone();
        let (w, foe) = (&who[k], &who[1 - k]);
        let (far, to) = (foe.at.distance(w.at), (foe.at - w.at).normalize_or(Vec2::X));
        let buttons = !matches!(plan, Plan::Centre | Plan::Shuffle);
        let blind = plan == Plan::Rush;
        let mut o = Orders { stick: e.stick, ..default() };
        // Reflejos: una vez por cada embestida y por cada onda.
        let coming = (foe.windup > 0.0 || foe.dash > 0.0) && far < 3.6 && foe.dir.dot(-to) > 0.75;
        let wave = b.jelly.rings.iter().any(|r| r.owner != k && !r.hit && (0.0..1.1).contains(&(b.who[k].at.distance(r.from) - r.r)));
        for (i, (now, odds)) in [(coming, h.dodge), (wave, h.dodge * 0.6)].into_iter().enumerate() {
            if now && !e.seen[i] {
                o.hop |= buttons && !blind && dice() < odds;
            }
            e.seen[i] = now;
        }
        if b.t < e.next {
            return o;
        }
        e.next = b.t + h.every * (0.7 + 0.6 * dice());
        let shaky = Vec2::from_angle(dice() * TAU) * h.noise;
        let home = (-w.at).normalize_or_zero();
        let centre = (-w.at * 1.2).clamp_length_max(1.0);
        let step = match plan {
            Plan::Charge | Plan::Rush | Plan::Both => to,
            Plan::Shuffle => Vec2::X * if (b.t / 0.55) as i32 % 2 == 0 { 1.0 } else { -1.0 } - w.at * 0.35,
            // Cerca, quien mira vuelve al centro; quien no, se le echa encima.
            Plan::Clever if far > 2.1 || dice() > h.looks => (foe.at * 0.55 - w.at).normalize_or_zero(),
            _ => centre,
        };
        let scoop = spoon.filter(|s| s.at.distance(w.at) < s.r + 0.5 && dice() < h.wary);
        let step = match scoop {
            _ if blind => step,
            Some(s) if s.deep() => (w.at - s.at).normalize_or(-to),
            Some(_) => home,
            None if margin < h.fear && !(matches!(plan, Plan::Charge | Plan::Both) && far < 1.6 && to.dot(home) > 0.3) => home,
            None => step,
        };
        e.stick = (step + shaky).clamp_length_max(1.0);
        o.stick = e.stick;
        let me = &b.who[k];
        if buttons && me.ram_wait <= 0.0 && far < 2.7 && foe.y <= 0.0 {
            let open = foe.skid > 0.0 || foe.stun > 0.1;
            let sane = b.jelly.rim.margin(w.at + to * 3.0) > 0.1 || far < 1.7 && open || dice() > h.looks || matches!(plan, Plan::Rush | Plan::Both);
            let odds = match plan {
                Plan::Charge => h.ram + if open { 0.35 } else { 0.0 },
                // Con cabeza: a tope, o antes si el otro está vendido.
                Plan::Clever if w.load > 0.9 && me.load > 0.9 || (open || foe.sunk > 0.3) && (me.load > 0.4 || foe.stun > 0.1) => 1.0,
                Plan::Rush | Plan::Both => 1.0,
                Plan::Wait if open => h.ram + 0.35,
                Plan::Counter if open || foe.hop_wait > 0.8 => h.ram + 0.35,
                _ => 0.0,
            };
            if sane && dice() < odds {
                o.ram = true;
                o.stick = (to + shaky * 0.5).normalize_or(to);
            }
        }
        // Una onda a quien se asoma al borde.
        if matches!(plan, Plan::Charge | Plan::Counter) && !o.ram && me.hop_wait <= 0.0 && far < 2.8 && margin > 1.0 && b.jelly.rim.margin(foe.at) < 1.0 {
            o.hop |= dice() < 0.3;
        }
        o.hop |= plan == Plan::Both && !o.ram && me.hop_wait <= 0.0;
        o
    }

    struct Tally {
        winner: usize,
        seconds: f32,
        falls: Vec<(usize, f32)>,
        slams: usize,
        dodges: usize,
        waves: usize,
        /// Caídas en las que nadie le había tocado, y las que son por pasarse de largo.
        alone: usize,
        overshot: usize,
        /// Las que no son ni de un golpe ni de una embestida fallada: el deshielo o la cuchara.
        melted: usize,
    }

    fn duel_of(who: [Who; 2], seed: u64) -> Tally {
        let mut r = StdRng::seed_from_u64(seed);
        let mut dice = move || r.random::<f32>();
        let mut b = Bout::new();
        let mut wins = [0u32; 2];
        let mut out = Tally { winner: 0, seconds: 0.0, falls: vec![], slams: 0, dodges: 0, waves: 0, alone: 0, overshot: 0, melted: 0 };
        loop {
            let mut brains = [Brain::default(); 2];
            let mut wild = [Vec2::ZERO; 2];
            let mut eyes: [Eyes; 2] = default();
            let mut hurt = [9.0f32; 2];
            let fell = loop {
                let mut o = [Orders::default(); 2];
                for k in 0..2 {
                    o[k] = match who[k] {
                        Who::Bot(l) => brains[k].think(&b, k, l, &mut dice),
                        Who::Asleep => Orders::default(),
                        Who::Gentle => Orders { ram: false, ..brains[k].think(&b, k, Difficulty::Hard, &mut dice) },
                        Who::Hand(h, plan) => play_by_hand(&mut eyes[k], &b, k, h, plan, &mut dice),
                        Who::Masher(both) => {
                            let to = (b.who[1 - k].at - b.who[k].at).normalize_or(Vec2::X);
                            Orders { stick: to, ram: dice() < 0.26, hop: both && dice() < 0.26 }
                        }
                        Who::Blind => {
                            if dice() < 0.06 {
                                wild[k] = Vec2::from_angle(dice() * TAU);
                            }
                            Orders { stick: wild[k], ram: dice() < 0.12, hop: dice() < 0.12 }
                        }
                    };
                }
                let mut fell = None;
                for e in b.advance(&o, 1.0 / 30.0, &mut dice) {
                    match e {
                        Event::Fall(k) => fell = Some(k),
                        Event::Slam { to, .. } => {
                            out.slams += 1;
                            hurt[to] = 0.0;
                        }
                        Event::Dodge(_) => out.dodges += 1,
                        Event::Wave(k) => {
                            out.waves += 1;
                            hurt[k] = 0.0;
                        }
                        _ => {}
                    }
                }
                hurt.iter_mut().for_each(|h: &mut f32| *h += 1.0 / 30.0);
                assert!(b.t < 26.0, "un asalto no puede eternizarse");
                if let Some(k) = fell {
                    break k;
                }
            };
            out.falls.push((fell, b.t));
            out.alone += usize::from(hurt[fell] > 1.2);
            out.overshot += usize::from(b.overshot);
            out.melted += usize::from(hurt[fell] > 1.2 && !b.overshot);
            out.seconds += b.t + FELL;
            wins[1 - fell] += 1;
            if wins[1 - fell] >= WINS {
                out.winner = 1 - fell;
                out.seconds += 2.8;
                return out;
            }
            out.seconds += BACK;
            b.again(wins[0] + wins[1]);
        }
    }

    fn either_side(a: Who, b: Who, seed: u64) -> Tally {
        if seed.is_multiple_of(2) {
            return duel_of([a, b], seed);
        }
        let t = duel_of([b, a], seed);
        Tally { winner: 1 - t.winner, falls: t.falls.iter().map(|f| (1 - f.0, f.1)).collect(), ..t }
    }

    const LEVELS: [Difficulty; 3] = [Difficulty::Easy, Difficulty::Medium, Difficulty::Hard];

    fn rate(who: [Who; 2], n: u64) -> f32 {
        (0..n).filter(|s| duel_of(who, *s).winner == 0).count() as f32 / n as f32
    }

    #[test]
    fn even_rivals_split_the_wins_and_can_come_back() {
        let mut slips = vec![];
        for l in LEVELS {
            let all: Vec<Tally> = (0..200).map(|s| duel_of([Who::Bot(l); 2], s)).collect();
            let n = all.len() as f32;
            let first = all.iter().filter(|t| t.winner == 0).count() as f32 / n;
            let mean = all.iter().map(|t| t.seconds).sum::<f32>() / n;
            let worst = all.iter().map(|t| t.seconds).fold(0.0, f32::max);
            let back = all.iter().filter(|t| t.falls[0].0 == t.winner).count() as f32 / n;
            let per = |f: fn(&Tally) -> usize| all.iter().map(f).sum::<usize>() as f32 / n;
            let fall = all.iter().flat_map(|t| &t.falls).map(|f| f.1).sum::<f32>() / all.iter().map(|t| t.falls.len()).sum::<usize>() as f32;
            println!("{l:?}: gana el 1.º {:.0} %, {mean:.0} s de media y {worst:.0} s como mucho, {fall:.1} s por asalto, remontadas {:.0} %, plofs {:.1}, esquivas {:.1}, ondas {:.1}, solitos {:.1}, se pasan {:.0} %, deshielo o cuchara {:.0} %", first * 100.0, back * 100.0, per(|t| t.slams), per(|t| t.dodges), per(|t| t.waves), per(|t| t.alone), 100.0 * per(|t| t.overshot) / per(|t| t.falls.len()), 100.0 * per(|t| t.melted) / per(|t| t.falls.len()));
            assert!(per(|t| t.melted) / per(|t| t.falls.len()) < 0.5, "{l:?}: deciden los luchadores, no la tarta");
            slips.push(per(|t| t.overshot) / per(|t| t.falls.len()));
            assert!((0.38..0.62).contains(&first), "{l:?}: {first}");
            assert!(worst < 70.0 && (30.0..45.0).contains(&mean), "{l:?}: {mean} {worst}");
            assert!(back > 0.12, "{l:?}: sin remontadas ({back})");
        }
        assert!(slips[2] < 0.2 && slips[2] < slips[1] + 0.05, "la avanzada no se tira sola más que la media: {slips:?}");
    }

    #[test]
    fn skill_beats_luck() {
        let bot = Who::Bot;
        for (name, a, b, least) in [
            ("intermedio contra principiante", bot(Difficulty::Medium), bot(Difficulty::Easy), 0.58),
            ("avanzado contra intermedio", bot(Difficulty::Hard), bot(Difficulty::Medium), 0.58),
            ("avanzado contra principiante", bot(Difficulty::Hard), bot(Difficulty::Easy), 0.7),
            ("principiante contra quien aporrea a ciegas", bot(Difficulty::Easy), Who::Blind, 0.62),
            ("intermedio contra quien aporrea a ciegas", bot(Difficulty::Medium), Who::Blind, 0.8),
            ("principiante contra nadie", bot(Difficulty::Easy), Who::Asleep, 0.8),
        ] {
            let r = rate([a, b], 400);
            println!("{name}: {:.0} %", r * 100.0);
            assert!(r > least, "{name}: {r}");
        }
    }

    /// Con manos humanas: ni quedarse en el centro ni esperar rinde más que jugar.
    #[test]
    fn people_win_by_playing_not_by_standing_in_the_middle() {
        use Plan::*;
        let (bot, hand) = (Who::Bot, Who::Hand);
        let mut wrong = vec![];
        for (name, a, b, range) in [
            ("adulto que embiste contra el quieto del centro", hand(ADULT, Charge), hand(ADULT, Centre), 0.6..1.0),
            ("adulto con cabeza contra el quieto del centro", hand(ADULT, Clever), hand(ADULT, Centre), 0.6..1.0),
            ("de 9 a 10 años, embistiendo contra el quieto", hand(CHILD, Charge), hand(CHILD, Centre), 0.6..1.0),
            ("de 9 a 10 años, con cabeza contra el quieto", hand(CHILD, Clever), hand(CHILD, Centre), 0.6..1.0),
            ("adulto con cabeza contra quien espera", hand(ADULT, Clever), hand(ADULT, Wait), 0.45..1.0),
            ("adulto con cabeza contra quien contraataca", hand(ADULT, Clever), hand(ADULT, Counter), 0.45..1.0),
            ("adulto a ciegas contra adulto con cabeza", hand(ADULT, Rush), hand(ADULT, Clever), 0.0..0.5),
            ("de 9 a 10 años, a ciegas contra con cabeza", hand(CHILD, Rush), hand(CHILD, Clever), 0.0..0.55),
            ("adulto con pasitos en el centro contra con cabeza", hand(ADULT, Shuffle), hand(ADULT, Clever), 0.0..0.35),
            ("de 9 a 10 años, con pasitos contra con cabeza", hand(CHILD, Shuffle), hand(CHILD, Clever), 0.0..0.35),
            ("quien aporrea contra adulto con cabeza", Who::Masher(true), hand(ADULT, Clever), 0.0..0.4),
            ("adulto con los dos botones en cuanto puede contra la avanzada", hand(ADULT, Both), bot(Difficulty::Hard), 0.0..0.55),
            ("adulto con pasitos en el centro contra la media", hand(ADULT, Shuffle), bot(Difficulty::Medium), 0.0..0.35),
            ("adulto en el centro contra la media", hand(ADULT, Centre), bot(Difficulty::Medium), 0.0..0.2),
            ("adulto que solo embiste contra la fácil", hand(ADULT, Charge), bot(Difficulty::Easy), 0.25..0.7),
            ("de 9 a 10 años, solo embestir contra la fácil", hand(CHILD, Charge), bot(Difficulty::Easy), 0.25..0.6),
            ("adulto que embiste y bota contra la media", hand(ADULT, Clever), bot(Difficulty::Medium), 0.45..0.7),
            ("de 9 a 10 años contra la media", hand(CHILD, Clever), bot(Difficulty::Medium), 0.2..0.4),
            ("adulto hábil contra la avanzada", hand(SKILLED, Clever), bot(Difficulty::Hard), 0.3..0.5),
            ("la avanzada sin embestir contra la entera", Who::Gentle, bot(Difficulty::Hard), 0.0..0.45),
        ] {
            // Medias partidas desde cada lado.
            let all: Vec<Tally> = (0..300).map(|s| either_side(a, b, s)).collect();
            let n = all.len() as f32;
            let rate = all.iter().filter(|t| t.winner == 0).count() as f32 / n;
            let falls = all.iter().map(|t| t.falls.len()).sum::<usize>() as f32;
            let melted = all.iter().map(|t| t.melted).sum::<usize>() as f32 / falls;
            let mean = all.iter().map(|t| t.seconds).sum::<f32>() / n;
            println!("{name}: {:.0} % ({mean:.0} s, deshielo o cuchara {:.0} %)", rate * 100.0, melted * 100.0);
            if !range.contains(&rate) {
                wrong.push(format!("{name}: {rate:.2}"));
            }
        }
        assert!(wrong.is_empty(), "{wrong:?}");
    }

    #[test]
    fn standing_still_sinks_and_makes_you_fly() {
        let still = [Orders::default(); 2];
        let mut b = Bout::new();
        for _ in 0..150 {
            b.advance(&still, 1.0 / 60.0, &mut || 0.5);
        }
        assert!(b.who.iter().all(|w| w.sunk > 0.95), "quieto, hasta la barriga: {}", b.who[0].sunk);
        // Dando unos pasos, fuera.
        for _ in 0..36 {
            b.advance(&[Orders { stick: Vec2::Y, ..default() }, still[1]], 1.0 / 60.0, &mut || 0.5);
        }
        assert!(b.who[0].sunk < 0.05 && b.who[1].sunk > 0.95, "{} {}", b.who[0].sunk, b.who[1].sunk);
        // La misma embestida, con el otro suelto o hundido en pleno centro.
        let hit = |sunk: f32| {
            let mut b = Bout::new();
            (b.who[0].at, b.who[1].at) = (Vec2::new(-2.2, 0.0), Vec2::ZERO);
            (b.who[1].spot, b.who[0].load) = (Vec2::ZERO, 1.0);
            (b.who[1].sunk, b.who[1].still) = (sunk, sunk * 3.0);
            let mut seen = vec![];
            for f in 0..90 {
                seen.extend(b.advance(&[Orders { stick: Vec2::X * f32::from(f < 30), ram: f == 0, hop: false }, still[1]], 1.0 / 60.0, &mut || 0.5));
            }
            assert!(seen.contains(&Event::Slam { by: 0, to: 1 }), "{seen:?}");
            (b.over, b.who[1].at.x, b.who[0].at.length())
        };
        let (loose, deep) = (hit(0.0), hit(1.0));
        assert!(loose.0.is_none() && loose.1 > 1.5, "suelto, pierde terreno pero aguanta: {loose:?}");
        assert!(loose.2 < 1.4, "y quien acierta se queda firme: {loose:?}");
        assert_eq!(deep.0, Some(1), "hundido, a la nata desde el centro: {deep:?}");
    }

    #[test]
    fn missing_costs_little_in_the_middle_and_a_lot_by_the_edge() {
        let miss = |x: f32| {
            let mut b = Bout::new();
            (b.who[0].at, b.who[1].at) = (Vec2::new(x, 0.0), Vec2::new(-4.2, 0.5));
            let mut slid = 0.0;
            let mut slip = false;
            for f in 0..90 {
                slip |= b.advance(&[Orders { stick: Vec2::X * f32::from(f < 5), ram: f == 0, hop: false }, Orders::default()], 1.0 / 60.0, &mut || 0.5).contains(&Event::Slip(0));
                slid += if b.who[0].skid > 0.0 { 1.0 / 60.0 } else { 0.0 };
            }
            assert!(slip);
            (slid, b.over)
        };
        let (middle, edge) = (miss(-0.8), miss(2.4));
        assert!(middle.0 < 0.4 && middle.1.is_none(), "{middle:?}");
        assert_eq!(edge.1, Some(0), "{edge:?}");
    }

    /// Lista no es a tope: hay que dejar que la embestida coja fuerza.
    #[test]
    fn a_full_charge_pushes_harder_and_wins_the_clash() {
        // Se carga sola en cuanto está lista, y lanzarse la gasta.
        let still = [Orders::default(); 2];
        let mut b = Bout::new();
        b.who[0].ram_wait = 0.5;
        for f in 0..(60.0 * (LOAD + 0.6)) as usize {
            b.advance(&still, 1.0 / 60.0, &mut || 0.5);
            assert!(f > 27 || b.who[0].load == 0.0, "antes de recargarse, nada");
        }
        assert!(b.who[0].load == 1.0 && b.who[0].punch() == 1.0);
        b.advance(&[Orders { ram: true, ..default() }, still[1]], 1.0 / 60.0, &mut || 0.5);
        assert!(b.who[0].load < 0.02);
        let run = |load: [f32; 2], both: bool| {
            let mut b = Bout::new();
            (b.who[0].at, b.who[1].at) = (Vec2::new(-1.5, 0.0), Vec2::new(1.5, 0.0));
            (b.who[0].load, b.who[1].load) = (load[0], load[1]);
            let mut seen = vec![];
            for f in 0..60 {
                let on = |s: f32, go: bool| Orders { stick: Vec2::X * s * f32::from(go && f < 25), ram: go && f == 0, hop: false };
                seen.extend(b.advance(&[on(1.0, true), on(-1.0, both)], 1.0 / 60.0, &mut || 0.5));
            }
            (seen, b.who[1].at.x)
        };
        let (weak, full) = (run([0.0, 1.0], false).1 - 1.5, run([1.0, 0.0], false).1 - 1.5);
        assert!(weak > 0.1 && full > 2.0 * weak, "a tope empuja mucho más: {weak} y {full}");
        // Si chocan dos, la más cargada; igualadas, barrigazo.
        assert!(run([1.0, 0.2], true).0.contains(&Event::Slam { by: 0, to: 1 }));
        assert!(run([0.2, 1.0], true).0.contains(&Event::Slam { by: 1, to: 0 }));
        assert!(run([1.0; 2], true).0.contains(&Event::Clash));
    }

    /// El centro tampoco es refugio: la cuchara va también ahí, avisa y lanza a quien pille.
    #[test]
    fn the_spoon_also_visits_the_middle() {
        let mut r = StdRng::seed_from_u64(4);
        let mut dice = move || r.random::<f32>();
        let mut core = 0;
        for _ in 0..40 {
            let mut b = Bout::new();
            b.who[0].at = Vec2::X * 3.0;
            let mut warned = f32::MAX;
            while b.t < 11.0 && b.over.is_none() {
                // Uno se acomoda en el centro y el otro da vueltas.
                b.who[1].at = Vec2::ZERO;
                b.who[0].at = Vec2::from_angle(b.t * 1.2) * 2.6;
                let seen = b.advance(&[Orders::default(); 2], 1.0 / 30.0, &mut dice);
                if seen.iter().any(|e| matches!(e, Event::Warn(s) if s.deep())) {
                    warned = b.t;
                }
                if seen.iter().any(|e| matches!(e, Event::Bite(s) if s.deep())) {
                    assert!(b.t - warned > WARN - 0.1, "avisa antes");
                    assert!(seen.contains(&Event::Flung(1)) && b.who[1].vel.length() > FLING * 0.9, "{seen:?}");
                    core += 1;
                    break;
                }
            }
        }
        assert!(core > 25, "a quien se acomoda le llega casi siempre: {core} de 40");
    }

    /// Pulsar al tuntún no gana, ni siquiera yendo a por el rival.
    #[test]
    fn mashing_towards_the_rival_does_not_win() {
        for (l, most) in LEVELS.into_iter().zip([0.4, 0.35, 0.25]) {
            for both in [false, true] {
                let r = rate([Who::Masher(both), Who::Bot(l)], 300);
                println!("aporrear {} contra {l:?}: {:.0} %", if both { "los dos botones" } else { "solo embestir" }, r * 100.0);
                assert!(r < most, "{l:?}, dos botones {both}: {r}");
            }
        }
    }

    #[test]
    fn a_missed_charge_slips_and_takes_the_blame() {
        let mut b = Bout::new();
        // De espaldas al rival y hacia el borde.
        let away = [Orders { stick: -Vec2::X, ram: true, hop: false }, Orders::default()];
        b.who[0].at = Vec2::new(-R0 + 2.2, 0.0);
        let mut seen = b.advance(&away, 1.0 / 60.0, &mut || 0.5);
        for _ in 0..120 {
            seen.extend(b.advance(&[Orders::default(); 2], 1.0 / 60.0, &mut || 0.5));
        }
        assert!(seen.contains(&Event::Fall(0)) && b.overshot, "{seen:?}");
        // En mitad de la tarta no se cae, pero tampoco puede botar mientras resbala.
        let mut b = Bout::new();
        b.who[0].at = Vec2::new(1.5, 3.0);
        b.who[1].at = Vec2::new(1.5, -3.0);
        let mut seen = b.advance(&away, 1.0 / 60.0, &mut || 0.5);
        for _ in 0..34 {
            seen.extend(b.advance(&[Orders { hop: true, ..default() }, Orders::default()], 1.0 / 60.0, &mut || 0.5));
        }
        assert!(b.over.is_none() && b.who[0].skid > 0.0 && !seen.contains(&Event::Leap(0)), "{seen:?}");
    }

    #[test]
    fn the_jelly_sinks_leans_and_settles() {
        let mut j = Jelly::new();
        let p = Vec2::new(2.5, 0.0);
        for _ in 0..360 {
            j.step(&[(p, 40.0)], 1.0 / 60.0);
        }
        assert!(j.dent(p) < -0.12 && j.dent(p) > -0.7, "se hunde bajo el peso: {}", j.dent(p));
        assert!(j.top(Vec2::X * 4.2) < j.top(Vec2::X * -4.2) - 0.1, "se inclina hacia quien pisa");
        assert!(j.slope(p).x < 0.0, "y la cuesta tira hacia fuera");
        j.thump(Vec2::ZERO, 9.0);
        let mut felt: f32 = 0.0;
        for _ in 0..60 {
            j.step(&[], 1.0 / 60.0);
            felt = felt.max((j.dent(Vec2::new(0.0, 2.4))).abs());
        }
        assert!(felt > 0.01, "el golpe llega lejos: {felt}");
        for _ in 0..900 {
            j.step(&[], 1.0 / 60.0);
        }
        assert!(j.lift.iter().all(|h| h.abs() < 0.01) && j.tilt.length() < 0.002, "y acaba quieta");
    }

    #[test]
    fn spoonfuls_open_a_gap_only_where_they_fall() {
        let mut j = Jelly::new();
        let b = Bite::new(&j.rim, 1.0);
        j.bite(b);
        for _ in 0..60 {
            j.step(&[], 1.0 / 60.0);
        }
        assert!(j.rim.along(1.0) < R0 - 1.1 && (j.rim.along(4.0) - R0).abs() < 1e-3);
        assert!(j.rim.margin(b.at * 0.9) < 0.0);
    }

    #[test]
    fn a_hop_clears_the_charge_and_the_wave() {
        let mut dice = || 0.5;
        let still = Orders::default();
        let run = |hop: Option<usize>| {
            let mut b = Bout::new();
            b.who[0].at.x = -0.6;
            let mut seen = vec![];
            for f in 0..50 {
                let o = [Orders { stick: Vec2::X, ram: f == 0, hop: false }, Orders { hop: hop == Some(f), ..still }];
                seen.extend(b.advance(&o, 1.0 / 60.0, &mut || 0.5));
            }
            seen
        };
        assert!(run(None).contains(&Event::Slam { by: 0, to: 1 }));
        let jumped = run(Some(18));
        assert!(jumped.contains(&Event::Dodge(1)) && !jumped.contains(&Event::Slam { by: 0, to: 1 }), "{jumped:?}");
        // La onda empuja a quien está plantado.
        let mut b = Bout::new();
        let mut seen = vec![];
        for f in 0..120 {
            seen.extend(b.advance(&[Orders { hop: f == 0, ..still }, still], 1.0 / 60.0, &mut dice));
        }
        assert!(seen.contains(&Event::Wave(1)) && b.who[1].at.x > home(1).x + 0.35, "{seen:?}");
    }

    #[test]
    fn meshes_follow_the_jelly_and_face_out() {
        let mut b = Bout::new();
        let mut r = StdRng::seed_from_u64(4);
        let mut brains = [Brain::default(); 2];
        for _ in 0..400 {
            let o = [0, 1].map(|k| brains[k].think(&b, k, Difficulty::Hard, &mut || r.random::<f32>()));
            b.advance(&o, 1.0 / 30.0, &mut || r.random::<f32>());
            if b.over.is_some() {
                b.again(1);
            }
        }
        for core in [false, true] {
            let rows = profile(if core { INSET } else { 0.0 }, !core);
            let [pos, nor, col] = mould(&b.jelly, &rows, 72, core, Some((Bite::new(&b.jelly.rim, 0.0), 1.0)));
            assert!(pos.iter().chain(&nor).chain(&col).all(|v| v.is_finite()));
            assert!(col.iter().all(|c| c.min_element() >= 0.0 && c.max_element() <= 1.01));
            // Por arriba mira arriba; las caras, hacia fuera.
            assert!(nor[(rows.len() - 8) * 72].y > 0.6);
            for t in faces(rows.len(), 72).chunks(3) {
                let [p, q, s] = [t[0], t[1], t[2]].map(|i| pos[i as usize].truncate());
                let n = (q - p).cross(s - p);
                assert!(n.length() < 1e-5 || n.normalize().dot(nor[t[0] as usize].truncate()) > -0.3);
            }
        }
        let [pos, nor, _] = belly(Color::WHITE, Vec3::splat(0.1), 1.0, Some(1.0));
        assert!(pos.iter().zip(&nor).all(|(p, n)| p.is_finite() && n.is_finite()));
    }

    #[test]
    fn the_spoon_comes_and_goes() {
        let b = Bite::new(&Jelly::new().rim, 2.0);
        assert!(spoon_path(&b, 0.0).unwrap().0.y > 8.0 && spoon_path(&b, WARN + 0.16).unwrap().0.y < H);
        assert!(spoon_path(&b, WARN + 1.8).is_none());
        // Delante espera a un lado y por debajo de las cabezas.
        let front = Bite::new(&Jelly::new().rim, PI / 2.0);
        let wait = spoon_path(&front, 1.0).unwrap().0;
        assert!(wait.x.abs() > 3.0 && wait.y < H + 1.6, "{wait}");
    }
}
