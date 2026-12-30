//! Botones que ve el anfitrión en su móvil: los mismos de la pantalla de la tele, sin
//! tener que buscarlos con flechas. Cada uno lleva la acción que ejecuta en el PC.

use super::protocol::{Button, Group, PhoneView};
use crate::avatar::AvatarLibrary;
use crate::catalog::{Filter, Mode};
use crate::music::Settings;
use crate::state::*;
use crate::ui::{UiAction, UiPrefs, suggestion};

/// Lo que hace falta para saber qué botones hay.
pub struct Menu<'a> {
    pub screen: Screen,
    pub overlay: Option<Overlay>,
    pub lobby: &'a Lobby,
    pub seats: &'a Seats,
    pub library: &'a AvatarLibrary,
    pub prefs: &'a UiPrefs,
    pub settings: &'a Settings,
    /// Ya se ha superado Barco balancín en Experto.
    pub trial: bool,
    /// Qué hay en la carpeta de música.
    pub music: String,
    /// El QR de la tele es el de los sensores.
    pub secure: bool,
}

/// Color de los botones de cada familia de minijuegos.
fn family_style(family: Filter) -> &'static str {
    match family {
        Filter::All | Filter::Everyone => "coral",
        Filter::OneVsAll => "morado",
        Filter::Teams => "azul",
        Filter::Duels => "",
        Filter::Coop => "verde",
    }
}

fn group(title: impl Into<String>, buttons: Vec<Button>) -> Group {
    Group { title: title.into(), buttons }
}

fn back() -> Button {
    Button::new("back", "Volver", UiAction::Back).style("gris")
}

fn close(label: &str) -> Button {
    Button::new("close", label, UiAction::CloseOverlay).style("gris")
}

fn go(s: Screen, id: &str, label: &str) -> Button {
    Button::new(id, label, UiAction::Goto(s))
}

/// Nombre de cada pantalla, para quien solo mira.
pub fn screen_name(s: Screen) -> &'static str {
    match s {
        Screen::Title => "la portada",
        Screen::MainMenu => "el menú principal",
        Screen::HomeParty => "Fiesta en casa",
        Screen::MinigameSelect => "los minijuegos",
        Screen::Tips => "las sugerencias",
        Screen::Records => "los récords",
        Screen::Studio => "el Estudio de Avatares",
        Screen::Players | Screen::Avatars | Screen::Config => "la sala",
        Screen::Board | Screen::Party | Screen::Minigame | Screen::Ceremony => "la partida",
    }
}

impl Menu<'_> {
    fn volume(&self) -> Button {
        Button::new("volume", format!("Sonido: {}", self.settings.sound.label()), UiAction::CycleVolume).style("azul")
    }

    fn music(&self) -> Button {
        Button::new("music", "Música / Ajustes", UiAction::Open(Overlay::Music)).style("azul")
    }

    fn qr(&self) -> Button {
        Button::new("qr", "Mostrar QR", UiAction::Open(Overlay::Qr)).style("azul")
    }

    pub fn view(&self) -> PhoneView {
        let (title, text, groups) = match self.overlay {
            Some(o) => self.overlay(o),
            None => self.screen(),
        };
        let nav = self.overlay.is_none() && self.screen == Screen::Studio;
        PhoneView::Menu { title, text, groups, nav }
    }

    fn overlay(&self, o: Overlay) -> (String, String, Vec<Group>) {
        match o {
            Overlay::Detail(g) => {
                let (text, playable) = match g {
                    Game::Mode(m) => (m.info().text, m.info().playable),
                    Game::Minigame(m) => (m.info().text, true),
                };
                let accept = Button::new("accept", "Aceptar", UiAction::AcceptGame(g)).soon(!playable);
                if let Game::Minigame(_) = g {
                    let quick = Button::new("quick", "¡Jugar ya!", UiAction::Quick(g)).style("grande");
                    let who = self.seats.summary(self.lobby.total_for(g, self.seats));
                    let accept = Button { label: "Elegir jugadores".into(), ..accept }.style("azul");
                    return (g.title().into(), text.into(), vec![group(who, vec![quick, accept, close("Volver")])]);
                }
                (g.title().into(), text.into(), vec![group("", vec![accept.style("grande"), close("Volver")])])
            }
            Overlay::Qr => (
                "Conectar mandos".into(),
                "El código QR está en la tele. Con el de sensores (HTTPS) hay que aceptar un aviso de certificado, y a cambio se juega inclinando y agitando el móvil.".into(),
                vec![
                    group(
                        "Conexión",
                        [(false, "Estándar (HTTP)"), (true, "Sensores (HTTPS)")]
                            .into_iter()
                            .map(|(on, t)| Button::new(format!("secure:{on}"), t, UiAction::SetSecure(on)).style("azul").on(self.secure == on))
                            .collect(),
                    ),
                    group("", vec![close("Ocultar QR")]),
                ],
            ),
            Overlay::PickAvatar(seat) => {
                let current = &self.seats.0[seat].spec.id;
                let tabs = (0..self.lobby.players)
                    .map(|i| {
                        Button::new(format!("seat:{i}"), self.seats.label(i), UiAction::Open(Overlay::PickAvatar(i))).style("azul").on(i == seat)
                    })
                    .collect();
                let faces = self.library.avatars.iter().map(|a| Button::new(format!("face:{}", a.id), a.name.clone(), UiAction::SeatAvatar(seat, a.id.clone())).on(a.id == *current)).collect();
                ("Elige avatar".into(), String::new(), vec![group("Para quién", tabs), group("Avatares", faces), group("", vec![Button::new("random", "Al azar", UiAction::SeatRandom(seat)).style("verde"), close("Hecho")])])
            }
            Overlay::Pause => (
                "Pausa".into(),
                "La partida os espera.".into(),
                vec![group(
                    "",
                    vec![
                        Button::new("resume", "Reanudar", UiAction::CloseOverlay).style("grande"),
                        Button::new("qr", "Ver código QR / Mandos", UiAction::Open(Overlay::Qr)).style("azul"),
                        self.music(),
                        self.volume(),
                        Button::new("quit", "Salir al menú principal", UiAction::Goto(Screen::MainMenu)).style("gris"),
                    ],
                )],
            ),
            Overlay::Music => {
                let level = |id: &str, v: f32, action: fn(i8) -> UiAction| {
                    [(-1, "−"), (1, "+")].map(|(by, t)| Button::new(format!("{id}:{by}"), t, action(by)).style("azul").off(if by < 0 { v <= 0.0 } else { v >= 1.0 })).into()
                };
                let s = self.settings;
                (
                    "Música y sonido".into(),
                    self.music.clone(),
                    vec![
                        group("Carpeta (se elige en el PC)", vec![Button::new("folder", "Seleccionar carpeta…", UiAction::PickMusicFolder), Button::new("rescan", "Volver a buscar", UiAction::RescanMusic).style("verde"), Button::new("forget", "Quitar carpeta", UiAction::ForgetMusic).style("gris")]),
                        group(format!("Volumen Música: {} %", (s.music_volume * 100.0).round()), level("music", s.music_volume, UiAction::MusicVolume)),
                        group(format!("Volumen Efectos: {} %", (s.sfx_volume * 100.0).round()), level("sfx", s.sfx_volume, UiAction::SfxVolume)),
                        group("", vec![self.volume(), close("Hecho")]),
                    ],
                )
            }
            Overlay::MusicPrompt => (
                "¿Añadimos música?".into(),
                "Puedes elegir una carpeta con tus canciones en el PC, ahora o más tarde.".into(),
                vec![group("", vec![Button::new("folder", "Seleccionar carpeta…", UiAction::PickMusicFolder).style("grande"), close("Jugar sin música")])],
            ),
            Overlay::NeedTwo => ("¡Falta tu pareja!".into(), "Este test se hace entre dos personas. Que alguien más escanee el QR con su móvil, o que pulse la L en el PC.".into(), vec![group("", vec![self.qr(), close("¡Vale!")])]),
            Overlay::Soon => ("¡Paciencia!".into(), "Este modo llegará muy pronto.".into(), vec![group("", vec![close("¡Vale!")])]),
        }
    }

    fn screen(&self) -> (String, String, Vec<Group>) {
        let modes = |list: &[Mode], style| -> Vec<Button> {
            list.iter()
                .map(|m| {
                    let i = m.info();
                    Button::new(format!("mode:{m:?}"), i.title, UiAction::Open(Overlay::Detail(Game::Mode(*m)))).style(style).soon(!i.playable)
                })
                .collect()
        };
        match self.screen {
            Screen::Title => (
                "¡Bienvenido a la fiesta!".into(),
                "Llevas el mando de los menús.".into(),
                vec![group("", vec![go(Screen::MainMenu, "enter", "Entrar al menú").style("grande"), Button::avatar("Mi avatar"), self.qr()])],
            ),
            Screen::MainMenu => (
                "Menú principal".into(),
                "Elige a qué jugáis.".into(),
                vec![
                    group("Juegos de fiesta", modes(&Mode::PARTY, "coral")),
                    group(
                        "Más diversión",
                        vec![go(Screen::MinigameSelect, "minigames", "Minijuegos"), go(Screen::HomeParty, "home", "Fiesta en casa").style("verde")],
                    ),
                    group("Juegos en pareja", modes(&Mode::PAIR, "oro")),
                    group(
                        "Y además",
                        vec![
                            go(Screen::Tips, "tips", "Sugerencias").style("morado"),
                            go(Screen::Records, "records", "Récords").style("azul"),
                            go(Screen::Studio, "studio", "Estudio de Avatares").style("azul"),
                            self.qr(),
                            self.music(),
                            self.volume(),
                            back(),
                        ],
                    ),
                ],
            ),
            Screen::HomeParty => ("Fiesta en casa".into(), "Juegos con los móviles por la habitación.".into(), vec![group("", modes(&Mode::HOME, "verde")), group("", vec![back()])]),
            Screen::MinigameSelect => {
                // Dos toques: el minijuego y «Aceptar».
                let filter = self.prefs.filter;
                let tabs = Filter::ALL.map(|f| Button::new(format!("filter:{f:?}"), f.label(), UiAction::PickFilter(f)).style("azul").on(f == filter));
                let ready = filter.games().map(|m| Button::new(format!("game:{m:?}"), m.info().title, UiAction::Open(Overlay::Detail(Game::Minigame(m)))).style(family_style(m.family()))).collect();
                ("Minijuegos".into(), "Toca uno para jugarlo.".into(), vec![group("Categorías", tabs.into()), group(filter.label(), ready), group("", vec![back()])])
            }
            Screen::Tips => {
                let (game, why) = suggestion(self.seats.humans(), self.prefs.time);
                let times = ["5 minutos", "Un rato", "Toda la tarde"].into_iter().zip(0..).map(|(t, i)| Button::new(format!("time:{i}"), t, UiAction::PickTime(i)).style("azul").on(self.prefs.time == i)).collect();
                (
                    format!("Te recomiendo: {}", game.title()),
                    why.into(),
                    vec![group("¿Cuánto tiempo tenéis?", times), group("", vec![Button::new("tip", "¡Vamos!", UiAction::Open(Overlay::Detail(game))).style("grande"), back()])],
                )
            }
            Screen::Records => ("Récords".into(), "Están en la tele. ¿Quién manda aquí?".into(), vec![group("", vec![Button::new("page:prev", "Anterior", UiAction::Page(-1)).style("azul"), Button::new("page:next", "Siguiente", UiAction::Page(1)).style("azul"), back()])]),
            Screen::Studio => (
                "Estudio de Avatares".into(),
                "Muévete con la cruceta o edita el tuyo aquí mismo.".into(),
                vec![group("", vec![Button::new("save", "Guardar", UiAction::StudioSave).style("verde"), Button::new("random", "Al azar", UiAction::StudioRandom).style("oro"), Button::avatar("Mi avatar"), back()])],
            ),
            Screen::Players | Screen::Avatars | Screen::Config => self.lobby(),
            // En partida las vistas las escriben el tablero y los minijuegos.
            Screen::Board | Screen::Party | Screen::Minigame | Screen::Ceremony => ("¡A jugar!".into(), "Mira la pantalla".into(), vec![]),
        }
    }

    /// Las tres pantallas de la sala caben en una sola del móvil.
    fn lobby(&self) -> (String, String, Vec<Group>) {
        let l = self.lobby;
        // Por debajo de la gente que hay no se puede elegir: esos números van apagados.
        let least = l.least(self.seats);
        let players = (1..=MAX_PLAYERS).map(|n| Button::new(format!("players:{n}"), n.to_string(), UiAction::SetPlayers(n)).style("azul").on(n == l.players).off(n < least)).collect();
        let pair = l.game.max_players() == 2;
        let levels = Difficulty::ALL.into_iter().map(|d| Button::new(format!("level:{d:?}"), d.label(), UiAction::SetDifficulty(d)).style("azul").on(d == l.difficulty)).collect();
        let mut groups = vec![
            group("", vec![Button::new("start", "¡Empezar partida!", UiAction::Start).style("grande")]),
        ];
        if !pair {
            groups.push(group("Jugadores en total", players));
        }
        if l.game == Game::Mode(Mode::BalanceBoat) {
            let ways = Voyage::ALL.map(|v| Button::new(format!("voyage:{v:?}"), v.label(), UiAction::SetVoyage(v)).style("azul").on(l.voyage == v).off(v == Voyage::TimeTrial && !self.trial));
            groups.push(group("Travesía", ways.into()));
        } else if l.game.has_settings() {
            groups.push(group(if pair { "Nivel de la CPU" } else { "Nivel de los rivales" }, levels));
        }
        if l.game == Game::Mode(Mode::Island) {
            let ways = [(Movement::Classic, "Por turnos"), (Movement::Parallel, "Paralelo")];
            groups.push(group("Movimiento", ways.into_iter().map(|(m, t)| Button::new(format!("move:{m:?}"), t, UiAction::SetMovement(m)).style("azul").on(l.movement() == m)).collect()));
        }
        if l.game == Game::Mode(Mode::ColorTrio) {
            groups.push(group("Series", [3, 5].map(|n| Button::new(format!("series:{n}"), format!("{n} series"), UiAction::SetSeries(n)).style("azul").on(l.series == n)).into()));
        }
        groups.push(group("", vec![Button::avatar("Cambiar avatar"), self.qr(), back()]));
        let ready = self.seats.0.iter().filter(|s| s.online() && s.ready).count();
        let mut text = self.seats.summary(l.players);
        if self.seats.online() > 1 {
            text += &format!(" · {ready} listos");
        }
        (l.game.title().into(), text, groups)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::minigames::MinigameId;

    fn ids(screen: Screen, overlay: Option<Overlay>, lobby: &Lobby) -> Vec<(String, bool)> {
        let library = AvatarLibrary::default();
        let seats = Seats::new(&library);
        let m = Menu { screen, overlay, lobby, seats: &seats, library: &library, prefs: &UiPrefs::default(), settings: &Settings::default(), trial: false, music: String::new(), secure: false };
        let v = m.view();
        let list: Vec<_> = v.buttons().iter().map(|b| (b.id.clone(), b.soon)).collect();
        let mut unique = list.clone();
        unique.sort();
        unique.dedup();
        assert_eq!(unique.len(), list.len(), "identificadores repetidos en {screen:?} {overlay:?}");
        list
    }

    fn has(list: &[(String, bool)], wanted: &[&str]) {
        for w in wanted {
            assert!(list.iter().any(|b| b.0 == *w), "falta {w} en {list:?}");
        }
    }

    #[test]
    fn every_screen_offers_its_own_buttons() {
        let island = Lobby { game: Game::Mode(Mode::Island), players: 2, ..Default::default() };
        has(&ids(Screen::Title, None, &island), &["enter", "avatar"]);
        let menu = ids(Screen::MainMenu, None, &island);
        has(&menu, &["mode:Island", "minigames", "tips", "records", "studio", "home"]);
        // Lo que se puede jugar no lleva marca; lo que aún no existe, sí.
        assert!(menu.iter().all(|b| !b.1) && menu.contains(&("mode:Friendship".into(), false)));
        assert!(ids(Screen::HomeParty, None, &island).iter().any(|b| b.1));
        has(&ids(Screen::MinigameSelect, None, &island), &["filter:All", "filter:Everyone", "filter:OneVsAll", "filter:Teams", "filter:Duels", "filter:Coop", "game:CoopTiltMaze", "game:Barrels", "game:MentalCount", "game:SeismicRing", "game:SimonSays", "game:HideAndPeek", "game:VaultRush", "game:ForbiddenNumber", "back"]);
        has(&ids(Screen::MainMenu, Some(Overlay::Detail(Game::Mode(Mode::Island))), &island), &["accept", "close"]);
        has(&ids(Screen::MinigameSelect, Some(Overlay::Detail(Game::Minigame(MinigameId::Barrels))), &island), &["quick", "accept", "close"]);
        for s in [Screen::Players, Screen::Avatars, Screen::Config] {
            has(&ids(s, None, &island), &["players:1", "players:8", "qr", "level:Easy", "level:Medium", "level:Hard", "move:Classic", "move:Parallel", "avatar", "start", "back"]);
        }
        has(&ids(Screen::Board, Some(Overlay::Pause), &island), &["resume", "qr", "music", "volume", "quit"]);
        has(&ids(Screen::MainMenu, Some(Overlay::Music), &island), &["folder", "rescan", "forget", "music:1", "music:-1", "sfx:1", "sfx:-1", "close"]);
        has(&ids(Screen::Title, Some(Overlay::MusicPrompt), &island), &["folder", "close"]);
        for s in [Screen::HomeParty, Screen::Tips, Screen::Records, Screen::Studio] {
            has(&ids(s, None, &island), &["back"]);
        }
        // En pareja no se elige cuántos, y el barco pregunta por la travesía.
        let boat = Lobby { game: Game::Mode(Mode::BalanceBoat), ..Default::default() };
        let b = ids(Screen::Config, None, &boat);
        has(&b, &["start", "voyage:Calm", "voyage:Sunset", "voyage:Storm", "voyage:TimeTrial"]);
        assert!(!b.iter().any(|b| b.0.starts_with("players:")));
        has(&ids(Screen::Avatars, Some(Overlay::NeedTwo), &boat), &["qr", "close"]);
        // Un minijuego suelto no pregunta cómo se mueve nadie por la isla.
        let single = Lobby { game: Game::Minigame(MinigameId::Barrels), ..Default::default() };
        assert!(!ids(Screen::Config, None, &single).iter().any(|b| b.0.starts_with("move:")));
        ids(Screen::Avatars, Some(Overlay::PickAvatar(1)), &island);
        has(&ids(Screen::Players, Some(Overlay::Qr), &island), &["secure:false", "secure:true", "close"]);
    }

    /// Con tres móviles no se puede elegir una partida de dos, y el resumen lo cuenta.
    #[test]
    fn totals_below_the_phones_are_switched_off() {
        let library = AvatarLibrary::default();
        let mut seats = Seats::new(&library);
        (0..3).for_each(|i| { seats.join(i, &format!("t{i}")); });
        let lobby = Lobby { players: 5, ..Default::default() };
        let v = Menu { screen: Screen::Players, overlay: None, lobby: &lobby, seats: &seats, library: &library, prefs: &UiPrefs::default(), settings: &Settings::default(), trial: false, music: String::new(), secure: false }.view();
        let off = |n: usize| v.buttons().iter().find(|b| b.id == format!("players:{n}")).unwrap().off;
        assert_eq!([1, 2, 3, 8].map(off), [true, true, false, false]);
        let PhoneView::Menu { text, .. } = v else { panic!() };
        assert!(text.starts_with("3 móviles + 2 CPU = 5 jugadores"), "{text}");
    }
}
