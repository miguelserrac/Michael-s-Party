//! Gestos de teatro: tirar de algo con todo el cuerpo, aguantar la tensión y reaccionar a lo que
//! ha tocado. Cada uno es una función `tiempo -> Pose`, como los de `anim`, casi todos hechos con
//! posturas clave; las manos que se posan en la cara o en las rodillas van con `ik`.

use std::f32::consts::{PI, TAU};

use bevy::prelude::*;

use super::anim::{Pose, limb};
use super::build::{NECK, THIGH};
use super::ik::Grasp;

/// Cuántas maneras hay de tirar.
pub const TUGS: u8 = 4;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Act {
    /// Andar tranquilo.
    Walk,
    /// Calentar antes de tirar: se frota las manos, las estira o da saltitos.
    Ready(u8),
    /// Tirón: de 0 a 1 agarra y coge impulso, de 1 a 2 tira y de 2 a 3 se le va el cuerpo detrás.
    /// 0 arrastra hacia sí, 1 empuja, 2 da un latigazo con giro y 3 remolca como un buey.
    Tug(u8),
    /// Se sacude las manos, con el trabajo hecho.
    Dust,
    /// Brazos en jarras.
    Proud,
    /// Se asoma con las manos en las rodillas.
    Peek,
    /// Dedos cruzados y ojos apretados.
    Cross,
    /// Se tapa la cara, y de vez en cuando mira.
    Cover,
    /// Se muerde las uñas.
    Nails,
    /// Suplica con las manos juntas.
    Plead,
    /// Mete prisa: «¡venga, venga!».
    Urge,
    /// Puñetazo al aire: «¡sí!».
    Punch,
    /// Premio gordo: no se lo cree, salta con pirueta y ya no para.
    Jackpot,
    Clap,
    Facepalm,
    /// Se le doblan las rodillas y acaba aporreando el suelo.
    Collapse,
    Shrug,
    Laugh,
    /// En guardia, como en el ring.
    Guard,
    /// De brazos cruzados, dando golpecitos con el pie.
    Folded,
    /// Manos en las mejillas.
    Awe,
    /// Pataleta.
    Stomp,
    /// Reta a alguien con el dedo.
    Dare,
}

#[cfg(test)]
pub const ALL: [Act; 30] = {
    use Act::*;
    [
        Walk, Ready(0), Ready(1), Ready(2), Tug(0), Tug(1), Tug(2), Tug(3), Dust, Proud, Peek, Cross, Cover, Nails, Plead, Urge, Punch, Jackpot, Clap, Facepalm,
        Collapse, Shrug, Laugh, Guard, Folded, Awe, Stomp, Dare, Tug(9), Ready(9),
    ]
};

impl Act {
    /// Ojos cerrados o abiertos a la fuerza en el instante `t`.
    pub fn eyes(self, t: f32) -> Option<bool> {
        match self {
            Act::Cross => Some(t.rem_euclid(2.6) > 2.2),
            Act::Cover => Some(peeking(t) > 0.5),
            Act::Laugh | Act::Facepalm => Some(false),
            Act::Awe | Act::Peek => Some(true),
            _ => None,
        }
    }
}

fn v(x: f32, y: f32, z: f32) -> Vec3 {
    Vec3::new(x, y, z)
}

fn ease(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Postura entre las clave, con entrada y salida suaves en cada una.
fn keys(t: f32, list: &[(f32, Pose)]) -> Pose {
    let k = list.iter().rposition(|x| x.0 <= t).unwrap_or(0);
    match list.get(k + 1) {
        Some(next) => list[k].1.lerp(&next.1, ease(list[k].0, next.0, t)),
        None => list[k].1,
    }
}

impl Pose {
    /// Palma en un punto del torso, contado desde la cadera; `elbow` es hacia dónde cae el codo y
    /// `palm` hacia dónde mira la palma.
    fn put(&mut self, i: usize, at: Vec3, elbow: Vec3, palm: Vec3) {
        self.hands[i] = Grasp::new(at, elbow, palm, 1.0);
    }

    /// Lo mismo, con las dos manos a la vez y en espejo: `x` cuenta hacia fuera.
    fn both(&mut self, at: Vec3, elbow: Vec3, palm: Vec3) {
        for (i, s) in [(0, 1.0), (1, -1.0)] {
            let m = v(s, 1.0, 1.0);
            self.put(i, at * m, elbow * m, palm * m);
        }
    }

    /// Un punto de la cabeza, contado desde el cuello, en el espacio del torso.
    fn face(&self, at: Vec3) -> Vec3 {
        Vec3::Y * NECK + Quat::from_euler(EulerRot::YXZ, self.head.y, self.head.x, self.head.z) * at
    }

    /// Mano en su propia rodilla.
    fn knee(&mut self, i: usize) {
        let side = [1.0, -1.0][i];
        let knee = v(side * 0.085, 0.0, 0.0) + limb(self.legs[i], side) * v(side * 0.02, -THIGH * 0.86, 0.085);
        let back = self.torso_turn().inverse();
        self.put(i, back * knee, v(side * 1.0, 0.1, -0.5), back * v(0.0, -0.3, -1.0));
    }

    /// Mano en la cadera, con el codo hacia fuera.
    fn waist(&mut self, i: usize) {
        let s = [1.0, -1.0][i];
        self.put(i, v(s * 0.185, 0.075, 0.03), v(s, 0.0, -0.35), v(-s, 0.0, 0.0));
    }
}

/// Zancadas: `phase` en vueltas, `size` la amplitud. Se suma a lo que haya.
fn stride(p: &mut Pose, phase: f32, size: f32) {
    let (s, c) = (phase * TAU).sin_cos();
    for (l, s, c) in [(0, s, c), (1, -s, -c)] {
        p.legs[l].x += s * size;
        p.legs[l].z += (0.15 + 1.1 * c.max(0.0)) * size;
    }
}

/// Cuánto asoma los ojos entre los dedos quien se tapa la cara.
fn peeking(t: f32) -> f32 {
    let c = t.rem_euclid(1.9);
    ease(1.0, 1.15, c) * (1.0 - ease(1.65, 1.8, c))
}

pub(super) fn act(a: Act, t: f32) -> Pose {
    let mut p = Pose::default();
    let s = |f: f32| (t * f * TAU).sin();
    let c = |f: f32| (t * f * TAU).cos();
    // Codos abajo y algo abiertos; palmas una contra otra.
    let (low, inward) = (v(0.45, -1.0, -0.2), Vec3::NEG_X);
    match a {
        Act::Walk => {
            let w = 1.55;
            p.torso = v(0.05, 0.08 * s(w), 0.02 * c(w));
            p.head = v(0.0, -0.06 * s(w), 0.0);
            p.arms = [v(-0.45 * s(w), 0.12, 0.35), v(0.45 * s(w), 0.12, 0.35)];
            stride(&mut p, t * w, 0.42);
            p.ground();
        }
        Act::Ready(k) => {
            p.legs = [v(0.18, 0.16, 0.3), v(0.05, 0.14, 0.25)];
            p.torso = v(0.14, 0.0, 0.05 * s(0.8));
            p.head = v(-0.08, 0.12 * s(0.4), 0.05 * s(0.8));
            match k % 3 {
                // Se frota las manos.
                0 => {
                    let r = 0.045 * s(3.2);
                    p.put(0, v(0.028, 0.24 + r, 0.29 + r * 0.5), low, inward);
                    p.put(1, v(-0.028, 0.24 - r, 0.29 - r * 0.5), low * v(-1.0, 1.0, 1.0), Vec3::X);
                    p.squash = 1.0 + 0.012 * s(1.6);
                }
                // Estira los brazos con los dedos entrelazados y menea los hombros.
                1 => {
                    let out = ease(-0.4, 0.4, s(0.55));
                    p.both(v(0.045, 0.28 + 0.12 * out, 0.24 + 0.17 * out), v(1.0, -0.5, 0.0), v(-0.4, 0.0, 1.0));
                    p.torso.y = 0.22 * s(0.55);
                    p.torso.x = 0.1 + 0.1 * out;
                }
                // Saltitos soltando los brazos.
                _ => {
                    let h = s(1.15).abs();
                    p.offset.y = 0.09 * h;
                    p.arms = [v(0.25 + 0.2 * s(4.6), 0.28, 0.45 + 0.25 * s(4.6)), v(0.25 - 0.2 * s(4.6), 0.28, 0.45 - 0.25 * s(4.6))];
                    p.head.z = 0.16 * s(0.575);
                }
            }
            p.ground();
        }
        Act::Tug(k) => return tug(k % TUGS, t),
        Act::Dust => {
            let r = 0.085 * s(2.0);
            p.put(0, v(0.03, 0.25 + r, 0.30), low, inward);
            p.put(1, v(-0.03, 0.25 - r, 0.30), low * v(-1.0, 1.0, 1.0), Vec3::X);
            p.head = v(0.1 + 0.08 * s(1.0), 0.0, 0.08 * s(0.5));
            p.torso = v(-0.03, 0.0, 0.05 * s(1.0));
            p.legs = [v(0.05, 0.14, 0.1), v(0.0, 0.12, 0.05)];
            p.ground();
        }
        Act::Proud => {
            p.waist(0);
            p.waist(1);
            p.torso = v(-0.1, 0.12 * s(0.22), 0.03 * s(0.45));
            p.head = v(0.12, 0.25 * s(0.35), 0.06 * s(0.45));
            p.legs = [v(0.06, 0.17, 0.1), v(-0.04, 0.15, 0.08)];
            p.squash = 1.0 + 0.01 * s(0.6);
            p.ground();
        }
        Act::Peek => {
            // Se inclina hacia la rueda y sigue los sectores con la cabeza, de derecha a izquierda.
            let bob = 0.05 * s(0.9);
            p.legs = [v(0.72 + bob, 0.2, 1.05), v(0.62 + bob, 0.2, 0.95)];
            p.torso = v(0.74 + 0.07 * s(0.45), 0.12 * s(0.4), 0.08 * s(0.7));
            let saw = (t * 1.3).fract();
            p.head = v(-0.16 + 0.05 * s(1.8), 0.45 - 0.9 * ease(0.0, 0.8, saw) + 0.9 * ease(0.86, 1.0, saw), 0.08 * s(0.7));
            p.knee(0);
            p.knee(1);
            p.ground();
        }
        Act::Cross => {
            // Encogido, con los puños a los lados de la cara.
            let k = s(5.5);
            p.legs = [v(0.28, -0.02, 0.55 + 0.04 * k), v(0.28, -0.02, 0.55 - 0.04 * k)];
            p.torso = v(0.16, 0.0, 0.09 * s(0.8));
            p.head = v(0.22 + 0.02 * k, 0.0, 0.10 * s(0.8));
            p.both(v(0.215, 0.44 + 0.015 * k, 0.21), v(0.7, -1.0, -0.1), v(-0.5, 0.0, 1.0));
            p.squash = 0.985 + 0.012 * s(1.6);
            p.ground();
        }
        Act::Cover => {
            let look = peeking(t);
            p.legs = [v(0.3, 0.03, 0.6), v(0.22, 0.03, 0.5)];
            p.torso = v(0.24 - 0.1 * look, 0.12 * s(0.35), 0.05 * s(0.7));
            p.head = v(0.40 - 0.3 * look, 0.22 * look, 0.16 * look);
            let at = p.face(v(0.07 + 0.075 * look, 0.255 - 0.10 * look, 0.24));
            p.both(at, v(1.0, -0.9, 0.0), v(-0.35, 0.1, -1.0));
            p.squash = 0.98 + 0.01 * s(4.0);
            p.ground();
        }
        Act::Nails => {
            let k = s(7.0);
            p.legs = [v(0.2 + 0.05 * k, 0.0, 0.45 + 0.08 * k), v(0.2 - 0.05 * k, 0.0, 0.45 - 0.08 * k)];
            p.torso = v(0.13, 0.14 * s(0.4), 0.0);
            p.head = v(0.05 + 0.02 * k, 0.32 * s(0.55), 0.0);
            let at = p.face(v(0.045, 0.045 + 0.012 * k, 0.26));
            p.both(at, v(0.6, -1.0, 0.0), v(-0.5, 0.2, -1.0));
            p.put(1, p.face(v(-0.045, 0.045 - 0.012 * k, 0.26)), v(-0.6, -1.0, 0.0), v(0.5, 0.2, -1.0));
            p.squash = 0.985 + 0.008 * k;
            p.ground();
        }
        Act::Plead => {
            // De puntillas y otra vez abajo, con las manos juntas.
            let k = 0.5 + 0.5 * s(1.15);
            p.legs = [v(0.45 - 0.35 * k, 0.08, 0.8 - 0.65 * k), v(0.40 - 0.35 * k, 0.08, 0.72 - 0.6 * k)];
            p.torso = v(0.28 - 0.25 * k, 0.0, 0.05 * s(0.6));
            p.head = v(-0.30 - 0.1 * k, 0.0, 0.10 * s(0.6));
            p.both(v(0.024, 0.30 + 0.07 * k, 0.29), v(0.8, -1.0, 0.0), inward);
            p.ground();
        }
        Act::Urge => {
            // Los brazos hacen la rueda, una mano detrás de otra, y el cuerpo empuja.
            p.torso = v(0.36 + 0.08 * s(2.0), 0.12 * s(1.0), -0.08);
            p.head = v(-0.24, 0.0, 0.08 * s(1.0));
            for (i, side) in [(0, 1.0), (1, -1.0f32)] {
                let a = (t * 2.0 + i as f32 * 0.5) * TAU;
                p.put(i, v(side * 0.15, 0.30 + 0.12 * a.sin(), 0.28 + 0.11 * a.cos()), v(side, -0.7, -0.4), v(-side, 0.0, 0.0));
            }
            let step = |k: f32| v(0.30 + 0.45 * k.max(0.0), 0.14, 0.45 + 0.75 * k.max(0.0));
            p.legs = [step(s(1.0)), step(-s(1.0))];
            p.ground();
        }
        Act::Punch => {
            // Puño arriba y tirón hacia abajo, con salto en el primero.
            let k = (t * 1.5).fract();
            let up = ease(0.0, 0.22, k) * (1.0 - ease(0.42, 0.62, k));
            p.offset.y = if t < 1.0 { 0.34 * (PI * (t / 0.62).clamp(0.0, 1.0)).sin() } else { 0.0 };
            p.put(1, v(-0.24, 0.24 + 0.52 * up, 0.24 - 0.10 * up), v(-0.6, -1.0, -0.4), v(0.6, 0.0, -0.8));
            p.put(0, v(0.24, 0.20, 0.22), v(0.5, -1.0, -0.6), inward);
            p.torso = v(0.22 - 0.32 * up, -0.22 + 0.3 * up, 0.0);
            p.head = v(-0.02 - 0.24 * up, 0.0, 0.08);
            p.legs = [v(0.45 - 0.2 * up, 0.12, 0.75 - 0.4 * up), v(0.2 + 0.55 * up, 0.12, 0.45 + 0.85 * up)];
            p.ground();
        }
        Act::Jackpot => {
            let mut stun = act(Act::Awe, t);
            stun.squash = 0.94;
            let u = t - 0.45;
            let f = 1.25;
            let h = (u.max(0.0) * f * PI).sin().abs();
            // Dos piruetas, una al principio y otra más adelante.
            let turns = ease(0.0, 0.8, u) + ease(3.2, 4.0, u);
            p.body.y = turns * TAU;
            p.offset.y = 0.50 * h;
            let side = (u * f * PI).sin().signum();
            p.arms = [v(0.1, 2.45 + 0.25 * h + 0.15 * s(4.0), 0.5 * (1.0 - h)), v(0.1, 2.45 + 0.25 * h - 0.15 * s(4.0), 0.5 * (1.0 - h))];
            let kick = |k: f32| v(0.40 * (1.0 - h) + 0.9 * h * k.max(0.0), 0.08 + 0.12 * h, 0.75 * (1.0 - h) + 1.5 * h * k.max(0.0) + 0.3 * h * (-k).max(0.0));
            p.legs = [kick(side), kick(-side)];
            p.head = v(-0.22, 0.0, 0.12 * side);
            p.torso = v(-0.05, 0.0, 0.10 * s(0.62));
            p.ground();
            return stun.lerp(&p, ease(0.35, 0.5, t));
        }
        Act::Clap => {
            let open = 0.5 + 0.5 * c(2.6);
            p.both(v(0.022 + 0.115 * open, 0.30 + 0.02 * open, 0.29), low, inward);
            p.torso = v(0.05, 0.10 * s(0.65), 0.05 * s(0.65));
            p.head = v(-0.06 + 0.05 * s(1.3), 0.0, 0.08 * s(0.65));
            let b = s(0.65).abs();
            p.legs = [v(0.10 + 0.12 * b, 0.10, 0.2 + 0.25 * b); 2];
            p.ground();
        }
        Act::Facepalm => {
            let on = ease(0.05, 0.3, t);
            p.torso = v(0.16 * on, 0.0, 0.03);
            p.head = v(0.42 * on, 0.20 * s(0.75) * on, 0.08);
            let at = p.face(v(-0.045, 0.235, 0.25));
            p.put(1, at, v(-0.9, -1.0, 0.0), v(0.4, 0.0, -1.0));
            p.waist(0);
            p.legs = [v(0.0, 0.08, 0.05), v(0.14, 0.10, 0.28)];
            p.ground();
        }
        Act::Collapse => {
            let shock = act(Act::Awe, t);
            // De rodillas, sentado sobre los talones.
            let mut knees = Pose { torso: v(-0.10, 0.0, 0.06 * s(0.5)), head: v(-0.45, 0.0, 0.10 * s(0.5)), legs: [v(0.30, 0.16, 1.80), v(0.26, 0.14, 1.76)], ..default() };
            // «¡Nooo!», con los brazos al cielo.
            knees.both(v(0.27, 0.70 + 0.02 * s(4.0), 0.12), v(1.0, -0.5, 0.0), v(0.0, 0.2, 1.0));
            knees.ground();
            // Y a aporrear el suelo.
            let mut floor = Pose { torso: v(0.72, 0.0, 0.0), head: v(0.10, 0.12 * s(0.6), 0.0), legs: [v(0.95, 0.20, 2.30), v(0.90, 0.18, 2.26)], ..default() };
            let hit = (s(1.7)).max(-0.35);
            floor.arms = [v(1.30, 0.12, 0.25), v(1.35 + 0.55 * hit, 0.12, 0.35 + 0.5 * hit.max(0.0))];
            floor.ground();
            return keys(t, &[(0.0, shock), (0.4, shock), (0.85, knees), (1.45, knees), (1.95, floor)]);
        }
        Act::Shrug => {
            let up = ease(0.1, 0.4, t) * (0.75 + 0.25 * s(0.5));
            p.both(v(0.30 + 0.09 * up, 0.12 + 0.14 * up, 0.22), v(0.15, -1.0, -0.5), v(0.1, 1.0, 0.2));
            p.head = v(0.04, 0.22 * s(0.5), 0.20 * up);
            p.torso = v(-0.05, 0.0, -0.04 * up);
            p.legs = [v(0.0, 0.10, 0.05), v(0.08, 0.10, 0.2)];
            p.ground();
        }
        Act::Laugh => {
            let (k, slow) = (s(3.4), 0.5 + 0.5 * s(0.42));
            p.torso = v(0.42 * slow - 0.16 + 0.05 * k, 0.0, 0.08 * s(0.42));
            p.head = v(-0.22 + 0.06 * k, 0.0, 0.10 * s(0.8));
            p.both(v(0.055, 0.10, 0.155), v(1.0, -0.2, -0.3), v(-0.2, 0.0, -1.0));
            p.legs = [v(0.18 + 0.22 * slow, 0.10, 0.3 + 0.35 * slow), v(0.14 + 0.2 * slow, 0.10, 0.25 + 0.35 * slow)];
            p.squash = 0.985 + 0.02 * k;
            p.ground();
        }
        Act::Guard => {
            // Bota sobre las puntas y suelta un directo de vez en cuando.
            let jab = |x: f32| ease(0.0, 0.12, x) * (1.0 - ease(0.16, 0.34, x));
            let u = (t / 1.7).fract() * 1.7;
            let (a, b) = (jab(u - 0.7), jab(u - 1.1));
            p.torso = v(0.18, 0.30 - 0.35 * a + 0.3 * b, 0.05 * s(1.2));
            p.head = v(-0.04, -0.25, 0.0);
            p.put(0, v(0.10, 0.40, 0.24 + 0.17 * a), v(0.6, -1.0, -0.2), v(-0.7, 0.0, -0.3));
            p.put(1, v(-0.10, 0.38, 0.22 + 0.17 * b), v(-0.6, -1.0, -0.2), v(0.7, 0.0, -0.3));
            p.offset.y = 0.05 * s(1.2).abs();
            p.legs = [v(0.38, 0.14, 0.5), v(-0.12, 0.16, 0.45)];
            p.ground();
        }
        Act::Folded => {
            p.put(0, v(-0.105, 0.185, 0.185), v(1.0, -0.6, 0.1), v(0.0, 0.0, -1.0));
            p.put(1, v(0.095, 0.225, 0.205), v(-1.0, -0.6, 0.1), v(0.0, 0.0, -1.0));
            p.torso = v(-0.07, 0.10, 0.0);
            p.head = v(-0.04 + 0.05 * s(0.4), 0.42 + 0.1 * s(0.2), 0.05);
            // Golpecitos con la punta del pie.
            p.legs = [v(0.0, 0.08, 0.0), v(0.20 + 0.07 * s(2.2).max(0.0), 0.12, 0.08)];
        }
        Act::Awe => {
            let k = s(5.0);
            p.torso = v(-0.12, 0.05 * s(0.6), 0.04 * s(0.7));
            p.head = v(-0.10, 0.10 * s(0.6), 0.07 * s(0.7));
            let at = p.face(v(0.20, 0.13, 0.15));
            p.both(at, v(1.0, -0.8, 0.2), v(-1.0, 0.0, -0.3));
            p.legs = [v(0.14 + 0.02 * k, 0.05, 0.32), v(0.14 - 0.02 * k, 0.05, 0.32)];
            p.squash = 1.01 + 0.008 * k;
            p.ground();
        }
        Act::Stomp => {
            // Pisotones de berrinche: la rodilla sube con los puños, aguanta arriba y baja de golpe.
            let beat = t.max(0.0) / 0.95;
            let q = beat.fract();
            let up = ease(0.0, 0.20, q) * (1.0 - ease(0.84, 0.92, q));
            let (leg, side) = if beat as i32 % 2 == 0 { (0, 1.0) } else { (1, -1.0) };
            p.legs = [v(0.02, 0.16, 0.12), v(0.02, 0.16, 0.12)];
            p.legs[leg] = v(0.02 + 1.38 * up, 0.16 + 0.26 * up, 0.12 + 1.50 * up);
            let shake = 0.025 * s(6.0) * up;
            p.both(v(0.27 + 0.08 * up, 0.14 + 0.54 * up + shake, 0.24 - 0.08 * up), v(1.0, -0.6, 0.0), v(-0.4, 0.0, 1.0));
            p.torso = v(0.24 - 0.26 * up, 0.0, -0.13 * side * up);
            p.head = v(0.20 - 0.10 * up, 0.24 * s(2.2) * up, 0.10 * side * up);
            p.ground();
        }
        Act::Dare => {
            let k = ease(0.05, 0.3, t);
            p.put(1, v(-0.15, 0.36 + 0.02 * s(2.4), 0.20 + 0.24 * k), v(-0.5, -1.0, 0.0), v(0.4, -1.0, 0.0));
            p.waist(0);
            p.torso = v(0.10, 0.28 * k, 0.0);
            p.head = v(0.05 + 0.04 * s(1.2), -0.16, 0.08);
            p.legs = [v(-0.10, 0.12, 0.1), v(0.32, 0.12, 0.45)];
            p.ground();
        }
    }
    p
}

/// Los cuatro tirones. Solo cuerpo y piernas: las manos las lleva `Reach` a lo que se mueve.
fn tug(k: u8, t: f32) -> Pose {
    let pose = |torso: Vec3, head: Vec3, a: Vec3, b: Vec3| {
        let mut p = Pose { torso, head, legs: [a, b], ..default() };
        p.ground();
        p
    };
    let arms = |mut p: Pose, a: Vec3, b: Vec3| {
        p.arms = [a, b];
        p
    };
    let stand = Pose::default();
    let mut p = match k {
        // De cara a lo que arrastra: se sienta, se echa atrás y sale dando traspiés.
        0 => keys(t, &[
            (0.0, stand),
            (0.42, pose(v(0.42, 0.0, 0.0), v(-0.25, 0.0, 0.0), v(0.55, 0.14, 0.85), v(0.35, 0.14, 0.75))),
            (1.0, pose(v(0.22, 0.0, 0.0), v(-0.12, 0.0, 0.0), v(1.20, 0.22, 1.60), v(0.80, 0.20, 1.50))),
            (1.45, pose(v(-0.48, 0.0, 0.05), v(0.22, 0.0, 0.0), v(0.95, 0.16, 0.60), v(0.40, 0.14, 0.65))),
            (2.0, pose(v(-0.70, 0.0, 0.0), v(0.30, 0.0, 0.0), v(0.80, 0.14, 0.25), v(0.10, 0.12, 0.85))),
            (2.25, arms(pose(v(-0.46, 0.0, 0.10), v(0.10, 0.0, 0.0), v(-0.35, 0.12, 0.55), v(0.60, 0.12, 0.40)), v(1.0, 1.5, 0.2), v(1.3, 1.2, 0.3))),
            (2.5, arms(pose(v(0.12, 0.0, -0.10), v(0.0, 0.0, 0.0), v(0.45, 0.14, 0.55), v(-0.30, 0.12, 0.45)), v(-0.4, 1.3, 0.3), v(0.9, 1.5, 0.3))),
            (2.75, arms(pose(v(0.22, 0.0, 0.05), v(-0.05, 0.0, 0.0), v(0.20, 0.16, 0.40), v(0.10, 0.16, 0.45)), v(0.5, 0.9, 0.5), v(-0.2, 1.0, 0.4))),
            (3.0, stand),
        ]),
        // Empuja con el hombro por delante y casi se cae al soltar.
        1 => keys(t, &[
            (0.0, stand),
            (0.42, pose(v(0.36, 0.0, 0.0), v(-0.22, 0.0, 0.0), v(0.55, 0.06, 0.75), v(-0.30, 0.08, 0.35))),
            (1.0, pose(v(-0.14, 0.0, 0.0), v(0.12, 0.0, 0.0), v(0.72, 0.08, 0.55), v(0.35, 0.10, 1.35))),
            (1.35, pose(v(0.62, 0.0, 0.0), v(-0.42, 0.0, 0.0), v(0.55, 0.06, 0.80), v(-0.55, 0.06, 0.40))),
            (2.0, pose(v(0.74, 0.0, 0.0), v(-0.50, 0.0, 0.0), v(0.70, 0.06, 0.60), v(-0.75, 0.06, 0.25))),
            (2.25, arms(pose(v(0.92, 0.0, 0.0), v(-0.40, 0.0, 0.0), v(-0.50, 0.08, 0.25), v(0.95, 0.10, 0.75)), v(1.9, 0.3, 0.1), v(1.7, 0.4, 0.1))),
            (2.5, arms(pose(v(0.30, 0.0, 0.12), v(-0.10, 0.0, 0.0), v(0.55, 0.12, 0.70), v(-0.20, 0.12, 0.35)), v(0.4, 1.5, 0.2), v(-0.5, 1.3, 0.3))),
            (2.75, arms(pose(v(-0.10, 0.0, -0.08), v(0.05, 0.0, 0.0), v(0.10, 0.14, 0.25), v(0.18, 0.14, 0.40)), v(-0.3, 0.9, 0.4), v(0.5, 1.0, 0.4))),
            (3.0, stand),
        ]),
        // De frente: se enrosca, suelta el latigazo y acaba en pirueta.
        2 => {
            let spun = Pose { body: v(0.0, -TAU, 0.0), ..stand };
            let mid = arms(pose(v(0.05, -0.5, 0.0), v(0.0, -0.4, 0.0), v(0.10, 0.10, 0.30), v(0.60, 0.10, 1.20)), v(0.0, 1.45, 0.2), v(0.0, 1.45, 0.2));
            let end = arms(pose(v(-0.12, 0.0, 0.0), v(-0.12, 0.0, 0.0), v(0.10, 0.18, 0.10), v(0.0, 0.18, 0.10)), v(0.0, 2.2, 0.15), v(0.0, 2.2, 0.15));
            keys(t, &[
                (0.0, stand),
                (0.42, pose(v(0.22, 0.60, -0.10), v(-0.10, 0.15, 0.0), v(0.35, 0.25, 0.70), v(0.20, 0.22, 0.45))),
                (1.0, pose(v(0.32, 1.00, -0.24), v(-0.05, -0.35, 0.10), v(0.45, 0.42, 1.05), v(0.10, 0.38, 0.20))),
                (1.5, pose(v(0.30, 0.05, 0.0), v(-0.12, 0.0, 0.0), v(0.40, 0.34, 0.75), v(0.40, 0.34, 0.75))),
                (2.0, pose(v(0.22, -0.95, 0.24), v(-0.05, 0.30, 0.0), v(0.10, 0.44, 0.15), v(0.50, 0.38, 1.05))),
                (2.35, Pose { body: v(0.0, -PI, 0.0), offset: Vec3::Y * 0.22, ..mid }),
                (2.68, Pose { body: spun.body, ..end }),
                (2.85, Pose { body: spun.body, ..end }),
                (3.0, spun),
            ])
        }
        // Remolca de espaldas a lo que mueve, con el cuerpo casi tumbado.
        _ => keys(t, &[
            (0.0, stand),
            (0.42, pose(v(0.16, 0.0, 0.0), v(0.0, 0.35, 0.0), v(0.30, 0.10, 0.40), v(-0.10, 0.10, 0.30))),
            (1.0, pose(v(-0.02, 0.0, 0.0), v(0.10, 0.0, 0.0), v(0.55, 0.12, 0.95), v(0.35, 0.12, 0.95))),
            (1.4, pose(v(0.72, 0.0, 0.0), v(-0.42, 0.0, 0.0), v(0.75, 0.08, 0.95), v(-0.50, 0.08, 0.20))),
            (2.0, pose(v(0.88, 0.0, 0.0), v(-0.50, 0.0, 0.0), v(-0.60, 0.08, 0.20), v(0.85, 0.08, 0.90))),
            (2.25, arms(pose(v(0.80, 0.0, 0.0), v(-0.35, 0.0, 0.0), v(0.85, 0.10, 0.80), v(-0.50, 0.08, 0.30)), v(0.9, 0.9, 0.3), v(0.5, 1.1, 0.3))),
            (2.5, arms(pose(v(0.35, 0.0, 0.10), v(-0.10, 0.0, 0.0), v(-0.20, 0.12, 0.35), v(0.50, 0.12, 0.60)), v(-0.5, 1.2, 0.3), v(1.0, 1.2, 0.3))),
            (2.75, arms(pose(v(-0.08, 0.0, -0.06), v(0.05, 0.0, 0.0), v(0.15, 0.14, 0.30), v(0.05, 0.14, 0.25)), v(0.5, 0.8, 0.5), v(-0.2, 0.8, 0.5))),
            (3.0, stand),
        ]),
    };
    // Pasos: cortos y deprisa mientras tira, y alguno más al írsele el cuerpo.
    if k != 2 {
        let on = ease(1.05, 1.35, t) * (1.0 - ease(2.0, 2.3, t));
        let back = if k == 0 { -1.0 } else { 1.0 };
        let drop = p.drop;
        stride(&mut p, back * (t - 1.0) * 2.2, 0.42 * on);
        p.ground();
        p.drop = drop + (p.drop - drop) * on;
    }
    p
}

/// Dónde acaban las palmas al hacer un gesto sujetando algo, en coordenadas del avatar.
#[cfg(test)]
pub fn palms(a: Act, t: f32, reach: &super::ik::Reach, girl: bool, scale: f32) -> [Vec3; 2] {
    let b = super::rig::Bones::new(girl);
    let shoulders = [0, 1].map(|i| b.local(super::rig::ARM + i).translation);
    let mut p = act(a, t);
    super::ik::settle(&mut p, reach, shoulders, scale);
    super::ik::palms(&p, shoulders, scale)
}

#[cfg(test)]
mod tests {
    use super::super::build::{HIP, UPPER_ARM};
    use super::super::ik::{self, FOREARM, Reach};
    use super::super::rig::{ARM, Bones};
    use super::*;

    #[test]
    fn every_act_keeps_its_feet_on_the_floor() {
        for a in ALL {
            for i in 0..160 {
                let p = act(a, i as f32 * 0.05);
                assert!(p.squash > 0.9 && p.squash < 1.1, "{a:?}");
                assert!(p.offset.is_finite() && p.offset.y > -1e-4 && p.torso.is_finite());
                assert!((-0.03..0.62).contains(&p.drop), "{a:?} en {i}: baja {}", p.drop);
            }
        }
    }

    /// Las manos que van a la cara, a la cadera o a las rodillas llegan de verdad.
    #[test]
    fn hands_on_the_body_are_within_reach() {
        for girl in [false, true] {
            let b = Bones::new(girl);
            let shoulders = [b.local(ARM).translation, b.local(ARM + 1).translation];
            for a in ALL.into_iter().filter(|a| !matches!(a, Act::Tug(_))) {
                for i in 0..80 {
                    let p = act(a, i as f32 * 0.05);
                    for (k, s) in shoulders.into_iter().enumerate().filter(|x| p.hands[x.0].weight() > 0.99) {
                        let far = p.hands[k].spot().distance(s);
                        assert!(far < UPPER_ARM + FOREARM + 0.012, "{a:?} en {i}: la mano {k} queda a {far}");
                    }
                }
            }
        }
    }

    /// Con cualquier altura, un agarre a mano se toca; si está lejos, el cuerpo se acerca.
    #[test]
    fn what_is_held_is_touched() {
        for girl in [false, true] {
            let b = Bones::new(girl);
            let shoulders = [b.local(ARM).translation, b.local(ARM + 1).translation];
            for scale in [0.84, 1.0, 1.16] {
                for k in 0..TUGS {
                    for i in 9..=40 {
                        let mut p = act(Act::Tug(k), i as f32 * 0.05);
                        let ball = v(0.1, HIP + 0.05, if k == 3 { -0.6 } else { 0.8 });
                        let held = [ball + Vec3::X * 0.1, ball - Vec3::X * 0.1];
                        ik::settle(&mut p, &Reach(held.map(|h| Grasp::new(h, Vec3::NEG_Y, Vec3::ZERO, 1.0))), shoulders, scale);
                        for (h, at) in held.into_iter().zip(ik::palms(&p, shoulders, scale)) {
                            assert!(h.distance(at) < 0.03, "tirón {k}, {i}, talla {scale}: {h} y {at}");
                        }
                    }
                }
            }
        }
    }
}
