//! Torre de pizzas: unos mueven la bandeja, otros sueltan los ingredientes y nadie cena.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use super::decor::*;
use super::shared::*;
use super::table::*;
use super::*;
use crate::avatar::{Anim, AvatarAnim};
use crate::booth::dressed;
use crate::network::Pad;
use crate::props;
use crate::textures::Tex;

const SECONDS: f32 = 30.0;
/// Medio recorrido de la bandeja y de la cinta.
const REACH: f32 = 2.15;
const SPEED: f32 = 4.6;
const FALL: f32 = 0.55;
/// Radio en el que un ingrediente se queda sobre la torre.
const CATCH: f32 = 0.8;
const BELT: f32 = 6.1;
/// La bandeja va en alto, sobre la cabeza de quien la lleva.
const TRAY: f32 = 1.72;
/// Medida de cada capa: en escena y en centímetros.
const STEP: f32 = 0.15;
const CM: f32 = 6.0;

/// Centímetros que suma un ingrediente según lo centrado que cae; nada si cae fuera.
fn gain(off: f32) -> Option<f32> {
    let k = off.abs() / CATCH;
    (k <= 1.0).then_some(if k < 0.3 { CM } else { CM * (1.15 - 0.6 * k) })
}

/// Mitad del equipo a la bandeja y mitad a la cinta. Con uno solo, las dos cosas.
fn moves_tray(teams: &Teams, i: usize) -> bool {
    teams.seat(i).is_multiple_of(2)
}

fn drops(teams: &Teams, i: usize) -> bool {
    teams.seat(i) % 2 == 1 || teams.members(teams.side(i)).len() == 1
}

#[derive(Clone, Debug)]
struct Kitchen {
    tray: f32,
    vel: f32,
    /// Posición y sentido del ingrediente en la cinta; `None` mientras sale otro.
    ready: Option<f32>,
    phase: f32,
    pause: f32,
    /// Lo que está cayendo: dónde y desde cuándo.
    falling: Option<(f32, f32)>,
    height: f32,
    layers: Vec<f32>,
    count: usize,
    /// Qué soltador va ahora.
    turn: usize,
    pace: f32,
}

#[derive(Debug, PartialEq)]
enum News {
    Nothing,
    Landed(f32),
    Missed,
}

impl Kitchen {
    fn new(pace: f32, phase: f32) -> Self {
        Self { tray: 0.0, vel: 0.0, ready: Some(0.0), phase, pause: 0.0, falling: None, height: 0.0, layers: vec![], count: 0, turn: 0, pace }
    }

    fn drop(&mut self) -> bool {
        let Some(x) = self.ready.filter(|_| self.falling.is_none()) else { return false };
        self.falling = Some((x, 0.0));
        self.ready = None;
        self.pause = 0.3;
        self.count += 1;
        self.turn += 1;
        true
    }

    fn step(&mut self, stick: f32, t: f32, dt: f32) -> News {
        self.vel += (stick.clamp(-1.0, 1.0) * SPEED - self.vel) * (1.0 - (-11.0 * dt).exp());
        self.tray = (self.tray + self.vel * dt).clamp(-REACH, REACH);
        // La cinta va y viene, cada vez con más prisa.
        self.phase += dt * self.pace * (1.15 + 0.03 * t);
        self.pause -= dt;
        if self.falling.is_none() && self.pause <= 0.0 {
            self.ready = Some(self.phase.sin() * REACH);
        }
        if let Some((x, age)) = &mut self.falling {
            *age += dt;
            if *age >= FALL {
                let off = *x - self.tray;
                self.falling = None;
                return match gain(off) {
                    Some(cm) => {
                        self.height += cm;
                        self.layers.push(off * 0.55);
                        News::Landed(off)
                    }
                    None => News::Missed,
                };
            }
        }
        News::Nothing
    }
}

#[derive(Resource)]
struct Trattoria {
    teams: Teams,
    side: [Kitchen; 2],
    trays: [Entity; 2],
    loads: [Entity; 2],
    wait: Vec<f32>,
    ended: Option<f32>,
}

fn center(side: usize) -> f32 {
    (side as f32 * 2.0 - 1.0) * 3.4
}

pub fn plugin(app: &mut App) {
    install(app, MinigameId::PizzaTower, setup, play);
}

/// Los cinco ingredientes, en este orden y vuelta a empezar.
fn topping(k: usize) -> Geo {
    let mut g = Geo::new();
    match k % 5 {
        0 => {
            g.tex(Tex::Sand).cylinder(Vec3::ZERO, 0.78, 0.14, 0.06, hex(0xf0c987));
            g.torus(Vec3::Y * 0.09, 0.72, 0.08, hex(0xe0a860));
        }
        1 => {
            g.tex(Tex::Plain).surface(36, 3, true, |u, v| {
                let a = -u * TAU;
                let r = (1.0 - v) * (0.68 + 0.05 * (a * 6.0).sin());
                Vec3::new(a.cos() * r, 0.05 + 0.03 * v, a.sin() * r)
            }, |_, _| hex(0xe2412f));
            g.cylinder(Vec3::ZERO, 0.62, 0.06, 0.03, hex(0xd23626));
        }
        2 => {
            g.tex(Tex::Plain).cylinder(Vec3::ZERO, 0.68, 0.08, 0.035, hex(0xffdf73));
            for j in 0..9 {
                let a = j as f32 * 0.7;
                g.capsule(Vec3::new(a.cos() * 0.66, 0.04, a.sin() * 0.66), Vec3::new(a.cos() * 0.7, -0.08 - 0.09 * dice(j), a.sin() * 0.7), 0.06, 0.045, hex(0xffd45c));
            }
        }
        3 => {
            g.tex(Tex::Plain).cylinder(Vec3::ZERO, 0.66, 0.05, 0.02, hex(0xffd968));
            for j in 0..7 {
                let a = j as f32 * TAU / 6.0;
                let r = if j == 6 { 0.0 } else { 0.42 };
                g.cylinder(Vec3::new(a.cos() * r, 0.04, a.sin() * r), 0.17, 0.07, 0.02, hex(0xc93a34)).ball(Vec3::new(a.cos() * r + 0.05, 0.1, a.sin() * r), 0.03, hex(0xeb7a68));
            }
        }
        _ => {
            g.tex(Tex::Plain).cylinder(Vec3::ZERO, 0.66, 0.05, 0.02, hex(0xffe08a));
            for j in 0..6 {
                let a = j as f32 * TAU / 6.0;
                let at = Vec3::new(a.cos() * 0.4, 0.04, a.sin() * 0.4);
                g.capsule(at, at + Vec3::Y * 0.09, 0.05, 0.05, hex(0xf3e6cf)).ellipsoid(at + Vec3::Y * 0.12, Vec3::new(0.14, 0.08, 0.14), hex(0xd2b08c));
                g.tex(Tex::Leaf).ellipsoid(Vec3::new((a + 0.5).cos() * 0.26, 0.07, (a + 0.5).sin() * 0.26), Vec3::new(0.1, 0.02, 0.06), hex(0x4fae4c)).tex(Tex::Plain);
            }
        }
    }
    g
}

/// Ventana en arco con el anochecer en la bahía y el volcán al fondo; la base queda en el origen.
fn window(g: &mut Geo, at: Vec3) {
    let arch = |r: f32, h: f32| (0..=20).map(move |k| { let a = k as f32 / 20.0 * PI; Vec2::new(a.cos() * r, h + a.sin() * r) }).chain([Vec2::new(-r, 0.0), Vec2::new(r, 0.0)]).collect::<Vec<_>>();
    let z = |d: f32| Transform::from_translation(at + Vec3::Z * d);
    g.tex(Tex::Masonry).prism(&arch(1.32, 1.7), 0.16, z(0.0), hex(0xe9d8bd));
    // El cielo por franjas, del melocotón del horizonte al violeta de arriba.
    let sky = |y: f32| mix(mix(hex(0xff9a5c), hex(0xf0708a), (y / 1.3).clamp(0.0, 1.0)), hex(0x5a4a9c), ((y - 1.1) / 1.6).clamp(0.0, 1.0));
    g.tex(Tex::Lamp).surface(16, 18, false, |u, v| {
        let y = v * 2.78;
        let w = if y < 1.7 { 1.1 } else { (1.21 - (y - 1.7).powi(2)).max(0.0).sqrt() };
        at + Vec3::new((u * 2.0 - 1.0) * w, y, 0.1)
    }, |p, _| darken(sky(p.y - at.y), 0.18));
    g.tex(Tex::Lamp).append(Geo::new().tex(Tex::Lamp).disc_z(Vec3::ZERO, 0.2, hex(0xffe9a8)), z(0.115).mul_transform(xyz(0.42, 1.25, 0.0)));
    g.tex(Tex::Plain).prism(&[Vec2::new(-1.05, 0.55), Vec2::new(-0.35, 1.28), Vec2::new(-0.12, 1.24), Vec2::new(0.08, 1.3), Vec2::new(0.95, 0.55)], 0.02, z(0.12), hex(0x7a4a86));
    g.prism(&[Vec2::new(-1.1, 0.0), Vec2::new(1.1, 0.0), Vec2::new(1.1, 0.62), Vec2::new(-1.1, 0.62)], 0.02, z(0.13), hex(0x4a63a8));
    for k in 0..12 {
        let (x, h) = (-1.0 + 0.18 * k as f32, 0.16 + 0.2 * dice(k + 4));
        g.tex(Tex::Plain).block(at + Vec3::new(x, h, 0.15), Vec3::new(0.085, h, 0.02), mix(hex(0x5a3a5c), hex(0x8a4a5c), dice(k)));
        g.tex(Tex::Lamp).block(at + Vec3::new(x + 0.03, h * 1.35, 0.175), Vec3::new(0.02, 0.03, 0.005), hex(0xffd36a));
    }
    // Parteluz, alféizar y macetas de albahaca.
    g.tex(Tex::Wood).block(at + Vec3::new(0.0, 1.36, 0.19), Vec3::new(0.045, 1.42, 0.04), WALNUT).block(at + Vec3::new(0.0, 1.7, 0.19), Vec3::new(1.12, 0.045, 0.04), WALNUT);
    g.tex(Tex::Masonry).rounded_box(at + Vec3::new(0.0, -0.06, 0.24), Vec3::new(1.5, 0.09, 0.3), 0.04, hex(0xe9d8bd));
    for x in [-0.75f32, 0.75] {
        g.tex(Tex::Concrete).lathe(at + Vec3::new(x, 0.03, 0.32), &[(0.0, 0.0), (0.14, 0.0), (0.2, 0.28), (0.0, 0.28)], 16, hex(0xd8694a));
        for k in 0..9 {
            let a = k as f32 * 2.4;
            g.tex(Tex::Leaf).ellipsoid_res(at + Vec3::new(x + 0.16 * a.cos(), 0.42 + 0.14 * dice(k), 0.32 + 0.14 * a.sin()), Vec3::new(0.11, 0.08, 0.1), mix(hex(0x4fae4c), hex(0x8fd860), dice(k + 8)), 10, 6);
        }
    }
}

/// Pala de hornero con una pizza recién hecha.
fn peel(g: &mut Geo, at: Transform) {
    let mut p = Geo::new();
    p.tex(Tex::Wood).capsule(Vec3::ZERO, Vec3::Y * 2.3, 0.05, 0.045, OAK).rounded_box(Vec3::Y * 2.75, Vec3::new(0.42, 0.5, 0.03), 0.03, lighten(OAK, 0.1));
    g.append(&p, at);
}

fn scenery(kit: &mut Kit) -> Vec<Entity> {
    let set = kit.scenery("pizza_tower", 0, || {
        let mut g = Geo::new();
        g.tex(Tex::Tiles).block(Vec3::new(0.0, -0.1, 0.0), Vec3::new(15.0, 0.1, 8.0), hex(0xd99a74));
        // Pared encalada: cálida donde le da la lumbre y en sombra hacia el techo y los rincones.
        g.tex(Tex::Concrete).surface(60, 30, false, |u, v| Vec3::new((u * 2.0 - 1.0) * 15.0, v * 11.5, -5.6), |p, _| {
            let fire = (-Vec2::new(p.x * 0.23, (p.y - 2.6) * 0.3).length_squared()).exp();
            let lamps = (-Vec2::new((p.x.abs() - 7.2) * 0.32, (p.y - 3.9) * 0.4).length_squared()).exp();
            mix(hex(0xb0603f), hex(0xffd08a), (0.85 * fire + 0.8 * lamps + 0.12).min(1.0))
        });
        for k in 0..34usize {
            // Desconchones que dejan ver el ladrillo.
            let (c, a) = ([(-9.8f32, 6.6f32), (3.6, 6.9), (9.9, 2.6), (-3.4, 2.4)][k % 4], dice(k) * TAU);
            let at = Vec3::new(c.0 + a.cos() * 0.75 * dice(k + 5), c.1 + a.sin() * 0.5 * dice(k + 7), -5.56);
            g.tex(Tex::Brick).rounded_box(at, Vec3::new(0.24, 0.1, 0.05), 0.02, mix(hex(0xc9674a), hex(0xe08c64), dice(k + 2)));
        }
        g.tex(Tex::Tiles).block(Vec3::new(0.0, 0.75, -5.5), Vec3::new(15.0, 0.75, 0.12), hex(0x3f8f86));
        g.tex(Tex::Wood).block(Vec3::new(0.0, 1.55, -5.46), Vec3::new(15.0, 0.07, 0.2), WALNUT);
        // Horno de leña en el centro, con la boca encendida.
        g.tex(Tex::Brick).rounded_box(Vec3::new(0.0, 0.75, -4.5), Vec3::new(2.0, 0.75, 1.0), 0.06, hex(0xc9674a));
        g.surface(36, 16, true, |u, v| {
            let (a, b) = (-u * TAU, v * FRAC_PI_2);
            Vec3::new(a.cos() * b.cos() * 1.85, 1.5 + b.sin() * 1.85, -4.5 + a.sin() * b.cos() * 1.1)
        }, |p, _| if ((p.y * 3.4).floor() as i32) % 2 == 0 { hex(0xdd8560) } else { hex(0xc96a48) });
        g.tex(Tex::Plain).cylinder_z(Vec3::new(0.0, 1.95, -3.45), 0.74, 0.05, hex(0x3a2018)).block(Vec3::new(0.0, 1.72, -3.45), Vec3::new(0.74, 0.23, 0.05), hex(0x3a2018));
        g.tex(Tex::Lamp).disc_z(Vec3::new(0.0, 1.85, -3.385), 0.52, hex(0xd8481c));
        for k in 0..11 {
            // Dovelas del arco de la boca.
            let a = k as f32 / 10.0 * PI;
            g.tex(Tex::Masonry).block_q(Vec3::new(a.cos() * 0.86, 1.95 + a.sin() * 0.86, -3.4), Quat::from_rotation_z(a), Vec3::new(0.12, 0.13, 0.1), hex(0xe9d8bd));
        }
        g.tex(Tex::Wood).rounded_box(Vec3::new(0.0, 1.5, -3.3), Vec3::new(1.5, 0.07, 0.35), 0.03, WALNUT);
        g.tex(Tex::Brick).lathe(Vec3::new(0.0, 3.1, -4.7), &[(0.62, 0.0), (0.42, 0.6), (0.42, 8.0)], 18, hex(0xc9674a));
        for k in 0..9 {
            let (x, y) = (-0.5 + (k % 5) as f32 * 0.25 + 0.12 * (k / 5) as f32, 0.28 + 0.22 * (k / 5) as f32);
            g.tex(Tex::Bark).capsule(Vec3::new(x, y, -3.35), Vec3::new(x, y, -3.9), 0.11, 0.11, hex(0xa4703f)).tex(Tex::Wood).disc_z(Vec3::new(x, y, -3.235), 0.08, hex(0xe8c08a));
        }
        peel(&mut g, xyz(-2.35, 0.0, -4.6).with_rotation(Quat::from_rotation_z(0.1)));
        peel(&mut g, xyz(2.4, 0.0, -4.6).with_rotation(Quat::from_rotation_z(-0.13)));
        // Vigas del techo, con ristras y jamones.
        for k in 0..7 {
            g.tex(Tex::Wood).block(Vec3::new((k as f32 - 3.0) * 4.3 + 2.1, 8.4, -3.0), Vec3::new(0.22, 0.26, 3.0), hex(0x6e4327));
        }
        g.tex(Tex::Wood).block(Vec3::new(0.0, 7.95, -3.9), Vec3::new(15.0, 0.2, 0.22), hex(0x6e4327));
        for (k, x) in [-11.0f32, -8.9, -4.9, -2.2, 2.3, 4.8, 8.8, 11.1].into_iter().enumerate() {
            let top = Vec3::new(x, 7.8, -3.9);
            match k % 4 {
                0 | 2 => for j in 0..7usize {
                    let at = top - Vec3::Y * (0.5 + 0.23 * j as f32) + Vec3::new(0.13 * if j % 2 == 0 { 1.0 } else { -1.0 }, 0.0, 0.0);
                    g.tex(Tex::Plain).ellipsoid_res(at, Vec3::new(0.15, 0.16, 0.14), if k % 4 == 0 { CREAM } else { hex(0xb8566a) }, 12, 8).cone(at + Vec3::Y * 0.1, 0.05, 0.14, OAK);
                },
                1 => for j in 0..12usize {
                    let a = j as f32 * 2.1;
                    let at = top - Vec3::Y * (0.4 + 0.12 * j as f32) + Vec3::new(a.cos() * 0.1, 0.0, a.sin() * 0.1);
                    g.tex(Tex::Plain).tube_tapered(&[at, at + Vec3::new(a.cos() * 0.1, -0.12, a.sin() * 0.1), at + Vec3::new(a.cos() * 0.13, -0.27, a.sin() * 0.1)], |t| 0.05 * (1.0 - 0.8 * t), hex(0xe2321f));
                },
                _ => {
                    g.tex(Tex::Skin).lathe(top - Vec3::Y * 1.75, &[(0.0, 0.0), (0.22, 0.05), (0.32, 0.4), (0.24, 0.85), (0.1, 1.15), (0.07, 1.4), (0.0, 1.42)], 18, hex(0xb0563c));
                }
            }
            g.tex(Tex::Cloth).capsule(top, top - Vec3::Y * 0.4, 0.02, 0.02, CREAM);
        }
        for s in [-1.0f32, 1.0] {
            window(&mut g, Vec3::new(s * 5.0, 2.5, -5.5));
            // Alacena con botes, botellas y cazos de cobre.
            for y in [2.5f32, 3.7, 4.9] {
                g.tex(Tex::Wood).rounded_box(Vec3::new(s * 9.3, y, -5.2), Vec3::new(1.75, 0.06, 0.34), 0.03, WALNUT);
                for k in 0..7usize {
                    let c = [hex(0xe2412f), hex(0x5fae4c), hex(0xffc93a), hex(0xf3e6cf), hex(0x7a3a8c)][(k * 3 + y as usize) % 5];
                    let x = s * 9.3 - 1.45 + k as f32 * 0.48;
                    if (k + y as usize).is_multiple_of(3) {
                        g.tex(Tex::Plain).lathe(Vec3::new(x, y + 0.06, -5.2), &[(0.0, 0.0), (0.13, 0.0), (0.14, 0.42), (0.05, 0.6), (0.045, 0.8), (0.0, 0.8)], 14, [hex(0x2f6a3c), hex(0x7a2438)][k % 2]);
                    } else {
                        g.tex(Tex::Plain).lathe(Vec3::new(x, y + 0.06, -5.2), &[(0.0, 0.0), (0.17, 0.0), (0.18, 0.4), (0.11, 0.5), (0.0, 0.5)], 14, c);
                        g.tex(Tex::Cloth).cylinder(Vec3::new(x, y + 0.55, -5.2), 0.13, 0.05, 0.02, CREAM);
                    }
                }
            }
            for k in 0..4usize {
                let at = Vec3::new(s * (2.35 + 0.42 * k as f32), 5.75, -5.2);
                g.tex(Tex::Metal).capsule(at, at - Vec3::Y * 0.5, 0.025, 0.025, COAL).cylinder_z(at - Vec3::Y * (0.72 + 0.03 * k as f32), 0.2 + 0.035 * k as f32, 0.07, hex(0xe08a4a));
            }
            g.capsule(Vec3::new(s * 2.1, 5.8, -5.2), Vec3::new(s * 3.9, 5.8, -5.2), 0.03, 0.03, COAL);
            // Mesas con mantel a cuadros, pila de cajas y sacos de harina.
            for (x, z) in [(9.6f32, -2.6f32), (10.0, 1.6)] {
                let at = Vec3::new(s * x, 0.0, z);
                g.tex(Tex::Wood).capsule(at, at + Vec3::Y * 0.9, 0.12, 0.12, WALNUT);
                g.tex(Tex::Gingham).lathe(at + Vec3::Y * 0.55, &[(1.28, 0.0), (1.12, 0.38), (0.0, 0.4)], 30, hex(0xf0535a));
                g.append(&{ let mut p = Geo::new(); for j in 0..5 { p.append(&topping(j), xyz(0.0, 0.06 * j as f32, 0.0).with_scale(Vec3::splat(0.8))); } p }, Transform::from_translation(at + Vec3::Y * 1.0));
                // Vela en una botella.
                g.tex(Tex::Plain).lathe(at + Vec3::new(-s * 0.8, 0.95, 0.35), &[(0.0, 0.0), (0.11, 0.0), (0.11, 0.2), (0.04, 0.32), (0.0, 0.32)], 12, hex(0x2f6a3c)).capsule(at + Vec3::new(-s * 0.8, 1.27, 0.35), at + Vec3::new(-s * 0.8, 1.45, 0.35), 0.035, 0.035, CREAM);
                g.tex(Tex::Lamp).ellipsoid(at + Vec3::new(-s * 0.8, 1.55, 0.35), Vec3::new(0.035, 0.075, 0.035), hex(0xffd36a));
                for q in 0..3 {
                    let a = q as f32 * 2.1 + 0.4;
                    g.tex(Tex::Wood).cylinder(at + Vec3::new(a.cos() * 1.75, 0.5, a.sin() * 1.75), 0.34, 0.07, 0.02, OAK).capsule(at + Vec3::new(a.cos() * 1.75, 0.0, a.sin() * 1.75), at + Vec3::new(a.cos() * 1.75, 0.5, a.sin() * 1.75), 0.06, 0.06, WALNUT);
                }
            }
            for k in 0..5usize {
                g.tex(Tex::Cloth).rounded_box(Vec3::new(s * (3.1 + 0.03 * dice(k)), 0.1 + 0.19 * k as f32, -4.4), Vec3::new(0.52, 0.09, 0.52), 0.02, if k % 2 == 0 { CREAM } else { hex(0xf0dcc0) });
            }
            g.tex(Tex::Cloth).ellipsoid(Vec3::new(s * 6.6, 0.5, -4.6), Vec3::new(0.52, 0.62, 0.42), CREAM).ellipsoid(Vec3::new(s * 5.7, 0.42, -4.4), Vec3::new(0.46, 0.5, 0.4), hex(0xf0e0c4));
            g.append(&props::barrel(hex(0x8a3a2c)), put(s * 7.6, 0.0, -4.5, 0.3, 1.0));
            string_lights(&mut g, Vec3::new(s * 13.0, 7.2, -2.2), Vec3::new(0.0, 7.5, -2.6), 0.9);
        }
        // La cinta de cada equipo cuelga del techo con cadenas; abajo, su alfombra.
        for (k, c) in TEAM.into_iter().enumerate() {
            let x = center(k);
            g.tex(Tex::Metal).rounded_box(Vec3::new(x, BELT + 0.66, -0.3), Vec3::new(REACH + 0.85, 0.1, 0.46), 0.05, hex(0x5a4a52));
            for z in [-0.8f32, 0.2] {
                g.tex(Tex::Wood).rounded_box(Vec3::new(x, BELT + 0.68, z), Vec3::new(REACH + 0.95, 0.15, 0.06), 0.05, c);
            }
            for s in [-1.0f32, 1.0] {
                g.tex(Tex::Metal).cylinder_z(Vec3::new(x + s * (REACH + 0.85), BELT + 0.66, -0.3), 0.24, 0.55, hex(0x9aa2b8)).cylinder_z(Vec3::new(x + s * (REACH + 0.85), BELT + 0.66, 0.27), 0.1, 0.05, GOLD);
                for j in 0..9 {
                    let at = Vec3::new(x + s * (REACH + 0.3), BELT + 0.95 + 0.2 * j as f32, -0.3);
                    g.torus_oriented(at, Quat::from_rotation_y(FRAC_PI_2 * (j % 2) as f32) * Quat::from_rotation_x(FRAC_PI_2), 0.09, 0.028, hex(0x7a808c));
                }
            }
            for j in 0..11 {
                g.tex(Tex::Plain).ball(Vec3::new(x - REACH - 0.6 + j as f32 * 0.55, BELT + 0.68, 0.27), 0.05, GOLD);
            }
            g.tex(Tex::Velvet).block(Vec3::new(x, 0.01, 0.4), Vec3::new(REACH + 1.0, 0.012, 1.8), mix(c, Color::WHITE, 0.12));
            g.tex(Tex::Cloth).block(Vec3::new(x, 0.02, 0.4), Vec3::new(REACH + 0.82, 0.012, 1.62), mix(c, Color::WHITE, 0.42));
        }
        g
    });
    let mut kids = vec![set];
    flame(kit, Vec3::new(-0.2, 1.5, -3.36), 1.25, 1_100_000.0, &mut kids);
    flame(kit, Vec3::new(0.25, 1.5, -3.38), 0.95, 0.0, &mut kids);
    flame(kit, Vec3::new(0.02, 1.5, -3.3), 0.7, 0.0, &mut kids);
    for (k, x) in [-7.3f32, 7.3].into_iter().enumerate() {
        let mut l = Geo::new();
        l.tex(Tex::Metal).capsule(Vec3::ZERO, Vec3::Y * 3.4, 0.025, 0.025, COAL).lathe(Vec3::Y * -0.35, &[(0.6, 0.0), (0.5, 0.12), (0.12, 0.42), (0.0, 0.42)], 24, hex(0x3f8f86)).tex(Tex::Lamp).ball(Vec3::Y * -0.28, 0.2, hex(0xffedb8));
        let e = kit.toy(l, xyz(x, 5.2, -1.6));
        kit.commands.entity(e).insert(Sway { base: Quat::IDENTITY, axis: Vec3::Z, amp: 0.035, speed: 1.1, phase: k as f32 * 2.0 });
        kids.push(e);
        kids.push(lamp(kit, Vec3::new(x, 4.6, -1.4), hex(0xffc98a), 1_300_000.0, 13.0));
    }
    kids.push(lamp(kit, Vec3::new(0.0, 7.0, 4.5), hex(0xffe0b8), 900_000.0, 18.0));
    // Harina en el aire y chispas del horno.
    kids.extend(flurry(kit, 34, hex(0xffe8c0), Vec3::new(9.0, 7.5, 3.0), 0.12, 0.022));
    kids.push(crate::sky::dome(kit, hex(0xffc58a), hex(0x6a3a3a)));
    kids
}

/// Bandeja de camarero que se lleva en alto; la torre va encima.
fn tray(c: Color) -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Metal).cylinder(Vec3::Y * (TRAY - 0.1), 1.02, 0.07, 0.03, hex(0xc9cfe0)).torus(Vec3::Y * (TRAY - 0.03), 1.0, 0.06, c);
    g.tex(Tex::Cloth).cylinder(Vec3::Y * (TRAY - 0.16), 0.42, 0.06, 0.02, lighten(c, 0.35));
    g
}

fn setup(mut kit: Kit, session: Res<Session>, run: Res<Run>, mut rig: ResMut<CameraRig>) {
    let root = scene_root(&mut kit);
    let n = session.len();
    let teams = run.teams(n);
    let mut kids = scenery(&mut kit);
    let trays = [0usize, 1].map(|s| kit.toy(tray(TEAM[s]), xyz(center(s), 0.0, 0.0)));
    let loads = [0usize, 1].map(|s| kit.toy(topping(0), xyz(center(s), BELT, 0.0)));
    kids.extend(trays);
    kids.extend(loads);
    for i in 0..n {
        let e = player(&mut kit, &session, i, Transform::from_translation(stand_at(&teams, i, 0.0)).with_scale(Vec3::splat(0.85)), Anim::Idle);
        team_mark(&mut kit, e, i, teams.side(i), &session, 2.3);
        kids.push(e);
    }
    kit.adopt(root, &kids);
    rig.cut_to(Vec3::new(0.0, 4.2, 13.2), Vec3::new(0.0, 3.15, 0.0), 0.62);
    // Del fuego del horno a la sala entera.
    opening(&mut kit, &rig, vec![(Vec3::new(1.4, 2.3, 1.2), Vec3::new(0.0, 1.9, -4.0), 0.6), (Vec3::new(-3.4, 3.0, 7.0), Vec3::new(1.0, 3.6, -1.0), 0.66)], 0.015);
    // El equipo con menos manos tiene una cinta algo más tranquila.
    let size = [teams.members(0).len(), teams.members(1).len()];
    let side = [0usize, 1].map(|s| Kitchen::new(if size[s] < size[1 - s] { 0.9 } else { 1.0 }, s as f32));
    kit.commands.insert_resource(Trattoria { teams, side, trays, loads, wait: vec![0.8; n], ended: None });
}

/// Quien lleva la bandeja va debajo, con los brazos en alto; quien suelta, a un lado con su mando.
fn stand_at(teams: &Teams, i: usize, tray: f32) -> Vec3 {
    let side = teams.side(i);
    let k = (teams.seat(i) / 2) as f32;
    let way = side as f32 * 2.0 - 1.0;
    if moves_tray(teams, i) {
        // Debajo de la bandeja; si son dos, uno a cada lado.
        Vec3::new(center(side) + tray + if teams.members(side).len() > 2 { k * 0.96 - 0.48 } else { 0.0 }, 0.0, 0.0)
    } else {
        Vec3::new(center(side) + way * (2.4 - k * 1.0), 0.0, 1.75)
    }
}

fn play(mut kit: Kit, mut table: Table, mut s: ResMut<Trattoria>, mut actors: Query<(&Actor, &mut Transform, &mut AvatarAnim)>, mut tf: Query<&mut Transform, Without<Actor>>) {
    let s = &mut *s;
    let (n, t, dt, level) = (table.n(), table.t(), table.dt(), table.level());
    let live = t < SECONDS;
    let pressed = table.pressed();
    let mut now_dropper = [0usize; 2];
    for team in 0..2 {
        let all = s.teams.members(team);
        let droppers: Vec<usize> = all.iter().copied().filter(|i| drops(&s.teams, *i)).collect();
        let who = droppers[s.side[team].turn % droppers.len()];
        now_dropper[team] = who;
        let k = &mut s.side[team];
        // Bandeja: la media de quienes la llevan.
        let hands: Vec<f32> = all
            .iter()
            .filter(|i| moves_tray(&s.teams, **i))
            .map(|i| {
                if !table.bot(*i) {
                    return table.stick(*i).x;
                }
                let goal = k.falling.map(|f| f.0).or(k.ready).unwrap_or(0.0);
                let off = by_level(level, [0.6, 0.32, 0.12]) * (t * 1.3 + *i as f32 * 2.0).sin();
                ((goal + off - k.tray) * 3.0).clamp(-1.0, 1.0) * by_level(level, [0.55, 0.75, 0.95])
            })
            .collect();
        let stick = if live { hands.iter().sum::<f32>() / hands.len().max(1) as f32 } else { 0.0 };
        s.wait[who] -= dt;
        let go = live && if table.bot(who) {
            // Suelta cuando lo ve centrado, con más o menos ojo.
            let near = k.ready.is_some_and(|x| (x - k.tray).abs() < by_level(level, [0.75, 0.5, 0.35]));
            near && s.wait[who] <= 0.0
        } else {
            pressed.contains(&who)
        };
        if go && k.drop() {
            sfx(&mut kit.commands, Sfx::Whoosh);
            for i in &droppers {
                s.wait[*i] = by_level(level, [0.75, 0.45, 0.2]) + 0.4 * rand::random::<f32>();
            }
        }
        let kind = k.count.saturating_sub(1);
        let shown = k.falling.map(|f| f.0);
        let top = TRAY + k.layers.len() as f32 * STEP;
        match k.step(stick, t, dt) {
            News::Landed(off) => {
                let slot = k.layers.len() - 1;
                let e = kit.toy(topping(kind), xyz(k.layers[slot], TRAY + slot as f32 * STEP, 0.0));
                kit.adopt(s.trays[team], &[e]);
                let at = Vec3::new(center(team) + k.tray, top + 0.4, 0.4);
                let perfect = off.abs() < CATCH * 0.3;
                pop_text(&mut kit, at, if perfect { "¡Perfecto!" } else { "¡Bien!" }, if perfect { 32.0 } else { 24.0 }, if perfect { GOLD } else { MINT }, 0.7);
                burst(&mut kit, at, hex(0xfff2d0), 6, 0.07, 1.5);
                sfx(&mut kit.commands, if perfect { Sfx::Good } else { Sfx::Pop });
            }
            News::Missed => {
                let x = center(team) + shown.unwrap_or(0.0);
                let e = kit.toy(topping(kind), xyz(x, 0.9, 0.6));
                kit.commands.entity(e).insert((Debris { velocity: Vec3::new(rand::random_range(-1.0..1.0), 1.5, 1.8), spin: Vec3::new(3.0, 0.0, 2.0), floor: Some(0.06) }, Ttl(3.0)));
                loose(&mut kit, e);
                sfx(&mut kit.commands, Sfx::Bad);
                for i in &all {
                    jolt(&mut kit, *i);
                }
            }
            News::Nothing => {}
        }
        // Ingrediente en la cinta o cayendo.
        let k = &s.side[team];
        let next = if k.falling.is_some() { kind } else { k.count };
        if let Ok(mut p) = tf.get_mut(s.loads[team]) {
            let top = TRAY + k.layers.len() as f32 * STEP;
            *p = match (k.falling, k.ready) {
                (Some((x, age)), _) => xyz(center(team) + x, BELT + (top - BELT) * (age / FALL).powi(2), 0.0),
                (None, Some(x)) if live => xyz(center(team) + x, BELT, 0.0).with_rotation(Quat::from_rotation_z(0.08 * (t * 5.0).sin())),
                _ => Transform::from_scale(HIDDEN),
            };
        }
        if go || k.pause > 0.0 && k.pause - dt * 1.5 <= 0.0 {
            // Cambia el dibujo al ingrediente que toca.
            let mesh = kit.cached_kind("ingrediente", next % 5, || topping(next));
            kit.commands.entity(s.loads[team]).insert(Mesh3d(mesh));
        }
        if let Ok(mut p) = tf.get_mut(s.trays[team]) {
            p.translation.x = center(team) + k.tray;
            p.rotation = Quat::from_rotation_z((-k.vel * 0.008 * (1.0 + k.layers.len() as f32 * 0.06)).clamp(-0.09, 0.09));
        }
    }
    let h = [s.side[0].height, s.side[1].height];
    let winner = (h[0] != h[1]).then_some((h[1] > h[0]) as usize);
    // Espera a lo último que cae antes de medir.
    if !live && s.ended.is_none() && s.side.iter().all(|k| k.falling.is_none()) {
        s.ended = Some(t);
        sfx(&mut kit.commands, Sfx::Fanfare);
        for team in 0..2 {
            if winner.is_none_or(|w| w == team) {
                hooray(&mut kit, Vec3::new(center(team), 3.5, 0.5));
            }
        }
    }
    for (a, mut p, mut anim) in &mut actors {
        let i = a.0;
        let team = s.teams.side(i);
        let k = &s.side[team];
        let was = p.translation.x;
        p.translation = stand_at(&s.teams, i, k.tray);
        let mover = moves_tray(&s.teams, i);
        if mover && s.ended.is_none() {
            // A saltitos, y ladeado hacia donde corre.
            let run = ((p.translation.x - was) / dt.max(1e-3) / SPEED).clamp(-1.0, 1.0);
            p.translation.y = 0.07 * (t * 17.0 + i as f32).sin().abs() * run.abs();
        }
        p.rotation = Quat::from_rotation_y(if mover { 0.0 } else { PI * 0.82 * (1.0 - 2.0 * (team == 1) as i32 as f32) });
        anim.play(if s.ended.is_some() {
            p.rotation = Quat::IDENTITY;
            if winner.is_none_or(|w| w == team) { Anim::Party } else { Anim::Sad }
        } else if mover {
            Anim::Hang
        } else if k.falling.is_some() {
            Anim::Slam
        } else {
            Anim::LookUp
        });
    }
    let tall = s.side.iter().map(|k| k.layers.len()).max().unwrap_or(0) as f32 * STEP;
    let up = (tall - 2.4).max(0.0) * 0.5;
    table.rig.speed = 1.5;
    if let (Some(_), Some(w)) = (s.ended, winner) {
        // Con la torre ganadora, de arriba abajo.
        let top = TRAY + s.side[w].layers.len() as f32 * STEP;
        table.rig.aim(Vec3::new(center(w) * 0.75, 1.0 + top * 0.55, 7.0 + top), Vec3::new(center(w), top * 0.55 + 0.1, 0.0), 0.58);
    } else {
        table.rig.aim(Vec3::new(0.0, 4.2 + up, 13.2 + up), Vec3::new(0.0, 3.15 + up * 0.6, 0.0), 0.62);
    }
    table.clock(match s.ended {
        Some(_) => winner.map_or("¡Empate!".into(), |w| format!("¡Gana el equipo {}!", TEAM_NAME[w].to_lowercase())),
        None => format!("{}", (SECONDS - t).max(0.0).ceil()),
    });
    for i in 0..n {
        let team = s.teams.side(i);
        table.score(i, format!("{} cm", h[team].round()));
        let (mover, dropper) = (moves_tray(&s.teams, i), drops(&s.teams, i));
        let mine = now_dropper[team] == i && s.side[team].ready.is_some();
        match (mover, dropper) {
            (true, true) => table.joystick(i, "Coloca la bandeja y suelta el ingrediente", live, Some(("¡SUELTA!", mine))),
            (true, false) => table.joystick(i, "¡Pon la bandeja debajo!", live, None),
            _ => table.pad(i, if now_dropper[team] == i { "¡Suéltalo sobre la bandeja!" } else { "Ahora suelta tu compañero…" }, live && mine, Pad::Mash { label: "¡SUELTA!".into() }),
        }
    }
    if s.ended.is_some_and(|e| t > e + 2.4) {
        (0..n).for_each(|i| table.record(i, h[s.teams.side(i)].round()));
        table.run.finish(s.teams.outcomes(winner, h.map(|h| format!("{} cm", h.round()))));
    }
}

pub fn miniature(kit: &mut Kit, kids: &mut Vec<Entity>) -> (Vec3, Vec3, f32, Color) {
    kids.extend(scenery(kit));
    for team in 0..2usize {
        let x = [-1.75, 1.75][team];
        let t = kit.toy(tray(TEAM[team]), xyz(x, 0.0, 2.4).with_rotation(Quat::from_rotation_z([-0.05, 0.07][team])));
        for k in 0..[13usize, 7][team] {
            let e = kit.toy(topping(k), xyz(0.14 * (k as f32 * 1.7).sin(), TRAY + k as f32 * STEP, 0.0));
            kit.adopt(t, &[e]);
        }
        kids.push(t);
        kids.push(kit.avatar_playing(&dressed(team, [0, 5][team]), put(x, 0.0, 2.4, 0.0, 0.88), Anim::Hang, team as f32));
    }
    kids.push(kit.toy(topping(4), xyz(1.6, 4.0, 2.4).with_rotation(Quat::from_rotation_z(0.25))));
    (Vec3::new(0.0, 2.6, 9.0), Vec3::new(0.0, 2.15, 0.0), 0.6, hex(0xf2a86a))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn centered_toppings_grow_the_tower() {
        assert_eq!(gain(0.0), Some(CM));
        assert!(gain(0.7).unwrap() < gain(0.4).unwrap() && gain(CATCH + 0.05).is_none());
        let mut k = Kitchen::new(1.0, 0.0);
        k.ready = Some(0.1);
        assert!(k.drop() && !k.drop(), "de uno en uno");
        let mut t = 0.0;
        while k.falling.is_some() {
            k.step(0.0, t, 0.02);
            t += 0.02;
        }
        assert!((0.5..0.62).contains(&t) && k.height == CM && k.layers.len() == 1);
        // Si la bandeja se va, al suelo.
        k.tray = -2.0;
        k.falling = Some((1.5, 0.0));
        let missed = (0..40).any(|_| k.step(-1.0, t, 0.02) == News::Missed);
        assert!(missed && k.height == CM);
    }

    #[test]
    fn every_team_has_someone_for_each_job() {
        for n in 2..=8 {
            for seed in 0..8 {
                let teams = Teams::new(n, seed);
                for side in 0..2 {
                    let m = teams.members(side);
                    assert!(m.iter().any(|i| moves_tray(&teams, *i)) && m.iter().any(|i| drops(&teams, *i)));
                    assert!(m.iter().all(|i| moves_tray(&teams, *i) || drops(&teams, *i)), "nadie se queda mirando");
                }
            }
        }
    }
}
