//! Animación procedural: cada gesto es una función `tiempo -> Pose` y las poses se
//! mezclan de forma continua, así cualquier transición es suave.

use std::f32::consts::{PI, TAU};

use bevy::prelude::*;

use super::build::{HIP, THIGH};
use super::drama::{self, Act};
use super::face::Blink;
use super::ik::{self, Grasp, Reach};
use super::rig::*;
use crate::surface::Surface;

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum Anim {
    #[default]
    Idle,
    Run,
    /// En el aire, brazos arriba.
    Jump,
    /// Encogido, cayendo en bomba.
    Slam,
    Wave,
    Cheer,
    /// Saltitos de alegría sin parar.
    Party,
    Sad,
    /// Volando por los aires.
    Tumble,
    /// Aplastado por algo pesado.
    Squashed,
    /// Mira hacia arriba con las manos en alto.
    LookUp,
    Think,
    /// Brazos abiertos para darse la mano.
    HoldHands,
    /// Señala hacia un lado, como un presentador.
    Present,
    /// Cuchillo arriba y abajo.
    Chop,
    /// Mece algo que tiene delante.
    Rock,
    /// Lleva una torre de cosas en brazos.
    Carry,
    /// Trepa mano sobre mano.
    Climb,
    /// Resbala agarrado.
    Slip,
    /// Bombea a dos manos.
    Pump,
    /// Sentado, con las manos al frente.
    Sit,
    /// Calambrazo.
    Shock,
    /// Colgado de las manos.
    Hang,
    /// Apunta con los brazos al frente.
    Aim,
    /// Mira a otro sitio, sin hacer caso.
    Distracted,
    /// Encogido de miedo, con las manos en la cabeza.
    Fright,
    /// Se sacude el agua de encima.
    Shiver,
    /// Nada como puede, con la cabeza fuera.
    Swim,
    /// Las cuatro poses de Simón: una por color.
    Strike(u8),
    /// Señala: arriba, abajo, a la izquierda o a la derecha de la pantalla.
    Point(u8),
    /// Gira la cabeza en esas mismas direcciones.
    Glance(u8),
    /// Gestos de teatro: tirones, tensión y reacciones (`drama`).
    Act(Act),
    /// En guardia, como en el sumo: piernas abiertas y brazos por delante.
    Sumo,
    /// Anda balanceándose, con los brazos abiertos.
    Waddle,
    /// Embiste con las palmas por delante.
    Ram,
    /// Pierde el equilibrio y hace molinillos con los brazos.
    Teeter,
    /// Plato con pie en alto, a dos manos; con `true`, corriendo a pasitos.
    Tray(bool),
    /// Lanza algo por encima del hombro.
    Toss,
    /// Aplaude a la altura del pecho.
    Applaud,
    /// «¡Mecachis, por qué poco!»: dice que no con la cabeza y abre las manos.
    Drat,
    /// Con el alma en vilo: las manos juntas ante la boca, sin parar quieto.
    Nervous,
    /// «¡Toma!»: puño cerrado y tirón del codo.
    Fist,
    /// Huye despavorido, con los brazos en alto y mirando atrás.
    Panic,
    /// Sin aliento, con las manos en las rodillas.
    Pant,
    /// Tirón de cuerda: se estira, clava los talones y se echa atrás. Cada tirón, con `again`.
    Heave,
    /// Aguanta la cuerda con todo el peso, temblando.
    Brace,
    /// Agarrado a la cuerda, ondea al viento como un trapo.
    Kite,
    /// Tira hacia delante, con las cuerdas por encima de los hombros.
    Tow,
    /// Lo mismo, aguantando de rodillas casi.
    Dig,
}

#[derive(Component)]
pub struct AvatarParts {
    /// Los huesos, en el orden de `rig`.
    pub joints: [Entity; BONES],
    /// Lleva falda: el vuelo se mueve y los brazos se separan un poco.
    pub skirt: bool,
    pub face: Face,
    pub scale: f32,
}

/// Cabeza pintada: parpadear es cambiar de cara.
pub struct Face {
    pub skull: Entity,
    pub blink: Blink,
    pub open: bool,
    /// Cara de susto: solo la llevan quienes tienen de qué asustarse. Se pone sola en `Fright`
    /// y en `Panic`.
    pub scared: Option<Handle<Surface>>,
    pub fear: bool,
}

#[derive(Component)]
pub struct AvatarAnim {
    anim: Anim,
    t: f32,
    pub speed: f32,
    clock: f32,
    pose: Option<Pose>,
    /// Ojos abiertos o cerrados a la fuerza; sin nada, parpadea solo.
    pub eyes: Option<bool>,
    /// Postura a medida: mientras la haya, manda sobre el gesto.
    pub custom: Option<Pose>,
}

impl Default for AvatarAnim {
    fn default() -> Self {
        Self { anim: Anim::Idle, t: 0.0, speed: 1.0, clock: 0.0, pose: None, eyes: None, custom: None }
    }
}

impl AvatarAnim {
    pub fn new(anim: Anim, phase: f32) -> Self {
        Self { anim, t: phase, clock: phase * 3.7, ..default() }
    }

    /// Cambia de gesto; repetir el actual no lo reinicia.
    pub fn play(&mut self, anim: Anim) {
        if self.anim != anim {
            self.anim = anim;
            self.t = 0.0;
        }
    }

    /// El gesto de ahora.
    pub fn now(&self) -> Anim {
        self.anim
    }

    /// Pone un gesto justo en su instante `t`: para lo que va a la par de algo de la escena.
    pub fn play_at(&mut self, anim: Anim, t: f32) {
        (self.anim, self.t) = (anim, t);
    }

    /// Lo mismo, desde el principio aunque ya lo estuviera haciendo.
    pub fn again(&mut self, anim: Anim) {
        self.anim = anim;
        self.t = 0.0;
    }
}

/// Colocación del cuerpo entero.
#[derive(Clone, Copy, Debug)]
pub struct Pose {
    pub offset: Vec3,
    pub body: Vec3,
    pub torso: Vec3,
    pub head: Vec3,
    /// (balanceo hacia delante, elevación lateral, flexión de codo o rodilla).
    pub arms: [Vec3; 2],
    pub legs: [Vec3; 2],
    pub squash: f32,
    /// Lo que baja la cadera, en medidas del cuerpo; lo calcula `ground`.
    pub drop: f32,
    /// Manos llevadas a un punto del espacio del torso, por encima de `arms`.
    pub hands: [Grasp; 2],
}

impl Default for Pose {
    fn default() -> Self {
        Self {
            offset: Vec3::ZERO,
            body: Vec3::ZERO,
            torso: Vec3::ZERO,
            head: Vec3::ZERO,
            arms: [Vec3::new(0.02, 0.13, 0.2); 2],
            legs: [Vec3::new(0.0, 0.03, 0.0); 2],
            squash: 1.0,
            drop: 0.0,
            hands: [Grasp::default(); 2],
        }
    }
}

fn euler(v: Vec3) -> Quat {
    Quat::from_euler(EulerRot::YXZ, v.y, v.x, v.z)
}

/// Giro de un brazo o una pierna en su articulación; `side` es 1 en el de `+X` y −1 en el otro.
pub(super) fn limb(v: Vec3, side: f32) -> Quat {
    Quat::from_rotation_z(side * v.y) * Quat::from_rotation_x(-v.x)
}

impl Pose {
    pub fn torso_turn(&self) -> Quat {
        euler(self.torso)
    }

    /// Baja o sube la cadera hasta que lo más bajo (suelas o rodillas) toca justo el suelo.
    pub fn ground(&mut self) {
        let low = [(0, 1.0), (1, -1.0)].into_iter().map(|(i, side)| {
            let l = self.legs[i];
            let (thigh, shin) = (limb(l, side), Quat::from_rotation_x(l.z));
            let foot = |z: f32| (thigh * (Vec3::NEG_Y * THIGH + shin * Vec3::new(0.0, THIGH - HIP, z))).y;
            foot(-0.05).min(foot(0.12)).min((thigh * Vec3::NEG_Y * THIGH).y - 0.055)
        });
        self.drop = HIP + low.fold(0.0, f32::min);
    }

    /// Colocación del cuerpo: conserva el volumen al estirar o aplastar y gira sobre la cadera.
    pub fn stand(&self, scale: f32) -> Transform {
        let wide = 1.0 / self.squash.max(0.15).sqrt();
        let q = euler(self.body);
        let pivot = Vec3::Y * HIP * scale * self.squash;
        Transform { translation: self.offset - Vec3::Y * self.drop * scale + pivot - q * pivot, rotation: q, scale: Vec3::new(wide, self.squash, wide) * scale }
    }

    pub fn lerp(&self, o: &Pose, k: f32) -> Pose {
        Pose {
            offset: self.offset.lerp(o.offset, k),
            body: self.body.lerp(o.body, k),
            torso: self.torso.lerp(o.torso, k),
            head: self.head.lerp(o.head, k),
            arms: [0, 1].map(|i| self.arms[i].lerp(o.arms[i], k)),
            legs: [0, 1].map(|i| self.legs[i].lerp(o.legs[i], k)),
            squash: self.squash + (o.squash - self.squash) * k,
            drop: self.drop + (o.drop - self.drop) * k,
            hands: [0, 1].map(|i| self.hands[i].lerp(&o.hands[i], k)),
        }
    }
}

pub(super) fn pose(anim: Anim, t: f32) -> Pose {
    let mut p = Pose::default();
    let s = |f: f32| (t * f * TAU).sin();
    let v = Vec3::new;
    match anim {
        Anim::Act(a) => return drama::act(a, t),
        Anim::Idle => {
            // Respira y cambia el peso de una pierna a otra.
            p.squash = 1.0 + 0.007 * s(0.45);
            p.torso = v(0.0, 0.05 * s(0.13), 0.025 * s(0.22));
            p.head = v(0.03 * s(0.3), 0.2 * s(0.11), 0.04 * s(0.22));
            p.arms = [v(0.05 * s(0.45), 0.13 + 0.02 * s(0.45), 0.22), v(-0.04 * s(0.4), 0.13 + 0.02 * s(0.45), 0.26)];
        }
        Anim::Run => {
            let (w, c) = (s(2.2), (t * 2.2 * TAU).cos());
            p.offset.y = 0.1 * c.abs();
            p.torso = v(0.24, 0.14 * w, 0.03 * c);
            p.head = v(-0.14, -0.1 * w, 0.0);
            // La rodilla se dobla al llevar la pierna hacia delante.
            let knee = |c: f32| 0.1 + 1.5 * c.max(0.0);
            p.legs = [v(w * 0.85, 0.0, knee(c)), v(-w * 0.85, 0.0, knee(-c))];
            p.arms = [v(-w, 0.12, 1.45 - 0.25 * w), v(w, 0.12, 1.45 + 0.25 * w)];
        }
        Anim::Jump => {
            p.arms = [v(0.25, 2.55 + 0.15 * s(3.0), 0.25); 2];
            p.legs = [v(0.75, 0.12, 1.15), v(-0.15, 0.1, 0.75)];
            p.head.x = -0.15;
            p.squash = 1.03;
        }
        Anim::Slam => {
            p.offset.y = 0.06;
            p.legs = [v(1.75, 0.22, 2.0); 2];
            p.arms = [v(1.15, 0.3, 1.5); 2];
            p.torso.x = 0.45;
            p.squash = 0.96;
        }
        Anim::Wave => {
            p.squash = 1.0 + 0.007 * s(0.5);
            p.arms[0] = v(0.12, 2.35, 0.35 + 0.1 * s(1.6));
            p.arms[0].y += 0.3 * s(1.6);
            p.head = v(0.0, 0.08, -0.1);
            p.torso.z = -0.05;
        }
        Anim::Cheer | Anim::Party => {
            let f = if anim == Anim::Party { 1.7 } else { 1.3 };
            let h = (t * f * PI).sin().abs();
            p.offset.y = 0.34 * h;
            p.squash = 0.96 + 0.06 * h;
            let side = (t * f * PI).sin().signum();
            p.arms = [v(0.15, 2.35 + 0.4 * h, 0.7 * (1.0 - h)); 2];
            let kick = |k: f32| v(0.35 * (1.0 - h) + 0.5 * h * k.max(0.0), 0.06 + 0.08 * h, 0.7 * (1.0 - h) + 1.0 * h * k.max(0.0));
            p.legs = [kick(side), kick(-side)];
            p.offset.y += 0.02 * h - 0.075 * (1.0 - h) + 0.075;
            p.head = v(-0.15, 0.0, 0.1 * side);
            if anim == Anim::Party {
                p.torso.z = 0.12 * s(0.85);
            }
        }
        Anim::Sad => {
            p.head = v(0.5, 0.12 * s(0.35), 0.0);
            p.torso.x = 0.26;
            p.arms = [v(0.32, 0.03, 0.1); 2];
            p.legs = [v(0.06, 0.03, 0.12); 2];
            p.squash = 0.98;
        }
        Anim::Tumble => {
            p.offset.y = 0.2;
            p.body = v(-t * 7.0, 0.0, t * 2.5);
            p.arms = [v(0.5 * s(2.5), 1.9, 0.5), v(-0.5 * s(2.5), 1.9, 0.5)];
            p.legs = [v(0.6 * s(2.0), 0.4, 0.8), v(-0.6 * s(2.0), 0.4, 0.8)];
        }
        Anim::Squashed => {
            p.squash = 0.24 + 0.02 * s(1.2);
            p.arms = [v(0.0, 1.45 + 0.1 * s(1.5), 0.0); 2];
            p.legs = [v(0.0, 0.7, 0.0); 2];
            p.head.z = 0.08 * s(0.8);
        }
        Anim::LookUp => {
            p.head = v(-0.5, 0.05 * s(0.6), 0.0);
            p.arms = [v(0.5, 2.3 + 0.12 * s(2.2), 0.45), v(0.5, 2.3 - 0.12 * s(2.2), 0.45)];
            p.legs = [v(0.16, 0.12, 0.3); 2];
            p.squash = 0.985 + 0.01 * s(2.2);
        }
        Anim::Think => {
            // Mano en la barbilla y el otro brazo cruzado.
            p.arms = [v(0.75, -0.12, 2.25), v(0.55, -0.2, 1.45)];
            p.head = v(0.02, 0.12 * s(0.25), 0.14);
            p.torso.z = 0.04 * s(0.25);
            p.legs[1] = v(0.08, 0.06, 0.12);
        }
        Anim::HoldHands => {
            let b = (t * 1.1 * PI).sin().abs();
            p.offset.y = 0.05 * b;
            p.arms = [v(0.0, 0.8 + 0.12 * s(0.55), 0.1); 2];
            p.head.z = 0.1 * s(0.55);
            p.squash = 0.99 + 0.015 * b;
        }
        Anim::Present => {
            p.arms = [v(0.4, 1.6 + 0.08 * s(0.6), 0.25), v(0.35, 0.4, 1.3)];
            p.torso.y = 0.18;
            p.head = v(0.05 * s(0.5), 0.15, 0.08 * s(0.3));
            p.squash = 1.0 + 0.007 * s(0.5);
        }
        Anim::Chop => {
            let k = s(2.6);
            p.arms = [v(1.15 + 0.55 * k, 0.0, 0.75 - 0.35 * k), v(0.85, -0.12, 0.95)];
            p.torso = v(0.16 - 0.05 * k, -0.06, 0.0);
            p.head = v(0.28, 0.0, 0.03 * s(1.3));
        }
        Anim::Rock => {
            let k = s(0.8);
            p.arms = [v(0.95 + 0.12 * k, 0.05, 0.5), v(0.95 + 0.12 * k, 0.05, 0.5)];
            p.torso = v(0.2, 0.0, 0.1 * k);
            p.head = v(0.3, 0.0, 0.12 * k);
        }
        Anim::Carry => {
            p.arms = [v(0.62, 0.06, 1.05); 2];
            p.torso.x = -0.09;
            p.head = v(-0.32, 0.05 * s(0.7), 0.0);
            p.legs = [v(0.14 + 0.05 * s(1.1), 0.08, 0.26), v(-0.06 - 0.05 * s(1.1), 0.08, 0.2)];
            p.squash = 0.985 + 0.008 * s(1.7);
        }
        Anim::Climb => {
            let k = s(1.5);
            p.arms = [v(2.35 + 0.4 * k, 0.1, 0.55 - 0.4 * k), v(2.35 - 0.4 * k, 0.1, 0.55 + 0.4 * k)];
            p.legs = [v(0.9 - 0.45 * k, 0.28, 1.5 - 0.5 * k), v(0.9 + 0.45 * k, 0.28, 1.5 + 0.5 * k)];
            p.head = v(-0.45, 0.1 * k, 0.0);
            p.torso.z = 0.07 * k;
        }
        Anim::Slip => {
            p.arms = [v(2.5, 0.25, 0.2 + 0.2 * s(5.0)), v(2.3, 0.25, 0.2 - 0.2 * s(5.0))];
            p.legs = [v(0.5 * s(4.0), 0.5, 0.5), v(-0.5 * s(4.0), 0.5, 0.5)];
            p.head = v(0.35, 0.3 * s(4.0), 0.0);
        }
        Anim::Pump => {
            // De brazos altos a doblarse sobre la bomba.
            let k = 0.5 + 0.5 * s(2.4);
            p.arms = [v(0.55 + 0.75 * k, -0.06, 0.35 + 0.75 * k); 2];
            p.torso.x = 0.5 - 0.38 * k;
            p.head.x = -0.2 + 0.15 * k;
            p.legs = [v(0.12, 0.13, 0.25 * (1.0 - k)); 2];
            p.squash = 0.95 + 0.05 * k;
        }
        Anim::Sit => {
            p.legs = [v(1.45, 0.14, 1.15); 2];
            p.arms = [v(0.85, 0.05, 0.5); 2];
            p.torso.x = -0.05 + 0.02 * s(0.6);
        }
        Anim::Shock => {
            p.arms = [v(0.2 + 0.25 * s(9.0), 1.5 + 0.25 * s(11.0), 0.4), v(0.2 - 0.25 * s(9.0), 1.5 - 0.25 * s(11.0), 0.4)];
            p.legs = [v(0.2 * s(10.0), 0.4, 0.3), v(-0.2 * s(10.0), 0.4, 0.3)];
            p.head = v(-0.2, 0.3 * s(12.0), 0.15 * s(9.0));
            p.offset.y = 0.12 + 0.05 * s(13.0);
            p.squash = 1.04 + 0.04 * s(14.0);
        }
        Anim::Hang => {
            p.arms = [v(0.1, 2.75, 0.15); 2];
            p.legs = [v(0.22 * s(0.9), 0.06, 0.35), v(-0.22 * s(0.9), 0.06, 0.25)];
            p.head = v(0.1, 0.15 * s(0.4), 0.0);
        }
        Anim::Fright => {
            let k = s(6.5);
            p.arms = [v(0.55 + 0.05 * k, 2.35, 1.75), v(0.55 - 0.05 * k, 2.35, 1.75)];
            p.legs = [v(0.55 + 0.05 * k, 0.12, 1.0), v(0.5 - 0.05 * k, 0.12, 0.95)];
            p.offset = v(0.018 * k, -0.17, 0.0);
            p.torso = v(0.36, 0.05 * k, 0.0);
            p.head = v(-0.12, 0.1 * s(5.0), 0.0);
            p.squash = 0.94;
        }
        Anim::Panic => {
            // Zancadas largas, manos al cielo agitándose y la cabeza, que se vuelve a mirar.
            let (w, c) = (s(2.9), (t * 2.9 * TAU).cos());
            p.offset.y = 0.13 * c.abs();
            p.torso = v(0.1 + 0.05 * c, 0.2 * w, 0.06 * c);
            p.head = v(-0.1, 0.75 * (s(0.55) * 1.6).clamp(-1.0, 1.0), 0.08 * w);
            let knee = |c: f32| 0.15 + 1.7 * c.max(0.0);
            p.legs = [v(w * 1.0, 0.04, knee(c)), v(-w * 1.0, 0.04, knee(-c))];
            p.arms = [v(0.25 + 0.35 * s(3.7), 2.45 + 0.22 * s(4.3), 0.55), v(0.25 - 0.35 * s(3.7), 2.45 + 0.22 * s(4.1), 0.55)];
        }
        Anim::Pant => {
            // El pecho sube y baja a toda prisa.
            let k = s(1.7);
            p.torso = v(0.72 - 0.07 * k, 0.0, 0.0);
            p.head = v(-0.38 + 0.09 * k, 0.08 * s(0.4), 0.0);
            p.arms = [v(1.0, 0.16, 0.35 + 0.06 * k); 2];
            p.legs = [v(0.42, 0.14, 0.72); 2];
            p.offset = v(0.0, 0.0, -0.05);
            p.squash = 0.97 + 0.02 * k;
        }
        Anim::Shiver => {
            let (k, q) = (s(4.6), s(4.6 + 0.25));
            p.torso = v(0.2, 0.5 * k, 0.0);
            p.head = v(0.12, 0.65 * q, 0.12 * k);
            p.arms = [v(0.15, 0.75 + 0.28 * k, 0.35), v(0.15, 0.75 - 0.28 * k, 0.35)];
            p.legs = [v(0.2, 0.12, 0.4), v(0.12, 0.12, 0.3)];
            p.squash = 0.97 + 0.02 * k;
        }
        Anim::Swim => {
            let k = s(1.7);
            p.body.x = 0.5;
            p.arms = [v(1.5 + 1.3 * k, 0.35, 0.4), v(1.5 - 1.3 * k, 0.35, 0.4)];
            p.legs = [v(0.5 * s(3.0), 0.12, 0.4), v(-0.5 * s(3.0), 0.12, 0.4)];
            p.head.x = -0.55;
        }
        Anim::Aim => {
            p.arms = [v(1.45, -0.1, 0.1), v(1.35, -0.3, 0.45)];
            p.torso.y = -0.12;
            p.head = v(0.03, 0.1, 0.06 + 0.02 * s(0.5));
            p.legs = [v(0.12, 0.1, 0.1), v(-0.16, 0.1, 0.1)];
        }
        Anim::Distracted => {
            p.head = v(-0.12 + 0.1 * s(0.3), 1.1, 0.12 * s(0.4));
            p.torso = v(0.0, 0.45, 0.04);
            p.arms = [v(0.1, 0.13, 0.3), v(0.5, 0.1, 1.9)];
        }
        Anim::Point(k) => {
            let b = 0.04 * s(3.0);
            p.arms = [v(0.15, 0.35, 0.9); 2];
            match k {
                0 => p.arms[0] = v(2.95 + b, 0.12, 0.0),
                1 => p.arms[0] = v(0.62 + b, 0.14, 0.0),
                2 => p.arms[1] = v(0.0, 1.55 + b, 0.0),
                _ => p.arms[0] = v(0.0, 1.55 + b, 0.0),
            }
            p.torso.z = [0.0, 0.0, 0.12, -0.12][k.min(3) as usize];
        }
        Anim::Heave | Anim::Tow => {
            // Coge cuerda, tirón seco y vuelta despacio a la guardia.
            let reach = (1.0 - t / 0.1).clamp(0.0, 1.0);
            let k = if t < 0.1 { 0.0 } else if t < 0.2 { (t - 0.1) / 0.1 } else { (1.0 - (t - 0.3) / 0.35).clamp(0.0, 1.0) };
            let k = k * k * (3.0 - 2.0 * k);
            let sway = 0.03 * s(0.7);
            if anim == Anim::Heave {
                p.body.x = -0.16 - 0.36 * k + 0.12 * reach + sway;
                p.torso = v(0.1 - 0.16 * k, 0.12 * k, 0.0);
                p.head = v(0.05 + 0.12 * k, 0.0, 0.06 * k);
                p.arms = [v(1.75 - 0.45 * k, -0.16, 0.35 + 1.0 * k), v(1.45 - 0.3 * k, -0.2, 0.6 + 0.9 * k)];
                p.legs = [v(0.26 - 0.08 * k, 0.1, 0.1), v(-0.2 + 0.4 * k, 0.12, 0.25 + 0.95 * k)];
            } else {
                p.body.x = 0.16 + 0.34 * k - 0.1 * reach + sway;
                p.torso.x = 0.1 + 0.2 * k;
                p.head = v(-0.2 - 0.3 * k, 0.0, 0.0);
                p.arms = [v(0.95 + 0.2 * k, 0.12, 2.1 - 0.5 * k); 2];
                p.legs = [v(0.5 + 0.5 * k, 0.08, 0.5 + 0.35 * k), v(-0.35 - 0.05 * k, 0.08, 0.15)];
            }
            p.squash = 1.0 - 0.03 * k;
            plant(&mut p);
        }
        Anim::Brace | Anim::Dig => {
            let b = 0.02 * s(8.5);
            if anim == Anim::Brace {
                p.body.x = -0.58 + b;
                p.torso = v(0.12, 0.0, 0.03 * s(1.1));
                p.head = v(0.32 + b, 0.12 * s(0.8), 0.0);
                p.arms = [v(1.72 + b, -0.16, 0.12), v(1.6 - b, -0.2, 0.25)];
                p.legs = [v(0.12, 0.14, 0.05), v(0.2, 0.16, 1.25)];
            } else {
                p.body.x = 0.5 + b;
                p.torso = v(0.25, 0.0, 0.03 * s(1.1));
                p.head = v(-0.5, 0.1 * s(0.8), 0.0);
                p.arms = [v(0.9 + b, 0.12, 2.15), v(0.9 - b, 0.12, 2.15)];
                p.legs = [v(1.12, 0.12, 1.05), v(-0.4, 0.1, 0.12)];
            }
            p.squash = 0.96;
            plant(&mut p);
        }
        Anim::Kite => {
            p.body = v(1.15 + 0.14 * s(1.9), 0.12 * s(1.3), 0.12 * s(2.3));
            p.arms = [v(2.75, 0.02, 0.15), v(2.65, 0.02, 0.3)];
            p.legs = [v(-0.25 + 0.55 * s(3.4), 0.16, 0.55 + 0.4 * s(3.4)), v(-0.25 - 0.55 * s(3.4), 0.16, 0.55 - 0.4 * s(3.4))];
            p.head = v(-0.55, 0.3 * s(2.6), 0.0);
        }
        Anim::Glance(k) => {
            p.arms = [v(0.1, 0.28, 0.35); 2];
            p.head = [v(-0.62, 0.0, 0.0), v(0.62, 0.0, 0.0), v(0.0, -1.05, 0.0), v(0.0, 1.05, 0.0)][k.min(3) as usize];
        }
        Anim::Tray(running) => {
            // Las dos manos juntas en el pie del plato, por delante de la frente.
            p.arms = [v(2.15, -0.2, 0.35); 2];
            p.head = v(-0.22, 0.08 * s(0.5), 0.0);
            if running {
                // Pasos cortos y rápidos, con el tronco tieso: arriba no se puede botar.
                let (w, c) = (s(2.7), (t * 2.7 * TAU).cos());
                p.offset.y = 0.045 * c.abs();
                p.torso = v(0.1, 0.07 * w, 0.0);
                let knee = |c: f32| 0.15 + 1.35 * c.max(0.0);
                p.legs = [v(w * 0.72, 0.03, knee(c)), v(-w * 0.72, 0.03, knee(-c))];
            } else {
                p.legs = [v(0.16, 0.14, 0.24), v(-0.04, 0.14, 0.18)];
                p.squash = 0.985 + 0.008 * s(1.4);
            }
        }
        Anim::Toss => {
            // Coge impulso atrás y suelta el brazo hacia delante.
            let k = ((t - 0.07) / 0.15).clamp(0.0, 1.0);
            p.arms = [v(3.3 - 2.3 * k, 0.15, 1.5 - 1.35 * k), v(0.9 - 1.2 * k, 0.35, 0.6)];
            p.torso = v(-0.16 + 0.42 * k, -0.35 + 0.65 * k, 0.0);
            p.legs = [v(-0.25 * k, 0.1, 0.2), v(0.45 * k, 0.1, 0.3 * k)];
        }
        Anim::Applaud => {
            // Las palmas se juntan delante del pecho y se separan.
            let open = 0.5 + 0.5 * s(2.7);
            p.arms = [v(0.86, 0.04 + 0.3 * open, 1.12), v(0.86, 0.04 + 0.3 * open, 1.12)];
            p.offset.y = 0.03 * (1.0 - open);
            p.head = v(-0.1, 0.1 * s(0.4), 0.08 * s(0.9));
            p.torso = v(-0.03, 0.06 * s(0.45), 0.03 * s(0.9));
            p.legs = [v(0.04, 0.05, 0.1), v(0.02, 0.05, 0.08)];
        }
        Anim::Drat => {
            // La cara, siempre alta: se le tiene que ver el fastidio por encima de un atril.
            let k = (t * 1.6 * PI).sin().abs();
            p.arms = [v(0.55 + 0.12 * k, 0.42 + 0.1 * k, 1.75); 2];
            p.torso = v(-0.05, 0.06 * s(0.8), 0.05 * s(0.4));
            p.head = v(-0.07, 0.36 * s(1.25), 0.16);
            p.offset.y = 0.03 * k;
            p.legs = [v(0.05, 0.05, 0.1), v(0.02, 0.05, 0.06)];
        }
        Anim::Nervous => {
            let k = s(5.2);
            p.arms = [v(0.98 + 0.03 * k, -0.17, 2.02), v(0.98 - 0.03 * k, -0.17, 2.02)];
            p.torso = v(0.13, 0.05 * s(0.6), 0.035 * s(1.3));
            p.head = v(-0.12, 0.16 * s(0.5), 0.05 * s(1.3));
            // Baila el peso de un pie al otro.
            p.legs = [v(0.12 + 0.1 * s(1.3).max(0.0), 0.05, 0.26 + 0.24 * s(1.3).max(0.0)), v(0.12 + 0.1 * (-s(1.3)).max(0.0), 0.05, 0.26 + 0.24 * (-s(1.3)).max(0.0))];
            p.squash = 0.97 + 0.012 * s(2.6);
        }
        Anim::Fist => {
            // Tres tirones y se queda botando de gusto.
            let k = (t * 1.9 * PI).sin().abs();
            p.arms = [v(0.62 + 0.5 * k, 0.1, 2.05 - 0.15 * k), v(0.5 + 0.35 * k, 0.12, 1.75)];
            p.offset.y = 0.07 * k;
            p.torso = v(0.1 - 0.14 * k, 0.12, 0.05 * s(0.95));
            p.head = v(-0.16 * k, 0.05, 0.08 * s(0.95));
            p.legs = [v(0.25 * (1.0 - k), 0.08, 0.5 * (1.0 - k)), v(0.2 * (1.0 - k), 0.08, 0.45 * (1.0 - k))];
        }
        Anim::Strike(k) => {
            let b = 0.05 * s(1.6);
            match k {
                // Rojo: los dos brazos en alto.
                0 => p.arms = [v(0.1, 2.7 + b, 0.1); 2],
                // Azul: brazo a la derecha y cuerpo ladeado.
                1 => {
                    p.arms = [v(0.0, 1.55 + b, 0.0), v(0.3, 0.45, 1.7)];
                    p.torso.z = -0.22;
                    p.legs = [v(0.0, 0.32, 0.0), v(0.1, 0.05, 0.3)];
                }
                // Verde: lo mismo hacia el otro lado.
                2 => {
                    p.arms = [v(0.3, 0.45, 1.7), v(0.0, 1.55 + b, 0.0)];
                    p.torso.z = 0.22;
                    p.legs = [v(0.1, 0.05, 0.3), v(0.0, 0.32, 0.0)];
                }
                // Amarillo: en cuclillas y con los brazos abiertos.
                _ => {
                    p.arms = [v(0.2, 1.5 + b, 0.7); 2];
                    p.legs = [v(0.9, 0.42, 1.5); 2];
                    p.squash = 0.88;
                }
            }
        }
        Anim::Sumo => {
            // Muy abierto de piernas, con el peso de un pie a otro.
            let w = s(0.9);
            p.squash = 0.985 + 0.015 * s(1.8);
            p.torso = v(0.0, 0.1 * w, 0.04 * w);
            p.head = v(0.06, -0.1 * w, -0.03 * w);
            p.legs = [v(0.42, 0.38, 0.62 + 0.1 * w), v(0.42, 0.38, 0.62 - 0.1 * w)];
            p.arms = [v(0.75 + 0.1 * w, 1.05, 0.75), v(0.75 - 0.1 * w, 1.05, 0.75)];
        }
        Anim::Waddle => {
            let (w, c) = (s(1.9), (t * 1.9 * TAU).cos());
            p.offset.y = 0.06 * c.abs();
            p.torso = v(0.05, 0.16 * w, 0.0);
            p.body.z = 0.09 * c;
            p.head = v(-0.02, -0.12 * w, -0.05 * c);
            p.legs = [v(0.62 * w + 0.1, 0.24, 0.2 + 0.9 * c.max(0.0)), v(-0.62 * w + 0.1, 0.24, 0.2 + 0.9 * (-c).max(0.0))];
            p.arms = [v(0.35 - 0.45 * w, 1.15, 0.7), v(0.35 + 0.45 * w, 1.15, 0.7)];
        }
        Anim::Ram => {
            let w = s(4.0);
            p.body.x = 0.34;
            p.head = v(-0.3, 0.0, 0.0);
            p.legs = [v(0.9 * w, 0.2, 0.35 + 0.8 * w.max(0.0)), v(-0.9 * w, 0.2, 0.35 + 0.8 * (-w).max(0.0))];
            p.arms = [v(1.5, 0.5, 0.12); 2];
        }
        Anim::Teeter => {
            // Un pie en el aire y los brazos girando como aspas, cada uno a su aire.
            let a = t * 11.0;
            p.body = v(0.13 * s(0.8), 0.0, 0.2 * s(1.1));
            p.head = v(-0.1, 0.12 * s(0.9), -0.12 * s(1.1));
            p.arms = [v(0.9 * a.sin(), 1.45 + 0.6 * a.cos(), 0.25), v(-0.9 * a.sin(), 1.45 - 0.6 * a.cos(), 0.25)];
            p.legs = [v(0.35 + 0.3 * s(1.1), 0.3 + 0.12 * s(1.1), 0.5), v(0.1 - 0.25 * s(1.1), 0.24 - 0.1 * s(1.1), 0.35)];
        }
    }
    p
}

/// ¿Tiene los ojos abiertos? Los cierra ~0,12 s cada pocos segundos.
fn eyes_open(clock: f32) -> bool {
    clock.rem_euclid(3.4) > 0.12
}

/// Cuánto gira el paño de una falda para que la pierna no lo atraviese: se deja llevar un
/// poco y, cuando el muslo llega a la tela, la empuja.
fn swing(leg: f32) -> [f32; 2] {
    let push = |x: f32| (x - 0.34).max(x * 0.28);
    let (front, back) = (leg.max(0.0), (-leg).max(0.0));
    // Al sentarse, el paño de atrás también se va hacia delante.
    [push(front) - 0.30 * back, 0.28 * front + 0.75 * (front - 0.95).max(0.0) - push(back)]
}

/// Giro de cada hueso en una postura.
fn turns(p: &Pose, skirt: bool, shoulders: [Vec3; 2]) -> Vec<(usize, Quat)> {
    let mut out = vec![(TORSO, euler(p.torso)), (NECK_BONE, euler(p.head))];
    for (i, side) in [(0, 1.0f32), (1, -1.0)] {
        let limb = |v: Vec3| limb(v, side);
        // El hueso del medio se queda a medio camino entre el patrón y la postura.
        let half = |q: Quat, rest: f32| {
            let rest = Quat::from_rotation_z(side * rest);
            Quat::IDENTITY.slerp(q * rest.inverse(), 0.5) * rest
        };
        let mut arm = p.arms[i];
        if skirt {
            // Brazos caídos: que las manos no se metan en la falda.
            let low = (1.0 - arm.x.abs() / 0.6).clamp(0.0, 1.0);
            arm.y = arm.y.max(0.30 * low);
        }
        let (mut arm_q, leg_q) = (limb(arm), limb(p.legs[i]));
        let (mut elbow, mut twist, w) = (arm.z, 0.0, p.hands[i].weight());
        if w > 0.001 {
            let (q, bend, turn) = ik::solve(shoulders[i], &p.hands[i], side);
            arm_q = arm_q.slerp(q, w);
            (elbow, twist) = (elbow + (bend - elbow) * w, turn * w);
        }
        out.extend([
            (ARM + i, arm_q),
            (HALF_ARM + i, half(arm_q, ARM_REST)),
            (ELBOW + i, Quat::from_rotation_x(-elbow) * Quat::from_rotation_y(twist)),
            (HALF_ELBOW + i, Quat::from_rotation_x(-elbow * 0.5) * Quat::from_rotation_y(twist * 0.5)),
            (LEG + i, leg_q),
            (HALF_LEG + i, half(leg_q, LEG_REST)),
            (KNEE + i, Quat::from_rotation_x(p.legs[i].z)),
            (HALF_KNEE + i, Quat::from_rotation_x(p.legs[i].z * 0.5)),
        ]);
        if skirt {
            let [front, back] = swing(p.legs[i].x);
            let wide = (p.legs[i].y - 0.24).max(p.legs[i].y * 0.25);
            for (k, x) in [(0, front), (2, back)] {
                out.push((SKIRT + k + i, limb(Vec3::new(x, wide, 0.0))));
            }
        }
    }
    out
}

/// Baja la cadera hasta que pise el pie que más llega: con el cuerpo echado, no flota.
fn plant(p: &mut Pose) {
    let reach = p.legs.map(|l| {
        let thigh = l.x - p.body.x;
        THIGH * thigh.cos() + (HIP - THIGH) * (thigh - l.z).cos()
    });
    p.offset.y = reach[0].max(reach[1]) - HIP;
}

pub fn animate_avatars(
    time: Res<Time>,
    mut avatars: Query<(Entity, &mut AvatarParts, &mut AvatarAnim, Option<&Reach>)>,
    mut parts: Query<&mut Transform, Without<AvatarAnim>>,
    mut faces: Query<&mut MeshMaterial3d<Surface>>,
) {
    let dt = time.delta_secs();
    for (e, mut ids, mut a, reach) in &mut avatars {
        a.t += dt * a.speed;
        a.clock += dt;
        let target = a.custom.unwrap_or_else(|| pose(a.anim, a.t));
        let rate = match a.anim {
            // Ya viene con su propio suavizado.
            _ if a.custom.is_some() => 60.0,
            Anim::Squashed | Anim::Tumble | Anim::Shock => 40.0,
            Anim::Chop | Anim::Pump | Anim::Strike(_) | Anim::Point(_) | Anim::Glance(_) | Anim::Heave | Anim::Tow => 24.0,
            Anim::Slam | Anim::Jump | Anim::Toss | Anim::Ram | Anim::Act(Act::Tug(_)) => 26.0,
            _ => 13.0,
        };
        let mut now = match a.pose {
            Some(mut p) => {
                // Tras una pirueta no se desenrosca: las vueltas enteras no cuentan.
                p.body.y = target.body.y + (p.body.y - target.body.y + PI).rem_euclid(TAU) - PI;
                p.lerp(&target, 1.0 - (-rate * dt).exp())
            }
            None => target,
        };
        a.pose = Some(now);
        let shoulders = [0, 1].map(|i| parts.get(ids.joints[ARM + i]).map_or(Vec3::ZERO, |t| t.translation));
        if let Some(r) = reach {
            ik::settle(&mut now, r, shoulders, ids.scale);
        }
        // Cada avatar parpadea a su ritmo.
        let open = a.eyes.or(match a.anim { Anim::Act(x) => x.eyes(a.t), _ => None }).unwrap_or_else(|| eyes_open(a.clock + (e.index_u32() % 17) as f32 * 0.41));
        if let Ok(mut t) = parts.get_mut(ids.joints[BODY]) {
            *t = now.stand(ids.scale);
        }
        for (bone, q) in turns(&now, ids.skirt, shoulders) {
            if let Ok(mut t) = parts.get_mut(ids.joints[bone]) {
                t.rotation = q;
            }
        }
        // Con el susto no se parpadea.
        let fear = ids.face.scared.is_some() && matches!(a.anim, Anim::Fright | Anim::Panic);
        if (ids.face.open, ids.face.fear) != (open, fear) {
            (ids.face.open, ids.face.fear) = (open, fear);
            if let Ok(mut m) = faces.get_mut(ids.face.skull) {
                m.0 = ids.face.scared.clone().filter(|_| fear).unwrap_or_else(|| ids.face.blink[usize::from(!open)].clone());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_near_miss_keeps_the_face_up() {
        for i in 0..200 {
            let p = pose(Anim::Drat, i as f32 * 0.07);
            assert!(p.torso.x + p.head.x <= 0.0 && p.head.is_finite() && p.arms.iter().all(|a| a.is_finite()));
        }
    }

    #[test]
    fn poses_stay_finite() {
        use Anim::*;
        for a in [Idle, Run, Jump, Slam, Wave, Cheer, Party, Sad, Tumble, Squashed, LookUp, Think, HoldHands, Present, Chop, Rock, Carry, Climb, Slip, Pump, Sit, Shock, Hang, Aim, Distracted, Tray(true), Tray(false), Toss, Strike(0), Strike(1), Strike(2), Strike(3), Point(0), Point(1), Point(2), Point(3), Glance(0), Glance(1), Glance(2), Glance(3), Sumo, Waddle, Ram, Teeter, Applaud, Nervous, Fist, Panic, Pant, Heave, Brace, Kite, Tow, Dig] {
            for i in 0..200 {
                let p = pose(a, i as f32 * 0.07);
                assert!(p.squash > 0.1 && p.squash < 1.3, "{a:?}");
                // Las de tirar bajan la cadera a propósito, para plantar los pies.
                let low = if matches!(a, Heave | Brace | Tow | Dig) { -0.35 } else { 0.0 };
                assert!(p.offset.is_finite() && p.offset.y >= low, "{a:?}: {}", p.offset.y);
            }
        }
        // La falda siempre va por delante del muslo.
        for i in -40..60 {
            let leg = i as f32 * 0.04;
            let [front, back] = swing(leg);
            assert!(front >= leg - 0.341 && back <= leg.max(0.0) + 1e-5 && back <= (leg + 0.341).max(leg * 0.99), "{leg}: {front} {back}");
        }
        let closed = (0..340).filter(|i| !eyes_open(*i as f32 * 0.01)).count();
        assert!((8..20).contains(&closed));
    }
}
