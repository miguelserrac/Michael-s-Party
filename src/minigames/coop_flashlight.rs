//! Linternas contra fantasmas: el patio de una mansión, dos linternas y muchos fantasmas con
//! ganas de abrazo. Los pequeños se van con un haz; los grandes, solo con los dos a la vez.

use std::f32::consts::{PI, TAU};

use super::decor::*;
use super::shared::*;
use super::table::*;
use super::*;
use crate::avatar::{Anim, AvatarAnim};
use crate::avatar::rig::smooth;
use crate::booth::dressed;
use crate::network::Pad;
use crate::props;
use crate::textures::Tex;

/// Segundos hasta que canta el gallo.
const NIGHTFALL: f32 = 40.0;
/// Fantasmas que salen en una noche.
const CROWD: usize = 44;
const HEARTS: u32 = 5;
const RANKS: [f32; 3] = [41.0, 31.0, 17.0];
/// Sitio de los jugadores y a qué distancia aparecen los fantasmas y dan el abrazo.
const HOME: Vec2 = Vec2::new(0.0, 0.8);
const FAR: f32 = 12.5;
const HUG: f32 = 1.25;

// ---------------------------------------------------------------- Reglas

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Small,
    Quick,
    Big,
}

impl Kind {
    /// Segundos de luz que aguanta.
    fn grit(self) -> f32 {
        match self {
            Kind::Small => 0.8,
            Kind::Quick => 0.45,
            Kind::Big => 1.4,
        }
    }

    fn speed(self) -> f32 {
        match self {
            Kind::Small => 1.25,
            Kind::Quick => 2.1,
            Kind::Big => 0.85,
        }
    }

    fn radius(self) -> f32 {
        match self {
            Kind::Small => 0.55,
            Kind::Quick => 0.42,
            Kind::Big => 1.05,
        }
    }

    /// Corazones que cuesta su abrazo.
    fn hug(self) -> u32 {
        if self == Kind::Big { 2 } else { 1 }
    }

    /// Cuánta luz le hace mella con esos haces encima. Al grande, con uno solo, le da la risa.
    fn drain(self, beams: usize) -> f32 {
        match (self, beams) {
            (_, 0) | (Kind::Big, 1) => 0.0,
            (Kind::Big, _) => 1.0,
            (_, n) => n as f32,
        }
    }
}

/// Mitad de la anchura del haz a `d` metros de la linterna.
fn width(d: f32) -> f32 {
    0.3 + 0.13 * d
}

/// ¿Alumbra a algo de radio `r` en `p` una linterna en `from` que apunta a `to`?
fn lit(from: Vec2, to: Vec2, p: Vec2, r: f32) -> bool {
    let len = from.distance(to);
    let dir = (to - from).normalize_or(Vec2::NEG_Y);
    let along = (p - from).dot(dir);
    (0.0..len + 0.8 + r).contains(&along) && (p - from).perp_dot(dir).abs() < width(along) + r * 0.6
}

#[derive(Clone, Copy, Debug)]
struct Ghost {
    kind: Kind,
    born: f32,
    angle: f32,
    r: f32,
    hp: f32,
    beams: [bool; 2],
    /// Cuándo se fue y si fue por la luz.
    gone: Option<(f32, bool)>,
}

impl Ghost {
    /// Se acerca haciendo eses.
    fn at(&self, t: f32) -> Vec2 {
        let a = self.angle + 0.11 * ((t - self.born) * 1.4 + self.angle * 5.0).sin();
        HOME + Vec2::new(a.cos(), -a.sin()) * self.r
    }

    fn here(&self, t: f32) -> bool {
        self.gone.is_none() && t >= self.born
    }
}

enum Event {
    Vanished(usize),
    Hugged(usize),
}

/// La noche, sin escena.
struct Night {
    ghosts: Vec<Ghost>,
    hearts: u32,
    caught: [u32; 2],
    total: u32,
}

/// Quién viene, cuándo y por dónde.
fn parade(seed: usize) -> Vec<Ghost> {
    // Siempre los mismos, cada vez más seguidos: solo cambian el ritmo y los sitios.
    let gap = |k: usize| (1.0 - 0.45 * k as f32 / CROWD as f32) * (0.75 + 0.5 * dice(seed + k * 11 + 3));
    let beat = (NIGHTFALL - 5.8) / (0..CROWD).map(gap).sum::<f32>();
    let mut out = vec![];
    let mut t = 0.8;
    for k in 0..CROWD {
        let d = |n: usize| dice(seed + k * 11 + n);
        let kind = if k % 6 == 4 { Kind::Big } else if t > 8.0 && d(1) < 0.34 { Kind::Quick } else { Kind::Small };
        // Por detrás y por los lados: por delante no se les vería venir. Nunca dos seguidos juntos.
        let side = if k % 2 == 0 { 0.0 } else { 0.5 };
        let angle = -0.15 + (PI + 0.3) * (side + 0.5 * d(2));
        out.push(Ghost { kind, born: t, angle, r: FAR, hp: kind.grit(), beams: [false; 2], gone: None });
        t += beat * gap(k);
    }
    out
}

impl Night {
    fn new(seed: usize) -> Self {
        Self { ghosts: parade(seed), hearts: HEARTS, caught: [0; 2], total: 0 }
    }

    fn step(&mut self, t: f32, dt: f32, aims: [Vec2; 2]) -> Vec<Event> {
        let mut out = vec![];
        for (k, g) in self.ghosts.iter_mut().enumerate().filter(|(_, g)| g.here(t)) {
            let p = g.at(t);
            g.beams = [0, 1].map(|i| lit(lamp_at(i), aims[i], p, g.kind.radius()));
            let n = g.beams.iter().filter(|b| **b).count();
            g.hp -= g.kind.drain(n) * dt;
            // La luz los frena; al grande, menos.
            g.r -= g.kind.speed() * dt * if n == 0 { 1.0 } else if g.kind == Kind::Big && n == 1 { 0.6 } else { 0.35 };
            if g.hp <= 0.0 {
                g.gone = Some((t, true));
                self.total += 1;
                (0..2).filter(|i| g.beams[*i]).for_each(|i| self.caught[i] += 1);
                out.push(Event::Vanished(k));
            } else if g.r < HUG {
                g.gone = Some((t, false));
                self.hearts = self.hearts.saturating_sub(g.kind.hug());
                out.push(Event::Hugged(k));
            }
        }
        out
    }

    fn over(&self, t: f32) -> bool {
        t >= NIGHTFALL || self.hearts == 0 || self.ghosts.iter().all(|g| g.gone.is_some())
    }
}

/// Un compañero de la CPU con linterna.
#[derive(Clone, Copy, Debug)]
struct Watch {
    aim: Vec2,
    want: Option<usize>,
    wait: f32,
}

impl Watch {
    fn new(i: usize) -> Self {
        Self { aim: HOME + Vec2::new(i as f32 * 6.0 - 3.0, -5.0), want: None, wait: 0.0 }
    }

    /// `mate`: a qué fantasma va la pareja, si es de la CPU; `None` si es una persona.
    fn think(&mut self, i: usize, night: &Night, mate: Option<Option<usize>>, t: f32, dt: f32, lv: Difficulty) {
        let g = &night.ghosts;
        self.wait -= dt;
        // A un grande van los dos: en cuanto la pareja lo alumbra o cuando ya está cerca.
        let big = (0..g.len()).filter(|k| g[*k].here(t) && g[*k].kind == Kind::Big && (g[*k].beams[1 - i] || g[*k].r < 6.5)).min_by(|a, b| g[*a].r.total_cmp(&g[*b].r));
        let urgent = |k: usize| g[k].r / g[k].kind.speed();
        let small = (0..g.len()).filter(|k| g[*k].here(t) && g[*k].kind != Kind::Big && Some(Some(*k)) != mate && (mate.is_some() || !g[*k].beams[1 - i])).min_by(|a, b| {
            // Lo que corre prisa y, a igualdad, lo de su lado.
            let cost = |k: usize| urgent(k) + 0.25 * g[k].at(t).distance(self.aim) - 0.5 * (i as f32 * 2.0 - 1.0) * g[k].at(t).x.signum();
            cost(*a).total_cmp(&cost(*b))
        });
        let best = match (big, small) {
            (Some(_), Some(s)) if urgent(s) < 1.6 => Some(s),
            (Some(b), _) => Some(b),
            (None, s) => s,
        };
        // No cambia de idea a cada instante.
        let stale = !self.want.is_some_and(|k| g[k].here(t)) || best.is_some_and(|k| g[k].kind == Kind::Big);
        if stale && best != self.want && self.wait <= 0.0 {
            self.want = best;
            self.wait = by_level(lv, [1.15, 0.95, 0.35]) * (0.7 + 0.6 * rand::random::<f32>());
        }
        let Some(k) = self.want.filter(|k| g[*k].here(t)) else { return };
        // Apunta un poco más allá, con el pulso de cada nivel.
        let p = g[k].at(t);
        let shake = by_level(lv, [0.75, 0.5, 0.22]);
        let to = p + (p - HOME).normalize_or_zero() * 0.6 + Vec2::new((t * 2.3 + i as f32).sin(), (t * 3.1).cos()) * shake;
        self.aim += (to - self.aim).clamp_length_max(by_level(lv, [6.0, 7.0, 14.0]) * dt);
    }
}

// ---------------------------------------------------------------- Escena

const EYE: Vec3 = Vec3::new(0.0, 7.7, 13.6);
const LOOK: Vec3 = Vec3::new(0.0, 2.7, -2.5);
const FOV: f32 = 0.88;

/// Punto del suelo que señala la mirilla.
fn ground_at(aim: Vec2) -> Vec2 {
    let f = (LOOK - EYE).normalize();
    let up = Vec3::X.cross(f);
    let ray = f + (Vec3::X * aim.x * 16.0 / 9.0 + up * aim.y) * (FOV / 2.0).tan();
    // Por encima del horizonte, lo más lejos posible en esa dirección.
    let k = if ray.y < -0.05 { (EYE.y - 0.5) / -ray.y } else { 60.0 };
    let p = (EYE + ray * k).xz() - HOME;
    HOME + p.clamp_length(1.6, FAR)
}

fn body_at(i: usize) -> Vec3 {
    Vec3::new(HOME.x + i as f32 * 1.9 - 0.95, 0.22, HOME.y)
}

fn lamp_at(i: usize) -> Vec2 {
    body_at(i).xz()
}

fn floor(p: Vec2, y: f32) -> Vec3 {
    Vec3::new(p.x, y, p.y)
}

#[derive(Component)]
struct Beam(usize);

#[derive(Resource)]
struct Yard {
    night: Night,
    watch: [Watch; 2],
    aims: [Vec2; 2],
    ghosts: Vec<Entity>,
    /// Las dos luces de aviso sobre cada fantasma grande.
    signs: Vec<(usize, usize, Entity)>,
    torches: [Entity; 2],
    cones: [Entity; 2],
    pools: [Entity; 2],
    hearts: Vec<Entity>,
    laugh: f32,
    hugged: f32,
    ended: Option<f32>,
}

pub fn plugin(app: &mut App) {
    install(app, MinigameId::CoopFlashlight, setup, play);
}

/// Fantasma de sábana, de radio 1 y mirando a +Z, con la cara de cada tipo.
fn phantom(kind: Kind) -> Geo {
    let mut g = Geo::new();
    let c = match kind {
        Kind::Small => hex(0xeaf4ff),
        Kind::Quick => hex(0xc4ffe4),
        Kind::Big => hex(0xd9c6ff),
    };
    g.tex(Tex::Plain).surface(48, 26, true, |u, v| {
        let a = -u * TAU;
        // De la cabeza redonda al bajo con volantes.
        let v = 1.0 - v;
        let (r, y) = if v < 0.42 { let q = v / 0.42 * PI / 2.0; (q.sin(), 1.35 + q.cos()) } else { let k = (v - 0.42) / 0.58; (1.0 + 0.22 * k * k, 1.35 - 1.75 * k) };
        let hem = smooth(0.6, 1.0, v);
        let w = 1.0 + 0.14 * hem * (a * 7.0).cos();
        Vec3::new(a.cos() * r * w, y + 0.2 * hem * (a * 7.0).sin(), a.sin() * r * w)
    }, |p, _| mix(darken(c, 0.32), c, ((p.y + 0.5) / 1.9).clamp(0.0, 1.0)));
    for s in [-1.0f32, 1.0] {
        g.ellipsoid(Vec3::new(s * 1.08, 0.95, 0.25), Vec3::new(0.3, 0.2, 0.22), c);
        g.ellipsoid(Vec3::new(s * 0.36, 1.55, 0.88), Vec3::new(0.2, 0.28, 0.12), COAL).ball(Vec3::new(s * 0.36 + 0.06, 1.66, 0.99), 0.07, Color::WHITE);
        g.ellipsoid(Vec3::new(s * 0.66, 1.2, 0.8), Vec3::new(0.15, 0.09, 0.06), hex(0xff9ec4));
    }
    match kind {
        Kind::Small => {
            g.ellipsoid(Vec3::new(0.0, 1.13, 0.97), Vec3::new(0.15, 0.2, 0.07), COAL).ellipsoid(Vec3::new(0.0, 1.05, 1.02), Vec3::new(0.09, 0.08, 0.05), hex(0xff6f8f));
        }
        Kind::Quick => {
            // Con cinta de corredor.
            g.tex(Tex::Cloth).torus(Vec3::Y * 1.95, 0.83, 0.1, hex(0xf0434c));
            g.tex(Tex::Plain).ellipsoid(Vec3::new(0.0, 1.12, 0.98), Vec3::new(0.26, 0.09, 0.06), COAL);
        }
        Kind::Big => {
            g.ellipsoid(Vec3::new(0.0, 1.02, 0.95), Vec3::new(0.42, 0.24, 0.1), COAL).ellipsoid(Vec3::new(0.0, 0.92, 1.03), Vec3::new(0.24, 0.1, 0.05), hex(0xff6f8f));
            for s in [-1.0f32, 1.0] {
                g.block_q(Vec3::new(s * 0.38, 1.92, 0.84), Quat::from_rotation_z(-s * 0.35), Vec3::new(0.24, 0.05, 0.05), COAL);
                g.block(Vec3::new(s * 0.13, 1.19, 1.02), Vec3::new(0.07, 0.07, 0.03), Color::WHITE);
            }
            // Chistera y pajarita: es el señor de la casa.
            g.tex(Tex::Cloth).cylinder(Vec3::new(0.12, 2.26, 0.0), 0.85, 0.1, 0.03, hex(0x3a2a5c)).cylinder(Vec3::new(0.12, 2.3, 0.0), 0.55, 0.75, 0.05, hex(0x3a2a5c)).torus(Vec3::new(0.12, 2.42, 0.0), 0.56, 0.07, hex(0xff8a3a));
            for s in [-1.0f32, 1.0] {
                g.ellipsoid(Vec3::new(s * 0.2, 0.6, 1.08), Vec3::new(0.2, 0.14, 0.08), hex(0xff8a3a));
            }
        }
    }
    g
}

fn sheet(kit: &mut Kit) -> Handle<StandardMaterial> {
    kit.material("sabana", Color::WHITE, |_| StandardMaterial { base_color: Color::WHITE.with_alpha(0.93), emissive: LinearRgba::rgb(0.11, 0.13, 0.2), alpha_mode: AlphaMode::Blend, perceptual_roughness: 0.9, reflectance: 0.1, ..default() })
}

/// Linterna con el foco hacia −Z.
fn torch(c: Color) -> Geo {
    let mut g = Geo::new();
    let q = Quat::from_rotation_x(-PI / 2.0);
    let mut t = Geo::new();
    t.tex(Tex::Metal).cylinder(Vec3::NEG_Y * 0.3, 0.09, 0.42, 0.03, c).lathe(Vec3::ZERO, &[(0.09, 0.08), (0.17, 0.24), (0.18, 0.36), (0.15, 0.36)], 20, hex(0xe8ecf4));
    t.tex(Tex::Lamp).cylinder(Vec3::Y * 0.33, 0.155, 0.03, 0.01, hex(0xfff4c8));
    g.append(&t, Transform::from_rotation(q));
    g
}

/// Calabaza con cara encendida, mirando a +Z.
fn pumpkin(seed: usize) -> Geo {
    let mut g = Geo::new();
    let c = mix(hex(0xff8a2a), hex(0xff6f1f), dice(seed));
    for k in 0..9 {
        let a = k as f32 / 9.0 * TAU;
        g.tex(Tex::Plain).ellipsoid(Vec3::new(a.sin() * 0.26, 0.42, a.cos() * 0.26), Vec3::new(0.27, 0.42, 0.27), if k % 2 == 0 { c } else { darken(c, 0.1) });
    }
    g.tex(Tex::Bark).capsule(Vec3::Y * 0.8, Vec3::new(0.08, 1.0, 0.0), 0.07, 0.05, hex(0x6f8a3a));
    let glow = hex(0xffe06a);
    let tri = |s: f32| [Vec2::new(-0.1 * s, -0.08), Vec2::new(0.1 * s, -0.08), Vec2::new(0.0, 0.11)];
    g.tex(Tex::Lamp);
    for s in [-1.0f32, 1.0] {
        g.prism(&tri(1.0), 0.06, xyz(s * 0.18, 0.55, 0.49).with_rotation(Quat::from_rotation_y(s * 0.3)), glow);
        g.block_q(Vec3::new(s * 0.15, 0.29, 0.51), Quat::from_rotation_y(s * 0.25) * Quat::from_rotation_z(s * 0.35), Vec3::new(0.13, 0.05, 0.03), glow);
    }
    g.block(Vec3::new(0.0, 0.25, 0.53), Vec3::new(0.07, 0.05, 0.03), glow);
    g
}

/// Árbol pelado y retorcido.
fn bare_tree(seed: usize) -> Geo {
    let mut g = Geo::new();
    let c = hex(0x5a4a68);
    let lean = 0.5 * (dice(seed) - 0.5);
    let trunk = [Vec3::ZERO, Vec3::new(lean, 1.1, 0.1), Vec3::new(lean * 0.4, 2.2, -0.1), Vec3::new(lean * 1.8, 3.4, 0.0), Vec3::new(lean * 2.6, 4.4, 0.2)];
    g.tex(Tex::Bark).tube_tapered(&trunk, |u| 0.36 * (1.0 - 0.8 * u), c);
    for k in 0..7usize {
        let s = if k % 2 == 0 { 1.0f32 } else { -1.0 };
        let base = trunk[1 + k / 2].lerp(trunk[(2 + k / 2).min(4)], 0.4);
        let out = Vec3::new(s * (0.9 + 0.5 * dice(seed + k)), 0.5 + 0.5 * dice(seed + k + 9), dice(seed + k + 3) - 0.5);
        g.tube_tapered(&[base, base + out * 0.6, base + out + Vec3::Y * 0.35, base + out * 1.35 + Vec3::Y * 0.3], |u| 0.13 * (1.0 - 0.8 * u), c);
        g.tube_tapered(&[base + out * 0.6, base + out * 0.9 + Vec3::Y * 0.6, base + out * 0.9 + Vec3::new(s * 0.25, 0.95, 0.2)], |u| 0.07 * (1.0 - 0.7 * u), c);
    }
    g
}

fn tombstone(k: usize) -> Geo {
    let mut g = Geo::new();
    let c = mix(hex(0x9aa0b8), hex(0xb9b4c8), dice(k));
    let top: Vec<Vec2> = match k % 3 {
        0 => (0..=12).map(|j| { let a = j as f32 / 12.0 * PI; Vec2::new(a.cos() * 0.45, 0.8 + a.sin() * 0.45) }).chain([Vec2::new(-0.45, 0.0), Vec2::new(0.45, 0.0)]).collect(),
        1 => vec![Vec2::new(0.42, 0.0), Vec2::new(0.42, 0.95), Vec2::new(0.0, 1.3), Vec2::new(-0.42, 0.95), Vec2::new(-0.42, 0.0)],
        _ => vec![Vec2::new(0.4, 0.0), Vec2::new(0.4, 1.0), Vec2::new(-0.4, 1.0), Vec2::new(-0.4, 0.0)],
    };
    g.tex(Tex::Rock).prism(&top, 0.22, Transform::IDENTITY, c).block(Vec3::Y * 0.08, Vec3::new(0.6, 0.1, 0.26), darken(c, 0.12));
    // Una carita dormida.
    for s in [-1.0f32, 1.0] {
        g.tex(Tex::Plain).capsule(Vec3::new(s * 0.2 - 0.07, 0.75, 0.13), Vec3::new(s * 0.2 + 0.07, 0.75, 0.13), 0.02, 0.02, hex(0x5a5872));
    }
    g.ellipsoid(Vec3::new(0.0, 0.55, 0.12), Vec3::new(0.06, 0.07, 0.02), hex(0x5a5872));
    g
}

/// Ventana encendida con su marco, en la pared z = 0.
fn window(g: &mut Geo, x: f32, y: f32, z: f32, s: f32, c: Color) {
    let arch: Vec<Vec2> = (0..=10).map(|j| { let a = j as f32 / 10.0 * PI; Vec2::new(a.cos() * 0.55, 0.45 + a.sin() * 0.6) }).chain([Vec2::new(-0.55, -0.8), Vec2::new(0.55, -0.8)]).map(|p| p * s).collect();
    let big: Vec<Vec2> = arch.iter().map(|p| *p * 1.22).collect();
    let trim = hex(0x4a3a6c);
    g.tex(Tex::Wood).prism(&big, 0.12, xyz(x, y, z), trim);
    g.tex(Tex::Lamp).prism(&arch, 0.12, xyz(x, y, z + 0.06), c);
    g.tex(Tex::Wood).block(Vec3::new(x, y, z + 0.14), Vec3::new(0.04, 0.95, 0.03) * s, trim).block(Vec3::new(x, y - 0.05 * s, z + 0.14), Vec3::new(0.55, 0.04, 0.03) * s, trim);
}

/// Mansión torcida de tres torres, con la puerta hacia +Z.
fn mansion() -> Geo {
    let mut g = Geo::new();
    let (wall, roof, trim) = (hex(0x8a78c0), hex(0x3f4a86), hex(0xd9c6f0));
    let (warm, green) = (hex(0xffc94a), hex(0xb8ff7a));
    g.tex(Tex::Wood).block(Vec3::new(0.0, 3.4, 0.0), Vec3::new(5.4, 3.4, 2.6), wall);
    g.tex(Tex::Masonry).block(Vec3::new(0.0, 0.4, 0.0), Vec3::new(5.6, 0.5, 2.8), hex(0x7f7a98));
    g.tex(Tex::Wood).block(Vec3::new(0.0, 6.8, 0.0), Vec3::new(5.7, 0.16, 2.9), trim).block(Vec3::new(0.0, 3.7, 2.62), Vec3::new(5.4, 0.1, 0.08), trim);
    // Tejado a dos aguas con buhardilla.
    let gable = |w: f32, h: f32| [Vec2::new(w, 0.0), Vec2::new(0.25, h), Vec2::new(-0.25, h), Vec2::new(-w, 0.0)];
    g.tex(Tex::Tiles).prism(&gable(6.0, 3.0), 5.8, xyz(0.0, 6.9, 0.0), roof);
    g.tex(Tex::Wood).block(Vec3::new(0.0, 7.7, 2.6), Vec3::new(1.25, 1.1, 0.7), wall);
    g.tex(Tex::Tiles).prism(&gable(1.8, 1.5), 1.9, xyz(0.0, 8.75, 2.6), roof);
    window(&mut g, 0.0, 7.8, 3.3, 0.8, green);
    // Torres.
    for (x, r, h) in [(-5.6f32, 1.75f32, 9.2f32), (5.8, 1.55, 7.6)] {
        g.tex(Tex::Wood).cylinder(Vec3::new(x, 0.0, 0.9), r, h, 0.05, lighten(wall, 0.08));
        for y in [3.7f32, h - 0.1] {
            g.torus(Vec3::new(x, y, 0.9), r * 1.03, 0.13, trim);
        }
        g.tex(Tex::Tiles).lathe(Vec3::new(x, h, 0.9), &[(r * 1.35, -0.15), (r * 0.8, 1.2), (r * 0.42, 2.6), (0.05, 4.6)], 24, roof);
        g.tex(Tex::Metal).ball(Vec3::new(x, h + 4.6, 0.9), 0.17, hex(0xffc94a));
        for y in [2.2f32, 5.4] {
            window(&mut g, x, y, 0.9 + r - 0.06, 0.85, warm);
        }
    }
    for (k, x) in [-3.0f32, 3.0].into_iter().enumerate() {
        window(&mut g, x, 1.95, 2.6, 0.9, warm);
        window(&mut g, x * 0.9, 5.1, 2.6, 0.95, [warm, green][k]);
    }
    window(&mut g, 0.0, 5.2, 2.6, 1.0, warm);
    // Porche: escalones, columnas y un portón con cara de susto.
    for k in 0..3 {
        g.tex(Tex::Masonry).block(Vec3::new(0.0, 0.14 + 0.24 * k as f32, 4.5 - 0.5 * k as f32), Vec3::new(1.9, 0.14, 0.6), hex(0xa29cc0));
    }
    let door: Vec<Vec2> = (0..=12).map(|j| { let a = j as f32 / 12.0 * PI; Vec2::new(a.cos() * 0.95, 1.7 + a.sin() * 0.95) }).chain([Vec2::new(-0.95, 0.0), Vec2::new(0.95, 0.0)]).collect();
    g.tex(Tex::Wood).prism(&door.iter().map(|p| *p * 1.14).collect::<Vec<_>>(), 0.2, xyz(0.0, 0.7, 2.65), trim).prism(&door, 0.2, xyz(0.0, 0.7, 2.75), hex(0x7a3f5c));
    for s in [-1.0f32, 1.0] {
        g.tex(Tex::Lamp).ellipsoid(Vec3::new(s * 0.38, 2.6, 2.86), Vec3::new(0.2, 0.26, 0.05), warm);
        g.tex(Tex::Wood).capsule(Vec3::new(s * 1.7, 0.6, 4.0), Vec3::new(s * 1.7, 3.5, 4.0), 0.13, 0.13, trim);
    }
    g.tex(Tex::Metal).torus_oriented(Vec3::new(0.0, 1.9, 2.9), Quat::from_rotation_x(PI / 2.0), 0.2, 0.05, hex(0xffc94a));
    g.tex(Tex::Tiles).prism(&gable(2.3, 1.1), 1.9, xyz(0.0, 3.5, 3.4), roof);
    // Todo un poco torcido, que para eso está encantada.
    g.nudge(|p| Vec3::new(p.x + 0.035 * p.y * (p.y * 0.35 + 0.6).sin(), p.y + 0.05 * (p.x * 0.7).sin() * (p.y * 0.2).min(1.0), p.z));
    g
}

fn bat() -> Geo {
    let mut g = Geo::new();
    let c = hex(0x4a3a72);
    g.tex(Tex::Plain).ellipsoid(Vec3::ZERO, Vec3::new(0.13, 0.17, 0.12), c);
    for s in [-1.0f32, 1.0] {
        let wing = [Vec2::new(0.0, 0.1), Vec2::new(0.45, 0.28), Vec2::new(0.85, 0.05), Vec2::new(0.62, 0.02), Vec2::new(0.5, -0.14), Vec2::new(0.3, -0.02), Vec2::new(0.14, -0.13)];
        let mut w: Vec<Vec2> = wing.iter().map(|p| Vec2::new(p.x * s, p.y)).collect();
        if s > 0.0 {
            w.reverse();
        }
        g.prism(&w, 0.03, Transform::IDENTITY, c).cone(Vec3::new(s * 0.07, 0.13, 0.0), 0.04, 0.11, c).ball(Vec3::new(s * 0.05, 0.05, 0.11), 0.03, hex(0xffe06a));
    }
    g
}

fn scenery(kit: &mut Kit) -> Vec<Entity> {
    let set = kit.scenery("coop_flashlight", 0, || {
        let mut g = Geo::new();
        meadow(&mut g, Tex::Grass, 0.0, 26.0, 120.0, hex(0x4f8a78));
        // Plaza empedrada, camino a la mansión y tarima con estrella.
        let disc = |g: &mut Geo, t: Tex, r: f32, y: f32, c: Color| {
            let rim: Vec<Vec3> = (0..56).map(|k| { let a = -(k as f32) / 56.0 * TAU; floor(HOME, y) + Vec3::new(a.cos() * r, 0.0, a.sin() * r) }).collect();
            g.tex(t).fan(floor(HOME, y), &rim, |_| Vec3::Y, c);
        };
        disc(&mut g, Tex::Cobble, 8.6, 0.03, hex(0xa9a4cc));
        g.tex(Tex::Cobble).block(Vec3::new(0.0, 0.0, -9.0), Vec3::new(1.7, 0.035, 5.0), hex(0x9a94c0));
        g.tex(Tex::Rock).torus(floor(HOME, 0.03), 8.7, 0.16, hex(0x8a86a8));
        g.tex(Tex::Masonry).cylinder(floor(HOME, 0.0), 1.75, 0.22, 0.06, hex(0xc9c2e4));
        let star: Vec<Vec3> = star_outline(5, 1.35, 0.62).iter().map(|p| floor(HOME + Vec2::new(p.x, -p.y), 0.232)).collect();
        g.tex(Tex::Rock).fan(floor(HOME, 0.232), &star, |_| Vec3::Y, hex(0xffcf6a));
        g.append(&mansion(), xyz(0.0, 0.0, -17.0));
        // Verja con pilares a los lados de la mansión y por los costados.
        let iron = hex(0x4a4470);
        for s in [-1.0f32, 1.0] {
            for (a, b, n) in [(Vec3::new(s * 8.0, 0.0, -13.5), Vec3::new(s * 15.5, 0.0, -11.0), 12), (Vec3::new(s * 15.5, 0.0, -11.0), Vec3::new(s * 17.5, 0.0, 2.0), 20)] {
                for k in 0..=n {
                    let p = a.lerp(b, k as f32 / n as f32);
                    if k == 0 || k == n {
                        g.tex(Tex::Masonry).block(p + Vec3::Y * 1.0, Vec3::new(0.35, 1.05, 0.35), hex(0x8f88b0)).block(p + Vec3::Y * 2.1, Vec3::new(0.45, 0.1, 0.45), hex(0xb0a8d0));
                        g.append(&pumpkin(k + 3), Transform::from_translation(p + Vec3::Y * 2.18).with_rotation(Quat::from_rotation_y(-s * 0.6)).with_scale(Vec3::splat(0.8)));
                    } else {
                        g.tex(Tex::Metal).capsule(p, p + Vec3::Y * 1.75, 0.045, 0.045, iron).cone(p + Vec3::Y * 1.75, 0.09, 0.26, iron);
                    }
                }
                for y in [0.4f32, 1.5] {
                    g.tex(Tex::Metal).capsule(a + Vec3::Y * y, b + Vec3::Y * y, 0.05, 0.05, iron);
                }
            }
            g.append(&lamp_post(), put(s * 6.6, 0.0, -9.6, 0.0, 1.25));
            g.append(&hay(), put(s * 9.6, 0.0, 3.4, s * 0.5, 1.0));
            g.append(&pumpkin(20 + s as usize), put(s * 9.5, 0.85, 3.4, -s * 0.5, 0.85));
        }
        // Calabazas, lápidas, árboles y piedras, fuera del empedrado.
        for (k, (x, z, s)) in [(-2.9f32, -11.2f32, 1.2f32), (2.9, -11.2, 1.2), (-9.4, -2.6, 1.3), (-10.3, -1.7, 0.85), (9.6, -3.2, 1.3), (10.4, -2.2, 0.9), (-7.7, 5.6, 1.4), (8.0, 5.4, 1.3), (-4.4, -10.2, 0.8), (4.5, -10.0, 0.9)].into_iter().enumerate() {
            g.append(&pumpkin(k), put(x, 0.0, z, (HOME.x - x).atan2(9.0 - z), s));
        }
        for (k, (x, z)) in [(-8.8f32, -8.4f32), (-10.7, -7.2), (-12.2, -5.0), (8.7, -8.6), (10.8, -7.4), (12.4, -5.2), (-12.6, -0.6), (12.8, -0.4)].into_iter().enumerate() {
            g.append(&tombstone(k), put(x, 0.0, z, 0.35 * (dice(k) - 0.5) - x * 0.03, 1.1).mul_transform(Transform::from_rotation(Quat::from_rotation_z(0.2 * (dice(k + 5) - 0.5)))));
            g.append(&props::flowers([hex(0xd98cff), hex(0x8fd0ff)][k % 2], k as f32), put(x + 0.8, 0.0, z + 0.4, k as f32, 1.7));
        }
        for (k, (x, z, s)) in [(-12.4f32, -9.6f32, 1.45f32), (12.6, -9.8, 1.5), (-14.6, 0.8, 1.35), (14.8, 0.4, 1.4), (-17.0, -14.0, 1.8), (17.0, -14.5, 1.8), (-9.0, -15.6, 1.5), (9.8, -16.0, 1.6)].into_iter().enumerate() {
            g.append(&bare_tree(k * 7), put(x, 0.0, z, k as f32, s));
        }
        for k in 0..26usize {
            let a = -0.3 + (PI + 0.6) * dice(k + 200);
            let r = 9.6 + 9.0 * dice(k + 240);
            let p = HOME + Vec2::new(a.cos(), -a.sin()) * r;
            if p.x.abs() > 6.6 || p.y > -12.0 {
                g.append(&props::bush(mix(hex(0x3f7a70), hex(0x5a6aa8), dice(k)), k as f32), put(p.x, -0.05, p.y, k as f32, 1.3 + 0.9 * dice(k + 60)));
            }
        }
        // Colinas y bosque recortados contra el cielo.
        for k in 0..11usize {
            let x = -75.0 + 15.0 * k as f32;
            g.tex(Tex::Grass).ellipsoid(Vec3::new(x, -3.0, -62.0 - 8.0 * dice(k)), Vec3::new(16.0, 9.0 + 4.0 * dice(k + 4), 10.0), hex(0x3f5f8a));
            g.append(&props::pine(hex(0x35607a), 2.0), put(-34.0 + 6.8 * k as f32, 0.0, -31.0 - 5.0 * dice(k + 8), k as f32, 5.4 + 2.0 * dice(k)));
        }
        g
    });
    let mut kids = vec![];
    for s in [-1.0f32, 1.0] {
        kids.push(lamp(kit, Vec3::new(s * 6.6, 3.6, -9.2), hex(0xffb95a), 260_000.0, 11.0));
    }
    kids.push(set);
    // La luna llena, con su halo.
    let glow = kit.mats.glow.clone();
    let add = light_material(kit);
    let mut m = Geo::new();
    m.disc_z(Vec3::ZERO, 7.0, hex(0xfff3cf));
    for (x, y, r) in [(-2.4f32, 1.8f32, 1.3f32), (2.0, -1.5, 1.7), (2.6, 2.8, 0.8), (-2.8, -2.6, 0.9), (0.2, 0.8, 0.6)] {
        m.disc_z(Vec3::new(x, y, 0.1), r, hex(0xf0dca8));
    }
    let at = Vec3::new(24.0, 15.0, -88.0);
    kids.push(kit.geo(m, &glow, Transform::from_translation(at)));
    let mut h = Geo::new();
    h.surface(48, 6, true, |u, v| { let (a, r) = (u * TAU, 6.6 + 9.0 * (1.0 - v)); Vec3::new(a.cos() * r, a.sin() * r, 0.0) }, |p, _| hex(0xb8c4ff).with_alpha(0.32 * (1.0 - (p.xy().length() - 6.6) / 9.0).clamp(0.0, 1.0).powi(2)));
    kids.push(kit.geo(h, &add, Transform::from_translation(at - Vec3::Z)));
    for k in 0..44usize {
        let mesh = kit.ball();
        let paint = kit.paint(hex(0xfdf6e0), true);
        let p = Vec3::new(-85.0 + 170.0 * dice(k + 500), 13.0 + 26.0 * dice(k + 600), -100.0);
        kids.push(kit.commands.spawn((Mesh3d(mesh), MeshMaterial3d(paint), Transform::from_translation(p).with_scale(Vec3::splat(0.14 + 0.2 * dice(k)))) ).id());
    }
    // Bancos de niebla que cruzan el patio.
    let mist = kit.material("niebla", Color::WHITE, |_| StandardMaterial { unlit: true, alpha_mode: AlphaMode::Blend, cull_mode: None, ..default() });
    let puff = kit.cached("niebla", || {
        let mut g = Geo::new();
        g.surface(32, 8, true, |u, v| { let (a, r) = (-u * TAU, 1.0 - v); Vec3::new(a.cos() * r, 0.05 * (a * 3.0).sin() * r, a.sin() * r * 0.42) }, |p, _| {
            let d = Vec2::new(p.x, p.z / 0.42).length();
            hex(0xaab4ee).with_alpha(0.2 * (1.0 - d).max(0.0).powf(1.3))
        });
        g
    });
    for k in 0..12usize {
        let at = Vec3::new(-22.0 + 4.0 * k as f32, 0.45 + 0.5 * dice(k), -11.0 + 13.0 * dice(k + 50));
        kids.push(kit.commands.spawn((Mesh3d(puff.clone()), MeshMaterial3d(mist.clone()), Transform::from_translation(at).with_scale(Vec3::splat(4.5 + 2.5 * dice(k + 20))), Cross { velocity: Vec3::X * (0.35 + 0.3 * dice(k + 3)), limit: 24.0 }, NotShadowCaster)).id());
    }
    for k in 0..6usize {
        let at = Vec3::new(-14.0 + 5.0 * k as f32, 6.0 + 2.6 * dice(k + 11), -9.0 - 4.0 * dice(k + 17));
        let hub = kit.root(Transform::from_translation(at));
        let e = kit.toy(bat(), Transform::from_scale(Vec3::splat(1.1)));
        kit.commands.entity(hub).insert(Cross { velocity: Vec3::X * (1.6 + dice(k)) * if k % 2 == 0 { 1.0 } else { -1.0 }, limit: 19.0 });
        kit.commands.entity(e).insert(Bob { base: Vec3::ZERO, amp: 0.45, speed: 3.6 + dice(k), phase: k as f32 });
        kit.adopt(hub, &[e]);
        kids.push(hub);
    }
    kids.push(lamp(kit, Vec3::new(0.0, 3.0, -11.6), hex(0xffa040), 380_000.0, 13.0));
    kids.push(crate::sky::dome(kit, hex(0x5a5fae), hex(0x141a4a)));
    kids
}

/// Haz de una linterna: cono y mancha en el suelo.
fn beam_parts(kit: &mut Kit, i: usize) -> [Entity; 2] {
    let c = mix(hex(0xfff0c0), PLAYER_COLORS[i], 0.5);
    let m = light_material(kit);
    // Tres conos, uno dentro de otro: el centro del haz brilla más que el borde.
    let mut b = beam(c, 1.0, 1.0);
    for r in [0.72f32, 0.42] {
        b.append(&beam(lighten(c, 0.25), 1.0, 1.0), Transform::from_scale(Vec3::new(r, 1.0, r)));
    }
    let cone = kit.geo(b, &m, Transform::from_scale(HIDDEN));
    let mut g = Geo::new();
    g.surface(40, 8, true, |u, v| { let (a, r) = (-u * TAU, 1.0 - v); Vec3::new(a.cos() * r, 0.0, a.sin() * r) }, |p, _| c.with_alpha(0.75 * smooth(1.0, 0.5, p.length())));
    let pool = kit.geo(g, &m, Transform::from_scale(HIDDEN));
    for e in [cone, pool] {
        kit.commands.entity(e).insert(NotShadowCaster);
    }
    [cone, pool]
}

/// Dónde van la linterna, el cono y la mancha para alumbrar `to`.
fn beam_pose(i: usize, to: Vec2) -> [Transform; 3] {
    let dir2 = (to - lamp_at(i)).normalize_or(Vec2::NEG_Y);
    let from = body_at(i) + floor(dir2, 0.0) * 0.86 + Vec3::Y * 1.46;
    let end = floor(to, 0.35);
    let d = end - from;
    let len = d.length();
    let r = width(lamp_at(i).distance(to)) + 0.35;
    let mut torch = Transform::from_translation(from);
    torch.look_to(d, Vec3::Y);
    let cone = Transform::from_translation(from + d.normalize() * 0.3).with_rotation(Quat::from_rotation_arc(Vec3::NEG_Y, d.normalize())).with_scale(Vec3::new(r, len, r));
    let pool = Transform::from_translation(floor(to, 0.09 + 0.01 * i as f32)).with_rotation(Quat::from_rotation_y((-dir2.x).atan2(-dir2.y))).with_scale(Vec3::new(r, 1.0, r * 1.5));
    [torch, cone, pool]
}

fn setup(mut kit: Kit, session: Res<Session>, mut rig: ResMut<CameraRig>) {
    let root = scene_root(&mut kit);
    let mut kids = scenery(&mut kit);
    let night = Night::new((rand::random::<f32>() * 900.0) as usize);
    let watch = [0, 1].map(Watch::new);
    for i in 0..session.len() {
        let e = player(&mut kit, &session, i, Transform::from_translation(body_at(i.min(1))).with_rotation(Quat::from_rotation_y(i as f32 - 0.5)).with_scale(Vec3::splat(1.2)), Anim::Aim);
        name_over(&mut kit, e, i, &session, 2.5);
        kids.push(e);
    }
    let mut torches = [Entity::PLACEHOLDER; 2];
    let (mut cones, mut pools) = (torches, torches);
    for i in 0..2 {
        torches[i] = kit.toy(torch(PLAYER_COLORS[i]), Transform::from_translation(body_at(i)));
        [cones[i], pools[i]] = beam_parts(&mut kit, i);
        // Alumbra de verdad, sin sombras: esas son cosa de la luna.
        let light = kit.commands.spawn((SpotLight { color: mix(hex(0xfff0c0), PLAYER_COLORS[i], 0.2), intensity: 5_000_000.0, range: 22.0, outer_angle: 0.24, inner_angle: 0.12, shadows_enabled: false, ..default() }, Transform::from_translation(body_at(i)), Beam(i))).id();
        kids.extend([torches[i], cones[i], pools[i], light]);
    }
    let m = sheet(&mut kit);
    let mut ghosts = vec![];
    let mut signs = vec![];
    for (k, g) in night.ghosts.iter().enumerate() {
        let mesh = kit.cached_kind("fantasma", g.kind as usize, || phantom(g.kind));
        let e = kit.commands.spawn((Mesh3d(mesh), MeshMaterial3d(m.clone()), Transform::from_scale(HIDDEN))).id();
        ghosts.push(e);
        for i in (0..2).filter(|_| g.kind == Kind::Big) {
            let (ball, paint) = (kit.ball(), kit.paint(PLAYER_COLORS[i], true));
            let b = kit.commands.spawn((Mesh3d(ball), MeshMaterial3d(paint), Transform::from_xyz(i as f32 * 0.8 - 0.4, 3.5, 0.0).with_scale(Vec3::splat(0.16)), NotShadowCaster)).id();
            kit.adopt(e, &[b]);
            signs.push((k, i, b));
        }
    }
    kids.extend(&ghosts);
    let glow = kit.mats.glow.clone();
    let hearts: Vec<Entity> = (0..HEARTS).map(|_| kit.geo(props::heart(hex(0xff5a78)), &glow, Transform::from_scale(HIDDEN))).collect();
    kids.extend(&hearts);
    kit.adopt(root, &kids);
    rig.cut_to(EYE, LOOK, FOV);
    kit.commands.insert_resource(Yard { night, watch, aims: watch.map(|w| w.aim), ghosts, signs, torches, cones, pools, hearts, laugh: -9.0, hugged: -9.0, ended: None });
}

fn play(mut kit: Kit, mut table: Table, mut s: ResMut<Yard>, mut actors: Query<(&Actor, &mut Transform, &mut AvatarAnim)>, mut lights: Query<(&Beam, &mut Transform), Without<Actor>>, mut tf: Query<&mut Transform, (Without<Actor>, Without<Beam>)>) {
    let s = &mut *s;
    let (t, dt, lv) = (table.t(), table.dt(), table.level());
    let bots = [0, 1].map(|i| table.bot(i));
    for i in 0..2 {
        let to = if bots[i] {
            let mate = bots[1 - i].then_some(s.watch[1 - i].want);
            if s.ended.is_none() {
                s.watch[i].think(i, &s.night, mate, t, dt, lv);
            }
            s.watch[i].aim
        } else {
            ground_at(table.aim(i))
        };
        // Un pelín de inercia: el haz barre, no salta.
        s.aims[i] = s.aims[i].lerp(to, 1.0 - (-16.0 * dt).exp());
    }
    let events = if s.ended.is_none() { s.night.step(t, dt, s.aims) } else { vec![] };
    for e in events {
        match e {
            Event::Vanished(k) => {
                let g = s.night.ghosts[k];
                let at = floor(g.at(t), 1.4);
                let big = g.kind == Kind::Big;
                burst(&mut kit, at, hex(0xe4ecff), if big { 24 } else { 11 }, if big { 0.24 } else { 0.15 }, if big { 4.4 } else { 2.8 });
                let who = if big { VIOLET } else { accent(g.beams[1] as usize) };
                pop_text(&mut kit, at + Vec3::Y, if big { "¡Entre los dos!" } else { ["¡Puf!", "¡Fuera!", "¡Adiós!"][k % 3] }, if big { 54.0 } else { 32.0 }, who, 0.9);
                sfx(&mut kit.commands, Sfx::Puff);
                if big {
                    sfx(&mut kit.commands, Sfx::Good);
                    (0..2).for_each(|i| { kit.commands.write_message(Buzz(i, Haptic::Good)); });
                }
            }
            Event::Hugged(k) => {
                s.hugged = t;
                let g = s.night.ghosts[k];
                burst(&mut kit, floor(HOME, 3.4), hex(0xff4d6d), 12, 0.13, 3.2);
                pop_text(&mut kit, floor(HOME, 4.9), if g.kind == Kind::Big { "¡Abrazo de oso!" } else { "¡Abrazo!" }, 50.0, CORAL, 1.1);
                sfx(&mut kit.commands, Sfx::Bad);
                table.rig.shake = 0.14;
                (0..2).for_each(|i| jolt(&mut kit, i));
            }
        }
    }
    let night = &s.night;
    if s.ended.is_none() && night.over(t) {
        s.ended = Some(t);
        if night.hearts > 0 {
            shout(&mut kit.commands, "¡Quiquiriquí! ¡Amanece!", hex(0xffd23a), 1.8);
            sfx(&mut kit.commands, Sfx::Fanfare);
            hooray(&mut kit, floor(HOME, 4.0));
        } else {
            shout(&mut kit.commands, "¡Abrazados!", CORAL, 1.8);
        }
    }
    // A quien se ríe del haz solitario se le oye.
    if let Some(g) = night.ghosts.iter().find(|g| g.here(t) && g.kind == Kind::Big && g.beams[0] != g.beams[1]).filter(|_| t - s.laugh > 1.7 && s.ended.is_none()) {
        s.laugh = t;
        pop_text(&mut kit, floor(g.at(t), 4.6), "¡Ja, ja! ¡Con uno no!", 32.0, VIOLET, 1.1);
        sfx(&mut kit.commands, Sfx::Hop);
    }
    let mut set = |e: Entity, to: Transform| {
        if let Ok(mut p) = tf.get_mut(e) {
            *p = to;
        }
    };
    for (k, (g, e)) in night.ghosts.iter().zip(&s.ghosts).enumerate() {
        let size = g.kind.radius() * 1.15;
        let p = g.at(t);
        let n = if g.here(t) { g.beams.iter().filter(|b| **b).count() } else { 0 };
        // Al final de la noche se van todos volando.
        let leave = g.gone.map(|x| x.0).or(s.ended).map_or(0.0, |x| ((t - x) / 0.45).clamp(0.0, 1.0));
        let appear = smooth(0.0, 0.9, t - g.born);
        let hurt = g.kind.drain(n) > 0.0;
        let shiver = if hurt { 0.09 * (t * 55.0 + k as f32).sin() } else { 0.0 };
        let laugh = if n == 1 && !hurt { 0.09 * (t * 16.0).sin().abs() } else { 0.0 };
        let left = 0.62 + 0.38 * (g.hp / g.kind.grit()).clamp(0.0, 1.0);
        let k1 = size * appear * left * (1.0 - leave);
        set(*e, if t < g.born || k1 < 1e-3 { Transform::from_scale(HIDDEN) } else {
            Transform::from_translation(floor(p, 0.42 + 0.16 * (t * 2.4 + k as f32).sin() + 2.4 * leave) + Vec3::X * shiver)
                .with_rotation(Quat::from_rotation_y((HOME.x - p.x).atan2(HOME.y - p.y) * 0.8 + leave * 6.0) * Quat::from_rotation_z(0.1 * (t * 1.9 + k as f32).sin()))
                .with_scale(Vec3::new(k1 * (1.0 + laugh), k1 * (1.0 + laugh * 1.6), k1))
        });
    }
    for (k, i, e) in &s.signs {
        let on = night.ghosts[*k].beams[*i];
        set(*e, Transform::from_xyz(*i as f32 * 0.8 - 0.4, 3.5, 0.0).with_scale(Vec3::splat(if on { 0.34 + 0.05 * (t * 20.0).sin() } else { 0.15 })));
    }
    for (k, e) in s.hearts.iter().enumerate() {
        let x = row(HEARTS as usize, 0.86)[k];
        let on = (k as u32) < night.hearts;
        set(*e, xyz(HOME.x + x, 3.95 + 0.05 * (t * 3.0 + k as f32).sin(), HOME.y).with_scale(if on { Vec3::splat(0.38) } else { HIDDEN }));
    }
    for i in 0..2 {
        let [torch, cone, pool] = beam_pose(i, s.aims[i]);
        set(s.torches[i], torch);
        set(s.cones[i], cone);
        set(s.pools[i], pool);
        for (_, mut p) in lights.iter_mut().filter(|(b, _)| b.0 == i) {
            *p = torch;
        }
    }
    let won = night.hearts > 0 && night.total as f32 >= RANKS[2];
    for (a, mut p, mut anim) in &mut actors {
        let i = a.0.min(1);
        let d = s.aims[i] - lamp_at(i);
        p.rotation = Quat::from_rotation_y(turn_to(p.rotation.to_euler(EulerRot::YXZ).0, d.x.atan2(d.y), 1.0 - (-14.0 * dt).exp()));
        anim.play(match s.ended {
            Some(_) if won => Anim::Cheer,
            Some(_) => Anim::Sad,
            None if t - s.hugged < 0.8 => Anim::Fright,
            None => Anim::Aim,
        });
    }
    let total = night.total;
    let what = if total == 1 { "fantasma" } else { "fantasmas" };
    table.clock(format!("{} s · {total} {what}", (NIGHTFALL - s.ended.unwrap_or(t)).max(0.0).ceil()));
    let big = night.ghosts.iter().any(|g| g.here(t) && g.kind == Kind::Big && g.r < 8.5);
    for i in 0..table.n() {
        let mine = night.caught[i.min(1)];
        table.score(i, format!("{mine} {}", if mine == 1 { "fantasma" } else { "fantasmas" }));
        let text = if s.ended.is_some() {
            "¡Se acabó la noche!"
        } else if big {
            "¡Viene uno grande! Alumbradlo los dos a la vez"
        } else {
            "Alumbra a los fantasmas antes de que os abracen"
        };
        table.pad(i, text, s.ended.is_none(), Pad::Aim { action: None });
    }
    if s.ended.is_some_and(|e| t > e + 2.6) {
        table.record_pair(total as f32);
        let hearts = match night.hearts {
            0 => "sin corazones".into(),
            1 => "queda 1 corazón".into(),
            n => format!("quedan {n} corazones"),
        };
        table.finish_coop(Rank::above(total as f32, RANKS), format!("{total} {what} · {hearts}"));
    }
}

pub fn miniature(kit: &mut Kit, kids: &mut Vec<Entity>) -> (Vec3, Vec3, f32, Color) {
    kids.extend(scenery(kit));
    let aims = [Vec2::new(-3.6, -3.4), Vec2::new(-2.0, -3.8)];
    for i in 0..2usize {
        let d = aims[i] - lamp_at(i);
        kids.push(kit.avatar_playing(&dressed(i, [5, 2][i]), Transform::from_translation(body_at(i)).with_rotation(Quat::from_rotation_y(d.x.atan2(d.y) + 0.5)).with_scale(Vec3::splat(1.2)), Anim::Aim, i as f32));
        let [torch_at, cone_at, pool_at] = beam_pose(i, aims[i]);
        kids.push(kit.toy(torch(PLAYER_COLORS[i]), torch_at));
        let [cone, pool] = beam_parts(kit, i);
        kit.commands.entity(cone).insert(cone_at);
        kit.commands.entity(pool).insert(pool_at);
        kids.extend([cone, pool]);
    }
    let m = sheet(kit);
    for (kind, x, z, s) in [(Kind::Big, -2.9f32, -4.0f32, 1.35f32), (Kind::Small, 2.7, -2.2, 0.75), (Kind::Quick, 4.3, -4.2, 0.65), (Kind::Small, 0.6, -5.6, 0.7)] {
        kids.push(kit.geo(phantom(kind), &m, put(x, 0.5, z, -x * 0.1, s)));
    }
    (Vec3::new(0.6, 3.9, 8.0), Vec3::new(-0.2, 2.3, -3.0), 0.72, hex(0x2a3070))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_big_ones_need_both_torches() {
        assert_eq!([0, 1, 2].map(|n| Kind::Big.drain(n)), [0.0, 0.0, 1.0]);
        assert_eq!([0, 1, 2].map(|n| Kind::Small.drain(n)), [0.0, 1.0, 2.0]);
        // Y con las linternas de verdad: uno solo no puede; entre los dos, sí.
        let alone = |aims: fn(Vec2) -> [Vec2; 2]| {
            let mut n = Night { ghosts: vec![Ghost { kind: Kind::Big, born: 0.0, angle: 1.2, r: FAR, hp: Kind::Big.grit(), beams: [false; 2], gone: None }], hearts: HEARTS, caught: [0; 2], total: 0 };
            let mut t = 0.0;
            while !n.over(t) {
                let p = n.ghosts[0].at(t);
                n.step(t, 1.0 / 60.0, aims(p));
                t += 1.0 / 60.0;
            }
            (n.total, n.hearts, n.caught)
        };
        assert_eq!(alone(|p| [p, Vec2::new(9.0, 1.0)]), (0, HEARTS - 2, [0, 0]), "con una sola linterna, abrazo doble");
        assert_eq!(alone(|p| [p, p]), (1, HEARTS, [1, 1]));
    }

    #[test]
    fn the_beam_is_a_cone() {
        let (from, to) = (Vec2::ZERO, Vec2::new(0.0, -8.0));
        assert!(lit(from, to, Vec2::new(0.0, -5.0), 0.5) && lit(from, to, Vec2::new(1.1, -7.5), 0.5));
        assert!(!lit(from, to, Vec2::new(1.5, -1.0), 0.5), "de cerca es estrecho");
        assert!(!lit(from, to, Vec2::new(0.0, 2.0), 0.5), "por detrás no alumbra");
        assert!(!lit(from, to, Vec2::new(0.0, -11.0), 0.5), "ni más allá de donde se apunta");
        // La mirilla cae donde toca en la pantalla.
        let (l, r) = (ground_at(Vec2::new(-0.6, 0.0)), ground_at(Vec2::new(0.6, 0.0)));
        assert!(l.x < -3.0 && r.x > 3.0 && (l.x + r.x).abs() < 1e-3);
        assert!(ground_at(Vec2::new(0.0, 0.5)).y < ground_at(Vec2::ZERO).y);
        for x in [-1.0, 0.0, 1.0] {
            for y in [-1.0, 0.0, 1.0] {
                let p = ground_at(Vec2::new(x, y));
                assert!(p.is_finite() && p.distance(HOME) < FAR + 0.01);
            }
        }
    }

    fn vigil(lv: Difficulty, seed: usize) -> (u32, u32) {
        let (mut n, mut w, mut t, dt) = (Night::new(seed), [0, 1].map(Watch::new), 0.0, 1.0 / 30.0);
        while !n.over(t) {
            for i in 0..2 {
                let mate = Some(w[1 - i].want);
                w[i].think(i, &n, mate, t, dt, lv);
            }
            n.step(t, dt, w.map(|w| w.aim));
            t += dt;
        }
        (n.total, n.hearts)
    }

    #[test]
    fn two_bots_hold_the_yard_and_the_ranks_fit() {
        for lv in [Difficulty::Easy, Difficulty::Medium, Difficulty::Hard] {
            let all: Vec<_> = (0..100).map(|k| vigil(lv, k * 7)).collect();
            let ranks = [Rank::A, Rank::B, Rank::C, Rank::D].map(|r| all.iter().filter(|x| Rank::above(x.0 as f32, RANKS) == r).count());
            println!("{lv:?}: de {} a {}, media {}, corazones {:.1}, A-D {ranks:?}", all.iter().map(|x| x.0).min().unwrap(), all.iter().map(|x| x.0).max().unwrap(), all.iter().map(|x| x.0).sum::<u32>() / 100, all.iter().map(|x| x.1).sum::<u32>() as f32 / 100.0);
            if lv == Difficulty::Medium {
                assert!(ranks[1] + ranks[2] >= 80, "{ranks:?}");
            }
        }
        assert!(parade(3).len() == CROWD && CROWD as f32 >= RANKS[0] + 3.0 && parade(3).iter().all(|g| g.born < NIGHTFALL - 4.0));
    }
}
