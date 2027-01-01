//! Ring sísmico: salta las ondas ajenas y lanza las tuyas con el salto bomba.
//!
//! `Sim` es la simulación pura (sin Bevy); el resto solo la dibuja.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use bevy::prelude::*;

use super::decor::*;
use super::shared::{self, flurry, gull};
use super::table::{Bob, Cross};
use super::*;
use crate::avatar::{Anim, AvatarAnim};
use crate::booth::dressed;
use crate::props;
use crate::textures::Tex;
use crate::ui::world::{WorldLabel, tag};

pub const RADIUS: f32 = 6.0;
const STAND: f32 = 5.1;
const JUMP: f32 = 7.2;
const GRAVITY: f32 = 16.5;
const SLAM: f32 = 15.0;
/// Por encima de esta altura las ondas pasan por debajo.
const CLEAR: f32 = 0.28;
/// Tras una bomba se tarda en poder saltar otra vez: atacar tiene riesgo.
const RECOVER: f32 = 0.42;
/// A partir de aquí el propio ring lanza ondas, cada vez más seguidas.
const SUDDEN: f32 = 12.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Body {
    Ground,
    Air,
    Slam,
    Recover(f32),
    Out,
}

#[derive(Clone, Debug)]
pub struct Fighter {
    pub pos: Vec2,
    pub y: f32,
    pub vy: f32,
    pub body: Body,
    pub out_at: Option<f32>,
}

#[derive(Clone, Debug)]
pub struct Wave {
    pub id: u32,
    pub origin: Vec2,
    pub r: f32,
    pub speed: f32,
    /// `None` si la lanza el propio ring.
    pub owner: Option<usize>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Wave(u32),
    /// Jugador golpeado y dirección en la que sale volando.
    Hit(usize, Vec2),
}

#[derive(Clone, Debug)]
pub struct Sim {
    pub t: f32,
    pub fighters: Vec<Fighter>,
    pub waves: Vec<Wave>,
    next_id: u32,
    next_center: f32,
}

impl Sim {
    pub fn new(n: usize) -> Self {
        let fighters = (0..n)
            .map(|i| {
                // El jugador 1 abajo, de cara a la cámara el resto.
                let a = std::f32::consts::FRAC_PI_2 + i as f32 / n as f32 * std::f32::consts::TAU;
                Fighter { pos: Vec2::from_angle(a) * STAND, y: 0.0, vy: 0.0, body: Body::Ground, out_at: None }
            })
            .collect();
        Self { t: 0.0, fighters, waves: vec![], next_id: 0, next_center: SUDDEN }
    }

    pub fn alive(&self) -> usize {
        self.fighters.iter().filter(|f| f.out_at.is_none()).count()
    }

    pub fn over(&self) -> bool {
        self.alive() <= 1
    }

    /// Un toque: salta desde el suelo o cae en bomba si ya está en el aire.
    pub fn tap(&mut self, i: usize) {
        let f = &mut self.fighters[i];
        match f.body {
            Body::Ground => {
                f.vy = JUMP;
                f.body = Body::Air;
            }
            Body::Air if f.y > 0.15 => {
                f.vy = -SLAM;
                f.body = Body::Slam;
            }
            _ => {}
        }
    }

    fn wave(&mut self, origin: Vec2, owner: Option<usize>, events: &mut Vec<Event>) {
        let speed = 5.6 + (self.t * 0.07).min(4.0);
        self.waves.push(Wave { id: self.next_id, origin, r: 0.3, speed, owner });
        events.push(Event::Wave(self.next_id));
        self.next_id += 1;
    }

    pub fn step(&mut self, dt: f32) -> Vec<Event> {
        let mut events = Vec::new();
        self.t += dt;
        for i in 0..self.fighters.len() {
            let f = &mut self.fighters[i];
            match &mut f.body {
                Body::Air | Body::Slam => {
                    if f.body == Body::Air {
                        f.vy -= GRAVITY * dt;
                    }
                    f.y += f.vy * dt;
                    if f.y <= 0.0 {
                        f.y = 0.0;
                        f.vy = 0.0;
                        if f.body == Body::Slam {
                            f.body = Body::Recover(RECOVER);
                            let pos = f.pos;
                            self.wave(pos, Some(i), &mut events);
                        } else {
                            f.body = Body::Ground;
                        }
                    }
                }
                Body::Recover(left) => {
                    *left -= dt;
                    if *left <= 0.0 {
                        f.body = Body::Ground;
                    }
                }
                Body::Ground | Body::Out => {}
            }
        }
        if self.t >= self.next_center {
            let gap = (3.2 - (self.t - SUDDEN) * 0.055).max(0.55);
            self.next_center = self.t + gap;
            self.wave(Vec2::ZERO, None, &mut events);
        }
        let now = self.t;
        for w in &mut self.waves {
            let before = w.r;
            w.r += w.speed * dt;
            for (i, f) in self.fighters.iter_mut().enumerate() {
                let d = f.pos.distance(w.origin);
                let crossed = d > before && d <= w.r;
                if crossed && w.owner != Some(i) && f.out_at.is_none() && f.y < CLEAR {
                    f.out_at = Some(now);
                    f.body = Body::Out;
                    let away = (f.pos - w.origin).normalize_or(f.pos.normalize_or(Vec2::Y));
                    // Siempre hacia fuera del ring.
                    let dir = (away + f.pos.normalize_or(Vec2::Y) * 1.2).normalize_or(Vec2::Y);
                    events.push(Event::Hit(i, dir));
                }
            }
        }
        self.waves.retain(|w| w.r < RADIUS * 2.1);
        events
    }

    /// Más tiempo en pie es mejor; caer a la vez es empate.
    pub fn outcomes(&self) -> Vec<Outcome> {
        let score: Vec<f32> = self.fighters.iter().map(|f| -f.out_at.unwrap_or(f32::INFINITY)).collect();
        places(&score)
            .into_iter()
            .zip(&self.fighters)
            .map(|(place, f)| Outcome {
                place,
                detail: match f.out_at {
                    None => "¡Último en pie!".into(),
                    Some(t) => format!("Aguantó {} s", decimal(t, 1)),
                },
            })
            .collect()
    }
}

/// Reflejos de la CPU: decide una vez por onda si la ve y con cuánta antelación salta.
#[derive(Clone, Debug)]
pub struct Bot {
    difficulty: Difficulty,
    /// (onda, antelación con la que saltará; `None` = despistado).
    seen: Vec<(u32, Option<f32>)>,
    next_attack: f32,
    slam_at: Option<f32>,
}

impl Bot {
    pub fn new(difficulty: Difficulty) -> Self {
        Self { difficulty, seen: vec![], next_attack: 0.8 + 2.5 * rand::random::<f32>(), slam_at: None }
    }

    pub fn wants_tap(&mut self, sim: &Sim, i: usize) -> bool {
        let f = &sim.fighters[i];
        if f.out_at.is_some() {
            return false;
        }
        let (miss, noise) = self.difficulty.pick((0.2, 0.13), (0.09, 0.075), (0.035, 0.04));
        let mut soon = f32::INFINITY;
        let mut dodge = false;
        for w in sim.waves.iter().filter(|w| w.owner != Some(i)) {
            let eta = (f.pos.distance(w.origin) - w.r) / w.speed;
            if eta < 0.0 {
                continue;
            }
            let plan = match self.seen.iter().find(|s| s.0 == w.id) {
                Some(s) => s.1,
                None => {
                    let lead = (rand::random::<f32>() > miss).then(|| gauss(0.34, noise));
                    self.seen.push((w.id, lead));
                    lead
                }
            };
            soon = soon.min(eta);
            dodge |= plan.is_some_and(|lead| eta <= lead);
        }
        self.seen.retain(|s| sim.waves.iter().any(|w| w.id == s.0));
        match f.body {
            Body::Ground if dodge => true,
            Body::Ground if sim.t >= self.next_attack && soon > 1.1 => {
                self.next_attack = sim.t + self.difficulty.pick(3.2, 2.4, 1.7) * (0.6 + 0.9 * rand::random::<f32>());
                self.slam_at = Some(sim.t + 0.22 + 0.2 * rand::random::<f32>());
                true
            }
            Body::Air => match self.slam_at {
                // No se lanza si justo llega una onda.
                Some(t) if sim.t >= t => {
                    self.slam_at = None;
                    soon > 0.55
                }
                _ => false,
            },
            _ => false,
        }
    }
}

#[derive(Resource)]
struct Ring {
    sim: Sim,
    bots: Vec<Bot>,
    wave_material: Handle<StandardMaterial>,
    /// Segundos desde que solo queda uno.
    ending: f32,
}

#[derive(Component)]
struct WaveView(u32);
#[derive(Component)]
struct Flying(Vec3);
#[derive(Component)]
struct Splash(f32);

pub fn plugin(app: &mut App) {
    crate::rehearsal::learn(app, Game::Minigame(MinigameId::SeismicRing), setup);
    app.add_systems(OnEnter(Screen::Minigame), setup.in_set(MinigameSet::Setup).run_if(is(MinigameId::SeismicRing)))
        .add_systems(Update, (play, flying).chain().in_set(MinigameSet::Play).run_if(playing(MinigameId::SeismicRing)));
}

/// Nivel del mar, bajo el tambor.
const SEA: f32 = -3.0;

/// El ring es un tambor gigante: parche con el dibujo de un sismógrafo, cuerdas en zigzag y
/// bombillas por todo el aro. El parche queda en `y = 0`.
fn drum() -> Geo {
    let mut g = Geo::new();
    let (rust, cream, gold) = (hex(0xe2574c), hex(0xfff0cf), hex(0xf5bd3f));
    let r = RADIUS;
    let at = |a: f32, r: f32, y: f32| Vec3::new(a.cos() * r, y, a.sin() * r);
    // Parche a franjas: de fuera a dentro, para que mire hacia arriba.
    let bands = [(0.0f32, gold), (0.9, hex(0xffe3a0)), (2.1, hex(0xf9cf7c)), (4.1, hex(0xffebbf)), (5.55, hex(0xf6c877)), (r, gold)];
    for w in bands.windows(2) {
        g.tex(Tex::Cloth).lathe(Vec3::ZERO, &[(w[1].0, 0.0), (w[0].0, 0.0)], 72, w[1].1);
    }
    for (rr, amp, teeth, w, c) in [(3.05f32, 0.36f32, 30usize, 0.035f32, rust), (1.5, 0.2, 20, 0.028, hex(0x3fa7a0))] {
        // Trazo de sismógrafo: dientes grandes y pequeños dando la vuelta.
        let p: Vec<Vec3> = (0..=teeth * 2).map(|k| {
            let big = if (k / 6) % 2 == 0 { 1.0 } else { 0.35 };
            at(k as f32 / (teeth * 2) as f32 * TAU, rr + amp * big * if k % 2 == 0 { 1.0 } else { -1.0 }, 0.012)
        }).collect();
        for q in p.windows(2) {
            let (m, d) = ((q[0] + q[1]) / 2.0, q[1] - q[0]);
            g.tex(Tex::Plain).block_q(m, Quat::from_rotation_y(-d.z.atan2(d.x)), Vec3::new(d.length() / 2.0 + w, 0.006, w), c);
        }
    }
    g.tex(Tex::Plain).prism(&star_outline(8, 0.8, 0.42), 0.02, Transform::from_xyz(0.0, 0.004, 0.0).with_rotation(Quat::from_rotation_x(-FRAC_PI_2)), rust);
    // Aro acolchado con bombillas y caja de duelas pintadas.
    g.tex(Tex::Velvet).torus(Vec3::Y * 0.02, r + 0.12, 0.19, rust);
    g.tex(Tex::Metal).lathe(Vec3::ZERO, &[(r + 0.05, -0.42), (r + 0.34, -0.4), (r + 0.34, -0.12), (r + 0.1, -0.05)], 72, gold);
    for k in 0..44usize {
        let a = k as f32 / 44.0 * TAU;
        g.tex(Tex::Lamp).ball(at(a, r + 0.36, -0.26), 0.085, if k % 2 == 0 { hex(0xfff2b8) } else { hex(0xff9a6a) });
    }
    for k in 0..36 {
        let (a0, a1) = (k as f32 / 36.0 * TAU, (k as f32 + 1.0) / 36.0 * TAU);
        g.tex(Tex::Wood).surface(2, 6, false, |u, v| {
            let a = -(a0 + (a1 - a0) * u);
            at(a, r * (0.8 + 0.2 * v) + 0.22 * (v * PI).sin(), -3.9 + 3.6 * v)
        }, |_, _| if k % 2 == 0 { hex(0x2f8f8c) } else { hex(0x37a39c) });
    }
    let n = 26;
    for k in 0..n {
        let a = |j: f32| (k as f32 + j) / n as f32 * TAU;
        let side = |v: f32| r * (0.8 + 0.2 * v) + 0.22 * (v * PI).sin() + 0.06;
        g.tex(Tex::Cloth).tube(&[at(a(0.0), side(0.97), -0.42), at(a(0.25), side(0.66), -1.5), at(a(0.5), side(0.34), -2.65)], 0.055, cream);
        g.tube(&[at(a(0.5), side(0.34), -2.65), at(a(0.75), side(0.66), -1.5), at(a(1.0), side(0.97), -0.42)], 0.055, cream);
        g.tex(Tex::Metal).ball(at(a(0.5), side(0.34), -2.65), 0.13, gold);
    }
    g
}

/// Columnas de basalto en racimo, como en una calzada de gigantes.
fn basalt(g: &mut Geo, at: Vec2, spread: f32, h: f32, seed: usize) {
    for k in 0..9usize {
        let d = Vec2::from_angle(k as f32 * 2.4) * spread * (k as f32 / 9.0).sqrt();
        let top = h * (1.0 - 0.6 * (k as f32 / 9.0)) * (0.8 + 0.4 * dice(seed + k));
        let r = spread * 0.36;
        let (x, z) = (at.x + d.x, at.y + d.y);
        let tone = mix(hex(0xa58a9a), hex(0xd6b8ae), dice(seed + k + 9));
        g.tex(Tex::Rock).lathe(Vec3::new(x, SEA - 1.5, z), &[(r, 0.0), (r, top + 1.4), (r * 0.88, top + 1.5), (0.0, top + 1.5)], 6, tone);
        // Musgo en las puntas más altas.
        if k < 3 {
            g.tex(Tex::Grass).lathe(Vec3::new(x, SEA + top - 0.02, z), &[(r * 0.96, 0.0), (r * 0.8, 0.09), (0.0, 0.12)], 6, hex(0x9cc45c));
        }
    }
}

/// Cráter inundado: el tambor flota en una laguna rodeada de basalto, cascadas de lava,
/// palmeras y braseros, con el volcán humeando al fondo.
fn scenery(kit: &mut Kit) -> Vec<Entity> {
    let mut kids = crate::sky::spawn(kit, hex(0xffe0c4), hex(0x3f9ae0));
    let mut sea = Geo::new();
    // Rojo del vértice = profundidad: la espuma rompe contra el tambor.
    let r = |v: f32| 4.6 + 215.0 * (1.0 - v).powi(3);
    sea.surface(96, 40, true, |u, v| { let p = Vec2::from_angle(-u * TAU) * r(v); Vec3::new(p.x, SEA, p.y) }, |_, _| Color::WHITE);
    sea.weigh(|p, _| Vec4::new(((p.xz().length() - 6.0) / 9.0).clamp(0.0, 1.0), 0.0, 0.0, 1.0));
    let water = kit.mats.sea.clone();
    kids.push(kit.geo(sea, &water, Transform::IDENTITY));

    let set = kit.scenery("seismic_ring", 0, || {
        let mut g = drum();
        // Boyas y cadenas que sujetan el tambor a las rocas de las esquinas.
        for (k, (x, z)) in [(-10.6f32, 5.6f32), (10.6, 5.6), (-12.4, -5.6), (12.4, -5.6)].into_iter().enumerate() {
            basalt(&mut g, Vec2::new(x, z), 1.35, 1.9 + 0.5 * (k / 2) as f32, k * 17 + 3);
            let from = Vec3::new(x, -0.7, z) * Vec3::new(0.93, 1.0, 0.93);
            let to = Vec3::new(x, 0.0, z).normalize() * (RADIUS + 0.35) - Vec3::Y * 0.35;
            for j in 0..=16 {
                let v = j as f32 / 16.0;
                let p = from.lerp(to, v) - Vec3::Y * 2.2 * v * (1.0 - v);
                let q = Quat::from_rotation_y(-(to.z - from.z).atan2(to.x - from.x)) * Quat::from_rotation_x(if j % 2 == 0 { FRAC_PI_2 } else { 0.0 });
                g.tex(Tex::Metal).append(Geo::new().tex(Tex::Metal).torus(Vec3::ZERO, 0.13, 0.045, hex(0xb9a48e)), Transform::from_translation(p).with_rotation(q).with_scale(Vec3::new(1.35, 1.0, 1.0)));
            }
        }
        // Islotes de arena con palmeras y tambores más pequeños.
        for (k, (x, z, s)) in [(-15.4f32, 0.8f32, 1.0f32), (15.6, 0.4, 1.05), (-9.6, -11.8, 0.9), (9.4, -12.4, 0.95)].into_iter().enumerate() {
            g.tex(Tex::Sand).ellipsoid(Vec3::new(x, SEA - 0.2, z), Vec3::new(3.0 * s, 0.75, 2.2 * s), hex(0xffe3ae));
            for (j, (dx, dz, lean)) in [(-0.7f32, -0.4f32, 0.5f32), (0.8, -0.7, -0.45), (0.1, 0.3, 0.3)].into_iter().enumerate() {
                if j < 2 || k < 2 {
                    g.append(&props::palm(lean), put(x + dx * s, SEA + 0.35, z + dz * s, k as f32 + j as f32, 2.3 + 0.7 * dice(k * 3 + j)));
                }
            }
            g.append(&props::bush(hex(0x6fb84a), k as f32), put(x + 1.5 * s, SEA + 0.3, z + 0.6, 0.0, 1.7));
            for j in 0..3usize {
                let c = [hex(0xe2574c), hex(0x37a39c), hex(0xf5bd3f)][(j + k) % 3];
                let p = Vec3::new(x - 1.4 * s + 0.75 * j as f32, SEA + 0.35, z + 1.1 * s - 0.2 * (j % 2) as f32);
                g.tex(Tex::Wood).lathe(p, &[(0.24, 0.0), (0.4, 0.55), (0.36, 0.8)], 20, c);
                g.tex(Tex::Cloth).lathe(p, &[(0.38, 0.76), (0.38, 0.82), (0.0, 0.83)], 20, hex(0xfff0cf));
            }
        }
        // Pared del cráter, con cascadas de lava que caen al agua.
        for k in 0..15usize {
            let a = -0.12 - k as f32 / 14.0 * 2.9;
            let d = 19.0 + 2.6 * dice(k + 60);
            let h = 5.2 + 3.4 * dice(k + 31) + 2.0 * (a * 1.0).sin().abs();
            basalt(&mut g, Vec2::new(a.cos() * d * 1.18, a.sin() * d), 2.7, h, k * 23 + 100);
        }
        g
    });
    kids.push(set);
    let lava = kit.mats.lava.clone();
    let mut hot = Geo::new();
    let mut cone = Geo::new();
    for (x, z, w, h) in [(-7.6f32, -16.4f32, 1.5f32, 5.4f32), (6.0, -16.8, 1.9, 6.0), (-18.6, -7.6, 1.2, 4.6), (18.4, -8.0, 1.3, 4.8)] {
        let q = Quat::from_rotation_y((-x).atan2(-z));
        let mut f = Geo::new();
        f.tex(Tex::Lava).surface(8, 18, false, |u, v| {
            // Rebosa por arriba y cae abriéndose en el agua.
            let y = SEA + h * v;
            Vec3::new((u - 0.5) * w * (1.0 + 0.5 * (1.0 - v).powi(3)), y, 1.2 * (1.0 - v).powi(2) + 0.18 * (u * 9.0).sin() - 1.2 * (v - 0.86).max(0.0) * 6.0)
        }, |_, _| Color::WHITE);
        f.disc(Vec3::new(0.0, SEA + 0.05, 1.5), w * 0.9, Color::WHITE);
        hot.append(&f, Transform::from_xyz(x, 0.0, z).with_rotation(q));
        kids.push(super::table::lamp(kit, Vec3::new(x, SEA + 2.4, z) + q * Vec3::Z * 2.4, hex(0xff7a30), 900_000.0, 13.0));
    }
    kids.push(kit.geo(hot, &lava, Transform::IDENTITY));
    // El volcán, lejos y entre la bruma.
    cone.tex(Tex::Rock).surface(44, 14, true, |u, v| {
        let a = -u * TAU;
        let rr = (1.0 - v).powf(1.35) * 17.0 + 3.0 + 0.7 * (a * 7.0).sin() * (1.0 - v);
        Vec3::new(a.cos() * rr, SEA + 15.0 * v, a.sin() * rr)
    }, |p, _| mix(hex(0x6b8a5a), hex(0x8a6a72), ((p.y - SEA) / 8.0).clamp(0.0, 1.0)));
    kids.push(kit.toy(cone, xyz(-4.0, 0.0, -48.0)));
    // Braseros sobre las rocas, barquitas, gaviotas y pavesas.
    for (x, y, z) in [(-10.6, 0.5, 5.6), (10.6, 0.5, 5.6), (-12.4, 0.95, -5.6), (12.4, 0.95, -5.6)] {
        let mut b = Geo::new();
        b.tex(Tex::Rock).lathe(Vec3::ZERO, &[(0.24, 0.0), (0.18, 0.25), (0.55, 0.55), (0.6, 0.72), (0.46, 0.7), (0.0, 0.55)], 20, hex(0x9c8a86));
        kids.push(kit.toy(b, xyz(x, y, z)));
        shared::flame(kit, Vec3::new(x, y + 0.55, z), 3.0, 420_000.0, &mut kids);
    }
    for (k, (x, z, yaw)) in [(-8.6f32, 10.2f32, 0.5f32), (13.6, -1.8, -1.9), (-14.8, -2.6, 2.4)].into_iter().enumerate() {
        let base = Vec3::new(x, SEA + 0.12, z);
        let e = kit.toy(canoe(k), Transform::from_translation(base).with_rotation(Quat::from_rotation_y(yaw)));
        kit.commands.entity(e).insert(Bob { base, amp: 0.1, speed: 1.3, phase: k as f32 * 2.0 });
        kids.push(e);
    }
    for k in 0..4usize {
        let e = kit.toy(gull(), xyz(-18.0 + 9.0 * k as f32, 2.6 + 0.9 * dice(k), -11.0 + 2.4 * k as f32).with_scale(Vec3::splat(1.1)));
        kit.commands.entity(e).insert(Cross { velocity: Vec3::X * (1.6 + 0.5 * dice(k + 3)), limit: 22.0 });
        kids.push(e);
    }
    kids.extend(flurry(kit, 40, hex(0xffa04a), Vec3::new(14.0, 9.0, 12.0), -0.5, 0.05));
    kids
}

/// Barquita de madera con su farol y un par de espectadores.
fn canoe(k: usize) -> Geo {
    let mut g = Geo::new();
    let c = [hex(0xf5bd3f), hex(0xe2574c), hex(0x7a6ad8)][k % 3];
    g.tex(Tex::Wood).surface(24, 8, false, |u, v| {
        let (x, a) = (u * 2.0 - 1.0, (v - 0.5) * PI);
        let w = 0.62 * (1.0 - x * x).max(0.0).powf(0.6);
        Vec3::new(x * 1.7, -a.cos() * 0.5 * (1.0 - 0.3 * x * x) + 0.35 + 0.35 * x * x * x * x, a.sin() * w)
    }, |p, _| if p.y > 0.16 { lighten(c, 0.35) } else { c });
    g.block(Vec3::Y * 0.12, Vec3::new(1.15, 0.03, 0.42), OAK);
    for (x, j) in [(-0.6f32, 0usize), (0.45, 1)] {
        let col = PLAYER_COLORS[(k * 2 + j * 3 + 1) % 8];
        g.tex(Tex::Cloth).ellipsoid_res(Vec3::new(x, 0.5, 0.0), Vec3::new(0.26, 0.4, 0.24), col, 14, 9);
        g.tex(Tex::Skin).ellipsoid_res(Vec3::new(x, 1.08, 0.0), Vec3::new(0.2, 0.23, 0.2), hex(crate::avatar::spec::SKINS[(k + j * 2) % 6]), 14, 10);
        g.tex(Tex::Hair).lathe(Vec3::new(x, 1.18, 0.0), &[(0.5, 0.0), (0.3, 0.1), (0.0, 0.24)], 18, hex(0xf0cf80));
    }
    g
}

fn setup(mut kit: Kit, session: Res<Session>, lobby: Res<Lobby>, mut rig: ResMut<CameraRig>) {
    let root = scene_root(&mut kit);
    let mut kids = scenery(&mut kit);
    let sim = Sim::new(session.len());
    for (i, p) in session.players.iter().enumerate() {
        let f = &sim.fighters[i];
        let at = Vec3::new(f.pos.x, 0.0, f.pos.y);
        let look = Quat::from_rotation_y((-at.x).atan2(-at.z));
        let a = kit.avatar_playing(&p.spec, Transform::from_translation(at).with_rotation(look).with_scale(Vec3::splat(1.12)), Anim::Idle, i as f32);
        kit.commands.entity(a).insert(Actor(i));
        kids.push(a);
        let mut g = Geo::new();
        g.disc(Vec3::Y * 0.004, 0.6, lighten(PLAYER_COLORS[i], 0.45)).lathe(Vec3::Y * 0.008, &[(0.68, 0.0), (0.5, 0.0)], 32, PLAYER_COLORS[i]);
        let glow = kit.mats.glow.clone();
        kids.push(kit.geo(g, &glow, Transform::from_translation(at + Vec3::Y * 0.015)));
        let e = tag(&mut kit.commands, WorldLabel::over(a, 2.35), &p.spec.name, 21.0, accent(i), Color::WHITE);
        kit.commands.entity(e).insert((DespawnOnExit(Screen::Minigame), NameTag(i)));
    }
    kit.adopt(root, &kids);
    rig.cut_to(Vec3::new(0.0, 11.3, 15.4), Vec3::new(0.0, 0.35, 0.35), 0.62);
    // A ras de agua, por delante de la lava, hasta ver el tambor desde arriba.
    opening(&mut kit, &rig, vec![
        (Vec3::new(-15.5, -0.6, 9.6), Vec3::new(1.0, 1.2, -9.0), 0.8),
        (Vec3::new(-8.0, 5.4, 15.0), Vec3::new(0.0, 0.6, -3.0), 0.72),
    ], 0.0);
    let wave_material = wave_material(&mut kit);
    kit.commands.insert_resource(Ring {
        bots: (0..sim.fighters.len()).map(|_| Bot::new(lobby.difficulty)).collect(),
        sim,
        wave_material,
        ending: 0.0,
    });
}

fn wave_material(kit: &mut Kit) -> Handle<StandardMaterial> {
    kit.material("onda", Color::WHITE, |_| StandardMaterial { unlit: true, alpha_mode: AlphaMode::Blend, cull_mode: None, ..default() })
}

pub fn miniature(kit: &mut Kit, kids: &mut Vec<Entity>) -> (Vec3, Vec3, f32, Color) {
    kids.extend(scenery(kit));
    let m = wave_material(kit);
    for (owner, r) in [(1usize, 2.0f32), (1, 4.1)] {
        let w = Wave { id: 0, origin: Vec2::new(0.0, 0.9), r, speed: 1.0, owner: Some(owner) };
        kids.push(kit.geo(wave_geo(&w), &m, Transform::IDENTITY));
    }
    for (i, (p, a, o)) in [(Vec3::new(0.0, 0.0, 0.9), Anim::Slam, 0), (Vec3::new(3.3, 1.3, 0.3), Anim::Jump, 1), (Vec3::new(-3.3, 1.0, 0.6), Anim::Jump, 6), (Vec3::new(1.3, 1.2, -3.2), Anim::Jump, 7)].into_iter().enumerate() {
        kids.push(kit.avatar_playing(&dressed(i + 1, o), Transform::from_translation(p).with_scale(Vec3::splat(1.25)), a, i as f32));
    }
    (Vec3::new(0.0, 4.5, 10.6), Vec3::new(0.0, 0.75, -0.6), 0.62, hex(0xffcfa6))
}

/// Cresta de anchura constante cuyo filo exterior es justo el que golpea, recortada
/// en el borde de la lona.
fn wave_geo(w: &Wave) -> Geo {
    let c = w.owner.map_or(hex(0xff5a4a), |i| PLAYER_COLORS[i]);
    let rows = [
        (-1.1, 0.0, c.with_alpha(0.0)),
        (-0.42, 0.34, c.with_alpha(0.8)),
        (-0.16, 0.5, lighten(c, 0.6).with_alpha(0.95)),
        (0.0, 0.0, darken(c, 0.12).with_alpha(0.95)),
    ];
    let mut g = Geo::new();
    for pair in rows.windows(2) {
        for (k, segment) in [(0.0, 0.5), (0.5, 1.0)].into_iter().enumerate() {
            let (a, b) = (pair[0], pair[1]);
            let shade = mix(a.2, b.2, k as f32 * 0.5 + 0.25);
            g.surface(
                72,
                1,
                true,
                |u, v| {
                    let t = segment.0 + (segment.1 - segment.0) * v;
                    let r = (w.r + a.0 + (b.0 - a.0) * t).max(0.0);
                    let p = w.origin + Vec2::from_angle(-u * std::f32::consts::TAU) * r;
                    let q = p.clamp_length_max(RADIUS - 0.12);
                    let y = if p == q { a.1 + (b.1 - a.1) * t } else { 0.0 };
                    Vec3::new(q.x, 0.03 + y, q.y)
                },
                |_, _| shade,
            );
        }
    }
    g
}

#[derive(Component)]
struct NameTag(usize);

fn play(
    mut kit: Kit,
    time: Res<Time>,
    mut run: ResMut<Run>,
    mut ring: ResMut<Ring>,
    session: Res<Session>,
    seats: Res<Seats>,
    mut records: ResMut<Records>,
    mut rig: ResMut<CameraRig>,
    mut views: ResMut<PhoneViews>,
    mut presses: MessageReader<Press>,
    mut actors: Query<(Entity, &Actor, &mut Transform, &mut AvatarAnim)>,
    waves: Query<(Entity, &WaveView, &Mesh3d)>,
    tags: Query<(Entity, &NameTag)>,
) {
    let ring = &mut *ring;
    let n = session.len();
    for Press(i) in presses.read() {
        if *i < n && !session.automatic(&seats, *i) {
            ring.sim.tap(*i);
        }
    }
    // Paso fijo pequeño: el resultado no depende de los fotogramas por segundo.
    let mut left = time.delta_secs().min(0.25);
    let mut events = Vec::new();
    while left > 0.0 && ring.ending == 0.0 {
        let dt = left.min(1.0 / 120.0);
        left -= dt;
        for i in 0..n {
            if session.automatic(&seats, i) && ring.bots[i].wants_tap(&ring.sim, i) {
                ring.sim.tap(i);
            }
        }
        events.extend(ring.sim.step(dt));
        if ring.sim.over() {
            break;
        }
    }
    for e in events {
        match e {
            Event::Wave(id) => {
                let Some(w) = ring.sim.waves.iter().find(|w| w.id == id) else { continue };
                let mesh = kit.meshes.add(wave_geo(w).build());
                kit.commands.spawn((
                    Mesh3d(mesh),
                    MeshMaterial3d(ring.wave_material.clone()),
                    Transform::IDENTITY,
                    WaveView(id),
                    bevy::light::NotShadowCaster,
                    SceneRoot,
                    DespawnOnExit(Screen::Minigame),
                ));
                rig.shake = rig.shake.max(0.14);
                sfx(&mut kit.commands, Sfx::Quake);
                let at = Vec3::new(w.origin.x, 0.1, w.origin.y);
                burst(&mut kit, at, w.owner.map_or(hex(0xff8a7a), accent), 14, 0.13, 2.6);
            }
            Event::Hit(i, dir) => {
                for (e, a, _, mut anim) in &mut actors {
                    if a.0 == i {
                        anim.play(Anim::Tumble);
                        kit.commands.entity(e).insert(Flying(Vec3::new(dir.x * 7.5, 9.5, dir.y * 7.5)));
                    }
                }
                tags.iter().filter(|t| t.1.0 == i).for_each(|t| kit.commands.entity(t.0).despawn());
                rig.shake = 0.24;
                sfx(&mut kit.commands, Sfx::Bonk);
                jolt(&mut kit, i);
                let p = ring.sim.fighters[i].pos;
                let at = Vec3::new(p.x, 0.9, p.y);
                burst(&mut kit, at, hex(0xffd23a), 18, 0.11, 4.0);
                let t = tag(&mut kit.commands, WorldLabel::point(at + Vec3::Y * 1.8), "¡Fuera!", 34.0, accent(i), Color::WHITE);
                kit.commands.entity(t).insert((Ttl(0.9), SceneRoot, DespawnOnExit(Screen::Minigame)));
                if let Some(t) = ring.sim.fighters[i].out_at {
                    record(&mut records, &session, i, MinigameId::SeismicRing, t);
                }
            }
        }
    }

    for (_, a, mut t, mut anim) in &mut actors {
        let f = &ring.sim.fighters[a.0];
        if f.out_at.is_some() {
            continue;
        }
        t.translation.y = f.y;
        if ring.ending == 0.0 {
            anim.play(match f.body {
                Body::Air => Anim::Jump,
                Body::Slam | Body::Recover(_) => Anim::Slam,
                _ => Anim::Idle,
            });
        }
    }
    for (e, v, mesh) in &waves {
        match ring.sim.waves.iter().find(|w| w.id == v.0) {
            Some(w) => {
                let _ = kit.meshes.insert(mesh.id(), wave_geo(w).build());
            }
            None => kit.commands.entity(e).despawn(),
        }
    }

    if ring.sim.over() {
        if ring.ending == 0.0 {
            shout(&mut kit.commands, "¡Se acabó!", PINK, 1.6);
            for (i, f) in ring.sim.fighters.iter().enumerate() {
                if f.out_at.is_none() {
                    record(&mut records, &session, i, MinigameId::SeismicRing, ring.sim.t);
                }
            }
            waves.iter().for_each(|w| kit.commands.entity(w.0).despawn());
            ring.sim.waves.clear();
            let last = ring.sim.fighters.iter().find(|f| f.out_at.is_none()).map_or(Vec2::ZERO, |f| f.pos);
            close_up(&mut rig, Vec3::new(last.x, 1.2, last.y), 9.5);
        }
        ring.ending += time.delta_secs();
        for (_, a, mut t, mut anim) in &mut actors {
            if ring.sim.fighters[a.0].out_at.is_none() {
                t.translation.y *= 0.8;
                anim.play(Anim::Party);
            }
        }
        if ring.ending > 1.6 {
            run.finish(ring.sim.outcomes());
        }
    }
    for i in 0..n {
        let f = &ring.sim.fighters[i];
        let (text, on) = match f.body {
            _ if f.out_at.is_some() => ("¡Al agua!", false),
            Body::Air => ("¡Otra vez para la BOMBA!", true),
            _ => ("Toque: salto · doble toque: bomba", true),
        };
        let mut v = play_view(MinigameId::SeismicRing, text, on);
        if let (PhoneView::Play { button, .. }, Body::Air) = (&mut v, f.body) {
            *button = "¡BOMBA!".into();
        }
        views.0[i] = Some(v);
    }
}

/// Los eliminados vuelan en parábola y caen al agua con salpicadura.
fn flying(
    mut kit: Kit,
    time: Res<Time>,
    mut q: Query<(Entity, &mut Flying, &mut Transform), Without<Splash>>,
    mut splashes: Query<(Entity, &mut Splash, &mut Transform)>,
) {
    let dt = time.delta_secs();
    for (e, mut f, mut t) in &mut q {
        f.0.y -= 15.0 * dt;
        t.translation += f.0 * dt;
        if t.translation.y < -3.2 {
            let mut g = Geo::new();
            g.lathe(Vec3::ZERO, &[(1.0, 0.0), (0.92, 0.5), (0.8, 0.0)], 32, Color::WHITE);
            let glow = kit.mats.glow.clone();
            let s = kit.geo(g, &glow, Transform::from_xyz(t.translation.x, -2.95, t.translation.z));
            kit.commands.entity(s).insert((Splash(0.0), SceneRoot, DespawnOnExit(Screen::Minigame)));
            kit.commands.entity(e).remove::<Flying>().insert(Visibility::Hidden);
            burst(&mut kit, t.translation.with_y(-2.9), hex(0xe8f8ff), 22, 0.16, 4.6);
            sfx(&mut kit.commands, Sfx::Splash);
        }
    }
    for (e, mut s, mut t) in &mut splashes {
        s.0 += dt;
        let k = s.0 / 0.8;
        t.scale = Vec3::new(0.4 + 2.2 * k, (1.0 - k).max(0.01) * 1.6, 0.4 + 2.2 * k);
        if k >= 1.0 {
            kit.commands.entity(e).despawn();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 1.0 / 120.0;

    fn run_for(s: &mut Sim, seconds: f32) -> Vec<Event> {
        (0..(seconds / DT) as usize).flat_map(|_| s.step(DT)).collect()
    }

    #[test]
    fn double_tap_slams_and_wave_eliminates_standing_rivals() {
        let mut s = Sim::new(4);
        s.tap(0);
        run_for(&mut s, 0.2);
        assert_eq!(s.fighters[0].body, Body::Air);
        s.tap(0);
        assert_eq!(s.fighters[0].body, Body::Slam);
        let ev = run_for(&mut s, 3.0);
        assert_eq!(ev[0], Event::Wave(0));
        assert_eq!(s.alive(), 1);
        assert!(s.fighters[0].out_at.is_none(), "la onda propia no hace daño");
        let o = s.outcomes();
        assert_eq!(o[0].place, 1);
        // El de enfrente está más lejos: aguanta más que los de los lados, que empatan.
        assert_eq!((o[2].place, o[1].place, o[3].place), (2, 3, 3));
    }

    #[test]
    fn single_jump_does_not_attack_and_timed_jump_dodges() {
        let mut s = Sim::new(2);
        s.tap(0);
        assert!(run_for(&mut s, 1.5).is_empty());
        assert_eq!(s.fighters[0].body, Body::Ground);

        s.tap(0);
        run_for(&mut s, 0.3);
        s.tap(0);
        while s.waves.is_empty() {
            s.step(DT);
        }
        let d = s.fighters[0].pos.distance(s.fighters[1].pos);
        while (d - s.waves[0].r) / s.waves[0].speed > 0.35 {
            s.step(DT);
        }
        s.tap(1);
        run_for(&mut s, 1.0);
        assert_eq!(s.alive(), 2);
    }

    #[test]
    fn cannot_spam_after_a_slam() {
        let mut s = Sim::new(2);
        s.tap(0);
        run_for(&mut s, 0.2);
        s.tap(0);
        while !matches!(s.fighters[0].body, Body::Recover(_)) {
            s.step(DT);
        }
        s.tap(0);
        assert!(matches!(s.fighters[0].body, Body::Recover(_)));
        run_for(&mut s, RECOVER + 0.05);
        s.tap(0);
        assert_eq!(s.fighters[0].body, Body::Air);
    }

    #[test]
    fn idle_players_are_flushed_out_by_the_ring() {
        let mut s = Sim::new(8);
        run_for(&mut s, SUDDEN + 3.0);
        assert_eq!(s.alive(), 0);
        assert!(s.outcomes().iter().all(|o| o.place == 1), "caen a la vez: empate");
    }

    fn bot_match(levels: &[Difficulty]) -> Sim {
        let mut s = Sim::new(levels.len());
        let mut bots: Vec<Bot> = levels.iter().map(|d| Bot::new(*d)).collect();
        while !s.over() && s.t < 200.0 {
            for (i, b) in bots.iter_mut().enumerate() {
                if b.wants_tap(&s, i) {
                    s.tap(i);
                }
            }
            s.step(DT);
        }
        s
    }

    #[test]
    fn bot_matches_always_end_in_reasonable_time() {
        for d in Difficulty::ALL {
            for n in [2, 4, 8] {
                let times: Vec<f32> = (0..12).map(|_| bot_match(&vec![d; n]).t).collect();
                let max = times.iter().copied().fold(0.0, f32::max);
                assert!(max < 90.0, "{d:?} con {n}: {max}");
            }
        }
    }

    #[test]
    fn skilled_bots_win_more() {
        use Difficulty::*;
        let wins = (0..60)
            .filter(|_| {
                let o = bot_match(&[Hard, Easy, Hard, Easy]).outcomes();
                o[0].place.min(o[2].place) < o[1].place.min(o[3].place)
            })
            .count();
        assert!(wins > 36, "{wins}/60");
    }
}
