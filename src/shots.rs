//! Capturas de cada pantalla con el motor gráfico real y sin ventana, para revisar el
//! aspecto a ojo. No se ejecuta con el resto de pruebas:
//!
//! `SHOTS=/tmp/capturas cargo test shots -- --ignored --nocapture [filtro]`

use std::path::PathBuf;
use std::time::Duration;

use bevy::camera::RenderTarget;
use bevy::core_pipeline::tonemapping::Tonemapping;
use bevy::ecs::schedule::ExecutorKind;
use bevy::ecs::system::RunSystemOnce;
use bevy::prelude::*;
use bevy::render::render_resource::TextureFormat;
use bevy::render::view::screenshot::{Screenshot, save_to_disk};
use bevy::time::TimeUpdateStrategy;

use crate::avatar::{AvatarSpec, spec};
use crate::catalog::Filter;
use crate::geo::Geo;
use crate::kit::Kit;
use crate::meter::{Gauge, memory};
use crate::state::*;
use crate::textures::Tex;
use crate::transition::Transit;
use crate::ui::scenery::MainCamera;
use crate::ui::{Activate, UiAction};

/// Cámara que debe seguir apagada.
#[derive(Component)]
struct Off;

pub struct Studio {
    pub app: App,
    target: Handle<Image>,
    folder: PathBuf,
    only: Option<String>,
    /// El tiempo no corre mientras se hace la foto: para secuencias de instantes muy seguidos.
    still: bool,
}

impl Studio {
    pub fn new() -> Self {
        Self::with(|_| {})
    }

    /// `extra` añade lo que haga falta antes de arrancar el motor gráfico.
    pub fn with(extra: impl FnOnce(&mut App)) -> Self {
        let mut app = App::new();
        app.add_plugins(
            DefaultPlugins
                .build()
                .disable::<bevy::winit::WinitPlugin>()
                .set(crate::graphics()),
        )
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(1.0 / 20.0)));
        crate::build(&mut app, None);
        // Los sistemas, uno detrás de otro: así, con el azar fijado desde fuera, dos versiones del
        // juego dan exactamente la misma foto y se pueden comparar.
        app.world_mut().resource_mut::<Schedules>().iter_mut().for_each(|s| { s.1.set_executor_kind(ExecutorKind::SingleThreaded); });
        app.world().resource::<Gauge>().switch(true);
        // Cada captura va a lo suyo, sin telones: los suyos los enciende `transitions`.
        app.world_mut().resource_mut::<Transit>().on = false;
        extra(&mut app);
        app.finish();
        app.cleanup();
        // `SIZE=640` saca las capturas más pequeñas y mucho más deprisa: para secuencias largas.
        let wide: u32 = std::env::var("SIZE").ok().and_then(|s| s.parse().ok()).unwrap_or(1280);
        let mut windows = app.world_mut().query::<&mut Window>();
        windows.iter_mut(app.world_mut()).for_each(|mut w| w.resolution.set(wide as f32, wide as f32 * 9.0 / 16.0));
        let image = Image::new_target_texture(wide, wide * 9 / 16, TextureFormat::Rgba8UnormSrgb, None);
        let target = app.world_mut().resource_mut::<Assets<Image>>().add(image);
        app.update();
        let world = app.world_mut();
        let cam = world.query_filtered::<Entity, With<MainCamera>>().single(world).unwrap();
        world.entity_mut(cam).insert(RenderTarget::Image(target.clone().into()));
        let folder = PathBuf::from(std::env::var("SHOTS").unwrap_or("target/shots".into()));
        std::fs::create_dir_all(&folder).unwrap();
        let only = std::env::var("ONLY").ok();
        // Las fotos de las tarjetas tardan casi un minuto: solo se hacen si se van a ver.
        let cards = ["title", "menu", "home", "select", "tips", "records", "lobby", "ov-", "tab-"];
        if only.as_ref().is_some_and(|o| !o.split(',').any(|o| cards.iter().any(|c| o.contains(c) || c.contains(o)))) {
            crate::booth::skip_cards(app.world_mut());
        }
        Self { app, target, folder, only, still: false }
    }

    pub fn wants(&self, name: &str) -> bool {
        self.only.as_ref().is_none_or(|o| o.split(',').any(|o| name.contains(o)))
    }

    pub fn run(&mut self, seconds: f32) {
        // Dibujar por software es lento: las cámaras solo se encienden al hacer la foto.
        // Las del fotomatón, que van por debajo de cero, siguen a lo suyo.
        self.frames((seconds * 20.0) as usize, false);
    }

    pub fn frames(&mut self, n: usize, on: bool) {
        for _ in 0..n {
            self.app.world_mut().run_system_once(move |mut q: Query<&mut Camera, Without<Off>>| q.iter_mut().filter(|c| c.order >= 0).for_each(|mut c| c.is_active = on)).unwrap();
            self.app.update();
        }
    }

    /// Lo que avanza el reloj en cada fotograma.
    pub fn pace(&mut self, dt: f32) {
        self.app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(dt)));
    }

    pub fn act(&mut self, a: UiAction) {
        self.app.world_mut().write_message(Activate(a));
        self.run(0.2);
    }

    pub fn snap(&mut self, name: &str) {
        let path = self.folder.join(format!("{name}.png"));
        std::fs::remove_file(&path).ok();
        if self.still {
            self.pace(0.0);
        }
        // Lo justo para que todo esté subido. En pequeño, para secuencias, basta con un fotograma.
        self.frames(if std::env::var("SIZE").is_ok() { 1 } else { 2 }, true);
        let g = self.app.world().resource::<Gauge>().read();
        let mb = |b: u64| b >> 20;
        println!("{name}: {} triángulos, {} de sombras, {} objetos, mallas {} MB, texturas {} MB, RAM {} MB", g.triangles, g.shadows, g.objects, mb(g.meshes), mb(g.images), mb(memory().unwrap_or(0)));
        self.app.world_mut().spawn(Screenshot::image(self.target.clone())).observe(save_to_disk(path.clone()));
        // Siempre los mismos fotogramas; si la foto tarda más en llegar, se la espera sin que corra el reloj.
        for k in 0..200 {
            // La foto es la del primero: los demás no hace falta dibujarlos.
            self.frames(1, k == 0);
            if k >= 5 {
                if path.exists() {
                    self.pace(1.0 / 20.0);
                    return;
                }
                self.pace(0.0);
                std::thread::sleep(Duration::from_millis(5));
            }
        }
        panic!("sin captura de {name}");
    }
}

impl Studio {
    /// Monta algo lejos de la escena y lo fotografía con su propia cámara.
    pub fn stage(&mut self, name: &str, eye: Vec3, look: Vec3, fov: f32, build: impl Fn(&mut Kit) -> Vec<Entity> + Send + Sync + 'static) {
        let sky = Color::srgb(0.75, 0.86, 0.95);
        self.diorama(name, move |kit| (build(kit), (eye, look, fov, sky)));
    }

    /// Lo mismo, pero el decorado trae puesta su propia cámara, como las miniaturas.
    pub fn diorama(&mut self, name: &str, build: impl Fn(&mut Kit) -> (Vec<Entity>, crate::booth::View) + Send + Sync + 'static) {
        if !self.wants(name) {
            return;
        }
        // Donde las monta `booth.rs`: ahí el sombreador sabe que es una miniatura.
        let far = Vec3::new(1000.0, -900.0, 900.0);
        let target = self.target.clone();
        let world = self.app.world_mut();
        let ids = world
            .run_system_once(move |mut kit: Kit, mut main: Single<(Entity, &mut Camera), With<MainCamera>>| {
                main.1.is_active = false;
                kit.commands.entity(main.0).insert(Off);
                let (kids, (eye, look, fov, sky)) = build(&mut kit);
                let root = kit.root(Transform::from_translation(far));
                kit.adopt(root, &kids);
                let cam = kit.commands.spawn((
                    Camera3d::default(),
                    Camera { clear_color: ClearColorConfig::Custom(sky), ..default() },
                    RenderTarget::Image(target.clone().into()),
                    Projection::Perspective(PerspectiveProjection { fov, ..default() }),
                    Tonemapping::AcesFitted,
                    Transform::from_translation(far + eye).looking_at(far + look, Vec3::Y),
                )).id();
                [root, cam]
            })
            .unwrap();
        // La portada del bingo lleva caras que se retratan aparte: hay que dejarlas acabar.
        self.run(if name == "mini-Bingo" { 4.0 } else { 1.0 });
        self.snap(name);
        let world = self.app.world_mut();
        ids.into_iter().for_each(|e| { world.despawn(e); });
        world.run_system_once(|mut c: Commands, main: Single<Entity, With<MainCamera>>| { c.entity(*main).remove::<Off>(); }).unwrap();
    }
}

fn floor(kit: &mut Kit, t: Tex) -> Entity {
    let mut g = Geo::new();
    g.tex(t).cylinder(Vec3::NEG_Y * 0.2, 12.0, 0.2, 0.01, Color::WHITE);
    kit.toy(g, Transform::IDENTITY)
}

fn avatars(s: &mut Studio) {
    let eye = Vec3::new(0.0, 1.3, 7.2);
    s.stage("cast", eye, Vec3::Y * 0.95, 0.42, |kit| {
        let mut v = vec![floor(kit, Tex::Grass)];
        for (i, p) in spec::presets().iter().enumerate() {
            v.push(kit.avatar(p, Transform::from_xyz(((i % 8) as f32 - 3.5) * 0.66, 0.0, if i < 8 { 0.6 } else { -1.6 })));
        }
        v
    });
    // La segunda mitad del reparto, delante; y las prendas de cada ropa, en Chico y en Chica.
    s.stage("cast-b", eye, Vec3::Y * 0.95, 0.42, |kit| {
        let mut v = vec![floor(kit, Tex::Grass)];
        for (i, p) in spec::presets()[8..].iter().enumerate() {
            v.push(kit.avatar(p, Transform::from_xyz((i as f32 - 3.5) * 0.66, 0.0, 0.6)));
        }
        v
    });
    s.stage("cast-wear", Vec3::new(0.0, 1.25, 7.0), Vec3::new(0.0, 0.92, 0.0), 0.40, |kit| {
        let mut v = vec![floor(kit, Tex::Sand)];
        for i in 0..8u8 {
            let girl = i >= 4;
            let p = AvatarSpec { skin: i % 6, hair: if girl { [7, 10, 11, 5][i as usize - 4] } else { [1, 9, 2, 16][i as usize] }, hair_color: i, body: girl.into(), outfit: [0, 1, 2, 10, 3, 9, 8, 4][i as usize], cut: [0, 0, 2, 1, 4, 3, 3, 1][i as usize], height: 3, ..default() };
            v.push(kit.avatar(&p, Transform::from_xyz((i as f32 - 3.5) * 0.66, 0.0, 0.6).with_rotation(Quat::from_rotation_y([0.0, 0.6, -0.5, 2.7][i as usize % 4]))));
        }
        v
    });
    s.stage("faces", Vec3::new(0.0, 1.55, 3.0), Vec3::Y * 1.5, 0.42, |kit| {
        [AvatarSpec::michael()].iter().chain(&[1, 3, 9, 10].map(|i| spec::presets()[i].clone())).enumerate()
            .map(|(i, p)| kit.avatar(&AvatarSpec { height: 2, ..p.clone() }, Transform::from_xyz((i as f32 - 2.0) * 0.5, 0.0, 0.0).with_rotation(Quat::from_rotation_y((i as f32 - 2.0) * 0.25))))
            .collect()
    });
    // Los gestos más forzados, con pantalón y con falda.
    s.stage("poses", eye + Vec3::Y * 0.6, Vec3::Y * 1.3, 0.62, |kit| {
        use crate::avatar::Anim::*;
        let mut v = vec![floor(kit, Tex::Sand)];
        for (i, a) in [Run, Run, Jump, Sit, Wave, Cheer, Climb, Sit, Think, Carry, Slam, Run].into_iter().enumerate() {
            let q = Quat::from_rotation_y(if [0, 1, 2, 3, 6, 7, 10].contains(&i) { 1.0 } else { 0.0 });
            let at = Transform::from_xyz((i % 6) as f32 * 1.15 - 2.9, 0.0, if i < 6 { 0.0 } else { -2.5 }).with_rotation(q);
            v.push(kit.avatar_playing(&spec::presets()[[0, 3, 5, 1, 2, 7, 11, 6, 9, 4, 13, 15][i]], at, a, 0.33));
        }
        v
    });
}

#[test]
#[ignore = "necesita una tarjeta gráfica o un controlador por software"]
fn shots() {
    let mut s = Studio::new();
    s.run(0.5);
    avatars(&mut s);
    miniatures(&mut s);
    for (name, screen) in [
        ("title", Screen::Title), ("menu", Screen::MainMenu), ("home", Screen::HomeParty), ("select", Screen::MinigameSelect),
        ("tips", Screen::Tips), ("studio", Screen::Studio), ("players", Screen::Players), ("avatars", Screen::Avatars), ("config", Screen::Config), ("records", Screen::Records),
    ] {
        if s.wants(name) {
            s.act(UiAction::Goto(screen));
            // Las miniaturas del catálogo se fotografían de una en una.
            s.run(if name == "select" { 6.0 } else { 3.0 });
            s.snap(name);
            // Las demás páginas del catálogo y de las marcas.
            for k in 2..=if matches!(name, "select" | "records") { 3 } else { 1 } {
                s.act(UiAction::Page(1));
                s.run(5.0);
                s.snap(&format!("{name}{k}"));
            }
        }
    }
    lobby(&mut s);
    minigames(&mut s);
    pillows(&mut s);
    jellies(&mut s);
    board(&mut s);
    island(&mut s);
    parties(&mut s);
    transitions(&mut s);
}

/// Las fotos de las tarjetas, en grande: `mini-<slug>` y `mini-<modo>`.
fn miniatures(s: &mut Studio) {
    for m in crate::minigames::MinigameId::ALL {
        s.diorama(&format!("mini-{}", m.slug()), move |kit| {
            let mut kids = vec![];
            let view = crate::minigames::miniature(kit, m, &mut kids);
            (kids, view)
        });
    }
    for m in crate::catalog::Mode::all() {
        s.diorama(&format!("mini-{m:?}"), move |kit| {
            let mut kids = vec![];
            let view = crate::booth::mode_diorama(kit, m, &mut kids);
            (kids, view)
        });
    }
}

/// Dos móviles y tres jugadores, y las ventanas que se abren desde los menús.
fn lobby(s: &mut Studio) {
    if s.wants("lobby") {
        s.act(UiAction::AcceptGame(Game::Minigame(crate::minigames::MinigameId::ButtonMash)));
        let mut seats = s.app.world_mut().resource_mut::<Seats>();
        seats.join(1, "a");
        seats.join(2, "b");
        for (name, n) in [("lobby-players", 3), ("lobby-avatars", 3), ("lobby-avatars-6", 6)] {
            s.act(UiAction::SetPlayers(n));
            s.act(UiAction::Goto(if name == "lobby-players" { Screen::Players } else { Screen::Avatars }));
            s.run(2.5);
            s.snap(name);
        }
        let mut seats = s.app.world_mut().resource_mut::<Seats>();
        seats.leave(1);
        seats.leave(2);
        s.act(UiAction::Goto(Screen::MainMenu));
    }
    if s.wants("boat-config") {
        s.act(UiAction::AcceptGame(Game::Mode(crate::catalog::Mode::BalanceBoat)));
        s.act(UiAction::Goto(Screen::Config));
        s.run(2.5);
        s.snap("boat-config");
        s.act(UiAction::Goto(Screen::MainMenu));
    }
    // Las pestañas pequeñas del catálogo.
    for (name, filter) in [("tab-versus", Filter::OneVsAll), ("tab-teams", Filter::Teams), ("tab-coop", Filter::Coop)] {
        if s.wants(name) {
            s.act(UiAction::Goto(Screen::MinigameSelect));
            s.act(UiAction::PickFilter(filter));
            s.run(1.0);
            s.snap(name);
            s.act(UiAction::PickFilter(Filter::All));
            s.act(UiAction::Goto(Screen::MainMenu));
        }
    }
    for (name, overlay) in [("ov-qr", Overlay::Qr), ("ov-music", Overlay::Music), ("ov-ask", Overlay::MusicPrompt), ("ov-two", Overlay::NeedTwo), ("ov-soon", Overlay::Soon), ("ov-avatar", Overlay::PickAvatar(0)), ("ov-detail", Overlay::Detail(Game::Minigame(crate::minigames::MinigameId::GiftTower)))] {
        if s.wants(name) {
            s.act(UiAction::Open(overlay));
            s.run(1.2);
            s.snap(name);
            s.act(UiAction::Back);
        }
    }
}

/// Cada minijuego con `PLAYERS` jugadores (4 si no se dice), en los segundos de `AT`
/// («3,8,15»); sin él, o si empieza por 0, también sus instrucciones. Los juega todos la
/// CPU, para que haya acción.
fn minigames(s: &mut Studio) {
    use crate::minigames::{MinigameId, Outcome, Run};
    let var = |name: &str, or: &str| std::env::var(name).unwrap_or(or.into());
    let people: usize = var("PLAYERS", "4").parse().unwrap_or(4);
    let times: Vec<f32> = var("AT", "3,8").split(',').filter_map(|t| t.parse().ok()).collect();
    for id in MinigameId::ALL {
        let name = format!("mg-{}", id.slug());
        if !s.wants(&name) {
            continue;
        }
        s.act(UiAction::AcceptGame(Game::Minigame(id)));
        s.act(UiAction::SetPlayers(people));
        s.act(UiAction::Start);
        // Con `HUMAN`, el jugador 1 es una persona con teclado y, si hay papeles, va solo.
        if std::env::var("HUMAN").is_ok() {
            for _ in 0..people {
                s.run(0.2);
                if s.app.world().resource::<Run>().roles.is_none() || s.app.world().resource::<Run>().solo() == 0 {
                    break;
                }
                s.act(UiAction::Recast);
            }
        } else {
            let mut seats = s.app.world_mut().resource_mut::<Seats>();
            seats.join(1, "a");
            seats.leave(1);
        }
        s.run(1.2);
        if var("AT", "0").starts_with('0') {
            s.snap(&format!("{name}-0"));
        }
        s.act(UiAction::Begin);
        let mut count = 0.0;
        // Con `INTRO`, también tres momentos del vuelo de entrada, durante el 3, 2, 1.
        for (k, t) in [0.15, 0.95, 1.7].into_iter().enumerate().filter(|_| std::env::var("INTRO").is_ok()) {
            s.run(t - count);
            count = t;
            s.snap(&format!("{name}-i{k}"));
        }
        s.run(2.6 - count);
        let mut now = 0.0;
        for (k, t) in times.iter().enumerate() {
            s.run(t - now);
            now = *t;
            s.snap(&format!("{name}-{}", k + 1));
        }
        // Con `FITS`, cada sacudida del gigante en varios instantes («0:0.6,2:1.1»), y los dos finales
        // (4, saco lleno; 5, se despierta).
        if id == MinigameId::SleepingGiant && let Ok(list) = std::env::var("FITS") {
            for (k, wait) in list.split(',').filter_map(|p| p.split_once(':')).filter_map(|(k, t)| Some((k.parse().ok()?, t.parse().ok()?))) {
                crate::minigames::sleeping_giant::rehearse(s.app.world_mut(), k);
                s.run(wait);
                s.snap(&format!("{name}-fit{k}-{wait}"));
                s.run(if k < 4 { 1.8 } else { 0.0 });
            }
        }
        // Con `STAGE`, la tarta que se cae entera y la recta final, con quienes ya han corrido mirando.
        if id == MinigameId::CakeRelay && std::env::var("STAGE").is_ok() {
            use crate::minigames::cake_relay::{Bakery, stage};
            for (part, times) in [("fall", [0.15, 0.25, 0.3, 0.4, 0.9]), ("final", [0.3, 0.4, 0.4, 0.4, 3.0])] {
                stage(&mut s.app.world_mut().resource_mut::<Bakery>(), part == "fall");
                for (k, t) in times.into_iter().enumerate() {
                    s.run(t);
                    s.snap(&format!("{name}-{part}{k}"));
                }
            }
        }
        if id == MinigameId::CoopTiltMaze {
            s.app.world_mut().resource_mut::<Run>().finish_coop(crate::minigames::Rank::A, 2, "Meta en 21,4 s y 5 monedas".into());
            s.run(4.5);
            s.snap(&format!("{name}-podium"));
        }
        if id == MinigameId::Barrels {
            let o = (0..people).map(|k| Outcome { place: k + 1, detail: "9 puntos · mejor: 12,3 cm".into() }).collect();
            s.app.world_mut().resource_mut::<Run>().finish(o);
            for (k, wait) in [0.9, 0.9, 2.6].into_iter().enumerate() {
                s.run(wait);
                s.snap(&format!("{name}-podium{k}"));
            }
            s.act(UiAction::Open(Overlay::Pause));
            s.run(1.0);
            s.snap(&format!("{name}-pause"));
        }
        s.act(UiAction::ExitToMenu);
    }
}

/// Ráfagas del duelo de almohadas, con los golpes ensayados: `pd-alto`, `pd-bajo`, `pd-bloqueo`,
/// `pd-salto`, `pd-choque`, `pd-aliento`, `pd-caida`, `pd-frito`, `pd-teclas` y `pd-borde`.
fn pillows(s: &mut Studio) {
    use crate::minigames::{MinigameId, pillow_duel::rehearse};
    if !s.only.as_ref().is_some_and(|o| o.contains("pd-")) {
        return;
    }
    let people: usize = std::env::var("PLAYERS").ok().and_then(|p| p.parse().ok()).unwrap_or(4);
    type Cue = (f32, [Option<usize>; 2]);
    let takes: [(&str, [u32; 2], &[Cue], &[f32]); 10] = [
        ("pd-alto", [0, 0], &[(0.0, [Some(0), None])], &[0.25, 0.5, 0.66, 0.74, 0.8, 0.95, 1.15, 1.4]),
        ("pd-bajo", [1, 0], &[(0.0, [Some(1), None])], &[0.2, 0.42, 0.58, 0.66, 0.72, 0.9, 1.15, 1.4]),
        ("pd-bloqueo", [0, 2], &[(0.0, [Some(0), None]), (0.5, [None, Some(2)]), (1.08, [None, Some(0)])], &[0.45, 0.62, 0.7, 0.75, 0.78, 0.82, 0.86, 0.9, 0.96, 1.04, 1.15, 1.3]),
        ("pd-salto", [0, 0], &[(0.0, [None, Some(1)]), (0.36, [Some(3), None])], &[0.4, 0.5, 0.6, 0.7, 0.8, 1.0]),
        ("pd-choque", [0, 0], &[(0.0, [Some(0), Some(0)])], &[0.4, 0.65, 0.72, 0.77, 0.8, 0.84, 0.88, 0.94, 1.02, 1.12, 1.25, 1.5]),
        ("pd-aliento", [0, 0], &[(0.0, [Some(2), None]), (0.8, [Some(2), None]), (1.6, [Some(2), None])], &[0.3, 2.6, 3.0]),
        ("pd-caida", [0, 2], &[(0.0, [Some(0), None])], &[0.7, 0.95, 1.25, 1.55, 1.8, 2.05, 2.3, 2.6, 2.9, 3.4, 4.2, 5.2]),
        ("pd-frito", [0, 1], &[], &[0.6, 1.4, 2.6]),
        // Con alguien al teclado, para ver sus teclas en la tele.
        ("pd-teclas", [1, 0], &[(0.0, [None, Some(0)])], &[0.3]),
        // Quien solo espera: recula, pierde pie y le pillan.
        ("pd-borde", [0, 0], &[], &[0.4, 1.4, 2.8, 3.4, 3.9, 4.4]),
    ];
    let pace = |s: &mut Studio, d: f32| s.app.world_mut().insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(d)));
    for (name, taken, cues, at) in takes {
        if !s.wants(name) {
            continue;
        }
        s.act(UiAction::AcceptGame(Game::Minigame(MinigameId::PillowDuel)));
        s.act(UiAction::SetPlayers(people));
        s.act(UiAction::Start);
        let mut seats = s.app.world_mut().resource_mut::<Seats>();
        let person = name == "pd-teclas" || name == "pd-borde";
        if !person {
            seats.join(1, "a");
            seats.leave(1);
        }
        seats.0[0].keyboard = person;
        s.run(1.2);
        s.act(UiAction::Begin);
        s.run(2.5);
        rehearse(s.app.world_mut(), Some(taken), [None; 2]);
        s.run(1.2);
        if name == "pd-aliento" || name == "pd-frito" {
            crate::minigames::pillow_duel::skip(s.app.world_mut(), if name == "pd-frito" { 41.9 } else { 5.0 }, 25.0);
        }
        if name == "pd-borde" {
            crate::minigames::pillow_duel::dawdle(s.app.world_mut());
        }
        // De fotograma en fotograma, y con el tiempo parado mientras se hace la foto.
        pace(s, 1.0 / 60.0);
        let mut events: Vec<(f32, Option<[Option<usize>; 2]>)> = cues.iter().map(|c| (c.0, Some(c.1))).chain(at.iter().map(|t| (*t, None))).collect();
        events.sort_by(|a, b| a.0.total_cmp(&b.0));
        let (mut now, mut k) = (0.0f32, 0);
        for (t, cue) in events {
            s.frames(((t - now) * 60.0).round() as usize, false);
            now = t;
            if let Some(acts) = cue {
                rehearse(s.app.world_mut(), None, acts);
            } else {
                pace(s, 0.0);
                s.snap(&format!("{name}-{k:02}"));
                pace(s, 1.0 / 60.0);
                k += 1;
            }
        }
        pace(s, 1.0 / 20.0);
        s.act(UiAction::ExitToMenu);
    }
}

/// Momentos ensayados del sumo de gelatina: `js-hunde`, `js-choque`, `js-patina` y `js-cuchara`.
fn jellies(s: &mut Studio) {
    use crate::minigames::{MinigameId, jelly_sumo::rehearse};
    if !s.only.as_ref().is_some_and(|o| o.contains("js-")) {
        return;
    }
    let people: usize = std::env::var("PLAYERS").ok().and_then(|p| p.parse().ok()).unwrap_or(2);
    let (o, v) = (Vec2::ZERO, Vec2::new);
    type Act = (f32, [(Vec2, char); 2]);
    // Dónde empiezan, qué hace cada uno y cuándo, y los instantes de las fotos.
    let takes: [(&str, [Vec2; 2], &[Act], &[f32]); 5] = [
        // Se carga hasta arriba, sin pararse, y embiste a quien aún no se ha recargado.
        ("js-carga", [v(-1.9, 0.6), v(0.9, -0.6)], &[(0.0, [(v(0.0, -1.0), '-'), (v(0.0, 1.0), '-')]), (0.45, [(v(0.0, 1.0), '-'), (v(0.0, -1.0), '-')]), (0.9, [(v(0.0, -1.0), '-'), (v(0.0, 1.0), '-')]), (1.35, [(v(0.0, 1.0), '-'), (v(0.0, -1.0), '-')]), (1.8, [(v(0.0, -1.0), '-'), (v(0.0, 1.0), '-')]), (2.1, [(v(1.0, 0.0), 'r'), (o, '-')])], &[0.1, 0.75, 1.3, 1.6, 1.9, 2.08, 2.3, 2.5, 2.65, 2.9]),
        ("js-hunde", [v(-1.6, -0.8), v(0.9, 0.0)], &[(0.0, [(v(0.0, 1.0), '-'), (o, '-')]), (0.5, [(v(0.0, -1.0), '-'), (o, '-')]), (1.0, [(v(0.0, 1.0), '-'), (o, '-')]), (1.5, [(v(0.0, -1.0), '-'), (o, '-')]), (1.85, [(v(1.0, 0.0), 'r'), (o, '-')])], &[0.6, 1.2, 1.8, 2.1, 2.3, 2.4, 2.6, 2.9, 3.4]),
        ("js-choque", [v(-1.7, 0.5), v(0.7, 0.0)], &[(0.0, [(v(1.0, -0.2), 'r'), (o, '-')])], &[0.25, 0.4, 0.5, 0.58, 0.7, 0.9, 1.1, 1.5]),
        ("js-patina", [v(-0.4, -1.4), v(-1.6, 1.9)], &[(0.0, [(v(1.0, 0.25), 'r'), (o, '-')])], &[0.3, 0.5, 0.62, 0.74, 0.86, 1.0, 1.15, 1.35]),
        ("js-cuchara", [v(-3.0, 0.8), v(0.6, 0.3)], &[(0.0, [(o, 'c'), (o, '-')])], &[0.7, 1.2, 1.45, 1.6, 1.75, 1.95, 2.3, 3.2]),
    ];
    let pace = |s: &mut Studio, d: f32| s.app.world_mut().insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(d)));
    for (name, place, acts, at) in takes {
        if !s.wants(name) {
            continue;
        }
        s.act(UiAction::AcceptGame(Game::Minigame(MinigameId::JellySumo)));
        s.act(UiAction::SetPlayers(people));
        s.act(UiAction::Start);
        let mut seats = s.app.world_mut().resource_mut::<Seats>();
        seats.join(1, "a");
        seats.leave(1);
        s.run(1.2);
        // Con cuatro o más, le toca al amarillo, que es el color más difícil de leer.
        for _ in 0..12 {
            if people > 3 && !s.app.world().resource::<crate::minigames::Run>().duelists().contains(&3) {
                s.act(UiAction::Recast);
                s.run(0.6);
            }
        }
        let turned = s.app.world().resource::<crate::minigames::Run>().duelists()[1] == 3;
        let side = |a: [(Vec2, char); 2]| if turned { [a[1], a[0]] } else { a };
        s.act(UiAction::Begin);
        s.run(2.7);
        pace(s, 1.0 / 60.0);
        rehearse(s.app.world_mut(), Some(if turned { [place[1], place[0]] } else { place }), if name == "js-carga" { [(o, 'f'), (o, 'x')] } else { [(o, '-'); 2] });
        let mut events: Vec<(f32, Option<[(Vec2, char); 2]>)> = acts.iter().map(|a| (a.0, Some(a.1))).chain(at.iter().map(|t| (*t, None))).collect();
        events.sort_by(|a, b| a.0.total_cmp(&b.0));
        let (mut now, mut k) = (0.0f32, 0);
        for (t, act) in events {
            s.frames(((t - now) * 60.0).round() as usize, false);
            now = t;
            if let Some(acts) = act {
                rehearse(s.app.world_mut(), None, side(acts));
            } else {
                pace(s, 0.0);
                s.snap(&format!("{name}-{k:02}"));
                pace(s, 1.0 / 60.0);
                k += 1;
            }
        }
        pace(s, 1.0 / 20.0);
        s.act(UiAction::ExitToMenu);
    }
}

/// Tablero en sus momentos clave. Cada jugada se prepara colocando a los jugadores.
fn board(s: &mut Studio) {
    use crate::board::{Board, rules::Place::*};
    let views: [(&str, [crate::board::rules::Place; 4], u8, &[f32]); 18] = [
        ("bd-start", [Isle(1), Isle(4), Isle(9), Isle(12)], 1, &[0.6, 1.6]),
        ("bd-plus", [Isle(1), Isle(4), Isle(9), Isle(13)], 2, &[2.7]),
        ("bd-ufo", [Isle(10), Isle(33), Isle(40), Isle(44)], 2, &[3.4]),
        ("bd-tornado", [Isle(23), Isle(20), Under(4), Isle(0)], 2, &[3.8]),
        ("bd-wall", [Isle(17), Isle(16), Isle(15), Isle(12)], 2, &[2.6, 5.6]),
        ("bd-run", [Isle(23), Isle(20), Isle(21), Isle(13)], 6, &[1.2, 1.6, 2.0]),
        ("bd-river", [Isle(33), Isle(30), Isle(36), Isle(13)], 4, &[2.8, 5.0, 5.7, 6.9]),
        ("bd-cliff", [Isle(48), Isle(46), Isle(51), Isle(13)], 3, &[2.6]),
        ("bd-dragon", [Isle(61), Isle(59), Isle(56), Isle(53)], 3, &[4.6, 5.2, 5.8, 7.0]),
        ("bd-dino", [Isle(36), Isle(39), Isle(23), Isle(28)], 2, &[4.0]),
        ("bd-under", [Under(2), Under(4), Under(8), Isle(28)], 2, &[1.6]),
        ("bd-volcano", [Isle(29), Isle(30), Isle(47), Isle(28)], 2, &[2.6, 4.0]),
        ("bd-erupted", [Isle(56), Isle(54), Isle(47), Isle(28)], 1, &[0.5, 3.0]),
        ("bd-high", [Isle(69), Isle(66), Isle(36), Isle(72)], 1, &[1.2]),
        ("bd-goal", [Isle(74), Isle(73), Isle(72), Isle(39)], 2, &[2.6]),
        ("bd-versus", [Isle(41), Isle(39), Isle(47), Isle(28)], 2, &[3.2]),
        ("bd-duel", [Isle(26), Isle(24), Isle(47), Isle(20)], 2, &[3.2]),
        ("bd-aerial", [Isle(2), Isle(70), Isle(36), Under(3)], 2, &[1.6]),
    ];
    if !views.iter().any(|v| s.wants(v.0)) && !s.wants("bd-intro") {
        return;
    }
    s.act(UiAction::AcceptGame(Game::Mode(crate::catalog::Mode::Island)));
    s.act(UiAction::SetPlayers(4));
    s.act(UiAction::Start);
    if s.wants("bd-intro") {
        for k in 0..9 {
            s.run(if k == 0 { 0.4 } else { 1.15 });
            s.snap(&format!("bd-intro{k}"));
        }
    }
    for (name, places, die, at) in views {
        if !s.wants(name) {
            continue;
        }
        let mut b = Board::new(4);
        b.classic = true;
        places.into_iter().enumerate().for_each(|(i, p)| b.put(i, p));
        if name == "bd-erupted" {
            (b.world.volcano_rolls_remaining, b.world.lit) = (3, true);
        }
        b.force(0, die);
        *s.app.world_mut().resource_mut::<Board>() = b;
        if ["bd-dragon", "bd-river"].contains(&name) {
            // Sin móvil, el asiento 1 también lo lleva la CPU.
            let mut seats = s.app.world_mut().resource_mut::<Seats>();
            seats.join(1, "a");
            seats.leave(1);
        }
        s.app.world_mut().resource_mut::<NextState<Screen>>().set(Screen::Title);
        s.run(0.2);
        s.app.world_mut().resource_mut::<NextState<Screen>>().set(Screen::Board);
        if name == "bd-aerial" {
            s.act(UiAction::ToggleIsle);
        }
        if name == "bd-start" {
            (0..4).for_each(|i| { s.app.world_mut().write_message(crate::network::Emote(i, i)); });
        }
        let mut t = 0.0;
        for (i, at) in at.iter().enumerate() {
            s.run(at - t);
            t = *at;
            s.snap(&format!("{name}-{i}"));
        }
    }
}

/// Los momentos de la isla que se entienden viéndolos seguidos: presentación, estampida,
/// premio por encima del puente, dado de premio que no vale y desempates. Con `PLAYERS`.
fn island(s: &mut Studio) {
    use crate::board::{Board, Phase as BoardPhase, rules::{Medal, Place, Place::*, Tile, tile}};
    use crate::minigames::Outcome;
    let people: usize = std::env::var("PLAYERS").ok().and_then(|p| p.parse().ok()).unwrap_or(4);
    // Nombre, cuántas capturas, cada cuánto y desde qué segundo.
    let reels: [(&str, usize, f32, f32); 22] = [
        ("isla-intro", 20, 0.5, 0.1),
        ("isla-bola", 35, 0.3, 1.8),
        ("isla-puente", 10, 0.3, 1.0),
        ("isla-salto", 8, 0.3, 1.0),
        ("isla-muro", 6, 0.35, 0.3),
        ("isla-guardian", 2, 0.8, 0.8),
        ("isla-varios", 4, 0.4, 0.3),
        ("isla-empate", 14, 0.45, 0.2),
        ("isla-reempate", 20, 0.5, 0.2),
        ("isla-dado-ptero", 7, 0.45, 0.0),
        ("isla-dado-trex", 7, 0.45, 0.0),
        ("isla-muelle", 14, 0.28, 0.0),
        ("isla-rueda", 12, 0.25, 0.0),
        ("isla-ptero", 22, 0.35, 0.0),
        ("isla-ptero-alto", 13, 0.35, 0.0),
        ("isla-trex", 20, 0.35, 0.0),
        ("isla-totem-azul", 20, 0.3, 0.0),
        ("isla-totem-rojo", 20, 0.3, 0.0),
        ("isla-calavera", 16, 0.25, 0.0),
        ("isla-barranco", 14, 0.25, 0.0),
        ("isla-salida", 16, 0.25, 1.2),
        ("isla-duelo", 12, 1.6, 3.0),
    ];
    if !reels.iter().any(|r| s.wants(r.0)) {
        return;
    }
    s.act(UiAction::AcceptGame(Game::Mode(crate::catalog::Mode::Island)));
    s.act(UiAction::SetPlayers(people));
    s.act(UiAction::Start);
    for (name, count, every, from) in reels {
        if !s.wants(name) {
            continue;
        }
        let mut b = Board::new(people);
        let spread = |b: &mut Board, at: &[Place]| (0..people).for_each(|i| b.put(i, at[i % at.len()]));
        b.classic = true;
        match name {
            "isla-bola" => {
                spread(&mut b, &[Isle(62), Isle(60), Isle(57), Isle(53), Isle(59), Isle(55), Isle(52), Isle(51)]);
                b.force(0, 1);
            }
            "isla-puente" => {
                spread(&mut b, &[Isle(46), Isle(52), Isle(30), Isle(12)]);
                b.force(0, 1);
            }
            "isla-salto" => {
                spread(&mut b, &[Isle(48), Isle(52), Isle(30), Isle(12)]);
                b.world.runners[0].cliff = true;
                b.force(0, 4);
            }
            "isla-muro" | "isla-guardian" => {
                spread(&mut b, &[Isle(if name == "isla-muro" { 19 } else { 76 }), Isle(18), Isle(30), Isle(12)]);
                b.world.wall_broken = false;
                b.turn_of(vec![0], &vec![Medal::Gold; people]);
            }
            "isla-varios" => {
                spread(&mut b, &[Isle(19), Isle(35), Isle(49), Isle(62), Isle(76), Isle(5), Isle(19), Isle(40)]);
                b.world.wall_broken = false;
                b.turn_of((0..people).collect(), &(0..people).map(|i| [Medal::Gold, Medal::Silver, Medal::Bronze, Medal::None][i % 4]).collect::<Vec<_>>());
            }
            "isla-empate" | "isla-reempate" => {
                spread(&mut b, &[Isle(12), Isle(15), Isle(9), Isle(14)]);
                // Con cuatro, dos empates de dos; con ocho, todos a la vez.
                let places: Vec<usize> = if people == 8 { vec![1; 8] } else if people == 4 { vec![2, 1, 2, 4] } else { vec![1; people] };
                b.minigame_done(&places.iter().map(|p| Outcome { place: *p, detail: String::new() }).collect::<Vec<_>>(), Movement::Classic);
                let calm = vec![3, 1, 5, 2, 6, 4, 2, 1];
                b.load(if name == "isla-reempate" { vec![vec![4, 6, 4, 1, 1, 4, 2, 2], calm] } else { vec![calm] });
            }
            _ => {
                // Las acrobacias: a un paso de su casilla.
                let at = match name {
                    "isla-dado-ptero" | "isla-ptero" => 15,
                    "isla-dado-trex" | "isla-trex" | "isla-ptero-alto" => 37,
                    "isla-muelle" => 9,
                    "isla-totem-azul" => 22,
                    "isla-totem-rojo" => 67,
                    "isla-barranco" => 49,
                    "isla-duelo" => 27,
                    t => {
                        let want = if t == "isla-rueda" { Tile::Minus } else { Tile::Skull };
                        (1..70).find(|n| tile(Isle(*n)) == want).unwrap_or(1) - 1
                    }
                };
                spread(&mut b, &[Isle(at), Isle(4), Isle(30), Isle(57)]);
                b.world.wall_broken = true;
                if name == "isla-salida" {
                    b.put(0, Under(9));
                }
                b.force(0, if name == "isla-salida" { 3 } else { 1 });
            }
        }
        *s.app.world_mut().resource_mut::<Board>() = b;
        // Sin móvil, el asiento 1 también lo lleva la CPU; con `HUMAN`, se espera a que tire.
        if std::env::var("HUMAN").is_err() {
            let mut seats = s.app.world_mut().resource_mut::<Seats>();
            seats.join(1, "a");
            seats.leave(1);
        }
        s.app.world_mut().resource_mut::<NextState<Screen>>().set(Screen::Title);
        s.run(0.2);
        s.app.world_mut().resource_mut::<NextState<Screen>>().set(Screen::Board);
        s.run(from);
        // Las acrobacias se fotografían desde que empiezan; sus dados, desde que se lanzan.
        let side = if name.ends_with("trex") { 5 } else { 2 };
        if !matches!(name, "isla-salida" | "isla-duelo") && reels.iter().skip(9).any(|r| r.0 == name) {
            for _ in 0..300 {
                let mut b = s.app.world_mut().resource_mut::<Board>();
                b.cheat(side);
                let rolled = name.starts_with("isla-dado") && b.event_tile() == Some(Tile::Dino) && b.phase() == BoardPhase::Event;
                if rolled || b.phase() == BoardPhase::Outcome {
                    break;
                }
                s.run(0.05);
            }
        }
        for k in 0..count {
            s.app.world_mut().resource_mut::<Board>().cheat(side);
            // Dos fotos de las reglas del duelo, y a jugarlo.
            if name == "isla-duelo" && k > 5 {
                s.app.world_mut().write_message(Activate(UiAction::Begin));
            }
            // `FRAMES=10-19`: solo esas, para repartir las secuencias largas.
            let wanted = std::env::var("FRAMES").ok().and_then(|f| f.split_once('-').map(|(a, b)| (a.parse().unwrap_or(0)..=b.parse().unwrap_or(99)).contains(&k))).unwrap_or(true);
            if !wanted {
                s.run(every);
                continue;
            }
            // El reloj se para mientras se hace la foto: cada una sale en su instante.
            s.app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::ZERO));
            s.snap(&format!("{name}-{k:02}"));
            s.app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(1.0 / 20.0)));
            s.run(every);
        }
    }
}

/// Barco balancín a medias, en la travesía que se quiera ver.
fn boat(w: &mut World, v: Voyage, aboard: usize, end: &str) {
    w.resource_mut::<Lobby>().voyage = v;
    w.resource_mut::<crate::modes::balance_boat::Sailing>().show(v, aboard, end);
}

/// Instantes de un tirón de La rueda de la suerte, y después su tensión y su final.
const TUG: [f32; 24] = [0.1, 0.25, 0.4, 0.55, 0.7, 0.8, 0.9, 1.0, 1.1, 1.2, 1.3, 1.4, 1.5, 1.65, 1.8, 2.0, 2.4, 3.0, 4.2, 4.8, 5.8, 6.6, 7.4, 9.2];
const LEVER: [f32; 16] = [0.7, 1.0, 1.15, 1.3, 1.4, 1.5, 1.6, 1.7, 1.8, 2.0, 2.4, 3.4, 5.0, 6.8, 9.0, 9.8];
const REACT: [f32; 6] = [0.3, 0.6, 1.0, 1.5, 2.1, 2.8];

fn lucky_tug(w: &mut World, style: usize) {
    use crate::modes::spin_off::{Sector, Wheel};
    let mut g = w.resource_mut::<Wheel>();
    g.show_spin(6, [Sector::Win, Sector::Half, Sector::Bank(500), Sector::Battle][style]);
    g.pull(style);
}

/// Los demás modos de fiesta: su presentación y los momentos que mejor los explican.
fn parties(s: &mut Studio) {
    use crate::catalog::Mode;
    use crate::modes::{bingo::Bingo, color_trio::Trio, friend_connection::Friends, globe_trot, match_up::Plaza, spin_off::{Sector, Wheel}};
    if s.wants("wt-sights") {
        for (k, name) in ["wt-sights-a", "wt-sights-b"].into_iter().enumerate() {
            s.stage(name, Vec3::new(0.0, 4.6, 11.6), Vec3::new(0.0, 0.5, 0.2), 0.52, move |kit| {
                let mut v = vec![floor(kit, Tex::Grass)];
                for i in 0..6usize {
                    let at = Transform::from_xyz((i % 3) as f32 * 3.2 - 3.2, 0.0, if i < 3 { -2.4 } else { 1.7 });
                    v.push(kit.toy(crate::modes::globe_sights::monument(k * 6 + i), at));
                }
                v
            });
        }
    }
    let people = std::env::var("PLAYERS").ok().and_then(|p| p.parse().ok()).unwrap_or(4);
    if s.wants("ct-signs") {
        // Fotogramas seguidos, a cámara lenta, alrededor de un cambio: ningún letrero desaparece.
        s.act(UiAction::AcceptGame(Game::Mode(Mode::ColorTrio)));
        s.act(UiAction::SetPlayers(people));
        s.act(UiAction::Start);
        s.app.world_mut().resource_mut::<Trio>().choose_now();
        s.run(1.0);
        s.app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(8)));
        for k in 0..8 {
            if k == 1 {
                s.app.world_mut().resource_mut::<Trio>().bump();
            }
            s.snap(&format!("ct-signs-{k}"));
        }
        s.app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(1.0 / 20.0)));
        s.act(UiAction::ExitToMenu);
    }
    if s.wants("wt-bar") {
        // Gira mundial, justo cuando se abre una pregunta y la barra se aparta del panel.
        s.act(UiAction::AcceptGame(Game::Mode(Mode::WorldTour)));
        s.act(UiAction::SetPlayers(people));
        s.act(UiAction::Start);
        s.app.world_mut().resource_mut::<globe_trot::Game>().show(3);
        s.app.world_mut().resource_mut::<NextState<Screen>>().set(Screen::Title);
        s.run(0.2);
        s.app.world_mut().resource_mut::<NextState<Screen>>().set(Screen::Party);
        s.run(0.2);
        for _ in 0..200 {
            if s.app.world().resource::<crate::ask::Question>().open() {
                break;
            }
            s.run(0.05);
        }
        s.app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(8)));
        (0..6).for_each(|k| s.snap(&format!("wt-bar-{k}")));
        s.app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(1.0 / 20.0)));
        s.act(UiAction::ExitToMenu);
    }
    let views: &[(&str, Mode, fn(&mut World), &[f32])] = &[
        ("wt-intro", Mode::WorldTour, |_| (), &[1.2, 3.4, 5.6, 9.6]),
        ("wt-fly", Mode::WorldTour, |w| w.resource_mut::<globe_trot::Game>().show(4), &[1.2, 2.6]),
        ("wt-sail", Mode::WorldTour, |w| w.resource_mut::<globe_trot::Game>().show(5), &[2.4]),
        ("wt-ride-balloon", Mode::WorldTour, |w| w.resource_mut::<globe_trot::Game>().show(6), &[2.6]),
        ("wt-ride-train", Mode::WorldTour, |w| w.resource_mut::<globe_trot::Game>().show(7), &[2.6]),
        ("wt-ride-copter", Mode::WorldTour, |w| w.resource_mut::<globe_trot::Game>().show(8), &[2.6]),
        ("wt-ride-taxi", Mode::WorldTour, |w| w.resource_mut::<globe_trot::Game>().show(9), &[2.6]),
        ("wt-map", Mode::WorldTour, |w| w.resource_mut::<globe_trot::Game>().show(0), &[3.0]),
        ("wt-fork", Mode::WorldTour, |w| w.resource_mut::<globe_trot::Game>().show(1), &[2.4]),
        ("wt-photo", Mode::WorldTour, |w| w.resource_mut::<globe_trot::Game>().show(2), &[1.8, 4.4]),
        ("wt-hand", Mode::WorldTour, |w| w.resource_mut::<globe_trot::Game>().show(3), &[2.6]),
        ("ct-intro", Mode::ColorTrio, |_| (), &[3.0]),
        ("ct-pick", Mode::ColorTrio, |w| w.resource_mut::<Trio>().choose_now(), &[2.6]),
        ("ct-rival", Mode::ColorTrio, |w| w.resource_mut::<Trio>().rival_now(), &[1.6]),
        ("ct-score", Mode::ColorTrio, |w| w.resource_mut::<Trio>().score_now(), &[3.0]),
        ("fr-intro", Mode::Friendship, |_| (), &[0.6, 5.6]),
        ("fr-ask", Mode::Friendship, |w| w.resource_mut::<Friends>().show(0), &[2.6]),
        ("fr-reveal", Mode::Friendship, |w| w.resource_mut::<Friends>().show(1), &[2.2, 4.2]),
        ("fr-title", Mode::Friendship, |w| w.resource_mut::<Friends>().show(2), &[4.4, 9.4]),
        ("mu-intro", Mode::Pairs, |_| (), &[0.4, 5.6]),
        ("mu-pick", Mode::Pairs, |w| w.resource_mut::<Plaza>().show(0), &[2.0]),
        ("mu-pair", Mode::Pairs, |w| w.resource_mut::<Plaza>().show(1), &[0.8, 2.2, 5.4]),
        ("mu-end", Mode::Pairs, |w| w.resource_mut::<Plaza>().show(2), &[3.4]),
        ("lw-intro", Mode::LuckyWheel, |_| (), &[0.8, 3.4, 5.0]),
        ("lw-round", Mode::LuckyWheel, |w| w.resource_mut::<Wheel>().show_round(5), &[1.6]),
        ("lw-turn", Mode::LuckyWheel, |w| w.resource_mut::<Wheel>().show(6, false), &[1.0]),
        ("lw-spin", Mode::LuckyWheel, |w| w.resource_mut::<Wheel>().show_spin(6, Sector::Lucky), &[1.4, 5.9, 8.0]),
        ("lw-bank", Mode::LuckyWheel, |w| w.resource_mut::<Wheel>().show_spin(3, Sector::Bank(500)), &[8.0]),
        ("bb-intro", Mode::BalanceBoat, |_| (), &[0.6, 3.2]),
        ("bb-calm", Mode::BalanceBoat, |w| boat(w, Voyage::Calm, 9, ""), &[2.0]),
        ("bb-sunset", Mode::BalanceBoat, |w| boat(w, Voyage::Sunset, 13, ""), &[2.0]),
        ("bb-storm", Mode::BalanceBoat, |w| boat(w, Voyage::Storm, 15, ""), &[1.6, 2.2]),
        ("bb-trial", Mode::BalanceBoat, |w| boat(w, Voyage::TimeTrial, 6, ""), &[1.0]),
        ("bb-sunk", Mode::BalanceBoat, |w| boat(w, Voyage::Calm, 10, "hundido"), &[1.4, 2.4, 4.4]),
        ("bb-won", Mode::BalanceBoat, |w| boat(w, Voyage::Calm, 20, "puerto"), &[2.5, 6.0]),
        ("lw-tug-haul", Mode::LuckyWheel, |w| lucky_tug(w, 0), &TUG),
        ("lw-tug-push", Mode::LuckyWheel, |w| lucky_tug(w, 1), &TUG),
        ("lw-tug-whip", Mode::LuckyWheel, |w| lucky_tug(w, 2), &TUG),
        ("lw-tug-tow", Mode::LuckyWheel, |w| lucky_tug(w, 3), &TUG),
        ("lw-lever-haul", Mode::LuckyWheel, |w| w.resource_mut::<Wheel>().pull_lever(0, 0), &LEVER),
        ("lw-lever-push", Mode::LuckyWheel, |w| w.resource_mut::<Wheel>().pull_lever(1, 1), &LEVER),
        ("lw-lever-whip", Mode::LuckyWheel, |w| w.resource_mut::<Wheel>().pull_lever(2, 2), &LEVER),
        ("lw-lever-tow", Mode::LuckyWheel, |w| w.resource_mut::<Wheel>().pull_lever(3, 0), &LEVER),
        ("lw-end-win", Mode::LuckyWheel, |w| w.resource_mut::<Wheel>().show_result(6, Sector::Win, 0), &REACT),
        ("lw-end-half", Mode::LuckyWheel, |w| w.resource_mut::<Wheel>().show_result(6, Sector::Half, 1), &REACT),
        ("lw-end-lose", Mode::LuckyWheel, |w| w.resource_mut::<Wheel>().show_result(3, Sector::Lose, 1), &REACT),
        ("lw-end-times", Mode::LuckyWheel, |w| w.resource_mut::<Wheel>().show_result(6, Sector::Times(3), 0), &REACT),
        ("lw-end-battle", Mode::LuckyWheel, |w| w.resource_mut::<Wheel>().show_result(6, Sector::Battle, 2), &REACT),
        ("lw-end-duel", Mode::LuckyWheel, |w| w.resource_mut::<Wheel>().show_result(6, Sector::Duel, 3), &REACT),
        ("lw-luck", Mode::LuckyWheel, |w| w.resource_mut::<Wheel>().show(8, true), &[2.4]),
        ("bg-intro", Mode::Bingo, |_| (), &[0.6, 1.8, 3.0, 4.6]),
        ("bg-pick", Mode::Bingo, |_| (), &[8.4]),
        // El suspense, instante a instante: bombo, tubo, copa, salto, cara y sellos.
        ("bg-ball", Mode::Bingo, |w| w.resource_mut::<Bingo>().rehearse("bola"), &[0.9, 2.45, 2.65, 2.85, 3.05, 3.25, 3.4, 3.55, 3.85, 4.15, 4.35, 4.7, 5.0, 6.0]),
        ("bg-one", Mode::Bingo, |w| w.resource_mut::<Bingo>().rehearse("una"), &[8.0, 9.8]),
        ("bg-game", Mode::Bingo, |w| w.resource_mut::<Bingo>().rehearse("minijuego"), &[4.6]),
        ("bg-mark", Mode::Bingo, |w| w.resource_mut::<Bingo>().rehearse("marcar"), &[1.5, 3.8, 6.2]),
        ("bg-won", Mode::Bingo, |w| w.resource_mut::<Bingo>().rehearse("bingo"), &[8.0, 9.2, 10.0, 11.4, 13.0]),
        ("bg-tie", Mode::Bingo, |w| w.resource_mut::<Bingo>().rehearse("empate"), &[12.0]),
    ];
    for &(name, mode, prepare, at) in views {
        if !s.wants(name) {
            continue;
        }
        s.act(UiAction::AcceptGame(Game::Mode(mode)));
        // El Test de la amistad exige dos personas.
        s.app.world_mut().resource_mut::<Seats>().0[1].keyboard = mode == Mode::Friendship;
        s.act(UiAction::SetPlayers(people));
        s.act(UiAction::Start);
        if !name.contains("intro") && name != "bg-pick" {
            prepare(s.app.world_mut());
            s.app.world_mut().resource_mut::<NextState<Screen>>().set(Screen::Title);
            s.run(0.2);
            s.app.world_mut().resource_mut::<NextState<Screen>>().set(Screen::Party);
        }
        let mut t = 0.0;
        s.still = at.len() > 5;
        // Una tira larga se puede acortar a los instantes de `AT`.
        let few = std::env::var("AT").ok().filter(|_| s.still).map(|v| v.split(',').filter_map(|t| t.parse().ok()).collect::<Vec<f32>>());
        let at = few.as_deref().unwrap_or(at);
        for (i, at) in at.iter().enumerate() {
            s.run(at - t);
            t = *at;
            s.snap(&if s.still { format!("{name}-{i:02}") } else { format!("{name}-{i}") });
        }
        s.still = false;
        s.act(UiAction::ExitToMenu);
    }
}

/// Una foto de cada fotograma, sin saltarse ninguno: lo que de verdad se vería en la tele.
#[derive(Resource, Clone, Default)]
struct Reel(std::sync::Arc<std::sync::Mutex<Vec<(usize, Image)>>>);

impl Studio {
    /// Rueda hasta que el telón se va y un poco más, a 20 fotogramas por segundo, y comprueba que
    /// ninguno sale negro, vacío ni quemado. Dibujar es lento: con `FILM=4` solo sale uno de cada
    /// cuatro; sin él, todos.
    fn film(&mut self, name: &str) {
        let every: usize = std::env::var("FILM").ok().and_then(|v| v.parse().ok()).unwrap_or(1);
        let reel = Reel::default();
        let (mut k, mut after) = (0, 0);
        while after < 6 {
            let (reel, target, lit) = (reel.clone(), self.target.clone(), k % every == 0);
            if lit {
                self.app.world_mut().spawn(Screenshot::image(target)).observe(move |shot: On<bevy::render::view::screenshot::ScreenshotCaptured>| {
                    reel.0.lock().unwrap().push((k, shot.image.clone()));
                });
            }
            self.frames(1, lit);
            k += 1;
            assert!(k < 300, "{name}: el telón no se va");
            after = if self.app.world().resource::<Transit>().idle() && k > 3 { after + 1 } else { 0 };
        }
        for _ in 0..200 {
            if reel.0.lock().unwrap().len() >= k.div_ceil(every) {
                break;
            }
            self.app.update();
            std::thread::sleep(Duration::from_millis(5));
        }
        let mut shots = std::mem::take(&mut *reel.0.lock().unwrap());
        shots.sort_by_key(|s| s.0);
        assert_eq!(shots.len(), k.div_ceil(every), "{name}: faltan fotogramas");
        let mut last: Option<Vec<f32>> = None;
        let mut bad = vec![];
        for (f, image) in shots {
            let rgb = image.try_into_dynamic().unwrap().to_rgb8();
            // Una rejilla de luminancias: media, contraste y cambio con el fotograma anterior.
            let grid: Vec<f32> = (0..64 * 36).map(|i| {
                let p = rgb.get_pixel(10 + i % 64 * 20, 10 + i / 64 * 20).0;
                (0.3 * f32::from(p[0]) + 0.59 * f32::from(p[1]) + 0.11 * f32::from(p[2])) / 255.0
            }).collect();
            let mean = grid.iter().sum::<f32>() / grid.len() as f32;
            let spread = (grid.iter().map(|v| (v - mean).powi(2)).sum::<f32>() / grid.len() as f32).sqrt();
            let change = last.as_ref().map_or(0.0, |l| l.iter().zip(&grid).map(|(a, b)| (a - b).abs()).sum::<f32>() / grid.len() as f32);
            println!("{name} {f:3}: luz {mean:.2} contraste {spread:.2} cambio {change:.2}");
            if !(0.12..0.93).contains(&mean) || spread < 0.06 {
                bad.push(f);
            }
            last = Some(grid);
            rgb.save(self.folder.join(format!("{name}-{f:03}.png"))).unwrap();
        }
        assert!(bad.is_empty(), "{name}: fotogramas negros o vacíos: {bad:?}");
    }
}

/// Los telones, fotograma a fotograma: `tr-<tema>-<tipo>`, de ida, y con `-v`, de vuelta. Con
/// `PLAYERS`, cuántos son, y con `TIE=1` acaban empatados los dos primeros.
fn transitions(s: &mut Studio) {
    use crate::catalog::Mode;
    use crate::minigames::{MinigameId, Outcome, Rank, Run};
    let people: usize = std::env::var("PLAYERS").ok().and_then(|v| v.parse().ok()).unwrap_or(4);
    let tie = std::env::var("TIE").is_ok();
    let reels: [(&str, Option<Mode>, MinigameId, Option<(usize, usize)>); 14] = [
        ("tr-isle-ffa", Some(Mode::Island), MinigameId::PenguinSled, None),
        ("tr-isle-solo", Some(Mode::Island), MinigameId::GiantBowling, Some((1, 0))),
        ("tr-isle-duel", Some(Mode::Island), MinigameId::WildWestDuel, Some((0, 1))),
        ("tr-tour-ffa", Some(Mode::WorldTour), MinigameId::PearlPlunder, None),
        ("tr-trio-ffa", Some(Mode::ColorTrio), MinigameId::TurfPaint, None),
        ("tr-wheel-ffa", Some(Mode::LuckyWheel), MinigameId::MentalCount, None),
        ("tr-wheel-duel", Some(Mode::LuckyWheel), MinigameId::LogDuel, Some((0, 1))),
        ("tr-bingo-ffa", Some(Mode::Bingo), MinigameId::BumperBalls, None),
        ("tr-friends-coop", Some(Mode::Friendship), MinigameId::CoopTripleShots, None),
        ("tr-boat-coop", Some(Mode::BalanceBoat), MinigameId::CoopRiverBoat, None),
        ("tr-pairs-duel", Some(Mode::Pairs), MinigameId::DontLook, Some((0, 1))),
        ("tr-menu-ffa", None, MinigameId::Barrels, None),
        ("tr-menu-teams", None, MinigameId::SyncRowing, None),
        ("tr-menu-solo", None, MinigameId::BridgeTraps, None),
    ];
    for (name, mode, id, roles) in reels {
        let back = format!("{name}-v");
        if !s.wants(name) && !s.wants(&back) {
            continue;
        }
        let n = if matches!(mode, Some(Mode::Friendship | Mode::BalanceBoat | Mode::Pairs)) { 2 } else { people };
        s.act(UiAction::Goto(Screen::MainMenu));
        s.act(UiAction::AcceptGame(mode.map_or(Game::Minigame(id), Game::Mode)));
        s.app.world_mut().resource_mut::<Seats>().0[1].keyboard = mode == Some(Mode::Friendship);
        s.act(UiAction::SetPlayers(n));
        s.run(0.6);
        if mode.is_some() {
            s.act(UiAction::Start);
            s.run(2.0);
        }
        if mode == Some(Mode::ColorTrio) {
            // Al volver se elige entre los de la tarima: tienen que estar.
            s.app.world_mut().resource_mut::<crate::modes::color_trio::Trio>().choose_now();
        }
        s.app.world_mut().resource_mut::<Transit>().on = true;
        if mode.is_some() {
            *s.app.world_mut().resource_mut::<Run>() = roles.map_or(Run::new(id, true), |r| Run::challenge(id, r));
            s.app.world_mut().resource_mut::<NextState<Screen>>().set(Screen::Minigame);
        } else {
            s.app.world_mut().write_message(Activate(UiAction::Start));
        }
        s.film(name);
        assert_eq!(*s.app.world().resource::<State<Screen>>().get(), Screen::Minigame, "{name}");
        if mode.is_some() && s.wants(&back) {
            let mut run = s.app.world_mut().resource_mut::<Run>();
            if id.family() == Filter::Coop {
                run.finish_coop(Rank::B, 2, "14 canastas".into());
            } else {
                let place = |i: usize| match roles {
                    Some((a, b)) if n > 2 && id == MinigameId::WildWestDuel => if i == a { 1 } else if i == b { 2 } else { 3 },
                    Some((a, _)) if n > 2 => 1 + usize::from(i != a),
                    _ if tie => [1, 1, 3, 4, 4, 6, 7, 8][i],
                    _ => [2, 1, 4, 3, 5, 6, 7, 8][i],
                };
                run.finish((0..n).map(|i| Outcome { place: place(i), detail: "12 puntos".into() }).collect());
            }
            s.run(1.6);
            s.app.world_mut().write_message(Activate(UiAction::Continue));
            s.film(&back);
        }
        s.app.world_mut().resource_mut::<Transit>().on = false;
        s.act(UiAction::ExitToMenu);
    }
}
