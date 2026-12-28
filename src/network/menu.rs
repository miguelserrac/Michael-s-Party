//! Botones que ve el anfitrión en su móvil: los mismos de la pantalla de la tele, sin
//! tener que buscarlos con flechas. Cada uno lleva la acción que ejecuta en el PC.

use super::protocol::{Button, Group, PhoneView};
use crate::audio::Volume;
use crate::avatar::AvatarLibrary;
use crate::catalog::Mode;
use crate::minigames::MinigameId;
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
    pub volume: Volume,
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
        Screen::Board | Screen::Minigame | Screen::Ceremony => "la partida",
    }
}

impl Menu<'_> {
    fn volume(&self) -> Button {
        Button::new("volume", format!("Efectos: {}", self.volume.label()), UiAction::CycleVolume).style("azul")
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
                let accept = Button::new("accept", "Aceptar", UiAction::AcceptGame(g)).style("grande").soon(!playable);
                (g.title().into(), text.into(), vec![group("", vec![accept, close("Volver")])])
            }
            Overlay::Qr => ("Conectar mandos".into(), "El código QR está en la tele. Que lo escanee quien falte.".into(), vec![group("", vec![close("Ocultar QR")])]),
            Overlay::PickAvatar(seat) => {
                let current = &self.seats.0[seat].spec.id;
                let tabs = (0..self.lobby.total())
                    .map(|i| {
                        let label = if i < self.lobby.players { format!("J{}", i + 1) } else { format!("CPU {}", i + 1) };
                        Button::new(format!("seat:{i}"), label, UiAction::Open(Overlay::PickAvatar(i))).style("azul").on(i == seat)
                    })
                    .collect();
                let faces = self.library.avatars.iter().map(|a| Button::new(format!("face:{}", a.id), a.name.clone(), UiAction::SeatAvatar(seat, a.id.clone())).on(a.id == *current)).collect();
                ("Elige avatar".into(), String::new(), vec![group("Para quién", tabs), group("Avatares", faces), group("", vec![close("Hecho")])])
            }
            Overlay::Pause => (
                "Pausa".into(),
                "La partida os espera.".into(),
                vec![group(
                    "",
                    vec![
                        Button::new("resume", "Reanudar", UiAction::CloseOverlay).style("grande"),
                        Button::new("qr", "Ver código QR / Mandos", UiAction::Open(Overlay::Qr)).style("azul"),
                        self.volume(),
                        Button::new("quit", "Salir al menú principal", UiAction::Goto(Screen::MainMenu)).style("gris"),
                    ],
                )],
            ),
            Overlay::Soon => ("¡Paciencia!".into(), "Este modo llegará muy pronto.".into(), vec![group("", vec![close("¡Vale!")])]),
        }
    }

    fn screen(&self) -> (String, String, Vec<Group>) {
        let modes = |list: &[Mode]| -> Vec<Button> {
            list.iter()
                .map(|m| {
                    let i = m.info();
                    Button::new(format!("mode:{m:?}"), i.title, UiAction::Open(Overlay::Detail(Game::Mode(*m)))).soon(!i.playable)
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
                    group("Juegos de fiesta", modes(&Mode::PARTY)),
                    group(
                        "Más diversión",
                        vec![go(Screen::MinigameSelect, "minigames", "Minijuegos").style("oro"), go(Screen::HomeParty, "home", "Fiesta en casa").style("verde")],
                    ),
                    group("Juegos en pareja", modes(&Mode::PAIR)),
                    group(
                        "Y además",
                        vec![
                            go(Screen::Tips, "tips", "Sugerencias").style("azul"),
                            go(Screen::Records, "records", "Récords").style("azul"),
                            go(Screen::Studio, "studio", "Estudio de Avatares").style("azul"),
                            self.qr(),
                            self.volume(),
                            back(),
                        ],
                    ),
                ],
            ),
            Screen::HomeParty => ("Fiesta en casa".into(), "Juegos con los móviles por la habitación.".into(), vec![group("", modes(&Mode::HOME)), group("", vec![back()])]),
            Screen::MinigameSelect => {
                let ready = MinigameId::ALL.iter().map(|m| Button::new(format!("game:{m:?}"), m.info().title, UiAction::Open(Overlay::Detail(Game::Minigame(*m)))).style("oro")).collect();
                ("Minijuegos".into(), "Los que ya se pueden jugar.".into(), vec![group("", ready), group("", vec![back()])])
            }
            Screen::Tips => {
                let (game, why) = suggestion(self.lobby.players.max(self.seats.span()), self.prefs.time);
                let times = ["5 minutos", "Un rato", "Toda la tarde"].into_iter().zip(0..).map(|(t, i)| Button::new(format!("time:{i}"), t, UiAction::PickTime(i)).style("azul").on(self.prefs.time == i)).collect();
                (
                    format!("Te recomiendo: {}", game.title()),
                    why.into(),
                    vec![group("¿Cuánto tiempo tenéis?", times), group("", vec![Button::new("tip", "¡Vamos!", UiAction::Open(Overlay::Detail(game))).style("grande"), back()])],
                )
            }
            Screen::Records => ("Récords".into(), "Están en la tele. ¿Quién manda aquí?".into(), vec![group("", vec![back()])]),
            Screen::Studio => (
                "Estudio de Avatares".into(),
                "Muévete con la cruceta o edita el tuyo aquí mismo.".into(),
                vec![group("", vec![Button::new("save", "Guardar", UiAction::StudioSave).style("verde"), Button::new("random", "Al azar", UiAction::StudioRandom).style("oro"), Button::avatar("Mi avatar"), back()])],
            ),
            Screen::Players | Screen::Avatars | Screen::Config => self.lobby(),
            // En partida las vistas las escriben el tablero y los minijuegos.
            Screen::Board | Screen::Minigame | Screen::Ceremony => ("¡A jugar!".into(), "Mira la pantalla".into(), vec![]),
        }
    }

    /// Las tres pantallas de la sala caben en una sola del móvil.
    fn lobby(&self) -> (String, String, Vec<Group>) {
        let l = self.lobby;
        let players = (1..=MAX_PLAYERS).map(|n| Button::new(format!("players:{n}"), n.to_string(), UiAction::SetPlayers(n)).style("azul").on(n == l.players)).collect();
        let levels = Difficulty::ALL.into_iter().map(|d| Button::new(format!("level:{d:?}"), d.label(), UiAction::SetDifficulty(d)).style("azul").on(d == l.difficulty)).collect();
        let mut groups = vec![
            group("", vec![Button::new("start", "¡Empezar partida!", UiAction::Start).style("grande")]),
            group("Jugadores", players),
            group("Nivel de los rivales", levels),
        ];
        if l.game == Game::Mode(Mode::Island) {
            let ways = [(Movement::Classic, "Por turnos"), (Movement::Parallel, "Paralelo")];
            groups.push(group("Movimiento", ways.into_iter().map(|(m, t)| Button::new(format!("move:{m:?}"), t, UiAction::SetMovement(m)).style("azul").on(l.movement() == m)).collect()));
        }
        if (2..MIN_FILLED).contains(&l.players) {
            let fill = [(true, "Rellenar con CPU"), (false, "Solo nosotros")];
            groups.push(group("Sitios libres", fill.into_iter().map(|(b, t)| Button::new(format!("cpu:{b}"), t, UiAction::SetCpu(b)).style("azul").on(l.fill_cpu == b)).collect()));
        }
        groups.push(group("", vec![Button::avatar("Cambiar avatar"), self.qr(), back()]));
        let ready = self.seats.0.iter().filter(|s| s.online() && s.ready).count();
        let text = match (self.seats.online(), ready) {
            (0 | 1, _) => "Sin móvil, los sitios libres los juega la CPU.".into(),
            (n, r) => format!("{n} móviles conectados · {r} listos"),
        };
        (l.game.title().into(), text, groups)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(screen: Screen, overlay: Option<Overlay>, lobby: &Lobby) -> Vec<(String, bool)> {
        let library = AvatarLibrary::default();
        let seats = Seats::new(&library);
        let m = Menu { screen, overlay, lobby, seats: &seats, library: &library, prefs: &UiPrefs::default(), volume: Volume::High };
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
        // Lo que aún no existe va marcado; lo que se puede jugar, no.
        assert!(menu.iter().any(|b| b.1) && menu.contains(&("mode:Island".into(), false)));
        has(&ids(Screen::MinigameSelect, None, &island), &["game:Barrels", "game:MentalCount", "game:SeismicRing", "back"]);
        has(&ids(Screen::MainMenu, Some(Overlay::Detail(Game::Mode(Mode::Island))), &island), &["accept", "close"]);
        for s in [Screen::Players, Screen::Avatars, Screen::Config] {
            has(&ids(s, None, &island), &["players:1", "players:8", "qr", "level:Easy", "level:Medium", "level:Hard", "move:Classic", "move:Parallel", "cpu:true", "avatar", "start", "back"]);
        }
        has(&ids(Screen::Board, Some(Overlay::Pause), &island), &["resume", "qr", "volume", "quit"]);
        for s in [Screen::HomeParty, Screen::Tips, Screen::Records, Screen::Studio] {
            has(&ids(s, None, &island), &["back"]);
        }
        // Un minijuego suelto no pregunta cómo se mueve nadie por la isla.
        let single = Lobby { game: Game::Minigame(MinigameId::Barrels), ..Default::default() };
        assert!(!ids(Screen::Config, None, &single).iter().any(|b| b.0.starts_with("move:")));
        ids(Screen::Avatars, Some(Overlay::PickAvatar(1)), &island);
    }
}
