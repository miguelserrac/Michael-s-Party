//! Dormir al bebé: mecer la cuna justo en cada latido. A compás, el corazón se calma; a
//! destiempo, se altera.

use std::f32::consts::PI;

use super::decor::*;
use super::table::*;
use crate::props;
use super::*;
use crate::avatar::{Anim, AvatarAnim};
use crate::booth::dressed;
use crate::network::{Pad, Rhythm};
use crate::textures::Tex;

const GAP: f32 = 2.15;
const LIMIT: f32 = 45.0;
/// Espera a los demás cuando ya se ha dormido el primero.
const GRACE: f32 = 6.0;
/// Pulso con el que empieza y con el que se queda frito.
const AWAKE: f32 = 126.0;
const ASLEEP: f32 = 60.0;
const HIT: f32 = 4.5;
const MISS: f32 = 5.0;
/// Lo que sube por cada latido que se deja pasar.
const SKIP: f32 = 1.5;

/// Corazón de un bebé. `clock` cuenta latidos: cada número entero es uno.
#[derive(Clone, Debug)]
struct Heart {
    bpm: f32,
    clock: f32,
    /// Último latido aprovechado y segundos desde entonces.
    used: i64,
    since: f32,
    asleep: Option<f32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Rock {
    Hit,
    Miss,
    /// Eco de la misma sacudida: ni bien ni mal.
    Echo,
}

impl Heart {
    fn new() -> Self {
        Self { bpm: AWAKE, clock: 0.0, used: 0, since: 9.0, asleep: None }
    }

    fn period(&self) -> f32 {
        60.0 / self.bpm
    }

    /// Margen para acertar, en segundos.
    fn window(&self) -> f32 {
        (0.28 * self.period()).min(0.17)
    }

    /// Avanza y dice si acaba de latir.
    fn advance(&mut self, dt: f32, t: f32) -> bool {
        if self.asleep.is_some() {
            return false;
        }
        self.since += dt;
        let before = self.clock;
        self.clock += dt / self.period();
        // Al cerrarse la ventana de un latido sin mecer, se inquieta un poco. Los dos
        // primeros son para coger el compás.
        let edge = self.window() / self.period();
        let closed = (self.clock - edge).floor();
        if closed > (before - edge).floor() && closed as i64 > self.used && closed > 2.0 {
            self.shift(SKIP, t);
        }
        self.clock.floor() > before.floor()
    }

    fn shift(&mut self, by: f32, t: f32) {
        self.bpm = (self.bpm + by).clamp(ASLEEP, 160.0);
        if self.bpm <= ASLEEP {
            self.asleep = Some(t);
        }
    }

    fn rock(&mut self, t: f32) -> Rock {
        if self.asleep.is_some() || self.since < 0.2 {
            return Rock::Echo;
        }
        let beat = self.clock.round();
        let off = (self.clock - beat).abs() * self.period();
        if off <= self.window() && beat as i64 > self.used {
            (self.used, self.since) = (beat as i64, 0.0);
            self.shift(-HIT, t);
            Rock::Hit
        } else {
            self.shift(MISS, t);
            Rock::Miss
        }
    }
}

#[derive(Resource)]
struct Nursery {
    hearts: Vec<Heart>,
    /// Latido al que apunta cada CPU y con cuánto error.
    aim: Vec<(f32, f32)>,
    /// Balanceo de cada cuna: impulso y último acierto.
    push: Vec<f32>,
    flash: Vec<(f32, bool)>,
    zzz: f32,
}

#[derive(Component, Clone, Copy)]
enum Part {
    Crib(usize),
    Heart(usize),
    /// Aro que se cierra sobre el corazón justo en el latido.
    Cue(usize),
}

/// Cara del bebé: 0 llora, 1 tranquilo, 2 dormido.
#[derive(Component)]
struct Mood3(usize, u8);

pub fn plugin(app: &mut App) {
    install(app, MinigameId::RockBaby, setup, play);
}

/// Habitación de noche: parqué, papel de estrellas, ventanas con luna, lamparitas y peluches.
fn scenery(kit: &mut Kit, n: usize) -> Vec<Entity> {
    let w = (n as f32 * GAP + 8.0).max(18.0);
    let mut kids = vec![kit.scenery("cuarto de los niños", n, || {
        let mut g = Geo::new();
        ground(&mut g, Tex::Parquet, 0.0, 30.0, hex(0xc98f5e));
        wall(&mut g, Tex::Cloth, hex(0x8a97e6), 0.0, 1.1, -2.6, w + 16.0, 7.0);
        // Zócalo de madera blanca.
        wall(&mut g, Tex::Wood, hex(0xf4ecff), 0.0, 0.0, -2.52, w + 16.0, 1.1);
        g.block(Vec3::new(0.0, 1.13, -2.46), Vec3::new(w / 2.0 + 8.0, 0.05, 0.09), Color::WHITE);
        for k in 0..(w as usize * 2) {
            g.block(Vec3::new((k as f32 + 0.5) * 0.62 - w * 0.62, 0.55, -2.5), Vec3::new(0.012, 0.48, 0.02), hex(0xcfc3e8));
        }
        // Papel de estrellas y lunitas.
        for k in 0..(w * 3.0) as usize {
            let (x, y) = ((dice(k) - 0.5) * (w + 10.0), 1.5 + 4.4 * dice(k + 200));
            g.tex(Tex::Plain).prism(&star_outline(5, 0.1, 0.045), 0.02, xyz(x, y, -2.49).with_rotation(Quat::from_rotation_z(dice(k + 9) * 3.0)), hex(0xd9deff));
        }
        // Alfombra redonda.
        g.tex(Tex::Velvet);
        for (r, y, c) in [(w * 0.36, 0.012, hex(0xf2a7c3)), (w * 0.33, 0.018, hex(0xfff0f5)), (w * 0.3, 0.024, hex(0xb9a4ea))] {
            let mut d = Geo::new();
            d.tex(Tex::Velvet).disc(Vec3::ZERO, 1.0, c);
            g.append(&d, xyz(0.0, y, 1.0).with_scale(Vec3::new(r, 1.0, 2.1)));
        }
        for s in [-1.0f32, 1.0] {
            // Ventana con la noche detrás.
            let x = s * w * 0.24;
            g.tex(Tex::Wood).block(Vec3::new(x, 3.55, -2.48), Vec3::new(1.35, 1.25, 0.07), Color::WHITE);
            // Cielo que clarea hacia el horizonte, con sus colinas y un pueblo dormido.
            g.tex(Tex::Lamp).surface(2, 10, false, |u, v| Vec3::new(x + (u - 0.5) * 2.44, 2.43 + 2.24 * v, -2.4), |p, _| mix(hex(0x8f7ae0), hex(0x16205e), ((p.y - 2.5) / 1.5).clamp(0.0, 1.0)));
            for (k, c) in [hex(0x4a58b0), hex(0x34408c)].into_iter().enumerate() {
                let f = k as f32;
                let mut rim: Vec<Vec2> = (0..=16).map(|i| { let u = i as f32 / 16.0; Vec2::new(1.22 - 2.44 * u, 0.42 - 0.17 * f + 0.13 * (u * 6.0 + 2.0 * f + s).sin()) }).collect();
                rim.extend([Vec2::new(-1.22, 0.0), Vec2::new(1.22, 0.0)]);
                g.tex(Tex::Lamp).prism(&rim, 0.01, xyz(x, 2.43, -2.392 + 0.012 * f), c);
            }
            for k in 0..5usize {
                let (hx, hy) = (x - 0.85 + 0.42 * k as f32, 2.6 + 0.06 * dice(k + 3));
                g.tex(Tex::Lamp).block(Vec3::new(hx, hy, -2.37), Vec3::new(0.1, 0.09, 0.008), hex(0x232c68)).block(Vec3::new(hx, hy, -2.36), Vec3::new(0.03, 0.035, 0.008), hex(0xffd27a));
            }
            for k in 0..16 {
                let p = Vec3::new(x + (dice(k + 400 + s as i32 as usize % 5) - 0.5) * 2.2, 2.6 + 1.9 * dice(k + 430), -2.375);
                g.append(&star(0.05 + 0.05 * dice(k), hex(0xfff3c0)), Transform::from_translation(p));
            }
            if s > 0.0 {
                g.append(&moon(hex(0xfff0b0)), xyz(x + 0.42, 4.0, -2.33).with_scale(Vec3::splat(0.46)));
            }
            g.tex(Tex::Wood).block(Vec3::new(x, 3.55, -2.35), Vec3::new(0.04, 1.12, 0.03), Color::WHITE).block(Vec3::new(x, 3.55, -2.35), Vec3::new(1.22, 0.04, 0.03), Color::WHITE);
            for c in [-1.0f32, 1.0] {
                g.append(&curtain(0.75, 2.9, hex(0xf2a7c3)), xyz(x + c * 1.5, 2.1, -2.2));
            }
            g.tex(Tex::Wood).capsule(Vec3::new(x - 2.0, 5.02, -2.2), Vec3::new(x + 2.0, 5.02, -2.2), 0.05, 0.05, OAK);
            // Mesilla con lamparita encendida.
            let x = s * (n as f32 * GAP / 2.0 + 1.0).max(5.0);
            g.tex(Tex::Wood).rounded_box(Vec3::new(x, 0.45, -1.4), Vec3::new(0.55, 0.45, 0.42), 0.05, hex(0xf4ecff));
            for y in [0.28, 0.62] {
                g.block(Vec3::new(x, y, -0.97), Vec3::new(0.44, 0.13, 0.02), Color::WHITE);
                g.tex(Tex::Metal).ball(Vec3::new(x, y, -0.93), 0.04, hex(0xe0b45a)).tex(Tex::Wood);
            }
            g.tex(Tex::Concrete).lathe(Vec3::new(x, 0.9, -1.4), &[(0.0, 0.0), (0.17, 0.0), (0.2, 0.14), (0.06, 0.32), (0.04, 0.5)], 24, hex(0xf2a7c3));
            g.tex(Tex::Lamp).lathe(Vec3::new(x, 1.32, -1.4), &[(0.4, 0.0), (0.24, 0.42), (0.0, 0.42)], 28, hex(0xffcf8a));
            // Peluches, cubos con letras y pelota.
            for (k, (dx, z, c, size)) in [(0.2, 0.1, 0xb87a4a, 1.25), (-0.65, 0.75, 0xf0d9c0, 0.95), (0.85, 0.95, 0x8a9ad8, 0.9)].into_iter().enumerate() {
                g.append(&teddy(hex(c)), put(x + s * dx, 0.0, z, -s * 0.5 + k as f32 * 0.2, size));
            }
            for k in 0..5 {
                let (dx, y) = [(0.0, 0.0), (0.42, 0.0), (0.2, 0.36), (1.0, 0.0), (0.84, 0.0)][k];
                g.tex(Tex::Wood).rounded_box_q(Vec3::new(x - s * 0.9 + s * dx, y + 0.18, 2.0 - 0.3 * (k / 3) as f32), Quat::from_rotation_y(k as f32 * 0.4), Vec3::splat(0.175), 0.03, PLAYER_COLORS[k + 1]);
            }
            g.tex(Tex::Cloth).sphere(Vec3::new(x - s * 0.1, 0.28, 2.3), 0.28, if s > 0.0 { hex(0xffd54a) } else { hex(0xff7a8a) });
        }
        // Balda central con cuentos y más peluches.
        g.tex(Tex::Wood).block(Vec3::new(0.0, 3.0, -2.3), Vec3::new(w * 0.09, 0.05, 0.25), Color::WHITE);
        for k in 0..9 {
            let (x, h) = ((k as f32 - 4.0) * w * 0.017, 0.4 + 0.18 * dice(k + 20));
            g.tex(Tex::Cloth).block(Vec3::new(x, 3.05 + h / 2.0, -2.3), Vec3::new(w * 0.007, h / 2.0, 0.17), PLAYER_COLORS[(k * 3) % 8]);
        }
        g.append(&teddy(hex(0xe8c08a)), put(w * 0.115, 3.05, -2.25, -0.3, 0.6));
        string_lights(&mut g, Vec3::new(-w / 2.0, 5.6, -2.2), Vec3::new(0.0, 5.7, -2.2), 0.45);
        string_lights(&mut g, Vec3::new(0.0, 5.7, -2.2), Vec3::new(w / 2.0, 5.6, -2.2), 0.45);
        g
    })];
    for s in [-1.0f32, 1.0] {
        let x = s * (n as f32 * GAP / 2.0 + 1.0).max(5.0);
        kids.push(lamp(kit, Vec3::new(x, 1.9, -0.7), hex(0xffb765), 520_000.0, 11.0));
    }
    // Caballitos de madera en primer plano, que se mecen solos; con mucha gente, más cerca de la
    // cámara, para no tapar las cunas de las puntas.
    let (front, near) = if n > 5 { (5.2, 0.6) } else { (3.1, 0.74) };
    for s in [-1.0f32, 1.0] {
        let (x, yaw) = (s * ((n as f32 * GAP + 1.4) / 2.0).max(5.2) * near, if s < 0.0 { -0.45 } else { 3.6 });
        let base = Quat::from_rotation_y(yaw);
        let e = kit.toy(pony(if s < 0.0 { hex(0xff8fb0) } else { hex(0x7fd0c0) }), Transform::from_xyz(x, 0.0, front).with_rotation(base).with_scale(Vec3::splat(0.95)));
        kit.commands.entity(e).insert(Sway { base, axis: base * Vec3::Z, amp: 0.11, speed: 1.7, phase: s });
        kids.push(e);
    }
    // El proyector del techo: estrellas de luz que recorren la pared.
    let glow = kit.mats.glow.clone();
    let spark = kit.cached("estrella de luz", || {
        let mut g = Geo::new();
        g.prism(&star_outline(5, 0.17, 0.075), 0.004, Transform::IDENTITY, hex(0xc9d4ff));
        g
    });
    for k in 0..16usize {
        let at = Vec3::new((k as f32 / 15.0 - 0.5) * w, 1.6 + 3.6 * dice(k + 52), -2.47);
        let e = kit.commands.spawn((Mesh3d(spark.clone()), MeshMaterial3d(glow.clone()), Transform::from_translation(at).with_scale(Vec3::splat(0.55 + 0.7 * dice(k))), NotShadowCaster, Cross { velocity: Vec3::X * 0.28, limit: w / 2.0 })).id();
        kids.push(e);
    }
    // La luna entra por las ventanas.
    let light = light_material(kit);
    for s in [-1.0f32, 1.0] {
        let e = kit.geo(beam(hex(0x39406e), 6.4, 1.7), &light, Transform::from_xyz(s * w * 0.24, 4.6, -2.3).with_rotation(Quat::from_rotation_x(-0.75)));
        kit.commands.entity(e).insert(NotShadowCaster);
        kids.push(e);
    }
    kids.push(lamp(kit, Vec3::new(0.0, 4.6, 3.0), hex(0xffd9b0), 700_000.0, 16.0));
    kids
}

/// Caballito balancín de cara a +X.
fn pony(c: Color) -> Geo {
    let mut g = Geo::new();
    let (hide, wood) = (hex(0xfff3e4), hex(0xe3b98a));
    for z in [-0.24f32, 0.24] {
        let arc: Vec<Vec3> = (0..=14).map(|i| { let a = -0.75 + i as f32 / 14.0 * 1.5; Vec3::new(a.sin() * 1.15, 1.2 - a.cos() * 1.15, z) }).collect();
        g.tex(Tex::Wood).tube(&arc, 0.05, c);
        for x in [-0.4f32, 0.4] {
            g.capsule(Vec3::new(x * 1.25, 0.15, z), Vec3::new(x * 0.8, 0.8, z * 0.6), 0.06, 0.085, wood);
        }
    }
    g.tex(Tex::Wood).ellipsoid(Vec3::Y * 0.88, Vec3::new(0.52, 0.24, 0.23), hide);
    g.capsule(Vec3::new(0.36, 0.95, 0.0), Vec3::new(0.62, 1.38, 0.0), 0.19, 0.13, hide).capsule(Vec3::new(0.62, 1.42, 0.0), Vec3::new(0.88, 1.28, 0.0), 0.14, 0.095, hide);
    for k in 0..6 {
        let v = k as f32 / 5.0;
        g.tex(Tex::Hair).ellipsoid_res(Vec3::new(0.18 + 0.38 * v, 1.12 + 0.45 * v, 0.0), Vec3::new(0.12, 0.11, 0.06), c, 12, 8);
    }
    g.tube_tapered(&[Vec3::new(-0.48, 0.95, 0.0), Vec3::new(-0.75, 0.95, 0.0), Vec3::new(-0.85, 0.6, 0.0)], |t| 0.1 - 0.05 * t, c);
    g.tex(Tex::Velvet).rounded_box(Vec3::new(-0.05, 1.1, 0.0), Vec3::new(0.24, 0.05, 0.22), 0.04, c);
    g.tex(Tex::Wood).capsule(Vec3::new(0.56, 1.22, -0.3), Vec3::new(0.56, 1.22, 0.3), 0.035, 0.035, wood);
    for s in [-1.0f32, 1.0] {
        g.tex(Tex::Plain).ball(Vec3::new(0.7, 1.44, s * 0.115), 0.032, COAL);
        g.tex(Tex::Wood).append(Geo::new().tex(Tex::Wood).cone(Vec3::ZERO, 0.05, 0.13, hide), xyz(0.58, 1.52, s * 0.07));
    }
    g
}

/// Cuna mecedora con el frente bajo, para que se vea al bebé. El origen es el eje de giro.
fn crib(c: Color) -> Geo {
    let mut g = Geo::new();
    let wood = hex(0xfff6ec);
    g.tex(Tex::Wood);
    for (z, h) in [(-0.62f32, 0.62f32), (0.62, 0.36)] {
        g.rounded_box(Vec3::new(0.0, 0.32 + h / 2.0, z), Vec3::new(0.5, h / 2.0, 0.04), 0.035, wood);
        // Balancín curvo.
        let arc: Vec<Vec3> = (0..=12).map(|i| { let a = -0.62 + i as f32 / 12.0 * 1.24; Vec3::new(a.sin() * 1.1, 1.13 - a.cos() * 1.1, z) }).collect();
        g.tube(&arc, 0.045, hex(0xe3b98a));
        for x in [-0.36, 0.36] {
            g.capsule(Vec3::new(x, 0.08, z), Vec3::new(x, 0.4, z), 0.04, 0.04, hex(0xe3b98a));
        }
    }
    g.append(&star(0.13, lighten(c, 0.2)), xyz(0.0, 0.52, 0.67));
    for x in [-0.5f32, 0.5] {
        g.tex(Tex::Wood).rounded_box(Vec3::new(x, 0.66, 0.0), Vec3::new(0.035, 0.035, 0.62), 0.03, wood);
        g.rounded_box(Vec3::new(x, 0.36, 0.0), Vec3::new(0.035, 0.035, 0.62), 0.03, wood);
        for k in 0..8 {
            let z = (k as f32 - 3.5) * 0.155;
            g.capsule(Vec3::new(x, 0.36, z), Vec3::new(x, 0.66, z), 0.018, 0.018, wood);
        }
    }
    g.block(Vec3::new(0.0, 0.32, 0.0), Vec3::new(0.5, 0.03, 0.6), hex(0xe3b98a));
    // Colchón, almohada y mantita del color del jugador.
    g.tex(Tex::Cloth).rounded_box(Vec3::new(0.0, 0.42, 0.0), Vec3::new(0.45, 0.09, 0.57), 0.07, Color::WHITE);
    g.rounded_box_q(Vec3::new(0.0, 0.6, -0.4), Quat::from_rotation_x(0.75), Vec3::new(0.38, 0.09, 0.22), 0.08, hex(0xfff3f8));
    g.surface(18, 14, false, |u, v| {
        let (x, z) = ((0.5 - u) * 0.96, -0.12 + v * 0.7);
        let tummy = 0.24 * (-(x * x) / 0.05 - (z - 0.1) * (z - 0.1) / 0.09).exp();
        Vec3::new(x, 0.52 + tummy - 0.2 * (2.0 * x).powi(6) + 0.012 * (z * 40.0).sin(), z)
    }, |p, _| if ((p.x * 7.0).floor() + (p.z * 7.0).floor()) as i32 % 2 == 0 { c } else { lighten(c, 0.35) });
    g
}

/// Cabeza y manitas, recostadas en la almohada. La expresión es una de tres.
fn baby(skin: Color, face: u8) -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Skin).ellipsoid(Vec3::ZERO, Vec3::new(0.25, 0.235, 0.235), skin);
    for x in [-1.0f32, 1.0] {
        g.ball(Vec3::new(x * 0.245, -0.01, 0.0), 0.055, skin);
        g.ellipsoid_res(Vec3::new(x * 0.14, -0.055, 0.185), Vec3::new(0.055, 0.04, 0.03), mix(skin, hex(0xff6f7f), 0.55), 14, 9);
        // Manitas agarradas a la manta.
        g.ball(Vec3::new(x * 0.2, -0.26, 0.16), 0.07, skin);
    }
    g.ball(Vec3::new(0.0, -0.02, 0.235), 0.035, mix(skin, hex(0xff9a9a), 0.3));
    // Rizo y gorrito.
    g.tex(Tex::Hair).tube(&(0..14).map(|i| { let a = i as f32 * 0.55; Vec3::new(a.sin() * 0.05 * (1.0 - i as f32 / 18.0), 0.2 + 0.008 * i as f32, 0.1 + a.cos() * 0.05 * (1.0 - i as f32 / 18.0)) }).collect::<Vec<_>>(), 0.016, hex(0x8a5a34));
    let arc = |c: Vec3, w: f32, h: f32| (0..=8).map(|i| { let k = i as f32 / 4.0 - 1.0; let p = c + Vec3::new(k * w, h * (1.0 - k * k), 0.0); Vec3::new(p.x, p.y, 0.236 * (1.0 - (p.x * p.x) / 0.0625 - (p.y * p.y) / 0.055).max(0.05).sqrt() + 0.004) }).collect::<Vec<_>>();
    g.tex(Tex::Plain);
    for x in [-0.095f32, 0.095] {
        match face {
            // Ojos apretados y lagrimones.
            0 => {
                g.tube(&arc(Vec3::new(x, 0.035, 0.0), 0.05, 0.028), 0.013, COAL);
                g.tube(&[Vec3::new(x * 1.7, 0.12, 0.17), Vec3::new(x * 0.7, 0.085, 0.215)], 0.012, hex(0x8a5a34));
                g.ellipsoid_res(Vec3::new(x * 1.55, -0.03, 0.2), Vec3::new(0.026, 0.045, 0.022), hex(0x8fdcff), 12, 8);
            }
            1 => {
                g.ellipsoid_res(Vec3::new(x, 0.035, 0.215), Vec3::new(0.034, 0.045, 0.02), COAL, 14, 9);
                g.ball(Vec3::new(x + 0.012, 0.053, 0.235), 0.012, Color::WHITE);
            }
            // Dormido: pestañas hacia abajo.
            _ => {
                g.tube(&arc(Vec3::new(x, 0.03, 0.0), 0.05, -0.028), 0.012, COAL);
            }
        }
    }
    match face {
        0 => {
            g.ellipsoid_res(Vec3::new(0.0, -0.115, 0.185), Vec3::new(0.085, 0.07, 0.035), hex(0x8f2338), 18, 11);
            g.ellipsoid_res(Vec3::new(0.0, -0.145, 0.2), Vec3::new(0.05, 0.03, 0.03), hex(0xff8292), 12, 8);
        }
        1 => { g.tube(&arc(Vec3::new(0.0, -0.09, 0.0), 0.075, -0.035), 0.013, hex(0x9a3040)); }
        _ => { g.tube(&arc(Vec3::new(0.0, -0.1, 0.0), 0.045, -0.018), 0.012, hex(0x9a3040)); }
    }
    g
}

/// Móvil de estrellas: brazo fijo y corona que gira.
fn mobile() -> (Geo, Geo) {
    let mut arm = Geo::new();
    arm.tex(Tex::Wood).tube(&[Vec3::new(0.56, 0.35, -0.55), Vec3::new(0.62, 1.2, -0.5), Vec3::new(0.5, 1.62, -0.3), Vec3::new(0.1, 1.72, 0.0)], 0.028, hex(0xe3b98a));
    let mut top = Geo::new();
    top.tex(Tex::Wood).torus(Vec3::ZERO, 0.3, 0.018, hex(0xe3b98a));
    for k in 0..5 {
        let d = Vec2::from_angle(k as f32 * 1.257) * 0.3;
        let y = -0.22 - 0.07 * (k % 2) as f32;
        top.tex(Tex::Plain).capsule(Vec3::new(d.x, 0.0, d.y), Vec3::new(d.x, y, d.y), 0.006, 0.006, Color::WHITE);
        top.append(&star(0.085, [hex(0xffe07a), hex(0xffa8c8), hex(0xa8e0ff)][k % 3]), xyz(d.x, y - 0.07, d.y));
    }
    (arm, top)
}

const HEART_AT: Vec3 = Vec3::new(0.0, 2.62, 0.15);

/// Todo lo de un puesto: cuna con bebé, móvil y corazón.
fn station(kit: &mut Kit, i: usize, x: f32, face: Option<u8>) -> Vec<Entity> {
    let c = PLAYER_COLORS[i];
    let pivot = kit.toy(crib(c), xyz(x, 0.0, 1.1));
    let skin = hex(crate::avatar::spec::SKINS[(i * 2 + 1) % crate::avatar::spec::SKINS.len()]);
    let lying = xyz(0.0, 0.8, -0.27).with_rotation(Quat::from_rotation_x(-0.5));
    for f in 0..3u8 {
        if face.is_none_or(|k| k == f) {
            let b = kit.toy(baby(skin, f), lying);
            kit.commands.entity(b).insert((Mood3(i, f), if face.is_some() || f == 0 { Visibility::Inherited } else { Visibility::Hidden }));
            kit.adopt(pivot, &[b]);
        }
    }
    let (arm, top) = mobile();
    let (arm, top) = (kit.toy(arm, Transform::IDENTITY), kit.toy(top, xyz(0.1, 1.68, 0.0)));
    kit.commands.entity(top).insert(Spin(Vec3::Y * 0.7));
    kit.adopt(pivot, &[arm, top]);
    kit.commands.entity(pivot).insert(Part::Crib(i));
    let h = kit.toy(props::heart(hex(0xff4a68)), Transform::from_translation(HEART_AT + Vec3::X * x).with_scale(Vec3::splat(0.34)));
    kit.commands.entity(h).insert(Part::Heart(i));
    vec![pivot, h]
}

fn setup(mut kit: Kit, session: Res<Session>, mut rig: ResMut<CameraRig>) {
    let root = scene_root(&mut kit);
    let n = session.len();
    let mut kids = scenery(&mut kit, n);
    let glow = kit.mats.glow.clone();
    for (i, x) in row(n, GAP).into_iter().enumerate() {
        kids.push(player(&mut kit, &session, i, xyz(x, 0.0, 0.0), Anim::Rock));
        kids.extend(station(&mut kit, i, x, None));
        let mut g = Geo::new();
        g.torus_oriented(Vec3::ZERO, Quat::from_rotation_x(PI / 2.0), 1.0, 0.045, hex(0xfff0a8));
        let cue = kit.geo(g, &glow, Transform::from_translation(HEART_AT + Vec3::new(x, 0.0, -0.05)).with_scale(Vec3::splat(0.01)));
        kit.commands.entity(cue).insert(Part::Cue(i));
        kids.push(cue);
    }
    kit.adopt(root, &kids);
    front_camera(&mut rig, n as f32 * GAP + 1.4, 9.4, Vec3::new(0.0, 1.35 + 0.13 * n.saturating_sub(4) as f32, 0.3), 2.6);
    // De la luna de la ventana a las cunas.
    let x = (n as f32 * GAP + 8.0).max(18.0) * 0.24;
    opening(&mut kit, &rig, vec![
        (Vec3::new(x - 0.6, 3.5, 2.4), Vec3::new(x + 0.2, 3.7, -2.4), 0.7),
        (Vec3::new(x * 0.5, 3.0, 6.0), Vec3::new(0.0, 1.8, 0.0), 0.66),
    ], 0.012);
    kit.commands.insert_resource(Nursery { hearts: vec![Heart::new(); n], aim: vec![(2.0, 0.0); n], push: vec![0.0; n], flash: vec![(-1.0, true); n], zzz: 0.0 });
}

/// Error de la CPU al seguir el compás, en segundos.
fn slip(level: Difficulty) -> f32 {
    gauss(0.0, by_level(level, [0.125, 0.088, 0.05]))
}

fn play(
    mut kit: Kit,
    mut table: Table,
    mut s: ResMut<Nursery>,
    mut parts: Query<(&Part, &mut Transform)>,
    mut faces: Query<(&Mood3, &mut Visibility)>,
    mut actors: Query<(&Actor, &mut AvatarAnim)>,
) {
    let s = &mut *s;
    let (n, t, dt, level) = (table.n(), table.t(), table.dt(), table.level());
    let xs = row(n, GAP);
    let mut rocks = table.pressed();
    let mut beaten = false;
    for i in 0..n {
        beaten |= s.hearts[i].advance(dt, t) && !table.bot(i);
        if table.bot(i) {
            let h = &s.hearts[i];
            let (beat, err) = s.aim[i];
            if h.clock >= beat + err / h.period() {
                rocks.push(i);
                s.aim[i] = (beat + 1.0, slip(level));
            }
        }
    }
    if beaten {
        sfx(&mut kit.commands, Sfx::Heart);
    }
    for i in rocks {
        let was = s.hearts[i].asleep.is_some();
        match s.hearts[i].rock(t) {
            Rock::Echo => continue,
            r => {
                let good = r == Rock::Hit;
                s.push[i] = if good { 1.0 } else { 1.7 };
                s.flash[i] = (t, good);
                let at = HEART_AT + Vec3::new(xs[i], 0.0, 0.2);
                burst(&mut kit, at, if good { hex(0xff9ab8) } else { hex(0x8f96c8) }, 6, 0.05, 1.6);
                if !good && !table.bot(i) {
                    sfx(&mut kit.commands, Sfx::Bad);
                }
            }
        }
        if !was && s.hearts[i].asleep.is_some() {
            table.record(i, t);
            hooray(&mut kit, HEART_AT + Vec3::X * xs[i]);
            pop_text(&mut kit, Vec3::new(xs[i], 3.3, 0.0), "¡Dormido!", 36.0, accent(i), 2.5);
        }
    }
    // «Zzz» de los que ya duermen.
    if t - s.zzz > 1.1 {
        s.zzz = t;
        for i in (0..n).filter(|i| s.hearts[*i].asleep.is_some()) {
            pop_text(&mut kit, Vec3::new(xs[i] + 0.45, 1.55 + 0.25 * dice((t * 3.0) as usize + i), 1.0), "Zzz", 27.0, hex(0xbfd0ff), 0.9);
        }
    }
    for (p, mut at) in &mut parts {
        match *p {
            Part::Crib(i) => {
                s.push[i] *= (-1.5 * dt).exp();
                let calm = if s.hearts[i].asleep.is_some() { 0.05 } else { 0.0 };
                at.rotation = Quat::from_rotation_z((0.16 * s.push[i] + calm) * (t * 5.2 + i as f32).sin());
            }
            Part::Heart(i) => {
                let h = &s.hearts[i];
                let f = h.clock.fract();
                let thump = (-7.0 * f).exp() + 0.5 * (-9.0 * (f - 0.28).abs() * 2.0).exp();
                let k = if h.asleep.is_some() { 0.05 * (t * 2.0).sin() } else { 0.3 * thump };
                at.scale = Vec3::splat(0.34 * (1.0 + k));
                let (when, good) = s.flash[i];
                let shiver = if !good && t - when < 0.35 { 0.25 * (t * 60.0).sin() } else { 0.0 };
                at.rotation = Quat::from_rotation_z(shiver);
            }
            Part::Cue(i) => {
                let h = &s.hearts[i];
                let k = 1.0 - h.clock.fract();
                at.scale = Vec3::splat(if h.asleep.is_some() || k > 0.75 { 0.001 } else { 0.4 + 0.75 * k });
            }
        }
    }
    let mood = |h: &Heart| if h.asleep.is_some() { 2 } else if h.bpm < 94.0 { 1 } else { 0 };
    for (m, mut v) in &mut faces {
        v.set_if_neq(if mood(&s.hearts[m.0]) == m.1 { Visibility::Inherited } else { Visibility::Hidden });
    }
    for (a, mut anim) in &mut actors {
        anim.play(if s.hearts[a.0].asleep.is_some() { Anim::Party } else { Anim::Rock });
    }
    table.clock(decimal((LIMIT - t).max(0.0), 0));
    for i in 0..n {
        let h = &s.hearts[i];
        let awake = h.asleep.is_none();
        table.score(i, if awake { format!("{:.0} ppm", h.bpm) } else { "¡Dormido!".into() });
        let text = match (awake, mood(h)) {
            (false, _) => "Shhh… ¡se ha dormido!",
            (_, 1) => "Ya casi… sigue el latido",
            _ => "Mece justo en cada latido",
        };
        table.pad(i, text, awake, Pad::Shake { rhythm: Some(Rhythm { beat: h.clock as u32, bpm: h.bpm as u16 }) });
    }
    let first = s.hearts.iter().filter_map(|h| h.asleep).fold(f32::INFINITY, f32::min);
    if t > LIMIT || t > first + GRACE || s.hearts.iter().all(|h| h.asleep.is_some()) {
        table.run.finish(outcomes(&s.hearts));
    }
}

/// Primero quienes lo han dormido, por tiempo; después, el pulso más tranquilo.
fn outcomes(hearts: &[Heart]) -> Vec<Outcome> {
    let score: Vec<f32> = hearts.iter().map(|h| h.asleep.unwrap_or(1000.0 + h.bpm.round())).collect();
    places(&score)
        .into_iter()
        .zip(hearts)
        .map(|(place, h)| Outcome { place, detail: h.asleep.map_or_else(|| format!("{:.0} pulsaciones", h.bpm), |t| format!("{} s", decimal(t, 2))) })
        .collect()
}

pub fn miniature(kit: &mut Kit, kids: &mut Vec<Entity>) -> (Vec3, Vec3, f32, Color) {
    kids.extend(scenery(kit, 2));
    for (i, x) in row(2, GAP).into_iter().enumerate() {
        kids.push(kit.avatar_playing(&dressed(i + 4, 0), xyz(x, 0.0, 0.0), Anim::Rock, i as f32 * 0.6));
        kids.extend(station(kit, i + 2, x, Some(2 * i as u8)));
    }
    (Vec3::new(0.0, 3.5, 7.4), Vec3::new(0.0, 1.55, 0.0), 0.6, hex(0x2c3370))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wait_beat(h: &mut Heart) {
        while !h.advance(0.004, 1.0) {}
    }

    #[test]
    fn rocking_on_the_beat_calms_and_off_beat_upsets() {
        let mut h = Heart::new();
        wait_beat(&mut h);
        assert_eq!(h.rock(1.0), Rock::Hit);
        assert_eq!(h.bpm, AWAKE - HIT);
        // El eco de la misma sacudida no cuenta.
        assert_eq!(h.rock(1.0), Rock::Echo);
        let calm = h.bpm;
        // A mitad de camino entre dos latidos.
        while h.clock.fract() < 0.5 {
            h.advance(0.004, 1.0);
        }
        assert_eq!(h.rock(1.0), Rock::Miss);
        assert_eq!(h.bpm, calm + MISS);
    }

    #[test]
    fn a_steady_hand_puts_the_baby_to_sleep() {
        let mut h = Heart::new();
        let mut hits = 0;
        while h.asleep.is_none() {
            wait_beat(&mut h);
            assert_eq!(h.rock(hits as f32), Rock::Hit);
            hits += 1;
        }
        assert_eq!(hits, ((AWAKE - ASLEEP) / HIT).ceil() as i32);
        assert_eq!(h.rock(99.0), Rock::Echo, "dormido ya no cambia nada");
    }

    #[test]
    fn mashing_or_doing_nothing_never_works() {
        let (mut mash, mut idle) = (Heart::new(), Heart::new());
        for k in 0..4500 {
            mash.advance(0.01, 1.0);
            idle.advance(0.01, 1.0);
            if k % 9 == 0 {
                mash.rock(1.0);
            }
        }
        assert!(mash.asleep.is_none() && idle.asleep.is_none());
        assert!(idle.bpm > AWAKE);
    }

    #[test]
    fn bots_get_better_with_the_level() {
        let time = |level| {
            let mut sum = 0.0;
            for _ in 0..40 {
                let (mut h, mut aim, mut t) = (Heart::new(), (2.0, 0.0), 0.0);
                while h.asleep.is_none() && t < LIMIT {
                    t += 1.0 / 60.0;
                    h.advance(1.0 / 60.0, t);
                    if h.clock >= aim.0 + aim.1 / h.period() {
                        h.rock(t);
                        aim = (aim.0 + 1.0, slip(level));
                    }
                }
                sum += t;
            }
            sum / 40.0
        };
        let [easy, medium, hard] = [Difficulty::Easy, Difficulty::Medium, Difficulty::Hard].map(time);
        assert!(hard < medium && medium < easy, "{hard} {medium} {easy}");
        assert!((9.0..16.0).contains(&hard) && medium < 26.0, "{hard} {medium} {easy}");
    }

    #[test]
    fn asleep_first_beats_calmer() {
        let h = |bpm, asleep| Heart { bpm, asleep, ..Heart::new() };
        let o = outcomes(&[h(70.0, None), h(60.0, Some(20.0)), h(60.0, Some(12.0)), h(110.0, None)]);
        assert_eq!(o.iter().map(|o| o.place).collect::<Vec<_>>(), [3, 2, 1, 4]);
    }
}
