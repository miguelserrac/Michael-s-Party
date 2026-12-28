//! Lo que los móviles necesitan para dibujar la isla en pequeño: el trazado, una vez, y
//! la situación de la partida cada vez que cambia.

use bevy::prelude::*;

use super::art;
use super::rules::*;
use super::terrain::point;
use super::{Board, Pawn};
use crate::avatar::build::css;
use crate::network::{BoardFeed, BoardMap, BoardPlayer, BoardState, KindInfo};
use crate::state::{PLAYER_COLORS, Session};

/// Clave estable de cada tipo de casilla y su símbolo.
fn kind(t: Tile) -> (&'static str, &'static str) {
    match t {
        Tile::Start => ("start", "🏁"),
        Tile::Normal => ("normal", ""),
        Tile::Plus(4) => ("plus4", "+4"),
        Tile::Plus(5) => ("plus5", "+5"),
        Tile::Plus(_) => ("plus6", "+6"),
        Tile::Minus => ("minus", "-4"),
        Tile::Tornado => ("tornado", "🌪️"),
        Tile::Ufo => ("ufo", "🛸"),
        Tile::Volcano => ("volcano", "🌋"),
        Tile::Skull => ("skull", "💀"),
        Tile::Rocket => ("rocket", "🔷"),
        Tile::Totem => ("totem", "🔻"),
        Tile::Dino => ("dino", "🦖"),
        Tile::Versus => ("versus", "👊"),
        Tile::Duel => ("duel", "⚔️"),
        Tile::Wall => ("wall", "🧱"),
        Tile::River => ("river", "🛶"),
        Tile::Cliff => ("cliff", "🌉"),
        Tile::Dragon => ("dragon", "🐲"),
        Tile::Escape => ("escape", "🪜"),
        Tile::Goal => ("goal", "👑"),
    }
}

fn isle_places() -> impl Iterator<Item = Place> {
    (0..=GOAL).map(Place::Isle)
}

fn under_places() -> impl Iterator<Item = Place> {
    (1..=UNDER_LEN).map(Place::Under)
}

fn map() -> BoardMap {
    let round = |v: f32| (v * 10.0).round() / 10.0;
    let flat = |p| {
        let v = point(p);
        [round(v.x), round(v.z)]
    };
    let kinds = isle_places().chain(under_places()).flat_map(|p| [tile(p), erupted(tile(p))]).map(|t| {
        let (key, icon) = kind(t);
        (key, KindInfo { icon, color: css(art::color(t)), text: describe(t) })
    });
    BoardMap { isle: isle_places().map(flat).collect(), under: under_places().map(flat).collect(), exit: UNDER_EXIT, kinds: kinds.collect() }
}

fn state(b: &Board, session: &Session, spots: &[Place]) -> BoardState {
    let key = |p| kind(b.world.tile(p)).0;
    BoardState {
        round: b.round,
        tiles: isle_places().map(key).collect(),
        under: under_places().map(key).collect(),
        players: spots
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let (under, at) = match p {
                    Place::Isle(n) => (false, *n),
                    Place::Under(n) => (true, *n),
                };
                BoardPlayer { name: session.name(i).into(), color: css(PLAYER_COLORS[i]), under, at }
            })
            .collect(),
        turn: b.playing().to_vec(),
        volcano: b.world.lit.then_some(b.world.volcano_rolls_remaining),
    }
}

/// Las fichas del minimapa van casilla a casilla, como en la tele.
pub fn feed(b: Res<Board>, session: Res<Session>, pawns: Query<&Pawn>, mut feed: ResMut<BoardFeed>) {
    if feed.map.is_none() {
        feed.map = Some(map());
    }
    let mut spots: Vec<Place> = (0..session.len()).map(|i| b.place(i)).collect();
    pawns.iter().for_each(|p| spots[p.i] = p.now);
    let now = state(&b, &session, &spots);
    if feed.state.as_ref() != Some(&now) {
        feed.state = Some(now);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::avatar::AvatarSpec;
    use crate::state::Player;

    #[test]
    fn map_covers_the_whole_route() {
        let m = map();
        assert_eq!((m.isle.len(), m.under.len(), m.exit), (GOAL + 1, UNDER_LEN, UNDER_EXIT));
        for p in isle_places().chain(under_places()) {
            for t in [tile(p), erupted(tile(p))] {
                assert!(m.kinds[kind(t).0].text.len() > 10);
            }
        }
    }

    #[test]
    fn state_reflects_players_turn_and_eruption() {
        let player = |name: &str| Player { spec: AvatarSpec { name: name.into(), ..default() }, cpu: false };
        let session = Session { players: vec![player("Ana"), player("Leo")] };
        let mut b = Board::new(2);
        let spots = [Place::Isle(8), Place::Under(6)];
        let calm = state(&b, &session, &spots);
        assert_eq!((calm.volcano, calm.tiles[5], calm.tiles[31], calm.under[5]), (None, "tornado", "volcano", "escape"));
        assert_eq!((calm.players[0].at, calm.players[1].at, calm.players[1].under), (8, 6, true));
        (b.world.lit, b.world.volcano_rolls_remaining) = (true, 2);
        let hot = state(&b, &session, &spots);
        assert_eq!((hot.volcano, hot.tiles[5], hot.tiles[31], hot.tiles[8]), (Some(2), "minus", "volcano", "minus"));
    }
}
