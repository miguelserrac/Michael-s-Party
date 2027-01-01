//! Caza de perlas: un arrecife lleno de almejas gigantes que abren y cierran la boca. Dentro
//! hay perlas blancas, doradas… o un cangrejo de muy mal humor.

use std::f32::consts::{PI, TAU};

use bevy::asset::RenderAssetUsages;
use bevy::image::{ImageAddressMode, ImageSampler, ImageSamplerDescriptor};
use bevy::math::Affine2;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

use super::decor::*;
use super::shared::*;
use super::table::*;
use super::*;
use crate::avatar::{Anim, AvatarAnim};
use crate::booth::dressed;
use crate::network::Pad;
use crate::props;
use crate::textures::{Tex, wobble};

const SECONDS: f32 = 30.0;
/// En los últimos segundos las almejas se aceleran.
const FRENZY: f32 = 9.0;
const HALF: Vec2 = Vec2::new(8.2, 4.7);
const SWIM: f32 = 4.7;
/// Hasta dónde se alcanza a coger, y hasta dónde muerde un cangrejo.
const REACH: f32 = 1.45;
const BITE: f32 = 1.15;
/// Segundos que un cangrejo enseña las pinzas antes de lanzarse.
const LUNGE: f32 = 0.95;
const STUN: f32 = 1.3;
/// Lo que tarda la concha en abrirse o en cerrarse del todo.
const HINGE: f32 = 0.4;
const DEEP: f32 = 0.95;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Prize {
    White,
    Gold,
    Crab,
}

impl Prize {
    /// `dice` de 0 a 1. Con prisas salen más doradas.
    fn roll(dice: f32, frenzy: bool) -> Self {
        let gold = if frenzy { 0.27 } else { 0.15 };
        if dice < gold { Prize::Gold } else if dice > 0.77 { Prize::Crab } else { Prize::White }
    }

    fn worth(self) -> i32 {
        match self {
            Prize::White => 1,
            Prize::Gold => 3,
            Prize::Crab => -2,
        }
    }
}

#[derive(Clone, Debug)]
struct Clam {
    at: Vec2,
    open: bool,
    /// Segundos en su estado y los que le tocan.
    t: f32,
    len: f32,
    prize: Prize,
    /// Ya está vacía: se cierra.
    empty: bool,
    /// Cuántas veces ha abierto: así cada CPU se equivoca con unas y no con otras.
    turn: usize,
}

impl Clam {
    /// De 0, cerrada, a 1, de par en par.
    fn gape(&self) -> f32 {
        if !self.open {
            return 0.0;
        }
        let k = (self.t / HINGE).min((self.len - self.t) / HINGE).clamp(0.0, 1.0);
        k * k * (3.0 - 2.0 * k)
    }

    fn ready(&self) -> bool {
        self.open && !self.empty && self.gape() > 0.55
    }

    fn shut(&mut self) {
        self.empty = true;
        self.t = self.t.max(self.len - HINGE);
    }
}

#[derive(Clone, Debug)]
struct Reef {
    clams: Vec<Clam>,
    all: Vec<Mover>,
    score: Vec<i32>,
    pearls: Vec<u32>,
}

#[derive(Default, Debug)]
struct Events {
    opened: Vec<usize>,
    /// Quién, de qué almeja y qué.
    got: Vec<(usize, usize, Prize)>,
}

/// Sitios de las almejas, en el orden en que se van ocupando.
const SPOTS: [Vec2; 12] = [
    Vec2::new(-4.0, -0.5), Vec2::new(4.3, -0.3), Vec2::new(0.1, -3.4), Vec2::new(0.3, 2.9), Vec2::new(-6.6, 2.7), Vec2::new(6.8, 2.9),
    Vec2::new(-6.3, -3.3), Vec2::new(6.4, -3.4), Vec2::new(0.2, -0.3), Vec2::new(-3.2, 3.4), Vec2::new(3.5, 3.4), Vec2::new(3.3, -3.6),
];

impl Reef {
    fn new(n: usize, mut dice: impl FnMut() -> f32) -> Self {
        let clams = SPOTS[..(7 + n / 2).min(12)]
            .iter()
            .enumerate()
            .map(|(k, at)| Clam { at: *at, open: false, t: 0.0, len: 0.5 + 0.32 * k as f32, prize: if k == 0 { Prize::White } else { Prize::roll(dice(), false) }, empty: false, turn: k })
            .collect();
        let all = ring(n, 1.0).into_iter().map(|p| Mover::new(Vec2::new(p.x * 4.6, p.y * 1.7 + 0.8))).collect();
        Self { clams, all, score: vec![0; n], pearls: vec![0; n] }
    }

    fn bite(&mut self, i: usize, k: usize) {
        self.score[i] = (self.score[i] + Prize::Crab.worth()).max(0);
        let m = &mut self.all[i];
        m.vel = (m.at - self.clams[k].at).normalize_or(Vec2::Y) * 6.5;
        m.stun = STUN;
        self.clams[k].shut();
    }

    /// La almeja que cogería ahora: la más cercana de las que están a mano.
    fn within(&self, i: usize) -> Option<usize> {
        let me = self.all[i].at;
        (0..self.clams.len()).filter(|k| self.clams[*k].ready() && self.clams[*k].at.distance(me) < REACH).min_by(|a, b| self.clams[*a].at.distance(me).total_cmp(&self.clams[*b].at.distance(me)))
    }

    fn step(&mut self, sticks: &[Vec2], press: &[bool], t: f32, dt: f32, mut dice: impl FnMut() -> f32) -> Events {
        let mut ev = Events::default();
        let frenzy = t > SECONDS - FRENZY;
        let pace = if frenzy { 1.55 } else { 1.0 };
        for (k, c) in self.clams.iter_mut().enumerate() {
            c.t += dt * if c.empty { 1.0 } else { pace };
            if c.t < c.len {
                continue;
            }
            (c.open, c.t, c.empty) = (!c.open, 0.0, false);
            if c.open {
                c.turn += 7;
                c.prize = Prize::roll(dice(), frenzy);
                c.len = match c.prize {
                    Prize::White => 2.3 + 0.9 * dice(),
                    Prize::Gold => 1.9 + 0.4 * dice(),
                    Prize::Crab => 1.9 + 0.4 * dice(),
                };
                ev.opened.push(k);
            } else {
                c.len = 0.9 + 1.5 * dice();
            }
        }
        for (m, stick) in self.all.iter_mut().zip(sticks) {
            // En el agua se resbala un poco.
            m.drive(*stick, SWIM, 3.6, dt);
            m.at = m.at.clamp(-HALF, HALF);
        }
        jostle(&mut self.all, 0.42);
        // Si dos tocan a la vez, se la lleva quien esté más cerca.
        let mut hands: Vec<(usize, usize)> = (0..self.all.len()).filter(|i| press[*i] && self.all[*i].stun <= 0.0 && self.all[*i].wait <= 0.0).filter_map(|i| Some((i, self.within(i)?))).collect();
        hands.sort_by(|a, b| self.all[a.0].at.distance(self.clams[a.1].at).total_cmp(&self.all[b.0].at.distance(self.clams[b.1].at)));
        for i in (0..self.all.len()).filter(|i| press[*i]) {
            self.all[i].wait = self.all[i].wait.max(0.3);
        }
        for (i, k) in hands {
            let prize = self.clams[k].prize;
            if self.clams[k].empty {
                continue;
            }
            if prize == Prize::Crab {
                self.bite(i, k);
            } else {
                self.score[i] += prize.worth();
                self.pearls[i] += 1;
                self.clams[k].shut();
            }
            ev.got.push((i, k, prize));
        }
        // Y el cangrejo, si alguien se queda mirando, no espera a que le toquen.
        for k in 0..self.clams.len() {
            let c = &self.clams[k];
            if !c.ready() || c.prize != Prize::Crab || c.t < LUNGE {
                continue;
            }
            let near = (0..self.all.len()).filter(|i| self.all[*i].stun <= 0.0 && self.all[*i].at.distance(c.at) < BITE).min_by(|a, b| self.all[*a].at.distance(c.at).total_cmp(&self.all[*b].at.distance(c.at)));
            if let Some(i) = near {
                self.bite(i, k);
                ev.got.push((i, k, Prize::Crab));
            }
        }
        ev
    }

    /// La CPU: va a por lo que más renta de lo que le da tiempo a coger.
    fn think(&self, i: usize, t: f32, level: Difficulty) -> (Vec2, bool) {
        let me = self.all[i].at;
        let slow = by_level(level, [0.75, 0.42, 0.2]);
        // Los novatos confunden algún cangrejo con una perla.
        let fooled = |c: &Clam| dice(c.turn * 13 + i * 5) < by_level(level, [0.3, 0.12, 0.03]);
        let best = self
            .clams
            .iter()
            .enumerate()
            .filter(|(_, c)| c.open && !c.empty && c.t > slow && (c.prize != Prize::Crab || fooled(c)))
            .filter(|(_, c)| c.at.distance(me) / SWIM < c.len - c.t)
            .map(|(k, c)| (k, c.prize.worth().max(1) as f32 * 2.2 - c.at.distance(me) + dice(c.turn + i * 31) * by_level(level, [4.0, 2.0, 0.8])))
            // Donde ya hay alguien más cerca, poco queda que rascar.
            .map(|(k, v)| (k, v - 2.4 * self.all.iter().enumerate().filter(|(j, m)| *j != i && m.at.distance(self.clams[k].at) < self.clams[k].at.distance(me)).count() as f32))
            .max_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((k, _)) = best {
            let c = &self.clams[k];
            let near = c.at.distance(me) < REACH * 0.8;
            return (seek(me, c.at), near && c.ready() && self.within(i) == Some(k));
        }
        // Sin nada a la vista, ronda por las almejas y no se arrima a los cangrejos.
        let k = (i * 3 + (t / 2.6 + i as f32 * 0.37) as usize * 5) % self.clams.len();
        let mut go = seek(me, self.clams[k].at + Vec2::new(0.0, 1.35)) * 0.7;
        for c in self.clams.iter().filter(|c| c.open && c.prize == Prize::Crab && c.t > slow) {
            let d = me - c.at;
            if d.length() < BITE + 0.8 {
                go += d.normalize_or(Vec2::Y) * 1.4;
            }
        }
        (go, false)
    }

    /// Gana quien más puntos tenga; si empatan, comparten puesto.
    fn outcomes(&self) -> Vec<Outcome> {
        let rank: Vec<i32> = self.score.iter().map(|s| -s).collect();
        places(&rank)
            .into_iter()
            .enumerate()
            .map(|(i, place)| Outcome { place, detail: format!("{} · {}", counted(self.score[i], "punto", "puntos"), counted(self.pearls[i] as i32, "perla", "perlas")) })
            .collect()
    }
}

fn counted(v: i32, one: &str, many: &str) -> String {
    format!("{v} {}", if v == 1 { one } else { many })
}

#[derive(Resource)]
struct Dive {
    reef: Reef,
    puff: f32,
    last: u32,
    ended: Option<f32>,
}

/// Piezas de cada almeja que se mueven.
#[derive(Component, Clone, Copy)]
enum Piece {
    Lid(usize),
    Prize(usize, Prize),
    /// Destello de las doradas.
    Shine(usize),
}

/// Capa de reflejos del sol en el fondo: velocidad con la que se desliza.
#[derive(Component)]
struct Caustic(Vec2);

pub fn plugin(app: &mut App) {
    install(app, MinigameId::PearlPlunder, setup, play);
    app.add_systems(Update, ripple);
}

/// Los reflejos del agua bailan sobre la arena.
fn ripple(time: Res<Time>, q: Query<(&Caustic, &MeshMaterial3d<StandardMaterial>)>, mut materials: ResMut<Assets<StandardMaterial>>) {
    let t = time.elapsed_secs();
    for (c, m) in &q {
        if let Some(m) = materials.get_mut(&m.0) {
            m.uv_transform = Affine2::from_scale_angle_translation(Vec2::new(5.0, 3.2) * if c.0.x > 0.0 { 1.0 } else { 0.72 }, 0.3 * c.0.x.signum(), c.0 * t + Vec2::new(0.02 * (t * 0.9).sin(), 0.03 * (t * 0.7).cos()));
        }
    }
}

// ---------------------------------------------------------------- Modelos

/// Media concha con sus costillas y el borde ondulado. La bisagra queda en el origen y se abre
/// hacia +Z; es la de abajo.
fn valve(c: Color) -> Geo {
    let rim = |a: f32| 1.0 + 0.05 * (a * 12.0).cos();
    let place = move |a: f32, d: f32, y: f32| Vec3::new(a.cos() * d * rim(a) * 1.02, y, 0.92 + a.sin() * d * rim(a) * 0.9);
    let wave = |a: f32, d: f32| 0.09 * (a * 6.0).sin() * d.powi(4);
    let mut g = Geo::new();
    // Por fuera, a franjas de crecimiento.
    g.tex(Tex::Sand).surface(72, 14, true, |u, v| {
        let (a, d) = (-u * TAU, v);
        place(a, d, -0.46 * (1.0 - d * d).max(0.0).sqrt() + 0.025 * (a * 12.0).cos() * d + wave(a, d))
    }, |p, _| {
        let d = Vec2::new(p.x, p.z - 0.92).length();
        mix(c, lighten(c, 0.55), 0.5 + 0.5 * (d * 21.0).sin())
    });
    // Por dentro, nácar.
    g.tex(Tex::Plain).surface(72, 12, true, |u, v| {
        let (a, d) = (-u * TAU, 1.0 - v);
        place(a, d * 0.97, -0.36 * (1.0 - d * d).max(0.0).sqrt() + 0.02 + wave(a, d))
    }, |p, _| mix(hex(0xffc4e0), hex(0xfff6ff), (Vec2::new(p.x, p.z - 0.92).length() * 1.1).clamp(0.0, 1.0)));
    g
}

/// La carne: un cojín morado de borde rizado, con pintitas claras.
fn mantle() -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Velvet).surface(60, 6, true, |u, v| {
        let (a, d) = (-u * TAU, 0.9 * (1.0 - v));
        Vec3::new(a.cos() * d, 0.02 + 0.07 * (a * 9.0).sin() * (d / 0.9).powi(3) - 0.1 * (1.0 - d), 0.92 + a.sin() * d * 0.88)
    }, |p, _| {
        let d = Vec2::new(p.x, p.z - 0.92).length();
        if d > 0.72 { hex(0x55d6d2) } else { mix(hex(0xd45aa8), hex(0x8a4ad0), d) }
    });
    g
}

fn crab() -> Geo {
    let c = hex(0xff4a34);
    let mut g = Geo::new();
    g.tex(Tex::Plain).ellipsoid(Vec3::Y * 0.3, Vec3::new(0.46, 0.27, 0.34), c);
    g.ellipsoid(Vec3::new(0.0, 0.24, 0.05), Vec3::new(0.4, 0.2, 0.32), lighten(c, 0.45));
    for s in [-1.0f32, 1.0] {
        g.capsule(Vec3::new(s * 0.15, 0.5, 0.18), Vec3::new(s * 0.17, 0.72, 0.22), 0.04, 0.04, c);
        g.ball(Vec3::new(s * 0.17, 0.78, 0.23), 0.12, Color::WHITE).ball(Vec3::new(s * 0.15, 0.78, 0.33), 0.055, COAL);
        // Ceja de enfado.
        g.block_q(Vec3::new(s * 0.17, 0.9, 0.27), Quat::from_rotation_z(s * 0.45), Vec3::new(0.12, 0.03, 0.04), darken(c, 0.4));
        g.capsule(Vec3::new(s * 0.4, 0.32, 0.1), Vec3::new(s * 0.72, 0.56, 0.2), 0.07, 0.07, c);
        let claw = Vec3::new(s * 0.78, 0.76, 0.24);
        g.ellipsoid(claw, Vec3::new(0.2, 0.24, 0.13), c);
        for q in [-1.0f32, 1.0] {
            g.capsule(claw + Vec3::new(q * 0.11, 0.14, 0.0), claw + Vec3::new(q * 0.05, 0.42, 0.0), 0.085, 0.02, lighten(c, 0.12));
        }
        for k in 0..3 {
            let z = -0.12 + 0.14 * k as f32;
            g.tube(&[Vec3::new(s * 0.36, 0.24, z), Vec3::new(s * 0.62, 0.3, z), Vec3::new(s * 0.72, 0.04, z)], 0.035, darken(c, 0.12));
        }
    }
    g
}

fn pearl(gold: bool) -> Geo {
    let mut g = Geo::new();
    if gold {
        g.tex(Tex::Lamp).ellipsoid(Vec3::Y * 0.3, Vec3::splat(0.34), hex(0xffbe28)).ellipsoid(Vec3::new(-0.1, 0.44, 0.22), Vec3::splat(0.1), hex(0xfff3c0));
    } else {
        g.tex(Tex::Plain).ellipsoid(Vec3::Y * 0.26, Vec3::splat(0.29), hex(0xfffaf4));
        g.tex(Tex::Lamp).ellipsoid(Vec3::new(-0.09, 0.38, 0.19), Vec3::splat(0.075), Color::WHITE);
    }
    g
}

const HUES: [Color; 6] = [hex(0xf08a5a), hex(0xe86a9a), hex(0xf2b84a), hex(0x9a7ae0), hex(0x5ab8d8), hex(0xe8785a)];

/// Una almeja entera; `k` le pone color y la une a su dueña en la partida.
fn clam(kit: &mut Kit, k: usize, at: Vec3, size: f32, gape: f32, show: Option<Prize>) -> Entity {
    let toy = kit.mats.toy.clone();
    let c = HUES[k % 6];
    let half = kit.cached_kind("arrecife-valva", k % 6, || valve(c));
    let flesh = kit.cached("arrecife-manto", mantle);
    let base = kit.commands.spawn((Mesh3d(half.clone()), MeshMaterial3d(toy.clone()), Transform::from_translation(at + Vec3::new(0.0, 0.42 * size, -0.92 * size)).with_scale(Vec3::splat(size)))).id();
    let lid = kit.commands.spawn((Mesh3d(half), MeshMaterial3d(toy.clone()), lid_at(gape), Piece::Lid(k))).id();
    let mut kids = vec![lid, kit.commands.spawn((Mesh3d(flesh), MeshMaterial3d(toy.clone()), Transform::IDENTITY)).id()];
    for (p, mesh) in [(Prize::White, kit.cached_kind("arrecife-perla", 0, || pearl(false))), (Prize::Gold, kit.cached_kind("arrecife-perla", 1, || pearl(true))), (Prize::Crab, kit.cached("arrecife-cangrejo", crab))] {
        let s = if show == Some(p) { Vec3::ONE } else { HIDDEN };
        kids.push(kit.commands.spawn((Mesh3d(mesh), MeshMaterial3d(toy.clone()), Transform::from_translation(INSIDE).with_scale(s), Piece::Prize(k, p))).id());
    }
    let shine = kit.cached("arrecife-brillo", || {
        let mut g = Geo::new();
        g.surface(24, 6, true, |u, v| {
            let a = -u * TAU;
            let r = 0.32 + 0.4 * v;
            Vec3::new(a.cos() * r, 0.1 + 2.7 * v, a.sin() * r)
        }, |p, _| hex(0xffc93a).with_alpha(0.42 * (1.0 - (p.y - 0.1) / 2.7).max(0.0)));
        g
    });
    let light = light_material(kit);
    let s = if show == Some(Prize::Gold) { Vec3::ONE } else { HIDDEN };
    kids.push(kit.commands.spawn((Mesh3d(shine), MeshMaterial3d(light), Transform::from_translation(INSIDE).with_scale(s), NotShadowCaster, Piece::Shine(k))).id());
    kit.adopt(base, &kids);
    base
}

const INSIDE: Vec3 = Vec3::new(0.0, 0.02, 0.98);

/// La tapa es la misma concha boca abajo, que gira sobre la bisagra.
fn lid_at(gape: f32) -> Transform {
    Transform::from_xyz(0.0, 0.03, 0.0).with_rotation(Quat::from_rotation_x(-1.75 * gape) * Quat::from_rotation_z(PI))
}

/// Pez de cara a +X, de 1 de largo.
fn fish(a: Color, b: Color, tall: f32) -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Plain).surface(20, 12, true, |u, v| sphere_dir(u, v) * Vec3::new(0.42, 0.27 * tall, 0.13), |p, _| if (p.x * 15.0 + 0.6).sin() > 0.35 { b } else { a });
    g.prism(&[Vec2::new(-0.34, 0.0), Vec2::new(-0.66, 0.26 * tall), Vec2::new(-0.56, 0.0), Vec2::new(-0.66, -0.26 * tall)], 0.05, Transform::IDENTITY, b);
    g.prism(&[Vec2::new(0.12, 0.2 * tall), Vec2::new(-0.22, 0.42 * tall), Vec2::new(-0.24, 0.16 * tall)], 0.04, Transform::IDENTITY, b);
    for s in [-1.0f32, 1.0] {
        g.ball(Vec3::new(0.27, 0.06, s * 0.085), 0.05, Color::WHITE).ball(Vec3::new(0.29, 0.06, s * 0.12), 0.027, COAL);
        g.ellipsoid_res(Vec3::new(0.02, -0.06, s * 0.14), Vec3::new(0.12, 0.05, 0.03), b, 10, 6);
    }
    g
}

/// Tortuga nadando hacia +X.
fn turtle() -> Geo {
    let (skin, shell) = (hex(0x8fcf7a), hex(0x4f8a5a));
    let mut g = Geo::new();
    g.tex(Tex::Cobble).ellipsoid(Vec3::Y * 0.12, Vec3::new(0.85, 0.36, 0.68), shell);
    g.tex(Tex::Plain).ellipsoid(Vec3::NEG_Y * 0.02, Vec3::new(0.82, 0.2, 0.64), hex(0xf2e2a8));
    g.capsule(Vec3::X * 0.7, Vec3::new(1.08, 0.16, 0.0), 0.16, 0.2, skin);
    for s in [-1.0f32, 1.0] {
        g.ball(Vec3::new(1.2, 0.26, s * 0.14), 0.05, COAL);
        g.append(&{ let mut f = Geo::new(); f.tex(Tex::Plain).ellipsoid(Vec3::Z * s * 0.55, Vec3::new(0.22, 0.05, 0.6), skin); f }, Transform::from_xyz(0.5, 0.0, s * 0.45).with_rotation(Quat::from_rotation_y(s * 0.55) * Quat::from_rotation_x(-s * 0.35)));
        g.ellipsoid(Vec3::new(-0.75, 0.0, s * 0.42), Vec3::new(0.3, 0.05, 0.15), skin);
    }
    g
}

fn jelly(kit: &mut Kit, c: Color, at: Transform) -> Entity {
    let m = kit.material("arrecife-medusa", c, |c| StandardMaterial { base_color: c.with_alpha(0.62), alpha_mode: AlphaMode::Blend, perceptual_roughness: 0.8, emissive: c.to_linear() * 0.25, ..default() });
    let mut g = Geo::new();
    g.lathe(Vec3::ZERO, &[(0.5, 0.0), (0.56, 0.12), (0.5, 0.36), (0.3, 0.56), (0.0, 0.64)], 26, Color::WHITE);
    for k in 0..7 {
        let a = k as f32 * TAU / 7.0;
        let r = if k % 2 == 0 { 0.38 } else { 0.22 };
        g.tube(&(0..6).map(|j| Vec3::new(a.cos() * r + 0.08 * (j as f32 * 1.4 + a).sin(), 0.06 - 0.26 * j as f32, a.sin() * r)).collect::<Vec<_>>(), 0.03, Color::WHITE);
    }
    let e = kit.geo(g, &m, at);
    kit.commands.entity(e).insert(NotShadowCaster);
    e
}

/// Coral de ramas.
fn branches(c: Color, seed: usize) -> Geo {
    fn grow(g: &mut Geo, at: Vec3, dir: Vec3, len: f32, r: f32, left: usize, seed: usize, c: Color) {
        let to = at + dir * len;
        g.capsule(at, to, r, r * 0.8, c);
        if left == 0 {
            g.ball(to, r * 1.1, lighten(c, 0.45));
            return;
        }
        for k in 0..if left == 3 { 4 } else { 2 } {
            let s = seed * 7 + k * 13 + left * 29;
            let d = (dir * 1.1 + Vec3::new(dice(s) - 0.5, 0.25, dice(s + 1) - 0.5) * 1.7).normalize();
            grow(g, to, d, len * (0.66 + 0.2 * dice(s + 2)), r * 0.76, left - 1, s, c);
        }
    }
    let mut g = Geo::new();
    g.tex(Tex::Sand);
    grow(&mut g, Vec3::ZERO, Vec3::Y, 0.42, 0.15, 3, seed, c);
    g
}

/// Abanico de mar: un encaje plano.
fn sea_fan(c: Color, seed: usize) -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Bark).capsule(Vec3::ZERO, Vec3::Y * 0.3, 0.08, 0.06, darken(c, 0.2));
    for k in 0..9 {
        let a = -1.05 + 2.1 * k as f32 / 8.0;
        let h = 1.25 * (1.0 - 0.2 * a * a) + 0.12 * dice(seed + k);
        let p = |t: f32| Vec3::new((a * t).sin() * h * t, 0.25 + (a * t * 0.8).cos() * h * t, 0.06 * (t * 5.0 + a).sin());
        g.tube(&(0..=6).map(|j| p(j as f32 / 6.0)).collect::<Vec<_>>(), 0.035, c);
    }
    for t in [0.45f32, 0.65, 0.85] {
        g.tube(&(0..=16).map(|j| { let a = -1.05 + 2.1 * j as f32 / 16.0; let h = 1.22 * (1.0 - 0.2 * a * a); Vec3::new((a * t).sin() * h * t, 0.25 + (a * t * 0.8).cos() * h * t, 0.0) }).collect::<Vec<_>>(), 0.025, lighten(c, 0.2));
    }
    g
}

/// Esponjas de tubo.
fn sponges(c: Color, seed: usize) -> Geo {
    let mut g = Geo::new();
    for k in 0..5usize {
        let a = k as f32 * 1.4 + seed as f32;
        let (h, r) = (0.6 + 0.8 * dice(seed + k), 0.17 + 0.06 * dice(seed + k * 3));
        let at = Vec3::new(a.cos() * 0.27, 0.0, a.sin() * 0.27);
        g.tex(Tex::Sand).lathe(at, &[(r * 0.7, 0.0), (r * 0.85, h * 0.5), (r * 1.15, h), (r * 0.8, h + 0.05), (r * 0.7, h * 0.6), (0.0, h * 0.55)], 16, mix(c, lighten(c, 0.3), dice(k + seed)));
    }
    g
}

/// Coral cerebro: una bola llena de surcos.
fn brain(c: Color) -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Sand).surface(56, 24, true, |u, v| {
        let d = sphere_dir(u, v * 0.5 + 0.5);
        d * (0.8 + 0.035 * (d.x * 17.0 + (d.z * 13.0).sin() * 2.4).sin())
    }, |p, _| if (p.x / 0.8 * 17.0 + (p.z / 0.8 * 13.0).sin() * 2.4).sin() > 0.0 { lighten(c, 0.28) } else { darken(c, 0.14) });
    g
}

/// Alga larga y ondulada, para que se meza desde el suelo.
fn kelp(seed: usize, h: f32) -> Geo {
    let mut g = Geo::new();
    let c = mix(hex(0x3f9a4a), hex(0xa8b83a), dice(seed));
    for k in 0..3usize {
        let (a, h) = (k as f32 * 2.1 + seed as f32, h * (0.7 + 0.3 * dice(seed + k)));
        let at = Vec3::new(a.cos() * 0.16, 0.0, a.sin() * 0.16);
        let (sin, cos) = (a * 1.7).sin_cos();
        for flip in [1.0f32, -1.0] {
            g.tex(Tex::Leaf).surface(3, 14, false, |u, v| {
                let w = 0.17 * (1.0 - v).powf(0.6) * (0.6 + 0.4 * (v * 22.0).sin().abs()) * (u * 2.0 - 1.0) * flip;
                let bend = 0.22 * (v * 5.0 + a).sin() * v;
                at + Vec3::new(w * cos + bend, v * h, w * sin + bend * 0.5)
            }, |p, _| lighten(c, 0.35 * (p.y / h).clamp(0.0, 1.0)));
        }
    }
    g
}

/// Estrella de mar tumbada.
fn starfish(c: Color) -> Geo {
    let mut g = Geo::new();
    for k in 0..5 {
        let a = k as f32 * TAU / 5.0;
        g.tex(Tex::Sand).capsule(Vec3::Y * 0.06, Vec3::new(a.cos() * 0.34, 0.04, a.sin() * 0.34), 0.12, 0.05, c);
    }
    g.ball(Vec3::Y * 0.08, 0.13, lighten(c, 0.2));
    g
}

/// Proa de un barco hundido, con las cuadernas al aire.
fn wreckage() -> Geo {
    let mut g = Geo::new();
    let wood = hex(0x8a6a4a);
    let section = |x: f32, a: f32| {
        let w = 1.9 * (1.0 - ((x + 1.0) / 4.4).clamp(0.0, 1.0).powi(2));
        Vec3::new(x, 1.7 - a.cos() * (1.75 - 0.12 * x), a.sin() * w.max(0.04))
    };
    for flip in [1.0f32, -1.0] {
        g.tex(Tex::Wood).surface(24, 14, false, |u, v| section(-1.0 + u * 4.3, (v - 0.5) * 2.9 * flip) , |p, _| if (p.y * 6.0).sin() > 0.75 { darken(wood, 0.35) } else { mix(wood, hex(0x6f8a5a), (0.6 - p.y * 0.4).clamp(0.0, 0.6)) });
    }
    for k in 0..6 {
        let x = -4.6 + 0.75 * k as f32;
        g.tube(&(0..=12).map(|j| section(x.max(-1.0), (j as f32 / 12.0 - 0.5) * 2.6) + Vec3::X * (x + 1.0).min(0.0)).collect::<Vec<_>>(), 0.11, darken(wood, 0.15));
    }
    g.capsule(Vec3::new(-4.8, 0.05, 0.0), Vec3::new(3.0, 0.05, 0.0), 0.16, 0.16, darken(wood, 0.25));
    g.capsule(Vec3::new(3.0, 2.8, 0.0), Vec3::new(5.4, 4.2, 0.0), 0.14, 0.07, wood);
    g.capsule(Vec3::new(-1.4, 0.2, 0.0), Vec3::new(-2.4, 5.4, 0.7), 0.17, 0.11, wood);
    g.capsule(Vec3::new(-2.0, 3.9, -1.2), Vec3::new(-2.3, 4.1, 2.2), 0.08, 0.08, wood);
    g.tex(Tex::Cloth).surface(8, 6, false, |u, v| Vec3::new(-2.0 - 0.3 * u + 0.25 * (v * 4.0).sin(), 3.9 - 1.9 * v * (0.75 + 0.25 * (u * 9.0).sin()), -1.0 + 2.9 * u), |_, _| hex(0xd8d2b8));
    g.surface(8, 6, false, |u, v| Vec3::new(-2.3 + 0.3 * u + 0.25 * (v * 4.0).sin() - 0.02, 3.9 - 1.9 * v * (0.75 + 0.25 * ((1.0 - u) * 9.0).sin()), 1.9 - 2.9 * u), |_, _| hex(0xb8b498));
    g
}

/// Escafandra: burbuja de cristal con su collar, y la bombona a la espalda.
fn gear(kit: &mut Kit, c: Color) -> Vec<Entity> {
    let m = kit.material("arrecife-casco", hex(0xd8f6ff), |c| StandardMaterial { base_color: c.with_alpha(0.2), alpha_mode: AlphaMode::Blend, unlit: true, ..default() });
    let bubble = kit.cached("arrecife-casco", || { let mut g = Geo::new(); g.ellipsoid(Vec3::ZERO, Vec3::new(0.5, 0.52, 0.5), Color::WHITE); g });
    let glass = kit.commands.spawn((Mesh3d(bubble), MeshMaterial3d(m), Transform::from_xyz(0.0, 1.68, 0.03), NotShadowCaster)).id();
    let mut g = Geo::new();
    g.tex(Tex::Metal).capsule(Vec3::new(-0.12, 0.95, -0.26), Vec3::new(-0.12, 1.3, -0.26), 0.11, 0.11, GOLD).capsule(Vec3::new(0.12, 0.95, -0.26), Vec3::new(0.12, 1.3, -0.26), 0.11, 0.11, GOLD);
    g.tex(Tex::Plain).rounded_box(Vec3::new(0.0, 1.12, -0.27), Vec3::new(0.26, 0.05, 0.13), 0.03, c);
    g.torus(Vec3::new(0.0, 1.35, 0.0), 0.2, 0.05, c);
    // Dos destellos en lo alto del cristal, fuera de la cara.
    for (x, y, size) in [(-0.31f32, 2.06f32, 0.08f32), (-0.41, 1.92, 0.04)] {
        g.tex(Tex::Lamp).ellipsoid(Vec3::new(x, y, 0.12), Vec3::new(size * 0.6, size, 0.03), Color::WHITE);
    }
    vec![glass, kit.toy(g, Transform::IDENTITY)]
}

// ---------------------------------------------------------------- Decorado

/// Altura del fondo: llano en el centro y, detrás y a los lados, paredes de arrecife.
fn seabed(p: Vec2) -> f32 {
    let out = Vec2::new((p.x.abs() - 9.6).max(0.0) * 0.75, if p.y < 0.0 { (-p.y - 6.0).max(0.0) } else { (p.y - 7.5).max(0.0) * 0.4 }).length();
    let k = (out / 9.0).clamp(0.0, 1.0);
    0.05 * (p.x * 1.6 + (p.y * 0.8).sin()).sin() * (1.0 - k) + k * k * (3.0 - 2.0 * k) * (3.6 + 2.6 * wobble(p * 2.4, 12)) + 0.5 * wobble(p * 6.0, 5) * k - 0.04
}

/// Dibujo de los reflejos del sol en el agua, que encaja al repetirse.
fn caustics() -> Image {
    const S: usize = 160;
    const N: i32 = 5;
    let mut data = Vec::with_capacity(S * S * 4);
    for y in 0..S {
        for x in 0..S {
            let p = Vec2::new(x as f32, y as f32) / S as f32 * N as f32;
            let (mut a, mut b) = (9.0f32, 9.0f32);
            for j in -1..=1 {
                for i in -1..=1 {
                    let c = Vec2::new(p.x.floor(), p.y.floor()) + Vec2::new(i as f32, j as f32);
                    let k = (c.x as i32).rem_euclid(N) as usize + (c.y as i32).rem_euclid(N) as usize * N as usize;
                    let d = (c + Vec2::new(dice(k + 700), dice(k + 800))).distance(p);
                    (a, b) = if d < a { (d, a) } else { (a, b.min(d)) };
                }
            }
            let v = (1.0 - (b - a) / 0.24).clamp(0.0, 1.0).powf(2.2);
            let v = (v * 255.0) as u8;
            data.extend([v, v, v, 255]);
        }
    }
    let mut image = Image::new(Extent3d { width: S as u32, height: S as u32, depth_or_array_layers: 1 }, TextureDimension::D2, data, TextureFormat::Rgba8UnormSrgb, RenderAssetUsages::RENDER_WORLD);
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor { address_mode_u: ImageAddressMode::Repeat, address_mode_v: ImageAddressMode::Repeat, ..ImageSamplerDescriptor::linear() });
    image
}

fn scenery(kit: &mut Kit) -> Vec<Entity> {
    let floor = |x: f32, z: f32| seabed(Vec2::new(x, z)) - 0.05;
    let set = kit.scenery("pearl_plunder", 0, || {
        let mut g = Geo::new();
        g.tex(Tex::Sand).surface(110, 80, false, |u, v| {
            let p = Vec2::new((u * 2.0 - 1.0) * 36.0, 16.0 - v * 52.0);
            Vec3::new(p.x, seabed(p), p.y)
        }, |p, n| {
            // Arena en lo llano; en las cuestas, roca forrada de vida.
            let k = ((p.y - 0.5) / 1.8).clamp(0.0, 1.0);
            let rock = mix(mix(hex(0x7a86b8), hex(0xc88aa8), 0.5 + 0.5 * (p.x * 0.7 + p.z * 0.4).sin()), hex(0x6fb8a0), 0.5 + 0.5 * (p.z * 0.9 - p.x * 0.3).cos());
            darken(mix(mix(hex(0xf4ecc4), hex(0x8fd8cc), ((4.0 - p.z) / 14.0).clamp(0.1, 0.8)), rock, k), 0.25 * (1.0 - n.y))
        });
        let hues = [hex(0xff6a7a), hex(0xffa23e), hex(0xf07ac8), hex(0x9a7af0), hex(0xffd24a), hex(0x4ad0c0)];
        // Coral por las laderas, cuanto más atrás más grande.
        for k in 0..95usize {
            let (x, z) = if k % 3 == 0 {
                let s = if k % 2 == 0 { -1.0f32 } else { 1.0 };
                (s * (10.6 + 8.0 * dice(k + 11)), 7.0 - 17.0 * dice(k + 51))
            } else {
                (-19.0 + 38.0 * dice(k + 11), -7.0 - 9.0 * dice(k + 51))
            };
            let c = hues[(dice(k + 91) * 6.0) as usize % 6];
            let s = 0.9 + 1.0 * dice(k + 7);
            let piece = match k % 5 {
                0 => branches(c, k),
                1 => sea_fan(c, k),
                2 => sponges(c, k),
                3 => brain(c),
                _ => branches(lighten(c, 0.15), k + 200),
            };
            g.append(&piece, put(x, floor(x, z), z, (dice(k) - 0.5) * 1.6, s));
        }
        // Entre almeja y almeja, detalles pequeños que no estorban.
        for k in 0..26usize {
            let (x, z) = (-9.0 + 18.0 * dice(k + 210), -5.6 + 11.5 * dice(k + 260));
            if SPOTS.iter().any(|s| s.distance(Vec2::new(x, z)) < 1.35) {
                continue;
            }
            let c = hues[k % 6];
            match k % 4 {
                0 => { g.append(&starfish(c), put(x, 0.0, z, k as f32, 0.9)); }
                1 => { g.append(&props::rock(hex(0xb8c4d0), k as f32), put(x, 0.05, z, k as f32, 0.6 + 0.5 * dice(k))); }
                2 => { g.append(&brain(c), put(x, -0.08, z, 0.0, 0.34)); }
                _ => { g.append(&sponges(c, k), put(x, 0.0, z, 0.0, 0.42)); }
            }
        }
        // Ruinas, un cofre reventón y el barco.
        for (x, z, h, tilt) in [(-12.4f32, -5.2f32, 3.6f32, 0.1f32), (-10.6, -7.6, 2.3, -0.12), (-14.6, -7.2, 4.4, 0.05)] {
            g.append(&column(h, 0.5, hex(0xd8e0d8)), xyz(x, floor(x, z) - 0.3, z).with_rotation(Quat::from_rotation_z(tilt)));
        }
        g.append(&column(3.2, 0.45, hex(0xc8d4d0)), xyz(-10.9, 0.45, -1.6).with_rotation(Quat::from_rotation_y(0.5) * Quat::from_rotation_z(PI / 2.0 - 0.08)));
        g.append(&wreckage(), xyz(12.4, floor(12.4, -11.0) - 0.7, -11.0).with_rotation(Quat::from_rotation_y(0.5) * Quat::from_rotation_z(0.16) * Quat::from_rotation_x(-0.22)).with_scale(Vec3::splat(1.35)));
        g.append(&props::chest(), put(10.4, floor(10.4, -1.6), -1.6, -0.7, 1.3));
        for k in 0..16usize {
            let p = Vec3::new(9.5 + 1.6 * dice(k + 1), 0.05, -0.9 + 1.3 * dice(k + 31));
            g.tex(Tex::Metal).cylinder(p, 0.12, 0.04, 0.01, GOLD);
        }
        g
    });
    let mut kids = vec![set, crate::sky::dome(kit, WATER, hex(0x86ecff))];
    // Reflejos del sol, dos capas que se cruzan.
    let image = kit.images.add(caustics());
    let sheet = kit.meshes.add(Rectangle::new(44.0, 28.0));
    for (k, v) in [Vec2::new(0.021, 0.013), Vec2::new(-0.017, 0.019)].into_iter().enumerate() {
        let m = kit.materials.add(StandardMaterial { base_color: Color::linear_rgb(0.2, 0.27, 0.2), base_color_texture: Some(image.clone()), unlit: true, alpha_mode: AlphaMode::Add, ..default() });
        let at = Transform::from_xyz(0.0, 0.1 + 0.02 * k as f32, -1.0).with_rotation(Quat::from_rotation_x(-PI / 2.0));
        kids.push(kit.commands.spawn((Mesh3d(sheet.clone()), MeshMaterial3d(m), at, NotShadowCaster, Caustic(v))).id());
    }
    // Rayos de sol desde la superficie.
    let light = light_material(kit);
    for k in 0..7usize {
        let at = Vec3::new(-13.0 + 4.4 * k as f32, 15.0, -8.5 - 3.0 * dice(k));
        let q = Quat::from_rotation_z(-0.28 - 0.1 * dice(k + 4));
        let mut b = beam(hex(0x9ff4ff), 17.0, 1.4 + 1.2 * dice(k + 8));
        b.paint(|p, _| hex(0x9ff4ff).with_alpha(0.16 * (1.0 + p.y / 17.0).clamp(0.0, 1.0).powf(0.6)));
        let e = kit.geo(b, &light, Transform::from_translation(at).with_rotation(q));
        kit.commands.entity(e).insert((NotShadowCaster, Sway { base: q, axis: Vec3::Z, amp: 0.06, speed: 0.5 + 0.2 * dice(k), phase: k as f32 }));
        kids.push(e);
    }
    // Bosque de algas.
    let toy = kit.mats.toy.clone();
    for k in 0..34usize {
        let s = if k % 2 == 0 { -1.0f32 } else { 1.0 };
        let (x, z) = if k < 22 { (s * (9.8 + 6.0 * dice(k + 3)), 6.4 - 13.0 * dice(k + 23)) } else { (-15.0 + 30.0 * dice(k + 3), -8.2 - 4.0 * dice(k + 23)) };
        let mesh = kit.cached_kind("arrecife-alga", k % 5, || kelp(k % 5, 2.6 + 0.5 * (k % 5) as f32));
        let q = Quat::from_rotation_y(k as f32);
        let at = Transform::from_xyz(x, floor(x, z), z).with_rotation(q);
        kids.push(kit.commands.spawn((Mesh3d(mesh), MeshMaterial3d(toy.clone()), at, Sway { base: q, axis: Vec3::Z, amp: 0.16, speed: 1.1 + 0.4 * dice(k), phase: k as f32 * 0.7 })).id());
    }
    // Bancos de peces que van y vienen.
    let kinds = [(hex(0xff9a2e), Color::WHITE, 1.0f32), (hex(0x3f7bff), hex(0xffd23f), 1.35), (hex(0xffd84a), hex(0x2f3a5a), 1.6), (hex(0xff6fa8), hex(0xb48cff), 0.9)];
    for k in 0..9usize {
        let (a, b, tall) = kinds[k % 4];
        let mesh = kit.cached_kind("arrecife-banco", k % 4, || {
            let one = fish(a, b, tall);
            let mut g = Geo::new();
            for j in 0..[7usize, 5, 3, 8][k % 4] {
                g.append(&one, put((dice(j + k) - 0.5) * 3.6, (dice(j * 3 + k) - 0.5) * 1.6, (dice(j * 5 + k) - 0.5) * 2.0, (dice(j) - 0.5) * 0.3, 0.55 + 0.3 * dice(j + 9)));
            }
            g
        });
        let s = if k % 2 == 0 { 1.0f32 } else { -1.0 };
        let at = Vec3::new(-16.0 + 4.1 * k as f32, 2.4 + 3.0 * dice(k + 60), -5.2 - 7.0 * dice(k + 66));
        kids.push(kit.commands.spawn((Mesh3d(mesh), MeshMaterial3d(toy.clone()), Transform::from_translation(at).with_rotation(Quat::from_rotation_y(if s > 0.0 { 0.0 } else { PI })), Cross { velocity: Vec3::X * s * (1.0 + 0.9 * dice(k + 70)), limit: 21.0 })).id());
    }
    let e = kit.toy(turtle(), xyz(-6.0, 4.4, -8.0).with_scale(Vec3::splat(1.5)));
    kit.commands.entity(e).insert(Cross { velocity: Vec3::X * 0.75, limit: 22.0 });
    kids.push(e);
    for (k, (x, y, z)) in [(-9.4f32, 4.2f32, -8.4f32), (7.0, 5.0, -10.0), (1.4, 5.4, -12.0), (12.4, 3.4, 1.0)].into_iter().enumerate() {
        let at = Vec3::new(x, y, z);
        let e = jelly(kit, [hex(0xff9ad8), hex(0xb8a0ff), hex(0x8fe8ff), hex(0xffc49a)][k], Transform::from_translation(at).with_scale(Vec3::splat(1.2 + 0.4 * dice(k))));
        kit.commands.entity(e).insert(Bob { base: at, amp: 0.5, speed: 0.9 + 0.2 * k as f32, phase: k as f32 * 2.0 });
        kids.push(e);
    }
    kids.extend(flurry(kit, 60, hex(0xe0fbff), Vec3::new(17.0, 9.0, 10.0), -0.9, 0.06));
    kids
}

const WATER: Color = hex(0x1c93b4);

/// Bajo el agua: sol verdoso, y lo lejano se pierde en azul.
const REEF: Look = Look { sun: hex(0xe6fff0), lux: 9_200.0, ambient: hex(0xa8ecff), brightness: 950.0, haze: Color::srgb(0.12, 0.6, 0.74), fog: (11.0, 52.0), tint: Color::WHITE, graded: true, reach: 95.0 };

/// Postura de quien bucea: inclinado hacia donde va, con el cuerpo centrado en su sitio.
fn afloat(m: &Mover, t: f32, i: usize, s: f32) -> Transform {
    let k = (m.vel.length() / SWIM).min(1.0);
    let q = Quat::from_rotation_y(m.face) * Quat::from_rotation_x(0.15 + 0.85 * k);
    let mid = Vec3::new(m.at.x, DEEP + 0.09 * (t * 2.0 + i as f32 * 1.7).sin(), m.at.y);
    Transform::from_translation(mid - q * Vec3::Y * 0.9 * s).with_rotation(q).with_scale(Vec3::splat(s))
}

fn diver_size(n: usize) -> f32 {
    if n > 5 { 0.95 } else { 1.12 }
}

fn setup(mut kit: Kit, session: Res<Session>, mut rig: ResMut<CameraRig>, mut mood: ResMut<Mood>) {
    let root = scene_root(&mut kit);
    let n = session.len();
    let reef = Reef::new(n, rand::random);
    let mut kids = scenery(&mut kit);
    for (k, c) in reef.clams.iter().enumerate() {
        kids.push(clam(&mut kit, k, Vec3::new(c.at.x, 0.0, c.at.y), 0.86, 0.0, None));
    }
    for (i, m) in reef.all.iter().enumerate() {
        let e = player(&mut kit, &session, i, afloat(m, 0.0, i, diver_size(n)), Anim::HoldHands);
        name_over(&mut kit, e, i, &session, 2.15);
        let suit = gear(&mut kit, PLAYER_COLORS[i]);
        kit.adopt(e, &suit);
        kids.push(e);
        let mut g = Geo::new();
        halo(&mut g, Vec3::ZERO, 0.7, i);
        let h = kit.toy(g, xyz(m.at.x, 0.12, m.at.y));
        kit.commands.entity(h).insert((NotShadowCaster, Spot(i)));
        kids.push(h);
    }
    kit.adopt(root, &kids);
    rig.cut_to(EYE, LOOK, 0.6);
    mood.cut(REEF);
    kit.commands.insert_resource(Dive { reef, puff: 0.0, last: 99, ended: None });
}

const EYE: Vec3 = Vec3::new(0.0, 8.7, 14.4);
const LOOK: Vec3 = Vec3::new(0.0, 0.75, -0.9);

/// Aro del fondo que marca la vertical de cada uno.
#[derive(Component)]
struct Spot(usize);

type Pieces<'w, 's> = Query<'w, 's, (&'static Piece, &'static mut Transform), (Without<Actor>, Without<Spot>)>;

fn play(mut kit: Kit, mut table: Table, mut s: ResMut<Dive>, mut actors: Query<(&Actor, &mut Transform, &mut AvatarAnim)>, mut spots: Query<(&Spot, &mut Transform), Without<Actor>>, mut pieces: Pieces) {
    let s = &mut *s;
    let (n, t, dt, level) = (table.n(), table.t(), table.dt(), table.level());
    if s.ended.is_none() {
        let pressed = table.pressed();
        let mut sticks = vec![Vec2::ZERO; n];
        let mut press = vec![false; n];
        for i in 0..n {
            (sticks[i], press[i]) = if table.bot(i) { s.reef.think(i, t, level) } else { (table.stick(i), pressed.contains(&i)) };
        }
        let ev = s.reef.step(&sticks, &press, t, dt, rand::random);
        for k in ev.opened {
            let at = s.reef.clams[k].at;
            if s.reef.clams[k].prize == Prize::Gold {
                sfx(&mut kit.commands, Sfx::Bell);
            }
            for j in 0..3 {
                bubble(&mut kit, Vec3::new(at.x + 0.3 * j as f32 - 0.3, 0.6, at.y + 0.3), 0.1 + 0.03 * j as f32, 0.12 * j as f32);
            }
        }
        for (i, k, prize) in ev.got {
            let c = s.reef.clams[k].at;
            let at = Vec3::new(c.x, 0.7, c.y);
            match prize {
                Prize::Crab => {
                    burst(&mut kit, at, hex(0xff5a3a), 12, 0.14, 3.6);
                    pop_text(&mut kit, at + Vec3::Y * 1.7, "¡Ñac! -2", 36.0, hex(0xff4a3a), 1.1);
                    sfx(&mut kit.commands, Sfx::Bonk);
                    sfx(&mut kit.commands, Sfx::Bad);
                    table.rig.shake = 0.12;
                    jolt(&mut kit, i);
                }
                _ => {
                    let gold = prize == Prize::Gold;
                    // La perla sube hasta su dueño.
                    let mesh = kit.cached_kind("arrecife-perla", usize::from(gold), || pearl(gold));
                    let toy = kit.mats.toy.clone();
                    let to = Vec3::new(s.reef.all[i].at.x, 2.3, s.reef.all[i].at.y);
                    let e = kit.commands.spawn((Mesh3d(mesh), MeshMaterial3d(toy), Transform::from_translation(at), Toss { from: at, to, height: 0.5, spin: Vec3::Y * 5.0, t: 0.0, seconds: 0.45, vanish: true })).id();
                    loose(&mut kit, e);
                    burst(&mut kit, at, if gold { hex(0xffd23f) } else { Color::WHITE }, if gold { 18 } else { 9 }, 0.1, 2.8);
                    pop_text(&mut kit, at + Vec3::Y * 0.5, if gold { "+3" } else { "+1" }, if gold { 48.0 } else { 36.0 }, if gold { hex(0xf0a000) } else { accent(i) }, 0.9);
                    sfx(&mut kit.commands, if gold { Sfx::Good } else { Sfx::Pop });
                    kit.commands.write_message(Buzz(i, Haptic::Good));
                }
            }
        }
        // Fallar un manotazo solo remueve el agua.
        for i in (0..n).filter(|i| press[*i]) {
            let m = &s.reef.all[i];
            bubble(&mut kit, Vec3::new(m.at.x, 0.8, m.at.y), 0.12, 0.0);
        }
        if t >= SECONDS {
            s.ended = Some(t);
            let best = s.reef.score.iter().copied().max().unwrap_or(0);
            for i in 0..n {
                table.record(i, s.reef.score[i] as f32);
            }
            if let Some(i) = (0..n).find(|i| s.reef.score[*i] == best) {
                hooray(&mut kit, Vec3::new(s.reef.all[i].at.x, 2.6, s.reef.all[i].at.y));
            }
            sfx(&mut kit.commands, Sfx::Go);
        }
    } else {
        for (i, m) in s.reef.all.iter_mut().enumerate() {
            m.drive(Vec2::ZERO, SWIM, 2.0, dt);
            m.face = turn_to(m.face, 0.2 * (i as f32).sin(), 4.0 * dt);
        }
    }
    let left = (SECONDS - s.ended.unwrap_or(t)).max(0.0).ceil() as u32;
    if left != s.last {
        if left == FRENZY as u32 {
            shout(&mut kit.commands, "¡Marea de perlas!", hex(0xffb81f), 1.1);
            sfx(&mut kit.commands, Sfx::Bell);
        } else if left <= 3 && left > 0 {
            sfx(&mut kit.commands, Sfx::Tick);
        }
        s.last = left;
    }
    for (piece, mut p) in &mut pieces {
        match *piece {
            Piece::Lid(k) => {
                let c = &s.reef.clams[k];
                // Antes de abrirse, tiembla: así da tiempo a llegar.
                let soon = !c.open && c.len - c.t < 0.45;
                *p = lid_at(if soon { 0.05 + 0.04 * (t * 50.0).sin() } else { c.gape() });
            }
            Piece::Prize(k, prize) => {
                let c = &s.reef.clams[k];
                let on = c.open && !c.empty && c.prize == prize && c.gape() > 0.02;
                *p = Transform::from_translation(INSIDE).with_scale(if on { Vec3::splat(0.35 + 0.65 * c.gape()) } else { HIDDEN });
                if prize == Prize::Crab && on {
                    // Se va creciendo hasta que salta.
                    let k = (c.t / LUNGE).min(1.0);
                    p.translation.y += 0.12 * (t * 16.0).sin().abs() * k;
                    p.rotation = Quat::from_rotation_z(0.16 * (t * 13.0).sin());
                    p.scale *= 1.0 + 0.2 * k;
                } else {
                    p.rotation = Quat::from_rotation_y(t * 1.4);
                }
            }
            Piece::Shine(k) => {
                let c = &s.reef.clams[k];
                let on = c.open && !c.empty && c.prize == Prize::Gold;
                p.scale = if on { Vec3::splat(c.gape().max(1e-3)) * Vec3::new(1.0, 0.9 + 0.12 * (t * 7.0).sin(), 1.0) } else { HIDDEN };
            }
        }
    }
    for (spot, mut p) in &mut spots {
        let m = &s.reef.all[spot.0];
        (p.translation.x, p.translation.z) = (m.at.x, m.at.y);
    }
    s.puff -= dt;
    let breathe = s.puff <= 0.0;
    if breathe {
        s.puff = 0.55;
    }
    let best = s.reef.score.iter().copied().max().unwrap_or(0);
    for (a, mut p, mut anim) in &mut actors {
        let i = a.0;
        let m = &s.reef.all[i];
        *p = afloat(m, t, i, diver_size(n));
        if m.stun > 0.0 {
            p.rotation *= Quat::from_rotation_z(0.5 * (t * 15.0).sin() * (m.stun / STUN));
        }
        anim.play(match s.ended {
            Some(_) if s.reef.score[i] == best => Anim::Party,
            Some(_) => Anim::Wave,
            None if m.stun > 0.0 => Anim::Shock,
            None if m.wait > 0.12 => Anim::Aim,
            None if m.vel.length() > 0.8 => Anim::Climb,
            None => Anim::HoldHands,
        });
        if breathe && (i + s.last as usize).is_multiple_of(2) {
            let head = p.transform_point(Vec3::Y * 1.75);
            bubble(&mut kit, head, 0.09 + 0.04 * rand::random::<f32>(), 0.0);
        }
    }
    // La cámara acompaña al grupo sin perder ninguna almeja de vista.
    let mid = s.reef.all.iter().map(|m| m.at).sum::<Vec2>() / n as f32;
    let drift = Vec3::new(mid.x * 0.1, 0.0, mid.y * 0.06);
    table.rig.aim(EYE + drift * 1.6, LOOK + drift, 0.6);
    table.rig.speed = 1.6;
    table.clock(left.to_string());
    for i in 0..n {
        let m = s.reef.all[i].clone();
        table.score(i, counted(s.reef.score[i], "punto", "puntos"));
        let (text, ready) = match s.reef.within(i).map(|k| s.reef.clams[k].prize) {
            _ if s.ended.is_some() => ("¡A la superficie!", false),
            _ if m.stun > 0.0 => ("¡Ñac! Te ha mordido", false),
            Some(Prize::Crab) => ("¡Un cangrejo! ¡Aléjate!", true),
            Some(Prize::Gold) => ("¡Dorada! ¡Cógela ya!", true),
            Some(Prize::White) => ("¡Toca y coge la perla!", true),
            None => ("Busca una almeja abierta", true),
        };
        let label = table.run.id.info().button.to_string();
        table.pad(i, text, s.ended.is_none(), Pad::Steer { action: Some(label), ready, hold: false, flat: false, gauge: None });
    }
    if s.ended.is_some_and(|e| t > e + 2.4) {
        let o = s.reef.outcomes();
        table.run.finish(o);
    }
}

/// Burbuja que sube y se pierde.
fn bubble(kit: &mut Kit, at: Vec3, size: f32, late: f32) {
    let mesh = kit.cached_kind("arrecife-burbuja", (size * 100.0) as usize, || {
        let mut g = Geo::new();
        g.ellipsoid_res(Vec3::ZERO, Vec3::splat((size * 100.0).floor() / 100.0), Color::WHITE, 12, 8);
        g
    });
    let m = kit.material("arrecife-burbuja", Color::WHITE, |_| StandardMaterial { base_color: hex(0xe4fbff).with_alpha(0.6), alpha_mode: AlphaMode::Blend, unlit: true, ..default() });
    let to = at + Vec3::new(0.5 * rand::random::<f32>() - 0.25, 3.0, 0.0);
    let e = kit.commands.spawn((Mesh3d(mesh), MeshMaterial3d(m), Transform::from_translation(at), NotShadowCaster, Toss { from: at, to, height: 0.0, spin: Vec3::ZERO, t: -late, seconds: 1.7, vanish: true })).id();
    loose(kit, e);
}

pub fn miniature(kit: &mut Kit, kids: &mut Vec<Entity>) -> (Vec3, Vec3, f32, Color) {
    kids.extend(scenery(kit));
    for (k, (x, z, size, prize)) in [(-1.9f32, 1.7f32, 1.15f32, Prize::Gold), (2.7, 1.4, 1.05, Prize::Crab), (0.6, -2.6, 0.95, Prize::White), (-5.0, -2.2, 0.95, Prize::White)].into_iter().enumerate() {
        kids.push(clam(kit, k, Vec3::new(x, 0.0, z), size, 0.85, Some(prize)));
    }
    for (i, (x, y, z, yaw, lean, anim)) in [(-3.4f32, 1.5f32, 1.2f32, 0.8f32, 0.7f32, Anim::Climb), (3.7, 2.1, -0.3, -0.45, 0.1, Anim::Shock)].into_iter().enumerate() {
        let e = kit.avatar_playing(&dressed(i, [3, 6][i]), xyz(x, y, z).with_rotation(Quat::from_rotation_y(yaw) * Quat::from_rotation_x(lean)).with_scale(Vec3::splat(1.3)), anim, 0.35);
        let suit = gear(kit, PLAYER_COLORS[i]);
        kit.adopt(e, &suit);
        kids.push(e);
    }
    let one = kit.toy(fish(hex(0xff9a2e), Color::WHITE, 1.1), put(0.7, 3.3, 1.2, 0.3, 1.0));
    let two = kit.toy(fish(hex(0x3f7bff), hex(0xffd23f), 1.35), put(-0.5, 4.2, -0.6, PI + 0.2, 1.1));
    kids.extend([one, two]);
    (Vec3::new(0.2, 4.6, 9.8), Vec3::new(0.2, 1.7, 0.0), 0.62, WATER)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn still(n: usize) -> Reef {
        let mut r = Reef::new(n, || 0.5);
        r.clams.iter_mut().for_each(|c| c.len = 1e6);
        r
    }

    fn open(r: &mut Reef, k: usize, prize: Prize) {
        r.clams[k] = Clam { open: true, t: 0.6, len: 3.0, prize, empty: false, ..r.clams[k].clone() };
    }

    #[test]
    fn pearls_score_and_empty_the_clam() {
        let mut r = still(2);
        for (prize, total) in [(Prize::White, 1), (Prize::Gold, 4)] {
            open(&mut r, 0, prize);
            r.all[0] = Mover::new(r.clams[0].at + Vec2::X * 0.8);
            r.all[1] = Mover::new(r.clams[0].at + Vec2::X * -1.2);
            // Los dos a la vez: se la lleva quien está más cerca, y solo uno.
            let e = r.step(&[Vec2::ZERO; 2], &[true; 2], 1.0, 0.01, || 0.5);
            assert_eq!(e.got, [(0, 0, prize)]);
            assert_eq!(r.score, [total, 0]);
            assert!(!r.clams[0].ready());
        }
        // Cerrada o lejos no hay nada que coger.
        r.all[0] = Mover::new(r.clams[1].at);
        assert!(r.step(&[Vec2::ZERO; 2], &[true; 2], 1.0, 0.01, || 0.5).got.is_empty());
    }

    #[test]
    fn crabs_bite_who_touches_and_who_lingers() {
        let mut r = still(1);
        r.score[0] = 1;
        open(&mut r, 0, Prize::Crab);
        r.all[0] = Mover::new(r.clams[0].at + Vec2::X * 1.3);
        assert!(r.step(&[Vec2::ZERO], &[false], 1.0, 0.01, || 0.5).got.is_empty());
        assert_eq!(r.step(&[Vec2::ZERO], &[true], 1.0, 0.01, || 0.5).got, [(0, 0, Prize::Crab)]);
        assert_eq!(r.score, [0], "no se baja de cero");
        assert!(r.all[0].stun > 1.0);
        // Y sin tocar nada: primero amenaza y luego se lanza.
        let mut r = still(1);
        r.score[0] = 5;
        open(&mut r, 0, Prize::Crab);
        r.all[0] = Mover::new(r.clams[0].at);
        let mut when = None;
        for k in 0..100 {
            let e = r.step(&[Vec2::ZERO], &[false], 1.0, 0.01, || 0.5);
            when = when.or((!e.got.is_empty()).then_some(0.6 + k as f32 * 0.01));
        }
        assert!((LUNGE - 0.03..LUNGE + 0.03).contains(&when.unwrap()), "{when:?}");
        assert_eq!(r.score, [3]);
    }

    #[test]
    fn clams_open_and_close_with_a_warning() {
        let mut r = Reef::new(8, || 0.3);
        assert_eq!(r.clams.len(), 11);
        let (mut opened, mut top) = (0, 0.0f32);
        for k in 0..3000 {
            let e = r.step(&[Vec2::ZERO; 8], &[false; 8], k as f32 * 0.01, 0.01, || 0.3);
            opened += e.opened.len();
            top = r.clams.iter().map(Clam::gape).fold(top, f32::max);
            assert!(r.clams.iter().all(|c| (0.0..=1.0).contains(&c.gape())));
        }
        assert!((50..160).contains(&opened) && top > 0.99, "{opened}");
        assert!([0.0, 0.5, 0.9].map(|d| Prize::roll(d, false)) == [Prize::Gold, Prize::White, Prize::Crab]);
        assert!(Prize::roll(0.2, false) == Prize::White && Prize::roll(0.2, true) == Prize::Gold);
    }

    #[test]
    fn better_bots_catch_more() {
        let run = |level, n: usize| {
            let mut sum = 0;
            for _ in 0..30 {
                let mut r = Reef::new(n, rand::random);
                let mut t = 0.0;
                while t < SECONDS {
                    let (a, b): (Vec<_>, Vec<_>) = (0..n).map(|i| r.think(i, t, level)).unzip();
                    r.step(&a, &b, t, 0.033, rand::random);
                    t += 0.033;
                }
                sum += r.score.iter().sum::<i32>();
            }
            sum as f32 / (30 * n) as f32
        };
        for n in [2, 4, 8] {
            let [a, b, c] = [Difficulty::Easy, Difficulty::Medium, Difficulty::Hard].map(|l| run(l, n));
            println!("{n}: {a:.1} {b:.1} {c:.1}");
            assert!(a > 1.5 && a < b && b < c && c < 30.0, "{n}: {a} {b} {c}");
        }
    }
}
