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
use crate::catalog::Filter;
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
        let only = std::env::var("ONLY").ok();
        // Las fotos de las tarjetas tardan casi un minuto: solo se hacen si se van a ver.
        let cards = ["title", "menu", "home", "select", "tips", "records", "lobby", "ov-", "tab-"];
        if only.as_ref().is_some_and(|o| !o.split(',').any(|o| cards.iter().any(|c| o.contains(c) || c.contains(o)))) {
            crate::booth::skip_cards(app.world_mut());
        }
        Self { app, target, folder, only }
    }

    pub fn wants(&self, name: &str) -> bool {
        self.only.as_ref().is_none_or(|o| o.split(',').any(|o| name.contains(o)))
    }

    pub fn run(&mut self, seconds: f32) {
        // Dibujar por software es lento: las cámaras solo se encienden al hacer la foto.
        // Las del fotomatón, que van por debajo de cero, siguen a lo suyo.
        self.frames((seconds * 20.0) as usize, false);
    }

    fn frames(&mut self, n: usize, on: bool) {
        for _ in 0..n {
            self.app.world_mut().run_system_once(move |mut q: Query<&mut Camera, Without<Off>>| q.iter_mut().filter(|c| c.order >= 0).for_each(|mut c| c.is_active = on)).unwrap();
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
        self.frames(3, true);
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
    board(&mut s);
    parties(&mut s);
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
        let mut seats = s.app.world_mut().resource_mut::<Seats>();
        seats.join(1, "a");
        seats.leave(1);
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

/// Barco balancín a medias, en la travesía que se quiera ver.
fn boat(w: &mut World, v: Voyage, aboard: usize, end: &str) {
    w.resource_mut::<Lobby>().voyage = v;
    w.resource_mut::<crate::modes::balance_boat::Sailing>().show(v, aboard, end);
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
        ("lw-luck", Mode::LuckyWheel, |w| w.resource_mut::<Wheel>().show(8, true), &[2.4]),
        ("bg-pick", Mode::Bingo, |_| (), &[4.0, 8.0]),
        ("bg-ball", Mode::Bingo, |w| w.resource_mut::<Bingo>().nearly(), &[1.2, 3.4]),
        ("bg-won", Mode::Bingo, |w| w.resource_mut::<Bingo>().nearly(), &[7.5]),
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
        for (i, at) in at.iter().enumerate() {
            s.run(at - t);
            t = *at;
            s.snap(&format!("{name}-{i}"));
        }
        s.act(UiAction::ExitToMenu);
    }
}
