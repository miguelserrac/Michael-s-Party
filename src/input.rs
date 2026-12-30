//! Entrada unificada: teclado, ratón y móviles acaban en los mismos mensajes. En los
//! minijuegos con mando propio, las teclas hacen lo que toque según ese mando.

use bevy::prelude::*;

use crate::minigames::Run;
use crate::network::{Choice, Pad, PhoneView, PhoneViews};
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

/// El jugador ha tocado una tecla de su mando: color, lado, hueco o elección.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pick(pub usize, pub u8);

/// Cómo tiene cada jugador el móvil: lo dan los sensores, la palanca táctil o las flechas.
#[derive(Resource, Default)]
pub struct Motion {
    /// De -1 a 1: a la derecha y hacia delante son positivas.
    pub tilt: [Vec2; MAX_PLAYERS],
    /// Fuerza de la última agitación, en m/s².
    pub shake: [f32; MAX_PLAYERS],
    /// Punto señalado en el mapa del móvil, con los mismos ejes.
    pub aim: [Vec2; MAX_PLAYERS],
    /// Tiene pulsado el botón de mantener.
    pub hold: [bool; MAX_PLAYERS],
}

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
            .add_message::<Pick>()
            .init_resource::<Motion>()
            .init_resource::<Typing>()
            .add_systems(PreUpdate, keyboard.after(bevy::input::InputSystems));
    }
}

/// Número de una tecla numérica, de 0 a 8, en la fila de arriba o en el teclado numérico.
pub const DIGITS: [[KeyCode; 2]; 9] = [
    [KeyCode::Digit1, KeyCode::Numpad1],
    [KeyCode::Digit2, KeyCode::Numpad2],
    [KeyCode::Digit3, KeyCode::Numpad3],
    [KeyCode::Digit4, KeyCode::Numpad4],
    [KeyCode::Digit5, KeyCode::Numpad5],
    [KeyCode::Digit6, KeyCode::Numpad6],
    [KeyCode::Digit7, KeyCode::Numpad7],
    [KeyCode::Digit8, KeyCode::Numpad8],
    [KeyCode::Digit9, KeyCode::Numpad9],
];

/// Izquierda, derecha, arriba y abajo del jugador en el PC: el 1 usa las flechas o WASD
/// (salvo la A si es de otro) y el 2, IJKL.
fn arrows(i: usize, spare_a: bool) -> [Vec<KeyCode>; 4] {
    use KeyCode::*;
    match i {
        0 => [if spare_a { vec![ArrowLeft, KeyA] } else { vec![ArrowLeft] }, vec![ArrowRight, KeyD], vec![ArrowUp, KeyW], vec![ArrowDown, KeyS]],
        1 => [vec![KeyJ], vec![KeyL], vec![KeyI], vec![KeyK]],
        _ => Default::default(),
    }
}

/// Siguiente opción libre: con una sola tecla también se puede elegir en secreto.
fn next_choice(options: &[Choice], picked: Option<u8>) -> Option<u8> {
    let n = options.len();
    let from = picked.map_or(0, |p| p as usize + 1);
    (0..n).map(|k| (from + k) % n).find(|k| !options[*k].off).map(|k| k as u8)
}

pub fn keyboard(
    time: Res<Time<Real>>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    windows: Query<&Window>,
    screen: Res<State<Screen>>,
    session: Res<Session>,
    mut seats: ResMut<Seats>,
    modal: Res<Modal>,
    typing: Res<Typing>,
    run: Res<Run>,
    views: Res<PhoneViews>,
    mut motion: ResMut<Motion>,
    buttons: Query<&Interaction, Or<(With<Focusable>, With<crate::ask::AskOption>)>>,
    mut nav: MessageWriter<Nav>,
    mut press: MessageWriter<Press>,
    (mut pick, mut last_cursor): (MessageWriter<Pick>, Local<Option<Vec2>>),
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
        // En la sala, pulsar tu tecla te reserva el sitio; otra vez, lo suelta.
        if matches!(screen.get(), Screen::Players | Screen::Avatars | Screen::Config) && matches!(modal.0, None | Some(Overlay::NeedTwo)) {
            for i in 1..MAX_PLAYERS {
                if keys.just_pressed(KEYS[i].0) && !seats.0[i].online() {
                    seats.0[i].keyboard ^= true;
                }
            }
        }
        return;
    }
    // Pulsar «Pausa» o «Ver isla» con el ratón no es tirar el dado.
    let busy = buttons.iter().any(|i| *i != Interaction::None);
    let click = !busy && mouse.just_pressed(MouseButton::Left);
    // Dónde está el ratón: de -1 a 1, con el centro de la ventana en el 0.
    let cursor = windows.iter().next().and_then(|w| {
        let p = w.cursor_position()?;
        Some((p - w.size() / 2.0) / (w.height() / 2.0) * Vec2::new(1.0, -1.0))
    });
    let mut claims = vec![];
    let moved = cursor;
    for (i, p) in session.players.iter().enumerate() {
        if p.cpu {
            continue;
        }
        let action = keys.just_pressed(KEYS[i].0);
        let view = if *screen.get() == Screen::Minigame { views.0[i].as_ref() } else { None };
        let Some(PhoneView::Pad { pad, enabled, .. }) = view else {
            if action || (i == 0 && click) {
                claims.push(i);
                press.write(Press(i));
            }
            continue;
        };
        let dirs = arrows(i, !(session.players.get(2).is_some_and(|p| !p.cpu) && seats.0[2].keyboard));
        let hit = |k: usize| dirs[k].iter().any(|c| keys.just_pressed(*c));
        let digit = (0..9u8).find(|d| if i == 0 { DIGITS[*d as usize].iter().any(|c| keys.just_pressed(*c)) } else { i == 1 && *d < 4 && keys.just_pressed([KeyCode::Digit7, KeyCode::Digit8, KeyCode::Digit9, KeyCode::Digit0][*d as usize]) });
        let key = match pad {
            Pad::Mash { .. } => None,
            // Arriba y abajo también son sacudidas.
            Pad::Shake { .. } if hit(2) || hit(3) => {
                claims.push(i);
                press.write(Press(i));
                None
            }
            Pad::Shake { .. } => None,
            // Levantar el móvil es la flecha de arriba.
            Pad::Flick { balance, .. } if hit(2) || !balance => {
                if hit(2) {
                    claims.push(i);
                    press.write(Press(i));
                }
                None
            }
            Pad::Hold { .. } => {
                if !seats.0[i].online() {
                    motion.hold[i] = keys.pressed(KEYS[i].0) || (i == 0 && !busy && mouse.pressed(MouseButton::Left));
                }
                None
            }
            // El ratón lo lee cada minijuego sobre su escenario; aquí, las flechas.
            Pad::Arena { .. } => {
                let held = |k: usize| dirs[k].iter().any(|c| keys.pressed(*c)) as u8 as f32;
                let step = Vec2::new(held(1) - held(0), held(2) - held(3));
                if step != Vec2::ZERO {
                    claims.push(i);
                    motion.aim[i] = (motion.aim[i] + step * 1.5 * time.delta_secs()).clamp(-Vec2::ONE, Vec2::ONE);
                }
                None
            }
            Pad::Dash { .. } => {
                if !seats.0[i].online() {
                    motion.hold[i] = keys.pressed(KEYS[i].0) || (i == 0 && !busy && mouse.pressed(MouseButton::Left));
                }
                None
            }
            // Tu tecla tira y, si la dejas pulsada, aguanta. Con las dos cuerdas, cada flecha la suya.
            Pad::Rope { both, .. } => {
                if !seats.0[i].online() {
                    let arrow = *both && dirs[..2].iter().flatten().any(|c| keys.pressed(*c));
                    motion.hold[i] = arrow || keys.pressed(KEYS[i].0) || (i == 0 && !busy && mouse.pressed(MouseButton::Left));
                }
                if *both && *enabled {
                    for k in (0..2usize).filter(|k| hit(*k)) {
                        claims.push(i);
                        pick.write(Pick(i, k as u8));
                    }
                }
                None
            }
            // El ratón señala el mismo punto de la pantalla; las flechas, poco a poco.
            Pad::Aim { .. } => {
                let held = |k: usize| dirs[k].iter().any(|c| keys.pressed(*c)) as u8 as f32;
                let step = Vec2::new(held(1) - held(0), held(2) - held(3));
                if step != Vec2::ZERO {
                    claims.push(i);
                    motion.aim[i] = (motion.aim[i] + step * 1.4 * time.delta_secs()).clamp(-Vec2::ONE, Vec2::ONE);
                } else if i == 0 && !seats.0[0].online() && *last_cursor != cursor && let Some(c) = cursor {
                    motion.aim[0] = (c / Vec2::new(16.0 / 9.0, 1.0)).clamp(-Vec2::ONE, Vec2::ONE);
                }
                None
            }
            Pad::Grid { .. } | Pad::Powers { .. } => digit,
            // De 5 en 5: la tecla 1 puja 5 y la 9, 45. Con tu tecla te plantas en 0.
            Pad::Bid { .. } => digit.map(|d| (d + 1) * 5).or(action.then_some(0)),
            Pad::Dirs { .. } | Pad::Brawl { .. } => [2, 3, 0, 1].iter().position(|k| hit(*k)).map(|k| k as u8).or(digit),
            Pad::Tilt { .. } | Pad::Joystick { .. } | Pad::Twin { .. } | Pad::Flick { .. } | Pad::Steer { .. } | Pad::Upright => {
                let flat = matches!(pad, Pad::Tilt { flat: true } | Pad::Flick { .. } | Pad::Steer { flat: true, .. });
                let held = |k: usize| dirs[k].iter().any(|c| keys.pressed(*c)) as u8 as f32;
                let mut want = Vec2::new(held(1) - held(0), held(2) - held(3));
                if i == 0 && mouse.pressed(MouseButton::Left) && !busy && let Some(c) = cursor {
                    want = (c * 1.6).clamp_length_max(1.0);
                }
                if flat {
                    want.y = 0.0;
                }
                if *pad == Pad::Upright {
                    want.x = 0.0;
                }
                // La L del jugador 2 ya es su derecha: el propulsor es la flecha de arriba.
                if pad.holds() && !seats.0[i].online() {
                    motion.hold[i] = held(2) > 0.0 || (i != 1 && keys.pressed(KEYS[i].0));
                }
                // Con el móvil en la mano mandan sus sensores, salvo que se toquen las teclas.
                if want != Vec2::ZERO || !seats.0[i].online() {
                    if want != Vec2::ZERO {
                        claims.push(i);
                    }
                    let k = 1.0 - (-9.0 * time.delta_secs()).exp();
                    motion.tilt[i] = motion.tilt[i].lerp(want.clamp_length_max(1.0), k);
                }
                // Dos botones: la L del jugador 2 ya es su derecha, así que usa las de al lado.
                match pad {
                    Pad::Twin { .. } => {
                        let twin = if i == 0 { [KeyCode::Space, KeyCode::KeyE] } else { [KeyCode::KeyU, KeyCode::KeyO] };
                        twin.iter().position(|c| i < 2 && keys.just_pressed(*c)).or((i == 0 && keys.just_pressed(KeyCode::ControlRight)).then_some(1)).map(|k| k as u8)
                    }
                    _ => None,
                }
            }
            Pad::Sides => match (hit(0), hit(1)) {
                (true, _) => Some(0),
                (_, true) => Some(1),
                _ if i == 0 && click => cursor.map(|c| u8::from(c.x > 0.0)),
                _ => digit,
            },
            Pad::Secret { options, picked } => digit.or(if action { next_choice(options, *picked) } else { None }),
            Pad::Colors { .. } | Pad::Targets { .. } => digit,
        };
        if let Some(k) = key.filter(|k| *enabled && pad.accepts(*k)) {
            claims.push(i);
            pick.write(Pick(i, k));
        }
        // Con la palanca, el ratón sirve para moverse, no para empujar.
        let click = click && !matches!(pad, Pad::Joystick { .. } | Pad::Twin { .. } | Pad::Steer { .. });
        // La L del jugador 2 ya es su cuerda derecha.
        let action = action && !(i == 1 && matches!(pad, Pad::Rope { both: true, .. }));
        if action || (i == 0 && click) {
            claims.push(i);
            press.write(Press(i));
        }
    }
    *last_cursor = moved;
    for i in claims {
        if !seats.0[i].keyboard && !seats.0[i].online() {
            seats.0[i].keyboard = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_key_can_reach_every_free_choice() {
        let o = |off: [bool; 3]| off.map(|x| Choice::new("", "").off(x));
        assert_eq!(next_choice(&o([false; 3]), None), Some(0));
        assert_eq!(next_choice(&o([false; 3]), Some(2)), Some(0));
        assert_eq!(next_choice(&o([false, true, false]), Some(0)), Some(2));
        assert_eq!(next_choice(&o([true; 3]), None), None);
    }

    #[test]
    fn player_one_leaves_the_a_key_to_its_owner() {
        assert!(arrows(0, true)[0].contains(&KeyCode::KeyA));
        assert!(!arrows(0, false)[0].contains(&KeyCode::KeyA));
        assert!(arrows(4, true).iter().all(Vec::is_empty));
    }
}
