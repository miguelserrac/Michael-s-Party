//! Etiquetas de interfaz ancladas a puntos del mundo 3D.

use bevy::prelude::*;

use super::scenery::MainCamera;
use super::widgets::*;
use crate::geo::*;

/// Coloca el nodo centrado sobre un punto del mundo (o sobre una entidad).
#[derive(Component)]
pub struct WorldLabel {
    pub at: Vec3,
    /// Si se indica, `at` es un desplazamiento respecto a esa entidad.
    pub follow: Option<Entity>,
}

impl WorldLabel {
    pub fn point(at: Vec3) -> Self {
        Self { at, follow: None }
    }

    pub fn over(e: Entity, height: f32) -> Self {
        Self { at: Vec3::Y * height, follow: Some(e) }
    }
}

pub fn place_labels(
    mut commands: Commands,
    camera: Single<(&Camera, &Transform), With<MainCamera>>,
    targets: Query<&Transform, Without<MainCamera>>,
    scale: Res<UiScale>,
    window: Single<&Window>,
    mut labels: Query<(Entity, &WorldLabel, &mut Node, &ComputedNode, &mut Visibility, Has<ChildOf>)>,
) {
    let (camera, view) = *camera;
    let view = GlobalTransform::from(*view);
    // Los rótulos hijos de un lienzo se miden desde su esquina, no desde la ventana.
    let margin = (window.size() / scale.0 - CANVAS) / 2.0;
    for (e, l, mut node, size, mut vis, nested) in &mut labels {
        let base = match l.follow.map(|f| targets.get(f)) {
            Some(Ok(t)) => t.translation,
            Some(Err(_)) => {
                commands.entity(e).despawn();
                continue;
            }
            None => Vec3::ZERO,
        };
        let shown = match camera.world_to_viewport(&view, base + l.at) {
            // En el primer fotograma aún no hay tamaño con que centrar.
            Ok(p) if size.size().x > 0.0 => {
                let half = size.size() * size.inverse_scale_factor() / 2.0;
                let p = p / scale.0 - half - if nested { margin } else { Vec2::ZERO };
                (node.left, node.top) = (px(p.x), px(p.y));
                true
            }
            _ => false,
        };
        let v = if shown { Visibility::Inherited } else { Visibility::Hidden };
        vis.set_if_neq(v);
    }
}

/// Rótulo flotante: texto con contorno grueso y rebote de entrada.
pub fn tag(commands: &mut Commands, label: WorldLabel, text: &str, size: f32, fill: Color, outline: Color) -> Entity {
    commands
        .spawn((
            Node { position_type: PositionType::Absolute, ..default() },
            label,
            Visibility::Hidden,
            super::nav::Spring::from(0.3),
        ))
        .with_children(|p| {
            stroked(p, text, Stroke { size, fill, outline, width: size * 0.1, shadow: Some(alpha(hex(0x2a1020), 0.35)) })
        })
        .id()
}
