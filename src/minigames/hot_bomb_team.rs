//! Patata caliente en equipo: una bomba que va, viene, se hincha y chisporrotea.

use std::f32::consts::{FRAC_PI_2, PI};

use super::decor::*;
use super::shared::*;
use super::table::*;
use super::*;
use crate::avatar::{Anim, AvatarAnim};
use crate::booth::dressed;
use crate::props;
use crate::textures::Tex;

/// Rondas que hay que ganar.
const WINS: u32 = 2;
const PAUSE: f32 = 2.0;
/// Dónde espera cada equipo a la bomba.
const POST: f32 = 4.4;

/// Segundos que dura el vuelo número `k`: siempre más corto que el anterior.
fn flight(k: u32) -> f32 {
    0.66 + 1.0 * 0.91f32.powi(k as i32)
}

/// Zona verde, en segundos antes de tocar el suelo. A los intercambios eternos se les
/// acaba la mecha.
fn green(k: u32, few: bool) -> f32 {
    let w = 0.13 + 0.2 * 0.93f32.powi(k as i32);
    w * if few { 1.2 } else { 1.0 } * if k > 22 { 0.45 } else { 1.0 }
}

/// La bomba en el aire, sin escena.
#[derive(Clone, Debug)]
struct Rally {
    /// Equipo al que le llega.
    to: usize,
    passes: u32,
    age: f32,
    /// Quienes ya han fallado en este vuelo.
    burnt: Vec<bool>,
}

#[derive(Debug, PartialEq)]
enum Hit {
    /// Devuelta al otro campo.
    Back,
    /// Demasiado pronto: ese ya no puede volver a intentarlo hasta el siguiente vuelo.
    Early,
    /// No le toca a su equipo, o ya falló.
    Ignored,
}

impl Rally {
    fn new(n: usize, to: usize) -> Self {
        Self { to, passes: 0, age: 0.0, burnt: vec![false; n] }
    }

    fn left(&self) -> f32 {
        flight(self.passes) - self.age
    }

    fn few(teams: &Teams, side: usize) -> bool {
        teams.members(side).len() < teams.members(1 - side).len()
    }

    fn hot(&self, teams: &Teams) -> bool {
        self.left() <= green(self.passes, Self::few(teams, self.to)) && self.left() > 0.0
    }

    fn press(&mut self, teams: &Teams, i: usize) -> Hit {
        // Mientras sale del campo contrario, pulsar no compromete a nada.
        if teams.side(i) != self.to || self.burnt[i] || self.age < 0.35 * flight(self.passes) {
            return Hit::Ignored;
        }
        if !self.hot(teams) {
            self.burnt[i] = true;
            return Hit::Early;
        }
        self.to = 1 - self.to;
        self.passes += 1;
        self.age = 0.0;
        self.burnt.fill(false);
        Hit::Back
    }

    /// `true` si explota en el campo al que iba.
    fn step(&mut self, dt: f32) -> bool {
        self.age += dt;
        self.left() <= 0.0
    }
}

#[derive(Resource)]
struct Stadium {
    teams: Teams,
    rally: Rally,
    wins: [u32; 2],
    /// Segundos que faltan para sacar de nuevo.
    pause: f32,
    lost: usize,
    bomb: Entity,
    ring: Entity,
    plan: Vec<Option<f32>>,
    turn: usize,
    lamps: [Vec<Entity>; 2],
    swung: Vec<f32>,
    best: u32,
    ended: Option<f32>,
}

pub fn plugin(app: &mut App) {
    install(app, MinigameId::HotBombTeam, setup, play);
}

/// La cara de la bomba: ojos de susto y dientes apretados, para que se la vea venir.
fn mug() -> Geo {
    let mut g = Geo::new();
    for s in [-1.0f32, 1.0] {
        g.tex(Tex::Plain).ellipsoid(Vec3::new(s * 0.17, 0.1, 0.43), Vec3::new(0.13, 0.17, 0.09), Color::WHITE).ball(Vec3::new(s * 0.145, 0.08, 0.505), 0.055, COAL);
        g.capsule(Vec3::new(s * 0.08, 0.27, 0.45), Vec3::new(s * 0.29, 0.36, 0.36), 0.03, 0.03, hex(0xff8a3c));
        g.ellipsoid(Vec3::new(s * 0.31, -0.08, 0.37), Vec3::new(0.075, 0.045, 0.03), hex(0xff6a5a));
    }
    g.rounded_box(Vec3::new(0.0, -0.17, 0.455), Vec3::new(0.15, 0.06, 0.04), 0.03, Color::WHITE);
    for x in [-0.075f32, 0.0, 0.075] {
        g.block(Vec3::new(x, -0.17, 0.496), Vec3::new(0.007, 0.055, 0.004), COAL);
    }
    g.block(Vec3::new(0.0, -0.17, 0.496), Vec3::new(0.14, 0.006, 0.004), COAL);
    g.tex(Tex::Metal).torus(Vec3::Y * 0.4, 0.3, 0.035, hex(0xffb02e));
    g
}

/// Manopla de gomaespuma con el dedo en alto; gira desde la muñeca.
fn foam(c: Color) -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Cloth).rounded_box(Vec3::Y * 0.55, Vec3::new(0.27, 0.3, 0.11), 0.1, c).capsule(Vec3::new(-0.12, 0.8, 0.0), Vec3::new(-0.12, 1.3, 0.0), 0.12, 0.11, c).capsule(Vec3::new(0.25, 0.5, 0.0), Vec3::new(0.4, 0.75, 0.0), 0.09, 0.08, c);
    g.rounded_box(Vec3::Y * 0.2, Vec3::new(0.21, 0.09, 0.12), 0.05, Color::WHITE);
    g.append(&star(0.15, Color::WHITE), xyz(0.02, 0.55, 0.12));
    g
}

fn scenery(kit: &mut Kit) -> Vec<Entity> {
    // Focos del arco.
    let lamp_at = |k: usize| {
        let a = (k as f32 + 0.5) / 7.0 * PI;
        Vec3::new(a.cos() * 9.2, 1.3 + a.sin() * 6.3, -5.0)
    };
    let set = kit.scenery("patata: pista", 0, || {
        let mut g = Geo::new();
        // Pista partida en dos colores, con su círculo central y su red.
        for (k, c) in TEAM.into_iter().enumerate() {
            let s = k as f32 * 2.0 - 1.0;
            for j in 0..6 {
                g.tex(Tex::Parquet).block(Vec3::new(s * (0.75 + 1.5 * j as f32), -0.1, 0.0), Vec3::new(0.75, 0.1, 4.0), mix(c, Color::WHITE, if j % 2 == 0 { 0.36 } else { 0.22 }));
            }
            g.tex(Tex::Plain).lathe(Vec3::new(s * POST, 0.012, 0.0), &[(1.5, 0.0), (1.36, 0.0)], 44, Color::WHITE);
            g.tex(Tex::Lamp).lathe(Vec3::new(s * POST, 0.014, 0.0), &[(1.3, 0.0), (0.0, 0.0)], 40, hex(0x8fe6a0));
            g.append(&stand(8.2, 5, k * 71 + 5), xyz(s * 4.5, 0.2, -5.6));
            g.append(&stand(6.0, 4, k * 31 + 8), put(s * 11.4, 0.2, -1.6, -s * 1.35, 1.0));
            for j in 0..3 {
                g.append(&flag(c, 2.2), put(s * (2.2 + 2.9 * j as f32), 0.0, -4.4, 0.0, 1.0));
            }
            g.append(&curtain(4.6, 6.6, darken(c, 0.15)), put(s * 9.8, -0.1, -6.0, -s * 0.6, 1.0));
        }
        g.tex(Tex::Plain).block(Vec3::new(0.0, 0.012, 0.0), Vec3::new(0.07, 0.01, 4.0), Color::WHITE);
        g.lathe(Vec3::Y * 0.015, &[(1.05, 0.0), (0.93, 0.0)], 44, Color::WHITE);
        for z in [-3.7f32, 3.7] {
            g.tex(Tex::Metal).capsule(Vec3::new(0.0, 0.0, z), Vec3::new(0.0, 1.15, z), 0.09, 0.08, GOLD).ball(Vec3::new(0.0, 1.24, z), 0.15, GOLD);
        }
        g.tex(Tex::Cloth);
        for k in 0..=24 {
            let z = -3.7 + k as f32 * 7.4 / 24.0;
            g.capsule(Vec3::new(0.0, 0.3, z), Vec3::new(0.0, 1.05, z), 0.014, 0.014, Color::WHITE);
        }
        for y in [0.3f32, 0.55, 0.8, 1.05] {
            g.capsule(Vec3::new(0.0, y, -3.7), Vec3::new(0.0, y, 3.7), if y > 1.0 { 0.05 } else { 0.014 }, if y > 1.0 { 0.05 } else { 0.014 }, Color::WHITE);
        }
        // La mascota preside la pista desde su pedestal, entre las dos aficiones.
        g.tex(Tex::Velvet).cylinder(Vec3::new(0.0, 0.0, -6.0), 1.25, 0.7, 0.08, hex(0x5a3a9c)).cylinder(Vec3::new(0.0, 0.7, -6.0), 0.95, 0.5, 0.08, hex(0x7a54c8));
        for k in 0..16 {
            let a = k as f32 / 16.0 * PI;
            g.tex(Tex::Lamp).ball(Vec3::new(a.cos() * 1.27, 0.58, -6.0 + a.sin() * 1.27), 0.07, hex(0xffe9a0));
        }
        // Bordillo de bombillas en primer plano y rayas de peligro.
        for k in 0..25 {
            let x = -8.9 + 0.74 * k as f32;
            g.tex(Tex::Lamp).ball(Vec3::new(x, 0.1, 4.15), 0.09, if k % 2 == 0 { hex(0xffe9a0) } else { hex(0xff9ad0) });
            g.tex(Tex::Plain).prism(&[Vec2::new(-0.37, -0.12), Vec2::new(0.0, -0.12), Vec2::new(0.2, 0.12), Vec2::new(-0.17, 0.12)], 0.02, xyz(x, -0.02, 4.02), if k % 2 == 0 { hex(0xffc93a) } else { COAL });
        }
        string_lights(&mut g, Vec3::new(-9.0, 5.4, -4.6), Vec3::new(0.0, 6.2, -5.0), 0.8);
        string_lights(&mut g, Vec3::new(9.0, 5.4, -4.6), Vec3::new(0.0, 6.2, -5.0), 0.8);
        // Vallas acolchadas y arco de focos.
        for k in 0..14 {
            let x = -8.45 + k as f32 * 1.3;
            g.tex(Tex::Velvet).rounded_box(Vec3::new(x, 0.36, -4.15), Vec3::new(0.62, 0.36, 0.14), 0.1, if x < 0.0 { TEAM[0] } else { TEAM[1] });
        }
        let arc: Vec<Vec3> = (0..=26).map(|k| { let a = k as f32 / 26.0 * PI; Vec3::new(a.cos() * 9.4, 1.4 + a.sin() * 6.4, -5.2) }).collect();
        g.tex(Tex::Metal).tube(&arc, 0.17, hex(0x6a5a9c));
        for (k, c) in PLAYER_COLORS.iter().enumerate().take(7) {
            g.append(&spotlight(*c), Transform::from_translation(lamp_at(k)));
        }
        for s in [-1.0f32, 1.0] {
            let at = Vec3::new(s * 8.7, 0.0, -3.4);
            g.tex(Tex::Metal).lathe(at, &[(0.5, 0.0), (0.42, 0.2), (0.24, 0.5), (0.36, 0.95), (0.28, 0.95), (0.0, 0.8)], 20, hex(0x6a5a9c)).torus(at + Vec3::Y * 0.95, 0.33, 0.05, GOLD);
        }
        g.tex(Tex::Velvet).disc(Vec3::Y * -0.3, 60.0, hex(0x3a2c5c));
        g
    });
    let mut kids = vec![];
    let m = light_material(kit);
    for k in 0..7usize {
        let a = (k as f32 + 0.5) / 7.0 * PI;
        let at = lamp_at(k);
        let e = kit.geo(beam(darken(PLAYER_COLORS[k], 0.55), 7.0, 1.0), &m, Transform::from_translation(at));
        kit.commands.entity(e).insert((NotShadowCaster, Sway { base: Quat::from_rotation_x(-0.6) * Quat::from_rotation_z(-a.cos() * 0.5), axis: Vec3::Z, amp: 0.22, speed: 0.9, phase: k as f32 }));
        kids.push(e);
    }
    let totem = Vec3::new(0.0, 2.35, -6.0);
    let mut b = props::bomb();
    b.append(&mug(), Transform::IDENTITY);
    let e = kit.toy(b, Transform::from_translation(totem).with_scale(Vec3::splat(2.3)));
    kit.commands.entity(e).insert(Sway { base: Quat::IDENTITY, axis: Vec3::Y, amp: 0.5, speed: 1.1, phase: 0.0 });
    kids.push(e);
    flame(kit, totem + Vec3::new(0.1, 1.75, 0.0), 1.1, 900_000.0, &mut kids);
    for (k, c) in TEAM.into_iter().enumerate() {
        let s = k as f32 * 2.0 - 1.0;
        for j in 0..5usize {
            // Manoplas que agita la grada, cada una a su aire.
            let e = kit.toy(foam(c), xyz(s * (1.7 + 1.45 * j as f32), 1.5 + 0.55 * ((j * 2 + k) % 3) as f32, -5.4 - 0.9 * ((j * 2 + k) % 3) as f32));
            kit.commands.entity(e).insert(Sway { base: Quat::IDENTITY, axis: Vec3::Z, amp: 0.38, speed: 4.2 + 0.4 * j as f32, phase: j as f32 * 1.9 + k as f32 });
            kids.push(e);
        }
        // Lanzallamas de feria en las esquinas de la pista.
        let at = Vec3::new(s * 8.7, 0.0, -3.4);
        flame(kit, at + Vec3::Y * 0.9, 2.6, 1_100_000.0, &mut kids);
    }
    kids.extend(flurry(kit, 40, hex(0xffc46a), Vec3::new(9.0, 6.0, 5.0), -0.35, 0.035));
    kids.push(set);
    kids.push(crate::sky::dome(kit, hex(0x4a3488), hex(0x1a1440)));
    kids
}

/// Los jugadores, en corro alrededor de su zona verde.
fn spot(teams: &Teams, i: usize) -> Vec3 {
    let side = teams.side(i);
    let s = side as f32 * 2.0 - 1.0;
    let m = teams.members(side).len();
    let k = teams.seat(i) as f32;
    let a = if m == 1 { 0.0 } else { (k / (m as f32 - 1.0) - 0.5) * 2.5 };
    Vec3::new(s * (POST + 1.75 * a.cos()), 0.0, 1.95 * a.sin())
}

fn setup(mut kit: Kit, session: Res<Session>, run: Res<Run>, mut rig: ResMut<CameraRig>) {
    let root = scene_root(&mut kit);
    let n = session.len();
    let teams = run.teams(n);
    let mut kids = scenery(&mut kit);
    for i in 0..n {
        let p = spot(&teams, i);
        let yaw = if teams.side(i) == 0 { 1.2 } else { -1.2 };
        let e = player(&mut kit, &session, i, put(p.x, 0.0, p.z, yaw, 0.95), Anim::HoldHands);
        team_mark(&mut kit, e, i, teams.side(i), &session, 2.4);
        kids.push(e);
    }
    let bomb = kit.toy(props::bomb(), xyz(0.0, 3.0, 0.0));
    let glow = kit.mats.glow.clone();
    let mut sp = Geo::new();
    sp.prism(&star_outline(8, 0.24, 0.1), 0.07, Transform::IDENTITY, hex(0xffb02e)).ball(Vec3::ZERO, 0.11, Color::WHITE);
    let spark = kit.geo(sp, &glow, xyz(0.22, 0.86, 0.0));
    kit.commands.entity(spark).insert((NotShadowCaster, Flicker(Vec3::ONE, 0.0)));
    let face = kit.toy(mug(), Transform::IDENTITY);
    kit.adopt(bomb, &[spark, face]);
    let ring = target_ring(&mut kit, hex(0x2fd06a));
    // Marcador de rondas ganadas, sobre cada campo.
    let lamps = [0usize, 1].map(|k| {
        row(WINS as usize, 0.8)
            .into_iter()
            .map(|x| {
                let mut g = Geo::new();
                g.tex(Tex::Metal).torus_oriented(Vec3::ZERO, Quat::from_rotation_x(FRAC_PI_2), 0.27, 0.05, GOLD).append(&star(0.3, TEAM[k]), Transform::IDENTITY);
                kit.toy(g, xyz((k as f32 * 2.0 - 1.0) * POST + x, 4.6, -3.0).with_scale(Vec3::splat(0.35)))
            })
            .collect::<Vec<_>>()
    });
    kids.extend([bomb, ring]);
    kids.extend(lamps.iter().flatten());
    kit.adopt(root, &kids);
    rig.cut_to(Vec3::new(0.0, 4.6, 11.6), Vec3::new(0.0, 1.65, -0.4), 0.62);
    // De la mascota a la pista, pasando por encima de un equipo.
    opening(&mut kit, &rig, vec![(Vec3::new(1.2, 1.6, -1.2), Vec3::new(0.0, 2.3, -6.0), 0.62), (Vec3::new(-7.6, 2.4, 3.4), Vec3::new(1.0, 1.2, -0.6), 0.68)], 0.02);
    let rally = Rally::new(n, rand::random_range(0..2));
    kit.commands.insert_resource(Stadium { teams, rally, wins: [0; 2], pause: 0.8, lost: 0, bomb, ring, plan: vec![None; n], turn: 0, lamps, swung: vec![-9.0; n], best: 0, ended: None });
}

fn play(mut kit: Kit, mut table: Table, mut s: ResMut<Stadium>, mut actors: Query<(&Actor, &mut Transform, &mut AvatarAnim)>, mut tf: Query<&mut Transform, Without<Actor>>) {
    let s = &mut *s;
    let (n, t, dt, level) = (table.n(), table.t(), table.dt(), table.level());
    let flying = s.pause <= 0.0 && s.ended.is_none();
    let from = (1 - s.rally.to) as f32 * 2.0 - 1.0;
    let q = (s.rally.age / flight(s.rally.passes)).clamp(0.0, 1.0);
    let at = Vec3::new(from * POST * (1.0 - 2.0 * q), 1.35 + 2.7 * 4.0 * q * (1.0 - q) * 0.8 - 0.75 * q * q, 0.0);
    if flying {
        let mut hits = table.pressed();
        // La CPU decide al salir la bomba: una se encarga y alguna otra cubre.
        if s.rally.age == 0.0 {
            s.plan.fill(None);
            s.turn += 1;
            let bots: Vec<usize> = s.teams.members(s.rally.to).into_iter().filter(|i| table.bot(*i)).collect();
            let window = green(s.rally.passes, Rally::few(&s.teams, s.rally.to));
            for (k, i) in bots.iter().enumerate() {
                let mine = k == s.turn % bots.len();
                if mine || rand::random::<f32>() < 0.12 {
                    let err = gauss(0.0, by_level(level, [0.088, 0.066, 0.05]));
                    s.plan[*i] = Some(t + flight(s.rally.passes) - window * 0.5 + err);
                }
            }
        }
        for i in 0..n {
            if s.plan[i].is_some_and(|p| t >= p) {
                s.plan[i] = None;
                hits.push(i);
            }
        }
        let exploded = s.rally.step(dt);
        for i in hits {
            match s.rally.press(&s.teams, i) {
                Hit::Back => {
                    s.swung[i] = t;
                    s.best = s.best.max(s.rally.passes);
                    sfx(&mut kit.commands, Sfx::Whoosh);
                    sfx(&mut kit.commands, Sfx::Bell);
                    burst(&mut kit, at, hex(0x8fe6a0), 10, 0.1, 3.0);
                    break;
                }
                Hit::Early => {
                    s.swung[i] = t;
                    sfx(&mut kit.commands, Sfx::Bad);
                    pop_text(&mut kit, spot(&s.teams, i) + Vec3::Y * 2.7, "¡Pronto!", 30.0, GREY, 0.7);
                    jolt(&mut kit, i);
                }
                Hit::Ignored => {}
            }
        }
        if exploded && s.rally.left() <= 0.0 {
            s.lost = s.rally.to;
            let won = 1 - s.lost;
            s.wins[won] += 1;
            boom(&mut kit, Vec3::new((s.lost as f32 * 2.0 - 1.0) * POST, 0.8, 0.0), 1.3);
            table.rig.shake = 0.4;
            pop_text(&mut kit, Vec3::new((won as f32 * 2.0 - 1.0) * POST, 3.4, 0.0), "¡Punto!", 54.0, TEAM[won], 1.5);
            s.teams.members(s.lost).into_iter().for_each(|i| jolt(&mut kit, i));
            s.pause = PAUSE;
            if s.wins[won] == WINS {
                s.ended = Some(t);
                hooray(&mut kit, Vec3::new((won as f32 * 2.0 - 1.0) * POST, 2.6, 0.5));
                sfx(&mut kit.commands, Sfx::Fanfare);
                close_up(&mut table.rig, Vec3::new((won as f32 * 2.0 - 1.0) * POST, 1.4, 0.0), 8.2);
            }
        }
    } else if s.ended.is_none() {
        s.pause -= dt;
        if s.pause <= 0.0 {
            // Saca quien acaba de perder: la bomba va hacia el otro campo.
            let to = if s.wins == [0, 0] { s.rally.to } else { 1 - s.lost };
            s.rally = Rally::new(n, to);
            sfx(&mut kit.commands, Sfx::Go);
        }
    }
    let burst_now = s.pause > 0.0 && s.wins != [0, 0] || s.ended.is_some();
    if let Ok(mut p) = tf.get_mut(s.bomb) {
        let swell = 1.15 + 0.045 * s.rally.passes.min(16) as f32;
        *p = if burst_now {
            Transform::from_scale(HIDDEN)
        } else {
            let at = if s.pause > 0.0 { Vec3::new(from * POST, 1.35, 0.0) } else { at };
            Transform::from_translation(at).with_rotation(Quat::from_rotation_z(0.55 * (t * 6.0).sin()) * Quat::from_rotation_y(-from * 0.6)).with_scale(Vec3::splat(swell * (1.0 + 0.05 * (t * 22.0).sin())))
        };
    }
    let hot = flying && s.rally.hot(&s.teams);
    if let Ok(mut p) = tf.get_mut(s.ring) {
        // El aro se cierra sobre la zona: cuando encaja, toca pulsar.
        let k = 1.32 + 2.2 * (s.rally.left() - green(s.rally.passes, Rally::few(&s.teams, s.rally.to))).max(0.0);
        *p = xyz((s.rally.to as f32 * 2.0 - 1.0) * POST, 0.05, 0.0).with_scale(if flying { Vec3::splat(k.min(3.2)) } else { HIDDEN });
    }
    for k in 0..2 {
        for (j, e) in s.lamps[k].iter().enumerate() {
            if let Ok(mut p) = tf.get_mut(*e) {
                let on = (j as u32) < s.wins[k];
                p.scale = p.scale.lerp(Vec3::splat(if on { 1.2 } else { 0.35 }), 1.0 - (-6.0 * dt).exp());
                p.rotation = Quat::from_rotation_y(if on { t * 1.5 } else { 0.0 });
            }
        }
    }
    let winner = s.ended.map(|_| (s.wins[1] > s.wins[0]) as usize);
    for (a, mut p, mut anim) in &mut actors {
        let i = a.0;
        let side = s.teams.side(i);
        p.translation = spot(&s.teams, i);
        let hurt = burst_now && side == s.lost && s.ended.map_or(s.pause > PAUSE - 1.4, |e| t < e + 1.4);
        if hurt {
            // Vuelo cómico hacia atrás y vuelta.
            let k = s.ended.map_or((PAUSE - s.pause) / 1.4, |e| (t - e) / 1.4).clamp(0.0, 1.0);
            p.translation += Vec3::new((side as f32 * 2.0 - 1.0) * 1.1, 0.0, 0.0) * (k * PI).sin() + Vec3::Y * 9.0 * k * (1.0 - k);
        }
        anim.play(if hurt {
            Anim::Tumble
        } else if let Some(w) = winner {
            if w == side { Anim::Party } else { Anim::Sad }
        } else if t < s.swung[i] + 0.3 {
            Anim::Slam
        } else if burst_now {
            Anim::Cheer
        } else if flying && s.rally.to == side && !s.rally.burnt[i] {
            Anim::LookUp
        } else {
            Anim::HoldHands
        });
    }
    table.clock(match winner {
        Some(w) => format!("¡Gana el equipo {}!", TEAM_NAME[w].to_lowercase()),
        None => format!("Rojo {} · {} Azul", s.wins[0], s.wins[1]),
    });
    for i in 0..n {
        let side = s.teams.side(i);
        table.score(i, format!("{} de {WINS}", s.wins[side]));
        let ours = flying && s.rally.to == side && !s.rally.burnt[i];
        let text = if winner.is_some() {
            "¡Mira la tele!"
        } else if ours && hot {
            "¡AHORA!"
        } else if ours {
            "Viene hacia vosotros… espera al verde"
        } else if s.rally.burnt[i] && flying {
            "¡Demasiado pronto! Que la salve otro"
        } else {
            "Va hacia el otro campo"
        };
        table.button(i, text, winner.is_none());
    }
    if s.ended.is_some_and(|e| t > e + 2.6) {
        (0..n).for_each(|i| table.record(i, s.best as f32));
        let detail = s.wins.map(|w| format!("{w} de {WINS} rondas"));
        table.run.finish(s.teams.outcomes(winner, detail));
    }
}

pub fn miniature(kit: &mut Kit, kids: &mut Vec<Entity>) -> (Vec3, Vec3, f32, Color) {
    kids.extend(scenery(kit));
    let at = Vec3::new(0.1, 2.75, 1.2);
    let mut b = props::bomb();
    b.append(&mug(), Transform::IDENTITY);
    kids.push(kit.toy(b, Transform::from_translation(at).with_scale(Vec3::splat(2.3)).with_rotation(Quat::from_rotation_z(0.3))));
    flame(kit, at + Vec3::new(-0.1, 1.75, 0.0), 1.2, 0.0, kids);
    for (k, (x, z)) in [(-3.4f32, 1.4f32), (-2.2, 2.6), (3.4, 1.4), (2.4, 2.6)].into_iter().enumerate() {
        kids.push(kit.avatar_playing(&dressed(k, [1, 6, 0, 5][k]), put(x, 0.0, z, -x.signum() * 0.7, 1.05), [Anim::LookUp, Anim::Shock, Anim::LookUp, Anim::Cheer][k], k as f32));
    }
    (Vec3::new(0.0, 3.4, 10.2), Vec3::new(0.0, 2.0, 0.0), 0.62, hex(0x5a3a9c))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wait(r: &mut Rally, left: f32) {
        while r.left() > left {
            assert!(!r.step(0.005));
        }
    }

    #[test]
    fn only_the_green_zone_sends_it_back() {
        let teams = Teams::new(4, 0);
        let mut r = Rally::new(4, 0);
        let us = teams.members(0);
        let them = teams.members(1);
        assert_eq!(r.press(&teams, us[0]), Hit::Ignored, "aún está saliendo del otro campo");
        wait(&mut r, green(0, false) + 0.2);
        assert_eq!(r.press(&teams, them[0]), Hit::Ignored, "no va con ellos");
        assert_eq!(r.press(&teams, us[0]), Hit::Early);
        wait(&mut r, green(0, false) * 0.5);
        assert_eq!(r.press(&teams, us[0]), Hit::Ignored, "ya gastó su oportunidad");
        assert_eq!(r.press(&teams, us[1]), Hit::Back, "pero su compañero la salva");
        assert_eq!((r.to, r.passes), (1, 1));
        assert!(r.burnt.iter().all(|b| !b));
        // Sin nadie que la devuelva, explota.
        let mut boom = false;
        for _ in 0..1000 {
            boom |= r.step(0.005);
        }
        assert!(boom);
    }

    #[test]
    fn it_gets_faster_and_never_lasts_forever() {
        assert!((1..40).all(|k| flight(k) < flight(k - 1) && green(k, false) < green(k - 1, false)));
        assert!((0..40).all(|k| green(k, true) > green(k, false) && green(k, true) < 0.62 * flight(k)));
        // Tres rondas larguísimas siguen cabiendo de sobra.
        assert!(3.0 * (0..28).map(flight).sum::<f32>() < 110.0);
    }
}
