//! Ceremonia final de Isla Aventura: podio, confeti y récords.

use bevy::prelude::*;

use super::Board;
use super::rules::{GOAL, Place};
use crate::audio::{Sfx, sfx};
use crate::booth::Photos;
use crate::input::Press;
use crate::kit::Kit;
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
    session: Res<Session>,
    mut records: ResMut<Records>,
    mut photos: Photos,
    mut rig: ResMut<CameraRig>,
    mut mood: ResMut<Mood>,
    old: Query<Entity, With<SceneRoot>>,
) {
    old.iter().for_each(|e| kit.commands.entity(e).despawn());
    mood.cut(Look::MENU);
    let root = kit.root(Transform::IDENTITY);
    kit.commands.entity(root).insert((SceneRoot, DespawnOnExit(Screen::Ceremony)));
    let order = board.standings();
    podium::spawn(&mut kit, root, &session, &order, 1, &mut rig);
    // Un estallido de confeti sobre el ganador, además de la lluvia.
    let pop = podium::confetti(&mut kit, Vec3::new(0.0, 4.2, 0.4), 120, false);
    kit.adopt(root, &pop);
    sfx(&mut kit.commands, Sfx::Fanfare);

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
            detail: if k == 0 { format!("¡Guardián vencido en {} rondas!", board.round) } else { whereabouts(&board, i) },
            extra: if k == 0 && record { "¡Récord!".into() } else { String::new() },
        })
        .collect();
    let e = canvas(&mut kit.commands, 10, |p| {
        podium::table(p, "Isla Aventura", &rows, &session, &mut photos);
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
    mut next: ResMut<NextState<Screen>>,
) {
    presses.clear();
    if actions.read().any(|a| a.0 == UiAction::Again) {
        *board = Board::new(session.len());
        next.set(Screen::Board);
    }
}

fn phones(board: Res<Board>, session: Res<Session>, seats: Res<Seats>, mut views: ResMut<PhoneViews>) {
    let boss = host(&seats);
    for (k, i) in board.standings().into_iter().enumerate() {
        if i < session.len() && seats.0[i].online() {
            views.0[i] = Some(PhoneView::Result {
                title: if k == 0 { "¡La cima es tuya!".into() } else { format!("Puesto {}", k + 1) },
                place: k + 1,
                text: if k == 0 { "¡Has vencido al Guardián!".into() } else { whereabouts(&board, i) },
                buttons: if boss == Some(i) {
                    vec![Button::new("again", "Revancha", UiAction::Again).style("verde"), Button::new("exit", "Volver al menú", UiAction::ExitToMenu).style("gris")]
                } else {
                    vec![]
                },
            });
        }
    }
}
