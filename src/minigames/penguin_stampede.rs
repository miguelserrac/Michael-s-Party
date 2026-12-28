//! Avalancha de pingüinos: un puente helado y una manada con muchísima prisa.

use super::decor::*;
use super::shared::*;
use super::table::*;
use super::*;
use crate::avatar::{Anim, AvatarAnim};
use crate::booth::dressed;
use crate::textures::Tex;

const SECONDS: f32 = 30.0;
/// Carriles de la manada y ancho de cada uno.
const LANES: usize = 9;
const W: f32 = 1.05;
/// Los jugadores se mueven en este trozo del puente.
const NEAR: f32 = 4.4;
const FAR: f32 = -1.2;
const START: f32 = -34.0;
const SEA: f32 = -3.4;
const RUN: f32 = 5.6;

fn lane_x(k: usize) -> f32 {
    (k as f32 - (LANES as f32 - 1.0) / 2.0) * W
}

/// Velocidad de la oleada que sale en `t`, y segundos hasta la siguiente.
fn pace(t: f32) -> (f32, f32) {
    let k = (t / SECONDS).min(1.0);
    (10.0 + 8.5 * k, 2.5 - 1.15 * k)
}

/// Carriles ocupados de una oleada. Los pasillos libres se van estrechando.
fn wave(t: f32, mut dice: impl FnMut(usize) -> usize) -> [bool; LANES] {
    let mut row = [true; LANES];
    let gaps = if t < 12.0 { 2 } else { 1 + dice(2) };
    let width = if t < 9.0 { 3 } else { 2 };
    for _ in 0..gaps {
        let from = dice(LANES - width + 1);
        row[from..from + width].iter_mut().for_each(|l| *l = false);
    }
    row
}

struct Herd {
    z: f32,
    speed: f32,
    row: [bool; LANES],
    birds: Vec<(usize, Entity)>,
}

#[derive(Resource)]
struct Bridge {
    all: Vec<Mover>,
    lost: Vec<Option<f32>>,
    herds: Vec<Herd>,
    next: f32,
    root: Entity,
    /// Error de cálculo y rapidez de cada CPU.
    skill: Vec<(f32, f32)>,
    ended: Option<f32>,
}

pub fn plugin(app: &mut App) {
    install(app, MinigameId::PenguinStampede, setup, play);
}

fn scenery(kit: &mut Kit) -> Vec<Entity> {
    let mut g = Geo::new();
    let half = LANES as f32 * W / 2.0 + 0.25;
    // El puente: losa de hielo, canto de nieve y arcos por debajo.
    g.tex(Tex::Ice).block(Vec3::new(0.0, -0.3, -20.0), Vec3::new(half, 0.3, 28.0), hex(0xcdeeff));
    for k in 0..14 {
        g.tex(Tex::Snow).block(Vec3::new(0.0, 0.004, 6.4 - k as f32 * 4.0), Vec3::new(half, 0.006, 0.07), hex(0xeef9ff));
    }
    for s in [-1.0f32, 1.0] {
        for k in 0..38 {
            let z = 7.4 - k as f32 * 1.45;
            g.tex(Tex::Snow).ellipsoid_res(Vec3::new(s * (half + 0.05), 0.0, z), Vec3::new(0.3, 0.2 + 0.1 * dice(k), 0.85), Color::WHITE, 14, 8);
            if k % 2 == 0 {
                g.tex(Tex::Ice).lathe(Vec3::new(s * (half + 0.1), -0.6 - 1.0 * dice(k), z), &[(0.0, 0.0), (0.06, 0.4), (0.16, 0.6 + 1.0 * dice(k))], 9, hex(0xd8f3ff));
            }
        }
    }
    // Arcos de hielo que cruzan por encima.
    for k in 0..4 {
        let z = -7.0 - k as f32 * 8.0;
        let arc: Vec<Vec3> = (0..=22).map(|i| { let a = i as f32 / 22.0 * std::f32::consts::PI; Vec3::new(a.cos() * (half + 0.7), a.sin() * 5.4 - 0.6, z) }).collect();
        g.tex(Tex::Ice).tube(&arc, 0.55, if k % 2 == 0 { hex(0xbfe7fb) } else { hex(0xd6f1fd) });
        for s in [-1.0f32, 1.0] {
            g.append(&flag(PLAYER_COLORS[(k * 2 + (s > 0.0) as usize) % 8], 1.6), put(s * (half + 0.7), 3.4, z, 0.0, 1.0));
        }
        g.tex(Tex::Snow).ellipsoid(Vec3::new(0.0, 5.25, z), Vec3::new(2.0, 0.24, 0.6), Color::WHITE);
    }
    for k in 0..5 {
        for s in [-1.0f32, 1.0] {
            g.tex(Tex::Ice).tube_tapered(&[Vec3::new(s * half * 0.8, -0.5, 4.0 - k as f32 * 11.0), Vec3::new(s * half * 0.95, SEA - 1.0, 4.0 - k as f32 * 11.0)], |q| 0.7 + 0.7 * q, hex(0xa9dcf5));
        }
    }
    // De dónde salen: un glaciar con su cueva.
    for k in 0..9usize {
        let x = -22.0 + k as f32 * 5.5;
        g.append(&iceberg(k + 3), put(x, SEA, -44.0 - 5.0 * dice(k), k as f32, 7.0 + 4.0 * dice(k + 8)));
    }
    let mut kids = vec![kit.toy(g, Transform::IDENTITY), water(kit, SEA, Vec2::new(130.0, 120.0), 6.0)];
    for k in 0..18usize {
        let s = if k % 2 == 0 { -1.0f32 } else { 1.0 };
        let at = Vec3::new(s * (10.0 + 16.0 * dice(k)), SEA, 4.0 - 38.0 * dice(k + 20));
        let mut b = iceberg(k);
        if k % 3 == 0 {
            b.append(&penguin(PLAYER_COLORS[k % 8]), put(0.0, 0.75, 0.0, -s * 1.2, 0.5));
        }
        let e = kit.toy(b, Transform::from_translation(at).with_scale(Vec3::splat(1.3 + 2.0 * dice(k + 40))));
        kit.commands.entity(e).insert(Bob { base: at, amp: 0.13, speed: 0.9, phase: k as f32 });
        kids.push(e);
    }
    kids.extend(flurry(kit, 110, Color::WHITE, Vec3::new(13.0, 8.0, 12.0), 1.3, 0.045));
    kids.extend(crate::sky::spawn(kit, hex(0xe2f3ff), hex(0x5a9fe0)));
    kids
}

fn setup(mut kit: Kit, session: Res<Session>, lobby: Res<Lobby>, mut rig: ResMut<CameraRig>) {
    let root = scene_root(&mut kit);
    let n = session.len();
    let mut kids = scenery(&mut kit);
    let all: Vec<Mover> = row(n, 1.12).into_iter().enumerate().map(|(i, x)| Mover { face: std::f32::consts::PI, ..Mover::new(Vec2::new(x, 2.6 + 0.8 * (i % 2) as f32)) }).collect();
    for (i, m) in all.iter().enumerate() {
        let e = player(&mut kit, &session, i, put(m.at.x, 0.0, m.at.y, m.face, 0.75), Anim::Idle);
        name_over(&mut kit, e, i, &session, 2.2);
        kids.push(e);
    }
    kit.adopt(root, &kids);
    rig.cut_to(Vec3::new(0.0, 8.2, 13.2), Vec3::new(0.0, 0.3, -3.4), 0.62);
    let level = lobby.difficulty;
    let skill = (0..n).map(|_| (by_level(level, [0.62, 0.4, 0.24]), by_level(level, [0.74, 0.88, 1.0]) * gauss(1.0, 0.04))).collect();
    kit.commands.insert_resource(Bridge { all, lost: vec![None; n], herds: vec![], next: 0.4, root, skill, ended: None });
}

fn play(mut kit: Kit, mut table: Table, mut s: ResMut<Bridge>, mut actors: Query<(&Actor, &mut Transform, &mut AvatarAnim)>, mut tf: Query<&mut Transform, Without<Actor>>) {
    let s = &mut *s;
    let (n, t, dt) = (table.n(), table.t(), table.dt());
    let live = s.ended.is_none();
    if live && t > s.next {
        let (speed, gap) = pace(t);
        s.next = t + gap;
        let row = wave(t, |k| rand::random_range(0..k));
        let m = kit.mats.toy.clone();
        let mut birds = vec![];
        for k in (0..LANES).filter(|k| row[*k]) {
            let mesh = match k % 3 {
                0 => kit.cached("pingüino rojo", || penguin(hex(0xff5a6a))),
                1 => kit.cached("pingüino azul", || penguin(hex(0x3aa0ff))),
                _ => kit.cached("pingüino amarillo", || penguin(hex(0xffc93a))),
            };
            let e = kit.commands.spawn((Mesh3d(mesh), MeshMaterial3d(m.clone()), put(lane_x(k), 0.0, START, 0.0, 1.15))).id();
            birds.push((k, e));
        }
        let all: Vec<Entity> = birds.iter().map(|b| b.1).collect();
        kit.adopt(s.root, &all);
        s.herds.push(Herd { z: START, speed, row, birds });
        sfx(&mut kit.commands, Sfx::Quake);
    }
    for h in &mut s.herds {
        h.z += h.speed * dt;
        for (k, e) in &h.birds {
            if let Ok(mut p) = tf.get_mut(*e) {
                // Corren contoneándose; cada uno con su desfase.
                let w = (t * 15.0 + *k as f32 * 1.9).sin();
                p.translation = Vec3::new(lane_x(*k), 0.16 * w.abs(), h.z + 0.35 * (*k as f32 * 2.4).sin());
                p.rotation = Quat::from_rotation_z(0.2 * w) * Quat::from_rotation_x(0.16);
            }
        }
    }
    s.herds.retain(|h| {
        if h.z > 12.0 {
            h.birds.iter().for_each(|b| kit.commands.entity(b.1).despawn());
        }
        h.z <= 12.0
    });
    let edge = LANES as f32 * W / 2.0;
    for i in 0..n {
        if s.all[i].out {
            let step = s.all[i].vel * dt;
            s.all[i].at += step;
            continue;
        }
        let me = s.all[i].at;
        let stick = if !live {
            Vec2::ZERO
        } else if table.bot(i) {
            // Mira la próxima manada y busca el pasillo más cercano, con algo de error.
            let (miss, _) = s.skill[i];
            match s.herds.iter().filter(|h| h.z < me.y + 0.6).max_by(|a, b| a.z.total_cmp(&b.z)) {
                Some(h) if me.y - h.z < 24.0 => {
                    let safe = |x: f32| (0..LANES).any(|k| !h.row[k] && (lane_x(k) - x).abs() < W / 2.0);
                    let goal = (0..LANES - 1)
                        .filter(|k| !h.row[*k] && !h.row[*k + 1])
                        .map(|k| (lane_x(k) + lane_x(k + 1)) / 2.0)
                        .min_by(|a, b| (a - me.x).abs().total_cmp(&(b - me.x).abs()))
                        .unwrap_or(0.0);
                    let off = miss * (h.speed * 3.0 + i as f32 * 5.0).sin();
                    let hurry = if safe(me.x) { 0.7 } else { 1.0 };
                    Vec2::new(((goal + off - me.x) * 2.2).clamp(-hurry, hurry), (2.8 - me.y) * 0.4)
                }
                _ => Vec2::new(-me.x * 0.12, (2.8 - me.y) * 0.4),
            }
        } else {
            table.stick(i)
        };
        let pace = if table.bot(i) { s.skill[i].1 } else { 1.0 };
        s.all[i].drive(stick, RUN * pace, 9.0, dt);
        s.all[i].at = s.all[i].at.clamp(Vec2::new(-edge + 0.25, FAR), Vec2::new(edge - 0.25, NEAR));
    }
    jostle(&mut s.all, 0.26);
    for i in 0..n {
        let me = s.all[i].at;
        let hit = s.herds.iter().find(|h| {
            h.birds.iter().any(|(k, _)| (lane_x(*k) - me.x).abs() < 0.6 && (h.z + 0.35 * (*k as f32 * 2.4).sin() - me.y).abs() < 0.55)
        });
        if let (true, false, Some(h)) = (live, s.all[i].out, hit) {
            // Sale despedido hacia el lado que le pilla más cerca.
            let side = if me.x == 0.0 { 1.0 } else { me.x.signum() };
            s.all[i].out = true;
            s.all[i].vel = Vec2::new(side * (edge + 3.0 - me.x.abs()) / 0.95, h.speed * 0.3);
            s.lost[i] = Some(t);
            burst(&mut kit, Vec3::new(me.x, 0.9, me.y), Color::WHITE, 14, 0.12, 4.0);
            pop_text(&mut kit, Vec3::new(me.x, 2.1, me.y), "¡Arrollado!", 34.0, accent(i), 1.1);
            sfx(&mut kit.commands, Sfx::Bonk);
            jolt(&mut kit, i);
            table.rig.shake = 0.15;
        }
    }
    for (a, mut p, mut anim) in &mut actors {
        let m = &mut s.all[a.0];
        if let Some(l) = s.lost[a.0] {
            let k = t - l;
            let y = 6.5 * k - 11.0 * k * k;
            if y > SEA {
                p.translation = Vec3::new(m.at.x, y, m.at.y);
                anim.play(Anim::Tumble);
            } else {
                if m.vel != Vec2::ZERO {
                    m.vel = Vec2::ZERO;
                    splash(&mut kit, Vec3::new(m.at.x, SEA + 0.1, m.at.y));
                }
                // Flota agarrado a lo que puede.
                p.translation = Vec3::new(m.at.x, SEA - 0.75 + 0.07 * (t * 2.0).sin(), m.at.y);
                p.rotation = Quat::IDENTITY;
                anim.play(Anim::Wave);
            }
        } else {
            m.pose(&mut p, &mut anim, 0.0);
            if !live {
                anim.play(Anim::Party);
            } else if m.vel.length() < 0.5 {
                p.rotation = Quat::from_rotation_y(std::f32::consts::PI);
            }
        }
    }
    let alive = s.all.iter().filter(|m| !m.out).count();
    if live && (t >= SECONDS || alive == 0 || (n > 1 && alive == 1)) {
        s.ended = Some(t);
        for m in s.all.iter().filter(|m| !m.out) {
            hooray(&mut kit, Vec3::new(m.at.x, 2.0, m.at.y));
        }
    }
    table.clock(format!("{}", (SECONDS - s.ended.unwrap_or(t)).max(0.0).ceil()));
    for i in 0..n {
        let out = s.all[i].out;
        table.score(i, if out { "Al agua" } else { "En pie" });
        table.joystick(i, if out { "¡Te han arrollado!" } else { "¡Cuélate por los huecos!" }, !out && live, None);
    }
    if let Some(e) = s.ended.filter(|e| t > e + 2.2) {
        (0..n).for_each(|i| table.record(i, s.lost[i].unwrap_or(e)));
        table.run.finish(last_standing(&s.lost));
    }
}

pub fn miniature(kit: &mut Kit, kids: &mut Vec<Entity>) -> (Vec3, Vec3, f32, Color) {
    kids.extend(scenery(kit));
    for r in 0..3 {
        for k in (0..LANES).filter(|k| !(3 + r..5 + r).contains(k)) {
            kids.push(kit.toy(penguin([hex(0xff5a6a), hex(0x3aa0ff), hex(0xffc93a)][k % 3]), put(lane_x(k), 0.08 * (k % 2) as f32, -0.6 - r as f32 * 2.6, 0.0, 1.15).with_rotation(Quat::from_rotation_z(if k % 2 == 0 { 0.16 } else { -0.16 }))));
        }
    }
    for (i, (x, z)) in [(-0.4, 2.2), (1.5, 2.9)].into_iter().enumerate() {
        kids.push(kit.avatar_playing(&dressed(i, [0, 5][i]), put(x, 0.0, z, [0.3, -0.4][i], 0.85), Anim::Run, i as f32 * 0.4));
    }
    (Vec3::new(1.2, 3.8, 8.6), Vec3::new(0.0, 0.9, 0.0), 0.62, hex(0x7ac0f0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn there_is_always_a_way_through() {
        for k in 0..2000 {
            let t = k as f32 * 0.016;
            let row = wave(t, |n| rand::random_range(0..n));
            assert!(row.windows(2).any(|w| !w[0] && !w[1]), "{row:?}");
            assert!(row.iter().any(|x| *x));
        }
    }

    #[test]
    fn waves_come_faster_but_can_be_dodged() {
        assert!(pace(30.0).0 > pace(0.0).0 && pace(30.0).1 < pace(0.0).1);
        // Entre que se ve la manada y llega, da tiempo a cruzar medio puente.
        let (speed, _) = pace(SECONDS);
        assert!((FAR - START) / speed * RUN > LANES as f32 * W / 2.0);
    }
}
