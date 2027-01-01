//! Duelo de almohadas: dos camas, golpes que se ven venir y plumas hasta en la lámpara.
//!
//! El golpe alto se para con el bloqueo y el bajo se esquiva de un salto. Cada golpe limpio empuja
//! hacia el borde de la cama; el tercero, al suelo. Todo cuesta aliento, y quien se queda esperando
//! va reculando hasta perder pie.

use std::f32::consts::{PI, TAU};

use bevy::light::NotShadowCaster;

use super::blind_auction::attach;
use super::decor::*;
use super::shared::*;
use super::table::*;
use super::*;
use crate::avatar::anim::{AvatarParts, animate_avatars};
use crate::avatar::rig::{ARM, ARM_REST, BODY, ELBOW, HALF_ARM, HALF_ELBOW, TORSO};
use crate::avatar::build::{HIP, UPPER_ARM};
use crate::avatar::{Anim, AvatarAnim, Pose};
use crate::booth::dressed;
use crate::network::{Choice, Pad};
use crate::textures::Tex;

/// Habitación de noche con las lamparitas encendidas.
pub const LOOK: Look = Look {
    sun: hex(0xd8d2ff),
    lux: 6_200.0,
    ambient: hex(0xc9b8f0),
    brightness: 1_050.0,
    haze: hex(0x4a3f86),
    fog: (40.0, 160.0),
    tint: hex(0x9a90ff),
    reach: 95.0,
    graded: true,
};

// ---------------------------------------------------------------- Reglas

/// Golpes limpios que tiran de la cama.
const HITS: u32 = 3;
/// Al agotarse, gana quien haya encajado menos; con empate, el siguiente golpe decide.
const LIMIT: f32 = 42.0;
const GOLDEN: f32 = 12.0;
/// Dos almohadas que llegan casi a la vez chocan en el aire.
const CLASH: f32 = 0.11;
/// Lo que tarda en pegar cada golpe desde que empieza a verse.
const HIGH: f32 = 0.78;
const LOW: f32 = 0.68;
/// Un contragolpe sale antes, pero quien esté atento aún puede pararlo.
const RIPOSTE: f32 = 0.75;
/// En un peloteo, cada contragolpe sale algo más deprisa que el anterior, hasta un límite.
const RALLY: f32 = 0.08;
const RALLY_MIN: f32 = 0.55;
/// Lo que tarda en recomponerse quien se estrella contra un bloqueo o barre el aire.
const REPELLED: f32 = 0.45;
const WHIFFED: f32 = 0.55;
/// Segundos sin pelear en los que se empieza a recular, y en los que se pierde pie en el borde.
const COLD: f32 = 3.5;
const EDGE: f32 = 6.5;
/// Parte del impulso en la que aún se puede cambiar de idea.
const FEINT: f32 = 0.5;
const GUARD: f32 = 0.62;
const HOP: f32 = 0.66;
const HURT: f32 = 1.0;
const GASP: f32 = 1.6;
/// Aliento al recuperarse: lo mismo que habría dado descansar ese rato, así que ahogarse no compensa.
const SECOND_WIND: f32 = 34.0;
const BREATH: f32 = 100.0;
/// Aliento de más por cada vez que se repite el mismo golpe.
const STUBBORN: f32 = 5.0;
/// Aliento que devuelve una buena defensa.
const RELIEF: f32 = 30.0;
/// Y por cada pulsación a destiempo.
const FLAIL: f32 = 3.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Blow {
    High,
    Low,
}

impl Blow {
    fn color(self) -> Color {
        [PINK, SKY][self as usize]
    }

    fn other(self) -> Self {
        if self == Blow::High { Blow::Low } else { Blow::High }
    }

    /// Lo que lo para.
    fn answer(self) -> Act {
        if self == Blow::High { Act::Block } else { Act::Dodge }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Act {
    Swing(Blow),
    Block,
    Dodge,
}

impl Act {
    const ALL: [Act; 4] = [Act::Swing(Blow::High), Act::Swing(Blow::Low), Act::Block, Act::Dodge];

    fn cost(self) -> f32 {
        match self {
            Act::Swing(Blow::High) => 25.0,
            Act::Swing(Blow::Low) => 21.0,
            _ => 10.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    Idle,
    /// Coge impulso; al acabar, pega.
    Wind(Blow),
    /// Descolocado después de pegar.
    Spent(Blow),
    Guard,
    Hop,
    Hurt(Blow),
    /// Sin aliento o haciendo equilibrios en el borde: ni pega ni se defiende.
    Gasp,
    /// Fuera de combate.
    Down,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Event {
    Wind(usize, Blow),
    Feint(usize, Blow),
    Hit(usize, Blow),
    Blocked(usize),
    Dodged(usize),
    Clash,
    /// Al aire, sin que nadie se haya defendido.
    Miss(usize),
    Guard(usize),
    Hop(usize),
    Gasp(usize),
    /// Lleva demasiado sin pelear: empieza a recular, y luego pierde pie.
    Cold(usize),
    Slip(usize),
    Golden,
}

#[derive(Clone, Debug)]
struct Fighter {
    state: State,
    /// Segundos en este estado y lo que dura.
    t: f32,
    len: f32,
    breath: f32,
    /// Golpes limpios encajados.
    taken: u32,
    /// Segundos que quedan para contragolpear, y los contragolpes que lleva el peloteo.
    riposte: f32,
    rally: u32,
    safe: f32,
    rest: f32,
    feinted: bool,
    /// Lo último que se ha pulsado demasiado pronto, y cuánto hace.
    next: Option<(Act, f32)>,
    /// Cuenta los impulsos: así la CPU sabe si el que ve es nuevo.
    winds: u32,
    /// El último golpe y cuántas veces seguidas lo ha repetido: insistir cansa más y se ve venir.
    habit: Option<Blow>,
    same: u32,
    /// Golpes seguidos sin cubrirse ni una vez.
    fury: u32,
    /// Segundos sin pegar ni parar nada.
    cold: f32,
    /// Ha perdido pie en el borde; si no, es que jadea.
    slip: bool,
    /// Su último golpe ha rebotado en otra almohada.
    repelled: bool,
}

impl Fighter {
    fn new() -> Self {
        Self { state: State::Idle, t: 0.0, len: 0.0, breath: BREATH, taken: 0, riposte: 0.0, rally: 0, safe: 0.0, rest: 1.0, feinted: false, next: None, winds: 0, habit: None, same: 0, fury: 0, cold: 0.0, slip: false, repelled: false }
    }

    fn enter(&mut self, state: State, len: f32) {
        (self.state, self.t, self.len) = (state, 0.0, len);
    }

    /// ¿Puede hacerlo ahora mismo? A medio impulso se puede cambiar de golpe, una sola vez, o cubrirse.
    fn free(&self, act: Act) -> bool {
        match self.state {
            State::Idle => true,
            State::Wind(b) => self.t < self.len * FEINT && !self.feinted && act != Act::Swing(b),
            _ => false,
        }
    }

    /// Lo que ha reculado por no pelear, de 0 a 1.
    fn retreat(&self) -> f32 {
        if self.slip && self.state == State::Gasp { 1.0 } else { ((self.cold - COLD) / (EDGE - COLD)).clamp(0.0, 1.0) }
    }
}

#[derive(Clone, Debug)]
struct Duel {
    who: [Fighter; 2],
    t: f32,
    golden: bool,
    /// Si los dos se arrugan a la vez, quién pierde pie primero; luego se turnan.
    first: usize,
    /// `Some(None)` son tablas.
    over: Option<Option<usize>>,
}

impl Duel {
    fn new() -> Self {
        Self { who: [Fighter::new(), Fighter::new()], t: 0.0, golden: false, first: 0, over: None }
    }

    fn landed(&self, k: usize) -> u32 {
        self.who[1 - k].taken
    }

    fn step(&mut self, acts: [Option<Act>; 2], dt: f32) -> Vec<Event> {
        let mut out = vec![];
        if self.over.is_some() {
            return out;
        }
        self.t += dt;
        for (k, act) in acts.into_iter().enumerate() {
            self.tick(k, dt, &mut out);
            if let Some(a) = act {
                let f = &mut self.who[k];
                f.next = Some((a, 0.0));
                // Aporrear con la almohada ya en danza cansa.
                if !f.free(a) && !matches!(f.state, State::Hurt(_) | State::Gasp | State::Down) {
                    f.breath -= FLAIL;
                }
            }
            self.obey(k, &mut out);
        }
        self.chill(dt, &mut out);
        let ready = |f: &Fighter| match f.state {
            State::Wind(b) if f.t >= f.len => Some(b),
            _ => None,
        };
        let (a, b) = (ready(&self.who[0]), ready(&self.who[1]));
        if let Some(k) = if a.is_some() { Some(0) } else if b.is_some() { Some(1) } else { None } {
            let foe = &self.who[1 - k];
            if matches!(foe.state, State::Wind(_)) && foe.len - foe.t < CLASH {
                for f in &mut self.who {
                    if let State::Wind(b) = f.state {
                        f.enter(State::Spent(b), 0.62);
                        (f.cold, f.repelled) = (0.0, true);
                    }
                }
                out.push(Event::Clash);
            } else {
                self.strike(k, a.or(b).unwrap_or(Blow::High), &mut out);
            }
        }
        if self.over.is_none() && self.t >= LIMIT {
            let [a, b] = [0, 1].map(|k| self.who[k].taken);
            if a != b {
                self.over = Some(Some(usize::from(a > b)));
            } else if self.t >= LIMIT + GOLDEN {
                self.over = Some(None);
            } else if !self.golden {
                self.golden = true;
                out.push(Event::Golden);
            }
        }
        out
    }

    /// Quien ni pega ni para nada va reculando hasta el borde y allí pierde pie un momento. Mientras le
    /// atacan no corre el tiempo, y una buena defensa lo pone a cero.
    fn chill(&mut self, dt: f32, out: &mut Vec<Event>) {
        let busy = |f: &Fighter| !matches!(f.state, State::Idle | State::Guard | State::Hop);
        let mut late = [false; 2];
        for k in 0..2 {
            if busy(&self.who[k]) || matches!(self.who[1 - k].state, State::Wind(_)) {
                continue;
            }
            let f = &mut self.who[k];
            if f.cold < COLD && f.cold + dt >= COLD {
                out.push(Event::Cold(k));
            }
            f.cold += dt;
            late[k] = f.cold >= EDGE;
        }
        let k = match late {
            [true, true] => self.first,
            [false, false] => return,
            [zero, _] => usize::from(!zero),
        };
        self.first = 1 - k;
        let f = &mut self.who[k];
        f.enter(State::Gasp, GASP);
        (f.next, f.cold, f.slip) = (None, 0.0, true);
        // El otro no cae a la vez: tiene su oportunidad.
        self.who[1 - k].cold = self.who[1 - k].cold.min(COLD);
        out.push(Event::Slip(k));
    }

    fn tick(&mut self, k: usize, dt: f32, out: &mut Vec<Event>) {
        let behind = self.who[k].taken > self.who[1 - k].taken;
        let f = &mut self.who[k];
        f.t += dt;
        f.riposte = (f.riposte - dt).max(0.0);
        f.safe = (f.safe - dt).max(0.0);
        if let Some((_, age)) = &mut f.next {
            *age += dt;
            if *age > 0.25 {
                f.next = None;
            }
        }
        if f.state == State::Idle {
            f.rest += dt;
            if f.rest > 0.25 {
                // Quien va perdiendo saca fuerzas de flaqueza.
                f.breath = (f.breath + if behind { 25.0 } else { 20.0 } * dt).min(BREATH);
            }
        } else if f.t >= f.len && !matches!(f.state, State::Wind(_) | State::Down) {
            if f.state == State::Gasp {
                f.breath = SECOND_WIND;
            }
            f.rest = 0.0;
            if f.breath <= 0.0 {
                f.enter(State::Gasp, GASP);
                (f.next, f.slip) = (None, false);
                out.push(Event::Gasp(k));
            } else {
                f.enter(State::Idle, 0.0);
            }
        }
    }

    /// Hace lo último que se ha pedido, si puede.
    fn obey(&mut self, k: usize, out: &mut Vec<Event>) {
        let f = &mut self.who[k];
        let Some((act, _)) = f.next else { return };
        if !f.free(act) {
            return;
        }
        let turn = f.state != State::Idle;
        f.next = None;
        if !matches!(act, Act::Swing(_)) {
            f.fury = 0;
        }
        f.breath -= if turn { act.cost() * 0.35 } else { act.cost() };
        match act {
            Act::Swing(b) => {
                let quick = f.riposte > 0.0;
                f.enter(State::Wind(b), if b == Blow::High { HIGH } else { LOW } * if quick { (RIPOSTE - RALLY * f.rally as f32).max(RALLY_MIN) } else { 1.0 });
                f.rally = if quick { f.rally + 1 } else { 0 };
                (f.riposte, f.feinted) = (0.0, turn);
                f.winds += 1;
                f.same = if f.habit == Some(b) { f.same + 1 } else { 0 };
                f.habit = Some(b);
                f.fury += 1;
                f.breath -= STUBBORN * f.same.min(3) as f32;
                out.push(if turn { Event::Feint(k, b) } else { Event::Wind(k, b) });
            }
            Act::Block => {
                f.enter(State::Guard, GUARD);
                out.push(Event::Guard(k));
            }
            Act::Dodge => {
                f.enter(State::Hop, HOP);
                out.push(Event::Hop(k));
            }
        }
    }

    fn strike(&mut self, k: usize, blow: Blow, out: &mut Vec<Event>) {
        let [a, b] = &mut self.who;
        let (me, foe) = if k == 0 { (a, b) } else { (b, a) };
        let covered = match foe.state {
            State::Guard => blow == Blow::High && foe.t > 0.04,
            State::Hop => blow == Blow::Low && (0.06..0.58).contains(&foe.t),
            _ => false,
        };
        (me.cold, me.repelled) = (0.0, covered && blow == Blow::High);
        if covered {
            foe.cold = 0.0;
            // Quien acierta con la defensa recupera aliento y contragolpea antes que nadie.
            foe.breath = (foe.breath + RELIEF).min(BREATH);
            (foe.riposte, foe.rally) = (0.95, me.rally);
            me.enter(State::Spent(blow), if blow == Blow::High { REPELLED } else { WHIFFED });
            if blow == Blow::High {
                foe.t = foe.t.max(foe.len - 0.14);
                out.push(Event::Blocked(1 - k));
            } else {
                out.push(Event::Dodged(1 - k));
            }
        } else if foe.safe > 0.0 || matches!(foe.state, State::Hurt(_)) {
            me.enter(State::Spent(blow), 0.6);
            out.push(Event::Miss(k));
        } else {
            foe.taken += 1;
            foe.breath = foe.breath.max(45.0);
            (foe.next, foe.safe, foe.riposte, foe.cold) = (None, HURT + 0.2, 0.0, 0.0);
            foe.enter(State::Hurt(blow), HURT);
            // Los dos vuelven a la vez: un golpe limpio no regala el siguiente.
            me.enter(State::Spent(blow), HURT);
            out.push(Event::Hit(k, blow));
            if foe.taken >= HITS || self.golden {
                foe.enter(State::Down, 0.0);
                self.over = Some(Some(k));
            }
        }
    }
}

// ---------------------------------------------------------------- CPU

/// Ve venir el golpe, tarda en reaccionar y no siempre acierta.
#[derive(Clone, Debug, Default)]
struct Brain {
    /// Lo que falta para el siguiente ataque.
    wait: f32,
    seen: u32,
    answer: Option<(f32, Act)>,
    /// Momento del impulso en el que cambiará de golpe.
    trick: Option<f32>,
    winded: bool,
}

impl Brain {
    fn think(&mut self, g: &Duel, k: usize, level: Difficulty, dt: f32, dice: &mut impl FnMut() -> f32) -> Option<Act> {
        let (me, foe) = (&g.who[k], &g.who[1 - k]);
        let mut bell = |mean: f32, sd: f32| mean + sd * (dice() + dice() + dice() - 1.5) * 2.0;
        if let State::Wind(b) = foe.state && foe.winds != self.seen {
            self.seen = foe.winds;
            let slow = bell(by_level(level, [0.48, 0.42, 0.30]), by_level(level, [0.10, 0.08, 0.06]));
            let r = dice();
            // A quien repite, o solo sabe pegar, se le ve el plumero.
            let good = by_level(level, [0.60, 0.75, 0.845]) + 0.1 * foe.same.min(3) as f32 + 0.07 * foe.fury.saturating_sub(2).min(4) as f32;
            self.answer = if r < good {
                Some((slow, b.answer()))
            } else if r < good + 0.10 {
                Some((slow, b.other().answer()))
            } else {
                None
            };
        }
        if let Some((left, act)) = &mut self.answer {
            *left -= dt;
            if *left <= 0.0 {
                let act = *act;
                self.answer = None;
                // Con el golpe ya en marcha, a veces confía en llegar antes.
                if !matches!(me.state, State::Wind(_)) || dice() < 0.5 {
                    return Some(act);
                }
            }
        }
        if let (State::Wind(b), Some(at)) = (me.state, self.trick) {
            if me.t >= at {
                self.trick = None;
                return Some(Act::Swing(b.other()));
            }
            return None;
        }
        if me.state != State::Idle || self.answer.is_some() {
            return None;
        }
        self.wait -= dt;
        // Hueco: el rival está sin aliento o descolocado.
        let open = me.riposte > 0.0 || foe.state == State::Gasp;
        if open != self.winded {
            self.winded = open;
            if open && dice() < by_level(level, [0.4, 0.7, 0.92]) {
                self.wait = self.wait.min(by_level(level, [0.35, 0.2, 0.08]) * (0.6 + 0.8 * dice()));
            }
        }
        // Reculando hacia el borde no hay nada que esperar.
        let pushed = me.cold > COLD + 0.6;
        if !pushed && (self.wait > 0.0 || me.breath < by_level(level, [4.0, 32.0, 30.0]) && !open) {
            return None;
        }
        self.wait = by_level(level, [0.45, 0.45, 0.4]) + by_level(level, [2.0, 1.8, 1.5]) * dice();
        self.trick = (me.riposte <= 0.0 && dice() < by_level(level, [0.04, 0.16, 0.45])).then(|| 0.2 + 0.12 * dice());
        Some(Act::Swing(if dice() < 0.52 { Blow::High } else { Blow::Low }))
    }
}

// ---------------------------------------------------------------- Dibujo: posturas

/// Alto del colchón y tamaño de quien se bate.
const TOP: f32 = 0.95;
const SIZE: f32 = 1.3;
/// Sitio de partida de cada uno y lo que retrocede con cada golpe limpio.
const POST: f32 = 1.1;
const RETREAT: f32 = 0.58;
/// Distancia entre los dos cuando la almohada llega a su sitio.
const REACH: f32 = 1.42;
/// Lo mismo cuando no hay cuerpo que alcanzar: almohada contra guardia, y almohada contra almohada.
const REACH_GUARD: f32 = 2.0;
const REACH_MEET: f32 = 1.95;
/// Dónde aterriza quien se cae: en el montón de cojines de su lado.
const PILE: Vec3 = Vec3::new(3.8, 0.0, 0.85);

/// Un duelista en un instante, en medidas de avatar. «Cerca» es el lado de la cámara, +x: quien mira
/// al otro lado se dibuja en espejo.
#[derive(Clone, Copy, Debug)]
struct Stance {
    pose: Pose,
    /// Dónde agarra la almohada, hacia dónde apunta y hacia dónde va su lado ancho.
    grip: Vec3,
    dir: Vec3,
    wide: Vec3,
    /// Cuánto agarra la mano del fondo: de 0 (va suelta) a 1.
    both: f32,
}

impl Stance {
    fn lerp(&self, o: &Stance, k: f32) -> Stance {
        Stance { pose: self.pose.lerp(&o.pose, k), grip: self.grip.lerp(o.grip, k), dir: self.dir.lerp(o.dir, k), wide: self.wide.lerp(o.wide, k), both: self.both + (o.both - self.both) * k }
    }

    /// En espejo para quien mira hacia +x en la tele.
    fn mirrored(mut self) -> Stance {
        let turn = |v: &mut Vec3| (v.y, v.z) = (-v.y, -v.z);
        [&mut self.pose.body, &mut self.pose.torso, &mut self.pose.head].into_iter().for_each(turn);
        self.pose.arms.swap(0, 1);
        self.pose.legs.swap(0, 1);
        for v in [&mut self.pose.offset, &mut self.grip, &mut self.dir, &mut self.wide] {
            v.x = -v.x;
        }
        self
    }
}

const fn v(x: f32, y: f32, z: f32) -> Vec3 {
    Vec3::new(x, y, z)
}

fn stance(body: Vec3, torso: Vec3, head: Vec3, legs: [Vec3; 2], drop: f32, grip: Vec3, dir: Vec3, wide: Vec3) -> Stance {
    let pose = Pose { offset: Vec3::Y * drop, body, torso, head, legs, arms: [v(0.5, 0.4, 0.6); 2], squash: 1.0, ..default() };
    Stance { pose, grip, dir, wide, both: 1.0 }
}

/// En guardia, con las rodillas flojas y la almohada por delante.
fn ready() -> Stance {
    stance(Vec3::ZERO, v(0.12, 0.22, 0.0), v(-0.05, -0.2, 0.0), [v(0.42, 0.16, 0.5), v(-0.22, 0.16, 0.42)], -0.05, v(0.07, 0.86, 0.29), v(0.3, 0.62, 0.72), v(0.6, -0.6, 0.45))
}

/// Almohada por encima del hombro y cuerpo echado atrás.
fn high_up() -> Stance {
    stance(v(-0.1, 0.0, 0.0), v(-0.2, 0.75, 0.0), v(0.1, -0.7, 0.0), [v(0.85, 0.1, 1.1), v(-0.12, 0.14, 0.2)], 0.0, v(0.25, 1.42, 0.04), v(0.12, 0.86, -0.5), v(0.3, 0.3, 0.9))
}

fn high_hit() -> Stance {
    stance(v(0.16, 0.0, 0.0), v(0.34, -0.5, 0.0), v(-0.2, 0.4, 0.0), [v(0.75, 0.1, 0.5), v(-0.7, 0.12, 0.35)], 0.02, v(0.02, 1.2, 0.42), v(-0.08, 0.3, 0.95), v(0.5, 0.85, 0.0))
}

fn high_end() -> Stance {
    stance(v(0.14, 0.0, 0.0), v(0.62, -0.7, 0.0), v(-0.3, 0.5, 0.0), [v(0.72, 0.12, 0.75), v(-0.5, 0.12, 0.4)], -0.08, v(-0.06, 0.78, 0.36), v(-0.35, -0.72, 0.6), v(0.6, 0.5, 0.5))
}

/// Las dos almohadas se encuentran en alto, punta con punta.
fn high_meet() -> Stance {
    let mut s = high_hit();
    (s.grip, s.dir) = (v(0.02, 1.16, 0.36), v(-0.02, 0.72, 0.68));
    s
}

/// Rebota contra otra almohada: la suya sale despedida hacia atrás y el cuerpo va detrás.
fn high_back() -> Stance {
    stance(v(-0.2, 0.0, 0.0), v(-0.42, 0.5, 0.0), v(-0.1, -0.4, 0.0), [v(1.0, 0.1, 0.7), v(-0.15, 0.14, 0.25)], 0.0, v(0.25, 1.3, 0.05), v(0.25, 0.7, -0.65), v(0.3, 0.3, 0.9))
}

/// Agazapado, con la almohada a ras de colchón y por detrás.
fn low_up() -> Stance {
    stance(v(0.1, 0.0, 0.0), v(0.52, 0.95, 0.0), v(-0.42, -0.85, 0.0), [v(1.05, 0.2, 1.55), v(0.25, 0.24, 1.3)], -0.24, v(0.25, 0.74, 0.02), v(0.42, -0.3, -0.85), v(0.0, 1.0, -0.3))
}

fn low_hit() -> Stance {
    stance(v(0.2, 0.0, 0.0), v(0.66, -0.35, 0.0), v(-0.55, 0.25, 0.0), [v(1.05, 0.14, 1.15), v(-0.35, 0.2, 0.9)], -0.22, v(0.04, 0.72, 0.42), v(-0.05, -0.3, 0.95), Vec3::Y)
}

fn low_end() -> Stance {
    stance(v(0.12, 0.0, 0.0), v(0.5, -0.95, 0.0), v(-0.35, 0.75, 0.0), [v(0.9, 0.18, 1.2), v(-0.1, 0.24, 1.0)], -0.2, v(-0.16, 0.74, 0.3), v(-0.9, -0.05, 0.35), Vec3::Y)
}

fn low_meet() -> Stance {
    let mut s = low_hit();
    (s.grip, s.dir) = (v(0.06, 0.8, 0.28), v(0.05, -0.62, 0.55));
    s
}

fn low_back() -> Stance {
    stance(v(-0.16, 0.0, 0.0), v(-0.15, 0.75, 0.0), v(-0.1, -0.6, 0.0), [v(0.95, 0.14, 0.85), v(-0.05, 0.2, 0.5)], -0.08, v(0.3, 0.86, 0.04), v(0.55, 0.1, -0.8), Vec3::Y)
}

/// Parapetado: la almohada, de pie delante de la cara.
fn guard() -> Stance {
    stance(v(-0.06, 0.0, 0.0), v(0.16, 0.1, 0.0), v(0.18, -0.1, 0.0), [v(0.5, 0.2, 0.75), v(-0.35, 0.18, 0.55)], -0.1, v(0.02, 0.98, 0.38), v(0.03, 0.99, -0.02), v(0.85, 0.0, 0.5))
}

/// En el aire, con las piernas recogidas y la almohada volando por detrás.
fn hop() -> Stance {
    let mut s = stance(v(0.08, 0.0, 0.0), v(0.22, 0.6, 0.0), v(0.1, -0.5, 0.0), [v(1.55, 0.3, 2.0), v(1.35, 0.3, 2.1)], 0.0, v(0.32, 0.92, 0.02), v(0.5, -0.05, -0.85), Vec3::Y);
    (s.both, s.pose.arms) = (0.0, [v(0.7, 1.7, 0.4); 2]);
    s
}

/// Con los talones fuera de la cama y los brazos como aspas.
fn teetering(t: f32) -> Stance {
    let (a, b) = ((t * 13.0).sin(), (t * 13.0).cos());
    let mut s = stance(v(-0.24 + 0.09 * (t * 5.0).sin(), 0.0, 0.05 * a), v(0.12, 0.2, 0.06 * b), v(0.2, 0.0, 0.0), [v(0.75 + 0.2 * a, 0.12, 0.3), v(-0.05, 0.2, 0.3)], 0.0, v(0.42, 1.05 + 0.12 * a, 0.12 + 0.12 * b), v(0.85, 0.35 + 0.3 * a, 0.3 * b), Vec3::Y);
    (s.both, s.pose.arms) = (0.0, [v(0.9 * a, 1.7 + 0.4 * b, 0.3); 2]);
    s
}

fn hurt_high() -> Stance {
    let mut s = stance(v(-0.22, 0.0, 0.0), v(-0.55, 0.35, 0.12), v(-0.55, 0.5, 0.2), [v(0.95, 0.12, 0.5), v(-0.2, 0.2, 0.35)], 0.0, v(0.34, 1.0, 0.06), v(0.75, 0.2, -0.5), Vec3::Y);
    (s.both, s.pose.arms) = (0.0, [v(0.6, 1.9, 0.4); 2]);
    s
}

/// Le han barrido los pies: sentado en el colchón.
fn hurt_low() -> Stance {
    let mut s = stance(v(-0.12, 0.0, 0.0), v(-0.2, 0.2, 0.0), v(-0.2, 0.2, 0.15), [v(1.6, 0.25, 0.35), v(1.4, 0.35, 0.6)], -0.62, v(0.36, 0.92, 0.2), v(0.8, -0.12, 0.5), Vec3::Y);
    (s.both, s.pose.arms) = (0.0, [v(-0.5, 1.0, 0.5); 2]);
    s
}

/// Sin aliento: doblado y con la almohada a rastras.
fn gasping() -> Stance {
    stance(Vec3::ZERO, v(0.78, 0.15, 0.0), v(0.2, 0.0, 0.0), [v(0.35, 0.22, 0.55), v(0.1, 0.22, 0.5)], -0.08, v(0.08, 0.72, 0.36), v(0.15, -0.8, 0.5), Vec3::X)
}

fn victory(h: f32) -> Stance {
    let mut s = stance(Vec3::ZERO, v(-0.1, 0.0, 0.0), v(-0.18, 0.0, 0.0), [v(0.3 + 0.5 * h, 0.12, 0.6 + 0.6 * h), v(0.2 + 0.3 * h, 0.12, 0.5 + 0.7 * h)], 0.0, v(0.5, 1.56, 0.02), v(-0.08 + 0.25 * h, 1.0, -0.05), Vec3::X);
    (s.both, s.pose.arms) = (0.0, [v(0.2, 2.5, 0.35); 2]);
    s
}

/// Acelera al principio y frena al final.
fn ease(a: f32, b: f32, x: f32) -> f32 {
    crate::avatar::rig::smooth(a, b, x)
}

/// La postura que le toca a un duelista según lo que está haciendo. `meet`: su almohada va a dar con
/// la del otro en el aire.
fn figure(f: &Fighter, t: f32, meet: bool) -> Stance {
    let contact = |b: Blow| match (b, meet) {
        (Blow::High, false) => high_hit(),
        (Blow::High, true) => high_meet(),
        (Blow::Low, false) => low_hit(),
        (Blow::Low, true) => low_meet(),
    };
    let q = if f.len > 0.0 { (f.t / f.len).min(1.0) } else { 0.0 };
    let mut out = match f.state {
        State::Wind(b) => {
            let (up, hit) = (if b == Blow::High { high_up() } else { low_up() }, contact(b));
            let mut s = ready().lerp(&up, ease(0.0, 0.34, q));
            // Aguanta un instante, vibrando de ganas, y suelta el latigazo.
            s.pose.torso.x -= 0.1 * ease(0.34, 0.7, q);
            s.grip.y += 0.012 * (t * 55.0).sin() * ease(0.2, 0.5, q);
            s.lerp(&hit, ((q - 0.74) / 0.26).clamp(0.0, 1.0).powf(1.6))
        }
        State::Spent(b) if f.repelled => {
            let back = if b == Blow::High { high_back() } else { low_back() };
            contact(b).lerp(&back, ease(-0.04, 0.13, f.t)).lerp(&ready(), ease(0.24, f.len + 0.05, f.t))
        }
        State::Spent(b) => {
            let (hit, end) = if b == Blow::High { (high_hit(), high_end()) } else { (low_hit(), low_end()) };
            hit.lerp(&end, ease(0.02, 0.2, f.t)).lerp(&ready(), ease(0.28, f.len.min(0.8), f.t))
        }
        // Si ha parado el golpe, aguanta la guardia hasta que el otro se aparta.
        State::Guard => ready().lerp(&guard(), ease(0.0, 0.09, f.t)).lerp(&ready(), if f.riposte > 0.0 { 0.0 } else { ease(f.len - 0.12, f.len, f.t) }),
        State::Hop => ready().lerp(&hop(), ease(0.0, 0.14, f.t) * (1.0 - ease(0.72, 0.98, q))),
        State::Hurt(b) => {
            let mut s = if b == Blow::High { hurt_high() } else { hurt_low() };
            s.pose.head.y += 0.35 * (f.t * 17.0).sin() * (-3.0 * f.t).exp();
            s.lerp(&ready(), ease(0.6, 0.98, f.t))
        }
        State::Gasp if f.slip => ready().lerp(&teetering(t), ease(0.0, 0.15, f.t)).lerp(&ready(), ease(f.len - 0.3, f.len, f.t)),
        State::Gasp => {
            let mut s = gasping();
            let puff = (f.t * 11.0).sin();
            s.pose.torso.x += 0.09 * puff;
            s.pose.squash = 0.96 + 0.035 * puff;
            s.lerp(&ready(), ease(f.len - 0.25, f.len, f.t))
        }
        State::Idle | State::Down => {
            let mut s = ready();
            // Bota en las rodillas; cuanto menos aliento, más se le cae la almohada.
            let (b, w) = ((t * 4.6).sin(), (t * 2.3).sin());
            s.pose.offset.y += 0.022 * b;
            s.pose.squash = 1.0 + 0.012 * b;
            s.pose.torso.z = 0.05 * w;
            s.grip += v(0.02 * w, 0.018 * b, 0.0);
            s.dir.x += 0.12 * w;
            let mut s = s.lerp(&gasping(), 0.6 * ease(40.0, 6.0, f.breath));
            if f.taken + 1 >= HITS {
                // Con los talones fuera de la cama, hace equilibrios.
                s.pose.body.x -= 0.07 + 0.05 * (t * 3.7).sin();
                s.pose.head.x += 0.08;
            }
            let shy = f.retreat();
            if shy > 0.0 {
                // Recula a pasitos, con la almohada por delante.
                let step = (t * 9.0).sin() * (shy * 6.0).min(1.0);
                s.pose.legs[0].x += 0.3 * step;
                s.pose.legs[1].x -= 0.3 * step;
                s.pose.body.x -= 0.12 * shy;
                s = s.lerp(&guard(), 0.5 * shy);
            }
            s.lerp(&guard(), ease(0.5, 0.72, f.riposte))
        }
    };
    if matches!(f.state, State::Hurt(_)) {
        out.pose.squash = 1.0 - 0.1 * (-9.0 * f.t).exp();
    }
    out
}

/// Lo que se adelanta quien pega, de 0 (en su sitio) a 1 (encima del otro), y la altura del brinco.
fn lunge(f: &Fighter) -> (f32, f32) {
    match f.state {
        State::Wind(_) => {
            let q = ((f.t / f.len - 0.62) / 0.38).clamp(0.0, 1.0);
            (q * q * (2.0 - q) - 0.1 * (PI * (f.t / f.len / 0.62).min(1.0)).sin(), 0.34 * (PI * q).sin())
        }
        State::Spent(_) if f.repelled => {
            let q = (f.t / 0.3).min(1.0);
            ((1.0 - q) * (1.0 - q), 0.2 * (PI * q).sin())
        }
        State::Spent(_) => {
            let q = ((f.t - 0.16) / 0.36).clamp(0.0, 1.0);
            (1.0 - q * q * (3.0 - 2.0 * q), 0.3 * (PI * q).sin())
        }
        State::Hop => (-0.12 * (PI * (f.t / f.len)).sin(), 0.0),
        _ => (0.0, 0.0),
    }
}

fn hop_height(f: &Fighter) -> f32 {
    if f.state != State::Hop {
        return 0.0;
    }
    let q = (f.t / f.len).clamp(0.0, 1.0);
    0.76 * (4.0 * q * (1.0 - q)).powf(0.8)
}

// ---------------------------------------------------------------- Dibujo: manos en la almohada

/// Las manos de quien lleva almohada: agarran su cuello allá donde esté.
#[derive(Component, Clone, Copy)]
struct Hands {
    pillow: Entity,
    /// La mano del lado de la cámara: 0 o 1.
    near: usize,
    grip: Vec3,
    turn: Quat,
    both: f32,
}

/// Giro del brazo y flexión del codo para que la palma llegue a `to` (desde el hombro, en medidas del
/// torso). El codo cae hacia fuera y atrás. Devuelve también dónde se queda la palma.
fn reach(to: Vec3, side: f32) -> (Quat, f32, Vec3) {
    const PALM: f32 = 0.245;
    let (a, b) = (UPPER_ARM, PALM);
    let far = to.length().clamp(0.14, a + b - 0.004);
    let dir = to.normalize_or(Vec3::Z);
    let bend = ((far * far - a * a - b * b) / (2.0 * a * b)).clamp(-1.0, 1.0).acos();
    let lift = (b * bend.sin()).atan2(a + b * bend.cos());
    let pole = Vec3::new(side * 0.4, -0.62, -0.66);
    let out = (pole - dir * pole.dot(dir)).normalize_or(Vec3::X * side);
    let down = dir * lift.cos() + out * lift.sin();
    let z = dir * lift.sin() - out * lift.cos();
    (Quat::from_mat3(&Mat3::from_cols(z.cross(down), -down, z)), bend, dir * far)
}

/// Después de la animación, lleva los brazos a la almohada. Si no alcanzan, la almohada va a la mano.
fn hold(avatars: Query<(&AvatarParts, &Hands)>, mut bones: Query<&mut Transform>) {
    for (p, h) in &avatars {
        let Ok(torso) = bones.get(p.joints[TORSO]).copied() else { continue };
        let mut fix = Vec3::ZERO;
        for i in 0..2 {
            let (near, side) = (i == h.near, if i == 0 { 1.0f32 } else { -1.0 });
            let on = if near { 1.0 } else { h.both };
            if on < 0.02 {
                continue;
            }
            let Ok(shoulder) = bones.get(p.joints[ARM + i]).map(|t| t.translation) else { continue };
            let palm = h.grip + h.turn * Vec3::new(side * 0.034, if near { 0.045 } else { -0.03 }, 0.0);
            let want = torso.rotation.inverse() * (palm - torso.translation) - shoulder;
            let (arm, bend, got) = reach(want, side);
            if near {
                fix = torso.rotation * (got - want);
            }
            let rest = Quat::from_rotation_z(side * ARM_REST);
            let half = Quat::IDENTITY.slerp(arm * rest.inverse(), 0.5) * rest;
            for (bone, q) in [(ARM, arm), (HALF_ARM, half), (ELBOW, Quat::from_rotation_x(-bend)), (HALF_ELBOW, Quat::from_rotation_x(-bend * 0.5))] {
                if let Ok(mut t) = bones.get_mut(p.joints[bone + i]) {
                    t.rotation = t.rotation.slerp(q, on);
                }
            }
        }
        if let Ok(mut t) = bones.get_mut(h.pillow) {
            (t.translation, t.rotation) = (h.grip + fix, h.turn);
        }
    }
}

/// Orientación de la almohada: +y va del puño a la punta y +x es su lado ancho.
fn facing(dir: Vec3, wide: Vec3) -> Quat {
    let y = dir.normalize_or(Vec3::Y);
    let x = (wide - y * wide.dot(y)).normalize_or(y.any_orthonormal_vector());
    Quat::from_mat3(&Mat3::from_cols(x, y, x.cross(y)))
}

/// Posturas de curvatura que se guardan hechas, de doblada hacia delante a doblada hacia atrás.
const BENDS: usize = 9;

/// Almohada en su funda, agarrada por el cuello fruncido. `bend` la dobla hacia su cara (+z).
fn pillow(c: Color, bend: f32) -> Geo {
    let (from, long) = (-0.13f32, 0.80f32);
    // Eje curvado: cada trozo gira un poco más que el anterior.
    let axis = |s: f32| {
        let a = |s: f32| bend * 1.25 * (s.max(0.0) / long).powf(1.2);
        let n = 10;
        let mut p = Vec3::Y * s.min(0.0);
        for k in 0..n {
            let m = a((k as f32 + 0.5) / n as f32 * s.max(0.0));
            p += Vec3::new(0.0, m.cos(), m.sin()) * s.max(0.0) / n as f32;
        }
        (p, a(s))
    };
    // Medio ancho y medio grueso: volante abierto, cuello prieto, panza y esquinas.
    let size = |s: f32| {
        let belly = ease(0.03, 0.34, s);
        let end = (1.0 - ((s - 0.58) / 0.22).clamp(0.0, 1.0).powi(5)).max(0.0);
        let frill = ease(-0.01, -0.13, s);
        let (neck, ears) = ((end * 6.0).min(1.0), 0.03 * ease(0.5, 0.74, s));
        ((0.042 + 0.10 * frill) * neck + (0.205 + ears) * belly * end.powf(0.28), (0.036 + 0.035 * frill) * neck + 0.115 * belly * (1.0 - ease(0.42, 0.80, s)).powf(0.6))
    };
    let skin = |a: f32, s: f32, grow: f32| {
        let ((p, turn), (w, h)) = (axis(s), size(s));
        // Sección de cojín: ni caja ni elipse. Los pliegues nacen del cuello.
        let (co, si) = (a.cos(), a.sin());
        let r = 1.0 + (0.13 * (1.0 - ease(0.05, 0.40, s)) * (a * 9.0).cos()) + 0.02 * (a * 3.0 + s * 9.0).sin() * ease(0.1, 0.3, s);
        let x = co.signum() * co.abs().powf(0.82) * w * r * grow;
        let z = si.signum() * si.abs().powf(0.9) * h * r * grow;
        p + Vec3::new(x, -z * turn.sin(), z * turn.cos())
    };
    let mut g = Geo::new();
    let pale = mix(c, Color::WHITE, 0.72);
    // Rayas a lo largo, de colchonería, con el volante crema.
    g.tex(Tex::Cloth).surface(60, 46, true, |u, v| skin(-u * TAU, from + (long - from) * v, 1.0), |_, _| c);
    // Los vértices van por filas de 60, del volante a la punta.
    let count = std::cell::Cell::new(0);
    g.paint(|_, _| {
        let k = count.replace(count.get() + 1);
        let s = from + (long - from) * (k / 60) as f32 / 46.0;
        if s < 0.045 { CREAM } else if s < 0.10 { darken(c, 0.1) } else if (k % 60 + 1) / 3 % 2 == 0 { c } else { pale }
    });
    // El cordón que frunce el cuello y el ribete del canto.
    let ring = |s: f32, grow: f32| (0..=22).map(|k| skin(-(k as f32) / 22.0 * TAU, s, grow)).collect::<Vec<_>>();
    g.tex(Tex::Cloth).tube(&ring(-0.075, 1.0), 0.010, darken(c, 0.12));
    let edge = |x: f32| (0..=18).map(|k| skin(if x > 0.0 { 0.0 } else { PI }, 0.16 + (long - 0.17) * k as f32 / 18.0, 1.0)).collect::<Vec<_>>();
    for x in [-1.0, 1.0] {
        g.tube(&edge(x), 0.011, darken(c, 0.12));
    }
    g
}

/// Todas las curvaturas de la almohada de un jugador.
fn pillows(kit: &mut Kit, player: usize) -> Vec<Handle<Mesh>> {
    (0..BENDS).map(|b| kit.cached_kind("almohada de duelo", (player % 8) * BENDS + b, || pillow(PLAYER_COLORS[player % 8], b as f32 / (BENDS - 1) as f32 * 2.0 - 1.0))).collect()
}

/// Pone una almohada en las manos de un avatar.
fn arm(kit: &mut Kit, avatar: Entity, player: usize, near: usize, s: &Stance) -> Entity {
    let mesh = pillows(kit, player)[BENDS / 2].clone();
    let m = kit.mats.toy.clone();
    let e = kit.commands.spawn((Mesh3d(mesh), MeshMaterial3d(m), Transform::from_translation(s.grip))).id();
    attach(kit, avatar, e, |p| p.joints[BODY]);
    kit.commands.entity(avatar).insert(Hands { pillow: e, near, grip: s.grip, turn: facing(s.dir, s.wide), both: s.both });
    e
}

// ---------------------------------------------------------------- Dibujo: plumas

/// Sale disparada, se frena con el aire y baja meciéndose hasta posarse.
#[derive(Component)]
struct Feather {
    velocity: Vec3,
    phase: f32,
    size: f32,
    t: f32,
    /// Segundos que se queda después de posarse.
    rest: f32,
    down: bool,
}

/// Lo que hay debajo de un punto: la cama o el suelo.
fn floor_at(p: Vec3) -> f32 {
    if (0.1..2.56).contains(&p.x.abs()) && (-1.7..1.5).contains(&p.z) && p.y > TOP - 0.2 { TOP + 0.05 } else { 0.05 }
}

fn feather_mesh(kit: &mut Kit) -> Handle<Mesh> {
    kit.cached("pluma", || {
        let mut g = Geo::new();
        // Lámina curvada con el raquis; dos caras, que se ve por los dos lados.
        let blade = |u: f32, v: f32, up: f32| {
            let w = 0.24 * (v * PI).sin().max(0.0).powf(0.6) * (1.0 - 0.35 * v) + 0.012;
            let x = (u - 0.5) * 2.0 * w;
            Vec3::new(x, 0.22 * (v - 0.5) * (v - 0.5) * 4.0 + 0.22 * x.abs() + up, v - 0.5)
        };
        let tone = |p: Vec3| mix(hex(0xf1e8ff), Color::WHITE, (p.x.abs() * 6.0).min(1.0));
        g.tex(Tex::Plain).surface(4, 9, false, |u, v| blade(u, 1.0 - v, 0.006), |p, _| tone(p));
        g.surface(4, 9, false, |u, v| blade(u, v, -0.006), |p, _| tone(p));
        g.tube_tapered(&(0..=6).map(|k| blade(0.5, 1.0 - 1.1 * k as f32 / 6.0, 0.012)).collect::<Vec<_>>(), |t| 0.022 * (1.0 - 0.7 * t), hex(0xe9d9b8));
        g
    })
}

fn feathers(kit: &mut Kit, at: Vec3, n: usize, power: f32, push: Vec3) {
    let (mesh, m) = (feather_mesh(kit), kit.mats.toy.clone());
    let r = || rand::random::<f32>() * 2.0 - 1.0;
    for _ in 0..n {
        let out = Vec3::new(r(), 0.45 + 0.8 * r(), r()).normalize_or(Vec3::Y) * power * (0.35 + 0.65 * rand::random::<f32>());
        let size = 0.2 + 0.15 * rand::random::<f32>();
        kit.commands.spawn((
            Mesh3d(mesh.clone()),
            MeshMaterial3d(m.clone()),
            Transform::from_translation(at + Vec3::new(r(), r(), r()) * 0.22).with_scale(Vec3::splat(size * 0.6)).with_rotation(Quat::from_euler(EulerRot::YXZ, r() * PI, r() * PI, 0.0)),
            Feather { velocity: out + push, phase: r() * PI, size, t: 0.0, rest: 5.0 + 6.0 * rand::random::<f32>(), down: false },
            NotShadowCaster,
            SceneRoot,
            DespawnOnExit(Screen::Minigame),
        ));
    }
}

fn flutter(mut commands: Commands, time: Res<Time>, room: Option<Res<Bedroom>>, mut q: Query<(Entity, &mut Feather, &mut Transform)>) {
    // En el golpe final, también las plumas van a cámara lenta.
    let dt = time.delta_secs().min(0.1) * room.map_or(1.0, |r| r.pace);
    for (e, mut f, mut t) in &mut q {
        f.t += dt;
        if f.down {
            f.rest -= dt;
            if f.rest <= 0.0 {
                commands.entity(e).despawn();
            } else {
                t.scale = Vec3::splat(f.size * f.rest.clamp(1e-3, 1.0));
            }
            continue;
        }
        let calm = 1.0 - (-3.4 * dt).exp();
        let rock = f.t * 2.6 + f.phase;
        let drift = Vec3::new(0.55 * rock.cos(), -0.62 - 0.22 * (rock * 2.0).sin(), 0.32 * (rock * 0.8).sin());
        let v = f.velocity;
        f.velocity += (drift - v) * calm;
        t.translation += f.velocity * dt;
        t.scale = Vec3::splat(f.size * (0.6 + f.t * 6.0).min(1.0));
        let lay = Quat::from_euler(EulerRot::YXZ, f.phase * 3.0 + f.t * 0.7, 0.45 * (rock * 0.8).cos(), -0.75 * rock.sin());
        t.rotation = t.rotation.slerp(lay, (5.0 * dt).min(1.0));
        let low = floor_at(t.translation);
        if t.translation.y < low {
            t.translation.y = low;
            t.rotation = Quat::from_rotation_y(f.phase * 3.0) * Quat::from_rotation_x(0.12 * f.phase.sin());
            f.down = true;
        }
    }
}

/// Estela del golpe: se abre y se apaga.
#[derive(Component)]
struct Swoosh(f32);

fn swooshes(mut commands: Commands, time: Res<Time>, mut q: Query<(Entity, &mut Swoosh, &mut Transform)>) {
    for (e, mut s, mut t) in &mut q {
        s.0 += time.delta_secs();
        let k = s.0 / 0.26;
        if k >= 1.0 {
            commands.entity(e).despawn();
        } else {
            t.scale = Vec3::new(1.0, 1.0, 1.0) * (0.85 + 0.25 * k) * if k > 0.6 { Vec3::new(1.0 - (k - 0.6) * 2.2, 1.0, 1.0) } else { Vec3::ONE };
        }
    }
}

/// Media luna translúcida: vertical en el golpe alto, a ras de cama en el bajo.
fn swoosh(kit: &mut Kit, avatar: Entity, b: Blow, near: f32) {
    let c = lighten(b.color(), 0.3);
    let mesh = kit.cached_kind("estela de almohada", b as usize, || {
        let mut g = Geo::new();
        for flip in [false, true] {
            g.surface(22, 5, false, |u, v| {
                let u = if flip { 1.0 - u } else { u };
                let (a, r) = (-0.15 + 1.75 * u, 0.62 + 0.52 * v);
                Vec3::new(0.0, a.cos() * r, a.sin() * r)
            }, |p, _| {
                let (a, r) = (p.z.atan2(p.y), p.yz().length());
                c.with_alpha(0.8 * ((a + 0.15) / 1.75).clamp(0.0, 1.0).powf(1.4) * (((r - 0.62) / 0.52) * PI).sin().max(0.0))
            });
        }
        g
    });
    let m = light_material(kit);
    let at = match b {
        Blow::High => Transform::from_xyz(near * 0.05, 1.0, 0.12),
        Blow::Low => Transform::from_xyz(0.0, 0.5, 0.1).with_rotation(Quat::from_rotation_z(-near * 1.45)),
    };
    let e = kit.commands.spawn((Mesh3d(mesh), MeshMaterial3d(m), at, Swoosh(0.0), NotShadowCaster)).id();
    kit.adopt(avatar, &[e]);
}

// ---------------------------------------------------------------- Decorado

const WALL: f32 = -4.6;
const HONEY: Color = hex(0xd9a066);
const PAPER: Color = hex(0x5b6cc4);

/// Armazón de la cama, con cajones, cabecero acolchado y bolas en los postes.
fn bedstead(c: Color) -> Geo {
    let mut g = Geo::new();
    let (wood, pale) = (hex(0xf7e8d2), lighten(c, 0.35));
    g.tex(Tex::Wood).rounded_box(Vec3::new(0.0, 0.45, -0.1), Vec3::new(1.33, 0.15, 1.66), 0.06, wood);
    for x in [-1.24f32, 1.24] {
        for z in [-1.68f32, 1.48] {
            g.capsule(Vec3::new(x, 0.06, z), Vec3::new(x, 0.5, z), 0.09, 0.1, darken(wood, 0.08));
        }
    }
    // Largueros del frente, con tiradores.
    for x in [-0.62f32, 0.62] {
        g.rounded_box(Vec3::new(x, 0.44, 1.57), Vec3::new(0.56, 0.115, 0.03), 0.03, pale);
        g.tex(Tex::Metal).ball(Vec3::new(x, 0.44, 1.62), 0.045, GOLD).tex(Tex::Wood);
    }
    // Cabecero: arco de madera con almohadillado en rombos.
    let arch = |k: usize, w: f32, h: f32| { let a = PI * k as f32 / 20.0; Vec2::new(a.cos() * w, h * a.sin().max(0.0).powf(0.6)) };
    let outline = |w: f32, h: f32, y: f32| {
        let mut o: Vec<Vec2> = (0..=20).map(|k| arch(k, w, h) + Vec2::Y * y).collect();
        o.extend([Vec2::new(-w, 0.3), Vec2::new(w, 0.3)]);
        o
    };
    g.tex(Tex::Wood).prism(&outline(1.4, 0.72, 1.32), 0.14, xyz(0.0, 0.0, -1.82), wood);
    g.tex(Tex::Velvet).surface(48, 30, false, |u, v| {
        let x = (u - 0.5) * 2.44;
        let top = 1.3 + 0.62 * (1.0 - (x / 1.24).powi(2)).max(0.0).powf(0.3);
        let y = 0.8 + (top - 0.8) * v;
        // Botones en tresbolillo.
        let (a, b) = ((x + y) * PI / 0.42, (x - y) * PI / 0.42);
        let edge = (4.0 * u * (1.0 - u) * 4.0 * v * (1.0 - v)).max(0.0).powf(0.22);
        Vec3::new(x, y, -1.745 + 0.11 * (a.sin() * b.sin()).abs().powf(0.45) * edge)
    }, |p, _| mix(darken(c, 0.25), lighten(c, 0.12), ((p.z + 1.745) / 0.1).clamp(0.0, 1.0)));
    for x in [-1.42f32, 1.42] {
        g.tex(Tex::Wood).capsule(Vec3::new(x, 0.1, -1.82), Vec3::new(x, 1.72, -1.82), 0.085, 0.075, wood);
        g.ball(Vec3::new(x, 1.86, -1.82), 0.13, c);
    }
    g
}

/// Colchón y colcha de retales mullidos, que cae por el frente y por los lados. El origen está en el
/// somier: así se hunde y rebota sin despegarse de la cama.
fn mattress(c: Color, seed: usize) -> Geo {
    let mut g = Geo::new();
    let y = TOP - 0.6;
    g.tex(Tex::Cloth).rounded_box(Vec3::new(0.0, y * 0.5 - 0.02, -0.1), Vec3::new(1.27, y * 0.5 - 0.02, 1.6), 0.11, CREAM);
    // Retales: cada uno de un tono, con su costura hundida.
    const PATCH: f32 = 0.42;
    let shades = [c, lighten(c, 0.45), CREAM, darken(c, 0.22), mix(c, hex(0xffe08a), 0.55)];
    let cloth = move |a: f32, b: f32| {
        let over = |d: f32, half: f32| { let e = d.abs() - half; if e > 0.0 { (d.signum() * (half + 0.07 * (1.0 - (-e * 14.0).exp())), e) } else { (d, 0.0) } };
        let ((x, dx), (z, dz)) = (over(a, 1.24), over(b, 1.54));
        let puff = 0.045 * ((a / PATCH * PI).sin() * (b / PATCH * PI).sin()).abs().powf(0.4);
        let fall = (dx + dz).max(0.0);
        let round = 0.05 * (1.0 - (-fall * 20.0).exp());
        let wave = 0.03 * (a * 9.0 + b * 7.0).sin() * (fall * 3.0).min(1.0);
        Vec3::new(x + if dx > 0.0 { a.signum() * (puff * 0.8 + wave) } else { 0.0 }, y - fall - round + if fall > 0.0 { 0.0 } else { puff }, z + if dz > 0.0 { puff * 0.8 + wave } else { 0.0 })
    };
    let (a0, a1, b0, b1) = (-1.50f32, 1.50f32, -0.98f32, 1.90f32);
    let (nu, nv) = (100, 96);
    g.tex(Tex::Cloth).surface(nu, nv, false, |u, v| cloth(a0 + (a1 - a0) * u, b1 + (b0 - b1) * v), |_, _| c);
    // Los vértices del colchón van antes que los de la colcha: se cuentan para saltárselos.
    let count = std::cell::Cell::new(0usize);
    g.paint(|_, _| {
        count.set(count.get() + 1);
        CREAM
    });
    let start = count.replace(0) - (nu + 1) * (nv + 1);
    g.paint(|_, _| {
        let k = count.replace(count.get() + 1);
        if k < start {
            return CREAM;
        }
        let (i, j) = ((k - start) % (nu + 1), (k - start) / (nu + 1));
        let (a, b) = (a0 + (a1 - a0) * i as f32 / nu as f32, b1 + (b0 - b1) * j as f32 / nv as f32);
        let (p, q) = ((a / PATCH).floor(), (b / PATCH).floor());
        let seam = ((a / PATCH * PI).sin() * (b / PATCH * PI).sin()).abs();
        let s = shades[((p * 2.0 + q * 3.0 + seed as f32 + 50.0) as usize) % shades.len()];
        mix(darken(s, 0.22), s, (seam * 5.0).min(1.0))
    });
    // Embozo de la sábana y dos almohadones contra el cabecero.
    g.tex(Tex::Cloth).surface(40, 6, false, |u, v| Vec3::new((u - 0.5) * 2.6, y + 0.055 + 0.03 * (v * PI).sin() + 0.012 * (u * 40.0).sin(), -0.86 - 0.32 * v), |_, _| Color::WHITE);
    for (x, turn, tone) in [(-0.62f32, 0.1f32, Color::WHITE), (0.62, -0.08, lighten(c, 0.6))] {
        g.rounded_box_q(Vec3::new(x, y + 0.24, -1.42), Quat::from_rotation_z(turn) * Quat::from_rotation_x(-0.95), Vec3::new(0.52, 0.32, 0.13), 0.12, tone);
    }
    g
}

/// Litera de invitados con su escalera. Las dos plazas tienen el larguero bajo, para sentarse al borde.
const LOFT: f32 = 2.72;
const NOOK: f32 = 0.74;

fn bunk(s: f32, c: Color) -> Geo {
    let mut g = Geo::new();
    let wood = HONEY;
    g.tex(Tex::Wood);
    for x in [-1.72f32, 1.72] {
        for z in [-0.78f32, 0.78] {
            g.rounded_box(Vec3::new(x, 1.9, z), Vec3::new(0.085, 1.9, 0.085), 0.03, wood);
            g.ball(Vec3::new(x, 3.87, z), 0.12, lighten(c, 0.2));
        }
        // Barrotes de los pies y del cabecero.
        for y in [0.95f32, 1.3, 3.1, 3.42] {
            g.capsule(Vec3::new(x, y, -0.78), Vec3::new(x, y, 0.78), 0.045, 0.045, lighten(wood, 0.12));
        }
    }
    for (y, quilt) in [(NOOK, c), (LOFT, lighten(c, 0.3))] {
        g.tex(Tex::Wood).rounded_box(Vec3::new(0.0, y - 0.27, 0.0), Vec3::new(1.72, 0.1, 0.84), 0.04, darken(wood, 0.08));
        g.tex(Tex::Cloth).rounded_box(Vec3::new(0.0, y - 0.1, 0.0), Vec3::new(1.62, 0.12, 0.76), 0.09, CREAM);
        // Manta a rayas que cuelga un poco por delante.
        g.surface(60, 24, false, |u, v| {
            let (x, b) = ((u - 0.5) * 2.6 - s * 0.2, 1.12 - 1.75 * v);
            let over = (b - 0.77).max(0.0);
            Vec3::new(x, y + 0.035 - over + 0.014 * (x * 6.0).sin() - 0.03 * (1.0 - (-over * 20.0).exp()), b.min(0.77) + 0.06 * (1.0 - (-over * 12.0).exp()) + 0.02 * (x * 8.0).sin() * (over * 4.0).min(1.0))
        }, move |p, _| if ((p.x + 20.0) / 0.22) as i32 % 3 == 0 { CREAM } else { quilt });
        g.rounded_box_q(Vec3::new(s * 1.22, y + 0.16, -0.1), Quat::from_rotation_z(s * 0.45), Vec3::new(0.3, 0.13, 0.5), 0.11, Color::WHITE);
    }
    // Quitamiedos solo en un extremo, y la escalera al otro.
    g.tex(Tex::Wood).capsule(Vec3::new(s * 1.72, 3.05, 0.8), Vec3::new(s * 1.12, 3.05, 0.8), 0.045, 0.045, lighten(wood, 0.12));
    g.capsule(Vec3::new(s * 1.12, 3.05, 0.8), Vec3::new(s * 1.12, 2.5, 0.8), 0.045, 0.045, lighten(wood, 0.12));
    for x in [-1.42f32, -0.98] {
        g.capsule(Vec3::new(s * x, 0.05, 1.12), Vec3::new(s * x, 3.05, 0.86), 0.05, 0.05, lighten(wood, 0.12));
    }
    for k in 0..6 {
        let y = 0.42 + 0.44 * k as f32;
        g.capsule(Vec3::new(s * -1.42, y, 1.1 - 0.036 * k as f32), Vec3::new(s * -0.98, y, 1.1 - 0.036 * k as f32), 0.04, 0.04, lighten(wood, 0.2));
    }
    // Guirnalda del piso de abajo: es la cabaña.
    string_lights(&mut g, Vec3::new(-1.62, 2.4, 0.74), Vec3::new(1.62, 2.4, 0.74), 0.16);
    // Cortina recogida, hecha con una sábana.
    g.append(&curtain(0.62, 1.72, mix(c, hex(0xfff3dc), 0.35)), xyz(s * 1.42, 0.74, 0.72).with_scale(Vec3::new(1.0, 1.0, 0.45)));
    g
}

/// Ventanal redondo con la noche detrás.
fn moonlit_window(g: &mut Geo) {
    let (c, r) = (Vec3::new(0.0, 4.05, WALL + 0.02), 1.5f32);
    g.tex(Tex::Lamp).surface(40, 14, true, |u, v| c + (Vec2::from_angle(-u * TAU + PI) * r * (1.0 - v)).extend(0.0), move |p, _| mix(hex(0x7d6ad8), hex(0x111a52), ((p.y - c.y + 1.1) / 2.0).clamp(0.0, 1.0)));
    // Luna llena, con sus mares, y estrellas.
    g.disc_z(c + Vec3::new(0.52, 0.5, 0.03), 0.44, hex(0xfff2c4));
    for (x, y, q) in [(0.42f32, 0.58f32, 0.09f32), (0.66, 0.42, 0.07), (0.55, 0.30, 0.05), (0.62, 0.68, 0.045)] {
        g.disc_z(c + Vec3::new(x, y, 0.036), q, hex(0xf0dca0));
    }
    for k in 0..17usize {
        let (a, d) = (dice(k + 31) * TAU, r * 0.92 * dice(k + 61).max(0.0).sqrt());
        let p = Vec2::from_angle(a) * d;
        if p.distance(Vec2::new(0.52, 0.5)) > 0.55 && p.y > -0.35 {
            g.append(&star(0.035 + 0.045 * dice(k), hex(0xfff6d0)), Transform::from_translation(c + p.extend(0.03)));
        }
    }
    // Tejados dormidos, con alguna luz.
    for (j, tone) in [hex(0x4b479c), hex(0x2f3079)].into_iter().enumerate() {
        for k in 0..7usize {
            let x = -1.2 + 0.4 * k as f32 + 0.16 * j as f32;
            let base = -(r * r - x * x).max(0.0).sqrt() + 0.02;
            let h = -0.52 - 0.22 * j as f32 + 0.24 * dice(k + 11 * j);
            if h < base + 0.1 || x.abs() > 1.2 {
                continue;
            }
            let o = [Vec2::new(x - 0.2, base), Vec2::new(x + 0.2, base), Vec2::new(x + 0.2, h), Vec2::new(x, h + 0.2), Vec2::new(x - 0.2, h)];
            g.tex(Tex::Lamp).prism(&o, 0.012, Transform::from_translation(c + Vec3::Z * (0.05 + 0.02 * j as f32)), tone);
            if dice(k + 7 * j + 3) > 0.35 {
                g.block(c + Vec3::new(x, h - 0.1, 0.06 + 0.02 * j as f32), Vec3::new(0.035, 0.045, 0.004), hex(0xffd37a));
            }
        }
    }
    g.tex(Tex::Wood).torus_oriented(c + Vec3::Z * 0.08, Quat::from_rotation_x(PI / 2.0), r, 0.12, hex(0xf7e8d2));
    g.capsule(c + Vec3::new(-r, 0.0, 0.1), c + Vec3::new(r, 0.0, 0.1), 0.045, 0.045, hex(0xf7e8d2));
    g.capsule(c + Vec3::new(0.0, -r, 0.1), c + Vec3::new(0.0, r, 0.1), 0.045, 0.045, hex(0xf7e8d2));
}

/// Gata hecha un ovillo.
fn cat() -> Geo {
    let mut g = Geo::new();
    let (c, pale) = (hex(0xf0a050), hex(0xfff0dc));
    g.tex(Tex::Hair).ellipsoid(Vec3::new(0.0, 0.17, 0.0), Vec3::new(0.36, 0.19, 0.27), c);
    g.ellipsoid(Vec3::new(0.27, 0.24, 0.14), Vec3::new(0.155, 0.14, 0.145), c);
    g.ellipsoid_res(Vec3::new(0.31, 0.2, 0.25), Vec3::new(0.07, 0.05, 0.05), pale, 12, 8);
    g.tube_tapered(&(0..=9).map(|k| { let a = 2.6 + 0.33 * k as f32; Vec3::new(0.37 * a.cos(), 0.08, 0.32 * a.sin().abs().max(0.2) + 0.06) }).collect::<Vec<_>>(), |t| 0.065 - 0.025 * t, darken(c, 0.12));
    for k in 0..4 {
        g.torus_oriented(Vec3::new(-0.2 + 0.11 * k as f32, 0.17, 0.0), Quat::from_rotation_z(PI / 2.0), 0.185 + 0.012 * (1.5 - (k as f32 - 1.5).abs()), 0.016, darken(c, 0.2));
    }
    for s in [-1.0f32, 1.0] {
        g.append(Geo::new().tex(Tex::Hair).cone(Vec3::ZERO, 0.05, 0.1, c), xyz(0.27 + s * 0.075, 0.355, 0.13).with_rotation(Quat::from_rotation_z(-s * 0.2)));
        g.tex(Tex::Plain).tube(&(0..=5).map(|k| { let q = k as f32 / 5.0 * 2.0 - 1.0; Vec3::new(0.27 + s * 0.06 + 0.03 * q, 0.255 - 0.014 * (1.0 - q * q), 0.283) }).collect::<Vec<_>>(), 0.007, COAL).tex(Tex::Hair);
    }
    g.tex(Tex::Plain).ball(Vec3::new(0.31, 0.225, 0.3), 0.015, hex(0xff8f9f));
    g
}

/// Cubo de palomitas a rayas, rebosante.
fn popcorn() -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Plain).surface(32, 4, true, |u, v| { let a = -u * TAU; Vec3::new(a.cos(), 0.0, a.sin()) * (0.17 + 0.07 * v) + Vec3::Y * 0.42 * v }, |p, _| if ((p.z.atan2(p.x) + PI) / TAU * 16.0) as i32 % 2 == 0 { hex(0xf0434c) } else { Color::WHITE });
    for k in 0..34usize {
        let (a, r) = (k as f32 * 2.4, 0.21 * (k as f32 / 34.0).sqrt());
        g.tex(Tex::Snow).ellipsoid_res(Vec3::new(a.cos() * r, 0.43 + 0.1 * (1.0 - r / 0.21) + 0.03 * dice(k), a.sin() * r), Vec3::splat(0.045 + 0.012 * dice(k + 4)), mix(hex(0xfff1c4), Color::WHITE, dice(k)), 7, 5);
    }
    g
}

fn slipper(c: Color) -> Geo {
    let mut g = Geo::new();
    // Zapatilla de conejito.
    g.tex(Tex::Hair).ellipsoid(Vec3::new(0.0, 0.05, 0.0), Vec3::new(0.11, 0.05, 0.2), darken(c, 0.1)).ellipsoid(Vec3::new(0.0, 0.1, 0.07), Vec3::new(0.12, 0.09, 0.14), c);
    for s in [-1.0f32, 1.0] {
        g.capsule(Vec3::new(s * 0.05, 0.16, 0.04), Vec3::new(s * 0.09, 0.2, -0.13), 0.03, 0.024, c);
        g.tex(Tex::Plain).ball(Vec3::new(s * 0.045, 0.14, 0.185), 0.014, COAL).tex(Tex::Hair);
    }
    g.ball(Vec3::new(0.0, 0.11, 0.215), 0.022, hex(0xff7f9f));
    g
}

/// Saco de dormir estirado hacia +z, con su almohada.
fn sleeping_bag(c: Color) -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Cloth).surface(28, 34, false, |u, v| {
        let a = PI * u;
        let end = (4.0 * v * (1.0 - v)).clamp(0.0, 1.0).powf(0.25);
        let r = 1.0 + 0.09 * (v * 11.0 * PI).sin().abs();
        Vec3::new(-a.cos() * 0.42 * end * r, a.sin() * 0.17 * end * r, 1.9 * (0.5 - v))
    }, move |p, _| if ((p.z + 3.0) / 0.35) as i32 % 2 == 0 { c } else { lighten(c, 0.4) });
    g.rounded_box(Vec3::new(0.0, 0.1, -1.1), Vec3::new(0.32, 0.1, 0.2), 0.09, Color::WHITE);
    g
}

/// Cojines del montón: sitio, giro, color y tamaño.
fn heap(s: f32) -> Vec<(Transform, Color, usize)> {
    (0..19usize)
        .map(|k| {
            // Tres pisos, cada vez más estrechos.
            let (row, i, n, r) = if k < 10 { (0, k, 10, 0.88) } else if k < 16 { (1, k - 10, 6, 0.5) } else { (2, k - 16, 3, 0.2) };
            let a = (i as f32 + 0.3 * dice(k + 5)) / n as f32 * TAU;
            let r = r * (0.75 + 0.4 * dice(k + 15));
            let at = Vec3::new(s * PILE.x + a.cos() * r * 1.05, 0.13 + 0.2 * row as f32 + 0.05 * dice(k + 25), PILE.z + a.sin() * r * 0.85);
            let q = Quat::from_euler(EulerRot::YXZ, dice(k + 35) * TAU, 0.35 * (dice(k + 45) - 0.5), 0.35 * (dice(k + 55) - 0.5));
            (Transform::from_translation(at).with_rotation(q).with_scale(Vec3::splat(0.85 + 0.35 * dice(k + 65))), PLAYER_COLORS[(k * 3 + usize::from(s > 0.0)) % 8], k % 3)
        })
        .collect()
}

fn cushion(c: Color, kind: usize) -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Cloth);
    match kind {
        // Cuadrado, con su botón.
        0 => { g.rounded_box(Vec3::ZERO, Vec3::new(0.36, 0.14, 0.36), 0.13, c).ball(Vec3::Y * 0.135, 0.035, lighten(c, 0.5)); }
        // Redondo, a gajos.
        1 => { g.surface(40, 12, true, |u, v| { let d = sphere_dir(u, v); Vec3::new(d.x * 0.38, d.y * 0.16, d.z * 0.38) * (1.0 + 0.05 * (u * 8.0 * TAU).cos()) }, |_, _| c).ball(Vec3::Y * 0.16, 0.04, CREAM); }
        // Rulo.
        _ => {
            g.capsule(Vec3::X * -0.3, Vec3::X * 0.3, 0.15, 0.15, lighten(c, 0.25));
            for x in [-0.2f32, 0.0, 0.2] {
                g.torus_oriented(Vec3::X * x, Quat::from_rotation_z(PI / 2.0), 0.15, 0.018, c);
            }
        }
    }
    g
}

/// Lo quieto de la habitación, en una sola malla.
fn room() -> Geo {
    let mut g = Geo::new();
    ground(&mut g, Tex::Parquet, 0.0, 26.0, hex(0xb98058));
    // Papel de rombos con estrellitas, friso de madera y rodapié.
    wall(&mut g, Tex::Cloth, PAPER, 0.0, 0.0, WALL, 34.0, 9.0);
    for r in 0..7usize {
        for k in 0..30usize {
            let p = Vec3::new(-15.0 + k as f32 * 1.04 + if r % 2 == 0 { 0.52 } else { 0.0 }, 2.0 + 0.78 * r as f32, WALL + 0.012);
            if p.xy().distance(Vec2::new(0.0, 4.05)) > 1.8 {
                let c = [lighten(PAPER, 0.22), hex(0xffd98a), lighten(PAPER, 0.35)][(k + r) % 3];
                g.tex(Tex::Plain).prism(&star_outline(5, 0.09, 0.04), 0.012, Transform::from_translation(p).with_rotation(Quat::from_rotation_z(dice(k + r * 40) * 2.0)), c);
            }
        }
    }
    g.tex(Tex::Wood);
    for k in 0..64usize {
        let x = -14.6 + 0.46 * k as f32;
        g.rounded_box(Vec3::new(x, 0.78, WALL + 0.03), Vec3::new(0.215, 0.74, 0.03), 0.02, mix(HONEY, lighten(HONEY, 0.2), dice(k)));
    }
    g.rounded_box(Vec3::new(0.0, 1.57, WALL + 0.07), Vec3::new(16.0, 0.06, 0.1), 0.03, lighten(HONEY, 0.3));
    g.rounded_box(Vec3::new(0.0, 0.1, WALL + 0.08), Vec3::new(16.0, 0.1, 0.05), 0.03, lighten(HONEY, 0.3));
    // Buhardilla: faldones de tablas y vigas.
    for s in [-1.0f32, 1.0] {
        for k in 0..8usize {
            let q = k as f32 / 8.0;
            let at = Vec3::new(s * (8.6 - 3.5 * q), 4.5 + 3.2 * q, -1.0);
            g.tex(Tex::Wood).block_q(at, Quat::from_rotation_z(s * -0.74), Vec3::new(0.31, 0.03, 4.0), mix(HONEY, hex(0xf1cfa0), dice(k + 70)));
        }
        for z in [-4.3f32, -1.4] {
            g.rounded_box_q(Vec3::new(s * 6.8, 6.1, z), Quat::from_rotation_z(s * -0.74), Vec3::new(2.6, 0.12, 0.13), 0.04, darken(HONEY, 0.28));
        }
    }
    g.rounded_box(Vec3::new(0.0, 6.35, -4.3), Vec3::new(6.0, 0.13, 0.14), 0.04, darken(HONEY, 0.28));
    moonlit_window(&mut g);
    // Guirnalda de bombillas y banderines, de litera a litera.
    string_lights(&mut g, Vec3::new(-6.4, 5.7, WALL + 0.35), Vec3::new(0.0, 6.1, WALL + 0.35), 0.5);
    string_lights(&mut g, Vec3::new(0.0, 6.1, WALL + 0.35), Vec3::new(6.4, 5.7, WALL + 0.35), 0.5);
    for s in [-1.0f32, 1.0] {
        bunting(&mut g, Vec3::new(s * 1.7, 4.9, WALL + 0.2), Vec3::new(s * 4.4, 5.2, WALL + 0.2), 0.35);
        // Baldas con cuentos y peluches, y un par de dibujos clavados con chinchetas.
        let x = s * 2.45;
        g.tex(Tex::Wood).rounded_box(Vec3::new(x, 2.98, WALL + 0.27), Vec3::new(0.82, 0.045, 0.24), 0.02, hex(0xf7e8d2));
        for k in 0..6usize {
            let h = 0.3 + 0.16 * dice(k + 20 + usize::from(s > 0.0) * 9);
            g.tex(Tex::Cloth).block(Vec3::new(x - s * 0.7 + s * 0.13 * k as f32, 3.03 + h / 2.0, WALL + 0.26), Vec3::new(0.052, h / 2.0, 0.16), PLAYER_COLORS[(k * 3 + 1) % 8]);
        }
        g.append(&if s < 0.0 { penguin(CORAL) } else { teddy(hex(0xe2b077)) }, put(x + s * 0.48, 3.02, WALL + 0.3, -s * 0.35, 0.58));
        for (k, (dx, y, turn)) in [(-0.42f32, 2.35f32, 0.06f32), (0.36, 2.28, -0.08)].into_iter().enumerate() {
            let q = xyz(x + dx, y, WALL + 0.03).with_rotation(Quat::from_rotation_z(turn));
            g.tex(Tex::Plain).prism(&[Vec2::new(-0.29, -0.36), Vec2::new(0.29, -0.36), Vec2::new(0.29, 0.36), Vec2::new(-0.29, 0.36)], 0.015, q, CREAM);
            let art = [hex(0xffc33a), hex(0xff7f9f), hex(0x57c78a), hex(0x4fa8ff)][k * 2 + usize::from(s > 0.0)];
            g.disc_z(q.transform_point(v(0.0, 0.04, 0.012)), 0.17, art).disc_z(q.transform_point(v(-0.06, 0.09, 0.018)), 0.026, COAL).disc_z(q.transform_point(v(0.06, 0.09, 0.018)), 0.026, COAL);
            g.ball(q.transform_point(v(0.0, 0.31, 0.02)), 0.025, CORAL);
        }
    }
    // Mesilla entre las camas: lámpara, despertador y galletas.
    g.tex(Tex::Wood).rounded_box(Vec3::new(0.0, 0.62, -2.75), Vec3::new(0.52, 0.62, 0.4), 0.05, hex(0xf7e8d2));
    for y in [0.42f32, 0.86] {
        g.rounded_box(Vec3::new(0.0, y, -2.34), Vec3::new(0.42, 0.17, 0.02), 0.02, lighten(HONEY, 0.25)).tex(Tex::Metal).ball(Vec3::new(0.0, y, -2.29), 0.04, GOLD).tex(Tex::Wood);
    }
    g.tex(Tex::Concrete).lathe(Vec3::new(-0.08, 1.24, -2.8), &[(0.0, 0.0), (0.18, 0.0), (0.22, 0.12), (0.07, 0.36), (0.045, 0.52)], 26, hex(0x38b0a4));
    g.tex(Tex::Lamp).lathe(Vec3::new(-0.08, 1.7, -2.8), &[(0.42, 0.0), (0.25, 0.44), (0.0, 0.44)], 30, hex(0xffcb80));
    g.append(&crate::props::clock(), put(0.33, 1.42, -2.55, -0.15, 0.16));
    // Alfombra peluda, con anillos.
    let mut d = Geo::new();
    for (r, y, c) in [(1.0f32, 0.0f32, hex(0xf4a7b9)), (0.86, 0.006, CREAM), (0.72, 0.012, hex(0x7fd0c8)), (0.5, 0.018, CREAM), (0.36, 0.024, hex(0xf4a7b9))] {
        d.tex(Tex::Hair).disc(Vec3::Y * y, r, c);
    }
    g.append(&d, xyz(0.0, 0.012, 2.7).with_scale(Vec3::new(3.2, 1.0, 1.45)));
    // Restos de la fiesta: sacos, palomitas, zapatillas, pizza, linterna y tebeos.
    g.append(&sleeping_bag(hex(0x5aa7f0)), put(-2.55, 0.0, 3.35, 1.35, 1.0));
    g.append(&sleeping_bag(hex(0xff9b57)), put(2.5, 0.0, 3.5, -1.2, 1.0));
    g.append(&popcorn(), put(-0.95, 0.04, 2.5, 0.3, 1.1));
    for (x, z, yaw, c) in [(0.55, 2.35, 2.7, hex(0xffc4d6)), (0.85, 2.5, 3.5, hex(0xffc4d6)), (-3.25, 2.35, 0.6, hex(0xbfe3ff)), (-3.0, 2.2, 1.2, hex(0xbfe3ff))] {
        g.append(&slipper(c), put(x, 0.03, z, yaw, 1.0));
    }
    let q = put(0.05, 0.05, 3.15, 0.35, 1.0);
    g.tex(Tex::Plain).rounded_box_q(q.translation, q.rotation, Vec3::new(0.42, 0.035, 0.42), 0.03, hex(0xe9cfa6));
    let mut z = Geo::new();
    z.tex(Tex::Plain).cylinder(Vec3::ZERO, 0.36, 0.03, 0.01, hex(0xe0a050)).cylinder(Vec3::Y * 0.02, 0.32, 0.02, 0.006, hex(0xffd36a));
    for k in 0..7usize {
        z.cylinder(Vec3::new(0.21 * (k as f32 * 2.1).cos(), 0.035, 0.21 * (k as f32 * 2.1).sin()), 0.05, 0.014, 0.004, hex(0xe0503c));
    }
    g.append(&z, Transform::from_translation(q.translation + Vec3::Y * 0.03).with_rotation(q.rotation));
    for (k, (x, z, yaw)) in [(1.35f32, 3.0f32, 0.5f32), (-1.6, 2.75, -0.4), (1.55, 3.2, 0.9)].into_iter().enumerate() {
        g.tex(Tex::Cloth).rounded_box_q(Vec3::new(x, 0.045 + 0.02 * (k / 2) as f32, z), Quat::from_rotation_y(yaw), Vec3::new(0.17, 0.02, 0.23), 0.015, PLAYER_COLORS[(k * 2 + 3) % 8]);
        g.block_q(Vec3::new(x, 0.068 + 0.02 * (k / 2) as f32, z), Quat::from_rotation_y(yaw), Vec3::new(0.12, 0.003, 0.06), CREAM);
    }
    g
}

/// Sitios del público: el borde de las literas, arriba y abajo.
fn seat(k: usize) -> Transform {
    let s = if k.is_multiple_of(2) { -1.0f32 } else { 1.0 };
    let (dx, y) = [(-0.42, LOFT), (0.35, NOOK), (0.62, LOFT)][k / 2 % 3];
    // La cadera queda sobre la manta; las piernas cuelgan.
    put(s * (BUNK.x + dx), y + 0.1 - HIP * 1.12, BUNK.z + 0.62, -s * 0.42, 1.12)
}

const BUNK: Vec3 = Vec3::new(5.1, 0.0, -3.4);

fn plush(k: usize) -> Geo {
    if k % 3 == 1 { penguin(PLAYER_COLORS[k % 8]) } else { teddy([hex(0xc98a52), hex(0xf0d3b0), hex(0x9aa7e0)][k % 3]) }
}

/// Decorado entero. `crowd` son los sitios de la grada con dueño; en los demás, peluches. Devuelve
/// también los colchones y los cojines de cada montón.
fn scenery(kit: &mut Kit, tint: [Color; 2], crowd: usize) -> (Vec<Entity>, [Entity; 2], [Vec<Entity>; 2]) {
    let look = crate::geo::tint(&tint).wrapping_mul(7).wrapping_add(crowd);
    let mut kids = vec![kit.scenery("dormitorio de almohadas", look, || {
        let mut g = room();
        for (k, s) in [-1.0f32, 1.0].into_iter().enumerate() {
            g.append(&bedstead(tint[k]), xyz(s * BED, 0.0, 0.0).with_scale(Vec3::new(WIDE, 1.0, 1.0)));
            g.append(&bunk(s, [hex(0x43b59b), hex(0xf0835f)][k]), Transform::from_translation(Vec3::new(s * BUNK.x, 0.0, BUNK.z)));
        }
        for k in crowd..6 {
            let at = seat(k);
            let y = at.translation.y - 0.1 + HIP * 1.12;
            g.append(&plush(k), Transform { translation: Vec3::new(at.translation.x, y, BUNK.z + 0.35), rotation: at.rotation, scale: Vec3::splat(1.25) });
        }
        g
    })];
    let beds = [0, 1].map(|k| {
        let e = kit.toy(mattress(tint[k], k * 2), xyz([-BED, BED][k], 0.6, 0.0).with_scale(Vec3::new(WIDE, 1.0, 1.0)));
        kids.push(e);
        e
    });
    let piles = [-1.0f32, 1.0].map(|s| {
        heap(s)
            .into_iter()
            .map(|(at, c, kind)| {
                let [r, g, b, _] = c.to_srgba().to_u8_array().map(usize::from);
                let mesh = kit.cached_kind("cojín", (r << 16 | g << 8 | b) * 3 + kind, || cushion(c, kind));
                let m = kit.mats.toy.clone();
                let e = kit.commands.spawn((Mesh3d(mesh), MeshMaterial3d(m), at)).id();
                kids.push(e);
                e
            })
            .collect::<Vec<_>>()
    });
    // El monstruo de debajo de la cama: solo se le ven los ojos, y parpadean.
    let mut m = Geo::new();
    for x in [-0.11f32, 0.11] {
        m.tex(Tex::Lamp).ellipsoid_res(Vec3::new(x, 0.0, 0.0), Vec3::new(0.075, 0.09, 0.03), hex(0xffe95a), 16, 10);
        m.tex(Tex::Plain).ellipsoid_res(Vec3::new(x + 0.015, -0.005, 0.025), Vec3::new(0.028, 0.045, 0.015), COAL, 12, 8);
    }
    let e = kit.toy(m, xyz(-1.75, 0.17, 1.2));
    kit.commands.entity(e).insert((Blinker, NotShadowCaster));
    kids.push(e);
    let e = kit.toy(cat(), put(1.0, 0.04, 2.75, 0.2, 1.05));
    kit.commands.entity(e).insert(Purr);
    kids.push(e);
    // Lunas y estrellas de papel que cuelgan del techo.
    for k in 0..7usize {
        let at = Vec3::new(-4.0 + 1.35 * k as f32, 6.3, -2.6 + 1.2 * dice(k + 3));
        let l = 0.75 + 0.7 * dice(k + 13);
        let mut h = Geo::new();
        h.tex(Tex::Plain).capsule(Vec3::ZERO, Vec3::NEG_Y * l, 0.008, 0.008, CREAM);
        let c = [hex(0xffd66b), hex(0xffa9c6), hex(0xa9e4ff)][k % 3];
        h.append(&if k == 1 { moon(hex(0xfff0b0)) } else { star(0.2, c) }, Transform::from_translation(Vec3::NEG_Y * (l + 0.2)).with_scale(Vec3::splat(if k == 1 { 0.3 } else { 1.0 })));
        let e = kit.toy(h, Transform::from_translation(at));
        kit.commands.entity(e).insert((Sway { base: Quat::IDENTITY, axis: Vec3::new(0.3, 1.0, 0.2).normalize(), amp: 0.5, speed: 0.6 + 0.4 * dice(k), phase: k as f32 }, NotShadowCaster));
        kids.push(e);
    }
    // Un rayo de luna entra por el ventanal; motas en el aire.
    let light = light_material(kit);
    let e = kit.geo(beam(hex(0x3c3f78), 7.0, 2.0), &light, Transform::from_xyz(0.2, 4.6, WALL + 0.2).with_rotation(Quat::from_rotation_x(-0.8)));
    kit.commands.entity(e).insert(NotShadowCaster);
    kids.push(e);
    kids.extend(flurry(kit, 30, hex(0xffe9c4), Vec3::new(6.0, 5.0, 3.0), 0.1, 0.016));
    kids.push(lamp(kit, Vec3::new(-0.08, 2.0, -2.2), hex(0xffb765), 420_000.0, 9.0));
    for s in [-1.0f32, 1.0] {
        kids.push(lamp(kit, Vec3::new(s * BUNK.x, 2.0, BUNK.z + 1.5), hex(0xffc27a), 260_000.0, 6.5));
    }
    kids.push(lamp(kit, Vec3::new(0.0, 5.2, 4.6), hex(0xffdfba), 900_000.0, 15.0));
    (kids, beds, piles)
}

/// Centro de cada cama y lo que se estrecha el modelo: el borde de fuera queda a 2,55.
const BED: f32 = 1.32;
const WIDE: f32 = 0.92;

/// Ojos que parpadean a oscuras.
#[derive(Component)]
struct Blinker;
/// Respira dormida.
#[derive(Component)]
struct Purr;

fn small_life(time: Res<Time>, mut eyes: Query<&mut Transform, With<Blinker>>, mut cats: Query<&mut Transform, (With<Purr>, Without<Blinker>)>) {
    let t = time.elapsed_secs();
    for mut e in &mut eyes {
        let shut = t.rem_euclid(3.1) < 0.14;
        // De vez en cuando se esconde.
        let away = ease(0.0, 0.3, (t * 0.35).sin() - 0.6);
        e.scale = Vec3::new(1.0, if shut { 0.08 } else { 1.0 - away }.max(0.05), 1.0);
        e.translation.x = -1.75 + 0.25 * (t * 0.5).sin();
    }
    for mut c in &mut cats {
        let b = (t * 2.1).sin();
        c.scale = Vec3::new(1.05 + 0.008 * b, 1.05 + 0.035 * b, 1.05 + 0.012 * b);
    }
}

// ---------------------------------------------------------------- Partida

struct Side {
    avatar: Entity,
    pillow: Entity,
    meshes: Vec<Handle<Mesh>>,
    now: Stance,
    /// Hacia dónde iba la almohada: va siempre un poco retrasada, y por eso se dobla.
    lag: Vec3,
    /// Distancia al centro, que crece con cada golpe encajado.
    home: f32,
    /// Hundimiento del colchón y su velocidad.
    sag: f32,
    bounce: f32,
    swung: bool,
    grounded: bool,
    /// Hasta dónde se acerca al pegar, y si las dos almohadas van a encontrarse.
    reach: f32,
    meet: bool,
    /// Su cartel: solo uno a la vez.
    tell: Option<Entity>,
}

/// Pone el cartel de un duelista y quita el que tuviera.
fn note(kit: &mut Kit, side: &mut Side, at: Vec3, word: &str, size: f32, color: Color, seconds: f32) {
    hush(kit, side);
    let e = crate::ui::world::tag(&mut kit.commands, crate::ui::world::WorldLabel::point(at), word, size, color, Color::WHITE);
    kit.commands.entity(e).insert((Ttl(seconds), SceneRoot, DespawnOnExit(Screen::Minigame)));
    side.tell = Some(e);
}

fn hush(kit: &mut Kit, side: &mut Side) {
    if let Some(mut old) = side.tell.take().and_then(|e| kit.commands.get_entity(e).ok()) {
        old.try_despawn();
    }
}

/// Letrero grande sobre las colchas: a los duelistas no les tapa la cara.
fn banner(kit: &mut Kit, text: &str, seconds: f32) {
    let e = canvas(&mut kit.commands, 20, |p| {
        p.spawn((centered(at(0.0, 508.0, 1280.0, 110.0)), Spring::from(0.35))).with_children(|p| stroked(p, text, Stroke::hero(66.0, GOLD)));
    });
    kit.commands.entity(e).insert((Ttl(seconds), SceneRoot, DespawnOnExit(Screen::Minigame)));
}

struct End {
    winner: Option<usize>,
    /// Se cae de la cama; si no, es que se ha acabado el tiempo y se queda frito.
    fell: bool,
    /// Segundos de verdad y segundos de escena, que al principio van más despacio.
    age: f32,
    clock: f32,
    landed: bool,
    snores: u32,
}

#[derive(Resource)]
struct Bedroom {
    pair: [usize; 2],
    duel: Duel,
    brains: [Brain; 2],
    sides: [Side; 2],
    beds: [Entity; 2],
    piles: [Vec<Entity>; 2],
    /// Velocidad de la escena: 1, menos en el golpe final.
    pace: f32,
    freeze: f32,
    /// La grada: cuánta emoción y cuánto susto quedan.
    joy: f32,
    fright: f32,
    end: Option<End>,
    drawn: bool,
}

const EYE: Vec3 = Vec3::new(0.0, 3.3, 10.4);
const GAZE: Vec3 = Vec3::new(0.0, 2.12, -0.2);

pub fn plugin(app: &mut App) {
    install(app, MinigameId::PillowDuel, setup, play);
    app.add_systems(PostUpdate, hold.after(animate_avatars).before(TransformSystems::Propagate))
        .add_systems(Update, (flutter, swooshes, small_life, gauges).after(MinigameSet::Play).run_if(in_state(Screen::Minigame).and(is(MinigameId::PillowDuel))));
}

/// De cara al rival, con el cuerpo algo abierto hacia la tele.
fn yaw(k: usize) -> f32 {
    [1.22, -1.22][k]
}

fn view_of(k: usize, s: Stance) -> Stance {
    if k == 0 { s.mirrored() } else { s }
}

fn setup(mut kit: Kit, session: Res<Session>, run: Res<Run>, mut rig: ResMut<CameraRig>) {
    let root = scene_root(&mut kit);
    let pair = run.duelists();
    let (mut kids, beds, piles) = scenery(&mut kit, pair.map(|i| PLAYER_COLORS[i % 8]), session.len() - 2);
    let sides = [0, 1].map(|k| {
        let i = pair[k];
        let e = player(&mut kit, &session, i, put([-POST, POST][k], TOP, 0.0, yaw(k), SIZE), Anim::Idle);
        name_over(&mut kit, e, i, &session, 2.75);
        kids.push(e);
        let now = view_of(k, ready());
        let pillow = arm(&mut kit, e, i, 1 - k, &now);
        Side { avatar: e, pillow, meshes: pillows(&mut kit, i), now, lag: now.dir, home: POST, sag: 0.0, bounce: 0.0, swung: false, grounded: true, reach: REACH, meet: false, tell: None }
    });
    for (k, i) in (0..session.len()).filter(|i| !pair.contains(i)).enumerate() {
        let e = player(&mut kit, &session, i, seat(k), Anim::Sit);
        name_over(&mut kit, e, i, &session, 2.2);
        kids.push(e);
    }
    kit.adopt(root, &kids);
    // Sin público, más cerca; con grada, que quepan todas las literas.
    rig.cut_to(EYE, GAZE, if session.len() == 2 { 0.5 } else { 0.565 });
    // De la luna del ventanal a la grada, y de ahí a ras de colcha hasta los dos.
    let path = vec![(Vec3::new(1.2, 4.9, 1.4), Vec3::new(0.1, 4.1, WALL), 0.72), (Vec3::new(-3.6, 2.5, 4.9), Vec3::new(2.4, 1.9, -1.6), 0.66)];
    opening(&mut kit, &rig, path, 0.018);
    let mut brains = [Brain::default(), Brain::default()];
    brains.iter_mut().for_each(|b| b.wait = 0.5 + 0.9 * rand::random::<f32>());
    let duel = Duel { first: rand::random_range(0..2), ..Duel::new() };
    kit.commands.insert_resource(Bedroom { pair, duel, brains, sides, beds, piles, pace: 1.0, freeze: 0.0, joy: 0.0, fright: 0.0, end: None, drawn: false });
}

/// Alguien de la grada, sentado al borde de la litera.
fn seated(t: f32, joy: f32, fright: f32) -> Pose {
    let s = |f: f32| (t * f).sin();
    let up = |a: f32| v(0.12, 2.35 + 0.3 * (t * 11.0 + a).sin(), 0.5 + 0.25 * (t * 11.0 + a).cos());
    let calm = Pose {
        legs: [v(1.42, 0.13, 1.25 + 0.3 * s(2.6)), v(1.42, 0.13, 1.25 - 0.3 * s(2.6))],
        arms: [v(0.5, 0.2, 0.55); 2],
        torso: v(0.06, 0.1 * s(0.6), 0.04 * s(1.1)),
        head: v(0.05, 0.2 * s(0.8), 0.06 * s(1.1)),
        ..Pose::default()
    };
    let cheer = Pose { offset: Vec3::Y * 0.07 * s(11.0).abs(), arms: [up(0.0), up(1.4)], torso: v(-0.08, 0.0, 0.1 * s(5.5)), head: v(-0.12, 0.0, 0.1 * s(5.5)), ..calm };
    let scared = Pose { arms: [v(0.6, 2.3, 1.75); 2], torso: v(0.3, 0.0, 0.0), head: v(-0.05, 0.1 * s(20.0), 0.0), legs: [v(1.6, 0.1, 1.7); 2], ..calm };
    calm.lerp(&cheer, joy.clamp(0.0, 1.0)).lerp(&scared, fright.clamp(0.0, 1.0))
}

/// Barra de aliento, y una marca por cada golpe que aún aguanta.
#[derive(Component)]
struct Gauge(usize);
#[derive(Component)]
struct Pip(usize, u32);

fn hud(kit: &mut Kit, session: &Session, pair: [usize; 2]) {
    let e = canvas(&mut kit.commands, 8, |p| {
        for (k, i) in pair.into_iter().enumerate() {
            p.spawn((Node { border: UiRect::all(px(RIM)), border_radius: BorderRadius::all(px(18.0)), ..at([172.0, 768.0][k], 12.0, 340.0, 62.0) }, dark_glass(0.78))).with_children(|p| {
                p.spawn(Node { align_items: AlignItems::Center, ..at(14.0, 2.0, 200.0, 30.0) }).with_children(|p| {
                    let name = session.name(i);
                    label(p, name, (340.0 / name.chars().count().max(6) as f32).min(22.0), mix(PLAYER_COLORS[i % 8], Color::WHITE, 0.55));
                });
                for j in 0..HITS {
                    p.spawn((
                        Node { border: UiRect::all(px(2.0)), border_radius: BorderRadius::all(px(7.0)), ..at(226.0 + 34.0 * j as f32, 7.0, 28.0, 20.0) },
                        BackgroundColor(PLAYER_COLORS[i % 8]),
                        BorderColor::all(alpha(Color::WHITE, 0.85)),
                        Pip(k, j),
                    ));
                }
                p.spawn(Node { align_items: AlignItems::Center, ..at(14.0, 32.0, 80.0, 22.0) }).with_children(|p| label(p, "Aliento", 17.0, hex(0xd7dcf5)));
                p.spawn((Node { border_radius: BorderRadius::MAX, overflow: Overflow::clip(), ..at(84.0, 35.0, 238.0, 16.0) }, BackgroundColor(alpha(Color::BLACK, 0.45)))).with_children(|p| {
                    p.spawn((Node { border_radius: BorderRadius::MAX, height: percent(100.0), width: percent(100.0), ..default() }, BackgroundColor(MINT), Gauge(k)));
                });
            });
        }
    });
    kit.commands.entity(e).insert((SceneRoot, DespawnOnExit(Screen::Minigame)));
}

fn gauges(room: Option<Res<Bedroom>>, time: Res<Time>, mut bars: Query<(&Gauge, &mut Node, &mut BackgroundColor)>, mut pips: Query<(&Pip, &mut BackgroundColor), Without<Gauge>>) {
    let Some(room) = room else { return };
    for (g, mut n, mut c) in &mut bars {
        let f = &room.duel.who[g.0];
        let gasp = f.state == State::Gasp;
        // Sin aliento, se va llenando mientras jadea.
        let k = if gasp { SECOND_WIND / BREATH * f.t / f.len } else { (f.breath / BREATH).max(0.0) };
        let w = percent((k * 200.0).round() / 2.0);
        if n.width != w {
            n.width = w;
        }
        let now = if gasp { mix(CORAL, hex(0x7a2f45), 0.5 + 0.5 * (time.elapsed_secs() * 14.0).sin()) } else if k < 0.27 { CORAL } else if k < 0.5 { GOLD } else { hex(0x3fd39a) };
        c.set_if_neq(BackgroundColor(now));
    }
    for (p, mut c) in &mut pips {
        let on = p.1 < HITS - room.duel.who[p.0].taken.min(HITS);
        c.set_if_neq(BackgroundColor(if on { PLAYER_COLORS[room.pair[p.0] % 8] } else { alpha(Color::BLACK, 0.55) }));
    }
}

fn keys() -> Vec<Choice> {
    // Cada defensa va del color del golpe que para.
    vec![Choice::new("Golpe alto", "#ff5d8f"), Choice::new("Golpe bajo", "#3f9df5"), Choice::new("Bloquear", "#ff5d8f"), Choice::new("Esquivar", "#3f9df5")]
}

pub fn brawl_pad(breath: f32, tired: bool) -> Pad {
    Pad::Brawl { keys: keys(), breath: ((breath / 5.0).ceil() * 5.0).clamp(0.0, 100.0) as u8, tired }
}

fn play(
    mut kit: Kit,
    mut table: Table,
    mut s: ResMut<Bedroom>,
    mut actors: Query<(&Actor, &mut Transform, &mut AvatarAnim, Option<&mut Hands>)>,
    mut tf: Query<&mut Transform, Without<Actor>>,
    mut meshes: Query<&mut Mesh3d>,
    mut labels: Query<&mut crate::ui::world::WorldLabel>,
) {
    let s = &mut *s;
    let (n, t, dt, level, pair) = (table.n(), table.t(), table.dt(), table.level(), s.pair);
    if !s.drawn {
        s.drawn = true;
        hud(&mut kit, &table.session, pair);
    }
    let mut asked: [Option<Act>; 2] = [None; 2];
    for (i, key) in table.picked() {
        if let (Some(k), Some(a)) = (pair.iter().position(|p| *p == i), Act::ALL.get(key as usize)) {
            asked[k] = Some(*a);
        }
    }
    // Un instante congelado en cada golpe: se nota más.
    s.freeze = (s.freeze - dt).max(0.0);
    let live = s.freeze <= 0.0;
    let mut events = vec![];
    if live && s.end.is_none() {
        let steps = (dt * 60.0).ceil().max(1.0) as usize;
        let small = dt / steps as f32;
        for q in 0..steps {
            let acts = [0, 1].map(|k| if table.bot(pair[k]) { s.brains[k].think(&s.duel, k, level, small, &mut rand::random::<f32>) } else if q == 0 { asked[k] } else { None });
            events.extend(s.duel.step(acts, small));
        }
    } else if s.end.is_none() {
        // Lo que se pulse durante el parón no se pierde.
        for k in 0..2 {
            if let Some(a) = asked[k] {
                s.duel.who[k].next = Some((a, 0.0));
            }
        }
    }
    // Los carteles van entre los nombres y las barras; sin público la cámara está más cerca.
    let above = TOP + if n == 2 { 3.02 } else { 3.3 };
    let spot = |s: &Bedroom, k: usize| (k as f32 * 2.0 - 1.0) * s.sides[k].home;
    for ev in events {
        match ev {
            Event::Wind(k, b) | Event::Feint(k, b) => {
                // El aviso: arriba en rosa o abajo en azul, por detrás de quien va a pegar.
                let out = k as f32 * 2.0 - 1.0;
                let at = Vec3::new(spot(s, k) + out * 0.4, if b == Blow::High { above } else { TOP + 0.35 }, 0.5);
                let word = if b == Blow::High { "¡Alto!" } else { "¡Bajo!" };
                note(&mut kit, &mut s.sides[k], at, word, 38.0, b.color(), 0.62);
                s.sides[k].swung = false;
                sfx(&mut kit.commands, Sfx::Hop);
            }
            Event::Hit(k, b) => {
                let foe = 1 - k;
                let side = foe as f32 * 2.0 - 1.0;
                let at = Vec3::new(spot(s, foe) - side * 0.3, TOP + if b == Blow::High { 1.85 } else { 0.65 }, 0.25);
                feathers(&mut kit, at, 54, 5.6, Vec3::new(side * 1.8, 0.8, 0.6));
                sfx(&mut kit.commands, Sfx::Puff);
                sfx(&mut kit.commands, Sfx::Bonk);
                jolt(&mut kit, pair[foe]);
                kit.commands.write_message(Buzz(pair[k], Haptic::Good));
                table.rig.shake = 0.09;
                (s.freeze, s.joy) = (0.09, 1.6);
                s.sides[foe].bounce -= 2.6;
                if s.duel.over.is_none() {
                    let word = if s.duel.who[foe].taken + 1 == HITS { "¡Al borde!" } else { ["¡Zas!", "¡Plof!", "¡Toma!"][rand::random_range(0..3)] };
                    note(&mut kit, &mut s.sides[foe], Vec3::new(at.x, above, 0.4), word, 46.0, accent(pair[k]), 0.95);
                }
            }
            Event::Blocked(d) | Event::Dodged(d) => {
                let side = d as f32 * 2.0 - 1.0;
                let high = matches!(ev, Event::Blocked(_));
                if high {
                    feathers(&mut kit, Vec3::new(spot(s, d) - side * 0.6, TOP + 1.7, 0.2), 14, 3.6, Vec3::Y);
                    sfx(&mut kit.commands, Sfx::Puff);
                    s.freeze = 0.04;
                    // El empujón los separa.
                    s.sides[d].home += 0.16;
                } else {
                    sfx(&mut kit.commands, Sfx::Good);
                }
                let at = if high { Vec3::new(spot(s, d) + side * 0.3, above, 0.4) } else { Vec3::new(spot(s, d) + side * 0.85, TOP + 1.25, 0.6) };
                note(&mut kit, &mut s.sides[d], at, if high { "¡Bloqueado!" } else { "¡Esquivado!" }, 32.0, accent(pair[d]), 0.8);
                kit.commands.write_message(Buzz(pair[d], Haptic::Good));
                s.joy = s.joy.max(0.8);
            }
            Event::Clash => {
                let x = (spot(s, 0) + spot(s, 1)) / 2.0;
                feathers(&mut kit, Vec3::new(x, TOP + 1.35, 0.2), 56, 6.0, Vec3::Y * 1.4);
                sfx(&mut kit.commands, Sfx::Burst);
                for side in &mut s.sides {
                    hush(&mut kit, side);
                    side.home += 0.2;
                }
                pop_text(&mut kit, Vec3::new(x, above, 0.4), "¡Choque!", 44.0, GOLD, 0.9);
                table.rig.shake = 0.06;
                (s.freeze, s.joy) = (0.08, 1.3);
                pair.iter().for_each(|i| jolt(&mut kit, *i));
            }
            Event::Gasp(k) => {
                let at = Vec3::new(spot(s, k), above, 0.4);
                note(&mut kit, &mut s.sides[k], at, "¡Sin aliento!", 32.0, CORAL, 1.3);
                sfx(&mut kit.commands, Sfx::Bad);
                kit.commands.write_message(Buzz(pair[k], Haptic::Bad));
                s.fright = s.fright.max(0.8);
            }
            Event::Cold(k) => {
                let at = Vec3::new(spot(s, k), above, 0.4);
                note(&mut kit, &mut s.sides[k], at, "¡Ataca ya!", 34.0, GOLD, EDGE - COLD);
                kit.commands.write_message(Buzz(pair[k], Haptic::Bad));
            }
            Event::Slip(k) => {
                let at = Vec3::new(spot(s, k), above, 0.4);
                note(&mut kit, &mut s.sides[k], at, "¡Que se cae!", 36.0, CORAL, 1.3);
                sfx(&mut kit.commands, Sfx::Bad);
                kit.commands.write_message(Buzz(pair[k], Haptic::Bad));
                s.fright = s.fright.max(1.0);
            }
            Event::Hop(k) => {
                s.sides[k].bounce -= 1.5;
                sfx(&mut kit.commands, Sfx::Hop);
            }
            Event::Golden => banner(&mut kit, "¡El siguiente golpe gana!", 1.5),
            Event::Miss(_) | Event::Guard(_) => {}
        }
    }
    if let (Some(winner), None) = (s.duel.over, &s.end) {
        let fell = winner.is_some_and(|w| s.duel.who[1 - w].state == State::Down);
        s.end = Some(End { winner, fell, age: 0.0, clock: 0.0, landed: false, snores: 0 });
        match winner {
            Some(w) if fell => {
                let (foe, side) = (1 - w, (1 - w) as f32 * 2.0 - 1.0);
                let at = Vec3::new(spot(s, foe), TOP + 1.3, 0.2);
                feathers(&mut kit, at, 80, 7.0, Vec3::new(side * 2.0, 2.0, 0.8));
                sfx(&mut kit.commands, Sfx::Whoosh);
                (s.freeze, s.fright, table.rig.shake) = (0.16, 1.4, 0.16);
                // La almohada sale volando por su cuenta.
                let toy = kit.mats.toy.clone();
                let e = kit.commands.spawn((Mesh3d(s.sides[foe].meshes[BENDS / 2].clone()), MeshMaterial3d(toy), Transform::from_translation(at + Vec3::Y * 0.4).with_scale(Vec3::splat(SIZE)), Debris { velocity: Vec3::new(side * 1.0, 7.6, 1.5), spin: Vec3::new(2.0, 1.0, side * -7.0), floor: Some(0.2) })).id();
                loose(&mut kit, e);
                // Un solo plano que recoge a los dos: quien gana en la cama y quien cae al montón.
                table.rig.speed = 2.0;
                if n == 2 {
                    table.rig.aim(Vec3::new(side * 1.5, 3.0, 9.2), Vec3::new(side * 1.95, 1.75, 0.0), 0.6);
                } else {
                    // Con público, un paso de lado nada más: que no se quede nadie fuera.
                    table.rig.aim(Vec3::new(side * 0.5, 3.2, 10.3), Vec3::new(side * 0.25, 2.0, -0.2), 0.57);
                }
            }
            _ => {
                banner(&mut kit, if winner.is_some() { "¡Se acabó el tiempo!" } else { "¡Tablas y a dormir!" }, 1.6);
                sfx(&mut kit.commands, Sfx::Bell);
                s.joy = 2.0;
                table.rig.speed = 1.5;
                if n == 2 {
                    table.rig.aim(Vec3::new(0.0, 3.3, 9.5), Vec3::new(0.0, 2.25, -0.2), 0.5);
                } else {
                    table.rig.aim(Vec3::new(0.0, 3.2, 10.3), Vec3::new(0.0, 2.15, -0.2), 0.575);
                }
            }
        }
    }
    // Reloj de la escena.
    s.pace = if s.freeze > 0.0 { 0.04 } else { 1.0 };
    let mut finish = None;
    if let Some(e) = &mut s.end {
        e.age += dt;
        if e.fell && s.freeze <= 0.0 {
            // Cámara lenta mientras vuela por encima del borde.
            s.pace = 0.32 + 0.68 * ease(0.55, 1.15, e.age);
        }
        e.clock += dt * s.pace;
        if e.age > if e.fell { 4.6 } else { 3.8 } {
            finish = Some(e.winner);
        }
        let asleep: Vec<usize> = (0..2).filter(|k| e.winner != Some(*k)).collect();
        if !e.fell && e.clock > 1.0 + 0.8 * e.snores as f32 {
            e.snores += 1;
            for k in asleep {
                pop_text(&mut kit, Vec3::new((k as f32 * 2.0 - 1.0) * 2.0, TOP + 1.1 + 0.35 * (e.snores % 3) as f32, 0.4), ["Z", "Zz", "Zzz"][e.snores as usize % 3], 34.0, SKY, 0.75);
            }
        }
        if e.fell && !e.landed && e.clock >= FALL && let Some(w) = e.winner {
            e.landed = true;
            let (foe, side) = (1 - w, (1 - w) as f32 * 2.0 - 1.0);
            let at = Vec3::new(side * PILE.x, 0.6, PILE.z);
            feathers(&mut kit, at, 130, 7.5, Vec3::Y * 3.2);
            pop_text(&mut kit, Vec3::new(side * 0.95, 3.65, 0.6), "¡CAMA ABAJO!", 60.0, accent(pair[w]), 2.0);
            sfx(&mut kit.commands, Sfx::Burst);
            sfx(&mut kit.commands, Sfx::Fanfare);
            jolt(&mut kit, pair[foe]);
            // Sentado entre los cojines, su nombre baja con él y no tapa a la grada.
            labels.iter_mut().filter(|l| l.follow == Some(s.sides[foe].avatar)).for_each(|mut l| l.at.y = 2.1);
            table.rig.shake = 0.18;
            (s.joy, s.fright) = (3.5, 0.0);
            // El montón revienta: los cojines de arriba salen despedidos.
            for (j, c) in s.piles[foe].iter().enumerate() {
                if let Ok(p) = tf.get(*c) && (j >= 10 || j % 3 == 0) {
                    let out = (p.translation - at) * Vec3::new(1.0, 0.0, 1.0);
                    let push = out.normalize_or(Vec3::Z) * (2.2 + 2.0 * dice(j)) + Vec3::Y * (4.0 + 2.6 * dice(j + 9));
                    kit.commands.entity(*c).insert(Debris { velocity: push, spin: Vec3::new(5.0 * (dice(j) - 0.5), 3.0, 5.0 * (dice(j + 3) - 0.5)), floor: Some(0.14) });
                }
            }
        }
    }
    let ds = dt * s.pace;
    (s.joy, s.fright) = ((s.joy - ds).max(0.0), (s.fright - ds).max(0.0));
    // Colchones: un muelle por cama.
    for k in 0..2 {
        let b = &mut s.sides[k];
        for _ in 0..4 {
            let h = ds / 4.0;
            b.bounce += (-190.0 * b.sag - 9.0 * b.bounce) * h;
            b.sag = (b.sag + b.bounce * h).clamp(-0.2, 0.14);
        }
        if let Ok(mut p) = tf.get_mut(s.beds[k]) {
            p.scale = Vec3::new(WIDE, 1.0 + b.sag / (TOP - 0.6), 1.0);
        }
    }
    let homes = [spot(s, 0), spot(s, 1)];
    let rush = [0, 1].map(|k| lunge(&s.duel.who[k]).0);
    let [a, b] = &s.duel.who;
    let meet = matches!((a.state, b.state), (State::Wind(_), State::Wind(_))) && ((a.len - a.t) - (b.len - b.t)).abs() < CLASH;
    for k in 0..2 {
        if let State::Wind(b) = s.duel.who[k].state {
            let want = if meet { REACH_MEET } else if b == Blow::High && s.duel.who[1 - k].state == State::Guard { REACH_GUARD } else { REACH };
            let me = &mut s.sides[k];
            me.meet = meet;
            me.reach += (want - me.reach) * (1.0 - (-24.0 * ds).exp());
        }
    }
    let nearest = [0, 1].map(|k| s.sides[k].reach);
    for (a, mut p, mut anim, hands) in &mut actors {
        let Some(k) = pair.iter().position(|i| *i == a.0) else {
            let f = 0.9 + 0.13 * a.0 as f32;
            anim.custom = Some(seated(t * f + a.0 as f32 * 1.7, s.joy * 1.4, s.fright * 1.6));
            continue;
        };
        let side = k as f32 * 2.0 - 1.0;
        let f = &s.duel.who[k];
        let me = &mut s.sides[k];
        let want = POST + RETREAT * f.taken.min(HITS - 1) as f32;
        // Sin pelear, un pasito atrás tras otro hasta el borde.
        let want = want + (POST + RETREAT * 2.1 - want) * f.retreat();
        me.home += (want - me.home) * (1.0 - (-9.0 * ds).exp());
        let (go, arc) = lunge(f);
        // Si se lanzan los dos, se encuentran a medio camino.
        let share = go.max(0.0) / (go.max(0.0) + rush[1 - k].max(0.0)).max(1e-3);
        let gap = homes[k] + (homes[1 - k] + side * nearest[k] - homes[k]) * if go > 0.0 { share } else { 1.0 };
        let mut at = Vec3::new(homes[k] + (gap - homes[k]) * go, TOP + arc * (0.6 + 0.3 * (gap - homes[k]).abs()) + hop_height(f), 0.0);
        let grounded = arc < 0.02 && hop_height(f) < 0.02;
        if grounded && !me.grounded {
            me.bounce -= 1.7;
        }
        me.grounded = grounded;
        at.y += me.sag;
        let mut turn = yaw(k);
        let mut pose = figure(f, t, me.meet);
        // El latigazo no se queda corto: al llegar, la almohada está donde tiene que estar.
        let whip = matches!(f.state, State::Wind(_)) && f.t > f.len * 0.74;
        let mut rate = if whip { 75.0 } else if matches!(f.state, State::Wind(_) | State::Spent(_) | State::Hurt(_)) { 42.0 } else { 20.0 };
        let mut held = true;
        let mut eyes = match f.state {
            State::Hurt(_) if f.t < 0.55 => Some(false),
            State::Gasp if !f.slip => Some((f.t * 5.0).sin() > 0.0),
            _ => None,
        };
        if let Some(e) = &s.end {
            if e.winner == Some(k) {
                // Dos botes de espera y, a celebrarlo sobre el colchón.
                let go = ease(0.5, 0.9, e.clock);
                let h = (e.clock * 4.4).sin().abs();
                pose = pose.lerp(&victory(h), go);
                at.x = homes[k] + (side * 1.05 - homes[k]) * go;
                at.y = TOP + me.sag + 0.35 * h * go;
                turn = yaw(k) * (1.0 - 0.75 * go);
                eyes = None;
            } else if e.fell {
                held = false;
                (at, pose) = tumble(e.clock, side, me.home, t);
                eyes = Some(e.clock > FALL + 0.9 && (t * 1.3).fract() > 0.12);
                rate = 40.0;
                turn = yaw(k) * (1.0 - 0.3 * ease(FALL, FALL + 0.5, e.clock));
            } else {
                // Se queda frito donde está.
                let q = ease(0.25, 1.0, e.clock);
                pose = pose.lerp(&asleep(t), q);
                at = Vec3::new(homes[k] + (side * 1.15 - homes[k]) * q, TOP + me.sag + (0.16 - HIP * SIZE) * q, 0.0);
                held = q < 0.5;
                eyes = (q > 0.3).then_some(false);
            }
        }
        p.translation = at;
        p.scale = Vec3::splat(SIZE);
        p.rotation = Quat::from_rotation_y(turn);
        me.now = me.now.lerp(&view_of(k, pose), 1.0 - (-rate * ds).exp());
        anim.custom = Some(me.now.pose);
        anim.eyes = eyes;
        // Estela del latigazo, justo cuando sale.
        if let State::Wind(b) = f.state && !me.swung && f.t > f.len * 0.84 {
            me.swung = true;
            sfx(&mut kit.commands, Sfx::Whoosh);
            swoosh(&mut kit, me.avatar, b, if k == 0 { -1.0 } else { 1.0 });
        }
        if (f.state == State::Gasp || f.retreat() > 0.0) && (t * 2.6).fract() < dt * 2.6 {
            burst(&mut kit, at + Vec3::new(0.0, 2.0, 0.4), hex(0x9fe0ff), 4, 0.07, 1.6);
        }
        let Some(mut h) = hands else { continue };
        (h.grip, h.turn, h.both) = (me.now.grip, facing(me.now.dir, me.now.wide), if held { me.now.both } else { 0.0 });
        // La punta llega tarde: la tela se dobla hacia el lado contrario al movimiento.
        me.lag = me.lag.lerp(me.now.dir.normalize_or(Vec3::Y), 1.0 - (-15.0 * ds).exp());
        let behind = h.turn.inverse() * me.lag;
        let soft = 0.12 * (t * 4.6 + k as f32).sin();
        let bend = ((behind.z * 1.15 + soft).clamp(-1.0, 1.0) * 0.5 + 0.5) * (BENDS - 1) as f32;
        if let (Ok(mut m), Some(want)) = (meshes.get_mut(me.pillow), me.meshes.get(bend.round() as usize)) && m.0 != *want {
            m.0 = want.clone();
        }
        if let Ok(mut q) = tf.get_mut(me.pillow) {
            // Se aplasta al pegar, y al parar.
            let hit = match f.state { State::Spent(_) => (-13.0 * f.t).exp(), State::Guard => 0.5 * (-8.0 * (f.len - f.t)).exp(), _ => 0.0 };
            q.scale = if held { Vec3::new(1.0 + 0.3 * hit, 1.0 - 0.16 * hit, 1.0 - 0.3 * hit) } else { HIDDEN };
        }
    }
    let left = if s.duel.golden { LIMIT + GOLDEN } else { LIMIT } - s.duel.t;
    table.clock(if s.end.is_some() { "¡Fin!".into() } else { format!("{}", left.max(0.0).ceil()) });
    for i in 0..n {
        let Some(k) = pair.iter().position(|p| *p == i) else {
            table.score(i, "Animando");
            continue;
        };
        let f = &s.duel.who[k];
        // Lo mismo que sus marcas de arriba: los golpes que le quedan por aguantar.
        table.score(i, match HITS - f.taken.min(HITS) { 0 => "¡Fuera!".to_string(), left => format!("Aguanta {left}") });
        let (breath, tired) = (f.breath, f.state == State::Gasp);
        let text = if s.end.is_some() {
            "¡Menuda pelea!".to_string()
        } else if tired && f.slip {
            "¡Que te caes! Aguanta el equilibrio…".into()
        } else if f.retreat() > 0.0 {
            "¡Ataca, que te estás yendo al borde!".into()
        } else if tired {
            "¡Te has quedado sin aliento! Respira…".into()
        } else {
            match HITS - f.taken.min(HITS) { 1 => "¡Estás al borde! Un golpe más y te caes".into(), left => format!("Aguantas {left} golpes. Bloquea el alto y esquiva el bajo") }
        };
        table.pad(i, text, s.end.is_none(), brawl_pad(breath, tired));
    }
    if let Some(winner) = finish {
        if let Some(w) = winner {
            table.record(pair[w], s.duel.t);
        }
        let time = decimal(s.duel.t, 1);
        let detail = [0, 1].map(|k| {
            let hits = match s.duel.landed(k) { 1 => "1 golpe limpio".to_string(), h => format!("{h} golpes limpios") };
            if winner == Some(k) { format!("{hits} en {time} s") } else { hits }
        });
        table.run.finish(duel(n, pair, winner, detail));
    }
}

/// Lo que tarda en llegar al montón de cojines, en segundos de escena.
const FALL: f32 = 0.95;

/// La caída: voltereta de espaldas por encima del borde, panzazo en los cojines y mareo.
fn tumble(clock: f32, side: f32, home: f32, t: f32) -> (Vec3, Stance) {
    let q = (clock / FALL).min(1.0);
    let from = Vec3::new(side * home, TOP, 0.0);
    // La cadera acaba dentro del montón.
    let to = Vec3::new(side * PILE.x, 0.52 - HIP * SIZE, PILE.z);
    let mut at = from.lerp(to, q);
    at.y = from.y + (to.y - from.y) * q * q + 1.55 * 4.0 * q * (1.0 - q);
    let mut s = hurt_high();
    s.pose.body = v(-(TAU + 0.5) * ease(0.02, 1.0, q), 0.0, 0.0);
    let kick = (clock * 16.0).sin();
    s.pose.legs = [v(0.9 + 0.5 * kick, 0.45, 0.7), v(0.5 - 0.5 * kick, 0.4, 0.9)];
    s.pose.arms = [v(0.3 * kick, 1.9, 0.35), v(-0.3 * kick, 1.9, 0.35)];
    s.pose.torso = v(-0.2, 0.0, 0.0);
    s.pose.head = v(-0.2, 0.0, 0.0);
    if clock > FALL {
        // Hundido entre cojines, con las piernas por el aire; luego se incorpora viendo pajaritos.
        let d = clock - FALL;
        let thud = (-5.0 * d).exp() * (d * 17.0).cos();
        let up = ease(0.75, 1.35, d);
        s.pose.body.x = -(TAU + 0.5) + 0.32 * up;
        s.pose.legs = [v(1.75 - 0.35 * up + 0.12 * thud, 0.3, 0.35 + 0.5 * up), v(1.6 - 0.3 * up - 0.12 * thud, 0.34, 0.5 + 0.4 * up)];
        s.pose.arms = [v(0.1, 1.35 - 0.75 * up, 0.3); 2];
        s.pose.torso.x = -0.2 + 0.25 * up;
        s.pose.head = v(0.12 * (t * 5.0).cos(), 0.0, 0.3 * (t * 5.0).sin()) * up;
        s.pose.squash = 1.0 - 0.16 * thud.abs();
        at.y -= 0.16 * thud;
    }
    (at, s)
}

/// Rendido, boca arriba y a pierna suelta.
fn asleep(t: f32) -> Stance {
    let mut s = hurt_low();
    let breath = (t * 2.0).sin();
    s.pose = Pose { offset: Vec3::ZERO, body: v(-1.42, 0.0, 0.0), torso: v(0.05, 0.0, 0.0), head: v(0.15, 0.35, 0.0), arms: [v(-0.1, 1.9, 0.5), v(0.1, 1.1, 0.3)], legs: [v(0.12, 0.3, 0.2), v(0.5, 0.25, 1.1)], squash: 1.0 + 0.02 * breath, ..default() };
    s
}

// ---------------------------------------------------------------- Portada

pub fn miniature(kit: &mut Kit, kids: &mut Vec<Entity>) -> (Vec3, Vec3, f32, Color) {
    let (all, ..) = scenery(kit, [PLAYER_COLORS[0], PLAYER_COLORS[7]], 0);
    kids.extend(all);
    // El instante del golpe: uno en el aire y el otro con los pies por delante.
    let mut out = tumble(0.27, 1.0, 1.35, 0.0).1;
    out.pose.body.x = -0.75;
    for (k, (who, s, at)) in [(1usize, high_hit(), Vec3::new(-0.62, TOP + 0.3, 0.1)), (4, out, Vec3::new(1.3, TOP + 0.42, 0.1))].into_iter().enumerate() {
        let e = kit.avatar_playing(&dressed(who, [0, 7][k]), Transform::from_translation(at).with_rotation(Quat::from_rotation_y(yaw(k) * 0.82)).with_scale(Vec3::splat(SIZE)), Anim::Idle, 0.0);
        let s = view_of(k, s);
        let mut anim = AvatarAnim::new(Anim::Idle, 0.0);
        (anim.custom, anim.eyes) = (Some(s.pose), Some(k == 0));
        kit.commands.entity(e).insert(anim);
        arm(kit, e, [0, 7][k], 1 - k, &s);
        kids.push(e);
    }
    let (mesh, m) = (feather_mesh(kit), kit.mats.toy.clone());
    for k in 0..64usize {
        let (a, r) = (dice(k + 5) * TAU, 0.25 + 2.3 * dice(k + 105).powf(0.75));
        let at = Vec3::new(0.62 + a.cos() * r * 1.15, TOP + 1.65 + a.sin() * r * 0.8, 0.2 + 1.4 * dice(k + 205));
        let q = Quat::from_euler(EulerRot::YXZ, dice(k) * TAU, 1.2 * dice(k + 40) + 0.4, dice(k + 80) * TAU);
        kids.push(kit.commands.spawn((Mesh3d(mesh.clone()), MeshMaterial3d(m.clone()), Transform::from_translation(at).with_rotation(q).with_scale(Vec3::splat(0.2 + 0.14 * dice(k + 9))), NotShadowCaster)).id());
    }
    (Vec3::new(-0.35, 2.75, 7.0), Vec3::new(0.3, 2.15, 0.0), 0.62, PAPER)
}

/// Para las capturas: nadie decide por su cuenta y cada cual hace lo que se le diga.
#[cfg(test)]
pub fn rehearse(world: &mut World, taken: Option<[u32; 2]>, acts: [Option<usize>; 2]) {
    let mut s = world.resource_mut::<Bedroom>();
    if let Some(t) = taken {
        s.duel.t = 5.0;
        for k in 0..2 {
            (s.duel.who[k].taken, s.duel.who[k].breath) = (t[k], BREATH);
        }
    }
    for k in 0..2 {
        s.brains[k] = Brain { wait: 99.0, seen: s.duel.who[1 - k].winds + acts[1 - k].is_some_and(|a| a < 2) as u32, ..default() };
        s.duel.who[k].next = acts[k].map(|a| (Act::ALL[a], 0.0));
    }
}

/// Para las capturas: el de la izquierda lleva un rato sin atacar.
#[cfg(test)]
pub fn dawdle(world: &mut World) {
    world.resource_mut::<Bedroom>().duel.who[0].cold = COLD - 0.2;
    world.resource_mut::<Bedroom>().duel.who[1].cold = 0.0;
}

/// Para las capturas: adelanta el reloj y gasta el aliento.
#[cfg(test)]
pub fn skip(world: &mut World, t: f32, breath: f32) {
    let duel = &mut world.resource_mut::<Bedroom>().duel;
    duel.t = t;
    duel.who.iter_mut().for_each(|f| f.breath = breath);
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 1.0 / 60.0;

    fn run(g: &mut Duel, seconds: f32) -> Vec<Event> {
        (0..(seconds / DT) as usize).flat_map(|_| g.step([None; 2], DT)).collect()
    }

    /// Ataca el 0 y, a los `after` segundos, el 1 responde.
    fn exchange(blow: Blow, after: f32, answer: Option<Act>) -> (Duel, Vec<Event>) {
        let mut g = Duel::new();
        g.step([Some(Act::Swing(blow)), None], DT);
        let mut ev = run(&mut g, after);
        ev.extend(g.step([None, answer], DT));
        ev.extend(run(&mut g, 1.0));
        (g, ev)
    }

    #[test]
    fn each_blow_has_its_own_defence() {
        for (blow, right, wrong) in [(Blow::High, Act::Block, Act::Dodge), (Blow::Low, Act::Dodge, Act::Block)] {
            assert_eq!(blow.answer(), right);
            let (g, ev) = exchange(blow, 0.4, Some(right));
            assert_eq!(g.who[1].taken, 0, "{blow:?} {ev:?}");
            assert!(ev.iter().any(|e| matches!(e, Event::Blocked(1) | Event::Dodged(1))));
            let (g, _) = exchange(blow, 0.4, Some(wrong));
            assert_eq!(g.who[1].taken, 1, "{blow:?} no se para con {wrong:?}");
            assert_eq!(exchange(blow, 0.4, None).0.who[1].taken, 1);
        }
        // Cubrirse demasiado pronto deja vendido.
        assert_eq!(exchange(Blow::High, 0.02, Some(Act::Block)).0.who[1].taken, 1);
    }

    /// El 0 pega alto, el 1 bloquea y contesta por abajo a los 0,28 s. Devuelve el duelo ahí mismo.
    fn countered() -> Duel {
        let mut g = Duel::new();
        g.step([Some(Act::Swing(Blow::High)), None], DT);
        run(&mut g, 0.45);
        g.step([None, Some(Act::Block)], DT);
        while !g.step([None; 2], DT).iter().any(|e| matches!(e, Event::Blocked(1))) {}
        run(&mut g, 0.28);
        g.step([None, Some(Act::Swing(Blow::Low))], DT);
        g
    }

    #[test]
    fn a_counter_is_quick_but_can_be_stopped() {
        let mut g = countered();
        assert!(g.who[1].len < LOW * 0.8);
        run(&mut g, 0.6);
        assert_eq!(g.who[0].taken, 1);
        // Quien acaba de rebotar llega a esquivarlo con 0,35 s de reflejos; con 0,55 s, ya no.
        for (react, taken) in [(0.35, 0), (0.42, 0), (0.55, 1)] {
            let mut g = countered();
            run(&mut g, react);
            g.step([Some(Act::Dodge), None], DT);
            run(&mut g, 0.4);
            assert_eq!(g.who[0].taken, taken, "{react}");
        }
        // Y en un peloteo, el siguiente sale más deprisa.
        let mut g = countered();
        let first = g.who[1].len / LOW;
        run(&mut g, 0.38);
        g.step([Some(Act::Dodge), None], DT);
        run(&mut g, 0.7);
        g.step([Some(Act::Swing(Blow::High)), None], DT);
        assert!(g.who[0].len / HIGH < first, "{}", g.who[0].len);
    }

    #[test]
    fn whoever_only_waits_backs_off_and_slips() {
        let mut g = Duel::new();
        let ev = run(&mut g, COLD + 0.1);
        assert_eq!(ev, vec![Event::Cold(0), Event::Cold(1)]);
        let ev = run(&mut g, EDGE - COLD);
        // Pierde pie uno solo: el otro tiene su oportunidad.
        assert_eq!(ev, vec![Event::Slip(0)]);
        g.step([None, Some(Act::Swing(Blow::High))], DT);
        run(&mut g, 0.8);
        assert_eq!(g.who[0].taken, 1);
        // A quien le atacan sin parar y se defiende bien no le pasa nada, aunque no conteste.
        let mut g = Duel::new();
        for k in 0..(12.0 / DT) as usize {
            g.who[0].breath = BREATH;
            let beat = k % 90;
            let ev = g.step([(beat == 0).then_some(Act::Swing(Blow::High)), (beat == 27).then_some(Act::Block)], DT);
            assert!(!ev.iter().any(|e| matches!(e, Event::Cold(1) | Event::Slip(1) | Event::Hit(..))), "{k}: {ev:?}");
        }
    }

    #[test]
    fn a_feint_catches_whoever_guesses_early() {
        let mut g = Duel::new();
        g.step([Some(Act::Swing(Blow::High)), None], DT);
        run(&mut g, 0.2);
        g.step([None, Some(Act::Block)], DT);
        let ev = g.step([Some(Act::Swing(Blow::Low)), None], DT);
        assert_eq!(ev, vec![Event::Feint(0, Blow::Low)]);
        // Solo se puede cambiar una vez.
        g.step([Some(Act::Swing(Blow::High)), None], DT);
        assert_eq!(g.who[0].state, State::Wind(Blow::Low));
        run(&mut g, 0.75);
        assert_eq!(g.who[1].taken, 1);
    }

    #[test]
    fn pillows_clash_and_the_first_blow_stops_the_other() {
        let mut g = Duel::new();
        g.step([Some(Act::Swing(Blow::High)); 2], DT);
        let ev = run(&mut g, 0.9);
        assert!(ev.contains(&Event::Clash) && g.who.iter().all(|f| f.taken == 0));
        let mut g = Duel::new();
        g.step([Some(Act::Swing(Blow::High)), None], DT);
        run(&mut g, 0.25);
        g.step([None, Some(Act::Swing(Blow::High))], DT);
        run(&mut g, 1.2);
        assert_eq!([g.who[0].taken, g.who[1].taken], [0, 1]);
    }

    #[test]
    fn mashing_leaves_you_breathless() {
        let mut g = Duel::new();
        let mut gasps = 0;
        // Los golpes se los traga una guardia perfecta.
        for k in 0..600 {
            g.who[1].state = State::Guard;
            (g.who[1].t, g.who[1].len) = (0.3, 9.0);
            let ev = g.step([(k % 6 == 0).then_some(Act::Swing(Blow::High)), None], DT);
            gasps += ev.iter().filter(|e| matches!(e, Event::Gasp(0))).count();
        }
        assert!((1..=4).contains(&gasps), "{gasps}");
        // Y sin aliento no se puede ni levantar la almohada.
        let mut g = Duel::new();
        g.who[0].enter(State::Gasp, GASP);
        g.step([Some(Act::Block), None], DT);
        run(&mut g, 0.4);
        assert_eq!(g.who[0].state, State::Gasp);
        run(&mut g, GASP);
        assert!(g.who[0].state == State::Idle && g.who[0].breath > 25.0);
    }

    #[test]
    fn it_always_ends() {
        // Nadie toca nada: tablas al agotarse la prórroga.
        let mut g = Duel::new();
        run(&mut g, LIMIT + GOLDEN + 0.1);
        assert_eq!(g.over, Some(None));
        // Con ventaja, la campana decide; con empate, el siguiente golpe.
        let mut g = Duel::new();
        g.who[0].taken = 1;
        run(&mut g, LIMIT + 0.1);
        assert_eq!(g.over, Some(Some(1)));
        let mut g = Duel::new();
        assert!(run(&mut g, LIMIT + 0.1).contains(&Event::Golden));
        g.who = [Fighter::new(), Fighter::new()];
        g.step([None, Some(Act::Swing(Blow::Low))], DT);
        run(&mut g, 1.0);
        assert_eq!(g.over, Some(Some(1)));
    }

    #[derive(Clone, Copy)]
    enum Pilot {
        Cpu(Difficulty),
        /// Aporrea al azar siete veces por segundo.
        Masher,
        /// Solo sabe dar golpes altos en cuanto puede.
        Spammer,
        /// Sin mirar la tele: la misma serie de teclas, una cada tantos segundos.
        Beat(f32, &'static [usize]),
        /// Una persona: segundos de reflejos, lo que varían y cuánto falla. Si no ataca, solo espera,
        /// contragolpea y aprovecha los tropiezos.
        Hand { react: f32, sd: f32, miss: f32, attacks: bool },
    }

    #[derive(Default)]
    struct Nerves {
        seen: u32,
        answer: Option<(f32, Act)>,
        wait: f32,
        open: bool,
    }

    impl Nerves {
        fn think(&mut self, g: &Duel, k: usize, (react, sd, miss, attacks): (f32, f32, f32, bool)) -> Option<Act> {
            let r = rand::random::<f32>;
            let (me, foe) = (&g.who[k], &g.who[1 - k]);
            if let State::Wind(b) = foe.state && foe.winds != self.seen {
                self.seen = foe.winds;
                let late = (react + sd * 2.0 * (r() + r() + r() - 1.5)).max(0.18);
                let luck = r();
                self.answer = (luck < miss * 0.5 || luck >= miss).then(|| (late, if luck < miss { b.other() } else { b }.answer()));
            }
            if let Some((left, act)) = &mut self.answer {
                *left -= DT;
                let done = (*left <= 0.0).then_some(*act);
                if done.is_some() {
                    self.answer = None;
                }
                return done;
            }
            let open = me.riposte > 0.0 || foe.state == State::Gasp;
            if open && !self.open {
                self.wait = self.wait.min(react * 0.8 + 0.05 * r());
            }
            self.open = open;
            if me.state != State::Idle {
                return None;
            }
            self.wait -= DT;
            if self.wait > 0.0 || !open && (!attacks || me.breath < 35.0) {
                return None;
            }
            self.wait = if attacks { 0.4 + 1.4 * r() } else { 99.0 };
            Some(Act::Swing(if r() < 0.5 { Blow::High } else { Blow::Low }))
        }
    }

    struct Tally {
        wins: [u32; 2],
        draws: u32,
        mean: f32,
        worst: f32,
        /// Partidas que gana quien ha ido por detrás, y quien ha estado 0 a 2.
        comeback: f32,
        epic: f32,
    }

    fn series(pilots: [Pilot; 2], n: usize) -> Tally {
        from([0, 0], pilots, n)
    }

    /// `n` duelos que empiezan con esos golpes ya encajados.
    fn from(taken: [u32; 2], pilots: [Pilot; 2], n: usize) -> Tally {
        let mut all = Tally { wins: [0; 2], draws: 0, mean: 0.0, worst: 0.0, comeback: 0.0, epic: 0.0 };
        for _ in 0..n {
            let mut g = Duel::new();
            (g.who[0].taken, g.who[1].taken) = (taken[0], taken[1]);
            let mut beats = [0usize; 2];
            let mut brains = [Brain::default(), Brain::default()];
            brains.iter_mut().for_each(|b| b.wait = 0.4 + rand::random::<f32>());
            let mut nerves = [0, 1].map(|_| Nerves { wait: 0.5 + rand::random::<f32>(), ..default() });
            g.first = rand::random_range(0..2);
            let mut low = [0i32; 2];
            while g.over.is_none() {
                let acts = [0, 1].map(|k| match pilots[k] {
                    Pilot::Cpu(l) => brains[k].think(&g, k, l, DT, &mut rand::random::<f32>),
                    Pilot::Hand { react, sd, miss, attacks } => nerves[k].think(&g, k, (react, sd, miss, attacks)),
                    Pilot::Masher => (rand::random::<f32>() < 7.0 * DT).then(|| Act::ALL[rand::random_range(0..4)]),
                    Pilot::Spammer => Some(Act::Swing(Blow::High)),
                    Pilot::Beat(every, keys) => (g.t >= beats[k] as f32 * every).then(|| {
                        beats[k] += 1;
                        Act::ALL[keys[(beats[k] - 1) % keys.len()]]
                    }),
                });
                g.step(acts, DT);
                for k in 0..2 {
                    low[k] = low[k].min(g.landed(k) as i32 - g.landed(1 - k) as i32);
                }
            }
            match g.over {
                Some(Some(w)) => {
                    all.wins[w] += 1;
                    all.comeback += f32::from(low[w] <= -1) / n as f32;
                    all.epic += f32::from(low[w] <= -2) / n as f32;
                }
                _ => all.draws += 1,
            }
            all.mean += g.t / n as f32;
            all.worst = all.worst.max(g.t);
        }
        all
    }

    /// Pulsar a ciegas a ritmo fijo no gana ni a la CPU más floja, sea cual sea el ritmo o la serie.
    #[test]
    fn a_blind_rhythm_never_wins() {
        let tunes: [&[usize]; 10] = [&[0], &[1], &[2], &[3], &[0, 1], &[2, 0], &[2, 1], &[3, 1], &[2, 3], &[0, 1, 2, 3]];
        let mut best = (0.0f32, 0.0f32, tunes[0]);
        for tune in tunes {
            for every in [0.12, 0.2, 0.3, 0.45, 0.6, 0.8, 1.0, 1.25, 1.5, 1.8, 2.2, 2.7, 3.3] {
                for l in [Difficulty::Easy, Difficulty::Medium] {
                    let t = series([Pilot::Beat(every, tune), Pilot::Cpu(l)], 400);
                    let share = t.wins[0] as f32 / 400.0;
                    if share > best.0 {
                        best = (share, every, tune);
                    }
                }
            }
        }
        println!("el mejor ritmo a ciegas gana {:.2}: {:?} cada {} s", best.0, best.2, best.1);
        assert!(best.0 < 0.4, "{best:?}");
    }

    /// Entre dos personas con los mismos reflejos, esperar y contragolpear vale lo mismo que atacar. Y
    /// si esperan las dos, alguien acaba en el suelo antes de la prórroga.
    #[test]
    fn waiting_is_no_better_than_attacking() {
        for (react, sd, miss) in [(0.35, 0.05, 0.03), (0.40, 0.07, 0.08), (0.45, 0.08, 0.12), (0.50, 0.10, 0.20)] {
            let hand = |attacks| Pilot::Hand { react, sd, miss, attacks };
            let t = series([hand(true), hand(false)], 16000);
            let share = t.wins[1] as f32 / 16000.0;
            let both = series([hand(false); 2], 400);
            println!("reflejos de {react} s y {miss} de fallos: esperar gana {share:.2} en {:.0} s; si esperan los dos, {} tablas y {:.0} s", t.mean, both.draws, both.mean);
            assert!((0.40..0.57).contains(&share), "{react}: {share}");
            assert!(both.draws == 0 && both.wins.iter().all(|w| *w > 120), "{react}: {:?}", both.wins);
        }
    }

    /// Cuánto le gana una persona a cada nivel de CPU. Se arranca en medio: ahí un adulto corriente gana
    /// algo más de la mitad, y en difícil, uno hábil algo menos.
    #[test]
    fn each_level_suits_someone() {
        let people = [("adulto hábil", 0.35, 0.05, 0.03), ("adulto normal", 0.42, 0.08, 0.12), ("9-10 años", 0.48, 0.10, 0.14)];
        let share = people.map(|(name, react, sd, miss)| {
            let won = [Difficulty::Easy, Difficulty::Medium, Difficulty::Hard].map(|l| series([Pilot::Hand { react, sd, miss, attacks: true }, Pilot::Cpu(l)], 12000).wins[0] as f32 / 12000.0);
            println!("{name}: gana {won:.2?} en fácil, medio y difícil");
            won
        });
        assert!((0.45..0.70).contains(&share[1][1]) && (0.20..0.42).contains(&share[2][1]), "medio: {share:?}");
        assert!((0.30..0.50).contains(&share[0][2]), "difícil: {share:?}");
        assert!(share[2][0] > 0.65, "fácil: {share:?}");
    }

    /// Dejarse pegar no sale a cuenta, y ahogarse no da más aliento que descansar.
    #[test]
    fn taking_a_hit_on_purpose_does_not_pay() {
        const { assert!(SECOND_WIND <= GASP * 22.0) };
        for l in [Difficulty::Easy, Difficulty::Medium, Difficulty::Hard] {
            let share = |taken| {
                let t = from(taken, [Pilot::Cpu(l); 2], 1500);
                t.wins[0] as f32 / 1500.0
            };
            let (one, two) = (share([1, 0]), share([2, 0]));
            println!("{l:?}: con un golpe encajado gana {one:.2} y con dos {two:.2}");
            assert!(one < 0.42 && two < one && two > 0.03, "{l:?}: {one} {two}");
        }
    }

    #[test]
    fn meshes_and_postures_are_sound() {
        let c = PLAYER_COLORS[0];
        for b in 0..BENDS {
            pillow(c, b as f32 / (BENDS - 1) as f32 * 2.0 - 1.0).build();
        }
        for g in [bedstead(c), mattress(c, 0), bunk(1.0, c), cat(), popcorn(), slipper(c), sleeping_bag(c), room(), cushion(c, 0), cushion(c, 1), cushion(c, 2)] {
            g.build();
        }
        // La almohada nunca apunta a la nada, y las dos manos alcanzan su cuello.
        let mut f = Fighter::new();
        for state in [State::Idle, State::Wind(Blow::High), State::Wind(Blow::Low), State::Spent(Blow::High), State::Spent(Blow::High), State::Spent(Blow::Low), State::Spent(Blow::Low), State::Gasp, State::Guard, State::Hop, State::Hurt(Blow::High), State::Hurt(Blow::Low), State::Gasp] {
            f.enter(state, 0.8);
            (f.repelled, f.slip) = (!f.repelled, !f.slip);
            for k in 0..=16 {
                f.t = k as f32 * 0.05;
                let s = figure(&f, 3.0 + f.t, k % 2 == 0);
                assert!(s.dir.length() > 0.2 && s.grip.is_finite() && facing(s.dir, s.wide).is_normalized(), "{state:?} {k}");
                assert!((0.5..1.6).contains(&s.grip.y), "{state:?} {k}: {}", s.grip);
                assert!(hop_height(&f).is_finite() && lunge(&f).0.is_finite());
            }
        }
        // El brazo llega a donde se le pide, y la palma cae ahí.
        for to in [Vec3::new(0.1, 0.2, 0.3), Vec3::new(-0.2, -0.1, 0.3), Vec3::new(0.0, 0.3, 0.05)] {
            let (arm, bend, got) = reach(to, 1.0);
            let palm = arm * (Vec3::NEG_Y * UPPER_ARM + Quat::from_rotation_x(-bend) * Vec3::NEG_Y * 0.245);
            assert!(palm.distance(to) < 0.01 && got.distance(to) < 0.01, "{to}: {palm}");
        }
    }

    /// El número de espectadores no cambia el duelo: con 2, 3, 5 u 8 pelean los mismos dos.
    #[test]
    fn the_duel_is_fair_short_and_rewards_skill() {
        use Difficulty::*;
        let n = 3000;
        let share = |t: &Tally| t.wins[0] as f32 / (t.wins[0] + t.wins[1]).max(1) as f32;
        for l in [Easy, Medium, Hard] {
            let t = series([Pilot::Cpu(l); 2], n);
            println!("{l:?}: {:.2} gana el 1.º, {:.1} s de media, {:.1} s la peor, {} tablas, remontadas {:.2} y de 0 a 2 {:.2}", share(&t), t.mean, t.worst, t.draws, t.comeback, t.epic);
            assert!((0.45..0.55).contains(&share(&t)), "{l:?}: {}", share(&t));
            assert!(t.worst <= LIMIT + GOLDEN + 0.1 && (12.0..38.0).contains(&t.mean), "{l:?}: {}", t.mean);
            assert!(t.comeback > 0.2 && t.epic > 0.025 && (t.draws as f32) < 0.03 * n as f32, "{l:?}");
        }
        for (a, b, floor) in [(Medium, Easy, 0.62), (Hard, Medium, 0.62), (Hard, Easy, 0.8)] {
            let t = series([Pilot::Cpu(a), Pilot::Cpu(b)], n);
            println!("{a:?} contra {b:?}: {:.2}", share(&t));
            assert!(share(&t) > floor, "{a:?} contra {b:?}: {}", share(&t));
        }
        for (name, p) in [("al tuntún", Pilot::Masher), ("siempre alto", Pilot::Spammer)] {
            for l in [Easy, Medium, Hard] {
                let t = series([p, Pilot::Cpu(l)], n);
                println!("{name} contra {l:?}: {:.2}", share(&t));
                assert!(share(&t) < 0.4, "{name} contra {l:?}: {}", share(&t));
            }
        }
    }
}
