//! Ceremonia final de Isla Aventura y de los demás modos: podio, confeti y récords.

use bevy::prelude::*;

use super::Board;
use super::rules::{GOAL, Place};
use crate::audio::{Sfx, sfx};
use crate::booth::Photos;
use crate::input::Press;
use crate::kit::Kit;
use crate::modes::{Finale, Party};
use crate::network::{Button, PhoneView, PhoneViews, host};
use crate::podium::{self, Row};
use crate::sky::{Look, Mood};
use crate::state::*;
use crate::storage::{Records, improve};
use crate::ui::scenery::{CameraRig, SceneRoot};
use crate::ui::widgets::*;
use crate::ui::{Activate, UiAction, canvas};

pub fn plugin(app: &mut App) {
    app.add_systems(OnEnter(Screen::Ceremony), enter)
        .add_systems(Update, (leave, phones).run_if(in_state(Screen::Ceremony)));
}

fn enter(
    mut kit: Kit,
    board: Res<Board>,
    party: Res<Party>,
    lobby: Res<Lobby>,
    session: Res<Session>,
    mut records: ResMut<Records>,
    mut photos: Photos,
    mut rig: ResMut<CameraRig>,
    mut mood: ResMut<Mood>,
    old: Query<Entity, With<SceneRoot>>,
) {
    old.iter().for_each(|e| kit.commands.entity(e).despawn());
    mood.cut(Look::STAGE);
    let root = kit.root(Transform::IDENTITY);
    kit.commands.entity(root).insert((SceneRoot, DespawnOnExit(Screen::Ceremony)));
    let finale = party.finale.as_ref();
    let order = finale.map_or_else(|| board.standings(), Finale::order);
    podium::spawn(&mut kit, root, &session, &order, finale.map_or(1, Finale::winners), &mut rig);
    // Un estallido de confeti sobre el ganador, además de la lluvia.
    let pop = podium::confetti(&mut kit, Vec3::new(0.0, 4.2, 0.4), 120, false);
    kit.adopt(root, &pop);
    sfx(&mut kit.commands, Sfx::Fanfare);

    let title = lobby.game.title();
    if let Some(f) = finale {
        let rows: Vec<Row> = order.iter().map(|&i| Row { player: i, place: f.places[i], rank: None, detail: f.details[i].clone(), extra: String::new() }).collect();
        return results(&mut kit, title, &rows, &session, &mut photos);
    }
    let winner = order[0];
    records.island_games += 1;
    let mut record = false;
    if !session.players[winner].cpu {
        *records.island_wins.entry(session.name(winner).to_string()).or_default() += 1;
        record = improve(&mut records.island_rounds, session.name(winner), board.round as f32, true);
    }
    let rows: Vec<Row> = order
        .iter()
        .enumerate()
        .map(|(k, &i)| Row {
            player: i,
            place: k + 1,
            rank: None,
            detail: if k == 0 { format!("¡Guardián vencido en {} rondas!", board.round) } else { whereabouts(&board, i) },
            extra: if k == 0 && record { "¡Récord!".into() } else { String::new() },
        })
        .collect();
    results(&mut kit, title, &rows, &session, &mut photos);
}

/// Tabla de puestos, con la revancha y la salida.
fn results(kit: &mut Kit, title: &str, rows: &[Row], session: &Session, photos: &mut Photos) {
    let e = canvas(&mut kit.commands, 10, |p| {
        podium::table(p, title, rows, session, photos);
        btn("Revancha", MINT, UiAction::Again, at(740.0, 628.0, 220.0, 72.0)).size(28.0).round().spawn(p);
        btn("Volver al menú", PINK, UiAction::ExitToMenu, at(976.0, 628.0, 256.0, 72.0)).size(28.0).round().spawn(p);
    });
    kit.commands.entity(e).insert(DespawnOnExit(Screen::Ceremony));
}

/// Hasta dónde ha llegado un jugador.
fn whereabouts(board: &Board, i: usize) -> String {
    match board.world.runners[i].place {
        Place::Isle(GOAL) => "Llegó hasta el Guardián".into(),
        Place::Isle(n) => format!("Casilla {n} de {GOAL}"),
        Place::Under(_) => "Perdido en el Inframundo".into(),
    }
}

fn leave(
    mut actions: MessageReader<Activate>,
    mut presses: MessageReader<Press>,
    session: Res<Session>,
    mut board: ResMut<Board>,
    mut party: ResMut<Party>,
    mut next: ResMut<NextState<Screen>>,
) {
    presses.clear();
    if actions.read().any(|a| a.0 == UiAction::Again) {
        if party.finale.is_some() {
            *party = Party::new(party.mode, rand::random());
            next.set(Screen::Party);
        } else {
            *board = Board::new(session.len());
            next.set(Screen::Board);
        }
    }
}

fn phones(board: Res<Board>, party: Res<Party>, session: Res<Session>, seats: Res<Seats>, mut views: ResMut<PhoneViews>) {
    let boss = host(&seats);
    let finale = party.finale.as_ref();
    for (k, i) in finale.map_or_else(|| board.standings(), Finale::order).into_iter().enumerate() {
        if i < session.len() && seats.0[i].online() {
            let place = finale.map_or(k + 1, |f| f.places[i]);
            views.0[i] = Some(PhoneView::Result {
                title: match (place, finale) {
                    (1, None) => "¡La cima es tuya!".into(),
                    (1, _) => "¡Has ganado!".into(),
                    _ => format!("Puesto {place}"),
                },
                place,
                text: if let Some(f) = finale { f.details[i].clone() } else if k == 0 { "¡Has vencido al Guardián!".into() } else { whereabouts(&board, i) },
                buttons: if boss == Some(i) {
                    vec![Button::new("again", "Revancha", UiAction::Again).style("verde"), Button::new("exit", "Volver al menú", UiAction::ExitToMenu).style("gris")]
                } else {
                    vec![]
                },
            });
        }
    }
}
