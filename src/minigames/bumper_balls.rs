//! Bolas chocadoras: cada cual en su bola, sobre una isla de hielo rodeada de mar.

use super::decor::*;
use super::shared::*;
use super::table::*;
use super::*;
use crate::avatar::{Anim, AvatarAnim};
use crate::booth::dressed;
use crate::network::Pad;
use crate::props;
use crate::textures::Tex;

/// Radio de la isla y de las bolas.
const RIM: f32 = 6.4;
const R: f32 = 0.66;
const PUSH: f32 = 12.0;
/// Pasado este tiempo se para, aunque queden varios.
const LIMIT: f32 = 55.0;
const SEA: f32 = -1.7;

/// Cuánto frena el hielo: cada vez menos.
fn drag(t: f32) -> f32 {
    1.7 - 1.15 * (t / 40.0).min(1.0)
}

/// Un instante de física. Devuelve quién se ha golpeado (con su fuerza) y quién se ha caído.
fn step(balls: &mut [Mover], sticks: &[Vec2], t: f32, dt: f32) -> (Vec<(usize, usize, f32)>, Vec<usize>) {
    for (b, stick) in balls.iter_mut().zip(sticks).filter(|b| !b.0.out) {
        b.vel += stick.clamp_length_max(1.0) * PUSH * dt;
        b.vel *= (-drag(t) * dt).exp();
        b.at += b.vel * dt;
    }
    let mut hits = vec![];
    for i in 1..balls.len() {
        let (head, tail) = balls.split_at_mut(i);
        let b = &mut tail[0];
        for (j, a) in head.iter_mut().enumerate() {
            let d = b.at - a.at;
            let far = d.length();
            if a.out || b.out || far >= 2.0 * R {
                continue;
            }
            let out = if far > 1e-3 { d / far } else { Vec2::X };
            let gap = (2.0 * R - far) / 2.0;
            a.at -= out * gap;
            b.at += out * gap;
            let into = (b.vel - a.vel).dot(out);
            if into < 0.0 {
                // Rebote elástico, con un poco más de alegría que el de verdad.
                a.vel += out * into * 1.12;
                b.vel -= out * into * 1.12;
                hits.push((i, j, -into));
            }
        }
    }
    let mut fell = vec![];
    for (i, b) in balls.iter_mut().enumerate() {
        if !b.out && b.at.length() > RIM + 0.15 {
            b.out = true;
            fell.push(i);
        }
    }
    (hits, fell)
}

/// La CPU: vuelve al centro si está cerca del borde; si no, embiste al rival más expuesto.
fn think(balls: &[Mover], i: usize, t: f32, level: Difficulty) -> Vec2 {
    let me = &balls[i];
    let soon = me.at + me.vel * by_level(level, [0.25, 0.45, 0.62]);
    if soon.length() > RIM - by_level(level, [0.9, 1.3, 1.6]) {
        return -me.at.normalize_or_zero();
    }
    let prey = balls.iter().enumerate().filter(|(j, b)| *j != i && !b.out).min_by(|a, b| {
        let k = |m: &Mover| m.at.distance(me.at) - 0.6 * m.at.length();
        k(a.1).total_cmp(&k(b.1))
    });
    let wobble = Vec2::from_angle(t * 1.7 + i as f32 * 2.1) * by_level(level, [0.7, 0.35, 0.15]);
    let Some((_, p)) = prey else { return -me.at * 0.3 };
    // Se coloca por dentro para empujar hacia fuera.
    let behind = p.at - p.at.normalize_or(Vec2::X) * 0.5 + p.vel * by_level(level, [0.0, 0.2, 0.35]);
    (behind - me.at).normalize_or_zero() * by_level(level, [0.62, 0.82, 1.0]) + wobble
}

#[derive(Resource)]
struct Ice {
    balls: Vec<Mover>,
    shells: Vec<Entity>,
    lost: Vec<Option<f32>>,
    quiet: f32,
    ended: Option<f32>,
}

pub fn plugin(app: &mut App) {
    install(app, MinigameId::BumperBalls, setup, play);
}

fn scenery(kit: &mut Kit) -> Vec<Entity> {
    let set = kit.scenery("bumper_balls", 0, || {
        let mut g = Geo::new();
        // La isla: hielo pulido, reborde de nieve y roca por debajo.
        g.tex(Tex::Ice).disc(Vec3::ZERO, RIM, hex(0xd8f1ff));
        for (r, c) in [(1.6, hex(0x9fd8f5)), (3.6, hex(0xb8e4fa)), (5.0, hex(0x9fd8f5))] {
            g.tex(Tex::Ice).lathe(Vec3::Y * 0.006, &[(r + 0.09, 0.0), (r - 0.09, 0.0)], 56, c);
        }
        g.tex(Tex::Ice).prism(&star_outline(6, 1.1, 0.5), 0.012, Transform::from_xyz(0.0, 0.006, 0.0).with_rotation(Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2)), hex(0xf4fbff));
        g.tex(Tex::Rock).surface(64, 12, true, |u, v| {
            let a = -u * std::f32::consts::TAU;
            let r = RIM + 0.28 - (1.0 - v) * 0.9 + (1.0 - v) * (0.35 * (a * 7.0).sin() + 0.22 * (a * 13.0).cos()) * v.sqrt();
            Vec3::new(a.cos() * r, (v - 1.0) * 2.6 - 0.03, a.sin() * r)
        }, |p, _| if p.y > -0.35 { Color::WHITE } else { mix(hex(0x5d7f9c), hex(0xb9d3e4), ((p.y + 2.6) / 2.3).clamp(0.0, 1.0)) });
        // Franja de aviso y montoncitos de nieve en el canto.
        for k in 0..48 {
            let a = k as f32 / 48.0 * std::f32::consts::TAU;
            let at = Vec3::new(a.cos(), 0.0, a.sin()) * (RIM - 0.12);
            g.tex(Tex::Snow).block_q(at + Vec3::Y * 0.012, Quat::from_rotation_y(-a), Vec3::new(0.12, 0.012, 0.42), if k % 2 == 0 { hex(0xff5a4a) } else { Color::WHITE });
        }
        // Faro sobre un peñasco, a un lado.
        for (x, z, s) in [(-11.5, -7.5, 3.4), (12.5, -8.5, 2.6), (10.8, 3.6, 1.5)] {
            g.append(&props::rock(hex(0x8fa3b5), x), put(x, SEA - 0.3, z, x, s * 1.5));
            g.tex(Tex::Snow).ellipsoid(Vec3::new(x, SEA + s * 0.62, z), Vec3::new(s * 0.62, 0.35, s * 0.6), Color::WHITE);
        }
        g.append(&lighthouse(), put(-11.5, 0.4, -7.5, 0.4, 0.95));
        for (k, (x, z)) in [(12.2, -8.2), (13.1, -7.6), (10.7, 3.7)].into_iter().enumerate() {
            g.append(&penguin(PLAYER_COLORS[k + 4]), put(x, [0.3, 0.1, -0.6][k], z, -0.8, 1.1));
        }
        // Boyas con cuerda alrededor.
        for k in 0..12 {
            let a = (k as f32 + 0.5) / 12.0 * std::f32::consts::TAU;
            let at = Vec3::new(a.cos() * 9.2, SEA + 0.12, a.sin() * 9.2);
            g.tex(Tex::Plain).ellipsoid(at, Vec3::new(0.3, 0.26, 0.3), if k % 2 == 0 { hex(0xff6a4a) } else { Color::WHITE });
            g.tex(Tex::Wood).capsule(at, at + Vec3::Y * 0.7, 0.04, 0.03, CREAM);
            g.tex(Tex::Cloth).prism(&[Vec2::new(0.0, 0.0), Vec2::new(0.0, -0.26), Vec2::new(0.4, -0.13)], 0.03, Transform::from_translation(at + Vec3::Y * 0.7), PLAYER_COLORS[k % 8]);
        }
        g
    });
    let mut kids = vec![set, water(kit, SEA, Vec2::new(120.0, 110.0), 3.0)];
    // Témpanos con pingüinos que no se pierden un golpe.
    for k in 0..11usize {
        let a = 2.95 + 3.52 * k as f32 / 10.0;
        let r = 9.9 + 0.8 * dice(k + 2);
        let at = Vec3::new(a.cos() * r * 1.12, SEA + 0.05, a.sin() * r);
        let mut f = Geo::new();
        f.tex(Tex::Snow).surface(18, 5, true, |u, v| { let a = -u * std::f32::consts::TAU; let r = (1.5 + 0.16 * (a * 3.0 + k as f32).sin()) * (1.0 - v).sqrt(); Vec3::new(a.cos() * r, 0.1 + 0.22 * v.min(0.4) / 0.4, a.sin() * r) }, |_, _| Color::WHITE);
        f.tex(Tex::Ice).lathe(Vec3::Y * -0.4, &[(1.2, 0.0), (1.5, 0.5)], 18, hex(0x9fd8f5));
        for j in 0..2 + k % 2 {
            f.append(&penguin(PLAYER_COLORS[(k * 3 + j) % 8]), put(-0.75 + 0.75 * j as f32, 0.3, 0.3 * (j % 2) as f32, 0.2 * j as f32, 0.95));
        }
        let e = kit.toy(f, Transform::from_translation(at).with_rotation(Quat::from_rotation_y((-at.x).atan2(-at.z))));
        kit.commands.entity(e).insert(Bob { base: at, amp: 0.09, speed: 1.3, phase: k as f32 * 1.1 });
        kids.push(e);
    }
    kids.extend(flurry(kit, 70, Color::WHITE, Vec3::new(13.0, 8.0, 9.0), 0.8, 0.05));
    for k in 0..13usize {
        let a = 3.5 + 2.6 * (k as f32 / 12.0) - if k % 2 == 0 { 0.0 } else { 0.1 };
        let at = Vec3::new(a.cos() * (17.0 + 14.0 * dice(k)), SEA, a.sin() * (17.0 + 16.0 * dice(k + 3)));
        let e = kit.toy(iceberg(k), Transform::from_translation(at).with_scale(Vec3::splat(1.4 + 2.6 * dice(k + 9))));
        kit.commands.entity(e).insert(Bob { base: at, amp: 0.14, speed: 0.8, phase: k as f32 });
        kids.push(e);
    }
    for k in 0..6usize {
        let dir = if k % 2 == 0 { 1.0 } else { -1.0 };
        let e = kit.toy(gull(), put(-14.0 + 5.0 * k as f32, 5.5 + 2.0 * dice(k), -9.0 - 5.0 * dice(k + 4), if dir > 0.0 { 0.0 } else { std::f32::consts::PI }, 1.2));
        kit.commands.entity(e).insert(Cross { velocity: Vec3::X * dir * (1.6 + dice(k)), limit: 24.0 });
        kids.push(e);
    }
    kids.extend(crate::sky::spawn(kit, hex(0xd4ecff), hex(0x3f86e0)));
    kids
}

fn setup(mut kit: Kit, session: Res<Session>, mut rig: ResMut<CameraRig>) {
    let root = scene_root(&mut kit);
    let n = session.len();
    let mut kids = scenery(&mut kit);
    let mut shells = vec![];
    let balls: Vec<Mover> = ring(n, 3.9).into_iter().map(|p| Mover { face: (-p.x).atan2(-p.y), ..Mover::new(p) }).collect();
    for (i, b) in balls.iter().enumerate() {
        let e = shell(&mut kit, PLAYER_COLORS[i], R, xyz(b.at.x, R, b.at.y));
        name_over(&mut kit, e, i, &session, 1.0);
        shells.push(e);
        kids.push(e);
        kids.push(player(&mut kit, &session, i, put(b.at.x, 0.06, b.at.y, b.face, 0.6), Anim::Idle));
    }
    kit.adopt(root, &kids);
    premiere(&mut kit, &mut rig, &[(Vec3::new(-8.5, 1.2, 9.0), Vec3::new(1.0, 0.6, -2.0), 0.72), (Vec3::new(-2.0, 3.6, 11.5), Vec3::new(0.0, 0.2, -1.0), 0.68)], (Vec3::new(0.0, 9.6, 14.3), Vec3::new(0.0, -0.6, 0.95), 0.62));
    kit.commands.insert_resource(Ice { balls, shells, lost: vec![None; n], quiet: 0.0, ended: None });
}

fn play(mut kit: Kit, mut table: Table, mut s: ResMut<Ice>, mut actors: Query<(&Actor, &mut Transform, &mut AvatarAnim)>, mut tf: Query<&mut Transform, Without<Actor>>) {
    let s = &mut *s;
    let (n, t, dt, level) = (table.n(), table.t(), table.dt(), table.level());
    s.quiet -= dt;
    let sticks: Vec<Vec2> = (0..n).map(|i| if s.ended.is_some() { Vec2::ZERO } else if table.bot(i) { think(&s.balls, i, t, level) } else { table.stick(i) }).collect();
    for _ in 0..4 {
        let (hits, fell) = step(&mut s.balls, &sticks, t, dt / 4.0);
        for (a, b, power) in hits.into_iter().filter(|h| h.2 > 1.6) {
            let mid = (s.balls[a].at + s.balls[b].at) / 2.0;
            burst(&mut kit, Vec3::new(mid.x, R, mid.y), Color::WHITE, 7, 0.09, 1.2 + power * 0.4);
            if s.quiet <= 0.0 {
                sfx(&mut kit.commands, Sfx::Bonk);
                s.quiet = 0.12;
            }
            jolt(&mut kit, a);
            jolt(&mut kit, b);
            table.rig.shake = table.rig.shake.max(0.02 * power);
        }
        for i in fell {
            s.lost[i] = Some(t);
            pop_text(&mut kit, Vec3::new(s.balls[i].at.x, 1.4, s.balls[i].at.y), "¡Al agua!", 34.0, accent(i), 1.3);
            sfx(&mut kit.commands, Sfx::Bad);
        }
    }
    for (a, mut at, mut anim) in &mut actors {
        let b = &mut s.balls[a.0];
        let Ok(mut ball) = tf.get_mut(s.shells[a.0]) else { continue };
        if b.out {
            // Cae rodando y se queda flotando.
            b.at += b.vel * dt;
            let y = ball.translation.y;
            let floating = SEA + 0.25 + 0.08 * (t * 2.0 + a.0 as f32).sin();
            let next = if s.lost[a.0].is_some_and(|l| t - l > 0.8) { floating } else { y - 6.0 * dt * (0.3 + s.lost[a.0].map_or(0.0, |l| t - l) * 2.4) };
            if y > SEA + 0.25 && next <= SEA + 0.25 {
                splash(&mut kit, Vec3::new(b.at.x, SEA + 0.2, b.at.y));
            }
            b.vel *= (-1.6 * dt).exp();
            ball.translation = Vec3::new(b.at.x, next.max(floating), b.at.y);
            anim.play(Anim::Shock);
        } else {
            ball.translation = Vec3::new(b.at.x, R, b.at.y);
            if b.vel.length() > 0.5 {
                b.face = turn_to(b.face, b.vel.x.atan2(b.vel.y), 8.0 * dt);
                anim.play(Anim::Run);
            } else {
                anim.play(if s.ended.is_some() { Anim::Party } else { Anim::Idle });
            }
        }
        let roll = Vec3::new(b.vel.y, 0.0, -b.vel.x) * dt / R;
        ball.rotation = Quat::from_scaled_axis(roll) * ball.rotation;
        at.translation = ball.translation - Vec3::Y * (R - 0.06);
        at.rotation = Quat::from_rotation_y(b.face);
    }
    table.clock(if t < 12.0 { "¡Tira a los demás al agua!" } else if t < 26.0 { "El hielo resbala más…" } else { "¡Pura pista de patinaje!" });
    for i in 0..n {
        let on = !s.balls[i].out && s.ended.is_none();
        table.score(i, if s.balls[i].out { "Al agua" } else { "En pie" });
        table.pad(i, if on { "¡Embiste y no te caigas!" } else if s.balls[i].out { "Has caído al agua" } else { "¡Ganaste!" }, on, Pad::Tilt { flat: false });
    }
    let alive = s.balls.iter().filter(|b| !b.out).count();
    if s.ended.is_none() && (alive <= 1 || t > LIMIT) {
        s.ended = Some(t);
        for i in (0..n).filter(|i| !s.balls[*i].out) {
            hooray(&mut kit, Vec3::new(s.balls[i].at.x, 1.8, s.balls[i].at.y));
        }
    }
    if s.ended.is_some() {
        let kings: Vec<Vec3> = s.balls.iter().filter(|b| !b.out).map(|b| Vec3::new(b.at.x, -0.2, b.at.y)).collect();
        gather(&mut table.rig, &kings, Vec3::new(0.0, 0.42, 1.0), 5.6);
    }
    if s.ended.is_some_and(|e| t > e + 2.0) {
        (0..n).for_each(|i| table.record(i, s.lost[i].unwrap_or(s.ended.unwrap_or(t))));
        table.run.finish(last_standing(&s.lost));
    }
}

pub fn miniature(kit: &mut Kit, kids: &mut Vec<Entity>) -> (Vec3, Vec3, f32, Color) {
    kids.extend(scenery(kit));
    for (i, (x, z, yaw)) in [(-0.8, 1.6, 0.9f32), (0.75, 1.9, -0.8), (2.6, -0.6, -1.4), (-2.6, -0.8, 1.2)].into_iter().enumerate() {
        kids.push(shell(kit, PLAYER_COLORS[i], R, xyz(x, R, z).with_rotation(Quat::from_rotation_z(0.4 * i as f32))));
        kids.push(kit.avatar_playing(&dressed(i, [0, 5, 3, 6][i]), put(x, 0.06, z, yaw, 0.6), if i < 2 { Anim::Run } else { Anim::Cheer }, i as f32 * 0.4));
    }
    (Vec3::new(0.6, 4.6, 9.6), Vec3::new(0.0, 0.5, 0.0), 0.62, hex(0x5ab8f0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_crash_passes_the_speed_on() {
        let mut b = vec![Mover { vel: Vec2::X * 5.0, ..Mover::new(Vec2::new(-1.4, 0.0)) }, Mover::new(Vec2::ZERO)];
        let mut hit = false;
        for _ in 0..20 {
            hit |= !step(&mut b, &[Vec2::ZERO; 2], 0.0, 0.01).0.is_empty();
        }
        assert!(hit && b[1].vel.x > 3.5 && b[0].vel.x < 0.5, "{b:?}");
        assert!(drag(0.0) > 2.0 * drag(40.0), "el hielo acaba resbalando más");
    }

    #[test]
    fn only_the_edge_eliminates_and_there_is_always_a_winner() {
        for level in [Difficulty::Easy, Difficulty::Medium, Difficulty::Hard] {
            for n in 2..=8 {
                let mut b: Vec<_> = ring(n, 3.9).into_iter().map(Mover::new).collect();
                let mut t = 0.0;
                while t < LIMIT && b.iter().filter(|b| !b.out).count() > 1 {
                    let sticks: Vec<_> = (0..n).map(|i| think(&b, i, t, level)).collect();
                    for i in step(&mut b, &sticks, t, 0.02).1 {
                        assert!(b[i].at.length() > RIM);
                    }
                    t += 0.02;
                }
                assert!(b.iter().any(|b| !b.out) || t < LIMIT);
            }
        }
    }
}
