//! Duelo en el Oeste: dos valientes, un gong y mucha tentación de adelantarse.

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

/// El sol se pone al final de la calle: todo a contraluz y anaranjado.
pub const LOOK: Look = Look {
    sun: hex(0xffb872),
    lux: 11_000.0,
    ambient: hex(0xe8c8ff),
    brightness: 900.0,
    haze: hex(0xff9a52),
    fog: (16.0, 95.0),
    ..Look::SUNSET
};

/// Si nadie reacciona en este tiempo, se vuelve a empezar; a la segunda, empate.
const ASLEEP: f32 = 4.0;
const TIE: f32 = 0.012;

/// Los señuelos: un gallo que cacarea o un sombrero que vuela.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Trick {
    Rooster,
    Hat,
}

/// Cuándo pasa cada cosa: de 0 a 2 señuelos y el gong, siempre en un momento distinto.
#[derive(Clone, Debug)]
struct Script {
    tricks: Vec<(f32, Trick)>,
    gong: f32,
}

impl Script {
    /// `dice` da números de 0 a 1.
    fn new(mut dice: impl FnMut() -> f32) -> Self {
        let mut t = 2.0 + 2.2 * dice();
        let first = dice() < 0.5;
        let tricks = (0..(dice() * 3.0).min(2.0) as usize)
            .map(|k| {
                let at = t;
                t += 1.7 + 1.9 * dice();
                (at, if (k == 0) == first { Trick::Rooster } else { Trick::Hat })
            })
            .collect();
        Self { tricks, gong: t }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum End {
    /// Ganador y lo que tardó.
    Won(usize, f32),
    /// Este se adelantó: gana el otro.
    Jumped(usize),
    Draw(f32),
}

/// Resuelve el duelo con el primer gesto de cada uno.
fn judge(gong: f32, drew: [Option<f32>; 2]) -> Option<End> {
    let early = |k: usize| drew[k].filter(|t| *t < gong);
    match (early(0), early(1)) {
        (Some(a), Some(b)) => return Some(End::Jumped((b < a) as usize)),
        (Some(_), None) => return Some(End::Jumped(0)),
        (None, Some(_)) => return Some(End::Jumped(1)),
        _ => {}
    }
    match drew {
        [Some(a), Some(b)] if (a - b).abs() < TIE => Some(End::Draw(a - gong)),
        [Some(a), Some(b)] => Some(if a < b { End::Won(0, a - gong) } else { End::Won(1, b - gong) }),
        [Some(a), None] => Some(End::Won(0, a - gong)),
        [None, Some(b)] => Some(End::Won(1, b - gong)),
        _ => None,
    }
}

#[derive(Resource)]
struct Street {
    pair: [usize; 2],
    script: Script,
    /// Segundo en el que empezó este intento.
    from: f32,
    tries: u32,
    drew: [Option<f32>; 2],
    /// Reacción de cada CPU y si picará con un señuelo.
    react: [f32; 2],
    fooled: [bool; 2],
    shown: usize,
    rung: bool,
    rooster: Entity,
    hat: Entity,
    weed: Entity,
    gong: Entity,
    trick: Option<(f32, Trick)>,
    ended: Option<(f32, End)>,
}

pub fn plugin(app: &mut App) {
    install(app, MinigameId::WildWestDuel, setup, play);
}

fn hat() -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Cloth).lathe(Vec3::ZERO, &[(0.0, 0.0), (0.62, 0.03), (0.66, 0.1), (0.34, 0.06), (0.31, 0.36), (0.2, 0.46), (0.0, 0.42)], 28, hex(0xb9764a));
    g.torus(Vec3::Y * 0.12, 0.33, 0.04, hex(0x7a3f24));
    g
}

fn rooster() -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Cloth).ellipsoid(Vec3::new(0.0, 0.5, 0.0), Vec3::new(0.24, 0.27, 0.34), CREAM);
    g.capsule(Vec3::new(0.0, 0.6, 0.2), Vec3::new(0.0, 0.98, 0.3), 0.16, 0.12, CREAM).ball(Vec3::new(0.0, 1.05, 0.32), 0.15, CREAM);
    for k in 0..3 {
        g.tex(Tex::Plain).ellipsoid(Vec3::new(0.0, 1.22 - 0.03 * k as f32, 0.4 - 0.09 * k as f32), Vec3::new(0.03, 0.08, 0.055), hex(0xe8402f));
    }
    g.ellipsoid(Vec3::new(0.0, 0.92, 0.46), Vec3::new(0.03, 0.08, 0.04), hex(0xe8402f));
    g.append(&{ let mut b = Geo::new(); b.cone(Vec3::ZERO, 0.06, 0.16, GOLD); b }, Transform::from_xyz(0.0, 1.04, 0.44).with_rotation(Quat::from_rotation_x(FRAC_PI_2)));
    for s in [-1.0f32, 1.0] {
        g.ball(Vec3::new(s * 0.12, 1.09, 0.39), 0.03, COAL);
        g.tex(Tex::Cloth).ellipsoid(Vec3::new(s * 0.24, 0.53, -0.02), Vec3::new(0.05, 0.17, 0.24), hex(0xd98a4a)).tex(Tex::Plain);
        g.capsule(Vec3::new(s * 0.09, 0.28, 0.0), Vec3::new(s * 0.09, 0.0, 0.03), 0.028, 0.028, GOLD);
    }
    for (k, c) in [hex(0x2f8a7a), hex(0xd9543a), hex(0x2f6fc0), hex(0xf0a030)].into_iter().enumerate() {
        let a = 0.3 + 0.35 * k as f32;
        g.tex(Tex::Cloth).tube_tapered(&[Vec3::new(0.0, 0.55, -0.25), Vec3::new(0.0, 0.7 + 0.35 * a, -0.45), Vec3::new(0.0, 0.62 + 0.5 * a.sin(), -0.6 - 0.12 * k as f32)], |q| 0.06 * (1.0 - 0.6 * q), c);
    }
    g
}

fn tumbleweed() -> Geo {
    let mut g = Geo::new();
    for k in 0..13usize {
        let q = Quat::from_euler(EulerRot::XYZ, dice(k) * 6.0, dice(k + 20) * 6.0, dice(k + 40) * 6.0);
        g.tex(Tex::Bark).torus_oriented(Vec3::ZERO, q, 0.4 + 0.1 * dice(k + 9), 0.022, mix(hex(0xc99a55), hex(0x9a6c38), dice(k + 60)));
    }
    g
}

fn gong() -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Metal).cylinder_z(Vec3::ZERO, 0.78, 0.07, hex(0xe8b03a)).torus_oriented(Vec3::ZERO, Quat::from_rotation_x(FRAC_PI_2), 0.78, 0.07, hex(0xc98a24));
    g.ellipsoid(Vec3::new(0.0, 0.0, 0.07), Vec3::new(0.26, 0.26, 0.07), hex(0xffd15a));
    g
}

/// Fachada de madera con porche, falso frontón y rótulo sin letras.
fn storefront(w: f32, h: f32, c: Color, kind: usize) -> Geo {
    let mut g = Geo::new();
    for k in 0..(h / 0.34) as usize {
        g.tex(Tex::Wood).block(Vec3::new(0.0, 0.17 + k as f32 * 0.34, 0.0), Vec3::new(w / 2.0, 0.16, 0.3 + 0.015 * (k % 2) as f32), mix(c, WALNUT, 0.12 * dice(k + kind * 7)));
    }
    let top = (h / 0.34).floor() * 0.34;
    g.rounded_box(Vec3::new(0.0, top + 0.1, 0.05), Vec3::new(w / 2.0 + 0.15, 0.13, 0.42), 0.04, lighten(c, 0.25));
    if kind.is_multiple_of(2) {
        g.prism(&[Vec2::new(-w * 0.32, 0.0), Vec2::new(w * 0.32, 0.0), Vec2::new(0.0, 0.8)], 0.4, xyz(0.0, top + 0.2, 0.0), lighten(c, 0.12));
    }
    // Rótulo con un dibujo.
    g.tex(Tex::Wood).rounded_box(Vec3::new(0.0, h * 0.78, 0.4), Vec3::new(w * 0.34, 0.42, 0.06), 0.05, CREAM);
    match kind % 3 {
        0 => { g.tex(Tex::Plain).append(&star(0.34, hex(0xd9543a)), xyz(0.0, h * 0.78, 0.5)); }
        1 => { g.append(&hat(), xyz(0.0, h * 0.78 - 0.16, 0.55).with_scale(Vec3::splat(0.75))); }
        _ => { g.tex(Tex::Plain).torus_oriented(Vec3::new(0.0, h * 0.78, 0.5), Quat::from_rotation_x(FRAC_PI_2), 0.24, 0.06, WALNUT); }
    }
    // Porche con tejadillo, postes y barandilla.
    let roof = h * 0.55;
    g.tex(Tex::Wood).block_q(Vec3::new(0.0, roof, 1.1), Quat::from_rotation_x(0.16), Vec3::new(w / 2.0 + 0.1, 0.06, 1.0), darken(c, 0.25));
    g.block(Vec3::new(0.0, 0.12, 1.1), Vec3::new(w / 2.0, 0.12, 0.95), OAK);
    for s in [-1.0f32, 1.0] {
        g.block(Vec3::new(s * (w / 2.0 - 0.12), roof / 2.0, 1.95), Vec3::new(0.09, roof / 2.0, 0.09), WALNUT);
        g.capsule(Vec3::new(s * (w / 2.0 - 0.12), 0.85, 1.95), Vec3::new(s * w * 0.18, 0.85, 1.95), 0.05, 0.05, WALNUT);
        // Ventanas con luz.
        g.rounded_box(Vec3::new(s * w * 0.31, h * 0.3, 0.33), Vec3::new(w * 0.11, 0.42, 0.05), 0.03, CREAM);
        g.tex(Tex::Lamp).block(Vec3::new(s * w * 0.31, h * 0.3, 0.37), Vec3::new(w * 0.085, 0.34, 0.03), hex(0xffd27a)).tex(Tex::Wood);
        g.block(Vec3::new(s * w * 0.31, h * 0.3, 0.41), Vec3::new(0.025, 0.34, 0.02), CREAM);
        // Puertas batientes.
        g.rounded_box(Vec3::new(s * 0.27, 0.95, 0.36), Vec3::new(0.25, 0.5, 0.04), 0.05, darken(c, 0.35));
    }
    g
}

/// Caballo atado, de cara a +X. La cola va aparte.
fn horse(kit: &mut Kit, c: Color, at: Transform) -> Entity {
    let mane = darken(c, 0.55);
    let mut g = Geo::new();
    g.tex(Tex::Skin).ellipsoid(Vec3::new(0.0, 1.25, 0.0), Vec3::new(0.82, 0.42, 0.36), c);
    g.capsule(Vec3::new(0.6, 1.4, 0.0), Vec3::new(1.02, 2.05, 0.0), 0.26, 0.17, c).capsule(Vec3::new(1.0, 2.1, 0.0), Vec3::new(1.42, 1.86, 0.0), 0.19, 0.13, c).ball(Vec3::new(1.46, 1.84, 0.0), 0.135, lighten(c, 0.35));
    for s in [-1.0f32, 1.0] {
        for x in [-0.58f32, 0.55] {
            g.tex(Tex::Skin).capsule(Vec3::new(x, 1.1, s * 0.2), Vec3::new(x + 0.03, 0.12, s * 0.2), 0.14, 0.085, c).tex(Tex::Plain).cylinder(Vec3::new(x + 0.03, 0.0, s * 0.2), 0.105, 0.14, 0.02, mane);
        }
        g.tex(Tex::Skin).cone(Vec3::new(0.95, 2.22, s * 0.1), 0.07, 0.2, c);
        g.tex(Tex::Plain).ball(Vec3::new(1.16, 2.08, s * 0.16), 0.045, COAL);
    }
    for k in 0..7 {
        let q = k as f32 / 6.0;
        g.tex(Tex::Hair).ellipsoid(Vec3::new(0.42 + 0.48 * q, 1.62 + 0.62 * q, 0.0), Vec3::new(0.13, 0.15, 0.07), mane);
    }
    // Manta y silla.
    g.tex(Tex::Cloth).ellipsoid(Vec3::new(-0.02, 1.32, 0.0), Vec3::new(0.4, 0.4, 0.385), hex(0xd8504a)).ellipsoid(Vec3::new(-0.02, 1.4, 0.0), Vec3::new(0.29, 0.37, 0.37), hex(0x7a4326));
    g.tex(Tex::Skin).capsule(Vec3::new(0.2, 1.7, 0.0), Vec3::new(0.24, 1.9, 0.0), 0.07, 0.05, hex(0x7a4326));
    let e = kit.toy(g, at);
    let mut t = Geo::new();
    t.tex(Tex::Hair).tube_tapered(&[Vec3::ZERO, Vec3::new(-0.2, -0.15, 0.0), Vec3::new(-0.27, -0.75, 0.0)], |q| 0.07 + 0.1 * (q * PI).sin(), mane);
    let t = kit.toy(t, xyz(-0.78, 1.45, 0.0));
    kit.commands.entity(t).insert(Sway { base: Quat::IDENTITY, axis: Vec3::new(0.4, 0.0, 1.0).normalize(), amp: 0.28, speed: 2.3, phase: at.translation.x });
    kit.adopt(e, &[t]);
    e
}

/// Calavera de vaca, medio enterrada.
fn skull() -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Concrete).ellipsoid(Vec3::new(0.0, 0.2, 0.0), Vec3::new(0.24, 0.2, 0.22), CREAM).ellipsoid(Vec3::new(0.0, 0.1, 0.24), Vec3::new(0.13, 0.12, 0.2), CREAM);
    for s in [-1.0f32, 1.0] {
        g.tube_tapered(&[Vec3::new(s * 0.18, 0.28, 0.0), Vec3::new(s * 0.45, 0.32, 0.02), Vec3::new(s * 0.6, 0.55, 0.05)], |q| 0.07 * (1.0 - 0.8 * q), hex(0xe8d8b8));
        g.tex(Tex::Plain).ellipsoid(Vec3::new(s * 0.12, 0.22, 0.17), Vec3::new(0.055, 0.065, 0.05), hex(0x5a3a2c)).tex(Tex::Concrete);
    }
    g
}

fn scenery(kit: &mut Kit) -> Vec<Entity> {
    let set = kit.scenery("wild_west_duel", 0, || {
        let mut g = Geo::new();
        // La calle: tierra pisada en el centro, más roja y ondulada a los lados.
        g.tex(Tex::Sand).surface(70, 70, false, |u, v| {
            let (x, z) = ((u * 2.0 - 1.0) * 60.0, 16.0 - 86.0 * v);
            let off = ((x.abs() - 7.0) / 10.0).clamp(0.0, 1.0);
            Vec3::new(x, off * 0.5 * ((x * 0.4).sin() + (z * 0.33).cos()), z)
        }, |p, _| mix(hex(0xf6bd80), hex(0xe08a54), ((p.x.abs() - 2.5) / 9.0).clamp(0.0, 1.0)));
        for s in [-1.0f32, 1.0] {
            // Rodadas que se pierden en el horizonte.
            for k in 0..16 {
                let z = 7.0 - 3.6 * k as f32;
                g.tex(Tex::Sand).ellipsoid(Vec3::new(s * (0.75 + 0.05 * (k as f32).sin()), -0.03, z), Vec3::new(0.12, 0.045, 3.6), hex(0xd88f58));
            }
            for (k, (z, w, h)) in [(-3.4f32, 5.0f32, 5.2f32), (-9.2, 5.4, 6.4), (-15.2, 5.0, 4.8), (-21.2, 5.6, 6.0), (-27.6, 5.4, 5.0)].into_iter().enumerate() {
                let c = [hex(0xc98a5c), hex(0x8fb8b0), hex(0xe0bc66), hex(0xc4705a), hex(0x8aa4c8)][(k * 2 + (s > 0.0) as usize) % 5];
                g.append(&storefront(w, h, c, k + (s > 0.0) as usize), put(s * (8.7 - 0.25 * k as f32), 0.0, z, -s * (1.02 + 0.09 * k as f32), 1.0));
            }
            for z in [-6.4f32, -12.4, -18.4] {
                g.append(&lamp_post(), xyz(s * 5.2, 0.0, z));
            }
            // Amarradero y abrevadero.
            g.tex(Tex::Wood).capsule(Vec3::new(s * 5.0, 0.95, -3.0), Vec3::new(s * 5.0, 0.95, -5.0), 0.06, 0.06, WALNUT);
            for z in [-3.1f32, -4.9] {
                g.capsule(Vec3::new(s * 5.0, 0.0, z), Vec3::new(s * 5.0, 1.05, z), 0.08, 0.07, WALNUT);
            }
            for (k, (x, z)) in [(9.8f32, 2.6f32), (13.0, 4.5), (16.0, -2.0), (19.0, -14.0), (15.0, -34.0)].into_iter().enumerate() {
                g.append(&cactus(k as f32 + s), put(s * x, 0.0, z, k as f32, 1.1 + 0.5 * dice(k)));
            }
            for (x, z, c) in [(4.2f32, -7.6f32, GOLD), (4.9, -7.9, SKY), (4.4, -13.8, hex(0xd9543a))] {
                g.append(&props::barrel(c), put(s * x, 0.0, z, x, 0.9));
            }
            for (k, (x, z)) in [(5.0f32, 3.9f32), (7.6, 3.3), (6.4, 4.4)].into_iter().enumerate() {
                g.append(&props::rock(hex(0xd98a5c), k as f32 + s), put(s * x, -0.08, z, k as f32, 0.3 + 0.25 * dice(k)));
                // Matojos secos en primer plano.
                for j in 0..6 {
                    let a = j as f32 * 1.05;
                    let at = Vec3::new(s * (x - 0.7), 0.0, z + 0.2);
                    g.tex(Tex::Hair).capsule(at, at + Vec3::new(a.cos() * 0.22, 0.42 + 0.15 * dice(j), a.sin() * 0.18), 0.025, 0.008, hex(0xd9b060));
                }
            }
        }
        g.append(&hay(), put(-4.5, 0.0, -9.9, 0.2, 1.0));
        g.append(&skull(), put(4.0, -0.03, 3.9, -0.5, 1.1));
        g.append(&wheel(), Transform::from_xyz(-5.4, 0.62, 3.2).with_rotation(Quat::from_rotation_y(0.5) * Quat::from_rotation_x(-0.25)).with_scale(Vec3::splat(1.9)));
        // Mesetas al fondo, a los lados del sol.
        for (k, (x, r, h)) in [(-40.0f32, 9.0f32, 15.0f32), (-22.0, 5.0, 10.0), (21.0, 6.0, 12.0), (39.0, 10.0, 16.0), (-10.5, 2.6, 6.5), (11.5, 2.2, 7.5)].into_iter().enumerate() {
            g.tex(Tex::Rock).lathe(Vec3::new(x, -0.5, -56.0 - 4.0 * dice(k)), &[(r * 1.5, 0.0), (r * 1.05, h * 0.35), (r, h * 0.92), (r * 0.9, h), (0.0, h * 1.02)], 15, mix(hex(0xc9603f), hex(0xe88a50), dice(k + 3)));
        }
        bunting(&mut g, Vec3::new(-6.6, 5.0, -6.4), Vec3::new(6.6, 5.0, -6.4), 0.9);
        bunting(&mut g, Vec3::new(-6.2, 5.0, -13.4), Vec3::new(6.2, 5.0, -13.4), 0.9);
        // Marco del gong.
        for s in [-1.0f32, 1.0] {
            g.tex(Tex::Wood).capsule(Vec3::new(s * 1.1, 0.0, -2.7), Vec3::new(s * 1.1, 2.9, -2.7), 0.1, 0.1, hex(0xa83a2c));
            g.capsule(Vec3::new(s * 1.1, 0.7, -2.7), Vec3::new(s * 1.45, 0.0, -2.3), 0.07, 0.07, hex(0xa83a2c));
        }
        g.capsule(Vec3::new(-1.35, 2.85, -2.7), Vec3::new(1.35, 2.85, -2.7), 0.1, 0.1, hex(0xa83a2c));
        g
    });
    let mut kids = vec![set];
    // El sol, enorme, justo detrás del gong.
    let glow = kit.material("sol poniente", Color::WHITE, |c| StandardMaterial { base_color: c, unlit: true, fog_enabled: false, alpha_mode: AlphaMode::Blend, ..default() });
    let mut sun = Geo::new();
    for (k, (r, c)) in [(11.5f32, hex(0xffa040).with_alpha(0.22)), (9.0, hex(0xffb850).with_alpha(0.4)), (6.8, hex(0xffe08a))].into_iter().enumerate() {
        sun.disc_z(Vec3::Z * 0.2 * k as f32, r, c);
    }
    let e = kit.geo(sun, &glow, xyz(0.0, 5.2, -68.0));
    kit.commands.entity(e).insert(NotShadowCaster);
    kids.push(e);
    kids.push(horse(kit, hex(0xa8653a), put(-5.9, 0.0, -4.2, -0.35, 0.95)));
    kids.push(horse(kit, hex(0xe8d0a8), put(5.9, 0.0, -4.0, PI + 0.35, 0.95)));
    // Molino de aspas y buitres que dan vueltas, por si acaso.
    let mut m = Geo::new();
    m.tex(Tex::Metal).ball(Vec3::ZERO, 0.2, hex(0xd9543a));
    for k in 0..10 {
        let q = Quat::from_rotation_z(k as f32 / 10.0 * TAU);
        m.block_q(q * Vec3::Y * 0.85, q * Quat::from_rotation_y(0.5), Vec3::new(0.17, 0.65, 0.02), if k % 2 == 0 { CREAM } else { hex(0xd9543a) });
    }
    let e = kit.toy(m, xyz(3.9, 7.4, -25.0).with_scale(Vec3::splat(1.5)));
    kit.commands.entity(e).insert(Spin(Vec3::Z * 1.1));
    kids.push(e);
    let mut tower = Geo::new();
    for (x, z) in [(-1.0f32, -1.0f32), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
        tower.tex(Tex::Wood).capsule(Vec3::new(x, 0.0, z), Vec3::new(x * 0.15, 7.3, z * 0.15 - 0.3), 0.09, 0.07, WALNUT);
    }
    kids.push(kit.toy(tower, xyz(3.9, 0.0, -25.4)));
    for k in 0..3usize {
        let pivot = kit.root(xyz(-1.0, 8.6 + 0.8 * k as f32, -30.0).with_rotation(Quat::from_rotation_y(k as f32 * 2.1)));
        kit.commands.entity(pivot).insert(Spin(Vec3::Y * 0.35));
        let mut b = gull();
        b.paint(|_, _| hex(0x5a3a34));
        let b = kit.toy(b, put(0.0, 0.0, 5.0, 0.0, 1.5));
        kit.adopt(pivot, &[b]);
        kids.push(pivot);
    }
    // Polvo dorado que arrastra el viento.
    kids.extend(flurry(kit, 60, hex(0xffd9a0), Vec3::new(9.0, 4.0, 6.0), 0.07, 0.03));
    kids.extend(crate::sky::spawn(kit, hex(0xffa050), hex(0xb0487a)));
    kids
}

const POST: f32 = 3.5;

fn setup(mut kit: Kit, session: Res<Session>, lobby: Res<Lobby>, run: Res<Run>, mut rig: ResMut<CameraRig>) {
    let root = scene_root(&mut kit);
    let pair = run.duelists();
    let mut kids = scenery(&mut kit);
    for (k, i) in pair.into_iter().enumerate() {
        let s = k as f32 * 2.0 - 1.0;
        let e = player(&mut kit, &session, i, put(s * POST, 0.0, 0.8, -s * 1.15, 1.25), Anim::Idle);
        name_over(&mut kit, e, i, &session, 3.0);
        kids.push(e);
    }
    kids.extend(audience(&mut kit, &session, pair, |k| {
        let s = if k % 2 == 0 { -1.0 } else { 1.0 };
        put(s * (2.25 + 1.0 * (k / 2) as f32), 0.0, -3.0 - 0.5 * (k / 2) as f32, -s * 0.25, 0.95)
    }));
    let gong = kit.toy(gong(), xyz(0.0, 1.9, -2.6));
    let rooster = kit.toy(rooster(), put(-5.6, 0.0, 1.4, 1.2, 1.3));
    let hat = kit.toy(hat(), xyz(0.0, -5.0, 0.0));
    let weed = kit.toy(tumbleweed(), xyz(-12.0, 0.5, 1.9));
    kids.extend([gong, rooster, hat, weed]);
    kit.adopt(root, &kids);
    rig.cut_to(Vec3::new(0.0, 1.9, 9.2), Vec3::new(0.0, 1.75, 0.0), 0.6);
    // Como mandan los cánones: a ras de suelo, por detrás de una bota y hacia el sol.
    opening(&mut kit, &rig, vec![(Vec3::new(-4.9, 0.5, 2.6), Vec3::new(2.4, 1.2, 0.0), 0.6), (Vec3::new(-1.2, 1.3, 4.2), Vec3::new(3.4, 1.8, 0.8), 0.52), (Vec3::new(1.2, 1.3, 4.6), Vec3::new(-3.4, 1.8, 0.8), 0.52)], 0.0);
    let level = lobby.difficulty;
    let mut s = Street {
        pair, script: Script::new(rand::random), from: 0.0, tries: 0, drew: [None; 2], react: [0.0; 2], fooled: [false; 2], shown: 0, rung: false, rooster, hat, weed, gong, trick: None, ended: None,
    };
    s.nerves(level);
    kit.commands.insert_resource(s);
}

impl Street {
    fn nerves(&mut self, level: Difficulty) {
        self.react = [0, 1].map(|_| gauss(by_level(level, [0.52, 0.38, 0.27]), 0.06).max(0.17));
        self.fooled = [0, 1].map(|_| rand::random::<f32>() < by_level(level, [0.2, 0.1, 0.04]));
    }
}

fn play(mut kit: Kit, mut table: Table, mut s: ResMut<Street>, mut actors: Query<(&Actor, &mut Transform, &mut AvatarAnim)>, mut tf: Query<&mut Transform, Without<Actor>>) {
    let s = &mut *s;
    let (n, t, level) = (table.n(), table.t(), table.level());
    let now = t - s.from;
    let live = s.ended.is_none();
    if live {
        // Señuelos y gong.
        if let Some((at, trick)) = s.script.tricks.get(s.shown).copied().filter(|x| now >= x.0) {
            s.shown += 1;
            s.trick = Some((at, trick));
            sfx(&mut kit.commands, if trick == Trick::Rooster { Sfx::Zap } else { Sfx::Wind });
            let (p, text) = if trick == Trick::Rooster { (Vec3::new(-4.9, 2.9, 1.4), "¡Quiquiriquí!") } else { (Vec3::new(0.0, 4.4, 0.0), "¡Mi sombrero!") };
            pop_text(&mut kit, p, text, 34.0, hex(0xc25a2c), 1.2);
        }
        if !s.rung && now >= s.script.gong {
            s.rung = true;
            sfx(&mut kit.commands, Sfx::Bell);
            sfx(&mut kit.commands, Sfx::Go);
            shout(&mut kit.commands, "¡YA!", PINK, 0.8);
            burst(&mut kit, Vec3::new(0.0, 1.9, -2.4), GOLD, 18, 0.12, 3.6);
        }
        for i in table.pressed() {
            if let Some(k) = s.pair.iter().position(|p| *p == i) {
                s.drew[k].get_or_insert(now);
            }
        }
        for k in (0..2).filter(|k| table.bot(s.pair[*k])) {
            let bait = s.trick.filter(|_| s.fooled[k]).map(|x| x.0 + s.react[k]);
            if now >= bait.unwrap_or(f32::MAX).min(s.script.gong + s.react[k]) {
                // La marca es la hora exacta, no la del fotograma: así no hay empates falsos.
                s.drew[k].get_or_insert(bait.unwrap_or(f32::MAX).min(s.script.gong + s.react[k]));
            }
        }
        let mut end = judge(s.script.gong, s.drew);
        if end.is_none() && now > s.script.gong + ASLEEP {
            if s.tries >= 1 {
                end = Some(End::Draw(ASLEEP));
            } else {
                s.tries += 1;
                s.from = t;
                s.script = Script::new(rand::random);
                (s.shown, s.rung, s.trick) = (0, false, None);
                s.nerves(level);
                shout(&mut kit.commands, "¿Estáis dormidos? ¡Otra vez!", SKY, 1.6);
            }
        }
        if let Some(end) = end {
            s.ended = Some((t, end));
            match end {
                End::Jumped(k) => {
                    sfx(&mut kit.commands, Sfx::Bad);
                    shout(&mut kit.commands, "¡Salida falsa!", TEAM[0], 1.6);
                    jolt(&mut kit, s.pair[k]);
                }
                End::Won(k, _) => {
                    sfx(&mut kit.commands, Sfx::Shot);
                    let w = k as f32 * 2.0 - 1.0;
                    burst(&mut kit, Vec3::new(-w * POST, 1.9, 1.0), PINK, 30, 0.14, 4.2);
                    smoke(&mut kit, Vec3::new(w * (POST - 0.9), 1.6, 0.9), CREAM, 0.6);
                    jolt(&mut kit, s.pair[1 - k]);
                }
                End::Draw(_) => sfx(&mut kit.commands, Sfx::Fanfare),
            }
            if let End::Won(k, _) | End::Jumped(k) = end {
                let w = if matches!(end, End::Won(..)) { k } else { 1 - k };
                hooray(&mut kit, Vec3::new((w as f32 * 2.0 - 1.0) * POST, 2.8, 0.8));
                close_up(&mut table.rig, Vec3::new((w as f32 * 2.0 - 1.0) * 2.0, 1.6, 0.6), 7.4);
            }
        }
    }
    let end = s.ended.map(|e| e.1);
    let after = s.ended.map_or(0.0, |e| t - e.0);
    // La bola de heno rueda entre los dos, el gallo salta y el sombrero vuela.
    if let Ok(mut p) = tf.get_mut(s.weed) {
        let x = -12.0 + (t * 2.6) % 24.0;
        *p = xyz(x, 0.45 + 0.35 * (t * 4.2).sin().abs(), 2.1).with_rotation(Quat::from_rotation_z(-t * 5.0));
    }
    let since = s.trick.map(|(at, k)| (now - at, k));
    if let Ok(mut p) = tf.get_mut(s.rooster) {
        let q = since.filter(|x| x.1 == Trick::Rooster && x.0 < 1.1).map_or(0.0, |x| x.0 / 1.1);
        p.translation.y = 1.0 * (q * PI * 2.0).sin().abs();
        p.rotation = Quat::from_rotation_y(1.2) * Quat::from_rotation_x(-0.5 * (q * PI).sin() + 0.05 * (t * 3.0).sin());
    }
    if let Ok(mut p) = tf.get_mut(s.hat) {
        *p = match since.filter(|x| x.1 == Trick::Hat && x.0 < 1.6) {
            Some((k, _)) => xyz(-7.0 + 9.0 * k, 2.6 + 1.1 * (k * 3.0).sin(), 1.2).with_rotation(Quat::from_rotation_y(k * 7.0) * Quat::from_rotation_z(0.4 * (k * 6.0).sin())).with_scale(Vec3::splat(1.3)),
            None => Transform::from_scale(HIDDEN),
        };
    }
    if let Ok(mut p) = tf.get_mut(s.gong) {
        let k = if s.rung { (now - s.script.gong).max(0.0) } else { 9.0 };
        p.rotation = Quat::from_rotation_x(0.45 * (k * 16.0).sin() * (-2.2 * k).exp());
    }
    for (a, mut p, mut anim) in &mut actors {
        let Some(k) = s.pair.iter().position(|i| *i == a.0) else { continue };
        let side = k as f32 * 2.0 - 1.0;
        let home = Vec3::new(side * POST, 0.0, 0.8);
        let (lost, won) = match end {
            Some(End::Won(w, _)) => (w != k, w == k),
            Some(End::Jumped(j)) => (j == k, j != k),
            _ => (false, false),
        };
        p.translation = home;
        if lost && matches!(end, Some(End::Won(..))) {
            // Sale despedido con una voltereta.
            let q = (after / 0.8).min(1.0);
            p.translation = home + Vec3::new(side * 0.35 * q, 4.0 * q * (1.0 - q), -0.7 * q);
            anim.play(if q < 1.0 { Anim::Tumble } else { Anim::Sad });
        } else {
            anim.play(if lost {
                Anim::Shock
            } else if won {
                if after < 0.9 { Anim::Aim } else { Anim::Party }
            } else if s.drew[k].is_some() {
                Anim::Aim
            } else {
                Anim::Idle
            });
        }
        p.rotation = Quat::from_rotation_y(if won && after > 0.9 { 0.0 } else { -side * 1.15 });
    }
    table.clock(match end {
        Some(End::Won(k, _)) => format!("¡Gana {}!", table.session.name(s.pair[k])),
        Some(End::Jumped(k)) => format!("¡{} se ha adelantado!", table.session.name(s.pair[k])),
        Some(End::Draw(_)) => "¡Empate!".into(),
        None if s.rung => "¡YA!".into(),
        None => "Quietos…".into(),
    });
    for i in 0..n {
        let Some(k) = s.pair.iter().position(|p| *p == i) else {
            table.score(i, "Animando");
            table.button(i, "¡Anima a los duelistas!", false);
            continue;
        };
        table.score(i, match (end, s.drew[k]) {
            (Some(End::Jumped(j)), _) if j == k => "Salida falsa".into(),
            (_, Some(d)) if d >= s.script.gong => format!("{} s", decimal(d - s.script.gong, 3)),
            _ => "Preparado".into(),
        });
        let text = if !live { "¡Mira la tele!" } else if s.rung { "¡YA! ¡YA! ¡YA!" } else { "Espera al gong… no te adelantes" };
        table.pad(i, text, live, Pad::Flick { label: "¡AHORA!".into(), balance: false });
    }
    if let Some((_, end)) = s.ended.filter(|e| t > e.0 + 3.0) {
        let time = |k: usize| s.drew[k].filter(|d| *d >= s.script.gong).map(|d| d - s.script.gong);
        for k in 0..2 {
            if let Some(d) = time(k) {
                table.record(s.pair[k], d);
            }
        }
        let winner = match end { End::Won(k, _) => Some(k), End::Jumped(k) => Some(1 - k), End::Draw(_) => None };
        let detail = [0usize, 1].map(|k| match end {
            End::Jumped(j) if j == k => "Salida falsa".into(),
            End::Jumped(_) => "Sangre fría".into(),
            _ => time(k).map_or("Ni se ha movido".into(), |d| format!("{} s", decimal(d, 3))),
        });
        table.run.finish(duel(n, s.pair, winner, detail));
    }
}

pub fn miniature(kit: &mut Kit, kids: &mut Vec<Entity>) -> (Vec3, Vec3, f32, Color) {
    kids.extend(scenery(kit));
    kids.push(kit.toy(gong(), xyz(0.0, 1.9, -2.6)));
    kids.push(kit.toy(tumbleweed(), xyz(0.2, 0.5, 2.2)));
    for (k, s) in [-1.0f32, 1.0].into_iter().enumerate() {
        let e = kit.avatar_playing(&dressed(k, [0, 5][k]), put(s * 2.5, 0.0, 1.2, -s * 0.95, 1.35), Anim::Aim, k as f32);
        kids.push(e);
        kids.push(kit.toy(hat(), put(s * 2.5 - s * 0.05, 2.36, 1.2, 0.0, 0.85)));
    }
    (Vec3::new(0.0, 1.7, 7.8), Vec3::new(0.0, 1.75, 0.0), 0.62, hex(0xf2935a))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jumping_the_gong_loses_at_once() {
        assert_eq!(judge(5.0, [None, None]), None);
        assert_eq!(judge(5.0, [Some(4.9), None]), Some(End::Jumped(0)));
        assert_eq!(judge(5.0, [Some(4.0), Some(3.0)]), Some(End::Jumped(1)), "el primero en adelantarse");
        assert!(matches!(judge(5.0, [Some(5.4), Some(5.3)]), Some(End::Won(1, t)) if (t - 0.3).abs() < 1e-4));
        assert!(matches!(judge(5.0, [Some(5.2), None]), Some(End::Won(0, _))));
        assert!(matches!(judge(5.0, [Some(5.3), Some(5.305)]), Some(End::Draw(_))));
    }

    #[test]
    fn there_are_up_to_two_tricks_before_the_gong() {
        let mut seen = [0; 3];
        for _ in 0..600 {
            let s = Script::new(rand::random);
            assert!(s.tricks.len() <= 2 && (2.0..12.0).contains(&s.gong));
            assert!(s.tricks.windows(2).all(|w| w[1].0 > w[0].0 + 1.5 && w[0].1 != w[1].1));
            assert!(s.tricks.iter().all(|k| k.0 + 1.5 < s.gong), "el gong nunca pisa a un señuelo");
            seen[s.tricks.len()] += 1;
        }
        assert!(seen.iter().all(|k| *k > 100), "{seen:?}");
    }
}
