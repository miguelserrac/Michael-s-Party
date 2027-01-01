//! ¡A toda mecha!: 60 bombazos de aire y el globo gigante revienta.

use super::decor::*;
use super::race::{Race, Tapper};
use super::shared::flurry;
use super::table::*;
use super::*;
use crate::avatar::{Anim, AvatarAnim};
use crate::booth::dressed;
use crate::network::Pad;
use crate::props;
use crate::textures::Tex;

const FULL: u32 = 60;
const GAP: f32 = 2.3;
/// Boquilla del globo respecto a su jugador.
const NOZZLE: Vec3 = Vec3::new(0.0, 2.25, -1.25);

/// Tamaño del globo según lo lleno que está.
fn swell(k: f32) -> f32 {
    0.3 + 0.74 * k.clamp(0.0, 1.0).powf(0.75)
}

#[derive(Resource)]
struct Pumps {
    race: Race,
    bots: Vec<Tapper>,
    last: Vec<f32>,
    size: Vec<f32>,
    sound: f32,
}

#[derive(Component, Clone, Copy)]
enum Part {
    Balloon(usize),
    Handle(usize),
}

pub fn plugin(app: &mut App) {
    install(app, MinigameId::ButtonMash, setup, play);
}

/// Estadio en fiestas: gradas llenas, pista de carriles, banderines, focos y marcador.
/// Muñeco de aire de los que bailan en las ferias; se balancea desde la base.
fn airman(c: Color, trim: Color) -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Metal).cylinder(Vec3::ZERO, 0.5, 0.4, 0.08, hex(0x59616f));
    let spine: Vec<Vec3> = (0..=12).map(|k| { let v = k as f32 / 12.0; Vec3::new(0.24 * (v * 5.0).sin(), 0.35 + 4.3 * v, 0.0) }).collect();
    let tip = spine[12];
    g.tex(Tex::Cloth).tube_tapered(&spine, |v| 0.42 - 0.1 * v, c);
    for k in 0..4 {
        g.torus(spine[2 + k * 2], 0.4 - 0.02 * k as f32, 0.05, trim);
    }
    g.ellipsoid(tip, Vec3::new(0.38, 0.45, 0.36), c);
    for s in [-1.0f32, 1.0] {
        let sh = spine[8];
        g.tube_tapered(&[sh, sh + Vec3::new(s * 0.7, 0.35, 0.0), sh + Vec3::new(s * 1.1, 0.95, 0.05), sh + Vec3::new(s * 1.0, 1.5, 0.1)], |v| 0.17 - 0.06 * v, c);
        for j in 0..3 {
            g.capsule(sh + Vec3::new(s * 1.0, 1.5, 0.1), sh + Vec3::new(s * 1.0 + 0.16 * (j as f32 - 1.0), 1.85, 0.1), 0.045, 0.02, trim);
        }
        g.tex(Tex::Plain).ellipsoid_res(tip + Vec3::new(s * 0.14, 0.08, 0.31), Vec3::new(0.09, 0.12, 0.05), Color::WHITE, 14, 9).ball(tip + Vec3::new(s * 0.13, 0.07, 0.36), 0.045, COAL).tex(Tex::Cloth);
    }
    for k in 0..7 {
        let a = k as f32 * 0.9;
        g.capsule(tip + Vec3::Y * 0.36, tip + Vec3::new(a.cos() * 0.34, 0.9, a.sin() * 0.2), 0.05, 0.02, trim);
    }
    let grin: Vec<Vec3> = (0..=8).map(|k| { let v = k as f32 / 4.0 - 1.0; tip + Vec3::new(v * 0.19, -0.2 + 0.09 * v * v, 0.345 - 0.05 * v * v) }).collect();
    g.tex(Tex::Plain).tube(&grin, 0.032, hex(0x6a2438));
    g
}

/// Cañón de confeti sobre sus ruedas, apuntando hacia arriba y hacia +X.
fn cannon(c: Color) -> Geo {
    let mut g = Geo::new();
    let d = Vec3::new(0.62, 0.78, -0.1);
    g.tex(Tex::Metal).capsule(Vec3::Y * 0.42, Vec3::Y * 0.42 + d * 0.9, 0.24, 0.27, c);
    for k in 0..3 {
        g.ball(Vec3::Y * 0.42 + d * (0.15 + 0.35 * k as f32) + Vec3::Z * 0.2, 0.09, hex(0xffd54a));
    }
    g.torus_oriented(Vec3::Y * 0.42 + d * 1.05, Quat::from_rotation_arc(Vec3::Y, d.normalize()), 0.26, 0.06, hex(0xffd54a));
    for z in [-0.34f32, 0.34] {
        g.append(&wheel(), xyz(0.0, 0.36, z).with_scale(Vec3::splat(1.0)));
    }
    for k in 0..9usize {
        let a = Vec2::from_angle(k as f32 * 2.4) * 0.16;
        g.tex(Tex::Cloth).ball(Vec3::Y * 0.42 + d * 1.12 + Vec3::new(a.x, 0.06, a.y), 0.07, PLAYER_COLORS[k % 8]);
    }
    g
}

fn scenery(kit: &mut Kit) -> Vec<Entity> {
    let set = kit.scenery("button_mash", 0, || {
        let mut g = Geo::new();
        ground(&mut g, Tex::Grass, -0.02, 70.0, hex(0xc4e08e));
        // Pista: un carril de color por jugador posible, separados por cal.
        for (i, x) in row(8, GAP).into_iter().enumerate() {
            g.tex(Tex::Sand).block(Vec3::new(x, 0.0, 1.0), Vec3::new(GAP / 2.0, 0.03, 5.6), mix(PLAYER_COLORS[i], hex(0xffb48c), 0.42));
            g.tex(Tex::Concrete).block(Vec3::new(x + GAP / 2.0, 0.012, 1.0), Vec3::new(0.045, 0.03, 5.6), Color::WHITE);
        }
        g.tex(Tex::Concrete).block(Vec3::new(-GAP * 4.0, 0.012, 1.0), Vec3::new(0.045, 0.03, 5.6), Color::WHITE);
        // Gradas del fondo y de los lados, con faldón a rayas.
        g.append(&stand(28.0, 7, 11), xyz(0.0, 1.3, -8.4));
        g.tex(Tex::Stripes).block(Vec3::new(0.0, 0.85, -7.8), Vec3::new(14.3, 0.85, 0.08), Color::WHITE);
        for s in [-1.0f32, 1.0] {
            g.append(&stand(12.0, 6, 700), put(s * 17.4, 1.3, -3.2, -s * 0.95, 1.0));
            g.tex(Tex::Stripes).block_q(Vec3::new(s * 16.9, 0.85, -2.9), Quat::from_rotation_y(-s * 0.95), Vec3::new(6.2, 0.85, 0.08), Color::WHITE);
            // Torres de focos.
            let x = s * 13.4;
            g.tex(Tex::Metal);
            for (dx, dz) in [(-0.35, -0.35), (0.35, -0.35), (0.35, 0.35), (-0.35, 0.35)] {
                g.capsule(Vec3::new(x + dx, 0.0, -7.2 + dz), Vec3::new(x + dx * 0.5, 11.0, -7.2 + dz * 0.5), 0.07, 0.05, hex(0xd6dce6));
            }
            for k in 0..9 {
                let y = 0.8 + k as f32 * 1.15;
                let f = if k % 2 == 0 { 0.33 } else { -0.33 };
                g.capsule(Vec3::new(x - f, y, -6.87), Vec3::new(x + f, y + 1.1, -6.9), 0.03, 0.03, hex(0xd6dce6));
            }
            g.block(Vec3::new(x, 11.6, -7.0), Vec3::new(1.5, 0.85, 0.12), hex(0x4a5468));
            for k in 0..8 {
                let p = Vec3::new(x + (k % 4) as f32 * 0.72 - 1.08, 11.25 + (k / 4) as f32 * 0.72, -6.86);
                g.tex(Tex::Lamp).ellipsoid_res(p, Vec3::new(0.27, 0.27, 0.08), hex(0xfff4c8), 16, 9);
            }
            for k in 0..4 {
                let at = Vec3::new(s * (10.6 + k as f32 * 0.9), 0.0, 1.5 + k as f32 * 1.1);
                g.tex(Tex::Stripes).cylinder(at, 0.05, 3.6, 0.01, Color::WHITE);
                g.tex(Tex::Cloth).surface(10, 4, false, |u, v| at + Vec3::new(-s * u * 1.2, 2.7 + v * 0.8, 0.12 * (u * 6.0 + k as f32).sin()), |_, _| PLAYER_COLORS[(k * 2 + 1) % 8]);
                g.surface(10, 4, false, |u, v| at + Vec3::new(-s * (1.0 - u) * 1.2, 2.7 + v * 0.8, 0.12 * ((1.0 - u) * 6.0 + k as f32).sin()), |_, _| PLAYER_COLORS[(k * 2 + 1) % 8]);
            }
            bunting(&mut g, Vec3::new(0.0, 8.9, -7.4), Vec3::new(x, 10.2, -6.6), 1.4);
        }
        // Marcador gigante con un reloj.
        g.tex(Tex::Wood).rounded_box(Vec3::new(0.0, 9.6, -15.6), Vec3::new(4.4, 1.9, 0.25), 0.15, hex(0x7a3fb0));
        g.tex(Tex::Plain).block(Vec3::new(0.0, 9.6, -15.3), Vec3::new(4.0, 1.5, 0.06), hex(0x2c1f4a));
        g.append(&star(1.1, hex(0xffd23a)), xyz(0.0, 9.6, -15.1));
        for s in [-1.0f32, 1.0] {
            for k in 0..3 {
                g.append(&star(0.45, lighten(PLAYER_COLORS[k + 1], 0.2)), xyz(s * (1.7 + k as f32 * 0.85), 9.6 + 0.35 * (k as f32 * 2.0).sin(), -15.1));
            }
            g.tex(Tex::Metal).cylinder(Vec3::new(s * 3.4, 0.0, -15.9), 0.18, 8.2, 0.02, hex(0xd6dce6));
        }
        // Guirnaldas de luces a lo largo de la valla de publicidad.
        for k in 0..56usize {
            g.tex(Tex::Lamp).ball(Vec3::new(-13.9 + 0.505 * k as f32, 1.76, -7.68), 0.085, [hex(0xffe58a), hex(0xff8fb0), hex(0x8fe0ff)][k % 3]);
        }
        g
    });
    let mut kids = vec![set];
    // Forofos con pompones que botan, delante de la grada.
    for k in 0..12usize {
        let x = -12.1 + 2.2 * k as f32;
        let c = PLAYER_COLORS[(k * 3 + 2) % 8];
        let mut f = Geo::new();
        f.tex(Tex::Cloth).ellipsoid(Vec3::Y * 0.5, Vec3::new(0.27, 0.42, 0.22), c);
        f.tex(Tex::Skin).ellipsoid(Vec3::Y * 1.1, Vec3::new(0.21, 0.24, 0.2), hex(crate::avatar::spec::SKINS[k % 6]));
        f.tex(Tex::Hair).ellipsoid(Vec3::new(0.0, 1.2, -0.05), Vec3::new(0.23, 0.2, 0.2), [hex(0x4a3024), hex(0xd8883a), hex(0x2c2830)][k % 3]);
        for s in [-1.0f32, 1.0] {
            f.tex(Tex::Skin).capsule(Vec3::new(s * 0.22, 0.75, 0.0), Vec3::new(s * 0.42, 1.35, 0.08), 0.065, 0.05, hex(crate::avatar::spec::SKINS[k % 6]));
            f.tex(Tex::Hair).sphere(Vec3::new(s * 0.45, 1.48, 0.1), 0.19, if s < 0.0 { c } else { Color::WHITE });
            f.tex(Tex::Plain).ball(Vec3::new(s * 0.075, 1.12, 0.185), 0.03, COAL);
        }
        let base = Vec3::new(x, 0.12, -6.6 + 0.3 * (k % 2) as f32);
        let e = kit.toy(f, Transform::from_translation(base));
        kit.commands.entity(e).insert(Bob { base: base + Vec3::Y * 0.16, amp: 0.16, speed: 7.0 + 1.6 * dice(k), phase: k as f32 * 0.9 });
        kids.push(e);
    }
    kids.extend(flurry(kit, 26, hex(0xffd54a), Vec3::new(10.0, 8.0, 5.0), 0.7, 0.04));
    kids.extend(flurry(kit, 26, hex(0xff7fb0), Vec3::new(10.0, 8.0, 4.0), 0.9, 0.036));
    kids.extend(flurry(kit, 26, hex(0x7fd8ff), Vec3::new(9.0, 8.0, 5.0), 0.8, 0.038));
    kids.extend(crate::sky::spawn(kit, hex(0xeaf7ff), hex(0x3f9ff0)));
    // Dirigible de fiesta.
    let mut z = Geo::new();
    z.tex(Tex::Cloth).ellipsoid(Vec3::ZERO, Vec3::new(3.0, 1.15, 1.15), hex(0xffd54a));
    z.tex(Tex::Stripes).ellipsoid(Vec3::ZERO, Vec3::new(1.2, 1.2, 1.2), Color::WHITE);
    for q in 0..4 {
        z.tex(Tex::Cloth).block_q(Vec3::new(-2.7, 0.0, 0.0) + Quat::from_rotation_x(q as f32 * 1.571) * Vec3::Y * 0.7, Quat::from_rotation_x(q as f32 * 1.571), Vec3::new(0.45, 0.45, 0.05), hex(0xff5a6a));
    }
    z.tex(Tex::Wood).rounded_box(Vec3::NEG_Y * 1.35, Vec3::new(0.7, 0.22, 0.3), 0.1, WALNUT);
    let e = kit.toy(z, xyz(-9.0, 13.5, -20.0));
    kit.commands.entity(e).insert(Cross { velocity: Vec3::X * 0.7, limit: 26.0 });
    kids.push(e);
    kids
}

/// Bomba de pie sin el mango, con su manguera hasta la boquilla del globo.
fn pump(c: Color) -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Metal).block(Vec3::new(0.0, 0.08, 0.62), Vec3::new(0.36, 0.05, 0.2), hex(0x59616f));
    g.tex(Tex::Plain).cylinder(Vec3::new(0.0, 0.1, 0.62), 0.14, 0.55, 0.03, c);
    g.tex(Tex::Metal).torus(Vec3::new(0.0, 0.64, 0.62), 0.13, 0.03, hex(0xd6dce6));
    let hose: Vec<Vec3> = (0..=24)
        .map(|k| {
            let v = k as f32 / 24.0;
            let from = Vec3::new(0.12, 0.18, 0.62);
            let out = Vec3::new(1.35 * (v * std::f32::consts::PI).sin().max(0.0).powf(0.8), 0.0, 0.0);
            let y = if v < 0.5 { 0.05 } else { (v - 0.5) * 2.0 * (NOZZLE.y - 0.05) };
            Vec3::new(from.x * (1.0 - v), y.max(0.18 * (1.0 - v * 6.0)), from.z + (NOZZLE.z - from.z) * v) + out * 0.72
        })
        .collect();
    g.tex(Tex::Bark).tube(&hose, 0.055, darken(c, 0.25));
    g.tex(Tex::Metal).capsule(Vec3::new(0.0, 0.0, NOZZLE.z), NOZZLE - Vec3::Y * 0.08, 0.05, 0.05, hex(0xd6dce6));
    g.cylinder(Vec3::new(0.0, 0.0, NOZZLE.z), 0.4, 0.08, 0.03, hex(0x59616f));
    g.torus(NOZZLE - Vec3::Y * 0.06, 0.1, 0.035, hex(0xffd23a));
    g
}

fn handle() -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Metal).capsule(Vec3::NEG_Y * 0.5, Vec3::ZERO, 0.03, 0.03, hex(0xd6dce6));
    g.tex(Tex::Wood).capsule(Vec3::X * -0.26, Vec3::X * 0.26, 0.045, 0.045, WALNUT);
    g
}

fn setup(mut kit: Kit, session: Res<Session>, lobby: Res<Lobby>, mut rig: ResMut<CameraRig>) {
    let root = scene_root(&mut kit);
    let n = session.len();
    let mut kids = scenery(&mut kit);
    for (i, x) in row(n, GAP).into_iter().enumerate() {
        kids.push(player(&mut kit, &session, i, xyz(x, 0.03, 0.12), Anim::Idle));
        kids.push(kit.toy(pump(PLAYER_COLORS[i]), xyz(x, 0.03, 0.0)));
        let h = kit.toy(handle(), xyz(x, 1.1, 0.62));
        let b = kit.toy(balloon(PLAYER_COLORS[i]), Transform::from_translation(NOZZLE + Vec3::X * x).with_scale(Vec3::splat(swell(0.0))));
        kit.commands.entity(h).insert(Part::Handle(i));
        kit.commands.entity(b).insert(Part::Balloon(i));
        kids.extend([h, b]);
    }
    kit.adopt(root, &kids);
    front_camera(&mut rig, n as f32 * GAP + 1.2, 11.5, Vec3::new(0.0, 2.35, 0.0), 1.3);
    // Muñecos de aire a los lados y cañones de confeti en las esquinas del encuadre.
    let (side, near) = ((rig.eye.z + 3.6) * 0.55 - 1.3, (rig.eye.z - 3.0) * 0.55 - 0.2);
    let mut decor = vec![];
    for (k, s) in [-1.0f32, 1.0].into_iter().enumerate() {
        let e = kit.toy(airman([hex(0xff7a3a), hex(0x3fc0b0)][k], [hex(0xffe08a), hex(0xfff0f4)][k]), xyz(s * side, 0.0, -3.6));
        kit.commands.entity(e).insert(Sway { base: Quat::IDENTITY, axis: Vec3::new(0.25, 0.0, 1.0).normalize(), amp: 0.2, speed: 3.1 + 0.5 * s, phase: s });
        decor.push(e);
        decor.push(kit.toy(cannon([hex(0xe8402f), hex(0x4f7fe8)][k]), put(s * near, 0.03, 3.0, if s > 0.0 { std::f32::consts::PI } else { 0.0 }, 0.85)));
    }
    kit.adopt(root, &decor);
    // De la grada a la pista.
    opening(&mut kit, &rig, vec![
        (Vec3::new(-7.0, 1.5, -2.4), Vec3::new(3.0, 3.4, -9.0), 0.85),
        (Vec3::new(-5.0, 2.4, 6.6), Vec3::new(0.0, 2.2, 0.0), 0.72),
    ], 0.012);
    let rate = by_level(lobby.difficulty, [4.8, 6.1, 7.6]);
    kit.commands.insert_resource(Pumps { race: Race::new(n, FULL, 30.0), bots: (0..n).map(|_| Tapper::new(rate)).collect(), last: vec![-9.0; n], size: vec![swell(0.0); n], sound: 0.0 });
}

fn play(mut kit: Kit, mut table: Table, mut s: ResMut<Pumps>, mut parts: Query<(&Part, &mut Transform)>, mut actors: Query<(&Actor, &mut AvatarAnim)>) {
    let s = &mut *s;
    let (n, t, dt) = (table.n(), table.t(), table.dt());
    s.race.t = t;
    let xs = row(n, GAP);
    let mut taps = table.pressed();
    taps.extend((0..n).filter(|i| table.bot(*i) && s.bots[*i].tap(t)));
    for i in taps {
        if !s.race.active(i) {
            continue;
        }
        s.last[i] = t;
        // Un tirón por bombazo: el globo se hincha de golpe y luego se asienta.
        s.size[i] += 0.035;
        if t - s.sound > 0.05 {
            s.sound = t;
            sfx(&mut kit.commands, Sfx::Puff);
        }
        if s.race.hit(i) {
            table.record(i, t);
            let at = NOZZLE + Vec3::new(xs[i], 1.2, 0.0);
            sfx(&mut kit.commands, Sfx::Burst);
            burst(&mut kit, at, PLAYER_COLORS[i], 30, 0.17, 5.5);
            hooray(&mut kit, at);
            hooray(&mut kit, at + Vec3::Y * 0.8);
            pop_text(&mut kit, at + Vec3::Y * 0.4, "¡PUM!", 60.0, accent(i), 1.4);
            table.rig.shake = 0.16;
            jolt(&mut kit, i);
        }
    }
    for (p, mut at) in &mut parts {
        match *p {
            Part::Balloon(i) => {
                let k = s.race.steps[i] as f32 / FULL as f32;
                s.size[i] += (swell(k) - s.size[i]) * (1.0 - (-14.0 * dt).exp());
                if !s.race.active(i) {
                    at.scale = Vec3::splat(0.001);
                    continue;
                }
                // Cuanto más lleno, más tiembla.
                let fear = ((k - 0.55) / 0.45).max(0.0);
                let shiver = fear * 0.035 * (t * 46.0 + i as f32).sin();
                at.scale = Vec3::new(s.size[i] + shiver, s.size[i] * (1.0 + 0.1 * (1.0 - k)) - shiver, s.size[i] + shiver);
                at.rotation = Quat::from_rotation_z(0.05 * (t * 1.7 + i as f32).sin() + fear * 0.05 * (t * 31.0).sin());
            }
            Part::Handle(i) => {
                let k = ((t - s.last[i]) / 0.12).clamp(0.0, 1.0);
                at.translation.y = 0.78 + 0.36 * k * k;
            }
        }
    }
    for (a, mut anim) in &mut actors {
        let busy = t - s.last[a.0] < 0.45;
        anim.play(if !s.race.active(a.0) { Anim::Party } else if busy { Anim::Pump } else { Anim::Idle });
        anim.speed = if busy { 1.9 } else { 1.0 };
    }
    table.clock(decimal(t, 1));
    for i in 0..n {
        let k = s.race.steps[i];
        table.score(i, format!("{k}/{FULL}"));
        let on = s.race.active(i);
        let text = if !on { "¡PUM! ¡Lo has reventado!".into() } else if k * 4 > FULL * 3 { "¡Está a punto de reventar!".into() } else { format!("Te quedan {} bombazos", FULL - k) };
        table.pad(i, text, on, Pad::Mash { label: MinigameId::ButtonMash.info().button.into() });
    }
    if s.race.over() {
        let o = s.race.outcomes("bombazos");
        table.run.finish(o);
    }
}

pub fn miniature(kit: &mut Kit, kids: &mut Vec<Entity>) -> (Vec3, Vec3, f32, Color) {
    kids.extend(scenery(kit));
    for (i, x) in row(3, GAP).into_iter().enumerate() {
        kids.push(kit.avatar_playing(&dressed(i + 5, [1, 4, 2][i]), xyz(x, 0.03, 0.12), Anim::Pump, i as f32 * 0.13));
        kids.push(kit.toy(pump(PLAYER_COLORS[i]), xyz(x, 0.03, 0.0)));
        kids.push(kit.toy(handle(), xyz(x, 1.0, 0.62)));
        kids.push(kit.toy(balloon(PLAYER_COLORS[i]), Transform::from_translation(NOZZLE + Vec3::X * x).with_scale(Vec3::splat(swell([0.5, 1.0, 0.75][i])))));
    }
    kids.push(kit.toy(props::cloud(1), xyz(5.5, 7.5, -18.0).with_scale(Vec3::splat(2.4))));
    (Vec3::new(0.0, 3.3, 10.4), Vec3::new(0.0, 2.35, 0.0), 0.56, hex(0x8fd2ff))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_balloon_grows_and_never_touches_the_next_one() {
        assert!((1..=FULL).all(|k| swell(k as f32 / FULL as f32) > swell((k - 1) as f32 / FULL as f32)));
        assert!(swell(1.0) * 2.0 < GAP, "{}", swell(1.0));
    }

    #[test]
    fn sixty_pumps_pop_it() {
        let mut r = Race::new(1, FULL, 30.0);
        assert_eq!((0..FULL).filter(|_| r.hit(0)).count(), 1);
        assert!(!r.active(0) && !r.hit(0));
    }

    #[test]
    fn bots_finish_in_time_at_every_level() {
        for rate in [4.8, 7.6] {
            let mut b = Tapper::new(rate);
            let taps = (0..30 * 60).filter(|k| b.tap(*k as f32 / 60.0)).count();
            assert!(taps as u32 >= FULL, "{rate}: {taps}");
        }
    }
}
