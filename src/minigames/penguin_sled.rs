//! Trineo de pingüinos: a toda velocidad hacia el precipicio. Gana quien pare más cerca.

use super::decor::*;
use super::shared::{flame, flurry};
use super::table::*;
use super::*;
use crate::avatar::{Anim, AvatarAnim};
use crate::booth::dressed;
use crate::props;
use crate::textures::Tex;

/// Metros por segundo a toda marcha, aceleración al salir y frenada sobre el hielo.
const SPEED: f32 = 22.0;
const LAUNCH: f32 = 15.0;
const ICE: f32 = 9.0;
/// Segundos que dura el vuelo de la cámara, del borde a la salida.
const FLIGHT: f32 = 5.6;
const LANE: f32 = 1.35;
const SEA: f32 = -8.0;

/// Metros que patina desde que frena.
fn slide() -> f32 {
    SPEED * SPEED / (2.0 * ICE)
}

/// Dónde está cada cosa en esta partida. Cambia un poco cada vez, así que hay que mirar.
#[derive(Clone, Copy, Debug)]
struct Course {
    edge: f32,
    /// Iglú, bosque, muñeco de nieve, faro y banderines.
    marks: [f32; 5],
}

impl Course {
    fn new(mut r: impl FnMut() -> f32) -> Self {
        let edge = 148.0 + 22.0 * r();
        let marks = [118.0, 90.0, 62.0, 37.0, 17.0].map(|d| edge - d + 9.0 * (r() - 0.5));
        Self { edge, marks }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Sled {
    x: f32,
    v: f32,
    braking: bool,
    /// Ya no se mueve: parado o en el agua.
    done: bool,
    fell: bool,
}

impl Sled {
    fn step(&mut self, dt: f32, edge: f32) {
        if self.done {
            return;
        }
        self.v = if self.braking { (self.v - ICE * dt).max(0.0) } else { (self.v + LAUNCH * dt).min(SPEED) };
        self.x += self.v * dt;
        if self.x > edge {
            (self.fell, self.done) = (true, true);
        } else if self.braking && self.v <= 0.0 {
            self.done = true;
        }
    }

    fn gap(&self, edge: f32) -> Option<f32> {
        (self.done && !self.fell).then_some(edge - self.x)
    }
}

/// A cuántos metros del borde quiere pararse una CPU.
fn nerve(level: Difficulty) -> f32 {
    let (mean, sd) = by_level(level, [(15.0, 7.5), (9.0, 5.0), (4.8, 2.9)]);
    gauss(mean, sd)
}

#[derive(Resource)]
struct Glacier {
    course: Course,
    sleds: Vec<Sled>,
    plans: Vec<f32>,
    going: bool,
    spray: f32,
    ended: Option<f32>,
}

#[derive(Component)]
struct Ride(usize);

pub fn plugin(app: &mut App) {
    install(app, MinigameId::PenguinSled, setup, play);
}

/// Pino con la nieve cuajada en las ramas.
pub fn snowy_pine(k: usize) -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Bark).cylinder(Vec3::ZERO, 0.17, 0.8, 0.02, WALNUT);
    for j in 0..4 {
        let (y, r) = (0.6 + j as f32 * 0.62, 1.05 - j as f32 * 0.24);
        g.tex(Tex::Leaf).cone(Vec3::Y * y, r, 1.05, mix(hex(0x2f7d62), hex(0x4a9a72), dice(k + j)));
        g.tex(Tex::Snow).lathe(Vec3::Y * (y + 0.2), &[(r * 0.84, 0.0), (r * 0.52, 0.42), (0.03, 0.92)], 14, Color::WHITE);
    }
    g
}

/// Glaciar, acantilados, referencias enormes, mar con témpanos y aurora.
fn scenery(kit: &mut Kit, c: Course, n: usize) -> Vec<Entity> {
    let half = (n as f32 * LANE / 2.0 + 0.9).max(3.4);
    let mut g = Geo::new();
    // La pista: hielo en los carriles y nieve a los lados, con el corte del precipicio.
    let ice = |x: f32, z: f32| 0.05 * (x * 0.4 + z).sin() * ((z.abs() - half) / 2.0).clamp(0.0, 1.0);
    let far = 26.0;
    g.tex(Tex::Ice).surface(80, 2, false, |u, v| Vec3::new(-24.0 + u * (c.edge + 24.0), 0.0, half - v * 2.0 * half), |_, _| hex(0xe4f5ff));
    let bank = |x: f32, k: f32| 0.55 * (k * 2.2).min(1.0) + (k * k) * (3.4 + 1.6 * (x * 0.13).sin()) + 0.25 * (x * 0.5 + k * 9.0).sin() * k;
    g.tex(Tex::Snow).surface(110, 10, false, |u, v| {
        let x = -24.0 + u * (c.edge + 24.0);
        Vec3::new(x, bank(x, v) + ice(x, half + v), -half - v * far)
    }, |_, _| Color::WHITE);
    g.surface(110, 5, false, |u, v| {
        let x = -24.0 + u * (c.edge + 24.0);
        Vec3::new(x, 0.32 * ((1.0 - v) * 3.0).min(1.0) + 0.06 * (x * 0.8).sin() * (1.0 - v), half + 9.0 * (1.0 - v))
    }, |_, _| Color::WHITE);
    // Pared del acantilado, con carámbanos en el canto.
    g.tex(Tex::Ice).surface(40, 10, false, |u, v| {
        let z = half + 9.0 - u * (2.0 * half + 9.0 + far);
        let top = if z > half { 0.3 } else if z > -half { 0.0 } else { bank(c.edge, (-half - z) / far) };
        let y = SEA - 1.0 + v * (top - SEA + 1.0);
        let bulge = 0.7 * (z * 0.9 + y * 0.6).sin() * (1.0 - v) + 0.4 * (z * 2.3).cos() * (1.0 - v);
        Vec3::new(c.edge + bulge * (v * 6.0).min(1.0), y, z)
    }, |p, _| mix(hex(0x5aaedb), hex(0xeafaff), ((p.y - SEA) / -SEA).clamp(0.0, 1.0)));
    for k in 0..34 {
        let z = half + 6.0 - k as f32 * (2.0 * half + 18.0) / 34.0;
        g.cone(Vec3::new(c.edge + 0.05, -0.05, z), 0.13, 0.001, hex(0xd8f3ff));
        g.lathe(Vec3::new(c.edge + 0.06, -0.9 - 0.9 * dice(k), z), &[(0.0, 0.0), (0.05, 0.4), (0.14, 0.9 + 0.9 * dice(k))], 10, hex(0xd8f3ff));
    }
    // Franja roja: aquí se acaba el mundo.
    g.tex(Tex::Stripes).block(Vec3::new(c.edge - 0.25, 0.012, 0.0), Vec3::new(0.2, 0.012, half), Color::WHITE);
    // Carriles marcados.
    for z in row(n + 1, LANE) {
        g.tex(Tex::Snow).block(Vec3::new(c.edge / 2.0 - 6.0, 0.02, z), Vec3::new(c.edge / 2.0 + 5.0, 0.02, 0.05), Color::WHITE);
    }
    // Salida.
    checkers(&mut g, Vec3::new(1.4, 0.02, 0.0), 2, (half * 4.0) as usize, 0.5);
    for s in [-1.0f32, 1.0] {
        g.tex(Tex::Stripes).cylinder(Vec3::new(1.4, 0.0, s * (half + 0.5)), 0.13, 4.0, 0.02, Color::WHITE);
    }
    bunting(&mut g, Vec3::new(1.4, 3.9, -half - 0.5), Vec3::new(1.4, 3.9, half + 0.5), 0.4);

    // Referencias, de la salida al borde.
    let [igloo_x, wood, snowman_x, light, flags] = c.marks;
    let z = -half - 3.4;
    g.append(&igloo(), put(igloo_x, 0.5, z, 0.25, 1.7));
    g.append(&penguin(hex(0xff5a6a)), put(igloo_x + 3.6, 0.7, z + 1.5, 0.4, 1.2));
    g.append(&penguin(hex(0x35c065)), put(igloo_x + 4.7, 0.7, z + 0.7, -0.3, 0.95));
    for k in 0..22 {
        let p = Vec3::new(wood - 8.0 + 16.0 * dice(k), 0.0, -half - 2.2 - 9.0 * dice(k + 50));
        let y = bank(p.x, (-half - p.z) / far);
        g.append(&snowy_pine(k), put(p.x, y - 0.1, p.z, k as f32, 1.15 + 0.6 * dice(k + 9)));
    }
    g.append(&snowman(1.7), put(snowman_x, 0.5, z, 0.1, 1.0));
    g.append(&lighthouse(), put(light, 0.5, z - 0.6, 0.15, 1.12));
    for k in 0..5 {
        for s in [-1.0f32, 1.0] {
            let at = Vec3::new(flags + k as f32 * 1.9, 0.0, s * (half + 0.55));
            g.tex(Tex::Wood).capsule(at, at + Vec3::Y * 1.7, 0.05, 0.045, WALNUT);
            g.tex(Tex::Cloth).prism(&[Vec2::new(0.0, 0.0), Vec2::new(0.0, -0.55), Vec2::new(0.85, -0.28)], 0.03, Transform::from_translation(at + Vec3::Y * 1.68), hex(0xff5a2e));
        }
    }
    // Algún árbol y roca sueltos, para notar la velocidad.
    for k in 0..46usize {
        let x = -14.0 + (c.edge + 6.0) * k as f32 / 46.0;
        if c.marks[..4].iter().any(|m| (x - m).abs() < 6.5) {
            continue;
        }
        let d = 5.5 + 13.0 * dice(k + 70);
        let y = bank(x, d / far);
        if k % 3 == 0 {
            let mut r = props::rock(hex(0x9fb4cc), k as f32);
            r.tex(Tex::Snow).ellipsoid_res(Vec3::Y * 0.42, Vec3::new(0.42, 0.16, 0.4), Color::WHITE, 16, 9);
            g.append(&r, put(x, y - 0.1, -half - d, k as f32, 1.8));
        } else {
            g.append(&snowy_pine(k), put(x, y - 0.1, -half - d, k as f32, 0.9 + 0.7 * dice(k)));
        }
        let near = Vec3::new(x + 1.0, 0.25, half + 4.5 + 2.0 * dice(k + 11));
        g.tex(Tex::Snow).ellipsoid_res(near, Vec3::new(0.9, 0.45, 0.6), Color::WHITE, 18, 10);
    }
    // Montañas al fondo.
    for k in 0..16usize {
        let x = -40.0 + k as f32 * (c.edge + 70.0) / 16.0;
        let (h, r) = (17.0 + 15.0 * dice(k + 5), 14.0 + 8.0 * dice(k + 6));
        let mut m = Geo::new();
        m.tex(Tex::Snow).surface(22, 9, true, |u, v| {
            let a = -u * std::f32::consts::TAU;
            let rr = (1.0 - v) * (1.0 + 0.2 * (a * 3.0 + k as f32).sin() + 0.12 * (a * 7.0).cos());
            Vec3::new(a.cos() * rr, v.powf(1.15), a.sin() * rr)
        }, |p, nn| if nn.y > 0.35 || p.y > 0.6 { Color::WHITE } else { hex(0x8fb3d6) });
        g.append(&m, Transform::from_xyz(x, -1.0, -half - 38.0 - 10.0 * dice(k)).with_scale(Vec3::new(r, h, r)));
    }
    // Refugio de madera junto a la salida, con la chimenea y las ventanas encendidas.
    let mut hut = Geo::new();
    hut.tex(Tex::Wood);
    for k in 0..8 {
        hut.capsule(Vec3::new(-2.1, 0.2 + 0.32 * k as f32, 0.0), Vec3::new(2.1, 0.2 + 0.32 * k as f32, 0.0), 0.18, 0.18, if k % 2 == 0 { hex(0xb4764a) } else { hex(0xc88a5a) });
    }
    hut.block(Vec3::new(0.0, 1.3, -1.4), Vec3::new(2.0, 1.3, 1.3), hex(0xb4764a));
    hut.prism(&[Vec2::new(-2.2, 0.0), Vec2::new(2.2, 0.0), Vec2::new(0.0, 1.7)], 2.8, xyz(0.0, 2.6, -1.4), hex(0xb4764a));
    for s in [-1.0f32, 1.0] {
        let q = Quat::from_rotation_z(-s * 0.658);
        hut.tex(Tex::Snow).rounded_box_q(Vec3::new(s * 1.3, 3.6, -1.3), q, Vec3::new(1.78, 0.17, 1.85), 0.14, Color::WHITE);
        hut.tex(Tex::Wood).block(Vec3::new(s * 1.2, 1.5, 0.17), Vec3::new(0.52, 0.5, 0.05), Color::WHITE);
        hut.tex(Tex::Lamp).block(Vec3::new(s * 1.2, 1.5, 0.21), Vec3::new(0.42, 0.4, 0.03), hex(0xffc96a));
    }
    hut.tex(Tex::Wood).rounded_box(Vec3::new(0.0, 0.95, 0.2), Vec3::new(0.45, 0.9, 0.05), 0.04, hex(0xd8453f));
    hut.tex(Tex::Masonry).block(Vec3::new(1.2, 4.2, -1.6), Vec3::new(0.32, 0.9, 0.32), hex(0xd8cfc8));
    hut.tex(Tex::Snow).ellipsoid(Vec3::new(1.2, 5.1, -1.6), Vec3::new(0.42, 0.16, 0.42), Color::WHITE);
    g.append(&hut, put(-4.8, 0.45, -half - 3.8, 0.18, 1.15));
    // Valla de esquíes y tablas clavados en la nieve, solo en la salida.
    for k in 0..7usize {
        let x = -9.4 + 0.42 * k as f32;
        let mut ski = Geo::new();
        ski.tex(Tex::Plain).rounded_box(Vec3::Y * 0.8, Vec3::new(0.1, 0.8, 0.03), 0.03, PLAYER_COLORS[k]);
        g.append(&ski, Transform::from_xyz(x, 0.4, -half - 1.7).with_rotation(Quat::from_rotation_z(0.12 * (dice(k) - 0.5)) * Quat::from_rotation_x(-0.12)));
    }
    let mut kids = vec![kit.toy(g, Transform::IDENTITY)];
    // Afición con bufanda que da saltitos, repartida a los dos lados de la salida.
    let mesh: Vec<Handle<Mesh>> = (0..4).map(|k| kit.meshes.add(penguin([hex(0xff5a6a), hex(0xffc83a), hex(0x35c0a5), hex(0xb07aff)][k]).build())).collect();
    let toy = kit.mats.toy.clone();
    for k in 0..15usize {
        let near = k % 5 == 4;
        let base = if near { Vec3::new(-7.4 + 0.5 * k as f32, 0.28, half + 1.6) } else { Vec3::new(-2.4 + 0.5 * k as f32, 0.42, -half - 1.3 - 0.75 * (k % 2) as f32) };
        let turn = Quat::from_rotation_y(if near { std::f32::consts::PI } else { 0.0 } + 0.7 * (dice(k) - 0.5));
        let e = kit.commands.spawn((Mesh3d(mesh[k % 4].clone()), MeshMaterial3d(toy.clone()), Transform::from_translation(base).with_rotation(turn).with_scale(Vec3::splat(0.85 + 0.35 * dice(k + 4))))).id();
        kit.commands.entity(e).insert(Bob { base: base + Vec3::Y * 0.13, amp: 0.13, speed: 5.0 + 2.0 * dice(k + 8), phase: k as f32 * 1.7 });
        kids.push(e);
    }
    // Antorchas en la línea de salida y nieve menuda.
    for s in [-1.0f32, 1.0] {
        let at = Vec3::new(0.2, 0.0, s * (half + 0.8));
        let mut t = Geo::new();
        t.tex(Tex::Wood).capsule(Vec3::ZERO, Vec3::Y * 1.3, 0.07, 0.1, WALNUT);
        t.tex(Tex::Metal).lathe(Vec3::Y * 1.25, &[(0.0, 0.0), (0.12, 0.0), (0.22, 0.2), (0.0, 0.16)], 18, hex(0x5a5f6c));
        kids.push(kit.toy(t, Transform::from_translation(at)));
        flame(kit, at + Vec3::Y * 1.4, 1.5, 260_000.0, &mut kids);
    }
    let snow = flurry(kit, 90, Color::WHITE, Vec3::new(c.edge / 2.0 + 10.0, 10.0, 9.0), 0.8, 0.045);
    let cloud = kit.root(xyz(c.edge / 2.0, 0.0, 2.0));
    kit.adopt(cloud, &snow);
    kids.push(cloud);

    // Mar gélido con témpanos.
    let mut sea = Geo::new();
    sea.tex(Tex::Water).surface(36, 36, false, |u, v| Vec3::new(c.edge - 30.0 + u * 170.0, SEA, 90.0 - v * 180.0), |_, _| Color::WHITE);
    sea.weigh(|_, _| Vec4::new(1.0, 0.0, 0.0, 1.0));
    let m = kit.mats.sea.clone();
    kids.push(kit.geo(sea, &m, Transform::IDENTITY));
    for k in 0..15usize {
        let s = 1.4 + 3.6 * dice(k + 13);
        let at = Vec3::new(c.edge + 6.0 + 52.0 * dice(k + 21), SEA, 24.0 - 62.0 * dice(k + 33));
        let e = kit.toy(iceberg(k), Transform::from_translation(at).with_scale(Vec3::splat(s)));
        kit.commands.entity(e).insert(Bob { base: at, amp: 0.16, speed: 0.7, phase: k as f32 });
        kids.push(e);
    }
    kids.push(crate::sky::dome(kit, hex(0xd6ecfa), hex(0x24407f)));
    // Auroras: cintas de luz que se suman al cielo.
    let light = light_material(kit);
    for (k, col) in [hex(0x5affb0), hex(0x6ad4ff), hex(0xb48aff)].into_iter().enumerate() {
        let f = k as f32;
        let mut a = Geo::new();
        a.surface(60, 6, false, |u, v| {
            let x = -80.0 + u * 330.0;
            Vec3::new(x, 40.0 + 7.0 * f + v * 24.0 + 5.0 * (u * 9.0 + f).sin(), -120.0 + 14.0 * (u * 13.0 + f * 2.0).sin())
        }, |p, _| {
            let v = ((p.y - 40.0 - 7.0 * f) / 26.0).clamp(0.0, 1.0);
            let k = 0.5 * (1.0 - v) * (0.55 + 0.45 * (p.x * 0.11).sin()) * (v * 7.0).min(1.0);
            let c = col.to_linear();
            Color::linear_rgba(c.red * k, c.green * k, c.blue * k, 1.0)
        });
        let e = kit.geo(a, &light, Transform::IDENTITY);
        kit.commands.entity(e).insert(NotShadowCaster);
        kids.push(e);
    }
    kids
}

/// Trineo de cara a +X con su pingüino de copiloto.
fn sled(c: Color) -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Metal);
    for z in [-0.3f32, 0.3] {
        g.tube(&[Vec3::new(-0.72, 0.05, z), Vec3::new(0.55, 0.05, z), Vec3::new(0.86, 0.16, z), Vec3::new(0.95, 0.42, z)], 0.035, hex(0xc9d2de));
        for x in [-0.5, 0.35] {
            g.capsule(Vec3::new(x, 0.05, z), Vec3::new(x, 0.3, z * 0.85), 0.028, 0.028, hex(0xc9d2de));
        }
    }
    g.tex(Tex::Wood);
    for k in 0..4 {
        // Asiento detrás y repisa delante; en medio, el hueco para las piernas.
        for (x, half) in [(-0.43, 0.32), (0.53, 0.23)] {
            g.rounded_box(Vec3::new(x, 0.32, -0.27 + k as f32 * 0.18), Vec3::new(half, 0.035, 0.08), 0.02, if k % 2 == 0 { c } else { lighten(c, 0.35) });
        }
    }
    for z in [-0.35f32, 0.35] {
        g.rounded_box(Vec3::new(0.0, 0.32, z), Vec3::new(0.75, 0.04, 0.025), 0.02, darken(c, 0.15));
    }
    // Reposapiés, a ras de los patines.
    g.rounded_box(Vec3::new(0.12, 0.07, 0.0), Vec3::new(0.16, 0.02, 0.28), 0.015, darken(c, 0.15));
    g.rounded_box_q(Vec3::new(-0.72, 0.62, 0.0), Quat::from_rotation_z(0.2), Vec3::new(0.035, 0.32, 0.34), 0.03, c);
    g.append(&penguin(c), put(0.5, 0.35, 0.0, std::f32::consts::FRAC_PI_2, 0.62));
    g
}

fn rider(kit: &mut Kit, avatar: Entity, c: Color, at: Transform) -> Entity {
    let s = kit.toy(sled(c), at);
    kit.adopt(s, &[avatar]);
    s
}

/// Sentado: la cadera descansa en las tablas y las piernas bajan por el hueco.
fn seat() -> Transform {
    put(-0.36, -0.25, 0.0, std::f32::consts::FRAC_PI_2, 0.92)
}

fn setup(mut kit: Kit, session: Res<Session>, lobby: Res<Lobby>, mut rig: ResMut<CameraRig>) {
    let root = scene_root(&mut kit);
    let n = session.len();
    let course = Course::new(rand::random);
    let mut kids = scenery(&mut kit, course, n);
    for (i, z) in row(n, LANE).into_iter().enumerate() {
        let a = player(&mut kit, &session, i, seat(), Anim::Sit);
        let s = rider(&mut kit, a, PLAYER_COLORS[i], xyz(0.0, 0.0, z));
        kit.commands.entity(s).insert(Ride(i));
        name_over(&mut kit, s, i, &session, 2.0);
        kids.push(s);
    }
    kit.adopt(root, &kids);
    let (eye, look) = chase(0.0, n);
    rig.cut_to(eye, look, 0.66);
    kit.commands.insert_resource(Glacier {
        course,
        sleds: vec![Sled::default(); n],
        plans: (0..n).map(|_| course.edge - slide() - nerve(lobby.difficulty)).collect(),
        going: false,
        spray: 0.0,
        ended: None,
    });
}

/// Cámara que acompaña al trineo que va en `x`.
fn chase(x: f32, n: usize) -> (Vec3, Vec3) {
    let k = n as f32 * 0.45;
    (Vec3::new(x - 6.8 - k * 0.5, 4.9 + k, 11.6 + k * 1.3), Vec3::new(x + 4.0, 2.0, -1.4))
}

fn play(mut kit: Kit, mut table: Table, mut s: ResMut<Glacier>, mut rides: Query<(&Ride, &mut Transform)>, mut actors: Query<(&Actor, &mut AvatarAnim)>) {
    let s = &mut *s;
    let (n, t, dt) = (table.n(), table.t(), table.dt());
    let edge = s.course.edge;
    let pressed = table.pressed();
    if t < FLIGHT {
        // Del precipicio a la salida, sobrevolando las referencias.
        let k = (t / (FLIGHT - 0.5)).clamp(0.0, 1.0);
        let k = k * k * (3.0 - 2.0 * k);
        let x = edge + 5.0 - k * (edge + 5.0);
        let (eye, look) = chase(x, n);
        let side = (1.0 - k).powi(3);
        let eye = eye + Vec3::new(11.0 * side, 4.5 * (1.0 - k) + 1.5, 4.0 * (1.0 - k));
        if t <= dt {
            table.rig.cut_to(eye, look, 0.66);
        }
        table.rig.aim(eye, look, 0.66);
        table.rig.speed = 9.0;
        table.clock("Memoriza el camino…");
        for i in 0..n {
            table.score(i, "Mirando…");
            table.button(i, "Fíjate bien en el recorrido", false);
        }
        return;
    }
    if !s.going {
        s.going = true;
        shout(&mut kit.commands, "¡A deslizarse!", SKY, 0.9);
        sfx(&mut kit.commands, Sfx::Go);
        sfx(&mut kit.commands, Sfx::Wind);
    }
    for i in 0..n {
        let was = s.sleds[i];
        let brake = if table.bot(i) { was.x >= s.plans[i] } else { pressed.contains(&i) && was.v > SPEED * 0.6 };
        if brake && !was.braking && !was.done {
            s.sleds[i].braking = true;
            sfx(&mut kit.commands, Sfx::Skid);
        }
        s.sleds[i].step(dt, edge);
        let now = s.sleds[i];
        if now.done && !was.done {
            if now.fell {
                sfx(&mut kit.commands, Sfx::Whoosh);
                jolt(&mut kit, i);
            } else {
                let gap = edge - now.x;
                table.record(i, gap);
                pop_text(&mut kit, Vec3::new(now.x, 2.7, row(n, LANE)[i]), &format!("{} m", decimal(gap, 2)), 32.0, accent(i), 5.0);
                sfx(&mut kit.commands, if gap < 6.0 { Sfx::Good } else { Sfx::Land });
            }
        }
    }
    let lanes = row(n, LANE);
    s.spray += dt;
    let puff = s.spray > 0.07;
    if puff {
        s.spray = 0.0;
    }
    for (r, mut at) in &mut rides {
        let i = r.0;
        let b = &s.sleds[i];
        if b.fell {
            // Sale volando, cabecea y se zambulle.
            if at.translation.y > SEA {
                let fall = ((at.translation.x - edge).max(0.01) / SPEED.min(b.v.max(5.0))).min(3.0);
                at.translation.x += b.v.max(5.0) * dt;
                at.translation.y = -0.5 * 13.0 * fall * fall;
                at.rotate_local_z(-1.7 * dt);
                if at.translation.y <= SEA {
                    let p = at.translation.with_y(SEA + 0.2);
                    burst(&mut kit, p, hex(0xcdefff), 34, 0.3, 6.0);
                    burst(&mut kit, p, Color::WHITE, 20, 0.22, 4.0);
                    sfx(&mut kit.commands, Sfx::Splash);
                    pop_text(&mut kit, p + Vec3::Y * 2.6, "¡Al agua!", 38.0, accent(i), 2.5);
                }
            } else {
                // Asoma la cabeza, flotando.
                at.translation.y = SEA - 0.4 + 0.12 * (t * 2.5 + i as f32).sin();
                at.rotation = at.rotation.slerp(Quat::from_rotation_z(0.25), 1.0 - (-3.0 * dt).exp());
            }
            continue;
        }
        let shake = if b.braking && !b.done { 0.05 * (t * 40.0 + i as f32).sin() } else { 0.0 };
        at.translation = Vec3::new(b.x, 0.02 + shake.abs() * 0.4, lanes[i]);
        // Al frenar se cruza un poco, como sobre hielo de verdad.
        let drift = if b.braking { 0.38 * (1.0 - b.v / SPEED).min(0.6) * if i % 2 == 0 { 1.0 } else { -1.0 } } else { 0.0 };
        at.rotation = Quat::from_rotation_y(drift + shake) * Quat::from_rotation_z(if b.braking && !b.done { -0.05 } else { 0.0 });
        if puff && b.braking && !b.done {
            burst(&mut kit, Vec3::new(b.x + 0.7, 0.1, lanes[i]), Color::WHITE, 5, 0.12, 2.0);
        }
    }
    for (a, mut anim) in &mut actors {
        let b = &s.sleds[a.0];
        anim.play(if b.fell { Anim::Tumble } else if b.done && edge - b.x < 6.0 { Anim::Cheer } else { Anim::Sit });
    }
    // Sigue a quien va en cabeza y, al final, abre el plano para que se vea a todos.
    let lead = s.sleds.iter().filter(|b| !b.done).map(|b| b.x).fold(f32::MIN, f32::max);
    if lead > f32::MIN {
        let (eye, look) = chase(lead.min(edge - 2.0), n);
        table.rig.aim(eye, look, 0.66);
        table.rig.speed = 7.0;
    } else {
        let back = s.sleds.iter().filter(|b| !b.fell).map(|b| b.x).fold(edge - 6.0, f32::min).max(edge - 34.0);
        let (mid, span) = ((back + edge) / 2.0 + 1.0, edge - back + 7.0);
        table.rig.aim(Vec3::new(mid - 2.0, 4.0 + span * 0.42, 6.0 + span * 0.85), Vec3::new(mid, -0.5, -1.0), 0.66);
        table.rig.speed = 2.4;
        s.ended = s.ended.or(Some(t));
    }
    table.clock("¡Frena a tiempo!");
    for i in 0..n {
        let b = s.sleds[i];
        let (score, text) = match (b.gap(edge), b.fell, b.braking) {
            (Some(g), ..) => (format!("{} m", decimal(g, 2)), format!("A {} m del borde", decimal(g, 2))),
            (_, true, _) => ("¡Al agua!".into(), "¡Chof! Al agua".into()),
            (.., true) => ("Frenando…".into(), "¡Resbala, resbala!".into()),
            _ => ("¡A tope!".into(), "Frena cuando toque… ¡patina mucho!".into()),
        };
        table.score(i, score);
        table.button(i, text, !b.braking && !b.done);
    }
    if s.ended.is_some_and(|at| t > at + 2.8) {
        let gaps: Vec<_> = s.sleds.iter().map(|b| b.gap(edge)).collect();
        table.run.finish(outcomes(&gaps));
    }
}

/// Más cerca del borde es mejor; quien se cae queda el último.
fn outcomes(gaps: &[Option<f32>]) -> Vec<Outcome> {
    let score: Vec<f32> = gaps.iter().map(|g| g.unwrap_or(1e6)).collect();
    places(&score)
        .into_iter()
        .zip(gaps)
        .map(|(place, g)| Outcome { place, detail: g.map_or("Se fue al agua".into(), |g| format!("a {} m del borde", decimal(g, 2))) })
        .collect()
}

pub fn miniature(kit: &mut Kit, kids: &mut Vec<Entity>) -> (Vec3, Vec3, f32, Color) {
    let c = Course { edge: 12.0, marks: [-60.0, -13.0, 4.5, 10.5, 3.0] };
    kids.extend(scenery(kit, c, 3));
    for (i, z) in row(3, LANE).into_iter().enumerate() {
        let a = kit.avatar_playing(&dressed(i + 1, [4, 1, 6][i]), seat(), Anim::Sit, i as f32);
        let r = rider(kit, a, PLAYER_COLORS[i], xyz(4.6 + [1.2, 0.0, 2.2][i], 0.02, z));
        kids.push(r);
    }
    (Vec3::new(1.6, 4.0, 11.5), Vec3::new(6.3, 1.5, -1.0), 0.62, hex(0xa9d3f0))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(brake_at: f32, edge: f32) -> Sled {
        let mut s = Sled::default();
        while !s.done {
            s.braking |= s.x >= brake_at;
            s.step(0.005, edge);
        }
        s
    }

    #[test]
    fn ice_needs_many_metres_to_stop() {
        let s = run(80.0, 150.0);
        assert!(!s.fell && (s.x - 80.0 - slide()).abs() < 0.3, "{s:?}");
        assert!(slide() > 20.0);
        // Frenar tarde, o no frenar, es un chapuzón.
        assert!(run(150.0 - slide() + 1.0, 150.0).fell);
        assert!(run(1e9, 150.0).fell);
    }

    #[test]
    fn closest_to_the_edge_wins_and_the_water_is_last() {
        let o = outcomes(&[Some(3.0), None, Some(0.4), None]);
        assert_eq!(o.iter().map(|o| o.place).collect::<Vec<_>>(), [2, 3, 1, 3]);
    }

    #[test]
    fn landmarks_keep_their_order_but_move() {
        let c = Course::new(|| 0.1);
        let d = Course::new(|| 0.9);
        for c in [c, d] {
            assert!(c.marks.windows(2).all(|w| w[1] - w[0] > 8.0) && c.marks[0] > 5.0 && c.marks[4] < c.edge);
        }
        assert!((c.edge - c.marks[3] - d.edge + d.marks[3]).abs() > 3.0);
    }

    #[test]
    fn bots_dare_more_with_the_level() {
        let avg = |l| (0..500).map(|_| nerve(l)).sum::<f32>() / 500.0;
        assert!(avg(Difficulty::Hard) < avg(Difficulty::Medium) && avg(Difficulty::Medium) < avg(Difficulty::Easy));
        let falls = (0..2000).filter(|_| nerve(Difficulty::Hard) < 0.0).count();
        assert!((20..260).contains(&falls), "{falls}");
    }
}
