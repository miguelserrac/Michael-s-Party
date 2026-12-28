//! Capturas de cada pantalla con el motor gráfico real y sin ventana, para revisar el
//! aspecto a ojo. No se ejecuta con el resto de pruebas:
//!
//! `SHOTS=/tmp/capturas cargo test shots -- --ignored --nocapture [filtro]`

use std::path::PathBuf;
use std::time::Duration;

use bevy::camera::RenderTarget;
use bevy::core_pipeline::tonemapping::Tonemapping;
use bevy::ecs::system::RunSystemOnce;
use bevy::prelude::*;
use bevy::render::RenderPlugin;
use bevy::render::render_resource::TextureFormat;
use bevy::render::view::screenshot::{Screenshot, save_to_disk};
use bevy::time::TimeUpdateStrategy;

use crate::avatar::{AvatarSpec, spec};
use crate::geo::Geo;
use crate::kit::Kit;
use crate::state::*;
use crate::textures::Tex;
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
}

impl Studio {
    pub fn new() -> Self {
        let mut app = App::new();
        app.add_plugins(
            DefaultPlugins
                .build()
                .disable::<bevy::winit::WinitPlugin>()
                .set(RenderPlugin { synchronous_pipeline_compilation: true, ..default() }),
        )
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(1.0 / 20.0)));
        crate::build(&mut app, None);
        app.finish();
        app.cleanup();
        let image = Image::new_target_texture(1280, 720, TextureFormat::Rgba8UnormSrgb, None);
        let target = app.world_mut().resource_mut::<Assets<Image>>().add(image);
        app.update();
        let world = app.world_mut();
        let cam = world.query_filtered::<Entity, With<MainCamera>>().single(world).unwrap();
        world.entity_mut(cam).insert(RenderTarget::Image(target.clone().into()));
        let folder = PathBuf::from(std::env::var("SHOTS").unwrap_or("target/shots".into()));
        std::fs::create_dir_all(&folder).unwrap();
        Self { app, target, folder, only: std::env::var("ONLY").ok() }
    }

    pub fn wants(&self, name: &str) -> bool {
        self.only.as_ref().is_none_or(|o| o.split(',').any(|o| name.contains(o)))
    }

    pub fn run(&mut self, seconds: f32) {
        // Dibujar por software es lento: solo se encienden las cámaras al final.
        let frames = (seconds * 20.0) as usize;
        for i in 0..frames {
            let on = i + 3 >= frames;
            self.app.world_mut().run_system_once(move |mut q: Query<&mut Camera, Without<Off>>| q.iter_mut().for_each(|mut c| c.is_active = on)).unwrap();
            self.app.update();
        }
    }

    pub fn act(&mut self, a: UiAction) {
        self.app.world_mut().write_message(Activate(a));
        self.run(0.2);
    }

    pub fn snap(&mut self, name: &str) {
        let path = self.folder.join(format!("{name}.png"));
        std::fs::remove_file(&path).ok();
        self.app.world_mut().spawn(Screenshot::image(self.target.clone())).observe(save_to_disk(path.clone()));
        for _ in 0..200 {
            self.app.update();
            if path.exists() {
                return;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        panic!("sin captura de {name}");
    }
}

impl Studio {
    /// Monta algo lejos de la escena y lo fotografía con su propia cámara.
    pub fn stage(&mut self, name: &str, eye: Vec3, look: Vec3, fov: f32, build: impl Fn(&mut Kit) -> Vec<Entity> + Send + Sync + 'static) {
        if !self.wants(name) {
            return;
        }
        let far = Vec3::new(0.0, 500.0, 0.0);
        let target = self.target.clone();
        let world = self.app.world_mut();
        let ids = world
            .run_system_once(move |mut kit: Kit, mut main: Single<(Entity, &mut Camera), With<MainCamera>>| {
                main.1.is_active = false;
                kit.commands.entity(main.0).insert(Off);
                let kids = build(&mut kit);
                let root = kit.root(Transform::from_translation(far));
                kit.adopt(root, &kids);
                let cam = kit.commands.spawn((
                    Camera3d::default(),
                    Camera { clear_color: ClearColorConfig::Custom(Color::srgb(0.75, 0.86, 0.95)), ..default() },
                    RenderTarget::Image(target.clone().into()),
                    Projection::Perspective(PerspectiveProjection { fov, ..default() }),
                    Tonemapping::AcesFitted,
                    Transform::from_translation(far + eye).looking_at(far + look, Vec3::Y),
                )).id();
                [root, cam]
            })
            .unwrap();
        self.run(1.0);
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
            v.push(kit.avatar(p, Transform::from_xyz((i as f32 - 3.5) * 0.66, 0.0, 0.0)));
        }
        v
    });
    s.stage("faces", Vec3::new(0.0, 1.55, 3.0), Vec3::Y * 1.5, 0.42, |kit| {
        [AvatarSpec::michael()].iter().chain(&spec::presets()[..4]).enumerate()
            .map(|(i, p)| kit.avatar(&AvatarSpec { height: 2, ..p.clone() }, Transform::from_xyz((i as f32 - 2.0) * 0.5, 0.0, 0.0).with_rotation(Quat::from_rotation_y((i as f32 - 2.0) * 0.25))))
            .collect()
    });
    s.stage("poses", eye + Vec3::Y * 0.6, Vec3::Y * 1.3, 0.62, |kit| {
        use crate::avatar::Anim::*;
        let mut v = vec![floor(kit, Tex::Sand)];
        for (i, a) in [Walk, Run, Jump, Slam, Wave, Cheer, Sad, LookUp, Think, HoldHands, Present].into_iter().enumerate() {
            let q = Quat::from_rotation_y(if i < 4 { 1.0 } else { 0.0 });
            let at = Transform::from_xyz((i % 6) as f32 * 1.15 - 2.9, 0.0, if i < 6 { 0.0 } else { -2.5 }).with_rotation(q);
            v.push(kit.avatar_playing(&spec::presets()[i % 8], at, a, 0.33));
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
    board(&mut s);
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
    for (name, overlay) in [("ov-qr", Overlay::Qr), ("ov-music", Overlay::Music), ("ov-ask", Overlay::MusicPrompt), ("ov-detail", Overlay::Detail(Game::Minigame(crate::minigames::MinigameId::GiftTower)))] {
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
        let mut seats = s.app.world_mut().resource_mut::<Seats>();
        seats.join(1, "a");
        seats.leave(1);
        s.run(1.2);
        if var("AT", "0").starts_with('0') {
            s.snap(&format!("{name}-0"));
        }
        s.act(UiAction::Begin);
        s.run(2.6);
        let mut now = 0.0;
        for (k, t) in times.iter().enumerate() {
            s.run(t - now);
            now = *t;
            s.snap(&format!("{name}-{}", k + 1));
        }
        if id == MinigameId::Barrels {
            let o = (0..people).map(|k| Outcome { place: k + 1, detail: "9 puntos · mejor: 12,3 cm".into() }).collect();
            s.app.world_mut().resource_mut::<Run>().finish(o);
            s.run(1.0);
            s.snap(&format!("{name}-podium"));
            s.act(UiAction::Open(Overlay::Pause));
            s.run(1.0);
            s.snap(&format!("{name}-pause"));
        }
        s.act(UiAction::ExitToMenu);
    }
}

/// Tablero en sus momentos clave. Cada jugada se prepara colocando a los jugadores.
fn board(s: &mut Studio) {
    use crate::board::{Board, rules::Place::*};
    let views: [(&str, [crate::board::rules::Place; 4], u8, &[f32]); 14] = [
        ("bd-start", [Isle(1), Isle(4), Isle(9), Isle(13)], 1, &[0.6, 1.6]),
        ("bd-plus", [Isle(1), Isle(4), Isle(9), Isle(13)], 2, &[2.7]),
        ("bd-ufo", [Isle(12), Isle(33), Isle(40), Isle(44)], 2, &[3.4]),
        ("bd-tornado", [Isle(23), Isle(20), Under(4), Isle(0)], 2, &[3.8]),
        ("bd-wall", [Isle(20), Isle(21), Isle(23), Isle(28)], 2, &[2.6, 5.6]),
        ("bd-dino", [Isle(35), Isle(38), Isle(23), Isle(28)], 2, &[4.0]),
        ("bd-under", [Under(2), Under(4), Under(8), Isle(28)], 2, &[1.6]),
        ("bd-volcano", [Isle(29), Isle(30), Isle(47), Isle(28)], 2, &[2.6, 4.0]),
        ("bd-erupted", [Isle(51), Isle(49), Isle(47), Isle(28)], 1, &[0.5, 3.0]),
        ("bd-high", [Isle(65), Isle(63), Isle(36), Isle(66)], 1, &[1.2]),
        ("bd-goal", [Isle(71), Isle(70), Isle(69), Isle(39)], 2, &[2.6]),
        ("bd-versus", [Isle(37), Isle(35), Isle(47), Isle(28)], 2, &[3.2]),
        ("bd-duel", [Isle(28), Isle(26), Isle(47), Isle(20)], 2, &[3.2]),
        ("bd-aerial", [Isle(2), Isle(70), Isle(36), Under(3)], 2, &[1.6]),
    ];
    if !views.iter().any(|v| s.wants(v.0)) && !s.wants("bd-intro") {
        return;
    }
    s.act(UiAction::AcceptGame(Game::Mode(crate::catalog::Mode::Island)));
    s.act(UiAction::SetPlayers(4));
    s.act(UiAction::Start);
    if s.wants("bd-intro") {
        s.run(0.4);
        s.snap("bd-intro");
        s.run(0.9);
        s.snap("bd-intro2");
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
