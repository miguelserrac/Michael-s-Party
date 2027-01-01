//! Recursos compartidos (materiales, fuentes, imágenes) y `Kit`, el parámetro de
//! sistema con el que cualquier módulo crea objetos 3D.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;

use bevy::asset::{AssetId, RenderAssetUsages, uuid_handle};
use bevy::ecs::system::SystemParam;
use bevy::light::NotShadowCaster;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::text::{FontAtlasKey, FontAtlasSet, TextLayoutInfo};
use bevy::time::common_conditions::on_real_timer;

use crate::avatar::{self, AvatarSpec};
use crate::board::art::{self, TileArt};
use crate::geo::Geo;
use crate::shelf::{Lent, Moment, SPARE, Shelf};
use crate::state::Screen;
use crate::surface::{Kind, Maker, Surface};
use crate::textures;

/// Peso de títulos y números. El de los textos, `Medium`, es la fuente por defecto de la app.
pub const BOLD: Handle<Font> = uuid_handle!("5d2f8f0a-7c1e-4b57-9a55-3c1f8e1a7b01");

/// Outfit, geométrica y limpia. El PC y los móviles usan exactamente estos dos archivos.
pub const FONT_MEDIUM_BYTES: &[u8] = include_bytes!("../assets/fonts/Outfit-Medium.ttf");
pub const FONT_BOLD_BYTES: &[u8] = include_bytes!("../assets/fonts/Outfit-ExtraBold.ttf");

#[derive(Resource, Clone)]
pub struct Mats {
    /// Superficie mate con textura y color por vértice: el material de casi todo.
    pub toy: Handle<Surface>,
    /// Igual que `toy`, para reflejos (geometría volteada en Y).
    pub mirror: Handle<Surface>,
    pub terrain: Handle<Surface>,
    /// Mar: el rojo de cada vértice es la profundidad.
    pub sea: Handle<Surface>,
    pub waterfall: Handle<Surface>,
    pub lava: Handle<Surface>,
    /// Esmalte satinado para dados, peanas y relojes.
    pub satin: Handle<StandardMaterial>,
    /// Sin iluminación, para fondos, brillos y confeti.
    pub glow: Handle<StandardMaterial>,
    pub glass: Handle<StandardMaterial>,
    /// Suelo blanco pulido, algo transparente para dejar ver los reflejos.
    pub floor: Handle<StandardMaterial>,
    pub gold: Handle<StandardMaterial>,
    maker: Maker,
}

impl Mats {
    /// Superficie mate con un dibujo propio, para mallas con `Geo::map_uv`.
    pub fn painted(&self, image: Handle<Image>, mirrored: bool) -> Surface {
        self.maker.prop(mirrored, Some(image))
    }
}

#[derive(SystemParam)]
pub struct Kit<'w, 's> {
    pub commands: Commands<'w, 's>,
    pub meshes: ResMut<'w, Assets<Mesh>>,
    pub materials: ResMut<'w, Assets<StandardMaterial>>,
    pub surfaces: ResMut<'w, Assets<Surface>>,
    pub images: ResMut<'w, Assets<Image>>,
    pub mats: Res<'w, Mats>,
    pub faces: ResMut<'w, avatar::face::FaceCache>,
    /// Dibujos de las casillas de Isla Aventura.
    pub art: Res<'w, TileArt>,
    cache: ResMut<'w, MeshCache>,
}

/// Objeto cuya malla va en trozos: los dibujan sus hijos.
#[derive(Component)]
struct Pieces;

/// Si no da sombra, no la da ninguno de sus trozos.
fn no_shadow(e: On<Add, NotShadowCaster>, whole: Query<&Children, With<Pieces>>, mut commands: Commands) {
    for part in whole.get(e.entity).into_iter().flatten() {
        commands.entity(*part).insert(NotShadowCaster);
    }
}

/// Mallas y materiales que se reutilizan al volver a una escena.
#[derive(Resource, Default, Clone)]
struct MeshCache {
    meshes: Shelf<(&'static str, usize), Handle<Mesh>>,
    /// Mallas enormes, en trozos.
    parts: Shelf<(&'static str, usize), Vec<Handle<Mesh>>>,
    /// Materiales con nombre: translúcidos, haces de luz…
    materials: Shelf<(&'static str, [u8; 4]), Handle<StandardMaterial>>,
    /// Materiales lisos de partículas, uno por color.
    paints: Shelf<([u8; 4], bool), Handle<StandardMaterial>>,
    /// Láminas de identificador fijo ya pintadas, y cuál de sus variantes.
    prints: Shelf<(AssetId<Image>, usize), Print>,
    /// Es la copia de un ensayo.
    rehearsing: bool,
}

/// Una lámina de identificador fijo. Nadie lleva la cuenta de quién la usa, así que se mira quién
/// la lleva puesta; quien la vaya a estrenar se queda con una copia del resguardo.
#[derive(Clone, Default)]
struct Print {
    worn: bool,
    ticket: Arc<()>,
}

impl Lent for Print {
    fn lent_beyond(&self, shelves: usize) -> bool {
        self.worn || Arc::strong_count(&self.ticket) > shelves
    }
}

/// Copia de todo lo que necesita `Kit`, para montar una escena en otro mundo (`rehearsal.rs`).
#[derive(Clone)]
pub struct Shelves {
    mats: Mats,
    art: TileArt,
    faces: avatar::face::FaceCache,
    cache: MeshCache,
}

impl Shelves {
    pub fn furnish(self, w: &mut World) {
        w.init_resource::<Assets<Mesh>>();
        w.init_resource::<Assets<Image>>();
        w.init_resource::<Assets<Surface>>();
        w.init_resource::<Assets<StandardMaterial>>();
        w.insert_resource(self.mats);
        w.insert_resource(self.art);
        w.insert_resource(self.faces);
        w.insert_resource(MeshCache { rehearsing: true, ..self.cache });
    }
}

/// Lo que se coloca como mucho en un fotograma, en bytes.
const LOAD: usize = 8 << 20;

/// Lo siguiente de la lista, si aún hay sitio en este fotograma.
pub fn take<T>(list: &mut Vec<T>, room: &mut usize, weight: impl Fn(&T) -> usize) -> Option<T> {
    let next = if *room > 0 { list.pop()? } else { return None };
    *room = room.saturating_sub(weight(&next));
    Some(next)
}

pub fn weight(i: &Image) -> usize {
    i.data.as_ref().map_or(0, Vec::len)
}

pub fn bulk(m: &Mesh) -> usize {
    m.get_vertex_buffer_size() + m.indices().map_or(0, |i| i.len() * 2)
}

/// Nombre y variante de una malla.
type Name = (&'static str, usize);

/// Lo que se ha construido en otro mundo y aquí aún no estaba.
#[derive(Default)]
pub struct Goods {
    meshes: Vec<(Name, Mesh)>,
    parts: Vec<(Name, Vec<Mesh>)>,
    prints: Vec<(AssetId<Image>, usize, Image)>,
    /// Los materiales de identificador fijo que las llevan.
    inks: Vec<(AssetId<StandardMaterial>, StandardMaterial)>,
    cast: avatar::face::Cast,
    /// Lo que ya estaba hecho y también usa.
    reused: (Vec<(Name, Handle<Mesh>)>, Vec<(Name, Vec<Handle<Mesh>>)>),
    /// Una vez colocado, se sujeta para que nadie lo recoja antes de usarlo.
    held: Vec<UntypedHandle>,
    tickets: Vec<Arc<()>>,
    /// Decorados enteros que ha traído.
    brought: Vec<(&'static str, usize)>,
}

impl Goods {
    pub fn collect(w: &mut World, known: &Shelves) -> Self {
        let cast = avatar::face::Cast::collect(w, &known.faces);
        let Some(made) = w.remove_resource::<MeshCache>() else { return default() };
        // Lo que ya estaba hecho también hace falta: que no lo suelten antes de estrenar la escena.
        let reused = (made.meshes.reused(&known.cache.meshes), made.parts.reused(&known.cache.parts));
        let mut all = w.resource_mut::<Assets<Mesh>>();
        let meshes = made.meshes.news(&known.cache.meshes).into_iter().filter_map(|(k, h)| Some((k, all.remove(&h)?))).collect();
        let parts = made.parts.news(&known.cache.parts).into_iter().filter_map(|(k, v)| Some((k, v.iter().map(|h| all.remove(h)).collect::<Option<_>>()?))).collect();
        let mut images = w.resource_mut::<Assets<Image>>();
        let prints: Vec<_> = made.prints.news(&known.cache.prints).into_iter().filter_map(|((id, kind), _)| Some((id, kind, images.remove(id)?))).collect();
        let mut inks = vec![];
        if !prints.is_empty() {
            let mut all = w.resource_mut::<Assets<StandardMaterial>>();
            let ids: Vec<_> = all.ids().filter(|id| matches!(id, AssetId::Uuid { .. })).collect();
            inks.extend(ids.into_iter().filter_map(|id| Some((id, all.remove(id)?))));
        }
        Self { meshes, parts, prints, inks, cast, reused, ..default() }
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.meshes.len() + self.parts.len() + self.prints.len() + self.cast.len()
    }

    /// Coloca un poco cada vez, para que la tarjeta gráfica no lo reciba todo en el mismo
    /// fotograma. Devuelve si ya está todo.
    pub fn unpack(&mut self, kit: &mut Kit) -> bool {
        let mut room = LOAD;
        {
            let (cache, old) = (&mut *kit.cache, std::mem::take(&mut self.reused));
            self.held.extend(cache.meshes.put_back(old.0).chain(cache.parts.put_back(old.1).flatten()).map(Handle::untyped));
        }
        self.cast.unpack(kit, &mut room, &mut self.held);
        while let Some((id, kind, image)) = take(&mut self.prints, &mut room, |p| weight(&p.2)) {
            if !kit.printed(id, kind) {
                kit.print(id, kind, image);
                // El material de una lámina nueva se renueva con ella, o seguiría enseñando la anterior.
                for (k, m) in self.inks.iter().filter(|(_, m)| m.base_color_texture.as_ref().is_some_and(|t| t.id() == id)) {
                    kit.materials.insert(*k, m.clone()).ok();
                }
            }
            self.tickets.extend(kit.cache.prints.get(&(id, kind)).map(|p| p.ticket));
        }
        let (cache, meshes) = (&mut *kit.cache, &mut *kit.meshes);
        while let Some((k, m)) = take(&mut self.meshes, &mut room, |m| bulk(&m.1)) {
            self.held.push(cache.meshes.get_or(k, || meshes.add(m)).untyped());
        }
        while let Some((k, v)) = take(&mut self.parts, &mut room, |p| p.1.iter().map(bulk).sum()) {
            self.brought.push(k);
            self.held.extend(cache.parts.get_or(k, || v.into_iter().map(|m| meshes.add(m)).collect()).into_iter().map(Handle::untyped));
        }
        // Si queda sitio, es que no quedaba nada.
        room > 0
    }

    /// Lo que ha traído era para una sola vez: sus decorados no esperan a que alguien los recoja.
    pub fn discard(self, kit: &mut Kit) {
        drop(self.held);
        self.brought.iter().for_each(|k| kit.cache.parts.discard(k));
    }
}

/// Una vez por segundo se suelta lo que ya no usa nadie.
fn sweep(now: Res<Moment>, mut cache: ResMut<MeshCache>, mut faces: ResMut<avatar::face::FaceCache>) {
    cache.meshes.sweep(*now);
    cache.parts.sweep(*now);
    cache.materials.sweep(*now);
    cache.paints.sweep(*now);
    faces.sweep(*now);
}

/// Lo mismo con las láminas de identificador fijo, que van con sus materiales.
fn sweep_prints(now: Res<Moment>, mut cache: ResMut<MeshCache>, worn: Query<&MeshMaterial3d<StandardMaterial>>, mut images: ResMut<Assets<Image>>, mut materials: ResMut<Assets<StandardMaterial>>) {
    let skins: HashSet<_> = worn.iter().filter(|m| m.is_uuid()).map(|m| m.id()).collect();
    let paper: HashSet<_> = skins.into_iter().filter_map(|m| Some(materials.get(m)?.base_color_texture.as_ref()?.id())).collect();
    cache.prints.each(|k, p| p.worn = paper.contains(&k.0));
    for (id, _) in cache.prints.sweep(*now) {
        images.remove(id);
        let inks: Vec<_> = materials.iter().filter(|(_, m)| m.base_color_texture.as_ref().is_some_and(|t| t.id() == id)).map(|m| m.0).collect();
        inks.into_iter().for_each(|m| { materials.remove(m); });
    }
}

/// Y con las letras: Bevy guarda una textura por cada tamaño de texto que haya salido alguna vez.
/// En los menús se sueltan las que no usa ningún rótulo.
fn sweep_letters(time: Res<Time<Real>>, screen: Res<State<Screen>>, texts: Query<&TextLayoutInfo>, mut sheets: ResMut<FontAtlasSet>, mut seen: Local<HashMap<FontAtlasKey, f32>>) {
    if screen.get().in_game() {
        return;
    }
    let now = time.elapsed_secs();
    let used: HashSet<_> = texts.iter().flat_map(|t| &t.glyphs).map(|g| g.atlas_info.texture).collect();
    sheets.retain(|key, pages| {
        let last = seen.entry(*key).or_insert(now);
        if pages.iter().any(|p| used.contains(&p.texture.id())) {
            *last = now;
        }
        now - *last < SPARE
    });
    seen.retain(|key, _| sheets.contains_key(key));
}

impl Kit<'_, '_> {
    pub fn shelves(&self) -> Shelves {
        Shelves { mats: self.mats.clone(), art: self.art.clone(), faces: self.faces.clone(), cache: self.cache.clone() }
    }

    pub fn geo<M: Material>(&mut self, g: Geo, mat: &Handle<M>, at: Transform) -> Entity {
        if g.sprawls() {
            let parts = g.split().into_iter().map(|g| self.meshes.add(g.build())).collect();
            return self.pieces(parts, mat, at);
        }
        let mesh = self.meshes.add(g.build());
        self.commands.spawn((Mesh3d(mesh), MeshMaterial3d(mat.clone()), at)).id()
    }

    /// Un objeto hecho de varias mallas con el mismo material.
    fn pieces<M: Material>(&mut self, parts: Vec<Handle<Mesh>>, mat: &Handle<M>, at: Transform) -> Entity {
        let kids: Vec<_> = parts.into_iter().map(|m| (Mesh3d(m), MeshMaterial3d(mat.clone()), Transform::IDENTITY)).collect();
        self.commands.spawn((Pieces, at, Visibility::default())).with_children(|c| kids.into_iter().for_each(|k| { c.spawn(k); })).id()
    }

    /// Decorado grande con nombre, del material mate del juego. Se construye una sola vez para cada
    /// `kind`, así que no puede llevar nada al azar; el ensayo lo deja hecho antes de entrar.
    pub fn scenery(&mut self, name: &'static str, kind: usize, make: impl Fn() -> Geo) -> Entity {
        let parts = self.cached_parts(name, kind, make);
        let toy = self.mats.toy.clone();
        self.pieces(parts, &toy, Transform::IDENTITY)
    }

    /// Malla con nombre que solo se construye la primera vez.
    pub fn cached(&mut self, name: &'static str, make: impl FnOnce() -> Geo) -> Handle<Mesh> {
        self.cached_kind(name, 0, make)
    }

    /// Lo mismo, para una malla con unas cuantas variantes.
    pub fn cached_kind(&mut self, name: &'static str, kind: usize, make: impl FnOnce() -> Geo) -> Handle<Mesh> {
        let meshes = &mut self.meshes;
        self.cache.meshes.get_or((name, kind), || meshes.add(make().build()))
    }

    /// Malla enorme con nombre, partida en trozos: se dibujan solo los que se ven.
    pub fn cached_parts(&mut self, name: &'static str, kind: usize, make: impl FnOnce() -> Geo) -> Vec<Handle<Mesh>> {
        let meshes = &mut self.meshes;
        self.cache.parts.get_or((name, kind), || make().split().into_iter().map(|g| meshes.add(g.build())).collect())
    }

    /// ¿Está ya pintada esta lámina de identificador fijo, y es esta variante?
    pub fn printed(&mut self, id: impl Into<AssetId<Image>>, kind: usize) -> bool {
        self.cache.prints.touch(&(id.into(), kind))
    }

    /// Guarda una lámina grande de identificador fijo, que se pinta una sola vez (`printed`).
    pub fn print(&mut self, id: impl Into<AssetId<Image>>, kind: usize, image: Image) {
        let id = id.into();
        self.images.insert(id, image).ok();
        self.cache.prints.drop_if(|k| k.0 == id);
        self.cache.prints.get_or((id, kind), Print::default);
    }

    /// Material con nombre y color que solo se crea la primera vez.
    pub fn material(&mut self, name: &'static str, c: Color, make: impl FnOnce(Color) -> StandardMaterial) -> Handle<StandardMaterial> {
        let materials = &mut self.materials;
        self.cache.materials.get_or((name, c.to_srgba().to_u8_array()), || materials.add(make(c)))
    }

    /// Material liso y mate de un color, compartido por todo el que lo pida.
    pub fn paint(&mut self, c: Color, unlit: bool) -> Handle<StandardMaterial> {
        let materials = &mut self.materials;
        let make = || materials.add(StandardMaterial { base_color: c, unlit, perceptual_roughness: 1.0, reflectance: 0.05, ..default() });
        self.cache.paints.get_or((c.to_srgba().to_u8_array(), unlit), make)
    }

    /// Bola de radio 1 para humo, polvo, chispas y salpicaduras.
    pub fn ball(&mut self) -> Handle<Mesh> {
        self.cached("bola", || {
            let mut g = Geo::new();
            g.ellipsoid_res(Vec3::ZERO, Vec3::ONE, Color::WHITE, 14, 9);
            g
        })
    }

    pub fn toy(&mut self, g: Geo, at: Transform) -> Entity {
        let m = self.mats.toy.clone();
        self.geo(g, &m, at)
    }

    /// Quienes saldrán después de montar la escena: el ensayo les deja hechos la cara y el cuerpo.
    /// Fuera de él no hace nada, y cada cual se viste al salir.
    pub fn backstage(&mut self, who: impl IntoIterator<Item = AvatarSpec>) {
        if self.cache.rehearsing {
            who.into_iter().for_each(|s| { avatar::build::dress(self, &s, false); });
        }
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
    /// Telón con degradado; `gain` mayor que 1 compensa el revelado de las escenas de día.
    pub fn gradient_backdrop(&mut self, size: Vec2, stops: &[(f32, Color)], gain: f32, at: Transform) -> Entity {
        let image = self.images.add(gradient_image(stops));
        let material = self.materials.add(StandardMaterial {
            base_color: Color::LinearRgba(LinearRgba::rgb(gain, gain, gain)),
            base_color_texture: Some(image),
            unlit: true,
            fog_enabled: false,
            cull_mode: None,
            ..default()
        });
        let mesh = self.meshes.add(Rectangle::from_size(size));
        self.commands
            .spawn((Mesh3d(mesh), MeshMaterial3d(material), at, NotShadowCaster))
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

    let maker = Maker(world.resource_mut::<Assets<Image>>().add(textures::atlas()));
    let mut f = world.resource_mut::<Assets<Surface>>();
    let mut of = |k| f.add(maker.surface(k, StandardMaterial::default()));
    let [toy, terrain, sea, waterfall, lava] = [Kind::Prop, Kind::Terrain, Kind::Water, Kind::Waterfall, Kind::Lava].map(&mut of);
    let mirror = f.add(maker.prop(true, None));
    let mut m = world.resource_mut::<Assets<StandardMaterial>>();
    let mats = Mats {
        toy, mirror, terrain, sea, waterfall, lava,
        satin: m.add(StandardMaterial { perceptual_roughness: 0.6, reflectance: 0.25, ..default() }),
        glow: m.add(StandardMaterial { unlit: true, fog_enabled: false, ..default() }),
        glass: m.add(StandardMaterial {
            base_color: Color::srgba(1.0, 1.0, 1.0, 0.32),
            alpha_mode: AlphaMode::Blend,
            perceptual_roughness: 0.2,
            reflectance: 0.6,
            ..default()
        }),
        floor: m.add(StandardMaterial {
            base_color: Color::srgba(1.0, 1.0, 1.0, 0.84),
            alpha_mode: AlphaMode::Blend,
            perceptual_roughness: 0.5,
            ..default()
        }),
        gold: m.add(StandardMaterial { perceptual_roughness: 0.42, metallic: 0.45, reflectance: 0.6, ..default() }),
        maker,
    };
    world.insert_resource(mats);
    world.init_resource::<avatar::face::FaceCache>();
    world.init_resource::<MeshCache>();
    app.add_systems(Update, ((sweep, sweep_prints).chain(), sweep_letters).run_if(on_real_timer(Duration::from_secs(1)))).add_observer(no_shadow);
    art::install(app);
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

    /// Los dos pesos son de la misma familia: cada estilo pide el que de verdad trae su archivo,
    /// y los dos llevan todas las letras del español.
    #[test]
    fn each_style_asks_for_the_weight_it_ships() {
        use crate::ui::widgets::{bold, font};
        for (bytes, style, weight) in [(FONT_MEDIUM_BYTES, font(20.0), 500), (FONT_BOLD_BYTES, bold(20.0), 800)] {
            let face = ttf_parser::Face::parse(bytes, 0).unwrap();
            assert_eq!((face.weight().to_number(), style.weight.0), (weight, weight));
            assert!("áéíóúüñÁÉÍÓÚÜÑ¿¡ºª«»→←↑↓½×".chars().all(|c| face.glyph_index(c).is_some()));
        }
    }
}
