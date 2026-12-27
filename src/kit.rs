//! Recursos compartidos (materiales, fuentes, imágenes) y `Kit`, el parámetro de
//! sistema con el que cualquier módulo crea objetos 3D.

use bevy::asset::{AssetId, RenderAssetUsages, uuid_handle};
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, Face, TextureDimension, TextureFormat};

use crate::avatar::{self, AvatarSpec};
use crate::geo::Geo;

/// Fuente de titulares. La redonda "Medium" es la fuente por defecto de la app.
pub const BOLD: Handle<Font> = uuid_handle!("5d2f8f0a-7c1e-4b57-9a55-3c1f8e1a7b01");

pub const FONT_MEDIUM_BYTES: &[u8] = include_bytes!("../assets/fonts/Fredoka-Medium.ttf");
pub const FONT_BOLD_BYTES: &[u8] = include_bytes!("../assets/fonts/Fredoka-Bold.ttf");

#[derive(Resource, Default)]
pub struct Mats {
    /// Plástico suave con color por vértice: el material de casi todo.
    pub toy: Handle<StandardMaterial>,
    /// Igual que `toy`, para reflejos (geometría volteada en Y).
    pub mirror: Handle<StandardMaterial>,
    pub gloss: Handle<StandardMaterial>,
    pub matte: Handle<StandardMaterial>,
    /// Sin iluminación, para fondos, brillos y confeti.
    pub glow: Handle<StandardMaterial>,
    pub glass: Handle<StandardMaterial>,
    pub water: Handle<StandardMaterial>,
    /// Suelo blanco pulido, algo transparente para dejar ver los reflejos.
    pub floor: Handle<StandardMaterial>,
    pub gold: Handle<StandardMaterial>,
}

#[derive(SystemParam)]
pub struct Kit<'w, 's> {
    pub commands: Commands<'w, 's>,
    pub meshes: ResMut<'w, Assets<Mesh>>,
    pub materials: ResMut<'w, Assets<StandardMaterial>>,
    pub images: ResMut<'w, Assets<Image>>,
    pub mats: Res<'w, Mats>,
}

impl Kit<'_, '_> {
    pub fn geo(&mut self, g: Geo, mat: &Handle<StandardMaterial>, at: Transform) -> Entity {
        let mesh = self.meshes.add(g.build());
        self.commands.spawn((Mesh3d(mesh), MeshMaterial3d(mat.clone()), at)).id()
    }

    pub fn toy(&mut self, g: Geo, at: Transform) -> Entity {
        let m = self.mats.toy.clone();
        self.geo(g, &m, at)
    }

    pub fn avatar(&mut self, spec: &AvatarSpec, at: Transform) -> Entity {
        avatar::build::spawn(self, spec, at, false)
    }

    pub fn avatar_playing(&mut self, spec: &AvatarSpec, at: Transform, anim: avatar::Anim, phase: f32) -> Entity {
        let e = self.avatar(spec, at);
        self.commands.entity(e).insert(avatar::AvatarAnim::new(anim, phase));
        e
    }

    /// Entidad vacía de la que cuelga una escena.
    pub fn root(&mut self, at: Transform) -> Entity {
        self.commands.spawn((at, Visibility::default())).id()
    }

    pub fn adopt(&mut self, parent: Entity, children: &[Entity]) {
        self.commands.entity(parent).add_children(children);
    }

    /// Plano vertical con degradado (de abajo a arriba), sin iluminación.
    pub fn gradient_backdrop(&mut self, size: Vec2, stops: &[(f32, Color)], at: Transform) -> Entity {
        let image = self.images.add(gradient_image(stops));
        let material = self.materials.add(StandardMaterial {
            base_color_texture: Some(image),
            unlit: true,
            fog_enabled: false,
            cull_mode: None,
            ..default()
        });
        let mesh = self.meshes.add(Rectangle::from_size(size));
        self.commands
            .spawn((Mesh3d(mesh), MeshMaterial3d(material), at, bevy::light::NotShadowCaster))
            .id()
    }
}

fn gradient_image(stops: &[(f32, Color)]) -> Image {
    const H: u32 = 256;
    let mut data = Vec::with_capacity(H as usize * 4);
    for y in 0..H {
        let v = 1.0 - y as f32 / (H - 1) as f32;
        let i = stops.iter().rposition(|s| s.0 <= v).unwrap_or(0).min(stops.len() - 2);
        let (a, b) = (stops[i], stops[i + 1]);
        let c = crate::geo::mix(a.1, b.1, ((v - a.0) / (b.0 - a.0)).clamp(0.0, 1.0)).to_srgba();
        data.extend(c.to_u8_array());
    }
    Image::new(
        Extent3d { width: 1, height: H, depth_or_array_layers: 1 },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    )
}

/// Se ejecuta al construir la app, antes de cualquier `Startup`.
pub fn install_assets(app: &mut App) {
    let world = app.world_mut();
    let mut fonts = world.resource_mut::<Assets<Font>>();
    for (id, bytes) in [
        (AssetId::default(), FONT_MEDIUM_BYTES),
        (BOLD.id(), FONT_BOLD_BYTES),
    ] {
        let font = Font::try_from_bytes(bytes.to_vec()).expect("la fuente incluida es válida");
        fonts.insert(id, font).expect("identificador de fuente fijo");
    }

    let mut m = world.resource_mut::<Assets<StandardMaterial>>();
    let toy = StandardMaterial { perceptual_roughness: 0.48, reflectance: 0.42, ..default() };
    let mats = Mats {
        mirror: m.add(StandardMaterial { cull_mode: Some(Face::Front), ..toy.clone() }),
        gloss: m.add(StandardMaterial { perceptual_roughness: 0.16, reflectance: 0.6, ..default() }),
        matte: m.add(StandardMaterial { perceptual_roughness: 0.95, reflectance: 0.15, ..default() }),
        glow: m.add(StandardMaterial { unlit: true, ..default() }),
        glass: m.add(StandardMaterial {
            base_color: Color::srgba(1.0, 1.0, 1.0, 0.32),
            alpha_mode: AlphaMode::Blend,
            perceptual_roughness: 0.08,
            reflectance: 0.9,
            ..default()
        }),
        water: m.add(StandardMaterial { perceptual_roughness: 0.22, reflectance: 0.5, ..default() }),
        floor: m.add(StandardMaterial {
            base_color: Color::srgba(1.0, 1.0, 1.0, 0.84),
            alpha_mode: AlphaMode::Blend,
            perceptual_roughness: 0.35,
            ..default()
        }),
        gold: m.add(StandardMaterial {
            perceptual_roughness: 0.25,
            metallic: 0.35,
            reflectance: 0.8,
            ..default()
        }),
        toy: m.add(toy),
    };
    world.insert_resource(mats);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_fonts_load() {
        for bytes in [FONT_MEDIUM_BYTES, FONT_BOLD_BYTES] {
            assert!(Font::try_from_bytes(bytes.to_vec()).is_ok());
        }
    }
}
