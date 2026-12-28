//! Tira y afloja colosal: un robot gigante, una cuerda gorda y un foso de barro.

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

const LIMIT: f32 = 32.0;
/// Tirones de ventaja que hacen falta para ganar.
const REACH: f32 = 26.0;
/// Lo que se mueve la cuerda, en metros, al perder del todo.
const SLIDE: f32 = 3.4;
const DECK: f32 = 0.0;

/// La cuerda, sin escena. Positivo: va ganando el robot.
#[derive(Clone, Debug, Default)]
struct Tug {
    lead: f32,
}

impl Tug {
    /// Un tirón. El grupo suma siempre lo mismo que el robot, sean uno o siete.
    fn pull(&mut self, robot: bool, group: usize, t: f32) {
        // Las manos se cansan y el barro resbala: cada vez cunde más.
        let k = 1.0 + t / 14.0;
        self.lead += if robot { k } else { -k / group as f32 };
    }

    fn place(&self) -> f32 {
        (self.lead / REACH).clamp(-1.0, 1.0)
    }

    /// `Some(true)`: gana el robot.
    fn winner(&self, t: f32) -> Option<bool> {
        if self.lead.abs() >= REACH || t >= LIMIT { Some(self.lead > 0.0) } else { None }
    }
}

#[derive(Resource)]
struct Bridge {
    tug: Tug,
    solo: usize,
    group: Vec<usize>,
    bots: Vec<Tapper>,
    taps: Vec<u32>,
    /// Cuerda y robot se mueven a la vez.
    rope: Entity,
    robot: Entity,
    legs: [Entity; 2],
    shown: f32,
    strain: f32,
    ended: Option<(f32, bool)>,
}

pub fn plugin(app: &mut App) {
    install(app, MinigameId::ColossalTug, setup, play);
}

/// Cuerpo del robot, mirando hacia +X, con asiento para su piloto.
fn robot_body(c: Color) -> Geo {
    let steel = hex(0xb9c2d6);
    let mut g = Geo::new();
    g.tex(Tex::Metal);
    g.rounded_box(Vec3::new(0.0, 2.6, 0.0), Vec3::new(0.95, 1.0, 1.15), 0.28, c);
    g.rounded_box(Vec3::new(0.0, 1.5, 0.0), Vec3::new(0.7, 0.3, 0.8), 0.14, steel);
    // Pecho con mandos y caldera a la espalda.
    g.rounded_box(Vec3::new(0.93, 2.6, 0.0), Vec3::new(0.08, 0.6, 0.72), 0.06, hex(0x4a5270));
    for (y, z, col) in [(2.9f32, -0.4f32, hex(0xff5f6d)), (2.9, 0.0, hex(0xffd23f)), (2.9, 0.4, hex(0x5fd97a))] {
        g.tex(Tex::Lamp).ball(Vec3::new(1.02, y, z), 0.12, col);
    }
    g.tex(Tex::Metal);
    for k in 0..4 {
        g.block(Vec3::new(1.02, 2.2 + k as f32 * 0.13, 0.0), Vec3::new(0.02, 0.03, 0.5), steel);
    }
    g.cylinder(Vec3::new(-1.15, 1.9, 0.0), 0.5, 1.5, 0.1, hex(0xd9824a));
    for z in [-0.3f32, 0.3] {
        g.lathe(Vec3::new(-1.15, 3.3, z), &[(0.12, 0.0), (0.12, 0.8), (0.18, 0.9), (0.12, 0.92)], 14, hex(0x5a6078));
    }
    // Cabeza con ojos de faro y antena; detrás, la cabina abierta.
    g.rounded_box(Vec3::new(0.55, 4.0, 0.0), Vec3::new(0.45, 0.42, 0.62), 0.16, steel);
    for z in [-0.27f32, 0.27] {
        g.tex(Tex::Metal).torus_oriented(Vec3::new(1.02, 4.05, z), Quat::from_rotation_z(std::f32::consts::FRAC_PI_2), 0.17, 0.05, hex(0x4a5270));
        g.tex(Tex::Lamp).ball(Vec3::new(0.96, 4.05, z), 0.15, hex(0xfff2a8));
    }
    g.tex(Tex::Metal).rounded_box(Vec3::new(1.0, 3.74, 0.0), Vec3::new(0.05, 0.05, 0.3), 0.03, hex(0x4a5270));
    g.capsule(Vec3::new(0.55, 4.4, 0.0), Vec3::new(0.55, 4.75, 0.0), 0.03, 0.03, steel).tex(Tex::Lamp).ball(Vec3::new(0.55, 4.82, 0.0), 0.1, hex(0xff5f6d));
    g.tex(Tex::Metal).rounded_box(Vec3::new(-0.42, 3.62, 0.0), Vec3::new(0.5, 0.12, 0.62), 0.08, hex(0x4a5270));
    // Brazos largos hasta la cuerda.
    for z in [-1.0f32, 1.0] {
        g.ball(Vec3::new(0.1, 3.1, z * 1.25), 0.36, steel);
        g.tube(&[Vec3::new(0.1, 3.1, z * 1.3), Vec3::new(0.9, 2.3, z * 1.25), Vec3::new(1.9, 1.5, z * 0.32)], 0.2, hex(0x8f99b4));
        g.ball(Vec3::new(1.95, 1.48, z * 0.26), 0.33, c);
    }
    g
}

fn robot_leg(c: Color) -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Metal).ball(Vec3::ZERO, 0.3, hex(0xb9c2d6)).capsule(Vec3::ZERO, Vec3::Y * -1.0, 0.2, 0.22, hex(0x8f99b4)).rounded_box(Vec3::new(0.16, -1.2, 0.0), Vec3::new(0.5, 0.2, 0.34), 0.1, c);
    g
}

fn rope() -> Geo {
    let mut g = Geo::new();
    let line: Vec<Vec3> = (0..=30).map(|k| { let x = -6.6 + k as f32 * 0.46; Vec3::new(x, 1.48 - 0.42 * (1.0 - ((x - 0.3) / 6.9).powi(2)).max(0.0) * 0.5, 0.0) }).collect();
    g.tex(Tex::Cloth).tube(&line, 0.13, hex(0xe2b878));
    for k in 0..46 {
        let x = -6.4 + k as f32 * 0.29;
        let y = 1.48 - 0.21 * (1.0 - ((x - 0.3) / 6.9).powi(2)).max(0.0);
        g.torus_oriented(Vec3::new(x, y, 0.0), Quat::from_rotation_z(1.2), 0.12, 0.035, hex(0xc4934f));
    }
    // Pañuelo del centro.
    g.torus_oriented(Vec3::new(0.0, 1.29, 0.0), Quat::from_rotation_z(std::f32::consts::FRAC_PI_2), 0.16, 0.1, hex(0xf0434c));
    g.prism(&[Vec2::new(-0.2, 0.0), Vec2::new(0.2, 0.0), Vec2::new(0.0, -0.7)], 0.05, xyz(0.0, 1.2, 0.15), hex(0xf0434c));
    g
}

fn scenery(kit: &mut Kit) -> Vec<Entity> {
    let mut g = Geo::new();
    // Dos plataformas de madera y el foso de barro en medio.
    for s in [-1.0f32, 1.0] {
        for k in 0..18 {
            let x = s * (1.95 + 0.25 + k as f32 * 0.5);
            g.tex(Tex::Wood).rounded_box(Vec3::new(x, DECK - 0.1, 0.0), Vec3::new(0.235, 0.1, 2.3), 0.03, mix(hex(0xb57f4c), hex(0xd6a268), dice(k + (s > 0.0) as usize * 30)));
        }
        for z in [-2.1f32, 2.1] {
            g.capsule(Vec3::new(s * 1.9, -0.32, z), Vec3::new(s * 11.2, -0.32, z), 0.17, 0.17, WALNUT);
            for k in 0..4 {
                let x = s * (2.2 + k as f32 * 2.8);
                g.tex(Tex::Bark).capsule(Vec3::new(x, -2.6, z), Vec3::new(x, if z < 0.0 { 1.2 } else { 0.1 }, z), 0.16, 0.14, hex(0x8a5a36));
                if z < 0.0 && k < 3 {
                    let q = s * 2.8;
                    let line: Vec<Vec3> = (0..=8).map(|j| { let u = j as f32 / 8.0; Vec3::new(x + q * u, 1.0 - 0.8 * u * (1.0 - u), z) }).collect();
                    g.tex(Tex::Cloth).tube(&line, 0.05, hex(0xe8cf9a));
                }
            }
        }
        for k in 0..6 {
            g.tex(Tex::Wood).block(Vec3::new(s * 1.98, DECK + 0.01, -1.9 + k as f32 * 0.76), Vec3::new(0.06, 0.02, 0.38), if k % 2 == 0 { hex(0xffd23f) } else { COAL });
        }
    }
    // Barro con burbujas.
    g.tex(Tex::Sand).disc(Vec3::Y * -1.5, 7.5, hex(0x8a5c3a));
    for k in 0..16usize {
        let a = k as f32 * 2.4;
        let r = 5.6 * dice(k).sqrt();
        g.ellipsoid(Vec3::new(a.cos() * r, -1.5, a.sin() * r * 0.8 + 0.5), Vec3::new(0.3 + 0.3 * dice(k + 4), 0.2, 0.3), if k % 2 == 0 { hex(0x9c6c46) } else { hex(0x7a4e30) });
    }
    g.tex(Tex::Grass).surface(56, 10, true, |u, v| {
        let a = -u * std::f32::consts::TAU;
        let d = 6.4 + (1.0 - v) * 70.0;
        let k = ((d - 6.4) / 3.2).min(1.0);
        Vec3::new(a.cos() * d * 1.1, -1.7 + 1.5 * k * k * (3.0 - 2.0 * k) + if d > 14.0 { 0.5 * (a * 6.0).sin() } else { 0.0 }, a.sin() * d - 0.6)
    }, |p, _| if p.y < -1.0 { hex(0xa5814f) } else { mix(hex(0xb0b84e), hex(0x8fae48), 0.5 + 0.5 * (p.x * 0.4).sin()) });
    hills(&mut g, Tex::Grass, -1.0, -30.0, hex(0xc8a050));
    grove(&mut g, 26, 9, [-26.0, 26.0, -24.0, -8.0], 1.5, false, |p| p.y > -9.0 && p.x.abs() < 8.0);
    for (k, x) in [-8.6f32, 8.6].into_iter().enumerate() {
        g.append(&stand(5.0, 3, 11 + k * 40), put(x * 0.72, -0.2, -5.4, 0.0, 1.0));
        g.append(&flag([TEAM[1], hex(0xffb02e)][k], 3.0), put(x, 0.0, -2.6, 0.0, 1.0));
        g.append(&hay(), put(x * 1.24, -0.2, 3.4, 0.4 * k as f32, 1.0));
        g.append(&props::barrel(PLAYER_COLORS[k + 2]), put(x * 1.32, -0.2, 1.6, 0.0, 1.0));
    }
    bunting(&mut g, Vec3::new(-8.6, 3.4, -2.8), Vec3::new(8.6, 3.4, -2.8), 1.0);
    let mut kids = vec![kit.toy(g, Transform::IDENTITY)];
    kids.extend(crate::sky::spawn(kit, hex(0xffd9a0), hex(0xf08a6a)));
    kids
}

/// Sitio de cada tirador del grupo sobre la cuerda.
fn grip(k: usize, h: usize) -> Vec3 {
    let gap = (3.9 / h as f32).min(1.0);
    Vec3::new(2.6 + 0.55 + k as f32 * gap, DECK, if k.is_multiple_of(2) { 0.42 } else { -0.42 })
}

/// El robot, sentado su piloto: cuerpo y piernas sueltas.
fn spawn_robot(kit: &mut Kit, c: Color) -> (Entity, [Entity; 2]) {
    let body = kit.toy(robot_body(c), xyz(-4.7, DECK, 0.0));
    let legs = [-1.0f32, 1.0].map(|z| kit.toy(robot_leg(c), xyz(0.0, 1.4, z * 0.5)));
    kit.adopt(body, &legs);
    (body, legs)
}

fn setup(mut kit: Kit, session: Res<Session>, lobby: Res<Lobby>, run: Res<Run>, mut rig: ResMut<CameraRig>) {
    let root = scene_root(&mut kit);
    let n = session.len();
    let solo = run.solo();
    let group: Vec<usize> = (0..n).filter(|i| *i != solo).collect();
    let mut kids = scenery(&mut kit);
    let (robot, legs) = spawn_robot(&mut kit, PLAYER_COLORS[solo]);
    let r = kit.toy(rope(), Transform::IDENTITY);
    kids.extend([robot, r]);
    for i in 0..n {
        let at = match group.iter().position(|g| *g == i) {
            Some(k) => { let p = grip(k, n - 1); put(p.x, p.y, p.z, -1.45, 0.92) }
            None => put(-5.1, 3.05, 0.0, 1.4, 0.8),
        };
        let e = player(&mut kit, &session, i, at, Anim::Slip);
        name_over(&mut kit, e, i, &session, 2.3);
        kids.push(e);
    }
    kit.adopt(root, &kids);
    rig.cut_to(Vec3::new(0.0, 4.6, 12.6), Vec3::new(0.0, 1.6, 0.0), 0.62);
    let bots = (0..n).map(|_| Tapper::new(gauss(by_level(lobby.difficulty, [4.8, 6.3, 8.0]), 0.35))).collect();
    kit.commands.insert_resource(Bridge { tug: Tug::default(), solo, group, bots, taps: vec![0; n], rope: r, robot, legs, shown: 0.0, strain: 0.0, ended: None });
}

fn play(mut kit: Kit, mut table: Table, mut s: ResMut<Bridge>, mut actors: Query<(&Actor, &mut Transform, &mut AvatarAnim)>, mut tf: Query<&mut Transform, Without<Actor>>) {
    let s = &mut *s;
    let (n, t, dt, solo) = (table.n(), table.t(), table.dt(), s.solo);
    let live = s.ended.is_none();
    let mut hits = table.pressed();
    hits.extend((0..n).filter(|i| table.bot(*i) && live && s.bots[*i].tap(t)));
    for i in hits {
        if live {
            s.tug.pull(i == solo, n - 1, t);
            s.taps[i] += 1;
            s.strain = 1.0;
            if s.taps[i].is_multiple_of(9) {
                sfx(&mut kit.commands, if i == solo { Sfx::Train } else { Sfx::Hop });
            }
        }
    }
    s.strain = (s.strain - 4.0 * dt).max(0.0);
    s.shown += (s.tug.place() - s.shown) * (1.0 - (-5.0 * dt).exp());
    if live && let Some(won) = s.tug.winner(t) {
        s.ended = Some((t, won));
        table.rig.shake = 0.3;
        sfx(&mut kit.commands, Sfx::Quake);
        sfx(&mut kit.commands, Sfx::Fanfare);
        for i in 0..n {
            if (i == solo) != won {
                jolt(&mut kit, i);
            }
        }
    }
    // La cuerda va hacia el robot (a la izquierda) cuando gana el robot.
    let x = -s.shown * SLIDE;
    let shake = 0.03 * s.strain * (t * 40.0).sin();
    let fall = s.ended.map_or(0.0, |(e, _)| ((t - e) * 1.1).min(1.6));
    let robot_won = s.ended.map(|e| e.1);
    if let Ok(mut p) = tf.get_mut(s.rope) {
        p.translation = Vec3::new(x + shake, if robot_won.is_some() { -0.9 * fall.min(1.0) } else { 0.0 }, 0.0);
    }
    if let Ok(mut p) = tf.get_mut(s.robot) {
        let sink = if robot_won == Some(false) { fall } else { 0.0 };
        p.translation = Vec3::new(-4.7 + x + 2.4 * sink, DECK - 1.7 * sink, 0.0);
        p.rotation = Quat::from_rotation_z(0.12 + 0.03 * (t * 8.0).sin() * s.strain - 0.75 * sink) * Quat::from_rotation_y(if robot_won == Some(true) { 0.3 * (t * 7.0).sin() } else { 0.0 });
    }
    for (k, l) in s.legs.iter().enumerate() {
        if let Ok(mut p) = tf.get_mut(*l) {
            p.rotation = Quat::from_rotation_z(-0.12 + [0.35, -0.3][k] + 0.16 * (t * 7.0 + k as f32 * 3.1).sin() * s.strain);
        }
    }
    for (a, mut p, mut anim) in &mut actors {
        let i = a.0;
        if i == solo {
            if let Ok(r) = tf.get(s.robot) {
                p.translation = r.translation + r.rotation * Vec3::new(-0.42, 3.05, 0.0);
                p.rotation = r.rotation * Quat::from_rotation_y(1.4);
            }
            anim.play(match robot_won {
                Some(true) => Anim::Party,
                Some(false) => Anim::Tumble,
                None => Anim::Pump,
            });
            continue;
        }
        let k = s.group.iter().position(|g| *g == i).unwrap_or(0);
        let home = grip(k, n - 1) + Vec3::X * x;
        match robot_won {
            Some(true) => {
                // Uno detrás de otro, de cabeza al barro.
                let q = ((fall * 1.4) - k as f32 * 0.09).clamp(0.0, 1.0);
                let mud = Vec3::new(-1.0 + 2.2 * dice(i), -1.75, -1.2 + 2.6 * dice(i + 9));
                let was = p.translation.y;
                p.translation = home.lerp(mud, q) + Vec3::Y * 5.0 * q * (1.0 - q);
                if q >= 1.0 && was > mud.y + 0.01 {
                    burst(&mut kit, mud + Vec3::Y * 0.4, hex(0x8a5c3a), 18, 0.18, 4.0);
                    sfx(&mut kit.commands, Sfx::Splash);
                }
                anim.play(if q < 1.0 { Anim::Tumble } else { Anim::Sad });
            }
            Some(false) => {
                p.rotation = Quat::IDENTITY;
                anim.play(Anim::Party);
            }
            None => {
                p.translation = home + Vec3::X * 0.05 * s.strain * (t * 30.0 + k as f32).sin();
                p.rotation = Quat::from_rotation_y(-1.45) * Quat::from_rotation_x(-0.32 - 0.12 * s.strain);
                anim.play(Anim::Aim);
            }
        }
    }
    if live && s.strain > 0.9 && rand::random::<f32>() < 0.12 {
        burst(&mut kit, Vec3::new(-5.8 + x, 4.4, 0.0), hex(0xe8e4ee), 3, 0.2, 1.5);
    }
    let ahead = s.tug.lead;
    table.clock(match s.ended {
        Some((_, true)) => "¡Gana el robot!".into(),
        Some(_) => "¡Gana el grupo!".into(),
        None => format!("{}", (LIMIT - t).max(0.0).ceil()),
    });
    for i in 0..n {
        let mine = if i == solo { ahead } else { -ahead };
        table.score(i, if i == solo { format!("Robot: {}", s.taps[i]) } else { format!("{} tirones", s.taps[i]) });
        table.pad(i, if !live { "¡Mira la tele!" } else if mine < -REACH * 0.4 { "¡Que os arrastran! ¡Más rápido!" } else { "¡Tira, tira, tira!" }, s.ended.is_none(), Pad::Shake { rhythm: None });
    }
    if let Some((e, won)) = s.ended.filter(|e| t > e.0 + 2.8) {
        for i in 0..n {
            if (i == solo) == won {
                table.record(i, e);
            }
        }
        let taps = s.taps.clone();
        table.run.finish(versus(n, solo, won, format!("{} tirones", taps[solo]), |i| format!("{} tirones", taps[i])));
    }
}

pub fn miniature(kit: &mut Kit, kids: &mut Vec<Entity>) -> (Vec3, Vec3, f32, Color) {
    kids.extend(scenery(kit));
    let (r, _) = spawn_robot(kit, hex(0x3aa0ff));
    kids.push(r);
    kids.push(kit.toy(rope(), Transform::IDENTITY));
    kids.push(kit.avatar_playing(&dressed(0, 0), put(-5.1, 3.05, 0.0, 1.1, 0.8), Anim::Cheer, 0.0));
    for (k, i) in [1usize, 2, 3].into_iter().enumerate() {
        let p = grip(k, 4);
        kids.push(kit.avatar_playing(&dressed(i, [0, 5, 6, 1][i]), put(p.x, p.y, p.z, -1.45, 0.92).with_rotation(Quat::from_rotation_y(-1.45) * Quat::from_rotation_x(-0.35)), Anim::Aim, k as f32));
    }
    (Vec3::new(0.0, 4.0, 11.6), Vec3::new(-0.4, 1.9, 0.0), 0.62, hex(0xf0a868))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strength_is_even_from_one_to_seven() {
        for group in 1..=7 {
            let mut g = Tug::default();
            for _ in 0..50 {
                g.pull(true, group, 3.0);
                (0..group).for_each(|_| g.pull(false, group, 3.0));
            }
            assert!(g.lead.abs() < 0.01, "{group}: {}", g.lead);
            // Quien tira un 20 % más rápido acaba ganando, y antes del límite.
            for robot in [true, false] {
                let (mut g, mut t) = (Tug::default(), 0.0);
                let (mut a, mut b) = (0.0f32, 0.0f32);
                while g.winner(t).is_none() {
                    t += 0.05;
                    a += 0.05 * if robot { 7.2 } else { 6.0 };
                    b += 0.05 * if robot { 6.0 } else { 7.2 };
                    while a >= 1.0 {
                        g.pull(true, group, t);
                        a -= 1.0;
                    }
                    while b >= 1.0 {
                        (0..group).for_each(|_| g.pull(false, group, t));
                        b -= 1.0;
                    }
                }
                assert_eq!(g.winner(t), Some(robot));
                assert!((6.0..LIMIT).contains(&t), "{t}");
            }
        }
        assert!(Tug::default().winner(LIMIT).is_some(), "nunca se queda en tablas para siempre");
    }
}
