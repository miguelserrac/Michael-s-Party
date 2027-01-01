//! De la mesa al minijuego y vuelta, sin cortes. Al pedir el cambio de pantalla, `intercept` lo
//! retiene y baja un telón con el tema del modo (`themes.rs`), con los avatares de la partida
//! encima. La pantalla cambia con todo tapado; se presenta el minijuego según su tipo o se
//! cuenta quién ha ganado (`cast.rs`), y el telón se abre sobre la pantalla nueva ya montada.
//!
//! Se dibuja con su propia cámara y sus propias luces, en una capa aparte y por encima de todo:
//! así no toca ni la escena que se va ni la que llega.

mod cast;
pub mod themes;

use std::f32::consts::{FRAC_PI_2, TAU};

use bevy::camera::{CameraMainTextureUsages, CameraOutputMode, RenderTarget};
use bevy::camera::visibility::{RenderLayers, VisibilitySystems};
use bevy::core_pipeline::tonemapping::Tonemapping;
use bevy::pbr::{DistanceFog, FogFalloff};
use bevy::prelude::*;
use bevy::render::render_resource::{BlendState, TextureFormat, TextureUsages};
use bevy::ui::UiTargetCamera;

use crate::audio::{Sfx, sfx};
use crate::avatar::{Anim, AvatarAnim};
use crate::catalog::{Filter, Mode};
use crate::geo::*;
use crate::input::{Nav, Press};
use crate::kit::Kit;
use crate::minigames::Run;
use crate::minigames::decor::star;
use crate::modes::globe_sights;
use crate::network::{Button, Buzz, Haptic, PhoneView, PhoneViews, host};
use crate::props;
use crate::rehearsal::Rehearsal;
use crate::state::*;
use crate::textures::Tex;
use crate::ui::nav::Spring;
use crate::ui::scenery::MainCamera;
use crate::ui::widgets::*;
use crate::ui::{Activate, UiAction, canvas};
use cast::{Side, Spoils, Spot, Token};
use themes::{EDGE, Piece, Theme, WALL, half, half_at};

/// La cámara mira de frente desde aquí, siempre recta.
pub const EYE: Vec3 = Vec3::new(0.0, 1.55, 11.9);
pub const FOV: f32 = 0.5;

/// Capa de dibujo del telón: ni la ve la cámara del juego ni la alumbra su sol.
const LAYER: usize = 7;

/// Lo que dura cada parte, en segundos. Entre todas no llegan a tres.
const CLOSE: f32 = 0.62;
const SHOW_OUT: f32 = 1.62;
const SHOW_BACK: f32 = 1.6;
const OPEN: f32 = 0.5;
/// Fotogramas de la pantalla nueva que se dibujan tapados antes de enseñarla.
const FRAMES: u32 = 5;
/// Lo que se adelanta la pantalla nueva a que la destapen, para que su primer rótulo ya esté.
const AHEAD: f32 = 0.12;
/// La música empieza a cambiar un poco antes del golpe: es lo que dura su fundido.
const FADE: f32 = 0.35;
/// Tope por si la pantalla nueva no llegase nunca.
const GIVE_UP: f32 = 3.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Beat {
    /// El telón se cierra.
    Close,
    /// Tapado del todo, mientras cambia la pantalla.
    Hold,
    /// Presentación, o qué ha pasado.
    Show,
    Open,
}

/// Una transición en marcha.
struct Act {
    theme: Theme,
    to: Screen,
    /// Vuelta de un minijuego: lo que se cuenta.
    back: Option<Spoils>,
    beat: Beat,
    /// Segundos en la parte actual y en total.
    t: f32,
    age: f32,
    /// Fotogramas con la pantalla nueva puesta.
    frames: u32,
    skipped: bool,
    parade: Vec<Spot>,
    spots: Vec<Spot>,
    side: Side,
    /// Lo que lleva cada uno del salto a su sitio.
    hop: Vec<f32>,
}

impl Act {
    /// La cámara se acerca muy despacio durante la presentación.
    fn zoom(&self) -> f32 {
        1.0 + match self.beat {
            Beat::Close | Beat::Hold => 0.0,
            Beat::Show => 0.045 * self.k(),
            Beat::Open => if self.skipped { 0.0 } else { 0.045 },
        }
    }

    fn length(&self) -> f32 {
        match self.beat {
            Beat::Close => CLOSE,
            Beat::Hold => GIVE_UP,
            Beat::Show => if self.back.is_some() { SHOW_BACK } else { SHOW_OUT },
            Beat::Open => OPEN,
        }
    }

    fn k(&self) -> f32 {
        (self.t / self.length()).clamp(0.0, 1.0)
    }
}

#[derive(Resource)]
pub struct Transit {
    act: Option<Act>,
    /// Apagadas, las pantallas cambian de golpe: para las capturas de otras cosas.
    pub on: bool,
    /// También al lanzar un minijuego suelto desde el menú.
    pub menus: bool,
}

impl Default for Transit {
    fn default() -> Self {
        Self { act: None, on: true, menus: true }
    }
}

impl Transit {
    pub fn idle(&self) -> bool {
        self.act.is_none()
    }

    /// La pantalla de debajo ya puede avanzar: se está destapando, o le falta nada.
    pub fn settled(&self) -> bool {
        self.act.as_ref().is_none_or(|a| a.beat == Beat::Open || a.beat == Beat::Show && a.frames >= FRAMES && a.t > a.length() - AHEAD)
    }

    /// Pantalla a la que se va, en cuanto la música tiene que saberlo.
    pub fn heading(&self) -> Option<Screen> {
        self.act.as_ref().filter(|a| a.beat != Beat::Close || a.t > CLOSE - FADE).map(|a| a.to)
    }

    /// Pantalla a la que lleva el telón, desde el primer momento y hasta que se pone.
    pub fn bound(&self) -> Option<Screen> {
        self.act.as_ref().filter(|a| a.frames == 0).map(|a| a.to)
    }

    fn skip(&mut self) {
        if let Some(a) = &mut self.act
            && a.age > 0.25
        {
            a.skipped = true;
        }
    }
}

/// Condición para lo que no debe avanzar mientras no se vea.
pub fn settled(t: Option<Res<Transit>>) -> bool {
    t.is_none_or(|t| t.settled())
}

pub fn plugin(app: &mut App) {
    app.init_resource::<Transit>()
        .add_systems(Startup, warm_up)
        .add_systems(PreUpdate, intercept.after(crate::input::keyboard))
        .add_systems(Update, (cool_down, (skip, tick, act, captions).chain().after(crate::ui::UiFlow)))
        .add_systems(PostUpdate, to_layer.before(VisibilitySystems::CheckVisibility).before(VisibilitySystems::VisibilityPropagate));
}

// ---------------------------------------------------------------- Escena

/// Raíz de todo lo que se dibuja en la capa del telón.
#[derive(Component)]
pub struct Backstage;

#[derive(Component)]
struct StageCam;

/// Todo lo que se mueve, y cómo.
#[derive(Component)]
enum Part {
    Piece(Piece),
    /// Tapa cualquier rendija con el telón cerrado.
    Wall,
    Person(usize),
    /// Mancha de sombra a los pies.
    Blob(usize),
    /// Vagoneta de cada hoja: su lado y su centro.
    Cart(f32, f32),
    Plane(f32),
    Propeller,
    Stamp,
    Cannon(f32),
    Panel(f32),
    Token(usize),
    /// Polvo, espuma o papelillos: velocidad, giro y vida que le queda.
    Bit(Vec3, Vec3, f32),
}

/// Rótulos, que siguen a lo suyo.
#[derive(Component, Clone, Copy)]
enum Caption {
    Title,
    /// De quién es, a qué altura va y lo que ocupa.
    Name(usize, f32, f32),
    Versus(f32),
    Banner,
}

#[derive(Component)]
struct Warm(u8);

fn camera_bundle(order: isize) -> impl Bundle {
    // Dibuja en una textura propia y transparente que se funde con lo ya pintado, letreros
    // incluidos. Pedir un uso más es lo que hace que Bevy no la comparta con la del juego.
    let output_mode = CameraOutputMode::Write { blend_state: Some(BlendState::PREMULTIPLIED_ALPHA_BLENDING), clear_color: ClearColorConfig::None };
    (
        Camera3d::default(),
        Camera { order, clear_color: ClearColorConfig::Custom(Color::NONE), output_mode, ..default() },
        CameraMainTextureUsages::default().with(TextureUsages::COPY_DST),
        Projection::Perspective(PerspectiveProjection { fov: FOV, ..default() }),
        Tonemapping::AcesFitted,
        Msaa::Sample4,
        // Sin bruma que se note: está para compartir los sombreadores de la partida.
        DistanceFog { color: Color::WHITE, falloff: FogFalloff::Linear { start: 400.0, end: 900.0 }, ..default() },
        AmbientLight { color: hex(0xeaf0ff), brightness: 900.0, ..default() },
        RenderLayers::layer(LAYER),
        Transform::from_translation(EYE),
    )
}

fn light() -> impl Bundle {
    (
        DirectionalLight { color: hex(0xfff2dc), illuminance: 9_000.0, ..default() },
        RenderLayers::layer(LAYER),
        Transform::from_xyz(-3.5, 7.0, 8.0).looking_at(Vec3::ZERO, Vec3::Y),
    )
}

/// Los primeros fotogramas del juego dibujan en pequeño una pieza de cada material: si no, el
/// primer telón daría un tirón al prepararlos.
fn warm_up(mut kit: Kit) {
    let image = Image::new_target_texture(64, 36, TextureFormat::Rgba8UnormSrgb, None);
    let image = kit.images.add(image);
    let root = kit.root(Transform::IDENTITY);
    kit.commands.entity(root).insert((Backstage, Warm(12)));
    let cam = kit.commands.spawn((camera_bundle(-40), RenderTarget::Image(image.into()))).id();
    let lamp = kit.commands.spawn(light()).id();
    let toy = kit.mats.toy.clone();
    let mesh = kit.cached_kind("telón: caramelo", 0, || (Theme::Menu.pieces()[0].make)(0));
    let wall = kit.commands.spawn((Mesh3d(mesh), MeshMaterial3d(toy), Transform::IDENTITY)).id();
    let who = kit.avatar(&crate::avatar::AvatarSpec::default(), Transform::IDENTITY);
    let blob = blob(&mut kit);
    let ball = kit.ball();
    let paint = kit.paint(Theme::Menu.wall(), true);
    let bit = kit.commands.spawn((Mesh3d(ball), MeshMaterial3d(paint), Transform::from_xyz(1.0, 1.0, 0.0))).id();
    kit.adopt(root, &[cam, lamp, wall, who, blob, bit]);
}

fn cool_down(mut commands: Commands, mut q: Query<(Entity, &mut Warm)>) {
    for (e, mut w) in &mut q {
        w.0 -= 1;
        if w.0 == 0 {
            commands.entity(e).despawn();
        }
    }
}

/// Todo lo que cuelga del telón se dibuja en su capa y solo en ella.
fn to_layer(mut commands: Commands, new: Query<Entity, (Added<Mesh3d>, Without<RenderLayers>)>, up: Query<&ChildOf>, stage: Query<(), With<Backstage>>) {
    if stage.is_empty() {
        return;
    }
    for e in &new {
        if up.iter_ancestors(e).any(|a| stage.contains(a)) {
            commands.entity(e).insert(RenderLayers::layer(LAYER));
        }
    }
}

fn blob(kit: &mut Kit) -> Entity {
    let mesh = kit.cached("telón: sombra", || {
        let mut g = Geo::new();
        g.disc(Vec3::ZERO, 0.46, Color::WHITE);
        g
    });
    let m = kit.material("telón: sombra", Color::srgba(0.08, 0.05, 0.16, 0.3), |c| StandardMaterial { base_color: c, unlit: true, alpha_mode: AlphaMode::Blend, ..default() });
    kit.commands.spawn((Mesh3d(mesh), MeshMaterial3d(m), Transform::from_scale(Vec3::ZERO))).id()
}

/// Con qué telón se va de una pantalla a otra; si no hay, se cambia sin más.
fn theme(from: Screen, to: Screen, mode: Option<Mode>, menus: bool) -> Option<Theme> {
    match (from, to) {
        (Screen::Board | Screen::Party, Screen::Minigame) | (Screen::Minigame, Screen::Board | Screen::Party) => Some(mode.map_or(Theme::Menu, Theme::of)),
        // «Otra vez» y «Cambiar papeles» van directos: ya se sabe a qué se juega.
        (Screen::Minigame | Screen::Title, Screen::Minigame) => None,
        (_, Screen::Minigame) if menus => Some(Theme::Menu),
        _ => None,
    }
}

/// Retiene el cambio de pantalla y levanta el telón. Va antes de que Bevy lo aplique.
fn intercept(
    mut kit: Kit,
    mut transit: ResMut<Transit>,
    mut next: ResMut<NextState<Screen>>,
    screen: Res<State<Screen>>,
    run: Res<Run>,
    lobby: Res<Lobby>,
    session: Res<Session>,
    main: Query<Option<&RenderTarget>, With<MainCamera>>,
    old: Query<Entity, (With<Backstage>, Without<Warm>)>,
) {
    let to = match &*next {
        NextState::Pending(s) | NextState::PendingIfNeq(s) => *s,
        NextState::Unchanged => return,
    };
    if let Some(a) = &transit.act {
        // Es el nuestro, o alguien se va a otro sitio: entonces el telón sobra.
        if a.to == to {
            if a.beat == Beat::Close {
                next.reset();
            }
        } else {
            transit.act = None;
            old.iter().for_each(|e| kit.commands.entity(e).despawn());
        }
        return;
    }
    let mode = match lobby.game {
        Game::Mode(m) => Some(m),
        _ => None,
    };
    let from = *screen.get();
    let Some(theme) = theme(from, to, mode, transit.menus).filter(|_| transit.on && session.len() > 0) else { return };
    let n = session.len();
    let names: Vec<String> = (0..n).map(|i| session.name(i).to_string()).collect();
    let back = (from == Screen::Minigame && run.outcomes.len() == n).then(|| cast::spoils(theme, &run, &names));
    if from == Screen::Minigame && back.is_none() {
        return;
    }
    next.reset();
    let parade = cast::parade(n);
    let spots = if back.is_some() { cast::homecoming(&run.outcomes, run.coop.is_some(), run.id.family() != Filter::Everyone) } else { parade.clone() };

    let root = kit.root(Transform::IDENTITY);
    kit.commands.entity(root).insert(Backstage);
    let mut kids = vec![kit.commands.spawn(light()).id()];
    let cam = kit.commands.spawn((camera_bundle(5), StageCam)).id();
    if let Some(Some(t)) = main.iter().next() {
        kit.commands.entity(cam).insert(t.clone());
    }
    kids.push(cam);
    let toy = kit.mats.toy.clone();
    let hidden = Transform::from_scale(Vec3::ZERO);
    for p in theme.pieces() {
        let mesh = kit.cached_kind(p.name, p.kind, || (p.make)(p.kind));
        kids.push(kit.commands.spawn((Mesh3d(mesh), MeshMaterial3d(toy.clone()), hidden, Part::Piece(p))).id());
    }
    let sheet = kit.cached("telón: pared", || {
        let mut g = Geo::new();
        g.block(Vec3::ZERO, Vec3::new(24.0, 12.0, 0.1), Color::WHITE);
        g
    });
    let paint = kit.paint(theme.wall(), true);
    kids.push(kit.commands.spawn((Mesh3d(sheet), MeshMaterial3d(paint), hidden, Part::Wall)).id());
    for i in 0..n {
        let spec = session.players[i].spec.clone();
        let who = kit.avatar_playing(&spec, hidden, ride_anim(theme), i as f32 * 0.37);
        kit.commands.entity(who).insert(Part::Person(i));
        let shade = blob(&mut kit);
        kit.commands.entity(shade).insert(Part::Blob(i));
        kids.extend([who, shade]);
    }
    kids.extend(extras(&mut kit, theme, &parade));
    if let Some(s) = &back {
        for (i, (_, token)) in s.tags.iter().enumerate() {
            let Some(t) = *token else { continue };
            let mesh = kit.cached_kind("telón: premio", t as usize, || token_geo(t));
            kids.push(kit.commands.spawn((Mesh3d(mesh), MeshMaterial3d(toy.clone()), hidden, Part::Token(i))).id());
        }
    }
    kit.adopt(root, &kids);
    sfx(&mut kit.commands, Sfx::Whoosh);
    if theme == Theme::Bingo {
        sfx(&mut kit.commands, Sfx::Quake);
    }
    transit.act = Some(Act { theme, to, back, beat: Beat::Close, t: 0.0, age: 0.0, frames: 0, skipped: false, parade, spots, side: Side::None, hop: vec![0.0; n] });
}

/// Los guiños de cada modo: vagonetas, avionetas, matasellos y cañones de confeti.
fn extras(kit: &mut Kit, theme: Theme, parade: &[Spot]) -> Vec<Entity> {
    let toy = kit.mats.toy.clone();
    let hidden = Transform::from_scale(Vec3::ZERO);
    let mut v = vec![];
    let mut put = |kit: &mut Kit, mesh, part: Part| {
        let e = kit.commands.spawn((Mesh3d(mesh), MeshMaterial3d(toy.clone()), hidden, part)).id();
        v.push(e);
        e
    };
    for s in [-1.0f32, 1.0] {
        match theme {
            Theme::Isle => {
                let xs: Vec<f32> = parade.iter().map(|p| p.at.x).filter(|x| x * s > 0.0).collect();
                if !xs.is_empty() {
                    let size = parade[0].size;
                    let mid = xs.iter().sum::<f32>() / xs.len() as f32;
                    // La caja se mide en décimas: así cada tamaño se construye una sola vez.
                    let long = (((xs.len() - 1) as f32 * 0.5 + 0.5) * (0.98 * size).min(1.16) * 10.0).round() as usize;
                    let mesh = kit.cached_kind("telón: vagoneta", long, || cart(long as f32 / 10.0));
                    put(kit, mesh, Part::Cart(s, mid));
                }
            }
            Theme::Tour => {
                let mesh = kit.cached("telón: avioneta", globe_sights::plane);
                let e = put(kit, mesh, Part::Plane(s));
                let blades = kit.cached("telón: hélice", globe_sights::propeller);
                let toy = kit.mats.toy.clone();
                let p = kit.commands.spawn((Mesh3d(blades), MeshMaterial3d(toy), Transform::from_xyz(0.0, 0.0, 1.22), Part::Propeller)).id();
                kit.adopt(e, &[p]);
            }
            Theme::Wheel => {
                let mesh = kit.cached("telón: cañón", cannon);
                put(kit, mesh, Part::Cannon(s));
            }
            _ => {}
        }
    }
    if theme == Theme::Tour {
        let mesh = kit.cached("telón: matasellos", postmark);
        put(kit, mesh, Part::Stamp);
    }
    v
}

/// Vagoneta a lo largo de X; `half` es media caja. Los de dentro asoman de cintura para arriba.
fn cart(half: f32) -> Geo {
    let mut g = Geo::new();
    let (red, gold, coal) = (hex(0xd2453a), hex(0xf0b93c), hex(0x34303c));
    g.tex(Tex::Metal).rounded_box(Vec3::new(0.0, 0.42, 0.0), Vec3::new(half, 0.08, 0.6), 0.04, hex(0x8a92aa));
    for s in [-1.0f32, 1.0] {
        g.rounded_box(Vec3::new(0.0, 0.82, s * 0.6), Vec3::new(half, 0.43, 0.05), 0.04, red);
        g.rounded_box(Vec3::new(s * half, 0.82, 0.0), Vec3::new(0.05, 0.43, 0.62), 0.04, darken(red, 0.12));
        g.capsule(Vec3::new(-half, 1.27, s * 0.6), Vec3::new(half, 1.27, s * 0.6), 0.055, 0.055, gold);
        g.capsule(Vec3::new(s * half, 1.27, -0.6), Vec3::new(s * half, 1.27, 0.6), 0.055, 0.055, gold);
        for w in [-1.0f32, 1.0] {
            g.torus_oriented(Vec3::new(w * half * 0.62, 0.26, s * 0.48), Quat::from_rotation_x(FRAC_PI_2), 0.2, 0.07, coal);
            g.ball(Vec3::new(w * half * 0.62, 0.26, s * 0.5), 0.09, gold);
        }
    }
    let rivets = (half * 4.0) as i32;
    for i in -rivets..=rivets {
        g.ball(Vec3::new(i as f32 / (rivets as f32 + 0.6) * half, 1.08, 0.655), 0.04, gold);
    }
    g.prism(&star_outline(5, 0.24, 0.11), 0.05, Transform::from_xyz(0.0, 0.76, 0.67), gold);
    g
}

/// Matasellos: dos aros con una estrella y las ondas que tachan el sello.
fn postmark() -> Geo {
    let mut g = Geo::new();
    let ink = hex(0xc8324a);
    let ring = |r: f32| (0..=40).map(|i| (Vec2::from_angle(i as f32 / 40.0 * TAU) * r).extend(0.0)).collect::<Vec<_>>();
    g.tex(Tex::Plain).tube(&ring(0.86), 0.05, ink).tube(&ring(0.6), 0.03, ink);
    g.prism(&star_outline(5, 0.42, 0.19), 0.05, Transform::IDENTITY, ink);
    for i in 0..12 {
        let a = i as f32 / 12.0 * TAU;
        g.ball((Vec2::from_angle(a) * 0.73).extend(0.0), 0.045, ink);
    }
    for k in 0..4 {
        let pts: Vec<Vec3> = (0..=24).map(|i| Vec3::new(0.95 + i as f32 * 0.075, 0.36 - 0.24 * k as f32 + 0.07 * (i as f32 * 0.8).sin(), 0.0)).collect();
        g.tube(&pts, 0.035, ink);
    }
    g
}

/// Cañón de confeti de plató, con la boca hacia arriba y hacia dentro.
fn cannon() -> Geo {
    let mut g = Geo::new();
    let (body, gold) = (hex(0x7a4bdd), hex(0xffc83a));
    g.tex(Tex::Wood).rounded_box(Vec3::new(0.0, 0.12, 0.0), Vec3::new(0.36, 0.1, 0.24), 0.05, hex(0x8f5c38));
    let mut tube = Geo::new();
    tube.tex(Tex::Plain).lathe(Vec3::ZERO, &[(0.0, -0.3), (0.2, -0.24), (0.24, 0.0), (0.2, 0.5), (0.27, 0.62), (0.22, 0.62), (0.16, 0.3), (0.0, 0.3)], 20, body);
    tube.torus(Vec3::Y * 0.62, 0.24, 0.04, gold).torus(Vec3::Y * 0.12, 0.23, 0.03, gold);
    g.append(&tube, Transform::from_xyz(0.0, 0.42, 0.0));
    for s in [-1.0f32, 1.0] {
        g.torus_oriented(Vec3::new(0.0, 0.26, s * 0.27), Quat::from_rotation_x(FRAC_PI_2), 0.2, 0.05, gold).ball(Vec3::new(0.0, 0.26, s * 0.27), 0.07, gold);
    }
    g
}

fn token_geo(t: Token) -> Geo {
    let mut g = Geo::new();
    match t {
        Token::Gold => return props::die(hex(0xffc62e), hex(0x7a4a00)),
        Token::Silver => return props::die(hex(0xb9c3d6), hex(0x3a4358)),
        Token::Bronze => return props::die(hex(0xc9803f), hex(0x4a2408)),
        Token::Dice => return props::die(hex(0xfffaf0), hex(0x2f3350)),
        Token::Coin => {
            g.tex(Tex::Metal).cylinder_z(Vec3::ZERO, 0.52, 0.08, hex(0xffc62e));
            for s in [-1.0f32, 1.0] {
                g.torus_oriented(Vec3::Z * s * 0.08, Quat::from_rotation_x(FRAC_PI_2), 0.46, 0.045, hex(0xffe08a));
                g.append(&star(0.3, hex(0xfff0b8)), Transform::from_xyz(0.0, 0.0, s * 0.08));
            }
        }
        Token::Star => return star(0.6, hex(0xffc62e)),
        Token::Heart => {
            g.append(&props::heart(hex(0xf2406c)), Transform::from_scale(Vec3::splat(0.55)));
        }
    }
    g
}

/// Medio fondo de color, con el canto en diagonal. El color va por número: jugadores y equipos.
fn panel(s: f32, c: Color) -> Geo {
    let mut g = Geo::new();
    const TOP: f32 = 3.72;
    let lean = |y: f32| 0.34 * (y - TOP / 2.0);
    let far = 15.0;
    g.tex(Tex::Plain).prism(&[Vec2::new(lean(0.0), 0.0), Vec2::new(s * far, 0.0), Vec2::new(s * far, TOP), Vec2::new(lean(TOP), TOP)], 0.08, Transform::IDENTITY, c);
    // Rayas que acompañan a la diagonal.
    for i in 0..7 {
        let x = s * (1.1 + i as f32 * 1.35);
        g.prism(&[Vec2::new(x + lean(0.0), 0.0), Vec2::new(x + lean(0.0) + 0.5, 0.0), Vec2::new(x + lean(TOP) + 0.5, TOP), Vec2::new(x + lean(TOP), TOP)], 0.02, Transform::from_xyz(0.0, 0.0, 0.05), lighten(c, 0.12));
    }
    for y in [0.0, TOP] {
        g.capsule(Vec3::new(lean(y), y, 0.04), Vec3::new(s * far, y, 0.04), 0.07, 0.07, Color::WHITE);
    }
    g.capsule(Vec3::new(lean(0.0), 0.0, 0.06), Vec3::new(lean(TOP), TOP, 0.06), 0.09, 0.09, Color::WHITE);
    g
}

// ---------------------------------------------------------------- Marcha

/// Se salta con el móvil 1, Espacio, Intro, Escape o un clic.
fn skip(mut transit: ResMut<Transit>, seats: Res<Seats>, mouse: Res<ButtonInput<MouseButton>>, mut nav: MessageReader<Nav>, mut press: MessageReader<Press>, mut actions: MessageReader<Activate>) {
    let boss = host(&seats).unwrap_or(0);
    let mut want = mouse.just_pressed(MouseButton::Left);
    want |= nav.read().filter(|n| matches!(n, Nav::Ok | Nav::Back)).count() > 0;
    want |= press.read().filter(|p| p.0 == boss || p.0 == 0).count() > 0;
    want |= actions.read().filter(|a| a.0 == UiAction::Skip).count() > 0;
    if want && !transit.idle() {
        transit.skip();
    }
}

fn tick(
    mut kit: Kit,
    mut transit: ResMut<Transit>,
    time: Res<Time<Real>>,
    mut next: ResMut<NextState<Screen>>,
    screen: Res<State<Screen>>,
    run: Res<Run>,
    session: Res<Session>,
    stage: Query<Entity, (With<Backstage>, Without<Warm>)>,
    cam: Query<Entity, With<StageCam>>,
    rehearsal: Res<Rehearsal>,
) {
    if transit.idle() {
        return;
    }
    let Some(a) = &mut transit.act else { return };
    let (Ok(root), Ok(cam)) = (stage.single(), cam.single()) else {
        // Sin escenario no hay nada que enseñar ni que esperar: se cambia de pantalla y listo.
        if a.beat == Beat::Close {
            warn!("La transición a {:?} se ha quedado sin escenario", a.to);
            (a.beat, a.t) = (Beat::Hold, 0.0);
            next.set(a.to);
        } else {
            transit.act = None;
            stage.iter().for_each(|e| kit.commands.entity(e).despawn());
        }
        return;
    };
    // Un tirón al montar la pantalla nueva no se come la animación.
    let dt = time.delta_secs().min(0.05);
    a.t += dt * if a.skipped && a.beat != Beat::Hold { 1.8 } else { 1.0 };
    a.age += dt;
    let arrived = *screen.get() == a.to;
    a.frames += u32::from(arrived && a.beat != Beat::Close);
    match a.beat {
        // Ya está cerrado, pero la escena aún se monta entre bastidores: mejor esperarla aquí, con
        // todo en movimiento, que quedarse de piedra montándola.
        Beat::Close if a.t >= CLOSE && a.to == Screen::Minigame && a.age < GIVE_UP && rehearsal.busy(run.id) => a.t = CLOSE,
        Beat::Close if a.t >= CLOSE => {
            (a.beat, a.t) = (Beat::Hold, 0.0);
            next.set(a.to);
            sfx(&mut kit.commands, a.theme.slam());
            for i in (0..session.len()).filter(|i| !session.players[*i].cpu) {
                kit.commands.write_message(Buzz(i, Haptic::Hit));
            }
            let v = burst(&mut kit, a.theme);
            kit.adopt(root, &v);
        }
        Beat::Hold if arrived => {
            (a.beat, a.t) = (Beat::Show, 0.0);
            let n = session.len();
            if a.back.is_none() {
                // Los papeles se reparten al entrar en el minijuego: ahora ya se saben.
                a.spots = cast::lineup(&run, n);
                a.side = cast::sides(&run, n);
            }
            if let Side::Pair(colors) = a.side {
                for (s, c) in [-1.0f32, 1.0].into_iter().zip(colors) {
                    let [r, g, b, _] = c.to_srgba().to_u8_array().map(usize::from);
                    let key = (r << 17 | g << 9 | b << 1) + usize::from(s > 0.0);
                    let mesh = kit.cached_kind("telón: bando", key, || panel(s, c));
                    let toy = kit.mats.toy.clone();
                    let e = kit.commands.spawn((Mesh3d(mesh), MeshMaterial3d(toy), Transform::from_scale(Vec3::ZERO), Part::Panel(s))).id();
                    kit.adopt(root, &[e]);
                }
            }
            if !a.skipped {
                let e = write(&mut kit.commands, a, &run, &session);
                kit.commands.entity(e).insert(UiTargetCamera(cam));
                sfx(&mut kit.commands, if a.back.is_none() { Sfx::Go } else if run.coop.is_some_and(|c| !c.cleared) { Sfx::Bad } else { Sfx::Good });
            }
        }
        // La pantalla no llega: mejor un corte que quedarse aquí.
        Beat::Hold if a.t >= GIVE_UP => {
            warn!("La transición a {:?} no ha llegado", a.to);
            (a.beat, a.t) = (Beat::Open, 0.0);
        }
        Beat::Show if a.frames >= FRAMES && (a.skipped || a.t >= a.length()) => {
            (a.beat, a.t) = (Beat::Open, 0.0);
            sfx(&mut kit.commands, Sfx::Whoosh);
        }
        Beat::Open if a.t >= OPEN => transit.act = None,
        _ => {}
    }
    if transit.idle() {
        stage.iter().for_each(|e| kit.commands.entity(e).despawn());
    }
}

/// Lo que salta con el golpe del cierre, de los colores de cada telón.
fn burst(kit: &mut Kit, theme: Theme) -> Vec<Entity> {
    let mut rng = rand::rng();
    let mut r = |a: f32, b: f32| rand::Rng::random_range(&mut rng, a..b);
    let mut v = vec![];
    let toy = kit.mats.toy.clone();
    for i in 0..46usize {
        let s = [-1.0f32, 1.0][i % 2];
        let c = match theme {
            Theme::Wheel | Theme::Menu | Theme::Bingo => PLAYER_COLORS[i / 2 % 8],
            t => t.dust(),
        };
        let round = matches!(theme, Theme::Isle | Theme::Boat | Theme::Tour);
        let (from, speed) = match theme {
            // Dos cañones en las esquinas.
            Theme::Wheel => (Vec3::new(s * 4.1, 0.7, 1.8), Vec3::new(-s * r(0.8, 4.6), r(5.0, 9.0), r(-1.0, 0.4))),
            // Toda la cresta de la ola.
            Theme::Boat => (Vec3::new(r(-5.0, 5.0), r(-0.4, 0.1), 1.9), Vec3::new(r(-0.8, 0.8), r(3.0, 5.6), r(0.0, 0.8))),
            Theme::Pairs => (Vec3::new(r(-5.0, 5.0), r(0.5, 4.0), -1.0), Vec3::new(r(-1.0, 1.0), r(0.5, 2.5), r(0.5, 2.0))),
            // La junta, de arriba abajo.
            _ => (Vec3::new(0.0, r(0.0, 4.4), WALL + 0.5), Vec3::new(s * r(1.2, 5.0), r(-0.4, 2.6), r(0.6, 2.4))),
        };
        let size = if round { r(0.04, 0.12) } else { r(0.8, 1.5) };
        let part = Part::Bit(speed, Vec3::new(r(-6.0, 6.0), r(-6.0, 6.0), r(-6.0, 6.0)), r(0.7, 1.15));
        let at = Transform::from_translation(from).with_scale(Vec3::splat(size));
        v.push(if round {
            let (mesh, m) = (kit.ball(), kit.paint(c, false));
            kit.commands.spawn((Mesh3d(mesh), MeshMaterial3d(m), at, part)).id()
        } else {
            let [cr, cg, cb, _] = c.to_srgba().to_u8_array().map(usize::from);
            let heart = theme == Theme::Friends;
            let mesh = kit.cached_kind("telón: papelillo", (cr << 17 | cg << 9 | cb << 1) + usize::from(heart), || {
                let mut g = Geo::new();
                if heart {
                    g.prism(&heart_outline(0.13), 0.04, Transform::IDENTITY, c);
                } else {
                    g.rounded_box(Vec3::ZERO, Vec3::new(0.085, 0.06, 0.01), 0.008, c);
                }
                g
            });
            kit.commands.spawn((Mesh3d(mesh), MeshMaterial3d(toy.clone()), at, part)).id()
        });
    }
    v
}

fn smooth(k: f32) -> f32 {
    let k = k.clamp(0.0, 1.0);
    k * k * (3.0 - 2.0 * k)
}

/// Llega, se pasa un poco y vuelve.
fn pop(k: f32) -> f32 {
    let k = k.clamp(0.0, 1.0) - 1.0;
    1.0 + 2.7 * k.powi(3) + 1.7 * k.powi(2)
}

/// Gesto con el que se llega en cada telón.
fn ride_anim(theme: Theme) -> Anim {
    match theme {
        Theme::Isle | Theme::Trio | Theme::Boat => Anim::Cheer,
        Theme::Tour => Anim::Wave,
        Theme::Pairs => Anim::Jump,
        Theme::Wheel | Theme::Bingo | Theme::Friends | Theme::Menu => Anim::Run,
    }
}

/// Dónde está alguien mientras se cierra el telón, y hacia dónde mira.
fn riding(theme: Theme, p: &Spot, i: usize, n: usize, k: f32, aspect: f32) -> (Vec3, f32) {
    let s = p.at.x.signum();
    let on = match theme {
        Theme::Isle => Vec3::new(p.at.x, 0.44, -0.5),
        // Corren delante de la bola, desde la izquierda.
        Theme::Bingo => {
            let from = -half(aspect) - 0.8 - 0.95 * (n - 1 - i) as f32;
            return (Vec3::new(from + (p.at.x - from) * (k * 1.3).min(1.0).powf(0.85), 0.0, p.at.z), if k < 0.75 { 1.0 } else { 0.0 });
        }
        _ => p.at,
    };
    let yaw = if ride_anim(theme) == Anim::Run && k < 0.92 { -s * 1.05 } else { 0.0 };
    (on + theme.shift(p.at.x, Beat::Close, k, aspect), yaw)
}

/// Coloca todo lo que hay en escena.
fn act(
    mut commands: Commands,
    mut transit: ResMut<Transit>,
    time: Res<Time<Real>>,
    window: Query<&Window>,
    mut cam: Query<(&mut Transform, &mut Projection), (With<StageCam>, Without<Part>)>,
    mut parts: Query<(Entity, &mut Part, &mut Transform, Option<&mut AvatarAnim>)>,
) {
    if transit.idle() {
        return;
    }
    let Some(a) = &mut transit.act else { return };
    let dt = time.delta_secs().min(0.05);
    let shape = window.iter().next().map_or(16.0 / 9.0, |w| (w.width() / w.height().max(1.0)).max(0.2));
    // En ventanas estrechas se abre el ángulo, como en la partida: el lienzo 16:9 cabe siempre.
    let fit = (16.0 / 9.0 / shape).max(1.0);
    let aspect = shape.max(16.0 / 9.0);
    if let Ok((mut t, mut p)) = cam.single_mut() {
        let since = if a.beat == Beat::Close { 9.0 } else { a.age - CLOSE };
        let jolt = a.theme.weight() * (-9.0 * since.max(0.0)).exp();
        t.translation = EYE + Vec3::new((a.age * 71.0).sin(), (a.age * 83.0).cos(), 0.0) * jolt;
        if let Projection::Perspective(p) = &mut *p {
            p.fov = 2.0 * ((FOV / 2.0).tan() * fit / a.zoom()).atan();
        }
    }
    let (theme, beat, k, n) = (a.theme, a.beat, a.k(), a.parade.len());
    if beat == Beat::Show {
        for i in 0..n {
            a.hop[i] = ((a.t - 0.02 * i as f32) / 0.27).clamp(0.0, 1.0);
        }
    }
    // Un sitio para cada uno: lo comparten el muñeco, su sombra y su premio.
    let place = |i: usize| -> (Vec3, f32, f32) {
        let (p, q, h) = (&a.parade[i], &a.spots[i], a.hop[i]);
        let (from, turn) = riding(theme, p, i, n, if beat == Beat::Close { k } else { 1.0 }, aspect);
        let mut at = from.lerp(q.at, smooth(h)) + Vec3::Y * 2.2 * h * (1.0 - h);
        let mut yaw = turn + (q.yaw - turn) * smooth(h);
        if beat == Beat::Open {
            let d = theme.shift(at.x, beat, k, aspect);
            at += d;
            if ride_anim(theme) == Anim::Run {
                yaw += (at.x.signum() * 1.1 - yaw) * smooth(k * 3.0);
            }
        }
        (at, p.size + (q.size - p.size) * smooth(h), yaw)
    };
    let shut = matches!(beat, Beat::Hold | Beat::Show);
    let show = if beat == Beat::Show { a.t } else if beat == Beat::Open { 9.0 } else { 0.0 };
    for (e, mut part, mut t, anim) in &mut parts {
        match &mut *part {
            Part::Piece(p) => *t = p.pose(theme, beat, k, aspect),
            Part::Wall => *t = Transform::from_xyz(0.0, EYE.y, WALL - 1.4).with_scale(Vec3::splat(f32::from(u8::from(shut)))),
            Part::Person(i) => {
                let (at, size, yaw) = place(*i);
                *t = Transform::from_translation(at).with_rotation(Quat::from_rotation_y(yaw)).with_scale(Vec3::splat(size));
                if let Some(mut anim) = anim {
                    let h = a.hop[*i];
                    let moves = a.parade[*i].at.distance(a.spots[*i].at) > 0.05 || theme == Theme::Isle;
                    anim.play(match beat {
                        Beat::Close | Beat::Hold => ride_anim(theme),
                        Beat::Show if h < 1.0 && moves => Anim::Jump,
                        Beat::Show => a.spots[*i].anim,
                        Beat::Open if ride_anim(theme) == Anim::Run => Anim::Run,
                        Beat::Open => Anim::Jump,
                    });
                }
            }
            Part::Blob(i) => {
                let (at, size, _) = place(*i);
                let floor = theme.shift(at.x, beat, k, aspect).y;
                let up = (at.y - floor).max(0.0);
                *t = Transform::from_xyz(at.x, floor + 0.02, at.z).with_scale(Vec3::new(1.0, 1.0, 0.7) * size * (1.0 - 0.6 * up.min(1.0)));
            }
            Part::Cart(s, mid) => {
                let d = theme.shift(*s, beat, k, aspect);
                let rattle = if beat == Beat::Close { 0.03 * (a.age * 55.0 + *s).sin().abs() } else { 0.0 };
                *t = Transform::from_translation(Vec3::new(*mid, rattle, -0.5) + d);
            }
            Part::Plane(s) => {
                // Remolcan cada una su media postal y siguen de largo.
                let q = a.age / (CLOSE + 0.55);
                let x = *s * (half_at(1.0, aspect) + 1.6) * (1.0 - 2.0 * q);
                let high = if *s < 0.0 { 3.45 } else { 2.75 };
                *t = Transform::from_xyz(x, high + 0.12 * (a.age * 9.0 + *s).sin(), if *s < 0.0 { 1.2 } else { 2.2 })
                    .with_rotation(Quat::from_rotation_y(-*s * FRAC_PI_2) * Quat::from_rotation_z(*s * 0.18))
                    .with_scale(Vec3::splat(if q < 1.0 { 0.72 } else { 0.0 }));
            }
            Part::Propeller => t.rotate_local_z(dt * 38.0),
            Part::Stamp => {
                let q = (show / 0.13).min(1.0);
                let at = Vec3::new(2.75, 2.7, WALL + 0.16 + 1.6 * (1.0 - q)) + theme.shift(1.0, beat, k, aspect);
                *t = Transform::from_translation(at).with_rotation(Quat::from_rotation_z(0.22)).with_scale(Vec3::splat(if show > 0.0 { 1.9 - 0.9 * q } else { 0.0 }));
            }
            Part::Cannon(s) => {
                let kick = if beat == Beat::Close { 0.0 } else { 0.2 * (-8.0 * (a.age - CLOSE)).exp() };
                let at = Vec3::new(*s * (half_at(EDGE, aspect) - 0.42), -kick * 0.3, EDGE - 0.25) + theme.shift(*s, beat, k, aspect);
                *t = Transform::from_translation(at).with_rotation(Quat::from_rotation_z(*s * (0.32 + kick))).with_scale(Vec3::splat(0.62));
            }
            Part::Panel(s) => {
                let q = 1.0 - (1.0 - (show / 0.22).min(1.0)).powi(3);
                let gone = if beat == Beat::Open { k.powf(1.9) } else { 0.0 };
                let x = split(a) + *s * (1.0 - q + gone) * (half(aspect) + 1.6);
                *t = Transform::from_xyz(x, 0.0, -1.12).with_scale(Vec3::ONE);
            }
            Part::Token(i) => {
                let (at, size, _) = place(*i);
                let q = pop((show - 0.42 - 0.05 * *i as f32) / 0.24);
                let bob = 0.05 * (a.age * 5.0 + *i as f32).sin();
                *t = Transform::from_translation(at + Vec3::Y * (1.98 * size + 0.42 + bob))
                    .with_rotation(Quat::from_rotation_y(0.75 * (a.age * 3.1 + *i as f32).sin()) * Quat::from_rotation_x(0.3))
                    .with_scale(Vec3::splat(if show > 0.42 + 0.05 * *i as f32 { 0.24 + 0.22 * size } else { 0.0 } * q));
            }
            Part::Bit(v, spin, left) => {
                *left -= dt;
                v.y -= 9.0 * dt;
                *v *= 1.0 - 1.3 * dt;
                t.translation += *v * dt;
                t.rotate_local(Quat::from_scaled_axis(*spin * dt));
                if *left < 0.3 {
                    t.scale *= 0.82;
                }
                if *left <= 0.0 {
                    commands.entity(e).despawn();
                }
            }
        }
    }
}

/// Por dónde pasa la diagonal que separa los dos bandos.
fn split(a: &Act) -> f32 {
    if let Side::Pair(_) = a.side { border(&a.spots) } else { 0.0 }
}

/// Quien va solo ocupa menos que el grupo: la diagonal le deja su sitio, y al grupo el resto.
fn border(spots: &[Spot]) -> f32 {
    const LONE: f32 = -1.15;
    let left: Vec<&Spot> = spots.iter().filter(|s| s.at.x < LONE).collect();
    if left.len() == 1 && left[0].at.x < -2.5 && left[0].size > 1.55 { LONE } else { 0.0 }
}

// ---------------------------------------------------------------- Rótulos

/// Dónde cae un punto de la escena en el lienzo de 1280×720.
fn project(p: Vec3) -> Vec2 {
    let k = CANVAS.y / 2.0 / ((EYE.z - p.z) * (FOV / 2.0).tan());
    Vec2::new(CANVAS.x / 2.0 + p.x * k, CANVAS.y / 2.0 - (p.y - EYE.y) * k)
}

/// Centro de un nombre de ancho `wide`, sin que se salga por un lado.
fn name_at(x: f32, wide: f32) -> f32 {
    let edge = wide / 2.0 + 14.0;
    x.clamp(edge, CANVAS.x - edge)
}

/// Dos renglones para los nombres cuando no caben seguidos: el de cada uno, de 0 a 1.
fn tiers(spots: &[Spot], wide: &[f32]) -> Vec<f32> {
    let mut order: Vec<usize> = (0..spots.len()).filter(|i| spots[*i].named).collect();
    order.sort_by(|a, b| spots[*a].at.x.total_cmp(&spots[*b].at.x));
    let crowded = order.windows(2).any(|w| {
        let [a, b] = [w[0], w[1]].map(|i| name_at(project(spots[i].at).x, wide[i]));
        b - a < (wide[w[0]] + wide[w[1]]) / 2.0 + 8.0
    });
    let mut v = vec![0.0; spots.len()];
    if crowded {
        order.iter().enumerate().for_each(|(k, i)| v[*i] = (k % 2) as f32);
    }
    v
}

/// Alto de una ficha con solo el nombre.
#[cfg(test)]
const NAME_TALL: f32 = 34.0;

/// Alto de una pastilla (`chip`) con letra de ese tamaño.
#[cfg(test)]
fn chip_tall(size: f32) -> f32 {
    size * 1.6 + 3.0
}

/// Sitio de los nombres y de los rótulos de bando, por debajo de los pies.
struct Tags {
    /// Lo que ocupa cada ficha a lo ancho y su altura desde arriba.
    wide: Vec<f32>,
    y: Vec<f32>,
    letter: f32,
    /// Centro y letra de los rótulos de bando.
    banner: (f32, f32),
}

/// `chars`: letras del nombre y del premio de cada cual. Con dos filas y rótulos debajo, todo se
/// aprieta un poco para que quede aire.
fn tags(spots: &[Spot], chars: &[(usize, usize)], back: bool, banners: bool) -> Tags {
    let letter = if chars.len() > 6 && banners { 20.0 } else { 22.0 };
    let wide: Vec<f32> = chars.iter().map(|(name, tag)| (*name as f32 * letter * 0.59).max(*tag as f32 * 10.6) + 24.0).collect();
    let rows = tiers(spots, &wide);
    let tight = banners && rows.iter().any(|r| *r > 0.0);
    let (top, step) = if back { (590.0, 60.0) } else if tight { (574.0, 39.0) } else { (590.0, 40.0) };
    Tags { y: rows.iter().map(|r| top + r * step).collect(), wide, letter, banner: if tight { (685.0, 26.0) } else { (682.0, 32.0) } }
}

/// Letra de un rótulo para que quepa en `room`.
fn fit(text: &str, size: f32, room: f32) -> f32 {
    (room / (text.chars().count().max(1) as f32 * 0.56)).min(size)
}

fn write(commands: &mut Commands, a: &Act, run: &Run, session: &Session) -> Entity {
    let n = session.len();
    let c = a.theme.color();
    let name = |i: usize| session.name(i).to_string();
    let tag = |i: usize| a.back.as_ref().map_or(String::new(), |s| s.tags[i].0.clone());
    let banners = if let (None, Side::Pair(_)) = (&a.back, &a.side) { cast::banners(run, n, name) } else { None };
    let chars: Vec<(usize, usize)> = (0..n).map(|i| (name(i).chars().count(), tag(i).chars().count())).collect();
    let Tags { wide, y, letter, banner } = tags(&a.spots, &chars, a.back.is_some(), banners.is_some());
    canvas(commands, 60, |p| {
        p.spawn((at(0.0, 0.0, CANVAS.x, 170.0), UiTransform::default(), Caption::Title)).with_children(|p| {
            let (small, big) = match &a.back {
                Some(s) => (s.line.clone(), s.headline.clone()),
                None => (cast::kind(run, n).to_string(), run.id.info().title.to_string()),
            };
            let (top, low) = if a.back.is_some() { (84.0, 10.0) } else { (12.0, 48.0) };
            p.spawn((centered(at(0.0, low, CANVAS.x, 84.0)), Spring::from(0.4))).with_children(|p| stroked(p, &big, Stroke::hero(fit(&big, 68.0, 1120.0), c)));
            if !small.is_empty() {
                p.spawn((centered(at(0.0, top, CANVAS.x, 42.0)), Spring::pop(0.08))).with_children(|p| chip(p, small, 26.0, darken(c, 0.25), Color::WHITE));
            }
        });
        for i in (0..n).filter(|i| a.spots[*i].named) {
            p.spawn((at(0.0, 0.0, 0.0, 0.0), UiTransform::default(), Caption::Name(i, y[i], wide[i]))).with_children(|p| {
                let (w, tag) = (300.0, tag(i));
                p.spawn((Node { flex_direction: FlexDirection::Column, justify_content: JustifyContent::Start, ..centered(at(-w / 2.0, 0.0, w, 60.0)) }, Spring::pop(0.2 + 0.02 * i as f32))).with_children(|p| {
                    p.spawn((
                        Node { padding: UiRect::axes(px(11.0), px(3.0)), border_radius: BorderRadius::all(px(13.0)), flex_direction: FlexDirection::Column, align_items: AlignItems::Center, flex_shrink: 0.0, ..default() },
                        BackgroundColor(darken(PLAYER_COLORS[i], 0.3)),
                    ))
                    .with_children(|p| {
                        label(p, name(i), letter, Color::WHITE);
                        if !tag.is_empty() {
                            label(p, tag, 20.0, hex(0xffe9a0));
                        }
                    });
                });
            });
        }
        if a.back.is_none() && let Side::Pair(_) = a.side {
            p.spawn((at(0.0, 0.0, 0.0, 0.0), UiTransform::default(), Caption::Versus(split(a)))).with_children(|p| {
                p.spawn((centered(at(-120.0, -70.0, 240.0, 140.0)), Spring::pop(0.2))).with_children(|p| stroked(p, "VS", Stroke::hero(100.0, hex(0xf0a000))));
            });
            if let Some(t) = &banners {
                let colors = if let Side::Pair(c) = a.side { c } else { [c; 2] };
                p.spawn((at(0.0, banner.0 - 28.0, CANVAS.x, 60.0), UiTransform::default(), Caption::Banner)).with_children(|p| {
                    let mid = if run.id.family() == Filter::OneVsAll { 500.0 } else { 640.0 };
                    for (k, (x, w)) in [(20.0, mid - 30.0), (mid + 10.0, 1250.0 - mid)].into_iter().enumerate() {
                        p.spawn((centered(at(x, 0.0, w, 56.0)), Spring::pop(0.24))).with_children(|p| chip(p, t[k].clone(), fit(&t[k], banner.1, w - 50.0), darken(colors[k], 0.2), Color::WHITE));
                    }
                });
            }
        }
    })
}

/// Los nombres van con su dueño; los rótulos, fuera por arriba y por abajo.
fn captions(mut commands: Commands, transit: Res<Transit>, people: Query<(&Part, &Transform)>, mut q: Query<(&Caption, &mut UiTransform)>, roots: Query<(Entity, &UiTargetCamera)>) {
    let Some(a) = &transit.act else {
        // El telón se ha ido, y con él sus rótulos.
        if !q.is_empty() {
            roots.iter().for_each(|(e, _)| commands.entity(e).despawn());
        }
        return;
    };
    let away = if a.beat == Beat::Open { (a.k() * 2.2).powi(2) * 260.0 } else { 0.0 };
    for (c, mut t) in &mut q {
        let to = match c {
            Caption::Title => Vec2::Y * -away,
            Caption::Banner => Vec2::Y * away,
            Caption::Versus(x) => Vec2::new(640.0 + (project(Vec3::X * *x).x - 640.0) * a.zoom(), 262.0 - 2.0 * away * f32::from(u8::from(a.beat == Beat::Open))),
            Caption::Name(i, y, wide) => {
                let Some((_, p)) = people.iter().find(|p| matches!(p.0, Part::Person(j) if j == i)) else { continue };
                // Debajo del suelo, para no tapar los pies; solo siguen al salto a lo ancho.
                let d = if a.beat == Beat::Open { a.theme.shift(p.translation.x, a.beat, a.k(), 16.0 / 9.0).y } else { 0.0 };
                let foot = project(Vec3::new(p.translation.x, 0.0, a.spots[*i].at.z));
                let x = 640.0 + (foot.x - 640.0) * a.zoom();
                let free = if a.beat == Beat::Open { (a.k() * 4.0).min(1.0) } else { 0.0 };
                Vec2::new(name_at(x, *wide).lerp(x, free), *y - d * 120.0)
            }
        };
        t.translation = Val2::px(to.x, to.y);
    }
}

// ---------------------------------------------------------------- Móviles

/// Mientras el telón tapa la tele, el móvil dice qué viene o qué te llevas, y el anfitrión puede
/// saltárselo.
pub fn phones(transit: Option<Res<Transit>>, run: Option<Res<Run>>, session: Res<Session>, seats: Res<Seats>, mut views: ResMut<PhoneViews>) {
    let (Some(transit), Some(run)) = (transit, run) else { return };
    let Some(a) = transit.act.as_ref().filter(|_| !transit.settled()) else { return };
    let info = run.id.info();
    let n = session.len();
    for i in 0..n {
        let buttons = if host(&seats) == Some(i) { vec![Button::new("skip", "Saltar", UiAction::Skip).style("grande")] } else { vec![] };
        views.0[i] = Some(match &a.back {
            Some(s) => {
                let place = run.outcomes.get(i).map_or(1, |o| o.place);
                PhoneView::Result { title: s.headline.clone(), place, text: if s.tags[i].0.is_empty() { s.line.clone() } else { s.tags[i].0.clone() }, buttons }
            }
            None => {
                let part = cast::part(&run, i, n);
                let how = if run.spectator(i) { "Anima a los duelistas con tus reacciones." } else { info.how };
                PhoneView::Instructions { title: info.title.into(), text: info.rules.into(), how: if part.is_empty() { how.into() } else { format!("{part}. {how}") }, wait: "¡Allá vamos!".into(), buttons }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Ni la ida ni la vuelta pasan de tres segundos.
    #[test]
    fn both_ways_are_short() {
        for show in [SHOW_OUT, SHOW_BACK] {
            assert!(CLOSE + show + OPEN + 0.1 <= 3.0);
        }
        const { assert!(FADE < CLOSE && AHEAD < OPEN) };
    }

    #[test]
    fn every_way_in_and_out_has_its_curtain() {
        use Screen::*;
        assert_eq!(theme(Board, Minigame, Some(Mode::Island), true), Some(Theme::Isle));
        assert_eq!(theme(Minigame, Party, Some(Mode::Bingo), false), Some(Theme::Bingo));
        assert_eq!(theme(Config, Minigame, None, true), Some(Theme::Menu));
        // Repetir no espera a nada, y a los menús se vuelve sin más.
        assert_eq!(theme(Minigame, Minigame, None, true), None);
        assert_eq!(theme(Minigame, MinigameSelect, None, true), None);
        assert_eq!(theme(Board, Ceremony, Some(Mode::Island), true), None);
        // Cada modo de fiesta lleva el suyo.
        let mut all: Vec<Theme> = Mode::all().map(Theme::of).filter(|t| *t != Theme::Menu).collect();
        all.dedup();
        assert_eq!(all.len(), Theme::ALL.len() - 1);
    }

    /// Los nombres más largos no se pisan ni con ocho, y los rótulos de bando quedan debajo, con aire.
    #[test]
    fn names_never_overlap() {
        use crate::minigames::MinigameId::{Barrels, BridgeTraps, GiantBowling, SyncRowing, WildWestDuel};
        let long = crate::avatar::spec::NAME_MAX;
        for n in 1..=8usize {
            let mut shows: Vec<(String, Vec<Spot>, bool, bool)> = vec![];
            for (id, roles) in [(Barrels, None), (BridgeTraps, Some((0, 0))), (GiantBowling, Some((n - 1, 0))), (SyncRowing, None), (WildWestDuel, Some((0, n - 1)))] {
                if n < 2 && id != Barrels {
                    continue;
                }
                let run = Run { id, roles, ..default() };
                let banners = cast::banners(&run, n, |_| "M".repeat(long)).is_some();
                assert_eq!(banners, matches!(id.family(), Filter::OneVsAll | Filter::Teams));
                shows.push((format!("{id:?} con {n}"), cast::lineup(&run, n), false, banners));
            }
            let outcomes: Vec<_> = (0..n).map(|i| crate::minigames::Outcome { place: i + 1, detail: String::new() }).collect();
            shows.push((format!("vuelta con {n}"), cast::homecoming(&outcomes, false, false), true, false));
            for (what, spots, back, banners) in shows {
                // La diagonal deja a quien va solo a un lado y a todos los demás al otro.
                if n > 1 && (what.starts_with("Bridge") || what.starts_with("Giant")) {
                    assert_eq!(spots.iter().filter(|s| s.at.x < border(&spots) - 0.5).count(), 1, "{what}");
                    assert_eq!(spots.iter().filter(|s| s.at.x > border(&spots) + 0.5).count(), n - 1, "{what}");
                }
                let t = tags(&spots, &vec![(long, 0); n], back, banners);
                let named: Vec<usize> = (0..n).filter(|i| spots[*i].named).collect();
                for zoom in [1.0, 1.045] {
                    let x = |i: usize| name_at(640.0 + (project(spots[i].at).x - 640.0) * zoom, t.wide[i]);
                    for i in &named {
                        assert!(x(*i) - t.wide[*i] / 2.0 > 0.0 && x(*i) + t.wide[*i] / 2.0 < CANVAS.x, "{what}: el nombre {i} se sale");
                        for j in named.iter().filter(|j| *j < i) {
                            let apart = (x(*i) - x(*j)).abs() > (t.wide[*i] + t.wide[*j]) / 2.0 || (t.y[*i] - t.y[*j]).abs() > NAME_TALL;
                            assert!(apart, "{what}: {i} pisa a {j}");
                        }
                        if banners {
                            let (mid, size) = t.banner;
                            assert!(t.y[*i] + NAME_TALL + 10.0 < mid - chip_tall(size) / 2.0, "{what}: el rótulo de bando tapa a {i}");
                            assert!(mid + chip_tall(size) / 2.0 < CANVAS.y - 8.0, "{what}: el rótulo de bando se sale");
                        }
                    }
                }
            }
        }
    }
}
