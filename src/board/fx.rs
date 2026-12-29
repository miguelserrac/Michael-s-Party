//! Fichas y efectos del tablero: cómo se desplaza cada jugador y los personajes que lo
//! mueven (tornado, platillos, dinosaurios, cascotes).

use std::f32::consts::{PI, TAU};

use bevy::ecs::system::SystemParam;
use bevy::light::NotShadowCaster;
use bevy::prelude::*;

use super::models;
use super::rules::{DRAGON, Move, Place, RIVER, Report, SLOPE, Style, Tile, WALL};
use super::scene::{Flap, GATE, Gate, Puff, Raft};
use super::terrain::{river_level, dragon_den, isle, outward, point, raft};
use crate::avatar::Anim;
use crate::geo::*;
use crate::kit::Kit;
use crate::ui::scenery::{CameraRig, SceneRoot};

/// Segundos por casilla andando: da tiempo a contar uno, dos, tres…
pub const STEP: f32 = 0.42;
/// Vuelos largos: estatuas, OVNI y caídas al Inframundo.
pub const FLIGHT: f32 = 1.8;

/// Cada salto sobre la pasarela del río, y lo que se tarda en llegar a nado si se hunde.
const HOP: f32 = 0.27;
const PLUNGE: f32 = 2.0 * HOP + 0.25;
const SWIM: f32 = 1.5;
/// La bola del dragón: cuándo sale de la boca y lo que tarda en rodar una casilla.
const SPIT: f32 = 0.6;
const ROLL: f32 = 0.13;

/// Cómo está una ficha en un instante de su movimiento.
#[derive(Clone, Copy, Debug)]
pub struct Sample {
    pub at: Vec3,
    /// Hacia dónde mira; cero para no cambiar.
    pub dir: Vec3,
    pub anim: Anim,
    /// Vueltas sobre sí misma, en radianes.
    pub spin: f32,
    pub scale: f32,
    /// Estirón a lo alto, que adelgaza: 1 es su forma normal.
    pub stretch: f32,
}

/// Punto intermedio entre dos sitios: por el camino si son vecinos.
fn between(a: Place, b: Place, t: f32) -> Vec3 {
    match (a, b) {
        (Place::Isle(x), Place::Isle(y)) if x.abs_diff(y) == 1 => isle(x as f32 + (y as f32 - x as f32) * t),
        _ => point(a).lerp(point(b), t),
    }
}

fn jump(a: Place, b: Place) -> bool {
    matches!((a, b), (Place::Under(_), Place::Isle(_)))
}

fn walk_step(style: Style, from: Place, to: Place, k: usize) -> f32 {
    if jump(from, to) {
        1.2
    } else if matches!(style, Style::Cross(_)) && k == 0 {
        5.0 * HOP
    } else if style == Style::Leap && k == 0 {
        0.95
    } else {
        STEP
    }
}

/// ¿Va de casilla en casilla por su propio pie?
pub fn hops(m: &Move) -> bool {
    matches!(m.style, Style::Walk | Style::Leap | Style::Cross(_))
}

/// Saltos por una pasarela, de orilla a orilla: `x` va de 0 a 5, uno por salto.
fn crossing(which: usize, x: f32) -> Vec3 {
    let stops = [isle(RIVER as f32), raft(which, 0.06), raft(which, 0.36), raft(which, 0.66), raft(which, 0.95), isle(RIVER as f32 + 1.0)];
    let i = (x.max(0.0) as usize).min(4);
    let t = (x - i as f32).clamp(0.0, 1.0);
    stops[i].lerp(stops[i + 1], t) + Vec3::Y * 4.0 * t * (1.0 - t) * 0.75
}

/// En qué segundo alcanza la bola del dragón a quien está en esa casilla.
pub fn struck(from: Place) -> f32 {
    let Place::Isle(k) = from else { return 0.0 };
    SPIT + 0.35 + DRAGON.saturating_sub(k) as f32 * ROLL
}

/// Momento de un movimiento en el que pasa algo que se oye y salpica.
pub fn beat(from: Place, m: &Move) -> Option<f32> {
    match m.style {
        Style::Splash(_) => Some(PLUNGE),
        Style::Bowl => Some(struck(from)),
        _ => None,
    }
}

/// Casillas del camino ya pisadas a los `t` segundos.
pub fn reached(from: Place, m: &Move, t: f32) -> usize {
    if !hops(m) {
        return if t >= duration(from, m) { m.path.len() } else { 0 };
    }
    let (mut prev, mut end) = (from, 0.0);
    m.path.iter().enumerate().take_while(|(k, p)| {
        end += walk_step(m.style, std::mem::replace(&mut prev, **p), **p, *k);
        t >= end - 1e-4
    }).count()
}

pub fn duration(from: Place, m: &Move) -> f32 {
    let n = m.path.len() as f32;
    match m.style {
        _ if m.path.is_empty() => 0.0,
        Style::Walk | Style::Leap | Style::Cross(_) => {
            let mut prev = from;
            m.path.iter().enumerate().map(|(k, p)| walk_step(m.style, std::mem::replace(&mut prev, *p), *p, k)).sum()
        }
        Style::Launch | Style::Drag => (0.7 + 0.075 * n).min(FLIGHT),
        Style::Flee => 0.5 + 0.15 * n,
        Style::Whirl => 0.8 + 0.14 * n,
        Style::Fall | Style::Beam | Style::Rise => FLIGHT,
        Style::Splash(_) => PLUNGE + SWIM + 0.4,
        Style::Bowl => struck(from) + 0.7 + 0.075 * n,
    }
}

pub fn sample(from: Place, m: &Move, t: f32) -> Sample {
    let total = duration(from, m).max(1e-3);
    let k = (t / total).clamp(0.0, 1.0);
    let end = m.path.last().copied().unwrap_or(from);
    let mut s = Sample { at: point(end), dir: Vec3::ZERO, anim: Anim::Idle, spin: 0.0, scale: 1.0, stretch: 1.0 };
    // Recorre el camino completo con el avance `x` de 0 a 1.
    let along = |x: f32| {
        let x = x.clamp(0.0, 1.0) * m.path.len() as f32;
        let i = (x as usize).min(m.path.len().max(1) - 1);
        let a = if i == 0 { from } else { m.path[i - 1] };
        between(a, m.path.get(i).copied().unwrap_or(end), x - i as f32)
    };
    match m.style {
        Style::Walk | Style::Leap | Style::Cross(_) => {
            let (mut left, mut prev) = (t, from);
            for (k, p) in m.path.iter().enumerate() {
                let d = walk_step(m.style, prev, *p, k);
                if left < d {
                    let x = left / d;
                    let last = k + 1 == m.path.len();
                    if let (Style::Cross(w), 0) = (m.style, k) {
                        // De barril en barril, o de caja en caja.
                        let w = w as usize;
                        s.at = crossing(w, x * 5.0);
                        s.dir = crossing(w, x * 5.0 + 0.3) - crossing(w, x * 5.0 - 0.3);
                        s.anim = Anim::Jump;
                        s.stretch = 1.0 + 0.1 * (x * 5.0 * TAU).sin();
                        return s;
                    }
                    let big = jump(prev, *p);
                    if big || (m.style == Style::Leap && k == 0) {
                        let high = if big { 7.0 } else { 2.6 };
                        s.at = between(prev, *p, x) + Vec3::Y * 4.0 * x * (1.0 - x) * high;
                        s.anim = Anim::Jump;
                        s.stretch = 1.0 + 0.16 * (x * TAU).sin();
                    } else {
                        // Corre a paso constante; arranca con impulso y frena en la última.
                        let mut y = x;
                        if k == 0 {
                            y = 0.35 * y + 0.65 * y * y;
                        }
                        if last {
                            y = if k == 0 { x * x * (3.0 - 2.0 * x) } else { 1.0 - (1.0 - x).powf(1.45) };
                        }
                        s.at = between(prev, *p, y) + Vec3::Y * 0.09 * (x * PI).sin();
                        s.anim = if last && x > 0.82 { Anim::Idle } else { Anim::Run };
                        // Se agacha para arrancar y se aplasta un poco al frenar.
                        let push = if k == 0 { (x * PI * 2.0).sin() * 0.09 * (1.0 - x) } else { 0.0 };
                        let stop = if last && x > 0.7 { -0.1 * ((x - 0.7) / 0.3 * PI).sin() } else { 0.0 };
                        s.stretch = 1.0 - push + stop;
                    }
                    s.dir = between(prev, *p, (x + 0.1).min(1.0)) - between(prev, *p, (x - 0.1).max(0.0));
                    return s;
                }
                left -= d;
                prev = *p;
            }
        }
        Style::Splash(which) => {
            // Dos saltos, la pasarela cede, chapuzón y a nado hasta la otra orilla.
            let which = which as usize;
            let shore = isle(RIVER as f32 + 1.0);
            let hole = raft(which, 0.36);
            let deep = Vec3::new(hole.x, river_level() - 0.85, hole.z);
            let near = { let p = raft(which, 1.0); Vec3::new(p.x, river_level() - 0.85, p.z) };
            s.dir = shore - isle(RIVER as f32);
            if t < 2.0 * HOP {
                s.at = crossing(which, t / HOP);
                s.anim = Anim::Jump;
            } else if t < PLUNGE {
                let x = (t - 2.0 * HOP) / (PLUNGE - 2.0 * HOP);
                s.at = hole.lerp(deep - Vec3::Y * 0.7, x * x);
                s.anim = Anim::Fright;
            } else if t < PLUNGE + SWIM {
                let x = (t - PLUNGE) / SWIM;
                let up = (x * 5.0).min(1.0);
                s.at = (deep - Vec3::Y * 0.7 * (1.0 - up)).lerp(near, ((x - 0.15) / 0.85).max(0.0)) + Vec3::Y * 0.07 * (t * 9.0).sin();
                s.anim = Anim::Swim;
            } else {
                let x = ((t - PLUNGE - SWIM) / 0.4).min(1.0);
                s.at = near.lerp(shore, x) + Vec3::Y * 4.0 * x * (1.0 - x) * 0.7;
                s.anim = Anim::Jump;
                s.stretch = 1.0 + 0.12 * (x * TAU).sin();
            }
        }
        Style::Bowl => {
            // Se queda helado hasta que la bola lo pilla, y entonces sale despedido.
            let hit = struck(from);
            if t < hit {
                s.at = point(from);
                s.anim = Anim::Fright;
                s.dir = point(from.step(true)) - point(from);
            } else {
                let x = ((t - hit) / (total - hit)).clamp(0.0, 1.0);
                let y = 1.0 - (1.0 - x).powf(1.6);
                s.at = along(y) + Vec3::Y * (2.6 * (x * PI).sin() + 0.5 * (x * PI * 3.0).sin().max(0.0));
                s.spin = x * TAU * 2.0;
                s.anim = Anim::Tumble;
            }
        }
        Style::Launch => {
            // Arranca fuerte y frena al llegar, como lanzado por un muelle.
            let x = 1.0 - (1.0 - k).powf(1.5);
            s.at = along(x) + Vec3::Y * (k * PI).sin() * (1.8 + 0.17 * m.path.len() as f32);
            s.dir = along(x + 0.03) - along(x - 0.03);
            s.anim = Anim::Jump;
            s.stretch = 1.0 + 0.2 * (k * TAU).sin();
        }
        Style::Drag => {
            let x = k * k * (3.0 - 2.0 * k);
            s.at = along(x) + Vec3::Y * 0.5 * (k * PI * m.path.len() as f32 * 0.5).sin().abs();
            // De cara al frente aunque vaya hacia atrás.
            s.dir = along(x - 0.03) - along(x + 0.03);
            s.anim = Anim::Tumble;
        }
        Style::Flee => {
            s.at = along(k) + Vec3::Y * 0.3 * (k * PI * m.path.len() as f32).sin().abs();
            s.dir = along(k + 0.03) - along(k - 0.03);
            s.anim = Anim::Run;
        }
        Style::Whirl => {
            let x = k * k * (3.0 - 2.0 * k);
            s.at = along(x) + Vec3::Y * 2.1 * (k * PI).sin().max(0.0).powf(0.6);
            s.spin = k * TAU * 4.0;
            s.anim = Anim::Tumble;
        }
        Style::Fall => {
            let start = point(from);
            s.anim = Anim::Tumble;
            if k < 0.5 {
                let x = k * 2.0;
                s.at = start + outward(start) * (1.6 * x.sqrt()) + Vec3::Y * (1.6 * x - 8.5 * x * x);
                s.scale = 1.0 - 0.75 * ((x - 0.6) / 0.4).clamp(0.0, 1.0);
            } else {
                // Cae del techo de la gruta y rebota.
                let x = (k - 0.5) * 2.0;
                let y = if x < 0.7 { 8.0 * (1.0 - (x / 0.7).powi(2)) } else { 0.7 * ((x - 0.7) / 0.3 * PI).sin() };
                s.at += Vec3::Y * y;
                s.scale = 0.25 + 0.75 * (x * 4.0).min(1.0);
            }
            s.spin = k * TAU * 2.0;
        }
        Style::Beam | Style::Rise => {
            let near = if k < 0.5 { from } else { end };
            // 0 en el suelo y 1 dentro del platillo.
            let x = 1.0 - (k * 2.0 - 1.0).abs();
            let x = x * x * (3.0 - 2.0 * x);
            s.at = point(near) + Vec3::Y * 3.3 * x;
            s.spin = k * TAU * 2.0;
            s.scale = 1.0 - 0.7 * x;
            s.anim = Anim::LookUp;
        }
    }
    s
}

/// Personaje que acompaña a una ficha mientras la mueve.
#[derive(Component, Clone, Copy, PartialEq, Debug)]
pub enum Ride {
    Tornado,
    Ufo,
    Ptero,
    Trex,
}

#[derive(Component)]
pub struct Riding {
    who: Entity,
    kind: Ride,
    t: f32,
    life: f32,
    dir: Vec3,
    last: Vec3,
}

/// Pata del T-Rex; el signo la desfasa.
#[derive(Component)]
pub struct Leg(f32);

fn ride(kit: &mut Kit, kind: Ride, who: Entity, at: Vec3, life: f32) {
    let (toy, glass) = (kit.mats.toy.clone(), kit.mats.glass.clone());
    let mut kids = Vec::new();
    match kind {
        Ride::Tornado => kids.push(kit.geo(models::tornado(), &toy, Transform::IDENTITY)),
        Ride::Ufo => {
            kids.push(kit.geo(models::ufo(), &toy, Transform::IDENTITY));
            let light = kit.geo(models::ufo_light(), &glass, Transform::IDENTITY);
            kit.commands.entity(light).insert(NotShadowCaster);
            kids.push(light);
        }
        Ride::Ptero => {
            kids.push(kit.geo(models::ptero(), &toy, Transform::IDENTITY));
            for side in [1.0, -1.0] {
                // Reflejada en X y no girada, para que el borde de ataque quede delante.
                let e = kit.geo(models::wing(), &toy, Transform::from_xyz(side * 0.15, 0.05, 0.0));
                kit.commands.entity(e).insert(Flap { side, speed: 13.0, angle: 0.6 });
                kids.push(e);
            }
        }
        Ride::Trex => {
            kids.push(kit.geo(models::trex(), &toy, Transform::IDENTITY));
            for side in [1.0, -1.0] {
                let e = kit.geo(models::trex_leg(), &toy, Transform::from_xyz(side * 0.32, 1.08, -0.05));
                kit.commands.entity(e).insert(Leg(side));
                kids.push(e);
            }
        }
    }
    let root = kit.root(Transform::from_translation(at).with_scale(Vec3::splat(1e-3)));
    kit.adopt(root, &kids);
    kit.commands.entity(root).insert((SceneRoot, DespawnOnExit(crate::state::Screen::Board), Riding { who, kind, t: 0.0, life, dir: Vec3::Z, last: at }));
}

pub fn riding(time: Res<Time>, mut commands: Commands, mut q: Query<(Entity, &mut Riding, &mut Transform)>, pawns: Query<&Transform, (With<super::Pawn>, Without<Riding>)>, mut legs: Query<(&Leg, &mut Transform), (Without<Riding>, Without<super::Pawn>)>) {
    let dt = time.delta_secs();
    for (e, mut r, mut t) in &mut q {
        r.t += dt;
        let Ok(p) = pawns.get(r.who) else { continue };
        if r.t > r.life {
            commands.entity(e).despawn();
            continue;
        }
        let d = (p.translation - r.last).with_y(0.0);
        if d.length() > 0.02 && d.length() < 2.0 {
            let k = 1.0 - (-10.0 * dt).exp();
            r.dir = r.dir.lerp(d.normalize(), k).normalize_or(Vec3::Z);
        }
        r.last = p.translation;
        let grow = (r.t * 4.0).min(1.0) * ((r.life - r.t) * 5.0).min(1.0);
        let face = Quat::from_rotation_y(r.dir.x.atan2(r.dir.z));
        t.scale = Vec3::splat(grow.max(1e-3));
        match r.kind {
            Ride::Tornado => {
                t.translation = p.translation - Vec3::Y * 1.0;
                t.rotation = Quat::from_rotation_y(r.t * -14.0);
            }
            Ride::Ufo => {
                // Flota sobre el suelo, no sobre la ficha, que sube hacia él.
                let ground = p.translation.y - 3.3 * ((1.0 - p.scale.y / super::PAWN_SCALE) / 0.7).clamp(0.0, 1.0);
                t.translation = Vec3::new(p.translation.x, ground + 3.7 + 0.1 * (r.t * 5.0).sin(), p.translation.z);
                t.rotation = Quat::from_rotation_y(r.t * 2.0) * Quat::from_rotation_z(0.06 * (r.t * 6.0).sin());
            }
            Ride::Ptero => {
                t.translation = p.translation + Vec3::Y * 1.95;
                t.rotation = face;
            }
            Ride::Trex => {
                // Persigue a la ficha, que huye de espaldas al avance.
                t.translation = p.translation - r.dir * 2.1 + Vec3::Y * 0.08 * (r.t * 18.0).sin().abs();
                t.rotation = face;
                t.scale *= 0.9;
            }
        }
    }
    let now = time.elapsed_secs();
    for (l, mut t) in &mut legs {
        t.rotation = Quat::from_rotation_x(0.75 * (now * 13.0).sin() * l.0);
    }
}

/// Bola de la Boca del Dragón, desde que sale hasta que se despeña al final de la cuesta.
#[derive(Component)]
pub struct Boulder(f32);

/// Dónde va la bola a los `t` segundos: asoma por la boca, cae al camino y rueda por él.
fn rolling(t: f32) -> Vec3 {
    let (den, aim) = dragon_den();
    let mouth = den + (aim * 2.2 + Vec3::Y * 2.3) * GATE;
    let start = isle(DRAGON as f32 + 0.3) + Vec3::Y * 1.05;
    let k = (t - SPIT) / 0.32;
    if k < 0.0 {
        return den + (aim * (0.4 + 1.8 * (t / SPIT).max(0.0)) + Vec3::Y * 2.2) * GATE;
    }
    if k < 1.0 {
        return mouth.lerp(start, k) + Vec3::Y * 4.0 * k * (1.0 - k) * 0.5;
    }
    let done = (t - SPIT - 0.32) / ROLL;
    let at = isle((DRAGON as f32 + 0.3 - done).max(0.0));
    at + Vec3::Y * (1.05 + 0.35 * (done * PI * 0.8).sin().abs())
}

fn spit(kit: &mut Kit) {
    let e = kit.toy(models::boulder(), Transform::from_translation(rolling(0.0)).with_scale(Vec3::splat(0.05)));
    kit.commands.entity(e).insert((Boulder(0.0), SceneRoot, DespawnOnExit(crate::state::Screen::Board)));
}

pub fn boulders(mut kit: Kit, time: Res<Time>, mut rig: ResMut<CameraRig>, mut q: Query<(Entity, &mut Boulder, &mut Transform)>) {
    let dt = time.delta_secs();
    for (e, mut b, mut t) in &mut q {
        let was = b.0;
        b.0 += dt;
        let (a, z) = (rolling(was), rolling(b.0));
        let end = SPIT + 0.32 + (SLOPE as f32 + 1.4) * ROLL;
        if b.0 > end {
            kit.commands.entity(e).despawn();
            let stone = kit.cached("cascote", models::chunk);
            burst(&mut kit, z, stone, Color::WHITE, 16, 1.1, 4.0);
            dust(&mut kit, z - Vec3::Y, true);
            continue;
        }
        t.translation = z;
        t.scale = Vec3::splat((b.0 / SPIT).clamp(0.05, 1.0) * 1.12);
        let d = (z - a).with_y(0.0);
        if d.length() > 1e-4 {
            t.rotate(Quat::from_axis_angle(Vec3::Y.cross(d.normalize()), d.length() / 1.1));
        }
        rig.shake = rig.shake.max(0.16);
        // Va dejando chispas y polvo.
        if (was * 14.0) as i32 != (b.0 * 14.0) as i32 && b.0 > SPIT {
            let ball = kit.ball();
            burst(&mut kit, z - Vec3::Y * 0.6, ball.clone(), hex(0xff8a1f), 3, 0.09, 2.2);
            burst(&mut kit, z - Vec3::Y * 0.8, ball, hex(0xe8d8bc), 2, 0.26, 1.0);
        }
    }
}

/// Explosión de bolas o cascotes desde un punto.
fn burst(kit: &mut Kit, at: Vec3, mesh: Handle<Mesh>, c: Color, n: usize, size: f32, power: f32) {
    let m = kit.paint(c, false);
    let r = || rand::random::<f32>() * 2.0 - 1.0;
    for _ in 0..n {
        let velocity = Vec3::new(r() * power, power * (0.7 + 0.5 * r().abs()), r() * power);
        let size = size * (0.6 + 0.6 * r().abs());
        kit.commands.spawn((
            Mesh3d(mesh.clone()),
            MeshMaterial3d(m.clone()),
            Transform::from_translation(at).with_scale(Vec3::splat(1e-3)).with_rotation(Quat::from_euler(EulerRot::XYZ, r() * 3.0, r() * 3.0, r() * 3.0)),
            Puff { from: at + Vec3::new(r(), r(), r()) * 0.5, velocity, gravity: -11.0, life: 1.3, t: 0.0, size: (size, size * 0.6), eruption: false, around: false, once: true },
            SceneRoot,
            DespawnOnExit(crate::state::Screen::Board),
        ));
    }
}

/// Nubecilla de polvo al pisar una casilla; más grande tras un vuelo.
pub fn dust(kit: &mut Kit, at: Vec3, big: bool) {
    let (mesh, m) = (kit.ball(), kit.paint(hex(0xf3e6cc), false));
    let (n, size, speed) = if big { (12, 0.24, 1.9) } else { (4, 0.12, 1.0) };
    for i in 0..n {
        let a = (i as f32 + rand::random::<f32>() * 0.6) / n as f32 * TAU;
        let out = Vec3::new(a.cos(), 0.0, a.sin());
        kit.commands.spawn((
            Mesh3d(mesh.clone()),
            MeshMaterial3d(m.clone()),
            Transform::from_translation(at).with_scale(Vec3::splat(1e-3)),
            Puff { from: at + out * 0.25 + Vec3::Y * 0.08, velocity: out * speed + Vec3::Y * 0.7, gravity: -1.2, life: 0.55, t: 0.0, size: (size * 0.6, size), eruption: false, around: false, once: true },
            NotShadowCaster,
            SceneRoot,
            DespawnOnExit(crate::state::Screen::Board),
        ));
    }
}

/// Chispas doradas: dobles, muro roto…
pub fn sparks(kit: &mut Kit, at: Vec3, n: usize) {
    let mesh = kit.ball();
    burst(kit, at, mesh.clone(), hex(0xffd23a), n, 0.085, 4.2);
    burst(kit, at, mesh, hex(0xfff6c4), n / 2, 0.055, 5.2);
}

/// Vapor del cráter al apagarse el volcán.
pub fn steam(kit: &mut Kit, at: Vec3) {
    let mesh = kit.ball();
    burst(kit, at, mesh, hex(0xf4f7fb), 30, 1.5, 6.0);
}

/// Columna de agua al caer al río, o gotas al sacudirse.
pub fn wet(kit: &mut Kit, at: Vec3, big: bool) {
    let mesh = kit.ball();
    let (n, size, power) = if big { (34, 0.2, 5.0) } else { (10, 0.07, 2.4) };
    burst(kit, at, mesh.clone(), hex(0xeafaff), n, size, power);
    burst(kit, at, mesh, hex(0x7fd4f2), n / 2, size * 0.8, power * 0.8);
}

/// Piezas de la isla que reaccionan a una casilla.
#[derive(SystemParam)]
pub struct Stage<'w, 's> {
    rafts: Query<'w, 's, &'static mut Raft>,
    gates: Query<'w, 's, &'static mut Gate>,
}

/// Lanza los efectos que acompañan a una casilla ya resuelta. `spot` da la entidad y
/// el sitio de cada ficha antes de moverse.
pub fn play(kit: &mut Kit, r: &Report, spot: &dyn Fn(usize) -> (Entity, Place), stage: &mut Stage) {
    for m in &r.moves {
        let (e, from) = spot(m.who);
        let life = duration(from, m) + 0.3;
        let kind = match (r.tile, m.style) {
            (Tile::Tornado, _) => Ride::Tornado,
            (Tile::Ufo, _) => Ride::Ufo,
            (Tile::Dino, Style::Launch) => Ride::Ptero,
            (Tile::Dino, _) => Ride::Trex,
            _ => continue,
        };
        ride(kit, kind, e, point(from), life);
    }
    let (_, at) = spot(r.who);
    let here = point(at) + Vec3::Y * 0.4;
    let dust = kit.ball();
    match r.tile {
        Tile::Plus(_) => burst(kit, here, dust, hex(0x8fc8ff), 12, 0.13, 3.0),
        Tile::Rocket => burst(kit, here, dust, hex(0x6fd0ff), 26, 0.2, 4.5),
        Tile::Totem => burst(kit, here, dust, hex(0xc0392b), 20, 0.17, 3.6),
        Tile::Skull => burst(kit, here, dust, hex(0x8a4fd0), 18, 0.18, 3.0),
        Tile::Escape => burst(kit, here, dust, hex(0x4dffa0), 18, 0.13, 3.4),
        Tile::Wall if r.success => {
            let gate = isle(WALL as f32 + 0.62) + Vec3::Y * 1.4;
            let stone = kit.cached("cascote", models::chunk);
            burst(kit, gate, stone, Color::WHITE, 34, 1.5, 5.0);
            burst(kit, gate, dust, hex(0xe6dccb), 14, 0.4, 2.4);
            sparks(kit, gate + Vec3::Y * 0.8, 34);
        }
        Tile::River if r.success => sparks(kit, here + Vec3::Y, 18),
        Tile::River => {
            let Some(Style::Splash(which)) = r.moves.first().map(|m| m.style) else { return };
            stage.rafts.iter_mut().filter(|x| x.which == which as usize).for_each(|mut x| x.sunk = Some(0.0));
        }
        Tile::Dragon if r.success => sparks(kit, here, 18),
        Tile::Dragon => {
            stage.gates.iter_mut().for_each(|mut g| g.fire = 1.7);
            spit(kit);
        }
        Tile::Cliff if r.success => sparks(kit, here, 18),
        Tile::Versus | Tile::Duel if !r.moves.is_empty() => {
            // Las chispas, sobre quien se lleva el premio.
            let lucky = if r.success { r.who } else { r.other.unwrap_or(r.who) };
            if r.success || r.other.is_some() {
                sparks(kit, point(spot(lucky).1) + Vec3::Y * 1.2, 26);
            } else {
                burst(kit, here, dust, hex(0xff8f7a), 14, 0.14, 2.8);
            }
        }
        Tile::Minus => burst(kit, here, dust, if r.hot { hex(0xff5a1a) } else { hex(0xff8f7a) }, if r.hot { 18 } else { 10 }, 0.13, 2.8),
        Tile::Goal if r.success => burst(kit, here + Vec3::Y, dust, hex(0xffd23a), 40, 0.14, 6.0),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Place::*;

    fn go(style: Style, path: Vec<Place>) -> Move {
        Move { who: 0, path, style }
    }

    /// Cada casilla dura lo mismo, para poder contarlas, y los vuelos no se eternizan.
    #[test]
    fn steps_can_be_counted_out_loud() {
        let m = go(Style::Walk, (1..=6).map(Isle).collect());
        assert!((duration(Isle(0), &m) - 6.0 * STEP).abs() < 1e-3);
        let steps: Vec<_> = (0..=12).map(|k| reached(Isle(0), &m, k as f32 * STEP / 2.0)).collect();
        assert_eq!(steps, [0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6]);
        assert_eq!(duration(Isle(23), &go(Style::Launch, (24..=41).map(Isle).collect())), FLIGHT);
        assert_eq!(duration(Isle(68), &go(Style::Drag, (50..68).rev().map(Isle).collect())), FLIGHT);
    }

    #[test]
    fn every_move_starts_and_ends_on_its_tiles() {
        for (from, m) in [
            (Isle(3), go(Style::Launch, (4..=7).map(Isle).collect())),
            (Isle(16), go(Style::Drag, (12..16).rev().map(Isle).collect())),
            (Isle(20), go(Style::Whirl, (15..20).rev().map(Isle).collect())),
            (Isle(44), go(Style::Fall, vec![Under(1)])),
            (Isle(14), go(Style::Beam, vec![Isle(40)])),
            (Under(6), go(Style::Rise, vec![Isle(40)])),
            (Isle(49), go(Style::Leap, vec![Isle(50), Isle(51)])),
            (Isle(35), go(Style::Cross(0), vec![Isle(36), Isle(37)])),
            (Isle(35), go(Style::Cross(1), vec![Isle(36)])),
            (Isle(35), go(Style::Splash(1), vec![Isle(36)])),
            (Isle(62), go(Style::Bowl, (52..62).rev().map(Isle).collect())),
            (Isle(52), go(Style::Bowl, (42..52).rev().map(Isle).collect())),
            (Under(9), go(Style::Walk, vec![Under(10), Isle(40), Isle(41)])),
        ] {
            let end = duration(from, &m);
            assert!((0.4..4.0).contains(&end), "{:?} dura {end}", m.style);
            assert!(sample(from, &m, 0.0).at.distance(point(from)) < 0.1, "{:?}", m.style);
            let last = sample(from, &m, end + 0.01);
            assert!(last.at.distance(point(*m.path.last().unwrap())) < 0.1, "{:?}", m.style);
            for i in 0..=60 {
                let s = sample(from, &m, end * i as f32 / 60.0);
                assert!(s.at.is_finite() && s.scale > 0.0 && s.stretch > 0.5);
            }
        }
    }

    /// La bola pasa por cada casilla justo cuando sale despedido quien estaba en ella.
    #[test]
    fn boulder_hits_each_victim_on_time() {
        for k in DRAGON - SLOPE..=DRAGON {
            let d = rolling(struck(Isle(k))).distance(isle(k as f32));
            assert!(d < 2.4, "{k}: a {d}");
        }
    }
}
