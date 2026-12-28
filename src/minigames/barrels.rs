//! Barriles: frena el tuyo lo más cerca posible de la cabeza sin que te aplaste.

use bevy::prelude::*;

use super::decor::{grove, hay, house, put};
use super::*;
use crate::avatar::build::TOP;
use crate::avatar::{Anim, AvatarAnim};
use crate::props;
use crate::textures::Tex;
use crate::ui::world::{WorldLabel, tag};

pub const ROUNDS: usize = 3;
/// Altura inicial sobre la cabeza, en unidades (1 unidad = 1 m).
const HEIGHT: f32 = 4.2;
const SPACING: f32 = 1.75;

/// Caída con velocidad inicial y aceleración propias de cada ronda.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Drop {
    pub v0: f32,
    pub accel: f32,
}

impl Drop {
    /// Cada ronda es más viva; el azar impide aprenderse el ritmo.
    pub fn for_round(round: usize, luck: f32) -> Self {
        Self { v0: 0.4 + 0.3 * luck, accel: [3.2, 5.0, 7.4][round.min(2)] * (0.85 + 0.35 * luck) }
    }

    /// Distancia a la cabeza tras `t` segundos; negativa si ya ha aplastado.
    pub fn gap(&self, t: f32) -> f32 {
        HEIGHT - self.v0 * t - 0.5 * self.accel * t * t
    }

    /// Instante en que la distancia vale `gap`.
    pub fn time_at(&self, gap: f32) -> f32 {
        let d = HEIGHT - gap;
        ((self.v0 * self.v0 + 2.0 * self.accel * d).sqrt() - self.v0) / self.accel
    }
}

/// Distancia a la que frenará la CPU, decidida al empezar la ronda. Negativa = se pasa de
/// lista y acaba aplastada.
pub fn bot_gap(d: Difficulty) -> f32 {
    let (fail, mean, sd, lo, hi) = d.pick((0.25, 1.1, 0.35, 0.45, 2.4), (0.1, 0.5, 0.16, 0.2, 1.0), (0.04, 0.2, 0.07, 0.04, 0.45));
    if rand::random::<f32>() < fail { -0.5 } else { gauss(mean, sd).clamp(lo, hi) }
}

/// Puntos de una ronda: tantos como rivales peores haya. Aplastado, ninguno.
pub fn round_points(gaps: &[Option<f32>]) -> Vec<u32> {
    let score: Vec<f32> = gaps.iter().map(|g| g.unwrap_or(f32::INFINITY)).collect();
    let n = gaps.len();
    places(&score)
        .into_iter()
        .zip(gaps)
        .map(|(p, g)| if g.is_some() { (n + 1 - p) as u32 } else { 0 })
        .collect()
}

/// Clasificación final por puntos; a igualdad, menor suma de distancias.
pub fn final_outcomes(history: &[Vec<Option<f32>>]) -> Vec<Outcome> {
    let n = history.first().map_or(0, Vec::len);
    let mut points = vec![0u32; n];
    let mut sum = vec![0.0f32; n];
    let mut best = vec![None::<f32>; n];
    for round in history {
        for (i, p) in round_points(round).into_iter().enumerate() {
            points[i] += p;
            sum[i] += round[i].unwrap_or(HEIGHT);
            if let Some(g) = round[i] {
                best[i] = Some(best[i].map_or(g, |b: f32| b.min(g)));
            }
        }
    }
    let score: Vec<(i64, f32)> = (0..n).map(|i| (-(points[i] as i64), sum[i])).collect();
    places(&score)
        .into_iter()
        .enumerate()
        .map(|(i, place)| {
            let pts = if points[i] == 1 { "1 punto".into() } else { format!("{} puntos", points[i]) };
            let detail = match best[i] {
                Some(b) => format!("{pts} · mejor: {} cm", decimal(b * 100.0, 1)),
                None => format!("{pts} · ¡hecho una tortilla!"),
            };
            Outcome { place, detail }
        })
        .collect()
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Stage {
    Hang(f32),
    Fall,
    Reveal,
}

#[derive(Resource)]
struct Barrels {
    stage: Stage,
    t: f32,
    drop: Drop,
    /// Instante de frenado de cada uno.
    stopped: Vec<Option<f32>>,
    crushed: Vec<bool>,
    plan: Vec<f32>,
    history: Vec<Vec<Option<f32>>>,
    heads: Vec<f32>,
}

impl Barrels {
    fn reset(&mut self, difficulty: Difficulty) {
        let n = self.heads.len();
        self.stage = Stage::Hang(0.6 + rand::random::<f32>());
        self.t = 0.0;
        self.drop = Drop::for_round(self.history.len(), rand::random());
        self.stopped = vec![None; n];
        self.crushed = vec![false; n];
        self.plan = (0..n).map(|_| self.drop.time_at(bot_gap(difficulty))).collect();
    }
}

#[derive(Component)]
struct Barrel(usize);
#[derive(Component)]
struct Cable(usize);
#[derive(Component)]
struct RoundTag;
#[derive(Component)]
struct Debris {
    velocity: Vec3,
    spin: Vec3,
}

pub fn plugin(app: &mut App) {
    app.add_systems(OnEnter(Screen::Minigame), setup.in_set(MinigameSet::Setup).run_if(is(MinigameId::Barrels)))
        .add_systems(Update, (play, debris).chain().in_set(MinigameSet::Play).run_if(playing(MinigameId::Barrels)));
}

fn column(i: usize, n: usize) -> f32 {
    (i as f32 - (n as f32 - 1.0) / 2.0) * SPACING
}

fn setup(mut kit: Kit, session: Res<Session>, lobby: Res<Lobby>, mut rig: ResMut<CameraRig>) {
    let root = scene_root(&mut kit);
    sky(&mut kit, root, hex(0xdff6ff), hex(0x4fb4ff), 2.0);
    let n = session.len();
    let width = n as f32 * SPACING;
    let mut kids = Vec::new();

    let mut g = Geo::new();
    g.tex(Tex::Sand).cylinder(Vec3::NEG_Y * 0.2, 70.0, 0.2, 0.01, hex(0xfff0cf));
    g.tex(Tex::Grass);
    for (x, z, r, c) in [(-17.0, -22.0, 11.0, 0xd9e2b4), (15.0, -25.0, 13.0, 0xc6d8a8), (0.0, -30.0, 14.0, 0xe8e8c0)] {
        g.ellipsoid(Vec3::new(x, -3.0, z), Vec3::new(r, r * 0.62, r * 0.6), hex(c));
    }
    // Valla de madera.
    g.tex(Tex::Wood);
    for i in -9..=9 {
        let x = i as f32 * 1.6;
        g.rounded_box(Vec3::new(x, 0.45, -5.0), Vec3::new(0.13, 0.5, 0.06), 0.05, hex(0xfff6e6));
    }
    for y in [0.3, 0.66] {
        g.rounded_box(Vec3::new(0.0, y, -5.08), Vec3::new(15.0, 0.07, 0.04), 0.03, hex(0xfff6e6));
    }
    // Una granja al fondo: pradera, arboleda, graneros, balas de paja y barriles de repuesto.
    g.tex(Tex::Grass).disc(Vec3::new(0.0, 0.012, -25.0), 19.6, hex(0xd2e0a8));
    grove(&mut g, 26, 11, [-19.0, 19.0, -17.0, -7.5], 1.15, false, |p| p.x.abs() < 3.0 && p.y < -12.0);
    g.append(&house(3.6, 3.4, hex(0xe0705a), 3), put(-8.6, 0.0, -12.5, 0.35, 1.0));
    g.append(&house(3.0, 2.8, hex(0xf2c879), 5), put(9.4, 0.0, -13.0, -0.35, 1.0));
    for (i, (x, z, s)) in [(-6.6, -3.4, 1.0), (-7.9, -3.7, 1.0), (-7.2, -3.6, 1.0), (7.0, -3.5, 1.05), (8.4, -3.3, 0.95)].into_iter().enumerate() {
        g.append(&hay(), put(x, if i == 2 { 0.72 } else { 0.0 }, z, 0.2 * i as f32 - 0.3, s));
    }
    for (x, z, k) in [(5.7, -4.0, 0), (6.1, -3.0, 1), (-5.4, -3.9, 2)] {
        g.append(&props::barrel(PLAYER_COLORS[k]), put(x, 0.0, z, k as f32, 0.8));
    }
    for k in 0..22 {
        let x = k as f32 * 0.95 - 10.0;
        let c = [CORAL, GOLD, Color::WHITE, PINK][k % 4];
        g.append(&props::flowers(c, k as f32), put(x, 0.0, -4.55 + 0.25 * (k as f32 * 2.3).sin(), k as f32, 1.1));
    }
    let matte = kit.mats.toy.clone();
    kids.push(kit.geo(g, &matte, Transform::IDENTITY));

    // Pórtico del que cuelgan los barriles, con banderines.
    let mut g = Geo::new();
    g.tex(Tex::Wood);
    let edge = width / 2.0 + 0.9;
    let top = TOP + HEIGHT + 1.75;
    for s in [-1.0, 1.0] {
        g.rounded_box(Vec3::new(s * edge, top / 2.0, -0.3), Vec3::new(0.2, top / 2.0, 0.2), 0.08, hex(0xd9774a));
        g.rounded_box(Vec3::new(s * edge, 0.14, -0.3), Vec3::new(0.42, 0.14, 0.42), 0.08, hex(0xb75c36));
    }
    g.rounded_box(Vec3::new(0.0, top, -0.3), Vec3::new(edge + 0.5, 0.2, 0.24), 0.08, hex(0xd9774a));
    g.tex(Tex::Cloth);
    let flags = (width * 1.6) as i32;
    for i in 0..flags {
        let x = -edge + 0.3 + (edge * 2.0 - 0.6) * i as f32 / (flags - 1) as f32;
        g.prism(&[Vec2::new(-0.19, 0.0), Vec2::new(0.0, -0.42), Vec2::new(0.19, 0.0)], 0.03, Transform::from_xyz(x, top - 0.2, 0.0), PLAYER_COLORS[i as usize % 8]);
    }
    kids.push(kit.toy(g, Transform::IDENTITY));
    for (x, y, z, s) in [(-9.0, 7.6, -14.0, 1.6), (8.5, 8.6, -16.0, 1.9), (1.5, 9.6, -18.0, 1.3)] {
        kids.push(kit.toy(props::cloud(0), Transform::from_xyz(x, y, z).with_scale(Vec3::splat(s))));
    }

    let mut heads = Vec::new();
    let mut cable = Geo::new();
    cable.cylinder(Vec3::ZERO, 0.035, 1.0, 0.0, hex(0x6b6478));
    let cable = kit.meshes.add(cable.build());
    for (i, p) in session.players.iter().enumerate() {
        let x = column(i, n);
        let a = kit.avatar_playing(&p.spec, Transform::from_xyz(x, 0.06, 0.0), Anim::Idle, i as f32);
        kit.commands.entity(a).insert(Actor(i));
        kids.push(a);
        kids.push(kit.toy(props::pedestal(0.72, 0.07, PLAYER_COLORS[i]), Transform::from_xyz(x, 0.0, 0.0)));
        let head = 0.06 + TOP * p.spec.scale();
        heads.push(head);
        let b = kit.toy(props::barrel(PLAYER_COLORS[i]), Transform::from_xyz(x, head + HEIGHT, 0.0));
        kit.commands.entity(b).insert(Barrel(i));
        let mat = kit.mats.toy.clone();
        let c = kit.commands.spawn((Mesh3d(cable.clone()), MeshMaterial3d(mat), Transform::from_xyz(x, top, 0.0), Cable(i))).id();
        kids.extend([b, c]);
    }
    kit.adopt(root, &kids);
    front_camera(&mut rig, width + 3.2, 12.6, Vec3::new(0.0, 3.15, 0.0), 0.4);

    let mut s = Barrels {
        stage: Stage::Fall,
        t: 0.0,
        drop: Drop::for_round(0, 0.5),
        stopped: vec![],
        crushed: vec![],
        plan: vec![],
        history: vec![],
        heads,
    };
    s.reset(lobby.difficulty);
    kit.commands.insert_resource(s);
}

fn play(
    mut kit: Kit,
    time: Res<Time>,
    mut run: ResMut<Run>,
    mut s: ResMut<Barrels>,
    session: Res<Session>,
    seats: Res<Seats>,
    lobby: Res<Lobby>,
    mut records: ResMut<Records>,
    mut rig: ResMut<CameraRig>,
    mut views: ResMut<PhoneViews>,
    mut presses: MessageReader<Press>,
    mut barrels: Query<(&Barrel, &mut Transform), (Without<Actor>, Without<Cable>)>,
    mut cables: Query<(&Cable, &mut Transform), (Without<Actor>, Without<Barrel>)>,
    mut actors: Query<(&Actor, &Transform, &mut AvatarAnim), (Without<Barrel>, Without<Cable>)>,
    leftovers: Query<Entity, Or<(With<RoundTag>, With<Debris>)>>,
) {
    let n = session.len();
    let s = &mut *s;
    let before = s.t;
    s.t += time.delta_secs();
    let pressed: Vec<usize> = presses.read().map(|p| p.0).filter(|i| *i < n).collect();

    match s.stage {
        Stage::Hang(wait) => {
            actors.iter_mut().for_each(|(_, _, mut a)| a.play(Anim::LookUp));
            if before == 0.0 {
                shout(&mut kit.commands, &format!("Ronda {} de {ROUNDS}", s.history.len() + 1), hex(0xff7a1f), 0.9);
            }
            if s.t >= wait {
                sfx(&mut kit.commands, Sfx::Whoosh);
                s.stage = Stage::Fall;
                s.t = 0.0;
            }
        }
        Stage::Fall => {
            let hit = s.drop.time_at(0.0);
            for i in 0..n {
                if s.stopped[i].is_some() || s.crushed[i] {
                    continue;
                }
                let stop = if session.automatic(&seats, i) {
                    (s.t >= s.plan[i]).then_some(s.plan[i])
                } else {
                    pressed.contains(&i).then_some(s.t)
                };
                match stop {
                    Some(t) if t < hit => {
                        s.stopped[i] = Some(t);
                        // Frenazo: chispas en el cable, y doradas si ha sido por los pelos.
                        let close = s.drop.gap(t) < 0.25;
                        let at = Vec3::new(column(i, n), s.heads[i] + s.drop.gap(t) + 1.1, 0.2);
                        burst(&mut kit, at, if close { hex(0xffd23a) } else { Color::WHITE }, if close { 18 } else { 8 }, 0.07, 2.4);
                        sfx(&mut kit.commands, Sfx::Land);
                    }
                    _ if s.t >= hit => {
                        s.crushed[i] = true;
                        rig.shake = 0.3;
                        sfx(&mut kit.commands, Sfx::Bonk);
                        jolt(&mut kit, i);
                        let at = Vec3::new(column(i, n), s.heads[i], 0.0);
                        crash(&mut kit, at);
                        burst(&mut kit, at.with_y(0.2), hex(0xf3e2c0), 16, 0.2, 2.2);
                    }
                    _ => {}
                }
            }
            for (a, _, mut anim) in &mut actors {
                if s.crushed[a.0] {
                    anim.play(Anim::Squashed);
                }
            }
            let done = (0..n).all(|i| s.stopped[i].is_some() || s.crushed[i]);
            if done && s.t > last_event(s) + 0.7 {
                reveal(&mut kit, s, &session, &mut records);
                s.stage = Stage::Reveal;
                s.t = 0.0;
                let points = round_points(s.history.last().expect("ronda recién apuntada"));
                let best = points.iter().copied().max().unwrap_or(0);
                sfx(&mut kit.commands, if best > 0 { Sfx::Good } else { Sfx::Bad });
                for i in (0..n).filter(|i| best > 0 && points[*i] == best) {
                    burst(&mut kit, Vec3::new(column(i, n), s.heads[i] * 0.6, 0.5), hex(0xffd23a), 20, 0.08, 3.6);
                }
                for (a, _, mut anim) in &mut actors {
                    if !s.crushed[a.0] {
                        anim.play(if points[a.0] == best { Anim::Party } else if points[a.0] * 2 < best { Anim::Sad } else { Anim::Wave });
                    }
                }
            }
        }
        Stage::Reveal => {
            if s.t > 2.2 {
                leftovers.iter().for_each(|e| kit.commands.entity(e).despawn());
                if s.history.len() == ROUNDS {
                    run.finish(final_outcomes(&s.history));
                    return;
                }
                s.reset(lobby.difficulty);
            }
        }
    }

    for (b, mut t) in &mut barrels {
        let i = b.0;
        let gap = match (s.stage, s.stopped[i]) {
            (Stage::Hang(_), _) => HEIGHT + 0.03 * (s.t * 9.0 + i as f32).sin(),
            (_, Some(at)) => s.drop.gap(at),
            _ if s.crushed[i] => 0.36 * TOP - s.heads[i] - 0.03,
            _ => s.drop.gap(s.t),
        };
        t.translation.y = s.heads[i] + gap;
        let tilt = if s.crushed[i] { 0.22 } else { 0.0 };
        t.rotation = Quat::from_rotation_z(tilt) * Quat::from_rotation_y(i as f32 * 0.7);
        if let Some((_, mut c)) = cables.iter_mut().find(|c| c.0.0 == i) {
            let base = t.translation.y + 1.1;
            c.translation.y = base;
            c.scale.y = if s.crushed[i] { 0.001 } else { TOP + HEIGHT + 1.75 - base };
        }
    }

    for i in 0..n {
        let (text, on): (String, bool) = match s.stage {
            Stage::Hang(_) => ("¡Atención, que cae!".into(), false),
            Stage::Reveal => match s.history.last().and_then(|h| h[i]) {
                Some(g) => (format!("A {} cm de la cabeza", decimal(g * 100.0, 1)), false),
                None => ("¡Aplastado!".into(), false),
            },
            Stage::Fall if s.crushed[i] => ("¡Ay!".into(), false),
            Stage::Fall if s.stopped[i].is_some() => ("¡Frenado!".into(), false),
            Stage::Fall => ("¡Ahora!".into(), true),
        };
        views.0[i] = Some(play_view(MinigameId::Barrels, text, on));
    }
}

fn last_event(s: &Barrels) -> f32 {
    let hit = s.drop.time_at(0.0);
    (0..s.stopped.len())
        .map(|i| if s.crushed[i] { hit } else { s.stopped[i].unwrap_or(0.0) })
        .fold(0.0, f32::max)
}

/// Apunta la ronda y muestra la distancia exacta de cada uno.
fn reveal(kit: &mut Kit, s: &mut Barrels, session: &Session, records: &mut Records) {
    let gaps: Vec<Option<f32>> = s.stopped.iter().map(|t| t.map(|t| s.drop.gap(t).max(0.0))).collect();
    let n = gaps.len();
    let points = round_points(&gaps);
    let size = if n > 5 { 25.0 } else { 34.0 };
    for i in 0..n {
        let x = column(i, n);
        let (text, color, y) = match gaps[i] {
            Some(g) => {
                record(records, session, i, MinigameId::Barrels, g * 100.0);
                (format!("{} cm", decimal(g * 100.0, 1)), accent(i), s.heads[i] + g + 1.55)
            }
            None => ("¡Plof!".into(), hex(0xf5464f), 2.2),
        };
        let e = tag(&mut kit.commands, WorldLabel::point(Vec3::new(x, y, 0.0)), &text, size, color, Color::WHITE);
        kit.commands.entity(e).insert((RoundTag, SceneRoot, DespawnOnExit(Screen::Minigame)));
        let e = tag(&mut kit.commands, WorldLabel::point(Vec3::new(x, -0.28, 0.9)), &format!("+{}", points[i]), size * 1.1, accent(i), Color::WHITE);
        kit.commands.entity(e).insert((RoundTag, SceneRoot, DespawnOnExit(Screen::Minigame)));
    }
    s.history.push(gaps);
}

/// Duelas y estrellas por los aires.
fn crash(kit: &mut Kit, at: Vec3) {
    let plank = kit.meshes.add(props::plank().build());
    let mut star = Geo::new();
    star.prism(&star_outline(5, 0.18, 0.08), 0.06, Transform::IDENTITY, hex(0xffd23a));
    let star = kit.meshes.add(star.build());
    for i in 0..12 {
        let a = i as f32 / 12.0 * std::f32::consts::TAU;
        let r = rand::random::<f32>();
        let mesh = if i % 3 == 0 { star.clone() } else { plank.clone() };
        let m = kit.mats.toy.clone();
        kit.commands.spawn((
            Mesh3d(mesh),
            MeshMaterial3d(m),
            Transform::from_translation(at).with_scale(Vec3::splat(0.7)),
            Debris { velocity: Vec3::new(a.cos() * 2.6, 3.0 + 3.0 * r, a.sin() * 2.2 + 0.8), spin: Vec3::new(r * 9.0, 5.0 - r * 8.0, a) },
            SceneRoot,
            DespawnOnExit(Screen::Minigame),
        ));
    }
}

fn debris(time: Res<Time>, mut q: Query<(&mut Debris, &mut Transform)>) {
    let dt = time.delta_secs();
    for (mut d, mut t) in &mut q {
        if t.translation.y > 0.08 || d.velocity.y > 0.0 {
            d.velocity.y -= 14.0 * dt;
            t.translation += d.velocity * dt;
            let s = d.spin * dt;
            t.rotate(Quat::from_scaled_axis(s));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fall_accelerates_and_inverts() {
        for round in 0..ROUNDS {
            for luck in [0.0, 0.5, 1.0] {
                let d = Drop::for_round(round, luck);
                assert_eq!(d.gap(0.0), HEIGHT);
                let hit = d.time_at(0.0);
                assert!((0.8..1.8).contains(&hit), "ronda {round}: {hit}");
                for g in [0.0, 0.1, 1.0, 3.0] {
                    assert!((d.gap(d.time_at(g)) - g).abs() < 1e-3);
                }
                let (a, b) = (d.gap(0.0) - d.gap(0.2), d.gap(0.4) - d.gap(0.6));
                assert!(b > a);
            }
        }
    }

    #[test]
    fn closest_without_crushing_wins() {
        assert_eq!(round_points(&[Some(0.5), None, Some(0.02), Some(0.5)]), [3, 0, 4, 3]);
        assert_eq!(round_points(&[None, None]), [0, 0]);
    }

    #[test]
    fn final_ranking_uses_points_then_distance() {
        let h = vec![
            vec![Some(0.10), Some(0.20), None],
            vec![Some(0.30), Some(0.05), None],
        ];
        let o = final_outcomes(&h);
        // Empatan a 5 puntos (3+2 y 2+3); gana quien suma menos distancia.
        assert_eq!(o.iter().map(|o| o.place).collect::<Vec<_>>(), [2, 1, 3]);
        assert_eq!(o[1].detail, "5 puntos · mejor: 5,0 cm");
        assert!(o[2].detail.contains("tortilla"));
    }

    #[test]
    fn harder_bots_get_closer() {
        let avg = |d| {
            let v: Vec<f32> = (0..4000).map(|_| bot_gap(d)).filter(|g| *g > 0.0).collect();
            v.iter().sum::<f32>() / v.len() as f32
        };
        assert!(avg(Difficulty::Easy) > avg(Difficulty::Medium));
        assert!(avg(Difficulty::Medium) > avg(Difficulty::Hard));
    }

    #[test]
    fn beginners_get_crushed_one_time_in_four() {
        let fails = |d| (0..8000).filter(|_| bot_gap(d) < 0.0).count() as f32 / 8000.0;
        assert!((0.22..0.28).contains(&fails(Difficulty::Easy)));
        assert!(fails(Difficulty::Medium) < 0.14 && fails(Difficulty::Hard) < 0.07);
        // Quien no se pasa frena antes del golpe, en cualquier ronda.
        for round in 0..ROUNDS {
            let drop = Drop::for_round(round, 0.5);
            for d in Difficulty::ALL {
                let g = bot_gap(d);
                assert_eq!(drop.time_at(g) < drop.time_at(0.0), g > 0.0);
            }
        }
    }
}
