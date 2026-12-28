//! Cuenta mental: pulsa cuando creas que ha pasado el tiempo objetivo.

use bevy::prelude::*;

use super::decor::{balloon, moon, put, star, string_lights};
use super::*;
use crate::avatar::{Anim, AvatarAnim};
use crate::props;
use crate::textures::Tex;
use crate::ui::world::{WorldLabel, tag};

/// Segundos que el reloj está a la vista.
pub const VISIBLE: f32 = 2.0;
/// Margen tras el objetivo para quien se duerma.
const GRACE: f32 = 5.0;
const CLOCK: Vec3 = Vec3::new(0.0, 4.5, -4.6);

/// Objetivo entre 5,0 y 10,0 s en décimas.
pub fn target(luck: f32) -> f32 {
    ((5.0 + 5.0 * luck.clamp(0.0, 1.0)) * 10.0).round() / 10.0
}

/// Segundo en el que pulsará la CPU: falla como mucho 1,2, 0,5 o 0,18 s según el nivel.
pub fn bot_time(target: f32, d: Difficulty) -> f32 {
    let limit = d.pick(1.2, 0.5, 0.18);
    target + gauss(0.0, limit * 0.55).clamp(-limit, limit)
}

/// Gana el menor error; quien no pulsa queda último.
pub fn outcomes(target: f32, times: &[Option<f32>]) -> Vec<Outcome> {
    let errors: Vec<f32> = times.iter().map(|t| t.map_or(f32::INFINITY, |t| (t - target).abs())).collect();
    places(&errors)
        .into_iter()
        .zip(times)
        .map(|(place, t)| Outcome {
            place,
            detail: match t {
                Some(t) => format!("{} s ({}{})", decimal(*t, 2), if *t >= target { "+" } else { "" }, decimal(t - target, 2)),
                None => "No pulsó a tiempo".into(),
            },
        })
        .collect()
}

/// Orden de revelado: del peor al mejor, para dar suspense.
pub fn reveal_order(o: &[Outcome]) -> Vec<usize> {
    let mut v = ranking(o);
    v.reverse();
    v
}

#[derive(Clone, Copy, PartialEq)]
enum Stage {
    Announce,
    Count,
    Reveal(usize),
}

#[derive(Resource)]
struct MentalCount {
    stage: Stage,
    t: f32,
    target: f32,
    times: Vec<Option<f32>>,
    plan: Vec<f32>,
    outcomes: Vec<Outcome>,
}

#[derive(Component)]
struct Hand;
#[derive(Component)]
struct Curtain(f32, Vec3);
#[derive(Component)]
struct Digits;

pub fn plugin(app: &mut App) {
    app.add_systems(OnEnter(Screen::Minigame), setup.in_set(MinigameSet::Setup).run_if(is(MinigameId::MentalCount)))
        .add_systems(Update, play.in_set(MinigameSet::Play).run_if(playing(MinigameId::MentalCount)));
}

/// Plataformas en arco frente al reloj.
fn spot(i: usize, n: usize) -> Vec3 {
    let gap = if n > 5 { 1.62 } else { 2.0 };
    let x = (i as f32 - (n as f32 - 1.0) / 2.0) * gap;
    Vec3::new(x, 0.0, 1.0 + x * x * 0.035)
}

fn setup(mut kit: Kit, session: Res<Session>, lobby: Res<Lobby>, mut rig: ResMut<CameraRig>) {
    let root = scene_root(&mut kit);
    sky(&mut kit, root, hex(0xfff0fb), hex(0x9a86f5), 1.0);
    let n = session.len();
    let mut kids = Vec::new();
    let mut g = Geo::new();
    g.cylinder(Vec3::NEG_Y * 0.2, 70.0, 0.2, 0.01, hex(0xc9b4f2));
    // Alfombra de punto con aros.
    g.tex(Tex::Cloth);
    for (r, c) in [(9.5, 0xdccbf8), (7.0, 0xb79cee), (4.4, 0xe6d9fb)] {
        g.lathe(Vec3::new(0.0, 0.01 * (10.0 - r), -1.5), &[(r, 0.0), (0.0, 0.0)], 64, hex(c));
    }
    // Colinas de nube a los lados.
    g.tex(Tex::Plain);
    for s in [-1.0f32, 1.0] {
        for i in 0..4 {
            let f = i as f32;
            g.sphere(Vec3::new(s * (8.0 + f * 1.9), -0.2 + 0.25 * f, -8.0 - f), 1.9 + 0.35 * f, Color::WHITE);
        }
    }
    // Un reino de relojes sobre las nubes: engranajes, relojitos, globos, estrellas y bombillas.
    g.tex(Tex::Wood);
    for (x, y, z, r, c) in [(-7.4, 2.2, -8.6, 1.7, 0xf0b64a), (-9.6, 4.1, -9.2, 1.15, 0xe88aa8), (7.6, 2.3, -8.8, 1.6, 0x8fb4f2), (9.7, 4.3, -9.3, 1.2, 0xf0b64a)] {
        let at = Vec3::new(x, y, z);
        g.disc_z(at + Vec3::Z * 0.17, r * 0.8, lighten(hex(c), 0.2)).disc_z(at + Vec3::Z * 0.2, r * 0.25, darken(hex(c), 0.25));
        g.torus_oriented(at, Quat::from_rotation_x(std::f32::consts::FRAC_PI_2), r * 0.84, r * 0.16, hex(c));
        for k in 0..10 {
            let a = Vec2::from_angle(k as f32 / 10.0 * std::f32::consts::TAU).extend(0.0) * r;
            g.sphere(at + a, r * 0.15, hex(c));
        }
    }
    g.tex(Tex::Plain);
    for (x, z, s) in [(-4.6, -5.8, 0.42), (4.7, -5.8, 0.42)] {
        g.append(&props::clock(), put(x, 2.0, z, -x * 0.07, s));
    }
    for (k, (x, y, z)) in [(-5.9, 1.9, -4.6), (-6.6, 2.7, -5.2), (6.1, 2.0, -4.6), (6.8, 2.8, -5.3), (-3.9, 5.9, -7.4), (4.0, 6.2, -7.6)].into_iter().enumerate() {
        g.append(&balloon(PLAYER_COLORS[(k * 3 + 1) % 8]), put(x, y, z, 0.0, 0.85));
    }
    g.append(&moon(hex(0xffe9a8)), put(-6.6, 7.6, -11.0, 0.3, 1.2));
    for k in 0..12 {
        let x = k as f32 * 1.7 - 9.4;
        g.append(&star(0.2, hex(0xffd75e)), put(x, 6.2 + 1.5 * (k as f32 * 2.1).sin(), -10.5, 0.0, 1.0));
    }
    for s in [-1.0f32, 1.0] {
        string_lights(&mut g, Vec3::new(s * 11.0, 6.4, -7.5), Vec3::new(s * 2.4, 7.6, -7.5), 0.9);
    }
    let matte = kit.mats.toy.clone();
    kids.push(kit.geo(g, &matte, Transform::IDENTITY));
    let gloss = kit.mats.satin.clone();
    kids.push(kit.geo(props::clock(), &gloss, Transform::from_translation(CLOCK).with_scale(Vec3::splat(1.12))));
    let hand = kit.toy(props::clock_hand(), Transform::from_translation(CLOCK + Vec3::Z * 0.62));
    kit.commands.entity(hand).insert(Hand);
    kids.push(hand);

    // Nubes que correrán a tapar el reloj.
    for (i, (x, y, s)) in [(-1.7, 0.7, 1.45), (1.6, 0.9, 1.5), (0.0, -0.4, 1.75), (-1.5, -1.5, 1.35), (1.7, -1.3, 1.4), (0.1, 1.7, 1.35)].into_iter().enumerate() {
        let home = CLOCK + Vec3::new(x, y, 1.5 + 0.12 * i as f32);
        let away = if i % 2 == 0 { -17.0 } else { 17.0 };
        let e = kit.toy(props::cloud(0), Transform::from_translation(home + Vec3::X * away).with_scale(Vec3::splat(s)));
        kit.commands.entity(e).insert(Curtain(away, home));
        kids.push(e);
    }
    for (i, p) in session.players.iter().enumerate() {
        let at = spot(i, n);
        let h = 0.32;
        kids.push(kit.geo(props::pedestal(0.7, h, PLAYER_COLORS[i]), &gloss, Transform::from_translation(at)));
        let a = kit.avatar_playing(&p.spec, Transform::from_translation(at + Vec3::Y * h), Anim::Idle, i as f32);
        kit.commands.entity(a).insert(Actor(i));
        kids.push(a);
    }
    kit.adopt(root, &kids);
    front_camera(&mut rig, spot(0, n).x.abs() * 2.35 + 3.0, 13.2, Vec3::new(0.0, 2.95, 0.0), 0.5);

    kit.commands.spawn((
        Text::new(""),
        bold(62.0),
        TextColor(hex(0xff2f92)),
        Node { position_type: PositionType::Absolute, ..default() },
        WorldLabel::point(CLOCK + Vec3::new(0.0, -0.95, 0.7)),
        Digits,
        SceneRoot,
        Visibility::Hidden,
        DespawnOnExit(Screen::Minigame),
    ));
    let goal = target(rand::random());
    kit.commands.insert_resource(MentalCount {
        stage: Stage::Announce,
        t: 0.0,
        target: goal,
        times: vec![None; n],
        plan: (0..n).map(|_| bot_time(goal, lobby.difficulty)).collect(),
        outcomes: vec![],
    });
}

fn play(
    mut kit: Kit,
    time: Res<Time>,
    mut run: ResMut<Run>,
    mut s: ResMut<MentalCount>,
    session: Res<Session>,
    seats: Res<Seats>,
    mut records: ResMut<Records>,
    mut views: ResMut<PhoneViews>,
    mut presses: MessageReader<Press>,
    mut hand: Single<&mut Transform, (With<Hand>, Without<Curtain>)>,
    mut curtains: Query<(&Curtain, &mut Transform), Without<Hand>>,
    mut digits: Single<&mut Text, With<Digits>>,
    mut actors: Query<(&Actor, &mut AvatarAnim)>,
) {
    let n = session.len();
    let dt = time.delta_secs();
    let s = &mut *s;
    let first = s.t == 0.0;
    s.t += dt;
    let pressed: Vec<usize> = presses.read().map(|p| p.0).filter(|i| *i < n).collect();
    let goal = decimal(s.target, 1);

    match s.stage {
        Stage::Announce => {
            if first {
                let e = canvas(&mut kit.commands, 9, |p| {
                    p.spawn((
                        Node { border: UiRect::all(px(5.0)), border_radius: BorderRadius::MAX, column_gap: px(14.0), ..centered(at(420.0, 18.0, 440.0, 78.0)) },
                        BackgroundColor(Color::WHITE),
                        BorderColor::all(PINK),
                        soft_shadow(0.3),
                        Spring::from(0.4),
                    ))
                    .with_children(|p| {
                        label(p, "Objetivo", 30.0, INK);
                        label(p, format!("{goal} s"), 50.0, PINK);
                    });
                });
                kit.commands.entity(e).insert((SceneRoot, DespawnOnExit(Screen::Minigame)));
                shout(&mut kit.commands, &format!("¡{goal} segundos!"), PINK, 1.4);
            }
            if s.t > 1.6 {
                shout(&mut kit.commands, "¡Cuenta!", hex(0x7a4fe0), 0.7);
                s.stage = Stage::Count;
                s.t = 0.0;
            }
        }
        Stage::Count => {
            for i in 0..n {
                if s.times[i].is_some() {
                    continue;
                }
                let t = if session.automatic(&seats, i) {
                    (s.t >= s.plan[i]).then_some(s.plan[i])
                } else {
                    pressed.contains(&i).then_some(s.t)
                };
                if let Some(t) = t {
                    s.times[i] = Some(t);
                    sfx(&mut kit.commands, Sfx::Pop);
                    burst(&mut kit, spot(i, n) + Vec3::Y * 0.4, accent(i), 10, 0.08, 2.2);
                    let e = tag(&mut kit.commands, WorldLabel::point(spot(i, n) + Vec3::Y * 2.35), "¡Hecho!", 28.0, accent(i), Color::WHITE);
                    kit.commands.entity(e).insert((Ttl(1.0), SceneRoot, DespawnOnExit(Screen::Minigame)));
                }
            }
            for (a, mut anim) in &mut actors {
                anim.play(if s.times[a.0].is_some() { Anim::Wave } else { Anim::Think });
            }
            let end = s.times.iter().all(Option::is_some) || s.t > s.target + GRACE;
            if end && s.t > VISIBLE + 1.2 {
                s.outcomes = outcomes(s.target, &s.times);
                for i in 0..n {
                    if let Some(t) = s.times[i] {
                        record(&mut records, &session, i, MinigameId::MentalCount, (t - s.target).abs());
                    }
                }
                actors.iter_mut().for_each(|(_, mut a)| a.play(Anim::Idle));
                s.stage = Stage::Reveal(0);
                s.t = -0.3;
            }
        }
        Stage::Reveal(k) => {
            let order = reveal_order(&s.outcomes);
            // El último en salir es el ganador: se hace esperar un poco más.
            let pause = if k + 1 >= n { 0.9 } else { 0.4 };
            if k < n && s.t > pause {
                let i = order[k];
                let win = s.outcomes[i].place == 1;
                let text = s.times[i].map_or("—".into(), |t| format!("{} s", decimal(t, 2)));
                let size = if n > 5 { 27.0 } else { 36.0 };
                let e = tag(&mut kit.commands, WorldLabel::point(spot(i, n) + Vec3::Y * 2.45), &text, if win { size * 1.3 } else { size }, if win { hex(0xf0a000) } else { hex(0x6a5a8c) }, Color::WHITE);
                kit.commands.entity(e).insert((SceneRoot, DespawnOnExit(Screen::Minigame)));
                // Cuánto se ha desviado, del verde al rojo.
                if let Some(t) = s.times[i] {
                    let off = t - s.target;
                    let color = if off.abs() < 0.3 { hex(0x1fa84f) } else if off.abs() < 1.0 { hex(0xe08a00) } else { hex(0xe0383f) };
                    let sign = if off < 0.0 { "" } else { "+" };
                    let e = tag(&mut kit.commands, WorldLabel::point(spot(i, n) + Vec3::new(0.0, -0.12, 0.8)), &format!("{sign}{}", decimal(off, 2)), size * 0.85, color, Color::WHITE);
                    kit.commands.entity(e).insert((SceneRoot, DespawnOnExit(Screen::Minigame)));
                }
                sfx(&mut kit.commands, if win { Sfx::Good } else { Sfx::Land });
                if win {
                    crate::podium::confetti(&mut kit, spot(i, n) + Vec3::Y * 2.0, 50, false);
                }
                for (a, mut anim) in &mut actors {
                    if a.0 == i {
                        anim.play(if win { Anim::Party } else { Anim::Sad });
                    }
                }
                s.stage = Stage::Reveal(k + 1);
                s.t = 0.0;
            } else if k >= n && s.t > 1.6 {
                run.finish(std::mem::take(&mut s.outcomes));
                return;
            }
        }
    }

    // El reloj se ve los dos primeros segundos; luego lo tapan las nubes hasta el final.
    let hidden = s.stage == Stage::Count && s.t > VISIBLE - 0.35;
    for (c, mut t) in &mut curtains {
        let goal = c.1.x + if hidden { 0.0 } else { c.0 };
        let k = 1.0 - (-dt * if hidden { 11.0 } else { 2.5 }).exp();
        t.translation.x += (goal - t.translation.x) * k;
    }
    let shown = match s.stage {
        Stage::Announce => 0.0,
        Stage::Count => s.t.min(VISIBLE),
        Stage::Reveal(_) => s.target,
    };
    hand.rotation = Quat::from_rotation_z(-shown / 10.0 * std::f32::consts::TAU);
    let text = if s.stage == Stage::Count && s.t >= VISIBLE { String::new() } else { decimal(shown, if s.stage == Stage::Count { 2 } else { 1 }) };
    if digits.0 != text {
        digits.0 = text;
    }

    for i in 0..n {
        let (text, on): (String, bool) = match s.stage {
            Stage::Announce => (format!("Objetivo: {goal} segundos"), false),
            Stage::Count if s.times[i].is_some() => ("¡Hecho! A ver qué tal…".into(), false),
            Stage::Count => (format!("Pulsa a los {goal} segundos"), true),
            Stage::Reveal(_) => ("Mira la pantalla…".into(), false),
        };
        views.0[i] = Some(play_view(MinigameId::MentalCount, text, on));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn target_is_in_range_with_one_decimal() {
        for i in 0..=100 {
            let t = target(i as f32 / 100.0);
            assert!((5.0..=10.0).contains(&t));
            assert!((t * 10.0 - (t * 10.0).round()).abs() < 1e-3);
        }
    }

    #[test]
    fn nearest_wins_and_sleepers_lose() {
        let o = outcomes(7.0, &[Some(7.4), None, Some(6.9), Some(6.6)]);
        assert_eq!(o.iter().map(|o| o.place).collect::<Vec<_>>(), [2, 4, 1, 2]);
        assert_eq!(o[2].detail, "6,90 s (-0,10)");
        assert_eq!(o[0].detail, "7,40 s (+0,40)");
        let r = reveal_order(&o);
        assert_eq!((r[0], r[3]), (1, 2));
    }

    #[test]
    fn harder_bots_count_better() {
        let err = |d| (0..4000).map(|_| (bot_time(7.0, d) - 7.0).abs()).sum::<f32>();
        assert!(err(Difficulty::Easy) > err(Difficulty::Medium));
        assert!(err(Difficulty::Medium) > err(Difficulty::Hard));
        for (d, limit) in Difficulty::ALL.into_iter().zip([1.2, 0.5, 0.18]) {
            assert!((0..2000).all(|_| (bot_time(6.0, d) - 6.0).abs() <= limit + 1e-3), "{d:?}");
        }
    }
}
