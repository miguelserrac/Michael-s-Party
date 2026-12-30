//! El plató de La rueda de la suerte: un tambor horizontal que gira alrededor de la tarima
//! donde están los jugadores, bajo arcos dorados, una corona y el marcador luminoso del bote,
//! con la ciudad de noche detrás. Aquí solo hay decorado: `Show` dice cómo debe estar.

use std::f32::consts::{PI, TAU};

use bevy::asset::uuid_handle;
use bevy::light::NotShadowCaster;
use bevy::math::Affine2;
use bevy::prelude::*;
use bevy::render::render_resource::Face;

use super::spin_off::{cells, plates};
use crate::geo::*;
use crate::kit::Kit;
use crate::minigames::decor::{beam, dice, light_material, star};
use crate::sky::Look;
use crate::state::PLAYER_COLORS;
use crate::textures::{Tex, lettering, outline, rounded_rect, shaded};

// ---------------------------------------------------------------- Medidas

/// Altura de la tarima sobre la que están los jugadores, y su radio.
pub const DECK: f32 = 3.86;
const DECK_R: f32 = 4.5;
/// Panel de delante del tambor: radio y altura por abajo y por arriba.
const FRONT: [(f32, f32); 2] = [(7.2, 1.15), (6.95, 3.02)];
/// Cara de arriba del tambor: por fuera y por dentro.
const TOP: [(f32, f32); 2] = [(6.8, 3.2), (4.98, 3.8)];
/// Radio de la pantalla curva del fondo, y su altura por abajo y por arriba.
const BAND_R: f32 = 16.0;
const BAND: (f32, f32) = (7.2, 11.2);
/// Sectores del tambor dorado del golpe de suerte.
pub const LUCKY_SECTORS: usize = 24;
/// Cuál de los tambores es el del golpe de suerte; los demás son las fases de la partida.
pub const LUCKY: usize = 4;
/// Suelo de la ciudad, muy por debajo de la azotea del plató.
const CITY: f32 = -24.0;

/// Noche de gala: contraluz violeta, luz principal cálida y mucha oscuridad alrededor.
pub const GALA: Look = Look {
    sun: hex(0xffeed6),
    lux: 7_400.0,
    ambient: hex(0xb9a8ff),
    brightness: 620.0,
    haze: hex(0x2a1558),
    fog: (55.0, 190.0),
    tint: Color::WHITE,
    graded: true,
    reach: 95.0,
};

/// Plano general, con el tambor entero y el marcador del fondo.
pub const WIDE: (Vec3, Vec3, f32) = (Vec3::new(0.0, 8.8, 23.4), Vec3::new(0.0, 5.75, 0.0), 0.745);
/// Desde abajo y de frente: la corona, los arcos y el tambor.
pub const FACADE: (Vec3, Vec3, f32) = (Vec3::new(0.0, 3.4, 26.0), Vec3::new(0.0, 6.6, 0.0), 0.62);

/// Descenso de la presentación, de los rascacielos a la puerta del plató.
const FLIGHT: [(Vec3, Vec3); 5] = [
    (Vec3::new(-46.0, 31.0, -14.0), Vec3::new(0.0, 6.0, 0.0)),
    (Vec3::new(-43.0, 27.0, 14.0), Vec3::new(0.0, 8.0, 0.0)),
    (Vec3::new(-22.0, 18.0, 30.0), Vec3::new(0.0, 9.0, 0.0)),
    (Vec3::new(-5.0, 7.0, 31.0), Vec3::new(0.0, 7.2, 0.0)),
    (FACADE.0, FACADE.1),
];

/// Dónde está la cámara a lo largo del descenso; `k` va de 0 a 1.
pub fn flight(k: f32) -> (Vec3, Vec3) {
    let k = k.clamp(0.0, 1.0);
    let n = FLIGHT.len() - 1;
    let x = k * k * (3.0 - 2.0 * k) * n as f32;
    let i = (x as usize).min(n - 1);
    let f = x - i as f32;
    let p = |j: isize| FLIGHT[(i as isize + j).clamp(0, n as isize) as usize];
    let curve = |a: Vec3, b: Vec3, c: Vec3, d: Vec3| 0.5 * (2.0 * b + (c - a) * f + (2.0 * a - 5.0 * b + 4.0 * c - d) * f * f + (3.0 * b - a - 3.0 * c + d) * f * f * f);
    (curve(p(-1).0, p(0).0, p(1).0, p(2).0), curve(p(-1).1, p(0).1, p(1).1, p(2).1))
}

// ---------------------------------------------------------------- Sector y ángulo

/// Giro del tambor cuando su rueda ha avanzado `angle`: los números altos vienen por la derecha.
pub fn turned(angle: f32) -> Quat {
    Quat::from_rotation_y(-angle)
}

/// Dónde está el centro del sector `k` de `n` en el propio tambor, desde el frente hacia la
/// derecha.
pub fn azimuth(k: usize, n: usize) -> f32 {
    (k as f32 + 0.5) / n as f32 * TAU
}

/// Punto a `r` del centro, en la dirección `a` contada desde el frente hacia la derecha.
fn around(a: f32, r: f32, y: f32) -> Vec3 {
    Vec3::new(a.sin() * r, y, a.cos() * r)
}

// ---------------------------------------------------------------- Lo que se enseña

/// Cómo tiene que estar el plató. Lo escribe la partida y `animate` lo cumple poco a poco.
#[derive(Resource)]
pub struct Show {
    /// Tambor que toca y tambor que se ve; al cambiar se pliega y sale el otro.
    pub drum: usize,
    shown: usize,
    squash: f32,
    /// Giro de la rueda de la partida y de la del golpe de suerte.
    pub angle: f32,
    pub small: f32,
    pub spinning: bool,
    /// Sector que acaba de salir: parpadea.
    pub flash: Option<usize>,
    pub pot: i64,
    counted: f32,
    /// Fiesta: las luces corren más.
    pub party: bool,
    /// El bote, también en la pantalla del fondo: cuando la marquesina queda fuera de plano.
    pub big: bool,
    /// Inclinación y largo de la palanca, y cuánto ha salido del suelo.
    pub lever: (f32, f32),
    /// Si hace falta la palanca.
    pub pullable: bool,
    lever_up: f32,
    /// Lengüeta del puntero: ángulo y velocidad.
    tongue: (f32, f32),
    /// Lo que ha corrido el dibujo de la pantalla del fondo.
    scroll: f32,
}

impl Default for Show {
    fn default() -> Self {
        Self::new(0, 500)
    }
}

impl Show {
    pub fn new(drum: usize, pot: i64) -> Self {
        Self { drum, shown: drum, squash: 1.0, angle: 0.0, small: 0.0, spinning: false, flash: None, pot, counted: pot as f32, party: false, big: false, lever: (LEVER_REST, LEVER.1), pullable: false, lever_up: 0.0, tongue: (0.0, 0.0), scroll: 0.0 }
    }

    fn now(&self) -> f32 {
        if self.shown == LUCKY { self.small } else { self.angle }
    }
}

/// Cada cosa del plató que se mueve o cambia.
#[derive(Component, Clone, Copy)]
pub enum Piece {
    /// Tambor: paneles o armazón de oro, del derecho o en el reflejo del suelo.
    Drum { gold: bool, mirror: bool },
    /// Asideros de la tarima, que giran con él.
    Posts,
    /// La palanca del tambor dorado: 0 su zócalo, 1 el brazo y 2 la bola.
    Lever(u8),
    Pointer,
    /// Bombillas que se encienden por turnos.
    Chase(usize, usize),
    /// Cifra del bote: su hueco y si es la de la marquesina.
    Digit(usize, bool),
    /// «Bote:».
    Label(bool),
    /// Hueco oscuro del bote en la pantalla del fondo.
    Shade,
    /// Foco que barre el cielo.
    Beam(f32),
    Turn(Vec3, f32),
    Flash,
    Twinkle(usize),
    Comet,
}

// ---------------------------------------------------------------- Láminas pintadas

const SHEET: Handle<StandardMaterial> = uuid_handle!("0d4c11aa-6f0b-4e55-8b1c-9a5f3e7d1001");
const SHEET_IMAGE: Handle<Image> = uuid_handle!("0d4c11aa-6f0b-4e55-8b1c-9a5f3e7d1002");
const SHEET_MIRROR: Handle<StandardMaterial> = uuid_handle!("0d4c11aa-6f0b-4e55-8b1c-9a5f3e7d1003");
const GLYPHS: Handle<StandardMaterial> = uuid_handle!("0d4c11aa-6f0b-4e55-8b1c-9a5f3e7d1004");
const GLYPHS_IMAGE: Handle<Image> = uuid_handle!("0d4c11aa-6f0b-4e55-8b1c-9a5f3e7d1005");
const SCREEN: Handle<StandardMaterial> = uuid_handle!("0d4c11aa-6f0b-4e55-8b1c-9a5f3e7d1006");
const SCREEN_IMAGE: Handle<Image> = uuid_handle!("0d4c11aa-6f0b-4e55-8b1c-9a5f3e7d1007");
const TILES: Handle<StandardMaterial> = uuid_handle!("0d4c11aa-6f0b-4e55-8b1c-9a5f3e7d1008");
const TILES_IMAGE: Handle<Image> = uuid_handle!("0d4c11aa-6f0b-4e55-8b1c-9a5f3e7d1009");
const EMBLEM: Handle<StandardMaterial> = uuid_handle!("0d4c11aa-6f0b-4e55-8b1c-9a5f3e7d100a");
const EMBLEM_IMAGE: Handle<Image> = uuid_handle!("0d4c11aa-6f0b-4e55-8b1c-9a5f3e7d100b");
const WINDOWS: Handle<StandardMaterial> = uuid_handle!("0d4c11aa-6f0b-4e55-8b1c-9a5f3e7d100c");
const WINDOWS_IMAGE: Handle<Image> = uuid_handle!("0d4c11aa-6f0b-4e55-8b1c-9a5f3e7d100d");

/// Lo que se pinta en un sector: por arriba, por delante y en qué color.
pub struct Plate {
    pub top: String,
    pub front: Vec<String>,
    pub color: Color,
    pub rainbow: bool,
}

pub(super) fn rgb(c: Color) -> Vec3 {
    let c = c.to_srgba();
    Vec3::new(c.red, c.green, c.blue)
}

pub(super) fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Un texto convertido en mapa de distancias, para rellenarlo, contornearlo y darle sombra sin
/// volver a recorrer las letras. La mayúscula mide 1 de alto.
pub(super) struct Word {
    half: Vec2,
    n: (usize, usize),
    d: Vec<f32>,
    /// Medio ancho de las letras.
    pub(super) wide: f32,
}

impl Word {
    const STEP: f32 = 1.0 / 44.0;
    const EDGE: f32 = 0.3;

    pub(super) fn new(text: &str) -> Self {
        let glyphs: Vec<_> = lettering(text, 1.0).into_iter().map(|g| {
            let (lo, hi) = g.iter().flatten().fold((Vec2::splat(99.0), Vec2::splat(-99.0)), |(a, b), p| (a.min(*p), b.max(*p)));
            (g, lo - Self::EDGE, hi + Self::EDGE)
        }).collect();
        let half = glyphs.iter().fold(Vec2::ONE, |h, (_, lo, hi)| h.max(lo.abs()).max(hi.abs()));
        let n = ((half.x * 2.0 / Self::STEP) as usize + 2, (half.y * 2.0 / Self::STEP) as usize + 2);
        let d = (0..n.0 * n.1).map(|i| {
            let p = Vec2::new((i % n.0) as f32, (i / n.0) as f32) * Self::STEP - half;
            glyphs.iter().filter(|(_, lo, hi)| p.cmpge(*lo).all() && p.cmple(*hi).all()).map(|(g, ..)| outline(p, g)).fold(Self::EDGE, f32::min)
        }).collect();
        Self { half, n, d, wide: half.x - Self::EDGE }
    }

    /// Distancia al borde de las letras, negativa por dentro.
    pub(super) fn at(&self, p: Vec2) -> f32 {
        let q = (p + self.half) / Self::STEP;
        if q.min_element() < 0.0 || q.x >= (self.n.0 - 1) as f32 || q.y >= (self.n.1 - 1) as f32 {
            return Self::EDGE;
        }
        let (x, y) = (q.x as usize, q.y as usize);
        let (fx, fy) = (q.x - x as f32, q.y - y as f32);
        let v = |dx: usize, dy: usize| self.d[(y + dy) * self.n.0 + x + dx];
        (v(0, 0) * (1.0 - fx) + v(1, 0) * fx) * (1.0 - fy) + (v(0, 1) * (1.0 - fx) + v(1, 1) * fx) * fy
    }
}

/// Casillas de la lámina de los sectores: las de delante en la mitad de arriba y las de la cara
/// superior en la de abajo.
const COLS: usize = 5;
const ROWS: usize = 6;
/// Lo que mide de verdad cada cara, para que las letras no salgan estiradas.
const FRONT_SIZE: Vec2 = Vec2::new(2.0, 1.88);
const TOP_SIZE: Vec2 = Vec2::new(1.68, 1.84);

/// Esquina y tamaño, de 0 a 1, de una casilla de la lámina.
fn cell(k: usize, top: bool) -> (Vec2, Vec2) {
    let size = Vec2::new(1.0 / COLS as f32, 1.0 / ROWS as f32);
    (Vec2::new((k % COLS) as f32, (k / COLS + if top { ROWS / 2 } else { 0 }) as f32) * size, size)
}

struct Drawn {
    lines: Vec<(Word, f32, f32)>,
    size: Vec2,
    color: Vec3,
    rainbow: bool,
}

impl Drawn {
    fn new(lines: &[String], size: Vec2, tallest: f32, p: &Plate) -> Self {
        let words: Vec<Word> = lines.iter().map(|l| Word::new(l)).collect();
        let heights: Vec<f32> = words.iter().map(|w| (size.x * 0.4 / w.wide).min(tallest / (0.35 + 0.65 * lines.len() as f32))).collect();
        const GAP: f32 = 0.2;
        let total = heights.iter().sum::<f32>() + GAP * (lines.len() - 1) as f32;
        let mut y = total / 2.0;
        let lines = words.into_iter().zip(heights).map(|(w, h)| {
            let at = y - h / 2.0;
            y -= h + GAP;
            (w, at, h)
        }).collect();
        Self { lines, size, color: rgb(p.color), rainbow: p.rainbow }
    }

    /// Color en un punto de la casilla, de 0 a 1 con Y hacia abajo.
    fn paint(&self, uv: Vec2, px: f32) -> Vec3 {
        let q = (uv - 0.5) * Vec2::new(1.0, -1.0) * self.size;
        let up = 1.0 - uv.y;
        let a = q.x.atan2(q.y + 0.1);
        let base = if self.rainbow { rgb(Color::hsl((a / TAU * 360.0 + 200.0).rem_euclid(360.0), 0.95, 0.56)) } else { self.color };
        // Más claro por arriba, con unos rayos muy suaves que salen del centro.
        let mut c = base * (0.62 + 0.42 * smooth(0.0, 1.0, up)) + Vec3::splat(0.1 * smooth(0.55, 1.0, up));
        c *= 1.0 + 0.07 * (a * 12.0).sin().signum() * smooth(0.2, 0.7, q.length());
        // Bisel.
        let edge = -rounded_rect(q, self.size / 2.0, 0.05);
        c = c.lerp(if q.y + q.x * 0.4 > 0.0 { Vec3::ONE } else { base * 0.3 }, 0.5 * (1.0 - smooth(0.015, 0.075, edge)));
        let cover = |d: f32| (0.5 - d / px).clamp(0.0, 1.0);
        let dark = base * 0.16 + Vec3::new(0.05, 0.02, 0.08);
        for (w, y, h) in &self.lines {
            let d = |o: Vec2| w.at((q - Vec2::new(0.0, *y) - o) / h) * h;
            c = c.lerp(dark, 0.55 * smooth(0.12, -0.02, d(Vec2::new(0.035, -0.06))));
            let d = d(Vec2::ZERO);
            c = c.lerp(dark, cover(d - 0.065 * h.clamp(0.5, 0.8) / 0.7));
            let tone = ((q.y - y) / h + 0.5).clamp(0.0, 1.0);
            c = c.lerp(Vec3::ONE.lerp(base.lerp(Vec3::ONE, 0.7), 1.0 - smooth(0.1, 0.65, tone)), cover(d));
        }
        c
    }
}

/// Material de los paneles, con los rótulos para una partida de `n`.
fn sheet(kit: &mut Kit, n: usize, repaint: bool) {
    if kit.materials.contains(&SHEET) && !repaint {
        return;
    }
    let plates = plates(n);
    let draw = |top: bool| -> Vec<Drawn> {
        plates.iter().map(|p| if top { Drawn::new(std::slice::from_ref(&p.top), TOP_SIZE, 0.44, p) } else { Drawn::new(&p.front, FRONT_SIZE, 0.78, p) }).collect()
    };
    let drawn = [draw(false), draw(true)];
    let image = shaded(2048, false, |uv| {
        let at = uv * Vec2::new(COLS as f32, ROWS as f32);
        let (x, y) = (at.x as usize, at.y as usize);
        let top = y >= ROWS / 2;
        let d = &drawn[top as usize];
        d[((y % (ROWS / 2)) * COLS + x) % d.len()].paint(at.fract(), 0.006).extend(1.0)
    });
    kit.images.insert(&SHEET_IMAGE, image).ok();
    for (id, side, glow) in [(&SHEET, Face::Back, 0.42), (&SHEET_MIRROR, Face::Front, 0.3)] {
        let m = StandardMaterial { base_color_texture: Some(SHEET_IMAGE), emissive_texture: Some(SHEET_IMAGE), emissive: LinearRgba::rgb(glow, glow, glow), perceptual_roughness: 0.74, reflectance: 0.2, cull_mode: Some(side), ..default() };
        kit.materials.insert(id, m).ok();
    }
}

/// Luz propia por encima de 1: con el revelado de cine, el blanco corriente se queda gris.
pub(super) fn vivid(r: f32, g: f32, b: f32) -> StandardMaterial {
    StandardMaterial { base_color: Color::LinearRgba(LinearRgba::rgb(r, g, b)), unlit: true, fog_enabled: false, ..default() }
}

/// Puntos luminosos de una pantalla: posición en su punto y centro del punto.
fn dots(uv: Vec2, n: Vec2) -> (f32, Vec2) {
    let q = uv * n;
    ((q.fract() - 0.5).length(), (q.floor() + 0.5) / n)
}

/// Cifras y «Bote:» en puntos de luz, en una lámina de 4×4.
fn glyphs(kit: &mut Kit) {
    if kit.materials.contains(&GLYPHS) {
        return;
    }
    let digits: Vec<Word> = (0..10).map(|d| Word::new(&d.to_string())).collect();
    let label = Word::new("Bote:");
    let image = shaded(1024, false, |uv| {
        let (r, at) = dots(uv, Vec2::splat(88.0));
        let c = at * 4.0;
        let (x, y) = (c.x as usize, c.y as usize);
        let k = y * 4 + x;
        // Cada casilla mide 1,4 × 2,2: las letras se pintan ya con esa proporción.
        let (d, tone, tint) = if y == 3 {
            let q = Vec2::new((at.x - 0.5) * 5.6, (0.5 - c.y.fract()) * 2.2);
            (label.at(q / 1.5), q.y / 1.5 + 0.5, [Vec3::new(1.0, 0.45, 0.08), Vec3::new(1.0, 0.92, 0.5)])
        } else if k < 10 {
            let q = Vec2::new((c.x.fract() - 0.5) * 1.4, (0.5 - c.y.fract()) * 2.2);
            (digits[k].at(q / 1.72), q.y / 1.72 + 0.5, [Vec3::new(0.1, 0.42, 1.0), Vec3::new(0.7, 0.95, 1.0)])
        } else {
            (1.0, 0.0, [Vec3::ZERO; 2])
        };
        let on = 1.0 - smooth(-0.02, 0.05, d);
        (tint[0].lerp(tint[1], tone.clamp(0.0, 1.0)) * on * (0.35 + 0.65 * smooth(0.52, 0.34, r))).extend(1.0)
    });
    kit.images.insert(&GLYPHS_IMAGE, image).ok();
    let m = StandardMaterial { base_color: Color::LinearRgba(LinearRgba::rgb(4.2, 4.2, 4.2)), base_color_texture: Some(GLYPHS_IMAGE), unlit: true, fog_enabled: false, alpha_mode: AlphaMode::Add, depth_bias: 60.0, ..default() };
    kit.materials.insert(&GLYPHS, m).ok();
}

/// Dibujo que corre por la pantalla del fondo: rombos y destellos en puntos de luz.
fn screen(kit: &mut Kit) {
    if kit.materials.contains(&SCREEN) {
        return;
    }
    let image = shaded(1024, true, |uv| {
        let (r, at) = dots(uv, Vec2::splat(64.0));
        let wrap = |v: f32| (v.rem_euclid(1.0) - 0.5).abs() * 2.0;
        let diamond = wrap(at.x * 2.0) + wrap(at.y);
        let rings = 0.5 + 0.5 * (diamond * TAU * 1.5).cos();
        let slash = smooth(0.86, 1.0, wrap(at.x + at.y));
        let k = (at.y * 64.0) as usize * 64 + (at.x * 64.0) as usize;
        let spark = if dice(k + 9000) > 0.985 { 0.9 } else { 0.0 };
        let c = Vec3::new(0.16, 0.05, 0.42) * 0.55
            + Vec3::new(0.42, 0.1, 0.75) * rings.powi(3) * 0.62
            + Vec3::new(0.95, 0.2, 0.62) * slash * 0.42
            + Vec3::new(0.7, 0.8, 1.0) * spark;
        (c * (0.16 + 0.84 * smooth(0.5, 0.3, r))).extend(1.0)
    });
    kit.images.insert(&SCREEN_IMAGE, image).ok();
    kit.materials.insert(&SCREEN, StandardMaterial { base_color_texture: Some(SCREEN_IMAGE), unlit: true, fog_enabled: false, ..default() }).ok();
}

/// Suelo de cuadros morados, pulido y algo translúcido para que asome el reflejo.
fn tiles(kit: &mut Kit) {
    if kit.materials.contains(&TILES) {
        return;
    }
    let image = shaded(512, true, |uv| {
        let q = uv * 2.0;
        let odd = (q.x as usize + q.y as usize) % 2 == 1;
        let e = (q.fract() - 0.5).abs().max_element() * 2.0;
        let base = if odd { Vec3::new(0.60, 0.17, 0.86) } else { Vec3::new(0.31, 0.08, 0.60) };
        let glow = 1.18 - 0.4 * (q.fract() - 0.5).length();
        let c = (base * glow).lerp(Vec3::new(0.88, 0.55, 1.0), 0.6 * smooth(0.955, 0.985, e));
        c.extend(0.84)
    });
    kit.images.insert(&TILES_IMAGE, image).ok();
    let m = StandardMaterial { base_color_texture: Some(TILES_IMAGE), emissive_texture: Some(TILES_IMAGE), emissive: LinearRgba::rgb(0.13, 0.13, 0.13), perceptual_roughness: 0.42, reflectance: 0.35, alpha_mode: AlphaMode::Blend, ..default() };
    kit.materials.insert(&TILES, m).ok();
}

/// Contorno de una corona de `s` de medio ancho.
fn crown_outline(s: f32) -> Vec<Vec2> {
    [(-0.82, -0.62), (0.82, -0.62), (1.0, 0.42), (0.5, 0.02), (0.0, 0.72), (-0.5, 0.02), (-1.0, 0.42)].map(|(x, y)| Vec2::new(x, y) * s).to_vec()
}

/// Suelo de la tarima: aros rosas y blancos con una corona en el centro.
fn emblem(kit: &mut Kit) {
    if kit.materials.contains(&EMBLEM) {
        return;
    }
    let image = shaded(1024, false, |uv| {
        let p = (uv * 2.0 - 1.0) * Vec2::new(1.0, -1.0);
        let r = p.length();
        let a = p.x.atan2(p.y);
        let (white, pink, rose, night, gold) = (Vec3::new(1.0, 0.97, 0.99), Vec3::new(1.0, 0.52, 0.84), Vec3::new(1.0, 0.76, 0.93), Vec3::new(0.12, 0.06, 0.2), Vec3::new(1.0, 0.77, 0.25));
        let rings = [
            (0.35, night), (0.375, gold), (0.44, white), (0.66, pink.lerp(rose, 0.5 + 0.5 * (a * 24.0).sin().signum() * 0.35)), (0.70, white),
            (0.725, night), (0.90, white.lerp(rose, smooth(0.74, 0.9, r))), (0.925, night), (2.0, gold),
        ];
        let mut c = rings[0].1;
        for w in rings.windows(2) {
            c = c.lerp(w[1].1, smooth(-0.003, 0.003, r - w[0].0));
        }
        let q = p - Vec2::new(0.0, -0.015);
        let mut d = outline(q, &[crown_outline(0.2)]);
        for (x, y) in [(-0.2, 0.1), (0.0, 0.16), (0.2, 0.1)] {
            d = d.min((q - Vec2::new(x, y)).length() - 0.032);
        }
        c = c.lerp(gold.lerp(Vec3::ONE, 0.45 * smooth(-0.1, 0.15, q.y)), smooth(0.003, -0.003, d - 0.012));
        c = c.lerp(night, 0.9 * smooth(0.003, -0.003, (rounded_rect(q - Vec2::new(0.0, -0.085), Vec2::new(0.15, 0.004), 0.004)) - 0.002));
        c.extend(1.0)
    });
    kit.images.insert(&EMBLEM_IMAGE, image).ok();
    let m = StandardMaterial { base_color_texture: Some(EMBLEM_IMAGE), emissive_texture: Some(EMBLEM_IMAGE), emissive: LinearRgba::rgb(0.2, 0.17, 0.2), perceptual_roughness: 0.72, reflectance: 0.2, ..default() };
    kit.materials.insert(&EMBLEM, m).ok();
}

const PANES: usize = 32;

/// Ventanas de los rascacielos: unas encendidas y otras no.
fn windows(kit: &mut Kit) {
    if kit.materials.contains(&WINDOWS) {
        return;
    }
    let image = shaded(1024, true, |uv| {
        let q = uv * PANES as f32;
        let (x, y) = (q.x as usize, q.y as usize);
        let k = y * PANES + x;
        // Por plantas: hay oficinas enteras encendidas y otras a oscuras.
        let on = dice(k + 40) < 0.2 + 0.5 * dice(y * 7 + x / 6 + 5000);
        let tint = [Vec3::new(1.0, 0.86, 0.56), Vec3::new(1.0, 0.95, 0.8), Vec3::new(0.62, 0.84, 1.0), Vec3::new(1.0, 0.7, 0.42)][(dice(k + 900) * 4.0) as usize % 4];
        let wall = Vec3::new(0.085, 0.09, 0.2);
        let c = if on { tint * (0.55 + 0.45 * dice(k + 77)) } else { Vec3::new(0.06, 0.08, 0.2) };
        let f = (q.fract() - 0.5).abs() - Vec2::new(0.33, 0.3);
        wall.lerp(c, smooth(0.04, -0.02, f.max_element())).extend(1.0)
    });
    kit.images.insert(&WINDOWS_IMAGE, image).ok();
    kit.materials.insert(&WINDOWS, StandardMaterial { base_color_texture: Some(WINDOWS_IMAGE), unlit: true, fog_enabled: false, ..default() }).ok();
}

// ---------------------------------------------------------------- Piezas

/// Oro con los reflejos ya pintados: franjas claras y oscuras según hacia dónde mira.
fn gilt(p: Vec3, n: Vec3) -> Color {
    let (dark, mid, light) = (hex(0x8a4c08), hex(0xf0a51e), hex(0xfff0b0));
    let a = n.x.atan2(n.z);
    let sheen = 0.5 + 0.28 * n.y + 0.26 * (a * 3.0 + p.y * 0.5).sin() * (1.0 - n.y.abs()) + 0.1 * (a * 11.0).sin() * (1.0 - n.y.abs());
    if sheen < 0.5 { mix(dark, mid, smooth(0.02, 0.5, sheen)) } else { mix(mid, light, smooth(0.6, 1.0, sheen)) }
}

pub(super) fn gold(kit: &mut Kit, mirror: bool) -> Handle<StandardMaterial> {
    let make = |side: Face| move |c: Color| StandardMaterial { base_color: c, metallic: 0.25, perceptual_roughness: 0.38, reflectance: 0.55, emissive: LinearRgba::rgb(0.09, 0.05, 0.01), cull_mode: Some(side), ..default() };
    if mirror { kit.material("oro reflejado", Color::WHITE, make(Face::Front)) } else { kit.material("oro de plató", Color::WHITE, make(Face::Back)) }
}

pub(super) fn gilded(mut g: Geo) -> Geo {
    g.paint(gilt);
    g
}

/// Los paneles de un tambor, por delante y por arriba.
fn panels(kind: usize) -> Geo {
    let cells = cells(kind);
    let slice = TAU / cells.len() as f32;
    let mut g = Geo::new();
    for (k, c) in cells.iter().enumerate() {
        for (top, rim) in [(false, FRONT), (true, TOP)] {
            let mut p = Geo::new();
            let ring = |v: f32| (rim[0].0 + (rim[1].0 - rim[0].0) * v, rim[0].1 + (rim[1].1 - rim[0].1) * v);
            p.surface(6, if top { 3 } else { 1 }, false, |u, v| {
                let (r, y) = ring(v);
                around((u - 0.5) * slice, r, y)
            }, |_, _| Color::WHITE);
            let (corner, size) = cell(*c, top);
            p.map_uv(|q| {
                let u = q.x.atan2(q.z) / slice + 0.5;
                let v = 1.0 - (q.y - rim[0].1) / (rim[1].1 - rim[0].1);
                corner + size * (Vec2::new(u, v) * 0.98 + 0.01)
            });
            g.append(&p, Transform::from_rotation(Quat::from_rotation_y(azimuth(k, cells.len()))));
        }
    }
    g
}

/// El armazón de oro: aros, nervios entre sector y sector y las clavijas que golpean el puntero.
fn frame(n: usize) -> Geo {
    let mut g = Geo::new();
    let r = |a: f32, b: f32| (a, b);
    g.lathe(Vec3::ZERO, &[r(6.6, 0.93), r(7.24, 0.93), r(7.36, 0.99), r(7.4, 1.07), r(7.36, 1.15), r(7.22, 1.2)], 88, Color::WHITE);
    g.lathe(Vec3::ZERO, &[r(6.96, 2.96), r(7.08, 2.99), r(7.16, 3.08), r(7.13, 3.2), r(7.0, 3.27), r(6.78, 3.22)], 88, Color::WHITE);
    g.lathe(Vec3::ZERO, &[r(5.02, 3.76), r(4.98, 3.88), r(4.86, 3.92), r(4.62, 3.91), r(4.52, 3.86)], 88, Color::WHITE);
    let front = Quat::from_rotation_x(-((FRONT[0].0 - FRONT[1].0) / (FRONT[1].1 - FRONT[0].1)).atan());
    let top = Quat::from_rotation_x(((TOP[1].1 - TOP[0].1) / (TOP[0].0 - TOP[1].0)).atan());
    for k in 0..n {
        let q = Quat::from_rotation_y(k as f32 / n as f32 * TAU);
        let mid = |rim: [(f32, f32); 2]| Vec3::new(0.0, (rim[0].1 + rim[1].1) / 2.0, (rim[0].0 + rim[1].0) / 2.0);
        g.block_q(q * mid(FRONT), q * front, Vec3::new(0.055, 0.96, 0.05), Color::WHITE);
        g.block_q(q * mid(TOP), q * top, Vec3::new(0.035, 0.025, 0.93), Color::WHITE);
        g.ball(q * Vec3::new(0.0, 1.07, 7.42), 0.085, Color::WHITE);
    }
    gilded(g)
}

/// Asideros del tambor: postes que giran con él y se curvan hacia la tarima, con un pomo a la
/// altura de las manos. De ahí se tira.
pub const POSTS: usize = 11;
/// Distancia al centro y altura del pomo, y su radio.
const KNOB: (f32, f32) = (4.40, DECK + 1.17);
pub const KNOB_R: f32 = 0.155;

/// Dónde está el pomo `k` con la rueda girada `angle`, y su dirección contada desde el frente.
pub fn knob(k: usize, angle: f32) -> (Vec3, f32) {
    let a = k as f32 / POSTS as f32 * TAU - angle;
    (around(a, KNOB.0, KNOB.1), (a + PI).rem_euclid(TAU) - PI)
}

fn posts() -> Geo {
    let mut g = Geo::new();
    for k in 0..POSTS {
        let a = k as f32 / POSTS as f32 * TAU;
        g.lathe(around(a, 4.76, 3.88), &[(0.18, 0.0), (0.18, 0.05), (0.10, 0.10), (0.075, 0.18), (0.0, 0.18)], 14, Color::WHITE);
        let shaft: Vec<Vec3> = [(4.76, 4.0), (4.79, 4.3), (4.76, 4.58), (4.64, 4.82), (4.49, 4.95), (4.42, 5.0)].map(|(r, y)| around(a, r, y)).to_vec();
        g.tube(&shaft, 0.062, Color::WHITE);
        g.torus_oriented(around(a, 4.47, 4.965), Quat::from_rotation_y(a) * Quat::from_rotation_x(-0.75), 0.085, 0.03, Color::WHITE);
    }
    gilded(g)
}

/// Los pomos, de goma y a dos colores: que se vea cuál se agarra y cómo gira.
fn knobs() -> Geo {
    let mut g = Geo::new();
    for k in 0..POSTS {
        let c = if k % 2 == 0 { hex(0xff3f8e) } else { hex(0xfff4e2) };
        g.tex(Tex::Plain).sphere(around(k as f32 / POSTS as f32 * TAU, KNOB.0, KNOB.1), KNOB_R, c);
    }
    g
}

/// La palanca del tambor dorado: dónde tiene el eje, lo que mide el brazo de su malla y entre qué
/// ángulos va. Sale más o menos larga, a la medida de quien la usa.
const LEVER: (Vec3, f32) = (Vec3::new(0.0, DECK + 0.16, 3.78), 1.50);
pub const LEVER_REST: f32 = 0.62;
pub const LEVER_END: f32 = -0.78;
pub const LEVER_R: f32 = 0.20;

/// La bola de una palanca de largo `len`, inclinada `tilt` hacia la derecha.
pub fn lever_ball(tilt: f32, len: f32) -> Vec3 {
    LEVER.0 + Vec3::new(tilt.sin(), tilt.cos(), 0.0) * len
}

/// Zócalo de la palanca, con su ranura, y el brazo: los dos con el eje en el origen.
fn lever_base() -> Geo {
    let mut g = Geo::new();
    // Dos carrillos en media luna, uno a cada lado del brazo.
    for z in [-0.17f32, 0.17] {
        let rim: Vec<Vec2> = (0..=18).map(|k| Vec2::from_angle(k as f32 / 18.0 * PI) * 0.46).chain([Vec2::new(-0.46, -0.14), Vec2::new(0.46, -0.14)]).collect();
        g.prism(&rim, 0.10, Transform::from_xyz(0.0, 0.0, z), Color::WHITE);
        g.sphere(Vec3::Z * z * 1.35, 0.13, Color::WHITE);
    }
    g.lathe(Vec3::NEG_Y * 0.16, &[(0.72, 0.0), (0.70, 0.05), (0.58, 0.09), (0.50, 0.12), (0.0, 0.12)], 32, Color::WHITE);
    gilded(g)
}

fn lever_arm() -> Geo {
    let l = LEVER.1;
    let mut rod = Geo::new();
    rod.lathe(Vec3::ZERO, &[(0.0, -0.1), (0.09, -0.08), (0.10, 0.10), (0.075, 0.30), (0.065, l - 0.30), (0.11, l - 0.24), (0.11, l - 0.17), (0.0, l - 0.16)], 18, Color::WHITE);
    gilded(rod)
}

/// La peana, con su escalón luminoso.
fn base() -> Geo {
    let mut g = Geo::new();
    g.lathe(Vec3::ZERO, &[(9.9, 0.0), (9.95, 0.12), (9.85, 0.26), (9.55, 0.34), (9.4, 0.35)], 96, Color::WHITE);
    g.lathe(Vec3::ZERO, &[(8.35, 0.4), (8.2, 0.42), (8.12, 0.5), (8.1, 0.66), (7.95, 0.78), (7.6, 0.84), (6.4, 0.86)], 96, Color::WHITE);
    g.lathe(Vec3::ZERO, &[(12.9, 0.0), (12.9, 0.05), (12.75, 0.08), (12.65, 0.08)], 96, Color::WHITE);
    g.lathe(Vec3::ZERO, &[(11.35, 0.08), (11.25, 0.08), (11.1, 0.05), (11.1, 0.0)], 96, Color::WHITE);
    gilded(g)
}

/// Camino de los arcos: de 0 (pie derecho) a 1 (pie izquierdo), con su salida hacia fuera.
fn arch(t: f32, a: f32, h: f32) -> (Vec3, Vec3) {
    let k = t * PI;
    (Vec3::new(k.cos() * a, k.sin() * h, 0.0), Vec3::new(k.cos() / a, k.sin() / h, 0.0).normalize_or(Vec3::Y))
}

const ARCH: (f32, f32) = (11.3, 9.4);
const TILT: f32 = 0.3;

/// Medio canto y medio grueso de un arco.
const THICK: f32 = 0.5;
const DEEP: f32 = 0.3;

/// El alma de oro de un arco; los paneles de luz de sus dos caras van aparte.
fn arch_gold() -> Geo {
    let mut g = Geo::new();
    let (deep, thick) = (DEEP, THICK);
    for (from, to) in [((-thick, -deep), (-thick, deep)), ((thick, deep), (thick, -deep)), ((-thick, deep), (thick, deep)), ((thick, -deep), (-thick, -deep))] {
        g.surface(56, 1, false, |u, v| {
            let (p, n) = arch(u, ARCH.0, ARCH.1);
            let (s, z) = (from.0 + (to.0 - from.0) * v, from.1 + (to.1 - from.1) * v);
            p + n * s + Vec3::Z * z
        }, |_, _| Color::WHITE);
    }
    for s in [-THICK, THICK] {
        for z in [-DEEP, DEEP] {
            let pts: Vec<Vec3> = (0..=56).map(|k| arch(k as f32 / 56.0, ARCH.0, ARCH.1)).map(|(p, n)| p + n * s + Vec3::Z * z).collect();
            g.tube(&pts, 0.075, Color::WHITE);
        }
    }
    gilded(g)
}

const ARCH_PANELS: usize = 26;

fn arch_light(phase: usize, of: usize) -> Geo {
    let mut g = Geo::new();
    for k in (phase..ARCH_PANELS).step_by(of) {
        for z in [-1.0f32, 1.0] {
            g.surface(3, 1, false, |u, v| {
                let u = if z > 0.0 { 1.0 - u } else { u };
                let t = (k as f32 + 0.05 + 0.9 * u) / ARCH_PANELS as f32;
                let (p, n) = arch(t, ARCH.0, ARCH.1);
                p + n * (v - 0.5) * THICK * 1.6 + Vec3::Z * z * (DEEP + 0.03)
            }, |_, _| Color::WHITE);
        }
    }
    g
}

/// Tubos de cristal que pasan por encima de los arcos.
const TUBE: (f32, f32) = (12.9, 10.1);

fn glass_tube() -> Geo {
    let pts: Vec<Vec3> = (0..=60).map(|k| arch(k as f32 / 60.0, TUBE.0, TUBE.1).0).collect();
    let mut g = Geo::new();
    g.tube(&pts, 0.4, Color::WHITE);
    g
}

fn tube_rings() -> Geo {
    let mut g = Geo::new();
    for k in 1..10 {
        let t = k as f32 / 10.0;
        let ((p, _), (b, _)) = (arch(t, TUBE.0, TUBE.1), arch(t + 0.01, TUBE.0, TUBE.1));
        let q = Quat::from_rotation_arc(Vec3::Y, (b - p).normalize());
        for s in [-0.12, 0.12] {
            g.torus_oriented(p + q * Vec3::Y * s, q, 0.45, 0.07, Color::WHITE);
        }
    }
    gilded(g)
}

/// Corona de oro con terciopelo, piedras y bolas en las puntas.
fn crown() -> Geo {
    let mut g = Geo::new();
    const TIPS: usize = 8;
    let wall = |a: f32, v: f32, inset: f32| {
        // Puntas afiladas, y valles en curva entre una y otra.
        let w = ((a / TAU * TIPS as f32).rem_euclid(1.0) - 0.5).abs() * 2.0;
        let h = 0.75 + 1.55 * w.powf(1.7);
        let y = v * h;
        around(a, 1.62 + 0.2 * y * y * 0.55 - inset, y)
    };
    g.surface(TIPS * 16, 8, true, |u, v| wall(u * TAU, v, 0.0), |_, _| Color::WHITE);
    g.surface(TIPS * 16, 8, true, |u, v| wall(-u * TAU, v, 0.17), |_, _| Color::WHITE);
    for (y, r) in [(0.05, 1.68), (0.62, 1.7)] {
        g.torus(Vec3::Y * y, r, 0.09, Color::WHITE);
    }
    for k in 0..TIPS {
        let p = wall(k as f32 / TIPS as f32 * TAU, 1.0, 0.09);
        g.sphere(p + Vec3::Y * 0.1, 0.19, Color::WHITE);
    }
    gilded(g)
}

fn jewels() -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Velvet).ellipsoid(Vec3::Y * 0.5, Vec3::new(1.5, 1.05, 1.5), hex(0xb01243));
    g.tex(Tex::Lamp);
    for k in 0..16 {
        let a = (k as f32 + 0.5) / 16.0 * TAU;
        let c = [hex(0xff4f8a), hex(0x4fd8ff), hex(0x7dff8a), hex(0xb48aff)][k % 4];
        g.ellipsoid_res(around(a, 1.68, 0.34), Vec3::splat(if k % 2 == 0 { 0.17 } else { 0.1 }), c, 10, 7);
    }
    g
}

/// La marquesina redonda donde se cruzan los arcos: lleva el bote alrededor y la corona encima.
fn hub() -> Geo {
    let mut g = Geo::new();
    let (r, lo, hi) = (HUB_R + 0.02, HUB_Y - 0.92, HUB_Y + 0.92);
    g.lathe(Vec3::ZERO, &[(0.0, lo - 0.75), (0.9, lo - 0.72), (2.4, lo - 0.45), (r - 0.4, lo - 0.18), (r + 0.16, lo - 0.14), (r + 0.24, lo - 0.02), (r + 0.16, lo + 0.1), (r, lo + 0.12)], 72, Color::WHITE);
    g.lathe(Vec3::ZERO, &[(r, hi - 0.12), (r + 0.16, hi - 0.1), (r + 0.24, hi + 0.02), (r + 0.12, hi + 0.16), (r - 0.5, hi + 0.26), (3.1, hi + 0.38), (3.0, hi + 0.6), (2.4, hi + 0.72), (0.0, hi + 0.74)], 72, Color::WHITE);
    gilded(g)
}

/// Lo que brilla en la marquesina: bombillas en los cantos y un aro por debajo.
fn hub_bulbs(part: usize) -> Geo {
    let mut g = Geo::new();
    for k in (part..64).step_by(2) {
        for y in [-0.94, 0.94] {
            g.ball(around(k as f32 / 64.0 * TAU, HUB_R + 0.27, HUB_Y + y), 0.075, if part == 0 { hex(0xfff2b8) } else { hex(0xff9ad8) });
        }
        // Por debajo, dos coronas de bombillas en la panza.
        g.ball(around(k as f32 / 64.0 * TAU, 3.5, HUB_Y - 1.24), 0.07, hex(0xffe9b0));
        g.ball(around(k as f32 / 64.0 * TAU, 2.3, HUB_Y - 1.42), 0.06, hex(0xffb0e0));
    }
    g
}

/// Lo del suelo que da luz propia y las piezas oscuras: todo quieto, en una sola malla.
fn solids() -> Geo {
    let mut g = Geo::new();
    // Tarima, faldón y aros de luz.
    g.tex(Tex::Metal).cylinder(Vec3::Y * 0.5, 6.7, 2.6, 0.02, hex(0x3a2468));
    g.tex(Tex::Metal).cylinder(Vec3::Y * 0.5, DECK_R + 0.1, DECK - 0.52, 0.02, hex(0x5a3a9a));
    g.tex(Tex::Lamp).lathe(Vec3::ZERO, &[(9.42, 0.345), (8.33, 0.4)], 96, hex(0xffe9bd));
    g.lathe(Vec3::ZERO, &[(12.68, 0.06), (11.32, 0.06)], 96, hex(0xf7dcf4));
    g.lathe(Vec3::ZERO, &[(7.72, 0.86), (7.62, 0.87)], 96, hex(0xff7ac8));
    // Fondo oscuro de las cifras de la marquesina.
    g.tex(Tex::Metal).lathe(Vec3::ZERO, &[(HUB_R - 0.06, HUB_Y - 0.9), (HUB_R - 0.06, HUB_Y + 0.9)], 72, hex(0x0a0820));
    // Pilares y marcos de la pantalla del fondo.
    for a in [-1.36f32, -0.92, -0.46, 0.46, 0.92, 1.36] {
        let q = Quat::from_rotation_y(-a);
        let at = q * Vec3::new(0.0, 0.0, -BAND_R - 0.5);
        g.tex(Tex::Metal).block_q(at + Vec3::Y * 6.0, q, Vec3::new(0.62, 6.0, 0.4), hex(0x1c1838));
        for s in [-0.5f32, 0.5] {
            g.tex(Tex::Lamp).block_q(at + q * Vec3::new(s, 0.0, 0.42) + Vec3::Y * 3.5, q, Vec3::new(0.05, 3.4, 0.03), hex(0xb06cff));
        }
    }
    // Azotea: bordillo con luces y el muro que baja hasta la ciudad.
    g.tex(Tex::Concrete).lathe(Vec3::ZERO, &[(34.5, -14.0), (34.5, 0.5), (33.8, 0.5), (33.8, -0.1)], 72, hex(0x3a2c66));
    g.tex(Tex::Lamp);
    for k in 0..60 {
        g.ball(around(k as f32 / 60.0 * TAU, 34.15, 0.62), 0.2, if k % 2 == 0 { hex(0xffd58a) } else { hex(0xff8ad0) });
    }
    g.tex(Tex::Basalt).lathe(Vec3::ZERO, &[(230.0, CITY), (0.0, CITY)], 48, hex(0x2a2350));
    g
}

/// Marcos de oro de la pantalla y pies de los arcos.
fn trims() -> Geo {
    let mut g = Geo::new();
    for y in [BAND.0 - 0.12, BAND.1 + 0.12] {
        let pts: Vec<Vec3> = (0..=48).map(|k| (k as f32 / 48.0 - 0.5) * 3.0).map(|a| Vec3::new(a.sin(), 0.0, -a.cos()) * (BAND_R - 0.1) + Vec3::Y * y).collect();
        g.tube(&pts, 0.17, Color::WHITE);
    }
    for (a, r) in feet() {
        let at = around(a, r, 0.0);
        g.lathe(at, &[(1.0, 0.0), (1.0, 0.2), (0.88, 0.32), (0.74, 0.4), (0.7, 0.8), (0.84, 0.92), (0.84, 1.08), (0.66, 1.18), (0.0, 1.18)], 28, Color::WHITE);
    }
    gilded(g)
}

/// Dirección y distancia de los seis pies: cuatro de los arcos y dos de los tubos.
fn feet() -> [(f32, f32); 6] {
    let q = PI / 2.0;
    [(q - TILT, ARCH.0), (q + TILT, ARCH.0), (-q - TILT, ARCH.0), (-q + TILT, ARCH.0), (q, TUBE.0), (-q, TUBE.0)]
}

/// Gota blanca con filo de oro y sombra morada, con la punta hacia arriba y el eje en la base.
fn pointer() -> (Geo, Geo) {
    let drop = |r: f32, h: f32| -> Vec<Vec2> {
        let mut v: Vec<Vec2> = (0..=16).map(|k| Vec2::from_angle(-PI - 0.35 + (PI + 0.7) * k as f32 / 16.0) * r).collect();
        v.push(Vec2::new(0.0, h));
        v
    };
    let mut gold = Geo::new();
    gold.prism(&drop(0.6, 1.42), 0.16, Transform::IDENTITY, Color::WHITE);
    gold.sphere(Vec3::Z * 0.16, 0.2, Color::WHITE);
    let mut white = Geo::new();
    white.tex(Tex::Lamp).prism(&drop(0.47, 1.27), 0.24, Transform::IDENTITY, Color::WHITE);
    white.tex(Tex::Plain).prism(&drop(0.72, 1.66), 0.08, Transform::from_xyz(0.0, 0.0, -0.05), hex(0x3a0f66));
    (gilded(gold), white)
}

/// Trozo de pantalla curva de `half` radianes a cada lado, visto desde dentro (`r` negativo) o
/// desde fuera.
fn curved(r: f32, half: f32, y: (f32, f32), segs: usize, uv: impl Fn(Vec2) -> Vec2) -> Geo {
    let mut g = Geo::new();
    let side = r.signum();
    g.surface(segs, 1, false, |u, v| {
        let a = (u * 2.0 - 1.0) * half;
        Vec3::new(a.sin() * r.abs(), y.0 + (y.1 - y.0) * v, a.cos() * r.abs() * side)
    }, |_, _| Color::WHITE);
    g.map_uv(|p| uv(Vec2::new((p.x.atan2(p.z * side) / half + 1.0) / 2.0, (y.1 - p.y) / (y.1 - y.0))));
    g
}

const DIGIT: Vec2 = Vec2::new(1.4, 2.2);
const LABEL: f32 = 5.6;
/// Las de la marquesina son las mismas, más pequeñas.
const SMALL: f32 = 0.74;
const HUB_R: f32 = 4.7;
const HUB_Y: f32 = 9.35;

fn digit_mesh(kit: &mut Kit, d: usize, hub: bool) -> Handle<Mesh> {
    let uv = move |p: Vec2| (Vec2::new((d % 4) as f32, (d / 4) as f32) + p * 0.99 + 0.005) / 4.0;
    if hub {
        kit.cached_kind("cifra de la marquesina", d, || curved(HUB_R, DIGIT.x * SMALL / HUB_R / 2.0, (HUB_Y - DIGIT.y * SMALL / 2.0, HUB_Y + DIGIT.y * SMALL / 2.0), 4, uv))
    } else {
        kit.cached_kind("cifra del bote", d, || curved(-BAND_R + 0.12, DIGIT.x / BAND_R / 2.0, (mid_band() - DIGIT.y / 2.0, mid_band() + DIGIT.y / 2.0), 3, uv))
    }
}

fn mid_band() -> f32 {
    (BAND.0 + BAND.1) / 2.0
}

/// Cifra que va en el hueco `slot` y su sitio a lo ancho, en unidades de una cifra desde el
/// centro. `label` es lo que ocupa delante «Bote:».
fn digit(v: i64, slot: usize, label: f32) -> Option<(usize, f32)> {
    let text = v.max(0).to_string();
    let d = text.chars().nth(slot)?.to_digit(10)? as usize;
    let total = label + text.len() as f32;
    Some((d, label + slot as f32 + 0.5 - total / 2.0))
}

/// Coloca una cifra; en la pantalla del fondo, la derecha es girar al revés.
fn digit_turn(x: f32, hub: bool) -> Quat {
    Quat::from_rotation_y(if hub { x * DIGIT.x * SMALL / HUB_R } else { -x * DIGIT.x / BAND_R })
}

/// Un edificio con ventanas en sus cuatro caras.
fn tower(g: &mut Geo, at: Vec3, yaw: f32, size: Vec3, seed: usize, tint: Color) {
    let q = Quat::from_rotation_y(yaw);
    let pane = Vec2::new(1.15, 1.5) * PANES as f32;
    for k in 0..4 {
        let (w, d) = if k % 2 == 0 { (size.x, size.z) } else { (size.z, size.x) };
        let mut wall = Geo::new();
        wall.surface(1, 1, false, |u, v| Vec3::new((u - 0.5) * w, v * size.y, d / 2.0), |_, _| tint);
        let shift = Vec2::new((dice(seed + k) * 32.0).floor(), (dice(seed + k + 9) * 32.0).floor()) / 32.0;
        wall.map_uv(|p| shift + Vec2::new(((p.x + w / 2.0) / pane.x * 32.0).round() / 32.0, ((size.y - p.y) / pane.y * 32.0).round() / 32.0));
        g.append(&wall, Transform::from_translation(at).with_rotation(q * Quat::from_rotation_y(k as f32 * PI / 2.0)));
    }
    let mut roof = Geo::new();
    roof.surface(1, 1, false, |u, v| Vec3::new((u - 0.5) * size.x, size.y, (0.5 - v) * size.z), |_, _| hex(0x3a3a60));
    roof.map_uv(|_| Vec2::ZERO);
    g.append(&roof, Transform::from_translation(at).with_rotation(q));
}

/// Rascacielos alrededor de la azotea, y sus antenas, azoteas de colores y letreros de neón.
fn city(near: usize) -> (Geo, Geo) {
    let (mut walls, mut neon) = (Geo::new(), Geo::new());
    for k in 0..near + 46 {
        let back = k >= near;
        let i = k + 300;
        let a = if back { (k - near) as f32 / 46.0 * TAU } else { k as f32 / near as f32 * TAU } + 0.1 * dice(i);
        let r = if back { 84.0 + 22.0 * dice(i + 50) } else { 50.0 + 12.0 * dice(i + 60) };
        let at = around(a, r, CITY);
        // La cámara de la presentación baja entre los edificios: por ahí no hay ninguno.
        if (0..=24).any(|j| flight(j as f32 / 24.0).0.with_y(CITY).distance(at) < 13.0) {
            continue;
        }
        let tall = if back { 36.0 + 30.0 * dice(i + 70).powi(2) } else { 26.0 + 17.0 * dice(i + 80) };
        let size = Vec3::new(6.0 + 5.0 * dice(i + 90), tall, 6.0 + 4.0 * dice(i + 95));
        let tint = [hex(0xffffff), hex(0xd8d0ff), hex(0xffe0f0), hex(0xc8e8ff)][k % 4];
        let yaw = a + 0.3 * (dice(i + 33) - 0.5);
        tower(&mut walls, at, yaw, size, i * 13, tint);
        let top = at + Vec3::Y * tall;
        if dice(i + 120) > 0.45 {
            // Un segundo cuerpo más estrecho, y la antena.
            let up = size * Vec3::new(0.6, 0.22, 0.6);
            tower(&mut walls, top, yaw, up, i * 17, tint);
            neon.tube(&[top + Vec3::Y * up.y, top + Vec3::Y * (up.y + 5.0)], 0.08, hex(0x585a90));
            neon.ball(top + Vec3::Y * (up.y + 5.1), 0.35, hex(0xff3a4a));
        }
        let c = [hex(0xff4fa8), hex(0x3ad8ff), hex(0xffc23a), hex(0x9a6bff), hex(0x4dff9e)][k % 5];
        let face = Transform::from_translation(top).with_rotation(Quat::from_rotation_y(a + PI));
        if dice(i + 140) > 0.55 {
            // Cornisa de neón por el lado que da al plató.
            let half = size.x / 2.0;
            let rim = [Vec3::new(-half, 0.1, size.z / 2.0), Vec3::new(half, 0.1, size.z / 2.0)].map(|p| Transform::from_translation(top).with_rotation(Quat::from_rotation_y(yaw + PI)).transform_point(p));
            neon.tube(&rim, 0.13, c);
        } else if !back && k % 3 == 0 {
            let mut sign = Geo::new();
            match k % 4 {
                0 => { sign.append(&star(2.0, c), Transform::from_xyz(0.0, 2.4, 0.0)); }
                1 => { sign.prism(&heart_outline(1.8), 0.4, Transform::from_xyz(0.0, 2.2, 0.0), c); }
                2 => { sign.prism(&crown_outline(2.0), 0.4, Transform::from_xyz(0.0, 1.9, 0.0), c); }
                _ => { sign.torus_oriented(Vec3::Y * 2.2, Quat::from_rotation_x(PI / 2.0), 1.6, 0.24, c); sign.ball(Vec3::Y * 2.2, 0.6, Color::WHITE); }
            }
            neon.append(&sign, face);
        }
    }
    (walls, neon)
}

/// Noria iluminada, a lo lejos.
fn ferris() -> Geo {
    let mut g = Geo::new();
    for (r, c) in [(12.0, hex(0xff5fb8)), (11.0, hex(0x7a5cff)), (3.0, hex(0xffd36a))] {
        g.torus_oriented(Vec3::ZERO, Quat::from_rotation_x(PI / 2.0), r, 0.16, c);
    }
    for k in 0..16 {
        let d = Vec2::from_angle(k as f32 / 16.0 * TAU);
        g.tube(&[(d * 3.0).extend(0.0), (d * 12.0).extend(0.0)], 0.07, hex(0x6f78d8));
        g.ellipsoid_res((d * 12.0).extend(0.4), Vec3::splat(0.85), PLAYER_COLORS[k % 8], 10, 7);
    }
    g
}

fn stars(part: usize) -> Geo {
    let mut g = Geo::new();
    for k in (part..340).step_by(3) {
        let (a, h) = (dice(k + 11) * TAU, 0.06 + 0.9 * dice(k + 211));
        let d = Vec3::new(a.sin() * (1.0 - h * h).sqrt(), h, a.cos() * (1.0 - h * h).sqrt());
        let s = 0.22 + 0.5 * dice(k + 411).powi(4);
        g.ellipsoid_res(d * 205.0, Vec3::splat(s), mix(Color::WHITE, [hex(0x9fc4ff), hex(0xffe0b0), hex(0xe0b8ff)][k % 3], 0.6), 6, 4);
    }
    g
}

// ---------------------------------------------------------------- Montaje

/// Monta el plató. `n` es cuánta gente juega (sale en el sector «1 vs N»); `far`, si se ve la
/// ciudad entera o solo lo que cabe en una foto.
pub fn build(kit: &mut Kit, show: &Show, n: usize, repaint: bool, far: bool) -> Vec<Entity> {
    sheet(kit, n, repaint);
    glyphs(kit);
    screen(kit);
    tiles(kit);
    emblem(kit);
    windows(kit);
    let toy = kit.mats.toy.clone();
    let glow = kit.mats.glow.clone();
    let (rich, reflected) = (gold(kit, false), gold(kit, true));
    let light = light_material(kit);
    let mut kids = vec![];
    let id = Transform::IDENTITY;
    let flip = Transform::from_scale(Vec3::new(1.0, -1.0, 1.0));
    macro_rules! put {
        ($mesh:expr, $mat:expr, $at:expr) => {{
            let mesh = $mesh;
            let e = kit.commands.spawn((Mesh3d(mesh), MeshMaterial3d($mat.clone()), $at)).id();
            kids.push(e);
            e
        }};
    }
    macro_rules! tag {
        ($e:expr, $($c:expr),+) => {{ let e = $e; kit.commands.entity(e).insert(($($c),+,)); }};
    }

    let floor = kit.cached("plató: suelo", || {
        let mut g = Geo::new();
        g.lathe(Vec3::ZERO, &[(33.9, 0.0), (0.0, 0.0)], 72, Color::WHITE);
        g.map_uv(|p| Vec2::new(p.x, p.z) / 4.4);
        g
    });
    tag!(put!(floor, TILES, id), NotShadowCaster);
    let m = kit.cached("plató: sólidos", solids);
    put!(m, toy, id);
    let m = kit.cached("plató: peana", base);
    put!(m, rich, id);
    let m = kit.cached("plató: remates", trims);
    put!(m, rich, id);
    let m = kit.cached("plató: tarima", || {
        let mut g = Geo::new();
        g.lathe(Vec3::Y * DECK, &[(DECK_R + 0.08, 0.0), (0.0, 0.0)], 72, Color::WHITE);
        g.map_uv(|p| Vec2::new(p.x, p.z) / (DECK_R + 0.08) / 2.0 + 0.5);
        g
    });
    put!(m, EMBLEM, id);

    // El tambor, derecho y en el reflejo.
    for mirror in [false, true] {
        let turn = turned(show.now());
        let at = if mirror { flip } else { id }.with_rotation(turn);
        for gold in [true, false] {
            let m = drum_mesh(kit, show.shown, gold);
            let mat = match (gold, mirror) {
                (true, false) => rich.clone(),
                (true, true) => reflected.clone(),
                (false, false) => SHEET,
                (false, true) => SHEET_MIRROR,
            };
            let e = put!(m, mat, at);
            tag!(e, Piece::Drum { gold, mirror });
            if mirror {
                tag!(e, NotShadowCaster);
            }
        }
        if !mirror {
            let m = kit.cached("plató: asideros", posts);
            tag!(put!(m, rich, at), Piece::Posts);
            let m = kit.cached("plató: pomos", knobs);
            tag!(put!(m, toy, at), Piece::Posts);
        }
    }

    // La palanca espera bajo la tarima hasta que sale el tambor dorado.
    let hidden = Transform::from_xyz(0.0, -40.0, 0.0);
    let m = kit.cached("palanca: zócalo", lever_base);
    tag!(put!(m, rich, hidden), Piece::Lever(0));
    let m = kit.cached("palanca: brazo", lever_arm);
    tag!(put!(m, rich, hidden), Piece::Lever(1));
    let m = kit.cached("palanca: bola", || {
        let mut g = Geo::new();
        g.tex(Tex::Plain).sphere(Vec3::ZERO, LEVER_R, hex(0xf0283c));
        g
    });
    tag!(put!(m, toy, hidden), Piece::Lever(2));

    // Arcos, tubos de cristal y corona. No dan sombra: si no, los jugadores quedarían a oscuras.
    let core = kit.cached("plató: arco", arch_gold);
    let (ice, cream) = (
        kit.material("cristal de plató", hex(0xbfe0ff), |c| StandardMaterial { base_color: c.with_alpha(0.2), emissive: LinearRgba::rgb(0.03, 0.05, 0.1), alpha_mode: AlphaMode::Blend, perceptual_roughness: 0.25, reflectance: 0.6, ..default() }),
        kit.material("panel de luz", hex(0xfff0cc), |_| vivid(2.6, 2.1, 1.45)),
    );
    for s in [-1.0f32, 1.0] {
        let at = Transform::from_rotation(Quat::from_rotation_y(s * TILT));
        tag!(put!(core.clone(), rich, at), NotShadowCaster);
        tag!(put!(core.clone(), reflected, at * flip), NotShadowCaster);
        for phase in 0..3 {
            let m = kit.cached_kind("plató: luz de arco", phase, || arch_light(phase, 3));
            tag!(put!(m.clone(), cream, at), NotShadowCaster, Piece::Chase(phase, 3));
        }
    }
    let m = kit.cached("plató: tubo", glass_tube);
    tag!(put!(m, ice, id), NotShadowCaster);
    let m = kit.cached("plató: neón del tubo", || {
        let pts: Vec<Vec3> = (0..=60).map(|k| arch(k as f32 / 60.0, TUBE.0, TUBE.1).0).collect();
        let mut g = Geo::new();
        g.tube(&pts, 0.13, hex(0x8fd8ff));
        g
    });
    tag!(put!(m, glow, id), NotShadowCaster);
    for (name, make) in [("plató: aros del tubo", tube_rings as fn() -> Geo), ("plató: cubo", hub)] {
        let m = kit.cached(name, make);
        tag!(put!(m, rich, id), NotShadowCaster);
    }
    let up = Transform::from_xyz(0.0, HUB_Y + 1.66, 0.0).with_scale(Vec3::splat(1.1));
    let m = kit.cached("plató: corona", crown);
    tag!(put!(m, rich, up), NotShadowCaster, Piece::Turn(Vec3::Y, 0.35));
    let m = kit.cached("plató: joyas", jewels);
    tag!(put!(m, toy, up), NotShadowCaster, Piece::Turn(Vec3::Y, 0.35));

    // Pantalla curva y sus cifras.
    let m = kit.cached("plató: pantalla", || curved(-BAND_R, 1.5, BAND, 60, |p| Vec2::new(p.x * 12.0, p.y)));
    tag!(put!(m, SCREEN, id), NotShadowCaster);
    let word = |p: Vec2| Vec2::new(p.x * 0.99 + 0.005, 0.75 + p.y * 0.249);
    let label = kit.cached("plató: bote", || curved(-BAND_R + 0.12, LABEL / BAND_R / 2.0, (mid_band() - DIGIT.y / 2.0, mid_band() + DIGIT.y / 2.0), 10, word));
    let near = kit.cached("marquesina: bote", || curved(HUB_R, LABEL * SMALL / HUB_R / 2.0, (HUB_Y - DIGIT.y * SMALL / 2.0, HUB_Y + DIGIT.y * SMALL / 2.0), 14, word));
    // Detrás de las cifras la pantalla se apaga, para que se lean.
    let shade = kit.material("sombra de pantalla", hex(0x0a0624), |c| StandardMaterial { base_color: c.with_alpha(0.86), unlit: true, fog_enabled: false, alpha_mode: AlphaMode::Blend, ..default() });
    let back = kit.cached("plató: hueco del bote", || curved(-BAND_R + 0.05, 0.5, (BAND.0 + 0.25, BAND.1 - 0.25), 20, |p| p));
    tag!(put!(back, shade, id), NotShadowCaster, Piece::Shade, Visibility::Hidden);
    for (hub, label) in [(false, label), (true, near)] {
        tag!(put!(label, GLYPHS, Transform::from_rotation(label_turn(show.pot, hub))), NotShadowCaster, Piece::Label(hub), if hub { Visibility::Inherited } else { Visibility::Hidden });
        for slot in 0..5 {
            let d = digit(show.pot, slot, LABEL_CELLS);
            let m = digit_mesh(kit, d.map_or(0, |x| x.0), hub);
            let at = Transform::from_rotation(digit_turn(d.map_or(0.0, |x| x.1), hub));
            tag!(put!(m, GLYPHS, at), NotShadowCaster, Piece::Digit(slot, hub), if hub && d.is_some() { Visibility::Inherited } else { Visibility::Hidden });
        }
    }

    // Puntero.
    let (rim, drop) = (kit.cached("puntero: oro", || pointer().0), kit.cached("puntero: gota", || pointer().1));
    let holder = kit.root(POINTER);
    kit.commands.entity(holder).insert(Piece::Pointer);
    let a = kit.commands.spawn((Mesh3d(rim), MeshMaterial3d(rich.clone()), id)).id();
    let b = kit.commands.spawn((Mesh3d(drop), MeshMaterial3d(toy.clone()), id)).id();
    kit.adopt(holder, &[a, b]);
    kids.push(holder);
    let m = kit.cached("puntero: pie", || {
        let mut g = Geo::new();
        g.lathe(Vec3::ZERO, &[(0.8, 0.0), (0.76, 0.1), (0.45, 0.18), (0.36, 0.3), (0.0, 0.32)], 24, Color::WHITE);
        gilded(g)
    });
    put!(m, rich, Transform::from_xyz(0.0, 0.42, POINTER.translation.z).with_scale(FOOT));
    // Marco de luz del sector premiado.
    let m = kit.cached("sector premiado", || {
        let half = TAU / 24.0 / 2.0;
        let mut g = Geo::new();
        for (rim, out) in [(FRONT, 0.09), (TOP, 0.0)] {
            let p = |u: f32, v: f32| around(u * half, rim[0].0 + (rim[1].0 - rim[0].0) * v + out, rim[0].1 + (rim[1].1 - rim[0].1) * v + 0.09 - out);
            for w in [[(-1.0, 0.03), (1.0, 0.03)], [(1.0, 0.03), (1.0, 0.97)], [(1.0, 0.97), (-1.0, 0.97)], [(-1.0, 0.97), (-1.0, 0.03)]] {
                g.tube(&[p(w[0].0, w[0].1), p(w[1].0, w[1].1)], 0.05, Color::WHITE);
            }
        }
        g
    });
    let spark = kit.material("marco de premio", hex(0xffe27a), |_| vivid(5.0, 3.6, 0.9));
    tag!(put!(m, spark, id), NotShadowCaster, Piece::Flash, Visibility::Hidden);

    // Bombillas de la peana y de la marquesina, en dos turnos.
    let bulb = kit.material("bombilla", Color::WHITE, |_| vivid(3.0, 3.0, 3.0));
    for part in 0..2 {
        let m = kit.cached_kind("plató: bombillas", part, || {
            let mut g = Geo::new();
            for k in (part..72).step_by(2) {
                g.ball(around(k as f32 / 72.0 * TAU, 9.72, 0.33), 0.115, if part == 0 { hex(0xfff2b8) } else { hex(0xff9ad8) });
            }
            g
        });
        tag!(put!(m, bulb, id), NotShadowCaster, Piece::Chase(part, 2));
        let m = kit.cached_kind("marquesina: bombillas", part, || hub_bulbs(part));
        tag!(put!(m, bulb, id), NotShadowCaster, Piece::Chase(part, 2));
    }

    // Focos que barren el cielo, y su lámpara.
    let lamp = kit.cached("plató: proyector", || {
        let mut g = Geo::new();
        g.tex(Tex::Metal).lathe(Vec3::ZERO, &[(0.95, 0.0), (0.95, 0.3), (0.7, 0.45), (0.75, 0.6), (1.0, 1.3), (0.9, 1.3), (0.8, 1.05)], 20, hex(0xd9962a));
        g.tex(Tex::Lamp).lathe(Vec3::Y * 1.06, &[(0.85, 0.0), (0.0, 0.0)], 20, hex(0xfff3d0));
        g
    });
    for (k, (a, r)) in [(1.9f32, 19.0f32), (2.35, 23.0), (2.8, 27.0), (-1.9, 19.0), (-2.35, 23.0), (-2.8, 27.0), (1.35, 25.0), (-1.35, 25.0)].into_iter().enumerate() {
        let at = around(a, r, 0.0);
        put!(lamp.clone(), toy, Transform::from_translation(at));
        let c = [hex(0xfff0c8), hex(0xffb4ec), hex(0xb8c8ff)][k % 3];
        let m = kit.cached_kind("plató: haz", k % 3, || {
            let mut g = Geo::new();
            g.append(&beam(c, 62.0, 5.2), Transform::from_rotation(Quat::from_rotation_x(PI)));
            g
        });
        tag!(put!(m, light, Transform::from_translation(at + Vec3::Y)), NotShadowCaster, Piece::Beam(k as f32));
    }

    // La ciudad y el cielo.
    let m = kit.cached("ciudad: torres", || city(26).0);
    tag!(put!(m, WINDOWS, id), NotShadowCaster);
    let m = kit.cached("ciudad: neones", || city(26).1);
    tag!(put!(m, glow, id), NotShadowCaster);
    if far {
        for k in 0..3 {
            let m = kit.cached_kind("estrellas", k, || stars(k));
            tag!(put!(m, glow, id), NotShadowCaster, Piece::Twinkle(k));
        }
        let m = kit.cached("estrella fugaz", || {
            let mut g = Geo::new();
            g.surface(6, 12, true, |u, v| Vec3::new(v * 26.0, (u * TAU).cos() * 0.32 * (1.0 - v), (u * TAU).sin() * 0.32 * (1.0 - v)), |p, _| Color::srgba(0.8, 0.9, 1.0, 1.0 - p.x / 26.0));
            g
        });
        tag!(put!(m, light, Transform::from_xyz(0.0, -400.0, 0.0)), NotShadowCaster, Piece::Comet);
        let m = kit.cached("ciudad: noria", ferris);
        tag!(put!(m, glow, Transform::from_xyz(-33.0, 6.0, -66.0).with_rotation(Quat::from_rotation_y(0.4))), NotShadowCaster, Piece::Turn(Vec3::Z, 0.16));
        kids.push(crate::sky::dome(kit, hex(0x4a1f7c), hex(0x05071c)));
    }
    // Rellenos sin sombras: rosa por detrás, que recorta las siluetas, y cálido desde el tambor.
    for (at, c, power, range) in [(Vec3::new(-7.0, 9.0, -8.0), hex(0xff7ad8), 2_600_000.0, 24.0), (Vec3::new(8.0, 8.5, -7.0), hex(0x7aa8ff), 2_300_000.0, 24.0), (Vec3::new(0.0, 7.4, 10.5), hex(0xffe2b4), 1_500_000.0, 20.0)] {
        kids.push(kit.commands.spawn((PointLight { color: c, intensity: power, range, radius: 0.6, shadows_enabled: false, ..default() }, Transform::from_translation(at))).id());
    }
    kids
}

/// El puntero, al pie del tambor y algo echado hacia él: la punta se queda bajo las letras.
const POINTER: Transform = Transform { translation: Vec3::new(0.0, 0.48, 8.2), rotation: Quat::IDENTITY, scale: Vec3::splat(0.72) };
/// Su pie, bajo para no taparlo.
const FOOT: Vec3 = Vec3::new(0.85, 0.5, 0.85);
/// Lo que se echa hacia el tambor.
const LEAN: f32 = -0.3;

/// La punta del puntero y el borde de su pie, que es lo más bajo que se ve de él.
#[cfg(test)]
pub fn pointer_ends() -> (Vec3, Vec3) {
    (POINTER.translation + Quat::from_rotation_x(LEAN) * Vec3::Y * 1.66 * POINTER.scale.y, Vec3::new(0.0, 0.42, POINTER.translation.z + 0.8 * FOOT.z))
}

/// Lo más bajo que llegan las letras del sector de delante.
#[cfg(test)]
pub fn text_foot() -> Vec3 {
    let k = 0.17;
    around(0.0, FRONT[0].0 + (FRONT[1].0 - FRONT[0].0) * k, FRONT[0].1 + (FRONT[1].1 - FRONT[0].1) * k)
}

const LABEL_CELLS: f32 = LABEL / DIGIT.x + 0.2;

fn label_turn(v: i64, hub: bool) -> Quat {
    let total = LABEL_CELLS + v.max(0).to_string().len() as f32;
    digit_turn((LABEL / DIGIT.x - total) / 2.0, hub)
}

fn drum_mesh(kit: &mut Kit, kind: usize, gold: bool) -> Handle<Mesh> {
    if gold {
        let n = cells(kind).len();
        kit.cached_kind("tambor: armazón", n, || frame(n))
    } else {
        kit.cached_kind("tambor: paneles", kind, || panels(kind))
    }
}

// ---------------------------------------------------------------- Movimiento

/// Cuánto empuja la clavija a la lengüeta según lo que lleva recorrido el sector.
fn push(f: f32) -> f32 {
    smooth(0.8, 1.0, f) * 0.3
}

pub fn animate(time: Res<Time>, mut show: ResMut<Show>, mut kit: Kit, mut q: Query<(&Piece, &mut Transform, &mut Visibility, Option<&mut Mesh3d>)>) {
    let (t, dt) = (time.elapsed_secs(), time.delta_secs());
    let g = &mut *show;
    // Cambio de tambor: se pliega, y el que se despliega ya es otro.
    let goal = if g.shown == g.drum { 1.0 } else { 0.0 };
    g.squash += (goal - g.squash).clamp(-dt * 3.4, dt * 3.4);
    if g.squash <= 0.0 {
        g.shown = g.drum;
    }
    g.lever_up = (g.lever_up + if g.drum == LUCKY && g.pullable { dt } else { -dt } * 2.2).clamp(0.0, 1.0);
    // El bote cuenta hasta su cifra.
    let gap = g.pot as f32 - g.counted;
    g.counted += gap.signum() * gap.abs().min((gap.abs() * 3.0).max(180.0) * dt);
    let pot = g.counted.round() as i64;
    // La lengüeta: cada clavija la dobla y, al soltarla, tiembla.
    let n = if g.shown == LUCKY { LUCKY_SECTORS } else { cells(g.shown).len() };
    let f = (g.now().rem_euclid(TAU) / TAU * n as f32).fract();
    let bent = push(f);
    for _ in 0..4 {
        let h = dt.min(0.05) / 4.0;
        let (x, v) = g.tongue;
        let v = v + ((bent - x) * 2400.0 - v * 16.0) * h;
        g.tongue = (x + v * h, v);
    }
    g.tongue.0 = g.tongue.0.clamp(-0.35, 0.5);
    // La pantalla del fondo corre, y más deprisa si hay emoción.
    let rush = if g.spinning || g.party { 3.2 } else { 1.0 };
    g.scroll = (g.scroll + dt * 0.07 * rush).fract();
    if let Some(m) = kit.materials.get_mut(&SCREEN) {
        m.uv_transform = Affine2::from_translation(Vec2::new(g.scroll, 0.0));
        let pulse = if g.party { 3.0 + 0.9 * (t * 9.0).sin() } else { 2.1 + 0.25 * (t * 1.7).sin() };
        m.base_color = Color::LinearRgba(LinearRgba::rgb(pulse, pulse, pulse));
    }
    let (turn, fold) = (turned(g.now()), 1.0 - (1.0 - g.squash.clamp(0.0, 1.0)).powi(2));
    for (p, mut at, mut seen, mesh) in &mut q {
        match *p {
            Piece::Drum { gold, mirror } => {
                at.rotation = turn;
                // Se pliega contra la peana.
                at.scale = Vec3::new(1.0, (if mirror { -1.0 } else { 1.0 }) * fold.max(0.02), 1.0);
                at.translation.y = (if mirror { -1.0 } else { 1.0 }) * (1.0 - fold) * 0.9;
                if let Some(mut m) = mesh {
                    let want = drum_mesh(&mut kit, g.shown, gold);
                    if m.0 != want {
                        m.0 = want;
                    }
                }
            }
            Piece::Posts => {
                // Al cambiar de tambor se esconden con él: el que sale puede venir girado.
                at.rotation = turn;
                at.translation.y = (fold - 1.0) * 1.5;
            }
            Piece::Lever(part) => {
                let up = smooth(0.0, 1.0, g.lever_up);
                let (tilt, len) = g.lever;
                let spin = Quat::from_rotation_z(-tilt);
                *at = match part {
                    0 => Transform::from_translation(LEVER.0),
                    1 => Transform::from_translation(LEVER.0).with_rotation(spin).with_scale(Vec3::new(1.0, len / LEVER.1, 1.0)),
                    _ => Transform::from_translation(lever_ball(tilt, len)).with_rotation(spin),
                };
                at.translation.y -= (1.0 - up) * 2.3;
                seen.set_if_neq(if up > 0.0 { Visibility::Inherited } else { Visibility::Hidden });
            }
            Piece::Pointer => at.rotation = Quat::from_rotation_x(LEAN) * Quat::from_rotation_z(g.tongue.0),
            Piece::Chase(k, of) => {
                let pace = if g.spinning || g.party { 11.0 } else { 3.0 };
                let on = (t * pace) as usize % of == k;
                // Encendida asoma; apagada se mete detrás del oro.
                seen.set_if_neq(if of == 2 && !on || of == 3 && on && (g.spinning || g.party) { Visibility::Hidden } else { Visibility::Inherited });
            }
            Piece::Digit(slot, hub) => {
                let d = digit(pot, slot, LABEL_CELLS);
                seen.set_if_neq(if d.is_some() && (hub || g.big) { Visibility::Inherited } else { Visibility::Hidden });
                if let (Some((d, x)), Some(mut m)) = (d, mesh) {
                    at.rotation = digit_turn(x, hub);
                    let want = digit_mesh(&mut kit, d, hub);
                    if m.0 != want {
                        m.0 = want;
                    }
                }
            }
            Piece::Label(hub) => {
                at.rotation = label_turn(pot, hub);
                seen.set_if_neq(if hub || g.big { Visibility::Inherited } else { Visibility::Hidden });
            }
            Piece::Shade => {
                seen.set_if_neq(if g.big { Visibility::Inherited } else { Visibility::Hidden });
            }
            Piece::Beam(k) => {
                let s = if g.party { 2.2 } else { 1.0 };
                at.rotation = Quat::from_euler(EulerRot::XYZ, 0.16 * (t * 0.31 * s + k * 1.9).sin() - 0.06, 0.0, 0.2 * (t * 0.27 * s + k * 2.7).sin());
            }
            Piece::Turn(axis, speed) => at.rotate_local(Quat::from_axis_angle(axis, speed * dt)),
            Piece::Flash => {
                let on = g.flash.is_some() && (t * 5.0).fract() < 0.65;
                seen.set_if_neq(if on { Visibility::Inherited } else { Visibility::Hidden });
                if let Some(k) = g.flash {
                    at.rotation = turn * Quat::from_rotation_y(azimuth(k, n));
                }
            }
            Piece::Twinkle(k) => at.scale = Vec3::splat(1.0 + 0.004 * (t * 1.3 + k as f32 * 2.0).sin()),
            Piece::Comet => {
                let k = (t / 11.0).fract() * 11.0;
                *at = Transform::from_xyz(90.0 - k * 95.0, 104.0 - k * 30.0, -150.0).with_rotation(Quat::from_rotation_z(0.306));
            }
        }
    }
}

// ---------------------------------------------------------------- Foto de la tarjeta

/// El plató en pequeño para la tarjeta del menú: la cámara, la pone quien lo pide.
pub fn miniature(kit: &mut Kit) -> Vec<Entity> {
    let mut show = Show::new(1, 5000);
    // Con la suerte delante, que es lo que más llama.
    let k = cells(1).iter().position(|c| *c == super::spin_off::LUCKY_CELL).unwrap_or(0);
    show.angle = azimuth(k, cells(1).len());
    build(kit, &show, 4, false, false)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Lo que la cuenta dice que ha salido es lo que se ve justo encima del puntero.
    #[test]
    fn the_sector_in_front_is_the_one_that_counts() {
        for n in [22, LUCKY_SECTORS] {
            for k in 0..n {
                for edge in [0.04, 0.5, 0.96] {
                    let angle = (k as f32 + edge) / n as f32 * TAU + 3.0 * TAU;
                    // El centro del sector, tras el giro, queda a menos de medio sector del frente.
                    let seen = turned(angle) * around(azimuth(k, n), 1.0, 0.0);
                    assert!(seen.x.atan2(seen.z).abs() < TAU / n as f32 / 2.0, "sector {k} de {n}");
                    // Y con el borde de salida ya gastado, el siguiente viene por la derecha.
                    let next = turned(angle) * around(azimuth(k + 1, n), 1.0, 0.0);
                    assert!(next.x > seen.x);
                }
            }
        }
    }

    #[test]
    fn drum_panels_face_outwards_and_match_their_sheet() {
        for kind in 0..=LUCKY {
            let c = cells(kind);
            assert_eq!(c.len(), if kind == LUCKY { LUCKY_SECTORS } else { 22 });
            assert!(c.iter().all(|k| *k < COLS * ROWS / 2));
        }
        assert!(plates(8).len() <= COLS * ROWS / 2);
        let g = panels(0);
        assert!((0..g.vertex_count()).all(|i| g.normal(i).y > 0.0), "todo mira hacia fuera o hacia arriba");
    }

    #[test]
    fn the_pot_is_centred() {
        assert_eq!(digit(507, 0, 0.0), Some((5, -1.0)));
        assert_eq!(digit(507, 2, 0.0), Some((7, 1.0)));
        assert_eq!(digit(507, 3, 0.0), None);
        assert_eq!(digit(99_999, 4, 0.0), Some((9, 2.0)));
    }

    /// La cámara de la presentación baja sin atravesar nada y acaba donde empieza la ronda.
    #[test]
    fn the_flight_ends_at_the_door() {
        let (eye, look) = flight(1.0);
        assert!(eye.distance(FACADE.0) < 1e-3 && look.distance(FACADE.1) < 1e-3);
        assert!((0..=50).all(|i| flight(i as f32 / 50.0).0.with_y(0.0).length() > 25.0));
    }
}
