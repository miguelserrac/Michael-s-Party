//! Marco común de los minijuegos.
//!
//! Fases: instrucciones → cuenta atrás → juego → resultados. Las instrucciones no se
//! cierran solas: esperan a que el anfitrión pulse «¡Comenzar!», en su móvil o en el PC.
//! Cada minijuego es un módulo con sus reglas puras (con pruebas) y un `plugin` que monta la escena al entrar en
//! `Screen::Minigame` y la mueve mientras `Run::phase == Play`. Al acabar llama a
//! `Run::finish` y el marco se ocupa del podio, los récords y la vuelta al tablero.

pub mod barrels;
pub mod mental_count;
pub mod seismic_ring;

use bevy::light::NotShadowCaster;
use bevy::prelude::*;

use crate::audio::{Sfx, sfx};
use crate::board::Board;
use crate::board::rules::Medal;
use crate::booth::Photos;
use crate::geo::*;
use crate::input::{KEYS, Press};
use crate::kit::Kit;
use crate::network::{Button, Buzz, Haptic, PhoneView, PhoneViews, host};
use crate::podium;
use crate::sky::{Look, Mood};
use crate::state::*;
use crate::storage::{Records, improve};
use crate::ui::nav::Spring;
use crate::ui::scenery::{CameraRig, SceneRoot};
use crate::ui::widgets::*;
use crate::ui::{Activate, UiAction, canvas};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum MinigameId {
    #[default]
    Barrels,
    MentalCount,
    SeismicRing,
}

pub struct Info {
    pub title: &'static str,
    /// Una frase para el catálogo.
    pub text: &'static str,
    /// Objetivo y reglas, en dos o tres frases.
    pub rules: &'static str,
    /// Cómo se maneja, en una frase.
    pub how: &'static str,
    /// Rótulo del botón del móvil.
    pub button: &'static str,
}

impl MinigameId {
    /// Mismo orden que en `catalog::MINIGAMES`.
    pub const ALL: [MinigameId; 3] = [MinigameId::Barrels, MinigameId::MentalCount, MinigameId::SeismicRing];

    pub fn info(self) -> Info {
        match self {
            MinigameId::Barrels => Info {
                title: "Barriles",
                text: "¡Te cae un barril encima! Frénalo lo más cerca posible de tu cabeza… sin que te aplaste.",
                rules: "Tu barril cae de golpe. Frénalo lo más cerca posible de tu cabeza, pero si te aplasta no puntúas. Son 3 rondas: cuanto más apures, más puntos.",
                how: "Pulsa una sola vez para frenar tu barril.",
                button: "¡PARA!",
            },
            MinigameId::MentalCount => Info {
                title: "Cuenta mental",
                text: "El reloj se esconde a los dos segundos. ¿Sabrás clavar el tiempo contando mentalmente?",
                rules: "Sale un tiempo objetivo y el reloj se pone en marcha, pero a los dos segundos lo tapan las nubes. Sigue contando de cabeza: gana quien más se acerque.",
                how: "Pulsa una sola vez cuando creas que se ha cumplido el tiempo.",
                button: "¡AHORA!",
            },
            MinigameId::SeismicRing => Info {
                title: "Ring sísmico",
                text: "Salta las ondas de los demás y lanza las tuyas con un buen salto bomba. ¡El último en pie gana!",
                rules: "Cada salto bomba lanza una onda por la lona. Salta las de los demás y derriba a tus rivales con las tuyas. Quien se queda en el suelo acaba en el agua: ¡gana el último en pie!",
                how: "Un toque para saltar. Otro toque en el aire: ¡salto bomba!",
                button: "¡SALTA!",
            },
        }
    }
}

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

/// Minijuego en curso.
#[derive(Resource, Default)]
pub struct Run {
    pub id: MinigameId,
    pub from_board: bool,
    pub phase: Phase,
    /// Segundos en la fase actual.
    pub t: f32,
    pub outcomes: Vec<Outcome>,
}

impl Run {
    pub fn new(id: MinigameId, from_board: bool) -> Self {
        Self { id, from_board, ..default() }
    }

    fn enter(&mut self, p: Phase) {
        self.phase = p;
        self.t = 0.0;
    }

    /// ¿Se manejan botones en pantalla en vez de jugar?
    pub fn in_menu(&self) -> bool {
        matches!(self.phase, Phase::Instructions | Phase::Results)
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

impl Plugin for MinigamePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Run>()
            .configure_sets(OnEnter(Screen::Minigame), MinigameSet::Setup.after(enter))
            .configure_sets(Update, MinigameSet::Play.after(advance).run_if(in_state(Screen::Minigame)))
            .add_systems(OnEnter(Screen::Minigame), enter)
            .add_systems(Update, (expire, bits))
            .add_systems(
                Update,
                ((instructions, advance).chain(), results.after(MinigameSet::Play), phones.after(results)).run_if(in_state(Screen::Minigame)),
            );
        barrels::plugin(app);
        mental_count::plugin(app);
        seismic_ring::plugin(app);
    }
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
            .with_children(|p| stroked(p, text, Stroke::title(if text.chars().count() > 12 { 78.0 } else { 130.0 }, color)));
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
    let mesh = kit.cached("bola", || {
        let mut g = Geo::new();
        g.ellipsoid_res(Vec3::ZERO, Vec3::ONE, Color::WHITE, 14, 9);
        g
    });
    let m = kit.materials.add(StandardMaterial { base_color: color, perceptual_roughness: 1.0, reflectance: 0.05, ..default() });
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

fn enter(mut commands: Commands, mut run: ResMut<Run>, old: Query<Entity, With<SceneRoot>>, mut mood: ResMut<Mood>) {
    old.iter().for_each(|e| commands.entity(e).despawn());
    *run = Run::new(run.id, run.from_board);
    mood.cut(if run.id == MinigameId::MentalCount { Look::MENU } else { Look::DAY });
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
            if session.automatic(&seats, i) { "CPU".into() } else if seats.0[i].online() { "Móvil".into() } else { format!("Tecla {}", KEYS[i].1) }
        })
        .collect();
    let key = format!("{:?}{}{how:?}", run.id, session.players.iter().map(|p| p.spec.name.as_str()).collect::<String>());
    if *drawn == key && !old.is_empty() {
        return;
    }
    let again = *drawn == key || old.is_empty();
    *drawn = key;
    old.iter().for_each(|e| commands.entity(e).despawn());
    let info = run.id.info();
    let n = session.len();
    let e = canvas(&mut commands, 10, |p| {
        let panel = |p: &mut Ui| {
            p.spawn(centered(at(0.0, 10.0, 894.0, 80.0))).with_children(|p| stroked(p, info.title, Stroke::title(60.0, PINK)));
            p.spawn(centered(at(40.0, 92.0, 814.0, 124.0))).with_children(|p| {
                p.spawn((Text::new(info.rules), font(27.0), TextColor(INK), TextLayout::new_with_justify(Justify::Center), Node { max_width: px(806.0), ..default() }));
            });
            for (x, head, text, color) in [(36.0, "Con el móvil", info.how, SKY), (457.0, "En el PC", "Lo mismo, con la tecla que sale en tu ficha. El jugador 1, con Espacio o un clic.", MINT)] {
                p.spawn((Node { border_radius: BorderRadius::all(px(20.0)), ..at(x, 226.0, 401.0, 128.0) }, BackgroundColor(alpha(color, 0.16)))).with_children(|p| {
                    p.spawn(centered(at(0.0, 8.0, 401.0, 34.0))).with_children(|p| label(p, head, 25.0, darken(color, 0.35)));
                    p.spawn(centered(at(16.0, 44.0, 369.0, 78.0))).with_children(|p| {
                        p.spawn((Text::new(text), font(21.0), TextColor(INK), TextLayout::new_with_justify(Justify::Center), Node { max_width: px(365.0), ..default() }));
                    });
                });
            }
        };
        let frame = [190.0, 30.0, 900.0, 374.0];
        if again {
            window(p, frame[0], frame[1], frame[2], frame[3], panel);
        } else {
            // El mismo cartel, sin volver a entrar.
            p.spawn((Node { border: UiRect::all(px(3.0)), border_radius: BorderRadius::all(px(32.0)), ..at(frame[0], frame[1], frame[2], frame[3]) }, vertical(hex(0xfff0f3), Color::WHITE), BorderColor::all(hex(0xcfc6cc)))).with_children(panel);
        }
        btn("¡Comenzar!", PINK, UiAction::Begin, at(480.0, 424.0, 320.0, 84.0)).size(40.0).round().spawn(p);
        // Quién juega y con qué.
        let w = (1180.0 / n as f32 - 10.0).min(180.0);
        p.spawn(Node { column_gap: px(10.0), ..centered(at(0.0, 566.0, 1280.0, 130.0)) }).with_children(|p| {
            for (i, pl) in session.players.iter().enumerate() {
                let bot = how[i] == "CPU";
                let face = photos.portrait(&pl.spec);
                p.spawn((
                    Node { width: px(w), height: px(126.0), flex_direction: FlexDirection::Column, border: UiRect::all(px(4.0)), border_radius: BorderRadius::all(px(18.0)), ..centered(Node::default()) },
                    BackgroundColor(alpha(Color::WHITE, 0.92)),
                    BorderColor::all(if bot { alpha(PLAYER_COLORS[i], 0.45) } else { PLAYER_COLORS[i] }),
                    soft_shadow(0.3),
                ))
                .with_children(|p| {
                    portrait(p, 60.0, PLAYER_COLORS[i], face);
                    label(p, pl.spec.name.clone(), (w * 1.5 / pl.spec.name.chars().count().max(7) as f32).min(21.0), INK);
                    label(p, how[i].clone(), 20.0, if bot { GREY } else { darken(PLAYER_COLORS[i], 0.2) });
                });
            }
        });
    });
    commands.entity(e).insert((RulesHud, DespawnOnExit(Screen::Minigame)));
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
) {
    let first = run.t == 0.0;
    run.t += time.delta_secs();
    let begin = actions.read().any(|a| matches!(a.0, UiAction::Begin | UiAction::Default));
    match run.phase {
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
    mut board: ResMut<Board>,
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
    if run.phase != Phase::Results {
        presses.clear();
        actions.clear();
        return;
    }
    if hud.is_empty() {
        mood.cut(Look::MENU);
        scene.iter().for_each(|e| kit.commands.entity(e).despawn());
        let root = scene_root(&mut kit);
        let order = ranking(&run.outcomes);
        podium::spawn(&mut kit, root, &session, &order, &mut rig);
        sfx(&mut kit.commands, Sfx::Fanfare);
        records.minigames_played += 1;
        for (i, o) in run.outcomes.iter().enumerate() {
            if o.place == 1 && !session.players[i].cpu {
                *records.minigame_wins.entry(session.name(i).to_string()).or_default() += 1;
            }
        }
        let rows = order
            .iter()
            .map(|&i| podium::Row {
                player: i,
                place: run.outcomes[i].place,
                detail: run.outcomes[i].detail.clone(),
                extra: if run.from_board { Medal::for_place(run.outcomes[i].place).label().into() } else { String::new() },
            })
            .collect::<Vec<_>>();
        let title = run.id.info().title;
        let e = canvas(&mut kit.commands, 10, |p| {
            podium::table(p, title, &rows, &session, &mut photos);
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
            board.minigame_done(&run.outcomes, lobby.movement());
            next.set(Screen::Board);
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
        if !seats.0[i].online() {
            continue;
        }
        let v = match run.phase {
            Phase::Instructions => PhoneView::Instructions {
                title: info.title.into(),
                text: info.rules.into(),
                how: info.how.into(),
                wait: match boss {
                    Some(b) if b != i => format!("Esperando a que {} pulse Comenzar…", session.players.get(b).map_or("el anfitrión", |p| &p.spec.name)),
                    _ => String::new(),
                },
                buttons: if boss == Some(i) { vec![Button::new("begin", "¡Comenzar!", UiAction::Begin).style("grande")] } else { vec![] },
            },
            Phase::Countdown => PhoneView::Play {
                title: info.title.into(),
                text: info.how.into(),
                button: info.button.into(),
                enabled: false,
                double: false,
            },
            // Durante el juego la escribe cada minijuego.
            Phase::Play => continue,
            Phase::Results => {
                let o = &run.outcomes[i];
                PhoneView::Result {
                    title: if o.place == 1 { "¡Has ganado!".into() } else { format!("Puesto {}", o.place) },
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
pub fn record(records: &mut Records, session: &Session, i: usize, pick: impl Fn(&mut Records) -> &mut Option<crate::storage::Best>, value: f32, lower: bool) {
    if !session.players[i].cpu {
        improve(pick(records), session.name(i), value, lower);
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
