//! Bolera Humana: una bola gigante, cuatro tiros y un grupo de bolos con mucho miedo.

use std::f32::consts::{PI, TAU};

use super::decor::*;
use super::shared::*;
use super::table::*;
use super::*;
use crate::avatar::{Anim, AvatarAnim};
use crate::booth::dressed;
use crate::network::Pad;
use crate::textures::{Painter, Tex};

const THROWS: usize = 4;
/// Segundos para apuntar; al agotarse, la bola sale sola.
const AIM: f32 = 5.0;
/// Lo que tarda la máquina en recoger los bolos entre un tiro y el siguiente.
const REST: f32 = 1.9;
/// Media pista, línea de tiro y foso del fondo.
const LANE: f32 = 3.6;
const LINE: f32 = 13.0;
const PIT: f32 = -6.0;
/// Zona de los bolos, en z.
const DECK: (f32, f32) = (-2.0, 3.4);
const RUN: f32 = 3.5;
/// Quien cae arrastra a quien tenga a esta distancia.
const DOMINO: f32 = 0.72;

/// Radio de la bola: con más bolos en pista, más grande.
fn radius(h: usize) -> f32 {
    [0.74, 0.93, 1.02, 1.08, 1.12, 1.22, 1.3][h.clamp(1, 7) - 1]
}

/// Efecto: cuánto tuerce la bola al inclinar y su velocidad lateral máxima. Contra un solo bolo
/// tuerce poco, para que apartarse sirva de algo; contra siete, casi serpentea.
fn curve(h: usize) -> (f32, f32) {
    [(3.0, 1.6), (4.5, 2.4), (6.5, 3.4), (7.5, 3.8), (8.5, 4.0), (10.0, 4.4), (11.0, 4.6)][h.clamp(1, 7) - 1]
}

/// Cada tiro va más rápido que el anterior.
fn pace(throw: usize) -> f32 {
    11.0 + 1.1 * throw as f32
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Stage {
    Aim,
    Roll,
    Rest,
    Over,
}

/// La pista, sin escena.
#[derive(Clone, Debug)]
struct Alley {
    all: Vec<Mover>,
    solo: usize,
    /// En qué tiro ha caído cada uno, desde 1.
    down: Vec<Option<usize>>,
    /// Lo que le queda volando a quien acaba de caer: mientras, puede arrastrar a otros.
    fly: Vec<f32>,
    ball: Vec2,
    drift: f32,
    r: f32,
    throw: usize,
    stage: Stage,
    since: f32,
    /// Derribados en este tiro.
    haul: usize,
}

#[derive(Default, Debug)]
struct Events {
    launched: bool,
    bounced: bool,
    hit: Vec<usize>,
    /// Acaba el tiro, con tantos derribados.
    done: Option<usize>,
    fresh: bool,
}

impl Alley {
    fn new(n: usize, solo: usize) -> Self {
        let spots = ring(n - 1, 1.3);
        let mut k = 0;
        let all = (0..n)
            .map(|i| {
                if i == solo {
                    return Mover { out: true, ..Mover::new(Vec2::new(0.0, 90.0)) };
                }
                k += 1;
                let p = if n == 2 { Vec2::ZERO } else { spots[k - 1] };
                Mover::new(Vec2::new(p.x * 1.5, p.y + 0.7))
            })
            .collect();
        Self { all, solo, down: vec![None; n], fly: vec![0.0; n], ball: Vec2::new(0.0, LINE), drift: 0.0, r: radius(n - 1), throw: 0, stage: Stage::Aim, since: 0.0, haul: 0 }
    }

    fn alive(&self) -> Vec<usize> {
        (0..self.all.len()).filter(|i| *i != self.solo && !self.all[*i].out).collect()
    }

    fn enter(&mut self, s: Stage) {
        (self.stage, self.since) = (s, 0.0);
    }

    /// Un instante de partida: `steer` coloca la bola antes de lanzar y le da efecto después.
    fn step(&mut self, sticks: &[Vec2], steer: f32, launch: bool, dt: f32) -> Events {
        let mut ev = Events::default();
        self.since += dt;
        let wall = LANE - self.r;
        match self.stage {
            Stage::Aim => {
                self.ball.x = (self.ball.x + steer * 5.2 * dt).clamp(-wall, wall);
                if launch && self.since > 0.4 || self.since > AIM {
                    self.enter(Stage::Roll);
                    self.throw += 1;
                    (self.haul, self.drift) = (0, 0.0);
                    ev.launched = true;
                }
            }
            Stage::Roll => {
                let (bend, top) = curve(self.all.len() - 1);
                self.drift = (self.drift + steer * bend * dt).clamp(-top, top);
                self.ball += Vec2::new(self.drift, -pace(self.throw)) * dt;
                if self.ball.x.abs() > wall {
                    self.ball.x = self.ball.x.clamp(-wall, wall);
                    self.drift *= -0.55;
                    ev.bounced = true;
                }
                if self.ball.y < PIT {
                    self.enter(Stage::Rest);
                    ev.done = Some(self.haul);
                }
            }
            Stage::Rest if self.since > REST => {
                if self.throw >= THROWS || self.alive().is_empty() {
                    self.enter(Stage::Over);
                } else {
                    self.enter(Stage::Aim);
                    (self.ball, self.drift) = (Vec2::new(0.0, LINE), 0.0);
                    ev.fresh = true;
                }
            }
            _ => {}
        }
        for i in self.alive() {
            let m = &mut self.all[i];
            m.drive(sticks[i], RUN, 11.0, dt);
            m.at = m.at.clamp(Vec2::new(0.3 - LANE, DECK.0), Vec2::new(LANE - 0.3, DECK.1));
        }
        jostle(&mut self.all, 0.3);
        for i in self.alive() {
            let m = &mut self.all[i];
            m.at = m.at.clamp(Vec2::new(0.3 - LANE, DECK.0), Vec2::new(LANE - 0.3, DECK.1));
        }
        // La bola tumba lo que toca…
        if self.stage == Stage::Roll {
            for i in self.alive() {
                let d = self.all[i].at - self.ball;
                if d.length() < self.r + 0.24 {
                    self.fell(i, Vec2::new(d.x * 4.5 + self.drift * 0.6, -5.2), &mut ev);
                }
            }
        }
        // … y quien sale volando se lleva por delante a quien tenga al lado.
        for k in 0..self.all.len() {
            if self.fly[k] <= 0.0 {
                continue;
            }
            self.fly[k] -= dt;
            let v = self.all[k].vel;
            self.all[k].at = (self.all[k].at + v * dt).clamp(Vec2::new(-LANE - 0.7, PIT + 0.4), Vec2::new(LANE + 0.7, 9.0));
            if self.fly[k] > 0.75 {
                for i in self.alive() {
                    if self.all[i].at.distance(self.all[k].at) < DOMINO {
                        self.fell(i, v * 0.8 + (self.all[i].at - self.all[k].at) * 2.0, &mut ev);
                    }
                }
            }
        }
        ev
    }

    fn fell(&mut self, i: usize, vel: Vec2, ev: &mut Events) {
        self.all[i].out = true;
        self.all[i].vel = vel;
        self.fly[i] = 1.15;
        self.down[i] = Some(self.throw);
        self.haul += 1;
        ev.hit.push(i);
    }

    /// Dónde cruzará la bola la altura `z`, si nadie la toca más.
    fn forecast(&self, z: f32) -> f32 {
        let left = ((self.ball.y - z) / pace(self.throw)).max(0.0);
        let wall = LANE - self.r;
        (self.ball.x + self.drift * left).clamp(-wall, wall)
    }

    /// La CPU que lanza: busca el hueco con más bolos y, ya rodando, corrige con el efecto.
    fn bowler(&self, level: Difficulty, nerve: f32) -> f32 {
        let wall = LANE - self.r;
        let alive = self.alive();
        let ahead = by_level(level, [0.0, 0.25, 0.45]);
        let at = |i: &usize| self.all[*i].at + self.all[*i].vel * ahead;
        let aim = self.forecast(1.0);
        let score = |x: f32| alive.iter().map(|i| (1.4 - (at(i).x - x).abs() / self.r).max(0.0)).sum::<f32>() - (x - aim).abs() * 0.12;
        let best = (0..=20).map(|k| -wall + wall * 2.0 * k as f32 / 20.0).max_by(|a, b| score(*a).total_cmp(&score(*b))).unwrap_or(0.0);
        let miss = best + nerve * by_level(level, [1.5, 0.9, 0.4]) - aim;
        let gain = if self.stage == Stage::Roll { by_level(level, [0.45, 0.75, 1.0]) } else { 1.0 };
        (miss * 1.6).clamp(-1.0, 1.0) * gain
    }

    /// La CPU que hace de bolo: no se fía de la bola y, cuando rueda, salta a un lado.
    fn dodge(&self, i: usize, t: f32, level: Difficulty) -> Vec2 {
        let me = self.all[i].at;
        let wander = Vec2::from_angle(t * 1.1 + i as f32 * 2.1) * 0.5;
        let home = Vec2::new(0.0, 0.8 + 1.4 * (i as f32 * 1.7).sin());
        if self.stage != Stage::Roll {
            // De mientras, se aparta de la línea de tiro sin arrinconarse.
            let side = (me.x - self.ball.x).signum() * if (me.x - self.ball.x).abs() < self.r + 0.5 { 0.55 } else { 0.0 };
            return (home - me) * Vec2::new(0.16, 0.3) + wander + Vec2::X * side;
        }
        if self.since < by_level(level, [0.62, 0.45, 0.32]) + 0.06 * (i as f32 * 5.0).sin() || self.ball.y < me.y - self.r {
            return wander;
        }
        let gone = self.forecast(me.y);
        let safe = self.r + 0.42;
        let off = me.x - gone;
        if off.abs() > safe + 0.25 {
            return Vec2::ZERO;
        }
        // Al lado más cercano, salvo que contra la pared no quepa.
        let mut side = if off == 0.0 { 1.0 } else { off.signum() };
        if gone * side + safe > LANE - 0.3 {
            side = -side;
        }
        Vec2::new(side, 0.12 * (i as f32 * 3.0).sin())
    }
}

// ---------------------------------------------------------------- Escena

/// Bolo de mentira del fondo: solo está para reventar.
struct Dummy {
    e: Entity,
    home: Vec3,
    up: bool,
}

#[derive(Resource)]
struct Show {
    alley: Alley,
    ball: Entity,
    shine: Entity,
    arrow: Entity,
    trail: Vec<Entity>,
    path: Vec<Vec3>,
    sweep: Entity,
    dummies: Vec<Dummy>,
    /// Manías de la CPU que lanza: cuándo suelta y cuánto se desvía.
    wait: f32,
    nerve: f32,
    ended: Option<(f32, bool)>,
}

pub fn plugin(app: &mut App) {
    install(app, MinigameId::GiantBowling, setup, play);
}

/// Rótulo de neón: letras encendidas con su halo, sobre nada.
pub fn neon(kit: &mut Kit, text: &str, size: Vec2, c: Color, at: Transform) -> Entity {
    let half = Vec2::new(size.x / size.y, 1.0);
    let mut p = Painter::sized(384, half, Color::NONE);
    let h = (half.x * 1.7 / (text.chars().count() as f32 * 0.8)).min(1.05);
    for (r, a) in [(0.13f32, 0.05), (0.07, 0.09), (0.035, 0.16)] {
        for k in 0..8 {
            p.text(text, Vec2::from_angle(k as f32 / 8.0 * TAU) * r, 0.0, h, c.with_alpha(a));
        }
    }
    p.text(text, Vec2::ZERO, 0.0, h, lighten(c, 0.45));
    let image = kit.images.add(p.image());
    let m = kit.materials.add(StandardMaterial {
        base_color: Color::LinearRgba(LinearRgba::rgb(2.4, 2.4, 2.4)),
        base_color_texture: Some(image),
        unlit: true,
        fog_enabled: false,
        alpha_mode: AlphaMode::Add,
        ..default()
    });
    let mesh = kit.meshes.add(Rectangle::from_size(size));
    kit.commands.spawn((Mesh3d(mesh), MeshMaterial3d(m), at, NotShadowCaster)).id()
}

/// Bolo de verdad, de alto `h`.
fn pin(h: f32) -> Geo {
    let mut g = Geo::new();
    let s = |r: f32, y: f32| (r * h, y * h);
    let shape = [s(0.0, 0.0), s(0.075, 0.0), s(0.09, 0.02), s(0.13, 0.16), s(0.157, 0.3), s(0.14, 0.44), s(0.095, 0.58), s(0.066, 0.7), s(0.07, 0.78), s(0.084, 0.86), s(0.075, 0.94), s(0.04, 0.99), s(0.0, 1.0)];
    g.tex(Tex::Plain).lathe(Vec3::ZERO, &shape, 24, hex(0xfffaf0));
    for y in [0.64, 0.73] {
        g.torus(Vec3::Y * y * h, 0.066 * h, 0.013 * h, hex(0xe8323c));
    }
    g
}

/// Disfraz de bolo: se lleva por encima y deja fuera la cabeza, los brazos y los pies.
fn costume(c: Color) -> Geo {
    let mut g = Geo::new();
    let shape = [(0.2, 0.36), (0.29, 0.38), (0.345, 0.5), (0.355, 0.64), (0.32, 0.8), (0.245, 0.97), (0.19, 1.13), (0.165, 1.21)];
    g.tex(Tex::Plain).lathe(Vec3::ZERO, &shape, 30, hex(0xfffaf0));
    // Dos franjas rojas en el cuello y, en la barriga, su color.
    g.tex(Tex::Cloth).torus(Vec3::Y * 1.06, 0.215, 0.026, hex(0xe8323c)).torus(Vec3::Y * 1.16, 0.182, 0.026, hex(0xe8323c));
    g.torus(Vec3::Y * 0.4, 0.295, 0.035, c);
    let badge = Quat::from_rotation_x(-0.05);
    g.tex(Tex::Plain).prism(&star_outline(5, 0.17, 0.085), 0.05, Transform::from_xyz(0.0, 0.62, 0.345).with_rotation(badge), c);
    g
}

/// Bola de bolera de radio 1 con remolinos de su color y tres agujeros.
fn bowl(c: Color) -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Plain).surface(52, 30, true, sphere_dir, |p, _| {
        let k = ((p.x * 3.1 + (p.y * 4.0 + p.z * 2.0).sin() * 1.1).sin() + 0.6 * (p.z * 5.0 + p.y * 3.0).sin()) * 0.5;
        mix(mix(darken(c, 0.35), c, smooth(-0.8, 0.3, k)), lighten(c, 0.4), smooth(0.25, 0.7, k))
    });
    for a in [0.0f32, 0.42, -0.42] {
        let d = Vec3::new(a.sin() * 0.55, 0.9 - a.abs() * 0.5, 0.42 + a.abs() * 0.1).normalize();
        g.append(Geo::new().tex(Tex::Plain).lathe(Vec3::ZERO, &[(0.13, 0.0), (0.0, 0.0)], 20, COAL), Transform::from_translation(d * 1.004).with_rotation(Quat::from_rotation_arc(Vec3::Y, d)));
    }
    g
}

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn hot(k: usize) -> Color {
    [hex(0xff3fa4), hex(0x2fd8ff), hex(0x9b5cff), hex(0xffc83a)][k % 4]
}

fn lanes(g: &mut Geo) {
    // Pista: tablas claras, con la zona de los bolos barnizada en otro tono.
    for k in 0..12usize {
        let x = -LANE + 0.3 + 0.6 * k as f32;
        let c = mix(hex(0xe9b878), hex(0xd39a58), dice(k));
        g.tex(Tex::Parquet).block(Vec3::new(x, -0.1, 10.4), Vec3::new(0.297, 0.1, 6.9), c);
        g.block(Vec3::new(x, -0.1, -1.0), Vec3::new(0.297, 0.1, 4.55), mix(c, hex(0xffe9c6), 0.55));
    }
    g.tex(Tex::Lamp).block(Vec3::new(0.0, 0.005, 3.62), Vec3::new(LANE, 0.012, 0.06), hot(0));
    g.block(Vec3::new(0.0, 0.005, LINE - 1.5), Vec3::new(LANE, 0.012, 0.05), hot(1));
    // Flechas y puntos de tiro.
    for k in 0..7usize {
        let x = (k as f32 - 3.0) * 0.95;
        let z = 8.2 + 0.42 * (k as f32 - 3.0).abs();
        g.tex(Tex::Plain).prism(&[Vec2::new(-0.13, -0.3), Vec2::new(0.13, -0.3), Vec2::new(0.0, 0.45)], 0.012, xyz(x, 0.004, z).with_rotation(Quat::from_rotation_x(-PI / 2.0)), hex(0xa83a4a));
        g.disc(Vec3::new(x, 0.006, 10.6), 0.07, hex(0x6a3a2a));
    }
    for s in [-1.0f32, 1.0] {
        // Canal y barandilla de neón: la bola rebota ahí.
        g.tex(Tex::Metal).block(Vec3::new(s * (LANE + 0.42), -0.16, 6.0), Vec3::new(0.42, 0.12, 11.4), hex(0x2b2444));
        g.tex(Tex::Metal).block(Vec3::new(s * (LANE + 0.09), 0.1, 6.0), Vec3::new(0.08, 0.2, 11.4), hex(0x5a4a8c));
        g.tex(Tex::Lamp).capsule(Vec3::new(s * (LANE + 0.09), 0.34, -5.2), Vec3::new(s * (LANE + 0.09), 0.34, 17.2), 0.06, 0.06, if s < 0.0 { hot(0) } else { hot(1) });
        // Pistas vecinas, con sus bolos de tamaño normal.
        for k in 0..5usize {
            let x = s * (5.3 + 0.52 * k as f32);
            g.tex(Tex::Parquet).block(Vec3::new(x, -0.12, 5.6), Vec3::new(0.257, 0.1, 11.4), mix(hex(0xb98252), hex(0x9a6840), dice(k + 20)));
        }
        g.tex(Tex::Metal).block(Vec3::new(s * 8.0, 0.0, 5.6), Vec3::new(0.16, 0.16, 11.4), hex(0x4a3c78));
        g.tex(Tex::Lamp).block(Vec3::new(s * 8.0, 0.17, 5.6), Vec3::new(0.05, 0.02, 11.4), hot(2));
        for r in 0..4usize {
            for k in 0..=r {
                g.append(&pin(1.15), xyz(s * 6.34 + (k as f32 - r as f32 / 2.0) * 0.6, -0.02, -2.4 - 0.52 * r as f32));
            }
        }
        g.append(&bowl(PLAYER_COLORS[if s < 0.0 { 3 } else { 4 }]), xyz(s * 6.0, 0.36, 4.4 - s * 1.7).with_scale(Vec3::splat(0.38)));
    }
}

fn scenery(kit: &mut Kit) -> Vec<Entity> {
    let set = kit.scenery("giant_bowling", 0, || {
        let mut g = Geo::new();
        g.tex(Tex::Velvet).disc(Vec3::Y * -0.24, 60.0, hex(0x2a1650));
        lanes(&mut g);
        // Moqueta retro: confeti de formas en la zona de tiro.
        for k in 0..70usize {
            let p = Vec3::new((dice(k) * 2.0 - 1.0) * 11.0, -0.225, 14.0 + 7.0 * dice(k + 90));
            if p.x.abs() > LANE + 1.0 {
                g.tex(Tex::Cloth).block_q(p, Quat::from_rotation_y(k as f32), Vec3::new(0.26, 0.01, 0.06 + 0.1 * dice(k + 7)), hot(k));
            }
        }
        // Foso y máquina del fondo, con su frontal iluminado.
        g.tex(Tex::Velvet).block(Vec3::new(0.0, 2.2, -7.4), Vec3::new(9.0, 2.6, 0.1), hex(0x2c1768));
        for k in 0..9usize {
            // Rayos de neón que salen del centro del foso.
            let a = PI * (k as f32 + 0.5) / 9.0;
            let d = Vec3::new(a.cos(), a.sin(), 0.0);
            g.tex(Tex::Lamp).capsule(Vec3::new(0.0, 0.1, -7.25) + d * 0.9, Vec3::new(0.0, 0.1, -7.25) + d * 3.2, 0.03, 0.07, darken(hot(k), 0.25));
        }
        g.tex(Tex::Metal).rounded_box(Vec3::new(0.0, 4.75, -5.9), Vec3::new(9.6, 2.0, 0.9), 0.3, hex(0x3a2470));
        for (y, c) in [(2.8f32, hot(1)), (6.7, hot(0))] {
            g.tex(Tex::Lamp).capsule(Vec3::new(-9.4, y, -4.95), Vec3::new(9.4, y, -4.95), 0.07, 0.07, c);
        }
        for s in [-1.0f32, 1.0] {
            for x in [4.35f32, 8.6] {
                g.tex(Tex::Metal).rounded_box(Vec3::new(s * x, 1.4, -5.9), Vec3::new(0.42, 1.6, 0.85), 0.12, hex(0x4a3190));
                g.tex(Tex::Lamp).capsule(Vec3::new(s * x, 0.3, -5.0), Vec3::new(s * x, 2.6, -5.0), 0.05, 0.05, hot(2));
            }
            // Frontal de las pistas vecinas: un bolo y una bola en relieve, entre estrellas.
            g.append(&pin(2.5), xyz(s * 6.1, 3.3, -4.98).with_rotation(Quat::from_rotation_z(s * 0.32)).with_scale(Vec3::new(1.0, 1.0, 0.35)));
            g.append(&bowl(if s < 0.0 { PINK } else { SKY }), xyz(s * 7.5, 3.95, -4.95).with_scale(Vec3::new(0.62, 0.62, 0.3)));
            for (k, (x, y, r)) in [(4.6f32, 4.6f32, 0.26f32), (7.0, 5.3, 0.34), (8.7, 4.7, 0.2), (8.9, 3.4, 0.24)].into_iter().enumerate() {
                g.append(&star(r, hot(k + 3)), xyz(s * x, y, -4.96));
            }
            // Paredes: rayo de neón y paneles.
            g.tex(Tex::Velvet).block(Vec3::new(s * 14.2, 4.0, 4.0), Vec3::new(0.2, 4.6, 13.0), hex(0x331a66));
            let bolt: Vec<Vec3> = (0..=10).map(|k| Vec3::new(s * 13.9, 5.2 + if k % 2 == 0 { 0.55 } else { -0.55 }, -5.0 + 2.0 * k as f32)).collect();
            g.tex(Tex::Lamp).tube(&bolt, 0.07, if s < 0.0 { hot(1) } else { hot(0) });
            g.tube(&bolt.iter().map(|p| *p - Vec3::Y * 0.6).collect::<Vec<_>>(), 0.04, hot(3));
            g.append(&stand(9.5, 3, 11 + (s > 0.0) as usize * 70), put(s * 10.4, -0.2, 3.2, -s * PI / 2.0, 1.0));
            // Soporte de bolas junto a la línea de tiro.
            g.tex(Tex::Metal).rounded_box(Vec3::new(s * 6.0, 0.18, 14.6), Vec3::new(1.5, 0.3, 0.5), 0.14, hex(0x4a3190));
            g.tex(Tex::Lamp).capsule(Vec3::new(s * 6.0 - 1.4, 0.4, 15.1), Vec3::new(s * 6.0 + 1.4, 0.4, 15.1), 0.04, 0.04, hot(1));
            for k in 0..4usize {
                g.append(&bowl(PLAYER_COLORS[(k * 2 + (s > 0.0) as usize) % 8]), put(s * 6.0 - 1.05 + 0.7 * k as f32, 0.8, 14.6, k as f32, 0.34));
            }
        }
        g
    });
    let mut kids = vec![set];
    kids.push(neon(kit, "BOLERA MICHAEL", Vec2::new(7.0, 1.2), hot(0), xyz(0.0, 3.55, -4.92)));
    kids.push(neon(kit, "¡PLENO!", Vec2::new(3.4, 0.95), hot(3), xyz(0.0, 5.4, -4.92)));
    // Bola de espejos y haces de colores.
    let mut d = Geo::new();
    d.tex(Tex::Metal).surface(22, 14, true, |u, v| sphere_dir(u, v) * 0.75, |p, _| lighten(hot(((p.x * 9.0).floor() + (p.y * 9.0).floor() + (p.z * 9.0).floor()).abs() as usize), 0.55));
    let disco = kit.toy(d, xyz(0.0, 7.7, 1.0));
    kit.commands.entity(disco).insert(Spin(Vec3::Y * 0.9));
    kids.push(disco);
    let m = light_material(kit);
    for (k, (x, z)) in [(-8.6f32, -2.0f32), (8.6, -2.0), (-9.0, 6.0), (9.0, 6.0)].into_iter().enumerate() {
        let e = kit.geo(beam(darken(hot(k), 0.5), 11.0, 1.3), &m, xyz(x, 9.0, z));
        kit.commands.entity(e).insert((NotShadowCaster, Sway { base: Quat::from_rotation_z(x.signum() * 0.35), axis: Vec3::Z, amp: 0.34, speed: 0.75, phase: k as f32 * 1.9 }));
        kids.push(e);
    }
    for (at, c, power) in [(Vec3::new(-4.5, 4.0, 1.0), hot(0), 900_000.0), (Vec3::new(4.5, 4.0, 1.0), hot(1), 900_000.0), (Vec3::new(0.0, 5.0, 2.0), hex(0xfff0dc), 1_300_000.0)] {
        kids.push(lamp(kit, at, c, power, 14.0));
    }
    kids.push(crate::sky::dome(kit, hex(0x2a1450), hex(0x0e0824)));
    kids.extend(flurry(kit, 46, hex(0xffb8f0), Vec3::new(10.0, 8.0, 7.0), -0.12, 0.03));
    kids
}

fn dress(kit: &mut Kit, e: Entity, i: usize) {
    let mesh = kit.cached_kind("bolera: disfraz", i, || costume(PLAYER_COLORS[i % 8]));
    let m = kit.mats.toy.clone();
    let c = kit.commands.spawn((Mesh3d(mesh), MeshMaterial3d(m), Transform::IDENTITY)).id();
    kit.adopt(e, &[c]);
}

/// Banquillo de los derribados, a los dos lados de la zona de bolos.
fn bench_spot(k: usize) -> Transform {
    let s = if k.is_multiple_of(2) { -1.0f32 } else { 1.0 };
    put(s * (LANE + 0.95), 0.0, 3.4 - 1.5 * (k / 2) as f32, -s * 0.9, 0.92)
}

fn aim_camera(rig: &mut CameraRig) -> (Vec3, Vec3, f32) {
    rig.speed = 2.2;
    (Vec3::new(0.0, 6.2, LINE + 9.8), Vec3::new(0.0, 0.8, 8.8), 0.58)
}

fn setup(mut kit: Kit, session: Res<Session>, run: Res<Run>, mut rig: ResMut<CameraRig>) {
    let root = scene_root(&mut kit);
    let alley = Alley::new(session.len(), run.solo());
    let (solo, r) = (alley.solo, alley.r);
    let mut kids = scenery(&mut kit);
    for (i, m) in alley.all.iter().enumerate() {
        let at = if i == solo { put(r + 0.75, 0.0, LINE + 0.35, PI, 1.0) } else { put(m.at.x, 0.0, m.at.y, 0.0, 1.0) };
        let e = player(&mut kit, &session, i, at, Anim::Idle);
        name_over(&mut kit, e, i, &session, 2.15);
        if i != solo {
            dress(&mut kit, e, i);
        }
        kids.push(e);
    }
    let c = PLAYER_COLORS[solo];
    let ball = kit.toy(bowl(c), xyz(0.0, r, LINE).with_scale(Vec3::splat(r)));
    let add = light_material(&mut kit);
    // Halo bajo la bola, flechas de puntería y estela.
    let mut g = Geo::new();
    g.lathe(Vec3::Y * 0.03, &[(1.5, 0.0), (1.02, 0.0)], 40, darken(c, 0.35));
    let shine = kit.geo(g, &add, xyz(0.0, 0.0, LINE));
    let mut g = Geo::new();
    for k in 0..5usize {
        let shape = [(0.0, 0.42), (0.52, -0.1), (0.52, -0.34), (0.0, 0.16), (-0.52, -0.34), (-0.52, -0.1)].map(|(x, y)| Vec2::new(x, y));
        // Dos mitades: el prisma solo admite contornos convexos.
        for half in [[0, 1, 2, 3], [0, 3, 4, 5]] {
            g.prism(&half.map(|j| shape[j]), 0.01, xyz(0.0, 0.03, -1.7 - 1.25 * k as f32).with_rotation(Quat::from_rotation_x(-PI / 2.0)), mix(hex(0xfff0a0), hex(0x6a4a10), k as f32 / 5.0));
        }
    }
    let arrow = kit.geo(g, &add, xyz(0.0, 0.0, LINE));
    let ghost = kit.cached_kind("bolera: estela", solo, || {
        let mut g = Geo::new();
        g.ellipsoid_res(Vec3::ZERO, Vec3::ONE, darken(c, 0.72), 18, 12);
        g
    });
    let trail: Vec<Entity> = (0..9).map(|_| kit.commands.spawn((Mesh3d(ghost.clone()), MeshMaterial3d(add.clone()), Transform::from_scale(HIDDEN), NotShadowCaster)).id()).collect();
    // Barredora de la máquina.
    let mut g = Geo::new();
    g.tex(Tex::Metal).rounded_box(Vec3::ZERO, Vec3::new(LANE - 0.1, 0.42, 0.12), 0.08, hex(0x4a3190));
    g.tex(Tex::Lamp).capsule(Vec3::new(-LANE + 0.3, 0.1, 0.13), Vec3::new(LANE - 0.3, 0.1, 0.13), 0.05, 0.05, hot(3));
    let sweep = kit.toy(g, xyz(0.0, 4.2, -7.0));
    let mesh = kit.cached("bolera: bolo", || pin(1.75));
    let toy = kit.mats.toy.clone();
    let dummies: Vec<Dummy> = (0..7usize)
        .map(|k| {
            let row = k / 4;
            let x = if row == 0 { (k as f32 - 1.5) * 1.75 } else { (k as f32 - 5.0) * 1.75 };
            let home = Vec3::new(x, 0.0, -2.95 - 0.85 * row as f32);
            Dummy { e: kit.commands.spawn((Mesh3d(mesh.clone()), MeshMaterial3d(toy.clone()), Transform::from_translation(home))).id(), home, up: true }
        })
        .collect();
    kit.commands.entity(shine).insert(NotShadowCaster);
    kit.commands.entity(arrow).insert(NotShadowCaster);
    kids.extend([ball, shine, arrow, sweep]);
    kids.extend(&trail);
    kids.extend(dummies.iter().map(|d| d.e));
    kit.adopt(root, &kids);
    let (eye, look, fov) = aim_camera(&mut rig);
    rig.cut_to(eye, look, fov);
    kit.commands.insert_resource(Show { alley, ball, shine, arrow, trail, path: vec![], sweep, dummies, wait: 2.4, nerve: 0.0, ended: None });
}

fn play(mut kit: Kit, mut table: Table, mut s: ResMut<Show>, mut actors: Query<(&Actor, &mut Transform, &mut AvatarAnim)>, mut tf: Query<&mut Transform, Without<Actor>>) {
    let s = &mut *s;
    let (n, t, dt, level, solo) = (table.n(), table.t(), table.dt(), table.level(), s.alley.solo);
    let mut launch = table.pressed().contains(&solo);
    let steer = if table.bot(solo) {
        s.wait -= dt;
        launch = s.wait <= 0.0 && s.alley.stage == Stage::Aim;
        s.alley.bowler(level, s.nerve)
    } else {
        let x = table.tilt(solo).x;
        if x.abs() < 0.08 { 0.0 } else { x }
    };
    let sticks: Vec<Vec2> = (0..n).map(|i| if i == solo { Vec2::ZERO } else if table.bot(i) { s.alley.dodge(i, t, level) } else { table.stick(i) }).collect();
    let before = s.alley.ball;
    let ev = s.alley.step(&sticks, steer, launch, dt);
    let (r, ball, stage) = (s.alley.r, s.alley.ball, s.alley.stage);
    if ev.launched {
        sfx(&mut kit.commands, Sfx::Whoosh);
        sfx(&mut kit.commands, Sfx::Quake);
        s.path.clear();
        table.rig.shake = 0.12;
        for i in s.alley.alive() {
            kit.commands.write_message(Buzz(i, Haptic::Turn));
        }
    }
    if ev.bounced && stage == Stage::Roll {
        let side = ball.x.signum();
        burst(&mut kit, Vec3::new(side * LANE, 0.6, ball.y), hot(3), 10, 0.1, 3.5);
        sfx(&mut kit.commands, Sfx::Bonk);
    }
    for i in &ev.hit {
        let p = s.alley.all[*i].at;
        let at = Vec3::new(p.x, 1.0, p.y);
        burst(&mut kit, at, Color::WHITE, 10, 0.12, 5.0);
        burst(&mut kit, at, accent(*i), 8, 0.13, 4.0);
        sfx(&mut kit.commands, Sfx::Bonk);
        jolt(&mut kit, *i);
        kit.commands.write_message(Buzz(solo, Haptic::Good));
        table.rig.shake = 0.25;
    }
    // Los bolos de mentira revientan al pasar la bola.
    for d in s.dummies.iter_mut().filter(|d| d.up && stage == Stage::Roll) {
        let gap = Vec2::new(d.home.x, d.home.z) - ball;
        if gap.length() < r + 0.35 || (gap.length() < r + 1.0 && ball.y < d.home.z + 0.3) {
            d.up = false;
            let kick = Vec3::new(gap.x * 4.0 + 2.0 * dice(d.home.x.to_bits() as usize % 97) - 1.0, 4.5 + 3.0 * rand::random::<f32>(), -3.0 - 2.0 * rand::random::<f32>());
            kit.commands.entity(d.e).insert(Debris { velocity: kick, spin: Vec3::new(-6.0, 1.0, -gap.x * 5.0), floor: Some(0.25) });
            sfx(&mut kit.commands, Sfx::Chop);
        }
    }
    if let Some(k) = ev.done {
        let left = s.alley.alive().len();
        let (text, c) = match k {
            0 => ("¡Ni uno! ¡Bolos listos!".into(), SKY),
            _ if left == 0 && k == n - 1 => ("¡STRIKE!".into(), PINK),
            _ if left == 0 => ("¡SEMIPLENO!".into(), PINK),
            1 => ("¡Un bolo al suelo!".into(), hot(3)),
            k => (format!("¡{k} bolos al suelo!"), hot(3)),
        };
        shout(&mut kit.commands, &text, c, 1.5);
        sfx(&mut kit.commands, if k == 0 { Sfx::Pop } else { Sfx::Crumble });
        table.rig.shake = 0.3;
        boom(&mut kit, Vec3::new(ball.x, 0.8, PIT + 0.4), 0.7);
    }
    if ev.fresh {
        s.wait = 1.0 + 2.2 * rand::random::<f32>();
        s.nerve = gauss(0.0, 0.7);
        s.path.clear();
        kit.commands.write_message(Buzz(solo, Haptic::Turn));
        for d in &mut s.dummies {
            if !d.up {
                d.up = true;
                kit.commands.entity(d.e).remove::<Debris>().insert(Toss { from: d.home + Vec3::Y * 4.6, to: d.home, height: 0.0, spin: Vec3::ZERO, t: 0.0, seconds: 0.45, vanish: false });
            }
        }
        sfx(&mut kit.commands, Sfx::Land);
    }
    // Bola, halo, flechas, estela y barredora.
    let rolling = stage == Stage::Roll;
    let aiming = stage == Stage::Aim;
    if let Ok(mut p) = tf.get_mut(s.ball) {
        let d = ball - before;
        if d.length() < 3.0 {
            p.rotation = Quat::from_scaled_axis(Vec3::new(d.y, 0.0, -d.x) / r) * p.rotation;
        }
        let drop = if aiming { (1.0 - s.alley.since / 0.35).max(0.0) } else { 0.0 };
        p.translation = Vec3::new(ball.x, r + 2.4 * drop * drop, ball.y);
        p.scale = if rolling || aiming { Vec3::splat(r) } else { HIDDEN };
    }
    if rolling && s.path.last().is_none_or(|p| p.distance(Vec3::new(ball.x, r, ball.y)) > 0.75) {
        s.path.push(Vec3::new(ball.x, r, ball.y));
    }
    for (k, e) in s.trail.iter().enumerate() {
        if let Ok(mut p) = tf.get_mut(*e) {
            let q = 1.0 - (k + 1) as f32 / 10.0;
            match s.path.iter().rev().nth(k + 1).filter(|_| rolling) {
                Some(at) => *p = Transform::from_translation(*at).with_scale(Vec3::splat(r * q)),
                None => p.scale = HIDDEN,
            }
        }
    }
    if let Ok(mut p) = tf.get_mut(s.shine) {
        *p = xyz(ball.x, 0.0, ball.y).with_scale(if rolling || aiming { Vec3::splat(r) } else { HIDDEN });
    }
    if let Ok(mut p) = tf.get_mut(s.arrow) {
        let beat = 0.3 * (t * 6.0).sin();
        *p = xyz(ball.x, 0.0, ball.y + beat - r + 0.6).with_scale(if aiming { Vec3::ONE } else { HIDDEN });
    }
    if let Ok(mut p) = tf.get_mut(s.sweep) {
        let q = if stage == Stage::Rest { ((s.alley.since - 0.5) / 1.2).clamp(0.0, 1.0) } else { 0.0 };
        let low = (q * PI).sin();
        p.translation = Vec3::new(0.0, 4.2 - 3.75 * (low * 2.5).min(1.0), -7.0 + 3.7 * (q * TAU).sin().max(0.0));
    }
    // Cámara: detrás de la bola al apuntar; después baja con ella a ver el destrozo.
    let (mut eye, mut look, fov) = aim_camera(&mut table.rig);
    if !aiming {
        eye = Vec3::new(ball.x * 0.12, 4.7, 12.0);
        look = Vec3::new(ball.x * 0.1, 0.8, -0.6);
    } else {
        eye.x += ball.x * 0.25;
        look.x += ball.x * 0.1;
    }
    if stage == Stage::Over {
        eye = Vec3::new(0.0, 3.8, 11.2);
    }
    table.rig.aim(eye, look, fov);

    let left = s.alley.alive().len();
    if stage == Stage::Over && s.ended.is_none() {
        s.ended = Some((t, left == 0));
        hooray(&mut kit, if left == 0 { Vec3::new(0.0, 2.4, 4.0) } else { Vec3::new(0.0, 2.2, 1.0) });
        shout(&mut kit.commands, if left == 0 { "¡Pista limpia!" } else { "¡Aguantan los bolos!" }, if left == 0 { PINK } else { MINT }, 2.0);
    }
    let ended = s.ended;
    let mut benched = 0;
    for (a, mut p, mut anim) in &mut actors {
        let i = a.0;
        if i == solo {
            // Al lado de la bola, por donde quepa, para no tapar la pista.
            let beside = ball.x + (r + 0.75) * if ball.x > LANE - 2.0 * r - 0.9 { -1.0 } else { 1.0 };
            // Al acabar se planta en la pista para celebrarlo o lamentarse.
            let home = if ended.is_some() { Vec3::new(0.0, 0.0, 2.4) } else { Vec3::new(if aiming { beside } else { p.translation.x }, 0.0, LINE + 0.35) };
            p.translation = home;
            p.rotation = Quat::from_rotation_y(if ended.is_some() { 0.0 } else { PI });
            anim.play(match (ended, stage) {
                (Some((_, true)), _) => Anim::Party,
                (Some(_), _) => Anim::Sad,
                (_, Stage::Aim) => if steer.abs() > 0.15 { Anim::Run } else { Anim::Aim },
                (_, Stage::Roll) => if s.alley.since < 0.3 { Anim::Slam } else { Anim::LookUp },
                _ => if s.alley.haul > 0 { Anim::Cheer } else { Anim::Sad },
            });
            continue;
        }
        if s.alley.down[i].is_some() {
            let k = i - usize::from(i > solo);
            let f = s.alley.fly[i];
            if f > 0.0 {
                // Por los aires, dando vueltas como un bolo de verdad.
                let q = 1.15 - f;
                let m = &s.alley.all[i];
                p.translation = Vec3::new(m.at.x, (7.4 * q - 7.6 * q * q).max(0.05), m.at.y);
                p.rotation = Quat::from_axis_angle(Vec3::new(-1.0, 0.0, -m.vel.x * 0.25).normalize(), q * 9.0);
                anim.play(Anim::Fright);
            } else if p.translation.distance(bench_spot(k).translation) > 0.4 {
                smoke(&mut kit, p.translation + Vec3::Y * 0.4, Color::WHITE, 0.6);
                *p = bench_spot(k);
            } else {
                *p = bench_spot(k);
                anim.play(match ended { Some((_, true)) => Anim::Sad, Some(_) => Anim::Party, None => if i % 2 == 0 { Anim::Cheer } else { Anim::Wave } });
            }
            benched += 1;
            continue;
        }
        s.alley.all[i].pose(&mut p, &mut anim, 0.0);
        if ended.is_some() {
            p.rotation = Quat::IDENTITY;
            anim.play(Anim::Party);
        } else if s.alley.all[i].vel.length() <= 0.5 {
            p.rotation = p.rotation.slerp(Quat::IDENTITY, 0.5);
            anim.play(if rolling { Anim::Fright } else { Anim::Idle });
        }
    }
    let throw = (s.alley.throw + aiming as usize).min(THROWS);
    table.clock(match stage {
        Stage::Aim => format!("Tiro {throw} de {THROWS} · {}", (AIM - s.alley.since).max(0.0).ceil()),
        Stage::Over => if left == 0 { "¡Pista limpia!".into() } else { "¡Aguantan los bolos!".into() },
        _ => format!("Tiro {throw} de {THROWS}"),
    });
    table.score(solo, format!("Derriba {benched} de {}", n - 1));
    let text = match stage {
        Stage::Aim => "Inclina para colocarte y ¡lanza!",
        Stage::Roll => "¡Inclina a los lados para darle efecto!",
        Stage::Rest => "La máquina está recogiendo los bolos…",
        Stage::Over => "¡Se acabó la partida!",
    };
    table.pad(solo, text, matches!(stage, Stage::Aim | Stage::Roll), Pad::Flick { label: "¡LANZA!".into(), balance: true });
    for i in (0..n).filter(|i| *i != solo) {
        let out = s.alley.down[i].is_some();
        table.score(i, if out { "Derribado" } else { "En pie" });
        let text = match (out, stage) {
            (true, _) => "¡Bolo al suelo! Anima a los que quedan",
            (_, Stage::Aim) => "Está apuntando… ¡no te pares!",
            (_, Stage::Roll) => "¡APÁRTATE!",
            _ => "¡Salvado! Coge aire",
        };
        table.joystick(i, text, !out && ended.is_none(), None);
    }
    if let Some((_, won)) = ended.filter(|e| t > e.0 + 2.4) {
        if benched > 0 {
            table.record(solo, benched as f32);
        }
        let down = s.alley.down.clone();
        let alone = match benched { 1 => "Derribó 1 bolo".into(), k => format!("Derribó {k} bolos") };
        table.run.finish(versus(n, solo, won, alone, |i| down[i].map_or("¡En pie!".into(), |k| format!("Cayó en el tiro {k}"))));
    }
}

pub fn miniature(kit: &mut Kit, kids: &mut Vec<Entity>) -> (Vec3, Vec3, f32, Color) {
    kids.extend(scenery(kit));
    let ball = kit.toy(bowl(hex(0x2f7bf0)), put(-0.5, 1.2, 3.6, 0.6, 1.25).with_rotation(Quat::from_rotation_x(-0.7)));
    kids.push(ball);
    for (k, (x, y, z, roll, anim)) in [(-2.0f32, 1.5f32, 1.4f32, 0.9f32, Anim::Fright), (0.5, 2.3, 0.6, -0.5, Anim::Fright), (2.3, 0.0, 2.6, 0.0, Anim::Run)].into_iter().enumerate() {
        let e = kit.avatar_playing(&dressed(k + 1, [0, 5, 1][k]), xyz(x, y, z).with_rotation(Quat::from_rotation_z(roll) * Quat::from_rotation_y(if k == 2 { 0.9 } else { 0.0 })), anim, 0.3 + k as f32 * 0.2);
        dress(kit, e, k + 1);
        kids.push(e);
    }
    for (k, (x, y, z, a)) in [(-3.0f32, 0.3f32, -0.6f32, 1.1f32), (2.6, 2.0, -1.0, -0.9), (-0.9, 0.0, -2.8, 0.0), (1.4, 0.0, -3.0, 0.0)].into_iter().enumerate() {
        kids.push(kit.toy(pin(1.75), xyz(x, y, z).with_rotation(Quat::from_rotation_z(a) * Quat::from_rotation_x(0.2 * k as f32))));
    }
    (Vec3::new(0.6, 3.0, 9.8), Vec3::new(0.0, 1.9, 0.0), 0.6, hex(0x5a2ab0))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn idle(n: usize) -> Vec<Vec2> {
        vec![Vec2::ZERO; n]
    }

    #[test]
    fn four_throws_and_it_always_ends() {
        // Nadie toca nada: la bola sale sola las cuatro veces.
        let mut a = Alley::new(3, 0);
        a.all[1].at = Vec2::new(-3.3, 0.0);
        a.all[2].at = Vec2::new(3.3, 0.0);
        let (mut t, mut launched) = (0.0, 0);
        while a.stage != Stage::Over {
            launched += a.step(&idle(3), 0.0, false, 0.02).launched as usize;
            t += 0.02;
            assert!(t < 50.0, "no acaba");
        }
        assert_eq!(launched, THROWS);
        assert_eq!(a.alive().len(), 2, "por el centro no les roza");
    }

    #[test]
    fn the_ball_fells_pins_and_they_drag_their_neighbours() {
        let mut a = Alley::new(4, 0);
        a.all[1].at = Vec2::new(0.0, 1.0);
        a.all[2].at = Vec2::new(0.0, 0.2);
        a.all[3].at = Vec2::new(3.2, 1.0);
        a.step(&idle(4), 0.0, false, 0.5);
        assert!(a.step(&idle(4), 0.0, true, 0.02).launched);
        while a.stage == Stage::Roll {
            a.step(&idle(4), 0.0, false, 0.02);
        }
        assert_eq!((a.down.clone(), a.haul), (vec![None, Some(1), Some(1), None], 2));
        assert_eq!(a.alive(), [3]);
    }

    #[test]
    fn tilting_curves_the_ball_and_the_rails_bounce_it() {
        let mut a = Alley::new(5, 0);
        a.all.iter_mut().skip(1).for_each(|m| m.at = Vec2::new(-3.3, 0.0));
        a.step(&idle(5), 0.0, false, 0.5);
        a.step(&idle(5), 0.0, true, 0.02);
        let mut bounced = false;
        let mut far: f32 = 0.0;
        while a.stage == Stage::Roll {
            bounced |= a.step(&idle(5), 1.0, false, 0.02).bounced;
            far = far.max(a.ball.x);
        }
        assert!(bounced && far > 2.0 && far <= LANE - a.r + 1e-3, "{far}");
    }

    #[test]
    fn neither_side_always_wins_from_one_to_seven() {
        for level in [Difficulty::Easy, Difficulty::Medium, Difficulty::Hard] {
            let wins: Vec<usize> = (2..=8)
                .map(|n| {
                    (0..60)
                        .filter(|_| {
                            let mut a = Alley::new(n, 0);
                            let (mut t, mut wait, mut nerve) = (0.0, 2.0, gauss(0.0, 0.7));
                            while a.stage != Stage::Over {
                                wait -= 0.025;
                                let sticks: Vec<_> = (0..n).map(|i| a.dodge(i, t, level)).collect();
                                let ev = a.step(&sticks, a.bowler(level, nerve), wait <= 0.0, 0.025);
                                if ev.fresh {
                                    (wait, nerve) = (1.0 + 2.2 * rand::random::<f32>(), gauss(0.0, 0.7));
                                }
                                t += 0.025;
                            }
                            a.alive().is_empty()
                        })
                        .count()
                })
                .collect();
            println!("{level:?}: {wins:?} de 60");
            assert!(wins.iter().all(|w| (3..=57).contains(w)), "{level:?}: {wins:?}");
        }
    }
}
