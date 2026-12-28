//! Isla Aventura: el modo de tablero.
//!
//! `Board` guarda la partida entera y sobrevive a los minijuegos. Las reglas están en
//! `rules` (sin nada de 3D); aquí se marca el ritmo. Cada ronda es: anuncio → minijuego →
//! tirada → carrera → casillas especiales, una a una. En "Paralelo rápido" el grupo que
//! tira son todos a la vez; en "Clásico por turnos" es uno detrás de otro.

pub mod art;
mod ceremony;
mod fx;
mod models;
pub mod rules;
pub mod scene;
pub mod terrain;

use std::collections::VecDeque;

use bevy::prelude::*;

use crate::avatar::{Anim, AvatarAnim};
use crate::booth::Photos;
use crate::geo::*;
use crate::input::Press;
use crate::kit::Kit;
use crate::minigames::{MinigameId, Outcome, Run, Ttl, accent, shout};
use crate::network::{PhoneView, PhoneViews};
use crate::podium;
use crate::props;
use crate::sky::{self, Look, Mood};
use crate::state::*;
use crate::ui::nav::Spring;
use crate::ui::scenery::{CameraRig, MainCamera, SceneRoot};
use crate::ui::widgets::*;
use crate::ui::world::{WorldLabel, tag};
use crate::ui::{Activate, UiAction, canvas};
use rules::*;
use terrain::{outward, point, visible};

/// Segundos para tirar antes de que el dado se pare solo.
const ROLL_LIMIT: f32 = 8.0;
/// Lo que tarda la CPU en parar su dado.
const BOT_ROLL: f32 = 0.4;
/// Y en resolver una casilla con dado: muralla, precipicio, tornado, dinosaurio…
const BOT_EVENT: f32 = 0.5;
/// Lo que se ve quieto un dado ya tirado.
const SHOW: f32 = 0.7;
pub const PAWN_SCALE: f32 = 0.82;

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum Phase {
    #[default]
    Intro,
    Announce,
    Roll,
    /// Los dados ya están quietos: se ve cuánto ha sacado cada uno.
    Show,
    Move,
    /// Alguien ha caído en una casilla especial: cartel y, si hace falta, dado.
    Event,
    /// Se ve lo que ha provocado la casilla.
    Outcome,
    Victory,
}

/// Cartel de casilla especial, en la pantalla y en los móviles.
#[derive(Clone, Debug, PartialEq)]
struct Banner {
    who: usize,
    tile: Tile,
    title: String,
    text: String,
    /// Rival afectado y lo que lee en su móvil.
    victim: Option<(usize, String)>,
}

#[derive(Resource, Default)]
pub struct Board {
    pub round: u32,
    pub world: Island,
    /// Orden de juego, que decide el minijuego.
    pub order: Vec<usize>,
    medals: Vec<Medal>,
    phase: Phase,
    t: f32,
    /// Quiénes tiran ahora.
    group: Vec<usize>,
    /// Quiénes han sacado dobles y repiten.
    encore: Vec<usize>,
    turn: usize,
    rolls: Vec<Option<Roll>>,
    event: Option<Landing>,
    event_die: Option<u8>,
    banner: Option<Banner>,
    /// Desplazamientos por animar; los recogen las fichas.
    moves: Vec<Move>,
    /// A quién enfoca la cámara.
    focus: Vec<usize>,
    last: Option<MinigameId>,
}

impl Board {
    pub fn new(n: usize) -> Self {
        Self {
            world: Island::new(n, false),
            order: (0..n).collect(),
            medals: vec![Medal::None; n],
            rolls: vec![None; n],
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
        self.medals = outcomes.iter().map(|o| Medal::for_place(o.place)).collect();
        self.world.classic = movement == Movement::Classic;
        self.turn = 0;
        self.start_turn();
    }

    fn start_turn(&mut self) {
        let group = if self.world.classic { vec![self.order[self.turn]] } else { self.order.clone() };
        self.start_roll(group);
    }

    fn start_roll(&mut self, group: Vec<usize>) {
        group.iter().for_each(|i| self.rolls[*i] = None);
        self.focus = group.clone();
        self.group = group;
        self.banner = None;
        self.enter(Phase::Roll);
    }

    fn next_minigame(&mut self) -> MinigameId {
        let options: Vec<_> = MinigameId::ALL.into_iter().filter(|m| Some(*m) != self.last).collect();
        let id = options[rand::random_range(0..options.len())];
        self.last = Some(id);
        id
    }

    pub fn standings(&self) -> Vec<usize> {
        self.world.standings(&self.order)
    }

    /// Usa las tiradas del grupo: gasta los premios, apunta los dobles y mueve.
    fn play_rolls(&mut self) {
        for i in self.group.clone() {
            let Some(r) = self.rolls[i].take() else { continue };
            self.medals[i] = Medal::None;
            if r.doubles() {
                self.encore.push(i);
            }
            let m = self.world.play(i, r.total());
            self.moves.extend(m);
        }
        self.enter(Phase::Move);
    }

    /// Qué hacer cuando ya no quedan casillas que resolver. Devuelve si el volcán se ha
    /// apagado.
    fn after_events(&mut self) -> bool {
        self.banner = None;
        self.event = None;
        if let Some(w) = self.world.winner {
            self.focus = vec![w];
            self.enter(Phase::Victory);
            return false;
        }
        if !self.encore.is_empty() {
            let group = std::mem::take(&mut self.encore);
            self.start_roll(group);
            return false;
        }
        let calm = self.world.end_turn();
        if self.world.classic && self.turn + 1 < self.order.len() {
            self.turn += 1;
            self.start_turn();
        } else {
            self.enter(Phase::Announce);
        }
        calm
    }

    /// Jugadores con un dado en marcha y si es el de una casilla.
    fn rolling(&self) -> (&[usize], bool) {
        match self.phase {
            Phase::Roll | Phase::Show => (&self.group, false),
            Phase::Event => match &self.event {
                Some(e) if e.wants_die() => (std::slice::from_ref(&e.who), true),
                _ => (&[], false),
            },
            _ => (&[], false),
        }
    }

    fn place(&self, i: usize) -> Place {
        self.world.runners[i].place
    }
}

/// Ficha: recorre en orden los desplazamientos pendientes.
#[derive(Component)]
pub struct Pawn {
    i: usize,
    at: Place,
    legs: VecDeque<Move>,
    t: f32,
    offset: Vec3,
}

/// Dado sobre la cabeza; `slot` 0 es el normal y 1, el de premio.
#[derive(Component, Clone, Copy, PartialEq)]
struct Die {
    i: usize,
    slot: usize,
    event: bool,
}

#[derive(Component)]
struct Hud;
#[derive(Component)]
struct BannerHud;
#[derive(Component)]
struct Panel;

pub struct BoardPlugin;

impl Plugin for BoardPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Board>()
            .add_systems(OnEnter(Screen::Board), enter)
            .add_systems(
                Update,
                (step, pawns, fx::riding, dice, view, names, hud, banner, phones).chain().run_if(in_state(Screen::Board)),
            );
        scene::plugin(app);
        ceremony::plugin(app);
    }
}

fn enter(mut kit: Kit, mut board: ResMut<Board>, session: Res<Session>, lobby: Res<Lobby>, mut rig: ResMut<CameraRig>, mut mood: ResMut<Mood>, old: Query<Entity, With<SceneRoot>>) {
    old.iter().for_each(|e| kit.commands.entity(e).despawn());
    let root = kit.root(Transform::IDENTITY);
    kit.commands.entity(root).insert((SceneRoot, DespawnOnExit(Screen::Board)));
    board.world.classic = lobby.movement() == Movement::Classic;
    board.moves.clear();
    let mut kids = Vec::new();
    scene::spawn_island(&mut kit, &mut kids, Some(&board.world));
    kids.extend(sky::spawn(&mut kit, hex(0xb4e6ff), hex(0x2584ee)));
    mood.cut(if board.world.eruption > 0 { Look::ERUPTION } else { Look::DAY });
    for (i, p) in session.players.iter().enumerate() {
        let at = board.place(i);
        let offset = slot(i, &board.world.runners);
        let e = kit.avatar_playing(&p.spec, Transform::from_translation(point(at) + offset).with_scale(Vec3::splat(PAWN_SCALE)), Anim::Idle, i as f32);
        kit.commands.entity(e).insert(Pawn { i, at, legs: VecDeque::new(), t: 0.0, offset });
        kids.push(e);
        let t = tag(&mut kit.commands, WorldLabel::over(e, 1.95), &p.spec.name, 20.0, accent(i), Color::WHITE);
        kit.commands.entity(t).insert((NameTag(i), DespawnOnExit(Screen::Board)));
    }
    kit.adopt(root, &kids);
    rig.speed = 3.2;
    let (eye, look) = if board.phase == Phase::Intro {
        fly_over(0.0, point(Place::Isle(0)))
    } else {
        frame(&board.focus.iter().map(|i| point(board.place(*i))).collect::<Vec<_>>())
    };
    rig.cut_to(eye, look, 0.7);
}

#[derive(Component)]
struct NameTag(usize);

/// Los nombres se apilan cuando varios comparten casilla y no estorban en la presentación.
fn names(board: Res<Board>, mut q: Query<(&NameTag, &mut WorldLabel, &mut Node)>) {
    let r = &board.world.runners;
    for (n, mut label, mut node) in &mut q {
        let below = (0..n.0).filter(|j| r[*j].place == r[n.0].place).count();
        label.at.y += (1.95 + 0.34 * below as f32 - label.at.y) * 0.2;
        let d = if board.phase == Phase::Intro { Display::None } else { Display::Flex };
        if node.display != d {
            node.display = d;
        }
    }
}

/// Sitio de cada ficha dentro de su casilla para no solaparse.
fn slot(i: usize, runners: &[Runner]) -> Vec3 {
    let same: Vec<usize> = (0..runners.len()).filter(|j| runners[*j].place == runners[i].place).collect();
    if same.len() == 1 {
        return Vec3::ZERO;
    }
    let k = same.iter().position(|j| *j == i).unwrap_or(0);
    let a = k as f32 / same.len() as f32 * std::f32::consts::TAU + 0.5;
    let r = 0.36 + 0.06 * same.len() as f32;
    Vec3::new(a.cos() * r, 0.0, a.sin() * r)
}

/// Vista general de la isla, volcán incluido.
fn overview() -> (Vec3, Vec3) {
    (Vec3::new(1.0, 24.0, 62.0), Vec3::new(-8.5, 5.6, 4.0))
}

/// Vuelo de presentación, de la vista general a la salida.
fn fly_over(t: f32, start: Vec3) -> (Vec3, Vec3) {
    let k = ((t - 0.8) / 2.6).clamp(0.0, 1.0);
    let k = k * k * (3.0 - 2.0 * k);
    let (a, b) = (overview(), frame(&[start]));
    let swing = Quat::from_rotation_y(0.28 * (1.0 - (t / 2.0).min(1.0)));
    (swing * a.0.lerp(b.0, k), a.1.lerp(b.1, k))
}

/// Encuadre que abarca a todos los puntos, visto desde fuera de la isla.
fn frame(points: &[Vec3]) -> (Vec3, Vec3) {
    let c = points.iter().sum::<Vec3>() / points.len().max(1) as f32;
    let spread = points.iter().map(|p| p.distance(c)).fold(0.0, f32::max);
    if spread > 15.0 {
        return overview();
    }
    // Con el grupo muy repartido la dirección se estabiliza hacia el frente.
    let out = (outward(c) + Vec3::Z * spread * 0.08).normalize_or(Vec3::Z);
    let dist = 10.5 + spread * 2.0;
    let look = c + Vec3::Y * 0.7;
    let mut tilt = (0.62 + spread * 0.02).min(1.0);
    loop {
        let eye = look + (out * tilt.cos() + Vec3::Y * tilt.sin()) * dist;
        // Si una ladera se interpone, la cámara se eleva.
        if tilt >= 1.3 || points.iter().all(|p| visible(eye, *p + Vec3::Y)) {
            return (eye, look);
        }
        tilt += 0.08;
    }
}

fn view(board: Res<Board>, pawns: Query<(&Pawn, &Transform)>, mut rig: ResMut<CameraRig>) {
    if board.phase == Phase::Intro {
        let (eye, look) = fly_over(board.t, point(Place::Isle(0)));
        rig.aim(eye, look, 0.7);
        return;
    }
    let bursting = board.phase == Phase::Outcome && board.banner.as_ref().is_some_and(|b| b.tile == Tile::Volcano);
    if bursting && board.t < 2.3 {
        rig.aim(terrain::CRATER + Vec3::new(13.0, 3.0, 27.0), terrain::CRATER + Vec3::Y * 2.0, 0.7);
        return;
    }
    let all = board.phase == Phase::Announce;
    let points: Vec<Vec3> = pawns
        .iter()
        .filter(|p| all || board.focus.contains(&p.0.i))
        .map(|(p, t)| {
            // De un salto se sigue la casilla, no la altura.
            let ground = point(p.at).y.min(t.translation.y + 1.0);
            t.translation.with_y(t.translation.y.min(ground.max(terrain::height(t.translation.xz())) + 1.5))
        })
        .collect();
    if points.is_empty() {
        return;
    }
    let (mut eye, mut look) = frame(&points);
    let summit = |i: &usize| board.world.runners[*i].place == Place::Isle(GOAL);
    if board.focus.len() == 1 && board.focus.iter().all(summit) && points[0].distance(point(Place::Isle(GOAL))) < 1.5 {
        // En la cima se encuadra al Guardián de cuerpo entero junto a quien lo reta.
        let (g, o) = scene::guardian();
        look = g + o * 1.0 + Vec3::Y * 2.0;
        eye = look + Quat::from_rotation_y(0.55) * o * 11.6 + Vec3::Y * 3.4;
    }
    if board.phase == Phase::Victory {
        // Vuelta de honor alrededor del ganador.
        let q = Quat::from_rotation_y((board.t * 0.35).sin() * 0.6);
        eye = look + q * (eye - look) * 0.85;
    }
    // Entre puntas opuestas de la isla se corta el plano en vez de barrerla.
    if look.distance(rig.look) > 12.0 && matches!(board.phase, Phase::Move | Phase::Outcome) {
        rig.cut_to(eye, look, 0.7);
    } else {
        rig.aim(eye, look, 0.7);
    }
}

fn pawns(time: Res<Time>, mut board: ResMut<Board>, rig: Res<CameraRig>, mut q: Query<(&mut Pawn, &mut Transform, &mut AvatarAnim)>) {
    let dt = time.delta_secs();
    let moves = std::mem::take(&mut board.bypass_change_detection().moves);
    for (mut p, mut t, mut anim) in &mut q {
        let p = &mut *p;
        let i = p.i;
        p.legs.extend(moves.iter().filter(|m| m.who == i && !m.path.is_empty()).cloned());
        let mut dir = Vec3::ZERO;
        if let Some(m) = p.legs.front() {
            let s = fx::sample(p.at, m, p.t);
            let done = p.t >= fx::duration(p.at, m);
            let end = m.path[m.path.len() - 1];
            p.t += dt;
            p.offset *= (-9.0 * dt).exp();
            t.translation = s.at + p.offset;
            t.scale = Vec3::splat(PAWN_SCALE * s.scale);
            anim.play(s.anim);
            if s.spin != 0.0 {
                t.rotation = Quat::from_rotation_y(s.spin);
            }
            dir = s.dir.with_y(0.0).normalize_or_zero();
            if done {
                (p.at, p.t) = (end, 0.0);
                p.legs.pop_front();
                t.scale = Vec3::splat(PAWN_SCALE);
            }
            if s.spin != 0.0 {
                continue;
            }
        } else {
            p.offset = p.offset.lerp(slot(p.i, &board.world.runners), 1.0 - (-7.0 * dt).exp());
            t.translation = point(p.at) + p.offset;
            // Parado, mira a la cámara.
            dir += ((rig.eye - t.translation) * Vec3::new(1.0, 0.0, 1.0)).normalize_or(Vec3::Z);
            let (dice, event) = board.rolling();
            let thrown = if event { board.event_die.is_some() } else { board.rolls[p.i].is_some() };
            anim.play(match board.phase {
                _ if dice.contains(&p.i) => if thrown { Anim::Cheer } else { Anim::LookUp },
                Phase::Victory => if board.focus == [p.i] { Anim::Party } else { Anim::Wave },
                Phase::Outcome if board.world.runners[p.i].blocked() && board.focus.contains(&p.i) => Anim::Sad,
                _ => Anim::Idle,
            });
        }
        if dir != Vec3::ZERO {
            t.rotation = t.rotation.slerp(Quat::from_rotation_y(dir.x.atan2(dir.z)), 1.0 - (-14.0 * dt).exp());
        }
    }
}

fn medal_die(m: Medal) -> (Color, Color) {
    match m {
        Medal::Gold => (hex(0xffc62e), Color::WHITE),
        Medal::Silver => (hex(0xb9c3d6), hex(0x2c3040)),
        _ => (hex(0xc9803f), Color::WHITE),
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
    let (group, event) = board.rolling();
    let slots = |i: usize| if event || board.medals[i] == Medal::None { 1 } else { 2 };
    let wanted: Vec<Die> = group.iter().flat_map(|&i| (0..slots(i)).map(move |slot| Die { i, slot, event })).collect();
    let dt = time.delta_secs();
    let now = time.elapsed_secs();
    let ease = 1.0 - (-16.0 * dt).exp();
    let mut have = Vec::new();
    for (e, d, mut t) in &mut dice {
        if !wanted.contains(d) {
            kit.commands.entity(e).despawn();
            continue;
        }
        have.push(*d);
        let Some((_, at)) = pawns.iter().find(|p| p.0.i == d.i) else { continue };
        let side = (d.slot as f32 - (slots(d.i) as f32 - 1.0) / 2.0) * 0.86;
        t.translation = at.translation + Vec3::Y * (2.55 + 0.06 * (now * 4.0 + d.i as f32).sin()) + camera.rotation * Vec3::X * side;
        t.scale = t.scale.lerp(Vec3::splat(if d.slot == 0 { 0.66 } else { 0.56 }), ease);
        let value = if event { board.event_die } else { board.rolls[d.i].map(|r| if d.slot == 0 { r.die } else { r.bonus }) };
        match value {
            Some(v) => t.rotation = t.rotation.slerp(camera.rotation * props::die_face(v), ease),
            None => {
                let axis = Vec3::new(1.0 + d.slot as f32, 0.7, 0.4 + d.i as f32 * 0.1).normalize();
                t.rotate(Quat::from_axis_angle(axis, 13.0 * dt));
            }
        }
    }
    for d in wanted.into_iter().filter(|d| !have.contains(d)) {
        let (body, pips) = match (&board.event, d) {
            (Some(e), Die { event: true, .. }) => (art::color(e.tile), Color::WHITE),
            (_, Die { slot: 1, .. }) => medal_die(board.medals[d.i]),
            _ => (Color::WHITE, hex(0x3a3550)),
        };
        let m = kit.mats.satin.clone();
        let e = kit.geo(props::die(body, pips), &m, Transform::from_scale(Vec3::splat(0.01)));
        kit.commands.entity(e).insert((d, SceneRoot, DespawnOnExit(Screen::Board)));
    }
}

fn step(
    mut kit: Kit,
    time: Res<Time>,
    mut b: ResMut<Board>,
    session: Res<Session>,
    mut seats: ResMut<Seats>,
    mut run: ResMut<Run>,
    mut mood: ResMut<Mood>,
    mut rig: ResMut<CameraRig>,
    mut photos: Photos,
    mut next: ResMut<NextState<Screen>>,
    mut presses: MessageReader<Press>,
    mut actions: MessageReader<Activate>,
    pawns: Query<(Entity, &Pawn)>,
    panels: Query<Entity, With<Panel>>,
    mut walls: Query<&mut scene::Rampart>,
) {
    let n = session.len();
    let b = &mut *b;
    let first = b.t == 0.0;
    b.t += time.delta_secs().max(1e-6);
    let pressed: Vec<usize> = presses.read().map(|p| p.0).filter(|i| *i < n).collect();
    let skip = actions.read().any(|a| matches!(a.0, UiAction::Default | UiAction::Continue)) || !pressed.is_empty();
    let entity = |i: usize| pawns.iter().find(|p| p.1.i == i).map(|p| p.0).unwrap_or(Entity::PLACEHOLDER);
    let arrived = b.moves.is_empty() && pawns.iter().all(|p| p.1.legs.is_empty());
    let name = |i: usize| session.name(i).to_string();

    match b.phase {
        Phase::Intro => {
            if first {
                let e = canvas(&mut kit.commands, 9, |p| {
                    p.spawn((centered(at(0.0, 40.0, 1280.0, 110.0)), Spring::from(0.5)))
                        .with_children(|p| stroked(p, "Isla Aventura", Stroke::title(92.0, hex(0xff8a1f))));
                    p.spawn((centered(at(0.0, 156.0, 1280.0, 50.0)), Spring::pop(0.3))).with_children(|p| {
                        stroked(p, "¡Sube a la cima y vence al Guardián!", Stroke { size: 34.0, fill: Color::WHITE, outline: hex(0x1d6fa8), width: 4.0, shadow: None })
                    });
                });
                kit.commands.entity(e).insert((Panel, DespawnOnExit(Screen::Board)));
            }
            if b.t > 3.5 || (skip && b.t > 0.5) {
                panels.iter().for_each(|e| kit.commands.entity(e).despawn());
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
                    window(p, 390.0, 90.0, 500.0, 440.0, |p| {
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
            if b.t > 1.8 || (skip && b.t > 0.4) {
                next.set(Screen::Minigame);
                b.t = f32::MIN; // evita repetir la transición
            }
        }
        Phase::Roll => {
            if first && b.world.classic {
                let i = b.group[0];
                let e = canvas(&mut kit.commands, 9, |p| {
                    p.spawn((centered(at(0.0, 8.0, 1280.0, 70.0)), Spring::from(0.4)))
                        .with_children(|p| stroked(p, &format!("Turno de {}", session.name(i)), Stroke::title(48.0, accent(i))));
                });
                kit.commands.entity(e).insert((Ttl(1.1), SceneRoot, DespawnOnExit(Screen::Board)));
            }
            for i in b.group.clone() {
                let auto = session.automatic(&seats, i);
                let stop = if auto { b.t > BOT_ROLL } else { b.t > ROLL_LIMIT || (b.t > 0.25 && pressed.contains(&i)) };
                if b.rolls[i].is_none() && stop {
                    // Quien no contesta deja su sitio a la CPU hasta que vuelva a pulsar.
                    if !auto && b.t > ROLL_LIMIT {
                        seats.0[i].keyboard = false;
                    }
                    b.rolls[i] = Some(Roll::random(b.medals[i]));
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
                        let t = tag(&mut kit.commands, WorldLabel::over(entity(i), 3.3), &r.label(), 44.0, accent(i), Color::WHITE);
                        kit.commands.entity(t).insert((Ttl(SHOW + 0.2), DespawnOnExit(Screen::Board)));
                        if r.doubles() {
                            let t = tag(&mut kit.commands, WorldLabel::over(entity(i), 3.9), "¡Dobles! Repites", 34.0, hex(0xffb400), Color::WHITE);
                            kit.commands.entity(t).insert((Ttl(SHOW + 0.6), DespawnOnExit(Screen::Board)));
                        }
                    }
                }
            }
            let doubles = b.group.iter().any(|i| b.rolls[*i].is_some_and(Roll::doubles));
            if b.t > SHOW + if doubles { 0.4 } else { 0.0 } {
                b.play_rolls();
            }
        }
        Phase::Move => {
            if b.t > 0.05 && arrived {
                b.enter(Phase::Event);
            }
        }
        Phase::Event => {
            if first {
                b.event_die = None;
                b.event = b.world.next(&mut random);
                let Some(e) = &b.event else {
                    if b.after_events() {
                        mood.want = Look::DAY;
                        shout(&mut kit.commands, "El volcán se calma", hex(0x2f9e3f), 1.2);
                    }
                    return;
                };
                b.focus = std::iter::once(e.who).chain(e.other).collect();
                b.banner = Some(Banner {
                    who: e.who,
                    tile: e.tile,
                    title: title(e.tile),
                    text: e.rolled.map_or_else(|| intro(e, &name), |v| format!("{}. ¡Llevas un {v}!", intro(e, &name))),
                    victim: None,
                });
                return;
            }
            let Some(e) = b.event.clone() else { return };
            let auto = session.automatic(&seats, e.who);
            if e.wants_die() && b.event_die.is_none() {
                let stop = if auto { b.t > BOT_EVENT } else { b.t > ROLL_LIMIT || (b.t > 0.3 && pressed.contains(&e.who)) };
                if stop {
                    b.event_die = Some(random(1, 6) as u8);
                    // Lo justo para leer el dado antes de que pase nada.
                    b.t = BOT_EVENT;
                }
                return;
            }
            let wait = if e.wants_die() { BOT_EVENT + 0.45 } else if e.rolled.is_some() { 0.8 } else { 0.35 };
            if b.t < wait {
                return;
            }
            let r = b.world.apply(&e, b.event_die.map_or(0, i32::from), &mut random);
            let spot = |i: usize| (entity(i), pawns.iter().find(|p| p.1.i == i).map_or(Place::Isle(0), |p| p.1.at));
            fx::play(&mut kit, &r, &spot, &mut walls);
            match r.tile {
                Tile::Volcano => {
                    mood.want = Look::ERUPTION;
                    rig.shake = 0.5;
                }
                Tile::Wall | Tile::Goal if r.success => rig.shake = 0.35,
                _ => {}
            }
            b.banner = Some(Banner { who: r.who, tile: r.tile, title: title(r.tile), text: outcome(&r, &name), victim: r.other.map(|j| (j, victim(&r, &name))) });
            // La cámara sigue a quien se mueve; en un tornado, a la víctima.
            b.focus = match r.moves.as_slice() {
                [] => vec![r.who],
                m => m.iter().map(|m| m.who).take(if r.tile == Tile::Ufo { 1 } else { 8 }).collect(),
            };
            b.moves = r.moves;
            b.enter(Phase::Outcome);
        }
        Phase::Outcome => {
            // Tiempo de lectura mínimo; si todo lo hace la CPU, más breve.
            let tile = b.banner.as_ref().map(|b| b.tile);
            let people = b.focus.iter().any(|i| !session.automatic(&seats, *i));
            let read = match tile {
                Some(Tile::Volcano) => 2.6,
                Some(Tile::Minus | Tile::Plus(_)) => 0.8,
                _ if people => 1.7,
                _ => 1.2,
            };
            if arrived && (b.t > read || (skip && b.t > 0.5)) {
                b.enter(Phase::Event);
            }
        }
        Phase::Victory => {
            if first {
                let i = b.focus[0];
                shout(&mut kit.commands, &format!("¡{} vence al Guardián!", session.name(i)), accent(i), 3.4);
                for e in podium::confetti(&mut kit, point(Place::Isle(GOAL)) + Vec3::Y * 2.0, 90, false) {
                    kit.commands.entity(e).insert(DespawnOnExit(Screen::Board));
                }
            }
            if b.t > 4.0 || (skip && b.t > 1.0) {
                next.set(Screen::Ceremony);
                b.t = f32::MIN;
            }
        }
    }
}

/// Cartel grande de la casilla especial en juego.
fn banner(mut commands: Commands, b: Res<Board>, session: Res<Session>, art: Res<art::TileArt>, mut photos: Photos, old: Query<Entity, With<BannerHud>>, mut last: Local<Option<Banner>>) {
    if *last == b.banner && old.is_empty() == b.banner.is_none() {
        return;
    }
    // Si solo cambia el texto, el cartel no vuelve a entrar rebotando.
    let same = matches!((&*last, &b.banner), (Some(x), Some(y)) if (x.who, x.tile) == (y.who, y.tile)) && !old.is_empty();
    *last = b.banner.clone();
    old.iter().for_each(|e| commands.entity(e).despawn());
    let Some(x) = &b.banner else { return };
    let c = art::color(x.tile);
    let face = photos.portrait(&session.players[x.who].spec);
    let e = canvas(&mut commands, 13, |p| {
        let mut frame = p.spawn((
            Node { border: UiRect::all(px(5.0)), border_radius: BorderRadius::all(px(30.0)), ..at(250.0, 18.0, 780.0, 150.0) },
            BackgroundColor(alpha(Color::WHITE, 0.96)),
            BorderColor::all(c),
            soft_shadow(0.45),
        ));
        if !same {
            frame.insert(Spring::from(0.5));
        }
        frame.with_children(|p| {
            p.spawn((Node { border_radius: BorderRadius::all(px(20.0)), overflow: Overflow::clip(), ..at(13.0, 13.0, 114.0, 114.0) }, ImageNode::new(art.image(x.tile))));
            p.spawn(Node { align_items: AlignItems::Center, column_gap: px(14.0), ..at(142.0, 6.0, 616.0, 66.0) }).with_children(|p| {
                stroked(p, &x.title, Stroke::title(if x.title.chars().count() > 16 { 38.0 } else { 46.0 }, c));
                p.spawn((
                    Node { align_items: AlignItems::Center, column_gap: px(6.0), padding: UiRect { left: px(4.0), right: px(14.0), top: px(3.0), bottom: px(3.0) }, border_radius: BorderRadius::MAX, ..default() },
                    BackgroundColor(PLAYER_COLORS[x.who]),
                ))
                .with_children(|p| {
                    portrait(p, 36.0, PLAYER_COLORS[x.who], face);
                    label(p, session.name(x.who), 22.0, Color::WHITE);
                });
            });
            p.spawn(Node { align_items: AlignItems::Center, ..at(144.0, 72.0, 616.0, 62.0) }).with_children(|p| {
                let size = if x.text.chars().count() > 52 { 22.0 } else { 27.0 };
                p.spawn((Text::new(x.text.clone()), font(size), TextColor(INK), Node { max_width: px(612.0), ..default() }));
            });
        });
    });
    commands.entity(e).insert((BannerHud, DespawnOnExit(Screen::Board)));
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
    let (group, event) = b.rolling();
    let thrown = |i: usize| if event { b.event_die.is_some() } else { b.rolls[i].is_some() };
    let waiting = group.iter().any(|i| !thrown(*i) && !session.automatic(&seats, *i));
    let spots: Vec<Place> = b.world.runners.iter().map(|r| r.place).collect();
    // Lo que se ve no cambia hasta que la ficha llega.
    let settled = !matches!(b.phase, Phase::Move | Phase::Outcome);
    let key = format!("{waiting}{:?}{:?}{:?}{:?}{:?}", b.order, b.medals, b.focus, b.world.eruption, (b.round, b.phase == Phase::Intro));
    let key = if settled || old.is_empty() { format!("{key}{spots:?}") } else { last.clone() };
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
        if b.world.eruption > 0 {
            let left = b.world.eruption;
            let text = if !b.world.classic { "¡Erupción!".into() } else if left == 1 { "Erupción: último turno".into() } else { format!("Erupción: {left} turnos") };
            p.spawn((
                Node { border_radius: BorderRadius::MAX, ..centered(at(1010.0, 16.0, 252.0, 48.0)) },
                BackgroundColor(art::color(Tile::Volcano)),
                soft_shadow(0.3),
            ))
            .with_children(|p| label(p, text, 21.0, Color::WHITE));
        }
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
                        let spot = b.place(i);
                        let color = if matches!(spot, Place::Under(_)) { hex(0xd8401a) } else { INK };
                        label(p, if w > 170.0 && spot != Place::Isle(0) { format!("{place}º · {}", spot.label()) } else { spot.label() }, 18.0, color);
                    });
                    if b.medals[i] != Medal::None {
                        let (body, _) = medal_die(b.medals[i]);
                        p.spawn((
                            Node { padding: UiRect::axes(px(9.0), px(2.0)), border_radius: BorderRadius::MAX, position_type: PositionType::Absolute, right: px(6.0), top: px(-16.0), ..default() },
                            BackgroundColor(body),
                        ))
                        .with_children(|p| label(p, b.medals[i].label(), 14.0, hex(0x3a2600)));
                    }
                });
            }
        });
    });
    commands.entity(e).insert((Hud, DespawnOnExit(Screen::Board)));
}

fn phones(b: Res<Board>, session: Res<Session>, seats: Res<Seats>, mut views: ResMut<PhoneViews>) {
    let (group, event) = b.rolling();
    for i in 0..session.len() {
        if !seats.0[i].online() {
            continue;
        }
        let spot = match b.place(i) {
            Place::Isle(0) => "Estás en la salida".to_string(),
            Place::Isle(GOAL) => "Estás ante el Guardián".into(),
            Place::Isle(n) => format!("Casilla {n} de {GOAL}"),
            Place::Under(k) => format!("Inframundo: {k} de {UNDER_LEN}"),
        };
        let say = |title: String, text: String| PhoneView::Wait { title, text, edit: false };
        let wait = |text: String| say(spot.clone(), text);
        let mine = group.contains(&i);
        views.0[i] = Some(match (b.phase, &b.banner) {
            (Phase::Event, Some(x)) if event && mine && b.event_die.is_none() => PhoneView::Roll { title: x.title.clone(), text: x.text.clone() },
            // La casilla, explicada a quien ha caído y al rival al que afecta.
            (Phase::Event | Phase::Outcome, Some(x)) => match &x.victim {
                _ if x.who == i => say(x.title.clone(), x.text.clone()),
                Some((v, text)) if *v == i => say(x.title.clone(), text.clone()),
                _ => wait(format!("{}: {}", session.name(x.who), x.title)),
            },
            (Phase::Roll, _) if mine && b.rolls[i].is_none() => PhoneView::Roll {
                title: "¡Tira el dado!".into(),
                text: match b.world.runners[i].blocked() {
                    true => format!("Necesitas un {} o más", b.world.runners[i].need(tile(b.place(i)))),
                    false if b.medals[i] == Medal::None => "Toca o agita el móvil".into(),
                    false => format!("Premio: {}", b.medals[i].label().to_lowercase()),
                },
            },
            (Phase::Roll | Phase::Show, _) => match &b.rolls[i] {
                Some(r) if r.doubles() => wait(format!("¡Dobles! {} y repites", r.label())),
                Some(r) => wait(format!("¡Has sacado {}!", r.total())),
                None => wait(format!("Turno de {}", session.name(b.group[0]))),
            },
            (Phase::Announce, _) => wait("¡Prepárate para el minijuego!".into()),
            (Phase::Victory, _) => wait(if b.focus == [i] { "¡Has vencido al Guardián!".into() } else { format!("¡{} ha vencido al Guardián!", session.name(b.focus[0])) }),
            _ => wait("Mira la pantalla".into()),
        });
    }
}

#[cfg(test)]
impl Board {
    /// Coloca a un jugador, para las pruebas y las capturas.
    pub fn put(&mut self, i: usize, place: Place) {
        let past = |n: usize| matches!(place, Place::Isle(k) if k > n) || matches!(place, Place::Under(_));
        let (wall, cliff) = (past(WALL), past(CLIFF) && matches!(place, Place::Isle(_)));
        self.world.runners[i] = Runner { place, wall, cliff, tries: 0 };
    }

    pub fn phase(&self) -> Phase {
        self.phase
    }

    /// Salta a la tirada con el resultado ya decidido.
    pub fn force(&mut self, i: usize, die: u8) {
        self.round = 3;
        self.group = vec![i];
        self.focus = vec![i];
        self.rolls[i] = Some(Roll { die, bonus: 0 });
        self.enter(Phase::Show);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn outcomes(places: &[usize]) -> Vec<Outcome> {
        places.iter().map(|p| Outcome { place: *p, detail: String::new() }).collect()
    }

    #[test]
    fn minigame_gives_medals_and_order() {
        let mut b = Board::new(4);
        b.minigame_done(&outcomes(&[2, 3, 1, 4]), Movement::Parallel);
        assert_eq!(b.order, [2, 0, 1, 3]);
        assert_eq!(b.medals, [Medal::Silver, Medal::Bronze, Medal::Gold, Medal::None]);
        assert_eq!((b.phase, b.group.len()), (Phase::Roll, 4));
    }

    #[test]
    fn classic_plays_one_at_a_time_then_next_round() {
        let mut b = Board::new(3);
        b.minigame_done(&outcomes(&[2, 3, 1]), Movement::Classic);
        assert_eq!(b.group, [2]);
        b.after_events();
        assert_eq!((b.phase, b.group.as_slice()), (Phase::Roll, &[0][..]));
        b.after_events();
        b.after_events();
        assert_eq!(b.phase, Phase::Announce);
    }

    #[test]
    fn doubles_roll_again_without_the_prize() {
        for movement in [Movement::Classic, Movement::Parallel] {
            let mut b = Board::new(3);
            b.minigame_done(&outcomes(&[1, 2, 3]), movement);
            for i in b.group.clone() {
                b.rolls[i] = Some(Roll { die: 1, bonus: if i == 0 { 1 } else { 2 } });
            }
            b.play_rolls();
            assert_eq!(b.place(0), Place::Isle(2));
            b.after_events();
            // Solo repite quien ha sacado dobles, y ya sin dado de premio.
            assert_eq!((b.phase, b.group.as_slice()), (Phase::Roll, &[0][..]));
            assert_eq!(b.medals[0], Medal::None);
            b.rolls[0] = Some(Roll { die: 6, bonus: 0 });
            b.play_rolls();
            b.after_events();
            assert_ne!(b.group.as_slice(), if movement == Movement::Classic { &[0][..] } else { &[0, 1, 2] });
        }
    }

    #[test]
    fn beating_the_guardian_ends_the_game() {
        let mut b = Board::new(3);
        b.minigame_done(&outcomes(&[2, 3, 1]), Movement::Parallel);
        b.put(0, Place::Isle(GOAL));
        b.world.play(0, 6);
        let e = b.world.next(&mut random).unwrap();
        assert!(b.world.apply(&e, 0, &mut random).success);
        b.after_events();
        assert_eq!((b.phase, b.focus.as_slice()), (Phase::Victory, &[0][..]));
        assert_eq!(b.standings()[0], 0);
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
        let mut all = vec![Runner::default(); 8];
        for i in 0..8 {
            assert!(slot(i, &all).length() < scene::HALF, "se sale de la casilla");
            for j in 0..i {
                assert!(slot(i, &all).distance(slot(j, &all)) > 0.5);
            }
        }
        all[0].place = Place::Under(1);
        assert_eq!(slot(0, &all), Vec3::ZERO);
    }

    /// Desde cualquier casilla la cámara encuentra un ángulo sin tapar.
    #[test]
    fn camera_sees_every_tile() {
        for p in (0..=GOAL).map(Place::Isle).chain((1..=UNDER_LEN).map(Place::Under)) {
            let at = point(p);
            let (eye, _) = frame(&[at]);
            assert!(visible(eye, at + Vec3::Y), "{p:?}");
            assert!(eye.y > terrain::height(eye.xz()) + 1.0, "{p:?}: cámara enterrada");
        }
    }
}
