//! Ping-Pong Relámpago: una esfera de energía, dos palas y una ciudad de neón a los pies.

use std::f32::consts::{PI, TAU};

use super::decor::*;
use super::giant_bowling::neon;
use super::shared::*;
use super::table::*;
use super::*;
use crate::avatar::{Anim, AvatarAnim};
use crate::booth::dressed;
use crate::network::Pad;
use crate::textures::Tex;

const GOAL: u32 = 5;
/// Al sonar la campana gana quien vaya por delante; con empate, punto de oro.
const LIMIT: f32 = 45.0;
const GOLDEN: f32 = 12.0;
/// Media mesa.
const W: f32 = 2.7;
const L: f32 = 4.6;
const HALF: f32 = 0.74;
const R: f32 = 0.24;
const SPEED: f32 = 8.0;
const START: f32 = 7.6;
const TOP: f32 = 16.0;
const RISE: f32 = 1.1;
const SERVE: f32 = 0.95;
/// Altura de la esfera sobre la mesa.
const FLY: f32 = 1.42;

/// El partido, sin escena. `pair[0]` juega en +z, cerca de la cámara; la izquierda es la de la tele
/// para los dos.
#[derive(Clone, Debug)]
struct Match {
    pads: [f32; 2],
    push: [f32; 2],
    ball: Vec2,
    vel: Vec2,
    speed: f32,
    /// Efecto: curva la trayectoria hacia un lado.
    spin: f32,
    points: [u32; 2],
    rally: u32,
    best: u32,
    /// Segundos que faltan para el saque, y hacia quién va.
    serve: Option<f32>,
    to: usize,
    t: f32,
}

#[derive(Default, Debug)]
struct Events {
    served: bool,
    /// Quién ha golpeado, y lo lejos que estaba del centro de su pala.
    hit: Option<(usize, f32)>,
    wall: bool,
    point: Option<usize>,
}

fn end(k: usize) -> f32 {
    if k == 0 { L } else { -L }
}

impl Match {
    fn new(to: usize) -> Self {
        Self { pads: [0.0; 2], push: [0.0; 2], ball: Vec2::ZERO, vel: Vec2::ZERO, speed: START, spin: 0.0, points: [0; 2], rally: 0, best: 0, serve: Some(SERVE), to, t: 0.0 }
    }

    /// `angle` es la inclinación del saque, si toca sacar en este instante.
    fn step(&mut self, stick: [f32; 2], angle: f32, dt: f32) -> Events {
        let mut ev = Events::default();
        self.t += dt;
        for (k, s) in stick.into_iter().enumerate() {
            let want = s.clamp(-1.0, 1.0) * SPEED;
            self.push[k] += (want - self.push[k]) * (1.0 - (-22.0 * dt).exp());
            self.pads[k] = (self.pads[k] + self.push[k] * dt).clamp(HALF - W, W - HALF);
        }
        if let Some(left) = &mut self.serve {
            *left -= dt;
            if *left <= 0.0 {
                self.serve = None;
                (self.speed, self.spin, self.rally) = (START, 0.0, 0);
                self.vel = self.aim(self.to, angle);
                ev.served = true;
            }
            return ev;
        }
        self.vel.x += self.spin * dt;
        let before = self.ball;
        self.ball += self.vel * dt;
        if self.ball.x.abs() > W - R {
            self.ball.x = self.ball.x.clamp(R - W, W - R);
            self.vel.x = -self.vel.x;
            self.spin = 0.0;
            ev.wall = true;
        }
        let k = usize::from(self.vel.y < 0.0);
        let line = L - R;
        if self.ball.y.abs() >= line && before.y.abs() < line {
            let off = (self.ball.x - self.pads[k]) / HALF;
            // La pala perdona medio radio de esfera por cada lado.
            if off.abs() <= 1.0 + R * 0.7 / HALF {
                self.rally += 1;
                self.best = self.best.max(self.rally);
                self.speed = (self.speed * RISE).min(TOP);
                self.vel = self.aim(1 - k, off * 0.85 + self.push[k] * 0.018);
                self.spin = -self.push[k] * 0.45;
                self.ball.y = line * self.ball.y.signum();
                ev.hit = Some((k, off));
            }
        }
        if self.ball.y.abs() > L + 1.5 {
            self.points[1 - k] += 1;
            ev.point = Some(1 - k);
            (self.ball, self.vel, self.serve, self.to) = (Vec2::ZERO, Vec2::ZERO, Some(SERVE), k);
        }
        ev
    }

    /// Velocidad hacia el campo de `k` con ese ángulo.
    fn aim(&self, k: usize, angle: f32) -> Vec2 {
        let a = angle.clamp(-0.98, 0.98);
        Vec2::new(a.sin(), a.cos() * end(k).signum()) * self.speed
    }

    /// Dónde llegará la esfera a la línea de `k`, con sus rebotes y sin contar el efecto.
    fn forecast(&self, k: usize) -> Option<f32> {
        if self.vel.y * end(k) <= 0.0 {
            return None;
        }
        let secs = ((end(k) - self.ball.y) / self.vel.y).max(0.0);
        let wide = 2.0 * (W - R);
        let x = (self.ball.x + self.vel.x * secs + W - R).rem_euclid(2.0 * wide);
        Some(if x > wide { 2.0 * wide - x } else { x } - (W - R))
    }

    /// `Some(None)` es un empate, y solo llega si nadie marca el punto de oro.
    fn over(&self) -> Option<Option<usize>> {
        let [a, b] = self.points;
        if a >= GOAL || b >= GOAL || (self.t >= LIMIT && a != b) {
            return Some(Some(usize::from(b > a)));
        }
        (self.t >= LIMIT + GOLDEN).then_some(None)
    }

    /// La CPU: va hacia donde cree que caerá la esfera, con sus nervios y su retraso.
    fn bot(&self, k: usize, level: Difficulty, nerve: f32, seen: f32) -> f32 {
        let target = match self.forecast(k) {
            Some(x) if seen > by_level(level, [0.34, 0.22, 0.12]) => {
                // Cuanto más rápida viene, peor la calcula.
                x + nerve * by_level(level, [1.3, 1.1, 0.95]) * (0.55 + 0.75 * (self.speed - START) / (TOP - START))
            }
            Some(_) => return 0.0,
            None => self.pads[k] * 0.4,
        };
        ((target - self.pads[k]) * 4.0).clamp(-1.0, 1.0) * by_level(level, [0.62, 0.8, 0.95])
    }
}

// ---------------------------------------------------------------- Escena

#[derive(Resource)]
struct Arena {
    pair: [usize; 2],
    game: Match,
    paddles: [Entity; 2],
    ball: Entity,
    glow: Entity,
    ring: Entity,
    trails: [Vec<Entity>; 2],
    path: Vec<Vec3>,
    lamps: [Vec<Entity>; 2],
    /// Quién ha tocado la esfera el último: de su color es la estela.
    last: usize,
    nerve: [f32; 2],
    seen: f32,
    flash: [f32; 2],
    cheer: Option<(f32, usize)>,
    ended: Option<(f32, Option<usize>)>,
}

pub fn plugin(app: &mut App) {
    install(app, MinigameId::LightningPong, setup, play);
}

fn hot(k: usize) -> Color {
    [hex(0x2fe0ff), hex(0xff3fa4), hex(0x9b5cff), hex(0xffc83a)][k % 4]
}

/// La mesa: losa con cantos encendidos, cada campo del color de quien lo defiende.
fn table_geo(c: [Color; 2]) -> Geo {
    let mut g = Geo::new();
    let y = 1.0;
    g.tex(Tex::Metal).rounded_box(Vec3::new(0.0, y - 0.2, 0.0), Vec3::new(W + 0.42, 0.18, L + 0.5), 0.14, hex(0x241a4c));
    for (k, c) in c.into_iter().enumerate() {
        let s = end(k).signum();
        let deep = mix(hex(0x140f34), darken(c, 0.5), 0.42);
        g.tex(Tex::Plain).block(Vec3::new(0.0, y - 0.01, s * L / 2.0), Vec3::new(W, 0.02, L / 2.0), deep);
        // Cuadrícula de luz.
        let line = mix(deep, c, 0.42);
        g.tex(Tex::Lamp);
        for j in 1..6 {
            g.block(Vec3::new(-W + W * j as f32 / 3.0, y + 0.012, s * L / 2.0), Vec3::new(0.012, 0.003, L / 2.0), line);
        }
        for j in 1..5 {
            g.block(Vec3::new(0.0, y + 0.012, s * L * j as f32 / 5.0), Vec3::new(W, 0.003, 0.012), line);
        }
        // Borde de su campo y línea de fondo.
        g.block(Vec3::new(0.0, y + 0.014, s * (L - 0.04)), Vec3::new(W, 0.004, 0.05), c);
        for e in [-1.0f32, 1.0] {
            g.tex(Tex::Metal).block(Vec3::new(e * (W + 0.14), y + 0.13, s * L / 2.0), Vec3::new(0.12, 0.17, L / 2.0 + 0.1), hex(0x3a2c78));
            g.tex(Tex::Lamp).capsule(Vec3::new(e * (W + 0.14), y + 0.33, s * 0.12), Vec3::new(e * (W + 0.14), y + 0.33, s * (L + 0.02)), 0.06, 0.06, c);
        }
        // Bandas del canto, que se ven desde la cámara.
        g.block(Vec3::new(0.0, y - 0.2, s * (L + 0.505)), Vec3::new(W, 0.05, 0.012), c);
    }
    // Red: solo una raya de luz con sus dos postes, para no tapar la esfera.
    g.tex(Tex::Lamp).block(Vec3::new(0.0, y + 0.016, 0.0), Vec3::new(W, 0.006, 0.05), Color::WHITE);
    g.torus(Vec3::new(0.0, y + 0.012, 0.0), 0.85, 0.022, hex(0xd8ccff));
    for s in [-1.0f32, 1.0] {
        g.tex(Tex::Metal).capsule(Vec3::new(s * (W + 0.14), y, 0.0), Vec3::new(s * (W + 0.14), y + 0.8, 0.0), 0.1, 0.08, hex(0x8f84c8));
        g.tex(Tex::Lamp).ball(Vec3::new(s * (W + 0.14), y + 0.92, 0.0), 0.14, hot(3));
        // Propulsores que la mantienen en el aire.
        for z in [-3.2f32, 3.2] {
            g.tex(Tex::Metal).lathe(Vec3::new(s * 1.7, y - 0.95, z), &[(0.0, 0.0), (0.42, 0.0), (0.5, 0.2), (0.28, 0.6), (0.0, 0.6)], 20, hex(0x4a3a90));
            g.tex(Tex::Lamp).torus(Vec3::new(s * 1.7, y - 0.95, z), 0.4, 0.05, hot(0));
        }
    }
    g
}

/// Plataforma hexagonal flotante, con el canto encendido.
fn deck(g: &mut Geo, at: Vec3, r: f32, c: Color) {
    let hexagon: Vec<Vec2> = (0..6).map(|k| Vec2::from_angle(TAU * k as f32 / 6.0) * r).collect();
    let rim: Vec<Vec2> = hexagon.iter().map(|p| *p * 1.05).collect();
    let flat = |y: f32| Transform::from_translation(at + Vec3::Y * y).with_rotation(Quat::from_rotation_x(-PI / 2.0));
    g.tex(Tex::Metal).prism(&hexagon, 0.12, flat(-0.13), hex(0x4a3c8c));
    g.tex(Tex::Lamp).prism(&rim, 0.035, flat(-0.13), c);
    g.tex(Tex::Metal).lathe(at - Vec3::Y * 1.0, &[(0.0, 0.0), (r * 0.25, 0.1), (r * 0.7, 0.75), (0.0, 0.75)], 6, hex(0x2c2160));
    g.tex(Tex::Lamp).ball(at - Vec3::Y * 1.05, r * 0.14, c);
}

/// Rascacielos con ventanas encendidas, visto casi desde arriba.
fn tower(g: &mut Geo, x: f32, z: f32, half: f32, top: f32, seed: usize) {
    let c = mix(hex(0x2a2068), hex(0x46318f), dice(seed));
    let h = 17.0;
    g.tex(Tex::Metal).block(Vec3::new(x, top - h, z), Vec3::new(half, h, half), c);
    let light = darken(hot(seed), 0.35);
    g.tex(Tex::Lamp);
    for k in 0..11usize {
        let y = top - 0.7 - 1.0 * k as f32;
        for j in 0..3usize {
            let lit = |q: usize| if dice(seed * 31 + k * 7 + j * 3 + q) > 0.62 { darken(mix(hex(0xffd98a), light, dice(seed + k + q)), 0.42) } else { hex(0x2c2160) };
            let o = (j as f32 - 1.0) * half * 0.6;
            g.block(Vec3::new(x + o, y, z + half), Vec3::new(half * 0.2, 0.24, 0.02), lit(0));
            g.block(Vec3::new(x - x.signum() * half, y, z + o), Vec3::new(0.02, 0.24, half * 0.2), lit(1));
        }
    }
    for s in [-1.0f32, 1.0] {
        g.block(Vec3::new(x + s * half * 0.94, top + 0.03, z), Vec3::new(half * 0.06, 0.04, half), light);
        g.block(Vec3::new(x, top + 0.03, z + s * half * 0.94), Vec3::new(half, 0.04, half * 0.06), light);
    }
    match seed % 3 {
        0 => {
            g.tex(Tex::Metal).capsule(Vec3::new(x, top, z), Vec3::new(x, top + 2.2, z), 0.1, 0.04, hex(0x8f84c8));
            g.tex(Tex::Lamp).ball(Vec3::new(x, top + 2.3, z), 0.14, hex(0xff4a5a));
        }
        1 => {
            // Helipuerto.
            g.tex(Tex::Lamp).torus(Vec3::new(x, top + 0.04, z), half * 0.55, 0.05, hot(seed + 1));
        }
        _ => {
            g.tex(Tex::Metal).rounded_box(Vec3::new(x + half * 0.2, top + 0.3, z - half * 0.2), Vec3::new(half * 0.4, 0.3, half * 0.35), 0.06, lighten(c, 0.12));
        }
    }
}

fn scenery(kit: &mut Kit, c: [Color; 2]) -> Vec<Entity> {
    let set = kit.scenery("lightning_pong", tint(&c), || {
        let mut g = table_geo(c);
        // Ciudad: calles en cuadrícula muy abajo y torres que asoman a los lados.
        g.tex(Tex::Plain).block(Vec3::new(0.0, -24.0, -10.0), Vec3::new(60.0, 0.1, 50.0), hex(0x150d38));
        g.tex(Tex::Lamp);
        for k in 0..15 {
            let a = -42.0 + 6.0 * k as f32;
            g.block(Vec3::new(a, -23.8, -10.0), Vec3::new(0.16, 0.05, 50.0), hot(k % 3));
            g.block(Vec3::new(0.0, -23.8, a - 6.0), Vec3::new(60.0, 0.05, 0.16), hot((k + 1) % 3));
        }
        let mut seed = 0;
        for row in 0..7 {
            for col in 0..9 {
                seed += 1;
                let (x, z) = (-24.0 + 6.0 * col as f32, 4.0 - 6.0 * row as f32);
                // Bajo la mesa, tejados bajos; a los lados y al fondo, cada vez más altos.
                let side = (x.abs() - 6.0).max(0.0) * 0.42 + (-z - 9.0).max(0.0) * 0.16;
                let top = -13.0 + side + 4.0 * dice(seed) + if x.abs() < 7.0 { -3.0 } else { 3.0 };
                tower(&mut g, x + dice(seed + 9) - 0.5, z, 1.7 + 0.5 * dice(seed + 4), top, seed);
            }
        }
        // Gradas flotantes.
        for s in [-1.0f32, 1.0] {
            for k in 0..3usize {
                deck(&mut g, seat_at(k * 2 + usize::from(s > 0.0)), 0.98, hot(k + usize::from(s > 0.0)));
            }
            // Arcos de luz alrededor de la pista.
            let arc: Vec<Vec3> = (0..=16).map(|k| { let a = PI * (0.5 + 0.5 * k as f32 / 16.0); Vec3::new(s * (7.6 + a.cos() * 1.6), -1.0 + a.sin() * 5.2, -7.2) }).collect();
            g.tex(Tex::Lamp).tube(&arc, 0.09, hot(usize::from(s > 0.0)));
        }
        g
    });
    let mut kids = vec![set];
    // Tráfico aéreo entre las torres.
    for k in 0..8usize {
        let mut car = Geo::new();
        car.tex(Tex::Metal).ellipsoid_res(Vec3::ZERO, Vec3::new(0.75, 0.2, 0.34), PLAYER_COLORS[k], 14, 8);
        car.tex(Tex::Lamp).ball(Vec3::new(0.7, 0.0, 0.16), 0.09, hex(0xfff4c8)).ball(Vec3::new(0.7, 0.0, -0.16), 0.09, hex(0xfff4c8)).ball(Vec3::new(-0.7, 0.0, 0.0), 0.11, hex(0xff3040));
        let s = if k % 2 == 0 { 1.0f32 } else { -1.0 };
        let e = kit.toy(car, put(-20.0 + 5.0 * k as f32, -5.5 - 3.5 * dice(k), 1.0 - 3.0 * k as f32, if s > 0.0 { 0.0 } else { PI }, 1.0));
        kit.commands.entity(e).insert(Cross { velocity: Vec3::X * s * (3.0 + 2.5 * dice(k + 3)), limit: 24.0 });
        kids.push(e);
    }
    let m = light_material(kit);
    for (k, x) in [-11.0f32, 11.0].into_iter().enumerate() {
        let e = kit.geo(beam(darken(hot(k), 0.62), 16.0, 1.6), &m, xyz(x, 5.5, -9.0).with_rotation(Quat::from_rotation_z(PI)));
        kit.commands.entity(e).insert((NotShadowCaster, Sway { base: Quat::from_rotation_z(PI), axis: Vec3::Z, amp: 0.4, speed: 0.6, phase: k as f32 * 2.0 }));
        kids.push(e);
    }
    kids.push(lamp(kit, Vec3::new(0.0, 5.5, 5.5), hex(0xffe8f8), 900_000.0, 15.0));
    kids.push(lamp(kit, Vec3::new(0.0, 5.5, -5.0), hex(0xe8f0ff), 900_000.0, 15.0));
    kids.push(crate::sky::dome(kit, hex(0x6a2a86), hex(0x120a34)));
    kids.extend(flurry(kit, 40, hex(0x9ff0ff), Vec3::new(9.0, 6.0, 8.0), 0.25, 0.03));
    kids
}

fn seat_at(k: usize) -> Vec3 {
    let s = if k.is_multiple_of(2) { -1.0f32 } else { 1.0 };
    let row = (k / 2) as f32;
    Vec3::new(s * (5.5 + 0.35 * row), 0.1 + 0.3 * row, 1.2 - 2.4 * row)
}

/// Pala: media luna de energía con su empuñadura. Mira hacia -z.
fn paddle(c: Color) -> Geo {
    let mut g = Geo::new();
    let arc = |r: f32| -> Vec<Vec3> { (0..=14).map(|k| { let q = k as f32 / 7.0 - 1.0; Vec3::new(q * HALF, 0.0, 0.26 * q * q * r) }).collect() };
    g.tex(Tex::Metal).tube(&arc(1.0).into_iter().map(|p| p + Vec3::Z * 0.13).collect::<Vec<_>>(), 0.13, hex(0xe8e4ff));
    g.tex(Tex::Lamp).tube(&arc(1.0), 0.12, lighten(c, 0.25));
    for s in [-1.0f32, 1.0] {
        g.ball(Vec3::new(s * HALF, 0.0, 0.3), 0.17, c);
    }
    g.tex(Tex::Metal).capsule(Vec3::new(0.0, 0.0, 0.15), Vec3::new(0.0, -0.05, 0.62), 0.09, 0.07, hex(0x8f84c8));
    g
}

fn at_ball(p: Vec2) -> Vec3 {
    Vec3::new(p.x, FLY, p.y)
}

fn setup(mut kit: Kit, session: Res<Session>, run: Res<Run>, mut rig: ResMut<CameraRig>) {
    let root = scene_root(&mut kit);
    let pair = run.duelists();
    let c = pair.map(|i| PLAYER_COLORS[i % 8]);
    let mut kids = scenery(&mut kit, c);
    for (k, i) in pair.into_iter().enumerate() {
        let e = player(&mut kit, &session, i, stand_at(k, 0.0), Anim::Aim);
        name_over(&mut kit, e, i, &session, if k == 0 { 2.1 } else { 1.95 });
        kids.push(e);
    }
    kids.extend(audience(&mut kit, &session, pair, |k| {
        let at = seat_at(k);
        Transform::from_translation(at).with_rotation(Quat::from_rotation_y(-at.x.signum() * 1.05)).with_scale(Vec3::splat(0.95))
    }));
    let paddles = [0, 1].map(|k| kit.toy(paddle(c[k]), Transform::IDENTITY));
    // Cada uno va sobre su propio disco, que lo lleva con la pala.
    for (k, p) in paddles.iter().enumerate() {
        let mut g = Geo::new();
        deck(&mut g, Vec3::new(0.0, 0.1 - FLY, STAND), 0.8, c[k]);
        let d = kit.toy(g, Transform::IDENTITY);
        kit.adopt(*p, &[d]);
    }
    let mut g = Geo::new();
    g.tex(Tex::Lamp).ball(Vec3::ZERO, R, Color::WHITE);
    let ball = kit.toy(g, Transform::from_translation(at_ball(Vec2::ZERO)));
    let add = light_material(&mut kit);
    let mut g = Geo::new();
    for (r, a) in [(0.36f32, 0.55f32), (0.5, 0.75), (0.68, 0.88)] {
        g.ellipsoid_res(Vec3::ZERO, Vec3::splat(r), darken(hex(0xbfe8ff), a), 18, 12);
    }
    let glow = kit.geo(g, &add, Transform::from_translation(at_ball(Vec2::ZERO)));
    let mut g = Geo::new();
    g.lathe(Vec3::ZERO, &[(1.0, 0.0), (0.86, 0.0)], 40, hex(0xbfe8ff));
    let ring = kit.geo(g, &add, Transform::from_scale(HIDDEN));
    let bulb = lamp(&mut kit, Vec3::Y * 0.6, hex(0xcfeaff), 260_000.0, 5.0);
    kit.adopt(ball, &[bulb]);
    let trails = [0, 1].map(|k| {
        let mesh = kit.cached_kind("pong: estela", pair[k], || {
            let mut g = Geo::new();
            g.ellipsoid_res(Vec3::ZERO, Vec3::splat(R), darken(c[k], 0.2), 14, 10);
            g
        });
        (0..14).map(|_| kit.commands.spawn((Mesh3d(mesh.clone()), MeshMaterial3d(add.clone()), Transform::from_scale(HIDDEN), NotShadowCaster)).id()).collect::<Vec<_>>()
    });
    // Un testigo por punto, a lo largo de cada fondo de la mesa.
    let lamps = [0, 1].map(|k| {
        let on = kit.cached_kind("pong: punto", pair[k], || {
            let mut g = Geo::new();
            g.tex(Tex::Lamp).ellipsoid_res(Vec3::ZERO, Vec3::new(0.15, 0.1, 0.15), lighten(c[k], 0.35), 16, 10);
            g
        });
        let off = kit.cached("pong: punto apagado", || {
            let mut g = Geo::new();
            g.tex(Tex::Metal).torus(Vec3::ZERO, 0.17, 0.04, hex(0xb8b0e8));
            g
        });
        let toy = kit.mats.toy.clone();
        (0..GOAL as usize)
            .map(|j| {
                let at = Vec3::new((j as f32 - 2.0) * 0.5, 1.02, end(k).signum() * (L + 0.27));
                kids.push(kit.commands.spawn((Mesh3d(off.clone()), MeshMaterial3d(toy.clone()), Transform::from_translation(at))).id());
                kit.commands.spawn((Mesh3d(on.clone()), MeshMaterial3d(toy.clone()), Transform::from_translation(at).with_scale(HIDDEN))).id()
            })
            .collect::<Vec<_>>()
    });
    kids.extend(paddles);
    kids.extend([ball, glow, ring]);
    kids.extend(trails.iter().flatten().chain(lamps.iter().flatten()));
    for e in [glow, ring] {
        kit.commands.entity(e).insert(NotShadowCaster);
    }
    kit.adopt(root, &kids);
    rig.cut_to(EYE, LOOK, FOV);
    let game = Match::new(rand::random_range(0..2));
    kit.commands.insert_resource(Arena { pair, game, paddles, ball, glow, ring, trails, path: vec![], lamps, last: 0, nerve: [0.0; 2], seen: 0.0, flash: [0.0; 2], cheer: None, ended: None });
}

const EYE: Vec3 = Vec3::new(0.0, 11.2, 13.6);
const LOOK: Vec3 = Vec3::new(0.0, 0.0, 0.35);
const FOV: f32 = 0.72;
/// Lo que se separa cada cual de su pala.
const STAND: f32 = 1.45;

fn stand_at(k: usize, x: f32) -> Transform {
    let s = end(k).signum();
    put(x, 0.1, s * (L + STAND), if k == 0 { PI } else { 0.0 }, 1.0)
}

fn play(mut kit: Kit, mut table: Table, mut s: ResMut<Arena>, mut actors: Query<(&Actor, &mut Transform, &mut AvatarAnim)>, mut tf: Query<&mut Transform, Without<Actor>>) {
    let s = &mut *s;
    let (n, t, dt, level, pair) = (table.n(), table.t(), table.dt(), table.level(), s.pair);
    s.seen += dt;
    let mut ev = Events::default();
    if s.ended.is_none() {
        let stick = [0, 1].map(|k| {
            if table.bot(pair[k]) {
                return s.game.bot(k, level, s.nerve[k], s.seen);
            }
            let x = table.tilt(pair[k]).x;
            // Zona muerta pequeña y respuesta suave en el centro.
            if x.abs() < 0.07 { 0.0 } else { x.signum() * (x.abs() * 1.25).min(1.0).powf(1.25) }
        });
        // A pasos cortos: a toda velocidad no puede atravesar una pala.
        let steps = (dt / 0.012).ceil().max(1.0);
        for _ in 0..steps as usize {
            let e = s.game.step(stick, 0.9 * rand::random::<f32>() - 0.45, dt / steps);
            ev = Events { served: ev.served | e.served, hit: ev.hit.or(e.hit), wall: ev.wall | e.wall, point: ev.point.or(e.point) };
        }
    }
    let ball = at_ball(s.game.ball);
    if ev.served {
        (s.seen, s.last) = (0.0, 1 - s.game.to);
        s.nerve = [gauss(0.0, 1.0), gauss(0.0, 1.0)];
        s.path.clear();
        sfx(&mut kit.commands, Sfx::Zap);
        kit.commands.write_message(Buzz(pair[s.game.to], Haptic::Turn));
    }
    if let Some((k, off)) = ev.hit {
        (s.last, s.seen, s.flash[k]) = (k, 0.0, 1.0);
        s.nerve[1 - k] = gauss(0.0, 1.0);
        let heat = (s.game.speed - START) / (TOP - START);
        burst(&mut kit, ball, accent(pair[k]), 8 + (heat * 10.0) as usize, 0.09, 3.0 + 3.0 * heat);
        sfx(&mut kit.commands, if heat > 0.55 { Sfx::Zap } else { Sfx::Pop });
        kit.commands.write_message(Buzz(pair[k], Haptic::Hit));
        table.rig.shake = 0.03 + 0.09 * heat;
        if off.abs() > 0.75 {
            pop_text(&mut kit, ball + Vec3::Y * 0.7, "¡Con efecto!", 26.0, accent(pair[k]), 0.8);
        } else if s.game.rally.is_multiple_of(5) {
            pop_text(&mut kit, Vec3::new(0.0, 2.0, 0.0), &format!("¡{} golpes!", s.game.rally), 40.0, hot(3), 0.9);
        }
    }
    if ev.wall {
        burst(&mut kit, ball, Color::WHITE, 5, 0.07, 2.4);
        sfx(&mut kit.commands, Sfx::Tick);
    }
    if let Some(k) = ev.point {
        s.cheer = Some((t, k));
        let at = Vec3::new(s.path.last().map_or(0.0, |p| p.x), FLY, end(1 - k) * 1.2);
        boom(&mut kit, at, 0.8);
        jolt(&mut kit, pair[1 - k]);
        kit.commands.write_message(Buzz(pair[k], Haptic::Good));
        sfx(&mut kit.commands, Sfx::Burst);
        s.path.clear();
        if s.game.over().is_none() {
            shout(&mut kit.commands, &format!("¡Punto para {}!", table.session.name(pair[k])), accent(pair[k]), 1.0);
        }
    }
    if s.ended.is_none() && let Some(w) = s.game.over() {
        s.ended = Some((t, w));
        match w {
            Some(k) => {
                hooray(&mut kit, Vec3::new(s.game.pads[k], 2.6, end(k) * 1.1));
                shout(&mut kit.commands, &format!("¡Gana {}!", table.session.name(pair[k])), accent(pair[k]), 2.0);
            }
            None => shout(&mut kit.commands, "¡Empate eléctrico!", hot(3), 2.0),
        }
        sfx(&mut kit.commands, Sfx::Fanfare);
    }
    // Esfera, halo, estela y anillo de saque.
    let over = s.ended.is_some();
    let live = !over && s.game.serve.is_none();
    if live && s.path.last().is_none_or(|p| p.distance(ball) > 0.24) {
        s.path.push(ball);
    }
    if let Ok(mut p) = tf.get_mut(s.ball) {
        *p = Transform::from_translation(ball).with_scale(if over { HIDDEN } else { Vec3::splat(1.0 + 0.12 * (t * 24.0).sin()) });
    }
    if let Ok(mut p) = tf.get_mut(s.glow) {
        let k = if over { 1e-3 } else { 1.0 + 0.5 * (s.game.speed - START) / (TOP - START) + 0.1 * (t * 17.0).sin() };
        *p = Transform::from_translation(ball).with_scale(Vec3::splat(k));
    }
    if let Ok(mut p) = tf.get_mut(s.ring) {
        *p = match s.game.serve {
            Some(left) if !over => Transform::from_translation(ball).with_scale(Vec3::splat(0.35 + 1.5 * (left / SERVE).max(0.0))),
            _ => Transform::from_scale(HIDDEN),
        };
    }
    for (who, trail) in s.trails.iter().enumerate() {
        for (k, e) in trail.iter().enumerate() {
            if let Ok(mut p) = tf.get_mut(*e) {
                let q = 1.0 - (k + 1) as f32 / 15.0;
                let to = match s.path.iter().rev().nth(k).filter(|_| live && who == s.last) {
                    Some(at) => Transform::from_translation(*at).with_scale(Vec3::splat(q * 1.05)),
                    None => Transform::from_scale(HIDDEN),
                };
                p.set_if_neq(to);
            }
        }
        for (j, e) in s.lamps[who].iter().enumerate() {
            if let Ok(mut p) = tf.get_mut(*e) {
                let want = if (j as u32) < s.game.points[who] { 1.0 } else { 1e-3 };
                p.scale = Vec3::splat(p.scale.x + (want - p.scale.x) * (1.0 - (-9.0 * dt).exp()));
            }
        }
        s.flash[who] = (s.flash[who] - dt * 4.0).max(0.0);
        if let Ok(mut p) = tf.get_mut(s.paddles[who]) {
            let back = 0.22 * s.flash[who];
            let z = end(who) + end(who).signum() * back;
            // La pala se ladea un poco al correr.
            *p = Transform::from_xyz(s.game.pads[who], FLY, z).with_rotation(Quat::from_rotation_y(if who == 0 { 0.0 } else { PI }) * Quat::from_rotation_z(-0.02 * s.game.push[who] * end(who).signum()));
        }
    }
    // La cámara respira un poco con la esfera.
    table.rig.speed = 2.0;
    table.rig.aim(EYE + Vec3::X * ball.x * 0.12, LOOK + Vec3::X * ball.x * 0.05, FOV);

    let ended = s.ended;
    let cheering = s.cheer.filter(|c| t < c.0 + 1.0).map(|c| c.1);
    for (a, mut p, mut anim) in &mut actors {
        let Some(k) = pair.iter().position(|i| *i == a.0) else {
            anim.play(if cheering.is_some() || ended.is_some() { Anim::Party } else if a.0 % 2 == 0 { Anim::Cheer } else { Anim::Wave });
            continue;
        };
        *p = stand_at(k, s.game.pads[k]);
        anim.play(match (ended, cheering) {
            (Some((_, Some(w))), _) => if w == k { Anim::Party } else { Anim::Sad },
            (Some(_), _) => Anim::Think,
            (_, Some(w)) => if w == k { Anim::Cheer } else { Anim::Sad },
            _ => if s.flash[k] > 0.3 { Anim::Chop } else { Anim::Aim },
        });
        if ended.is_some() {
            p.rotation = Quat::IDENTITY;
        }
    }
    let [a, b] = s.game.points;
    let gold = s.game.t >= LIMIT;
    table.clock(match gold {
        true => format!("{a} a {b} · ¡Punto de oro!"),
        false => format!("{a} a {b} · {}", (LIMIT - s.game.t).max(0.0).ceil()),
    });
    for (k, i) in pair.into_iter().enumerate() {
        table.score(i, format!("{} {}", s.game.points[k], if s.game.points[k] == 1 { "punto" } else { "puntos" }));
        let mine = s.game.vel.y * end(k) > 0.0;
        let text = match s.game.serve {
            _ if over => "¡Fin del partido!".to_string(),
            Some(_) => format!("Vais {} a {}. {}", s.game.points[k], s.game.points[1 - k], if s.game.to == k { "¡Viene hacia ti!" } else { "Sale hacia tu rival" }),
            None => format!("{}{}", if k == 0 { "Eres la pala de abajo. " } else { "Eres la pala de arriba. " }, if mine { "¡Devuélvela!" } else { "¡Colócate!" }),
        };
        table.pad(i, text, !over, Pad::Tilt { flat: true });
    }
    for i in (0..n).filter(|i| !pair.contains(i)) {
        table.score(i, "En la grada");
        table.button(i, "¡Anima desde la grada!", false);
    }
    if let Some((_, w)) = ended.filter(|e| t > e.0 + 2.4) {
        if s.game.best > 0 {
            for i in pair {
                table.record(i, s.game.best as f32);
            }
        }
        let best = s.game.best;
        table.run.finish(duel(n, pair, w, [0, 1].map(|k| format!("{} a {} · {best} golpes seguidos", s.game.points[k], s.game.points[1 - k]))));
    }
}

pub fn miniature(kit: &mut Kit, kids: &mut Vec<Entity>) -> (Vec3, Vec3, f32, Color) {
    let c = [SKY, PLAYER_COLORS[1]];
    kids.extend(scenery(kit, c));
    for (k, x) in [0.95f32, -0.9].into_iter().enumerate() {
        let yaw = if k == 0 { 0.0 } else { PI };
        kids.push(kit.toy(paddle(c[k]), Transform::from_xyz(x, FLY, end(k)).with_rotation(Quat::from_rotation_y(yaw))));
        kids.push(kit.avatar_playing(&dressed(k, k as u8), stand_at(k, x), [Anim::Aim, Anim::Cheer][k], 0.3));
    }
    let mut g = Geo::new();
    g.tex(Tex::Lamp).ball(Vec3::ZERO, R * 1.5, Color::WHITE);
    kids.push(kit.toy(g, xyz(0.55, FLY, 0.9)));
    kids.push(neon(kit, "PING-PONG", Vec2::new(5.6, 1.35), hot(1), xyz(0.0, 3.0, -9.4)));
    let add = light_material(kit);
    let mut g = Geo::new();
    for k in 0..12 {
        let q = k as f32 / 12.0;
        g.ellipsoid_res(Vec3::new(0.55 - 1.35 * q, FLY, 0.9 - 4.6 * q), Vec3::splat(R * (1.9 - 1.5 * q)), darken(c[1], 0.5 + 0.3 * q), 14, 10);
    }
    kids.push(kit.geo(g, &add, Transform::IDENTITY));
    (Vec3::new(5.4, 4.9, 11.4), Vec3::new(0.3, 1.0, -0.4), 0.56, hex(0x3a1a78))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(m: &mut Match, stick: impl Fn(&Match) -> [f32; 2], secs: f32) -> Vec<Events> {
        (0..(secs / 0.01) as usize).map(|_| m.step(stick(m), 0.0, 0.01)).collect()
    }

    #[test]
    fn every_hit_speeds_it_up_and_the_edge_opens_the_angle() {
        let mut m = Match::new(0);
        run(&mut m, |_| [0.0; 2], SERVE + 0.02);
        assert!(m.vel.y > 0.0 && m.vel.x == 0.0, "saca recto hacia abajo");
        m.pads[0] = -0.5;
        while m.rally == 0 {
            m.step([0.0; 2], 0.0, 0.01);
        }
        assert!(m.vel.x > 2.0 && m.vel.y < 0.0, "con el borde derecho, sale a la derecha: {:?}", m.vel);
        assert!((m.vel.length() - START * RISE).abs() < 1e-3);
        // Devolverla mil veces no pasa del tope ni la deja en horizontal.
        for _ in 0..60_000 {
            m.pads = [m.ball.x, m.ball.x + 0.3];
            m.step([0.0; 2], 0.0, 0.01);
            assert!(m.vel.length() < TOP + 2.0 && m.vel.y.abs() > 2.0, "{:?}", m.vel);
        }
        assert_eq!(m.points, [0, 0]);
        assert!(m.best > 100);
    }

    #[test]
    fn missing_gives_the_point_and_the_loser_receives() {
        let mut m = Match::new(1);
        m.pads[1] = 2.0;
        let ev = run(&mut m, |_| [0.0; 2], 2.6);
        assert!(ev.iter().any(|e| e.point == Some(0)));
        assert_eq!((m.points, m.to), ([1, 0], 1));
    }

    #[test]
    fn the_bell_the_golden_point_and_the_draw() {
        let mut m = Match::new(0);
        m.points = [2, 3];
        assert_eq!(m.over(), None);
        m.t = LIMIT;
        assert_eq!(m.over(), Some(Some(1)));
        m.points = [3, 3];
        assert_eq!(m.over(), None, "punto de oro");
        m.points = [4, 3];
        assert_eq!(m.over(), Some(Some(0)));
        (m.points, m.t) = ([3, 3], LIMIT + GOLDEN);
        assert_eq!(m.over(), Some(None));
        (m.points, m.t) = ([5, 0], 9.0);
        assert_eq!(m.over(), Some(Some(0)));
    }

    #[test]
    fn the_forecast_counts_the_bounces() {
        let mut m = Match::new(0);
        m.serve = None;
        m.vel = Vec2::new(5.0, 4.0);
        let x = m.forecast(0).unwrap();
        assert_eq!(m.forecast(1), None);
        while m.ball.y < L - 0.05 {
            m.pads[0] = -9.0;
            m.step([0.0; 2], 0.0, 0.002);
        }
        assert!((m.ball.x - x).abs() < 0.12, "{x} {}", m.ball.x);
    }

    #[test]
    fn robots_share_the_wins_and_there_are_rallies() {
        for level in [Difficulty::Easy, Difficulty::Medium, Difficulty::Hard] {
            let (mut wins, mut secs, mut best, mut points) = ([0; 2], 0.0, 0, 0);
            for g in 0..80 {
                let mut m = Match::new(g % 2);
                let (mut nerve, mut seen) = ([0.0; 2], 0.0);
                let w = loop {
                    if let Some(w) = m.over() {
                        break w;
                    }
                    let ev = m.step([0, 1].map(|k| m.bot(k, level, nerve[k], seen)), rand::random::<f32>() - 0.5, 0.015);
                    seen += 0.015;
                    if ev.hit.is_some() || ev.served {
                        (seen, nerve) = (0.0, [gauss(0.0, 1.0), gauss(0.0, 1.0)]);
                    }
                };
                if let Some(k) = w {
                    wins[k] += 1;
                }
                (secs, best, points) = (secs + m.t, best + m.best, points + m.points[0] + m.points[1]);
            }
            println!("{level:?}: {wins:?} de 80, {:.1} s, peloteo {:.1}, puntos {:.1}", secs / 80.0, best as f32 / 80.0, points as f32 / 80.0);
            assert!(wins.iter().all(|w| *w >= 18), "{level:?}: {wins:?}");
            assert!(secs / 80.0 > 15.0);
        }
    }
}
