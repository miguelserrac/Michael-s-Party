//! El reparto: dónde se pone cada uno en la presentación de un minijuego, según su tipo, y al
//! volver de él; y qué se cuenta de lo que se ha ganado. Todo son funciones puras.

use bevy::prelude::*;

use super::themes::Theme;
use crate::avatar::Anim;
use crate::board::rules::{DUEL, Medal, VERSUS};
use crate::catalog::Filter;
use crate::geo::*;
use crate::minigames::shared::{TEAM, TEAM_NAME, role};
use crate::minigames::{Outcome, Rank, Run, ranking};
use crate::state::PLAYER_COLORS;

/// Lo que cabe a lo ancho, de lado a lado, sin que nadie quede cortado.
const ROOM: f32 = 9.7;

/// El sitio de un jugador.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    pub at: Vec3,
    pub size: f32,
    /// Hacia dónde mira: 0 es a cámara y positivo, a la derecha.
    pub yaw: f32,
    pub anim: Anim,
    /// Lleva su nombre debajo. El público de un duelo, no.
    pub named: bool,
}

impl Spot {
    fn new(x: f32, z: f32, size: f32, anim: Anim) -> Self {
        Self { at: Vec3::new(x, 0.0, z), size, yaw: 0.0, anim, named: true }
    }

    fn facing(mut self, yaw: f32) -> Self {
        self.yaw = yaw;
        self
    }
}

/// Un cartel de color detrás de un bando.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Side {
    None,
    /// Uno por mitad de la pantalla, de izquierda a derecha.
    Pair([Color; 2]),
}

/// Centros de una fila con esos tamaños. Se abre hasta llenar `room`, sin pasar de `gap` entre
/// uno y otro; si no cabe, encoge entera.
fn row(sizes: &[f32], gap: f32, room: f32) -> (Vec<f32>, f32) {
    let gap = (room / sizes.iter().sum::<f32>() - 0.86).clamp(0.12, gap);
    let wide = |s: f32| s * (0.86 + gap);
    let total: f32 = sizes.iter().map(|s| wide(*s)).sum();
    let k = (room / total).min(1.0);
    let mut x = -total * k / 2.0;
    let xs = sizes
        .iter()
        .map(|s| {
            x += wide(*s) * k;
            x - wide(*s) * k / 2.0
        })
        .collect();
    (xs, k)
}

/// Tamaño de cada uno según cuántos sean.
fn size_for(n: usize) -> f32 {
    [1.45, 1.45, 1.42, 1.38, 1.34, 1.24, 1.14, 1.04, 0.98][n.min(8)]
}

/// Tamaño de quien gana, con sitio para su premio entre la cabeza y el rótulo.
const PRIZED: f32 = 1.28;

/// Del centro del cuerpo a la mano, con los brazos abiertos y tamaño 1.
const ARMS: f32 = 0.6;

/// Cómo llegan, antes de saber qué le toca a cada cual: repartidos entre las dos hojas y sin que
/// nadie pise la junta.
pub fn parade(n: usize) -> Vec<Spot> {
    let left = n.div_ceil(2);
    let size = size_for(n).min(1.25);
    let step = (0.98 * size).min(1.16);
    (0..n)
        .map(|i| {
            let (s, k) = if i < left { (-1.0, left - 1 - i) } else { (1.0, i - left) };
            Spot::new(s * (0.62 * size + 0.12 + step * k as f32), 0.55, size, Anim::Wave)
        })
        .collect()
}

/// Presentación según el tipo de minijuego.
pub fn lineup(run: &Run, n: usize) -> Vec<Spot> {
    let mut v = vec![Spot::new(0.0, 0.6, 1.0, Anim::Cheer); n];
    // Coloca a `who` en una fila de ancho `room` centrada en `x`.
    let mut place = |who: &[usize], x: f32, room: f32, size: f32, make: &dyn Fn(usize) -> (Anim, f32)| {
        let (xs, k) = row(&vec![size; who.len()], if room == ROOM && who.len() == 2 { 0.16 } else { 0.42 }, room);
        for (j, i) in who.iter().enumerate() {
            let (anim, yaw) = make(j);
            // Uno sí y otro no, medio paso atrás: así no se tapan los hombros.
            v[*i] = Spot::new(x + xs[j], if j % 2 == 0 { 0.75 } else { 0.3 }, size * k, anim).facing(yaw);
        }
    };
    match run.id.family() {
        Filter::OneVsAll if n > 1 => {
            let solo = run.solo();
            let rest: Vec<usize> = (0..n).filter(|i| *i != solo).collect();
            place(&[solo], -3.05, 3.0, 1.72, &|_| (Anim::Strike(0), 0.35));
            // Muchos nombres piden más sitio a lo ancho.
            let (x, room) = if rest.len() > 5 { (2.05, 5.3) } else { (2.35, 4.9) };
            place(&rest, x, room, [1.3, 1.3, 1.3, 1.3, 1.2, 1.1, 1.0, 0.9][rest.len()], &|j| (if j % 2 == 0 { Anim::Fright } else { Anim::Shock }, -0.35));
        }
        Filter::Duels if n > 1 => {
            let pair = run.duelists();
            place(&[pair[0]], -1.95, 3.0, 1.58, &|_| (Anim::Aim, 0.85));
            place(&[pair[1]], 1.95, 3.0, 1.58, &|_| (Anim::Aim, -0.85));
            for (j, i) in (0..n).filter(|i| !pair.contains(i)).enumerate() {
                let (s, k) = ([-1.0, 1.0][j % 2], (j / 2) as f32);
                v[i] = Spot { named: false, ..Spot::new(s * (3.4 + 0.62 * k), 0.3 - 0.06 * k, 0.8, Anim::Party).facing(-s * 0.5) };
            }
        }
        Filter::Teams if n > 1 => {
            let teams = run.teams(n);
            for (side, s) in [(0, -1.0f32), (1, 1.0)] {
                let who = teams.members(side);
                place(&who, s * 2.75, 4.1, [1.5, 1.5, 1.4, 1.2, 1.05][who.len().min(4)], &|j| (if j % 2 == 0 { Anim::Cheer } else { Anim::Strike(1) }, -s * 0.3));
            }
        }
        Filter::Coop if n > 1 => place(&[0, 1], 0.0, ROOM, 1.5, &|j| (Anim::HoldHands, [0.2, -0.2][j])),
        _ => {
            let who: Vec<usize> = (0..n).collect();
            place(&who, 0.0, ROOM, size_for(n), &|j| ([Anim::Cheer, Anim::Wave, Anim::Party, Anim::Present][j % 4], 0.0));
        }
    }
    v
}

/// Los colores de cada mitad, cuando hay dos bandos.
pub fn sides(run: &Run, n: usize) -> Side {
    if n < 2 {
        return Side::None;
    }
    match run.id.family() {
        Filter::OneVsAll => Side::Pair([PLAYER_COLORS[run.solo()], hex(0x55608a)]),
        Filter::Duels => Side::Pair(run.duelists().map(|i| PLAYER_COLORS[i])),
        Filter::Teams => Side::Pair(TEAM),
        _ => Side::None,
    }
}

/// Qué clase de minijuego es, para el rótulo pequeño.
pub fn kind(run: &Run, n: usize) -> &'static str {
    match run.id.family() {
        _ if n < 2 => "A por tu récord",
        Filter::OneVsAll => "1 contra todos",
        Filter::Duels => "Duelo",
        Filter::Teams => "Por equipos",
        Filter::Coop => "En pareja",
        _ => "Todos contra todos",
    }
}

/// Rótulos de cada mitad: quién va solo, los equipos…
pub fn banners(run: &Run, n: usize, name: impl Fn(usize) -> String) -> Option<[String; 2]> {
    if n < 2 {
        return None;
    }
    match run.id.family() {
        Filter::OneVsAll => Some([format!("¡{} va por libre!", name(run.solo())), if n == 2 { "Su rival".into() } else { format!("Los otros {}", n - 1) }]),
        Filter::Teams => Some(TEAM_NAME.map(|t| format!("Equipo {t}"))),
        _ => None,
    }
}

/// Lo que lee cada uno en su móvil sobre su papel.
pub fn part(run: &Run, i: usize, n: usize) -> String {
    role(run, i, n).map_or(String::new(), |r| r.0)
}

/// De vuelta: quien ha ganado, en el centro y más grande; los demás, a los lados por puesto.
pub fn homecoming(outcomes: &[Outcome], coop: bool, faced: bool) -> Vec<Spot> {
    let n = outcomes.len();
    if coop {
        let won = outcomes.iter().any(|o| o.place == 1);
        let (xs, _) = row(&vec![PRIZED; n], 0.3, ROOM);
        return (0..n).map(|i| Spot::new(xs[i], 0.7, PRIZED, if won { Anim::Party } else { Anim::Sad })).collect();
    }
    let order = ranking(outcomes);
    let won = outcomes.iter().filter(|o| o.place == 1).count();
    // Del centro hacia fuera, una vez a cada lado.
    let mut line: Vec<usize> = vec![];
    for (j, i) in order.iter().enumerate() {
        if j % 2 == 0 { line.push(*i) } else { line.insert(0, *i) }
    }
    let base = size_for(n);
    let size = |i: usize| match outcomes[i].place {
        1 => if won == 1 { PRIZED } else { base.min(PRIZED) },
        2 | 3 => base.min(1.08),
        _ => base.min(0.96),
    };
    let sizes: Vec<f32> = line.iter().map(|i| size(*i)).collect();
    let (mut xs, k) = row(&sizes, 0.42, ROOM);
    // Si solo gana uno, se queda en el centro de la pantalla mientras quepa.
    if won == 1 && let Some(c) = line.iter().position(|i| outcomes[*i].place == 1) {
        // Hasta la punta de las manos, y contando con que la cámara se acerca.
        let (off, edge) = (xs[c], xs.iter().zip(&sizes).fold(0.0f32, |m, (x, s)| m.max(x.abs() + ARMS * s * k)));
        let slack = (ROOM / 2.0 + 0.1 - edge).max(0.0);
        xs.iter_mut().for_each(|x| *x -= off.clamp(-slack, slack));
    }
    let mut v = vec![Spot::new(0.0, 0.0, 1.0, Anim::Idle); n];
    for (j, i) in line.into_iter().enumerate() {
        let place = outcomes[i].place;
        let anim = match place {
            1 => Anim::Party,
            // En un todos contra todos también hay premio para el segundo y el tercero; en un duelo
            // o contra un grupo, el segundo ha perdido y los terceros miraban.
            2 if n > 2 && !faced => Anim::Cheer,
            3 if n > 2 => Anim::Cheer,
            _ => Anim::Sad,
        };
        v[i] = Spot::new(xs[j], if place == 1 { 0.85 } else { 0.25 }, sizes[j] * k, anim);
    }
    v
}

/// Lo que flota sobre la cabeza de quien se lleva algo.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Token {
    Gold,
    Silver,
    Bronze,
    /// Dado blanco: aún hay que tirarlo.
    Dice,
    Coin,
    Star,
    Heart,
}

/// Lo que se cuenta al volver.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Spoils {
    pub headline: String,
    pub line: String,
    /// Lo que se lleva cada uno: texto corto y objeto. Vacío, nada.
    pub tags: Vec<(String, Option<Token>)>,
}

/// Dados de premio que quedan por decidir: por cada grupo empatado con alguno en juego, quiénes
/// son y qué puestos ocupan entre todos (desde 0).
pub fn ties(outcomes: &[Outcome]) -> Vec<(Vec<usize>, std::ops::Range<usize>)> {
    let order = ranking(outcomes);
    order
        .chunk_by(|a, b| outcomes[*a].place == outcomes[*b].place)
        .scan(0, |from, g| {
            let at = *from;
            *from += g.len();
            Some((g.to_vec(), at..at + g.len()))
        })
        .filter(|(g, at)| g.len() > 1 && at.start < 3)
        .collect()
}

/// «Ana, Luis y Eva»; si son muchos, los que sean.
pub fn together(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [a] => a.clone(),
        v if v.len() > 4 => format!("Los {}", v.len()),
        [v @ .., z] => format!("{} y {z}", v.join(", ")),
    }
}

fn plural(n: i32, one: &str) -> String {
    format!("{n} {one}{}", if n == 1 { "" } else { "s" })
}

/// Qué se lleva cada uno en Isla Aventura tras el minijuego de la ronda.
fn round_prizes(outcomes: &[Outcome], names: &[String]) -> Spoils {
    let mut tags = vec![(String::new(), None); outcomes.len()];
    let (mut line, mut headline) = (String::new(), String::new());
    let tied = ties(outcomes);
    for (at, i) in ranking(outcomes).into_iter().enumerate().take(3) {
        tags[i] = (Medal::for_place(at + 1).label().into(), Some([Token::Gold, Token::Silver, Token::Bronze][at]));
    }
    // Con empate no se promete nada: lo dirán los dados.
    for (who, at) in &tied {
        who.iter().for_each(|i| tags[*i] = ("A desempatar".into(), Some(Token::Dice)));
        let stake: Vec<String> = at.clone().take(3 - at.start).map(|k| ["el oro", "la plata", "el bronce"].get(k).copied().unwrap_or("").to_string()).filter(|s| !s.is_empty()).collect();
        let who: Vec<String> = who.iter().map(|i| names[*i].clone()).collect();
        if line.is_empty() {
            line = format!("{} se juegan {}", together(&who), together(&stake));
        }
        if at.start == 0 {
            headline = "¡Empate! A desempatar".into();
        }
    }
    let first = ranking(outcomes)[0];
    if headline.is_empty() {
        headline = format!("¡Gana {}!", names[first]);
    }
    if line.is_empty() {
        line = format!("Se lleva el {}", Medal::for_place(1).label().to_lowercase());
    }
    Spoils { headline, line, tags }
}

/// Lo que se anuncia al volver a `theme` después de `run`.
pub fn spoils(theme: Theme, run: &Run, names: &[String]) -> Spoils {
    let o = &run.outcomes;
    let n = o.len();
    let family = run.id.family();
    let mut tags = vec![(String::new(), None); n];
    let winners: Vec<usize> = (0..n).filter(|i| o[*i].place == 1).collect();
    if n == 0 || names.len() < n {
        return Spoils::default();
    }
    if let Some(c) = run.coop {
        let line = match theme {
            Theme::Friends => match crate::modes::friend_connection::rank_points(c.rank) {
                0 => "Esta vez, ni un punto para la amistad".into(),
                p => format!("{p} puntos para vuestra amistad"),
            },
            Theme::Boat if c.cleared => "Suben a bordo dos medianos".into(),
            Theme::Boat => "Os tocan uno grande y uno pequeño".into(),
            _ => String::new(),
        };
        let token = match c.rank {
            Rank::D => None,
            _ if theme == Theme::Friends => Some(Token::Heart),
            _ => Some(Token::Star),
        };
        tags.iter_mut().for_each(|t| t.1 = token);
        let headline = if c.cleared { format!("¡Superado con rango {}!", c.rank.label()) } else { "¡Uy, por poco!".into() };
        return Spoils { headline, line, tags };
    }
    // Un reto de la isla o un bote: gana quien va solo, o los demás.
    let solo = (family == Filter::OneVsAll).then(|| run.solo());
    let alone = solo.filter(|s| o[*s].place == 1 && (theme == Theme::Isle || winners.len() < n));
    let headline = match (family, winners.as_slice()) {
        (Filter::OneVsAll, _) if alone.is_some() => format!("¡{} puede con todos!", names[run.solo()]),
        (Filter::OneVsAll, _) => "¡Gana el grupo!".into(),
        (Filter::Teams, w) if w.len() < n => format!("¡Gana el equipo {}!", TEAM_NAME[run.teams(n).side(w[0])]),
        (_, [i]) => format!("¡Gana {}!", names[*i]),
        _ => "¡Empate!".into(),
    };
    let mut give = |who: &[usize], text: String, t: Token| who.iter().for_each(|i| tags[*i] = (text.clone(), Some(t)));
    let others = |s: usize| (0..n).filter(|i| *i != s).collect::<Vec<_>>();
    let mut line = String::new();
    match (theme, family) {
        (Theme::Isle, Filter::OneVsAll) if run.challenge => {
            let who = &names[run.solo()];
            if alone.is_some() {
                line = format!("Avanza {}", plural(VERSUS.0, "casilla"));
                give(&[run.solo()], format!("+{}", plural(VERSUS.0, "casilla")), Token::Star);
            } else {
                line = format!("{who} retrocede {}", plural(-VERSUS.1, "casilla"));
            }
        }
        (Theme::Isle, Filter::Duels) if run.challenge => match winners[..] {
            [i] => {
                line = format!("Avanza {}", plural(DUEL, "casilla"));
                give(&[i], format!("+{}", plural(DUEL, "casilla")), Token::Star);
            }
            _ => line = "Nadie se mueve de su casilla".into(),
        },
        (Theme::Isle, _) => return round_prizes(o, names),
        (Theme::Tour, Filter::OneVsAll) => {
            let (who, coins) = if alone.is_some() { (vec![run.solo()], 15) } else { (others(run.solo()), 5) };
            give(&who, format!("+{}", plural(coins, "moneda")), Token::Coin);
            line = if alone.is_some() { "Se lleva 15 monedas".into() } else { "5 monedas para cada rival".into() };
        }
        (Theme::Tour, _) => {
            for (i, x) in o.iter().enumerate() {
                let coins = crate::modes::globe_trot::prize(x.place) as i32;
                give(&[i], format!("+{}", plural(coins, "moneda")), Token::Coin);
            }
            line = "¡Monedas para todos!".into();
        }
        (Theme::Bingo, _) => match winners[..] {
            [i] => {
                line = "Elige qué cara se marca".into();
                give(&[i], "Elige cara".into(), Token::Star);
            }
            _ => {
                line = "Un dado decide quién elige la cara".into();
                give(&winners, "A desempatar".into(), Token::Dice);
            }
        },
        (Theme::Trio, _) => {
            line = "Se elige personaje por este orden".into();
            for (at, i) in ranking(o).into_iter().enumerate() {
                let tied = o.iter().filter(|x| x.place == o[i].place).count() > 1;
                tags[i] = if tied { ("A sorteo".into(), Some(Token::Dice)) } else { (format!("Elige {}.º", at + 1), (at == 0).then_some(Token::Star)) };
            }
        }
        (Theme::Wheel, Filter::Duels) => {
            let (a, b) = (run.duelists()[0], run.duelists()[1]);
            if winners == [a] {
                line = format!("Le quita medallas a {}", names[b]);
                give(&[a], "Medallas".into(), Token::Coin);
            } else {
                line = "Las medallas se quedan como estaban".into();
            }
        }
        (Theme::Wheel, Filter::OneVsAll) => {
            let who = if alone.is_some() { vec![run.solo()] } else { others(run.solo()) };
            line = if alone.is_some() { "¡El bote es suyo!".into() } else { "Se reparten el bote".into() };
            give(&who, "¡Al bote!".into(), Token::Coin);
        }
        (Theme::Wheel, _) if winners.len() < n => {
            line = if winners.len() == 1 { "¡El bote es suyo!".into() } else { "Se reparten el bote".into() };
            give(&winners, "¡Al bote!".into(), Token::Coin);
        }
        (Theme::Wheel, _) => line = "Nadie se lleva el bote".into(),
        (Theme::Pairs, _) => {
            line = if winners.len() == 1 { "Tiene un corazón más".into() } else { "Un corazón más para cada uno".into() };
            give(&winners, "+1 corazón".into(), Token::Heart);
        }
        _ => give(&winners, String::new(), Token::Star),
    }
    Spoils { headline, line, tags }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::minigames::{Coop, MinigameId};
    use crate::transition::themes::half_at;

    fn outcomes(places: &[usize]) -> Vec<Outcome> {
        places.iter().map(|p| Outcome { place: *p, detail: String::new() }).collect()
    }

    fn names(n: usize) -> Vec<String> {
        ["Ana", "Luis", "Eva", "Juan", "Sara", "Hugo", "Vera", "Iker"][..n].iter().map(|s| s.to_string()).collect()
    }

    fn told(theme: Theme, id: MinigameId, roles: Option<(usize, usize)>, places: &[usize]) -> Spoils {
        let mut run = roles.map_or(Run::new(id, true), |r| Run::challenge(id, r));
        run.outcomes = outcomes(places);
        spoils(theme, &run, &names(places.len()))
    }

    /// De uno a ocho, en todos los tipos, nadie se sale de la pantalla ni se monta en otro.
    #[test]
    fn everybody_fits() {
        let on_stage = |what: &str, v: &[Spot]| {
            for (i, a) in v.iter().enumerate() {
                assert!(a.at.x.abs() + 0.42 * a.size < half_at(a.at.z, 16.0 / 9.0), "{what}: el {i} se sale ({a:?})");
                assert!((0.6..1.9).contains(&a.size), "{what}: {a:?}");
                for b in &v[i + 1..] {
                    let far = (a.at.x - b.at.x).abs();
                    assert!(far > 0.33 * (a.size + b.size), "{what}: {a:?} pisa a {b:?}");
                }
            }
        };
        for n in 1..=8 {
            on_stage("desfile", &parade(n));
            assert!(parade(n).iter().all(|s| s.at.x.abs() > 0.5), "alguien pisa la junta");
            for id in MinigameId::ALL {
                let roles = match id.family() {
                    Filter::Everyone | Filter::Coop => None,
                    Filter::Duels if n > 1 => Some((n / 2 - 1, n - 1)),
                    _ => Some((n - 1, 0)),
                };
                if id.family() == Filter::Coop && n > 2 {
                    continue;
                }
                on_stage(id.slug(), &lineup(&Run { id, roles, ..default() }, n));
            }
            for places in [vec![1; n], (1..=n).collect(), (0..n).map(|i| 1 + 2 * (i / 2)).collect(), (0..n).map(|i| if i == n - 1 { 1 } else { 2 }).collect::<Vec<_>>()] {
                let v = homecoming(&outcomes(&places), false, false);
                on_stage(&format!("vuelta {places:?}"), &v);
                assert!(v.iter().all(|a| (a.at.x.abs() + 0.55 * a.size) * 1.045 < half_at(a.at.z, 16.0 / 9.0)), "vuelta {places:?}: una mano cortada");
            }
        }
    }

    #[test]
    fn whoever_stands_alone_looks_huge() {
        for n in 3..=8 {
            let v = lineup(&Run { id: MinigameId::GiantBowling, roles: Some((1, 0)), ..default() }, n);
            assert!((0..n).filter(|i| *i != 1).all(|i| v[1].size > 1.3 * v[i].size && v[1].at.x < v[i].at.x));
        }
    }

    /// Un dado que se va a desempatar no se le promete a nadie; el que ya tiene dueño, sí.
    #[test]
    fn tied_dice_are_not_promised() {
        let isle = |places: &[usize]| told(Theme::Isle, MinigameId::Barrels, None, places);
        let s = isle(&[2, 1, 3, 4]);
        assert_eq!((s.headline.as_str(), s.line.as_str()), ("¡Gana Luis!", "Se lleva el dado de oro"));
        assert_eq!(s.tags.iter().map(|t| t.0.as_str()).collect::<Vec<_>>(), ["Dado de plata", "Dado de oro", "Dado de bronce", ""]);
        // Dos primeros: oro y plata en juego, y el bronce ya es del siguiente.
        let s = isle(&[1, 3, 1, 4]);
        assert_eq!((s.headline.as_str(), s.line.as_str()), ("¡Empate! A desempatar", "Ana y Eva se juegan el oro y la plata"));
        assert_eq!(s.tags.iter().map(|t| t.0.as_str()).collect::<Vec<_>>(), ["A desempatar", "Dado de bronce", "A desempatar", ""]);
        // Dos segundos: el oro está claro.
        let s = isle(&[2, 1, 2, 4]);
        assert_eq!((s.headline.as_str(), s.line.as_str()), ("¡Gana Luis!", "Ana y Eva se juegan la plata y el bronce"));
        assert_eq!(s.tags[1].0, "Dado de oro");
        // Dos terceros: uno se queda sin nada. Dos cuartos: no hay nada que decidir.
        assert_eq!(isle(&[1, 2, 3, 3]).line, "Eva y Juan se juegan el bronce");
        assert_eq!(isle(&[1, 2, 3, 4, 4]).line, "Se lleva el dado de oro");
        assert_eq!(isle(&[1; 8]).line, "Los 8 se juegan el oro, la plata y el bronce");
    }

    #[test]
    fn ties_only_count_with_a_prize_at_stake() {
        assert_eq!(ties(&outcomes(&[1, 1, 3])), [(vec![0, 1], 0..2)]);
        assert_eq!(ties(&outcomes(&[3, 1, 3, 2, 3])), [(vec![0, 2, 4], 2..5)]);
        assert!(ties(&outcomes(&[1, 2, 3, 4, 4])).is_empty());
    }

    /// Cada modo cuenta lo que de verdad se reparte en él.
    #[test]
    fn spoils_tell_what_each_mode_gives() {
        use MinigameId::*;
        assert_eq!(told(Theme::Isle, GiantBowling, Some((1, 0)), &[2, 1, 2]).tags[1].0, "+6 casillas");
        assert_eq!(told(Theme::Isle, GiantBowling, Some((1, 0)), &[1, 2, 1]).line, "Luis retrocede 3 casillas");
        assert_eq!(told(Theme::Isle, WildWestDuel, Some((0, 2)), &[2, 3, 1]).tags[2].0, "+5 casillas");
        assert_eq!(told(Theme::Tour, Barrels, None, &[4, 1, 2, 3]).tags.iter().map(|t| t.0.as_str()).collect::<Vec<_>>(), ["+1 moneda", "+10 monedas", "+5 monedas", "+3 monedas"]);
        assert_eq!(told(Theme::Bingo, Barrels, None, &[1, 1, 3]).tags[0].0, "A desempatar");
        assert_eq!(told(Theme::Trio, Barrels, None, &[1, 2, 2]).tags[1].0, "A sorteo");
        assert_eq!(told(Theme::Wheel, Barrels, None, &[1, 1]).line, "Nadie se lleva el bote");
        assert_eq!(told(Theme::Pairs, WildWestDuel, Some((0, 1)), &[1, 2]).tags[0].0, "+1 corazón");
        let mut run = Run::new(CoopRiverBoat, true);
        run.finish_coop(Rank::B, 2, String::new());
        assert_eq!(run.coop, Some(Coop { rank: Rank::B, cleared: true }));
        assert_eq!(spoils(Theme::Friends, &run, &names(2)).line, "30 puntos para vuestra amistad");
    }
}
