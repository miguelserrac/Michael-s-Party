//! Escaleras traicioneras: 1, 3 o 5 escalones en secreto; quien coincide, no sube.

use super::decor::*;
use super::shared::flurry;
use super::table::*;
use super::vote::Vote;
use super::*;
use crate::avatar::{Anim, AvatarAnim};
use crate::booth::dressed;
use crate::network::Choice;
use crate::props;
use crate::textures::Tex;

const TOP: u32 = 17;
const OPTIONS: [u32; 3] = [1, 3, 5];
const THINK: f32 = 8.0;
/// Rondas como mucho: con ocho jugadores se coincide a menudo.
const ROUNDS: u32 = 7;
const RISE: f32 = 0.4;
const DEEP: f32 = 0.62;
/// Segundos por escalón al subir.
const HOP: f32 = 0.17;

/// Cuánto sube cada uno: lo que eligió, salvo que otro eligiera lo mismo.
fn climbs(picks: &[Option<u8>]) -> Vec<u32> {
    picks
        .iter()
        .map(|p| match p {
            Some(k) if picks.iter().filter(|o| *o == p).count() == 1 => OPTIONS[*k as usize],
            _ => 0,
        })
        .collect()
}

/// Lo que elige una CPU: al azar, golosa o mirando lo que le falta y lo que les falta a los
/// demás.
fn strategy(level: Difficulty, steps: &[u32], i: usize) -> u8 {
    let left = TOP.saturating_sub(steps[i]);
    let weights: [f32; 3] = match level {
        Difficulty::Easy => [1.0, 1.0, 1.0],
        Difficulty::Medium => [0.75, 1.0, 1.35],
        Difficulty::Hard => match left {
            // Con uno o tres basta para ganar: mejor el número que menos se espera.
            0..=1 => [1.5, 0.9, 0.6],
            2..=3 => [0.2, 1.5, 0.9],
            // Los demás se tiran a por el 5: el 3 suele quedar libre.
            _ => [0.9, 1.35, 1.0],
        },
    };
    let mut r = rand::random::<f32>() * weights.iter().sum::<f32>();
    for (k, w) in weights.iter().enumerate() {
        r -= w;
        if r <= 0.0 {
            return k as u8;
        }
    }
    2
}

#[derive(Resource)]
struct Temple {
    vote: Vote,
    steps: Vec<u32>,
    climb: Vec<u32>,
    round: u32,
    /// Segundos desde que se enseñaron las elecciones.
    reveal: Option<f32>,
    hops: Vec<u32>,
    /// Altura que se ve, en escalones.
    y: Vec<f32>,
}

pub fn plugin(app: &mut App) {
    install(app, MinigameId::StrategySteps, setup, play);
}

/// Sitio de un jugador en el escalón `s` (0 es el suelo).
fn place(s: f32, x: f32) -> Vec3 {
    let hop = (s.fract() * std::f32::consts::PI).sin();
    Vec3::new(x * (1.0 - 0.012 * s), s.floor() * RISE + s.fract() * RISE + 0.24 * hop, 0.55 - s * DEEP)
}

fn gap(n: usize) -> f32 {
    (10.4 / n as f32).min(1.75)
}

/// Templo antiguo en la jungla: escalinata, columnas, antorchas, enredaderas y trofeo.
fn scenery(kit: &mut Kit) -> Vec<Entity> {
    // Lo alto de cada pretil: uno de cada dos lleva columna y antorcha.
    let parapet = |s: f32, k: usize| {
        let step = 1.5 + k as f32 * 3.6;
        Vec3::new(s * 6.75, step * RISE + 0.6, 0.3 - step * DEEP - 0.4)
    };
    let set = kit.scenery("strategy_steps", 0, || {
        let mut g = Geo::new();
        ground(&mut g, Tex::Grass, -0.02, 60.0, hex(0xc9dc8a));
        g.tex(Tex::Cobble).block(Vec3::new(0.0, 0.0, 2.6), Vec3::new(7.4, 0.03, 2.9), hex(0xf0e2c4));
        let w = 6.1;
        for s in 1..=TOP {
            let y = s as f32 * RISE;
            let z = -(s as f32) * DEEP + 0.24;
            let c = if s == TOP { hex(0xffe08a) } else if s % 5 == 0 { hex(0xf6d8a6) } else if s % 2 == 0 { hex(0xe9d9ba) } else { hex(0xdcc9a6) };
            g.tex(Tex::Masonry).rounded_box(Vec3::new(0.0, y / 2.0, z), Vec3::new(w, y / 2.0, DEEP / 2.0 + 0.02), 0.03, c);
            // Greca tallada en cada contrahuella.
            for k in 0..13 {
                g.tex(Tex::Concrete).block(Vec3::new((k as f32 - 6.0) * 0.9, y - RISE * 0.5, z + DEEP / 2.0 + 0.025), Vec3::new(0.27, 0.05, 0.012), lighten(c, 0.3));
            }
            // Alfombra de gala por el centro.
            g.tex(Tex::Velvet).block(Vec3::new(0.0, y + 0.012, z), Vec3::new(1.25, 0.012, DEEP / 2.0 + 0.045), hex(0xc23a4a));
            g.block(Vec3::new(0.0, y - RISE * 0.5, z + DEEP / 2.0 + 0.035), Vec3::new(1.25, RISE * 0.5, 0.012), hex(0xb03044));
            for d in [-1.0f32, 1.0] {
                g.tex(Tex::Metal).block(Vec3::new(d * 1.25, y + 0.016, z), Vec3::new(0.06, 0.016, DEEP / 2.0 + 0.05), hex(0xf2c14e));
                g.block(Vec3::new(d * 1.25, y - RISE * 0.5, z + DEEP / 2.0 + 0.04), Vec3::new(0.06, RISE * 0.5, 0.014), hex(0xf2c14e));
            }
            // Marcas cada cinco escalones.
            if s % 5 == 0 || s == TOP {
                for d in [-1.0f32, 1.0] {
                    g.append(&star(0.16, hex(0xffc93a)), xyz(d * (w - 0.3), y - RISE * 0.45, z + DEEP / 2.0 + 0.05));
                }
            }
        }
        let (ty, tz) = (TOP as f32 * RISE, -(TOP as f32) * DEEP);
        // Terraza de arriba, con el trofeo en su pedestal y el frontón detrás.
        g.tex(Tex::Masonry).block(Vec3::new(0.0, ty / 2.0, tz - 3.0), Vec3::new(8.6, ty / 2.0, 3.0), hex(0xe2cfac));
        g.tex(Tex::Masonry).lathe(Vec3::new(0.0, ty, tz - 1.9), &[(1.1, 0.0), (1.1, 0.2), (0.75, 0.3), (0.62, 0.9), (0.85, 1.05), (0.85, 1.2), (0.0, 1.2)], 32, hex(0xffcf5a));
        g.append(&trophy(), Transform::from_xyz(0.0, ty + 1.2, tz - 1.9).with_scale(Vec3::splat(1.15)));
        for x in [-7.2f32, -4.6, 4.6, 7.2] {
            g.append(&column(5.0, 0.42, hex(0xefdfbf)), xyz(x, ty, tz - 3.6));
        }
        g.tex(Tex::Masonry).rounded_box(Vec3::new(0.0, ty + 5.2, tz - 3.6), Vec3::new(8.3, 0.25, 0.75), 0.05, hex(0xefdfbf));
        g.prism(&[Vec2::new(-8.3, 0.0), Vec2::new(8.3, 0.0), Vec2::new(0.0, 2.5)], 1.2, xyz(0.0, ty + 5.45, tz - 3.6), hex(0xe6d3ae));
        g.append(&star(0.75, hex(0xffc93a)), xyz(0.0, ty + 6.35, tz - 2.95));
        // Pretiles escalonados con columnas, antorchas y enredaderas.
        for s in [-1.0f32, 1.0] {
            for k in 0..5 {
                let step = 1.5 + k as f32 * 3.6;
                let (y, z) = (step * RISE, 0.3 - step * DEEP);
                g.tex(Tex::Masonry).rounded_box(Vec3::new(s * 6.75, (y + 0.6) / 2.0, z - 0.7), Vec3::new(0.6, (y + 0.6) / 2.0, 1.12), 0.06, hex(0xd6c19c));
                let at = parapet(s, k);
                if k % 2 == 0 {
                    g.append(&column(2.3, 0.3, hex(0xefdfbf)), Transform::from_translation(at));
                    g.append(&props::torch(), Transform::from_translation(at + Vec3::Y * 2.35).with_scale(Vec3::splat(1.15)));
                } else {
                    // Ídolo sonriente de piedra.
                    g.tex(Tex::Rock).rounded_box(at + Vec3::Y * 0.6, Vec3::new(0.42, 0.6, 0.38), 0.16, hex(0xc9c0a4));
                    for e in [-1.0f32, 1.0] {
                        g.tex(Tex::Plain).ellipsoid_res(at + Vec3::new(e * 0.16, 0.78, 0.37), Vec3::new(0.08, 0.1, 0.05), hex(0x4f8f7a), 14, 8);
                    }
                    g.tex(Tex::Rock).rounded_box(at + Vec3::new(0.0, 0.42, 0.39), Vec3::new(0.24, 0.07, 0.04), 0.03, hex(0x7a7260));
                    g.rounded_box(at + Vec3::Y * 1.24, Vec3::new(0.5, 0.09, 0.46), 0.04, hex(0xd8a84a));
                }
                for v in 0..4 {
                    let x = s * (6.2 + 0.36 * v as f32);
                    let hang = 0.5 + 0.9 * dice(k * 5 + v);
                    let top = Vec3::new(x, y + 0.62, z + 0.44);
                    g.tex(Tex::Bark).tube(&[top, top - Vec3::Y * hang * 0.5 + Vec3::X * 0.05, top - Vec3::Y * hang], 0.025, hex(0x6fa048));
                    for l in 0..4 {
                        g.tex(Tex::Leaf).ellipsoid_res(top - Vec3::Y * hang * (l as f32 + 0.5) / 4.0 + Vec3::new(0.07 * if l % 2 == 0 { 1.0 } else { -1.0 }, 0.0, 0.03), Vec3::new(0.12, 0.08, 0.03), mix(hex(0x4f9b45), hex(0x9bd65a), dice(l + v)), 10, 6);
                    }
                }
            }
        }
        // Dos cabezotas de piedra guardan la entrada, con musgo por sombrero.
        for s in [-1.0f32, 1.0] {
            let mut h = Geo::new();
            let stone = hex(0xe6dcc0);
            h.tex(Tex::Concrete).rounded_box(Vec3::Y * 1.35, Vec3::new(0.95, 1.35, 0.8), 0.32, stone);
            h.rounded_box(Vec3::new(0.0, 1.95, 0.72), Vec3::new(0.86, 0.16, 0.22), 0.12, lighten(stone, 0.15));
            h.rounded_box(Vec3::new(0.0, 1.35, 0.86), Vec3::new(0.2, 0.42, 0.24), 0.14, lighten(stone, 0.1));
            h.rounded_box(Vec3::new(0.0, 0.62, 0.8), Vec3::new(0.52, 0.16, 0.1), 0.08, hex(0x5a5244));
            for e in [-1.0f32, 1.0] {
                h.tex(Tex::Lamp).ellipsoid_res(Vec3::new(e * 0.44, 1.62, 0.78), Vec3::new(0.17, 0.13, 0.08), hex(0x6affc8), 16, 9);
                h.tex(Tex::Concrete).rounded_box(Vec3::new(e * 1.0, 1.4, 0.0), Vec3::new(0.14, 0.62, 0.3), 0.1, stone);
            }
            h.tex(Tex::Leaf).ellipsoid(Vec3::Y * 2.68, Vec3::new(1.02, 0.24, 0.86), hex(0x6fae48));
            g.append(&h, put(s * 5.55, 0.0, 1.5, -s * 0.35, 0.62));
        }
        // Muro de selva: copas grandes que cierran el fondo.
        for k in 0..26usize {
            let s = if k % 2 == 0 { -1.0f32 } else { 1.0 };
            let at = Vec3::new(s * (11.0 + 0.9 * (k / 2) as f32 + 3.0 * dice(k + 60)), 0.0, -6.0 - 1.4 * (k / 2) as f32);
            g.append(&props::tree(mix(hex(0x2f7a3c), hex(0x5fa844), dice(k + 8)), k as f32 + 0.5), put(at.x, 0.0, at.z, k as f32, 2.9 + 1.2 * dice(k + 13)));
        }
        // Selva y ruinas alrededor.
        for k in 0..30usize {
            let s = if k % 2 == 0 { -1.0 } else { 1.0 };
            let at = Vec3::new(s * (8.6 + 9.0 * dice(k)), 0.0, 3.0 - 18.0 * dice(k + 40));
            match k % 5 {
                0 | 1 => g.append(&props::tree(mix(hex(0x4f9b3c), hex(0x8fca4e), dice(k)), k as f32), put(at.x, 0.0, at.z, k as f32, 1.4 + 0.6 * dice(k + 3))),
                2 => g.append(&props::palm(s * 0.6), put(at.x, 0.0, at.z, 0.0, 1.2)),
                3 => g.append(&column(1.2 + 1.6 * dice(k), 0.36, hex(0xe0cfae)), Transform::from_translation(at)),
                _ => g.append(&props::bush(hex(0x6ab04a), k as f32), put(at.x, 0.0, at.z, 0.0, 1.7)),
            };
        }
        for s in [-1.0f32, 1.0] {
            g.append(&props::flowers(hex(0xff8ac0), s), put(s * 6.4, 0.0, 3.8, 0.0, 1.5));
            g.append(&props::flowers(hex(0xffd23a), s + 3.0), put(s * 7.9, 0.0, 2.6, 0.0, 1.4));
        }
        hills(&mut g, Tex::Grass, 0.0, -46.0, hex(0xa8c86a));
        g
    });
    let mut kids = vec![set];
    kids.extend(crate::sky::spawn(kit, hex(0xffd2a0), hex(0x5a86dc)));
    // Rayos de sol entre las copas y polen dorado.
    let light = light_material(kit);
    for (k, x) in [-9.0f32, -4.5, 3.5, 8.5].into_iter().enumerate() {
        let base = Quat::from_rotation_z(0.5) * Quat::from_rotation_x(0.12);
        let e = kit.geo(beam(hex(0x8a7440), 17.0, 1.7), &light, xyz(x - 5.0, 15.0, -5.0 - 1.3 * k as f32).with_rotation(base));
        kit.commands.entity(e).insert((NotShadowCaster, Sway { base, axis: Vec3::Z, amp: 0.035, speed: 0.35, phase: k as f32 * 1.6 }));
        kids.push(e);
    }
    kids.extend(flurry(kit, 60, hex(0xffe88a), Vec3::new(8.0, 9.0, 7.0), -0.16, 0.035));
    let glow = kit.mats.glow.clone();
    for k in 0..6usize {
        let f = parapet(if k < 3 { -1.0 } else { 1.0 }, 2 * (k % 3)) + Vec3::Y * 3.55;
        let e = kit.geo(props::flame(), &glow, Transform::from_translation(f - Vec3::Y * 0.12).with_scale(Vec3::splat(1.3)));
        kit.commands.entity(e).insert((NotShadowCaster, Sway { base: Quat::IDENTITY, axis: Vec3::Z, amp: 0.13, speed: 7.0, phase: k as f32 }));
        kids.push(e);
        if k % 3 != 1 {
            kids.push(lamp(kit, f + Vec3::new(0.0, 0.3, 0.5), hex(0xffa94a), 160_000.0, 7.0));
        }
    }
    kids
}

/// Encuadra desde el más rezagado hasta el que va en cabeza.
fn camera(y: &[f32]) -> Framing {
    let low = y.iter().copied().fold(TOP as f32, f32::min);
    let high = y.iter().copied().fold(0.0, f32::max);
    let (mid, spread) = ((low + high) / 2.0, high - low);
    let look = Vec3::new(0.0, mid * RISE + 1.75, -mid * DEEP - 1.6);
    (look + Vec3::new(0.0, 0.37, 1.0) * (13.2 + spread * 0.62), look, 0.6)
}

fn setup(mut kit: Kit, session: Res<Session>, mut rig: ResMut<CameraRig>) {
    let root = scene_root(&mut kit);
    let n = session.len();
    let mut kids = scenery(&mut kit);
    for (i, x) in row(n, gap(n)).into_iter().enumerate() {
        let e = player(&mut kit, &session, i, Transform::from_translation(place(0.0, x)), Anim::Idle);
        name_over(&mut kit, e, i, &session, 2.15);
        let mut h = Geo::new();
        halo(&mut h, Vec3::new(x, 0.03, 0.55), 0.46, i);
        kids.extend([e, kit.toy(h, Transform::IDENTITY)]);
    }
    kit.adopt(root, &kids);
    let top = Vec3::new(0.0, TOP as f32 * RISE, -(TOP as f32) * DEEP);
    premiere(&mut kit, &mut rig, &[(top + Vec3::new(2.4, 2.4, 3.6), top + Vec3::new(0.0, 2.2, -1.9), 0.62), (Vec3::new(1.4, 8.6, 5.0), Vec3::new(0.0, 6.2, -8.5), 0.64)], camera(&[0.0]));
    kit.commands.insert_resource(Temple { vote: Vote::new(n, THINK, false), steps: vec![0; n], climb: vec![0; n], round: 1, reveal: None, hops: vec![0; n], y: vec![0.0; n] });
}

fn play(mut kit: Kit, mut table: Table, mut s: ResMut<Temple>, mut actors: Query<(&Actor, &mut Transform, &mut AvatarAnim)>) {
    let s = &mut *s;
    let (n, dt, level) = (table.n(), table.dt(), table.level());
    let xs = row(n, gap(n));
    let Some(r) = s.reveal else {
        let options = OPTIONS.map(|k| Choice::new(k.to_string(), ["#3fae6a", "#3f8fe0", "#e0703a"][(k / 2) as usize]));
        let steps = s.steps.clone();
        let text = format!("Ronda {} · ¿Cuántos escalones subes?", s.round);
        if s.vote.run(&mut table, &mut kit, &options, &vec![true; n], &text, |i| strategy(level, &steps, i)) {
            s.climb = climbs(&s.vote.picked);
            s.reveal = Some(0.0);
            s.hops.fill(0);
            sfx(&mut kit.commands, Sfx::Go);
            for i in 0..n {
                let k = OPTIONS[s.vote.picked[i].unwrap_or(0) as usize];
                let clash = s.climb[i] == 0;
                pop_text(&mut kit, place(steps[i] as f32, xs[i]) + Vec3::Y * 2.95, &k.to_string(), 62.0, if clash { hex(0x8a8f9c) } else { accent(i) }, 1.15);
            }
        }
        for (a, mut at, mut anim) in &mut actors {
            at.translation = place(s.steps[a.0] as f32, xs[a.0]);
            anim.play(if s.vote.picked[a.0].is_some() { Anim::Idle } else { Anim::Think });
        }
        return;
    };
    let now = r + dt;
    s.reveal = Some(now);
    // Primero se ven los números; quien coincide se lleva un chasco y los demás, a subir.
    let start = 0.9;
    if r < start && now >= start {
        let mut clash = false;
        for i in 0..n {
            if s.climb[i] == 0 {
                clash = true;
                jolt(&mut kit, i);
                burst(&mut kit, place(s.steps[i] as f32, xs[i]) + Vec3::Y * 0.3, hex(0xcbbf9f), 9, 0.1, 2.0);
            }
        }
        if clash {
            sfx(&mut kit.commands, Sfx::Bonk);
        }
    }
    for i in 0..n {
        let goal = (s.steps[i] + s.climb[i]).min(TOP);
        let d = ((now - start).max(0.0) / HOP).min((goal - s.steps[i]) as f32);
        s.y[i] = s.steps[i] as f32 + d;
        if d.floor() as u32 > s.hops[i] {
            s.hops[i] = d.floor() as u32;
            sfx(&mut kit.commands, Sfx::Hop);
            if s.y[i] >= TOP as f32 {
                hooray(&mut kit, place(TOP as f32, xs[i]) + Vec3::Y * 1.6);
            }
        }
        table.score(i, format!("{} de {TOP}", s.y[i].floor() as u32));
        let k = OPTIONS[s.vote.picked[i].unwrap_or(0) as usize];
        table.button(i, if s.climb[i] == 0 { format!("¡Alguien más eligió {k}! No subes") } else { format!("¡Subes {k}!") }, false);
    }
    table.clock(if s.climb.iter().all(|c| *c == 0) { "¡No sube nadie!" } else { "¡Arriba!" });
    let stars: Vec<Vec3> = (0..n).filter(|i| s.y[*i] >= TOP as f32).map(|i| place(TOP as f32, xs[i])).collect();
    if stars.is_empty() {
        let (eye, look, fov) = camera(&s.y);
        table.rig.speed = 2.6;
        table.rig.aim(eye, look, fov);
    } else {
        gather(&mut table.rig, &stars, Vec3::new(0.0, 0.3, 1.0), 7.0);
    }
    for (a, mut at, mut anim) in &mut actors {
        let i = a.0;
        at.translation = place(s.y[i], xs[i]);
        let moving = s.y[i].fract() > 0.0;
        at.rotation = at.rotation.slerp(Quat::from_rotation_y(if moving { std::f32::consts::PI } else { 0.0 }), 1.0 - (-12.0 * dt).exp());
        anim.play(if now < start { Anim::Idle } else if moving { Anim::Run } else if s.y[i] >= TOP as f32 { Anim::Party } else if s.climb[i] == 0 { Anim::Sad } else { Anim::Cheer });
    }
    if now < start + HOP * 5.0 + 0.9 {
        return;
    }
    for i in 0..n {
        s.steps[i] = (s.steps[i] + s.climb[i]).min(TOP);
    }
    let won = s.steps.iter().any(|k| *k >= TOP);
    if won || s.round >= ROUNDS {
        for i in 0..n {
            if s.steps[i] >= TOP {
                table.record(i, s.round as f32);
            }
        }
        table.run.finish(outcomes(&s.steps));
        return;
    }
    s.round += 1;
    s.reveal = None;
    s.vote = Vote::new(n, THINK, false);
}

/// Quien esté más arriba; dos a la misma altura, empate.
fn outcomes(steps: &[u32]) -> Vec<Outcome> {
    places(&steps.iter().map(|s| -(*s as i32)).collect::<Vec<_>>())
        .into_iter()
        .zip(steps)
        .map(|(place, s)| Outcome { place, detail: if *s >= TOP { "¡Llegó al trofeo!".into() } else if *s == 1 { "1 escalón".into() } else { format!("{s} escalones") } })
        .collect()
}

pub fn miniature(kit: &mut Kit, kids: &mut Vec<Entity>) -> (Vec3, Vec3, f32, Color) {
    kids.extend(scenery(kit));
    for (i, (step, x)) in [(3.0, -2.6), (9.0, 0.2), (5.5, 2.7)].into_iter().enumerate() {
        let at = Transform::from_translation(place(step, x)).with_rotation(Quat::from_rotation_y([0.0, 0.3, 2.8][i]));
        kids.push(kit.avatar_playing(&dressed(i + 1, [6, 3, 0][i]), at.with_scale(Vec3::splat(1.25)), [Anim::Think, Anim::Cheer, Anim::Run][i], i as f32));
    }
    (Vec3::new(0.0, 6.2, 10.4), Vec3::new(0.0, 4.6, -5.0), 0.6, hex(0xa8dcf0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whoever_matches_does_not_climb() {
        // El 5 está repetido: solo sube quien eligió 3.
        assert_eq!(climbs(&[Some(2), Some(1), Some(2)]), [0, 3, 0]);
        assert_eq!(climbs(&[Some(0), Some(1), Some(2)]), [1, 3, 5]);
        assert_eq!(climbs(&[Some(0); 4]), [0; 4]);
        assert_eq!(climbs(&[Some(2)]), [5], "a solas siempre se sube");
        assert_eq!(climbs(&[None, None]), [0, 0]);
    }

    #[test]
    fn first_to_seventeen_wins() {
        let o = outcomes(&[12, TOP, 1, 12]);
        assert_eq!(o.iter().map(|o| o.place).collect::<Vec<_>>(), [2, 1, 4, 2]);
        assert_eq!(o[2].detail, "1 escalón");
    }

    #[test]
    fn every_bot_picks_a_real_option() {
        for level in [Difficulty::Easy, Difficulty::Medium, Difficulty::Hard] {
            let seen: std::collections::HashSet<u8> = (0..500).map(|k| strategy(level, &[k % 18, 4], 0)).collect();
            assert_eq!(seen.len(), 3, "{level:?}");
        }
    }

    #[test]
    fn steps_go_up_and_back() {
        for s in 0..TOP {
            let (a, b) = (place(s as f32, 1.0), place(s as f32 + 1.0, 1.0));
            assert!(b.y > a.y && b.z < a.z);
        }
    }
}
