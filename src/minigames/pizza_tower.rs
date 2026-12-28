//! Torre de pizzas: unos mueven la bandeja, otros sueltan los ingredientes y nadie cena.

use super::decor::*;
use super::shared::*;
use super::table::*;
use super::*;
use crate::avatar::{Anim, AvatarAnim};
use crate::booth::dressed;
use crate::network::Pad;
use crate::textures::Tex;

const SECONDS: f32 = 30.0;
/// Medio recorrido de la bandeja y de la cinta.
const REACH: f32 = 2.15;
const SPEED: f32 = 4.6;
const FALL: f32 = 0.55;
/// Radio en el que un ingrediente se queda sobre la torre.
const CATCH: f32 = 0.8;
const BELT: f32 = 6.1;
const TRAY: f32 = 1.0;
/// Medida de cada capa: en escena y en centímetros.
const STEP: f32 = 0.15;
const CM: f32 = 6.0;

/// Centímetros que suma un ingrediente según lo centrado que cae; nada si cae fuera.
fn gain(off: f32) -> Option<f32> {
    let k = off.abs() / CATCH;
    (k <= 1.0).then_some(if k < 0.3 { CM } else { CM * (1.15 - 0.6 * k) })
}

/// Mitad del equipo a la bandeja y mitad a la cinta. Con uno solo, las dos cosas.
fn moves_tray(teams: &Teams, i: usize) -> bool {
    teams.seat(i).is_multiple_of(2)
}

fn drops(teams: &Teams, i: usize) -> bool {
    teams.seat(i) % 2 == 1 || teams.members(teams.side(i)).len() == 1
}

#[derive(Clone, Debug)]
struct Kitchen {
    tray: f32,
    vel: f32,
    /// Posición y sentido del ingrediente en la cinta; `None` mientras sale otro.
    ready: Option<f32>,
    phase: f32,
    pause: f32,
    /// Lo que está cayendo: dónde y desde cuándo.
    falling: Option<(f32, f32)>,
    height: f32,
    layers: Vec<f32>,
    count: usize,
    /// Qué soltador va ahora.
    turn: usize,
    pace: f32,
}

#[derive(Debug, PartialEq)]
enum News {
    Nothing,
    Landed(f32),
    Missed,
}

impl Kitchen {
    fn new(pace: f32, phase: f32) -> Self {
        Self { tray: 0.0, vel: 0.0, ready: Some(0.0), phase, pause: 0.0, falling: None, height: 0.0, layers: vec![], count: 0, turn: 0, pace }
    }

    fn drop(&mut self) -> bool {
        let Some(x) = self.ready.filter(|_| self.falling.is_none()) else { return false };
        self.falling = Some((x, 0.0));
        self.ready = None;
        self.pause = 0.3;
        self.count += 1;
        self.turn += 1;
        true
    }

    fn step(&mut self, stick: f32, t: f32, dt: f32) -> News {
        self.vel += (stick.clamp(-1.0, 1.0) * SPEED - self.vel) * (1.0 - (-11.0 * dt).exp());
        self.tray = (self.tray + self.vel * dt).clamp(-REACH, REACH);
        // La cinta va y viene, cada vez con más prisa.
        self.phase += dt * self.pace * (1.15 + 0.03 * t);
        self.pause -= dt;
        if self.falling.is_none() && self.pause <= 0.0 {
            self.ready = Some(self.phase.sin() * REACH);
        }
        if let Some((x, age)) = &mut self.falling {
            *age += dt;
            if *age >= FALL {
                let off = *x - self.tray;
                self.falling = None;
                return match gain(off) {
                    Some(cm) => {
                        self.height += cm;
                        self.layers.push(off * 0.55);
                        News::Landed(off)
                    }
                    None => News::Missed,
                };
            }
        }
        News::Nothing
    }
}

#[derive(Resource)]
struct Trattoria {
    teams: Teams,
    side: [Kitchen; 2],
    trays: [Entity; 2],
    loads: [Entity; 2],
    wait: Vec<f32>,
    ended: Option<f32>,
}

fn center(side: usize) -> f32 {
    (side as f32 * 2.0 - 1.0) * 3.4
}

pub fn plugin(app: &mut App) {
    install(app, MinigameId::PizzaTower, setup, play);
}

/// Los cinco ingredientes, en este orden y vuelta a empezar.
fn topping(k: usize) -> Geo {
    let mut g = Geo::new();
    match k % 5 {
        0 => {
            g.tex(Tex::Sand).cylinder(Vec3::ZERO, 0.78, 0.14, 0.06, hex(0xf0c987));
            g.torus(Vec3::Y * 0.09, 0.72, 0.08, hex(0xe0a860));
        }
        1 => {
            g.tex(Tex::Plain).surface(36, 3, true, |u, v| {
                let a = -u * std::f32::consts::TAU;
                let r = (1.0 - v) * (0.68 + 0.05 * (a * 6.0).sin());
                Vec3::new(a.cos() * r, 0.05 + 0.03 * v, a.sin() * r)
            }, |_, _| hex(0xe2412f));
            g.cylinder(Vec3::ZERO, 0.62, 0.06, 0.03, hex(0xd23626));
        }
        2 => {
            g.tex(Tex::Plain).cylinder(Vec3::ZERO, 0.68, 0.08, 0.035, hex(0xffdf73));
            for j in 0..9 {
                let a = j as f32 * 0.7;
                g.capsule(Vec3::new(a.cos() * 0.66, 0.04, a.sin() * 0.66), Vec3::new(a.cos() * 0.7, -0.08 - 0.09 * dice(j), a.sin() * 0.7), 0.06, 0.045, hex(0xffd45c));
            }
        }
        3 => {
            g.tex(Tex::Plain).cylinder(Vec3::ZERO, 0.66, 0.05, 0.02, hex(0xffd968));
            for j in 0..7 {
                let a = j as f32 * std::f32::consts::TAU / 6.0;
                let r = if j == 6 { 0.0 } else { 0.42 };
                g.cylinder(Vec3::new(a.cos() * r, 0.04, a.sin() * r), 0.17, 0.07, 0.02, hex(0xc93a34)).ball(Vec3::new(a.cos() * r + 0.05, 0.1, a.sin() * r), 0.03, hex(0xeb7a68));
            }
        }
        _ => {
            g.tex(Tex::Plain).cylinder(Vec3::ZERO, 0.66, 0.05, 0.02, hex(0xffe08a));
            for j in 0..6 {
                let a = j as f32 * std::f32::consts::TAU / 6.0;
                let at = Vec3::new(a.cos() * 0.4, 0.04, a.sin() * 0.4);
                g.capsule(at, at + Vec3::Y * 0.09, 0.05, 0.05, hex(0xf3e6cf)).ellipsoid(at + Vec3::Y * 0.12, Vec3::new(0.14, 0.08, 0.14), hex(0xd2b08c));
                g.tex(Tex::Leaf).ellipsoid(Vec3::new((a + 0.5).cos() * 0.26, 0.07, (a + 0.5).sin() * 0.26), Vec3::new(0.1, 0.02, 0.06), hex(0x4fae4c)).tex(Tex::Plain);
            }
        }
    }
    g
}

fn scenery(kit: &mut Kit) -> Vec<Entity> {
    let mut g = Geo::new();
    g.tex(Tex::Tiles).block(Vec3::new(0.0, -0.1, 0.0), Vec3::new(13.0, 0.1, 8.0), hex(0xe8b48c));
    wall(&mut g, Tex::Sand, hex(0xffe4b8), 0.0, 0.0, -5.6, 26.0, 10.5);
    g.tex(Tex::Brick).block(Vec3::new(0.0, 0.7, -5.5), Vec3::new(13.0, 0.7, 0.12), hex(0xd97b57));
    // Horno de leña en el centro.
    g.tex(Tex::Brick).rounded_box(Vec3::new(0.0, 0.75, -4.5), Vec3::new(1.9, 0.75, 1.0), 0.06, hex(0xcf6f4c));
    g.surface(30, 14, true, |u, v| {
        let (a, b) = (-u * std::f32::consts::PI * 2.0, v * std::f32::consts::FRAC_PI_2);
        Vec3::new(a.cos() * b.cos() * 1.75, 1.5 + b.sin() * 1.75, -4.5 + a.sin() * b.cos() * 1.1)
    }, |p, _| if ((p.y * 3.4).floor() as i32) % 2 == 0 { hex(0xdd8560) } else { hex(0xc96a48) });
    g.tex(Tex::Plain).cylinder_z(Vec3::new(0.0, 1.95, -3.45), 0.72, 0.05, hex(0x3a2018)).block(Vec3::new(0.0, 1.72, -3.45), Vec3::new(0.72, 0.23, 0.05), hex(0x3a2018));
    g.tex(Tex::Brick).lathe(Vec3::new(0.0, 3.0, -4.7), &[(0.5, 0.0), (0.42, 6.5)], 16, hex(0xd97b57));
    for k in 0..5 {
        g.tex(Tex::Bark).capsule(Vec3::new(-0.45 + k as f32 * 0.22, 0.35, -3.5), Vec3::new(-0.45 + k as f32 * 0.22, 0.35, -3.9), 0.1, 0.1, hex(0xa4703f));
    }
    // Estantes con botes, ristras y cuadros.
    for s in [-1.0f32, 1.0] {
        for y in [2.6f32, 3.9] {
            g.tex(Tex::Wood).rounded_box(Vec3::new(s * 6.6, y, -5.2), Vec3::new(2.6, 0.06, 0.32), 0.03, WALNUT);
            for k in 0..9usize {
                let c = [hex(0xe2412f), hex(0x5fae4c), hex(0xffc93a), hex(0xf3e6cf)][(k + y as usize) % 4];
                let x = s * 6.6 - 2.2 + k as f32 * 0.55;
                g.tex(Tex::Plain).lathe(Vec3::new(x, y + 0.06, -5.2), &[(0.0, 0.0), (0.17, 0.0), (0.18, 0.4), (0.11, 0.5), (0.0, 0.5)], 14, c);
                g.tex(Tex::Cloth).cylinder(Vec3::new(x, y + 0.55, -5.2), 0.13, 0.05, 0.02, CREAM);
            }
        }
        for k in 0..6 {
            let at = Vec3::new(s * (3.0 + 0.32 * (k % 2) as f32), 4.6 - 0.36 * k as f32, -5.2);
            g.tex(Tex::Plain).ellipsoid(at, Vec3::new(0.15, 0.17, 0.15), CREAM);
        }
        // Mesas con mantel a cuadros.
        for (x, z) in [(9.6f32, -2.8f32), (10.2, 1.4)] {
            let at = Vec3::new(s * x, 0.0, z);
            g.tex(Tex::Wood).capsule(at, at + Vec3::Y * 0.9, 0.12, 0.12, WALNUT);
            g.tex(Tex::Gingham).lathe(at + Vec3::Y * 0.55, &[(1.28, 0.0), (1.12, 0.38), (0.0, 0.4)], 30, hex(0xf0535a));
            g.append(&{ let mut p = Geo::new(); for j in 0..5 { p.append(&topping(j), xyz(0.0, 0.06 * j as f32, 0.0).with_scale(Vec3::splat(0.8))); } p }, Transform::from_translation(at + Vec3::Y * 1.0));
            g.tex(Tex::Plain).cylinder(at + Vec3::new(0.75, 0.95, 0.3), 0.09, 0.32, 0.02, Color::WHITE);
            for q in 0..3 {
                let a = q as f32 * 2.1 + 0.4;
                g.tex(Tex::Wood).cylinder(at + Vec3::new(a.cos() * 1.75, 0.5, a.sin() * 1.75), 0.34, 0.07, 0.02, OAK).capsule(at + Vec3::new(a.cos() * 1.75, 0.0, a.sin() * 1.75), at + Vec3::new(a.cos() * 1.75, 0.5, a.sin() * 1.75), 0.06, 0.06, WALNUT);
            }
        }
        bunting(&mut g, Vec3::new(s * 12.0, 6.6, -4.6), Vec3::new(s * 1.4, 7.0, -4.9), 0.6);
    }
    // Raíl y puesto de cada equipo.
    for (k, c) in TEAM.into_iter().enumerate() {
        let x = center(k);
        g.tex(Tex::Metal).capsule(Vec3::new(x - REACH - 0.8, 0.62, 0.0), Vec3::new(x + REACH + 0.8, 0.62, 0.0), 0.07, 0.07, hex(0x9aa2b8));
        for s in [-1.0f32, 1.0] {
            g.capsule(Vec3::new(x + s * (REACH + 0.8), 0.0, 0.0), Vec3::new(x + s * (REACH + 0.8), 0.62, 0.0), 0.08, 0.08, hex(0x9aa2b8));
            // Postes y cinta de arriba.
            g.tex(Tex::Wood).capsule(Vec3::new(x + s * (REACH + 0.95), 0.0, -1.0), Vec3::new(x + s * (REACH + 0.95), BELT + 0.6, -1.0), 0.1, 0.1, c);
        }
        g.tex(Tex::Stripes).rounded_box(Vec3::new(x, BELT + 0.62, -0.3), Vec3::new(REACH + 1.0, 0.13, 0.5), 0.06, c);
        for j in 0..10 {
            g.tex(Tex::Metal).torus_oriented(Vec3::new(x - REACH - 0.8 + j as f32 * 0.65, BELT + 0.45, -0.3), Quat::from_rotation_x(std::f32::consts::FRAC_PI_2), 0.14, 0.05, hex(0x9aa2b8));
        }
        g.tex(Tex::Cloth).block(Vec3::new(x, 0.01, 0.4), Vec3::new(REACH + 1.0, 0.012, 1.7), mix(c, Color::WHITE, 0.5));
    }
    let mut kids = vec![kit.toy(g, Transform::IDENTITY)];
    flame(kit, Vec3::new(-0.2, 1.55, -3.6), 1.3, 700_000.0, &mut kids);
    flame(kit, Vec3::new(0.25, 1.55, -3.65), 1.0, 0.0, &mut kids);
    for x in [-7.5f32, 7.5] {
        let mut l = Geo::new();
        l.tex(Tex::Metal).capsule(Vec3::ZERO, Vec3::Y * 3.0, 0.025, 0.025, COAL).lathe(Vec3::Y * -0.35, &[(0.6, 0.0), (0.5, 0.12), (0.12, 0.42), (0.0, 0.42)], 24, hex(0xe2574c)).tex(Tex::Lamp).ball(Vec3::Y * -0.28, 0.2, hex(0xffedb8));
        kids.push(kit.toy(l, xyz(x, 5.4, -0.5)));
        kids.push(lamp(kit, Vec3::new(x, 4.8, -0.2), hex(0xffd9a0), 900_000.0, 14.0));
    }
    kids.push(lamp(kit, Vec3::new(0.0, 7.0, 4.0), hex(0xffe6c4), 1_300_000.0, 18.0));
    kids.push(crate::sky::dome(kit, hex(0xffd9a8), hex(0x8a4a3a)));
    kids
}

/// Bandeja con ruedas; la torre va encima.
fn tray(c: Color) -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Metal).cylinder(Vec3::Y * (TRAY - 0.1), 1.0, 0.08, 0.03, hex(0xc9cfe0)).torus(Vec3::Y * (TRAY - 0.02), 0.98, 0.05, c);
    g.lathe(Vec3::Y * 0.62, &[(0.14, 0.0), (0.14, 0.2), (0.4, 0.3), (0.0, 0.3)], 18, hex(0x8a92aa));
    for s in [-1.0f32, 1.0] {
        g.tex(Tex::Plain).torus_oriented(Vec3::new(s * 0.35, 0.72, 0.0), Quat::from_rotation_x(std::f32::consts::FRAC_PI_2), 0.12, 0.05, COAL);
    }
    g
}

fn setup(mut kit: Kit, session: Res<Session>, run: Res<Run>, mut rig: ResMut<CameraRig>) {
    let root = scene_root(&mut kit);
    let n = session.len();
    let teams = run.teams(n);
    let mut kids = scenery(&mut kit);
    let trays = [0usize, 1].map(|s| kit.toy(tray(TEAM[s]), xyz(center(s), 0.0, 0.0)));
    let loads = [0usize, 1].map(|s| kit.toy(topping(0), xyz(center(s), BELT, 0.0)));
    kids.extend(trays);
    kids.extend(loads);
    for i in 0..n {
        let e = player(&mut kit, &session, i, Transform::from_translation(stand_at(&teams, i, 0.0)).with_scale(Vec3::splat(0.85)), Anim::Idle);
        team_mark(&mut kit, e, i, teams.side(i), &session, 2.3);
        kids.push(e);
    }
    kit.adopt(root, &kids);
    rig.cut_to(Vec3::new(0.0, 4.6, 13.0), Vec3::new(0.0, 3.0, 0.0), 0.62);
    // El equipo con menos manos tiene una cinta algo más tranquila.
    let size = [teams.members(0).len(), teams.members(1).len()];
    let side = [0usize, 1].map(|s| Kitchen::new(if size[s] < size[1 - s] { 0.9 } else { 1.0 }, s as f32));
    kit.commands.insert_resource(Trattoria { teams, side, trays, loads, wait: vec![0.8; n], ended: None });
}

/// Quien lleva la bandeja va detrás de ella; quien suelta, a un lado con su mando.
fn stand_at(teams: &Teams, i: usize, tray: f32) -> Vec3 {
    let side = teams.side(i);
    let k = (teams.seat(i) / 2) as f32;
    let way = side as f32 * 2.0 - 1.0;
    if moves_tray(teams, i) {
        Vec3::new(center(side) + tray + (k - 0.0) * 0.95 - if teams.members(side).len() > 2 { 0.45 } else { 0.0 }, 0.0, -0.85)
    } else {
        Vec3::new(center(side) + way * (2.4 - k * 1.0), 0.0, 1.75)
    }
}

fn play(mut kit: Kit, mut table: Table, mut s: ResMut<Trattoria>, mut actors: Query<(&Actor, &mut Transform, &mut AvatarAnim)>, mut tf: Query<&mut Transform, Without<Actor>>) {
    let s = &mut *s;
    let (n, t, dt, level) = (table.n(), table.t(), table.dt(), table.level());
    let live = t < SECONDS;
    let pressed = table.pressed();
    let mut now_dropper = [0usize; 2];
    for team in 0..2 {
        let all = s.teams.members(team);
        let droppers: Vec<usize> = all.iter().copied().filter(|i| drops(&s.teams, *i)).collect();
        let who = droppers[s.side[team].turn % droppers.len()];
        now_dropper[team] = who;
        let k = &mut s.side[team];
        // Bandeja: la media de quienes la llevan.
        let hands: Vec<f32> = all
            .iter()
            .filter(|i| moves_tray(&s.teams, **i))
            .map(|i| {
                if !table.bot(*i) {
                    return table.stick(*i).x;
                }
                let goal = k.falling.map(|f| f.0).or(k.ready).unwrap_or(0.0);
                let off = by_level(level, [0.6, 0.32, 0.12]) * (t * 1.3 + *i as f32 * 2.0).sin();
                ((goal + off - k.tray) * 3.0).clamp(-1.0, 1.0) * by_level(level, [0.55, 0.75, 0.95])
            })
            .collect();
        let stick = if live { hands.iter().sum::<f32>() / hands.len().max(1) as f32 } else { 0.0 };
        s.wait[who] -= dt;
        let go = live && if table.bot(who) {
            // Suelta cuando lo ve centrado, con más o menos ojo.
            let near = k.ready.is_some_and(|x| (x - k.tray).abs() < by_level(level, [0.75, 0.5, 0.35]));
            near && s.wait[who] <= 0.0
        } else {
            pressed.contains(&who)
        };
        if go && k.drop() {
            sfx(&mut kit.commands, Sfx::Whoosh);
            for i in &droppers {
                s.wait[*i] = by_level(level, [0.75, 0.45, 0.2]) + 0.4 * rand::random::<f32>();
            }
        }
        let kind = k.count.saturating_sub(1);
        let shown = k.falling.map(|f| f.0);
        let top = TRAY + k.layers.len() as f32 * STEP;
        match k.step(stick, t, dt) {
            News::Landed(off) => {
                let slot = k.layers.len() - 1;
                let e = kit.toy(topping(kind), xyz(k.layers[slot], TRAY + slot as f32 * STEP, 0.0));
                kit.adopt(s.trays[team], &[e]);
                let at = Vec3::new(center(team) + k.tray, top + 0.4, 0.4);
                let perfect = off.abs() < CATCH * 0.3;
                pop_text(&mut kit, at, if perfect { "¡Perfecto!" } else { "¡Bien!" }, if perfect { 32.0 } else { 24.0 }, if perfect { GOLD } else { MINT }, 0.7);
                burst(&mut kit, at, hex(0xfff2d0), 6, 0.07, 1.5);
                sfx(&mut kit.commands, if perfect { Sfx::Good } else { Sfx::Pop });
            }
            News::Missed => {
                let x = center(team) + shown.unwrap_or(0.0);
                let e = kit.toy(topping(kind), xyz(x, 0.9, 0.6));
                kit.commands.entity(e).insert((Debris { velocity: Vec3::new(rand::random_range(-1.0..1.0), 1.5, 1.8), spin: Vec3::new(3.0, 0.0, 2.0), floor: Some(0.06) }, Ttl(3.0)));
                loose(&mut kit, e);
                sfx(&mut kit.commands, Sfx::Bad);
                for i in &all {
                    jolt(&mut kit, *i);
                }
            }
            News::Nothing => {}
        }
        // Ingrediente en la cinta o cayendo.
        let k = &s.side[team];
        let next = if k.falling.is_some() { kind } else { k.count };
        if let Ok(mut p) = tf.get_mut(s.loads[team]) {
            let top = TRAY + k.layers.len() as f32 * STEP;
            *p = match (k.falling, k.ready) {
                (Some((x, age)), _) => xyz(center(team) + x, BELT + (top - BELT) * (age / FALL).powi(2), 0.0),
                (None, Some(x)) if live => xyz(center(team) + x, BELT, 0.0).with_rotation(Quat::from_rotation_z(0.08 * (t * 5.0).sin())),
                _ => Transform::from_scale(HIDDEN),
            };
        }
        if go || k.pause > 0.0 && k.pause - dt * 1.5 <= 0.0 {
            // Cambia el dibujo al ingrediente que toca.
            let mesh = kit.cached_kind("ingrediente", next % 5, || topping(next));
            kit.commands.entity(s.loads[team]).insert(Mesh3d(mesh));
        }
        if let Ok(mut p) = tf.get_mut(s.trays[team]) {
            p.translation.x = center(team) + k.tray;
            p.rotation = Quat::from_rotation_z((-k.vel * 0.008 * (1.0 + k.layers.len() as f32 * 0.06)).clamp(-0.09, 0.09));
        }
    }
    let h = [s.side[0].height, s.side[1].height];
    let winner = (h[0] != h[1]).then_some((h[1] > h[0]) as usize);
    // Espera a lo último que cae antes de medir.
    if !live && s.ended.is_none() && s.side.iter().all(|k| k.falling.is_none()) {
        s.ended = Some(t);
        sfx(&mut kit.commands, Sfx::Fanfare);
        for team in 0..2 {
            if winner.is_none_or(|w| w == team) {
                hooray(&mut kit, Vec3::new(center(team), 3.5, 0.5));
            }
        }
    }
    for (a, mut p, mut anim) in &mut actors {
        let i = a.0;
        let team = s.teams.side(i);
        let k = &s.side[team];
        let was = p.translation.x;
        p.translation = stand_at(&s.teams, i, k.tray);
        let mover = moves_tray(&s.teams, i);
        p.rotation = Quat::from_rotation_y(if mover { 0.0 } else { std::f32::consts::PI * 0.82 * (1.0 - 2.0 * (team == 1) as i32 as f32) });
        anim.play(if s.ended.is_some() {
            p.rotation = Quat::IDENTITY;
            if winner.is_none_or(|w| w == team) { Anim::Party } else { Anim::Sad }
        } else if mover {
            if (p.translation.x - was).abs() > 0.02 { Anim::Run } else { Anim::Carry }
        } else if k.falling.is_some() {
            Anim::Slam
        } else {
            Anim::LookUp
        });
    }
    let tall = s.side.iter().map(|k| k.layers.len()).max().unwrap_or(0) as f32 * STEP;
    let up = (tall - 2.4).max(0.0) * 0.5;
    table.rig.speed = 1.5;
    table.rig.aim(Vec3::new(0.0, 4.6 + up, 13.0 + up), Vec3::new(0.0, 3.0 + up * 0.6, 0.0), 0.62);
    table.clock(match s.ended {
        Some(_) => winner.map_or("¡Empate!".into(), |w| format!("¡Gana el equipo {}!", TEAM_NAME[w].to_lowercase())),
        None => format!("{}", (SECONDS - t).max(0.0).ceil()),
    });
    for i in 0..n {
        let team = s.teams.side(i);
        table.score(i, format!("{} cm", h[team].round()));
        let (mover, dropper) = (moves_tray(&s.teams, i), drops(&s.teams, i));
        let mine = now_dropper[team] == i && s.side[team].ready.is_some();
        match (mover, dropper) {
            (true, true) => table.joystick(i, "Coloca la bandeja y suelta el ingrediente", live, Some(("¡SUELTA!", mine))),
            (true, false) => table.joystick(i, "¡Pon la bandeja debajo!", live, None),
            _ => table.pad(i, if now_dropper[team] == i { "¡Suéltalo sobre la bandeja!" } else { "Ahora suelta tu compañero…" }, live && mine, Pad::Mash { label: "¡SUELTA!".into() }),
        }
    }
    if s.ended.is_some_and(|e| t > e + 2.4) {
        (0..n).for_each(|i| table.record(i, h[s.teams.side(i)].round()));
        table.run.finish(s.teams.outcomes(winner, h.map(|h| format!("{} cm", h.round()))));
    }
}

pub fn miniature(kit: &mut Kit, kids: &mut Vec<Entity>) -> (Vec3, Vec3, f32, Color) {
    kids.extend(scenery(kit));
    for team in 0..2usize {
        let t = kit.toy(tray(TEAM[team]), xyz([-1.9, 2.1][team], 0.0, 1.4));
        for k in 0..[13usize, 8][team] {
            let e = kit.toy(topping(k), xyz(0.12 * (k as f32 * 1.7).sin(), TRAY + k as f32 * STEP, 0.0));
            kit.adopt(t, &[e]);
        }
        kids.push(t);
        kids.push(kit.avatar_playing(&dressed(team, [0, 5][team]), put([-3.5, 3.7][team], 0.0, 1.8, [0.5, -0.5][team], 1.15), [Anim::Cheer, Anim::LookUp][team], team as f32));
    }
    kids.push(kit.toy(topping(4), xyz(-1.75, 4.1, 1.4).with_rotation(Quat::from_rotation_z(0.2))));
    (Vec3::new(0.0, 3.0, 9.4), Vec3::new(0.0, 2.2, 0.0), 0.62, hex(0xf2a86a))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn centered_toppings_grow_the_tower() {
        assert_eq!(gain(0.0), Some(CM));
        assert!(gain(0.7).unwrap() < gain(0.4).unwrap() && gain(CATCH + 0.05).is_none());
        let mut k = Kitchen::new(1.0, 0.0);
        k.ready = Some(0.1);
        assert!(k.drop() && !k.drop(), "de uno en uno");
        let mut t = 0.0;
        while k.falling.is_some() {
            k.step(0.0, t, 0.02);
            t += 0.02;
        }
        assert!((0.5..0.62).contains(&t) && k.height == CM && k.layers.len() == 1);
        // Si la bandeja se va, al suelo.
        k.tray = -2.0;
        k.falling = Some((1.5, 0.0));
        let missed = (0..40).any(|_| k.step(-1.0, t, 0.02) == News::Missed);
        assert!(missed && k.height == CM);
    }

    #[test]
    fn every_team_has_someone_for_each_job() {
        for n in 2..=8 {
            for seed in 0..8 {
                let teams = Teams::new(n, seed);
                for side in 0..2 {
                    let m = teams.members(side);
                    assert!(m.iter().any(|i| moves_tray(&teams, *i)) && m.iter().any(|i| drops(&teams, *i)));
                    assert!(m.iter().all(|i| moves_tray(&teams, *i) || drops(&teams, *i)), "nadie se queda mirando");
                }
            }
        }
    }
}
