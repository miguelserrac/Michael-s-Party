//! Lucha de focos: un único haz de luz y demasiadas estrellas.

use super::decor::*;
use super::shared::*;
use super::table::*;
use super::*;
use std::f32::consts::FRAC_PI_2;

use crate::avatar::{Anim, AvatarAnim};
use crate::booth::dressed;
use crate::props;
use crate::sky::{Look, Mood};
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

/// Ciudad de noche recortada en madera, en dos filas, con sus ventanas encendidas.
fn skyline(g: &mut Geo) {
    for (row, (z, c, top)) in [(-8.5f32, hex(0x3b2f86), 2.5f32), (-8.1, hex(0x5a3f9e), 1.5)].into_iter().enumerate() {
        for k in 0..13usize {
            let id = row * 20 + k;
            let (x, h) = (-7.4 + k as f32 * 1.24 + 0.4 * row as f32, top + 1.3 * dice(id + 3));
            g.tex(Tex::Wood).block(Vec3::new(x, h / 2.0, z), Vec3::new(0.56, h / 2.0, 0.05), mix(c, hex(0x8a4fae), 0.35 * dice(id)));
            match id % 3 {
                0 => { g.prism(&[Vec2::new(-0.62, 0.0), Vec2::new(0.62, 0.0), Vec2::new(0.0, 0.5)], 0.1, xyz(x, h, z), darken(c, 0.15)); }
                1 => { g.capsule(Vec3::new(x, h, z), Vec3::new(x, h + 0.55, z), 0.03, 0.015, darken(c, 0.2)); }
                _ => { g.block(Vec3::new(x + 0.2, h + 0.15, z), Vec3::new(0.14, 0.16, 0.05), darken(c, 0.15)); }
            }
            for j in 0..(h / 0.42) as usize * 3 {
                if dice(id * 31 + j) > 0.45 {
                    g.tex(Tex::Lamp).block(Vec3::new(x - 0.32 + 0.32 * (j % 3) as f32, 0.3 + 0.42 * (j / 3) as f32, z + 0.055), Vec3::new(0.085, 0.12, 0.01), if dice(id * 7 + j) > 0.2 { hex(0xffd27a) } else { hex(0x8fe0ff) });
                }
            }
        }
    }
}

/// Tarima de la orquesta: piano de cola, batería y contrabajo.
fn bandstand(g: &mut Geo) {
    g.tex(Tex::Wood).rounded_box(Vec3::new(0.0, 0.24, -6.7), Vec3::new(5.0, 0.26, 1.15), 0.06, hex(0x8a3a4a));
    g.tex(Tex::Plain).block(Vec3::new(0.0, 0.42, -5.54), Vec3::new(4.95, 0.03, 0.02), GOLD);
    for k in 0..17 {
        g.tex(Tex::Lamp).ball(Vec3::new(-4.72 + k as f32 * 0.59, 0.24, -5.52), 0.06, four(k));
    }
    // Piano, con el teclado hacia su pianista (a la izquierda) y la tapa levantada.
    let shape = [Vec2::new(-0.8, -0.75), Vec2::new(0.8, -0.75), Vec2::new(0.8, -0.1), Vec2::new(0.5, 0.35), Vec2::new(0.05, 0.6), Vec2::new(-0.2, 1.15), Vec2::new(-0.6, 1.25), Vec2::new(-0.8, 1.05)];
    let mut p = Geo::new();
    let flat = Quat::from_rotation_x(-FRAC_PI_2);
    p.tex(Tex::Plain).prism(&shape, 0.3, xyz(0.0, 0.78, 0.0).with_rotation(flat), COAL);
    p.prism(&shape.map(|v| v * 0.93), 0.02, xyz(0.0, 0.935, 0.0).with_rotation(flat), hex(0xc98a3e));
    p.prism(&shape, 0.04, Transform::from_xyz(-0.8, 0.95, 0.0).with_rotation(Quat::from_rotation_z(0.75)) * xyz(0.8, 0.0, 0.0).with_rotation(flat), COAL);
    p.tex(Tex::Wood).capsule(Vec3::new(0.6, 0.9, -0.2), Vec3::new(0.35, 1.7, -0.2), 0.02, 0.02, COAL);
    p.tex(Tex::Plain).block(Vec3::new(0.0, 0.85, 0.86), Vec3::new(0.72, 0.03, 0.13), Color::WHITE);
    for k in 0..10 {
        p.block(Vec3::new(-0.62 + k as f32 * 0.138, 0.89, 0.81), Vec3::new(0.03, 0.02, 0.075), COAL);
    }
    for (x, z) in [(-0.65f32, 0.6f32), (0.65, 0.6), (-0.4, -0.9)] {
        p.tex(Tex::Wood).capsule(Vec3::new(x, 0.03, z), Vec3::new(x, 0.65, z), 0.05, 0.07, COAL);
    }
    g.append(&p, put(-2.75, 0.5, -6.5, -FRAC_PI_2, 1.0));
    // Batería.
    let (red, rim) = (hex(0xe0404e), hex(0xe8e4ee));
    let mut d = Geo::new();
    d.tex(Tex::Plain).cylinder_z(Vec3::new(0.0, 0.45, 0.0), 0.45, 0.22, red).cylinder_z(Vec3::new(0.0, 0.45, 0.21), 0.4, 0.03, CREAM);
    d.append(&star(0.22, GOLD), xyz(0.0, 0.45, 0.25));
    d.tex(Tex::Metal).torus_oriented(Vec3::new(0.0, 0.45, 0.23), Quat::from_rotation_x(FRAC_PI_2), 0.44, 0.03, rim);
    for (x, y, r) in [(-0.3f32, 0.95f32, 0.2f32), (0.3, 0.95, 0.22), (-0.78, 0.5, 0.25), (0.82, 0.38, 0.3)] {
        d.tex(Tex::Plain).cylinder(Vec3::new(x, y, -0.05), r, 0.24, 0.03, red).cylinder(Vec3::new(x, y + 0.235, -0.05), r * 0.92, 0.02, 0.01, CREAM);
        if y < 0.6 {
            d.tex(Tex::Metal).capsule(Vec3::new(x, 0.0, -0.05), Vec3::new(x, y, -0.05), 0.03, 0.03, rim);
        }
    }
    for (x, y) in [(-1.05f32, 1.35f32), (1.1, 1.45)] {
        d.tex(Tex::Metal).capsule(Vec3::new(x, 0.0, -0.1), Vec3::new(x, y, -0.1), 0.025, 0.02, rim);
        d.lathe(Vec3::new(x, y, -0.1), &[(0.38, -0.04), (0.08, 0.03), (0.0, 0.07)], 24, GOLD).lathe(Vec3::new(x, y - 0.01, -0.1), &[(0.0, 0.05), (0.08, 0.02), (0.38, -0.045)], 24, GOLD);
    }
    g.append(&d, xyz(0.0, 0.5, -6.3));
    // Contrabajo.
    let mut b = Geo::new();
    b.tex(Tex::Wood);
    for (y, r, d) in [(0.5f32, 0.42f32, 0.16f32), (1.02, 0.32, 0.14), (0.78, 0.25, 0.15)] {
        b.ellipsoid(Vec3::Y * y, Vec3::new(r, r * 1.02, d), hex(0xb5652e));
    }
    b.capsule(Vec3::new(0.0, 1.2, 0.08), Vec3::new(0.0, 2.05, 0.02), 0.05, 0.04, hex(0x4a2a1e)).ball(Vec3::new(0.0, 2.12, 0.0), 0.08, hex(0x8a4a24));
    for x in [-0.03f32, 0.0, 0.03] {
        b.tex(Tex::Plain).capsule(Vec3::new(x, 0.35, 0.17), Vec3::new(x * 0.7, 2.0, 0.07), 0.006, 0.006, CREAM);
    }
    b.tex(Tex::Wood).block(Vec3::new(0.0, 0.62, 0.17), Vec3::new(0.12, 0.05, 0.03), CREAM);
    g.append(&b, put(3.15, 0.5, -6.35, -0.25, 1.0).with_rotation(Quat::from_rotation_y(-0.25) * Quat::from_rotation_z(-0.1)));
}

fn scenery(kit: &mut Kit) -> Vec<Entity> {
    let set = kit.scenery("spotlight_fight", 0, || {
        let mut g = Geo::new();
        // Tarima de tablas, canto dorado y candilejas.
        for k in 0..19 {
            let x = -8.55 + k as f32 * 0.95;
            g.tex(Tex::Wood).block(Vec3::new(x, -0.1, -2.0), Vec3::new(0.465, 0.1, 6.8), mix(hex(0xa06a42), hex(0xc58c5a), dice(k)));
        }
        g.tex(Tex::Wood).rounded_box(Vec3::new(0.0, -0.75, 4.75), Vec3::new(9.2, 0.72, 0.14), 0.06, hex(0x7a3a2a));
        for k in 0..15 {
            let x = -8.4 + k as f32 * 1.2;
            g.tex(Tex::Plain).ball(Vec3::new(x, -0.62, 4.9), 0.13, GOLD);
            g.tex(Tex::Metal).lathe(Vec3::new(x, 0.0, 4.55), &[(0.2, 0.0), (0.2, 0.08), (0.14, 0.2), (0.0, 0.2)], 14, hex(0xc99a3a));
            g.tex(Tex::Lamp).ball(Vec3::new(x, 0.16, 4.5), 0.09, hex(0xffe9b0));
        }
        // El sello de la compañía, pintado en las tablas.
        g.tex(Tex::Wood).lathe(Vec3::Y * 0.004, &[(2.75, 0.0), (2.55, 0.0)], 56, hex(0x7a3a2a)).lathe(Vec3::Y * 0.005, &[(2.42, 0.0), (2.36, 0.0)], 56, hex(0xe0b050));
        g.prism(&star_outline(5, 1.9, 0.86), 0.008, xyz(0.0, 0.002, 0.0).with_rotation(Quat::from_rotation_x(-FRAC_PI_2)), hex(0xc98a3e));
        // El telón de boca, abierto: detrás hay una ciudad de cartón piedra y una orquesta.
        for s in [-1.0f32, 1.0] {
            g.append(&curtain(4.0, 9.0, hex(0xb3222f)), xyz(s * 7.9, -0.1, -5.2));
            g.append(&curtain(2.2, 9.0, hex(0x8f1a2a)), xyz(s * 6.4, -0.1, -5.7));
            g.tex(Tex::Cloth).torus_oriented(Vec3::new(s * 7.6, 2.3, -5.2), Quat::from_rotation_z(s * 0.12), 1.7, 0.09, GOLD);
        }
        skyline(&mut g);
        bandstand(&mut g);
        // Bambalina y laterales recogidos.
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
            g.append(&if k == 0 { props::chest() } else { gift(Vec3::new(0.5, 0.42, 0.5), hex(0x7a5cf0), GOLD) }, put(x, 0.0, z, -0.4 * x.signum(), 1.0));
        }
        // Patio de butacas, a oscuras.
        for r in 0..2 {
            for k in 0..15 {
                let (x, z) = (-9.1 + k as f32 * 1.3 + 0.6 * r as f32, 7.4 + r as f32 * 1.3);
                g.tex(Tex::Velvet).rounded_box(Vec3::new(x, -1.7, z), Vec3::new(0.5, 0.6, 0.16), 0.14, hex(0x8a2230));
            }
        }
        g.tex(Tex::Velvet).disc(Vec3::Y * -2.6, 60.0, hex(0x3a1a2e));
        g
    });
    let mut kids = vec![set];
    kids.push(kit.gradient_backdrop(Vec2::new(24.0, 11.0), &[(0.0, hex(0xe0609a)), (0.18, hex(0xa045a8)), (0.42, hex(0x4a2f94)), (1.0, hex(0x1a1a58))], 0.75, xyz(0.0, 5.3, -8.75)));
    // La luna y las estrellas cuelgan de sus cuerdas.
    let mut hung = |kit: &mut Kit, g: Geo, at: Vec3, k: usize| {
        let e = kit.toy(g, Transform::from_translation(at));
        kit.commands.entity(e).insert((NotShadowCaster, Sway { base: Quat::IDENTITY, axis: Vec3::Z, amp: 0.05, speed: 0.7 + 0.3 * dice(k), phase: k as f32 * 1.7 }));
        kids.push(e);
    };
    let cord = |y: f32| { let mut g = Geo::new(); g.tex(Tex::Cloth).capsule(Vec3::ZERO, Vec3::Y * y, 0.015, 0.015, CREAM); g };
    for (k, (x, y)) in [(-1.6f32, 4.7f32), (0.2, 5.1), (1.7, 4.3), (4.7, 4.9), (-5.2, 4.8), (-0.5, 3.9), (5.4, 3.7)].into_iter().enumerate() {
        let mut g = cord(8.0 - y);
        g.append(&star(0.2 + 0.12 * dice(k), hex(0xffe08a)), Transform::IDENTITY);
        hung(kit, g, Vec3::new(x, y, -8.0 + 0.3 * dice(k + 4)), k);
    }
    let mut g = cord(4.0);
    g.append(&moon(hex(0xfff0b8)), Transform::from_scale(Vec3::splat(0.95)));
    hung(kit, g, Vec3::new(3.3, 4.2, -7.9), 9);
    // Los pingüinos de la orquesta, cada uno a su compás.
    for (k, (x, y, z, yaw)) in [(-4.05f32, 0.5f32, -6.35f32, 1.57f32), (0.0, 0.75, -7.0, 0.0), (2.72, 0.5, -6.7, 0.35), (-1.7, 0.5, -6.0, 0.25)].into_iter().enumerate() {
        let mut g = penguin(PLAYER_COLORS[k * 2 + 1]);
        g.tex(Tex::Velvet).cylinder(Vec3::Y * 1.0, 0.24, 0.03, 0.01, COAL).cylinder(Vec3::Y * 1.02, 0.16, 0.22, 0.02, COAL);
        if k == 3 {
            // Trompeta.
            g.tex(Tex::Metal).capsule(Vec3::new(0.0, 0.74, 0.3), Vec3::new(0.0, 0.8, 0.75), 0.03, 0.03, GOLD).append(Geo::new().tex(Tex::Metal).lathe(Vec3::ZERO, &[(0.03, 0.0), (0.06, 0.12), (0.17, 0.22), (0.14, 0.21), (0.0, 0.1)], 16, GOLD), xyz(0.0, 0.8, 0.72).with_rotation(Quat::from_rotation_x(1.45)));
        }
        let e = kit.toy(g, put(x, y, z, yaw, 1.05));
        kit.commands.entity(e).insert(Sway { base: Quat::from_rotation_y(yaw), axis: Vec3::Z, amp: 0.13, speed: 5.2, phase: k as f32 * 1.1 });
        kids.push(e);
    }
    for (x, c) in [(-3.4f32, hex(0xff6fb0)), (3.2, hex(0x6fa0ff))] {
        kids.push(lamp(kit, Vec3::new(x, 3.6, -5.6), c, 420_000.0, 7.0));
    }
    // Las candilejas alumbran de abajo arriba.
    for x in [-5.0f32, 5.0] {
        kids.push(lamp(kit, Vec3::new(x, 0.7, 4.9), hex(0xffc070), 260_000.0, 7.5));
    }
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

fn setup(mut kit: Kit, session: Res<Session>, lobby: Res<Lobby>, mut rig: ResMut<CameraRig>, mut mood: ResMut<Mood>) {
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
    // Teatro en penumbra: aquí solo brilla quien está bajo el foco.
    mood.cut(Look { lux: 3_300.0, ambient: hex(0x9f8ae0), brightness: 640.0, haze: hex(0x2a1650), ..Look::STAGE });
    rig.cut_to(Vec3::new(0.0, 7.2, 13.8), Vec3::new(0.0, 1.4, 0.0), 0.62);
    // Desde la orquesta, por encima de las tablas, hasta el palco.
    opening(&mut kit, &rig, vec![(Vec3::new(-4.6, 1.5, 1.2), Vec3::new(-1.6, 1.3, -6.4), 0.7), (Vec3::new(2.6, 2.6, 6.8), Vec3::new(0.4, 1.2, -4.0), 0.66)], 0.0);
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
        close_up(&mut table.rig, Vec3::new(s.all[best].at.x, 1.1, s.all[best].at.y), 7.5);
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
    (Vec3::new(0.0, 3.1, 9.6), Vec3::new(0.0, 1.75, 0.0), 0.6, hex(0x5a1a2e))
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
