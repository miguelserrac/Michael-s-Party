//! Portero imbatible: cinco rincones, tres tandas y un par de guantes.

use super::decor::*;
use super::shared::*;
use super::table::*;
use super::vote::Vote;
use super::*;
use crate::avatar::{Anim, AvatarAnim};
use crate::booth::dressed;
use crate::network::Choice;
use crate::props;
use crate::sky::{Look, Mood};
use crate::textures::Tex;

const ROUNDS: usize = 3;
const PICK: f32 = 8.0;
/// Carrerilla, vuelo del balón, retraso entre un tiro y el siguiente, y pausa final.
const RUNUP: f32 = 0.55;
const FLIGHT: f32 = 0.5;
const STAGGER: f32 = 0.22;
const AFTER: f32 = 1.7;
const GOAL_Z: f32 = -5.4;
/// Encuadre con delanteros y portería.
const HOME: Framing = (Vec3::new(0.0, 5.9, 13.4), Vec3::new(0.0, 1.05, -0.8), 0.6);
/// Arriba-izquierda, abajo-izquierda, centro, arriba-derecha y abajo-derecha.
const SPOT: [Vec3; 5] = [
    Vec3::new(-2.7, 2.35, GOAL_Z), Vec3::new(-2.7, 0.5, GOAL_Z), Vec3::new(0.0, 1.3, GOAL_Z), Vec3::new(2.7, 2.35, GOAL_Z), Vec3::new(2.7, 0.5, GOAL_Z),
];
const NAMES: [&str; 5] = ["Arriba izda.", "Abajo izda.", "Centro", "Arriba dcha.", "Abajo dcha."];

/// Las cinco zonas de la portería, como botones.
pub fn zones() -> Vec<Choice> {
    let ink = ["#2f9bff", "#25c2c0", "#ffc928", "#f5464f", "#ff8a2e"];
    NAMES.iter().zip(ink).map(|(t, c)| Choice::new(*t, c)).collect()
}

/// Paradas que hacen falta para ganar: una de cada cinco, que es lo que daría el azar.
fn needed(kickers: usize) -> usize {
    (kickers * ROUNDS).div_ceil(5)
}

fn saves(dive: u8, shots: &[u8]) -> usize {
    shots.iter().filter(|s| **s == dive).count()
}

#[derive(Resource)]
struct Pitch {
    solo: usize,
    kickers: Vec<usize>,
    vote: Vote,
    round: usize,
    /// Tiempo desde que se cerró la votación.
    shot: Option<f32>,
    balls: Vec<Entity>,
    stopped: usize,
    /// Las que llevaba al empezar la tanda.
    before: usize,
    goals: Vec<u32>,
    landed: Vec<bool>,
    ended: Option<f32>,
}

pub fn plugin(app: &mut App) {
    install(app, MinigameId::SuperKeeper, setup, play);
}

fn ball() -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Plain).sphere(Vec3::ZERO, 0.26, Color::WHITE);
    let h = 1.618f32;
    for (a, b) in [(1.0, h), (-1.0, h), (1.0, -h), (-1.0, -h)] {
        for d in [Vec3::new(0.0, a, b), Vec3::new(a, b, 0.0), Vec3::new(b, 0.0, a)] {
            let d = d.normalize();
            g.ellipsoid_res(d * 0.235, Vec3::splat(0.085), hex(0x3a3f58), 8, 6);
        }
    }
    g
}

fn scenery(kit: &mut Kit) -> Vec<Entity> {
    let set = kit.scenery("super_keeper", 0, || {
        let mut g = Geo::new();
        // Césped rayado y líneas de cal.
        for k in 0..14 {
            g.tex(Tex::Grass).block(Vec3::new(0.0, -0.1, -9.0 + k as f32 * 1.7), Vec3::new(16.0, 0.1, 0.85), if k % 2 == 0 { hex(0x9cc090) } else { hex(0xc4dcaa) });
        }
        let chalk = hex(0xfafdf5);
        g.tex(Tex::Plain);
        g.block(Vec3::new(0.0, 0.006, GOAL_Z), Vec3::new(9.0, 0.006, 0.06), chalk);
        g.block(Vec3::new(0.0, 0.006, 2.2), Vec3::new(7.0, 0.006, 0.06), chalk);
        for s in [-1.0f32, 1.0] {
            g.block(Vec3::new(s * 7.0, 0.006, (GOAL_Z + 2.2) / 2.0), Vec3::new(0.06, 0.006, (2.2 - GOAL_Z) / 2.0), chalk);
            g.block(Vec3::new(s * 4.6, 0.006, GOAL_Z + 0.9), Vec3::new(0.06, 0.006, 0.9), chalk);
        }
        g.block(Vec3::new(0.0, 0.006, GOAL_Z + 1.8), Vec3::new(4.6, 0.006, 0.06), chalk);
        // Portería con su red.
        let (w, h, d) = (3.7f32, 3.15f32, 1.5f32);
        g.tex(Tex::Metal);
        for s in [-1.0f32, 1.0] {
            g.capsule(Vec3::new(s * w, 0.0, GOAL_Z), Vec3::new(s * w, h, GOAL_Z), 0.11, 0.11, Color::WHITE);
            g.capsule(Vec3::new(s * w, h, GOAL_Z), Vec3::new(s * w, h - 0.5, GOAL_Z - d), 0.05, 0.05, Color::WHITE);
            g.capsule(Vec3::new(s * w, h - 0.5, GOAL_Z - d), Vec3::new(s * w, 0.0, GOAL_Z - d - 0.2), 0.05, 0.05, Color::WHITE);
        }
        g.capsule(Vec3::new(-w, h, GOAL_Z), Vec3::new(w, h, GOAL_Z), 0.11, 0.11, Color::WHITE);
        g.tex(Tex::Cloth);
        let net = hex(0xe4ecf4);
        for k in 0..=18 {
            let x = -w + k as f32 * w / 9.0;
            g.tube(&[Vec3::new(x, h, GOAL_Z), Vec3::new(x, h - 0.5, GOAL_Z - d), Vec3::new(x, 0.0, GOAL_Z - d - 0.2)], 0.018, net);
        }
        for k in 0..8 {
            let y = k as f32 * (h - 0.5) / 7.0;
            g.capsule(Vec3::new(-w, y, GOAL_Z - d - 0.2 + 0.03 * k as f32), Vec3::new(w, y, GOAL_Z - d - 0.2 + 0.03 * k as f32), 0.018, 0.018, net);
        }
        // Gradas, vallas de colores (sin marcas) y torres de luz.
        for k in 0..5 {
            g.append(&stand(6.6, 6, k * 53), xyz(-13.6 + k as f32 * 6.8, 0.9, -10.8));
        }
        for s in [-1.0f32, 1.0] {
            for k in 0..2 {
                g.append(&stand(6.6, 5, k * 31 + 9), put(s * 12.8, 0.9, -5.4 + 6.9 * k as f32, -s * std::f32::consts::FRAC_PI_2, 1.0));
            }
            g.tex(Tex::Metal).capsule(Vec3::new(s * 15.0, 0.0, -13.0), Vec3::new(s * 15.0, 10.0, -13.0), 0.22, 0.16, hex(0x9aa4b8));
            g.rounded_box(Vec3::new(s * 15.0, 10.6, -13.0), Vec3::new(1.7, 0.9, 0.2), 0.1, hex(0x5a6478));
            for j in 0..8 {
                g.tex(Tex::Lamp).ball(Vec3::new(s * 15.0 - 1.2 + 0.8 * (j % 4) as f32, 10.25 + 0.7 * (j / 4) as f32, -12.75), 0.26, hex(0xfff6d8));
            }
            g.append(&flag(if s < 0.0 { hex(0xff5f6d) } else { hex(0x3aa0ff) }, 1.5), xyz(s * 9.0, 0.0, GOAL_Z));
            for k in 0..6usize {
                g.append(&props::tree(hex(0x5fb450), k as f32), put(s * (18.0 + 5.0 * dice(k)), 0.0, 4.0 - 6.0 * k as f32, 0.0, 1.8));
            }
        }
        for k in 0..12 {
            let c = [hex(0xff5f6d), hex(0xffc93a), hex(0x3aa0ff), hex(0x4fcf7a)][k % 4];
            g.tex(Tex::Wood).rounded_box(Vec3::new(-11.0 + k as f32 * 2.0, 0.42, -8.6), Vec3::new(0.97, 0.42, 0.08), 0.04, c);
            g.append(&star(0.26, Color::WHITE), xyz(-11.0 + k as f32 * 2.0, 0.42, -8.48));
        }
        // El muro bajo la grada: sin él se vería el cielo por la rendija.
        g.tex(Tex::Concrete).block(Vec3::new(0.0, 0.6, -10.2), Vec3::new(17.0, 0.7, 0.1), hex(0x8a92b8));
        // Punto, media luna y calvas de tanto chutar; cal en las esquinas.
        g.tex(Tex::Plain).disc(Vec3::new(0.0, 0.012, 1.0), 0.13, chalk);
        let arc: Vec<Vec3> = (0..=20).map(|k| { let a = 0.35 + k as f32 / 20.0 * 2.44; Vec3::new(a.cos() * 2.6, 0.0, 1.35 + a.sin() * 2.2) }).collect();
        g.tube(&arc, 0.045, chalk);
        for k in 0..9usize {
            g.tex(Tex::Sand).ellipsoid_res(Vec3::new(-3.0 + 6.0 * dice(k), -0.012, GOAL_Z + 0.3 + 0.5 * dice(k + 6)), Vec3::new(0.5, 0.02, 0.22), hex(0x8a9a58), 16, 4);
        }
        // A los lados: balones de repuesto, conos, botellas y el banquillo.
        for s in [-1.0f32, 1.0] {
            g.tex(Tex::Metal);
            for (y, z) in [(0.0f32, 0.35f32), (0.55, 0.35), (0.0, -0.35), (0.55, -0.35)] {
                g.capsule(Vec3::new(s * 7.9 - 0.8, y + 0.05, -2.4 + z), Vec3::new(s * 7.9 + 0.8, y + 0.05, -2.4 + z), 0.03, 0.03, hex(0x9aa4b8));
            }
            for k in 0..6 {
                g.append(&ball(), xyz(s * 7.9 - 0.55 + 0.55 * (k % 3) as f32, 0.32 + 0.55 * (k / 3) as f32, -2.4).with_rotation(Quat::from_rotation_y(k as f32)));
            }
            for k in 0..4 {
                let at = Vec3::new(s * 7.6, 0.0, 0.2 + 1.1 * k as f32);
                g.tex(Tex::Plain).lathe(at, &[(0.0, 0.0), (0.26, 0.0), (0.26, 0.05), (0.17, 0.07), (0.04, 0.55), (0.0, 0.56)], 16, if k % 2 == 0 { hex(0xff8a2e) } else { hex(0xffd23f) });
            }
            g.append(&bench(), put(s * 9.4, 0.0, 0.6, -s * std::f32::consts::FRAC_PI_2, 1.0));
        }
        g
    });
    let mut kids = vec![set];
    // La afición agita banderines, dos mascotas animan tras los postes y los focos cortan la noche.
    for k in 0..18usize {
        let row = k % 5;
        kids.push(pennant(kit, k, Vec3::new(-11.5 + 23.0 * (k as f32 + 0.5 * dice(k)) / 18.0, 1.85 + 0.62 * row as f32, -10.5 - 0.95 * row as f32)));
    }
    for (k, s) in [-1.0f32, 1.0].into_iter().enumerate() {
        let base = Quat::from_rotation_y(-s * 0.4);
        let e = kit.toy(penguin([hex(0xff5f6d), hex(0x3aa0ff)][k]), xyz(s * 5.4, 0.0, GOAL_Z - 1.6).with_rotation(base).with_scale(Vec3::splat(1.5)));
        kit.commands.entity(e).insert(Sway { base, axis: Vec3::Z, amp: 0.2, speed: 5.0, phase: k as f32 * 1.5 });
        kids.push(e);
    }
    let m = light_material(kit);
    for s in [-1.0f32, 1.0] {
        let from = Vec3::new(s * 15.0, 10.6, -12.6);
        for (k, to) in [Vec3::new(s * 2.0, 0.0, -2.0), Vec3::new(s * 6.0, 0.0, 3.0)].into_iter().enumerate() {
            let q = Quat::from_rotation_arc(Vec3::NEG_Y, (to - from).normalize());
            let e = kit.geo(beam(hex(0x343a52), 17.0, 2.2), &m, Transform::from_translation(from).with_rotation(q));
            kit.commands.entity(e).insert((NotShadowCaster, Sway { base: q, axis: Vec3::Z, amp: 0.05, speed: 0.7, phase: k as f32 + s }));
            kids.push(e);
        }
    }
    kids.extend(flurry(kit, 36, hex(0xffe2a0), Vec3::new(10.0, 7.0, 7.0), 0.4, 0.04));
    kids.push(crate::sky::dome(kit, hex(0x6a78d0), hex(0x1a2262)));
    kids
}

fn mark(k: usize, n: usize) -> Vec3 {
    let gap = (9.0 / n as f32).min(1.7);
    Vec3::new(row(n, gap)[k], 0.0, 3.0 + if n > 4 { 0.7 * (k % 2) as f32 } else { 0.0 })
}

/// Rótulos discretos de cada zona, solo mientras se elige.
fn targets(kit: &mut Kit, kids: &mut Vec<Entity>) {
    let m = light_material(kit);
    for (k, p) in SPOT.into_iter().enumerate() {
        let mut g = Geo::new();
        let c = darken(four(k), 0.55);
        g.torus_oriented(Vec3::ZERO, Quat::from_rotation_x(std::f32::consts::FRAC_PI_2), 0.5, 0.05, c);
        let e = kit.geo(g, &m, Transform::from_translation(p + Vec3::Z * 0.05));
        kit.commands.entity(e).insert(NotShadowCaster);
        kids.push(e);
    }
}

fn setup(mut kit: Kit, session: Res<Session>, run: Res<Run>, mut rig: ResMut<CameraRig>, mut mood: ResMut<Mood>) {
    let root = scene_root(&mut kit);
    let n = session.len();
    let solo = run.solo();
    let kickers: Vec<usize> = (0..n).filter(|i| *i != solo).collect();
    let mut kids = scenery(&mut kit);
    targets(&mut kit, &mut kids);
    let mut balls = vec![];
    for (k, i) in kickers.iter().enumerate() {
        let p = mark(k, n - 1);
        let e = player(&mut kit, &session, *i, put(p.x, 0.0, p.z + 0.9, std::f32::consts::PI, 0.95), Anim::Idle);
        name_over(&mut kit, e, *i, &session, 2.3);
        let b = kit.toy(ball(), Transform::from_translation(p + Vec3::Y * 0.26));
        kids.extend([e, b]);
        balls.push(b);
    }
    let e = player(&mut kit, &session, solo, xyz(0.0, 0.0, GOAL_Z + 0.35).with_scale(Vec3::splat(1.1)), Anim::HoldHands);
    name_over(&mut kit, e, solo, &session, 2.5);
    kids.push(e);
    kit.adopt(root, &kids);
    // Final nocturna, a la luz de los focos.
    mood.cut(Look { sun: hex(0xfff4e0), lux: 9_000.0, ambient: hex(0xa8b8ff), brightness: 640.0, haze: hex(0x3a4690), ..Look::STAGE });
    rig.cut_to(HOME.0, HOME.1, HOME.2);
    // A ras de césped, entre los balones, con la portería al fondo; y arriba.
    opening(&mut kit, &rig, vec![(Vec3::new(-5.6, 0.5, 3.4), Vec3::new(0.4, 1.9, GOAL_Z), 0.74), (Vec3::new(3.0, 2.2, 7.6), Vec3::new(0.0, 1.5, -4.0), 0.66)], 0.0);
    kit.commands.insert_resource(Pitch { solo, vote: Vote::new(n, PICK, false), round: 0, shot: None, balls, stopped: 0, before: 0, goals: vec![0; n], landed: vec![false; kickers.len()], kickers, ended: None });
}

fn play(mut kit: Kit, mut table: Table, mut s: ResMut<Pitch>, mut actors: Query<(&Actor, &mut Transform, &mut AvatarAnim)>, mut tf: Query<&mut Transform, Without<Actor>>) {
    let s = &mut *s;
    let (n, t, dt, level, solo) = (table.n(), table.t(), table.dt(), table.level(), s.solo);
    let need = needed(n - 1);
    let last = RUNUP + FLIGHT + STAGGER * (n - 2) as f32;
    if s.shot.is_none() && s.ended.is_none() {
        // El portero avispado se fija en hacia dónde miran.
        let hint = s.kickers.iter().filter_map(|i| s.vote.picked[*i]).next();
        let closed = s.vote.run(&mut table, &mut kit, &zones(), &vec![true; n], if s.round == 0 { "Elige una zona de la portería" } else { "¡Otra tanda! Elige zona" }, |i| {
            match hint {
                Some(k) if i == solo && rand::random::<f32>() < by_level(level, [0.0, 0.08, 0.18]) => k,
                _ => rand::random_range(0..5),
            }
        });
        if closed {
            s.shot = Some(0.0);
            s.landed.fill(false);
            sfx(&mut kit.commands, Sfx::Go);
        }
    }
    // Con los chutes, la cámara se echa encima de la portería.
    if s.ended.is_none() {
        let (eye, look, fov) = if s.shot.is_some_and(|c| c > RUNUP * 0.5) { (Vec3::new(0.0, 4.4, 9.8), Vec3::new(0.0, 1.4, -4.0), HOME.2) } else { HOME };
        table.rig.speed = 2.4;
        table.rig.aim(eye, look, fov);
    }
    let dive = s.vote.picked[solo].unwrap_or(2);
    if let Some(c) = s.shot.as_mut() {
        *c += dt;
        let c = *c;
        for k in 0..s.kickers.len() {
            let i = s.kickers[k];
            let zone = s.vote.picked[i].unwrap_or(2);
            let from = mark(k, n - 1) + Vec3::Y * 0.26;
            let q = ((c - RUNUP - STAGGER * k as f32) / FLIGHT).max(0.0);
            // Que no caigan todos en el mismo punto.
            let to = SPOT[zone as usize] + Vec3::new(0.35 * (k as f32 * 2.1).sin(), 0.22 * (k as f32 * 1.3).cos(), 0.0);
            let saved = zone == dive;
            if let Ok(mut b) = tf.get_mut(s.balls[k]) {
                if q <= 0.0 {
                    b.translation = from;
                } else if q <= 1.0 {
                    b.translation = from.lerp(to, q) + Vec3::Y * 1.3 * q * (1.0 - q);
                    b.rotation = Quat::from_rotation_x(-t * 16.0);
                } else {
                    let f = (q - 1.0) * FLIGHT;
                    // Parado: rebota hacia el campo. Gol: contra la red y al suelo.
                    let v = if saved { Vec3::new(2.4 * (k as f32 * 1.7).sin(), 2.6, 5.0) } else { Vec3::new(0.0, 0.0, -2.2) };
                    let mut p = to + v * f - Vec3::Y * 6.0 * f * f;
                    p.y = p.y.max(0.26);
                    if !saved {
                        p.z = p.z.max(GOAL_Z - 1.25);
                    }
                    b.translation = p;
                }
            }
            if q >= 1.0 && !s.landed[k] {
                s.landed[k] = true;
                if saved {
                    let landed: Vec<u8> = (0..s.kickers.len()).filter(|j| s.landed[*j]).filter_map(|j| s.vote.picked[s.kickers[j]]).collect();
                    s.stopped = s.before + saves(dive, &landed);
                    sfx(&mut kit.commands, Sfx::Bonk);
                    pop_text(&mut kit, to + Vec3::Y * 0.9, "¡Paradón!", 40.0, hex(0xffa01f), 1.1);
                    burst(&mut kit, to, GOLD, 12, 0.12, 3.0);
                    jolt(&mut kit, solo);
                } else {
                    s.goals[i] += 1;
                    sfx(&mut kit.commands, Sfx::Good);
                    pop_text(&mut kit, to + Vec3::Y * 0.9, "¡Gol!", 38.0, accent(i), 0.9);
                    burst(&mut kit, to, accent(i), 8, 0.1, 2.4);
                }
            }
        }
        if c > last + AFTER {
            s.round += 1;
            s.shot = None;
            s.before = s.stopped;
            if s.round == ROUNDS {
                s.ended = Some(t);
                let won = s.stopped >= need;
                sfx(&mut kit.commands, Sfx::Fanfare);
                hooray(&mut kit, if won { Vec3::new(0.0, 2.6, GOAL_Z + 1.0) } else { Vec3::new(0.0, 2.4, 3.0) });
                close_up(&mut table.rig, if won { Vec3::new(0.0, 1.3, GOAL_Z + 0.35) } else { Vec3::new(0.0, 1.2, 3.9) }, 8.6);
            } else {
                s.vote = Vote::new(n, PICK, false);
            }
        }
    }
    let won = s.stopped >= need;
    let over = s.ended.is_some();
    for (a, mut p, mut anim) in &mut actors {
        let i = a.0;
        if i == solo {
            let c = s.shot.unwrap_or(0.0);
            let q = ((c - RUNUP * 0.8) / 0.4).clamp(0.0, 1.0) * if c > last + 0.9 { 0.0 } else { 1.0 };
            let z = SPOT[dive as usize];
            let home = Vec3::new(0.0, 0.0, GOAL_Z + 0.35);
            let side = z.x.signum() * (z.x != 0.0) as i32 as f32;
            // En plancha: el cuerpo se tumba hacia su lado, más alto o más bajo.
            let to = Vec3::new(side * 1.15, if side == 0.0 { 0.25 } else { (z.y - 0.35).max(0.15) }, home.z);
            p.translation = p.translation.lerp(home.lerp(to, q), 1.0 - (-18.0 * dt).exp());
            p.rotation = p.rotation.slerp(Quat::from_rotation_z(-side * 1.35 * q), 1.0 - (-18.0 * dt).exp());
            anim.play(if over { if won { Anim::Party } else { Anim::Sad } } else if q > 0.0 { Anim::Jump } else { Anim::HoldHands });
            continue;
        }
        let k = s.kickers.iter().position(|x| *x == i).unwrap_or(0);
        let at = mark(k, n - 1);
        let c = s.shot.map_or(-1.0, |c| c - STAGGER * k as f32);
        let q = (c / RUNUP).clamp(0.0, 1.0);
        p.translation = Vec3::new(at.x - 0.18 * q, 0.0, at.z + 0.9 - 0.6 * q);
        anim.play(if over {
            if won { Anim::Sad } else { Anim::Party }
        } else if c > 0.0 && q < 1.0 {
            Anim::Run
        } else if c > RUNUP + FLIGHT {
            if s.vote.picked[i] == Some(dive) { Anim::Sad } else { Anim::Cheer }
        } else {
            Anim::Idle
        });
        p.rotation = Quat::from_rotation_y(if over { 0.0 } else { std::f32::consts::PI });
    }
    if let Some(e) = s.ended {
        table.clock(if won { "¡Gana el portero!" } else { "¡Ganan los delanteros!" });
        for i in 0..n {
            table.score(i, if i == solo { format!("Paradas {}/{need}", s.stopped) } else { format!("{} goles", s.goals[i]) });
            table.pad(i, "¡Mira la tele!", false, crate::network::Pad::Secret { options: zones(), picked: None });
        }
        if t > e + 2.2 {
            for i in (0..n).filter(|i| *i != solo) {
                table.record(i, s.goals[i] as f32);
            }
            let goals = s.goals.clone();
            let word = |g: u32| if g == 1 { "1 gol".to_string() } else { format!("{g} goles") };
            table.run.finish(versus(n, solo, won, format!("Paró {} de {}", s.stopped, (n - 1) * ROUNDS), |i| word(goals[i])));
        }
        return;
    }
    if s.shot.is_some() {
        table.clock(format!("Paradas: {} de {need}", s.stopped));
        for i in 0..n {
            table.score(i, if i == solo { format!("Paradas {}/{need}", s.stopped) } else { format!("Goles: {}", s.goals[i]) });
            let picked = s.vote.picked[i];
            table.pad(i, "¡Mira la tele!", false, crate::network::Pad::Secret { options: zones(), picked });
        }
    }
}

pub fn miniature(kit: &mut Kit, kids: &mut Vec<Entity>) -> (Vec3, Vec3, f32, Color) {
    kids.extend(scenery(kit));
    kids.push(kit.avatar_playing(&dressed(3, 5), xyz(1.3, 1.3, GOAL_Z + 0.5).with_rotation(Quat::from_rotation_z(-1.2)).with_scale(Vec3::splat(1.25)), Anim::Jump, 0.0));
    kids.push(kit.toy(ball(), xyz(3.0, 2.35, GOAL_Z + 1.0).with_scale(Vec3::splat(1.5))));
    kids.push(kit.avatar_playing(&dressed(0, 0), put(-1.4, 0.0, 1.0, 2.7, 1.05), Anim::Cheer, 0.3));
    kids.push(kit.toy(ball(), xyz(-0.2, 0.4, 1.4).with_scale(Vec3::splat(1.5))));
    (Vec3::new(-0.6, 3.0, 6.4), Vec3::new(0.2, 1.6, -2.4), 0.62, hex(0x4a5ab0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn five_zones_with_their_own_name() {
        let names: std::collections::HashSet<_> = zones().into_iter().map(|z| z.label).collect();
        assert_eq!(names.len(), 5);
        // Lo que se lee coincide con dónde está en la tele.
        assert!(SPOT[0].x < 0.0 && SPOT[1].x < 0.0 && SPOT[3].x > 0.0 && SPOT[4].x > 0.0);
        assert!(SPOT[0].y > SPOT[1].y && SPOT[3].y > SPOT[4].y);
    }

    #[test]
    fn saves_count_every_shot_at_the_same_corner() {
        assert_eq!(saves(2, &[2, 2, 0, 4]), 2);
        assert_eq!(saves(1, &[2, 2, 0, 4]), 0);
    }

    #[test]
    fn luck_is_shared_from_one_to_seven() {
        for g in 1..=7 {
            assert!(needed(g) >= 1 && needed(g) <= g * ROUNDS);
            let wins = (0..2000)
                .filter(|_| {
                    let total: usize = (0..ROUNDS)
                        .map(|_| {
                            let shots: Vec<u8> = (0..g).map(|_| rand::random_range(0..5)).collect();
                            saves(rand::random_range(0..5), &shots)
                        })
                        .sum();
                    total >= needed(g)
                })
                .count();
            assert!((500..1500).contains(&wins), "{g}: {wins} de 2000");
        }
    }
}
