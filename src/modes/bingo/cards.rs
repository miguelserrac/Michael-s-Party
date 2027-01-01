//! Los cartones: papel impreso con su marco de bombillas, las caras en grande, el sello que cae
//! sobre cada casilla y lo que pasa cuando a alguien le falta una.

use super::drum::{HERO, REVEAL};
use super::stage::{CARD, board_at, gain, trophy};
use super::*;
use crate::modes::spin_stage::{Word, rgb, smooth, vivid};
use crate::textures::{grain, outline, rounded_rect, shaded};
use bevy::asset::uuid::Uuid;
use bevy::asset::uuid_handle;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::marker::PhantomData;

/// Medidas de dentro del marco y centro de la cuadrícula.
const PAPER: Vec2 = Vec2::new(4.44, 5.2);
const GRID_Y: f32 = -0.4;
/// Cuándo cae el primer sello desde que se ve la cara, y lo que se lleva cada jugador.
const SLAM: f32 = 0.62;
const TURN: f32 = 0.1;

const SHEET: Handle<StandardMaterial> = uuid_handle!("6b1e5a10-2f44-4c0e-9d3a-51b160000030");
const SHEET_IMAGE: Handle<Image> = uuid_handle!("6b1e5a10-2f44-4c0e-9d3a-51b160000031");
const INKED: Handle<StandardMaterial> = uuid_handle!("6b1e5a10-2f44-4c0e-9d3a-51b160000032");
const INKED_IMAGE: Handle<Image> = uuid_handle!("6b1e5a10-2f44-4c0e-9d3a-51b160000033");
const GILT: Handle<StandardMaterial> = uuid_handle!("6b1e5a10-2f44-4c0e-9d3a-51b160000034");
const GILT_IMAGE: Handle<Image> = uuid_handle!("6b1e5a10-2f44-4c0e-9d3a-51b160000035");
const ONE_LEFT: Handle<StandardMaterial> = uuid_handle!("6b1e5a10-2f44-4c0e-9d3a-51b160000036");
const ONE_LEFT_IMAGE: Handle<Image> = uuid_handle!("6b1e5a10-2f44-4c0e-9d3a-51b160000037");

/// Cabeceras: las de los ocho jugadores y la de la tarjeta del menú.
pub const SHOWN: usize = 8;

// Otra centena: la 100 es de los retratos de la casa (`booth::cast_mug`).
fn plate_ids(i: usize) -> (Handle<StandardMaterial>, Handle<Image>) {
    let id = |k: usize| Uuid::from_u128(0x6b1e5a10_2f44_4c0e_9d3a_51b160000200 + (i * 2 + k) as u128);
    (Handle::Uuid(id(0), PhantomData), Handle::Uuid(id(1), PhantomData))
}

/// Tinta del sello.
pub const INK_PINK: Color = hex(0xe0207c);

/// Centro de una casilla en el cartón.
pub fn cell_at(k: usize) -> Vec3 {
    Vec3::new((k % SIDE) as f32 - 1.5, 1.5 - (k / SIDE) as f32 + GRID_Y, 0.0)
}

fn unlit(image: Handle<Image>, k: f32, blend: bool) -> StandardMaterial {
    StandardMaterial { base_color: gain(k), base_color_texture: Some(image), unlit: true, fog_enabled: false, alpha_mode: if blend { AlphaMode::Blend } else { AlphaMode::Opaque }, ..default() }
}

/// Las láminas que comparten todos los cartones.
fn prints(kit: &mut Kit) {
    if [&SHEET_IMAGE, &INKED_IMAGE, &GILT_IMAGE, &ONE_LEFT_IMAGE].map(|i| kit.printed(i, 0)) == [true; 4] {
        return;
    }
    let paper = shaded(1024, false, |uv| {
        let p = (uv - 0.5) * Vec2::new(1.0, -1.0) * PAPER;
        let fibre = grain(p * 3.0).x * 0.6 + 0.4;
        let mut c = rgb(hex(0xfff4dc)) * fibre;
        // Filete doble alrededor de la cuadrícula.
        let q = p - Vec2::new(0.0, GRID_Y);
        let edge = rounded_rect(q, Vec2::splat(2.13), 0.12).abs();
        c = c.lerp(rgb(hex(0xcf9a4a)), 0.9 * smooth(0.022, 0.012, edge));
        let g = q + 2.0;
        if g.min_element() >= 0.0 && g.max_element() < 4.0 {
            let (x, y) = (g.x as usize, g.y as usize);
            let d = rounded_rect(g.fract() - 0.5, Vec2::splat(0.462), 0.11);
            let tone = if (x + y) % 2 == 0 { hex(0xffe3b4) } else { hex(0xd5ecf4) };
            // Cada casilla, con su trama de puntos de imprenta.
            let dot = ((g * 13.0).fract() - 0.5).length();
            let fill = rgb(tone) * (1.0 - 0.05 * smooth(0.3, 0.2, dot)) * fibre;
            c = c.lerp(rgb(hex(0xb98a50)), smooth(0.006, -0.006, d));
            c = c.lerp(fill, smooth(0.004, -0.004, d + 0.02));
        }
        c.extend(1.0)
    });
    kit.print(&SHEET_IMAGE, 0, paper);
    kit.materials.insert(&SHEET, unlit(SHEET_IMAGE, 2.0, false)).ok();
    // El tampón: un cuadrado de canto comido, con la tinta más floja por dentro.
    let blot = |ink: Color, deep: Color| {
        let (ink, deep) = (rgb(ink), rgb(deep));
        move |uv: Vec2| {
            let p = uv * 2.0 - 1.0;
            let rough = 0.05 * (grain(p * 9.0).x - 0.98) * 6.0;
            let d = rounded_rect(p, Vec2::splat(0.93), 0.24) + rough;
            let rim = smooth(-0.17, -0.05, d);
            let c = ink.lerp(deep, 0.75 * rim) * (0.94 + 0.8 * (grain(p * 4.0 + 7.0).x - 0.95));
            c.extend((0.93 + 0.07 * rim) * smooth(0.02, -0.02, d))
        }
    };
    kit.print(&INKED_IMAGE, 0, shaded(256, false, blot(hex(0xff5aa8), hex(0xc20f62))));
    kit.materials.insert(&INKED, unlit(INKED_IMAGE, 1.35, true)).ok();
    kit.print(&GILT_IMAGE, 0, shaded(256, false, blot(hex(0xffd638), hex(0xf08c00))));
    kit.materials.insert(&GILT, unlit(GILT_IMAGE, 1.9, true)).ok();
    let (word, burst) = (Word::new("¡A 1!"), star_outline(12, 0.97, 0.8));
    let badge = shaded(512, false, |uv| {
        let p = (uv * 2.0 - 1.0) * Vec2::new(1.0, -1.0);
        let d = outline(p, std::slice::from_ref(&burst));
        let mut c = rgb(hex(0xfff6d8));
        c = c.lerp(rgb(hex(0xff3d2e)).lerp(rgb(hex(0xff8a1e)), 0.5 + 0.5 * p.y), smooth(-0.05, -0.065, d));
        let h = 0.62;
        let t = Vec2::from_angle(-0.14).rotate(p) / h;
        c = c.lerp(rgb(hex(0x7a0f14)), smooth(0.1, 0.07, word.at(t) * h));
        c.lerp(Vec3::ONE, smooth(0.008, -0.008, word.at(t) * h)).extend(smooth(0.01, -0.01, d))
    });
    kit.print(&ONE_LEFT_IMAGE, 0, badge);
    kit.materials.insert(&ONE_LEFT, unlit(ONE_LEFT_IMAGE, 1.7, true)).ok();
}

/// En las fotos de las tarjetas no hay revelado de cine: ahí las láminas van sin ganancia.
pub fn matte(kit: &mut Kit, m: Handle<StandardMaterial>) -> Handle<StandardMaterial> {
    let copy = kit.materials.get(&m).map(|m| StandardMaterial { base_color: gain(0.96), emissive: LinearRgba::BLACK, ..m.clone() });
    copy.map_or(m, |c| kit.materials.add(c))
}

/// Cabecera de un cartón, con el nombre de su dueño.
pub fn plate(kit: &mut Kit, i: usize, name: &str, c: Color) -> Handle<StandardMaterial> {
    let (material, print) = plate_ids(i);
    let kind = { let mut h = DefaultHasher::new(); name.hash(&mut h); h.finish() as usize };
    if kit.printed(&print, kind) {
        return material;
    }
    const SIZE: Vec2 = Vec2::new(4.2, 0.74);
    let word = Word::new(name);
    // A la izquierda: la esquina derecha es para la chapa de «¡A 1!».
    let h = (2.5 / (2.0 * word.wide)).min(0.36);
    let from = -SIZE.x / 2.0 + 0.24 + word.wide * h;
    let base = rgb(c);
    let image = shaded(512, false, |uv| {
        let p = (uv - 0.5) * Vec2::new(1.0, -1.0) * SIZE;
        let d = rounded_rect(p, SIZE / 2.0 - 0.01, 0.16);
        let up = p.y / SIZE.y + 0.5;
        let mut col = base * (0.62 + 0.3 * up);
        // Reflejo de arriba y diagonales muy suaves.
        col += Vec3::splat(0.1 * smooth(0.55, 0.62, up));
        col *= 1.0 + 0.05 * ((p.x + p.y) * 9.0).sin().signum();
        col = col.lerp(base * 0.35, 0.6 * smooth(-0.05, -0.02, d));
        let t = (p - Vec2::new(from, -0.01)) / h;
        col = col.lerp(base * 0.18, smooth(0.075, 0.045, word.at(t) * h));
        col.lerp(Vec3::ONE, smooth(0.008, -0.008, word.at(t) * h)).extend(smooth(0.008, -0.008, d))
    });
    kit.print(&print, kind, image);
    kit.materials.insert(&material, unlit(print, 1.55, true)).ok();
    material
}

/// Lo que se ve de una cara: su ficha en el cartón y su pegatina en la bola.
#[derive(Clone)]
pub struct Mug {
    pub card: Handle<StandardMaterial>,
    pub ball: Handle<StandardMaterial>,
}

pub fn mug(kit: &mut Kit, image: Handle<Image>) -> Mug {
    let card = kit.materials.add(unlit(image.clone(), 1.5, true));
    let ball = StandardMaterial {
        base_color: gain(1.1), base_color_texture: Some(image.clone()), emissive_texture: Some(image), emissive: LinearRgba::rgb(0.55, 0.55, 0.55),
        alpha_mode: AlphaMode::Mask(0.45), perceptual_roughness: 0.8, reflectance: 0.1, ..default()
    };
    Mug { card, ball: kit.materials.add(ball) }
}

// ---------------------------------------------------------------- Piezas

/// Un cartón entero. `up` es cuánto está subido al telar (1, fuera de plano).
#[derive(Component)]
pub struct Panel {
    pub who: usize,
    up: f32,
    /// Golpe del sello: hundimiento y su velocidad.
    push: (f32, f32),
    glory: f32,
}

/// Una casilla. `t` cuenta desde que cae su sello; `None`, sin marcar.
#[derive(Component)]
pub struct Cell16 {
    who: usize,
    k: usize,
    t: Option<f32>,
    ink: Option<Entity>,
}

/// Lo que solo se ve cuando falta una: el marco de una casilla (`Some`) o la chapa del cartón.
#[derive(Component)]
pub struct Near(usize, Option<usize>);

/// Bombillas del marco.
#[derive(Component)]
pub struct Lights(usize, usize);

#[derive(Component)]
pub struct Stamper {
    t: f32,
    at: Vec3,
}

fn frame(c: Color) -> Geo {
    let mut g = Geo::new();
    let h = CARD / 2.0;
    g.tex(Tex::Plain).rounded_box(Vec3::NEG_Z * 0.04, Vec3::new(h.x, h.y, 0.12), 0.1, c);
    g.rounded_box(Vec3::NEG_Z * 0.12, Vec3::new(h.x + 0.05, h.y + 0.05, 0.08), 0.07, darken(c, 0.4));
    // Argollas y cables hasta el telar.
    for x in [-1.55f32, 1.55] {
        g.tex(Tex::Metal).torus_oriented(Vec3::new(x, h.y + 0.08, -0.12), Quat::from_rotation_x(PI / 2.0), 0.1, 0.035, hex(0xe8b23c));
        g.tube(&[Vec3::new(x, h.y + 0.14, -0.16), Vec3::new(x, h.y + 22.0, -0.16)], 0.026, hex(0x4a3038));
    }
    g
}

fn bulbs(part: usize) -> Geo {
    let h = CARD / 2.0 - 0.07;
    let mut g = Geo::new();
    let mut k = 0;
    let mut put = |p: Vec2| {
        if k % 2 == part {
            g.ellipsoid_res(p.extend(0.1), Vec3::splat(0.062), if part == 0 { hex(0xfff0b8) } else { hex(0xffffff) }, 8, 6);
        }
        k += 1;
    };
    let (nx, ny) = (14, 16);
    (0..nx).for_each(|i| put(Vec2::new(-h.x + 2.0 * h.x * i as f32 / nx as f32, h.y)));
    (0..ny).for_each(|i| put(Vec2::new(h.x, h.y - 2.0 * h.y * i as f32 / ny as f32)));
    (0..nx).for_each(|i| put(Vec2::new(h.x - 2.0 * h.x * i as f32 / nx as f32, -h.y)));
    (0..ny).for_each(|i| put(Vec2::new(-h.x, -h.y + 2.0 * h.y * i as f32 / ny as f32)));
    g
}

/// El sello: base de goma, collar de oro y mango de madera con su pomo.
fn stamper() -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Plain).cylinder(Vec3::ZERO, 0.4, 0.16, 0.03, INK_PINK);
    g.tex(Tex::Metal).cylinder(Vec3::Y * 0.16, 0.45, 0.12, 0.04, hex(0xf0b63c));
    g.tex(Tex::Wood).lathe(Vec3::Y * 0.28, &[(0.4, 0.0), (0.2, 0.1), (0.13, 0.3), (0.15, 0.6), (0.27, 0.8), (0.31, 0.98), (0.24, 1.16), (0.0, 1.22)], 24, hex(0xb5572c));
    let mut out = Geo::new();
    out.append(&g, Transform::from_rotation(Quat::from_rotation_x(PI / 2.0)));
    out
}

/// Cuelga los cartones de todos. `fresh`: bajan del telar. `photo`: es para una tarjeta.
pub fn build(kit: &mut Kit, g: &Bingo, n: usize, fresh: bool, photo: bool) -> Vec<Entity> {
    prints(kit);
    let sheet = if photo { matte(kit, SHEET) } else { SHEET };
    let mut kids = vec![];
    let toy = kit.mats.toy.clone();
    let quad = kit.cached("lámina de cartón", || flat(PAPER));
    let small = kit.cached("casilla de cartón", || flat(Vec2::splat(0.96)));
    let head = kit.cached("cabecera de cartón", || flat(Vec2::new(4.2, 0.74)));
    let badge = kit.cached("chapa de cartón", || flat(Vec2::splat(1.4)));
    let ring = kit.cached("marco de casilla", || {
        let mut g = Geo::new();
        let h = 0.47;
        for (a, b) in [((-h, -h), (h, -h)), ((h, -h), (h, h)), ((h, h), (-h, h)), ((-h, h), (-h, -h))] {
            g.tube(&[Vec3::new(a.0, a.1, 0.0), Vec3::new(b.0, b.1, 0.0)], 0.068, Color::WHITE);
        }
        g
    });
    let bulb = kit.material("bombilla", Color::WHITE, |_| vivid(3.0, 3.0, 3.0));
    let gold = kit.material("marco de casilla", hex(0xffd23c), |_| vivid(1.5, 0.52, 0.0));
    for i in 0..n {
        let Some(card) = g.cards.get(i) else { continue };
        let body = kit.cached_kind("marco de cartón", i, || frame(PLAYER_COLORS[i]));
        let e = kit.commands.spawn((Mesh3d(body), MeshMaterial3d(toy.clone()), board_at(i, n), Panel { who: i, up: if fresh { 1.0 + 0.12 * i as f32 } else { 0.0 }, push: (0.0, 0.0), glory: 0.0 })).id();
        let mut on = vec![];
        on.push(kit.commands.spawn((Mesh3d(quad.clone()), MeshMaterial3d(sheet.clone()), Transform::from_xyz(0.0, 0.0, 0.085), NotShadowCaster)).id());
        if let Some(m) = g.plates.get(i) {
            on.push(kit.commands.spawn((Mesh3d(head.clone()), MeshMaterial3d(m.clone()), Transform::from_xyz(0.0, 2.17, 0.1), NotShadowCaster)).id());
        }
        for part in 0..2 {
            let m = kit.cached_kind("bombillas de cartón", part, || bulbs(part));
            on.push(kit.commands.spawn((Mesh3d(m), MeshMaterial3d(bulb.clone()), Transform::IDENTITY, Lights(i, part), NotShadowCaster)).id());
        }
        for (k, f) in card.iter().enumerate() {
            let at = cell_at(k);
            let done = g.marks[i] & (1 << k) != 0;
            let c = kit.commands.spawn((Transform::from_translation(at + Vec3::Z * 0.09), Visibility::default())).id();
            let mut inside = vec![kit.commands.spawn((Mesh3d(small.clone()), MeshMaterial3d(g.mugs[*f as usize].card.clone()), Transform::from_xyz(0.0, 0.0, 0.04), NotShadowCaster)).id()];
            let ink = done.then(|| blot(kit, false));
            inside.extend(ink);
            kit.adopt(c, &inside);
            kit.commands.entity(c).insert(Cell16 { who: i, k, t: done.then_some(9.0), ink });
            on.push(c);
            on.push(kit.commands.spawn((Mesh3d(ring.clone()), MeshMaterial3d(gold.clone()), Transform::from_translation(at + Vec3::Z * 0.17), Near(i, Some(k)), NotShadowCaster, Visibility::Hidden)).id());
        }
        on.push(kit.commands.spawn((Mesh3d(badge.clone()), MeshMaterial3d(ONE_LEFT), Transform::from_xyz(1.64, 2.28, 0.34), Near(i, None), NotShadowCaster, Visibility::Hidden)).id());
        kit.adopt(e, &on);
        kids.push(e);
    }
    kids
}

fn flat(size: Vec2) -> Geo {
    let mut g = Geo::new();
    g.surface(1, 1, false, |u, v| Vec3::new((u - 0.5) * size.x, (v - 0.5) * size.y, 0.0), |_, _| Color::WHITE);
    g.map_uv(|p| Vec2::new(0.5 + p.x / size.x, 0.5 - p.y / size.y));
    g
}

/// La marca de tinta, con su visto bueno.
fn blot(kit: &mut Kit, gold: bool) -> Entity {
    let quad = kit.cached("tinta de cartón", || flat(Vec2::splat(0.97)));
    let tick = kit.cached("visto bueno", || {
        let mut g = Geo::new();
        g.cylinder_z(Vec3::ZERO, 0.17, 0.02, hex(0xffffff));
        g.capsule(Vec3::new(-0.082, -0.005, 0.035), Vec3::new(-0.022, -0.07, 0.035), 0.028, 0.028, hex(0x0f9a4c));
        g.capsule(Vec3::new(-0.022, -0.07, 0.035), Vec3::new(0.088, 0.075, 0.035), 0.028, 0.028, hex(0x0f9a4c));
        g
    });
    let glow = kit.mats.glow.clone();
    let e = kit.commands.spawn((Mesh3d(quad), MeshMaterial3d(if gold { GILT } else { INKED }), Transform::from_xyz(0.0, 0.0, 0.015), NotShadowCaster)).id();
    let t = kit.commands.spawn((Mesh3d(tick), MeshMaterial3d(glow), Transform::from_xyz(0.32, -0.32, 0.06), NotShadowCaster)).id();
    kit.adopt(e, &[t]);
    e
}

// ---------------------------------------------------------------- Movimiento

/// Cuándo cae el sello del jugador que hace `order` entre los que tienen la cara.
fn slam(order: usize) -> f32 {
    REVEAL + SLAM + TURN * order as f32
}

/// Orden en que se enciende la casilla `k` de la línea ganadora.
fn order(line: u16, k: usize) -> usize {
    (line & ((1 << k) - 1)).count_ones() as usize
}

pub fn animate(
    time: Res<Time>,
    g: Res<Bingo>,
    mut kit: Kit,
    mut panels: Query<(Entity, &mut Panel, &mut Transform), (Without<Cell16>, Without<Near>, Without<Stamper>)>,
    mut cells: Query<(Entity, &mut Cell16, &mut Transform), (Without<Near>, Without<Stamper>)>,
    mut near: Query<(&Near, &mut Transform, &mut Visibility), (Without<Lights>, Without<Stamper>)>,
    mut lights: Query<(&Lights, &mut Visibility)>,
    mut stampers: Query<(Entity, &mut Stamper, &mut Transform)>,
) {
    let (t, dt) = (time.elapsed_secs(), time.delta_secs());
    let n = g.cards.len();
    if panels.iter().any(|(_, p, _)| p.who >= n) {
        return; // La partida ya se ha recogido y el plató está a punto de irse.
    }
    let won = g.step == Step::Won;
    let winners = if won { g.winners() } else { vec![] };
    let mut hits = vec![];
    for (e, mut c, mut at) in &mut cells {
        let on = g.marks.get(c.who).is_some_and(|m| m & (1 << c.k) != 0);
        if on && c.t.is_none() {
            // Aún no le toca: el sello llega con un poco de retraso sobre la cara.
            let turn = g.hit.iter().position(|h| *h == c.who).unwrap_or(0);
            let wait = slam(turn) - g.hero;
            c.t = Some(-wait);
        }
        let line = if won { bingo(g.marks[c.who]) } else { 0 };
        let golden = line & (1 << c.k) != 0;
        let Some(x) = &mut c.t else { continue };
        let before = *x;
        *x += dt;
        let x = *x;
        if before < -0.24 && x >= -0.24 {
            hits.push((c.who, c.k, false));
        }
        if x >= 0.0 && c.ink.is_none() {
            let ink = blot(&mut kit, false);
            kit.adopt(e, &[ink]);
            c.ink = Some(ink);
            hits.push((c.who, c.k, true));
        }
        // Bota al recibir el sello, y otra vez cuando se canta la línea.
        let mut s = 1.0 + 0.2 * (-7.0 * x.max(0.0)).exp() * (x.max(0.0) * 20.0).cos() * (x >= 0.0) as u8 as f32;
        if golden {
            let start = 0.35 + 0.22 * order(line, c.k) as f32;
            if g.t >= start && g.t - dt < start {
                // De tinta a oro.
                if let Some(old) = c.ink.take() {
                    kit.commands.entity(old).despawn();
                }
                let ink = blot(&mut kit, true);
                kit.adopt(e, &[ink]);
                c.ink = Some(ink);
                sfx(&mut kit.commands, Sfx::Note(order(line, c.k).min(3) as u8));
            }
            let q = (g.t - start).max(0.0);
            s += 0.32 * (-6.0 * q).exp() * (q > 0.0) as u8 as f32 + if g.t > 1.6 { 0.05 * (t * 7.0 - order(line, c.k) as f32).sin() } else { 0.0 };
        }
        at.scale = Vec3::splat(s);
        at.translation.z = 0.09 + 0.5 * (s - 1.0).max(0.0);
    }
    for (e, mut p, mut at) in &mut panels {
        let i = p.who;
        let home = board_at(i, n);
        // Los que no ganan suben al telar para dejar sitio a la celebración.
        let place = winners.iter().position(|w| *w == i);
        let shown = place.and_then(|k| trophy(k, winners.len()));
        let away = won && g.t > GLORY_AT && shown.is_none();
        let goal = away as u8 as f32;
        p.up += (goal - p.up).clamp(-dt * 1.25, dt * 1.25);
        let up = p.up.clamp(0.0, 1.0);
        let lift = up * up * (3.0 - 2.0 * up);
        let (mut x, mut v) = p.push;
        for (who, k, stamped) in &hits {
            if *who != i {
                continue;
            }
            if *stamped {
                v -= 7.5;
                splash(&mut kit, e, cell_at(*k) + Vec3::Z * 0.2);
                sfx(&mut kit.commands, Sfx::Land);
            } else {
                let mesh = kit.cached("sello de bingo", stamper);
                let m = kit.mats.toy.clone();
                let s = kit.commands.spawn((Mesh3d(mesh), MeshMaterial3d(m), Transform::from_scale(Vec3::ZERO), Stamper { t: -0.24, at: cell_at(*k) }, NotShadowCaster)).id();
                kit.adopt(e, &[s]);
            }
        }
        for _ in 0..4 {
            let h = dt / 4.0;
            v += (-x * 420.0 - v * 17.0) * h;
            x += v * h;
        }
        p.push = (x, v);
        // Mientras falta una, el cartón late.
        let eager = !won && missing(g.marks[i]) != 0 && matches!(g.step, Step::Spin | Step::Warn);
        let beat = if eager { 0.014 * (t * 9.0).sin().max(0.0) } else { 0.0 };
        p.glory += ((shown.is_some() && g.t > GLORY_AT) as u8 as f32 - p.glory).clamp(-dt * 1.1, dt * 1.1);
        let k = p.glory * p.glory * (3.0 - 2.0 * p.glory);
        let to = shown.unwrap_or(home);
        at.translation = home.translation.lerp(to.translation, k) + Vec3::Y * 13.0 * lift + home.rotation * Vec3::Z * x * 0.5;
        at.rotation = home.rotation.slerp(to.rotation, k) * Quat::from_rotation_x(x * 0.22) * Quat::from_rotation_z(if k > 0.9 { 0.02 * (t * 3.0).sin() } else { 0.004 * (t * 0.9 + i as f32).sin() });
        at.scale = home.scale.lerp(to.scale, k) * (1.0 + beat);
    }
    let pulse = 0.5 + 0.5 * (t * 6.5).sin();
    for (m, mut at, mut seen) in &mut near {
        let marks = g.seen(m.0);
        let left = if won { 0 } else { missing(marks) };
        let on = match m.1 {
            Some(k) => left & (1 << k) != 0,
            None => left != 0,
        };
        seen.set_if_neq(if on { Visibility::Inherited } else { Visibility::Hidden });
        at.scale = Vec3::splat(if m.1.is_some() { 0.98 + 0.07 * pulse } else { 0.94 + 0.12 * pulse });
        if m.1.is_none() {
            at.rotation = Quat::from_rotation_z(0.1 * (t * 3.1).sin());
        }
    }
    for (l, mut seen) in &mut lights {
        let hot = won && winners.contains(&l.0) || missing(g.seen(l.0)) != 0;
        let on = (t * if hot { 7.0 } else { 1.4 }) as usize % 2 == l.1;
        seen.set_if_neq(if on { Visibility::Inherited } else { Visibility::Hidden });
    }
    for (e, mut s, mut at) in &mut stampers {
        s.t += dt;
        // Baja de golpe, aprieta y se va por donde ha venido.
        let away = if s.t < 0.0 { (-s.t / 0.24).powf(1.6) } else { ((s.t - 0.09).max(0.0) / 0.3).powi(2) };
        if s.t > 0.39 {
            kit.commands.entity(e).despawn();
            continue;
        }
        at.translation = s.at + Vec3::Z * 0.14 + Vec3::new(0.9, -0.5, 3.4) * away;
        // Tumbado hacia fuera, para que se le vea el mango.
        at.rotation = Quat::from_rotation_arc(Vec3::Z, Vec3::new(0.62 + 0.5 * away, -0.36, 0.7).normalize());
        at.scale = Vec3::splat(0.92);
    }
}

/// Gotas de tinta que saltan con el golpe.
fn splash(kit: &mut Kit, panel: Entity, at: Vec3) {
    let (mesh, m) = (kit.ball(), kit.paint(INK_PINK, true));
    let drops: Vec<Entity> = (0..9)
        .map(|k| {
            let d = Vec2::from_angle(k as f32 / 9.0 * TAU + 0.3);
            let far = 0.75 + 0.35 * (k as f32 * 2.7).sin();
            let from = Transform::from_translation(at + (d * 0.4).extend(0.05)).with_scale(Vec3::splat(0.1));
            let to = Transform::from_translation(at + (d * far).extend(0.35)).with_scale(Vec3::splat(0.01));
            kit.commands.spawn((Mesh3d(mesh.clone()), MeshMaterial3d(m.clone()), from, Fly::new(from, to, 0.42, 0.06).vanish(), NotShadowCaster)).id()
        })
        .collect();
    kit.adopt(panel, &drops);
}

/// Chispas que van de la bola a cada casilla que la tiene, un poco antes que el sello.
pub fn sparks(kit: &mut Kit, g: &Bingo, face: u8) {
    let n = g.cards.len();
    let (mesh, m) = (kit.ball(), kit.material("chispa de bingo", hex(0xffe08a), |_| vivid(4.0, 2.9, 1.0)));
    for (order, i) in g.hit.iter().enumerate() {
        let Some(k) = g.cards[*i].iter().position(|f| *f == face) else { continue };
        let goal = board_at(*i, n).transform_point(cell_at(k) + Vec3::Z * 0.3);
        for j in 0..9 {
            let a = j as f32 * 2.4;
            let from = Transform::from_translation(HERO + Vec3::new(a.cos() * 0.8, a.sin() * 0.8, 0.3)).with_scale(Vec3::splat(0.1));
            let to = Transform::from_translation(goal).with_scale(Vec3::splat(0.05));
            let wait = 0.06 + TURN * order as f32 + 0.022 * j as f32;
            kit.commands.spawn((Mesh3d(mesh.clone()), MeshMaterial3d(m.clone()), from.with_scale(Vec3::ZERO), Fly::new(from, to, 0.36, 0.18).after(wait).vanish(), SceneRoot, DespawnOnExit(Screen::Party), NotShadowCaster));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Dos láminas con el mismo identificador se pisarían.
    #[test]
    fn plates_have_their_own_ids() {
        let mut all: Vec<AssetId<Image>> = (0..=SHOWN).map(|i| plate_ids(i).1.id()).collect();
        all.extend((0..crate::avatar::spec::presets().len()).map(|i| crate::booth::cast_mug(i).id()));
        all.extend([SHEET_IMAGE, INKED_IMAGE, GILT_IMAGE, ONE_LEFT_IMAGE].map(|h| h.id()));
        let n = all.len();
        all.sort();
        all.dedup();
        assert_eq!(all.len(), n);
    }

    #[test]
    fn the_winning_line_lights_up_in_order() {
        let line = 0b1000_0100_0010_0001u16;
        assert_eq!([0, 5, 10, 15].map(|k| order(line, k)), [0, 1, 2, 3]);
        assert!((0..CELLS).all(|k| cell_at(k).x.abs() < CARD.x / 2.0 && cell_at(k).y.abs() + 0.5 < CARD.y / 2.0));
    }
}
