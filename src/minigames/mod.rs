//! Marco común de los minijuegos.
//!
//! Fases: instrucciones → cuenta atrás → juego → resultados. Las instrucciones no se
//! cierran solas: esperan a que el anfitrión pulse «¡Comenzar!», en su móvil o en el PC.
//! Cada minijuego es un módulo con sus reglas puras (con pruebas) y un `plugin` que monta la escena al entrar en
//! `Screen::Minigame` y la mueve mientras `Run::phase == Play`. Al acabar llama a
//! `Run::finish` y el marco se ocupa del podio, los récords y la vuelta al tablero.
//!
//! `Table` reúne lo que casi todos necesitan (pulsaciones, vistas, marcador, récords) y
//! `decor` es el almacén de decorados.

mod balance_ball;
mod barrels;
mod bomb_detonator;
mod book_squirm;
mod bumper_balls;
mod button_mash;
mod chop_veggies;
mod color_flash;
mod colossal_tug;
mod cowboy_gallery;
pub mod decor;
mod delivery_duel;
mod moon_landing;
mod red_light_green_light;
mod pearl_plunder;
mod blind_auction;
mod meteor_dodge;
mod turf_paint;
mod giant_bowling;
mod bridge_traps;
mod lightning_pong;
mod mini_battleship;
mod coop_river_boat;
mod coop_triple_shots;
mod coop_coaster_pop;
mod coop_two_level_temple;
mod coop_color_factory;
mod coop_flashlight;
mod coop_tilt_maze;
mod coop_sync_press;
mod dont_look;
mod fifty_fifty;
mod forbidden_number;
mod gift_tower;
mod hide_and_peek;
mod hot_bomb_team;
mod info;
mod jump_rope;
mod log_duel;
mod mental_count;
mod minecart_pump;
mod penguin_sled;
mod penguin_stampede;
mod perfect_photo;
mod pizza_tower;
mod pose_master;
mod race;
mod rock_baby;
mod rocket_pick;
mod seismic_ring;
mod sequence_tug;
pub mod shared;
mod simon_says;
mod ski_jump;
mod soda_shake;
mod spotlight_fight;
mod spotlight_hunter;
mod strategy_steps;
mod super_keeper;
mod sync_rowing;
pub mod table;
mod train_count;
mod trap_rain;
mod vault_rush;
mod vine_climb;
mod vote;
mod wild_west_duel;
mod zombie_tag;
pub mod sleeping_giant;
mod raise_tent;
pub(crate) mod cake_relay;
pub(crate) mod pillow_duel;
pub mod jelly_sumo;

pub use info::MinigameId;

use bevy::ecs::system::ScheduleSystem;
use bevy::light::NotShadowCaster;
use bevy::prelude::*;

use crate::audio::{Sfx, sfx};
use crate::board::Board;
use crate::board::rules::Medal;
use crate::booth::Photos;
use crate::geo::*;
use crate::catalog::Filter;
use crate::input::{KEYS, Motion, Press};
use crate::kit::Kit;
use crate::modes::Party;
use crate::network::{Button, Buzz, Haptic, PhoneView, PhoneViews, host};
use crate::podium;
use crate::sky::{Look, Mood};
use crate::state::*;
use crate::storage::Records;
use crate::ui::nav::Spring;
use crate::ui::scenery::{CameraRig, SceneRoot};
use crate::ui::widgets::*;
use crate::ui::{Activate, UiAction, canvas, swap};

/// Cada número de la cuenta atrás: 3, 2, 1 y ¡YA! en 2,6 s.
const BEAT: f32 = 0.867;
/// Los resultados siguen solos al volver al tablero.
const RESULTS: f32 = 5.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Phase {
    /// Las reglas en pantalla, el tiempo que haga falta.
    #[default]
    Instructions,
    Countdown,
    Play,
    Results,
}

/// Resultado de un jugador.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Outcome {
    /// Puesto desde 1; los empates lo comparten.
    pub place: usize,
    pub detail: String,
}

/// Nota de un minijuego cooperativo.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Rank {
    A,
    B,
    C,
    D,
}

impl Rank {
    /// Más es mejor: los tres listones, del más alto al más bajo.
    pub fn above(value: f32, [a, b, c]: [f32; 3]) -> Self {
        if value >= a { Rank::A } else if value >= b { Rank::B } else if value >= c { Rank::C } else { Rank::D }
    }

    /// Menos es mejor, como un tiempo.
    pub fn below(value: f32, limits: [f32; 3]) -> Self {
        Self::above(-value, limits.map(|v| -v))
    }

    pub fn label(self) -> &'static str {
        ["A", "B", "C", "D"][self as usize]
    }

    pub fn color(self) -> Color {
        [hex(0xf0a000), hex(0x2fbf62), hex(0x2f9bff), hex(0x8f93a8)][self as usize]
    }
}

/// Lo que se lleva una pareja: su rango y si ha superado la prueba.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Coop {
    pub rank: Rank,
    pub cleared: bool,
}

/// Minijuego en curso.
#[derive(Resource, Default)]
pub struct Run {
    pub id: MinigameId,
    pub from_board: bool,
    pub phase: Phase,
    /// Segundos en la fase actual.
    pub t: f32,
    pub outcomes: Vec<Outcome>,
    /// Quién hace de qué: el solitario, los dos duelistas o el reparto de equipos.
    pub roles: Option<(usize, usize)>,
    /// Es el reto de una casilla de la isla: los papeles no se tocan y no hay dados de premio.
    pub challenge: bool,
    /// Resultado de un cooperativo.
    pub coop: Option<Coop>,
    /// Se ha saltado: ya se sabe quién gana y no hay podio.
    pub skipped: bool,
    /// El azar del que depende el decorado: el ensayo monta el mismo.
    pub luck: u64,
}

impl Run {
    pub fn new(id: MinigameId, from_board: bool) -> Self {
        Self { id, from_board, luck: rand::random(), ..default() }
    }

    /// Reto de una casilla, con los papeles ya decididos.
    pub fn challenge(id: MinigameId, roles: (usize, usize)) -> Self {
        Self { id, from_board: true, roles: Some(roles), challenge: true, luck: rand::random(), ..default() }
    }

    /// Quien juega contra todos.
    pub fn solo(&self) -> usize {
        self.roles.map_or(0, |r| r.0)
    }

    pub fn duelists(&self) -> [usize; 2] {
        self.roles.map_or([0, 1], |r| [r.0, r.1])
    }

    pub fn teams(&self, n: usize) -> shared::Teams {
        shared::Teams::new(n, self.roles.map_or(0, |r| r.0))
    }

    /// ¿Está viendo un duelo en el que no se bate?
    pub fn spectator(&self, i: usize) -> bool {
        self.id.family() == Filter::Duels && self.roles.is_some_and(|(a, b)| i != a && i != b)
    }

    fn enter(&mut self, p: Phase) {
        self.phase = p;
        self.t = 0.0;
    }

    /// Se acaba aquí, sin podio ni récords.
    pub fn skip_podium(&mut self) {
        self.enter(Phase::Results);
        self.skipped = true;
    }

    /// ¿Se manejan botones en pantalla en vez de jugar?
    pub fn in_menu(&self) -> bool {
        matches!(self.phase, Phase::Instructions | Phase::Results)
    }

    /// ¿Lo lleva la CPU? También a quien se sienta al teclado cuando ya no quedan teclas.
    pub fn bot(&self, session: &Session, seats: &Seats, i: usize) -> bool {
        session.automatic(seats, i) || (!seats.0[i].online() && i >= self.id.keyboard_seats())
    }

    /// Rótulo del botón que cambia los papeles en las instrucciones, si se puede.
    pub fn recast_label(&self, n: usize) -> Option<&'static str> {
        if self.challenge || self.roles.is_none() || n < 2 {
            return None;
        }
        match self.id.family() {
            Filter::OneVsAll => Some("Cambiar al 1"),
            Filter::Duels if n > 2 => Some("Otros duelistas"),
            Filter::Teams => Some("Otros equipos"),
            _ => None,
        }
    }

    /// Fin de un cooperativo: todo menos una D es haberlo superado.
    pub fn finish_coop(&mut self, rank: Rank, n: usize, detail: String) {
        let cleared = rank != Rank::D;
        self.coop = Some(Coop { rank, cleared });
        self.finish(vec![Outcome { place: if cleared { 1 } else { 2 }, detail }; n]);
    }

    pub fn finish(&mut self, outcomes: Vec<Outcome>) {
        self.outcomes = outcomes;
        self.enter(Phase::Results);
    }
}

/// Puestos (desde 1) a partir de una puntuación en la que menos es mejor. Los empates
/// comparten puesto y el siguiente salta: 1, 1, 3…
pub fn places<T: PartialOrd>(scores: &[T]) -> Vec<usize> {
    scores.iter().map(|s| 1 + scores.iter().filter(|o| *o < s).count()).collect()
}

/// Índices de jugador ordenados por puesto.
pub fn ranking(outcomes: &[Outcome]) -> Vec<usize> {
    let mut v: Vec<usize> = (0..outcomes.len()).collect();
    v.sort_by_key(|i| outcomes[*i].place);
    v
}

/// Número aleatorio con distribución normal aproximada.
pub fn gauss(mean: f32, sd: f32) -> f32 {
    let s: f32 = (0..6).map(|_| rand::random::<f32>()).sum::<f32>() - 3.0;
    mean + s * sd * std::f32::consts::SQRT_2
}

pub fn decimal(v: f32, digits: usize) -> String {
    format!("{v:.digits$}").replace('.', ",")
}

/// Avatar de un jugador dentro de la escena.
#[derive(Component, Clone, Copy)]
pub struct Actor(pub usize);

#[derive(Component)]
struct RulesHud;
#[derive(Component)]
struct ResultsHud;

/// Desaparece pasados unos segundos.
#[derive(Component)]
pub struct Ttl(pub f32);

#[derive(SystemSet, Clone, Debug, PartialEq, Eq, Hash)]
pub enum MinigameSet {
    Setup,
    Play,
}

pub fn is(id: MinigameId) -> impl Fn(Res<Run>) -> bool + Clone {
    move |r| r.id == id
}

pub fn playing(id: MinigameId) -> impl Fn(Res<Run>, Res<State<Screen>>) -> bool + Clone {
    move |r, s| r.id == id && r.phase == Phase::Play && *s.get() == Screen::Minigame
}

pub struct MinigamePlugin;

/// Cuando se reparten los resultados.
#[derive(SystemSet, Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Finale;

impl Plugin for MinigamePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Run>()
            .configure_sets(OnEnter(Screen::Minigame), MinigameSet::Setup.after(enter))
            .configure_sets(Update, MinigameSet::Play.after(advance).run_if(in_state(Screen::Minigame)))
            .add_systems(OnEnter(Screen::Minigame), enter)
            .add_systems(Update, (expire, bits))
            .add_systems(
                Update,
                ((instructions, advance).chain(), results.in_set(Finale).after(MinigameSet::Play), phones.after(results)).run_if(in_state(Screen::Minigame)),
            );
        barrels::plugin(app);
        mental_count::plugin(app);
        seismic_ring::plugin(app);
        chop_veggies::plugin(app);
        rock_baby::plugin(app);
        gift_tower::plugin(app);
        balance_ball::plugin(app);
        penguin_sled::plugin(app);
        cowboy_gallery::plugin(app);
        vine_climb::plugin(app);
        button_mash::plugin(app);
        color_flash::plugin(app);
        perfect_photo::plugin(app);
        simon_says::plugin(app);
        train_count::plugin(app);
        strategy_steps::plugin(app);
        rocket_pick::plugin(app);
        fifty_fifty::plugin(app);
        forbidden_number::plugin(app);
        bumper_balls::plugin(app);
        ski_jump::plugin(app);
        book_squirm::plugin(app);
        spotlight_fight::plugin(app);
        zombie_tag::plugin(app);
        bomb_detonator::plugin(app);
        penguin_stampede::plugin(app);
        soda_shake::plugin(app);
        hide_and_peek::plugin(app);
        spotlight_hunter::plugin(app);
        trap_rain::plugin(app);
        colossal_tug::plugin(app);
        pose_master::plugin(app);
        super_keeper::plugin(app);
        sequence_tug::plugin(app);
        sync_rowing::plugin(app);
        pizza_tower::plugin(app);
        jump_rope::plugin(app);
        minecart_pump::plugin(app);
        hot_bomb_team::plugin(app);
        wild_west_duel::plugin(app);
        dont_look::plugin(app);
        log_duel::plugin(app);
        delivery_duel::plugin(app);
        vault_rush::plugin(app);
        moon_landing::plugin(app);
        red_light_green_light::plugin(app);
        pearl_plunder::plugin(app);
        blind_auction::plugin(app);
        meteor_dodge::plugin(app);
        turf_paint::plugin(app);
        giant_bowling::plugin(app);
        bridge_traps::plugin(app);
        lightning_pong::plugin(app);
        mini_battleship::plugin(app);
        coop_river_boat::plugin(app);
        coop_triple_shots::plugin(app);
        coop_coaster_pop::plugin(app);
        coop_two_level_temple::plugin(app);
        coop_color_factory::plugin(app);
        coop_flashlight::plugin(app);
        coop_tilt_maze::plugin(app);
        coop_sync_press::plugin(app);
        sleeping_giant::plugin(app);
        raise_tent::plugin(app);
        cake_relay::plugin(app);
        pillow_duel::plugin(app);
        jelly_sumo::plugin(app);
        table::plugin(app);
        shared::plugin(app);
    }
}

/// Registra lo que comparten todos: montar la escena al entrar y jugar cuando toca.
pub fn install<A: 'static, B>(app: &mut App, id: MinigameId, setup: impl IntoSystem<(), (), A> + Clone + Send + Sync + 'static, play: impl IntoScheduleConfigs<ScheduleSystem, B>) {
    crate::rehearsal::learn(app, Game::Minigame(id), setup.clone());
    app.add_systems(OnEnter(Screen::Minigame), setup.in_set(MinigameSet::Setup).run_if(is(id)))
        .add_systems(Update, play.in_set(MinigameSet::Play).run_if(playing(id)));
}

/// Maqueta para la miniatura del menú: el mismo decorado del juego con gente posando.
/// Devuelve ojo, punto de mira, ángulo y color de fondo.
pub fn miniature(kit: &mut Kit, id: MinigameId, kids: &mut Vec<Entity>) -> (Vec3, Vec3, f32, Color) {
    let make = match id {
        MinigameId::ChopVeggies => chop_veggies::miniature,
        MinigameId::RockBaby => rock_baby::miniature,
        MinigameId::GiftTower => gift_tower::miniature,
        MinigameId::BalanceBall => balance_ball::miniature,
        MinigameId::PenguinSled => penguin_sled::miniature,
        MinigameId::CowboyGallery => cowboy_gallery::miniature,
        MinigameId::VineClimb => vine_climb::miniature,
        MinigameId::ButtonMash => button_mash::miniature,
        MinigameId::ColorFlash => color_flash::miniature,
        MinigameId::PerfectPhoto => perfect_photo::miniature,
        MinigameId::SimonSays => simon_says::miniature,
        MinigameId::TrainCount => train_count::miniature,
        MinigameId::StrategySteps => strategy_steps::miniature,
        MinigameId::RocketPick => rocket_pick::miniature,
        MinigameId::FiftyFifty => fifty_fifty::miniature,
        MinigameId::ForbiddenNumber => forbidden_number::miniature,
        MinigameId::BumperBalls => bumper_balls::miniature,
        MinigameId::SkiJump => ski_jump::miniature,
        MinigameId::BookSquirm => book_squirm::miniature,
        MinigameId::SpotlightFight => spotlight_fight::miniature,
        MinigameId::ZombieTag => zombie_tag::miniature,
        MinigameId::BombDetonator => bomb_detonator::miniature,
        MinigameId::PenguinStampede => penguin_stampede::miniature,
        MinigameId::SodaShake => soda_shake::miniature,
        MinigameId::HideAndPeek => hide_and_peek::miniature,
        MinigameId::SpotlightHunter => spotlight_hunter::miniature,
        MinigameId::TrapRain => trap_rain::miniature,
        MinigameId::ColossalTug => colossal_tug::miniature,
        MinigameId::PoseMaster => pose_master::miniature,
        MinigameId::SuperKeeper => super_keeper::miniature,
        MinigameId::SequenceTug => sequence_tug::miniature,
        MinigameId::SyncRowing => sync_rowing::miniature,
        MinigameId::PizzaTower => pizza_tower::miniature,
        MinigameId::JumpRope => jump_rope::miniature,
        MinigameId::MinecartPump => minecart_pump::miniature,
        MinigameId::HotBombTeam => hot_bomb_team::miniature,
        MinigameId::WildWestDuel => wild_west_duel::miniature,
        MinigameId::DontLook => dont_look::miniature,
        MinigameId::LogDuel => log_duel::miniature,
        MinigameId::DeliveryDuel => delivery_duel::miniature,
        MinigameId::VaultRush => vault_rush::miniature,
        MinigameId::MoonLanding => moon_landing::miniature,
        MinigameId::RedLightGreenLight => red_light_green_light::miniature,
        MinigameId::PearlPlunder => pearl_plunder::miniature,
        MinigameId::BlindAuction => blind_auction::miniature,
        MinigameId::MeteorDodge => meteor_dodge::miniature,
        MinigameId::TurfPaint => turf_paint::miniature,
        MinigameId::GiantBowling => giant_bowling::miniature,
        MinigameId::BridgeTraps => bridge_traps::miniature,
        MinigameId::LightningPong => lightning_pong::miniature,
        MinigameId::MiniBattleship => mini_battleship::miniature,
        MinigameId::CoopRiverBoat => coop_river_boat::miniature,
        MinigameId::CoopTripleShots => coop_triple_shots::miniature,
        MinigameId::CoopCoasterPop => coop_coaster_pop::miniature,
        MinigameId::CoopTwoLevelTemple => coop_two_level_temple::miniature,
        MinigameId::CoopColorFactory => coop_color_factory::miniature,
        MinigameId::CoopFlashlight => coop_flashlight::miniature,
        MinigameId::CoopTiltMaze => coop_tilt_maze::miniature,
        MinigameId::CoopSyncPress => coop_sync_press::miniature,
        MinigameId::Barrels => barrels::miniature,
        MinigameId::MentalCount => mental_count::miniature,
        MinigameId::SeismicRing => seismic_ring::miniature,
        MinigameId::SleepingGiant => sleeping_giant::miniature,
        MinigameId::RaiseTent => raise_tent::miniature,
        MinigameId::CakeRelay => cake_relay::miniature,
        MinigameId::PillowDuel => pillow_duel::miniature,
        MinigameId::JellySumo => jelly_sumo::miniature,
    };
    make(kit, kids)
}

/// Raíz para la escena de un minijuego.
pub fn scene_root(kit: &mut Kit) -> Entity {
    let e = kit.root(Transform::IDENTITY);
    kit.commands.entity(e).insert((SceneRoot, DespawnOnExit(Screen::Minigame)));
    e
}

/// Texto enorme en el centro que rebota y desaparece.
pub fn shout(commands: &mut Commands, text: &str, color: Color, seconds: f32) {
    let e = canvas(commands, 20, |p| {
        p.spawn((centered(at(0.0, 190.0, 1280.0, 200.0)), Spring::from(0.35)))
            .with_children(|p| stroked(p, text, Stroke::hero(if text.chars().count() > 12 { 76.0 } else { 128.0 }, color)));
    });
    commands.entity(e).insert((Ttl(seconds), SceneRoot));
}

fn expire(mut commands: Commands, time: Res<Time>, mut q: Query<(Entity, &mut Ttl)>) {
    for (e, mut t) in &mut q {
        t.0 -= time.delta_secs();
        if t.0 <= 0.0 {
            commands.entity(e).despawn();
        }
    }
}

/// Trocitos que saltan y se deshacen: polvo, chispas, astillas…
#[derive(Component)]
struct Bit {
    velocity: Vec3,
    size: f32,
    t: f32,
    life: f32,
}

/// Explosión de bolitas de un color.
pub fn burst(kit: &mut Kit, at: Vec3, color: Color, n: usize, size: f32, power: f32) {
    let (mesh, m) = (kit.ball(), kit.paint(color, false));
    for i in 0..n {
        let r = rand::random::<f32>;
        let a = (i as f32 + r()) / n as f32 * std::f32::consts::TAU;
        kit.commands.spawn((
            Mesh3d(mesh.clone()),
            MeshMaterial3d(m.clone()),
            Transform::from_translation(at).with_scale(Vec3::splat(1e-3)),
            Bit { velocity: Vec3::new(a.cos() * power * (0.5 + r()), power * (0.5 + r()), a.sin() * power * (0.5 + r())), size: size * (0.6 + 0.8 * r()), t: 0.0, life: 0.6 + 0.5 * r() },
            NotShadowCaster,
            SceneRoot,
            DespawnOnExit(Screen::Minigame),
        ));
    }
}

fn bits(mut commands: Commands, time: Res<Time>, mut q: Query<(Entity, &mut Bit, &mut Transform)>) {
    let dt = time.delta_secs();
    for (e, mut b, mut t) in &mut q {
        b.t += dt;
        if b.t >= b.life {
            commands.entity(e).despawn();
            continue;
        }
        b.velocity.y -= 9.0 * dt;
        t.translation += b.velocity * dt;
        t.scale = Vec3::splat(b.size * (b.t * 14.0).min(1.0) * (1.0 - (b.t / b.life).powi(2)).max(1e-3));
    }
}

/// El móvil de un jugador nota un impacto.
pub fn jolt(kit: &mut Kit, i: usize) {
    kit.commands.write_message(Buzz(i, Haptic::Hit));
}

fn enter(mut commands: Commands, mut run: ResMut<Run>, session: Res<Session>, seats: Res<Seats>, mut motion: ResMut<Motion>, old: Query<Entity, With<SceneRoot>>, mut mood: ResMut<Mood>) {
    old.iter().for_each(|e| commands.entity(e).despawn());
    let (family, n) = (run.id.family(), session.len());
    let roles = match run.roles.filter(|r| r.0.max(r.1) < n.max(1) || family == Filter::Teams) {
        // «Otra vez»: le toca a otro.
        Some(r) if !run.outcomes.is_empty() => Some(shared::recast(family, n, r)),
        Some(r) => Some(r),
        None if n < 2 => None,
        None => {
            let human: Vec<bool> = (0..n).map(|i| !run.bot(&session, &seats, i)).collect();
            shared::cast(family, n, &human, |k| rand::random_range(0..k))
        }
    };
    let luck = if run.outcomes.is_empty() { run.luck } else { rand::random() };
    *run = Run { roles, challenge: run.challenge, luck, ..Run::new(run.id, run.from_board) };
    // Nadie empieza con la palanca o la puntería de la partida anterior.
    *motion = Motion::default();
    mood.cut(run.id.look());
}

/// Cartel de las reglas. Se redibuja si alguien coge un móvil o toca su tecla mientras se
/// espera a que el anfitrión pulse «¡Comenzar!».
fn instructions(
    mut commands: Commands,
    run: Res<Run>,
    session: Res<Session>,
    seats: Res<Seats>,
    time: Res<Time>,
    mut photos: Photos,
    mut rig: ResMut<CameraRig>,
    old: Query<Entity, With<RulesHud>>,
    mut drawn: Local<String>,
    mut home: Local<Option<(Vec3, Vec3, f32)>>,
) {
    if run.phase != Phase::Instructions {
        old.iter().for_each(|e| commands.entity(e).despawn());
        if let Some((eye, look, fov)) = home.take() {
            rig.aim(eye, look, fov);
        }
        return;
    }
    // La cámara se mece despacio alrededor del encuadre del juego.
    if run.t == 0.0 {
        *home = Some((rig.eye, rig.look, rig.fov));
        rig.speed = 2.0;
    }
    if let Some((eye, look, fov)) = *home {
        let a = (time.elapsed_secs() * 0.35).sin() * 0.3;
        rig.aim(look + Quat::from_rotation_y(a) * (eye - look) * 1.04 + Vec3::Y * 0.5, look, fov);
    }
    let how: Vec<String> = (0..session.len())
        .map(|i| {
            if run.bot(&session, &seats, i) { "CPU".into() } else if seats.0[i].online() { "Móvil".into() } else { run.id.role_keys(i, run.solo() == i).map_or_else(|| format!("Tecla {}", KEYS[i].1), String::from) }
        })
        .collect();
    let key = format!("{:?}{:?}{}{how:?}", run.id, run.roles, session.players.iter().map(|p| p.spec.name.as_str()).collect::<String>());
    if *drawn == key && !old.is_empty() {
        return;
    }
    *drawn = key;
    let info = run.id.info();
    let n = session.len();
    let e = canvas(&mut commands, 10, |p| {
        window(p, 190.0, 30.0, 900.0, 374.0, |p| {
            p.spawn(centered(at(0.0, 10.0, 894.0, 80.0))).with_children(|p| stroked(p, info.title, Stroke::title(56.0, INK)));
            p.spawn(centered(at(40.0, 92.0, 814.0, 124.0))).with_children(|p| {
                p.spawn((Text::new(info.rules), font(27.0), TextColor(INK), TextLayout::new_with_justify(Justify::Center), Node { max_width: px(806.0), ..default() }));
            });
            for (x, head, text, color) in [(36.0, "Con el móvil", info.how, SKY), (457.0, "En el PC", info.pc, MINT)] {
                p.spawn((Node { border: UiRect::all(px(1.5)), border_radius: BorderRadius::all(px(20.0)), ..at(x, 226.0, 401.0, 128.0) }, well(mix(Color::WHITE, color, 0.2)))).with_children(|p| {
                    p.spawn(centered(at(0.0, 8.0, 401.0, 34.0))).with_children(|p| label(p, head, 25.0, darken(color, 0.35)));
                    p.spawn(centered(at(16.0, 44.0, 369.0, 78.0))).with_children(|p| {
                        p.spawn((Text::new(text), font(21.0), TextColor(INK), TextLayout::new_with_justify(Justify::Center), Node { max_width: px(365.0), ..default() }));
                    });
                });
            }
        });
        btn("¡Comenzar!", PINK, UiAction::Begin, at(480.0, 424.0, 320.0, 84.0)).size(40.0).round().spawn(p);
        if let Some(text) = run.recast_label(n) {
            btn(text, SKY, UiAction::Recast, at(830.0, 432.0, 260.0, 68.0)).size(25.0).round().spawn(p);
        }
        // Quién juega y con qué.
        let w = (1180.0 / n as f32 - 10.0).min(180.0);
        p.spawn(Node { column_gap: px(10.0), ..centered(at(0.0, 566.0, 1280.0, 130.0)) }).with_children(|p| {
            for (i, pl) in session.players.iter().enumerate() {
                let bot = how[i] == "CPU";
                let face = photos.portrait(&pl.spec);
                p.spawn((
                    Node { width: px(w), height: px(126.0), flex_direction: FlexDirection::Column, border: UiRect::all(px(3.0)), border_radius: BorderRadius::all(px(16.0)), ..centered(Node::default()) },
                    BackgroundColor(alpha(Color::WHITE, 0.92)),
                    BorderColor::all(if bot { alpha(PLAYER_COLORS[i], 0.45) } else { PLAYER_COLORS[i] }),
                    soft_shadow(0.3),
                ))
                .with_children(|p| {
                    // Con papel y tecla hay una línea más: la cara encoge para hacerle sitio.
                    let role = shared::role(&run, i, n);
                    let keyed = role.is_some() && how[i].starts_with("Tecla");
                    portrait(p, if keyed { 42.0 } else { 60.0 }, PLAYER_COLORS[i], face);
                    label(p, pl.spec.name.clone(), (w * 1.5 / pl.spec.name.chars().count().max(7) as f32).min(21.0), INK);
                    if let Some((text, c)) = &role {
                        label(p, text.clone(), (w * 1.75 / text.chars().count() as f32).min(20.0), darken(*c, 0.15));
                    }
                    if role.is_none() || keyed {
                        label(p, how[i].clone(), 20.0, if bot { GREY } else { darken(PLAYER_COLORS[i], 0.2) });
                    }
                });
            }
        });
    });
    commands.entity(e).insert((RulesHud, DespawnOnExit(Screen::Minigame)));
    // Si ya estaba a la vista, se retoca en su sitio, sin volver a entrar.
    swap(&mut commands, old.iter(), e, true);
}

/// Qué toca gritar en la cuenta atrás: 0 a 2 son los números y 3, «¡YA!».
fn beat(t: f32) -> u32 {
    (t / BEAT) as u32
}

fn advance(
    mut commands: Commands,
    time: Res<Time>,
    modal: Res<Modal>,
    mut run: ResMut<Run>,
    mut presses: MessageReader<Press>,
    mut actions: MessageReader<Activate>,
    mut said: Local<Option<u32>>,
    session: Res<Session>,
    mut next: ResMut<NextState<Screen>>,
) {
    let first = run.t == 0.0;
    run.t += time.delta_secs();
    let (mut begin, mut recast) = (false, false);
    for a in actions.read() {
        begin |= matches!(a.0, UiAction::Begin | UiAction::Default);
        recast |= a.0 == UiAction::Recast;
    }
    match run.phase {
        // Cambian los papeles y se vuelve a montar la escena con ellos.
        Phase::Instructions if recast && run.t > 0.3 && run.recast_label(session.len()).is_some() => {
            run.roles = run.roles.map(|r| shared::recast(run.id.family(), session.len(), r));
            next.set(Screen::Minigame);
        }
        // Un instante de gracia, por si aún se está pulsando el botón de la pantalla anterior.
        Phase::Instructions if begin && run.t > 0.4 && modal.is_none() => run.enter(Phase::Countdown),
        Phase::Countdown => {
            if first {
                *said = None;
            }
            let step = beat(run.t);
            if *said != Some(step) {
                *said = Some(step);
                match step {
                    0..=2 => {
                        shout(&mut commands, &(3 - step).to_string(), PLAYER_COLORS[step as usize % 4], BEAT);
                        sfx(&mut commands, Sfx::Tick);
                    }
                    _ => {
                        shout(&mut commands, "¡YA!", PINK, 0.7);
                        sfx(&mut commands, Sfx::Go);
                        run.enter(Phase::Play);
                    }
                }
            }
        }
        _ => {}
    }
    // Las pulsaciones de antes de empezar no cuentan.
    presses.clear();
}

/// Monta el podio al entrar en resultados y atiende a los botones para seguir.
fn results(
    mut kit: Kit,
    mut run: ResMut<Run>,
    session: Res<Session>,
    lobby: Res<Lobby>,
    (mut board, mut party): (ResMut<Board>, ResMut<Party>),
    mut records: ResMut<Records>,
    mut photos: Photos,
    mut rig: ResMut<CameraRig>,
    mut mood: ResMut<Mood>,
    mut next: ResMut<NextState<Screen>>,
    hud: Query<Entity, With<ResultsHud>>,
    scene: Query<Entity, With<SceneRoot>>,
    mut presses: MessageReader<Press>,
    mut actions: MessageReader<Activate>,
) {
    if run.phase != Phase::Results || run.skipped {
        presses.clear();
        actions.clear();
        return;
    }
    if hud.is_empty() {
        mood.cut(Look::STAGE);
        scene.iter().for_each(|e| kit.commands.entity(e).despawn());
        let root = scene_root(&mut kit);
        let order = ranking(&run.outcomes);
        let winners = run.outcomes.iter().filter(|o| o.place == 1).count();
        podium::spawn(&mut kit, root, &session, &order, winners, &mut rig);
        sfx(&mut kit.commands, Sfx::Fanfare);
        records.minigames_played += 1;
        for (i, o) in run.outcomes.iter().enumerate() {
            if o.place == 1 && !session.players[i].cpu {
                *records.minigame_wins.entry(session.name(i).to_string()).or_default() += 1;
            }
        }
        let prizes = crate::board::playoff::prizes(&run.outcomes);
        let rows = order
            .iter()
            .map(|&i| podium::Row {
                player: i,
                place: run.outcomes[i].place,
                rank: run.coop.map(|c| c.rank),
                detail: run.outcomes[i].detail.clone(),
                extra: if run.from_board && !run.challenge && lobby.on_island() { prizes[i].map_or("A desempatar", Medal::label).into() } else { String::new() },
            })
            .collect::<Vec<_>>();
        let title = match run.coop {
            Some(Coop { cleared: true, rank }) => format!("¡Superado! Rango {}", rank.label()),
            Some(_) => "No ha podido ser…".into(),
            None => run.id.info().title.to_string(),
        };
        let e = canvas(&mut kit.commands, 10, |p| {
            podium::table(p, &title, &rows, &session, &mut photos);
            if run.from_board {
                btn("Continuar", SKY, UiAction::Continue, at(910.0, 628.0, 260.0, 72.0)).size(30.0).round().spawn(p);
            } else {
                btn("Otra vez", MINT, UiAction::Again, at(770.0, 628.0, 220.0, 72.0)).size(28.0).round().spawn(p);
                btn("Salir", PINK, UiAction::ExitToMenu, at(1006.0, 628.0, 200.0, 72.0)).size(28.0).round().spawn(p);
            }
        });
        kit.commands.entity(e).insert((ResultsHud, DespawnOnExit(Screen::Minigame)));
        presses.clear();
        actions.clear();
        return;
    }
    // Un instante de gracia: nadie quiere saltarse el podio por una pulsación tardía. Y
    // solo sigue el anfitrión, con «Continuar»; el botón de juego ya no hace nada.
    let live = run.t > 1.0;
    presses.clear();
    let mut again = false;
    let mut go_on = false;
    for a in actions.read() {
        again |= a.0 == UiAction::Again;
        go_on |= matches!(a.0, UiAction::Continue | UiAction::Default);
    }
    if run.from_board {
        if live && (go_on || run.t > RESULTS) {
            if !lobby.on_island() {
                party.minigame_done(&run.outcomes, run.coop);
            } else if run.challenge {
                board.challenge_done(&run.outcomes);
            } else {
                board.minigame_done(&run.outcomes, lobby.movement());
            }
            next.set(if lobby.on_island() { Screen::Board } else { Screen::Party });
            run.t = f32::MIN; // evita repetir la transición
        }
    } else if live && again {
        next.set(Screen::Minigame);
    }
}

fn phones(run: Res<Run>, session: Res<Session>, seats: Res<Seats>, mut views: ResMut<PhoneViews>) {
    let info = run.id.info();
    let boss = host(&seats);
    for i in 0..session.len() {
        let v = match run.phase {
            Phase::Instructions => PhoneView::Instructions {
                title: info.title.into(),
                text: info.rules.into(),
                how: match shared::role(&run, i, session.len()) {
                    Some((role, _)) => format!("{role}. {}", if run.spectator(i) { "Anima a los duelistas con tus reacciones." } else { info.how }),
                    None => info.how.into(),
                },
                wait: match boss {
                    Some(b) if b != i => format!("Esperando a que {} pulse Comenzar…", session.players.get(b).map_or("el anfitrión", |p| &p.spec.name)),
                    _ => String::new(),
                },
                buttons: if boss == Some(i) {
                    let mut all = vec![Button::new("begin", "¡Comenzar!", UiAction::Begin).style("grande")];
                    all.extend(run.recast_label(session.len()).map(|t| Button::new("recast", t, UiAction::Recast)));
                    all
                } else {
                    vec![]
                },
            },
            // El mando que va a usar, apagado, para que coloque los dedos.
            Phase::Countdown if run.spectator(i) => watching(run.id),
            Phase::Countdown if run.id == MinigameId::RaiseTent => raise_tent::resting(&run, i, session.len()),
            Phase::Countdown => run.id.resting_view_as(run.roles.is_some_and(|r| r.0 == i) || run.id == MinigameId::CoopTiltMaze && i == 1),
            // Durante el juego la escribe cada minijuego.
            Phase::Play if run.spectator(i) => watching(run.id),
            Phase::Play => continue,
            Phase::Results => {
                let o = &run.outcomes[i];
                PhoneView::Result {
                    title: if let Some(c) = run.coop { format!("Rango {}", c.rank.label()) } else if o.place == 1 { "¡Has ganado!".into() } else { format!("Puesto {}", o.place) },
                    place: o.place,
                    text: o.detail.clone(),
                    buttons: match boss {
                        Some(b) if b != i => vec![],
                        _ if run.from_board => vec![Button::new("continue", "Continuar", UiAction::Continue).style("grande")],
                        _ => vec![Button::new("again", "Otra vez", UiAction::Again).style("verde"), Button::new("exit", "Salir", UiAction::ExitToMenu).style("gris")],
                    },
                }
            }
        };
        views.0[i] = Some(v);
    }
}

/// Lo que ve en su móvil quien anima desde la grada.
fn watching(id: MinigameId) -> PhoneView {
    PhoneView::Wait { title: id.info().title.into(), text: "¡Anima a los duelistas con tus reacciones!".into(), edit: false }
}

/// Vista de móvil habitual mientras se juega.
pub fn play_view(id: MinigameId, text: impl Into<String>, enabled: bool) -> PhoneView {
    let info = id.info();
    PhoneView::Play {
        title: info.title.into(),
        text: text.into(),
        button: info.button.into(),
        enabled,
        double: id == MinigameId::SeismicRing,
    }
}

/// Apunta una marca solo si la hizo una persona.
pub fn record(records: &mut Records, session: &Session, i: usize, id: MinigameId, value: f32) {
    if !session.players[i].cpu {
        records.mark(id, session.name(i), value);
    }
}

/// Colores vivos del fondo de un minijuego.
pub fn sky(kit: &mut Kit, root: Entity, bottom: Color, top: Color, gain: f32) {
    let e = kit.gradient_backdrop(Vec2::new(150.0, 70.0), &[(0.0, bottom), (0.42, bottom), (0.8, top), (1.0, top)], gain, Transform::from_xyz(0.0, 9.0, -45.0));
    kit.adopt(root, &[e]);
}

/// Encuadre frontal que deja ver una fila de anchura `width`.
pub fn front_camera(rig: &mut CameraRig, width: f32, min: f32, look: Vec3, lift: f32) {
    let fov = 0.6f32;
    let dist = (width / 2.0 / ((fov / 2.0).tan() * 16.0 / 9.0)).max(min);
    rig.cut_to(look + Vec3::new(0.0, lift, dist), look, fov);
}

pub fn accent(i: usize) -> Color {
    lighten(PLAYER_COLORS[i], 0.1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_share_ties() {
        assert_eq!(places(&[3.0, 1.0, 1.0, 9.0]), [3, 1, 1, 4]);
        assert_eq!(places(&[2, 2, 2]), [1, 1, 1]);
        assert_eq!(places::<f32>(&[]), Vec::<usize>::new());
        let o: Vec<Outcome> = [3, 1, 2].map(|place| Outcome { place, ..default() }).into();
        assert_eq!(ranking(&o), [1, 2, 0]);
    }

    #[test]
    fn coop_ranks_have_three_bars() {
        assert_eq!([31.0, 30.0, 20.0, 10.0, 9.0].map(|v| Rank::above(v, [30.0, 20.0, 10.0])), [Rank::A, Rank::A, Rank::B, Rank::C, Rank::D]);
        assert_eq!([20.0, 25.0, 40.0, 41.0].map(|v| Rank::below(v, [20.0, 30.0, 40.0])), [Rank::A, Rank::B, Rank::C, Rank::D]);
        let mut r = Run::new(MinigameId::CoopTiltMaze, false);
        for (rank, place, cleared) in [(Rank::A, 1, true), (Rank::C, 1, true), (Rank::D, 2, false)] {
            r.finish_coop(rank, 2, "x".into());
            assert_eq!((r.coop, r.outcomes.len(), r.outcomes[0].place), (Some(Coop { rank, cleared }), 2, place));
        }
    }

    #[test]
    fn countdown_says_three_two_one_go_in_2_6_seconds() {
        assert_eq!([0.0, 0.8, 0.9, 1.7, 1.8, 2.5, 2.61].map(beat), [0, 0, 1, 1, 2, 2, 3]);
        assert!((3.0 * BEAT - 2.6).abs() < 0.01);
    }

    #[test]
    fn a_run_starts_with_its_instructions() {
        let mut r = Run::new(MinigameId::Barrels, true);
        assert!(r.phase == Phase::Instructions && r.in_menu());
        r.enter(Phase::Play);
        assert!(!r.in_menu());
        for id in MinigameId::ALL {
            // Dos o tres frases, que quepan en el cartel.
            let i = id.info();
            let sentences = i.rules.split(['.', '!', '?']).filter(|s| s.trim().len() > 3).count();
            assert!((2..=4).contains(&sentences) && i.rules.chars().count() < 200, "{id:?}: {sentences}");
        }
    }

    #[test]
    fn every_game_has_its_own_name_and_pad() {
        let slugs: std::collections::HashSet<_> = MinigameId::ALL.iter().map(|m| m.slug()).collect();
        assert_eq!(slugs.len(), MinigameId::ALL.len());
        for id in MinigameId::ALL {
            let i = id.info();
            assert!(id.max_players() == if id.family() == Filter::Coop { 2 } else { MAX_PLAYERS });
            // Todo cabe en los recuadros de las instrucciones.
            assert!(i.how.chars().count() < 90 && i.pc.chars().count() < 100, "{id:?}");
            assert!(id.min_players() <= 2 && id.keyboard_seats() >= 1 && id.min_players() == if id.family() == Filter::Everyone { id.min_players() } else { 2 });
            // La cuenta atrás enseña el mando, pero aún no se puede usar.
            assert!(matches!(id.resting_view(), PhoneView::Play { enabled: false, .. } | PhoneView::Pad { enabled: false, .. }));
        }
        assert_eq!(MinigameId::SimonSays.mark().format(1.0), "1 ronda");
        assert_eq!(MinigameId::ButtonMash.mark().format(7.254), "7,25 s");
    }

    #[test]
    fn gauss_is_centered() {
        let n = 20_000;
        let v: Vec<f32> = (0..n).map(|_| gauss(5.0, 0.5)).collect();
        let mean = v.iter().sum::<f32>() / n as f32;
        let sd = (v.iter().map(|x| (x - mean).powi(2)).sum::<f32>() / n as f32).sqrt();
        assert!((mean - 5.0).abs() < 0.03 && (sd - 0.5).abs() < 0.03, "{mean} {sd}");
    }

    #[test]
    fn decimals_use_a_comma() {
        assert_eq!(decimal(3.149, 1), "3,1");
        assert_eq!(decimal(-0.5, 2), "-0,50");
    }
}
