//! Estado global: pantallas, ventanas superpuestas, asientos, sala y partida en curso.

use bevy::prelude::*;
use rand::Rng;
use rand::seq::SliceRandom;

use crate::avatar::{AvatarLibrary, AvatarSpec};
use crate::catalog::Mode;
use crate::geo::hex;
use crate::minigames::MinigameId;

pub const MAX_PLAYERS: usize = 8;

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
    /// Los otros modos de fiesta: Gira mundial, Trío de colores, la rueda y el bingo.
    Party,
    Minigame,
    Ceremony,
}

impl Screen {
    pub fn in_game(self) -> bool {
        matches!(self, Screen::Board | Screen::Party | Screen::Minigame | Screen::Ceremony)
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

    /// Participantes que hacen falta, CPU incluidas. En la isla no se compite en solitario.
    pub fn min_players(self) -> usize {
        match self {
            Game::Mode(_) => 2,
            Game::Minigame(m) => m.min_players(),
        }
    }

    /// Los juegos en pareja son cosa de dos: quien sobre, anima.
    pub fn max_players(self) -> usize {
        match self {
            Game::Mode(m) if Mode::PAIR.contains(&m) => 2,
            Game::Mode(_) => MAX_PLAYERS,
            Game::Minigame(m) => m.max_players(),
        }
    }

    /// Personas de verdad que hacen falta: el Test de la amistad no se hace con una máquina.
    pub fn min_humans(self) -> usize {
        if self == Game::Mode(Mode::Friendship) { 2 } else { 1 }
    }

    /// ¿Hay algo que ajustar antes de empezar?
    pub fn has_settings(self) -> bool {
        self != Game::Mode(Mode::Friendship)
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
    /// Carpeta de música y volúmenes.
    Music,
    /// La primera vez: ¿quieres añadir música?
    MusicPrompt,
    /// Hace falta otra persona para este modo.
    NeedTwo,
}

/// Ventana superpuesta activa, si la hay.
#[derive(Resource, Default, Deref, DerefMut)]
pub struct Modal(pub Option<Overlay>);

#[derive(Clone, Debug)]
pub struct Phone {
    /// Secreto que guarda el navegador para recuperar su asiento al reconectar.
    pub token: String,
    /// `conn_id` de su conexión activa; `None` mientras está desconectado.
    pub conn: Option<u64>,
    /// Cuándo se cortó, mientras dura el margen para volver. Hasta que se agota sigue contando
    /// como conectado: un microcorte no le quita el sitio ni mete a la CPU.
    pub lost_at: Option<f32>,
}

#[derive(Clone, Debug, Default)]
pub struct Seat {
    pub spec: AvatarSpec,
    pub phone: Option<Phone>,
    pub ready: bool,
    /// Alguien ha pulsado la tecla de este jugador en el PC.
    pub keyboard: bool,
    /// Su avatar se ha elegido a mano: el reparto de las CPU no lo cambia.
    pub picked: bool,
    /// Lo que llevaba puesto la persona de ese móvil cuando la CPU ocupó su sitio. Al volver,
    /// lo recupera.
    away: Option<AvatarSpec>,
}

impl Seat {
    pub fn online(&self) -> bool {
        self.phone.as_ref().is_some_and(|p| p.conn.is_some() || p.lost_at.is_some())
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

    /// Empieza una partida nueva: cada CPU estrena avatar, elegido al azar, sin repetirse entre
    /// ellas ni con las personas. Los elegidos a mano se quedan. `last` son los jugadores que se
    /// han visto hasta ahora: a sus CPU se las deja descansar, si hay de sobra.
    pub fn deal(&mut self, library: &AvatarLibrary, last: usize, rng: &mut impl Rng) {
        let idle: Vec<usize> = (0..MAX_PLAYERS).filter(|i| !self.human(*i) && !self.0[*i].picked).collect();
        let mut stale: Vec<String> = idle.iter().filter(|i| **i < last).map(|i| self.0[*i].spec.id.clone()).collect();
        // Si jugaban muchas, no todas: con las mismas dos tandas alternándose habría poca sorpresa.
        stale.shuffle(rng);
        stale.truncate(4);
        self.cast(library, &idle, &stale, rng);
    }

    /// CPU que se confundirían con otro jugador porque alguien se ha puesto su avatar.
    fn clashes(&self) -> Vec<usize> {
        let firm = |i: usize| self.human(i) || self.0[i].picked;
        (0..MAX_PLAYERS)
            .filter(|&i| !firm(i) && (0..MAX_PLAYERS).any(|j| j != i && (firm(j) || j < i) && self.0[j].spec.twin(&self.0[i].spec)))
            .collect()
    }

    /// Avatar al azar para un asiento.
    pub fn surprise(&mut self, i: usize, library: &AvatarLibrary, rng: &mut impl Rng) {
        let stale = [self.0[i].spec.id.clone()];
        self.cast(library, &[i], &stale, rng);
        self.0[i].picked = false;
    }

    fn cast(&mut self, library: &AvatarLibrary, idle: &[usize], stale: &[String], rng: &mut impl Rng) {
        let mut used: Vec<AvatarSpec> = (0..MAX_PLAYERS).filter(|i| !idle.contains(i)).map(|i| self.0[i].spec.clone()).collect();
        for &i in idle {
            let spec = library.anyone(&used, stale, rng);
            used.push(spec.clone());
            let seat = &mut self.0[i];
            let worn = std::mem::replace(&mut seat.spec, spec);
            if seat.phone.is_some() && !seat.online() && seat.away.is_none() {
                seat.away = Some(worn);
            }
        }
    }

    pub fn online(&self) -> usize {
        self.0.iter().filter(|s| s.online()).count()
    }

    /// ¿Se sienta aquí una persona? Cuenta quien tiene el móvil conectado, quien ha pulsado
    /// su tecla y, si nadie ha cogido el sitio 1 con un móvil, quien está ante el PC.
    pub fn human(&self, i: usize) -> bool {
        let claimed = |s: &Seat| s.online() || s.keyboard;
        claimed(&self.0[i]) || (i == 0 && (self.0[0].phone.is_none() || !self.0.iter().any(claimed)))
    }

    /// Personas que van a jugar: siempre hay al menos una.
    pub fn humans(&self) -> usize {
        (0..MAX_PLAYERS).filter(|i| self.human(*i)).count()
    }

    /// Asientos necesarios para que quepan todas las personas donde están sentadas.
    pub fn span(&self) -> usize {
        (0..MAX_PLAYERS).rfind(|i| self.human(*i)).map_or(1, |i| i + 1)
    }

    /// Junta a las personas en los primeros asientos, sin cambiar su orden.
    pub fn compact(&mut self) {
        let human: Vec<bool> = (0..MAX_PLAYERS).map(|i| self.human(i)).collect();
        let mut order: Vec<usize> = (0..MAX_PLAYERS).collect();
        order.sort_by_key(|i| !human[*i]);
        self.0 = std::array::from_fn(|k| self.0[order[k]].clone());
    }

    /// Resumen de la mesa: «2 móviles + 1 CPU = 3 jugadores».
    pub fn summary(&self, total: usize) -> String {
        let phones = self.online();
        let keys = self.humans() - phones;
        let mut parts = Vec::new();
        if phones > 0 {
            parts.push(format!("{phones} {}", if phones == 1 { "móvil" } else { "móviles" }));
        }
        if keys > 0 {
            parts.push(format!("{keys} en el PC"));
        }
        let cpu = total.saturating_sub(phones + keys);
        if cpu > 0 {
            parts.push(format!("{cpu} CPU"));
        }
        format!("{} = {total} {}", parts.join(" + "), if total == 1 { "jugador" } else { "jugadores" })
    }

    /// Número de cada CPU entre las de su partida, empezando por 1. `None` si es una persona.
    pub fn cpu_number(&self, i: usize) -> Option<usize> {
        (!self.human(i)).then(|| (0..=i).filter(|k| !self.human(*k)).count())
    }

    /// Cómo se llama a un asiento: «J1» o «CPU 2».
    pub fn label(&self, i: usize) -> String {
        self.cpu_number(i).map_or(format!("J{}", i + 1), |n| format!("CPU {n}"))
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
        // Quien vuelve de un microcorte sigue tan listo como estaba.
        let back = s[i].phone.as_ref().is_some_and(|p| p.token == token);
        let blip = s[i].online() && back;
        // Y recupera su avatar, si mientras tanto jugaba otro por él.
        if let Some(own) = s[i].away.take().filter(|_| back) {
            s[i].spec = own;
        }
        s[i].picked &= back;
        s[i].phone = Some(Phone { token: token.into(), conn: Some(conn), lost_at: None });
        s[i].ready &= blip;
        Some(i)
    }

    /// `conn_id` de la conexión activa de ese `player_token`, si la tiene.
    pub fn conn_of(&self, token: &str) -> Option<u64> {
        self.0.iter().filter_map(|s| s.phone.as_ref()).find(|p| p.token == token)?.conn
    }

    /// Se ha cortado una conexión: su asiento queda guardado hasta `release`. Si esa conexión
    /// ya no es la activa de ningún asiento, no toca nada.
    pub fn hold(&mut self, conn: u64, now: f32) -> Option<usize> {
        let i = self.by_conn(conn)?;
        if let Some(p) = &mut self.0[i].phone {
            (p.conn, p.lost_at) = (None, Some(now));
        }
        Some(i)
    }

    /// Da por desconectados a quienes llevan más de `grace` segundos sin volver.
    pub fn release(&mut self, now: f32, grace: f32) -> Vec<usize> {
        let mut gone = Vec::new();
        for (i, seat) in self.0.iter_mut().enumerate() {
            if let Some(p) = &mut seat.phone
                && p.lost_at.is_some_and(|t| now - t > grace)
            {
                p.lost_at = None;
                seat.ready = false;
                gone.push(i);
            }
        }
        gone
    }

    /// Desconecta en el acto, sin margen.
    #[cfg(test)]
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

/// Travesías de Barco balancín.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum Voyage {
    #[default]
    Calm,
    Sunset,
    Storm,
    /// Contrarreloj: se abre al superar la tormenta.
    TimeTrial,
}

impl Voyage {
    pub const ALL: [Voyage; 4] = [Voyage::Calm, Voyage::Sunset, Voyage::Storm, Voyage::TimeTrial];

    pub fn label(self) -> &'static str {
        match self {
            Voyage::Calm => "Principiante",
            Voyage::Sunset => "Intermedio",
            Voyage::Storm => "Experto",
            Voyage::TimeTrial => "Contrarreloj",
        }
    }
}

/// Lo que se decide en la sala antes de jugar.
#[derive(Resource, Clone, Debug)]
pub struct Lobby {
    pub game: Game,
    /// Participantes en total. Los que no sean personas son CPU, ni una más ni una menos.
    pub players: usize,
    pub difficulty: Difficulty,
    /// `None` = usar el recomendado para ese número de jugadores.
    pub movement: Option<Movement>,
    /// Series de Trío de colores: 3 o 5.
    pub series: usize,
    /// Travesía de Barco balancín.
    pub voyage: Voyage,
    /// El azar con el que se repartirá la próxima partida. Se decide al prepararla, y así el
    /// ensayo monta justo lo que va a salir.
    pub luck: u64,
}

impl Default for Lobby {
    fn default() -> Self {
        Self {
            game: Game::Mode(Mode::Island),
            players: 4,
            difficulty: Difficulty::Medium,
            movement: None,
            series: 3,
            voyage: Voyage::Calm,
            luck: 0,
        }
    }
}

impl Lobby {
    /// ¿Se juega a Isla Aventura? Los demás modos llevan su propia cuenta.
    pub fn on_island(&self) -> bool {
        self.game == Game::Mode(Mode::Island)
    }

    /// El total más pequeño que se puede elegir: caben todas las personas y el juego.
    pub fn least(&self, seats: &Seats) -> usize {
        seats.humans().max(self.game.min_players()).min(self.game.max_players())
    }

    /// Cuántos jugarían ahora mismo a otro juego.
    pub fn total_for(&self, game: Game, seats: &Seats) -> usize {
        let most = game.max_players();
        self.players.clamp(seats.humans().max(game.min_players()).min(most), most)
    }

    /// Ajusta el total a la gente que hay y, si no caben donde están, los junta. Sin
    /// cambios no toca nada, para no redibujar.
    pub fn fit(lobby: &mut Mut<Lobby>, seats: &mut Mut<Seats>) {
        let n = lobby.total_for(lobby.game, seats);
        if n != lobby.players {
            lobby.players = n;
        }
        // En un juego de dos puede haber más gente que sitios: esos miran.
        if seats.span() > n.max(seats.humans()) {
            seats.compact();
        }
    }

    pub fn movement(&self) -> Movement {
        self.movement.unwrap_or(Movement::recommended(self.players))
    }
}

/// La sala siempre cuadra: si se conecta otro móvil, hay sitio para él, y si alguien se pone el
/// avatar de una CPU, esa CPU se busca otro.
pub fn fit_lobby(screen: Res<State<Screen>>, library: Res<AvatarLibrary>, mut lobby: ResMut<Lobby>, mut seats: ResMut<Seats>) {
    if !screen.get().in_game() {
        Lobby::fit(&mut lobby.reborrow(), &mut seats.reborrow());
        let twins = seats.clashes();
        if !twins.is_empty() {
            seats.cast(&library, &twins, &[], &mut rand::rng());
        }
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
            players: (0..lobby.players)
                .map(|i| Player { spec: seats.0[i].spec.clone(), cpu: !seats.human(i) })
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
    fn a_short_cut_keeps_the_seat_until_the_grace_runs_out() {
        let mut s = seats();
        s.join(1, "a");
        s.join(2, "b");
        s.0[1].ready = true;
        assert_eq!(s.hold(2, 10.0), Some(1));
        assert_eq!((s.0[1].online(), s.by_conn(2), s.conn_of("b")), (true, None, None));
        assert!(s.release(14.0, 5.0).is_empty());
        // Vuelve a tiempo: mismo sitio, y seguía listo.
        assert_eq!(s.join(3, "b"), Some(1));
        assert!(s.0[1].ready && s.release(99.0, 5.0).is_empty());
        // Y si no vuelve, su sitio queda libre para otro.
        s.hold(3, 100.0);
        assert_eq!(s.release(105.1, 5.0), [1]);
        assert!(!s.0[1].online() && !s.0[1].ready);
        assert_eq!(s.join(4, "b"), Some(1));
    }

    /// Reparto de una partida de `total` con esos móviles: (personas, CPU).
    fn table(phones: u64, total: usize) -> (usize, usize) {
        let mut world = World::new();
        let mut s = seats();
        for i in 0..phones {
            s.join(i, &format!("t{i}"));
        }
        world.insert_resource(s);
        world.insert_resource(Lobby { players: total, ..default() });
        world.resource_scope(|w, mut l: Mut<Lobby>| Lobby::fit(&mut l, &mut w.resource_mut::<Seats>()));
        let ses = Session::start(world.resource::<Lobby>(), world.resource::<Seats>());
        let cpu = ses.players.iter().filter(|p| p.cpu).count();
        // Todas las personas juegan de verdad, y las CPU llevan nombre y aspecto propios.
        let s = world.resource::<Seats>();
        assert!((0..ses.len()).all(|i| ses.automatic(s, i) == ses.players[i].cpu));
        let names: std::collections::HashSet<_> = ses.players.iter().map(|p| &p.spec.name).collect();
        assert_eq!(names.len(), ses.len());
        (ses.len() - cpu, cpu)
    }

    #[test]
    fn cpu_fills_exactly_what_is_missing() {
        assert_eq!(table(2, 3), (2, 1));
        assert_eq!(table(2, 2), (2, 0), "sin CPU de más");
        assert_eq!(table(1, 4), (1, 3));
        assert_eq!(table(0, 4), (1, 3), "solo el PC");
        assert_eq!(table(3, 6), (3, 3));
        assert_eq!(table(8, 8), (8, 0));
        // Con más móviles que sitios, el total sube hasta que caben todos.
        assert_eq!(table(5, 2), (5, 0));
        for phones in 0..=8 {
            for n in 2..=8 {
                let people = (phones as usize).max(1);
                assert_eq!(table(phones, n), (people, n.max(people) - people), "{phones} móviles y {n} jugadores");
            }
        }
    }

    #[test]
    fn the_summary_says_who_plays() {
        let mut s = seats();
        assert_eq!(s.summary(4), "1 en el PC + 3 CPU = 4 jugadores");
        s.join(1, "a");
        s.join(2, "b");
        assert_eq!(s.summary(3), "2 móviles + 1 CPU = 3 jugadores");
        assert_eq!(s.summary(2), "2 móviles = 2 jugadores");
        assert_eq!([0, 1, 2, 3].map(|i| s.label(i)), ["J1", "J2", "CPU 1", "CPU 2"]);
        s.0[2].keyboard = true;
        assert_eq!(s.summary(4), "2 móviles + 1 en el PC + 1 CPU = 4 jugadores");
    }

    /// Si se va alguien de en medio, los demás se corren solo cuando no queda otra.
    #[test]
    fn people_move_up_when_the_table_shrinks() {
        let mut world = World::new();
        let mut s = seats();
        for (c, t) in [(1, "a"), (2, "b"), (3, "c")] {
            s.join(c, t);
        }
        s.leave(1);
        world.insert_resource(s);
        world.insert_resource(Lobby { players: 3, ..default() });
        let mut fit = |n: usize| {
            world.resource_mut::<Lobby>().players = n;
            world.resource_scope(|w, mut l: Mut<Lobby>| Lobby::fit(&mut l, &mut w.resource_mut::<Seats>()));
            let s = world.resource::<Seats>();
            (s.by_conn(2), s.by_conn(3), world.resource::<Lobby>().players)
        };
        assert_eq!(fit(3), (Some(1), Some(2), 3));
        assert_eq!(fit(2), (Some(0), Some(1), 2));
    }

    #[test]
    fn movement_is_recommended_by_the_total() {
        let mut l = Lobby::default();
        assert_eq!((l.players, l.movement()), (4, Movement::Classic));
        l.players = 6;
        assert_eq!(l.movement(), Movement::Parallel);
        l.movement = Some(Movement::Classic);
        assert_eq!(l.movement(), Movement::Classic);
    }

    fn names(s: &Seats, n: usize) -> Vec<String> {
        s.0[..n].iter().map(|x| x.spec.name.clone()).collect()
    }

    /// Cada partida, CPU nuevas: ni repetidas ni iguales que una persona.
    #[test]
    fn every_game_deals_different_cpus() {
        let library = AvatarLibrary::default();
        let mut rng = rand::rng();
        let mut s = seats();
        s.join(1, "a");
        s.join(2, "b");
        s.0[1].spec = library.avatars[9].clone();
        let mut seen = std::collections::HashSet::new();
        for _ in 0..60 {
            let before = names(&s, 5);
            s.deal(&library, 5, &mut rng);
            let now = names(&s, 8);
            assert_eq!(now[..2], ["Javier".to_string(), "Vega".into()], "las personas no cambian");
            assert!(now[2..5].iter().all(|n| !before.contains(n)), "no repiten las de la partida anterior");
            assert_eq!(now.iter().collect::<std::collections::HashSet<_>>().len(), 8);
            seen.extend(now);
        }
        assert_eq!(seen.len(), 16, "tarde o temprano salen todos");
        // Con la mesa llena tampoco falta nadie.
        for _ in 0..60 {
            let before = names(&s, 8);
            s.deal(&library, 8, &mut rng);
            assert!(s.clashes().is_empty() && names(&s, 8) != before);
        }
    }

    #[test]
    fn a_cpu_dressed_by_hand_stays_and_twins_move_away() {
        let library = AvatarLibrary::default();
        let mut rng = rand::rng();
        let mut s = seats();
        s.0[2].spec = library.avatars[12].clone();
        s.0[2].picked = true;
        for _ in 0..30 {
            s.deal(&library, 4, &mut rng);
            assert_eq!(s.0[2].spec, library.avatars[12]);
            assert!(s.clashes().is_empty());
        }
        // El jugador 1 se pone lo que lleva una CPU: es ella la que cambia.
        s.0[0].spec = s.0[1].spec.clone();
        assert_eq!(s.clashes(), [1]);
        s.cast(&library, &[1], &[], &mut rng);
        assert!(s.clashes().is_empty());
        // «Al azar» la devuelve al reparto.
        s.surprise(2, &library, &mut rng);
        assert!(s.0[2].spec != library.avatars[12] && !s.0[2].picked);
    }

    #[test]
    fn small_libraries_borrow_from_the_factory() {
        let mut rng = rand::rng();
        let mut library = AvatarLibrary::default();
        let me = AvatarSpec { id: "m-1".into(), name: "Mercedes".into(), hair: 5, body: 1, ..default() };
        library.avatars = vec![me.clone()];
        let mut s = Seats::new(&library);
        assert_eq!(s.0[0].spec, me);
        for _ in 0..40 {
            s.deal(&library, 8, &mut rng);
            let unique: std::collections::HashSet<_> = names(&s, 8).into_iter().collect();
            assert_eq!(unique.len(), 8, "ni otra Mercedes");
        }
        // Lo suyo tiene preferencia sobre lo de fábrica.
        library.avatars = (0..7).map(|i| AvatarSpec { id: format!("m-{i}"), name: format!("Prima {i}"), hair: i, ..me.clone() }).collect();
        let mut s = Seats::new(&library);
        s.deal(&library, 1, &mut rng);
        assert_eq!(s.0.iter().filter(|x| x.spec.name.starts_with("Prima")).count(), 7);
    }

    /// Quien se va deja su sitio a una CPU cualquiera, y al volver recupera su avatar.
    #[test]
    fn a_returning_phone_gets_its_avatar_back() {
        let library = AvatarLibrary::default();
        let mut rng = rand::rng();
        let mut s = seats();
        s.join(1, "a");
        s.join(2, "b");
        s.0[1].spec = library.avatars[11].clone();
        s.leave(2);
        s.deal(&library, 3, &mut rng);
        s.deal(&library, 3, &mut rng);
        s.join(3, "b");
        assert_eq!(s.0[1].spec, library.avatars[11]);
        // Si el sitio lo coge otra persona, no hereda nada.
        s.leave(3);
        s.deal(&library, 3, &mut rng);
        (4..10).for_each(|c| { s.join(c, &format!("t{c}")); });
        let cpu = s.0[1].spec.clone();
        assert_eq!(s.join(20, "z"), Some(1));
        assert_eq!(s.0[1].spec, cpu);
    }

    /// Quien pierde el móvil a media partida no deja a nadie esperando.
    #[test]
    fn the_cpu_covers_for_lost_phones() {
        let mut s = seats();
        s.join(7, "a");
        s.join(8, "b");
        let ses = Session::start(&Lobby { players: 3, ..default() }, &s);
        assert_eq!([0, 1, 2].map(|i| ses.automatic(&s, i)), [false, false, true]);
        s.leave(8);
        assert!(ses.automatic(&s, 1));
        // El jugador 1 pierde el móvil: juega la CPU hasta que pulse Espacio.
        s.leave(7);
        assert!(ses.automatic(&s, 0));
        s.0[0].keyboard = true;
        assert!(!ses.automatic(&s, 0));
    }
}
