//! Detonador explosivo: pulsadores de colores, una bomba gigante y un cable traicionero.

use super::decor::*;
use super::shared::*;
use super::table::*;
use super::*;
use crate::avatar::{Anim, AvatarAnim};
use crate::booth::dressed;
use crate::network::{Choice, Pad};
use crate::props;
use crate::textures::Tex;

/// Lo que tiene cada uno para decidirse y lo que tarda la chispa en llegar.
const THINK: f32 = 5.0;
const FUSE: f32 = 0.7;
const HUSH: f32 = 0.55;
const AFTER: f32 = 1.9;
const BOMB: Vec3 = Vec3::new(0.0, 1.35, -1.6);
/// Colores de los nueve pulsadores.
const INK: [&str; 9] = ["#f5464f", "#2f9bff", "#35c065", "#ffc928", "#9a5cf0", "#ff8a2e", "#25c2c0", "#ff6fae", "#9c6a48"];
const NAMES: [&str; 9] = ["1", "2", "3", "4", "5", "6", "7", "8", "9"];

/// Una ronda: pulsadores que quedan y cuál es el malo.
#[derive(Clone, Debug)]
struct Round {
    bad: usize,
    used: Vec<bool>,
}

impl Round {
    /// Siempre hay uno más que jugadores, y tres como poco.
    fn new(alive: usize, dice: usize) -> Self {
        let n = (alive + 1).max(3);
        Self { bad: dice % n, used: vec![false; n] }
    }

    fn free(&self) -> Vec<usize> {
        (0..self.used.len()).filter(|k| !self.used[*k]).collect()
    }

    /// Aprieta un pulsador libre. `Some(true)`: ¡bum!
    fn press(&mut self, k: usize) -> Option<bool> {
        if *self.used.get(k)? {
            return None;
        }
        self.used[k] = true;
        Some(k == self.bad)
    }
}

/// A quién le toca después de `i`, saltando a los eliminados.
fn next(alive: &[bool], i: usize) -> usize {
    (1..=alive.len()).map(|d| (i + d) % alive.len()).find(|j| alive[*j]).unwrap_or(i)
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Stage {
    Choose,
    /// La chispa viaja por el cable del pulsador elegido.
    Fuse(usize),
    Safe,
    Boom,
}

#[derive(Resource)]
struct Arena {
    round: Round,
    rounds: usize,
    alive: Vec<bool>,
    /// Ronda en la que saltó cada uno.
    lost: Vec<Option<usize>>,
    turn: usize,
    stage: Stage,
    clock: f32,
    /// Cuánto se lo piensa la CPU de turno.
    wait: f32,
    board: Vec<Entity>,
    bomb: Entity,
    spark: Entity,
    root: Entity,
    ended: bool,
}

/// Sitio del pulsador `k` de `n`, en semicírculo delante de la bomba.
fn spot(k: usize, n: usize) -> Vec3 {
    let a = std::f32::consts::PI * (0.08 + 0.84 * (k as f32 + 0.5) / n as f32);
    Vec3::new(-a.cos() * 4.6, 0.0, BOMB.z + a.sin() * 3.6)
}

fn color(k: usize) -> Color {
    Srgba::hex(INK[k % 9]).map_or(PINK, Color::Srgba)
}

/// Dónde esperan los jugadores: por detrás de los pulsadores.
fn place(i: usize, n: usize) -> Vec3 {
    let a = std::f32::consts::PI * (0.02 + 0.96 * (i as f32 + 0.5) / n as f32);
    Vec3::new(-a.cos() * 7.0, 0.0, BOMB.z + a.sin() * 5.8)
}

/// Con mucha gente, la cámara se retira para que quepan los de los extremos.
fn back(n: usize) -> Vec3 {
    if n > 5 { Vec3::new(0.0, 0.7, 1.7) } else { Vec3::ZERO }
}

pub fn plugin(app: &mut App) {
    install(app, MinigameId::BombDetonator, setup, play);
}

/// Bomba de tebeo con remaches, mecha y mirada de pocos amigos.
fn big_bomb() -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Metal).sphere(Vec3::ZERO, 1.35, hex(0x3a3d55));
    g.tex(Tex::Stripes).torus(Vec3::ZERO, 1.35, 0.1, hex(0xffd23f));
    for k in 0..14 {
        let a = k as f32 / 14.0 * std::f32::consts::TAU;
        g.tex(Tex::Metal).ball(Vec3::new(a.cos() * 1.42, 0.0, a.sin() * 1.42), 0.07, hex(0xb9bfd4));
    }
    g.tex(Tex::Metal).cylinder(Vec3::Y * 1.2, 0.42, 0.36, 0.06, hex(0x8a90a8));
    g.tex(Tex::Cloth).tube(&[Vec3::Y * 1.55, Vec3::new(0.12, 1.95, 0.0), Vec3::new(0.5, 2.15, 0.0), Vec3::new(0.72, 1.98, 0.05)], 0.07, hex(0xe8d2a4));
    for s in [-1.0f32, 1.0] {
        g.tex(Tex::Plain).ellipsoid(Vec3::new(s * 0.42, 0.42, 1.16), Vec3::new(0.27, 0.32, 0.18), Color::WHITE);
        g.ellipsoid(Vec3::new(s * 0.37, 0.38, 1.32), Vec3::new(0.11, 0.15, 0.06), COAL);
        g.block_q(Vec3::new(s * 0.44, 0.8, 1.17), Quat::from_rotation_z(s * 0.36), Vec3::new(0.31, 0.07, 0.08), COAL);
    }
    let grin: Vec<Vec3> = (0..=10).map(|k| { let x = -0.5 + k as f32 * 0.1; Vec3::new(x, -0.42 + 0.5 * x * x, (1.35f32.powi(2) - x * x - 0.17).sqrt() + 0.02) }).collect();
    g.tex(Tex::Plain).tube(&grin, 0.045, Color::WHITE);
    g
}

/// Pulsador con su pie y el cable hasta la bomba, para la posición `k` de `n`.
fn button(k: usize, n: usize) -> (Geo, Geo) {
    let at = spot(k, n);
    let mut base = Geo::new();
    let to = BOMB - at - Vec3::Y * 1.0;
    base.tex(Tex::Metal).cylinder(Vec3::ZERO, 0.5, 0.34, 0.08, hex(0xb8bed2));
    base.tex(Tex::Stripes).cylinder(Vec3::Y * 0.3, 0.42, 0.1, 0.03, hex(0xffd23f));
    let cable: Vec<Vec3> = (0..=16).map(|j| { let q = j as f32 / 16.0; to * q + Vec3::new(0.25 * (q * 9.0 + k as f32).sin() * (1.0 - q), 0.06, 0.0) }).collect();
    base.tex(Tex::Plain).tube(&cable, 0.055, darken(color(k), 0.15));
    let mut cap = Geo::new();
    cap.tex(Tex::Plain).lathe(Vec3::ZERO, &[(0.0, 0.0), (0.34, 0.0), (0.34, 0.14), (0.28, 0.25), (0.0, 0.3)], 26, color(k));
    (base, cap)
}

fn scenery(kit: &mut Kit) -> Vec<Entity> {
    let set = kit.scenery("bomb_detonator", 0, || {
        let mut g = Geo::new();
        // Pista redonda de arena con anillo de piedra.
        g.tex(Tex::Sand).disc(Vec3::ZERO, 9.6, hex(0xf2d6a0));
        // Sol pintado alrededor de la bomba, y la arena removida de otras tardes.
        for k in 0..16 {
            let a = k as f32 / 16.0 * std::f32::consts::TAU;
            let q = Quat::from_rotation_y(a) * Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2);
            let far = if k % 2 == 0 { 7.0 } else { 5.6 };
            g.tex(Tex::Sand).prism(&[Vec2::new(-0.42, 2.7), Vec2::new(0.42, 2.7), Vec2::new(0.0, far)], 0.008, Transform::from_xyz(BOMB.x, 0.002, BOMB.z).with_rotation(q), if k % 2 == 0 { hex(0xd9774a) } else { hex(0xe6a552) });
        }
        g.tex(Tex::Sand).lathe(Vec3::new(BOMB.x, 0.006, BOMB.z), &[(2.62, 0.0), (2.42, 0.0)], 60, hex(0xc9603e));
        for (k, (x, z)) in [(-6.4f32, -3.4f32), (5.9, -4.4), (-3.4, 5.4), (7.6, 2.4)].into_iter().enumerate() {
            // Tiznones de bombas anteriores.
            let r = 0.7 + 0.4 * dice(k);
            g.tex(Tex::Sand).disc(Vec3::new(x, 0.004, z), r, hex(0xa88a62)).disc(Vec3::new(x, 0.008, z), r * 0.62, hex(0x6f5a48));
            for j in 0..7 {
                let a = j as f32 * 0.9 + k as f32;
                g.tex(Tex::Rock).ball(Vec3::new(x + a.cos() * r * 1.1, 0.03, z + a.sin() * r * 1.1), 0.05 + 0.05 * dice(j + k * 7), hex(0x5a4a42));
            }
        }
        g.tex(Tex::Masonry).lathe(Vec3::Y * 0.01, &[(9.9, 0.0), (9.9, 0.3), (9.2, 0.3), (9.2, 0.0)], 64, hex(0xf3dfc2));
        g.tex(Tex::Stripes).lathe(Vec3::new(BOMB.x, 0.012, BOMB.z), &[(2.3, 0.0), (1.95, 0.0)], 48, hex(0xffd23f));
        g.tex(Tex::Metal).lathe(Vec3::new(BOMB.x, 0.0, BOMB.z), &[(1.3, 0.0), (1.15, 0.22), (0.6, 0.28), (0.0, 0.28)], 30, hex(0x9aa2b8));
        g.tex(Tex::Cobble).disc(Vec3::Y * -0.02, 60.0, hex(0xe0bd8c));
        // Graderío en media luna, columnas con banderas y antorchas.
        for k in 0..7 {
            let a = std::f32::consts::PI * (1.06 + 0.88 * k as f32 / 6.0);
            let at = Vec3::new(a.cos() * 12.6, 0.1, a.sin() * 11.4 - 0.5);
            g.append(&stand(5.4, 4, k * 37), put(at.x, at.y, at.z, std::f32::consts::FRAC_PI_2 - a + std::f32::consts::PI, 1.0));
        }
        for k in 0..6 {
            let a = std::f32::consts::PI * (1.13 + 0.74 * k as f32 / 5.0);
            let at = Vec3::new(a.cos() * 10.6, 0.0, a.sin() * 9.7 - 0.5);
            g.append(&column(3.6, 0.32, hex(0xfbe9cf)), Transform::from_translation(at));
            g.append(&flag(PLAYER_COLORS[k], 1.9), put(at.x, 3.7, at.z, 0.0, 1.0));
            g.append(&props::torch(), Transform::from_translation(at + Vec3::new(0.0, 1.25, 0.5)));
        }
        // Guirnaldas de columna a columna y, en el centro, el estandarte de la casa.
        let top = |k: usize| { let a = std::f32::consts::PI * (1.13 + 0.74 * k as f32 / 5.0); Vec3::new(a.cos() * 10.6, 3.5, a.sin() * 9.7 - 0.3) };
        for k in [0usize, 1, 3, 4] {
            bunting(&mut g, top(k), top(k + 1), 0.35);
        }
        let mid = (top(2) + top(3)) / 2.0;
        g.tex(Tex::Wood).capsule(top(2), top(3), 0.07, 0.07, WALNUT);
        g.tex(Tex::Cloth).prism(&[Vec2::new(-1.25, 0.0), Vec2::new(1.25, 0.0), Vec2::new(1.25, -1.5), Vec2::new(0.0, -2.1), Vec2::new(-1.25, -1.5)], 0.06, Transform::from_translation(mid + Vec3::Z * 0.05), hex(0xc93a45));
        g.tex(Tex::Plain).cylinder_z(mid + Vec3::new(0.0, -0.95, 0.1), 0.5, 0.03, COAL);
        g.append(&star(0.24, hex(0xffd23f)), Transform::from_translation(mid + Vec3::new(0.36, -0.4, 0.14)));
        g.tex(Tex::Cloth).tube(&[mid + Vec3::new(0.1, -0.5, 0.12), mid + Vec3::new(0.2, -0.36, 0.12), mid + Vec3::new(0.34, -0.4, 0.12)], 0.035, CREAM);
        // Cerros al atardecer tras el graderío.
        hills(&mut g, Tex::Rock, -1.0, -46.0, hex(0xd98a5a));
        for (x, z) in [(-9.4f32, 3.6f32), (9.4, 3.6), (-8.4, 5.2), (8.4, 5.2)] {
            g.append(&props::barrel(PLAYER_COLORS[(x.abs() * 3.0) as usize % 8]), put(x, 0.0, z, x, 0.85));
            g.append(&props::bomb(), put(x * 1.09, 0.5, z - 0.9, x, 0.95));
        }
        for k in 0..12usize {
            let s = if k % 2 == 0 { -1.0f32 } else { 1.0 };
            g.append(&props::palm(s * 0.5), put(s * (15.0 + 8.0 * dice(k)), 0.0, 3.0 - 22.0 * dice(k + 8), 0.0, 1.5 + 0.6 * dice(k)));
        }
        g
    });
    let mut kids = vec![];
    for k in 0..6 {
        let a = std::f32::consts::PI * (1.13 + 0.74 * k as f32 / 5.0);
        let at = Vec3::new(a.cos() * 10.6, 0.0, a.sin() * 9.7 - 0.5);
        flame(kit, at + Vec3::new(0.0, 2.2, 0.55), 1.2, 0.0, &mut kids);
    }
    kids.push(set);
    // La afición agita banderines y un dirigible da vueltas por si hay algo que ver.
    for k in 0..14usize {
        let a = std::f32::consts::PI * (1.08 + 0.84 * k as f32 / 13.0);
        let r = 1.0 + 0.16 * dice(k);
        kids.push(pennant(kit, k, Vec3::new(a.cos() * 12.6 * r, 1.4 + 9.0 * (r - 1.0), a.sin() * 11.4 * r - 0.5)));
    }
    let ship = kit.toy(blimp(hex(0xff7a5a)), xyz(-9.0, 6.0, -34.0).with_scale(Vec3::splat(2.0)));
    kit.commands.entity(ship).insert(Cross { velocity: Vec3::X * -1.1, limit: 32.0 });
    kids.push(ship);
    kids.extend(crate::sky::spawn(kit, hex(0xffe0b0), hex(0xf08a5a)));
    kids
}

fn spawn_board(kit: &mut Kit, n: usize, root: Entity) -> Vec<Entity> {
    let mut all = vec![];
    for k in 0..n {
        let (base, cap) = button(k, n);
        let at = spot(k, n);
        let b = kit.toy(base, Transform::from_translation(at));
        let c = kit.toy(cap, xyz(0.0, 0.38, 0.0));
        kit.adopt(b, &[c]);
        let t = crate::ui::world::tag(&mut kit.commands, crate::ui::world::WorldLabel::over(b, 1.05), NAMES[k], 24.0, color(k), Color::WHITE);
        // El rótulo se va con su pulsador al cambiar de ronda.
        kit.commands.entity(t).insert((SceneRoot, DespawnOnExit(Screen::Minigame)));
        all.push(c);
        all.push(b);
        all.push(t);
    }
    let bases: Vec<Entity> = all.iter().skip(1).step_by(3).copied().collect();
    kit.adopt(root, &bases);
    all
}

fn setup(mut kit: Kit, session: Res<Session>, mut rig: ResMut<CameraRig>) {
    let root = scene_root(&mut kit);
    let n = session.len();
    let mut kids = scenery(&mut kit);
    for i in 0..n {
        let p = place(i, n);
        let yaw = (BOMB.x - p.x).atan2(BOMB.z - p.z);
        let e = player(&mut kit, &session, i, put(p.x, 0.0, p.z, yaw, 0.9), Anim::Idle);
        name_over(&mut kit, e, i, &session, 2.2);
        kids.push(e);
    }
    let bomb = kit.toy(big_bomb(), Transform::from_translation(BOMB));
    let mut sg = Geo::new();
    sg.prism(&star_outline(8, 0.3, 0.13), 0.08, Transform::IDENTITY, hex(0xffe14a)).ball(Vec3::ZERO, 0.15, Color::WHITE);
    let glow = kit.mats.glow.clone();
    let spark = kit.geo(sg, &glow, Transform::from_scale(HIDDEN));
    kit.commands.entity(spark).insert(NotShadowCaster);
    let mut top = Geo::new();
    top.prism(&star_outline(7, 0.26, 0.12), 0.08, Transform::IDENTITY, hex(0xffb02e));
    let wick = kit.geo(top, &glow, xyz(0.76, 2.0, 0.05));
    kit.commands.entity(wick).insert((NotShadowCaster, Flicker(Vec3::splat(1.0), 0.0)));
    kit.adopt(bomb, &[wick]);
    kids.extend([bomb, spark]);
    kit.adopt(root, &kids);
    let round = Round::new(n, rand::random_range(0..720720));
    let board = spawn_board(&mut kit, round.used.len(), root);
    rig.cut_to(Vec3::new(0.0, 7.9, 14.4) + back(session.len()), Vec3::new(0.0, 1.3, 0.0), 0.62);
    // Cara a cara con la bomba antes de subir a la grada.
    opening(&mut kit, &rig, vec![(Vec3::new(-2.2, 1.3, 2.6), BOMB + Vec3::Y * 0.5, 0.72), (Vec3::new(4.6, 2.8, 7.6), Vec3::new(0.0, 1.6, -1.0), 0.68)], 0.0);
    kit.commands.insert_resource(Arena {
        round, rounds: 0, alive: vec![true; n], lost: vec![None; n], turn: rand::random_range(0..n), stage: Stage::Choose, clock: 0.0, wait: 0.9, board, bomb, spark, root, ended: false,
    });
}

fn play(mut kit: Kit, mut table: Table, mut s: ResMut<Arena>, mut actors: Query<(&Actor, &mut Transform, &mut AvatarAnim)>, mut tf: Query<&mut Transform, Without<Actor>>) {
    let s = &mut *s;
    let (n, t, dt) = (table.n(), table.t(), table.dt());
    s.clock += dt;
    let who = s.turn;
    let total = s.round.used.len();
    let picks = table.picked();
    match s.stage {
        Stage::Choose => {
            let free = s.round.free();
            let random = || free[rand::random_range(0..free.len())];
            let choice = if table.bot(who) {
                (s.clock > s.wait).then(random)
            } else {
                picks.iter().find(|p| p.0 == who && free.contains(&(p.1 as usize))).map(|p| p.1 as usize).or_else(|| (s.clock > THINK).then(random))
            };
            // Un instante antes de aceptar: que no valga un toque de más.
            if let Some(k) = choice.filter(|_| s.clock > 0.25) {
                s.stage = Stage::Fuse(k);
                s.clock = 0.0;
                sfx(&mut kit.commands, Sfx::Tick);
                if let Ok(mut c) = tf.get_mut(s.board[k * 3]) {
                    c.translation.y = 0.27;
                }
            }
        }
        Stage::Fuse(k) => {
            let q = (s.clock / FUSE).min(1.0);
            let from = spot(k, total) + Vec3::Y * 0.2;
            if let Ok(mut p) = tf.get_mut(s.spark) {
                *p = Transform::from_translation(from.lerp(BOMB - Vec3::Y * 0.7, q)).with_scale(Vec3::splat(0.9 + 0.4 * (t * 40.0).sin())).with_rotation(Quat::from_rotation_z(t * 9.0));
            }
            if s.clock > FUSE {
                if let Ok(mut p) = tf.get_mut(s.spark) {
                    p.scale = HIDDEN;
                }
                s.clock = 0.0;
                if s.round.press(k) == Some(true) {
                    s.stage = Stage::Boom;
                    s.alive[who] = false;
                    s.lost[who] = Some(s.rounds);
                    boom(&mut kit, BOMB, 1.4);
                    boom(&mut kit, place(who, n) + Vec3::Y * 0.6, 0.7);
                    table.rig.shake = 0.5;
                    jolt(&mut kit, who);
                    pop_text(&mut kit, place(who, n) + Vec3::Y * 2.8, "¡BUUUM!", 52.0, hex(0xff5a1f), 1.4);
                    if let Ok(mut b) = tf.get_mut(s.bomb) {
                        b.scale = HIDDEN;
                    }
                } else {
                    s.stage = Stage::Safe;
                    sfx(&mut kit.commands, Sfx::Good);
                    pop_text(&mut kit, spot(k, total) + Vec3::Y * 1.3, "¡Uf!", 40.0, MINT, 0.8);
                }
            }
        }
        Stage::Safe if s.clock > HUSH => {
            s.turn = next(&s.alive, who);
            s.stage = Stage::Choose;
            s.clock = 0.0;
            s.wait = 0.55 + 0.75 * rand::random::<f32>();
        }
        Stage::Boom if s.clock > AFTER => {
            s.rounds += 1;
            let alive = s.alive.iter().filter(|a| **a).count();
            if alive <= 1 {
                if !s.ended {
                    s.ended = true;
                    if let Some(w) = s.alive.iter().position(|a| *a) {
                        hooray(&mut kit, place(w, n) + Vec3::Y * 2.0);
                    }
                }
                if s.clock > AFTER + 1.8 {
                    (0..n).for_each(|i| table.record(i, s.lost[i].unwrap_or(s.rounds.min(n - 1)) as f32));
                    let out: Vec<i32> = s.lost.iter().map(|l| -l.map_or(99, |r| r as i32)).collect();
                    let place = places(&out);
                    table.run.finish(
                        (0..n)
                            .map(|i| Outcome { place: place[i], detail: s.lost[i].map_or("¡Ileso!".into(), |r| format!("Voló en la ronda {}", r + 1)) })
                            .collect(),
                    );
                    return;
                }
                s.rounds -= 1;
            } else {
                // Bomba nueva, pulsadores nuevos.
                for e in std::mem::take(&mut s.board).chunks(3).flat_map(|c| [c[1], c[2]]) {
                    kit.commands.entity(e).despawn();
                }
                s.round = Round::new(alive, rand::random_range(0..720720));
                s.board = spawn_board(&mut kit, s.round.used.len(), s.root);
                s.turn = next(&s.alive, who);
                s.stage = Stage::Choose;
                s.clock = 0.0;
                s.wait = 1.0;
                if let Ok(mut b) = tf.get_mut(s.bomb) {
                    b.scale = Vec3::ONE;
                }
                sfx(&mut kit.commands, Sfx::Puff);
            }
        }
        _ => {}
    }
    // La bomba tiembla y se hincha cuando la chispa se acerca.
    if let Ok(mut b) = tf.get_mut(s.bomb)
        && b.scale.x > 0.5
    {
        let k = if let Stage::Fuse(_) = s.stage { s.clock / FUSE } else { 0.0 };
        b.scale = Vec3::splat(1.0 + 0.012 * (t * 5.0).sin() + 0.12 * k + 0.03 * k * (t * 50.0).sin());
        b.rotation = Quat::from_rotation_y(0.22 * (t * 0.8).sin()) * Quat::from_rotation_z(0.04 * k * (t * 60.0).sin());
    }
    let who = s.turn;
    for (a, mut p, mut anim) in &mut actors {
        let i = a.0;
        let home = place(i, n);
        if !s.alive[i] {
            // Sale volando y aterriza chamuscado en su sitio.
            let k = if s.stage == Stage::Boom && i == who { (s.clock / 1.3).min(1.0) } else { 1.0 };
            p.translation = home + Vec3::new(home.x.signum() * 1.2 * k, 5.0 * 4.0 * k * (1.0 - k) * 0.6, 0.8 * k);
            anim.play(if k < 1.0 { Anim::Tumble } else { Anim::Sad });
            continue;
        }
        let mut goal = home;
        if i == who && !s.ended {
            goal = home.lerp(BOMB, if let Stage::Fuse(_) = s.stage { 0.2 } else { 0.14 });
            goal.y = 0.0;
        }
        p.translation = p.translation.lerp(goal, 1.0 - (-8.0 * dt).exp());
        anim.play(match s.stage {
            _ if s.ended => Anim::Party,
            Stage::Choose if i == who => Anim::Think,
            Stage::Fuse(_) if i == who => Anim::Slam,
            Stage::Safe if i == who => Anim::Cheer,
            Stage::Boom => Anim::Shock,
            _ => Anim::Idle,
        });
    }
    // Suspense: la cámara se acerca a quien aprieta.
    let (eye, look) = match s.stage {
        Stage::Fuse(k) => {
            let c = spot(k, total);
            (Vec3::new(c.x * 0.5, 4.2, 9.2), BOMB.lerp(c, 0.35))
        }
        _ if s.ended => {
            let p = place(s.alive.iter().position(|a| *a).unwrap_or(who), n) + Vec3::Y * 1.0;
            (p + Vec3::new(-p.x * 0.2, 2.2, 6.4), p)
        }
        Stage::Boom => (Vec3::new(0.0, 6.4, 14.2), Vec3::new(0.0, 1.8, -0.4)),
        _ => (Vec3::new(place(who, n).x * 0.12, 7.9, 14.4) + back(n), Vec3::new(0.0, 1.3, 0.0)),
    };
    table.rig.speed = 3.2;
    table.rig.aim(eye, look, 0.62);

    let name = table.session.name(who).to_string();
    let left = (THINK - s.clock).max(0.0).ceil();
    table.clock(match s.stage {
        Stage::Choose => format!("Turno de {name}: {left}"),
        Stage::Fuse(_) => "…".into(),
        Stage::Safe => "¡Esta vez no!".into(),
        Stage::Boom => if s.ended { "¡Tenemos superviviente!".into() } else { format!("¡{name} ha volado!") },
    });
    for i in 0..n {
        table.score(i, if !s.alive[i] { "¡BUM!" } else if i == who && !s.ended { "Su turno" } else { "Entero" });
        let mine = i == who && s.stage == Stage::Choose && s.alive[i];
        let options = (0..s.round.used.len()).map(|k| Choice::new(NAMES[k], INK[k]).off(s.round.used[k])).collect();
        let text = if !s.alive[i] { "¡Has saltado por los aires!".into() } else if mine { "¡Te toca! ¿Cuál aprietas?".to_string() } else { format!("Le toca a {name}…") };
        table.pad(i, text, mine, Pad::Secret { options, picked: None });
    }
}

pub fn miniature(kit: &mut Kit, kids: &mut Vec<Entity>) -> (Vec3, Vec3, f32, Color) {
    kids.extend(scenery(kit));
    kids.push(kit.toy(big_bomb(), Transform::from_translation(BOMB)));
    let mut wick = vec![];
    flame(kit, BOMB + Vec3::new(0.74, 1.9, 0.05), 1.4, 0.0, &mut wick);
    kids.extend(wick);
    for k in 0..5 {
        let (base, cap) = button(k, 5);
        let at = spot(k, 5);
        kids.push(kit.toy(base, Transform::from_translation(at)));
        kids.push(kit.toy(cap, Transform::from_translation(at + Vec3::Y * 0.38)));
    }
    for (i, (x, z, yaw)) in [(-1.6, 3.4, 2.6f32), (1.9, 3.2, -2.5)].into_iter().enumerate() {
        kids.push(kit.avatar_playing(&dressed(i, [0, 5][i]), put(x, 0.0, z, yaw, 0.95), [Anim::Think, Anim::Shock][i], i as f32));
    }
    (Vec3::new(1.4, 4.0, 8.6), Vec3::new(0.0, 1.3, 0.0), 0.62, hex(0xf5a55a))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_button_explodes_and_none_can_be_pressed_twice() {
        for dice in 0..30 {
            for alive in 2..=8 {
                let mut r = Round::new(alive, dice);
                assert!(r.used.len() > alive && r.used.len() >= 3 && r.used.len() <= NAMES.len());
                let booms = (0..r.used.len()).filter(|k| r.press(*k) == Some(true)).count();
                assert_eq!(booms, 1);
                assert!(r.press(0).is_none() && r.press(99).is_none() && r.free().is_empty());
            }
        }
    }

    #[test]
    fn a_game_always_leaves_one_winner() {
        for n in 2..=8 {
            let (mut alive, mut turn, mut rounds) = (vec![true; n], 0, 0);
            while alive.iter().filter(|a| **a).count() > 1 {
                let mut r = Round::new(alive.iter().filter(|a| **a).count(), rand::random_range(0..999));
                loop {
                    assert!(alive[turn], "los eliminados no tienen turno");
                    let free = r.free();
                    if r.press(free[rand::random_range(0..free.len())]) == Some(true) {
                        break;
                    }
                    turn = next(&alive, turn);
                }
                alive[turn] = false;
                turn = next(&alive, turn);
                rounds += 1;
            }
            assert_eq!(rounds, n - 1);
        }
    }
}
