//! Remo sincronizado: dos canoas, un río turquesa y mucho que ponerse de acuerdo.

use std::f32::consts::{PI, TAU};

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

/// Mañana de regata: sol bajo y neblina dorada sobre el río.
pub const LOOK: Look = Look {
    sun: hex(0xffe6b4),
    ambient: hex(0xdcecff),
    brightness: 860.0,
    haze: hex(0xffe9c4),
    fog: (30.0, 135.0),
    ..Look::JUNGLE
};

const LENGTH: f32 = 84.0;
const LIMIT: f32 = 48.0;
/// Margen para que dos paladas cuenten como una.
const SYNC: f32 = 0.3;
/// Una palada no vale hasta que el remo ha vuelto.
const RETURN: f32 = 0.24;
/// Mitad del ancho navegable de cada calle, y centro de cada una.
const BANK: f32 = 1.35;
const LANE: f32 = 2.75;

/// Una canoa, sin escena. Positivo es hacia la derecha.
#[derive(Clone, Debug, Default)]
struct Canoe {
    z: f32,
    x: f32,
    turn: f32,
    speed: f32,
    /// Paladas de cada lado que esperan a su pareja: fuerza y edad.
    alone: [(f32, f32); 2],
    synced: u32,
}

impl Canoe {
    /// Palada por el lado `side` (0 izquierda) con la parte que le toca a quien rema.
    /// Devuelve si ha ido a la par con el otro lado.
    fn stroke(&mut self, side: usize, share: f32) -> bool {
        let (force, age) = self.alone[1 - side];
        let both = if age < SYNC { force.min(share) } else { 0.0 };
        if both > 0.0 {
            self.alone[1 - side].0 -= both;
            self.speed += 2.1 * both;
            self.turn *= 1.0 - 0.5 * both;
            self.synced += 1;
        }
        let rest = share - both;
        if rest > 0.01 {
            self.alone[side] = (self.alone[side].0 + rest, 0.0);
        }
        both > 0.0
    }

    /// Devuelve si acaba de chocar con la orilla.
    fn step(&mut self, dt: f32) -> bool {
        for side in 0..2 {
            let (force, age) = &mut self.alone[side];
            *age += dt;
            if *age >= SYNC && *force > 0.0 {
                // Remando solo por la izquierda, la canoa se va a la derecha.
                self.speed += 0.55 * *force;
                self.turn += 0.2 * *force * if side == 0 { 1.0 } else { -1.0 };
                *force = 0.0;
            }
        }
        self.turn = (self.turn * (1.0 - 0.9 * dt)).clamp(-0.7, 0.7);
        self.speed *= 1.0 - 0.85 * dt;
        self.z += self.speed * self.turn.cos() * dt;
        self.x += self.speed * self.turn.sin() * dt;
        let bump = self.x.abs() > BANK;
        if bump {
            self.x = self.x.clamp(-BANK, BANK);
            self.turn *= -0.45;
            self.speed *= 0.6;
        }
        bump
    }
}

/// Lado por el que rema cada uno; quien va solo usa los dos.
fn oar(teams: &Teams, i: usize) -> Option<usize> {
    (teams.members(teams.side(i)).len() > 1).then(|| teams.seat(i) % 2)
}

/// Parte de la palada de un lado que hace cada uno de los que reman por él.
fn share(teams: &Teams, i: usize) -> f32 {
    let Some(side) = oar(teams, i) else { return 1.0 };
    1.0 / teams.members(teams.side(i)).iter().filter(|j| oar(teams, **j) == Some(side)).count() as f32
}

#[derive(Resource)]
struct River {
    teams: Teams,
    canoes: [Canoe; 2],
    hulls: [Entity; 2],
    wakes: [Entity; 2],
    /// Lo que sigue el rótulo de cada jugador.
    marks: Vec<Entity>,
    /// Remos de cada jugador: uno por lado que lleve.
    oars: Vec<Vec<(usize, Entity)>>,
    /// Última palada de cada uno por cada lado.
    last: Vec<[f32; 2]>,
    /// Compás de cada equipo y desfase de cada CPU.
    beat: [f32; 2],
    late: Vec<f32>,
    done: [Option<f32>; 2],
    ended: Option<f32>,
}

pub fn plugin(app: &mut App) {
    install(app, MinigameId::SyncRowing, setup, play);
}

/// Canoa de madera de proa a popa sobre −Z.
fn canoe(c: Color) -> Geo {
    let mut g = Geo::new();
    let half = 2.1;
    let hull = |inner: f32| move |u: f32, v: f32| {
        let z = (u * 2.0 - 1.0) * half;
        let k = (z / half).abs();
        let w = (0.62 - inner) * (1.0 - k.powi(4)).max(0.0).sqrt() + 0.02;
        let a = (v - 0.5) * PI;
        Vec3::new(a.sin() * w, 0.42 + 0.35 * k.powi(3) - a.cos() * (0.42 - inner), z)
    };
    g.tex(Tex::Wood).surface(26, 12, false, |u, v| hull(0.0)(1.0 - u, v), move |p, _| if p.y > 0.3 { c } else { OAK });
    g.surface(26, 12, false, hull(0.07), |_, _| darken(OAK, 0.18));
    for z in [-1.1f32, -0.1, 0.9] {
        g.tex(Tex::Wood).rounded_box(Vec3::new(0.0, 0.3, z), Vec3::new(0.52, 0.04, 0.14), 0.02, WALNUT);
    }
    for s in [-1.0f32, 1.0] {
        // Franja clara que recorre el casco.
        g.tex(Tex::Wood).tube(&(0..=16).map(|k| { let z = -1.95 + 3.9 * k as f32 / 16.0; let q = (z / half).abs(); Vec3::new(s * (0.635 * (1.0 - q.powi(4)).max(0.0).sqrt() + 0.02), 0.42 + 0.35 * q.powi(3), z) }).collect::<Vec<_>>(), 0.045, CREAM);
    }
    // Mascarón: un pato de madera con el cuello de su color.
    g.tex(Tex::Wood).tube_tapered(&[Vec3::new(0.0, 0.62, -1.98), Vec3::new(0.0, 0.98, -2.16), Vec3::new(0.0, 1.22, -2.12)], |t| 0.12 - 0.03 * t, c).ball(Vec3::new(0.0, 1.32, -2.16), 0.17, lighten(c, 0.12));
    g.tex(Tex::Plain).ellipsoid(Vec3::new(0.0, 1.29, -2.38), Vec3::new(0.09, 0.035, 0.13), GOLD);
    for s in [-1.0f32, 1.0] {
        g.ball(Vec3::new(s * 0.11, 1.38, -2.27), 0.038, COAL);
    }
    g.append(&flag(c, 1.5), put(0.0, 0.55, half - 0.15, -1.3, 0.8));
    g
}

/// Remo con el puño en el origen y la pala hacia fuera (+X).
fn paddle(c: Color) -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Wood).capsule(Vec3::new(-0.35, 0.18, 0.0), Vec3::new(1.05, -0.5, 0.0), 0.035, 0.035, OAK);
    g.ellipsoid(Vec3::new(1.22, -0.6, 0.0), Vec3::new(0.3, 0.17, 0.045), c);
    g
}

/// Pato que nada hacia +X.
fn duck(c: Color) -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Hair).ellipsoid(Vec3::Y * 0.1, Vec3::new(0.32, 0.17, 0.2), c).cone(Vec3::new(-0.27, 0.12, 0.0), 0.11, 0.16, c);
    g.capsule(Vec3::new(0.2, 0.15, 0.0), Vec3::new(0.25, 0.36, 0.0), 0.1, 0.09, c).ball(Vec3::new(0.27, 0.42, 0.0), 0.12, lighten(c, 0.1));
    g.tex(Tex::Plain).ellipsoid(Vec3::new(0.42, 0.4, 0.0), Vec3::new(0.09, 0.025, 0.06), hex(0xff9a2e));
    for s in [-1.0f32, 1.0] {
        g.ball(Vec3::new(0.33, 0.46, s * 0.085), 0.024, COAL).tex(Tex::Hair).ellipsoid(Vec3::new(-0.05, 0.16, s * 0.17), Vec3::new(0.2, 0.1, 0.05), darken(c, 0.12)).tex(Tex::Plain);
    }
    g
}

fn fish(c: Color) -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Plain).ellipsoid(Vec3::ZERO, Vec3::new(0.32, 0.15, 0.09), c).ellipsoid(Vec3::new(0.05, -0.05, 0.0), Vec3::new(0.24, 0.09, 0.085), lighten(c, 0.5));
    g.prism(&[Vec2::new(-0.26, 0.0), Vec2::new(-0.5, 0.17), Vec2::new(-0.43, 0.0), Vec2::new(-0.5, -0.17)], 0.03, Transform::IDENTITY, darken(c, 0.12));
    for s in [-1.0f32, 1.0] {
        g.ball(Vec3::new(0.2, 0.04, s * 0.075), 0.026, COAL);
    }
    g
}

fn scenery(kit: &mut Kit) -> Vec<Entity> {
    let mut kids = vec![];
    let edge = |z: f32| 5.0 + 0.35 * (z * 0.31).sin() + 0.22 * (z * 0.83).cos();
    let end = -LENGTH - 26.0;
    let set = kit.scenery("sync_rowing", 0, || {
        let mut g = Geo::new();
        // Orillas de arena y hierba, algo onduladas, y la mediana de rocas.
        for s in [-1.0f32, 1.0] {
            g.tex(Tex::Grass).surface(110, 12, false, |u, v| {
                let z = 16.0 + (end - 16.0) * if s > 0.0 { 1.0 - u } else { u };
                let d = v * v * 40.0;
                Vec3::new(s * (edge(z) + d), -0.55 + 1.05 * (d / 1.8).min(1.0) + 0.06 * d + 0.35 * (z * 0.2 + d * 0.4).sin() * (d / 5.0).min(1.0), z)
            }, |p, _| if p.y < 0.2 { hex(0xf0d79c) } else { mix(hex(0x8fce58), hex(0xc4e070), 0.5 + 0.5 * (p.z * 0.3 + p.x).sin()) });
        }
        for k in 0..58usize {
            let z = 4.0 - k as f32 * 1.75;
            g.append(&props::rock(mix(hex(0x9a9484), hex(0xc4bca8), dice(k)), k as f32), put(0.18 * (k as f32 * 1.9).sin(), -0.3, z, k as f32, 0.34 + 0.24 * dice(k + 7)));
            if k % 5 == 2 {
                g.tex(Tex::Plain).cylinder(Vec3::new(0.0, -0.1, z + 0.85), 0.17, 0.5, 0.05, if k % 2 == 0 { TEAM[0] } else { TEAM[1] }).ball(Vec3::new(0.0, 0.46, z + 0.85), 0.14, Color::WHITE);
            }
        }
        let ground = |x: f32| 0.5 + 0.06 * (x.abs() - 5.0);
        for k in 0..64usize {
            let s = if k % 2 == 0 { -1.0f32 } else { 1.0 };
            let z = 8.0 - k as f32 * 1.75;
            let x = s * (8.4 + 8.0 * dice(k));
            let y = ground(x);
            match k % 6 {
                0 => { g.append(&props::pine(hex(0x3f9a5a), k as f32), put(x, y, z, k as f32, 1.9 + 0.8 * dice(k + 3))); }
                // Casitas de colores asomadas al río.
                3 | 4 if k % 12 < 6 => {
                    g.append(&house(3.4, 3.4 + 1.7 * dice(k + 2), [hex(0xffb39a), hex(0xffe08a), hex(0xaee0c8), hex(0xb8ccff), hex(0xffc2dc)][k % 5], k), put(s * 9.6, 0.5, z, -s * 1.05, 1.0));
                }
                // Sauces y arces: del verde al naranja.
                _ => { g.append(&props::tree(mix(hex(0x5cb850), hex(0xf2b04a), dice(k + 9).powi(2)), k as f32), put(x, y, z, k as f32, 1.5 + 0.8 * dice(k + 3))); }
            }
            g.append(&props::bush(mix(hex(0x5fae4a), hex(0xa4d85c), dice(k + 14)), k as f32), put(s * (6.9 + 0.8 * dice(k + 2)), 0.45, z - 0.7, k as f32, 0.75));
            g.append(&props::flowers(PLAYER_COLORS[(k * 3) % 8], k as f32), put(s * (6.2 + 0.3 * dice(k + 6)), 0.32, z + 0.4, 0.0, 1.35));
            if k % 3 == 0 {
                g.append(&props::rock(hex(0xb5ac98), k as f32), put(s * 5.2, -0.25, z + 0.8, k as f32, 0.6 + 0.4 * dice(k)));
            }
            // Juncos con su puro y nenúfares en flor.
            for j in 0..4 {
                let at = Vec3::new(s * (4.9 + 0.3 * dice(k + j)), -0.45, z + 0.3 * j as f32);
                let top = at + Vec3::new(0.05 * j as f32, 0.9 + 0.5 * dice(k * 3 + j), 0.0);
                g.tex(Tex::Leaf).capsule(at, top, 0.03, 0.015, hex(0x6aa84a));
                if j % 2 == 0 {
                    g.tex(Tex::Bark).capsule(top - Vec3::Y * 0.2, top, 0.05, 0.05, hex(0x8a5a36));
                }
            }
            if k % 4 == 1 {
                for j in 0..3usize {
                    let at = Vec3::new(s * (4.35 - 0.3 * j as f32 * dice(k)), -0.09, z - 0.55 * j as f32);
                    g.tex(Tex::Leaf).cylinder(at, 0.26 + 0.08 * dice(k + j), 0.025, 0.01, hex(0x5fae4a));
                    if j == 1 {
                        for q in 0..6 {
                            let a = q as f32 / 6.0 * TAU;
                            g.tex(Tex::Plain).ellipsoid_res(at + Vec3::new(a.cos() * 0.09, 0.09, a.sin() * 0.09), Vec3::new(0.06, 0.09, 0.06), hex(0xffb8d8), 7, 5);
                        }
                        g.ball(at + Vec3::Y * 0.12, 0.05, GOLD);
                    }
                }
            }
        }
        // Embarcaderos con su farola.
        for (k, z) in [-9.0f32, -33.0, -43.0, -66.0].into_iter().enumerate() {
            let s = if k % 2 == 0 { -1.0f32 } else { 1.0 };
            for j in 0..7 {
                g.tex(Tex::Wood).block(Vec3::new(s * (4.6 + 0.42 * j as f32), 0.28, z), Vec3::new(0.18, 0.05, 0.75), mix(OAK, WALNUT, dice(j + k)));
            }
            for (x, q) in [(4.6f32, -0.65f32), (4.6, 0.65), (6.2, -0.65), (6.2, 0.65)] {
                g.tex(Tex::Bark).capsule(Vec3::new(s * x, -0.6, z + q), Vec3::new(s * x, 0.65, z + q), 0.09, 0.08, WALNUT);
            }
            g.append(&lamp_post(), put(s * 7.0, 0.3, z - 0.9, 0.0, 0.85));
            g.append(&crate_box(0.6, Some(PLAYER_COLORS[k * 2])), put(s * 6.6, 0.33, z + 0.1, 0.4, 1.0));
        }
        // Puentes altos, con público asomado y faroles de papel: las canoas y la cámara pasan por debajo.
        for (b, z) in [-22.0f32, -52.0].into_iter().enumerate() {
            let deck = |x: f32| 5.6 + 1.0 * (1.0 - (x / 7.4).powi(2));
            for k in 0..27 {
                let x = -7.4 + k as f32 * 0.57;
                g.tex(Tex::Wood).block(Vec3::new(x, deck(x), z), Vec3::new(0.25, 0.08, 1.1), mix(OAK, WALNUT, dice(k)));
                for s in [-1.0f32, 1.0] {
                    if k % 3 == 0 {
                        g.capsule(Vec3::new(x, deck(x), z + s), Vec3::new(x, deck(x) + 0.8, z + s), 0.06, 0.06, WALNUT);
                    }
                }
                if k % 3 == 1 {
                    g.tex(Tex::Lamp).ellipsoid(Vec3::new(x, deck(x) - 0.62, z + 1.0), Vec3::new(0.19, 0.24, 0.19), [hex(0xff8a5a), hex(0xffd36a), hex(0xff9ac0)][k / 3 % 3]);
                    g.tex(Tex::Cloth).capsule(Vec3::new(x, deck(x), z + 1.0), Vec3::new(x, deck(x) - 0.4, z + 1.0), 0.015, 0.015, COAL);
                }
            }
            for s in [-1.0f32, 1.0] {
                let rail: Vec<Vec3> = (0..=18).map(|k| { let x = -7.4 + k as f32 * 14.8 / 18.0; Vec3::new(x, deck(x) + 0.8, z + s) }).collect();
                g.tex(Tex::Wood).tube(&rail, 0.06, WALNUT);
                g.tex(Tex::Masonry).rounded_box(Vec3::new(s * 7.4, 2.7, z), Vec3::new(0.8, 3.0, 1.35), 0.12, hex(0xe0d2b8)).rounded_box(Vec3::new(s * 7.4, 5.75, z), Vec3::new(1.0, 0.16, 1.55), 0.08, hex(0xcfc0a4));
            }
            g.append(&stand(7.0, 1, 200 + b * 37), xyz(0.0, 5.95, z - 0.1));
        }
        g.append(&finish_arch(11.0, 5.0), xyz(0.0, -0.3, -LENGTH));
        checkers(&mut g, Vec3::new(0.0, 4.9, -LENGTH + 0.3), 12, 2, 0.5);
        for s in [-1.0f32, 1.0] {
            g.append(&stand(6.0, 3, 21), put(s * 9.6, 0.7, -LENGTH - 1.0, -s * 1.2, 1.0));
            g.append(&stand(6.0, 3, 91), put(s * 8.4, 0.7, -3.0, -s * 1.3, 1.0));
            for k in 0..8 {
                // Banderines de orilla a lo largo de todo el recorrido.
                let z = 0.0 - 11.0 * k as f32;
                bunting(&mut g, Vec3::new(s * 6.5, 2.8, z), Vec3::new(s * 6.5, 2.8, z - 11.0), 0.6);
                g.tex(Tex::Wood).capsule(Vec3::new(s * 6.5, 0.2, z), Vec3::new(s * 6.5, 2.9, z), 0.07, 0.06, if k % 2 == 0 { CREAM } else { TEAM[(s > 0.0) as usize] });
            }
        }
        hills(&mut g, Tex::Grass, 0.0, end - 8.0, hex(0xa4cc6a));
        hills(&mut g, Tex::Rock, 6.0, end - 34.0, hex(0xb8b4d0));
        g
    });
    kids.push(set);
    let mut w = Geo::new();
    w.tex(Tex::Water).surface(30, 90, false, |u, v| Vec3::new((u * 2.0 - 1.0) * 6.6, -0.12, 18.0 + (end - 18.0) * v), |_, _| Color::WHITE);
    w.weigh(|p, _| Vec4::new((((edge(p.z) - p.x.abs()) / 5.0).clamp(0.02, 1.0).sqrt() * 0.8).min(0.12 + 0.75 * p.x.abs()), 0.0, 0.0, 1.0));
    let sea = kit.mats.sea.clone();
    kids.push(kit.geo(w, &sea, Transform::IDENTITY));
    // Vida: patos que cruzan, peces que saltan, globos y gaviotas.
    for k in 0..9usize {
        let s = if k % 2 == 0 { 1.0f32 } else { -1.0 };
        let e = kit.toy(duck([hex(0xffd84a), Color::WHITE, hex(0x9a7a5a)][k % 3]), put(s * 3.2 * dice(k), -0.12, -10.0 - 8.7 * k as f32, if s > 0.0 { 0.0 } else { PI }, 0.95));
        kit.commands.entity(e).insert(Cross { velocity: Vec3::X * s * 0.35, limit: 4.9 });
        kids.push(e);
        // El pez va en una noria escondida bajo el agua: asoma, salta y se zambulle.
        let pivot = kit.root(xyz(s * -1.4, -1.15, -6.0 - 9.0 * k as f32));
        kit.commands.entity(pivot).insert(Spin(Vec3::Z * -1.7));
        let f = kit.toy(fish([hex(0xff8a3c), hex(0x5ac8e8), hex(0xff6fa5)][k % 3]), Transform::from_translation(Quat::from_rotation_z(k as f32) * Vec3::Y * 1.75).with_rotation(Quat::from_rotation_z(k as f32)));
        kit.adopt(pivot, &[f]);
        kids.push(pivot);
    }
    for (k, (x, y, z)) in [(-13.0f32, 11.0f32, -58.0f32), (9.0, 14.0, -80.0), (17.0, 10.5, -44.0)].into_iter().enumerate() {
        let e = kit.toy(blimp([hex(0xff7a5a), hex(0x5a9af0), hex(0xffc93a)][k]), xyz(x, y, z).with_scale(Vec3::splat(1.6)));
        kit.commands.entity(e).insert(Cross { velocity: Vec3::X * [0.6, -0.5, -0.7][k], limit: 30.0 });
        kids.push(e);
    }
    for k in 0..6usize {
        let e = kit.toy(gull(), put(-9.0 + 3.5 * k as f32, 5.0 + 2.0 * dice(k), -14.0 - 13.0 * k as f32, 0.0, 0.9));
        kit.commands.entity(e).insert(Cross { velocity: Vec3::X * (1.4 + dice(k)), limit: 13.0 });
        kids.push(e);
    }
    kids.extend(crate::sky::spawn(kit, hex(0xc4eaff), hex(0x2f90f0)));
    kids
}

/// Estela en V, detrás de la popa. Se alarga con la velocidad.
fn wake() -> Geo {
    let mut g = Geo::new();
    // Al coger velocidad la canoa levanta la proa y hunde la popa: la espuma lo compensa.
    let rise = |z: f32| 0.07 + 0.05 * z;
    for s in [-1.0f32, 1.0] {
        g.surface(4, 14, false, move |u, v| Vec3::new(s * (0.45 + 1.0 * v) + (0.16 + 0.34 * v) * (0.5 - u), rise(0.9 + 3.4 * v) + 0.02 * (v * 20.0).sin(), 0.9 + 3.4 * v), |p, _| Color::WHITE.with_alpha(0.95 * (1.0 - (p.z - 0.9) / 3.4).clamp(0.0, 1.0)));
    }
    g.surface(6, 10, false, |u, v| Vec3::new((0.5 - u) * (0.7 + 0.4 * v), rise(1.9 + 1.9 * v), 1.9 + 1.9 * v), |p, _| Color::WHITE.with_alpha(0.7 * (1.0 - (p.z - 1.9) / 1.9).clamp(0.0, 1.0) * (0.6 + 0.4 * (p.x * 9.0 + p.z * 5.0).sin())));
    g
}

/// Altura del avatar para que se siente en la tabla de la canoa.
const SEAT: f32 = -0.2;

fn lane(side: usize) -> f32 {
    (side as f32 * 2.0 - 1.0) * LANE
}

/// Asiento de cada remero dentro de su canoa.
fn seat(teams: &Teams, i: usize) -> Vec3 {
    let n = teams.members(teams.side(i)).len();
    let k = teams.seat(i);
    let rows = n.div_ceil(2) as f32;
    let z = if n < 3 { 0.0 } else { (k / 2) as f32 - (rows - 1.0) / 2.0 } * 1.15 + if n == 2 { [-0.5, 0.55][k] } else { 0.0 };
    let x = match oar(teams, i) {
        None => 0.0,
        Some(s) => (s as f32 * 2.0 - 1.0) * if n == 2 { 0.08 } else { 0.24 },
    };
    // Sentados en su tabla, no de pie sobre ella.
    Vec3::new(x, SEAT, z)
}

fn setup(mut kit: Kit, session: Res<Session>, run: Res<Run>, mut rig: ResMut<CameraRig>) {
    let root = scene_root(&mut kit);
    let n = session.len();
    let teams = run.teams(n);
    let mut kids = scenery(&mut kit);
    let hulls = [0usize, 1].map(|s| kit.toy(canoe(TEAM[s]), xyz(lane(s), 0.0, 0.0)));
    kids.extend(hulls);
    let (mut oars, mut marks) = (vec![], vec![]);
    for i in 0..n {
        let side = teams.side(i);
        let p = seat(&teams, i);
        let e = player(&mut kit, &session, i, put(p.x, p.y, p.z, PI, 0.78), Anim::Sit);
        // El rótulo sigue a una marca suelta: la canoa se mueve, y su asiento solo conoce el sitio dentro de ella.
        let mark = kit.root(xyz(lane(side) + p.x, 0.0, p.z));
        kids.push(mark);
        marks.push(mark);
        let tag = crate::ui::world::tag(&mut kit.commands, crate::ui::world::WorldLabel::over(mark, 1.5 + 0.34 * teams.seat(i) as f32), session.name(i), if n > 5 { 16.0 } else { 20.0 }, TEAM[side], Color::WHITE);
        kit.commands.entity(tag).insert(DespawnOnExit(Screen::Minigame));
        let mine = oar(&teams, i).map_or(vec![0, 1], |s| vec![s]);
        let all: Vec<(usize, Entity)> = mine
            .into_iter()
            .map(|s| {
                let o = kit.toy(paddle(TEAM[side]), oar_pose(p, s, 0.0));
                (s, o)
            })
            .collect();
        kit.adopt(hulls[side], &[e]);
        let list: Vec<Entity> = all.iter().map(|o| o.1).collect();
        kit.adopt(hulls[side], &list);
        oars.push(all);
    }
    kit.adopt(root, &kids);
    let foam = kit.material("estela", Color::WHITE, |c| StandardMaterial { base_color: c, unlit: true, alpha_mode: AlphaMode::Blend, ..default() });
    let wakes = hulls.map(|h| {
        let e = kit.geo(wake(), &foam, Transform::from_scale(HIDDEN));
        kit.commands.entity(e).insert(NotShadowCaster);
        kit.adopt(h, &[e]);
        e
    });
    let (eye, look, fov) = chase(0.0);
    rig.cut_to(eye, look, fov);
    // A flor de agua por delante de las proas, viéndoles la cara, y vuelta hasta la popa.
    opening(&mut kit, &rig, vec![(Vec3::new(1.0, 0.9, -9.5), Vec3::new(-1.0, 0.9, -1.0), 0.62), (Vec3::new(-5.6, 2.0, -3.4), Vec3::new(-0.6, 0.7, 0.0), 0.66), (Vec3::new(-5.0, 4.2, 5.6), Vec3::new(-0.4, 0.6, -1.8), 0.66)], 0.0);
    kit.commands.insert_resource(River { teams, canoes: default(), hulls, wakes, marks, oars, last: vec![[-9.0; 2]; n], beat: [0.4, 0.4], late: vec![0.0; n], done: [None; 2], ended: None });
}

/// Cámara de persecución: baja, para que se note la carrera.
fn chase(z: f32) -> (Vec3, Vec3, f32) {
    (Vec3::new(0.0, 4.5, 8.8 - z), Vec3::new(0.0, 0.45, -4.6 - z), 0.68)
}

/// Remo del lado `s` en el momento `q` de la palada (0 en reposo, de 0 a 1 remando).
fn oar_pose(seat: Vec3, s: usize, q: f32) -> Transform {
    let way = s as f32 * 2.0 - 1.0;
    let swing = (q * TAU).sin();
    let lift = (q * TAU).cos() * 0.16 * (q > 0.0) as i32 as f32;
    Transform::from_translation(seat.with_y(0.0) + Vec3::new(way * 0.32, 0.72 + lift, -0.36))
        .with_rotation(Quat::from_rotation_y(if s == 0 { PI } else { 0.0 } + way * 0.7 * swing) * Quat::from_rotation_z(0.0))
}

fn play(mut kit: Kit, mut table: Table, mut s: ResMut<River>, mut actors: Query<(&Actor, &mut Transform, &mut AvatarAnim)>, mut tf: Query<&mut Transform, Without<Actor>>) {
    let s = &mut *s;
    let (n, t, dt, level) = (table.n(), table.t(), table.dt(), table.level());
    let live = s.ended.is_none();
    let period = by_level(level, [0.66, 0.53, 0.43]);
    // Paladas de las personas: quien rema por un lado usa el botón; quien va solo, los dos.
    let mut strokes: Vec<(usize, usize)> = vec![];
    for i in table.pressed() {
        if let Some(side) = oar(&s.teams, i) {
            strokes.push((i, side));
        }
    }
    for (i, k) in table.picked() {
        if oar(&s.teams, i).is_none() && k < 2 {
            strokes.push((i, k as usize));
        }
    }
    for team in 0..2 {
        // Si en la canoa rema alguna persona, la CPU le sigue el compás.
        let lead = s.teams.members(team).into_iter().filter(|i| !table.bot(*i)).map(|i| s.last[i][0].max(s.last[i][1])).fold(-9.0, f32::max);
        let human = s.teams.members(team).iter().any(|i| !table.bot(*i));
        if !human && t > s.beat[team] {
            s.beat[team] += period * gauss(1.0, 0.05);
            for i in s.teams.members(team) {
                s.late[i] = t + (gauss(0.12, by_level(level, [0.13, 0.085, 0.045]))).max(0.0);
            }
        }
        for i in s.teams.members(team).into_iter().filter(|i| table.bot(*i)) {
            let sides = oar(&s.teams, i).map_or(vec![0, 1], |k| vec![k]);
            let mine = s.last[i][0].max(s.last[i][1]);
            let go = if human { lead > mine && t > lead + 0.07 + 0.1 * dice(i + (lead * 10.0) as i32 as usize % 97) } else { s.late[i] > 0.0 && t > s.late[i] };
            if go {
                s.late[i] = 0.0;
                strokes.extend(sides.into_iter().map(|k| (i, k)));
            }
        }
    }
    for (i, side) in strokes {
        let team = s.teams.side(i);
        if !live || t < s.last[i][side] + RETURN || s.done[team].is_some() {
            continue;
        }
        s.last[i][side] = t;
        let part = share(&s.teams, i);
        let good = s.canoes[team].stroke(side, part);
        let c = &s.canoes[team];
        let at = Vec3::new(lane(team) + c.x + (side as f32 * 2.0 - 1.0) * 1.1, 0.0, -c.z);
        burst(&mut kit, at, if good { hex(0xd8f6ff) } else { hex(0x9fdcf2) }, if good { 7 } else { 4 }, 0.08, 1.8);
        if good {
            sfx(&mut kit.commands, Sfx::Whoosh);
        }
    }
    for team in 0..2 {
        if s.canoes[team].step(dt) && s.canoes[team].speed > 0.5 {
            let c = &s.canoes[team];
            let at = Vec3::new(lane(team) + c.x * 1.4, 0.2, -c.z - 1.0);
            burst(&mut kit, at, hex(0xeaf9ff), 10, 0.12, 2.6);
            sfx(&mut kit.commands, Sfx::Bonk);
            s.teams.members(team).into_iter().for_each(|i| jolt(&mut kit, i));
        }
        if s.done[team].is_none() && s.canoes[team].z >= LENGTH {
            s.done[team] = Some(t);
            hooray(&mut kit, Vec3::new(lane(team), 2.4, -LENGTH + 0.5));
        }
    }
    if live && (s.done.iter().any(Option::is_some) || t > LIMIT) {
        s.ended = Some(t);
        sfx(&mut kit.commands, Sfx::Fanfare);
    }
    for team in 0..2 {
        let c = &s.canoes[team];
        if let Ok(mut p) = tf.get_mut(s.hulls[team]) {
            p.translation = Vec3::new(lane(team) + c.x, -0.14 + 0.03 * (t * 2.2 + team as f32).sin(), -c.z);
            p.rotation = Quat::from_rotation_y(-c.turn) * Quat::from_rotation_z(0.03 * (t * 1.7 + team as f32).sin()) * Quat::from_rotation_x(0.012 * c.speed.min(4.0));
        }
        if let Ok(mut p) = tf.get_mut(s.wakes[team]) {
            let k = (c.speed / 4.0).clamp(0.0, 1.3);
            p.scale = Vec3::new(0.7 + 0.3 * k + 0.04 * (t * 9.0).sin(), 1.0, k.max(1e-3));
        }
    }
    for i in 0..n {
        let p = seat(&s.teams, i);
        for (side, e) in &s.oars[i] {
            let q = ((t - s.last[i][*side]) / 0.4).clamp(0.0, 1.0);
            if let Ok(mut o) = tf.get_mut(*e) {
                *o = oar_pose(p, *side, if q >= 1.0 { 0.0 } else { q });
            }
        }
    }
    let z = [s.canoes[0].z, s.canoes[1].z];
    let (first, second) = (z[0].max(z[1]), z[0].min(z[1]));
    let winner = match (s.done, s.ended) {
        ([Some(_), None], _) => Some(0),
        ([None, Some(_)], _) => Some(1),
        // Al sprint o por tiempo, el que va por delante.
        _ => (z[0] != z[1]).then_some((z[1] > z[0]) as usize),
    };
    for (a, mut p, mut anim) in &mut actors {
        let team = s.teams.side(a.0);
        let home = seat(&s.teams, a.0);
        if let Ok([hull, mut mark]) = tf.get_many_mut([s.hulls[team], s.marks[a.0]]) {
            mark.translation = hull.transform_point(home.with_y(0.0));
        }
        if s.ended.is_some() {
            // De pie en la canoa, los que ganan.
            let won = winner.is_none_or(|w| w == team);
            p.translation = if won { home.with_y(0.08) } else { home };
            p.rotation = Quat::from_rotation_y(PI);
            anim.play(if won { Anim::Cheer } else { Anim::Sit });
            continue;
        }
        // Se echan adelante al clavar la pala y tiran con todo el cuerpo.
        let q = ((t - s.last[a.0][0].max(s.last[a.0][1])) / 0.4).clamp(0.0, 1.0);
        p.translation = home;
        p.rotation = Quat::from_rotation_y(PI) * Quat::from_rotation_x(0.2 * (q * TAU).sin());
        anim.play(Anim::Sit);
    }
    // La cámara va con la cabeza, sin perder de vista a la otra.
    let focus = (first * 0.65 + second * 0.35).max(first - 5.5);
    table.rig.speed = 4.0;
    let (eye, look, fov) = chase(focus);
    if let (Some(_), Some(w)) = (s.ended, winner) {
        // La llegada, con la canoa ganadora de frente.
        let at = Vec3::new(lane(w) + s.canoes[w].x, 0.75, -s.canoes[w].z);
        table.rig.speed = 1.5;
        table.rig.aim(at + Vec3::new(-lane(w).signum() * 3.2, 1.5, -4.6), at, 0.62);
    } else {
        table.rig.aim(eye, look, fov);
    }
    table.clock(match (s.ended, winner) {
        (Some(_), Some(w)) => format!("¡Gana el equipo {}!", TEAM_NAME[w].to_lowercase()),
        (Some(_), None) => "¡Empate!".into(),
        _ => format!("Rojo {} m · Azul {} m", (LENGTH - z[0]).max(0.0).ceil(), (LENGTH - z[1]).max(0.0).ceil()),
    });
    for i in 0..n {
        let team = s.teams.side(i);
        table.score(i, format!("{} m", s.canoes[team].z.min(LENGTH) as u32));
        let turn = s.canoes[team].turn;
        match oar(&s.teams, i) {
            None => table.pad(i, "Los dos lados a la vez: ¡recto!", live, Pad::Sides),
            Some(k) => {
                let hint = if turn > 0.25 { "¡Os vais a la derecha!" } else if turn < -0.25 { "¡Os vais a la izquierda!" } else { "¡Los dos lados a la vez!" };
                table.pad(i, hint, live, Pad::Mash { label: if k == 0 { "REMO IZQUIERDO".into() } else { "REMO DERECHO".into() } });
            }
        }
    }
    if let Some(e) = s.ended.filter(|e| t > e + 2.6) {
        for i in 0..n {
            if let Some(d) = s.done[s.teams.side(i)] {
                table.record(i, d);
            }
        }
        let _ = e;
        let detail = [0usize, 1].map(|k| s.done[k].map_or(format!("{} de {} m", z[k] as u32, LENGTH as u32), |d| format!("{} s", decimal(d, 1))));
        table.run.finish(s.teams.outcomes(winner, detail));
    }
}

pub fn miniature(kit: &mut Kit, kids: &mut Vec<Entity>) -> (Vec3, Vec3, f32, Color) {
    kids.extend(scenery(kit));
    for team in 0..2usize {
        let hull = kit.toy(canoe(TEAM[team]), put([-1.6, 1.85][team], -0.1, [0.9, -0.4][team], [2.75, 3.5][team], 1.15));
        kids.push(hull);
        for k in 0..2usize {
            let at = Vec3::new([-0.1, 0.1][k], SEAT, [-0.6, 0.5][k]);
            let a = kit.avatar_playing(&dressed(k + team * 2, [0, 5, 1, 6][k + team * 2]), Transform::from_translation(at).with_rotation(Quat::from_rotation_y(PI) * Quat::from_rotation_x(0.16)).with_scale(Vec3::splat(0.86)), Anim::Sit, (k + team) as f32);
            let o = kit.toy(paddle(TEAM[team]), oar_pose(at, k, 0.2));
            kit.adopt(hull, &[a, o]);
        }
    }
    (Vec3::new(0.3, 2.3, 7.6), Vec3::new(0.0, 0.85, -0.6), 0.6, hex(0xffe2b4))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rowing_together_goes_straight_and_faster() {
        let race = |gap: f32| {
            let mut c = Canoe::default();
            let (mut t, mut next) = (0.0, [0.0, gap]);
            let mut worst = 0.0f32;
            while t < 8.0 {
                for side in 0..2 {
                    if t >= next[side] {
                        c.stroke(side, 1.0);
                        next[side] += 0.8;
                    }
                }
                c.step(0.02);
                worst = worst.max(c.turn.abs());
                t += 0.02;
            }
            (c.z, worst)
        };
        let (together, straight) = race(0.05);
        let (apart, crooked) = race(0.4);
        assert!(together > 1.5 * apart, "{together} {apart}");
        assert!(straight < 0.05 && crooked > 0.1);
        // Remando por un solo lado se acaba en la orilla.
        let mut c = Canoe::default();
        let mut bumps = 0;
        for k in 0..600 {
            if k % 25 == 0 {
                c.stroke(0, 1.0);
            }
            bumps += c.step(0.02) as u32;
        }
        assert!(bumps > 0 && c.x > 0.0);
    }

    #[test]
    fn every_canoe_has_both_oars_and_the_same_strength() {
        for n in 2..=8 {
            for seed in 0..10 {
                let teams = Teams::new(n, seed);
                for team in 0..2 {
                    for side in 0..2 {
                        let total: f32 = teams.members(team).into_iter().filter(|i| oar(&teams, *i).is_none_or(|s| s == side)).map(|i| share(&teams, i)).sum();
                        assert!((total - 1.0).abs() < 1e-5, "{n}: {total}");
                    }
                }
            }
        }
    }
}
