//! ¡No mires!: uno señala, el otro gira la cabeza y tres corazones lo pagan.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use super::decor::*;
use super::shared::*;
use super::table::*;
use super::*;
use crate::avatar::{Anim, AvatarAnim};
use crate::booth::dressed;
use crate::network::Pad;
use crate::textures::Tex;

const HEARTS: usize = 3;
/// Lo que hay para elegir: cada vez menos.
const CHOOSE: f32 = 4.0;
const DRUM: f32 = 0.7;
const SHOW: f32 = 1.7;
/// Turnos como mucho: después, decide quien tenga más corazones.
const TURNS: u32 = 16;

pub const WAYS: [&str; 4] = ["arriba", "abajo", "a la izquierda", "a la derecha"];

#[derive(Clone, Debug, PartialEq)]
struct Face {
    lives: [usize; 2],
    /// Quién señala ahora.
    attacker: usize,
    turn: u32,
}

impl Face {
    fn new(first: usize) -> Self {
        Self { lives: [HEARTS; 2], attacker: first, turn: 0 }
    }

    /// Resuelve un turno: si coinciden, el que mira pierde una vida. Siempre cambian los papeles.
    fn play(&mut self, point: u8, look: u8) -> bool {
        let caught = point == look;
        let defender = 1 - self.attacker;
        if caught {
            self.lives[defender] = self.lives[defender].saturating_sub(1);
        }
        self.attacker = defender;
        self.turn += 1;
        caught
    }

    /// `Some(None)` es un empate. Al llegar al tope se mira quién conserva más.
    fn over(&self) -> Option<Option<usize>> {
        let [a, b] = self.lives;
        (a == 0 || b == 0 || self.turn >= TURNS).then(|| (a != b).then_some((b > a) as usize))
    }
}

/// La CPU recuerda lo último que hizo el rival y, según el nivel, le lee o le esquiva.
fn guess(level: Difficulty, attack: bool, past: &[u8], dice: impl Fn() -> f32) -> u8 {
    let any = (dice() * 4.0) as u8 % 4;
    let wise = by_level(level, [0.0, 0.25, 0.45]);
    let Some(last) = past.last().filter(|_| dice() < wise) else { return any };
    let count = |k: u8| past.iter().rev().take(5).filter(|p| **p == k).count();
    let usual = (0..4u8).max_by_key(|k| count(*k)).unwrap_or(*last);
    if attack { usual } else { (usual + 1 + (dice() * 3.0) as u8 % 3) % 4 }
}

enum Stage {
    Choose,
    Drum,
    Show { caught: bool, attacker: usize },
    End(Option<usize>),
}

#[derive(Resource)]
struct Set {
    pair: [usize; 2],
    face: Face,
    stage: Stage,
    since: f32,
    pick: [Option<u8>; 2],
    due: [f32; 2],
    /// Lo que ha señalado y mirado cada uno.
    pointed: [Vec<u8>; 2],
    looked: [Vec<u8>; 2],
    hearts: [Vec<Entity>; 2],
    boards: [Entity; 4],
}

pub fn plugin(app: &mut App) {
    install(app, MinigameId::DontLook, setup, play);
}

/// Flecha gorda hacia arriba, abajo, izquierda o derecha.
fn arrow(way: usize, c: Color) -> Geo {
    let mut g = Geo::new();
    let shape = [(0.0, 0.62), (0.56, 0.06), (0.22, 0.06), (0.22, -0.58), (-0.22, -0.58), (-0.22, 0.06), (-0.56, 0.06)].map(|(x, y)| Vec2::new(x, y));
    let turn = [0.0, PI, FRAC_PI_2, -FRAC_PI_2][way];
    g.tex(Tex::Wood).rounded_box(Vec3::ZERO, Vec3::new(0.86, 0.86, 0.1), 0.09, c);
    g.tex(Tex::Plain).prism(&shape, 0.12, Transform::from_xyz(0.0, 0.0, 0.1).with_rotation(Quat::from_rotation_z(turn)), Color::WHITE);
    g
}

/// Centro del tablero de las flechas.
const BOARD: Vec3 = Vec3::new(0.0, 2.75, -4.7);
/// Tamaño de los corazones y dónde flotan.
const HEART: f32 = 0.36;

fn scenery(kit: &mut Kit) -> Vec<Entity> {
    let set = kit.scenery("dont_look", 0, || {
        let mut g = Geo::new();
        // Suelo de plató a rayas, con dos tarimas.
        for k in 0..22usize {
            g.tex(Tex::Parquet).block(Vec3::new(-12.6 + 1.2 * k as f32, -0.1, 0.0), Vec3::new(0.6, 0.1, 9.0), [hex(0xffd1e6), hex(0xffe6f1)][k % 2]);
        }
        for (k, c) in [(0usize, SKY), (1, PINK)] {
            let x = k as f32 * 4.4 - 2.2;
            g.tex(Tex::Wood).cylinder(Vec3::new(x, 0.0, 0.0), 1.5, 0.22, 0.06, c).cylinder(Vec3::new(x, 0.2, 0.0), 1.28, 0.1, 0.04, CREAM);
            for j in 0..20 {
                let a = j as f32 / 20.0 * TAU;
                g.tex(Tex::Lamp).ball(Vec3::new(x + a.cos() * 1.5, 0.12, a.sin() * 1.5), 0.06, hex(0xfff0b0));
            }
        }
        // Fondo pop: rayos, círculos y puntos.
        g.tex(Tex::Plain).block(Vec3::new(0.0, 5.0, -6.3), Vec3::new(14.0, 5.6, 0.1), hex(0x7fd8f0));
        for k in 0..18 {
            let (a, b) = (k as f32 / 18.0 * TAU, (k as f32 + 0.5) / 18.0 * TAU);
            g.prism(&[Vec2::ZERO, Vec2::new(a.cos(), a.sin()) * 17.0, Vec2::new(b.cos(), b.sin()) * 17.0], 0.04, xyz(0.0, 3.4, -6.12), hex(0xa8e8f8));
        }
        for (x, y, r, c) in [(-10.4f32, 6.9f32, 1.0f32, GOLD), (10.4, 6.9, 1.0, hex(0xb48cff)), (-10.6, 2.0, 1.1, hex(0xb48cff)), (10.9, 1.7, 0.8, GOLD)] {
            g.tex(Tex::Plain).cylinder_z(Vec3::new(x, y, -5.95), r, 0.08, c).cylinder_z(Vec3::new(x, y, -5.86), r * 0.62, 0.06, lighten(c, 0.45));
        }
        // Tablero redondo de las flechas, con su corona de bombillas.
        g.tex(Tex::Velvet).cylinder_z(BOARD + Vec3::Z * -0.6, 2.75, 0.16, hex(0xff5f9e)).cylinder_z(BOARD + Vec3::Z * -0.5, 2.4, 0.12, hex(0x5a3a9c)).cylinder_z(BOARD + Vec3::Z * -0.4, 0.5, 0.1, hex(0xffd84a));
        for k in 0..28 {
            let a = k as f32 / 28.0 * TAU;
            g.tex(Tex::Lamp).ball(BOARD + Vec3::new(a.cos() * 2.57, a.sin() * 2.57, -0.4), 0.09, if k % 2 == 0 { hex(0xfff0b0) } else { hex(0xff9ad0) });
        }
        for s in [-1.0f32, 1.0] {
            g.append(&curtain(3.0, 9.0, hex(0xff6fae)), put(s * 11.6, -0.2, -4.8, -s * 0.5, 1.0));
            // Altavoces, plantas de goma y taburetes.
            for y in [0.75f32, 2.2] {
                g.tex(Tex::Wood).rounded_box(Vec3::new(s * 8.2, y, -4.4), Vec3::new(0.7, 0.72, 0.6), 0.1, hex(0x5a3a9c));
                g.tex(Tex::Plain).cylinder_z(Vec3::new(s * 8.2, y, -3.78), 0.48, 0.06, CREAM).cylinder_z(Vec3::new(s * 8.2, y, -3.72), 0.33, 0.05, if s < 0.0 { SKY } else { PINK });
            }
            g.append(&stand(4.4, 2, 9 + (s > 0.0) as usize * 40), put(s * 9.8, 0.0, 0.6, -s * 1.25, 1.0));
            string_lights(&mut g, Vec3::new(s * 11.0, 7.4, -4.6), Vec3::new(0.0, 8.2, -5.2), 0.9);
        }
        // Dos ojos descomunales que no paran de mirar a otro lado.
        for s in [-1.0f32, 1.0] {
            let at = Vec3::new(s * 6.3, 4.8, -5.6);
            g.tex(Tex::Plain).ellipsoid(at, Vec3::new(1.62, 1.72, 0.3), hex(0x4a3488)).ellipsoid(at + Vec3::Z * 0.08, Vec3::new(1.45, 1.55, 0.32), Color::WHITE);
            g.tex(Tex::Velvet).tube_tapered(&[at + Vec3::new(-s * 1.35, 1.7, 0.2), at + Vec3::new(0.0, 2.25, 0.25), at + Vec3::new(s * 1.45, 1.85, 0.2)], |q| 0.1 + 0.14 * (q * PI).sin(), hex(0x4a3488));
            for k in 0..3 {
                let a = 0.6 + 0.38 * k as f32;
                let d = Vec3::new(s * a.cos(), a.sin(), 0.0);
                g.tex(Tex::Plain).capsule(at + d * 1.6, at + d * 2.02, 0.07, 0.03, hex(0x4a3488));
            }
        }
        // Micrófonos de concurso y cojines en primer plano.
        for s in [-1.0f32, 1.0] {
            let at = Vec3::new(s * 4.7, 0.0, 2.7);
            g.tex(Tex::Velvet).cylinder(at, 0.62, 0.42, 0.14, if s < 0.0 { SKY } else { PINK }).cylinder(at + Vec3::Y * 0.4, 0.5, 0.26, 0.12, GOLD);
            for k in 0..6 {
                let a = k as f32 / 6.0 * TAU;
                g.tex(Tex::Lamp).ball(at + Vec3::new(a.cos() * 0.6, 0.22, a.sin() * 0.6), 0.06, hex(0xfff0b0));
            }
        }
        g
    });
    let mut kids = vec![set];
    for s in [-1.0f32, 1.0] {
        // La pupila cuelga de un eje hundido en la pared: al girar, recorre el ojo.
        let pivot = kit.root(xyz(s * 6.3, 4.8, -5.25));
        kit.commands.entity(pivot).insert(Sway { base: Quat::from_rotation_z(0.4 * s), axis: Vec3::Z, amp: 2.6, speed: 0.9, phase: 0.0 });
        let mut p = Geo::new();
        p.tex(Tex::Plain).ellipsoid(Vec3::ZERO, Vec3::new(0.82, 0.82, 0.12), if s < 0.0 { hex(0x2fb0e8) } else { hex(0x35c08a) }).ellipsoid(Vec3::Z * 0.07, Vec3::new(0.48, 0.48, 0.09), COAL).ball(Vec3::new(0.2, 0.24, 0.13), 0.13, Color::WHITE);
        let e = kit.toy(p, xyz(0.0, 0.52, 0.0));
        kit.adopt(pivot, &[e]);
        kids.push(pivot);
        for k in 0..4usize {
            let at = Vec3::new(s * (7.2 + 0.5 * k as f32), 1.9 + 0.7 * dice(k + 3), -3.6 + 0.3 * k as f32);
            let e = kit.toy(balloon(PLAYER_COLORS[(k * 3 + (s > 0.0) as usize) % 8]), Transform::from_translation(at).with_scale(Vec3::splat(0.72)));
            kit.commands.entity(e).insert(Bob { base: at, amp: 0.14, speed: 1.2 + 0.2 * k as f32, phase: k as f32 * 1.5 + s });
            kids.push(e);
        }
    }
    kids.extend(flurry(kit, 34, hex(0xfff0a8), Vec3::new(8.0, 6.0, 4.0), 0.25, 0.035));
    let m = light_material(kit);
    for (k, x) in row(4, 3.4).into_iter().enumerate() {
        let c = [SKY, GOLD, PINK, MINT][k];
        kids.push(kit.toy(spotlight(c), xyz(x, 7.9, -3.6)));
        let e = kit.geo(beam(darken(c, 0.6), 7.0, 1.0), &m, xyz(x, 7.7, -3.6));
        kit.commands.entity(e).insert((NotShadowCaster, Sway { base: Quat::from_rotation_x(-0.32), axis: Vec3::Z, amp: 0.3, speed: 0.8, phase: k as f32 * 1.7 }));
        kids.push(e);
    }
    kids.push(crate::sky::dome(kit, hex(0xffd7ea), hex(0xb48cff)));
    kids
}

fn setup(mut kit: Kit, session: Res<Session>, run: Res<Run>, mut rig: ResMut<CameraRig>) {
    let root = scene_root(&mut kit);
    let pair = run.duelists();
    let mut kids = scenery(&mut kit);
    for (k, i) in pair.into_iter().enumerate() {
        let s = k as f32 * 2.0 - 1.0;
        let e = player(&mut kit, &session, i, put(s * 2.2, 0.3, 0.0, -s * 0.42, 1.5), Anim::Idle);
        name_over(&mut kit, e, i, &session, 2.95);
        kids.push(e);
    }
    kids.extend(audience(&mut kit, &session, pair, |k| {
        let s = if k % 2 == 0 { -1.0 } else { 1.0 };
        put(s * (4.75 + 0.7 * (k / 2) as f32), 0.0, -1.4 - 0.9 * (k / 2) as f32, -s * 0.5, 0.95)
    }));
    let hearts = [0usize, 1].map(|k| hearts(&mut kit, HEARTS, Vec3::new(k as f32 * 4.4 - 2.2, 3.75, 0.0), HEART, TEAM[0]));
    // Panel con las cuatro flechas entre los dos: se enciende la que ha señalado.
    let boards = [0usize, 1, 2, 3].map(|k| {
        let at = BOARD + [Vec3::Y * 1.42, Vec3::Y * -1.42, Vec3::X * -1.42, Vec3::X * 1.42][k];
        kit.toy(arrow(k, four(k)), Transform::from_translation(at))
    });
    kids.extend(hearts.iter().flatten());
    kids.extend(boards);
    kit.adopt(root, &kids);
    rig.cut_to(Vec3::new(0.0, 2.7, 9.6), Vec3::new(0.0, 2.2, 0.0), 0.6);
    // De un ojo al otro y, de golpe, los dos duelistas frente a frente.
    opening(&mut kit, &rig, vec![(Vec3::new(-4.0, 4.4, 0.6), Vec3::new(-5.4, 4.5, -5.6), 0.62), (Vec3::new(3.6, 3.4, 3.4), Vec3::new(4.6, 4.2, -5.6), 0.66)], 0.02);
    let mut s = Set { pair, face: Face::new(rand::random_range(0..2)), stage: Stage::Choose, since: 0.0, pick: [None; 2], due: [0.0; 2], pointed: default(), looked: default(), hearts, boards };
    s.plan(0.0);
    kit.commands.insert_resource(s);
}

impl Set {
    /// Turno nuevo: nada de lo elegido antes se queda puesto.
    fn plan(&mut self, t: f32) {
        self.stage = Stage::Choose;
        self.since = t;
        self.pick = [None; 2];
        self.due = [0, 1].map(|_| t + 0.7 + 0.9 * rand::random::<f32>());
    }

    fn time(&self) -> f32 {
        (CHOOSE - 0.18 * self.face.turn as f32).max(2.4)
    }
}

fn play(mut kit: Kit, mut table: Table, mut s: ResMut<Set>, mut actors: Query<(&Actor, &mut AvatarAnim)>, mut tf: Query<&mut Transform, Without<Actor>>) {
    let s = &mut *s;
    let (n, t, dt, level) = (table.n(), table.t(), table.dt(), table.level());
    let age = t - s.since;
    let mut finish = None;
    match s.stage {
        Stage::Choose => {
            for (i, key) in table.picked() {
                if let Some(k) = s.pair.iter().position(|p| *p == i).filter(|_| key < 4) {
                    s.pick[k].get_or_insert(key);
                }
            }
            let att = s.face.attacker;
            for k in 0..2 {
                if s.pick[k].is_none() && (age > s.time() || table.bot(s.pair[k]) && t > s.due[k]) {
                    let wise = if table.bot(s.pair[k]) { level } else { Difficulty::Easy };
                    let past = if k == att { &s.looked[1 - k] } else { &s.pointed[1 - k] };
                    s.pick[k] = Some(guess(wise, k == att, past, rand::random));
                }
            }
            if s.pick.iter().all(Option::is_some) && age > 1.0 {
                s.stage = Stage::Drum;
                s.since = t;
                sfx(&mut kit.commands, Sfx::Tick);
                shout(&mut kit.commands, "¡No mires…!", hex(0x7a4fd8), DRUM);
            }
        }
        Stage::Drum if age > DRUM => {
            let attacker = s.face.attacker;
            let (a, d) = (s.pick[attacker].unwrap_or(0), s.pick[1 - attacker].unwrap_or(0));
            s.pointed[attacker].push(a);
            s.looked[1 - attacker].push(d);
            let caught = s.face.play(a, d);
            let who = 1 - attacker;
            let x = who as f32 * 4.4 - 2.2;
            if caught {
                sfx(&mut kit.commands, Sfx::Bonk);
                shout(&mut kit.commands, "¡Pillado!", TEAM[0], 1.0);
                jolt(&mut kit, s.pair[who]);
                table.rig.shake = 0.2;
                let left = s.face.lives[who];
                if let Some(Ok(mut h)) = s.hearts[who].get(left).map(|e| tf.get_mut(*e)) {
                    let at = h.translation;
                    h.scale = HIDDEN;
                    burst(&mut kit, at, TEAM[0], 18, 0.12, 3.0);
                }
            } else {
                sfx(&mut kit.commands, Sfx::Good);
                pop_text(&mut kit, Vec3::new(x, 3.7, 0.8), "¡Se escapa!", 36.0, hex(0x1fa87c), 1.1);
            }
            s.stage = Stage::Show { caught, attacker };
            s.since = t;
        }
        Stage::Show { .. } if age > SHOW => match s.face.over() {
            Some(w) => {
                s.stage = Stage::End(w);
                s.since = t;
                sfx(&mut kit.commands, Sfx::Fanfare);
                if let Some(w) = w {
                    hooray(&mut kit, Vec3::new(w as f32 * 4.4 - 2.2, 3.2, 0.6));
                    close_up(&mut table.rig, Vec3::new(w as f32 * 4.4 - 2.2, 1.9, 0.0), 6.4);
                }
            }
            None => s.plan(t),
        },
        Stage::End(w) if age > 2.4 => finish = Some(w),
        _ => {}
    }
    let attacker = match s.stage { Stage::Show { attacker, .. } => attacker, _ => s.face.attacker };
    let shown = matches!(s.stage, Stage::Show { .. }).then(|| s.pick[attacker]).flatten();
    for (k, e) in s.boards.iter().enumerate() {
        if let Ok(mut p) = tf.get_mut(*e) {
            let goal = if shown == Some(k as u8) { 1.2 + 0.07 * (t * 12.0).sin() } else if shown.is_some() { 0.6 } else { 0.8 };
            p.scale = p.scale.lerp(Vec3::splat(goal), 1.0 - (-12.0 * dt).exp());
        }
    }
    for k in 0..2 {
        for (j, e) in s.hearts[k].iter().enumerate() {
            if j < s.face.lives[k] && let Ok(mut p) = tf.get_mut(*e) {
                p.scale = Vec3::splat(HEART * 0.62 * (1.0 + 0.07 * (t * 5.0 + j as f32).sin()));
            }
        }
    }
    for (a, mut anim) in &mut actors {
        let Some(k) = s.pair.iter().position(|p| *p == a.0) else { continue };
        anim.play(match &s.stage {
            Stage::Choose => if s.pick[k].is_some() { Anim::HoldHands } else { Anim::Think },
            Stage::Drum => Anim::HoldHands,
            Stage::Show { caught, attacker } => {
                let way = s.pick[k].unwrap_or(0);
                if k == *attacker {
                    Anim::Point(way)
                } else if *caught && age > 1.0 {
                    Anim::Shock
                } else {
                    Anim::Glance(way)
                }
            }
            Stage::End(w) => if w.is_none_or(|w| w == k) { Anim::Party } else { Anim::Sad },
        });
    }
    let name = |k: usize| table.session.name(s.pair[k]).to_string();
    let title = match &s.stage {
        Stage::Choose => format!("{} señala · {}", name(attacker), (s.time() - age).max(0.0).ceil()),
        Stage::Drum => "¡No mires…!".into(),
        Stage::Show { caught: true, .. } => "¡Ha caído!".into(),
        Stage::Show { .. } => "¡Por los pelos!".into(),
        Stage::End(Some(w)) => format!("¡Gana {}!", name(*w)),
        Stage::End(None) => "¡Empate!".into(),
    };
    table.clock(title);
    let choosing = matches!(s.stage, Stage::Choose);
    for i in 0..n {
        let Some(k) = s.pair.iter().position(|p| *p == i) else {
            table.score(i, "Animando");
            table.button(i, "¡Anima a los duelistas!", false);
            continue;
        };
        table.score(i, match s.face.lives[k] { 0 => "Sin vidas".into(), 1 => "1 vida".into(), v => format!("{v} vidas") });
        let text = match (choosing, s.pick[k], k == attacker) {
            (true, None, true) => "ATACAS: ¿hacia dónde señalas?".into(),
            (true, None, false) => "DEFIENDES: mira hacia otro lado".into(),
            (true, Some(w), _) => format!("Has elegido {}. ¡Chis!", WAYS[w as usize]),
            _ => "¡Mira la tele!".to_string(),
        };
        table.pad(i, text, choosing && s.pick[k].is_none(), Pad::Dirs { picked: s.pick[k].filter(|_| choosing) });
    }
    if let Some(w) = finish {
        for k in 0..2 {
            table.record(s.pair[k], s.face.lives[k] as f32);
        }
        let detail = s.face.lives.map(|v| match v { 0 => "Sin corazones".into(), 1 => "1 corazón".into(), v => format!("{v} corazones") });
        table.run.finish(duel(n, s.pair, w, detail));
    }
}

pub fn miniature(kit: &mut Kit, kids: &mut Vec<Entity>) -> (Vec3, Vec3, f32, Color) {
    kids.extend(scenery(kit));
    for k in 0..4 {
        let at = BOARD + [Vec3::Y * 1.42, Vec3::Y * -1.42, Vec3::X * -1.42, Vec3::X * 1.42][k];
        kids.push(kit.toy(arrow(k, four(k)), Transform::from_translation(at).with_scale(Vec3::splat(if k == 3 { 1.1 } else { 0.75 }))));
    }
    kids.push(kit.avatar_playing(&dressed(0, 1), put(-1.9, 0.3, 0.8, 0.42, 1.5), Anim::Point(3), 0.5));
    kids.push(kit.avatar_playing(&dressed(1, 6), put(1.9, 0.3, 0.8, -0.42, 1.5), Anim::Glance(2), 0.5));
    kids.extend(hearts(kit, 3, Vec3::new(-1.9, 3.95, 0.8), 0.42, TEAM[0]));
    kids.extend(hearts(kit, 2, Vec3::new(1.9, 3.95, 0.8), 0.42, TEAM[0]));
    (Vec3::new(0.0, 2.9, 8.4), Vec3::new(0.0, 2.3, 0.0), 0.6, hex(0xff8cc0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matching_costs_the_defender_a_heart_and_roles_swap() {
        let mut f = Face::new(0);
        assert!(f.play(2, 2));
        assert_eq!((f.lives, f.attacker), ([3, 2], 1));
        assert!(!f.play(2, 3), "si miran a sitios distintos no pasa nada");
        assert_eq!((f.lives, f.attacker), ([3, 2], 0));
        f.play(1, 1);
        f.play(0, 1);
        assert_eq!(f.over(), None);
        f.play(0, 0);
        assert_eq!(f.lives, [3, 0]);
        assert_eq!(f.over(), Some(Some(0)));
    }

    #[test]
    fn it_always_ends() {
        let mut f = Face::new(1);
        for _ in 0..TURNS {
            assert_eq!(f.over(), None);
            f.play(0, 1);
        }
        assert_eq!(f.over(), Some(None), "empate si nadie cae");
        f.lives = [1, 2];
        assert_eq!(f.over(), Some(Some(1)));
        // Aunque se apuren todos los tiempos, cabe en el margen de una partida.
        let worst: f32 = (0..TURNS).map(|k| (CHOOSE - 0.18 * k as f32).max(2.4) + DRUM + SHOW).sum();
        assert!(worst < 95.0, "{worst}");
    }

    #[test]
    fn every_level_points_somewhere() {
        for level in [Difficulty::Easy, Difficulty::Medium, Difficulty::Hard] {
            for _ in 0..200 {
                assert!(guess(level, rand::random(), &[1, 1, 3], rand::random) < 4);
            }
        }
    }
}
