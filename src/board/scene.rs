//! La escena de Isla Aventura: monta el relieve, las casillas y la decoración, y da vida
//! a lo que se mueve solo (humo, llamas, gaviotas, el Guardián…).

use std::f32::consts::{PI, TAU};

use bevy::light::NotShadowCaster;
use bevy::prelude::*;

use super::Board;
use super::art::{Art, TileArt};
use super::models;
use super::rules::*;
use super::terrain::*;
use crate::geo::*;
use crate::kit::Kit;
use crate::props;
use crate::surface::Surface;
use crate::ui::scenery::CameraRig;

/// Semilado de una casilla.
pub const HALF: f32 = 1.0;
/// Árboles y arbustos que se intentan colocar.
const PLANTS: usize = 190;

/// Dibujo de una casilla, que cambia con la erupción.
#[derive(Component)]
pub struct Spot(pub Place);

/// Bola que nace, viaja y se encoge, una y otra vez: humo, espuma, chispas y ceniza.
#[derive(Component, Clone)]
pub struct Puff {
    pub from: Vec3,
    pub velocity: Vec3,
    pub gravity: f32,
    pub life: f32,
    pub t: f32,
    pub size: (f32, f32),
    /// Solo durante la erupción.
    pub eruption: bool,
    /// Sigue a la cámara, como la ceniza que cae.
    pub around: bool,
    /// Se borra al terminar en lugar de repetirse.
    pub once: bool,
}

#[derive(Component)]
struct Flicker(f32);

#[derive(Component)]
struct Gull {
    center: Vec3,
    r: f32,
    speed: f32,
    phase: f32,
}

/// Ala que se bate; el signo indica el lado.
#[derive(Component)]
pub struct Flap {
    pub side: f32,
    pub speed: f32,
    pub angle: f32,
}

/// Cabeza del Guardián, que sigue con la mirada a quien juega.
#[derive(Component)]
struct Gaze;

/// Muralla: se hunde cuando alguien la rompe y vuelve a subir.
#[derive(Component)]
pub struct Rampart {
    pub open: f32,
    base: Vec3,
}

pub fn plugin(app: &mut App) {
    // El relieve se calcula en segundo plano para no hacer esperar a la primera partida.
    std::thread::spawn(|| height(Vec2::ZERO));
    app.add_systems(Update, (puffs, flicker, gulls, flap, gaze, rampart, tiles).run_if(resource_exists::<Board>));
}

fn turn_to(d: Vec3) -> Quat {
    Quat::from_rotation_y(d.x.atan2(d.z))
}

/// Giro de una casilla: alineada con el camino y con el dibujo derecho para la cámara.
fn tile_turn(p: Place) -> Quat {
    let at = point(p);
    let up = -outward(at);
    let along = match p {
        Place::Isle(n) => heading(n as f32),
        Place::Under(k) => (point(Place::Under((k + 1).min(UNDER_LEN))) - point(Place::Under(k.max(2) - 1))).normalize_or(Vec3::Z),
    };
    let best = [along, -along, Vec3::Y.cross(along), along.cross(Vec3::Y)].into_iter().max_by(|a, b| a.dot(up).total_cmp(&b.dot(up))).unwrap_or(up);
    turn_to(-best)
}

pub struct Random(pub u32);

impl Random {
    pub fn next(&mut self) -> f32 {
        self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (self.0 >> 8) as f32 / (1u32 << 24) as f32
    }

    pub fn range(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.next()
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Plant {
    Palm,
    Tree,
    Pine,
    Bush,
    Flowers,
    Rock,
    Ember,
}

/// Reparto fijo de la vegetación: la isla es siempre la misma.
fn garden() -> Vec<(Plant, Transform, f32)> {
    let mut r = Random(11);
    let path: Vec<Vec3> = (0..=GOAL * 2).map(|i| isle(i as f32 / 2.0)).collect();
    let mut out: Vec<(Plant, Transform, f32)> = Vec::new();
    let mut tries = 0;
    while out.len() < PLANTS && tries < 9000 {
        tries += 1;
        // Una de cada tres se busca en los islotes.
        let p = if tries % 3 == 0 {
            Vec2::new(r.range(-25.0, 21.0), r.range(20.0, 35.0))
        } else {
            Vec2::from_angle(r.next() * TAU) * 23.0 * r.next().sqrt()
        };
        let (y, slope, free, burnt) = (height(p), steepness(p), clearance(p), ash(p));
        let at = Vec3::new(p.x, y, p.y);
        let (dice, spin, size) = (r.next(), r.next() * TAU, r.next());
        let stream = isle(STREAM).xz();
        let in_stream = (p - stream).dot(stream.normalize().perp()).abs() < 1.9 && p.length() > 6.0 && p.dot(stream) > 0.0;
        let chasm = isle(CLIFF as f32 + 0.5).xz().distance(p) < 3.4;
        let gate = isle(WALL as f32 + 0.62).xz().distance(p) < 3.1;
        if y < 0.35 || free < 1.75 || slope > 1.3 || burnt > 0.05 || in_stream || chasm || gate || p.length() < 5.0 {
            continue;
        }
        // Nada alto justo delante de una casilla, que la taparía.
        let o = outward(at);
        let hides = path.iter().any(|q| {
            let d = at - *q;
            let side = (d - o * d.dot(o)).xz().length();
            d.dot(o) > 0.3 && d.dot(o) < 5.0 && side < 1.7 && d.y > -1.6
        });
        let kind = if hides || free < 2.05 || slope > 0.75 {
            match dice { d if d < 0.38 => Plant::Flowers, d if d < 0.72 => Plant::Bush, _ => Plant::Rock }
        } else if y < 2.4 {
            match dice { d if d < 0.72 => Plant::Palm, d if d < 0.86 => Plant::Bush, _ => Plant::Rock }
        } else {
            let high = (y / SUMMIT).clamp(0.0, 1.0);
            match dice { d if d < 0.36 + 0.3 * high => Plant::Pine, d if d < 0.88 => Plant::Tree, _ => Plant::Rock }
        };
        let room = match kind { Plant::Palm | Plant::Tree | Plant::Pine => 1.35, _ => 0.75 };
        if out.iter().any(|(_, t, _)| t.translation.xz().distance(p) < room) {
            continue;
        }
        let scale = match kind {
            Plant::Palm => 1.35 + 0.5 * size,
            Plant::Tree => 1.15 + 0.5 * size,
            Plant::Pine => 1.2 + 0.7 * size,
            Plant::Rock => 0.7 + 0.9 * size,
            _ => 1.1 + 0.6 * size,
        };
        let sink = if kind == Plant::Rock { 0.12 } else { 0.05 };
        out.push((kind, Transform::from_translation(at - Vec3::Y * sink).with_rotation(Quat::from_rotation_y(spin)).with_scale(Vec3::splat(scale)), dice * 40.0));
    }
    // Rocas quemadas en la falda del volcán.
    let mut burnt = 0;
    while burnt < 22 {
        let p = VOLCANO + Vec2::from_angle(r.next() * TAU) * r.range(9.0, 15.0);
        let y = height(p);
        if y > 0.2 && clearance(p) > 2.2 && p.distance(CAVE.xz()) > 9.5 {
            let s = r.range(0.8, 2.2);
            out.push((Plant::Ember, Transform::from_xyz(p.x, y - 0.15, p.y).with_rotation(Quat::from_rotation_y(r.next() * TAU)).with_scale(Vec3::splat(s)), burnt as f32));
        }
        burnt += 1;
    }
    out
}

fn plants(plan: &[(Plant, Transform, f32)]) -> Geo {
    let mut g = Geo::new();
    let petals = [hex(0xff5f8f), hex(0xffd23a), hex(0xffffff), hex(0xb06bff), hex(0xff7a3a), hex(0x5fb4ff)];
    let greens = [hex(0x4fae3a), hex(0x6cc23f), hex(0x3d9a4a), hex(0x8fc93c)];
    for (kind, t, k) in plan {
        let i = *k as usize;
        let geo = match kind {
            Plant::Palm => props::palm(0.2 + 0.4 * (k * 1.7).sin().abs()),
            Plant::Tree => props::tree(greens[i % 4], *k),
            Plant::Pine => props::pine(if i.is_multiple_of(2) { hex(0x2f8a4a) } else { hex(0x3f9e4e) }, *k),
            Plant::Bush => props::bush(greens[(i + 1) % 4], *k),
            Plant::Flowers => props::flowers(petals[i % 6], *k),
            Plant::Rock => props::rock(hex(0xe9e2d6), *k),
            Plant::Ember => props::rock(hex(0x6a5a5c), *k),
        };
        g.append(&geo, *t);
    }
    g
}

/// Puentes, muralla, estatuas y demás obra, todo en una sola malla.
fn masonry() -> Geo {
    let mut g = Geo::new();
    let at = |p: Vec3, q: Quat| Transform::from_translation(p).with_rotation(q);
    for (a, b) in BRIDGES {
        let n = ((b - a) * 8.2) as usize;
        let pts: Vec<Vec3> = (0..=n).map(|i| isle(a + (b - a) * i as f32 / n as f32)).collect();
        g.append(&models::bridge(&pts), Transform::IDENTITY);
    }
    // Puentecillo sobre el arroyo.
    let pts: Vec<Vec3> = (0..=8).map(|i| isle(STREAM - 0.52 + 1.04 * i as f32 / 8.0)).collect();
    g.append(&models::bridge(&pts), Transform::IDENTITY);
    for (n, ahead) in [(CLIFF, true), (CLIFF + 1, false)] {
        let d = heading(CLIFF as f32 + 0.5) * if ahead { 1.0 } else { -1.0 };
        g.append(&models::broken_end(), at(isle(n as f32) + d * 1.15, turn_to(-d)));
    }
    for (n, good) in [(26, true), (50, true), (41, false), (65, false)] {
        let p = isle(n as f32);
        let o = outward(p);
        let spot = p - o * 1.95;
        g.append(&models::idol(good), at(Vec3::new(spot.x, height(spot.xz()).min(p.y + 0.6) - 0.1, spot.z), turn_to(o)));
    }
    for i in 0..=GOAL {
        g.append(&models::slab(HALF, hex(0xf3e8d4)), at(isle(i as f32), tile_turn(Place::Isle(i))));
    }
    for k in 1..=UNDER_LEN {
        g.append(&models::slab(HALF, hex(0x8a7a7c)), at(point(Place::Under(k)), tile_turn(Place::Under(k))));
    }
    g.append(&models::cavern(), Transform::from_translation(CAVE));
    for p in torches() {
        g.append(&props::torch(), Transform::from_translation(p));
    }
    g
}

fn torches() -> Vec<Vec3> {
    // En la gruta, por fuera de la herradura, y ante la muralla y el templo.
    let mut v: Vec<Vec3> = (1..=UNDER_LEN).step_by(2).map(|k| {
        let d = point(Place::Under(k)) - CAVE;
        let p = CAVE + Vec3::new(d.x, 0.0, d.z) * 1.27;
        Vec3::new(p.x, height(p.xz()), p.z)
    }).collect();
    v.extend([Vec3::new(CAVE.x - 3.4, 0.7, CAVE.z + 7.2), Vec3::new(CAVE.x + 3.4, 0.7, CAVE.z + 7.2)]);
    let goal = isle(GOAL as f32);
    let (d, s) = (heading(GOAL as f32), outward(goal));
    v.extend([1.0, -1.0].map(|k| { let p = goal - s * 1.3 + d * (1.75 * k); Vec3::new(p.x, height(p.xz()), p.z) }));
    v
}

/// Dónde está el Guardián y hacia dónde mira.
pub fn guardian() -> (Vec3, Vec3) {
    let goal = isle(GOAL as f32);
    let o = outward(goal);
    (Vec3::new(goal.x, SUMMIT, goal.z) - o * 2.55, o)
}

/// Añade a `kids` toda la isla, sin jugadores ni cielo.
pub fn spawn_island(kit: &mut Kit, kids: &mut Vec<Entity>, world: Option<&Island>) {
    let m = &kit.mats;
    let (toy, glow, gold) = (m.toy.clone(), m.glow.clone(), m.gold.clone());
    let (land, sea_mat, fall_mat, lava_mat) = (m.terrain.clone(), m.sea.clone(), m.waterfall.clone(), m.lava.clone());
    let parts: [(&'static str, fn() -> Geo, &Handle<Surface>, bool); 6] = [
        ("tierra", ground, &land, true),
        ("mar", sea, &sea_mat, false),
        ("cascada", waterfall, &fall_mat, false),
        ("lava", lava, &lava_mat, false),
        ("plantas", || plants(&garden()), &toy, true),
        ("obra", masonry, &toy, true),
    ];
    for (name, make, mat, shadow) in parts {
        let mesh = kit.cached(name, make);
        let mut e = kit.commands.spawn((Mesh3d(mesh), MeshMaterial3d(mat.clone()), Transform::IDENTITY));
        if !shadow {
            e.insert(NotShadowCaster);
        }
        kids.push(e.id());
    }

    let top = kit.cached("casilla", || models::tile_top(HALF));
    for p in (0..=GOAL).map(Place::Isle).chain((1..=UNDER_LEN).map(Place::Under)) {
        let t = world.map_or(tile(p), |w| w.tile(p));
        let e = kit.commands.spawn((
            Spot(p),
            Mesh3d(top.clone()),
            MeshMaterial3d(kit.art.material(Art::of(p, t))),
            Transform::from_translation(point(p) + Vec3::Y * 0.012).with_rotation(tile_turn(p)),
            NotShadowCaster,
        ));
        kids.push(e.id());
    }

    // Cima: templo y Guardián.
    let (den, face) = guardian();
    let q = turn_to(face);
    let shrine = Vec3::Y * (SUMMIT - 0.05) - face * 1.35;
    kids.push(kit.geo(models::temple(), &toy, Transform::from_translation(shrine).with_rotation(q)));
    kids.push(kit.geo(models::temple_gold(), &gold, Transform::from_translation(shrine).with_rotation(q)));
    // El tesoro que guarda el dragón, sobre el altar del templo.
    kids.push(kit.toy(props::chest(), Transform::from_translation(shrine + Vec3::Y * 0.85).with_rotation(q).with_scale(Vec3::splat(0.75))));
    let body = kit.geo(models::dragon(), &toy, Transform::from_translation(den).with_rotation(q));
    let head = kit.geo(models::dragon_head(), &toy, Transform::from_xyz(0.0, 2.55, 0.12));
    let eyes = kit.geo(models::dragon_eyes(), &glow, Transform::IDENTITY);
    kit.commands.entity(head).insert(Gaze);
    kit.adopt(head, &[eyes]);
    kit.adopt(body, &[head]);
    kids.push(body);

    // Muralla.
    let d = heading(WALL as f32 + 0.62);
    let at = isle(WALL as f32 + 0.62) - Vec3::Y * LIFT;
    let e = kit.geo(models::wall(), &toy, Transform::from_translation(at).with_rotation(turn_to(-d)));
    kit.commands.entity(e).insert(Rampart { open: 0.0, base: at });
    kids.push(e);

    let door = point(Place::Under(ESCAPE));
    let back = (door - CAVE).with_y(0.0).normalize_or(Vec3::Z);
    kids.push(kit.geo(models::escape_door(), &glow, Transform::from_translation(door + back * 1.05).with_rotation(turn_to(-back))));

    // Antorchas y luces cálidas.
    let flame = kit.cached("llama", props::flame);
    for (i, p) in torches().into_iter().enumerate() {
        let e = kit.commands.spawn((Mesh3d(flame.clone()), MeshMaterial3d(glow.clone()), Transform::from_translation(p + Vec3::Y * 1.02), NotShadowCaster, Flicker(i as f32)));
        kids.push(e.id());
    }
    for (p, power) in [(CAVE + Vec3::Y * 2.2, 900_000.0), (CRATER + Vec3::Y * 2.5, 1_500_000.0), (isle(CLIFF as f32 + 0.5) - Vec3::Y * 2.6, 350_000.0)] {
        kids.push(kit.commands.spawn((PointLight { color: hex(0xff7a2a), intensity: power, range: 16.0, radius: 1.0, ..default() }, Transform::from_translation(p))).id());
    }

    // Humo, bombas de lava, ceniza y espuma.
    let mut r = Random(5);
    let ball = kit.cached("bola", || { let mut g = Geo::new(); g.ellipsoid_res(Vec3::ZERO, Vec3::ONE, Color::WHITE, 14, 9); g });
    let tint = |kit: &mut Kit, c: Color, unlit: bool| kit.materials.add(StandardMaterial { base_color: c, unlit, perceptual_roughness: 1.0, reflectance: 0.05, ..default() });
    let (smoke, dark, fire, white) = (tint(kit, hex(0xb9b0b4), false), tint(kit, hex(0x4a3f44), false), tint(kit, hex(0xff7a1a), true), tint(kit, hex(0xf4fbff), false));
    let mut puffs: Vec<(Handle<StandardMaterial>, Puff)> = Vec::new();
    let base = Puff { from: Vec3::ZERO, velocity: Vec3::ZERO, gravity: 0.0, life: 1.0, t: 0.0, size: (0.1, 0.1), eruption: false, around: false, once: false };
    for i in 0..16 {
        let off = Vec3::new(r.range(-0.8, 0.8), 0.0, r.range(-0.8, 0.8));
        puffs.push((smoke.clone(), Puff { from: CRATER + off, velocity: Vec3::new(0.75, 1.35, 0.1) + off * 0.25, life: 9.0, t: i as f32 / 16.0 * 9.0, size: (0.55, 2.1), ..base.clone() }));
    }
    for i in 0..18 {
        let off = Vec3::new(r.range(-1.2, 1.2), 0.0, r.range(-1.2, 1.2));
        puffs.push((dark.clone(), Puff { from: CRATER + off, velocity: Vec3::new(1.1, 3.4, 0.2) + off * 0.9, life: 5.0, t: i as f32 / 18.0 * 5.0, size: (0.8, 3.6), eruption: true, ..base.clone() }));
    }
    for i in 0..34 {
        let a = r.next() * TAU;
        let out = r.range(1.5, 6.5);
        let v = Vec3::new(a.cos() * out, r.range(9.0, 15.0), a.sin() * out);
        puffs.push((fire.clone(), Puff { from: CRATER, velocity: v, gravity: -9.0, life: 3.2, t: i as f32 / 34.0 * 3.2, size: (0.34, 0.16), eruption: true, ..base.clone() }));
    }
    for i in 0..80 {
        let from = Vec3::new(r.range(-13.0, 13.0), r.range(4.0, 12.0), r.range(-11.0, 11.0));
        let (m, s) = if i % 4 == 0 { (fire.clone(), 0.05) } else { (dark.clone(), 0.065) };
        puffs.push((m, Puff { from, velocity: Vec3::new(r.range(-0.6, 0.9), -1.7, r.range(-0.5, 0.5)), life: 6.0, t: r.next() * 6.0, size: (s, s), eruption: true, around: true, ..base.clone() }));
    }
    let foam = splash();
    for i in 0..16 {
        let a = r.next() * TAU;
        puffs.push((white.clone(), Puff { from: foam, velocity: Vec3::new(a.cos() * 0.9, 0.7, a.sin() * 0.9), gravity: -0.6, life: 1.6, t: i as f32 / 10.0, size: (0.42, 0.2), ..base.clone() }));
    }
    for i in 0..14 {
        let a = i as f32 / 14.0 * TAU;
        let from = CAVE + Vec3::new(a.cos() * 2.2 * r.next(), -0.2, a.sin() * 2.2 * r.next());
        puffs.push((fire.clone(), Puff { from, velocity: Vec3::new(r.range(-0.2, 0.2), 1.2, 0.1), life: 2.6, t: r.next() * 2.6, size: (0.09, 0.03), ..base.clone() }));
    }
    for (m, p) in puffs {
        kids.push(kit.commands.spawn((Mesh3d(ball.clone()), MeshMaterial3d(m), Transform::from_scale(Vec3::splat(1e-3)), NotShadowCaster, p)).id());
    }

    // Gaviotas.
    let (body, wing) = (kit.cached("gaviota", models::gull_body), kit.cached("ala", models::gull_wing));
    for i in 0..7 {
        let k = i as f32;
        let center = [Vec3::new(4.0, 9.0, 24.0), Vec3::new(-14.0, 8.0, 27.0), Vec3::new(18.0, 12.0, 6.0)][i % 3];
        let bird = kit.root(Transform::from_scale(Vec3::splat(1.35)));
        kit.commands.entity(bird).insert(Gull { center: center + Vec3::Y * (k * 0.6), r: 5.0 + k * 0.9, speed: 0.32 + 0.04 * (k * 1.7).sin(), phase: k * 1.9 });
        let mut parts = vec![kit.commands.spawn((Mesh3d(body.clone()), MeshMaterial3d(toy.clone()), Transform::IDENTITY)).id()];
        for side in [1.0, -1.0] {
            parts.push(kit.commands.spawn((Mesh3d(wing.clone()), MeshMaterial3d(toy.clone()), Transform::IDENTITY, Flap { side, speed: 6.0 + k * 0.4, angle: 0.45 })).id());
        }
        kit.adopt(bird, &parts);
        kids.push(bird);
    }
}

fn puffs(time: Res<Time>, board: Res<Board>, rig: Res<CameraRig>, mut commands: Commands, mut q: Query<(Entity, &mut Puff, &mut Transform)>) {
    let dt = time.delta_secs();
    let erupting = board.world.eruption > 0;
    for (e, mut p, mut t) in &mut q {
        p.t += dt;
        if p.t >= p.life {
            if p.once {
                commands.entity(e).despawn();
                continue;
            }
            p.t %= p.life;
        }
        if p.eruption && !erupting {
            t.scale = Vec3::splat(1e-3);
            continue;
        }
        let k = p.t / p.life;
        // Nace y se deshace con suavidad.
        let fade = (k * 8.0).min(1.0) * ((1.0 - k) * 3.0).min(1.0);
        let base = if p.around { rig.look + p.from } else { p.from };
        t.translation = base + p.velocity * p.t + Vec3::Y * (0.5 * p.gravity * p.t * p.t);
        t.scale = Vec3::splat((p.size.0 + (p.size.1 - p.size.0) * k) * fade.max(1e-3));
    }
}

fn flicker(time: Res<Time>, mut q: Query<(&Flicker, &mut Transform)>) {
    let t = time.elapsed_secs();
    for (f, mut at) in &mut q {
        let k = (t * 9.0 + f.0 * 2.7).sin() * 0.5 + (t * 15.0 + f.0).sin() * 0.3;
        at.scale = Vec3::new(1.0 - 0.1 * k, 1.05 + 0.18 * k, 1.0 - 0.1 * k);
        at.rotation = Quat::from_rotation_z(0.09 * (t * 5.0 + f.0 * 1.3).sin());
    }
}

fn gulls(time: Res<Time>, mut q: Query<(&Gull, &mut Transform)>) {
    let t = time.elapsed_secs();
    for (g, mut at) in &mut q {
        let a = t * g.speed + g.phase;
        at.translation = g.center + Vec3::new(a.cos() * g.r, 0.8 * (a * 1.7).sin(), a.sin() * g.r);
        at.rotation = turn_to(Vec3::new(-a.sin(), 0.0, a.cos())) * Quat::from_rotation_z(0.3);
    }
}

fn flap(time: Res<Time>, mut q: Query<(&Flap, &mut Transform)>) {
    let t = time.elapsed_secs();
    for (f, mut at) in &mut q {
        let a = 0.12 + f.angle * (t * f.speed).sin();
        // La izquierda es la derecha girada media vuelta y vuelta del revés.
        at.rotation = if f.side > 0.0 { Quat::from_rotation_z(a) } else { Quat::from_rotation_y(PI) * Quat::from_rotation_z(a) };
    }
}

fn gaze(time: Res<Time>, board: Res<Board>, rig: Res<CameraRig>, mut q: Query<(&mut Transform, &ChildOf), With<Gaze>>, bodies: Query<&Transform, Without<Gaze>>) {
    let now = time.elapsed_secs();
    for (mut t, up) in &mut q {
        let Ok(body) = bodies.get(up.0) else { continue };
        let want = if board.world.winner.is_some() {
            // Vencido: agacha la cabeza.
            Quat::from_rotation_x(0.75)
        } else {
            let d = body.rotation.inverse() * (rig.look - body.translation - Vec3::Y * 2.5);
            let yaw = d.x.atan2(d.z.max(0.1)).clamp(-0.9, 0.9);
            Quat::from_rotation_y(yaw) * Quat::from_rotation_x(0.22 + 0.06 * (now * 1.1).sin())
        };
        t.rotation = t.rotation.slerp(want, 1.0 - (-2.5 * time.delta_secs()).exp());
    }
}

fn rampart(time: Res<Time>, mut q: Query<(&mut Rampart, &mut Transform)>) {
    for (mut w, mut t) in &mut q {
        w.open = (w.open - time.delta_secs()).max(0.0);
        let k = (w.open * 2.2).min(1.0);
        t.translation = w.base - Vec3::Y * (4.4 * k * k * (3.0 - 2.0 * k));
    }
}

/// Cambia los dibujos cuando empieza o termina una erupción.
fn tiles(board: Res<Board>, art: Res<TileArt>, mut q: Query<(&Spot, &mut MeshMaterial3d<Surface>)>, mut was: Local<Option<bool>>, fresh: Query<(), Added<Spot>>) {
    let on = board.world.eruption > 0;
    if *was == Some(on) && fresh.is_empty() {
        return;
    }
    *was = Some(on);
    for (s, mut m) in &mut q {
        let want = art.material(Art::of(s.0, board.world.tile(s.0)));
        if m.0 != want {
            m.0 = want;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn island_is_lush() {
        let g = garden();
        let count = |k: &[Plant]| g.iter().filter(|p| k.contains(&p.0)).count();
        let trees = count(&[Plant::Palm, Plant::Tree, Plant::Pine]);
        println!("{trees} árboles de {}", g.len());
        assert!((30..=90).contains(&trees), "{trees} árboles");
        assert!(count(&[Plant::Palm]) > 5 && count(&[Plant::Tree]) > 5 && count(&[Plant::Pine]) > 5);
        assert!(count(&[Plant::Flowers, Plant::Bush]) > 20 && count(&[Plant::Rock]) > 5);
    }

    #[test]
    fn tile_art_reads_upright_from_the_camera() {
        for p in (0..=GOAL).map(Place::Isle).chain((1..=UNDER_LEN).map(Place::Under)) {
            let up = tile_turn(p) * Vec3::NEG_Z;
            assert!(up.dot(-outward(point(p))) > 0.65, "{p:?}");
        }
    }
}
