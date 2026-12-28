//! El bingo: 36 caras, cartones de 4 × 4 y un bombo con sorpresas. Las bolas de minijuego dan
//! a quien gane una cara a elegir, que también se les marca a los demás que la tengan.

use std::f32::consts::PI;

use bevy::light::NotShadowCaster;
use bevy::prelude::*;
use rand::Rng;
use rand::seq::SliceRandom;

use super::*;
use crate::input::Pick;
use crate::network::{PhoneView, PhoneViews, Section};
use crate::props;
use crate::sky::{Look, Mood};
use crate::ui::world::WorldLabel;

pub const FACES: usize = 36;
const MINIGAMES: usize = 10;
const SIDE: usize = 4;
const CELLS: usize = SIDE * SIDE;
/// Lo que se espera a que cada cual elija su cartón.
const CHOOSE: f32 = 25.0;

pub type Card = [u8; CELLS];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ball {
    Face(u8),
    Minigame,
}

// ---------------------------------------------------------------- Reglas

/// Un cartón: 16 caras distintas.
fn card(rng: &mut impl Rng) -> Card {
    let mut all: Vec<u8> = (0..FACES as u8).collect();
    all.shuffle(rng);
    std::array::from_fn(|i| all[i])
}

/// El orden del bombo: una bola por cara y diez de minijuego, que nunca salen las primeras ni
/// dos seguidas.
fn bag(rng: &mut impl Rng) -> Vec<Ball> {
    let mut faces: Vec<u8> = (0..FACES as u8).collect();
    faces.shuffle(rng);
    // Cada bola de minijuego va justo detrás de una cara distinta: así no puede fallar.
    let mut after: Vec<usize> = (0..FACES).collect();
    after.shuffle(rng);
    let after = &after[..MINIGAMES];
    let mut out = Vec::with_capacity(FACES + MINIGAMES);
    for (i, f) in faces.into_iter().enumerate() {
        out.push(Ball::Face(f));
        if after.contains(&i) {
            out.push(Ball::Minigame);
        }
    }
    out
}

/// Las diez líneas: cuatro filas, cuatro columnas y dos diagonales.
fn lines() -> impl Iterator<Item = u16> {
    let mask = |f: &dyn Fn(usize) -> usize| (0..SIDE).fold(0u16, |m, k| m | 1 << f(k));
    let rows = (0..SIDE).map(move |r| mask(&|k| r * SIDE + k));
    let cols = (0..SIDE).map(move |c| mask(&|k| k * SIDE + c));
    let across = [mask(&|k| k * SIDE + k), mask(&|k| k * SIDE + SIDE - 1 - k)];
    rows.chain(cols).chain(across)
}

/// Casillas que forman una línea completa.
fn bingo(marks: u16) -> u16 {
    lines().filter(|l| marks & l == *l).fold(0, |a, l| a | l)
}

/// Casillas que faltan para cantar: las que cierran una línea con tres.
fn missing(marks: u16) -> u16 {
    lines().filter(|l| (marks & l).count_ones() == 3).fold(0, |a, l| a | (l & !marks))
}

fn mark(card: &Card, marks: &mut u16, face: u8) -> bool {
    let Some(k) = card.iter().position(|f| *f == face) else { return false };
    let new = *marks & (1 << k) == 0;
    *marks |= 1 << k;
    new
}

/// Qué cara conviene marcar: la que más acerca a cantar y menos ayuda a los demás.
fn best(cards: &[Card], marks: &[u16], who: usize) -> usize {
    let worth = |m: u16| -> i32 { lines().map(|l| [0, 1, 6, 40, 1000][(m & l).count_ones() as usize]).sum() };
    let gain = |i: usize, face: u8| {
        let mut m = marks[i];
        mark(&cards[i], &mut m, face);
        worth(m) - worth(marks[i])
    };
    (0..CELLS)
        .filter(|k| marks[who] & (1 << k) == 0)
        .max_by_key(|k| {
            let face = cards[who][*k];
            let others = (0..cards.len()).filter(|i| *i != who).map(|i| gain(i, face)).max().unwrap_or(0);
            gain(who, face) * 2 - others
        })
        .unwrap_or(0)
}

/// Desempate por dado: cada empatado tira hasta que uno saca más que los demás.
fn roll_off(tied: &[usize], mut die: impl FnMut() -> u8) -> (usize, Vec<u8>) {
    loop {
        let rolls: Vec<u8> = tied.iter().map(|_| die()).collect();
        let top = *rolls.iter().max().unwrap_or(&0);
        if rolls.iter().filter(|r| **r == top).count() == 1 {
            return (tied[rolls.iter().position(|r| *r == top).unwrap_or(0)], rolls);
        }
    }
}

// ---------------------------------------------------------------- Partida

#[derive(Clone, Copy, Debug, PartialEq, Default)]
enum Step {
    #[default]
    Intro,
    /// Cada cual elige su cartón, todos a la vez.
    Choose,
    Spin,
    Show,
    Launch,
    /// Vuelta del minijuego: quién marca.
    Prize,
    Mark,
    Won,
}

#[derive(Resource, Default)]
pub struct Bingo {
    pub faces: Vec<AvatarSpec>,
    offer: Vec<Card>,
    chosen: Vec<Option<usize>>,
    pub cards: Vec<Card>,
    pub marks: Vec<u16>,
    balls: Vec<Ball>,
    drawn: usize,
    minigames: usize,
    step: Step,
    t: f32,
    winner: usize,
    /// Última cara marcada, para resaltarla.
    last: Option<u8>,
    warned: Vec<bool>,
}

impl Bingo {
    fn new(players: &[AvatarSpec]) -> Self {
        let mut rng = rand::rng();
        let n = players.len();
        Self {
            faces: crowd(players, FACES, &mut rng),
            offer: (0..(n + 2).max(6)).map(|_| card(&mut rng)).collect(),
            chosen: vec![None; n],
            balls: bag(&mut rng),
            warned: vec![false; n],
            ..default()
        }
    }

    fn go(&mut self, s: Step) {
        (self.step, self.t) = (s, 0.0);
    }

    fn ball(&self) -> Option<Ball> {
        self.drawn.checked_sub(1).map(|k| self.balls[k])
    }

    /// Marca una cara en todos los cartones. Devuelve a quién le ha tocado.
    fn stamp(&mut self, face: u8) -> Vec<usize> {
        self.last = Some(face);
        (0..self.cards.len()).filter(|i| mark(&self.cards[*i], &mut self.marks[*i], face)).collect()
    }

    fn winners(&self) -> Vec<usize> {
        (0..self.marks.len()).filter(|i| bingo(self.marks[*i]) != 0).collect()
    }

    /// Cada cual se queda el suyo; a quien no ha elegido se le da uno libre.
    fn deal(&mut self) {
        for i in 0..self.chosen.len() {
            if self.chosen[i].is_none() {
                self.chosen[i] = (0..self.offer.len()).find(|k| !self.chosen.contains(&Some(*k)));
            }
        }
        self.cards = self.chosen.iter().map(|k| self.offer[k.unwrap_or(0)]).collect();
        self.marks = vec![0; self.cards.len()];
    }

    /// Nadie se queda dos veces el mismo cartón.
    fn take(&mut self, i: usize, k: usize) -> bool {
        let free = k < self.offer.len() && !self.chosen.contains(&Some(k));
        if free {
            self.chosen[i] = Some(k);
        }
        free
    }

    fn finale(&self) -> Finale {
        // Detrás de quien canta, los que menos caras tenían pendientes.
        let score: Vec<(bool, u32, u32)> = self.marks.iter().map(|m| (bingo(*m) != 0, if bingo(*m) != 0 { 0 } else { lines().map(|l| (l & m).count_ones()).max().unwrap_or(0) }, if bingo(*m) != 0 { 0 } else { m.count_ones() })).collect();
        let details = score.iter().zip(&self.marks).map(|(s, m)| if s.0 { format!("¡Bingo en {} bolas!", self.drawn) } else { format!("{} en línea · {} marcadas", s.1, m.count_ones()) }).collect();
        Finale { places: places_by(&score), details }
    }
}

// ---------------------------------------------------------------- Escena

/// Bombo que da vueltas.
#[derive(Component)]
struct Drum;
/// Bola suelta dentro del bombo.
#[derive(Component)]
struct Loose(f32);
/// Bola que acaba de salir.
#[derive(Component)]
struct Out;
/// Ficha sobre una casilla del panel de un jugador.
#[derive(Component)]
struct Chip(usize, usize);

const DRUM: Vec3 = Vec3::new(0.0, 3.5, -1.0);
const R: f32 = 1.95;
const CELL: f32 = 0.74;

/// Dónde está el panel de cada jugador y a qué tamaño.
fn board_at(i: usize, n: usize) -> Transform {
    let left = i.is_multiple_of(2);
    let (slot, cols) = (i / 2, if n > 4 { 2 } else { 1 });
    let scale: f32 = if n > 4 { 0.98 } else { 1.12 };
    let step = 3.35 * scale;
    let (col, row) = (slot % cols, slot / cols);
    let one_row = n <= 2;
    let x = 3.0 + step * 0.5 + col as f32 * step + if cols == 1 { 1.1 } else { 0.0 };
    let y = if one_row { 4.6 } else { 7.0 - row as f32 * (step + 0.32) };
    let side = if left { -1.0 } else { 1.0 };
    Transform::from_xyz(side * x, y, -1.6 + 0.16 * x).with_rotation(Quat::from_rotation_y(-side * 0.2)).with_scale(Vec3::splat(scale))
}

fn cell_at(k: usize) -> Vec3 {
    Vec3::new((k % SIDE) as f32 - 1.5, 1.5 - (k / SIDE) as f32, 0.0) * CELL
}

fn setup(mut s: Stage, mut g: ResMut<Bingo>, mut photos: Photos, mut mood: ResMut<Mood>) {
    if std::mem::take(&mut s.party.fresh) {
        let players: Vec<AvatarSpec> = s.session.players.iter().map(|p| p.spec.clone()).collect();
        *g = Bingo::new(&players);
    }
    mood.cut(Look::STAGE);
    let root = s.root();
    let n = s.n();
    let mut kids = studio(&mut s.kit, hex(0x8a2f8f), [hex(0xf2c98a), hex(0xe58f5a)]);
    let kit = &mut s.kit;
    // El bombo: peana dorada, aros y una esfera de cristal.
    let mut base = Geo::new();
    base.tex(Tex::Velvet).cylinder(Vec3::new(DRUM.x, 0.0, DRUM.z), 1.9, 0.5, 0.1, hex(0x5a2a9a));
    base.tex(Tex::Metal).cylinder(Vec3::new(DRUM.x, 0.5, DRUM.z), 1.5, 0.12, 0.04, hex(0xe8b23c));
    for x in [-1.0f32, 1.0] {
        base.tube(&[Vec3::new(x * 1.2, 0.5, DRUM.z), Vec3::new(x * 2.3, 1.7, DRUM.z), Vec3::new(x * 2.25, DRUM.y, DRUM.z)], 0.13, hex(0xe8b23c));
        base.sphere(Vec3::new(x * 2.25, DRUM.y, DRUM.z), 0.26, hex(0xd6364f));
    }
    // Tobogán por el que salen las bolas.
    base.tex(Tex::Plain).tube(&[DRUM + Vec3::new(0.0, -1.9, 0.6), DRUM + Vec3::new(0.0, -2.35, 1.5), DRUM + Vec3::new(0.0, -2.6, 2.6)], 0.3, hex(0x3fb6e8));
    kids.push(kit.toy(base, Transform::IDENTITY));
    let mut hoops = Geo::new();
    hoops.tex(Tex::Metal);
    for k in 0..4 {
        hoops.torus_oriented(Vec3::ZERO, Quat::from_rotation_x(PI / 2.0) * Quat::from_rotation_z(k as f32 * PI / 4.0) , R, 0.045, hex(0xf3c451));
    }
    for k in 0..4 {
        hoops.torus_oriented(Vec3::ZERO, Quat::from_rotation_x(k as f32 * PI / 4.0), R, 0.045, hex(0xf3c451));
    }
    let hoops = kit.toy(hoops, Transform::from_translation(DRUM));
    kit.commands.entity(hoops).insert(Drum);
    kids.push(hoops);
    let glass = kit.mats.glass.clone();
    let mut ball = Geo::new();
    ball.ellipsoid(Vec3::ZERO, Vec3::splat(R - 0.03), hex(0xd8f0ff));
    let shell = kit.geo(ball, &glass, Transform::from_translation(DRUM));
    kit.commands.entity(shell).insert(NotShadowCaster);
    kids.push(shell);
    let sphere = kit.ball();
    for k in 0..(FACES + MINIGAMES).saturating_sub(g.drawn).min(40) {
        let m = kit.paint(PLAYER_COLORS[k % 8], false);
        let e = kit.commands.spawn((Mesh3d(sphere.clone()), MeshMaterial3d(m), Transform::from_translation(DRUM).with_scale(Vec3::splat(0.23)), Loose(k as f32), NotShadowCaster)).id();
        kids.push(e);
    }
    // Paneles con el cartón de cada cual.
    let quad = kit.meshes.add(Rectangle::from_size(Vec2::splat(CELL * 0.92)));
    let faces: Vec<Handle<StandardMaterial>> = g
        .faces
        .iter()
        .map(|f| kit.materials.add(StandardMaterial { base_color_texture: Some(photos.portrait(f)), unlit: true, fog_enabled: false, alpha_mode: AlphaMode::Blend, ..default() }))
        .collect();
    for i in 0..n {
        let c = PLAYER_COLORS[i];
        let mut panel = Geo::new();
        panel.tex(Tex::Wood).rounded_box(Vec3::NEG_Z * 0.12, Vec3::new(1.66, 1.66, 0.1), 0.09, c);
        for k in 0..CELLS {
            panel.tex(Tex::Plain).rounded_box(cell_at(k) + Vec3::NEG_Z * 0.03, Vec3::new(CELL * 0.46, CELL * 0.46, 0.02), 0.015, if (k + k / SIDE).is_multiple_of(2) { hex(0xfff6e6) } else { hex(0xffe7c4) });
        }
        let at = board_at(i, n);
        let e = kit.toy(panel, at);
        kids.push(e);
        if let Some(card) = g.cards.get(i) {
            let mut on = vec![];
            for (k, f) in card.iter().enumerate() {
                on.push(kit.commands.spawn((Mesh3d(quad.clone()), MeshMaterial3d(faces[*f as usize].clone()), Transform::from_translation(cell_at(k) + Vec3::Z * 0.005), NotShadowCaster)).id());
            }
            kit.adopt(e, &on);
        }
        sign(kit, WorldLabel::point(at.translation + Vec3::Y * (1.83 * at.scale.x)), &s.session.players[i].spec.name, if n > 4 { 19.0 } else { 23.0 }, Color::WHITE, darken(c, 0.35));
    }
    // Cada jugador, a los lados del bombo.
    kit.adopt(root, &kids);
    for i in 0..n {
        let side = if i % 2 == 0 { -1.0 } else { 1.0 };
        let x = side * (3.3 + (i / 2) as f32 * 1.35);
        s.player(root, i, Transform::from_xyz(x, 0.0, 2.6).with_rotation(Quat::from_rotation_y(-side * 0.35)), Anim::Idle);
    }
    // Con dos filas de cartones hace falta más aire por arriba, para los carteles.
    let (eye, look) = if s.n() > 2 { (Vec3::new(0.0, 5.3, 18.6), Vec3::new(0.0, 4.75, 0.0)) } else { (Vec3::new(0.0, 5.0, 17.5), Vec3::new(0.0, 4.35, 0.0)) };
    s.rig.cut_to(eye, look, 0.6);
    if g.step == Step::Intro {
        s.rig.cut_to(Vec3::new(5.0, 3.0, 9.0), DRUM, 0.6);
        s.rig.speed = 0.9;
        s.rig.aim(eye, look, 0.6);
    }
}

fn play(mut s: Stage, mut g: ResMut<Bingo>, mut picks: MessageReader<Pick>, out: Query<Entity, With<Out>>, mut photos: Photos) {
    let dt = s.time.delta_secs();
    g.t += dt;
    let first = g.t <= dt * 1.5;
    let n = s.n();
    let picks: Vec<Pick> = picks.read().copied().collect();
    let pressed = s.presses();
    if let Some(o) = s.back() {
        let tied: Vec<usize> = (0..n).filter(|i| o[*i].place == 1).collect();
        let (who, rolls) = if tied.len() > 1 { roll_off(&tied, || rand::random_range(1..7)) } else { (tied[0], vec![]) };
        g.winner = who;
        g.go(Step::Prize);
        let text = if rolls.is_empty() {
            "Marca la cara que quiera en su cartón… y en los demás que la tengan".to_string()
        } else {
            let list: Vec<String> = tied.iter().zip(&rolls).map(|(i, r)| format!("{} saca {r}", s.name(*i))).collect();
            format!("Desempate a dado: {}", list.join(", "))
        };
        let title = format!("¡Elige {}!", s.name(who));
        s.say(Some(who), title, text, tint(who), 9.0);
        s.sound(Sfx::Good);
        return;
    }
    match g.step {
        Step::Intro => {
            if first {
                s.say(None, "¡Bingo!", "Cuatro caras en línea y cantas. Si sale una bola de minijuego, quien gane elige qué cara marcar", hex(0xd6249a), 5.6);
            }
            if g.t > 5.8 {
                s.rig.speed = 3.0;
                g.go(Step::Choose);
                (0..n).for_each(|i| s.buzz(i, Haptic::Turn));
            }
        }
        Step::Choose => {
            for Pick(i, k) in picks {
                if i < n && g.take(i, k as usize) {
                    s.sound(Sfx::Pop);
                }
            }
            if let Some(k) = s.digit()
                && !s.seats.0[0].online()
                && g.take(0, k)
            {
                s.sound(Sfx::Pop);
            }
            for i in pressed {
                // Sin móvil, cada pulsación pasa al siguiente cartón libre.
                if i < n && !s.seats.0[i].online() {
                    let from = g.chosen[i].map_or(0, |k| k + 1);
                    let total = g.offer.len();
                    if let Some(k) = (0..total).map(|d| (from + d) % total).find(|k| !g.chosen.contains(&Some(*k))) {
                        g.take(i, k);
                        s.sound(Sfx::Pop);
                    }
                }
            }
            for i in 0..n {
                if s.bot(i) && g.chosen[i].is_none() && g.t > 1.2 + i as f32 * 0.35 {
                    let k = rand::random_range(0..g.offer.len());
                    if g.take(i, k) {
                        s.sound(Sfx::Pop);
                    }
                }
            }
            let done = g.chosen.iter().all(Option::is_some);
            // Un momento más, por si alguien se arrepiente.
            if done && g.t < CHOOSE - 3.0 && g.t > 4.0 {
                g.t = CHOOSE - 2.0;
            }
            if g.t > CHOOSE {
                g.deal();
                g.go(Step::Spin);
                // Se vuelve a montar la escena, ya con los cartones puestos.
                s.restage();
            }
        }
        Step::Spin => {
            if first {
                out.iter().for_each(|e| s.kit.commands.entity(e).despawn());
                s.sound(Sfx::Dice);
                s.hush();
            }
            if g.t > 2.8 {
                g.drawn += 1;
                g.go(Step::Show);
                let ball = g.balls[g.drawn - 1];
                let e = roll_out(&mut s, &g, ball, &mut photos);
                s.kit.commands.entity(e).insert((Out, SceneRoot, DespawnOnExit(Screen::Party)));
                s.sound(Sfx::Whoosh);
            }
        }
        Step::Show => {
            let Some(ball) = g.ball() else { return };
            if g.t - dt < 0.9 && g.t >= 0.9 {
                match ball {
                    Ball::Minigame => {
                        s.say(None, "¡Bola de minijuego!", "Quien gane marca la cara que quiera", PINK, 3.0);
                        s.sound(Sfx::Bell);
                    }
                    Ball::Face(f) => {
                        let hit = g.stamp(f);
                        stamped(&mut s, &g, f, &hit, None);
                    }
                }
            }
            if g.t > if ball == Ball::Minigame { 3.2 } else { 4.4 } {
                if ball == Ball::Minigame {
                    g.go(Step::Launch);
                } else {
                    after_mark(&mut s, &mut g);
                }
            }
        }
        Step::Launch => {
            if first {
                g.minigames += 1;
                let id = s.any(Filter::Everyone);
                s.launch(id, None);
            }
        }
        Step::Prize => {
            if g.t > 3.2 {
                let who = g.winner;
                let (card, marks) = (g.cards[who], g.marks[who]);
                let near = missing(marks);
                let cells = card
                    .iter()
                    .enumerate()
                    .map(|(k, f)| {
                        let face = &g.faces[*f as usize];
                        let mut c = Cell::face(face).label(face.name.clone());
                        c.marked = marks & (1 << k) != 0;
                        c.off = c.marked;
                        c.hot = near & (1 << k) != 0;
                        c
                    })
                    .collect();
                let bot = best(&g.cards, &g.marks, who);
                s.ask(Ask::new(who, "Marca una cara", "A quien la tenga también se le marca", cells, bot).look("carton", SIDE));
                g.go(Step::Mark);
            }
        }
        Step::Mark => {
            if let Some(k) = s.answer() {
                let face = g.cards[g.winner][k];
                let hit = g.stamp(face);
                stamped(&mut s, &g, face, &hit, Some(g.winner));
                g.drawn = g.drawn.max(1);
                g.go(Step::Show);
                // Como una bola más, pero ya marcada: solo falta mirar si alguien canta.
                g.t = 1.0;
                let at = g.drawn - 1;
                g.balls[at] = Ball::Face(face);
            }
        }
        Step::Won => {
            if g.t - dt < 0.6 && g.t >= 0.6 {
                s.sound(Sfx::Fanfare);
            }
            if g.t > 6.0 {
                let f = g.finale();
                s.finish(f);
            }
        }
    }
}

/// Ha salido (o se ha elegido) una cara: cartel, sonido y móviles.
fn stamped(s: &mut Stage, g: &Bingo, face: u8, hit: &[usize], by: Option<usize>) {
    let name = &g.faces[face as usize].name;
    let list: Vec<String> = hit.iter().map(|i| s.name(*i)).collect();
    let text = match list.len() {
        0 => "Nadie la tenía. ¡Qué pena!".to_string(),
        1 => format!("La tiene {}", list[0]),
        k if k == s.n() => "¡La tenéis todos!".into(),
        k => format!("La tienen {} y {}", list[..k - 1].join(", "), list[k - 1]),
    };
    s.say(by, format!("¡{name}!"), text, if hit.is_empty() { GREY } else { MINT }, 2.6);
    s.sound(if hit.is_empty() { Sfx::Pop } else { Sfx::Good });
    hit.iter().for_each(|i| s.buzz(*i, Haptic::Good));
}

/// Tras marcar: bingo, aviso de quien está a una o siguiente bola.
fn after_mark(s: &mut Stage, g: &mut Bingo) {
    let won = g.winners();
    if !won.is_empty() || g.drawn >= g.balls.len() {
        let names: Vec<String> = won.iter().map(|i| s.name(*i)).collect();
        s.say(won.first().copied().filter(|_| won.len() == 1), "¡¡BINGO!!", if won.len() == 1 { format!("{} canta en la bola {}", names[0], g.drawn) } else { format!("¡Victoria compartida: {}!", names.join(" y ")) }, GOLD, 9.0);
        won.iter().for_each(|i| s.buzz(*i, Haptic::Volcano));
        let n = s.n();
        for i in won {
            let at = board_at(i, n).translation;
            let bits = crate::podium::confetti(&mut s.kit, at + Vec3::new(0.0, 1.0, 1.0), 60, false);
            bits.into_iter().for_each(|e| { s.kit.commands.entity(e).insert((SceneRoot, DespawnOnExit(Screen::Party))); });
        }
        g.go(Step::Won);
        return;
    }
    let fresh: Vec<usize> = (0..s.n()).filter(|i| missing(g.marks[*i]) != 0 && !g.warned[*i]).collect();
    if let Some(i) = fresh.first() {
        fresh.iter().for_each(|i| g.warned[*i] = true);
        let names: Vec<String> = fresh.iter().map(|i| s.name(*i)).collect();
        s.say(Some(*i), "¡A 1 DEL BINGO!", format!("{} ya {} tres en línea", names.join(" y "), if names.len() == 1 { "tiene" } else { "tienen" }), CORAL, 2.6);
        fresh.iter().for_each(|i| s.buzz(*i, Haptic::Turn));
        s.sound(Sfx::Bell);
        g.go(Step::Show);
        // Un respiro para leer el aviso antes de la bola siguiente.
        g.t = 1.0;
        return;
    }
    g.go(Step::Spin);
}

/// La bola baja por el tobogán y se planta delante, con su cara.
fn roll_out(s: &mut Stage, g: &Bingo, ball: Ball, photos: &mut Photos) -> Entity {
    let kit = &mut s.kit;
    let color = match ball {
        Ball::Face(f) => PLAYER_COLORS[f as usize % 8],
        Ball::Minigame => GOLD,
    };
    let mut b = Geo::new();
    b.tex(Tex::Plain).ellipsoid(Vec3::ZERO, Vec3::splat(1.0), color);
    let from = Transform::from_translation(DRUM + Vec3::new(0.0, -2.3, 1.2)).with_scale(Vec3::splat(0.25)).with_rotation(Quat::from_rotation_x(-7.0));
    let to = Transform::from_xyz(0.0, 2.7, 6.0).with_scale(Vec3::splat(1.0));
    let e = kit.toy(b, from);
    let mut disc = Geo::new();
    disc.tex(Tex::Plain).cylinder_z(Vec3::Z * 0.8, 0.72, 0.16, hex(0xfffaf0));
    let disc = kit.toy(disc, Transform::IDENTITY);
    let sign = match ball {
        Ball::Face(f) => {
            let m = kit.materials.add(StandardMaterial { base_color_texture: Some(photos.portrait(&g.faces[f as usize])), unlit: true, fog_enabled: false, alpha_mode: AlphaMode::Blend, ..default() });
            let q = kit.meshes.add(Rectangle::from_size(Vec2::splat(1.3)));
            kit.commands.spawn((Mesh3d(q), MeshMaterial3d(m), Transform::from_xyz(0.0, 0.04, 1.02), NotShadowCaster)).id()
        }
        Ball::Minigame => kit.toy(props::die(PINK, Color::WHITE), Transform::from_xyz(0.0, 0.0, 1.15).with_scale(Vec3::splat(0.62)).with_rotation(Quat::from_euler(EulerRot::XYZ, 0.5, 0.6, 0.0))),
    };
    kit.adopt(e, &[disc, sign]);
    kit.commands.entity(e).insert(Fly::new(from, to, 0.85, 0.5));
    e
}

/// Bolas que giran, bombo en marcha, fichas y avatares.
fn alive(
    time: Res<Time>,
    g: Res<Bingo>,
    mut kit: Kit,
    mut drum: Query<&mut Transform, (With<Drum>, Without<Loose>)>,
    mut loose: Query<(&Loose, &mut Transform), Without<Drum>>,
    chips: Query<&Chip>,
    mut actors: Query<(&crate::minigames::Actor, &mut AvatarAnim)>,
    mut spin: Local<f32>,
) {
    let now = time.elapsed_secs();
    let fast = if g.step == Step::Spin { 1.0 } else { 0.12 };
    *spin += (fast - *spin) * (time.delta_secs() * 4.0).min(1.0);
    drum.iter_mut().for_each(|mut t| t.rotate_local_x(*spin * 6.0 * time.delta_secs()));
    for (l, mut t) in &mut loose {
        let k = l.0;
        // Posadas en el fondo cuando está quieto; revueltas por toda la esfera al girar.
        let rest = Vec3::new((k * 2.4).sin() * 1.15, -1.3 + 0.55 * (k * 0.37).fract() + 0.12 * (k * 1.7).sin(), (k * 1.9).cos() * 1.0);
        let a = now * (5.0 + (k * 0.7).sin()) + k * 1.3;
        let r = 0.7 + 0.9 * (k * 0.61).fract();
        let wild = Vec3::new((k * 2.1).sin() * 1.0, a.sin() * r, a.cos() * r);
        t.translation = DRUM + rest.lerp(wild, (*spin * 1.15 - 0.15).clamp(0.0, 1.0)).clamp_length_max(R - 0.3);
    }
    // Una ficha por casilla marcada, dorada si es de la línea ganadora.
    let have: std::collections::HashSet<(usize, usize)> = chips.iter().map(|c| (c.0, c.1)).collect();
    let n = g.cards.len();
    for i in 0..n {
        for k in (0..CELLS).filter(|k| g.marks[i] & (1 << k) != 0 && !have.contains(&(i, *k))) {
            let at = board_at(i, n);
            let mesh = kit.cached("ficha de bingo", || {
                let mut m = Geo::new();
                m.torus_oriented(Vec3::ZERO, Quat::from_rotation_x(PI / 2.0), 0.27, 0.055, Color::WHITE);
                m.capsule(Vec3::new(-0.13, -0.02, 0.0), Vec3::new(-0.03, -0.13, 0.0), 0.05, 0.05, Color::WHITE);
                m.capsule(Vec3::new(-0.03, -0.13, 0.0), Vec3::new(0.16, 0.13, 0.0), 0.05, 0.05, Color::WHITE);
                m
            });
            let m = kit.paint(hex(0xe5203c), true);
            let to = at * Transform::from_translation(cell_at(k) + Vec3::Z * 0.06);
            let from = Transform { scale: to.scale * 2.6, translation: to.translation + Vec3::Z * 1.2, ..to };
            kit.commands.spawn((Mesh3d(mesh), MeshMaterial3d(m), from, Fly::new(from, to, 0.3, 0.0), Chip(i, k), SceneRoot, DespawnOnExit(Screen::Party), NotShadowCaster));
        }
    }
    if g.step == Step::Won {
        let gold = kit.paint(hex(0xffc21a), true);
        if g.t < 0.2 {
            for i in 0..n {
                let line = bingo(g.marks[i]);
                for k in (0..CELLS).filter(|k| line & (1 << k) != 0) {
                    let at = board_at(i, n) * Transform::from_translation(cell_at(k) + Vec3::Z * 0.09).with_scale(Vec3::splat(1.22));
                    let mesh = kit.cached("aro de bingo", || {
                        let mut m = Geo::new();
                        m.torus_oriented(Vec3::ZERO, Quat::from_rotation_x(PI / 2.0), 0.31, 0.05, Color::WHITE);
                        m
                    });
                    kit.commands.spawn((Mesh3d(mesh), MeshMaterial3d(gold.clone()), at, SceneRoot, DespawnOnExit(Screen::Party), NotShadowCaster));
                }
            }
        }
    }
    for (a, mut anim) in &mut actors {
        let won = g.marks.get(a.0).is_some_and(|m| bingo(*m) != 0);
        let hit = g.step == Step::Show && g.t > 0.9 && g.last.is_some_and(|f| g.cards.get(a.0).is_some_and(|c| c.contains(&f))) && matches!(g.ball(), Some(Ball::Face(_)));
        anim.play(match g.step {
            Step::Won if won => Anim::Party,
            Step::Won => Anim::Sad,
            Step::Spin => Anim::LookUp,
            _ if hit => Anim::Cheer,
            _ => Anim::Idle,
        });
    }
}

fn hud(mut commands: Commands, g: Res<Bingo>, session: Res<Session>, seats: Res<Seats>, question: Res<Question>, mut photos: Photos, old: Query<Entity, With<PartyHud>>, mut last: Local<String>) {
    let choosing = g.step == Step::Choose;
    let key = format!("{:?}{choosing}{}{}{:?}", g.chosen, g.drawn, question.open(), session.players.iter().map(|p| p.spec.name.as_str()).collect::<String>());
    redraw(&mut commands, &mut last, key, &old, |p| {
        if choosing {
            offer(p, &g, &session, &seats, &mut photos);
            return;
        }
        if g.drawn > 0 {
            corner(p, format!("Bola {} de {}", g.drawn, g.balls.len()));
        }
    });
}

/// Los cartones entre los que se elige, con sus caras y quién se ha quedado cada uno.
fn offer(p: &mut Ui, g: &Bingo, session: &Session, seats: &Seats, photos: &mut Photos) {
    let (total, cols) = (g.offer.len(), g.offer.len().div_ceil(2));
    p.spawn(centered(at(0.0, 10.0, 1280.0, 62.0))).with_children(|p| stroked(p, "Elegid vuestro cartón", Stroke::hero(46.0, PINK)));
    let (w, h) = (226.0, 262.0);
    for k in 0..total {
        let (row, col) = (k / cols, k % cols);
        let count = if row == 0 { cols } else { total - cols };
        let x = 640.0 - (count as f32 * (w + 12.0) - 12.0) / 2.0 + col as f32 * (w + 12.0);
        let owner = g.chosen.iter().position(|c| *c == Some(k));
        let c = owner.map_or(hex(0x39406b), |i| PLAYER_COLORS[i]);
        p.spawn((Node { border: UiRect::all(px(4.0)), border_radius: BorderRadius::all(px(18.0)), ..at(x, 82.0 + row as f32 * (h + 10.0), w, h) }, BackgroundColor(alpha(Color::WHITE, 0.96)), BorderColor::all(c), soft_shadow(0.4))).with_children(|p| {
            p.spawn((centered(at(0.0, 0.0, w - 8.0, 34.0)), BackgroundColor(c))).with_children(|p| {
                label(p, owner.map_or(format!("Cartón {}", k + 1), |i| session.name(i).to_string()), 19.0, Color::WHITE);
            });
            for (j, f) in g.offer[k].iter().enumerate() {
                let face = photos.portrait(&g.faces[*f as usize]);
                p.spawn((Node { border_radius: BorderRadius::all(px(8.0)), ..at(8.0 + (j % SIDE) as f32 * 51.5, 40.0 + (j / SIDE) as f32 * 53.0, 48.0, 50.0) }, BackgroundColor(hex(0xffeccd)), ImageNode::new(face)));
            }
        });
    }
    let text = if seats.online() > 0 { "Tócalo en tu móvil" } else { "Pulsa un número, o tu tecla para cambiar" };
    hint(p, text);
}

/// El cartón de alguien como sección del móvil.
fn section(g: &Bingo, i: usize) -> Section {
    let (marks, line, near) = (g.marks[i], bingo(g.marks[i]), missing(g.marks[i]));
    let cells = g.cards[i]
        .iter()
        .enumerate()
        .map(|(k, f)| {
            let face = &g.faces[*f as usize];
            let mut c = Cell::face(face).label(face.name.clone());
            c.marked = marks & (1 << k) != 0;
            c.hot = (line | near) & (1 << k) != 0;
            c
        })
        .collect();
    Section::new("carton", "Tu cartón", SIDE, cells)
}

fn phones(g: Res<Bingo>, party: Res<Party>, session: Res<Session>, seats: Res<Seats>, mut views: ResMut<PhoneViews>) {
    for i in (0..session.len()).filter(|i| seats.0[*i].online()) {
        let view = |title: &str, text: String, stats: Vec<String>, sections| PhoneView::Party { title: title.into(), text, stats, sections, action: None };
        views.0[i] = Some(if g.step == Step::Choose {
            let sections = g
                .offer
                .iter()
                .enumerate()
                .map(|(k, card)| {
                    let owner = g.chosen.iter().position(|c| *c == Some(k));
                    let cells = card
                        .iter()
                        .map(|f| {
                            let mut c = Cell::face(&g.faces[*f as usize]).key(k).off(owner.is_some_and(|o| o != i));
                            c.picked = owner == Some(i);
                            c
                        })
                        .collect();
                    let title = match owner {
                        Some(o) if o == i => format!("Cartón {} · ¡El tuyo!", k + 1),
                        Some(o) => format!("Cartón {} · de {}", k + 1, session.name(o)),
                        None => format!("Cartón {}", k + 1),
                    };
                    Section::new("carton mini", title, SIDE, cells)
                })
                .collect();
            view("Elige tu cartón", "Toca el que más te guste".into(), vec![], sections)
        } else if g.cards.is_empty() {
            view("El bingo", "¡Cuatro caras en línea y cantas!".into(), vec![], vec![])
        } else {
            let near = missing(g.marks[i]) != 0;
            let title = if bingo(g.marks[i]) != 0 { "¡¡BINGO!!" } else if near { "¡A 1 del bingo!" } else { "El bingo" };
            let stats = vec![format!("Bola {} de {}", g.drawn, g.balls.len()), format!("{} marcadas", g.marks[i].count_ones())];
            view(title, party.line().unwrap_or("Da vueltas el bombo…".into()), stats, vec![section(&g, i)])
        });
    }
}

pub fn plugin(app: &mut App) {
    app.init_resource::<Bingo>();
    install(app, Mode::Bingo, setup, play, (alive, hud, phones).chain());
}

#[cfg(test)]
impl Bingo {
    /// Partida a punto de acabar, para las capturas.
    pub fn nearly(&mut self) {
        self.deal();
        for i in 0..self.cards.len() {
            self.marks[i] = 0b0000_0100_1010_0111 >> (i % 3);
        }
        self.drawn = 12;
        self.go(Step::Spin);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thirty_six_unique_faces_and_four_by_four_cards() {
        let players: Vec<AvatarSpec> = spec::presets()[..8].to_vec();
        let g = Bingo::new(&players);
        assert_eq!(g.faces.len(), 36);
        let mut looks: Vec<_> = g.faces.iter().map(AvatarSpec::look_key).collect();
        looks.sort();
        looks.dedup();
        assert_eq!(looks.len(), 36, "hay caras repetidas");
        assert!(players.iter().all(|p| g.faces.contains(p)), "salen las caras de la mesa");
        assert_eq!((g.offer.len(), Bingo::new(&players[..2]).offer.len()), (10, 6));
        for c in &g.offer {
            let mut u = c.to_vec();
            u.sort();
            u.dedup();
            assert_eq!(u.len(), 16);
        }
    }

    #[test]
    fn minigame_balls_never_come_first_nor_together() {
        let mut rng = rand::rng();
        for _ in 0..400 {
            let b = bag(&mut rng);
            assert_eq!(b.len(), 46);
            assert_eq!(b.iter().filter(|x| **x == Ball::Minigame).count(), 10);
            assert_ne!(b[0], Ball::Minigame);
            assert!(b.windows(2).all(|w| w != [Ball::Minigame, Ball::Minigame]));
            let mut faces: Vec<u8> = b.iter().filter_map(|x| if let Ball::Face(f) = x { Some(*f) } else { None }).collect();
            faces.sort();
            assert_eq!(faces, (0..36).collect::<Vec<u8>>());
        }
    }

    #[test]
    fn rows_columns_and_diagonals_win() {
        assert_eq!(lines().count(), 10);
        let of = |cells: [usize; 4]| cells.iter().fold(0u16, |m, k| m | 1 << k);
        for win in [[4, 5, 6, 7], [2, 6, 10, 14], [0, 5, 10, 15], [3, 6, 9, 12]] {
            assert_eq!(bingo(of(win)), of(win));
            // Con tres falta justo la que se quita.
            assert_eq!(missing(of(win) & !(1 << win[2])), 1 << win[2]);
        }
        assert_eq!(bingo(of([0, 1, 2, 4])), 0);
        assert_eq!(missing(0), 0);
    }

    #[test]
    fn simultaneous_lines_share_the_win() {
        let mut g = Bingo::new(&spec::presets()[..3]);
        g.cards = vec![std::array::from_fn(|i| i as u8), std::array::from_fn(|i| 15 - i as u8), std::array::from_fn(|i| i as u8 + 18)];
        g.marks = vec![0b0111, 0b0111 << 13, 0];
        // La casilla 3 del primero y la 12 del segundo llevan la misma cara.
        let hit = g.stamp(3);
        assert_eq!(hit, [0, 1]);
        assert_eq!(g.winners(), [0, 1]);
        let f = g.finale();
        assert_eq!((f.order(), f.winners()), (vec![0, 1, 2], 2));
        assert_eq!(f.places, [1, 1, 3]);
    }

    #[test]
    fn everyone_with_the_face_gets_it_and_the_bot_picks_the_winning_one() {
        let a: Card = std::array::from_fn(|i| i as u8);
        let b: Card = std::array::from_fn(|i| i as u8 + 10);
        assert_eq!(best(&[a, b], &[0b0111, 0], 0), 3);
        // Entre dos iguales de buenas, la que no regala el bingo a otro.
        let mut m = 0;
        assert!(mark(&a, &mut m, 5) && !mark(&a, &mut m, 5) && !mark(&a, &mut m, 30));
        assert_eq!(m, 1 << 5);
    }

    #[test]
    fn cards_are_never_shared_and_nobody_goes_without() {
        let mut g = Bingo::new(&spec::presets()[..4]);
        assert!(g.take(0, 2) && !g.take(1, 2) && g.take(0, 4) && g.take(1, 2) && !g.take(3, 99));
        g.deal();
        assert_eq!(g.cards.len(), 4);
        let mut used: Vec<_> = g.chosen.iter().flatten().collect();
        used.sort();
        used.dedup();
        assert_eq!(used.len(), 4);
    }

    #[test]
    fn ties_are_settled_with_a_die() {
        let mut rolls = [4, 4, 2, 6, 3, 1].into_iter();
        assert_eq!(roll_off(&[1, 3, 5], || rolls.next().unwrap()), (1, vec![6, 3, 1]));
    }
}
