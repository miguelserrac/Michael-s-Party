//! Lluvia de trampas: sandías y bombas desde un dirigible sobre una balsa abarrotada.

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
const HALF: Vec2 = Vec2::new(5.4, 3.3);
/// Segundos de aviso y radio de la onda.
const WARN: f32 = 0.7;
const BLAST: f32 = 2.0;
const RUN: f32 = 4.3;
const SEA: f32 = -0.75;
/// La barquilla del dirigible: a popa y baja, para que se vea siempre a quien dispara.
const SEAT: Vec3 = Vec3::new(0.0, 2.6, -6.0);
/// Del centro de la barquilla al balcón donde se asoma quien dispara, fuera de la sombra del globo.
const DECK: Vec3 = Vec3::new(0.0, -0.18, 1.5);

#[derive(Clone, Debug)]
struct Trap {
    at: Vec2,
    left: f32,
}

/// La balsa, sin escena.
#[derive(Clone, Debug)]
struct Raft {
    all: Vec<Mover>,
    solo: usize,
    lost: Vec<Option<f32>>,
    traps: Vec<Trap>,
    /// Lo que falta para poder lanzar otra vez.
    load: f32,
}

#[derive(Default, Debug)]
struct Events {
    /// Dónde ha estallado algo, y qué trampa era.
    blasts: Vec<(usize, Vec2)>,
    hit: Vec<usize>,
    fell: Vec<usize>,
}

/// Con más gente a bordo, el dirigible recarga antes.
fn reload(h: usize) -> f32 {
    0.62 - 0.06 * h as f32
}

impl Raft {
    fn new(n: usize, solo: usize) -> Self {
        let spots = ring(n - 1, 1.6);
        let mut k = 0;
        let all = (0..n)
            .map(|i| {
                if i == solo {
                    return Mover { out: true, ..Mover::new(Vec2::splat(99.0)) };
                }
                k += 1;
                Mover::new(if n == 2 { Vec2::ZERO } else { spots[k - 1] })
            })
            .collect();
        Self { all, solo, lost: vec![None; n], traps: vec![], load: 0.6 }
    }

    fn alive(&self) -> Vec<usize> {
        (0..self.all.len()).filter(|i| *i != self.solo && !self.all[*i].out).collect()
    }

    fn drop(&mut self, at: Vec2) -> bool {
        if self.load > 0.0 {
            return false;
        }
        self.load = reload(self.all.len() - 1);
        self.traps.push(Trap { at: at.clamp(-HALF, HALF), left: WARN });
        true
    }

    fn step(&mut self, sticks: &[Vec2], t: f32, dt: f32) -> Events {
        self.load -= dt;
        let mut ev = Events::default();
        for i in self.alive() {
            let m = &mut self.all[i];
            m.drive(sticks[i], RUN, 9.0, dt);
            // Corriendo nadie se cae: solo si le empujan.
            if m.stun <= 0.0 && m.vel.length() < RUN * 1.15 {
                m.at = m.at.clamp(0.25 - HALF, HALF - 0.25);
            }
        }
        jostle(&mut self.all, 0.3);
        self.traps.iter_mut().for_each(|k| k.left -= dt);
        for k in (0..self.traps.len()).rev().filter(|k| self.traps[*k].left <= 0.0).collect::<Vec<_>>() {
            let at = self.traps.remove(k).at;
            ev.blasts.push((k, at));
            for i in self.alive() {
                let d = self.all[i].at - at;
                let far = d.length();
                if far < BLAST {
                    let m = &mut self.all[i];
                    m.vel = d.normalize_or(Vec2::from_angle(t * 7.0)) * (12.6 - 3.0 * far);
                    m.stun = 0.5;
                    ev.hit.push(i);
                }
            }
        }
        for i in self.alive() {
            if self.all[i].at.abs().cmpgt(HALF + 0.12).any() {
                self.all[i].out = true;
                self.lost[i] = Some(t);
                ev.fell.push(i);
            }
        }
        ev
    }

    /// La CPU del dirigible: a quien esté más cerca del borde, por dentro y adelantándose.
    fn target(&self, level: Difficulty, dice: Vec2) -> Option<Vec2> {
        let edge = |i: &usize| (HALF - self.all[*i].at.abs()).min_element() + self.all[*i].stun;
        let i = self.alive().into_iter().min_by(|a, b| edge(a).total_cmp(&edge(b)))?;
        let m = &self.all[i];
        let ahead = m.at + m.vel * WARN * by_level(level, [0.2, 0.6, 0.95]);
        Some(ahead - m.at.normalize_or(Vec2::Y) * 0.7 + (dice * 2.0 - 1.0) * by_level(level, [1.7, 1.0, 0.45]))
    }

    /// La CPU de a bordo: lejos de los círculos y hacia el centro.
    fn dodge(&self, i: usize, t: f32, level: Difficulty) -> Vec2 {
        let me = self.all[i].at;
        let mut go = -me * by_level(level, [0.2, 0.35, 0.5]) + Vec2::from_angle(t * 1.3 + i as f32 * 2.2) * 0.45;
        for k in &self.traps {
            let d = me - k.at;
            // Los novatos tardan en darse cuenta.
            if WARN - k.left > by_level(level, [0.34, 0.2, 0.1]) && d.length() < BLAST + 0.5 {
                let inward = (-me).normalize_or_zero() * 0.6;
                go += (d.normalize_or(Vec2::X) + inward) * 3.0;
            }
        }
        go
    }
}

#[derive(Resource)]
struct Sea {
    raft: Raft,
    /// Lo que cae y el círculo de aviso de cada trampa, en el mismo orden que `raft.traps`.
    falling: Vec<[Entity; 2]>,
    root: Entity,
    ship: Entity,
    seat: Vec3,
    wait: f32,
    count: usize,
    ended: Option<(f32, bool)>,
}

pub fn plugin(app: &mut App) {
    install(app, MinigameId::TrapRain, setup, play);
}

fn melon() -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Plain).surface(28, 16, true, |u, v| {
        let (a, b) = (-u * std::f32::consts::TAU, (v - 0.5) * std::f32::consts::PI);
        Vec3::new(b.cos() * a.cos() * 0.55, b.sin() * 0.62, b.cos() * a.sin() * 0.55)
    }, |p, _| if (p.z.atan2(p.x) * 4.0 + (p.y * 9.0).sin() * 0.5).sin() > 0.15 { hex(0x2f9a4a) } else { hex(0x9ad95f) });
    g.tex(Tex::Bark).capsule(Vec3::Y * 0.58, Vec3::new(0.08, 0.8, 0.0), 0.05, 0.03, hex(0x7a5a34));
    g
}

/// Barquito pirata para el horizonte.
fn pirate(c: Color) -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Wood).surface(18, 8, false, |u, v| {
        let x = (u - 0.5) * 6.0;
        let w = 1.05 * (1.0 - (2.0 * u - 1.0).abs().powi(3));
        let a = (v - 0.5) * std::f32::consts::PI;
        Vec3::new(-x, 0.45 * (2.0 * u - 1.0).powi(2) + 0.9 - a.cos() * 1.0, a.sin() * w)
    }, |p, _| if p.y > 0.62 { hex(0xf0c060) } else { hex(0x8a5230) });
    g.block(Vec3::new(0.0, 0.85, 0.0), Vec3::new(2.4, 0.05, 0.75), OAK);
    g.rounded_box(Vec3::new(-2.0, 1.4, 0.0), Vec3::new(0.7, 0.5, 0.8), 0.08, hex(0x9a6038));
    for (x, h) in [(-0.9f32, 4.2f32), (1.2, 3.8)] {
        g.tex(Tex::Wood).capsule(Vec3::new(x, 0.8, 0.0), Vec3::new(x, h + 0.7, 0.0), 0.09, 0.06, WALNUT);
        g.tex(Tex::Cloth).surface(8, 8, false, |u, v| Vec3::new(x + 0.4 * (v * 3.1).sin() + 0.1, 1.5 + v * (h - 1.6), (0.5 - u) * 2.3), |_, _| c);
        g.surface(8, 8, false, |u, v| Vec3::new(x + 0.4 * (v * 3.1).sin() + 0.08, 1.5 + v * (h - 1.6), (u - 0.5) * 2.3), |_, _| darken(c, 0.12));
        g.append(&flag(COAL, 1.0), xyz(x, h + 0.5, 0.0));
    }
    g
}

/// Tiburón de los que solo miran: morro, ojos y aleta.
fn shark() -> Geo {
    let mut g = Geo::new();
    let c = hex(0x6f93b8);
    g.tex(Tex::Skin).ellipsoid(Vec3::new(0.0, -0.05, 0.0), Vec3::new(1.15, 0.36, 0.42), c).ellipsoid(Vec3::new(0.35, -0.16, 0.0), Vec3::new(0.85, 0.28, 0.4), hex(0xe8f0f6));
    g.prism(&[Vec2::new(-0.45, 0.15), Vec2::new(0.35, 0.2), Vec2::new(-0.35, 0.95)], 0.1, Transform::IDENTITY, darken(c, 0.12));
    g.prism(&[Vec2::new(-0.95, 0.0), Vec2::new(-1.75, 0.62), Vec2::new(-1.45, 0.02), Vec2::new(-1.6, -0.35)], 0.08, Transform::IDENTITY, darken(c, 0.12));
    for s in [-1.0f32, 1.0] {
        g.tex(Tex::Plain).ball(Vec3::new(0.72, 0.13, s * 0.3), 0.1, Color::WHITE).ball(Vec3::new(0.78, 0.14, s * 0.37), 0.05, COAL).tex(Tex::Skin);
    }
    g
}

/// Dirigible con balcón de artillero.
fn gunship(c: Color) -> Geo {
    let mut g = blimp(c);
    g.tex(Tex::Wood).rounded_box(Vec3::new(0.0, -0.2, 1.05), Vec3::new(0.62, 0.06, 0.72), 0.04, OAK);
    g.tex(Tex::Stripes).rounded_box(Vec3::new(0.0, 0.0, 1.74), Vec3::new(0.62, 0.14, 0.04), 0.03, hex(0xffd23f));
    for s in [-1.0f32, 1.0] {
        g.tex(Tex::Metal).capsule(Vec3::new(s * 0.58, -0.2, 1.72), Vec3::new(s * 0.58, 0.3, 1.72), 0.03, 0.03, GOLD).capsule(Vec3::new(s * 0.58, 0.3, 1.72), Vec3::new(s * 0.58, 0.3, 0.4), 0.022, 0.022, GOLD);
        g.append(&props::bomb(), put(s * 0.46, -0.12, 1.45, 0.0, 0.3));
    }
    g
}

fn scenery(kit: &mut Kit) -> Vec<Entity> {
    let set = kit.scenery("trap_rain", 0, || {
        let mut g = Geo::new();
        // Balsa de troncos atados.
        let logs = 13;
        let w = HALF.y * 2.0 / logs as f32;
        for k in 0..logs {
            let z = -HALF.y + (k as f32 + 0.5) * w;
            let over = 0.25 + 0.35 * dice(k);
            g.tex(Tex::Bark).capsule(Vec3::new(-HALF.x - over, -0.27, z), Vec3::new(HALF.x + 0.6 - over, -0.27, z), w * 0.54, w * 0.54, mix(hex(0xa8713f), hex(0xc99258), dice(k + 5)));
        }
        for x in [-3.9f32, 0.0, 3.9] {
            g.tex(Tex::Cloth).block(Vec3::new(x, -0.02, 0.0), Vec3::new(0.16, 0.05, HALF.y + 0.1), hex(0xefdcae));
        }
        // Bordillo rojo y blanco: ahí se acaba lo seco.
        for k in 0..22 {
            let x = -HALF.x + (k as f32 + 0.5) * HALF.x * 2.0 / 22.0;
            for z in [-HALF.y, HALF.y] {
                g.tex(Tex::Wood).block(Vec3::new(x, 0.02, z), Vec3::new(HALF.x / 22.0, 0.035, 0.09), if k % 2 == 0 { hex(0xf0535a) } else { Color::WHITE });
            }
        }
        for (x, z) in [(-HALF.x, -HALF.y), (HALF.x, -HALF.y), (-HALF.x, HALF.y), (HALF.x, HALF.y)] {
            g.append(&props::barrel(GOLD), put(x * 1.09, -0.35, z * 1.06, x, 0.75));
        }
        g.append(&flag(hex(0xff6a5a), 2.6), put(-HALF.x - 0.3, 0.0, -HALF.y + 0.5, 0.0, 1.0));
        // Mástil con farolillos a popa, cabos enrollados y la carga amarrada.
        for s in [-1.0f32, 1.0] {
            g.tex(Tex::Wood).capsule(Vec3::new(s * HALF.x, -0.2, -HALF.y - 0.25), Vec3::new(s * HALF.x, 2.0, -HALF.y - 0.25), 0.08, 0.06, WALNUT);
            g.tex(Tex::Cloth);
            for k in 0..3 {
                g.torus(Vec3::new(s * (HALF.x + 0.35), 0.05 + 0.09 * k as f32, 0.6), 0.27, 0.06, hex(0xe2b878));
            }
        }
        bunting(&mut g, Vec3::new(-HALF.x, 1.95, -HALF.y - 0.25), Vec3::new(HALF.x, 1.95, -HALF.y - 0.25), 0.55);
        // Arrecife y arena clara bajo el agua, para que el mar no sea una lámina.
        for k in 0..22usize {
            let a = k as f32 * 2.4;
            let d = 7.0 + 9.0 * dice(k);
            let at = Vec3::new(a.cos() * d * 1.25, SEA - 0.32, a.sin() * d - 2.0);
            if k % 3 == 0 {
                g.append(&props::rock(hex(0xc2b096), k as f32), Transform::from_translation(at).with_scale(Vec3::splat(0.55 + 0.5 * dice(k + 3))));
            }
            for j in 0..3 {
                let b = j as f32 * 2.1 + a;
                g.tex(Tex::Leaf).ellipsoid_res(at + Vec3::new(b.cos() * 0.6, 0.3, b.sin() * 0.5), Vec3::new(0.34, 0.05, 0.3), mix(hex(0x5fbf6a), hex(0x8fdc7a), dice(j + k)), 14, 5);
            }
            if k % 4 == 1 {
                g.tex(Tex::Plain).ball(at + Vec3::new(0.3, 0.42, 0.1), 0.13, hex(0xff9ac0));
            }
        }
        g
    });
    let mut kids = vec![set, water(kit, SEA, Vec2::new(150.0, 130.0), 1.5)];
    // Tres tiburones dan vueltas a la balsa, por si cae la merienda.
    let fin = kit.cached("tiburón", shark);
    for (k, (r, a)) in [(8.3f32, 0.4f32), (9.4, 2.6), (8.8, 4.5)].into_iter().enumerate() {
        let hub = kit.root(xyz(0.0, SEA, -0.6).with_rotation(Quat::from_rotation_y(a)));
        let dir = if k == 1 { -1.0f32 } else { 1.0 };
        kit.commands.entity(hub).insert(Spin(Vec3::Y * 0.2 * dir));
        let m = kit.mats.toy.clone();
        let s = kit.commands.spawn((Mesh3d(fin.clone()), MeshMaterial3d(m), put(0.0, 0.0, r, if dir > 0.0 { 0.0 } else { std::f32::consts::PI }, 0.95))).id();
        kit.adopt(hub, &[s]);
        kids.push(hub);
    }
    for (k, (x, z, yaw)) in [(-13.0f32, -15.0f32, 0.3f32), (14.5, -19.0, -0.4), (3.0, -32.0, 0.1)].into_iter().enumerate() {
        let e = kit.toy(pirate([CREAM, hex(0xf0535a), hex(0x5a4a8a)][k]), Transform::IDENTITY);
        let base = put(x, SEA, z, yaw, 1.6);
        kit.commands.entity(e).insert((base, Sway { base: base.rotation, axis: Vec3::X, amp: 0.05, speed: 0.8, phase: k as f32 }));
        kids.push(e);
    }
    let mut isle = Geo::new();
    isle.tex(Tex::Sand).ellipsoid(Vec3::ZERO, Vec3::new(5.0, 1.0, 3.4), hex(0xf5dc9c));
    for k in 0..4usize {
        isle.append(&props::palm(dice(k) - 0.4), put(-2.2 + 1.5 * k as f32, 0.7, -0.4 + 0.8 * dice(k + 2), k as f32, 1.5));
    }
    isle.append(&props::rock(hex(0xb9a890), 2.0), put(3.2, 0.5, 1.4, 0.0, 1.3));
    kids.push(kit.toy(isle.clone(), put(17.5, SEA, -8.5, 0.4, 1.1)));
    kids.push(kit.toy(isle, put(-23.0, SEA, -22.0, -0.8, 1.5)));
    // Barriles y patitos flotando.
    for k in 0..8usize {
        let s = if k % 2 == 0 { -1.0f32 } else { 1.0 };
        let at = Vec3::new(s * (10.4 + 4.0 * dice(k)), SEA - 0.2, 2.0 - 12.0 * dice(k + 3));
        let mut b = Geo::new();
        if k % 3 == 0 {
            b.tex(Tex::Plain).ellipsoid(Vec3::Y * 0.35, Vec3::new(0.5, 0.36, 0.38), hex(0xffd23f)).ball(Vec3::new(0.38, 0.85, 0.0), 0.27, hex(0xffd23f)).cone(Vec3::new(0.62, 0.8, 0.0), 0.1, 0.12, hex(0xff8a2e));
        } else {
            b.append(&props::barrel(PLAYER_COLORS[k % 8]), xyz(0.0, 0.0, 0.0).with_rotation(Quat::from_rotation_z(0.5)));
        }
        let e = kit.toy(b, Transform::from_translation(at));
        kit.commands.entity(e).insert(Bob { base: at, amp: 0.14, speed: 1.1, phase: k as f32 });
        kids.push(e);
    }
    for k in 0..5usize {
        let e = kit.toy(gull(), xyz(-14.0 + 6.0 * k as f32, 7.5 + 2.0 * dice(k), -9.0 - 3.0 * dice(k + 4)));
        kit.commands.entity(e).insert(Cross { velocity: Vec3::X * (1.4 + dice(k)), limit: 20.0 });
        kids.push(e);
    }
    kids.extend(crate::sky::spawn(kit, hex(0xd8f3ff), hex(0x2f9cf0)));
    kids
}

fn setup(mut kit: Kit, session: Res<Session>, run: Res<Run>, mut rig: ResMut<CameraRig>) {
    let root = scene_root(&mut kit);
    let raft = Raft::new(session.len(), run.solo());
    let mut kids = scenery(&mut kit);
    let seat = SEAT;
    let ship = kit.toy(gunship(PLAYER_COLORS[raft.solo]), Transform::from_translation(seat).with_scale(Vec3::splat(1.25)));
    kids.push(ship);
    for (i, m) in raft.all.iter().enumerate() {
        let at = if i == raft.solo { Transform::from_translation(seat + DECK).with_scale(Vec3::splat(0.8)) } else { put(m.at.x, 0.0, m.at.y, 0.0, 0.8) };
        let e = player(&mut kit, &session, i, at, Anim::Idle);
        name_over(&mut kit, e, i, &session, 2.2);
        kids.push(e);
    }
    kit.adopt(root, &kids);
    rig.cut_to(Vec3::new(0.0, 8.8, 13.2), Vec3::new(0.0, 1.45, -0.8), 0.66);
    // A ras de agua, el dirigible que se acerca; y de ahí, a vista de gaviota.
    opening(&mut kit, &rig, vec![(Vec3::new(-6.4, 0.5, 4.6), Vec3::new(0.2, 2.8, -6.0), 0.74), (Vec3::new(4.8, 3.6, 8.6), Vec3::new(0.0, 1.9, -3.4), 0.7)], 0.0);
    kit.commands.insert_resource(AimPlane { center: Vec3::ZERO, half: HALF });
    kit.commands.insert_resource(Sea { raft, falling: vec![], root, ship, seat, wait: 0.8, count: 0, ended: None });
}

fn play(mut kit: Kit, mut table: Table, plane: Res<AimPlane>, mut s: ResMut<Sea>, mut actors: Query<(&Actor, &mut Transform, &mut AvatarAnim)>, mut tf: Query<&mut Transform, Without<Actor>>) {
    let s = &mut *s;
    let (n, t, dt, level, solo) = (table.n(), table.t(), table.dt(), table.level(), s.raft.solo);
    let live = s.ended.is_none();
    let mut aim = plane.ground(table.aim(solo));
    if live {
        let fire = if table.bot(solo) {
            s.wait -= dt;
            let go = s.wait <= 0.0;
            if go {
                s.wait = reload(n - 1) + by_level(level, [0.55, 0.3, 0.12]) * rand::random::<f32>() + 0.02;
                aim = s.raft.target(level, Vec2::new(rand::random(), rand::random())).unwrap_or_default();
            }
            go
        } else {
            table.pressed().contains(&solo)
        };
        if fire && s.raft.drop(aim) {
            let at = s.raft.traps.last().map_or(aim, |k| k.at);
            s.count += 1;
            let g = if s.count.is_multiple_of(3) { let mut b = Geo::new(); b.append(&props::bomb(), Transform::from_scale(Vec3::splat(1.2))); b } else { melon() };
            let e = kit.toy(g, Transform::from_translation(s.seat));
            let r = target_ring(&mut kit, hex(0xff2f3a));
            kit.adopt(s.root, &[e, r]);
            s.falling.push([e, r]);
            s.seat.x = at.x * 0.8;
            sfx(&mut kit.commands, Sfx::Whoosh);
        }
        let sticks: Vec<Vec2> = (0..n).map(|i| if i == solo { Vec2::ZERO } else if table.bot(i) { s.raft.dodge(i, t, level) } else { table.stick(i) }).collect();
        let ev = s.raft.step(&sticks, t, dt);
        for (k, at) in ev.blasts {
            for e in s.falling.remove(k) {
                kit.commands.entity(e).despawn();
            }
            let p = Vec3::new(at.x, 0.3, at.y);
            burst(&mut kit, p, hex(0xff5a6a), 16, 0.2, 5.0);
            burst(&mut kit, p, hex(0x5fc95a), 9, 0.16, 4.2);
            smoke(&mut kit, p, Color::WHITE, 0.6);
            sfx(&mut kit.commands, Sfx::Burst);
            table.rig.shake = 0.12;
        }
        ev.hit.iter().for_each(|i| jolt(&mut kit, *i));
        for i in ev.fell {
            let p = Vec3::new(s.raft.all[i].at.x, 1.4, s.raft.all[i].at.y);
            pop_text(&mut kit, p, "¡Al agua!", 38.0, accent(i), 1.2);
        }
    }
    for (k, [e, r]) in s.falling.iter().enumerate() {
        let Some(trap) = s.raft.traps.get(k) else { continue };
        let q = (1.0 - trap.left / WARN).clamp(0.0, 1.0);
        if let Ok(mut p) = tf.get_mut(*e) {
            let from = s.seat - Vec3::Y * 0.4;
            p.translation = from.lerp(Vec3::new(trap.at.x, 0.4, trap.at.y), q * q.sqrt());
            p.rotation = Quat::from_rotation_x(t * 7.0) * Quat::from_rotation_z(t * 4.0);
        }
        if let Ok(mut p) = tf.get_mut(*r) {
            *p = xyz(trap.at.x, 0.06, trap.at.y).with_scale(Vec3::splat(BLAST * (0.35 + 0.65 * q)));
        }
    }
    if let Ok(mut p) = tf.get_mut(s.ship) {
        let goal = Vec3::new(if table.bot(solo) { s.seat.x } else { aim.x * 0.8 }, SEAT.y + 0.15 * (t * 1.4).sin(), SEAT.z);
        p.translation = p.translation.lerp(goal, 1.0 - (-3.5 * dt).exp());
        p.rotation = Quat::from_rotation_z(((p.translation.x - goal.x) * 0.06).clamp(-0.25, 0.25));
        s.seat = p.translation;
    }
    let left = s.raft.alive().len();
    if live && (left == 0 || t >= SECONDS) {
        s.ended = Some((t, left == 0));
        for [e, r] in s.falling.drain(..) {
            kit.commands.entity(e).despawn();
            kit.commands.entity(r).despawn();
        }
        s.raft.traps.clear();
        hooray(&mut kit, if left == 0 { s.seat + Vec3::Y * 1.5 } else { Vec3::Y * 2.0 });
        let star = if left == 0 { s.seat + DECK + Vec3::Y * 0.8 } else { let m = &s.raft.all[s.raft.alive()[0]]; Vec3::new(m.at.x * 0.6, 0.9, m.at.y * 0.6) };
        close_up(&mut table.rig, star, 8.5);
    }
    let ended = s.ended;
    for (a, mut p, mut anim) in &mut actors {
        let i = a.0;
        if i == solo {
            p.translation = s.seat + DECK;
            anim.play(match ended {
                Some((_, true)) => Anim::Party,
                Some(_) => Anim::Sad,
                None => if s.raft.load > 0.2 { Anim::Slam } else { Anim::Aim },
            });
            continue;
        }
        let m = &mut s.raft.all[i];
        if let Some(l) = s.raft.lost[i] {
            let k = t - l;
            if m.vel != Vec2::ZERO {
                let step = m.vel.normalize_or(Vec2::X) * 3.2 * dt;
                m.at += step;
            }
            let y = 3.6 * k - 9.5 * k * k;
            if y > SEA && m.vel != Vec2::ZERO {
                p.translation = Vec3::new(m.at.x, y, m.at.y);
                anim.play(Anim::Tumble);
            } else {
                if m.vel != Vec2::ZERO {
                    m.vel = Vec2::ZERO;
                    splash(&mut kit, Vec3::new(m.at.x, SEA + 0.1, m.at.y));
                }
                p.translation = Vec3::new(m.at.x, SEA - 0.8 + 0.06 * (t * 2.0).sin(), m.at.y);
                p.rotation = Quat::IDENTITY;
                anim.play(Anim::Wave);
            }
            continue;
        }
        m.pose(&mut p, &mut anim, 0.0);
        if ended.is_some() {
            anim.play(Anim::Party);
        }
    }
    table.clock(format!("{}", (SECONDS - ended.map_or(t, |e| e.0)).max(0.0).ceil()));
    table.score(solo, format!("Quedan {left}"));
    table.pad(solo, "Toca la balsa donde quieras lanzar", ended.is_none(), Pad::Arena { round: false, hint: "Se mueven: ¡apunta un poco por delante!".into(), marks: vec![] });
    for i in (0..n).filter(|i| *i != solo) {
        let out = s.raft.lost[i].is_some();
        table.score(i, if out { "Al agua" } else { "A bordo" });
        table.joystick(i, if out { "¡Al agua patos!" } else { "¡Huye de los círculos rojos!" }, !out && ended.is_none(), None);
    }
    if let Some((e, won)) = ended.filter(|e| t > e.0 + 2.2) {
        for i in (0..n).filter(|i| *i != solo) {
            table.record(i, s.raft.lost[i].unwrap_or(e));
        }
        let lost = s.raft.lost.clone();
        let out = versus(n, solo, won, format!("Tiró a {}", n - 1 - left), |i| lost[i].map_or("¡A bordo!".into(), |l| format!("{} s", decimal(l, 1))));
        table.run.finish(out);
    }
}

pub fn miniature(kit: &mut Kit, kids: &mut Vec<Entity>) -> (Vec3, Vec3, f32, Color) {
    kids.extend(scenery(kit));
    kids.push(kit.toy(gunship(hex(0xff6a5a)), put(1.4, 3.7, -2.8, -0.2, 1.1)));
    kids.push(kit.avatar_playing(&dressed(3, 6), put(1.15, 3.55, -1.6, -0.2, 0.8), Anim::Cheer, 0.2));
    for (x, y, z) in [(0.2, 2.6, 0.6), (2.6, 1.8, 1.2)] {
        kids.push(kit.toy(melon(), xyz(x, y, z).with_rotation(Quat::from_rotation_z(0.6))));
        let r = target_ring(kit, hex(0xff2f3a));
        kit.commands.entity(r).insert(xyz(x, 0.06, z + 0.6).with_scale(Vec3::splat(1.2)));
        kids.push(r);
    }
    for (i, (x, z, yaw)) in [(-1.8, 1.6, -0.6f32), (-0.4, 2.3, -0.2), (3.8, 1.9, 0.9)].into_iter().enumerate() {
        kids.push(kit.avatar_playing(&dressed(i, [0, 5, 1][i]), put(x, 0.0, z, yaw, 0.9), if i == 2 { Anim::Tumble } else { Anim::Run }, i as f32 * 0.4));
    }
    (Vec3::new(0.4, 3.9, 10.2), Vec3::new(0.2, 2.15, 0.0), 0.64, hex(0x4ab8f0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn traps_warn_first_and_push_overboard() {
        let mut r = Raft::new(2, 1);
        r.load = 0.0;
        r.all[0].at = Vec2::new(HALF.x - 0.6, 0.0);
        assert!(r.drop(Vec2::new(HALF.x - 1.2, 0.0)) && !r.drop(Vec2::ZERO), "tiene que recargar");
        let (mut t, mut when, mut fell) = (0.0, 0.0, false);
        for _ in 0..100 {
            let e = r.step(&[Vec2::ZERO; 2], t, 0.02);
            t += 0.02;
            if !e.blasts.is_empty() {
                when = t;
            }
            fell |= e.fell == [0];
        }
        assert!((0.68..0.74).contains(&when), "{when}");
        assert!(fell);
        // Corriendo contra el borde no se cae nadie.
        let mut r = Raft::new(2, 1);
        (0..300).for_each(|k| assert!(r.step(&[Vec2::X; 2], k as f32 * 0.02, 0.02).fell.is_empty()));
    }

    #[test]
    fn neither_side_always_wins_from_one_to_seven() {
        for level in [Difficulty::Easy, Difficulty::Medium, Difficulty::Hard] {
            let wins: Vec<usize> = (2..=8)
                .map(|n| {
                    (0..150)
                        .filter(|_| {
                            let mut r = Raft::new(n, 0);
                            let (mut t, mut wait) = (0.0, 0.8);
                            while t < SECONDS && !r.alive().is_empty() {
                                wait -= 0.033;
                                if wait <= 0.0 {
                                    wait = reload(n - 1) + by_level(level, [0.55, 0.3, 0.12]) * rand::random::<f32>();
                                    let at = r.target(level, Vec2::new(rand::random(), rand::random())).unwrap();
                                    r.drop(at);
                                }
                                let sticks: Vec<_> = (0..n).map(|i| r.dodge(i, t, level)).collect();
                                r.step(&sticks, t, 0.033);
                                t += 0.033;
                            }
                            r.alive().is_empty()
                        })
                        .count()
                })
                .collect();
            println!("{level:?}: {wins:?} de 150");
            assert!(wins.iter().all(|w| (1..=149).contains(w)), "{level:?}: {wins:?}");
        }
    }
}
