//! Cinemática inversa de los brazos: dado dónde tiene que estar la palma, cuánto giran hombro,
//! codo y antebrazo. Sirve para tocar de verdad lo que se agarra (`Reach`, en coordenadas de la
//! escena) y para poses que llevan las manos a un sitio del cuerpo (la cara, las rodillas…).

use bevy::prelude::*;

use super::anim::Pose;
use super::build::{HIP, UPPER_ARM};

/// Del codo al centro de la palma.
pub const FOREARM: f32 = 0.245;
/// Hasta dónde llega un brazo sin quedarse tieso del todo.
const LENGTH: f32 = (UPPER_ARM + FOREARM) * 0.985;

/// Dónde va una mano: el punto que toca la palma, hacia dónde cae el codo y hacia dónde mira la
/// palma (cero, da igual). Va multiplicado por su peso, así dos agarres se mezclan sumándolos.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Grasp {
    at: Vec3,
    elbow: Vec3,
    palm: Vec3,
    w: f32,
}

impl Grasp {
    pub fn new(at: Vec3, elbow: Vec3, palm: Vec3, w: f32) -> Self {
        Self { at: at * w, elbow: elbow * w, palm: palm * w, w }
    }

    /// Un punto de la escena que toca quien está colocado en `root`.
    pub fn world(root: &Transform, at: Vec3, elbow: Vec3, palm: Vec3, w: f32) -> Self {
        let back = root.rotation.inverse();
        Self::new(back * (at - root.translation) / root.scale, back * elbow, back * palm, w)
    }

    pub fn lerp(&self, o: &Self, k: f32) -> Self {
        Self { at: self.at.lerp(o.at, k), elbow: self.elbow.lerp(o.elbow, k), palm: self.palm.lerp(o.palm, k), w: self.w + (o.w - self.w) * k }
    }

    pub fn weight(&self) -> f32 {
        self.w.clamp(0.0, 1.0)
    }

    /// El punto que toca, sin su peso.
    pub(super) fn spot(&self) -> Vec3 {
        self.at / self.w.max(1e-4)
    }
}

/// Manos que sujetan algo de la escena, por encima del gesto que toque. Se da en coordenadas del
/// avatar (`Grasp::world` las calcula). Si no llega, el cuerpo entero se acerca lo que falte.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub struct Reach(pub [Grasp; 2]);

/// Giro del hombro, flexión del codo y giro del antebrazo para que la palma quede en su sitio.
/// `side` es 1 en el brazo de `+X` y −1 en el otro; todo, en el espacio del torso.
pub fn solve(shoulder: Vec3, g: &Grasp, side: f32) -> (Quat, f32, f32) {
    const A: f32 = UPPER_ARM;
    const B: f32 = FOREARM;
    let v = g.spot() - shoulder;
    let chord = v.normalize_or(Vec3::NEG_Y);
    let d = v.length().clamp(0.10, LENGTH);
    let bend = ((d * d - A * A - B * B) / (2.0 * A * B)).clamp(-1.0, 1.0).acos();
    // La cuerda hombro-mano en el patrón, con el codo por detrás de ella.
    let own = Vec3::new(0.0, -A - B * bend.cos(), B * bend.sin()).normalize_or(Vec3::NEG_Y);
    let across = chord.cross(g.elbow).try_normalize().unwrap_or_else(|| chord.any_orthonormal_vector());
    let to = Mat3::from_cols(across, chord, across.cross(chord));
    let from = Mat3::from_cols(Vec3::X, own, Vec3::X.cross(own));
    let arm = Quat::from_mat3(&(to * from.transpose()));
    let palm = (arm * Quat::from_rotation_x(-bend)).inverse() * g.palm;
    let twist = if Vec2::new(palm.x, palm.z).length() > 0.05 { (side * palm.z).atan2(-side * palm.x).clamp(-1.4, 1.4) } else { 0.0 };
    (arm, bend, twist)
}

/// Lleva a la postura lo que hay que agarrar. `shoulders` son los hombros respecto a la cadera.
pub(super) fn settle(p: &mut Pose, reach: &Reach, shoulders: [Vec3; 2], scale: f32) {
    if reach.0.iter().all(|g| g.w <= 0.0) {
        return;
    }
    // Si no llega, se acerca: primero una mano y luego la otra, un par de veces.
    for _ in 0..4 {
        for (g, s) in reach.0.iter().zip(shoulders).filter(|x| x.0.w > 0.0) {
            let from = p.stand(scale).transform_point(Vec3::Y * HIP + p.torso_turn() * s);
            let v = g.spot() - from;
            let flat = Vec2::new(v.x, v.z);
            let far = flat.length() - ((LENGTH * scale).powi(2) - v.y * v.y).max(0.0).sqrt();
            if far > 0.0 {
                let step = flat.normalize_or_zero() * far * g.weight();
                p.offset += Vec3::new(step.x, 0.0, step.y);
            }
        }
    }
    let (body, back) = (p.stand(scale), p.torso_turn().inverse());
    for (i, g) in reach.0.iter().enumerate().filter(|x| x.1.w > 0.0) {
        let turn = |v: Vec3| back * (body.rotation.inverse() * v);
        let at = back * (body.compute_affine().inverse().transform_point3(g.spot()) - Vec3::Y * HIP);
        let own = Grasp::new(at, turn(g.elbow / g.w), turn(g.palm / g.w), 1.0);
        p.hands[i] = p.hands[i].lerp(&own, g.weight());
    }
}

/// Dónde quedan las palmas de una postura ya resuelta, respecto a los pies del avatar.
#[cfg(test)]
pub(super) fn palms(p: &Pose, shoulders: [Vec3; 2], scale: f32) -> [Vec3; 2] {
    [0, 1].map(|i| {
        let (arm, bend, _) = solve(shoulders[i], &p.hands[i], [1.0, -1.0][i]);
        let hand = shoulders[i] + arm * (Vec3::NEG_Y * UPPER_ARM + Quat::from_rotation_x(-bend) * Vec3::NEG_Y * FOREARM);
        p.stand(scale).transform_point(Vec3::Y * HIP + p.torso_turn() * hand)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hands_get_where_they_are_told() {
        let shoulder = Vec3::new(0.176, 0.352, 0.0);
        for (k, at) in [Vec3::new(0.1, 0.6, 0.25), Vec3::new(0.3, 0.1, 0.2), Vec3::new(0.0, 0.3, 0.3), Vec3::new(0.3, 0.2, -0.3)].into_iter().enumerate() {
            let g = Grasp::new(at, Vec3::new(0.4, -1.0, -0.2), Vec3::NEG_X, 1.0);
            let (arm, bend, twist) = solve(shoulder, &g, 1.0);
            let hand = shoulder + arm * (Vec3::NEG_Y * UPPER_ARM + Quat::from_rotation_x(-bend) * Vec3::NEG_Y * FOREARM);
            assert!(hand.distance(at) < 1e-3, "{k}: {hand} y no {at}");
            assert!(twist.is_finite() && (0.0..3.1).contains(&bend));
            // El codo cae hacia donde se le dice.
            let (elbow, chord) = (arm * Vec3::NEG_Y * UPPER_ARM, (at - shoulder).normalize());
            assert!((elbow - chord * elbow.dot(chord)).dot(Vec3::new(0.4, -1.0, -0.2)) > 0.0, "{k}");
        }
    }
}
