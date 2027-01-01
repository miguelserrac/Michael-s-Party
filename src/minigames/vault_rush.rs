//! Cerradura relámpago: dos cofres, cinco símbolos y ni un fallo permitido.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use super::decor::*;
use super::shared::*;
use super::table::*;
use super::*;
use crate::avatar::{Anim, AvatarAnim};
use crate::booth::dressed;
use crate::network::Pad;
use crate::props;
use crate::sky::Look;
use crate::textures::Tex;

/// Cueva del tesoro: luna fría fuera, oro y antorchas dentro.
pub const LOOK: Look = Look {
    sun: hex(0xffd8a8),
    lux: 6_200.0,
    ambient: hex(0xc4b4ff),
    brightness: 1_250.0,
    haze: hex(0x5a4080),
    tint: Color::WHITE,
    ..Look::NIGHT
};

const CHESTS: u32 = 3;
const SYMBOLS: usize = 5;
const LIMIT: f32 = 60.0;
/// Lo que se atasca el candado al fallar y lo que tarda en llegar otro cofre.
const JAM: f32 = 0.45;
const SWAP: f32 = 1.1;

/// La combinación de cada cofre: la misma para los dos, sin tres símbolos iguales seguidos.
fn code(mut dice: impl FnMut() -> u8) -> [u8; SYMBOLS] {
    let mut c = [0u8; SYMBOLS];
    for k in 0..SYMBOLS {
        c[k] = dice() % 4;
        if k >= 2 && c[k] == c[k - 1] && c[k] == c[k - 2] {
            c[k] = (c[k] + 1) % 4;
        }
    }
    c
}

#[derive(Clone, Debug, Default)]
struct Lock {
    opened: u32,
    at: usize,
    /// No acepta nada hasta entonces.
    ready: f32,
    slips: u32,
}

#[derive(Debug, PartialEq)]
enum Turn {
    Stuck,
    Right,
    Open,
    Wrong,
}

impl Lock {
    fn press(&mut self, codes: &[[u8; SYMBOLS]], key: u8, t: f32) -> Turn {
        if t < self.ready || self.opened >= CHESTS {
            return Turn::Stuck;
        }
        if key != codes[self.opened as usize][self.at] {
            // Un fallo reinicia solo el candado actual.
            self.at = 0;
            self.slips += 1;
            self.ready = t + JAM;
            return Turn::Wrong;
        }
        self.at += 1;
        if self.at < SYMBOLS {
            return Turn::Right;
        }
        self.at = 0;
        self.opened += 1;
        self.ready = t + SWAP;
        Turn::Open
    }

    fn progress(&self) -> u32 {
        self.opened * SYMBOLS as u32 + self.at as u32
    }
}

#[derive(Resource)]
struct Vault {
    pair: [usize; 2],
    codes: Vec<[u8; SYMBOLS]>,
    locks: [Lock; 2],
    due: [f32; 2],
    skill: [f32; 2],
    /// Símbolos sobre cada cofre: uno por sitio y forma.
    tiles: [[[Entity; 4]; SYMBOLS]; 2],
    lids: [Entity; 2],
    loot: [Entity; 2],
    cursor: [Entity; 2],
    opened: [f32; 2],
    wrong: [f32; 2],
    done: [Option<f32>; 2],
    ended: Option<f32>,
}

pub fn plugin(app: &mut App) {
    install(app, MinigameId::VaultRush, setup, play);
}

/// Los cuatro símbolos: cada color lleva siempre la misma forma.
fn symbol(k: usize) -> Geo {
    let c = four(k);
    let mut g = Geo::new();
    g.tex(Tex::Wood).rounded_box(Vec3::ZERO, Vec3::new(0.3, 0.3, 0.07), 0.06, lighten(c, 0.1));
    g.tex(Tex::Plain);
    let front = xyz(0.0, 0.0, 0.07);
    match k {
        0 => { g.append(&props::heart(Color::WHITE), front.with_scale(Vec3::splat(0.2))); }
        1 => { g.torus_oriented(Vec3::new(0.0, 0.0, 0.08), Quat::from_rotation_x(FRAC_PI_2), 0.13, 0.05, Color::WHITE); }
        2 => { g.prism(&[Vec2::new(-0.18, -0.14), Vec2::new(0.18, -0.14), Vec2::new(0.0, 0.18)], 0.05, front, Color::WHITE); }
        _ => { g.prism(&star_outline(5, 0.21, 0.09), 0.05, front, Color::WHITE); }
    }
    g
}

fn chest(c: Color) -> Geo {
    let mut g = Geo::new();
    for k in 0..5 {
        g.tex(Tex::Wood).rounded_box(Vec3::new(0.0, 0.13 + 0.25 * k as f32, 0.0), Vec3::new(1.5, 0.125, 0.85), 0.03, if k % 2 == 0 { hex(0xa8683a) } else { hex(0x94582e) });
    }
    for x in [-1.42f32, 0.0, 1.42] {
        g.tex(Tex::Metal).rounded_box(Vec3::new(x, 0.62, 0.0), Vec3::new(0.12, 0.66, 0.9), 0.03, if x == 0.0 { c } else { GOLD });
    }
    g.rounded_box(Vec3::new(0.0, 1.22, 0.0), Vec3::new(1.55, 0.07, 0.9), 0.03, GOLD);
    g.tex(Tex::Metal).rounded_box(Vec3::new(0.0, 0.92, 0.93), Vec3::new(0.27, 0.3, 0.07), 0.05, GOLD).tex(Tex::Plain).cylinder_z(Vec3::new(0.0, 0.98, 1.01), 0.08, 0.03, COAL).block(Vec3::new(0.0, 0.84, 1.01), Vec3::new(0.035, 0.1, 0.02), COAL);
    g
}

/// Tapa con las bisagras en el origen: se abre girando sobre X.
fn lid(c: Color) -> Geo {
    let mut g = Geo::new();
    let half = |r: f32, w: f32, x: f32, g: &mut Geo, c: Color| {
        g.surface(1, 16, false, |u, v| {
            let a = v * PI;
            Vec3::new(x + (u * 2.0 - 1.0) * w, a.sin() * r * 0.72, 0.85 + a.cos() * r)
        }, |_, _| c);
    };
    g.tex(Tex::Wood);
    half(0.88, 1.5, 0.0, &mut g, hex(0xb8743f));
    // Forro de dentro, que es lo que se ve con el cofre abierto.
    g.surface(1, 16, false, |u, v| {
        let a = v * PI;
        Vec3::new((1.0 - u * 2.0) * 1.46, a.sin() * 0.6, 0.85 + a.cos() * 0.84)
    }, |_, _| hex(0xa83248));
    for x in [-1.5f32, 1.5] {
        g.tex(Tex::Wood).prism(&(0..=16).map(|k| { let a = k as f32 / 16.0 * PI; Vec2::new(a.cos() * 0.86, a.sin() * 0.62) }).collect::<Vec<_>>(), 0.06, Transform::from_xyz(x, 0.0, 0.85).with_rotation(Quat::from_rotation_y(FRAC_PI_2)), hex(0x94582e));
    }
    g.tex(Tex::Metal);
    for x in [-1.42f32, 0.0, 1.42] {
        half(0.93, 0.12, x, &mut g, if x == 0.0 { c } else { GOLD });
    }
    g
}

fn coins(g: &mut Geo, at: Vec3, r: f32, h: f32, seed: usize) {
    g.tex(Tex::Plain).lathe(at, &[(r, 0.0), (r * 0.7, h * 0.55), (r * 0.25, h * 0.95), (0.0, h)], 26, hex(0xf2b52e));
    for k in 0..(r * 46.0) as usize {
        let a = dice(seed + k) * TAU;
        let q = dice(seed + k + 31).sqrt();
        let p = at + Vec3::new(a.cos() * r * q * 1.08, h * (1.0 - q).powf(0.8) + 0.02, a.sin() * r * q * 1.08);
        let tilt = Quat::from_rotation_y(a) * Quat::from_rotation_z(-0.7 * q * dice(k + seed + 7) - 0.15);
        let mut c = Geo::new();
        c.tex(Tex::Plain).cylinder(Vec3::ZERO, 0.13, 0.035, 0.01, if k % 3 == 0 { hex(0xffe07a) } else { hex(0xffc93a) });
        g.append(&c, Transform::from_translation(p).with_rotation(tilt));
    }
    for k in 0..3 {
        let a = dice(seed + k * 7) * 6.0;
        g.tex(Tex::Lamp).append(&{ let mut j = Geo::new(); j.tex(Tex::Lamp).lathe(Vec3::ZERO, &[(0.0, 0.0), (0.12, 0.13), (0.08, 0.2), (0.0, 0.2)], 7, [hex(0xf0535a), hex(0x3fc8e8), hex(0x5fd86a)][k % 3]); j }, Transform::from_translation(at + Vec3::new(a.cos() * r * 0.5, h * 0.62, a.sin() * r * 0.5)));
    }
}

/// Loro de colores, de cara a +Z y con las patas en el origen.
fn parrot() -> Geo {
    let mut g = Geo::new();
    let red = hex(0xf0434c);
    g.tex(Tex::Cloth).ellipsoid(Vec3::Y * 0.34, Vec3::new(0.2, 0.32, 0.18), red).ball(Vec3::new(0.0, 0.7, 0.05), 0.18, red);
    g.ellipsoid(Vec3::new(0.0, 0.32, 0.1), Vec3::new(0.13, 0.22, 0.11), hex(0xffd23a));
    g.tube_tapered(&[Vec3::new(0.0, 0.15, -0.12), Vec3::new(0.0, -0.45, -0.22)], |q| 0.09 * (1.0 - 0.5 * q), hex(0x2f7fe0));
    for s in [-1.0f32, 1.0] {
        g.tex(Tex::Cloth).ellipsoid(Vec3::new(s * 0.19, 0.33, -0.03), Vec3::new(0.06, 0.27, 0.14), hex(0x2fa85a));
        g.tex(Tex::Plain).ball(Vec3::new(s * 0.09, 0.74, 0.17), 0.055, Color::WHITE).ball(Vec3::new(s * 0.095, 0.74, 0.21), 0.028, COAL);
        g.capsule(Vec3::new(s * 0.07, 0.04, 0.0), Vec3::new(s * 0.07, 0.0, 0.08), 0.03, 0.03, hex(0x6a5a5a));
    }
    g.append(&{ let mut b = Geo::new(); b.cone(Vec3::ZERO, 0.075, 0.18, hex(0xffb02e)); b }, Transform::from_xyz(0.0, 0.67, 0.18).with_rotation(Quat::from_rotation_x(2.1)));
    // Sombrerito de capitán.
    g.tex(Tex::Velvet).ellipsoid(Vec3::new(0.0, 0.87, 0.03), Vec3::new(0.24, 0.07, 0.12), COAL).ellipsoid(Vec3::new(0.0, 0.93, 0.02), Vec3::new(0.14, 0.09, 0.08), COAL);
    g
}

/// Barco pirata con la vela hinchada; se ve lejos, por el arco.
fn ship() -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Wood).prism(&[Vec2::new(-0.95, 0.45), Vec2::new(-0.7, 0.0), Vec2::new(0.6, 0.0), Vec2::new(1.05, 0.5), Vec2::new(0.5, 0.32), Vec2::new(-0.55, 0.32)], 0.2, Transform::IDENTITY, hex(0x8a5230));
    for (x, h) in [(-0.35f32, 1.5f32), (0.3, 1.8)] {
        g.capsule(Vec3::new(x, 0.3, 0.0), Vec3::new(x, h, 0.0), 0.03, 0.02, WALNUT);
        g.tex(Tex::Cloth).ellipsoid(Vec3::new(x + 0.06, h * 0.62, 0.05), Vec3::new(0.3, h * 0.27, 0.06), CREAM).tex(Tex::Wood);
    }
    g.tex(Tex::Lamp).ball(Vec3::new(-0.85, 0.6, 0.06), 0.05, hex(0xffd36a));
    g
}

/// Cangrejo que pasea de lado con una moneda.
fn crab() -> Geo {
    let mut g = Geo::new();
    let c = hex(0xff6a4a);
    g.tex(Tex::Skin).ellipsoid(Vec3::Y * 0.2, Vec3::new(0.3, 0.16, 0.22), c);
    for s in [-1.0f32, 1.0] {
        for k in 0..3 {
            let z = -0.12 + 0.12 * k as f32;
            g.tex(Tex::Skin).tube(&[Vec3::new(s * 0.24, 0.17, z), Vec3::new(s * 0.42, 0.2, z), Vec3::new(s * 0.48, 0.0, z)], 0.025, c);
        }
        g.capsule(Vec3::new(s * 0.2, 0.25, 0.16), Vec3::new(s * 0.33, 0.42, 0.24), 0.04, 0.04, c).ellipsoid(Vec3::new(s * 0.33, 0.5, 0.25), Vec3::new(0.1, 0.13, 0.07), c);
        g.capsule(Vec3::new(s * 0.09, 0.3, 0.12), Vec3::new(s * 0.1, 0.44, 0.15), 0.018, 0.018, c).tex(Tex::Plain).ball(Vec3::new(s * 0.1, 0.47, 0.15), 0.055, Color::WHITE).ball(Vec3::new(s * 0.1, 0.475, 0.195), 0.026, COAL);
    }
    g.tex(Tex::Plain).cylinder_z(Vec3::new(0.33, 0.66, 0.25), 0.13, 0.02, hex(0xffd24a));
    g
}

fn scenery(kit: &mut Kit) -> Vec<Entity> {
    const TORCHES: [f32; 4] = [-11.2, -4.4, 4.4, 11.2];
    let set = kit.scenery("cámara del tesoro", 0, || {
        let mut g = Geo::new();
        g.tex(Tex::Cobble).block(Vec3::new(0.0, -0.1, 0.0), Vec3::new(13.0, 0.1, 9.0), hex(0x9a86a8));
        wall(&mut g, Tex::Masonry, hex(0x8a769c), 0.0, 0.0, -6.0, 27.0, 11.0);
        for s in [-1.0f32, 1.0] {
            g.append(&column(7.6, 0.5, hex(0xb09cc0)), xyz(s * 4.4, 0.0, -5.0));
            g.append(&column(7.6, 0.5, hex(0xb09cc0)), xyz(s * 9.6, 0.0, -4.6));
            g.tex(Tex::Rock).rounded_box(Vec3::new(s * 13.0, 4.0, -1.0), Vec3::new(1.6, 5.0, 6.0), 0.7, hex(0x7a688c));
            coins(&mut g, Vec3::new(s * 6.9, 0.0, -3.2), 1.7, 1.4, 3 + (s > 0.0) as usize * 50);
            coins(&mut g, Vec3::new(s * 9.6, 0.0, 0.4), 1.4, 1.0, 13 + (s > 0.0) as usize * 50);
            coins(&mut g, Vec3::new(s * 7.4, 0.0, 2.6), 0.9, 0.5, 23 + (s > 0.0) as usize * 50);
            g.append(&props::barrel(TEAM[(s > 0.0) as usize]), put(s * 5.6, 0.0, -4.2, 0.4, 0.9));
            g.append(&props::chest(), put(s * 8.4, 0.0, -1.8, -s * 0.7, 1.1));
            // Banderas piratas de calavera sonriente.
            g.tex(Tex::Cloth).block(Vec3::new(s * 7.0, 5.4, -5.75), Vec3::new(1.25, 0.95, 0.04), hex(0x3a2f4c));
            g.tex(Tex::Plain).ellipsoid(Vec3::new(s * 7.0, 5.55, -5.68), Vec3::new(0.42, 0.4, 0.05), CREAM).rounded_box(Vec3::new(s * 7.0, 5.12, -5.68), Vec3::new(0.22, 0.14, 0.05), 0.04, CREAM);
            for e in [-0.16f32, 0.16] {
                g.ball(Vec3::new(s * 7.0 + e, 5.56, -5.62), 0.085, hex(0x3a2f4c));
            }
        }
        // Arco del fondo con el mar a la luz de la luna.
        g.tex(Tex::Plain).prism(&(0..=22).map(|k| { let a = k as f32 / 22.0 * PI; Vec2::new(a.cos() * 2.5, 2.6 + a.sin() * 2.3) }).chain([Vec2::new(-2.5, 0.4), Vec2::new(2.5, 0.4)]).collect::<Vec<_>>(), 0.06, xyz(0.0, 0.6, -5.78), hex(0x3c68c8));
        g.append(&moon(hex(0xfff2c4)), xyz(0.9, 4.4, -5.6).with_scale(Vec3::splat(0.5)));
        for k in 0..13 {
            let a = k as f32 / 12.0 * PI;
            g.tex(Tex::Masonry).block_q(Vec3::new(a.cos() * 2.75, 3.2 + a.sin() * 2.55, -5.7), Quat::from_rotation_z(a), Vec3::new(0.3, 0.33, 0.25), hex(0xc4b0d0));
        }
        for k in 0..9 {
            g.tex(Tex::Lamp).ball(Vec3::new(-1.9 + 0.47 * k as f32, 3.0 + 1.6 * dice(k + 3), -5.66), 0.035, Color::WHITE);
        }
        g.tex(Tex::Cloth).block(Vec3::new(0.0, 0.01, 1.2), Vec3::new(4.8, 0.012, 2.5), hex(0xf0b84a)).block(Vec3::new(0.0, 0.018, 1.2), Vec3::new(4.62, 0.012, 2.32), hex(0x9c2c4c)).block(Vec3::new(0.0, 0.024, 1.2), Vec3::new(4.2, 0.012, 1.9), hex(0xb83a56));
        for k in 0..13 {
            for s in [-1.0f32, 1.0] {
                g.append(&star(0.11, hex(0xf0b84a)), Transform::from_xyz(-4.2 + 0.7 * k as f32, 0.034, 1.2 + s * 2.1).with_rotation(Quat::from_rotation_x(-FRAC_PI_2)).with_scale(Vec3::new(1.0, 1.0, 0.1)));
            }
        }
        // Oro hasta las rodillas en primer plano, vigas de barco y estalactitas.
        for s in [-1.0f32, 1.0] {
            coins(&mut g, Vec3::new(s * 6.3, -0.05, 4.4), 1.5, 0.75, 93 + (s > 0.0) as usize * 50);
            g.append(&{ let mut j = Geo::new(); j.tex(Tex::Metal).append(&trophy(), Transform::IDENTITY); j }, Transform::from_xyz(s * 6.9, 0.45, 3.9).with_rotation(Quat::from_rotation_z(-s * 0.35)).with_scale(Vec3::splat(0.7)));
            g.tex(Tex::Wood).block_q(Vec3::new(s * 5.6, 7.6, -3.6), Quat::from_rotation_z(-s * 0.12), Vec3::new(5.4, 0.24, 0.24), WALNUT);
            for k in 0..9usize {
                let h = 0.7 + 1.3 * dice(k + 12);
                g.tex(Tex::Rock).lathe(Vec3::new(s * (1.6 + 1.25 * k as f32), 8.8 - h, -5.0 + 1.2 * dice(k)), &[(0.0, 0.0), (0.12, h * 0.3), (0.2 + 0.14 * h, h)], 9, mix(hex(0x7a688c), hex(0xa890b8), dice(k + 2)));
            }
        }
        // Tocón del loro, delante de todos.
        g.tex(Tex::Bark).lathe(Vec3::new(0.0, 0.0, 2.6), &[(0.3, 0.0), (0.22, 0.2), (0.2, 0.75)], 16, hex(0x8a5a36)).tex(Tex::Wood).disc(Vec3::new(0.0, 0.75, 2.6), 0.2, OAK);
        // El mar de fuera, con su reflejo.
        g.tex(Tex::Plain).block(Vec3::new(0.0, 1.75, -5.7), Vec3::new(2.46, 0.72, 0.04), hex(0x2a4a9c));
        for k in 0..9usize {
            g.tex(Tex::Lamp).ellipsoid(Vec3::new(0.95 + 0.35 * (dice(k) - 0.5), 1.2 + 0.14 * k as f32, -5.64), Vec3::new(0.12 + 0.2 * dice(k + 4), 0.022, 0.01), hex(0xffe9b0));
        }
        for x in TORCHES {
            g.append(&props::torch(), put(x, 2.6, -4.3, 0.0, 1.3));
        }
        g
    });
    let mut kids = vec![];
    let at = Vec3::new(-0.9, 2.3, -5.55);
    let e = kit.toy(ship(), Transform::from_translation(at).with_scale(Vec3::splat(0.85)));
    kit.commands.entity(e).insert((Bob { base: at, amp: 0.05, speed: 1.4, phase: 0.0 }, Sway { base: Quat::IDENTITY, axis: Vec3::Z, amp: 0.06, speed: 1.1, phase: 0.7 }));
    kids.push(e);
    let e = kit.toy(parrot(), xyz(0.0, 0.76, 2.6));
    kit.commands.entity(e).insert(Sway { base: Quat::from_rotation_y(0.25), axis: Vec3::new(0.2, 0.6, 1.0).normalize(), amp: 0.2, speed: 2.6, phase: 0.0 });
    kids.push(e);
    let e = kit.toy(crab(), xyz(-1.0, 0.0, 3.8));
    kit.commands.entity(e).insert(Cross { velocity: Vec3::X * 0.55, limit: 7.5 });
    kids.push(e);
    kids.extend(flurry(kit, 46, hex(0xffe08a), Vec3::new(8.0, 5.0, 5.0), 0.05, 0.026));
    for (k, x) in TORCHES.into_iter().enumerate() {
        flame(kit, Vec3::new(x, 3.85, -4.3), 1.4, if k % 3 == 0 { 500_000.0 } else { 900_000.0 }, &mut kids);
    }
    kids.push(set);
    kids.push(lamp(kit, Vec3::new(0.0, 6.0, 4.5), hex(0xffe0b0), 1_500_000.0, 18.0));
    kids.push(crate::sky::dome(kit, hex(0x5a4480), hex(0x2a2048)));
    kids
}

const POST: f32 = 2.5;

fn setup(mut kit: Kit, session: Res<Session>, lobby: Res<Lobby>, run: Res<Run>, mut rig: ResMut<CameraRig>) {
    let root = scene_root(&mut kit);
    let pair = run.duelists();
    let mut kids = scenery(&mut kit);
    let x = |k: usize| (k as f32 * 2.0 - 1.0) * POST;
    let shapes = [0usize, 1, 2, 3].map(symbol).map(|g| kit.meshes.add(g.build()));
    let toy = kit.mats.toy.clone();
    let mut parts = |kit: &mut Kit, k: usize| {
        let c = PLAYER_COLORS[pair[k]];
        let base = kit.toy(chest(c), xyz(x(k), 0.0, 0.2));
        let lid = kit.toy(lid(c), xyz(x(k), 1.28, -0.65));
        let mut l = Geo::new();
        coins(&mut l, Vec3::ZERO, 0.8, 0.5, 70);
        let loot = kit.toy(l, xyz(x(k), 1.05, 0.2).with_scale(HIDDEN));
        let mut m = Geo::new();
        m.tex(Tex::Lamp).prism(&[Vec2::new(-0.18, 0.0), Vec2::new(0.18, 0.0), Vec2::new(0.0, -0.26)], 0.08, Transform::IDENTITY, hex(0xffe26a));
        let cursor = kit.toy(m, xyz(x(k), 4.2, 0.9));
        let mut panel = Geo::new();
        panel.tex(Tex::Wood).rounded_box(Vec3::ZERO, Vec3::new(1.95, 0.46, 0.08), 0.1, WALNUT);
        let panel = kit.toy(panel, xyz(x(k), 3.5, 0.72));
        kids.extend([base, lid, loot, cursor, panel]);
        (lid, loot, cursor)
    };
    let made = [parts(&mut kit, 0), parts(&mut kit, 1)];
    let tiles = [0usize, 1].map(|k| {
        std::array::from_fn(|j| {
            std::array::from_fn(|q| {
                let e = kit.commands.spawn((Mesh3d(shapes[q].clone()), MeshMaterial3d(toy.clone()), Transform::from_scale(HIDDEN))).id();
                kit.commands.entity(e).insert(NotShadowCaster);
                kids.push(e);
                let _ = (k, j);
                e
            })
        })
    });
    for (k, i) in pair.into_iter().enumerate() {
        let s = k as f32 * 2.0 - 1.0;
        let e = player(&mut kit, &session, i, put(x(k) + s * 2.15, 0.0, 1.0, -s * 0.7, 1.2), Anim::Think);
        name_over(&mut kit, e, i, &session, 2.7);
        kids.push(e);
    }
    kids.extend(audience(&mut kit, &session, pair, |k| {
        let s = if k % 2 == 0 { -1.0 } else { 1.0 };
        put(s * (0.55 + 1.05 * (k / 2) as f32), 0.0, -2.9 - 0.25 * (k / 2) as f32, 0.0, 0.9)
    }));
    kit.adopt(root, &kids);
    rig.cut_to(Vec3::new(0.0, 3.5, 10.0), Vec3::new(0.0, 2.15, 0.0), 0.62);
    // Del barco a la cueva, y del oro a los candados.
    opening(&mut kit, &rig, vec![(Vec3::new(0.0, 3.2, -1.6), Vec3::new(0.0, 3.1, -6.0), 0.66), (Vec3::new(5.6, 1.4, 6.2), Vec3::new(2.0, 1.2, 0.4), 0.62)], 0.02);
    let skill = [0, 1].map(|_| by_level(lobby.difficulty, [0.92, 0.68, 0.47]) * gauss(1.0, 0.07));
    kit.commands.insert_resource(Vault {
        pair,
        codes: (0..CHESTS).map(|_| code(rand::random)).collect(),
        locks: default(),
        due: skill.map(|s| s + 0.3),
        skill,
        tiles,
        lids: made.map(|m| m.0),
        loot: made.map(|m| m.1),
        cursor: made.map(|m| m.2),
        opened: [-9.0; 2],
        wrong: [-9.0; 2],
        done: [None; 2],
        ended: None,
    });
}

fn play(mut kit: Kit, mut table: Table, mut s: ResMut<Vault>, mut actors: Query<(&Actor, &mut AvatarAnim)>, mut tf: Query<&mut Transform, Without<Actor>>) {
    let s = &mut *s;
    let (n, t, dt, level) = (table.n(), table.t(), table.dt(), table.level());
    let live = s.ended.is_none();
    let mut keys = table.picked();
    for k in (0..2).filter(|k| table.bot(s.pair[*k])) {
        let l = &s.locks[k];
        if t > s.due[k] && t >= l.ready && l.opened < CHESTS {
            s.due[k] = t + s.skill[k] * gauss(1.0, 0.2).clamp(0.5, 1.7);
            let right = s.codes[l.opened as usize][l.at];
            let slip = rand::random::<f32>() < by_level(level, [0.09, 0.055, 0.03]);
            keys.push((s.pair[k], if slip { (right + 1) % 4 } else { right }));
        }
    }
    for (i, key) in keys.into_iter().filter(|_| live) {
        let Some(k) = s.pair.iter().position(|p| *p == i).filter(|_| key < 4) else { continue };
        let x = (k as f32 * 2.0 - 1.0) * POST;
        match s.locks[k].press(&s.codes, key, t) {
            Turn::Right => sfx(&mut kit.commands, Sfx::Note(key)),
            Turn::Wrong => {
                s.wrong[k] = t;
                sfx(&mut kit.commands, Sfx::Bad);
                jolt(&mut kit, i);
                pop_text(&mut kit, Vec3::new(x, 4.6, 0.8), "¡Error!", 38.0, TEAM[0], 0.7);
            }
            Turn::Open => {
                s.opened[k] = t;
                s.due[k] = t + SWAP + s.skill[k];
                sfx(&mut kit.commands, Sfx::Fanfare);
                burst(&mut kit, Vec3::new(x, 1.7, 0.6), hex(0xffd24a), 34, 0.13, 4.6);
                pop_text(&mut kit, Vec3::new(x, 4.7, 0.8), "¡Abierto!", 42.0, GOLD, 1.0);
                if s.locks[k].opened >= CHESTS {
                    s.done[k] = Some(t);
                    hooray(&mut kit, Vec3::new(x, 3.0, 0.8));
                }
            }
            Turn::Stuck => {}
        }
    }
    if live && (s.done.iter().any(Option::is_some) || t > LIMIT) {
        s.ended = Some(t);
    }
    let progress = [s.locks[0].progress(), s.locks[1].progress()];
    let winner = (progress[0] != progress[1]).then_some((progress[1] > progress[0]) as usize);
    if let (true, Some(w)) = (s.ended == Some(t), winner) {
        // Hacia el tesoro y quien lo ha abierto.
        close_up(&mut table.rig, Vec3::new((w as f32 * 2.0 - 1.0) * (POST + 0.9), 1.7, 0.4), 6.6);
    }
    for k in 0..2 {
        let x = (k as f32 * 2.0 - 1.0) * POST;
        let l = &s.locks[k];
        let since = t - s.opened[k];
        let full = l.opened >= CHESTS;
        // Mientras llega el siguiente cofre se ve el código que se acaba de acertar.
        let swapping = since < SWAP || full;
        let shown = if swapping { l.opened.saturating_sub(1) } else { l.opened } as usize;
        let good = if swapping { SYMBOLS } else { l.at };
        let shake = if t < s.wrong[k] + JAM { 0.09 * (t * 60.0).sin() } else { 0.0 };
        for j in 0..SYMBOLS {
            for q in 0..4 {
                if let Ok(mut p) = tf.get_mut(s.tiles[k][j][q]) {
                    *p = if s.codes[shown][j] as usize != q {
                        Transform::from_scale(HIDDEN)
                    } else {
                        let next = j == good;
                        // Los acertados se hunden y encogen; el que toca, crece.
                        let size = if j < good { 0.72 } else if next { 1.18 + 0.05 * (t * 9.0).sin() } else { 0.95 };
                        xyz(x + (j as f32 - 2.0) * 0.74 + shake, 3.5, if j < good { 0.8 } else { 0.9 }).with_scale(Vec3::splat(size))
                    };
                }
            }
        }
        if let Ok(mut p) = tf.get_mut(s.cursor[k]) {
            *p = if swapping { Transform::from_scale(HIDDEN) } else { xyz(x + (l.at as f32 - 2.0) * 0.74, 4.33 + 0.06 * (t * 7.0).sin(), 0.95) };
        }
        let open = if full { 1.0 } else if since < SWAP { (since * 5.0).min(1.0).min((SWAP - since) * 6.0) } else { 0.0 };
        if let Ok(mut p) = tf.get_mut(s.lids[k]) {
            p.rotation = p.rotation.slerp(Quat::from_rotation_x(-1.5 * open), 1.0 - (-14.0 * dt).exp());
        }
        if let Ok(mut p) = tf.get_mut(s.loot[k]) {
            p.scale = Vec3::splat((open * 1.2).max(1e-3));
        }
    }
    for (a, mut anim) in &mut actors {
        let Some(k) = s.pair.iter().position(|p| *p == a.0) else { continue };
        anim.play(if s.ended.is_some() {
            if winner.is_none_or(|w| w == k) { Anim::Party } else { Anim::Sad }
        } else if t < s.wrong[k] + JAM {
            Anim::Shock
        } else if t < s.opened[k] + SWAP {
            Anim::Cheer
        } else {
            Anim::Pump
        });
    }
    table.clock(match (s.ended, winner) {
        (Some(_), Some(w)) => format!("¡Gana {}!", table.session.name(s.pair[w])),
        (Some(_), None) => "¡Empate!".into(),
        _ => format!("{} a {}", s.locks[0].opened, s.locks[1].opened),
    });
    for i in 0..n {
        let Some(k) = s.pair.iter().position(|p| *p == i) else {
            table.score(i, "Animando");
            table.button(i, "¡Anima a los duelistas!", false);
            continue;
        };
        let l = &s.locks[k];
        table.score(i, format!("{} de {CHESTS} cofres", l.opened));
        let ready = live && t >= l.ready;
        let text = if !live { "¡Mira la tele!".to_string() } else if t < s.opened[k] + SWAP { "¡Abierto! Viene otro…".into() } else if !ready { "¡Atascado! Empieza de nuevo".into() } else { format!("Símbolo {} de {SYMBOLS}", l.at + 1) };
        // El móvil enciende el que toca: la carrera es de reflejos, no de vista.
        let lit = ready.then(|| s.codes[l.opened.min(CHESTS - 1) as usize][l.at]);
        table.pad(i, text, ready, Pad::Colors { lit });
    }
    if s.ended.is_some_and(|e| t > e + 2.6) {
        for k in 0..2 {
            if let Some(d) = s.done[k] {
                table.record(s.pair[k], d);
            }
        }
        let detail = [0usize, 1].map(|k| s.done[k].map_or(match s.locks[k].opened { 1 => "1 cofre".into(), c => format!("{c} cofres") }, |d| format!("{} s", decimal(d, 1))));
        table.run.finish(duel(n, s.pair, winner, detail));
    }
}

pub fn miniature(kit: &mut Kit, kids: &mut Vec<Entity>) -> (Vec3, Vec3, f32, Color) {
    kids.extend(scenery(kit));
    for k in 0..2usize {
        let s = k as f32 * 2.0 - 1.0;
        let c = PLAYER_COLORS[k];
        kids.push(kit.toy(chest(c), xyz(s * 1.75, 0.0, 0.6)));
        kids.push(kit.toy(lid(c), xyz(s * 1.75, 1.28, -0.25).with_rotation(Quat::from_rotation_x([-1.3, 0.0][k]))));
        if k == 0 {
            let mut l = Geo::new();
            coins(&mut l, Vec3::ZERO, 1.0, 0.6, 70);
            kids.push(kit.toy(l, xyz(s * 1.75, 1.05, 0.6)));
        }
        for j in 0..4usize {
            kids.push(kit.toy(symbol((j + k) % 4), xyz(s * 1.95 + (j as f32 - 1.5) * 0.8, 3.45, 1.0).with_scale(Vec3::splat(1.12))));
        }
        kids.push(kit.avatar_playing(&dressed(k, [5, 0][k]), put(s * 3.75, 0.0, 1.9, -s * 0.5, 1.15), [Anim::Cheer, Anim::Shock][k], k as f32));
    }
    (Vec3::new(0.0, 2.9, 9.0), Vec3::new(0.0, 1.95, 0.0), 0.62, hex(0xf2b52e))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mistake_only_resets_the_current_lock() {
        let codes = [[0, 1, 2, 3, 0]; 3];
        let mut l = Lock::default();
        let mut t = 0.0;
        let mut go = |l: &mut Lock, k: u8| {
            t += 2.0;
            l.press(&codes, k, t)
        };
        for k in [0, 1, 2, 3] {
            assert_eq!(go(&mut l, k), Turn::Right);
        }
        assert_eq!(go(&mut l, 0), Turn::Open);
        assert_eq!((go(&mut l, 0), go(&mut l, 1)), (Turn::Right, Turn::Right));
        assert_eq!(go(&mut l, 0), Turn::Wrong);
        assert_eq!((l.opened, l.at, l.slips), (1, 0, 1), "el cofre abierto no se pierde");
        for _ in 0..2 {
            for k in [0, 1, 2, 3, 0] {
                go(&mut l, k);
            }
        }
        assert_eq!((l.opened, l.progress()), (3, 15));
        assert_eq!(go(&mut l, 0), Turn::Stuck);
    }

    #[test]
    fn a_jammed_lock_ignores_the_keys() {
        let codes = [[0, 1, 2, 3, 0]; 3];
        let mut l = Lock::default();
        assert_eq!(l.press(&codes, 3, 1.0), Turn::Wrong);
        assert_eq!(l.press(&codes, 0, 1.0 + JAM * 0.5), Turn::Stuck);
        assert_eq!(l.press(&codes, 0, 1.01 + JAM), Turn::Right);
    }

    #[test]
    fn codes_are_varied() {
        for _ in 0..500 {
            let c = code(rand::random);
            assert!(c.iter().all(|k| *k < 4));
            assert!(c.windows(3).all(|w| !(w[0] == w[1] && w[1] == w[2])), "{c:?}");
        }
    }
}
