//! Los telones: con qué se tapa el mapa y se destapa el minijuego. Hay uno por modo, y cada uno
//! son unas cuantas piezas que se cierran y se abren a su manera. Se ven con la cámara de
//! `mod.rs`: el suelo está en `y = 0`, la pared en `z = WALL` y el centro de la pantalla en `x = 0`.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use bevy::prelude::*;

use super::{Beat, EYE, FOV};
use crate::audio::Sfx;
use crate::catalog::Mode;
use crate::geo::*;
use crate::minigames::decor::{curtain, dice, star};
use crate::state::PLAYER_COLORS;
use crate::textures::Tex;

/// Plano de la pared que lo tapa todo.
pub const WALL: f32 = -1.5;
/// Borde delantero del suelo.
pub const EDGE: f32 = 2.0;
/// Lo que mide cada hoja hacia fuera: de sobra para una pantalla panorámica.
const LONG: f32 = 15.0;
/// Alto desde el que cae, o al que se hunde, lo que no entra por los lados.
const FAR: f32 = 11.6;
/// Radio de la bola del bingo con la pantalla en 16:9.
const BALL: f32 = 8.4;
const WIDE: f32 = 16.0 / 9.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Theme {
    /// Desde el menú, sin modo: rayas de caramelo.
    Menu,
    /// Portal de piedra, con vagonetas.
    Isle,
    /// Postal que se junta y se sella, con avionetas.
    Tour,
    /// Tres columnas de color que caen del techo.
    Trio,
    /// Telón de terciopelo.
    Wheel,
    /// Una bola enorme que rueda y se parte.
    Bingo,
    /// Las dos mitades de un corazón.
    Friends,
    /// Una ola que sube con todos en la balsa.
    Boat,
    /// Cartas de memoria que se dan la vuelta.
    Pairs,
}

/// Cómo se mueve una pieza. Los signos dicen el lado: -1 izquierda o abajo, 1 derecha o arriba.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Motion {
    Slide(f32),
    /// Se recoge contra su lado, como una cortina.
    Gather(f32),
    /// Entra rodando desde la izquierda y se parte en dos.
    Roll(f32),
    /// Por dónde entra y por dónde se va.
    Fall(f32, f32),
    /// Suelo que asoma enseguida desde abajo. Se va hacia su lado o, con 0, por donde vino.
    Rise(f32),
    Flip,
}

pub struct Piece {
    pub name: &'static str,
    pub kind: usize,
    pub make: fn(usize) -> Geo,
    pub motion: Motion,
    pub rest: Vec3,
    /// Turno dentro del movimiento, de 0 a 1.
    pub lag: f32,
}

/// Cuánto se escalonan las piezas que van por turnos.
const STAGGER: f32 = 0.45;

fn piece(name: &'static str, kind: usize, make: fn(usize) -> Geo, motion: Motion) -> Piece {
    Piece { name, kind, make, motion, rest: Vec3::ZERO, lag: 0.0 }
}

/// Semiancho de lo que se ve a la altura `z`.
pub fn half_at(z: f32, aspect: f32) -> f32 {
    (EYE.z - z) * (FOV / 2.0).tan() * aspect.max(WIDE)
}

pub fn half(aspect: f32) -> f32 {
    half_at(WALL, aspect)
}

/// Lo que recorre una hoja para salir de la pantalla.
fn travel(aspect: f32) -> f32 {
    half(aspect) + 0.9
}

/// De 0, fuera de la vista, a 1, cerrado del todo.
pub fn shut(theme: Theme, beat: Beat, k: f32, lag: f32) -> f32 {
    let own = ((k - lag * STAGGER) / (1.0 - STAGGER * f32::from(u8::from(theme.staggered())))).clamp(0.0, 1.0);
    match beat {
        Beat::Close => match theme {
            // La tela y el agua frenan al llegar; lo demás se cierra de golpe.
            Theme::Wheel | Theme::Boat | Theme::Pairs => 1.0 - (1.0 - own).powi(2),
            _ => own.powf(1.45),
        },
        Beat::Hold | Beat::Show => 1.0,
        Beat::Open => 1.0 - own.powf(1.9),
    }
}

/// Lo mismo, para un suelo que tiene que estar antes de que alguien lo pise.
fn risen(beat: Beat, k: f32) -> f32 {
    match beat {
        Beat::Close => 1.0 - (1.0 - (k * 2.4).min(1.0)).powi(2),
        Beat::Hold | Beat::Show => 1.0,
        Beat::Open => 1.0 - k.powf(1.9),
    }
}

impl Theme {
    pub fn of(mode: Mode) -> Self {
        match mode {
            Mode::Island => Theme::Isle,
            Mode::WorldTour => Theme::Tour,
            Mode::ColorTrio => Theme::Trio,
            Mode::LuckyWheel => Theme::Wheel,
            Mode::Bingo => Theme::Bingo,
            Mode::Friendship => Theme::Friends,
            Mode::BalanceBoat => Theme::Boat,
            Mode::Pairs => Theme::Pairs,
            _ => Theme::Menu,
        }
    }

    #[cfg(test)]
    pub const ALL: [Theme; 9] = [Theme::Menu, Theme::Isle, Theme::Tour, Theme::Trio, Theme::Wheel, Theme::Bingo, Theme::Friends, Theme::Boat, Theme::Pairs];

    fn staggered(self) -> bool {
        matches!(self, Theme::Trio | Theme::Pairs)
    }

    /// Color de los rótulos.
    pub fn color(self) -> Color {
        match self {
            Theme::Menu => hex(0xef3e7f),
            Theme::Isle => hex(0xd8741a),
            Theme::Tour => hex(0x1583b5),
            Theme::Trio => hex(0x7857ea),
            Theme::Wheel => hex(0xc01f6e),
            Theme::Bingo => hex(0xb52a9c),
            Theme::Friends => hex(0xe0457f),
            Theme::Boat => hex(0x1668b0),
            Theme::Pairs => hex(0x15807c),
        }
    }

    /// Color de lo que se vería por una rendija.
    pub fn wall(self) -> Color {
        match self {
            Theme::Isle => hex(0x8d7455),
            Theme::Tour => hex(0x8fd0ee),
            Theme::Wheel => hex(0x7c1436),
            Theme::Boat => hex(0x1c6fae),
            t => lighten(t.color(), 0.25),
        }
    }

    /// Lo que suena al cerrarse.
    pub fn slam(self) -> Sfx {
        match self {
            Theme::Isle => Sfx::Quake,
            Theme::Tour | Theme::Bingo => Sfx::Bonk,
            Theme::Trio => Sfx::Note(3),
            Theme::Wheel => Sfx::Bell,
            Theme::Friends => Sfx::Heart,
            Theme::Boat => Sfx::Splash,
            Theme::Pairs => Sfx::Shutter,
            Theme::Menu => Sfx::Land,
        }
    }

    /// Cuánto tiembla la cámara al cerrarse.
    pub fn weight(self) -> f32 {
        match self {
            Theme::Isle | Theme::Bingo => 0.12,
            Theme::Wheel | Theme::Boat | Theme::Pairs => 0.0,
            _ => 0.05,
        }
    }

    /// Polvo, espuma o papelillos del golpe.
    pub fn dust(self) -> Color {
        match self {
            Theme::Isle => hex(0xe2cda6),
            Theme::Boat => hex(0xeafaff),
            Theme::Tour => hex(0xfff6e2),
            Theme::Wheel => hex(0xffd76a),
            t => lighten(t.color(), 0.6),
        }
    }

    /// Lo que se mueve quien está en `x`, para ir siempre pegado a su pieza.
    pub fn shift(self, x: f32, beat: Beat, k: f32, aspect: f32) -> Vec3 {
        let side = if x < 0.0 { -1.0 } else { 1.0 };
        match self {
            Theme::Trio => {
                let c = column_of(x, aspect);
                let away = 1.0 - shut(self, beat, k, c as f32 / 2.0);
                Vec3::Y * FAR * away * if beat == Beat::Close || c != 1 { 1.0 } else { -1.0 }
            }
            Theme::Boat => Vec3::NEG_Y * FAR * (1.0 - shut(self, beat, k, 0.0)),
            Theme::Pairs => Vec3::NEG_Y * FAR * (1.0 - risen(beat, k)),
            _ => Vec3::X * side * (1.0 - shut(self, beat, k, 0.0)) * travel(aspect),
        }
    }

    pub fn pieces(self) -> Vec<Piece> {
        let leaves = |name, make: fn(usize) -> Geo| vec![piece(name, 0, make, Motion::Slide(-1.0)), piece(name, 1, make, Motion::Slide(1.0))];
        match self {
            Theme::Menu => leaves("telón: caramelo", candy),
            Theme::Isle => leaves("telón: portal", gate),
            Theme::Tour => leaves("telón: postal", postcard),
            Theme::Friends => leaves("telón: corazón", hearts),
            Theme::Trio => (0..3)
                .map(|c| {
                    let exit = if c == 1 { -1.0 } else { 1.0 };
                    Piece { rest: Vec3::X * (c as f32 - 1.0), lag: c as f32 / 2.0, ..piece("telón: columna", c, column, Motion::Fall(1.0, exit)) }
                })
                .collect(),
            Theme::Wheel => vec![
                piece("telón: terciopelo", 0, velvet, Motion::Gather(-1.0)),
                piece("telón: terciopelo", 1, velvet, Motion::Gather(1.0)),
                piece("telón: tarima", 0, boards, Motion::Slide(-1.0)),
                piece("telón: tarima", 1, boards, Motion::Slide(1.0)),
            ],
            Theme::Bingo => vec![
                piece("telón: bola", 0, bingo_ball, Motion::Roll(-1.0)),
                piece("telón: bola", 1, bingo_ball, Motion::Roll(1.0)),
                piece("telón: raíl", 0, rail, Motion::Rise(-1.0)),
                piece("telón: raíl", 1, rail, Motion::Rise(1.0)),
            ],
            Theme::Boat => (0..3)
                .map(|c| Piece { rest: Vec3::Z * (WALL - 0.5 + 0.25 * c as f32), ..piece("telón: ola", c, wave, Motion::Fall(-1.0, -1.0)) })
                .chain([piece("telón: balsa", 0, raft, Motion::Fall(-1.0, -1.0))])
                .collect(),
            Theme::Pairs => (0..15)
                .map(|c| {
                    let (x, y) = (c % 5, c / 5);
                    Piece { rest: Vec3::new(x as f32 - 2.0, -1.2 + 2.6 * y as f32, WALL), lag: (x + 2 - y) as f32 / 6.0, ..piece("telón: carta", c % 2, card, Motion::Flip) }
                })
                .chain([piece("telón: tapete", 0, felt, Motion::Rise(0.0))])
                .collect(),
        }
    }
}

/// En cuál de las tres columnas del trío cae `x`.
pub fn column_of(x: f32, aspect: f32) -> usize {
    ((x / half(aspect) + 1.0) * 1.5).clamp(0.0, 2.0) as usize
}

impl Piece {
    pub fn pose(&self, theme: Theme, beat: Beat, k: f32, aspect: f32) -> Transform {
        let c = shut(theme, beat, k, self.lag);
        let away = 1.0 - c;
        let wide = half(aspect);
        // Las piezas que se cuentan por columnas se ensanchan con la pantalla.
        let fit = aspect.max(WIDE) / WIDE;
        let at = Transform::from_translation(self.rest);
        match self.motion {
            Motion::Slide(s) => at.with_translation(self.rest + Vec3::X * s * travel(aspect) * away),
            Motion::Gather(s) => Transform::from_xyz(s * LONG, 0.0, WALL - 0.3).with_scale(Vec3::new(1.0 - away * (travel(aspect) + 0.4) / LONG, 1.0, 1.0 + 0.8 * away)),
            Motion::Roll(s) => {
                let r = BALL * fit;
                let (x, turn) = if beat == Beat::Close { (-(wide + r) * away, (wide + r) * away / r) } else { (s * (wide + 1.5) * away, -s * 0.5 * away) };
                Transform::from_xyz(x, EYE.y, WALL).with_rotation(Quat::from_rotation_z(turn)).with_scale(Vec3::splat(fit))
            }
            Motion::Fall(enter, leave) => {
                let mut at = at;
                if theme == Theme::Trio {
                    at.translation.x *= wide * 2.0 / 3.0;
                    at.scale.x = fit;
                }
                at.translation.y += FAR * away * if beat == Beat::Close { enter } else { leave };
                at
            }
            Motion::Rise(s) if s != 0.0 && beat == Beat::Open => at.with_translation(self.rest + Vec3::X * s * travel(aspect) * away),
            Motion::Rise(_) => at.with_translation(self.rest - Vec3::Y * FAR * (1.0 - risen(beat, k))),
            Motion::Flip => {
                let mut at = at;
                at.translation.x *= wide * 2.0 / 5.0;
                // De canto no se ve: así entra y sale de la nada.
                at.rotation = Quat::from_rotation_y(if beat == Beat::Close { away } else { -away } * FRAC_PI_2);
                at.scale = if c <= 0.01 { Vec3::splat(1e-4) } else { Vec3::new(fit, 1.0, 1.0) };
                at
            }
        }
    }
}

// ---------------------------------------------------------------- Piezas

/// Media vuelta de un contorno que empieza arriba y gira por la izquierda, como `star_outline`.
fn half_rim(outline: &[Vec2], right: bool, at: Vec3) -> Vec<Vec3> {
    let n = outline.len();
    let from = if right { n / 2 } else { 0 };
    (0..=n / 2).map(|i| at + outline[(from + i) % n].extend(0.0)).collect()
}

fn half_of(g: &mut Geo, outline: &[Vec2], right: bool, at: Vec3, color: Color) {
    g.fan(at, &half_rim(outline, right, at), |_| Vec3::Z, color);
}

/// Contorno con cuerpo: el tubo que remata una media figura.
fn trim(g: &mut Geo, outline: &[Vec2], right: bool, at: Vec3, r: f32, color: Color) {
    g.tube(&half_rim(outline, right, at), r, color);
}

fn round(r: f32) -> Vec<Vec2> {
    (0..48).map(|i| Vec2::from_angle(FRAC_PI_2 + i as f32 / 48.0 * TAU) * r).collect()
}

/// Bloque de suelo de una hoja, de `x = 0` hacia su lado.
fn ledge(g: &mut Geo, s: f32, t: Tex, top: Color) {
    let (mid, deep) = ((WALL - 0.4 + EDGE) / 2.0, (EDGE - WALL + 0.4) / 2.0);
    g.tex(t).block(Vec3::new(s * LONG / 2.0, -2.0, mid), Vec3::new(LONG / 2.0, 2.0, deep), top);
}

fn side(k: usize) -> f32 {
    [-1.0, 1.0][k]
}

/// Hoja del portal: sillares, medio sol labrado, enredaderas y una vía en el suelo.
fn gate(k: usize) -> Geo {
    let (s, mut g) = (side(k), Geo::new());
    let tones = [hex(0xe0d3b4), hex(0xd0c4a6), hex(0xeee3c6), hex(0xc4ba9f)];
    g.tex(Tex::Plain).block(Vec3::new(s * LONG / 2.0, 3.0, WALL - 0.45), Vec3::new(LONG / 2.0, 9.0, 0.2), hex(0x8f8567));
    for row in 0..10usize {
        let (y, off) = (-1.0 + row as f32 * 1.06, if row % 2 == 0 { 0.0 } else { 0.85 });
        for col in 0..9usize {
            let (a, b) = ((col as f32 * 1.7 - off).max(0.0), (col + 1) as f32 * 1.7 - off);
            let d = dice(row * 31 + col * 7 + k * 5);
            g.tex(Tex::Sand).stone(Vec3::new(s * (a + b) / 2.0, y, WALL - 0.24 + 0.1 * d), Quat::IDENTITY, Vec3::new((b - a) / 2.0 - 0.03, 0.5, 0.24), 0.09, darken(tones[(row * 3 + col + k) % 4], 0.12 * d));
            // Musgo en las juntas.
            if d > 0.72 {
                g.tex(Tex::Leaf).ellipsoid_res(Vec3::new(s * (a + 0.4 + 0.5 * d), y + 0.47, WALL - 0.02), Vec3::new(0.34, 0.09, 0.1), hex(0x6f9a45), 10, 6);
            }
        }
    }
    // Medio sol, que se completa al cerrarse.
    let centre = Vec3::new(0.0, 2.2, WALL + 0.22);
    g.tex(Tex::Plain);
    half_of(&mut g, &round(1.75), k == 1, centre, hex(0x3f7f86));
    trim(&mut g, &round(1.75), k == 1, centre, 0.13, hex(0xf2c14e));
    half_of(&mut g, &star_outline(8, 1.45, 0.95), k == 1, centre + Vec3::Z * 0.05, hex(0xe8782f));
    half_of(&mut g, &round(0.72), k == 1, centre + Vec3::Z * 0.1, hex(0xf5a24a));
    g.tex(Tex::Metal).rounded_box(Vec3::new(s * 0.09, 3.0, WALL + 0.12), Vec3::new(0.09, 9.0, 0.16), 0.04, hex(0xc9983e));
    // Enredaderas que cuelgan.
    for v in 0..7usize {
        let d = |i: usize| dice(v * 13 + i + k * 101);
        let (x, long) = (s * (1.3 + v as f32 * 1.05 + 0.5 * d(0)), 1.0 + 2.4 * d(1));
        let pts: Vec<Vec3> = (0..=6).map(|i| Vec3::new(x + 0.12 * (i as f32 * 1.3 + d(2) * 6.0).sin(), 5.6 - long * i as f32 / 6.0, WALL + 0.2)).collect();
        g.tex(Tex::Leaf).tube(&pts, 0.045, hex(0x3f7d38));
        for (i, p) in pts.iter().enumerate().skip(1) {
            let a = if i % 2 == 0 { 1.0 } else { -1.0 };
            g.ellipsoid_res(*p + Vec3::new(a * 0.13, 0.0, 0.05), Vec3::new(0.17, 0.1, 0.05), [hex(0x5aa845), hex(0x78bf4e)][i % 2], 8, 6);
        }
    }
    ledge(&mut g, s, Tex::Sand, hex(0xd8c9a4));
    g.tex(Tex::Sand).stone(Vec3::new(s * LONG / 2.0, -0.13, EDGE), Quat::IDENTITY, Vec3::new(LONG / 2.0, 0.13, 0.12), 0.05, hex(0xf0e4c4));
    for i in 0..14 {
        g.tex(Tex::Wood).rounded_box(Vec3::new(s * (0.35 + i as f32 * 0.9), 0.02, -0.5), Vec3::new(0.13, 0.05, 0.85), 0.03, hex(0x7a5232));
    }
    for z in [-0.98f32, -0.02] {
        g.tex(Tex::Metal).block(Vec3::new(s * LONG / 2.0, 0.09, z), Vec3::new(LONG / 2.0, 0.035, 0.04), hex(0x8c93a5));
    }
    g
}

/// Mar pintado: el azul de base con sus vetas claras.
fn swell(c: Color, p: Vec3) -> Color {
    let v = (p.y * 7.0 + 0.7 * (p.x * 1.3).sin() + 0.4 * (p.x * 2.9 + p.y).cos()).sin();
    lighten(c, 0.16 * ((v - 0.35) / 0.4).clamp(0.0, 1.0))
}

/// Media postal: cielo, mar, islas y el borde dentado de un sello.
fn postcard(k: usize) -> Geo {
    let (s, mut g) = (side(k), Geo::new());
    let plane = |u: f32| s * LONG / 2.0 + (u - 0.5) * LONG;
    g.tex(Tex::Plain).surface(2, 12, false, |u, v| Vec3::new(plane(u), 0.9 + v * 8.0, WALL), |p, _| mix(hex(0xd8f2fb), hex(0x3f9fdc), ((p.y - 1.5) / 4.0).clamp(0.0, 1.0)));
    g.tex(Tex::Plain).surface(40, 40, false, |u, v| Vec3::new(plane(u), -1.0 + v * 2.2, WALL + 0.02), |p, _| swell(mix(hex(0x1f8fc0), hex(0x62cfdc), ((p.y + 0.2) / 1.4).clamp(0.0, 1.0)), p));
    // Lomas de recuerdo.
    for (x, r, c) in [(2.4f32, 1.5f32, hex(0x6cbf63)), (4.3, 1.1, hex(0x4ea768)), (6.8, 1.8, hex(0x7fca6a))] {
        g.tex(Tex::Grass).ellipsoid_res(Vec3::new(s * x, 1.15, WALL + 0.02), Vec3::new(r, r * 0.62, 0.12), c, 20, 10);
        g.tex(Tex::Sand).ellipsoid_res(Vec3::new(s * x, 1.1, WALL + 0.06), Vec3::new(r * 1.25, 0.16, 0.12), hex(0xf4dfae), 20, 8);
    }
    for (i, (x, y)) in [(1.6f32, 4.3f32), (4.6, 3.7), (6.4, 4.7)].into_iter().enumerate() {
        for (dx, r) in [(-0.45f32, 0.3f32), (0.0, 0.42), (0.45, 0.28)] {
            g.tex(Tex::Plain).ellipsoid_res(Vec3::new(s * x + dx, y + 0.08 * i as f32, WALL + 0.03), Vec3::new(r * 1.2, r * 0.8, 0.1), Color::WHITE, 14, 9);
        }
    }
    // Medio sol en la junta y el borde perforado, que encaja con el de la otra mitad.
    let sun = Vec3::new(0.0, 3.0, WALL + 0.05);
    half_of(&mut g, &round(1.15), k == 1, sun, hex(0xf58a5c));
    trim(&mut g, &round(1.15), k == 1, sun, 0.07, hex(0xfff3cf));
    for i in 0..34 {
        g.tex(Tex::Plain).ellipsoid_res(Vec3::new(s * 0.1, -3.0 + i as f32 * 0.36, WALL + 0.1), Vec3::new(0.13, 0.16, 0.06), hex(0xfffaf0), 10, 7);
    }
    ledge(&mut g, s, Tex::Plain, hex(0xfff6e2));
    // Filo de correo aéreo.
    for i in 0..22 {
        let c = [hex(0xe5404a), hex(0xfff6e2), hex(0x2468b8), hex(0xfff6e2)][i % 4];
        let x = 0.35 + i as f32 * 0.62;
        g.prism(&[Vec2::new(x - 0.36, -0.3), Vec2::new(x + 0.26, -0.3), Vec2::new(x + 0.36, -0.05), Vec2::new(x - 0.26, -0.05)].map(|p| p * Vec2::new(s, 1.0)), 0.04, Transform::from_xyz(0.0, 0.0, EDGE + 0.01), c);
    }
    g
}

/// Las dos mitades de un corazón sobre un papel de lunares.
fn hearts(k: usize) -> Geo {
    let (s, mut g) = (side(k), Geo::new());
    let paper = [hex(0xff9dbd), hex(0xb79bff)][k];
    g.tex(Tex::Cloth).block(Vec3::new(s * LONG / 2.0, 3.0, WALL - 0.2), Vec3::new(LONG / 2.0, 9.0, 0.2), paper);
    g.tex(Tex::Plain);
    for i in 0..60usize {
        let (c, r) = (i % 10, i / 10);
        let x = 0.5 + c as f32 * 1.15 + if r % 2 == 0 { 0.0 } else { 0.57 };
        g.ellipsoid_res(Vec3::new(s * x, 0.3 + r as f32 * 1.0, WALL), Vec3::new(0.15, 0.15, 0.04), lighten(paper, 0.45), 12, 7);
    }
    let centre = Vec3::new(0.0, 2.35, WALL + 0.1);
    let big = heart_outline(2.15);
    half_of(&mut g, &big, k == 1, centre, Color::WHITE);
    trim(&mut g, &big, k == 1, centre, 0.12, Color::WHITE);
    half_of(&mut g, &heart_outline(1.8), k == 1, centre + Vec3::Z * 0.1, [hex(0xf0447c), hex(0x7a55e8)][k]);
    ledge(&mut g, s, Tex::Wood, hex(0xf3c79c));
    g.tex(Tex::Plain).rounded_box(Vec3::new(s * LONG / 2.0, -0.12, EDGE), Vec3::new(LONG / 2.0, 0.12, 0.1), 0.05, Color::WHITE);
    g
}

/// Rayas de caramelo en diagonal con los colores de los jugadores y media estrella.
fn candy(k: usize) -> Geo {
    let (s, mut g) = (side(k), Geo::new());
    let base = [hex(0xff6fa3), hex(0x4aa8ff)][k];
    g.tex(Tex::Plain).block(Vec3::new(s * LONG / 2.0, 3.0, WALL - 0.25), Vec3::new(LONG / 2.0, 9.0, 0.2), base);
    // Nacen en la junta y suben hacia fuera: hacen punta con las de enfrente.
    for i in 0..13 {
        let y = -8.0 + i as f32 * 1.5;
        let c = lighten(PLAYER_COLORS[(i * 3 + k * 4) % 8], 0.22);
        g.prism(&[Vec2::new(0.0, y), Vec2::new(LONG, y + 6.0), Vec2::new(LONG, y + 6.75), Vec2::new(0.0, y + 0.75)].map(|p| p * Vec2::new(s, 1.0)), 0.06, Transform::from_xyz(0.0, 0.0, WALL), c);
    }
    let centre = Vec3::new(0.0, 2.3, WALL + 0.12);
    half_of(&mut g, &round(1.7), k == 1, centre, Color::WHITE);
    trim(&mut g, &round(1.7), k == 1, centre, 0.12, hex(0xffe9a8));
    half_of(&mut g, &star_outline(5, 1.4, 0.66), k == 1, centre + Vec3::Z * 0.06, hex(0xffb81f));
    ledge(&mut g, s, Tex::Plain, hex(0xfdf3ff));
    g.rounded_box(Vec3::new(s * LONG / 2.0, -0.13, EDGE), Vec3::new(LONG / 2.0, 0.13, 0.1), 0.05, darken(base, 0.08));
    g
}

/// Medio telón, con el origen en su lado de fuera para recogerse hacia allí.
fn velvet(k: usize) -> Geo {
    let (s, mut g) = (side(k), Geo::new());
    let c = hex(0xc3204c);
    g.append(&curtain(LONG, 14.0, c), Transform::from_xyz(-s * LONG / 2.0, -5.0, 0.0));
    // Fleco dorado por la junta y por abajo.
    g.tex(Tex::Metal);
    for i in 0..26 {
        g.ellipsoid_res(Vec3::new(-s * (LONG - 0.08), -1.0 + i as f32 * 0.3, 0.24), Vec3::new(0.09, 0.14, 0.09), hex(0xf0bd4a), 8, 6);
    }
    g.block(Vec3::new(-s * LONG / 2.0, 0.42, 0.24), Vec3::new(LONG / 2.0, 0.05, 0.03), hex(0xf0bd4a));
    for i in 0..50 {
        g.ellipsoid_res(Vec3::new(-s * (0.15 + i as f32 * 0.3), 0.26, 0.24), Vec3::new(0.05, 0.13, 0.04), hex(0xffd878), 6, 5);
    }
    // Ondas de tela arriba, con sus bombillas.
    for i in 0..8 {
        let x = LONG - 0.95 - i as f32 * 1.9;
        g.tex(Tex::Velvet).ellipsoid_res(Vec3::new(-s * x, 5.2, 0.4), Vec3::new(1.05, 0.85, 0.16), darken(c, 0.18), 20, 10);
        g.tex(Tex::Lamp).ball(Vec3::new(-s * x, 4.32, 0.5), 0.09, hex(0xffe9a0));
    }
    g
}

/// Tarima del plató, con bombillas en el canto.
fn boards(k: usize) -> Geo {
    let (s, mut g) = (side(k), Geo::new());
    ledge(&mut g, s, Tex::Parquet, hex(0xc98d58));
    g.tex(Tex::Metal).block(Vec3::new(s * LONG / 2.0, -0.2, EDGE), Vec3::new(LONG / 2.0, 0.2, 0.06), hex(0x5a1838));
    for i in 0..26 {
        g.tex(Tex::Lamp).ball(Vec3::new(s * (0.28 + i as f32 * 0.56), -0.2, EDGE + 0.09), 0.08, if i % 2 == 0 { hex(0xffe28a) } else { hex(0xff9ccb) });
    }
    g
}

/// Media bola de bingo vista de frente: abombada, con su círculo blanco y una estrella.
fn bingo_ball(k: usize) -> Geo {
    let mut g = Geo::new();
    let from = if k == 0 { FRAC_PI_2 } else { -FRAC_PI_2 };
    let dome = |r: f32| -1.6 + 1.45 * (1.0 - (r / BALL).powi(2)).max(0.0).sqrt();
    let (skin, band) = (hex(0xf0479f), hex(0xffc83a));
    g.tex(Tex::Plain).surface(
        64,
        56,
        false,
        |u, v| {
            let (a, r) = (from + u * PI, (1.0 - v) * BALL);
            Vec3::new(a.cos() * r, a.sin() * r, dome(r))
        },
        |p, _| {
            // Medio anillo de margen, para que el redondeo no dentee los bordes.
            let r = (p.xy().length() / BALL * 56.0).round() / 56.0 * BALL + 0.01;
            if r < 3.0 { Color::WHITE } else if r < 3.45 { darken(skin, 0.35) } else if (5.3..6.5).contains(&r) { band } else { skin }
        },
    );
    half_of(&mut g, &star_outline(5, 2.3, 1.05), k == 1, Vec3::Z * (dome(0.0) + 0.06), hex(0x7a4bdd));
    g
}

/// Media bandeja del bombo, por donde rueda la bola.
fn rail(k: usize) -> Geo {
    let (s, mut g) = (side(k), Geo::new());
    ledge(&mut g, s, Tex::Metal, hex(0xdcd3ee));
    g.tex(Tex::Plain).rounded_box(Vec3::new(s * LONG / 2.0, -0.12, EDGE), Vec3::new(LONG / 2.0, 0.14, 0.12), 0.06, hex(0xffc83a));
    g
}

/// Tapete de una pieza.
fn felt(_: usize) -> Geo {
    let mut g = Geo::new();
    for s in [-1.0, 1.0] {
        ledge(&mut g, s, Tex::Cloth, hex(0x2c8f80));
    }
    g.tex(Tex::Wood).rounded_box(Vec3::new(0.0, -0.12, EDGE), Vec3::new(LONG, 0.14, 0.12), 0.06, hex(0xf2c879));
    g
}

/// Columna de color del trío, con su foco pintado y su trozo de escenario.
fn column(k: usize) -> Geo {
    let mut g = Geo::new();
    let c = [hex(0xf5518c), hex(0xffb31f), hex(0x18b9ae)][k];
    let w = 2.06;
    g.tex(Tex::Cloth).block(Vec3::new(0.0, 2.2, WALL - 0.2), Vec3::new(w, 5.0, 0.2), c);
    // El charco de luz que baja del techo.
    g.tex(Tex::Plain).prism(&[Vec2::new(-0.35, 7.0), Vec2::new(-1.55, 0.0), Vec2::new(1.55, 0.0), Vec2::new(0.35, 7.0)], 0.02, Transform::from_xyz(0.0, 0.0, WALL + 0.01), lighten(c, 0.28));
    // Una camiseta grande de su color.
    let shirt = [(-0.35, 0.95), (-0.95, 0.72), (-1.2, 0.18), (-0.82, 0.0), (-0.66, 0.28), (-0.66, -0.95), (0.66, -0.95), (0.66, 0.28), (0.82, 0.0), (1.2, 0.18), (0.95, 0.72), (0.35, 0.95), (0.0, 0.76)].map(|(x, y)| Vec2::new(x, y));
    g.tex(Tex::Cloth).prism(&shirt, 0.1, Transform::from_xyz(0.0, 2.35, WALL + 0.08).with_scale(Vec3::new(1.15, 1.15, 1.0)), darken(c, 0.2));
    let (mid, deep) = ((WALL - 0.4 + EDGE) / 2.0, (EDGE - WALL + 0.4) / 2.0);
    g.tex(Tex::Plain).block(Vec3::new(0.0, -1.4, mid), Vec3::new(w, 1.4, deep), lighten(c, 0.5));
    g.tex(Tex::Lamp);
    for i in 0..6 {
        g.ball(Vec3::new(-1.7 + i as f32 * 0.68, -0.18, EDGE + 0.03), 0.075, hex(0xfff3c4));
    }
    g
}

/// Una capa de mar, de detrás a delante, con su cresta de espuma.
fn wave(k: usize) -> Geo {
    let mut g = Geo::new();
    let (c, top) = [(hex(0x2f9fd6), 6.1f32), (hex(0x1f82c2), 4.6), (hex(0x1769a8), 3.1)][k];
    let crest = move |x: f32| top + 0.36 * (x * 1.25 + k as f32 * 2.1).sin() + 0.14 * (x * 3.1 + k as f32).cos();
    let along = |i: usize| (i as f32 / 120.0 - 0.5) * 2.0 * LONG;
    g.tex(Tex::Plain).surface(
        150,
        64,
        false,
        |u, v| {
            let x = (u - 0.5) * 2.0 * LONG;
            Vec3::new(x, -5.0 + v * (crest(x) + 5.0), 0.0)
        },
        |p, _| swell(mix(darken(c, 0.16), lighten(c, 0.14), ((p.y + 1.0) / 6.0).clamp(0.0, 1.0)), p),
    );
    let rim: Vec<Vec3> = (0..=120).map(|i| Vec3::new(along(i), crest(along(i)), 0.03)).collect();
    g.tex(Tex::Snow).tube(&rim, 0.13, Color::WHITE);
    for i in 0..44usize {
        let x = (dice(i * 3 + k) - 0.5) * 2.0 * LONG;
        g.ball(Vec3::new(x, crest(x) - 0.3 - 0.9 * dice(i * 5 + k), 0.03), 0.04 + 0.09 * dice(i * 7 + k), hex(0xeafaff));
    }
    g
}

/// La balsa: troncos atados, y el mar que rompe delante.
fn raft(_: usize) -> Geo {
    let mut g = Geo::new();
    for i in 0..9usize {
        let z = -1.2 + i as f32 * 0.36;
        let c = [hex(0xc99258), hex(0xb67f49), hex(0xd6a469)][i % 3];
        g.tex(Tex::Bark).capsule(Vec3::new(-5.6 - 0.25 * dice(i), -0.19, z), Vec3::new(5.6 + 0.25 * dice(i + 9), -0.19, z), 0.19, 0.19, c);
    }
    for x in [-4.4f32, 0.0, 4.4] {
        g.tex(Tex::Cloth).rounded_box(Vec3::new(x, -0.04, 0.24), Vec3::new(0.09, 0.07, 1.66), 0.04, hex(0xf0e2c0));
    }
    let crest = |x: f32| -0.42 + 0.1 * (x * 1.7).sin() + 0.05 * (x * 4.1).cos();
    g.tex(Tex::Plain).surface(
        150,
        40,
        false,
        |u, v| {
            let x = (u - 0.5) * 2.0 * LONG;
            Vec3::new(x, -3.0 + v * (crest(x) + 3.0), EDGE + 0.05)
        },
        |p, _| swell(mix(hex(0x1769a8), hex(0x3aa6d8), ((p.y + 1.6) / 1.3).clamp(0.0, 1.0)), p),
    );
    let along = |i: usize| (i as f32 / 110.0 - 0.5) * 2.0 * LONG;
    let rim: Vec<Vec3> = (0..=110).map(|i| Vec3::new(along(i), crest(along(i)), EDGE + 0.06)).collect();
    g.tex(Tex::Snow).tube(&rim, 0.07, Color::WHITE);
    g
}

/// Dorso de una carta de Emparejados.
fn card(k: usize) -> Geo {
    let mut g = Geo::new();
    let c = [hex(0x16a095), hex(0x6a55d8)][k];
    let (w, h) = (1.26, 1.32);
    g.tex(Tex::Plain).block(Vec3::ZERO, Vec3::new(w, h, 0.05), hex(0xfffaf0));
    g.rounded_box(Vec3::Z * 0.03, Vec3::new(w - 0.09, h - 0.09, 0.05), 0.05, c);
    for (x, y) in [(-0.62, 0.7), (0.62, 0.7), (-0.62, -0.7), (0.62, -0.7), (0.0, 1.0), (0.0, -1.0), (-0.95, 0.0), (0.95, 0.0)] {
        g.prism(&[Vec2::new(0.0, 0.16), Vec2::new(-0.12, 0.0), Vec2::new(0.0, -0.16), Vec2::new(0.12, 0.0)], 0.03, Transform::from_xyz(x, y, 0.09), lighten(c, 0.4));
    }
    g.append(&star(0.5, hex(0xffd45c)), Transform::from_xyz(0.0, 0.0, 0.1).with_scale(Vec3::new(1.0, 1.0, 0.3)));
    g
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Al cerrarse, cada pieza está en su sitio; antes de entrar y al irse, fuera de la vista.
    #[test]
    fn curtains_shut_and_leave() {
        for aspect in [4.0 / 3.0, WIDE, 21.0 / 9.0] {
            for t in Theme::ALL {
                for p in t.pieces() {
                    let shut = p.pose(t, Beat::Show, 0.5, aspect);
                    for same in [p.pose(t, Beat::Close, 1.0, aspect), p.pose(t, Beat::Open, 0.0, aspect)] {
                        assert!(same.translation.distance(shut.translation) < 1e-3 && same.scale.distance(shut.scale) < 1e-3, "{t:?} {}: da un salto", p.name);
                    }
                    for away in [p.pose(t, Beat::Close, 0.0, aspect), p.pose(t, Beat::Open, 1.0, aspect)] {
                        let d = (away.translation - shut.translation).abs();
                        let gone = match p.motion {
                            Motion::Gather(_) => LONG * away.scale.x < LONG - half(aspect),
                            Motion::Flip => away.scale.x < 0.01,
                            _ => d.x > half(aspect) || d.y > 9.0,
                        };
                        assert!(gone, "{t:?} {}: se queda a la vista", p.name);
                    }
                }
            }
        }
    }

    /// Quien va encima de una pieza se mueve con ella y también sale de la pantalla.
    #[test]
    fn riders_leave_with_their_piece() {
        for t in Theme::ALL {
            for x in [-4.5f32, -0.7, 0.7, 4.5] {
                assert!(t.shift(x, Beat::Show, 0.5, WIDE).length() < 1e-3);
                let d = t.shift(x, Beat::Open, 1.0, WIDE).abs();
                assert!(d.x > 6.0 || d.y > 9.0, "{t:?} {x}: {d}");
            }
        }
    }

    #[test]
    fn pieces_are_well_built() {
        for p in Theme::ALL.into_iter().flat_map(Theme::pieces) {
            (p.make)(p.kind).build();
        }
    }
}
