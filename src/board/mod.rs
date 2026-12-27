//! Isla Aventura: el modo de tablero.
//!
//! `Board` guarda la partida entera y sobrevive a los minijuegos. Cada ronda es:
//! anuncio → minijuego → tirada → carrera → casillas especiales. En "Paralelo rápido"
//! el grupo que tira son todos a la vez; en "Clásico por turnos" es uno detrás de otro.

mod ceremony;
pub mod rules;
pub mod scene;

use std::collections::VecDeque;

use bevy::prelude::*;

use crate::avatar::{Anim, AvatarAnim};
use crate::booth::Photos;
use crate::geo::*;
use crate::input::Press;
use crate::kit::Kit;
use crate::minigames::{MinigameId, Outcome, Run, Ttl, accent, gauss, shout};
use crate::network::{PhoneView, PhoneViews};
use crate::podium;
use crate::props;
use crate::state::*;
use crate::ui::nav::Spring;
use crate::ui::scenery::{CameraRig, MainCamera, SceneRoot};
use crate::ui::widgets::*;
use crate::ui::world::{WorldLabel, tag};
use crate::ui::{Activate, UiAction, canvas};
use rules::*;

/// Segundos para tirar antes de que el dado se pare solo.
const ROLL_LIMIT: f32 = 10.0;
const PAWN_SCALE: f32 = 0.95;

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum Phase {
    #[default]
    Intro,
    Announce,
    Roll,
    /// Los dados ya están quietos: se ve cuánto ha sacado cada uno.
    Show,
    Move,
    /// Se aplica la casilla del siguiente jugador de la cola.
    Effect,
    EffectMove,
    Duel,
    DuelEnd,
    Victory,
}

struct Duel {
    who: [usize; 2],
    /// Cuándo se da la señal.
    signal: f32,
    times: [Option<f32>; 2],
    plan: [f32; 2],
    signalled: bool,
}

#[derive(Resource, Default)]
pub struct Board {
    pub round: u32,
    pub pos: Vec<usize>,
    /// Orden de juego, que decide el minijuego.
    pub order: Vec<usize>,
    bonus: Vec<Bonus>,
    phase: Phase,
    t: f32,
    /// Quiénes tiran ahora.
    group: Vec<usize>,
    turn: usize,
    rolls: Vec<Option<Roll>>,
    auto_at: Vec<f32>,
    queue: VecDeque<usize>,
    /// A quién enfoca la cámara durante un efecto.
    focus: Vec<usize>,
    /// Casillas que moverá el efecto en curso, cuando se haya podido leer.
    pending: i32,
    duel: Option<Duel>,
    last: Option<MinigameId>,
    classic: bool,
}

impl Board {
    pub fn new(n: usize) -> Self {
        Self {
            pos: vec![0; n],
            order: (0..n).collect(),
            bonus: vec![Bonus::default(); n],
            rolls: vec![None; n],
            auto_at: vec![0.0; n],
            ..default()
        }
    }

    fn enter(&mut self, p: Phase) {
        self.phase = p;
        self.t = 0.0;
    }

    /// Reparte premios y orden según el minijuego y pasa a tirar los dados.
    pub fn minigame_done(&mut self, outcomes: &[Outcome], movement: Movement) {
        self.order = turn_order(outcomes, &self.order);
        for (b, o) in self.bonus.iter_mut().zip(outcomes) {
            let won = Bonus::for_place(o.place);
            // Un dado dorado de la suerte se suma al premio.
            b.dice += won.dice;
            b.plus += won.plus;
        }
        self.classic = movement == Movement::Classic;
        self.turn = 0;
        self.start_roll();
    }

    fn start_roll(&mut self) {
        self.group = if self.classic { vec![self.order[self.turn]] } else { self.order.clone() };
        self.focus = self.group.clone();
        for i in self.group.clone() {
            self.rolls[i] = None;
            self.auto_at[i] = 0.9 + 1.3 * rand::random::<f32>();
        }
        self.enter(Phase::Roll);
    }

    fn next_minigame(&mut self) -> MinigameId {
        let options: Vec<_> = MinigameId::ALL.into_iter().filter(|m| Some(*m) != self.last).collect();
        let id = options[rand::random_range(0..options.len())];
        self.last = Some(id);
        id
    }

    pub fn standings(&self) -> Vec<usize> {
        standings(&self.pos, &self.order)
    }

    /// Qué hacer cuando ya no quedan casillas que resolver.
    fn after_effects(&mut self) {
        if self.pos.contains(&GOAL) {
            self.focus = vec![self.standings()[0]];
            self.enter(Phase::Victory);
        } else if self.classic && self.turn + 1 < self.order.len() {
            self.turn += 1;
            self.start_roll();
        } else {
            self.enter(Phase::Announce);
        }
    }
}

/// Ficha: `at` recorre el camino de forma continua hasta la casilla del jugador.
#[derive(Component)]
struct Pawn {
    i: usize,
    at: f32,
    offset: Vec3,
}

/// Dado sobre la cabeza; `slot` 0 es el normal y el resto, dorados.
#[derive(Component)]
struct Die {
    i: usize,
    slot: usize,
}

#[derive(Component)]
struct Hud;
#[derive(Component)]
struct Panel;

pub struct BoardPlugin;

impl Plugin for BoardPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Board>()
            .add_systems(OnEnter(Screen::Board), enter)
            .add_systems(
                Update,
                (step, pawns, dice, view, hud, phones).chain().run_if(in_state(Screen::Board)),
            );
        ceremony::plugin(app);
    }
}

fn enter(mut kit: Kit, board: Res<Board>, session: Res<Session>, mut rig: ResMut<CameraRig>, old: Query<Entity, With<SceneRoot>>) {
    old.iter().for_each(|e| kit.commands.entity(e).despawn());
    let root = kit.root(Transform::IDENTITY);
    kit.commands.entity(root).insert((SceneRoot, DespawnOnExit(Screen::Board)));
    let mut kids = Vec::new();
    scene::spawn_island(&mut kit, &mut kids);
    kids.push(scene::spawn_sky(&mut kit));
    for (i, p) in session.players.iter().enumerate() {
        let at = board.pos[i] as f32;
        let offset = slot(i, &board.pos);
        let e = kit.avatar_playing(&p.spec, Transform::from_translation(scene::point(at) + offset).with_scale(Vec3::splat(PAWN_SCALE)), Anim::Idle, i as f32);
        kit.commands.entity(e).insert(Pawn { i, at, offset });
        kids.push(e);
        let t = tag(&mut kit.commands, WorldLabel::over(e, 1.85), &p.spec.name, 19.0, accent(i), Color::WHITE);
        kit.commands.entity(t).insert(DespawnOnExit(Screen::Board));
    }
    kit.adopt(root, &kids);
    rig.speed = 2.6;
    if board.phase == Phase::Intro {
        let (eye, look) = fly_over(0.0);
        rig.cut_to(eye, look, 0.7);
    } else {
        let points: Vec<Vec3> = board.focus.iter().map(|i| scene::point(board.pos[*i] as f32)).collect();
        let (eye, look) = frame(&points);
        rig.cut_to(eye, look, 0.7);
    }
}

/// Sitio de cada ficha dentro de su casilla para no solaparse.
fn slot(i: usize, pos: &[usize]) -> Vec3 {
    let same: Vec<usize> = (0..pos.len()).filter(|j| pos[*j] == pos[i]).collect();
    if same.len() == 1 {
        return Vec3::ZERO;
    }
    let k = same.iter().position(|j| *j == i).unwrap_or(0);
    let a = k as f32 / same.len() as f32 * std::f32::consts::TAU + 0.5;
    let r = 0.42 + 0.075 * same.len() as f32;
    Vec3::new(a.cos() * r, 0.0, a.sin() * r)
}

/// Vuelo de presentación, de la cima a la playa.
fn fly_over(t: f32) -> (Vec3, Vec3) {
    let k = (t / 4.2).clamp(0.0, 1.0);
    let k = k * k * (3.0 - 2.0 * k);
    let a = std::f32::consts::FRAC_PI_2 + 1.5 * (1.0 - k);
    let r = 15.0 + 13.0 * k;
    let eye = Vec3::new(a.cos() * r, 17.0 - 3.0 * k, a.sin() * r);
    (eye, Vec3::new(0.0, 8.5, 0.0).lerp(Vec3::new(0.0, 2.6, 3.0), k))
}

/// Encuadre que abarca a todos los puntos, visto desde fuera de la isla.
fn frame(points: &[Vec3]) -> (Vec3, Vec3) {
    let c = points.iter().sum::<Vec3>() / points.len().max(1) as f32;
    let spread = points.iter().map(|p| p.distance(c)).fold(0.0, f32::max);
    // Con el grupo muy repartido la dirección se estabiliza hacia el frente.
    let out = (Vec3::new(c.x, 0.0, c.z) + Vec3::Z * spread * 0.8).normalize_or(Vec3::Z);
    let dist = 9.5 + spread * 1.75;
    let tilt = (0.5 + spread * 0.05).min(1.05);
    let look = c + Vec3::Y * 0.9;
    (look + (out * tilt.cos() + Vec3::Y * tilt.sin()) * dist, look)
}

fn view(board: Res<Board>, pawns: Query<(&Pawn, &Transform)>, mut rig: ResMut<CameraRig>) {
    if board.phase == Phase::Intro {
        let (eye, look) = fly_over(board.t);
        rig.aim(eye, look, 0.7);
        return;
    }
    let mut points: Vec<Vec3> = pawns.iter().filter(|p| board.focus.contains(&p.0.i)).map(|p| p.1.translation).collect();
    if board.phase == Phase::Announce {
        points = pawns.iter().map(|p| p.1.translation).collect();
    }
    if !points.is_empty() {
        let (mut eye, look) = frame(&points);
        if board.phase == Phase::Victory {
            // Vuelta de honor alrededor del ganador.
            let q = Quat::from_rotation_y((board.t * 0.35).sin() * 0.8);
            eye = look + q * (eye - look) * 0.8;
        }
        rig.aim(eye, look, 0.7);
    }
}

fn pawns(time: Res<Time>, board: Res<Board>, rig: Res<CameraRig>, mut q: Query<(&mut Pawn, &mut Transform, &mut AvatarAnim)>) {
    let dt = time.delta_secs();
    let speed = if board.classic { 3.1 } else { 4.0 };
    for (mut p, mut t, mut anim) in &mut q {
        let goal = board.pos[p.i] as f32;
        let running = matches!(board.phase, Phase::Move | Phase::EffectMove) && (p.at - goal).abs() > 1e-3;
        let back = goal < p.at;
        if running {
            let step = speed * dt;
            p.at = if (goal - p.at).abs() <= step { goal } else { p.at + step * (goal - p.at).signum() };
        }
        let want = if running { Vec3::ZERO } else { slot(p.i, &board.pos) };
        p.offset = p.offset.lerp(want, 1.0 - (-7.0 * dt).exp());
        let hop = (p.at.fract() * std::f32::consts::PI).sin().abs() * 0.38;
        t.translation = scene::point(p.at) + p.offset + Vec3::Y * hop;

        // Corre hacia donde va y, parado, mira a la cámara.
        let dir = if running {
            scene::heading(p.at) * if back { -1.0 } else { 1.0 }
        } else {
            ((rig.eye - t.translation) * Vec3::new(1.0, 0.0, 1.0)).normalize_or(Vec3::Z)
        };
        let turn = Quat::from_rotation_y(dir.x.atan2(dir.z));
        t.rotation = t.rotation.slerp(turn, 1.0 - (-10.0 * dt).exp());
        let rolling = board.phase == Phase::Roll && board.group.contains(&p.i);
        anim.play(match board.phase {
            _ if running => if back { Anim::Walk } else { Anim::Run },
            Phase::Roll if rolling && board.rolls[p.i].is_none() => Anim::LookUp,
            Phase::Show if board.group.contains(&p.i) => Anim::Cheer,
            Phase::Victory => if board.focus == [p.i] { Anim::Party } else { Anim::Wave },
            Phase::Duel if board.focus.contains(&p.i) => Anim::Think,
            _ => Anim::Idle,
        });
    }
}

/// Crea, gira y para los dados.
fn dice(
    mut kit: Kit,
    time: Res<Time>,
    board: Res<Board>,
    camera: Single<&Transform, (With<MainCamera>, Without<Die>)>,
    pawns: Query<(&Pawn, &Transform), Without<Die>>,
    mut dice: Query<(Entity, &Die, &mut Transform), Without<Pawn>>,
) {
    let on = matches!(board.phase, Phase::Roll | Phase::Show);
    if !on {
        dice.iter().for_each(|d| kit.commands.entity(d.0).despawn());
        return;
    }
    if dice.is_empty() {
        for &i in &board.group {
            for slot in 0..=board.bonus[i].dice as usize {
                let g = if slot == 0 { props::die(Color::WHITE, hex(0x3a3550)) } else { props::die(hex(0xffcb3a), Color::WHITE) };
                let m = kit.mats.gloss.clone();
                let e = kit.geo(g, &m, Transform::from_scale(Vec3::splat(0.01)));
                kit.commands.entity(e).insert((Die { i, slot }, SceneRoot, DespawnOnExit(Screen::Board)));
            }
        }
        return;
    }
    let dt = time.delta_secs();
    let now = time.elapsed_secs();
    let ease = 1.0 - (-12.0 * dt).exp();
    for (e, d, mut t) in &mut dice {
        if !board.group.contains(&d.i) {
            kit.commands.entity(e).despawn();
            continue;
        }
        let Some((_, at)) = pawns.iter().find(|p| p.0.i == d.i) else { continue };
        let side = (d.slot as f32 - board.bonus[d.i].dice as f32 / 2.0) * 0.82;
        t.translation = at.translation + Vec3::Y * (2.55 + 0.06 * (now * 4.0 + d.i as f32).sin()) + camera.rotation * Vec3::X * side;
        let size = if d.slot == 0 { 0.74 } else { 0.56 };
        t.scale = t.scale.lerp(Vec3::splat(size), ease);
        match &board.rolls[d.i] {
            Some(r) => {
                let v = if d.slot == 0 { r.die } else { r.extra[d.slot - 1] };
                t.rotation = t.rotation.slerp(camera.rotation * props::die_face(v), ease);
            }
            None => {
                let axis = Vec3::new(1.0 + d.slot as f32, 0.7, 0.4 + d.i as f32 * 0.1).normalize();
                t.rotate(Quat::from_axis_angle(axis, 11.0 * dt));
            }
        }
    }
}

fn float_tag(kit: &mut Kit, e: Entity, text: &str, size: f32, color: Color, seconds: f32) {
    let t = tag(&mut kit.commands, WorldLabel::over(e, 2.75), text, size, color, Color::WHITE);
    kit.commands.entity(t).insert((Ttl(seconds), DespawnOnExit(Screen::Board)));
}

fn step(
    mut kit: Kit,
    time: Res<Time>,
    mut b: ResMut<Board>,
    session: Res<Session>,
    seats: Res<Seats>,
    lobby: Res<Lobby>,
    mut run: ResMut<Run>,
    mut photos: Photos,
    mut next: ResMut<NextState<Screen>>,
    mut presses: MessageReader<Press>,
    mut actions: MessageReader<Activate>,
    pawns: Query<(Entity, &Pawn, &Transform)>,
    panels: Query<Entity, With<Panel>>,
) {
    let n = session.len();
    let b = &mut *b;
    let first = b.t == 0.0;
    b.t += time.delta_secs().max(1e-6);
    let pressed: Vec<usize> = presses.read().map(|p| p.0).filter(|i| *i < n).collect();
    let skip = actions.read().any(|a| matches!(a.0, UiAction::Default | UiAction::Continue)) || !pressed.is_empty();
    let entity = |i: usize| pawns.iter().find(|p| p.1.i == i).map(|p| p.0).unwrap_or(Entity::PLACEHOLDER);
    let arrived = |b: &Board| pawns.iter().all(|p| (p.1.at - b.pos[p.1.i] as f32).abs() < 1e-3);
    let close_panels = |kit: &mut Kit| panels.iter().for_each(|e| kit.commands.entity(e).despawn());

    match b.phase {
        Phase::Intro => {
            if first {
                let e = canvas(&mut kit.commands, 9, |p| {
                    p.spawn((centered(at(0.0, 60.0, 1280.0, 110.0)), Spring::from(0.5)))
                        .with_children(|p| stroked(p, "Isla Aventura", Stroke::title(92.0, hex(0xff8a1f))));
                    p.spawn((centered(at(0.0, 176.0, 1280.0, 50.0)), Spring::pop(0.4))).with_children(|p| {
                        stroked(p, "¡Gana quien llegue antes al tesoro de la cima!", Stroke { size: 34.0, fill: Color::WHITE, outline: hex(0x1d6fa8), width: 4.0, shadow: None })
                    });
                });
                kit.commands.entity(e).insert((Panel, DespawnOnExit(Screen::Board)));
            }
            if b.t > 5.0 || (skip && b.t > 0.8) {
                close_panels(&mut kit);
                b.enter(Phase::Announce);
            }
        }
        Phase::Announce => {
            if first {
                b.round += 1;
                let id = b.next_minigame();
                *run = Run::new(id, true);
                let picture = photos.minigame(id);
                let round = b.round;
                let e = canvas(&mut kit.commands, 12, |p| {
                    window(p, 390.0, 110.0, 500.0, 440.0, |p| {
                        p.spawn(centered(at(0.0, 12.0, 494.0, 66.0)))
                            .with_children(|p| stroked(p, &format!("Ronda {round}"), Stroke::title(50.0, hex(0xff8a1f))));
                        p.spawn((
                            Node { border_radius: BorderRadius::all(px(20.0)), overflow: Overflow::clip(), ..at(47.0, 90.0, 400.0, 250.0) },
                            ImageNode::new(picture),
                        ));
                        p.spawn(centered(at(0.0, 350.0, 494.0, 74.0))).with_children(|p| stroked(p, id.info().title, Stroke::title(44.0, PINK)));
                    });
                });
                kit.commands.entity(e).insert((Panel, DespawnOnExit(Screen::Board)));
            }
            if b.t > 3.2 || (skip && b.t > 0.8) {
                next.set(Screen::Minigame);
                b.t = f32::MIN; // evita repetir la transición
            }
        }
        Phase::Roll => {
            if first && b.classic {
                let i = b.group[0];
                let e = canvas(&mut kit.commands, 9, |p| {
                    p.spawn((centered(at(0.0, 24.0, 1280.0, 90.0)), Spring::from(0.4)))
                        .with_children(|p| stroked(p, &format!("Turno de {}", session.name(i)), Stroke::title(60.0, accent(i))));
                });
                kit.commands.entity(e).insert((Ttl(2.0), SceneRoot, DespawnOnExit(Screen::Board)));
            }
            for i in b.group.clone() {
                let auto = session.automatic(&seats, i);
                let stop = b.t > ROLL_LIMIT || if auto { b.t > b.auto_at[i] } else { b.t > 0.35 && pressed.contains(&i) };
                if b.rolls[i].is_none() && stop {
                    b.rolls[i] = Some(Roll::random(b.bonus[i]));
                }
            }
            if b.group.iter().all(|i| b.rolls[*i].is_some()) {
                b.enter(Phase::Show);
            }
        }
        Phase::Show => {
            if first {
                for &i in &b.group {
                    if let Some(r) = &b.rolls[i] {
                        let t = tag(&mut kit.commands, WorldLabel::over(entity(i), 3.5), &r.label(), 46.0, accent(i), Color::WHITE);
                        kit.commands.entity(t).insert((Ttl(1.3), DespawnOnExit(Screen::Board)));
                    }
                }
            }
            if b.t > 1.3 {
                for i in b.group.clone() {
                    let steps = b.rolls[i].take().map_or(0, |r| r.total());
                    b.pos[i] = advance(b.pos[i], steps);
                    b.bonus[i] = Bonus::default();
                }
                b.enter(Phase::Move);
            }
        }
        Phase::Move => {
            if b.t > 0.2 && arrived(b) {
                b.queue = b.order.iter().copied().filter(|i| b.group.contains(i)).collect();
                b.enter(Phase::Effect);
            }
        }
        Phase::Effect => {
            if first {
                // Alguien ha coronado: las casillas pendientes ya no importan.
                if b.pos.contains(&GOAL) {
                    b.queue.clear();
                }
                let Some(i) = b.queue.pop_front() else {
                    b.after_effects();
                    return;
                };
                let kind = tile(b.pos[i]);
                if !matches!(kind, Tile::Forward | Tile::Back | Tile::Luck | Tile::Duel) {
                    b.t = 0.0; // el siguiente, en el próximo fotograma
                    return;
                }
                b.focus = vec![i];
                let steps = match kind {
                    Tile::Forward => {
                        float_tag(&mut kit, entity(i), "¡+2 casillas!", 42.0, hex(0x1fa653), 1.6);
                        2
                    }
                    Tile::Back => {
                        float_tag(&mut kit, entity(i), "¡-2 casillas!", 42.0, hex(0xe5343f), 1.6);
                        -2
                    }
                    Tile::Luck => {
                        let luck = Luck::ALL[rand::random_range(0..Luck::ALL.len())];
                        if luck == Luck::GoldenDie {
                            b.bonus[i].dice += 1;
                        }
                        let (title, text) = luck.text();
                        let face = photos.portrait(&session.players[i].spec);
                        let e = canvas(&mut kit.commands, 12, |p| {
                            window(p, 340.0, 70.0, 600.0, 170.0, |p| {
                                p.spawn(at(22.0, 34.0, 96.0, 96.0)).with_children(|p| portrait(p, 96.0, PLAYER_COLORS[i], face));
                                p.spawn(centered(at(126.0, 14.0, 460.0, 80.0))).with_children(|p| stroked(p, title, Stroke::title(38.0, hex(0xffa800))));
                                p.spawn(centered(at(126.0, 92.0, 460.0, 60.0))).with_children(|p| label(p, text, 24.0, INK));
                            });
                        });
                        kit.commands.entity(e).insert((Ttl(2.4), DespawnOnExit(Screen::Board)));
                        luck.steps(i, &b.pos)
                    }
                    _ => match rival(i, &b.pos) {
                        Some(j) => {
                            start_duel(&mut kit, b, [i, j], &session, lobby.difficulty, &mut photos);
                            return;
                        }
                        None => 0,
                    },
                };
                b.pending = steps;
            } else if b.t > if tile(b.pos[b.focus[0]]) == Tile::Luck { 2.4 } else { 1.2 } {
                let i = b.focus[0];
                b.pos[i] = advance(b.pos[i], b.pending);
                b.enter(Phase::EffectMove);
            }
        }
        Phase::EffectMove => {
            if b.t > 0.4 && arrived(b) {
                b.enter(Phase::Effect);
            }
        }
        Phase::Duel => {
            let t = b.t;
            let Some(d) = &mut b.duel else {
                b.enter(Phase::Effect);
                return;
            };
            if !d.signalled && t >= d.signal {
                d.signalled = true;
                shout(&mut kit.commands, "¡YA!", hex(0xf5464f), 0.9);
            }
            for k in 0..2 {
                let i = d.who[k];
                if d.times[k].is_none() && t > 0.6 {
                    let auto = session.automatic(&seats, i);
                    if auto && t >= d.signal + d.plan[k] {
                        d.times[k] = Some(d.plan[k]);
                    } else if !auto && pressed.contains(&i) {
                        d.times[k] = Some(t - d.signal);
                    }
                }
            }
            // Basta una pulsación buena para decidir; adelantarse da la victoria al otro.
            let early = d.times.iter().flatten().any(|t| *t < 0.0);
            let settled = d.times.iter().flatten().count() > 0 && d.signalled;
            if early || settled || t > d.signal + 4.0 {
                let mut times = d.times;
                if early {
                    times.iter_mut().filter(|t| t.is_none()).for_each(|t| *t = Some(9.0));
                }
                let w = duel_winner(times[0], times[1]);
                let (win, lose) = (d.who[w], d.who[1 - w]);
                let text = match times[w] {
                    _ if early => format!("¡{} se ha adelantado!", session.name(lose)),
                    Some(t) => format!("¡{} gana en {} s!", session.name(win), crate::minigames::decimal(t, 2)),
                    None => format!("¡{} gana!", session.name(win)),
                };
                close_panels(&mut kit);
                shout(&mut kit.commands, &text, accent(win), 1.7);
                float_tag(&mut kit, entity(win), "+3", 48.0, hex(0x1fa653), 1.7);
                b.focus = vec![win];
                b.pending = DUEL_PRIZE;
                b.duel = None;
                b.enter(Phase::DuelEnd);
            }
        }
        Phase::DuelEnd => {
            if b.t > 1.6 {
                let i = b.focus[0];
                b.pos[i] = advance(b.pos[i], b.pending);
                b.enter(Phase::EffectMove);
            }
        }
        Phase::Victory => {
            if first {
                let i = b.focus[0];
                shout(&mut kit.commands, &format!("¡{} corona la cima!", session.name(i)), accent(i), 4.0);
                for e in podium::confetti(&mut kit, scene::point(GOAL as f32) + Vec3::Y * 2.0, 90, false) {
                    kit.commands.entity(e).insert(DespawnOnExit(Screen::Board));
                }
            }
            if b.t > 5.0 || (skip && b.t > 1.5) {
                next.set(Screen::Ceremony);
                b.t = f32::MIN;
            }
        }
    }
}

fn start_duel(kit: &mut Kit, b: &mut Board, who: [usize; 2], session: &Session, difficulty: Difficulty, photos: &mut Photos) {
    b.focus = who.to_vec();
    b.duel = Some(Duel {
        who,
        signal: 2.2 + 2.0 * rand::random::<f32>(),
        times: [None; 2],
        plan: std::array::from_fn(|_| gauss(difficulty.pick(0.62, 0.42, 0.29), 0.07).max(0.17)),
        signalled: false,
    });
    b.enter(Phase::Duel);
    let faces = who.map(|i| photos.portrait(&session.players[i].spec));
    let e = canvas(&mut kit.commands, 12, |p| {
        window(p, 290.0, 40.0, 700.0, 220.0, |p| {
            p.spawn(centered(at(0.0, 8.0, 694.0, 62.0))).with_children(|p| stroked(p, "¡Duelo rápido!", Stroke::title(44.0, VIOLET)));
            for (k, face) in faces.into_iter().enumerate() {
                let i = who[k];
                p.spawn(Node { flex_direction: FlexDirection::Column, row_gap: px(4.0), ..centered(at(40.0 + 410.0 * k as f32, 72.0, 204.0, 130.0)) }).with_children(|p| {
                    portrait(p, 84.0, PLAYER_COLORS[i], face);
                    label(p, session.name(i), 24.0, INK);
                });
            }
            p.spawn(centered(at(247.0, 84.0, 200.0, 60.0))).with_children(|p| stroked(p, "VS", Stroke::title(50.0, hex(0xf5464f))));
            p.spawn(centered(at(227.0, 146.0, 240.0, 54.0))).with_children(|p| paragraph(p, "Pulsa cuando salga «¡YA!», ¡ni antes ni después!", 18.0, INK, 230.0));
        });
    });
    kit.commands.entity(e).insert((Panel, DespawnOnExit(Screen::Board)));
}

/// Tira inferior con el estado de todos.
fn hud(
    mut commands: Commands,
    b: Res<Board>,
    session: Res<Session>,
    seats: Res<Seats>,
    mut photos: Photos,
    old: Query<Entity, With<Hud>>,
    mut last: Local<String>,
) {
    // Personas que aún tienen que tirar.
    let waiting = b.phase == Phase::Roll && b.group.iter().any(|i| b.rolls[*i].is_none() && !session.automatic(&seats, *i));
    let key = format!("{waiting}{:?}{:?}{:?}{:?}{:?}", b.pos, b.order, b.bonus, b.focus, (b.round, b.phase == Phase::Intro));
    if *last == key && !old.is_empty() {
        return;
    }
    *last = key;
    old.iter().for_each(|e| commands.entity(e).despawn());
    if b.phase == Phase::Intro {
        // Raíz vacía: así se sabe que ya está dibujado.
        commands.spawn((Node::default(), Hud, DespawnOnExit(Screen::Board)));
        return;
    }
    let n = session.len();
    let w = ((1256.0 - 8.0 * (n as f32 - 1.0)) / n as f32).min(212.0);
    let face_size = if n > 6 { 40.0 } else { 50.0 };
    let rank = b.standings();
    let e = canvas(&mut commands, 8, |p| {
        p.spawn((
            Node { border_radius: BorderRadius::MAX, ..centered(at(20.0, 16.0, 150.0, 48.0)) },
            BackgroundColor(alpha(Color::WHITE, 0.92)),
            soft_shadow(0.3),
        ))
        .with_children(|p| label(p, format!("Ronda {}", b.round.max(1)), 25.0, hex(0xe87400)));
        if waiting {
            p.spawn((
                Node { border_radius: BorderRadius::MAX, ..centered(at(400.0, 540.0, 480.0, 46.0)) },
                BackgroundColor(alpha(PLUM, 0.85)),
                Spring::pop(0.0),
            ))
            .with_children(|p| label(p, "¡Pulsa tu botón para tirar el dado!", 24.0, Color::WHITE));
        }
        p.spawn(Node { column_gap: px(8.0), align_items: AlignItems::End, justify_content: JustifyContent::Center, ..at(0.0, 612.0, 1280.0, 98.0) }).with_children(|p| {
            for &i in &b.order {
                let active = b.focus.contains(&i) && b.focus.len() < n;
                let c = PLAYER_COLORS[i];
                let face = photos.portrait(&session.players[i].spec);
                p.spawn((
                    Node { width: px(w), height: px(if active { 94.0 } else { 82.0 }), align_items: AlignItems::Center, column_gap: px(8.0), padding: UiRect::horizontal(px(8.0)), border: UiRect::all(px(4.0)), border_radius: BorderRadius::all(px(18.0)), ..default() },
                    BackgroundColor(if active { hex(0xfff3c4) } else { alpha(Color::WHITE, 0.92) }),
                    BorderColor::all(c),
                    soft_shadow(0.3),
                ))
                .with_children(|p| {
                    portrait(p, face_size, c, face);
                    p.spawn(Node { flex_direction: FlexDirection::Column, ..default() }).with_children(|p| {
                        let name = session.name(i);
                        let size = ((w - face_size - 30.0) * 1.75 / name.chars().count().max(6) as f32).clamp(11.0, 20.0);
                        p.spawn((Text::new(name), bold(size), TextColor(darken(c, 0.12)), TextLayout::new_with_no_wrap()));
                        let place = rank.iter().position(|j| *j == i).unwrap_or(0) + 1;
                        let spot = match b.pos[i] {
                            0 => "Salida".to_string(),
                            GOAL => "¡Cima!".to_string(),
                            v => format!("{v} / {GOAL}"),
                        };
                        label(p, if w > 170.0 && b.pos[i] > 0 { format!("{place}º · {spot}") } else { spot }, 18.0, INK);
                    });
                    if b.bonus[i] != Bonus::default() {
                        p.spawn((
                            Node { padding: UiRect::axes(px(9.0), px(2.0)), border_radius: BorderRadius::MAX, position_type: PositionType::Absolute, right: px(6.0), top: px(-16.0), ..default() },
                            BackgroundColor(GOLD),
                        ))
                        .with_children(|p| label(p, b.bonus[i].label(), 14.0, hex(0x6b4300)));
                    }
                });
            }
        });
    });
    commands.entity(e).insert((Hud, DespawnOnExit(Screen::Board)));
}

fn phones(b: Res<Board>, session: Res<Session>, seats: Res<Seats>, mut views: ResMut<PhoneViews>) {
    for i in 0..session.len() {
        if !seats.0[i].online() {
            continue;
        }
        let spot = if b.pos[i] == 0 { "Estás en la salida".to_string() } else { format!("Casilla {} de {GOAL}", b.pos[i]) };
        let wait = |text: String| PhoneView::Wait { title: spot.clone(), text, edit: false };
        views.0[i] = Some(match b.phase {
            Phase::Roll if b.group.contains(&i) && b.rolls[i].is_none() => PhoneView::Roll {
                title: "¡Tira el dado!".into(),
                text: match b.bonus[i].label() {
                    "" => "Toca o agita el móvil".into(),
                    l => format!("Premio: {}", l.to_lowercase()),
                },
            },
            Phase::Roll | Phase::Show => match &b.rolls[i] {
                Some(r) => wait(format!("¡Has sacado {}!", r.total())),
                None => wait(format!("Turno de {}", session.name(b.group[0]))),
            },
            Phase::Duel => match b.duel.as_ref().and_then(|d| d.who.iter().position(|w| *w == i).map(|k| (d, k))) {
                Some((d, k)) => PhoneView::Play {
                    title: "¡Duelo rápido!".into(),
                    text: "Espera al «¡YA!» de la pantalla".into(),
                    button: "¡YA!".into(),
                    enabled: d.times[k].is_none(),
                    double: false,
                },
                None => wait("Hay un duelo en marcha…".into()),
            },
            Phase::Announce => wait("¡Prepárate para el minijuego!".into()),
            Phase::Victory => wait(if b.focus == [i] { "¡El tesoro es tuyo!".into() } else { format!("¡{} ha llegado a la cima!", session.name(b.focus[0])) }),
            _ => wait("Mira la pantalla".into()),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn outcomes(places: &[usize]) -> Vec<Outcome> {
        places.iter().map(|p| Outcome { place: *p, detail: String::new() }).collect()
    }

    #[test]
    fn minigame_gives_bonus_and_order() {
        let mut b = Board::new(3);
        b.bonus[2].dice = 1; // dado dorado de una casilla de la suerte
        b.minigame_done(&outcomes(&[2, 3, 1]), Movement::Parallel);
        assert_eq!(b.order, [2, 0, 1]);
        assert_eq!(b.bonus[2].dice, 2);
        assert_eq!(b.bonus[0].plus, 1);
        assert_eq!((b.phase, b.group.len()), (Phase::Roll, 3));
    }

    #[test]
    fn classic_plays_one_at_a_time_then_next_round() {
        let mut b = Board::new(3);
        b.minigame_done(&outcomes(&[2, 3, 1]), Movement::Classic);
        assert_eq!(b.group, [2]);
        b.after_effects();
        assert_eq!((b.phase, b.group.as_slice()), (Phase::Roll, &[0][..]));
        b.after_effects();
        b.after_effects();
        assert_eq!(b.phase, Phase::Announce);
    }

    #[test]
    fn reaching_the_summit_ends_the_game() {
        let mut b = Board::new(3);
        b.minigame_done(&outcomes(&[2, 3, 1]), Movement::Parallel);
        b.pos = vec![GOAL, GOAL, 12];
        b.after_effects();
        assert_eq!((b.phase, b.focus.as_slice()), (Phase::Victory, &[0][..]));
        assert_eq!(b.standings(), [0, 1, 2]);
    }

    #[test]
    fn minigames_do_not_repeat_back_to_back() {
        let mut b = Board::new(2);
        let v: Vec<_> = (0..60).map(|_| b.next_minigame()).collect();
        assert!(v.windows(2).all(|w| w[0] != w[1]));
        assert!(MinigameId::ALL.iter().all(|m| v.contains(m)));
    }

    #[test]
    fn pawns_on_the_same_tile_spread_out() {
        let pos = [3, 3, 3, 3, 3, 3, 3, 3];
        for i in 0..8 {
            for j in 0..i {
                assert!(slot(i, &pos).distance(slot(j, &pos)) > 0.6);
            }
        }
        assert_eq!(slot(0, &[1, 2]), Vec3::ZERO);
    }
}
