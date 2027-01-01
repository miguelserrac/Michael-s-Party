//! Fotomatón 3D: renderiza a textura retratos de avatares y miniaturas de cada modo,
//! para usarlos como imágenes en la interfaz sin incluir ningún archivo gráfico.

use std::collections::{HashMap, VecDeque};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use bevy::asset::RenderAssetUsages;
use bevy::camera::RenderTarget;
use bevy::core_pipeline::tonemapping::Tonemapping;
use bevy::ecs::system::{RunSystemOnce, SystemParam};
use bevy::prelude::*;
use bevy::render::render_resource::{PipelineCache, TextureFormat};
use bevy::render::{Render, RenderApp};
use bevy::tasks::Task;

use crate::avatar::{Anim, AvatarSpec, spec};
use crate::catalog::Mode;
use crate::geo::*;
use crate::kit::{Goods, Kit};
use crate::minigames::MinigameId;
use crate::props;
use crate::rehearsal::{Rehearsal, behind_the_scenes, finished};
use crate::shelf::Lent;
use crate::state::{PLAYER_COLORS, Screen};
use crate::transition::Transit;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Key {
    Portrait(crate::avatar::spec::Look, bool),
    /// Solo la cabeza, para verla de lejos.
    Mug(crate::avatar::spec::Look, bool),
    Mode(Mode),
    Minigame(MinigameId),
}

#[derive(Clone)]
struct Job {
    key: Key,
    spec: Option<AvatarSpec>,
    image: Handle<Image>,
    /// Se está viendo en pantalla: pasa delante de las demás.
    urgent: bool,
}

impl Job {
    /// Tarjetas y caras de la casa: son muchas y pesadas, y se montan antes en otro hilo. El
    /// retrato de alguien se hace en el acto.
    fn heavy(&self) -> bool {
        self.spec.is_none() || matches!(self.image, Handle::Uuid(..))
    }

    /// Una cara que alguien está esperando: no puede quedarse para la vuelta al menú.
    fn due(&self) -> bool {
        self.spec.is_some() && self.urgent
    }
}

/// Foto en marcha.
struct Pose {
    /// Fotogramas que le faltan.
    frames: u32,
    entities: Vec<Entity>,
    /// Lo que se construyó para ella, hasta que acaba.
    goods: Goods,
}

#[derive(Resource, Default)]
struct Shots {
    /// Cada imagen, con el turno en que se pidió por última vez.
    ready: HashMap<Key, (Handle<Image>, u64)>,
    turn: u64,
    queue: VecDeque<Job>,
    /// La que se está montando en otro hilo.
    building: Option<(Job, Task<Goods>)>,
    /// La que ya está montada y se va trayendo.
    arriving: Option<(Job, Goods)>,
    active: Vec<Pose>,
    /// Lo que ya ha salido en su foto y se puede tirar.
    spent: Vec<Goods>,
    lot: u32,
    taken: usize,
}

/// Retratos que se guardan aunque no estén en pantalla, por si vuelven a salir.
const ALBUM: usize = 48;

impl Shots {
    /// Olvida los retratos más antiguos que no se ven en ningún sitio.
    fn tidy(&mut self) {
        let mut old: Vec<(u64, Key)> = self.ready.iter().filter(|(k, (h, _))| matches!(k, Key::Portrait(..) | Key::Mug(..)) && !h.lent()).map(|(k, v)| (v.1, k.clone())).collect();
        if old.len() > ALBUM {
            old.sort_by_key(|o| o.0);
            old.iter().take(old.len() - ALBUM).for_each(|o| { self.ready.remove(&o.1); });
        }
    }
}

/// Imagen con avatares en vivo para la tarjeta "Fiesta en casa".
#[derive(Resource)]
struct HomeParty {
    image: Handle<Image>,
}

/// Primer plano de cada avatar de la casa, con un nombre fijo: hay miniaturas que los llevan
/// pintados.
pub fn cast_mug(i: usize) -> Handle<Image> {
    Handle::Uuid(bevy::asset::uuid::Uuid::from_u128(0x6b1e_5a10_2f44_4c0e_9d3a_51b1_6000_0100 + i as u128), std::marker::PhantomData)
}

/// Tamaño de las fotos de las tarjetas: 8:5, con margen para una tele grande.
pub const CARD: UVec2 = UVec2::new(480, 300);

/// Acceso a las imágenes del fotomatón. Pedir una que no existe la encarga.
#[derive(SystemParam)]
pub struct Photos<'w> {
    shots: ResMut<'w, Shots>,
    // El servidor admite imágenes sin acceso exclusivo: así convive con `Kit`.
    assets: Res<'w, AssetServer>,
    home: Res<'w, HomeParty>,
}

impl Photos<'_> {
    pub fn portrait(&mut self, spec: &AvatarSpec) -> Handle<Image> {
        self.get(Key::Portrait(spec.look_key(), spec.is_michael()), Some(spec), UVec2::splat(192))
    }

    /// Primer plano de la cara, sombrero incluido: para fichas y bolas que se miran desde el sofá.
    pub fn mug(&mut self, spec: &AvatarSpec) -> Handle<Image> {
        self.get(Key::Mug(spec.look_key(), spec.is_michael()), Some(spec), UVec2::splat(256))
    }

    pub fn mode(&mut self, m: Mode) -> Handle<Image> {
        self.get(Key::Mode(m), None, CARD)
    }

    pub fn minigame(&mut self, m: MinigameId) -> Handle<Image> {
        self.get(Key::Minigame(m), None, CARD)
    }

    pub fn home_party(&self) -> Handle<Image> {
        self.home.image.clone()
    }

    fn get(&mut self, key: Key, spec: Option<&AvatarSpec>, size: UVec2) -> Handle<Image> {
        let shots = &mut *self.shots;
        shots.turn += 1;
        if let Some((h, turn)) = shots.ready.get_mut(&key) {
            *turn = shots.turn;
            if let Some(j) = shots.queue.iter_mut().find(|j| j.key == key) {
                j.urgent = true;
            }
            return h.clone();
        }
        let image = self.assets.add(target(size));
        shots.tidy();
        shots.ready.insert(key.clone(), (image.clone(), shots.turn));
        let job = Job { key, spec: spec.cloned(), image: image.clone(), urgent: false };
        // Los retratos se ven en cuanto se piden: pasan delante de las miniaturas.
        if job.spec.is_some() { self.shots.queue.push_front(job) } else { self.shots.queue.push_back(job) }
        image
    }
}

/// Un fotomatón que no hace fotos, para los ensayos: basta con que dé imágenes a quien las pida.
pub fn stand_in(w: &mut World, assets: AssetServer) {
    w.insert_resource(HomeParty { image: default() });
    w.insert_resource(assets);
    w.init_resource::<Shots>();
}

/// Una imagen en la que fotografiar. Solo la ve la tarjeta gráfica: no se guarda copia aquí.
fn target(size: UVec2) -> Image {
    Image { asset_usage: RenderAssetUsages::RENDER_WORLD, ..Image::new_target_texture(size.x, size.y, TextureFormat::Rgba8UnormSrgb, None) }
}

pub struct BoothPlugin;

impl Plugin for BoothPlugin {
    fn build(&self, app: &mut App) {
        let image = app.world_mut().resource_mut::<Assets<Image>>().add(target(UVec2::new(760, 240)));
        // Los de la casa van delante: cuando se monta una tarjeta, sus caras ya están.
        let mut shots = Shots::default();
        for (i, spec) in spec::presets().into_iter().enumerate() {
            app.world_mut().resource_mut::<Assets<Image>>().insert(&cast_mug(i), target(UVec2::splat(256))).ok();
            let key = Key::Mug(spec.look_key(), false);
            shots.ready.insert(key.clone(), (cast_mug(i), 0));
            shots.queue.push_back(Job { key, spec: Some(spec), image: cast_mug(i), urgent: false });
        }
        app.insert_resource(HomeParty { image })
            .insert_resource(shots)
            .init_resource::<Compiling>()
            .add_systems(Startup, |mut photos: Photos| {
                // Se encargan todas al arrancar, mientras se ve la portada.
                for m in Mode::all() {
                    photos.mode(m);
                }
                for m in MinigameId::ALL {
                    photos.minigame(m);
                }
            })
            .add_systems(Update, process)
            .add_systems(OnEnter(Screen::MainMenu), home_party);
        let compiling = app.world().resource::<Compiling>().clone();
        if let Some(render) = app.get_sub_app_mut(RenderApp) {
            render.insert_resource(compiling).add_systems(Render, |cache: Res<PipelineCache>, c: Res<Compiling>| {
                c.0.store(cache.waiting_pipelines().count(), Ordering::Relaxed);
            });
        }
    }
}

/// ¿Están ya hechas todas las fotos?
#[cfg(test)]
pub fn all_taken(w: &World) -> bool {
    let s = w.resource::<Shots>();
    s.queue.is_empty() && s.building.is_none() && s.arriving.is_none() && s.active.is_empty()
}

/// Retratos que alguien ha pedido y todavía no se han hecho.
#[cfg(test)]
pub fn faces_due(w: &World) -> usize {
    let s = w.resource::<Shots>();
    s.queue.iter().filter(|j| j.due()).count() + usize::from(s.building.is_some() || s.arriving.is_some())
}

/// Deja solo los retratos: las capturas que no enseñan tarjetas no las esperan.
#[cfg(test)]
pub fn skip_cards(world: &mut World) {
    world.resource_mut::<Shots>().queue.retain(|j| matches!(j.key, Key::Portrait(..) | Key::Mug(..)));
}

/// Fotogramas que se deja encendida cada cámara: margen para subir mallas a la GPU.
const EXPOSURE: u32 = 5;
const PARALLEL: usize = 3;

/// Materiales que la tarjeta gráfica aún está compilando. Una foto hecha antes de tiempo
/// saldría vacía, así que las cámaras esperan.
#[derive(Resource, Clone, Default)]
struct Compiling(Arc<AtomicUsize>);

fn process(mut shots: ResMut<Shots>, compiling: Res<Compiling>, screen: Res<State<Screen>>, transit: Res<Transit>, rehearsal: Res<Rehearsal>, mut waited: Local<u32>, mut kit: Kit) {
    let shots = &mut *shots;
    let busy = compiling.0.load(Ordering::Relaxed) > 0;
    *waited = if busy { *waited + 1 } else { 0 };
    // Con un tope, por si algún material no llegase a compilar nunca.
    if !busy || *waited > 900 {
        shots.active.iter_mut().for_each(|a| a.frames = a.frames.saturating_sub(1));
    }
    shots.spent.drain(..).for_each(|g| g.discard(&mut kit));
    for done in shots.active.extract_if(.., |a| a.frames == 0) {
        done.entities.iter().for_each(|e| kit.commands.entity(*e).despawn());
        shots.spent.push(done.goods);
    }
    // Los retratos se ven en cuanto se piden.
    while shots.active.len() < PARALLEL {
        // Una imagen recién encargada tarda un fotograma en existir.
        let Some(next) = shots.queue.iter().position(|j| !j.heavy() && kit.images.contains(&j.image)) else { break };
        let Some(job) = shots.queue.remove(next) else { break };
        shots.pose(&mut kit, job, default());
    }
    // Las tarjetas, de una en una y sin molestar: se levantan en otro hilo y aquí solo se colocan.
    if let Some((job, task)) = &mut shots.building {
        if let Some(goods) = finished(task) {
            shots.arriving = Some((job.clone(), goods));
            shots.building = None;
        }
    } else if let Some((_, goods)) = &mut shots.arriving {
        if goods.unpack(&mut kit) && let Some((job, goods)) = shots.arriving.take() {
            shots.pose(&mut kit, job, goods);
        }
    } else if shots.active.len() < PARALLEL {
        let of = |f: fn(&Job) -> bool| shots.queue.iter().position(|j| f(j) && kit.images.contains(&j.image));
        let calm = !screen.get().in_game() && transit.idle() && !rehearsal.rehearsing();
        let next = of(Job::due).or_else(|| of(|j| j.urgent).filter(|_| calm)).or_else(|| of(|_| true).filter(|_| calm));
        let Some(job) = next.and_then(|i| shots.queue.remove(i)) else { return };
        let sketch = job.clone();
        let task = behind_the_scenes(kit.shelves(), move |w| {
            w.run_system_once(move |mut kit: Kit| { stage(&mut kit, Vec3::ZERO, &sketch); }).ok();
        });
        shots.building = Some((job, task));
    }
}

impl Shots {
    /// Monta la escena de una foto y enciende su cámara.
    fn pose(&mut self, kit: &mut Kit, job: Job, goods: Goods) {
        // Cada foto se monta lejos de todo lo demás, en una parcela distinta.
        self.lot = (self.lot + 1) % 16;
        // La isla, con su mar hasta el horizonte, se aparta para no colarse en las vecinas.
        let isle = matches!(job.key, Key::Mode(Mode::Island));
        let origin = Vec3::new(1000.0 + 400.0 * self.lot as f32, -900.0, if isle { 900.0 } else { 0.0 });
        let entities = stage(kit, origin, &job);
        // Las primeras coinciden con la carga del juego y necesitan más margen.
        let frames = if self.taken < PARALLEL { 30 } else { EXPOSURE };
        self.taken += 1;
        self.active.push(Pose { frames, entities, goods });
    }
}

fn camera(kit: &mut Kit, origin: Vec3, eye: Vec3, look: Vec3, fov: f32, image: Handle<Image>, clear: Color, far: f32) -> Entity {
    kit.commands
        .spawn((
            Camera3d::default(),
            Camera { order: -10, clear_color: ClearColorConfig::Custom(clear), ..default() },
            RenderTarget::Image(image.into()),
            Projection::Perspective(PerspectiveProjection { fov, far, ..default() }),
            Tonemapping::None,
            Transform::from_translation(origin + eye).looking_at(origin + look, Vec3::Y),
        ))
        .id()
}

fn stage(kit: &mut Kit, origin: Vec3, job: &Job) -> Vec<Entity> {
    let root = kit.root(Transform::from_translation(origin));
    let mut kids = Vec::new();
    let (eye, look, fov, clear) = match &job.key {
        Key::Portrait(..) => {
            let spec = job.spec.clone().unwrap_or_default();
            kids.push(kit.avatar(&spec, Transform::IDENTITY));
            let y = 1.2 * spec.scale();
            (Vec3::new(0.35, y + 0.12, 3.4), Vec3::new(0.0, y + 0.06, 0.0), 0.36, Color::srgba(1.0, 1.0, 1.0, 0.0))
        }
        Key::Mug(..) => {
            let spec = job.spec.clone().unwrap_or_default();
            kids.push(kit.avatar(&spec, Transform::IDENTITY));
            let k = spec.scale();
            (Vec3::new(0.16, 1.61 * k, 3.4 * k), Vec3::new(0.0, 1.555 * k, 0.0), 0.22, Color::srgba(1.0, 1.0, 1.0, 0.0))
        }
        Key::Mode(m) => mode_diorama(kit, *m, &mut kids),
        Key::Minigame(m) => crate::minigames::miniature(kit, *m, &mut kids),
    };
    kit.adopt(root, &kids);
    let cam = camera(kit, origin, eye, look, fov, job.image.clone(), clear, if matches!(job.key, Key::Mode(Mode::Island)) { 480.0 } else { 120.0 });
    vec![root, cam]
}

fn home_party(mut kit: Kit, home: Res<HomeParty>) {
    let origin = Vec3::new(0.0, -900.0, 0.0);
    let root = kit.root(Transform::from_translation(origin));
    let cast = spec::presets();
    let kids: Vec<Entity> = [0, 3, 2, 5, 6]
        .iter()
        .enumerate()
        .map(|(i, k)| {
            let mut s = cast[*k].clone();
            s.height = 2;
            kit.avatar_playing(&s, Transform::from_xyz((i as f32 - 2.0) * 0.99, 0.0, 0.0), Anim::HoldHands, i as f32 * 0.9)
        })
        .collect();
    kit.adopt(root, &kids);
    let cam = camera(&mut kit, origin, Vec3::new(0.0, 1.15, 7.4), Vec3::new(0.0, 0.93, 0.0), 0.29, home.image.clone(), Color::srgba(0.82, 0.96, 0.85, 0.0), 120.0);
    for e in [root, cam] {
        kit.commands.entity(e).insert(DespawnOnExit(Screen::MainMenu));
    }
}

pub type View = (Vec3, Vec3, f32, Color);

pub fn cast(i: usize) -> AvatarSpec {
    let mut p = spec::presets();
    let n = p.len();
    p.swap_remove(i % n)
}

pub fn dressed(i: usize, outfit: u8) -> AvatarSpec {
    AvatarSpec { outfit, height: 2, ..cast(i) }
}

fn ground(kit: &mut Kit, kids: &mut Vec<Entity>, c: Color) {
    let mut g = Geo::new();
    g.cylinder(Vec3::NEG_Y * 0.2, 60.0, 0.2, 0.01, c);
    let m = kit.mats.toy.clone();
    kids.push(kit.geo(g, &m, Transform::IDENTITY));
}

pub fn mode_diorama(kit: &mut Kit, m: Mode, kids: &mut Vec<Entity>) -> View {
    let blue_sky = hex(0x9fe0ff);
    let glow = kit.mats.glow.clone();
    let gloss = kit.mats.satin.clone();
    match m {
        Mode::Island => {
            crate::board::scene::spawn_island(kit, kids, None);
            let dome = crate::sky::dome(kit, hex(0xd9f1ff), hex(0x3f9ff0));
            kids.push(dome);
            (Vec3::new(13.0, 40.0, 92.0), Vec3::new(8.0, 4.5, 0.0), 0.62, blue_sky)
        }
        Mode::WorldTour => crate::modes::globe_trot::miniature(kit, kids),
        Mode::ColorTrio => crate::modes::color_trio::miniature(kit, kids),
        Mode::LuckyWheel => {
            kids.extend(crate::modes::spin_stage::miniature(kit));
            for (i, (x, z)) in [(0.0f32, 2.6f32), (-2.8, 0.6), (2.8, 0.6), (-1.6, -2.2), (1.6, -2.2)].into_iter().enumerate() {
                let at = Transform::from_xyz(x, crate::modes::spin_stage::DECK, z).with_scale(Vec3::splat(1.6)).with_rotation(Quat::from_rotation_y(-x * 0.08));
                kids.push(kit.avatar_playing(&cast(i * 2 + 1), at, if i == 0 { Anim::Cheer } else { Anim::Wave }, i as f32 * 0.6));
            }
            (Vec3::new(0.0, 8.2, 23.0), Vec3::new(0.0, 6.1, 0.0), 0.75, hex(0x1a1040))
        }
        Mode::Bingo => crate::modes::bingo::miniature(kit, kids),
        Mode::Friendship => crate::modes::friend_connection::miniature(kit, kids),
        Mode::BalanceBoat => crate::modes::balance_boat::miniature(kit, kids),
        Mode::Pairs => crate::modes::match_up::miniature(kit, kids),
        Mode::OddPets => {
            ground(kit, kids, hex(0xe9f1ff));
            for i in 0..4usize {
                let c = PLAYER_COLORS[[5, 6, 7, 3][i]];
                let mut g = Geo::new();
                g.ellipsoid(Vec3::Y * 0.45, Vec3::new(0.42, 0.42, 0.5), c);
                g.sphere(Vec3::new(0.0, 0.95, 0.25), 0.42, lighten(c, 0.2));
                for s in [-1.0f32, 1.0] {
                    match i {
                        0 => { g.ball(Vec3::new(s * 0.32, 1.28, 0.2), 0.15, c); }
                        1 => { g.capsule(Vec3::new(s * 0.2, 1.3, 0.15), Vec3::new(s * 0.26, 1.75, 0.1), 0.1, 0.09, c); }
                        2 => { g.append(Geo::new().cone(Vec3::ZERO, 0.15, 0.32, c), Transform::from_xyz(s * 0.24, 1.25, 0.2)); }
                        _ => { g.tube(&[Vec3::new(s * 0.14, 1.3, 0.25), Vec3::new(s * 0.22, 1.6, 0.25)], 0.03, INK); g.ball(Vec3::new(s * 0.22, 1.65, 0.25), 0.08, INK); }
                    }
                    g.ball(Vec3::new(s * 0.15, 1.0, 0.62), 0.06, INK);
                    g.ball(Vec3::new(s * 0.22, 0.08, 0.3), 0.14, darken(c, 0.1));
                }
                g.ball(Vec3::new(0.0, 0.88, 0.67), 0.05, hex(0xff5f7e));
                kids.push(kit.toy(g, Transform::from_xyz((i as f32 - 1.5) * 1.5, 0.0, 0.0)));
            }
            (Vec3::new(0.0, 1.8, 7.2), Vec3::new(0.0, 0.85, 0.0), 0.52, hex(0xa9d4ff))
        }
        Mode::HideSeek => {
            ground(kit, kids, hex(0xffe9b8));
            let mut g = Geo::new();
            g.rounded_box(Vec3::new(-0.2, 0.55, -0.6), Vec3::new(1.5, 0.5, 0.6), 0.2, hex(0x58b9e8));
            g.rounded_box(Vec3::new(-0.2, 1.15, -1.1), Vec3::new(1.5, 0.7, 0.25), 0.2, hex(0x58b9e8));
            for s in [-1.0, 1.0] {
                g.rounded_box(Vec3::new(-0.2 + s * 1.55, 0.7, -0.6), Vec3::new(0.25, 0.6, 0.65), 0.18, hex(0x3f9fd2));
            }
            kids.push(kit.toy(g, Transform::IDENTITY));
            kids.push(kit.toy(props::phone(PINK), Transform::from_xyz(0.5, 1.3, -0.5).with_rotation(Quat::from_rotation_z(-0.35))));
            kids.push(kit.toy(props::phone(hex(0x2fbf62)), Transform::from_xyz(-2.3, 0.45, 0.4).with_rotation(Quat::from_rotation_z(0.3))));
            kids.push(kit.avatar_playing(&cast(5), Transform::from_xyz(2.1, 0.0, 0.7).with_rotation(Quat::from_rotation_y(-0.6)), Anim::Think, 0.4));
            (Vec3::new(0.0, 1.8, 7.2), Vec3::new(0.0, 0.95, 0.0), 0.52, hex(0xfff3cf))
        }
        Mode::ExplosivePhone => {
            ground(kit, kids, hex(0x54406e));
            kids.push(kit.geo(props::bomb(), &gloss, Transform::from_xyz(0.0, 1.3, 0.0).with_scale(Vec3::splat(1.9))));
            kids.push(kit.toy(props::phone(hex(0xff4f6d)), Transform::from_xyz(0.0, 1.2, 0.98).with_scale(Vec3::splat(0.85))));
            for (i, s) in [-1.0f32, 1.0].into_iter().enumerate() {
                kids.push(kit.avatar_playing(&cast(i + 4), Transform::from_xyz(s * 2.2, 0.0, 0.4).with_rotation(Quat::from_rotation_y(-s * 0.7)), Anim::LookUp, 0.4));
            }
            (Vec3::new(0.0, 1.8, 7.2), Vec3::new(0.0, 1.3, 0.0), 0.52, hex(0xff9d6a))
        }
        Mode::PassBomb => {
            ground(kit, kids, hex(0x9be0b0));
            kids.push(kit.geo(props::bomb(), &gloss, Transform::from_xyz(0.0, 2.1, 0.3).with_scale(Vec3::splat(1.0))));
            for i in 0..4usize {
                let x = (i as f32 - 1.5) * 1.5;
                kids.push(kit.avatar_playing(&cast(i), Transform::from_xyz(x, 0.0, -0.4 * (x * 0.6).cos()), if i == 1 || i == 2 { Anim::LookUp } else { Anim::HoldHands }, i as f32));
            }
            (Vec3::new(0.0, 1.9, 7.6), Vec3::new(0.0, 1.35, 0.0), 0.52, hex(0xc4f2ff))
        }
        Mode::Protagonist => {
            ground(kit, kids, hex(0xffc85a));
            for i in 0..3usize {
                let x = (i as f32 - 1.0) * 1.9;
                let mut g = Geo::new();
                g.rounded_box(Vec3::Y * 0.4, Vec3::new(0.62, 0.42, 0.3), 0.08, PLAYER_COLORS[i + 1]);
                g.rounded_box(Vec3::new(0.0, 0.42, 0.27), Vec3::new(0.32, 0.24, 0.06), 0.04, Color::WHITE);
                kids.push(kit.toy(g, Transform::from_xyz(x, 0.0, 0.7)));
                kids.push(kit.avatar_playing(&cast(i + 4), Transform::from_xyz(x, 0.15, 0.0), if i == 1 { Anim::Cheer } else { Anim::Think }, 0.4));
            }
            let mut star = Geo::new();
            star.prism(&star_outline(5, 1.3, 0.6), 0.2, Transform::from_xyz(0.0, 2.6, -1.6), hex(0xffe04a));
            kids.push(kit.geo(star, &glow, Transform::IDENTITY));
            (Vec3::new(0.0, 1.9, 7.6), Vec3::new(0.0, 1.35, 0.0), 0.52, hex(0x5a63d8))
        }
    }
}

const INK: Color = hex(0x3a3344);
const PINK: Color = hex(0xff4f9a);

impl Photos<'_> {
    pub fn add_image(&mut self, image: Image) -> Handle<Image> {
        self.assets.add(image)
    }
}
