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
use crate::sky::{Look, Mood};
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

/// Cerdo a remojo en el barro: el único encantado con que alguien se caiga.
fn pig() -> Geo {
    let mut g = Geo::new();
    let c = hex(0xffa9b8);
    g.tex(Tex::Skin).ellipsoid(Vec3::ZERO, Vec3::new(0.62, 0.42, 0.44), c).ball(Vec3::new(0.52, 0.32, 0.1), 0.33, c);
    g.ellipsoid(Vec3::new(0.78, 0.26, 0.2), Vec3::new(0.13, 0.11, 0.14), hex(0xff8a9e));
    for z in [-1.0f32, 1.0] {
        g.cone(Vec3::new(0.46, 0.58, 0.1 + z * 0.19), 0.1, 0.2, hex(0xff8a9e));
        g.tex(Tex::Plain).ball(Vec3::new(0.74, 0.42, 0.18 + z * 0.12), 0.045, COAL).ball(Vec3::new(0.9, 0.26, 0.24 + z * 0.045), 0.024, hex(0xa84a5a)).tex(Tex::Skin);
    }
    g.tube(&[Vec3::new(-0.58, 0.14, 0.0), Vec3::new(-0.74, 0.26, 0.05), Vec3::new(-0.68, 0.36, -0.04), Vec3::new(-0.8, 0.42, 0.0)], 0.035, hex(0xff8a9e));
    g.tex(Tex::Sand).ellipsoid(Vec3::new(-0.1, 0.27, 0.04), Vec3::new(0.36, 0.18, 0.32), hex(0x7a4e30));
    g
}

/// Globo aerostático a gajos, con su cesta.
fn hot_air(a: Color, b: Color) -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Cloth).surface(48, 20, true, |u, v| {
        let (h, w) = (v * std::f32::consts::PI, -u * std::f32::consts::TAU);
        let r = 1.5 * h.sin().max(0.0).powf(if v < 0.5 { 1.25 } else { 0.9 }) + 0.16;
        Vec3::new(w.cos() * r, 2.9 - 1.75 * h.cos(), w.sin() * r)
    }, |p, _| if ((p.z.atan2(p.x) / std::f32::consts::TAU + 0.5) * 12.0) as i32 % 2 == 0 { a } else { b });
    g.tex(Tex::Wood).rounded_box(Vec3::Y * 0.2, Vec3::new(0.3, 0.24, 0.3), 0.07, OAK);
    for (x, z) in [(-1.0f32, -1.0f32), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
        g.tex(Tex::Plain).capsule(Vec3::new(x * 0.27, 0.4, z * 0.27), Vec3::new(x * 0.24, 1.3, z * 0.24), 0.018, 0.018, COAL);
    }
    g
}

/// Carpa de feria a rayas, con su banderola.
fn tent(a: Color) -> Geo {
    let mut g = Geo::new();
    for k in 0..16 {
        let q = |j: i32| { let t = j as f32 / 16.0 * std::f32::consts::TAU; Vec3::new(t.cos(), 0.0, t.sin()) };
        let c = if k % 2 == 0 { a } else { CREAM };
        let mid = (q(k) + q(k + 1)) * 0.5;
        g.tex(Tex::Cloth).rounded_box_q(mid * 2.3 + Vec3::Y * 0.9, Quat::from_rotation_arc(Vec3::Z, mid.normalize()), Vec3::new(0.46, 0.95, 0.04), 0.03, c);
        g.tube_tapered(&[mid * 2.55 + Vec3::Y * 1.85, mid * 1.2 + Vec3::Y * 2.6, Vec3::Y * 3.6], |t| 0.52 * (1.0 - 0.86 * t), c);
    }
    g.append(&flag(a, 1.3), xyz(0.0, 3.4, 0.0));
    g
}

fn scenery(kit: &mut Kit) -> Vec<Entity> {
    let set = kit.scenery("colossal_tug", 0, || {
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
        // Al fondo, la feria del pueblo; en las tarimas, taller a un lado y botiquín al otro.
        g.append(&tent(hex(0xf0605a)), put(0.0, -0.4, -9.6, 0.0, 1.0)).append(&tent(hex(0x3fa8e0)), put(-13.4, -0.4, -9.0, 0.2, 1.0)).append(&tent(hex(0xffb02e)), put(13.8, -0.4, -9.4, 0.1, 1.0));
        g.tex(Tex::Metal).rounded_box(Vec3::new(-9.4, 0.24, -1.6), Vec3::new(0.5, 0.24, 0.26), 0.06, hex(0xe2574c)).torus_oriented(Vec3::new(-9.4, 0.5, -1.6), Quat::from_rotation_x(std::f32::consts::FRAC_PI_2), 0.17, 0.035, COAL);
        for (x, y, r) in [(-8.3f32, 0.42f32, 0.42f32), (-7.7, 0.27, 0.27)] {
            g.tex(Tex::Metal).torus_oriented(Vec3::new(x, y, -1.75), Quat::from_rotation_x(std::f32::consts::FRAC_PI_2), r * 0.68, r * 0.22, hex(0xc9a35a));
            for j in 0..8 {
                let a = j as f32 / 8.0 * std::f32::consts::TAU;
                g.block_q(Vec3::new(x + a.cos() * r * 0.95, y + a.sin() * r * 0.95, -1.75), Quat::from_rotation_z(a), Vec3::new(r * 0.13, r * 0.12, r * 0.18), hex(0xc9a35a));
            }
        }
        g.tex(Tex::Metal).lathe(Vec3::new(8.9, 0.0, -1.6), &[(0.0, 0.0), (0.26, 0.0), (0.34, 0.5), (0.3, 0.5), (0.0, 0.4)], 20, hex(0x6fc0e8));
        g.append(&crate_box(0.7, Some(hex(0xff7a4a))), put(9.8, 0.0, -1.5, 0.3, 1.0));
        for s in [-1.0f32, 1.0] {
            for k in 0..8usize {
                g.append(&props::flowers(PLAYER_COLORS[(k * 3 + 1) % 8], k as f32), put(s * (2.4 + 0.75 * k as f32), -0.25, -3.6 - 0.5 * dice(k), 0.0, 1.1));
            }
        }
        g
    });
    let mut kids = vec![set];
    // Barro que borbotea y dos cerdos con entrada de primera fila.
    let bubble = kit.cached("burbuja de barro", || { let mut g = Geo::new(); g.tex(Tex::Sand).ellipsoid_res(Vec3::ZERO, Vec3::new(0.26, 0.2, 0.26), hex(0x9c6c46), 16, 10); g });
    for k in 0..9usize {
        let at = Vec3::new((dice(k) * 2.0 - 1.0) * 1.7, -1.62, -2.0 + 4.4 * dice(k + 5));
        let m = kit.mats.toy.clone();
        kids.push(kit.commands.spawn((Mesh3d(bubble.clone()), MeshMaterial3d(m), Transform::from_translation(at), Bob { base: at, amp: 0.24, speed: 1.6 + dice(k + 2), phase: k as f32 * 1.7 })).id());
    }
    for (k, (x, z, yaw)) in [(-0.9f32, -3.1f32, -0.5f32), (0.95, -3.5, -2.3)].into_iter().enumerate() {
        let at = Vec3::new(x, -1.42, z);
        let e = kit.toy(pig(), Transform::from_translation(at).with_rotation(Quat::from_rotation_y(yaw)).with_scale(Vec3::splat(0.95)));
        kit.commands.entity(e).insert(Bob { base: at, amp: 0.07, speed: 1.8, phase: k as f32 * 2.2 });
        kids.push(e);
    }
    for k in 0..10usize {
        let s = if k % 2 == 0 { -1.0f32 } else { 1.0 };
        kids.push(pennant(kit, k, Vec3::new(s * (4.2 + 4.0 * dice(k + 40)), 0.75 + 0.62 * (k % 3) as f32, -5.1 - 0.95 * (k % 3) as f32)));
    }
    for (k, (x, y, z, s)) in [(-4.6f32, 5.2f32, -25.0f32, 1.2f32), (5.4, 5.8, -27.0, 1.35), (14.0, 4.6, -22.0, 1.1)].into_iter().enumerate() {
        let at = Vec3::new(x, y, z);
        let e = kit.toy(hot_air([hex(0xf0605a), hex(0x3fa8e0), hex(0x9a5cf0)][k], [hex(0xffe0a0), CREAM, hex(0xffc93a)][k]), Transform::from_translation(at).with_scale(Vec3::splat(s)));
        kit.commands.entity(e).insert(Bob { base: at, amp: 0.5, speed: 0.5, phase: k as f32 * 2.0 });
        kids.push(e);
    }
    kids.extend(crate::sky::spawn(kit, hex(0xffc078), hex(0x6a8cf0)));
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

fn setup(mut kit: Kit, session: Res<Session>, lobby: Res<Lobby>, run: Res<Run>, mut rig: ResMut<CameraRig>, mut mood: ResMut<Mood>) {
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
    // Última hora de la tarde: sol de miel y sombras azuladas.
    mood.cut(Look { sun: hex(0xffcf92), lux: 11_500.0, ambient: hex(0xc4ccff), brightness: 720.0, haze: hex(0xffcba0), tint: Color::srgb(1.55, 1.45, 1.4), ..Look::SUNSET });
    rig.cut_to(Vec3::new(0.0, 4.6, 12.9), Vec3::new(0.0, 1.85, 0.0), 0.62);
    // De los pies del robot, mirando hacia arriba, al plano de toda la cuerda.
    opening(&mut kit, &rig, vec![(Vec3::new(-1.4, 0.7, 4.8), Vec3::new(-4.9, 2.9, 0.0), 0.8), (Vec3::new(4.6, 1.9, 7.4), Vec3::new(1.4, 1.5, -0.4), 0.7)], 0.0);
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
        // A por el chapuzón.
        close_up(&mut table.rig, if won { Vec3::new(-1.6, 0.8, 0.0) } else { Vec3::new(2.8, 0.9, 0.0) }, if won { 10.2 } else { 11.6 });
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
        // Si pierde, acaba de bruces en el foso, atravesado entre las dos tarimas.
        p.translation = Vec3::new((-4.7 + x).lerp(-2.6, sink.min(1.0)), DECK - sink, 0.0);
        p.rotation = Quat::from_rotation_z(0.12 + 0.03 * (t * 8.0).sin() * s.strain - 0.75 * sink) * Quat::from_rotation_y(if robot_won == Some(true) { 0.3 * (t * 7.0).sin() } else { 0.0 });
    }
    if robot_won == Some(false) && fall >= 1.0 && fall - 1.1 * dt < 1.0 {
        for z in [-1.0f32, 0.0, 1.0] {
            burst(&mut kit, Vec3::new(0.3, -0.9, z), hex(0x8a5c3a), 14, 0.2, 5.0);
        }
        sfx(&mut kit.commands, Sfx::Splash);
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
    (Vec3::new(0.3, 3.4, 11.2), Vec3::new(-0.5, 2.15, 0.0), 0.62, hex(0xf6b27a))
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
