//! Pinta el Suelo: una plaza recién fregada, un rodillo por cabeza y treinta segundos.
//! Todos contra todos: cada color puntúa solo para su dueño y robar baldosas vale el doble,
//! porque lo que ganas tú lo pierde otro.

use std::f32::consts::{PI, TAU};

use bevy::light::NotShadowCaster;
use bevy::transform::TransformSystems;

use super::decor::*;
use super::shared::*;
use super::table::*;
use super::*;
use crate::avatar::anim::{AvatarParts, animate_avatars};
use crate::avatar::rig::{ARM, ELBOW, HALF_ARM, HALF_ELBOW};
use crate::avatar::{Anim, AvatarAnim};
use crate::booth::dressed;
use crate::network::{Haptic, Pad};
use crate::props;
use crate::surface::Surface;
use crate::textures::Tex;

const COLS: usize = 16;
const ROWS: usize = 10;
/// Lado de una baldosa.
const SIDE: f32 = 0.9;
const HALF: Vec2 = Vec2::new(COLS as f32 * SIDE / 2.0, ROWS as f32 * SIDE / 2.0);
const SECONDS: f32 = 30.0;
const SPEED: f32 = 4.4;
/// Ancho del rodillo al correr, en pleno acelerón y al chocar.
const BRUSH: f32 = 0.52;
const WIDE: f32 = 0.85;
const SPLAT: f32 = 1.2;
const DASH: f32 = 0.3;
const DASH_SPEED: f32 = 10.0;
const REST: f32 = 2.2;
/// Mancha que deja un cubo.
const BUCKET: f32 = 2.1;
const BODY: f32 = 0.84;

// ---------------------------------------------------------------- Reglas

/// El suelo: de quién es cada baldosa.
#[derive(Clone, Debug)]
struct Floor(Vec<Option<u8>>);

fn center(k: usize) -> Vec2 {
    Vec2::new((k % COLS) as f32 + 0.5, (k / COLS) as f32 + 0.5) * SIDE - HALF
}

impl Floor {
    fn new() -> Self {
        Self(vec![None; COLS * ROWS])
    }

    /// Pinta un redondel y devuelve las baldosas que han cambiado de dueño.
    fn paint(&mut self, at: Vec2, r: f32, who: usize) -> Vec<usize> {
        let hit: Vec<usize> = (0..self.0.len()).filter(|k| self.0[*k] != Some(who as u8) && center(*k).distance(at) < r).collect();
        hit.iter().for_each(|k| self.0[*k] = Some(who as u8));
        hit
    }

    /// Baldosas de cada jugador. Cada color cuenta solo para su dueño: aquí no hay equipos.
    fn share(&self, n: usize) -> Vec<usize> {
        let mut all = vec![0; n];
        self.0.iter().flatten().for_each(|w| all[*w as usize] += 1);
        all
    }
}

/// Tanto por ciento del suelo entero.
fn percent(tiles: usize) -> f32 {
    tiles as f32 * 100.0 / (COLS * ROWS) as f32
}

/// Más suelo, mejor puesto; a igual número de baldosas, mismo puesto.
fn outcomes(tiles: &[usize]) -> Vec<Outcome> {
    let less: Vec<i32> = tiles.iter().map(|t| -(*t as i32)).collect();
    places(&less).into_iter().zip(tiles).map(|(place, t)| Outcome { place, detail: format!("{:.0} % del suelo", percent(*t)) }).collect()
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Event {
    /// Baldosa que cambia de color.
    Tile(usize),
    Dashed(usize),
    Bumped(usize, usize),
    /// Alguien ha pisado el cubo.
    Bucket(usize, Vec2),
    /// Va a caer otro.
    Refill(Vec2),
}

struct Game {
    floor: Floor,
    all: Vec<Mover>,
    /// Lo que queda de acelerón, y hacia dónde.
    dash: Vec<(f32, Vec2)>,
    /// Cubo de pintura en el suelo, con lo que le falta para aterrizar.
    bucket: Option<(Vec2, f32)>,
    next: f32,
}

impl Game {
    fn new(n: usize) -> Self {
        let all = ring(n, 1.0).into_iter().map(|p| Mover { face: p.x.atan2(p.y), ..Mover::new(p * Vec2::new(4.6, 2.9)) }).collect();
        Self { floor: Floor::new(), all, dash: vec![(0.0, Vec2::ZERO); n], bucket: None, next: 4.0 }
    }

    fn step(&mut self, sticks: &[Vec2], go: &[bool], dt: f32) -> Vec<Event> {
        let mut events = vec![];
        for i in 0..self.all.len() {
            let m = &mut self.all[i];
            if go[i] && m.wait <= 0.0 && m.stun <= 0.0 {
                let to = sticks[i].normalize_or(Vec2::new(m.face.sin(), m.face.cos()));
                self.dash[i] = (DASH, to);
                m.wait = REST;
                m.face = to.x.atan2(to.y);
                events.push(Event::Dashed(i));
            }
            m.drive(sticks[i], SPEED, 9.0, dt);
            let (left, to) = &mut self.dash[i];
            if *left > 0.0 && m.stun <= 0.0 {
                *left -= dt;
                m.at += *to * (DASH_SPEED - m.vel.dot(*to)) * dt;
                m.vel = *to * SPEED;
            }
            m.at = m.at.clamp(Vec2::splat(0.3) - HALF, HALF - Vec2::splat(0.3));
        }
        // Un acelerón contra alguien lo manda a paseo y deja una buena mancha.
        for i in 0..self.all.len() {
            for j in 0..self.all.len() {
                let d = self.all[j].at - self.all[i].at;
                if i == j || self.dash[i].0 <= 0.0 || self.all[j].stun > 0.0 || d.length() > 0.85 || d.dot(self.dash[i].1) < 0.0 {
                    continue;
                }
                self.all[j].vel = (self.dash[i].1 + d.normalize_or(Vec2::X) * 0.5).normalize() * 7.0;
                self.all[j].stun = 0.6;
                self.dash[j].0 = 0.0;
                let at = self.all[j].at;
                events.extend(self.floor.paint(at, SPLAT, i).into_iter().map(Event::Tile));
                events.push(Event::Bumped(i, j));
            }
        }
        jostle(&mut self.all, 0.32);
        for i in 0..self.all.len() {
            let m = &self.all[i];
            // A quien va por los aires se le ha caído el rodillo.
            if m.stun > 0.0 || m.vel.length() < 0.4 && self.floor.0.contains(&Some(i as u8)) {
                continue;
            }
            let r = if self.dash[i].0 > 0.0 { WIDE } else { BRUSH };
            let at = m.at + Vec2::new(m.face.sin(), m.face.cos()) * 0.3;
            events.extend(self.floor.paint(at, r, i).into_iter().map(Event::Tile));
        }
        self.next -= dt;
        if let Some((at, fall)) = &mut self.bucket {
            *fall -= dt;
            let at = *at;
            if *fall <= 0.0 && let Some(i) = (0..self.all.len()).find(|i| self.all[*i].at.distance(at) < 0.75 && self.all[*i].stun <= 0.0) {
                events.extend(self.floor.paint(at, BUCKET, i).into_iter().map(Event::Tile));
                events.push(Event::Bucket(i, at));
                self.bucket = None;
                self.next = 3.5;
            }
        } else if self.next <= 0.0 {
            let at = Vec2::new(rand::random_range(-0.8..0.8), rand::random_range(-0.75..0.75)) * HALF;
            self.bucket = Some((at, 0.9));
            events.push(Event::Refill(at));
        }
        events
    }
}

/// Lo que se le ha ocurrido a una CPU.
#[derive(Clone, Copy, Debug, Default)]
struct Mind {
    goal: Vec2,
    wait: f32,
}

/// Va a donde haya más suelo ajeno a mano; las listas le quitan el suelo a quien va ganando.
fn think(g: &Game, i: usize, mind: &mut Mind, level: Difficulty, dt: f32) -> (Vec2, bool) {
    let me = &g.all[i];
    mind.wait -= dt;
    if mind.wait <= 0.0 || me.at.distance(mind.goal) < 0.35 {
        mind.wait = by_level(level, [1.3, 0.8, 0.5]) * (0.7 + 0.6 * rand::random::<f32>());
        let share = g.floor.share(g.all.len());
        let top = (0..share.len()).filter(|j| *j != i).max_by_key(|j| share[*j]);
        let bonus = by_level(level, [0.0, 0.15, 0.35]);
        let gain = |k: usize| match g.floor.0[k] {
            Some(w) if w as usize == i => 0.0,
            Some(w) if Some(w as usize) == top => 1.0 + bonus,
            _ => 1.0,
        };
        let noise = by_level(level, [1.8, 0.9, 0.4]);
        let ahead = Vec2::new(me.face.sin(), me.face.cos());
        let worth = |k: usize| {
            let (c, r) = ((k % COLS) as i32, (k / COLS) as i32);
            let around: f32 = [(0, 0), (1, 0), (-1, 0), (0, 1), (0, -1)]
                .iter()
                .map(|(x, y)| (c + x, r + y))
                .filter(|(x, y)| (0..COLS as i32).contains(x) && (0..ROWS as i32).contains(y))
                .map(|(x, y)| gain((y * COLS as i32 + x) as usize))
                .sum();
            let d = center(k) - me.at;
            let crowd = g.all.iter().enumerate().filter(|(j, m)| *j != i && m.at.distance(center(k)) < 1.6).count() as f32;
            around - d.length() * 0.55 + 0.5 * d.normalize_or_zero().dot(ahead) - crowd * 0.6 + gauss(0.0, noise)
        };
        let best = (0..COLS * ROWS).map(|k| (worth(k), k)).max_by(|a, b| a.0.total_cmp(&b.0)).map_or(0, |b| b.1);
        mind.goal = center(best);
        if let Some((at, _)) = g.bucket
            && at.distance(me.at) < by_level(level, [2.5, 4.0, 6.0])
        {
            mind.goal = at;
        }
    }
    let to = (mind.goal - me.at).normalize_or_zero();
    // Acelera si por delante hay un buen tramo que no es suyo.
    let fresh = (1..=4)
        .filter(|s| {
            let p = me.at + to * *s as f32 * 0.7;
            let k = ((p + HALF) / SIDE).floor();
            k.cmpge(Vec2::ZERO).all() && k.x < COLS as f32 && k.y < ROWS as f32 && g.floor.0[k.y as usize * COLS + k.x as usize] != Some(i as u8)
        })
        .count();
    let keen = by_level(level, [0.2, 1.2, 4.0]);
    (to * by_level(level, [0.68, 0.86, 1.0]), fresh >= 3 && me.wait <= 0.0 && rand::random::<f32>() < keen * dt)
}

// ---------------------------------------------------------------- Piezas

/// Baldosa de color blanco: el tono se lo pone el material.
fn tile() -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Plain).rounded_box(Vec3::Y * -0.09, Vec3::new(SIDE * 0.482, 0.09, SIDE * 0.482), 0.045, Color::WHITE);
    g
}

/// Rodillo ancho con su manillar; el tambor va aparte para que ruede.
fn handle(c: Color) -> Geo {
    let mut g = Geo::new();
    let steel = hex(0xdfe6ee);
    g.tex(Tex::Metal);
    for s in [-1.0f32, 1.0] {
        g.tube(&[Vec3::new(s * 0.24, 0.86, 0.5), Vec3::new(s * 0.27, 0.62, 0.7), Vec3::new(s * 0.52, 0.42, 0.98), Vec3::new(s * 0.52, 0.2, 1.05)], 0.028, steel);
        g.tex(Tex::Plain).capsule(Vec3::new(s * 0.1, 0.87, 0.5), Vec3::new(s * 0.3, 0.87, 0.5), 0.042, 0.042, COAL);
        g.tex(Tex::Metal);
    }
    g.capsule(Vec3::new(-0.24, 0.87, 0.5), Vec3::new(0.24, 0.87, 0.5), 0.028, 0.028, steel);
    // Depósito de pintura sobre el rodillo.
    g.tex(Tex::Plain).rounded_box(Vec3::new(0.0, 0.5, 0.93), Vec3::new(0.34, 0.12, 0.14), 0.07, c);
    g.tex(Tex::Metal).capsule(Vec3::new(-0.52, 0.42, 0.98), Vec3::new(0.52, 0.42, 0.98), 0.03, 0.03, steel);
    g.tex(Tex::Plain).ellipsoid_res(Vec3::new(0.12, 0.62, 0.93), Vec3::new(0.09, 0.05, 0.09), lighten(c, 0.3), 12, 6);
    g
}

/// Tambor tumbado a lo largo de X, con franjas para que se note que gira.
fn drum(c: Color) -> Geo {
    let mut g = Geo::new();
    let q = Transform::from_rotation(Quat::from_rotation_z(PI / 2.0));
    let mut d = Geo::new();
    d.tex(Tex::Cloth).cylinder(Vec3::Y * -0.48, 0.19, 0.96, 0.05, c);
    for k in 0..5 {
        let a = k as f32 / 5.0 * TAU;
        d.capsule(Vec3::new(a.cos() * 0.18, -0.42, a.sin() * 0.18), Vec3::new(a.cos() * 0.18, 0.42, a.sin() * 0.18), 0.03, 0.03, lighten(c, 0.35));
    }
    g.append(&d, q);
    g
}

/// Bote de pintura de radio 1 y 1,7 de alto, lleno y chorreando.
fn paint_can(c: Color, seed: usize) -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Metal).lathe(Vec3::ZERO, &[(0.0, 0.0), (0.98, 0.0), (1.0, 0.06), (1.0, 1.62), (1.07, 1.66), (1.07, 1.74), (0.94, 1.74), (0.93, 1.58)], 36, hex(0xe8edf2));
    g.tex(Tex::Plain).lathe(Vec3::ZERO, &[(1.012, 0.35), (1.012, 1.25)], 36, c);
    g.disc_z(Vec3::new(0.0, 0.8, 1.02), 0.34, Color::WHITE);
    g.ellipsoid_res(Vec3::new(0.0, 0.74, 1.02), Vec3::new(0.17, 0.17, 0.02), c, 14, 8);
    g.cone(Vec3::new(0.0, 0.84, 1.02), 0.13, 0.22, c);
    g.ellipsoid(Vec3::Y * 1.6, Vec3::new(0.94, 0.12, 0.94), c);
    for k in 0..7 {
        let a = (k as f32 + dice(seed + k)) / 7.0 * TAU;
        let (x, z, l) = (a.cos() * 1.05, a.sin() * 1.05, 0.25 + 0.75 * dice(seed + k + 9));
        g.capsule(Vec3::new(x, 1.72, z), Vec3::new(x, 1.72 - l, z), 0.1, 0.12, c);
        g.ball(Vec3::new(x * 0.98, 1.73, z * 0.98), 0.13, c);
    }
    let arc: Vec<Vec3> = (0..=14).map(|k| k as f32 / 14.0 * PI).map(|a| Vec3::new(a.cos() * 1.06, 1.45 + a.sin() * 0.28, a.sin() * 1.15)).collect();
    g.tex(Tex::Metal).tube(&arc, 0.035, hex(0x9aa6b2));
    g
}

/// Cubo que regala una mancha enorme: a franjas, para que nadie lo tome por suyo.
fn bucket() -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Plain);
    for k in 0..8 {
        let (a, b) = (k as f32 / 8.0 * TAU, (k + 1) as f32 / 8.0 * TAU);
        for s in 0..3 {
            let (p, q) = (a + (b - a) * s as f32 / 3.0, a + (b - a) * (s + 1) as f32 / 3.0);
            let v = |t: f32, r: f32, y: f32| Vec3::new(t.cos() * r, y, t.sin() * r);
            let quad = [v(q, 0.28, 0.0), v(p, 0.28, 0.0), v(p, 0.4, 0.62), v(q, 0.4, 0.62)];
            g.fan(quad.iter().sum::<Vec3>() / 4.0, &quad, |n| Vec3::new(n.x, -0.1, n.z), PLAYER_COLORS[k]);
        }
    }
    g.torus(Vec3::Y * 0.62, 0.4, 0.045, Color::WHITE).ellipsoid(Vec3::Y * 0.6, Vec3::new(0.38, 0.1, 0.38), hex(0xfff3a8));
    let arc: Vec<Vec3> = (0..=12).map(|k| k as f32 / 12.0 * PI).map(|a| Vec3::new(a.cos() * 0.42, 0.6 + a.sin() * 0.42, 0.0)).collect();
    g.tex(Tex::Metal).tube(&arc, 0.03, hex(0xdfe6ee));
    g
}

fn crown() -> Geo {
    let mut g = Geo::new();
    let gold = hex(0xffc93a);
    g.tex(Tex::Metal).lathe(Vec3::ZERO, &[(0.26, 0.0), (0.29, 0.0), (0.32, 0.17), (0.29, 0.17), (0.26, 0.0)], 24, gold);
    for k in 0..6 {
        let a = k as f32 / 6.0 * TAU;
        let p = Vec3::new(a.cos() * 0.305, 0.13, a.sin() * 0.305);
        g.tex(Tex::Metal).cone(p, 0.09, 0.24, gold);
        g.tex(Tex::Lamp).ball(p + Vec3::Y * 0.25, 0.045, [hex(0xff5a6a), hex(0x5ad0ff)][k % 2]);
    }
    g
}

/// Tejadillo a rayas sobre un puesto lleno de botes.
fn stall(c: Color, seed: usize) -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Wood).block(Vec3::new(0.0, 0.5, 0.0), Vec3::new(1.4, 0.5, 0.45), OAK);
    for x in [-1.3f32, 1.3] {
        g.block(Vec3::new(x, 1.3, -0.4), Vec3::new(0.06, 1.3, 0.06), WALNUT);
        g.block(Vec3::new(x, 1.15, 0.4), Vec3::new(0.06, 1.15, 0.06), WALNUT);
    }
    let tilt = Quat::from_rotation_x(0.32);
    for k in 0..8 {
        let x = -1.4 + 0.4 * (k as f32) - 0.0;
        let tone = if k % 2 == 0 { c } else { Color::WHITE };
        g.tex(Tex::Cloth).block_q(Vec3::new(x, 2.5, 0.05), tilt, Vec3::new(0.2, 0.03, 0.72), tone);
        g.ellipsoid_res(Vec3::new(x, 2.27, 0.73), Vec3::new(0.2, 0.17, 0.04), tone, 10, 6);
    }
    for k in 0..5 {
        g.append(&paint_can(PLAYER_COLORS[(seed + k * 3) % 8], seed + k), put(-1.05 + 0.52 * k as f32, 1.0, 0.05, 0.0, 0.2));
    }
    g
}

/// La plaza que rodea el suelo por pintar.
fn plaza(kit: &mut Kit) -> Vec<Entity> {
    let mut kids = vec![kit.scenery("plaza por pintar", 0, || {
        let mut g = Geo::new();
        ground(&mut g, Tex::Cobble, -0.26, 17.0, hex(0xe9d8bd));
        meadow(&mut g, Tex::Grass, -0.3, 16.0, 60.0, hex(0x8fcf5e));
        // Bordillo de piedra, con las esquinas de colores.
        let (w, d) = (HALF.x + 0.22, HALF.y + 0.22);
        for s in [-1.0f32, 1.0] {
            g.tex(Tex::Masonry).rounded_box(Vec3::new(0.0, -0.1, s * d), Vec3::new(w + 0.2, 0.17, 0.2), 0.06, hex(0xf6ead6));
            g.rounded_box(Vec3::new(s * w, -0.1, 0.0), Vec3::new(0.2, 0.17, d + 0.2), 0.06, hex(0xf6ead6));
            for z in [-1.0f32, 1.0] {
                g.tex(Tex::Concrete).rounded_box(Vec3::new(s * w, 0.02, z * d), Vec3::new(0.34, 0.26, 0.34), 0.09, hex(0xff8fb0));
                g.append(&props::bush(hex(0x5fae4a), s + z), put(s * w, 0.26, z * d, 0.0, 0.42));
            }
        }
        // Lechada bajo las baldosas.
        g.tex(Tex::Concrete).block(Vec3::Y * -0.24, Vec3::new(HALF.x, 0.08, HALF.y), hex(0xb9ab98));
        // Fachadas al fondo, en curva.
        for (k, (x, z, w, h)) in [(-13.2, -8.4, 3.4, 4.0), (-9.4, -10.0, 3.6, 5.0), (-5.6, -10.9, 3.3, 4.2), (5.6, -10.9, 3.3, 4.6), (9.4, -10.0, 3.6, 4.0), (13.2, -8.4, 3.4, 5.2)].into_iter().enumerate() {
            let c = [hex(0xffd2a0), hex(0xffb3b8), hex(0xbfe3ff), hex(0xd9c8ff), hex(0xc8efc4), hex(0xffe08f)][k];
            g.append(&house(w, h, c, k), put(x, -0.26, z, -x * 0.045, 1.0));
        }
        // Un arco de entrada con dos brochas cruzadas.
        for s in [-1.0f32, 1.0] {
            g.append(&column(3.6, 0.32, hex(0xfff3dc)), xyz(s * 2.6, -0.26, -10.4));
        }
        g.tex(Tex::Masonry).rounded_box(Vec3::new(0.0, 3.75, -10.4), Vec3::new(3.2, 0.34, 0.5), 0.1, hex(0xfff3dc));
        for s in [-1.0f32, 1.0] {
            let q = Quat::from_rotation_z(s * 0.8);
            let o = Vec3::new(0.0, 4.9, -10.0 + s * 0.06);
            g.tex(Tex::Wood).capsule(o + q * Vec3::Y * -1.1, o + q * Vec3::Y * 0.5, 0.08, 0.11, OAK);
            g.tex(Tex::Metal).block_q(o + q * Vec3::Y * 0.65, q, Vec3::new(0.24, 0.17, 0.09), hex(0xdfe6ee));
            g.tex(Tex::Hair).block_q(o + q * Vec3::Y * 1.0, q, Vec3::new(0.23, 0.24, 0.08), if s > 0.0 { hex(0x2f7bf0) } else { hex(0xf0434c) });
        }
        for (a, b) in [(Vec3::new(-9.0, 4.4, -8.6), Vec3::new(-2.6, 4.0, -10.0)), (Vec3::new(2.6, 4.0, -10.0), Vec3::new(9.0, 4.4, -8.6)), (Vec3::new(-12.0, 3.8, -5.5), Vec3::new(-9.0, 4.4, -8.6)), (Vec3::new(9.0, 4.4, -8.6), Vec3::new(12.0, 3.8, -5.5))] {
            bunting(&mut g, a, b, 0.7);
        }
        for (x, z) in [(-9.0, -8.6), (9.0, -8.6), (-12.0, -5.5), (12.0, -5.5)] {
            g.tex(Tex::Wood).capsule(Vec3::new(x, -0.26, z), Vec3::new(x, 4.5, z), 0.07, 0.06, OAK);
        }
        // Un bote enorme de cada color, en fila tras el bordillo.
        for (k, x) in row(8, 1.72).into_iter().enumerate() {
            g.append(&paint_can(PLAYER_COLORS[k], k * 13), put(x, -0.26, -6.05 - 0.25 * (k % 2) as f32, 0.2 * (dice(k) - 0.5), 0.62));
            // Goterones por el empedrado.
            for s in 0..3 {
                let o = Vec2::new(dice(k * 5 + s) - 0.5, dice(k * 5 + s + 2)) * Vec2::new(1.3, 0.7);
                g.tex(Tex::Plain).ellipsoid_res(Vec3::new(x + o.x, -0.255, -5.35 + o.y * 0.6), Vec3::new(0.1 + 0.14 * dice(k + s), 0.012, 0.09), PLAYER_COLORS[k], 12, 4);
            }
        }
        // Público, puestos, bancos y árboles a los lados.
        for s in [-1.0f32, 1.0] {
            let side = |x: f32, z: f32, yaw: f32, k: f32| put(s * x, -0.26, z, -s * yaw, k);
            g.append(&stand(5.4, 3, if s > 0.0 { 40 } else { 90 }), side(9.4, -1.2, 1.45, 0.9));
            g.append(&stall(if s > 0.0 { hex(0xf0434c) } else { hex(0x2f7bf0) }, if s > 0.0 { 1 } else { 4 }), side(9.7, 3.4, 1.0, 0.9));
            g.append(&lamp_post(), side(8.3, -7.0, 0.0, 0.95));
            g.append(&props::tree(hex(0x6fbf4a), s * 3.0), side(12.6, -3.6, 0.0, 1.25));
            g.append(&props::tree(hex(0x86c24a), s * 7.0), side(13.2, 1.8, 0.0, 1.4));
            g.append(&props::flowers(hex(0xff6fa5), s), side(8.2, 6.4, 0.0, 1.0));
            g.append(&props::flowers(hex(0xffc93a), s + 4.0), side(6.6, 6.1, 0.0, 0.9));
        }
        hills(&mut g, Tex::Grass, -1.5, -30.0, hex(0x86c868));
        g
    })];
    for (k, (x, y, z)) in [(-7.6, 5.6, -7.4), (7.4, 6.0, -7.2), (-11.4, 5.4, -4.0), (11.6, 5.6, -3.6)].into_iter().enumerate() {
        let at = Vec3::new(x, y, z);
        let e = kit.toy(balloon(PLAYER_COLORS[(k * 3 + 1) % 8]), Transform::from_translation(at));
        kit.commands.entity(e).insert((Bob { base: at, amp: 0.3, speed: 0.9 + 0.2 * k as f32, phase: k as f32 * 2.0 }, NotShadowCaster));
        kids.push(e);
    }
    for k in 0..3 {
        let e = kit.toy(gull(), xyz(-18.0 + 12.0 * k as f32, 7.4 + 0.5 * k as f32, -13.0 - 2.0 * k as f32).with_scale(Vec3::splat(0.9)));
        kit.commands.entity(e).insert(Cross { velocity: Vec3::X * (1.5 + 0.3 * k as f32), limit: 22.0 });
        kids.push(e);
    }
    kids
}

/// Los nueve materiales del suelo: el blanco y uno por jugador.
fn coats(kit: &mut Kit) -> Vec<Handle<Surface>> {
    let Some(base) = kit.surfaces.get(&kit.mats.toy).cloned() else { return vec![kit.mats.toy.clone(); 9] };
    std::iter::once(hex(0xfffaf0))
        .chain(PLAYER_COLORS)
        .map(|c| {
            let mut m = base.clone();
            m.base.base_color = c;
            kit.surfaces.add(m)
        })
        .collect()
}

/// Rodillo colgado del avatar; devuelve el tambor, que es lo que gira.
fn roller(kit: &mut Kit, avatar: Entity, i: usize) -> Entity {
    let toy = kit.mats.toy.clone();
    let (a, b) = (kit.cached_kind("rodillo", i, || handle(PLAYER_COLORS[i])), kit.cached_kind("tambor", i, || drum(PLAYER_COLORS[i])));
    let h = kit.commands.spawn((Mesh3d(a), MeshMaterial3d(toy.clone()), Transform::IDENTITY)).id();
    let d = kit.commands.spawn((Mesh3d(b), MeshMaterial3d(toy), xyz(0.0, 0.2, 1.05))).id();
    kit.adopt(avatar, &[h, d]);
    kit.commands.entity(avatar).insert(Pushing(true));
    d
}

/// Lleva las manos en el manillar, haga lo que haga con las piernas.
#[derive(Component)]
struct Pushing(bool);

/// Después de la animación de siempre, coloca los brazos.
fn grip(avatars: Query<(&AvatarParts, &Pushing)>, mut bones: Query<&mut Transform>) {
    for (p, _) in avatars.iter().filter(|a| a.1.0) {
        for (i, side) in [(0, 1.0f32), (1, -1.0)] {
            let arm = |k: f32| Quat::from_rotation_z(side * 0.02) * Quat::from_rotation_x(-1.02 * k);
            for (bone, q) in [(ARM, arm(1.0)), (HALF_ARM, arm(0.5)), (ELBOW, Quat::from_rotation_x(-0.42)), (HALF_ELBOW, Quat::from_rotation_x(-0.21))] {
                if let Ok(mut t) = bones.get_mut(p.joints[bone + i]) {
                    t.rotation = q;
                }
            }
        }
    }
}

// ---------------------------------------------------------------- Partida

/// Tramo de cada color en la barra de reparto.
#[derive(Component)]
struct Slice(usize);

#[derive(Resource)]
struct Square {
    g: Game,
    minds: Vec<Mind>,
    tiles: Vec<Entity>,
    /// Tiempo del brinco de cada baldosa; negativo, aún espera.
    hop: Vec<f32>,
    coats: Vec<Handle<Surface>>,
    drums: Vec<Entity>,
    bucket: Entity,
    ring: Entity,
    crown: Entity,
    /// Silencio entre salpicaduras de cada uno.
    quiet: Vec<f32>,
    tick: u32,
    ended: Option<f32>,
}

const HOP: f32 = 0.34;

fn setup(mut kit: Kit, session: Res<Session>, mut rig: ResMut<CameraRig>) {
    let root = scene_root(&mut kit);
    let n = session.len();
    let mut kids = plaza(&mut kit);
    let coats = coats(&mut kit);
    let mesh = kit.cached("baldosa", tile);
    let tiles: Vec<Entity> = (0..COLS * ROWS)
        .map(|k| kit.commands.spawn((Mesh3d(mesh.clone()), MeshMaterial3d(coats[0].clone()), xyz(center(k).x, 0.0, center(k).y), NotShadowCaster)).id())
        .collect();
    kids.extend(&tiles);
    let g = Game::new(n);
    let mut drums = vec![];
    for (i, m) in g.all.iter().enumerate() {
        let e = player(&mut kit, &session, i, put(m.at.x, 0.0, m.at.y, m.face, BODY), Anim::Idle);
        drums.push(roller(&mut kit, e, i));
        name_over(&mut kit, e, i, &session, 2.05);
        kids.push(e);
    }
    let bucket = kit.toy(bucket(), Transform::from_scale(HIDDEN));
    let ring = target_ring(&mut kit, hex(0xff9a2e));
    let crown = kit.toy(crown(), Transform::from_scale(HIDDEN));
    kids.extend([bucket, ring, crown]);
    kit.adopt(root, &kids);
    share_bar(&mut kit.commands, n);
    kit.commands.insert_resource(Square {
        g,
        minds: vec![Mind::default(); n],
        hop: vec![HOP; tiles.len()],
        tiles,
        coats,
        drums,
        bucket,
        ring,
        crown,
        quiet: vec![0.0; n],
        tick: 6,
        ended: None,
    });
    rig.cut_to(Vec3::new(0.0, 11.6, 11.4), Vec3::new(0.0, 0.0, -0.75), 0.68);
}

/// Barra con el reparto del suelo, de un vistazo: cada color, lo suyo.
fn share_bar(commands: &mut Commands, n: usize) {
    let e = canvas(commands, 7, |p| {
        p.spawn((Node { padding: UiRect::all(px(4.0)), border: UiRect::all(px(RIM)), border_radius: BorderRadius::all(px(14.0)), overflow: Overflow::clip(), ..at(340.0, 76.0, 600.0, 28.0) }, dark_glass(0.72))).with_children(|p| {
            for i in 0..n {
                p.spawn((Node { width: Val::Percent(0.0), height: Val::Percent(100.0), border_radius: BorderRadius::all(px(5.0)), ..default() }, BackgroundColor(PLAYER_COLORS[i]), Slice(i)));
            }
        });
    });
    commands.entity(e).insert((SceneRoot, DespawnOnExit(Screen::Minigame)));
}

fn play(
    mut kit: Kit,
    mut table: Table,
    mut s: ResMut<Square>,
    mut actors: Query<(&Actor, &mut Transform, &mut AvatarAnim, &mut Pushing)>,
    mut tf: Query<&mut Transform, Without<Actor>>,
    mut bar: Query<(&Slice, &mut Node)>,
) {
    let s = &mut *s;
    let (n, t, dt, level) = (table.n(), table.t(), table.dt(), table.level());
    let mut go = vec![false; n];
    table.pressed().into_iter().for_each(|i| go[i] = true);
    s.quiet.iter_mut().for_each(|q| *q -= dt);
    if s.ended.is_none() {
        let mut sticks = vec![Vec2::ZERO; n];
        for i in 0..n {
            if table.bot(i) {
                (sticks[i], go[i]) = think(&s.g, i, &mut s.minds[i], level, dt);
            } else {
                sticks[i] = table.stick(i);
            }
        }
        for _ in 0..2 {
            let events = s.g.step(&sticks, &go, dt / 2.0);
            go.fill(false);
            for e in events {
                show(&mut kit, &mut table, s, e);
            }
        }
    }
    let share = s.g.floor.share(n);
    let most = share.iter().copied().max().unwrap_or(0);
    let leader = (0..n).find(|i| share[*i] == most && most > 0 && share.iter().filter(|x| **x == most).count() == 1);
    for (k, e) in s.tiles.iter().enumerate() {
        if s.hop[k] < HOP {
            s.hop[k] += dt;
            if let Ok(mut at) = tf.get_mut(*e) {
                let x = (s.hop[k] / HOP).clamp(0.0, 1.0);
                at.translation.y = 0.2 * (x * PI).sin();
                at.rotation = Quat::from_rotation_x((1.0 - x) * 0.5 * (x * PI).sin());
            }
        }
    }
    let mut top = None;
    for (a, mut at, mut anim, mut pushing) in &mut actors {
        let i = a.0;
        let m = &s.g.all[i];
        m.pose(&mut at, &mut anim, 0.0);
        let dashing = s.g.dash[i].0 > 0.0;
        anim.speed = if dashing { 2.0 } else { 1.15 };
        let on = s.ended.is_none() && m.stun <= 0.05;
        if pushing.0 != on {
            pushing.0 = on;
        }
        if s.ended.is_some() {
            anim.speed = 1.0;
            at.rotation = Quat::from_rotation_y(0.0);
            anim.play(if share[i] == most { Anim::Party } else { Anim::Idle });
        } else if m.stun > 0.05 {
            anim.play(Anim::Tumble);
        }
        if let Ok(mut d) = tf.get_mut(s.drums[i]) {
            d.rotate_x(m.vel.length() * if dashing { 2.2 } else { 1.0 } * dt / 0.17);
        }
        if leader == Some(i) {
            top = Some(at.translation);
        }
    }
    if let Ok(mut c) = tf.get_mut(s.crown) {
        c.scale = c.scale.lerp(if top.is_some() { Vec3::splat(1.25) } else { HIDDEN }, (9.0 * dt).min(1.0));
        if let Some(p) = top {
            let home = p + Vec3::Y * (2.55 + 0.06 * (t * 3.0).sin());
            c.translation = if c.scale.x < 0.1 { home } else { c.translation.lerp(home, (11.0 * dt).min(1.0)) };
            c.rotate_y(1.6 * dt);
        }
    }
    let (mut can, mut spot) = (Transform::from_scale(HIDDEN), Transform::from_scale(HIDDEN));
    if let Some((at, fall)) = s.g.bucket {
        let y = if fall > 0.0 { fall * 11.0 } else { 0.07 * (t * 4.0).sin().abs() };
        can = put(at.x, y, at.y, t * 1.4, 1.1);
        spot = xyz(at.x, 0.03, at.y).with_scale(Vec3::splat(0.75 + 0.08 * (t * 6.0).sin()));
    }
    for (e, at) in [(s.bucket, can), (s.ring, spot)] {
        if let Ok(mut now) = tf.get_mut(e) {
            *now = at;
        }
    }
    for (slice, mut node) in &mut bar {
        let want = Val::Percent(percent(share[slice.0]));
        if node.width != want {
            node.width = want;
        }
    }
    let left = (SECONDS - t).max(0.0).ceil() as u32;
    table.clock(match s.ended {
        Some(_) => "¡Rodillos quietos!".into(),
        None if t < 2.0 => "¡A pintar!".into(),
        None => format!("{left}"),
    });
    if s.ended.is_none() && left < s.tick {
        s.tick = left;
        if left > 0 {
            sfx(&mut kit.commands, Sfx::Tick);
        }
    }
    for i in 0..n {
        table.score(i, format!("{:.0} %", percent(share[i])));
        let text = match (s.ended, leader) {
            (Some(_), _) => format!("Has pintado el {:.0} % del suelo", percent(share[i])),
            (_, Some(l)) if l == i => "¡Vas en cabeza! Defiende lo tuyo".into(),
            (_, Some(l)) => format!("Roba baldosas: {} va en cabeza", table.session.name(l)),
            _ => "Corre y píntalo todo de tu color".into(),
        };
        table.pad(i, text, s.ended.is_none(), Pad::Steer { action: Some("¡ACELERA!".into()), ready: s.g.all[i].wait <= 0.0, hold: false, flat: false, gauge: None });
    }
    if s.ended.is_none() && t >= SECONDS {
        s.ended = Some(t);
        sfx(&mut kit.commands, Sfx::Bell);
        // Las baldosas de quien gana hacen la ola.
        for k in 0..s.tiles.len() {
            if s.g.floor.0[k].is_some_and(|w| share[w as usize] == most) {
                s.hop[k] = -0.3 - 0.07 * (k % COLS) as f32;
            }
        }
        for i in (0..n).filter(|i| share[*i] == most) {
            hooray(&mut kit, Vec3::new(s.g.all[i].at.x, 1.9, s.g.all[i].at.y));
            kit.commands.write_message(Buzz(i, Haptic::Good));
        }
    }
    if s.ended.is_some_and(|e| t > e + 2.4) {
        (0..n).for_each(|i| table.record(i, percent(share[i]).round()));
        table.run.finish(outcomes(&share));
    }
}

/// Lo que se ve, se oye y se nota de cada cosa que pasa.
fn show(kit: &mut Kit, table: &mut Table, s: &mut Square, e: Event) {
    let ground = |p: Vec2, y: f32| Vec3::new(p.x, y, p.y);
    match e {
        Event::Tile(k) => {
            let Some(who) = s.g.floor.0[k].map(usize::from) else { return };
            kit.commands.entity(s.tiles[k]).insert(MeshMaterial3d(s.coats[who + 1].clone()));
            s.hop[k] = 0.0;
            if s.quiet[who] <= 0.0 {
                s.quiet[who] = 0.13;
                burst(kit, ground(center(k), 0.12), PLAYER_COLORS[who], 4, 0.085, 1.9);
            }
        }
        Event::Dashed(i) => {
            sfx(&mut kit.commands, Sfx::Whoosh);
            burst(kit, ground(s.g.all[i].at, 0.2), lighten(PLAYER_COLORS[i], 0.3), 9, 0.13, 2.6);
        }
        Event::Bumped(i, j) => {
            burst(kit, ground(s.g.all[j].at, 0.7), PLAYER_COLORS[i], 18, 0.17, 3.8);
            sfx(&mut kit.commands, Sfx::Bonk);
            sfx(&mut kit.commands, Sfx::Splash);
            jolt(kit, j);
            jolt(kit, i);
            table.rig.shake = table.rig.shake.max(0.05);
        }
        Event::Bucket(i, at) => {
            burst(kit, ground(at, 0.6), PLAYER_COLORS[i], 30, 0.24, 5.2);
            pop_text(kit, ground(at, 1.9), "¡Cubo entero!", 32.0, accent(i), 1.1);
            sfx(&mut kit.commands, Sfx::Splash);
            sfx(&mut kit.commands, Sfx::Good);
            kit.commands.write_message(Buzz(i, Haptic::Good));
            table.rig.shake = table.rig.shake.max(0.08);
        }
        Event::Refill(_) => sfx(&mut kit.commands, Sfx::Pop),
    }
}

pub fn miniature(kit: &mut Kit, kids: &mut Vec<Entity>) -> (Vec3, Vec3, f32, Color) {
    kids.extend(plaza(kit));
    let coats = coats(kit);
    let mesh = kit.cached("baldosa", tile);
    // Tres manchas que avanzan unas sobre otras.
    let mut f = Floor::new();
    for (who, x, z, r) in [(0, -3.4, 1.2, 2.3), (0, -1.6, -0.6, 1.3), (1, 3.3, 1.0, 2.4), (1, 1.6, 2.4, 1.2), (2, 0.4, -2.6, 2.0), (2, 2.4, -2.9, 1.1), (3, -5.4, -2.9, 1.5)] {
        f.paint(Vec2::new(x, z), r, who);
    }
    for (k, w) in f.0.iter().enumerate() {
        let y = if dice(k + 31) > 0.93 && w.is_some() { 0.16 } else { 0.0 };
        let m = coats[w.map_or(0, |w| w as usize + 1)].clone();
        kids.push(kit.commands.spawn((Mesh3d(mesh.clone()), MeshMaterial3d(m), xyz(center(k).x, y, center(k).y))).id());
    }
    let mut drops = Geo::new();
    for (i, (x, z, yaw)) in [(-1.75, 1.5, 0.75f32), (1.8, 1.35, -0.7), (0.15, -1.7, 0.25)].into_iter().enumerate() {
        let e = kit.avatar_playing(&dressed(i, [0, 5, 3][i]), put(x, 0.0, z, yaw, 1.0), Anim::Run, 0.1 + i as f32 * 0.17);
        roller(kit, e, i);
        kids.push(e);
        for k in 0..12 {
            let (a, r) = (dice(i * 40 + k) * TAU, 0.75 + 0.8 * dice(i * 40 + k + 13));
            let c = Vec3::new(x + yaw.sin() * 1.2 + a.cos() * r, 0.1 + 0.8 * dice(i * 40 + k + 21), z + yaw.cos() * 1.2 + a.sin() * r * 0.6);
            drops.tex(Tex::Plain).ellipsoid_res(c, Vec3::splat(0.03 + 0.06 * dice(k + 3)), PLAYER_COLORS[i], 10, 7);
        }
    }
    kids.push(kit.toy(drops, Transform::IDENTITY));
    (Vec3::new(0.0, 4.9, 7.6), Vec3::new(0.0, 0.55, -0.3), 0.6, hex(0x8fd3ff))
}

pub fn plugin(app: &mut App) {
    install(app, MinigameId::TurfPaint, setup, play);
    app.add_systems(PostUpdate, grip.after(animate_avatars).before(TransformSystems::Propagate));
}

#[cfg(test)]
mod tests {
    use super::*;

    const LEVELS: [Difficulty; 3] = [Difficulty::Easy, Difficulty::Medium, Difficulty::Hard];

    #[test]
    fn every_colour_scores_only_for_its_owner() {
        for n in 2..=8 {
            let mut f = Floor::new();
            for i in 0..n {
                assert_eq!(f.paint(center(i * 2 + 3 * COLS), 0.1, i), vec![i * 2 + 3 * COLS]);
            }
            assert_eq!(f.share(n), vec![1; n], "ni equipos ni colores compartidos");
        }
    }

    #[test]
    fn stealing_takes_from_the_other() {
        let mut f = Floor::new();
        f.paint(Vec2::ZERO, 2.0, 0);
        let before = f.share(3);
        let stolen = f.paint(Vec2::ZERO, 1.0, 2).len();
        assert!(stolen > 0 && f.paint(Vec2::ZERO, 1.0, 2).is_empty());
        assert_eq!(f.share(3), vec![before[0] - stolen, 0, stolen]);
        assert_eq!(f.share(3).iter().sum::<usize>(), before[0]);
    }

    #[test]
    fn most_floor_wins_and_ties_share_the_place() {
        let o = outcomes(&[40, 80, 40, 0]);
        assert_eq!(o.iter().map(|o| o.place).collect::<Vec<_>>(), [2, 1, 2, 4]);
        assert_eq!(o[1].detail, "50 % del suelo");
    }

    #[test]
    fn a_dash_sends_rivals_flying_and_needs_a_rest() {
        let mut g = Game::new(2);
        g.next = 99.0;
        (g.all[0].at, g.all[1].at) = (Vec2::new(-1.6, 0.0), Vec2::ZERO);
        let sticks = [Vec2::X, Vec2::ZERO];
        let (mut dashes, mut bumps) = (0, 0);
        for _ in 0..40 {
            let e = g.step(&sticks, &[true, false], 0.02);
            dashes += e.iter().filter(|e| matches!(e, Event::Dashed(0))).count();
            bumps += e.iter().filter(|e| matches!(e, Event::Bumped(0, 1))).count();
        }
        assert_eq!((dashes, bumps), (1, 1));
        assert!(g.all[1].at.x > 1.0, "{:?}", g.all[1].at);
    }

    fn game(levels: &[Difficulty]) -> Vec<usize> {
        let n = levels.len();
        let (mut g, mut minds) = (Game::new(n), vec![Mind::default(); n]);
        let mut t = 0.0;
        while t < SECONDS {
            let (sticks, go): (Vec<_>, Vec<_>) = (0..n).map(|i| think(&g, i, &mut minds[i], levels[i], 0.04)).unzip();
            g.step(&sticks, &go, 0.04);
            assert!(g.all.iter().all(|m| m.at.abs().cmple(HALF).all()));
            t += 0.04;
        }
        g.floor.share(n)
    }

    #[test]
    fn half_a_minute_covers_the_square_and_better_bots_paint_more() {
        for n in [2, 4, 8] {
            let mut sum = [0.0; 3];
            for k in 0..15 {
                let levels: Vec<_> = (0..n).map(|i| LEVELS[(i + k) % 3]).collect();
                let share = game(&levels);
                let total: usize = share.iter().sum();
                assert!(total > COLS * ROWS * 6 / 10 && total <= COLS * ROWS, "{n}: {share:?}");
                for (i, s) in share.iter().enumerate() {
                    sum[(i + k) % 3] += percent(*s) / (n as f32 * 5.0);
                }
            }
            println!("n={n}: novatos {:.1} %, medios {:.1} %, listos {:.1} %", sum[0], sum[1], sum[2]);
            assert!(sum[2] > sum[0], "{n}: {sum:?}");
        }
    }
}
