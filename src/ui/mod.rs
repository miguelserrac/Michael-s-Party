//! Interfaz: acciones, flujo entre pantallas y redibujado.
//!
//! Cada pantalla es una función pura `datos -> nodos` (`screens.rs`, `overlays.rs`).
//! Cuando cambia algo que se muestra se vuelve a dibujar, y `morph.rs` lleva las diferencias a lo
//! que ya había: ni un panel se borra por un cambio de datos.

mod corner;
mod morph;
pub use morph::{Keyed, Tally};
pub mod nav;
mod overlays;
pub mod scenery;
mod screens;
pub mod studio;
pub mod widgets;
pub mod world;

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;

use crate::avatar::{AvatarLibrary, AvatarSpec, Field};
use crate::board::Board;
use crate::booth::Photos;
use crate::catalog::{Filter, Mode};
use crate::minigames::{MinigameId, Run};
use crate::modes::Party;
use crate::music::{Music, Settings};
use crate::network::NetInfo;
use crate::state::*;
use crate::storage::Records;
use studio::Studio;
use widgets::{CANVAS, Ui};

#[derive(Clone, Debug, PartialEq)]
pub enum UiAction {
    /// "Aceptar" sin ningún botón enfocado: lo natural de cada pantalla.
    Default,
    Back,
    Goto(Screen),
    Open(Overlay),
    CloseOverlay,
    AcceptGame(Game),
    /// Empezar ya, con la gente que hay y los últimos ajustes.
    Quick(Game),
    SetPlayers(usize),
    SeatAvatar(usize, String),
    EditFor(usize),
    SetDifficulty(Difficulty),
    SetMovement(Movement),
    SetSeries(usize),
    SetVoyage(Voyage),
    Start,
    NextNetwork,
    /// Conexión de los móviles: normal o cifrada, que es la que da acceso a sus sensores.
    SetSecure(bool),
    /// Tecla del mando que se dibuja en la tele para el jugador 1 cuando no tiene móvil.
    Pad(u8),
    PickFilter(Filter),
    /// Página siguiente o anterior de minijuegos o de marcas; da la vuelta.
    Page(i8),
    /// Un avatar al azar para un asiento.
    SeatRandom(usize),
    PickTime(u8),
    StudioPick(String),
    StudioStep(Field, i32),
    StudioSet(Field, u8),
    StudioRandom,
    StudioNew,
    StudioSave,
    StudioDelete,
    StudioName,
    /// Repetir el minijuego que acaba de terminar.
    Again,
    /// Continuar tras unos resultados.
    Continue,
    /// ¡Comenzar!: cerrar las instrucciones de un minijuego.
    Begin,
    /// Cambiar los papeles de un minijuego en sus instrucciones: solitario, equipos o duelistas.
    Recast,
    /// Volumen de todo: alto, medio o silencio.
    CycleVolume,
    /// Elegir la carpeta de música con el selector de Windows.
    PickMusicFolder,
    /// Escribir su ruta a mano; otra vez, aceptarla.
    TypeMusicFolder,
    RescanMusic,
    ForgetMusic,
    /// Bajar o subir un punto la música o los efectos.
    MusicVolume(i8),
    SfxVolume(i8),
    /// Vista aérea del tablero.
    ToggleIsle,
    ExitToMenu,
    /// Saltarse la transición entre el mapa y un minijuego.
    Skip,
}

#[derive(Message, Clone, Debug)]
pub struct Activate(pub UiAction);

/// Preferencias volátiles de la interfaz.
#[derive(Resource)]
pub struct UiPrefs {
    pub filter: Filter,
    pub page: usize,
    /// Tiempo disponible en Sugerencias: 0 poco, 1 normal, 2 mucho.
    pub time: u8,
}

impl Default for UiPrefs {
    fn default() -> Self {
        Self { filter: Filter::All, page: 0, time: 1 }
    }
}

/// Todo lo que atiende a los botones y redibuja la interfaz.
#[derive(SystemSet, Clone, Debug, PartialEq, Eq, Hash)]
pub struct UiFlow;

/// Raíz de la pantalla de menú que se está viendo.
#[derive(Component)]
pub struct ScreenRoot;

pub struct UiPlugin;

impl Plugin for UiPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<Activate>()
            .init_resource::<UiPrefs>()
            .init_resource::<nav::Focus>()
            .init_resource::<Studio>()
            .add_plugins(scenery::SceneryPlugin)
            .add_systems(
                Update,
                (
                    fit_canvas,
                    nav::assign_layers,
                    nav::navigate,
                    studio::typing,
                    flow,
                    pause_clock,
                    draw_screen,
                    draw_overlay,
                    corner::draw,
                    nav::glints,
                    nav::springs,
                    morph::glides,
                )
                    .chain()
                    .in_set(UiFlow),
            )
            .add_systems(PostUpdate, world::place_labels.after(scenery::camera).before(bevy::ui::UiSystems::Layout));
    }
}

fn fit_canvas(window: Single<&Window>, mut scale: ResMut<UiScale>) {
    let s = (window.width() / CANVAS.x).min(window.height() / CANVAS.y).max(0.1);
    if (scale.0 - s).abs() > 1e-4 {
        scale.0 = s;
    }
}

fn pause_clock(modal: Res<Modal>, screen: Res<State<Screen>>, mut time: ResMut<Time<Virtual>>) {
    let stop = screen.get().in_game() && modal.is_some();
    if stop != time.is_paused() {
        if stop { time.pause() } else { time.unpause() }
    }
}

/// Todo lo que las pantallas pueden mostrar.
#[derive(SystemParam)]
pub struct Data<'w> {
    pub lobby: Res<'w, Lobby>,
    pub seats: Res<'w, Seats>,
    pub library: Res<'w, AvatarLibrary>,
    pub records: Res<'w, Records>,
    pub net: Res<'w, NetInfo>,
    pub prefs: Res<'w, UiPrefs>,
    pub studio: Res<'w, Studio>,
    pub settings: Res<'w, Settings>,
    pub music: Res<'w, Music>,
    pub photos: Photos<'w>,
}

impl Data<'_> {
    fn changed(&self) -> bool {
        self.lobby.is_changed()
            || self.seats.is_changed()
            || self.library.is_changed()
            || self.records.is_changed()
            || self.net.is_changed()
            || self.prefs.is_changed()
            || self.studio.is_changed()
            || self.settings.is_changed()
    }
}

/// Lienzo 1280×720 centrado en la ventana.
pub fn canvas(commands: &mut Commands, z: i32, body: impl FnOnce(&mut Ui)) -> Entity {
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                ..default()
            },
            GlobalZIndex(z),
        ))
        .with_children(|p| {
            p.spawn(Node { width: px(CANVAS.x), height: px(CANVAS.y), flex_shrink: 0.0, ..default() })
                .with_children(body);
        })
        .id()
}

/// Cambia un dibujo por otro. Si enseñan lo mismo, el antiguo se retoca en su sitio; si no, se va
/// y el nuevo entra con su animación.
pub fn swap(commands: &mut Commands, old: impl Iterator<Item = Entity>, new: Entity, same: bool) {
    let mut keep = same;
    for e in old {
        if keep {
            morph::morph(commands, e, new);
            keep = false;
        } else {
            commands.entity(e).despawn();
        }
    }
}

fn draw_screen(
    mut commands: Commands,
    screen: Res<State<Screen>>,
    mut data: Data,
    old: Query<Entity, With<ScreenRoot>>,
    mut shown: Local<Option<Screen>>,
) {
    let s = *screen.get();
    let same = *shown == Some(s);
    if same && (s.in_game() || !data.changed()) {
        return;
    }
    *shown = Some(s);
    if s.in_game() {
        old.iter().for_each(|e| commands.entity(e).despawn());
        return;
    }
    let root = canvas(&mut commands, 0, |p| screens::draw(p, s, &mut data));
    commands.entity(root).insert(ScreenRoot);
    swap(&mut commands, old.iter(), root, same);
}

fn draw_overlay(
    mut commands: Commands,
    modal: Res<Modal>,
    screen: Res<State<Screen>>,
    mut data: Data,
    mut images: Local<Option<(String, Handle<Image>)>>,
    old: Query<Entity, With<nav::ModalRoot>>,
    mut extra: ResMut<nav::Focus>,
    mut shown: Local<Option<std::mem::Discriminant<Overlay>>>,
) {
    // El estado de la carpeta cambia solo mientras se busca en ella.
    let music = matches!(modal.0, Some(Overlay::Music)) && data.music.is_changed();
    if !modal.is_changed() && !data.changed() && !music {
        return;
    }
    let kind = modal.0.as_ref().map(std::mem::discriminant);
    let same = *shown == kind;
    if !same {
        extra.action = None;
    }
    *shown = kind;
    let Some(o) = modal.0 else {
        old.iter().for_each(|e| commands.entity(e).despawn());
        return;
    };
    let qr = data.net.url().map(|url| match &*images {
        Some((u, h)) if *u == url => h.clone(),
        _ => {
            let h = data.photos.add_image(overlays::qr_image(&url));
            *images = Some((url, h.clone()));
            h
        }
    });
    let root = overlays::draw(&mut commands, o, screen.get().in_game(), qr, &mut data);
    swap(&mut commands, old.iter(), root, same);
}

#[derive(SystemParam)]
struct Flow<'w> {
    screen: Res<'w, State<Screen>>,
    next: ResMut<'w, NextState<Screen>>,
    modal: ResMut<'w, Modal>,
    lobby: ResMut<'w, Lobby>,
    seats: ResMut<'w, Seats>,
    session: ResMut<'w, Session>,
    library: ResMut<'w, AvatarLibrary>,
    net: ResMut<'w, NetInfo>,
    prefs: ResMut<'w, UiPrefs>,
    studio: ResMut<'w, Studio>,
    focus: ResMut<'w, nav::Focus>,
    run: ResMut<'w, Run>,
    board: ResMut<'w, Board>,
    party: ResMut<'w, Party>,
    settings: ResMut<'w, Settings>,
    records: Res<'w, Records>,
}

impl Flow<'_> {
    fn go(&mut self, s: Screen) {
        self.modal.0 = None;
        self.focus.action = None;
        self.next.set(s);
    }

    /// Cierra la ventana. En partida, el QR y la música vuelven a la pausa desde la que se
    /// abrieron.
    fn close(&mut self) {
        if self.modal.0 == Some(Overlay::MusicPrompt) {
            self.settings.music_prompt_shown = true;
        }
        let paused = self.screen.get().in_game() && matches!(self.modal.0, Some(Overlay::Qr | Overlay::Music));
        self.modal.0 = paused.then_some(Overlay::Pause);
    }

    fn fit(&mut self) {
        Lobby::fit(&mut self.lobby.reborrow(), &mut self.seats.reborrow());
    }

    /// Se ha elegido a qué jugar: es una partida nueva y las CPU se reparten otra vez.
    fn deal(&mut self) {
        let last = self.lobby.players;
        self.fit();
        self.seats.deal(&self.library, last, &mut rand::rng());
        self.lobby.luck = rand::random();
    }

    /// Avatar elegido a mano. El de una CPU se queda para las siguientes partidas; el de quien
    /// juega con el móvil es suyo, no del asiento.
    fn dress(&mut self, i: usize, a: AvatarSpec) {
        let seat = &mut self.seats.0[i];
        seat.picked = !seat.online();
        seat.spec = a;
    }

    fn origin(&self) -> Screen {
        match self.lobby.game {
            Game::Mode(m) if Mode::HOME.contains(&m) => Screen::HomeParty,
            Game::Mode(_) => Screen::MainMenu,
            Game::Minigame(_) => Screen::MinigameSelect,
        }
    }

    fn back(&mut self) {
        let s = *self.screen.get();
        if self.modal.is_some() {
            self.close();
            return;
        }
        match s {
            Screen::Title => {}
            Screen::MainMenu => self.go(Screen::Title),
            Screen::HomeParty | Screen::MinigameSelect | Screen::Tips | Screen::Records => self.go(Screen::MainMenu),
            Screen::Studio => {
                let to = if self.studio.seat.is_some() { Screen::Avatars } else { Screen::MainMenu };
                self.go(to);
            }
            Screen::Players => {
                let to = self.origin();
                self.go(to);
            }
            // Con un solo total posible no hay nada que elegir en la primera pantalla.
            Screen::Avatars => {
                let to = if self.lobby.game.max_players() == 2 { self.origin() } else { Screen::Players };
                self.go(to);
            }
            Screen::Config => self.go(Screen::Avatars),
            Screen::Board | Screen::Party | Screen::Minigame | Screen::Ceremony => self.modal.0 = Some(Overlay::Pause),
        }
    }
}

fn flow(mut events: MessageReader<Activate>, mut f: Flow) {
    // En cuanto llega la segunda persona, el aviso de que faltaba se va solo.
    if f.modal.0 == Some(Overlay::NeedTwo) && (2..=f.seats.humans()).contains(&f.lobby.game.min_humans()) {
        f.modal.0 = None;
    }
    for Activate(action) in events.read() {
        let screen = *f.screen.get();
        match action.clone() {
            UiAction::Default => match (screen, f.modal.0) {
                (_, Some(Overlay::Detail(g))) => accept(&mut f, g),
                (_, Some(_)) => f.close(),
                (Screen::Title, _) => f.go(Screen::MainMenu),
                (Screen::Players, _) => f.go(Screen::Avatars),
                (Screen::Avatars, _) if !f.lobby.game.has_settings() => start(&mut f),
                (Screen::Avatars, _) => f.go(Screen::Config),
                (Screen::Config, _) => start(&mut f),
                (s, _) if !s.in_game() => f.focus.first = true,
                _ => {}
            },
            UiAction::Back => f.back(),
            UiAction::Goto(Screen::Studio) => {
                let first = f.library.avatars[0].clone();
                *f.studio = Studio { draft: first, seat: None, ..default() };
                f.go(Screen::Studio);
            }
            UiAction::Goto(Screen::Config) if !f.lobby.game.has_settings() => start(&mut f),
            UiAction::Goto(s) => f.go(s),
            UiAction::Open(o) => f.modal.0 = Some(o),
            UiAction::CloseOverlay => f.close(),
            UiAction::AcceptGame(g) => accept(&mut f, g),
            UiAction::Quick(g) => {
                f.lobby.game = g;
                f.deal();
                start(&mut f);
            }
            UiAction::SetPlayers(n) => {
                // Nunca menos que la gente que hay: `fit` sube el total si hace falta.
                f.lobby.players = n;
                f.fit();
                f.go(Screen::Avatars);
            }
            UiAction::SeatAvatar(i, id) => {
                if let Some(a) = f.library.avatars.iter().find(|a| a.id == id).cloned() {
                    f.dress(i, a);
                }
                f.modal.0 = None;
            }
            UiAction::SeatRandom(i) => {
                f.seats.surprise(i, &f.library, &mut rand::rng());
                f.modal.0 = None;
            }
            UiAction::EditFor(i) => {
                *f.studio = Studio { draft: fresh(&f.seats.0[i].spec), seat: Some(i), ..default() };
                f.go(Screen::Studio);
            }
            UiAction::SetDifficulty(d) => f.lobby.difficulty = d,
            UiAction::SetMovement(m) => f.lobby.movement = Some(m),
            UiAction::SetSeries(n) => f.lobby.series = n,
            UiAction::SetVoyage(v) => {
                if v != Voyage::TimeTrial || f.records.boat_expert {
                    f.lobby.voyage = v;
                }
            }
            UiAction::Start => start(&mut f),
            UiAction::NextNetwork => {
                f.net.selected = (f.net.selected + 1) % f.net.ips.len().max(1);
            }
            UiAction::SetSecure(on) => f.net.secure = on,
            UiAction::PickFilter(c) => {
                f.prefs.filter = c;
                f.prefs.page = 0;
            }
            UiAction::Page(d) => {
                let n = screens::pages(*f.screen.get(), f.prefs.filter) as i32;
                f.prefs.page = (f.prefs.page as i32 + d as i32).rem_euclid(n) as usize;
            }
            UiAction::PickTime(t) => f.prefs.time = t,
            UiAction::StudioPick(id) => {
                if let Some(a) = f.library.avatars.iter().find(|a| a.id == id).cloned() {
                    f.studio.draft = a;
                    f.studio.naming = false;
                }
            }
            UiAction::StudioStep(field, d) => f.studio.draft.step(field, d),
            UiAction::StudioSet(field, v) => f.studio.draft.set(field, v),
            UiAction::StudioRandom => {
                let (id, name) = (f.studio.draft.id.clone(), f.studio.draft.name.clone());
                f.studio.draft = AvatarSpec { id, name, ..AvatarSpec::random(&mut rand::rng()) };
            }
            UiAction::StudioNew => {
                f.studio.draft = fresh(&AvatarSpec { name: "Nuevo".into(), ..AvatarSpec::random(&mut rand::rng()) });
                f.studio.naming = true;
            }
            UiAction::StudioName => f.studio.naming = !f.studio.naming,
            UiAction::StudioSave => {
                f.studio.naming = false;
                f.studio.draft.sanitize();
                let a = f.studio.draft.clone();
                if f.library.upsert(a.clone()) {
                    // Quien ya lo llevaba puesto estrena los cambios.
                    f.seats.0.iter_mut().filter(|s| s.spec.id == a.id).for_each(|s| s.spec = a.clone());
                    f.studio.message = "¡Guardado!";
                    if let Some(i) = f.studio.seat {
                        f.dress(i, a);
                        f.go(Screen::Avatars);
                    }
                } else {
                    f.studio.message = "No caben más avatares: borra alguno";
                }
            }
            UiAction::StudioDelete => {
                let id = f.studio.draft.id.clone();
                if f.library.avatars.len() > 1 && !id.starts_with("pre-") {
                    f.library.avatars.retain(|a| a.id != id);
                    f.studio.draft = f.library.avatars[0].clone();
                    f.studio.message = "Avatar borrado";
                }
            }
            UiAction::CycleVolume => f.settings.sound = f.settings.sound.next(),
            UiAction::ExitToMenu => {
                let to = f.origin();
                f.go(to);
            }
            // Los atienden la música, el tablero, los minijuegos y la ceremonia.
            UiAction::PickMusicFolder | UiAction::TypeMusicFolder | UiAction::RescanMusic | UiAction::ForgetMusic | UiAction::MusicVolume(_) | UiAction::SfxVolume(_) => {}
            UiAction::Again | UiAction::Continue | UiAction::Begin | UiAction::Recast | UiAction::ToggleIsle | UiAction::Pad(_) | UiAction::Skip => {}
        }
    }
}

/// Copia de un avatar con identidad nueva.
fn fresh(base: &AvatarSpec) -> AvatarSpec {
    AvatarSpec { id: format!("pc-{:08x}", rand::random::<u32>()), ..base.clone() }
}

fn accept(f: &mut Flow, game: Game) {
    if let Game::Mode(m) = game
        && !m.info().playable
    {
        f.modal.0 = Some(Overlay::Soon);
        return;
    }
    f.lobby.game = game;
    f.deal();
    f.go(if game.max_players() == 2 { Screen::Avatars } else { Screen::Players });
}

fn start(f: &mut Flow) {
    f.fit();
    if f.seats.humans() < f.lobby.game.min_humans() {
        f.modal.0 = Some(Overlay::NeedTwo);
        return;
    }
    *f.session = Session::start(&f.lobby, &f.seats);
    match f.lobby.game {
        Game::Mode(Mode::Island) => {
            *f.board = Board::new(f.session.len());
            f.party.finale = None;
            f.go(Screen::Board);
        }
        Game::Mode(m) => {
            *f.party = Party::new(m, f.lobby.luck);
            f.go(Screen::Party);
        }
        Game::Minigame(id) => {
            *f.run = Run { luck: f.lobby.luck, ..Run::new(id, false) };
            f.go(Screen::Minigame);
        }
    }
}

/// Juego recomendado por Michael según gente y tiempo.
pub fn suggestion(players: usize, time: u8) -> (Game, &'static str) {
    match (time, players) {
        (0, 1) => (Game::Minigame(MinigameId::MentalCount), "Un ratito para ti: a ver qué tal va tu reloj interior."),
        (0, 2..=4) => (Game::Minigame(MinigameId::Barrels), "Rápido, tenso y con barriles. ¡Una partidita y a cenar!"),
        (0, _) => (Game::Minigame(MinigameId::SeismicRing), "¡Cuantos más, mejor! El ring se pone de lo más animado."),
        (1, 1..=2) => (Game::Minigame(MinigameId::SeismicRing), "Unas rondas en el ring calientan cualquier tarde."),
        (1, _) => (Game::Mode(Mode::Island), "Isla Aventura en paralelo rápido: todos tiráis a la vez y vuela."),
        _ => (Game::Mode(Mode::Island), "Con tiempo por delante, nada como coronar la cima de la isla."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suggestions_are_always_playable() {
        for players in 1..=8 {
            for time in 0..3 {
                if let (Game::Mode(m), _) = suggestion(players, time) {
                    assert!(m.info().playable);
                }
            }
        }
    }

    /// Recorre el flujo completo portada → menú → sala → partida, y vuelta.
    #[test]
    fn menu_flow_reaches_the_game() {
        let mut app = App::new();
        let library = AvatarLibrary::default();
        app.add_plugins((MinimalPlugins, bevy::state::app::StatesPlugin))
            .init_state::<Screen>()
            .insert_resource(Seats::new(&library))
            .insert_resource(library)
            .init_resource::<Lobby>()
            .init_resource::<Session>()
            .init_resource::<Modal>()
            .init_resource::<NetInfo>()
            .init_resource::<UiPrefs>()
            .init_resource::<Studio>()
            .init_resource::<nav::Focus>()
            .init_resource::<Run>()
            .init_resource::<Board>()
            .init_resource::<Party>()
            .init_resource::<Settings>()
            .init_resource::<Records>()
            .add_message::<Activate>()
            .add_systems(Update, flow);
        let mut go = |a: UiAction, expected: Screen| {
            app.world_mut().write_message(Activate(a.clone()));
            app.update();
            app.update();
            assert_eq!(*app.world().resource::<State<Screen>>().get(), expected, "{a:?}");
        };
        let island = Game::Mode(Mode::Island);
        go(UiAction::Default, Screen::MainMenu);
        go(UiAction::Default, Screen::MainMenu); // solo enfoca
        go(UiAction::AcceptGame(Game::Mode(Mode::OddPets)), Screen::MainMenu); // próximamente
        go(UiAction::Back, Screen::MainMenu); // cierra el aviso
        // En pareja no se elige cuántos sois, y el test pide dos personas de verdad.
        go(UiAction::AcceptGame(Game::Mode(Mode::Friendship)), Screen::Avatars);
        go(UiAction::Default, Screen::Avatars); // falta alguien
        go(UiAction::Back, Screen::Avatars); // cierra el aviso
        go(UiAction::Back, Screen::MainMenu);
        go(UiAction::AcceptGame(Game::Mode(Mode::Pairs)), Screen::Avatars);
        go(UiAction::Default, Screen::Config);
        go(UiAction::Start, Screen::Party);
        go(UiAction::ExitToMenu, Screen::MainMenu);
        // Un minijuego, en dos toques.
        go(UiAction::Goto(Screen::MinigameSelect), Screen::MinigameSelect);
        let barrels = Game::Minigame(MinigameId::Barrels);
        go(UiAction::Open(Overlay::Detail(barrels)), Screen::MinigameSelect);
        go(UiAction::Quick(barrels), Screen::Minigame);
        go(UiAction::ExitToMenu, Screen::MinigameSelect);
        go(UiAction::Goto(Screen::MainMenu), Screen::MainMenu);
        go(UiAction::Open(Overlay::Detail(island)), Screen::MainMenu);
        go(UiAction::Default, Screen::Players);
        go(UiAction::SetPlayers(3), Screen::Avatars);
        go(UiAction::EditFor(1), Screen::Studio);
        go(UiAction::StudioSave, Screen::Avatars);
        go(UiAction::Default, Screen::Config);
        go(UiAction::Back, Screen::Avatars);
        go(UiAction::Default, Screen::Config);
        go(UiAction::Start, Screen::Board);
        go(UiAction::Back, Screen::Board); // pausa
        go(UiAction::Open(Overlay::Qr), Screen::Board);
        go(UiAction::CloseOverlay, Screen::Board); // vuelve a la pausa
        go(UiAction::CycleVolume, Screen::Board);
        go(UiAction::ExitToMenu, Screen::MainMenu);
        assert_eq!(app.world().resource::<Session>().len(), 3);
        assert_eq!(app.world().resource::<AvatarLibrary>().avatars.len(), 17);
    }
}
