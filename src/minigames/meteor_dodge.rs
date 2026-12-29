//! Lluvia de Meteoritos: un asteroide hecho a losas, muy poca gravedad y un cielo que se cae.
//! Cada meteorito avisa con su sombra, hunde la losa donde da y agrieta las de alrededor.

use std::f32::consts::{PI, TAU};

use bevy::light::NotShadowCaster;

use super::blind_auction::attach;
use super::decor::*;
use super::shared::*;
use super::table::*;
use super::*;
use crate::avatar::rig::{NECK_BONE, TORSO};
use crate::avatar::{Anim, AvatarAnim};
use crate::booth::dressed;
use crate::network::{Haptic, Pad};
use crate::textures::Tex;

/// Mitad del asteroide a lo ancho y a lo largo.
const HALF: Vec2 = Vec2::new(6.9, 4.5);
const CELL: f32 = 1.32;
/// Aquí se cae despacio: un salto dura 1,3 segundos.
const GRAVITY: f32 = 6.4;
const JUMP: f32 = 4.2;
const SPEED: f32 = 4.0;
/// Perdón de última hora: aún se puede saltar justo al quedarse sin suelo.
const COYOTE: f32 = 0.14;
/// Lo que tarda en hundirse una losa sentenciada.
const TREMBLE: f32 = 0.45;
const LIMIT: f32 = 45.0;
/// Meteoritos a la vez, como mucho.
const ROCKS: usize = 14;
/// De dónde vienen los meteoritos.
const FROM: Vec3 = Vec3::new(0.42, 1.0, -0.38);
const BODY: f32 = 0.86;

// ---------------------------------------------------------------- Reglas

#[derive(Clone, Copy, Debug, PartialEq)]
enum Slab {
    Whole,
    Cracked,
    /// Tiembla; lo que le queda para hundirse.
    Shaking(f32),
    Gone,
}

#[derive(Clone, Copy, Debug)]
struct Rock {
    at: Vec2,
    r: f32,
    /// Segundos que faltan para el golpe y los que había al avisar.
    left: f32,
    total: f32,
}

#[derive(Clone, Copy, Debug, Default)]
struct Leap {
    y: f32,
    vy: f32,
    air: bool,
    /// Segundos sin suelo bajo los pies.
    late: f32,
    /// Cuándo se perdió en el espacio.
    lost: Option<f32>,
}

impl Leap {
    fn ready(&self) -> bool {
        self.lost.is_none() && (!self.air || self.late < COYOTE) && self.vy <= 0.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Event {
    Hit { at: Vec2, r: f32 },
    Cracked(usize),
    Sunk(usize),
    Jumped(usize),
    Landed(usize),
    Knocked(usize),
    Lost(usize),
}

struct Field {
    /// Centro de cada losa: el suelo de un punto es la losa más cercana.
    sites: Vec<Vec2>,
    /// Losas vecinas de cada una.
    near: Vec<Vec<usize>>,
    slabs: Vec<Slab>,
    rocks: [Option<Rock>; ROCKS],
    all: Vec<Mover>,
    leaps: Vec<Leap>,
    t: f32,
    /// Lo que falta para el próximo meteorito.
    next: f32,
}

/// Centros de las losas: una rejilla desordenada dentro de una elipse.
fn sites() -> Vec<Vec2> {
    let (nx, nz) = ((HALF.x / CELL) as i32 + 1, (HALF.y / CELL) as i32 + 1);
    (-nz..=nz)
        .flat_map(|j| (-nx..=nx).map(move |i| (i, j)))
        .map(|(i, j)| {
            let k = ((i + 20) * 31 + (j + 20) * 7) as usize;
            let shift = if j % 2 == 0 { 0.0 } else { 0.5 };
            Vec2::new(i as f32 + shift + (dice(k) - 0.5) * 0.5, j as f32 + (dice(k + 5) - 0.5) * 0.45) * CELL
        })
        .filter(|p| (*p / HALF).length() < 0.93)
        .collect()
}

/// Segundos entre un meteorito y el siguiente.
fn pace(t: f32) -> f32 {
    1.4 + (0.42 - 1.4) * (t / 36.0).min(1.0)
}

/// Aviso que da la sombra antes del golpe.
fn warning(t: f32) -> f32 {
    1.5 + (0.95 - 1.5) * (t / 30.0).min(1.0)
}

impl Field {
    fn new(n: usize) -> Self {
        let sites = sites();
        let all = ring(n, 1.0).into_iter().map(|p| Mover { face: if n > 1 { (-p.x).atan2(-p.y) } else { 0.0 }, ..Mover::new(if n > 1 { p * Vec2::new(3.9, 2.4) } else { Vec2::ZERO }) }).collect();
        let near = sites.iter().map(|p| (0..sites.len()).filter(|k| (0.1..CELL * 1.6).contains(&sites[*k].distance(*p))).collect()).collect();
        Self { slabs: vec![Slab::Whole; sites.len()], sites, near, rocks: [None; ROCKS], all, leaps: vec![Leap::default(); n], t: 0.0, next: 0.8 }
    }

    /// Losa que hay en un punto, si aún aguanta.
    fn under(&self, p: Vec2) -> Option<usize> {
        if (p / HALF).length() > 1.0 {
            return None;
        }
        let k = (0..self.sites.len()).min_by(|a, b| self.sites[*a].distance_squared(p).total_cmp(&self.sites[*b].distance_squared(p)))?;
        (self.slabs[k] != Slab::Gone).then_some(k)
    }

    fn alive(&self) -> usize {
        self.leaps.iter().filter(|l| l.lost.is_none()).count()
    }

    /// Suelta un meteorito: a veces va a por alguien; otras, adonde quede suelo.
    fn launch(&mut self) {
        let Some(slot) = self.rocks.iter().position(Option::is_none) else { return };
        let r = rand::random::<f32>;
        let crowd: Vec<usize> = (0..self.all.len()).filter(|i| self.leaps[*i].lost.is_none()).collect();
        let solid: Vec<usize> = (0..self.sites.len()).filter(|k| matches!(self.slabs[*k], Slab::Whole | Slab::Cracked)).collect();
        let at = if !crowd.is_empty() && r() < 0.5 {
            let m = &self.all[crowd[rand::random_range(0..crowd.len())]];
            m.at + m.vel * 0.45 + Vec2::from_angle(r() * TAU) * 0.8 * r()
        } else if solid.is_empty() {
            return;
        } else {
            self.sites[solid[rand::random_range(0..solid.len())]]
        };
        // Los grandes llegan cuando ya le has cogido el truco.
        let big = self.t > 9.0 && r() < 0.16 + self.t * 0.007;
        let total = warning(self.t) + if big { 0.35 } else { 0.0 };
        self.rocks[slot] = Some(Rock { at: at.clamp(-HALF * 0.9, HALF * 0.9), r: if big { 1.75 } else { 1.0 }, left: total, total });
    }

    fn impact(&mut self, rock: Rock, events: &mut Vec<Event>) {
        events.push(Event::Hit { at: rock.at, r: rock.r });
        let nearest = self.under(rock.at);
        for k in 0..self.sites.len() {
            let d = self.sites[k].distance(rock.at);
            let doomed = nearest == Some(k) || d < rock.r * 0.72;
            self.slabs[k] = match self.slabs[k] {
                Slab::Whole | Slab::Cracked if doomed => Slab::Shaking(TREMBLE),
                Slab::Whole if d < rock.r + 0.75 => {
                    events.push(Event::Cracked(k));
                    Slab::Cracked
                }
                Slab::Cracked if d < rock.r + 0.35 => Slab::Shaking(TREMBLE * 1.8),
                s => s,
            };
        }
        for (i, m) in self.all.iter_mut().enumerate() {
            let (d, l) = (m.at - rock.at, &mut self.leaps[i]);
            if l.lost.is_some() || d.length() > rock.r + 0.55 || l.y < -0.1 {
                continue;
            }
            // Por el aire la onda llega más floja.
            let soft = if l.y > 0.7 { 0.55 } else { 1.0 };
            m.vel = d.normalize_or(Vec2::Y) * (3.6 + rock.r) * soft;
            m.stun = 0.5 * soft;
            l.vy = l.vy.max(2.6 * soft);
            l.air = true;
            l.late = COYOTE;
            events.push(Event::Knocked(i));
        }
    }

    fn step(&mut self, sticks: &[Vec2], jumps: &[bool], dt: f32) -> Vec<Event> {
        let mut events = vec![];
        self.t += dt;
        self.next -= dt;
        if self.next <= 0.0 {
            self.next = pace(self.t) * (0.75 + 0.5 * rand::random::<f32>());
            self.launch();
        }
        for i in 0..ROCKS {
            if let Some(mut rock) = self.rocks[i] {
                rock.left -= dt;
                self.rocks[i] = (rock.left > 0.0).then_some(rock);
                if rock.left <= 0.0 {
                    self.impact(rock, &mut events);
                }
            }
        }
        for (k, s) in self.slabs.iter_mut().enumerate() {
            if let Slab::Shaking(left) = s {
                *left -= dt;
                if *left <= 0.0 {
                    *s = Slab::Gone;
                    events.push(Event::Sunk(k));
                }
            }
        }
        for i in 0..self.all.len() {
            if self.leaps[i].lost.is_some() {
                continue;
            }
            if jumps[i] && self.leaps[i].ready() && self.all[i].stun <= 0.0 {
                self.leaps[i] = Leap { y: self.leaps[i].y.max(0.0), vy: JUMP, air: true, late: COYOTE, lost: None };
                events.push(Event::Jumped(i));
            }
            let air = self.leaps[i].air;
            // En pleno salto se gobierna, pero con pereza.
            self.all[i].drive(sticks[i], SPEED, if air { 3.2 } else { 10.0 }, dt);
            let solid = self.under(self.all[i].at).is_some();
            let l = &mut self.leaps[i];
            if !l.air && !solid {
                (l.air, l.late, l.vy) = (true, 0.0, 0.0);
            }
            if l.air {
                let before = l.y;
                l.late += dt;
                l.vy -= GRAVITY * dt;
                l.y += l.vy * dt;
                if before >= -0.12 && l.y <= 0.0 && l.vy <= 0.0 && solid {
                    *l = Leap::default();
                    events.push(Event::Landed(i));
                } else if l.y < -0.6 {
                    l.lost = Some(self.t);
                    self.all[i].out = true;
                    events.push(Event::Lost(i));
                }
            }
        }
        // Quien va por el aire pasa por encima de los demás.
        let held: Vec<bool> = self.all.iter().map(|m| m.out).collect();
        for (m, l) in self.all.iter_mut().zip(&self.leaps) {
            m.out |= l.air;
        }
        jostle(&mut self.all, 0.34);
        for (m, out) in self.all.iter_mut().zip(held) {
            m.out = out;
        }
        events
    }
}

/// Lo que tiene en la cabeza una CPU.
#[derive(Clone, Copy, Debug, Default)]
struct Mind {
    goal: Vec2,
    wait: f32,
}

/// Huye de las sombras que ya ha visto, busca suelo sano y salta los agujeros.
fn think(f: &Field, i: usize, mind: &mut Mind, level: Difficulty, dt: f32) -> (Vec2, bool) {
    let (me, leap) = (&f.all[i], &f.leaps[i]);
    if leap.lost.is_some() {
        return (Vec2::ZERO, false);
    }
    let late = by_level(level, [0.85, 0.5, 0.25]);
    let risk = |p: Vec2| -> f32 {
        f.rocks.iter().flatten().filter(|r| r.total - r.left > late).map(|r| 9.0 * (1.35 - p.distance(r.at) / (r.r + 0.75)).max(0.0)).sum()
    };
    mind.wait -= dt;
    if mind.wait <= 0.0 {
        mind.wait = by_level(level, [0.5, 0.32, 0.2]) * (0.7 + 0.6 * rand::random::<f32>());
        let noise = by_level(level, [1.6, 0.8, 0.35]);
        let cost = |k: usize| {
            let p = f.sites[k];
            // Una losa rodeada de vacío es mal sitio para quedarse.
            let holes = 7.0 - f.near[k].iter().filter(|j| f.slabs[**j] != Slab::Gone).count() as f32;
            let worn = if f.slabs[k] == Slab::Cracked { 0.8 } else { 0.0 };
            let crowd = f.all.iter().enumerate().filter(|(j, m)| *j != i && !m.out && m.at.distance(p) < 1.2).count() as f32;
            risk(p) + me.at.distance(p) * 0.55 + holes.max(0.0) * 0.4 + worn + crowd * 0.5 + gauss(0.0, noise)
        };
        let best = (0..f.sites.len())
            .filter(|k| matches!(f.slabs[*k], Slab::Whole | Slab::Cracked) && f.sites[*k].distance(me.at) < 4.8)
            .map(|k| (cost(k), k))
            .min_by(|a, b| a.0.total_cmp(&b.0));
        mind.goal = best.map_or(me.at, |b| f.sites[b.1]);
    }
    let stick = seek(me.at, mind.goal);
    let ahead = me.at + stick * by_level(level, [0.45, 0.6, 0.7]);
    let gap = stick.length() > 0.3 && f.under(ahead).is_none();
    let sinking = f.under(me.at).is_none_or(|k| matches!(f.slabs[k], Slab::Shaking(l) if l < 0.2));
    let blast = f.rocks.iter().flatten().any(|r| r.left < 0.3 && r.at.distance(me.at) < r.r + 0.3) && level != Difficulty::Easy;
    (stick, gap || sinking || blast)
}

// ---------------------------------------------------------------- Losas y meteoritos

/// Contorno de cada losa: lo que queda más cerca de su centro que de ningún otro.
fn outline(sites: &[Vec2], k: usize) -> Vec<Vec2> {
    let mut poly: Vec<Vec2> = (0..40)
        .map(|i| {
            let a = i as f32 / 40.0 * TAU;
            HALF * Vec2::from_angle(a) * (1.0 + 0.02 * (a * 7.0).sin())
        })
        .collect();
    for (j, q) in sites.iter().enumerate() {
        if j == k || q.distance(sites[k]) > CELL * 3.0 {
            continue;
        }
        let (mid, n) = ((*q + sites[k]) / 2.0, (*q - sites[k]).normalize());
        let side = |p: Vec2| (p - mid).dot(n);
        let mut cut = vec![];
        for i in 0..poly.len() {
            let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
            if side(a) <= 0.0 {
                cut.push(a);
            }
            if side(a) * side(b) < 0.0 {
                cut.push(a.lerp(b, side(a) / (side(a) - side(b))));
            }
        }
        poly = cut;
    }
    poly
}

/// Trazo plano en el suelo de `a` a `b`, con las puntas afiladas.
fn streak(g: &mut Geo, a: Vec2, b: Vec2, w: f32, y: f32, c: Color) {
    let d = (b - a).normalize_or(Vec2::X);
    let side = d.perp() * w;
    let rim = [a - d * w, a + side, b + side, b + d * w, b - side, a - side].map(|p| Vec3::new(p.x, y, p.y));
    let mid = (a + b) / 2.0;
    g.fan(Vec3::new(mid.x, y, mid.y), &rim, |_| Vec3::Y, c);
}

/// Losa de roca lunar, con el canto roto y, si está tocada, grietas al rojo.
fn slab(sites: &[Vec2], k: usize, cracked: bool) -> Geo {
    let poly = outline(sites, k);
    let mid = sites[k];
    let tone = mix(hex(0xaaa2ff), hex(0xd6d2ff), dice(k * 3 + 1));
    let tone = if cracked { mix(tone, hex(0x7a5a94), 0.5) } else { tone };
    let ring = |s: f32, y: f32| -> Vec<Vec3> { poly.iter().map(|p| (*p - mid) * s).map(|p| Vec3::new(p.x, y, p.y)).collect() };
    // De arriba abajo: borde de la cara, bisel, canto y raíz.
    let deep = 0.85 + 0.7 * dice(k + 40);
    let rings = [ring(0.93, 0.0), ring(0.98, -0.06), ring(0.95, -0.42), ring(0.5, -deep)];
    let mut g = Geo::new();
    g.tex(Tex::Sand);
    let mut top = rings[0].clone();
    if (top[1] - top[0]).cross(top[2] - top[0]).y < 0.0 {
        top.reverse();
    }
    g.fan(Vec3::ZERO, &top, |_| Vec3::Y, tone);
    let n = poly.len();
    for (r, pair) in rings.windows(2).enumerate() {
        let c = [lighten(tone, 0.12), darken(tone, 0.25), hex(0x7a5cb8)][r];
        g.tex(if r == 0 { Tex::Sand } else { Tex::Rock });
        for i in 0..n {
            let j = (i + 1) % n;
            let mut quad = [pair[0][i], pair[0][j], pair[1][j], pair[1][i]];
            let center = quad.iter().sum::<Vec3>() / 4.0;
            let mut normal = (quad[1] - quad[0]).cross(quad[2] - quad[0]).normalize_or(Vec3::Y);
            if normal.dot(Vec3::new(center.x, 0.0, center.z)) < 0.0 {
                normal = -normal;
                quad.reverse();
            }
            g.fan(center, &quad, |_| normal, c);
        }
    }
    g.fan(Vec3::Y * -deep, &top.iter().rev().map(|p| Vec3::new(p.x * 0.53, -deep, p.z * 0.53)).collect::<Vec<_>>(), |_| Vec3::NEG_Y, hex(0x3c2c60));
    g.tex(Tex::Sand);
    if cracked {
        for a in 0..4 {
            let turn = dice(k * 5 + a) * 1.2 + a as f32 * TAU / 4.0;
            let mut p = Vec2::from_angle(turn) * 0.05;
            for s in 0..3 {
                let q = p + Vec2::from_angle(turn + (dice(k + a * 7 + s) - 0.5) * 1.7) * 0.2;
                let w = 0.036 - 0.009 * s as f32;
                streak(g.tex(Tex::Plain), p, q, w * 2.0, 0.006, hex(0x35203f));
                streak(g.tex(Tex::Lamp), p, q, w, 0.012, hex(0xff8a2a));
                p = q;
            }
        }
    } else if dice(k + 9) < 0.42 {
        // Cráter de otro día, o un par de piedrecitas.
        let (r, o) = (0.13 + 0.14 * dice(k + 2), Vec2::from_angle(k as f32) * 0.18);
        g.lathe(Vec3::new(o.x, 0.0, o.y), &[(r * 1.35, 0.0), (r * 1.05, 0.045), (r * 0.8, 0.012), (0.0, 0.006)], 16, darken(tone, 0.13));
    } else if dice(k + 9) > 0.86 {
        let o = Vec2::from_angle(k as f32 * 2.0) * 0.3;
        g.ellipsoid_res(Vec3::new(o.x, 0.03, o.y), Vec3::new(0.09, 0.06, 0.08), darken(tone, 0.2), 8, 6);
        g.ellipsoid_res(Vec3::new(o.x + 0.15, 0.02, o.y + 0.08), Vec3::new(0.05, 0.04, 0.05), darken(tone, 0.1), 8, 6);
    }
    g
}

/// Meteorito de radio 1 con su cola, que apunta hacia +Y.
fn meteor() -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Basalt).append(&crate::props::rock(hex(0x6a4038), 4.0), Transform::from_xyz(0.0, -0.75, 0.0).with_scale(Vec3::splat(1.5)));
    g.tex(Tex::Lava).ellipsoid_res(Vec3::Y * -0.1, Vec3::splat(0.93), Color::WHITE, 18, 12);
    // Llamas en capas, de fuera adentro.
    for (k, (r, h, c)) in [(1.12, 3.6, 0xff5a1f), (0.86, 4.6, 0xffa02a), (0.5, 5.6, 0xffe27a)].into_iter().enumerate() {
        g.tex(Tex::Lamp).lathe(Vec3::ZERO, &[(r * 0.75, -0.35), (r, 0.1), (r * 0.82, h * 0.3), (r * 0.42, h * 0.62), (0.0, h)], 14, hex(c));
        for a in 0..5 {
            let q = (a as f32 + k as f32 * 0.4) / 5.0 * TAU;
            g.cone(Vec3::new(q.cos() * r * 0.75, 0.5, q.sin() * r * 0.75), r * 0.3, h * (0.42 + 0.2 * dice(a + k * 5)), hex(c));
        }
    }
    g
}

/// Sombra de aviso de radio 1: mancha oscura con el cerco al rojo.
fn shade() -> Geo {
    let mut g = Geo::new();
    g.disc(Vec3::Y * 0.02, 0.9, hex(0x1b0a2e).with_alpha(0.62));
    g.lathe(Vec3::Y * 0.03, &[(1.0, 0.0), (0.84, 0.0)], 40, hex(0xff4a2a).with_alpha(0.95));
    for k in 0..4 {
        let d = Vec2::from_angle(k as f32 * PI / 2.0 + PI / 4.0);
        g.block_q(Vec3::new(d.x * 0.72, 0.03, d.y * 0.72), Quat::from_rotation_y(-d.y.atan2(d.x)), Vec3::new(0.16, 0.004, 0.05), hex(0xffb02a).with_alpha(0.95));
    }
    g
}

fn shade_material(kit: &mut Kit) -> Handle<StandardMaterial> {
    kit.material("sombra-meteorito", Color::WHITE, |c| StandardMaterial { base_color: c, unlit: true, fog_enabled: false, alpha_mode: AlphaMode::Blend, ..default() })
}

// ---------------------------------------------------------------- El espacio

/// Ruido suave de nebulosa, de 0 a 1.
fn haze(d: Vec3, k: f32) -> f32 {
    let mut p = d * 2.6 + Vec3::new(k, k * 0.7, -k);
    let (mut v, mut amp) = (0.0, 0.5);
    for _ in 0..4 {
        p += Vec3::new((p.y * 1.3 + k).sin(), (p.z * 1.1).sin(), (p.x * 1.2 + k).sin()) * 0.7;
        v += amp * (0.5 + 0.5 * (p.x + p.y * 0.7 + p.z * 0.9).sin());
        amp *= 0.5;
        p = p * 1.9 + Vec3::splat(3.1);
    }
    (v / 0.94).clamp(0.0, 1.0)
}

/// Nebulosa y estrellas en una sola esfera de adorno.
fn heavens(kit: &mut Kit) -> Vec<Entity> {
    let glow = kit.mats.glow.clone();
    let cloud = kit.cached("nebulosa", || {
        let mut g = Geo::new();
        g.surface(
            180,
            110,
            true,
            |u, v| crate::geo::sphere_dir(-u, v) * 108.0,
            |p, _| {
                let d = p.normalize();
                let (a, b) = (haze(d, 1.7), haze(d, 5.2));
                let deep = mix(hex(0x15124e), hex(0x2f2a96), b);
                let pink = mix(deep, hex(0xd846b8), crate::avatar::rig::smooth(0.36, 0.86, a) * 0.9);
                mix(pink, hex(0x35c4dc), crate::avatar::rig::smooth(0.48, 0.92, b) * 0.75 * (1.0 - a))
            },
        );
        g
    });
    let stars = kit.cached("estrellas", || {
        let mut g = Geo::new();
        for k in 0..620 {
            let (a, y) = (dice(k * 3) * TAU, dice(k * 3 + 1) * 1.8 - 0.95);
            let r = (1.0 - (y * y).min(1.0)).sqrt();
            let d = Vec3::new(a.cos() * r, y, a.sin() * r).normalize();
            let s = 0.11 + 0.3 * dice(k * 3 + 2).powi(4);
            let c = [0xffffff, 0xbfe4ff, 0xffe6b0, 0xffc6ea][k % 4];
            g.ellipsoid_res(d * 96.0, Vec3::splat(s), hex(c), 6, 4);
            // Unas pocas brillan en cruz.
            if k % 23 == 0 {
                let turn = Quat::from_rotation_arc(Vec3::Z, d);
                for side in [Vec3::X, Vec3::Y] {
                    g.ellipsoid_res(d * 95.0, (turn * side).abs() * 1.5 + Vec3::splat(0.05), hex(c), 8, 6);
                }
            }
        }
        g
    });
    [cloud, stars].into_iter().map(|m| kit.commands.spawn((Mesh3d(m), MeshMaterial3d(glow.clone()), Transform::IDENTITY, NotShadowCaster)).id()).collect()
}

/// Planeta de radio 1 a franjas, con mancha y anillos.
fn ringed(c: [u32; 3], rings: bool) -> Geo {
    let mut g = Geo::new();
    let c = c.map(hex);
    g.tex(Tex::Plain).surface(
        56,
        40,
        true,
        crate::geo::sphere_dir,
        |p, _| {
            let w = (p.y * 11.0 + 0.5 * (p.x * 4.0).sin() + 0.35 * (p.z * 7.0 + p.y * 5.0).sin()).sin();
            let band = mix(c[0], c[1], (w * 1.6 * 0.5 + 0.5).clamp(0.0, 1.0));
            let spot = (Vec3::new(0.35, -0.22, 0.9).normalize() - p).length();
            if spot < 0.17 { c[2] } else { mix(band, c[2], ((0.24 - spot) * 8.0).clamp(0.0, 0.5)) }
        },
    );
    if rings {
        for (a, b, k) in [(1.36, 1.55, 0), (1.6, 1.86, 1), (1.9, 1.98, 0), (2.04, 2.2, 2)] {
            g.lathe(Vec3::ZERO, &[(a, -0.004), (b, -0.004), (b, 0.004), (a, 0.004), (a, -0.004)], 80, [hex(0xffe2b8), hex(0xf0a2c8), hex(0xb9a0ff)][k]);
        }
    }
    g
}

/// Cohete aparcado, de unos 2,6 de alto.
fn shuttle() -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Metal).lathe(Vec3::Y * 0.5, &[(0.0, 0.0), (0.34, 0.0), (0.5, 0.5), (0.48, 1.1), (0.3, 1.65)], 24, hex(0xf4f1ff));
    g.tex(Tex::Plain).lathe(Vec3::Y * 0.5, &[(0.31, 1.62), (0.2, 1.9), (0.0, 2.2)], 24, hex(0xf0434c));
    g.torus(Vec3::Y * 1.0, 0.5, 0.045, hex(0xf0434c));
    g.tex(Tex::Metal).torus_oriented(Vec3::new(0.0, 1.45, 0.46), Quat::from_rotation_x(PI / 2.0), 0.19, 0.05, hex(0xffc93a));
    g.tex(Tex::Lamp).ellipsoid_res(Vec3::new(0.0, 1.45, 0.45), Vec3::new(0.17, 0.17, 0.05), hex(0x8fe6ff), 14, 8);
    for k in 0..3 {
        let q = Quat::from_rotation_y(k as f32 * TAU / 3.0 + 0.5);
        g.tex(Tex::Plain).append(
            &{
                let mut f = Geo::new();
                f.prism(&[Vec2::new(0.36, 0.55), Vec2::new(0.48, 1.15), Vec2::new(0.86, 0.5), Vec2::new(0.82, 0.0), Vec2::new(0.6, 0.35)], 0.09, Transform::IDENTITY, hex(0xf0434c));
                f
            },
            Transform::from_rotation(q),
        );
    }
    g.tex(Tex::Metal).lathe(Vec3::Y * 0.28, &[(0.3, 0.0), (0.2, 0.24)], 18, COAL);
    g
}

/// Islote de roca suelto, para poner cosas encima.
fn islet(r: f32, seed: usize) -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Rock).surface(
        26,
        18,
        true,
        |u, v| {
            let d = crate::geo::sphere_dir(u, v);
            let lump = 1.0 + 0.16 * (d.x * 5.0 + seed as f32).sin() * (d.z * 4.0 + seed as f32 * 2.0).cos();
            Vec3::new(d.x * r * lump, if d.y > 0.0 { d.y * r * 0.16 } else { d.y * r * 0.85 * lump }, d.z * r * lump)
        },
        |p, _| mix(hex(0x7a5cb8), hex(0xe4d9ff), (p.y / r + 0.6).clamp(0.0, 1.0)),
    );
    for k in 0..4 {
        let a = dice(seed + k) * TAU;
        g.lathe(Vec3::new(a.cos() * r * 0.55, r * 0.11, a.sin() * r * 0.55), &[(r * 0.2, 0.0), (r * 0.15, r * 0.05), (r * 0.11, 0.01), (0.0, 0.0)], 14, hex(0x9284bd));
    }
    g
}

/// Todo lo que rodea al asteroide.
fn scenery(kit: &mut Kit) -> Vec<Entity> {
    let mut kids = heavens(kit);
    // El gigante anillado y dos lunas de colores.
    let giant = kit.toy(ringed([0xffa25e, 0xffd49a, 0xe4604e], true), xyz(-20.5, -13.0, -46.0).with_scale(Vec3::splat(11.5)).with_rotation(Quat::from_euler(EulerRot::ZXY, 0.36, 0.34, 0.0)));
    let mint = kit.toy(ringed([0x3fc7b0, 0x8ff0d2, 0x2a8fa8], false), xyz(27.0, -9.5, -44.0).with_scale(Vec3::splat(5.4)));
    let rose = kit.toy(ringed([0xe884c8, 0xf9b8dc, 0xa85ad0], false), xyz(15.5, -3.0, -52.0).with_scale(Vec3::splat(2.1)));
    kit.commands.entity(giant).insert(NotShadowCaster);
    for (e, w) in [(mint, 0.05), (rose, 0.12)] {
        kit.commands.entity(e).insert((Spin(Vec3::Y * w), NotShadowCaster));
    }
    kids.extend([giant, mint, rose]);
    // Islotes que flotan alrededor: el cohete, la bandera y la antena.
    for (k, (at, r)) in [(Vec3::new(-7.4, -0.5, -5.6), 1.75), (Vec3::new(7.9, -0.3, -5.2), 1.5), (Vec3::new(-9.6, -2.6, 2.6), 1.2), (Vec3::new(9.7, -3.0, 2.2), 1.5)].into_iter().enumerate() {
        let e = kit.toy(islet(r, k * 11 + 3), Transform::from_translation(at));
        let top = r * 0.14;
        match k {
            0 => {
                let s = kit.toy(shuttle(), xyz(0.0, top - 0.1, 0.0).with_rotation(Quat::from_rotation_y(0.4)).with_scale(Vec3::splat(1.05)));
                kit.adopt(e, &[s]);
            }
            1 => {
                let f = kit.toy(flag(hex(0xf0a000), 2.2), xyz(0.1, top - 0.05, 0.0));
                let mut dish = Geo::new();
                dish.tex(Tex::Metal).cylinder(Vec3::ZERO, 0.3, 0.12, 0.03, hex(0x6a6f8f)).tube(&[Vec3::ZERO, Vec3::Y * 0.6], 0.05, hex(0x8a90b0));
                let q = Transform::from_xyz(0.0, 0.7, 0.05).with_rotation(Quat::from_rotation_x(0.9));
                let mut cup = Geo::new();
                cup.tex(Tex::Metal).lathe(Vec3::ZERO, &[(0.0, -0.03), (0.3, 0.02), (0.52, 0.2), (0.48, 0.21), (0.28, 0.06), (0.0, 0.02)], 24, hex(0xe9ecff)).tube(&[Vec3::ZERO, Vec3::Y * 0.4], 0.02, COAL).tex(Tex::Lamp).ball(Vec3::Y * 0.42, 0.06, hex(0xff4a5a));
                dish.append(&cup, q);
                let d = kit.toy(dish, xyz(-0.75, top, 0.3));
                kit.commands.entity(d).insert(Sway { base: Quat::IDENTITY, axis: Vec3::Y, amp: 0.9, speed: 0.6, phase: 0.0 });
                kit.adopt(e, &[f, d]);
            }
            _ => {
                let mut g = Geo::new();
                for c in 0..5 {
                    let a = c as f32 * 1.4;
                    let lean = Quat::from_euler(EulerRot::XYZ, a.sin() * 0.45, 0.0, -a.cos() * 0.45);
                    let h = 0.45 + 0.5 * dice(c + k * 3);
                    g.tex(Tex::Lamp).append(
                        &{
                            let mut p = Geo::new();
                            p.lathe(Vec3::ZERO, &[(0.0, 0.0), (0.12, 0.05), (0.14, h * 0.7), (0.0, h)], 6, [hex(0x54e0d0), hex(0xb98aff)][k % 2]);
                            p
                        },
                        xyz(a.cos() * 0.25, top - 0.05, a.sin() * 0.25).with_rotation(lean),
                    );
                }
                let c = kit.toy(g, Transform::IDENTITY);
                kit.adopt(e, &[c]);
            }
        }
        kit.commands.entity(e).insert(Bob { base: at, amp: 0.13, speed: 0.7 + 0.13 * k as f32, phase: k as f32 * 1.7 });
        kids.push(e);
    }
    // Pedruscos a la deriva, por debajo y por los lados.
    let stone = kit.cached_kind("pedrusco", 0, || islet(1.0, 5));
    for k in 0..26 {
        let a = dice(k + 300) * TAU;
        let far = 10.5 + 15.0 * dice(k + 330);
        let at = Vec3::new(a.cos() * far, -4.5 - 9.0 * dice(k + 360), a.sin() * far * 0.8 - 4.0);
        let s = 0.18 + 0.75 * dice(k + 390).powi(2);
        let m = kit.mats.toy.clone();
        kids.push(kit.commands.spawn((Mesh3d(stone.clone()), MeshMaterial3d(m), Transform::from_translation(at).with_scale(Vec3::splat(s)), Spin(Vec3::new(dice(k), dice(k + 1), dice(k + 2)) * 0.6), NotShadowCaster)).id());
    }
    kids.push(lamp(kit, Vec3::new(-7.0, 4.0, 5.0), hex(0xff9ad8), 260_000.0, 26.0));
    kids.push(lamp(kit, Vec3::new(7.5, 3.0, -6.5), hex(0x6fd8ff), 320_000.0, 24.0));
    kids
}

/// Escafandra de cristal y mochila de aire, con el color de cada cual.
fn suit(kit: &mut Kit, avatar: Entity, i: usize) {
    let c = PLAYER_COLORS[i];
    let clear = kit.material("escafandra", c, |c| StandardMaterial {
        base_color: lighten(c, 0.6).with_alpha(0.27),
        alpha_mode: AlphaMode::Blend,
        perceptual_roughness: 0.72,
        reflectance: 0.3,
        ..default()
    });
    let bubble = kit.cached("escafandra", || {
        let mut g = Geo::new();
        g.ellipsoid(Vec3::ZERO, Vec3::new(0.47, 0.49, 0.47), Color::WHITE);
        g
    });
    let glass = kit.commands.spawn((Mesh3d(bubble), MeshMaterial3d(clear), xyz(0.0, 0.36, 0.0), NotShadowCaster)).id();
    let gear = kit.cached_kind("collarin", i, || {
        let mut g = Geo::new();
        g.tex(Tex::Metal).torus(Vec3::Y * -0.01, 0.2, 0.036, c);
        // Un reflejo pintado, para que se lea el cristal.
        let shine: Vec<Vec3> = (0..=10).map(|k| 2.35 + 0.06 * k as f32).map(|a| Vec3::new(a.cos() * 0.44, 0.36 + a.sin() * 0.45, 0.17)).collect();
        g.tex(Tex::Lamp).tube_tapered(&shine, |t| 0.016 * (PI * t).sin().max(0.15), Color::WHITE);
        g
    });
    let toy = kit.mats.toy.clone();
    let gear = kit.commands.spawn((Mesh3d(gear), MeshMaterial3d(toy.clone()), Transform::IDENTITY, NotShadowCaster)).id();
    let pack = kit.cached_kind("mochila-aire", i, || {
        let mut g = Geo::new();
        g.tex(Tex::Cloth).rounded_box(Vec3::ZERO, Vec3::new(0.17, 0.2, 0.09), 0.06, c);
        for s in [-1.0f32, 1.0] {
            g.tex(Tex::Metal).capsule(Vec3::new(s * 0.1, -0.12, -0.12), Vec3::new(s * 0.1, 0.14, -0.12), 0.065, 0.065, hex(0xe9ecff));
        }
        g.tex(Tex::Lamp).ball(Vec3::new(0.0, 0.26, -0.03), 0.03, hex(0xffe27a));
        g
    });
    let pack = kit.commands.spawn((Mesh3d(pack), MeshMaterial3d(toy), xyz(0.0, 0.27, -0.22))).id();
    attach(kit, avatar, glass, |p| p.joints[NECK_BONE]);
    attach(kit, avatar, gear, |p| p.joints[NECK_BONE]);
    attach(kit, avatar, pack, |p| p.joints[TORSO]);
}

// ---------------------------------------------------------------- Partida

/// Lo que se ve de cada losa, con su malla sana y la agrietada.
struct Tile {
    e: Entity,
    cracked: Handle<Mesh>,
    fall: f32,
}

#[derive(Resource)]
struct Sky {
    f: Field,
    minds: Vec<Mind>,
    tiles: Vec<Tile>,
    /// Meteorito y sombra de cada hueco.
    rocks: Vec<[Entity; 2]>,
    /// Silencio entre golpe y golpe, para que no atruene.
    quiet: f32,
    ended: Option<f32>,
}

fn setup(mut kit: Kit, session: Res<Session>, mut rig: ResMut<CameraRig>) {
    let root = scene_root(&mut kit);
    let n = session.len();
    let mut kids = scenery(&mut kit);
    let f = Field::new(n);
    let toy = kit.mats.toy.clone();
    let tiles = (0..f.sites.len())
        .map(|k| {
            let whole = kit.cached_kind("losa", k, || slab(&f.sites, k, false));
            let cracked = kit.cached_kind("losa-rota", k, || slab(&f.sites, k, true));
            let e = kit.commands.spawn((Mesh3d(whole), MeshMaterial3d(toy.clone()), xyz(f.sites[k].x, 0.0, f.sites[k].y))).id();
            kids.push(e);
            Tile { e, cracked, fall: 0.0 }
        })
        .collect();
    let (ball, dark, m) = (kit.cached("meteorito", meteor), kit.cached("sombra-meteorito", shade), shade_material(&mut kit));
    let rocks = (0..ROCKS)
        .map(|_| {
            let tilt = Quat::from_rotation_arc(Vec3::Y, FROM.normalize());
            let a = kit.commands.spawn((Mesh3d(ball.clone()), MeshMaterial3d(toy.clone()), Transform::from_scale(HIDDEN).with_rotation(tilt), NotShadowCaster)).id();
            let b = kit.commands.spawn((Mesh3d(dark.clone()), MeshMaterial3d(m.clone()), Transform::from_scale(HIDDEN), NotShadowCaster)).id();
            kids.extend([a, b]);
            [a, b]
        })
        .collect();
    for (i, m) in f.all.iter().enumerate() {
        let e = player(&mut kit, &session, i, put(m.at.x, 0.0, m.at.y, m.face, BODY), Anim::Idle);
        suit(&mut kit, e, i);
        name_over(&mut kit, e, i, &session, 2.3);
        kids.push(e);
    }
    kit.adopt(root, &kids);
    kit.commands.insert_resource(Sky { f, minds: vec![Mind::default(); n], tiles, rocks, quiet: 0.0, ended: None });
    rig.cut_to(Vec3::new(0.0, 8.6, 11.6), Vec3::new(0.0, -0.1, -0.35), 0.66);
}

/// Sitio en órbita de quien ya ha caído: a los lados, donde no estorba.
fn orbit(i: usize, t: f32) -> Vec3 {
    let side = if i.is_multiple_of(2) { -1.0 } else { 1.0 };
    let k = (i / 2) as f32;
    Vec3::new(side * (8.7 - 0.35 * k), 0.4 + 0.25 * (t * 0.9 + i as f32).sin(), 1.6 - k * 1.9)
}

fn play(mut kit: Kit, mut table: Table, mut s: ResMut<Sky>, mut actors: Query<(&Actor, &mut Transform, &mut AvatarAnim)>, mut tf: Query<&mut Transform, Without<Actor>>) {
    let s = &mut *s;
    let (n, t, dt, level) = (table.n(), table.t(), table.dt(), table.level());
    s.quiet -= dt;
    let mut jumps = vec![false; n];
    table.pressed().into_iter().for_each(|i| jumps[i] = true);
    let mut sticks = vec![Vec2::ZERO; n];
    if s.ended.is_none() {
        for i in 0..n {
            if table.bot(i) {
                (sticks[i], jumps[i]) = think(&s.f, i, &mut s.minds[i], level, dt);
            } else {
                sticks[i] = table.stick(i);
            }
        }
        for _ in 0..2 {
            let events = s.f.step(&sticks, &jumps, dt / 2.0);
            jumps.fill(false);
            for e in events {
                show(&mut kit, &mut table, s, e);
            }
        }
    }
    // Losas: las tocadas tiemblan y las perdidas se hunden dando vueltas.
    for (k, tile) in s.tiles.iter_mut().enumerate() {
        let Ok(mut at) = tf.get_mut(tile.e) else { continue };
        let home = Vec3::new(s.f.sites[k].x, 0.0, s.f.sites[k].y);
        match s.f.slabs[k] {
            Slab::Shaking(_) => {
                at.translation = home + Vec3::new((t * 61.0 + k as f32).sin() * 0.035, -0.05, (t * 53.0).cos() * 0.035);
                at.rotation = Quat::from_rotation_z((t * 47.0).sin() * 0.03);
            }
            Slab::Gone if tile.fall < 3.2 => {
                tile.fall += dt;
                let f = tile.fall;
                let tip = Vec3::new(dice(k) - 0.5, 0.15, dice(k + 1) - 0.5) * 2.4;
                at.translation = home - Vec3::Y * (0.4 * f + 1.7 * f * f);
                at.rotation = Quat::from_scaled_axis(tip * f);
                at.scale = Vec3::splat((1.0 - (f - 1.8) / 1.4).clamp(1e-3, 1.0));
            }
            _ => {}
        }
    }
    for (rock, [ball, dark]) in s.f.rocks.iter().zip(&s.rocks) {
        let (mut fly, mut spot) = (Transform::from_scale(HIDDEN), Transform::from_scale(HIDDEN));
        if let Some(r) = rock {
            let at = Vec3::new(r.at.x, 0.0, r.at.y);
            let near = 1.0 - r.left / r.total;
            fly.translation = at + FROM * (r.left * 15.0) + Vec3::Y * r.r * 0.3;
            fly.scale = Vec3::splat(r.r * 0.52) * Vec3::new(1.0, 1.0 + 0.08 * (t * 40.0).sin(), 1.0);
            let pulse = 1.0 + 0.05 * (t * (10.0 + 16.0 * near)).sin();
            spot.translation = at + Vec3::Y * 0.02;
            spot.scale = Vec3::splat((r.r + 0.35) * (0.35 + 0.65 * (near * 1.6).min(1.0)) * pulse);
            spot.rotation = Quat::from_rotation_y(near * 2.0);
        }
        if let Ok(mut at) = tf.get_mut(*ball) {
            (at.translation, at.scale) = (fly.translation, fly.scale);
        }
        if let Ok(mut at) = tf.get_mut(*dark) {
            *at = spot;
        }
    }
    for (a, mut at, mut anim) in &mut actors {
        let (m, l) = (&s.f.all[a.0], &s.f.leaps[a.0]);
        if let Some(lost) = l.lost {
            // Se pierde dando vueltas… y al rato sale flotando por un lado.
            let gone = t - lost;
            if gone < 1.3 {
                at.translation += Vec3::new(m.vel.x * 0.4, -2.0 - 5.0 * gone, m.vel.y * 0.4) * dt;
                at.rotation *= Quat::from_scaled_axis(Vec3::new(1.4, 0.6, 0.8) * dt * 2.4);
                anim.play(Anim::Tumble);
            } else {
                let home = orbit(a.0, t);
                let k = ((gone - 1.3) / 1.6).min(1.0);
                at.translation = home - Vec3::Y * 6.0 * (1.0 - k).powi(2);
                at.rotation = Quat::from_rotation_y(-home.x.signum() * 0.5) * Quat::from_rotation_z(0.22 * (t * 0.7 + a.0 as f32).sin());
                anim.play(if s.ended.is_some() { Anim::Cheer } else { Anim::Wave });
            }
            continue;
        }
        m.pose(&mut at, &mut anim, l.y);
        if s.ended.is_some() {
            anim.play(Anim::Party);
        } else if m.stun > 0.05 {
            anim.play(Anim::Tumble);
        } else if l.air {
            anim.play(Anim::Jump);
        }
    }
    let alive = s.f.alive();
    table.clock(match s.ended {
        Some(_) => "¡Se acabó la tormenta!".into(),
        None if t < 3.0 => "¡Ojo a las sombras!".into(),
        None if t > 10.0 && t < 12.5 => "¡Ahora vienen los gordos!".into(),
        None => format!("{}", (LIMIT - t).max(0.0).ceil() as u32),
    });
    for i in 0..n {
        let l = s.f.leaps[i];
        table.score(i, l.lost.map_or("En pie".into(), |t| format!("{} s", decimal(t, 1))));
        let on = l.lost.is_none() && s.ended.is_none();
        let text = if on {
            "Huye de las sombras y salta los agujeros"
        } else if l.lost.is_some() {
            "Estás en órbita. ¡Saluda a la Tierra!"
        } else {
            "¡El asteroide es tuyo!"
        };
        table.pad(i, text, on, Pad::Steer { action: Some("¡SALTA!".into()), ready: l.ready(), hold: false, flat: false, gauge: None });
    }
    if s.ended.is_none() && (alive == 0 || alive == 1 && n > 1 || t > LIMIT) {
        s.ended = Some(t);
        for i in (0..n).filter(|i| s.f.leaps[*i].lost.is_none()) {
            hooray(&mut kit, Vec3::new(s.f.all[i].at.x, 1.8, s.f.all[i].at.y));
            kit.commands.write_message(Buzz(i, Haptic::Good));
        }
    }
    if s.ended.is_some_and(|e| t > e + 2.2) {
        let end = s.ended.unwrap_or(t);
        let lost: Vec<Option<f32>> = s.f.leaps.iter().map(|l| l.lost).collect();
        (0..n).for_each(|i| table.record(i, lost[i].unwrap_or(end)));
        table.run.finish(last_standing(&lost));
    }
}

/// Lo que se ve, se oye y se nota de cada cosa que pasa.
fn show(kit: &mut Kit, table: &mut Table, s: &mut Sky, e: Event) {
    let foot = |i: usize| Vec3::new(s.f.all[i].at.x, 0.05, s.f.all[i].at.y);
    match e {
        Event::Hit { at, r } => {
            let p = Vec3::new(at.x, 0.2, at.y);
            burst(kit, p, hex(0xffd23f), 10, 0.16 * r, 4.4 * r);
            burst(kit, p, hex(0xff6a1f), 10, 0.2 * r, 3.2 * r);
            burst(kit, p, hex(0xb7abdc), 12, 0.24 * r, 2.4 * r);
            table.rig.shake = table.rig.shake.max(0.07 * r);
            if s.quiet <= 0.0 {
                s.quiet = 0.22;
                sfx(&mut kit.commands, if r > 1.2 { Sfx::Quake } else { Sfx::Crumble });
            }
        }
        Event::Cracked(k) => {
            kit.commands.entity(s.tiles[k].e).insert(Mesh3d(s.tiles[k].cracked.clone()));
        }
        Event::Sunk(k) => burst(kit, Vec3::new(s.f.sites[k].x, -0.2, s.f.sites[k].y), hex(0x9d93c9), 5, 0.14, 1.2),
        Event::Jumped(i) => {
            burst(kit, foot(i), hex(0xd9d0f5), 6, 0.1, 1.3);
            sfx(&mut kit.commands, Sfx::Hop);
        }
        Event::Landed(i) => burst(kit, foot(i), hex(0xd9d0f5), 5, 0.12, 1.1),
        Event::Knocked(i) => {
            jolt(kit, i);
            sfx(&mut kit.commands, Sfx::Bonk);
        }
        Event::Lost(i) => {
            pop_text(kit, foot(i) + Vec3::Y * 1.2, "¡Al espacio!", 32.0, accent(i), 1.4);
            kit.commands.write_message(Buzz(i, Haptic::Bad));
            sfx(&mut kit.commands, Sfx::Whoosh);
            sfx(&mut kit.commands, Sfx::Bad);
        }
    }
}

pub fn miniature(kit: &mut Kit, kids: &mut Vec<Entity>) -> (Vec3, Vec3, f32, Color) {
    kids.extend(scenery(kit));
    let f = Field::new(4);
    let toy = kit.mats.toy.clone();
    for (k, p) in f.sites.iter().enumerate() {
        let far = p.distance(Vec2::new(1.9, 0.9));
        if far < 0.95 {
            continue;
        }
        let m = kit.cached_kind(if far < 2.3 { "losa-rota" } else { "losa" }, k, || slab(&f.sites, k, far < 2.3));
        kids.push(kit.commands.spawn((Mesh3d(m), MeshMaterial3d(toy.clone()), xyz(p.x, 0.0, p.y))).id());
    }
    let tilt = Quat::from_rotation_arc(Vec3::Y, FROM.normalize());
    let (ball, dark, m) = (kit.cached("meteorito", meteor), kit.cached("sombra-meteorito", shade), shade_material(kit));
    for (at, r) in [(Vec3::new(2.3, 1.55, 0.1), 0.62), (Vec3::new(-3.6, 2.7, -3.4), 0.36), (Vec3::new(5.4, 2.6, -5.0), 0.34)] {
        kids.push(kit.commands.spawn((Mesh3d(ball.clone()), MeshMaterial3d(toy.clone()), Transform::from_translation(at).with_rotation(tilt).with_scale(Vec3::splat(r)))).id());
    }
    kids.push(kit.commands.spawn((Mesh3d(dark), MeshMaterial3d(m), xyz(-1.9, 0.03, -1.3).with_scale(Vec3::splat(1.2)))).id());
    for (i, (x, y, z, yaw)) in [(-0.5, 0.75, 1.9, 0.5f32), (-2.3, 0.0, 1.0, 0.2), (0.4, 0.0, -1.3, 0.4)].into_iter().enumerate() {
        let e = kit.avatar_playing(&dressed(i, [0, 5, 3][i]), put(x, y, z, yaw, 0.95), [Anim::Jump, Anim::Fright, Anim::LookUp][i], 0.3 + i as f32 * 0.4);
        suit(kit, e, i);
        kids.push(e);
    }
    (Vec3::new(-0.4, 3.9, 8.2), Vec3::new(0.3, 0.75, 0.0), 0.62, hex(0x1c1a66))
}

pub fn plugin(app: &mut App) {
    install(app, MinigameId::MeteorDodge, setup, play);
}

#[cfg(test)]
mod tests {
    use super::*;

    const LEVELS: [Difficulty; 3] = [Difficulty::Easy, Difficulty::Medium, Difficulty::Hard];

    #[test]
    fn slabs_cover_the_asteroid_without_overlapping() {
        let s = sites();
        let area = |p: &[Vec2]| (0..p.len()).map(|i| p[i].perp_dot(p[(i + 1) % p.len()])).sum::<f32>().abs() / 2.0;
        let each: Vec<f32> = (0..s.len()).map(|k| area(&outline(&s, k))).collect();
        let total: f32 = each.iter().sum();
        assert!((total - PI * HALF.x * HALF.y).abs() < 2.0, "{total}");
        assert!((40..75).contains(&s.len()) && each.iter().all(|a| *a > 0.5), "{each:?}");
        for k in 0..s.len() {
            assert!(slab(&s, k, true).vertex_count() < 900);
            assert_eq!(Field::new(2).under(s[k]), Some(k));
        }
    }

    #[test]
    fn a_meteor_sinks_its_slab_and_cracks_the_ones_around() {
        let mut f = Field::new(2);
        let hit = f.under(Vec2::ZERO).unwrap();
        let rock = Rock { at: f.sites[hit], r: 1.0, left: 0.0, total: 1.0 };
        f.impact(rock, &mut vec![]);
        assert!(matches!(f.slabs[hit], Slab::Shaking(_)));
        let cracked = f.slabs.iter().filter(|s| **s == Slab::Cracked).count();
        assert!((3..=9).contains(&cracked), "{cracked}");
        f.next = 99.0;
        for _ in 0..60 {
            f.step(&[Vec2::ZERO; 2], &[false; 2], 0.02);
        }
        assert_eq!(f.under(rock.at), None);
        // El segundo golpe se lleva también las agrietadas.
        f.impact(rock, &mut vec![]);
        assert!(f.slabs.iter().filter(|s| **s != Slab::Whole).count() > cracked && f.slabs.iter().any(|s| matches!(s, Slab::Shaking(_))));
    }

    #[test]
    fn jumps_float_and_the_void_swallows() {
        let mut f = Field::new(1);
        f.next = 99.0;
        let mut air = 0.0;
        f.step(&[Vec2::X], &[true], 0.01);
        while f.leaps[0].air && air < 9.0 {
            f.step(&[Vec2::X], &[false], 0.01);
            air += 0.01;
        }
        assert!((1.1..1.6).contains(&air) && f.all[0].at.x > 2.6, "{air} {:?}", f.all[0].at);
        // Sin suelo, abajo; y con la palanca siempre a la derecha, también.
        for _ in 0..400 {
            f.step(&[Vec2::X], &[false], 0.01);
        }
        assert!(f.leaps[0].lost.is_some() && f.alive() == 0);
    }

    #[test]
    fn the_storm_thins_the_crowd_and_rewards_sharp_eyes() {
        let mut mean = vec![];
        for n in [1, 2, 4, 8] {
            for level in LEVELS {
                let (mut sum, mut first) = (0.0, 0.0);
                const GAMES: usize = 40;
                for _ in 0..GAMES {
                    let mut f = Field::new(n);
                    let mut minds = vec![Mind::default(); n];
                    while f.t < LIMIT && f.alive() > usize::from(n > 1) {
                        let (mut sticks, mut jumps) = (vec![], vec![]);
                        for (i, m) in minds.iter_mut().enumerate() {
                            let (a, b) = think(&f, i, m, level, 0.03);
                            sticks.push(a);
                            jumps.push(b);
                        }
                        f.step(&sticks, &jumps, 0.03);
                    }
                    sum += f.t;
                    first += f.leaps.iter().filter_map(|l| l.lost).fold(LIMIT, f32::min);
                }
                println!("n={n} {level:?}: dura {:.1} s, primera caída {:.1}", sum / GAMES as f32, first / GAMES as f32);
                mean.push(sum / GAMES as f32);
            }
        }
        assert!(mean.iter().all(|m| (11.0..=LIMIT + 0.1).contains(m)), "{mean:?}");
        assert!(mean[2] > mean[0] && mean[8] > mean[6], "{mean:?}");
    }
}
