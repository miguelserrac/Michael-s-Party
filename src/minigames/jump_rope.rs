//! Salto a la comba: dos combas gigantes, dos máquinas simpáticas y tres corazones.

use super::decor::*;
use super::shared::*;
use super::table::*;
use super::*;
use crate::avatar::{Anim, AvatarAnim};
use crate::booth::dressed;
use crate::props;
use crate::textures::Tex;

const SECONDS: f32 = 30.0;
const HEARTS: usize = 3;
/// Lo que dura un salto y a partir de cuándo libra la comba.
const AIR: f32 = 0.52;
const LIFT: f32 = 0.05;
const TOP: f32 = 1.05;
/// Media comba, altura de su eje y radio.
const SPAN: f32 = 2.75;
const AXIS: f32 = 1.5;
const RADIUS: f32 = 1.46;

/// Vueltas por segundo: acelera y, a ratos, cambia de ritmo.
fn spin(t: f32) -> f32 {
    let base = 0.56 + 0.5 * (t / SECONDS).min(1.0);
    base * (1.0 + 0.16 * (t * 0.75).sin() * (t / 8.0).min(1.0))
}

/// Un equipo saltando, sin escena.
#[derive(Clone, Debug)]
struct Squad {
    hearts: usize,
    /// Pasadas limpias.
    clean: u32,
}

impl Squad {
    /// La comba pasa por el suelo. Por muchos que tropiecen, se pierde un corazón como mucho.
    fn pass(&mut self, airborne: &[bool]) -> bool {
        let ok = airborne.iter().all(|a| *a);
        if ok {
            self.clean += 1;
        } else {
            self.hearts = self.hearts.saturating_sub(1);
        }
        ok
    }
}

/// Quién gana: más corazones y, a igualdad, más saltos limpios.
fn winner(s: &[Squad; 2]) -> Option<usize> {
    let k = |s: &Squad| (s.hearts, s.clean);
    (k(&s[0]) != k(&s[1])).then(|| (k(&s[1]) > k(&s[0])) as usize)
}

/// Con alguien más que pueda tropezar, el equipo grande salta una pizca más.
fn hang(teams: &Teams, side: usize) -> f32 {
    AIR + if teams.members(side).len() > teams.members(1 - side).len() { 0.04 } else { 0.0 }
}

#[derive(Resource)]
struct Yard {
    teams: Teams,
    squads: [Squad; 2],
    /// Vueltas dadas: la comba toca el suelo en cada número entero.
    turns: f32,
    jumped: Vec<f32>,
    tripped: Vec<f32>,
    /// Cuándo saltará cada CPU para la próxima pasada.
    plan: Vec<Option<f32>>,
    ropes: [Entity; 2],
    shades: [Entity; 2],
    cranks: [[Entity; 2]; 2],
    hearts: [Vec<Entity>; 2],
    ended: Option<f32>,
}

fn center(side: usize) -> f32 {
    (side as f32 * 2.0 - 1.0) * 3.9
}

pub fn plugin(app: &mut App) {
    install(app, MinigameId::JumpRope, setup, play);
}

/// Máquina que da a la comba: cuerpo redondo, cara contenta y ruedas.
fn machine(c: Color) -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Metal).lathe(Vec3::ZERO, &[(0.5, 0.0), (0.55, 0.12), (0.46, 0.3), (0.46, 1.9), (0.36, 2.2), (0.0, 2.32)], 26, c);
    g.torus(Vec3::Y * 0.42, 0.48, 0.05, CREAM).torus(Vec3::Y * 1.86, 0.48, 0.05, CREAM);
    for s in [-1.0f32, 1.0] {
        g.tex(Tex::Plain).ellipsoid(Vec3::new(s * 0.17, 1.62, 0.43), Vec3::new(0.12, 0.15, 0.07), Color::WHITE).ball(Vec3::new(s * 0.16, 1.61, 0.49), 0.055, COAL);
        g.ellipsoid(Vec3::new(s * 0.28, 1.4, 0.4), Vec3::new(0.07, 0.04, 0.04), hex(0xff9aa8));
    }
    let smile: Vec<Vec3> = (0..=8).map(|k| { let x = -0.15 + k as f32 * 0.0375; Vec3::new(x, 1.3 + 3.0 * x * x, 0.48) }).collect();
    g.tube(&smile, 0.022, COAL);
    g.tex(Tex::Metal).capsule(Vec3::Y * 2.3, Vec3::Y * 2.6, 0.03, 0.03, hex(0x8a92aa)).tex(Tex::Lamp).ball(Vec3::Y * 2.68, 0.11, GOLD);
    for k in 0..3 {
        g.tex(Tex::Lamp).ball(Vec3::new(-0.16 + 0.16 * k as f32, 0.95, 0.46), 0.055, four(k));
    }
    g
}

/// Comba en arco entre las dos máquinas, girando sobre X. En reposo cuelga hacia abajo.
fn rope(c: Color) -> Geo {
    let mut g = Geo::new();
    let line: Vec<Vec3> = (0..=30)
        .map(|k| {
            let u = k as f32 / 15.0 - 1.0;
            Vec3::new(u * SPAN, -RADIUS * (1.0 - u.powi(4)).powf(0.7), 0.0)
        })
        .collect();
    g.tex(Tex::Cloth).tube(&line, 0.07, c);
    for k in (2..29).step_by(3) {
        let d = (line[k + 1] - line[k - 1]).normalize();
        g.tex(Tex::Plain).torus_oriented(line[k], Quat::from_rotation_arc(Vec3::Y, d), 0.075, 0.03, Color::WHITE);
    }
    g
}

fn scenery(kit: &mut Kit) -> Vec<Entity> {
    let mut g = Geo::new();
    g.tex(Tex::Brick).block(Vec3::new(0.0, -0.1, 0.4), Vec3::new(9.4, 0.1, 5.6), hex(0xf0c49a));
    g.tex(Tex::Grass).disc(Vec3::Y * -0.13, 70.0, hex(0x8ad46a));
    for (k, c) in TEAM.into_iter().enumerate() {
        g.tex(Tex::Cloth).block(Vec3::new(center(k), 0.012, 0.0), Vec3::new(SPAN + 0.3, 0.014, 1.5), mix(c, Color::WHITE, 0.5));
        g.block(Vec3::new(center(k), 0.02, 0.0), Vec3::new(SPAN + 0.1, 0.014, 1.3), mix(c, Color::WHITE, 0.25));
        for s in [-1.0f32, 1.0] {
            g.append(&machine(c), xyz(center(k) + s * (SPAN + 0.62), 0.0, 0.0));
        }
    }
    // Casas de colores, guirnaldas y puestos.
    for k in 0..6usize {
        let c = [hex(0xffb39a), hex(0xffe08a), hex(0xaee0c8), hex(0xb8ccff), hex(0xffc2dc), hex(0xd8c4ff)][k];
        g.append(&house(4.0, 4.4 + 1.8 * dice(k + 2), c, k + 3), xyz(-12.0 + k as f32 * 4.8, 0.0, -9.6));
    }
    for s in [-1.0f32, 1.0] {
        bunting(&mut g, Vec3::new(s * 9.0, 5.0, -2.6), Vec3::new(0.0, 5.7, -5.4), 0.8);
        string_lights(&mut g, Vec3::new(s * 9.0, 5.6, 1.0), Vec3::new(0.0, 6.4, -5.4), 0.8);
        for (k, z) in [-2.8f32, 1.0].into_iter().enumerate() {
            g.tex(Tex::Wood).capsule(Vec3::new(s * 9.0, 0.0, z), Vec3::new(s * 9.0, 5.8, z), 0.11, 0.09, [TEAM[0], TEAM[1]][(s > 0.0) as usize]);
            g.append(&props::bush(hex(0x5fbf54), k as f32), put(s * 10.2, -0.1, z + 1.0, k as f32, 1.0));
        }
        g.append(&stand(5.0, 3, 7 + (s > 0.0) as usize * 33), put(s * 4.6, -0.1, -4.4, 0.0, 1.0));
        g.append(&bench(), put(s * 8.0, 0.0, 3.6, -s * 1.2, 1.0));
        for k in 0..5usize {
            g.append(&props::tree(mix(hex(0x55b54c), hex(0xffb35c), dice(k + 6) * 0.5), k as f32), put(s * (12.0 + 4.0 * dice(k)), -0.1, 4.0 - 4.0 * k as f32, k as f32, 1.6));
            g.append(&balloon(PLAYER_COLORS[(k * 2 + (s > 0.0) as usize) % 8]), put(s * (7.6 + 0.35 * k as f32), 1.6 + 0.4 * dice(k), -3.6, 0.0, 0.7));
        }
    }
    let mut kids = vec![kit.toy(g, Transform::IDENTITY)];
    kids.extend(crate::sky::spawn(kit, hex(0xe6f7ff), hex(0x45aef5)));
    kids
}

/// Sitio de cada saltador bajo su comba.
fn spot(teams: &Teams, i: usize) -> Vec3 {
    let side = teams.side(i);
    let m = teams.members(side).len();
    Vec3::new(center(side) + row(m, if m > 3 { 0.98 } else { 1.2 })[teams.seat(i)], 0.0, 0.0)
}

fn setup(mut kit: Kit, session: Res<Session>, run: Res<Run>, mut rig: ResMut<CameraRig>) {
    let root = scene_root(&mut kit);
    let n = session.len();
    let teams = run.teams(n);
    let mut kids = scenery(&mut kit);
    let shade = kit.materials.add(StandardMaterial { base_color: Color::srgba(0.12, 0.08, 0.16, 0.45), unlit: true, alpha_mode: AlphaMode::Blend, ..default() });
    let ropes = [0usize, 1].map(|s| kit.toy(rope(darken(TEAM[s], 0.1)), xyz(center(s), AXIS, 0.0)));
    let shades = [0usize, 1].map(|s| {
        let mut g = Geo::new();
        g.block(Vec3::ZERO, Vec3::new(SPAN * 0.92, 0.002, 0.13), Color::WHITE);
        kit.geo(g, &shade, xyz(center(s), 0.05, 0.0))
    });
    let cranks = [0usize, 1].map(|s| {
        [-1.0f32, 1.0].map(|w| {
            let mut g = Geo::new();
            g.tex(Tex::Metal).ball(Vec3::ZERO, 0.15, GOLD).capsule(Vec3::ZERO, Vec3::Y * -0.4, 0.07, 0.06, hex(0x8a92aa));
            kit.toy(g, xyz(center(s) + w * (SPAN + 0.1), AXIS, 0.0))
        })
    });
    let hearts = [0usize, 1].map(|s| hearts(&mut kit, HEARTS, Vec3::new(center(s), 4.2, 0.0), 0.62, TEAM[s]));
    kids.extend(ropes);
    kids.extend(shades);
    kids.extend(cranks.iter().flatten());
    kids.extend(hearts.iter().flatten());
    for i in 0..n {
        let e = player(&mut kit, &session, i, Transform::from_translation(spot(&teams, i)).with_scale(Vec3::splat(0.8)), Anim::Idle);
        team_mark(&mut kit, e, i, teams.side(i), &session, 2.3);
        kids.push(e);
    }
    kit.adopt(root, &kids);
    rig.cut_to(Vec3::new(0.0, 4.4, 12.4), Vec3::new(0.0, 1.9, 0.0), 0.62);
    let squad = Squad { hearts: HEARTS, clean: 0 };
    kit.commands.insert_resource(Yard {
        teams, squads: [squad.clone(), squad], turns: 0.35, jumped: vec![-9.0; n], tripped: vec![-9.0; n], plan: vec![None; n], ropes, shades, cranks, hearts, ended: None,
    });
}

fn play(mut kit: Kit, mut table: Table, mut s: ResMut<Yard>, mut actors: Query<(&Actor, &mut Transform, &mut AvatarAnim)>, mut tf: Query<&mut Transform, Without<Actor>>) {
    let s = &mut *s;
    let (n, t, dt, level) = (table.n(), table.t(), table.dt(), table.level());
    let live = s.ended.is_none();
    let mut jumps = table.pressed();
    if live {
        // Cada CPU calcula la próxima pasada en cuanto cae de la anterior.
        let left = (1.0 - s.turns.fract()) / spin(t);
        for i in (0..n).filter(|i| table.bot(*i)) {
            match s.plan[i] {
                None if left < 0.6 && t > s.jumped[i] + AIR => {
                    let asleep = rand::random::<f32>() < by_level(level, [0.035, 0.018, 0.007]);
                    s.plan[i] = Some(t + left - AIR * 0.5 + gauss(0.0, by_level(level, [0.085, 0.062, 0.042])) + if asleep { 0.4 } else { 0.0 });
                }
                Some(at) if t >= at => {
                    s.plan[i] = None;
                    jumps.push(i);
                }
                _ => {}
            }
        }
        for i in jumps {
            if t > s.jumped[i] + hang(&s.teams, s.teams.side(i)) + 0.04 {
                s.jumped[i] = t;
                sfx(&mut kit.commands, Sfx::Hop);
            }
        }
        let before = s.turns;
        s.turns += spin(t) * dt;
        if s.turns.floor() > before.floor() {
            for team in 0..2 {
                let all = s.teams.members(team);
                let air = hang(&s.teams, team);
                let up: Vec<bool> = all.iter().map(|i| (LIFT..air - LIFT).contains(&(t - s.jumped[*i]))).collect();
                if s.squads[team].pass(&up) {
                    burst(&mut kit, Vec3::new(center(team), 0.1, 0.3), hex(0xffe9b8), 5, 0.06, 1.4);
                    continue;
                }
                for (i, ok) in all.iter().zip(&up) {
                    if !ok {
                        s.tripped[*i] = t;
                        jolt(&mut kit, *i);
                    }
                }
                sfx(&mut kit.commands, Sfx::Bonk);
                pop_text(&mut kit, Vec3::new(center(team), 2.9, 0.4), "¡Tropezón!", 40.0, TEAM[team], 0.9);
                if let Some(e) = s.hearts[team].get(s.squads[team].hearts) {
                    burst(&mut kit, Vec3::new(center(team) + (s.squads[team].hearts as f32 - 1.0) * 0.71, 4.2, 0.0), TEAM[team], 14, 0.12, 2.6);
                    if let Ok(mut h) = tf.get_mut(*e) {
                        h.scale = HIDDEN;
                    }
                }
            }
            sfx(&mut kit.commands, Sfx::Whoosh);
        }
        if t >= SECONDS || s.squads.iter().any(|q| q.hearts == 0) {
            s.ended = Some(t);
            sfx(&mut kit.commands, Sfx::Fanfare);
        }
    }
    let won = winner(&s.squads);
    if live && s.ended.is_some() {
        for team in 0..2 {
            if won.is_none_or(|w| w == team) {
                hooray(&mut kit, Vec3::new(center(team), 2.6, 0.4));
            }
        }
    }
    // Baja por delante, barre el suelo hacia atrás y sube.
    let a = if s.ended.is_some() { 0.0 } else { s.turns.fract() * std::f32::consts::TAU };
    let q = Quat::from_rotation_x(a);
    for team in 0..2 {
        if let Ok(mut p) = tf.get_mut(s.ropes[team]) {
            p.rotation = q;
        }
        for e in s.cranks[team] {
            if let Ok(mut p) = tf.get_mut(e) {
                p.rotation = q;
            }
        }
        if let Ok(mut p) = tf.get_mut(s.shades[team]) {
            // La sombra se ensancha cuando la comba está arriba: así se ve venir.
            let low = 0.5 + 0.5 * a.cos();
            p.translation.z = (q * Vec3::NEG_Y).z * RADIUS;
            p.scale = Vec3::new(1.0, 1.0, 1.0 + 2.0 * (1.0 - low));
        }
        for (k, e) in s.hearts[team].iter().enumerate() {
            if k < s.squads[team].hearts && let Ok(mut p) = tf.get_mut(*e) {
                p.scale = Vec3::splat(0.62 * (1.0 + 0.06 * (t * 5.0 + k as f32).sin()));
            }
        }
    }
    for (a, mut p, mut anim) in &mut actors {
        let i = a.0;
        let team = s.teams.side(i);
        let home = spot(&s.teams, i);
        let air = hang(&s.teams, team);
        let k = (t - s.jumped[i]) / air;
        let trip = t < s.tripped[i] + 0.5;
        p.translation = home + Vec3::Y * if k < 1.0 && live { TOP * 4.0 * k * (1.0 - k) } else { 0.0 };
        anim.play(if s.ended.is_some() {
            if won.is_none_or(|w| w == team) { Anim::Party } else { Anim::Sad }
        } else if trip {
            Anim::Slip
        } else if k < 1.0 {
            Anim::Jump
        } else {
            Anim::Idle
        });
    }
    table.clock(match s.ended {
        Some(_) => won.map_or("¡Empate!".into(), |w| format!("¡Gana el equipo {}!", TEAM_NAME[w].to_lowercase())),
        None => format!("{}", (SECONDS - t).max(0.0).ceil()),
    });
    for i in 0..n {
        let q = &s.squads[s.teams.side(i)];
        table.score(i, format!("{} · {}", match q.hearts { 0 => "Sin vidas".into(), 1 => "1 vida".into(), h => format!("{h} vidas") }, q.clean));
        table.button(i, if live { "Salta justo antes de que llegue la comba" } else { "¡Mira la tele!" }, live);
    }
    if s.ended.is_some_and(|e| t > e + 2.4) {
        (0..n).for_each(|i| table.record(i, s.squads[s.teams.side(i)].clean as f32));
        let detail = [0usize, 1].map(|k| {
            let q = &s.squads[k];
            format!("{} saltos, {}", q.clean, match q.hearts { 0 => "sin corazones".into(), 1 => "1 corazón".into(), h => format!("{h} corazones") })
        });
        table.run.finish(s.teams.outcomes(won, detail));
    }
}

pub fn miniature(kit: &mut Kit, kids: &mut Vec<Entity>) -> (Vec3, Vec3, f32, Color) {
    kids.extend(scenery(kit));
    for team in 0..2usize {
        kids.push(kit.toy(rope(darken(TEAM[team], 0.1)), xyz(center(team), AXIS, 0.0).with_rotation(Quat::from_rotation_x([0.35, 2.7][team]))));
        for (k, x) in row(2, 1.4).into_iter().enumerate() {
            let i = team * 2 + k;
            kids.push(kit.avatar_playing(&dressed(i, [0, 5, 6, 1][i]), xyz(center(team) + x, [0.75, 0.0][team], 0.0), [Anim::Jump, Anim::Idle][team], i as f32 * 0.3));
        }
    }
    (Vec3::new(-1.6, 3.2, 9.4), Vec3::new(-0.6, 1.7, 0.0), 0.62, hex(0xffc46a))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pass_costs_one_heart_at_most() {
        let mut q = Squad { hearts: 3, clean: 0 };
        assert!(q.pass(&[true; 4]) && q.hearts == 3 && q.clean == 1);
        assert!(!q.pass(&[false; 4]) && q.hearts == 2, "cuatro tropiezos a la vez son uno");
        assert!(!q.pass(&[true, false]) && q.hearts == 1 && q.clean == 1);
        q.pass(&[false]);
        q.pass(&[false]);
        assert_eq!(q.hearts, 0);
    }

    #[test]
    fn hearts_first_then_clean_jumps() {
        let s = |a: (usize, u32), b: (usize, u32)| winner(&[Squad { hearts: a.0, clean: a.1 }, Squad { hearts: b.0, clean: b.1 }]);
        assert_eq!(s((3, 5), (2, 20)), Some(0));
        assert_eq!(s((2, 19), (2, 20)), Some(1));
        assert_eq!(s((2, 20), (2, 20)), None);
    }

    #[test]
    fn there_is_always_time_to_land_between_turns() {
        assert!(spin(SECONDS) > 1.4 * spin(0.0));
        for k in 0..600 {
            assert!(1.0 / spin(k as f32 * 0.05) > AIR + 0.25, "a los {} s", k as f32 * 0.05);
        }
    }
}
