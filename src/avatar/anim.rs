//! Animación procedural: cada gesto es una función `tiempo -> Pose` y las poses se
//! mezclan de forma continua, así cualquier transición es suave.

use std::f32::consts::{PI, TAU};

use bevy::prelude::*;

use super::build::HIP;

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
    pub eyes: Entity,
    pub arms: [Entity; 2],
    pub legs: [Entity; 2],
    pub scale: f32,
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
    /// (balanceo hacia delante, elevación lateral) por extremidad.
    arms: [Vec2; 2],
    legs: [Vec2; 2],
    squash: f32,
}

impl Default for Pose {
    fn default() -> Self {
        Self {
            offset: Vec3::ZERO,
            body: Vec3::ZERO,
            torso: Vec3::ZERO,
            head: Vec3::ZERO,
            arms: [Vec2::new(0.0, 0.22); 2],
            legs: [Vec2::new(0.0, 0.02); 2],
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
    match anim {
        Anim::Idle => {
            p.squash = 1.0 + 0.012 * s(0.45);
            p.torso.z = 0.025 * s(0.22);
            p.head = Vec3::new(0.03 * s(0.3), 0.14 * s(0.11), 0.04 * s(0.22));
            p.arms = [Vec2::new(0.05 * s(0.45), 0.2 + 0.03 * s(0.45)); 2];
        }
        Anim::Walk | Anim::Run => {
            let (f, a) = if anim == Anim::Run { (2.4, 1.0) } else { (1.5, 0.6) };
            let w = s(f);
            p.offset.y = 0.05 * a * (t * f * TAU).cos().abs();
            p.torso = Vec3::new(0.16 * a, 0.1 * w, 0.0);
            p.legs = [Vec2::new(w * 0.85 * a, 0.02), Vec2::new(-w * 0.85 * a, 0.02)];
            p.arms = [Vec2::new(-w * 1.1 * a, 0.25), Vec2::new(w * 1.1 * a, 0.25)];
        }
        Anim::Jump => {
            p.arms = [Vec2::new(0.2, 2.5 + 0.15 * s(3.0)); 2];
            p.legs = [Vec2::new(0.45, 0.15), Vec2::new(-0.35, 0.15)];
            p.head.x = -0.15;
            p.squash = 1.05;
        }
        Anim::Slam => {
            p.offset.y = 0.06;
            p.legs = [Vec2::new(1.35, 0.25); 2];
            p.arms = [Vec2::new(1.1, 0.35); 2];
            p.torso.x = 0.35;
            p.squash = 0.9;
        }
        Anim::Wave => {
            p.squash = 1.0 + 0.012 * s(0.5);
            p.arms[0] = Vec2::new(0.1, 2.55 + 0.32 * s(1.6));
            p.head.z = -0.1;
            p.torso.z = -0.05;
        }
        Anim::Cheer | Anim::Party => {
            let f = if anim == Anim::Party { 1.7 } else { 1.3 };
            let h = (t * f * PI).sin().abs();
            p.offset.y = 0.32 * h;
            p.squash = 0.93 + 0.1 * h;
            let side = (t * f * PI).sin().signum();
            p.arms = [Vec2::new(0.1, 2.35 + 0.35 * h); 2];
            p.legs = [Vec2::new(0.3 * h * side, 0.1 * h), Vec2::new(-0.3 * h * side, 0.1 * h)];
            p.head = Vec3::new(-0.15, 0.0, 0.1 * side);
            if anim == Anim::Party {
                p.torso.z = 0.12 * s(0.85);
            }
        }
        Anim::Sad => {
            p.head = Vec3::new(0.45, 0.12 * s(0.35), 0.0);
            p.torso.x = 0.22;
            p.arms = [Vec2::new(0.25, 0.06); 2];
            p.squash = 0.96;
        }
        Anim::Tumble => {
            p.offset.y = 0.2;
            p.body = Vec3::new(-t * 7.0, 0.0, t * 2.5);
            p.arms = [Vec2::new(0.5 * s(2.5), 1.9), Vec2::new(-0.5 * s(2.5), 1.9)];
            p.legs = [Vec2::new(0.6 * s(2.0), 0.45), Vec2::new(-0.6 * s(2.0), 0.45)];
        }
        Anim::Squashed => {
            p.squash = 0.24 + 0.02 * s(1.2);
            p.arms = [Vec2::new(0.0, 1.45 + 0.1 * s(1.5)); 2];
            p.legs = [Vec2::new(0.0, 0.9); 2];
            p.head.z = 0.08 * s(0.8);
        }
        Anim::LookUp => {
            p.head = Vec3::new(-0.5, 0.05 * s(0.6), 0.0);
            p.arms = [Vec2::new(0.5, 2.35 + 0.12 * s(2.2)), Vec2::new(0.5, 2.35 - 0.12 * s(2.2))];
            p.legs = [Vec2::new(0.0, 0.14); 2];
            p.squash = 0.97 + 0.012 * s(2.2);
        }
        Anim::Think => {
            p.arms = [Vec2::new(2.2, -0.35), Vec2::new(0.55, -0.25)];
            p.head = Vec3::new(-0.05, 0.12 * s(0.25), 0.16);
            p.torso.z = 0.04 * s(0.25);
        }
        Anim::HoldHands => {
            let b = (t * 1.1 * PI).sin().abs();
            p.offset.y = 0.05 * b;
            p.arms = [Vec2::new(0.0, 0.85 + 0.12 * s(0.55)); 2];
            p.head.z = 0.1 * s(0.55);
            p.squash = 0.98 + 0.03 * b;
        }
        Anim::Present => {
            p.arms = [Vec2::new(0.45, 1.75 + 0.08 * s(0.6)), Vec2::new(0.5, 0.45)];
            p.torso.y = 0.18;
            p.head = Vec3::new(0.05 * s(0.5), 0.15, 0.08 * s(0.3));
            p.squash = 1.0 + 0.012 * s(0.5);
        }
    }
    p
}

/// Parpadeo: 1 = ojos abiertos. Cierra ~0,12 s cada pocos segundos.
fn blink(clock: f32) -> f32 {
    let t = clock.rem_euclid(3.4);
    if t < 0.12 { 1.0 - (t / 0.12 * PI).sin() * 0.92 } else { 1.0 }
}

pub fn animate_avatars(
    time: Res<Time>,
    mut avatars: Query<(Entity, &AvatarParts, &mut AvatarAnim)>,
    mut parts: Query<&mut Transform, Without<AvatarAnim>>,
) {
    let dt = time.delta_secs();
    for (e, ids, mut a) in &mut avatars {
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
        let open = blink(a.clock + (e.index_u32() % 17) as f32 * 0.41);
        let euler = |v: Vec3| Quat::from_euler(EulerRot::YXZ, v.y, v.x, v.z);
        let limb = |v: Vec2, side: f32| Quat::from_rotation_z(side * v.y) * Quat::from_rotation_x(-v.x);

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
        ] {
            if let Ok(mut t) = parts.get_mut(part) {
                t.rotation = q;
            }
        }
        if let Ok(mut t) = parts.get_mut(ids.eyes) {
            t.scale.y = open;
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
        assert!((0..400).all(|i| blink(i as f32 * 0.01) > 0.0));
    }
}
