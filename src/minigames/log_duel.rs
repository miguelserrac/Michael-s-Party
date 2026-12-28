//! Pelea en el tronco: empujar, esquivar o hacer una finta, y el agua esperando abajo.

use super::decor::*;
use super::shared::*;
use super::table::*;
use super::*;
use crate::avatar::{Anim, AvatarAnim};
use crate::booth::dressed;
use crate::network::{Choice, Pad};
use crate::props;
use crate::textures::Tex;

const WINS: u32 = 2;
const CHOOSE: f32 = 6.0;
const CLASH: f32 = 2.6;
/// Tablas seguidas que se aguantan antes de que el tronco decida.
const TIES: u32 = 4;
const TOP: f32 = 0.0;
const SEA: f32 = -3.4;

pub const NAMES: [&str; 3] = ["Empujar", "Esquivar", "Finta"];
const PUSH: u8 = 0;
const DODGE: u8 = 1;
const FEINT: u8 = 2;

pub fn moves() -> Vec<Choice> {
    vec![Choice::new("Empujar", "#f0535a"), Choice::new("Esquivar", "#3f9df5"), Choice::new("Finta", "#ffb627")]
}

/// Empujar > Finta > Esquivar > Empujar. Dice quién gana, o nadie si repiten.
pub fn beats(a: u8, b: u8) -> Option<usize> {
    let wins = |x: u8, y: u8| matches!((x, y), (PUSH, FEINT) | (FEINT, DODGE) | (DODGE, PUSH));
    if wins(a, b) { Some(0) } else if wins(b, a) { Some(1) } else { None }
}

/// La CPU mira lo que más repite el rival y, según el nivel, le gana la partida.
fn guess(level: Difficulty, past: &[u8], dice: impl Fn() -> f32) -> u8 {
    let any = (dice() * 3.0) as u8 % 3;
    if past.is_empty() || dice() > by_level(level, [0.0, 0.3, 0.55]) {
        return any;
    }
    let usual = (0..3u8).max_by_key(|k| past.iter().filter(|p| *p == k).count()).unwrap_or(any);
    (0..3u8).find(|k| beats(*k, usual) == Some(0)).unwrap_or(any)
}

enum Stage {
    Choose,
    Clash { winner: Option<usize>, slip: bool },
    End(usize),
}

#[derive(Resource)]
struct Bridge {
    pair: [usize; 2],
    stage: Stage,
    since: f32,
    pick: [Option<u8>; 2],
    due: [f32; 2],
    past: [Vec<u8>; 2],
    wins: [u32; 2],
    ties: u32,
    log: Entity,
    splashed: bool,
    told: bool,
}

pub fn plugin(app: &mut App) {
    install(app, MinigameId::LogDuel, setup, play);
}

fn log() -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Bark).surface(60, 30, false, |u, v| {
        let a = v * std::f32::consts::TAU;
        let x = -5.2 + 10.4 * u;
        let r = 0.56 + 0.025 * (a * 7.0).sin() + 0.02 * (x * 3.1).sin();
        Vec3::new(x, TOP - 0.54 + a.cos() * r, -a.sin() * r)
    }, |p, _| if p.y > TOP - 0.12 { hex(0xc98f5a) } else { hex(0x9a6538) });
    for s in [-1.0f32, 1.0] {
        let q = Quat::from_rotation_z(-s * std::f32::consts::FRAC_PI_2);
        let mut e = Geo::new();
        for (k, r) in [0.56f32, 0.43, 0.3, 0.17].into_iter().enumerate() {
            e.tex(Tex::Wood).cylinder(Vec3::Y * (0.012 * k as f32), r, 0.02, 0.005, if k % 2 == 0 { hex(0xe8bf86) } else { hex(0xcf9a5e) });
        }
        g.append(&e, Transform::from_xyz(s * 5.2, TOP - 0.54, 0.0).with_rotation(q));
        g.tex(Tex::Bark).capsule(Vec3::new(s * 3.9, TOP - 0.5, 0.35), Vec3::new(s * 4.3, TOP - 0.1, 1.0), 0.16, 0.11, hex(0x9a6538));
        g.tex(Tex::Leaf).ellipsoid(Vec3::new(s * 4.4, TOP + 0.06, 1.1), Vec3::new(0.24, 0.05, 0.13), hex(0x6cc24f));
        for z in [-0.5f32, 0.5] {
            // Sogas que sujetan el tronco.
            g.tex(Tex::Cloth).torus_oriented(Vec3::new(s * 4.75, TOP - 0.54, 0.0), Quat::from_rotation_z(std::f32::consts::FRAC_PI_2), 0.6, 0.07, hex(0xe2c088));
            g.capsule(Vec3::new(s * 4.75, TOP - 0.3, z), Vec3::new(s * 5.6, TOP + 4.4, z * 1.6), 0.055, 0.055, hex(0xe2c088));
        }
    }
    for k in 0..10usize {
        g.tex(Tex::Leaf).ellipsoid(Vec3::new(-4.6 + k as f32 * 1.02, TOP - 0.1 - 0.25 * dice(k), 0.44), Vec3::new(0.24, 0.13, 0.11), mix(hex(0x5fae45), hex(0x8fd05a), dice(k + 5)));
    }
    g
}

fn scenery(kit: &mut Kit) -> Vec<Entity> {
    let mut g = Geo::new();
    // Paredes de roca, orillas y selva.
    for s in [-1.0f32, 1.0] {
        for k in 0..14usize {
            let z = 5.0 - k as f32 * 1.6;
            g.append(&props::rock(mix(hex(0x9a8a7a), hex(0xc4b098), dice(k)), k as f32), put(s * (7.6 + 1.2 * dice(k + 4)), SEA + 0.6 + 1.2 * dice(k + 9), z, k as f32, 1.9 + 0.9 * dice(k + 2)));
        }
        g.tex(Tex::Rock).rounded_box(Vec3::new(s * 10.6, SEA + 1.2, -4.0), Vec3::new(3.6, 3.4, 14.0), 0.8, hex(0xb29a84));
        g.tex(Tex::Grass).rounded_box(Vec3::new(s * 10.7, SEA + 4.6, -4.0), Vec3::new(3.7, 0.25, 14.0), 0.2, hex(0x7ccb55));
        for k in 0..9usize {
            let at = put(s * (8.6 + 4.0 * dice(k + 30)), SEA + 4.75, 6.0 - 2.2 * k as f32, k as f32, 1.4 + 0.6 * dice(k + 8));
            if k % 3 == 0 {
                g.append(&props::palm(0.3 * s), at);
            } else {
                g.append(&props::tree(mix(hex(0x3fa04c), hex(0x9ad04e), dice(k + 2)), k as f32), at);
            }
            g.append(&props::flowers(PLAYER_COLORS[k % 8], k as f32), put(s * 7.7, SEA + 4.8, 5.0 - 2.0 * k as f32, 0.0, 1.2));
            g.append(&props::bush(hex(0x55ad48), k as f32), put(s * 8.0, SEA + 4.6, 4.2 - 2.0 * k as f32, k as f32, 0.9));
        }
        // Postes con antorcha que aguantan las sogas.
        g.tex(Tex::Bark).capsule(Vec3::new(s * 5.7, SEA - 0.5, -0.9), Vec3::new(s * 5.6, TOP + 4.7, -0.9), 0.24, 0.18, hex(0xa87446));
        g.capsule(Vec3::new(s * 5.7, SEA - 0.5, 0.9), Vec3::new(s * 5.6, TOP + 4.7, 0.9), 0.24, 0.18, hex(0xa87446));
        g.capsule(Vec3::new(s * 5.6, TOP + 4.5, -1.2), Vec3::new(s * 5.6, TOP + 4.5, 1.2), 0.14, 0.14, hex(0xa87446));
        g.append(&flag(if s < 0.0 { SKY } else { TEAM[0] }, 1.6), put(s * 5.6, TOP + 4.5, 0.0, if s < 0.0 { 0.0 } else { std::f32::consts::PI }, 1.0));
    }
    // Farallón del que cae la cascada.
    for k in 0..9usize {
        let x = -8.0 + 2.0 * k as f32;
        let h = if (3..=5).contains(&k) { 5.4 } else { 7.5 + 2.0 * dice(k) };
        g.tex(Tex::Rock).rounded_box(Vec3::new(x, SEA + h / 2.0, -14.5 - 0.6 * dice(k + 1)), Vec3::new(1.35, h / 2.0 + 0.4, 1.8), 0.5, mix(hex(0xa8947e), hex(0xc6b196), dice(k)));
        g.tex(Tex::Grass).ellipsoid(Vec3::new(x, SEA + h + 0.35, -14.5), Vec3::new(1.5, 0.4, 1.9), hex(0x7ccb55));
    }
    for k in 0..9usize {
        g.append(&props::rock(hex(0xb8a68e), k as f32), put(-5.0 + 1.2 * k as f32, SEA - 0.1, -11.5 + 1.2 * dice(k), k as f32, 0.7));
    }
    let mut kids = vec![kit.toy(g, Transform::IDENTITY)];
    let mut w = Geo::new();
    w.tex(Tex::Water).surface(14, 24, false, |u, v| Vec3::new(-2.7 + 5.4 * u, SEA - 0.1 + 6.0 * v, -12.1 - 1.0 * v * v + 0.15 * (u * 9.0).sin()), |_, _| Color::WHITE);
    let fall = kit.mats.waterfall.clone();
    kids.push(kit.geo(w, &fall, Transform::IDENTITY));
    kids.push(water(kit, SEA, Vec2::new(9.5, 22.0), 6.0));
    for k in 0..6 {
        let mut f = Geo::new();
        f.tex(Tex::Plain).ball(Vec3::ZERO, 0.62, Color::WHITE);
        let at = Vec3::new(-2.6 + 1.05 * k as f32, SEA + 0.05, -11.6);
        let e = kit.toy(f, Transform::from_translation(at));
        kit.commands.entity(e).insert(Bob { base: at, amp: 0.16, speed: 3.0, phase: k as f32 * 1.4 });
        kids.push(e);
    }
    kids.extend(crate::sky::spawn(kit, hex(0xe4f8ff), hex(0x4cb8f2)));
    kids
}

const POST: f32 = 0.95;

fn setup(mut kit: Kit, session: Res<Session>, run: Res<Run>, mut rig: ResMut<CameraRig>) {
    let root = scene_root(&mut kit);
    let pair = run.duelists();
    let mut kids = scenery(&mut kit);
    let log = kit.toy(log(), Transform::IDENTITY);
    kids.push(log);
    for (k, i) in pair.into_iter().enumerate() {
        let s = k as f32 * 2.0 - 1.0;
        let e = player(&mut kit, &session, i, put(s * POST, TOP, 0.0, -s * 1.35, 1.25), Anim::Idle);
        name_over(&mut kit, e, i, &session, 2.7);
        kids.push(e);
    }
    kids.extend(audience(&mut kit, &session, pair, |k| {
        let s = if k % 2 == 0 { -1.0 } else { 1.0 };
        put(s * (7.6 + 0.2 * (k / 2) as f32), SEA + 4.85, 2.2 - 1.4 * (k / 2) as f32, -s * 1.0, 0.95)
    }));
    kit.adopt(root, &kids);
    rig.cut_to(Vec3::new(0.0, 2.7, 9.8), Vec3::new(0.0, 0.6, 0.0), 0.62);
    let mut s = Bridge { pair, stage: Stage::Choose, since: 0.0, pick: [None; 2], due: [0.0; 2], past: default(), wins: [0; 2], ties: 0, log, splashed: false, told: false };
    s.plan(0.0);
    kit.commands.insert_resource(s);
}

impl Bridge {
    fn plan(&mut self, t: f32) {
        self.stage = Stage::Choose;
        self.since = t;
        self.pick = [None; 2];
        self.due = [0, 1].map(|_| t + 1.2 + 1.4 * rand::random::<f32>());
        self.splashed = false;
        self.told = false;
    }
}

fn play(mut kit: Kit, mut table: Table, mut s: ResMut<Bridge>, mut actors: Query<(&Actor, &mut Transform, &mut AvatarAnim)>, mut tf: Query<&mut Transform, Without<Actor>>) {
    let s = &mut *s;
    let (n, t, level) = (table.n(), table.t(), table.level());
    let age = t - s.since;
    let mut finish = None;
    match s.stage {
        Stage::Choose => {
            for (i, key) in table.picked() {
                if let Some(k) = s.pair.iter().position(|p| *p == i).filter(|_| key < 3) {
                    // Se puede cambiar de idea hasta que el otro se decida.
                    s.pick[k] = Some(key);
                }
            }
            for k in 0..2 {
                if s.pick[k].is_none() && (age > CHOOSE || table.bot(s.pair[k]) && t > s.due[k]) {
                    let wise = if table.bot(s.pair[k]) { level } else { Difficulty::Easy };
                    s.pick[k] = Some(guess(wise, &s.past[1 - k], rand::random));
                }
            }
            if let ([Some(a), Some(b)], true) = (s.pick, age > 1.6) {
                s.past[0].push(a);
                s.past[1].push(b);
                let mut winner = beats(a, b);
                let mut slip = false;
                s.ties = if winner.is_none() { s.ties + 1 } else { 0 };
                if s.ties >= TIES {
                    // El tronco se cansa de tablas y tira a uno al azar.
                    winner = Some(rand::random_range(0..2));
                    slip = true;
                    s.ties = 0;
                }
                s.stage = Stage::Clash { winner, slip };
                s.since = t;
                sfx(&mut kit.commands, Sfx::Whoosh);
            }
        }
        Stage::Clash { winner, slip } => {
            if age > 0.35 && !s.told {
                s.told = true;
                sfx(&mut kit.commands, if winner.is_some() { Sfx::Bonk } else { Sfx::Pop });
                for k in 0..2 {
                    let x = (k as f32 * 2.0 - 1.0) * 2.0;
                    pop_text(&mut kit, Vec3::new(x, TOP + 3.5, 0.0), NAMES[s.pick[k].unwrap_or(0) as usize], 40.0, PLAYER_COLORS[s.pair[k]], 1.7);
                }
                let text = match winner {
                    None => "¡Tablas! Otra vez",
                    Some(_) if slip => "¡El tronco se ha cansado!",
                    Some(w) => match s.pick[w] { Some(PUSH) => "¡Menudo empujón!", Some(DODGE) => "¡Esquivado! ¡Al agua!", _ => "¡Ha picado con la finta!" },
                };
                shout(&mut kit.commands, text, if winner.is_some() { PINK } else { SKY }, 1.7);
                if let Some(w) = winner {
                    s.wins[w] += 1;
                    jolt(&mut kit, s.pair[1 - w]);
                }
            }
            if let Some(w) = winner && age > 1.35 && !s.splashed {
                s.splashed = true;
                sfx(&mut kit.commands, Sfx::Splash);
                splash(&mut kit, Vec3::new((1.0 - 2.0 * w as f32) * 1.9, SEA, 1.5));
            }
            if age > if winner.is_some() { CLASH } else { 1.9 } {
                match (0..2).find(|k| s.wins[*k] >= WINS) {
                    Some(w) => {
                        s.stage = Stage::End(w);
                        s.since = t;
                        hooray(&mut kit, Vec3::new((w as f32 * 2.0 - 1.0) * POST, TOP + 2.8, 0.4));
                        sfx(&mut kit.commands, Sfx::Fanfare);
                    }
                    None => s.plan(t),
                }
            }
        }
        Stage::End(w) if age > 2.4 => finish = Some(w),
        _ => {}
    }
    let age = t - s.since;
    if let Ok(mut p) = tf.get_mut(s.log) {
        let hit = if matches!(s.stage, Stage::Clash { .. }) { (-2.0 * age).exp() } else { 0.0 };
        p.rotation = Quat::from_rotation_z(0.012 * (t * 1.4).sin() + 0.03 * hit * (age * 14.0).sin());
        p.translation.y = 0.04 * (t * 1.7).sin();
    }
    for (a, mut p, mut anim) in &mut actors {
        let Some(k) = s.pair.iter().position(|i| *i == a.0) else { continue };
        let side = k as f32 * 2.0 - 1.0;
        let home = Vec3::new(side * POST, TOP + 0.04 * (t * 1.7).sin(), 0.0);
        let mut yaw = -side * 1.35;
        p.translation = home;
        p.scale = Vec3::splat(1.25);
        anim.play(match s.stage {
            Stage::Choose => if s.pick[k].is_some() { Anim::HoldHands } else { Anim::Think },
            Stage::Clash { winner, .. } => {
                let mine = s.pick[k].unwrap_or(0);
                let lost = winner.is_some_and(|w| w != k);
                // Del gesto de cada uno al chapuzón de quien pierde.
                let fall = ((age - 0.6) / 0.75).clamp(0.0, 1.0);
                if lost && fall > 0.0 {
                    p.translation = home + Vec3::new(side * 0.95 * fall, 1.1 * 4.0 * fall * (1.0 - fall) + (SEA - 1.6 - TOP) * fall * fall, 1.5 * fall);
                    if age > 2.0 {
                        // Vuelve a subir para la siguiente.
                        p.scale = HIDDEN;
                    }
                    Anim::Tumble
                } else if winner == Some(k) && age > 1.3 {
                    yaw = 0.0;
                    Anim::Cheer
                } else {
                    let q = (age / 0.5).min(1.0);
                    match mine {
                        PUSH => {
                            p.translation.x -= side * 0.4 * (q * std::f32::consts::PI).sin();
                            Anim::Slam
                        }
                        DODGE => {
                            p.translation += Vec3::new(side * 0.35, 0.0, 0.0) * (q * std::f32::consts::PI).sin();
                            Anim::Slip
                        }
                        _ => {
                            p.translation.x -= side * 0.22 * (age * 12.0).sin() * (1.0 - q * 0.6);
                            Anim::Wave
                        }
                    }
                }
            }
            Stage::End(w) => {
                yaw = 0.0;
                if w == k { Anim::Party } else { Anim::Sad }
            }
        });
        p.rotation = Quat::from_rotation_y(yaw);
    }
    let choosing = matches!(s.stage, Stage::Choose);
    table.clock(match s.stage {
        Stage::Choose => format!("{} a {} · {}", s.wins[0], s.wins[1], (CHOOSE - age).max(0.0).ceil()),
        Stage::End(w) => format!("¡Gana {}!", table.session.name(s.pair[w])),
        _ => format!("{} a {}", s.wins[0], s.wins[1]),
    });
    for i in 0..n {
        let Some(k) = s.pair.iter().position(|p| *p == i) else {
            table.score(i, "Animando");
            table.button(i, "¡Anima a los duelistas!", false);
            continue;
        };
        table.score(i, format!("{} de {WINS}", s.wins[k]));
        let text = match (choosing, s.pick[k]) {
            (true, None) => "¿Qué haces? Nadie más lo ve",
            (true, _) => "Elegido. Aún puedes cambiar…",
            _ => "¡Mira la tele!",
        };
        table.pad(i, text, choosing, Pad::Secret { options: moves(), picked: s.pick[k].filter(|_| choosing) });
    }
    if let Some(w) = finish {
        for k in 0..2 {
            table.record(s.pair[k], s.wins[k] as f32);
        }
        table.run.finish(duel(n, s.pair, Some(w), s.wins.map(|w| match w { 1 => "1 ronda".into(), w => format!("{w} rondas") })));
    }
}

pub fn miniature(kit: &mut Kit, kids: &mut Vec<Entity>) -> (Vec3, Vec3, f32, Color) {
    kids.extend(scenery(kit));
    kids.push(kit.toy(log(), Transform::IDENTITY));
    kids.push(kit.avatar_playing(&dressed(0, 5), put(-0.95, TOP, 0.0, 1.2, 1.35), Anim::Slam, 0.35));
    kids.push(kit.avatar_playing(&dressed(3, 1), put(1.35, TOP + 0.35, 0.3, -1.2, 1.35).with_rotation(Quat::from_rotation_z(-0.5) * Quat::from_rotation_y(-1.0)), Anim::Shock, 0.3));
    (Vec3::new(-0.8, 2.6, 7.6), Vec3::new(0.0, 0.8, 0.0), 0.62, hex(0x58c8a8))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn push_beats_feint_beats_dodge_beats_push() {
        assert_eq!(beats(PUSH, FEINT), Some(0));
        assert_eq!(beats(FEINT, DODGE), Some(0));
        assert_eq!(beats(DODGE, PUSH), Some(0));
        for a in 0..3 {
            assert_eq!(beats(a, a), None);
            for b in 0..3 {
                // Al revés, gana el otro.
                assert_eq!(beats(a, b), beats(b, a).map(|w| 1 - w));
            }
            assert_eq!((0..3).filter(|b| beats(a, *b) == Some(0)).count(), 1);
        }
        assert_eq!(moves().len(), NAMES.len());
    }

    #[test]
    fn the_smart_one_reads_you() {
        let hits = |level| (0..600).filter(|_| beats(guess(level, &[PUSH, PUSH, PUSH], rand::random), PUSH) == Some(0)).count();
        assert!(hits(Difficulty::Hard) > hits(Difficulty::Easy) + 100);
    }

    #[test]
    fn ties_cannot_go_on_forever() {
        // Peor caso: cada ronda se decide tras apurar el tiempo y todas las tablas.
        let round = (TIES - 1) as f32 * (CHOOSE + 1.9) + CHOOSE + CLASH;
        assert!(3.0 * round < 115.0, "{}", 3.0 * round);
    }
}
