//! Sube la carpa: dos circos, dos carpas y un viento con muy mala idea.
//!
//! Las reglas están en `rules`, la tela que se despliega y ondea en `cloth` y el recinto en
//! `fair`. Aquí se monta todo: `play` lleva la partida y `dress` mueve lo que se ve, también
//! durante el vuelo de entrada.

use std::f32::consts::{PI, TAU};

use super::decor::*;
use super::shared::*;
use super::table::*;
use super::*;
use bevy::camera::visibility::NoFrustumCulling;
use crate::avatar::rig::ELBOW;
use crate::avatar::anim::AvatarParts;
use crate::avatar::{Anim, AvatarAnim};
use crate::booth::dressed;
use crate::network::{Pad, Rhythm};
use crate::textures::Tex;

mod cloth;
mod fair;
mod rules;

use cloth::{Cloth, Cord};
use rules::{Air, Brain, Event, PERIOD, Post, Show};

/// Última hora de la tarde: sol bajo y dorado, y el cielo ya entre rosa y añil.
pub const LOOK: Look = Look { sun: hex(0xffcf98), lux: 10_800.0, ambient: hex(0xffe0d6), brightness: 860.0, haze: hex(0xffc9a0), fog: (42.0, 170.0), reach: 60.0, ..Look::SUNSET };
/// El compás, para dibujar el mando antes de empezar.
pub const RHYTHM: Rhythm = Rhythm { beat: 0, bpm: (60.0 / PERIOD) as u16 };

/// Columnas de lona, filas hasta el alero y filas de faldón que cuelgan de él.
const COLS: usize = 48;
const EAVE: usize = 10;
const ROWS: usize = EAVE + 3;
const POLES: usize = 8;
/// Medidas con la carpa en pie: alto del aro, del alero, radio y alto del mástil.
const TOP: f32 = 4.7;
const EDGE: f32 = 1.95;
const WIDE: f32 = 2.5;
const MAST: f32 = 6.1;
/// Hasta aquí sube la lona; lo que queda de cuerda es la bandera.
const CANVAS: f32 = 0.8;
const FLAG: (f32, f32) = (1.35, 0.8);
const HOOP: f32 = 0.28;
/// Lo que baja un avatar para quedar sentado en el suelo.
const SEAT: f32 = 0.68;
/// Las dos estacas que aseguran la altura, a los lados y delante del mástil.
const PEG: (f32, f32) = (1.7, 2.65);

/// Algo que llega a su sitio con rebote.
#[derive(Clone, Copy, Default)]
struct Sprung {
    at: f32,
    v: f32,
}

impl Sprung {
    fn chase(&mut self, want: f32, stiff: f32, damp: f32, dt: f32) {
        // A pasos cortos: un tirón de la imagen no lo dispara.
        let n = (dt / 0.012).ceil().max(1.0);
        for _ in 0..n as usize {
            self.v += ((want - self.at) * stiff - self.v * damp) * dt / n;
            self.at += self.v * dt / n;
        }
    }
}

/// Una carpa en la escena.
struct Big {
    at: Vec3,
    mast: Entity,
    hoop: Entity,
    cloth: Cloth,
    skin: Handle<Mesh>,
    flag: Cloth,
    silk: Handle<Mesh>,
    flag_at: Entity,
    poles: [Entity; POLES],
    guys: Vec<(usize, Entity)>,
    cords: [Handle<Mesh>; 2],
    coils: [Entity; 2],
    /// Paredes que se desenrollan y bombillas que se encienden al acabar.
    walls: Entity,
    bulbs: Entity,
    glow: Entity,
    pegs: [Entity; 2],
    /// Subida de la lona, inclinación del mástil, izado de la bandera y remate.
    rise: Sprung,
    lean: Sprung,
    hoist: f32,
    finish: f32,
    /// Hace cuánto que tiraron de cada cuerda.
    twang: [f32; 2],
    combo: u32,
}

/// Dónde trabaja cada jugador y qué está haciendo.
struct Crew {
    spot: Vec3,
    /// Hacia dónde queda el mástil: −1 o 1, y 0 para quien va solo, de cara a la cámara.
    way: f32,
    yank: bool,
    oops: f32,
    lift: f32,
    /// Lo sentado que está en el suelo después de volar, de 0 a 1.
    sunk: f32,
    bracing: bool,
}

/// Aros que se cierran en el golpe, a los pies de cada cuadrilla.
struct Signal {
    team: usize,
    side: usize,
    hoop: Entity,
    base: Entity,
    size: f32,
    shown: u8,
}

#[derive(Resource)]
struct Circus {
    show: Show,
    brains: Vec<Brain>,
    big: [Big; 2],
    crew: Vec<Crew>,
    signals: Vec<Signal>,
    arms: [Entity; 2],
    drum: Entity,
    cloud: Entity,
    face: [Entity; 3],
    streaks: Vec<Entity>,
    /// Viento que se ve (con su signo), aire que hincha la lona y lo cerca que está el nubarrón.
    wind: f32,
    puff: f32,
    near: f32,
    from: f32,
    beat: i32,
    /// Golpes anunciados: el aro del móvil se cierra una vez por cada uno.
    calls: u32,
    /// El próximo golpe, el oso se lo calla.
    hush: bool,
    /// Quién va ganando a ojos de la tele, y desde cuándo ya no: cambia solo si dura.
    front: Option<usize>,
    doubt: f32,
    /// Estrellas, una por equipo: flota la de la carpa que va ganando.
    stars: [Entity; 2],
    star_at: Vec3,
    clock: f32,
    half: f32,
    home: Framing,
    cheered: bool,
}

pub fn plugin(app: &mut App) {
    install(app, MinigameId::RaiseTent, setup, (play, marker).chain());
    let on = |r: Res<Run>, c: Option<Res<Circus>>| r.id == MinigameId::RaiseTent && r.phase != Phase::Results && c.is_some();
    app.add_systems(Update, dress.after(MinigameSet::Play).run_if(in_state(Screen::Minigame)).run_if(on));
}

/// El marcador de arriba: una mitad por equipo y, debajo, el aviso del viento.
#[derive(Component)]
struct Marker;
#[derive(Component)]
struct Half(usize);
/// Lo que lleva subido cada equipo.
#[derive(Component)]
struct Climb(usize);
/// El «1.º» dorado de quien va ganando.
#[derive(Component)]
struct First(usize);
#[derive(Component)]
struct Notice;

#[allow(clippy::type_complexity)]
fn marker(
    mut commands: Commands,
    s: Res<Circus>,
    old: Query<Entity, With<Marker>>,
    mut halves: Query<(&Half, &mut BackgroundColor, &mut BorderColor), Without<Notice>>,
    mut climbs: Query<(&Climb, &mut Text)>,
    mut firsts: Query<(&First, &mut Visibility), Without<Notice>>,
    mut notice: Query<(&mut BackgroundColor, &mut Visibility, &Children), With<Notice>>,
    mut words: Query<&mut Text, Without<Climb>>,
) {
    if s.show.ended.is_some() {
        old.iter().for_each(|e| commands.entity(e).despawn());
        return;
    }
    if old.is_empty() {
        let e = canvas(&mut commands, 9, |p| {
            p.spawn(Node { column_gap: px(8.0), ..centered(at(0.0, 10.0, 1280.0, 60.0)) }).with_children(|p| {
                for team in 0..2 {
                    let row = if team == 0 { FlexDirection::Row } else { FlexDirection::RowReverse };
                    p.spawn((
                        Node { width: px(262.0), height: px(58.0), flex_direction: row, column_gap: px(12.0), border: UiRect::all(px(4.0)), border_radius: BorderRadius::all(px(18.0)), ..centered(Node::default()) },
                        BackgroundColor(TEAM[team]),
                        BorderColor::all(Color::WHITE),
                        soft_shadow(0.3),
                        Half(team),
                    ))
                    .with_children(|p| {
                        p.spawn((Text::new(""), bold(30.0), TextColor(Color::WHITE), TextLayout::new_with_no_wrap(), Climb(team)));
                        p.spawn((Node { width: px(46.0), height: px(34.0), border_radius: BorderRadius::all(px(12.0)), ..centered(Node::default()) }, BackgroundColor(GOLD), Visibility::Hidden, First(team)))
                            .with_children(|p| {
                                p.spawn((Text::new("1.º"), bold(24.0), TextColor(NIGHT), TextLayout::new_with_no_wrap()));
                            });
                    });
                }
            });
            p.spawn(centered(at(0.0, 76.0, 1280.0, 46.0))).with_children(|p| {
                p.spawn((Node { height: px(44.0), padding: UiRect::horizontal(px(20.0)), border_radius: BorderRadius::all(px(16.0)), ..centered(Node::default()) }, BackgroundColor(NIGHT), soft_shadow(0.3), Visibility::Hidden, Notice)).with_children(|p| {
                    p.spawn((Text::new(""), bold(26.0), TextColor(Color::WHITE), TextLayout::new_with_no_wrap()));
                });
            });
        });
        commands.entity(e).insert((Marker, SceneRoot, DespawnOnExit(Screen::Minigame)));
        return;
    }
    for (h, mut back, mut rim) in &mut halves {
        let first = s.front == Some(h.0);
        back.set_if_neq(BackgroundColor(if first { TEAM[h.0] } else { mix(TEAM[h.0], NIGHT, 0.42) }));
        rim.set_if_neq(BorderColor::all(if first { GOLD } else { alpha(Color::WHITE, 0.3) }));
    }
    for (f, mut v) in &mut firsts {
        v.set_if_neq(if s.front == Some(f.0) { Visibility::Inherited } else { Visibility::Hidden });
    }
    for (c, mut text) in &mut climbs {
        let now = format!("{} {} %", TEAM_NAME[c.0], percent(&s.show, c.0));
        if text.0 != now {
            text.0 = now;
        }
    }
    let left = rules::LIMIT - s.show.t;
    let now = match s.show.air() {
        Air::Blow(_) => Some(("¡Aguantad la cuerda!".to_string(), hex(0xd6283a))),
        Air::Warn(_) => Some(("¡Que viene el viento!".to_string(), hex(0xb86a00))),
        Air::Calm if left < 10.0 => Some((format!("¡Quedan {} s!", left.ceil() as u32), NIGHT)),
        Air::Calm => None,
    };
    for (mut back, mut v, kids) in &mut notice {
        v.set_if_neq(if now.is_some() { Visibility::Inherited } else { Visibility::Hidden });
        let Some((text, color)) = &now else { continue };
        back.set_if_neq(BackgroundColor(*color));
        if let Some(mut w) = kids.first().and_then(|e| words.get_mut(*e).ok()).filter(|w| w.0 != *text) {
            w.0.clone_from(text);
        }
    }
}

/// Lo que lleva subido un equipo, de 0 a 100.
fn percent(show: &Show, team: usize) -> u32 {
    (show.tents[team].height() * 100.0).round() as u32
}

/// El mando apagado de la cuenta atrás: quien va solo ya ve sus dos cuerdas.
pub fn resting(run: &Run, i: usize, n: usize) -> PhoneView {
    let teams = run.teams(n);
    let info = run.id.info();
    let both = teams.members(teams.side(i)).len() == 1;
    PhoneView::Pad { title: info.title.into(), text: info.how.into(), enabled: false, pad: Pad::Rope { both, rhythm: RHYTHM, wind: 0, high: [false; 2] } }
}

// ---------------------------------------------------------------- La carpa

/// Cuánto se ha desplegado la lona con la cuerda recogida `h`.
fn spread_of(h: f32) -> f32 {
    (h / CANVAS).clamp(0.0, 1.0)
}

/// Alto del aro del que cuelga la lona.
fn ring_at(k: f32) -> f32 {
    0.8 + (TOP - 0.8) * k
}

/// Alero: radio y alto de las puntas de los postes.
fn eave_at(k: f32) -> (f32, f32) {
    let q = (k * 1.25).clamp(0.0, 1.0);
    let q = q * q * (3.0 - 2.0 * q);
    (2.72 + (WIDE - 2.72) * q, 0.42 + (EDGE - 0.42) * q)
}

fn canvas_cloth() -> Cloth {
    Cloth::new(ROWS, COLS, true, |r, c| {
        let a = c as f32 / COLS as f32 * TAU;
        let out = Vec3::new(a.cos(), 0.0, a.sin());
        if r <= EAVE {
            let v = r as f32 / EAVE as f32;
            // Un pelín más de tela de la justa, para que haga vientre entre los postes.
            out * (HOOP + (WIDE - HOOP) * v) * 1.015 + Vec3::Y * (TOP + (EDGE - TOP) * v)
        } else {
            // Faldón de ondas: una por franja.
            let wave = 0.5 + 0.5 * ((c % 4) as f32 / 4.0 * PI).sin();
            let k = (r - EAVE) as f32 / (ROWS - 1 - EAVE) as f32;
            out * (WIDE * 1.015 + 0.03 * k) + Vec3::Y * (EDGE - 0.46 * k * if r + 1 == ROWS { 0.45 + 0.55 * wave } else { 0.8 })
        }
    })
}

/// Franjas de la lona: doce, del color del equipo y crema, con el faldón al revés.
fn stripes(c: Color) -> Vec<([usize; 2], [usize; 2], Color)> {
    (0..12)
        .flat_map(|s| {
            let (a, b) = if s % 2 == 0 { (c, CREAM) } else { (CREAM, c) };
            [([0, EAVE], [s * 4, s * 4 + 4], a), ([EAVE, ROWS - 1], [s * 4, s * 4 + 4], darken(b, 0.04))]
        })
        .collect()
}

/// En qué columna de la lona se clava cada poste.
fn pole_col(k: usize) -> usize {
    k * COLS / POLES + COLS / POLES / 2
}

/// Fija la lona al aro y a los postes.
fn rig_canvas(cloth: &mut Cloth, hoop: Transform, k: f32, slack: f32) {
    for c in 0..COLS {
        let a = c as f32 / COLS as f32 * TAU;
        cloth.hold(c, hoop.transform_point(Vec3::new(a.cos(), 0.0, a.sin()) * HOOP));
    }
    for p in 0..POLES {
        let top = pole_top(p, k, slack);
        let i = cloth.at(EAVE, pole_col(p));
        cloth.hold(i, top);
    }
}

/// Punta de un poste. Con `slack`, la carpa se desinfla y los postes caen hacia dentro.
fn pole_top(p: usize, k: f32, slack: f32) -> Vec3 {
    let a = pole_col(p) as f32 / COLS as f32 * TAU;
    let (r, y) = eave_at(k);
    Vec3::new(a.cos() * (r - 0.3 * slack), y * (1.0 - 0.75 * slack), a.sin() * (r - 0.3 * slack))
}

/// Dónde está el aro, contando desde el pie del mástil: se ladea con él, y un poco más.
fn hoop_at(b: &Big, k: f32) -> Transform {
    Transform::from_translation(Quat::from_rotation_z(-b.lean.at) * Vec3::Y * ring_at(k)).with_rotation(Quat::from_rotation_z(-b.lean.at * 1.8))
}

/// Mástil, aro, postes y vientos con la lona subida `k`.
fn stance(b: &Big, k: f32, slack: f32) -> Vec<(Entity, Transform)> {
    let hoop = hoop_at(b, k);
    let mut all = vec![(b.mast, Transform::from_translation(b.at).with_rotation(Quat::from_rotation_z(-b.lean.at))), (b.hoop, hoop.with_translation(b.at + hoop.translation))];
    for p in 0..POLES {
        let top = pole_top(p, k.clamp(0.0, 1.0), slack);
        let out = Vec3::new(top.x, 0.0, top.z).normalize_or(Vec3::X);
        // Mientras sube, el pie del poste va por delante; arriba, queda debajo.
        let foot = out * (WIDE + 0.55 * (1.0 - (top.y / EDGE)).max(0.0));
        all.push((b.poles[p], stretch(b.at + foot, b.at + top + Vec3::Y * 0.05)));
        if let Some((_, e)) = b.guys.iter().find(|g| g.0 == p) {
            all.push((*e, stretch(b.at + stake(p) + Vec3::Y * 0.18, b.at + top)));
        }
    }
    all
}

/// Lleva un palo de largo 1 de `a` a `b`.
fn stretch(a: Vec3, b: Vec3) -> Transform {
    let d = b - a;
    Transform::from_translation(a).with_rotation(Quat::from_rotation_arc(Vec3::Y, d.normalize_or(Vec3::Y))).with_scale(Vec3::new(1.0, d.length().max(1e-3), 1.0))
}

/// Mástil con su polea de dos brazos y la bola de oro.
fn mast(c: Color) -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Wood).capsule(Vec3::Y * 0.05, Vec3::Y * MAST, 0.11, 0.075, CREAM);
    for k in 0..11 {
        let y = 0.35 + k as f32 * 0.5;
        g.torus(Vec3::Y * y, 0.108 - 0.003 * k as f32, 0.03, c);
    }
    g.tex(Tex::Metal).cylinder(Vec3::ZERO, 0.3, 0.16, 0.05, hex(0x6a7088));
    g.tex(Tex::Wood).capsule(Vec3::new(-0.34, MAST - 0.32, 0.12), Vec3::new(0.34, MAST - 0.32, 0.12), 0.055, 0.055, WALNUT);
    for s in [-1.0f32, 1.0] {
        g.tex(Tex::Metal).torus_oriented(Vec3::new(s * 0.34, MAST - 0.42, 0.12), Quat::from_rotation_x(PI / 2.0), 0.1, 0.045, hex(0xe0b04a));
    }
    g.tex(Tex::Plain).ball(Vec3::Y * (MAST + 0.08), 0.15, GOLD);
    g
}

/// Polea del lado `s`, en el mástil.
fn pulley(s: usize) -> Vec3 {
    Vec3::new((s as f32 * 2.0 - 1.0) * 0.34, MAST - 0.38, 0.14)
}

/// Pared de fondo, colgada del alero y abierta por delante.
fn walls(c: Color) -> Geo {
    let mut g = Geo::new();
    let n = 9;
    for k in 0..n {
        // Desde un lado hasta el otro, pasando por detrás.
        let from = -0.30 - k as f32 / n as f32 * (PI - 0.60);
        let to = -0.30 - (k + 1) as f32 / n as f32 * (PI - 0.60);
        for inner in [false, true] {
            g.tex(Tex::Cloth).surface(6, 4, false, |u, v| {
                let u = if inner { 1.0 - u } else { u };
                let a = to + (from - to) * u;
                let r = WIDE * 0.985 + 0.05 * (u * TAU * 1.0).sin() - if inner { 0.02 } else { 0.0 };
                Vec3::new(a.cos() * r, -(1.0 - v), a.sin() * r)
            }, |_, _| if k % 2 == 0 { darken(c, 0.12) } else { darken(CREAM, 0.06) });
        }
    }
    g
}

/// Guirnaldas de bombillas por las costuras de la carpa ya en pie.
fn bulbs() -> Geo {
    let mut g = Geo::new();
    for p in 0..POLES {
        let end = pole_top(p, 1.0, 0.0);
        let start = Vec3::new(end.x / WIDE * HOOP, TOP + 0.06, end.z / WIDE * HOOP);
        for k in 0..9 {
            let v = (k as f32 + 0.6) / 9.0;
            let at = start.lerp(end, v) + Vec3::Y * (0.09 - 0.7 * v * (1.0 - v));
            g.tex(Tex::Lamp).ellipsoid_res(at, Vec3::splat(0.065), [hex(0xffe9a8), hex(0xffc0d8), hex(0xb8f0ff)][k % 3], 8, 6);
        }
    }
    for c in 0..36 {
        let a = c as f32 / 36.0 * TAU;
        g.tex(Tex::Lamp).ellipsoid_res(Vec3::new(a.cos() * (WIDE + 0.05), EDGE + 0.02, a.sin() * (WIDE + 0.05)), Vec3::splat(0.055), if c % 2 == 0 { hex(0xffe9a8) } else { hex(0xffd070) }, 8, 6);
    }
    g
}

fn coil() -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Cloth);
    for k in 0..3 {
        g.torus(Vec3::Y * (0.05 + 0.08 * k as f32), 0.3 - 0.03 * k as f32, 0.05, if k % 2 == 0 { ROPE } else { darken(ROPE, 0.14) });
    }
    g
}

const ROPE: Color = hex(0xe9c78a);

fn big(kit: &mut Kit, root: Entity, team: usize, x: f32) -> Big {
    let c = TEAM[team];
    let at = Vec3::X * x;
    let mast_e = kit.toy(mast(c), Transform::from_translation(at));
    let mut h = Geo::new();
    h.tex(Tex::Metal).torus(Vec3::ZERO, HOOP, 0.06, hex(0xe0b04a)).torus(Vec3::Y * 0.12, 0.17, 0.05, hex(0xe0b04a));
    let hoop = kit.toy(h, Transform::from_xyz(x, ring_at(0.0), 0.0));
    let mut cloth = canvas_cloth();
    // La lona empieza tirada por el suelo: se deja caer y ya está.
    let start = Transform::from_xyz(0.0, ring_at(0.0), 0.0);
    for k in 0..46 {
        let q = 1.0 - k as f32 / 30.0;
        rig_canvas(&mut cloth, start.with_translation(Vec3::Y * ring_at(q.max(0.0))), q.max(0.0), 0.0);
        cloth.step(0.05, |_, _, _| Vec3::ZERO, rough_floor);
    }
    let skin = cloth.mesh(&stripes(c));
    let skin = kit.meshes.add(skin);
    let toy = kit.mats.toy.clone();
    let sheet = kit.commands.spawn((Mesh3d(skin.clone()), MeshMaterial3d(toy.clone()), Transform::from_translation(at), NoFrustumCulling)).id();
    let mut flag = Cloth::new(7, 11, false, |r, c| Vec3::new(c as f32 / 10.0 * FLAG.0, -(r as f32) / 6.0 * FLAG.1, 0.0));
    let silk = flag.mesh(&[([0, 2], [0, 10], c), ([2, 4], [0, 10], CREAM), ([4, 6], [0, 10], c)]);
    let silk = kit.meshes.add(silk);
    let flag_at = kit.commands.spawn((Mesh3d(silk.clone()), MeshMaterial3d(toy.clone()), Transform::from_translation(at).with_scale(HIDDEN), NoFrustumCulling)).id();
    let stick = kit.cached("poste de carpa", || {
        let mut g = Geo::new();
        g.tex(Tex::Wood).lathe(Vec3::ZERO, &[(0.0, 0.0), (0.055, 0.0), (0.045, 1.0), (0.0, 1.0)], 10, OAK);
        g
    });
    let string = kit.cached("viento de carpa", || {
        let mut g = Geo::new();
        g.tex(Tex::Cloth).lathe(Vec3::ZERO, &[(0.018, 0.0), (0.018, 1.0)], 7, ROPE);
        g
    });
    let poles = [0; POLES].map(|_| kit.commands.spawn((Mesh3d(stick.clone()), MeshMaterial3d(toy.clone()), Transform::IDENTITY)).id());
    // Los vientos de los lados estorbarían a la cuadrilla.
    let guys: Vec<(usize, Entity)> = (0..POLES).filter(|p| ![0, 3].contains(p)).map(|p| (p, kit.commands.spawn((Mesh3d(string.clone()), MeshMaterial3d(toy.clone()), Transform::IDENTITY)).id())).collect();
    let mut stakes = Geo::new();
    for (p, _) in &guys {
        let s = stake(*p);
        stakes.tex(Tex::Wood).capsule(s - Vec3::Y * 0.1, s + Vec3::new(s.x * 0.03, 0.22, s.z * 0.03), 0.05, 0.06, WALNUT);
    }
    let stakes = kit.toy(stakes, Transform::from_translation(at));
    let cord = Cord::new(0.042);
    let line = [Vec3::Y, Vec3::X];
    let cords = [0, 1].map(|_| {
        let m = cord.mesh(&line, ROPE);
        kit.meshes.add(m)
    });
    let ropes = [0, 1].map(|s: usize| kit.commands.spawn((Mesh3d(cords[s].clone()), MeshMaterial3d(toy.clone()), Transform::IDENTITY, NoFrustumCulling)).id());
    let mesh = kit.cached("rollo de cuerda", coil);
    let coils = [0, 1].map(|_| kit.commands.spawn((Mesh3d(mesh.clone()), MeshMaterial3d(toy.clone()), Transform::from_scale(HIDDEN))).id());
    let walls = kit.toy(walls(c), Transform::from_xyz(x, EDGE - 0.02, 0.0).with_scale(HIDDEN));
    let lights = kit.toy(bulbs(), Transform::from_translation(at).with_scale(HIDDEN));
    kit.commands.entity(lights).insert(NotShadowCaster);
    let glow = lamp(kit, at + Vec3::new(0.0, 2.5, 0.4), hex(0xffc878), 0.0, 9.0);
    // Dos estacones que se clavan al ir asegurando la altura.
    let pegs = [-1.0f32, 1.0].map(|s| {
        let mut g = Geo::new();
        g.tex(Tex::Wood).lathe(Vec3::ZERO, &[(0.0, -0.3), (0.1, 0.0), (0.13, 0.55), (0.0, 0.6)], 14, c).torus(Vec3::Y * 0.48, 0.125, 0.035, GOLD);
        kit.toy(g, Transform::from_xyz(x + s * PEG.0, 0.05, PEG.1).with_scale(HIDDEN))
    });
    let mut kids = vec![mast_e, hoop, sheet, flag_at, stakes, walls, lights, glow];
    kids.extend(poles);
    kids.extend(guys.iter().map(|g| g.1));
    kids.extend(ropes);
    kids.extend(coils);
    kids.extend(pegs);
    kit.adopt(root, &kids);
    Big { at, mast: mast_e, hoop, cloth, skin, flag, silk, flag_at, poles, guys, cords, coils, walls, bulbs: lights, glow, pegs, rise: default(), lean: default(), hoist: 0.0, finish: 0.0, twang: [9.0; 2], combo: 0 }
}

/// Dónde se clava el viento de un poste.
fn stake(p: usize) -> Vec3 {
    let a = pole_col(p) as f32 / COLS as f32 * TAU;
    Vec3::new(a.cos() * 3.7, 0.0, a.sin() * 3.5)
}

/// El suelo, con bultitos: la lona caída hace montones, no una torta.
fn rough_floor(p: Vec3, k: usize) -> f32 {
    let r = Vec2::new(p.x, p.z).length();
    0.05 + 0.05 * dice(k) + if (1.5..2.0).contains(&r) { 0.24 } else { 0.0 }
}

// ---------------------------------------------------------------- Escena

/// Sitio de cada uno: `k` es su puesto en la cuerda, contando desde el mástil.
fn spot(post: &Post, k: usize, x: f32) -> (Vec3, f32) {
    match post.side {
        None => (Vec3::new(x, 0.0, 2.95), 0.0),
        Some(s) => {
            let out = s as f32 * 2.0 - 1.0;
            (Vec3::new(x + out * (2.6 + 0.98 * k as f32), 0.0, 2.15 + 0.42 * k as f32), -out)
        }
    }
}

/// Encuadre del juego: con más gente, las carpas se separan y la cámara se aleja.
fn frame(n: usize) -> (f32, Framing) {
    let (gap, far) = if n <= 2 { (3.5, 14.2) } else if n <= 4 { (4.2, 15.0) } else { (4.95, 19.2) };
    (gap, (Vec3::new(0.0, 4.5, far), Vec3::new(0.0, 2.75, 0.0), 0.62))
}

fn setup(mut kit: Kit, session: Res<Session>, run: Res<Run>, mut rig: ResMut<CameraRig>) {
    let root = scene_root(&mut kit);
    let n = session.len();
    let teams = run.teams(n);
    let (gap, home) = frame(n);
    let mut kids = fair::scenery(&mut kit, gap, 15.0);
    let posts = rules::posts(&(0..n).map(|i| teams.side(i)).collect::<Vec<_>>());
    let xs = [-gap, gap];
    let big = [0, 1].map(|t: usize| big(&mut kit, root, t, xs[t]));
    let mut crew = vec![];
    // Con la cámara más lejos, gente un poco más grande.
    let big_folk = if n > 4 { 1.2 } else { 1.0 };
    for (i, post) in posts.iter().enumerate() {
        let k = posts[..i].iter().filter(|p| p.team == post.team && p.side == post.side).count();
        let (at, way) = spot(post, k, xs[post.team]);
        let e = player(&mut kit, &session, i, Transform::from_translation(at).with_scale(Vec3::splat(big_folk)), Anim::Heave);
        team_mark(&mut kit, e, i, post.team, &session, 2.15 * big_folk + 0.3 * k as f32);
        kids.push(e);
        crew.push(Crew { spot: at, way, yank: false, oops: 9.0, lift: 0.0, sunk: 0.0, bracing: false });
    }
    // Un aro por cuerda; quien va solo tiene los dos juntos.
    let band = kit.cached("aro del compás", || {
        let mut g = Geo::new();
        g.lathe(Vec3::ZERO, &[(1.0, 0.0), (0.84, 0.0)], 44, Color::WHITE);
        g
    });
    let mut signals = vec![];
    for team in 0..2 {
        for side in 0..2 {
            let mine: Vec<Vec3> = (0..n).filter(|i| posts[*i].team == team && posts[*i].side == Some(side)).map(|i| crew[i].spot).collect();
            let out = side as f32 * 2.0 - 1.0;
            let (at, size) = if mine.is_empty() { (Vec3::new(xs[team] + out * 0.95, 0.0, 3.1), 0.42) } else { (mine.iter().sum::<Vec3>() / mine.len() as f32, 0.72 + 0.42 * (mine.len() - 1) as f32) };
            let paint = kit.paint(CUE[0], true);
            let [base, hoop] = [0.055f32, 0.07].map(|y| kit.commands.spawn((Mesh3d(band.clone()), MeshMaterial3d(paint.clone()), Transform::from_translation(at + Vec3::Y * y).with_scale(Vec3::splat(size)), NotShadowCaster)).id());
            kids.extend([base, hoop]);
            signals.push(Signal { team, side, hoop, base, size, shown: 0 });
        }
    }
    let (bear, arms) = fair::drummer(&mut kit, Vec3::new(0.0, 0.0, -2.6));
    // El mismo aro, en el parche del bombo.
    let paint = kit.paint(CUE[0], true);
    let drum = kit.commands.spawn((Mesh3d(band), MeshMaterial3d(paint), Transform::from_xyz(0.0, fair::DRUM.0, -1.55).with_rotation(Quat::from_rotation_x(PI / 2.0)), NotShadowCaster)).id();
    let (cloud, face) = fair::cloud(&mut kit);
    let stars = TEAM.map(|c| {
        // Del color del equipo con un borde blanco bien gordo: no se confunde con nada de la feria.
        let mut g = Geo::new();
        g.tex(Tex::Lamp).prism(&star_outline(5, 0.54, 0.27), 0.1, Transform::IDENTITY, Color::WHITE).prism(&star_outline(5, 0.4, 0.19), 0.2, Transform::IDENTITY, c);
        let e = kit.toy(g, Transform::from_scale(HIDDEN));
        kit.commands.entity(e).insert(NotShadowCaster);
        e
    });
    kids.extend([bear, drum, cloud, stars[0], stars[1]]);
    let streaks = streaks(&mut kit);
    kids.extend(&streaks);
    kit.adopt(root, &kids);
    rig.cut_to(home.0, home.1, home.2);
    // De la lona tirada y las manos en la cuerda, a ras de suelo, hasta ver los dos circos.
    opening(&mut kit, &rig, vec![
        (Vec3::new(-gap - 1.2, 1.0, 6.6), Vec3::new(-gap + 0.3, 1.0, 0.4), 0.6),
        (Vec3::new(-0.6, 1.9, 5.4), Vec3::new(0.0, 2.3, -2.4), 0.66),
        (Vec3::new(gap * 0.8, 3.4, 9.6), Vec3::new(gap * 0.35, 2.4, 0.0), 0.64),
    ], 0.012);
    let show = Show::new(posts, rules::forecast(rand::random::<f32>)).with_rests(rules::rests(rand::random::<f32>));
    let half = home.0.z * (home.2 / 2.0f32).tan() * 16.0 / 9.0;
    kit.commands.insert_resource(Circus {
        show, brains: vec![Brain::default(); n], big, crew, signals, arms, drum, cloud, face, streaks,
        wind: 0.0, puff: 0.0, near: 0.0, from: 1.0, beat: -1, calls: 0, hush: false, front: None, doubt: 0.0, stars, star_at: Vec3::Y * (MAST + 2.0), clock: 0.0, half, home, cheered: false,
    });
}

/// Tira, espera, prepárate y aguanta.
const CUE: [Color; 4] = [hex(0x3ee07a), hex(0xaab2cc), hex(0xffb020), hex(0xff3b46)];

/// Rachas blancas y hojas que cruzan el recinto cuando sopla.
fn streaks(kit: &mut Kit) -> Vec<Entity> {
    let mesh = kit.cached("racha", || {
        let mut g = Geo::new();
        g.ellipsoid_res(Vec3::ZERO, Vec3::new(1.2, 0.028, 0.028), Color::WHITE, 10, 6);
        g
    });
    let air = kit.material("racha", Color::WHITE, |c| StandardMaterial { base_color: c.with_alpha(0.5), unlit: true, alpha_mode: AlphaMode::Blend, ..default() });
    let toy = kit.mats.toy.clone();
    (0..44usize)
        .map(|k| {
            let e = if k % 2 == 0 {
                kit.commands.spawn((Mesh3d(mesh.clone()), MeshMaterial3d(air.clone()), Transform::from_scale(HIDDEN))).id()
            } else {
                let c = [hex(0xe8a03c), hex(0x9ac24a), hex(0xd8603c), CREAM][k / 2 % 4];
                let leaf = kit.cached_kind("hoja al viento", k / 2 % 4, || {
                    let mut g = Geo::new();
                    g.tex(Tex::Leaf).ellipsoid_res(Vec3::ZERO, Vec3::new(0.15, 0.018, 0.085), c, 10, 6);
                    g
                });
                kit.commands.spawn((Mesh3d(leaf), MeshMaterial3d(toy.clone()), Transform::from_scale(HIDDEN))).id()
            };
            kit.commands.entity(e).insert(NotShadowCaster);
            e
        })
        .collect()
}

// ---------------------------------------------------------------- Partida

fn play(mut kit: Kit, mut table: Table, mut s: ResMut<Circus>) {
    let s = &mut *s;
    let (n, dt, level) = (table.n(), table.dt(), table.level());
    for i in 0..n {
        s.show.hands[i].aid = if table.bot(i) { 0.0 } else { by_level(level, rules::AID) };
    }
    let mut events = vec![];
    let mut tugs: Vec<(usize, usize)> = vec![];
    for i in table.pressed() {
        tugs.extend(s.show.ropes(i).into_iter().map(|k| (i, k)));
    }
    for (i, k) in table.picked() {
        if s.show.posts[i].side.is_none() && k < 2 {
            tugs.push((i, k as usize));
        }
    }
    let mut holding: Vec<bool> = (0..n).map(|i| table.holding(i)).collect();
    for i in (0..n).filter(|i| table.bot(*i)) {
        let (go, hold) = s.brains[i].think(&s.show, i, level, &mut rand::random::<f32>);
        tugs.extend(go.into_iter().map(|k| (i, k)));
        holding[i] = hold;
    }
    for (i, side) in tugs {
        events.extend(s.show.tug(i, side));
    }
    events.extend(s.show.step(dt, &holding));
    let (beat, _) = rules::beat_at(s.show.t);
    if s.show.t >= beat as f32 * PERIOD && beat != s.beat && s.show.ended.is_none() {
        s.beat = beat;
        if s.show.hush(beat) {
            sfx(&mut kit.commands, Sfx::Puff);
        } else {
            sfx(&mut kit.commands, Sfx::Drum);
        }
        s.hush = s.show.hush(beat + 1);
        s.calls += !s.hush as u32;
        if s.hush && !matches!(s.show.air(), Air::Blow(_)) {
            // Es lo que más duele: grande, y con el borde oscuro para que se lea sobre el cielo.
            let e = crate::ui::world::tag(&mut kit.commands, crate::ui::world::WorldLabel::point(Vec3::new(0.0, 5.0, -2.0)), "¡Chsss!", 54.0, Color::WHITE, hex(0x6a1b9a));
            kit.commands.entity(e).insert((Ttl(0.75), SceneRoot, DespawnOnExit(Screen::Minigame)));
        }
    }
    for e in events {
        tell(&mut kit, &table, s, e);
    }
    let live = s.show.ended.is_none();
    let air = s.show.air();
    for i in 0..n {
        s.crew[i].bracing = live && s.show.braced(i);
    }

    let h = [0, 1].map(|k| percent(&s.show, k));
    let ahead = s.show.tents[1].height() - s.show.tents[0].height();
    let front = (ahead.abs() >= 0.012).then_some((ahead > 0.0) as usize);
    s.doubt = if front == s.front { 0.0 } else { s.doubt + dt };
    if s.doubt > 0.4 {
        (s.front, s.doubt) = (front, 0.0);
    }
    // Durante la partida, el marcador es el de `marker`.
    table.clock(match (s.show.ended, s.show.winner()) {
        (Some(_), Some(w)) => format!("¡Gana el equipo {}!", TEAM_NAME[w].to_lowercase()),
        (Some(_), None) => "¡Empate!".into(),
        _ => String::new(),
    });
    let rhythm = Rhythm { beat: s.calls, bpm: RHYTHM.bpm };
    let wind = match air {
        Air::Calm => 0,
        Air::Warn(_) => 1,
        Air::Blow(_) => 2,
    };
    for i in 0..n {
        let post = s.show.posts[i];
        table.score(i, format!("{} %", h[post.team]));
        // Con el tambor callado no se tira de ninguna.
        let quiet = s.hush && wind != 2;
        let high = match post.side {
            _ if quiet => [true; 2],
            None => [s.show.must_wait(i, 0), s.show.must_wait(i, 1)],
            Some(k) => [s.show.must_wait(i, k); 2],
        };
        let hint = match wind {
            2 => "¡Mantén el dedo puesto!",
            _ if s.show.fallen(i) => "¡Arriba! Ya casi estás de pie",
            _ if quiet => "¡Silencio! Este golpe, no",
            1 => "Un tirón más, ¡y agárrate!",
            _ if post.side.is_some() && high[0] => "Tu lado va alto: espera",
            _ if high[0] => "El lado izquierdo va alto",
            _ if high[1] => "El lado derecho va alto",
            _ if post.side.is_none() => "Las dos cuerdas, a cada golpe",
            _ => "Tira a cada golpe de tambor",
        };
        table.pad(i, hint, live, Pad::Rope { both: post.side.is_none(), rhythm, wind, high });
    }

    let Some(end) = s.show.ended else { return };
    // Primero, la carpa entera con su bandera; después, la fiesta de su gente.
    let w = s.show.winner();
    let since = s.show.t - end;
    if let Some(w) = w {
        let at = s.big[w].at;
        table.rig.speed = 1.7;
        let side = -at.x.signum();
        if since < 1.9 {
            table.rig.aim(at + Vec3::new(side * 2.4, 2.9, 16.0), at + Vec3::Y * 2.75, 0.6);
        } else {
            table.rig.aim(at + Vec3::new(side * 1.2, 2.5, 15.4), at + Vec3::Y * 2.9, 0.6);
        }
        if since > 0.75 && !s.cheered {
            s.cheered = true;
            hooray(&mut kit, at + Vec3::new(0.0, MAST, 0.5));
            for k in [-1.0f32, 1.0] {
                burst(&mut kit, at + Vec3::new(k * 2.6, 0.4, 1.4), GOLD, 14, 0.12, 4.0);
            }
        }
    }
    if w.is_none() {
        table.rig.aim(s.home.0, s.home.1, s.home.2);
    }
    if since > 4.2 {
        for i in 0..n {
            if let Some(d) = s.show.tents[s.show.posts[i].team].done {
                table.record(i, d);
            }
        }
        let detail = [0, 1].map(|k: usize| s.show.tents[k].done.map_or(format!("Al {} %", h[k]), |d| format!("{} s", decimal(d, 1))));
        let teams = table.run.teams(n);
        table.run.finish(teams.outcomes(w, detail));
    }
}

/// Cuenta en la escena lo que acaba de pasar.
fn tell(kit: &mut Kit, table: &Table, s: &mut Circus, e: Event) {
    let human = |i: usize| !table.bot(i);
    match e {
        Event::Tug { who, side, crisp } => {
            let team = s.show.posts[who].team;
            s.crew[who].yank = true;
            s.big[team].twang[side] = 0.0;
            let at = s.crew[who].spot;
            burst(kit, at + Vec3::Y * 0.08, hex(0xe8cfa0), if crisp { 5 } else { 2 }, 0.09, 1.3);
            if human(who) {
                sfx(&mut kit.commands, if crisp { Sfx::Whoosh } else { Sfx::Puff });
            }
        }
        Event::Skew { who, side } => {
            s.crew[who].yank = true;
            let team = s.show.posts[who].team;
            s.big[team].twang[side] = 0.0;
            if human(who) {
                pop_text(kit, s.crew[who].spot + Vec3::Y * 2.7, "¡Va alto, espera!", 24.0, hex(0x5a6484), 0.8);
                sfx(&mut kit.commands, Sfx::Puff);
            }
        }
        Event::Fooled { who } => {
            s.crew[who].oops = 0.0;
            s.big[s.show.posts[who].team].combo = 0;
            if human(who) {
                pop_text(kit, s.crew[who].spot + Vec3::Y * 2.7, "¡El oso callaba!", 24.0, CUE[3], 0.8);
                sfx(&mut kit.commands, Sfx::Bonk);
                jolt(kit, who);
            }
        }
        Event::Miss { who } => {
            s.crew[who].oops = 0.0;
            s.big[s.show.posts[who].team].combo = 0;
            if human(who) {
                pop_text(kit, s.crew[who].spot + Vec3::Y * 2.7, "¡A destiempo!", 24.0, CUE[3], 0.7);
                sfx(&mut kit.commands, Sfx::Bonk);
            }
        }
        Event::Together { team } => {
            let b = &mut s.big[team];
            b.combo += 1;
            let at = b.at + Vec3::Y * (ring_at(b.rise.at) + 0.2);
            burst(kit, at, GOLD, 7, 0.09, 2.2);
            if b.combo.is_multiple_of(4) && b.rise.at < 0.85 {
                pop_text(kit, at + Vec3::new(0.0, 0.4, 0.6), &format!("¡A una! x{}", b.combo), 30.0, TEAM[team], 1.0);
            }
        }
        Event::Stake { team, k } => {
            let at = s.big[team].at + Vec3::new([-PEG.0, PEG.0][k - 1], 0.3, PEG.1);
            burst(kit, at, hex(0xd8b070), 12, 0.12, 2.6);
            pop_text(kit, s.big[team].at + Vec3::new(0.0, 1.5, 2.7), "¡Estaca clavada!", 26.0, TEAM[team], 1.3);
            sfx(&mut kit.commands, Sfx::Chop);
            for i in 0..s.crew.len() {
                if s.show.posts[i].team == team {
                    kit.commands.write_message(Buzz(i, Haptic::Good));
                }
            }
        }
        Event::Slide { team } => {
            s.big[team].combo = 0;
            pop_text(kit, s.big[team].at + Vec3::new(0.0, 3.6, 1.6), "¡La lona resbala!", 30.0, CUE[3], 1.1);
            sfx(&mut kit.commands, Sfx::Skid);
        }
        Event::Warn => {
            sfx(&mut kit.commands, Sfx::Wind);
        }
        Event::Blow => {
            sfx(&mut kit.commands, Sfx::Wind);
            sfx(&mut kit.commands, Sfx::Whoosh);
        }
        Event::Calm => sfx(&mut kit.commands, Sfx::Puff),
        Event::Kite { who } => {
            s.big[s.show.posts[who].team].combo = 0;
            jolt(kit, who);
            if human(who) {
                pop_text(kit, s.crew[who].spot + Vec3::Y * 2.9, "¡Agárrate!", 30.0, CUE[3], 1.0);
                sfx(&mut kit.commands, Sfx::Bad);
            }
        }
        Event::Up { team } => {
            sfx(&mut kit.commands, Sfx::Fanfare);
            for i in 0..s.crew.len() {
                if s.show.posts[i].team == team {
                    kit.commands.write_message(Buzz(i, Haptic::Good));
                }
            }
        }
    }
}

// ---------------------------------------------------------------- Lo que se mueve

/// Dónde tiene las manos un avatar, primero la que queda más cerca de `from`.
fn palms(parts: &AvatarParts, globals: &Query<&GlobalTransform>, from: Vec3) -> Option<[Vec3; 2]> {
    let at = |i: usize| globals.get(parts.joints[ELBOW + i]).ok().map(|t| t.transform_point(Vec3::NEG_Y * 0.24));
    let mut two = [at(0)?, at(1)?];
    if two[1].distance_squared(from) < two[0].distance_squared(from) {
        two.swap(0, 1);
    }
    Some(two)
}

#[allow(clippy::too_many_arguments)]
fn dress(
    mut kit: Kit,
    time: Res<Time>,
    run: Res<Run>,
    mut s: ResMut<Circus>,
    mut actors: Query<(&Actor, &mut Transform, &mut AvatarAnim, &AvatarParts)>,
    mut tf: Query<&mut Transform, (Without<Actor>, Without<AvatarAnim>)>,
    globals: Query<&GlobalTransform>,
    mut lights: Query<&mut PointLight>,
) {
    let s = &mut *s;
    let dt = time.delta_secs().min(0.1);
    s.clock += dt;
    let (now, live) = (s.clock, run.phase == Phase::Play);
    let t = if live { s.show.t } else { 0.0 };
    let ended = s.show.ended;
    let winner = ended.and(s.show.winner());
    let ease = |k: f32| 1.0 - (-k * dt).exp();
    let mut set = |e: Entity, to: Transform| {
        if let Ok(mut x) = tf.get_mut(e) {
            *x = to;
        }
    };

    // ---- El viento
    let air = if ended.is_some() { Air::Calm } else { s.show.air() };
    if let Some(g) = s.show.gust().filter(|_| air != Air::Calm) {
        s.from = g.from;
    }
    let (wind, puff, near) = match air {
        Air::Calm => (0.0, 0.0, 0.0),
        Air::Warn(k) => (0.1, 0.35 + 0.65 * k, 1.0),
        Air::Blow(_) => (1.0, 0.25, 1.0),
    };
    s.wind += (wind - s.wind) * ease(if wind > s.wind { 9.0 } else { 3.0 });
    s.puff += (puff - s.puff) * ease(5.0);
    s.near += (near - s.near) * ease(if near > 0.0 { 4.5 } else { 2.0 });
    let blow = -s.from * s.wind;
    let shiver = if matches!(air, Air::Warn(_)) { 0.05 * s.puff * (now * 37.0).sin() } else { 0.0 };
    let gasp = 1.0 + 0.22 * s.puff - 0.12 * s.wind + 0.02 * (now * 1.7).sin();
    let side = s.from;
    set(s.cloud, Transform::from_xyz(side * (s.half * 0.95 + 5.5 * (1.0 - s.near) - 2.2) + shiver - side * 0.5 * s.wind, 5.6 + 0.12 * (now * 1.3).sin(), 0.6)
        .with_rotation(Quat::from_rotation_y(-side * 0.75) * Quat::from_rotation_x(0.12 + 0.2 * s.wind))
        .with_scale(Vec3::splat(0.86) * Vec3::new(gasp, gasp * (1.0 - 0.06 * s.wind), gasp)));
    for (k, e) in s.face.into_iter().enumerate() {
        let out = k as f32 * 2.0 - 1.0;
        let to = if k < 2 {
            xyz(out * (0.66 + 0.1 * s.puff), -0.24, 0.84 + 0.06 * s.puff).with_scale(Vec3::splat(0.75 + 0.6 * s.puff))
        } else {
            xyz(0.0, -0.32, 1.06 + 0.12 * s.wind).with_scale(Vec3::splat(0.75 - 0.3 * s.puff + 1.1 * s.wind))
        };
        set(e, to);
    }
    for (k, e) in s.streaks.iter().enumerate() {
        let (a, b, c) = (dice(k * 7 + 1), dice(k * 7 + 2), dice(k * 7 + 3));
        let span = s.half * 2.6;
        let speed = if k % 2 == 0 { 21.0 } else { 9.0 } * (0.8 + 0.5 * a);
        let x = ((a * span + now * speed) % span - span / 2.0) * -s.from;
        let force = if k % 2 == 0 { (s.wind - 0.15).max(0.0) * 1.15 } else { (s.wind * 1.3 + 0.35 * s.near).min(1.0) };
        let at = Vec3::new(x, 0.4 + 6.2 * b + 0.35 * (now * 3.0 + a * 9.0).sin(), -3.0 + 6.5 * c);
        let to = if force < 0.02 {
            Transform::from_scale(HIDDEN)
        } else if k % 2 == 0 {
            Transform::from_translation(at).with_scale(Vec3::new(force * (0.8 + b), 1.0, 1.0))
        } else {
            Transform::from_translation(at).with_scale(Vec3::splat(force)).with_rotation(Quat::from_euler(EulerRot::XYZ, now * 5.0 + a * 9.0, now * 3.0 + b * 9.0, now * 4.0))
        };
        set(*e, to);
    }

    // ---- El oso y el compás
    let lap = (t / PERIOD).fract();
    let hit = (s.beat.max(0) % 2) as usize;
    let gone = ended.is_some();
    for (k, e) in s.arms.into_iter().enumerate() {
        // La maza que toca se levanta y cae justo en el golpe.
        let next = k != hit;
        let up = if live && s.hush && !gone {
            // Las dos en alto, conteniendo el aliento.
            (lap * 5.0).min(1.0) * (0.95 + 0.05 * (now * 30.0).sin())
        } else if !live || ended.is_some() { 0.45 + 0.2 * (now * 2.0 + k as f32 * 2.0).sin() } else if next { (lap * PI * 0.5).sin() * if lap > 0.82 { ((1.0 - lap) / 0.18).max(0.0) } else { 1.0 } } else { 0.25 * lap };
        set(e, fair::arm_pose(k as f32 * 2.0 - 1.0, up));
    }
    let mood = match air {
        Air::Warn(_) => 2,
        Air::Blow(_) => 3,
        Air::Calm => 0u8,
    };
    let close = if live { 1.0 + 1.15 * (1.0 - lap) } else { 1.0 };
    set(s.drum, Transform::from_xyz(0.0, fair::DRUM.0, -1.54).with_rotation(Quat::from_rotation_x(PI / 2.0)).with_scale(if gone || mood == 3 || s.hush { HIDDEN } else { Vec3::splat(fair::DRUM.1 * close) }));
    for g in &mut s.signals {
        let cue = if mood == 3 { 3 } else if s.hush || s.show.tents[g.team].lead(g.side) > rules::HIGH { 1 } else { mood };
        if cue != g.shown {
            g.shown = cue;
            let m = kit.paint(CUE[cue as usize], true);
            for e in [g.base, g.hoop] {
                kit.commands.entity(e).insert(MeshMaterial3d(m.clone()));
            }
        }
        for (e, k) in [(g.base, 1.0), (g.hoop, if s.hush && cue == 1 { 1.0 } else if cue == 3 { 1.12 + 0.08 * (now * 16.0).sin() } else { close })] {
            if let Ok(mut x) = tf.get_mut(e) {
                x.scale = if gone { HIDDEN } else { Vec3::new(k, 1.0, k) * g.size };
            }
        }
    }
    let mut set = |e: Entity, to: Transform| {
        if let Ok(mut x) = tf.get_mut(e) {
            *x = to;
        }
    };

    // ---- La gente
    for (a, mut p, mut anim, _) in &mut actors {
        let Some(c) = s.crew.get_mut(a.0) else { continue };
        let team = s.show.posts[a.0].team;
        c.oops += dt;
        let kite = live && !gone && s.show.hands[a.0].kite;
        c.lift += (kite as u8 as f32 - c.lift) * ease(if kite { 7.0 } else { 9.0 });
        // De perfil a la cuerda, pero dejándose ver la cara.
        let rest = if c.way == 0.0 { 0.0 } else { c.way * (PI / 2.0 - 0.5) };
        if gone {
            p.translation = c.spot;
            p.rotation = Quat::IDENTITY;
            anim.play(if winner.is_none_or(|w| w == team) { Anim::Party } else { Anim::Sad });
            continue;
        }
        let sway = Vec3::new(blow * 0.5, 1.0 + 0.22 * (now * 5.0 + a.0 as f32).sin(), 0.1 * (now * 4.0).sin());
        // Al soltarle el viento cae sentado, y se pone de pie justo antes de poder tirar.
        let fallen = live && !c.bracing && s.show.fallen(a.0);
        let seated = fallen && s.show.getting_up(a.0) > 0.28;
        if seated && c.sunk < 0.02 {
            burst(&mut kit, c.spot + Vec3::Y * 0.1, hex(0xe8cfa0), 9, 0.12, 2.0);
        }
        c.sunk += (seated as u8 as f32 - c.sunk) * ease(if seated { 16.0 } else { 11.0 });
        p.translation = c.spot + sway * c.lift - Vec3::Y * SEAT * p.scale.y * c.sunk;
        let upwind = -blow.signum() * PI / 2.0;
        p.rotation = Quat::from_rotation_y(if kite { turn_to(rest, upwind, 0.8) } else { rest });
        let solo = c.way == 0.0;
        if kite {
            anim.play(Anim::Kite);
        } else if seated {
            anim.play(Anim::Sit);
        } else if fallen {
            anim.play(Anim::Idle);
        } else if c.oops < 0.35 {
            anim.play(Anim::Slip);
        } else if c.bracing {
            anim.play(if solo { Anim::Dig } else { Anim::Brace });
        } else {
            let pull = if solo { Anim::Tow } else { Anim::Heave };
            if std::mem::take(&mut c.yank) {
                anim.again(pull);
            } else {
                anim.play(pull);
            }
        }
    }

    // ---- Las carpas
    for team in 0..2 {
        let b = &mut s.big[team];
        let tent = &s.show.tents[team];
        // La del equipo que pierde se viene abajo.
        let lost = gone && winner.is_some_and(|w| w != team);
        let up = gone && !lost && tent.done.is_some();
        let want = if lost { 0.05 } else { spread_of(tent.height()) };
        b.rise.chase(want, if lost { 9.0 } else { 90.0 }, if lost { 4.0 } else { 10.0 }, dt);
        let lean = if gone { 0.0 } else { (tent.tilt() * 2.3).clamp(-0.3, 0.3) } + 0.05 * blow * (1.0 + 0.3 * (now * 11.0).sin());
        b.lean.chase(lean, 60.0, 7.0, dt);
        let q = Quat::from_rotation_z(-b.lean.at);
        let slack = if lost { 1.0 - (-(s.show.t - ended.unwrap_or(0.0)) * 1.6).exp() } else { 0.0 };
        let k = b.rise.at.clamp(-0.05, 1.06);
        let hoop = hoop_at(b, k);
        rig_canvas(&mut b.cloth, hoop, k.clamp(0.0, 1.0), slack);
        for (e, to) in stance(b, k, slack) {
            set(e, to);
        }
        let (gale, fill) = (blow, s.puff + 0.35 * s.wind);
        let gust = 0.6 + 0.4 * (now * 2.3).sin() * (now * 3.7).cos();
        b.cloth.step(
            dt,
            |p, n, k| {
                // Ondas que recorren la tela a favor del viento.
                let ripple = (p.x * 2.6 * gale.signum() - now * 13.0 + p.z * 1.4 + k as f32 * 0.05).sin();
                let up = if n.y < 0.0 { -n } else { n };
                // El faldón pesa: por eso cuelga y no se da la vuelta.
                let hem = if k >= COLS * (EAVE + 1) { Vec3::NEG_Y * 7.0 } else { Vec3::ZERO };
                hem + up * (fill * 11.0 + 1.1 * (now * 1.9 + p.x * 1.3).sin()) + Vec3::X * gale * 9.0 * gust + n * gale.abs() * 13.0 * ripple
            },
            rough_floor,
        );
        if let Some(m) = kit.meshes.get_mut(&b.skin) {
            b.cloth.write(m);
        }
        // La bandera sale del aro y trepa hasta la punta.
        let climb = ((tent.height() - CANVAS) / (1.0 - CANVAS)).clamp(0.0, 1.0);
        let climb = if up { 1.0 } else if lost { 0.0 } else { climb };
        b.hoist += (climb - b.hoist) * ease(6.0);
        let shown = if b.hoist > 0.02 { (b.hoist * 6.0).min(1.0) } else { 1e-3 };
        let high = TOP + 0.35 + (MAST - TOP - 0.3) * b.hoist;
        set(b.flag_at, Transform::from_translation(b.at + q * Vec3::new(0.09, high, 0.0)).with_rotation(q).with_scale(Vec3::splat(shown)));
        for r in 0..b.flag.rows {
            let i = b.flag.at(r, 0);
            b.flag.hold(i, Vec3::NEG_Y * r as f32 / 6.0 * FLAG.1);
        }
        let breeze = if gale < -0.2 { -1.0 } else { 1.0 } * (6.5 + 16.0 * gale.abs());
        b.flag.step(dt, |p, n, _| Vec3::new(breeze, 2.0 + 1.6 * (now * 2.0).sin(), 0.8 * (now * 1.3).sin()) + n * (5.0 + 10.0 * gale.abs()) * (p.x * 4.0 - now * 9.0 + p.y).sin(), |_, _| -50.0);
        if let Some(m) = kit.meshes.get_mut(&b.silk) {
            b.flag.write(m);
        }
        // Remate: caen las paredes y se encienden las luces.
        b.finish += (up as u8 as f32 - b.finish) * ease(if up { 3.2 } else { 8.0 });
        let f = b.finish;
        set(b.walls, Transform::from_translation(b.at + Vec3::Y * (EDGE - 0.02)).with_scale(if f > 0.02 { Vec3::new(1.0, (EDGE - 0.06) * f, 1.0) } else { HIDDEN }));
        let on = up && (s.show.t - ended.unwrap_or(0.0)) > 0.7;
        set(b.bulbs, Transform::from_translation(b.at).with_scale(if on { Vec3::ONE } else { HIDDEN }));
        if let Ok(mut l) = lights.get_mut(b.glow) {
            l.intensity = if on { 260_000.0 } else { 0.0 };
        }
        for (k, e) in b.pegs.into_iter().enumerate() {
            set(e, Transform::from_xyz(b.at.x + (k as f32 * 2.0 - 1.0) * PEG.0, if tent.stakes > k { 0.05 } else { -2.0 }, PEG.1));
        }
    }

    // ---- La estrella de quien va ganando
    // Al acabar se apaga: ya mandan la bandera y el cartel.
    let best = s.front.filter(|_| live && !gone);
    if let Some(k) = best {
        // Un poco hacia fuera y sin seguir al mástil: así no se mete detrás del marcador.
        let at = s.big[k].at;
        let goal = at + Vec3::new(at.x.signum() * 0.75, MAST + 0.4, 0.3);
        s.star_at += (goal - s.star_at) * ease(7.0);
    }
    for (k, e) in s.stars.into_iter().enumerate() {
        let size = if best == Some(k) { 1.15 + 0.08 * (now * 5.0).sin() } else { 1e-3 };
        set(e, Transform::from_translation(s.star_at).with_rotation(Quat::from_rotation_y(0.5 * (now * 2.2).sin())).with_scale(Vec3::splat(size)));
    }

    // ---- Las cuerdas, de la polea a las manos y al rollo del suelo
    let cord = Cord::new(0.042);
    for team in 0..2 {
        let b = &mut s.big[team];
        let q = Quat::from_rotation_z(-b.lean.at);
        for side in 0..2 {
            b.twang[side] += dt;
            let from = b.at + q * pulley(side);
            let out = side as f32 * 2.0 - 1.0;
            // Quién la lleva, desde el mástil hacia fuera.
            let mut hands: Vec<(f32, [Vec3; 2], bool)> = vec![];
            for (a, p, _, parts) in &actors {
                let post = s.show.posts[a.0];
                if post.team != team || post.share[side] == 0.0 {
                    continue;
                }
                let solo = post.side.is_none();
                let near = |v: Vec3| v.distance(p.translation) < 3.0;
                let two = palms(parts, &globals, from).filter(|h| near(h[0]) && near(h[1])).unwrap_or([p.translation + Vec3::Y * 1.1; 2]);
                let two = if solo {
                    // Cada mano, su cuerda, que pasa por encima del hombro.
                    let mine = if (two[0].x > two[1].x) == (side == 1) { two[0] } else { two[1] };
                    [mine + Vec3::new(out * 0.02, 0.1, -0.1), mine]
                } else {
                    two
                };
                hands.push(((p.translation.x - b.at.x).abs(), two, solo));
            }
            hands.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut line = vec![];
            let free = gone || hands.is_empty();
            let last = hands.last().map_or(b.at + Vec3::new(out * 2.6, 0.1, 1.2), |h| h.1[1]);
            let first = if free { b.at + Vec3::new(out * 2.75, 0.12, 0.9) } else { hands[0].1[0] };
            // Floja hace vientre; recién tirada, vibra.
            let ring = (-b.twang[side] * 5.0).exp();
            let sag = if free { 0.6 } else { 0.26 * (1.0 - ring) + 0.05 };
            for k in 0..12 {
                let v = k as f32 / 12.0;
                let arc = (v * PI).sin();
                line.push(from.lerp(first, v) - Vec3::Y * sag * arc + Vec3::new(0.3 * blow, 0.05 * ring * (now * 70.0).sin(), 0.05 * ring * (now * 60.0).cos()) * arc);
            }
            if free {
                line.push(first);
                line.push(first + Vec3::new(out * 0.6, -0.06, 0.25));
            } else {
                for h in &hands {
                    line.extend(h.1);
                }
                let solo = hands[0].2;
                let drop = if solo { Vec3::new(out * 0.22, 0.0, 0.25) } else { Vec3::new(out * 0.35, 0.0, 0.12) };
                line.push((last + drop * 0.6).with_y((last.y * 0.5).max(0.1)));
                line.push((last + drop * 1.5).with_y(0.08));
                let home = b.at + if solo { Vec3::new(out * 1.05, 0.03, 3.45) } else { Vec3::new(out * (3.35 + 0.98 * (hands.len() - 1) as f32), 0.03, 2.75 + 0.3 * (hands.len() - 1) as f32) };
                line.push(home + Vec3::new(-out * 0.2, 0.06, 0.0));
                set(b.coils[side], Transform::from_translation(home).with_scale(Vec3::new(1.0, 0.35 + 1.1 * s.show.tents[team].rope[side], 1.0) * (0.6 + 0.4 * s.show.tents[team].rope[side])));
            }
            if let Some(m) = kit.meshes.get_mut(&b.cords[side]) {
                cord.write(m, &line);
            }
        }
    }
}

/// Una carpa quieta, para la foto: subida `k` y con el mástil torcido.
fn still(kit: &mut Kit, kids: &mut Vec<Entity>, team: usize, x: f32, k: f32, lean: f32, crew: [usize; 2]) {
    let root = kit.root(Transform::IDENTITY);
    kids.push(root);
    let mut b = big(kit, root, team, x);
    b.lean.at = lean;
    let hoop = hoop_at(&b, k);
    for _ in 0..40 {
        rig_canvas(&mut b.cloth, hoop, k, 0.0);
        b.cloth.step(0.05, |p, n, i| {
            let up = if n.y < 0.0 { -n } else { n };
            up * 4.0 + n * 5.0 * (p.x * 2.6 + p.z * 1.4 + i as f32 * 0.05).sin() + if i >= COLS * (EAVE + 1) { Vec3::NEG_Y * 7.0 } else { Vec3::ZERO }
        }, rough_floor);
    }
    if let Some(m) = kit.meshes.get_mut(&b.skin) {
        b.cloth.write(m);
    }
    for (e, to) in stance(&b, k, 0.0) {
        kit.commands.entity(e).insert(to);
    }
    let cord = Cord::new(0.042);
    for (side, who) in crew.into_iter().enumerate() {
        let out = side as f32 * 2.0 - 1.0;
        let at = Vec3::new(x + out * 2.6, 0.0, 2.15);
        kids.push(kit.avatar_playing(&dressed(who, [2, 4, 1, 7, 5, 3, 6][who]), Transform::from_translation(at).with_rotation(Quat::from_rotation_y(-out * (PI / 2.0 - 0.5))), Anim::Brace, 0.0));
        let from = b.at + Quat::from_rotation_z(-lean) * pulley(side);
        let hands = at + Vec3::new(-out * 0.2, 1.05, 0.12);
        let mut line: Vec<Vec3> = (0..12).map(|i| { let v = i as f32 / 12.0; from.lerp(hands, v) - Vec3::Y * 0.12 * (v * PI).sin() }).collect();
        line.extend([hands, at + Vec3::new(out * 0.05, 0.75, 0.2), at + Vec3::new(out * 0.5, 0.08, 0.35), at + Vec3::new(out * 0.9, 0.08, 0.5)]);
        if let Some(m) = kit.meshes.get_mut(&b.cords[side]) {
            cord.write(m, &line);
        }
    }
}

pub fn miniature(kit: &mut Kit, kids: &mut Vec<Entity>) -> (Vec3, Vec3, f32, Color) {
    kids.extend(fair::scenery(kit, 3.7, 11.5));
    still(kit, kids, 0, -3.0, 0.86, 0.12, [1, 4]);
    still(kit, kids, 1, 4.6, 0.5, -0.08, [0, 6]);
    let (cloud, _) = fair::cloud(kit);
    kit.commands.entity(cloud).insert(Transform::from_xyz(1.9, 4.95, 1.2).with_rotation(Quat::from_rotation_y(-0.35)).with_scale(Vec3::splat(0.95)));
    kids.push(cloud);
    (Vec3::new(-0.6, 2.6, 13.0), Vec3::new(0.1, 2.75, 0.0), 0.62, hex(0xffc79c))
}
