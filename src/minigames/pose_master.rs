//! Maestro de poses: uno baila, los demás copian y la pista no perdona.

use super::decor::*;
use super::shared::*;
use super::table::*;
use super::*;
use crate::avatar::{Anim, AvatarAnim};
use crate::booth::dressed;
use crate::network::Pad;
use crate::sky::{Look, Mood};
use crate::textures::Tex;

const ROUNDS: usize = 3;
const STEPS: usize = 4;
const CREATE: f32 = 9.0;
const COPY: f32 = 9.0;
/// Lo que sale en la tele: la letra del juego no tiene flechas.
const CALLS: [&str; 4] = ["¡ARRIBA!", "¡ABAJO!", "¡IZQUIERDA!", "¡DERECHA!"];
const NAMES: [&str; 4] = ["arriba", "abajo", "izquierda", "derecha"];

type Dance = [u8; STEPS];

/// Lo que dura cada pose del maestro: menos en cada ronda y con más gente enfrente.
fn beat(round: usize, group: usize) -> f32 {
    0.74 - 0.08 * round as f32 - 0.028 * group as f32
}

/// Cuánto cuesta recordar un baile: repetir la misma pose es regalarla.
fn hardness(d: &Dance) -> f32 {
    0.4 + 0.2 * d.windows(2).filter(|w| w[0] != w[1]).count() as f32
}

/// Probabilidad de que una CPU falle una pose. Crece con el grupo, igual que la velocidad.
fn slip(level: Difficulty, group: usize, d: &Dance) -> f32 {
    by_level(level, [1.35, 1.0, 0.7]) * (0.045 + 0.021 * group as f32) * hardness(d)
}

/// ¿Va bien lo que lleva copiado? En cuanto falla una, está fuera.
fn matches(done: &[u8], dance: &Dance) -> bool {
    done.iter().zip(dance).all(|(a, b)| a == b)
}

fn pose(k: u8) -> Anim {
    Anim::Strike([0, 3, 2, 1][k.min(3) as usize])
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Stage {
    Create,
    Show,
    Copy,
    Judge,
    Over(bool),
}

#[derive(Resource)]
struct Floor {
    solo: usize,
    round: usize,
    stage: Stage,
    clock: f32,
    dance: Vec<u8>,
    done: Vec<Vec<u8>>,
    /// Cuándo teclea cada CPU la siguiente.
    due: Vec<f32>,
    out: Vec<Option<usize>>,
    score: Vec<u32>,
    last: usize,
}

impl Floor {
    fn alive(&self) -> Vec<usize> {
        (0..self.out.len()).filter(|i| *i != self.solo && self.out[*i].is_none()).collect()
    }
}

pub fn plugin(app: &mut App) {
    install(app, MinigameId::PoseMaster, setup, play);
}

/// Panel de altavoces apilados.
fn speakers(c: Color) -> Geo {
    let mut g = Geo::new();
    for k in 0..3 {
        let y = 0.75 + k as f32 * 1.42;
        g.tex(Tex::Wood).rounded_box(Vec3::Y * y, Vec3::new(0.75, 0.68, 0.55), 0.08, if k % 2 == 0 { hex(0x4a3a72) } else { hex(0x5a4688) });
        g.tex(Tex::Cloth).cylinder_z(Vec3::new(0.0, y - 0.1, 0.56), 0.42, 0.03, COAL);
        g.tex(Tex::Plain).torus_oriented(Vec3::new(0.0, y - 0.1, 0.6), Quat::from_rotation_x(std::f32::consts::FRAC_PI_2), 0.42, 0.05, c).ball(Vec3::new(0.0, y - 0.1, 0.55), 0.17, c);
        g.ball(Vec3::new(0.42, y + 0.45, 0.55), 0.09, GOLD).ball(Vec3::new(-0.42, y + 0.45, 0.55), 0.09, GOLD);
    }
    g
}

/// Cabina de quien pincha: dos platos, mezclador y luces.
fn booth() -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Wood).rounded_box(Vec3::Y * 0.5, Vec3::new(1.25, 0.5, 0.42), 0.08, hex(0x4a3a8a)).rounded_box(Vec3::Y * 1.04, Vec3::new(1.35, 0.06, 0.5), 0.04, hex(0x2c2350));
    for s in [-1.0f32, 1.0] {
        g.tex(Tex::Plain).cylinder(Vec3::new(s * 0.78, 1.1, 0.0), 0.36, 0.04, 0.01, COAL).cylinder(Vec3::new(s * 0.78, 1.14, 0.0), 0.13, 0.01, 0.0, if s < 0.0 { hex(0xff5fa2) } else { hex(0x35c8e8) });
        g.tex(Tex::Metal).capsule(Vec3::new(s * 1.12, 1.2, -0.3), Vec3::new(s * 0.92, 1.17, 0.1), 0.022, 0.018, CREAM);
    }
    for k in 0..5 {
        g.tex(Tex::Lamp).ball(Vec3::new(-0.24 + 0.12 * k as f32, 1.13, 0.1), 0.04, four(k));
    }
    g.append(&star(0.34, hex(0xffd23f)), xyz(0.0, 0.52, 0.45));
    for k in 0..9 {
        g.tex(Tex::Lamp).ball(Vec3::new(-1.12 + 0.28 * k as f32, 0.08, 0.43), 0.05, hex(0xffe9a0));
    }
    g
}

/// Pingüino con cascos: pincha uno y baila el otro.
fn dj(scarf: Color) -> Geo {
    let mut g = Geo::new();
    g.append(&penguin(scarf), Transform::IDENTITY);
    let band: Vec<Vec3> = (0..=10).map(|k| { let a = k as f32 / 10.0 * std::f32::consts::PI; Vec3::new(a.cos() * 0.25, 0.84 + a.sin() * 0.29, 0.0) }).collect();
    g.tex(Tex::Plain).tube(&band, 0.045, hex(0xff5fa2));
    for s in [-1.0f32, 1.0] {
        g.ellipsoid(Vec3::new(s * 0.25, 0.82, 0.0), Vec3::new(0.06, 0.11, 0.11), hex(0xff5fa2));
    }
    g
}

fn scenery(kit: &mut Kit) -> Vec<Entity> {
    const SPOTS: [f32; 6] = [-7.0, -4.2, -1.4, 1.4, 4.2, 7.0];
    let set = kit.scenery("poses: discoteca", 0, || {
        let mut g = Geo::new();
        // Pista de baldosas de colores.
        for x in 0..12usize {
            for z in 0..7usize {
                let c = [hex(0xff7ab0), hex(0x7a8cff), hex(0x5fd6c4), hex(0xffc95a)][(x + z * 2) % 4];
                g.tex(Tex::Tiles).rounded_box(Vec3::new(-7.15 + x as f32 * 1.3, -0.06, -2.6 + z as f32 * 1.3), Vec3::new(0.62, 0.07, 0.62), 0.04, mix(c, hex(0x4a3a72), 0.22 + 0.2 * dice(x * 9 + z)));
            }
        }
        g.tex(Tex::Wood).block(Vec3::new(0.0, -0.22, 0.0), Vec3::new(9.6, 0.1, 7.6), hex(0x4a3a6e));
        // Tarima del maestro, con escalones y bombillas.
        for (r, y, c) in [(2.5f32, 0.0f32, hex(0x9a5cf0)), (2.0, 0.4, hex(0xc78cff)), (1.55, 0.8, hex(0xf3d9ff))] {
            g.tex(Tex::Wood).cylinder(Vec3::new(0.0, y, -4.0), r, 0.42, 0.06, c);
            for k in 0..18 {
                let a = k as f32 / 18.0 * std::f32::consts::TAU;
                g.tex(Tex::Lamp).ball(Vec3::new(a.cos() * r, y + 0.22, -4.0 + a.sin() * r), 0.07, hex(0xffe9a0));
            }
        }
        // Fondo: telón, una estrella enorme y paneles con flechas.
        g.append(&curtain(21.0, 9.0, hex(0x5a35a8)), xyz(0.0, -0.2, -7.4));
        g.append(&star(2.3, hex(0xffcf3f)), xyz(0.0, 5.0, -7.0));
        for (k, x) in [-7.0f32, -4.4, 4.4, 7.0].into_iter().enumerate() {
            let c = four(k);
            g.tex(Tex::Wood).rounded_box(Vec3::new(x, 4.2 + 0.5 * (k % 2) as f32, -6.7), Vec3::new(0.95, 0.95, 0.1), 0.12, c);
            let arrow = [Vec2::new(-0.2, -0.6), Vec2::new(0.2, -0.6), Vec2::new(0.2, 0.0), Vec2::new(0.5, 0.0), Vec2::new(0.0, 0.62), Vec2::new(-0.5, 0.0), Vec2::new(-0.2, 0.0)];
            let q = [1.571, 0.0, std::f32::consts::PI, -1.571][k];
            g.tex(Tex::Lamp).prism(&arrow, 0.06, Transform::from_xyz(x, 4.2 + 0.5 * (k % 2) as f32, -6.56).with_rotation(Quat::from_rotation_z(q)), Color::WHITE);
        }
        for s in [-1.0f32, 1.0] {
            g.append(&speakers(if s < 0.0 { hex(0xff5fa2) } else { hex(0x35c8e8) }), put(s * 8.6, -0.1, -3.4, -s * 0.5, 1.0));
            g.append(&speakers(if s < 0.0 { hex(0xffc22e) } else { hex(0x5fd97a) }), put(s * 9.6, -0.1, -0.6, -s * 0.8, 0.85));
            string_lights(&mut g, Vec3::new(s * 9.5, 6.4, 1.0), Vec3::new(0.0, 7.4, -6.6), 0.9);
            for k in 0..3 {
                g.append(&stand(4.0, 2, k * 17 + 3), put(s * (9.4 + 0.6 * k as f32), -0.2, 3.0 + 1.6 * k as f32, -s * 1.1, 0.9));
            }
        }
        g.tex(Tex::Metal).capsule(Vec3::new(-8.5, 7.4, -3.0), Vec3::new(8.5, 7.4, -3.0), 0.08, 0.08, COAL);
        for (k, x) in SPOTS.into_iter().enumerate() {
            g.append(&spotlight(four(k)), xyz(x, 7.3, -3.0));
        }
        g.append(&booth(), put(-5.5, -0.1, -4.5, 0.35, 1.0));
        g.tex(Tex::Wood).cylinder(Vec3::new(5.5, -0.1, -4.9), 1.15, 0.5, 0.06, hex(0x7a48d0));
        for k in 0..12 {
            let a = k as f32 / 12.0 * std::f32::consts::TAU;
            g.tex(Tex::Lamp).ball(Vec3::new(5.5 + a.cos() * 1.15, 0.2, -4.9 + a.sin() * 1.15), 0.06, hex(0xffe9a0));
        }
        g
    });
    let mut kids = vec![];
    let m = light_material(kit);
    for (k, x) in SPOTS.into_iter().enumerate() {
        let e = kit.geo(beam(darken(four(k), 0.5), 7.6, 1.0), &m, xyz(x, 7.0, -2.9));
        kit.commands.entity(e).insert((NotShadowCaster, Sway { base: Quat::from_rotation_x(-0.25), axis: Vec3::Z, amp: 0.35, speed: 1.4, phase: k as f32 * 0.9 }));
        kids.push(e);
    }
    kids.push(set);
    // Quien pincha, quien baila, el ecualizador del fondo y las luces que barren la pista.
    for (k, (x, y, z, yaw)) in [(-5.7f32, 0.35f32, -5.35f32, 0.35f32), (5.5, 0.4, -4.9, -0.35)].into_iter().enumerate() {
        let base = Quat::from_rotation_y(yaw);
        let e = kit.toy(dj([hex(0x35c8e8), hex(0xffd23f)][k]), xyz(x, y, z).with_rotation(base).with_scale(Vec3::splat(1.35)));
        kit.commands.entity(e).insert(Sway { base, axis: Vec3::Z, amp: [0.1, 0.24][k], speed: 6.0, phase: k as f32 });
        kids.push(e);
    }
    for k in 0..22usize {
        let bar = kit.cached_kind("barra de ecualizador", k % 4, || { let mut g = Geo::new(); g.tex(Tex::Lamp).rounded_box(Vec3::Y * 0.5, Vec3::new(0.17, 0.5, 0.05), 0.04, mix(four(k), hex(0x3a2270), 0.25)); g });
        let x = -8.4 + 0.8 * k as f32;
        let h = 0.7 + 1.5 * (0.5 + 0.5 * (k as f32 * 0.9).sin());
        let m = kit.mats.toy.clone();
        kids.push(kit.commands.spawn((Mesh3d(bar), MeshMaterial3d(m), xyz(x, 0.0, -6.8), Flicker(Vec3::new(1.0, h, 1.0), k as f32 * 1.7), NotShadowCaster)).id());
    }
    for (k, turn) in [0.35f32, -0.5].into_iter().enumerate() {
        let mut dots = Geo::new();
        for j in 0..18usize {
            let (a, d) = (j as f32 * 2.4 + k as f32, 1.6 + 5.6 * dice(j + k * 30).sqrt());
            dots.disc(Vec3::new(a.cos() * d, 0.0, a.sin() * d), 0.16 + 0.2 * dice(j + 7), darken(mix(four(j + k), Color::WHITE, 0.3), 0.45));
        }
        let e = kit.geo(dots, &m, xyz(0.0, 0.035 + 0.006 * k as f32, 1.4));
        kit.commands.entity(e).insert((NotShadowCaster, Spin(Vec3::Y * turn)));
        kids.push(e);
    }
    for k in 0..8usize {
        let s = if k % 2 == 0 { -1.0f32 } else { 1.0 };
        kids.push(pennant(kit, k, Vec3::new(s * (9.0 + 0.9 * dice(k)), 0.7, 1.6 + 0.9 * (k / 2) as f32)));
    }
    // Bola de espejos (mate, como todo).
    let mut ball = Geo::new();
    for a in 0..14 {
        for b in 1..8 {
            let (u, v) = (a as f32 / 14.0 * std::f32::consts::TAU, (b as f32 / 8.0 - 0.5) * std::f32::consts::PI);
            let d = Vec3::new(v.cos() * u.cos(), v.sin(), v.cos() * u.sin());
            ball.tex(Tex::Metal).block_q(d * 0.78, Quat::from_rotation_arc(Vec3::Z, d), Vec3::new(0.15 * v.cos().max(0.25), 0.13, 0.03), mix(hex(0xdfe6ff), four(a + b), 0.35 * dice(a * 8 + b)));
        }
    }
    ball.tex(Tex::Metal).capsule(Vec3::Y * 0.75, Vec3::Y * 3.0, 0.03, 0.03, COAL).ball(Vec3::ZERO, 0.72, hex(0x8a90b8));
    let e = kit.toy(ball, xyz(0.0, 7.2, -1.2));
    kit.commands.entity(e).insert(Spin(Vec3::Y * 0.7));
    kids.push(e);
    for (x, c) in [(-5.0f32, hex(0xff6fb0)), (5.0, hex(0x6fa8ff))] {
        kids.push(lamp(kit, Vec3::new(x, 4.5, 2.0), c, 900_000.0, 14.0));
    }
    kids.push(crate::sky::dome(kit, hex(0x3a2270), hex(0x170f38)));
    kids.extend(flurry(kit, 40, hex(0xffd6f0), Vec3::new(9.0, 7.0, 5.0), 0.25, 0.035));
    kids
}

fn home(k: usize, group: usize) -> Vec3 {
    let gap = if group > 5 { 1.65 } else { 1.9 };
    Vec3::new(row(group, gap)[k], 0.0, if group > 4 { 1.4 + 1.1 * (k % 2) as f32 } else { 1.9 })
}

fn setup(mut kit: Kit, session: Res<Session>, run: Res<Run>, mut rig: ResMut<CameraRig>, mut mood: ResMut<Mood>) {
    let root = scene_root(&mut kit);
    let n = session.len();
    let solo = run.solo();
    let mut kids = scenery(&mut kit);
    let mut k = 0;
    for i in 0..n {
        let at = if i == solo {
            xyz(0.0, 1.22, -4.0)
        } else {
            k += 1;
            Transform::from_translation(home(k - 1, n - 1))
        };
        let e = player(&mut kit, &session, i, at.with_scale(Vec3::splat(if i == solo { 1.1 } else { 0.92 })), Anim::Idle);
        name_over(&mut kit, e, i, &session, 2.4);
        kids.push(e);
    }
    kit.adopt(root, &kids);
    // Discoteca a media luz: mandan los focos.
    mood.cut(Look { lux: 4_600.0, ambient: hex(0xb8a0ff), brightness: 680.0, ..Look::STAGE });
    rig.cut_to(Vec3::new(0.0, 5.0, 12.1), Vec3::new(0.0, 1.8, -1.6), 0.62);
    // Baja girando desde la bola de espejos.
    opening(&mut kit, &rig, vec![(Vec3::new(3.6, 6.2, 3.6), Vec3::new(0.0, 6.9, -1.4), 0.7), (Vec3::new(-4.4, 2.0, 4.6), Vec3::new(0.0, 2.4, -3.8), 0.7)], 0.0);
    kit.commands.insert_resource(Floor { solo, round: 0, stage: Stage::Create, clock: 0.0, dance: vec![], done: vec![vec![]; n], due: vec![0.8; n], out: vec![None; n], score: vec![0; n], last: 0 });
}

fn play(mut kit: Kit, mut table: Table, mut s: ResMut<Floor>, mut actors: Query<(&Actor, &mut Transform, &mut AvatarAnim)>) {
    let s = &mut *s;
    let (n, t, dt, level, solo) = (table.n(), table.t(), table.dt(), table.level(), s.solo);
    let group = n - 1;
    s.clock += dt;
    let picks = table.picked();
    let step = beat(s.round, group);
    let full: Option<Dance> = s.dance.clone().try_into().ok();
    match s.stage {
        Stage::Create => {
            if table.bot(solo) {
                if s.clock > s.due[solo] && s.dance.len() < STEPS {
                    // Los buenos no repiten pose.
                    let last = s.dance.last().copied();
                    let mut k = rand::random_range(0..4u8);
                    if Some(k) == last && rand::random::<f32>() < by_level(level, [0.0, 0.6, 1.0]) {
                        k = (k + rand::random_range(1..4u8)) % 4;
                    }
                    s.dance.push(k);
                    s.due[solo] = s.clock + 0.45;
                }
            } else {
                for (_, k) in picks.iter().filter(|p| p.0 == solo && p.1 < 4) {
                    if s.dance.len() < STEPS {
                        s.dance.push(*k);
                        sfx(&mut kit.commands, Sfx::Pop);
                    }
                }
            }
            // Si se queda en blanco, improvisa.
            if s.clock > CREATE {
                while s.dance.len() < STEPS {
                    s.dance.push(rand::random_range(0..4));
                }
            }
            if s.dance.len() >= STEPS {
                s.stage = Stage::Show;
                s.clock = -0.9;
                s.last = usize::MAX;
            }
        }
        Stage::Show => {
            let k = (s.clock.max(0.0) / step) as usize;
            if s.clock >= 0.0 && k < STEPS && k != s.last {
                s.last = k;
                let d = s.dance[k];
                sfx(&mut kit.commands, Sfx::Note(d));
                pop_text(&mut kit, Vec3::new(0.0, 4.2, -3.6), CALLS[d as usize], 54.0, four(d as usize), step * 0.85);
            }
            if s.clock > step * STEPS as f32 + 0.25 {
                s.stage = Stage::Copy;
                s.clock = 0.0;
                s.done = vec![vec![]; n];
                s.due = (0..n).map(|_| 0.5 + 0.6 * rand::random::<f32>()).collect();
            }
        }
        Stage::Copy => {
            let dance = full.unwrap_or_default();
            let mut keys: Vec<(usize, u8)> = picks.into_iter().filter(|p| p.1 < 4).collect();
            for i in s.alive() {
                if table.bot(i) && s.clock > s.due[i] && s.done[i].len() < STEPS {
                    s.due[i] = s.clock + 0.3 + by_level(level, [0.7, 0.45, 0.25]) * rand::random::<f32>();
                    let right = dance[s.done[i].len()];
                    keys.push((i, if rand::random::<f32>() < slip(level, group, &dance) { (right + rand::random_range(1..4u8)) % 4 } else { right }));
                }
            }
            for (i, k) in keys {
                if i != solo && s.out[i].is_none() && s.done[i].len() < STEPS && matches(&s.done[i], &dance) {
                    s.done[i].push(k);
                    if matches(&s.done[i], &dance) {
                        s.score[i] += 1;
                        sfx(&mut kit.commands, Sfx::Tick);
                    } else {
                        s.out[i] = Some(s.round);
                        sfx(&mut kit.commands, Sfx::Bonk);
                        jolt(&mut kit, i);
                    }
                }
            }
            let ready = s.alive().iter().all(|i| s.done[*i].len() == STEPS);
            if ready || s.clock > COPY {
                for i in s.alive() {
                    if s.done[i].len() < STEPS {
                        s.out[i] = Some(s.round);
                        jolt(&mut kit, i);
                    }
                }
                s.stage = Stage::Judge;
                s.clock = 0.0;
                sfx(&mut kit.commands, if s.alive().is_empty() { Sfx::Bad } else { Sfx::Good });
            }
        }
        Stage::Judge if s.clock > 1.9 => {
            s.round += 1;
            s.clock = 0.0;
            if s.alive().is_empty() || s.round == ROUNDS {
                let won = s.alive().is_empty();
                s.round = s.round.min(ROUNDS - 1);
                s.stage = Stage::Over(won);
                sfx(&mut kit.commands, Sfx::Fanfare);
                hooray(&mut kit, if won { Vec3::new(0.0, 3.6, -3.6) } else { Vec3::new(0.0, 2.6, 2.0) });
                close_up(&mut table.rig, if won { Vec3::new(0.0, 2.3, -4.0) } else { Vec3::new(0.0, 1.2, 1.9) }, 8.6);
            } else {
                s.stage = Stage::Create;
                s.dance.clear();
                s.due[solo] = 0.7;
            }
        }
        Stage::Over(won) if s.clock > 2.2 => {
            for i in (0..n).filter(|i| *i != solo) {
                table.record(i, s.score[i] as f32);
            }
            let caught = n - 1 - s.alive().len();
            let out = s.out.clone();
            table.run.finish(versus(n, solo, won, format!("Eliminó a {caught} de {group}"), |i| out[i].map_or("¡Clavado!".into(), |r| format!("Falló en la ronda {}", r + 1))));
            return;
        }
        _ => {}
    }

    let mut k = 0;
    let homes: Vec<Vec3> = (0..n).map(|i| if i == solo { Vec3::new(0.0, 1.22, -4.0) } else { k += 1; home(k - 1, group) }).collect();
    for (a, mut p, mut anim) in &mut actors {
        let i = a.0;
        if let Some(r) = s.out[i] {
            // Al fallar, un traspié y a mirar desde el borde.
            let gone = r < s.round || !matches!(s.stage, Stage::Copy | Stage::Judge);
            let goal = homes[i] + if gone { Vec3::new(homes[i].x.signum() * 0.6, 0.0, 1.7) } else { Vec3::ZERO };
            p.translation = p.translation.lerp(goal, 1.0 - (-6.0 * dt).exp());
            anim.play(if gone { Anim::Sad } else { Anim::Slip });
            continue;
        }
        anim.play(match s.stage {
            Stage::Create => if i == solo { Anim::Think } else { Anim::Idle },
            Stage::Show if i == solo => s.dance.get((s.clock.max(0.0) / step) as usize).filter(|_| s.clock >= 0.0).map_or(Anim::Idle, |d| pose(*d)),
            Stage::Show => Anim::LookUp,
            Stage::Copy if i == solo => Anim::Present,
            Stage::Copy => s.done[i].last().map_or(Anim::Idle, |d| pose(*d)),
            Stage::Judge => if i == solo { Anim::Aim } else { Anim::Cheer },
            Stage::Over(won) => if (i == solo) == won { Anim::Party } else { Anim::Sad },
        });
        // Un botecito al ritmo.
        let hop = if matches!(s.stage, Stage::Show) && i == solo { 0.12 * ((s.clock / step).fract() * std::f32::consts::PI).sin().max(0.0) } else { 0.03 * (t * 6.0 + i as f32).sin().abs() };
        p.translation = homes[i] + Vec3::Y * hop;
    }

    let boss = table.session.name(solo).to_string();
    let round = format!("Ronda {} de {ROUNDS}", s.round + 1);
    table.clock(match s.stage {
        Stage::Create => format!("{round}: {boss} inventa un baile"),
        Stage::Show => "¡Atentos!".into(),
        Stage::Copy => format!("¡A copiar! {}", (COPY - s.clock).max(0.0).ceil()),
        Stage::Judge => match s.alive().len() { 0 => "¡Todos fuera!".into(), 1 => "Queda 1".into(), k => format!("Quedan {k}") },
        Stage::Over(true) => format!("¡Gana {boss}!"),
        Stage::Over(false) => "¡Gana el grupo!".into(),
    });
    let dots = |k: usize| format!("{k} de {STEPS}");
    table.score(solo, format!("Quedan {}", s.alive().len()));
    let creating = s.stage == Stage::Create;
    let steps = s.dance.iter().map(|k| NAMES[*k as usize]).collect::<Vec<_>>().join(", ");
    table.pad(solo, if creating { if steps.is_empty() { format!("Inventa {STEPS} poses") } else { format!("{} de {STEPS}: {steps}", s.dance.len()) } } else { format!("Tu baile: {steps}") }, creating, Pad::Dirs { picked: None });
    for i in (0..n).filter(|i| *i != solo) {
        let out = s.out[i].is_some();
        table.score(i, if out { "Fuera".into() } else if s.stage == Stage::Copy { dots(s.done[i].len()) } else { "En la pista".to_string() });
        let text = match s.stage {
            _ if out => {
                let miss = s.done[i].len().checked_sub(1).and_then(|k| s.dance.get(k));
                miss.map_or("¡Fuera!".into(), |k| format!("¡Fuera! Tocaba {}", NAMES[*k as usize]))
            }
            Stage::Copy => format!("¡Cópialo! {}", dots(s.done[i].len())),
            Stage::Show => "¡Mira la tele y memoriza!".into(),
            _ => format!("{boss} prepara su baile…"),
        };
        table.pad(i, text, !out && s.stage == Stage::Copy && s.done[i].len() < STEPS, Pad::Dirs { picked: None });
    }
}

pub fn miniature(kit: &mut Kit, kids: &mut Vec<Entity>) -> (Vec3, Vec3, f32, Color) {
    kids.extend(scenery(kit));
    kids.push(kit.avatar_playing(&dressed(0, 0), xyz(0.0, 1.22, -4.0).with_scale(Vec3::splat(1.2)), Anim::Strike(1), 0.0));
    for (k, x) in row(3, 2.2).into_iter().enumerate() {
        kids.push(kit.avatar_playing(&dressed(k + 1, [5, 6, 1][k]), xyz(x, 0.0, 1.4), Anim::Strike(if k == 1 { 2 } else { 1 }), k as f32));
    }
    (Vec3::new(0.4, 3.6, 9.2), Vec3::new(0.0, 2.0, -1.6), 0.62, hex(0x6a3ac0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_wrong_pose_and_you_are_out() {
        let d = [0, 2, 3, 1];
        assert!(matches(&[], &d) && matches(&[0, 2], &d) && matches(&[0, 2, 3, 1], &d));
        assert!(!matches(&[1], &d) && !matches(&[0, 2, 1], &d));
        assert!(hardness(&[1; 4]) < hardness(&[0, 1, 0, 1]), "repetir la pose lo pone fácil");
    }

    #[test]
    fn the_dance_speeds_up_but_stays_readable() {
        for g in 1..=7 {
            assert!((0..ROUNDS).all(|r| beat(r, g) > 0.36));
            assert!(beat(2, g) < beat(0, g));
        }
        assert!(beat(0, 7) < beat(0, 1), "con más gente, más deprisa");
    }

    #[test]
    fn neither_side_always_wins_from_one_to_seven() {
        for level in [Difficulty::Easy, Difficulty::Medium, Difficulty::Hard] {
            let wins: Vec<usize> = (1..=7usize)
                .map(|g| {
                    (0..200)
                        .filter(|_| {
                            let mut left = g;
                            for _ in 0..ROUNDS {
                                let d = [0, 1, 2, 3];
                                left = (0..left).filter(|_| (0..STEPS).all(|_| rand::random::<f32>() >= slip(level, g, &d))).count();
                            }
                            left == 0
                        })
                        .count()
                })
                .collect();
            println!("{level:?}: {wins:?} de 200");
            assert!(wins.iter().all(|w| (10..=190).contains(w)), "{level:?}: {wins:?}");
        }
    }
}
