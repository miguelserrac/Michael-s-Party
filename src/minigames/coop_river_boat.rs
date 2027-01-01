//! Barca remadora: una barca con cabeza de pato, un río con mal genio y un remo para cada uno.
//! Quien rema solo gira la barca hacia el lado contrario; a la vez, avanza recta y deprisa.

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

/// Metros de la salida a la meta.
const LENGTH: f32 = 150.0;
const LIMIT: f32 = 55.0;
/// Segundos para la A, la B y la C: con cruzar la meta ya se saca una C.
const RANKS: [f32; 3] = [34.5, 43.0, LIMIT];
/// Margen para que las dos paladas cuenten como una.
const SYNC: f32 = 0.28;
/// Una palada no vale hasta que el remo ha vuelto.
const RETURN: f32 = 0.3;
/// Lo que gira la barca con una palada suelta, en radianes.
const KICK: f32 = 0.36;
const SPIN_DRAG: f32 = 2.6;
/// Radio de la proa y de la popa al chocar.
const HULL: f32 = 0.62;
/// Dónde empieza cada rápido: el río baja un escalón en 5 metros.
const RAPIDS: [f32; 3] = [38.0, 82.0, 122.0];
const DROP: f32 = 0.95;

// ---------------------------------------------------------------- El río

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let k = ((x - a) / (b - a)).clamp(0.0, 1.0);
    k * k * (3.0 - 2.0 * k)
}

/// Centro del cauce a `d` metros de la salida.
fn bend(d: f32) -> f32 {
    (4.4 * (d * 0.078).sin() + 1.3 * (d * 0.17 + 1.0).sin()) * smooth(2.0, 22.0, d) * smooth(LENGTH + 4.0, LENGTH - 16.0, d)
}

/// Hacia dónde corre el agua, en radianes; positivo es a la derecha.
fn course(d: f32) -> f32 {
    ((bend(d + 0.5) - bend(d - 0.5)).atan2(1.0)).clamp(-0.8, 0.8)
}

fn half(d: f32) -> f32 {
    4.7 + 0.5 * (d * 0.21).sin() - 0.8 * smooth(100.0, 108.0, d) * smooth(134.0, 126.0, d)
}

/// ¿Cuánto rápido hay aquí? De 0 a 1.
fn rapid(d: f32) -> f32 {
    RAPIDS.iter().map(|r| smooth(r - 2.0, r + 1.5, d) * smooth(r + 11.0, r + 5.0, d)).fold(0.0, f32::max)
}

fn level(d: f32) -> f32 {
    0.55 + DROP * RAPIDS.iter().map(|r| 1.0 - smooth(*r, r + 5.0, d)).sum::<f32>()
}

/// Lo que arrastra la corriente, en m/s.
fn flow(d: f32) -> f32 {
    0.95 + 2.3 * rapid(d)
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Rock,
    /// Tronco atravesado que va de orilla a orilla; su mitad mide `r`.
    Log,
    /// Remolino: no golpea, pero atrapa y hace girar.
    Whirl,
}

/// Un estorbo: a qué distancia, a qué lado del centro y de qué tamaño.
#[derive(Clone, Copy, Debug)]
struct Snag {
    kind: Kind,
    d: f32,
    off: f32,
    r: f32,
}

const fn snag(kind: Kind, d: f32, off: f32, r: f32) -> Snag {
    Snag { kind, d, off, r }
}

/// Siempre los mismos, para que el tiempo récord sea justo.
const SNAGS: [Snag; 21] = [
    snag(Kind::Rock, 19.0, 0.4, 0.95), snag(Kind::Rock, 28.0, -2.9, 0.9), snag(Kind::Rock, 29.5, 2.9, 0.7),
    snag(Kind::Rock, 36.5, 0.0, 0.8), snag(Kind::Whirl, 49.5, -1.6, 1.9), snag(Kind::Rock, 57.0, 2.2, 1.05),
    snag(Kind::Log, 64.0, 0.0, 1.05), snag(Kind::Rock, 70.5, -3.0, 0.9), snag(Kind::Rock, 74.0, 1.0, 0.95),
    snag(Kind::Rock, 81.0, -1.9, 0.8), snag(Kind::Rock, 89.5, 1.6, 0.9), snag(Kind::Whirl, 96.0, 1.7, 1.9),
    snag(Kind::Rock, 97.0, -3.0, 0.8), snag(Kind::Log, 104.0, 0.0, 1.05), snag(Kind::Rock, 111.0, -1.5, 0.9),
    snag(Kind::Rock, 112.0, 2.7, 0.75), snag(Kind::Log, 119.0, 0.0, 1.0), snag(Kind::Rock, 129.0, 0.3, 0.95),
    snag(Kind::Whirl, 136.0, -1.7, 1.8), snag(Kind::Rock, 138.0, 2.4, 0.85), snag(Kind::Rock, 144.0, -2.6, 0.8),
];

/// Radio del tronco.
const GIRTH: f32 = 0.42;

impl Snag {
    /// Sitio en el plano (x, d) en el segundo `t`.
    fn at(&self, t: f32) -> Vec2 {
        let sway = if self.kind == Kind::Log { (half(self.d) - self.r - 0.6) * (t * 0.8 + self.d).sin() } else { 0.0 };
        Vec2::new(bend(self.d) + self.off + sway, self.d)
    }

    /// Punto del estorbo más cercano a `p`, y su radio.
    fn nearest(&self, p: Vec2, t: f32) -> (Vec2, f32) {
        let c = self.at(t);
        match self.kind {
            Kind::Log => (Vec2::new(p.x.clamp(c.x - self.r, c.x + self.r), c.y), GIRTH),
            _ => (c, self.r),
        }
    }
}

// ---------------------------------------------------------------- La barca

#[derive(Clone, Copy, Debug, PartialEq)]
enum Bump {
    Rock(Vec2),
    Log(Vec2),
    Bank(Vec2),
    Whirl(Vec2),
}

/// La barca, sin escena. `at` es (x, metros recorridos) y `yaw` positivo mira a la derecha.
#[derive(Clone, Debug)]
struct Raft {
    at: Vec2,
    yaw: f32,
    spin: f32,
    v: f32,
    last: [f32; 2],
    /// Paladas a la par y golpes de toda la travesía.
    paired: u32,
    bumps: u32,
    sore: f32,
    /// Lo que resbala de lado tras un golpe, en m/s.
    slide: f32,
    dizzy: bool,
}

impl Default for Raft {
    fn default() -> Self {
        Self { at: Vec2::ZERO, yaw: 0.0, spin: 0.0, v: 0.0, last: [-9.0; 2], paired: 0, bumps: 0, sore: 0.0, slide: 0.0, dizzy: false }
    }
}

impl Raft {
    fn nose(&self) -> Vec2 {
        Vec2::new(self.yaw.sin(), self.yaw.cos())
    }

    /// Palada por el lado `side` (0 izquierda). `None` si el remo aún no ha vuelto; si no, si
    /// ha ido a la par con la del otro lado.
    fn stroke(&mut self, side: usize, t: f32) -> Option<bool> {
        if t - self.last[side] < RETURN {
            return None;
        }
        let both = t - self.last[1 - side] < SYNC;
        self.last[side] = t;
        // Remando solo por la izquierda, la barca se va a la derecha, y al revés.
        self.spin += KICK * SPIN_DRAG * if side == 0 { 1.0 } else { -1.0 };
        self.v += 0.4;
        if both {
            self.v += 0.42;
            self.paired += 1;
        }
        Some(both)
    }

    fn step(&mut self, t: f32, dt: f32) -> Vec<Bump> {
        let mut out = vec![];
        self.sore = (self.sore - dt).max(0.0);
        self.v *= (-0.55 * dt).exp();
        self.spin *= (-SPIN_DRAG * dt).exp();
        self.yaw += self.spin * dt;
        // La corriente va poniendo la barca a favor.
        let way = course(self.at.y);
        self.yaw += (way - self.yaw) * (1.0 - (-0.3 * dt).exp());
        self.yaw = self.yaw.clamp(way - 1.25, way + 1.25);
        let stream = Vec2::new(way.sin(), way.cos()) * flow(self.at.y);
        self.slide *= (-2.2 * dt).exp();
        self.at += (self.nose() * self.v + stream + Vec2::X * self.slide) * dt;
        let mut dizzy = false;
        for s in &SNAGS {
            if (s.d - self.at.y).abs() > 5.0 {
                continue;
            }
            if s.kind == Kind::Whirl {
                let d = s.at(t) - self.at;
                let k = 1.0 - d.length() / (s.r + 0.5);
                if k > 0.0 {
                    dizzy = true;
                    self.at += d * (1.3 * k * dt);
                    self.yaw += 1.5 * (0.35 + k) * dt;
                    self.v *= (-0.9 * dt).exp();
                    if !self.dizzy {
                        out.push(Bump::Whirl(s.at(t)));
                    }
                }
                continue;
            }
            for end in [0.95f32, -0.75] {
                let p = self.at + self.nose() * end;
                let (c, r) = s.nearest(p, t);
                let d = p - c;
                let gap = d.length() - r - HULL;
                if gap >= 0.0 {
                    continue;
                }
                let n = d.normalize_or(Vec2::NEG_Y);
                self.at -= n * gap;
                if self.sore <= 0.0 {
                    self.sore = 0.7;
                    self.bumps += 1;
                    self.v *= 0.4;
                    // El golpe la aparta por donde hay más río: nadie se queda atascado.
                    let side = if n.x.abs() > 0.75 { n.x.signum() } else if c.x > bend(s.d) { -1.0 } else { 1.0 };
                    self.slide = 2.6 * side;
                    self.spin = 0.7 * side * end.signum();
                    out.push(if s.kind == Kind::Log { Bump::Log(c + n * r) } else { Bump::Rock(c + n * r) });
                }
            }
        }
        self.dizzy = dizzy;
        let room = half(self.at.y) - 0.95;
        let off = self.at.x - bend(self.at.y);
        if off.abs() > room {
            self.at.x = bend(self.at.y) + room * off.signum();
            if (self.yaw - way) * off > 0.0 {
                self.yaw += (way - 0.15 * off.signum() - self.yaw) * (1.0 - (-5.0 * dt).exp());
            }
            self.v *= (-1.2 * dt).exp();
            if self.sore <= 0.0 {
                self.sore = 0.9;
                self.bumps += 1;
                self.v *= 0.6;
                out.push(Bump::Bank(Vec2::new(self.at.x + off.signum() * 0.9, self.at.y)));
            }
        }
        out
    }

    /// Rumbo que pondría un buen timonel: el pasillo más despejado de los próximos metros.
    fn heading(&self, t: f32) -> f32 {
        const AHEAD: f32 = 8.0;
        let d = self.at.y + AHEAD;
        let room = half(d) - 1.15;
        let pace = (self.v + flow(self.at.y)).max(1.5);
        let cost = |k: i32| {
            let off = k as f32 / 6.0 * room;
            let goal = Vec2::new(bend(d) + off, d);
            let mut c = 0.12 * off.abs() + 0.35 * ((goal.x - self.at.x) / AHEAD - course(self.at.y)).abs() * 3.0;
            for s in SNAGS.iter().filter(|s| s.d > self.at.y - 0.6 && s.d < d + 5.0) {
                // Primero, hasta el objetivo; después, siguiendo el cauce.
                let k = (s.d - self.at.y) / AHEAD;
                let x = if k < 1.0 { self.at.x + (goal.x - self.at.x) * k } else { bend(s.d) + off };
                let (c0, r) = s.nearest(Vec2::new(x, s.d), t + (s.d - self.at.y).max(0.0) / pace);
                let gap = (x - c0.x).abs() - r - HULL - if s.kind == Kind::Whirl { 0.0 } else { 0.25 };
                let near = 1.0 - 0.5 * (k / 1.7).clamp(0.0, 1.0);
                c += near * if gap < 0.0 { 3.0 - 2.0 * gap } else { (0.6 - gap).max(0.0) };
            }
            c
        };
        let best = (-6..=6).min_by(|a, b| cost(*a).total_cmp(&cost(*b))).unwrap_or(0);
        (bend(d) + best as f32 / 6.0 * room - self.at.x).atan2(AHEAD)
    }

    /// ¿Conviene remar por ese lado para poner la barca a rumbo `want`?
    fn wants(&self, side: usize, want: f32, slack: f32) -> bool {
        let err = self.yaw + self.spin / SPIN_DRAG - want;
        if side == 0 { err < slack } else { err > -slack }
    }

    fn done(&self) -> bool {
        self.at.y >= LENGTH
    }
}

/// Un remero de la CPU: lleva su compás, corrige el rumbo y sigue a su pareja si la oye remar.
#[derive(Clone, Debug, Default)]
struct Oarsman {
    next: f32,
    wobble: f32,
}

impl Oarsman {
    /// `mate`: última palada de una pareja de carne y hueso.
    fn row(&mut self, side: usize, raft: &Raft, mate: Option<f32>, t: f32, lv: Difficulty) -> bool {
        let period = by_level(lv, [0.72, 0.6, 0.5]);
        let want = raft.heading(t) + self.wobble;
        // Si la barca se tuerce hacia el otro lado, rema más aprisa.
        let err = (raft.yaw + raft.spin / SPIN_DRAG - want) * if side == 0 { -1.0 } else { 1.0 };
        let rush = err > 0.26 && t - raft.last[side] > by_level(lv, [0.5, 0.4, 0.33]);
        if t < self.next && !rush {
            // Si la pareja acaba de remar, se apunta enseguida para ir a la par.
            let join = mate.is_some_and(|m| t - m > 0.05 && t - m < 0.2 && raft.last[side] < m - 0.05);
            if !join {
                return false;
            }
        }
        if t - raft.last[side] < RETURN || !raft.wants(side, want, by_level(lv, [0.2, 0.17, 0.15])) {
            return false;
        }
        self.next = if mate.is_some() { t + period * 1.25 } else { ((t / period).floor() + 1.0) * period + gauss(0.06, by_level(lv, [0.09, 0.06, 0.03])).max(0.0) };
        self.wobble = gauss(0.0, by_level(lv, [0.16, 0.1, 0.05]));
        true
    }
}

// ---------------------------------------------------------------- Escena

/// El recorrido se reparte a los dos lados del origen: el agua es más viva cerca del centro.
const START: f32 = LENGTH / 2.0;

/// Punto del mundo a `d` metros, `x` del plano del río y `h` sobre el agua.
fn spot(p: Vec2, h: f32) -> Vec3 {
    Vec3::new(p.x, level(p.y) + h, START - p.y)
}

#[derive(Resource)]
struct River {
    raft: Raft,
    crew: [Oarsman; 2],
    hull: Entity,
    oars: [Entity; 2],
    wake: Entity,
    logs: Vec<(usize, Entity)>,
    ended: Option<(f32, bool)>,
    cheer: f32,
}

/// Punto de la barra de progreso.
#[derive(Component)]
struct Dot;

pub fn plugin(app: &mut App) {
    install(app, MinigameId::CoopRiverBoat, setup, play);
}

/// Barca ancha de madera con proa de pato, mirando hacia −Z.
fn boat() -> Geo {
    let mut g = Geo::new();
    let long = 1.95;
    let shell = |inner: f32| move |u: f32, v: f32| {
        let z = (u * 2.0 - 1.0) * long;
        let k = (z / long).abs();
        // La popa es más roma que la proa.
        let w = (0.98 - inner) * (1.0 - k.powi(if z > 0.0 { 9 } else { 3 })).max(0.0).sqrt() + 0.03;
        let a = (v - 0.5) * PI;
        Vec3::new(a.sin() * w, 0.5 + 0.34 * k.powi(3) - a.cos().max(0.0).powf(0.7) * (0.5 - inner), z)
    };
    g.tex(Tex::Wood).surface(30, 14, false, |u, v| shell(0.0)(1.0 - u, v), |p, _| if p.y > 0.42 { CREAM } else if p.y > 0.27 { hex(0x1fa7a0) } else { hex(0x16807e) });
    g.surface(30, 14, false, shell(0.08), |_, _| hex(0xc48a52));
    for s in [-1.0f32, 1.0] {
        let edge: Vec<Vec3> = (1..=25).map(|k| shell(0.03)(k as f32 / 26.0, if s < 0.0 { 0.0 } else { 1.0 }) + Vec3::Y * 0.02).collect();
        g.tex(Tex::Wood).tube(&edge, 0.055, hex(0xf6b73c));
        // Escálamos donde se apoyan los remos.
        g.tex(Tex::Metal).torus_oriented(Vec3::new(s * 0.98, 0.66, 0.42), Quat::from_rotation_x(PI / 2.0), 0.1, 0.03, hex(0xc9a24a));
        g.tex(Tex::Cloth).torus_oriented(Vec3::new(s * 0.99, 0.36, -0.75), Quat::from_rotation_z(PI / 2.0), 0.22, 0.075, hex(0xf0434c));
    }
    for z in [-0.95f32, -0.05, 1.05] {
        g.tex(Tex::Wood).rounded_box(Vec3::new(0.0, 0.4, z), Vec3::new(0.86, 0.045, 0.2), 0.03, OAK);
    }
    // El pato: cuello, cabeza, pico y ojos.
    let (yellow, beak) = (hex(0xffd02e), hex(0xff8a2a));
    g.tex(Tex::Plain).tube_tapered(&[Vec3::new(0.0, 0.62, -1.7), Vec3::new(0.0, 1.0, -1.98), Vec3::new(0.0, 1.32, -1.92)], |t| 0.27 - 0.1 * t, yellow);
    g.ellipsoid(Vec3::new(0.0, 1.5, -1.98), Vec3::new(0.32, 0.3, 0.34), yellow);
    g.ellipsoid(Vec3::new(0.0, 1.43, -2.34), Vec3::new(0.2, 0.06, 0.2), beak).ellipsoid(Vec3::new(0.0, 1.39, -2.3), Vec3::new(0.16, 0.05, 0.16), darken(beak, 0.15));
    for s in [-1.0f32, 1.0] {
        g.ball(Vec3::new(s * 0.2, 1.6, -2.2), 0.075, Color::WHITE).ball(Vec3::new(s * 0.22, 1.61, -2.25), 0.045, COAL);
        g.ellipsoid(Vec3::new(s * 0.82, 0.58, -1.05), Vec3::new(0.1, 0.24, 0.42), yellow);
    }
    for k in 0..3 {
        g.capsule(Vec3::new(0.0, 1.74, -1.92), Vec3::new((k as f32 - 1.0) * 0.12, 1.96, -1.78), 0.045, 0.02, yellow);
    }
    // Salvavidas y farolillo a popa.
    g.append(&flag(hex(0xf0434c), 1.15), put(0.0, 0.62, 1.8, -PI / 2.0, 0.85));
    g
}

/// Remo con el escálamo en el origen y la pala hacia +X.
fn oar(c: Color) -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Wood).capsule(Vec3::X * -0.62, Vec3::X * 1.35, 0.042, 0.042, OAK);
    g.rounded_box(Vec3::X * 1.72, Vec3::new(0.42, 0.03, 0.17), 0.03, c).rounded_box(Vec3::X * 2.02, Vec3::new(0.07, 0.034, 0.172), 0.03, CREAM);
    g.tex(Tex::Cloth).capsule(Vec3::X * -0.66, Vec3::X * -0.36, 0.058, 0.058, c);
    g
}

/// Remo del lado `side` en el momento `q` de la palada: hasta la mitad tira por el agua y luego
/// vuelve por el aire.
fn oar_pose(side: usize, q: f32) -> Transform {
    let way = side as f32 * 2.0 - 1.0;
    let sweep = 0.62 * (q * TAU).cos();
    let dip = -0.13 - 0.2 * (q * TAU).sin().max(-0.35);
    let yaw = if side == 0 { PI - sweep } else { sweep };
    Transform::from_xyz(way * 0.98, 0.7, 0.42).with_rotation(Quat::from_rotation_y(yaw) * Quat::from_rotation_z(dip))
}

fn raft_pose(r: &Raft, t: f32) -> Transform {
    let d = r.at.y;
    let slope = ((level(d - 1.2) - level(d + 1.2)) / 2.4).atan();
    let chop = 0.03 + 0.05 * rapid(d);
    Transform::from_translation(spot(r.at, -0.2 + 0.05 * (t * 2.3).sin()))
        .with_rotation(Quat::from_rotation_y(-r.yaw) * Quat::from_rotation_x(-slope + chop * (t * 3.1).sin()) * Quat::from_rotation_z(chop * (t * 2.2).cos() - 0.1 * r.spin))
}

fn seat(side: usize) -> Vec3 {
    Vec3::new(side as f32 * 0.92 - 0.46, 0.13, -0.02)
}

/// Espiral de espuma de radio 1.
fn whirlpool() -> Geo {
    let mut g = Geo::new();
    for arm in 0..4 {
        let a0 = arm as f32 * PI / 2.0;
        g.surface(2, 30, false, |u, v| {
            let r = 0.1 + 0.9 * v;
            let a = a0 + 3.6 * (1.0 - v) + (u - 0.5) * (0.34 + 0.25 * v);
            Vec3::new(a.cos() * r, 0.05 - 0.2 * (1.0 - r), -a.sin() * r)
        }, |p, _| Color::WHITE.with_alpha(0.85 * (1.0 - 0.75 * p.xz().length()).max(0.12)));
    }
    g.surface(36, 6, true, |u, v| {
        let r = 1.0 - v;
        Vec3::from(((-u * TAU).cos() * r, 0.03 - 0.22 * (1.0 - r), (-u * TAU).sin() * r))
    }, |p, _| hex(0x0b5a80).with_alpha(0.55 * (1.0 - p.xz().length())));
    g
}

/// Estela en uve, desde la popa hacia +Z.
fn wake() -> Geo {
    let mut g = Geo::new();
    for s in [-1.0f32, 1.0] {
        g.surface(3, 14, false, |u, v| {
            let (u, v) = (if s > 0.0 { u } else { 1.0 - u }, 1.0 - v);
            Vec3::new(s * (0.75 + 1.5 * v + (u - 0.5) * (0.22 + 0.5 * v)), 0.02, -1.0 + 5.2 * v)
        }, |p, _| Color::WHITE.with_alpha(0.62 * (1.0 - (p.z + 1.0) / 5.2).max(0.0)));
    }
    g
}

fn foam(kit: &mut Kit) -> Handle<StandardMaterial> {
    kit.material("espuma", Color::WHITE, |_| StandardMaterial { unlit: true, alpha_mode: AlphaMode::Blend, cull_mode: None, ..default() })
}

/// Una pieza repetida del bosque: comparte malla con todas sus hermanas.
fn plant(kit: &mut Kit, name: &'static str, kind: usize, make: impl FnOnce() -> Geo, at: Transform) -> Entity {
    let mesh = kit.cached_kind(name, kind, make);
    let m = kit.mats.toy.clone();
    kit.commands.spawn((Mesh3d(mesh), MeshMaterial3d(m), at)).id()
}

/// Altura de la orilla a `e` metros del agua.
fn shore(d: f32, side: f32, e: f32) -> f32 {
    // Entre los dos últimos rápidos el río se encajona en un cañón.
    let gorge = smooth(92.0, 100.0, d) * smooth(134.0, 124.0, d);
    let hill = 0.055 * e + 0.5 * smooth(2.0, 9.0, e) * (1.0 + (d * 0.13 + side).sin()) + 2.6 * smooth(9.0, 26.0, e);
    -0.75 + 1.25 * smooth(0.0, 1.7, e) + hill + gorge * (3.4 + 0.7 * (d * 0.5).sin()) * smooth(0.7, 2.4, e)
}

/// De la salida (algo antes) a la meta (algo después).
const REACH: [f32; 2] = [-24.0, LENGTH + 40.0];

fn scenery(kit: &mut Kit) -> Vec<Entity> {
    let mut kids = vec![];
    // Orillas: el mismo terreno por capas de la isla.
    for s in [-1.0f32, 1.0] {
        let mut g = Geo::new();
        g.surface(230, 22, false, |u, v| {
            let d = REACH[0] + (REACH[1] - REACH[0]) * if s > 0.0 { 1.0 - u } else { u };
            let e = v * v * 40.0 - 0.5;
            let wiggle = 0.3 * (d * 0.9 + s).sin() * smooth(4.0, 0.5, e.abs());
            Vec3::new(bend(d) + s * (half(d) + e + wiggle), level(d) + shore(d, s, e.max(0.0)), START - d)
        }, |_, _| Color::WHITE);
        g.weigh(|p, n| {
            let d = START - p.z;
            let e = (p.x - bend(d)).abs() - half(d);
            Vec4::new(smooth(1.9, 1.0, e) * smooth(0.6, 0.85, n.y), 0.0, 0.35 * smooth(0.95, 0.6, n.y), 0.5 + 0.5 * (d * 0.21 + e * 0.4).sin())
        });
        // Sin senda y, lejos del agua, con la hierba más oscura de la espesura.
        g.map_uv(|p| Vec2::new(0.0, 0.45 * smooth(2.0, 12.0, (p.x - bend(START - p.z)).abs() - half(START - p.z))));
        let m = kit.mats.terrain.clone();
        kids.push(kit.geo(g, &m, Transform::IDENTITY));
    }
    // El agua corre de verdad río abajo; espuma en los rápidos, las orillas y las rocas.
    let mut w = Geo::new();
    w.surface(30, 420, false, |u, v| {
        let d = REACH[1] + (REACH[0] - REACH[1]) * (1.0 - v);
        let off = (u * 2.0 - 1.0) * (half(d) + 0.7);
        let chop = rapid(d) * (0.16 * (d * 2.1 + off).sin() + 0.12 * (off * 2.3 - d).cos());
        Vec3::new(bend(d) + off, level(d) - 0.05 + chop, START - d)
    }, |_, _| Color::WHITE);
    w.map_uv(|p| Vec2::new(p.x - bend(START - p.z), p.z));
    w.weigh(|p, _| {
        let d = START - p.z;
        let off = p.x - bend(d);
        let rough = rapid(d) * (0.62 + 0.38 * (off * 2.7 + (d * 0.8).sin() * 2.0).sin());
        let rock = SNAGS.iter().filter(|s| s.kind == Kind::Rock).map(|s| {
            let q = Vec2::new(off - s.off, (d - s.d) * if d > s.d { 0.45 } else { 1.0 });
            1.0 - smooth(0.1, 0.75, q.length() - s.r)
        }).fold(0.0, f32::max);
        let bank = off.abs() / (half(d) + 0.15);
        let deep = 0.12 + 0.88 * smooth(1.0, 0.45, bank) * (1.0 - 0.35 * rough);
        Vec4::new(0.08 + 0.62 * rough.max(0.55 * rock), smooth(0.87, 1.08, bank).max(0.9 * rock), deep, 1.0)
    });
    let flowing = kit.mats.waterfall.clone();
    kids.push(kit.geo(w, &flowing, Transform::IDENTITY));

    kids.push(kit.scenery("río: orillas", 0, || {
        let mut g = Geo::new();
        for (k, s) in SNAGS.iter().enumerate() {
            let c = s.at(0.0);
            match s.kind {
                Kind::Rock => {
                    let r = s.r / 0.42;
                    g.append(&props::rock(mix(hex(0x8d8a86), hex(0xb5ab9c), dice(k)), k as f32), Transform::from_translation(spot(c, 0.05)).with_rotation(Quat::from_rotation_y(k as f32)).with_scale(Vec3::new(r, r * 1.15, r)));
                    g.append(&props::rock(hex(0x9a948a), k as f32 + 3.0), Transform::from_translation(spot(c + Vec2::new(s.r * 0.8, 0.5), -0.1)).with_scale(Vec3::splat(r * 0.5)));
                    g.tex(Tex::Grass).ellipsoid(spot(c, 0.33 * r), Vec3::new(s.r * 0.6, 0.12, s.r * 0.55), hex(0x7cc552));
                }
                Kind::Whirl | Kind::Log => {}
            }
        }
        // Juncos y nenúfares junto al agua.
        for k in 0..70usize {
            let s = if k % 2 == 0 { -1.0f32 } else { 1.0 };
            let d = -14.0 + k as f32 * 2.5;
            if rapid(d) > 0.1 {
                continue;
            }
            for j in 0..4 {
                let at = spot(Vec2::new(bend(d) + s * (half(d) + 0.12 + 0.3 * dice(k + j)), d + 0.28 * j as f32), -0.2);
                let top = at + Vec3::new(0.12 * (j as f32 - 1.5), 1.0 + 0.5 * dice(k * 3 + j), 0.0);
                g.tex(Tex::Leaf).capsule(at, top, 0.028, 0.014, hex(0x5a9a44));
                if j % 2 == 0 {
                    g.tex(Tex::Velvet).capsule(top - Vec3::Y * 0.24, top, 0.05, 0.05, hex(0x8a5a34));
                }
            }
            if k % 4 == 1 {
                for j in 0..3 {
                    let at = spot(Vec2::new(bend(d) + s * (half(d) - 0.75 - 0.35 * j as f32), d + 0.55 * (j % 2) as f32), 0.0);
                    g.tex(Tex::Leaf).cylinder(at, 0.27 + 0.07 * dice(k + j), 0.03, 0.01, hex(0x58ad4a));
                }
                let at = spot(Vec2::new(bend(d) + s * (half(d) - 0.95), d + 0.3), 0.05);
                for p in 0..6 {
                    let a = p as f32 * TAU / 6.0;
                    g.tex(Tex::Plain).ellipsoid_res(at + Vec3::new(a.cos() * 0.09, 0.05, a.sin() * 0.09), Vec3::new(0.07, 0.05, 0.07), hex(0xff9ac6), 8, 6);
                }
            }
        }
        canyon(&mut g);
        posts(&mut g);
        hills(&mut g, Tex::Grass, 2.0, START - REACH[1] - 6.0, hex(0x64b45e));
        g
    }));
    for s in SNAGS.iter().filter(|s| s.kind == Kind::Whirl) {
        let c = s.at(0.0);
        let m = foam(kit);
        let hub = kit.root(Transform::from_translation(spot(c, 0.06)).with_scale(Vec3::new(s.r * 1.15, 1.0, s.r * 1.15)));
        let e = kit.geo(whirlpool(), &m, Transform::IDENTITY);
        kit.commands.entity(e).insert((Spin(Vec3::Y * -2.6), NotShadowCaster));
        kit.adopt(hub, &[e]);
        kids.push(hub);
    }
    // Vegetación de las dos orillas, espesa hasta donde alcanza la vista.
    let shades = [hex(0x3f9d48), hex(0x5cb44a), hex(0x8ccb4c), hex(0x2f8a58)];
    for k in 0..190usize {
        let s = if k % 2 == 0 { -1.0f32 } else { 1.0 };
        let d = REACH[0] + 6.0 + (k / 2) as f32 * 2.12 + 1.2 * dice(k);
        let deep = [2.7, 6.5, 11.5][k / 2 % 3];
        let e = deep + 3.4 * dice(k + 40);
        // La salida y la meta, con hueco para el público.
        if (d < 9.0 && e < 7.0) || ((LENGTH - 9.0..LENGTH + 9.0).contains(&d) && e < 9.0) {
            continue;
        }
        let at = |y: f32, size: f32| Transform::from_translation(Vec3::new(bend(d) + s * (half(d) + e), level(d) + shore(d, s, e) + y, START - d)).with_rotation(Quat::from_rotation_y(k as f32)).with_scale(Vec3::splat(size));
        let size = 2.0 + 1.1 * dice(k + 90);
        kids.push(match k % 7 {
            0 | 3 => plant(kit, "palmera-rio", k % 3, || props::palm([-0.35, 0.15, 0.45][k % 3]), at(-0.1, size * 1.15)),
            5 => plant(kit, "pino-rio", 0, || props::pine(hex(0x2f8a5a), 2.0), at(-0.1, size * 1.2)),
            c => plant(kit, "arbol-rio", c % 4, || props::tree(shades[c % 4], c as f32), at(-0.1, size)),
        });
        if k % 3 != 1 {
            let near = Vec3::new(bend(d) + s * (half(d) + 1.5 + 1.3 * dice(k + 7)), 0.0, START - d - 0.9);
            let y = level(d) + shore(d, s, (near.x - bend(d)).abs() - half(d));
            let c = k % 4;
            let bush = Transform::from_translation(near.with_y(y - 0.05)).with_rotation(Quat::from_rotation_y(k as f32)).with_scale(Vec3::splat(1.9 + dice(k)));
            kids.push(if k % 5 < 3 { plant(kit, "arbusto-rio", c, || props::bush(shades[c], c as f32), bush) } else { plant(kit, "flores-rio", c, || props::flowers([hex(0xff6fa5), hex(0xffd23a), hex(0xff8a3a), Color::WHITE][c], c as f32), bush) });
        }
    }
    gorge(kit, &mut kids);
    landmarks(kit, &mut kids);
    kids.extend(crate::sky::spawn(kit, hex(0xe6f8e8), hex(0x46b4ee)));
    kids
}

/// Cañón: peñascos, dos cascadas que caen al río y un puente colgante.
fn canyon(g: &mut Geo) {
    for k in 0..34usize {
        let s = if k % 2 == 0 { -1.0f32 } else { 1.0 };
        let d = 97.0 + (k / 2) as f32 * 2.0;
        let e = 1.6 + 1.1 * dice(k);
        let y = level(d) + 0.6 + 1.9 * dice(k + 5);
        g.append(&props::rock(mix(hex(0x9d8f7f), hex(0xc9b79c), dice(k + 9)), k as f32), Transform::from_xyz(bend(d) + s * (half(d) + e), y, START - d).with_rotation(Quat::from_rotation_y(k as f32)).with_scale(Vec3::new(3.4, 5.4, 3.6)));
    }
    let d = 108.0;
    let (l, r) = (bend(d) - half(d) - 2.2, bend(d) + half(d) + 2.2);
    let y = |k: f32| level(d) + 5.1 - 1.1 * 4.0 * k * (1.0 - k);
    for k in 0..26 {
        let q = (k as f32 + 0.5) / 26.0;
        g.tex(Tex::Wood).block(Vec3::new(l + (r - l) * q, y(q), START - d), Vec3::new(0.2, 0.05, 0.75), mix(OAK, WALNUT, dice(k)));
    }
    for z in [-0.75f32, 0.75] {
        for (up, thick) in [(0.05, 0.045), (0.95, 0.05)] {
            let line: Vec<Vec3> = (0..=16).map(|k| { let q = k as f32 / 16.0; Vec3::new(l + (r - l) * q, y(q) + up, START - d + z) }).collect();
            g.tex(Tex::Cloth).tube(&line, thick, hex(0xd9bd86));
        }
        for k in 0..=8 {
            let q = k as f32 / 8.0;
            let p = Vec3::new(l + (r - l) * q, y(q), START - d + z);
            g.capsule(p, p + Vec3::Y * 0.95, 0.025, 0.025, hex(0xd9bd86));
        }
    }
}

/// Las dos cascadas del desfiladero, con su espuma.
fn gorge(kit: &mut Kit, kids: &mut Vec<Entity>) {
    let fall = kit.mats.waterfall.clone();
    for (d, s) in [(101.0f32, 1.0f32), (115.0, -1.0)] {
        let (x, y) = (bend(d) + s * (half(d) - 0.15), level(d));
        let mut w = Geo::new();
        w.surface(10, 18, false, |u, v| {
            let z = START - d + (u - 0.5) * 2.6 * -s;
            Vec3::new(x + s * (0.1 + 1.5 * v * v), y - 0.1 + 5.2 * v, z)
        }, |_, _| Color::WHITE);
        w.weigh(|_, _| Vec4::new(0.72, 0.2, 0.0, 1.0));
        w.map_uv(|p| Vec2::new(p.z, p.y));
        kids.push(kit.geo(w, &fall, Transform::IDENTITY));
        for k in 0..5 {
            let mesh = kit.ball();
            let m = kit.paint(hex(0xf4fcff), false);
            let at = Vec3::new(x - s * 0.1, y + 0.05, START - d - 1.2 + 0.6 * k as f32);
            kids.push(kit.commands.spawn((Mesh3d(mesh), MeshMaterial3d(m), Transform::from_translation(at).with_scale(Vec3::splat(0.4)), Bob { base: at, amp: 0.14, speed: 4.0, phase: k as f32 * 1.7 }, NotShadowCaster)).id());
        }
    }
}

/// Embarcadero, arco de meta, gradas y fauna.
fn posts(g: &mut Geo) {
    let bank = |d: f32, s: f32, e: f32| Vec3::new(bend(d) + s * (half(d) + e), level(d) + shore(d, s, e), START - d);
    // Salida: muelle, caseta de alquiler y banderines de orilla a orilla.
    for k in 0..14 {
        g.tex(Tex::Wood).block(spot(Vec2::new(-half(0.0) + 0.55, -3.0 + k as f32 * 0.5), 0.32), Vec3::new(1.0, 0.05, 0.22), mix(OAK, WALNUT, dice(k)));
        if k % 4 == 0 {
            g.capsule(spot(Vec2::new(-half(0.0) + 1.5, -3.0 + k as f32 * 0.5), -0.8), spot(Vec2::new(-half(0.0) + 1.5, -3.0 + k as f32 * 0.5), 0.9), 0.09, 0.08, WALNUT);
        }
    }
    let hut = bank(3.5, -1.0, 4.6);
    g.append(&house(3.4, 2.7, hex(0x7fd0c4), 3), Transform::from_translation(hut - Vec3::Y * 0.15).with_rotation(Quat::from_rotation_y(1.0)));
    for s in [-1.0f32, 1.0] {
        g.append(&stand(5.0, 3, 33 + s as usize), Transform::from_translation(bank(1.5, 1.0, 4.0 + 0.5 * s)).with_rotation(Quat::from_rotation_y(-1.2)));
        let p = bank(9.0, s, 0.9);
        g.tex(Tex::Wood).capsule(p, p + Vec3::Y * 5.5, 0.11, 0.09, WALNUT);
    }
    bunting(g, bank(9.0, -1.0, 0.9) + Vec3::Y * 5.4, bank(9.0, 1.0, 0.9) + Vec3::Y * 5.4, 0.6);
    // Meta: arco de globos, pancarta a cuadros, gradas y farolillos.
    let end = spot(Vec2::new(0.0, LENGTH), 0.0);
    g.append(&finish_arch(2.0 * half(LENGTH) + 1.0, 5.6), Transform::from_translation(end + Vec3::Y * 0.2));
    checkers(g, end + Vec3::new(0.0, 0.02, 0.0), 16, 2, 0.55);
    for s in [-1.0f32, 1.0] {
        for d in [LENGTH - 6.0, LENGTH + 1.0] {
            g.append(&stand(6.0, 4, 77 + d as usize), Transform::from_translation(bank(d, s, 3.6) - Vec3::Y * 0.2).with_rotation(Quat::from_rotation_y(-s * 1.15)));
        }
        string_lights(g, bank(LENGTH - 12.0, s, 1.0) + Vec3::Y * 3.2, end + Vec3::new(s * (half(LENGTH) + 0.5), 3.4, 0.0), 0.8);
    }
    // Un par de tótems de piedra vigilan los rápidos.
    for (k, (d, s)) in [(35.0f32, -1.0f32), (36.0, 1.0), (80.0, -1.0), (79.0, 1.0)].into_iter().enumerate() {
        let p = bank(d, s, 1.7) - Vec3::Y * 0.15;
        let c = hex(0xb7b0a2);
        for j in 0..3 {
            let y = 0.55 + 1.05 * j as f32;
            let w = 0.72 - 0.09 * j as f32;
            g.tex(Tex::Masonry).rounded_box(p + Vec3::Y * y, Vec3::new(w, 0.52, w * 0.85), 0.14, if j == 1 { lighten(c, 0.15) } else { c });
            for e in [-1.0f32, 1.0] {
                g.tex(Tex::Plain).ball(p + Vec3::new(e * w * 0.42, y + 0.14, w * 0.85), 0.13, CREAM).ball(p + Vec3::new(e * w * 0.42, y + 0.14, w * 0.85 + 0.09), 0.07, COAL);
            }
            g.rounded_box(p + Vec3::new(0.0, y - 0.22, w * 0.85), Vec3::new(w * 0.5, 0.07, 0.06), 0.03, [hex(0xf0434c), hex(0x2f7bf0), hex(0xf6b21b)][(j + k) % 3]);
        }
    }
}

/// La fauna del río.
fn landmarks(kit: &mut Kit, kids: &mut Vec<Entity>) {
    let bank = |d: f32, s: f32, e: f32| Vec3::new(bend(d) + s * (half(d) + e), level(d) + shore(d, s, e), START - d);
    // Flamencos en los remansos.
    for (k, (d, s)) in [(16.0f32, 1.0f32), (17.2, 1.0), (31.0, -1.0), (54.0, 1.0), (55.3, 1.0), (56.0, 1.0), (72.0, -1.0), (92.0, 1.0)].into_iter().enumerate() {
        let at = Transform::from_translation(bank(d, s, 0.25)).with_rotation(Quat::from_rotation_y(-s * 1.4 + 0.5 * dice(k))).with_scale(Vec3::splat(1.15 + 0.3 * dice(k)));
        let e = plant(kit, "flamenco", 0, flamingo, at);
        kit.commands.entity(e).insert(Sway { base: at.rotation, axis: Vec3::X, amp: 0.07, speed: 1.3, phase: k as f32 });
        kids.push(e);
    }
    // Una familia de patos cruza por delante y unos guacamayos van y vienen.
    for k in 0..4usize {
        let d = [24.0, 24.9, 25.6, 26.3][k];
        let p = spot(Vec2::new(bend(d) - 3.2 + 0.25 * k as f32, d), 0.02);
        let at = Transform::from_translation(p).with_scale(Vec3::splat(if k == 0 { 1.0 } else { 0.55 })).with_rotation(Quat::from_rotation_y(-0.4));
        let e = plant(kit, "patito", 0, duck, at);
        kit.commands.entity(e).insert(Bob { base: p, amp: 0.05, speed: 2.4, phase: k as f32 });
        kids.push(e);
    }
    for k in 0..9usize {
        let d = 12.0 + 16.0 * k as f32;
        let v = if k % 2 == 0 { 2.4 } else { -2.1 };
        let at = Vec3::new(-14.0 + 5.0 * (k % 5) as f32, level(d) + 5.2 + 1.8 * dice(k), START - d);
        let hub = kit.root(Transform::from_translation(at).with_rotation(Quat::from_rotation_y(if v > 0.0 { 0.0 } else { PI })));
        kit.commands.entity(hub).insert(Cross { velocity: Vec3::X * v, limit: 20.0 });
        for w in [-1.0f32, 1.0] {
            let e = plant(kit, "guacamayo", k % 3 * 2 + (w > 0.0) as usize, || macaw([hex(0xf0434c), hex(0x2f8bf0), hex(0xffc92e)][k % 3], w), Transform::IDENTITY);
            kit.commands.entity(e).insert(Sway { base: Quat::IDENTITY, axis: Vec3::X, amp: 0.55, speed: 9.0, phase: if w > 0.0 { 0.0 } else { PI } + k as f32 });
            kit.adopt(hub, &[e]);
        }
        kids.push(hub);
    }
}

fn flamingo() -> Geo {
    let mut g = Geo::new();
    let c = hex(0xff8fb0);
    g.tex(Tex::Plain).ellipsoid(Vec3::new(0.0, 1.0, -0.05), Vec3::new(0.2, 0.2, 0.33), c).ellipsoid(Vec3::new(0.0, 1.04, -0.3), Vec3::new(0.12, 0.1, 0.18), hex(0xff6a96));
    g.tube_tapered(&[Vec3::new(0.0, 1.08, 0.2), Vec3::new(0.0, 1.35, 0.42), Vec3::new(0.0, 1.62, 0.28), Vec3::new(0.0, 1.8, 0.34)], |t| 0.075 - 0.025 * t, c);
    g.ellipsoid(Vec3::new(0.0, 1.84, 0.4), Vec3::new(0.085, 0.085, 0.11), c).capsule(Vec3::new(0.0, 1.82, 0.5), Vec3::new(0.0, 1.71, 0.59), 0.04, 0.022, COAL);
    g.capsule(Vec3::new(0.04, 0.9, 0.0), Vec3::new(0.04, -0.3, 0.0), 0.022, 0.018, hex(0xf07a90));
    g.capsule(Vec3::new(-0.04, 0.9, 0.0), Vec3::new(-0.05, 0.55, 0.16), 0.022, 0.02, hex(0xf07a90)).capsule(Vec3::new(-0.05, 0.55, 0.16), Vec3::new(-0.02, 0.5, -0.12), 0.02, 0.018, hex(0xf07a90));
    g
}

fn duck() -> Geo {
    let mut g = Geo::new();
    let c = hex(0xffe25a);
    g.tex(Tex::Plain).ellipsoid(Vec3::new(0.0, 0.14, 0.0), Vec3::new(0.24, 0.2, 0.34), c).ellipsoid(Vec3::new(0.0, 0.26, -0.32), Vec3::new(0.1, 0.08, 0.12), c);
    g.sphere(Vec3::new(0.0, 0.48, 0.24), 0.17, c).ellipsoid(Vec3::new(0.0, 0.44, 0.43), Vec3::new(0.09, 0.035, 0.09), hex(0xff8a2a));
    for s in [-1.0f32, 1.0] {
        g.ball(Vec3::new(s * 0.09, 0.53, 0.37), 0.03, COAL);
    }
    g
}

/// Media pájara, con su ala, volando hacia +X: las dos mitades aletean por separado.
fn macaw(c: Color, side: f32) -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Plain).ellipsoid(Vec3::new(0.0, 0.0, side * 0.03), Vec3::new(0.34, 0.12, 0.09), c).ball(Vec3::new(0.34, 0.07, side * 0.02), 0.11, c);
    g.capsule(Vec3::new(0.43, 0.06, 0.0), Vec3::new(0.5, -0.02, 0.0), 0.05, 0.02, COAL);
    g.capsule(Vec3::new(-0.3, 0.0, 0.0), Vec3::new(-0.85, -0.06, side * 0.05), 0.06, 0.02, hex(0x2f7bf0));
    g.ellipsoid(Vec3::new(0.02, 0.03, side * 0.4), Vec3::new(0.2, 0.025, 0.36), c).ellipsoid(Vec3::new(-0.06, 0.03, side * 0.62), Vec3::new(0.16, 0.022, 0.24), hex(0xffd23a));
    g
}

fn log_geo(half: f32) -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Bark).capsule(Vec3::X * -half, Vec3::X * half, GIRTH, GIRTH * 0.92, hex(0x9a6a42));
    for s in [-1.0f32, 1.0] {
        g.append(Geo::new().tex(Tex::Wood).cylinder(Vec3::ZERO, GIRTH * 0.8, 0.12, 0.02, hex(0xe8c088)), Transform::from_xyz(s * (half + 0.28), 0.0, 0.0).with_rotation(Quat::from_rotation_z(-s * PI / 2.0)));
    }
    g.tex(Tex::Bark).capsule(Vec3::new(0.3, 0.3, 0.0), Vec3::new(0.55, 0.8, 0.1), 0.09, 0.05, hex(0x8a5a38));
    g.tex(Tex::Leaf).ellipsoid(Vec3::new(0.6, 0.86, 0.1), Vec3::new(0.2, 0.1, 0.16), hex(0x6cbf4a));
    g.tex(Tex::Grass).ellipsoid(Vec3::new(-0.4, 0.36, 0.0), Vec3::new(0.55, 0.12, 0.3), hex(0x7cc552));
    g
}

fn crew(kit: &mut Kit, colors: [Color; 2]) -> (Entity, [Entity; 2]) {
    let hull = kit.toy(boat(), Transform::IDENTITY);
    let oars = [0, 1].map(|s| kit.toy(oar(colors[s]), oar_pose(s, 0.0)));
    kit.adopt(hull, &oars);
    (hull, oars)
}

fn setup(mut kit: Kit, session: Res<Session>, mut rig: ResMut<CameraRig>) {
    let root = scene_root(&mut kit);
    let mut kids = scenery(&mut kit);
    let raft = Raft::default();
    let (hull, oars) = crew(&mut kit, [PLAYER_COLORS[0], PLAYER_COLORS[1]]);
    let pose = raft_pose(&raft, 0.0);
    kit.commands.entity(hull).insert(pose);
    kids.push(hull);
    for i in 0..session.len() {
        let e = player(&mut kit, &session, i, pose * put(seat(i).x, seat(i).y, seat(i).z, 0.0, 0.84), Anim::Sit);
        name_over(&mut kit, e, i, &session, 1.85);
        kids.push(e);
    }
    let m = foam(&mut kit);
    let wake = kit.geo(wake(), &m, Transform::from_scale(HIDDEN));
    kit.commands.entity(wake).insert(NotShadowCaster);
    kids.push(wake);
    let mut logs = vec![];
    for (k, s) in SNAGS.iter().enumerate().filter(|(_, s)| s.kind == Kind::Log) {
        let e = kit.toy(log_geo(s.r - 0.2), Transform::from_translation(spot(s.at(0.0), 0.05)));
        logs.push((k, e));
        kids.push(e);
    }
    kit.adopt(root, &kids);
    let (eye, look) = view(&raft);
    rig.cut_to(eye, look, 0.72);
    kit.commands.insert_resource(River { raft, crew: default(), hull, oars, wake, logs, ended: None, cheer: 0.0 });
    // El río entero, de un vistazo.
    let bar = canvas(&mut kit.commands, 7, |p| {
        p.spawn((Node { border: UiRect::all(px(2.0)), border_radius: BorderRadius::all(px(9.0)), ..at_bar(0.0, 1.0) }, BackgroundColor(alpha(NIGHT, 0.6)), BorderColor::all(alpha(Color::WHITE, 0.45)))).with_children(|p| {
            for r in RAPIDS {
                p.spawn((Node { border_radius: BorderRadius::all(px(6.0)), ..at(r / LENGTH * BAR - 2.0, 2.0, 11.0 / LENGTH * BAR, 10.0) }, BackgroundColor(hex(0xbfeaff))));
            }
            p.spawn((Node { border: UiRect::all(px(4.0)), border_radius: BorderRadius::MAX, ..at(-14.0, -9.0, 30.0, 30.0) }, BackgroundColor(hex(0xffd02e)), BorderColor::all(Color::WHITE), Dot));
        });
    });
    kit.commands.entity(bar).insert((SceneRoot, DespawnOnExit(Screen::Minigame)));
}

const BAR: f32 = 460.0;

fn at_bar(from: f32, to: f32) -> Node {
    at(640.0 - BAR / 2.0 + from * BAR, 84.0, (to - from) * BAR, 18.0)
}

/// Cámara detrás de la barca, algo por encima, que mira río abajo.
fn view(r: &Raft) -> (Vec3, Vec3) {
    let d = r.at.y;
    let ahead = course(d + 5.0) * 0.75;
    let back = Vec3::new(-ahead.sin(), 0.0, ahead.cos());
    let mid = Vec2::new(r.at.x * 0.7 + bend(d) * 0.3, d);
    (spot(mid, 0.0) + back * 8.4 + Vec3::Y * 5.0, spot(mid, 0.4) - back * 5.2)
}

fn play(mut kit: Kit, mut table: Table, mut s: ResMut<River>, mut actors: Query<(&Actor, &mut Transform, &mut AvatarAnim)>, mut tf: Query<&mut Transform, Without<Actor>>, mut dots: Query<&mut Node, With<Dot>>) {
    let s = &mut *s;
    let (t, dt, lv) = (table.t(), table.dt(), table.level());
    let bots = [0, 1].map(|i| table.bot(i));
    let mut strokes: Vec<usize> = table.pressed();
    if s.ended.is_none() {
        for i in (0..2).filter(|i| bots[*i]) {
            let mate = (!bots[1 - i]).then_some(s.raft.last[1 - i]);
            if s.crew[i].row(i, &s.raft, mate, t, lv) {
                strokes.push(i);
            }
        }
        for side in strokes {
            let Some(both) = s.raft.stroke(side, t) else { continue };
            let way = side as f32 * 2.0 - 1.0;
            let blade = raft_pose(&s.raft, t).transform_point(Vec3::new(way * 2.6, 0.2, 0.1));
            burst(&mut kit, blade, if both { hex(0xf2fcff) } else { hex(0xa8e2f4) }, if both { 9 } else { 5 }, 0.09, 2.2);
            sfx(&mut kit.commands, if both { Sfx::Whoosh } else { Sfx::Hop });
            if both && s.raft.paired % 6 == 1 {
                let at = raft_pose(&s.raft, t).transform_point(Vec3::new(0.0, 2.7, 0.0));
                pop_text(&mut kit, at, if s.raft.paired == 1 { "¡A la vez!" } else { "¡Qué compás!" }, 34.0, hex(0x18b4a8), 0.9);
            }
        }
    }
    // Pasada la meta, la barca se deja llevar.
    for b in s.raft.step(t, dt) {
        if s.ended.is_some() {
            break;
        }
        let (p, text) = match b {
            Bump::Rock(p) => (p, "¡Croc!"),
            Bump::Log(p) => (p, "¡Tronco!"),
            Bump::Bank(p) => (p, "¡A la orilla no!"),
            Bump::Whirl(p) => (p, "¡Remolino!"),
        };
        let at = spot(p, 0.4);
        burst(&mut kit, at, hex(0xf2fcff), 14, 0.14, 3.4);
        pop_text(&mut kit, at + Vec3::Y * 1.4, text, 36.0, CORAL, 1.0);
        sfx(&mut kit.commands, if matches!(b, Bump::Whirl(_)) { Sfx::Splash } else { Sfx::Bonk });
        if !matches!(b, Bump::Whirl(_)) {
            table.rig.shake = 0.16;
        }
        (0..2).for_each(|i| jolt(&mut kit, i));
    }
    let r = &s.raft;
    let left = (LENGTH - r.at.y).max(0.0);
    if s.ended.is_none() && (r.done() || t >= LIMIT) {
        s.ended = Some((t, r.done()));
        if r.done() {
            hooray(&mut kit, spot(r.at, 3.2));
            sfx(&mut kit.commands, Sfx::Fanfare);
        } else {
            sfx(&mut kit.commands, Sfx::Bad);
        }
    }
    let pose = raft_pose(r, t);
    let strength = [0, 1].map(|k| ((t - r.last[k]) / 0.44).clamp(0.0, 1.0));
    let mut set = |e: Entity, to: Transform| {
        if let Ok(mut p) = tf.get_mut(e) {
            *p = to;
        }
    };
    set(s.hull, pose);
    let pace = ((r.v + 0.6) / 4.0).clamp(0.0, 1.3);
    set(s.wake, Transform::from_translation(spot(r.at, 0.1)).with_rotation(Quat::from_rotation_y(-r.yaw)).with_scale(Vec3::new(1.0, 1.0, pace.max(1e-3))));
    for k in 0..2 {
        set(s.oars[k], oar_pose(k, if strength[k] >= 1.0 { 0.0 } else { strength[k] }));
    }
    for (k, e) in &s.logs {
        let c = SNAGS[*k].at(t);
        set(*e, Transform::from_translation(spot(c, 0.05 + 0.05 * (t * 1.9 + c.y).sin())).with_rotation(Quat::from_rotation_x(0.14 * (t * 1.4).sin())));
    }
    // La espuma de los rápidos salpica por la proa.
    s.cheer += dt * rapid(r.at.y);
    if s.cheer > 0.3 && s.ended.is_none() {
        s.cheer = 0.0;
        burst(&mut kit, pose.transform_point(Vec3::new(0.0, 0.4, -2.0)), Color::WHITE, 8, 0.12, 2.8);
    }
    for (a, mut p, mut anim) in &mut actors {
        let i = a.0.min(1);
        // Al tirar, el cuerpo se echa hacia atrás.
        let pull = if strength[i] < 1.0 { (strength[i] * PI).sin() } else { 0.0 };
        *p = pose * Transform::from_translation(seat(i)).with_rotation(Quat::from_rotation_x(0.1 - 0.34 * pull)).with_scale(Vec3::splat(0.84));
        anim.play(match s.ended {
            Some((_, true)) => Anim::Cheer,
            Some(_) => Anim::Sad,
            None if r.dizzy => Anim::Shock,
            None => Anim::Sit,
        });
    }
    for mut n in &mut dots {
        n.left = px(r.at.y.min(LENGTH) / LENGTH * BAR - 17.0);
    }
    let (eye, look) = view(r);
    table.rig.speed = 3.4;
    if !s.ended.is_some_and(|e| e.1) {
        table.rig.aim(eye, look, 0.72 + 0.08 * rapid(r.at.y));
    } else {
        table.rig.aim(spot(r.at, 4.0) + Vec3::Z * 7.5, spot(r.at, 1.0), 0.66);
    }
    table.clock(match s.ended {
        Some((e, true)) => format!("¡Meta! {} s", decimal(e, 1)),
        Some(_) => "¡Se acabó el tiempo!".into(),
        None => format!("{} s · quedan {} m", decimal(t, 1), left.ceil()),
    });
    let drift = r.yaw + r.spin / SPIN_DRAG - course(r.at.y);
    for i in 0..table.n() {
        table.score(i, if i == 0 { "Remo izquierdo" } else { "Remo derecho" });
        let mine = i.min(1);
        let hint = if r.dizzy {
            "¡Remolino! ¡Remad para salir!"
        } else if drift.abs() < 0.32 {
            "¡Los dos a la vez y saldréis disparados!"
        } else if (drift > 0.0) == (mine == 1) {
            "¡Rema tú, que se tuerce la barca!"
        } else {
            "¡Espera! Ahora le toca al otro remo"
        };
        table.pad(i, hint, s.ended.is_none(), Pad::Shake { rhythm: None });
    }
    if let Some((e, home)) = s.ended.filter(|e| t > e.0 + 2.6) {
        let bumps = match r.bumps {
            0 => "sin un rasguño".into(),
            1 => "1 golpe".into(),
            n => format!("{n} golpes"),
        };
        if home {
            table.record_pair(e);
            table.finish_coop(Rank::below(e, RANKS), format!("{} s · {bumps}", decimal(e, 1)));
        } else {
            table.finish_coop(Rank::D, format!("A {} m de la meta", left.ceil()));
        }
    }
}

pub fn miniature(kit: &mut Kit, kids: &mut Vec<Entity>) -> (Vec3, Vec3, f32, Color) {
    kids.extend(scenery(kit));
    let raft = Raft { at: Vec2::new(bend(40.5) + 0.4, 40.5), yaw: course(40.5) + 0.12, ..default() };
    let pose = raft_pose(&raft, 0.6);
    let (hull, oars) = crew(kit, [PLAYER_COLORS[0], PLAYER_COLORS[1]]);
    kit.commands.entity(hull).insert(pose);
    for (k, o) in oars.into_iter().enumerate() {
        kit.commands.entity(o).insert(oar_pose(k, 0.22));
    }
    kids.push(hull);
    for i in 0..2usize {
        let at = pose * Transform::from_translation(seat(i)).with_rotation(Quat::from_rotation_x(-0.2)).with_scale(Vec3::splat(0.84));
        kids.push(kit.avatar_playing(&dressed(i + 2, [5, 1][i]), at, Anim::Sit, i as f32));
    }
    let m = foam(kit);
    let e = kit.geo(wake(), &m, Transform::from_translation(spot(raft.at, 0.12)).with_rotation(Quat::from_rotation_y(-raft.yaw)));
    kit.commands.entity(e).insert(NotShadowCaster);
    kids.push(e);
    let c = spot(raft.at, 0.0);
    (c + Vec3::new(2.4, 3.6, 6.6), c + Vec3::new(0.2, 0.9, -1.4), 0.66, hex(0xbfe8d8))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Travesía entera entre dos CPU: tiempo y golpes.
    fn trip(lv: Difficulty) -> (f32, u32) {
        let (mut r, mut crew) = (Raft::default(), [Oarsman::default(), Oarsman::default()]);
        let mut t = 0.0;
        while t < LIMIT && !r.done() {
            for i in 0..2 {
                if crew[i].row(i, &r, None, t, lv) {
                    r.stroke(i, t);
                }
            }
            r.step(t, 1.0 / 30.0);
            t += 1.0 / 30.0;
        }
        (t, r.bumps)
    }

    #[test]
    fn one_oar_turns_and_two_go_straight() {
        let row = |sides: [bool; 2]| {
            let mut r = Raft { at: Vec2::new(0.0, -14.0), ..default() };
            let mut t = 0.0;
            for k in 0..60 {
                if k % 17 == 0 {
                    (0..2).filter(|i| sides[*i]).for_each(|i| { r.stroke(i, t); });
                }
                r.step(t, 1.0 / 30.0);
                t += 1.0 / 30.0;
            }
            r
        };
        let (left, right, both) = (row([true, false]), row([false, true]), row([true, true]));
        assert!(left.yaw > 0.4 && right.yaw < -0.4, "gira al lado contrario del remo: {} {}", left.yaw, right.yaw);
        assert!(both.yaw.abs() < 0.02 && both.at.x.abs() < 0.05);
        assert!(both.at.y - left.at.y > 1.5 && both.paired == 4, "juntos se avanza mucho más: {} {}", both.at.y, left.at.y);
    }

    #[test]
    fn hammering_the_button_is_not_faster_than_the_oar() {
        let mut r = Raft::default();
        assert_eq!(r.stroke(0, 1.0), Some(false));
        assert_eq!(r.stroke(0, 1.1), None);
        assert_eq!(r.stroke(1, 1.2), Some(true), "casi a la vez también vale");
        assert_eq!(r.stroke(1, 1.7), Some(false));
    }

    #[test]
    fn the_river_always_leaves_a_way_through() {
        for d in 0..LENGTH as usize {
            let d = d as f32;
            for t in [0.0, 1.7, 3.3] {
                // En algún punto del ancho cabe la barca, a esa altura y un metro más allá.
                let free = (-20..=20).any(|k| {
                    let x = bend(d) + k as f32 / 20.0 * (half(d) - 0.95);
                    SNAGS.iter().filter(|s| s.kind != Kind::Whirl).all(|s| {
                        let (c, r) = s.nearest(Vec2::new(x, d), t);
                        c.distance(Vec2::new(x, d)) > r + HULL
                    })
                });
                assert!(free, "a {d} m no cabe la barca");
            }
            assert!(level(d) > 0.4 && half(d) > 3.0);
        }
    }

    #[test]
    fn rocks_stop_you_and_whirlpools_spin_you() {
        let rock = SNAGS[0];
        let mut r = Raft { at: rock.at(0.0) - Vec2::Y * 3.0, v: 6.0, ..default() };
        let hit = (0..40).flat_map(|k| r.step(k as f32 / 30.0, 1.0 / 30.0)).any(|b| matches!(b, Bump::Rock(_)));
        assert!(hit && r.v < 3.0 && r.bumps == 1);
        let pool = SNAGS.iter().find(|s| s.kind == Kind::Whirl).unwrap();
        let mut r = Raft { at: pool.at(0.0), ..default() };
        let before = r.yaw;
        r.step(0.0, 0.1);
        assert!(r.dizzy && r.yaw > before + 0.1);
    }

    #[test]
    fn two_bots_get_home_and_the_ranks_fit() {
        for lv in [Difficulty::Easy, Difficulty::Medium, Difficulty::Hard] {
            let mut all: Vec<(f32, u32)> = (0..60).map(|_| trip(lv)).collect();
            all.sort_by(|a, b| a.0.total_cmp(&b.0));
            let ranks: String = [Rank::A, Rank::B, Rank::C, Rank::D].map(|k| format!("{:?} {} ", k, all.iter().filter(|x| (if x.0 >= LIMIT { Rank::D } else { Rank::below(x.0, RANKS) }) == k).count())).concat();
            println!("{lv:?}: {:.1} · {:.1} · {:.1} s, golpes {:.1} → {ranks}", all[0].0, all[30].0, all[59].0, all.iter().map(|x| x.1).sum::<u32>() as f32 / 60.0);
            if lv == Difficulty::Medium {
                let fine = all.iter().filter(|x| matches!(Rank::below(x.0, RANKS), Rank::B | Rank::C) && x.0 < LIMIT).count();
                assert!(fine >= 48, "{ranks}");
            }
        }
    }
}
