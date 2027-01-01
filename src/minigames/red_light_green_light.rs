//! ¡Luz verde, luz roja!: carrera por el jardín de los muñecos mientras el robot guardián
//! canta de espaldas. Cuando se gira, quien se mueva sale volando hacia atrás.

use std::f32::consts::{PI, TAU};

use super::decor::*;
use super::shared::*;
use super::table::*;
use super::*;
use crate::avatar::{Anim, AvatarAnim};
use crate::booth::dressed;
use crate::network::Pad;
use crate::props;
use crate::textures::Tex;
use crate::ui::world::WorldLabel;

/// Metros hasta la meta y metros por segundo a toda carrera.
const COURSE: f32 = 42.0;
const RUN: f32 = 3.6;
/// Metros que se vuela hacia atrás si te pillan.
const BACK: f32 = 8.0;
/// Segundos de gracia desde que mira hasta que cuenta: lo que tarda en frenar una mano normal.
const GRACE: f32 = 0.35;
/// Agitación (m/s²) por debajo de la cual el móvil está quieto en la mano, y la de ir a tope.
const STILL: f32 = 4.5;
const FULL: f32 = 13.0;
/// Segundos seguidos de movimiento que hacen falta para que se fíe de lo que ve.
const SURE: f32 = 0.12;
const LIMIT: f32 = 48.0;
/// Desde que llega el primero, lo que tienen los demás.
const LATE: f32 = 9.0;
const FLIGHT: f32 = 0.95;
/// La salida está en `z = START`; se corre hacia el fondo.
const START: f32 = 18.0;
const HALF: f32 = 6.4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Light {
    Green,
    /// Avisa: está girando la cabeza.
    Turning,
    Red,
}

/// Lo que nota el robot de cada uno: agita el móvil o tiene el botón pulsado.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Hand {
    shake: f32,
    hold: bool,
}

impl Hand {
    /// Ganas de correr, de 0 a 1.
    fn effort(self) -> f32 {
        if self.hold { 1.0 } else { ((self.shake - STILL * 0.7) / (FULL - STILL * 0.7)).clamp(0.0, 1.0) }
    }

    fn moving(self) -> bool {
        self.hold || self.shake > STILL
    }
}

/// ¿Te ha visto moverte? `seen` lleva los segundos seguidos de movimiento sospechoso: un temblor
/// suelto se perdona, y lo que se haga antes de `GRACE` también.
fn spotted(seen: &mut f32, hand: Hand, since_red: f32, dt: f32) -> bool {
    if since_red < GRACE {
        *seen = 0.0;
        return false;
    }
    *seen = if hand.moving() { *seen + dt } else { (*seen - 1.5 * dt).max(0.0) };
    *seen >= SURE
}

#[derive(Clone, Debug, Default)]
struct Runner {
    /// Metros recorridos.
    at: f32,
    v: f32,
    seen: f32,
    /// Vuelo de castigo: segundos que lleva, de dónde y hasta dónde.
    flight: Option<(f32, f32, f32)>,
    /// Ya le han pillado en esta luz roja.
    caught: bool,
    zaps: u32,
    done: Option<f32>,
}

#[derive(Clone, Debug)]
struct Game {
    light: Light,
    /// Segundos que lleva la luz actual y los que va a durar.
    t: f32,
    len: f32,
    round: usize,
    all: Vec<Runner>,
}

#[derive(Default, Debug, PartialEq)]
struct Events {
    light: Option<Light>,
    caught: Vec<usize>,
    home: Vec<usize>,
}

/// Lo que tarda en girarse: cada vez avisa con menos tiempo.
fn warning(round: usize) -> f32 {
    (0.85 - 0.06 * round as f32).max(0.55)
}

impl Game {
    fn new(n: usize) -> Self {
        Self { light: Light::Green, t: 0.0, len: 2.6, round: 0, all: vec![Runner::default(); n] }
    }

    /// `dice` va de 0 a 1 y decide lo que dura la siguiente luz.
    fn step(&mut self, hands: &[Hand], dice: f32, now: f32, dt: f32) -> Events {
        let mut ev = Events::default();
        self.t += dt;
        if self.t >= self.len {
            self.t = 0.0;
            (self.light, self.len) = match self.light {
                Light::Green => (Light::Turning, warning(self.round)),
                Light::Turning => (Light::Red, 1.5 + 1.1 * dice),
                Light::Red => {
                    self.round += 1;
                    self.all.iter_mut().for_each(|r| (r.caught, r.seen) = (false, 0.0));
                    // Unas veces canta de carrerilla y otras se recrea.
                    (Light::Green, if dice < 0.35 { 1.3 + dice } else { 1.8 + 2.2 * dice })
                }
            };
            ev.light = Some(self.light);
        }
        for (i, r) in self.all.iter_mut().enumerate() {
            if r.done.is_some() {
                continue;
            }
            if let Some((t, from, to)) = r.flight {
                let t = t + dt;
                r.at = from + (to - from) * (t / FLIGHT).min(1.0);
                r.v = 0.0;
                r.flight = (t < FLIGHT + 0.25).then_some((t, from, to));
                continue;
            }
            let hand = hands[i];
            if self.light == Light::Red && !r.caught && spotted(&mut r.seen, hand, self.t, dt) {
                r.caught = true;
                r.zaps += 1;
                r.flight = Some((0.0, r.at, (r.at - BACK).max(0.0)));
                ev.caught.push(i);
                continue;
            }
            // Con el robot mirando no se avanza: moverse solo sirve para que te pille.
            let go = if self.light == Light::Red && self.t > GRACE { 0.0 } else { hand.effort() };
            r.v += (go * RUN - r.v) * (1.0 - (-7.0 * dt).exp());
            r.at += r.v * dt;
            if r.at >= COURSE {
                r.at = COURSE;
                r.done = Some(now);
                ev.home.push(i);
            }
        }
        ev
    }

    fn over(&self, now: f32) -> bool {
        let first = self.all.iter().filter_map(|r| r.done).fold(f32::MAX, f32::min);
        now >= LIMIT || now >= first + LATE || self.all.iter().all(|r| r.done.is_some())
    }

    fn outcomes(&self) -> Vec<Outcome> {
        let rank: Vec<f32> = self.all.iter().map(|r| r.done.unwrap_or(1_000.0 + (COURSE - r.at))).collect();
        places(&rank)
            .into_iter()
            .zip(&self.all)
            .map(|(place, r)| Outcome { place, detail: r.done.map_or_else(|| format!("A {} m de la meta", decimal(COURSE - r.at, 1)), |t| format!("{} s", decimal(t, 1))) })
            .collect()
    }
}

/// Reflejos de una CPU en esta vuelta: lo que tarda en arrancar, en frenar desde el aviso y si
/// le va a dar por rascarse la nariz en mitad del rojo.
#[derive(Clone, Copy, Debug, Default)]
struct Nerve {
    start: f32,
    stop: f32,
    itch: Option<f32>,
}

impl Nerve {
    fn new(level: Difficulty) -> Self {
        let (mean, sd, itch) = by_level(level, [(0.72, 0.27, 0.07), (0.56, 0.2, 0.03), (0.4, 0.13, 0.01)]);
        Self {
            start: by_level(level, [0.45, 0.3, 0.18]) * (0.6 + 0.8 * rand::random::<f32>()),
            stop: gauss(mean, sd).max(0.12),
            itch: (rand::random::<f32>() < itch).then(|| 0.6 + 0.8 * rand::random::<f32>()),
        }
    }

    fn hand(&self, g: &Game) -> Hand {
        let hold = match g.light {
            Light::Green => g.t > self.start,
            Light::Turning => g.t < self.stop,
            Light::Red => g.t + warning(g.round) < self.stop || self.itch.is_some_and(|k| (k..k + 0.2).contains(&g.t)),
        };
        Hand { shake: 0.0, hold }
    }
}

#[derive(Resource)]
struct Garden {
    game: Game,
    nerves: Vec<Nerve>,
    /// Hacia dónde mira la cabeza: 0, a los jugadores; π, de espaldas.
    head: f32,
    word: usize,
    bubble: Option<Entity>,
    step: f32,
    ended: Option<f32>,
}

/// Piezas del robot que se mueven o se encienden.
#[derive(Component, Clone, Copy, PartialEq)]
enum Part {
    Head,
    /// Ojos en rojo.
    Glare,
    /// Ojos apagados.
    Doze,
    /// Las tres luces del pecho.
    Lamp(Light),
    /// Haz de luz con el que barre el jardín.
    Sweep,
}

/// Muñeco del público: curiosea cuando el robot se gira.
#[derive(Component)]
struct Doll {
    rest: f32,
    look: f32,
}

pub fn plugin(app: &mut App) {
    install(app, MinigameId::RedLightGreenLight, setup, play);
}

// ---------------------------------------------------------------- El robot

const TIN: Color = hex(0x58c4c0);
const TIN_DARK: Color = hex(0x2f8f97);
const ROSE: Color = hex(0xff7a8a);
const EYES: Vec3 = Vec3::new(0.0, 1.55, 1.42);
/// Altura del cuello y escala del robot entero.
const NECK: f32 = 5.0;
const GIANT: f32 = 1.2;

fn robot_body() -> Geo {
    let mut g = Geo::new();
    // Zapatones y piernas de muelle.
    for s in [-1.0f32, 1.0] {
        g.tex(Tex::Plain).ellipsoid(Vec3::new(s * 1.05, 0.38, 0.35), Vec3::new(0.78, 0.45, 1.1), hex(0xe5484f));
        g.tex(Tex::Metal).torus(Vec3::new(s * 1.05, 0.2, 0.35), 0.72, 0.1, CREAM);
        for k in 0..5 {
            g.torus(Vec3::new(s * 1.0, 0.85 + 0.24 * k as f32, 0.1), 0.34, 0.09, if k % 2 == 0 { hex(0xe8ebf4) } else { hex(0xb8bfd0) });
        }
    }
    // Barriga de hojalata con faldón, remaches y cinturón.
    g.tex(Tex::Metal).lathe(Vec3::Y * 1.95, &[(0.0, 0.0), (1.75, 0.0), (1.95, 0.18), (1.9, 0.5), (1.72, 1.4), (1.5, 2.3), (1.1, 2.85), (0.62, 3.05), (0.0, 3.05)], 40, TIN);
    g.tex(Tex::Plain).torus(Vec3::Y * 2.12, 1.93, 0.14, ROSE).torus(Vec3::Y * 4.42, 1.4, 0.09, ROSE);
    for k in 0..22 {
        let a = k as f32 / 22.0 * TAU;
        g.tex(Tex::Metal).ball(Vec3::new(a.cos() * 1.9, 2.52, a.sin() * 1.9), 0.075, CREAM);
    }
    // Cuadro de luces del pecho.
    g.tex(Tex::Metal).rounded_box(Vec3::new(0.0, 3.36, 1.46), Vec3::new(0.66, 1.18, 0.3), 0.2, hex(0x3a4668));
    for k in 0..3 {
        g.torus_oriented(Vec3::new(0.0, 4.09 - 0.73 * k as f32, 1.77), Quat::from_rotation_x(PI / 2.0), 0.35, 0.05, hex(0xc9d2de));
    }
    // Brazos de fuelle: uno en jarras y el otro con un farol.
    for s in [-1.0f32, 1.0] {
        let hand = if s < 0.0 { Vec3::new(-2.05, 2.5, 0.75) } else { Vec3::new(2.75, 2.35, 0.9) };
        let elbow = if s < 0.0 { Vec3::new(-2.95, 3.25, 0.1) } else { Vec3::new(2.75, 3.35, 0.1) };
        let shoulder = Vec3::new(s * 1.35, 4.25, 0.0);
        g.tex(Tex::Plain).ball(shoulder, 0.46, ROSE);
        for (a, b) in [(shoulder, elbow), (elbow, hand)] {
            for k in 0..6 {
                g.tex(Tex::Metal).ball(a.lerp(b, k as f32 / 5.0), 0.25, if k % 2 == 0 { hex(0xe8ebf4) } else { hex(0xb8bfd0) });
            }
        }
        g.tex(Tex::Plain).ellipsoid(hand, Vec3::splat(0.42), hex(0xe5484f));
    }
    g
}

/// La cabeza, con el cuello en el origen y la cara hacia +Z. Por detrás lleva la llave de cuerda.
fn robot_head() -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Metal).cylinder(Vec3::Y * -0.15, 0.5, 0.5, 0.08, hex(0xb8bfd0));
    g.tex(Tex::Metal).rounded_box(Vec3::Y * 1.5, Vec3::new(1.65, 1.25, 1.3), 0.55, TIN);
    g.tex(Tex::Plain).rounded_box(Vec3::new(0.0, 1.42, 1.18), Vec3::new(1.38, 0.95, 0.2), 0.18, CREAM);
    // Orejas de altavoz, coletas de alambre y antena.
    for s in [-1.0f32, 1.0] {
        g.tex(Tex::Metal).ellipsoid(Vec3::new(s * 1.68, 1.5, 0.0), Vec3::new(0.25, 0.55, 0.55), ROSE);
        g.ellipsoid(Vec3::new(s * 1.86, 1.5, 0.0), Vec3::new(0.14, 0.3, 0.3), CREAM);
        g.tex(Tex::Plain).ellipsoid(Vec3::new(s * 0.95, 0.92, 1.38), Vec3::new(0.24, 0.15, 0.06), ROSE);
    }
    g.tex(Tex::Metal).capsule(Vec3::Y * 2.7, Vec3::Y * 3.5, 0.07, 0.05, hex(0xc9d2de));
    g.tex(Tex::Lamp).ball(Vec3::Y * 3.6, 0.22, hex(0xffd23f));
    // Boca de rejilla.
    g.tex(Tex::Metal).rounded_box(Vec3::new(0.0, 0.8, 1.38), Vec3::new(0.52, 0.17, 0.06), 0.06, hex(0x3a4668));
    for k in 0..5 {
        g.block(Vec3::new(-0.36 + 0.18 * k as f32, 0.8, 1.45), Vec3::new(0.045, 0.14, 0.02), hex(0xe8ebf4));
    }
    for s in [-1.0f32, 1.0] {
        g.torus_oriented(Vec3::new(s * 0.62, EYES.y, 1.4), Quat::from_rotation_x(PI / 2.0), 0.44, 0.07, TIN_DARK);
    }
    // La nuca: placa, tornillos y una pegatina de flor.
    g.tex(Tex::Plain).rounded_box(Vec3::new(0.0, 1.5, -1.24), Vec3::new(1.05, 0.8, 0.1), 0.09, TIN_DARK);
    for (x, y) in [(-0.85, 0.9), (0.85, 0.9), (-0.85, 2.1), (0.85, 2.1)] {
        g.tex(Tex::Metal).ball(Vec3::new(x, y, -1.34), 0.08, CREAM);
    }
    g
}

fn eyes(red: bool) -> Geo {
    let mut g = Geo::new();
    for s in [-1.0f32, 1.0] {
        let at = EYES + Vec3::X * s * 0.62;
        if red {
            g.tex(Tex::Lamp).ellipsoid(at, Vec3::new(0.4, 0.4, 0.13), hex(0xff1f2e));
            g.ellipsoid(at + Vec3::Z * 0.1, Vec3::new(0.17, 0.17, 0.08), hex(0xffe0a0));
            // Ceño fruncido.
            g.tex(Tex::Metal).block_q(at + Vec3::new(-s * 0.02, 0.47, 0.08), Quat::from_rotation_z(s * 0.42), Vec3::new(0.46, 0.1, 0.09), hex(0x3a4668));
        } else {
            g.tex(Tex::Plain).ellipsoid(at, Vec3::new(0.4, 0.4, 0.1), hex(0x3a4668));
        }
    }
    g
}

/// Mariposa de la llave de cuerda, en la nuca.
fn winder() -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Metal).capsule(Vec3::ZERO, Vec3::NEG_Z * 0.75, 0.11, 0.11, GOLD);
    for s in [-1.0f32, 1.0] {
        g.torus_oriented(Vec3::new(s * 0.42, 0.0, -0.8), Quat::from_rotation_x(PI / 2.0), 0.36, 0.11, GOLD);
    }
    g
}

/// El guardián entero. Devuelve la raíz; `gaze` es hacia dónde mira al montarlo.
fn robot(kit: &mut Kit, at: Transform, gaze: f32) -> Entity {
    let body = kit.toy(robot_body(), at);
    let head = kit.toy(robot_head(), Transform::from_translation(Vec3::Y * NECK).with_rotation(Quat::from_rotation_y(gaze)));
    let seen = gaze.abs() < 0.5;
    let glare = kit.toy(eyes(true), Transform::from_scale(if seen { Vec3::ONE } else { HIDDEN }));
    let doze = kit.toy(eyes(false), Transform::from_scale(if seen { HIDDEN } else { Vec3::ONE }));
    let key = kit.toy(winder(), Transform::from_xyz(0.0, 1.5, -1.3));
    kit.commands.entity(head).insert(Part::Head);
    kit.commands.entity(glare).insert(Part::Glare);
    kit.commands.entity(doze).insert(Part::Doze);
    kit.commands.entity(key).insert(Spin(Vec3::Z * 1.6));
    kit.adopt(head, &[glare, doze, key]);
    let mut kids = vec![head];
    for (k, (light, c)) in [(Light::Red, hex(0xff2a36)), (Light::Turning, hex(0xffb81f)), (Light::Green, hex(0x34f07a))].into_iter().enumerate() {
        let y = 4.09 - 0.73 * k as f32;
        let mut off = Geo::new();
        off.tex(Tex::Plain).ellipsoid_res(Vec3::new(0.0, y, 1.74), Vec3::new(0.31, 0.31, 0.1), darken(c, 0.62), 18, 10);
        kids.push(kit.toy(off, Transform::IDENTITY));
        let mut on = Geo::new();
        on.tex(Tex::Lamp).ellipsoid_res(Vec3::ZERO, Vec3::new(0.36, 0.36, 0.2), c, 18, 10);
        let e = kit.toy(on, Transform::from_xyz(0.0, y, 1.77).with_scale(if (light == Light::Red) == seen && light != Light::Turning { Vec3::ONE } else { HIDDEN }));
        kit.commands.entity(e).insert(Part::Lamp(light));
        kids.push(e);
    }
    kit.adopt(body, &kids);
    body
}

// ---------------------------------------------------------------- El jardín

/// Muñeco de madera de 1,9 de alto sobre su peana, de cara a +Z.
fn doll(kind: usize) -> Geo {
    let c = [hex(0xff7fb0), hex(0x6fb7ff), hex(0xffc94a), hex(0x8ddc84), hex(0xb48cff), hex(0xff9a5e)][kind % 6];
    let hair = [hex(0x6a3a22), hex(0xf0b64a), hex(0x2f2a3a), hex(0xd8602e)][kind % 4];
    let skin = [hex(0xffd9b8), hex(0xd99a6c), hex(0xf4c49a)][kind % 3];
    let mut g = Geo::new();
    g.tex(Tex::Wood).cylinder(Vec3::ZERO, 0.62, 0.14, 0.05, OAK);
    if kind.is_multiple_of(2) {
        // Vestido de campana con puntillas.
        g.tex(Tex::Cloth).lathe(Vec3::Y * 0.14, &[(0.0, 0.0), (0.56, 0.0), (0.54, 0.12), (0.36, 0.6), (0.24, 0.95), (0.12, 1.04)], 26, c);
        g.tex(Tex::Plain).torus(Vec3::Y * 0.2, 0.545, 0.05, CREAM).torus(Vec3::Y * 0.55, 0.42, 0.03, CREAM);
    } else {
        // Soldadito: pantalón, casaca y botones.
        for s in [-1.0f32, 1.0] {
            g.tex(Tex::Cloth).capsule(Vec3::new(s * 0.14, 0.2, 0.0), Vec3::new(s * 0.13, 0.6, 0.0), 0.12, 0.12, CREAM);
        }
        g.tex(Tex::Cloth).lathe(Vec3::Y * 0.55, &[(0.0, 0.0), (0.32, 0.0), (0.29, 0.3), (0.26, 0.55), (0.12, 0.64)], 24, c);
        for k in 0..3 {
            g.tex(Tex::Plain).ball(Vec3::new(0.0, 0.68 + 0.14 * k as f32, 0.3), 0.035, GOLD);
        }
    }
    for s in [-1.0f32, 1.0] {
        g.tex(Tex::Cloth).capsule(Vec3::new(s * 0.24, 1.05, 0.0), Vec3::new(s * 0.45, 0.72, 0.1), 0.09, 0.07, c);
        g.tex(Tex::Wood).ball(Vec3::new(s * 0.47, 0.68, 0.12), 0.085, skin);
    }
    let head = Vec3::Y * 1.5;
    g.tex(Tex::Wood).ellipsoid(head, Vec3::new(0.38, 0.36, 0.35), skin);
    g.tex(Tex::Hair).ellipsoid(head + Vec3::new(0.0, 0.08, -0.06), Vec3::new(0.41, 0.36, 0.36), hair);
    for s in [-1.0f32, 1.0] {
        if kind.is_multiple_of(2) {
            g.tex(Tex::Hair).ball(head + Vec3::new(s * 0.42, 0.12, -0.05), 0.17, hair);
            g.tex(Tex::Plain).torus_oriented(head + Vec3::new(s * 0.33, 0.12, -0.04), Quat::from_rotation_z(PI / 2.0), 0.09, 0.035, c);
        }
        g.tex(Tex::Plain).ellipsoid_res(head + Vec3::new(s * 0.14, -0.02, 0.31), Vec3::new(0.055, 0.075, 0.04), COAL, 12, 8);
        g.ellipsoid_res(head + Vec3::new(s * 0.215, -0.12, 0.285), Vec3::new(0.06, 0.04, 0.03), hex(0xff9a9a), 10, 6);
    }
    g.tex(Tex::Plain).ellipsoid_res(head + Vec3::new(0.0, -0.16, 0.315), Vec3::new(0.05, 0.03, 0.03), hex(0xe5484f), 10, 6);
    if !kind.is_multiple_of(2) {
        g.tex(Tex::Velvet).cylinder(head + Vec3::Y * 0.2, 0.27, 0.42, 0.05, COAL);
        g.tex(Tex::Plain).ball(head + Vec3::new(0.0, 0.42, 0.27), 0.06, GOLD);
    }
    g
}

/// Flor gigante, con su tallo y dos hojas.
fn bloom(c: Color, h: f32, seed: usize) -> Geo {
    let mut g = Geo::new();
    let top = Vec3::new(0.25 * (dice(seed) - 0.5), h, 0.2);
    g.tex(Tex::Leaf).tube(&[Vec3::ZERO, Vec3::new(top.x * 0.2, h * 0.5, 0.0), top], 0.07, hex(0x4f9b3c));
    for s in [-1.0f32, 1.0] {
        g.ellipsoid(Vec3::new(s * 0.38, h * 0.3, 0.0), Vec3::new(0.4, 0.05, 0.17), hex(0x5fb04a));
    }
    let q = Quat::from_rotation_x(1.05);
    for k in 0..8 {
        let a = k as f32 * TAU / 8.0;
        let mut petal = Geo::new();
        petal.tex(Tex::Cloth).ellipsoid_res(Vec3::X * 0.42, Vec3::new(0.32, 0.07, 0.2), if k % 2 == 0 { c } else { lighten(c, 0.22) }, 14, 8);
        g.append(&petal, Transform::from_translation(top).with_rotation(q * Quat::from_rotation_y(-a)));
    }
    g.tex(Tex::Plain).ellipsoid(top + q * Vec3::Y * 0.08, Vec3::splat(0.24), hex(0xffd23f));
    g
}

/// Seto recortado: bola, espiral o pirámide de bolas.
fn topiary(kind: usize) -> Geo {
    let (c, mut g) = (hex(0x4c9a45), Geo::new());
    g.tex(Tex::Brick).lathe(Vec3::ZERO, &[(0.0, 0.0), (0.42, 0.0), (0.55, 0.5), (0.6, 0.62), (0.46, 0.62), (0.0, 0.56)], 24, hex(0xf0c0a0));
    g.tex(Tex::Bark).capsule(Vec3::Y * 0.5, Vec3::Y * 1.2, 0.1, 0.09, WALNUT);
    g.tex(Tex::Leaf);
    match kind % 3 {
        0 => { g.ellipsoid(Vec3::Y * 1.75, Vec3::splat(0.8), c); }
        1 => {
            for (y, r) in [(1.4f32, 0.68f32), (2.3, 0.5), (2.98, 0.34)] {
                g.ellipsoid(Vec3::Y * y, Vec3::splat(r), lighten(c, 0.05 * y));
            }
        }
        _ => {
            for k in 0..26 {
                let q = k as f32 / 25.0;
                let a = q * TAU * 2.6;
                let r = 0.62 * (1.0 - q * 0.85);
                g.ellipsoid_res(Vec3::new(a.cos() * r, 1.0 + 2.3 * q, a.sin() * r), Vec3::splat(0.33 - 0.17 * q), lighten(c, 0.2 * q), 12, 8);
            }
        }
    }
    g
}

fn mushroom(c: Color) -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Plain).lathe(Vec3::ZERO, &[(0.0, 0.0), (0.26, 0.0), (0.2, 0.3), (0.17, 0.75), (0.0, 0.75)], 18, CREAM);
    g.lathe(Vec3::Y * 0.68, &[(0.0, 0.04), (0.62, 0.0), (0.68, 0.1), (0.55, 0.34), (0.3, 0.5), (0.0, 0.56)], 26, c);
    for k in 0..6 {
        let a = k as f32 * TAU / 6.0;
        g.ellipsoid_res(Vec3::new(a.cos() * 0.45, 1.05, a.sin() * 0.45), Vec3::new(0.1, 0.06, 0.1), Color::WHITE, 10, 6);
    }
    g
}

/// Molino de juguete; las aspas van aparte.
fn mill() -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Plain).lathe(Vec3::ZERO, &[(1.7, 0.0), (1.5, 1.4), (1.2, 4.6), (1.3, 4.7), (0.0, 4.7)], 26, CREAM);
    g.tex(Tex::Wood).lathe(Vec3::Y * 4.7, &[(1.5, 0.0), (0.9, 1.0), (0.0, 1.7)], 26, hex(0xe5484f));
    for (x, y) in [(0.0, 0.9), (-0.5, 2.7), (0.5, 3.5)] {
        g.tex(Tex::Wood).rounded_box(Vec3::new(x, y, 1.42 - y * 0.05), Vec3::new(0.3, if y < 1.0 { 0.85 } else { 0.32 }, 0.12), 0.1, if y < 1.0 { hex(0x5a8fe0) } else { hex(0x9fdcff) });
    }
    g
}

fn sails() -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Wood).cylinder_z(Vec3::ZERO, 0.24, 0.3, OAK);
    for k in 0..4 {
        let q = Quat::from_rotation_z(k as f32 * PI / 2.0 + 0.4);
        g.tex(Tex::Wood).block_q(q * Vec3::Y * 1.6, q, Vec3::new(0.07, 1.6, 0.05), OAK);
        g.tex(Tex::Cloth).block_q(q * Vec3::new(0.36, 1.95, 0.0), q, Vec3::new(0.32, 1.15, 0.03), PLAYER_COLORS[k]);
    }
    g
}

fn scenery(kit: &mut Kit) -> Vec<Entity> {
    let end = START - COURSE;
    let set = kit.scenery("red_light_green_light", 0, || {
        let mut g = Geo::new();
        meadow(&mut g, Tex::Grass, -0.03, 26.0, 120.0, hex(0xcdf0a8));
        // Pista segada a franjas, con su bordillo de piedra.
        let mut z = START + 9.0;
        let mut k = 0;
        while z > end - 5.0 {
            g.tex(Tex::Grass).surface(6, 2, false, |u, v| Vec3::new((u * 2.0 - 1.0) * HALF, 0.01, z - v * 3.0), |_, _| if k % 2 == 0 { hex(0xf4ffc4) } else { hex(0xb4e08a) });
            for s in [-1.0f32, 1.0] {
                for j in 0..3 {
                    g.tex(Tex::Plain).rounded_box(Vec3::new(s * (HALF + 0.2), 0.1, z - 0.5 - j as f32), Vec3::new(0.2, 0.14, 0.46), 0.08, if (k * 3 + j) % 2 == 0 { Color::WHITE } else { ROSE });
                }
            }
            z -= 3.0;
            k += 1;
        }
        // Salida y meta.
        g.tex(Tex::Plain).block(Vec3::new(0.0, 0.03, START - 0.75), Vec3::new(HALF, 0.02, 0.12), Color::WHITE);
        checkers(&mut g, Vec3::new(0.0, 0.03, end), 16, 2, HALF / 8.0);
        // Dos torres de globos, a los lados para no tapar al guardián.
        for s in [-1.0f32, 1.0] {
            for k in 0..22usize {
                let a = k as f32 * 2.4;
                let r = 0.42 - 0.01 * k as f32;
                g.tex(Tex::Plain).ellipsoid_res(Vec3::new(s * (HALF + 0.9) + a.cos() * r, 0.3 + 0.17 * k as f32, end + a.sin() * r), Vec3::splat(0.36), PLAYER_COLORS[(k * 3) % 8], 14, 9);
            }
            g.append(&star(0.75, GOLD), xyz(s * (HALF + 0.9), 4.7, end));
        }
        // Plazoleta del guardián, con flores alrededor.
        g.tex(Tex::Cobble).cylinder(Vec3::new(0.0, -0.1, end - 7.0), 5.6, 0.3, 0.1, hex(0xffe9d2));
        for k in 0..30usize {
            let a = k as f32 / 30.0 * TAU;
            g.append(&props::flowers(PLAYER_COLORS[k % 8], k as f32), put(a.cos() * 5.9, 0.0, end - 7.0 + a.sin() * 5.9, a, 1.25));
        }
        // El gran árbol del que cuelgan los farolillos.
        for (x, z, s, seed) in [(-9.5f32, -16.0f32, 5.2f32, 1.0f32), (9.8, -17.0, 4.8, 4.0), (0.0, -24.0, 6.4, 7.0)] {
            g.append(&props::tree(hex(0x5fae48), seed), put(x, -0.2, end + z + 2.0, seed, s));
        }
        string_lights(&mut g, Vec3::new(-HALF - 3.0, 7.0, end - 13.0), Vec3::new(HALF + 3.0, 7.0, end - 13.0), 0.9);
        // A los lados: setos, flores enormes, setas y cubos de juguete, de cerca a lejos.
        for k in 0..15usize {
            let z = START + 6.0 - 3.6 * k as f32;
            for (j, s) in [-1.0f32, 1.0].into_iter().enumerate() {
                let q = k * 2 + j;
                let x = s * (HALF + 1.1 + 0.5 * dice(q));
                match (k + j) % 3 {
                    0 => { g.append(&topiary(q), put(s * (HALF + 1.7), 0.0, z, q as f32, 0.95)); }
                    1 => {
                        for m in 0..3usize {
                            let c = [hex(0xff6f9f), hex(0xffa53e), hex(0xb07cff), hex(0x5fb8ff), hex(0xff5f5f)][(q + m) % 5];
                            g.append(&bloom(c, 1.3 + 0.9 * dice(q * 3 + m), q + m), put(x + s * (0.4 + 0.75 * m as f32), 0.0, z + 0.9 * (dice(q + m * 5) - 0.5), 0.5 * (dice(q) - 0.5), 1.0));
                        }
                    }
                    _ => {
                        g.append(&mushroom([hex(0xf0535a), hex(0xff9a3e), hex(0x9a6cf0)][q % 3]), put(x + s * 0.3, 0.0, z, 0.0, 1.15));
                        g.append(&mushroom(hex(0xf0535a)), put(x + s * 1.3, 0.0, z + 0.7, 0.0, 0.75));
                    }
                }
                if k % 4 == 1 {
                    // Cubos de letras, apilados.
                    for m in 0..3usize {
                        let at = Vec3::new(s * (HALF + 5.6) + [0.0, 1.35, 0.6][m], [0.62, 0.62, 1.86][m], z - 1.2);
                        let c = PLAYER_COLORS[(q + m) % 8];
                        g.tex(Tex::Wood).rounded_box_q(at, Quat::from_rotation_y(0.3 * dice(q + m)), Vec3::splat(0.6), 0.1, lighten(c, 0.3));
                        g.tex(Tex::Plain).rounded_box(at + Vec3::Z * 0.57, Vec3::new(0.4, 0.4, 0.05), 0.04, CREAM);
                        g.append(&star(0.3, c), Transform::from_translation(at + Vec3::Z * 0.64));
                    }
                }
            }
        }
        for s in [-1.0f32, 1.0] {
            let x = s * (HALF + 8.0);
            fence(&mut g, Vec3::new(x, 0.0, START + 8.0), Vec3::new(x, 0.0, end - 12.0), 1.15, Color::WHITE);
        }
        grove(&mut g, 46, 90, [-44.0, 44.0, end - 26.0, START + 4.0], 2.0, false, |p| p.x.abs() < HALF + 10.0);
        hills(&mut g, Tex::Grass, -2.0, end - 46.0, hex(0xbfe88f));
        g.append(&mill(), put(-HALF - 6.4, 0.0, end + 8.0, 0.45, 1.5));
        g.append(&house(4.0, 4.2, hex(0xffd7e4), 3), put(HALF + 6.6, 0.0, end + 4.0, -0.5, 1.5));
        g
    });
    let mut kids = vec![set];
    let blades = kit.toy(sails(), Transform::from_translation(Vec3::new(-HALF - 6.4, 7.0, end + 8.0) + Quat::from_rotation_y(0.45) * Vec3::Z * 2.15).with_rotation(Quat::from_rotation_y(0.45)).with_scale(Vec3::splat(1.5)));
    // Gira en su propio plano, no en el del mundo.
    kit.commands.entity(blades).insert(Spin(Quat::from_rotation_y(0.45) * Vec3::Z * 0.8));
    kids.push(blades);
    // El público: muñecos de madera a los dos lados.
    for k in 0..14usize {
        let s = if k % 2 == 0 { -1.0f32 } else { 1.0 };
        let at = Vec3::new(s * (HALF + 3.4 + 0.7 * dice(k + 3)), 0.0, START + 2.0 - 3.3 * k as f32);
        let mesh = kit.cached_kind("jardin-muñeco", k % 12, || doll(k % 12));
        let toy = kit.mats.toy.clone();
        let (rest, look) = (s * (0.3 + 0.7 * dice(k + 8)), -s * PI / 2.0 + s * 0.45);
        let size = 1.35 + 0.35 * dice(k + 21);
        kids.push(kit.commands.spawn((Mesh3d(mesh), MeshMaterial3d(toy), Transform::from_translation(at).with_rotation(Quat::from_rotation_y(rest)).with_scale(Vec3::splat(size)), Doll { rest, look })).id());
    }
    for k in 0..7usize {
        let mut b = Geo::new();
        let c = PLAYER_COLORS[(k * 3) % 8];
        b.tex(Tex::Plain).capsule(Vec3::Z * -0.09, Vec3::Z * 0.09, 0.025, 0.025, COAL);
        for s in [-1.0f32, 1.0] {
            b.tex(Tex::Cloth).ellipsoid_res(Vec3::new(s * 0.14, 0.05, 0.04), Vec3::new(0.14, 0.02, 0.1), c, 10, 6).ellipsoid_res(Vec3::new(s * 0.1, 0.04, -0.09), Vec3::new(0.09, 0.02, 0.07), lighten(c, 0.3), 10, 6);
        }
        let at = Vec3::new((HALF + 0.6 + dice(k + 40)) * if k % 2 == 0 { 1.0 } else { -1.0 }, 1.9 + 0.8 * dice(k), START - 3.0 - 6.0 * k as f32);
        let e = kit.toy(b, Transform::from_translation(at).with_scale(Vec3::splat(1.2)).with_rotation(Quat::from_rotation_x(0.6)));
        kit.commands.entity(e).insert(Bob { base: at, amp: 0.45, speed: 2.2 + dice(k), phase: k as f32 });
        kids.push(e);
    }
    let e = kit.toy(blimp(hex(0xff9ac2)), xyz(-14.0, 17.0, end - 18.0).with_scale(Vec3::splat(2.0)));
    kit.commands.entity(e).insert(Cross { velocity: Vec3::X * 0.8, limit: 34.0 });
    kids.push(e);
    kids.extend(crate::sky::spawn(kit, hex(0xe4f7ff), hex(0x4aa8f2)));
    kids
}

/// Haz rojo que sale de los ojos y cae sobre la pista.
fn sweep(kit: &mut Kit) -> Entity {
    let mesh = kit.cached("jardin-haz", || {
        let mut g = Geo::new();
        g.surface(30, 8, true, |u, v| {
            let a = -u * TAU;
            let r = 0.4 + 6.4 * v;
            Vec3::new(a.cos() * r, a.sin() * r * 0.55, 34.0 * v)
        }, |p, _| hex(0xff2a36).with_alpha(0.17 * (1.0 - p.z / 34.0).powf(0.7)));
        g
    });
    let m = light_material(kit);
    kit.commands.spawn((Mesh3d(mesh), MeshMaterial3d(m), Transform::from_scale(HIDDEN), NotShadowCaster, Part::Sweep)).id()
}

fn guard_at() -> Vec3 {
    Vec3::new(0.0, 0.15, START - COURSE - 7.0)
}

/// Los ojos, en el mundo.
fn gaze_from() -> Vec3 {
    guard_at() + (Vec3::Y * NECK + EYES) * GIANT
}

/// Sitio de cada uno a esos metros de la salida.
fn lane(i: usize, n: usize, at: f32) -> Vec3 {
    let gap = (11.4 / n as f32).min(2.3);
    Vec3::new(row(n, gap)[i], 0.0, START - at)
}

/// Desde detrás del último; con luz roja se acerca un poco a la cara del robot.
fn view(last: f32, first: f32, red: bool) -> (Vec3, Vec3, f32) {
    let back = START - last;
    let spread = (first - last).min(24.0);
    // Se aparta más cuanto más cerca del guardián está la carrera, para que quepa entero.
    let eye = Vec3::new(0.0, 5.6 + 0.08 * spread, back + 15.0 + 0.25 * spread + 0.24 * last);
    // El encuadre reparte el sitio entre los pies del último y la frente del robot.
    let pitch = |y: f32, z: f32| ((y - eye.y) / (eye.z - z)).atan();
    let tilt = (pitch(0.0, back + 0.4) + pitch(guard_at().y + (NECK + 3.0) * GIANT, guard_at().z)) / 2.0;
    let look = eye + Vec3::new(0.0, tilt.sin(), -tilt.cos()) * 20.0;
    (eye, look, if red { 0.54 } else { 0.57 })
}

/// Con el robot mirando, el jardín se pone de mal humor.
const WATCHED: Look = Look { sun: hex(0xffb0a0), lux: 8_600.0, ambient: hex(0xffb8b4), brightness: 700.0, haze: hex(0xff9a90), fog: (40.0, 200.0), tint: Color::srgb(1.5, 0.78, 0.78), graded: true, reach: 95.0 };

fn setup(mut kit: Kit, session: Res<Session>, lobby: Res<Lobby>, mut rig: ResMut<CameraRig>) {
    let root = scene_root(&mut kit);
    let n = session.len();
    let mut kids = scenery(&mut kit);
    kids.push(robot(&mut kit, Transform::from_translation(guard_at()).with_scale(Vec3::splat(GIANT)), PI));
    kids.push(sweep(&mut kit));
    for i in 0..n {
        let at = Transform::from_translation(lane(i, n, 0.0)).with_rotation(Quat::from_rotation_y(PI));
        let e = player(&mut kit, &session, i, at, Anim::Idle);
        name_over(&mut kit, e, i, &session, 2.25);
        let mut g = Geo::new();
        halo(&mut g, Vec3::ZERO, 0.55, i);
        let h = kit.toy(g, Transform::IDENTITY);
        kit.commands.entity(h).insert(NotShadowCaster);
        kit.adopt(e, &[h]);
        kids.push(e);
    }
    kit.adopt(root, &kids);
    let (eye, look, fov) = view(0.0, 0.0, false);
    rig.cut_to(eye, look, fov);
    kit.commands.insert_resource(Garden { game: Game::new(n), nerves: (0..n).map(|_| Nerve::new(lobby.difficulty)).collect(), head: PI, word: 0, bubble: None, step: 0.0, ended: None });
}

type Parts<'w, 's> = Query<'w, 's, (&'static Part, &'static mut Transform), (Without<Actor>, Without<Doll>)>;

fn play(mut kit: Kit, mut table: Table, mut s: ResMut<Garden>, mut actors: Query<(&Actor, &mut Transform, &mut AvatarAnim)>, mut parts: Parts, mut dolls: Query<(&Doll, &mut Transform), Without<Actor>>) {
    let s = &mut *s;
    let (n, t, dt) = (table.n(), table.t(), table.dt());
    let live = s.ended.is_none();
    if live {
        let hands: Vec<Hand> = (0..n).map(|i| if table.bot(i) { s.nerves[i].hand(&s.game) } else { Hand { shake: table.shaking(i), hold: table.holding(i) } }).collect();
        let ev = s.game.step(&hands, rand::random(), t, dt);
        match ev.light {
            Some(Light::Turning) => {
                sfx(&mut kit.commands, Sfx::Skid);
                for i in (0..n).filter(|i| !table.bot(*i) && s.game.all[*i].done.is_none()) {
                    kit.commands.write_message(Buzz(i, Haptic::Turn));
                }
                say(&mut kit, s, "¡…ya!", hex(0xffc02e));
            }
            Some(Light::Red) => {
                sfx(&mut kit.commands, Sfx::Quake);
                table.rig.shake = 0.08;
                table.mood.want = WATCHED;
                say(&mut kit, s, "¡QUIETOS!", hex(0xff3a45));
            }
            Some(Light::Green) => {
                sfx(&mut kit.commands, Sfx::Go);
                table.mood.want = Look::DAY;
                s.word = 0;
                let level = table.level();
                s.nerves.iter_mut().for_each(|k| *k = Nerve::new(level));
            }
            None => {}
        }
        // «Un… dos… tres…»: el ritmo de la canción chiva cuánto falta.
        if s.game.light == Light::Green {
            let k = (s.game.t / s.game.len * 3.0) as usize + 1;
            if k > s.word && k <= 3 {
                s.word = k;
                sfx(&mut kit.commands, Sfx::Note(k as u8 - 1));
                say(&mut kit, s, ["¡Un…", "dos…", "tres…"][k - 1], hex(0x36c46f));
            }
        }
        for i in ev.caught {
            let at = lane(i, n, s.game.all[i].at) + Vec3::Y;
            zap(&mut kit, at);
            burst(&mut kit, at, hex(0xffd23f), 14, 0.16, 4.0);
            burst(&mut kit, at, hex(0xff5a4a), 10, 0.2, 3.0);
            pop_text(&mut kit, at + Vec3::Y * 1.6, "¡Te vi!", 36.0, accent(i), 1.1);
            sfx(&mut kit.commands, Sfx::Zap);
            sfx(&mut kit.commands, Sfx::Whoosh);
            table.rig.shake = 0.16;
            jolt(&mut kit, i);
        }
        for i in ev.home {
            let time = s.game.all[i].done.unwrap_or(t);
            table.record(i, time);
            hooray(&mut kit, lane(i, n, COURSE) + Vec3::Y * 2.5);
            pop_text(&mut kit, lane(i, n, COURSE) + Vec3::Y * 2.9, &format!("{} s", decimal(time, 1)), 32.0, accent(i), 2.5);
            kit.commands.write_message(Buzz(i, Haptic::Good));
        }
        if s.game.over(t) {
            s.ended = Some(t);
            table.mood.want = Look::DAY;
        }
    }
    let red = live && s.game.light == Light::Red;
    let turning = live && s.game.light == Light::Turning;
    // La cabeza: medio giro mientras avisa y, de golpe, la mirada encima.
    let (goal, speed) = if red { (0.0, 22.0) } else if turning { (PI * 0.42, 6.0) } else { (PI, 9.0) };
    s.head += (goal - s.head) * (1.0 - (-speed * dt).exp());
    let blink = if red { 1.0 + 0.07 * (t * 18.0).sin() } else { 0.0 };
    for (part, mut p) in &mut parts {
        let show = |on: bool, s: f32| if on { Vec3::splat(s) } else { HIDDEN };
        match part {
            Part::Head => {
                p.rotation = Quat::from_rotation_y(s.head) * Quat::from_rotation_z(if red { 0.0 } else { 0.06 * (t * 5.0).sin() }) * Quat::from_rotation_x(if red { 0.16 } else { 0.0 });
            }
            Part::Glare => p.scale = show(red, blink),
            Part::Doze => p.scale = show(!red, 1.0),
            Part::Lamp(l) => p.scale = show(live && *l == s.game.light, if *l == Light::Turning { 1.0 + 0.25 * (t * 26.0).sin() } else { 1.0 }),
            Part::Sweep => {
                let from = gaze_from();
                let side = 4.0 * (s.game.t * 2.1).sin();
                let lead = s.game.all.iter().filter(|r| r.done.is_none()).map(|r| r.at).fold(0.0, f32::max);
                let to = Vec3::new(side, 0.0, START - (lead - 3.0).max(6.0));
                *p = Transform::from_translation(from).looking_at(from * 2.0 - to, Vec3::Y).with_scale(show(red, 1.0));
            }
        }
    }
    for (d, mut p) in &mut dolls {
        let want = Quat::from_rotation_y(if red || turning { d.look } else { d.rest });
        p.rotation = p.rotation.slerp(want, 1.0 - (-7.0 * dt).exp());
    }
    s.step -= dt;
    let dust = s.step <= 0.0;
    if dust {
        s.step = 0.16;
    }
    let ended = s.ended;
    for (a, mut p, mut anim) in &mut actors {
        let i = a.0;
        let r = &s.game.all[i];
        let mut at = lane(i, n, r.at);
        let mut yaw = PI;
        anim.speed = 1.0;
        if let Some(time) = r.done {
            // Tras la meta, media vuelta y a presumir.
            let k = ((t - time) / 0.6).min(1.0);
            at.z -= 1.6 * k;
            yaw = PI * (1.0 - k);
            anim.play(if k < 1.0 { Anim::Run } else { Anim::Party });
        } else if let Some((k, ..)) = r.flight {
            let q = (k / FLIGHT).min(1.0);
            at.y = 11.0 * q * (1.0 - q);
            anim.play(if q < 1.0 { Anim::Tumble } else { Anim::Shock });
        } else if ended.is_some() {
            anim.play(Anim::Sad);
        } else if red {
            // Estatuas: se quedan como les pille.
            if r.caught {
                anim.play(Anim::Fright);
            } else {
                anim.speed = if r.v > 0.5 { 0.6 } else { 0.0 };
            }
        } else if r.v > 0.35 {
            anim.play(Anim::Run);
            anim.speed = (r.v / RUN).clamp(0.45, 1.1);
            if dust && r.v > 2.2 {
                burst(&mut kit, at + Vec3::new(0.0, 0.06, 0.25), hex(0xcfe8a0), 2, 0.09, 1.1);
            }
        } else {
            anim.play(Anim::Idle);
        }
        p.translation = at;
        p.rotation = Quat::from_rotation_y(yaw);
    }
    let racing = s.game.all.iter().filter(|r| r.done.is_none()).map(|r| r.at);
    let (last, first) = racing.fold((COURSE, 0.0f32), |(a, b), v| (a.min(v), b.max(v)));
    let (eye, look, fov) = view(last.min(COURSE - 6.0), first, red);
    table.rig.aim(eye, look, fov);
    table.rig.speed = if red { 5.0 } else { 2.6 };
    let (clock, c) = match s.game.light {
        _ if !live => ("¡Fin!", ""),
        Light::Green => ("¡Luz verde! ¡Corre!", "¡Corre, corre!"),
        Light::Turning => ("¡Ojo, que se gira!", "¡Ojo, que se gira!"),
        Light::Red => ("¡Luz roja! ¡Quietos!", "¡Quieto! Ni respires"),
    };
    table.clock(clock);
    for i in 0..n {
        let r = s.game.all[i].clone();
        let left = COURSE - r.at;
        table.score(i, match r.done {
            Some(d) => format!("{} s", decimal(d, 1)),
            None if r.flight.is_some() => "¡Pillado!".into(),
            None => format!("A {left:.0} m"),
        });
        let text = match r.done {
            Some(_) => "¡Has llegado! Ahora, a presumir",
            None if r.flight.is_some() || (red && r.caught) => "¡Te ha visto! Para atrás",
            None => c,
        };
        let label = table.run.id.info().button.to_string();
        table.pad(i, text, live && r.done.is_none(), Pad::Dash { label, stop: red });
    }
    if s.ended.is_some_and(|e| t > e + 2.4) {
        let o = s.game.outcomes();
        table.run.finish(o);
    }
}

/// Lo que canta el robot, en un bocadillo a su lado.
fn say(kit: &mut Kit, s: &mut Garden, text: &str, c: Color) {
    if let Some(e) = s.bubble.take() {
        kit.commands.entity(e).try_despawn();
    }
    let big = if text.chars().count() > 6 { 52.0 } else { 44.0 };
    let e = crate::ui::world::tag(&mut kit.commands, WorldLabel::point(guard_at() + Vec3::new(9.4, 7.0, 1.0)), text, big, c, Color::WHITE);
    kit.commands.entity(e).insert((SceneRoot, DespawnOnExit(Screen::Minigame)));
    s.bubble = Some(e);
}

/// Dos rayos de los ojos a quien se ha movido.
fn zap(kit: &mut Kit, to: Vec3) {
    let mesh = kit.cached("jardin-rayo", || {
        let mut g = Geo::new();
        g.lathe(Vec3::ZERO, &[(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)], 10, Color::WHITE);
        g
    });
    let m = kit.paint(hex(0xff4a5a), true);
    for x in [-0.62f32, 0.62] {
        let from = gaze_from() + Vec3::X * x * GIANT;
        let d = to - from;
        let at = Transform::from_translation(from).with_rotation(Quat::from_rotation_arc(Vec3::Y, d.normalize_or(Vec3::Y))).with_scale(Vec3::new(0.07, d.length(), 0.07));
        let e = kit.commands.spawn((Mesh3d(mesh.clone()), MeshMaterial3d(m.clone()), at, NotShadowCaster, Ttl(0.28))).id();
        loose(kit, e);
    }
}

pub fn miniature(kit: &mut Kit, kids: &mut Vec<Entity>) -> (Vec3, Vec3, f32, Color) {
    kids.extend(scenery(kit));
    let end = START - COURSE;
    let at = Vec3::new(1.5, 0.1, end - 1.6);
    kids.push(robot(kit, Transform::from_translation(at).with_rotation(Quat::from_rotation_y(-0.12)).with_scale(Vec3::splat(0.98)), 0.0));
    let e = sweep(kit);
    let from = at + (Vec3::Y * NECK + EYES) * 0.98;
    kit.commands.entity(e).insert(Transform::from_translation(from).looking_at(from * 2.0 - Vec3::new(-1.6, 0.0, end + 8.5), Vec3::Y).with_scale(Vec3::new(0.55, 0.55, 0.5)));
    kids.push(e);
    for (i, (x, z, yaw, anim)) in [(-2.5, 6.6, 0.55f32, Anim::Fright), (0.4, 8.0, 0.2, Anim::Run), (3.3, 6.4, -0.5, Anim::Shock)].into_iter().enumerate() {
        kids.push(kit.avatar_playing(&dressed(i, [4, 1, 7][i]), put(x, 0.0, end + z, yaw, 1.05), anim, 0.42 + i as f32));
    }
    (Vec3::new(-0.6, 3.2, end + 17.6), Vec3::new(0.5, 3.3, end), 0.62, hex(0x8fd4ff))
}

#[cfg(test)]
mod tests {
    use super::*;

    const REST: Hand = Hand { shake: 0.0, hold: false };
    const PRESS: Hand = Hand { shake: 0.0, hold: true };

    #[test]
    fn small_tremors_and_quick_reflexes_are_forgiven() {
        let see = |shake: f32, hold: bool, from: f32, secs: f32| {
            let (mut seen, mut t) = (0.0, from);
            let mut hit = false;
            while t < from + secs {
                hit |= spotted(&mut seen, Hand { shake, hold }, t, 0.01);
                t += 0.01;
            }
            hit
        };
        assert!(!see(0.0, true, 0.0, GRACE - 0.02), "soltar a tiempo no cuenta");
        assert!(see(0.0, true, 0.0, GRACE + SURE + 0.05), "seguir pulsando, sí");
        assert!(!see(2.0, false, 0.0, 3.0), "el pulso de la mano");
        assert!(see(9.0, false, GRACE, 0.3), "agitar");
        assert!(!see(9.0, false, GRACE, SURE - 0.03), "un tironcillo suelto");
        // Dos tironcillos separados tampoco se suman.
        let mut seen = 0.0;
        for k in 0..100 {
            let shake = if k % 25 < 8 { 9.0 } else { 0.0 };
            assert!(!spotted(&mut seen, Hand { shake, hold: false }, 1.0, 0.01), "{k}");
        }
    }

    #[test]
    fn shaking_and_holding_run_the_same() {
        assert_eq!(PRESS.effort(), Hand { shake: FULL, hold: false }.effort());
        assert!(REST.effort() == 0.0 && Hand { shake: 2.5, hold: false }.effort() == 0.0);
        assert!(!Hand { shake: 3.0, hold: false }.moving());
        let half = Hand { shake: 8.0, hold: false }.effort();
        assert!((0.3..0.7).contains(&half), "{half}");
    }

    #[test]
    fn moving_on_red_throws_you_back_once() {
        let mut g = Game::new(2);
        let (mut t, mut hits) = (0.0, vec![0; 2]);
        // El primero no suelta nunca; el segundo solo corre en verde.
        while g.round < 2 {
            let b = if g.light == Light::Green { PRESS } else { REST };
            for i in g.step(&[PRESS, b], 0.5, t, 0.02).caught {
                hits[i] += 1;
            }
            t += 0.02;
        }
        assert_eq!(hits, [2, 0], "una vez por luz roja");
        assert!(g.all[1].at > g.all[0].at + BACK * 0.8, "{} {}", g.all[0].at, g.all[1].at);
        // Nadie vuela más allá de la salida.
        assert!(g.all[0].at >= 0.0);
    }

    #[test]
    fn whoever_arrives_first_wins_and_the_rest_by_distance() {
        let mut g = Game::new(4);
        g.all[0].at = 30.0;
        g.all[1].done = Some(25.0);
        g.all[2].at = 35.0;
        g.all[3].done = Some(21.0);
        assert_eq!(g.outcomes().iter().map(|o| o.place).collect::<Vec<_>>(), [4, 2, 3, 1]);
        assert_eq!(g.outcomes()[2].detail, "A 7,0 m de la meta");
        assert!(!g.over(21.0 + LATE - 0.1) && g.over(21.0 + LATE) && Game::new(1).over(LIMIT));
    }

    #[test]
    fn bots_finish_in_time_and_better_ones_sooner() {
        let run = |level| {
            let (mut sum, mut zaps) = (0.0, 0);
            for _ in 0..80 {
                let mut g = Game::new(1);
                let (mut t, mut k) = (0.0, Nerve::new(level));
                while !g.over(t) {
                    let e = g.step(&[k.hand(&g)], rand::random(), t, 0.02);
                    if e.light == Some(Light::Green) {
                        k = Nerve::new(level);
                    }
                    t += 0.02;
                }
                sum += t;
                zaps += g.all[0].zaps;
            }
            (sum / 80.0, zaps)
        };
        let [a, b, c] = [Difficulty::Easy, Difficulty::Medium, Difficulty::Hard].map(run);
        println!("{a:?} {b:?} {c:?}");
        assert!(a.0 > c.0 && a.0 < 42.0 && c.0 > 15.0);
        // Entre los dos mejores hay tan pocos despistes que alguna vez empatan.
        assert!(a.1 > b.1 && a.1 > c.1, "{a:?} {b:?} {c:?}");
    }
}
