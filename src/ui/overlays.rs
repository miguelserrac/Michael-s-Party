//! Ventanas superpuestas: detalle de modo, QR, elección de avatar, pausa y avisos.

use bevy::asset::RenderAssetUsages;
use bevy::image::ImageSampler;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use qrcode::{Color as Module, EcLevel, QrCode};

use super::nav::{Focusable, ModalRoot, Spring};
use super::widgets::*;
use super::{Data, UiAction, canvas};
use crate::avatar::AvatarSpec;
use crate::geo::*;
use crate::state::*;

/// Código QR en memoria, con su margen reglamentario y sin suavizado.
pub fn qr_image(url: &str) -> Image {
    let code = QrCode::with_error_correction_level(url, EcLevel::M).expect("una URL corta siempre cabe");
    let n = code.width();
    let size = n + 8;
    let modules = code.to_colors();
    let mut data = vec![255u8; size * size * 4];
    for (i, m) in modules.iter().enumerate() {
        if *m == Module::Dark {
            let k = ((i / n + 4) * size + i % n + 4) * 4;
            data[k..k + 3].copy_from_slice(&[0x35, 0x12, 0x2c]);
        }
    }
    let mut image = Image::new(
        Extent3d { width: size as u32, height: size as u32, depth_or_array_layers: 1 },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.sampler = ImageSampler::nearest();
    image
}

pub fn draw(commands: &mut Commands, o: Overlay, in_game: bool, qr: Option<Handle<Image>>, d: &mut Data) {
    let root = canvas(commands, 50, |p| {
        // Velo que oscurece y bloquea lo de detrás.
        p.spawn((
            Node { position_type: PositionType::Absolute, left: px(-2000.0), top: px(-2000.0), width: px(5280.0), height: px(4720.0), ..default() },
            BackgroundColor(Color::srgba(0.35, 0.12, 0.22, 0.36)),
            Interaction::None,
        ));
        match o {
            Overlay::Detail(g) => detail(p, g, d),
            Overlay::Qr => qr_window(p, qr, d),
            Overlay::PickAvatar(i) => pick_avatar(p, i, d),
            Overlay::Pause => pause(p, in_game),
            Overlay::Soon => soon(p, d),
            Overlay::Music => music(p, d),
            Overlay::MusicPrompt => music_prompt(p, d),
        }
    });
    commands.entity(root).insert(ModalRoot);
}

fn detail(p: &mut Ui, g: Game, d: &mut Data) {
    let (title, minutes, players, range, text, playable, image) = match g {
        Game::Mode(m) => {
            let i = m.info();
            (i.title, i.minutes, i.players, i.range, i.text, i.playable, d.photos.mode(m))
        }
        Game::Minigame(m) => {
            let i = m.info();
            (i.title, "2", if m.min_players() > 1 { "De 2 a 8 jugadores" } else { "De 1 a 8 jugadores" }, (1, 8), i.text, true, d.photos.minigame(m))
        }
    };
    window(p, 226.0, 60.0, 828.0, 590.0, |p| {
        p.spawn(centered(at(20.0, 14.0, 500.0, 78.0))).with_children(|p| {
            let size = if title.chars().count() > 17 { 34.0 } else { 44.0 };
            stroked(p, title, Stroke::title(size, PINK));
        });
        p.spawn(Node { column_gap: px(4.0), justify_content: JustifyContent::End, align_items: AlignItems::Center, ..at(515.0, 14.0, 288.0, 78.0) })
            .with_children(|p| {
                (0..MAX_PLAYERS).for_each(|i| phone(p, 31.0, i, d.seats.0[i].online()));
            });
        p.spawn((
            Node { border_radius: BorderRadius::all(px(12.0)), overflow: Overflow::clip(), ..at(24.0, 104.0, 256.0, 160.0) },
            ImageNode::new(image),
        ));
        p.spawn((
            Node {
                border: UiRect::all(px(6.0)),
                border_radius: BorderRadius::all(px(12.0)),
                flex_direction: FlexDirection::Column,
                row_gap: px(6.0),
                ..centered(at(24.0, 276.0, 256.0, 218.0))
            },
            BackgroundColor(Color::WHITE),
            BorderColor::all(hex(0xffab98)),
        ))
        .with_children(|p| {
            p.spawn((
                Node { padding: UiRect::axes(px(18.0), px(7.0)), border_radius: BorderRadius::MAX, ..default() },
                BackgroundColor(hex(0xa04d2c)),
            ))
            .with_children(|p| label(p, "Tiempo de juego", 21.0, Color::WHITE));
            p.spawn(Node { align_items: AlignItems::Baseline, column_gap: px(8.0), ..default() }).with_children(|p| {
                label(p, minutes, 60.0, hex(0xa04d2c));
                label(p, "min", 26.0, hex(0xa04d2c));
            });
            label(p, "aprox.", 23.0, hex(0xa04d2c));
        });
        p.spawn((
            Node { border: UiRect::all(px(6.0)), border_radius: BorderRadius::all(px(12.0)), ..at(292.0, 104.0, 508.0, 390.0) },
            BackgroundColor(alpha(Color::WHITE, 0.85)),
            BorderColor::all(hex(0xc9aebb)),
        ))
        .with_children(|p| {
            p.spawn(at(20.0, 18.0, 460.0, 260.0)).with_children(|p| paragraph(p, text, 28.0, INK, 456.0));
            p.spawn((
                Node { column_gap: px(16.0), border_radius: BorderRadius::all(px(9.0)), ..centered(at(6.0, 296.0, 484.0, 76.0)) },
                BackgroundColor(hex(0xdccdd7)),
            ))
            .with_children(|p| {
                people(p, range.1, if range.1 > 4 { 23.0 } else { 36.0 }, Color::WHITE);
                stroked(p, players, Stroke::light(25.0, PLUM));
            });
        });
        if let Game::Minigame(_) = g {
            // Dos toques desde el catálogo: la tarjeta y este botón.
            let total = d.lobby.total_for(g, &d.seats);
            p.spawn(centered(at(150.0, 498.0, 170.0, 80.0))).with_children(|p| paragraph(p, d.seats.summary(total), 20.0, PLUM, 170.0));
            btn("Elegir jugadores", SKY, UiAction::AcceptGame(g), at(330.0, 507.0, 220.0, 62.0)).size(22.0).round().spawn(p);
            btn("¡Jugar ya!", PINK, UiAction::Quick(g), at(566.0, 507.0, 236.0, 62.0)).size(29.0).round().spawn(p);
        } else {
            let (text, color) = if playable { ("Aceptar", SKY) } else { ("Próximamente", GREY) };
            btn(text, color, UiAction::AcceptGame(g), at(560.0, 507.0, 240.0, 62.0)).size(27.0).round().spawn(p);
        }
    });
    back_button(p, 88.0, 556.0, UiAction::CloseOverlay);
}

fn qr_window(p: &mut Ui, qr: Option<Handle<Image>>, d: &mut Data) {
    window(p, 150.0, 46.0, 980.0, 616.0, |p| {
        p.spawn(centered(at(0.0, 12.0, 974.0, 72.0)))
            .with_children(|p| stroked(p, "¡Conecta tu móvil!", Stroke::title(46.0, PINK)));
        match (qr, d.net.url()) {
            (Some(image), Some(url)) => {
                p.spawn((
                    Node { border: UiRect::all(px(7.0)), border_radius: BorderRadius::all(px(20.0)), ..at(36.0, 98.0, 440.0, 440.0) },
                    BackgroundColor(Color::WHITE),
                    BorderColor::all(PLAYER_COLORS[0]),
                    ImageNode::new(image),
                ));
                // Cada modo tiene su código: al cambiar, el QR se vuelve a dibujar al instante.
                let secure = d.net.secure();
                for (x, on, text, color) in [(506.0, false, "Modo Estándar (HTTP)", SKY), (728.0, true, "Modo Sensores (HTTPS)", MINT)] {
                    let chosen = secure == on;
                    btn(text, if chosen { color } else { lighten(color, 0.35) }, UiAction::SetSecure(on), at(x, 96.0, 214.0, 52.0))
                        .size(17.0)
                        .round()
                        .selected(chosen)
                        .enabled(!on || d.net.secure_port.is_some())
                        .spawn(p);
                }
                let steps = if secure {
                    "Para jugar inclinando y agitando el móvil.\nLa primera vez saldrá un aviso de certificado: pulsa «Avanzado» y «Continuar», y luego «Activar sensores»."
                } else {
                    "1. Conecta el móvil a la misma Wi-Fi que este ordenador.\n2. Escanea el código con la cámara.\n3. ¡Crea tu avatar y a jugar!"
                };
                p.spawn(at(506.0, 160.0, 440.0, 130.0)).with_children(|p| paragraph(p, steps, 21.0, INK, 440.0));
                p.spawn(at(506.0, 290.0, 440.0, 28.0)).with_children(|p| label(p, "O escribe en el navegador:", 20.0, GREY));
                p.spawn((
                    Node { border_radius: BorderRadius::all(px(14.0)), ..centered(at(506.0, 318.0, 432.0, 50.0)) },
                    BackgroundColor(hex(0xe2f4ff)),
                ))
                .with_children(|p| label(p, url, 26.0, hex(0x1877c9)));
                if d.net.ips.len() > 1 {
                    btn("¿No conecta? Probar otra red", VIOLET, UiAction::NextNetwork, at(506.0, 550.0, 300.0, 46.0)).size(18.0).round().spawn(p);
                }
            }
            _ => {
                p.spawn(at(60.0, 180.0, 400.0, 200.0)).with_children(|p| {
                    paragraph(p, "No se ha podido abrir la conexión para móviles. Puedes jugar con el teclado; los detalles están en michaels-party.log.", 26.0, INK, 400.0)
                });
            }
        }
        p.spawn(Node { flex_wrap: FlexWrap::Wrap, column_gap: px(12.0), row_gap: px(10.0), justify_content: JustifyContent::Center, ..at(506.0, 380.0, 440.0, 160.0) })
            .with_children(|p| (0..MAX_PLAYERS).for_each(|i| phone(p, 38.0, i, d.seats.0[i].online())));
        let n = d.seats.online();
        let text = match n { 0 => "Ninguno conectado".into(), 1 => "1 conectado".into(), n => format!("{n} conectados") };
        p.spawn(centered(at(36.0, 548.0, 440.0, 50.0))).with_children(|p| label(p, text, 25.0, if n > 0 { hex(0x23a955) } else { GREY }));
    });
    btn("Hecho", SKY, UiAction::CloseOverlay, at(934.0, 588.0, 200.0, 66.0)).size(30.0).round().spawn(p);
}

fn pick_avatar(p: &mut Ui, seat: usize, d: &mut Data) {
    window(p, 120.0, 40.0, 1040.0, 624.0, |p| {
        p.spawn(centered(at(0.0, 10.0, 1034.0, 62.0)))
            .with_children(|p| stroked(p, "Elige avatar", Stroke::title(40.0, PINK)));
        // Pestañas para saltar de jugador en jugador.
        let total = d.lobby.players;
        p.spawn(Node { column_gap: px(8.0), justify_content: JustifyContent::Center, ..at(0.0, 76.0, 1034.0, 50.0) })
            .with_children(|p| {
                for i in 0..total {
                    btn(d.seats.label(i), PLAYER_COLORS[i], UiAction::Open(Overlay::PickAvatar(i)), Node { width: px(100.0), height: px(46.0), ..default() })
                        .size(20.0)
                        .round()
                        .selected(i == seat)
                        .spawn(p);
                }
            });
        let current = d.seats.0[seat].spec.id.clone();
        let avatars: Vec<AvatarSpec> = d.library.avatars.clone();
        // La rejilla encoge para que quepa toda la biblioteca.
        let cols = if avatars.len() <= 24 { 8 } else { 12 };
        let w = 1000.0 / cols as f32 - 8.0;
        p.spawn(Node { flex_wrap: FlexWrap::Wrap, column_gap: px(8.0), row_gap: px(8.0), align_content: AlignContent::Start, overflow: Overflow::visible(), ..at(20.0, 140.0, 1004.0, 380.0) })
            .with_children(|p| {
                for a in avatars.iter().take(cols * if cols == 8 { 3 } else { 5 }) {
                    avatar_tile(p, a, w, *a.id == current, UiAction::SeatAvatar(seat, a.id.clone()), d);
                }
            });
        btn("Crear uno nuevo", VIOLET, UiAction::EditFor(seat), at(560.0, 536.0, 230.0, 60.0)).size(23.0).round().spawn(p);
        btn("Hecho", SKY, UiAction::CloseOverlay, at(806.0, 536.0, 200.0, 60.0)).size(26.0).round().spawn(p);
    });
}

pub(super) fn avatar_tile(p: &mut Ui, a: &AvatarSpec, w: f32, selected: bool, action: UiAction, d: &mut Data) {
    let image = d.photos.portrait(a);
    let name = w * 0.165;
    p.spawn((
        Node {
            width: px(w),
            height: px(w * 0.98),
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Center,
            border: UiRect::all(px(4.0)),
            border_radius: BorderRadius::all(px(w * 0.15)),
            ..default()
        },
        vertical(Color::WHITE, hex(0xf3e9ee)),
        BorderColor::all(if selected { PINK } else { hex(0xf0dbe3) }),
        Spring::default(),
        Outline::new(px(4.0), px(1.0), Color::NONE),
        Focusable::new(action),
        Interaction::None,
    ))
    .with_children(|p| {
        p.spawn((Node { width: px(w * 0.67), height: px(w * 0.67), ..default() }, ImageNode::new(image)));
        p.spawn((
            Text::new(a.name.clone()),
            bold(name.min(w * 1.6 / a.name.chars().count().max(1) as f32)),
            TextColor(INK),
        ));
    });
}

fn pause(p: &mut Ui, in_game: bool) {
    window(p, 400.0, 96.0, 480.0, 528.0, |p| {
        p.spawn(centered(at(0.0, 14.0, 474.0, 84.0)))
            .with_children(|p| stroked(p, "Pausa", Stroke::title(54.0, PINK)));
        btn("Reanudar", SKY, UiAction::CloseOverlay, at(46.0, 108.0, 382.0, 82.0)).size(34.0).round().spawn(p);
        btn("Ver código QR / Mandos", MINT, UiAction::Open(Overlay::Qr), at(46.0, 206.0, 382.0, 76.0)).size(28.0).round().spawn(p);
        btn("Música / Ajustes", VIOLET, UiAction::Open(Overlay::Music), at(46.0, 298.0, 382.0, 76.0)).size(28.0).round().spawn(p);
        if in_game {
            btn("Salir al menú principal", PINK, UiAction::Goto(Screen::MainMenu), at(46.0, 390.0, 382.0, 76.0)).size(28.0).round().spawn(p);
        }
    });
}

fn soon(p: &mut Ui, d: &mut Data) {
    let face = d.photos.portrait(&AvatarSpec::michael());
    window(p, 270.0, 190.0, 740.0, 320.0, |p| {
        p.spawn(at(34.0, 44.0, 210.0, 210.0)).with_children(|p| portrait(p, 210.0, VIOLET, face));
        p.spawn(at(276.0, 34.0, 430.0, 60.0)).with_children(|p| stroked(p, "¡Paciencia!", Stroke::title(40.0, PINK)));
        p.spawn(at(276.0, 108.0, 430.0, 110.0)).with_children(|p| {
            paragraph(p, "Estoy puliendo este modo con mi chistera de trabajo. ¡Llegará muy pronto! Mientras tanto, ¿una Isla Aventura?", 23.0, INK, 430.0)
        });
        btn("¡Vale!", SKY, UiAction::CloseOverlay, at(486.0, 236.0, 210.0, 60.0)).size(27.0).round().spawn(p);
    });
}

/// Carpeta de música y los dos volúmenes.
fn music(p: &mut Ui, d: &mut Data) {
    window(p, 240.0, 56.0, 800.0, 604.0, |p| {
        p.spawn(centered(at(0.0, 10.0, 794.0, 70.0))).with_children(|p| stroked(p, "Música y sonido", Stroke::title(44.0, PINK)));
        // Qué carpeta hay y cuántas canciones trae.
        let writing = d.music.typing.clone();
        p.spawn((
            Node { flex_direction: FlexDirection::Column, row_gap: px(6.0), border: UiRect::all(px(4.0)), border_radius: BorderRadius::all(px(18.0)), overflow: Overflow::clip(), ..centered(at(32.0, 88.0, 730.0, 112.0)) },
            BackgroundColor(Color::WHITE),
            BorderColor::all(if writing.is_some() { PINK } else { hex(0xd9c6f5) }),
        ))
        .with_children(|p| {
            // De una ruta larga se ve el final, que es lo que la distingue.
            let tail = |s: &str| if s.chars().count() > 52 { format!("…{}", s.chars().skip(s.chars().count() - 51).collect::<String>()) } else { s.to_string() };
            match &writing {
                Some(text) => {
                    label(p, "Escribe la ruta de la carpeta y pulsa Intro", 22.0, GREY);
                    label(p, format!("{}|", tail(text)), 24.0, INK);
                }
                None => {
                    label(p, d.music.status(), 30.0, hex(0x7a45c9));
                    let path = d.music.folder().map_or("Tus canciones deben empezar por su número: 001, 002…".into(), |f| tail(&f.to_string_lossy()));
                    label(p, path, 20.0, INK);
                }
            }
        });
        let some = d.music.folder().is_some();
        btn("Seleccionar carpeta…", SKY, UiAction::PickMusicFolder, at(32.0, 212.0, 358.0, 60.0)).size(25.0).round().spawn(p);
        btn(if writing.is_some() { "Usar esta ruta" } else { "Escribir la ruta" }, SKY, UiAction::TypeMusicFolder, at(404.0, 212.0, 358.0, 60.0)).size(25.0).round().spawn(p);
        btn("Volver a buscar", MINT, UiAction::RescanMusic, at(32.0, 284.0, 358.0, 56.0)).size(24.0).round().enabled(some).spawn(p);
        btn("Quitar carpeta", CORAL, UiAction::ForgetMusic, at(404.0, 284.0, 358.0, 56.0)).size(24.0).round().enabled(some).spawn(p);
        let rows = [("Volumen Música", d.settings.music_volume, UiAction::MusicVolume as fn(i8) -> UiAction, VIOLET), ("Volumen Efectos (SFX)", d.settings.sfx_volume, UiAction::SfxVolume, AMBER)];
        for (k, (title, value, action, color)) in rows.into_iter().enumerate() {
            let y = 356.0 + 74.0 * k as f32;
            p.spawn(Node { align_items: AlignItems::Center, ..at(36.0, y, 270.0, 62.0) }).with_children(|p| label(p, title, 24.0, INK));
            btn("−", color, action(-1), at(300.0, y + 3.0, 62.0, 56.0)).size(34.0).round().enabled(value > 0.0).spawn(p);
            p.spawn((Node { border_radius: BorderRadius::MAX, ..at(376.0, y + 19.0, 236.0, 24.0) }, BackgroundColor(hex(0xeadfe6)))).with_children(|p| {
                p.spawn((Node { border_radius: BorderRadius::MAX, ..at(0.0, 0.0, 236.0 * value, 24.0) }, BackgroundColor(color)));
            });
            btn("+", color, action(1), at(626.0, y + 3.0, 62.0, 56.0)).size(34.0).round().enabled(value < 1.0).spawn(p);
            p.spawn(Node { align_items: AlignItems::Center, ..at(698.0, y, 80.0, 62.0) }).with_children(|p| label(p, format!("{} %", (value * 100.0).round()), 22.0, INK));
        }
        btn(format!("Sonido: {}", d.settings.sound.label()), GREY, UiAction::CycleVolume, at(32.0, 516.0, 358.0, 64.0)).size(25.0).round().spawn(p);
        btn("Hecho", PINK, UiAction::CloseOverlay, at(404.0, 516.0, 358.0, 64.0)).size(29.0).round().spawn(p);
    });
}

/// La primera vez que se abre el juego.
fn music_prompt(p: &mut Ui, d: &mut Data) {
    let face = d.photos.portrait(&AvatarSpec::michael());
    window(p, 230.0, 150.0, 820.0, 420.0, |p| {
        p.spawn(at(34.0, 40.0, 200.0, 200.0)).with_children(|p| portrait(p, 200.0, VIOLET, face));
        p.spawn(at(262.0, 30.0, 520.0, 130.0)).with_children(|p| paragraph(p, "¿Quieres añadir una carpeta de música personalizada?", 36.0, PINK, 520.0));
        p.spawn(at(262.0, 146.0, 520.0, 120.0)).with_children(|p| {
            paragraph(p, "El juego no trae canciones, pero puede poner las tuyas en cada pantalla. Solo hace falta que empiecen por su número (001, 002…).", 23.0, INK, 520.0)
        });
        btn("Seleccionar carpeta…", SKY, UiAction::PickMusicFolder, at(34.0, 276.0, 746.0, 60.0)).size(28.0).round().spawn(p);
        btn("Jugar sin música (configurar más tarde)", GREY, UiAction::CloseOverlay, at(34.0, 346.0, 746.0, 52.0)).size(23.0).round().spawn(p);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn qr_has_quiet_zone_and_finder_patterns() {
        let img = qr_image("http://192.168.1.20:7878");
        let w = img.width() as usize;
        let data = img.data.as_ref().unwrap();
        let dark = |x: usize, y: usize| data[(y * w + x) * 4] < 128;
        assert!((0..w).all(|i| !dark(i, 0) && !dark(0, i) && !dark(i, 3) && !dark(w - 1, i)));
        // Esquina superior izquierda: marco 7×7 con anillo blanco.
        assert!((4..11).all(|i| dark(i, 4) && dark(4, i)));
        assert!(!dark(5, 5) && dark(6, 6));
    }
}
