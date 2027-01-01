//! El foco cazador: una plaza a oscuras, una torre y muchas ganas de no salir en la foto.

use super::decor::*;
use super::shared::*;
use super::table::*;
use super::*;
use crate::avatar::{Anim, AvatarAnim};
use crate::booth::dressed;
use crate::network::Pad;
use crate::props;
use crate::textures::Tex;

const SECONDS: f32 = 25.0;
const HALF: Vec2 = Vec2::new(7.4, 4.4);
/// Segundos bajo la luz para quedar fuera.
const CAUGHT: f32 = 0.7;
const RUN: f32 = 5.2;
/// Lo que quema la luz a la sombra de una estatua: protege, pero no para siempre.
const SHADE: f32 = 0.2;
/// La torre, vista desde arriba, y la altura de la lámpara.
const TOWER: Vec2 = Vec2::new(0.0, -8.6);
const LAMP: Vec3 = Vec3::new(0.0, 7.6, -8.6);
/// Estatuas y columnas: centro y radio de cada una.
const COVER: [(Vec2, f32); 7] = [
    (Vec2::new(-4.6, -1.6), 0.62), (Vec2::new(4.6, -1.6), 0.62), (Vec2::new(0.0, 0.2), 0.8),
    (Vec2::new(-6.2, 2.0), 0.5), (Vec2::new(6.2, 2.0), 0.5), (Vec2::new(-2.6, 2.5), 0.5), (Vec2::new(2.6, 2.5), 0.5),
];

/// La persecución, sin escena. Con más gente que cazar, el foco es más grande y más rápido.
#[derive(Clone, Debug)]
struct Chase {
    all: Vec<Mover>,
    solo: usize,
    light: Vec2,
    heat: Vec<f32>,
    lost: Vec<Option<f32>>,
}

fn beam_radius(h: usize) -> f32 {
    1.15 + 0.05 * h as f32
}

fn beam_speed(h: usize) -> f32 {
    3.75 + 0.06 * h as f32 - 0.5 / h as f32
}

/// ¿Hay una estatua entre la torre y ese punto?
fn covered(p: Vec2) -> bool {
    let d = p - TOWER;
    let far = d.length();
    let dir = d / far;
    COVER.iter().any(|(c, r)| {
        let along = (*c - TOWER).dot(dir);
        // La lámpara está alta: la sombra solo cubre lo que queda cerca, detrás de la estatua.
        along < far && far - along < 1.9 && (*c - TOWER).perp_dot(dir).abs() < r * 0.85
    })
}

impl Chase {
    fn new(n: usize, solo: usize) -> Self {
        let spots = row(n - 1, 1.7);
        let mut k = 0;
        let all = (0..n)
            .map(|i| {
                if i == solo {
                    return Mover { out: true, ..Mover::new(TOWER) };
                }
                k += 1;
                Mover::new(Vec2::new(spots[k - 1], 3.7))
            })
            .collect();
        Self { all, solo, light: Vec2::new(0.0, -3.4), heat: vec![0.0; n], lost: vec![None; n] }
    }

    fn runners(&self) -> usize {
        self.all.len() - 1
    }

    fn alive(&self) -> Vec<usize> {
        (0..self.all.len()).filter(|i| *i != self.solo && self.lost[*i].is_none()).collect()
    }

    fn lit(&self, i: usize) -> bool {
        self.all[i].at.distance(self.light) < beam_radius(self.runners())
    }

    /// Un paso. Devuelve a quién se ha llevado la luz.
    fn step(&mut self, aim: Vec2, sticks: &[Vec2], t: f32, dt: f32) -> Vec<usize> {
        let to = aim.clamp(-HALF, HALF) - self.light;
        self.light += to.clamp_length_max(beam_speed(self.runners()) * dt);
        let mut gone = vec![];
        for i in self.alive() {
            let m = &mut self.all[i];
            m.drive(sticks[i], RUN, 10.0, dt);
            m.at = m.at.clamp(-HALF, HALF);
            for (c, r) in COVER {
                let d = m.at - c;
                if d.length() < r + 0.3 {
                    m.at = c + d.normalize_or(Vec2::Y) * (r + 0.3);
                }
            }
            let burn = if covered(self.all[i].at) { SHADE } else { 1.0 };
            self.heat[i] = if self.lit(i) { self.heat[i] + burn * dt } else { (self.heat[i] - 0.6 * dt).max(0.0) };
            if self.heat[i] >= CAUGHT {
                self.lost[i] = Some(t);
                self.all[i].out = true;
                gone.push(i);
            }
        }
        jostle(&mut self.all, 0.3);
        gone
    }

    /// La CPU de la torre: a por el más cercano (mejor si ya está caliente), adelantándose.
    fn hunt(&self, t: f32, level: Difficulty) -> Vec2 {
        let shy = |i: &usize| self.all[*i].at.distance(self.light) - 3.0 * self.heat[*i] + if covered(self.all[*i].at) { 2.0 } else { 0.0 };
        let prey = self.alive().into_iter().min_by(|a, b| shy(a).total_cmp(&shy(b)));
        let wobble = Vec2::from_angle(t * 2.3) * by_level(level, [1.0, 0.7, 0.45]) + Vec2::from_angle(-t * 1.3) * by_level(level, [0.6, 0.45, 0.3]);
        prey.map_or(Vec2::ZERO, |i| self.all[i].at + self.all[i].vel * by_level(level, [0.0, 0.08, 0.15]) + wobble)
    }

    /// La CPU que huye: si la luz se acerca, prueba doce direcciones y corre hacia la que más
    /// lejos la deja; si no, se pone tras una estatua.
    fn flee(&self, i: usize, t: f32, level: Difficulty) -> Vec2 {
        let me = self.all[i].at;
        let d = me - self.light;
        let fear = beam_radius(self.runners()) + if covered(me) { 1.0 } else { by_level(level, [2.4, 3.0, 3.6]) };
        let own = Vec2::from_angle(t * 0.8 + i as f32 * 2.0);
        if d.length() < fear {
            let far = RUN * by_level(level, [0.35, 0.55, 0.8]);
            let worth = |u: &Vec2| {
                let end = (me + *u * far).clamp(-HALF, HALF);
                let mid = (me + *u * far * 0.4).clamp(-HALF, HALF);
                end.distance(self.light).min(mid.distance(self.light) * 1.6) - 0.12 * end.length() + 0.25 * u.dot(self.all[i].vel) / RUN
            };
            let best = (0..12).map(|k| Vec2::from_angle(k as f32 * std::f32::consts::TAU / 12.0)).max_by(|a, b| worth(a).total_cmp(&worth(b)));
            return best.unwrap_or(Vec2::X) + own * by_level(level, [0.6, 0.35, 0.15]);
        }
        // A la sombra más próxima que no quede hacia la luz.
        let hide = COVER.iter().map(|(c, r)| *c + (*c - TOWER).normalize() * (r + 0.75)).max_by(|a, b| {
            let k = |p: &Vec2| p.distance(self.light) * 0.5 - p.distance(me) + 0.5 * dice(i * 7 + (p.x * 3.0).abs() as usize);
            k(a).total_cmp(&k(b))
        });
        hide.map_or(Vec2::ZERO, |p| seek(me, p)) * by_level(level, [0.6, 0.85, 1.0]) + own * by_level(level, [0.35, 0.15, 0.05])
    }
}

#[derive(Resource)]
struct Night {
    chase: Chase,
    beam: Entity,
    pool: Entity,
    lamp: Entity,
    head: Entity,
    ended: Option<(f32, bool)>,
}

pub fn plugin(app: &mut App) {
    install(app, MinigameId::SpotlightHunter, setup, play);
}

/// Estatua de piedra de un personaje saludando.
fn statue(k: usize, r: f32) -> Geo {
    let c = hex(0xdad6ee);
    let mut g = Geo::new();
    g.tex(Tex::Masonry).cylinder(Vec3::ZERO, r, 0.5, 0.06, hex(0xa29ec2)).cylinder(Vec3::Y * 0.5, r * 0.82, 0.14, 0.04, c);
    g.tex(Tex::Concrete);
    let y = 0.62;
    let lean = if k.is_multiple_of(2) { 0.08 } else { -0.08 };
    for s in [-1.0f32, 1.0] {
        g.capsule(Vec3::new(s * 0.17, y, 0.0), Vec3::new(s * 0.12, y + 0.7, 0.0), 0.13, 0.13, c);
    }
    g.lathe(Vec3::new(0.0, y + 0.6, 0.0), &[(0.26, 0.0), (0.34, 0.55), (0.2, 0.8), (0.0, 0.84)], 18, c);
    g.ellipsoid(Vec3::new(lean, y + 1.72, 0.03), Vec3::new(0.27, 0.3, 0.27), c);
    g.capsule(Vec3::new(0.32, y + 1.25, 0.0), Vec3::new(0.62, y + if k.is_multiple_of(2) { 1.95 } else { 1.0 }, 0.1), 0.1, 0.09, c);
    g.capsule(Vec3::new(-0.32, y + 1.25, 0.0), Vec3::new(-0.42, y + 0.75, 0.3), 0.1, 0.09, c);
    match k % 3 {
        0 => {
            g.append(&star(0.36, c), xyz(0.66, y + 2.2, 0.1));
        }
        1 => {
            g.cylinder(Vec3::new(lean, y + 1.92, 0.0), 0.42, 0.06, 0.02, c).cylinder(Vec3::new(lean, y + 1.96, 0.0), 0.25, 0.32, 0.03, c);
        }
        _ => {
            g.lathe(Vec3::new(lean, y + 1.95, 0.0), &[(0.24, 0.0), (0.28, 0.2), (0.0, 0.08)], 7, c);
        }
    }
    g
}

/// Columna rota con hiedra: tapa, pero deja ver quién corre por detrás.
fn ruin(k: usize, r: f32) -> Geo {
    let c = hex(0xcfcae6);
    // Alta de sobra: su sombra tiene que tapar de verdad todo lo que protege `covered`.
    let h = 2.3 + 0.4 * dice(k);
    let mut g = Geo::new();
    g.tex(Tex::Masonry).block(Vec3::Y * 0.14, Vec3::new(r * 1.4, 0.14, r * 1.4), c).torus(Vec3::Y * 0.34, r * 1.08, r * 0.2, c);
    g.tex(Tex::Concrete).surface(36, 6, true, |u, v| {
        let a = -u * std::f32::consts::TAU;
        let rr = r * (1.0 - 0.07 * (a * 9.0).cos().abs());
        Vec3::new(a.cos() * rr, 0.3 + v * (h + 0.32 * (a + k as f32).sin() + 0.1 * (a * 4.0).sin()), a.sin() * rr)
    }, |_, _| c);
    g.ellipsoid_res(Vec3::Y * (h + 0.22), Vec3::new(r * 0.97, 0.3, r * 0.97), darken(c, 0.1), 20, 8);
    for j in 0..15usize {
        let (a, y) = (j as f32 * 0.55 + k as f32, 0.25 + j as f32 / 15.0 * h);
        g.tex(Tex::Leaf).ellipsoid_res(Vec3::new(a.cos() * r * 1.02, y, a.sin() * r * 1.02), Vec3::new(0.17, 0.12, 0.15), mix(hex(0x4f8a6c), hex(0x79b070), dice(j)), 9, 6);
    }
    g.tex(Tex::Masonry).rounded_box_q(Vec3::new(r * 1.7, 0.13, 0.35), Quat::from_rotation_y(k as f32) * Quat::from_rotation_z(0.3), Vec3::new(0.2, 0.13, 0.16), 0.05, c);
    g
}

/// Gato en la balaustrada, con los ojos encendidos.
fn cat() -> Geo {
    let mut g = Geo::new();
    let c = hex(0x3a3352);
    g.tex(Tex::Hair).ellipsoid(Vec3::Y * 0.22, Vec3::new(0.15, 0.24, 0.17), c).ball(Vec3::new(0.0, 0.52, 0.05), 0.15, c);
    for s in [-1.0f32, 1.0] {
        g.cone(Vec3::new(s * 0.085, 0.62, 0.04), 0.055, 0.12, c).capsule(Vec3::new(s * 0.07, 0.05, 0.1), Vec3::new(s * 0.07, 0.03, 0.17), 0.045, 0.045, c);
        g.tex(Tex::Lamp).ellipsoid_res(Vec3::new(s * 0.058, 0.54, 0.185), Vec3::new(0.026, 0.034, 0.012), hex(0xd8ff7a), 8, 6).tex(Tex::Hair);
    }
    g
}

/// Cabina de mandos colgada de la torre: quien lleva el foco trabaja aquí, a la vista de todos.
const CABIN: Vec3 = Vec3::new(0.0, 1.45, -6.35);

fn cabin() -> Geo {
    let mut g = Geo::new();
    let (wood, brass) = (hex(0x8a5a44), hex(0xe0b050));
    g.tex(Tex::Wood).rounded_box(Vec3::Y * -0.1, Vec3::new(1.5, 0.1, 0.95), 0.05, wood);
    for x in [-1.3f32, 1.3] {
        g.tex(Tex::Wood).tube(&[Vec3::new(x, -0.15, 0.7), Vec3::new(x * 0.9, -0.8, 0.0), Vec3::new(x * 0.8, -1.4, -0.7)], 0.09, darken(wood, 0.2));
        g.tex(Tex::Metal).capsule(Vec3::new(x * 1.1, 0.0, 0.85), Vec3::new(x * 1.1, 0.75, 0.85), 0.05, 0.05, brass).capsule(Vec3::new(x * 1.1, 0.72, 0.85), Vec3::new(x * 1.1, 0.72, -0.8), 0.035, 0.035, brass);
        g.tex(Tex::Lamp).ball(Vec3::new(x * 1.1, 0.88, 0.85), 0.13, hex(0xff5a5a));
    }
    // Pupitre con palancas, relojes y botones, por debajo de la cintura.
    g.tex(Tex::Metal).rounded_box(Vec3::new(0.0, 0.28, 0.78), Vec3::new(1.2, 0.3, 0.16), 0.06, hex(0x5a5f8c));
    for k in 0..7 {
        g.tex(Tex::Lamp).ball(Vec3::new(-0.96 + k as f32 * 0.32, 0.38, 0.95), 0.075, four(k));
    }
    for x in [-0.8f32, -0.55, 0.62] {
        g.tex(Tex::Metal).capsule(Vec3::new(x, 0.55, 0.76), Vec3::new(x + 0.06, 0.85, 0.7), 0.025, 0.025, brass).tex(Tex::Plain).ball(Vec3::new(x + 0.06, 0.88, 0.7), 0.06, hex(0xf0434c));
    }
    g.tex(Tex::Stripes).block(Vec3::new(0.0, 0.1, 0.95), Vec3::new(1.2, 0.07, 0.012), hex(0xffd23f));
    g
}

/// Dónde esperan los pillados: contra la balaustrada del fondo, a los lados de la torre.
fn bench_spot(k: usize) -> Vec3 {
    let s = if k.is_multiple_of(2) { -1.0f32 } else { 1.0 };
    Vec3::new(s * (2.9 + 1.15 * (k / 2) as f32), 0.0, -5.15)
}

fn scenery(kit: &mut Kit) -> Vec<Entity> {
    let set = kit.scenery("spotlight_hunter", 0, || {
        let mut g = Geo::new();
        g.tex(Tex::Cobble).block(Vec3::new(0.0, -0.1, 0.0), Vec3::new(HALF.x + 1.4, 0.1, HALF.y + 1.2), hex(0x8f8bb4));
        g.tex(Tex::Grass).disc(Vec3::Y * -0.12, 70.0, hex(0x4f7a68));
        for (r, c) in [(3.4f32, hex(0xb4accf)), (2.3, hex(0xa79fc6))] {
            g.tex(Tex::Cobble).lathe(Vec3::Y * 0.01, &[(r, 0.0), (r - 0.3, 0.0)], 56, c);
        }
        for (k, (c, r)) in COVER.into_iter().enumerate() {
            if k >= 3 {
                g.append(&ruin(k, r * 0.85), xyz(c.x, 0.0, c.y));
            } else {
                g.append(&statue(k, r), xyz(c.x, 0.0, c.y).with_scale(Vec3::splat(1.15)));
            }
        }
        // Balaustrada.
        for s in [-1.0f32, 1.0] {
            for k in 0..15 {
                let z = -5.2 + k as f32 * 0.72;
                g.tex(Tex::Masonry).lathe(Vec3::new(s * (HALF.x + 1.1), 0.0, z), &[(0.12, 0.0), (0.18, 0.25), (0.07, 0.5), (0.13, 0.72), (0.0, 0.72)], 10, hex(0xb9b4d6));
            }
            g.tex(Tex::Masonry).rounded_box(Vec3::new(s * (HALF.x + 1.1), 0.78, -0.1), Vec3::new(0.2, 0.08, 5.4), 0.04, hex(0xc9c4e2));
            g.append(&bench(), put(s * 7.0, 0.0, -5.4, 0.0, 1.0));
        }
        g.append(&cabin(), Transform::from_translation(CABIN));
        // Calle adoquinada al fondo, con terrazas recogidas, setos bajos y guirnaldas de luces.
        g.tex(Tex::Cobble).block(Vec3::new(0.0, -0.105, -9.6), Vec3::new(26.0, 0.05, 4.0), hex(0x7a739c));
        for s in [-1.0f32, 1.0] {
            g.tex(Tex::Leaf).rounded_box(Vec3::new(s * 6.6, 0.25, -6.6), Vec3::new(3.2, 0.36, 0.34), 0.13, hex(0x4f8068));
            for k in 0..7usize {
                g.append(&props::flowers(PLAYER_COLORS[(k * 3 + 1) % 8], k as f32), put(s * (3.7 + k as f32 * 0.95), 0.25, -6.45, 0.0, 1.0));
            }
            for k in 0..2 {
                let x = s * (5.2 + 4.6 * k as f32);
                g.tex(Tex::Wood).cylinder(Vec3::new(x, 0.62, -8.6), 0.55, 0.07, 0.02, OAK).capsule(Vec3::new(x, -0.05, -8.6), Vec3::new(x, 0.62, -8.6), 0.06, 0.06, COAL);
                g.tex(Tex::Lamp).ball(Vec3::new(x, 0.8, -8.6), 0.09, hex(0xffc870));
                for q in [-0.95f32, 0.95] {
                    g.tex(Tex::Wood).cylinder(Vec3::new(x + q, 0.32, -8.5), 0.24, 0.06, 0.02, hex(0xc85a5a)).capsule(Vec3::new(x + q, -0.05, -8.5), Vec3::new(x + q, 0.32, -8.5), 0.04, 0.04, COAL);
                }
            }
            string_lights(&mut g, Vec3::new(s * 7.2, 3.1, -5.0), Vec3::new(s * 1.4, 4.2, -8.0), 0.8);
            string_lights(&mut g, Vec3::new(s * 7.2, 3.1, -5.0), Vec3::new(s * 13.5, 3.6, -9.6), 0.7);
        }
        // La torre del foco.
        g.tex(Tex::Masonry).lathe(Vec3::new(TOWER.x, -0.1, TOWER.y - 0.6), &[(1.9, 0.0), (1.5, 0.8), (1.25, 5.8), (1.9, 6.3), (1.9, 6.6), (0.0, 6.6)], 30, hex(0x9d97bf));
        for k in 0..8 {
            let a = k as f32 / 8.0 * std::f32::consts::TAU;
            g.tex(Tex::Masonry).block(Vec3::new(a.cos() * 1.68, 6.8, TOWER.y - 0.6 + a.sin() * 1.68), Vec3::splat(0.24), hex(0xb0aad0));
        }
        g.tex(Tex::Wood).rounded_box(Vec3::new(0.0, 0.95, TOWER.y + 0.98), Vec3::new(0.5, 1.0, 0.1), 0.08, hex(0x6a4a3a));
        for y in [3.0, 4.6] {
            g.tex(Tex::Lamp).rounded_box(Vec3::new(0.0, y, TOWER.y + 0.72), Vec3::new(0.18, 0.4, 0.1), 0.05, hex(0xffcf5a));
        }
        // Casas alrededor, con alguna luz encendida.
        for k in 0..8usize {
            let x = -17.5 + k as f32 * 5.0;
            if x.abs() < 3.0 {
                continue;
            }
            let c = mix(hex(0x5a5488), hex(0x6f5a90), dice(k));
            let h = 5.0 + 2.6 * dice(k + 4);
            g.append(&house(4.2, h, c, k), xyz(x, -0.1, -12.0 - 2.0 * dice(k)));
            for j in 0..3 {
                if dice(k * 5 + j) > 0.45 {
                    g.tex(Tex::Lamp).rounded_box(Vec3::new(x - 1.1 + j as f32 * 1.1, 2.4, -9.8 - 2.0 * dice(k)), Vec3::new(0.24, 0.32, 0.05), 0.04, hex(0xffc95a));
                }
            }
        }
        for k in 0..12usize {
            let s = if k % 2 == 0 { -1.0f32 } else { 1.0 };
            g.append(&props::tree(hex(0x3f7a6a), k as f32), put(s * (10.6 + 5.0 * dice(k)), -0.1, 5.0 - 12.0 * dice(k + 6), k as f32, 1.3 + 0.5 * dice(k)));
        }
        g.append(&moon(hex(0xf4efd8)), put(-10.0, 15.0, -30.0, 0.0, 2.6));
        for (x, z) in [(-HALF.x - 0.6, 4.6), (HALF.x + 0.6, 4.6), (-7.2, -5.0), (7.2, -5.0)] {
            g.append(&lamp_post(), xyz(x, 0.0, z));
        }
        g
    });
    let mut kids = vec![];
    for (x, z) in [(-HALF.x - 0.6, 4.6), (HALF.x + 0.6, 4.6), (-7.2, -5.0), (7.2, -5.0)] {
        kids.push(lamp(kit, Vec3::new(x, 3.0, z), hex(0xffb868), 260_000.0, 8.0));
    }
    kids.push(set);
    kids.push(crate::sky::dome(kit, hex(0x4a4a90), hex(0x141338)));
    for (k, (x, z)) in [(-HALF.x - 1.1, 0.4f32), (HALF.x + 1.1, -2.2), (HALF.x + 1.1, 2.6)].into_iter().enumerate() {
        let yaw = -x.signum() * 1.1;
        let e = kit.toy(cat(), put(x, 0.86, z, yaw, 1.25));
        kit.commands.entity(e).insert(Sway { base: Quat::from_rotation_y(yaw), axis: Vec3::Y, amp: 0.5, speed: 0.9 + 0.3 * k as f32, phase: k as f32 * 2.0 });
        kids.push(e);
    }
    // La cabina se ve siempre: ahí está quien os busca.
    kids.push(lamp(kit, CABIN + Vec3::new(0.0, 1.9, 1.3), hex(0xffc890), 330_000.0, 5.5));
    kids.extend(mist(kit, 9, hex(0x3a3f80), Vec3::new(12.0, 0.4, 8.0)));
    kids.extend(flurry(kit, 30, hex(0xffe9a8), Vec3::new(11.0, 4.0, 6.0), -0.12, 0.03));
    kids
}

/// Haz desde la lámpara hasta el suelo, charco de luz, luz de verdad y el propio foco.
fn searchlight(kit: &mut Kit, at: Vec2, r: f32) -> [Entity; 4] {
    let m = light_material(kit);
    let b = kit.geo(beam(hex(0xfff0b8), 1.0, 1.0), &m, aim_beam(at, r));
    let mut g = Geo::new();
    g.disc(Vec3::Y * 0.02, 1.0, hex(0x6a5f38)).lathe(Vec3::Y * 0.03, &[(1.0, 0.0), (0.93, 0.0)], 44, hex(0xffee9a));
    let pool = kit.geo(g, &m, xyz(at.x, 0.0, at.y).with_scale(Vec3::new(r, 1.0, r)));
    kit.commands.entity(b).insert(NotShadowCaster);
    kit.commands.entity(pool).insert(NotShadowCaster);
    let l = kit
        .commands
        .spawn((SpotLight { color: hex(0xfff1c4), intensity: 14_000_000.0, range: 26.0, outer_angle: 0.17, inner_angle: 0.1, shadows_enabled: true, ..default() }, aim_lamp(at)))
        .id();
    let mut h = Geo::new();
    h.tex(Tex::Metal).lathe(Vec3::Y * -0.6, &[(0.0, 1.1), (0.4, 1.05), (0.5, 0.5), (0.66, 0.0), (0.6, 0.0), (0.42, 0.5)], 24, hex(0x3f4468)).tex(Tex::Lamp).disc(Vec3::Y * -0.35, 0.5, hex(0xfff4c8));
    let head = kit.toy(h, aim_beam(at, 1.0).with_scale(Vec3::ONE));
    [b, pool, l, head]
}

fn aim_lamp(at: Vec2) -> Transform {
    Transform::from_translation(LAMP).looking_at(Vec3::new(at.x, 0.0, at.y), Vec3::Y)
}

/// El cono de `beam` apunta hacia abajo: se gira y se estira hasta el suelo.
fn aim_beam(at: Vec2, r: f32) -> Transform {
    let d = Vec3::new(at.x, 0.0, at.y) - LAMP;
    Transform::from_translation(LAMP).with_rotation(Quat::from_rotation_arc(Vec3::NEG_Y, d.normalize())).with_scale(Vec3::new(r, d.length(), r))
}

fn setup(mut kit: Kit, session: Res<Session>, run: Res<Run>, mut rig: ResMut<CameraRig>) {
    let root = scene_root(&mut kit);
    let chase = Chase::new(session.len(), run.solo());
    let mut kids = scenery(&mut kit);
    for (i, m) in chase.all.iter().enumerate() {
        let t = if i == chase.solo { put(CABIN.x, CABIN.y, CABIN.z, 0.0, 1.0) } else { put(m.at.x, 0.0, m.at.y, 0.0, 0.8) };
        let e = player(&mut kit, &session, i, t, Anim::Idle);
        name_over(&mut kit, e, i, &session, 2.2);
        kids.push(e);
    }
    let [beam, pool, lamp, head] = searchlight(&mut kit, chase.light, beam_radius(chase.runners()));
    kids.extend([beam, pool, lamp, head]);
    kit.adopt(root, &kids);
    rig.cut_to(Vec3::new(0.0, 11.5, 13.3), Vec3::new(0.0, 0.75, -1.4), 0.62);
    // Empieza en la cabina y retrocede sobre la plaza a oscuras.
    opening(&mut kit, &rig, vec![(Vec3::new(2.0, 2.7, -2.2), CABIN + Vec3::Y * 0.9, 0.66), (Vec3::new(-3.4, 4.4, 5.6), Vec3::new(0.0, 1.8, -4.4), 0.66)], 0.0);
    kit.commands.insert_resource(AimPlane { center: Vec3::ZERO, half: HALF });
    kit.commands.insert_resource(Night { chase, beam, pool, lamp, head, ended: None });
}

fn play(mut kit: Kit, mut table: Table, plane: Res<AimPlane>, mut s: ResMut<Night>, mut actors: Query<(&Actor, &mut Transform, &mut AvatarAnim)>, mut tf: Query<&mut Transform, Without<Actor>>) {
    let s = &mut *s;
    let (n, t, dt, level, solo) = (table.n(), table.t(), table.dt(), table.level(), s.chase.solo);
    let live = s.ended.is_none();
    if live {
        let aim = if table.bot(solo) { s.chase.hunt(t, level) } else { plane.ground(table.aim(solo)) };
        let sticks: Vec<Vec2> = (0..n).map(|i| if i == solo { Vec2::ZERO } else if table.bot(i) { s.chase.flee(i, t, level) } else { table.stick(i) }).collect();
        for i in s.chase.step(aim, &sticks, t, dt) {
            let at = Vec3::new(s.chase.all[i].at.x, 1.0, s.chase.all[i].at.y);
            smoke(&mut kit, at, hex(0xfff0a8), 0.9);
            pop_text(&mut kit, at + Vec3::Y, "¡Te vi!", 40.0, accent(i), 1.2);
            sfx(&mut kit.commands, Sfx::Shutter);
            sfx(&mut kit.commands, Sfx::Bad);
            jolt(&mut kit, i);
        }
    }
    let r = beam_radius(s.chase.runners());
    let at = s.chase.light;
    for (e, new) in [(s.beam, aim_beam(at, r)), (s.pool, xyz(at.x, 0.0, at.y).with_scale(Vec3::new(r, 1.0, r))), (s.lamp, aim_lamp(at)), (s.head, aim_beam(at, 1.0).with_scale(Vec3::ONE))] {
        if let Ok(mut p) = tf.get_mut(e) {
            *p = new;
        }
    }
    let left = s.chase.alive().len();
    if live && (left == 0 || t >= SECONDS) {
        s.ended = Some((t, left == 0));
        if left == 0 {
            hooray(&mut kit, CABIN + Vec3::Y * 2.0);
            close_up(&mut table.rig, CABIN + Vec3::Y * 0.9, 8.0);
        } else {
            for i in s.chase.alive() {
                hooray(&mut kit, Vec3::new(s.chase.all[i].at.x, 2.0, s.chase.all[i].at.y));
            }
        }
    }
    let ended = s.ended;
    for (a, mut p, mut anim) in &mut actors {
        let i = a.0;
        if i == solo {
            anim.play(match ended {
                Some((_, true)) => Anim::Party,
                Some(_) => Anim::Sad,
                None => Anim::Aim,
            });
            continue;
        }
        let m = &s.chase.all[i];
        if let Some(l) = s.chase.lost[i] {
            // Los pillados esperan contra la balaustrada del fondo, donde no estorban.
            let k = ((t - l) * 1.5).min(1.0);
            let goal = bench_spot(if i > solo { i - 1 } else { i });
            p.translation = Vec3::new(m.at.x, 0.0, m.at.y).lerp(goal, k) + Vec3::Y * 8.0 * k * (1.0 - k);
            p.rotation = Quat::IDENTITY;
            anim.play(if k < 1.0 { Anim::Tumble } else { Anim::Sad });
            continue;
        }
        m.pose(&mut p, &mut anim, 0.0);
        if ended.is_some() {
            anim.play(Anim::Party);
        } else if s.chase.heat[i] > 0.05 {
            // Tiembla mientras la luz le quema.
            p.translation.x += 0.05 * (t * 60.0).sin();
        }
    }
    table.clock(format!("{}", (SECONDS - ended.map_or(t, |e| e.0)).max(0.0).ceil()));
    table.score(solo, format!("Quedan {left}"));
    let marks = COVER.iter().map(|(c, _)| [c.x / HALF.x, -c.y / HALF.y]).collect();
    table.pad(solo, "Arrastra el dedo: ¡ilumínalos a todos!", ended.is_none(), Pad::Arena { round: false, hint: "Los puntos son estatuas: dan sombra".into(), marks });
    for i in (0..n).filter(|i| *i != solo) {
        let out = s.chase.lost[i].is_some();
        let hot = (s.chase.heat[i] / CAUGHT * 4.0).ceil() as usize;
        table.score(i, if out { "Pillado".into() } else if hot > 0 { "!".repeat(hot.min(4)) } else { "En la sombra".to_string() });
        table.joystick(i, if out { "¡Te han iluminado!" } else if hot > 0 { "¡Te da la luz! ¡Corre!" } else { "Huye de la luz o ponte tras una estatua" }, !out && ended.is_none(), None);
    }
    if let Some((e, won)) = ended.filter(|e| t > e.0 + 2.2) {
        for i in (0..n).filter(|i| *i != solo) {
            table.record(i, s.chase.lost[i].unwrap_or(e));
        }
        let got = s.chase.runners() - left;
        let lost = s.chase.lost.clone();
        let out = versus(n, solo, won, format!("Iluminó a {got}"), |i| lost[i].map_or("¡A salvo!".into(), |l| format!("{} s", decimal(l, 1))));
        table.run.finish(out);
    }
}

pub fn miniature(kit: &mut Kit, kids: &mut Vec<Entity>) -> (Vec3, Vec3, f32, Color) {
    kids.extend(scenery(kit));
    kids.extend(searchlight(kit, Vec2::new(1.7, 2.9), 1.5));
    kids.push(kit.avatar_playing(&dressed(3, 1), Transform::from_translation(CABIN), Anim::Aim, 0.0));
    for (i, (x, z, yaw)) in [(1.7, 3.0, 0.4f32), (-2.6, 3.6, -0.7), (-0.6, 4.2, -0.4)].into_iter().enumerate() {
        kids.push(kit.avatar_playing(&dressed(i, [0, 5, 6][i]), put(x, 0.0, z, yaw, 0.95), [Anim::Shock, Anim::Run, Anim::Run][i], i as f32 * 0.4));
    }
    (Vec3::new(0.6, 4.6, 10.8), Vec3::new(0.0, 1.9, 0.0), 0.62, hex(0x35357a))
}

/// Partida entera entre CPU: `Some(true)` si gana la torre.
#[cfg(test)]
fn duel_of_bots(n: usize, level: Difficulty) -> bool {
    let mut c = Chase::new(n, n - 1);
    let mut t = 0.0;
    while t < SECONDS && !c.alive().is_empty() {
        let aim = c.hunt(t, level);
        let sticks: Vec<_> = (0..n).map(|i| if i == c.solo { Vec2::ZERO } else { c.flee(i, t, level) + Vec2::from_angle(rand::random::<f32>() * 6.3) * 0.2 }).collect();
        c.step(aim, &sticks, t, 0.033);
        t += 0.033;
    }
    c.alive().is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn light_needs_its_time_and_statues_block_it() {
        let mut c = Chase::new(2, 1);
        c.all[0].at = Vec2::new(3.0, -3.0);
        c.light = Vec2::new(3.0, -3.0);
        let mut t = 0.0;
        while c.lost[0].is_none() && t < 5.0 {
            c.step(c.light, &[Vec2::ZERO; 2], t, 0.02);
            t += 0.02;
        }
        assert!((0.66..0.76).contains(&t), "{t}");
        // Detrás de la estatua del centro se aguanta mucho más, pero no toda la partida.
        let behind = COVER[2].0 + (COVER[2].0 - TOWER).normalize() * 1.2;
        assert!(covered(behind) && !covered(COVER[2].0 - Vec2::Y * 1.5) && !covered(Vec2::new(0.0, 4.3)));
        c.all[0].at = behind;
        c.light = behind;
        c.lost[0] = None;
        c.heat[0] = 0.0;
        for _ in 0..50 {
            c.step(behind, &[Vec2::ZERO; 2], t, 0.02);
        }
        assert!(c.lost[0].is_none() && c.heat[0] > 0.1);
    }

    #[test]
    fn neither_side_always_wins_from_one_to_seven() {
        for n in 2..=8 {
            let wins = [Difficulty::Easy, Difficulty::Medium, Difficulty::Hard].map(|level| (0..40).filter(|_| duel_of_bots(n, level)).count());
            println!("{n}: {wins:?} de 40");
            assert!((8..=112).contains(&wins.iter().sum::<usize>()), "{n}: {wins:?}");
        }
    }
}
