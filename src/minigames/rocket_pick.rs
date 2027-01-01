//! Elegir cohetes: todos despegan a la vez, pero nadie sabe cuánto combustible lleva cada uno.

use super::decor::*;
use super::shared::{fence, flurry};
use super::table::*;
use super::vote::Vote;
use super::*;
use crate::avatar::{Anim, AvatarAnim};
use crate::booth::dressed;
use crate::network::Choice;
use crate::props;
use crate::textures::Tex;

const THINK: f32 = 9.0;
/// Embarque, con el conteo final, y espera después de que caiga el penúltimo.
const BOARD: f32 = 1.9;
const VICTORY: f32 = 2.4;
const GAP: f32 = 2.35;

/// Nombre y color de cada cohete.
const PAINT: [(&str, &str); 8] = [
    ("Rojo", "#e8483f"), ("Azul", "#3f86e0"), ("Verde", "#3fa860"), ("Amarillo", "#eab52a"),
    ("Morado", "#8f5fd8"), ("Naranja", "#ec7a2c"), ("Turquesa", "#2fb3b0"), ("Rosa", "#ec6aa6"),
];

fn paint(k: usize) -> Color {
    Srgba::hex(PAINT[k].1).map_or(Color::WHITE, Color::Srgba)
}

/// Un cohete por jugador; quien juega solo elige entre tres.
fn rockets(n: usize) -> usize {
    if n == 1 { 3 } else { n }
}

/// Segundos de combustible de cada cohete: todos distintos, y bien separados para que
/// caigan de uno en uno.
fn fuels(n: usize, mut r: impl FnMut() -> f32) -> Vec<f32> {
    let gap = (8.4 / n as f32).min(2.4);
    let mut v: Vec<f32> = (0..n).map(|k| 3.0 + gap * k as f32 + gap * 0.55 * r()).collect();
    for i in (1..n).rev() {
        v.swap(i, (r() * (i + 1) as f32) as usize % (i + 1));
    }
    v
}

/// Kilómetros que alcanza un cohete que quema `t` segundos.
fn altitude(t: f32) -> f32 {
    3.2 * t * t
}

/// Altura en la escena a los `t` segundos del despegue: arranca con esfuerzo.
fn height(t: f32) -> f32 {
    const V: f32 = 13.0;
    V * (t - 1.7 * (1.0 - (-t / 1.7).exp()))
}

#[derive(Resource)]
struct Base {
    vote: Vote,
    fuel: Vec<f32>,
    /// Segundos desde que se cerró la elección.
    closed: Option<f32>,
    smoke: f32,
    space: bool,
    out: Vec<bool>,
    done: bool,
}

#[derive(Component, Clone, Copy)]
enum Part {
    Rocket(usize),
    Flame(usize),
    Canopy(usize),
    /// Va con la cámara: cúpula, luna y estrellas.
    Sky(f32),
}

pub fn plugin(app: &mut App) {
    install(app, MinigameId::RocketPick, setup, play);
}

/// Cohete panzudo con balconcillo delante para que se vea al pasajero.
fn rocket(k: usize) -> Geo {
    let c = paint(k);
    let mut g = Geo::new();
    g.tex(Tex::Metal).lathe(Vec3::Y * 0.55, &[(0.0, 0.0), (0.5, 0.0), (0.68, 0.7), (0.74, 1.5), (0.66, 2.5), (0.6, 2.7)], 36, hex(0xf4efe6));
    g.lathe(Vec3::Y * 3.25, &[(0.6, 0.0), (0.46, 0.55), (0.2, 1.1), (0.0, 1.35)], 36, c);
    g.tex(Tex::Plain).ball(Vec3::Y * 4.64, 0.09, hex(0xffe27a));
    g.tex(Tex::Metal);
    for (y, r) in [(0.95, 0.63), (2.95, 0.65)] {
        g.torus(Vec3::Y * y, r, 0.055, c);
    }
    // Remaches y ventanillas a los lados.
    for j in 0..14 {
        let a = j as f32 / 14.0 * std::f32::consts::TAU;
        g.ball(Vec3::new(a.cos() * 0.67, 2.78, a.sin() * 0.67), 0.03, hex(0xb8bcc8));
    }
    for s in [-1.0f32, 1.0] {
        let (sn, cs) = (s * 0.95f32).sin_cos();
        let q = Quat::from_rotation_y(s * 0.95) * Quat::from_rotation_x(1.571);
        g.torus_oriented(Vec3::new(sn * 0.7, 2.45, cs * 0.7), q, 0.16, 0.04, c);
        g.tex(Tex::Lamp).append(&{ let mut w = Geo::new(); w.tex(Tex::Lamp).ellipsoid_res(Vec3::ZERO, Vec3::new(0.15, 0.15, 0.03), hex(0xffdf9a), 16, 7); w }, Transform::from_xyz(sn * 0.69, 2.45, cs * 0.69).with_rotation(Quat::from_rotation_y(s * 0.95)));
        g.tex(Tex::Metal);
    }
    // Aletas.
    for j in 0..3 {
        let q = Quat::from_rotation_y(j as f32 * 2.094 + 0.52);
        g.prism(&[Vec2::new(0.55, 1.75), Vec2::new(0.48, 0.65), Vec2::new(1.08, 0.0), Vec2::new(1.18, 0.62)], 0.11, Transform::from_rotation(q), c);
    }
    // Tobera.
    g.lathe(Vec3::Y * 0.12, &[(0.44, 0.0), (0.3, 0.46), (0.0, 0.46)], 28, hex(0x4a4f5c));
    // Balcón del pasajero.
    g.tex(Tex::Wood).lathe(Vec3::new(0.0, 1.12, 0.86), &[(0.0, 0.0), (0.3, 0.0), (0.42, 0.1), (0.0, 0.12)], 24, OAK);
    g.tex(Tex::Metal).torus(Vec3::new(0.0, 1.72, 0.86), 0.42, 0.035, c);
    for j in 0..6 {
        let a = j as f32 / 5.0 * std::f32::consts::PI;
        g.capsule(Vec3::new(a.cos() * 0.41, 1.2, 0.86 + a.sin() * 0.41), Vec3::new(a.cos() * 0.42, 1.72, 0.86 + a.sin() * 0.42), 0.02, 0.02, hex(0xd6dce6));
    }
    g
}

fn canopy(c: Color) -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Cloth).surface(32, 8, true, |u, v| {
        let a = -u * std::f32::consts::TAU;
        let b = (1.0 - v) * 1.35;
        let r = 1.75 * b.sin() * (1.0 + 0.05 * (a * 8.0).cos().abs());
        Vec3::new(a.cos() * r, 6.1 + 1.5 * b.cos(), a.sin() * r)
    }, |p, _| if ((p.z.atan2(p.x) / std::f32::consts::TAU + 1.0) * 8.0) as i32 % 2 == 0 { c } else { CREAM });
    for j in 0..8 {
        let a = j as f32 / 8.0 * std::f32::consts::TAU;
        g.capsule(Vec3::new(a.cos() * 1.7, 6.45, a.sin() * 1.7), Vec3::new(a.cos() * 0.15, 4.55, a.sin() * 0.15), 0.014, 0.014, hex(0xf4efe6));
    }
    g
}

/// Torre de lanzamiento: celosía de metal con luces.
fn gantry(h: f32) -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Metal);
    let c = hex(0xe0583c);
    for (x, z) in [(-0.4, -0.4), (0.4, -0.4), (0.4, 0.4), (-0.4, 0.4)] {
        g.block(Vec3::new(x, h / 2.0, z), Vec3::new(0.05, h / 2.0, 0.05), c);
    }
    let levels = (h / 0.95) as usize;
    for k in 0..levels {
        let y = k as f32 * 0.95;
        let f = if k % 2 == 0 { 0.4 } else { -0.4 };
        for z in [-0.4, 0.4] {
            g.capsule(Vec3::new(-f, y, z), Vec3::new(f, y + 0.95, z), 0.03, 0.03, hex(0xf4efe6));
            g.block(Vec3::new(0.0, y + 0.95, z), Vec3::new(0.42, 0.03, 0.03), c);
        }
        for x in [-0.4, 0.4] {
            g.capsule(Vec3::new(x, y, f), Vec3::new(x, y + 0.95, -f), 0.03, 0.03, hex(0xf4efe6));
        }
    }
    g.block(Vec3::new(0.0, h, 0.0), Vec3::new(0.55, 0.06, 0.55), hex(0x59616f));
    g.tex(Tex::Lamp).ball(Vec3::Y * (h + 0.22), 0.16, hex(0xff5a4a));
    g
}

/// La isla de la base, con su mar y sus palmeras.
fn scenery(kit: &mut Kit, n: usize) -> Vec<Entity> {
    let half = (n as f32 * GAP / 2.0 + 1.0).max(5.0);
    let set = kit.scenery("rocket_pick", n, || {
        let mut g = Geo::new();
        g.tex(Tex::Sand).lathe(Vec3::new(0.0, -1.6, -2.0), &[(half + 13.5, 0.0), (half + 11.0, 1.1), (half + 8.0, 1.5), (0.0, 1.56)], 48, hex(0xffe7b8));
        g.tex(Tex::Grass).lathe(Vec3::new(0.0, -0.14, -4.0), &[(half + 7.2, 0.0), (half + 6.6, 0.1), (0.0, 0.1)], 40, hex(0xc8e48e));
        // Explanada de cemento con señales pintadas.
        g.tex(Tex::Concrete).rounded_box(Vec3::new(0.0, -0.08, 0.2), Vec3::new(half + 1.6, 0.1, 3.7), 0.05, hex(0xe6e2dc));
        for k in 0..((half * 2.0 + 2.6) / 0.7) as usize {
            g.tex(Tex::Plain).block(Vec3::new(-half - 1.2 + k as f32 * 0.7, 0.026, 3.55), Vec3::new(0.2, 0.004, 0.13), if k % 2 == 0 { hex(0xffd23a) } else { hex(0x3a3f4c) });
        }
        for (k, x) in row(n, GAP).into_iter().enumerate() {
            g.tex(Tex::Concrete).cylinder(Vec3::new(x, 0.0, -0.9), 1.08, 0.16, 0.04, hex(0xd2cdc6));
            g.tex(Tex::Plain).torus(Vec3::new(x, 0.17, -0.9), 0.95, 0.045, paint(k));
            for j in 0..8 {
                let a = j as f32 / 8.0 * std::f32::consts::TAU;
                g.tex(Tex::Lamp).ball(Vec3::new(x + a.cos() * 1.02, 0.18, -0.9 + a.sin() * 1.02), 0.05, hex(0xffe39a));
            }
            g.append(&gantry(4.4 + 0.5 * dice(k)), xyz(x + 0.1, 0.0, -2.75));
            // Brazo de la torre.
            g.tex(Tex::Metal).block(Vec3::new(x + 0.1, 3.0, -2.0), Vec3::new(0.09, 0.07, 0.45), hex(0xf4efe6));
        }
        // Hangar, torre de control, antena y depósitos.
        let x = -half - 3.6;
        g.tex(Tex::Metal).surface(4, 20, false, |u, v| { let a = v * std::f32::consts::PI; Vec3::new(x + 2.6 * a.cos(), 2.9 * a.sin(), -8.6 + (1.0 - u) * 5.6) }, |_, _| hex(0xb8d4dc));
        let front: Vec<Vec2> = (0..=18).map(|k| { let a = k as f32 / 18.0 * std::f32::consts::PI; Vec2::new(a.cos() * 2.58, a.sin() * 2.88) }).collect();
        g.prism(&front, 0.1, xyz(x, 0.0, -3.1), hex(0xe8efee));
        g.tex(Tex::Plain).block(Vec3::new(x, 0.95, -3.02), Vec3::new(1.5, 0.95, 0.03), hex(0x4a5a70));
        g.append(&star(0.4, hex(0xffc93a)), xyz(x, 2.35, -3.0));
        let x = half + 3.2;
        g.tex(Tex::Concrete).lathe(Vec3::new(x, 0.0, -5.4), &[(1.0, 0.0), (0.72, 0.5), (0.62, 4.2), (1.35, 5.0), (1.35, 5.1), (0.0, 5.1)], 28, hex(0xf6eee2));
        g.tex(Tex::Lamp).lathe(Vec3::new(x, 5.1, -5.4), &[(1.2, 0.0), (1.36, 0.8)], 24, hex(0x8fe0f0));
        g.tex(Tex::Metal).lathe(Vec3::new(x, 5.9, -5.4), &[(1.55, 0.0), (1.5, 0.12), (0.5, 0.45), (0.0, 0.5)], 28, hex(0xe0583c));
        g.capsule(Vec3::new(x, 6.3, -5.4), Vec3::new(x, 8.0, -5.4), 0.05, 0.02, hex(0xd6dce6));
        for k in 0..3 {
            g.tex(Tex::Metal).capsule(Vec3::new(x + 2.2 + k as f32 * 1.35, 0.9, -5.0), Vec3::new(x + 2.2 + k as f32 * 1.35, 2.1, -5.0), 0.6, 0.6, [hex(0xf4efe6), hex(0xffd23a), hex(0xf4efe6)][k]);
        }
        let mut dish = Geo::new();
        dish.tex(Tex::Metal).lathe(Vec3::ZERO, &[(0.0, 0.0), (0.9, 0.18), (1.5, 0.62), (1.44, 0.66), (0.86, 0.26), (0.0, 0.1)], 30, hex(0xf4efe6));
        dish.capsule(Vec3::Y * 0.1, Vec3::Y * 0.95, 0.04, 0.03, hex(0x59616f)).ball(Vec3::Y * 1.0, 0.11, hex(0xe0583c));
        g.append(&dish, Transform::from_xyz(-half - 7.6, 2.0, -4.4).with_rotation(Quat::from_euler(EulerRot::YXZ, 0.6, 0.8, 0.0)));
        g.tex(Tex::Metal).capsule(Vec3::new(-half - 7.6, 0.0, -4.4), Vec3::new(-half - 7.6, 2.0, -4.4), 0.2, 0.12, hex(0x59616f));
        for k in 0..15usize {
            let s = if k % 2 == 0 { -1.0f32 } else { 1.0 };
            let at = Vec3::new(s * (half + 2.4 + 5.0 * dice(k)), -0.05, 2.8 - 13.0 * dice(k + 30));
            match k % 3 {
                0 => g.append(&props::palm(s * 0.7), put(at.x, 0.0, at.z, 0.0, 1.0 + 0.3 * dice(k))),
                1 => g.append(&props::bush(hex(0x6ab04a), k as f32), put(at.x, 0.0, at.z, 0.0, 1.2)),
                _ => g.append(&props::rock(hex(0xb8ab98), k as f32), put(at.x, 0.0, at.z, 0.0, 1.2)),
            };
        }
        // Curiosos en primera fila, detrás de unos arbustos.
        front_row(&mut g, half + 6.0, -0.75, 6.1);
        for k in 0..(half * 1.2) as usize + 6 {
            let x = (k as f32 + 0.5) / ((half * 1.2) as usize + 6) as f32 * (2.0 * half + 11.0) - half - 5.5;
            g.append(&props::bush(mix(hex(0x4f9b45), hex(0x8fca4e), dice(k + 4)), k as f32), put(x, -0.25, 5.2 + 0.3 * dice(k), 0.0, 0.75));
        }
        // Camión cisterna con su manguera, valla, curiosos y guirnalda de bombillas.
        let mut truck = Geo::new();
        truck.tex(Tex::Metal).rounded_box(Vec3::new(0.0, 0.5, 0.0), Vec3::new(1.7, 0.12, 0.5), 0.05, hex(0x3a3f4c));
        truck.rounded_box(Vec3::new(-1.2, 1.05, 0.0), Vec3::new(0.45, 0.55, 0.52), 0.14, hex(0xf2b52e));
        truck.tex(Tex::Plain).rounded_box(Vec3::new(-1.3, 1.25, 0.03), Vec3::new(0.37, 0.24, 0.51), 0.06, hex(0x2c3f58));
        truck.tex(Tex::Metal).capsule(Vec3::new(-0.2, 1.12, 0.0), Vec3::new(1.25, 1.12, 0.0), 0.52, 0.52, hex(0xf4efe6));
        for x in [0.0f32, 0.55, 1.1] {
            truck.torus_oriented(Vec3::new(x, 1.12, 0.0), Quat::from_rotation_z(1.571), 0.53, 0.035, hex(0xe0583c));
        }
        for x in [-1.2f32, 0.5, 1.2] {
            for z in [-0.48f32, 0.5] {
                truck.tex(Tex::Metal).cylinder_z(Vec3::new(x, 0.32, z), 0.32, 0.1, COAL).cylinder_z(Vec3::new(x, 0.32, z + 0.06), 0.15, 0.08, hex(0xd6dce6));
            }
        }
        g.append(&truck, put(-half - 1.4, 0.02, 1.5, 0.5, 1.0));
        g.tex(Tex::Plain).tube(&[Vec3::new(-half - 0.3, 0.8, 0.9), Vec3::new(-half + 0.2, 0.08, 0.5), Vec3::new(-half + 0.7, 0.06, -0.5), Vec3::new(row(n, GAP)[0] - 0.8, 0.25, -0.9)], 0.06, hex(0xe0583c));
        fence(&mut g, Vec3::new(half + 1.9, 0.0, 3.4), Vec3::new(half + 1.9, 0.0, -2.4), 0.7, CREAM);
        g.append(&stand(5.0, 3, 210), put(half + 3.3, 0.0, 0.4, -1.1, 0.85));
        for s in [-1.0f32, 1.0] {
            g.append(&lamp_post(), xyz(s * (half + 1.3), 0.02, -1.6));
        }
        string_lights(&mut g, Vec3::new(-half - 1.3, 3.5, -1.6), Vec3::new(half + 1.3, 3.5, -1.6), 0.5);
        g
    });
    let mut kids = vec![set];
    // Vapor de los depósitos y un sol enorme que se hunde en el mar.
    kids.extend(flurry(kit, 40, hex(0xfff3e6), Vec3::new(half, 1.5, 1.5), -0.5, 0.075));
    kids.extend(great_sun(kit, Vec3::new(-half * 0.55 - 34.0, 9.0, -150.0), 13.0, hex(0xffd27a)));
    let mut sea = Geo::new();
    sea.tex(Tex::Water).surface(40, 40, false, |u, v| Vec3::new(-150.0 + u * 300.0, -1.25, 60.0 - v * 260.0), |_, _| Color::WHITE);
    sea.weigh(|p, _| Vec4::new(((p.length() - half - 9.0) / 16.0).clamp(0.05, 1.0), 0.0, 0.0, 1.0));
    let m = kit.mats.sea.clone();
    kids.push(kit.geo(sea, &m, Transform::IDENTITY));
    let d = crate::sky::dome(kit, hex(0xffb27a), hex(0x5a6ad0));
    kit.commands.entity(d).insert(Part::Sky(0.0));
    kids.push(d);
    // Nubes a varias alturas: al atravesarlas se nota la subida.
    for k in 0..34usize {
        let y = 9.0 + k as f32 * 1.9;
        // Siempre por detrás de los cohetes, para no tapar a nadie.
        let z = -5.0 - 14.0 * dice(k + 7);
        let spread = 38.0;
        let e = kit.toy(props::cloud(k), Transform::from_xyz((dice(k) - 0.5) * spread, y, z).with_scale(Vec3::splat(1.1 + 1.6 * dice(k + 3))));
        kit.commands.entity(e).insert(Cross { velocity: Vec3::X * (0.3 + 0.5 * dice(k)), limit: 24.0 });
        kids.push(e);
    }
    kids
}

/// Dónde espera cada jugador antes de elegir.
fn lounge(i: usize, n: usize) -> Vec3 {
    Vec3::new(row(n, 1.35)[i], 0.02, 2.7)
}

fn setup(mut kit: Kit, session: Res<Session>, mut rig: ResMut<CameraRig>) {
    let root = scene_root(&mut kit);
    let n = session.len();
    let m = rockets(n);
    let mut kids = scenery(&mut kit, m);
    let glow = kit.mats.glow.clone();
    for (k, x) in row(m, GAP).into_iter().enumerate() {
        let r = kit.toy(rocket(k), Transform::IDENTITY);
        let f = kit.geo(props::flame(), &glow, Transform::from_xyz(0.0, 0.2, 0.0).with_scale(Vec3::splat(0.001)));
        kit.commands.entity(f).insert((Part::Flame(k), NotShadowCaster));
        let c = kit.toy(canopy(paint(k)), Transform::from_scale(Vec3::splat(0.001)));
        kit.commands.entity(c).insert(Part::Canopy(k));
        let holder = kit.root(xyz(x, 0.16, -0.9));
        kit.adopt(holder, &[r, f, c]);
        kit.commands.entity(holder).insert(Part::Rocket(k));
        let t = crate::ui::world::tag(&mut kit.commands, crate::ui::world::WorldLabel::over(holder, 5.15), &(k + 1).to_string(), 38.0, darken(paint(k), 0.15), Color::WHITE);
        kit.commands.entity(t).insert(DespawnOnExit(Screen::Minigame));
        kids.push(holder);
    }
    for i in 0..n {
        kids.push(player(&mut kit, &session, i, Transform::from_translation(lounge(i, n)), Anim::Think));
    }
    // El espacio: luna, un planeta con anillo y estrellas, que esperan arriba.
    let mut far = Geo::new();
    for k in 0..240usize {
        let at = Vec3::new((dice(k) - 0.5) * 190.0, 74.0 + 120.0 * dice(k + 500), -70.0 - 40.0 * dice(k + 900));
        far.ellipsoid_res(at, Vec3::splat(0.12 + 0.28 * dice(k + 77).powi(3)), [Color::WHITE, hex(0xffe9b0), hex(0xbcd8ff)][k % 3], 6, 4);
    }
    let e = kit.geo(far, &glow, Transform::IDENTITY);
    kit.commands.entity(e).insert(NotShadowCaster);
    let big = kit.toy(moon(hex(0xf4ecd8)), Transform::from_xyz(-20.0, 108.0, -46.0).with_scale(Vec3::splat(7.0)));
    let mut p = Geo::new();
    p.tex(Tex::Sand).sphere(Vec3::ZERO, 1.0, hex(0xf0a070));
    for (r, c) in [(1.5, hex(0xffe0a8)), (1.75, hex(0xe8b088)), (1.98, hex(0xffe9c8))] {
        p.tex(Tex::Sand).lathe(Vec3::ZERO, &[(r + 0.1, 0.0), (r + 0.1, 0.02), (r - 0.1, 0.02), (r - 0.1, 0.0)], 48, c);
    }
    let ringed = kit.toy(p, Transform::from_xyz(26.0, 88.0, -52.0).with_scale(Vec3::splat(5.0)).with_rotation(Quat::from_euler(EulerRot::XYZ, 0.4, 0.0, 0.35)));
    kids.extend([e, big, ringed]);
    kit.adopt(root, &kids);
    front_camera(&mut rig, m as f32 * GAP + 1.8, 14.0, Vec3::new(0.0, 2.45, 0.0), 1.5);
    let home = (rig.eye, rig.look, rig.fov);
    let x = row(m, GAP)[0];
    premiere(&mut kit, &mut rig, &[(Vec3::new(x - 2.2, 0.5, 3.8), Vec3::new(x + 0.4, 3.4, -0.9), 0.75), (Vec3::new(1.6, 1.4, 8.6), Vec3::new(0.3, 2.6, -0.9), 0.66)], home);
    kit.commands.insert_resource(Base { vote: Vote::new(n, THINK, true), fuel: fuels(m, rand::random), closed: None, smoke: 0.0, space: false, out: vec![false; m], done: false });
}

fn play(mut kit: Kit, mut table: Table, mut s: ResMut<Base>, mut parts: Query<(&Part, &mut Transform), Without<Actor>>, mut actors: Query<(&Actor, &mut Transform, &mut AvatarAnim), Without<Part>>) {
    let s = &mut *s;
    let (n, dt, t) = (table.n(), table.dt(), table.t());
    let m = s.fuel.len();
    let xs = row(m, GAP);
    let seat = |k: usize, y: f32| Vec3::new(xs[k], 0.16 + 1.24 + y, -0.9 + 0.86);
    let Some(before) = s.closed else {
        let options: Vec<Choice> = (0..m).map(|k| Choice::new(format!("{} {}", k + 1, PAINT[k].0), PAINT[k].1)).collect();
        if s.vote.run(&mut table, &mut kit, &options, &vec![true; n], "¡Elige tu cohete antes de que te lo quiten!", |_| rand::random_range(0..m as u8)) {
            s.closed = Some(0.0);
            sfx(&mut kit.commands, Sfx::Tick);
        }
        for (a, mut at, mut anim) in &mut actors {
            // Corre a ponerse delante del suyo.
            let i = a.0;
            let goal = s.vote.picked[i].map_or(lounge(i, n), |k| Vec3::new(xs[k as usize], 0.02, 1.35));
            walk(&mut at, &mut anim, goal, dt, if s.vote.picked[i].is_some() { Anim::Cheer } else { Anim::Think });
        }
        return;
    };
    let now = before + dt;
    s.closed = Some(now);
    let owner = |k: usize| s.vote.picked.iter().position(|p| *p == Some(k as u8));
    if now < BOARD {
        for (a, mut at, mut anim) in &mut actors {
            let k = s.vote.picked[a.0].unwrap_or(0) as usize;
            // Brinco hasta el balcón.
            let j = ((now - 0.3) / 0.5).clamp(0.0, 1.0);
            let from = Vec3::new(xs[k], 0.02, 1.35);
            at.translation = from.lerp(seat(k, 0.0), j) + Vec3::Y * 1.1 * 4.0 * j * (1.0 - j);
            at.rotation = Quat::IDENTITY;
            anim.play(if j > 0.0 && j < 1.0 { Anim::Jump } else { Anim::Wave });
        }
        let c = |v: f32| (v / (BOARD / 3.0)).floor();
        if c(now) != c(before) {
            sfx(&mut kit.commands, Sfx::Tick);
        }
        table.clock(format!("Despegue en {}…", 3 - (c(now) as i32).min(2)));
        for i in 0..n {
            table.score(i, "¡A bordo!");
            table.button(i, "¡A bordo! Agárrate fuerte…", false);
        }
        return;
    }
    let (fly, last) = (now - BOARD, before - BOARD);
    if last <= 0.0 {
        sfx(&mut kit.commands, Sfx::Rocket);
        shout(&mut kit.commands, "¡Despegue!", hex(0xff7a2c), 1.0);
        table.rig.shake = 0.12;
    }
    // Con un solo jugador se vuela hasta que se acaba el combustible del último.
    let mut order = s.fuel.clone();
    order.sort_by(f32::total_cmp);
    let end = order[m - 1].min(order[m.saturating_sub(2)] + VICTORY);
    let lead = height(fly);
    // El último no cae: se pierde entre las estrellas.
    let best = (0..m).max_by(|a, b| s.fuel[*a].total_cmp(&s.fuel[*b])).unwrap_or(0);
    for k in 0..m {
        if k != best && !s.out[k] && fly >= s.fuel[k] {
            s.out[k] = true;
            sfx(&mut kit.commands, Sfx::Puff);
            sfx(&mut kit.commands, Sfx::Whoosh);
            let at = Vec3::new(xs[k], height(s.fuel[k]) + 5.6, -0.4);
            if let Some(i) = owner(k) {
                let km = altitude(s.fuel[k]);
                pop_text(&mut kit, at, &format!("{} km", decimal(km, 0)), 32.0, accent(i), 1.8);
                table.record(i, km.floor());
                jolt(&mut kit, i);
            }
        }
    }
    if fly > 4.6 && !s.space {
        s.space = true;
        table.mood.want = Look::SPACE;
    }
    let burn: Vec<f32> = (0..m).map(|k| if k == best { f32::MAX } else { s.fuel[k] }).collect();
    // Quien se queda sin gasolina sigue un poco por inercia y luego baja en paracaídas.
    let y = |k: usize| {
        let f = burn[k];
        if fly < f { height(fly) } else { let d = fly - f; height(f) + 6.0 * (1.0 - (-2.2 * d).exp()) - 5.2 * d }
    };
    s.smoke += dt;
    let puff = s.smoke > 0.075;
    if puff {
        s.smoke = 0.0;
    }
    for (p, mut at) in &mut parts {
        match *p {
            Part::Rocket(k) => {
                let shake = if fly < burn[k] { 0.02 * (t * 47.0 + k as f32).sin() } else { 0.0 };
                at.translation = Vec3::new(xs[k] + shake, 0.16 + y(k), -0.9);
                let d = (fly - burn[k]).max(0.0);
                at.rotation = Quat::from_rotation_z(0.16 * (d * 2.6).sin() * d.min(1.0));
                if puff && fly < burn[k] {
                    burst(&mut kit, at.translation - Vec3::Y * if fly < 1.2 { -0.1 } else { 2.1 }, if fly < 1.2 { hex(0xf4efe6) } else { hex(0xffc27a) }, 3, if fly < 1.2 { 0.32 } else { 0.17 }, 1.7);
                }
            }
            Part::Flame(k) => {
                let on = fly < burn[k];
                let f = 1.0 + 0.18 * (t * 38.0 + k as f32 * 2.0).sin();
                at.scale = if on { Vec3::new(2.5, -4.6 * f, 2.5) } else { Vec3::splat(0.001) };
            }
            Part::Canopy(k) => {
                let d = ((fly - burn[k] - 0.25) / 0.35).clamp(0.0, 1.0);
                at.scale = Vec3::splat(d.max(0.001));
            }
            Part::Sky(base) => at.translation.y = base + lead,
        }
    }
    for (a, mut at, mut anim) in &mut actors {
        let k = s.vote.picked[a.0].unwrap_or(0) as usize;
        at.translation = seat(k, y(k));
        let d = (fly - burn[k]).max(0.0);
        at.rotation = Quat::from_rotation_z(0.16 * (d * 2.6).sin() * d.min(1.0));
        anim.play(if s.done && k == best { Anim::Party } else if fly < burn[k] { if fly < 1.0 { Anim::Shock } else { Anim::Cheer } } else { Anim::Sad });
    }
    let width = (m as f32 * GAP + 1.8) / 2.0 / (0.3f32.tan() * 16.0 / 9.0);
    let look = Vec3::new(0.0, 2.5 + lead, 0.0);
    // El último acelerón se ve de cerca: solo queda un cohete arriba.
    let near = (((fly - end) + 1.3) / 1.6).clamp(0.0, 1.0);
    let near = near * near * (3.0 - 2.0 * near);
    let look = look.lerp(Vec3::new(xs[best], 2.6 + lead, 0.0), near);
    table.rig.aim(look + Vec3::new(0.0, 0.6, width.max(14.0) * (1.0 - near) + 9.0 * near), look, 0.6);
    table.rig.speed = 9.0;
    table.clock(format!("{} km", decimal(altitude(fly.min(end)), 0)));
    for i in 0..n {
        let k = s.vote.picked[i].unwrap_or(0) as usize;
        let km = decimal(altitude(fly.min(s.fuel[k]).min(end)), 0);
        table.score(i, format!("{km} km"));
        table.button(i, if s.out[k] { format!("Sin combustible a {km} km") } else { "¡Sigue subiendo!".into() }, false);
    }
    if fly >= end && !s.done {
        s.done = true;
        if let Some(i) = owner(best) {
            table.record(i, altitude(s.fuel[best]).floor());
            hooray(&mut kit, seat(best, lead) + Vec3::Y * 1.5);
        }
    }
    if fly > end + 0.9 {
        let mine: Vec<f32> = (0..n).map(|i| s.fuel[s.vote.picked[i].unwrap_or(0) as usize]).collect();
        table.run.finish(outcomes(&mine));
    }
}

/// Va andando hasta un sitio y, al llegar, hace su gesto.
pub(super) fn walk(at: &mut Transform, anim: &mut AvatarAnim, goal: Vec3, dt: f32, rest: Anim) {
    let d = goal - at.translation;
    let flat = Vec3::new(d.x, 0.0, d.z);
    if flat.length() > 0.06 {
        let step = (6.5 * dt).min(flat.length());
        at.translation += flat.normalize() * step;
        at.rotation = at.rotation.slerp(Quat::from_rotation_y(flat.x.atan2(flat.z)), 1.0 - (-14.0 * dt).exp());
        anim.play(Anim::Run);
    } else {
        at.translation = Vec3::new(goal.x, at.translation.y, goal.z);
        at.rotation = at.rotation.slerp(Quat::IDENTITY, 1.0 - (-10.0 * dt).exp());
        anim.play(rest);
    }
}

/// Más combustible, más alto, mejor puesto.
fn outcomes(fuel: &[f32]) -> Vec<Outcome> {
    places(&fuel.iter().map(|f| -f).collect::<Vec<_>>())
        .into_iter()
        .zip(fuel)
        .map(|(place, f)| Outcome { place, detail: format!("{} km de altura", decimal(altitude(*f), 0)) })
        .collect()
}

pub fn miniature(kit: &mut Kit, kids: &mut Vec<Entity>) -> (Vec3, Vec3, f32, Color) {
    kids.extend(scenery(kit, 3));
    let glow = kit.mats.glow.clone();
    for (k, x) in row(3, GAP).into_iter().enumerate() {
        let y = [0.9, 2.1, 0.0][k];
        let at = xyz(x, 0.16 + y, -0.9);
        kids.push(kit.toy(rocket(k), at));
        kids.push(kit.avatar_playing(&dressed(k + 4, [3, 0, 5][k]), at * xyz(0.0, 1.24, 0.86), Anim::Cheer, k as f32));
        if y > 0.0 {
            kids.push(kit.geo(props::flame(), &glow, at * xyz(0.0, 0.2, 0.0).with_scale(Vec3::new(2.6, -4.6, 2.6))));
        }
    }
    (Vec3::new(0.0, 3.4, 12.0), Vec3::new(0.0, 3.1, 0.0), 0.6, hex(0xffc08a))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_rocket_has_a_different_tank() {
        for n in 1..=8 {
            let m = rockets(n);
            assert!(m >= n && m <= PAINT.len());
            let f = fuels(m, rand::random);
            let mut o = f.clone();
            o.sort_by(f32::total_cmp);
            assert!(o.windows(2).all(|w| w[1] - w[0] > 0.4), "{o:?}");
            assert!(o[0] >= 3.0 && o[m - 1] < 12.5, "{o:?}");
        }
    }

    #[test]
    fn the_shuffle_is_fair() {
        // El mejor cohete no está siempre en el mismo sitio.
        let mut best = [0; 4];
        for _ in 0..2000 {
            let f = fuels(4, rand::random);
            best[(0..4).max_by(|a, b| f[*a].total_cmp(&f[*b])).unwrap()] += 1;
        }
        assert!(best.iter().all(|b| (350..650).contains(b)), "{best:?}");
    }

    #[test]
    fn more_fuel_goes_higher() {
        assert!(altitude(5.0) > altitude(4.0) && height(5.0) > height(4.0) && height(0.0).abs() < 1e-4);
        let o = outcomes(&[4.0, 9.0, 6.0]);
        assert_eq!(o.iter().map(|o| o.place).collect::<Vec<_>>(), [3, 1, 2]);
    }
}
