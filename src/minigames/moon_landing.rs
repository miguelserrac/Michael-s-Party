//! Aterrizaje lunar: cada módulo cae con su gravedad sobre su plataforma. Hay que centrarse y
//! frenar a tiempo con un depósito que no da para quedarse flotando.

use std::f32::consts::{PI, TAU};

use super::decor::*;
use super::shared::*;
use super::table::*;
use super::*;
use crate::avatar::{Anim, AvatarAnim};
use crate::booth::dressed;
use crate::network::Pad;
use crate::textures::{Tex, wobble};
use crate::ui::world::WorldLabel;

/// Metros de altura y m/s de bajada al empezar.
const START: f32 = 60.0;
const SINK: f32 = 3.0;
/// La gravedad de la Luna, la de verdad, y el empuje.
const GRAVITY: f32 = 1.62;
const THRUST: f32 = 4.6;
/// Segundos de propulsor que caben en el depósito.
const FUEL: f32 = 8.4;
/// Lo más deprisa que aguantan las patas y lo ancha que es la plataforma, del centro al borde.
const SAFE: f32 = 3.0;
const PAD: f32 = 1.35;
/// Empuje de lado, y lo que se frena solo para que se pueda gobernar.
const SIDE: f32 = 4.4;
const DRAG: f32 = 0.55;
const LANE: f32 = 3.5;
/// Las plataformas pares quedan más al fondo.
const BACK: f32 = -3.8;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Touch {
    v: f32,
    off: f32,
    t: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Verdict {
    Landed,
    /// Despacito, pero con las patas fuera: vuelca.
    Missed,
    Crashed,
}

impl Touch {
    fn verdict(&self) -> Verdict {
        if self.v > SAFE {
            Verdict::Crashed
        } else if self.off > PAD {
            Verdict::Missed
        } else {
            Verdict::Landed
        }
    }

    /// De 0 a 100: 60 por la suavidad, 25 por la puntería y 15 por la rapidez.
    fn points(&self) -> f32 {
        if self.verdict() != Verdict::Landed {
            return 0.0;
        }
        let soft = 1.0 - self.v / SAFE;
        let quick = ((22.0 - self.t) / 12.0).clamp(0.0, 1.0);
        60.0 * soft + 25.0 * (1.0 - self.off / PAD) + 15.0 * quick
    }

    /// Para ordenar, menos es mejor: posados, volcados y estrellados, estos según el trompazo.
    fn rank(&self) -> f32 {
        match self.verdict() {
            Verdict::Landed => -self.points().round(),
            Verdict::Missed => 1_000.0 + self.off,
            Verdict::Crashed => 2_000.0 + self.v,
        }
    }
}

/// El módulo, sin escena. `x` se mide desde el centro de su plataforma.
#[derive(Clone, Debug)]
struct Lander {
    x: f32,
    h: f32,
    /// A la derecha y hacia arriba.
    vel: Vec2,
    fuel: f32,
    /// Fuerza con la que arde el propulsor ahora mismo, de 0 a 1.
    power: f32,
    touch: Option<Touch>,
}

impl Lander {
    fn new(x: f32, vx: f32) -> Self {
        Self { x, h: START, vel: Vec2::new(vx, -SINK), fuel: FUEL, power: 0.0, touch: None }
    }

    fn step(&mut self, tilt: f32, burn: bool, t: f32, dt: f32) {
        if self.touch.is_some() {
            self.power = 0.0;
            return;
        }
        let on = burn && self.fuel > 0.0;
        self.power += (f32::from(on) - self.power) * (1.0 - (-14.0 * dt).exp());
        if on {
            self.fuel = (self.fuel - dt).max(0.0);
        }
        self.vel.x += (tilt.clamp(-1.0, 1.0) * SIDE - self.vel.x * DRAG) * dt;
        self.vel.y += (self.power * THRUST - GRAVITY) * dt;
        self.x += self.vel.x * dt;
        self.h += self.vel.y * dt;
        if self.x.abs() > LANE {
            (self.x, self.vel.x) = (self.x.clamp(-LANE, LANE), 0.0);
        }
        // Nadie se vuelve a casa: por arriba también hay tope.
        if self.h > START + 2.0 {
            (self.h, self.vel.y) = (START + 2.0, self.vel.y.min(0.0));
        }
        if self.h <= 0.0 {
            self.touch = Some(Touch { v: -self.vel.y, off: self.x.abs(), t });
            (self.h, self.vel, self.power) = (0.0, Vec2::ZERO, 0.0);
        }
    }

    /// Cuánto se acerca a no poder frenar ya: por debajo de 0,7 va bien y por encima de 1, ay.
    fn danger(&self) -> f32 {
        -self.vel.y / top_speed(SAFE, self.h, 0.8)
    }
}

/// Lo más deprisa que se puede ir a esa altura para llegar abajo a `touch`, frenando a `effort`.
fn top_speed(touch: f32, h: f32, effort: f32) -> f32 {
    (touch * touch + 2.0 * (THRUST - GRAVITY) * effort * h.max(0.0)).sqrt()
}

/// Lo fino que hila cada CPU: a cuánto quiere posarse, dónde y lo que apura la frenada.
#[derive(Clone, Copy, Debug)]
struct Pilot {
    touch: f32,
    aim: f32,
    effort: f32,
    burning: bool,
}

impl Pilot {
    fn new(level: Difficulty) -> Self {
        let (mean, sd, aim) = by_level(level, [(2.2, 0.75, 0.62), (1.5, 0.5, 0.4), (0.95, 0.3, 0.2)]);
        Self { touch: gauss(mean, sd).max(0.35), aim: gauss(0.0, aim), effort: by_level(level, [0.45, 0.58, 0.72]) + 0.08 * rand::random::<f32>(), burning: false }
    }

    fn fly(&mut self, m: &Lander) -> (f32, bool) {
        let want = top_speed(self.touch, m.h, self.effort);
        let v = -m.vel.y;
        self.burning = v > want * if self.burning { 0.93 } else { 1.03 };
        (((self.aim - m.x) * 0.8 - m.vel.x * 1.0).clamp(-1.0, 1.0), self.burning)
    }
}

fn spot(i: usize, n: usize) -> Vec3 {
    Vec3::new(row(n, LANE)[i], 0.0, if i.is_multiple_of(2) { 0.0 } else { BACK })
}

#[derive(Resource)]
struct Descent {
    all: Vec<Lander>,
    pilots: Vec<Pilot>,
    lean: Vec<f32>,
    /// Lo que falta para otro soplo de polvo y para otro petardazo de motor.
    puff: f32,
    pop: Vec<f32>,
    warned: Vec<bool>,
    ended: Option<f32>,
}

#[derive(Component, Clone, Copy)]
struct Module(usize);
#[derive(Component)]
struct Plume(usize);
#[derive(Component)]
struct Canopy(usize);
/// Velocidad y depósito, sobre cada módulo.
#[derive(Component)]
struct Speedo(usize);
#[derive(Component)]
struct Tank(usize);

pub fn plugin(app: &mut App) {
    install(app, MinigameId::MoonLanding, setup, play);
}

// ---------------------------------------------------------------- Modelos

const FOIL: Color = hex(0xe9b44a);
const DUST: Color = hex(0xc4c2cf);

/// Módulo de cuatro patas con cabina para uno. La cúpula va aparte.
fn lander(c: Color) -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Metal);
    // Tobera y barriga forrada de papel dorado.
    g.lathe(Vec3::ZERO, &[(0.34, 0.2), (0.28, 0.34), (0.15, 0.56)], 20, hex(0x5a5866));
    g.lathe(Vec3::ZERO, &[(0.15, 0.56), (0.26, 0.34), (0.31, 0.2)], 20, hex(0x2c2a36));
    g.tex(Tex::Cloth).lathe(Vec3::ZERO, &[(0.0, 0.52), (0.6, 0.52), (0.74, 0.66), (0.74, 0.96), (0.62, 1.08), (0.0, 1.08)], 8, FOIL);
    for k in 0..8 {
        let q = Quat::from_rotation_y((k as f32 + 0.5) * TAU / 8.0);
        g.tex(Tex::Metal).block_q(q * Vec3::new(0.0, 0.81, 0.69), q, Vec3::new(0.17, 0.1, 0.03), if k % 2 == 0 { c } else { darken(FOIL, 0.18) });
    }
    // Collar del color de cada cual y asiento.
    g.tex(Tex::Plain).torus(Vec3::Y * 1.1, 0.66, 0.085, c);
    g.tex(Tex::Velvet).cylinder(Vec3::Y * 1.06, 0.58, 0.08, 0.03, darken(c, 0.35));
    g.rounded_box(Vec3::new(0.0, 1.42, -0.4), Vec3::new(0.26, 0.36, 0.07), 0.06, darken(c, 0.2));
    for k in 0..4 {
        let q = Quat::from_rotation_y((k as f32 + 0.5) * TAU / 4.0);
        g.tex(Tex::Metal).capsule(q * Vec3::new(0.0, 0.95, 0.66), q * Vec3::new(0.0, 0.1, 1.12), 0.05, 0.045, hex(0xd9dce6));
        for s in [-1.0f32, 1.0] {
            g.capsule(q * Vec3::new(s * 0.3, 0.6, 0.6), q * Vec3::new(0.0, 0.32, 1.0), 0.03, 0.03, hex(0xb4b8c6));
        }
        g.tex(Tex::Plain).ellipsoid_res(q * Vec3::new(0.0, 0.06, 1.14), Vec3::new(0.22, 0.06, 0.22), c, 16, 8);
    }
    // Chorritos de los lados, antena y un piloto.
    for s in [-1.0f32, 1.0] {
        g.tex(Tex::Metal).rounded_box(Vec3::new(s * 0.86, 1.02, 0.0), Vec3::new(0.1, 0.12, 0.12), 0.03, hex(0xe8ebf4));
        g.capsule(Vec3::new(s * 0.95, 1.02, 0.0), Vec3::new(s * 1.06, 1.02, 0.0), 0.05, 0.08, hex(0x6a6878));
    }
    g.capsule(Vec3::new(-0.5, 1.1, -0.45), Vec3::new(-0.56, 2.0, -0.5), 0.022, 0.016, hex(0xd9dce6));
    g.tex(Tex::Lamp).ball(Vec3::new(-0.56, 2.05, -0.5), 0.065, hex(0xff5a4a));
    g
}

fn canopy(kit: &mut Kit) -> Entity {
    let m = kit.material("cabina", hex(0xbfe6ff), |c| StandardMaterial { base_color: c.with_alpha(0.2), alpha_mode: AlphaMode::Blend, perceptual_roughness: 0.3, reflectance: 0.35, ..default() });
    let mesh = kit.cached("luna-cabina", || {
        let mut g = Geo::new();
        g.lathe(Vec3::Y * 1.12, &[(0.66, 0.0), (0.74, 0.16), (0.75, 0.36), (0.68, 0.58), (0.54, 0.78), (0.33, 0.92), (0.0, 0.98)], 30, Color::WHITE);
        g
    });
    kit.commands.spawn((Mesh3d(mesh), MeshMaterial3d(m), Transform::IDENTITY, NotShadowCaster)).id()
}

/// Chorro del propulsor, hacia abajo desde el origen.
fn plume(kit: &mut Kit) -> Entity {
    let mesh = kit.cached("luna-chorro", || {
        let mut g = Geo::new();
        for (r, h, c) in [(0.25f32, 1.9f32, hex(0xff7a1f)), (0.18, 1.35, hex(0xffc23a)), (0.1, 0.85, hex(0xfff8dc))] {
            g.lathe(Vec3::Z * (0.27 - r), &[(0.0, -h), (r * 0.55, -h * 0.62), (r, -h * 0.25), (r * 0.8, 0.0)], 16, c);
        }
        g
    });
    let glow = kit.mats.glow.clone();
    kit.commands.spawn((Mesh3d(mesh), MeshMaterial3d(glow), Transform::from_scale(HIDDEN), NotShadowCaster)).id()
}

/// Plataforma con su diana y sus balizas.
fn pad(g: &mut Geo, at: Vec3, i: usize) {
    let c = PLAYER_COLORS[i];
    let r = PAD + 0.32;
    g.tex(Tex::Concrete).lathe(at, &[(r + 0.22, -0.3), (r + 0.1, 0.05), (r, 0.1), (0.0, 0.1)], 40, hex(0x6d6b80));
    g.tex(Tex::Plain).lathe(at, &[(r, 0.115), (r - 0.2, 0.115)], 40, c);
    g.lathe(at, &[(0.92, 0.115), (0.76, 0.115)], 36, Color::WHITE);
    g.lathe(at, &[(0.42, 0.115), (0.0, 0.115)], 30, lighten(c, 0.15));
    for k in 0..4 {
        let q = Quat::from_rotation_y(k as f32 * PI / 2.0);
        g.block_q(at + q * Vec3::new(0.0, 0.11, 1.13), q, Vec3::new(0.07, 0.012, 0.16), Color::WHITE);
    }
    for k in 0..10 {
        let p = (Vec2::from_angle((k as f32 + 0.5) * TAU / 10.0) * (r + 0.05)).extend(0.0);
        g.tex(Tex::Lamp).ball(at + Vec3::new(p.x, 0.13, p.y), 0.07, lighten(c, 0.35));
    }
}

// ---------------------------------------------------------------- Decorado

/// Cráteres: centro, radio y hondura.
fn craters() -> Vec<(Vec2, f32, f32)> {
    let mut all = vec![
        (Vec2::new(-21.0, -17.0), 7.5, 2.4), (Vec2::new(23.0, -25.0), 9.5, 3.0), (Vec2::new(3.0, -31.0), 8.0, 2.5), (Vec2::new(-34.0, -42.0), 13.0, 3.8),
        (Vec2::new(8.4, 6.6), 2.3, 0.7), (Vec2::new(-8.0, 7.2), 2.9, 0.9), (Vec2::new(0.8, 7.4), 1.3, 0.4), (Vec2::new(-2.6, 5.4), 0.8, 0.22), (Vec2::new(15.5, 4.0), 2.2, 0.6), (Vec2::new(36.0, -9.0), 6.0, 1.9), (Vec2::new(-37.0, -5.0), 7.0, 2.0),
    ];
    all.extend((0..70usize).filter_map(|k| {
        let p = Vec2::from_angle(dice(k + 300) * TAU) * (13.0 + 85.0 * dice(k + 410).powf(0.8));
        // Ni sobre las plataformas ni donde está la base.
        (p.x.abs() > 19.0 || p.y < -14.0 || p.y > 6.0).then(|| (p, 1.0 + 3.6 * dice(k + 520).powi(2), 0.5 + 0.6 * dice(k + 77)))
    }));
    all
}

/// Relieve de la Luna, llano donde se aterriza y cada vez más redondo a lo lejos.
fn relief(p: Vec2, craters: &[(Vec2, f32, f32)]) -> f32 {
    let edge = (Vec2::new(p.x.abs() - 16.0, (p.y + 1.5).abs() - 6.0).max(Vec2::ZERO).length() / 7.0).clamp(0.0, 1.0);
    let mut y = -p.length_squared() / 900.0 + (0.9 * wobble(p * 2.6, 4) + 0.12 * (p.x * 0.7).sin() * (p.y * 0.8).cos()) * edge;
    for (c, r, deep) in craters {
        let d = p.distance(*c) / r;
        if d < 1.8 {
            // Cuenco con el borde levantado.
            let bowl = if d < 1.0 { (d * d - 1.0) * deep } else { 0.0 };
            y += bowl + 0.42 * deep * (-((d - 1.0) * 4.2).powi(2)).exp();
        }
    }
    y - 0.06
}

fn moonscape(g: &mut Geo, spots: &[Vec3]) {
    let holes = craters();
    // Luz rasante pintada: con el sol tan alto, los cráteres quedarían planos.
    let light = Vec3::new(-0.72, 0.42, 0.55).normalize();
    g.tex(Tex::Snow).surface(168, 84, true, |u, v| {
        let (a, d) = (-u * TAU, (1.0 - v).powf(1.55) * 125.0);
        let p = Vec2::from_angle(a) * d;
        Vec3::new(p.x, relief(p, &holes), p.y)
    }, |p, n| {
        let k = (n.dot(light) * 1.5 - 0.18).clamp(0.0, 1.0);
        let c = mix(hex(0x5b597c), hex(0xd8d4dc), k);
        // Rastro de chamusquina bajo cada plataforma.
        let burnt = spots.iter().map(|s| (1.0 - s.distance(p) / 3.4).max(0.0)).fold(0.0, f32::max);
        darken(c, 0.3 * burnt)
    });
    // Cordillera en el horizonte.
    g.tex(Tex::Rock).surface(150, 7, true, |u, v| {
        let a = -u * TAU;
        let peak = 5.0 + 6.0 * (a * 5.0).sin().abs() + 5.0 * (a * 11.0 + 1.0).sin().abs() + 2.4 * (a * 29.0).sin().abs();
        let d = 124.0 - 30.0 * (1.0 - v);
        Vec3::new(a.cos() * d, -19.0 + (peak + 9.0) * v.powf(0.8), a.sin() * d)
    }, |_, n| mix(hex(0x55547c), hex(0xc6c3d6), (n.dot(light) * 1.4).clamp(0.0, 1.0)));
}

/// La Tierra, con sus mares, sus nubes y su noche.
fn earth(kit: &mut Kit, at: Vec3, r: f32) -> Vec<Entity> {
    let mesh = kit.cached("luna-tierra", || {
        let sun = Vec3::new(-0.62, 0.45, 0.64).normalize();
        let mut g = Geo::new();
        g.surface(120, 70, true, |u, v| sphere_dir(u, v), |p, _| {
            let map = Vec2::new(p.z.atan2(p.x) * 7.0, p.y.asin() * 9.0);
            // Sin costura: cerca de ella se mezcla con el otro lado.
            let land = wobble(map + Vec2::new(30.0, 40.0), 9) + 0.5 * wobble(map * 2.7 + Vec2::splat(90.0), 21);
            let cloud = wobble(Vec2::new(map.x * 1.5 + p.y * 9.0, map.y * 3.4) + Vec2::splat(60.0), 33) + 0.4 * wobble(map * 5.0 + Vec2::splat(200.0), 5);
            let sea = mix(hex(0x1258c8), hex(0x3fa4f2), (p.y * 0.5 + 0.5).clamp(0.0, 1.0));
            let mut c = if land > 0.1 { mix(hex(0x3f9a48), hex(0xd2b877), ((land - 0.1) * 3.0).clamp(0.0, 1.0)) } else { mix(sea, hex(0x59c8f0), ((land + 0.08) * 7.0).clamp(0.0, 1.0)) };
            if p.y.abs() > 0.86 {
                c = Color::WHITE;
            }
            c = mix(c, Color::WHITE, ((cloud - 0.14) * 5.0).clamp(0.0, 0.92));
            mix(hex(0x0a1236), c, (p.dot(sun) * 1.7 + 0.42).clamp(0.0, 1.0))
        });
        g
    });
    let glow = kit.mats.glow.clone();
    let ball = kit.commands.spawn((Mesh3d(mesh), MeshMaterial3d(glow), Transform::from_translation(at).with_scale(Vec3::splat(r)).with_rotation(Quat::from_rotation_z(0.35)), NotShadowCaster)).id();
    // El halo de la atmósfera, siempre de cara.
    let mut h = Geo::new();
    h.surface(60, 6, true, |u, v| (Vec2::from_angle(u * TAU) * (0.94 + 0.32 * v)).extend(0.0), |p, _| {
        let k = 1.0 - (p.truncate().length() - 0.94) / 0.32;
        let side = 0.62 + 0.38 * p.truncate().normalize_or_zero().dot(Vec2::new(-0.8, 0.6));
        hex(0x5ab8ff).with_alpha((0.75 * k * k * side).clamp(0.0, 1.0))
    });
    let light = light_material(kit);
    let halo = kit.geo(h, &light, Transform::from_translation(at).with_scale(Vec3::splat(r)).looking_to(at.with_y(0.0).normalize_or(Vec3::NEG_Z), Vec3::Y));
    kit.commands.entity(halo).insert(NotShadowCaster);
    vec![ball, halo]
}

/// Estrellas de tres tamaños y la banda de la galaxia, en una sola malla.
fn stars(kit: &mut Kit, r: f32) -> Entity {
    let mesh = kit.cached_kind("luna-estrellas", r as usize, || {
        let mut g = Geo::new();
        for k in 0..1700usize {
            let band = k % 3 == 0;
            let a = dice(k + 1000) * TAU;
            let y = if band { 0.42 + 0.3 * a.sin() + 0.16 * (dice(k + 2000) - 0.5) } else { dice(k + 2000) * 1.08 - 0.12 };
            let d = Vec3::new(a.cos(), y, a.sin()).normalize();
            let size = r * if band { 0.0011 } else { [0.0014, 0.0018, 0.0034][if k.is_multiple_of(13) { 2 } else { k % 2 }] };
            let (x, up) = d.any_orthonormal_pair();
            let c = [hex(0xffffff), hex(0xbcd4ff), hex(0xffe3b8), hex(0xffc9d8)][(dice(k + 9) * 4.0) as usize % 4].with_alpha(if band { 0.5 } else { 0.95 });
            let rim: Vec<Vec3> = (0..6).map(|q| { let v = Vec2::from_angle(q as f32 * TAU / 6.0) * size; d * r + x * v.x + up * v.y }).collect();
            g.fan(d * r, &rim, |_| -d, c);
        }
        g
    });
    let m = light_material(kit);
    kit.commands.spawn((Mesh3d(mesh), MeshMaterial3d(m), Transform::IDENTITY, NotShadowCaster)).id()
}

/// Pedrusco gris, con sus caras y sus picaduras.
fn boulder(c: Color, seed: f32) -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Snow).surface(22, 14, true, |u, v| {
        let d = sphere_dir(u, v);
        let cut = (0..7).fold(1.0f32, |m, k| {
            let k = k as f32;
            let n = Vec3::new((k * 2.4 + seed).cos(), 0.5 * (k * 1.7 + seed).sin(), (k * 2.4 + seed).sin()).normalize();
            m.min((0.8 + 0.1 * (k * 3.1 + seed).sin()) / d.dot(n).max(0.05))
        });
        let dent = (0..4).map(|k| { let k = k as f32; let n = Vec3::new((k * 1.9 + seed * 2.0).sin(), (k * 1.3 + seed).cos() * 0.7, (k * 2.7 + seed).cos()).normalize(); 0.13 * (1.0 - d.distance(n) / 0.42).max(0.0) }).sum::<f32>();
        d * Vec3::new(0.42, 0.36, 0.38) * (cut - dent)
    }, |_, n| mix(darken(c, 0.3), lighten(c, 0.3), n.y * 0.5 + 0.5));
    g
}

/// Base lunar: iglús presurizados, pasillos, paneles, antena y un cohete.
fn outpost(g: &mut Geo) {
    let white = hex(0xe9ebf4);
    for (k, (x, z, r)) in [(-14.5f32, -13.0f32, 2.9f32), (-20.5, -9.0, 2.0), (15.5, -13.5, 2.5)].into_iter().enumerate() {
        let c = [CORAL_DOME, SKY, MINT][k];
        g.tex(Tex::Metal).lathe(Vec3::new(x, -0.9, z), &[(r * 1.08, 0.0), (r * 1.06, 1.1), (r, 1.25)], 32, hex(0xa8abc0));
        g.tex(Tex::Plain).surface(32, 10, true, |u, v| {
            let (a, b) = (-u * TAU, v * PI / 2.0);
            Vec3::new(x + a.cos() * b.cos() * r, 0.35 + b.sin() * r * 0.86, z + a.sin() * b.cos() * r)
        }, |_, _| white);
        g.torus(Vec3::new(x, 0.4, z), r, 0.1, c);
        g.torus(Vec3::new(x, 0.35 + r * 0.61, z), r * 0.71, 0.06, c);
        for q in 0..5 {
            let a = PI * (0.12 + 0.19 * q as f32);
            let d = Vec3::new(a.cos(), 0.0, a.sin());
            g.tex(Tex::Metal).ellipsoid_res(Vec3::new(x, 1.15, z) + d * r * 0.93, Vec3::splat(0.36), hex(0x77788e), 14, 9);
            g.tex(Tex::Lamp).ellipsoid_res(Vec3::new(x, 1.15, z) + d * (r * 0.93 + 0.14), Vec3::splat(0.27), hex(0xffd27a), 12, 8);
        }
        g.tex(Tex::Metal).capsule(Vec3::new(x, 0.3 + r * 0.86, z), Vec3::new(x, 1.5 + r * 0.86, z), 0.05, 0.03, white);
        g.tex(Tex::Lamp).ball(Vec3::new(x, 1.55 + r * 0.86, z), 0.11, hex(0xff5a4a));
    }
    // Pasillo entre los dos iglús, con sus aros.
    let (a, b) = (Vec3::new(-16.6, 0.3, -11.6), Vec3::new(-19.2, 0.3, -9.9));
    g.tex(Tex::Plain).capsule(a, b, 0.75, 0.75, white);
    // Paneles solares al sol.
    for k in 0..4 {
        let at = Vec3::new(19.8 + k as f32 * 2.1, 0.0, -9.5 + 1.2 * k as f32);
        let q = Quat::from_rotation_y(-0.5) * Quat::from_rotation_x(-0.75);
        g.tex(Tex::Metal).capsule(at - Vec3::Y, at + Vec3::Y * 1.3, 0.07, 0.06, hex(0xb4b8c6));
        g.block_q(at + Vec3::Y * 1.4, q, Vec3::new(0.95, 0.05, 0.7), white);
        for (i, j) in [(-1.0f32, -1.0f32), (0.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (0.0, 1.0), (1.0, 1.0)] {
            g.tex(Tex::Tiles).block_q(at + Vec3::Y * 1.4 + q * Vec3::new(i * 0.59, 0.05, j * 0.32), q, Vec3::new(0.26, 0.02, 0.27), hex(0x2f62c8));
        }
    }
    // Antena parabólica mirando a casa.
    let at = Vec3::new(9.8, 0.0, -15.0);
    g.tex(Tex::Metal).lathe(at, &[(0.7, -0.6), (0.5, 0.3), (0.16, 0.6), (0.14, 2.2), (0.0, 2.3)], 18, hex(0xb4b8c6));
    let mut dish = Geo::new();
    dish.tex(Tex::Plain).lathe(Vec3::ZERO, &[(0.0, 0.0), (0.7, 0.14), (1.25, 0.46), (1.62, 0.92)], 30, white);
    dish.lathe(Vec3::ZERO, &[(1.62, 0.95), (1.25, 0.52), (0.7, 0.2), (0.0, 0.06)], 30, hex(0xc9cddd));
    dish.tex(Tex::Metal).capsule(Vec3::ZERO, Vec3::Y * 1.3, 0.04, 0.04, hex(0x8a8ca2));
    dish.tex(Tex::Lamp).ball(Vec3::Y * 1.35, 0.13, hex(0xff9a4a));
    g.append(&dish, Transform::from_translation(at + Vec3::Y * 2.4).with_rotation(Quat::from_rotation_y(-0.5) * Quat::from_rotation_x(0.75)));
    // El cohete de vuelta, por si acaso.
    let at = Vec3::new(-7.5, -0.4, -21.0);
    g.tex(Tex::Plain).lathe(at, &[(0.6, 0.8), (1.05, 1.6), (1.25, 3.4), (1.12, 5.4), (0.72, 7.0), (0.0, 8.3)], 28, white);
    g.lathe(at, &[(1.135, 5.4), (0.74, 7.02), (0.0, 8.36)], 28, hex(0xf0535a));
    g.torus(at + Vec3::Y * 2.2, 1.17, 0.08, hex(0xf0535a));
    g.tex(Tex::Lamp).ellipsoid_res(at + Vec3::new(0.0, 4.4, 1.08), Vec3::new(0.34, 0.34, 0.16), hex(0x9fe4ff), 14, 9);
    for k in 0..3 {
        g.tex(Tex::Plain).prism(&[Vec2::new(0.9, 2.6), Vec2::new(2.1, 0.7), Vec2::new(2.1, -0.1), Vec2::new(0.7, 1.0)], 0.14, Transform::from_translation(at).with_rotation(Quat::from_rotation_y(0.5 + k as f32 * TAU / 3.0)), hex(0xf0535a));
    }
}

const CORAL_DOME: Color = hex(0xff7a6a);

/// Todoterreno lunar, de cara a +X.
fn rover() -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Metal).rounded_box(Vec3::new(0.0, 0.62, 0.0), Vec3::new(1.0, 0.1, 0.5), 0.06, hex(0xe9ebf4));
    g.tex(Tex::Cloth).rounded_box(Vec3::new(-0.72, 0.9, 0.0), Vec3::new(0.24, 0.2, 0.42), 0.05, FOIL);
    for z in [-0.24f32, 0.24] {
        g.tex(Tex::Velvet).rounded_box(Vec3::new(0.0, 0.82, z), Vec3::new(0.2, 0.06, 0.18), 0.05, hex(0xf0535a));
        g.rounded_box(Vec3::new(-0.2, 1.05, z), Vec3::new(0.05, 0.26, 0.18), 0.04, hex(0xf0535a));
    }
    for (x, z) in [(-0.7f32, -0.62f32), (0.7, -0.62), (-0.7, 0.62), (0.7, 0.62)] {
        g.tex(Tex::Metal).cylinder_z(Vec3::new(x, 0.34, z), 0.34, 0.12, hex(0x4a4858));
        g.cylinder_z(Vec3::new(x, 0.34, z), 0.18, 0.14, hex(0xd9dce6));
    }
    g.capsule(Vec3::new(0.7, 0.7, 0.0), Vec3::new(0.8, 1.7, 0.0), 0.03, 0.03, hex(0xd9dce6));
    g.tex(Tex::Plain).lathe(Vec3::new(0.8, 1.7, 0.0), &[(0.0, 0.0), (0.3, 0.1), (0.42, 0.26)], 20, hex(0xe9ebf4));
    g.lathe(Vec3::new(0.8, 1.7, 0.0), &[(0.42, 0.27), (0.3, 0.13), (0.0, 0.04)], 20, hex(0xc9cddd));
    g.tex(Tex::Lamp).ball(Vec3::new(1.02, 0.66, 0.3), 0.09, hex(0xfff0b0)).ball(Vec3::new(1.02, 0.66, -0.3), 0.09, hex(0xfff0b0));
    g
}

fn satellite() -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Cloth).rounded_box(Vec3::ZERO, Vec3::new(0.55, 0.6, 0.55), 0.08, FOIL);
    for s in [-1.0f32, 1.0] {
        g.tex(Tex::Metal).capsule(Vec3::X * s * 0.5, Vec3::X * s * 1.0, 0.05, 0.05, hex(0xd9dce6));
        g.block(Vec3::X * s * 2.0, Vec3::new(1.02, 0.52, 0.04), hex(0xe9ebf4));
        for k in 0..3 {
            g.tex(Tex::Tiles).block(Vec3::new(s * (1.34 + 0.66 * k as f32), 0.0, 0.03), Vec3::new(0.29, 0.44, 0.03), hex(0x2f62c8));
        }
    }
    g.tex(Tex::Plain).lathe(Vec3::Y * 0.6, &[(0.0, 0.0), (0.35, 0.1), (0.5, 0.3)], 20, hex(0xe9ebf4));
    g.lathe(Vec3::Y * 0.6, &[(0.5, 0.31), (0.35, 0.13), (0.0, 0.05)], 20, hex(0xc9cddd));
    g
}

/// Todo lo que no juega. `spots` son las plataformas.
fn scenery(kit: &mut Kit, spots: &[Vec3]) -> Vec<Entity> {
    let holes = craters();
    let mut g = Geo::new();
    moonscape(&mut g, spots);
    outpost(&mut g);
    spots.iter().enumerate().for_each(|(i, s)| pad(&mut g, *s, i));
    let floor = |x: f32, z: f32| relief(Vec2::new(x, z), &holes);
    for k in 0..46usize {
        let p = Vec2::new(-34.0 + 68.0 * dice(k + 31), 10.0 - 44.0 * dice(k + 61));
        if p.y.abs() < 6.0 + 1.0 && p.x.abs() < 17.0 {
            continue;
        }
        let s = 0.7 + 2.4 * dice(k + 5).powi(3) + 0.5 * dice(k);
        g.append(&boulder(mix(hex(0xb9b6cc), hex(0x8b88a6), dice(k + 2)), k as f32), put(p.x, floor(p.x, p.y) + 0.12 * s, p.y, k as f32, s));
    }
    g.append(&flag(hex(0xff5aa5), 2.6), put(-10.2, floor(-10.2, -8.6), -8.6, 0.2, 1.25));
    g.append(&penguin(PINK), put(-9.0, floor(-9.0, -8.2), -8.2, 0.5, 0.9));
    let mut kids = vec![kit.toy(g, Transform::IDENTITY), crate::sky::dome(kit, hex(0x4a4fa8), hex(0x090b20)), stars(kit, 210.0)];
    kids.extend(earth(kit, Vec3::new(-62.0, 34.0, -150.0), 22.0));
    // Un todoterreno de paseo por delante de la base.
    let r = kit.toy(rover(), xyz(4.0, floor(0.0, -10.5) + 0.05, -10.6).with_scale(Vec3::splat(1.25)));
    kit.commands.entity(r).insert(Cross { velocity: Vec3::X * 1.3, limit: 13.0 });
    kids.push(r);
    // Cosas a la deriva: dan la altura mientras se baja.
    let drifting: [(Geo, Vec3, f32); 5] = [
        (satellite(), Vec3::new(-13.0, 45.0, -13.0), 1.2),
        (teddy(OAK), Vec3::new(12.0, 30.0, -9.0), 1.5),
        (boulder(hex(0xa9a4c4), 3.0), Vec3::new(15.0, 54.0, -15.0), 5.0),
        (boulder(hex(0xb8a8b8), 8.0), Vec3::new(-16.0, 23.0, -16.0), 3.6),
        (boulder(hex(0x9a94b8), 5.0), Vec3::new(19.0, 13.0, -22.0), 6.0),
    ];
    for (k, (g, at, s)) in drifting.into_iter().enumerate() {
        let e = kit.toy(g, Transform::from_translation(at).with_scale(Vec3::splat(s)).with_rotation(Quat::from_rotation_z(0.4 - 0.3 * k as f32)));
        kit.commands.entity(e).insert(Spin(Vec3::new(0.1, 0.22, 0.06) * if k % 2 == 0 { 1.0 } else { -1.3 }));
        kids.push(e);
    }
    kids
}

/// Columna de luz que marca desde lo alto dónde está tu plataforma.
fn beacon(kit: &mut Kit, at: Vec3, c: Color, h: f32) -> Entity {
    let mut g = Geo::new();
    g.surface(28, 10, true, |u, v| {
        let a = -u * TAU;
        Vec3::new(a.cos() * (PAD + 0.1), v * h, a.sin() * (PAD + 0.1))
    }, |p, _| mix(c, Color::WHITE, 0.15).with_alpha(0.012 * (1.0 - 0.7 * p.y / h)));
    // Un aro cada 10 metros: se ve la calle entera sin tapar nada.
    for k in 1..=(h / 10.0) as usize {
        g.lathe(Vec3::Y * 10.0 * k as f32, &[(PAD + 0.14, 0.0), (PAD, 0.0)], 32, c.with_alpha(0.5));
    }
    let m = light_material(kit);
    let e = kit.geo(g, &m, Transform::from_translation(at));
    kit.commands.entity(e).insert(NotShadowCaster);
    e
}

fn module(kit: &mut Kit, i: usize, at: Transform) -> Entity {
    let e = kit.toy(lander(PLAYER_COLORS[i]), at);
    let top = canopy(kit);
    let fire = plume(kit);
    kit.commands.entity(top).insert(Canopy(i));
    kit.commands.entity(fire).insert(Plume(i));
    kit.adopt(e, &[top, fire]);
    e
}

/// Sitio del piloto dentro del módulo.
fn seat() -> Transform {
    put(0.0, 0.92, -0.06, 0.0, 0.56)
}

// ---------------------------------------------------------------- Partida

fn view(lo: f32, hi: f32, n: usize) -> (Vec3, Vec3, f32) {
    let tan = (0.62f32 / 2.0).tan();
    let wide = (n as f32 * LANE + 5.5) / 2.0 / (tan * 16.0 / 9.0);
    let tall = (hi - lo + 7.0) / 2.0 / tan;
    let far = wide.max(tall).clamp(15.0, 62.0);
    // Los módulos, algo por debajo del centro: arriba van los carteles y el cielo.
    let mid = (lo + hi) / 2.0 + 1.5 + far * 0.075;
    // Desde lo alto se mira más hacia abajo, para que la Luna se vea venir.
    let high = (lo / START).clamp(0.0, 1.0);
    (Vec3::new(0.0, mid + far * (0.1 + 0.33 * high), far * (1.0 - 0.07 * high)), Vec3::new(0.0, mid, -1.5), 0.62)
}

fn setup(mut kit: Kit, session: Res<Session>, lobby: Res<Lobby>, mut rig: ResMut<CameraRig>) {
    let root = scene_root(&mut kit);
    let n = session.len();
    let spots: Vec<Vec3> = (0..n).map(|i| spot(i, n)).collect();
    let mut kids = scenery(&mut kit, &spots);
    // El mismo desvío para todos: aquí no hay calles buenas ni malas.
    let side = if rand::random() { 1.0 } else { -1.0 };
    let (x, vx) = (side * (2.0 + 0.9 * rand::random::<f32>()), side * -0.5 * rand::random::<f32>());
    let all = vec![Lander::new(x, vx); n];
    for (i, s) in spots.iter().enumerate() {
        kids.push(beacon(&mut kit, *s, PLAYER_COLORS[i], START + 8.0));
        let at = *s + Vec3::new(x, START, 0.0);
        let m = module(&mut kit, i, Transform::from_translation(at));
        kit.commands.entity(m).insert(Module(i));
        kids.push(m);
        kids.push(player(&mut kit, &session, i, Transform::from_translation(at) * seat(), Anim::Sit));
        speedo(&mut kit.commands, m, i, &session);
    }
    for k in 1..=5 {
        let at = Vec3::new(-(n as f32 * LANE / 2.0 + 2.6), 10.0 * k as f32, BACK);
        let t = crate::ui::world::tag(&mut kit.commands, WorldLabel::point(at), &format!("{} m", k * 10), 24.0, hex(0xcfd6ff), NIGHT);
        loose(&mut kit, t);
    }
    kit.adopt(root, &kids);
    let (eye, look, fov) = view(START, START, n);
    rig.cut_to(eye, look, fov);
    kit.commands.insert_resource(Descent {
        all,
        pilots: (0..n).map(|_| Pilot::new(lobby.difficulty)).collect(),
        lean: vec![0.0; n],
        puff: 0.0,
        pop: vec![0.0; n],
        warned: vec![false; n],
        ended: None,
    });
}

/// Cartelito que acompaña al módulo: nombre, velocidad y depósito.
fn speedo(commands: &mut Commands, module: Entity, i: usize, session: &Session) {
    let small = session.len() > 5;
    let name = session.name(i);
    let w = if small { 84.0 } else { 108.0 };
    commands
        .spawn((
            Node { position_type: PositionType::Absolute, width: px(w), flex_direction: FlexDirection::Column, padding: UiRect::axes(px(5.0), px(3.0)), border: UiRect::all(px(3.0)), border_radius: BorderRadius::all(px(13.0)), ..centered(Node::default()) },
            BackgroundColor(alpha(NIGHT, 0.8)),
            BorderColor::all(PLAYER_COLORS[i]),
            // Los del fondo, más altos: si no, se pisan con los de delante.
            WorldLabel::over(module, if i.is_multiple_of(2) { 3.0 } else { 4.0 }),
            Visibility::Hidden,
            SceneRoot,
            DespawnOnExit(Screen::Minigame),
        ))
        .with_children(|p| {
            label(p, name, (w * 1.55 / name.chars().count().max(5) as f32).min(18.0), mix(PLAYER_COLORS[i], Color::WHITE, 0.55));
            p.spawn((Text::new(""), bold(if small { 20.0 } else { 23.0 }), TextColor(Color::WHITE), TextLayout::new_with_no_wrap(), Speedo(i)));
            p.spawn((Node { width: percent(100.0), height: px(7.0), border_radius: BorderRadius::all(px(4.0)), ..default() }, BackgroundColor(alpha(Color::WHITE, 0.22)))).with_children(|p| {
                p.spawn((Node { width: percent(100.0), height: percent(100.0), border_radius: BorderRadius::all(px(4.0)), ..default() }, BackgroundColor(FOIL), Tank(i)));
            });
        });
}

/// Verde, ámbar o rojo: ¿aún da tiempo a frenar?
fn heat(danger: f32) -> Color {
    if danger > 1.0 { hex(0xff5a5f) } else if danger > 0.7 { hex(0xffc02e) } else { hex(0x4fe08a) }
}

/// Lo que más prisa corre arreglar.
fn advice(m: &Lander) -> &'static str {
    let ahead = m.x + m.vel.x * 0.9;
    if m.danger() > 0.88 {
        "¡Frena! ¡Mantén el propulsor!"
    } else if ahead < -PAD * 0.75 {
        "Vete hacia la derecha"
    } else if ahead > PAD * 0.75 {
        "Vete hacia la izquierda"
    } else if m.fuel <= 0.0 {
        "¡Sin combustible! Cruza los dedos"
    } else {
        "¡Así, así! Bien centrado"
    }
}

/// Los restos del módulo, cada uno por su lado.
fn wreck(kit: &mut Kit, at: Vec3, i: usize) {
    boom(kit, at + Vec3::Y * 0.6, 0.9);
    burst(kit, at, DUST, 22, 0.3, 4.6);
    let toy = kit.mats.toy.clone();
    let leg = kit.cached("luna-pata", || {
        let mut g = Geo::new();
        g.tex(Tex::Metal).capsule(Vec3::Y * -0.45, Vec3::Y * 0.45, 0.05, 0.045, hex(0xd9dce6));
        g.tex(Tex::Plain).ellipsoid_res(Vec3::Y * -0.5, Vec3::new(0.22, 0.06, 0.22), FOIL, 14, 8);
        g
    });
    let hull = kit.cached_kind("luna-chapa", i, || {
        let mut g = Geo::new();
        g.tex(Tex::Cloth).lathe(Vec3::ZERO, &[(0.0, 0.0), (0.6, 0.0), (0.74, 0.14), (0.74, 0.44), (0.62, 0.56), (0.0, 0.56)], 8, darken(FOIL, 0.2));
        g.tex(Tex::Plain).torus(Vec3::Y * 0.58, 0.66, 0.085, PLAYER_COLORS[i]);
        g
    });
    for k in 0..5usize {
        let a = k as f32 * TAU / 4.0 + 0.6;
        let (mesh, v, floor) = if k == 4 { (hull.clone(), Vec3::new(0.7, 3.2, -0.6), 0.2) } else { (leg.clone(), Vec3::new(a.cos() * 3.0, 4.0 + dice(k), a.sin() * 2.6), 0.08) };
        let e = kit.commands.spawn((Mesh3d(mesh), MeshMaterial3d(toy.clone()), Transform::from_translation(at + Vec3::Y * 0.6), Debris { velocity: v, spin: Vec3::new(5.0, 2.0, 7.0) * (0.4 + 0.3 * k as f32) * if k == 4 { 0.25 } else { 1.0 }, floor: Some(floor) })).id();
        loose(kit, e);
        // Al rato se paran del todo.
        kit.commands.entity(e).insert(Ttl(30.0));
    }
}

type Pilots<'w, 's> = Query<'w, 's, (&'static Actor, &'static mut Transform, &'static mut AvatarAnim), (Without<Module>, Without<Plume>, Without<Canopy>)>;
type Dials<'w, 's> = (Query<'w, 's, (&'static Speedo, &'static mut Text, &'static mut TextColor), Without<Readout>>, Query<'w, 's, (&'static Tank, &'static mut Node, &'static mut BackgroundColor)>);

fn play(
    mut kit: Kit,
    mut table: Table,
    mut s: ResMut<Descent>,
    mut modules: Query<(&Module, &mut Transform, &mut Visibility), Without<Plume>>,
    mut plumes: Query<(&Plume, &mut Transform), Without<Module>>,
    mut tops: Query<(&Canopy, &mut Transform), (Without<Module>, Without<Plume>)>,
    mut actors: Pilots,
    (mut speeds, mut tanks): Dials,
) {
    let s = &mut *s;
    let (n, t, dt) = (table.n(), table.t(), table.dt());
    s.puff -= dt;
    let blow = s.puff <= 0.0;
    if blow {
        s.puff = 0.1;
    }
    for i in 0..n {
        let home = spot(i, n);
        let m = &mut s.all[i];
        if m.touch.is_some() {
            continue;
        }
        let (tilt, burn) = if table.bot(i) { s.pilots[i].fly(m) } else { (table.stick(i).x, table.holding(i)) };
        let lit = m.power > 0.25;
        // A trocitos, para que un tirón de la tele no estrelle a nadie.
        for _ in 0..4 {
            m.step(tilt, burn, t, dt / 4.0);
        }
        s.lean[i] += (-tilt * 0.3 - s.lean[i]) * (1.0 - (-7.0 * dt).exp());
        s.pop[i] -= dt;
        if !lit && m.power > 0.25 && s.pop[i] <= 0.0 {
            s.pop[i] = 0.5;
            sfx(&mut kit.commands, if table.bot(i) { Sfx::Puff } else { Sfx::Rocket });
        }
        if !s.warned[i] && m.fuel < FUEL * 0.22 {
            s.warned[i] = true;
            if !table.bot(i) {
                kit.commands.write_message(Buzz(i, Haptic::Bad));
                sfx(&mut kit.commands, Sfx::Tick);
            }
        }
        // El chorro levanta la polvareda antes de llegar.
        if blow && m.h < 8.0 && m.power > 0.3 {
            burst(&mut kit, home + Vec3::new(m.x, 0.15, 0.4), DUST, 4, 0.12 + 0.02 * (8.0 - m.h), 1.2 + 0.32 * (8.0 - m.h));
        }
        if let Some(touch) = m.touch {
            let at = home + Vec3::new(m.x, 0.1, 0.0);
            let label = at + Vec3::Y * 3.6;
            match touch.verdict() {
                Verdict::Landed => {
                    burst(&mut kit, at, DUST, 26, 0.24, 3.4);
                    let word = if touch.points() >= 75.0 { "¡De libro!" } else if touch.points() >= 50.0 { "¡Posado!" } else { "¡Por los pelos!" };
                    pop_text(&mut kit, label, word, 32.0, accent(i), 1.9);
                    hooray(&mut kit, at + Vec3::Y * 2.0);
                    sfx(&mut kit.commands, Sfx::Land);
                    kit.commands.write_message(Buzz(i, Haptic::Good));
                    table.record(i, touch.v);
                }
                Verdict::Missed => {
                    burst(&mut kit, at, DUST, 20, 0.24, 3.0);
                    pop_text(&mut kit, label, "¡Fuera!", 34.0, accent(i), 1.9);
                    sfx(&mut kit.commands, Sfx::Bad);
                    jolt(&mut kit, i);
                }
                Verdict::Crashed => {
                    wreck(&mut kit, at, i);
                    pop_text(&mut kit, label, "¡Patapum!", 36.0, accent(i), 1.9);
                    table.rig.shake = 0.35;
                    jolt(&mut kit, i);
                }
            }
        }
    }
    let after = |i: usize| s.all[i].touch.map(|k| (k.verdict(), t - k.t));
    for (Module(i), mut p, mut seen) in &mut modules {
        let (m, home) = (&s.all[*i], spot(*i, n));
        p.translation = home + Vec3::new(m.x, m.h + 0.1, 0.0);
        p.rotation = Quat::from_rotation_z(s.lean[*i]);
        match after(*i) {
            Some((Verdict::Landed, k)) => {
                // Las patas ceden y vuelven.
                p.translation.y += -0.16 * (-5.0 * k).exp() * (k * 14.0).sin().abs();
                p.rotation = Quat::from_rotation_z(s.lean[*i] * (-6.0 * k).exp());
            }
            Some((Verdict::Missed, k)) => {
                let q = (k / 1.1).min(1.0);
                p.rotation = Quat::from_rotation_z(-m.x.signum() * 1.75 * q * q);
                p.translation += Vec3::new(m.x.signum() * 0.9 * q, 0.62 * q * q, 0.0);
            }
            Some((Verdict::Crashed, _)) => { seen.set_if_neq(Visibility::Hidden); }
            None => {}
        }
    }
    for (Plume(i), mut p) in &mut plumes {
        let k = s.all[*i].power;
        let flick = 1.0 + 0.16 * (t * 47.0 + *i as f32 * 2.0).sin();
        *p = Transform::from_xyz(0.0, 0.32, 0.0).with_scale(if k > 0.04 { Vec3::new(0.7 + 0.4 * k, k * flick, 0.7 + 0.4 * k) } else { HIDDEN });
    }
    for (Canopy(i), mut p) in &mut tops {
        if let Some((Verdict::Landed, k)) = after(*i) {
            // Se abre hacia atrás para que se vea la fiesta.
            let q = ((k - 0.35) / 0.4).clamp(0.0, 1.0);
            p.translation = Vec3::new(0.0, 0.9 * q, -1.2 * q);
            p.rotation = Quat::from_rotation_x(-1.5 * q);
            p.scale = Vec3::splat((1.0 - q).max(1e-3));
        }
    }
    for (a, mut p, mut anim) in &mut actors {
        let i = a.0;
        let (m, home) = (&s.all[i], spot(i, n));
        let base = Transform::from_translation(home + Vec3::new(m.x, m.h + 0.1, 0.0)).with_rotation(Quat::from_rotation_z(s.lean[i]));
        match after(i) {
            None => {
                *p = base * seat();
                anim.play(if m.danger() > 1.05 { Anim::Fright } else { Anim::Sit });
            }
            Some((Verdict::Landed, k)) => {
                let q = ((k - 0.4) / 0.45).clamp(0.0, 1.0);
                *p = Transform::from_translation(home + Vec3::new(m.x, 0.1 + 0.92 + 0.26 * q, -0.06)).with_scale(Vec3::splat(0.56 + 0.12 * q));
                anim.play(if q > 0.0 { Anim::Party } else { Anim::Sit });
            }
            Some((Verdict::Missed, k)) => {
                // Sale por la puerta de emergencia: rodando.
                let q = (k / 1.1).min(1.0);
                let to = home + Vec3::new(m.x + m.x.signum() * 0.4, 0.0, 2.0);
                *p = Transform::from_translation((home + Vec3::new(m.x, 1.0, 0.0)).lerp(to, q) + Vec3::Y * 1.6 * q * (1.0 - q)).with_scale(Vec3::splat(0.62));
                anim.play(if q < 1.0 { Anim::Tumble } else { Anim::Sad });
            }
            Some((Verdict::Crashed, k)) => {
                // Vuela un buen rato (aquí todo pesa poco) y acaba clavado de cabeza.
                let q = (k / 1.5).min(1.0);
                let to = home + Vec3::new(m.x * 0.6, 0.0, 2.7);
                p.scale = Vec3::splat(0.68);
                if q < 1.0 {
                    p.translation = (home + Vec3::new(m.x, 0.8, 0.0)).lerp(to, q) + Vec3::Y * 15.0 * q * (1.0 - q);
                    p.rotation = Quat::IDENTITY;
                    anim.play(Anim::Tumble);
                } else {
                    if k - dt < 1.5 {
                        burst(&mut kit, to, DUST, 18, 0.2, 2.6);
                        sfx(&mut kit.commands, Sfx::Bonk);
                    }
                    p.translation = to + Vec3::Y * 0.78;
                    p.rotation = Quat::from_rotation_y(0.5) * Quat::from_rotation_z(PI + 0.12 * (t * 5.0 + i as f32).sin());
                    anim.play(Anim::Slip);
                }
            }
        }
    }
    for (Speedo(i), mut text, mut color) in &mut speeds {
        let m = &s.all[*i];
        let (words, c) = match m.touch {
            Some(k) => match k.verdict() {
                Verdict::Landed => (format!("{:.0} pts", k.points()), hex(0x4fe08a)),
                Verdict::Missed => ("Fuera".into(), hex(0xffc02e)),
                Verdict::Crashed => (format!("{} m/s", decimal(k.v, 1)), hex(0xff5a5f)),
            },
            None => (format!("{} m/s", decimal((-m.vel.y).max(0.0), 1)), heat(m.danger())),
        };
        if text.0 != words {
            text.0 = words;
        }
        color.set_if_neq(TextColor(c));
    }
    for (Tank(i), mut node, mut c) in &mut tanks {
        let k = s.all[*i].fuel / FUEL;
        node.width = percent(100.0 * k);
        c.set_if_neq(BackgroundColor(if k < 0.22 { hex(0xff5a5f) } else { FOIL }));
    }
    // La cámara baja con ellos y se abre lo justo para que quepan todos.
    let (lo, hi) = s.all.iter().fold((f32::MAX, 0.0f32), |(a, b), m| (a.min(m.h), b.max(m.h)));
    let drop = s.all.iter().map(|m| m.vel.y).sum::<f32>() / n as f32;
    let (eye, look, fov) = view((lo + drop * 0.25).max(0.0), hi, n);
    table.rig.aim(eye, look, fov);
    table.rig.speed = 4.5;
    for i in 0..n {
        let m = s.all[i].clone();
        table.score(i, match m.touch {
            None => format!("{:.0} m", m.h),
            Some(k) => match k.verdict() {
                Verdict::Landed => format!("{:.0} puntos", k.points()),
                Verdict::Missed => "Volcado".into(),
                Verdict::Crashed => "Estrellado".into(),
            },
        });
        let text = match m.touch {
            None => advice(&m),
            Some(k) => match k.verdict() {
                Verdict::Landed => "¡Un pequeño paso para ti!",
                Verdict::Missed => "La plataforma estaba al lado…",
                Verdict::Crashed => "Houston… mejor ni preguntes",
            },
        };
        let label = table.run.id.info().button.to_string();
        let gauge = (100.0 * m.fuel / FUEL).ceil() as u8;
        table.pad(i, text, m.touch.is_none(), Pad::Steer { action: Some(label), ready: m.fuel > 0.0, hold: true, flat: true, gauge: Some(gauge) });
    }
    let flying = s.all.iter().filter(|m| m.touch.is_none()).count();
    table.clock(match flying {
        0 => "¡Todos abajo!".into(),
        _ => format!("Altura: {:.0} m", lo.max(0.0)),
    });
    if flying == 0 && s.ended.is_none() {
        s.ended = Some(t);
    }
    if s.ended.is_some_and(|e| t > e + 3.0) {
        let touches: Vec<Touch> = s.all.iter().filter_map(|m| m.touch).collect();
        table.run.finish(outcomes(&touches));
    }
}

fn outcomes(all: &[Touch]) -> Vec<Outcome> {
    let ranks: Vec<f32> = all.iter().map(Touch::rank).collect();
    places(&ranks)
        .into_iter()
        .zip(all)
        .map(|(place, k)| Outcome {
            place,
            detail: match k.verdict() {
                Verdict::Landed => format!("{:.0} puntos · {} m/s", k.points(), decimal(k.v, 1)),
                Verdict::Missed => format!("A {} m de la diana", decimal(k.off, 1)),
                Verdict::Crashed => format!("Se estrelló a {} m/s", decimal(k.v, 1)),
            },
        })
        .collect()
}

pub fn miniature(kit: &mut Kit, kids: &mut Vec<Entity>) -> (Vec3, Vec3, f32, Color) {
    let spots = [Vec3::new(-1.9, 0.0, 0.4), Vec3::new(2.3, 0.0, -1.2)];
    let mut g = Geo::new();
    moonscape(&mut g, &spots);
    outpost(&mut g);
    spots.iter().enumerate().for_each(|(i, s)| pad(&mut g, *s, i));
    for (k, (x, z, s)) in [(-4.6f32, 2.6f32, 1.6f32), (4.9, 1.9, 1.3), (0.8, 3.4, 0.7), (-7.0, -4.0, 2.4)].into_iter().enumerate() {
        g.append(&boulder(hex(0xb0adc6), k as f32 + 2.0), put(x, 0.1, z, k as f32, s));
    }
    kids.push(kit.toy(g, Transform::IDENTITY));
    kids.push(stars(kit, 100.0));
    kids.extend(earth(kit, Vec3::new(12.0, 13.5, -52.0), 9.5));
    for (i, (at, lean, anim)) in [(Vec3::new(-1.9, 1.75, 0.4), -0.14, Anim::Cheer), (Vec3::new(2.5, 4.1, -1.2), 0.2, Anim::Fright)].into_iter().enumerate() {
        kids.push(beacon(kit, spots[i], PLAYER_COLORS[i], 14.0));
        let at = Transform::from_translation(at).with_rotation(Quat::from_rotation_z(lean));
        kids.push(kit.toy(lander(PLAYER_COLORS[i]), at));
        let top = canopy(kit);
        let fire = plume(kit);
        kit.commands.entity(top).insert(at);
        kit.commands.entity(fire).insert(at * Transform::from_xyz(0.0, 0.32, 0.0).with_scale(Vec3::splat(1.1)));
        kids.extend([top, fire, kit.avatar_playing(&dressed(i, [6, 2][i]), at * seat(), if i == 0 { Anim::Sit } else { anim }, 0.3)]);
    }
    let ball = kit.ball();
    let m = kit.paint(DUST, false);
    for k in 0..34usize {
        let a = k as f32 * TAU / 34.0;
        let at = spots[0] + Vec3::new(a.cos() * (1.7 + 0.9 * dice(k)), 0.12 + 0.3 * dice(k + 4), a.sin() * (1.5 + 0.6 * dice(k)));
        kids.push(kit.commands.spawn((Mesh3d(ball.clone()), MeshMaterial3d(m.clone()), Transform::from_translation(at).with_scale(Vec3::splat(0.07 + 0.13 * dice(k + 8))))).id());
    }
    (Vec3::new(-0.4, 3.4, 11.4), Vec3::new(0.3, 3.0, 0.0), 0.62, hex(0x0c0f2c))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fall(mut m: Lander, mut hand: impl FnMut(&Lander) -> (f32, bool)) -> Touch {
        let mut t = 0.0;
        while m.touch.is_none() {
            let (tilt, burn) = hand(&m);
            m.step(tilt, burn, t, 0.01);
            t += 0.01;
            assert!(t < 40.0, "no cae nunca");
        }
        m.touch.unwrap()
    }

    #[test]
    fn soft_centered_and_quick_landings_score_more() {
        let k = |v, off, t| Touch { v, off, t };
        assert_eq!(k(0.0, 0.0, 6.0).points(), 100.0);
        assert!(k(0.5, 0.2, 12.0).points() > k(1.5, 0.2, 12.0).points(), "suave");
        assert!(k(0.5, 0.2, 12.0).points() > k(0.5, 1.0, 12.0).points(), "centrado");
        assert!(k(0.5, 0.2, 9.0).points() > k(0.5, 0.2, 14.0).points(), "rápido");
        assert_eq!([k(SAFE + 0.1, 0.0, 9.0), k(1.0, PAD + 0.1, 9.0), k(SAFE, PAD, 9.0)].map(|k| k.verdict()), [Verdict::Crashed, Verdict::Missed, Verdict::Landed]);
        let o = outcomes(&[k(9.0, 0.0, 6.0), k(2.9, 1.3, 30.0), k(0.4, 0.1, 11.0), k(1.0, 2.0, 9.0), k(14.0, 0.0, 6.0)]);
        assert_eq!(o.iter().map(|o| o.place).collect::<Vec<_>>(), [4, 2, 1, 3, 5]);
    }

    #[test]
    fn it_always_comes_down_and_fuel_runs_out() {
        // Sin tocar nada, un buen trompazo.
        let k = fall(Lander::new(0.0, 0.0), |_| (0.0, false));
        assert!(k.v > 12.0 && k.t < 9.0, "{k:?}");
        // Sin soltar el propulsor tampoco se queda arriba para siempre.
        let k = fall(Lander::new(0.0, 0.0), |_| (0.0, true));
        assert!(k.v > SAFE && k.t < 35.0, "{k:?}");
        // Bajar siempre despacito gasta más de lo que cabe.
        let k = fall(Lander::new(0.0, 0.0), |m| (0.0, m.vel.y < -1.8));
        assert_eq!(k.verdict(), Verdict::Crashed);
        // Y si no se corrige el rumbo, se cae fuera.
        let k = fall(Lander::new(2.4, 0.0), |m| (0.0, -m.vel.y > top_speed(1.0, m.h, 0.6)));
        assert_eq!(k.verdict(), Verdict::Missed);
    }

    #[test]
    fn better_pilots_land_softer() {
        let run = |level| {
            let all: Vec<Touch> = (0..200).map(|_| { let mut p = Pilot::new(level); fall(Lander::new(2.6, -0.3), |m| p.fly(m)) }).collect();
            let down = all.iter().filter(|k| k.verdict() == Verdict::Landed).count();
            (down, all.iter().map(Touch::points).sum::<f32>() / 200.0, all.iter().map(|k| k.t).fold(0.0, f32::max))
        };
        let [a, b, c] = [Difficulty::Easy, Difficulty::Medium, Difficulty::Hard].map(run);
        println!("{a:?} {b:?} {c:?}");
        assert!(a.1 < b.1 && b.1 < c.1 && c.1 < 92.0, "{a:?} {b:?} {c:?}");
        assert!((110..=190).contains(&a.0) && b.0 > a.0 && c.0 > 190);
        assert!(a.2.max(b.2).max(c.2) < 26.0);
    }
}
