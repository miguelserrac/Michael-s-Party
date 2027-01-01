//! Subasta a ciegas: cinco cofres cerrados, cien monedas y un anfitrión poco de fiar.

use std::f32::consts::{PI, TAU};

use super::decor::*;
use super::shared::HIDDEN;
use super::table::*;
use super::*;
use crate::avatar::spec::SKINS;
use crate::avatar::{Anim, AvatarAnim, AvatarSpec, anim::AvatarParts, rig::ELBOW};
use crate::booth::dressed;
use crate::network::Pad;
use crate::textures::Tex;

const ROUNDS: usize = 5;
/// Lo que lleva cada uno en el bolsillo y lo más que se puede pujar.
const PURSE: u8 = 100;
const LIMIT: u8 = 50;
/// Entra el cofre, se puja, se levantan las paletas y se abre: 11 s por cofre como mucho.
const ENTER: f32 = 0.9;
const BID: f32 = 6.0;
/// Cuando ya han pujado todos se cierra enseguida.
const HURRY: f32 = 0.7;
const REVEAL: f32 = 1.9;
const OPEN: f32 = 2.2;

// ---------------------------------------------------------------- Reglas

#[derive(Clone, Copy, Debug, PartialEq)]
enum Lot {
    Hoard,
    Fine,
    Trinket,
    /// Puede ser lo mejor de la noche… o un calcetín.
    Mystery(bool),
    Trap,
}

impl Lot {
    fn points(self) -> i32 {
        match self {
            Lot::Hoard => 30,
            Lot::Fine => 20,
            Lot::Trinket => 10,
            Lot::Mystery(true) => 40,
            Lot::Mystery(false) => 5,
            Lot::Trap => -15,
        }
    }

    fn title(self) -> &'static str {
        match self {
            Lot::Hoard => "¡Un tesoro!",
            Lot::Fine => "¡Un trofeo!",
            Lot::Trinket => "Un patito de goma",
            Lot::Mystery(true) => "¡El gran diamante!",
            Lot::Mystery(false) => "Un calcetín suelto",
            Lot::Trap => "¡Era una trampa!",
        }
    }

    /// Con qué frecuencia suena bien, raro o fatal lo que Michael cuenta de este cofre. Miente
    /// a veces, pero no siempre: por eso merece la pena escucharle.
    fn tells(self) -> [f32; 3] {
        match self {
            Lot::Hoard => [0.65, 0.3, 0.05],
            Lot::Fine => [0.5, 0.4, 0.1],
            Lot::Trinket => [0.3, 0.5, 0.2],
            Lot::Mystery(_) => [0.0, 1.0, 0.0],
            Lot::Trap => [0.2, 0.35, 0.45],
        }
    }
}

/// Los cinco cofres de la noche: siempre hay uno grande, uno misterioso y al menos una trampa.
fn deal(mut dice: impl FnMut() -> f32) -> Vec<Lot> {
    let extra = [Lot::Trap, Lot::Trinket, Lot::Fine][(dice() * 3.0) as usize % 3];
    let mut lots = vec![Lot::Hoard, Lot::Fine, Lot::Mystery(dice() < 0.5), Lot::Trap, extra];
    for k in (1..lots.len()).rev() {
        lots.swap(k, (dice() * (k + 1) as f32) as usize % (k + 1));
    }
    lots
}

#[derive(Clone, Debug, PartialEq, Default)]
struct Deal {
    winner: Option<usize>,
    price: u8,
    /// Pujas anuladas por repetidas, todas por encima de la que se lo lleva.
    clash: Vec<usize>,
}

/// La puja más alta se lo lleva. Si varios empatan arriba, sus pujas se anulan y manda la
/// siguiente; con 0 no se puja.
fn settle(bids: &[u8]) -> Deal {
    let mut clash = vec![];
    let mut order: Vec<u8> = bids.iter().copied().filter(|b| *b > 0).collect();
    order.sort_unstable();
    order.dedup();
    for price in order.into_iter().rev() {
        let who: Vec<usize> = (0..bids.len()).filter(|i| bids[*i] == price).collect();
        if let [winner] = who[..] {
            return Deal { winner: Some(winner), price, clash };
        }
        clash.extend(who);
    }
    Deal { winner: None, price: 0, clash }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Bidder {
    money: u8,
    points: i32,
}

/// Paga solo quien se lleva el cofre.
fn pay(all: &mut [Bidder], deal: &Deal, lot: Lot) {
    if let Some(w) = deal.winner {
        all[w].money -= deal.price;
        all[w].points += lot.points();
    }
}

/// Más puntos; a igualdad, más monedas en el bolsillo.
fn outcomes(all: &[Bidder]) -> Vec<Outcome> {
    places(&all.iter().map(|b| (-b.points, -i32::from(b.money))).collect::<Vec<_>>())
        .into_iter()
        .zip(all)
        .map(|(place, b)| Outcome { place, detail: format!("{} puntos · {} monedas", b.points, b.money) })
        .collect()
}

/// Lo que cabe esperar de un cofre que suena así, sabiendo cuáles quedan por salir.
fn worth(tone: usize, mystery: bool, left: &[Lot]) -> f32 {
    if mystery {
        return 22.5;
    }
    let (mut sum, mut all) = (0.0, 0.0);
    for l in left.iter().filter(|l| !matches!(l, Lot::Mystery(_))) {
        let p = l.tells()[tone];
        sum += p * l.points() as f32;
        all += p;
    }
    if all > 0.0 { sum / all } else { 0.0 }
}

/// Puja de la CPU, de 5 en 5: reparte lo que le queda entre los cofres que aún puede ganar y
/// arriesga según lo que espera sacar. `mood` (humor) y `gut` (corazonada) van de 0 a 1.
fn cpu_bid(level: Difficulty, purse: u8, rounds: usize, n: usize, worth: f32, [mood, gut]: [f32; 2]) -> u8 {
    // A los novatos les pierde la emoción, y nadie oye lo mismo que el de al lado.
    let worth = by_level(level, [12.0 + 0.2 * worth, 5.0 + 0.7 * worth, worth]) + (gut - 0.5) * by_level(level, [16.0, 11.0, 7.0]);
    if worth <= 1.5 {
        return if mood > 0.85 { 5.min(purse / 5 * 5) } else { 0 };
    }
    // Entre ocho no se ganan más que uno o dos: guardarse el dinero no sirve de nada.
    let rest = rounds.saturating_sub(1) as f32;
    let share = f32::from(purse) / (1.0 + rest * by_level(level, [1.0, (1.0 + 2.0 / n as f32) / 2.0, 2.0 / n as f32]));
    let spread = by_level(level, [1.2, 0.8, 0.6]);
    let bid = share * (worth / 13.0).min(2.2) * (1.0 - spread / 2.0 + spread * mood);
    // Al llegar al tope, unos se plantan un poco antes: si no, empatarían siempre.
    let top = LIMIT - 5 * ((gut * 7.0).fract() * 4.0) as u8;
    ((bid / 5.0).round() * 5.0).clamp(0.0, f32::from(purse.min(top) / 5 * 5)) as u8
}

const PATTER: [[&str; 6]; 3] = [
    [
        "Pesa tanto que me he quedado sin espalda.",
        "Lo ha traído una señora con tres guardaespaldas.",
        "Brilla hasta con la tapa cerrada. Yo no digo nada.",
        "Era de una duquesa que lo echa muchísimo de menos.",
        "Si nadie lo quiere, me lo quedo yo. Lo digo en serio.",
        "Tres candados. Por algo será, digo yo.",
    ],
    [
        "Al moverlo hace clinc. O quizá ha sido mi rodilla.",
        "Huele a mar, a oro viejo… o a bocadillo de atún.",
        "Mi cuñado pujaría. Y mi cuñado nunca acierta.",
        "Llevaba cien años cerrado. Nadie recuerda por qué.",
        "Me han pedido que lo venda y que no haga preguntas.",
        "Pone «frágil». También pone «no abrir jamás».",
    ],
    [
        "Juraría que acaba de estornudar.",
        "Su último dueño lo regaló. Y salió corriendo.",
        "Ese tictac es mi reloj. Aunque yo no llevo reloj.",
        "Sin garantía, sin factura y sin mirar atrás.",
        "No muerde. Bueno, hoy todavía no ha mordido.",
        "Está rebajado. Pregúntense ustedes por qué.",
    ],
];

const PUZZLE: [&str; 3] = ["O el premio gordo o un disgusto. Cara o cruz, señores.", "Ni yo sé qué hay dentro. Y eso que lo cerré yo.", "Misterioso, violeta y con interrogante. ¡Qué nervios!"];

// ---------------------------------------------------------------- Partida

#[derive(Clone, Copy, PartialEq)]
enum Stage {
    Enter,
    Bid,
    Reveal,
    Open,
    End,
}

#[derive(Resource)]
struct Sale {
    all: Vec<Bidder>,
    lots: Vec<Lot>,
    round: usize,
    stage: Stage,
    t: f32,
    tone: usize,
    clue: &'static str,
    bids: Vec<Option<u8>>,
    /// Cuándo se decide cada CPU y cuánto tarda en cerrarse todo cuando ya han pujado.
    due: Vec<f32>,
    settled: f32,
    deal: Deal,
    beat: u32,
    root: Entity,
    chest: Option<[Entity; 3]>,
    bubble: Option<Entity>,
}

#[derive(Component, Clone, Copy, PartialEq)]
enum Part {
    /// Cartel de latón con el dinero, montón de monedas y paleta de cada uno.
    Purse(usize),
    Stack(usize),
    Paddle(usize),
}

#[derive(Component)]
struct Host;

pub fn plugin(app: &mut App) {
    install(app, MinigameId::BlindAuction, setup, play);
}

/// Cuelga algo de una parte del cuerpo de un avatar recién creado.
pub fn attach(kit: &mut Kit, avatar: Entity, child: Entity, part: fn(&AvatarParts) -> Entity) {
    kit.commands.queue(move |world: &mut World| {
        let Some(limb) = world.get::<AvatarParts>(avatar).map(part) else { return };
        if let Ok(mut e) = world.get_entity_mut(limb) {
            e.add_child(child);
        }
    });
}

// ---------------------------------------------------------------- Modelos

/// Trazos de una cifra (o un interrogante) en una caja de 0,6 por 1, centrada.
fn strokes(c: char) -> Vec<Vec<Vec2>> {
    let v = Vec2::new;
    let arc = |x: f32, y: f32, rx: f32, ry: f32, from: f32, to: f32| -> Vec<Vec2> {
        (0..=14).map(|k| { let a = (from + (to - from) * k as f32 / 14.0).to_radians(); v(x + rx * a.cos(), y + ry * a.sin()) }).collect()
    };
    let join = |mut a: Vec<Vec2>, b: &[Vec2]| { a.extend(b); a };
    match c {
        '0' => vec![arc(0.0, 0.0, 0.26, 0.45, 0.0, 360.0)],
        '1' => vec![vec![v(-0.16, 0.25), v(0.05, 0.45), v(0.05, -0.45)]],
        '2' => vec![join(arc(0.0, 0.2, 0.25, 0.25, 165.0, -35.0), &[v(-0.25, -0.45), v(0.27, -0.45)])],
        '3' => vec![arc(-0.03, 0.22, 0.24, 0.23, 150.0, -90.0), arc(-0.03, -0.22, 0.28, 0.23, 90.0, -150.0)],
        '4' => vec![vec![v(0.1, -0.45), v(0.1, 0.45), v(-0.28, -0.18), v(0.28, -0.18)]],
        '5' => vec![join(vec![v(0.23, 0.45), v(-0.18, 0.45), v(-0.22, 0.05)], &arc(-0.01, -0.16, 0.27, 0.29, 128.0, -150.0))],
        '6' => vec![arc(0.0, -0.18, 0.26, 0.27, 0.0, 360.0), vec![v(-0.25, -0.12), v(-0.15, 0.2), v(0.12, 0.45)]],
        '7' => vec![vec![v(-0.25, 0.45), v(0.26, 0.45), v(-0.06, -0.45)]],
        '8' => vec![arc(0.0, 0.23, 0.21, 0.22, 0.0, 360.0), arc(0.0, -0.21, 0.26, 0.24, 0.0, 360.0)],
        '9' => vec![arc(0.0, 0.18, 0.26, 0.27, 0.0, 360.0), vec![v(0.25, 0.12), v(0.15, -0.2), v(-0.12, -0.45)]],
        '-' => vec![vec![v(-0.2, 0.0), v(0.2, 0.0)]],
        '?' => vec![join(arc(0.0, 0.22, 0.24, 0.23, 170.0, -60.0), &[v(0.0, -0.05), v(0.0, -0.16)]), vec![v(0.0, -0.43), v(0.0, -0.44)]],
        _ => vec![],
    }
}

/// Cifras redondeadas en relieve, de alto `h` y mirando a +Z.
pub fn numeral(text: &str, h: f32, t: Tex, c: Color) -> Geo {
    let mut g = Geo::new();
    g.tex(t);
    for (x, ch) in row(text.chars().count(), 0.74).into_iter().zip(text.chars()) {
        for line in strokes(ch) {
            let pts: Vec<Vec3> = line.into_iter().map(|p| Vec3::new(p.x + x, p.y, 0.0)).collect();
            g.tube(&pts, 0.088, c);
        }
    }
    let mut out = Geo::new();
    out.append(&g, Transform::from_scale(Vec3::new(h, h, h * 0.6)));
    out
}

/// Paleta de subasta con el mango en el origen y la puja por delante. Sin puja, el dorso.
fn paddle(i: usize, bid: Option<u8>) -> Geo {
    let c = PLAYER_COLORS[i];
    let mut g = Geo::new();
    g.tex(Tex::Wood).capsule(Vec3::NEG_Y * 0.1, Vec3::Y * 0.34, 0.045, 0.04, WALNUT);
    let mut disc = Geo::new();
    disc.tex(Tex::Wood).cylinder(Vec3::ZERO, 0.43, 0.07, 0.03, c);
    disc.tex(Tex::Plain).cylinder(Vec3::Y * 0.05, 0.36, 0.035, 0.012, if bid.is_some() { hex(0xfffaf0) } else { lighten(c, 0.25) });
    g.append(&disc, xyz(0.0, 0.7, -0.03).with_rotation(Quat::from_rotation_x(PI / 2.0)));
    if let Some(b) = bid {
        g.append(&numeral(&b.to_string(), 0.44, Tex::Plain, darken(c, 0.35)), xyz(0.0, 0.7, 0.065));
    }
    g
}

/// Montones de monedas: una por cada cinco.
fn coins(k: usize) -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Metal);
    for i in 0..k {
        let (pile, y) = (i / 7, (i % 7) as f32);
        let at = Vec3::new(pile as f32 * 0.21 - 0.2 + 0.012 * (dice(i) - 0.5), y * 0.042, 0.09 * (pile % 2) as f32);
        g.cylinder(at, 0.095, 0.036, 0.01, if i % 2 == 0 { hex(0xffcb3d) } else { hex(0xf2b12a) });
    }
    if k == 0 {
        g.tex(Tex::Cloth).ellipsoid_res(Vec3::Y * 0.03, Vec3::new(0.12, 0.03, 0.09), hex(0x8a6a4a), 12, 6);
    }
    g
}

/// Atril de cada postor, con su color y el cartel del dinero (que va aparte).
fn desk(i: usize, w: f32) -> Geo {
    let c = PLAYER_COLORS[i];
    let mut g = Geo::new();
    g.tex(Tex::Wood).rounded_box(Vec3::new(0.0, 0.05, 0.0), Vec3::new(w * 0.54, 0.05, 0.3), 0.03, hex(0x7a4326));
    g.rounded_box(Vec3::new(0.0, 0.42, 0.0), Vec3::new(w * 0.47, 0.38, 0.24), 0.04, hex(0x9a5a34));
    g.tex(Tex::Velvet).rounded_box(Vec3::new(0.0, 0.43, 0.235), Vec3::new(w * 0.4, 0.29, 0.02), 0.02, c);
    g.tex(Tex::Metal);
    for (at, half) in [(Vec3::new(0.0, 0.73, 0.25), Vec3::new(w * 0.41, 0.016, 0.016)), (Vec3::new(0.0, 0.13, 0.25), Vec3::new(w * 0.41, 0.016, 0.016))] {
        g.block(at, half, GOLD);
    }
    g.tex(Tex::Wood).rounded_box(Vec3::new(0.0, 0.83, 0.0), Vec3::new(w * 0.54, 0.035, 0.31), 0.03, hex(0xb26c3e));
    g.tex(Tex::Metal).rounded_box(Vec3::new(0.0, 0.43, 0.26), Vec3::new((w * 0.36).min(0.38), 0.19, 0.012), 0.012, hex(0xffe9b0));
    g
}

#[derive(Clone, Copy, PartialEq)]
enum Look3 {
    Oak = 0,
    Royal = 1,
    Riddle = 2,
}

/// Cofre cerrado sobre su carrito: el cuerpo y, aparte, la tapa con la bisagra en el origen.
fn coffer(look: Look3) -> [Geo; 2] {
    let (skin, band, tex) = match look {
        Look3::Oak => (hex(0xa4603a), hex(0x59606e), Tex::Wood),
        Look3::Royal => (hex(0xc02a44), hex(0xffc93a), Tex::Velvet),
        Look3::Riddle => (hex(0x6a3fd0), hex(0xcfd4ff), Tex::Velvet),
    };
    let mut g = Geo::new();
    // Carrito con cojín, borlas y ruedas doradas.
    g.tex(Tex::Wood).rounded_box(Vec3::Y * 0.26, Vec3::new(0.98, 0.05, 0.62), 0.04, hex(0x7a4326));
    g.tex(Tex::Velvet).rounded_box(Vec3::Y * 0.36, Vec3::new(0.92, 0.07, 0.58), 0.07, hex(0x8c1f3a));
    for (x, z) in [(-0.78f32, 0.5f32), (0.78, 0.5), (-0.78, -0.5), (0.78, -0.5)] {
        g.tex(Tex::Metal).capsule(Vec3::new(x, 0.14, z), Vec3::new(x, 0.27, z), 0.035, 0.035, GOLD);
        g.torus_oriented(Vec3::new(x, 0.11, z), Quat::from_rotation_x(PI / 2.0), 0.085, 0.03, hex(0x3b3f4a));
        g.ball(Vec3::new(x, 0.11, z), 0.045, GOLD);
        g.ball(Vec3::new(x * 1.18, 0.36, z * 1.16), 0.06, GOLD);
        g.tex(Tex::Hair).cone(Vec3::new(x * 1.18, 0.16, z * 1.16), 0.065, 0.18, GOLD);
    }
    let y = 0.43;
    g.tex(tex).rounded_box(Vec3::new(0.0, y + 0.33, 0.0), Vec3::new(0.75, 0.33, 0.48), 0.05, skin);
    g.tex(Tex::Plain).block(Vec3::new(0.0, y + 0.655, 0.0), Vec3::new(0.68, 0.012, 0.42), hex(0x2a1d2a));
    g.tex(Tex::Metal);
    for x in [-0.55, 0.0, 0.55] {
        if x != 0.0 || look != Look3::Riddle {
            g.rounded_box(Vec3::new(x, y + 0.33, 0.0), Vec3::new(0.055, 0.337, 0.495), 0.02, band);
        }
    }
    for s in [0.02, 0.62] {
        g.rounded_box(Vec3::new(0.0, y + s + 0.01, 0.0), Vec3::new(0.765, 0.035, 0.495), 0.02, band);
    }
    for x in [-0.55, 0.55] {
        for dy in [0.17, 0.33, 0.49] {
            g.ball(Vec3::new(x, y + dy, 0.5), 0.028, lighten(band, 0.3));
        }
    }
    match look {
        Look3::Riddle => {
            g.append(&numeral("?", 0.46, Tex::Lamp, hex(0x7ff0ff)), xyz(0.0, y + 0.32, 0.51));
            for (x, dy, s) in [(-0.3, 0.44, 0.07), (0.32, 0.2, 0.08), (-0.26, 0.17, 0.05), (0.27, 0.48, 0.05)] {
                g.append(&star(s, hex(0xffe98a)), xyz(x, y + dy, 0.49));
            }
        }
        _ => {
            g.tex(Tex::Metal).rounded_box(Vec3::new(0.0, y + 0.5, 0.52), Vec3::new(0.13, 0.15, 0.04), 0.03, lighten(band, 0.15));
            g.tex(Tex::Plain).ball(Vec3::new(0.0, y + 0.53, 0.555), 0.035, COAL).block(Vec3::new(0.0, y + 0.47, 0.56), Vec3::new(0.014, 0.05, 0.01), COAL);
            if look == Look3::Royal {
                for (k, x) in [-0.28f32, 0.28].into_iter().enumerate() {
                    g.tex(Tex::Plain).ellipsoid(Vec3::new(x, y + 0.33, 0.485), Vec3::new(0.09, 0.11, 0.04), [hex(0x4fe0a0), hex(0x5fb8ff)][k]);
                    g.tex(Tex::Metal).torus_oriented(Vec3::new(x, y + 0.33, 0.485), Quat::from_rotation_x(PI / 2.0), 0.1, 0.02, GOLD);
                }
            }
        }
    }
    let mut lid = Geo::new();
    let (w, ry, rz) = (0.75, 0.4, 0.48);
    let shell = |g: &mut Geo, t: Tex, c: Color, half: f32, at: f32, grow: f32| {
        g.tex(t).surface(18, 1, false, |u, v| Vec3::new(at + half * (1.0 - 2.0 * v), (ry + grow) * (u * PI).sin(), rz + (rz + grow) * (u * PI).cos()), |_, _| c);
    };
    shell(&mut lid, tex, lighten(skin, 0.08), w, 0.0, 0.0);
    // Por dentro también se ve.
    lid.tex(Tex::Velvet).surface(18, 1, false, |u, v| Vec3::new(w * (2.0 * v - 1.0), (ry - 0.03) * (u * PI).sin(), rz + (rz - 0.03) * (u * PI).cos()), |_, _| hex(0x5a2438));
    for x in [-w, w] {
        let rim: Vec<Vec3> = (0..=18).map(|i| { let a = i as f32 / 18.0 * PI; Vec3::new(x, ry * a.sin(), rz - rz * a.cos() * x.signum()) }).collect();
        lid.tex(tex).fan(Vec3::new(x, 0.0, rz), &rim, |_| Vec3::X * x.signum(), darken(skin, 0.08));
        let back: Vec<Vec3> = rim.iter().rev().map(|p| *p - Vec3::X * x.signum() * 0.01).collect();
        lid.fan(Vec3::new(x * 0.99, 0.0, rz), &back, |_| Vec3::NEG_X * x.signum(), hex(0x5a2438));
    }
    for x in [-0.55, 0.0, 0.55] {
        shell(&mut lid, Tex::Metal, band, 0.055, x, 0.018);
    }
    if look != Look3::Oak {
        lid.append(&star(0.13, if look == Look3::Royal { hex(0xffe27a) } else { hex(0x7ff0ff) }), xyz(0.0, 0.22, 2.0 * rz - 0.05).with_rotation(Quat::from_rotation_x(-0.5)));
    }
    [g, lid]
}

/// Lo que hay dentro, con la base en el origen.
fn loot(lot: Lot) -> Geo {
    let mut g = Geo::new();
    match lot {
        Lot::Hoard => {
            for i in 0..60 {
                let a = i as f32 * 2.4;
                let r = 0.077 * (i as f32).sqrt();
                let mut c = Geo::new();
                c.tex(Tex::Metal).cylinder(Vec3::ZERO, 0.1, 0.035, 0.012, if i % 3 == 0 { hex(0xf2b12a) } else { hex(0xffcf40) });
                g.append(&c, Transform::from_xyz(a.cos() * r, 0.34 * (1.0 - r / 0.62), a.sin() * r * 0.68).with_rotation(Quat::from_euler(EulerRot::XYZ, a.sin() * 0.7, 0.0, a.cos() * 0.7)));
            }
            // Corona.
            let c = hex(0xffc93a);
            g.tex(Tex::Metal).lathe(Vec3::Y * 0.36, &[(0.27, 0.0), (0.3, 0.0), (0.3, 0.13), (0.27, 0.13), (0.27, 0.0)], 32, c);
            for k in 0..7 {
                let a = k as f32 / 7.0 * TAU;
                let p = Vec3::new(a.sin() * 0.29, 0.47, a.cos() * 0.29);
                g.tex(Tex::Metal).cone(p, 0.075, 0.2, c).ball(p + Vec3::Y * 0.22, 0.04, lighten(c, 0.4));
                g.tex(Tex::Plain).ball(Vec3::new(a.sin() * 0.31, 0.42, a.cos() * 0.31), 0.035, four(k));
            }
        }
        Lot::Fine => {
            g.append(&trophy(), Transform::from_scale(Vec3::splat(0.62)));
        }
        Lot::Trinket => {
            let y = hex(0xffd23f);
            g.tex(Tex::Plain).ellipsoid(Vec3::Y * 0.26, Vec3::new(0.42, 0.28, 0.32), y).sphere(Vec3::new(0.0, 0.66, 0.16), 0.24, y);
            g.ellipsoid(Vec3::new(0.0, 0.62, 0.41), Vec3::new(0.13, 0.045, 0.1), hex(0xff8a2e)).cone(Vec3::new(0.0, 0.32, -0.36), 0.1, 0.25, y);
            for s in [-1.0f32, 1.0] {
                g.ball(Vec3::new(s * 0.1, 0.74, 0.36), 0.042, COAL).ball(Vec3::new(s * 0.09, 0.755, 0.395), 0.015, Color::WHITE);
                g.ellipsoid_res(Vec3::new(s * 0.36, 0.3, -0.04), Vec3::new(0.12, 0.17, 0.22), darken(y, 0.08), 14, 9);
            }
        }
        Lot::Mystery(true) => {
            let (n, r) = (10, 0.44);
            let c = hex(0x8feaff);
            let at = |k: usize, rr: f32, y: f32| { let a = k as f32 / n as f32 * TAU; Vec3::new(a.cos() * rr, y, -a.sin() * rr) };
            for k in 0..n {
                let j = (k + 1) % n;
                let mut facet = |p: [Vec3; 3], tone: f32| {
                    let nn = (p[1] - p[0]).cross(p[2] - p[0]).normalize_or(Vec3::Y);
                    g.tex(Tex::Lamp).fan(p[0], &p[1..], |_| nn, mix(c, Color::WHITE, tone));
                };
                let tone = [0.05, 0.45, 0.2, 0.7][k % 4];
                facet([Vec3::Y * 0.0, at(j, r, 0.5), at(k, r, 0.5)], tone * 0.6);
                facet([at(k, r, 0.5), at(j, r, 0.5), at(j, r * 0.6, 0.72)], tone);
                facet([at(k, r, 0.5), at(j, r * 0.6, 0.72), at(k, r * 0.6, 0.72)], 1.0 - tone);
                facet([Vec3::Y * 0.72, at(k, r * 0.6, 0.72), at(j, r * 0.6, 0.72)], 0.75);
            }
        }
        Lot::Mystery(false) => {
            let pts = [Vec3::new(-0.12, 0.85, 0.0), Vec3::new(-0.1, 0.55, 0.0), Vec3::new(-0.08, 0.27, 0.02), Vec3::new(0.08, 0.13, 0.05), Vec3::new(0.32, 0.12, 0.08)];
            g.tex(Tex::Cloth).tube(&pts, 0.14, hex(0xf6f1e4));
            for (k, y) in [0.8f32, 0.66, 0.52].into_iter().enumerate() {
                g.torus(Vec3::new(-0.12 + 0.01 * k as f32, y, 0.0), 0.12, 0.035, if k % 2 == 0 { hex(0xe8434f) } else { hex(0x3f7fe0) });
            }
            g.ellipsoid_res(Vec3::new(0.38, 0.13, 0.08), Vec3::new(0.12, 0.13, 0.13), hex(0xe8434f), 14, 9);
            g.tex(Tex::Plain).ball(Vec3::new(0.12, 0.27, 0.13), 0.05, darken(hex(0xf6f1e4), 0.55));
        }
        Lot::Trap => {
            // Muelle con guante de boxeo.
            let coil: Vec<Vec3> = (0..=70).map(|k| { let a = k as f32 * 0.45; Vec3::new(a.cos() * 0.17, k as f32 * 0.0115, a.sin() * 0.17) }).collect();
            g.tex(Tex::Metal).tube(&coil, 0.028, hex(0xc3c9d6));
            let r = hex(0xe8323f);
            g.tex(Tex::Plain).cylinder(Vec3::Y * 0.8, 0.2, 0.16, 0.05, Color::WHITE);
            g.ellipsoid(Vec3::Y * 1.2, Vec3::new(0.32, 0.33, 0.28), r).ellipsoid(Vec3::new(0.0, 1.33, 0.1), Vec3::new(0.29, 0.2, 0.25), lighten(r, 0.06));
            g.ellipsoid(Vec3::new(-0.27, 1.12, 0.14), Vec3::new(0.12, 0.2, 0.13), darken(r, 0.1));
        }
    }
    g
}

/// Mazo de Michael, con el mango a lo largo de -Y (como el antebrazo) y la cabeza al final.
fn mallet() -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Wood).capsule(Vec3::NEG_Y * 0.12, Vec3::NEG_Y * 0.68, 0.036, 0.04, hex(0x7a4326));
    let mut head = Geo::new();
    head.tex(Tex::Wood).cylinder_z(Vec3::ZERO, 0.15, 0.24, hex(0x9a5230));
    head.tex(Tex::Metal).cylinder_z(Vec3::Z * 0.17, 0.157, 0.035, GOLD).cylinder_z(Vec3::NEG_Z * 0.17, 0.157, 0.035, GOLD);
    g.append(&head, xyz(0.0, -0.72, 0.0));
    g
}

/// Invitado de gala: chistera, moño o pluma.
fn guest(g: &mut Geo, at: Vec3, yaw: f32, k: usize) {
    let suit = [hex(0x3a3f63), hex(0xa83252), hex(0x2f7a6c), hex(0x6a3f8f), hex(0x35506e), hex(0xd08a3a)][k % 6];
    let skin = hex(SKINS[(dice(k + 77) * SKINS.len() as f32) as usize % SKINS.len()]);
    let hair = [hex(0x3a2a22), hex(0xb9b3ab), hex(0xe0b050), hex(0x8a4a2a)][(k / 2) % 4];
    let mut b = Geo::new();
    b.tex(Tex::Cloth).ellipsoid_res(Vec3::Y * 0.36, Vec3::new(0.26, 0.42, 0.2), suit, 12, 8);
    b.tex(Tex::Skin).ellipsoid_res(Vec3::Y * 0.98, Vec3::new(0.18, 0.21, 0.18), skin, 12, 9);
    for s in [-1.0f32, 1.0] {
        b.tex(Tex::Plain).ball(Vec3::new(s * 0.07, 1.0, 0.165), 0.024, COAL);
        b.tex(Tex::Cloth).capsule(Vec3::new(s * 0.24, 0.62, 0.0), Vec3::new(s * 0.14, 0.42, 0.26), 0.07, 0.055, suit);
    }
    b.tex(Tex::Plain).ellipsoid_res(Vec3::new(0.0, 0.66, 0.15), Vec3::new(0.1, 0.15, 0.06), Color::WHITE, 10, 6);
    b.prism(&[Vec2::new(-0.1, 0.05), Vec2::new(0.0, 0.0), Vec2::new(-0.1, -0.05)], 0.04, xyz(0.0, 0.74, 0.21), hex(0xe8434f));
    b.prism(&[Vec2::new(0.1, 0.05), Vec2::new(0.0, 0.0), Vec2::new(0.1, -0.05)], 0.04, xyz(0.0, 0.74, 0.21), hex(0xe8434f));
    b.tex(Tex::Hair).ellipsoid_res(Vec3::new(0.0, 1.06, -0.05), Vec3::new(0.2, 0.19, 0.19), hair, 12, 7);
    match k % 4 {
        0 => {
            b.tex(Tex::Velvet).cylinder(Vec3::Y * 1.17, 0.27, 0.035, 0.015, COAL).cylinder(Vec3::Y * 1.19, 0.18, 0.3, 0.02, COAL);
            b.tex(Tex::Plain).cylinder(Vec3::Y * 1.21, 0.185, 0.06, 0.01, hex(0xe8434f));
        }
        1 => {
            b.ball(Vec3::new(0.0, 1.3, -0.05), 0.12, hair);
            b.tex(Tex::Plain).ball(Vec3::new(0.12, 1.24, 0.06), 0.04, GOLD);
        }
        2 => {
            b.tex(Tex::Velvet).ellipsoid_res(Vec3::new(0.0, 1.2, 0.0), Vec3::new(0.3, 0.05, 0.26), suit, 14, 6);
            b.tex(Tex::Leaf).tube_tapered(&[Vec3::new(0.12, 1.2, 0.0), Vec3::new(0.24, 1.4, -0.05), Vec3::new(0.2, 1.6, -0.12)], |t| 0.05 * (1.0 - t) + 0.012, lighten(suit, 0.55));
        }
        _ => {
            b.tex(Tex::Metal).torus_oriented(Vec3::new(0.07, 1.0, 0.18), Quat::from_rotation_x(PI / 2.0), 0.05, 0.01, GOLD);
            b.tex(Tex::Hair).ellipsoid_res(Vec3::new(0.0, 0.92, 0.17), Vec3::new(0.09, 0.03, 0.04), hair, 10, 6);
        }
    }
    g.append(&b, put(at.x, at.y, at.z, yaw, 1.0));
}

/// Cuadro con su marco dorado y su lamparita, mirando a +Z y centrado en el origen.
fn painting(k: usize, w: f32, h: f32) -> Geo {
    let mut g = Geo::new();
    let gold = hex(0xe0a733);
    g.tex(Tex::Metal);
    for (at, half) in [(Vec3::Y * h / 2.0, Vec3::new(w / 2.0 + 0.1, 0.09, 0.09)), (Vec3::NEG_Y * h / 2.0, Vec3::new(w / 2.0 + 0.1, 0.09, 0.09)), (Vec3::X * w / 2.0, Vec3::new(0.09, h / 2.0, 0.09)), (Vec3::NEG_X * w / 2.0, Vec3::new(0.09, h / 2.0, 0.09))] {
        g.rounded_box(at, half, 0.05, gold);
    }
    for (x, y) in [(-1.0f32, -1.0f32), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
        g.ball(Vec3::new(x * w / 2.0, y * h / 2.0, 0.05), 0.15, lighten(gold, 0.15));
    }
    let v = Vec2::new;
    let mut back = |c: Color| { g.tex(Tex::Cloth).block(Vec3::ZERO, Vec3::new(w / 2.0, h / 2.0, 0.03), c); };
    match k % 5 {
        0 => {
            // Atardecer en la isla.
            back(hex(0xffb36b));
            g.tex(Tex::Cloth).disc_z(Vec3::new(w * 0.14, h * 0.06, 0.045), h * 0.2, hex(0xfff0a8));
            g.prism(&[v(-w * 0.49, -h * 0.2), v(-w * 0.2, h * 0.28), v(w * 0.12, -h * 0.2)], 0.02, xyz(0.0, 0.0, 0.05), hex(0x8a4f8f));
            g.prism(&[v(-w * 0.1, -h * 0.2), v(w * 0.22, h * 0.12), v(w * 0.49, -h * 0.2)], 0.02, xyz(0.0, 0.0, 0.06), hex(0xb0607f));
            g.block(Vec3::new(0.0, -h * 0.34, 0.05), Vec3::new(w * 0.49, h * 0.15, 0.03), hex(0x3f8fae));
        }
        1 => {
            back(hex(0x5f7f9c));
            g.append(&penguin(hex(0xe8434f)), Transform::from_xyz(0.0, -h * 0.47, 0.03).with_scale(Vec3::new(h * 0.86, h * 0.86, 0.35)));
        }
        2 => {
            // Bodegón.
            back(hex(0x4a3a34));
            g.tex(Tex::Wood).block(Vec3::new(0.0, -h * 0.36, 0.05), Vec3::new(w * 0.49, h * 0.13, 0.03), hex(0xb0733f));
            for (x, r, c) in [(-0.2f32, 0.2f32, hex(0x5fae4a)), (0.05, 0.15, hex(0xe8434f)), (0.24, 0.17, hex(0xffa22e))] {
                g.tex(Tex::Plain).ellipsoid_res(Vec3::new(x * w, -h * 0.23 + r * h * 0.7, 0.05), Vec3::new(r * h, r * h, 0.05), c, 18, 10);
            }
        }
        3 => {
            back(hex(0xf6efe0));
            for (x, y, a, b, c) in [(-0.24f32, 0.2f32, 0.22f32, 0.26f32, hex(0xe8434f)), (0.24, 0.3, 0.22, 0.16, hex(0x2f7bf0)), (0.24, -0.16, 0.22, 0.26, hex(0xffc928)), (-0.24, -0.28, 0.22, 0.17, hex(0x35c065))] {
                g.tex(Tex::Cloth).block(Vec3::new(x * w, y * h, 0.045), Vec3::new(a * w, b * h * 0.9, 0.02), c);
            }
        }
        _ => {
            // Retrato del pato fundador.
            back(hex(0x2f6a5c));
            g.append(&loot(Lot::Trinket), Transform::from_xyz(0.0, -h * 0.42, 0.04).with_scale(Vec3::new(h * 0.85, h * 0.85, 0.12)));
        }
    }
    g.tex(Tex::Metal).capsule(Vec3::new(-0.3, h / 2.0 + 0.24, 0.24), Vec3::new(0.3, h / 2.0 + 0.24, 0.24), 0.045, 0.045, gold);
    g.tex(Tex::Lamp).capsule(Vec3::new(-0.26, h / 2.0 + 0.2, 0.25), Vec3::new(0.26, h / 2.0 + 0.2, 0.25), 0.03, 0.03, hex(0xfff0c0));
    g
}

/// Lámpara de araña que cuelga del origen hacia abajo.
fn chandelier() -> Geo {
    let mut g = Geo::new();
    let gold = hex(0xf0b63a);
    g.tex(Tex::Metal).capsule(Vec3::ZERO, Vec3::NEG_Y * 1.3, 0.025, 0.025, gold);
    g.lathe(Vec3::NEG_Y * 2.05, &[(0.0, 0.0), (0.1, 0.05), (0.17, 0.18), (0.07, 0.32), (0.06, 0.55), (0.13, 0.68), (0.0, 0.8)], 20, gold);
    for (r, y, n) in [(1.0f32, -1.75f32, 10usize), (0.58, -1.35, 6)] {
        g.torus(Vec3::Y * (y - 0.06), r, 0.028, gold);
        for k in 0..n {
            let a = k as f32 / n as f32 * TAU + r;
            let d = Vec3::new(a.cos(), 0.0, a.sin());
            g.tex(Tex::Metal).tube(&[Vec3::Y * (y - 0.1), d * r * 0.5 + Vec3::Y * (y - 0.26), d * r + Vec3::Y * y], 0.022, gold);
            g.lathe(d * r + Vec3::Y * y, &[(0.0, 0.0), (0.075, 0.03), (0.085, 0.06), (0.0, 0.06)], 12, gold);
            g.tex(Tex::Plain).capsule(d * r + Vec3::Y * (y + 0.05), d * r + Vec3::Y * (y + 0.2), 0.03, 0.028, CREAM);
            g.tex(Tex::Lamp).ellipsoid_res(d * r + Vec3::Y * (y + 0.3), Vec3::new(0.04, 0.085, 0.04), hex(0xffe9a0), 10, 7);
            g.tex(Tex::Lamp).ellipsoid_res(d * r - Vec3::Y * (0.2 - y), Vec3::new(0.035, 0.075, 0.035), hex(0xcfeaff), 8, 6);
            // Guirnalda de cristales hasta la siguiente vela.
            let e = Vec3::new((a + TAU / n as f32).cos(), 0.0, (a + TAU / n as f32).sin());
            for j in 1..5 {
                let q = j as f32 / 5.0;
                g.ball((d.lerp(e, q)) * r + Vec3::Y * (y - 0.06 - 0.5 * q * (1.0 - q)), 0.026, hex(0xe4f4ff));
            }
        }
    }
    g.ball(Vec3::NEG_Y * 2.12, 0.09, hex(0xcfeaff));
    g
}

/// Palco de teatro con invitados. Mira a +Z; el antepecho se apoya en `y = 0`.
fn box_seat(k: usize) -> Geo {
    let mut g = Geo::new();
    let (red, gold) = (hex(0xb52742), hex(0xe8ae35));
    let r = 1.75;
    let rim = |a: f32, rr: f32, y: f32| Vec3::new(a.sin() * rr, y, a.cos() * rr * 0.62);
    let half = PI / 2.0;
    let belly = |g: &mut Geo, t: Tex, c: Color, lo: (f32, f32), hi: (f32, f32)| {
        g.tex(t).surface(26, 5, false, |u, v| {
            let a = -half + PI * u;
            let q = v * v * (3.0 - 2.0 * v);
            rim(a, lo.0 + (hi.0 - lo.0) * q, lo.1 + (hi.1 - lo.1) * v)
        }, |_, _| c);
    };
    belly(&mut g, Tex::Wood, hex(0x7a4326), (r * 0.45, -0.75), (r, -0.15));
    belly(&mut g, Tex::Plain, hex(0xfff0d8), (r, -0.15), (r, 0.72));
    for (y, w) in [(-0.13, 0.07), (0.75, 0.085)] {
        g.tex(Tex::Metal).tube(&(0..=24).map(|i| rim(-half + PI * i as f32 / 24.0, r + 0.02, y)).collect::<Vec<_>>(), w, gold);
    }
    // Festones de terciopelo y rosetas.
    for i in 0..5 {
        let (a0, a1) = (-1.25 + i as f32 * 0.5, -1.25 + (i as f32 + 1.0) * 0.5);
        let swag: Vec<Vec3> = (0..=8).map(|j| { let q = j as f32 / 8.0; rim(a0 + (a1 - a0) * q, r + 0.05, 0.62 - 1.1 * q * (1.0 - q)) }).collect();
        g.tex(Tex::Velvet).tube_tapered(&swag, |t| 0.05 + 0.07 * (t * PI).sin(), red);
        g.tex(Tex::Metal).ball(rim(a0, r + 0.08, 0.6), 0.09, gold);
    }
    g.ball(rim(1.25, r + 0.08, 0.6), 0.09, gold);
    // Fondo oscuro, cortinas y arco.
    g.tex(Tex::Velvet).block(Vec3::new(0.0, 1.1, -0.72), Vec3::new(r, 1.35, 0.05), hex(0x5a1830));
    for s in [-1.0f32, 1.0] {
        g.tube_tapered(&[Vec3::new(s * 1.0, 2.45, 0.1), Vec3::new(s * 1.5, 2.05, 0.12), Vec3::new(s * 1.64, 1.4, 0.1), Vec3::new(s * 1.66, 0.7, 0.05)], |t| 0.21 - 0.1 * (t * PI).sin(), red);
        g.tex(Tex::Metal).torus_oriented(Vec3::new(s * 1.55, 1.25, 0.12), Quat::from_rotation_z(0.2), 0.2, 0.035, gold).tex(Tex::Velvet);
    }
    g.tex(Tex::Metal).rounded_box(Vec3::new(0.0, 2.52, 0.0), Vec3::new(r + 0.12, 0.14, 0.28), 0.06, gold);
    for i in 0..4 {
        let x = (i as f32 - 1.5) * 0.72;
        guest(&mut g, Vec3::new(x, 0.3, 0.12 - 0.12 * x.abs()), -x * 0.15, k * 5 + i);
    }
    g
}

/// Altura del escenario.
const DAIS: f32 = 1.05;
const CHEST: Vec3 = Vec3::new(0.35, DAIS, -1.5);
const HOST: Vec3 = Vec3::new(-3.5, DAIS, -1.35);

fn hall(kit: &mut Kit) -> Vec<Entity> {
    let mut kids = vec![kit.scenery("sala de subastas", 0, || {
        let mut g = Geo::new();
        let (oak, dark, gold) = (hex(0xb5713f), hex(0x8a4f2c), hex(0xe8ae35));
        g.tex(Tex::Parquet).block(Vec3::new(0.0, -0.1, 4.0), Vec3::new(16.0, 0.1, 12.0), hex(0xd9a56c));
        g.tex(Tex::Cloth).block(Vec3::new(0.0, 0.01, 6.0), Vec3::new(7.2, 0.012, 4.9), hex(0xb0233f));
        for (x, w) in [(-7.0f32, 0.07f32), (7.0, 0.07), (-6.75, 0.03), (6.75, 0.03)] {
            g.tex(Tex::Metal).block(Vec3::new(x, 0.025, 6.0), Vec3::new(w, 0.008, 4.9), gold);
        }
        // Escenario con frente panelado, cornisa y candilejas en forma de concha.
        g.tex(Tex::Parquet).rounded_box(Vec3::new(0.0, DAIS - 0.08, -2.2), Vec3::new(8.6, 0.08, 2.5), 0.05, hex(0xc98a52));
        g.tex(Tex::Wood).block(Vec3::new(0.0, DAIS / 2.0 - 0.06, -2.2), Vec3::new(8.45, DAIS / 2.0 - 0.06, 2.4), dark);
        for k in 0..13 {
            let x = (k as f32 - 6.0) * 1.3;
            g.tex(Tex::Wood).rounded_box(Vec3::new(x, 0.46, 0.21), Vec3::new(0.54, 0.32, 0.03), 0.02, oak);
            g.tex(Tex::Metal).ball(Vec3::new(x, 0.46, 0.25), 0.055, gold);
            g.lathe(Vec3::new(x, DAIS, 0.12), &[(0.02, 0.0), (0.2, 0.05), (0.22, 0.16), (0.17, 0.12), (0.0, 0.04)], 16, gold);
            g.tex(Tex::Lamp).ball(Vec3::new(x, DAIS + 0.1, 0.06), 0.09, hex(0xffe3a0));
        }
        g.tex(Tex::Metal).capsule(Vec3::new(-8.5, DAIS - 0.02, 0.28), Vec3::new(8.5, DAIS - 0.02, 0.28), 0.06, 0.06, gold);
        g.capsule(Vec3::new(-8.5, 0.05, 0.24), Vec3::new(8.5, 0.05, 0.24), 0.05, 0.05, gold);
        g.tex(Tex::Velvet).cylinder(CHEST - Vec3::Y * 0.02, 1.75, 0.045, 0.01, hex(0x8c1f3a));
        g.tex(Tex::Metal).torus(CHEST + Vec3::Y * 0.02, 1.75, 0.05, gold);
        // Pared del fondo: zócalo de madera, papel pintado con su dibujo y molduras.
        g.tex(Tex::Cloth).block(Vec3::new(0.0, 5.0, -5.0), Vec3::new(17.0, 5.0, 0.1), hex(0x2f7a70));
        for i in 0..150 {
            let (cx, cy) = ((i % 25) as f32 - 12.0, (i / 25) as f32);
            let p = Vec2::new(cx + 0.5 * (cy % 2.0), 3.5 + cy);
            if p.x.abs() > 4.4 {
                g.tex(Tex::Cloth).prism(&star_outline(4, 0.17, 0.07), 0.02, xyz(p.x, p.y, -4.89), hex(0x55a094));
            }
        }
        for k in 0..24 {
            let x = (k as f32 - 11.5) * 1.35;
            g.tex(Tex::Wood).block(Vec3::new(x, 1.9, -4.85), Vec3::new(0.62, 1.0, 0.06), oak).rounded_box(Vec3::new(x, 1.95, -4.79), Vec3::new(0.42, 0.68, 0.04), 0.03, lighten(oak, 0.12));
        }
        for (y, w) in [(2.95, 0.07), (8.7, 0.16)] {
            g.tex(Tex::Metal).capsule(Vec3::new(-16.0, y, -4.8), Vec3::new(16.0, y, -4.8), w, w, gold);
        }
        // Telón central recogido, con su galería y el escudo de la casa.
        g.append(&curtain(8.4, 6.3, hex(0xc22a48)), xyz(0.3, DAIS, -4.55));
        for s in [-1.0f32, 1.0] {
            for (j, w) in [0.62f32, 0.42].into_iter().enumerate() {
                let x = s * (4.2 - 0.55 * j as f32) + 0.3;
                g.tex(Tex::Velvet).tube_tapered(&[Vec3::new(x - s * 0.7, 7.2, -4.1), Vec3::new(x - s * 0.15, 5.2, -4.05), Vec3::new(x + s * 0.18, 3.4, -4.1), Vec3::new(x, 1.15, -4.1)], move |t| w * (1.0 - 0.45 * (t * PI).sin()), mix(hex(0xd83a56), hex(0x9a1f38), j as f32));
            }
            g.tex(Tex::Metal).torus_oriented(Vec3::new(s * 4.33 + 0.3, 3.4, -4.1), Quat::from_rotation_z(s * 0.15), 0.42, 0.07, gold);
            g.tex(Tex::Hair).cone(Vec3::new(s * 4.75 + 0.3, 2.75, -3.8), 0.12, 0.5, gold);
            // Columnas doradas y jarrones con flores.
            g.append(&column(7.4, 0.36, hex(0xfff0d8)), xyz(s * 5.6 + 0.3, DAIS, -4.1));
            for y in [2.0, 7.7] {
                g.tex(Tex::Metal).torus(Vec3::new(s * 5.6 + 0.3, y, -4.1), 0.4, 0.06, gold);
            }
        }
        for k in 0..9 {
            let x = (k as f32 - 4.0) * 0.98 + 0.3;
            let swag: Vec<Vec3> = (0..=8).map(|j| { let q = j as f32 / 8.0; Vec3::new(x - 0.49 + 0.98 * q, 7.15 - 1.5 * q * (1.0 - q), -3.85) }).collect();
            g.tex(Tex::Velvet).tube_tapered(&swag, |t| 0.09 + 0.12 * (t * PI).sin(), hex(0xd83a56));
            g.tex(Tex::Metal).ball(Vec3::new(x, 6.62, -3.72), 0.07, gold);
        }
        g.tex(Tex::Metal).rounded_box(Vec3::new(0.3, 7.32, -4.0), Vec3::new(4.9, 0.17, 0.3), 0.08, gold);
        // Cuadros famosos (o casi).
        for (k, (x, y, w, h)) in [(-7.3f32, 4.9f32, 1.9f32, 2.3f32), (7.9, 4.9, 1.9, 2.3), (-10.2, 5.0, 2.2, 1.6), (10.7, 5.0, 2.2, 1.6)].into_iter().enumerate() {
            g.append(&painting([1, 4, 0, 3][k], w, h), xyz(x, y, -4.8));
        }
        // Atril de Michael con su martillo grabado, y una pila de lotes ya vendidos.
        let h = HOST + Vec3::Z * 0.62;
        g.tex(Tex::Wood).rounded_box(h + Vec3::Y * 0.06, Vec3::new(0.72, 0.06, 0.42), 0.04, dark).rounded_box(h + Vec3::Y * 0.55, Vec3::new(0.52, 0.5, 0.28), 0.05, oak);
        g.rounded_box(h + Vec3::Y * 1.08, Vec3::new(0.72, 0.05, 0.4), 0.04, dark);
        g.tex(Tex::Velvet).rounded_box(h + Vec3::new(0.0, 0.56, 0.275), Vec3::new(0.4, 0.36, 0.02), 0.02, hex(0x6a3fd0));
        g.append(&star(0.3, gold), Transform::from_translation(h + Vec3::new(0.0, 0.56, 0.29)));
        g.tex(Tex::Wood).cylinder(h + Vec3::new(0.38, 1.13, 0.1), 0.16, 0.07, 0.02, hex(0x5f3520));
        for (k, (x, z, s)) in [(3.3f32, -3.1f32, 0.72f32), (4.4, -2.5, 0.6), (-5.6, -2.3, 0.62)].into_iter().enumerate() {
            let look = [Look3::Oak, Look3::Royal, Look3::Riddle][k];
            let [body, lid] = coffer(look);
            let at = put(x, DAIS, z, -x.signum() * 0.4, s);
            g.append(&body, at).append(&lid, at * xyz(0.0, 1.09, -0.48));
        }
        let mut vase = Geo::new();
        vase.tex(Tex::Tiles).lathe(Vec3::ZERO, &[(0.0, 0.0), (0.2, 0.0), (0.34, 0.3), (0.3, 0.6), (0.14, 0.8), (0.2, 0.92), (0.0, 0.9)], 24, hex(0x3f8fd0));
        for k in 0..16 {
            let a = k as f32 * 2.4;
            let p = Vec3::new(a.cos() * 0.36 * dice(k).sqrt(), 1.25 + 0.4 * dice(k + 5), a.sin() * 0.3 * dice(k).sqrt());
            vase.tex(Tex::Leaf).capsule(Vec3::Y * 0.85, p, 0.015, 0.012, hex(0x4f9a4a));
            vase.tex(Tex::Plain).ellipsoid_res(p, Vec3::new(0.12, 0.1, 0.12), [hex(0xff8fb0), Color::WHITE, hex(0xffd23f)][k % 3], 10, 7).ball(p + Vec3::new(0.0, 0.03, 0.08), 0.045, hex(0xf0a030));
        }
        for x in [-4.7, 5.9] {
            g.append(&vase, put(x, DAIS, -3.2, x, 1.0));
        }
        g
    })];
    // El público cuchichea en los palcos.
    for (k, (x, y, z, yaw)) in [(-7.0f32, 1.55f32, 0.3f32, 0.42f32), (7.0, 1.55, 0.3, -0.42)].into_iter().enumerate() {
        kids.push(kit.toy(box_seat(k), put(x, y, z, yaw, 0.92)));
    }
    let lamps = kit.cached("arana", chandelier);
    let toy = kit.mats.toy.clone();
    for (k, x) in [-3.9f32, 4.4].into_iter().enumerate() {
        kids.push(kit.commands.spawn((Mesh3d(lamps.clone()), MeshMaterial3d(toy.clone()), xyz(x, 7.9, 0.6), Sway { base: Quat::IDENTITY, axis: Vec3::Z, amp: 0.025, speed: 0.9, phase: k as f32 * 2.0 }, NotShadowCaster)).id());
        kids.push(lamp(kit, Vec3::new(x, 5.6, 1.6), hex(0xffc980), 520_000.0, 12.0));
    }
    // Foco sobre el cofre, con motas de polvo dorado.
    let light = light_material(kit);
    let base = Quat::from_rotation_x(-0.12);
    let b = kit.geo(beam(hex(0x8a6a3a), 7.4, 1.9), &light, Transform::from_translation(CHEST + Vec3::new(0.0, 7.3, 0.9)).with_rotation(base));
    kit.commands.entity(b).insert((NotShadowCaster, Sway { base, axis: Vec3::Z, amp: 0.03, speed: 0.7, phase: 0.0 }));
    kids.push(b);
    kids.push(lamp(kit, CHEST + Vec3::new(0.0, 4.0, 2.2), hex(0xffe6b8), 700_000.0, 9.0));
    kids.extend(super::shared::flurry(kit, 36, hex(0xffe2a0), Vec3::new(5.5, 5.5, 2.5), 0.12, 0.018));
    kids
}

fn gap(n: usize) -> f32 {
    (10.6 / n as f32).min(2.1)
}

fn spot(i: usize, n: usize) -> Vec3 {
    let x = row(n, gap(n))[i];
    Vec3::new(x, 0.0, 2.75 + 0.022 * x * x)
}

/// Un cofre nuevo, con la tapa y lo que lleva dentro. Devuelve las tres piezas.
fn bring(kit: &mut Kit, lot: Lot, royal: bool, at: Vec3) -> [Entity; 3] {
    let look = if matches!(lot, Lot::Mystery(_)) { Look3::Riddle } else if royal { Look3::Royal } else { Look3::Oak };
    let toy = kit.mats.toy.clone();
    let body = kit.cached_kind("cofre", look as usize, || { let [b, _] = coffer(look); b });
    let lid = kit.cached_kind("tapa", look as usize, || { let [_, l] = coffer(look); l });
    let prize = kit.cached_kind("lote", (lot.points() + 15) as usize, || loot(lot));
    let mut piece = |m: Handle<Mesh>, t: Transform| kit.commands.spawn((Mesh3d(m), MeshMaterial3d(toy.clone()), t)).id();
    let l = piece(lid, xyz(0.0, 1.09, -0.48));
    let p = piece(prize, xyz(0.0, 1.0, 0.0).with_scale(HIDDEN));
    let b = piece(body, Transform::from_translation(at).with_scale(Vec3::splat(1.18)));
    kit.adopt(b, &[l, p]);
    [b, l, p]
}

/// Postor con su atril, su dinero y su paleta.
fn bidder(kit: &mut Kit, e: Entity, i: usize, at: Vec3, w: f32, money: u8, bid: Option<u8>) -> Vec<Entity> {
    let toy = kit.mats.toy.clone();
    let yaw = -at.x * 0.035;
    let base = put(at.x, 0.0, at.z + 0.62, yaw, 1.0);
    let d = kit.toy(desk(i, w), base);
    let plate = kit.cached_kind("dinero", money as usize, || numeral(&money.to_string(), 0.25, Tex::Plain, hex(0x5a3a1a)));
    let stack = kit.cached_kind("monedas", money as usize / 5, || coins(money as usize / 5));
    let card = kit.cached_kind("paleta", i * 100 + bid.map_or(99, usize::from), || paddle(i, bid));
    let mut piece = |m: Handle<Mesh>, t: Transform, p: Part| kit.commands.spawn((Mesh3d(m), MeshMaterial3d(toy.clone()), t, p)).id();
    let plate = piece(plate, xyz(0.0, 0.43, 0.28), Part::Purse(i));
    let stack = piece(stack, xyz(w * 0.24, 0.865, 0.06), Part::Stack(i));
    let card = piece(card, xyz(0.0, -0.24, 0.03).with_rotation(Quat::from_rotation_x(PI)), Part::Paddle(i));
    kit.adopt(d, &[plate, stack]);
    attach(kit, e, card, |p| p.joints[ELBOW]);
    vec![d]
}

fn host(kit: &mut Kit, anim: Anim) -> Entity {
    let e = kit.avatar_playing(&AvatarSpec::michael(), put(HOST.x, HOST.y + 0.1, HOST.z, 0.25, 1.12), anim, 0.4);
    let m = kit.toy(mallet(), xyz(0.0, -0.2, 0.03).with_rotation(Quat::from_rotation_x(0.7)));
    attach(kit, e, m, |p| p.joints[ELBOW]);
    kit.commands.entity(e).insert(Host);
    e
}

fn setup(mut kit: Kit, session: Res<Session>, mut rig: ResMut<CameraRig>) {
    let root = scene_root(&mut kit);
    let n = session.len();
    let mut kids = hall(&mut kit);
    kids.push(host(&mut kit, Anim::Wave));
    for i in 0..n {
        let at = spot(i, n);
        let e = player(&mut kit, &session, i, put(at.x, 0.12, at.z, -at.x * 0.035, 0.86), Anim::Idle);
        kids.push(e);
        kids.extend(bidder(&mut kit, e, i, at, gap(n).min(1.5), PURSE, None));
    }
    kit.adopt(root, &kids);
    // Con poca gente, más cerca: que se lean bien las caras.
    let (fov, look) = if n <= 3 { (0.49, 1.4) } else { (0.55, 1.62) };
    rig.cut_to(Vec3::new(0.0, 4.5, 14.2), Vec3::new(0.0, look, -0.6), fov);
    kit.commands.insert_resource(Sale {
        all: vec![Bidder { money: PURSE, points: 0 }; n],
        lots: deal(rand::random),
        round: 0,
        stage: Stage::Enter,
        t: 0.0,
        tone: 1,
        clue: "",
        bids: vec![None; n],
        due: vec![0.0; n],
        settled: 0.0,
        deal: Deal::default(),
        beat: 0,
        root,
        chest: None,
        bubble: None,
    });
}

/// Bocadillo de Michael con lo que cuenta del cofre.
fn speech(commands: &mut Commands, round: usize, clue: &str) -> Entity {
    let e = canvas(commands, 7, |p| {
        p.spawn((
            Node { flex_direction: FlexDirection::Column, row_gap: px(2.0), padding: UiRect::axes(px(18.0), px(8.0)), border: UiRect::all(px(3.0)), border_radius: BorderRadius::all(px(24.0)), ..centered(at(20.0, 14.0, 440.0, 108.0)) },
            vertical(alpha(Color::WHITE, 0.98), alpha(hex(0xf3ecff), 0.96)),
            BorderColor::all(hex(0x6a3fd0)),
            soft_shadow(0.35),
            Spring::from(0.4),
        ))
        .with_children(|p| {
            label(p, format!("Cofre {round} de {ROUNDS}"), 20.0, hex(0x6a3fd0));
            p.spawn((Text::new(clue), font(24.0), TextColor(INK), TextLayout::new_with_justify(Justify::Center), Node { max_width: px(400.0), ..default() }));
        });
    });
    commands.entity(e).insert((SceneRoot, DespawnOnExit(Screen::Minigame)));
    e
}

fn play(
    mut kit: Kit,
    mut table: Table,
    mut s: ResMut<Sale>,
    mut actors: Query<(Option<&Actor>, &mut AvatarAnim), Or<(With<Actor>, With<Host>)>>,
    mut parts: Query<(&Part, &mut Mesh3d)>,
    mut tf: Query<&mut Transform, Without<AvatarAnim>>,
) {
    let s = &mut *s;
    let (n, dt, level) = (table.n(), table.dt(), table.level());
    s.t += dt;
    let lot = s.lots[s.round.min(ROUNDS - 1)];
    match s.stage {
        Stage::Enter => {
            if s.chest.is_none() {
                let royal = rand::random::<f32>() < match lot { Lot::Hoard => 0.7, Lot::Trinket => 0.35, _ => 0.5 };
                let c = bring(&mut kit, lot, royal, CHEST + Vec3::X * 9.0);
                kit.adopt(s.root, &[c[0]]);
                s.chest = Some(c);
                let r = rand::random::<f32>();
                let p = lot.tells();
                s.tone = if r < p[0] { 0 } else if r < p[0] + p[1] { 1 } else { 2 };
                s.clue = if matches!(lot, Lot::Mystery(_)) { PUZZLE[rand::random_range(0..3)] } else { PATTER[s.tone][(s.round * 2 + rand::random_range(0..2)) % 6] };
                if let Some(b) = s.bubble.replace(speech(&mut kit.commands, s.round + 1, s.clue)) {
                    kit.commands.entity(b).despawn();
                }
                s.bids = vec![None; n];
                s.due = (0..n).map(|_| 1.2 + 3.4 * rand::random::<f32>()).collect();
                s.settled = 0.0;
                sfx(&mut kit.commands, Sfx::Whoosh);
            }
            table.clock(format!("Cofre {} de {ROUNDS}", s.round + 1));
            if s.t > ENTER {
                (s.stage, s.t) = (Stage::Bid, 0.0);
                sfx(&mut kit.commands, Sfx::Bell);
            }
        }
        Stage::Bid => {
            for (i, k) in table.picked() {
                if s.bids[i].is_none() && k <= LIMIT.min(s.all[i].money) {
                    s.bids[i] = Some(k);
                    sfx(&mut kit.commands, Sfx::Pop);
                }
            }
            for i in 0..n {
                if table.bot(i) && s.bids[i].is_none() && s.t > s.due[i] {
                    let left = &s.lots[s.round..];
                    // Los buenos llevan la cuenta de lo que ya ha salido.
                    let known = [Lot::Hoard, Lot::Fine, Lot::Trinket, Lot::Trap];
                    let w = worth(s.tone, matches!(lot, Lot::Mystery(_)), if level == Difficulty::Hard { left } else { &known });
                    s.bids[i] = Some(cpu_bid(level, s.all[i].money, ROUNDS - s.round, n, w, rand::random()));
                    sfx(&mut kit.commands, Sfx::Pop);
                }
            }
            let left = BID - s.t;
            table.clock(format!("{}", left.max(0.0).ceil()));
            if left < 3.0 && left.ceil() as u32 != s.beat {
                s.beat = left.ceil() as u32;
                sfx(&mut kit.commands, Sfx::Tick);
            }
            if s.bids.iter().all(Option::is_some) {
                s.settled += dt;
            }
            if left <= 0.0 || s.settled > HURRY {
                let bids: Vec<u8> = s.bids.iter().map(|b| b.unwrap_or(0)).collect();
                s.bids = bids.iter().map(|b| Some(*b)).collect();
                s.deal = settle(&bids);
                (s.stage, s.t, s.beat) = (Stage::Reveal, 0.0, 0);
                sfx(&mut kit.commands, Sfx::Whoosh);
                for (p, mut m) in &mut parts {
                    if let Part::Paddle(i) = *p {
                        m.0 = kit.cached_kind("paleta", i * 100 + bids[i] as usize, || paddle(i, Some(bids[i])));
                    }
                }
            }
        }
        Stage::Reveal => {
            let calls = ["¡A la una…", "a las dos…", "y a las tres!"];
            let b = (s.t / (REVEAL / 3.0)) as u32;
            table.clock(calls[b.min(2) as usize]);
            if b >= s.beat && b < 3 {
                s.beat = b + 1;
                sfx(&mut kit.commands, Sfx::Bonk);
                table.rig.shake = 0.04;
                if b == 1 {
                    for i in s.deal.clash.clone() {
                        pop_text(&mut kit, spot(i, n) + Vec3::Y * 2.95, "¡Empate!", 26.0, hex(0xff4f5f), 1.6);
                        jolt(&mut kit, i);
                    }
                    if !s.deal.clash.is_empty() {
                        sfx(&mut kit.commands, Sfx::Bad);
                    }
                }
            }
            if s.t > REVEAL {
                pay(&mut s.all, &s.deal, lot);
                (s.stage, s.t, s.beat) = (Stage::Open, 0.0, 0);
                sfx(&mut kit.commands, Sfx::Crumble);
                if let Some(w) = s.deal.winner {
                    pop_text(&mut kit, spot(w, n) + Vec3::Y * 2.95, &format!("¡Tuyo por {}!", s.deal.price), 28.0, accent(w), 1.8);
                }
                for (p, mut m) in &mut parts {
                    match *p {
                        Part::Purse(i) => { let k = s.all[i].money; m.0 = kit.cached_kind("dinero", k as usize, || numeral(&k.to_string(), 0.25, Tex::Plain, hex(0x5a3a1a))); }
                        Part::Stack(i) => { let k = s.all[i].money.div_ceil(5) as usize; m.0 = kit.cached_kind("monedas", k, || coins(k)); }
                        Part::Paddle(_) => {}
                    }
                }
            }
        }
        Stage::Open => {
            let won = s.deal.winner;
            table.clock(if won.is_some() { "¡Adjudicado!" } else { "¡Desierto!" });
            if s.beat == 0 && s.t > 0.45 {
                s.beat = 1;
                let good = lot != Lot::Trap;
                let c = if good { hex(0xffd23f) } else { hex(0x7fcf5a) };
                burst(&mut kit, CHEST + Vec3::Y * 1.6, c, 26, 0.12, 4.2);
                pop_text(&mut kit, CHEST + Vec3::new(0.0, 0.55, 1.6), lot.title(), 34.0, if good { hex(0xf0a000) } else { hex(0xe0303f) }, 1.7);
                if !good {
                    super::shared::smoke(&mut kit, CHEST + Vec3::Y * 1.7, hex(0x9fdc7a), 0.8);
                }
                sfx(&mut kit.commands, if !good { Sfx::Burst } else { Sfx::Good });
                if let Some(w) = won {
                    let (p, v) = (spot(w, n) + Vec3::Y * 2.4, lot.points());
                    pop_text(&mut kit, p, &format!("{}{v}", if v > 0 { "+" } else { "" }), 46.0, if v > 0 { hex(0x2fbf62) } else { hex(0xf0434c) }, 1.6);
                    kit.commands.write_message(Buzz(w, if good { Haptic::Good } else { Haptic::Bad }));
                    if good {
                        hooray(&mut kit, p);
                    }
                }
            }
            if s.t > OPEN {
                s.round += 1;
                s.t = 0.0;
                if s.round >= ROUNDS {
                    s.stage = Stage::End;
                } else {
                    s.stage = Stage::Enter;
                    if let Some([body, ..]) = s.chest.take() {
                        // Se va por el otro lado del escenario mientras entra el siguiente.
                        kit.commands.entity(body).insert((Toss { from: CHEST, to: CHEST - Vec3::X * 13.0, height: 0.0, spin: Vec3::ZERO, t: 0.0, seconds: 0.8, vanish: true }, Transform::from_translation(CHEST).with_scale(Vec3::splat(1.18))));
                    }
                }
            }
        }
        Stage::End => {
            table.clock("¡Subasta cerrada!");
            if s.t > 1.2 {
                for i in 0..n {
                    if s.all[i].points > 0 {
                        table.record(i, s.all[i].points as f32);
                    }
                }
                table.run.finish(outcomes(&s.all));
                return;
            }
        }
    }
    // El cofre entra rodando, tiembla si trae algo raro y se abre de golpe.
    if let Some([body, lid, prize]) = s.chest {
        if let Ok(mut p) = tf.get_mut(body) {
            let k = if s.stage == Stage::Enter { (s.t / ENTER).min(1.0) } else { 1.0 };
            let ease = 1.0 - (1.0 - k).powi(3);
            p.translation = CHEST + Vec3::X * 9.0 * (1.0 - ease);
            let itch = if s.stage == Stage::Bid && s.tone > 0 { (s.t * 1.7).sin().max(0.0).powi(12) } else { 0.0 };
            p.rotation = Quat::from_rotation_z(0.05 * itch * (s.t * 46.0).sin() - 0.06 * (1.0 - k)) * Quat::from_rotation_y(-0.12);
        }
        let open = if matches!(s.stage, Stage::Open | Stage::End) { if s.stage == Stage::End { 1.0 } else { ((s.t - 0.25) / 0.35).clamp(0.0, 1.0) } } else { 0.0 };
        if let Ok(mut p) = tf.get_mut(lid) {
            let over = open + 0.18 * (open * PI).sin();
            p.rotation = Quat::from_rotation_x(-1.75 * over);
        }
        if let Ok(mut p) = tf.get_mut(prize) {
            let up = if s.stage == Stage::End { 1.0 } else if s.stage == Stage::Open { ((s.t - 0.42) / 0.45).clamp(0.0, 1.0) } else { 0.0 };
            let pop = up + 0.35 * (up * PI).sin();
            p.scale = Vec3::splat((0.95 * pop).max(1e-3));
            let trap = lot == Lot::Trap;
            p.translation.y = 1.0 + if trap { 0.0 } else { 0.35 * up + 0.05 * (s.t * 3.0).sin() * up };
            p.rotation = if trap { Quat::from_rotation_x(0.35 * up) * Quat::from_rotation_z(0.3 * (s.t * 11.0).sin() * (1.0 - s.t / 2.4).max(0.0)) } else { Quat::from_rotation_y(if lot == Lot::Hoard { 0.0 } else { (s.t - 0.4) * 1.4 }) };
        }
    }
    for (a, mut anim) in &mut actors {
        let Some(&Actor(i)) = a else {
            anim.play(match s.stage {
                Stage::Enter => Anim::Present,
                Stage::Bid => if s.t < 2.4 { Anim::Present } else { Anim::Idle },
                Stage::Reveal => Anim::Chop,
                Stage::Open => if lot == Lot::Trap && s.t > 0.45 { Anim::Fright } else { Anim::Cheer },
                Stage::End => Anim::Wave,
            });
            continue;
        };
        let bid = s.bids[i].unwrap_or(0);
        let won = s.deal.winner == Some(i);
        anim.play(match s.stage {
            Stage::Enter => Anim::Idle,
            Stage::Bid => Anim::Idle,
            Stage::Reveal => if s.deal.clash.contains(&i) && s.beat >= 2 { Anim::Shock } else { Anim::Point(0) },
            Stage::Open => match (won, s.t > 0.5) {
                (true, true) => if lot == Lot::Trap { Anim::Sad } else { Anim::Party },
                (true, false) => Anim::Point(0),
                (false, true) if bid > 0 && lot == Lot::Trap => Anim::Cheer,
                _ => Anim::Idle,
            },
            Stage::End => if outcomes(&s.all)[i].place == 1 { Anim::Party } else { Anim::Idle },
        });
    }
    for i in 0..n {
        let b = s.all[i];
        let waiting = s.stage == Stage::Bid && s.bids[i].is_some();
        table.score(i, if waiting { "¡Listo!".into() } else { format!("{} pts", b.points) });
        let bid = s.bids[i].unwrap_or(0);
        let text = match s.stage {
            Stage::Enter => format!("Cofre {} de {ROUNDS}: {}", s.round + 1, s.clue),
            Stage::Bid if waiting => if bid == 0 { "Este lo dejas pasar. ¡Cara de póker!".into() } else { format!("Has pujado {bid}. ¡Cara de póker!") },
            Stage::Bid => format!("«{}» Si empatáis arriba, esas pujas se anulan.", s.clue),
            Stage::Reveal => "¡Arriba las paletas!".into(),
            _ => match s.deal.winner {
                Some(w) if w == i => format!("{} {} puntos por {} monedas", lot.title(), lot.points(), s.deal.price),
                _ if s.deal.clash.contains(&i) => "¡Empate! Tu puja no vale y no pagas nada".into(),
                Some(w) => format!("Se lo lleva {} por {} monedas", table.session.name(w), s.deal.price),
                None => "¡Nadie se lo lleva!".into(),
            },
        };
        let picked = if matches!(s.stage, Stage::Enter) { None } else { s.bids[i] };
        table.pad(i, text, s.stage == Stage::Bid && !waiting, Pad::Bid { max: LIMIT, money: b.money, picked });
    }
}

pub fn miniature(kit: &mut Kit, kids: &mut Vec<Entity>) -> (Vec3, Vec3, f32, Color) {
    kids.extend(hall(kit));
    let h = host(kit, Anim::Cheer);
    kit.commands.entity(h).insert(put(-1.75, DAIS + 0.1, -0.85, 0.35, 1.25));
    kids.push(h);
    let [body, lid, prize] = bring(kit, Lot::Hoard, true, CHEST + Vec3::new(0.35, 0.0, 0.3));
    kit.commands.entity(body).insert(put(CHEST.x + 0.35, DAIS, CHEST.z + 0.3, -0.25, 1.35));
    kit.commands.entity(lid).insert(xyz(0.0, 1.09, -0.48).with_rotation(Quat::from_rotation_x(-1.75)));
    kit.commands.entity(prize).insert(xyz(0.0, 1.12, 0.0).with_scale(Vec3::splat(1.05)));
    kids.push(body);
    for (k, (x, bid)) in [(-1.55f32, 25u8), (0.2, 50), (1.95, 10)].into_iter().enumerate() {
        let at = Vec3::new(x, 0.0, 2.6);
        let e = kit.avatar_playing(&dressed(k + 1, [5, 2, 0][k]), put(x, 0.12, at.z, 0.0, 0.92), Anim::Point(0), k as f32);
        kids.push(e);
        kids.extend(bidder(kit, e, k, at, 1.4, [75, 50, 90][k], Some(bid)));
    }
    (Vec3::new(0.3, 3.1, 8.8), Vec3::new(0.15, 2.05, -0.4), 0.56, hex(0x2f7a70))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_highest_bid_pays_and_takes_it() {
        let mut all = vec![Bidder { money: PURSE, points: 0 }; 3];
        let d = settle(&[20, 35, 0]);
        assert_eq!(d, Deal { winner: Some(1), price: 35, clash: vec![] });
        pay(&mut all, &d, Lot::Hoard);
        assert_eq!(all[1], Bidder { money: 65, points: 30 });
        assert_eq!(all[0], Bidder { money: 100, points: 0 }, "quien no gana no paga");
        pay(&mut all, &settle(&[0, 0, 50]), Lot::Trap);
        assert_eq!(all[2], Bidder { money: 50, points: -15 });
    }

    #[test]
    fn ties_cancel_each_other_and_the_next_one_wins() {
        assert_eq!(settle(&[50, 50, 15, 10]), Deal { winner: Some(2), price: 15, clash: vec![0, 1] });
        assert_eq!(settle(&[50, 50, 15, 15, 5]).winner, Some(4));
        assert_eq!(settle(&[30, 30]), Deal { winner: None, price: 0, clash: vec![0, 1] });
        assert_eq!(settle(&[0, 0, 0]), Deal::default(), "sin pujas se queda sin vender, y nadie empata");
        // Un empate por debajo de la ganadora no molesta a nadie.
        assert_eq!(settle(&[10, 40, 10]), Deal { winner: Some(1), price: 40, clash: vec![] });
    }

    #[test]
    fn every_night_has_treasure_mystery_and_a_trap() {
        for _ in 0..200 {
            let l = deal(rand::random);
            let count = |f: fn(&Lot) -> bool| l.iter().filter(|x| f(x)).count();
            assert_eq!(l.len(), ROUNDS);
            assert!(count(|x| *x == Lot::Hoard) == 1 && count(|x| matches!(x, Lot::Mystery(_))) == 1);
            assert!((1..=2).contains(&count(|x| *x == Lot::Trap)));
        }
        assert_eq!(Lot::Trap.points(), -15);
        for l in [Lot::Hoard, Lot::Fine, Lot::Trinket, Lot::Mystery(true), Lot::Trap] {
            assert!((l.tells().iter().sum::<f32>() - 1.0).abs() < 1e-5);
        }
    }

    #[test]
    fn hints_help_but_do_not_give_it_away() {
        let all = [Lot::Hoard, Lot::Fine, Lot::Trinket, Lot::Trap];
        let [good, odd, bad] = [0, 1, 2].map(|t| worth(t, false, &all));
        assert!(good > odd && odd > bad && bad < 5.0, "{good} {odd} {bad}");
        assert!(all.iter().all(|l| l.tells().iter().all(|p| *p > 0.0)), "cualquier cofre puede sonar de cualquier manera");
    }

    #[test]
    fn more_points_win_and_money_breaks_ties() {
        let b = |points, money| Bidder { money, points };
        let o = outcomes(&[b(20, 10), b(35, 0), b(20, 40), b(-15, 100)]);
        assert_eq!(o.iter().map(|o| o.place).collect::<Vec<_>>(), [3, 1, 2, 4]);
        assert_eq!(o[3].detail, "-15 puntos · 100 monedas");
    }

    #[test]
    fn computers_never_spend_what_they_do_not_have() {
        for level in [Difficulty::Easy, Difficulty::Medium, Difficulty::Hard] {
            for money in 0..=PURSE {
                for rounds in 1..=ROUNDS {
                    for k in 0..10 {
                        let b = cpu_bid(level, money, rounds, 2 + k % 7, k as f32 * 5.0 - 15.0, [k as f32 / 9.0, 1.0]);
                        assert!(b <= money.min(LIMIT) && b.is_multiple_of(5), "{money} {b}");
                    }
                }
            }
        }
        assert!(cpu_bid(Difficulty::Hard, 100, 3, 4, 25.0, [0.5; 2]) > cpu_bid(Difficulty::Hard, 100, 3, 4, 8.0, [0.5; 2]));
    }

    /// Partidas enteras entre CPU: hay ventas, y saber escuchar da más puntos.
    #[test]
    fn listening_pays_off() {
        for n in [2, 4, 8] {
            let (mut sold, mut wise, mut naive) = (0, 0, 0);
            for _ in 0..600 {
                let lots = deal(rand::random);
                let mut all = vec![Bidder { money: PURSE, points: 0 }; n];
                for (r, lot) in lots.iter().enumerate() {
                    let (x, p) = (rand::random::<f32>(), lot.tells());
                    let tone = if x < p[0] { 0 } else if x < p[0] + p[1] { 1 } else { 2 };
                    let w = worth(tone, matches!(lot, Lot::Mystery(_)), &lots[r..]);
                    let bids: Vec<u8> = (0..n).map(|i| cpu_bid(if i % 2 == 0 { Difficulty::Hard } else { Difficulty::Easy }, all[i].money, ROUNDS - r, n, w, rand::random())).collect();
                    let d = settle(&bids);
                    sold += usize::from(d.winner.is_some());
                    pay(&mut all, &d, *lot);
                }
                wise += all.iter().step_by(2).map(|b| b.points).sum::<i32>();
                naive += all.iter().skip(1).step_by(2).map(|b| b.points).sum::<i32>();
            }
            println!("{n}: {sold} ventas de 3000; listos {wise}, novatos {naive}");
            assert!(sold > 1900 && wise > naive, "{n}: {sold} {wise} {naive}");
        }
    }

    #[test]
    fn figures_have_every_digit() {
        assert!("0123456789?-".chars().all(|c| !strokes(c).is_empty()));
        for look in [Look3::Oak, Look3::Royal, Look3::Riddle] {
            assert!(coffer(look).iter().all(|g| g.vertex_count() > 0));
        }
        for g in [loot(Lot::Hoard), loot(Lot::Trinket), loot(Lot::Mystery(true)), loot(Lot::Mystery(false)), loot(Lot::Trap), chandelier(), box_seat(1), painting(1, 2.0, 2.0), paddle(0, Some(50)), coins(0)] {
            assert!((0..g.vertex_count()).all(|i| g.normal(i).is_finite()));
        }
    }
}
