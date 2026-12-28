//! Pantallas de menú y de sala.

use bevy::prelude::*;

use super::nav::{Focusable, Spring};
use super::overlays::avatar_tile;
use super::scenery::pedestal_spots;
use super::widgets::*;
use super::world::WorldLabel;
use super::{Data, UiAction, suggestion};
use crate::avatar::Field;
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
        Screen::Board | Screen::Minigame | Screen::Ceremony => {}
    }
}

fn phones_label(d: &Data) -> String {
    match d.seats.online() {
        0 => "Mandos / QR".into(),
        1 => "Mandos / QR (1 conectado)".into(),
        n => format!("Mandos / QR ({n} conectados)"),
    }
}

/// Logotipo: "Michael's" con chistera sobre "Party" multicolor.
pub fn logo(p: &mut Ui, x: f32, y: f32, k: f32) {
    let shadow = Some(alpha(hex(0x7d1846), 0.55));
    let letters = |p: &mut Ui, text: &str, size: f32, colors: &[Color], tilt: f32| {
        p.spawn(Node { align_items: AlignItems::Center, column_gap: px(size * 0.015), ..default() }).with_children(|p| {
            for (i, ch) in text.chars().enumerate() {
                let wave = if i % 2 == 0 { -1.0 } else { 1.0 };
                p.spawn((
                    Node { top: px(wave * size * 0.025), ..default() },
                    UiTransform::from_rotation(Rot2::radians(wave * tilt)),
                ))
                .with_children(|p| {
                    let fill = colors[i % colors.len()];
                    stroked(p, &ch.to_string(), Stroke { size, fill, outline: Color::WHITE, width: size * 0.06, shadow });
                });
            }
        });
    };
    p.spawn((
        Node { flex_direction: FlexDirection::Column, align_items: AlignItems::Center, ..at(x, y, 760.0 * k, 330.0 * k) },
        Spring::from(0.6),
    ))
    .with_children(|p| {
        p.spawn(Node { height: px(118.0 * k), ..default() })
            .with_children(|p| letters(p, "Michael's", 104.0 * k, &[hex(0x7a4fe0), hex(0x8d63ee)], 0.03));
        p.spawn(Node { height: px(190.0 * k), ..default() }).with_children(|p| {
            letters(p, "Party", 196.0 * k, &[hex(0xff2f92), hex(0xff7a1f), hex(0xffb800), hex(0x2fbf62), hex(0x2f9bff)], 0.05)
        });
        // Chistera ladeada sobre la M.
        p.spawn((at(128.0 * k, -38.0 * k, 96.0 * k, 80.0 * k), UiTransform::from_rotation(Rot2::radians(-0.24)))).with_children(|p| {
            for (r, c) in [
                ([18.0, 0.0, 60.0, 58.0], hex(0x2b2a3a)),
                ([18.0, 40.0, 60.0, 13.0], hex(0xff2f92)),
                ([0.0, 53.0, 96.0, 13.0], hex(0x2b2a3a)),
            ] {
                let [x, y, w, h] = r.map(|v| v * k);
                p.spawn((Node { border_radius: BorderRadius::all(px(5.0 * k)), ..at(x, y, w, h) }, BackgroundColor(c)));
            }
        });
    });
}

fn title(p: &mut Ui, d: &mut Data) {
    logo(p, 260.0, 92.0, 1.0);
    // Franja inferior de dos colores, como una cinta.
    for (y, h, c) in [(520.0, 30.0, hex(0xffe0c2)), (550.0, 30.0, hex(0xb5e4ff))] {
        p.spawn((
            at(-800.0, y, 2880.0, h),
            BackgroundGradient::from(LinearGradient::to_right(vec![
                ColorStop::percent(alpha(c, 0.0), 28.0),
                ColorStop::percent(alpha(c, 0.95), 38.0),
                ColorStop::percent(alpha(c, 0.95), 62.0),
                ColorStop::percent(alpha(c, 0.0), 72.0),
            ])),
        ));
    }
    p.spawn((
        Node { flex_direction: FlexDirection::Column, ..centered(at(190.0, 512.0, 900.0, 76.0)) },
        Focusable::new(UiAction::Goto(Screen::MainMenu)),
        Interaction::None,
        Spring::default(),
        Outline::new(px(0.0), px(0.0), Color::NONE),
    ))
    .with_children(|p| {
        let text = "Pulsa Espacio / Clic o conecta tu móvil para empezar";
        stroked(p, text, Stroke { size: 30.0, fill: INK, outline: Color::WHITE, width: 3.0, shadow: None });
    });
    btn(phones_label(d), SKY, UiAction::Open(Overlay::Qr), at(500.0, 616.0, 280.0, 52.0)).size(20.0).round().spawn(p);
    p.spawn(centered(at(0.0, 684.0, 1280.0, 26.0)))
        .with_children(|p| label(p, format!("v{} · Software libre, licencia MIT", env!("CARGO_PKG_VERSION")), 15.0, hex(0xb892a0)));
}

fn mode_card(p: &mut Ui, r: [f32; 4], m: Mode, color: Color, footer: Option<&str>, d: &mut Data) {
    let i = m.info();
    let image = d.photos.mode(m);
    card(p, r, i.title, color, image, footer, !i.playable, UiAction::Open(Overlay::Detail(Game::Mode(m))));
}

fn bottom_row(p: &mut Ui) {
    btn("Sugerencias", VIOLET, UiAction::Goto(Screen::Tips), at(123.0, 570.0, 264.0, 98.0)).size(33.0).round().spawn(p);
    btn("Récords", SKY, UiAction::Goto(Screen::Records), at(508.0, 570.0, 264.0, 98.0)).size(33.0).round().spawn(p);
    btn("Minijuegos", GOLD, UiAction::Goto(Screen::MinigameSelect), at(893.0, 570.0, 264.0, 98.0)).size(33.0).radius(20.0).spawn(p);
}

fn main_menu(p: &mut Ui, d: &mut Data) {
    btn("Música / Ajustes", VIOLET, UiAction::Open(Overlay::Music), at(480.0, 10.0, 198.0, 40.0)).size(18.0).round().spawn(p);
    btn("Estudio de Avatares", PINK, UiAction::Goto(Screen::Studio), at(690.0, 10.0, 220.0, 40.0)).size(18.0).round().spawn(p);
    btn(phones_label(d), SKY, UiAction::Open(Overlay::Qr), at(922.0, 10.0, 284.0, 40.0)).size(18.0).round().spawn(p);

    let header = |p: &mut Ui, title: &str, color: Color, players: &str, n: usize, w: f32| {
        p.spawn(Node { align_items: AlignItems::Center, justify_content: JustifyContent::SpaceBetween, padding: UiRect::horizontal(px(34.0)), ..at(0.0, 0.0, w - 8.0, 56.0) })
            .with_children(|p| {
                stroked(p, title, Stroke::title(33.0, darken(color, 0.14)));
                p.spawn(Node { align_items: AlignItems::Center, column_gap: px(14.0), ..default() }).with_children(|p| {
                    stroked(p, players, Stroke::light(25.0, darken(color, 0.32)));
                    people(p, n, 25.0, Color::WHITE);
                });
            });
    };
    block(p, [75.0, 61.0, 1131.0, 236.0], CORAL, 56.0, 0.0, |p| {
        header(p, "Juegos de fiesta", CORAL, "De 1 a 8 jugadores", 8, 1131.0);
        for (i, m) in Mode::PARTY.into_iter().enumerate() {
            mode_card(p, [9.0 + i as f32 * 225.0, 64.0, 205.0, 156.0], m, CORAL, None, d);
        }
    });
    block(p, [75.0, 315.0, 689.0, 236.0], AMBER, 56.0, 0.05, |p| {
        header(p, "Juegos en pareja", AMBER, "1 o 2 jugadores", 2, 689.0);
        for (i, m) in Mode::PAIR.into_iter().enumerate() {
            mode_card(p, [9.0 + i as f32 * 229.0, 64.0, 205.0, 156.0], m, AMBER, None, d);
        }
    });
    let image = d.photos.home_party();
    p.spawn((
        Node { border: UiRect::all(px(4.0)), border_radius: BorderRadius::all(px(18.0)), ..at(789.0, 315.0, 417.0, 236.0) },
        vertical(alpha(hex(0xbfecc6), 0.95), alpha(hex(0xaee6ba), 0.95)),
        BorderColor::all(hex(0xd9f5dd)),
        soft_shadow(0.32),
        Spring::pop(0.1),
        Outline::new(px(4.0), px(1.0), Color::NONE),
        Focusable::new(UiAction::Goto(Screen::HomeParty)),
        Interaction::None,
    ))
    .with_children(|p| {
        p.spawn((
            Node { flex_direction: FlexDirection::Column, border: UiRect::bottom(px(3.0)), border_radius: BorderRadius::px(13.0, 13.0, 0.0, 0.0), ..centered(at(0.0, 0.0, 409.0, 88.0)) },
            vertical(MINT, lighten(MINT, 0.12)),
            BorderColor::all(Color::WHITE),
        ))
        .with_children(|p| {
            stroked(p, "Fiesta en casa", Stroke::title(33.0, darken(MINT, 0.32)));
            stroked(p, "De 2 a 8 jugadores", Stroke::light(24.0, darken(MINT, 0.42)));
        });
        p.spawn((at(0.0, 95.0, 409.0, 129.0), ImageNode::new(image)));
    });
    bottom_row(p);
}

fn home_party(p: &mut Ui, d: &mut Data) {
    block(p, [290.0, 56.0, 700.0, 494.0], MINT, 46.0, 0.0, |p| {
        p.spawn(Node { align_items: AlignItems::Center, justify_content: JustifyContent::SpaceBetween, padding: UiRect::horizontal(px(46.0)), ..at(0.0, 0.0, 692.0, 46.0) })
            .with_children(|p| {
                stroked(p, "Fiesta en casa", Stroke::title(31.0, darken(MINT, 0.3)));
                stroked(p, "De 2 a 8 jugadores", Stroke::light(24.0, darken(MINT, 0.42)));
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
    banner(p, "Minijuegos", hex(0xf09a00));
    let filter = d.prefs.filter;
    for (i, c) in Filter::ALL.into_iter().enumerate() {
        let on = filter == c;
        btn(c.label(), if on { PINK } else { GOLD }, UiAction::PickFilter(c), at(40.0, 104.0 + i as f32 * 84.0, 208.0, 72.0))
            .size(if c == Filter::Everyone { 17.0 } else { 23.0 })
            .round()
            .selected(on)
            .spawn(p);
    }
    let games: Vec<_> = filter.games().collect();
    let soon: Vec<_> = filter.soon().collect();
    block(p, [268.0, 92.0, 972.0, 604.0], GOLD, 44.0, 0.0, |p| {
        p.spawn(centered(at(0.0, 0.0, 964.0, 44.0)))
            .with_children(|p| stroked(p, &filter.label(), Stroke::light(27.0, hex(0x9a5a00))));
        // Las pestañas grandes van por páginas, a cinco por fila; las pequeñas, a lo grande.
        let pages = games.len().div_ceil(PER_PAGE);
        let cols = if pages > 1 { 5 } else { 3 };
        let (w, h) = if cols == 5 { (180.0, 152.0) } else { (302.0, 162.0) };
        let page = d.prefs.page.min(pages - 1);
        for (i, id) in games.iter().skip(page * PER_PAGE).take(PER_PAGE).enumerate() {
            let image = d.photos.minigame(*id);
            let r = [12.0 + (i % cols) as f32 * (w + 10.0), 54.0 + (i / cols) as f32 * (h + 8.0), w, h];
            card(p, r, id.info().title, AMBER, image, None, false, UiAction::Open(Overlay::Detail(Game::Minigame(*id))));
        }
        if pages > 1 {
            pager(p, 372.0, 541.0, page, pages, hex(0x9a5a00));
            return;
        }
        let y = 54.0 + games.len().div_ceil(cols) as f32 * (h + 8.0) + 2.0;
        let small = (586.0 - y) / soon.len().div_ceil(4) as f32;
        for (i, title) in soon.iter().enumerate() {
            p.spawn((
                Node { border: UiRect::all(px(2.0)), border_radius: BorderRadius::all(px(12.0)), flex_direction: FlexDirection::Column, ..centered(at(12.0 + (i % 4) as f32 * 236.0, y + (i / 4) as f32 * small.min(50.0), 228.0, small.min(50.0) - 6.0)) },
                BackgroundColor(alpha(Color::WHITE, 0.62)),
                BorderColor::all(alpha(Color::WHITE, 0.9)),
            ))
            .with_children(|p| {
                label(p, *title, 16.0, hex(0x9c8560));
                if small > 40.0 {
                    label(p, "Próximamente", 12.0, hex(0xb39c74));
                }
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
    banner(p, "Sugerencias", VIOLET);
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
    banner(p, "Récords", SKY);
    let r = &d.records;
    block(p, [170.0, 104.0, 390.0, 540.0], CORAL, 54.0, 0.0, |p| {
        p.spawn(centered(at(0.0, 0.0, 382.0, 54.0))).with_children(|p| stroked(p, "Partidas ganadas", Stroke::light(28.0, darken(CORAL, 0.45))));
        for (k, (title, wins, played)) in [
            ("Isla Aventura", &r.island_wins, r.island_games),
            ("Minijuegos", &r.minigame_wins, r.minigames_played),
        ]
        .into_iter()
        .enumerate()
        {
            let y = 66.0 + k as f32 * 232.0;
            p.spawn(Node { justify_content: JustifyContent::SpaceBetween, ..at(20.0, y, 340.0, 34.0) }).with_children(|p| {
                label(p, title, 25.0, hex(0xb23a4a));
                label(p, format!("{played} {}", if played == 1 { "jugada" } else { "jugadas" }), 20.0, hex(0xa2485a));
            });
            let rows = top(wins, 4);
            if rows.is_empty() {
                p.spawn(at(24.0, y + 44.0, 384.0, 40.0)).with_children(|p| label(p, "¡Aún no hay campeones!", 21.0, hex(0xb23a4a)));
            }
            for (i, (name, n)) in rows.into_iter().enumerate() {
                p.spawn((
                    Node { align_items: AlignItems::Center, justify_content: JustifyContent::SpaceBetween, padding: UiRect::horizontal(px(16.0)), border_radius: BorderRadius::all(px(12.0)), ..at(16.0, y + 40.0 + i as f32 * 45.0, 350.0, 40.0) },
                    BackgroundColor(alpha(Color::WHITE, 0.82)),
                ))
                .with_children(|p| {
                    label(p, format!("{}º  {name}", i + 1), 22.0, INK);
                    label(p, format!("{n}"), 24.0, PINK);
                });
            }
        }
    });
    block(p, [580.0, 104.0, 660.0, 566.0], SKY, 54.0, 0.05, |p| {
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
        pager(p, 416.0, 4.0, page, total, darken(SKY, 0.5));
        for (i, (title, (value, who))) in marks.into_iter().skip(page * MARKS).take(MARKS).enumerate() {
            let (cx, cy) = ((i % 2) as f32, (i / 2) as f32);
            p.spawn((
                Node { border_radius: BorderRadius::all(px(11.0)), ..at(12.0 + cx * 322.0, 62.0 + cy * 49.0, 314.0, 44.0) },
                BackgroundColor(alpha(Color::WHITE, 0.85)),
            ))
            .with_children(|p| {
                p.spawn(Node { flex_direction: FlexDirection::Column, justify_content: JustifyContent::Center, ..at(12.0, 0.0, 180.0, 44.0) }).with_children(|p| {
                    label(p, title, 17.0, hex(0x1877c9));
                    if !who.is_empty() {
                        label(p, who, 14.0, INK);
                    }
                });
                p.spawn(Node { align_items: AlignItems::Center, justify_content: JustifyContent::End, ..at(180.0, 0.0, 122.0, 44.0) }).with_children(|p| label(p, value, 22.0, PINK));
            });
        }
    });
    back_button(p, 34.0, 548.0, UiAction::Back);
}

fn arrow_button(p: &mut Ui, x: f32, y: f32, left: bool, action: UiAction) {
    let s = 46.0;
    p.spawn((
        Node { border: UiRect::all(px(3.0)), border_radius: BorderRadius::MAX, ..at(x, y, s, s) },
        vertical(PINK, lighten(PINK, 0.35)),
        BorderColor::all(Color::WHITE),
        soft_shadow(0.24),
        Spring::default(),
        Outline::new(px(4.0), px(1.0), Color::NONE),
        Focusable::new(action),
        Interaction::None,
    ))
    .with_children(|p| {
        let side = if left { -1.0 } else { 1.0 };
        for up in [-1.0f32, 1.0] {
            p.spawn((
                Node { border_radius: BorderRadius::MAX, ..at(12.0 + side * 0.5, 17.0 + up * 4.8, 17.0, 6.0) },
                BackgroundColor(Color::WHITE),
                UiTransform::from_rotation(Rot2::radians(side * -up * 0.78)),
            ));
        }
    });
}

fn studio(p: &mut Ui, d: &mut Data) {
    banner(p, "Estudio de Avatares", PINK);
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
    // Derecha: rasgos.
    window(p, 860.0, 88.0, 384.0, 568.0, |p| {
        for (i, f) in Field::ALL.into_iter().enumerate() {
            let y = 9.0 + i as f32 * 55.0;
            arrow_button(p, 12.0, y, true, UiAction::StudioStep(f, -1));
            arrow_button(p, 318.0, y, false, UiAction::StudioStep(f, 1));
            let v = draft.field(f) as usize;
            p.spawn(Node { flex_direction: FlexDirection::Column, ..centered(at(62.0, y - 2.0, 252.0, 50.0)) }).with_children(|p| {
                label(p, f.label(), 15.0, GREY);
                if let Some(c) = f.palette() {
                    p.spawn(Node { column_gap: px(3.0), align_items: AlignItems::Center, height: px(27.0), ..default() }).with_children(|p| {
                        for (k, col) in c.iter().enumerate() {
                            let s = if k == v { 25.0 } else { 14.0 };
                            p.spawn((
                                Node { width: px(s), height: px(s), border: UiRect::all(px(if k == v { 3.0 } else { 1.0 })), border_radius: BorderRadius::MAX, ..default() },
                                BackgroundColor(hex(*col)),
                                BorderColor::all(if k == v { PINK } else { hex(0xddd2d8) }),
                            ));
                        }
                    });
                } else if let Some(n) = f.names() {
                    label(p, n[v], 23.0, INK);
                }
            });
        }
    });
    // Centro: nombre bajo el avatar.
    let shown = if d.studio.naming { format!("{}|", draft.name) } else { draft.name.clone() };
    btn(shown, if d.studio.naming { PINK } else { SKY }, UiAction::StudioName, at(470.0, 560.0, 300.0, 58.0)).size(29.0).round().selected(d.studio.naming).spawn(p);
    let hint = if d.studio.naming { "Escribe el nombre y pulsa Intro" } else if d.studio.message.is_empty() { "Pulsa el nombre para cambiarlo" } else { d.studio.message };
    p.spawn(centered(at(420.0, 620.0, 400.0, 26.0))).with_children(|p| label(p, hint, 17.0, hex(0x9a7485)));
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
        Node { border: UiRect::all(px(3.0)), border_radius: BorderRadius::MAX, column_gap: px(9.0), ..centered(at(x, y, w, 50.0)) },
        BackgroundColor(alpha(Color::WHITE, 0.92)),
        BorderColor::all(hex(0xe6a5d6)),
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
        btn("", if on { PINK } else { hex(0xf08cc0) }, UiAction::SetPlayers(n), node).selected(on).enabled(n >= least).spawn(p);
        p.spawn(Node { flex_direction: FlexDirection::Column, ..centered(at(x, y, 142.0, 152.0)) }).with_children(|p| {
            let ink = if n >= least { PLUM } else { hex(0x7c7f8c) };
            stroked(p, &n.to_string(), Stroke::light(70.0, ink));
            stroked(p, if n == 1 { "jugador" } else { "jugadores" }, Stroke::light(22.0, ink));
        });
    }
    summary(p, d, 70.0, 484.0, 610.0);
    let hint = match d.seats.humans() {
        n if n > d.lobby.game.min_players() => format!("Ya sois {n}: el total no puede bajar de {n}. Lo que falte lo pone la CPU."),
        _ => "Elige el total: los sitios que falten los juega la CPU. Sin móvil, pulsa L para ser J2.".into(),
    };
    p.spawn(centered(at(70.0, 537.0, 610.0, 28.0))).with_children(|p| label(p, hint, 17.0, hex(0x9a5f7b)));

    p.spawn((
        Node { border: UiRect::all(px(3.0)), border_radius: BorderRadius::all(px(14.0)), ..at(730.0, 164.0, 480.0, 400.0) },
        BackgroundColor(alpha(hex(0xb4eefa), 0.94)),
        BorderColor::all(hex(0xa0ecfa)),
        soft_shadow(0.3),
    ))
    .with_children(|p| {
        for i in 0..MAX_PLAYERS {
            let seat = &d.seats.0[i];
            let on = seat.online();
            let (x, y) = (24.0 + (i % 4) as f32 * 108.0, 14.0 + (i / 4) as f32 * 148.0);
            p.spawn(Node { flex_direction: FlexDirection::Column, row_gap: px(6.0), ..centered(at(x, y, 100.0, 144.0)) }).with_children(|p| {
                phone(p, 54.0, i, on);
                let (text, c) = if on {
                    (seat.spec.name.clone(), hex(0x1877c9))
                } else if d.seats.human(i) {
                    (format!("Tecla {}", KEYS[i].1), hex(0x1877c9))
                } else {
                    ("Libre".into(), hex(0x7f9aa6))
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
            Node { position_type: PositionType::Absolute, width: px(w), height: px(66.0), border_radius: BorderRadius::all(px(9.0)), ..default() },
            BackgroundColor(Color::WHITE),
            soft_shadow(0.35),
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
                Node { border_radius: BorderRadius::px(9.0, 9.0, 0.0, 0.0), ..centered(at(0.0, 0.0, w, 40.0)) },
                vertical(darken(color, 0.06), lighten(color, 0.12)),
            ))
            .with_children(|p| {
                let size = (w * 1.5 / name.chars().count().max(6) as f32).min(26.0);
                stroked(p, &name, Stroke::light(size, darken(color, 0.5)));
            });
            p.spawn(Node { column_gap: px(7.0), ..centered(at(0.0, 40.0, w, 26.0)) }).with_children(|p| {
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
    let rows = 1 + island as usize;
    let h = 26.0 + rows as f32 * 134.0;
    let top = 142.0 + (430.0 - h) / 2.0;
    p.spawn((
        Node { border: UiRect::all(px(3.0)), border_radius: BorderRadius::all(px(26.0)), ..at(200.0, top, 880.0, h) },
        BackgroundColor(alpha(Color::WHITE, 0.86)),
        BorderColor::all(Color::WHITE),
        soft_shadow(0.36),
        Spring::pop(0.0),
    ))
    .with_children(|p| {
        let mut y = 12.0;
        let mut row = |p: &mut Ui, title: &str, options: Vec<(String, bool, UiAction)>| {
            p.spawn(centered(at(0.0, y, 874.0, 40.0))).with_children(|p| label(p, title, 27.0, hex(0x35508c)));
            let n = options.len() as f32;
            let w = (780.0 - (n - 1.0) * 24.0) / n;
            for (i, (text, on, action)) in options.into_iter().enumerate() {
                let size = (w * 1.6 / text.chars().count() as f32).min(25.0);
                btn(text, if on { PINK } else { SKY }, action, at(47.0 + i as f32 * (w + 24.0), y + 46.0, w, 72.0)).size(size).selected(on).spawn(p);
            }
            y += 134.0;
        };
        row(p, "Nivel de habilidad de los rivales", Difficulty::ALL.map(|x| (x.label().into(), d.lobby.difficulty == x, UiAction::SetDifficulty(x))).into());
        if island {
            let best = Movement::recommended(d.lobby.players);
            let option = |m: Movement, t: &str| {
                let text = if m == best { format!("{t} (recomendado)") } else { t.into() };
                (text, d.lobby.movement() == m, UiAction::SetMovement(m))
            };
            row(p, "¿Cómo os movéis por la isla?", vec![option(Movement::Parallel, "Paralelo rápido"), option(Movement::Classic, "Clásico por turnos")]);
        }
    });
    back_button(p, 112.0, 566.0, UiAction::Back);
    btn("¡A jugar!", PINK, UiAction::Start, at(836.0, 588.0, 306.0, 90.0)).size(35.0).round().spawn(p);
}
