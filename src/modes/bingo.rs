//! El bingo: 36 caras, cartones de 4 × 4 y un bombo con sorpresas. Las bolas de minijuego dan
//! a quien gane una cara a elegir, que también se les marca a los demás que la tengan.

mod cards;
mod drum;
mod stage;

use std::f32::consts::PI;

use bevy::light::NotShadowCaster;
use bevy::prelude::*;
use rand::Rng;
use rand::seq::SliceRandom;

use super::*;
use crate::input::Pick;
use crate::minigames::Actor;
use crate::minigames::decor::beam;
use crate::network::{PhoneView, PhoneViews, Section};
use crate::sky::{Look, Mood};
use cards::{Mug, sparks};
use drum::{Cage, Drawn, REVEAL};
pub use stage::miniature;

pub const FACES: usize = 36;
const MINIGAMES: usize = 10;
const SIDE: usize = 4;
const CELLS: usize = SIDE * SIDE;
/// Lo que se espera a que cada cual elija su cartón.
const CHOOSE: f32 = 25.0;
/// Lo que da vueltas el bombo, y cuándo se llama a la bola que va a salir.
const SPIN: f32 = 2.35;
const CALL: f32 = 1.55;
/// Vuelo de entrada por el plató.
const OPENING: f32 = 5.4;
/// Cuándo salta quien ha cantado a la escalinata, y lo que dura la fiesta.
const GLORY_AT: f32 = 1.75;
const PARTY: f32 = 8.6;
/// Cartel de arriba: más bajo que el de los otros modos, para que los cartones ganen sitio.
const RIBBON: (f32, f32, f32, f32) = (270.0, 8.0, 740.0, 98.0);
/// Letras que caben en su segunda línea a 20 puntos, con el retrato puesto.
const LINE: usize = 56;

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
    /// A alguien le falta una: un respiro para verlo.
    Warn,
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
    warned: Vec<bool>,
    /// A quién le ha tocado la última cara, y quién la ha elegido si venía de un minijuego.
    hit: Vec<usize>,
    by: Option<usize>,
    /// Tiempo desde que la bola que se está enseñando salió del bombo.
    hero: f32,
    /// Los cartones están recién repartidos: bajan del telar.
    dealt: bool,
    /// Caras y cabeceras ya listas para el plató.
    mugs: Vec<Mug>,
    plates: Vec<Handle<StandardMaterial>>,
}

impl Bingo {
    fn new(players: &[AvatarSpec], mut rng: impl Rng) -> Self {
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
        (0..self.cards.len()).filter(|i| mark(&self.cards[*i], &mut self.marks[*i], face)).collect()
    }

    /// Las casillas que ya se ven selladas: la última espera a que caiga su sello.
    fn seen(&self, i: usize) -> u16 {
        let marks = self.marks.get(i).copied().unwrap_or(0);
        let falling = self.step == Step::Show && self.hero < REVEAL + 1.5 && self.hit.contains(&i);
        match self.ball() {
            Some(Ball::Face(f)) if falling => marks & !self.cards[i].iter().position(|x| *x == f).map_or(0, |k| 1 << k),
            _ => marks,
        }
    }

    /// Le falta una y todavía no ha cantado.
    fn eager(&self, i: usize) -> bool {
        self.marks.get(i).is_some_and(|m| bingo(*m) == 0 && missing(*m) != 0)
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
        self.dealt = true;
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

fn setup(mut s: Stage, mut g: ResMut<Bingo>, mut cage: ResMut<Cage>, mut photos: Photos, mut mood: ResMut<Mood>) {
    if std::mem::take(&mut s.party.fresh) {
        let players: Vec<AvatarSpec> = s.session.players.iter().map(|p| p.spec.clone()).collect();
        *g = Bingo::new(&players, s.party.dice());
    }
    let g = &mut *g;
    mood.cut(stage::FIESTA);
    let root = s.root();
    let n = s.n();
    // Las caras y las cabeceras se preparan una vez y sirven para toda la partida.
    if g.mugs.is_empty() {
        // Los retratos se hacen al entrar.
        s.kit.backstage(g.faces.iter().cloned());
        g.mugs = g.faces.iter().map(|f| cards::mug(&mut s.kit, photos.mug(f))).collect();
    }
    g.plates = (0..n).map(|i| cards::plate(&mut s.kit, i, &s.session.players[i].spec.name, PLAYER_COLORS[i])).collect();
    let kit = &mut s.kit;
    cage.fill(g.drawn..g.balls.len());
    let mut kids = stage::set(kit);
    kids.extend(stage::desks(kit, n));
    kids.extend(drum::build(kit, &cage, &g.mugs, &g.balls));
    let fresh = std::mem::take(&mut g.dealt);
    kids.extend(cards::build(kit, g, n, fresh, false));
    // El carril, con las últimas que han salido. La de minijuego que se acaba de jugar, no: aún
    // tiene que decidirse qué cara es.
    let done = if g.step == Step::Prize { g.drawn.saturating_sub(1) } else { g.drawn };
    for d in done.saturating_sub(drum::RACK)..done {
        let at = Transform::from_translation(drum::rack(done - 1 - d)).with_scale(Vec3::splat(drum::BALL));
        let e = drum::ball(kit, &g.mugs, g.balls[d], at);
        kit.commands.entity(e).insert(Drawn(d));
        kids.push(e);
    }
    kit.adopt(root, &kids);
    for i in 0..n {
        let scale = s.session.players[i].spec.scale();
        s.player(root, i, Transform::from_translation(stage::seat(i, n, scale)), Anim::Idle);
    }
    let (eye, look, fov) = stage::WIDE;
    s.rig.speed = 3.0;
    if g.step == Step::Intro {
        s.rig.fly(stage::premiere(), OPENING);
    } else {
        s.rig.cut_to(eye, look, fov);
    }
    s.rig.drift(0.012, 0.0);
}

fn play(mut s: Stage, mut g: ResMut<Bingo>, mut picks: MessageReader<Pick>) {
    let dt = s.time.delta_secs();
    let g = &mut *g;
    g.t += dt;
    g.hero += dt;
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
            "Marca la cara que quiera, y también a quien la tenga".to_string()
        } else {
            let list: Vec<String> = tied.iter().zip(&rolls).map(|(i, r)| format!("{} saca {r}", s.name(*i))).collect();
            let all = format!("Desempate a dado: {}", list.join(", "));
            if all.chars().count() <= LINE { all } else { format!("Gana el desempate a dado con un {}", rolls.iter().max().unwrap_or(&6)) }
        };
        let title = format!("¡Elige {}!", s.name(who));
        s.say(Some(who), title, text, tint(who), 9.0);
        s.sound(Sfx::Good);
        s.buzz(who, Haptic::Turn);
        return;
    }
    match g.step {
        Step::Intro => {
            if first {
                s.say(None, "¡Bingo!", "Cuatro caras en línea y cantas. Con la bola dorada, ¡minijuego!", hex(0xd6249a), OPENING);
            }
            if g.t > 5.8 {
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
                s.sound(Sfx::Dice);
                s.hush();
            }
            // Con alguien a falta de una, el bombo gira al compás de un corazón.
            let beat = |t: f32| (t / 0.46) as u32;
            if (0..n).any(|i| g.eager(i)) && beat(g.t) != beat(g.t - dt) {
                s.sound(Sfx::Heart);
            }
            if g.t > SPIN {
                g.drawn += 1;
                g.by = None;
                g.hero = 0.0;
                g.go(Step::Show);
                bring(&mut s, g);
                s.sound(Sfx::Whoosh);
            }
        }
        Step::Show => {
            let Some(ball) = g.ball() else { return };
            let past = |at: f32| g.hero - dt < at && g.hero >= at;
            // Redoble mientras la bola tiembla en la copa.
            if (0..5).any(|k| past(0.55 + 0.12 * k as f32)) {
                s.sound(Sfx::Tick);
            }
            if past(1.14) {
                s.sound(Sfx::Whoosh);
            }
            if past(REVEAL) {
                match ball {
                    Ball::Minigame => {
                        g.hit.clear();
                        s.say(None, "¡Bola de minijuego!", "Quien gane marca la cara que quiera", PINK, 3.0);
                        s.sound(Sfx::Go);
                        s.sound(Sfx::Bell);
                        s.rig.shake = 0.25;
                        for x in [-1.0f32, 1.0] {
                            burst(&mut s, Vec3::new(x * 2.6, 1.2, 4.2), 26);
                        }
                    }
                    Ball::Face(f) => {
                        g.hit = g.stamp(f);
                        stamped(&mut s, g, f);
                    }
                }
            }
            if g.hero > REVEAL + if ball == Ball::Minigame { 2.1 } else { 3.0 } {
                if ball == Ball::Minigame {
                    g.go(Step::Launch);
                } else {
                    after_mark(&mut s, g);
                }
            }
        }
        Step::Warn => {
            if g.t > 2.5 {
                g.go(Step::Spin);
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
                s.ask(Ask::new(who, "Marca una cara", "Se marca a quien la tenga", cells, bot).look("carton papel", SIDE));
                g.go(Step::Mark);
            }
        }
        Step::Mark => {
            if let Some(k) = s.answer() {
                // La cara elegida entra como una bola más, ya desde el salto.
                g.by = Some(g.winner);
                let at = g.drawn.max(1) - 1;
                g.drawn = at + 1;
                g.balls[at] = Ball::Face(g.cards[g.winner][k]);
                g.go(Step::Show);
                (g.t, g.hero) = (1.12, 1.12);
                bring(&mut s, g);
                s.sound(Sfx::Whoosh);
            }
        }
        Step::Won => {
            let past = |at: f32| g.t - dt < at && g.t >= at;
            let won = g.winners();
            if past(0.3) {
                s.sound(Sfx::Fanfare);
            }
            if past(GLORY_AT) {
                let (eye, look, fov) = stage::GLORY;
                s.rig.speed = 1.5;
                s.rig.aim(eye, look, fov);
                s.rig.drift(0.03, 0.04);
                s.sound(Sfx::Whoosh);
            }
            // Cañonazos de confeti a los dos lados de la escalinata, y lluvia al final.
            for (k, at) in [0.35f32, 2.7, 3.6, 4.6, 5.8].into_iter().enumerate() {
                if past(at) {
                    let x = if k == 0 { 2.7 } else { 3.6 - 0.5 * (k % 2) as f32 };
                    for side in [-1.0f32, 1.0] {
                        burst(&mut s, Vec3::new(side * x, 1.1, 3.0 - 0.4 * k as f32), 34);
                    }
                    s.sound(Sfx::Burst);
                    if k > 0 {
                        won.iter().for_each(|i| s.buzz(*i, Haptic::Good));
                    }
                }
            }
            if past(2.5) {
                s.rig.shake = 0.3;
                let bits = crate::podium::confetti(&mut s.kit, Vec3::new(0.0, 2.0, 2.0), 90, true);
                bits.into_iter().for_each(|e| { s.kit.commands.entity(e).insert((SceneRoot, DespawnOnExit(Screen::Party))); });
            }
            if g.t > PARTY {
                let f = g.finale();
                s.finish(f);
            }
        }
    }
}

/// La bola que acaba de salir entra en escena.
fn bring(s: &mut Stage, g: &Bingo) {
    let (Some(ball), at) = (g.ball(), g.drawn - 1) else { return };
    let e = drum::ball(&mut s.kit, &g.mugs, ball, drum::hero(g.hero));
    s.kit.commands.entity(e).insert((Drawn(at), SceneRoot, DespawnOnExit(Screen::Party)));
}

fn burst(s: &mut Stage, at: Vec3, n: usize) {
    let bits = crate::podium::confetti(&mut s.kit, at, n, false);
    bits.into_iter().for_each(|e| { s.kit.commands.entity(e).insert((SceneRoot, DespawnOnExit(Screen::Party))); });
}

/// Ha salido (o se ha elegido) una cara: cartel, sonido y móviles.
fn stamped(s: &mut Stage, g: &Bingo, face: u8) {
    let hit = &g.hit;
    let name = &g.faces[face as usize].name;
    let list: Vec<String> = hit.iter().map(|i| s.name(*i)).collect();
    let text = match list.len() {
        0 => "Nadie la tenía. ¡Qué pena!".to_string(),
        1 => format!("La tiene {}", list[0]),
        k if k == s.n() => "¡La tenéis todos!".into(),
        _ => tell("La tienen ", &list, ""),
    };
    s.say(g.by, format!("¡{name}!"), text, if hit.is_empty() { GREY } else { INK_GREEN }, 2.9);
    s.sound(if hit.is_empty() { Sfx::Pop } else { Sfx::Good });
    sparks(&mut s.kit, g, face);
    hit.iter().for_each(|i| s.buzz(*i, Haptic::Good));
}

/// «Ana, Luis y Eva».
fn and(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [one] => one.clone(),
        [most @ .., last] => format!("{} y {last}", most.join(", ")),
    }
}

/// Los nombres, si caben en el cartel con letra de 20; si no, cuántos son.
fn tell(before: &str, names: &[String], after: &str) -> String {
    let all = format!("{before}{}{after}", and(names));
    if all.chars().count() <= LINE { all } else { format!("{before}{} jugadores{after}", names.len()) }
}

/// Tras marcar: bingo, aviso de quien está a una o siguiente bola.
fn after_mark(s: &mut Stage, g: &mut Bingo) {
    let won = g.winners();
    if !won.is_empty() || g.drawn >= g.balls.len() {
        let names: Vec<String> = won.iter().map(|i| s.name(*i)).collect();
        s.say(won.first().copied().filter(|_| won.len() == 1), "¡¡BINGO!!", if won.len() == 1 { format!("{} canta en la bola {}", names[0], g.drawn) } else { tell("¡Victoria compartida: ", &names, "!") }, GOLD, PARTY + 1.0);
        won.iter().for_each(|i| s.buzz(*i, Haptic::Volcano));
        g.hit = won;
        g.go(Step::Won);
        return;
    }
    let fresh: Vec<usize> = (0..s.n()).filter(|i| missing(g.marks[*i]) != 0 && !g.warned[*i]).collect();
    if let Some(i) = fresh.first() {
        fresh.iter().for_each(|i| g.warned[*i] = true);
        let names: Vec<String> = fresh.iter().map(|i| s.name(*i)).collect();
        s.say(Some(*i), "¡A 1 DEL BINGO!", tell("", &names, if names.len() == 1 { " ya tiene tres en línea" } else { " ya tienen tres en línea" }), CORAL, 2.6);
        fresh.iter().for_each(|i| s.buzz(*i, Haptic::Turn));
        s.sound(Sfx::Bell);
        g.go(Step::Warn);
        return;
    }
    g.go(Step::Spin);
}

/// Los concursantes: miran al bombo mientras gira y a la bola cuando sale, lo celebran cuando
/// les toca y, si cantan, saltan a la escalinata.
fn crew(time: Res<Time>, g: Res<Bingo>, mut commands: Commands, mut actors: Query<(Entity, &Actor, &mut AvatarAnim, &mut Transform, Option<&Fly>, Has<Champion>)>) {
    let dt = time.delta_secs();
    let won = if g.step == Step::Won { g.winners() } else { vec![] };
    for (e, a, mut anim, mut at, fly, champion) in &mut actors {
        let place = won.iter().position(|w| *w == a.0);
        if let Some(k) = place.filter(|_| !champion && g.t > GLORY_AT) {
            let to = stage::glory(k, won.len());
            commands.entity(e).insert((Champion, Fly::new(*at, to, 0.95, 1.5).after(0.12 * k as f32)));
            continue;
        }
        if fly.is_some() {
            continue;
        }
        let hit = g.hit.contains(&a.0);
        let eager = g.eager(a.0);
        let side = if a.0.is_multiple_of(2) { 1.0f32 } else { -1.0 };
        // Hacia dónde se vuelve: al bombo, a la bola grande o al frente.
        let (yaw, pose) = match g.step {
            Step::Won if place.is_some() => (if champion { 0.0 } else { 0.1 }, Anim::Party),
            Step::Won if a.0 % 3 == 2 && g.t < 3.0 => (0.35, Anim::Drat),
            Step::Won => (0.75, Anim::Applaud),
            Step::Spin if eager => (0.95, Anim::Nervous),
            Step::Spin => (1.2, [Anim::Glance(0), Anim::Think, Anim::Nervous][(a.0 + g.drawn) % 3]),
            Step::Show if g.hero < REVEAL => (0.85, if eager { Anim::Nervous } else { Anim::Glance(0) }),
            Step::Show if matches!(g.ball(), Some(Ball::Minigame)) => (0.5, Anim::Fist),
            Step::Show if hit && g.hero > REVEAL + 0.35 => (0.2, Anim::Fist),
            // Con una pendiente y no ha sido: duele.
            Step::Show if !hit && eager && g.hero > REVEAL + 0.25 => (0.3, Anim::Drat),
            Step::Show => (0.6, Anim::Idle),
            Step::Warn if g.eager(a.0) => (0.15, Anim::Nervous),
            Step::Warn => (0.7, Anim::Applaud),
            Step::Prize if a.0 == g.winner => (0.2, Anim::Fist),
            Step::Prize => (0.5, Anim::Applaud),
            Step::Intro => (0.1, if a.0 % 2 == 0 { Anim::Applaud } else { Anim::Wave }),
            Step::Choose | Step::Mark => (0.3, Anim::Think),
            Step::Launch => (0.3, Anim::Fist),
        };
        if champion {
            anim.play(pose);
            continue;
        }
        at.rotation = at.rotation.slerp(Quat::from_rotation_y(side * yaw), 1.0 - (-6.0 * dt).exp());
        anim.play(pose);
    }
}

/// Ya ha saltado a la escalinata.
#[derive(Component)]
struct Champion;

/// El cartel de arriba, en una franja más estrecha.
pub fn ribbon(commands: &mut Commands, x: &Notice, face: Option<(usize, Handle<Image>)>, fresh: bool) -> Entity {
    let (left, top, w, h) = RIBBON;
    canvas(commands, 13, |p| {
        let mut frame = p.spawn((
            Node { border: UiRect::left(px(8.0)), border_radius: BorderRadius::all(px(24.0)), ..at(left, top, w, h) },
            BackgroundColor(alpha(Color::WHITE, 0.97)),
            BorderColor::all(x.color),
            soft_shadow(0.45),
        ));
        if fresh {
            frame.insert(Spring::from(0.5));
        }
        frame.with_children(|p| {
            let from = if let Some((i, face)) = face {
                p.spawn(centered(at(8.0, 5.0, 88.0, 88.0))).with_children(|p| portrait(p, 80.0, PLAYER_COLORS[i], face));
                108.0
            } else {
                26.0
            };
            let room = w - from - 26.0;
            // La letra mengua lo justo para que cada texto quepa en su línea.
            let fit = |text: &str, wide: f32, most: f32| (room / (text.chars().count().max(1) as f32 * wide)).min(most);
            p.spawn(Node { align_items: AlignItems::Center, ..at(from, 5.0, room, 50.0) })
                .with_children(|p| stroked(p, &x.title, Stroke::title(fit(&x.title, 0.62, 40.0), darken(x.color, 0.18))));
            p.spawn(Node { align_items: AlignItems::Center, ..at(from + 2.0, 53.0, room, 36.0) })
                .with_children(|p| label(p, x.text.clone(), fit(&x.text, 0.535, 25.0), INK));
        });
    })
}

const INK_GREEN: Color = hex(0x17a566);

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
        p.spawn((Node { border: UiRect::all(px(4.0)), border_radius: BorderRadius::all(px(18.0)), ..at(x, 82.0 + row as f32 * (h + 10.0), w, h) }, BackgroundColor(hex(0xfff6e2)), BorderColor::all(c), soft_shadow(if owner.is_some() { 0.75 } else { 0.4 }))).with_children(|p| {
            p.spawn((Node { border_radius: BorderRadius::top(px(13.0)), ..centered(at(0.0, 0.0, w - 8.0, 36.0)) }, BackgroundColor(c))).with_children(|p| {
                label(p, owner.map_or(format!("Cartón {}", k + 1), |i| session.name(i).to_string()), 21.0, Color::WHITE);
            });
            for (j, f) in g.offer[k].iter().enumerate() {
                let face = photos.mug(&g.faces[*f as usize]);
                let tone = if (j + j / SIDE).is_multiple_of(2) { hex(0xffe3b4) } else { hex(0xd5ecf4) };
                p.spawn((Node { border: UiRect::all(px(1.5)), border_radius: BorderRadius::all(px(9.0)), ..at(7.0 + (j % SIDE) as f32 * 51.5, 42.0 + (j / SIDE) as f32 * 52.5, 49.5, 49.5) }, BackgroundColor(tone), BorderColor::all(hex(0xd3a868)), ImageNode::new(face)));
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
            c.hot = (if line != 0 { line } else { near }) & (1 << k) != 0;
            c
        })
        .collect();
    Section::new("carton papel", "Tu cartón", SIDE, cells)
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
                    Section::new("carton papel mini", title, SIDE, cells)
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
    app.init_resource::<Bingo>().init_resource::<Cage>();
    crate::rehearsal::prop::<Bingo>(app);
    crate::rehearsal::prop::<Cage>(app);
    install(app, Mode::Bingo, setup, play, (stage::animate, stage::drawn, cards::animate, crew, hud, phones).chain());
}

#[cfg(test)]
impl Bingo {
    /// Deja la partida en un momento concreto, para las capturas: `bola`, `una`, `bingo`,
    /// `empate`, `minijuego` o `marcar`.
    pub fn rehearse(&mut self, scene: &str) {
        self.deal();
        self.dealt = false;
        // Bolas de verdad hasta que a alguien le falte una, sin que nadie cante.
        let near = |g: &Self| g.marks.iter().any(|m| missing(*m) != 0);
        while self.drawn < 14 || !near(self) {
            if let Ball::Face(f) = self.balls[self.drawn] {
                let before = self.marks.clone();
                self.stamp(f);
                if !self.winners().is_empty() || scene == "una" && near(self) {
                    if scene == "una" && self.winners().is_empty() {
                        // Justo la siguiente deja a alguien a falta de una.
                        self.marks = before;
                        break;
                    }
                    self.marks = before;
                    let last = self.balls.len() - 1;
                    self.balls.swap(self.drawn, rand::random_range(self.drawn + 1..=last));
                    continue;
                }
            }
            self.drawn += 1;
        }
        self.warned = self.marks.iter().map(|m| scene != "una" && missing(*m) != 0).collect();
        let who = (0..self.marks.len()).find(|i| missing(self.marks[*i]) != 0).unwrap_or(0);
        let next = |g: &mut Self, b: Ball| {
            if let Some(k) = g.balls.iter().skip(g.drawn).position(|x| *x == b) {
                let at = g.drawn;
                g.balls.swap(at, at + k);
            }
        };
        match scene {
            "bingo" | "empate" => {
                let k = missing(self.marks[who]).trailing_zeros() as usize;
                let face = self.cards[who][k];
                if scene == "empate" {
                    let other = (who + 1) % self.cards.len();
                    self.cards[other] = std::array::from_fn(|i| self.cards[who][i / 4 * 4 + 3 - i % 4]);
                    self.marks[other] = (0..CELLS).filter(|i| self.marks[who] & (1 << (i / 4 * 4 + 3 - i % 4)) != 0).fold(0, |a, i| a | 1 << i);
                }
                next(self, Ball::Face(face));
            }
            "minijuego" => next(self, Ball::Minigame),
            "bola" => {
                // Una cara que tenga alguien y con la que nadie cante todavía.
                let good = self.balls[self.drawn..].iter().copied().find(|b| {
                    let mut marks = self.marks.clone();
                    let Ball::Face(f) = *b else { return false };
                    let hits = (0..marks.len()).filter(|i| mark(&self.cards[*i], &mut marks[*i], f)).count();
                    hits > 0 && marks.iter().all(|m| bingo(*m) == 0)
                });
                if let Some(b) = good {
                    next(self, b);
                }
            }
            "marcar" => {
                next(self, Ball::Minigame);
                self.drawn += 1;
                self.winner = 0;
                self.go(Step::Prize);
                return;
            }
            _ => {}
        }
        self.go(Step::Spin);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thirty_six_unique_faces_and_four_by_four_cards() {
        let players: Vec<AvatarSpec> = spec::presets()[..8].to_vec();
        let g = Bingo::new(&players, rand::rng());
        assert_eq!(g.faces.len(), 36);
        let mut looks: Vec<_> = g.faces.iter().map(AvatarSpec::look_key).collect();
        looks.sort();
        looks.dedup();
        assert_eq!(looks.len(), 36, "hay caras repetidas");
        assert!(players.iter().all(|p| g.faces.contains(p)), "salen las caras de la mesa");
        assert_eq!((g.offer.len(), Bingo::new(&players[..2], rand::rng()).offer.len()), (10, 6));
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
    fn names_are_listed_as_people_say_them() {
        let of = |n: usize| and(&["Ana", "Luis", "Eva"].map(String::from)[..n]);
        assert_eq!([of(0), of(1), of(2), of(3)], ["", "Ana", "Ana y Luis", "Ana, Luis y Eva"]);
    }

    #[test]
    fn long_lists_become_a_number() {
        let of = |n: usize| tell("La tienen ", &vec!["Rey Gazpacho".to_string(); n], "");
        assert_eq!(of(2), "La tienen Rey Gazpacho y Rey Gazpacho");
        assert_eq!(of(6), "La tienen 6 jugadores");
        assert!((2..=8).all(|n| of(n).chars().count() <= LINE));
        // Esas letras caben de verdad a 20 puntos.
        assert!((RIBBON.2 - 108.0 - 26.0) / (LINE as f32 * 0.535) >= 20.0);
    }

    #[test]
    fn a_falling_stamp_does_not_give_the_news_away() {
        let mut g = Bingo { cards: vec![std::array::from_fn(|k| k as u8)], marks: vec![0b0111], balls: vec![Ball::Face(2)], drawn: 1, hit: vec![0], step: Step::Show, hero: REVEAL, ..default() };
        assert_eq!(g.seen(0), 0b0011);
        g.hero = REVEAL + 2.0;
        assert_eq!(g.seen(0), 0b0111);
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
        let mut g = Bingo::new(&spec::presets()[..3], rand::rng());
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
        let mut g = Bingo::new(&spec::presets()[..4], rand::rng());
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
