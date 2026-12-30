//! Interfaz fija del tablero: ronda, volcán, clasificación en vivo y avisos.

use bevy::prelude::*;

use super::rules::*;
use super::{Board, Pawn, Phase, art, chase, playoff::medal_chip};
use crate::booth::Photos;
use crate::geo::*;
use crate::state::*;
use crate::ui::{Keyed, Tally, canvas, swap};
use crate::ui::nav::Spring;
use crate::ui::widgets::*;

#[derive(Component)]
pub struct Hud;

/// «quedan 2 tiradas», con su singular.
pub fn volcano_text(left: u8) -> String {
    match left {
        0 => "Volcán: ¡última tirada!".into(),
        1 => "Volcán activo: queda 1 tirada".into(),
        n => format!("Volcán activo: quedan {n} tiradas"),
    }
}

/// Jugadores de más a menos avanzados según las casillas que se ven ahora mismo.
fn live(spots: &[Runner], order: &[usize], winner: Option<usize>) -> Vec<usize> {
    let mut v = order.to_vec();
    v.sort_by_key(|i| (winner != Some(*i), std::cmp::Reverse(spots[*i].progress())));
    v
}

#[allow(clippy::too_many_arguments)]
pub fn hud(
    mut commands: Commands,
    b: Res<Board>,
    session: Res<Session>,
    seats: Res<Seats>,
    art: Res<art::TileArt>,
    mut photos: Photos,
    pawns: Query<&Pawn>,
    boulder: Query<&chase::Boulder>,
    old: Query<Entity, With<Hud>>,
    mut last: Local<String>,
) {
    // Personas que aún tienen que tirar.
    let (group, _) = b.rolling();
    let waiting = group.iter().any(|i| !b.thrown(*i) && !session.automatic(&seats, *i));
    let mut spots = b.world.runners.clone();
    pawns.iter().for_each(|p| spots[p.i].place = p.now);
    // Ni en la presentación ni en plena estampida: ahí manda la escena.
    let intro = b.phase == Phase::Intro || boulder.iter().any(chase::Boulder::running);
    let names: Vec<&str> = (0..session.len()).map(|i| session.name(i)).collect();
    let key = format!("{waiting}{spots:?}{:?}{:?}{:?}{:?}{:?}", (&b.medals, &b.lost), b.focus, (b.world.lit, b.world.volcano_rolls_remaining, b.world.winner), (b.round, intro), names);
    if *last == key && !old.is_empty() {
        return;
    }
    *last = key;
    let n = session.len();
    let rank = live(&spots, &b.order, b.world.winner);
    let e = canvas(&mut commands, 8, |p| {
        // Durante la presentación, vacío: así se sabe que ya está dibujado.
        if intro {
            return;
        }
        let round = b.round.max(1).to_string();
        p.spawn((
            Keyed("ronda", 0),
            Tally(round),
            Node { border: UiRect::all(px(RIM)), border_radius: BorderRadius::all(px(16.0)), ..centered(at(20.0, 16.0, 150.0, 48.0)) },
            dark_glass(0.74),
        ))
        .with_children(|p| label(p, format!("Ronda {}", b.round.max(1)), 25.0, Color::WHITE));
        if b.world.lit {
            p.spawn((
                Keyed("volcán", 0),
                Tally(b.world.volcano_rolls_remaining.to_string()),
                Node { border_radius: BorderRadius::MAX, align_items: AlignItems::Center, column_gap: px(10.0), padding: UiRect::left(px(7.0)), ..at(20.0, 176.0, 392.0, 54.0) },
                BackgroundColor(hex(0xd9431f)),
                soft_shadow(0.35),
            ))
            .with_children(|p| {
                p.spawn((Node { width: px(42.0), height: px(42.0), border_radius: BorderRadius::all(px(12.0)), overflow: Overflow::clip(), ..default() }, ImageNode::new(art.image(Tile::Volcano))));
                label(p, volcano_text(b.world.volcano_rolls_remaining), 22.0, Color::WHITE);
            });
        }
        if waiting {
            p.spawn((
                Keyed("aviso", 0),
                Node { border_radius: BorderRadius::MAX, ..centered(at(400.0, 646.0, 480.0, 50.0)) },
                dark_glass(0.8),
                Spring::pop(0.0),
            ))
            .with_children(|p| label(p, "¡Pulsa tu botón para tirar el dado!", 25.0, Color::WHITE));
        }
        ranking(p, &b, &rank, &spots, &session, &art, &mut photos, n);
    });
    commands.entity(e).insert((Hud, DespawnOnExit(Screen::Board)));
    // Se retoca lo que ya hay: el panel no parpadea con cada paso de una ficha.
    swap(&mut commands, old.iter(), e, true);
}

/// Panel lateral con todos ordenados por posición.
#[allow(clippy::too_many_arguments)]
fn ranking(p: &mut Ui, b: &Board, rank: &[usize], spots: &[Runner], session: &Session, art: &art::TileArt, photos: &mut Photos, n: usize) {
    const ROW: f32 = 48.0;
    p.spawn((
        Keyed("clasificación", 0),
        Node { border_radius: BorderRadius::all(px(20.0)), ..at(1002.0, 74.0, 264.0, ROW * n as f32 + 12.0) },
        dark_glass(0.6),
    ))
    .with_children(|p| {
        for (k, &i) in rank.iter().enumerate() {
            let active = b.focus.contains(&i) && b.focus.len() < n;
            let c = PLAYER_COLORS[i];
            let face = photos.portrait(&session.players[i].spec);
            p.spawn((
                // La fila es de su jugador: si adelanta a otro, se desliza hasta su nuevo puesto.
                Keyed("fila", i),
                Node { border: UiRect::left(px(6.0)), border_radius: BorderRadius::all(px(14.0)), align_items: AlignItems::Center, column_gap: px(6.0), padding: UiRect::horizontal(px(6.0)), ..at(6.0, 6.0 + ROW * k as f32 + 2.0, 252.0, ROW - 4.0) },
                BackgroundColor(if active { alpha(Color::WHITE, 0.97) } else { alpha(Color::WHITE, 0.1) }),
                BorderColor::all(c),
            ))
            .with_children(|p| {
                p.spawn(Node { width: px(20.0), justify_content: JustifyContent::Center, ..default() }).with_children(|p| label(p, (k + 1).to_string(), 21.0, if k == 0 { GOLD } else { GREY }));
                portrait(p, 34.0, c, face);
                let name = session.name(i);
                p.spawn(Node { flex_grow: 1.0, flex_basis: px(0.0), overflow: Overflow::clip(), ..default() }).with_children(|p| {
                    let size = (150.0 / name.chars().count().max(7) as f32).clamp(12.0, 20.0);
                    p.spawn((Text::new(name), bold(size), TextColor(if active { darken(c, 0.2) } else { Color::WHITE }), TextLayout::new_with_no_wrap()));
                });
                // Dado de premio, con su color y la cara más alta que puede salir; tachado, si se
                // pierde ante un obstáculo.
                if b.lost[i] != Medal::None {
                    medal_chip(p, b.lost[i], 27.0, true);
                } else if b.medals[i] != Medal::None {
                    medal_chip(p, b.medals[i], 27.0, false);
                }
                let (under, text) = match spots[i].place {
                    Place::Isle(s) => (false, format!("{s}/{GOAL}")),
                    Place::Under(s) => (true, format!("{s}/{UNDER_LEN}")),
                };
                if under {
                    p.spawn((Node { width: px(28.0), height: px(28.0), border_radius: BorderRadius::all(px(8.0)), overflow: Overflow::clip(), ..default() }, ImageNode::new(art.image(Tile::Skull))));
                }
                label(p, text, 20.0, if active { INK } else if under { hex(0xc9a6ff) } else { hex(0xd8def5) });
            });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranking_follows_what_is_on_screen() {
        let spots = [Place::Isle(5), Place::Under(10), Place::Isle(30), Place::Isle(5)].map(|place| Runner { place, fell: 44, ..default() });
        // El Inframundo cuenta como lo que falta hasta su salida; los empates, por turno.
        assert_eq!(live(&spots, &[3, 2, 1, 0], None), [1, 2, 3, 0]);
        assert_eq!(live(&spots, &[3, 2, 1, 0], Some(0))[0], 0);
        assert_eq!((volcano_text(3), volcano_text(1)), ("Volcán activo: quedan 3 tiradas".into(), "Volcán activo: queda 1 tirada".into()));
    }
}
