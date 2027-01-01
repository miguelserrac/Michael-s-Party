//! Isla Aventura: el modo de tablero.
//!
//! `Board` guarda la partida entera y sobrevive a los minijuegos. Las reglas están en
//! `rules` (sin nada de 3D); aquí se marca el ritmo. Cada ronda es: anuncio → minijuego →
//! desempate, si hace falta → tirada → carrera → casillas especiales, una a una. En "Paralelo rápido" el grupo que
//! tira son todos a la vez; en "Clásico por turnos" es uno detrás de otro.

pub mod art;
mod ceremony;
mod chase;
mod emotes;
mod flora;
mod fx;
mod hud;
mod minimap;
mod models;
pub mod playoff;
pub mod rules;
pub mod scene;
pub mod skip;
mod stunts;
pub mod terrain;

use std::collections::VecDeque;

use bevy::prelude::*;

use crate::ask::{Ask, Question};
use crate::audio::{Sfx, sfx};
use crate::avatar::{Anim, AvatarAnim};
use crate::booth::Photos;
use crate::catalog::Filter;
use crate::geo::*;
use crate::input::Press;
use crate::kit::Kit;
use crate::minigames::{MinigameId, Outcome, Run, Ttl, accent, shout};
use crate::music::Cue;
use crate::network::{BonusDie, Buzz, Cell, Haptic, PhoneView, PhoneViews, host};
use crate::podium;
use crate::props;
use crate::sky::{self, Look, Mood};
use crate::state::*;
use crate::ui::nav::Spring;
use crate::ui::scenery::{CameraRig, MainCamera, SceneRoot};
use crate::ui::widgets::*;
use crate::ui::world::{WorldLabel, tag};
use crate::ui::{Activate, UiAction, canvas, swap};
use playoff::Playoff;
use rules::*;
use terrain::{isle, outward, point, visible};

/// Segundos para tirar antes de que el dado se pare solo.
const ROLL_LIMIT: f32 = 8.0;
/// Al empezar un turno, la cámara busca a quien le toca antes de que ruede nada.
const FOCUS: f32 = 0.75;
/// Lo que se lo piensa la CPU antes de tirar, entre estos dos valores.
const BOT_ROLL: (f32, f32) = (1.1, 1.4);
/// Y en resolver una casilla con dado: muralla, precipicio, tornado, dinosaurio…
const BOT_EVENT: f32 = 1.0;
/// El dado gira y bota desde que se lanza hasta que enseña su número.
const SPIN: f32 = 0.95;
/// Lo que se ve quieto un dado ya tirado.
const SHOW: f32 = 0.9;
/// Cartel de una casilla antes de que pase nada, y lo mínimo que se lee lo que ha pasado.
const INTRO: f32 = 0.9;
const READ: f32 = 1.7;
/// Pausa entre los rebotes que encadena el volcán.
const CHAIN: f32 = 0.8;
/// El volcán se apaga.
const CALM: f32 = 1.9;
pub const PAWN_SCALE: f32 = 0.82;
/// Desde aquí, la cima está a tiro y cambia la música.
const SUMMIT: usize = 68;
/// La presentación dura lo que la entrada de su canción.
const OPENING: f32 = 10.0;

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum Phase {
    #[default]
    Intro,
    Announce,
    /// Quienes han empatado en el minijuego se juegan los dados de premio a una tirada.
    Playoff,
    Roll,
    /// Los dados ya están quietos: se ve cuánto ha sacado cada uno.
    Show,
    Move,
    /// Alguien ha caído en una casilla especial: cartel y, si hace falta, dado.
    Event,
    /// Se ve lo que ha provocado la casilla.
    Outcome,
    /// Se ha gastado la última tirada del volcán: se apaga y las casillas vuelven a ser
    /// las de siempre.
    Calm,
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
    /// Los que se lleva por delante la bola del dragón.
    swept: Vec<(usize, String)>,
    /// Ha salido bien para quien ha caído.
    happy: bool,
    /// Dados con los que se decide, en los obstáculos: el normal y, si lo hay, el de premio.
    dice: Option<Medal>,
}

#[derive(Resource, Default)]
pub struct Board {
    pub round: u32,
    pub world: Island,
    /// Uno detrás de otro en vez de todos a la vez.
    pub classic: bool,
    /// Vista aérea de toda la isla.
    pub aerial: bool,
    /// Piden saltarse la acrobacia en marcha.
    hurry: bool,
    /// Orden de juego, que decide el minijuego.
    pub order: Vec<usize>,
    medals: Vec<Medal>,
    /// Dados de premio que se pierden en esta tirada, por estar ante un obstáculo.
    lost: Vec<Medal>,
    /// Desempate del último minijuego, que reparte los dados de premio.
    playoff: Playoff,
    phase: Phase,
    t: f32,
    /// Quiénes tiran ahora.
    group: Vec<usize>,
    /// Quiénes han sacado dobles y repiten.
    encore: Vec<usize>,
    turn: usize,
    rolls: Vec<Option<Roll>>,
    /// En qué segundo de la fase lanza cada uno, si ya se sabe.
    due: Vec<Option<f32>>,
    /// Lo que le queda en el aire a cada dado lanzado.
    air: Vec<f32>,
    event: Option<Landing>,
    event_die: Option<u8>,
    event_due: Option<f32>,
    event_air: f32,
    /// Por dónde se cruza el río: `BARRELS` o `CRATES`.
    crossing: Option<i32>,
    /// La casilla en juego es un rebote más de la cadena del volcán.
    chained: bool,
    /// Segundos que llevan quietas las fichas.
    still: f32,
    banner: Option<Banner>,
    /// Desplazamientos por animar; los recogen las fichas.
    moves: Vec<Move>,
    /// A quién enfoca la cámara.
    focus: Vec<usize>,
    /// Los últimos minijuegos de esta partida, para no repetirlos.
    recent: VecDeque<MinigameId>,
    /// Lo mismo con los de las casillas de reto.
    retos: VecDeque<MinigameId>,
    /// Minijuego con el que se decide la casilla en juego.
    reto: Option<MinigameId>,
    /// Cómo ha acabado: `WON`, `LOST` o `DRAW`.
    result: Option<i32>,
}

/// Rondas que tarda en poder volver a salir un minijuego.
const MEMORY: usize = 13;
/// Retos distintos que pasan antes de repetir uno.
const RETOS: usize = 3;
/// Lo que se lee el cartel de un reto antes de ir a jugarlo.
const DARE: f32 = 3.2;

impl Board {
    /// Música que pide la isla: el volcán manda sobre todo, menos sobre quien ya ha ganado.
    /// Se está presentando la partida: es lo único que suena desde el principio.
    pub fn opening(&self) -> bool {
        self.phase == Phase::Intro
    }

    pub fn cue(&self) -> Cue {
        let near = |r: &Runner| matches!(r.place, Place::Isle(k) if k >= SUMMIT);
        if self.phase == Phase::Victory || self.world.winner.is_some() {
            Cue::IslandWinner
        } else if self.world.lit {
            Cue::Volcano
        } else if self.world.runners.iter().any(near) {
            Cue::Summit
        } else {
            Cue::Island
        }
    }

    pub fn new(n: usize) -> Self {
        Self {
            world: Island::new(n),
            order: (0..n).collect(),
            medals: vec![Medal::None; n],
            lost: vec![Medal::None; n],
            rolls: vec![None; n],
            due: vec![None; n],
            air: vec![0.0; n],
            ..default()
        }
    }

    /// Vuelta del minijuego de una casilla de reto. No reparte dados ni cambia el orden: solo
    /// decide lo que pasa en la casilla.
    pub fn challenge_done(&mut self, outcomes: &[Outcome]) {
        let Some(e) = &self.event else {
            self.enter(Phase::Event);
            return;
        };
        let first = |i: usize| outcomes.get(i).is_some_and(|o| o.place == 1);
        self.result = Some(match e.other {
            Some(j) if first(e.who) && first(j) => DRAW,
            _ if first(e.who) => WON,
            Some(j) if !first(j) => DRAW,
            _ => LOST,
        });
        self.enter(Phase::Event);
    }

    fn enter(&mut self, p: Phase) {
        self.phase = p;
        self.t = 0.0;
    }

    /// Reparte premios y orden según el minijuego y pasa a tirar los dados. Si hay empates con
    /// algún dado de premio en juego, antes se deshacen.
    pub fn minigame_done(&mut self, outcomes: &[Outcome], movement: Movement) {
        self.playoff = Playoff::new(&outcomes.iter().map(|o| o.place).collect::<Vec<_>>());
        self.classic = movement == Movement::Classic;
        self.turn = 0;
        self.banner = None;
        self.share_prizes();
        if self.playoff.needed() {
            self.enter(Phase::Playoff);
        } else {
            self.start_turn();
        }
    }

    /// Dados de premio ya decididos y orden de turno, según cómo vaya el desempate.
    fn share_prizes(&mut self) {
        self.order = self.playoff.contest.order(&self.order);
        self.medals = self.prizes().into_iter().map(Option::unwrap_or_default).collect();
    }

    /// Premio de cada uno en el último minijuego de ronda; `None` si aún se lo está jugando.
    pub fn prizes(&self) -> Vec<Option<Medal>> {
        self.playoff.contest.prizes()
    }

    fn start_turn(&mut self) {
        let group = if self.classic { vec![self.order[self.turn]] } else { self.order.clone() };
        self.start_roll(group);
    }

    fn start_roll(&mut self, group: Vec<usize>) {
        for &i in &group {
            (self.rolls[i], self.due[i], self.air[i]) = (None, None, 0.0);
            // Ante un obstáculo del mapa se tira un solo dado: el de premio se pierde.
            self.lost[i] = if self.world.one_die(i) { std::mem::take(&mut self.medals[i]) } else { Medal::None };
        }
        // Si tira uno solo, el cartel de su obstáculo explica qué necesita y con qué dados.
        self.banner = match group[..] {
            [i] => self.trial(i),
            _ => None,
        };
        self.focus = group.clone();
        self.group = group;
        self.enter(Phase::Roll);
    }

    /// Cartel de quien empieza la tirada plantado ante un obstáculo.
    fn trial(&self, i: usize) -> Option<Banner> {
        let t = tile(self.place(i));
        // Se pierde o se usa, pero es el dado que traía.
        let medal = if self.lost[i] == Medal::None { self.medals[i] } else { self.lost[i] };
        self.world.blocked(i).then(|| Banner { who: i, tile: t, title: title(t), text: trial(t, self.world.need(i, t), medal), victim: None, swept: vec![], happy: false, dice: Some(medal) })
    }

    /// Uno al azar entre los que hace más que no salen, siempre de todos contra todos. Los de
    /// uno contra uno y uno contra todos salen solo en sus casillas, y los de equipos, nunca.
    fn next_minigame(&mut self) -> MinigameId {
        draw(&mut self.recent, Filter::Everyone, MEMORY)
    }

    pub fn standings(&self) -> Vec<usize> {
        self.world.standings(&self.order)
    }

    /// Usa las tiradas del grupo: gasta los premios, apunta los dobles y mueve.
    fn play_rolls(&mut self) {
        for i in self.group.clone() {
            let Some(r) = self.rolls[i].take() else { continue };
            (self.medals[i], self.lost[i]) = (Medal::None, Medal::None);
            if r.doubles() {
                self.encore.push(i);
            }
            let m = self.world.play(i, r.total());
            self.moves.extend(m);
        }
        self.enter(Phase::Move);
    }

    /// Qué hacer cuando ya no quedan casillas que resolver.
    fn after_events(&mut self) {
        self.banner = None;
        self.event = None;
        if let Some(w) = self.world.winner {
            self.focus = vec![w];
            self.enter(Phase::Victory);
            return;
        }
        if !self.encore.is_empty() {
            let group = std::mem::take(&mut self.encore);
            self.start_roll(group);
            return;
        }
        if self.classic && self.turn + 1 < self.order.len() {
            self.turn += 1;
            self.start_turn();
        } else {
            self.enter(Phase::Announce);
        }
    }

    /// ¿Ha lanzado ya su dado, aunque siga en el aire?
    fn thrown(&self, i: usize) -> bool {
        if self.rolling().1 { self.event_die.is_some() } else { self.rolls[i].is_some() }
    }

    /// Lo que le queda en el aire a su dado: 0 si ya se ve el número.
    fn airborne(&self, i: usize) -> f32 {
        if self.rolling().1 { self.event_air } else { self.air[i] }
    }

    /// A quién le toca, para el minimapa.
    fn playing(&self) -> &[usize] {
        match self.phase {
            Phase::Roll | Phase::Show => &self.group,
            Phase::Move | Phase::Event | Phase::Outcome | Phase::Victory => &self.focus,
            _ => &[],
        }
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

    /// Alguien está a punto de tirar ante la Boca del Dragón.
    pub fn facing_dragon(&self) -> bool {
        self.phase == Phase::Event && self.event.as_ref().is_some_and(|e| e.tile == Tile::Dragon)
    }

    /// ¿Es para celebrarlo lo que ha salido en su dado?
    fn lucky(&self, i: usize) -> bool {
        match &self.event {
            Some(e) if self.rolling().1 => self.event_die.is_some_and(|d| match e.tile {
                Tile::Dino => i32::from(d) <= PTERO,
                Tile::Tornado => true,
                _ => i32::from(d) >= e.need,
            }),
            _ => self.rolls[i].is_some_and(|r| r.total() >= 4 || r.doubles()),
        }
    }

    /// La casilla que se está viendo en el cartel, si ya se sabe cómo ha acabado.
    fn shown(&self, t: Tile) -> bool {
        self.phase == Phase::Outcome && self.banner.as_ref().is_some_and(|b| b.tile == t)
    }

    fn place(&self, i: usize) -> Place {
        self.world.runners[i].place
    }
}

/// Saca un minijuego de esa categoría que no esté entre los recientes y lo apunta. Si han
/// salido todos, vale cualquiera menos el último.
fn draw(recent: &mut VecDeque<MinigameId>, family: Filter, memory: usize) -> MinigameId {
    let fresh: Vec<_> = family.games().filter(|m| !recent.contains(m)).collect();
    let options = if fresh.is_empty() { family.games().filter(|m| recent.back() != Some(m)).collect() } else { fresh };
    let id = options[rand::random_range(0..options.len())];
    recent.push_back(id);
    if recent.len() > memory {
        recent.pop_front();
    }
    id
}

/// Ficha: recorre en orden los desplazamientos pendientes.
#[derive(Component)]
pub struct Pawn {
    i: usize,
    at: Place,
    /// Casilla que pisa ahora mismo, en mitad de un camino.
    now: Place,
    legs: VecDeque<Move>,
    t: f32,
    offset: Vec3,
    /// Hacia dónde mira, sin contar las piruetas.
    yaw: Quat,
}

/// Dado sobre la cabeza; `slot` 0 es el normal, 1, el de premio, y `LOST_DIE`, el de premio que
/// aquí no vale y se cae.
#[derive(Component, Clone, Copy, PartialEq)]
struct Die {
    i: usize,
    slot: usize,
    event: bool,
}

const LOST_DIE: usize = 2;
/// Lo que aguanta a la vista antes de caerse, y cuándo ya no está.
const DROP: (f32, f32) = (0.7, 1.35);

#[derive(Component)]
struct BannerHud;
/// Lista de quienes tiran a la vez ante un obstáculo.
#[derive(Component)]
struct TrialsHud;
#[derive(Component)]
struct Panel;

pub struct BoardPlugin;

impl Plugin for BoardPlugin {
    fn build(&self, app: &mut App) {
        crate::rehearsal::learn(app, Game::Mode(crate::catalog::Mode::Island), enter);
        app.init_resource::<Board>()
            .add_systems(OnEnter(Screen::Board), enter)
            .add_systems(
                Update,
                ((step.run_if(crate::transition::settled), pawns, fx::riding, stunts::perform, stunts::burrows, stunts::idols, chase::boulders, dice, playoff::stage, view, names).chain(), (hud::hud, banner, trials, playoff::sign, phones, minimap::feed).chain()).chain().run_if(in_state(Screen::Board)),
            );
        app.add_systems(Update, emotes::show.run_if(in_state(Screen::Board).or(in_state(Screen::Minigame))));
        scene::plugin(app);
        ceremony::plugin(app);
        skip::plugin(app);
        emotes::install(app);
    }
}

fn enter(mut kit: Kit, mut board: ResMut<Board>, session: Res<Session>, lobby: Res<Lobby>, mut rig: ResMut<CameraRig>, mut mood: ResMut<Mood>, old: Query<Entity, With<SceneRoot>>) {
    old.iter().for_each(|e| kit.commands.entity(e).despawn());
    let root = kit.root(Transform::IDENTITY);
    kit.commands.entity(root).insert((SceneRoot, DespawnOnExit(Screen::Board)));
    board.classic = lobby.movement() == Movement::Classic;
    board.aerial = false;
    board.moves.clear();
    let mut kids = Vec::new();
    scene::spawn_island(&mut kit, &mut kids, Some(&board.world));
    kids.extend(sky::spawn(&mut kit, hex(0xb4e6ff), hex(0x2584ee)));
    mood.cut(if board.world.lit { Look::ERUPTION } else { Look::ISLE });
    for (i, p) in session.players.iter().enumerate() {
        let at = board.place(i);
        let offset = slot(i, &board.world.runners);
        let e = kit.avatar_playing(&p.spec, Transform::from_translation(point(at) + offset).with_scale(Vec3::splat(PAWN_SCALE)), Anim::Idle, i as f32);
        kit.commands.entity(e).insert(Pawn { i, at, now: at, legs: VecDeque::new(), t: 0.0, offset, yaw: Quat::IDENTITY });
        // Cara de susto, para cuando venga la bola o reviente el volcán.
        let scared = crate::avatar::scared(&mut kit, &p.spec);
        kit.commands.entity(e).entry::<crate::avatar::AvatarParts>().and_modify(move |mut p| p.face.scared = Some(scared));
        kids.push(e);
        let t = tag(&mut kit.commands, WorldLabel::over(e, 1.95), &p.spec.name, 20.0, accent(i), Color::WHITE);
        kit.commands.entity(t).insert((NameTag(i), DespawnOnExit(Screen::Board)));
    }
    kit.adopt(root, &kids);
    rig.speed = 3.2;
    let (eye, look) = if board.phase == Phase::Intro {
        premiere(0.0)
    } else {
        frame(&board.focus.iter().map(|i| point(board.place(*i))).collect::<Vec<_>>())
    };
    rig.cut_to(eye, look, 0.7);
}

#[derive(Component)]
struct NameTag(usize);

/// Los nombres se apilan cuando varios comparten casilla y no estorban en la presentación.
fn names(board: Res<Board>, boulder: Query<&chase::Boulder>, mut q: Query<(&NameTag, &mut WorldLabel, &mut Node)>) {
    let r = &board.world.runners;
    for (n, mut label, mut node) in &mut q {
        // Huyendo de la bola cada uno va por su lado, aunque ya cuenten en la misma casilla.
        let below = if boulder.is_empty() { (0..n.0).filter(|j| r[*j].place == r[n.0].place).count() } else { 0 };
        let up = 1.95 + 0.34 * below as f32;
        // En el plano final de la estampida, por encima o a los pies, sin tapar caras.
        let same: Vec<usize> = (0..r.len()).filter(|j| r[*j].place == r[n.0].place).collect();
        let posed = boulder.iter().any(chase::Boulder::over) && r[n.0].place == Place::Isle(rules::REFUGE);
        if posed {
            label.at.y = chase::caption(same.iter().position(|j| *j == n.0).unwrap_or(0), same.len());
        } else {
            label.at.y += (up - label.at.y) * 0.2;
        }
        let d = if matches!(board.phase, Phase::Intro | Phase::Playoff) { Display::None } else { Display::Flex };
        if node.display != d {
            node.display = d;
        }
    }
}

/// Sitio de cada ficha dentro de su casilla para no solaparse.
fn slot(i: usize, runners: &[Runner]) -> Vec3 {
    let same: Vec<usize> = (0..runners.len()).filter(|j| runners[*j].place == runners[i].place).collect();
    ring(same.iter().position(|j| *j == i).unwrap_or(0), same.len())
}

/// Sitio `k` de los `n` que comparten una casilla.
fn ring(k: usize, n: usize) -> Vec3 {
    if n < 2 {
        return Vec3::ZERO;
    }
    let a = k as f32 / n as f32 * std::f32::consts::TAU + 0.5;
    let r = 0.36 + 0.076 * n as f32;
    Vec3::new(a.cos() * r, 0.0, a.sin() * r)
}

/// Vista general de la isla, volcán incluido.
fn overview() -> (Vec3, Vec3) {
    (Vec3::new(4.0, 54.0, 62.0), Vec3::new(5.0, 3.0, 2.0))
}

/// La isla entera desde el aire, a la izquierda de la clasificación.
fn aerial() -> (Vec3, Vec3) {
    (Vec3::new(16.0, 80.0, 73.0), Vec3::new(16.0, 0.0, 6.0))
}

/// Plano de un punto del camino desde el mar, a tanta distancia y altura. `along` adelanta la
/// cámara por el camino o, si es negativo, la deja atrás.
fn from_sea(at: f32, away: f32, along: f32, up: f32) -> Vec3 {
    let p = isle(at);
    p + (outward(p) + terrain::heading(at) * along).normalize_or(Vec3::Z) * away + Vec3::Y * up
}

/// Planos de la presentación, con el segundo en el que empieza cada uno y su rótulo.
const SHOTS: [(f32, &str); 5] = [(0.0, ""), (2.3, "El volcán"), (4.2, "El templo del Guardián"), (6.2, "La Boca del Dragón"), (8.1, "La salida")];

/// Plano de la presentación que se ve a los `t` segundos, y por dónde va, de 0 a 1.
fn reel(t: f32) -> (usize, f32) {
    let i = SHOTS.iter().rposition(|s| s.0 <= t).unwrap_or(0);
    let end = SHOTS.get(i + 1).map_or(OPENING, |s| s.0);
    (i, ((t - SHOTS[i].0) / (end - SHOTS[i].0)).clamp(0.0, 1.0))
}

/// Presentación a base de planos de película, con corte entre uno y otro: la isla entera, el
/// volcán, la meta, el dragón y la salida, con los jugadores. Dentro de cada uno la cámara
/// apenas se desliza, y el último se posa ante los jugadores.
fn premiere(t: f32) -> (Vec3, Vec3) {
    let (shot, k) = reel(t);
    // Gira `yaw` alrededor de lo que se mira, a tanta distancia y altura.
    let orbit = |look: Vec3, face: Vec3, yaw: f32, away: f32, up: f32| (look + Quat::from_rotation_y(yaw) * face * away + Vec3::Y * up, look);
    let mid = |a: f32, b: f32| a + (b - a) * k;
    match shot {
        0 => (Vec3::new(17.0, 40.0, 84.0).lerp(Vec3::new(9.0, 37.0, 78.0), k), Vec3::new(8.0, 4.5, 2.0)),
        1 => (terrain::CRATER + Vec3::new(-17.0, 8.5, 38.0).lerp(Vec3::new(-11.0, 7.5, 35.0), k), terrain::CRATER + Vec3::new(-1.0, -2.0, 0.0)),
        2 => {
            let (g, o) = scene::guardian();
            orbit(g - o * 0.8 + Vec3::Y * 2.0, o, mid(0.62, 0.34), mid(19.0, 17.2), mid(6.6, 5.6))
        }
        3 => {
            let (den, aim) = terrain::dragon_den();
            orbit(den.lerp(isle(DRAGON as f32), 0.45) + Vec3::Y * 2.1, (aim + outward(den) * 0.45).normalize(), mid(-0.2, 0.06), mid(18.0, 16.4), mid(6.0, 5.2))
        }
        _ => {
            // De frente a los jugadores, por el único lado sin palmeras delante, con la playa
            // detrás. Frena poco a poco hasta quedarse quieta.
            let look = isle(0.0) + Vec3::Y * 0.9;
            let rest = (1.0 - k) * (1.0 - k);
            let (yaw, tilt) = (std::f32::consts::PI + 0.26 * rest, 0.34 + 0.12 * rest);
            (look + Vec3::new(yaw.sin() * tilt.cos(), tilt.sin(), yaw.cos() * tilt.cos()) * (8.6 + 2.6 * rest), look)
        }
    }
}

/// Dónde se ve un punto con la cámara ahí, de −1 a 1 en cada eje.
#[cfg(test)]
fn onscreen(eye: Vec3, look: Vec3, p: Vec3) -> Vec2 {
    let view = Transform::from_translation(eye).looking_at(look, Vec3::Y).to_matrix().inverse();
    (Mat4::perspective_rh(0.7, 16.0 / 9.0, 0.1, 480.0) * view).project_point3(p).truncate()
}

/// Encuadre que abarca a todos los puntos. La cámara se pone del lado del mar que les toca,
/// con la montaña de fondo; si aun así algo se interpone, se ladea o se eleva lo justo.
fn frame(points: &[Vec3]) -> (Vec3, Vec3) {
    let n = points.len().max(1) as f32;
    let c = points.iter().sum::<Vec3>() / n;
    let spread = points.iter().map(|p| p.distance(c)).fold(0.0, f32::max);
    // Repartidos por medio camino, o a un lado y a otro de la montaña: la isla entera.
    let out = points.iter().map(|p| outward(*p)).sum::<Vec3>() / n;
    if spread > 15.0 || out.length() < 0.6 {
        return overview();
    }
    let out = out.normalize_or(Vec3::Z);
    let dist = 10.5 + spread * 2.0;
    let look = c + Vec3::Y * 0.7;
    let base = (0.6 + spread * 0.02).min(1.0);
    let mut best = (f32::MAX, look + Vec3::Y * dist + out * 0.5);
    for k in 0..10 {
        let tilt = base + k as f32 * 0.08;
        for yaw in [0.0, 0.3, -0.3, 0.6, -0.6] {
            let cost = k as f32 * 0.08 + 0.4 * f32::abs(yaw);
            let eye = look + (Quat::from_rotation_y(yaw) * out * tilt.cos() + Vec3::Y * tilt.sin()) * dist;
            if cost < best.0 && eye.y > terrain::height(eye.xz()) + 1.4 && points.iter().all(|p| visible(eye, *p + Vec3::Y)) {
                best = (cost, eye);
            }
        }
    }
    (best.1, look)
}

/// Plano propio de cada obstáculo: se ve a quien lo reta y todo lo que tiene delante.
fn portrait_of(t: Tile) -> Option<(Vec3, Vec3)> {
    let lerp = |a: f32, up: f32| isle(a) + Vec3::Y * up;
    Some(match t {
        Tile::Wall => (from_sea(WALL as f32, 11.0, -1.1, 5.2), lerp(WALL as f32 + 0.35, 1.4)),
        // Río abajo, con la cascada de fondo.
        Tile::River => (from_sea(RIVER as f32 + 0.5, 13.0, -0.25, 7.5), lerp(RIVER as f32 + 0.4, -0.2)),
        Tile::Cliff => (from_sea(CLIFF as f32 + 0.4, 13.5, -0.18, 5.4), lerp(CLIFF as f32 + 0.4, -0.2)),
        // De frente a las fauces, con quien las desafía a sus pies.
        Tile::Dragon => {
            let (den, aim) = terrain::dragon_den();
            let look = den.lerp(isle(DRAGON as f32), 0.55) + Vec3::Y * 1.9;
            (look + (aim + outward(den) * 0.45).normalize() * 14.0 + Vec3::Y * 4.2, look)
        }
        _ => return None,
    })
}

fn view(board: Res<Board>, pawns: Query<(&Pawn, &Transform)>, boulder: Query<&chase::Boulder>, mut acts: Query<&mut stunts::Act>, question: Res<Question>, mut rig: ResMut<CameraRig>) {
    if board.phase == Phase::Intro {
        let (eye, look) = premiere(board.t);
        rig.cut_to(eye, look, 0.7);
        return;
    }
    if board.phase == Phase::Playoff && !board.aerial {
        let (eye, look) = playoff::shot(&board.playoff, board.t);
        rig.cut_to(eye, look, 0.7);
        return;
    }
    if board.aerial {
        let (eye, look) = aerial();
        go(&mut rig, eye, look);
        return;
    }
    let bursting = board.phase == Phase::Outcome && board.banner.as_ref().is_some_and(|b| b.tile == Tile::Volcano);
    if bursting && board.t < 2.0 || board.phase == Phase::Calm {
        // Desde el sur, con la gruta y la lengua de lava a los pies del volcán.
        go(&mut rig, terrain::CRATER + Vec3::new(-7.0, 7.0, 34.0), terrain::CRATER + Vec3::new(-2.0, 0.0, 0.0));
        return;
    }
    if let Some(b) = boulder.iter().next() {
        // La estampida tiene sus propios planos.
        let (eye, look) = chase::shot(b.0);
        rig.cut_to(eye, look, 0.7);
        return;
    }
    if let Some(mut a) = acts.iter_mut().find(|a| a.live()) {
        // Cada acrobacia lleva su propia cámara, de principio a fin.
        let (eye, look) = a.camera(&rig);
        rig.cut_to(eye, look, 0.7);
        return;
    }
    if question.open() {
        // Las dos pasarelas y las dos orillas, por encima del panel.
        let c = isle(RIVER as f32 + 0.45);
        go(&mut rig, c + outward(c) * 14.0 + Vec3::Y * 11.0, c - Vec3::Y * 1.3);
        return;
    }
    let all = board.phase == Phase::Announce;
    if all && board.world.runners.iter().all(|r| r.place == Place::Isle(0)) {
        // Recién llegados: sigue el último plano de la presentación.
        let (eye, look) = premiere(OPENING);
        go(&mut rig, eye, look);
        return;
    }
    let points: Vec<Vec3> = pawns
        .iter()
        .filter(|p| all || board.focus.contains(&p.0.i))
        .map(|(p, t)| {
            // De un salto se sigue la casilla, no la altura.
            let ground = point(p.at).y.min(t.translation.y + 1.0);
            let floor = terrain::height(t.translation.xz());
            t.translation.with_y(t.translation.y.min(ground.max(floor) + 1.5).max(floor))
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
        look = g + o * 0.9 + Vec3::Y * 1.9;
        eye = look + Quat::from_rotation_y(0.4) * o * 13.6 + Vec3::Y * 3.2;
    }
    // Ante un obstáculo, su propio plano, mientras quien lo reta siga delante.
    let trial = match (&board.event, &board.banner) {
        (Some(e), _) if board.phase == Phase::Event => Some(e.tile),
        (_, Some(b)) if matches!(board.phase, Phase::Roll | Phase::Show | Phase::Outcome) => Some(b.tile),
        _ => None,
    };
    if let Some((e, l)) = trial.filter(|t| board.focus.len() == 1 || *t == Tile::Dragon).and_then(portrait_of) && points.iter().any(|p| p.distance(l) < 5.5) {
        (eye, look) = (e, l);
    }
    if board.focus.len() == 1 && board.banner.is_none() && matches!(board.phase, Phase::Roll | Phase::Show) {
        // Un poco más cerca mientras rueda el dado.
        eye = look + (eye - look) * 0.84;
    }
    if board.banner.is_some() && !all {
        // Se baja el encuadre para que el cartel no tape ni la cabeza ni el dado.
        let lift = eye.distance(look) * 0.085;
        eye.y += lift;
        look.y += lift;
    }
    if board.phase == Phase::Victory {
        // Vuelta de honor alrededor del ganador.
        let q = Quat::from_rotation_y((board.t * 0.35).sin() * 0.6);
        eye = look + q * (eye - look) * 0.85;
    }
    // Entre puntas opuestas de la isla se corta el plano en vez de barrerla.
    if look.distance(rig.look) > 16.0 && matches!(board.phase, Phase::Move | Phase::Outcome) {
        rig.cut_to(eye, look, 0.7);
    } else {
        go(&mut rig, eye, look);
    }
}

/// Lleva la cámara a otro plano. Si para ello tuviera que darse la vuelta o atravesar la
/// montaña, corta, como en el cine.
fn go(rig: &mut CameraRig, eye: Vec3, look: Vec3) {
    let facing = |e: Vec3, l: Vec3| (l - e).with_y(0.0).normalize_or_zero();
    let turns = facing(rig.eye, rig.look).dot(facing(eye, look)) < 0.0;
    let buried = |t: f32| { let p = rig.eye.lerp(eye, t); p.y < terrain::height(p.xz()) + 1.0 };
    if turns || playoff::at_deck(rig.look) || rig.eye.distance(eye) > 3.0 && (1..12).any(|k| buried(k as f32 / 12.0)) {
        rig.cut_to(eye, look, 0.7);
    } else {
        rig.aim(eye, look, 0.7);
    }
}

fn pawns(mut kit: Kit, time: Res<Time>, mut board: ResMut<Board>, rig: Res<CameraRig>, boulder: Query<&chase::Boulder>, mut q: Query<(&mut Pawn, &mut Transform, &mut AvatarAnim)>) {
    let dt = time.delta_secs();
    let ball = boulder.iter().any(chase::Boulder::loose);
    let hurry = board.hurry;
    let moves = std::mem::take(&mut board.bypass_change_detection().moves);
    for (mut p, mut t, mut anim) in &mut q {
        let p = &mut *p;
        let i = p.i;
        p.legs.extend(moves.iter().filter(|m| m.who == i && !m.path.is_empty()).cloned());
        let mut dir = Vec3::ZERO;
        if let Some(m) = p.legs.front() {
            if hurry && stunts::is(m) {
                p.t = p.t.max(fx::duration(p.at, m));
            }
            let s = fx::sample(p.at, m, p.t);
            let done = p.t >= fx::duration(p.at, m);
            let end = m.path[m.path.len() - 1];
            let before = fx::reached(p.at, m, p.t);
            let beat = fx::beat(m).is_some_and(|b| p.t < b && p.t + dt >= b);
            if let Some((_, place)) = fx::surfacing(p.at, m).filter(|(b, _)| p.t < *b && p.t + dt >= *b) {
                stunts::burrow(&mut kit, point(place));
                sfx(&mut kit.commands, Sfx::Crumble);
            }
            p.t += dt;
            let after = fx::reached(p.at, m, p.t);
            if beat {
                // El chapuzón, justo cuando pasa.
                fx::wet(&mut kit, s.at.with_y(terrain::river_level()), true);
                sfx(&mut kit.commands, Sfx::Splash);
                kit.commands.write_message(Buzz(i, Haptic::Bad));
            }
            if after > before {
                // Ha pisado una casilla, o ha aterrizado al final de un vuelo.
                p.now = m.path[after - 1];
                let hop = fx::hops(m);
                fx::dust(&mut kit, if hop { s.at + p.offset } else { point(p.now) + p.offset }, !hop);
                sfx(&mut kit.commands, if hop { Sfx::Hop } else { Sfx::Land });
                if stunts::is(m) {
                    kit.commands.write_message(Buzz(i, Haptic::Hit));
                }
            }
            // Quien espera quieto a que llegue la bola no se junta con los de su casilla.
            let still = matches!((m.style, p.at), (Style::Bolt(f), Place::Isle(k)) if chase::planted(k, f, p.t));
            if stunts::is(m) && p.t > stunts::touch(p.at, m) - 0.45 {
                // Cae ya en su hueco, sin pisar a quien esté en la casilla.
                p.offset = p.offset.lerp(slot(i, &board.world.runners), 1.0 - (-7.0 * dt).exp());
            } else if !still {
                p.offset *= (-9.0 * dt).exp();
            }
            t.translation = s.at + p.offset;
            let thin = PAWN_SCALE * s.scale / s.stretch.sqrt();
            t.scale = Vec3::new(thin, PAWN_SCALE * s.scale * s.stretch, thin);
            anim.play(s.anim);
            if s.spin != 0.0 {
                t.rotation = Quat::from_rotation_y(s.spin);
            }
            dir = s.dir.with_y(0.0).normalize_or_zero();
            if stunts::is(m) {
                // Las piruetas giran sobre la cintura, y el rumbo se corrige aparte.
                if dir != Vec3::ZERO {
                    p.yaw = p.yaw.slerp(Quat::from_rotation_y(dir.x.atan2(dir.z)), 1.0 - (-11.0 * dt).exp());
                }
                t.rotation = p.yaw * Quat::from_rotation_x(s.flip);
                let off = Vec3::Y * s.pivot - t.rotation * Vec3::Y * s.pivot;
                t.translation += off;
                dir = Vec3::ZERO;
            } else {
                p.yaw = t.rotation;
            }
            if done {
                if let Style::Bolt(f) = m.style {
                    // Ya ha acabado en su hueco de la casilla.
                    p.offset = chase::lineup(f.seat as usize, f.of as usize);
                }
                (p.at, p.now, p.t) = (end, end, 0.0);
                p.legs.pop_front();
                t.scale = Vec3::splat(PAWN_SCALE);
            }
            if s.spin != 0.0 {
                continue;
            }
        } else {
            p.offset = p.offset.lerp(slot(p.i, &board.world.runners), 1.0 - (-7.0 * dt).exp());
            p.yaw = t.rotation;
            t.translation = point(p.at) + p.offset;
            // Parado, mira a la cámara.
            dir += ((rig.eye - t.translation) * Vec3::new(1.0, 0.0, 1.0)).normalize_or(Vec3::Z);
            let (dice, _) = board.rolling();
            let thrown = board.thrown(p.i) && board.airborne(p.i) <= 0.0;
            anim.play(match board.phase {
                _ if dice.contains(&p.i) => match (thrown, board.lucky(p.i)) {
                    (true, true) => Anim::Cheer,
                    (true, false) => Anim::Think,
                    _ => Anim::LookUp,
                },
                // El volcán y la bola asustan a todos; el chapuzón deja empapado.
                Phase::Outcome if board.shown(Tile::Volcano) && board.t < 2.4 => Anim::Fright,
                _ if ball && !board.focus.contains(&p.i) => Anim::Fright,
                Phase::Outcome if board.shown(Tile::River) && board.focus.contains(&p.i) && !board.banner.as_ref().is_some_and(|b| b.happy) => Anim::Shiver,
                Phase::Victory => if board.focus == [p.i] { Anim::Party } else { Anim::Wave },
                Phase::Outcome if board.focus.contains(&p.i) && board.banner.as_ref().is_some_and(|b| b.happy) => Anim::Cheer,
                Phase::Outcome if board.focus.contains(&p.i) && board.banner.as_ref().is_some_and(|b| b.tile == Tile::Minus) => Anim::Sad,
                Phase::Outcome if board.world.blocked(p.i) && board.focus.contains(&p.i) => Anim::Sad,
                _ => Anim::Idle,
            });
        }
        if dir != Vec3::ZERO {
            t.rotation = t.rotation.slerp(Quat::from_rotation_y(dir.x.atan2(dir.z)), 1.0 - (-11.0 * dt).exp());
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

/// Altura de un dado lanzado, con `k` de 0 a 1: sube y da tres botes cada vez menores.
fn bounce(k: f32) -> f32 {
    [(0.0, 0.46, 1.25), (0.46, 0.76, 0.5), (0.76, 0.94, 0.16)]
        .into_iter()
        .find(|(a, b, _)| (*a..*b).contains(&k))
        .map_or(0.0, |(a, b, high)| {
            let x = (k - a) / (b - a);
            4.0 * x * (1.0 - x) * high
        })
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
    let mut wanted: Vec<Die> = group.iter().flat_map(|&i| (0..slots(i)).map(move |slot| Die { i, slot, event })).collect();
    if board.phase == Phase::Roll && board.t < DROP.1 {
        wanted.extend(group.iter().filter(|i| board.lost[**i] != Medal::None).map(|&i| Die { i, slot: LOST_DIE, event }));
    }
    let dt = time.delta_secs();
    let now = time.elapsed_secs();
    let ease = |rate: f32| 1.0 - (-rate * dt).exp();
    let mut have = Vec::new();
    for (e, d, mut t) in &mut dice {
        if !wanted.contains(d) {
            kit.commands.entity(e).despawn();
            continue;
        }
        have.push(*d);
        let Some((_, at)) = pawns.iter().find(|p| p.0.i == d.i) else { continue };
        if d.slot == LOST_DIE {
            // El de premio asoma junto al normal, se apaga y se cae: aquí no vale.
            let fall = (board.t - DROP.0).max(0.0);
            let shiver = if fall > 0.0 { 0.0 } else { 0.05 * (now * 34.0).sin() * (board.t / DROP.0).clamp(0.0, 1.0) };
            t.translation = at.translation + Vec3::Y * (2.55 - 7.0 * fall * fall) + camera.rotation * Vec3::X * (0.95 + shiver + 1.1 * fall);
            t.scale = Vec3::splat(0.62 * (board.t * 6.0).min(1.0) * (1.0 - fall / (DROP.1 - DROP.0)).clamp(0.02, 1.0));
            t.rotation = camera.rotation * Quat::from_rotation_z(-7.0 * fall) * props::die_face(board.lost[d.i].faces());
            continue;
        }
        let side = (d.slot as f32 - (slots(d.i) as f32 - 1.0) / 2.0) * 0.86;
        let value = if event { board.event_die } else { board.rolls[d.i].map(|r| if d.slot == 0 { r.die } else { r.bonus }) };
        let air = board.airborne(d.i);
        // De 0, recién lanzado, a 1, quieto con su número a la vista.
        let k = if value.is_some() { 1.0 - air / SPIN } else { 0.0 };
        let lift = if value.is_some() { bounce(k) } else { 0.06 * (now * 4.0 + d.i as f32).sin() };
        t.translation = at.translation + Vec3::Y * (2.55 + lift) + camera.rotation * Vec3::X * side;
        // Al pararse da un respingo: es el momento de mirar el número.
        let size = if d.slot == 0 { 0.66 } else { 0.56 } * if k >= 1.0 { 1.3 } else { 1.0 };
        t.scale = t.scale.lerp(Vec3::splat(size), ease(16.0));
        let axis = Vec3::new(1.0 + d.slot as f32, 0.7, 0.4 + d.i as f32 * 0.1).normalize();
        match value {
            Some(v) if k > 0.8 => t.rotation = t.rotation.slerp(camera.rotation * props::die_face(v), ease(22.0)),
            Some(_) => t.rotate(Quat::from_axis_angle(axis, 21.0 * (1.0 - 0.6 * k) * dt)),
            None => t.rotate(Quat::from_axis_angle(axis, 3.2 * dt)),
        }
    }
    for d in wanted.into_iter().filter(|d| !have.contains(d)) {
        let (body, pips) = match (&board.event, d) {
            (Some(e), Die { event: true, .. }) => (art::color(e.tile), Color::WHITE),
            (_, Die { slot: 1, .. }) => medal_die(board.medals[d.i]),
            (_, Die { slot: LOST_DIE, .. }) => { let (body, pips) = medal_die(board.lost[d.i]); (mix(body, hex(0x8d8a94), 0.45), pips) }
            _ => (Color::WHITE, hex(0x3a3550)),
        };
        let m = kit.mats.satin.clone();
        let special = d.event && board.event.as_ref().is_some_and(|e| e.tile == Tile::Dino);
        let mesh = if special { kit.cached("dado del dinosaurio", models::dino_die) } else { kit.meshes.add(props::die(body, pips).build()) };
        let e = kit.commands.spawn((Mesh3d(mesh), MeshMaterial3d(m), Transform::from_scale(Vec3::splat(0.01)))).id();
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
    mut next: ResMut<NextState<Screen>>,
    mut presses: MessageReader<Press>,
    mut actions: MessageReader<Activate>,
    pawns: Query<(Entity, &Pawn)>,
    panels: Query<Entity, With<Panel>>,
    mut stage: fx::Stage,
    mut question: ResMut<Question>,
) {
    let n = session.len();
    let b = &mut *b;
    let first = b.t == 0.0;
    b.t += time.delta_secs().max(1e-6);
    let pressed: Vec<usize> = presses.read().map(|p| p.0).filter(|i| *i < n).collect();
    let mut skip = !pressed.is_empty();
    for a in actions.read() {
        match a.0 {
            UiAction::Default | UiAction::Continue => skip = true,
            UiAction::ToggleIsle => b.aerial = !b.aerial,
            _ => {}
        }
    }
    let dt = time.delta_secs();
    let entity = |i: usize| pawns.iter().find(|p| p.1.i == i).map(|p| p.0).unwrap_or(Entity::PLACEHOLDER);
    let arrived = b.moves.is_empty() && pawns.iter().all(|p| p.1.legs.is_empty());
    b.still = if arrived { b.still + dt } else { 0.0 };
    let name = |i: usize| session.name(i).to_string();

    match b.phase {
        Phase::Intro => {
            if first {
                // El título, solo sobre la isla entera: los demás planos llevan su rótulo.
                let e = canvas(&mut kit.commands, 9, |p| {
                    p.spawn((centered(at(0.0, 40.0, 1280.0, 110.0)), Spring::from(0.5)))
                        .with_children(|p| stroked(p, "Isla Aventura", Stroke::hero(92.0, AMBER)));
                    p.spawn((centered(at(0.0, 612.0, 1280.0, 60.0)), Spring::pop(0.2))).with_children(|p| {
                        stroked(p, "¡Sube a la cima y vence al Guardián!", Stroke { size: 34.0, fill: Color::WHITE, outline: hex(0x1d6fa8), width: 4.0, shadow: None })
                    });
                });
                kit.commands.entity(e).insert((Panel, Ttl(SHOTS[1].0 - 0.1), DespawnOnExit(Screen::Board)));
                let e = canvas(&mut kit.commands, 9, |p| {
                    p.spawn((Node { border_radius: BorderRadius::MAX, ..centered(at(1010.0, 652.0, 240.0, 44.0)) }, dark_glass(0.6), Spring::pop(0.9)))
                        .with_children(|p| label(p, "Espacio para saltar", 20.0, Color::WHITE));
                });
                kit.commands.entity(e).insert((Panel, DespawnOnExit(Screen::Board)));
            }
            let (shot, _) = reel(b.t);
            if !first && shot != reel(b.t - dt).0 {
                let e = canvas(&mut kit.commands, 9, |p| {
                    p.spawn((centered(at(0.0, 612.0, 1280.0, 80.0)), Spring::pop(0.0))).with_children(|p| stroked(p, SHOTS[shot].1, Stroke::hero(56.0, AMBER)));
                });
                let life = SHOTS.get(shot + 1).map_or(OPENING, |s| s.0) - SHOTS[shot].0;
                kit.commands.entity(e).insert((Panel, Ttl(life - 0.1), DespawnOnExit(Screen::Board)));
            }
            // Se salta desde el móvil 1, con Espacio o con un clic.
            let first_player = host(&seats).unwrap_or(0);
            skip &= pressed.is_empty() || pressed.contains(&first_player) || pressed.contains(&0);
            if b.t > OPENING || (skip && b.t > 0.5) {
                panels.iter().for_each(|e| kit.commands.entity(e).despawn());
                b.enter(Phase::Announce);
            }
        }
        Phase::Announce => {
            if first {
                b.round += 1;
                let id = b.next_minigame();
                *run = Run::new(id, true);
                // A qué se juega lo cuenta el telón que viene después (`transition`).
                let round = b.round;
                let e = canvas(&mut kit.commands, 12, |p| {
                    p.spawn((centered(at(0.0, 250.0, 1280.0, 140.0)), Spring::from(0.4))).with_children(|p| stroked(p, &format!("Ronda {round}"), Stroke::hero(104.0, AMBER)));
                });
                kit.commands.entity(e).insert((Panel, DespawnOnExit(Screen::Board)));
            }
            if b.t > 1.1 || (skip && b.t > 0.4) {
                next.set(Screen::Minigame);
                b.t = f32::MIN; // evita repetir la transición
            }
        }
        Phase::Playoff => {
            let done = b.playoff.advance(&mut kit, &session, &mut seats, &pressed, skip, dt);
            // Los dados de premio se ven en la clasificación según se van ganando.
            b.share_prizes();
            if done {
                b.start_turn();
            }
        }
        Phase::Roll => {
            if first {
                // Ante un obstáculo, el nombre ya va en su cartel.
                if let ([i], None) = (&b.group[..], &b.banner) {
                    let i = *i;
                    let e = canvas(&mut kit.commands, 9, |p| {
                        p.spawn((centered(at(0.0, 84.0, 1280.0, 84.0)), Spring::from(0.4)))
                            .with_children(|p| stroked(p, &format!("Turno de {}", session.name(i)), Stroke::hero(58.0, accent(i))));
                    });
                    kit.commands.entity(e).insert((Ttl(FOCUS + 0.9), SceneRoot, DespawnOnExit(Screen::Board)));
                }
                for &i in b.group.iter().filter(|i| !session.automatic(&seats, **i)) {
                    kit.commands.write_message(Buzz(i, Haptic::Turn));
                }
            }
            if b.t >= DROP.0 && b.t - dt < DROP.0 && b.group.iter().any(|i| b.lost[*i] != Medal::None) {
                sfx(&mut kit.commands, Sfx::Bad);
            }
            for i in b.group.clone() {
                if b.rolls[i].is_some() {
                    let was = b.air[i];
                    b.air[i] = (was - dt).max(0.0);
                    if was > 0.0 && b.air[i] == 0.0 {
                        sfx(&mut kit.commands, Sfx::Land);
                    }
                    continue;
                }
                if session.automatic(&seats, i) {
                    b.due[i] = b.due[i].or(Some(b.t.max(FOCUS) + rand::random_range(BOT_ROLL.0..BOT_ROLL.1)));
                } else if b.t > FOCUS + ROLL_LIMIT {
                    // Quien no contesta deja su sitio a la CPU hasta que vuelva a pulsar.
                    seats.0[i].keyboard = false;
                    b.due[i] = Some(b.t);
                } else if b.t > 0.25 && pressed.contains(&i) {
                    // Si se adelanta, su dado sale en cuanto llega la cámara.
                    b.due[i] = Some(b.t.max(FOCUS));
                }
                if b.due[i].is_some_and(|d| b.t >= d) {
                    b.rolls[i] = Some(Roll::random(b.medals[i]));
                    b.air[i] = SPIN;
                    sfx(&mut kit.commands, Sfx::Dice);
                }
            }
            if b.group.iter().all(|i| b.rolls[*i].is_some() && b.air[*i] == 0.0) {
                b.enter(Phase::Show);
            }
        }
        Phase::Show => {
            if first {
                for &i in &b.group {
                    if let Some(r) = &b.rolls[i] {
                        let t = tag(&mut kit.commands, WorldLabel::over(entity(i), 3.45), &r.label(), 68.0, accent(i), Color::WHITE);
                        kit.commands.entity(t).insert((Ttl(SHOW + 0.3), DespawnOnExit(Screen::Board)));
                        if r.doubles() {
                            let t = tag(&mut kit.commands, WorldLabel::over(entity(i), 4.35), "¡Dobles! Repites", 40.0, hex(0xffb400), Color::WHITE);
                            kit.commands.entity(t).insert((Ttl(SHOW + 0.9), DespawnOnExit(Screen::Board)));
                            fx::sparks(&mut kit, point(b.world.runners[i].place) + Vec3::Y * 2.4, 26);
                            sfx(&mut kit.commands, Sfx::Good);
                        }
                    }
                }
            }
            let doubles = b.group.iter().any(|i| b.rolls[*i].is_some_and(Roll::doubles));
            if b.t > SHOW + if doubles { 0.6 } else { 0.0 } {
                b.play_rolls();
            }
        }
        Phase::Move => {
            if b.t > 0.05 && arrived {
                b.enter(Phase::Event);
            }
        }
        Phase::Event => {
            // De vuelta de un reto, la casilla sigue abierta: falta aplicar el resultado.
            if first && b.result.is_none() {
                (b.event_die, b.event_due, b.event_air, b.crossing) = (None, None, 0.0, None);
                if b.world.cool() {
                    b.banner = None;
                    b.enter(Phase::Calm);
                    return;
                }
                b.event = b.world.next(&mut random);
                let Some(e) = &b.event else {
                    b.after_events();
                    return;
                };
                // Venía de otro «-4» del volcán: es un rebote más.
                b.chained = e.hot && e.tile == Tile::Minus && b.banner.as_ref().is_some_and(|x| (x.who, x.tile) == (e.who, e.tile));
                b.focus = std::iter::once(e.who).chain(e.other).collect();
                b.reto = e.wants_game().then(|| draw(&mut b.retos, if e.tile == Tile::Duel { Filter::Duels } else { Filter::OneVsAll }, RETOS));
                let text = intro(e, &name);
                b.banner = Some(Banner {
                    who: e.who,
                    tile: e.tile,
                    title: title(e.tile),
                    text: match (b.reto, e.rolled) {
                        (Some(id), _) => format!("«{}». {text}", id.info().title),
                        (_, Some(v)) => format!("{} ¡Llevas un {v}!", sentence(&text)),
                        _ => text,
                    },
                    swept: vec![],
                    victim: e.other.filter(|_| b.reto.is_some()).map(|j| (j, format!("¡{} te reta! Quien gane avanza {DUEL} casillas", name(e.who)))),
                    happy: false,
                    dice: matches!(e.tile, Tile::Wall | Tile::River | Tile::Cliff | Tile::Dragon | Tile::Goal).then_some(Medal::None),
                });
                return;
            }
            let Some(e) = b.event.clone() else { return };
            let auto = session.automatic(&seats, e.who);
            if e.wants_die() {
                if b.event_die.is_none() {
                    if auto {
                        b.event_due = b.event_due.or(Some(b.t + BOT_EVENT));
                    } else {
                        if b.event_due.is_none() && b.t < 0.1 {
                            kit.commands.write_message(Buzz(e.who, Haptic::Turn));
                        }
                        if b.t > ROLL_LIMIT || (b.t > 0.3 && pressed.contains(&e.who)) {
                            b.event_due = Some(b.t);
                        }
                    }
                    if b.event_due.is_some_and(|d| b.t >= d) {
                        (b.event_die, b.event_air) = (Some(random(1, 6) as u8), SPIN);
                        sfx(&mut kit.commands, Sfx::Dice);
                    }
                    return;
                }
                if b.event_air > 0.0 {
                    b.event_air = (b.event_air - dt).max(0.0);
                    if b.event_air == 0.0 {
                        sfx(&mut kit.commands, Sfx::Land);
                        let value = b.event_die.unwrap_or(0);
                        let (text, size) = match e.tile {
                            Tile::Dino => (dino_side(value).into(), 46.0),
                            _ => (value.to_string(), 68.0),
                        };
                        let t = tag(&mut kit.commands, WorldLabel::over(entity(e.who), 3.45), &text, size, accent(e.who), Color::WHITE);
                        kit.commands.entity(t).insert((Ttl(SHOW + 0.2), DespawnOnExit(Screen::Board)));
                    }
                    // El tiempo de verlo quieto cuenta desde aquí.
                    b.t = 0.2;
                    return;
                }
            }
            if e.wants_choice() && b.crossing.is_none() {
                if b.crossing.is_none() && !question.open() && b.t > 0.5 {
                    let cells = vec![
                        Cell::new("Barriles").icon("🛢️").sub("Ruedan, pero flotan").color(hex(0xe8703a)),
                        Cell::new("Cajas").icon("📦").sub("Firmes… o eso parece").color(hex(0xc98f4a)),
                    ];
                    let left = e.left();
                    let text = format!("Una aguanta y la otra se hunde. Te {} {left} por andar", if left == 1 { "queda" } else { "quedan" });
                    question.put(Ask::new(e.who, "¿Barriles o cajas?", text, cells, random(0, 1) as usize));
                    b.t = 0.6;
                }
                let Some(k) = question.answer() else { return };
                b.crossing = Some(k as i32);
                b.t = INTRO;
            }
            if let Some(id) = b.reto.filter(|_| b.result.is_none()) {
                if b.t > DARE || (skip && b.t > 1.2) {
                    *run = Run::challenge(id, (e.who, e.other.unwrap_or(e.who)));
                    next.set(Screen::Minigame);
                    b.t = f32::MIN; // evita repetir la transición
                }
                return;
            }
            let wait = if e.wants_die() { 0.2 + SHOW } else if b.chained { CHAIN } else { INTRO };
            if b.t < wait {
                return;
            }
            b.reto = None;
            let result = b.result.take().or(b.crossing.take()).or(b.event_die.map(i32::from));
            let r = b.world.apply(&e, result.unwrap_or(0), &mut random);
            let spot = |i: usize| (entity(i), pawns.iter().find(|p| p.1.i == i).map_or(Place::Isle(0), |p| p.1.at));
            fx::play(&mut kit, &r, &spot, &mut stage);
            match r.tile {
                Tile::Volcano => {
                    mood.want = Look::ERUPTION;
                    rig.shake = 0.5;
                    for i in 0..n {
                        kit.commands.write_message(Buzz(i, Haptic::Volcano));
                    }
                }
                Tile::Wall | Tile::Goal if r.success => rig.shake = 0.35,
                _ => {}
            }
            let (sound, happy) = verdict(&r);
            sfx(&mut kit.commands, sound);
            if r.tile != Tile::Volcano {
                kit.commands.write_message(Buzz(r.who, if happy { Haptic::Good } else { Haptic::Bad }));
            }
            // A quien no ha hecho nada también le toca saber por qué sale rodando.
            let swept: Vec<(usize, String)> = if r.tile == Tile::Dragon { r.moves.iter().filter(|m| m.who != r.who).map(|m| (m.who, victim(&r, &name))).collect() } else { vec![] };
            if let Some(j) = r.other {
                let lucky = r.tile == Tile::Duel && !r.success && r.steps > 0;
                kit.commands.write_message(Buzz(j, if lucky { Haptic::Good } else { Haptic::Bad }));
            }
            b.banner = Some(Banner { who: r.who, tile: r.tile, title: title(r.tile), text: outcome(&r, &name), victim: r.other.map(|j| (j, victim(&r, &name))), swept, happy, dice: None });
            // La cámara sigue a quien se mueve; en un tornado, a la víctima.
            b.focus = match r.moves.as_slice() {
                [] => vec![r.who],
                m => m.iter().map(|m| m.who).take(if r.tile == Tile::Ufo { 1 } else { 8 }).collect(),
            };
            b.moves = r.moves;
            b.enter(Phase::Outcome);
        }
        Phase::Outcome => {
            // Se lee el cartel entero y se ve aterrizar a todos antes de seguir.
            let tile = b.banner.as_ref().map(|b| b.tile);
            let read = match tile {
                Some(Tile::Volcano) => 2.7,
                Some(Tile::Minus) if b.world.lit => 0.5,
                _ => READ,
            };
            // Leído el cartel, la estampida se ve a pantalla completa.
            if tile == Some(Tile::Dragon) && b.t > READ && b.banner.as_ref().is_some_and(|x| !x.happy) {
                b.banner = None;
            }
            let rest = if tile == Some(Tile::Minus) && b.world.lit { 0.1 } else { 0.45 };
            if b.still > rest && (b.t > read || (skip && b.t > 1.2)) {
                b.enter(Phase::Event);
            }
        }
        Phase::Calm => {
            if first {
                mood.want = Look::ISLE;
                shout(&mut kit.commands, "El volcán se apaga", hex(0x2f9e3f), CALM - 0.2);
                fx::steam(&mut kit, terrain::CRATER);
                sfx(&mut kit.commands, Sfx::Whoosh);
            }
            if b.t > CALM {
                b.enter(Phase::Event);
            }
        }
        Phase::Victory => {
            if first {
                let i = b.focus[0];
                shout(&mut kit.commands, &format!("¡{} vence al Guardián!", session.name(i)), accent(i), 3.4);
                sfx(&mut kit.commands, Sfx::Fanfare);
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

/// Lo que enseña cada cara del dado del dinosaurio.
fn dino_side(v: u8) -> &'static str {
    if i32::from(v) <= PTERO { "¡Pterodáctilo!" } else { "¡T-Rex!" }
}

/// Cómo suena una casilla resuelta y si le ha ido bien a quien ha caído en ella.
fn verdict(r: &Report) -> (Sfx, bool) {
    match r.tile {
        Tile::Plus(_) | Tile::Rocket | Tile::Escape => (Sfx::Good, true),
        Tile::Dino if r.steps > 0 => (Sfx::Good, true),
        Tile::Tornado => (Sfx::Whoosh, r.other.is_some()),
        Tile::Ufo => (Sfx::Ufo, false),
        Tile::Volcano => (Sfx::Volcano, false),
        Tile::Versus | Tile::Duel => (if r.success { Sfx::Fanfare } else { Sfx::Bad }, r.success),
        Tile::Wall if r.success => (Sfx::Crumble, true),
        Tile::Dragon if !r.success => (Sfx::Bad, false),
        Tile::Cliff | Tile::River | Tile::Dragon | Tile::Goal if r.success => (Sfx::Good, true),
        _ => (Sfx::Bad, false),
    }
}

/// Cartel grande de la casilla especial en juego.
fn banner(mut commands: Commands, b: Res<Board>, question: Res<Question>, session: Res<Session>, art: Res<art::TileArt>, mut photos: Photos, old: Query<Entity, With<BannerHud>>, mut last: Local<Option<Banner>>) {
    // Mientras se elige, manda el panel de la pregunta.
    let now = b.banner.clone().filter(|_| !question.open());
    if *last == now && old.is_empty() == now.is_none() {
        return;
    }
    // Si solo cambia el texto, el cartel no vuelve a entrar rebotando.
    let same = matches!((&*last, &now), (Some(x), Some(y)) if (x.who, x.tile) == (y.who, y.tile));
    *last = now.clone();
    let Some(x) = &now else {
        old.iter().for_each(|e| commands.entity(e).despawn());
        return;
    };
    let c = art::color(x.tile);
    let face = photos.portrait(&session.players[x.who].spec);
    let e = canvas(&mut commands, 13, |p| {
        p.spawn((
            Node { border: UiRect::left(px(8.0)), border_radius: BorderRadius::all(px(24.0)), ..at(212.0, 14.0, 780.0, 150.0) },
            BackgroundColor(alpha(Color::WHITE, 0.96)),
            BorderColor::all(c),
            soft_shadow(0.45),
            Spring::from(0.5),
        ))
        .with_children(|p| {
            p.spawn((Node { border_radius: BorderRadius::all(px(20.0)), overflow: Overflow::clip(), ..at(13.0, 13.0, 114.0, 114.0) }, ImageNode::new(art.image(x.tile))));
            p.spawn(Node { align_items: AlignItems::Center, column_gap: px(14.0), ..at(142.0, 6.0, 616.0, 66.0) }).with_children(|p| {
                stroked(p, &x.title, Stroke::title(if x.title.chars().count() > 16 { 36.0 } else { 44.0 }, darken(c, 0.12)));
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
                let size = if x.text.chars().count() > if x.dice.is_some() { 42 } else { 52 } { 22.0 } else { 27.0 };
                p.spawn((Text::new(x.text.clone()), font(size), TextColor(INK), Node { max_width: px(if x.dice.is_some() { 500.0 } else { 612.0 }), ..default() }));
            });
            if let Some(m) = x.dice {
                p.spawn(Node { column_gap: px(10.0), justify_content: JustifyContent::FlexEnd, align_items: AlignItems::Center, ..at(650.0, 78.0, 106.0, 50.0) }).with_children(|p| dice_used(p, m, x.tile == Tile::Goal, 44.0));
            }
        });
    });
    commands.entity(e).insert((BannerHud, DespawnOnExit(Screen::Board)));
    swap(&mut commands, old.iter(), e, same);
}

/// Dados con los que se tira: el normal y, a su lado, el de premio, tachado si aquí no vale.
fn dice_used(p: &mut Ui, medal: Medal, counts: bool, size: f32) {
    p.spawn((
        Node { border: UiRect::all(px(2.0)), border_radius: BorderRadius::all(px(size * 0.26)), ..centered(Node { width: px(size), height: px(size), ..default() }) },
        BackgroundColor(Color::WHITE),
        BorderColor::all(hex(0xc3c7d8)),
        soft_shadow(0.3),
    ))
    .with_children(|p| {
        // Un cinco pintado, como en el dado de verdad.
        let r = size * 0.17;
        for (x, y) in [(0.24, 0.24), (0.76, 0.24), (0.5, 0.5), (0.24, 0.76), (0.76, 0.76)] {
            p.spawn((Node { position_type: PositionType::Absolute, left: px((size - 4.0) * x - r / 2.0), top: px((size - 4.0) * y - r / 2.0), width: px(r), height: px(r), border_radius: BorderRadius::MAX, ..default() }, BackgroundColor(hex(0x3a3550))));
        }
    });
    if medal != Medal::None {
        playoff::medal_chip(p, medal, size, !counts);
    }
}

/// Si tiran varios a la vez, una fila por cada uno que esté ante un obstáculo.
fn trials(mut commands: Commands, b: Res<Board>, session: Res<Session>, mut photos: Photos, old: Query<Entity, With<TrialsHud>>, mut last: Local<Vec<(usize, Banner)>>) {
    let live = matches!(b.phase, Phase::Roll | Phase::Show) && b.group.len() > 1;
    let now: Vec<(usize, Banner)> = if live { b.group.iter().filter_map(|i| b.trial(*i).map(|t| (*i, t))).collect() } else { vec![] };
    if *last == now && old.is_empty() == now.is_empty() {
        return;
    }
    old.iter().for_each(|e| commands.entity(e).despawn());
    *last = now;
    if last.is_empty() {
        return;
    }
    let e = canvas(&mut commands, 12, |p| {
        for (k, (i, x)) in last.iter().enumerate() {
            let c = PLAYER_COLORS[*i];
            let need = b.world.need(*i, x.tile);
            let goal = match x.tile {
                Tile::Wall => format!("Muro: {need} o más"),
                Tile::River => "Río: ¿barriles o cajas?".into(),
                Tile::Cliff => format!("Puente: {need} o más"),
                Tile::Dragon => format!("Dragón: {need} o más"),
                _ => format!("Guardián: {need} o más"),
            };
            let face = photos.portrait(&session.players[*i].spec);
            p.spawn((
                Node { border: UiRect::left(px(7.0)), border_radius: BorderRadius::all(px(18.0)), align_items: AlignItems::Center, column_gap: px(9.0), padding: UiRect::horizontal(px(8.0)), ..at(20.0, 240.0 + 54.0 * k as f32, 380.0, 50.0) },
                BackgroundColor(alpha(Color::WHITE, 0.95)),
                BorderColor::all(c),
                soft_shadow(0.35),
                Spring::pop(0.05 * k as f32),
            ))
            .with_children(|p| {
                portrait(p, 36.0, c, face);
                p.spawn(Node { flex_grow: 1.0, ..default() }).with_children(|p| label(p, goal, 21.0, INK));
                dice_used(p, x.dice.unwrap_or_default(), x.tile == Tile::Goal, 34.0);
            });
        }
    });
    commands.entity(e).insert((TrialsHud, DespawnOnExit(Screen::Board)));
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
        // El número no se chiva antes de que se pare el dado.
        let shown = |i: usize| b.rolls[i].filter(|_| b.air[i] <= 0.0);
        views.0[i] = Some(match (b.phase, &b.banner) {
            (Phase::Event, Some(x)) if event && mine && b.event_die.is_none() => PhoneView::Roll { title: x.title.clone(), text: x.text.clone(), bonus: None, dino: x.tile == Tile::Dino },
            // La casilla, explicada a quien ha caído y al rival al que afecta.
            (Phase::Event | Phase::Outcome, Some(x)) => match &x.victim {
                _ if x.who == i => say(x.title.clone(), x.text.clone()),
                Some((v, text)) if *v == i => say(x.title.clone(), text.clone()),
                _ if x.swept.iter().any(|s| s.0 == i) => say(x.title.clone(), x.swept.iter().find(|s| s.0 == i).map(|s| s.1.clone()).unwrap_or_default()),
                _ => wait(format!("{}: {}", session.name(x.who), x.title)),
            },
            (Phase::Intro, _) if host(&seats) == Some(i) => PhoneView::Party {
                title: "Isla Aventura".into(),
                text: "Un muro, un río, un acantilado y un dragón te separan de la cumbre".into(),
                stats: vec![],
                sections: vec![],
                action: Some("Saltar".into()),
            },
            (Phase::Intro, _) => say("Isla Aventura".into(), "¡Sube a la cima y vence al Guardián!".into()),
            (Phase::Playoff, _) => b.playoff.phone(i, &|j| session.name(j).to_string()),
            (Phase::Roll, _) if mine && b.rolls[i].is_none() => match b.trial(i) {
                Some(x) => PhoneView::Roll { title: x.title, text: x.text, bonus: bonus(x.dice.unwrap_or_default(), x.tile != Tile::Goal), dino: false },
                None => PhoneView::Roll {
                    title: "¡Tira el dado!".into(),
                    text: match b.medals[i] {
                        Medal::None => "Toca o agita el móvil".into(),
                        m => format!("Premio: {}", m.label().to_lowercase()),
                    },
                    bonus: bonus(b.medals[i], false),
                    dino: false,
                },
            },
            (Phase::Roll | Phase::Show, _) => match shown(i) {
                Some(r) if r.doubles() => wait(format!("¡Dobles! {} y repites", r.label())),
                Some(r) => wait(format!("¡Has sacado {}!", r.total())),
                None if mine => wait("¡Ahí va el dado!".into()),
                None if b.group.len() > 1 => wait("Los demás están tirando".into()),
                None => wait(format!("Turno de {}", session.name(b.group[0]))),
            },
            (Phase::Calm, _) => wait("El volcán se apaga".into()),
            (Phase::Announce, _) => wait("¡Prepárate para el minijuego!".into()),
            (Phase::Victory, _) => wait(if b.focus == [i] { "¡Has vencido al Guardián!".into() } else { format!("¡{} ha vencido al Guardián!", session.name(b.focus[0])) }),
            _ => wait("Mira la pantalla".into()),
        });
    }
}

/// Dado de premio que se dibuja en el móvil junto al normal, tachado si no vale.
fn bonus(m: Medal, lost: bool) -> Option<BonusDie> {
    (m != Medal::None).then(|| BonusDie { color: crate::avatar::build::css(medal_die(m).0), faces: m.faces(), lost })
}

#[cfg(test)]
impl Board {
    /// Coloca a un jugador, para las pruebas y las capturas.
    pub fn put(&mut self, i: usize, place: Place) {
        let past = |n: usize| matches!(place, Place::Isle(k) if k > n) || matches!(place, Place::Under(_));
        let isle = matches!(place, Place::Isle(_));
        self.world.wall_broken |= past(WALL);
        self.world.runners[i] = Runner { place, river: past(RIVER), cliff: past(CLIFF) && isle, dragon: past(DRAGON) && isle, tries: 0, fell: 44 };
    }

    pub fn phase(&self) -> Phase {
        self.phase
    }

    /// Empieza el turno de esos jugadores con esos dados de premio.
    pub fn turn_of(&mut self, group: Vec<usize>, medals: &[Medal]) {
        self.round = 3;
        self.medals = medals.to_vec();
        self.classic = group.len() == 1;
        self.start_roll(group);
    }

    /// Truca los dados del desempate, vuelta a vuelta.
    pub fn load(&mut self, dice: Vec<Vec<u8>>) {
        self.playoff.loaded = dice;
    }

    /// Salta a la tirada con el resultado ya decidido.
    pub fn force(&mut self, i: usize, die: u8) {
        self.round = 3;
        self.group = vec![i];
        self.focus = vec![i];
        self.rolls[i] = Some(Roll { die, bonus: 0 });
        self.enter(Phase::Show);
    }

    /// Cambia la cara del dado de una casilla mientras aún rueda.
    pub fn cheat(&mut self, v: u8) {
        if self.event_die.is_some() {
            self.event_die = Some(v);
        }
    }

    pub fn event_tile(&self) -> Option<Tile> {
        self.event.as_ref().map(|e| e.tile)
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

    /// Con empates, primero el desempate; los dados que nadie discute se reparten ya.
    #[test]
    fn ties_with_a_prize_at_stake_go_to_the_playoff() {
        let mut b = Board::new(4);
        b.minigame_done(&outcomes(&[2, 1, 2, 4]), Movement::Classic);
        assert_eq!(b.phase, Phase::Playoff);
        assert_eq!(b.prizes(), [None, Some(Medal::Gold), None, Some(Medal::None)]);
        assert_eq!(b.medals, [Medal::None, Medal::Gold, Medal::None, Medal::None]);
        b.playoff.contest.throw(&[(0, 2), (2, 5)]);
        b.share_prizes();
        assert_eq!((b.order.as_slice(), b.medals[2], b.medals[0]), (&[1, 2, 0, 3][..], Medal::Silver, Medal::Bronze));
        // Sin nada en juego se tira directamente, y manda el orden de antes.
        b.order = vec![4, 3, 2, 1, 0];
        b.world = Island::new(5);
        (b.rolls, b.due, b.air, b.lost) = (vec![None; 5], vec![None; 5], vec![0.0; 5], vec![Medal::None; 5]);
        b.minigame_done(&outcomes(&[4, 1, 2, 3, 4]), Movement::Parallel);
        assert_eq!((b.phase, b.order.as_slice()), (Phase::Roll, &[1, 2, 3, 4, 0][..]));
    }

    /// Ante un obstáculo del mapa se tira un solo dado y el de premio se pierde; ante el
    /// Guardián, los dos.
    #[test]
    fn obstacles_take_the_prize_die_away() {
        for movement in [Movement::Classic, Movement::Parallel] {
            for (at, single) in [(WALL, true), (RIVER, true), (CLIFF, true), (DRAGON, true), (GOAL, false), (18, false)] {
                let mut b = Board::new(3);
                b.put(0, Place::Isle(at));
                b.minigame_done(&outcomes(&[1, 2, 3]), movement);
                assert_eq!((b.medals[0], b.lost[0]), if single { (Medal::None, Medal::Gold) } else { (Medal::Gold, Medal::None) }, "en la {at}");
                assert_eq!(b.medals[1], Medal::Silver);
                // El cartel lo cuenta, con el dado que se pierde.
                let sign = b.trial(0);
                assert_eq!(sign.as_ref().and_then(|s| s.dice), (at != 18).then_some(Medal::Gold));
                assert_eq!(sign.is_some_and(|s| s.text.contains("un solo dado")), single);
                assert_eq!(b.banner.is_some(), movement == Movement::Classic && at != 18);
                b.rolls[0] = Some(Roll { die: 2, bonus: 0 });
                b.play_rolls();
                assert_eq!((b.medals[0], b.lost[0]), (Medal::None, Medal::None), "no se guarda para luego");
            }
        }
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
    fn recent_minigames_do_not_come_back() {
        for n in 2..=8 {
            let mut b = Board::new(n);
            let v: Vec<_> = (0..500).map(|_| b.next_minigame()).collect();
            assert!(v.windows(MEMORY + 1).all(|w| !w[..MEMORY].contains(&w[MEMORY])));
            assert!(Filter::Everyone.games().all(|m| v.contains(&m)));
            // Siempre todos contra todos: ni equipos ni los retos, que van en sus casillas.
            assert!(v.iter().all(|m| m.family() == Filter::Everyone));
        }
    }

    #[test]
    fn challenges_only_decide_their_own_tile() {
        // El jugador 1 cae en la casilla de duelo y gana su rival, que es el 2.
        for (places, moved) in [(&[2, 3, 1], [28, 1, 31]), (&[1, 3, 2], [33, 1, 26]), (&[1, 3, 1], [28, 1, 26])] {
            let mut b = Board::new(3);
            b.minigame_done(&outcomes(&[1, 2, 3]), Movement::Parallel);
            (b.order, b.medals) = (vec![1, 0, 2], vec![Medal::None, Medal::Gold, Medal::None]);
            [27, 1, 26].into_iter().enumerate().for_each(|(i, p)| b.put(i, Place::Isle(p)));
            b.world.play(0, 1);
            b.event = b.world.next(&mut random);
            assert_eq!(b.event.as_ref().and_then(|e| e.other), Some(2));
            b.challenge_done(&outcomes(places));
            assert_eq!((b.phase, b.order.as_slice(), b.medals[1]), (Phase::Event, &[1, 0, 2][..], Medal::Gold));
            let (e, result) = (b.event.clone().unwrap(), b.result.unwrap());
            b.world.apply(&e, result, &mut random);
            assert_eq!([0, 1, 2].map(|i| b.place(i)), moved.map(Place::Isle));
        }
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

    /// La presentación son planos fijos en su sitio, lentos, sin meterse en el monte, y acaba
    /// con los jugadores en la salida.
    #[test]
    fn opening_is_a_calm_sequence_of_shots() {
        const N: usize = 600;
        let at = |i: usize| i as f32 / N as f32 * OPENING;
        for i in 0..N {
            let ((eye, look), (next, onto)) = (premiere(at(i)), premiere(at(i + 1)));
            assert!(eye.y > terrain::height(eye.xz()) + 2.0, "{}: cámara enterrada", at(i));
            let speed = eye.distance(next).max(look.distance(onto)) * N as f32 / OPENING;
            if reel(at(i)).0 == reel(at(i + 1)).0 {
                assert!(speed < 9.0, "{}: demasiado deprisa, {speed}", at(i));
            } else {
                assert!(eye.distance(next) > 12.0, "el corte cambia de sitio de verdad");
            }
        }
        assert!(SHOTS.windows(2).all(|w| w[1].0 - w[0].0 >= 1.8) && OPENING - SHOTS[4].0 >= 1.8);
        let (g, _) = scene::guardian();
        for (t, p) in [(3.0, terrain::CRATER + Vec3::Y * 0.6), (5.0, g + Vec3::Y * 2.0), (7.0, isle(DRAGON as f32) + Vec3::Y), (7.0, terrain::dragon_den().0 + Vec3::Y * 4.0), (9.9, isle(0.0) + Vec3::Y)] {
            assert!(visible(premiere(t).0, p), "en el segundo {t} no se ve {p}");
        }
        let mut b = Board::new(3);
        assert!(b.opening());
        b.enter(Phase::Announce);
        assert!(!b.opening());
    }

    /// «Ver isla» enseña todas las casillas, sin que las tape la clasificación, y el cráter.
    #[test]
    fn aerial_view_shows_the_whole_island() {
        let (eye, look) = aerial();
        let view = Transform::from_translation(eye).looking_at(look, Vec3::Y).to_matrix().inverse();
        let clip = Mat4::perspective_rh(0.7, 16.0 / 9.0, 0.1, 480.0) * view;
        let tiles = (0..=GOAL).map(Place::Isle).chain((1..=UNDER_LEN).map(Place::Under)).map(point);
        for at in tiles.chain([terrain::CRATER]) {
            let p = clip.project_point3(at);
            let (x, y) = (640.0 + p.x * 640.0, 360.0 - p.y * 360.0);
            assert!((20.0..1260.0).contains(&x) && (20.0..690.0).contains(&y), "{at}: {x}, {y}");
            assert!(x < 990.0 || y > 400.0, "{at}: tapada por la clasificación");
        }
    }
}
