//! Animación procedural: cada gesto es una función `tiempo -> Pose` y las poses se
//! mezclan de forma continua, así cualquier transición es suave.

use std::f32::consts::{PI, TAU};

use bevy::prelude::*;

use super::build::HIP;
use super::face::Blink;
use crate::surface::Surface;

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum Anim {
    #[default]
    Idle,
    Walk,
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
}

#[derive(Component)]
pub struct AvatarParts {
    pub body: Entity,
    pub torso: Entity,
    pub neck: Entity,
    pub arms: [Entity; 2],
    pub elbows: [Entity; 2],
    pub legs: [Entity; 2],
    pub knees: [Entity; 2],
    pub face: Face,
    pub scale: f32,
}

/// Cabeza pintada: parpadear es cambiar de cara.
pub struct Face {
    pub skull: Entity,
    pub blink: Blink,
    pub open: bool,
}

#[derive(Component)]
pub struct AvatarAnim {
    anim: Anim,
    t: f32,
    pub speed: f32,
    clock: f32,
    pose: Option<Pose>,
}

impl Default for AvatarAnim {
    fn default() -> Self {
        Self { anim: Anim::Idle, t: 0.0, speed: 1.0, clock: 0.0, pose: None }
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
}

#[derive(Clone, Copy, Debug)]
struct Pose {
    offset: Vec3,
    body: Vec3,
    torso: Vec3,
    head: Vec3,
    /// (balanceo hacia delante, elevación lateral, flexión de codo o rodilla).
    arms: [Vec3; 2],
    legs: [Vec3; 2],
    squash: f32,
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
        }
    }
}

impl Pose {
    fn lerp(&self, o: &Pose, k: f32) -> Pose {
        Pose {
            offset: self.offset.lerp(o.offset, k),
            body: self.body.lerp(o.body, k),
            torso: self.torso.lerp(o.torso, k),
            head: self.head.lerp(o.head, k),
            arms: [0, 1].map(|i| self.arms[i].lerp(o.arms[i], k)),
            legs: [0, 1].map(|i| self.legs[i].lerp(o.legs[i], k)),
            squash: self.squash + (o.squash - self.squash) * k,
        }
    }
}

fn pose(anim: Anim, t: f32) -> Pose {
    let mut p = Pose::default();
    let s = |f: f32| (t * f * TAU).sin();
    let v = Vec3::new;
    match anim {
        Anim::Idle => {
            // Respira y cambia el peso de una pierna a otra.
            p.squash = 1.0 + 0.007 * s(0.45);
            p.torso = v(0.0, 0.05 * s(0.13), 0.025 * s(0.22));
            p.head = v(0.03 * s(0.3), 0.2 * s(0.11), 0.04 * s(0.22));
            p.arms = [v(0.05 * s(0.45), 0.13 + 0.02 * s(0.45), 0.22), v(-0.04 * s(0.4), 0.13 + 0.02 * s(0.45), 0.26)];
        }
        Anim::Walk | Anim::Run => {
            let run = anim == Anim::Run;
            let (f, a) = if run { (2.2, 1.0) } else { (1.4, 0.62) };
            let (w, c) = (s(f), (t * f * TAU).cos());
            p.offset.y = if run { 0.07 * c.abs() } else { 0.02 * c.abs() };
            p.torso = v(if run { 0.24 } else { 0.06 }, 0.14 * w * a, 0.03 * c * a);
            p.head = v(if run { -0.14 } else { -0.03 }, -0.1 * w * a, 0.0);
            // La rodilla se dobla al llevar la pierna hacia delante.
            let knee = |c: f32| 0.1 + if run { 1.5 } else { 0.95 } * c.max(0.0);
            p.legs = [v(w * 0.85 * a, 0.0, knee(c)), v(-w * 0.85 * a, 0.0, knee(-c))];
            let elbow = if run { 1.45 } else { 0.42 };
            p.arms = [v(-w * a, 0.12, elbow - 0.25 * w * a), v(w * a, 0.12, elbow + 0.25 * w * a)];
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
    }
    p
}

/// ¿Tiene los ojos abiertos? Los cierra ~0,12 s cada pocos segundos.
fn eyes_open(clock: f32) -> bool {
    clock.rem_euclid(3.4) > 0.12
}

pub fn animate_avatars(
    time: Res<Time>,
    mut avatars: Query<(Entity, &mut AvatarParts, &mut AvatarAnim)>,
    mut parts: Query<&mut Transform, Without<AvatarAnim>>,
    mut faces: Query<&mut MeshMaterial3d<Surface>>,
) {
    let dt = time.delta_secs();
    for (e, mut ids, mut a) in &mut avatars {
        a.t += dt * a.speed;
        a.clock += dt;
        let target = pose(a.anim, a.t);
        let rate = match a.anim {
            Anim::Squashed | Anim::Tumble => 40.0,
            Anim::Slam | Anim::Jump => 26.0,
            _ => 13.0,
        };
        let now = match &a.pose {
            Some(p) => p.lerp(&target, 1.0 - (-rate * dt).exp()),
            None => target,
        };
        a.pose = Some(now);
        // Cada avatar parpadea a su ritmo.
        let open = eyes_open(a.clock + (e.index_u32() % 17) as f32 * 0.41);
        let euler = |v: Vec3| Quat::from_euler(EulerRot::YXZ, v.y, v.x, v.z);
        let limb = |v: Vec3, side: f32| Quat::from_rotation_z(side * v.y) * Quat::from_rotation_x(-v.x);

        if let Ok(mut t) = parts.get_mut(ids.body) {
            // Conserva el volumen al estirar o aplastar, y gira alrededor de la cadera.
            let wide = 1.0 / now.squash.max(0.15).sqrt();
            let q = euler(now.body);
            let pivot = Vec3::Y * HIP * ids.scale;
            t.scale = Vec3::new(wide, now.squash, wide) * ids.scale;
            t.rotation = q;
            t.translation = now.offset + pivot * now.squash - q * (pivot * now.squash);
        }
        for (part, q) in [
            (ids.torso, euler(now.torso)),
            (ids.neck, euler(now.head)),
            (ids.arms[0], limb(now.arms[0], 1.0)),
            (ids.arms[1], limb(now.arms[1], -1.0)),
            (ids.legs[0], limb(now.legs[0], 1.0)),
            (ids.legs[1], limb(now.legs[1], -1.0)),
            (ids.elbows[0], Quat::from_rotation_x(-now.arms[0].z)),
            (ids.elbows[1], Quat::from_rotation_x(-now.arms[1].z)),
            (ids.knees[0], Quat::from_rotation_x(now.legs[0].z)),
            (ids.knees[1], Quat::from_rotation_x(now.legs[1].z)),
        ] {
            if let Ok(mut t) = parts.get_mut(part) {
                t.rotation = q;
            }
        }
        if ids.face.open != open {
            ids.face.open = open;
            if let Ok(mut m) = faces.get_mut(ids.face.skull) {
                m.0 = ids.face.blink[usize::from(!open)].clone();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn poses_stay_finite() {
        use Anim::*;
        for a in [Idle, Walk, Run, Jump, Slam, Wave, Cheer, Party, Sad, Tumble, Squashed, LookUp, Think, HoldHands, Present] {
            for i in 0..200 {
                let p = pose(a, i as f32 * 0.07);
                assert!(p.squash > 0.1 && p.squash < 1.3, "{a:?}");
                assert!(p.offset.is_finite() && p.offset.y >= 0.0);
            }
        }
        let closed = (0..340).filter(|i| !eyes_open(*i as f32 * 0.01)).count();
        assert!((8..20).contains(&closed));
    }
}
