//! Desempate de los dados de premio: quienes empatan en el minijuego de la ronda se los
//! juegan a una tirada, a la vez y en una tarima frente a la isla. Las reglas (`Playoff`) van
//! aparte de la escena, que está más abajo.

use std::cmp::Reverse;

use bevy::prelude::*;

use super::rules::Medal;
use super::{Board, Phase, SPIN, bounce, medal_die};
use crate::audio::{Sfx, sfx};
use crate::avatar::{Anim, AvatarAnim};
use crate::geo::*;
use crate::kit::Kit;
use crate::minigames::{Outcome, accent};
use crate::network::{Buzz, Haptic, PhoneView};
use crate::props;
use crate::state::*;
use crate::textures::Tex;
use crate::ui::canvas;
use crate::ui::nav::Spring;
use crate::ui::scenery::{MainCamera, SceneRoot};
use crate::ui::widgets::*;
use crate::ui::world::{WorldLabel, tag};

// ---------- Reglas ----------

/// Puestos de un minijuego y lo que ha sacado cada empatado al desempatar.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Contest {
    /// Puesto de cada uno contando cuántos hay por delante: tras dos primeros, un tercero.
    ranks: Vec<usize>,
    /// Sus tiradas, una por vuelta.
    rolls: Vec<Vec<u8>>,
}

/// Empatados que se reparten unos puestos seguidos, del `place` en adelante.
#[derive(Clone, Debug, PartialEq)]
pub struct Tie {
    pub place: usize,
    pub players: Vec<usize>,
}

impl Tie {
    /// Dados de premio que se juegan, del mejor al peor. Si son menos que empatados, alguien
    /// se queda sin nada.
    pub fn prizes(&self) -> Vec<Medal> {
        (self.place..self.place + self.players.len()).map(Medal::for_place).filter(|m| *m != Medal::None).collect()
    }
}

impl Contest {
    pub fn new(places: &[usize]) -> Self {
        let ranks = places.iter().map(|p| 1 + places.iter().filter(|q| *q < p).count()).collect();
        Self { ranks, rolls: vec![vec![]; places.len()] }
    }

    /// Cuanto menor, mejor: primero el puesto y después las tiradas, de la primera a la última.
    fn key(&self, i: usize) -> (usize, Vec<Reverse<u8>>) {
        (self.ranks[i], self.rolls[i].iter().map(|r| Reverse(*r)).collect())
    }

    /// Puesto que ocupa ahora mismo, y con cuántos lo comparte, él incluido.
    fn position(&self, i: usize) -> (usize, usize) {
        let mine = self.key(i);
        let keys: Vec<_> = (0..self.ranks.len()).map(|j| self.key(j)).collect();
        (1 + keys.iter().filter(|k| **k < mine).count(), keys.iter().filter(|k| **k == mine).count())
    }

    /// Los que siguen igualados con algún dado de premio en juego, de mejor a peor puesto.
    pub fn ties(&self) -> Vec<Tie> {
        let mut ties: Vec<Tie> = Vec::new();
        for i in 0..self.ranks.len() {
            let (place, n) = self.position(i);
            if n < 2 || Medal::for_place(place) == Medal::None {
                continue;
            }
            match ties.iter_mut().find(|t| t.place == place) {
                Some(t) => t.players.push(i),
                None => ties.push(Tie { place, players: vec![i] }),
            }
        }
        ties.sort_by_key(|t| t.place);
        ties
    }

    /// Una vuelta del desempate: cada uno de los que tiran, con lo que ha sacado.
    pub fn throw(&mut self, rolls: &[(usize, u8)]) {
        rolls.iter().for_each(|(i, r)| self.rolls[*i].push(*r));
    }

    /// Dado de premio de cada uno; `None` si todavía se lo juega.
    pub fn prizes(&self) -> Vec<Option<Medal>> {
        (0..self.ranks.len())
            .map(|i| {
                let (place, n) = self.position(i);
                // Sin dado en juego da igual que sigan igualados: ninguno se lleva nada.
                let prize = Medal::for_place(place);
                (n == 1 || prize == Medal::None).then_some(prize)
            })
            .collect()
    }

    /// Orden de turno: manda el desempate y, si no lo ha habido, el orden que ya llevaban.
    pub fn order(&self, previous: &[usize]) -> Vec<usize> {
        let mut v = previous.to_vec();
        v.sort_by_key(|i| self.key(*i));
        v
    }
}

/// Dado de premio que se lleva cada uno por su puesto, o `None` si tiene que desempatar.
pub fn prizes(outcomes: &[Outcome]) -> Vec<Option<Medal>> {
    Contest::new(&outcomes.iter().map(|o| o.place).collect::<Vec<_>>()).prizes()
}

/// «Ana», «Ana y Leo», «Ana, Leo y Eva».
fn list(words: &[&str]) -> String {
    match words {
        [] => String::new(),
        [one] => one.to_string(),
        [first @ .., last] => format!("{} y {last}", first.join(", ")),
    }
}

/// «Segundo puesto: Ana, Leo y Eva por», y detrás van los dados.
fn row(t: &Tie, name: &dyn Fn(usize) -> String) -> String {
    let names: Vec<String> = t.players.iter().map(|i| name(*i)).collect();
    let who = if names.len() > 3 { format!("{} empatados", names.len()) } else { list(&names.iter().map(String::as_str).collect::<Vec<_>>()) };
    format!("{}: {who} por", ["Primer puesto", "Segundo puesto", "Tercer puesto"][t.place.clamp(1, 3) - 1])
}

/// «el dado de bronce», «los dados de oro y plata».
fn stakes(t: &Tie) -> String {
    let names: Vec<&str> = t.prizes().into_iter().map(Medal::metal).collect();
    format!("{} de {}", if names.len() == 1 { "el dado" } else { "los dados" }, list(&names))
}

// ---------- Ritmo ----------

/// Lo que se ve la tarima antes de que nadie tire, y lo que se espera a una persona.
const READY: f32 = 1.1;
const LIMIT: f32 = 6.0;
/// Lo que se lo piensa la CPU.
const BOT: (f32, f32) = (0.2, 0.8);
/// Números quietos, vuelta a empezar tras un reempate y reparto final.
const SHOW: f32 = 0.85;
const AGAIN: f32 = 1.3;
const AWARD: f32 = 2.4;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Beat {
    #[default]
    Roll,
    Show,
    Award,
}

/// Desempate en marcha.
#[derive(Clone, Debug, Default)]
pub struct Playoff {
    pub contest: Contest,
    /// Los grupos tal y como empezaron: son los que se ven en la tarima.
    pub groups: Vec<Tie>,
    /// Quiénes tiran en esta vuelta.
    throwing: Vec<usize>,
    dice: Vec<Option<u8>>,
    due: Vec<Option<f32>>,
    /// Quienes ya han dejado pasar una vuelta: en las demás no se les espera entero otra vez.
    away: Vec<bool>,
    air: Vec<f32>,
    beat: Beat,
    t: f32,
    /// Vueltas ya resueltas.
    laps: u32,
    /// Dados trucados de cada vuelta, para las capturas.
    #[cfg(test)]
    pub loaded: Vec<Vec<u8>>,
}

impl Playoff {
    pub fn new(places: &[usize]) -> Self {
        let contest = Contest::new(places);
        let n = places.len();
        let mut p = Self { groups: contest.ties(), contest, dice: vec![None; n], due: vec![None; n], away: vec![false; n], air: vec![0.0; n], ..default() };
        p.lap();
        p
    }

    fn lap(&mut self) {
        self.throwing = self.contest.ties().into_iter().flat_map(|t| t.players).collect();
        for &i in &self.throwing {
            (self.dice[i], self.due[i], self.air[i]) = (None, None, 0.0);
        }
        (self.beat, self.t) = (Beat::Roll, 0.0);
    }

    /// ¿Hay algo que desempatar?
    pub fn needed(&self) -> bool {
        !self.groups.is_empty()
    }

    /// Quiénes tienen que tirar todavía.
    pub fn waiting(&self) -> Vec<usize> {
        self.throwing.iter().copied().filter(|i| self.beat == Beat::Roll && self.dice[*i].is_none()).collect()
    }

    /// Su premio, si ya se ha visto cómo acaba.
    fn won(&self, i: usize) -> Option<Medal> {
        self.contest.prizes()[i].filter(|_| self.laps > 0)
    }

    /// Ganadores de los dados que se jugaban, del mejor al peor.
    fn winners(&self) -> Vec<(Medal, usize)> {
        let prizes = self.contest.prizes();
        let of = |m: &Medal| self.groups.iter().flat_map(|t| &t.players).copied().find(|i| prizes[*i] == Some(*m));
        [Medal::Gold, Medal::Silver, Medal::Bronze].iter().filter_map(|m| of(m).map(|i| (*m, i))).collect()
    }

    /// ¿Se ve su dado? El de quien ya resolvió en otra vuelta se retira.
    fn on_table(&self, i: usize) -> bool {
        self.throwing.contains(&i)
    }

    fn cast(&self, _i: usize) -> u8 {
        #[cfg(test)]
        if let Some(v) = self.loaded.get(self.laps as usize).and_then(|l| l.get(_i)) {
            return *v;
        }
        rand::random_range(1..=6)
    }

    /// Una vuelta de reloj. Devuelve si ha terminado.
    pub fn advance(&mut self, kit: &mut Kit, session: &Session, seats: &mut Seats, pressed: &[usize], skip: bool, dt: f32) -> bool {
        self.t += dt;
        let ready = if self.laps == 0 { READY } else { 0.3 };
        match self.beat {
            Beat::Roll => {
                if self.t - dt <= 0.0 {
                    self.throwing.iter().filter(|i| !session.automatic(seats, **i)).for_each(|i| { kit.commands.write_message(Buzz(*i, Haptic::Turn)); });
                    sfx(&mut kit.commands, if self.laps == 0 { Sfx::Bell } else { Sfx::Tick });
                }
                for i in self.throwing.clone() {
                    if self.dice[i].is_some() {
                        let was = self.air[i];
                        self.air[i] = (was - dt).max(0.0);
                        if was > 0.0 && self.air[i] == 0.0 {
                            sfx(&mut kit.commands, Sfx::Land);
                        }
                        continue;
                    }
                    if session.automatic(seats, i) {
                        self.due[i] = self.due[i].or(Some(self.t.max(ready) + rand::random_range(BOT.0..BOT.1)));
                    } else if self.t > ready + if self.away[i] { 1.0 } else { LIMIT } {
                        // Quien no contesta deja su sitio a la CPU hasta que vuelva a pulsar.
                        seats.0[i].keyboard = false;
                        self.away[i] = true;
                        self.due[i] = Some(self.t);
                    } else if self.t > 0.25 && pressed.contains(&i) {
                        self.away[i] = false;
                        self.due[i] = Some(self.t.max(ready));
                    }
                    if self.due[i].is_some_and(|d| self.t >= d) {
                        (self.dice[i], self.air[i]) = (Some(self.cast(i)), SPIN);
                        sfx(&mut kit.commands, Sfx::Dice);
                    }
                }
                if self.throwing.iter().all(|i| self.dice[*i].is_some() && self.air[*i] == 0.0) {
                    (self.beat, self.t) = (Beat::Show, 0.0);
                }
            }
            Beat::Show => {
                if self.t > SHOW {
                    self.resolve();
                    let again = self.contest.ties();
                    for &i in &self.throwing {
                        match self.won(i) {
                            Some(m) => { kit.commands.write_message(Buzz(i, if m == Medal::None { Haptic::Bad } else { Haptic::Good })); }
                            None => { kit.commands.write_message(Buzz(i, Haptic::Hit)); }
                        }
                    }
                    sfx(&mut kit.commands, if again.is_empty() { Sfx::Fanfare } else { Sfx::Bonk });
                }
            }
            Beat::Award => {
                if self.contest.ties().is_empty() {
                    return self.t > AWARD || (skip && self.t > 1.2);
                }
                if self.t > AGAIN {
                    self.lap();
                }
            }
        }
        false
    }

    /// Apunta las tiradas de esta vuelta.
    fn resolve(&mut self) {
        let rolls: Vec<(usize, u8)> = self.throwing.iter().filter_map(|i| self.dice[*i].map(|d| (*i, d))).collect();
        self.contest.throw(&rolls);
        self.laps += 1;
        (self.beat, self.t) = (Beat::Award, 0.0);
    }

    /// Lo que se lee en el móvil de cada uno.
    pub fn phone(&self, i: usize, name: &dyn Fn(usize) -> String) -> PhoneView {
        let say = |title: &str, text: String| PhoneView::Wait { title: title.into(), text, edit: false };
        let Some(group) = self.groups.iter().find(|g| g.players.contains(&i)) else {
            // Quien no empata ya sabe su premio.
            let mine = match self.contest.prizes()[i] {
                Some(m) if m != Medal::None => format!("Tienes el {}. Mira quién se lleva los demás", m.label().to_lowercase()),
                _ => "Mira quién se lleva los dados de premio".into(),
            };
            return say("¡Desempate!", mine);
        };
        if let Some(m) = self.won(i) {
            return match m {
                Medal::None => say("¡Desempate!", "Esta vez te quedas sin dado de premio".into()),
                m => say("¡Desempate!", format!("¡Te llevas el {}!", m.label().to_lowercase())),
            };
        }
        match (self.beat, self.dice[i]) {
            (Beat::Award, _) => say("¡Otro empate!", "Prepárate: vuelves a tirar".into()),
            (_, None) => {
                // En los reempates solo se juegan los puestos que siguen igualados.
                let now = self.contest.ties().into_iter().find(|t| t.players.contains(&i)).unwrap_or(group.clone());
                let rivals: Vec<String> = now.players.iter().filter(|j| **j != i).map(|j| name(*j)).collect();
                let rivals = if rivals.len() > 3 { format!("otros {}", rivals.len()) } else { list(&rivals.iter().map(String::as_str).collect::<Vec<_>>()) };
                PhoneView::Roll { title: "¡Desempate!".into(), text: format!("Te juegas {} con {rivals}. ¡Gana la tirada más alta!", stakes(&now)), bonus: None, dino: false }
            }
            (_, Some(d)) if self.air[i] <= 0.0 => say("¡Desempate!", format!("Has sacado un {d}")),
            _ => say("¡Desempate!", "¡Ahí va el dado!".into()),
        }
    }
}

// ---------- Escena ----------

/// La tarima flota frente a la playa, con toda la isla detrás.
const DECK: Vec3 = Vec3::new(5.0, 0.55, 62.0);
/// Alturas del dado de cada uno, de los premios en juego y del premio ya ganado.
const DIE_UP: f32 = 2.86;
const PRIZE_UP: f32 = 4.12;
const WON_UP: f32 = 3.74;

#[derive(Component)]
pub struct Deck;

#[derive(Component)]
pub struct Contender(usize);

/// Dado de la tarima: el de quien tira o el premio `k` del grupo `g`.
#[derive(Component, Clone, Copy, PartialEq)]
pub enum Toy {
    Throw(usize),
    Prize(usize, usize),
}

/// Sitio de cada empatado: los grupos, uno al lado del otro.
fn spots(groups: &[Tie]) -> Vec<(usize, Vec3)> {
    let n: usize = groups.iter().map(|g| g.players.len()).sum();
    let gap = if n > 5 { 1.22 } else { 1.6 };
    let wide = (n - 1) as f32 * gap + (groups.len() - 1) as f32 * 0.9;
    let mut x = -wide / 2.0;
    let mut out = Vec::new();
    for g in groups {
        for &i in &g.players {
            out.push((i, DECK + Vec3::X * x));
            x += gap;
        }
        x += 0.9;
    }
    out
}

/// Encuadre de la tarima: se acerca despacio.
pub fn shot(p: &Playoff, t: f32) -> (Vec3, Vec3) {
    let s = spots(&p.groups);
    let wide = s.last().map_or(0.0, |l| l.1.x - s[0].1.x);
    let near = (9.5f32).max(5.2 + wide * 0.86) + 0.9 * (-0.5 * t).exp();
    // Un poco a la izquierda, para que la clasificación no tape a los últimos.
    let look = DECK + Vec3::new(wide * 0.07, 2.68, 0.0);
    (look + Vec3::new(0.0, 0.9, near), look)
}

/// ¿Mira la cámara a la tarima?
pub fn at_deck(look: Vec3) -> bool {
    look.distance(DECK) < 5.0
}

fn deck(half: f32) -> Geo {
    let v = Vec3::new;
    let mut g = Geo::new();
    // Tablones a lo ancho sobre barriles, con cuerda alrededor.
    let n = (half / 0.28).ceil() as i32;
    for k in -n..=n {
        let f = k as f32;
        let c = mix(hex(0xb98350), hex(0xdeae74), 0.5 + 0.5 * (f * 2.7).sin());
        g.tex(Tex::Wood).rounded_box(v(f * 0.28, -0.07 + 0.008 * (f * 5.1).sin(), 0.05 * (f * 1.9).sin()), v(0.133, 0.07, 1.45), 0.03, c);
    }
    let edge = n as f32 * 0.28 + 0.1;
    for z in [-1.15, 1.15] {
        g.tex(Tex::Bark).capsule(v(-edge, -0.26, z), v(edge, -0.26, z), 0.13, 0.13, hex(0x8a5a35));
    }
    let posts = [(-edge, -1.3), (edge, -1.3), (-edge, 1.3), (edge, 1.3)];
    for (x, z) in posts {
        g.tex(Tex::Bark).capsule(v(x, -1.2, z), v(x, 1.0, z), 0.12, 0.1, hex(0x9a6c42));
        g.tex(Tex::Cloth).ellipsoid_res(v(x, 0.94, z), v(0.15, 0.08, 0.15), hex(0xe8cf9c), 12, 8);
    }
    for (a, b) in [((-edge, -1.3), (edge, -1.3)), ((-edge, -1.3), (-edge, 1.3)), ((edge, -1.3), (edge, 1.3))] {
        let rope: Vec<Vec3> = (0..=16).map(|i| { let t = i as f32 / 16.0; v(a.0 + (b.0 - a.0) * t, 0.88 - 1.1 * t * (1.0 - t), a.1 + (b.1 - a.1) * t) }).collect();
        g.tex(Tex::Cloth).tube(&rope, 0.035, hex(0xe8cf9c));
    }
    // Banderines sobre dos mástiles.
    let mast = edge + 0.15;
    for s in [-1.0, 1.0] {
        g.tex(Tex::Bark).capsule(v(s * mast, -1.0, -1.35), v(s * mast, 4.6, -1.35), 0.1, 0.07, hex(0x9a6c42));
        g.tex(Tex::Plain).sphere(v(s * mast, 4.7, -1.35), 0.14, hex(0xffc62e));
    }
    let sag = |t: f32| v(-mast + 2.0 * mast * t, 4.5 - 2.6 * t * (1.0 - t), -1.35);
    g.tex(Tex::Cloth).tube(&(0..=24).map(|i| sag(i as f32 / 24.0)).collect::<Vec<_>>(), 0.025, hex(0xf5ead2));
    let flags = (mast * 2.4) as i32;
    for k in 0..flags {
        let p = sag((k as f32 + 0.5) / flags as f32);
        let c = [hex(0xff5f7a), hex(0xffc62e), hex(0x3fbf8f), hex(0x4a9ff0), hex(0xa06be0)][k as usize % 5];
        let mut flag = Geo::new();
        flag.tex(Tex::Cloth).lathe(Vec3::ZERO, &[(0.0, -0.46), (0.17, 0.0), (0.0, 0.0)], 4, c);
        g.append(&flag, Transform::from_translation(p).with_scale(v(1.0, 1.0, 0.16)));
    }
    g
}

/// Monta la tarima al empezar, la anima y la desmonta al acabar.
#[allow(clippy::too_many_arguments)]
pub fn stage(
    mut kit: Kit,
    time: Res<Time>,
    b: Res<Board>,
    session: Res<Session>,
    camera: Single<&Transform, (With<MainCamera>, Without<Contender>, Without<Toy>)>,
    decks: Query<Entity, With<Deck>>,
    mut cast: Query<(Entity, &Contender, &mut Transform, &mut AvatarAnim), Without<Toy>>,
    mut toys: Query<(&Toy, &mut Transform), Without<Contender>>,
    mut told: Local<u32>,
) {
    let p = &b.playoff;
    if b.phase != Phase::Playoff {
        decks.iter().for_each(|e| kit.commands.entity(e).despawn());
        *told = 0;
        return;
    }
    let spots = spots(&p.groups);
    if decks.is_empty() {
        let wide = spots.last().map_or(0.0, |l| l.1.x - DECK.x);
        let root = kit.root(Transform::IDENTITY);
        kit.commands.entity(root).insert((Deck, SceneRoot, DespawnOnExit(Screen::Board)));
        let wood = kit.mats.toy.clone();
        let mut kids = vec![kit.geo(deck(wide + 1.5), &wood, Transform::from_translation(DECK))];
        let satin = kit.mats.satin.clone();
        for &(i, at) in &spots {
            let e = kit.avatar_playing(&session.players[i].spec, Transform::from_translation(at), Anim::LookUp, i as f32);
            kit.commands.entity(e).insert(Contender(i));
            kids.push(e);
            let t = tag(&mut kit.commands, WorldLabel::over(e, -0.28), session.name(i), 22.0, accent(i), Color::WHITE);
            kit.commands.entity(t).insert((Deck, DespawnOnExit(Screen::Board)));
            let e = kit.geo(props::die(Color::WHITE, hex(0x3a3550)), &satin, Transform::from_translation(at + Vec3::Y * DIE_UP).with_scale(Vec3::splat(0.01)));
            kit.commands.entity(e).insert(Toy::Throw(i));
            kids.push(e);
        }
        for (g, tie) in p.groups.iter().enumerate() {
            for (k, m) in tie.prizes().into_iter().enumerate() {
                let (body, pips) = medal_die(m);
                let e = kit.geo(props::die(body, pips), &satin, Transform::from_translation(DECK + Vec3::Y * 6.0).with_scale(Vec3::splat(0.01)));
                kit.commands.entity(e).insert(Toy::Prize(g, k));
                kids.push(e);
            }
        }
        kit.adopt(root, &kids);
        return;
    }
    let (dt, now) = (time.delta_secs(), time.elapsed_secs());
    let ease = |rate: f32| 1.0 - (-rate * dt).exp();
    let home = |i: usize| spots.iter().find(|s| s.0 == i).map_or(DECK, |s| s.1);
    // Al repartir, un rótulo sobre cada uno de los que acaban de tirar.
    if p.beat == Beat::Award && *told != p.laps {
        *told = p.laps;
        // Con mucha gente, letra más pequeña, a dos alturas y solo para quien gana o repite.
        let crowd = spots.len() > 4;
        for (e, c, ..) in &cast {
            if !p.throwing.contains(&c.0) {
                continue;
            }
            if crowd && p.won(c.0) == Some(Medal::None) {
                continue;
            }
            let (text, color) = match p.won(c.0) {
                Some(Medal::None) => ("Sin dado", hex(0x8d93a8)),
                Some(m) => (match m { Medal::Gold => "¡Oro!", Medal::Silver => "¡Plata!", _ => "¡Bronce!" }, darken(medal_die(m).0, 0.12)),
                None => ("¡Otra vez!", hex(0xff5a3c)),
            };
            let life = if p.won(c.0).is_some() { 30.0 } else { AGAIN };
            let up = if p.won(c.0).is_some_and(|m| m != Medal::None) { WON_UP + 0.72 } else { DIE_UP + 0.75 };
            let odd = crowd && spots.iter().position(|s| s.0 == c.0).is_some_and(|k| k % 2 == 1);
            let up = up + if odd { 0.36 } else { 0.0 };
            let t = tag(&mut kit.commands, WorldLabel::over(e, up), text, if crowd { 27.0 } else if p.won(c.0).is_none() { 30.0 } else { 38.0 }, color, Color::WHITE);
            kit.commands.entity(t).insert((Deck, crate::minigames::Ttl(life), DespawnOnExit(Screen::Board)));
            if p.won(c.0).is_some_and(|m| m != Medal::None) {
                super::fx::sparks(&mut kit, home(c.0) + Vec3::Y * WON_UP, 18);
            }
        }
    }
    for (_, c, mut t, mut anim) in &mut cast {
        let i = c.0;
        let best = p.dice[i].is_some_and(|d| d >= 5);
        anim.play(match p.won(i) {
            Some(Medal::None) => Anim::Sad,
            Some(_) => Anim::Cheer,
            None if p.beat == Beat::Award => Anim::Fright,
            None if p.beat == Beat::Show && best => Anim::Cheer,
            None if p.beat == Beat::Show => Anim::Think,
            None => Anim::LookUp,
        });
        let d = (camera.translation - t.translation).with_y(0.0);
        t.rotation = Quat::from_rotation_y(d.x.atan2(d.z) * 0.6);
    }
    for (toy, mut t) in &mut toys {
        match *toy {
            Toy::Throw(i) => {
                let value = p.dice[i];
                let k = if value.is_some() { 1.0 - p.air[i] / SPIN } else { 0.0 };
                let lift = if value.is_some() { bounce(k) * 0.8 } else { 0.06 * (now * 4.0 + i as f32).sin() };
                t.translation = home(i) + Vec3::Y * (DIE_UP + lift);
                let size = if !p.on_table(i) { 0.001 } else if value.is_some() && k >= 1.0 { 0.86 } else { 0.72 };
                t.scale = t.scale.lerp(Vec3::splat(size), ease(14.0));
                let axis = Vec3::new(1.0, 0.7, 0.4 + i as f32 * 0.1).normalize();
                match value {
                    Some(v) if k > 0.8 => t.rotation = t.rotation.slerp(camera.rotation * props::die_face(v), ease(22.0)),
                    Some(_) => t.rotate(Quat::from_axis_angle(axis, 21.0 * (1.0 - 0.6 * k) * dt)),
                    None => t.rotate(Quat::from_axis_angle(axis, 3.2 * dt)),
                }
            }
            Toy::Prize(g, k) => {
                let tie = &p.groups[g];
                let prize = tie.prizes()[k];
                let owner = tie.players.iter().copied().find(|i| p.won(*i) == Some(prize));
                // Los que quedan flotan entre quienes aún se los juegan.
                let still: Vec<usize> = tie.players.iter().copied().filter(|i| p.won(*i).is_none()).collect();
                let center = still.iter().map(|i| home(*i)).sum::<Vec3>() / still.len().max(1) as f32;
                let row = (k as f32 - (tie.prizes().len() as f32 - 1.0) / 2.0) * 0.95;
                let (goal, size) = match owner {
                    Some(i) => (home(i) + Vec3::Y * WON_UP, 0.7),
                    None => (center + Vec3::new(row, PRIZE_UP + 0.07 * (now * 2.2 + k as f32).sin(), 0.0), 0.62),
                };
                // Con cierta parábola al caer sobre su dueño.
                let far = (goal - t.translation).with_y(0.0).length();
                t.translation = t.translation.lerp(goal + Vec3::Y * (far * 0.35).min(0.8), ease(6.0));
                t.scale = t.scale.lerp(Vec3::splat(size), ease(7.0));
                let turn = Quat::from_rotation_y(0.5 * (now * 1.4 + k as f32).sin()) * Quat::from_rotation_x(0.12);
                t.rotation = t.rotation.slerp(camera.rotation * turn * props::die_face(prize.faces()), ease(8.0));
            }
        }
    }
}

#[derive(Component)]
pub struct Sign;

/// Cartel de arriba: qué puestos se desempatan, entre quiénes y qué dados hay en juego.
pub fn sign(mut commands: Commands, b: Res<Board>, session: Res<Session>, seats: Res<Seats>, old: Query<Entity, With<Sign>>, mut last: Local<Option<(Vec<Tie>, bool, bool, bool)>>) {
    let p = &b.playoff;
    let live = b.phase == Phase::Playoff;
    let waiting = p.waiting().iter().any(|i| !session.automatic(&seats, *i));
    let again = p.laps > 0 && p.throwing.iter().any(|i| p.won(*i).is_none());
    let settled = !p.groups.is_empty() && p.groups.iter().flat_map(|t| &t.players).all(|i| p.won(*i).is_some());
    // Solo quienes siguen igualados y los dados que quedan.
    let ties = p.contest.ties();
    let now = live.then(|| (ties.clone(), waiting, again, settled));
    if *last == now && old.is_empty() != live {
        return;
    }
    let fresh = last.is_none();
    *last = now;
    old.iter().for_each(|e| commands.entity(e).despawn());
    if !live {
        return;
    }
    let e = canvas(&mut commands, 13, |ui| {
        let rows = ties.len().max(1) as f32;
        let mut frame = ui.spawn((
            Node { border: UiRect::top(px(8.0)), border_radius: BorderRadius::all(px(24.0)), ..at(290.0, 12.0, 700.0, 84.0 + rows * 46.0) },
            BackgroundColor(alpha(Color::WHITE, 0.96)),
            BorderColor::all(GOLD),
            soft_shadow(0.45),
        ));
        if fresh {
            frame.insert(Spring::from(0.5));
        }
        frame.with_children(|ui| {
            let title = if settled { "¡Dados repartidos!" } else if again { "¡Siguen empatados!" } else { "¡Empate! A desempatar" };
            ui.spawn(centered(at(0.0, 4.0, 700.0, 58.0))).with_children(|ui| stroked(ui, title, Stroke::title(42.0, hex(0xd8701a))));
            if settled {
                ui.spawn(Node { column_gap: px(10.0), ..centered(at(0.0, 64.0, 700.0, 42.0)) }).with_children(|ui| {
                    for (m, i) in p.winners() {
                        medal_chip(ui, m, 34.0, false);
                        ui.spawn(Node { margin: UiRect::right(px(14.0)), ..default() }).with_children(|ui| label(ui, session.name(i), 24.0, INK));
                    }
                });
            }
            for (k, t) in ties.iter().enumerate() {
                ui.spawn(Node { column_gap: px(10.0), ..centered(at(0.0, 64.0 + 46.0 * k as f32, 700.0, 42.0)) }).with_children(|ui| {
                    let text = row(t, &|i| session.name(i).to_string());
                    let size = if text.chars().count() > 44 { 21.0 } else { 25.0 };
                    label(ui, text, size, INK);
                    for m in t.prizes() {
                        medal_chip(ui, m, 34.0, false);
                    }
                });
            }
        });
        if waiting {
            ui.spawn((Node { border_radius: BorderRadius::MAX, ..centered(at(400.0, 662.0, 480.0, 48.0)) }, dark_glass(0.8), Spring::pop(0.0)))
                .with_children(|ui| label(ui, "¡Pulsa tu botón para tirar el dado!", 25.0, Color::WHITE));
        }
    });
    commands.entity(e).insert((Sign, DespawnOnExit(Screen::Board)));
}

/// Dado de premio en pequeño, con la cara más alta que puede salir; `lost`, tachado.
pub fn medal_chip(ui: &mut Ui, m: Medal, size: f32, lost: bool) {
    let (body, ink) = medal_die(m);
    let fade = if lost { 0.7 } else { 1.0 };
    ui.spawn((
        Node { border: UiRect::all(px(2.0)), border_radius: BorderRadius::all(px(size * 0.26)), ..centered(Node { width: px(size), height: px(size), ..default() }) },
        BackgroundColor(alpha(body, fade)),
        BorderColor::all(Color::WHITE),
        soft_shadow(0.25),
    ))
    .with_children(|ui| {
        label(ui, m.faces().to_string(), size * 0.62, alpha(ink, fade));
        if lost {
            ui.spawn((
                Node { position_type: PositionType::Absolute, left: px(-size * 0.17), top: px(size * 0.42), width: px(size * 1.25), height: px(size * 0.13), border_radius: BorderRadius::MAX, ..default() },
                BackgroundColor(hex(0xe22f38)),
                UiTransform::from_rotation(Rot2::degrees(-45.0)),
            ));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use Medal::*;

    fn tie(place: usize, players: &[usize]) -> Tie {
        Tie { place, players: players.to_vec() }
    }

    /// Los casos que ha pedido el dueño, con el orden de turno que sale de cada uno.
    #[test]
    fn tied_players_share_out_the_prizes_of_their_places() {
        type Case = (&'static [usize], &'static [(usize, u8)], &'static [Medal], &'static [usize]);
        let cases: [Case; 6] = [
            // Dos primeros: oro y plata; el siguiente, bronce, lo numere como lo numere su minijuego.
            (&[1, 1, 3, 4], &[(0, 2), (1, 5)], &[Silver, Gold, Bronze, None], &[1, 0, 2, 3]),
            (&[1, 1, 2, 3], &[(0, 6), (1, 5)], &[Gold, Silver, Bronze, None], &[0, 1, 2, 3]),
            // Dos segundos: plata y bronce.
            (&[2, 4, 2, 1], &[(0, 1), (2, 4)], &[Bronze, None, Silver, Gold], &[3, 2, 0, 1]),
            // Dos terceros: uno, bronce y el otro, nada.
            (&[1, 2, 3, 3], &[(2, 3), (3, 6)], &[Gold, Silver, None, Bronze], &[0, 1, 3, 2]),
            // Tres o más: en orden de tirada.
            (&[1, 1, 1], &[(0, 3), (1, 1), (2, 6)], &[Silver, Bronze, Gold], &[2, 0, 1]),
            (&[2, 2, 1, 2, 2], &[(0, 3), (1, 6), (3, 5), (4, 1)], &[None, Silver, Gold, Bronze, None], &[2, 1, 3, 0, 4]),
        ];
        for (places, rolls, medals, order) in cases {
            let mut c = Contest::new(places);
            assert_eq!(c.ties().iter().map(|t| t.players.len()).sum::<usize>(), rolls.len(), "{places:?}");
            c.throw(rolls);
            assert!(c.ties().is_empty());
            assert_eq!(c.prizes().into_iter().map(Option::unwrap).collect::<Vec<_>>(), medals, "{places:?}");
            assert_eq!(c.order(&(0..places.len()).collect::<Vec<_>>()), order);
        }
    }

    #[test]
    fn prizes_are_only_promised_once_they_are_safe() {
        let c = Contest::new(&[1, 1, 3, 3, 5]);
        assert_eq!(c.ties(), [tie(1, &[0, 1]), tie(3, &[2, 3])], "dos empates a la vez");
        assert_eq!(c.prizes(), [Option::None, Option::None, Option::None, Option::None, Some(None)]);
        assert_eq!((c.ties()[0].prizes(), c.ties()[1].prizes()), (vec![Gold, Silver], vec![Bronze]));
        // El primero, a salvo aunque los de detrás se jueguen lo suyo.
        assert_eq!(Contest::new(&[2, 1, 2]).prizes(), [Option::None, Some(Gold), Option::None]);
    }

    #[test]
    fn no_prize_at_stake_means_no_playoff() {
        for places in [&[1, 2, 3, 4][..], &[1, 2, 3, 4, 4, 4], &[1]] {
            let c = Contest::new(places);
            assert!(c.ties().is_empty() && c.prizes().iter().all(Option::is_some), "{places:?}");
        }
        // Entre los que empatan sin premio manda el orden que ya llevaban.
        assert_eq!(Contest::new(&[4, 1, 2, 3, 4]).order(&[4, 3, 2, 1, 0]), [1, 2, 3, 4, 0]);
    }

    #[test]
    fn only_those_still_level_roll_again() {
        let mut c = Contest::new(&[1; 8]);
        assert_eq!(c.ties(), [tie(1, &[0, 1, 2, 3, 4, 5, 6, 7])]);
        c.throw(&[(0, 4), (1, 6), (2, 4), (3, 1), (4, 1), (5, 4), (6, 2), (7, 2)]);
        // El 1 se lleva el oro; tres siguen por plata y bronce; los demás ya no se juegan nada.
        assert_eq!(c.ties(), [tie(2, &[0, 2, 5])]);
        assert_eq!(c.prizes()[1], Some(Gold));
        assert_eq!([3, 4, 6, 7].map(|i| c.prizes()[i]), [Some(None); 4]);
        c.throw(&[(0, 5), (2, 3), (5, 5)]);
        assert_eq!(c.ties(), [tie(2, &[0, 5])]);
        assert_eq!(c.prizes()[2], Some(None));
        c.throw(&[(0, 1), (5, 2)]);
        assert!(c.ties().is_empty());
        assert_eq!((c.prizes()[5], c.prizes()[0]), (Some(Silver), Some(Bronze)));
        assert_eq!(c.order(&[7, 6, 5, 4, 3, 2, 1, 0]), [1, 5, 0, 2, 7, 6, 4, 3]);
        // Dos parejas que reempatan a la vez, cada una por lo suyo.
        let mut c = Contest::new(&[1; 4]);
        c.throw(&[(0, 5), (1, 5), (2, 2), (3, 2)]);
        assert_eq!(c.ties(), [tie(1, &[0, 1]), tie(3, &[2, 3])]);
    }

    /// En un reempate, el cartel y la mesa solo cuentan con quienes siguen y con lo que queda.
    #[test]
    fn sign_and_table_follow_the_new_tie() {
        let name = |i: usize| ["Paquito", "Croqueta", "Turbo", "Lola", "Capi", "Rizos", "Rey", "DJ"][i].to_string();
        let mut p = Playoff::new(&[1; 8]);
        assert_eq!(row(&p.contest.ties()[0], &name), "Primer puesto: 8 empatados por");
        [4, 6, 4, 1, 1, 4, 2, 2].iter().enumerate().for_each(|(i, d)| p.dice[i] = Some(*d));
        p.resolve();
        assert!((0..8).all(|i| p.on_table(i)), "lo que acaban de sacar se ve mientras se reparte");
        p.lap();
        let ties = p.contest.ties();
        assert_eq!((ties.len(), row(&ties[0], &name).as_str()), (1, "Segundo puesto: Paquito, Turbo y Rizos por"));
        assert_eq!(ties[0].prizes(), [Silver, Bronze]);
        assert_eq!((0..8).filter(|i| p.on_table(*i)).collect::<Vec<_>>(), [0, 2, 5]);
        (p.dice[0], p.dice[2], p.dice[5]) = (Some(3), Some(5), Some(4));
        p.resolve();
        assert!(p.contest.ties().is_empty());
        assert_eq!(p.winners(), [(Gold, 1), (Silver, 2), (Bronze, 5)]);
    }

    /// Con cualquier reparto y cualquier suerte, cada dado acaba en una sola mano.
    #[test]
    fn every_prize_ends_in_exactly_one_hand() {
        for _ in 0..2000 {
            let n = rand::random_range(2..=8);
            let places: Vec<usize> = (0..n).map(|_| rand::random_range(1..=n)).collect();
            let mut c = Contest::new(&places);
            let mut laps = 0;
            while !c.ties().is_empty() {
                let rolls: Vec<(usize, u8)> = c.ties().iter().flat_map(|t| t.players.clone()).map(|i| (i, rand::random_range(1..=6))).collect();
                c.throw(&rolls);
                laps += 1;
                assert!(laps < 60, "desempate eterno");
            }
            let prizes = c.prizes();
            for (k, m) in [Gold, Silver, Bronze].into_iter().enumerate() {
                assert_eq!(prizes.iter().filter(|p| **p == Some(m)).count(), usize::from(k < n), "{places:?}");
            }
            // Quien tiene mejor dado tira antes.
            let order = c.order(&(0..n).collect::<Vec<_>>());
            assert!(order.iter().take(3).zip([Gold, Silver, Bronze]).all(|(i, m)| prizes[*i] == Some(m)));
        }
    }

    #[test]
    fn everybody_fits_on_the_deck() {
        for groups in [vec![tie(1, &[0, 1])], vec![tie(1, &[0, 1, 2, 3, 4, 5, 6, 7])], vec![tie(1, &[0, 1]), tie(3, &[2, 3, 4, 5, 6, 7])]] {
            let p = Playoff { groups, ..default() };
            let s = spots(&p.groups);
            assert!(s.windows(2).all(|w| w[1].1.x - w[0].1.x > 1.0));
            assert!((s[0].1.x + s[s.len() - 1].1.x - 2.0 * DECK.x).abs() < 1e-3, "centrados");
            // Nadie se sale de la pantalla.
            let (eye, look) = shot(&p, 9.0);
            let reach = eye.distance(look) * 0.35f32.tan() * 16.0 / 9.0;
            assert!(s.iter().all(|x| (x.1.x - DECK.x).abs() + 0.5 < reach), "{reach}");
        }
    }

    #[test]
    fn phones_explain_what_is_at_stake() {
        let mut p = Playoff::new(&[1, 1, 3, 4]);
        let name = |i: usize| ["Ana", "Leo", "Eva", "Gus"][i].to_string();
        let text = |v: PhoneView| match v { PhoneView::Roll { text, .. } | PhoneView::Wait { text, .. } => text, _ => String::new() };
        assert_eq!(text(p.phone(0, &name)), "Te juegas los dados de oro y plata con Leo. ¡Gana la tirada más alta!");
        assert!(matches!(p.phone(1, &name), PhoneView::Roll { .. }));
        assert_eq!(text(p.phone(2, &name)), "Tienes el dado de bronce. Mira quién se lleva los demás");
        (p.dice[0], p.dice[1]) = (Some(3), Some(3));
        p.resolve();
        assert_eq!(text(p.phone(0, &name)), "Prepárate: vuelves a tirar");
        p.lap();
        assert_eq!(p.waiting(), [0, 1]);
        (p.dice[0], p.dice[1]) = (Some(3), Some(4));
        p.resolve();
        assert_eq!((text(p.phone(0, &name)), text(p.phone(1, &name))), ("¡Te llevas el dado de plata!".into(), "¡Te llevas el dado de oro!".into()));
        assert!(p.contest.ties().is_empty());
    }
}
