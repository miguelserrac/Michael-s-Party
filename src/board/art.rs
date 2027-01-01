//! Dibujos de las casillas: cada una lleva su textura pintada con borde de color, icono
//! grande y, si mueve, el número de casillas.

use std::collections::HashMap;

use bevy::prelude::*;

use super::rules::{Place, Tile};
use crate::geo::*;
use crate::kit::Mats;
use crate::surface::Surface;
use crate::textures::{Painter, arc, ellipse, grain, rounded_rect};

/// Qué dibujo lleva una casilla; la piedra de la gruta tiene el suyo.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Art {
    Tile(Tile),
    Cave,
}

impl Art {
    pub fn of(p: Place, now: Tile) -> Self {
        match p {
            Place::Under(_) if now == Tile::Normal => Art::Cave,
            _ => Art::Tile(now),
        }
    }

    const ALL: [Tile; 21] = [
        Tile::Start, Tile::Normal, Tile::Plus(4), Tile::Plus(5), Tile::Plus(6), Tile::Minus, Tile::Tornado, Tile::Ufo, Tile::Volcano,
        Tile::Skull, Tile::Rocket, Tile::Totem, Tile::Dino, Tile::Versus, Tile::Duel, Tile::Wall,
        Tile::River, Tile::Cliff, Tile::Dragon, Tile::Escape, Tile::Goal,
    ];
}

/// Color que identifica cada casilla en el tablero, los carteles y el móvil.
pub fn color(t: Tile) -> Color {
    match t {
        Tile::Start => hex(0xff5f9e),
        Tile::Normal => hex(0xe9dcc3),
        Tile::Plus(_) => hex(0x2478e8),
        Tile::Minus => hex(0xe22f38),
        Tile::Tornado => hex(0xf2b400),
        Tile::Ufo => hex(0x7a3fd6),
        Tile::Volcano => hex(0xf0561d),
        Tile::Skull => hex(0x2c1f3f),
        Tile::Rocket => hex(0x12a5f2),
        Tile::Totem => hex(0x8f1420),
        Tile::Dino => hex(0x2f9e3f),
        Tile::Versus => hex(0xd6249a),
        Tile::Duel => hex(0x0f9aa3),
        Tile::Wall => hex(0x7d746b),
        Tile::River => hex(0x1c86c8),
        Tile::Cliff => hex(0xa9662f),
        Tile::Dragon => hex(0xc8421c),
        Tile::Escape => hex(0x1fbf63),
        Tile::Goal => hex(0xe8a800),
    }
}

fn v(x: f32, y: f32) -> Vec2 {
    Vec2::new(x, y)
}

const INK: Color = hex(0x231a2e);
const WHITE: Color = Color::WHITE;

/// Número blanco con contorno oscuro.
fn number(p: &mut Painter, text: &str, y: f32) {
    p.number(text, v(0.0, y), 0.74, 0.155, INK).number(text, v(0.0, y), 0.74, 0.088, WHITE);
}

fn arrow(p: &mut Painter, y: f32, up: f32, c: Color) {
    let pts = [v(0.0, 0.30), v(0.46, -0.04), v(0.18, -0.04), v(0.18, -0.28), v(-0.18, -0.28), v(-0.18, -0.04), v(-0.46, -0.04)].map(|q| v(q.x, y + q.y * up));
    p.polygon_grown(&pts, 0.055, INK).polygon_grown(&pts, 0.012, c);
}

fn icon(p: &mut Painter, t: Tile) {
    let c = color(t);
    match t {
        Tile::Plus(n) => {
            arrow(p, 0.42, 1.0, hex(0xbfe4ff));
            number(p, &format!("+{n}"), -0.32);
        }
        Tile::Minus => {
            number(p, "-4", 0.32);
            arrow(p, -0.42, -1.0, hex(0xffc9c4));
        }
        Tile::Tornado => {
            // Anillos cada vez más estrechos, algo descentrados.
            let rings = [(0.58, 0.60, 0.02), (0.34, 0.47, -0.05), (0.10, 0.35, 0.06), (-0.13, 0.24, -0.02), (-0.34, 0.15, 0.08), (-0.54, 0.07, 0.02)];
            for (grow, col) in [(0.05, INK), (0.0, WHITE)] {
                for (y, w, dx) in rings {
                    p.line(&arc(v(dx, y), v(w, 0.085), 0.0, 1.0), 0.05 + grow, col);
                }
            }
            for (y, w, dx) in rings {
                p.line(&arc(v(dx, y), v(w, 0.085), 0.52, 0.98), 0.03, hex(0x8f96b8));
            }
        }
        Tile::Ufo => {
            p.polygon(&[v(-0.2, -0.05), v(0.2, -0.05), v(0.52, -0.74), v(-0.52, -0.74)], hex(0xffef8a).with_alpha(0.9));
            p.ellipse(v(0.0, 0.32), v(0.34, 0.34), INK).ellipse(v(0.0, 0.32), v(0.28, 0.28), hex(0x9df0ff));
            p.ellipse(v(-0.09, 0.44), v(0.07, 0.09), WHITE);
            p.ellipse(v(0.0, 0.12), v(0.74, 0.24), INK).ellipse(v(0.0, 0.12), v(0.68, 0.18), hex(0xd9d3f2));
            p.ellipse(v(0.0, 0.18), v(0.5, 0.09), hex(0xf6f3ff));
            for i in 0..5 {
                p.circle(v((i as f32 - 2.0) * 0.25, 0.05 - 0.02 * (2.0 - (i as f32 - 2.0).abs())), 0.055, if i % 2 == 0 { hex(0xff4f6d) } else { hex(0xffd23a) });
            }
        }
        Tile::Volcano => {
            let cone = [v(-0.72, -0.62), v(-0.22, 0.14), v(0.22, 0.14), v(0.72, -0.62)];
            for (x, y, r) in [(-0.34, 0.44, 0.09), (0.36, 0.5, 0.1), (0.0, 0.66, 0.13), (-0.14, 0.42, 0.12), (0.16, 0.4, 0.12)] {
                p.circle(v(x, y), r + 0.045, INK).circle(v(x, y), r, hex(0xffb21a));
            }
            p.polygon_grown(&cone, 0.055, INK).polygon(&cone, hex(0x7a4a3a));
            p.polygon(&[v(0.2, 0.14), v(0.72, -0.62), v(0.3, -0.62)], hex(0x5e362c));
            let flow = [v(-0.22, 0.14), v(0.22, 0.14), v(0.32, -0.04), v(0.2, -0.26), v(0.13, -0.08), v(0.03, -0.44), v(-0.09, -0.06), v(-0.2, -0.3), v(-0.32, -0.02)];
            p.polygon_grown(&flow, 0.02, hex(0xff5a14)).ellipse(v(0.0, 0.14), v(0.22, 0.06), hex(0xffe27a));
        }
        Tile::Skull => {
            let bone = hex(0xf6f1e4);
            for (grow, col) in [(0.045, INK), (0.0, bone)] {
                for s in [-1.0, 1.0] {
                    p.line(&[v(-0.62 * s, -0.66), v(0.62 * s, -0.12)], 0.075 + grow, col);
                    for (x, y) in [(-0.62, -0.66), (0.62, -0.12)] {
                        p.circle(v(x * s, y + 0.085), 0.1 + grow, col).circle(v(x * s + 0.05 * s * f32::signum(x), y - 0.07), 0.1 + grow, col);
                    }
                }
                p.ellipse(v(0.0, 0.24), v(0.5 + grow, 0.46 + grow), col).rect(v(0.0, -0.2), v(0.27 + grow, 0.2 + grow), 0.08, col);
            }
            for s in [-1.0, 1.0] {
                p.ellipse(v(0.2 * s, 0.18), v(0.135, 0.155), INK).circle(v(0.2 * s, 0.18), 0.045, hex(0xc46bff));
            }
            p.polygon_grown(&[v(0.0, 0.04), v(0.06, -0.08), v(-0.06, -0.08)], 0.012, INK);
            for x in [-0.13, 0.0, 0.13] {
                p.line(&[v(x, -0.22), v(x, -0.38)], 0.018, INK);
            }
        }
        Tile::Rocket => {
            p.polygon_grown(&[v(-0.13, -0.42), v(0.0, -0.82), v(0.13, -0.42)], 0.05, hex(0xff8a12)).polygon_grown(&[v(-0.06, -0.42), v(0.0, -0.66), v(0.06, -0.42)], 0.03, hex(0xffe27a));
            for s in [-1.0, 1.0] {
                let fin = [v(0.2 * s, -0.1), v(0.5 * s, -0.46), v(0.2 * s, -0.42)];
                p.polygon_grown(&fin, 0.065, INK).polygon_grown(&fin, 0.015, hex(0xff4f6d));
            }
            let body = |g: f32| move |q: Vec2| (q.x.abs() - (0.27 + g) * (1.0 - ((q.y - 0.02) / (0.72 + g)).powi(2)).max(0.0).sqrt()).max(-0.44 - g - q.y);
            p.fill(INK, body(0.055)).fill(WHITE, body(0.0));
            p.fill(hex(0xff4f6d), move |q| body(0.0)(q).max(0.4 - q.y));
            p.circle(v(0.0, 0.12), 0.15, INK).circle(v(0.0, 0.12), 0.1, hex(0x7fe0ff));
        }
        Tile::Totem => {
            for s in [-1.0, 1.0] {
                let horn = [v(0.3 * s, 0.42), v(0.66 * s, 0.8), v(0.52 * s, 0.3)];
                p.polygon_grown(&horn, 0.06, INK).polygon_grown(&horn, 0.012, hex(0xf2dcc0));
            }
            p.rect(v(0.0, -0.04), v(0.54, 0.62), 0.2, INK).rect(v(0.0, -0.04), v(0.48, 0.56), 0.16, hex(0xc4504a));
            p.rect(v(0.0, 0.06), v(0.075, 0.2), 0.05, hex(0x9c3434));
            for s in [-1.0, 1.0] {
                p.polygon_grown(&[v(0.1 * s, 0.14), v(0.4 * s, 0.32), v(0.38 * s, 0.1)], 0.03, INK).circle(v(0.27 * s, 0.17), 0.06, hex(0xffe14a));
            }
            p.rect(v(0.0, -0.36), v(0.34, 0.14), 0.05, INK);
            for i in 0..5 {
                let x = (i as f32 - 2.0) * 0.13;
                p.polygon(&[v(x - 0.06, -0.24), v(x + 0.06, -0.24), v(x, -0.37)], WHITE).polygon(&[v(x - 0.06, -0.48), v(x + 0.06, -0.48), v(x, -0.36)], WHITE);
            }
        }
        Tile::Dino => {
            // Cabeza de T-Rex de perfil.
            let head = [v(-0.62, -0.62), v(-0.6, 0.12), v(-0.42, 0.5), v(-0.02, 0.6), v(0.3, 0.44), v(0.68, 0.34), v(0.72, 0.06), v(0.1, 0.0), v(0.0, -0.1), v(0.56, -0.2), v(0.54, -0.4), v(0.02, -0.46), v(-0.12, -0.62)];
            p.polygon_grown(&head, 0.075, INK).polygon_grown(&head, 0.02, hex(0xff9a2e));
            p.polygon(&[v(-0.62, -0.62), v(-0.6, 0.1), v(-0.36, -0.1), v(-0.3, -0.62)], hex(0xe07616));
            for i in 0..5 {
                let x = 0.17 + i as f32 * 0.12;
                p.polygon(&[v(x - 0.055, 0.02 + i as f32 * 0.012), v(x + 0.055, 0.03 + i as f32 * 0.012), v(x, -0.1)], WHITE);
            }
            p.circle(v(-0.02, 0.32), 0.13, INK).circle(v(-0.02, 0.32), 0.09, hex(0xfff1a0)).circle(v(0.02, 0.32), 0.045, INK);
            p.circle(v(0.56, 0.24), 0.032, INK);
        }
        Tile::Versus => {
            // Uno grande y con corona frente a los demás, en fila.
            let mut person = |x: f32, y: f32, k: f32, c: Color| {
                for (grow, col) in [(0.055, INK), (0.0, c)] {
                    p.fill(col, move |q| ellipse(q - v(x, y - 0.5 * k), v(0.3 * k + grow, 0.36 * k + grow)).max(y - 0.62 * k - grow - q.y));
                    p.circle(v(x, y), 0.22 * k + grow, col);
                }
            };
            for (x, y, c) in [(0.62, 0.3, hex(0x4db4ff)), (0.24, 0.3, hex(0x57d364)), (0.43, -0.02, hex(0xffa028))] {
                person(x, y, 0.72, c);
            }
            person(-0.36, 0.08, 1.5, hex(0xffe14a));
            let crown = [v(-0.62, 0.42), v(-0.66, 0.76), v(-0.49, 0.6), v(-0.36, 0.82), v(-0.23, 0.6), v(-0.06, 0.76), v(-0.1, 0.42)];
            p.polygon_grown(&crown, 0.05, INK).polygon_grown(&crown, 0.01, WHITE);
        }
        Tile::Duel => {
            // Dos espadas de madera cruzadas.
            for s in [-1.0, 1.0] {
                let at = |along: f32, side: f32| {
                    let d = v(s, 1.0).normalize();
                    d * along + v(-d.y, d.x) * side
                };
                for (grow, blade, guard, grip) in [(0.05, INK, INK, INK), (0.0, WHITE, hex(0xffc62e), hex(0x8a4b22))] {
                    p.line(&[at(-0.3, 0.0), at(0.72, 0.0)], 0.105 + grow, blade);
                    p.line(&[at(-0.74, 0.0), at(-0.42, 0.0)], 0.075 + grow, grip);
                    p.line(&[at(-0.36, -0.24), at(-0.36, 0.24)], 0.07 + grow, guard);
                    p.circle(at(-0.8, 0.0), 0.09 + grow, guard);
                }
                p.line(&[at(-0.2, 0.0), at(0.66, 0.0)], 0.018, hex(0xaeb9cf));
            }
        }
        Tile::Wall => {
            for r in 0..4 {
                for k in -1..=1 {
                    let c = v(k as f32 * 0.5 + if r % 2 == 0 { 0.0 } else { 0.25 } - 0.12, r as f32 * 0.34 - 0.51);
                    p.fill(INK, move |q| rounded_rect(q - c, v(0.24, 0.16), 0.04).max(q.x.abs() - 0.72));
                    p.fill(if (r + k) % 2 == 0 { hex(0xb7aa9a) } else { hex(0x9c9084) }, move |q| rounded_rect(q - c, v(0.2, 0.12), 0.03).max(q.x.abs() - 0.68));
                }
            }
        }
        Tile::Cliff => {
            p.rect(v(-0.52, 0.0), v(0.26, 0.13), 0.03, INK).rect(v(0.52, 0.0), v(0.26, 0.13), 0.03, INK);
            for s in [-1.0, 1.0] {
                for k in 0..3 {
                    p.rect(v(s * (0.68 - k as f32 * 0.16), -0.02 * k as f32), v(0.06, 0.16), 0.02, hex(0xe0a868));
                }
            }
            p.line(&arc(v(0.0, 0.14), v(0.42, 0.36), 0.03, 0.47), 0.075, INK).line(&arc(v(0.0, 0.14), v(0.42, 0.36), 0.03, 0.47), 0.035, WHITE);
            p.polygon_grown(&[v(0.42, 0.06), v(0.28, 0.3), v(0.56, 0.3)], 0.06, INK).polygon_grown(&[v(0.42, 0.06), v(0.28, 0.3), v(0.56, 0.3)], 0.02, WHITE);
            for (x, y) in [(-0.1, -0.3), (0.12, -0.44), (-0.02, -0.64)] {
                p.rect(v(x, y), v(0.1, 0.045), 0.02, hex(0xe0a868));
            }
        }
        Tile::River => {
            // Un barril y una caja a flote sobre las olas.
            p.rect(v(-0.38, 0.2), v(0.27, 0.34), 0.12, INK).rect(v(-0.38, 0.2), v(0.22, 0.29), 0.1, hex(0xe0a05a));
            for y in [0.34, 0.06] {
                p.rect(v(-0.38, y), v(0.23, 0.035), 0.01, hex(0x5a6478));
            }
            p.rect(v(0.38, 0.2), v(0.32, 0.32), 0.04, INK).rect(v(0.38, 0.2), v(0.27, 0.27), 0.02, hex(0xf0c07c));
            p.line(&[v(0.14, -0.04), v(0.62, 0.44)], 0.04, hex(0xa86a34)).line(&[v(0.14, 0.44), v(0.62, -0.04)], 0.04, hex(0xa86a34));
            for (y, c) in [(-0.28, WHITE), (-0.52, hex(0xbfe9ff))] {
                let wave: Vec<Vec2> = (0..=24).map(|i| { let x = -0.7 + i as f32 / 24.0 * 1.4; v(x, y + 0.07 * (x * 9.0).sin()) }).collect();
                p.line(&wave, 0.1, INK).line(&wave, 0.055, c);
            }
        }
        Tile::Dragon => {
            // Boca abierta de frente, con la bola asomando.
            for s in [-1.0, 1.0] {
                let horn = [v(0.3 * s, 0.4), v(0.72 * s, 0.78), v(0.6 * s, 0.24)];
                p.polygon_grown(&horn, 0.06, INK).polygon_grown(&horn, 0.012, hex(0xf2dcc0));
            }
            p.ellipse(v(0.0, 0.0), v(0.72, 0.62), INK).ellipse(v(0.0, 0.0), v(0.66, 0.56), hex(0xb9b0a6));
            for s in [-1.0, 1.0] {
                p.polygon_grown(&[v(0.12 * s, 0.24), v(0.44 * s, 0.4), v(0.42 * s, 0.16)], 0.03, INK).circle(v(0.29 * s, 0.24), 0.055, hex(0xffd23a));
            }
            p.ellipse(v(0.0, -0.2), v(0.52, 0.32), INK).ellipse(v(0.0, -0.22), v(0.44, 0.24), hex(0xff6a14));
            p.circle(v(0.0, -0.26), 0.17, hex(0xffe27a));
            for i in 0..5 {
                let x = (i as f32 - 2.0) * 0.17;
                p.polygon(&[v(x - 0.07, 0.07), v(x + 0.07, 0.07), v(x, -0.1)], WHITE).polygon(&[v(x - 0.06, -0.48), v(x + 0.06, -0.48), v(x, -0.34)], WHITE);
            }
        }
        Tile::Escape => {
            p.rect(v(0.0, 0.0), v(0.5, 0.66), 0.12, INK).rect(v(0.0, -0.03), v(0.42, 0.58), 0.08, hex(0xc9ffdc));
            arrow(p, 0.02, 1.35, WHITE);
        }
        Tile::Start => {
            p.line(&[v(-0.42, -0.66), v(-0.42, 0.62)], 0.075, INK).line(&[v(-0.42, -0.66), v(-0.42, 0.62)], 0.035, hex(0xffe9c9));
            p.rect(v(0.14, 0.3), v(0.52, 0.34), 0.03, INK);
            for i in 0..6 {
                for j in 0..4 {
                    p.rect(v(-0.255 + i as f32 * 0.158, 0.525 - j as f32 * 0.15), v(0.079, 0.075), 0.0, if (i + j) % 2 == 0 { WHITE } else { INK });
                }
            }
        }
        Tile::Goal => {
            let star = star_outline(5, 0.72, 0.33);
            p.polygon_grown(&star, 0.07, INK).polygon_grown(&star, 0.015, hex(0xffe14a));
            p.polygon_grown(&star_outline(5, 0.4, 0.18), 0.01, hex(0xfff6c4));
        }
        Tile::Normal => {
            p.fill(darken(c, 0.09), |q| (rounded_rect(q, v(0.5, 0.5), 0.2)).abs() - 0.014);
        }
    }
}

fn paint(a: Art) -> Painter {
    const SIDE: usize = 256;
    let (edge, field) = match a {
        Art::Cave => (hex(0xff6a1a), hex(0x4a3b40)),
        Art::Tile(Tile::Normal) => (hex(0xc9b48e), hex(0xf1e8d6)),
        Art::Tile(Tile::Skull) => (hex(0x7a35c8), hex(0x33244b)),
        Art::Tile(Tile::Ufo) => (hex(0xffcf2e), color(Tile::Ufo)),
        Art::Tile(Tile::Dino) => (hex(0xff8f1f), color(Tile::Dino)),
        Art::Tile(Tile::Volcano) => (hex(0xffb42e), hex(0xd8331a)),
        Art::Tile(t) => (darken(color(t), 0.3), lighten(color(t), 0.06)),
    };
    let plain = matches!(a, Art::Cave | Art::Tile(Tile::Normal));
    let mut p = Painter::new(SIDE, edge);
    if !plain {
        p.rect(Vec2::ZERO, v(0.93, 0.93), 0.2, WHITE);
    }
    let half = if a == Art::Cave { 0.9 } else { 0.86 };
    p.rect(Vec2::ZERO, v(half, half), 0.17, field);
    if let Art::Tile(t) = a {
        // Un foco suave en el centro da profundidad al fondo.
        if !plain {
            p.fill(lighten(field, 0.16).with_alpha(0.55), |q| q.length() * 0.35 - 0.24);
        }
        icon(&mut p, t);
    }
    p.tint(grain);
    p
}

/// Materiales de todas las casillas; se pintan una vez al arrancar.
#[derive(Resource, Clone)]
pub struct TileArt(HashMap<Art, (Handle<Surface>, Handle<Image>)>);

impl TileArt {
    pub fn material(&self, a: Art) -> Handle<Surface> {
        self.0[&a].0.clone()
    }

    pub fn image(&self, t: Tile) -> Handle<Image> {
        self.0[&Art::Tile(t)].1.clone()
    }
}

pub fn install(app: &mut App) {
    let all: Vec<Art> = Art::ALL.into_iter().map(Art::Tile).chain([Art::Cave]).collect();
    let painted: Vec<(Art, Painter)> = std::thread::scope(|s| {
        let jobs: Vec<_> = all.into_iter().map(|a| s.spawn(move || (a, paint(a)))).collect();
        jobs.into_iter().map(|j| j.join().expect("los dibujos no fallan")).collect()
    });
    let world = app.world_mut();
    let made = painted
        .into_iter()
        .map(|(a, p)| {
            let image = world.resource_mut::<Assets<Image>>().add(p.image());
            let surface = world.resource::<Mats>().painted(image.clone(), false);
            (a, (world.resource_mut::<Assets<Surface>>().add(surface), image))
        })
        .collect();
    world.insert_resource(TileArt(made));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::rules::tile;
    use crate::board::rules::{GOAL, UNDER_LEN, erupted};

    /// Todas las casillas tienen dibujo, también durante la erupción.
    #[test]
    fn every_tile_has_art() {
        let places = (0..=GOAL).map(Place::Isle).chain((1..=UNDER_LEN).map(Place::Under));
        for p in places {
            for t in [tile(p), erupted(tile(p))] {
                assert!(matches!(Art::of(p, t), Art::Cave) || Art::ALL.contains(&t), "{t:?}");
            }
        }
    }

    /// El icono de las especiales debe destacar sobre el fondo.
    #[test]
    fn icons_are_visible() {
        for t in Art::ALL.into_iter().filter(|t| *t != Tile::Normal) {
            let p = paint(Art::Tile(t));
            let (dark, light) = p.pixels().iter().fold((0, 0), |(d, l), c| {
                let y = c.x * 0.3 + c.y * 0.6 + c.z * 0.1;
                (d + usize::from(y < 0.25), l + usize::from(y > 0.7))
            });
            assert!(dark > 1500 && light > 1500, "{t:?}: {dark} {light}");
        }
    }
}
