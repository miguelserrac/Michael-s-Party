//! Banda sonora de una carpeta de cada cual. El juego no trae ninguna canción: busca en esa
//! carpeta archivos que empiecen por un número de tres cifras («005 - Lo que sea.mp3») y, según
//! la pantalla, pone el que toca. Sin carpeta, sin alguna pista o sin tarjeta de sonido no pasa
//! nada: hay silencio y los efectos de `audio.rs` siguen igual.
//!
//! Los archivos se leen aquí con `std::fs`, en un hilo aparte: el `AssetServer` de Bevy solo sabe
//! mirar en su propia carpeta.

use std::collections::BTreeMap;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use bevy::audio::{AddAudioSource, Volume as Gain};
use bevy::input::ButtonState;
use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::prelude::*;
use crossbeam_channel::{Receiver, Sender, unbounded};
use serde::{Deserialize, Serialize};

use crate::audio::Volume;
use crate::board::Board;
use crate::deck::{FADE, Remote, Track};
use crate::input::Typing;
use crate::minigames::{MinigameId, Phase, Run};
use crate::modes::Party;
use crate::state::*;
use crate::ui::{Activate, UiAction};

/// La canción de la isla guarda sus diez primeros segundos para la presentación de una partida
/// nueva. Después, siempre se entra y se repite a partir de aquí.
pub const ISLAND_LOOP: f32 = 10.0;
/// Límites del escaneo, por si alguien elige el disco entero.
const DEPTH: usize = 6;
const MAX_FILES: usize = 20_000;
const FORMATS: [&str; 4] = ["mp3", "ogg", "wav", "flac"];

/// Ajustes de sonido, en `settings.json`.
#[derive(Resource, Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Carpeta elegida. Vacía: no se quiere música, aunque haya una carpeta `music` a mano.
    pub music_folder: Option<String>,
    /// Ya se ha preguntado la primera vez.
    pub music_prompt_shown: bool,
    pub music_volume: f32,
    pub sfx_volume: f32,
    /// El botón de la esquina, que vale para todo.
    pub sound: Volume,
}

impl Default for Settings {
    fn default() -> Self {
        Self { music_folder: None, music_prompt_shown: false, music_volume: 0.65, sfx_volume: 0.85, sound: Volume::High }
    }
}

impl Settings {
    /// Lee `settings.json`, también el de versiones anteriores, que solo guardaba el volumen.
    pub fn parse(text: &str) -> Result<Self, serde_json::Error> {
        let mut s = match serde_json::from_str::<Volume>(text) {
            Ok(sound) => Settings { sound, ..default() },
            Err(_) => serde_json::from_str::<Settings>(text)?,
        };
        let d = Settings::default();
        let clean = |v: f32, or: f32| if v.is_finite() { v.clamp(0.0, 1.0) } else { or };
        (s.music_volume, s.sfx_volume) = (clean(s.music_volume, d.music_volume), clean(s.sfx_volume, d.sfx_volume));
        Ok(s)
    }

    pub fn music_gain(&self) -> f32 {
        self.sound.gain() * self.music_volume
    }

    pub fn sfx_gain(&self) -> f32 {
        self.sound.gain() * self.sfx_volume
    }

    /// Carpeta que se usa: la elegida o, si no se ha tocado nada, la que haya junto al ejecutable.
    fn folder(&self, home: Option<&Path>) -> Option<PathBuf> {
        match &self.music_folder {
            Some(f) if f.trim().is_empty() => None,
            Some(f) => Some(PathBuf::from(f)),
            None => home.map(|h| h.join("music")).filter(|p| p.is_dir()),
        }
    }
}

/// Un paso de los botones «−» y «+».
pub fn step(volume: f32, by: i8) -> f32 {
    ((volume * 20.0).round() + 2.0 * by as f32).clamp(0.0, 20.0) / 20.0
}

// ---------------------------------------------------------------- Qué suena en cada momento

/// Pista: número y, si dos canciones lo comparten, una palabra de su nombre.
type Song = (u16, &'static str);

/// Lista fija de temas, por orden de preferencia.
macro_rules! songs {
    ($($s:expr),+) => {{
        const LIST: &[Song] = &[$($s),+];
        LIST
    }};
}

const fn n(number: u16) -> Song {
    (number, "")
}
const RAM: Song = (43, "ram");
const FEATHERED: Song = (43, "feathered");

/// Momentos del juego con música propia.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cue {
    Title,
    Menu,
    Tips,
    Records,
    MinigameSelect,
    Island,
    /// Volcán en erupción.
    Volcano,
    /// Alguien está a punto de coronar la cima.
    Summit,
    IslandWinner,
    Rules,
    Minigame(MinigameId),
    MinigameWinner,
    /// No ha ganado ninguna persona.
    TooBad,
    /// Los otros modos de fiesta.
    Mode(Tune),
}

/// Canciones de los demás modos. Las de los que aún no existen ya tienen su sitio.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tune {
    WorldTour,
    WorldTourOvertime,
    /// Alguien estrena foto.
    Photo,
    ColorTrio,
    /// A alguien le falta uno para cerrar la serie.
    ColorTrioClose,
    LuckyWheel,
    BankBattle,
    WheelResults,
    /// Premios de la rueda, del más modesto al más gordo.
    Prize(u8),
    Bingo,
    /// Test de la amistad: presentación, preguntas y nota (de 0 a 100).
    Friendship,
    FriendshipQuiz,
    FriendshipResult(u8),
    /// Barco balancín: 0 a 2, los niveles; 3, la contrarreloj.
    Boat(u8),
    BoatWon,
    BoatSunk,
    Pairs,
    /// Solo quedan tres parejas.
    PairsLast,
    PairsResult,
    #[allow(dead_code)]
    HomeParty,
}

impl Cue {
    /// Pistas que valen, de mejor a peor: suena la primera que esté en la carpeta.
    pub fn songs(self) -> &'static [Song] {
        match self {
            Cue::Title => songs![n(1)],
            Cue::Menu => songs![n(2)],
            Cue::Tips => songs![n(3), n(2)],
            Cue::Records => songs![n(4), n(2)],
            Cue::Island => songs![n(5)],
            Cue::Volcano => songs![n(6), n(5)],
            Cue::Summit => songs![n(7), n(5)],
            Cue::IslandWinner => songs![n(8), n(75), n(76)],
            Cue::MinigameSelect => songs![n(34), n(2)],
            Cue::Rules => songs![n(37)],
            Cue::MinigameWinner => songs![n(73), n(72)],
            Cue::TooBad => songs![n(74), n(72)],
            Cue::Minigame(id) => minigame_songs(id),
            Cue::Mode(t) => match t {
                Tune::WorldTour => songs![n(9), n(10)],
                Tune::WorldTourOvertime => songs![n(10), n(9)],
                Tune::Photo => songs![n(77), n(9), n(10)],
                Tune::ColorTrio => songs![n(11), n(12)],
                Tune::ColorTrioClose => songs![n(12), n(11)],
                Tune::LuckyWheel => songs![n(13), n(14)],
                Tune::BankBattle => songs![n(14), n(13)],
                Tune::WheelResults => songs![n(15), n(13)],
                Tune::Prize(0) => songs![n(78), n(13)],
                Tune::Prize(1) => songs![n(79), n(78), n(13)],
                Tune::Prize(_) => songs![n(80), n(79), n(13)],
                Tune::Bingo => songs![n(16)],
                Tune::Friendship => songs![n(17), n(18)],
                Tune::FriendshipQuiz => songs![n(18), n(17)],
                Tune::FriendshipResult(90..) => songs![n(83), n(98), n(19)],
                Tune::FriendshipResult(60..) => songs![n(82), n(19)],
                Tune::FriendshipResult(_) => songs![n(81), n(19)],
                Tune::Boat(0) => songs![n(20), n(21)],
                Tune::Boat(1) => songs![n(21), n(20)],
                Tune::Boat(2) => songs![n(22), n(21)],
                Tune::Boat(_) => songs![n(87), n(22)],
                Tune::BoatWon => songs![n(84), n(73)],
                Tune::BoatSunk => songs![n(85), n(74)],
                Tune::Pairs => songs![n(23), n(24)],
                Tune::PairsLast => songs![n(24), n(23)],
                Tune::PairsResult => songs![n(86), n(91), n(25)],
                Tune::HomeParty => songs![n(26), n(27), n(28), n(29), n(30), n(90)],
            },
        }
    }

    /// Los temas de fondo se repiten; las fanfarrias suenan una vez.
    pub fn looped(number: u16) -> bool {
        !matches!(number, 8 | 72..=86 | 91 | 98)
    }

    /// Segundo al que vuelve un tema al repetirse.
    pub fn repeat(number: u16) -> Option<f32> {
        Cue::looped(number).then_some(if number == 5 { ISLAND_LOOP } else { 0.0 })
    }

    /// Segundo en el que entra un tema. `opening`: se está presentando una partida nueva.
    pub fn start(number: u16, opening: bool) -> f32 {
        if number == 5 && !opening { ISLAND_LOOP } else { 0.0 }
    }
}

fn minigame_songs(id: MinigameId) -> &'static [Song] {
    use MinigameId::*;
    match id {
        Barrels => songs![n(48)],
        MentalCount => songs![n(47), n(111)],
        SeismicRing => songs![n(46), n(70)],
        GiftTower => songs![n(38)],
        RockBaby => songs![n(53)],
        PerfectPhoto => songs![n(42), n(113)],
        TrainCount => songs![n(117), n(118)],
        RocketPick => songs![n(54)],
        CowboyGallery => songs![n(109)],
        BalanceBall => songs![n(67), n(39)],
        VineClimb => songs![n(56), n(51)],
        ChopVeggies => songs![n(49), FEATHERED],
        ButtonMash => songs![FEATHERED, n(49)],
        PenguinSled => songs![n(57), n(114)],
        SimonSays => songs![n(45), n(44), n(50)],
        ColorFlash => songs![n(44), n(50), n(45)],
        StrategySteps => songs![n(50), n(44), n(45)],
        FiftyFifty => songs![n(55), n(36), n(28)],
        ForbiddenNumber => songs![n(36), n(55), n(28)],
        BumperBalls => songs![RAM, n(58)],
        SkiJump => songs![n(68), n(121)],
        BookSquirm => songs![n(50), n(44), n(45)],
        SpotlightFight | SpotlightHunter => songs![n(52)],
        ZombieTag => songs![n(40)],
        BombDetonator => songs![n(28), n(55), n(36)],
        PenguinStampede => songs![n(114), n(57)],
        SodaShake => songs![n(49), FEATHERED],
        HideAndPeek => songs![n(36), n(55), n(28)],
        TrapRain => songs![n(116)],
        DontLook => songs![n(112)],
        DeliveryDuel => songs![n(119)],
        // Por equipos: ciclismo, templo y bomba, empezando cada uno por el que mejor le va.
        SequenceTug | JumpRope => songs![n(69), n(71), n(29)],
        SyncRowing | PizzaTower | MinecartPump => songs![n(71), n(69), n(29)],
        HotBombTeam => songs![n(29), n(69), n(71)],
        // Duelos y uno contra todos.
        WildWestDuel | PoseMaster => songs![n(35), n(55), n(110)],
        LogDuel | SuperKeeper => songs![n(55), n(35), n(110)],
        VaultRush | ColossalTug => songs![n(110), n(35), n(55)],
        MoonLanding => songs![n(39), n(67)],
        RedLightGreenLight => songs![n(112), n(36)],
        PearlPlunder => songs![n(50), n(51)],
        BlindAuction => songs![n(110), n(36)],
        MeteorDodge => songs![n(116), n(39)],
        TurfPaint => songs![RAM, n(49)],
        GiantBowling => songs![n(69), n(55)],
        BridgeTraps => songs![n(36), n(71)],
        LightningPong => songs![n(44), n(45)],
        MiniBattleship => songs![n(35), n(55)],
        CoopRiverBoat => songs![n(51), n(56)],
        CoopTripleShots => songs![n(49), n(69)],
        CoopCoasterPop => songs![n(68), n(121)],
        CoopTwoLevelTemple => songs![n(71), n(69)],
        CoopColorFactory => songs![n(117), n(50)],
        CoopFlashlight => songs![n(40), n(52)],
        CoopTiltMaze => songs![n(67), n(38)],
        CoopSyncPress => songs![n(45), n(44)],
        SleepingGiant => songs![n(53), n(38)],
        RaiseTent => songs![n(69), n(71), n(29)],
        CakeRelay => songs![n(119), n(49)],
        PillowDuel => songs![n(55), n(35), n(110)],
        JellySumo => songs![RAM, n(58)],
    }
}

/// Qué toca ahora mismo.
fn cue(screen: Screen, run: &Run, board: &Board, party: &Party, session: &Session) -> Cue {
    match screen {
        Screen::Title => Cue::Title,
        Screen::MainMenu | Screen::HomeParty | Screen::Studio | Screen::Players | Screen::Avatars | Screen::Config => Cue::Menu,
        Screen::Tips => Cue::Tips,
        Screen::Records => Cue::Records,
        Screen::MinigameSelect => Cue::MinigameSelect,
        Screen::Board => board.cue(),
        // Algunos modos tienen música propia para sus resultados.
        Screen::Ceremony => party.finale_tune.filter(|_| party.finale.is_some()).map_or(Cue::IslandWinner, Cue::Mode),
        Screen::Party => Cue::Mode(party.tune),
        Screen::Minigame => match run.phase {
            Phase::Instructions => Cue::Rules,
            Phase::Countdown | Phase::Play => Cue::Minigame(run.id),
            Phase::Results => {
                let won = run.outcomes.iter().zip(&session.players).any(|(o, p)| o.place == 1 && !p.cpu);
                if won { Cue::MinigameWinner } else { Cue::TooBad }
            }
        },
    }
}

// ---------------------------------------------------------------- Escaneo

#[derive(Clone, Debug, PartialEq)]
struct Entry {
    /// Nombre en minúsculas, para distinguir dos con el mismo número.
    name: String,
    path: PathBuf,
}

/// Canciones de una carpeta, por número.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Index {
    songs: BTreeMap<u16, Vec<Entry>>,
}

/// Número de tres cifras con el que empieza un nombre, si lo hay.
fn prefix(name: &str) -> Option<u16> {
    let name = name.trim_start_matches(|c: char| c.is_whitespace() || c == '\u{feff}');
    let digits: String = name.chars().take_while(char::is_ascii_digit).collect();
    if digits.len() == 3 { digits.parse().ok().filter(|n| (1..=999).contains(n)) } else { None }
}

impl Index {
    fn add(&mut self, path: PathBuf) {
        let format = path.extension().map(|e| e.to_string_lossy().to_lowercase());
        if !format.is_some_and(|f| FORMATS.contains(&f.as_str())) {
            return;
        }
        let name = path.file_stem().map(|s| s.to_string_lossy().to_lowercase()).unwrap_or_default();
        if let Some(n) = prefix(&name) {
            self.songs.entry(n).or_default().push(Entry { name, path });
        }
    }

    pub fn len(&self) -> usize {
        self.songs.values().map(Vec::len).sum()
    }

    /// La mejor pista disponible para un momento.
    fn find(&self, songs: &[Song]) -> impl Iterator<Item = (u16, &Path)> {
        songs.iter().flat_map(|(n, word)| {
            let mut all: Vec<&Entry> = self.songs.get(n).into_iter().flatten().collect();
            // Primero la que lleva la palabra; si no hay ninguna, cualquiera con su número.
            all.sort_by_key(|e| !e.name.contains(word));
            all.first().map(|e| (*n, e.path.as_path()))
        })
    }
}

/// Recorre la carpeta y sus subcarpetas. Lo que no se pueda leer se salta.
fn scan(folder: &Path) -> Index {
    let mut index = Index::default();
    let mut pending = vec![(folder.to_path_buf(), 0)];
    let mut seen = 0;
    while let Some((dir, depth)) = pending.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for e in entries.flatten() {
            seen += 1;
            if seen > MAX_FILES {
                return index;
            }
            match e.file_type() {
                Ok(t) if t.is_dir() && depth < DEPTH => pending.push((e.path(), depth + 1)),
                Ok(t) if !t.is_dir() => index.add(e.path()),
                _ => {}
            }
        }
    }
    // Siempre en el mismo orden, venga como venga del disco.
    index.songs.values_mut().for_each(|v| v.sort_by(|a, b| a.path.cmp(&b.path)));
    index
}

/// Lee una canción y comprueba que se entiende. Una dañada no puede tirar el juego.
fn read(path: &Path) -> Option<Arc<[u8]>> {
    let bytes: Arc<[u8]> = std::fs::read(path).inspect_err(|e| warn!("No se puede leer {}: {e}", path.display())).ok()?.into();
    match rodio::Decoder::new(Cursor::new(bytes.clone())) {
        Ok(_) => Some(bytes),
        Err(e) => {
            warn!("{} no se puede reproducir: {e}", path.display());
            None
        }
    }
}

// ---------------------------------------------------------------- En marcha

/// Lo que devuelven los hilos que miran el disco.
enum News {
    Scanned(PathBuf, Index),
    Loaded(PathBuf, Option<Track>),
    #[cfg_attr(not(windows), allow(dead_code))]
    Picked(Option<PathBuf>),
}

/// Estado de la banda sonora, para la ventana de ajustes.
#[derive(Resource)]
pub struct Music {
    /// Junto a qué carpeta se busca `music`. `None` en las pruebas.
    home: Option<PathBuf>,
    folder: Option<PathBuf>,
    index: Index,
    scanning: bool,
    /// Ruta que se está escribiendo.
    pub typing: Option<String>,
    /// Canciones que han fallado: no se vuelven a intentar.
    broken: Vec<PathBuf>,
    /// Lo que suena o está a punto.
    wanted: Option<(u16, PathBuf)>,
    ready: Option<Track>,
    /// Se estaba presentando una partida la última vez que se miró.
    opening: bool,
    tx: Sender<News>,
    rx: Receiver<News>,
}

impl Music {
    fn new(home: Option<PathBuf>) -> Self {
        let (tx, rx) = unbounded();
        Self { home, folder: None, index: default(), scanning: false, typing: None, broken: vec![], wanted: None, ready: None, opening: false, tx, rx }
    }

    /// Qué hay cargado, en una frase.
    pub fn status(&self) -> String {
        match (&self.folder, self.index.len()) {
            (None, _) => "Sin carpeta de música".into(),
            _ if self.scanning => "Buscando canciones…".into(),
            (_, 0) => "No hay canciones numeradas en esa carpeta".into(),
            (_, 1) => "1 canción cargada".into(),
            (_, n) => format!("{n} canciones cargadas"),
        }
    }

    pub fn folder(&self) -> Option<&Path> {
        self.folder.as_deref()
    }

    fn rescan(&mut self) {
        self.index = Index::default();
        self.broken.clear();
        self.scanning = self.folder.is_some();
        if let Some(dir) = self.folder.clone() {
            let tx = self.tx.clone();
            std::thread::spawn(move || {
                let index = scan(&dir);
                let _ = tx.send(News::Scanned(dir, index));
            });
        }
    }
}

/// Canción sonando, con su mando a distancia.
#[derive(Component)]
struct Playing {
    remote: Arc<Remote>,
    /// Segundos que lleva yéndose, si se va.
    leaving: Option<f32>,
}

pub struct MusicPlugin(pub Option<PathBuf>);

impl Plugin for MusicPlugin {
    fn build(&self, app: &mut App) {
        // En las pruebas no hay sonido, pero las canciones siguen existiendo.
        if app.is_plugin_added::<bevy::audio::AudioPlugin>() {
            app.add_audio_source::<Track>();
        } else {
            app.init_asset::<Track>();
        }
        app.insert_resource(Music::new(self.0.clone()))
            .init_resource::<Settings>()
            .add_systems(Startup, greet)
            .add_systems(Update, (write_path, dropped, commands, news, follow_folder, conduct, mix).chain().after(crate::ui::UiFlow));
    }
}

/// La primera vez, pregunta si se quiere añadir música.
fn greet(settings: Res<Settings>, music: Res<Music>, mut modal: ResMut<Modal>) {
    if !settings.music_prompt_shown && settings.folder(music.home.as_deref()).is_none() {
        modal.0 = Some(Overlay::MusicPrompt);
    }
}

/// Cambia de carpeta en cuanto cambian los ajustes.
fn follow_folder(settings: Res<Settings>, mut music: ResMut<Music>) {
    if settings.is_changed() {
        let folder = settings.folder(music.home.as_deref());
        if folder != music.folder {
            music.folder = folder;
            music.rescan();
        }
    }
}

fn choose(settings: &mut Settings, folder: &str) {
    settings.music_folder = Some(folder.trim().trim_matches('"').to_string());
    settings.music_prompt_shown = true;
}

/// Botones de la ventana de música.
fn commands(mut actions: MessageReader<Activate>, mut settings: ResMut<Settings>, mut music: ResMut<Music>, mut modal: ResMut<Modal>) {
    for a in actions.read() {
        match &a.0 {
            UiAction::PickMusicFolder => {
                settings.music_prompt_shown = true;
                modal.0 = Some(Overlay::Music);
                if !pick_folder(music.tx.clone()) {
                    music.typing = Some(String::new());
                }
            }
            UiAction::TypeMusicFolder => match music.typing.take() {
                Some(path) if !path.trim().is_empty() => choose(&mut settings, &path),
                Some(_) => {}
                None => music.typing = Some(String::new()),
            },
            UiAction::RescanMusic => music.rescan(),
            UiAction::ForgetMusic => choose(&mut settings, ""),
            UiAction::MusicVolume(by) => settings.music_volume = step(settings.music_volume, *by),
            UiAction::SfxVolume(by) => settings.sfx_volume = step(settings.sfx_volume, *by),
            _ => {}
        }
    }
    if modal.0 != Some(Overlay::Music) && music.typing.is_some() {
        music.typing = None;
    }
}

/// Selector de carpetas de Windows, sin parar el juego. En lo demás no hay: se escribe la ruta.
#[cfg(windows)]
fn pick_folder(tx: Sender<News>) -> bool {
    std::thread::spawn(move || {
        let dir = rfd::FileDialog::new().set_title("Elige tu carpeta de música").pick_folder();
        let _ = tx.send(News::Picked(dir));
    });
    true
}

#[cfg(not(windows))]
fn pick_folder(_: Sender<News>) -> bool {
    false
}

#[cfg(windows)]
fn clipboard() -> Option<String> {
    arboard::Clipboard::new().ok()?.get_text().ok()
}

#[cfg(not(windows))]
fn clipboard() -> Option<String> {
    None
}

/// Escribir la ruta a mano, o pegarla con Ctrl+V.
fn write_path(mut events: MessageReader<KeyboardInput>, keys: Res<ButtonInput<KeyCode>>, mut music: ResMut<Music>, mut settings: ResMut<Settings>, mut typing: ResMut<Typing>, mut was: Local<bool>) {
    let active = music.typing.is_some();
    if *was != active {
        *was = active;
        typing.0 = active;
    }
    if !active {
        events.clear();
        return;
    }
    typing.0 = true;
    let ctrl = keys.any_pressed([KeyCode::ControlLeft, KeyCode::ControlRight]);
    for e in events.read().filter(|e| e.state == ButtonState::Pressed) {
        let Some(mut path) = music.typing.clone() else { break };
        match &e.logical_key {
            Key::Enter => {
                music.typing = None;
                if !path.trim().is_empty() {
                    choose(&mut settings, &path);
                }
                continue;
            }
            Key::Escape => {
                music.typing = None;
                continue;
            }
            Key::Backspace => {
                path.pop();
            }
            _ if ctrl && e.key_code == KeyCode::KeyV => path.extend(clipboard().unwrap_or_default().chars().filter(|c| !c.is_control())),
            _ if ctrl => {}
            _ => path.extend(e.text.iter().flat_map(|t| t.chars()).filter(|c| !c.is_control())),
        }
        path = path.chars().take(400).collect();
        music.typing = Some(path);
    }
}

/// Soltar una carpeta encima de la ventana también vale.
fn dropped(mut files: MessageReader<FileDragAndDrop>, mut settings: ResMut<Settings>) {
    for f in files.read() {
        if let FileDragAndDrop::DroppedFile { path_buf, .. } = f
            && path_buf.is_dir()
        {
            choose(&mut settings, &path_buf.to_string_lossy());
        }
    }
}

fn news(mut music: ResMut<Music>, mut settings: ResMut<Settings>) {
    while let Ok(n) = music.rx.try_recv() {
        match n {
            News::Scanned(dir, index) => {
                if music.folder.as_ref() == Some(&dir) {
                    info!("Carpeta de música: {} canciones en {}", index.len(), dir.display());
                    (music.index, music.scanning) = (index, false);
                }
            }
            News::Loaded(path, bytes) => {
                let current = music.wanted.as_ref().is_some_and(|w| w.1 == path);
                match bytes {
                    Some(track) if current => music.ready = Some(track),
                    Some(_) => {}
                    None => music.broken.push(path),
                }
            }
            News::Picked(Some(dir)) => choose(&mut settings, &dir.to_string_lossy()),
            News::Picked(None) => {}
        }
    }
}

/// Decide qué toca. La anterior no se calla hasta que la nueva está lista, y entonces una sale
/// mientras entra la otra.
fn conduct(
    mut commands: Commands,
    screen: Res<State<Screen>>,
    run: Res<Run>,
    board: Res<Board>,
    party: Res<Party>,
    session: Res<Session>,
    settings: Res<Settings>,
    transit: Option<Res<crate::transition::Transit>>,
    mut music: ResMut<Music>,
    mut tracks: ResMut<Assets<Track>>,
    mut playing: Query<&mut Playing>,
) {
    if music.folder.is_none() && music.wanted.is_none() {
        return;
    }
    let opening = *screen.get() == Screen::Board && board.opening();
    let silent = settings.music_gain() <= 0.0;
    let songs = cue(transit.and_then(|t| t.heading()).unwrap_or(*screen.get()), &run, &board, &party, &session).songs();
    let next = if silent { None } else { music.index.find(songs).find(|(_, p)| !music.broken.iter().any(|b| b == p)).map(|(n, p)| (n, p.to_path_buf())) };
    let hush = |playing: &mut Query<&mut Playing>| {
        for mut p in playing.iter_mut().filter(|p| p.leaving.is_none()) {
            p.remote.leave();
            p.leaving = Some(0.0);
        }
    };
    if next != music.wanted {
        match next.clone() {
            Some((number, path)) => {
                let tx = music.tx.clone();
                let (start, repeat) = (Cue::start(number, opening), Cue::repeat(number));
                std::thread::spawn(move || {
                    let track = read(&path).map(|bytes| Track::new(bytes, start, repeat));
                    let _ = tx.send(News::Loaded(path, track));
                });
            }
            None => hush(&mut playing),
        }
        (music.wanted, music.ready) = (next, None);
    } else if music.opening && !opening {
        // Presentación saltada: la música salta también a donde empieza el juego.
        playing.iter().filter(|p| p.leaving.is_none() && p.remote.position() < ISLAND_LOOP - 1.5).for_each(|p| p.remote.jump());
    }
    // Solo se escribe si cambia: tocar `Music` en cada fotograma hacía que su ventana se
    // volviese a dibujar sin parar.
    if music.opening != opening {
        music.opening = opening;
    }
    if music.ready.is_some()
        && let Some(track) = music.ready.take()
    {
        hush(&mut playing);
        let remote = track.remote.clone();
        commands.spawn((
            AudioPlayer(tracks.add(track)),
            PlaybackSettings::ONCE.with_volume(Gain::Linear(settings.music_gain())),
            Playing { remote, leaving: None },
        ));
    }
}

/// Volumen de los ajustes y retirada de las que ya se han ido.
fn mix(mut commands: Commands, time: Res<Time<Real>>, settings: Res<Settings>, mut playing: Query<(Entity, &mut Playing, Option<&mut AudioSink>)>) {
    for (e, mut p, sink) in &mut playing {
        if let Some(t) = &mut p.leaving {
            *t += time.delta_secs();
            // Algo más que el fundido: lo que el sistema tenga ya en su propia memoria.
            if *t > FADE + 0.25 {
                commands.entity(e).despawn();
                continue;
            }
        }
        if let Some(mut s) = sink {
            s.set_volume(Gain::Linear(settings.music_gain()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("mp-music-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("Más/Aún más")).unwrap();
        d
    }

    fn found(index: &Index, songs: &[Song]) -> Option<String> {
        index.find(songs).next().map(|(_, p)| p.file_name().unwrap().to_string_lossy().into_owned())
    }

    #[test]
    fn numbers_come_from_the_first_three_digits() {
        for (name, want) in [
            ("001 - Tema⧸Portada", Some(1)),
            ("006_volcan", Some(6)),
            ("  037-reglas", Some(37)),
            ("117", Some(117)),
            ("121 · última", Some(121)),
            ("48 - corto", None),
            ("2024 - un año", None),
            ("000 - nada", None),
            ("Tema 005", None),
        ] {
            assert_eq!(prefix(name), want, "{name}");
        }
    }

    #[test]
    fn a_folder_is_indexed_with_its_subfolders() {
        let dir = temp("scan");
        let files = ["001 - Tema⧸Portada.mp3", "005 - Isla.OGG", "Más/006_Volcán.wav", "Más/Aún más/037 - Reglas.flac", "048- Barriles.mp3", "043 - Feathered.mp3", "043 - Ram.mp3", "007 - portada.jpg", "sin número.mp3"];
        files.iter().for_each(|f| std::fs::write(dir.join(f), b"x").unwrap());
        let index = scan(&dir);
        assert_eq!(index.len(), 7);
        assert_eq!(found(&index, Cue::Title.songs()).unwrap(), files[0]);
        assert_eq!(found(&index, Cue::Island.songs()).unwrap(), files[1]);
        assert_eq!(found(&index, Cue::Volcano.songs()).unwrap(), "006_Volcán.wav");
        assert_eq!(found(&index, Cue::Rules.songs()).unwrap(), "037 - Reglas.flac");
        assert_eq!(found(&index, Cue::Minigame(MinigameId::Barrels).songs()).unwrap(), files[4]);
        // Dos con el mismo número se distinguen por su nombre.
        assert_eq!(found(&index, &[RAM]).unwrap(), files[6]);
        assert_eq!(found(&index, &[FEATHERED]).unwrap(), files[5]);
        // Si falta la suya, la siguiente que valga; y si no hay ninguna, silencio.
        assert_eq!(found(&index, Cue::Summit.songs()).unwrap(), files[1]);
        assert_eq!(found(&index, Cue::Menu.songs()), None);
        assert_eq!(scan(&dir.join("no existe")).len(), 0);
    }

    /// Todos los números de la lista, con cualquier formato.
    #[test]
    fn every_number_up_to_121_is_found() {
        let mut index = Index::default();
        (1..=121).for_each(|n: usize| index.add(format!("{n:03} - Canción {n}.{}", FORMATS[n % 4]).into()));
        assert_eq!(index.len(), 121);
        assert!((1..=121).all(|n| index.songs.contains_key(&n)));
    }

    #[test]
    fn each_moment_has_its_song() {
        let first = |c: Cue| c.songs()[0].0;
        assert_eq!([Cue::Title, Cue::Menu, Cue::Tips, Cue::Records, Cue::Island, Cue::Volcano, Cue::Summit, Cue::IslandWinner].map(first), [1, 2, 3, 4, 5, 6, 7, 8]);
        assert_eq!([Cue::MinigameSelect, Cue::Rules, Cue::MinigameWinner, Cue::TooBad].map(first), [34, 37, 73, 74]);
        use MinigameId::*;
        let games = [(Barrels, 48), (MentalCount, 47), (SeismicRing, 46), (GiftTower, 38), (RockBaby, 53), (PerfectPhoto, 42), (TrainCount, 117), (RocketPick, 54), (CowboyGallery, 109), (ZombieTag, 40), (SpotlightFight, 52), (SpotlightHunter, 52), (TrapRain, 116), (DontLook, 112), (DeliveryDuel, 119), (BumperBalls, 43), (SkiJump, 68), (SodaShake, 49), (BookSquirm, 50)];
        assert!(games.iter().all(|(id, n)| first(Cue::Minigame(*id)) == *n));
        assert!(MinigameId::ALL.iter().all(|id| !minigame_songs(*id).is_empty()), "ninguno se queda sin tema");
        assert_eq!(first(Cue::Mode(Tune::Bingo)), 16);
        assert!([8, 72, 73, 74, 75, 76].iter().all(|n| !Cue::looped(*n)));
        assert!([1, 5, 6, 9, 16, 37, 48, 71].iter().all(|n| Cue::looped(*n)));
        assert_eq!([Tune::WorldTour, Tune::WorldTourOvertime, Tune::Photo, Tune::ColorTrio, Tune::ColorTrioClose, Tune::LuckyWheel, Tune::BankBattle, Tune::WheelResults, Tune::Prize(0), Tune::Prize(1), Tune::Prize(2)].map(|t| first(Cue::Mode(t))), [9, 10, 77, 11, 12, 13, 14, 15, 78, 79, 80]);
    }

    /// Los diez primeros segundos de la isla son solo de la presentación.
    #[test]
    fn island_song_keeps_its_opening_for_new_games() {
        assert_eq!((Cue::start(5, true), Cue::start(5, false), Cue::repeat(5)), (0.0, 10.0, Some(10.0)));
        assert_eq!((Cue::start(6, false), Cue::repeat(6), Cue::repeat(8)), (0.0, Some(0.0), None));
    }

    #[test]
    fn settings_survive_old_files_and_nonsense() {
        assert_eq!(Settings::parse("\"mute\"").unwrap(), Settings { sound: Volume::Mute, ..default() });
        assert_eq!(Settings::parse("{}").unwrap(), Settings::default());
        let s = Settings::parse(r#"{"music_folder":"D:\\Música","music_prompt_shown":true,"music_volume":7,"sfx_volume":0.5}"#).unwrap();
        assert_eq!((s.music_folder.as_deref(), s.music_volume, s.sfx_volume), (Some("D:\\Música"), 1.0, 0.5));
        assert!(Settings::parse("{").is_err());
        let d = Settings::default();
        assert_eq!((d.music_volume, d.sfx_volume), (0.65, 0.85));
        assert_eq!((step(0.65, 1), step(0.95, 1), step(0.05, -1)), (0.75, 1.0, 0.0));
    }

    /// Una carpeta `music` junto al ejecutable se usa sola, salvo que se quite o se elija otra.
    #[test]
    fn the_folder_next_to_the_game_is_found_alone() {
        let home = temp("home");
        let mut s = Settings::default();
        assert_eq!(s.folder(Some(&home)), None);
        std::fs::create_dir(home.join("music")).unwrap();
        assert_eq!(s.folder(Some(&home)), Some(home.join("music")));
        choose(&mut s, " \"C:\\Mis canciones\" ");
        assert_eq!(s.folder(Some(&home)), Some("C:\\Mis canciones".into()));
        choose(&mut s, "");
        assert_eq!(s.folder(Some(&home)), None);
    }

    fn app(settings: Settings) -> App {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default(), bevy::state::app::StatesPlugin))
            .init_state::<Screen>()
            .init_resource::<Party>()
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<Typing>()
            .init_resource::<Modal>()
            .init_resource::<Run>()
            .init_resource::<Board>()
            .init_resource::<Session>()
            .add_message::<KeyboardInput>()
            .add_message::<FileDragAndDrop>()
            .add_message::<Activate>()
            .insert_resource(settings)
            .add_plugins(MusicPlugin(None));
        app
    }

    fn songs(app: &mut App) -> usize {
        app.world_mut().query::<&Playing>().iter(app.world()).count()
    }

    #[test]
    fn without_a_folder_everything_is_quiet() {
        let mut app = app(Settings::default());
        app.update();
        assert_eq!(app.world().resource::<Modal>().0, Some(Overlay::MusicPrompt), "la primera vez se pregunta");
        for s in [Screen::MainMenu, Screen::Board, Screen::Minigame] {
            app.world_mut().resource_mut::<NextState<Screen>>().set(s);
            (0..3).for_each(|_| app.update());
        }
        assert_eq!(songs(&mut app), 0);
        assert_eq!(app.world().resource::<Music>().status(), "Sin carpeta de música");
    }

    /// Con carpeta suena la que toca, cambia con la pantalla y una dañada se salta.
    #[test]
    fn songs_follow_the_screen() {
        let dir = temp("play");
        let wav = crate::audio::Sfx::Pop.wav();
        std::fs::write(dir.join("001 - a.wav"), &wav).unwrap();
        std::fs::write(dir.join("034 - rota.mp3"), b"esto no es una cancion").unwrap();
        std::fs::write(dir.join("002 - b.wav"), &wav).unwrap();
        let mut app = app(Settings { music_folder: Some(dir.to_string_lossy().into()), ..default() });
        let until = |app: &mut App, number: u16| {
            for _ in 0..400 {
                app.update();
                std::thread::sleep(std::time::Duration::from_millis(5));
                let m = app.world().resource::<Music>();
                if m.wanted.as_ref().map(|w| w.0) == Some(number) && !m.scanning && songs(app) == 1 {
                    return;
                }
            }
            panic!("no llega la {number}");
        };
        until(&mut app, 1);
        assert_eq!(app.world().resource::<Modal>().0, None, "con carpeta no se pregunta nada");
        assert_eq!(app.world().resource::<Music>().status(), "3 canciones cargadas");
        app.world_mut().resource_mut::<NextState<Screen>>().set(Screen::MinigameSelect);
        until(&mut app, 2);
        // Al quitar la carpeta, silencio.
        choose(&mut app.world_mut().resource_mut::<Settings>(), "");
        for _ in 0..200 {
            app.update();
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert_eq!(songs(&mut app), 0);
    }
}
