//! Puente entre el servidor y el juego: aplica lo que llega de los móviles y les
//! envía la vista que toca cuando cambia.

use std::collections::HashMap;

use bevy::prelude::*;

use super::outbox::{End, Outbox};
use super::protocol::*;
use super::server::NetEvent;
use super::{Inbox, NetInfo};
use super::protocol::Button;
use super::menu::{Menu, screen_name};
use crate::avatar::{AvatarLibrary, AvatarSpec};
use crate::board::skip::{Offer, What};
use crate::input::{Motion, Nav, Pick, Press};
use crate::minigames::Run;
use crate::music::{Music, Settings};
use crate::state::*;
use crate::ui::{Activate, UiAction, UiPrefs};

/// Segundos entre dos reacciones de la misma persona.
const EMOTE_PAUSE: f32 = 2.0;

/// Margen para volver tras un corte antes de que la CPU coja el mando, en partida y fuera.
const GRACE_PLAYING: f32 = 10.0;
const GRACE_MENU: f32 = 4.0;
/// Separación mínima entre dos envíos de lo que cambia sin parar: textos de un mando y fichas
/// en movimiento. Unos 12 por segundo; lo demás sale en el acto.
const FLOW_GAP: f32 = 0.08;

struct Conn {
    out: Outbox,
    /// Lo último que se le ha mandado, para no repetir.
    view: Option<(PhoneView, Vec<Button>, (bool, bool))>,
    view_at: f32,
    board: Option<BoardState>,
    board_at: f32,
    /// Asiento que se le ha dicho que tiene. Al juntar la mesa puede cambiar.
    seat: Option<usize>,
}

impl Conn {
    fn send(&self, m: ServerMsg) {
        self.out.send(&m);
    }
}

/// Cuando se mandan las vistas: quien las escriba, que lo haga antes.
#[derive(SystemSet, Clone, Debug, PartialEq, Eq, Hash)]
pub struct SendViews;

#[derive(Resource, Default)]
struct Conns(HashMap<u64, Conn>);

/// Vista de cada asiento durante la partida. La rellenan tablero, minijuegos y ceremonia;
/// en los menús se calcula aquí.
#[derive(Resource, Default)]
pub struct PhoneViews(pub [Option<PhoneView>; MAX_PLAYERS]);

/// Tablero para los minimapas: el trazado, fijo, y la situación. Lo rellena el tablero.
#[derive(Resource, Default)]
pub struct BoardFeed {
    pub map: Option<BoardMap>,
    pub state: Option<BoardState>,
}

/// Hace vibrar el móvil de un asiento.
#[derive(Message, Clone, Copy, Debug, PartialEq)]
pub struct Buzz(pub usize, pub Haptic);

/// Un jugador ha mandado una reacción: índice de `EMOTES`.
#[derive(Message, Clone, Copy, Debug, PartialEq)]
pub struct Emote(pub usize, pub usize);

/// Un asiento ha estrenado avatar: el pedestal lo celebra con un saltito.
#[derive(Message, Clone, Copy, Debug)]
pub struct AvatarChanged(pub usize);

pub fn plugin(app: &mut App) {
    app.init_resource::<Conns>()
        .init_resource::<PhoneViews>()
        .init_resource::<BoardFeed>()
        .add_message::<AvatarChanged>()
        .add_message::<Buzz>()
        .add_message::<Emote>()
        .add_systems(PreUpdate, (receive, fit_lobby, welcome).chain().before(crate::input::keyboard))
        .add_systems(PostUpdate, (menu_views, crate::transition::phones, send_views, send_board, send_buzz, send_library).chain().in_set(SendViews));
}

/// El móvil que manda en los menús: el del jugador 1 o, si falta, el primero conectado.
pub fn host(seats: &Seats) -> Option<usize> {
    seats.0.iter().position(Seat::online)
}

fn new_token() -> String {
    format!("{:032x}", rand::random::<u128>())
}

/// Identificador del avatar propio de un móvil. No revela el token completo.
fn own_avatar_id(token: &str) -> String {
    format!("m-{}", &token[..token.len().min(10)])
}

fn receive(
    inbox: Res<Inbox>,
    mut conns: ResMut<Conns>,
    mut seats: ResMut<Seats>,
    mut library: ResMut<AvatarLibrary>,
    mut motion: ResMut<Motion>,
    screen: Res<State<Screen>>,
    session: Res<Session>,
    modal: Res<Modal>,
    run: Option<Res<Run>>,
    time: Res<Time<Real>>,
    mut quiet: Local<[f32; MAX_PLAYERS]>,
    mut nav: MessageWriter<Nav>,
    mut press: MessageWriter<Press>,
    mut pick: MessageWriter<Pick>,
    mut actions: MessageWriter<Activate>,
    (mut emotes, mut changed): (MessageWriter<Emote>, MessageWriter<AvatarChanged>),
) {
    let now = time.elapsed_secs();
    while let Ok(event) = inbox.0.try_recv() {
        let (conn, msg) = match event {
            NetEvent::Open { conn, out } => {
                conns.0.insert(conn, Conn { out, view: None, view_at: 0.0, board: None, board_at: 0.0, seat: None });
                continue;
            }
            NetEvent::Closed { conn } => {
                conns.0.remove(&conn);
                // Solo cuenta si era la conexión activa de alguien: una vieja que muere tarde
                // no echa a la que la sustituyó.
                if let Some(i) = seats.bypass_change_detection().hold(conn, now) {
                    info!("Jugador {}: se ha cortado su conexión (conn_id={conn}); se le guarda el sitio", i + 1);
                    // Sin móvil no se inclina ni se agita nada.
                    motion.tilt[i] = Vec2::ZERO;
                    motion.shake[i] = 0.0;
                    motion.hold[i] = false;
                }
                continue;
            }
            NetEvent::Msg { conn, msg } => (conn, msg),
        };
        if let ClientMsg::Hello { token, hidden } = msg {
            // Se saluda una vez por conexión, y las ya sustituidas no tienen nada que decir.
            if !conns.0.contains_key(&conn) || seats.by_conn(conn).is_some() {
                continue;
            }
            let valid = token.len() == 32 && token.bytes().all(|b| b.is_ascii_hexdigit());
            let token = if valid { token } else { new_token() };
            let previous = seats.conn_of(&token);
            // Los `conn_id` solo crecen: un saludo rezagado de una conexión anterior no le
            // quita el sitio a la buena. Tampoco una pestaña olvidada a la que está en la mano.
            if let Some(active) = previous.filter(|p| *p > conn || hidden) {
                info!("conn_id={conn} llega {}: sigue activa conn_id={active}", if hidden { "de una pestaña que no se ve" } else { "con retraso" });
                drop_conn(&mut conns, conn, End::Replaced);
                continue;
            }
            let back = seats.0.iter().any(|s| s.phone.as_ref().is_some_and(|p| p.token == token));
            let Some(i) = seats.join(conn, &token) else {
                if let Some(c) = conns.0.get(&conn) {
                    c.send(ServerMsg::Full);
                }
                info!("Sin asientos para conn_id={conn}");
                drop_conn(&mut conns, conn, End::Full);
                continue;
            };
            if let Some(old) = previous {
                info!("Jugador {}: conn_id={old} sustituida por conn_id={conn} con el mismo player_token", i + 1);
                drop_conn(&mut conns, old, End::Replaced);
            }
            // Quien vuelve conserva lo que llevaba puesto; quien estrena sitio recupera el
            // avatar que se hizo otro día.
            if !back && let Some(a) = library.avatars.iter().find(|a| a.id == own_avatar_id(&token)) {
                seats.0[i].spec = a.clone();
            }
            info!("Jugador {} {} (conn_id={conn})", i + 1, if back { "ha vuelto con su player_token" } else { "conectado" });
            changed.write(AvatarChanged(i));
            continue;
        }
        let Some(i) = seats.by_conn(conn) else { continue };
        match msg {
            ClientMsg::Hello { .. } => unreachable!(),
            ClientMsg::Avatar { mut avatar } => {
                let token = seats.0[i].phone.as_ref().map(|p| p.token.clone()).unwrap_or_default();
                avatar.id = own_avatar_id(&token);
                avatar.sanitize();
                // Quien ya llevara este mismo avatar también estrena los cambios.
                let worn: Vec<usize> = (0..MAX_PLAYERS).filter(|j| *j == i || seats.0[*j].spec.id == avatar.id).collect();
                for j in worn {
                    seats.0[j].spec = avatar.clone();
                    changed.write(AvatarChanged(j));
                }
                library.upsert(avatar);
            }
            ClientMsg::Choose { id } => {
                if let Some(a) = library.avatars.iter().find(|a| a.id == id) {
                    seats.0[i].spec = a.clone();
                    changed.write(AvatarChanged(i));
                }
            }
            ClientMsg::Nav { dir } => {
                if host(&seats) == Some(i) {
                    nav.write(match dir {
                        NavDir::Up => Nav::Up,
                        NavDir::Down => Nav::Down,
                        NavDir::Left => Nav::Left,
                        NavDir::Right => Nav::Right,
                        NavDir::Ok => Nav::Ok,
                        NavDir::Back => Nav::Back,
                    });
                }
            }
            ClientMsg::Action { id } => {
                // Solo valen los botones que ese móvil tiene ahora mismo en pantalla.
                let offered = conns.0.get(&conn).and_then(|c| c.view.as_ref()).and_then(|(view, tools, _)| {
                    view.buttons().into_iter().chain(tools).find(|b| b.id == id && !b.soon).and_then(|b| b.action.clone())
                });
                if let Some(a) = offered.filter(|_| host(&seats) == Some(i)) {
                    actions.write(Activate(a));
                }
            }
            ClientMsg::Emote { id } => {
                let place = *screen.get() == Screen::Board || cheering(*screen.get(), run.as_deref(), i);
                let playing = place && i < session.len() && modal.is_none();
                if playing && (id as usize) < EMOTES.len() && now >= quiet[i] {
                    quiet[i] = now + EMOTE_PAUSE;
                    emotes.write(Emote(i, id as usize));
                }
            }
            ClientMsg::Ready { ready } => seats.0[i].ready = ready,
            ClientMsg::Press => {
                press.write(Press(i));
            }
            ClientMsg::Shake { power } => {
                // Agitar solo cuenta cuando se está pidiendo tirar el dado.
                let rolling = conns.0.get(&conn).and_then(|c| c.view.as_ref()).is_some_and(|v| v.0.shakes());
                if rolling && power > 0.0 {
                    press.write(Press(i));
                }
            }
            ClientMsg::Pick { key } => {
                // Solo cuentan las teclas del mando que tiene ahora en la mano.
                if conns.0.get(&conn).and_then(|c| c.view.as_ref()).is_some_and(|v| v.0.accepts(key)) {
                    pick.write(Pick(i, key));
                }
            }
            ClientMsg::Sensors { tilt_x, tilt_y, shake_intensity, shake_pulse } => {
                let clean = |v: f32| if v.is_finite() { v.clamp(-1.0, 1.0) } else { 0.0 };
                motion.tilt[i] = Vec2::new(clean(tilt_x), clean(tilt_y));
                motion.shake[i] = if shake_intensity.is_finite() { shake_intensity.clamp(0.0, 80.0) } else { 0.0 };
                // Una sacudida vale lo mismo que un toque, donde se pide agitar.
                let shaking = matches!(conns.0.get(&conn).and_then(|c| c.view.as_ref()), Some((PhoneView::Pad { pad: Pad::Shake { .. } | Pad::Flick { .. } | Pad::Rope { .. }, enabled: true, .. }, ..)));
                if shake_pulse && shaking {
                    press.write(Press(i));
                }
            }
            ClientMsg::Aim { x, y, tap } => {
                let aiming = matches!(conns.0.get(&conn).and_then(|c| c.view.as_ref()), Some((PhoneView::Pad { pad, enabled: true, .. }, ..)) if pad.aims());
                if aiming && x.is_finite() && y.is_finite() {
                    motion.aim[i] = Vec2::new(x, y).clamp(-Vec2::ONE, Vec2::ONE);
                    if tap {
                        press.write(Press(i));
                    }
                }
            }
            // Soltar vale siempre: nadie se queda corriendo solo.
            ClientMsg::Hold { on } => {
                motion.hold[i] = on && matches!(conns.0.get(&conn).and_then(|c| c.view.as_ref()), Some((PhoneView::Pad { pad, enabled: true, .. }, ..)) if pad.holds());
            }
        }
    }
    let grace = if screen.get().in_game() { GRACE_PLAYING } else { GRACE_MENU };
    for i in seats.bypass_change_detection().release(now, grace) {
        info!("Jugador {} desconectado: no ha vuelto en {grace} s", i + 1);
        seats.set_changed();
    }
}

/// En un duelo, quien no se bate puede animar con sus reacciones.
fn cheering(screen: Screen, run: Option<&Run>, i: usize) -> bool {
    screen == Screen::Minigame && run.is_some_and(|r| r.spectator(i))
}

fn drop_conn(conns: &mut Conns, conn: u64, end: End) {
    if let Some(c) = conns.0.remove(&conn) {
        c.out.close(end);
    }
}

/// Da a cada móvil su asiento al llegar y cada vez que cambia de sitio.
fn welcome(net: Res<NetInfo>, seats: Res<Seats>, library: Res<AvatarLibrary>, mut conns: ResMut<Conns>) {
    for (i, seat) in seats.0.iter().enumerate() {
        let Some(phone) = &seat.phone else { continue };
        let Some(c) = phone.conn.and_then(|id| conns.bypass_change_detection().0.get_mut(&id)) else { continue };
        if c.seat != Some(i) {
            c.seat = Some(i);
            // Con otro número cambian el color y puede que el papel: se le manda todo.
            c.view = None;
            c.send(ServerMsg::Welcome { seat: i, color: PLAYER_HEX[i], token: phone.token.clone(), fields: field_infos(), look: look_info(), secure: net.secure_port });
            c.send(avatars_msg(&seat.spec, &library));
        }
    }
}

fn avatars_msg(mine: &AvatarSpec, library: &AvatarLibrary) -> ServerMsg {
    ServerMsg::Avatars { mine: mine.clone(), library: library.avatars.clone() }
}

fn menu_views(
    screen: Res<State<Screen>>,
    lobby: Res<Lobby>,
    seats: Res<Seats>,
    library: Res<AvatarLibrary>,
    prefs: Res<UiPrefs>,
    settings: Res<Settings>,
    (music, records): (Option<Res<Music>>, Option<Res<crate::storage::Records>>),
    net: Res<NetInfo>,
    session: Res<Session>,
    modal: Res<Modal>,
    mut views: ResMut<PhoneViews>,
) {
    let host = host(&seats);
    let boss = host.map_or(String::new(), |h| seats.0[h].spec.name.clone());
    let menu = || Menu { screen: *screen.get(), overlay: modal.0, lobby: &lobby, seats: &seats, library: &library, prefs: &prefs, settings: &settings, trial: records.as_ref().is_some_and(|r| r.boat_expert), music: music.as_ref().map_or(String::new(), |m| m.status()), secure: net.secure() }.view();
    let wait = |title: &str, text: String, edit: bool| PhoneView::Wait { title: title.into(), text, edit };
    for i in 0..MAX_PLAYERS {
        if !seats.0[i].online() {
            continue;
        }
        let is_host = host == Some(i);
        if screen.get().in_game() {
            // Lo demás lo escriben el tablero, los minijuegos y la ceremonia.
            if modal.is_some() {
                views.0[i] = Some(if is_host { menu() } else { wait("Pausa", format!("{boss} ha parado la partida un momento."), false) });
            } else if i >= session.len() {
                views.0[i] = Some(wait("¡Partida en marcha!", "Entrarás en la próxima. Mientras tanto, ¡anima!".into(), true));
            }
            continue;
        }
        views.0[i] = Some(match screen.get() {
            _ if is_host => menu(),
            Screen::Players | Screen::Avatars | Screen::Config => PhoneView::Lobby {
                title: lobby.game.title().into(),
                text: format!("{boss} está preparando la partida. {}", seats.summary(lobby.players)),
                ready: seats.0[i].ready,
            },
            s => wait("¡Estás dentro!", format!("{boss} está en {}.", screen_name(*s)), true),
        });
    }
}

/// Atajos del anfitrión durante la partida.
fn tools(screen: Screen, skip: Option<What>) -> Vec<Button> {
    let mut v = Vec::new();
    if let Some(what) = skip {
        v.push(Button::new("skip", what.label(), UiAction::Skip).style("verde"));
    }
    if screen == Screen::Board {
        v.push(Button::new("isle", "Ver isla", UiAction::ToggleIsle).style("azul"));
    }
    if screen.in_game() {
        v.push(Button::new("pause", "Pausa", UiAction::Open(Overlay::Pause)).style("gris"));
    }
    v
}

fn send_views(screen: Res<State<Screen>>, run: Option<Res<Run>>, session: Res<Session>, modal: Res<Modal>, seats: Res<Seats>, views: Res<PhoneViews>, time: Res<Time<Real>>, mut conns: ResMut<Conns>, transit: Option<Res<crate::transition::Transit>>, skip: Option<Res<Offer>>) {
    let open = transit.is_none_or(|t| t.settled());
    let clock = time.elapsed_secs();
    let host = host(&seats);
    for (i, (seat, view)) in seats.0.iter().zip(&views.0).enumerate() {
        let conn = seat.phone.as_ref().and_then(|p| p.conn).and_then(|id| conns.0.get_mut(&id));
        let (Some(c), Some(v)) = (conn, view) else { continue };
        let tools = if host == Some(i) && modal.is_none() && open { tools(*screen.get(), skip.as_ref().and_then(|s| s.0)) } else { vec![] };
        let board = *screen.get() == Screen::Board && open && modal.is_none() && i < session.len();
        let cheer = modal.is_none() && open && i < session.len() && cheering(*screen.get(), run.as_deref(), i);
        let now = (v.clone(), tools, (board, cheer));
        if c.view.as_ref() == Some(&now) {
            continue;
        }
        // Lo que se queda esperando no se pierde: en cuanto toca, sale lo último que haya.
        let flow = c.view.as_ref().is_some_and(|(v, tools, board)| now.0.only_text_changed(v) && (tools, board) == (&now.1, &now.2));
        if flow && clock - c.view_at < FLOW_GAP {
            continue;
        }
        c.send(ServerMsg::View { view: now.0.clone(), tools: now.1.clone(), board, cheer });
        (c.view, c.view_at) = (Some(now), clock);
    }
}

/// Manda a cada móvil el tablero la primera vez y, después, solo cuando cambia.
fn send_board(feed: Res<BoardFeed>, seats: Res<Seats>, time: Res<Time<Real>>, mut conns: ResMut<Conns>) {
    let clock = time.elapsed_secs();
    let (Some(map), Some(state)) = (&feed.map, &feed.state) else { return };
    for seat in &seats.0 {
        let Some(c) = seat.phone.as_ref().and_then(|p| p.conn).and_then(|id| conns.bypass_change_detection().0.get_mut(&id)) else { continue };
        if c.board.is_none() {
            c.send(ServerMsg::BoardMap(map.clone()));
        }
        let flow = c.board.as_ref().is_some_and(|b| state.only_moved(b));
        if c.board.as_ref() != Some(state) && !(flow && clock - c.board_at < FLOW_GAP) {
            c.send(ServerMsg::BoardState(state.clone()));
            (c.board, c.board_at) = (Some(state.clone()), clock);
        }
    }
}

fn send_buzz(mut events: MessageReader<Buzz>, seats: Res<Seats>, conns: Res<Conns>) {
    for Buzz(i, kind) in events.read() {
        if let Some(c) = seats.0.get(*i).and_then(|s| s.phone.as_ref()).and_then(|p| p.conn).and_then(|id| conns.0.get(&id)) {
            c.send(ServerMsg::Buzz { pattern: kind.pattern() });
        }
    }
}

/// Reenvía la biblioteca cuando cambia, para que todos vean los avatares nuevos.
/// Y a cada uno el suyo cuando se lo cambian desde la tele.
fn send_library(library: Res<AvatarLibrary>, seats: Res<Seats>, conns: Res<Conns>, mut worn: Local<[AvatarSpec; MAX_PLAYERS]>) {
    for (seat, worn) in seats.0.iter().zip(worn.iter_mut()) {
        if !library.is_changed() && *worn == seat.spec {
            continue;
        }
        *worn = seat.spec.clone();
        if let Some(c) = seat.phone.as_ref().and_then(|p| p.conn).and_then(|id| conns.0.get(&id)) {
            c.send(avatars_msg(&seat.spec, &library));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossbeam_channel::Sender;
    use crate::network::outbox::{Mail, outbox};
    use bevy::time::TimeUpdateStrategy;
    use std::time::Duration;

    fn app() -> (App, Sender<NetEvent>) {
        let (tx, rx) = crossbeam_channel::unbounded();
        let library = AvatarLibrary::default();
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, bevy::state::app::StatesPlugin))
            .init_state::<Screen>()
            .insert_resource(Seats::new(&library))
            .insert_resource(library)
            .init_resource::<Lobby>()
            .init_resource::<Session>()
            .init_resource::<Modal>()
            .init_resource::<UiPrefs>()
            .init_resource::<Settings>()
            .add_message::<Activate>()
            .add_message::<Nav>()
            .add_message::<Press>()
            .add_message::<Pick>()
            .init_resource::<Motion>()
            .init_resource::<NetInfo>()
            .insert_resource(Inbox(rx));
        plugin(&mut app);
        (app, tx)
    }

    fn connect(tx: &Sender<NetEvent>, conn: u64, token: &str) -> Mail {
        let (out, rx) = outbox();
        tx.send(NetEvent::Open { conn, out }).unwrap();
        tx.send(NetEvent::Msg { conn, msg: ClientMsg::Hello { token: token.into(), hidden: false } }).unwrap();
        rx
    }

    fn drain(rx: &mut Mail) -> Vec<serde_json::Value> {
        std::iter::from_fn(|| rx.try_next().and_then(Result::ok))
            .map(|s| serde_json::from_str(&s).unwrap())
            .collect()
    }

    /// Deja pasar el tiempo real de golpe.
    fn wait(app: &mut App, seconds: f32) {
        app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(seconds)));
        app.update();
        app.insert_resource(TimeUpdateStrategy::Automatic);
    }

    #[test]
    fn hello_seats_the_phone_and_sends_its_view() {
        let (mut app, tx) = app();
        let mut a = connect(&tx, 1, "");
        let mut b = connect(&tx, 2, "");
        app.update();
        let (a, b) = (drain(&mut a), drain(&mut b));
        assert_eq!(a[0]["t"], "welcome");
        assert_eq!((a[0]["seat"].as_u64(), b[0]["seat"].as_u64()), (Some(0), Some(1)));
        assert_eq!(a[0]["token"].as_str().unwrap().len(), 32);
        assert_eq!(a[1]["library"].as_array().unwrap().len(), 16);
        let view = |v: &[serde_json::Value]| v.iter().rev().find(|m| m["t"] == "view").unwrap()["view"]["screen"].clone();
        assert_eq!((view(&a), view(&b)), ("menu".into(), "wait".into()));
        assert_eq!(app.world().resource::<Lobby>().players, 4);
    }

    #[test]
    fn views_are_sent_only_when_they_change() {
        let (mut app, tx) = app();
        let mut a = connect(&tx, 1, "");
        app.update();
        app.update();
        drain(&mut a);
        app.update();
        app.update();
        assert!(drain(&mut a).is_empty());
    }

    #[test]
    fn saved_avatar_is_kept_for_that_phone() {
        let (mut app, tx) = app();
        let token = "0123456789abcdef0123456789abcdef";
        let _a = connect(&tx, 1, token);
        let avatar = AvatarSpec { name: "Begoña".into(), hair: 77, id: "pre-1".into(), ..default() };
        tx.send(NetEvent::Msg { conn: 1, msg: ClientMsg::Avatar { avatar } }).unwrap();
        app.update();
        let lib = app.world().resource::<AvatarLibrary>();
        assert_eq!(lib.avatars.len(), 17, "no pisa los predefinidos");
        assert_eq!(lib.avatars[0].name, "Javier");
        let spec = &app.world().resource::<Seats>().0[0].spec;
        assert_eq!(spec.name, "Begoña");
        assert!((spec.hair as usize) < crate::avatar::spec::HAIR_NAMES.len());

        // Al reconectar recupera asiento y avatar aunque la baja llegue tarde.
        let _b = connect(&tx, 2, token);
        tx.send(NetEvent::Closed { conn: 1 }).unwrap();
        app.update();
        let seats = app.world().resource::<Seats>();
        assert!(seats.0[0].online() && !seats.0[1].online());
        assert_eq!(seats.0[0].spec.name, "Begoña");
    }

    fn msg(tx: &Sender<NetEvent>, conn: u64, msg: ClientMsg) {
        tx.send(NetEvent::Msg { conn, msg }).unwrap();
    }

    fn last_view(v: &[serde_json::Value]) -> serde_json::Value {
        v.iter().rev().find(|m| m["t"] == "view").expect("sin vista").clone()
    }

    fn enter(app: &mut App, s: Screen, players: usize) {
        let mut lobby = app.world_mut().resource_mut::<Lobby>();
        lobby.players = players;
        let session = Session::start(app.world().resource::<Lobby>(), app.world().resource::<Seats>());
        app.insert_resource(session);
        app.world_mut().resource_mut::<NextState<Screen>>().set(s);
        app.update();
    }

    /// Recargar la página o perder la señal a mitad de partida no cambia nada: el mismo
    /// `player_token` devuelve el mismo sitio, el mismo avatar y la vista que tocaba.
    #[test]
    fn player_token_brings_back_the_same_seat_and_avatar_mid_game() {
        let (mut app, tx) = app();
        let mut phones: Vec<_> = (0..3).map(|i| connect(&tx, i, "")).collect();
        app.update();
        let token = drain(&mut phones[1])[0]["token"].as_str().unwrap().to_string();
        // Lleva un avatar elegido de la biblioteca, no el suyo.
        msg(&tx, 1, ClientMsg::Avatar { avatar: AvatarSpec { name: "Mío".into(), ..default() } });
        msg(&tx, 1, ClientMsg::Choose { id: "pre-7".into() });
        app.update();
        enter(&mut app, Screen::Board, 3);
        app.world_mut().resource_mut::<PhoneViews>().0[1] = Some(PhoneView::Roll { title: "¡Tira!".into(), text: "".into(), bonus: None, dino: false });
        app.update();

        tx.send(NetEvent::Closed { conn: 1 }).unwrap();
        app.update();
        let playing = |app: &App| {
            let (seats, session) = (app.world().resource::<Seats>(), app.world().resource::<Session>());
            seats.0[1].online() && !session.automatic(seats, 1)
        };
        wait(&mut app, GRACE_PLAYING - 1.0);
        assert!(playing(&app), "un microcorte no mete a la CPU");
        wait(&mut app, 1.5);
        assert!(!playing(&app), "pero nadie se queda parado esperando");
        assert_eq!(app.world().resource::<Session>().len(), 3, "nadie sale de la partida");

        let mut again = connect(&tx, 9, &token);
        app.update();
        let got = drain(&mut again);
        assert_eq!((got[0]["t"].as_str(), got[0]["seat"].as_u64(), got[0]["token"].as_str()), (Some("welcome"), Some(1), Some(token.as_str())));
        assert_eq!(got[1]["mine"]["id"], "pre-7");
        assert_eq!(last_view(&got)["view"]["screen"], "roll", "vuelve justo a donde estaba");
        let seats = app.world().resource::<Seats>();
        assert_eq!((seats.0[1].spec.id.as_str(), seats.by_conn(9)), ("pre-7", Some(1)));
    }

    #[test]
    fn menu_buttons_act_only_when_offered_and_only_for_the_host() {
        let (mut app, tx) = app();
        let (mut a, _b) = (connect(&tx, 1, ""), connect(&tx, 2, ""));
        app.update();
        let v = last_view(&drain(&mut a));
        assert_eq!((v["view"]["screen"].as_str(), v["view"]["groups"][0]["buttons"][0]["id"].as_str()), (Some("menu"), Some("enter")));
        for (conn, id) in [(1, "enter"), (2, "enter"), (1, "start"), (1, "rm -rf"), (1, "avatar")] {
            msg(&tx, conn, ClientMsg::Action { id: id.into() });
        }
        app.update();
        let acts: Vec<_> = app.world_mut().resource_mut::<Messages<Activate>>().drain().map(|a| a.0).collect();
        assert_eq!(acts, [UiAction::Goto(Screen::MainMenu)]);
        // Lo que está por llegar se ve, pero no se puede pulsar.
        let visit = |app: &mut App, screen| {
            app.world_mut().resource_mut::<NextState<Screen>>().set(screen);
            app.update();
            app.update();
        };
        visit(&mut app, Screen::HomeParty);
        msg(&tx, 1, ClientMsg::Action { id: "mode:OddPets".into() });
        app.update();
        visit(&mut app, Screen::MainMenu);
        msg(&tx, 1, ClientMsg::Action { id: "mode:Island".into() });
        app.update();
        let acts: Vec<_> = app.world_mut().resource_mut::<Messages<Activate>>().drain().map(|a| a.0).collect();
        assert_eq!(acts, [UiAction::Open(Overlay::Detail(Game::Mode(crate::catalog::Mode::Island)))]);
    }

    #[test]
    fn begin_button_starts_the_minigame_from_the_host_phone() {
        let (mut app, tx) = app();
        let (_a, mut b) = (connect(&tx, 1, ""), connect(&tx, 2, ""));
        app.update();
        enter(&mut app, Screen::Minigame, 2);
        for i in 0..2 {
            let buttons = if i == 0 { vec![Button::new("begin", "¡Comenzar!", UiAction::Begin).style("grande")] } else { vec![] };
            app.world_mut().resource_mut::<PhoneViews>().0[i] = Some(PhoneView::Instructions { title: "Barriles".into(), text: "".into(), how: "".into(), wait: "".into(), buttons });
        }
        app.update();
        let v = last_view(&drain(&mut b));
        assert_eq!((v["view"]["screen"].as_str(), v["view"]["buttons"].as_array().map(Vec::len)), (Some("instructions"), Some(0)));
        for conn in [2, 1] {
            msg(&tx, conn, ClientMsg::Action { id: "begin".into() });
        }
        app.update();
        let acts: Vec<_> = app.world_mut().resource_mut::<Messages<Activate>>().drain().map(|a| a.0).collect();
        assert_eq!(acts, [UiAction::Begin], "solo cuenta el del anfitrión");
    }

    #[test]
    fn emotes_need_the_board_and_have_a_cooldown() {
        let (mut app, tx) = app();
        let (_a, _b) = (connect(&tx, 1, ""), connect(&tx, 2, ""));
        app.update();
        let send = |conn, id| msg(&tx, conn, ClientMsg::Emote { id });
        send(1, 0);
        app.update();
        assert!(app.world().resource::<Messages<Emote>>().is_empty(), "en los menús no hay a quién ponérselo");
        enter(&mut app, Screen::Board, 2);
        for (conn, id) in [(1, 1), (1, 2), (2, 3), (2, 9)] {
            send(conn, id);
        }
        app.update();
        let got: Vec<_> = app.world_mut().resource_mut::<Messages<Emote>>().drain().collect();
        assert_eq!(got, [Emote(0, 1), Emote(1, 3)]);
    }

    #[test]
    fn minimap_is_sent_whole_once_and_then_only_changes() {
        let (mut app, tx) = app();
        let mut a = connect(&tx, 1, "");
        app.update();
        enter(&mut app, Screen::Board, 1);
        let state = BoardState { tiles: vec!["start", "minus"], ..default() };
        let map = BoardMap { isle: vec![[0.0, 1.0]], coast: vec![], peaks: vec![], volcano: [0.0; 2], under: vec![], kinds: default() };
        app.insert_resource(BoardFeed { map: Some(map), state: Some(state) });
        drain(&mut a);
        app.update();
        let kinds = |v: Vec<serde_json::Value>| v.iter().map(|m| m["t"].as_str().unwrap().to_string()).filter(|t| t.starts_with("board")).collect::<Vec<_>>();
        assert_eq!(kinds(drain(&mut a)), ["board_map", "board_state"]);
        app.update();
        assert!(drain(&mut a).is_empty());
        app.world_mut().resource_mut::<BoardFeed>().state.as_mut().unwrap().volcano = Some(3);
        app.update();
        let got = drain(&mut a);
        assert_eq!((got.len(), got[0]["volcano"].as_u64()), (1, Some(3)));
    }

    /// Reconectar deprisa con el mismo `player_token`: la conexión nueva manda, la vieja se
    /// cierra, y nada de lo que la vieja diga o haga después toca al jugador.
    #[test]
    fn a_new_conn_id_replaces_the_old_one_for_good() {
        let (mut app, tx) = app();
        let token = "0123456789abcdef0123456789abcdef";
        let old = connect(&tx, 1, token);
        app.update();
        enter(&mut app, Screen::Board, 2);
        let new = connect(&tx, 2, token);
        app.update();
        let last = std::iter::from_fn(|| old.try_next()).find(Result::is_err);
        assert_eq!(last, Some(Err(End::Replaced)), "la vieja se cierra con su motivo");

        // Un saludo rezagado, una pulsación y, por fin, su muerte.
        msg(&tx, 1, ClientMsg::Hello { token: token.into(), hidden: false });
        msg(&tx, 1, ClientMsg::Press);
        tx.send(NetEvent::Closed { conn: 1 }).unwrap();
        app.update();
        wait(&mut app, GRACE_PLAYING * 3.0);
        let seats = app.world().resource::<Seats>();
        assert_eq!((seats.online(), seats.by_conn(2)), (1, Some(0)));
        assert!(app.world().resource::<Messages<Press>>().is_empty());
        assert!(std::iter::from_fn(|| new.try_next()).all(|m| m.is_ok()), "la nueva sigue abierta");
        // Y sigue mandando.
        msg(&tx, 2, ClientMsg::Press);
        app.update();
        assert_eq!(app.world().resource::<Messages<Press>>().len(), 1);
    }

    /// Los saludos pueden llegar cambiados de orden si el de la conexión vieja iba de camino.
    #[test]
    fn a_late_hello_from_an_older_connection_is_turned_away() {
        let (mut app, tx) = app();
        let token = "0123456789abcdef0123456789abcdef";
        let new = connect(&tx, 8, token);
        let old = connect(&tx, 7, token);
        app.update();
        assert_eq!(app.world().resource::<Seats>().by_conn(8), Some(0));
        assert_eq!(old.try_next(), Some(Err(End::Replaced)));
        assert!(matches!(new.try_next(), Some(Ok(_))));
    }

    /// Una pestaña olvidada que reconecta sola no le quita el mando a la que se está usando,
    /// pero sí recupera su sitio si no lo tiene nadie.
    #[test]
    fn a_hidden_tab_does_not_steal_the_seat() {
        let (mut app, tx) = app();
        let token = "0123456789abcdef0123456789abcdef";
        let _in_hand = connect(&tx, 1, token);
        let hidden = |conn| {
            let (out, mail) = outbox();
            tx.send(NetEvent::Open { conn, out }).unwrap();
            msg(&tx, conn, ClientMsg::Hello { token: token.into(), hidden: true });
            mail
        };
        let forgotten = hidden(2);
        app.update();
        assert_eq!(app.world().resource::<Seats>().by_conn(1), Some(0));
        assert_eq!(forgotten.try_next(), Some(Err(End::Replaced)));
        tx.send(NetEvent::Closed { conn: 1 }).unwrap();
        let _back = hidden(3);
        app.update();
        assert_eq!(app.world().resource::<Seats>().by_conn(3), Some(0));
    }

    /// Un marcador que cambia en cada fotograma no sale 60 veces por segundo; encender o
    /// apagar el mando, sí al momento.
    #[test]
    fn running_texts_are_throttled_but_controls_are_not() {
        let (mut app, tx) = app();
        let mut a = connect(&tx, 1, "");
        app.update();
        enter(&mut app, Screen::Minigame, 1);
        app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)));
        let mut show = |text: String, enabled| {
            app.world_mut().resource_mut::<PhoneViews>().0[0] = Some(PhoneView::Pad { title: "".into(), text, enabled, pad: Pad::Sides });
            app.update();
            drain(&mut a)
        };
        show("".into(), true);
        let sent: usize = (0..60).map(|k| show(format!("{k} km"), true).len()).sum();
        assert!((8..=15).contains(&sent), "{sent} en un segundo");
        assert_eq!(show("59 km".into(), false).len(), 1);
        // El último valor siempre acaba llegando.
        show("fin".into(), false);
        let rest: Vec<_> = (0..6).flat_map(|_| show("fin".into(), false)).collect();
        assert_eq!(last_view(&rest)["view"]["text"], "fin");
    }

    #[test]
    fn buzz_reaches_only_its_phone() {
        let (mut app, tx) = app();
        let (mut a, mut b) = (connect(&tx, 1, ""), connect(&tx, 2, ""));
        app.update();
        drain(&mut a);
        drain(&mut b);
        app.world_mut().write_message(Buzz(1, Haptic::Turn));
        app.world_mut().write_message(Buzz(6, Haptic::Turn));
        app.update();
        assert!(drain(&mut a).is_empty());
        assert_eq!(drain(&mut b)[0]["t"], "buzz");
    }

    #[test]
    fn avatars_reach_every_phone_wherever_they_change() {
        let (mut app, tx) = app();
        let (mut a, mut b) = (connect(&tx, 1, ""), connect(&tx, 2, ""));
        app.update();
        drain(&mut a);
        drain(&mut b);
        // Desde un móvil.
        msg(&tx, 1, ClientMsg::Avatar { avatar: AvatarSpec { name: "Nuevo".into(), hat: 3, ..default() } });
        app.update();
        for rx in [&mut a, &mut b] {
            let got = drain(rx);
            let m = got.iter().find(|m| m["t"] == "avatars").expect("sin avatares");
            assert!(m["library"].as_array().unwrap().iter().any(|x| x["name"] == "Nuevo" && x["hat"] == 3));
        }
        // Desde la tele, a quien se lo han cambiado.
        app.world_mut().resource_mut::<Seats>().0[1].spec.name = "Tele".into();
        app.update();
        assert!(drain(&mut a).iter().all(|m| m["t"] != "avatars"));
        assert_eq!(drain(&mut b)[0]["mine"]["name"], "Tele");
    }

    #[test]
    fn only_the_host_navigates_and_strangers_are_ignored() {
        let (mut app, tx) = app();
        let _a = connect(&tx, 1, "");
        let _b = connect(&tx, 2, "");
        let nav = |conn| NetEvent::Msg { conn, msg: ClientMsg::Nav { dir: NavDir::Ok } };
        for conn in [1, 2, 99] {
            tx.send(nav(conn)).unwrap();
        }
        app.update();
        assert_eq!(app.world().resource::<Messages<Nav>>().len(), 1);
    }

    #[test]
    fn ninth_phone_is_told_it_is_full() {
        let (mut app, tx) = app();
        let _keep: Vec<_> = (0..8).map(|i| connect(&tx, i, "")).collect();
        let mut extra = connect(&tx, 8, "");
        app.update();
        assert_eq!(drain(&mut extra)[0]["t"], "full");
    }

    /// El total sube solo si no cabe la gente, y nunca hay más CPU de la cuenta.
    #[test]
    fn a_new_phone_always_fits_in_the_lobby() {
        let (mut app, tx) = app();
        app.world_mut().resource_mut::<Lobby>().players = 2;
        let _keep: Vec<_> = (0..3).map(|i| connect(&tx, i, "")).collect();
        app.update();
        assert_eq!(app.world().resource::<Lobby>().players, 3);
        let session = Session::start(app.world().resource::<Lobby>(), app.world().resource::<Seats>());
        assert!(session.players.iter().all(|p| !p.cpu));
    }

    /// Al irse alguien y encoger la mesa, quien cambia de sitio recibe su número nuevo.
    #[test]
    fn moving_seats_tells_the_phone() {
        let (mut app, tx) = app();
        let mut phones: Vec<_> = (0..3).map(|i| connect(&tx, i, "")).collect();
        app.update();
        drain(&mut phones[2]);
        tx.send(NetEvent::Closed { conn: 0 }).unwrap();
        app.world_mut().resource_mut::<Lobby>().players = 2;
        app.update();
        assert!(drain(&mut phones[2]).iter().all(|m| m["t"] != "welcome"), "aún puede volver");
        wait(&mut app, GRACE_MENU + 0.5);
        app.world_mut().resource_mut::<Lobby>().players = 2;
        app.update();
        let got = drain(&mut phones[2]);
        let hello = got.iter().find(|m| m["t"] == "welcome").expect("sin aviso");
        assert_eq!((hello["seat"].as_u64(), hello["color"].as_str()), (Some(1), Some(PLAYER_HEX[1])));
    }

    fn pad(app: &mut App, i: usize, enabled: bool, pad: Pad) {
        app.world_mut().resource_mut::<PhoneViews>().0[i] = Some(PhoneView::Pad { title: "".into(), text: "".into(), enabled, pad });
        app.update();
    }

    /// Sensores y mando táctil acaban en lo mismo, y todo lo que llega se limpia.
    #[test]
    fn sensors_and_touch_fallback_reach_the_game() {
        let (mut app, tx) = app();
        let _keep = [connect(&tx, 1, ""), connect(&tx, 2, "")];
        app.update();
        enter(&mut app, Screen::Minigame, 2);
        let sensors = |tilt_x, tilt_y, shake_pulse| ClientMsg::Sensors { tilt_x, tilt_y, shake_intensity: 15.0, shake_pulse };
        for i in 0..2 {
            pad(&mut app, i, true, Pad::Tilt { flat: false });
        }
        msg(&tx, 1, sensors(0.4, -0.2, true));
        msg(&tx, 2, sensors(f32::NAN, 9.0, false));
        app.update();
        assert_eq!(app.world().resource::<Motion>().tilt[..2], [Vec2::new(0.4, -0.2), Vec2::new(0.0, 1.0)]);
        assert!(app.world().resource::<Messages<Press>>().is_empty(), "inclinando, las sacudidas no pulsan nada");
        // Donde se agita, una sacudida de los sensores vale lo mismo que un toque.
        for i in 0..2 {
            pad(&mut app, i, true, Pad::Shake { rhythm: None });
        }
        msg(&tx, 1, sensors(0.0, 0.0, true));
        msg(&tx, 2, ClientMsg::Press);
        app.update();
        let got: Vec<_> = app.world_mut().resource_mut::<Messages<Press>>().drain().collect();
        assert_eq!(got, [Press(0), Press(1)]);
        // Quien pierde la conexión deja de inclinar.
        tx.send(NetEvent::Closed { conn: 2 }).unwrap();
        app.update();
        assert_eq!(app.world().resource::<Motion>().tilt[1], Vec2::ZERO);
    }

    #[test]
    fn aiming_and_holding_need_their_own_pad() {
        let (mut app, tx) = app();
        let _a = connect(&tx, 1, "");
        app.update();
        enter(&mut app, Screen::Minigame, 1);
        msg(&tx, 1, ClientMsg::Aim { x: 0.5, y: 0.5, tap: true });
        msg(&tx, 1, ClientMsg::Hold { on: true });
        app.update();
        let m = app.world().resource::<Motion>();
        assert!(m.aim[0] == Vec2::ZERO && !m.hold[0] && app.world().resource::<Messages<Press>>().is_empty());
        pad(&mut app, 0, true, Pad::Arena { round: false, hint: "".into(), marks: vec![] });
        msg(&tx, 1, ClientMsg::Aim { x: 0.5, y: -7.0, tap: true });
        msg(&tx, 1, ClientMsg::Aim { x: f32::NAN, y: 0.0, tap: true });
        app.update();
        assert_eq!(app.world().resource::<Motion>().aim[0], Vec2::new(0.5, -1.0));
        assert_eq!(app.world_mut().resource_mut::<Messages<Press>>().drain().count(), 1);
        pad(&mut app, 0, true, Pad::Hold { label: "".into() });
        msg(&tx, 1, ClientMsg::Hold { on: true });
        app.update();
        assert!(app.world().resource::<Motion>().hold[0]);
        // Al perder la conexión se suelta solo.
        tx.send(NetEvent::Closed { conn: 1 }).unwrap();
        app.update();
        assert!(!app.world().resource::<Motion>().hold[0]);
    }

    /// En un duelo, los demás animan desde su móvil; los duelistas, a lo suyo.
    #[test]
    fn spectators_of_a_duel_can_cheer() {
        let (mut app, tx) = app();
        let mut phones: Vec<_> = (0..3).map(|i| connect(&tx, i, "")).collect();
        app.update();
        app.insert_resource(Run { roles: Some((0, 1)), ..Run::new(crate::minigames::MinigameId::WildWestDuel, false) });
        enter(&mut app, Screen::Minigame, 3);
        (0..3).for_each(|i| pad(&mut app, i, false, Pad::Sides));
        assert_eq!(last_view(&drain(&mut phones[2]))["cheer"], true);
        assert!(last_view(&drain(&mut phones[0])).get("cheer").is_none());
        (0..3).for_each(|i| msg(&tx, i, ClientMsg::Emote { id: 2 }));
        app.update();
        let got: Vec<_> = app.world_mut().resource_mut::<Messages<Emote>>().drain().collect();
        assert_eq!(got, [Emote(2, 2)]);
    }

    #[test]
    fn picks_only_count_on_the_pad_in_hand() {
        let (mut app, tx) = app();
        let _a = connect(&tx, 1, "");
        app.update();
        enter(&mut app, Screen::Minigame, 1);
        let pick = |app: &mut App, key| {
            msg(&tx, 1, ClientMsg::Pick { key });
            app.update();
            app.world_mut().resource_mut::<Messages<Pick>>().drain().collect::<Vec<_>>()
        };
        assert!(pick(&mut app, 0).is_empty(), "sin mando no hay teclas");
        pad(&mut app, 0, false, Pad::Colors { lit: None });
        assert!(pick(&mut app, 0).is_empty(), "apagado no cuenta");
        pad(&mut app, 0, true, Pad::Colors { lit: Some(1) });
        assert_eq!(pick(&mut app, 3), [Pick(0, 3)]);
        assert!(pick(&mut app, 4).is_empty());
    }
}
