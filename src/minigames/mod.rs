//! Marco común de los minijuegos.
//!
//! Fases: reglas → cuenta atrás → juego → resultados. Cada minijuego es un módulo con
//! sus reglas puras (con pruebas) y un `plugin` que monta la escena al entrar en
//! `Screen::Minigame` y la mueve mientras `Run::phase == Play`. Al acabar llama a
//! `Run::finish` y el marco se ocupa del podio, los récords y la vuelta al tablero.

pub mod barrels;
pub mod mental_count;
pub mod seismic_ring;

use bevy::prelude::*;

use crate::board::Board;
use crate::board::rules::Bonus;
use crate::booth::Photos;
use crate::geo::*;
use crate::input::{KEYS, Press};
use crate::kit::Kit;
use crate::network::{PhoneView, PhoneViews, host};
use crate::podium;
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
    pub text: &'static str,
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
                how: "Pulsa una vez para frenar tu barril. Son 3 rondas: cuanto más apures, más puntos.",
                button: "¡PARA!",
            },
            MinigameId::MentalCount => Info {
                title: "Cuenta mental",
                text: "El reloj se esconde a los dos segundos. ¿Sabrás clavar el tiempo contando mentalmente?",
                how: "Pulsa cuando creas que se ha cumplido el tiempo objetivo. Gana quien más se acerque.",
                button: "¡AHORA!",
            },
            MinigameId::SeismicRing => Info {
                title: "Ring sísmico",
                text: "Salta las ondas de los demás y lanza las tuyas con un buen salto bomba. ¡El último en pie gana!",
                how: "Un toque: saltar. Otro toque en el aire: salto bomba, que lanza una onda. ¡No dejes que te alcancen!",
                button: "¡SALTA!",
            },
        }
    }
}

/// Segundos de espera a que todos estén listos.
const READY_LIMIT: f32 = 30.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Phase {
    #[default]
    Rules,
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
    ready: [bool; MAX_PLAYERS],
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
struct ReadyBadge(usize);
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
            .add_systems(Update, expire)
            .add_systems(
                Update,
                (advance, results.after(MinigameSet::Play), phones.after(results)).run_if(in_state(Screen::Minigame)),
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

fn enter(
    mut commands: Commands,
    mut run: ResMut<Run>,
    session: Res<Session>,
    seats: Res<Seats>,
    old: Query<Entity, With<SceneRoot>>,
    mut photos: Photos,
) {
    old.iter().for_each(|e| commands.entity(e).despawn());
    *run = Run::new(run.id, run.from_board);
    let info = run.id.info();
    let e = canvas(&mut commands, 10, |p| {
        window(p, 190.0, 40.0, 900.0, 200.0, |p| {
            p.spawn(centered(at(0.0, 10.0, 894.0, 72.0))).with_children(|p| stroked(p, info.title, Stroke::title(50.0, PINK)));
            p.spawn(centered(at(40.0, 84.0, 814.0, 104.0))).with_children(|p| {
                p.spawn((Text::new(info.how), font(26.0), TextColor(INK), TextLayout::new_with_justify(Justify::Center), Node { max_width: px(800.0), ..default() }));
            });
        });
        // Quién juega, con qué y si ya está listo.
        let n = session.len();
        let w = (1180.0 / n as f32 - 10.0).min(180.0);
        p.spawn(Node { column_gap: px(10.0), ..centered(at(0.0, 560.0, 1280.0, 130.0)) }).with_children(|p| {
            for (i, pl) in session.players.iter().enumerate() {
                let how = if pl.cpu { "CPU".into() } else if seats.0[i].online() { "Móvil".into() } else { format!("Tecla {}", KEYS[i].1) };
                let face = photos.portrait(&pl.spec);
                p.spawn((
                    Node { width: px(w), height: px(126.0), flex_direction: FlexDirection::Column, border: UiRect::all(px(4.0)), border_radius: BorderRadius::all(px(18.0)), ..centered(Node::default()) },
                    BackgroundColor(alpha(Color::WHITE, 0.92)),
                    BorderColor::all(if pl.cpu { alpha(PLAYER_COLORS[i], 0.45) } else { PLAYER_COLORS[i] }),
                    soft_shadow(0.3),
                    Spring::default(),
                ))
                .with_children(|p| {
                    portrait(p, 60.0, PLAYER_COLORS[i], face);
                    label(p, pl.spec.name.clone(), (w * 1.5 / pl.spec.name.chars().count().max(7) as f32).min(20.0), INK);
                    label(p, how, 15.0, GREY);
                    p.spawn((at(w - 40.0, -10.0, 34.0, 34.0), ReadyBadge(i), if pl.cpu { Visibility::Inherited } else { Visibility::Hidden }))
                        .with_children(|p| check(p, 0.0, 0.0, 34.0));
                });
            }
        });
        p.spawn((
            Node { border_radius: BorderRadius::MAX, ..centered(at(290.0, 252.0, 700.0, 44.0)) },
            BackgroundColor(alpha(PLUM, 0.82)),
        ))
        .with_children(|p| label(p, "Pulsad vuestro botón cuando estéis listos (Intro para empezar ya)", 21.0, Color::WHITE));
    });
    commands.entity(e).insert((RulesHud, DespawnOnExit(Screen::Minigame)));
}

fn advance(
    mut commands: Commands,
    time: Res<Time>,
    mut run: ResMut<Run>,
    session: Res<Session>,
    seats: Res<Seats>,
    mut presses: MessageReader<Press>,
    mut actions: MessageReader<Activate>,
    rules: Query<Entity, With<RulesHud>>,
    mut badges: Query<(&ReadyBadge, &mut Visibility)>,
    mut said: Local<u32>,
) {
    run.t += time.delta_secs();
    match run.phase {
        Phase::Rules => {
            for Press(i) in presses.read() {
                if *i < session.len() {
                    run.ready[*i] = true;
                }
            }
            for (b, mut v) in &mut badges {
                if run.ready[b.0] {
                    v.set_if_neq(Visibility::Inherited);
                }
            }
            let forced = actions.read().any(|a| a.0 == UiAction::Default);
            let all = (0..session.len()).all(|i| run.ready[i] || session.automatic(&seats, i));
            // Un respiro mínimo para leer y que las pulsaciones del menú no cuenten.
            // Y quien se ha ido a por palomitas no bloquea a los demás.
            if (forced && run.t > 0.4) || (all && run.t > 1.2) || run.t > READY_LIMIT {
                rules.iter().for_each(|e| commands.entity(e).despawn());
                *said = 0;
                run.enter(Phase::Countdown);
            }
        }
        Phase::Countdown => {
            let step = (run.t / 0.8) as u32 + 1;
            if step != *said {
                *said = step;
                match step {
                    1..=3 => shout(&mut commands, &(4 - step).to_string(), PLAYER_COLORS[step as usize % 4], 0.75),
                    _ => {
                        shout(&mut commands, "¡Ya!", PINK, 0.8);
                        run.enter(Phase::Play);
                    }
                }
            }
        }
        Phase::Play | Phase::Results => {}
    }
    if run.phase != Phase::Rules {
        presses.clear();
        actions.clear();
    }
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
        scene.iter().for_each(|e| kit.commands.entity(e).despawn());
        let root = scene_root(&mut kit);
        let order = ranking(&run.outcomes);
        podium::spawn(&mut kit, root, &session, &order, &mut rig);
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
                extra: if run.from_board { Bonus::for_place(run.outcomes[i].place).label().into() } else { String::new() },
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
    // Un segundo de gracia: nadie quiere saltarse el podio por una pulsación tardía.
    let live = run.t > 1.0;
    let pressed = presses.read().any(|p| p.0 == 0);
    let mut again = false;
    let mut go_on = pressed;
    for a in actions.read() {
        again |= a.0 == UiAction::Again;
        go_on |= matches!(a.0, UiAction::Continue | UiAction::Default);
    }
    if run.from_board {
        if live && (go_on || run.t > 14.0) {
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
            Phase::Rules => PhoneView::Play {
                title: info.title.into(),
                text: if run.ready[i] { "Esperando al resto…".into() } else { info.how.into() },
                button: if run.ready[i] { "¡Bien!".into() } else { "¡LISTO!".into() },
                enabled: !run.ready[i],
                double: false,
            },
            Phase::Countdown => PhoneView::Play {
                title: info.title.into(),
                text: "¡Atención a la pantalla!".into(),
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
                    host: boss == Some(i),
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
pub fn sky(kit: &mut Kit, root: Entity, bottom: Color, top: Color) {
    let e = kit.gradient_backdrop(Vec2::new(150.0, 70.0), &[(0.0, bottom), (0.42, bottom), (0.8, top), (1.0, top)], Transform::from_xyz(0.0, 9.0, -45.0));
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
