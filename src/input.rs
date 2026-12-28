//! Entrada unificada: teclado, ratón y móviles acaban en los mismos dos mensajes.

use bevy::prelude::*;

use crate::minigames::Run;
use crate::state::*;
use crate::ui::nav::Focusable;

/// Navegación por menús (la dan el teclado y el móvil del jugador 1).
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Nav {
    Up,
    Down,
    Left,
    Right,
    Ok,
    Back,
}

/// El jugador ha pulsado su botón de acción.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Press(pub usize);

/// Tecla de acción de cada jugador en el PC, para jugar sin móvil.
pub const KEYS: [(KeyCode, &str); MAX_PLAYERS] = [
    (KeyCode::Space, "Espacio"),
    (KeyCode::KeyL, "L"),
    (KeyCode::KeyA, "A"),
    (KeyCode::KeyP, "P"),
    (KeyCode::KeyQ, "Q"),
    (KeyCode::KeyM, "M"),
    (KeyCode::KeyZ, "Z"),
    (KeyCode::KeyT, "T"),
];

/// `true` mientras se escribe un nombre: las teclas no deben navegar.
#[derive(Resource, Default)]
pub struct Typing(pub bool);

pub struct InputPlugin;

impl Plugin for InputPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<Nav>()
            .add_message::<Press>()
            .init_resource::<Typing>()
            .add_systems(PreUpdate, keyboard.after(bevy::input::InputSystems));
    }
}

fn keyboard(
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    screen: Res<State<Screen>>,
    session: Res<Session>,
    mut seats: ResMut<Seats>,
    modal: Res<Modal>,
    typing: Res<Typing>,
    run: Res<Run>,
    buttons: Query<&Interaction, With<Focusable>>,
    mut nav: MessageWriter<Nav>,
    mut press: MessageWriter<Press>,
) {
    if typing.0 {
        return;
    }
    for (key, n) in [
        (KeyCode::ArrowUp, Nav::Up),
        (KeyCode::ArrowDown, Nav::Down),
        (KeyCode::ArrowLeft, Nav::Left),
        (KeyCode::ArrowRight, Nav::Right),
        (KeyCode::Enter, Nav::Ok),
        (KeyCode::NumpadEnter, Nav::Ok),
        (KeyCode::Escape, Nav::Back),
        (KeyCode::Backspace, Nav::Back),
    ] {
        if keys.just_pressed(key) {
            nav.write(n);
        }
    }
    // Las instrucciones y los resultados de un minijuego se manejan como un menú.
    let menu = *screen.get() == Screen::Minigame && run.in_menu();
    let playing = screen.get().in_game() && modal.is_none() && !menu;
    if !playing {
        if keys.just_pressed(KeyCode::Space) {
            nav.write(Nav::Ok);
        }
        // En la sala, pulsar tu tecla te reserva el sitio.
        if menu || matches!(screen.get(), Screen::Players | Screen::Avatars | Screen::Config) {
            for i in 1..MAX_PLAYERS {
                if keys.just_pressed(KEYS[i].0) {
                    seats.0[i].keyboard = true;
                }
            }
        }
        return;
    }
    // Pulsar «Pausa» o «Ver isla» con el ratón no es tirar el dado.
    let busy = buttons.iter().any(|i| *i != Interaction::None);
    for (i, p) in session.players.iter().enumerate() {
        let click = i == 0 && !busy && mouse.just_pressed(MouseButton::Left);
        if !p.cpu && (keys.just_pressed(KEYS[i].0) || click) {
            if !seats.0[i].keyboard {
                seats.0[i].keyboard = true;
            }
            press.write(Press(i));
        }
    }
}
