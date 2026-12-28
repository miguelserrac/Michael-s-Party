//! Elecciones secretas: escaleras, cohetes, 50/50 y número prohibido.

use super::table::Table;
use super::*;
use crate::network::{Choice, Pad};

/// Tiempo que se deja para arrepentirse cuando ya ha elegido todo el mundo.
const CHANGE: f32 = 0.9;

#[derive(Clone, Debug)]
pub struct Vote {
    pub picked: Vec<Option<u8>>,
    /// Segundos que quedan.
    pub left: f32,
    /// Cuándo se decide cada CPU.
    due: Vec<f32>,
    settled: f32,
    /// Cada opción es solo para uno.
    exclusive: bool,
}

impl Vote {
    pub fn new(n: usize, seconds: f32, exclusive: bool) -> Self {
        let due = (0..n).map(|_| seconds * (0.9 - 0.12 - 0.5 * rand::random::<f32>())).collect();
        Self { picked: vec![None; n], left: seconds, due, settled: 0.0, exclusive }
    }

    /// Opciones que no puede coger `i` porque ya son de otro.
    pub fn taken(&self, i: usize, k: u8) -> bool {
        self.exclusive && self.picked.iter().enumerate().any(|(j, p)| j != i && *p == Some(k))
    }

    /// Apunta la elección si se puede; el primero que llega se la queda.
    pub fn choose(&mut self, i: usize, k: u8) -> bool {
        if self.taken(i, k) || self.picked[i] == Some(k) {
            return false;
        }
        self.picked[i] = Some(k);
        self.settled = 0.0;
        true
    }

    /// Reparte al azar entre quienes no han elegido a tiempo.
    fn fill(&mut self, able: &[bool], options: u8) {
        for i in 0..able.len() {
            if able[i] && self.picked[i].is_none() {
                let free: Vec<u8> = (0..options).filter(|k| !self.taken(i, *k)).collect();
                self.picked[i] = free.get(rand::random_range(0..free.len().max(1))).copied();
            }
        }
    }

    /// Avanza la votación: móviles, CPU, reloj y vistas. `true` al cerrarse, y entonces
    /// todos los que podían votar tienen algo elegido.
    pub fn run(&mut self, table: &mut Table, kit: &mut Kit, options: &[Choice], able: &[bool], text: &str, mut bot: impl FnMut(usize) -> u8) -> bool {
        let dt = table.dt();
        self.left -= dt;
        self.settled += dt;
        for (i, k) in table.picked() {
            if able[i] && (k as usize) < options.len() && self.choose(i, k) {
                sfx(&mut kit.commands, Sfx::Pop);
            }
        }
        for i in 0..able.len() {
            if able[i] && table.bot(i) && self.picked[i].is_none() && self.left <= self.due[i] {
                let k = bot(i);
                if !self.choose(i, k) {
                    self.fill(&(0..able.len()).map(|j| j == i).collect::<Vec<_>>(), options.len() as u8);
                }
            }
        }
        table.clock(format!("{}", self.left.max(0.0).ceil()));
        let ready = (0..able.len()).all(|i| !able[i] || self.picked[i].is_some());
        let closed = self.left <= 0.0 || (ready && self.settled > CHANGE);
        if closed {
            self.fill(able, options.len() as u8);
        }
        for i in 0..able.len() {
            if !able[i] {
                continue;
            }
            table.score(i, if self.picked[i].is_some() { "¡Listo!" } else { "Pensando…" });
            let options = options.iter().enumerate().map(|(k, o)| o.clone().off(self.taken(i, k as u8))).collect();
            table.pad(i, text, !closed, Pad::Secret { options, picked: self.picked[i] });
        }
        closed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_to_pick_keeps_it() {
        let mut v = Vote::new(3, 8.0, true);
        assert!(v.choose(1, 0));
        assert!(!v.choose(0, 0), "ya es de otro");
        assert!(v.choose(0, 2));
        // Al cambiar, el anterior queda libre.
        assert!(v.choose(1, 1) && v.choose(2, 0));
        let mut v = Vote::new(3, 8.0, true);
        v.choose(2, 1);
        v.fill(&[true; 3], 3);
        let mut all: Vec<_> = v.picked.iter().flatten().copied().collect();
        all.sort();
        assert_eq!(all, [0, 1, 2], "un cohete para cada uno");
    }

    #[test]
    fn secret_votes_can_coincide() {
        let mut v = Vote::new(2, 8.0, false);
        assert!(v.choose(0, 1) && v.choose(1, 1));
        v = Vote::new(2, 8.0, false);
        v.fill(&[true, false], 3);
        assert!(v.picked[0].is_some() && v.picked[1].is_none(), "los eliminados no votan");
    }
}
