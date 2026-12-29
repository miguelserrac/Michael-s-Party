//! Pantallas de menú y de sala.

use bevy::prelude::*;

use super::nav::{Focusable, Spring};
use super::overlays::avatar_tile;
use super::scenery::pedestal_spots;
use super::widgets::*;
use super::world::WorldLabel;
use super::{Data, UiAction, suggestion};
use crate::avatar::Field;
use crate::avatar::spec::BODY_NAMES;
use crate::catalog::{Filter, Mode};
use crate::geo::*;
use crate::input::KEYS;
use crate::state::*;
use crate::storage::top;
use crate::minigames::MinigameId;

pub fn draw(p: &mut Ui, screen: Screen, d: &mut Data) {
    match screen {
        Screen::Title => title(p, d),
        Screen::MainMenu => main_menu(p, d),
        Screen::HomeParty => home_party(p, d),
        Screen::MinigameSelect => minigame_select(p, d),
        Screen::Tips => tips(p, d),
        Screen::Records => records(p, d),
        Screen::Studio => studio(p, d),
        Screen::Players => players(p, d),
        Screen::Avatars => avatars(p, d),
        Screen::Config => config(p, d),
        Screen::Board | Screen::Party | Screen::Minigame | Screen::Ceremony => {}
    }
}

fn phones_label(d: &Data) -> String {
    match d.seats.online() {
        0 => "Mandos / QR".into(),
        1 => "Mandos / QR (1 conectado)".into(),
        n => format!("Mandos / QR ({n} conectados)"),
    }
}

/// Logotipo: «Michael's» con chistera sobre «Party» de colores.
pub fn logo(p: &mut Ui, x: f32, y: f32, k: f32) {
    let letters = |p: &mut Ui, text: &str, size: f32, colors: &[Color]| {
        p.spawn(Node { align_items: AlignItems::Center, column_gap: px(size * 0.01), ..default() }).with_children(|p| {
            for (i, ch) in text.chars().enumerate() {
                let fill = colors[i % colors.len()];
                stroked(p, &ch.to_string(), Stroke { size, fill, outline: Color::WHITE, width: size * 0.035, shadow: Some(alpha(NIGHT, 0.28)) });
            }
        });
    };
    p.spawn((
        Node { flex_direction: FlexDirection::Column, align_items: AlignItems::Center, ..at(x, y, 760.0 * k, 330.0 * k) },
        Spring::from(0.7),
    ))
    .with_children(|p| {
        p.spawn(Node { height: px(112.0 * k), ..default() }).with_children(|p| letters(p, "Michael's", 96.0 * k, &[PLUM]));
        p.spawn(Node { height: px(200.0 * k), ..default() }).with_children(|p| letters(p, "Party", 206.0 * k, &[PINK, AMBER, GOLD, MINT, SKY]));
        // Chistera ladeada sobre la M.
        p.spawn((at(134.0 * k, -40.0 * k, 96.0 * k, 80.0 * k), UiTransform::from_rotation(Rot2::radians(-0.2)))).with_children(|p| {
            for (r, c) in [([18.0, 0.0, 60.0, 58.0], NIGHT), ([18.0, 40.0, 60.0, 13.0], PINK), ([0.0, 53.0, 96.0, 13.0], NIGHT)] {
                let [x, y, w, h] = r.map(|v| v * k);
                p.spawn((Node { border_radius: BorderRadius::all(px(5.0 * k)), ..at(x, y, w, h) }, BackgroundColor(c)));
            }
        });
    });
}

fn title(p: &mut Ui, d: &mut Data) {
    logo(p, 260.0, 92.0, 1.0);
    p.spawn((
        Node { border: UiRect::all(px(BEVEL)), border_radius: BorderRadius::MAX, ..centered(at(230.0, 516.0, 820.0, 72.0)) },
        vertical(Color::WHITE, hex(0xd9e1f7)),
        BorderColor::all(Color::WHITE),
        bevel(false),
        raised(VIOLET, 0.8),
        springy(UiAction::Goto(Screen::MainMenu)),
    ))
    .with_children(|p| {
        reflect(p, BorderRadius::MAX, percent(47.0), 1.2);
        label(p, "Pulsa Espacio / Clic o conecta tu móvil para empezar", 28.0, INK);
        glint(p, 33.0);
    });
    btn(phones_label(d), SKY, UiAction::Open(Overlay::Qr), at(480.0, 610.0, 320.0, 56.0)).size(20.0).round().spawn(p);
    p.spawn(centered(at(0.0, 684.0, 1280.0, 26.0)))
        .with_children(|p| label(p, format!("v{} · Software libre, licencia MIT", env!("CARGO_PKG_VERSION")), 15.0, hex(0x6d7492)));
}

fn mode_card(p: &mut Ui, r: [f32; 4], m: Mode, color: Color, footer: Option<&str>, d: &mut Data) {
    let i = m.info();
    let image = d.photos.mode(m);
    card(p, r, i.title, color, image, footer, !i.playable, UiAction::Open(Overlay::Detail(Game::Mode(m))));
}

/// Lo que dura un modo, para la esquina de su tarjeta.
fn minutes(m: Mode) -> String {
    format!("{} min", m.info().minutes)
}

fn bottom_row(p: &mut Ui) {
    btn("Sugerencias", VIOLET, UiAction::Goto(Screen::Tips), at(75.0, 574.0, 360.0, 88.0)).size(33.0).round().spawn(p);
    btn("Récords", SKY, UiAction::Goto(Screen::Records), at(460.0, 574.0, 360.0, 88.0)).size(33.0).round().spawn(p);
    btn("Minijuegos", AMBER, UiAction::Goto(Screen::MinigameSelect), at(845.0, 574.0, 361.0, 88.0)).size(33.0).round().spawn(p);
}

fn main_menu(p: &mut Ui, d: &mut Data) {
    btn("Música / Ajustes", VIOLET, UiAction::Open(Overlay::Music), at(480.0, 10.0, 198.0, 40.0)).size(18.0).round().spawn(p);
    btn("Estudio de Avatares", PINK, UiAction::Goto(Screen::Studio), at(690.0, 10.0, 220.0, 40.0)).size(18.0).round().spawn(p);
    btn(phones_label(d), SKY, UiAction::Open(Overlay::Qr), at(922.0, 10.0, 284.0, 40.0)).size(18.0).round().spawn(p);

    let header = |p: &mut Ui, title: &str, color: Color, players: &str, n: usize, w: f32| {
        p.spawn(Node { align_items: AlignItems::Center, justify_content: JustifyContent::SpaceBetween, padding: UiRect::horizontal(px(24.0)), ..at(0.0, 0.0, w - 3.0, 56.0) })
            .with_children(|p| {
                stroked(p, title, Stroke::light(33.0, darken(color, 0.5)));
                p.spawn(Node { align_items: AlignItems::Center, column_gap: px(14.0), ..default() }).with_children(|p| {
                    people(p, n, 19.0, Color::WHITE);
                    chip(p, players, 21.0, alpha(Color::WHITE, 0.95), darken(color, 0.5));
                });
            });
    };
    block(p, [75.0, 61.0, 1131.0, 236.0], CORAL, 56.0, 0.0, |p| {
        header(p, "Juegos de fiesta", CORAL, "De 1 a 8 jugadores", 8, 1131.0);
        for (i, m) in Mode::PARTY.into_iter().enumerate() {
            mode_card(p, [14.0 + i as f32 * 222.0, 68.0, 210.0, 154.0], m, CORAL, Some(&minutes(m)), d);
        }
    });
    block(p, [75.0, 315.0, 689.0, 236.0], AMBER, 56.0, 0.05, |p| {
        header(p, "Juegos en pareja", AMBER, "1 o 2 jugadores", 2, 689.0);
        for (i, m) in Mode::PAIR.into_iter().enumerate() {
            mode_card(p, [14.0 + i as f32 * 222.0, 68.0, 210.0, 154.0], m, AMBER, None, d);
        }
    });
    let image = d.photos.home_party();
    block_button(p, [789.0, 315.0, 417.0, 236.0], MINT, 56.0, 0.1, UiAction::Goto(Screen::HomeParty), |p| {
        header(p, "Fiesta en casa", MINT, "2 a 8", 0, 417.0);
        p.spawn((at(7.0, 78.0, 400.0, 126.0), ImageNode::new(image)));
    });
    bottom_row(p);
}

fn home_party(p: &mut Ui, d: &mut Data) {
    block(p, [290.0, 56.0, 700.0, 494.0], MINT, 46.0, 0.0, |p| {
        p.spawn(Node { align_items: AlignItems::Center, justify_content: JustifyContent::SpaceBetween, padding: UiRect::horizontal(px(46.0)), ..at(0.0, 0.0, 692.0, 46.0) })
            .with_children(|p| {
                stroked(p, "Fiesta en casa", Stroke::light(29.0, darken(MINT, 0.5)));
                chip(p, "De 2 a 8 jugadores", 20.0, alpha(Color::WHITE, 0.95), darken(MINT, 0.5));
            });
        for (i, m) in Mode::HOME.into_iter().enumerate() {
            let (x, y) = if i < 3 { (22.0 + i as f32 * 221.0, 56.0) } else { (132.0 + (i - 3) as f32 * 221.0, 274.0) };
            let r = m.info().range;
            mode_card(p, [x, y, 206.0, 204.0], m, MINT, Some(&format!("{}-{}", r.0, r.1)), d);
        }
    });
    btn("Salir", PINK, UiAction::Goto(Screen::MainMenu), at(1022.0, 454.0, 156.0, 92.0)).size(34.0).radius(12.0).spawn(p);
    bottom_row(p);
}

/// Título de las pantallas secundarias.
fn banner(p: &mut Ui, text: &str, color: Color) {
    p.spawn(centered(at(140.0, 14.0, 1000.0, 70.0)))
        .with_children(|p| stroked(p, text, Stroke::title(48.0, color)));
}

fn minigame_select(p: &mut Ui, d: &mut Data) {
    banner(p, "Minijuegos", INK);
    let filter = d.prefs.filter;
    for (i, c) in Filter::ALL.into_iter().enumerate() {
        let on = filter == c;
        btn(c.label(), if on { PINK } else { AMBER }, UiAction::PickFilter(c), at(40.0, 100.0 + i as f32 * 73.0, 208.0, 64.0))
            .size(if c == Filter::Everyone { 18.0 } else { 21.0 })
            .round()
            .selected(on)
            .spawn(p);
    }
    let games: Vec<_> = filter.games().collect();
    let soon: Vec<_> = filter.soon().collect();
    block(p, [268.0, 92.0, 972.0, 604.0], AMBER, 44.0, 0.0, |p| {
        p.spawn(centered(at(0.0, 0.0, 964.0, 44.0)))
            .with_children(|p| stroked(p, &filter.label(), Stroke::light(27.0, hex(0x7a4300))));
        // Las pestañas grandes van por páginas, a cinco por fila; las pequeñas, a lo grande.
        let pages = games.len().div_ceil(PER_PAGE);
        let cols = if pages > 1 { 5 } else if games.len() > 6 { 4 } else { 3 };
        let (w, h) = match cols {
            5 => (180.0, 152.0),
            4 => (227.0, if soon.is_empty() { 252.0 } else { 220.0 }),
            _ => (306.0, 220.0),
        };
        let page = d.prefs.page.min(pages - 1);
        for (i, id) in games.iter().skip(page * PER_PAGE).take(PER_PAGE).enumerate() {
            let image = d.photos.minigame(*id);
            let r = [12.0 + (i % cols) as f32 * (w + 10.0), 54.0 + (i / cols) as f32 * (h + 8.0), w, h];
            card(p, r, id.info().title, AMBER, image, None, false, UiAction::Open(Overlay::Detail(Game::Minigame(*id))));
        }
        if pages > 1 {
            pager(p, 372.0, 541.0, page, pages, hex(0x7a4300));
            return;
        }
        let y = 54.0 + games.len().div_ceil(cols) as f32 * (h + 8.0) + 8.0;
        for (i, title) in soon.iter().enumerate() {
            p.spawn((
                Node { border: UiRect::all(px(1.5)), border_radius: BorderRadius::all(px(16.0)), flex_direction: FlexDirection::Column, ..centered(at(12.0 + (i % 4) as f32 * 236.0, y, 227.0, 58.0)) },
                well(alpha(Color::WHITE, 0.7)),
            ))
            .with_children(|p| {
                label(p, *title, 18.0, hex(0x5e6685));
                label(p, "Próximamente", 14.0, hex(0x7c84a0));
            });
        }
    });
    back_button(p, 90.0, 546.0, UiAction::Back);
}

/// Minijuegos y marcas que caben en una página.
pub const PER_PAGE: usize = 15;
const MARKS: usize = 20;

/// Flechas para pasar de página, con el número en medio.
fn pager(p: &mut Ui, x: f32, y: f32, page: usize, pages: usize, ink: Color) {
    arrow_button(p, x, y, true, UiAction::Page(-1));
    p.spawn(centered(at(x + 50.0, y, 120.0, 46.0))).with_children(|p| label(p, format!("{} de {pages}", page + 1), 24.0, ink));
    arrow_button(p, x + 174.0, y, false, UiAction::Page(1));
}

/// Cuántas páginas tiene lo que se está viendo.
pub fn pages(screen: Screen, filter: Filter) -> usize {
    match screen {
        Screen::MinigameSelect => filter.games().count().div_ceil(PER_PAGE),
        Screen::Records => (MinigameId::ALL.len() + 1).div_ceil(MARKS),
        _ => 1,
    }
}

fn tips(p: &mut Ui, d: &mut Data) {
    banner(p, "Sugerencias", INK);
    let n = d.seats.humans();
    let (game, why) = suggestion(n, d.prefs.time);
    window(p, 500.0, 104.0, 690.0, 540.0, |p| {
        p.spawn(at(34.0, 22.0, 620.0, 66.0)).with_children(|p| {
            let who = if n == 1 {
                "Hoy juegas en solitario. ¿Cuánto tiempo tienes?".into()
            } else {
                format!("Sois {n} jugadores. ¿Cuánto tiempo tenéis?")
            };
            paragraph(p, format!("¡Hola! Soy Michael, tu anfitrión. {who}"), 25.0, INK, 615.0)
        });
        for (i, t) in ["5 minutos", "Un rato", "Toda la tarde"].into_iter().enumerate() {
            let on = d.prefs.time == i as u8;
            btn(t, if on { PINK } else { VIOLET }, UiAction::PickTime(i as u8), at(34.0 + i as f32 * 210.0, 98.0, 196.0, 62.0))
                .size(24.0)
                .round()
                .selected(on)
                .spawn(p);
        }
        let image = match game {
            Game::Mode(m) => d.photos.mode(m),
            Game::Minigame(m) => d.photos.minigame(m),
        };
        p.spawn(at(34.0, 178.0, 600.0, 34.0)).with_children(|p| label(p, "Te recomiendo…", 24.0, GREY));
        card(p, [34.0, 214.0, 290.0, 238.0], game.title(), VIOLET, image, None, false, UiAction::Open(Overlay::Detail(game)));
        p.spawn(at(346.0, 226.0, 300.0, 200.0)).with_children(|p| paragraph(p, why, 25.0, INK, 300.0));
        btn("¡Vamos!", SKY, UiAction::Open(Overlay::Detail(game)), at(436.0, 456.0, 214.0, 62.0)).size(28.0).round().spawn(p);
    });
    back_button(p, 60.0, 548.0, UiAction::Back);
}

fn records(p: &mut Ui, d: &mut Data) {
    banner(p, "Récords", INK);
    let r = &d.records;
    let row = |p: &mut Ui, y: f32, left: String, right: String, ink: Color| {
        p.spawn((
            Node { align_items: AlignItems::Center, justify_content: JustifyContent::SpaceBetween, padding: UiRect::horizontal(px(14.0)), border: UiRect::all(px(1.5)), border_radius: BorderRadius::all(px(13.0)), ..at(14.0, y, 356.0, 40.0) },
            well(alpha(Color::WHITE, 0.9)),
        ))
        .with_children(|p| {
            label(p, left, 20.0, INK);
            label(p, right, 21.0, ink);
        });
    };
    let best = |b: &Option<crate::storage::Best>, unit: &str| b.as_ref().map(|b| (format!("{} {unit}", crate::minigames::decimal(b.value, if unit == "s" { 1 } else { 0 })), b.name.clone()));
    block(p, [170.0, 92.0, 390.0, 372.0], CORAL, 50.0, 0.0, |p| {
        p.spawn(centered(at(0.0, 0.0, 384.0, 48.0))).with_children(|p| stroked(p, "Partidas ganadas", Stroke::light(27.0, darken(CORAL, 0.45))));
        for (k, (title, wins, played)) in [
            ("Isla Aventura", &r.island_wins, r.island_games),
            ("Minijuegos", &r.minigame_wins, r.minigames_played),
        ]
        .into_iter()
        .enumerate()
        {
            let y = 56.0 + k as f32 * 154.0;
            p.spawn(Node { justify_content: JustifyContent::SpaceBetween, align_items: AlignItems::Center, ..at(20.0, y, 344.0, 28.0) }).with_children(|p| {
                label(p, title, 22.0, hex(0xa82730));
                label(p, format!("{played} {}", if played == 1 { "jugada" } else { "jugadas" }), 18.0, hex(0x6d5560));
            });
            let rows = top(wins, 3);
            if rows.is_empty() {
                p.spawn((Node { border: UiRect::all(px(1.5)), border_radius: BorderRadius::all(px(14.0)), ..centered(at(14.0, y + 32.0, 356.0, 76.0)) }, well(alpha(Color::WHITE, 0.72))))
                    .with_children(|p| label(p, "¡Aún no hay campeones!", 20.0, hex(0xa82730)));
            }
            for (i, (name, n)) in rows.into_iter().enumerate() {
                row(p, y + 30.0 + i as f32 * 41.0, format!("{}º  {name}", i + 1), format!("{n}"), PINK);
            }
        }
    });
    // Los modos en pareja: su mejor marca y, debajo de cada nombre, de quién es.
    block(p, [170.0, 476.0, 390.0, 220.0], AMBER, 46.0, 0.05, |p| {
        p.spawn(centered(at(0.0, 0.0, 384.0, 44.0))).with_children(|p| stroked(p, "En pareja", Stroke::light(25.0, darken(AMBER, 0.5))));
        let boat = best(&r.boat_time, "s").or(r.boat_expert.then(|| ("¡Experto!".into(), String::new())));
        for (i, (title, mark)) in [("Test de la amistad", best(&r.friendship, "puntos")), ("Barco balancín", boat), ("Emparejados", best(&r.pairs, "puntos"))].into_iter().enumerate() {
            let (value, who) = mark.unwrap_or(("—".into(), String::new()));
            p.spawn((Node { border: UiRect::all(px(1.5)), border_radius: BorderRadius::all(px(13.0)), ..at(14.0, 54.0 + i as f32 * 52.0, 356.0, 48.0) }, well(alpha(Color::WHITE, 0.9)))).with_children(|p| {
                p.spawn(Node { flex_direction: FlexDirection::Column, justify_content: JustifyContent::Center, align_items: AlignItems::FlexStart, ..at(12.0, 0.0, 220.0, 45.0) }).with_children(|p| {
                    label(p, title, 19.0, hex(0x9a4f00));
                    if !who.is_empty() {
                        label(p, who, 15.0, INK);
                    }
                });
                p.spawn(Node { align_items: AlignItems::Center, justify_content: JustifyContent::End, ..at(200.0, 0.0, 140.0, 45.0) }).with_children(|p| label(p, value, 21.0, PINK));
            });
        }
    });
    block(p, [580.0, 92.0, 660.0, 604.0], SKY, 54.0, 0.1, |p| {
        p.spawn(centered(at(0.0, 0.0, 420.0, 54.0))).with_children(|p| stroked(p, "Mejores marcas", Stroke::light(28.0, darken(SKY, 0.5))));
        let rounds = match &r.island_rounds {
            Some(b) => (format!("{} rondas", b.value as u32), b.name.clone()),
            None => ("—".into(), String::new()),
        };
        let mut marks = vec![("Isla Aventura", rounds)];
        marks.extend(MinigameId::ALL.map(|id| {
            let m = id.mark();
            (id.info().title, match r.best(id) {
                Some(b) => (m.format(b.value), b.name.clone()),
                None => ("—".into(), String::new()),
            })
        }));
        let total = pages(Screen::Records, Filter::All);
        let page = d.prefs.page.min(total - 1);
        pager(p, 416.0, 4.0, page, total, Color::WHITE);
        for (i, (title, (value, who))) in marks.into_iter().skip(page * MARKS).take(MARKS).enumerate() {
            let (cx, cy) = ((i % 2) as f32, (i / 2) as f32);
            p.spawn((
                Node { border: UiRect::all(px(1.5)), border_radius: BorderRadius::all(px(13.0)), ..at(12.0 + cx * 320.0, 63.0 + cy * 53.0, 311.0, 48.0) },
                well(alpha(Color::WHITE, 0.9)),
            ))
            .with_children(|p| {
                p.spawn(Node { flex_direction: FlexDirection::Column, justify_content: JustifyContent::Center, align_items: AlignItems::FlexStart, ..at(11.0, 0.0, 200.0, 45.0) }).with_children(|p| {
                    // Los títulos largos encogen: nada salta de línea.
                    let size = (345.0 / title.chars().count() as f32).clamp(12.0, 17.5);
                    p.spawn((Text::new(title), bold(size), TextColor(hex(0x1b62c4)), TextLayout::new_with_no_wrap()));
                    if !who.is_empty() {
                        label(p, who, 14.0, INK);
                    }
                });
                p.spawn(Node { align_items: AlignItems::Center, justify_content: JustifyContent::End, ..at(196.0, 0.0, 102.0, 45.0) }).with_children(|p| label(p, value, 20.0, PINK));
            });
        }
    });
    back_button(p, 34.0, 548.0, UiAction::Back);
}

fn arrow_button(p: &mut Ui, x: f32, y: f32, left: bool, action: UiAction) {
    let s = 42.0;
    p.spawn((
        Node { border: UiRect::all(px(BEVEL)), border_radius: BorderRadius::MAX, ..at(x, y, s, s) },
        vertical(Color::WHITE, hex(0xc6d0ea)),
        BorderColor::all(Color::WHITE),
        bevel(false),
        raised(VIOLET, 0.6),
        springy(action),
    ))
    .with_children(|p| {
        reflect(p, BorderRadius::MAX, percent(46.0), 1.0);
        let side = if left { -1.0 } else { 1.0 };
        for up in [-1.0f32, 1.0] {
            p.spawn((
                Node { border_radius: BorderRadius::MAX, ..at(10.0 + side * 0.5, 15.5 + up * 4.6, 16.0, 5.0) },
                BackgroundColor(PLUM),
                UiTransform::from_rotation(Rot2::radians(side * -up * 0.78)),
            ));
        }
    });
}

fn studio(p: &mut Ui, d: &mut Data) {
    banner(p, "Estudio de Avatares", INK);
    // Izquierda: biblioteca.
    let draft = d.studio.draft.clone();
    window(p, 40.0, 100.0, 340.0, 440.0, |p| {
        p.spawn(centered(at(0.0, 6.0, 334.0, 40.0))).with_children(|p| label(p, "Tus avatares", 24.0, PLUM));
        let list = d.library.avatars.clone();
        let cols = if list.len() <= 12 { 3 } else if list.len() <= 20 { 4 } else { 6 };
        let w = 312.0 / cols as f32 - 6.0;
        p.spawn(Node { flex_wrap: FlexWrap::Wrap, column_gap: px(6.0), row_gap: px(6.0), align_content: AlignContent::Start, ..at(13.0, 48.0, 314.0, 380.0) })
            .with_children(|p| {
                for a in list.iter().rev().take(cols * (376.0 / (w + 6.0)) as usize) {
                    avatar_tile(p, a, w, a.id == draft.id, UiAction::StudioPick(a.id.clone()), d);
                }
            });
    });
    // Derecha: el sexo, con sus dos botones, y debajo los demás rasgos.
    window(p, 860.0, 72.0, 384.0, 636.0, |p| {
        p.spawn(centered(at(12.0, 5.0, 354.0, 18.0))).with_children(|p| label(p, Field::Body.label(), 15.0, hex(0x6d7492)));
        for (k, name) in BODY_NAMES.into_iter().enumerate() {
            let on = draft.body as usize == k;
            let color = if !on { hex(0xaab2cc) } else if k == 0 { SKY } else { PINK };
            btn(name, color, UiAction::StudioSet(Field::Body, k as u8), at(12.0 + 181.0 * k as f32, 25.0, 173.0, 46.0)).size(24.0).round().selected(on).spawn(p);
        }
        for (i, f) in Field::ALL.into_iter().filter(|f| *f != Field::Body).enumerate() {
            let y = 80.0 + i as f32 * 42.2;
            for (x, left) in [(12.0, true), (318.0, false)] {
                p.spawn((at(x, y - 1.0, 42.0, 42.0), UiTransform::from_scale(Vec2::splat(0.86)))).with_children(|p| arrow_button(p, 0.0, 0.0, left, UiAction::StudioStep(f, if left { -1 } else { 1 })));
            }
            let v = draft.field(f) as usize;
            p.spawn(Node { flex_direction: FlexDirection::Column, ..centered(at(62.0, y, 252.0, 40.0)) }).with_children(|p| {
                label(p, f.label(), 13.0, hex(0x6d7492));
                if let Some(c) = f.palette() {
                    p.spawn(Node { column_gap: px(3.0), align_items: AlignItems::Center, height: px(24.0), ..default() }).with_children(|p| {
                        for (k, col) in c.iter().enumerate() {
                            let s = if k == v { 23.0 } else { 14.0 };
                            p.spawn((
                                Node { width: px(s), height: px(s), border: UiRect::all(px(if k == v { 3.0 } else { 1.0 })), border_radius: BorderRadius::MAX, ..default() },
                                BackgroundColor(hex(*col)),
                                BorderColor::all(if k == v { PINK } else { hex(0xd5d9e8) }),
                            ));
                        }
                    });
                } else if let Some(n) = f.names() {
                    label(p, n[v], 20.0, INK);
                }
            });
        }
    });
    // Centro: nombre bajo el avatar.
    let shown = if d.studio.naming { format!("{}|", draft.name) } else { draft.name.clone() };
    btn(shown, if d.studio.naming { PINK } else { SKY }, UiAction::StudioName, at(470.0, 560.0, 300.0, 58.0)).size(29.0).round().selected(d.studio.naming).spawn(p);
    let hint = if d.studio.naming { "Escribe el nombre y pulsa Intro" } else if d.studio.message.is_empty() { "Pulsa el nombre para cambiarlo" } else { d.studio.message };
    p.spawn(centered(at(420.0, 620.0, 400.0, 26.0))).with_children(|p| label(p, hint, 17.0, hex(0x555d7c)));
    btn("Nuevo", VIOLET, UiAction::StudioNew, at(172.0, 556.0, 100.0, 50.0)).size(20.0).round().spawn(p);
    btn("Al azar", GOLD, UiAction::StudioRandom, at(280.0, 556.0, 106.0, 50.0)).size(20.0).round().spawn(p);
    let own = !draft.id.starts_with("pre-") && d.library.avatars.iter().any(|a| a.id == draft.id);
    btn("Borrar", GREY, UiAction::StudioDelete, at(172.0, 616.0, 214.0, 46.0)).size(20.0).round().enabled(own).spawn(p);
    btn("Guardar", MINT, UiAction::StudioSave, at(520.0, 650.0, 200.0, 58.0)).size(28.0).round().spawn(p);
    back_button(p, 44.0, 552.0, UiAction::Back);
}

/// Quién juega, de un vistazo: tantos móviles y tantas CPU.
fn summary(p: &mut Ui, d: &Data, x: f32, y: f32, w: f32) {
    let total = d.lobby.players;
    let people = d.seats.humans();
    p.spawn((
        Node { border: UiRect::all(px(RIM)), border_radius: BorderRadius::MAX, column_gap: px(9.0), ..centered(at(x, y, w, 50.0)) },
        BackgroundColor(alpha(Color::WHITE, 0.92)),
        BorderColor::all(Color::WHITE),
        soft_shadow(0.25),
    ))
    .with_children(|p| {
        for i in 0..total {
            if d.seats.human(i) { phone(p, 17.0, i, true) } else { robot(p, 25.0, hex(0x8f93a8)) }
        }
        label(p, d.seats.summary(total), if people > 4 { 20.0 } else { 22.0 }, PLUM);
    });
}

fn players(p: &mut Ui, d: &mut Data) {
    lobby_header(p, d.lobby.game.title(), "Número de jugadores");
    let least = d.lobby.least(&d.seats);
    for i in 0..MAX_PLAYERS {
        let n = i + 1;
        let (x, y) = (70.0 + (i % 4) as f32 * 156.0, 150.0 + (i / 4) as f32 * 166.0);
        let on = n == d.lobby.players;
        let node = Node { flex_direction: FlexDirection::Column, ..at(x, y, 142.0, 152.0) };
        btn("", if on { PINK } else { hex(0x8a74ee) }, UiAction::SetPlayers(n), node).selected(on).enabled(n >= least && n <= d.lobby.game.max_players()).spawn(p);
        p.spawn(Node { flex_direction: FlexDirection::Column, ..centered(at(x, y, 142.0, 152.0)) }).with_children(|p| {
            stroked(p, &n.to_string(), Stroke::light(70.0, PLUM));
            stroked(p, if n == 1 { "jugador" } else { "jugadores" }, Stroke::light(22.0, PLUM));
        });
    }
    summary(p, d, 70.0, 484.0, 610.0);
    let hint = match d.seats.humans() {
        n if n > d.lobby.game.min_players() => format!("Ya sois {n}: el total no puede bajar de {n}. Lo que falte lo pone la CPU."),
        _ => "Lo que falte lo juega la CPU. ¿Sin móvil? Pulsa L para ser J2.".into(),
    };
    p.spawn(centered(at(70.0, 537.0, 610.0, 28.0))).with_children(|p| label(p, hint, 17.0, hex(0x555d7c)));

    p.spawn((
        Node { border: UiRect::all(px(BEVEL)), border_radius: BorderRadius::all(px(26.0)), ..at(730.0, 164.0, 480.0, 400.0) },
        pearl(0.92),
        BorderColor::all(Color::WHITE),
        bevel(false),
        raised(VIOLET, 0.8),
    ))
    .with_children(|p| {
        for i in 0..MAX_PLAYERS {
            let seat = &d.seats.0[i];
            let on = seat.online();
            let (x, y) = (24.0 + (i % 4) as f32 * 108.0, 14.0 + (i / 4) as f32 * 148.0);
            p.spawn(Node { flex_direction: FlexDirection::Column, row_gap: px(6.0), ..centered(at(x, y, 100.0, 144.0)) }).with_children(|p| {
                phone(p, 54.0, i, on);
                let (text, c) = if on {
                    (seat.spec.name.clone(), hex(0x1b62c4))
                } else if d.seats.human(i) {
                    (format!("Tecla {}", KEYS[i].1), hex(0x1b62c4))
                } else {
                    ("Libre".into(), hex(0x7c84a0))
                };
                label(p, text, 16.0, c);
            });
        }
        btn("Añadir mandos", PINK, UiAction::Open(Overlay::Qr), at(92.0, 316.0, 290.0, 66.0)).size(28.0).radius(14.0).spawn(p);
    });
    back_button(p, 112.0, 566.0, UiAction::Back);
    btn("Aceptar", PINK, UiAction::Goto(Screen::Avatars), at(836.0, 588.0, 306.0, 84.0)).size(33.0).round().spawn(p);
}

/// Placas con nombre y color delante de cada pedestal.
fn placards(p: &mut Ui, d: &mut Data, clickable: bool) {
    let total = d.lobby.players;
    let w = if total > 5 { 138.0 } else { 190.0 };
    for (i, spot) in pedestal_spots(total).into_iter().enumerate() {
        let seat = &d.seats.0[i];
        let human = d.seats.human(i);
        let color = if human { PLAYER_COLORS[i] } else { hex(0x8f93a8) };
        let info = match (human, seat.online()) {
            (true, false) => format!("J{} · {}", i + 1, KEYS[i].1),
            _ => d.seats.label(i),
        };
        // Los rótulos viven en coordenadas de mundo: fuera del lienzo centrado.
        let mut e = p.spawn((
            Node { position_type: PositionType::Absolute, width: px(w), height: px(72.0), border: UiRect::all(px(BEVEL)), border_radius: BorderRadius::all(px(16.0)), ..default() },
            vertical(Color::WHITE, hex(0xdde4f6)),
            BorderColor::all(Color::WHITE),
            bevel(false),
            raised(color, 0.8),
            WorldLabel::point(spot + Vec3::new(-0.055 * spot.x, if total > 5 { 0.2 } else { 0.42 }, 0.8)),
            Visibility::Hidden,
            Spring::default(),
            Outline::new(px(4.0), px(1.0), Color::NONE),
        ));
        if clickable {
            e.insert((Focusable::new(UiAction::Open(Overlay::PickAvatar(i))), Interaction::None));
        }
        let name = seat.spec.name.clone();
        let ready = seat.ready && seat.online();
        e.with_children(|p| {
            p.spawn((
                Node { border_radius: BorderRadius::px(13.0, 13.0, 0.0, 0.0), ..centered(at(0.0, 0.0, w - 6.0, 40.0)) },
                jelly(color),
            ))
            .with_children(|p| {
                reflect(p, BorderRadius::px(11.0, 11.0, 8.0, 8.0), percent(46.0), 0.7);
                let size = (w * 1.5 / name.chars().count().max(6) as f32).min(26.0);
                stroked(p, &name, Stroke::light(size, darken(color, 0.5)));
            });
            p.spawn(Node { column_gap: px(7.0), ..centered(at(0.0, 40.0, w - 6.0, 26.0)) }).with_children(|p| {
                if human { phone(p, 12.0, i, seat.online()) } else { robot(p, 19.0, color) }
                label(p, info, 17.0, INK);
            });
            if ready {
                check(p, w - 22.0, -16.0, 36.0);
            }
        });
    }
}

fn avatars(p: &mut Ui, d: &mut Data) {
    lobby_header(p, d.lobby.game.title(), "Confirmar avatares");
    summary(p, d, 340.0, 138.0, 600.0);
    placards(p, d, true);
    back_button(p, 112.0, 566.0, UiAction::Back);
    btn("Cambiar Avatar", PINK, UiAction::Open(Overlay::PickAvatar(0)), at(360.0, 592.0, 320.0, 84.0)).size(31.0).radius(16.0).spawn(p);
    btn("Aceptar", PINK, UiAction::Goto(Screen::Config), at(836.0, 588.0, 306.0, 90.0)).size(33.0).round().spawn(p);
}

fn config(p: &mut Ui, d: &mut Data) {
    lobby_header(p, d.lobby.game.title(), "Últimos ajustes");
    summary(p, d, 340.0, 138.0, 600.0);
    let island = d.lobby.game == Game::Mode(Mode::Island);
    let trio = d.lobby.game == Game::Mode(Mode::ColorTrio);
    let boat = d.lobby.game == Game::Mode(Mode::BalanceBoat);
    let rows = 1 + (island || trio) as usize;
    let h = 26.0 + rows as f32 * 134.0 + if boat { 56.0 } else { 0.0 };
    let top = 142.0 + (430.0 - h) / 2.0;
    p.spawn((
        Node { border: UiRect::all(px(BEVEL)), border_radius: BorderRadius::all(px(26.0)), ..at(200.0, top, 880.0, h) },
        pearl(0.93),
        BorderColor::all(Color::WHITE),
        bevel(false),
        raised(VIOLET, 0.85),
        Spring::pop(0.0),
    ))
    .with_children(|p| {
        let mut y = 12.0;
        // La última opción puede llevar candado.
        let mut row = |p: &mut Ui, title: &str, options: Vec<(String, bool, UiAction)>, locked: bool| {
            p.spawn(centered(at(0.0, y, 874.0, 40.0))).with_children(|p| label(p, title, 27.0, INK));
            let n = options.len() as f32;
            let w = (780.0 - (n - 1.0) * 24.0) / n;
            let last = options.len() - 1;
            for (i, (text, on, action)) in options.into_iter().enumerate() {
                let shut = locked && i == last;
                // El candado también ocupa.
                let size = ((w - if shut { 34.0 } else { 0.0 }) * 1.6 / text.chars().count() as f32).min(25.0);
                btn(text, if on { PINK } else { SKY }, action, at(47.0 + i as f32 * (w + 24.0), y + 46.0, w, 72.0)).size(size).selected(on).locked(shut).spawn(p);
            }
            y += 134.0;
        };
        if boat {
            // El compañero es siempre una CPU experta: aquí se elige la mar.
            let open = d.records.boat_expert;
            row(p, "¿Qué travesía hacéis?", Voyage::ALL.map(|v| (v.label().into(), d.lobby.voyage == v, UiAction::SetVoyage(v))).into(), !open);
            let about = match d.lobby.voyage {
                Voyage::Calm => "Sol y mar en calma: para cogerle el truco al mástil.",
                Voyage::Sunset => "Atardecer con barriles: hay huecos ocupados y menos margen.",
                Voyage::Storm => "Tormenta, olas y velas rotas. Solo para lobos de mar.",
                Voyage::TimeTrial => "Los veinte tripulantes seguidos, contra el reloj.",
            };
            p.spawn(centered(at(40.0, 134.0, 794.0, 34.0))).with_children(|p| label(p, about, 22.0, hex(0x454d70)));
            if !open {
                p.spawn(centered(at(40.0, 166.0, 794.0, 28.0))).with_children(|p| label(p, "Superad Experto y se abrirá Contrarreloj.", 19.0, hex(0x6d7492)));
            }
            return;
        }
        row(p, if d.lobby.game.max_players() == 2 { "Nivel de la CPU" } else { "Nivel de habilidad de los rivales" }, Difficulty::ALL.map(|x| (x.label().into(), d.lobby.difficulty == x, UiAction::SetDifficulty(x))).into(), false);
        if island {
            let best = Movement::recommended(d.lobby.players);
            let option = |m: Movement, t: &str| {
                let text = if m == best { format!("{t} (recomendado)") } else { t.into() };
                (text, d.lobby.movement() == m, UiAction::SetMovement(m))
            };
            row(p, "¿Cómo os movéis por la isla?", vec![option(Movement::Parallel, "Paralelo rápido"), option(Movement::Classic, "Clásico por turnos")], false);
        }
        if trio {
            row(p, "¿Cuántas series jugáis?", [3, 5].map(|n| (format!("{n} series"), d.lobby.series == n, UiAction::SetSeries(n))).into(), false);
        }
    });
    back_button(p, 112.0, 566.0, UiAction::Back);
    btn("¡A jugar!", PINK, UiAction::Start, at(836.0, 588.0, 306.0, 90.0)).size(35.0).round().spawn(p);
}
