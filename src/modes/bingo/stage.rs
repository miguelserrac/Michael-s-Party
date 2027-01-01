//! El plató del bingo: un teatro color vino con su gran sol de rayos detrás del bombo, público
//! en los palcos, focos que barren y el rótulo hecho con cinco bolas. Aquí está también el
//! reparto de la pantalla: qué hueco tiene cada cartón y dónde se pone cada concursante.

use super::drum::{self, BALL, Cage, DRUM, Drawn, FAST, IDLE, REVEAL};
use super::*;
use crate::avatar::spec::SKINS;
use crate::minigames::decor::{dice, star};
use crate::modes::spin_stage::{Word, gilded, gold, rgb, smooth, vivid};
use crate::textures::shaded;
use bevy::asset::uuid_handle;

// ---------------------------------------------------------------- Encuadre

pub type Shot = (Vec3, Vec3, f32);

/// Plano general: todos los cartones enteros, el bombo en medio y los concursantes al pie.
pub const WIDE: Shot = (Vec3::new(0.0, 5.2, 19.0), Vec3::new(0.0, 4.4, 0.0), 0.6);
/// La celebración, a ras de la escalinata.
pub const GLORY: Shot = (Vec3::new(0.0, 3.3, 14.2), Vec3::new(0.0, 3.45, 0.0), 0.6);

/// Entrada: del rótulo y el público al bombo, y de ahí al plano general.
pub fn premiere() -> Vec<Shot> {
    vec![
        (Vec3::new(-9.5, 9.0, 11.0), Vec3::new(1.0, 7.6, -3.0), 0.72),
        (Vec3::new(-6.6, 5.6, 9.0), Vec3::new(0.0, 5.4, 0.0), 0.66),
        (Vec3::new(-1.6, 4.0, 7.6), Vec3::new(0.0, 4.6, 0.0), 0.62),
        (Vec3::new(3.4, 4.4, 10.5), Vec3::new(0.0, 4.6, 0.0), 0.6),
        WIDE,
    ]
}

/// Lo que mide un punto del lienzo de 1280×720 a `d` de la cámara, en el plano general.
fn pixel(d: f32) -> f32 {
    d * (WIDE.2 / 2.0).tan() / 360.0
}

/// Punto del mundo que se ve en el punto `at` del lienzo, a `d` de la cámara.
fn unproject(at: Vec2, d: f32) -> Vec3 {
    let f = (WIDE.1 - WIDE.0).normalize();
    let up = Vec3::X.cross(f);
    WIDE.0 + f * d + (Vec3::X * (at.x - 640.0) + up * (360.0 - at.y)) * pixel(d)
}

/// Distancia de la cámara a los cartones y a los concursantes.
const CARDS_AT: f32 = 15.0;
const SEATS_AT: f32 = 13.0;
/// Alto y ancho de un cartón en sus propias medidas (una casilla mide 1).
pub const CARD: Vec2 = Vec2::new(4.72, 5.48);

/// Hueco del cartón de cada jugador en el lienzo: centro y alto. Los pares van a la izquierda.
pub fn slot(i: usize, n: usize) -> (Vec2, f32) {
    let left = i.is_multiple_of(2);
    let side = if left { n.div_ceil(2) } else { n / 2 };
    let k = i / 2;
    let (at, h) = if n <= 2 {
        (Vec2::new(220.0, 347.0), 456.0)
    } else if n <= 4 {
        // Una sola columna, pegada al borde: cabe por debajo de los rótulos de las esquinas.
        let y = if side == 1 { 330.0 } else { [199.0, 461.0][k] };
        (Vec2::new(131.0, y), 252.0)
    } else {
        // Dos columnas. Con tres cartones, el suelto se centra.
        let y = if side == 3 && k == 2 { 349.0 } else { [229.0, 468.0][k % 2] };
        (Vec2::new([116.0, 330.0][k / 2], y), 231.0)
    };
    (if left { at } else { Vec2::new(1280.0 - at.x, at.y) }, h)
}

/// Dónde cuelga el cartón de cada jugador, y a qué tamaño.
pub fn board_at(i: usize, n: usize) -> Transform {
    let (at, h) = slot(i, n);
    let side = (at.x - 640.0).signum();
    // De frente a la cámara, apenas vuelto hacia el centro.
    let tilt = (WIDE.0.y - WIDE.1.y).atan2(WIDE.0.z - WIDE.1.z);
    Transform::from_translation(unproject(at, CARDS_AT))
        .with_rotation(Quat::from_rotation_x(-tilt) * Quat::from_rotation_y(-side * 0.07))
        .with_scale(Vec3::splat(h * pixel(CARDS_AT) / CARD.y))
}

/// Dónde está de pie cada concursante; todas las cabezas quedan a la misma altura.
pub fn seat(i: usize, n: usize, scale: f32) -> Vec3 {
    let left = i.is_multiple_of(2);
    let side = if left { n.div_ceil(2) } else { n / 2 };
    let step = (404.0 / side as f32).min(132.0);
    let x = 226.0 + ((i / 2) as f32 - (side as f32 - 1.0) / 2.0) * step;
    let p = unproject(Vec2::new(if left { x } else { 1280.0 - x }, 640.0), SEATS_AT);
    Vec3::new(p.x, 1.8 - 1.8 * scale, p.z)
}

/// Sitio de los ganadores en la escalinata, delante del bombo.
pub fn glory(k: usize, of: usize) -> Transform {
    let x = if of == 1 { -1.75 } else { (k as f32 - (of as f32 - 1.0) / 2.0) * if of == 2 { 1.9 } else { (8.4 / of as f32).min(1.6) } };
    Transform::from_xyz(x, 0.72, 4.05).with_scale(Vec3::splat(if of <= 2 { 1.32 } else { 1.12 })).with_rotation(Quat::from_rotation_y(-x * 0.06))
}

/// Con uno o dos ganadores, su cartón baja a su lado para que se vea la línea.
pub fn trophy(k: usize, of: usize) -> Option<Transform> {
    match of {
        1 => Some(Transform::from_xyz(2.2, 3.3, 4.2).with_scale(Vec3::splat(0.72)).with_rotation(Quat::from_rotation_y(-0.16))),
        2 => {
            let s = if k == 0 { -1.0 } else { 1.0 };
            Some(Transform::from_xyz(s * 3.75, 3.3, 3.4).with_scale(Vec3::splat(0.62)).with_rotation(Quat::from_rotation_y(-s * 0.2)))
        }
        _ => None,
    }
}

// ---------------------------------------------------------------- Ambiente

/// Noche de concurso: luz cálida de frente y penumbra color vino alrededor.
pub const FIESTA: Look = Look {
    sun: hex(0xffeed8),
    lux: 7_200.0,
    ambient: hex(0xffc4dc),
    brightness: 620.0,
    haze: hex(0x35081f),
    fog: (45.0, 150.0),
    tint: Color::WHITE,
    reach: 60.0,
    graded: true,
};

/// Antes de saber qué cara ha salido, el plató se queda a media luz.
pub const HUSH: Look = Look { lux: 2_300.0, brightness: 260.0, sun: hex(0xffd2b0), ambient: hex(0xb890ff), ..FIESTA };

/// Blanco por encima de 1, para que el revelado de cine no lo deje gris.
pub fn gain(k: f32) -> Color {
    Color::LinearRgba(LinearRgba::rgb(k, k, k))
}

/// Cada cosa del plató que se mueve.
#[derive(Component, Clone, Copy)]
pub enum Part {
    Cage,
    Cog(f32),
    Loose(usize),
    Bulb(usize, usize),
    /// Destello detrás de la bola en primer plano.
    Rays,
    /// Sol de rayos del fondo.
    Sun(f32),
    /// Parte del público: salta por grupos.
    Crowd(usize),
    /// Foco que barre.
    Beam { base: Quat, phase: f32 },
    /// Haz sobre la copa durante el suspense.
    Spot,
    /// Bola del rótulo.
    Letter(usize),
}

// ---------------------------------------------------------------- Láminas

const SUN: Handle<StandardMaterial> = uuid_handle!("6b1e5a10-2f44-4c0e-9d3a-51b160000010");
const SUN_IMAGE: Handle<Image> = uuid_handle!("6b1e5a10-2f44-4c0e-9d3a-51b160000011");
const FLOOR: Handle<StandardMaterial> = uuid_handle!("6b1e5a10-2f44-4c0e-9d3a-51b160000012");
const FLOOR_IMAGE: Handle<Image> = uuid_handle!("6b1e5a10-2f44-4c0e-9d3a-51b160000013");
const TITLE: [Handle<StandardMaterial>; 5] = [
    uuid_handle!("6b1e5a10-2f44-4c0e-9d3a-51b160000020"), uuid_handle!("6b1e5a10-2f44-4c0e-9d3a-51b160000021"), uuid_handle!("6b1e5a10-2f44-4c0e-9d3a-51b160000022"),
    uuid_handle!("6b1e5a10-2f44-4c0e-9d3a-51b160000023"), uuid_handle!("6b1e5a10-2f44-4c0e-9d3a-51b160000024"),
];
const TITLE_IMAGE: [Handle<Image>; 5] = [
    uuid_handle!("6b1e5a10-2f44-4c0e-9d3a-51b160000025"), uuid_handle!("6b1e5a10-2f44-4c0e-9d3a-51b160000026"), uuid_handle!("6b1e5a10-2f44-4c0e-9d3a-51b160000027"),
    uuid_handle!("6b1e5a10-2f44-4c0e-9d3a-51b160000028"), uuid_handle!("6b1e5a10-2f44-4c0e-9d3a-51b160000029"),
];

/// El gran sol del fondo: rayos de dos rojos, anillos de oro y un halo cálido en el centro.
fn sunburst(kit: &mut Kit) {
    if kit.printed(&SUN_IMAGE, 0) {
        return;
    }
    let image = shaded(1024, false, |uv| {
        let p = (uv * 2.0 - 1.0) * Vec2::new(1.0, -1.0);
        let (r, a) = (p.length(), p.x.atan2(p.y));
        let w = (a / TAU * 20.0).rem_euclid(1.0);
        let edge = (w - 0.5).abs().min(0.5 - (w - 0.5).abs()) * TAU / 20.0 * r;
        let (dark, lit) = (rgb(hex(0x6a0c3c)), rgb(hex(0xc42a5c)));
        let mut c = if w < 0.5 { dark } else { lit };
        c *= 1.15 - 0.5 * r;
        c = c.lerp(rgb(hex(0xffb25a)), 0.75 * (1.0 - smooth(0.12, 0.62, r)));
        // Un hilo de oro separa los rayos.
        c = c.lerp(rgb(hex(0xf0b040)), 0.85 * smooth(0.006, 0.003, edge) * smooth(0.34, 0.42, r));
        for (at, wide, k) in [(0.985, 0.03, 1.0), (0.78, 0.012, 1.0), (0.745, 0.004, 0.8), (0.4, 0.01, 0.9)] {
            c = c.lerp(rgb(hex(0xf6bd4c)), k * smooth(wide + 0.003, wide, (r - at).abs()));
        }
        c.extend(1.0)
    });
    kit.print(&SUN_IMAGE, 0, image);
    let m = StandardMaterial { base_color_texture: Some(SUN_IMAGE), base_color: gain(0.75), unlit: true, fog_enabled: false, ..default() };
    kit.materials.insert(&SUN, m).ok();
}

/// Suelo de escenario: rayos de madera en dos tonos, cenefa de rombos y filetes de oro.
fn floor(kit: &mut Kit) {
    if kit.printed(&FLOOR_IMAGE, 0) {
        return;
    }
    let image = shaded(1024, false, |uv| {
        let p = uv * 2.0 - 1.0;
        let (r, a) = (p.length(), p.x.atan2(p.y));
        let w = (a / TAU * 28.0).rem_euclid(1.0);
        let grain = 0.93 + 0.07 * (r * 190.0 + 5.0 * (a * 28.0).sin()).sin() * dice((w * 40.0) as usize + 900);
        let mut c = if w < 0.5 { rgb(hex(0x9a2450)) } else { rgb(hex(0x6c1440)) } * grain;
        if (0.80..0.90).contains(&r) {
            let q = Vec2::new((a / TAU * 72.0).rem_euclid(1.0) - 0.5, (r - 0.85) / 0.1);
            c = rgb(hex(0x3c0a2c)).lerp(rgb(hex(0xf2b84a)), smooth(0.36, 0.32, q.x.abs() + q.y.abs()));
        }
        for at in [0.795, 0.905, 0.985] {
            c = c.lerp(rgb(hex(0xf0b548)), smooth(0.009, 0.006, (r - at).abs()));
        }
        c.extend(1.0)
    });
    kit.print(&FLOOR_IMAGE, 0, image);
    kit.materials.insert(&FLOOR, StandardMaterial { base_color_texture: Some(FLOOR_IMAGE), perceptual_roughness: 0.74, reflectance: 0.25, ..default() }).ok();
}

const LETTERS: [(&str, usize); 5] = [("B", 1), ("I", 0), ("N", 2), ("G", 3), ("O", 4)];

/// Pegatina con una letra del rótulo.
fn title(kit: &mut Kit, k: usize) -> Handle<StandardMaterial> {
    if !kit.printed(&TITLE_IMAGE[k], 0) {
        let word = Word::new(LETTERS[k].0);
        let ink = rgb(darken(PLAYER_COLORS[LETTERS[k].1], 0.45));
        let image = shaded(256, false, |uv| {
            let p = (uv * 2.0 - 1.0) * Vec2::new(1.0, -1.0);
            let h = 1.0;
            Vec3::new(1.0, 0.985, 0.94).lerp(ink, smooth(0.012, -0.012, word.at(p / h) * h - 0.03)).extend(1.0)
        });
        kit.print(&TITLE_IMAGE[k], 0, image);
        let image = TITLE_IMAGE[k].clone();
        let m = StandardMaterial { base_color_texture: Some(image.clone()), emissive_texture: Some(image), emissive: LinearRgba::rgb(1.3, 1.25, 1.15), perceptual_roughness: 0.8, ..default() };
        kit.materials.insert(&TITLE[k], m).ok();
    }
    TITLE[k].clone()
}

/// Disco de rayos de luz, para detrás de la bola.
pub fn light_disc(kit: &mut Kit) -> Handle<Mesh> {
    kit.cached("destello de bingo", || {
        let mut g = Geo::new();
        g.surface(96, 6, true, |u, v| {
            let a = -u * TAU;
            Vec3::new(a.cos(), a.sin(), 0.0) * v
        }, |p, _| {
            let a = p.y.atan2(p.x);
            let ray = 0.35 + 0.65 * smooth(-0.1, 0.5, (a * 12.0).sin());
            hex(0xffd98a).with_alpha(0.75 * ray * (1.0 - p.length()).clamp(0.0, 1.0))
        });
        g
    })
}

// ---------------------------------------------------------------- Decorado

/// Un espectador del palco, en penumbra: el que lleva varita de luz la agita con todo el grupo.
fn viewer(g: &mut Geo, at: Transform, k: usize) {
    let mut b = Geo::new();
    let c = darken(PLAYER_COLORS[(dice(k) * 8.0) as usize % 8], 0.36);
    let skin = darken(hex(SKINS[(dice(k + 77) * SKINS.len() as f32) as usize % SKINS.len()]), 0.16);
    b.tex(Tex::Cloth).ellipsoid_res(Vec3::Y * 0.36, Vec3::new(0.27, 0.45, 0.2), c, 12, 8);
    b.tex(Tex::Skin).ellipsoid_res(Vec3::Y * 1.0, Vec3::new(0.2, 0.23, 0.2), skin, 12, 9);
    let hair = [hex(0x2a1c1a), hex(0x5a3420), hex(0xb0843a), hex(0x7a2f1c)][(dice(k + 21) * 4.0) as usize % 4];
    b.tex(Tex::Hair).ellipsoid_res(Vec3::new(0.0, 1.08, -0.05), Vec3::new(0.225, 0.21, 0.215), hair, 12, 7);
    for s in [-1.0f32, 1.0] {
        b.tex(Tex::Plain).ellipsoid_res(Vec3::new(s * 0.075, 1.02, 0.185), Vec3::new(0.028, 0.042, 0.02), hex(0x1c1418), 6, 4);
    }
    b.ellipsoid_res(Vec3::new(0.0, 0.905, 0.178), Vec3::new(0.065, 0.036, 0.02), hex(0x7a2430), 8, 5);
    let up = dice(k + 5);
    for s in [-1.0f32, 1.0] {
        let (elbow, hand) = if up > 0.55 {
            (Vec3::new(s * 0.36, 0.72, 0.08), Vec3::new(s * 0.36, 1.18 + 0.2 * dice(k + 8), 0.1))
        } else {
            (Vec3::new(s * 0.33, 0.36, 0.16), Vec3::new(s * 0.06, 0.5, 0.32))
        };
        b.tex(Tex::Cloth).capsule(Vec3::new(s * 0.23, 0.64, 0.0), elbow, 0.075, 0.065, c);
        b.tex(Tex::Skin).capsule(elbow, hand, 0.058, 0.062, skin);
        if s > 0.0 && up > 0.72 {
            let glow = [hex(0xff5fae), hex(0x58e6ff), hex(0xffd84a)][k % 3];
            b.tex(Tex::Lamp).capsule(hand, hand + Vec3::new(0.1, 0.5, 0.0), 0.035, 0.035, glow);
        }
    }
    g.append(&b, at);
}

const GROUPS: usize = 5;
const TIERS: usize = 5;

/// Fila `r` del palco: radio y altura.
fn tier(r: usize) -> (f32, f32) {
    (12.4 + r as f32 * 1.25, 1.5 + r as f32 * 1.05)
}

/// Dirección `a` contada desde el fondo hacia la derecha.
fn from_back(a: f32, r: f32, y: f32) -> Vec3 {
    Vec3::new(a.sin() * r, y, 2.0 - a.cos() * r)
}

/// Un grupo del público, repartido por los dos palcos.
fn crowd_part(part: usize) -> Geo {
    let mut g = Geo::new();
    for r in 0..TIERS {
        let (radius, y) = tier(r);
        for side in [-1.0f32, 1.0] {
            let n = 13 + r;
            for k in 0..n {
                let id = r * 97 + k * 7 + if side > 0.0 { 1000 } else { 0 };
                if (r + k * 2 + id) % GROUPS != part || dice(id + 300) > 0.93 {
                    continue;
                }
                let a = side * (0.36 + 1.02 * (k as f32 + 0.5 + 0.2 * (dice(id + 9) - 0.5)) / n as f32);
                viewer(&mut g, Transform::from_translation(from_back(a, radius, y + 0.12)).with_rotation(Quat::from_rotation_y(-a)).with_scale(Vec3::splat(1.0 + 0.12 * dice(id + 40))), id);
            }
        }
    }
    g
}

/// Todo lo que no se mueve ni es de oro: pared, gradas, escalinata, mostradores y luces fijas.
fn solids() -> Geo {
    let mut g = Geo::new();
    // Foso oscuro alrededor de la tarima.
    g.tex(Tex::Concrete).lathe(Vec3::NEG_Y * 0.06, &[(26.0, 0.0), (12.4, 0.0)], 72, hex(0x240a1c));
    // Pared de terciopelo con pliegues.
    let wall = 21.5;
    g.tex(Tex::Velvet).surface(420, 4, false, |u, v| {
        let a = (u * 2.0 - 1.0) * 2.3;
        let fold = 0.22 * (a * 58.0).sin() * (1.1 - 0.3 * v);
        from_back(a, wall + fold, v * 19.0 - 0.5)
    }, |p, n| {
        let d = Vec2::new(p.x, p.z - 2.0).normalize_or(Vec2::Y);
        let face = (-n.x * d.x - n.z * d.y).clamp(0.0, 1.0);
        mix(hex(0x33071f), hex(0x85143f), (face * 1.25 - 0.35).clamp(0.0, 1.0) * (1.0 - 0.035 * p.y.max(0.0)))
    });
    // Gradas de los dos palcos, con su antepecho y una línea de luz.
    for side in [-1.0f32, 1.0] {
        let arc = |v: f32| side * (0.32 + 1.12 * if side > 0.0 { v } else { 1.0 - v });
        for r in 0..TIERS {
            let (radius, y) = tier(r);
            let color = if r % 2 == 0 { hex(0x54153c) } else { hex(0x45102f) };
            g.tex(Tex::Velvet).surface(30, 1, false, |u, v| from_back(arc(u), radius - 0.62, y - 1.05 + v * 1.05), |_, _| color);
            g.surface(30, 1, false, |u, v| from_back(arc(u), radius - 0.62 + 1.25 * v, y), |_, _| lighten(color, 0.06));
        }
        let (radius, y) = tier(0);
        g.tex(Tex::Wood).surface(30, 1, false, |u, v| from_back(arc(u), radius - 0.72, v * (y + 0.55) - 0.1), |p, _| mix(hex(0x3c0a26), hex(0x7a1d46), (p.y / 1.9).clamp(0.0, 1.0)));
        g.tex(Tex::Lamp).surface(30, 1, false, |u, v| from_back(arc(u), radius - 0.75, y + 0.18 + 0.12 * v), |_, _| hex(0xffc87a));
    }
    // Columnas de luz entre el sol y los palcos.
    for a in [-1.5f32, -0.98, -0.47, 0.47, 0.98, 1.5] {
        let q = Quat::from_rotation_y(-a);
        let at = from_back(a, 20.6, 8.0);
        g.tex(Tex::Metal).block_q(at, q, Vec3::new(0.7, 8.6, 0.3), hex(0x2c0a22));
        for s in [-0.42f32, 0.42] {
            g.tex(Tex::Lamp).block_q(at + q * Vec3::new(s, 0.0, 0.32), q, Vec3::new(0.06, 8.2, 0.03), hex(0xff5f9e));
        }
        for k in 0..9 {
            g.tex(Tex::Lamp).ball(at + q * Vec3::new(0.0, k as f32 * 1.9 - 7.6, 0.36), 0.16, hex(0xffe2a0));
        }
    }
    stairs(&mut g);
    // El carril de las últimas bolas.
    g.tex(Tex::Velvet).rounded_box(Vec3::new(0.0, 0.42, drum::rack(0).z), Vec3::new(2.14, 0.2, 0.3), 0.1, hex(0x4a0f34));
    g
}

/// Escalinata del bombo, con luz bajo cada peldaño.
fn stairs(g: &mut Geo) {
    for (k, (r, y)) in STAIRS.into_iter().enumerate() {
        let low = if k == 0 { 0.0 } else { STAIRS[k - 1].1 };
        g.tex(Tex::Wood).cylinder(Vec3::new(0.0, low, 0.8), r, y - low, 0.04, [hex(0x8f1f4c), hex(0xa8295a), hex(0xc23a68)][k]);
        g.tex(Tex::Lamp).lathe(Vec3::new(0.0, low, 0.8), &[(r + 0.012, 0.05), (r + 0.012, 0.13)], 72, hex(0xffd68c));
    }
}

fn edges(g: &mut Geo) {
    for (r, y) in STAIRS {
        g.torus(Vec3::new(0.0, y - 0.02, 0.8), r, 0.055, Color::WHITE);
    }
}

const STAIRS: [(f32, f32); 3] = [(5.0, 0.36), (4.35, 0.7), (3.0, 1.0)];

/// Filos, cenefas y remates de oro.
fn trims() -> Geo {
    let mut g = Geo::new();
    edges(&mut g);
    g.torus(Vec3::new(0.0, 0.02, 1.0), 12.45, 0.16, Color::WHITE);
    for side in [-1.0f32, 1.0] {
        let (radius, y) = tier(0);
        for (dr, h) in [(-0.74, y + 0.58), (-0.76, y + 0.02), (-0.78, 0.08)] {
            let pts: Vec<Vec3> = (0..=26).map(|k| from_back(side * (0.32 + 1.12 * k as f32 / 26.0), radius + dr, h)).collect();
            g.tube(&pts, 0.075, Color::WHITE);
        }
        for a in [0.32f32, 1.44] {
            let at = from_back(side * a, radius - 0.76, 0.0);
            g.lathe(at, &[(0.24, 0.0), (0.24, 0.12), (0.15, 0.2), (0.13, y + 0.4), (0.2, y + 0.55), (0.2, y + 0.7), (0.0, y + 0.74)], 18, Color::WHITE);
            g.sphere(at + Vec3::Y * (y + 0.92), 0.22, Color::WHITE);
        }
    }
    for a in [-1.5f32, -0.98, -0.47, 0.47, 0.98, 1.5] {
        let q = Quat::from_rotation_y(-a);
        for s in [-0.72f32, 0.72] {
            g.block_q(from_back(a, 20.6, 8.0) + q * Vec3::new(s, 0.0, 0.3), q, Vec3::new(0.07, 8.6, 0.09), Color::WHITE);
        }
    }
    gilded(g)
}

/// Viga con los focos.
fn rig() -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Metal);
    for z in [-0.3f32, 0.3] {
        g.tube(&[Vec3::new(-13.0, 13.1, z), Vec3::new(13.0, 13.1, z)], 0.07, hex(0x2a1c30));
    }
    for k in 0..26 {
        let x = k as f32 - 12.5;
        g.tube(&[Vec3::new(x - 0.5, 13.1, -0.3), Vec3::new(x + 0.5, 13.1, 0.3)], 0.035, hex(0x2a1c30));
    }
    g
}

/// Mostrador de un concursante, con el frente de su color.
fn desk(c: Color, w: f32) -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Wood).rounded_box(Vec3::new(0.0, 0.5, 0.0), Vec3::new(w / 2.0 - 0.03, 0.5, 0.2), 0.06, darken(c, 0.12));
    g.rounded_box(Vec3::new(0.0, 1.04, 0.0), Vec3::new(w / 2.0, 0.05, 0.27), 0.045, hex(0x5a1236));
    g.tex(Tex::Lamp).block(Vec3::new(0.0, 0.93, 0.205), Vec3::new(w / 2.0 - 0.06, 0.03, 0.012), hex(0xffe2a0));
    g.append(&star(0.24, hex(0xffd25a)), Transform::from_xyz(0.0, 0.5, 0.22));
    g
}

fn floor_disc() -> Geo {
    let mut g = Geo::new();
    g.lathe(Vec3::ZERO, &[(12.5, 0.0), (0.0, 0.0)], 72, Color::WHITE);
    g.map_uv(|p| Vec2::new(p.x, p.z) / 25.0 + 0.5);
    g
}

fn sun_disc() -> Geo {
    let mut g = Geo::new();
    g.surface(72, 1, true, |u, v| {
        let a = -u * TAU;
        Vec3::new(a.cos(), a.sin(), 0.0) * v * 8.6
    }, |_, _| Color::WHITE);
    g.map_uv(|p| Vec2::new(0.5 + p.x / 17.2, 0.5 - p.y / 17.2));
    g
}

/// Monta el plató vacío: sin bombo, sin cartones y sin concursantes.
pub fn set(kit: &mut Kit) -> Vec<Entity> {
    sunburst(kit);
    floor(kit);
    let (toy, rich) = (kit.mats.toy.clone(), gold(kit, false));
    let light = crate::minigames::decor::light_material(kit);
    let bulb = kit.material("bombilla", Color::WHITE, |_| vivid(3.0, 3.0, 3.0));
    let mut kids = vec![];
    let id = Transform::IDENTITY;
    macro_rules! put {
        ($mesh:expr, $mat:expr, $at:expr $(, $c:expr)*) => {{
            let mesh = $mesh;
            let e = kit.commands.spawn((Mesh3d(mesh), MeshMaterial3d($mat.clone()), $at)).id();
            $(kit.commands.entity(e).insert($c);)*
            kids.push(e);
        }};
    }
    let m = kit.cached("bingo: suelo", floor_disc);
    put!(m, FLOOR, Transform::from_xyz(0.0, 0.0, 1.0));
    let m = kit.cached("bingo: plató", solids);
    put!(m, toy, id, NotShadowCaster);
    let m = kit.cached("bingo: remates", trims);
    put!(m, rich, id, NotShadowCaster);
    let m = kit.cached("bingo: viga", rig);
    put!(m, toy, Transform::from_xyz(0.0, 0.0, -2.0), NotShadowCaster);

    // El gran sol, con su aro de oro y sus bombillas.
    let back = Vec3::new(0.0, 5.4, -10.5);
    let m = kit.cached("bingo: sol", sun_disc);
    put!(m, SUN, Transform::from_translation(back), Part::Sun(0.05), NotShadowCaster);
    let m = kit.cached("bingo: aro del sol", || {
        let mut g = Geo::new();
        let q = Quat::from_rotation_x(PI / 2.0);
        g.torus_oriented(Vec3::ZERO, q, 8.6, 0.24, Color::WHITE);
        g.torus_oriented(Vec3::Z * 0.1, q, 8.15, 0.07, Color::WHITE);
        gilded(g)
    });
    put!(m, rich, Transform::from_translation(back), NotShadowCaster);
    for part in 0..3 {
        let m = kit.cached_kind("bingo: luces del sol", part, || {
            let mut g = Geo::new();
            for k in (part..60).step_by(3) {
                let d = Vec2::from_angle(k as f32 / 60.0 * TAU);
                g.ball((d * 8.62).extend(0.26), 0.15, [hex(0xfff0b0), hex(0xff9ac8), hex(0xffc870)][part]);
            }
            g
        });
        put!(m, bulb, Transform::from_translation(back), Part::Bulb(part, 3), NotShadowCaster);
    }
    for part in 0..GROUPS {
        let m = kit.cached_kind("bingo: público", part, || crowd_part(part));
        put!(m, toy, id, Part::Crowd(part), NotShadowCaster);
    }

    // Rótulo: cinco bolas colgadas, una por letra.
    let sticker = kit.cached("letra de bingo", || drum::cap(1.014, 0.92));
    for (k, (_, c)) in LETTERS.into_iter().enumerate() {
        let m = kit.cached_kind("bola del rótulo", k, || {
            let mut g = Geo::new();
            g.tex(Tex::Plain).ellipsoid_res(Vec3::ZERO, Vec3::ONE, PLAYER_COLORS[c], 40, 26);
            g.torus_oriented(Vec3::Z * 0.94f32.cos(), Quat::from_rotation_x(PI / 2.0), 0.94f32.sin(), 0.04, hex(0xffd25a));
            g.tex(Tex::Metal).cylinder(Vec3::Y * 0.96, 0.2, 0.14, 0.03, hex(0xffd25a));
            g.tube(&[Vec3::Y * 1.1, Vec3::Y * 9.0], 0.025, hex(0x3a2030));
            g
        });
        let e = kit.commands.spawn((Mesh3d(m), MeshMaterial3d(toy.clone()), letter_at(k), Part::Letter(k), NotShadowCaster)).id();
        let mat = title(kit, k);
        let s = kit.commands.spawn((Mesh3d(sticker.clone()), MeshMaterial3d(mat), id, NotShadowCaster)).id();
        kit.adopt(e, &[s]);
        kids.push(e);
    }

    // Focos: la carcasa, y un haz que barre el escenario.
    let can = |c: Color| crate::minigames::decor::spotlight(c);
    for (k, x) in [-11.0f32, -6.6, -2.4, 2.4, 6.6, 11.0].into_iter().enumerate() {
        let c = [hex(0xffd08a), hex(0xff7ab8), hex(0x7ad8ff)][k % 3];
        let at = Vec3::new(x, 12.4, -2.0);
        let m = kit.cached_kind("bingo: foco", k % 3, || can(c));
        put!(m, toy, Transform::from_translation(at).with_scale(Vec3::splat(1.3)), NotShadowCaster);
        let m = kit.cached_kind("bingo: haz", k % 3, || beam(c, 13.5, 1.9));
        let base = Quat::from_rotation_z(-x * 0.035) * Quat::from_rotation_x(0.12);
        put!(m, light, Transform::from_translation(at).with_rotation(base), Part::Beam { base, phase: k as f32 }, NotShadowCaster);
    }
    let m = kit.cached("bingo: haz de la copa", || beam(hex(0xfff0c0), 11.5, 0.95));
    put!(m, light, Transform::from_xyz(0.0, 12.6, 3.2), Part::Spot, NotShadowCaster, Visibility::Hidden);
    kids.push(crate::sky::dome(kit, hex(0x2a0618), hex(0x0c0210)));
    // Contraluz rosa y azul para las siluetas, y un relleno cálido desde el público.
    for (at, c, power, range) in [(Vec3::new(-8.0, 9.0, -6.5), hex(0xff6aa8), 2_200_000.0, 22.0), (Vec3::new(8.0, 9.0, -6.5), hex(0x6ac0ff), 1_900_000.0, 22.0), (Vec3::new(0.0, 6.5, 8.0), hex(0xffe0b8), 700_000.0, 16.0)] {
        kids.push(kit.commands.spawn((PointLight { color: c, intensity: power, range, radius: 0.6, shadows_enabled: false, ..default() }, Transform::from_translation(at))).id());
    }
    kids
}

fn letter_at(k: usize) -> Transform {
    let x = k as f32 - 2.0;
    Transform::from_xyz(x * 1.72, 9.66 - 0.13 * x * x, -1.0).with_scale(Vec3::splat(0.78)).with_rotation(Quat::from_rotation_y(-x * 0.05))
}

/// Los mostradores de los concursantes.
pub fn desks(kit: &mut Kit, n: usize) -> Vec<Entity> {
    (0..n)
        .map(|i| {
            let at = seat(i, n, 1.0);
            let side = if i.is_multiple_of(2) { n.div_ceil(2) } else { n / 2 };
            let w = (404.0 / side as f32).min(132.0) * pixel(SEATS_AT);
            kit.toy(desk(PLAYER_COLORS[i], w - 0.06), Transform::from_xyz(at.x, 0.0, at.z + 0.62))
        })
        .collect()
}

// ---------------------------------------------------------------- Movimiento

/// Cuánta emoción hay en el plató, de 0 a 1.
fn thrill(g: &Bingo) -> f32 {
    match g.step {
        Step::Won => 1.0,
        Step::Spin => 0.65,
        Step::Show if (REVEAL..REVEAL + 1.4).contains(&g.t) && !g.hit.is_empty() => 0.9,
        Step::Show | Step::Warn => 0.45,
        _ => 0.2,
    }
}

/// Bombo, bolas, luces y público.
pub fn animate(time: Res<Time>, g: Res<Bingo>, party: Res<Party>, mut away: Local<f32>, mut cage: ResMut<Cage>, mut commands: Commands, mut mood: ResMut<Mood>, mut q: Query<(Entity, &Part, &mut Transform, &mut Visibility)>) {
    let (t, dt) = (time.elapsed_secs(), time.delta_secs());
    let spinning = g.step == Step::Spin;
    // A media carrera se llama a la bola; entonces el bombo ya va frenando.
    let want = match g.step {
        Step::Spin if g.t < CALL => FAST,
        Step::Won => FAST * 1.05,
        _ => IDLE,
    };
    if spinning && g.t >= CALL && cage.called.is_none() && cage.bodies.iter().any(|b| b.id == g.drawn) {
        cage.call(g.drawn);
    }
    if cage.bodies.iter().any(|b| b.id < g.drawn) {
        (0..g.drawn).for_each(|id| cage.take(id));
    }
    cage.run(dt, want);
    // Suspense: se apaga el plató y solo queda luz sobre la copa.
    let hush = spinning && g.t > CALL + 0.25 || g.step == Step::Show && g.t < REVEAL && g.by.is_none();
    let look = if hush { HUSH } else { FIESTA };
    if mood.want != look {
        mood.want = look;
    }
    let heat = thrill(&g);
    // El rótulo se recoge al telar mientras hay un cartel: ocupan el mismo sitio.
    let up = (party.line().is_some() || g.step == Step::Choose) as u8 as f32;
    *away += (up - *away) * (1.0 - (-7.0 * dt).exp());
    for (e, p, mut at, mut seen) in &mut q {
        match *p {
            Part::Cage => at.rotation = Quat::from_rotation_z(cage.angle),
            Part::Cog(off) => at.rotation = Quat::from_rotation_z(-cage.angle * 4.0 + off),
            Part::Loose(id) => match cage.bodies.iter().find(|b| b.id == id) {
                Some(b) => (at.translation, at.rotation) = (DRUM + b.p, b.q),
                None => commands.entity(e).despawn(),
            },
            Part::Bulb(k, of) => {
                let pace = 2.5 + 10.0 * heat;
                let on = if g.step == Step::Won && (t * 1.3).fract() < 0.4 { ((t * 7.0) as usize).is_multiple_of(2) } else { (t * pace) as usize % of != k };
                seen.set_if_neq(if on { Visibility::Inherited } else { Visibility::Hidden });
            }
            Part::Rays => {
                let on = g.step == Step::Show && g.t >= REVEAL - 0.12;
                let big = if matches!(g.ball(), Some(Ball::Minigame)) { 2.35 } else { 1.9 };
                let s = at.scale.x + ((on as u8) as f32 * big - at.scale.x) * (1.0 - (-9.0 * dt).exp());
                at.scale = Vec3::splat(s.max(0.001));
                at.rotation = Quat::from_rotation_z(t * 0.5);
            }
            Part::Sun(speed) => at.rotate_local_z(speed * (1.0 + 7.0 * heat * heat) * dt),
            Part::Crowd(k) => {
                // De normal se mecen; con la emoción saltan, cada grupo a su compás.
                let phase = t * (2.6 + 5.0 * heat) + k as f32 * 1.7;
                at.translation.y = (0.03 + 0.34 * heat.powi(3)) * phase.sin().abs();
                at.translation.x = 0.05 * (t * 1.1 + k as f32).sin();
            }
            Part::Beam { base, phase } => {
                let s = 0.35 + 1.2 * heat;
                at.rotation = base * Quat::from_euler(EulerRot::XYZ, 0.1 * (t * s + phase * 1.9).sin(), 0.0, 0.16 * (t * s * 0.8 + phase * 2.4).sin());
            }
            Part::Spot => {
                seen.set_if_neq(if hush { Visibility::Inherited } else { Visibility::Hidden });
            }
            Part::Letter(k) => {
                let home = letter_at(k);
                let wave = (t * (1.4 + 5.0 * heat) - k as f32 * 0.7).sin();
                at.translation = home.translation + Vec3::Y * ((0.03 + 0.12 * heat * heat) * wave + 3.4 * *away);
                at.rotation = home.rotation * Quat::from_rotation_z((0.04 + 0.1 * heat) * (t * 1.7 + k as f32 * 0.9).sin());
            }
        }
    }
}

/// Las bolas que ya han salido: la última hace su número y las otras esperan en el carril.
pub fn drawn(time: Res<Time>, g: Res<Bingo>, mut commands: Commands, mut q: Query<(Entity, &Drawn, &mut Transform)>) {
    let ease = 1.0 - (-7.0 * time.delta_secs()).exp();
    for (e, d, mut at) in &mut q {
        let last = d.0 + 1 == g.drawn;
        let front = last && matches!(g.step, Step::Show | Step::Warn | Step::Launch);
        if front {
            *at = drum::hero(if g.step == Step::Show { g.t } else { 60.0 + g.t });
            continue;
        }
        // En cuanto hay otra delante, se corre un hueco.
        let ahead = g.drawn.saturating_sub(d.0 + 1);
        let k = ahead - usize::from(ahead > 0 && matches!(g.step, Step::Show | Step::Warn | Step::Launch | Step::Prize | Step::Mark));
        let goal = drum::rack(k.min(drum::RACK));
        let far = at.translation.distance(goal);
        at.translation = at.translation.lerp(goal, ease);
        // Cae rodando hasta su hueco.
        at.rotation = at.rotation.slerp(Quat::from_rotation_y(0.0) * Quat::from_rotation_z(far * 1.6), ease);
        let r = if k >= drum::RACK { 0.0 } else { BALL };
        at.scale = Vec3::splat(at.scale.x + (r - at.scale.x) * ease);
        if at.scale.x < 0.02 {
            commands.entity(e).despawn();
        }
    }
}

// ---------------------------------------------------------------- Foto de la tarjeta

/// La portada: el bombo lleno de caras, un cartón a un lado y, al otro, dos concursantes que celebran la
/// bola que acaba de salir.
pub fn miniature(kit: &mut Kit, kids: &mut Vec<Entity>) -> crate::booth::View {
    use crate::booth::{cast_mug, dressed};
    let (toy, rich) = (kit.mats.toy.clone(), gold(kit, false));
    let id = Transform::IDENTITY;
    // Fondo: el sol de rayos, que lo llena todo, y el suelo del escenario.
    sunburst(kit);
    floor(kit);
    let sun = cards::matte(kit, SUN);
    let m = kit.cached("bingo: sol", sun_disc);
    kids.push(kit.commands.spawn((Mesh3d(m), MeshMaterial3d(sun), Transform::from_xyz(0.0, 4.7, -7.0).with_scale(Vec3::splat(1.75)))).id());
    let m = kit.cached("bingo: suelo", floor_disc);
    kids.push(kit.commands.spawn((Mesh3d(m), MeshMaterial3d(FLOOR), Transform::from_xyz(0.0, 0.0, 1.0).with_scale(Vec3::new(1.4, 1.0, 1.0)))).id());
    let m = kit.cached("bingo: escalinata", || {
        let mut g = Geo::new();
        stairs(&mut g);
        g
    });
    kids.push(kit.commands.spawn((Mesh3d(m), MeshMaterial3d(toy), id)).id());
    let m = kit.cached("bingo: filos", || {
        let mut g = Geo::new();
        edges(&mut g);
        gilded(g)
    });
    kids.push(kit.commands.spawn((Mesh3d(m), MeshMaterial3d(rich), id)).id());

    // Bombo con bolas de verdad y la que ha salido, delante.
    let mugs: Vec<Mug> = (0..16).map(|i| cards::mug(kit, cast_mug(i))).collect();
    let mugs: Vec<Mug> = mugs.into_iter().map(|m| Mug { card: cards::matte(kit, m.card), ball: cards::matte(kit, m.ball) }).collect();
    let balls: Vec<Ball> = (0..60).map(|k| if k % 12 == 4 { Ball::Minigame } else { Ball::Face((k * 7 % 16) as u8) }).collect();
    let mut cage = Cage::default();
    cage.fill(0..balls.len());
    // Casi todas posan para la foto, con la cara hacia delante.
    for (k, b) in cage.bodies.iter_mut().enumerate() {
        let a = k as f32 * 2.4;
        b.q = Quat::from_euler(EulerRot::YXZ, 0.45 * a.sin(), 0.35 * (a * 1.7).cos(), 0.4 * (a * 0.6).sin());
    }
    kids.extend(drum::build(kit, &cage, &mugs, &balls));
    kids.push(drum::ball(kit, &mugs, Ball::Face(3), Transform::from_xyz(0.0, 2.2, 6.2).with_scale(Vec3::splat(1.12)).with_rotation(Quat::from_rotation_x(-0.05))));

    // En la tarjeta todo esto mide un dedo: pocas cosas y grandes. Un cartón a medio sellar a la
    // izquierda y los concursantes a la derecha, por debajo del rótulo de los minutos.
    let plate = cards::plate(kit, cards::SHOWN, "BINGO", PLAYER_COLORS[0]);
    let plate = cards::matte(kit, plate);
    let g = Bingo { cards: vec![std::array::from_fn(|k| ((5 + k * 3) % 16) as u8)], marks: vec![0b0010_0100_1010_0001], mugs, plates: vec![plate], ..default() };
    for e in cards::build(kit, &g, 1, false, true) {
        kit.commands.entity(e).insert(Transform::from_xyz(-5.15, 4.6, 1.7).with_scale(Vec3::splat(0.93)).with_rotation(Quat::from_rotation_z(0.06)));
        kids.push(e);
    }
    for (at, scale, who, pose) in [(Vec3::new(4.75, 0.0, 2.9), 2.05f32, 0, Anim::Fist), (Vec3::new(6.35, 0.0, 1.7), 1.95, 11, Anim::Applaud)] {
        kids.push(kit.avatar_playing(&dressed(who, if who == 0 { 0 } else { 3 }), Transform::from_translation(at).with_scale(Vec3::splat(scale)).with_rotation(Quat::from_rotation_y(-0.35)), pose, 0.27));
    }
    (Vec3::new(0.0, 4.2, 17.5), Vec3::new(0.0, 3.8, 0.0), 0.625, hex(0x5a0c34))
}

#[cfg(test)]
mod tests {
    use super::super::drum::HERO;
    use super::*;

    /// Punto del lienzo en el que se ve `p` en el plano general.
    fn project(p: Vec3) -> Vec2 {
        let f = (WIDE.1 - WIDE.0).normalize();
        let up = Vec3::X.cross(f);
        let d = p - WIDE.0;
        Vec2::new(640.0 + d.x / pixel(d.dot(f)), 360.0 - d.dot(up) / pixel(d.dot(f)))
    }

    fn on_screen(at: Transform) -> Rect {
        let half = CARD / 2.0;
        [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)]
            .map(|(x, y)| project(at.transform_point(Vec3::new(half.x * x, half.y * y, 0.1))))
            .into_iter()
            .map(|p| Rect::from_corners(p, p))
            .reduce(|a, b| a.union(b))
            .unwrap()
    }

    #[test]
    fn every_card_is_whole_and_nothing_covers_it() {
        // Lo que ocupa la pantalla por encima: el cartel, el rótulo de la bola y los botones.
        let taken = [Rect::new(RIBBON.0, 0.0, RIBBON.0 + RIBBON.2, RIBBON.1 + RIBBON.3), Rect::new(0.0, 0.0, 220.0, 66.0), Rect::new(1160.0, 0.0, 1280.0, 64.0)];
        for n in 2..=8 {
            let all: Vec<Rect> = (0..n).map(|i| on_screen(board_at(i, n))).collect();
            for (i, r) in all.iter().enumerate() {
                assert!(r.min.x >= 6.0 && r.max.x <= 1274.0 && r.min.y >= 6.0 && r.max.y <= 592.0, "{n}: el cartón {i} se sale: {r:?}");
                assert!(taken.iter().chain(&all[..i]).all(|o| r.intersect(*o).is_empty()), "{n}: el cartón {i} se pisa con algo: {r:?}");
                // Las caras, legibles desde el sofá: una casilla nunca baja de 40 puntos.
                assert!(r.height() / CARD.y >= 40.0, "{n}: {}", r.height() / CARD.y);
                // Y el bombo y la bola grande caben en medio.
                let hero = HERO_R_PX;
                assert!(r.max.x < 640.0 - hero || r.min.x > 640.0 + hero, "{n}: la bola tapa el cartón {i}");
            }
            // Los concursantes, por debajo de los cartones y dentro del plano.
            for i in 0..n {
                for scale in [0.92, 1.08, 1.16] {
                    let head = project(seat(i, n, scale) + Vec3::Y * 1.8 * scale);
                    assert!(head.y > 594.0 && head.y < 640.0 && head.x > 30.0 && head.x < 1250.0, "{n}, {i}: {head}");
                }
            }
        }
    }

    const HERO_R_PX: f32 = 190.0;

    #[test]
    fn the_big_ball_fits_between_the_cards() {
        let edge = project(HERO + Vec3::X * drum::HERO_R * 1.17);
        assert!(edge.x - 640.0 < HERO_R_PX, "{edge}");
        assert!(project(HERO + Vec3::Y * drum::HERO_R * 1.1).y > RIBBON.1 + RIBBON.3);
        assert!((project(unproject(Vec2::new(200.0, 500.0), 15.0)) - Vec2::new(200.0, 500.0)).length() < 0.1);
    }
}
