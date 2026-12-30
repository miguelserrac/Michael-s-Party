//! Avatares propios del juego: datos (`spec`), montaje (`build`), cuerpo y ropa (`body`),
//! peinados (`hair`), huesos (`rig`), cara pintada (`face`), animación (`anim`), gestos de teatro
//! (`drama`) y manos que tocan de verdad las cosas (`ik`).

pub mod anim;
mod body;
pub mod build;
pub mod drama;
pub mod face;
mod hair;
pub mod ik;
pub mod rig;
pub mod spec;

pub use anim::{Anim, AvatarAnim, AvatarParts, Pose};
pub use face::scared;
pub use spec::{AvatarLibrary, AvatarSpec, Field};

use bevy::prelude::*;

pub struct AvatarPlugin;

impl Plugin for AvatarPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(PostUpdate, anim::animate_avatars.before(TransformSystems::Propagate));
    }
}
