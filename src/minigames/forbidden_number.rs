//! Número prohibido: elige uno que nadie más elija o te llevas un calambrazo.

use super::decor::*;
use super::rocket_pick::walk;
use super::table::*;
use super::vote::Vote;
use super::*;
use crate::avatar::{Anim, AvatarAnim};
use crate::booth::dressed;
use crate::network::Choice;
use crate::textures::Tex;

const LIVES: u8 = 3;
const ROUNDS: u32 = 6;
/// Rondas de muerte súbita como mucho, si caen a la vez los últimos que quedaban.
const SUDDEN: u32 = 2;
const THINK: f32 = 6.5;
/// Camino al pedestal, redoble y desenlace.
const REVEAL: f32 = 1.5;
const AFTER: f32 = 1.9;
const PAINT: [&str; 8] = ["#2f9bff", "#f5464f", "#35c065", "#eab52a", "#9a5fe0", "#f0812c", "#22b3ad", "#f06aa8"];

/// Pedestales del 1 al `n`. Quien juega solo compite contra la máquina, con tres números.
fn numbers(n: usize) -> usize {
    if n == 1 { 3 } else { n }
}

/// Quiénes repiten número: todos ellos pierden una vida.
fn clashes(picks: &[Option<u8>]) -> Vec<usize> {
    (0..picks.len()).filter(|i| picks[*i].is_some() && picks.iter().filter(|p| **p == picks[*i]).count() > 1).collect()
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Contestant {
    lives: u8,
    /// Rondas que ha terminado con vida.
    rounds: u32,
    /// Calambrazos que se ha llevado en total: desempatan al final.
    hits: u32,
    /// Finalista que cayó a la vez que los demás en la última muerte súbita: gana con ellos.
    crowned: bool,
}

/// Qué pasa al terminar una ronda.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Verdict {
    Next,
    /// No queda nadie en pie: los últimos en caer vuelven con una vida.
    Sudden,
    Over,
}

/// Aplica una ronda y devuelve los calambrazos. `house` es el número de la máquina. Los
/// eliminados no cuentan para nada, aunque les quede una elección antigua.
fn resolve(all: &mut [Contestant], picks: &[Option<u8>], house: Option<u8>) -> Vec<usize> {
    let mut with: Vec<Option<u8>> = all.iter().zip(picks).map(|(c, p)| p.filter(|_| c.lives > 0)).collect();
    with.push(house);
    let hit: Vec<usize> = clashes(&with).into_iter().filter(|i| *i < all.len()).collect();
    for i in &hit {
        all[*i].lives -= 1;
        all[*i].hits += 1;
    }
    all.iter_mut().filter(|c| c.lives > 0).for_each(|c| c.rounds += 1);
    hit
}

/// Decide cómo sigue la partida tras la ronda `round`, en la que han caído `hit`. `sudden` son
/// las rondas de muerte súbita jugadas ya, contando esta. Siempre se sale de aquí: con el
/// siguiente número, con otra vida para los finalistas o con ganadores.
fn settle(all: &mut [Contestant], hit: &[usize], round: u32, sudden: u32) -> Verdict {
    let left = all.iter().filter(|c| c.lives > 0).count();
    if all.len() == 1 {
        return if left == 0 || round >= ROUNDS { Verdict::Over } else { Verdict::Next };
    }
    match left {
        1 => Verdict::Over,
        0 if sudden < SUDDEN => {
            hit.iter().for_each(|i| all[*i].lives = 1);
            Verdict::Sudden
        }
        0 => {
            hit.iter().for_each(|i| all[*i].crowned = true);
            Verdict::Over
        }
        _ if sudden >= SUDDEN || (sudden == 0 && round >= ROUNDS) => Verdict::Over,
        _ => Verdict::Next,
    }
}

/// Primero los que siguen vivos, por vidas y por menos calambrazos; después, los que más
/// aguantaron. Quien está idéntico comparte puesto.
fn outcomes(all: &[Contestant]) -> Vec<Outcome> {
    let key = |c: &Contestant| match (c.crowned, c.lives) {
        (true, _) => (0, 0, 0),
        (_, 0) => (2, -(c.rounds as i32), 0),
        (_, l) => (1, -(l as i32), c.hits as i32),
    };
    places(&all.iter().map(key).collect::<Vec<_>>())
        .into_iter()
        .zip(all)
        .map(|(place, c)| Outcome {
            place,
            detail: match c.lives {
                _ if c.crowned => "¡Empate en muerte súbita!".into(),
                0 => format!("Frito en la ronda {}", c.rounds + 1),
                1 => "Le queda 1 vida".into(),
                l => format!("Le quedan {l} vidas"),
            },
        })
        .collect()
}

#[derive(Clone, Copy, PartialEq)]
enum Stage {
    Vote,
    Walk,
    After,
    End,
}

#[derive(Resource)]
struct Show {
    all: Vec<Contestant>,
    vote: Vote,
    round: u32,
    /// Muertes súbitas jugadas, contando la que está en marcha.
    sudden: u32,
    stage: Stage,
    t: f32,
    hit: Vec<usize>,
    /// Quién ha caído en rondas anteriores.
    out: Vec<bool>,
    house: Option<u8>,
    beat: u32,
    /// Lo que eligió cada CPU la última vez, para no ser previsible.
    last: Vec<u8>,
}

#[derive(Component, Clone, Copy)]
enum Part {
    Heart(usize, u8),
    Ring(usize),
    Bolt(usize),
}

pub fn plugin(app: &mut App) {
    install(app, MinigameId::ForbiddenNumber, setup, play);
}

fn gap(m: usize) -> f32 {
    (12.4 / m as f32).min(2.2)
}

fn pedestal_at(k: usize, m: usize) -> Vec3 {
    let x = row(m, gap(m))[k];
    Vec3::new(x, 0.0, -1.3 - 0.035 * x * x)
}

fn lounge(i: usize, n: usize) -> Vec3 {
    let x = row(n, (11.0 / n as f32).min(1.6))[i];
    Vec3::new(x, 0.0, 1.55 - 0.02 * x * x)
}

/// Varios que comparten pedestal se colocan alrededor.
fn stand_at(i: usize, picks: &[Option<u8>], m: usize) -> Vec3 {
    let k = picks[i].unwrap_or(0) as usize;
    let mates: Vec<usize> = (0..picks.len()).filter(|j| picks[*j] == picks[i]).collect();
    let at = mates.iter().position(|j| *j == i).unwrap_or(0) as f32;
    let c = mates.len() as f32;
    let step = (gap(m) * 0.9 / c).min(0.62);
    pedestal_at(k, m) + Vec3::new((at - (c - 1.0) / 2.0) * step, 0.0, 1.15 + 0.22 * (at % 2.0))
}

/// Número en relieve, hecho con barras luminosas de siete segmentos.
fn digit(d: usize, s: f32, c: Color) -> Geo {
    const ON: [u8; 10] = [0x7e, 0x30, 0x6d, 0x79, 0x33, 0x5b, 0x5f, 0x70, 0x7f, 0x7b];
    let mut g = Geo::new();
    g.tex(Tex::Lamp);
    let bars = [(0.0, 1.0, true), (0.5, 0.5, false), (0.5, -0.5, false), (0.0, -1.0, true), (-0.5, -0.5, false), (-0.5, 0.5, false), (0.0, 0.0, true)];
    for (k, (x, y, flat)) in bars.into_iter().enumerate() {
        if ON[d] >> (6 - k) & 1 == 1 {
            let half = if flat { Vec3::new(0.42, 0.14, 0.08) } else { Vec3::new(0.14, 0.42, 0.08) };
            g.rounded_box(Vec3::new(x, y, 0.0) * s, half * s, 0.04 * s, c);
        }
    }
    g
}

/// Pedestal con su número delante, a su base en el origen.
fn plinth(k: usize) -> Geo {
    let c = PLAYER_COLORS[k];
    let mut g = Geo::new();
    g.tex(Tex::Metal).lathe(Vec3::ZERO, &[(0.72, 0.0), (0.72, 0.12), (0.5, 0.24), (0.42, 1.0), (0.62, 1.16), (0.62, 1.3), (0.0, 1.3)], 36, hex(0x6a6f9c));
    g.tex(Tex::Lamp).torus(Vec3::Y * 0.13, 0.72, 0.03, c).torus(Vec3::Y * 1.23, 0.625, 0.035, c);
    // Cápsula con el número flotando dentro.
    g.append(&digit(k + 1, 0.44, lighten(c, 0.35)), xyz(0.0, 2.0, 0.0));
    for a in 0..4 {
        let q = a as f32 * std::f32::consts::FRAC_PI_2 + 0.785;
        g.tex(Tex::Metal).capsule(Vec3::new(q.cos() * 0.52, 1.3, q.sin() * 0.52), Vec3::new(q.cos() * 0.52, 2.7, q.sin() * 0.52), 0.03, 0.03, hex(0xb8bcd8));
    }
    g.lathe(Vec3::Y * 2.7, &[(0.62, 0.0), (0.6, 0.1), (0.2, 0.32), (0.0, 0.36)], 32, hex(0x6a6f9c));
    g.tex(Tex::Lamp).ball(Vec3::Y * 3.12, 0.1, c);
    g
}

/// Lo que se ve dos veces: de verdad y reflejado en el suelo.
fn stage_set(m: usize) -> Geo {
    let mut g = Geo::new();
    for k in 0..m {
        g.append(&plinth(k), Transform::from_translation(pedestal_at(k, m)));
    }
    // Pantallas gigantes con rayos, engranajes y números.
    for k in 0..5usize {
        let x = (k as f32 - 2.0) * 4.7;
        let z = -7.4 + 0.045 * x * x;
        let at = Transform::from_xyz(x, 3.7, z).with_rotation(Quat::from_rotation_y(-x * 0.075));
        let mut p = Geo::new();
        p.tex(Tex::Metal).rounded_box(Vec3::ZERO, Vec3::new(2.05, 1.5, 0.14), 0.12, hex(0x4a4f86));
        p.tex(Tex::Lamp).block(Vec3::Z * 0.13, Vec3::new(1.86, 1.3, 0.02), [hex(0x3a1f7a), hex(0x1f3f8a), hex(0x5a1f6a)][k % 3]);
        if k % 2 == 0 {
            let bolt = [Vec2::new(0.25, 1.0), Vec2::new(-0.5, -0.12), Vec2::new(-0.05, -0.12), Vec2::new(-0.28, -1.0), Vec2::new(0.5, 0.22), Vec2::new(0.06, 0.22)];
            p.prism(&bolt, 0.06, xyz(0.0, 0.0, 0.2), hex(0xffe14a));
            for (dx, d) in [(-1.25, (k + 3) % 8 + 1), (1.25, (k + 6) % 8 + 1)] {
                p.append(&digit(d, 0.42, four(d)), xyz(dx, 0.0, 0.2));
            }
        } else {
            for j in 0..6 {
                let h = 0.25 + 0.75 * dice(k * 7 + j);
                p.block(Vec3::new((j as f32 - 2.5) * 0.58, h - 1.1, 0.18), Vec3::new(0.2, h, 0.03), four(j));
            }
        }
        g.append(&p, at);
        g.tex(Tex::Metal).block(Vec3::new(x, 1.1, z - 0.1), Vec3::new(0.12, 1.1, 0.12), hex(0x4a4f86));
    }
    // Gradas luminosas con público.
    for s in [-1.0f32, 1.0] {
        g.append(&stand(9.5, 5, 30), put(s * 11.4, 0.0, -1.6, -s * 1.0, 1.0));
        for k in 0..5 {
            let mut l = Geo::new();
            l.tex(Tex::Lamp).block(Vec3::new(0.0, k as f32 * 0.62 + 0.4, -(k as f32) * 0.95 + 0.49), Vec3::new(4.7, 0.045, 0.02), four(k));
            g.append(&l, put(s * 11.4, 0.0, -1.6, -s * 1.0, 1.0));
        }
        // Bobinas eléctricas.
        let at = Vec3::new(s * 7.6, 0.0, 1.2);
        g.tex(Tex::Metal).lathe(at, &[(0.7, 0.0), (0.7, 0.2), (0.4, 0.35), (0.0, 0.35)], 28, hex(0x6a6f9c));
        for k in 0..9 {
            g.torus(at + Vec3::Y * (0.45 + k as f32 * 0.17), 0.3, 0.07, if k % 2 == 0 { hex(0xe08a4a) } else { hex(0xc06a34) });
        }
        g.sphere(at + Vec3::Y * 2.25, 0.42, hex(0xb8bcd8));
        g.tex(Tex::Lamp).torus(at + Vec3::Y * 2.25, 0.44, 0.03, hex(0x7fe8ff));
    }
    g
}

fn scenery(kit: &mut Kit, m: usize) -> Vec<Entity> {
    let set = kit.scenery("forbidden_number", m, || {
        let mut g = stage_set(m);
        // Pórtico superior, con focos.
        g.tex(Tex::Metal);
        for y in [8.0, 8.5] {
            g.capsule(Vec3::new(-13.0, y, -3.6), Vec3::new(13.0, y, -3.6), 0.06, 0.06, hex(0x8c90c0));
        }
        for k in 0..26 {
            let x = -13.0 + k as f32;
            g.capsule(Vec3::new(x, 8.0, -3.6), Vec3::new(x + 0.5, 8.5, -3.6), 0.03, 0.03, hex(0x8c90c0));
        }
        // Cámaras de televisión a los lados.
        for s in [-1.0f32, 1.0] {
            let mut c = Geo::new();
            for a in 0..3 {
                let q = Vec2::from_angle(a as f32 * 2.094 + 0.5);
                c.tex(Tex::Metal).capsule(Vec3::new(q.x * 0.55, 0.0, q.y * 0.55), Vec3::Y * 1.25, 0.05, 0.05, hex(0x4a4f86));
            }
            c.tex(Tex::Metal).rounded_box(Vec3::new(0.0, 1.55, 0.0), Vec3::new(0.3, 0.3, 0.55), 0.08, hex(0x5a5f96));
            c.append(&{ let mut l = Geo::new(); l.tex(Tex::Metal).cylinder(Vec3::ZERO, 0.2, 0.42, 0.03, hex(0x2f3358)); l.tex(Tex::Lamp).disc(Vec3::Y * 0.425, 0.15, hex(0x7fe8ff)); l }, Transform::from_xyz(0.0, 1.55, 0.5).with_rotation(Quat::from_rotation_x(1.571)));
            c.tex(Tex::Lamp).ball(Vec3::new(0.18, 1.92, -0.3), 0.07, hex(0xff3f5f));
            g.append(&c, put(s * 5.95, 0.0, 0.3, std::f32::consts::PI + s * 0.95, 0.95));
        }
        g
    });
    let mut kids = vec![set, crate::sky::dome(kit, hex(0x5a3fc0), hex(0x0f0c34))];
    // Suelo pulido: debajo está el decorado del revés y encima una lámina traslúcida.
    let mirror = kit.mats.mirror.clone();
    let e = kit.geo(stage_set(m), &mirror, Transform::from_scale(Vec3::new(1.0, -1.0, 1.0)));
    kit.commands.entity(e).insert(NotShadowCaster);
    kids.push(e);
    let glossy = kit.materials.add(StandardMaterial { base_color: hex(0x3a2f7c).with_alpha(0.8), alpha_mode: AlphaMode::Blend, perceptual_roughness: 0.75, reflectance: 0.3, ..default() });
    let mut f = Geo::new();
    f.lathe(Vec3::ZERO, &[(30.0, 0.0), (0.0, 0.0)], 48, Color::WHITE);
    kids.push(kit.geo(f, &glossy, Transform::IDENTITY));
    let mut lines = Geo::new();
    lines.tex(Tex::Lamp);
    for (k, r) in [3.4f32, 5.6, 8.0, 10.6].into_iter().enumerate() {
        lines.lathe(Vec3::new(0.0, 0.008, -0.4), &[(r + 0.03, 0.0), (r - 0.03, 0.0)], 72, [hex(0xff5fb0), hex(0x5fd8ff), hex(0xa07aff), hex(0x5fd8ff)][k]);
    }
    for k in 0..24 {
        let a = k as f32 / 24.0 * std::f32::consts::TAU;
        lines.block_q(Vec3::new(a.cos() * 8.0, 0.006, -0.4 + a.sin() * 8.0), Quat::from_rotation_y(-a), Vec3::new(2.5, 0.003, 0.014), hex(0x5a4fc0));
    }
    let e = kit.toy(lines, Transform::IDENTITY);
    kit.commands.entity(e).insert(NotShadowCaster);
    kids.push(e);
    let light = light_material(kit);
    for k in 0..8usize {
        let (c, x) = (four(k), (k as f32 - 3.5) * 3.2);
        let base = Quat::from_rotation_x(-0.25);
        kids.push(kit.toy(spotlight(c), xyz(x, 7.8, -3.5)));
        let b = kit.geo(beam(darken(c, 0.55), 9.5, 1.3), &light, xyz(x, 7.8, -3.5).with_rotation(base));
        kit.commands.entity(b).insert((NotShadowCaster, Sway { base, axis: Vec3::Z, amp: 0.35, speed: 0.8 + 0.07 * k as f32, phase: k as f32 * 1.7 }));
        kids.push(b);
    }
    for (x, c) in [(-7.0, hex(0x7fe8ff)), (0.0, hex(0xffd8f0)), (7.0, hex(0xb89aff))] {
        kids.push(lamp(kit, Vec3::new(x, 4.8, 2.4), c, 650_000.0, 14.0));
    }
    kids
}

fn bolt_mesh() -> Geo {
    let mut g = Geo::new();
    let mut p = Vec3::Y * 4.4;
    for k in 0..7 {
        let q = Vec3::new((dice(k + 3) - 0.5) * 0.9, 4.4 - (k as f32 + 1.0) * 0.4, (dice(k + 13) - 0.5) * 0.4);
        g.capsule(p, q, 0.06, 0.05, Color::linear_rgb(6.0, 5.4, 2.2));
        p = q;
    }
    g
}

fn setup(mut kit: Kit, session: Res<Session>, mut rig: ResMut<CameraRig>) {
    let root = scene_root(&mut kit);
    let n = session.len();
    let m = numbers(n);
    let mut kids = scenery(&mut kit, m);
    let heart = kit.meshes.add({ let mut h = Geo::new(); h.tex(Tex::Plain).prism(&heart_outline(0.18), 0.11, Transform::IDENTITY, hex(0xff3f5f)); h }.build());
    let toy = kit.mats.toy.clone();
    let glow = kit.mats.glow.clone();
    for i in 0..n {
        let at = Transform::from_translation(lounge(i, n));
        kids.push(player(&mut kit, &session, i, at, Anim::Think));
        // Su reflejo hace lo mismo que él, del revés.
        let e = crate::avatar::build::spawn(&mut kit, &session.players[i].spec, at.with_scale(Vec3::new(1.0, -1.0, 1.0)), true);
        kit.commands.entity(e).insert((Actor(i), Reflection, AvatarAnim::new(Anim::Think, i as f32 * 1.3)));
        kids.push(e);
        for k in 0..LIVES {
            kids.push(kit.commands.spawn((Mesh3d(heart.clone()), MeshMaterial3d(toy.clone()), Transform::IDENTITY, Part::Heart(i, k))).id());
        }
        let mut r = Geo::new();
        halo(&mut r, Vec3::ZERO, 0.42, i);
        let r = kit.toy(r, at);
        let b = kit.geo(bolt_mesh(), &glow, Transform::from_scale(Vec3::splat(0.001)));
        kit.commands.entity(r).insert(Part::Ring(i));
        kit.commands.entity(b).insert((Part::Bolt(i), NotShadowCaster));
        kids.extend([r, b]);
    }
    kit.adopt(root, &kids);
    let k = pedestal_at(0, m);
    premiere(&mut kit, &mut rig, &[(k + Vec3::new(-1.4, 2.4, 3.0), k + Vec3::new(0.5, 1.9, 0.0), 0.62), (Vec3::new(3.0, 1.2, 7.6), Vec3::new(-0.6, 2.0, -1.6), 0.66)], (Vec3::new(0.0, 4.3, 11.6), Vec3::new(0.0, 1.55, -1.2), 0.6));
    kit.commands.insert_resource(Show {
        all: vec![Contestant { lives: LIVES, ..default() }; n],
        vote: Vote::new(n, THINK, false),
        round: 1,
        sudden: 0,
        stage: Stage::Vote,
        t: 0.0,
        hit: vec![],
        out: vec![false; n],
        house: None,
        beat: 0,
        last: vec![u8::MAX; n],
    });
}

#[derive(Component)]
struct Reflection;

/// Al azar, pero sin repetir demasiado lo de antes: las CPU buenas cambian siempre.
fn pick(level: Difficulty, last: u8, m: u8) -> u8 {
    let k = rand::random_range(0..m);
    if k == last && m > 2 && rand::random::<f32>() < by_level(level, [0.0, 0.5, 1.0]) { (k + 1 + rand::random_range(0..m - 1)) % m } else { k }
}

fn play(mut kit: Kit, mut table: Table, mut s: ResMut<Show>, mut parts: Query<(&Part, &mut Transform), Without<Actor>>, mut actors: Query<(&Actor, &mut Transform, &mut AvatarAnim, Has<Reflection>), Without<Part>>) {
    let s = &mut *s;
    let (n, dt, clock, level) = (table.n(), table.dt(), table.t(), table.level());
    let m = numbers(n);
    s.t += dt;
    let able: Vec<bool> = s.all.iter().map(|c| c.lives > 0).collect();
    match s.stage {
        Stage::Vote => {
            let options: Vec<Choice> = (0..m).map(|k| Choice::new((k + 1).to_string(), PAINT[k])).collect();
            let text = if s.sudden > 0 { "¡Muerte súbita! Elige un número que nadie elija".to_string() } else { format!("Ronda {} de {ROUNDS}. Elige un número que nadie elija", s.round) };
            let last = s.last.clone();
            if s.vote.run(&mut table, &mut kit, &options, &able, &text, |i| pick(level, last[i], m as u8)) {
                s.last = s.vote.picked.iter().map(|p| p.unwrap_or(u8::MAX)).collect();
                s.house = (n == 1).then(|| rand::random_range(0..m as u8));
                (s.stage, s.t, s.beat) = (Stage::Walk, 0.0, 0);
                sfx(&mut kit.commands, Sfx::Go);
            }
        }
        Stage::Walk => {
            table.clock("¿Quién repite?");
            let b = (s.t * 7.0) as u32;
            if b > s.beat {
                s.beat = b;
                sfx(&mut kit.commands, Sfx::Tick);
            }
            if s.t > REVEAL {
                s.hit = resolve(&mut s.all, &s.vote.picked, s.house);
                (s.stage, s.t) = (Stage::After, 0.0);
                sfx(&mut kit.commands, if s.hit.is_empty() { Sfx::Good } else { Sfx::Zap });
                if let Some(h) = s.house {
                    let at = pedestal_at(h as usize, m) + Vec3::Y * 3.6;
                    pop_text(&mut kit, at, "¡Prohibido!", 34.0, hex(0xff3f5f), 1.7);
                }
                if !s.hit.is_empty() {
                    table.rig.shake = 0.14;
                }
                for i in s.hit.clone() {
                    let at = stand_at(i, &s.vote.picked, m);
                    burst(&mut kit, at + Vec3::Y * 1.3, hex(0xfff27a), 14, 0.07, 3.6);
                    pop_text(&mut kit, at + Vec3::new(0.0, 2.75, 0.0), if s.all[i].lives == 0 { "¡Frito!" } else { "¡Zas!" }, 32.0, accent(i), 1.4);
                    jolt(&mut kit, i);
                }
            }
        }
        Stage::After => {
            table.clock(match s.hit.len() { 0 => "¡Todos distintos!".to_string(), _ => format!("¡{} calambrazos!", s.hit.len()).replace("¡1 calambrazos!", "¡1 calambrazo!") });
            if s.t > AFTER {
                let verdict = settle(&mut s.all, &s.hit, s.round, s.sudden);
                for i in 0..n {
                    let fried = s.all[i].lives == 0;
                    if fried && !s.out[i] {
                        table.record(i, s.all[i].rounds as f32);
                    }
                    s.out[i] = fried && !s.all[i].crowned;
                }
                s.hit.clear();
                s.t = 0.0;
                // Ronda nueva, elecciones nuevas: no queda nada de la anterior.
                let picked = std::mem::replace(&mut s.vote, Vote::new(n, THINK, false)).picked;
                if verdict == Verdict::Over {
                    s.stage = Stage::End;
                    s.vote.picked = picked;
                    for i in 0..n {
                        if s.all[i].lives > 0 {
                            table.record(i, s.all[i].rounds as f32);
                        }
                    }
                    for (i, o) in outcomes(&s.all).into_iter().enumerate() {
                        if o.place == 1 && !s.out[i] {
                            hooray(&mut kit, stand_at(i, &s.vote.picked, m) + Vec3::Y * 2.0);
                        }
                    }
                } else {
                    s.round += 1;
                    s.stage = Stage::Vote;
                    if verdict == Verdict::Sudden || s.sudden > 0 {
                        s.sudden += 1;
                        shout(&mut kit.commands, "¡Muerte Súbita!", hex(0xff3f5f), 1.5);
                        sfx(&mut kit.commands, Sfx::Bell);
                    }
                }
            }
        }
        Stage::End => {
            table.clock("¡Se acabó!");
            let kings: Vec<Vec3> = outcomes(&s.all).iter().enumerate().filter(|(i, o)| o.place == 1 && !s.out[*i]).map(|(i, _)| stand_at(i, &s.vote.picked, m)).collect();
            gather(&mut table.rig, &kings, Vec3::new(0.0, 0.16, 1.0), 6.2);
            if s.t > 1.8 {
                table.run.finish(outcomes(&s.all));
                return;
            }
        }
    }
    for i in 0..n {
        let c = s.all[i];
        let hit = s.hit.contains(&i);
        if s.stage != Stage::Vote || !able[i] {
            table.score(i, match c.lives { 0 => "Frito".into(), 1 => "1 vida".into(), l => format!("{l} vidas") });
            let k = s.vote.picked[i].map_or(0, |k| k + 1);
            table.button(i, match (s.stage, hit) {
                (_, true) if c.lives == 0 => "¡Frito! Te has quedado sin vidas".into(),
                (_, true) => format!("¡El {k} estaba repetido! Pierdes una vida"),
                _ if c.crowned => "¡Empate en lo más alto!".into(),
                _ if c.lives == 0 => "Estás fuera. ¡A mirar!".into(),
                (Stage::Walk, _) => format!("Has elegido el {k}…"),
                _ => "¡Te has librado!".to_string(),
            }, false);
        }
    }
    let mut heads = vec![None; n];
    for (a, mut at, mut anim, reflected) in &mut actors {
        let i = a.0;
        if s.out[i] {
            // Los fritos animan desde la primera fila, a un lado.
            let side = if i % 2 == 0 { -1.0f32 } else { 1.0 };
            at.translation = Vec3::new(side * (6.6 + 0.5 * (i / 2) as f32), 0.0, 2.3 - 0.75 * (i / 2) as f32);
            at.rotation = Quat::from_rotation_y(-side * 0.7);
            anim.play(Anim::Sad);
            heads[i] = Some((at.translation, 0));
            continue;
        }
        let hit = s.hit.contains(&i);
        match s.stage {
            Stage::Vote => walk(&mut at, &mut anim, lounge(i, n), dt, if s.vote.picked[i].is_some() { Anim::Idle } else { Anim::Think }),
            Stage::Walk => walk(&mut at, &mut anim, stand_at(i, &s.vote.picked, m), dt, Anim::Idle),
            Stage::After => anim.play(if !hit { Anim::Cheer } else if s.t < 0.95 { Anim::Shock } else { Anim::Sad }),
            Stage::End => anim.play(if s.all[i].lives > 0 || s.all[i].crowned { Anim::Party } else { Anim::Sad }),
        }
        if !reflected {
            heads[i] = Some((at.translation, s.all[i].lives));
        }
    }
    for (p, mut at) in &mut parts {
        match *p {
            Part::Heart(i, k) => match heads[i] {
                Some((h, l)) if k < l => {
                    at.translation = h + Vec3::new((k as f32 - (l as f32 - 1.0) / 2.0) * 0.36, 2.12 + 0.03 * (clock * 4.0 + k as f32).sin(), 0.0);
                    at.rotation = Quat::from_rotation_y(0.35 * (clock * 2.0 + k as f32).sin());
                    at.scale = Vec3::ONE;
                }
                _ => at.scale = Vec3::splat(0.001),
            },
            Part::Ring(i) => if let Some((h, _)) = heads[i] {
                at.translation = h.with_y(0.0);
            },
            Part::Bolt(i) => {
                let on = s.stage == Stage::After && s.hit.contains(&i) && s.t < 0.85 && (s.t * 22.0).sin() > -0.45;
                at.scale = if on { Vec3::new(1.0, 1.0, 1.0) } else { Vec3::splat(0.001) };
                if on && let Some((h, _)) = heads[i] {
                    at.translation = h;
                    at.rotation = Quat::from_rotation_y((s.t * 14.0).floor() * 1.9);
                }
            }
        }
    }
}

pub fn miniature(kit: &mut Kit, kids: &mut Vec<Entity>) -> (Vec3, Vec3, f32, Color) {
    kids.extend(scenery(kit, 4));
    let glow = kit.mats.glow.clone();
    let picks = [Some(1), Some(1), Some(3)];
    for i in 0..3 {
        let p = stand_at(i, &picks, 4);
        kids.push(kit.avatar_playing(&dressed(i + 1, [5, 2, 0][i]), Transform::from_translation(p).with_scale(Vec3::splat(1.1)), if i < 2 { Anim::Shock } else { Anim::Cheer }, i as f32));
        if i < 2 {
            kids.push(kit.geo(bolt_mesh(), &glow, Transform::from_translation(p)));
        }
    }
    (Vec3::new(0.0, 3.1, 9.0), Vec3::new(0.2, 1.75, -1.2), 0.58, hex(0x3a2a8a))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cast(n: usize) -> Vec<Contestant> {
        vec![Contestant { lives: LIVES, ..default() }; n]
    }

    #[test]
    fn repeated_numbers_cost_one_of_three_lives() {
        let mut all = cast(4);
        assert_eq!(resolve(&mut all, &[Some(2), Some(0), Some(2), Some(1)], None), [0, 2]);
        assert_eq!(all.iter().map(|c| c.lives).collect::<Vec<_>>(), [2, 3, 2, 3]);
        assert_eq!(resolve(&mut all, &[Some(0), Some(1), Some(2), Some(3)], None), Vec::<usize>::new());
        // Los tres iguales pierden una cada uno, no más.
        assert_eq!(resolve(&mut all, &[Some(1); 4], None).len(), 4);
        assert_eq!(all.iter().map(|c| c.lives).collect::<Vec<_>>(), [1, 2, 1, 2]);
    }

    #[test]
    fn last_one_standing_or_most_lives_after_six_rounds() {
        let mut all = cast(3);
        for r in 1..=3 {
            let hit = resolve(&mut all, &[Some(0), Some(0), Some(1)], None);
            assert_eq!(settle(&mut all, &hit, r, 0), if r < 3 { Verdict::Next } else { Verdict::Over });
        }
        assert_eq!(outcomes(&all).iter().map(|o| o.place).collect::<Vec<_>>(), [2, 2, 1]);
        assert_eq!(outcomes(&all)[0].detail, "Frito en la ronda 3");
        let mut all = [Contestant { lives: 2, rounds: 6, hits: 1, ..default() }, Contestant { lives: 3, rounds: 6, ..default() }];
        assert_eq!([ROUNDS - 1, ROUNDS].map(|r| settle(&mut all, &[], r, 0)), [Verdict::Next, Verdict::Over]);
        assert_eq!(outcomes(&all)[1].place, 1);
    }

    /// El caso que dejaba la partida sin ganador: los dos últimos, con una vida, coinciden.
    #[test]
    fn two_finalists_falling_together_go_to_sudden_death() {
        let last = Contestant { lives: 1, rounds: 3, hits: 2, ..default() };
        let mut all = [last, last, Contestant { rounds: 1, hits: 3, ..default() }];
        let same = [Some(0), Some(0), None];
        let hit = resolve(&mut all, &same, None);
        assert_eq!(settle(&mut all, &hit, 4, 0), Verdict::Sudden);
        assert_eq!(all.map(|c| c.lives), [1, 1, 0], "solo vuelven los finalistas");
        // Si vuelven a caer, queda otra; a la segunda, ganan los dos.
        let hit = resolve(&mut all, &same, None);
        assert_eq!(settle(&mut all, &hit, 5, 1), Verdict::Sudden);
        let hit = resolve(&mut all, &same, None);
        assert_eq!(settle(&mut all, &hit, 6, 2), Verdict::Over);
        assert_eq!(outcomes(&all).iter().map(|o| o.place).collect::<Vec<_>>(), [1, 1, 3]);
    }

    #[test]
    fn sudden_death_ends_even_if_nobody_falls() {
        let last = Contestant { lives: 1, rounds: 5, hits: 3, ..default() };
        let mut all = [last, last];
        let hit = resolve(&mut all, &[Some(0), Some(1)], None);
        assert_eq!(settle(&mut all, &hit, 7, 1), Verdict::Next);
        assert_eq!(settle(&mut all, &hit, 8, 2), Verdict::Over);
        assert_eq!(outcomes(&all).iter().map(|o| o.place).collect::<Vec<_>>(), [1, 1]);
    }

    /// Mismas vidas al llegar al tope: decide quién se ha llevado menos calambrazos.
    #[test]
    fn the_round_limit_breaks_ties_by_clashes() {
        let mut all = [Contestant { lives: 1, rounds: 6, hits: 3, ..default() }, Contestant { lives: 1, rounds: 6, hits: 2, ..default() }];
        assert_eq!(settle(&mut all, &[], ROUNDS, 0), Verdict::Over);
        assert_eq!(outcomes(&all).iter().map(|o| o.place).collect::<Vec<_>>(), [2, 1]);
        all[0].hits = 2;
        assert_eq!(outcomes(&all).iter().map(|o| o.place).collect::<Vec<_>>(), [1, 1], "idénticos: comparten");
    }

    #[test]
    fn eliminated_players_never_clash() {
        assert_eq!(clashes(&[None, None, Some(1), Some(0)]), Vec::<usize>::new());
        // Ni siquiera si se colara una elección vieja suya.
        let mut all = cast(3);
        all[0].lives = 0;
        assert_eq!(resolve(&mut all, &[Some(1), Some(1), Some(0)], None), Vec::<usize>::new());
        assert_eq!(all.iter().map(|c| c.lives).collect::<Vec<_>>(), [0, 3, 3]);
    }

    /// Miles de partidas al azar: siempre acaban, y siempre con alguien en lo más alto.
    #[test]
    fn every_game_ends_with_a_winner() {
        for k in 0..4000 {
            let n = 1 + k % 8;
            let (mut all, mut round, mut sudden) = (cast(n), 1, 0);
            loop {
                let picks: Vec<_> = (0..n).map(|_| Some(rand::random_range(0..numbers(n) as u8))).collect();
                let hit = resolve(&mut all, &picks, (n == 1).then_some(0));
                match settle(&mut all, &hit, round, sudden) {
                    Verdict::Over => break,
                    Verdict::Sudden => sudden += 1,
                    Verdict::Next => sudden += u32::from(sudden > 0),
                }
                round += 1;
            }
            assert!(round <= ROUNDS + SUDDEN, "{round} rondas");
            assert!(outcomes(&all).iter().any(|o| o.place == 1));
        }
    }

    #[test]
    fn alone_you_play_against_the_machine() {
        let mut all = cast(1);
        assert_eq!(resolve(&mut all, &[Some(1)], Some(1)), [0]);
        assert_eq!(resolve(&mut all, &[Some(1)], Some(2)), Vec::<usize>::new());
        assert_eq!([2, ROUNDS].map(|r| settle(&mut all, &[], r, 0)), [Verdict::Next, Verdict::Over]);
    }

    #[test]
    fn bots_vary_their_number() {
        assert!((0..200).all(|_| pick(Difficulty::Hard, 2, 5) != 2));
        assert!((0..200).all(|_| pick(Difficulty::Easy, 0, 2) < 2));
    }
}
