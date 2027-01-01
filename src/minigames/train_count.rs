//! Pasajeros al tren: pasa a toda velocidad y hay que contar a la gente de las ventanillas.

use super::decor::*;
use super::shared::flurry;
use super::table::*;
use super::*;
use crate::avatar::spec::SKINS;
use crate::avatar::{Anim, AvatarAnim};
use crate::booth::dressed;
use crate::props;
use crate::textures::Tex;

/// Metros por segundo y largo de cada vagón con su enganche.
const SPEED: f32 = 10.5;
const CAR: f32 = 5.5;
/// Por dónde asoma la máquina y dónde está la boca del túnel.
const ENTRY: f32 = 15.0;
const TUNNEL: f32 = -9.2;
const TRACK: f32 = -2.1;
/// Pausa para que cada uno remate su cuenta y tiempo de suspense del cartel.
const LAST: f32 = 1.6;
const DRUMS: f32 = 2.0;

/// Pasajeros por vagón, de 0 a 3, con algún vagón vacío para despistar.
#[derive(Clone, Debug, PartialEq)]
struct Consist(Vec<u8>);

impl Consist {
    fn new(mut r: impl FnMut() -> f32) -> Self {
        let cars = 6 + (r() * 3.0) as usize;
        let mut v: Vec<u8> = (0..cars).map(|_| [0, 1, 1, 2, 2, 3, 3][(r() * 7.0) as usize % 7]).collect();
        // Siempre hay a quien contar.
        if v.iter().sum::<u8>() < 5 {
            v[1] = 3;
            v[3] = 2;
        }
        Self(v)
    }

    fn total(&self) -> i32 {
        self.0.iter().map(|c| *c as i32).sum()
    }

    /// Segundos hasta que el último vagón se mete en el túnel.
    fn passing(&self) -> f32 {
        (ENTRY - TUNNEL + CAR * (self.0.len() as f32 + 1.35)) / SPEED
    }
}

/// Separación en el andén: con ocho, un poco más juntos.
fn gap(n: usize) -> f32 {
    (9.6 / n as f32).min(1.45)
}

fn guess(total: i32, level: Difficulty) -> i32 {
    (total as f32 + gauss(0.0, by_level(level, [2.6, 1.6, 0.8]))).round().max(0.0) as i32
}

#[derive(Resource)]
struct Station {
    train: Consist,
    counts: Vec<i32>,
    guesses: Vec<i32>,
    smoke: f32,
    shown: bool,
    chug: f32,
}

#[derive(Component)]
struct Train;

pub fn plugin(app: &mut App) {
    install(app, MinigameId::TrainCount, setup, play);
}

/// Pasajero de busto, con cara: se le ve pasar, así que basta con pocos detalles.
fn passenger(g: &mut Geo, at: Vec3, k: usize) {
    let skin = hex(SKINS[(dice(k + 5) * SKINS.len() as f32) as usize % SKINS.len()]);
    let coat = PLAYER_COLORS[(dice(k + 9) * 8.0) as usize % 8];
    let hair = [hex(0x3a2a22), hex(0x7a4a2a), hex(0xe0b050), hex(0xb04a2a), hex(0xe8e4ea)][k % 5];
    g.tex(Tex::Cloth).ellipsoid_res(at + Vec3::Y * 0.12, Vec3::new(0.36, 0.42, 0.24), coat, 18, 11);
    g.tex(Tex::Skin).ellipsoid_res(at + Vec3::Y * 0.72, Vec3::new(0.27, 0.31, 0.27), skin, 22, 13);
    g.tex(Tex::Hair).ellipsoid_res(at + Vec3::new(0.0, 0.83, -0.05), Vec3::new(0.3, 0.27, 0.27), hair, 18, 10);
    g.tex(Tex::Plain);
    for s in [-1.0f32, 1.0] {
        g.ellipsoid_res(at + Vec3::new(s * 0.1, 0.73, 0.25), Vec3::new(0.035, 0.05, 0.02), COAL, 10, 7);
    }
    g.tube(&[at + Vec3::new(-0.09, 0.62, 0.245), at + Vec3::new(0.0, 0.585, 0.26), at + Vec3::new(0.09, 0.62, 0.245)], 0.018, hex(0xb0394a));
    match k % 4 {
        0 => { g.tex(Tex::Cloth).lathe(at + Vec3::Y * 0.95, &[(0.0, 0.0), (0.4, 0.0), (0.4, 0.04), (0.25, 0.05), (0.23, 0.22), (0.0, 0.24)], 22, hex(0x5a6fb8)); }
        1 => {
            // Saluda por la ventanilla.
            g.tex(Tex::Cloth).capsule(at + Vec3::new(0.3, 0.3, 0.1), at + Vec3::new(0.48, 0.72, 0.16), 0.08, 0.07, coat);
            g.tex(Tex::Skin).ball(at + Vec3::new(0.5, 0.84, 0.17), 0.09, skin);
        }
        2 => { g.tex(Tex::Cloth).torus(at + Vec3::Y * 0.44, 0.2, 0.08, lighten(coat, 0.5)); }
        _ => {}
    }
}

fn wheels(g: &mut Geo, xs: &[f32], r: f32) {
    for x in xs {
        for z in [-0.8f32, 0.86] {
            g.tex(Tex::Metal).cylinder_z(Vec3::new(*x, r, z), r, 0.07, hex(0x3d3a46));
            g.cylinder_z(Vec3::new(*x, r, z + 0.05), r * 0.62, 0.05, hex(0xb8463c));
            g.cylinder_z(Vec3::new(*x, r, z + 0.09), r * 0.2, 0.04, hex(0xe8c65a));
        }
    }
}

/// Vagón de madera con tres ventanillas enormes e iluminadas.
fn carriage(k: usize, people: u8) -> Geo {
    let mut g = Geo::new();
    let c = [hex(0xc8443c), hex(0x3f8f6a), hex(0x3f78b8), hex(0xd9983a)][k % 4];
    let half = CAR / 2.0 - 0.22;
    g.tex(Tex::Metal).block(Vec3::new(0.0, 0.55, 0.0), Vec3::new(CAR / 2.0, 0.09, 0.5), hex(0x3d3a46));
    wheels(&mut g, &[-1.9, -1.2, 1.2, 1.9], 0.34);
    g.tex(Tex::Wood);
    // Paredes abiertas por las ventanillas: zócalo, dintel y pilares.
    g.rounded_box(Vec3::new(0.0, 1.05, 0.0), Vec3::new(half, 0.42, 1.0), 0.05, c);
    g.block(Vec3::new(0.0, 2.88, 0.0), Vec3::new(half, 0.16, 1.0), c);
    g.block(Vec3::new(0.0, 1.5, 1.0), Vec3::new(half, 0.05, 0.05), hex(0xffe2a0));
    g.block(Vec3::new(0.0, 0.76, 1.01), Vec3::new(half, 0.035, 0.03), hex(0xffe2a0));
    for x in [-half + 0.12, -0.83, 0.83, half - 0.12] {
        g.block(Vec3::new(x, 2.1, 0.94), Vec3::new(0.13, 0.65, 0.06), c);
    }
    for s in [-1.0f32, 1.0] {
        g.block(Vec3::new(s * (half - 0.05), 2.1, 0.0), Vec3::new(0.05, 0.65, 0.95), c);
    }
    // Interior encendido.
    g.tex(Tex::Lamp).block(Vec3::new(0.0, 2.1, -0.8), Vec3::new(half - 0.08, 0.66, 0.03), hex(0xffe0a0));
    g.tex(Tex::Velvet).block(Vec3::new(0.0, 1.62, -0.62), Vec3::new(half - 0.12, 0.3, 0.1), hex(0xa83a4e));
    // Techo curvo con respiraderos.
    g.tex(Tex::Metal).surface(4, 16, false, |u, v| {
        let a = v * std::f32::consts::PI;
        Vec3::new((u - 0.5) * (CAR - 0.2), 3.02 + 0.42 * a.sin(), 1.12 * a.cos())
    }, |_, _| hex(0xe8e0d0));
    for x in [-1.3f32, 0.0, 1.3] {
        g.cylinder(Vec3::new(x, 3.4, 0.0), 0.14, 0.18, 0.03, hex(0xb8b0a4));
    }
    // La gente, repartida entre las ventanillas.
    let first = (dice(k * 7 + 3) * 3.0) as usize;
    for j in 0..people as usize {
        let w = (first + j) % 3;
        passenger(&mut g, Vec3::new((w as f32 - 1.0) * 1.66, 1.45, 0.38), k * 11 + j * 3 + 1);
    }
    g
}

/// Locomotora de vapor, de cara a -X. Va sola: el maquinista no cuenta porque no hay.
fn engine() -> Geo {
    let mut g = Geo::new();
    let c = hex(0x2f6f8f);
    g.tex(Tex::Metal).block(Vec3::new(0.0, 0.62, 0.0), Vec3::new(3.0, 0.12, 0.7), hex(0x3d3a46));
    wheels(&mut g, &[-0.9, 0.35, 1.6], 0.52);
    wheels(&mut g, &[-2.3], 0.3);
    let mut b = Geo::new();
    b.tex(Tex::Metal).cylinder(Vec3::ZERO, 0.85, 3.7, 0.12, c);
    for y in [0.5, 1.5, 2.5, 3.4] {
        b.torus(Vec3::Y * y, 0.86, 0.05, hex(0xe8c65a));
    }
    g.append(&b, Transform::from_xyz(0.95, 1.6, 0.0).with_rotation(Quat::from_rotation_z(std::f32::consts::FRAC_PI_2)));
    g.tex(Tex::Lamp).append(&{ let mut l = Geo::new(); l.tex(Tex::Lamp).ball(Vec3::ZERO, 0.24, hex(0xfff2c0)); l }, xyz(-2.86, 1.85, 0.0));
    g.tex(Tex::Metal).lathe(Vec3::new(-2.1, 2.3, 0.0), &[(0.22, 0.0), (0.2, 0.6), (0.36, 0.95), (0.36, 1.05), (0.0, 1.05)], 24, hex(0x3d3a46));
    g.lathe(Vec3::new(-0.8, 2.35, 0.0), &[(0.32, 0.0), (0.3, 0.35), (0.0, 0.52)], 24, hex(0xe8c65a));
    g.tex(Tex::Wood).rounded_box(Vec3::new(2.1, 1.9, 0.0), Vec3::new(0.85, 1.2, 0.98), 0.08, hex(0xc8443c));
    g.tex(Tex::Plain).rounded_box(Vec3::new(2.1, 2.45, 0.96), Vec3::new(0.5, 0.36, 0.05), 0.08, hex(0x2c3448));
    g.tex(Tex::Metal).rounded_box(Vec3::new(2.05, 3.18, 0.0), Vec3::new(1.1, 0.09, 1.15), 0.06, hex(0xe8e0d0));
    // Rastrillo delantero.
    for k in 0..7 {
        g.capsule(Vec3::new(-3.0, 0.62, -0.6 + k as f32 * 0.2), Vec3::new(-3.55, 0.12, -0.75 + k as f32 * 0.25), 0.04, 0.04, hex(0xe8c65a));
    }
    g
}

fn train(kit: &mut Kit, c: &Consist, x: f32) -> Entity {
    let mut kids = vec![kit.toy(engine(), Transform::IDENTITY)];
    for (k, p) in c.0.iter().enumerate() {
        kids.push(kit.toy(carriage(k, *p), xyz(3.15 + CAR * (k as f32 + 0.5), 0.0, 0.0)));
    }
    let root = kit.root(xyz(x, 0.14, TRACK));
    kit.adopt(root, &kids);
    root
}

/// Estación de pueblo al atardecer, con su túnel.
fn scenery(kit: &mut Kit) -> Vec<Entity> {
    let set = kit.scenery("train_count", 0, || {
        let mut g = Geo::new();
        ground(&mut g, Tex::Grass, -0.06, 80.0, hex(0xd8d88a));
        // Vías.
        g.tex(Tex::Rock).block(Vec3::new(4.0, -0.02, TRACK), Vec3::new(34.0, 0.07, 1.5), hex(0xb8a898));
        for k in 0..62 {
            g.tex(Tex::Wood).block(Vec3::new(-28.0 + k as f32, 0.07, TRACK), Vec3::new(0.17, 0.05, 1.15), WALNUT);
        }
        for z in [-0.75, 0.75] {
            g.tex(Tex::Metal).block(Vec3::new(4.0, 0.15, TRACK + z), Vec3::new(34.0, 0.05, 0.05), hex(0xb8bcc8));
        }
        // Andén de ladrillo y piedra.
        g.tex(Tex::Brick).block(Vec3::new(2.0, 0.24, 2.6), Vec3::new(17.0, 0.24, 3.1), hex(0xffe0d0));
        g.tex(Tex::Masonry).block(Vec3::new(2.0, 0.5, 2.6), Vec3::new(17.05, 0.05, 3.15), hex(0xf0e2cc));
        g.tex(Tex::Plain).block(Vec3::new(2.0, 0.556, -0.15), Vec3::new(17.0, 0.006, 0.09), hex(0xffd23a));
        // Edificio de la estación, al otro lado de las vías.
        g.append(&house(4.6, 4.4, hex(0xffd9b0), 1), xyz(-2.6, 0.0, -6.8));
        g.append(&house(3.4, 3.4, hex(0xf6b8b0), 2), xyz(2.2, 0.0, -7.0));
        g.append(&house(3.8, 5.0, hex(0xb8d8e0), 3), xyz(6.6, 0.0, -7.4));
        g.append(&house(3.4, 3.6, hex(0xffe6a8), 4), xyz(11.0, 0.0, -7.2));
        // Reloj de torre.
        g.tex(Tex::Brick).block(Vec3::new(-0.2, 3.4, -7.6), Vec3::new(0.85, 3.4, 0.85), hex(0xffe0d0));
        g.tex(Tex::Plain).cylinder_z(Vec3::new(-0.2, 6.0, -6.72), 0.62, 0.06, CREAM);
        g.tex(Tex::Wood).torus_oriented(Vec3::new(-0.2, 6.0, -6.66), Quat::from_rotation_x(1.571), 0.62, 0.07, WALNUT);
        g.capsule(Vec3::new(-0.2, 6.0, -6.62), Vec3::new(-0.2, 6.42, -6.62), 0.035, 0.03, COAL).capsule(Vec3::new(-0.2, 6.0, -6.62), Vec3::new(0.08, 5.86, -6.62), 0.04, 0.035, COAL);
        g.tex(Tex::Brick).lathe(Vec3::new(-0.2, 6.8, -7.6), &[(1.35, 0.0), (0.0, 1.6)], 4, hex(0xd8694a));
        // Mobiliario del andén.
        for x in [-5.6, 9.4] {
            g.append(&bench(), put(x, 0.55, 4.0, 2.9, 1.1));
        }
        for x in [-7.4, 7.4, 13.0] {
            g.append(&lamp_post(), xyz(x, 0.55, 0.9));
        }
        for (x, z, s, c) in [(7.0, 3.6, 0.8, hex(0x9a5f30)), (7.9, 3.9, 0.6, hex(0xc8443c)), (-7.4, 3.5, 0.7, hex(0x3f78b8))] {
            // Maletas con sus correas.
            g.tex(Tex::Bark).rounded_box(Vec3::new(x, 0.55 + 0.36 * s, z), Vec3::new(0.55, 0.36, 0.22) * s, 0.07, c);
            for k in [-0.28, 0.28] {
                g.tex(Tex::Cloth).block(Vec3::new(x + k * s, 0.55 + 0.36 * s, z), Vec3::new(0.05, 0.37, 0.23) * s, CREAM);
            }
            g.tube(&(0..=6).map(|i| { let a = i as f32 / 6.0 * std::f32::consts::PI; Vec3::new(x + a.cos() * 0.16 * s, 0.55 + 0.72 * s + a.sin() * 0.12 * s, z) }).collect::<Vec<_>>(), 0.03 * s, WALNUT);
        }
        for x in [-3.4, 4.6] {
            g.tex(Tex::Concrete).lathe(Vec3::new(x, 0.55, 4.6), &[(0.0, 0.0), (0.4, 0.0), (0.55, 0.5), (0.45, 0.5), (0.0, 0.42)], 22, hex(0xe0b08a));
            g.append(&props::flowers(hex(0xff7ab0), x), put(x, 0.95, 4.6, 0.0, 1.4));
        }
        // Guirnalda de farola a farola, por detrás de la vía, y carrito de equipajes.
        for x in [-7.4f32, 0.0, 7.4] {
            g.append(&lamp_post(), xyz(x, 0.0, -4.4).with_scale(Vec3::splat(1.35)));
        }
        string_lights(&mut g, Vec3::new(-7.4, 4.5, -4.4), Vec3::new(0.0, 4.5, -4.4), 0.45);
        string_lights(&mut g, Vec3::new(0.0, 4.5, -4.4), Vec3::new(7.4, 4.5, -4.4), 0.45);
        let mut cart = Geo::new();
        cart.tex(Tex::Wood).rounded_box(Vec3::Y * 0.42, Vec3::new(0.95, 0.07, 0.5), 0.03, OAK);
        cart.tex(Tex::Metal).tube(&[Vec3::new(0.95, 0.42, -0.4), Vec3::new(1.25, 1.35, -0.4), Vec3::new(1.25, 1.35, 0.4), Vec3::new(0.95, 0.42, 0.4)], 0.045, hex(0xe8c65a));
        for x in [-0.6f32, 0.6] {
            cart.cylinder_z(Vec3::new(x, 0.2, 0.5), 0.2, 0.05, COAL).cylinder_z(Vec3::new(x, 0.2, -0.5), 0.2, 0.05, COAL);
        }
        for (x, y, w, h, c) in [(-0.35f32, 0.77f32, 0.5f32, 0.28f32, hex(0x3f8f6a)), (0.5, 0.71, 0.32, 0.22, hex(0xd9983a)), (-0.2, 1.24, 0.36, 0.19, hex(0xb8463c))] {
            cart.tex(Tex::Bark).rounded_box(Vec3::new(x, y, 0.0), Vec3::new(w, h, 0.32), 0.07, c);
            for s in [-0.55f32, 0.55] {
                cart.tex(Tex::Cloth).block(Vec3::new(x + s * w, y, 0.0), Vec3::new(0.045, h + 0.012, 0.332), CREAM);
            }
        }
        g.append(&cart, put(-5.9, 0.55, 2.2, 0.45, 1.0));
        // Túnel en la montaña.
        g.tex(Tex::Grass).ellipsoid(Vec3::new(TUNNEL - 12.6, -1.0, TRACK - 2.0), Vec3::new(13.5, 9.6, 10.0), hex(0xc4d07a));
        let ring = |r: f32, z: f32| (0..=20).map(|k| { let a = std::f32::consts::PI * k as f32 / 20.0; Vec3::new(TUNNEL + z, 1.95 + a.sin() * r, TRACK + a.cos() * r) }).collect::<Vec<_>>();
        let face: Vec<Vec2> = [Vec2::new(-3.0, -0.2)].into_iter().chain([Vec2::new(3.0, -0.2), Vec2::new(3.0, 4.3), Vec2::new(1.6, 5.2), Vec2::new(-1.6, 5.2), Vec2::new(-3.0, 4.3)]).collect();
        g.tex(Tex::Masonry).prism(&face, 2.2, Transform::from_xyz(TUNNEL - 1.3, 0.0, TRACK).with_rotation(Quat::from_rotation_y(std::f32::consts::FRAC_PI_2)), hex(0xe0cdb4));
        let dark: Vec<Vec2> = [Vec2::new(-1.75, 0.0), Vec2::new(1.75, 0.0)].into_iter().chain((0..=16).map(|k| { let a = std::f32::consts::PI * k as f32 / 16.0; Vec2::new(a.cos() * 1.75, 1.95 + a.sin() * 1.75) })).collect();
        g.tex(Tex::Plain).prism(&dark, 0.06, Transform::from_xyz(TUNNEL - 0.17, 0.08, TRACK).with_rotation(Quat::from_rotation_y(std::f32::consts::FRAC_PI_2)), hex(0x1a1520));
        g.tex(Tex::Brick).tube(&ring(1.92, -0.1), 0.22, hex(0xffd8c4));
        for s in [-1.0f32, 1.0] {
            g.block(Vec3::new(TUNNEL - 0.1, 0.98, TRACK + s * 1.92), Vec3::new(0.2, 0.98, 0.2), hex(0xffd8c4));
        }
        // Árboles, vallas y colinas.
        grove(&mut g, 26, 20, [-24.0, 34.0, -24.0, -11.0], 1.25, false, |p| p.x < -9.0);
        grove(&mut g, 8, 70, [13.0, 24.0, -9.0, -5.0], 1.1, false, |_| false);
        grove(&mut g, 7, 90, [-20.0, -11.0, 4.0, 8.0], 1.0, false, |_| false);
        hills(&mut g, Tex::Grass, 0.0, -36.0, hex(0xc9c878));
        for k in 0..30 {
            let x = -8.0 + k as f32 * 0.95;
            g.tex(Tex::Wood).rounded_box(Vec3::new(x, 0.42, -4.7), Vec3::new(0.07, 0.46, 0.04), 0.03, CREAM);
        }
        for y in [0.32, 0.66] {
            g.block(Vec3::new(5.8, y, -4.75), Vec3::new(14.0, 0.045, 0.03), CREAM);
        }
        g
    });
    let mut kids = vec![set];
    kids.extend(crate::sky::spawn(kit, hex(0xffd0a0), hex(0x8a78d0)));
    kids.extend(great_sun(kit, Vec3::new(16.0, 15.0, -120.0), 13.0, hex(0xffc46a)));
    kids.extend(flurry(kit, 40, hex(0xffe0a0), Vec3::new(9.0, 6.0, 4.0), -0.15, 0.03));
    for x in [-7.4, 7.4] {
        kids.push(lamp(kit, Vec3::new(x, 3.3, 1.2), hex(0xffc67a), 260_000.0, 8.0));
    }
    kids
}

/// Cartel colgado donde sale el número exacto.
fn sign() -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Wood).rounded_box(Vec3::ZERO, Vec3::new(2.3, 0.95, 0.12), 0.1, WALNUT);
    g.rounded_box(Vec3::Z * 0.08, Vec3::new(2.12, 0.78, 0.09), 0.08, hex(0x2f6f5f));
    for s in [-1.0f32, 1.0] {
        g.tex(Tex::Metal).capsule(Vec3::new(s * 1.7, 1.0, 0.0), Vec3::new(s * 1.7, 5.0, 0.0), 0.05, 0.05, hex(0x3d3a46));
        for k in 0..5 {
            g.tex(Tex::Lamp).ball(Vec3::new(-2.0 + k as f32, s * 0.86, 0.16), 0.07, hex(0xffe39a));
        }
    }
    g
}

const SIGN: Vec3 = Vec3::new(0.0, 4.05, -0.6);

#[derive(Component)]
struct Sign;

fn setup(mut kit: Kit, session: Res<Session>, lobby: Res<Lobby>, mut rig: ResMut<CameraRig>) {
    let root = scene_root(&mut kit);
    let n = session.len();
    let mut kids = scenery(&mut kit);
    let c = Consist::new(rand::random);
    let t = train(&mut kit, &c, 60.0);
    kit.commands.entity(t).insert(Train);
    let b = kit.toy(sign(), Transform::from_translation(SIGN + Vec3::Y * 7.0));
    kit.commands.entity(b).insert(Sign);
    kids.extend([t, b]);
    for (i, x) in row(n, gap(n)).into_iter().enumerate() {
        kids.push(player(&mut kit, &session, i, put(x, 0.55, 1.35, std::f32::consts::PI - x * 0.05, 0.9), Anim::Idle));
        let mut h = Geo::new();
        halo(&mut h, Vec3::new(x, 0.55, 1.35), 0.48, i);
        kids.push(kit.toy(h, Transform::IDENTITY));
    }
    kit.adopt(root, &kids);
    premiere(&mut kit, &mut rig, &[(Vec3::new(5.4, 1.5, 3.0), Vec3::new(TUNNEL, 2.2, TRACK), 0.62), (Vec3::new(4.2, 2.6, 7.6), Vec3::new(-1.2, 2.2, -1.6), 0.64)], (Vec3::new(0.0, 5.0, 10.4), Vec3::new(0.0, 2.0, -2.0), 0.6));
    let guesses = (0..n).map(|_| guess(c.total(), lobby.difficulty)).collect();
    kit.commands.insert_resource(Station { train: c, counts: vec![0; n], guesses, smoke: 0.0, shown: false, chug: 0.0 });
}

fn play(mut kit: Kit, mut table: Table, mut s: ResMut<Station>, mut moving: Query<&mut Transform, (With<Train>, Without<Sign>)>, mut board: Query<&mut Transform, (With<Sign>, Without<Train>)>, mut actors: Query<(&Actor, &mut Transform, &mut AvatarAnim), (Without<Train>, Without<Sign>)>) {
    let s = &mut *s;
    let (n, t, dt) = (table.n(), table.t(), table.dt());
    let gone = s.train.passing();
    let end = gone + LAST;
    let x = ENTRY - SPEED * t;
    for mut at in &mut moving {
        at.translation.x = x;
        at.translation.y = 0.14 + 0.02 * (t * 31.0).sin();
    }
    s.smoke += dt;
    s.chug += dt;
    if x > TUNNEL + 2.0 && s.smoke > 0.09 {
        s.smoke = 0.0;
        burst(&mut kit, Vec3::new(x - 2.1, 3.7, TRACK), Color::WHITE, 3, 0.3, 1.5);
    }
    if t < gone && s.chug > 0.8 {
        s.chug = 0.0;
        sfx(&mut kit.commands, Sfx::Train);
    }
    if t < end {
        for i in table.pressed() {
            s.counts[i] += 1;
            sfx(&mut kit.commands, Sfx::Tick);
        }
        table.clock(if t < gone { "¡Cuenta a los pasajeros!".to_string() } else { "¡Última oportunidad!".into() });
        for i in 0..n {
            table.score(i, "Contando…");
            let c = s.counts[i];
            table.button(i, if c == 0 { "Pulsa una vez por pasajero".into() } else { format!("Llevas {c}") }, true);
        }
        for (_, _, mut a) in &mut actors {
            a.play(if t < gone { Anim::Idle } else { Anim::Think });
        }
        return;
    }
    // Baja el cartel y, tras el redoble, sale el número.
    let k = ((t - end) / 0.6).clamp(0.0, 1.0);
    for mut at in &mut board {
        let bounce = (k * std::f32::consts::PI * 2.5).sin() * (1.0 - k) * 0.5;
        at.translation = SIGN + Vec3::Y * (7.0 * (1.0 - k) * (1.0 - k) + bounce);
    }
    // Se vuelven a cámara para dar la cara, y la cámara se acerca al cartel.
    for (_, mut at, _) in &mut actors {
        at.rotation = at.rotation.slerp(Quat::IDENTITY, 1.0 - (-5.0 * dt).exp());
    }
    table.rig.speed = 1.6;
    table.rig.aim(Vec3::new(0.0, 3.5, 9.8), Vec3::new(0.0, 2.55, -1.0), 0.58);
    let total = s.train.total();
    let left = end + 0.6 + DRUMS - t;
    let bets: Vec<i32> = (0..n).map(|i| if table.bot(i) { s.guesses[i] } else { s.counts[i] }).collect();
    for (i, b) in bets.iter().enumerate() {
        table.score(i, format!("Dice {b}"));
        table.button(i, format!("Has contado {b}"), false);
    }
    if left > 0.0 {
        table.clock("¿Cuántos eran?");
        if k >= 1.0 && s.chug > 0.14 {
            s.chug = 0.0;
            sfx(&mut kit.commands, Sfx::Tick);
            // Baraja números para dar emoción.
            pop_text(&mut kit, SIGN + Vec3::Z * 0.3, &rand::random_range(3..24).to_string(), 84.0, hex(0xd8e8dc), 0.13);
        }
        return;
    }
    table.clock(format!("Eran {total}"));
    if !s.shown {
        s.shown = true;
        sfx(&mut kit.commands, Sfx::Good);
        sfx(&mut kit.commands, Sfx::Bell);
        pop_text(&mut kit, SIGN + Vec3::Z * 0.3, &total.to_string(), 96.0, GOLD, 6.0);
        let best = bets.iter().map(|b| (b - total).abs()).min().unwrap_or(0);
        let xs = row(n, gap(n));
        for (i, b) in bets.iter().enumerate() {
            let off = (b - total).abs();
            table.record(i, off as f32);
            let text = if off == 0 { "¡Exacto!".into() } else if *b > total { format!("+{off}") } else { format!("-{off}") };
            pop_text(&mut kit, Vec3::new(xs[i], 2.8, 1.35), &text, 30.0, accent(i), 6.0);
            if off == best {
                burst(&mut kit, Vec3::new(xs[i], 2.4, 1.35), GOLD, 14, 0.09, 3.0);
            }
        }
        for (a, _, mut anim) in &mut actors {
            anim.play(if (bets[a.0] - total).abs() == best { Anim::Party } else { Anim::Sad });
        }
    }
    if left < -2.6 {
        table.run.finish(outcomes(&bets, total));
    }
}

/// Gana quien más se acerca.
fn outcomes(bets: &[i32], total: i32) -> Vec<Outcome> {
    places(&bets.iter().map(|b| (b - total).abs()).collect::<Vec<_>>())
        .into_iter()
        .zip(bets)
        .map(|(place, b)| Outcome { place, detail: if *b == total { format!("Dijo {b}: ¡exacto!") } else { format!("Dijo {b} y eran {total}") } })
        .collect()
}

pub fn miniature(kit: &mut Kit, kids: &mut Vec<Entity>) -> (Vec3, Vec3, f32, Color) {
    kids.extend(scenery(kit));
    kids.push(train(kit, &Consist(vec![2, 3, 1]), -1.6));
    for (i, x) in [-2.4, 3.2].into_iter().enumerate() {
        kids.push(kit.avatar_playing(&dressed(i + 6, [3, 0][i]), put(x, 0.55, 1.35, 2.6 - i as f32 * 5.0, 0.9), Anim::Wave, i as f32));
    }
    (Vec3::new(1.0, 3.2, 8.4), Vec3::new(0.6, 2.1, -2.0), 0.6, hex(0xffcfa0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trains_are_short_and_have_someone_aboard() {
        for _ in 0..300 {
            let c = Consist::new(rand::random);
            assert!((6..=8).contains(&c.0.len()) && c.0.iter().all(|p| *p <= 3));
            assert!((5..=24).contains(&c.total()));
            assert!((4.0..9.0).contains(&c.passing()), "{}", c.passing());
        }
    }

    #[test]
    fn closest_guess_wins_either_way() {
        let o = outcomes(&[10, 13, 12, 15], 12);
        assert_eq!(o.iter().map(|o| o.place).collect::<Vec<_>>(), [3, 2, 1, 4]);
        assert_eq!(o[2].detail, "Dijo 12: ¡exacto!");
        let o = outcomes(&[11, 13], 12);
        assert!(o.iter().all(|o| o.place == 1), "a la misma distancia, empate");
    }

    #[test]
    fn better_bots_count_better() {
        let err = |l| (0..2000).map(|_| (guess(12, l) - 12).abs()).sum::<i32>();
        assert!(err(Difficulty::Hard) < err(Difficulty::Medium) && err(Difficulty::Medium) < err(Difficulty::Easy));
    }
}
