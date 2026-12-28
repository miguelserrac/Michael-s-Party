//! Lucha de focos: un único haz de luz y demasiadas estrellas.

use super::decor::*;
use super::shared::*;
use super::table::*;
use super::*;
use crate::avatar::{Anim, AvatarAnim};
use crate::booth::dressed;
use crate::textures::Tex;

const SECONDS: f32 = 30.0;
/// Medio escenario.
const HALF: Vec2 = Vec2::new(6.8, 3.7);
/// Puntos por segundo bajo la luz.
const RATE: f32 = 10.0;
const REACH: f32 = 1.35;
const REST: f32 = 1.1;

/// Radio de la luz: se va cerrando y, con mucha gente, empieza más ancha.
fn radius(t: f32, n: usize) -> f32 {
    1.55 + 0.07 * n as f32 - 0.45 * (t / SECONDS).min(1.0)
}

/// El foco: va de un punto a otro a ratos despacio y a ratos a toda prisa.
#[derive(Clone, Debug)]
struct Light {
    at: Vec2,
    goal: Vec2,
    speed: f32,
    wait: f32,
}

impl Light {
    fn new() -> Self {
        Self { at: Vec2::ZERO, goal: Vec2::ZERO, speed: 1.5, wait: 0.8 }
    }

    /// `dice` da un número entre 0 y 1.
    fn step(&mut self, t: f32, dt: f32, mut dice: impl FnMut() -> f32) {
        if self.wait > 0.0 {
            self.wait -= dt;
            return;
        }
        let d = self.goal - self.at;
        let go = self.speed * dt;
        if d.length() > go {
            self.at += d.normalize() * go;
            return;
        }
        self.at = self.goal;
        let room = HALF - 1.0;
        self.goal = Vec2::new((dice() * 2.0 - 1.0) * room.x, (dice() * 2.0 - 1.0) * room.y);
        // Cambia de ritmo, y cada vez con más nervio.
        self.speed = 1.3 + dice() * (2.2 + 0.07 * t);
        self.wait = if dice() < 0.35 { 0.5 + dice() } else { 0.0 };
    }
}

#[derive(Resource)]
struct Show {
    all: Vec<Mover>,
    points: Vec<f32>,
    light: Light,
    beam: Entity,
    pool: Entity,
    lamp: Entity,
    nerve: Vec<f32>,
    ended: bool,
}

pub fn plugin(app: &mut App) {
    install(app, MinigameId::SpotlightFight, setup, play);
}

fn scenery(kit: &mut Kit) -> Vec<Entity> {
    let mut g = Geo::new();
    // Tarima de tablas, canto dorado y candilejas.
    for k in 0..19 {
        let x = -8.55 + k as f32 * 0.95;
        g.tex(Tex::Wood).block(Vec3::new(x, -0.1, -0.2), Vec3::new(0.465, 0.1, 5.0), mix(hex(0xa06a42), hex(0xc58c5a), dice(k)));
    }
    g.tex(Tex::Wood).rounded_box(Vec3::new(0.0, -0.75, 4.75), Vec3::new(9.2, 0.72, 0.14), 0.06, hex(0x7a3a2a));
    for k in 0..15 {
        let x = -8.4 + k as f32 * 1.2;
        g.tex(Tex::Plain).ball(Vec3::new(x, -0.62, 4.9), 0.13, GOLD);
        g.tex(Tex::Metal).lathe(Vec3::new(x, 0.0, 4.55), &[(0.2, 0.0), (0.2, 0.08), (0.14, 0.2), (0.0, 0.2)], 14, hex(0xc99a3a));
        g.tex(Tex::Lamp).ball(Vec3::new(x, 0.16, 4.5), 0.09, hex(0xffe9b0));
    }
    // Telones: el del fondo, los laterales recogidos y la bambalina.
    g.append(&curtain(19.0, 9.0, hex(0xb3222f)), xyz(0.0, -0.1, -5.4));
    for s in [-1.0f32, 1.0] {
        for (z, w) in [(-3.4f32, 2.6f32), (-0.6, 2.4), (2.4, 2.2)] {
            g.append(&curtain(w, 8.6, hex(0xd0313f)), put(s * (9.6 + 0.35 * z.abs() * 0.3), -0.1, z, -s * 0.5, 1.0));
            g.tex(Tex::Cloth).torus_oriented(Vec3::new(s * 9.5, 2.6, z), Quat::IDENTITY, 0.62, 0.07, GOLD);
        }
        g.append(&column(9.0, 0.62, hex(0xf0d8a8)), xyz(s * 11.0, -0.8, 4.3));
    }
    g.append(&curtain(23.0, 1.9, hex(0xd0313f)), xyz(0.0, 7.4, 2.6));
    for k in 0..12 {
        g.tex(Tex::Plain).ball(Vec3::new(-10.5 + k as f32 * 1.9, 7.3, 2.75), 0.17, GOLD);
    }
    // Barra de focos y bobinas de atrezo.
    g.tex(Tex::Metal).capsule(Vec3::new(-9.0, 7.0, -2.0), Vec3::new(9.0, 7.0, -2.0), 0.07, 0.07, COAL);
    for (k, x) in [-7.2, -4.4, 4.4, 7.2].into_iter().enumerate() {
        g.append(&spotlight(four(k)), put(x, 6.9, -2.0, 0.0, 1.0));
    }
    for (k, (x, z)) in [(-8.0, -4.4), (8.0, -4.4)].into_iter().enumerate() {
        g.append(&crate_box(1.1, Some(four(k + 1))), put(x, 0.0, z, 0.3, 1.0));
        g.append(&star(0.7, GOLD), put(x * 0.86, 5.6, -5.0, 0.0, 1.0));
    }
    // Patio de butacas, a oscuras.
    for r in 0..2 {
        for k in 0..15 {
            let (x, z) = (-9.1 + k as f32 * 1.3 + 0.6 * r as f32, 7.4 + r as f32 * 1.3);
            g.tex(Tex::Velvet).rounded_box(Vec3::new(x, -1.7, z), Vec3::new(0.5, 0.6, 0.16), 0.14, hex(0x8a2230));
        }
    }
    g.tex(Tex::Velvet).disc(Vec3::Y * -2.6, 60.0, hex(0x3a1a2e));
    let mut kids = vec![kit.toy(g, Transform::IDENTITY)];
    let m = light_material(kit);
    for (k, x) in [-7.2f32, -4.4, 4.4, 7.2].into_iter().enumerate() {
        let e = kit.geo(beam(darken(four(k), 0.45), 8.0, 1.2), &m, xyz(x, 6.6, -2.4));
        kit.commands.entity(e).insert((NotShadowCaster, Sway { base: Quat::from_rotation_x(0.2), axis: Vec3::Z, amp: 0.22, speed: 0.6, phase: k as f32 }));
        kids.push(e);
    }
    kids.push(crate::sky::dome(kit, hex(0x2a1430), hex(0x120a1e)));
    kids.extend(flurry(kit, 60, hex(0xffe6b8), Vec3::new(9.0, 7.0, 4.5), 0.12, 0.025));
    kids
}

/// El haz, el charco de luz en el suelo y la bombilla que ilumina a quien está dentro.
fn limelight(kit: &mut Kit, at: Vec2, r: f32) -> [Entity; 3] {
    let m = light_material(kit);
    let b = kit.geo(beam(hex(0xffefc0), 8.0, 1.0), &m, xyz(at.x, 8.0, at.y).with_scale(Vec3::new(r, 1.0, r)));
    let mut g = Geo::new();
    g.disc(Vec3::Y * 0.02, 1.0, hex(0x5a4c2e)).lathe(Vec3::Y * 0.03, &[(1.0, 0.0), (0.94, 0.0)], 40, hex(0xffe9a8));
    let pool = kit.geo(g, &m, xyz(at.x, 0.0, at.y).with_scale(Vec3::new(r, 1.0, r)));
    for e in [b, pool] {
        kit.commands.entity(e).insert(NotShadowCaster);
    }
    let l = kit
        .commands
        .spawn((SpotLight { color: hex(0xfff0cc), intensity: 9_000_000.0, range: 16.0, outer_angle: 0.24, inner_angle: 0.17, shadows_enabled: false, ..default() }, xyz(at.x, 9.0, at.y).looking_to(Vec3::NEG_Y, Vec3::Z)))
        .id();
    [b, pool, l]
}

fn setup(mut kit: Kit, session: Res<Session>, lobby: Res<Lobby>, mut rig: ResMut<CameraRig>) {
    let root = scene_root(&mut kit);
    let n = session.len();
    let mut kids = scenery(&mut kit);
    let all: Vec<Mover> = ring(n, 2.9).into_iter().map(|p| Mover { face: (-p.x).atan2(-p.y), ..Mover::new(Vec2::new(p.x * 1.4, p.y)) }).collect();
    for (i, m) in all.iter().enumerate() {
        let e = player(&mut kit, &session, i, put(m.at.x, 0.0, m.at.y, m.face, 0.85), Anim::Idle);
        name_over(&mut kit, e, i, &session, 2.2);
        kids.push(e);
    }
    let [beam, pool, lamp] = limelight(&mut kit, Vec2::ZERO, radius(0.0, n));
    kids.extend([beam, pool, lamp]);
    kit.adopt(root, &kids);
    rig.cut_to(Vec3::new(0.0, 8.0, 13.2), Vec3::new(0.0, 0.9, 0.0), 0.62);
    let level = lobby.difficulty;
    kit.commands.insert_resource(Show {
        all,
        points: vec![0.0; n],
        light: Light::new(),
        beam,
        pool,
        lamp,
        nerve: (0..n).map(|_| by_level(level, [0.55, 0.78, 0.96]) * gauss(1.0, 0.05)).collect(),
        ended: false,
    });
}

fn play(mut kit: Kit, mut table: Table, mut s: ResMut<Show>, mut actors: Query<(&Actor, &mut Transform, &mut AvatarAnim)>, mut tf: Query<&mut Transform, Without<Actor>>) {
    let s = &mut *s;
    let (n, t, dt, level) = (table.n(), table.t(), table.dt(), table.level());
    let r = radius(t, n);
    let live = t < SECONDS;
    if live {
        s.light.step(t, dt, rand::random);
    }
    let mut pushes = table.pressed();
    for i in 0..n {
        let stick = if !live {
            Vec2::ZERO
        } else if table.bot(i) {
            // Va a la luz, con su sitio propio para no apelotonarse, y empuja cuando estorban.
            let near = s.all.iter().enumerate().any(|(j, m)| j != i && m.at.distance(s.all[i].at) < REACH * 0.85);
            if near && s.all[i].wait <= 0.0 && rand::random::<f32>() < by_level(level, [0.8, 2.0, 4.0]) * dt {
                pushes.push(i);
            }
            let spot = s.light.at + (s.light.goal - s.light.at).clamp_length_max(1.0) * by_level(level, [0.0, 0.3, 0.6]) + Vec2::from_angle(i as f32 * 2.4 + t * 0.5) * r * 0.35;
            seek(s.all[i].at, spot) * s.nerve[i]
        } else {
            table.stick(i)
        };
        s.all[i].drive(stick, 4.7, 9.0, dt);
        s.all[i].at = s.all[i].at.clamp(-HALF, HALF);
    }
    for i in pushes {
        if !live {
            break;
        }
        if let Some(hit) = shove(&mut s.all, i, REACH, 8.5, REST) {
            let at = s.all[i].at;
            sfx(&mut kit.commands, if hit.is_empty() { Sfx::Whoosh } else { Sfx::Bonk });
            burst(&mut kit, Vec3::new(at.x, 0.8, at.y), accent(i), 10, 0.09, 3.0);
            hit.into_iter().for_each(|j| jolt(&mut kit, j));
        }
    }
    jostle(&mut s.all, 0.36);
    for i in 0..n {
        if live && s.all[i].at.distance(s.light.at) < r {
            s.points[i] += RATE * dt;
        }
    }
    let at = s.light.at;
    for (e, y) in [(s.beam, 8.0), (s.pool, 0.0)] {
        if let Ok(mut p) = tf.get_mut(e) {
            *p = xyz(at.x, y, at.y).with_scale(Vec3::new(r, 1.0, r));
        }
    }
    if let Ok(mut p) = tf.get_mut(s.lamp) {
        p.translation = Vec3::new(at.x, 9.0, at.y);
    }
    for (a, mut p, mut anim) in &mut actors {
        let m = &s.all[a.0];
        m.pose(&mut p, &mut anim, 0.0);
        if m.wait > REST - 0.25 {
            anim.play(Anim::Aim);
        } else if m.vel.length() < 0.5 && m.stun <= 0.0 && m.at.distance(at) < r {
            anim.play(Anim::Strike((a.0 % 4) as u8));
        }
    }
    table.clock(format!("{}", (SECONDS - t).max(0.0).ceil()));
    for i in 0..n {
        let lit = s.all[i].at.distance(at) < r;
        table.score(i, format!("{}", s.points[i] as u32));
        table.joystick(i, if lit { "¡Estás brillando! No te muevas de la luz" } else { "¡Corre hacia el foco!" }, live, Some(("¡EMPUJA!", s.all[i].wait <= 0.0)));
    }
    if !live && !s.ended {
        s.ended = true;
        let best = (0..n).max_by(|a, b| s.points[*a].total_cmp(&s.points[*b])).unwrap_or(0);
        hooray(&mut kit, Vec3::new(s.all[best].at.x, 2.0, s.all[best].at.y));
    }
    if t > SECONDS + 1.6 {
        let pts: Vec<i32> = s.points.iter().map(|p| *p as i32).collect();
        (0..n).for_each(|i| table.record(i, pts[i] as f32));
        let place = places(&pts.iter().map(|p| -p).collect::<Vec<_>>());
        table.run.finish((0..n).map(|i| Outcome { place: place[i], detail: format!("{} puntos", pts[i]) }).collect());
    }
}

pub fn miniature(kit: &mut Kit, kids: &mut Vec<Entity>) -> (Vec3, Vec3, f32, Color) {
    kids.extend(scenery(kit));
    kids.extend(limelight(kit, Vec2::new(0.0, 1.6), 1.7));
    for (i, (x, z, yaw)) in [(0.0, 1.7, 0.0f32), (-1.7, 1.2, 1.4), (2.1, 1.6, -1.2)].into_iter().enumerate() {
        kids.push(kit.avatar_playing(&dressed(i, [0, 5, 6][i]), put(x, 0.0, z, yaw, 1.0), [Anim::Strike(0), Anim::Aim, Anim::Run][i], i as f32 * 0.5));
    }
    (Vec3::new(0.0, 3.4, 10.4), Vec3::new(0.0, 1.7, 0.0), 0.62, hex(0x5a1a2e))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_light_never_leaves_the_stage() {
        let mut l = Light::new();
        let mut far = 0.0f32;
        for k in 0..3000 {
            let before = l.at;
            l.step(k as f32 * 0.02, 0.02, rand::random);
            assert!(l.at.abs().cmple(HALF).all());
            assert!(l.at.distance(before) < 0.2, "se mueve sin saltos");
            far += l.at.distance(before);
        }
        assert!(far > 60.0, "no para quieta: {far}");
        assert!(radius(30.0, 8) < radius(0.0, 8) && radius(30.0, 1) > 1.0);
    }
}
