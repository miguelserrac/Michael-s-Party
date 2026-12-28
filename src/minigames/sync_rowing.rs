//! Remo sincronizado: dos canoas, un río turquesa y mucho que ponerse de acuerdo.

use super::decor::*;
use super::shared::*;
use super::table::*;
use super::*;
use crate::avatar::{Anim, AvatarAnim};
use crate::booth::dressed;
use crate::network::Pad;
use crate::props;
use crate::textures::Tex;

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
        let a = (v - 0.5) * std::f32::consts::PI;
        Vec3::new(a.sin() * w, 0.42 + 0.35 * k.powi(3) - a.cos() * (0.42 - inner), z)
    };
    g.tex(Tex::Wood).surface(26, 12, false, |u, v| hull(0.0)(1.0 - u, v), move |p, _| if p.y > 0.3 { c } else { OAK });
    g.surface(26, 12, false, hull(0.07), |_, _| darken(OAK, 0.18));
    for z in [-1.1f32, -0.1, 0.9] {
        g.tex(Tex::Wood).rounded_box(Vec3::new(0.0, 0.3, z), Vec3::new(0.52, 0.04, 0.14), 0.02, WALNUT);
    }
    for s in [-1.0f32, 1.0] {
        g.append(&star(0.2, CREAM), Transform::from_xyz(s * 0.56, 0.45, -1.35).with_rotation(Quat::from_rotation_y(s * 1.35)));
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

fn scenery(kit: &mut Kit) -> Vec<Entity> {
    let mut g = Geo::new();
    let end = -LENGTH - 26.0;
    // Orillas de arena y hierba, algo onduladas, y la mediana de rocas.
    for s in [-1.0f32, 1.0] {
        g.tex(Tex::Grass).surface(110, 10, false, |u, v| {
            let z = 16.0 + (end - 16.0) * if s > 0.0 { 1.0 - u } else { u };
            let edge = 5.0 + 0.35 * (z * 0.31).sin() + 0.22 * (z * 0.83).cos();
            let d = v * v * 34.0;
            Vec3::new(s * (edge + d), -0.55 + 1.05 * (d / 1.8).min(1.0) + 0.06 * d + 0.35 * (z * 0.2 + d * 0.4).sin() * (d / 5.0).min(1.0), z)
        }, |p, _| if p.y < 0.12 { hex(0xe9cf92) } else { mix(hex(0x74c455), hex(0x9bd968), 0.5 + 0.5 * (p.z * 0.3 + p.x).sin()) });
    }
    for k in 0..58usize {
        let z = 6.0 - k as f32 * 1.75;
        g.append(&props::rock(mix(hex(0x9a9484), hex(0xc4bca8), dice(k)), k as f32), put(0.18 * (k as f32 * 1.9).sin(), -0.42, z, k as f32, 0.4 + 0.28 * dice(k + 7)));
        if k % 5 == 2 {
            g.tex(Tex::Plain).cylinder(Vec3::new(0.0, -0.1, z + 0.85), 0.17, 0.5, 0.05, if k % 2 == 0 { TEAM[0] } else { TEAM[1] }).ball(Vec3::new(0.0, 0.46, z + 0.85), 0.14, Color::WHITE);
        }
    }
    for k in 0..64usize {
        let s = if k % 2 == 0 { -1.0f32 } else { 1.0 };
        let z = 8.0 - k as f32 * 1.75;
        let x = s * (7.2 + 8.0 * dice(k));
        let y = 0.55 + 0.06 * (x.abs() - 5.0);
        if k % 5 == 0 {
            g.append(&props::pine(hex(0x3f9a5a), k as f32), put(x, y, z, k as f32, 1.9 + 0.8 * dice(k + 3)));
        } else {
            g.append(&props::tree(mix(hex(0x4cae4c), hex(0xa2d658), dice(k + 9)), k as f32), put(x, y, z, k as f32, 1.5 + 0.8 * dice(k + 3)));
        }
        if k % 3 == 0 {
            g.append(&props::rock(hex(0xb5ac98), k as f32), put(s * 5.2, -0.25, z + 0.8, k as f32, 0.6 + 0.4 * dice(k)));
        }
        // Juncos.
        for j in 0..4 {
            let at = Vec3::new(s * (4.95 + 0.25 * dice(k + j)), -0.45, z + 0.3 * j as f32);
            g.tex(Tex::Leaf).capsule(at, at + Vec3::new(0.05 * j as f32, 0.9 + 0.4 * dice(k * 3 + j), 0.0), 0.03, 0.015, hex(0x5a9a44));
        }
    }
    // Puentes de troncos y marcas cada 20 metros.
    for z in [-22.0f32, -52.0] {
        for k in 0..22 {
            let x = -6.0 + k as f32 * 0.57;
            let y = 3.4 + 0.9 * (1.0 - (x / 6.2).powi(2));
            g.tex(Tex::Wood).block(Vec3::new(x, y, z), Vec3::new(0.25, 0.08, 1.1), mix(OAK, WALNUT, dice(k)));
            for s in [-1.0f32, 1.0] {
                if k % 3 == 0 {
                    g.capsule(Vec3::new(x, y, z + s), Vec3::new(x, y + 0.9, z + s), 0.06, 0.06, WALNUT);
                }
            }
        }
        for s in [-1.0f32, 1.0] {
            let rail: Vec<Vec3> = (0..=16).map(|k| { let x = -6.0 + k as f32 * 0.75; Vec3::new(x, 4.25 + 0.9 * (1.0 - (x / 6.2).powi(2)), z + s) }).collect();
            g.tex(Tex::Wood).tube(&rail, 0.06, WALNUT);
        }
        for s in [-1.0f32, 1.0] {
            g.tex(Tex::Masonry).rounded_box(Vec3::new(s * 6.1, 1.6, z), Vec3::new(0.6, 1.9, 1.3), 0.1, hex(0xcfc6b4));
        }
    }
    let mut kids = vec![];
    g.append(&finish_arch(11.0, 5.0), xyz(0.0, -0.3, -LENGTH));
    checkers(&mut g, Vec3::new(0.0, 4.9, -LENGTH + 0.3), 12, 2, 0.5);
    for s in [-1.0f32, 1.0] {
        g.append(&stand(6.0, 3, 21), put(s * 9.6, 0.7, -LENGTH - 1.0, -s * 1.2, 1.0));
        g.append(&stand(6.0, 3, 91), put(s * 9.2, 0.7, -3.0, -s * 1.3, 1.0));
        bunting(&mut g, Vec3::new(s * 6.0, 3.2, 1.0), Vec3::new(s * 6.0, 3.2, -14.0), 0.7);
    }
    hills(&mut g, Tex::Grass, 0.0, end - 8.0, hex(0x6fba62));
    kids.push(kit.toy(g, Transform::IDENTITY));
    let mut w = Geo::new();
    w.tex(Tex::Water).surface(24, 90, false, |u, v| Vec3::new((u * 2.0 - 1.0) * 6.6, -0.12, 18.0 + (end - 18.0) * v), |_, _| Color::WHITE);
    w.weigh(|p, _| Vec4::new((0.62 - 0.075 * p.x.abs()).clamp(0.12, 1.0), 0.0, 0.0, 1.0));
    let sea = kit.mats.sea.clone();
    kids.push(kit.geo(w, &sea, Transform::IDENTITY));
    kids.extend(crate::sky::spawn(kit, hex(0xe0f6ff), hex(0x3fb0f2)));
    kids
}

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
    Vec3::new(x, 0.02, z)
}

fn setup(mut kit: Kit, session: Res<Session>, run: Res<Run>, mut rig: ResMut<CameraRig>) {
    let root = scene_root(&mut kit);
    let n = session.len();
    let teams = run.teams(n);
    let mut kids = scenery(&mut kit);
    let hulls = [0usize, 1].map(|s| kit.toy(canoe(TEAM[s]), xyz(lane(s), 0.0, 0.0)));
    kids.extend(hulls);
    let mut oars = vec![];
    for i in 0..n {
        let side = teams.side(i);
        let p = seat(&teams, i);
        let e = player(&mut kit, &session, i, put(p.x, p.y, p.z, std::f32::consts::PI, 0.78), Anim::Sit);
        let tag = crate::ui::world::tag(&mut kit.commands, crate::ui::world::WorldLabel::over(e, 1.9), session.name(i), if n > 5 { 16.0 } else { 20.0 }, TEAM[side], Color::WHITE);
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
    rig.cut_to(Vec3::new(0.0, 5.4, 9.4), Vec3::new(0.0, 0.3, -4.5), 0.66);
    kit.commands.insert_resource(River { teams, canoes: default(), hulls, oars, last: vec![[-9.0; 2]; n], beat: [0.4, 0.4], late: vec![0.0; n], done: [None; 2], ended: None });
}

/// Remo del lado `s` en el momento `q` de la palada (0 en reposo, de 0 a 1 remando).
fn oar_pose(seat: Vec3, s: usize, q: f32) -> Transform {
    let way = s as f32 * 2.0 - 1.0;
    let swing = (q * std::f32::consts::TAU).sin();
    let lift = (q * std::f32::consts::TAU).cos() * 0.16 * (q > 0.0) as i32 as f32;
    Transform::from_translation(seat + Vec3::new(way * 0.32, 0.72 + lift, -0.3))
        .with_rotation(Quat::from_rotation_y(if s == 0 { std::f32::consts::PI } else { 0.0 } + way * 0.7 * swing) * Quat::from_rotation_z(0.0))
}

fn play(mut kit: Kit, mut table: Table, mut s: ResMut<River>, mut actors: Query<(&Actor, &mut AvatarAnim)>, mut tf: Query<&mut Transform, Without<Actor>>) {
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
            p.rotation = Quat::from_rotation_y(-c.turn) * Quat::from_rotation_z(0.03 * (t * 1.7 + team as f32).sin());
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
    for (a, mut anim) in &mut actors {
        let team = s.teams.side(a.0);
        let rowing = t - s.last[a.0][0].max(s.last[a.0][1]) < 0.35;
        anim.play(if s.ended.is_some() {
            if winner.is_none_or(|w| w == team) { Anim::Cheer } else { Anim::Sad }
        } else if rowing {
            Anim::Pump
        } else {
            Anim::Sit
        });
    }
    // La cámara va con la cabeza, sin perder de vista a la otra.
    let focus = (first * 0.65 + second * 0.35).max(first - 5.5);
    table.rig.speed = 4.0;
    table.rig.aim(Vec3::new(0.0, 5.4, 9.4 - focus), Vec3::new(0.0, 0.3, -4.5 - focus), 0.66);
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
        let hull = kit.toy(canoe(TEAM[team]), put([-1.9, 2.2][team], -0.1, [1.2, -0.6][team], [2.9, 3.4][team], 1.0));
        kids.push(hull);
        for k in 0..2usize {
            let at = Vec3::new(0.0, 0.05, [-0.55, 0.5][k]);
            let a = kit.avatar_playing(&dressed(k + team * 2, [0, 5, 1, 6][k + team * 2]), put(0.0, 0.05, at.z, std::f32::consts::PI, 0.85), Anim::Pump, (k + team) as f32);
            let o = kit.toy(paddle(TEAM[team]), oar_pose(at, k, 0.2));
            kit.adopt(hull, &[a, o]);
        }
    }
    (Vec3::new(0.4, 3.2, 8.6), Vec3::new(0.0, 0.8, -0.6), 0.6, hex(0x4fc8dc))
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
