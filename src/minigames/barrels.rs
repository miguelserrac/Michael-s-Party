//! Barriles: frena el tuyo lo más cerca posible de la cabeza sin que te aplaste.

use bevy::prelude::*;

use super::decor::*;
use super::shared::{fence, flurry, meadow};
use super::table::Sway;
use super::*;
use crate::avatar::build::TOP;
use crate::avatar::{Anim, AvatarAnim};
use crate::booth::dressed;
use crate::props;
use crate::textures::Tex;
use crate::ui::world::{WorldLabel, tag};

pub const ROUNDS: usize = 3;
/// Altura inicial sobre la cabeza, en unidades (1 unidad = 1 m).
const HEIGHT: f32 = 4.2;
const SPACING: f32 = 1.75;

/// Caída con velocidad inicial y aceleración propias de cada ronda.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Drop {
    pub v0: f32,
    pub accel: f32,
}

impl Drop {
    /// Cada ronda es más viva; el azar impide aprenderse el ritmo.
    pub fn for_round(round: usize, luck: f32) -> Self {
        Self { v0: 0.4 + 0.3 * luck, accel: [3.2, 5.0, 7.4][round.min(2)] * (0.85 + 0.35 * luck) }
    }

    /// Distancia a la cabeza tras `t` segundos; negativa si ya ha aplastado.
    pub fn gap(&self, t: f32) -> f32 {
        HEIGHT - self.v0 * t - 0.5 * self.accel * t * t
    }

    /// Instante en que la distancia vale `gap`.
    pub fn time_at(&self, gap: f32) -> f32 {
        let d = HEIGHT - gap;
        ((self.v0 * self.v0 + 2.0 * self.accel * d).sqrt() - self.v0) / self.accel
    }
}

/// Distancia a la que frenará la CPU, decidida al empezar la ronda. Negativa = se pasa de
/// lista y acaba aplastada.
pub fn bot_gap(d: Difficulty) -> f32 {
    let (fail, mean, sd, lo, hi) = d.pick((0.25, 1.1, 0.35, 0.45, 2.4), (0.1, 0.5, 0.16, 0.2, 1.0), (0.04, 0.2, 0.07, 0.04, 0.45));
    if rand::random::<f32>() < fail { -0.5 } else { gauss(mean, sd).clamp(lo, hi) }
}

/// Puntos de una ronda: tantos como rivales peores haya. Aplastado, ninguno.
pub fn round_points(gaps: &[Option<f32>]) -> Vec<u32> {
    let score: Vec<f32> = gaps.iter().map(|g| g.unwrap_or(f32::INFINITY)).collect();
    let n = gaps.len();
    places(&score)
        .into_iter()
        .zip(gaps)
        .map(|(p, g)| if g.is_some() { (n + 1 - p) as u32 } else { 0 })
        .collect()
}

/// Clasificación final por puntos; a igualdad, menor suma de distancias.
pub fn final_outcomes(history: &[Vec<Option<f32>>]) -> Vec<Outcome> {
    let n = history.first().map_or(0, Vec::len);
    let mut points = vec![0u32; n];
    let mut sum = vec![0.0f32; n];
    let mut best = vec![None::<f32>; n];
    for round in history {
        for (i, p) in round_points(round).into_iter().enumerate() {
            points[i] += p;
            sum[i] += round[i].unwrap_or(HEIGHT);
            if let Some(g) = round[i] {
                best[i] = Some(best[i].map_or(g, |b: f32| b.min(g)));
            }
        }
    }
    let score: Vec<(i64, f32)> = (0..n).map(|i| (-(points[i] as i64), sum[i])).collect();
    places(&score)
        .into_iter()
        .enumerate()
        .map(|(i, place)| {
            let pts = if points[i] == 1 { "1 punto".into() } else { format!("{} puntos", points[i]) };
            let detail = match best[i] {
                Some(b) => format!("{pts} · mejor: {} cm", decimal(b * 100.0, 1)),
                None => format!("{pts} · ¡hecho una tortilla!"),
            };
            Outcome { place, detail }
        })
        .collect()
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Stage {
    Hang(f32),
    Fall,
    Reveal,
}

#[derive(Resource)]
struct Barrels {
    stage: Stage,
    t: f32,
    drop: Drop,
    /// Instante de frenado de cada uno.
    stopped: Vec<Option<f32>>,
    crushed: Vec<bool>,
    plan: Vec<f32>,
    history: Vec<Vec<Option<f32>>>,
    heads: Vec<f32>,
}

impl Barrels {
    fn reset(&mut self, difficulty: Difficulty) {
        let n = self.heads.len();
        self.stage = Stage::Hang(0.6 + rand::random::<f32>());
        self.t = 0.0;
        self.drop = Drop::for_round(self.history.len(), rand::random());
        self.stopped = vec![None; n];
        self.crushed = vec![false; n];
        self.plan = (0..n).map(|_| self.drop.time_at(bot_gap(difficulty))).collect();
    }
}

#[derive(Component)]
struct Barrel(usize);
#[derive(Component)]
struct Cable(usize);
#[derive(Component)]
struct RoundTag;
#[derive(Component)]
struct Debris {
    velocity: Vec3,
    spin: Vec3,
}

pub fn plugin(app: &mut App) {
    crate::rehearsal::learn(app, Game::Minigame(MinigameId::Barrels), setup);
    app.add_systems(OnEnter(Screen::Minigame), setup.in_set(MinigameSet::Setup).run_if(is(MinigameId::Barrels)))
        .add_systems(Update, (play, debris).chain().in_set(MinigameSet::Play).run_if(playing(MinigameId::Barrels)));
}

fn column(i: usize, n: usize) -> f32 {
    (i as f32 - (n as f32 - 1.0) / 2.0) * SPACING
}

/// Altura de la viga de la que cuelgan los barriles.
const BEAM: f32 = TOP + HEIGHT + 1.75;

/// Distancia de la cámara para que quepan todos: la misma cuenta que `front_camera`.
fn distance(n: usize) -> f32 {
    ((n as f32 * SPACING + 3.2) / 2.0 / 0.55).max(12.6)
}

/// Granero rojo con su tejado quebrado, portón y pajar encendido.
fn barn() -> Geo {
    let mut g = Geo::new();
    let (red, white) = (hex(0xc8402f), hex(0xfff3e2));
    let shape = [(-2.6, 0.0), (2.6, 0.0), (2.6, 2.7), (1.75, 4.1), (0.0, 4.9), (-1.75, 4.1), (-2.6, 2.7)].map(|(x, y)| Vec2::new(x, y));
    g.tex(Tex::Wood).prism(&shape, 5.0, xyz(0.0, 0.0, -2.5), red);
    // Tablas verticales de la fachada.
    for k in 0..13 {
        let x = -2.4 + 0.4 * k as f32;
        g.block(Vec3::new(x, 1.35, 0.02), Vec3::new(0.012, 1.35, 0.02), darken(red, 0.3));
    }
    for w in shape[2..].windows(2) {
        let (m, d) = ((w[0] + w[1]) / 2.0, w[1] - w[0]);
        let q = Quat::from_rotation_z(d.y.atan2(d.x));
        g.tex(Tex::Brick).block_q(m.extend(-2.4) + q * Vec3::NEG_Y * 0.06, q, Vec3::new(d.length() / 2.0 + 0.1, 0.09, 2.85), hex(0x9a8fa0));
        g.tex(Tex::Wood).block_q(m.extend(0.42), q, Vec3::new(d.length() / 2.0 + 0.1, 0.12, 0.05), white);
    }
    for s in [-1.0f32, 1.0] {
        // Las dos hojas del portón, con su aspa blanca.
        let c = Vec3::new(s * 0.72, 1.05, 0.06);
        g.block(c, Vec3::new(0.68, 1.05, 0.05), darken(red, 0.12));
        for (x, y, w, h) in [(0.0, 1.0, 0.7, 0.07), (0.0, -1.0, 0.7, 0.07), (0.64, 0.0, 0.07, 1.05), (-0.64, 0.0, 0.07, 1.05)] {
            g.block(c + Vec3::new(x, y, 0.06), Vec3::new(w, h, 0.03), white);
        }
        for a in [-1.0f32, 1.0] {
            g.block_q(c + Vec3::Z * 0.05, Quat::from_rotation_z(a * 1.0), Vec3::new(1.12, 0.055, 0.025), white);
        }
        g.block(Vec3::new(s * 2.55, 1.35, 0.03), Vec3::new(0.08, 1.35, 0.06), white);
    }
    g.block(Vec3::new(0.0, 3.35, 0.03), Vec3::new(0.72, 0.68, 0.05), white);
    g.tex(Tex::Lamp).block(Vec3::new(0.0, 3.35, 0.07), Vec3::new(0.6, 0.56, 0.03), hex(0xffc25c));
    g.append(&hay(), put(0.0, 2.72, 0.3, 0.0, 0.75));
    g.tex(Tex::Wood).block(Vec3::new(0.0, 4.5, 0.6), Vec3::new(0.07, 0.07, 0.75), WALNUT);
    g
}

/// Torre del molino, de unos 7 de alto. Las aspas van aparte: `sails`.
fn mill() -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Masonry).lathe(Vec3::ZERO, &[(1.75, 0.0), (1.6, 0.5), (1.12, 5.2), (1.28, 5.3), (1.28, 5.5), (0.0, 5.5)], 26, hex(0xfff0dc));
    g.tex(Tex::Brick).lathe(Vec3::Y * 5.45, &[(1.45, 0.0), (1.15, 0.75), (0.5, 1.4), (0.0, 1.55)], 26, hex(0xff9c78));
    g.tex(Tex::Wood).rounded_box(Vec3::new(0.0, 0.95, 1.48), Vec3::new(0.45, 0.9, 0.14), 0.1, hex(0x3e8f86));
    for (y, z) in [(2.7, 1.4), (4.3, 1.24)] {
        g.tex(Tex::Wood).rounded_box(Vec3::new(0.0, y, z), Vec3::new(0.32, 0.4, 0.1), 0.05, WALNUT);
        g.tex(Tex::Lamp).block(Vec3::new(0.0, y, z + 0.1), Vec3::new(0.24, 0.31, 0.03), hex(0xffd488));
    }
    g.tex(Tex::Wood).cylinder_z(Vec3::new(0.0, 5.75, 1.4), 0.16, 0.5, WALNUT);
    g
}

fn sails() -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Wood).cylinder_z(Vec3::ZERO, 0.3, 0.16, WALNUT);
    for k in 0..4 {
        let q = Quat::from_rotation_z(k as f32 * std::f32::consts::FRAC_PI_2);
        g.tex(Tex::Wood).block_q(q * Vec3::Y * 1.75, q, Vec3::new(0.06, 1.75, 0.05), WALNUT);
        for j in 0..6 {
            g.block_q(q * Vec3::new(0.33, 0.85 + 0.48 * j as f32, 0.0), q, Vec3::new(0.36, 0.03, 0.03), OAK);
        }
        g.tex(Tex::Cloth).block_q(q * Vec3::new(0.38, 2.05, -0.03), q, Vec3::new(0.3, 1.3, 0.015), if k % 2 == 0 { hex(0xfff6e4) } else { hex(0xff8f70) });
    }
    g
}

/// Vaca pinta de cara a +X, pastando.
fn cow() -> Geo {
    let mut g = Geo::new();
    let (hide, spot, pink) = (hex(0xfffaf2), hex(0x4a3a3c), hex(0xffb0a8));
    g.tex(Tex::Hair).ellipsoid(Vec3::Y * 0.92, Vec3::new(0.78, 0.44, 0.42), hide);
    for (x, y, z, r) in [(0.3, 1.08, 0.24, 0.26), (-0.36, 0.95, 0.3, 0.24), (-0.1, 1.27, -0.05, 0.27)] {
        g.ellipsoid_res(Vec3::new(x, y, z), Vec3::new(r, r * 0.8, 0.16), spot, 14, 9);
    }
    for (x, z) in [(-0.5, 0.24), (-0.5, -0.24), (0.48, 0.24), (0.48, -0.24)] {
        g.capsule(Vec3::new(x, 0.7, z), Vec3::new(x, 0.1, z), 0.13, 0.085, hide);
        g.capsule(Vec3::new(x, 0.1, z), Vec3::new(x, 0.05, z), 0.095, 0.1, spot);
    }
    g.capsule(Vec3::new(0.66, 1.05, 0.0), Vec3::new(1.0, 0.98, 0.0), 0.27, 0.2, hide);
    g.ellipsoid_res(Vec3::new(1.08, 0.98, 0.0), Vec3::new(0.27, 0.24, 0.23), spot, 16, 10);
    g.tex(Tex::Skin).ellipsoid_res(Vec3::new(1.28, 0.86, 0.0), Vec3::new(0.16, 0.15, 0.19), pink, 16, 10);
    g.ellipsoid_res(Vec3::new(-0.28, 0.5, 0.0), Vec3::new(0.2, 0.14, 0.18), pink, 14, 9);
    for s in [-1.0f32, 1.0] {
        g.tex(Tex::Plain).ball(Vec3::new(1.22, 1.06, s * 0.17), 0.045, Color::WHITE).ball(Vec3::new(1.25, 1.06, s * 0.185), 0.026, spot);
        g.tex(Tex::Hair).ellipsoid_res(Vec3::new(0.95, 1.13, s * 0.3), Vec3::new(0.06, 0.07, 0.15), spot, 10, 7);
        g.tex(Tex::Plain).capsule(Vec3::new(0.98, 1.2, s * 0.13), Vec3::new(1.0, 1.36, s * 0.2), 0.045, 0.015, hex(0xf3dfb8));
        g.ball(Vec3::new(1.41, 0.88, s * 0.07), 0.022, darken(pink, 0.45));
    }
    g.tex(Tex::Hair).tube(&[Vec3::new(-0.75, 1.1, 0.0), Vec3::new(-0.95, 0.95, 0.03), Vec3::new(-0.96, 0.55, 0.05)], 0.028, hide).ball(Vec3::new(-0.96, 0.5, 0.05), 0.075, spot);
    g
}

/// Gallina de cara a +X; el origen está en las patas, para que picotee al balancearse.
fn hen(c: Color) -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Hair).ellipsoid(Vec3::Y * 0.27, Vec3::new(0.2, 0.17, 0.15), c).capsule(Vec3::new(0.1, 0.32, 0.0), Vec3::new(0.19, 0.5, 0.0), 0.1, 0.075, c);
    for k in 0..3 {
        g.ellipsoid_res(Vec3::new(-0.2 - 0.03 * k as f32, 0.36 + 0.06 * k as f32, 0.0), Vec3::new(0.09, 0.06, 0.05), darken(c, 0.12 * k as f32), 10, 7);
        g.tex(Tex::Plain).ball(Vec3::new(0.15 + 0.045 * k as f32, 0.585 - 0.01 * k as f32, 0.0), 0.034, hex(0xe5383b)).tex(Tex::Hair);
    }
    g.tex(Tex::Plain).ball(Vec3::new(0.25, 0.44, 0.0), 0.03, hex(0xe5383b));
    g.append(Geo::new().cone(Vec3::ZERO, 0.035, 0.09, hex(0xffa52e)), xyz(0.25, 0.51, 0.0).with_rotation(Quat::from_rotation_z(-std::f32::consts::FRAC_PI_2)));
    for s in [-1.0f32, 1.0] {
        g.ball(Vec3::new(0.225, 0.535, s * 0.055), 0.016, COAL);
        g.tex(Tex::Hair).ellipsoid_res(Vec3::new(-0.02, 0.29, s * 0.14), Vec3::new(0.13, 0.09, 0.035), darken(c, 0.1), 10, 7);
        g.tex(Tex::Plain).capsule(Vec3::new(0.0, 0.14, s * 0.06), Vec3::new(0.02, 0.0, s * 0.06), 0.012, 0.014, hex(0xffa52e));
    }
    g
}

fn sunflower(h: f32, seed: usize) -> Geo {
    let mut g = Geo::new();
    let top = Vec3::new(0.12 * (dice(seed) - 0.5), h, 0.08);
    g.tex(Tex::Leaf).tube(&[Vec3::ZERO, Vec3::new(-top.x, h * 0.5, 0.0), top], 0.03, hex(0x5fa03c));
    for (k, s) in [-1.0f32, 1.0].into_iter().enumerate() {
        g.ellipsoid_res(Vec3::new(s * 0.17, h * (0.4 + 0.18 * k as f32), 0.02), Vec3::new(0.18, 0.035, 0.09), hex(0x74b845), 10, 6);
    }
    let q = Quat::from_rotation_x(-0.2);
    for k in 0..12 {
        let a = Quat::from_rotation_z(k as f32 * std::f32::consts::FRAC_PI_6);
        g.tex(Tex::Cloth).append(Geo::new().tex(Tex::Cloth).ellipsoid_res(Vec3::Y * 0.21, Vec3::new(0.06, 0.13, 0.02), if k % 2 == 0 { hex(0xffc91f) } else { hex(0xffa91a) }, 8, 5), Transform::from_translation(top).with_rotation(q * a));
    }
    g.tex(Tex::Bark).ellipsoid_res(top + Vec3::Z * 0.02, Vec3::new(0.14, 0.14, 0.06), hex(0x6b3f22), 14, 9);
    g
}

/// La granja a media tarde: patio de tierra, pórtico con poleas, granero, molino, maizal y animales.
fn scenery(kit: &mut Kit, n: usize) -> Vec<Entity> {
    let edge = n as f32 * SPACING / 2.0 + 0.9;
    let mut kids = crate::sky::spawn(kit, hex(0xffecc4), hex(0x3f9cec));
    let mill_at = Vec3::new(6.4, 0.3, -14.5);
    let set = kit.scenery("barrels", n, || {
        let mut g = Geo::new();
        meadow(&mut g, Tex::Grass, -0.03, 15.0, 90.0, hex(0xdfe6a0));
        // Patio de tierra batida, con el camino que lleva al granero.
        let mut yard = Geo::new();
        yard.tex(Tex::Sand).surface(60, 6, true, |u, v| {
            let a = -u * std::f32::consts::TAU;
            let r = (1.0 - v) * (1.0 + 0.05 * (a * 5.0).sin() + 0.035 * (a * 11.0).cos());
            Vec3::new(a.cos() * r, 0.012, a.sin() * r)
        }, |p, _| mix(hex(0xffe2ac), hex(0xe3b878), (p.length() * 1.3 - 0.55).clamp(0.0, 1.0)));
        g.append(&yard, xyz(0.0, 0.0, 0.6).with_scale(Vec3::new(edge + 6.0, 1.0, 5.2)));
        g.tex(Tex::Sand).surface(6, 14, false, |u, v| {
            let z = -3.5 - 7.6 * v;
            Vec3::new(-4.6 * v * v + (u - 0.5) * (2.6 - 0.5 * v), 0.008, z)
        }, |_, _| hex(0xf2cf94));
        for k in 0..26 {
            let p = Vec3::new((dice(k) * 2.0 - 1.0) * (edge + 4.0), 0.0, -3.4 + 7.4 * dice(k + 50));
            if p.z.abs() > 1.1 {
                g.append(&props::rock(hex(0xe0cdb0), k as f32), put(p.x, 0.0, p.z, k as f32, 0.16 + 0.2 * dice(k + 7)));
            }
        }
        // Valla con girasoles, abierta en el centro para el camino.
        for s in [-1.0f32, 1.0] {
            fence(&mut g, Vec3::new(s * 1.7, 0.0, -4.9), Vec3::new(s * 24.0, 0.0, -5.6), 1.0, hex(0xfff6e6));
            for k in 0..13usize {
                let x = s * (2.3 + 0.95 * k as f32);
                if k % 3 == 2 {
                    g.append(&props::flowers([CORAL, Color::WHITE, PINK][k / 3 % 3], k as f32), put(x, 0.0, -4.5, 0.0, 1.5));
                } else {
                    g.append(&sunflower(1.35 + 0.5 * dice(k + (s > 0.0) as usize * 20), k), put(x, 0.0, -5.35, 0.4 * (dice(k) - 0.5), 1.15));
                }
                g.append(&tuft(hex(0x8fbf4a), k * 3), put(x + 0.4, 0.0, -4.6 + 0.3 * dice(k), 0.0, 1.0));
            }
            // Pacas y barriles de repuesto, fuera del pórtico.
            let x = s * (edge + 1.5);
            g.append(&hay(), put(x, 0.0, -2.9, 0.15 * s, 1.15));
            g.append(&hay(), put(x + s * 1.45, 0.0, -3.0, -0.12, 1.15));
            g.append(&hay(), put(x + s * 0.7, 0.83, -2.95, 0.1, 1.15));
            g.append(&props::barrel(PLAYER_COLORS[if s < 0.0 { 2 } else { 5 }]), put(x + s * 0.4, 0.0, -1.5, 0.0, 0.85));
            // Primer plano: barril tumbado, manzanas y hierba alta en las esquinas.
            let (z, w) = (3.4, (distance(n) - 3.4) * 0.55);
            g.append(&crate_box(1.15, Some(if s < 0.0 { hex(0xe8402f) } else { hex(0xffb52e) })), put(s * (w - 0.45), 0.0, z, 0.35 * s, 1.0));
            g.append(&props::barrel(PLAYER_COLORS[if s < 0.0 { 5 } else { 0 }]), Transform::from_xyz(s * (w + 0.55), 0.62, z - 0.9).with_rotation(Quat::from_rotation_y(0.9 * s) * Quat::from_rotation_z(std::f32::consts::FRAC_PI_2)).with_scale(Vec3::splat(1.2)));
            for k in 0..4usize {
                g.append(&tuft(hex(0x9ac24e), k * 7), put(s * (w - 1.5 + 0.5 * k as f32), 0.0, z + 0.9 - 0.2 * k as f32, 0.0, 1.35));
            }
        }
        // Granero, silo, molino, maizal y arboleda.
        g.append(&barn(), put(-5.0, 0.0, -12.0, 0.28, 1.05));
        g.tex(Tex::Metal).cylinder(Vec3::new(-9.4, 0.0, -14.0), 1.35, 5.4, 0.05, hex(0xe6e0d6));
        for k in 0..5 {
            g.torus(Vec3::new(-9.4, 0.8 + 1.05 * k as f32, -14.0), 1.36, 0.05, hex(0xb9b6b8));
        }
        g.ellipsoid(Vec3::new(-9.4, 5.4, -14.0), Vec3::new(1.38, 1.0, 1.38), hex(0xd0705a));
        g.append(&mill(), put(mill_at.x, mill_at.y, mill_at.z, -0.25, 1.1));
        for r in 0..4usize {
            for k in 0..16usize {
                let id = r * 16 + k;
                let (x, z) = (9.4 + 0.75 * k as f32, -8.4 - 0.95 * r as f32);
                let h = 1.0 + 0.35 * dice(id);
                g.tex(Tex::Leaf).capsule(Vec3::new(x, 0.0, z), Vec3::new(x, h, z), 0.035, 0.02, hex(0x86b04a));
                for j in 0..3 {
                    let a = dice(id + j) * std::f32::consts::TAU;
                    let base = Vec3::new(x, h * (0.3 + 0.22 * j as f32), z);
                    let d = Vec3::new(a.cos(), 0.0, a.sin()) * 0.34;
                    g.tube_tapered(&[base, base + d * 0.6 + Vec3::Y * 0.2, base + d + Vec3::Y * 0.08], |t| 0.045 * (1.0 - 0.8 * t), hex(0xa4c653));
                }
                if id.is_multiple_of(2) {
                    g.tex(Tex::Hair).capsule(Vec3::new(x + 0.07, h * 0.62, z + 0.05), Vec3::new(x + 0.11, h * 0.82, z + 0.07), 0.06, 0.04, hex(0xffd23a));
                }
            }
        }
        grove(&mut g, 22, 11, [-30.0, 30.0, -31.0, -17.5], 2.1, false, |_| false);
        grove(&mut g, 5, 90, [-20.0, -11.0, -13.0, -7.5], 1.5, false, |_| false);
        hills(&mut g, Tex::Grass, -1.5, -52.0, hex(0xb9cf8c));
        g
    });
    kids.push(set);
    let turn = Quat::from_rotation_y(-0.25);
    let blades = kit.toy(sails(), Transform::from_translation(mill_at + turn * Vec3::new(0.0, 5.75, 2.0) * 1.1).with_rotation(turn).with_scale(Vec3::splat(1.1)));
    kit.commands.entity(blades).insert(Sway { base: turn, axis: Vec3::Z, amp: 2.6, speed: 0.22, phase: 0.4 });
    kids.push(blades);
    // Vacas que pastan y gallinas que picotean por el patio.
    for (x, z, yaw, s) in [(1.6, -8.4, 0.35, 1.0), (4.0, -9.6, 2.6, 0.9), (-9.6, -7.6, -0.3, 1.0)] {
        let e = kit.toy(cow(), put(x, 0.0, z, yaw, s));
        kit.commands.entity(e).insert(Sway { base: Quat::from_rotation_y(yaw), axis: Vec3::Y, amp: 0.12, speed: 0.5, phase: x });
        kids.push(e);
    }
    for (k, (x, z)) in [(-0.6, -3.6), (0.5, -2.9), (edge + 0.1, -2.2), (-edge - 0.3, 1.9), (edge + 1.0, 1.2)].into_iter().enumerate() {
        let base = Quat::from_rotation_y([0.4, 2.8, 2.5, 0.5, 3.4][k]);
        let e = kit.toy(hen([hex(0xfff6e8), hex(0xc8743a), hex(0x6a4a44)][k % 3]), Transform::from_xyz(x, 0.0, z).with_rotation(base).with_scale(Vec3::splat(1.15)));
        kit.commands.entity(e).insert(Sway { base: base * Quat::from_rotation_z(-0.3), axis: Vec3::Z, amp: 0.34, speed: 3.1 + 0.6 * k as f32, phase: k as f32 * 1.7 });
        kids.push(e);
    }
    kids.extend(flurry(kit, 34, hex(0xfff0b4), Vec3::new(9.0, 6.5, 5.0), 0.07, 0.022));

    // Pórtico del que cuelgan los barriles: tornapuntas, poleas y banderines.
    let set = kit.scenery("barrels: pórtico", n, || {
        let mut g = Geo::new();
        let (wood, dark) = (hex(0xe08a54), hex(0xa85a34));
        for s in [-1.0f32, 1.0] {
            g.tex(Tex::Wood).rounded_box(Vec3::new(s * edge, BEAM / 2.0, -0.3), Vec3::new(0.2, BEAM / 2.0, 0.2), 0.08, wood);
            g.rounded_box(Vec3::new(s * edge, 0.16, -0.3), Vec3::new(0.46, 0.16, 0.46), 0.08, dark);
            g.capsule(Vec3::new(s * edge, BEAM - 1.5, -0.3), Vec3::new(s * (edge - 1.3), BEAM - 0.1, -0.3), 0.1, 0.1, dark);
            g.capsule(Vec3::new(s * (edge + 0.95), 0.05, -0.3), Vec3::new(s * edge, 2.1, -0.3), 0.1, 0.1, dark);
            g.tex(Tex::Metal);
            for y in [0.55, 3.2, BEAM - 1.7] {
                g.block(Vec3::new(s * edge, y, -0.3), Vec3::new(0.225, 0.07, 0.225), hex(0x59525c));
            }
            // Cabos enrollados en cada poste.
            g.tex(Tex::Cloth);
            for k in 0..5 {
                g.torus(Vec3::new(s * edge, 1.5 + 0.085 * k as f32, -0.3), 0.25, 0.045, hex(0xe9cf9c));
            }
            g.append(&props::bush(hex(0x86b84a), s), put(s * (edge + 0.2), 0.0, 0.35, 0.0, 1.1));
        }
        g.tex(Tex::Wood).rounded_box(Vec3::new(0.0, BEAM, -0.3), Vec3::new(edge + 0.6, 0.2, 0.24), 0.08, wood);
        for i in 0..n {
            let x = column(i, n);
            g.tex(Tex::Metal).torus_oriented(Vec3::new(x, BEAM - 0.05, 0.02), Quat::from_rotation_x(std::f32::consts::FRAC_PI_2), 0.2, 0.07, hex(0x59525c));
            g.tex(Tex::Plain).cylinder_z(Vec3::new(x, BEAM - 0.05, 0.02), 0.16, 0.05, PLAYER_COLORS[i]);
        }
        bunting(&mut g, Vec3::new(-edge, BEAM - 0.2, 0.05), Vec3::new(0.0, BEAM - 0.2, 0.05), 0.22);
        bunting(&mut g, Vec3::new(0.0, BEAM - 0.2, 0.05), Vec3::new(edge, BEAM - 0.2, 0.05), 0.22);
        g
    });
    kids.push(set);
    kids
}

fn setup(mut kit: Kit, session: Res<Session>, lobby: Res<Lobby>, mut rig: ResMut<CameraRig>) {
    let root = scene_root(&mut kit);
    let n = session.len();
    let mut kids = scenery(&mut kit, n);
    let mut heads = Vec::new();
    let mut cable = Geo::new();
    cable.tex(Tex::Cloth).cylinder(Vec3::ZERO, 0.045, 1.0, 0.0, hex(0xd8bc8a));
    let cable = kit.meshes.add(cable.build());
    for (i, p) in session.players.iter().enumerate() {
        let x = column(i, n);
        let a = kit.avatar_playing(&p.spec, Transform::from_xyz(x, 0.06, 0.0), Anim::Idle, i as f32);
        kit.commands.entity(a).insert(Actor(i));
        kids.push(a);
        kids.push(kit.toy(props::pedestal(0.72, 0.07, PLAYER_COLORS[i]), Transform::from_xyz(x, 0.0, 0.0)));
        let head = 0.06 + TOP * p.spec.scale();
        heads.push(head);
        let b = kit.toy(props::barrel(PLAYER_COLORS[i]), Transform::from_xyz(x, head + HEIGHT, 0.0));
        kit.commands.entity(b).insert(Barrel(i));
        let mat = kit.mats.toy.clone();
        let c = kit.commands.spawn((Mesh3d(cable.clone()), MeshMaterial3d(mat), Transform::from_xyz(x, BEAM, 0.0), Cable(i))).id();
        kids.extend([b, c]);
    }
    kit.adopt(root, &kids);
    front_camera(&mut rig, n as f32 * SPACING + 3.2, 12.6, Vec3::new(0.0, 3.15, 0.0), 0.4);
    // De los barriles, vistos desde abajo, a la fila de valientes.
    let side = column(n - 1, n) + 1.0;
    opening(&mut kit, &rig, vec![
        (Vec3::new(-side - 1.6, 1.0, 4.2), Vec3::new(-side * 0.3, BEAM - 1.4, 0.0), 0.72),
        (Vec3::new(-side * 0.6, 3.2, 8.0), Vec3::new(0.0, 4.6, 0.0), 0.66),
    ], 0.0);

    let mut s = Barrels {
        stage: Stage::Fall,
        t: 0.0,
        drop: Drop::for_round(0, 0.5),
        stopped: vec![],
        crushed: vec![],
        plan: vec![],
        history: vec![],
        heads,
    };
    s.reset(lobby.difficulty);
    kit.commands.insert_resource(s);
}

pub fn miniature(kit: &mut Kit, kids: &mut Vec<Entity>) -> (Vec3, Vec3, f32, Color) {
    kids.extend(scenery(kit, 3));
    let mut rope = Geo::new();
    for i in 0..3usize {
        let (x, gap) = (column(i, 3), [1.0, 0.16, 0.55][i]);
        kids.push(kit.avatar_playing(&dressed(i, [0, 1, 2][i]), xyz(x, 0.06, 0.0), if i == 1 { Anim::Think } else { Anim::LookUp }, i as f32));
        kids.push(kit.toy(props::pedestal(0.72, 0.07, PLAYER_COLORS[i]), xyz(x, 0.0, 0.0)));
        kids.push(kit.toy(props::barrel(PLAYER_COLORS[i]), put(x, 1.78 + gap, 0.0, i as f32 * 0.7, 1.0)));
        rope.tex(Tex::Cloth).capsule(Vec3::new(x, 2.8 + gap, 0.0), Vec3::new(x, BEAM, 0.0), 0.045, 0.045, hex(0xd8bc8a));
    }
    kids.push(kit.toy(rope, Transform::IDENTITY));
    (Vec3::new(1.5, 1.35, 7.0), Vec3::new(-0.1, 2.05, 0.0), 0.6, hex(0x8fd4ff))
}

fn play(
    mut kit: Kit,
    time: Res<Time>,
    mut run: ResMut<Run>,
    mut s: ResMut<Barrels>,
    session: Res<Session>,
    seats: Res<Seats>,
    lobby: Res<Lobby>,
    mut records: ResMut<Records>,
    mut rig: ResMut<CameraRig>,
    mut views: ResMut<PhoneViews>,
    mut presses: MessageReader<Press>,
    mut barrels: Query<(&Barrel, &mut Transform), (Without<Actor>, Without<Cable>)>,
    mut cables: Query<(&Cable, &mut Transform), (Without<Actor>, Without<Barrel>)>,
    mut actors: Query<(&Actor, &Transform, &mut AvatarAnim), (Without<Barrel>, Without<Cable>)>,
    leftovers: Query<Entity, Or<(With<RoundTag>, With<Debris>)>>,
) {
    let n = session.len();
    let s = &mut *s;
    let before = s.t;
    s.t += time.delta_secs();
    let pressed: Vec<usize> = presses.read().map(|p| p.0).filter(|i| *i < n).collect();

    match s.stage {
        Stage::Hang(wait) => {
            actors.iter_mut().for_each(|(_, _, mut a)| a.play(Anim::LookUp));
            // En la primera ya está el «¡YA!».
            if before == 0.0 && !s.history.is_empty() {
                shout(&mut kit.commands, &format!("Ronda {} de {ROUNDS}", s.history.len() + 1), hex(0xff7a1f), 0.9);
            }
            if s.t >= wait {
                sfx(&mut kit.commands, Sfx::Whoosh);
                s.stage = Stage::Fall;
                s.t = 0.0;
            }
        }
        Stage::Fall => {
            let hit = s.drop.time_at(0.0);
            for i in 0..n {
                if s.stopped[i].is_some() || s.crushed[i] {
                    continue;
                }
                let stop = if session.automatic(&seats, i) {
                    (s.t >= s.plan[i]).then_some(s.plan[i])
                } else {
                    pressed.contains(&i).then_some(s.t)
                };
                match stop {
                    Some(t) if t < hit => {
                        s.stopped[i] = Some(t);
                        // Frenazo: chispas en el cable, y doradas si ha sido por los pelos.
                        let close = s.drop.gap(t) < 0.25;
                        let at = Vec3::new(column(i, n), s.heads[i] + s.drop.gap(t) + 1.1, 0.2);
                        burst(&mut kit, at, if close { hex(0xffd23a) } else { Color::WHITE }, if close { 18 } else { 8 }, 0.07, 2.4);
                        sfx(&mut kit.commands, Sfx::Land);
                    }
                    _ if s.t >= hit => {
                        s.crushed[i] = true;
                        rig.shake = 0.3;
                        sfx(&mut kit.commands, Sfx::Bonk);
                        jolt(&mut kit, i);
                        let at = Vec3::new(column(i, n), s.heads[i], 0.0);
                        crash(&mut kit, at);
                        burst(&mut kit, at.with_y(0.2), hex(0xf3e2c0), 16, 0.2, 2.2);
                    }
                    _ => {}
                }
            }
            for (a, _, mut anim) in &mut actors {
                if s.crushed[a.0] {
                    anim.play(Anim::Squashed);
                }
            }
            let done = (0..n).all(|i| s.stopped[i].is_some() || s.crushed[i]);
            if done && s.t > last_event(s) + 0.7 {
                reveal(&mut kit, s, &session, &mut records);
                s.stage = Stage::Reveal;
                s.t = 0.0;
                if s.history.len() == ROUNDS {
                    // Última ronda: un empujoncito hacia quien mejor ha frenado, sin dejar a nadie fuera.
                    let last = &s.history[ROUNDS - 1];
                    let best = (0..n).min_by(|a, b| last[*a].unwrap_or(9.0).total_cmp(&last[*b].unwrap_or(9.0))).unwrap_or(0);
                    let (at, far) = (rig.look + Vec3::new(column(best, n) * 0.1, -0.35, 0.0), rig.eye.distance(rig.look) * 0.92);
                    close_up(&mut rig, at, far);
                }
                let points = round_points(s.history.last().expect("ronda recién apuntada"));
                let best = points.iter().copied().max().unwrap_or(0);
                sfx(&mut kit.commands, if best > 0 { Sfx::Good } else { Sfx::Bad });
                for i in (0..n).filter(|i| best > 0 && points[*i] == best) {
                    burst(&mut kit, Vec3::new(column(i, n), s.heads[i] * 0.6, 0.5), hex(0xffd23a), 20, 0.08, 3.6);
                }
                for (a, _, mut anim) in &mut actors {
                    if !s.crushed[a.0] {
                        anim.play(if points[a.0] == best { Anim::Party } else if points[a.0] * 2 < best { Anim::Sad } else { Anim::Wave });
                    }
                }
            }
        }
        Stage::Reveal => {
            if s.t > 2.2 {
                leftovers.iter().for_each(|e| kit.commands.entity(e).despawn());
                if s.history.len() == ROUNDS {
                    run.finish(final_outcomes(&s.history));
                    return;
                }
                s.reset(lobby.difficulty);
            }
        }
    }

    for (b, mut t) in &mut barrels {
        let i = b.0;
        let gap = match (s.stage, s.stopped[i]) {
            (Stage::Hang(_), _) => HEIGHT + 0.03 * (s.t * 9.0 + i as f32).sin(),
            (_, Some(at)) => s.drop.gap(at),
            _ if s.crushed[i] => 0.36 * TOP - s.heads[i] - 0.03,
            _ => s.drop.gap(s.t),
        };
        t.translation.y = s.heads[i] + gap;
        let tilt = if s.crushed[i] { 0.22 } else { 0.0 };
        t.rotation = Quat::from_rotation_z(tilt) * Quat::from_rotation_y(i as f32 * 0.7);
        if let Some((_, mut c)) = cables.iter_mut().find(|c| c.0.0 == i) {
            let base = t.translation.y + 1.1;
            c.translation.y = base;
            c.scale.y = if s.crushed[i] { 0.001 } else { TOP + HEIGHT + 1.75 - base };
        }
    }

    for i in 0..n {
        let (text, on): (String, bool) = match s.stage {
            Stage::Hang(_) => ("¡Atención, que cae!".into(), false),
            Stage::Reveal => match s.history.last().and_then(|h| h[i]) {
                Some(g) => (format!("A {} cm de la cabeza", decimal(g * 100.0, 1)), false),
                None => ("¡Aplastado!".into(), false),
            },
            Stage::Fall if s.crushed[i] => ("¡Ay!".into(), false),
            Stage::Fall if s.stopped[i].is_some() => ("¡Frenado!".into(), false),
            Stage::Fall => ("¡Ahora!".into(), true),
        };
        views.0[i] = Some(play_view(MinigameId::Barrels, text, on));
    }
}

fn last_event(s: &Barrels) -> f32 {
    let hit = s.drop.time_at(0.0);
    (0..s.stopped.len())
        .map(|i| if s.crushed[i] { hit } else { s.stopped[i].unwrap_or(0.0) })
        .fold(0.0, f32::max)
}

/// Apunta la ronda y muestra la distancia exacta de cada uno.
fn reveal(kit: &mut Kit, s: &mut Barrels, session: &Session, records: &mut Records) {
    let gaps: Vec<Option<f32>> = s.stopped.iter().map(|t| t.map(|t| s.drop.gap(t).max(0.0))).collect();
    let n = gaps.len();
    let points = round_points(&gaps);
    let size = if n > 5 { 25.0 } else { 34.0 };
    for i in 0..n {
        let x = column(i, n);
        let (text, color, y) = match gaps[i] {
            Some(g) => {
                record(records, session, i, MinigameId::Barrels, g * 100.0);
                (format!("{} cm", decimal(g * 100.0, 1)), accent(i), s.heads[i] + g + 1.55)
            }
            None => ("¡Plof!".into(), hex(0xf5464f), 2.2),
        };
        let e = tag(&mut kit.commands, WorldLabel::point(Vec3::new(x, y, 0.0)), &text, size, color, Color::WHITE);
        kit.commands.entity(e).insert((RoundTag, SceneRoot, DespawnOnExit(Screen::Minigame)));
        let e = tag(&mut kit.commands, WorldLabel::point(Vec3::new(x, -0.28, 0.9)), &format!("+{}", points[i]), size * 1.1, accent(i), Color::WHITE);
        kit.commands.entity(e).insert((RoundTag, SceneRoot, DespawnOnExit(Screen::Minigame)));
    }
    s.history.push(gaps);
}

/// Duelas y estrellas por los aires.
fn crash(kit: &mut Kit, at: Vec3) {
    let plank = kit.meshes.add(props::plank().build());
    let mut star = Geo::new();
    star.prism(&star_outline(5, 0.18, 0.08), 0.06, Transform::IDENTITY, hex(0xffd23a));
    let star = kit.meshes.add(star.build());
    for i in 0..12 {
        let a = i as f32 / 12.0 * std::f32::consts::TAU;
        let r = rand::random::<f32>();
        let mesh = if i % 3 == 0 { star.clone() } else { plank.clone() };
        let m = kit.mats.toy.clone();
        kit.commands.spawn((
            Mesh3d(mesh),
            MeshMaterial3d(m),
            Transform::from_translation(at).with_scale(Vec3::splat(0.7)),
            Debris { velocity: Vec3::new(a.cos() * 2.6, 3.0 + 3.0 * r, a.sin() * 2.2 + 0.8), spin: Vec3::new(r * 9.0, 5.0 - r * 8.0, a) },
            SceneRoot,
            DespawnOnExit(Screen::Minigame),
        ));
    }
}

fn debris(time: Res<Time>, mut q: Query<(&mut Debris, &mut Transform)>) {
    let dt = time.delta_secs();
    for (mut d, mut t) in &mut q {
        if t.translation.y > 0.08 || d.velocity.y > 0.0 {
            d.velocity.y -= 14.0 * dt;
            t.translation += d.velocity * dt;
            let s = d.spin * dt;
            t.rotate(Quat::from_scaled_axis(s));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fall_accelerates_and_inverts() {
        for round in 0..ROUNDS {
            for luck in [0.0, 0.5, 1.0] {
                let d = Drop::for_round(round, luck);
                assert_eq!(d.gap(0.0), HEIGHT);
                let hit = d.time_at(0.0);
                assert!((0.8..1.8).contains(&hit), "ronda {round}: {hit}");
                for g in [0.0, 0.1, 1.0, 3.0] {
                    assert!((d.gap(d.time_at(g)) - g).abs() < 1e-3);
                }
                let (a, b) = (d.gap(0.0) - d.gap(0.2), d.gap(0.4) - d.gap(0.6));
                assert!(b > a);
            }
        }
    }

    #[test]
    fn closest_without_crushing_wins() {
        assert_eq!(round_points(&[Some(0.5), None, Some(0.02), Some(0.5)]), [3, 0, 4, 3]);
        assert_eq!(round_points(&[None, None]), [0, 0]);
    }

    #[test]
    fn final_ranking_uses_points_then_distance() {
        let h = vec![
            vec![Some(0.10), Some(0.20), None],
            vec![Some(0.30), Some(0.05), None],
        ];
        let o = final_outcomes(&h);
        // Empatan a 5 puntos (3+2 y 2+3); gana quien suma menos distancia.
        assert_eq!(o.iter().map(|o| o.place).collect::<Vec<_>>(), [2, 1, 3]);
        assert_eq!(o[1].detail, "5 puntos · mejor: 5,0 cm");
        assert!(o[2].detail.contains("tortilla"));
    }

    #[test]
    fn harder_bots_get_closer() {
        let avg = |d| {
            let v: Vec<f32> = (0..4000).map(|_| bot_gap(d)).filter(|g| *g > 0.0).collect();
            v.iter().sum::<f32>() / v.len() as f32
        };
        assert!(avg(Difficulty::Easy) > avg(Difficulty::Medium));
        assert!(avg(Difficulty::Medium) > avg(Difficulty::Hard));
    }

    #[test]
    fn beginners_get_crushed_one_time_in_four() {
        let fails = |d| (0..8000).filter(|_| bot_gap(d) < 0.0).count() as f32 / 8000.0;
        assert!((0.22..0.28).contains(&fails(Difficulty::Easy)));
        assert!(fails(Difficulty::Medium) < 0.14 && fails(Difficulty::Hard) < 0.07);
        // Quien no se pasa frena antes del golpe, en cualquier ronda.
        for round in 0..ROUNDS {
            let drop = Drop::for_round(round, 0.5);
            for d in Difficulty::ALL {
                let g = bot_gap(d);
                assert_eq!(drop.time_at(g) < drop.time_at(0.0), g > 0.0);
            }
        }
    }
}
