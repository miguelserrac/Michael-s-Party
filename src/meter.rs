//! Medidor de rendimiento: un panel oculto que se enciende y se apaga con F3. Enseña los FPS, lo
//! que tarda cada fotograma, el peor de los últimos segundos, la memoria y cuánto se dibuja.
//!
//! Apagado no cuesta nada: ni hay panel, ni se cuenta nada en el mundo de dibujo.

use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Instant;

use bevy::pbr::{RenderCascadesVisibleEntities, RenderMeshInstances};
use bevy::prelude::*;
use bevy::render::mesh::allocator::MeshAllocator;
use bevy::render::mesh::{RenderMesh, RenderMeshBufferInfo};
use bevy::render::render_asset::RenderAssets;
use bevy::render::renderer::RenderDevice;
use bevy::render::sync_world::MainEntity;
use bevy::render::texture::GpuImage;
use bevy::render::view::RenderVisibleEntities;
use bevy::render::{Render, RenderApp, RenderSystems};

use crate::kit::BOLD;

const KEY: KeyCode = KeyCode::F3;
/// Segundos de los que se recuerda el peor fotograma.
const RECENT: f32 = 5.0;
/// Cada cuánto se cambia el texto: más deprisa no se lee.
const REFRESH: f32 = 0.25;

/// Lo que se cuenta en el mundo de dibujo, que va en otro hilo.
#[derive(Resource, Clone, Default)]
pub struct Gauge(Arc<Counts>);

#[derive(Default)]
struct Counts {
    on: AtomicBool,
    meshes: AtomicU64,
    images: AtomicU64,
    /// Todo lo reservado en la tarjeta, si el controlador lo dice.
    total: AtomicU64,
    triangles: AtomicU64,
    shadows: AtomicU64,
    objects: AtomicU64,
}

/// Una lectura.
#[derive(Clone, Copy, Default, Debug)]
pub struct Reading {
    /// Bytes reservados para mallas y los que ocupan las texturas.
    pub meshes: u64,
    pub images: u64,
    pub total: u64,
    /// Triángulos del último fotograma: los de las cámaras y los de las sombras.
    pub triangles: u64,
    pub shadows: u64,
    pub objects: u64,
}

impl Gauge {
    pub fn switch(&self, on: bool) {
        self.0.on.store(on, Ordering::Relaxed);
    }

    pub fn read(&self) -> Reading {
        let get = |a: &AtomicU64| a.load(Ordering::Relaxed);
        let c = &self.0;
        Reading { meshes: get(&c.meshes), images: get(&c.images), total: get(&c.total), triangles: get(&c.triangles), shadows: get(&c.shadows), objects: get(&c.objects) }
    }
}

#[derive(Component)]
struct Panel;

/// Los fotogramas de los últimos segundos: cuándo acabó cada uno y cuánto tardó.
#[derive(Default)]
struct Frames {
    last: Option<Instant>,
    recent: VecDeque<(Instant, f32)>,
    wait: f32,
}

pub fn plugin(app: &mut App) {
    let gauge = Gauge::default();
    app.insert_resource(gauge.clone()).add_systems(Update, (toggle, show.run_if(any_with_component::<Panel>)).chain());
    if let Some(render) = app.get_sub_app_mut(RenderApp) {
        render.insert_resource(gauge).add_systems(Render, count.in_set(RenderSystems::Cleanup).run_if(|g: Res<Gauge>| g.0.on.load(Ordering::Relaxed)));
    }
}

fn toggle(mut commands: Commands, keys: Res<ButtonInput<KeyCode>>, gauge: Res<Gauge>, old: Query<Entity, With<Panel>>) {
    if !keys.just_pressed(KEY) {
        return;
    }
    gauge.switch(old.is_empty());
    if !old.is_empty() {
        old.iter().for_each(|e| commands.entity(e).despawn());
        return;
    }
    commands.spawn((
        Panel,
        Node { position_type: PositionType::Absolute, left: px(10.0), top: px(10.0), padding: UiRect::axes(px(12.0), px(8.0)), border_radius: BorderRadius::all(px(10.0)), ..default() },
        BackgroundColor(Color::srgba(0.05, 0.05, 0.12, 0.78)),
        GlobalZIndex(1000),
        Text::new("…"),
        TextFont { font: BOLD, font_size: 16.0, ..default() },
        TextColor(Color::WHITE),
    ));
}

fn show(
    mut commands: Commands,
    gauge: Res<Gauge>,
    mut frames: Local<Frames>,
    mut panel: Single<(Entity, &mut Text, Ref<Panel>), With<Panel>>,
    cameras: Query<(Entity, &Camera), With<Camera3d>>,
) {
    let now = Instant::now();
    if panel.2.is_added() {
        *frames = Frames::default();
    }
    let Some(last) = frames.last.replace(now) else { return };
    let dt = now.duration_since(last).as_secs_f32();
    frames.recent.push_back((now, dt));
    while frames.recent.front().is_some_and(|f| now.duration_since(f.0).as_secs_f32() > RECENT) {
        frames.recent.pop_front();
    }
    frames.wait -= dt;
    if frames.wait > 0.0 {
        return;
    }
    frames.wait = REFRESH;
    panel.1.0 = report(&frames.recent.iter().map(|f| f.1).collect::<Vec<_>>(), memory(), gauge.read());
    // Por encima de todo, también del telón, que lleva su propia cámara.
    if let Some((top, _)) = cameras.iter().filter(|c| c.1.is_active).max_by_key(|c| c.1.order) {
        commands.entity(panel.0).insert(UiTargetCamera(top));
    }
}

fn report(recent: &[f32], ram: Option<u64>, g: Reading) -> String {
    // La media del último medio segundo, más o menos: lo justo para que no baile.
    let mut sum = 0.0;
    let n = recent.iter().rev().take_while(|dt| { sum += **dt; sum < 0.5 }).count().max(1);
    let mean = recent.iter().rev().take(n).sum::<f32>() / n as f32;
    let worst = recent.iter().copied().fold(0.0, f32::max);
    let ms = |s: f32| format!("{:.1} ms", s * 1000.0).replace('.', ",");
    let mb = |b: u64| format!("{} MB", b.div_ceil(1 << 20));
    let million = |n: u64| format!("{:.2} M", n as f32 / 1e6).replace('.', ",");
    let mut s = format!("{:.0} FPS   {}\nPeor de {RECENT} s: {}", 1.0 / mean.max(1e-6), ms(mean), ms(worst));
    if let Some(ram) = ram {
        s += &format!("\nRAM: {}", mb(ram));
    }
    s += &format!("\nGráfica: mallas {}, texturas {}", mb(g.meshes), mb(g.images));
    if g.total > 0 {
        s += &format!(", total {}", mb(g.total));
    }
    s + &format!("\nTriángulos: {} + {} de sombras\nObjetos a la vista: {}", million(g.triangles), million(g.shadows), g.objects)
}

fn triangles(m: &RenderMesh) -> u64 {
    match m.buffer_info {
        RenderMeshBufferInfo::Indexed { count, .. } => count as u64 / 3,
        RenderMeshBufferInfo::NonIndexed => m.vertex_count as u64 / 3,
    }
}

fn count(
    gauge: Res<Gauge>,
    device: Res<RenderDevice>,
    allocator: Option<Res<MeshAllocator>>,
    images: Res<RenderAssets<GpuImage>>,
    meshes: Res<RenderAssets<RenderMesh>>,
    instances: Option<Res<RenderMeshInstances>>,
    views: Query<&RenderVisibleEntities>,
    shadows: Query<&RenderCascadesVisibleEntities>,
) {
    let c = &gauge.0;
    let put = |a: &AtomicU64, v: u64| a.store(v, Ordering::Relaxed);
    put(&c.meshes, allocator.map_or(0, |a| a.slabs_size()));
    put(&c.images, images.iter().map(|(_, i)| bytes(i)).sum());
    put(&c.total, device.wgpu_device().generate_allocator_report().map_or(0, |r| r.total_reserved_bytes));
    let Some(instances) = instances else { return };
    let cost = |e: MainEntity| instances.mesh_asset_id(e).and_then(|m| meshes.get(m)).map_or(0, triangles);
    let seen = || views.iter().flat_map(|v| v.iter::<Mesh3d>());
    put(&c.triangles, seen().map(|e| cost(e.1)).sum());
    put(&c.objects, seen().count() as u64);
    put(&c.shadows, shadows.iter().flat_map(|s| s.entities.values().flatten()).flat_map(|v| v.entities.iter()).map(|e| cost(e.1)).sum());
}

fn bytes(i: &GpuImage) -> u64 {
    let texel = i.texture_format.block_copy_size(None).unwrap_or(4) as u64;
    let layers = i.size.depth_or_array_layers as u64;
    (0..i.mip_level_count).map(|m| (i.size.width >> m).max(1) as u64 * (i.size.height >> m).max(1) as u64 * layers * texel).sum()
}

/// Memoria que ocupa el juego ahora mismo, en bytes.
#[cfg(target_os = "linux")]
pub fn memory() -> Option<u64> {
    let pages: u64 = std::fs::read_to_string("/proc/self/statm").ok()?.split_whitespace().nth(1)?.parse().ok()?;
    Some(pages * 4096)
}

/// Memoria que ocupa el juego ahora mismo, en bytes. La da una función del propio Windows.
#[cfg(windows)]
pub fn memory() -> Option<u64> {
    #[repr(C)]
    #[derive(Default)]
    struct Counters {
        size: u32,
        faults: u32,
        peak_working_set: usize,
        working_set: usize,
        quotas: [usize; 4],
        pagefile: usize,
        peak_pagefile: usize,
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentProcess() -> isize;
        fn K32GetProcessMemoryInfo(process: isize, counters: *mut Counters, size: u32) -> i32;
    }
    let size = size_of::<Counters>() as u32;
    let mut c = Counters { size, ..Default::default() };
    // SAFETY: la estructura tiene la forma y el tamaño que documenta Windows, y es nuestra.
    (unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut c, size) } != 0).then_some(c.working_set as u64)
}

#[cfg(not(any(target_os = "linux", windows)))]
pub fn memory() -> Option<u64> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_report_reads_well() {
        let mut frames = vec![1.0 / 60.0; 200];
        frames[10] = 0.05;
        let g = Reading { meshes: 3 << 20, images: 1, total: 0, triangles: 1_234_567, shadows: 0, objects: 12 };
        let s = report(&frames, Some(512 << 20), g);
        assert!(s.starts_with("60 FPS   16,7 ms\nPeor de 5 s: 50,0 ms\nRAM: 512 MB\nGráfica: mallas 3 MB, texturas 1 MB\n"), "{s}");
        assert!(s.contains("1,23 M + 0,00 M de sombras") && !s.contains("total"), "{s}");
    }
}
