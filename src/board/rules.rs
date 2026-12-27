//! Reglas de Isla Aventura, sin nada de 3D: casillas, premios, suerte y duelos.

use crate::minigames::Outcome;

/// Casilla de la cima. La 0 es la salida, así que hay 40 casillas que recorrer.
pub const GOAL: usize = 40;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tile {
    Start,
    Normal,
    Forward,
    Back,
    Luck,
    Duel,
    Goal,
}

pub fn tile(i: usize) -> Tile {
    match i {
        0 => Tile::Start,
        4 | 11 | 19 | 27 | 34 => Tile::Forward,
        8 | 16 | 24 | 31 | 37 => Tile::Back,
        6 | 13 | 21 | 29 | 36 => Tile::Luck,
        9 | 18 | 26 | 33 => Tile::Duel,
        i if i >= GOAL => Tile::Goal,
        _ => Tile::Normal,
    }
}

/// Avanza o retrocede sin salirse del camino.
pub fn advance(pos: usize, steps: i32) -> usize {
    (pos as i32 + steps).clamp(0, GOAL as i32) as usize
}

/// Ayuda para la próxima tirada: dados extra (de 1 a 3) y puntos fijos.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Bonus {
    pub dice: u8,
    pub plus: u8,
}

impl Bonus {
    /// Premio según el puesto en el minijuego.
    pub fn for_place(place: usize) -> Self {
        match place {
            1 => Self { dice: 1, plus: 0 },
            2 => Self { dice: 0, plus: 1 },
            _ => Self::default(),
        }
    }

    pub fn label(self) -> &'static str {
        match (self.dice, self.plus) {
            (0, 0) => "",
            (0, _) => "+1 al dado",
            (1, _) => "Dado extra",
            _ => "2 dados extra",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Roll {
    pub die: u8,
    /// Dados dorados, de 1 a 3.
    pub extra: Vec<u8>,
    pub plus: u8,
}

impl Roll {
    pub fn random(b: Bonus) -> Self {
        Self {
            die: rand::random_range(1..=6),
            extra: (0..b.dice).map(|_| rand::random_range(1..=3)).collect(),
            plus: b.plus,
        }
    }

    /// "4" o, con ayudas, "3 + 2 = 5".
    pub fn label(&self) -> String {
        let mut parts = vec![self.die.to_string()];
        parts.extend(self.extra.iter().map(u8::to_string));
        if self.plus > 0 {
            parts.push(self.plus.to_string());
        }
        if parts.len() == 1 { parts.remove(0) } else { format!("{} = {}", parts.join(" + "), self.total()) }
    }

    pub fn total(&self) -> i32 {
        self.die as i32 + self.extra.iter().map(|v| *v as i32).sum::<i32>() + self.plus as i32
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Luck {
    Breeze,
    Slingshot,
    Banana,
    GoldenDie,
    Magnet,
}

impl Luck {
    pub const ALL: [Luck; 5] = [Luck::Breeze, Luck::Slingshot, Luck::Banana, Luck::GoldenDie, Luck::Magnet];

    pub fn text(self) -> (&'static str, &'static str) {
        match self {
            Luck::Breeze => ("¡Viento a favor!", "Avanzas 3 casillas"),
            Luck::Slingshot => ("¡Tirachinas gigante!", "Avanzas 5 casillas"),
            Luck::Banana => ("¡Piel de plátano!", "Retrocedes 1 casilla"),
            Luck::GoldenDie => ("¡Dado dorado!", "Tendrás un dado extra en la próxima ronda"),
            Luck::Magnet => ("¡Imán de cabeza!", "Te acercas al que va primero"),
        }
    }

    /// Casillas que mueve al jugador `i`.
    pub fn steps(self, i: usize, pos: &[usize]) -> i32 {
        match self {
            Luck::Breeze => 3,
            Luck::Slingshot => 5,
            Luck::Banana => -1,
            Luck::GoldenDie => 0,
            Luck::Magnet => {
                let gap = pos.iter().max().copied().unwrap_or(0) as i32 - pos[i] as i32;
                // Quien ya va en cabeza se lleva un empujoncito.
                if gap == 0 { 1 } else { (gap + 1) / 2 }
            }
        }
    }
}

/// Casillas que gana quien vence un duelo.
pub const DUEL_PRIZE: i32 = 3;

/// Rival del duelo: el más cercano; a igualdad, el que va por delante.
pub fn rival(i: usize, pos: &[usize]) -> Option<usize> {
    (0..pos.len())
        .filter(|j| *j != i)
        .min_by_key(|j| (pos[*j].abs_diff(pos[i]), std::cmp::Reverse(pos[*j])))
}

/// Gana quien pulse antes tras la señal. Un tiempo negativo es adelantarse y pierde
/// contra cualquiera que no lo haga. `None` = no pulsó. Devuelve 0 o 1.
pub fn duel_winner(a: Option<f32>, b: Option<f32>) -> usize {
    let score = |t: Option<f32>| match t {
        Some(t) if t >= 0.0 => t,
        Some(_) => f32::MAX,
        None => f32::MAX / 2.0,
    };
    usize::from(score(b) < score(a))
}

/// Orden de juego tras un minijuego; los empates conservan el orden anterior.
pub fn turn_order(outcomes: &[Outcome], previous: &[usize]) -> Vec<usize> {
    let mut v = previous.to_vec();
    v.sort_by_key(|i| outcomes[*i].place);
    v
}

/// Clasificación: más lejos es mejor y, a igualdad, manda el orden de juego. Así, si
/// varios llegan a la cima a la vez, gana quien quedó mejor en el último minijuego.
pub fn standings(pos: &[usize], order: &[usize]) -> Vec<usize> {
    let mut v = order.to_vec();
    v.sort_by_key(|i| std::cmp::Reverse(pos[*i]));
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn board_has_forty_tiles_and_every_kind() {
        assert_eq!(tile(0), Tile::Start);
        assert_eq!(tile(GOAL), Tile::Goal);
        let count = |k| (1..GOAL).filter(|i| tile(*i) == k).count();
        assert_eq!((count(Tile::Forward), count(Tile::Back), count(Tile::Luck), count(Tile::Duel)), (5, 5, 5, 4));
        assert_eq!(count(Tile::Goal) + count(Tile::Start), 0);
    }

    #[test]
    fn moves_stay_on_the_path() {
        assert_eq!(advance(1, -2), 0);
        assert_eq!(advance(38, 6), GOAL);
        assert_eq!(advance(10, 4), 14);
    }

    #[test]
    fn bonus_and_rolls_stay_in_range() {
        assert_eq!(Bonus::for_place(1), Bonus { dice: 1, plus: 0 });
        assert_eq!(Bonus::for_place(2), Bonus { dice: 0, plus: 1 });
        assert_eq!(Bonus::for_place(3).label(), "");
        for _ in 0..500 {
            assert!((1..=6).contains(&Roll::random(Bonus::default()).total()));
            assert!((2..=9).contains(&Roll::random(Bonus::for_place(1)).total()));
            assert!((2..=7).contains(&Roll::random(Bonus::for_place(2)).total()));
        }
    }

    #[test]
    fn roll_labels_show_the_sum() {
        assert_eq!(Roll { die: 4, extra: vec![], plus: 0 }.label(), "4");
        assert_eq!(Roll { die: 3, extra: vec![2], plus: 1 }.label(), "3 + 2 + 1 = 6");
    }

    #[test]
    fn magnet_halves_the_gap() {
        assert_eq!(Luck::Magnet.steps(0, &[10, 20, 5]), 5);
        assert_eq!(Luck::Magnet.steps(1, &[10, 20, 5]), 1);
        assert_eq!(Luck::Magnet.steps(2, &[10, 20, 5]), 8);
    }

    #[test]
    fn duels() {
        assert_eq!(rival(0, &[10, 3, 12, 8]), Some(2));
        assert_eq!(rival(0, &[10]), None);
        assert_eq!(duel_winner(Some(0.3), Some(0.2)), 1);
        assert_eq!(duel_winner(Some(0.3), Some(-0.2)), 0, "adelantarse pierde");
        assert_eq!(duel_winner(None, Some(1.5)), 1);
        assert_eq!(duel_winner(Some(-0.1), None), 1);
    }

    #[test]
    fn order_and_standings_break_ties() {
        let o: Vec<Outcome> = [2, 1, 2, 4].map(|place| Outcome { place, detail: String::new() }).into();
        let order = turn_order(&o, &[3, 2, 1, 0]);
        assert_eq!(order, [1, 2, 0, 3]);
        assert_eq!(standings(&[40, 30, 40, 40], &order), [2, 0, 3, 1]);
    }

    /// Partidas simuladas completas: siempre acaban y duran un número sensato de rondas.
    #[test]
    fn games_finish_in_a_sensible_number_of_rounds() {
        let mut total = 0;
        for g in 0..300 {
            let n = 2 + g % 7;
            let mut pos = vec![0usize; n];
            let mut rounds = 0;
            while !pos.contains(&GOAL) {
                rounds += 1;
                assert!(rounds < 40);
                for i in 0..n {
                    pos[i] = advance(pos[i], Roll::random(Bonus::for_place(1 + (i + rounds) % n)).total());
                    let steps = match tile(pos[i]) {
                        Tile::Forward => 2,
                        Tile::Back => -2,
                        Tile::Luck => Luck::ALL[rand::random_range(0..5)].steps(i, &pos),
                        Tile::Duel if rand::random() => DUEL_PRIZE,
                        _ => 0,
                    };
                    pos[i] = advance(pos[i], steps);
                }
            }
            total += rounds;
        }
        let avg = total as f32 / 300.0;
        assert!((5.0..12.0).contains(&avg), "{avg}");
    }
}
