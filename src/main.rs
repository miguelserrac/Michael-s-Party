//! Michael's Party: juego party 3D para 1 a 8 jugadores con el móvil como mando.
//! La arquitectura está descrita en `CLAUDE.md`.

// Las versiones finales de Windows no abren consola: el registro va a un archivo.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
// Los sistemas de Bevy piden cada recurso como parámetro y filtran consultas con tipos
// largos; y aquí el índice de jugador recorre varias listas a la vez.
#![allow(clippy::too_many_arguments, clippy::type_complexity, clippy::needless_range_loop)]

mod ask;
mod audio;
mod avatar;
mod board;
mod booth;
mod catalog;
mod deck;
mod geo;
mod input;
mod kit;
mod meter;
mod minigames;
mod modes;
mod music;
mod network;
#[cfg(test)]
mod perf;
#[cfg(test)]
mod playtest;
mod podium;
mod props;
mod rehearsal;
mod shade;
mod shelf;
#[cfg(test)]
mod shots;
mod sky;
mod state;
mod storage;
mod surface;
mod textures;
mod transition;
mod ui;

use std::fs::File;
use std::path::PathBuf;
use std::sync::Mutex;

use bevy::log::tracing_subscriber::{self, Layer};
use bevy::log::{BoxedLayer, LogPlugin};
use bevy::prelude::*;
use bevy::render::mesh::allocator::MeshAllocatorSettings;
use bevy::render::settings::{MemoryHints, WgpuSettings};
use bevy::render::{RenderApp, RenderPlugin};
use bevy::window::{MonitorSelection, PresentMode, WindowMode, WindowResolution};

use avatar::AvatarLibrary;
use state::*;

const LOG_FILE: &str = "michaels-party.log";

/// Copia del registro en `michaels-party.log`, junto al ejecutable.
fn file_log(_: &mut App) -> Option<BoxedLayer> {
    let file = File::create(storage::data_dir().join(LOG_FILE)).ok()?;
    Some(tracing_subscriber::fmt::layer().with_ansi(false).with_writer(Mutex::new(file)).boxed())
}

fn main() {
    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(LogPlugin { custom_layer: file_log, ..default() })
            .set(WindowPlugin {
                primary_window: Some(Window {
                    title: "Michael's Party".into(),
                    name: Some("michaels-party".into()),
                    resolution: WindowResolution::new(1280, 720),
                    present_mode: PresentMode::AutoVsync,
                    ..default()
                }),
                ..default()
            })
            .set(graphics()),
    );
    log_panics();
    build(&mut app, Some(storage::data_dir()));
    app.run();
}

/// El motor gráfico. Las fotos de las tarjetas se hacen una sola vez y no pueden salir a medias
/// porque aún se esté compilando un shader. Y la memoria se reserva en bloques pequeños: los de
/// fábrica son de 128 a 512 MB, y casi todo se queda vacío.
fn graphics() -> RenderPlugin {
    let settings = WgpuSettings { memory_hints: MemoryHints::MemoryUsage, ..default() };
    RenderPlugin { synchronous_pipeline_compilation: true, render_creation: settings.into(), ..default() }
}

/// Monta el juego sobre los plugins de Bevy. Sin carpeta de datos no guarda nada.
fn build(app: &mut App, data: Option<PathBuf>) {
    // De fábrica, todas las mallas van a un solo bloque de hasta 512 MB que nunca encoge. En
    // bloques pequeños, y las enormes en el suyo, lo que se suelta se devuelve de verdad.
    if let Some(render) = app.get_sub_app_mut(RenderApp) {
        render.insert_resource(MeshAllocatorSettings { min_slab_size: 1 << 20, max_slab_size: 8 << 20, large_threshold: 2 << 20, growth_factor: 1.5 });
    }
    app.add_plugins(surface::plugin);
    kit::install_assets(app);
    app.add_plugins(storage::StoragePlugin(data.clone()));
    let seats = Seats::new(app.world().resource::<AvatarLibrary>());
    app.insert_resource(seats)
        .init_resource::<Lobby>()
        .init_resource::<Session>()
        .init_resource::<Modal>()
        .init_state::<Screen>()
        .add_plugins((
            input::InputPlugin,
            avatar::AvatarPlugin,
            network::NetworkPlugin,
            booth::BoothPlugin,
            ui::UiPlugin,
            minigames::MinigamePlugin,
            board::BoardPlugin,
            podium::plugin,
            ask::plugin,
            modes::plugin,
            sky::plugin,
            audio::plugin,
            music::MusicPlugin(data),
        ))
        .add_plugins((transition::plugin, meter::plugin, shade::plugin, shelf::plugin, rehearsal::plugin))
        .add_systems(Update, fullscreen);
}

/// Sin consola, un fallo solo se puede diagnosticar si queda en el archivo.
fn log_panics() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        error!("Error fatal: {info}");
        previous(info);
    }));
}

fn fullscreen(keys: Res<ButtonInput<KeyCode>>, mut window: Single<&mut Window>) {
    if keys.just_pressed(KeyCode::F11) {
        window.mode = match window.mode {
            WindowMode::Windowed => WindowMode::BorderlessFullscreen(MonitorSelection::Current),
            _ => WindowMode::Windowed,
        };
    }
}
