//! Vagoneta a toda pastilla: una palanca, dos vías y una mina sin frenos.

use std::f32::consts::{FRAC_PI_2, PI};

use super::decor::*;
use super::shared::*;
use super::table::*;
use super::*;
use crate::avatar::{Anim, AvatarAnim};
use crate::booth::dressed;
use crate::network::Pad;
use crate::props;
use crate::sky::Look;
use crate::textures::Tex;

/// Bajo tierra: sombra violeta, pero con luz para ver a todos.
pub const LOOK: Look = Look {
    sun: hex(0xffd9b0),
    lux: 6_400.0,
    ambient: hex(0xcdb8ff),
    brightness: 1_900.0,
    haze: hex(0x6a4a86),
    fog: (34.0, 150.0),
    tint: Color::WHITE,
    ..Look::NIGHT
};

const LENGTH: f32 = 125.0;
const LIMIT: f32 = 48.0;
/// Si a quien le toca se despista, la palanca pasa a otro.
const SLEEPY: f32 = 1.5;
const LANE: f32 = 2.0;

/// Impulso de un bombeo según lo que se ha tardado en reaccionar.
fn push(reaction: f32) -> f32 {
    3.0 * (1.35 - 0.8 * reaction).clamp(0.35, 1.15)
}

/// Una vagoneta, sin escena.
#[derive(Clone, Debug)]
struct Cart {
    z: f32,
    speed: f32,
    crew: Vec<usize>,
    /// Quién tiene la palanca y desde cuándo (en el futuro mientras cambia de manos).
    who: usize,
    since: f32,
    chain: u32,
}

impl Cart {
    fn new(crew: Vec<usize>, first: usize) -> Self {
        let who = crew[first % crew.len()];
        Self { z: 0.0, speed: 0.0, crew, who, since: 0.35, chain: 0 }
    }

    /// Pasa la palanca a otro; quien va solo la espera un instante. `dice` va de 0 a 1.
    fn pass(&mut self, t: f32, dice: f32) {
        if self.crew.len() == 1 {
            self.since = t + 0.12 + 0.3 * dice;
            return;
        }
        let k = self.crew.iter().position(|i| *i == self.who).unwrap_or(0);
        let step = 1 + (dice * (self.crew.len() - 1) as f32) as usize % (self.crew.len() - 1);
        self.who = self.crew[(k + step) % self.crew.len()];
        self.since = t + 0.1;
    }

    fn turn(&self, i: usize, t: f32) -> bool {
        self.who == i && t >= self.since
    }

    /// Bombea. `Some(true)` si le tocaba; a destiempo, la vagoneta da un tirón y frena.
    fn pump(&mut self, i: usize, t: f32, dice: f32) -> bool {
        if !self.turn(i, t) {
            self.speed *= 0.9;
            self.chain = 0;
            return false;
        }
        let late = t - self.since;
        self.chain = if late < 0.75 { self.chain + 1 } else { 0 };
        self.speed += push(late) * (1.0 + 0.02 * self.chain.min(10) as f32);
        self.pass(t, dice);
        true
    }

    fn step(&mut self, t: f32, dt: f32, dice: f32) {
        self.speed *= 1.0 - 0.62 * dt;
        self.z += self.speed * dt;
        if t > self.since + SLEEPY {
            self.chain = 0;
            self.pass(t, dice);
        }
    }
}

#[derive(Resource)]
struct Mine {
    teams: Teams,
    carts: [Cart; 2],
    bodies: [Entity; 2],
    levers: [Entity; 2],
    /// Lo que sigue el rótulo de cada jugador.
    marks: Vec<Entity>,
    swing: [f32; 2],
    skill: Vec<f32>,
    due: Vec<f32>,
    done: [Option<f32>; 2],
    ended: Option<f32>,
}

fn lane(side: usize) -> f32 {
    (side as f32 * 2.0 - 1.0) * LANE
}

pub fn plugin(app: &mut App) {
    install(app, MinigameId::MinecartPump, setup, play);
}

/// Vagoneta con ruedas, faroles y remaches; avanza hacia −Z.
fn cart(c: Color) -> Geo {
    let mut g = Geo::new();
    let floor = hex(0x8a92aa);
    g.tex(Tex::Metal).rounded_box(Vec3::new(0.0, 0.42, 0.0), Vec3::new(0.95, 0.08, 1.75), 0.04, floor);
    for s in [-1.0f32, 1.0] {
        g.tex(Tex::Metal).rounded_box(Vec3::new(s * 0.95, 0.72, 0.0), Vec3::new(0.06, 0.3, 1.75), 0.04, c);
        g.rounded_box(Vec3::new(0.0, 0.72, s * 1.75), Vec3::new(1.0, 0.3, 0.06), 0.04, c);
        g.capsule(Vec3::new(s * 0.97, 1.03, -1.76), Vec3::new(s * 0.97, 1.03, 1.76), 0.055, 0.055, GOLD);
        g.capsule(Vec3::new(-0.97, 1.03, s * 1.76), Vec3::new(0.97, 1.03, s * 1.76), 0.055, 0.055, GOLD);
        for z in [-1.15f32, 1.15] {
            g.torus_oriented(Vec3::new(s * 0.8, 0.24, z), Quat::from_rotation_z(FRAC_PI_2), 0.22, 0.07, COAL);
            g.ball(Vec3::new(s * 0.86, 0.24, z), 0.09, GOLD);
        }
        for k in 0..6 {
            g.ball(Vec3::new(s * 1.02, 0.72, -1.4 + 0.56 * k as f32), 0.045, GOLD);
        }
    }
    g.tex(Tex::Metal).lathe(Vec3::new(0.0, 1.05, -1.75), &[(0.12, 0.0), (0.18, 0.12), (0.18, 0.4), (0.06, 0.5), (0.0, 0.5)], 14, COAL).tex(Tex::Lamp).ball(Vec3::new(0.0, 1.3, -1.88), 0.13, hex(0xfff0a8));
    g.tex(Tex::Metal).lathe(Vec3::new(0.0, 0.5, 0.0), &[(0.2, 0.0), (0.12, 0.5), (0.0, 0.55)], 14, floor);
    g
}

/// Balancín de la palanca, con un asa a cada lado.
fn lever(c: Color) -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Metal).capsule(Vec3::new(0.0, 0.0, -0.95), Vec3::new(0.0, 0.0, 0.95), 0.06, 0.06, hex(0xb9c2d6));
    for s in [-1.0f32, 1.0] {
        g.capsule(Vec3::new(-0.42, 0.04, s * 0.95), Vec3::new(0.42, 0.04, s * 0.95), 0.055, 0.055, c);
    }
    g
}

/// Racimo de cristales que brotan de la roca.
fn crystals(c: Color, seed: usize) -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Rock).ellipsoid(Vec3::Y * 0.02, Vec3::new(0.55, 0.2, 0.4), hex(0x6a5a78));
    for j in 0..7usize {
        let a = j as f32 * 2.4;
        let lean = Vec3::new(a.cos() * 0.45 * (j > 0) as i32 as f32, 1.0, a.sin() * 0.35 * (j > 0) as i32 as f32).normalize();
        let h = if j == 0 { 1.5 } else { 0.45 + 0.65 * dice(seed + j) };
        let mut one = Geo::new();
        let r = 0.1 + 0.07 * h;
        one.tex(Tex::Lamp).lathe(Vec3::ZERO, &[(r * 0.7, 0.0), (r, h * 0.65), (0.0, h)], 6, mix(c, Color::WHITE, 0.25 * dice(j + seed)));
        g.append(&one, Transform::from_xyz(a.cos() * 0.22, 0.02, a.sin() * 0.16).with_rotation(Quat::from_rotation_arc(Vec3::Y, lean)));
    }
    g
}

/// Murciélago con cara de sueño; las alas van aparte para que aletee.
fn bat(kit: &mut Kit) -> Entity {
    let fur = hex(0x5a4678);
    let mut g = Geo::new();
    g.tex(Tex::Hair).ellipsoid(Vec3::ZERO, Vec3::new(0.2, 0.24, 0.18), fur);
    for s in [-1.0f32, 1.0] {
        g.tex(Tex::Skin).cone(Vec3::new(s * 0.1, 0.17, 0.0), 0.08, 0.2, fur);
        g.tex(Tex::Lamp).ball(Vec3::new(s * 0.08, 0.05, 0.155), 0.05, hex(0xffe9a0)).tex(Tex::Plain).ball(Vec3::new(s * 0.08, 0.045, 0.2), 0.022, COAL);
    }
    let body = kit.toy(g, Transform::IDENTITY);
    for s in [-1.0f32, 1.0] {
        let mut w = Geo::new();
        let mut edge = vec![Vec2::ZERO, Vec2::new(s * 0.35, 0.22), Vec2::new(s * 0.8, 0.12), Vec2::new(s * 0.62, -0.12), Vec2::new(s * 0.42, -0.04), Vec2::new(s * 0.24, -0.16)];
        if s > 0.0 {
            edge.reverse();
        }
        w.tex(Tex::Skin).prism(&edge, 0.03, Transform::IDENTITY, lighten(fur, 0.12));
        let e = kit.toy(w, xyz(s * 0.12, 0.05, 0.0));
        kit.commands.entity(e).insert(Sway { base: Quat::IDENTITY, axis: Vec3::Y * s, amp: 0.8, speed: 15.0, phase: 0.0 });
        kit.adopt(body, &[e]);
    }
    body
}

fn scenery(kit: &mut Kit) -> Vec<Entity> {
    let end = -LENGTH - 24.0;
    // Barrancos del camino, de dónde a dónde.
    let gaps = [(-40.0f32, -52.0f32), (-84.0, -96.0)];
    let mut kids = vec![kit.scenery("mina", 0, || {
        let mut g = Geo::new();
        // De violeta frío a la roca encendida de cerca de la lava y de la salida.
        let rock = |p: f32| mix(hex(0x5c4d84), hex(0xa08cb4), p);
        let glow = |z: f32| [(-46.0f32, 9.0f32), (-90.0, 9.0)].into_iter().map(|(c, w)| (-((z - c) / w).powi(2)).exp()).fold(0.0, f32::max);
        // Suelo de roca con dos barrancos que se cruzan por puentes de madera.
        let mut z = 14.0;
        for (a, b) in gaps.into_iter().chain([(end, end)]) {
            g.tex(Tex::Rock).block(Vec3::new(0.0, -0.4, (z + a) / 2.0), Vec3::new(9.0, 0.4, (z - a) / 2.0), hex(0x9a8494));
            for (edge, _) in [(z, 0), (a, 1)] {
                g.block(Vec3::new(0.0, -5.0, edge), Vec3::new(9.0, 5.0, 0.4), hex(0x8a5a5a));
            }
            if a > end {
                g.tex(Tex::Lava).block(Vec3::new(0.0, -5.2, (a + b) / 2.0), Vec3::new(9.0, 0.1, (a - b) / 2.0), hex(0xff8a3c));
                for k in 0..20 {
                    g.tex(Tex::Wood).block(Vec3::new(0.0, -0.08, a - 0.3 - k as f32 * 0.6), Vec3::new(3.7, 0.08, 0.26), mix(OAK, WALNUT, dice(k)));
                }
                for s in [-1.0f32, 1.0] {
                    for k in 0..4 {
                        let p = a - 1.0 - k as f32 * 3.3;
                        g.tex(Tex::Bark).capsule(Vec3::new(s * 3.4, -8.0, p), Vec3::new(s * 3.4, 1.1, p), 0.18, 0.15, hex(0x8a5a36));
                        g.capsule(Vec3::new(s * 3.4, -5.0, p), Vec3::new(-s * 3.4, -1.0, p), 0.1, 0.1, hex(0x7a4e30));
                    }
                    g.tex(Tex::Cloth).capsule(Vec3::new(s * 3.4, 0.95, a), Vec3::new(s * 3.4, 0.95, b), 0.05, 0.05, hex(0xe8cf9a));
                }
            }
            z = b;
        }
        // Paredes y techo de la cueva, con vetas de oro y el resplandor de la lava.
        for s in [-1.0f32, 1.0] {
            g.tex(Tex::Rock).surface(190, 22, false, |u, v| {
                let z = 14.0 + (end - 14.0) * if s > 0.0 { 1.0 - u } else { u };
                let bump = 0.5 * (z * 0.7 + v * 5.0).sin() + 0.35 * (z * 1.9).cos() * (v * 6.0).sin() + 0.22 * (z * 3.1 + v * 14.0).sin();
                Vec3::new(s * (6.8 + bump - 3.0 * v * v), -9.0 * (1.0 - v).powi(3) + 7.9 * v, z)
            }, |p, _| {
                let base = rock((0.5 + 0.5 * (p.y * 1.7 + p.z * 0.6).sin()).clamp(0.0, 1.0));
                let vein = ((p.y * 1.3 + (p.z * 0.35).sin() * 2.0).sin() > 0.965) as i32 as f32;
                mix(mix(base, hex(0xffc84a), 0.65 * vein), hex(0xff8a4a), 0.75 * glow(p.z) * (1.0 - p.y / 8.0).clamp(0.0, 1.0))
            });
        }
        for k in 0..90usize {
            // Estalactitas arriba y peñascos al pie de la pared.
            let (s, z) = (if k % 2 == 0 { -1.0f32 } else { 1.0 }, 8.0 - k as f32 * 1.62);
            let h = 0.7 + 1.6 * dice(k);
            let x = s * (1.2 + 2.8 * dice(k + 40));
            g.tex(Tex::Rock).lathe(Vec3::new(x, 7.8 - h, z), &[(0.0, 0.0), (0.1, h * 0.3), (0.2 + 0.1 * h, h)], 9, rock(dice(k + 3)));
            if !gaps.iter().any(|(a, b)| z < a + 0.6 && z > b - 0.6) {
                g.append(&props::rock(rock(dice(k + 9)), k as f32), put(s * (5.7 + 0.5 * dice(k + 1)), -0.15, z, k as f32, 0.5 + 0.6 * dice(k + 5)));
            }
        }
        // Vías, con el carril gastado.
        let len = 14.0 - end;
        for lane in [-LANE, LANE] {
            for s in [-1.0f32, 1.0] {
                g.tex(Tex::Metal).block(Vec3::new(lane + s * 0.8, 0.06, 14.0 - len / 2.0), Vec3::new(0.04, 0.06, len / 2.0), hex(0x8a90a6)).block(Vec3::new(lane + s * 0.8, 0.13, 14.0 - len / 2.0), Vec3::new(0.065, 0.02, len / 2.0), hex(0xdfe5f2));
            }
            let mut z = 12.0;
            while z > end {
                g.tex(Tex::Wood).block(Vec3::new(lane, 0.015, z), Vec3::new(1.15, 0.04, 0.16), mix(WALNUT, OAK, 0.5 * dice((z * -7.0 + 99.0) as usize)));
                z -= 1.05;
            }
        }
        // Entibado con farol, cristales y montones de oro.
        for k in 0..20usize {
            let z = 4.0 - k as f32 * 7.4;
            for s in [-1.0f32, 1.0] {
                g.tex(Tex::Wood).block(Vec3::new(s * 4.5, 2.4, z), Vec3::new(0.2, 2.6, 0.2), OAK);
                g.block_q(Vec3::new(s * 3.95, 4.45, z), Quat::from_rotation_z(s * 0.8), Vec3::new(0.13, 0.75, 0.13), WALNUT);
                g.tex(Tex::Metal).block(Vec3::new(s * 4.5, 4.75, z), Vec3::new(0.23, 0.09, 0.23), COAL);
            }
            g.tex(Tex::Wood).block(Vec3::new(0.0, 5.1, z), Vec3::new(4.9, 0.22, 0.22), OAK);
            let s = if k % 2 == 0 { -1.0f32 } else { 1.0 };
            g.append(&props::torch(), put(s * 4.2, 1.9, z + 0.3, 0.0, 1.1));
            if k % 2 == 1 {
                string_lights(&mut g, Vec3::new(-4.4, 5.0, z + 0.25), Vec3::new(4.4, 5.0, z + 0.25), 0.2);
            }
            for j in 0..2usize {
                let c = [hex(0x3fd0e8), hex(0xb85cff), hex(0xff5aa8), hex(0x4affa0)][(k + j * 2) % 4];
                g.append(&crystals(c, k * 9 + j), put(-s * (4.95 + 0.3 * j as f32), -0.02, z - 2.4 - 2.2 * j as f32, k as f32, 1.0 - 0.3 * j as f32));
            }
            if k % 3 == 1 {
                g.append(&crate_box(0.8, Some(GOLD)), put(s * 4.9, 0.0, z - 1.8, 0.4, 1.0));
            }
            if k % 3 == 2 {
                g.append(&props::barrel(PLAYER_COLORS[k % 8]), put(s * 4.9, 0.0, z - 1.8, 0.4, 0.8));
            }
            if k % 4 == 0 {
                // Montón de pepitas con su pico clavado.
                let at = Vec3::new(s * 4.9, 0.0, z - 3.8);
                for j in 0..16usize {
                    let (a, r) = (j as f32 * 2.4, 0.5 * dice(j + k).sqrt());
                    g.tex(Tex::Rock).ellipsoid_res(at + Vec3::new(a.cos() * r, 0.1 + 0.4 * (0.5 - r), a.sin() * r), Vec3::splat(0.15 + 0.06 * dice(j)), lighten(GOLD, 0.1 * dice(j + 2)), 7, 5);
                }
                g.tex(Tex::Wood).capsule(at + Vec3::new(0.0, 0.2, 0.0), at + Vec3::new(-s * 0.35, 1.25, 0.1), 0.045, 0.045, OAK);
                g.tex(Tex::Metal).tube_tapered(&[at + Vec3::new(-s * 0.75, 1.05, 0.1), at + Vec3::new(-s * 0.35, 1.27, 0.1), at + Vec3::new(s * 0.1, 1.2, 0.1)], |t| 0.03 + 0.05 * (1.0 - (2.0 * t - 1.0).abs()), hex(0x9aa2b8));
            }
        }
        // La boca de la mina, a la espalda de la salida: roca, portón de tablas y farolillos.
        g.tex(Tex::Rock).surface(30, 16, false, |u, v| {
            let (x, y) = ((1.0 - u * 2.0) * 9.0, v * 9.0 - 0.5);
            Vec3::new(x, y, 13.4 + 0.5 * (x * 1.3 + y).sin() * (y * 1.1).cos())
        }, |p, _| rock((0.5 + 0.5 * (p.y * 1.7 + p.x * 0.6).sin()).clamp(0.0, 1.0)));
        for k in 0..12usize {
            g.tex(Tex::Wood).block(Vec3::new(-3.3 + 0.6 * k as f32, 2.1, 12.5), Vec3::new(0.28, 2.1 + 0.12 * dice(k), 0.12), mix(OAK, WALNUT, dice(k + 6)));
        }
        for s in [-1.0f32, 1.0] {
            g.tex(Tex::Wood).block_q(Vec3::new(s * 1.8, 2.1, 12.34), Quat::from_rotation_z(s * 0.85), Vec3::new(0.18, 2.3, 0.08), WALNUT);
            g.append(&props::barrel(TEAM[(s > 0.0) as usize]), put(s * 4.6, 0.0, 11.4, 0.0, 1.0));
        }
        string_lights(&mut g, Vec3::new(-4.4, 5.0, 12.0), Vec3::new(4.4, 5.0, 12.0), 0.5);
        // La salida, con luz de día y meta.
        checkers(&mut g, Vec3::new(0.0, 0.14, -LENGTH), 12, 2, 0.62);
        g.append(&finish_arch(8.4, 4.6), xyz(0.0, 0.0, -LENGTH));
        for s in [-1.0f32, 1.0] {
            g.append(&stand(9.0, 2, 40 + (s > 0.0) as usize * 80), put(s * 5.2, 0.0, -LENGTH + 1.0, -s * FRAC_PI_2, 0.85));
        }
        g.tex(Tex::Lamp).disc_z(Vec3::new(0.0, 2.6, end + 1.0), 7.5, hex(0xfff3c8));
        g
    })];
    for (a, b) in gaps {
        kids.push(lamp(kit, Vec3::new(0.0, -2.6, (a + b) / 2.0), hex(0xff7a30), 3_600_000.0, 17.0));
    }
    for k in 0..20usize {
        let (s, z) = (if k % 2 == 0 { -1.0f32 } else { 1.0 }, 4.0 - k as f32 * 7.4);
        flame(kit, Vec3::new(s * 4.2, 2.95, z + 0.3), 1.25, if k % 2 == 0 { 560_000.0 } else { 0.0 }, &mut kids);
    }
    kids.push(lamp(kit, Vec3::new(0.0, 4.4, -LENGTH - 5.0), hex(0xffefc0), 2_600_000.0, 22.0));
    // Murciélagos que cruzan y goterones de luz sobre la lava.
    for k in 0..7usize {
        let w = if k % 2 == 0 { 1.0f32 } else { -1.0 };
        let e = bat(kit);
        kit.commands.entity(e).insert((Transform::from_xyz(w * -3.0 + dice(k), 5.9 + 0.6 * dice(k + 3), -11.0 - 17.0 * k as f32), Cross { velocity: Vec3::X * w * (1.0 + 0.5 * dice(k)), limit: 4.0 }));
        kids.push(e);
    }
    kids.push(crate::sky::dome(kit, hex(0x4a3a5c), hex(0x201a30)));
    kids
}

/// Cámara de persecución, baja y pegada a las vagonetas.
fn chase(first: f32, second: f32) -> (Vec3, Vec3, f32) {
    // Si una se escapa, la cámara sube y se aleja para no perder a la otra.
    let gap = (first - second).min(9.0);
    let z = first - gap * 0.5;
    (Vec3::new(0.0, 3.85 + 0.05 * gap, 7.6 + 0.75 * gap - z), Vec3::new(0.0, 0.9, -2.6 - z), 0.68)
}

/// Puesto de cada uno en su vagoneta: dos a cada lado de la palanca.
fn seat(teams: &Teams, i: usize) -> (Vec3, f32) {
    let m = teams.members(teams.side(i)).len();
    let k = teams.seat(i);
    let back = if k.is_multiple_of(2) { 1.0 } else { -1.0 };
    let x = if m <= 2 { 0.0 } else if k < 2 { -0.42 } else { 0.42 };
    // Los de atrás miran al frente; los de delante, hacia la cámara.
    (Vec3::new(if m == 3 && k == 1 { 0.0 } else { x }, 0.5, back * 1.28), if back > 0.0 { PI } else { 0.0 })
}

fn setup(mut kit: Kit, session: Res<Session>, lobby: Res<Lobby>, run: Res<Run>, mut rig: ResMut<CameraRig>) {
    let root = scene_root(&mut kit);
    let n = session.len();
    let teams = run.teams(n);
    let mut kids = scenery(&mut kit);
    let bodies = [0usize, 1].map(|s| kit.toy(cart(TEAM[s]), xyz(lane(s), 0.0, 0.0)));
    let levers = [0usize, 1].map(|_| kit.toy(lever(GOLD), xyz(0.0, 1.38, 0.0)));
    for s in 0..2 {
        kit.adopt(bodies[s], &[levers[s]]);
        kids.push(bodies[s]);
        kids.push(lamp(&mut kit, Vec3::new(lane(s), 3.0, -2.5), hex(0xffe2b0), 500_000.0, 10.0));
    }
    let lights: Vec<Entity> = kids.split_off(kids.len() - 1);
    kids.extend(lights);
    let mut marks = vec![];
    for i in 0..n {
        let (p, yaw) = seat(&teams, i);
        let e = player(&mut kit, &session, i, put(p.x, p.y, p.z, yaw, 0.74), Anim::Idle);
        let side = teams.side(i);
        // El rótulo sigue a una marca suelta: la vagoneta se mueve, y quien va dentro solo conoce su puesto.
        let mark = kit.root(xyz(lane(side) + p.x, 0.0, p.z));
        kids.push(mark);
        marks.push(mark);
        let tag = crate::ui::world::tag(&mut kit.commands, crate::ui::world::WorldLabel::over(mark, 2.0 + 0.3 * (teams.seat(i) / 2) as f32), session.name(i), if n > 5 { 16.0 } else { 20.0 }, TEAM[side], Color::WHITE);
        kit.commands.entity(tag).insert(DespawnOnExit(Screen::Minigame));
        kit.adopt(bodies[side], &[e]);
    }
    kit.adopt(root, &kids);
    let (eye, look, fov) = chase(0.0, 0.0);
    rig.cut_to(eye, look, fov);
    // De frente al farol de las vagonetas y, por encima, hasta quedarse detrás.
    opening(&mut kit, &rig, vec![(Vec3::new(-0.6, 1.1, -9.0), Vec3::new(0.4, 1.3, 0.0), 0.66), (Vec3::new(3.6, 2.0, -3.6), Vec3::new(0.0, 1.3, 0.0), 0.7), (Vec3::new(3.4, 3.4, 4.4), Vec3::new(0.0, 1.2, -2.0), 0.7)], 0.0);
    let carts = [0usize, 1].map(|s| Cart::new(teams.members(s), rand::random_range(0..8)));
    let skill = (0..n).map(|_| by_level(lobby.difficulty, [0.62, 0.46, 0.33]) * gauss(1.0, 0.06)).collect();
    kit.commands.insert_resource(Mine { teams, carts, bodies, levers, marks, swing: [0.0; 2], skill, due: vec![f32::MAX; n], done: [None; 2], ended: None });
}

fn play(mut kit: Kit, mut table: Table, mut s: ResMut<Mine>, mut actors: Query<(&Actor, &mut AvatarAnim)>, mut tf: Query<&mut Transform, Without<Actor>>) {
    let s = &mut *s;
    let (n, t, dt, level) = (table.n(), table.t(), table.dt(), table.level());
    let live = s.ended.is_none();
    let mut pumps: Vec<usize> = if live { table.pressed() } else { vec![] };
    for team in 0..2 {
        let who = s.carts[team].who;
        if live && table.bot(who) {
            if s.due[who] == f32::MAX {
                s.due[who] = s.carts[team].since + s.skill[who] * gauss(1.0, 0.2).clamp(0.55, 1.6) + if rand::random::<f32>() < by_level(level, [0.08, 0.04, 0.02]) { 0.5 } else { 0.0 };
            }
            if t >= s.due[who] && s.carts[team].turn(who, t) {
                s.due[who] = f32::MAX;
                pumps.push(who);
            }
        }
    }
    for i in pumps {
        let team = s.teams.side(i);
        if s.carts[team].pump(i, t, rand::random()) {
            s.swing[team] += 1.0;
            sfx(&mut kit.commands, if s.carts[team].chain % 4 == 3 { Sfx::Train } else { Sfx::Tick });
            let c = &s.carts[team];
            for k in [-0.8f32, 0.8] {
                burst(&mut kit, Vec3::new(lane(team) + k, 0.15, -c.z + 1.2), hex(0xffc84a), 4, 0.05, 2.2);
            }
        } else {
            sfx(&mut kit.commands, Sfx::Skid);
            jolt(&mut kit, i);
        }
        // El siguiente turno empieza de cero para la CPU que lo reciba.
        s.due[s.carts[team].who] = f32::MAX;
    }
    for team in 0..2 {
        let was = s.carts[team].who;
        if s.done[team].is_none() && live {
            s.carts[team].step(t, dt, rand::random());
        } else {
            // Al llegar, frena solo.
            let c = &mut s.carts[team];
            c.speed *= 1.0 - 1.6 * dt;
            c.z += c.speed * dt;
        }
        if s.carts[team].who != was {
            s.due[s.carts[team].who] = f32::MAX;
            s.due[was] = f32::MAX;
        }
        if s.done[team].is_none() && live && s.carts[team].z >= LENGTH {
            s.done[team] = Some(t);
            hooray(&mut kit, Vec3::new(lane(team), 2.6, -LENGTH));
        }
        let c = &s.carts[team];
        if let Ok(mut p) = tf.get_mut(s.bodies[team]) {
            let bump = 0.025 * (c.z * 6.0).sin() * (c.speed / 8.0).min(1.0);
            p.translation = Vec3::new(lane(team), bump, -c.z);
            p.rotation = Quat::from_rotation_z(0.02 * (c.z * 2.7).sin() * (c.speed / 8.0).min(1.0));
        }
        if let Ok(mut p) = tf.get_mut(s.levers[team]) {
            // Cada bombeo inclina el balancín hacia el otro lado.
            let goal = 0.36 * if s.swing[team] as i32 % 2 == 0 { 1.0 } else { -1.0 };
            p.rotation = p.rotation.slerp(Quat::from_rotation_x(goal), 1.0 - (-16.0 * dt).exp());
        }
    }
    if live && (s.done.iter().any(Option::is_some) || t > LIMIT) {
        s.ended = Some(t);
        sfx(&mut kit.commands, Sfx::Fanfare);
    }
    let z = [s.carts[0].z, s.carts[1].z];
    let winner = match s.done {
        [Some(_), None] => Some(0),
        [None, Some(_)] => Some(1),
        _ => (z[0] != z[1]).then_some((z[1] > z[0]) as usize),
    };
    for (a, mut anim) in &mut actors {
        let i = a.0;
        let team = s.teams.side(i);
        if let Ok([body, mut mark]) = tf.get_many_mut([s.bodies[team], s.marks[i]]) {
            mark.translation = body.transform_point(seat(&s.teams, i).0.with_y(0.0));
        }
        anim.play(if s.ended.is_some() {
            if winner.is_none_or(|w| w == team) { Anim::Cheer } else { Anim::Sad }
        } else if s.carts[team].turn(i, t) {
            Anim::Aim
        } else if s.carts[team].speed > 1.0 {
            Anim::Pump
        } else {
            Anim::Idle
        });
    }
    let (first, second) = (z[0].max(z[1]), z[0].min(z[1]));
    if let (Some(_), Some(w)) = (s.ended, winner) {
        // La vagoneta ganadora sale a la luz, vista de frente.
        let at = Vec3::new(lane(w), 1.5, -z[w]);
        table.rig.speed = 1.6;
        table.rig.aim(at + Vec3::new(-lane(w).signum() * 2.6, 0.7, -5.6), at, 0.64);
    } else {
        // A más velocidad, más abierto el objetivo.
        let rush = (s.carts[0].speed.max(s.carts[1].speed) / 9.0).clamp(0.0, 1.0);
        let (eye, look, fov) = chase(first, second);
        table.rig.speed = 5.0;
        table.rig.aim(eye, look, fov + 0.07 * rush);
    }
    table.clock(match (s.ended, winner) {
        (Some(_), Some(w)) => format!("¡Gana el equipo {}!", TEAM_NAME[w].to_lowercase()),
        (Some(_), None) => "¡Empate!".into(),
        _ => format!("Rojo {} m · Azul {} m", (LENGTH - z[0]).max(0.0).ceil(), (LENGTH - z[1]).max(0.0).ceil()),
    });
    for i in 0..n {
        let c = &s.carts[s.teams.side(i)];
        let mine = live && c.turn(i, t);
        table.score(i, if mine { "¡Tu turno!".into() } else { format!("{} m", c.z.min(LENGTH) as u32) });
        let text = if !live { "¡Mira la tele!".to_string() } else if mine { "¡TU TURNO!".into() } else if c.crew.len() == 1 { "Espera a que vuelva la palanca…".into() } else { format!("Bombea {}…", table.session.name(c.who)) };
        table.pad(i, text, mine, Pad::Mash { label: "¡BOMBEA!".into() });
    }
    if s.ended.is_some_and(|e| t > e + 2.6) {
        for i in 0..n {
            if let Some(d) = s.done[s.teams.side(i)] {
                table.record(i, d);
            }
        }
        let detail = [0usize, 1].map(|k| s.done[k].map_or(format!("{} de {} m", z[k] as u32, LENGTH as u32), |d| format!("{} s", decimal(d, 1))));
        table.run.finish(s.teams.outcomes(winner, detail));
    }
}

pub fn miniature(kit: &mut Kit, kids: &mut Vec<Entity>) -> (Vec3, Vec3, f32, Color) {
    kids.extend(scenery(kit));
    for team in 0..2usize {
        let c = kit.toy(cart(TEAM[team]), put(lane(team), 0.0, [0.6, -1.6][team], PI, 1.0));
        let l = kit.toy(lever(GOLD), xyz(0.0, 1.38, 0.0).with_rotation(Quat::from_rotation_x([0.35, -0.35][team])));
        kit.adopt(c, &[l]);
        for k in 0..2usize {
            let i = team * 2 + k;
            let e = kit.avatar_playing(&dressed(i, [0, 5, 1, 6][i]), put(0.0, 0.5, [1.25, -1.25][k], [PI, 0.0][k], 0.82), [Anim::Pump, Anim::Cheer][k], i as f32);
            kit.adopt(c, &[e]);
        }
        kids.push(c);
        kids.push(lamp(kit, Vec3::new(lane(team), 3.6, 4.0), hex(0xffe2b0), 900_000.0, 12.0));
    }
    (Vec3::new(0.5, 2.5, 7.4), Vec3::new(0.0, 1.55, 0.0), 0.62, hex(0x6a4a7c))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_lit_one_pumps() {
        let mut c = Cart::new(vec![2, 5, 7], 0);
        assert!(!c.turn(2, 0.0) && c.turn(2, 0.5) && !c.turn(5, 0.5));
        assert!(c.pump(2, 0.6, 0.0));
        let v = c.speed;
        assert!(v > 0.0 && c.who == 5, "la palanca cambia de manos");
        assert!(!c.pump(2, 0.8, 0.0) && c.speed < v, "a destiempo, frena");
        assert_eq!(c.who, 5);
        // Quien se duerme pierde el turno.
        c.step(5.0, 0.02, 0.9);
        assert_ne!(c.who, 5);
        assert!(push(0.2) > push(0.8) && push(9.0) > 0.0);
    }

    #[test]
    fn alone_or_in_a_team_the_cart_runs_the_same() {
        let time = |crew: usize| {
            let runs = 30;
            (0..runs)
                .map(|_| {
                    let mut c = Cart::new((0..crew).collect(), 0);
                    let (mut t, mut due) = (0.0f32, 0.8f32);
                    while c.z < LENGTH && t < 90.0 {
                        if t >= due && t >= c.since {
                            c.pump(c.who, t, rand::random());
                            due = c.since + gauss(0.46, 0.07);
                        }
                        c.step(t, 0.02, rand::random());
                        t += 0.02;
                    }
                    t
                })
                .sum::<f32>()
                / runs as f32
        };
        let (one, four) = (time(1), time(4));
        assert!((12.0..40.0).contains(&one) && (12.0..40.0).contains(&four), "{one} {four}");
        assert!((one / four - 1.0).abs() < 0.3, "{one} {four}");
    }
}
