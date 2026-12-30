//! Lo que los móviles necesitan para dibujar la isla en pequeño: el trazado, una vez, y
//! la situación de la partida cada vez que cambia.

use bevy::prelude::*;

use super::art;
use super::rules::*;
use super::terrain::{self, point};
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

/// Líneas de nivel del relieve a tanta altura, como polígonos cerrados y suavizados, de mayor
/// a menor. Las rocas sueltas no cuentan.
fn contour(level: f32) -> Vec<Vec<[f32; 2]>> {
    const N: i32 = 80;
    const STEP: f32 = 1.4;
    let at = |x: i32, y: i32| Vec2::new((x - 32) as f32, (y - 38) as f32) * STEP;
    // Fuera de la rejilla todo es mar: así cada línea se cierra.
    let mut tall = vec![-9.0; (N * N) as usize];
    for (i, h) in tall.iter_mut().enumerate() {
        let (x, y) = (i as i32 % N, i as i32 / N);
        if x.min(y) > 0 && x.max(y) < N - 1 {
            *h = terrain::height(at(x, y)) - level;
        }
    }
    let h = |c: IVec2| tall[(c.y * N + c.x) as usize];
    // Cada cruce queda en una arista de la rejilla; cada celda une los suyos, con lo alto a un lado.
    let mut next = std::collections::BTreeMap::new();
    let corner = [IVec2::ZERO, IVec2::X, IVec2::ONE, IVec2::Y];
    for (x, y) in (0..N - 1).flat_map(|y| (0..N - 1).map(move |x| (x, y))) {
        let c = corner.map(|k| h(IVec2::new(x, y) + k) > 0.0);
        let edge = |k: usize| {
            let (a, b) = (IVec2::new(x, y) + corner[k], IVec2::new(x, y) + corner[(k + 1) % 4]);
            if (a.y, a.x) < (b.y, b.x) { (a.x, a.y, b.x, b.y) } else { (b.x, b.y, a.x, a.y) }
        };
        for k in (0..4).filter(|k| c[*k] && !c[(k + 1) % 4]) {
            if let Some(out) = (1..4).map(|d| (k + d) % 4).find(|e| !c[*e] && c[(e + 1) % 4]) {
                next.insert(edge(k), edge(out));
            }
        }
    }
    let mut loops = Vec::new();
    while let Some((&first, _)) = next.first_key_value() {
        let (mut line, mut e) = (Vec::new(), first);
        while let Some(to) = next.remove(&e) {
            let (a, b) = (IVec2::new(e.0, e.1), IVec2::new(e.2, e.3));
            line.push(at(a.x, a.y).lerp(at(b.x, b.y), h(a) / (h(a) - h(b))));
            e = to;
        }
        if line.len() > 9 {
            let n = line.len();
            loops.push((0..n).map(|i| flat((line[(i + n - 1) % n] + line[i] * 2.0 + line[(i + 1) % n]) / 4.0)).collect::<Vec<_>>());
        }
    }
    loops.sort_by_key(|l| std::cmp::Reverse(l.len()));
    loops
}

/// Una décima de casilla sobra para el móvil.
fn flat(p: Vec2) -> [f32; 2] {
    [p.x, p.y].map(|v| (v * 10.0).round() / 10.0)
}

fn map() -> BoardMap {
    let spot = |p| flat(point(p).xz());
    let kinds = isle_places().chain(under_places()).flat_map(|p| [tile(p), erupted(tile(p))]).map(|t| {
        let (key, icon) = kind(t);
        (key, KindInfo { icon, color: css(art::color(t)), text: describe(t) })
    });
    BoardMap {
        isle: isle_places().map(spot).collect(),
        coast: contour(0.05),
        peaks: contour(7.5),
        volcano: flat(terrain::CRATER.xz()),
        under: under_places().map(spot).collect(),
        exit: UNDER_EXIT,
        kinds: kinds.collect(),
    }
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
        dragon: b.world.dragon_next(),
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
    fn coast_wraps_every_tile() {
        let m = map();
        let inside = |l: &[[f32; 2]], p: [f32; 2]| {
            let cross = |i: usize| {
                let (a, b) = (l[i], l[(i + 1) % l.len()]);
                (a[1] > p[1]) != (b[1] > p[1]) && p[0] < a[0] + (p[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0])
            };
            (0..l.len()).filter(|i| cross(*i)).count() % 2 == 1
        };
        for (n, p) in m.isle.iter().enumerate() {
            // Las del puente de la cala sí van sobre el agua.
            let bridge = terrain::BRIDGES.iter().any(|(a, b)| (*a..*b).contains(&(n as f32)));
            assert!(bridge || inside(&m.coast[0], *p), "{n} en el mar");
        }
        assert!(m.peaks.iter().any(|l| inside(l, m.isle[GOAL])));
        let size: usize = m.coast.iter().chain(&m.peaks).map(Vec::len).sum();
        assert!((80..900).contains(&size), "{size} puntos para el móvil");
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
        assert_eq!(calm.dragon, DRAGON_NEED);
        (b.world.lit, b.world.volcano_rolls_remaining, b.world.dragon_visits) = (true, 2, 2);
        let hot = state(&b, &session, &spots);
        assert_eq!(hot.dragon, 3, "el móvil dice el número de ahora mismo");
        assert_eq!((hot.volcano, hot.tiles[5], hot.tiles[31], hot.tiles[8]), (Some(2), "minus", "volcano", "minus"));
    }
}
