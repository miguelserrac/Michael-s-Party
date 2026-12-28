//! Avatares propios del juego: datos (`spec`), malla procedural (`build`) y animación (`anim`).

pub mod anim;
pub mod build;
pub mod face;
pub mod spec;

pub use anim::{Anim, AvatarAnim};
pub use spec::{AvatarLibrary, AvatarSpec, Field};

use bevy::prelude::*;

pub struct AvatarPlugin;

impl Plugin for AvatarPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(PostUpdate, anim::animate_avatars.before(TransformSystems::Propagate));
    }
}
