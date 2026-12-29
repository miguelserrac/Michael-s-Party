//! Reglas de Barco balancín, sin nada de escena: el par, los límites, las olas, el reparto de
//! la tripulación y la CPU experta.

use rand::Rng;
use rand::seq::SliceRandom;

use crate::state::Voyage;

/// Vergas del palo, de abajo arriba: verde, amarilla y morada.
pub const YARDS: usize = 3;
/// Huecos de cada verga: del -4 al +4, sin el 0.
pub const SLOTS: usize = 8;
pub const CREW: usize = 20;
pub const ROUNDS: usize = CREW / 2;
/// Segundos para colocar a cada uno.
pub const CLOCK: f32 = 10.0;
/// Cuánto suman o restan las olas de la tormenta, como mucho.
pub const SWELL: f32 = 2.0;
/// Segundos de ola a ola.
pub const SWELL_PERIOD: f32 = 7.0;
/// Estados que se comparan a la vez al buscar una solución.
const BEAM: usize = 30;

/// Posición de un hueco, de izquierda a derecha: -4, -3, -2, -1, 1, 2, 3 y 4.
pub fn position(slot: usize) -> i32 {
    let p = slot as i32 - 4;
    if p < 0 { p } else { p + 1 }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sailor {
    pub yard: u8,
    pub weight: u8,
    /// Qué personaje es, para su aspecto.
    pub who: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Spot {
    #[default]
    Free,
    Barrel,
    /// La verga está partida y ahí no hay nada que pisar.
    Broken,
    Taken(Sailor),
}

/// Par a partir del cual vuelca.
pub fn limit(v: Voyage) -> f32 {
    match v {
        Voyage::Calm => 14.0,
        Voyage::Sunset | Voyage::TimeTrial => 11.0,
        Voyage::Storm => 8.0,
    }
}

/// Lo que añaden las olas al par en este instante. Solo hay en la tormenta.
pub fn swell(v: Voyage, t: f32) -> f32 {
    if v == Voyage::Storm { SWELL * (t / SWELL_PERIOD * std::f32::consts::TAU).sin() } else { 0.0 }
}

/// Par de la tripulación que aguanta pase la ola que pase.
pub fn safe(v: Voyage) -> i32 {
    (limit(v) - if v == Voyage::Storm { SWELL } else { 0.0 }) as i32
}

pub fn capsizes(total: f32, v: Voyage) -> bool {
    total.abs() > limit(v)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Zone {
    Steady,
    Shaky,
    Danger,
    Over,
}

/// Lo cerca que está de volcar: verde, ámbar, rojo y al agua.
pub fn zone(total: f32, v: Voyage) -> Zone {
    match total.abs() / limit(v) {
        k if k > 1.0 => Zone::Over,
        k if k > 0.75 => Zone::Danger,
        k if k > 0.45 => Zone::Shaky,
        _ => Zone::Steady,
    }
}

/// Pesos de la pareja de cada ronda: dos medianos si se supera el minijuego; si no, uno
/// pequeño y uno grande, en un orden cualquiera.
pub fn weights(cleared: bool, big_first: bool) -> [u8; 2] {
    match (cleared, big_first) {
        (true, _) => [2, 2],
        (false, true) => [3, 1],
        (false, false) => [1, 3],
    }
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Boat {
    pub yards: [[Spot; SLOTS]; YARDS],
}

impl Boat {
    /// El barco de cada travesía, con sus barriles y sus vergas partidas.
    pub fn new(v: Voyage, rng: &mut impl Rng) -> Self {
        let mut b = Self::default();
        let mut order = [0, 1, 2];
        order.shuffle(rng);
        match v {
            Voyage::Calm | Voyage::TimeTrial => {}
            // Un barril en cada verga, sin que caigan los tres del mismo lado.
            Voyage::Sunset => {
                let at = loop {
                    let at = [0; YARDS].map(|_| rng.random_range(0..SLOTS));
                    if at.map(position).iter().sum::<i32>().abs() <= 3 {
                        break at;
                    }
                };
                at.into_iter().enumerate().for_each(|(y, k)| b.yards[y][k] = Spot::Barrel);
            }
            // Una verga partida por la punta y un barril en cada una de las otras dos, también
            // sin cargarlo todo al mismo lado. Queda un solo hueco de sobra.
            Voyage::Storm => {
                let tip = if rng.random_bool(0.5) { 0 } else { SLOTS - 1 };
                b.yards[order[0]][tip] = Spot::Broken;
                let at = loop {
                    let at = [0; 2].map(|_| rng.random_range(0..SLOTS));
                    if (position(tip) + at.map(position).iter().sum::<i32>()).abs() <= 2 {
                        break at;
                    }
                };
                at.into_iter().zip(&order[1..]).for_each(|(k, y)| b.yards[*y][k] = Spot::Barrel);
            }
        }
        b
    }

    /// Par total: la suma de peso por posición.
    pub fn torque(&self) -> i32 {
        self.yards.iter().flat_map(|y| y.iter().enumerate()).map(|(k, s)| if let Spot::Taken(p) = s { p.weight as i32 * position(k) } else { 0 }).sum()
    }

    pub fn free(&self, yard: u8) -> Vec<usize> {
        (0..SLOTS).filter(|k| self.yards[yard as usize][*k] == Spot::Free).collect()
    }

    #[cfg(test)]
    pub fn aboard(&self) -> usize {
        self.yards.iter().flatten().filter(|s| matches!(s, Spot::Taken(_))).count()
    }

    /// Coloca a alguien en su verga. Falso si el hueco no está libre.
    pub fn put(&mut self, s: Sailor, slot: usize) -> bool {
        let free = slot < SLOTS && self.yards[s.yard as usize][slot] == Spot::Free;
        if free {
            self.yards[s.yard as usize][slot] = Spot::Taken(s);
        }
        free
    }

    /// Par que quedaría con alguien en un hueco.
    pub fn with(&self, s: Sailor, slot: usize) -> i32 {
        self.torque() + s.weight as i32 * position(slot)
    }

    fn masks(&self) -> [u8; YARDS] {
        self.yards.map(|y| y.iter().enumerate().filter(|(_, s)| **s == Spot::Free).fold(0, |m, (k, _)| m | 1 << k))
    }
}

/// Hueco al azar para quien agota su tiempo: siempre de su verga y siempre libre.
pub fn random_slot(boat: &Boat, yard: u8, rng: &mut impl Rng) -> Option<usize> {
    let free = boat.free(yard);
    (!free.is_empty()).then(|| free[rng.random_range(0..free.len())])
}

// ---------------------------------------------------------------- Reparto y CPU

#[derive(Clone, Copy)]
struct Node {
    free: [u8; YARDS],
    par: i32,
    first: u8,
    cost: f32,
}

/// Hacia dónde caen, de media, los huecos libres de una verga.
fn lean(mask: u8) -> f32 {
    (0..SLOTS).filter(|k| mask & (1 << k) != 0).map(position).sum::<i32>() as f32 / mask.count_ones().max(1) as f32
}

/// Busca cómo colocar a todos los que faltan (`queue`: verga y peso) sin pasar nunca de
/// `safe`. Devuelve el primer hueco del mejor camino.
///
/// Es una búsqueda en haz: se guardan los estados cuyo par final previsto, con los huecos que
/// quedan, sale más centrado.
fn plan(free: [u8; YARDS], par: i32, queue: &[(u8, u8)], safe: i32) -> Option<usize> {
    // La media de las posiciones libres de cada verga, para cada combinación de huecos.
    let mean: [f32; 256] = std::array::from_fn(|m| lean(m as u8));
    let mut now = vec![Node { free, par, first: 0, cost: 0.0 }];
    for (step, &(yard, weight)) in queue.iter().enumerate() {
        let mut need = [0.0f32; YARDS];
        queue[step + 1..].iter().for_each(|(y, w)| need[*y as usize] += *w as f32);
        let mut next: Vec<Node> = Vec::with_capacity(now.len() * SLOTS);
        for n in &now {
            for k in (0..SLOTS).filter(|k| n.free[yard as usize] & (1 << k) != 0) {
                let par = n.par + weight as i32 * position(k);
                if par.abs() > safe {
                    continue;
                }
                let mut free = n.free;
                free[yard as usize] &= !(1 << k);
                let drift = need[0] * mean[free[0] as usize] + need[1] * mean[free[1] as usize] + need[2] * mean[free[2] as usize];
                let cost = (par as f32 + drift).abs() + 0.35 * par.abs() as f32;
                next.push(Node { free, par, first: if step == 0 { k as u8 } else { n.first }, cost });
            }
        }
        next.sort_by(|a, b| a.cost.total_cmp(&b.cost).then(a.free.cmp(&b.free)).then(a.par.cmp(&b.par)));
        next.dedup_by_key(|n| (n.free, n.par));
        next.truncate(BEAM);
        now = next;
    }
    now.first().map(|n| n.first as usize)
}

/// Hueco que elige la CPU experta para el primero de la cola. Si ya no hay forma de acabar
/// bien, al menos el que deja el barco más derecho.
pub fn expert(boat: &Boat, queue: &[(u8, u8)], safe: i32) -> Option<usize> {
    let &(yard, weight) = queue.first()?;
    let par = boat.torque();
    // Un poco de margen si se puede; si no, apurando.
    [safe - 1, safe].into_iter().find_map(|s| plan(boat.masks(), par, queue, s)).or_else(|| boat.free(yard).into_iter().min_by_key(|k| (par + weight as i32 * position(*k)).abs()))
}

/// Reparto de una partida.
#[derive(Clone, Debug, Default)]
pub struct Plan {
    pub boat: Boat,
    /// Verga de cada personaje, por orden de llegada.
    pub yards: Vec<u8>,
    /// Y su peso. Fuera de la contrarreloj se decide ronda a ronda.
    pub sizes: Vec<u8>,
}

/// Prepara la travesía. Nunca salen más personajes de un color que huecos hay en su verga, y
/// siempre existe al menos una forma de acabar sin volcar, tanto ganando todos los minijuegos
/// como perdiéndolos. En la contrarreloj, color y peso salen al azar.
pub fn prepare(v: Voyage, rng: &mut impl Rng) -> Plan {
    loop {
        let boat = Boat::new(v, rng);
        let mut yards: Vec<u8> = (0..YARDS as u8).flat_map(|y| boat.free(y).into_iter().map(move |_| y)).collect();
        // Si un barco no da para un buen reparto en unos cuantos intentos, se prueba con otro.
        for _ in 0..12 {
            yards.shuffle(rng);
            let crew = &yards[..CREW];
            let sizes: Vec<u8> = (0..CREW).map(|_| if v == Voyage::TimeTrial { rng.random_range(1..4) } else { 2 }).collect();
            let ok = |w: &dyn Fn(usize) -> u8| plan(boat.masks(), 0, &crew.iter().enumerate().map(|(i, y)| (*y, w(i))).collect::<Vec<_>>(), safe(v)).is_some();
            let fair = v == Voyage::TimeTrial || ok(&|i| weights(false, false)[i % 2]) && ok(&|i| weights(false, true)[i % 2]);
            if fair && ok(&|i| sizes[i]) {
                return Plan { yards: crew.to_vec(), boat, sizes };
            }
        }
    }
}

/// Reparto de una ronda, con el barco como esté: si con los pesos que han tocado ya no hubiera
/// forma de acabar bien, cambia el orden de los que faltan por llegar. `queue` es la cola
/// entera: verga y peso.
pub fn redeal(boat: &Boat, queue: &mut [(u8, u8)], safe: i32, rng: &mut impl Rng) -> bool {
    for _ in 0..40 {
        if plan(boat.masks(), boat.torque(), queue, safe).is_some() {
            return true;
        }
        // Los pesos se quedan en su sitio; solo cambian los colores.
        let mut yards: Vec<u8> = queue.iter().map(|q| q.0).collect();
        yards.shuffle(rng);
        queue.iter_mut().zip(yards).for_each(|(q, y)| q.0 = y);
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sailor(yard: u8, weight: u8) -> Sailor {
        Sailor { yard, weight, who: 0 }
    }

    #[test]
    fn slots_go_from_minus_four_to_four_without_zero() {
        assert_eq!((0..SLOTS).map(position).collect::<Vec<_>>(), [-4, -3, -2, -1, 1, 2, 3, 4]);
    }

    /// Par total = suma de peso por posición, y un personaje por hueco.
    #[test]
    fn torque_is_weight_times_position() {
        let mut b = Boat::default();
        assert_eq!(b.torque(), 0);
        assert!(b.put(sailor(0, 3), 0));
        assert_eq!(b.torque(), -12);
        assert!(b.put(sailor(1, 2), 7));
        assert_eq!(b.torque(), -12 + 8);
        assert_eq!(b.with(sailor(2, 1), 4), -4 + 1);
        assert!(b.put(sailor(2, 1), 4));
        assert_eq!((b.torque(), b.aboard()), (-3, 3));
        assert!(!b.put(sailor(0, 1), 0), "ese hueco ya está ocupado");
        assert!(!b.put(sailor(0, 1), 8), "y ese no existe");
        assert_eq!(b.torque(), -3);
        b.yards[0][3] = Spot::Barrel;
        assert!(!b.put(sailor(0, 1), 3) && !b.free(0).contains(&3), "los barriles bloquean");
    }

    #[test]
    fn each_voyage_capsizes_past_its_limit() {
        for (v, l) in [(Voyage::Calm, 14.0), (Voyage::Sunset, 11.0), (Voyage::Storm, 8.0)] {
            assert_eq!(limit(v), l);
            for side in [-1.0, 1.0] {
                assert!(!capsizes(side * l, v), "justo en el límite aguanta");
                assert!(capsizes(side * (l + 0.01), v) && capsizes(side * (l + 1.0), v));
            }
            assert_eq!([0.0, l * 0.6, l, l + 1.0].map(|t| zone(t, v)), [Zone::Steady, Zone::Shaky, Zone::Danger, Zone::Over]);
        }
    }

    /// Olas de ±2, solo en la tormenta: con 6 se aguanta siempre y con 7 se acaba volcando.
    #[test]
    fn storm_waves_swing_two_each_way() {
        let wave: Vec<f32> = (0..1000).map(|k| swell(Voyage::Storm, k as f32 * SWELL_PERIOD / 1000.0)).collect();
        let (low, high) = wave.iter().fold((0.0f32, 0.0f32), |(l, h), w| (l.min(*w), h.max(*w)));
        assert!((low + 2.0).abs() < 1e-3 && (high - 2.0).abs() < 1e-3);
        assert!((0..100).all(|k| [Voyage::Calm, Voyage::Sunset, Voyage::TimeTrial].iter().all(|v| swell(*v, k as f32) == 0.0)));
        assert_eq!([Voyage::Calm, Voyage::Sunset, Voyage::Storm].map(safe), [14, 11, 6]);
        assert!(!wave.iter().any(|w| capsizes(6.0 + w, Voyage::Storm)));
        assert!(wave.iter().any(|w| capsizes(7.0 + w, Voyage::Storm)));
    }

    #[test]
    fn a_cleared_minigame_brings_two_medium_sailors() {
        assert_eq!(weights(true, true), [2, 2]);
        assert_eq!((weights(false, false), weights(false, true)), ([1, 3], [3, 1]));
    }

    /// Caben los 20 en todas las travesías, y la mano que se reparte tiene solución.
    #[test]
    fn there_is_always_room_for_twenty() {
        let mut rng = rand::rng();
        for v in Voyage::ALL {
            for _ in 0..30 {
                let Plan { boat: b, yards: d, sizes } = prepare(v, &mut rng);
                let free: usize = (0..3).map(|y| b.free(y).len()).sum();
                assert!(free >= CREW, "{v:?}: solo {free} huecos");
                assert_eq!(v == Voyage::Sunset || v == Voyage::Storm, b.yards.iter().flatten().any(|s| *s == Spot::Barrel));
                assert_eq!(v == Voyage::Storm, b.yards.iter().flatten().any(|s| *s == Spot::Broken));
                assert_eq!((d.len(), sizes.len()), (CREW, CREW));
                assert!(sizes.iter().all(|w| (1..4).contains(w)));
                for y in 0..3 {
                    assert!(d.iter().filter(|c| **c == y).count() <= b.free(y).len(), "{v:?}: sobran del color {y}");
                }
            }
        }
    }

    /// A quien no elige le toca un hueco libre de su verga, nunca otro.
    #[test]
    fn running_out_of_time_never_gives_an_impossible_slot() {
        let mut rng = rand::rng();
        for _ in 0..50 {
            let mut b = Boat::new(Voyage::Storm, &mut rng);
            for y in 0..3u8 {
                while let Some(k) = random_slot(&b, y, &mut rng) {
                    assert!(b.put(sailor(y, 1), k));
                }
                assert!(b.free(y).is_empty());
            }
            assert_eq!(b.aboard(), CREW + 1);
        }
    }

    /// Juega una travesía. `skill(turno)`: coloca la experta o alguien que solo mira el par.
    fn voyage(v: Voyage, luck: f64, expert_turn: impl Fn(usize) -> bool, rng: &mut impl Rng) -> bool {
        let Plan { boat: mut b, mut yards, mut sizes } = prepare(v, rng);
        for i in 0..CREW {
            if v != Voyage::TimeTrial && i % 2 == 0 {
                sizes[i..i + 2].copy_from_slice(&weights(rng.random_bool(luck), rng.random_bool(0.5)));
                let mut rest: Vec<(u8, u8)> = (i..CREW).map(|k| (yards[k], sizes[k])).collect();
                redeal(&b, &mut rest, safe(v), rng);
                rest.iter().enumerate().for_each(|(k, q)| yards[i + k] = q.0);
            }
            let queue: Vec<(u8, u8)> = (i..CREW).map(|k| (yards[k], sizes[k])).collect();
            let s = sailor(yards[i], sizes[i]);
            let slot = if expert_turn(i) { expert(&b, &queue, safe(v)) } else { b.free(s.yard).into_iter().min_by_key(|k| (b.with(s, *k).abs(), rng.random_range(0..99))) };
            assert!(b.put(s, slot.unwrap()));
            if b.torque().abs() > safe(v) {
                return false;
            }
        }
        b.aboard() == CREW
    }

    /// La CPU experta supera la mayoría de las travesías, también cuando la otra mitad de la
    /// tripulación la coloca una persona que solo mira cómo queda el barco en el momento.
    #[test]
    fn the_expert_brings_most_boats_home() {
        let mut rng = rand::rng();
        const N: usize = 60;
        for v in Voyage::ALL {
            let mut rate = |luck: f64, who: fn(usize) -> bool| (0..N).filter(|_| voyage(v, luck, who, &mut rng)).count() as f32 / N as f32;
            let (alone, unlucky, mixed, naive) = (rate(0.7, |_| true), rate(0.0, |_| true), rate(0.6, |i| i % 2 == 0), rate(0.6, |_| false));
            println!("{v:?}: experta {alone:.2}, sin ganar minijuegos {unlucky:.2}, con una persona {mixed:.2}, sin ella {naive:.2}");
            // En plena tormenta, sin ganar un solo minijuego, volcar es lo normal.
            let floor = if v == Voyage::Storm { 0.05 } else { 0.6 };
            assert!(alone > 0.8 && unlucky > floor && mixed > 0.5, "{v:?}: {alone} {unlucky} {mixed}");
        }
    }
}
