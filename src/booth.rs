//! Fotomatón 3D: renderiza a textura retratos de avatares y miniaturas de cada modo,
//! para usarlos como imágenes en la interfaz sin incluir ningún archivo gráfico.

use std::collections::{HashMap, VecDeque};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::f32::consts::{PI, TAU};

use bevy::camera::RenderTarget;
use bevy::core_pipeline::tonemapping::Tonemapping;
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy::render::render_resource::{PipelineCache, TextureFormat};
use bevy::render::{Render, RenderApp};

use crate::avatar::{Anim, AvatarSpec, spec};
use crate::catalog::Mode;
use crate::geo::*;
use crate::kit::Kit;
use crate::minigames::MinigameId;
use crate::props;
use crate::state::{PLAYER_COLORS, Screen};

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Key {
    Portrait([u8; 13], bool),
    Mode(Mode),
    Minigame(MinigameId),
}

struct Job {
    key: Key,
    spec: Option<AvatarSpec>,
    image: Handle<Image>,
}

#[derive(Resource, Default)]
struct Shots {
    ready: HashMap<Key, Handle<Image>>,
    queue: VecDeque<Job>,
    /// Fotogramas que faltan y entidades de cada foto en marcha.
    active: Vec<(u32, Vec<Entity>)>,
    lot: u32,
    taken: usize,
}

/// Imagen con avatares en vivo para la tarjeta "Fiesta en casa".
#[derive(Resource)]
struct HomeParty {
    image: Handle<Image>,
}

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

    pub fn mode(&mut self, m: Mode) -> Handle<Image> {
        self.get(Key::Mode(m), None, UVec2::new(400, 250))
    }

    pub fn minigame(&mut self, m: MinigameId) -> Handle<Image> {
        self.get(Key::Minigame(m), None, UVec2::new(400, 250))
    }

    pub fn home_party(&self) -> Handle<Image> {
        self.home.image.clone()
    }

    fn get(&mut self, key: Key, spec: Option<&AvatarSpec>, size: UVec2) -> Handle<Image> {
        if let Some(h) = self.shots.ready.get(&key) {
            return h.clone();
        }
        let image = self.assets.add(target(size));
        self.shots.ready.insert(key.clone(), image.clone());
        let job = Job { key, spec: spec.cloned(), image: image.clone() };
        // Los retratos se ven en cuanto se piden: pasan delante de las miniaturas.
        if job.spec.is_some() { self.shots.queue.push_front(job) } else { self.shots.queue.push_back(job) }
        image
    }
}

fn target(size: UVec2) -> Image {
    Image::new_target_texture(size.x, size.y, TextureFormat::Rgba8UnormSrgb, None)
}

pub struct BoothPlugin;

impl Plugin for BoothPlugin {
    fn build(&self, app: &mut App) {
        let image = app.world_mut().resource_mut::<Assets<Image>>().add(target(UVec2::new(760, 240)));
        app.insert_resource(HomeParty { image })
            .init_resource::<Shots>()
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

/// Deja solo los retratos: las capturas que no enseñan tarjetas no las esperan.
#[cfg(test)]
pub fn skip_cards(world: &mut World) {
    world.resource_mut::<Shots>().queue.retain(|j| matches!(j.key, Key::Portrait(..)));
}

/// Fotogramas que se deja encendida cada cámara: margen para subir mallas a la GPU.
const EXPOSURE: u32 = 5;
const PARALLEL: usize = 3;

/// Materiales que la tarjeta gráfica aún está compilando. Una foto hecha antes de tiempo
/// saldría vacía, así que las cámaras esperan.
#[derive(Resource, Clone, Default)]
struct Compiling(Arc<AtomicUsize>);

fn process(mut shots: ResMut<Shots>, compiling: Res<Compiling>, mut waited: Local<u32>, mut kit: Kit) {
    let busy = compiling.0.load(Ordering::Relaxed) > 0;
    *waited = if busy { *waited + 1 } else { 0 };
    // Con un tope, por si algún material no llegase a compilar nunca.
    if !busy || *waited > 900 {
        shots.active.iter_mut().for_each(|a| a.0 = a.0.saturating_sub(1));
    }
    let commands = &mut kit.commands;
    shots.active.retain(|(frames, entities)| {
        let keep = *frames > 0;
        if !keep {
            entities.iter().for_each(|e| commands.entity(*e).despawn());
        }
        keep
    });
    while shots.active.len() < PARALLEL {
        // Una imagen recién encargada tarda un fotograma en existir.
        let Some(next) = shots.queue.iter().position(|j| kit.images.contains(&j.image)) else { break };
        let Some(job) = shots.queue.remove(next) else { break };
        // Cada foto se monta lejos de todo lo demás, en una parcela distinta.
        shots.lot = (shots.lot + 1) % 16;
        // La isla, con su mar hasta el horizonte, se aparta para no colarse en las vecinas.
        let isle = matches!(job.key, Key::Mode(Mode::Island));
        let origin = Vec3::new(1000.0 + 400.0 * shots.lot as f32, -900.0, if isle { 900.0 } else { 0.0 });
        let entities = stage(&mut kit, origin, &job);
        // Las primeras coinciden con la carga del juego y necesitan más margen.
        let frames = if shots.taken < PARALLEL { 30 } else { EXPOSURE };
        shots.taken += 1;
        shots.active.push((frames, entities));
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
        Key::Mode(m) => mode_diorama(kit, *m, &mut kids),
        Key::Minigame(m) => minigame_diorama(kit, *m, &mut kids),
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

pub fn minigame_diorama(kit: &mut Kit, m: MinigameId, kids: &mut Vec<Entity>) -> View {
    match m {
        MinigameId::Barrels => {
            ground(kit, kids, hex(0xffe2a8));
            for i in 0..3usize {
                let x = (i as f32 - 1.0) * 1.5;
                let gap = [1.0, 0.18, 0.6][i];
                kids.push(kit.avatar_playing(&dressed(i, [0, 1, 2][i]), Transform::from_xyz(x, 0.0, 0.0), Anim::LookUp, i as f32));
                kids.push(kit.toy(props::barrel(PLAYER_COLORS[i]), Transform::from_xyz(x, 1.66 + gap, 0.0)));
            }
            (Vec3::new(0.0, 1.9, 7.5), Vec3::new(0.0, 1.75, 0.0), 0.52, hex(0x8fdcff))
        }
        MinigameId::MentalCount => {
            ground(kit, kids, hex(0xd9c8ff));
            kids.push(kit.toy(props::clock(), Transform::from_xyz(0.0, 3.0, -3.0)));
            kids.push(kit.toy(props::clock_hand(), Transform::from_xyz(0.0, 3.0, -2.45).with_rotation(Quat::from_rotation_z(-0.9))));
            for i in 0..3usize {
                let at = Transform::from_xyz((i as f32 - 1.0) * 1.7, 0.0, 0.6);
                kids.push(kit.avatar_playing(&dressed(i + 3, [3, 4, 6][i]), at, Anim::Think, i as f32 * 1.3));
            }
            kids.push(kit.toy(props::cloud(0), Transform::from_xyz(1.6, 3.2, -1.6).with_scale(Vec3::splat(1.1))));
            (Vec3::new(0.0, 2.2, 9.0), Vec3::new(0.0, 2.2, 0.0), 0.56, hex(0xb79cff))
        }
        MinigameId::SeismicRing => {
            kids.push(kit.toy(props::ring(3.4), Transform::IDENTITY));
            let glow = kit.mats.glow.clone();
            for r in [1.0f32, 2.1] {
                kids.push(kit.geo(props::wave(), &glow, Transform::from_scale(Vec3::new(r, 0.3, r))));
            }
            let spots = [(Vec3::ZERO, Anim::Slam, 0), (Vec3::new(2.4, 1.1, 0.6), Anim::Jump, 1), (Vec3::new(-2.5, 0.7, 0.2), Anim::Jump, 6), (Vec3::new(0.6, 1.0, -2.5), Anim::Jump, 7)];
            for (i, (p, a, o)) in spots.into_iter().enumerate() {
                kids.push(kit.avatar_playing(&dressed(i + 1, o), Transform::from_translation(p), a, i as f32));
            }
            (Vec3::new(0.0, 4.6, 8.2), Vec3::new(0.0, 0.5, 0.0), 0.62, hex(0x7fd0ff))
        }
        _ => crate::minigames::miniature(kit, m, kids),
    }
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
        Mode::WorldTour => {
            let mut g = Geo::new();
            g.surface(64, 40, true, |u, v| sphere_dir(u, v) * 3.0, |p, _| {
                let d = p / 3.0;
                let land = (d.x * 3.1 + 1.0).sin() * (d.y * 4.0).cos() + (d.z * 3.7 + d.y * 2.0).sin() * 0.8;
                if land > 0.25 { hex(0x6fd06a) } else { hex(0x3aa8f0) }
            });
            let mut marks = Geo::new();
            for i in 0..7usize {
                let a = -1.2 + i as f32 * 0.4;
                let d = Vec3::new(a.sin(), 0.72 + 0.12 * (i as f32).sin(), a.cos() * 0.6).normalize();
                marks.append(
                    &props::pedestal(0.32, 0.12, PLAYER_COLORS[i]),
                    Transform::from_translation(d * 2.97).with_rotation(Quat::from_rotation_arc(Vec3::Y, d)),
                );
            }
            kids.push(kit.geo(g, &gloss, Transform::from_xyz(0.0, -1.6, 0.0)));
            kids.push(kit.toy(marks, Transform::from_xyz(0.0, -1.6, 0.0)));
            kids.push(kit.avatar_playing(&cast(1), Transform::from_xyz(0.0, 1.05, 1.4).with_scale(Vec3::splat(0.95)), Anim::Wave, 0.3));
            kids.push(kit.toy(props::cloud(0), Transform::from_xyz(-3.0, 1.9, -1.0).with_scale(Vec3::splat(0.6))));
            kids.push(kit.toy(props::cloud(0), Transform::from_xyz(3.1, 1.3, -0.5).with_scale(Vec3::splat(0.5))));
            (Vec3::new(0.0, 2.4, 8.0), Vec3::new(0.0, 1.1, 0.0), 0.56, blue_sky)
        }
        Mode::ColorTrio => {
            ground(kit, kids, hex(0xf6cfa8));
            for (k, c) in [(0usize, 0usize), (1, 1), (2, 2), (3, 3)] {
                let c3 = Vec3::new(if k % 2 == 0 { -2.1 } else { 2.1 }, 0.0, if k < 2 { -1.8 } else { 1.7 });
                kids.push(kit.toy(props::pedestal(1.7, 0.12, PLAYER_COLORS[c]), Transform::from_translation(c3)));
                for i in 0..3usize {
                    let outfit = [[0, 0, 0], [1, 3, 1], [2, 2, 5], [3, 3, 3]][k][i];
                    let at = c3 + Vec3::new((i as f32 - 1.0) * 0.95, 0.12, 0.0);
                    kids.push(kit.avatar_playing(&dressed(k * 3 + i, outfit), Transform::from_translation(at), Anim::Idle, i as f32));
                }
            }
            (Vec3::new(0.0, 6.2, 8.6), Vec3::new(0.0, 0.5, 0.1), 0.6, hex(0xffe6cf))
        }
        Mode::LuckyWheel => {
            ground(kit, kids, hex(0x5b3fa8));
            let mut g = Geo::new();
            for i in 0..12usize {
                let (a, b) = (i as f32 / 12.0 * TAU, (i + 1) as f32 / 12.0 * TAU);
                let mut o = vec![Vec2::ZERO];
                o.extend((0..=5).map(|k| Vec2::from_angle(a + (b - a) * k as f32 / 5.0) * 2.0));
                g.prism(&o, 0.3, Transform::IDENTITY, if i % 6 == 0 { hex(0xffe04a) } else { PLAYER_COLORS[i % 8] });
            }
            g.torus_oriented(Vec3::ZERO, Quat::from_rotation_x(PI / 2.0), 2.08, 0.17, hex(0xffc93a));
            g.sphere(Vec3::Z * 0.1, 0.42, hex(0xffc93a));
            for i in 0..12 {
                let d = Vec2::from_angle(i as f32 / 12.0 * TAU) * 2.08;
                g.ball(d.extend(0.17), 0.09, Color::WHITE);
            }
            kids.push(kit.geo(g, &gloss, Transform::from_xyz(0.0, 2.35, -0.6)));
            for (i, x) in [-3.0f32, 3.0].into_iter().enumerate() {
                kids.push(kit.avatar_playing(&cast(i * 4 + 2), Transform::from_xyz(x, 0.0, 0.6), Anim::Cheer, 0.4));
            }
            (Vec3::new(0.0, 2.3, 9.6), Vec3::new(0.0, 2.0, 0.0), 0.54, hex(0x7d58d8))
        }
        Mode::Bingo => {
            ground(kit, kids, hex(0xf3b8ff));
            let mut g = Geo::new();
            for i in 0..34usize {
                let a = i as f32 * 2.4;
                let r = 0.24 * (i as f32).sqrt();
                g.ball(Vec3::new(a.cos() * r, 1.5 + (i % 5) as f32 * 0.35, a.sin() * r * 0.8), 0.24, PLAYER_COLORS[i % 8]);
            }
            kids.push(kit.toy(g, Transform::IDENTITY));
            kids.push(kit.toy(props::pedestal(1.2, 0.7, hex(0xffc93a)), Transform::IDENTITY));
            for (side, tint) in [(-1.0f32, 0usize), (1.0, 1)] {
                let mut b = Geo::new();
                b.rounded_box(Vec3::ZERO, Vec3::new(1.05, 1.05, 0.08), 0.06, PLAYER_COLORS[tint]);
                for k in 0..16usize {
                    let at = Vec3::new((k % 4) as f32 * 0.48 - 0.72, (k / 4) as f32 * 0.48 - 0.72, 0.08);
                    b.rounded_box(at, Vec3::new(0.2, 0.2, 0.04), 0.03, if k % 5 == 1 { hex(0xffe04a) } else { Color::WHITE });
                    b.ellipsoid_res(at + Vec3::Z * 0.05, Vec3::new(0.12, 0.13, 0.04), hex(spec::SKINS[k % 6]), 10, 6);
                }
                kids.push(kit.toy(b, Transform::from_xyz(side * 3.0, 2.0, 0.0).with_rotation(Quat::from_rotation_y(-side * 0.35))));
            }
            let glass = kit.mats.glass.clone();
            let mut s = Geo::new();
            s.sphere(Vec3::new(0.0, 2.05, 0.0), 1.65, Color::WHITE);
            kids.push(kit.geo(s, &glass, Transform::IDENTITY));
            (Vec3::new(0.0, 2.3, 8.6), Vec3::new(0.0, 1.9, 0.0), 0.56, hex(0xc78bff))
        }
        Mode::Friendship => {
            ground(kit, kids, hex(0xa6e58a));
            kids.push(kit.geo(props::heart(hex(0xff7fc0)), &gloss, Transform::from_xyz(0.0, 2.0, -1.4).with_scale(Vec3::splat(2.0))));
            kids.push(kit.avatar_playing(&cast(0), Transform::from_xyz(-1.15, 0.0, 0.6).with_rotation(Quat::from_rotation_y(0.4)), Anim::HoldHands, 0.2));
            kids.push(kit.avatar_playing(&cast(3), Transform::from_xyz(1.15, 0.0, 0.6).with_rotation(Quat::from_rotation_y(-0.4)), Anim::Wave, 0.5));
            (Vec3::new(0.0, 1.7, 7.4), Vec3::new(0.0, 1.45, 0.0), 0.5, hex(0xffc9e0))
        }
        Mode::BalanceBoat => {
            let mut g = Geo::new();
            g.capsule(Vec3::NEG_Y * 2.0, Vec3::Y * 4.2, 0.16, 0.1, hex(0xb98552));
            for (y, w) in [(0.4f32, 2.9f32), (2.4, 2.1)] {
                g.capsule(Vec3::new(-w, y, 0.1), Vec3::new(w, y, 0.1), 0.09, 0.09, hex(0xd9a05f));
                for s in [-1.0f32, 1.0] {
                    g.surface(10, 6, false, |u, v| {
                        let x = s * (0.2 + u * (w - 0.5));
                        Vec3::new(x, y - 0.1 - v * 0.75 * (0.5 + 0.5 * (u * PI).sin()), 0.1 + 0.25 * (v * PI).sin()) 
                    }, |_, _| hex(0xfff3dc));
                }
            }
            g.prism(&[Vec2::ZERO, Vec2::new(1.0, -0.3), Vec2::new(0.0, -0.6)], 0.05, Transform::from_xyz(0.0, 4.2, 0.0), hex(0xff4f6d));
            kids.push(kit.toy(g, Transform::from_rotation(Quat::from_rotation_z(0.07))));
            for (i, (x, y)) in [(-2.2f32, 0.5f32), (-1.0, 0.5), (1.6, 0.5), (-1.3, 2.5), (1.1, 2.5)].into_iter().enumerate() {
                let q = Quat::from_rotation_z(0.07);
                kids.push(kit.avatar_playing(&cast(i), Transform::from_translation(q * Vec3::new(x, y, 0.1)).with_rotation(q).with_scale(Vec3::splat(0.85)), Anim::HoldHands, i as f32));
            }
            let mut sea = Geo::new();
            sea.cylinder(Vec3::NEG_Y * 0.2, 60.0, 0.2, 0.01, hex(0x2f9fe8));
            kids.push(kit.geo(sea, &gloss, Transform::from_xyz(0.0, -1.5, 0.0)));
            (Vec3::new(0.0, 1.6, 9.4), Vec3::new(0.0, 1.75, 0.0), 0.56, hex(0x58b9ff))
        }
        Mode::Pairs => {
            ground(kit, kids, hex(0x9fdc7c));
            for (i, (x, z)) in [(-0.8f32, 0.9f32), (0.8, 0.9)].into_iter().enumerate() {
                kids.push(kit.avatar_playing(&dressed(i * 2, 1), Transform::from_xyz(x, 0.0, z), Anim::Cheer, 0.35));
            }
            for (i, x) in [-3.0f32, -1.5, 0.0, 1.5, 3.0].into_iter().enumerate() {
                let mut c = Geo::new();
                c.rounded_box(Vec3::Y * 0.85, Vec3::new(0.58, 0.8, 0.06), 0.06, Color::WHITE);
                c.rounded_box(Vec3::new(0.0, 0.85, 0.03), Vec3::new(0.48, 0.7, 0.05), 0.04, PLAYER_COLORS[[4, 2, 0, 3, 5][i]]);
                c.prism(&star_outline(5, 0.3, 0.14), 0.05, Transform::from_xyz(0.0, 0.85, 0.1), Color::WHITE);
                kids.push(kit.toy(c, Transform::from_xyz(x, 0.0, -1.6).with_rotation(Quat::from_rotation_y(-x * 0.1))));
            }
            (Vec3::new(0.0, 2.2, 7.6), Vec3::new(0.0, 1.1, 0.0), 0.52, hex(0xbdeaff))
        }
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
