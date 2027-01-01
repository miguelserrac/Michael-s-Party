//! Cuenta mental: pulsa cuando creas que ha pasado el tiempo objetivo.

use bevy::prelude::*;

use super::decor::*;
use super::shared::flurry;
use super::table::{Bob, Cross, Spin, Sway, lamp};
use super::*;
use crate::avatar::{Anim, AvatarAnim};
use crate::booth::dressed;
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
    crate::rehearsal::learn(app, Game::Minigame(MinigameId::MentalCount), setup);
    app.add_systems(OnEnter(Screen::Minigame), setup.in_set(MinigameSet::Setup).run_if(is(MinigameId::MentalCount)))
        .add_systems(Update, play.in_set(MinigameSet::Play).run_if(playing(MinigameId::MentalCount)));
}

/// Plataformas en arco frente al reloj.
fn spot(i: usize, n: usize) -> Vec3 {
    let gap = if n > 5 { 1.62 } else { 2.0 };
    let x = (i as f32 - (n as f32 - 1.0) / 2.0) * gap;
    Vec3::new(x, 0.0, 1.0 + x * x * 0.035)
}

/// Reloj de pie con la caja abierta; el péndulo va aparte. De unos 4,6 de alto.
fn tall_clock(c: Color) -> Geo {
    let mut g = Geo::new();
    let trim = hex(0xf2c14e);
    g.tex(Tex::Wood).rounded_box(Vec3::Y * 0.35, Vec3::new(0.85, 0.35, 0.5), 0.06, c);
    g.rounded_box(Vec3::new(0.0, 1.75, -0.22), Vec3::new(0.62, 1.15, 0.2), 0.05, darken(c, 0.35));
    for s in [-1.0f32, 1.0] {
        g.rounded_box(Vec3::new(s * 0.6, 1.75, 0.05), Vec3::new(0.1, 1.15, 0.42), 0.04, c);
        g.tex(Tex::Metal).ball(Vec3::new(s * 0.72, 4.35, 0.1), 0.13, trim).tex(Tex::Wood);
    }
    g.rounded_box(Vec3::Y * 3.55, Vec3::new(0.88, 0.78, 0.5), 0.1, c);
    g.prism(&[Vec2::new(-1.0, 0.0), Vec2::new(1.0, 0.0), Vec2::new(0.0, 0.75)], 1.1, xyz(0.0, 4.25, 0.0), lighten(c, 0.15));
    g.tex(Tex::Metal).cylinder_z(Vec3::new(0.0, 3.55, 0.5), 0.66, 0.06, trim);
    g.tex(Tex::Lamp).disc_z(Vec3::new(0.0, 3.55, 0.565), 0.56, hex(0xfff0c4));
    for k in 0..12 {
        let q = Quat::from_rotation_z(k as f32 * std::f32::consts::FRAC_PI_6);
        g.tex(Tex::Plain).block_q(Vec3::new(0.0, 3.55, 0.57) + q * Vec3::Y * 0.46, q, Vec3::new(0.02, 0.05, 0.01), hex(0x6a4a9c));
    }
    g.capsule(Vec3::new(0.0, 3.55, 0.59), Vec3::new(-0.2, 3.8, 0.59), 0.03, 0.02, hex(0x4a3380)).capsule(Vec3::new(0.0, 3.55, 0.59), Vec3::new(0.18, 3.95, 0.59), 0.022, 0.014, hex(0x4a3380));
    g
}

fn pendulum() -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Metal).capsule(Vec3::ZERO, Vec3::NEG_Y * 1.5, 0.03, 0.03, hex(0xe0ac3a));
    g.cylinder_z(Vec3::NEG_Y * 1.6, 0.26, 0.05, hex(0xffcf4a));
    g.tex(Tex::Lamp).disc_z(Vec3::new(0.0, -1.6, 0.056), 0.15, hex(0xffe9a8));
    g
}

/// Reloj de arena de 2,2 de alto: armazón y arena por un lado, y el cristal por otro.
fn sandglass(c: Color) -> (Geo, Geo) {
    let (mut g, mut glass) = (Geo::new(), Geo::new());
    for y in [0.0, 2.02] {
        g.tex(Tex::Wood).cylinder(Vec3::Y * y, 0.78, 0.18, 0.05, c);
    }
    for k in 0..4 {
        let d = Vec2::from_angle(k as f32 * 1.571 + 0.785) * 0.66;
        g.tex(Tex::Metal).capsule(Vec3::new(d.x, 0.15, d.y), Vec3::new(d.x, 2.05, d.y), 0.045, 0.045, hex(0xf2c14e));
    }
    g.tex(Tex::Sand).lathe(Vec3::Y * 0.19, &[(0.52, 0.0), (0.5, 0.16), (0.0, 0.52)], 28, hex(0xffb3d9));
    g.lathe(Vec3::Y * 1.12, &[(0.03, 0.0), (0.34, 0.4), (0.0, 0.44)], 28, hex(0xffb3d9));
    g.capsule(Vec3::Y * 0.6, Vec3::Y * 1.14, 0.018, 0.018, hex(0xffd0e8));
    glass.lathe(Vec3::Y * 0.18, &[(0.56, 0.0), (0.56, 0.3), (0.07, 0.92), (0.56, 1.54), (0.56, 1.84)], 32, Color::WHITE);
    (g, glass)
}

/// El reino de los relojes, al caer la noche: engranajes, péndulos y relojes de arena entre nubes.
fn scenery(kit: &mut Kit) -> Vec<Entity> {
    let mut kids = vec![crate::sky::dome(kit, hex(0xff9ccf), hex(0x3f35b8))];
    let set = kit.scenery("mental_count", 0, || {
        let mut g = Geo::new();
        ground(&mut g, Tex::Cloth, -0.05, 90.0, hex(0xb7a2f0));
        // El suelo es la esfera de un reloj: aros, y las horas encendidas.
        g.tex(Tex::Cloth);
        for (r, c) in [(9.6, 0xf6d9f2), (9.1, 0x8a6fd8), (6.3, 0xa88ee8), (5.9, 0xf0dcff), (5.6, 0xc3aef4)] {
            g.lathe(Vec3::new(0.0, 0.006 * (12.0 - r), -0.6), &[(r, 0.0), (0.0, 0.0)], 72, hex(c));
        }
        for k in 0..12 {
            let q = Quat::from_rotation_y(k as f32 * std::f32::consts::FRAC_PI_6);
            let long = if k % 3 == 0 { 0.95 } else { 0.5 };
            g.tex(Tex::Lamp).block_q(Vec3::new(0.0, 0.045, -0.6) + q * Vec3::Z * 7.7, q, Vec3::new(if k % 3 == 0 { 0.22 } else { 0.12 }, 0.02, long), hex(0xffe08a));
        }
        // Bancos de nubes que lo abrazan todo.
        g.tex(Tex::Plain);
        for s in [-1.0f32, 1.0] {
            for k in 0..13usize {
                let f = k as f32;
                let at = Vec3::new(s * (9.6 + 1.5 * (f % 5.0) + dice(k)), -0.5 + 0.3 * dice(k + 3), 3.4 - 1.35 * f);
                let r = 1.25 + 0.95 * dice(k + 20);
                g.ellipsoid(at, Vec3::new(r * 1.25, r, r), mix(hex(0xffe3f4), hex(0xcfc4ff), dice(k + 40)));
            }
        }
        for k in 0..16usize {
            let x = (k as f32 - 7.5) * 2.7;
            let r = 1.7 + 1.1 * dice(k + 70);
            g.ellipsoid(Vec3::new(x, -0.5, -12.5 - 2.0 * dice(k + 11)), Vec3::new(r * 1.4, r, r), mix(hex(0xffc9e6), hex(0xb9a8f8), dice(k + 80)));
        }
        // Torre del gran reloj: dos columnas, un arco y una corona de luces por detrás.
        let halo = CLOCK - Vec3::Z * 0.45;
        let flat = Quat::from_rotation_x(std::f32::consts::FRAC_PI_2);
        g.tex(Tex::Metal).torus_oriented(halo, flat, 3.1, 0.2, hex(0xe9b23e));
        g.tex(Tex::Velvet).disc_z(halo - Vec3::Z * 0.05, 3.1, hex(0x5a3fb8));
        for k in 0..24 {
            let a = k as f32 / 24.0 * std::f32::consts::TAU;
            g.tex(Tex::Lamp).ball(halo + Vec3::new(a.cos() * 3.1, a.sin() * 3.1, 0.2), 0.12, if k % 2 == 0 { hex(0xfff0b0) } else { hex(0xff9fd4) });
        }
        for s in [-1.0f32, 1.0] {
            g.append(&column(4.4, 0.42, hex(0xf3e4ff)), xyz(s * 3.55, 0.0, -5.1));
            g.tex(Tex::Metal).ball(Vec3::new(s * 3.55, 4.75, -5.1), 0.42, hex(0xe9b23e));
            g.append(&star(0.3, hex(0xffe08a)), xyz(s * 3.55, 5.5, -5.1));
            g.append(&tall_clock(if s < 0.0 { hex(0xd8629c) } else { hex(0x4f86d8) }), put(s * 6.1, 0.0, -4.6, -s * 0.22, 1.0));
            string_lights(&mut g, Vec3::new(s * 11.5, 6.6, -7.5), Vec3::new(s * 3.0, 7.7, -7.5), 0.9);
        }
        for k in 0..34usize {
            let at = Vec3::new((dice(k) - 0.5) * 34.0, 3.6 + 8.0 * dice(k + 100), -16.0 - 3.0 * dice(k + 200));
            g.append(&star(0.1 + 0.16 * dice(k + 300), hex(0xfff0b8)), Transform::from_translation(at).with_rotation(Quat::from_rotation_z(dice(k + 9))));
        }
        g.append(&moon(hex(0xfff0b4)), put(-8.6, 8.6, -14.0, 0.25, 1.5));
        g
    });
    kids.push(set);

    // Engranajes que giran despacio, cada uno a su aire: no sirven para contar.
    for (x, y, z, r, teeth, c, w) in [
        (-5.3, 6.1, -8.6, 1.9, 14, 0xf0b64a, 0.31), (-8.2, 4.3, -8.9, 1.35, 10, 0xf08ab4, -0.43), (-9.9, 6.9, -9.4, 1.5, 11, 0x8fa8ff, 0.39),
        (5.3, 6.3, -8.6, 1.8, 13, 0x8fa8ff, -0.33), (8.1, 4.4, -8.9, 1.45, 11, 0xf0b64a, 0.41), (10.0, 7.0, -9.4, 1.4, 10, 0xf08ab4, -0.42),
    ] {
        let e = kit.toy(gear(r, teeth, hex(c)), xyz(x, y, z));
        kit.commands.entity(e).insert(Spin(Vec3::Z * w));
        kids.push(e);
    }
    let glass = kit.mats.glass.clone();
    for s in [-1.0f32, 1.0] {
        let turn = Quat::from_rotation_y(-s * 0.22);
        let p = kit.toy(pendulum(), Transform::from_translation(Vec3::new(s * 6.1, 0.0, -4.6) + turn * Vec3::new(0.0, 2.75, 0.12)).with_rotation(turn));
        kit.commands.entity(p).insert(Sway { base: turn, axis: Vec3::Z, amp: 0.17, speed: 1.7 + 0.25 * s, phase: s });
        kids.push(p);
        let (frame, bulb) = sandglass(if s < 0.0 { hex(0x7a55d8) } else { hex(0xe0589a) });
        let at = put(s * 8.4, 0.0, -1.0, s * 0.3, 1.15);
        kids.push(kit.toy(frame, at));
        kids.push(kit.geo(bulb, &glass, at));
        kids.push(lamp(kit, Vec3::new(s * 6.3, 3.4, -2.4), hex(0xffc98a), 420_000.0, 9.0));
    }
    kids.push(lamp(kit, Vec3::new(0.0, 6.2, -1.0), hex(0xffc4e8), 900_000.0, 13.0));
    for (k, (x, y, z)) in [(-7.3, 2.9, -3.4), (-7.9, 3.8, -4.2), (7.4, 3.0, -3.4), (8.1, 3.9, -4.3)].into_iter().enumerate() {
        let mut b = balloon(PLAYER_COLORS[(k * 3 + 1) % 8]);
        b.tex(Tex::Cloth).tube(&[Vec3::ZERO, Vec3::new(0.12, -1.5, 0.0), Vec3::new(-0.05, -3.2, 0.0)], 0.02, CREAM);
        let e = kit.toy(b, xyz(x, y, z).with_scale(Vec3::splat(0.62)));
        kit.commands.entity(e).insert(Bob { base: Vec3::new(x, y, z), amp: 0.16, speed: 0.9 + 0.13 * k as f32, phase: k as f32 * 1.9 });
        kids.push(e);
    }
    for k in 0..5usize {
        let e = kit.toy(props::cloud(k), xyz(-14.0 + 6.5 * k as f32, 8.0 + 1.6 * dice(k), -11.5).with_scale(Vec3::splat(1.0 + 0.5 * dice(k + 2))));
        kit.commands.entity(e).insert(Cross { velocity: Vec3::X * (0.25 + 0.2 * dice(k + 5)), limit: 17.0 });
        kids.push(e);
    }
    kids.extend(flurry(kit, 46, hex(0xffe9b0), Vec3::new(11.0, 9.0, 7.0), -0.1, 0.028));
    kids
}

fn setup(mut kit: Kit, session: Res<Session>, lobby: Res<Lobby>, mut rig: ResMut<CameraRig>) {
    let root = scene_root(&mut kit);
    let n = session.len();
    let mut kids = scenery(&mut kit);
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
        kids.push(plinth(&mut kit, i, at));
        let a = kit.avatar_playing(&p.spec, Transform::from_translation(at + Vec3::Y * PLINTH), Anim::Idle, i as f32);
        kit.commands.entity(a).insert(Actor(i));
        kids.push(a);
    }
    kit.adopt(root, &kids);
    front_camera(&mut rig, spot(0, n).x.abs() * 2.35 + 3.0, 13.6, Vec3::new(0.0, 3.2, 0.0), 0.5);
    // Baja desde la esfera del gran reloj hasta la gente.
    opening(&mut kit, &rig, vec![
        (CLOCK + Vec3::new(-1.6, 1.2, 4.6), CLOCK + Vec3::new(0.0, 0.2, 0.0), 0.8),
        (Vec3::new(3.4, 4.6, 7.4), Vec3::new(0.0, 3.6, -2.4), 0.7),
    ], 0.02);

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

const PLINTH: f32 = 0.32;

/// Peana con forma de corona de reloj de bolsillo, dentada y del color de cada uno.
fn plinth(kit: &mut Kit, i: usize, at: Vec3) -> Entity {
    let mut g = Geo::new();
    g.tex(Tex::Plain).append(&props::pedestal(0.7, PLINTH, PLAYER_COLORS[i]), Transform::IDENTITY);
    for k in 0..18 {
        let q = Quat::from_rotation_y(k as f32 / 18.0 * std::f32::consts::TAU);
        g.rounded_box_q(q * Vec3::Z * 0.72 + Vec3::Y * 0.14, q, Vec3::new(0.06, 0.12, 0.04), 0.02, darken(PLAYER_COLORS[i], 0.15));
    }
    kit.toy(g, Transform::from_translation(at))
}

pub fn miniature(kit: &mut Kit, kids: &mut Vec<Entity>) -> (Vec3, Vec3, f32, Color) {
    kids.extend(scenery(kit));
    kids.push(kit.toy(props::clock(), Transform::from_translation(CLOCK).with_scale(Vec3::splat(1.12))));
    kids.push(kit.toy(props::clock_hand(), Transform::from_translation(CLOCK + Vec3::Z * 0.62).with_rotation(Quat::from_rotation_z(-0.9)).with_scale(Vec3::splat(1.15))));
    for i in 0..3usize {
        let at = Vec3::new((i as f32 - 1.0) * 1.75, 0.0, 1.6 - 0.25 * (i % 2) as f32);
        kids.push(plinth(kit, i, at));
        kids.push(kit.avatar_playing(&dressed(i + 3, [3, 4, 6][i]), Transform::from_translation(at + Vec3::Y * PLINTH), Anim::Think, i as f32 * 1.3));
    }
    for (x, y, s) in [(2.5, 3.3, 1.15), (-2.9, 6.3, 0.95)] {
        kids.push(kit.toy(props::cloud(0), Transform::from_translation(Vec3::new(x, y, CLOCK.z + 1.7)).with_scale(Vec3::splat(s))));
    }
    (Vec3::new(0.0, 3.3, 11.4), Vec3::new(0.0, 2.85, 0.0), 0.62, hex(0xc48fe6))
}

fn play(
    mut kit: Kit,
    time: Res<Time>,
    mut run: ResMut<Run>,
    mut s: ResMut<MentalCount>,
    session: Res<Session>,
    seats: Res<Seats>,
    mut records: ResMut<Records>,
    mut rig: ResMut<CameraRig>,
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
                    close_up(&mut rig, spot(i, n) + Vec3::Y * 1.5, 9.0);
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
