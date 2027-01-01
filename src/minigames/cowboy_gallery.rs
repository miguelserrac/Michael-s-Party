//! Feria de vaqueros: una caseta de tiro con nueve ventanillas. Los vaqueros suman y las
//! princesas restan.

use super::decor::*;
use super::shared::flurry;
use super::table::*;
use super::*;
use crate::avatar::{Anim, AvatarAnim};
use crate::booth::dressed;
use crate::network::Pad;
use crate::props;
use crate::textures::Tex;
use crate::ui::scenery::MainCamera;

const HOLES: usize = 9;
const SECONDS: f32 = 25.0;
/// Tras cada disparo hay que recargar.
const RELOAD: f32 = 0.22;
/// Lo que tarda en caer una tablilla tumbada.
const DROP: f32 = 0.45;

/// Centro de cada hueco, en el mismo orden que en el móvil: por filas, de arriba abajo.
fn hole(k: usize) -> Vec3 {
    Vec3::new((k % 3) as f32 * 2.5 - 2.5, 5.35 - (k / 3) as f32 * 1.62, 0.0)
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Target {
    princess: bool,
    /// Número de serie, para que cada CPU sepa si es la que ya vio.
    id: u32,
    born: f32,
    until: f32,
    hit: Option<f32>,
}

#[derive(Clone, Debug, Default)]
struct Gallery {
    holes: [Option<Target>; HOLES],
    points: Vec<i32>,
    next: f32,
    count: u32,
    last: Vec<f32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shot {
    /// +1.
    Cowboy,
    /// -1.
    Princess,
    /// Hueco vacío, o ya le ha dado otro.
    Air,
    /// Aún recargando.
    Reloading,
}

impl Gallery {
    fn new(n: usize) -> Self {
        Self { points: vec![0; n], last: vec![-9.0; n], next: 0.3, ..default() }
    }

    fn up(&self, k: usize) -> Option<Target> {
        self.holes[k].filter(|t| t.hit.is_none())
    }

    /// Esconde lo caducado y saca tablillas nuevas. Devuelve las que asoman.
    fn advance(&mut self, t: f32, mut r: impl FnMut() -> f32) -> Vec<usize> {
        for h in &mut self.holes {
            if h.is_some_and(|x| t > x.until || x.hit.is_some_and(|at| t > at + DROP)) {
                *h = None;
            }
        }
        let mut new = vec![];
        if t >= self.next && t < SECONDS - 0.5 {
            let free: Vec<usize> = (0..HOLES).filter(|k| self.holes[*k].is_none()).collect();
            if !free.is_empty() {
                let k = free[(r() * free.len() as f32) as usize % free.len()];
                self.count += 1;
                // Cada vez asoman menos rato.
                let stay = 1.75 - 0.6 * t / SECONDS + 0.4 * r();
                self.holes[k] = Some(Target { princess: r() < 0.34, id: self.count, born: t, until: t + stay, hit: None });
                new.push(k);
            }
            // Con más gente salen más seguidas.
            self.next = t + (0.78 - 0.058 * self.points.len() as f32) * (0.75 + 0.5 * r());
        }
        new
    }

    fn shoot(&mut self, i: usize, k: usize, t: f32) -> Shot {
        if t - self.last[i] < RELOAD {
            return Shot::Reloading;
        }
        self.last[i] = t;
        let Some(x) = self.holes[k].as_mut().filter(|x| x.hit.is_none()) else { return Shot::Air };
        x.hit = Some(t);
        self.points[i] += if x.princess { -1 } else { 1 };
        if x.princess { Shot::Princess } else { Shot::Cowboy }
    }

    /// Los huecos tal y como los pinta el móvil.
    fn pad(&self) -> Pad {
        let holes = self.holes.iter().map(|h| match h {
            None => 0,
            Some(x) if x.hit.is_some() => 3,
            Some(x) => 1 + x.princess as u8,
        });
        Pad::Targets { cols: 3, holes: holes.collect() }
    }
}

/// Lo que tarda una CPU en disparar a algo que asoma; `None` si no lo ve o no debe.
fn reflex(level: Difficulty, princess: bool) -> Option<f32> {
    let see = if princess { by_level(level, [0.10, 0.05, 0.02]) } else { by_level(level, [0.5, 0.62, 0.8]) };
    (rand::random::<f32>() < see).then(|| gauss(by_level(level, [1.05, 0.86, 0.64]), 0.16).max(0.35))
}

#[derive(Resource)]
struct Fair {
    g: Gallery,
    /// Disparos previstos por la CPU: cuándo, quién, a qué hueco y a qué tablilla.
    plans: Vec<(f32, usize, usize, u32)>,
}

/// Tablilla de un hueco: vaquero o princesa.
#[derive(Component)]
struct Board(usize, bool);

pub fn plugin(app: &mut App) {
    install(app, MinigameId::CowboyGallery, setup, play);
}

/// Silueta pintada en madera, de cara a +Z y con el pie en el origen.
fn cowboy() -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Wood).rounded_box(Vec3::new(0.0, 0.52, -0.03), Vec3::new(0.52, 0.52, 0.03), 0.02, hex(0xf0cf98));
    g.prism(&[Vec2::new(-0.4, 0.0), Vec2::new(0.4, 0.0), Vec2::new(0.32, 0.46), Vec2::new(-0.32, 0.46)], 0.05, xyz(0.0, 0.0, 0.03), hex(0x3f7fc8));
    g.prism(&[Vec2::new(-0.3, 0.0), Vec2::new(-0.08, 0.0), Vec2::new(-0.13, 0.44), Vec2::new(-0.28, 0.44)], 0.05, xyz(0.0, 0.0, 0.05), WALNUT);
    g.prism(&[Vec2::new(0.08, 0.0), Vec2::new(0.3, 0.0), Vec2::new(0.28, 0.44), Vec2::new(0.13, 0.44)], 0.05, xyz(0.0, 0.0, 0.05), WALNUT);
    g.append(&star(0.09, hex(0xffd23a)), xyz(0.2, 0.28, 0.09));
    g.tex(Tex::Plain).ellipsoid(Vec3::new(0.0, 0.68, 0.05), Vec3::new(0.235, 0.25, 0.06), hex(0xf0b88a));
    // Pañuelo, bigotazo, ojos y sombrero.
    g.tex(Tex::Cloth).prism(&[Vec2::new(-0.25, 0.52), Vec2::new(0.0, 0.33), Vec2::new(0.25, 0.52)], 0.05, xyz(0.0, 0.0, 0.09), hex(0xe5383b));
    g.tex(Tex::Hair);
    for s in [-1.0f32, 1.0] {
        g.ellipsoid_res(Vec3::new(s * 0.075, 0.6, 0.12), Vec3::new(0.095, 0.036, 0.03), hex(0x4a2c1a), 14, 8);
        g.tex(Tex::Plain).ellipsoid_res(Vec3::new(s * 0.085, 0.725, 0.105), Vec3::new(0.026, 0.036, 0.015), COAL, 10, 7).tex(Tex::Hair);
        g.block_q(Vec3::new(s * 0.09, 0.79, 0.11), Quat::from_rotation_z(-s * 0.35), Vec3::new(0.055, 0.014, 0.01), hex(0x4a2c1a));
    }
    g.tex(Tex::Bark).ellipsoid(Vec3::new(0.0, 0.86, 0.09), Vec3::new(0.44, 0.055, 0.07), hex(0x9a5f30));
    g.prism(&[Vec2::new(-0.22, 0.86), Vec2::new(0.22, 0.86), Vec2::new(0.18, 1.12), Vec2::new(0.0, 1.06), Vec2::new(-0.18, 1.12)], 0.08, xyz(0.0, 0.0, 0.07), hex(0x9a5f30));
    g.tex(Tex::Cloth).block(Vec3::new(0.0, 0.905, 0.12), Vec3::new(0.215, 0.025, 0.02), hex(0xe5383b));
    g
}

fn princess() -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Wood).rounded_box(Vec3::new(0.0, 0.52, -0.03), Vec3::new(0.52, 0.52, 0.03), 0.02, hex(0xffe0ec));
    g.tex(Tex::Hair).ellipsoid(Vec3::new(0.0, 0.62, 0.02), Vec3::new(0.34, 0.36, 0.05), hex(0xf7cf52));
    g.tex(Tex::Cloth).prism(&[Vec2::new(-0.44, 0.0), Vec2::new(0.44, 0.0), Vec2::new(0.17, 0.46), Vec2::new(-0.17, 0.46)], 0.06, xyz(0.0, 0.0, 0.04), hex(0xff86bd));
    for k in 0..5 {
        g.ellipsoid_res(Vec3::new(-0.36 + k as f32 * 0.18, 0.04, 0.09), Vec3::new(0.1, 0.055, 0.03), hex(0xffd3e6), 12, 7);
    }
    g.tex(Tex::Plain).ellipsoid(Vec3::new(0.0, 0.66, 0.07), Vec3::new(0.205, 0.225, 0.06), hex(0xffd3b4));
    for s in [-1.0f32, 1.0] {
        g.ellipsoid_res(Vec3::new(s * 0.08, 0.69, 0.125), Vec3::new(0.03, 0.042, 0.015), hex(0x3b6fd0), 12, 7);
        g.ellipsoid_res(Vec3::new(s * 0.13, 0.6, 0.115), Vec3::new(0.04, 0.026, 0.012), hex(0xff9ab0), 12, 7);
        g.capsule(Vec3::new(s * 0.06, 0.745, 0.125), Vec3::new(s * 0.125, 0.755, 0.115), 0.009, 0.006, COAL);
    }
    g.tube(&[Vec3::new(-0.05, 0.575, 0.125), Vec3::new(0.0, 0.555, 0.13), Vec3::new(0.05, 0.575, 0.125)], 0.015, hex(0xd8344f));
    g.tex(Tex::Lamp).prism(&[Vec2::new(-0.17, 0.86), Vec2::new(0.17, 0.86), Vec2::new(0.22, 1.08), Vec2::new(0.1, 0.96), Vec2::new(0.0, 1.13), Vec2::new(-0.1, 0.96), Vec2::new(-0.22, 1.08)], 0.05, xyz(0.0, 0.0, 0.09), hex(0xf0b426));
    for s in [-0.22, 0.0, 0.22] {
        g.tex(Tex::Plain).ball(Vec3::new(s, if s == 0.0 { 1.14 } else { 1.09 }, 0.09), 0.035, hex(0xff4f8a));
    }
    g
}

/// Caseta con toldo y bombillas, en un pueblo del Oeste al atardecer.
/// Noria de radio 5 en el plano XY, con sus bombillas y sus cestas de colores.
fn ferris() -> Geo {
    let mut g = Geo::new();
    let q = Quat::from_rotation_x(std::f32::consts::FRAC_PI_2);
    for z in [-0.45f32, 0.45] {
        g.tex(Tex::Metal).torus_oriented(Vec3::Z * z, q, 5.0, 0.11, hex(0xd8453f)).torus_oriented(Vec3::Z * z, q, 3.0, 0.07, CREAM);
    }
    for k in 0..12usize {
        let a = k as f32 / 12.0 * std::f32::consts::TAU;
        let d = Vec3::new(a.cos(), a.sin(), 0.0);
        for z in [-0.45f32, 0.45] {
            g.tex(Tex::Metal).capsule(Vec3::Z * z, d * 5.0 + Vec3::Z * z, 0.06, 0.05, CREAM);
            for j in 0..3 {
                let b = a + j as f32 * 0.1745;
                g.tex(Tex::Lamp).ball(Vec3::new(b.cos() * 5.0, b.sin() * 5.0, z * 1.35), 0.13, if (k + j) % 2 == 0 { hex(0xffe9a0) } else { hex(0xffa05a) });
            }
        }
        g.tex(Tex::Metal).capsule(d * 5.0 - Vec3::Z * 0.45, d * 5.0 + Vec3::Z * 0.45, 0.06, 0.06, WALNUT);
        // Cestas redondas: así da igual que giren con la rueda.
        g.tex(Tex::Cloth).ellipsoid(d * 5.0, Vec3::new(0.62, 0.62, 0.4), PLAYER_COLORS[k % 8]);
    }
    g.tex(Tex::Metal).cylinder_z(Vec3::ZERO, 0.6, 0.7, hex(0xf2c14e));
    g.append(&star(0.5, hex(0xfff0b0)), xyz(0.0, 0.0, 0.8));
    g
}

/// Depósito de agua del pueblo, sobre sus cuatro patas.
fn tank() -> Geo {
    let mut g = Geo::new();
    for (x, z) in [(-0.9f32, -0.9f32), (0.9, -0.9), (0.9, 0.9), (-0.9, 0.9)] {
        g.tex(Tex::Wood).capsule(Vec3::new(x * 1.25, 0.0, z * 1.25), Vec3::new(x * 0.85, 4.4, z * 0.85), 0.11, 0.1, WALNUT);
    }
    for s in [-1.0f32, 1.0] {
        g.capsule(Vec3::new(-s * 1.05, 1.0, 1.05), Vec3::new(s * 0.85, 3.8, 0.85), 0.06, 0.06, OAK);
    }
    g.tex(Tex::Wood).cylinder(Vec3::Y * 4.4, 1.45, 2.3, 0.05, hex(0xb0713f));
    for y in [4.8, 5.5, 6.3] {
        g.tex(Tex::Metal).torus(Vec3::Y * y, 1.45, 0.05, hex(0x6a5f62));
    }
    g.tex(Tex::Wood).cone(Vec3::Y * 6.7, 1.75, 1.1, hex(0xc9564a));
    g
}

fn scenery(kit: &mut Kit) -> Vec<Entity> {
    let wheels = [(-13.2f32, 6.6f32, -24.0f32, 0.16f32), (13.6, 6.2, -26.0, -0.13)];
    let set = kit.scenery("cowboy_gallery", 0, || {
        let mut g = Geo::new();
        ground(&mut g, Tex::Sand, 0.0, 90.0, hex(0xf0b67c));
        // Frente de la caseta: tablones alrededor de los huecos.
        let plank = |k: usize| mix(hex(0xb0713f), hex(0xd49a62), dice(k));
        g.tex(Tex::Wood);
        for r in 0..=3 {
            let y = 6.24 - r as f32 * 1.62;
            g.block(Vec3::new(0.0, y, 0.0), Vec3::new(4.3, 0.24, 0.12), plank(r));
            g.block(Vec3::new(0.0, y - 0.23, 0.13), Vec3::new(4.2, 0.035, 0.1), WALNUT);
        }
        for c in 0..=3 {
            let (x, w) = [(-3.78, 0.53), (-1.25, 0.5), (1.25, 0.5), (3.78, 0.53)][c];
            g.block(Vec3::new(x, 3.8, -0.01), Vec3::new(w, 2.6, 0.11), plank(c + 7));
        }
        for k in 0..4 {
            g.block(Vec3::new(0.0, 1.05 - k as f32 * 0.29, 0.06 + 0.012 * k as f32), Vec3::new(4.35, 0.14, 0.1), plank(k + 20));
        }
        // Interior oscuro con cortinillas, para que resalten las tablillas.
        g.tex(Tex::Velvet).block(Vec3::new(0.0, 3.8, -1.3), Vec3::new(4.4, 2.8, 0.06), hex(0x5a2436));
        for k in 0..HOLES {
            let p = hole(k);
            // Marco dorado de cada ventanilla y una trinchera delante.
            g.tex(Tex::Wood);
            for s in [-1.0f32, 1.0] {
                g.rounded_box(p + Vec3::new(s * 0.74, 0.02, 0.1), Vec3::new(0.05, 0.66, 0.08), 0.03, hex(0xf2c14e));
                g.append(&curtain(0.26, 0.5, hex(0xd8344f)), Transform::from_translation(p + Vec3::new(s * 0.58, 0.16, -0.12)));
            }
            g.tex(Tex::Wood).rounded_box(p + Vec3::new(0.0, 0.66, 0.1), Vec3::new(0.79, 0.05, 0.08), 0.03, hex(0xf2c14e));
            g.rounded_box(p + Vec3::new(0.0, -0.62, 0.2), Vec3::new(0.82, 0.1, 0.16), 0.04, hex(0xc98a4e));
        }
        // Toldo a rayas con faldón ondulado.
        g.tex(Tex::Stripes).surface(60, 8, false, |u, v| Vec3::new((u - 0.5) * 10.0, 6.75 + 1.35 * v + 0.1 * (v * 3.1).sin(), 2.1 - 2.4 * v), |_, _| Color::WHITE);
        for k in 0..20 {
            let x = -4.75 + k as f32 * 0.5;
            let half: Vec<Vec2> = (0..=8).map(|i| { let a = std::f32::consts::PI * (1.0 + i as f32 / 8.0); Vec2::new(a.cos() * 0.25, a.sin() * 0.32) }).collect();
            g.tex(Tex::Cloth).prism(&half, 0.03, xyz(x, 6.78, 2.1), if k % 2 == 0 { hex(0xe0393c) } else { CREAM });
        }
        for s in [-1.0f32, 1.0] {
            g.tex(Tex::Wood).cylinder(Vec3::new(s * 4.65, 0.0, 1.9), 0.13, 6.8, 0.03, hex(0xb0713f));
            g.block(Vec3::new(s * 4.45, 3.4, -0.7), Vec3::new(0.1, 3.4, 0.8), plank(40));
            string_lights(&mut g, Vec3::new(s * 4.65, 6.5, 2.05), Vec3::new(0.0, 6.6, 2.15), 0.35);
            string_lights(&mut g, Vec3::new(s * 4.65, 6.4, 1.95), Vec3::new(s * 11.0, 4.7, 0.4), 0.7);
            // Premios colgados: ositos y sombreros.
            for k in 0..3 {
                g.append(&teddy([hex(0xff9ac0), hex(0x8ec5ff), hex(0xffd76a)][k]), put(s * 4.75, 4.9 - k as f32 * 1.25, 0.25, s * 0.3, 0.9));
            }
            g.append(&hay(), put(s * 6.4, 0.0, 0.9, 0.3 * s, 1.35));
            g.append(&hay(), put(s * 7.7, 0.0, 0.3, -0.4 * s, 1.35));
            g.append(&hay(), put(s * 6.9, 0.96, 0.5, 0.1 * s, 1.3));
            g.append(&props::barrel(hex(0x8a5a34)), put(s * 5.7, 0.0, 2.0, 0.0, 0.95));
            g.append(&cactus(s), put(s * 9.6, 0.0, -1.0, 0.5, 1.6));
            g.append(&cactus(s + 2.0), put(s * 13.0, 0.0, -6.0, 1.9, 2.1));
            g.append(&crate_box(1.0, Some(hex(0xe2402f))), put(s * 8.6, 0.0, 2.2, 0.4, 1.0));
            // Rueda de carro apoyada.
            let mut w = Geo::new();
            w.tex(Tex::Wood).torus_oriented(Vec3::ZERO, Quat::from_rotation_x(1.571), 0.7, 0.07, WALNUT).ball(Vec3::ZERO, 0.13, WALNUT);
            for k in 0..8 {
                let a = k as f32 * 0.785;
                w.capsule(Vec3::ZERO, Vec3::new(a.cos(), a.sin(), 0.0) * 0.68, 0.035, 0.035, OAK);
            }
            g.append(&w, Transform::from_xyz(s * 5.4, 0.75, 1.1).with_rotation(Quat::from_rotation_y(s * 0.5) * Quat::from_rotation_x(-0.2)));
        }
        // Mostrador donde se apoya la gente.
        g.tex(Tex::Wood).rounded_box(Vec3::new(0.0, 0.92, 3.1), Vec3::new(6.4, 0.07, 0.24), 0.04, OAK);
        for k in 0..14 {
            g.block(Vec3::new((k as f32 - 6.5) * 0.92, 0.45, 3.05), Vec3::new(0.44, 0.45, 0.05), plank(k + 60));
        }
        // Pueblo: fachadas de madera y mesetas rojas.
        for k in 0..8usize {
            let x = (k as f32 - 3.5) * 6.4;
            if x.abs() < 4.0 {
                continue;
            }
            let (w, h) = (4.6, 4.0 + 1.6 * dice(k));
            let c = [hex(0xc98f62), hex(0xa9c0a8), hex(0xd8b070), hex(0xb98a9a)][k % 4];
            g.tex(Tex::Wood).block(Vec3::new(x, h / 2.0, -9.0), Vec3::new(w / 2.0, h / 2.0, 1.4), c);
            g.block(Vec3::new(x, h + 0.35, -7.6), Vec3::new(w / 2.0 + 0.15, 0.75, 0.1), lighten(c, 0.12));
            g.block(Vec3::new(x, 2.4, -7.1), Vec3::new(w / 2.0 + 0.1, 0.06, 0.7), WALNUT);
            for s in [-1.0f32, 1.0] {
                g.block(Vec3::new(x + s * w * 0.46, 1.2, -6.5), Vec3::new(0.07, 1.2, 0.07), WALNUT);
                g.tex(Tex::Lamp).block(Vec3::new(x + s * 1.3, 1.45, -7.57), Vec3::new(0.42, 0.5, 0.03), hex(0xffc873)).tex(Tex::Wood);
                g.block(Vec3::new(x + s * 0.32, 0.85, -7.57), Vec3::new(0.29, 0.75, 0.04), WALNUT);
            }
        }
        for (x, z, r, h) in [(-28.0, -50.0, 11.0, 15.0), (24.0, -56.0, 14.0, 18.0), (4.0, -64.0, 9.0, 13.0), (-52.0, -58.0, 13.0, 12.0), (54.0, -52.0, 12.0, 14.0)] {
            g.tex(Tex::Rock).lathe(Vec3::new(x, -1.0, z), &[(r * 1.5, 0.0), (r * 1.1, h * 0.35), (r * 0.95, h * 0.4), (r * 0.88, h * 0.94), (r * 0.8, h), (0.0, h)], 24, hex(0xe07f52));
        }
        // Al fondo, la feria: patas de las norias y el depósito del pueblo.
        for (x, y, z, _) in wheels {
            for s in [-1.0f32, 1.0] {
                for dz in [-0.9f32, 0.9] {
                    g.tex(Tex::Metal).capsule(Vec3::new(x + s * 2.6, 0.0, z + dz), Vec3::new(x, y, z + dz), 0.14, 0.12, CREAM);
                }
            }
        }
        g.append(&tank(), put(-8.6, 0.0, -13.5, 0.4, 0.95));
        // Alfombra de paja y herraduras delante del mostrador.
        for k in 0..60usize {
            let at = Vec3::new((dice(k) - 0.5) * 15.0, 0.02, 2.2 + 4.6 * dice(k + 90));
            let q = Quat::from_rotation_y(dice(k + 5) * 3.0);
            g.tex(Tex::Hair).capsule(at, at + q * Vec3::X * 0.32, 0.014, 0.01, hex(0xffdc86));
        }
        for s in [-1.0f32, 1.0] {
            // Sacos y barril con palomitas en las esquinas, por delante de todo.
            g.append(&props::barrel(hex(0xa8683c)), put(s * 5.35, 0.0, 5.6, 0.0, 0.9));
            for k in 0..16usize {
                let d = Vec2::from_angle(k as f32 * 2.4) * 0.4 * (k as f32 / 16.0).sqrt();
                g.tex(Tex::Cloth).ball(Vec3::new(s * 5.35 + d.x, 1.1 + 0.14 * (1.0 - d.length() * 2.0), 5.6 + d.y), 0.11, if k % 4 == 0 { hex(0xffe08a) } else { hex(0xfff6e0) });
            }
            g.tex(Tex::Cloth).ellipsoid(Vec3::new(s * 6.3, 0.42, 4.7), Vec3::new(0.52, 0.5, 0.42), hex(0xe2c490)).ellipsoid(Vec3::new(s * 6.3, 0.95, 4.7), Vec3::new(0.2, 0.14, 0.18), hex(0xe2c490));
        }
        g
    });
    let mut kids = vec![set, crate::sky::dome(kit, hex(0xffb377), hex(0x7a5fc0))];
    for (x, y, z, w) in wheels {
        let e = kit.toy(ferris(), xyz(x, y, z));
        kit.commands.entity(e).insert(Spin(Vec3::Z * w));
        kids.push(e);
    }
    kids.extend(flurry(kit, 30, hex(0xffd08a), Vec3::new(9.0, 7.0, 5.0), -0.08, 0.026));
    // Sol poniente.
    let glow = kit.mats.glow.clone();
    let mut sun = Geo::new();
    sun.disc_z(Vec3::ZERO, 9.0, hex(0xfff0b8));
    let e = kit.geo(sun, &glow, xyz(-14.0, 11.0, -150.0));
    kit.commands.entity(e).insert(NotShadowCaster);
    kids.push(e);
    for (x, y) in [(-2.8, 6.0), (2.8, 6.0), (0.0, 3.6)] {
        kids.push(lamp(kit, Vec3::new(x, y, 2.4), hex(0xffc27a), 330_000.0, 9.0));
    }
    // Matojos rodantes.
    for k in 0..3usize {
        let mut b = Geo::new();
        b.tex(Tex::Bark);
        for j in 0..9 {
            let q = Quat::from_euler(EulerRot::XYZ, j as f32, j as f32 * 1.7, 0.0);
            b.torus_oriented(Vec3::ZERO, q, 0.36, 0.018, hex(0xb98a4e));
        }
        let at = Vec3::new(-14.0 + 11.0 * k as f32, 0.38, -3.6 - k as f32);
        let holder = kit.root(Transform::from_translation(at));
        let ball = kit.toy(b, Transform::IDENTITY);
        kit.commands.entity(ball).insert(Spin(Vec3::NEG_Z * 3.2));
        kit.adopt(holder, &[ball]);
        kit.commands.entity(holder).insert(Cross { velocity: Vec3::X * 1.25, limit: 18.0 });
        kids.push(holder);
    }
    kids
}

/// Escopeta de corchos.
fn popgun(c: Color) -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Wood).capsule(Vec3::new(0.0, -0.06, 0.18), Vec3::new(0.0, 0.0, -0.1), 0.05, 0.045, WALNUT);
    g.tex(Tex::Metal).capsule(Vec3::new(0.0, 0.02, -0.05), Vec3::new(0.0, 0.04, -0.62), 0.032, 0.036, hex(0xaab2c0));
    g.tex(Tex::Plain).ball(Vec3::new(0.0, 0.04, -0.66), 0.05, hex(0xe0b070));
    g.torus_oriented(Vec3::new(0.0, 0.04, -0.5), Quat::from_rotation_x(1.571), 0.045, 0.018, c);
    g
}

const STAND: f32 = 3.75;

fn spacing(n: usize) -> f32 {
    (9.6 / n as f32).min(1.9)
}

fn setup(mut kit: Kit, session: Res<Session>, seats: Res<Seats>, run: Res<Run>, mut rig: ResMut<CameraRig>) {
    let root = scene_root(&mut kit);
    let n = session.len();
    let mut kids = scenery(&mut kit);
    for (i, x) in row(n, spacing(n)).into_iter().enumerate() {
        // De espaldas y algo ladeados, para que se les reconozca.
        kids.push(player(&mut kit, &session, i, put(x, 0.0, STAND, std::f32::consts::PI, 0.86), Anim::Aim));
        kids.push(kit.toy(popgun(PLAYER_COLORS[i]), xyz(x + 0.12, 1.25, STAND - 0.55)));
        let mut h = Geo::new();
        halo(&mut h, Vec3::new(x, 0.0, STAND), 0.5, i);
        kids.push(kit.toy(h, Transform::IDENTITY));
    }
    let meshes = [kit.meshes.add(cowboy().build()), kit.meshes.add(princess().build())];
    let toy = kit.mats.toy.clone();
    for k in 0..HOLES {
        for (p, m) in meshes.iter().enumerate() {
            kids.push(kit.commands.spawn((Mesh3d(m.clone()), MeshMaterial3d(toy.clone()), Transform::from_translation(hole(k)), Visibility::Hidden, Board(k, p == 1))).id());
        }
        // Quien juega con el teclado necesita saber qué número es cada hueco.
        if !seats.0[0].online() && !run.bot(&session, &seats, 0) {
            let t = crate::ui::world::tag(&mut kit.commands, crate::ui::world::WorldLabel::point(hole(k) + Vec3::new(-0.62, -0.62, 0.4)), &(k + 1).to_string(), 21.0, GOLD, WALNUT);
            kit.commands.entity(t).insert(DespawnOnExit(Screen::Minigame));
        }
    }
    kit.adopt(root, &kids);
    rig.cut_to(Vec3::new(0.0, 5.2, 14.7), Vec3::new(0.0, 2.6, 0.0), 0.62);
    // De las norias a la caseta.
    opening(&mut kit, &rig, vec![
        (Vec3::new(9.4, 1.5, 6.4), Vec3::new(-9.0, 6.0, -18.0), 0.8),
        (Vec3::new(5.0, 3.0, 10.4), Vec3::new(0.0, 3.2, 0.0), 0.7),
    ], 0.0);
    kit.commands.insert_resource(Fair { g: Gallery::new(n), plans: vec![] });
}

fn play(
    mut kit: Kit,
    mut table: Table,
    mut s: ResMut<Fair>,
    seats: Res<Seats>,
    mouse: Res<ButtonInput<MouseButton>>,
    window: Query<&Window>,
    camera: Query<(&Camera, &GlobalTransform), With<MainCamera>>,
    mut boards: Query<(&Board, &mut Transform, &mut Visibility)>,
    mut actors: Query<(&Actor, &mut AvatarAnim)>,
) {
    let s = &mut *s;
    let (n, t, level) = (table.n(), table.t(), table.level());
    for k in s.g.advance(t, rand::random) {
        sfx(&mut kit.commands, Sfx::Pop);
        let x = s.g.holes[k].expect("acaba de asomar");
        for i in (0..n).filter(|i| table.bot(*i)) {
            if let Some(wait) = reflex(level, x.princess) {
                s.plans.push((t + wait, i, k, x.id));
            }
        }
    }
    let mut shots: Vec<(usize, usize)> = table.picked().into_iter().map(|(i, k)| (i, k as usize)).collect();
    // En el PC también se apunta con el ratón a la propia caseta.
    if mouse.just_pressed(MouseButton::Left) && !seats.0[0].online() && !table.bot(0) && let (Ok(w), Ok((cam, view))) = (window.single(), camera.single()) && let Some(p) = w.cursor_position() {
        let near = (0..HOLES)
            .filter_map(|k| Some((k, cam.world_to_viewport(view, hole(k)).ok()?.distance(p))))
            .min_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((k, d)) = near && d < w.height() * 0.09 {
            shots.push((0, k));
        }
    }
    let g = &s.g;
    s.plans.retain(|(at, i, k, id)| {
        let live = g.up(*k).is_some_and(|x| x.id == *id);
        if live && t >= *at {
            shots.push((*i, *k));
        }
        live && t < *at
    });
    let xs = row(n, spacing(n));
    for (i, k) in shots {
        let shot = s.g.shoot(i, k, t);
        if shot == Shot::Reloading {
            continue;
        }
        let target = hole(k) + Vec3::new(0.0, -0.1, 0.15);
        let mut cork = Geo::new();
        cork.tex(Tex::Plain).ball(Vec3::ZERO, 0.075, hex(0xe0b070));
        let from = Vec3::new(xs[i] + 0.12, 1.3, STAND - 1.2);
        let e = kit.toy(cork, Transform::from_translation(from));
        kit.commands.entity(e).insert(Toss { from, to: target, height: 0.25, spin: Vec3::X * 9.0, t: 0.0, seconds: 0.12, vanish: true });
        loose(&mut kit, e);
        match shot {
            Shot::Cowboy => {
                sfx(&mut kit.commands, Sfx::Shot);
                burst(&mut kit, target, hex(0xe8b878), 10, 0.07, 2.6);
                pop_text(&mut kit, target + Vec3::Y * 0.3, "+1", 44.0, accent(i), 0.7);
            }
            Shot::Princess => {
                sfx(&mut kit.commands, Sfx::Bad);
                burst(&mut kit, target, hex(0xff6aa8), 10, 0.07, 2.6);
                pop_text(&mut kit, target + Vec3::Y * 0.3, "-1", 44.0, darken(PLAYER_COLORS[i], 0.35), 0.9);
                jolt(&mut kit, i);
            }
            _ => sfx(&mut kit.commands, Sfx::Hop),
        }
    }
    for (b, mut at, mut seen) in &mut boards {
        let x = s.g.holes[b.0].filter(|x| x.princess == b.1);
        seen.set_if_neq(if x.is_some() { Visibility::Inherited } else { Visibility::Hidden });
        let Some(x) = x else { continue };
        // Asoma con un rebote, se esconde al caducar y cae de espaldas si le dan.
        let rise = ((t - x.born) / 0.16).clamp(0.0, 1.0);
        let hide = ((x.until - t) / 0.14).clamp(0.0, 1.0);
        let k = if x.hit.is_some() { 1.0 } else { rise.min(hide) };
        at.translation = hole(b.0) + Vec3::new(0.0, -0.58 - 1.15 * (1.0 - k), -0.3);
        let fall = x.hit.map_or(0.0, |h| ((t - h) / 0.22).clamp(0.0, 1.0));
        at.rotation = Quat::from_rotation_x(-1.5 * fall * fall) * Quat::from_rotation_z(0.05 * (t * 9.0 + b.0 as f32).sin() * (1.0 - fall));
    }
    for (_, mut anim) in &mut actors {
        anim.play(Anim::Aim);
    }
    table.clock(decimal((SECONDS - t).max(0.0), 0));
    for i in 0..n {
        let p = s.g.points[i];
        table.score(i, if p.abs() == 1 { format!("{p} punto") } else { format!("{p} puntos") });
        table.pad(i, format!("Llevas {p}. ¡A por los vaqueros!"), true, s.g.pad());
    }
    if t > SECONDS {
        for (i, p) in s.g.points.clone().into_iter().enumerate() {
            table.record(i, p as f32);
        }
        table.run.finish(outcomes(&s.g.points));
    }
}

fn outcomes(points: &[i32]) -> Vec<Outcome> {
    places(&points.iter().map(|p| -p).collect::<Vec<_>>())
        .into_iter()
        .zip(points)
        .map(|(place, p)| Outcome { place, detail: if p.abs() == 1 { format!("{p} punto") } else { format!("{p} puntos") } })
        .collect()
}

pub fn miniature(kit: &mut Kit, kids: &mut Vec<Entity>) -> (Vec3, Vec3, f32, Color) {
    kids.extend(scenery(kit));
    for (k, p) in [(0, false), (2, true), (4, false), (3, true), (8, false)] {
        kids.push(kit.toy(if p { princess() } else { cowboy() }, Transform::from_translation(hole(k) + Vec3::new(0.0, -0.58, -0.3))));
    }
    for (i, x) in row(2, 3.0).into_iter().enumerate() {
        kids.push(kit.avatar_playing(&dressed(i + 2, [0, 4][i]), put(x, 0.0, STAND, 2.7, 0.86), Anim::Aim, i as f32));
        kids.push(kit.toy(popgun(PLAYER_COLORS[i]), xyz(x + 0.12, 1.25, STAND - 0.55)));
    }
    (Vec3::new(2.6, 4.2, 14.4), Vec3::new(0.0, 3.55, 0.0), 0.6, hex(0xffb98a))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with(princess: bool) -> Gallery {
        let mut g = Gallery::new(2);
        g.holes[4] = Some(Target { princess, id: 1, born: 0.0, until: 2.0, hit: None });
        g
    }

    #[test]
    fn cowboys_add_one_and_princesses_take_one() {
        let mut g = with(false);
        assert_eq!(g.shoot(0, 4, 1.0), Shot::Cowboy);
        assert_eq!(g.points, [1, 0]);
        // El segundo llega tarde: la tablilla ya ha caído.
        assert_eq!(g.shoot(1, 4, 1.05), Shot::Air);
        assert_eq!(g.points, [1, 0]);
        let mut g = with(true);
        assert_eq!(g.shoot(1, 4, 1.0), Shot::Princess);
        assert_eq!(g.points, [0, -1]);
    }

    #[test]
    fn mashing_every_hole_is_not_worth_it() {
        let mut g = with(false);
        assert_eq!(g.shoot(0, 0, 1.0), Shot::Air);
        assert_eq!(g.shoot(0, 4, 1.05), Shot::Reloading);
        assert_eq!(g.shoot(0, 4, 1.0 + RELOAD + 0.01), Shot::Cowboy);
    }

    #[test]
    fn the_phone_sees_the_same_holes() {
        let mut g = with(false);
        g.holes[0] = Some(Target { princess: true, id: 2, born: 0.0, until: 2.0, hit: None });
        g.shoot(0, 4, 1.0);
        let Pad::Targets { cols, holes } = g.pad() else { panic!() };
        assert_eq!((cols, holes), (3, vec![2, 0, 0, 0, 3, 0, 0, 0, 0]));
        // Arriba a la izquierda en el móvil es arriba a la izquierda en la caseta.
        assert!(hole(0).x < hole(2).x && hole(0).y > hole(6).y);
    }

    /// De media: en una partida suelta, el azar puede sacar más princesas que vaqueros.
    #[test]
    fn there_is_plenty_to_shoot_at() {
        const GAMES: usize = 200;
        for n in [1, 8] {
            let (mut good, mut bad) = (0, 0);
            for _ in 0..GAMES {
                let mut g = Gallery::new(n);
                for k in 0..(SECONDS * 60.0) as usize {
                    for h in g.advance(k as f32 / 60.0, rand::random) {
                        if g.holes[h].unwrap().princess { bad += 1 } else { good += 1 }
                    }
                }
            }
            assert!(good >= 14 * GAMES && bad >= 4 * GAMES && good > bad, "{n}: {good} y {bad} en {GAMES} partidas");
        }
    }

    #[test]
    fn most_points_win() {
        let o = outcomes(&[3, -1, 7, 3]);
        assert_eq!(o.iter().map(|o| o.place).collect::<Vec<_>>(), [2, 4, 1, 2]);
        assert_eq!(o[1].detail, "-1 punto");
    }
}
