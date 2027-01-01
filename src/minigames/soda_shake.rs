//! Agitar el refresco: diez segundos de meneo y un chorro que no se acaba nunca.

use super::decor::*;
use super::race::Tapper;
use super::shared::*;
use super::table::*;
use super::*;
use crate::avatar::{Anim, AvatarAnim};
use crate::booth::dressed;
use crate::network::Pad;
use crate::props;
use crate::textures::Tex;

const SECONDS: f32 = 10.0;
/// Suspense antes de destapar.
const HUSH: f32 = 1.1;
/// Lo que crece el chorro por segundo, en metros, y unidades de escena por metro.
const RISE: f32 = 17.0;
const M: f32 = 0.26;
const NECK: f32 = 3.05;
/// Fila de las botellas: la gente agita delante, a su lado.
const MID: f32 = 0.2;

/// Metros de chorro según las sacudidas: cada una cunde algo menos que la anterior.
fn height(shakes: u32) -> f32 {
    2.0 + 95.0 * (1.0 - (-(shakes as f32) / 85.0).exp())
}

#[derive(Resource)]
struct Plaza {
    shakes: Vec<u32>,
    bots: Vec<Tapper>,
    bottles: Vec<Entity>,
    jets: Vec<Entity>,
    foam: Vec<Entity>,
    gauges: Vec<Entity>,
    kick: Vec<f32>,
    popped: bool,
    puff: f32,
    done: Option<f32>,
}

fn gap(n: usize) -> f32 {
    if n > 5 { 1.75 } else { 2.3 }
}

pub fn plugin(app: &mut App) {
    install(app, MinigameId::SodaShake, setup, play);
}

/// Botella gigante de refresco, de 3 de alto, con su etiqueta y su chapa.
fn bottle(c: Color, cap: bool) -> Geo {
    let mut g = Geo::new();
    let shape = [(0.0, 0.0), (0.5, 0.0), (0.56, 0.1), (0.52, 0.75), (0.56, 1.3), (0.5, 1.75), (0.24, 2.35), (0.2, 2.8), (0.24, 2.84), (0.24, 2.94), (0.0, 2.94)];
    g.tex(Tex::Plain).lathe(Vec3::ZERO, &shape, 34, mix(c, hex(0x6a2a1a), 0.25));
    g.tex(Tex::Cloth).lathe(Vec3::Y * 0.72, &[(0.545, 0.0), (0.57, 0.02), (0.6, 0.56), (0.575, 0.6)], 34, CREAM);
    g.tex(Tex::Plain).prism(&star_outline(5, 0.22, 0.1), 0.05, xyz(0.0, 1.02, 0.6), c);
    for (a, y, r) in [(0.7f32, 0.35f32, 0.05f32), (-0.6, 0.5, 0.035), (0.3, 1.6, 0.045), (-0.8, 1.55, 0.03), (0.9, 1.9, 0.03)] {
        let rr = if y > 1.8 { 0.42 } else { 0.53 };
        g.ball(Vec3::new(a.sin() * rr, y, a.cos() * rr), r, lighten(c, 0.55));
    }
    if cap {
        g.tex(Tex::Metal).cylinder(Vec3::Y * 2.92, 0.28, 0.13, 0.04, GOLD);
        for k in 0..14 {
            let a = k as f32 / 14.0 * std::f32::consts::TAU;
            g.capsule(Vec3::new(a.cos() * 0.28, 2.93, a.sin() * 0.28), Vec3::new(a.cos() * 0.28, 3.02, a.sin() * 0.28), 0.03, 0.03, GOLD);
        }
    }
    g
}

fn parasol(c: Color) -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Wood).capsule(Vec3::ZERO, Vec3::Y * 2.7, 0.06, 0.05, CREAM);
    for k in 0..10 {
        let (a, b) = (k as f32 / 10.0 * std::f32::consts::TAU, (k as f32 + 1.0) / 10.0 * std::f32::consts::TAU);
        g.tex(Tex::Cloth).surface(4, 4, false, |u, v| {
            let q = a + (b - a) * u;
            let r = 1.6 * v;
            Vec3::new(q.cos() * r, 2.85 - 0.62 * v * v, q.sin() * r)
        }, |_, _| if k % 2 == 0 { c } else { Color::WHITE });
        g.surface(4, 4, false, |u, v| {
            let q = b + (a - b) * u;
            let r = 1.58 * v;
            Vec3::new(q.cos() * r, 2.82 - 0.62 * v * v, q.sin() * r)
        }, |_, _| darken(if k % 2 == 0 { c } else { Color::WHITE }, 0.18));
    }
    g.tex(Tex::Plain).ball(Vec3::Y * 2.9, 0.1, c);
    g.tex(Tex::Wood).cylinder(Vec3::Y * 0.78, 0.7, 0.07, 0.02, OAK);
    for s in [-1.0f32, 1.0] {
        g.append(&{ let mut t = Geo::new(); t.tex(Tex::Wood).cylinder(Vec3::Y * 0.42, 0.26, 0.08, 0.03, c).capsule(Vec3::ZERO, Vec3::Y * 0.42, 0.05, 0.05, CREAM); t }, xyz(s * 1.0, 0.0, 0.35));
    }
    g
}

/// Puesto de bebidas con toldo a rayas.
fn stall() -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Wood).rounded_box(Vec3::new(0.0, 0.62, 0.5), Vec3::new(2.1, 0.62, 0.4), 0.05, hex(0x35b8c0));
    g.rounded_box(Vec3::new(0.0, 1.28, 0.55), Vec3::new(2.3, 0.07, 0.55), 0.04, CREAM);
    for x in [-2.1f32, 2.1] {
        g.capsule(Vec3::new(x, 0.0, 0.8), Vec3::new(x, 3.0, 0.8), 0.07, 0.07, Color::WHITE).capsule(Vec3::new(x, 0.0, -0.9), Vec3::new(x, 3.4, -0.9), 0.07, 0.07, Color::WHITE);
    }
    g.block(Vec3::new(0.0, 1.7, -0.95), Vec3::new(2.15, 1.7, 0.05), hex(0xffe2b0));
    for k in 0..9 {
        let x = -2.2 + k as f32 * 0.55;
        let c = if k % 2 == 0 { hex(0xff5f6d) } else { Color::WHITE };
        g.tex(Tex::Cloth).block_q(Vec3::new(x, 3.18, 0.05), Quat::from_rotation_x(0.22), Vec3::new(0.275, 0.035, 1.2), c);
        g.prism(&[Vec2::new(-0.27, 0.0), Vec2::new(0.27, 0.0), Vec2::new(0.0, -0.32)], 0.03, xyz(x, 2.92, 1.2), c);
    }
    for k in 0..7 {
        g.append(&bottle(PLAYER_COLORS[k], true), put(-1.6 + k as f32 * 0.53, 1.35, 0.45, 0.0, 0.2));
        g.append(&bottle(PLAYER_COLORS[(k + 3) % 8], true), put(-1.6 + k as f32 * 0.53, 2.05, -0.75, 0.0, 0.22));
    }
    g.tex(Tex::Wood).block(Vec3::new(0.0, 2.0, -0.7), Vec3::new(2.0, 0.04, 0.22), OAK);
    g
}

/// Cubo de hielo con botellines a medio enterrar.
fn ice_bucket(seed: usize) -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Metal).lathe(Vec3::ZERO, &[(0.0, 0.0), (0.42, 0.0), (0.56, 0.62), (0.61, 0.64), (0.61, 0.7), (0.5, 0.7), (0.48, 0.5), (0.0, 0.5)], 26, hex(0xc4d4e4));
    for k in 0..9usize {
        let a = k as f32 * 2.4;
        g.tex(Tex::Ice).block_q(Vec3::new(a.cos() * 0.3 * dice(k), 0.62 + 0.1 * dice(k + 4), a.sin() * 0.3 * dice(k + 2)), Quat::from_euler(EulerRot::XYZ, a, a * 0.7, 0.3), Vec3::splat(0.11), hex(0xe0f6ff));
    }
    for k in 0..3usize {
        let a = k as f32 * 2.1 + seed as f32;
        g.append(&bottle(PLAYER_COLORS[(seed + k * 3) % 8], true), xyz(a.cos() * 0.2, 0.35, a.sin() * 0.2).with_rotation(Quat::from_rotation_z(-0.3 * a.cos()) * Quat::from_rotation_x(0.3 * a.sin())).with_scale(Vec3::splat(0.27)));
    }
    g
}

/// Avioneta con hélice pintada y su pancarta de estrellas.
fn plane() -> Geo {
    let mut g = Geo::new();
    let c = hex(0xff6a5a);
    g.tex(Tex::Plain).ellipsoid(Vec3::ZERO, Vec3::new(1.2, 0.36, 0.34), c).rounded_box(Vec3::new(0.2, 0.28, 0.0), Vec3::new(0.3, 0.05, 1.7), 0.05, CREAM);
    g.rounded_box(Vec3::new(-1.1, 0.3, 0.0), Vec3::new(0.2, 0.34, 0.04), 0.03, CREAM).rounded_box(Vec3::new(-1.1, 0.12, 0.0), Vec3::new(0.18, 0.03, 0.55), 0.03, CREAM);
    g.ball(Vec3::new(1.2, 0.0, 0.0), 0.12, GOLD).block(Vec3::new(1.26, 0.0, 0.0), Vec3::new(0.02, 0.6, 0.06), WALNUT);
    g.tex(Tex::Cloth).capsule(Vec3::new(-1.3, 0.1, 0.0), Vec3::new(-2.2, 0.0, 0.0), 0.015, 0.015, COAL);
    g.block(Vec3::new(-4.2, 0.0, 0.0), Vec3::new(2.0, 0.42, 0.02), hex(0xffd23f));
    for k in 0..5 {
        g.append(&star(0.26, hex(0xf0434c)), xyz(-5.7 + k as f32 * 0.75, 0.0, 0.04));
    }
    g
}

fn scenery(kit: &mut Kit, half: f32) -> Vec<Entity> {
    let set = kit.scenery("soda_shake", half.to_bits() as usize, || {
        let mut g = Geo::new();
        g.tex(Tex::Tiles).disc(Vec3::ZERO, 16.0, hex(0xffe9c8));
        g.tex(Tex::Sand).disc(Vec3::Y * -0.03, 70.0, hex(0xf6dda6));
        for r in [half + 2.4, half + 3.2] {
            g.tex(Tex::Tiles).lathe(Vec3::Y * 0.01, &[(r, 0.0), (r - 0.28, 0.0)], 64, hex(0x4fc3c9));
        }
        for (k, (x, z)) in [(-half - 3.2, -2.4), (half + 3.2, -2.6), (-half - 4.8, 1.4), (half + 4.8, 1.2)].into_iter().enumerate() {
            g.append(&parasol([hex(0xff6a5a), hex(0x35b8f0), hex(0xffc22e), hex(0x4fcf7a)][k]), xyz(x, 0.0, z));
        }
        g.append(&stall(), put(-3.6, 0.0, -5.8, 0.15, 1.15));
        for k in 0..5 {
            g.append(&house(3.6, 4.2 + 1.6 * dice(k), [hex(0xffb8a8), hex(0xffe0a0), hex(0xb8e4d0), hex(0xc8d4ff), hex(0xffc8e0)][k], k), xyz(-10.0 + k as f32 * 5.2, 0.0, -12.0));
        }
        // Cubos con hielo, cajas de cascos vacíos y una pizarra de precios sin precios.
        for (k, s) in [-1.0f32, 1.0].into_iter().enumerate() {
            g.append(&ice_bucket(k * 2 + 1), put(s * (half + 0.75), 0.0, 1.5, 0.0, 1.0));
            g.append(&crate_box(0.95, Some([hex(0xff7a5a), hex(0x5ac8f0)][k])), put(s * (half + 1.9), 0.0, 0.5, 0.3 * s, 1.0));
            g.append(&crate_box(0.95, None), put(s * (half + 1.7), 0.0, -0.7, -0.2 * s, 1.0));
            for j in 0..4 {
                g.append(&bottle(PLAYER_COLORS[(j + k * 4) % 8], true), xyz(s * (half + 1.7) + 0.4 * (j % 2) as f32 - 0.2, 0.06, -0.9 + 0.4 * (j / 2) as f32).with_scale(Vec3::splat(0.26)));
            }
            string_lights(&mut g, Vec3::new(s * (half + 3.2), 2.85, -2.5), Vec3::new(s * 1.2, 4.4, -4.6), 0.5);
        }
        g.tex(Tex::Wood).rounded_box(Vec3::new(1.15, 0.75, -4.4), Vec3::new(0.5, 0.72, 0.05), 0.05, WALNUT);
        g.tex(Tex::Plain).rounded_box(Vec3::new(1.15, 0.82, -4.33), Vec3::new(0.4, 0.56, 0.03), 0.02, hex(0x3a4a52));
        g.append(&bottle(hex(0xffc22e), true), xyz(1.15, 0.45, -4.3).with_scale(Vec3::new(0.24, 0.24, 0.05)));
        // Fuente a la derecha.
        g.tex(Tex::Masonry).lathe(Vec3::new(4.4, 0.0, -5.6), &[(1.9, 0.0), (1.9, 0.6), (1.65, 0.6), (1.65, 0.3), (0.0, 0.3)], 34, hex(0xfff0dc));
        g.tex(Tex::Plain).disc(Vec3::new(4.4, 0.46, -5.6), 1.66, hex(0x6fd3f2));
        g.tex(Tex::Masonry).lathe(Vec3::new(4.4, 0.3, -5.6), &[(0.3, 0.0), (0.2, 1.1), (0.75, 1.35), (0.7, 1.45), (0.0, 1.3)], 26, hex(0xfff0dc));
        for k in 0..12usize {
            let s = if k % 2 == 0 { -1.0f32 } else { 1.0 };
            g.append(&props::palm(s * 0.6), put(s * (half + 6.0 + 7.0 * dice(k)), 0.0, 1.0 - 14.0 * dice(k + 9), 0.0, 1.3 + 0.5 * dice(k)));
            g.append(&props::flowers(PLAYER_COLORS[k % 8], k as f32), put(s * (half + 2.6 + 3.0 * dice(k + 20)), 0.0, 2.6 - 7.0 * dice(k + 30), 0.0, 1.2));
        }
        for s in [-1.0f32, 1.0] {
            bunting(&mut g, Vec3::new(s * (half + 3.4), 4.6, -3.4), Vec3::new(0.0, 5.4, -4.4), 0.7);
        }
        g
    });
    let mut kids = vec![set];
    // El surtidor de la fuente, gaviotas y, cielo arriba, tráfico aéreo hasta la luna.
    let e = kit.toy(fountain_jet(0.9, 0.95), xyz(4.4, 1.6, -5.6));
    kit.commands.entity(e).insert((Flicker(Vec3::ONE, 0.0), NotShadowCaster));
    kids.push(e);
    for k in 0..4usize {
        let e = kit.toy(gull(), xyz(-12.0 + 7.0 * k as f32, 6.4 + 1.8 * dice(k), -7.0));
        kit.commands.entity(e).insert(Cross { velocity: Vec3::X * (1.5 + dice(k)), limit: 17.0 });
        kids.push(e);
    }
    for (g, at, v, s) in [(blimp(hex(0x5a8cf0)), Vec3::new(7.0, 12.5, -9.0), -0.7, 1.5f32), (plane(), Vec3::new(-10.0, 17.5, -8.0), 2.4, 1.2), (blimp(hex(0xffb02e)), Vec3::new(-6.0, 22.5, -11.0), 0.5, 1.7)] {
        let e = kit.toy(g, Transform::from_translation(at).with_scale(Vec3::splat(s)));
        kit.commands.entity(e).insert((Cross { velocity: Vec3::X * v, limit: 24.0 }, NotShadowCaster));
        kids.push(e);
    }
    let e = kit.toy(moon(hex(0xfff3c0)), put(5.0, 31.0, -12.0, 0.0, 2.2));
    kit.commands.entity(e).insert(NotShadowCaster);
    kids.push(e);
    kids.extend(flurry(kit, 46, hex(0xf2fcff), Vec3::new(half + 5.0, 6.0, 4.0), -0.55, 0.055));
    // Nubes para notar la subida.
    for k in 0..26usize {
        let e = kit.toy(props::cloud(k), xyz((dice(k) - 0.5) * 40.0, 10.0 + k as f32 * 0.95, -8.0 - 10.0 * dice(k + 7)).with_scale(Vec3::splat(1.0 + 1.3 * dice(k + 3))));
        kit.commands.entity(e).insert((Cross { velocity: Vec3::X * (0.3 + 0.4 * dice(k)), limit: 24.0 }, NotShadowCaster));
        kids.push(e);
    }
    kids.push(crate::sky::dome(kit, hex(0xdff4ff), hex(0x35a0f0)));
    kids
}

/// Chorro de un metro de alto que se estira, y la espuma de la punta.
fn jet(c: Color) -> [Geo; 2] {
    let mut j = Geo::new();
    j.tex(Tex::Snow).surface(18, 20, true, |u, v| {
        let a = -u * std::f32::consts::TAU;
        let r = 0.2 + 0.1 * v + 0.03 * (a * 4.0 + v * 26.0).sin();
        Vec3::new(a.cos() * r, v, a.sin() * r)
    }, |p, _| mix(lighten(c, 0.35), Color::WHITE, 0.4 + 0.6 * p.y));
    let mut f = Geo::new();
    for k in 0..11usize {
        let a = k as f32 * 2.4;
        let r = 0.42 * dice(k).sqrt();
        f.tex(Tex::Snow).ball(Vec3::new(a.cos() * r, 0.3 * dice(k + 5), a.sin() * r), 0.2 + 0.14 * dice(k + 9), if k % 4 == 0 { lighten(c, 0.55) } else { Color::WHITE });
    }
    [j, f]
}

fn setup(mut kit: Kit, session: Res<Session>, lobby: Res<Lobby>, mut rig: ResMut<CameraRig>) {
    let root = scene_root(&mut kit);
    let n = session.len();
    let g = gap(n);
    let half = n as f32 * g / 2.0;
    let mut kids = scenery(&mut kit, half);
    let mut plaza = Plaza {
        shakes: vec![0; n],
        bots: (0..n).map(|_| Tapper::new(gauss(by_level(lobby.difficulty, [5.0, 6.6, 8.6]), 0.5))).collect(),
        bottles: vec![], jets: vec![], foam: vec![], gauges: vec![], kick: vec![0.0; n], popped: false, puff: 0.0, done: None,
    };
    for (i, x) in row(n, g).into_iter().enumerate() {
        let e = player(&mut kit, &session, i, put(x - 0.38 * g, 0.0, 0.95, 0.75, 0.92), Anim::HoldHands);
        name_over(&mut kit, e, i, &session, 2.25);
        let b = kit.toy(bottle(PLAYER_COLORS[i], true), xyz(x + 0.12, 0.0, MID));
        let [j, f] = jet(PLAYER_COLORS[i]);
        let j = kit.toy(j, Transform::from_scale(HIDDEN));
        let f = kit.toy(f, Transform::from_scale(HIDDEN));
        // Indicador de presión: un tubo que se llena.
        let mut tube = Geo::new();
        tube.tex(Tex::Metal).rounded_box(Vec3::new(0.0, 1.0, 0.0), Vec3::new(0.15, 1.06, 0.06), 0.06, hex(0x5a4a6a)).tex(Tex::Plain).rounded_box(Vec3::new(0.0, 1.0, 0.03), Vec3::new(0.1, 1.0, 0.05), 0.04, hex(0xfff6e8));
        let t = kit.toy(tube, xyz(x + 0.12 + g * 0.31, 0.0, 0.55));
        let mut fill = Geo::new();
        fill.tex(Tex::Lamp).block(Vec3::new(0.0, 0.5, 0.0), Vec3::new(0.08, 0.5, 0.03), PLAYER_COLORS[i]);
        let q = kit.toy(fill, xyz(0.0, 0.02, 0.07).with_scale(Vec3::new(1.0, 0.001, 1.0)));
        kit.adopt(t, &[q]);
        kids.extend([e, b, j, f, t]);
        plaza.bottles.push(b);
        plaza.jets.push(j);
        plaza.foam.push(f);
        plaza.gauges.push(q);
    }
    kit.adopt(root, &kids);
    front_camera(&mut rig, 2.0 * half + 2.6, 9.4, Vec3::new(0.0, 1.9, 0.0), 1.1);
    let (eye, look) = (rig.eye, rig.look);
    // Del puesto de bebidas a la fila de botellas.
    opening(&mut kit, &rig, vec![(Vec3::new(-half - 1.0, 1.4, 4.4), Vec3::new(-2.6, 2.0, -5.0), 0.74), (Vec3::new(half * 0.7, 2.4, eye.z * 0.72), look, 0.66)], 0.0);
    kit.commands.insert_resource(plaza);
}

fn play(mut kit: Kit, mut table: Table, mut s: ResMut<Plaza>, mut actors: Query<(&Actor, &mut Transform, &mut AvatarAnim)>, mut tf: Query<&mut Transform, Without<Actor>>) {
    let s = &mut *s;
    let (n, t, dt) = (table.n(), table.t(), table.dt());
    let xs: Vec<f32> = row(n, gap(n)).into_iter().map(|x| x + 0.12).collect();
    let live = t < SECONDS;
    let mut hits = table.pressed();
    hits.extend((0..n).filter(|i| table.bot(*i) && live && s.bots[*i].tap(t)));
    for i in hits {
        if live {
            s.shakes[i] += 1;
            s.kick[i] = 1.0;
            if s.shakes[i].is_multiple_of(6) {
                sfx(&mut kit.commands, Sfx::Pop);
                burst(&mut kit, Vec3::new(xs[i], NECK, MID), Color::WHITE, 4, 0.07, 1.6);
            }
        }
    }
    let after = t - SECONDS - HUSH;
    let tall: Vec<f32> = s.shakes.iter().map(|k| height(*k)).collect();
    if after > 0.0 && !s.popped {
        s.popped = true;
        table.rig.shake = 0.35;
        sfx(&mut kit.commands, Sfx::Burst);
        sfx(&mut kit.commands, Sfx::Rocket);
        for i in 0..n {
            let mut cap = Geo::new();
            cap.tex(Tex::Metal).cylinder(Vec3::ZERO, 0.28, 0.12, 0.04, GOLD);
            let from = Vec3::new(xs[i], NECK, MID);
            let e = kit.toy(cap, Transform::from_translation(from));
            kit.commands.entity(e).insert(Debris { velocity: Vec3::new(rand::random_range(-3.0..3.0), 11.0, 4.0), spin: Vec3::new(9.0, 3.0, 5.0), floor: Some(0.1) });
            loose(&mut kit, e);
            splash(&mut kit, from);
            jolt(&mut kit, i);
        }
    }
    s.puff -= dt;
    let puff = s.popped && s.puff <= 0.0 && s.done.is_none();
    if puff {
        s.puff = 0.12;
    }
    let mut top = 0.0f32;
    for i in 0..n {
        s.kick[i] = (s.kick[i] - 7.0 * dt).max(0.0);
        let wild = if live { s.kick[i] } else if after < 0.0 { 0.35 } else { 0.1 };
        if let Ok(mut b) = tf.get_mut(s.bottles[i]) {
            b.translation.y = 0.34 * wild * (t * 46.0 + i as f32).sin().abs();
            b.rotation = Quat::from_rotation_z(0.2 * wild * (t * 38.0 + i as f32).sin());
        }
        if let Ok(mut q) = tf.get_mut(s.gauges[i]) {
            let full = (s.shakes[i] as f32 / 100.0).min(1.0);
            q.scale.y += (1.96 * full.max(0.002) - q.scale.y) * (1.0 - (-12.0 * dt).exp());
        }
        if after > 0.0 {
            // Todos suben igual de deprisa: el que menos agitó se queda antes.
            let m = (after * RISE).min(tall[i]);
            let held = after * RISE - tall[i];
            let y = m * M * if held > 0.0 { 1.0 + 0.015 * (t * 7.0).sin() } else { 1.0 };
            top = top.max(y);
            if let Ok(mut j) = tf.get_mut(s.jets[i]) {
                *j = xyz(xs[i], NECK - 0.15, MID).with_scale(Vec3::new(1.0, y.max(0.01), 1.0)).with_rotation(Quat::from_rotation_y(t * 6.0));
            }
            if let Ok(mut f) = tf.get_mut(s.foam[i]) {
                *f = xyz(xs[i], NECK - 0.15 + y, MID).with_scale(Vec3::splat(1.0 + 0.12 * (t * 9.0 + i as f32).sin())).with_rotation(Quat::from_rotation_y(-t * 3.0));
            }
            if puff && (i + (t * 9.0) as usize).is_multiple_of(2) {
                burst(&mut kit, Vec3::new(xs[i], NECK + y, MID), Color::WHITE, 3, 0.13, 2.0);
            }
        }
    }
    let half = n as f32 * gap(n) / 2.0;
    if after > 0.0 {
        // La cámara persigue a la espuma más alta hacia el cielo.
        let view = (2.0 * half + 3.0).max(9.0);
        let dist = (view / 2.0 / (0.3f32.tan() * 16.0 / 9.0)).max(9.6);
        table.rig.speed = 5.0;
        table.rig.aim(Vec3::new(0.0, 3.4 + top, dist + 2.5), Vec3::new(0.0, 2.0 + top, 0.0), 0.62);
    }
    let best = tall.iter().copied().fold(0.0, f32::max);
    if s.done.is_none() && after * RISE > best + 4.0 {
        s.done = Some(t);
        for i in (0..n).filter(|i| tall[*i] == best) {
            hooray(&mut kit, Vec3::new(xs[i], NECK + best * M, 0.6));
        }
    }
    for (a, _, mut anim) in &mut actors {
        anim.play(if live { Anim::Pump } else if after < 0.0 { Anim::Shock } else if s.done.is_some() && tall[a.0] == best { Anim::Party } else { Anim::LookUp });
    }
    table.clock(if live { format!("{}", (SECONDS - t).ceil()) } else if after < 0.0 { "¡A destapar!".into() } else { format!("{} m", decimal((after * RISE).min(best), 1)) });
    for i in 0..n {
        let m = if after > 0.0 { Some((after * RISE).min(tall[i])) } else { None };
        table.score(i, m.map_or_else(|| format!("{} meneos", s.shakes[i]), |m| format!("{} m", decimal(m, 1))));
        table.pad(i, if live { "¡Agita, agita, agita!" } else { "¡Mira la tele!" }, live, Pad::Shake { rhythm: None });
    }
    if s.done.is_some_and(|d| t > d + 2.2) {
        let m: Vec<f32> = tall.iter().map(|m| (m * 10.0).round() / 10.0).collect();
        (0..n).for_each(|i| table.record(i, m[i]));
        let place = places(&m.iter().map(|m| -m).collect::<Vec<_>>());
        table.run.finish((0..n).map(|i| Outcome { place: place[i], detail: format!("{} m", decimal(m[i], 1)) }).collect());
    }
}

pub fn miniature(kit: &mut Kit, kids: &mut Vec<Entity>) -> (Vec3, Vec3, f32, Color) {
    kids.extend(scenery(kit, 3.4));
    for (i, x) in row(3, 2.3).into_iter().enumerate() {
        kids.push(kit.toy(bottle(PLAYER_COLORS[i], false), put(x, 0.05, 0.6, 0.0, 0.92).with_rotation(Quat::from_rotation_z([0.1, 0.0, -0.1][i]))));
        kids.push(kit.avatar_playing(&dressed(i, [0, 5, 6][i]), put(x - 0.95, 0.0, 1.0, 0.35, 1.0), [Anim::Cheer, Anim::Party, Anim::LookUp][i], i as f32));
        let [j, f] = jet(PLAYER_COLORS[i]);
        let h = [1.6, 2.6, 1.1][i];
        kids.push(kit.toy(j, xyz(x, 2.6, 0.6).with_scale(Vec3::new(1.0, h, 1.0))));
        kids.push(kit.toy(f, xyz(x, 2.6 + h, 0.6)));
    }
    (Vec3::new(0.6, 3.4, 10.0), Vec3::new(0.0, 2.7, 0.0), 0.62, hex(0x6ac4f5))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn more_shakes_mean_a_taller_jet() {
        assert!((1..300).all(|k| height(k) > height(k - 1)));
        assert!(height(70) > 45.0 && height(100) < 80.0 && height(10_000) < 98.0);
        // El más alto que se puede ver no alarga demasiado la partida.
        const { assert!(SECONDS + HUSH + 98.0 / RISE < 20.0) };
    }
}
