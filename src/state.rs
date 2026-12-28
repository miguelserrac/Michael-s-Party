//! Estado global: pantallas, ventanas superpuestas, asientos, sala y partida en curso.

use bevy::prelude::*;

use crate::avatar::{AvatarLibrary, AvatarSpec};
use crate::catalog::Mode;
use crate::geo::hex;
use crate::minigames::MinigameId;

pub const MAX_PLAYERS: usize = 8;
/// Con menos participantes que estos, los huecos se rellenan con CPU.
pub const MIN_FILLED: usize = 4;

pub const PLAYER_COLORS: [Color; MAX_PLAYERS] = [
    hex(0x2f9bff), hex(0xf5464f), hex(0x2fbf62), hex(0xffb800),
    hex(0x9b5cf0), hex(0xff7a1f), hex(0x14bdb5), hex(0xff5fae),
];
pub const PLAYER_HEX: [&str; MAX_PLAYERS] = [
    "#2f9bff", "#f5464f", "#2fbf62", "#ffb800", "#9b5cf0", "#ff7a1f", "#14bdb5", "#ff5fae",
];

#[derive(States, Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum Screen {
    #[default]
    Title,
    MainMenu,
    HomeParty,
    MinigameSelect,
    Tips,
    Records,
    Studio,
    /// Sala, paso A: número de jugadores.
    Players,
    /// Sala, paso B: confirmar avatares.
    Avatars,
    /// Sala, paso C: configuración rápida.
    Config,
    Board,
    Minigame,
    Ceremony,
}

impl Screen {
    pub fn in_game(self) -> bool {
        matches!(self, Screen::Board | Screen::Minigame | Screen::Ceremony)
    }
}

/// Lo que se está mirando o a punto de jugar.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Game {
    Mode(Mode),
    Minigame(MinigameId),
}

impl Game {
    pub fn title(self) -> &'static str {
        match self {
            Game::Mode(m) => m.info().title,
            Game::Minigame(m) => m.info().title,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Overlay {
    Detail(Game),
    Qr,
    /// Elegir avatar para un asiento.
    PickAvatar(usize),
    Pause,
    /// Modo "Próximamente": mensaje del anfitrión.
    Soon,
}

/// Ventana superpuesta activa, si la hay.
#[derive(Resource, Default, Deref, DerefMut)]
pub struct Modal(pub Option<Overlay>);

#[derive(Clone, Debug)]
pub struct Phone {
    /// Secreto que guarda el navegador para recuperar su asiento al reconectar.
    pub token: String,
    /// `None` mientras está desconectado.
    pub conn: Option<u64>,
}

#[derive(Clone, Debug, Default)]
pub struct Seat {
    pub spec: AvatarSpec,
    pub phone: Option<Phone>,
    pub ready: bool,
    /// Alguien ha pulsado la tecla de este jugador en el PC.
    pub keyboard: bool,
}

impl Seat {
    pub fn online(&self) -> bool {
        self.phone.as_ref().is_some_and(|p| p.conn.is_some())
    }
}

/// Los ocho asientos. El asiento `i` es siempre el jugador `i`.
#[derive(Resource)]
pub struct Seats(pub [Seat; MAX_PLAYERS]);

impl Seats {
    pub fn new(library: &AvatarLibrary) -> Self {
        let mut used = Vec::new();
        Self(std::array::from_fn(|_| {
            let spec = library.first_free(&used);
            used.push(spec.id.clone());
            Seat { spec, ..default() }
        }))
    }

    pub fn online(&self) -> usize {
        self.0.iter().filter(|s| s.online()).count()
    }

    /// Asientos necesarios para que quepan todos los móviles conectados.
    pub fn span(&self) -> usize {
        self.0.iter().rposition(Seat::online).map_or(0, |i| i + 1)
    }

    pub fn by_conn(&self, conn: u64) -> Option<usize> {
        self.0
            .iter()
            .position(|s| s.phone.as_ref().is_some_and(|p| p.conn == Some(conn)))
    }

    /// Sienta a un móvil: su sitio de antes, el primero sin estrenar o, si no queda
    /// ninguno, el de alguien que se desconectó.
    pub fn join(&mut self, conn: u64, token: &str) -> Option<usize> {
        let s = &mut self.0;
        let i = s
            .iter()
            .position(|x| x.phone.as_ref().is_some_and(|p| p.token == token))
            .or_else(|| s.iter().position(|x| x.phone.is_none()))
            .or_else(|| s.iter().position(|x| !x.online()))?;
        s[i].phone = Some(Phone { token: token.into(), conn: Some(conn) });
        s[i].ready = false;
        Some(i)
    }

    pub fn leave(&mut self, conn: u64) -> Option<usize> {
        let i = self.by_conn(conn)?;
        let seat = &mut self.0[i];
        seat.ready = false;
        if let Some(p) = &mut seat.phone {
            p.conn = None;
        }
        Some(i)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Difficulty {
    Easy,
    Medium,
    Hard,
}

impl Difficulty {
    pub const ALL: [Difficulty; 3] = [Difficulty::Easy, Difficulty::Medium, Difficulty::Hard];

    pub fn label(self) -> &'static str {
        match self {
            Difficulty::Easy => "Principiante",
            Difficulty::Medium => "Intermedio",
            Difficulty::Hard => "Avanzado",
        }
    }

    /// Elige un valor según el nivel.
    pub fn pick<T>(self, easy: T, medium: T, hard: T) -> T {
        match self {
            Difficulty::Easy => easy,
            Difficulty::Medium => medium,
            Difficulty::Hard => hard,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Movement {
    Parallel,
    Classic,
}

impl Movement {
    pub fn recommended(players: usize) -> Movement {
        if players >= 5 { Movement::Parallel } else { Movement::Classic }
    }
}

/// Lo que se decide en la sala antes de jugar.
#[derive(Resource, Clone, Debug)]
pub struct Lobby {
    pub game: Game,
    /// Personas que juegan (los primeros asientos).
    pub players: usize,
    pub fill_cpu: bool,
    pub difficulty: Difficulty,
    /// `None` = usar el recomendado para ese número de jugadores.
    pub movement: Option<Movement>,
}

impl Default for Lobby {
    fn default() -> Self {
        Self {
            game: Game::Mode(Mode::Island),
            players: 1,
            fill_cpu: true,
            difficulty: Difficulty::Medium,
            movement: None,
        }
    }
}

impl Lobby {
    /// Participantes totales, CPU incluidas. Nadie juega solo.
    pub fn total(&self) -> usize {
        if self.fill_cpu || self.players < 2 { self.players.max(MIN_FILLED) } else { self.players }
    }

    pub fn movement(&self) -> Movement {
        self.movement.unwrap_or(Movement::recommended(self.total()))
    }
}

#[derive(Clone, Debug)]
pub struct Player {
    pub spec: AvatarSpec,
    pub cpu: bool,
}

/// Partida en curso. El índice de jugador coincide con el de su asiento.
#[derive(Resource, Clone, Debug, Default)]
pub struct Session {
    pub players: Vec<Player>,
}

impl Session {
    pub fn start(lobby: &Lobby, seats: &Seats) -> Self {
        Self {
            players: (0..lobby.total())
                .map(|i| Player { spec: seats.0[i].spec.clone(), cpu: i >= lobby.players })
                .collect(),
        }
    }

    pub fn len(&self) -> usize {
        self.players.len()
    }

    pub fn name(&self, i: usize) -> &str {
        &self.players[i].spec.name
    }

    /// La CPU juega por sí misma y también por quien no está: sitios sin móvil conectado
    /// en los que nadie ha pulsado su tecla. Al jugador 1 se le supone ante el PC.
    pub fn automatic(&self, seats: &Seats, i: usize) -> bool {
        let s = &seats.0[i];
        let at_pc = s.keyboard || (i == 0 && s.phone.is_none());
        self.players[i].cpu || !(s.online() || at_pc)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seats() -> Seats {
        Seats::new(&AvatarLibrary::default())
    }

    #[test]
    fn seats_start_with_distinct_avatars() {
        let s = seats();
        let ids: std::collections::HashSet<_> = s.0.iter().map(|x| &x.spec.id).collect();
        assert_eq!(ids.len(), 8);
    }

    #[test]
    fn phones_take_and_recover_their_seat() {
        let mut s = seats();
        assert_eq!(s.join(1, "a"), Some(0));
        assert_eq!(s.join(2, "b"), Some(1));
        assert_eq!(s.leave(1), Some(0));
        assert_eq!((s.online(), s.span()), (1, 2));
        // Un móvil nuevo no le quita el sitio mientras queden libres.
        assert_eq!(s.join(3, "c"), Some(2));
        assert_eq!(s.join(4, "a"), Some(0));
        assert_eq!(s.by_conn(4), Some(0));
        assert_eq!(s.by_conn(1), None);
    }

    #[test]
    fn full_house_rejects_ninth_but_reuses_abandoned() {
        let mut s = seats();
        for i in 0..8 {
            assert_eq!(s.join(i, &format!("t{i}")), Some(i as usize));
        }
        assert_eq!(s.join(9, "extra"), None);
        s.leave(5);
        assert_eq!(s.join(10, "extra"), Some(5));
    }

    #[test]
    fn stale_disconnect_does_not_drop_a_reconnected_phone() {
        let mut s = seats();
        s.join(1, "a");
        s.join(2, "a"); // reconecta antes de que llegue la baja de la conexión vieja
        assert_eq!(s.leave(1), None);
        assert!(s.0[0].online());
    }

    #[test]
    fn lobby_totals_and_recommendation() {
        let mut l = Lobby::default();
        assert_eq!(l.total(), 4);
        l.fill_cpu = false;
        assert_eq!(l.total(), 4, "una persona sola siempre tiene rivales");
        l.players = 2;
        assert_eq!(l.total(), 2);
        l.fill_cpu = true;
        assert_eq!((l.total(), l.movement()), (4, Movement::Classic));
        l.players = 6;
        assert_eq!((l.total(), l.movement()), (6, Movement::Parallel));
        l.movement = Some(Movement::Classic);
        assert_eq!(l.movement(), Movement::Classic);
    }

    /// Nadie se queda parado: sin móvil ni tecla, el sitio lo juega la CPU.
    #[test]
    fn empty_seats_are_automatic_until_someone_claims_them() {
        let mut s = seats();
        let ses = Session::start(&Lobby { players: 4, ..default() }, &s);
        assert!(ses.players.iter().all(|p| !p.cpu));
        assert_eq!([0, 1, 2, 3].map(|i| ses.automatic(&s, i)), [false, true, true, true]);
        s.0[2].keyboard = true;
        s.join(7, "a");
        s.join(8, "b");
        assert_eq!([0, 1, 2, 3].map(|i| ses.automatic(&s, i)), [false, false, false, true]);
        // El jugador 1 pierde el móvil: juega la CPU hasta que pulse Espacio.
        s.leave(7);
        assert!(ses.automatic(&s, 0));
        s.0[0].keyboard = true;
        assert!(!ses.automatic(&s, 0));
    }

    #[test]
    fn session_marks_cpu_and_disconnected_as_automatic() {
        let mut s = seats();
        s.join(1, "a");
        s.join(2, "b");
        let l = Lobby { players: 3, ..default() };
        let ses = Session::start(&l, &s);
        assert_eq!(ses.len(), 4);
        assert!(!ses.automatic(&s, 0) && !ses.automatic(&s, 1));
        assert!(ses.automatic(&s, 2), "sin móvil ni teclado juega la CPU");
        assert!(ses.automatic(&s, 3));
        s.leave(2);
        assert!(ses.automatic(&s, 1));
    }
}
