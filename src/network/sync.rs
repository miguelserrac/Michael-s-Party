//! Puente entre el servidor y el juego: aplica lo que llega de los móviles y les
//! envía la vista que toca cuando cambia.

use std::collections::HashMap;

use bevy::prelude::*;
use tokio::sync::mpsc::UnboundedSender;

use super::protocol::*;
use super::server::NetEvent;
use super::Inbox;
use crate::avatar::{AvatarLibrary, AvatarSpec};
use crate::input::{Nav, Press};
use crate::state::*;

struct Conn {
    out: UnboundedSender<String>,
    view: Option<PhoneView>,
}

#[derive(Resource, Default)]
struct Conns(HashMap<u64, Conn>);

/// Vista de cada asiento durante la partida. La rellenan tablero, minijuegos y ceremonia;
/// en los menús se calcula aquí.
#[derive(Resource, Default)]
pub struct PhoneViews(pub [Option<PhoneView>; MAX_PLAYERS]);

/// Últimos datos de los sensores de cada móvil, listos para minijuegos de movimiento.
#[derive(Resource, Default)]
#[allow(dead_code)] // se alimenta desde la v1.0; lo leerán los minijuegos de movimiento
pub struct MotionState {
    pub accel: [Vec3; MAX_PLAYERS],
    /// alpha, beta, gamma en grados.
    pub orientation: [Vec3; MAX_PLAYERS],
}

/// Un asiento ha estrenado avatar: el pedestal lo celebra con un saltito.
#[derive(Message, Clone, Copy, Debug)]
pub struct AvatarChanged(pub usize);

pub fn plugin(app: &mut App) {
    app.init_resource::<Conns>()
        .init_resource::<PhoneViews>()
        .init_resource::<MotionState>()
        .add_message::<AvatarChanged>()
        .add_systems(PreUpdate, receive)
        .add_systems(PostUpdate, (menu_views, send_views, send_library).chain());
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
    mut lobby: ResMut<Lobby>,
    mut motion: ResMut<MotionState>,
    screen: Res<State<Screen>>,
    mut nav: MessageWriter<Nav>,
    mut press: MessageWriter<Press>,
    mut changed: MessageWriter<AvatarChanged>,
) {
    while let Ok(event) = inbox.0.try_recv() {
        let (conn, msg) = match event {
            NetEvent::Open { conn, out } => {
                conns.0.insert(conn, Conn { out, view: None });
                continue;
            }
            NetEvent::Closed { conn } => {
                conns.0.remove(&conn);
                if let Some(i) = seats.bypass_change_detection().leave(conn) {
                    info!("Jugador {} desconectado", i + 1);
                    seats.set_changed();
                }
                continue;
            }
            NetEvent::Msg { conn, msg } => (conn, msg),
        };
        let send = |conns: &Conns, m: ServerMsg| {
            if let Some(c) = conns.0.get(&conn) {
                let _ = c.out.send(m.json());
            }
        };
        if let ClientMsg::Hello { token } = msg {
            let valid = token.len() == 32 && token.bytes().all(|b| b.is_ascii_hexdigit());
            let token = if valid { token } else { new_token() };
            let previous = seats
                .0
                .iter()
                .find_map(|s| s.phone.as_ref().filter(|p| p.token == token).and_then(|p| p.conn));
            let Some(i) = seats.join(conn, &token) else {
                send(&conns, ServerMsg::Full);
                conns.0.remove(&conn);
                continue;
            };
            if let Some(old) = previous.filter(|old| *old != conn) {
                conns.0.remove(&old);
            }
            if let Some(a) = library.avatars.iter().find(|a| a.id == own_avatar_id(&token)) {
                seats.0[i].spec = a.clone();
            }
            info!("Jugador {} conectado", i + 1);
            if !screen.get().in_game() {
                lobby.players = lobby.players.max(seats.span());
            }
            changed.write(AvatarChanged(i));
            send(&conns, ServerMsg::Welcome { seat: i, color: PLAYER_HEX[i], token, fields: field_infos() });
            send(&conns, avatars_msg(&seats.0[i].spec, &library));
            continue;
        }
        let Some(i) = seats.by_conn(conn) else { continue };
        match msg {
            ClientMsg::Hello { .. } => unreachable!(),
            ClientMsg::Avatar { mut avatar } => {
                let token = seats.0[i].phone.as_ref().map(|p| p.token.clone()).unwrap_or_default();
                avatar.id = own_avatar_id(&token);
                avatar.sanitize();
                library.upsert(avatar.clone());
                seats.0[i].spec = avatar;
                changed.write(AvatarChanged(i));
            }
            ClientMsg::Choose { id } => {
                if let Some(a) = library.avatars.iter().find(|a| a.id == id) {
                    seats.0[i].spec = a.clone();
                    changed.write(AvatarChanged(i));
                    send(&conns, avatars_msg(&seats.0[i].spec, &library));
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
            ClientMsg::Ready { ready } => seats.0[i].ready = ready,
            ClientMsg::Press => {
                press.write(Press(i));
            }
            ClientMsg::Shake { power } => {
                // Agitar solo cuenta cuando se está pidiendo tirar el dado.
                let rolling = matches!(conns.0.get(&conn).and_then(|c| c.view.as_ref()), Some(PhoneView::Roll { .. }));
                if rolling && power > 0.0 {
                    press.write(Press(i));
                }
            }
            ClientMsg::Motion { x, y, z } => motion.accel[i] = Vec3::new(x, y, z),
            ClientMsg::Orientation { alpha, beta, gamma } => {
                motion.orientation[i] = Vec3::new(alpha, beta, gamma)
            }
            ClientMsg::Ping { ts } => send(&conns, ServerMsg::Pong { ts }),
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
    session: Res<Session>,
    modal: Res<Modal>,
    mut views: ResMut<PhoneViews>,
) {
    let host = host(&seats);
    let spectator = || PhoneView::Wait {
        title: "¡Partida en marcha!".into(),
        text: "Entrarás en la próxima. Mientras tanto, ¡anima!".into(),
        edit: true,
    };
    for i in 0..MAX_PLAYERS {
        if !seats.0[i].online() {
            continue;
        }
        let is_host = host == Some(i);
        let nav = |title: &str| PhoneView::Nav { title: title.into() };
        if screen.get().in_game() {
            if is_host && modal.is_some() {
                views.0[i] = Some(nav("Pausa"));
            } else if i >= session.len() {
                views.0[i] = Some(spectator());
            }
            continue;
        }
        views.0[i] = Some(match screen.get() {
            Screen::Avatars | Screen::Config if modal.is_none() => PhoneView::Lobby {
                title: lobby.game.title().into(),
                ready: seats.0[i].ready,
                host: is_host,
            },
            _ if is_host => nav("Elige en la pantalla"),
            _ => PhoneView::Wait {
                title: "¡Estás dentro!".into(),
                text: "Esperando a que empiece la fiesta…".into(),
                edit: true,
            },
        });
    }
}

fn send_views(seats: Res<Seats>, views: Res<PhoneViews>, mut conns: ResMut<Conns>) {
    for (seat, view) in seats.0.iter().zip(&views.0) {
        let conn = seat.phone.as_ref().and_then(|p| p.conn).and_then(|id| conns.0.get_mut(&id));
        if let (Some(c), Some(v)) = (conn, view)
            && c.view.as_ref() != Some(v)
        {
            let _ = c.out.send(ServerMsg::View { view: v.clone() }.json());
            c.view = Some(v.clone());
        }
    }
}

/// Reenvía la biblioteca cuando cambia, para que todos vean los avatares nuevos.
fn send_library(library: Res<AvatarLibrary>, seats: Res<Seats>, conns: Res<Conns>) {
    if !library.is_changed() {
        return;
    }
    for seat in &seats.0 {
        if let Some(c) = seat.phone.as_ref().and_then(|p| p.conn).and_then(|id| conns.0.get(&id)) {
            let _ = c.out.send(avatars_msg(&seat.spec, &library).json());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossbeam_channel::Sender;
    use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};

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
            .add_message::<Nav>()
            .add_message::<Press>()
            .insert_resource(Inbox(rx));
        plugin(&mut app);
        (app, tx)
    }

    fn connect(tx: &Sender<NetEvent>, conn: u64, token: &str) -> UnboundedReceiver<String> {
        let (out, rx) = unbounded_channel();
        tx.send(NetEvent::Open { conn, out }).unwrap();
        tx.send(NetEvent::Msg { conn, msg: ClientMsg::Hello { token: token.into() } }).unwrap();
        rx
    }

    fn drain(rx: &mut UnboundedReceiver<String>) -> Vec<serde_json::Value> {
        std::iter::from_fn(|| rx.try_recv().ok())
            .map(|s| serde_json::from_str(&s).unwrap())
            .collect()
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
        assert_eq!(a[1]["library"].as_array().unwrap().len(), 8);
        let view = |v: &[serde_json::Value]| v.iter().rev().find(|m| m["t"] == "view").unwrap()["view"]["screen"].clone();
        assert_eq!((view(&a), view(&b)), ("nav".into(), "wait".into()));
        assert_eq!(app.world().resource::<Lobby>().players, 2);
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
        assert_eq!(lib.avatars.len(), 9, "no pisa los predefinidos");
        assert_eq!(lib.avatars[0].name, "Paquito");
        let spec = &app.world().resource::<Seats>().0[0].spec;
        assert_eq!(spec.name, "Begoña");
        assert!((spec.hair as usize) < 9);

        // Al reconectar recupera asiento y avatar aunque la baja llegue tarde.
        let _b = connect(&tx, 2, token);
        tx.send(NetEvent::Closed { conn: 1 }).unwrap();
        app.update();
        let seats = app.world().resource::<Seats>();
        assert!(seats.0[0].online() && !seats.0[1].online());
        assert_eq!(seats.0[0].spec.name, "Begoña");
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
}
