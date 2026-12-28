//! Carrera de pasos: cada acierto suma uno, cada fallo resta y gana quien antes llegue.
//! La comparten cortar verduras, la liana, los globos y las teclas relámpago.

use super::*;

#[derive(Clone, Debug)]
pub struct Race {
    pub goal: u32,
    pub steps: Vec<u32>,
    /// Segundo en el que llegó cada uno.
    pub done: Vec<Option<f32>>,
    pub t: f32,
    limit: f32,
}

/// Lo que se espera a los demás desde que llega el primero.
const GRACE: f32 = 4.0;

impl Race {
    pub fn new(n: usize, goal: u32, limit: f32) -> Self {
        Self { goal, steps: vec![0; n], done: vec![None; n], t: 0.0, limit }
    }

    /// Un paso adelante. Dice si acaba de llegar.
    pub fn hit(&mut self, i: usize) -> bool {
        if self.done[i].is_some() {
            return false;
        }
        self.steps[i] += 1;
        let arrived = self.steps[i] >= self.goal;
        if arrived {
            self.done[i] = Some(self.t);
        }
        arrived
    }

    /// Un paso atrás, sin bajar de la salida.
    pub fn miss(&mut self, i: usize) {
        if self.done[i].is_none() {
            self.steps[i] = self.steps[i].saturating_sub(1);
        }
    }

    pub fn active(&self, i: usize) -> bool {
        self.done[i].is_none()
    }

    /// Acaba cuando llegan todos, cuando el primero ya ha esperado bastante o por tiempo.
    pub fn over(&self) -> bool {
        let first = self.done.iter().flatten().copied().fold(f32::INFINITY, f32::min);
        self.done.iter().all(Option::is_some) || self.t > first + GRACE || self.t > self.limit
    }

    /// Primero quienes llegaron, por tiempo; después, por lo que avanzaron.
    pub fn outcomes(&self, unit: &str) -> Vec<Outcome> {
        let score: Vec<f32> = (0..self.steps.len()).map(|i| self.done[i].unwrap_or(1e6 - self.steps[i] as f32)).collect();
        places(&score)
            .into_iter()
            .enumerate()
            .map(|(i, place)| Outcome {
                place,
                detail: match self.done[i] {
                    Some(t) => format!("{} s", decimal(t, 2)),
                    None => format!("{} de {} {unit}", self.steps[i], self.goal),
                },
            })
            .collect()
    }
}

/// Dedos de la CPU: cuándo toca su próxima pulsación.
#[derive(Clone, Debug)]
pub struct Tapper {
    rate: f32,
    next: f32,
}

impl Tapper {
    /// `rate` son pulsaciones por segundo; cada bot sale con su propio ritmo.
    pub fn new(rate: f32) -> Self {
        let rate = rate * gauss(1.0, 0.09).clamp(0.75, 1.25);
        Self { rate, next: 0.25 + 0.35 * rand::random::<f32>() }
    }

    pub fn tap(&mut self, t: f32) -> bool {
        let now = t >= self.next;
        if now {
            self.next = t + gauss(1.0, 0.22).clamp(0.45, 1.9) / self.rate;
        }
        now
    }

    /// Pierde el ritmo un momento, como quien se ha equivocado.
    pub fn stumble(&mut self, seconds: f32) {
        self.next += seconds;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn right_adds_one_and_wrong_takes_one() {
        let mut r = Race::new(2, 3, 60.0);
        r.miss(0);
        assert_eq!(r.steps[0], 0, "de la salida no se baja");
        r.hit(0);
        r.hit(0);
        r.miss(0);
        assert_eq!(r.steps[0], 1);
        r.t = 2.0;
        assert!(!r.hit(0) && r.hit(0));
        // Quien ya ha llegado ni sube ni baja.
        r.miss(0);
        assert!(!r.hit(0));
        assert_eq!((r.steps[0], r.done[0]), (3, Some(2.0)));
    }

    #[test]
    fn arriving_beats_everything_and_then_distance_counts() {
        let mut r = Race::new(4, 2, 60.0);
        r.t = 5.0;
        (0..2).for_each(|_| { r.hit(2); });
        r.t = 6.0;
        (0..2).for_each(|_| { r.hit(0); });
        r.hit(3);
        let o = r.outcomes("hojas");
        assert_eq!(o.iter().map(|o| o.place).collect::<Vec<_>>(), [2, 4, 1, 3]);
        assert_eq!((o[2].detail.as_str(), o[3].detail.as_str()), ("5,00 s", "1 de 2 hojas"));
        assert!(!r.over());
        r.t = 9.5;
        assert!(r.over());
    }

    #[test]
    fn bots_keep_their_pace() {
        let mut b = Tapper::new(5.0);
        let taps = (0..6000).filter(|i| b.tap(*i as f32 / 600.0)).count();
        assert!((30..75).contains(&taps), "{taps} en 10 s");
    }
}
