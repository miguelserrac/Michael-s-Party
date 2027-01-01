//! Barco balancín: entre dos, hay que subir a veinte personajes a las vergas de un velero que
//! hace de balanza. Cada uno pesa lo suyo y solo cabe en la verga de su color.

mod hud;
mod rules;
mod sea;
mod ship;

use std::f32::consts::{PI, TAU};

use bevy::prelude::*;

use super::*;
use crate::input::{Nav, Pick};
use crate::minigames::decor::{COAL, CREAM, OAK, WALNUT};
use crate::minigames::shared::{HIDDEN, splash};
use crate::sky::Mood;
use crate::storage::{Records, improve};
use rules::*;

const INK: Color = hex(0x2b2533);
/// Inclinación con el par justo en el límite, en radianes.
const LEAN: f32 = 0.24;
/// Presentación, y lo que se mira cómo queda el barco después de cada uno.
const INTRO: f32 = 7.5;
const SETTLE: f32 = 1.7;
/// Sin móvil y con una sola tecla, el hueco marcado vale al dejarla quieta este rato.
const QUIET: f32 = 1.8;
/// Bote en el que esperan los siguientes.
const BOAT_AT: Vec3 = Vec3::new(-8.6, 0.0, 3.4);

#[derive(Clone, Copy, Debug, PartialEq, Default)]
enum Step {
    #[default]
    Intro,
    /// A por el minijuego de la ronda.
    Call,
    /// Vuelta del minijuego: qué dos personajes tocan.
    Deal,
    Place,
    /// El barco se mece con el recién llegado.
    Settle,
    Won,
    Sunk,
}

#[derive(Resource, Default)]
pub struct Sailing {
    pub voyage: Voyage,
    boat: Boat,
    crew: Vec<AvatarSpec>,
    yards: Vec<u8>,
    sizes: Vec<u8>,
    /// Hueco de cada uno de los que ya han subido.
    seats: Vec<usize>,
    /// Cuántos se ven: los de a bordo y los que esperan en el bote.
    shown: usize,
    step: Step,
    t: f32,
    /// Hueco al que apunta quien coloca.
    aim: Option<usize>,
    /// Segundos desde que se movió la marca con una sola tecla.
    quiet: Option<f32>,
    bot: Option<usize>,
    /// Reloj de las olas y cronómetro de la contrarreloj.
    waves: f32,
    clock: f32,
    /// Ángulo del barco y su velocidad.
    tilt: f32,
    spin: f32,
    record: bool,
}

impl Sailing {
    fn new(voyage: Voyage, players: &[AvatarSpec], mut rng: impl Rng) -> Self {
        let Plan { boat, yards, sizes } = prepare(voyage, &mut rng);
        let mut crew = crowd(players, players.len() + CREW, &mut rng).split_off(players.len());
        // Cada cual, con la camiseta de su verga y todos de la misma altura: el tamaño es el peso.
        crew.iter_mut().zip(&yards).for_each(|(c, y)| (c.outfit, c.height) = (ship::OUTFIT[*y as usize], 2));
        Self { voyage, boat, crew, yards, sizes, ..default() }
    }

    fn go(&mut self, s: Step) {
        (self.step, self.t) = (s, 0.0);
    }

    fn trial(&self) -> bool {
        self.voyage == Voyage::TimeTrial
    }

    /// ¿Ha llegado a puerto?
    fn home(&self) -> bool {
        self.step == Step::Won
    }

    /// A quién le toca subir ahora.
    fn next(&self) -> usize {
        self.seats.len()
    }

    fn sailor(&self, i: usize) -> Sailor {
        Sailor { yard: self.yards[i], weight: self.sizes[i], who: i as u8 }
    }

    /// Quién coloca a cada personaje: se turnan, y en cada ronda empieza uno.
    fn chooser(&self, i: usize) -> usize {
        if self.trial() { i % 2 } else { (i + i / 2) % 2 }
    }

    /// Par de ahora mismo, con las olas.
    fn total(&self) -> f32 {
        self.boat.torque() as f32 + swell(self.voyage, self.waves)
    }

    fn queue(&self) -> Vec<(u8, u8)> {
        (self.next()..CREW).map(|i| (self.yards[i], self.sizes[i])).collect()
    }

    /// Suelta al que toca en su hueco. Falso si ahí no cabe.
    fn drop(&mut self, slot: usize) -> bool {
        let i = self.next();
        if i >= CREW || !self.boat.put(self.sailor(i), slot) {
            return false;
        }
        self.seats.push(slot);
        (self.aim, self.quiet, self.bot) = (None, None, None);
        self.go(Step::Settle);
        true
    }

    /// Mueve la marca al siguiente hueco libre de su verga, en ese sentido.
    fn step_aim(&mut self, by: isize) {
        let free = self.boat.free(self.yards[self.next()]);
        let n = free.len() as isize;
        let now = self.aim.and_then(|a| free.iter().position(|k| *k == a));
        let k = match now {
            Some(k) => (k as isize + by).rem_euclid(n),
            // Se empieza por el más cercano al palo de ese lado.
            None => free.iter().position(|k| (*k >= SLOTS / 2) == (by > 0) || by < 0).unwrap_or(0) as isize,
        };
        self.aim = free.get(k as usize).copied();
    }

    /// Reparte la pareja de la ronda según cómo haya ido el minijuego.
    fn deal(&mut self, cleared: bool) {
        let (i, mut rng) = (self.next(), rand::rng());
        self.sizes[i..i + 2].copy_from_slice(&weights(cleared, rng.random_bool(0.5)));
        let mut queue = self.queue();
        redeal(&self.boat, &mut queue, safe(self.voyage), &mut rng);
        for (k, (y, _)) in queue.into_iter().enumerate() {
            self.yards[i + k] = y;
            self.crew[i + k].outfit = ship::OUTFIT[y as usize];
        }
        self.shown = i + 2;
    }

    fn finale(&self) -> Finale {
        let won = self.home();
        let detail = match (won, self.trial()) {
            (true, true) => format!("Los 20 a bordo en {} s", decimal(self.clock)),
            (true, false) => format!("¡Los {CREW} a salvo en puerto!"),
            _ => format!("Al agua con {} a bordo", self.next()),
        };
        // Se gana y se pierde a la vez: si vuelca, no hay primer puesto para nadie.
        Finale { places: vec![if won { 1 } else { 2 }; 2], details: vec![detail; 2] }
    }
}

fn decimal(x: f32) -> String {
    format!("{x:.1}").replace('.', ",")
}

/// «4 a la derecha».
fn lean_text(par: i32) -> String {
    match par {
        0 => "Derecho como una vela".into(),
        p => format!("{} a la {}", p.abs(), if p < 0 { "izquierda" } else { "derecha" }),
    }
}

fn size_name(weight: u8) -> &'static str {
    ["Pequeño", "Mediano", "Grande"][weight as usize - 1]
}

// ---------------------------------------------------------------- Escena

#[derive(Clone, Copy, PartialEq, Debug)]
enum Role {
    Sailor(usize),
    Captain(usize),
}

/// Alguien de a bordo. Su sitio se calcula cada fotograma a partir del barco.
#[derive(Component)]
struct Body {
    role: Role,
    /// Dónde está, visto desde el barco.
    at: Vec3,
    landed: bool,
    /// Velocidad al caer al agua, si ya ha caído.
    fall: Option<Vec3>,
    wet: bool,
}

/// Aro de un hueco libre de la verga que toca.
#[derive(Component)]
struct Ring(usize);
/// Cabo de la grúa del que cuelga quien va a subir.
#[derive(Component)]
struct Rope;

fn setup(mut s: Stage, mut g: ResMut<Sailing>, mut mood: ResMut<Mood>) {
    if std::mem::take(&mut s.party.fresh) {
        let players: Vec<AvatarSpec> = s.session.players.iter().map(|p| p.spec.clone()).collect();
        *g = Sailing::new(s.lobby.voyage, &players, s.party.dice());
        s.party.tune = Tune::Boat(g.voyage as u8);
    }
    s.kit.backstage(g.crew.iter().cloned());
    let root = s.root();
    mood.cut(if g.home() { sea::harbour_look() } else { sea::look(g.voyage) });
    let mut kids = if g.home() { sea::harbour(&mut s.kit) } else { sea::spawn(&mut s.kit, g.voyage, g.next() as f32 / CREW as f32) };
    let vessel = ship::spawn(&mut s.kit, &g.boat, g.voyage);
    kids.push(vessel);
    // Dos fanales de verdad alumbran a la tripulación cuando no hay sol que valga.
    if g.home() || matches!(g.voyage, Voyage::Sunset | Voyage::Storm) {
        for x in [-6.0f32, 6.0] {
            kids.push(crate::minigames::table::lamp(&mut s.kit, Vec3::new(x, 7.0, 9.0), hex(0xffd29a), 900_000.0, 22.0));
        }
    }
    if !g.home() {
        let e = s.kit.toy(sea::rowboat(), Transform::from_translation(BOAT_AT));
        s.kit.commands.entity(e).insert(sea::Afloat { at: BOAT_AT, yaw: 0.12, size: 1.15 });
        kids.push(e);
        let ring = s.kit.cached("aro de hueco", || {
            let mut m = Geo::new();
            m.torus_oriented(Vec3::ZERO, Quat::from_rotation_x(PI / 2.0), 0.36, 0.05, Color::WHITE);
            m
        });
        let white = s.kit.paint(Color::WHITE, true);
        for k in 0..SLOTS {
            kids.push(s.kit.commands.spawn((Mesh3d(ring.clone()), MeshMaterial3d(white.clone()), Transform::from_scale(HIDDEN), Ring(k), NotShadowCaster)).id());
        }
        let mut rope = Geo::new();
        rope.tex(Tex::Bark).tube(&[Vec3::ZERO, Vec3::Y * 16.0], 0.035, hex(0xd9c39a));
        rope.torus_oriented(Vec3::ZERO, Quat::from_rotation_x(PI / 2.0), 0.16, 0.04, hex(0xf0b93a));
        let e = s.kit.toy(rope, Transform::from_scale(HIDDEN));
        s.kit.commands.entity(e).insert((Rope, NotShadowCaster));
        kids.push(e);
    }
    s.kit.adopt(root, &kids);
    for i in 0..s.n().min(2) {
        let e = s.player(root, i, Transform::from_scale(HIDDEN), Anim::Idle);
        s.kit.commands.entity(e).insert(Body { role: Role::Captain(i), at: Vec3::new(if i == 0 { -1.6 } else { 1.6 }, 2.92, 3.0), landed: true, fall: None, wet: false });
    }
    let (eye, look, fov) = frame(&g);
    s.rig.speed = 1.4;
    match g.step {
        Step::Intro => {
            s.rig.speed = 6.0;
            s.rig.cut_to(eye, look, fov);
        }
        Step::Won => {
            s.rig.speed = 0.4;
            s.rig.cut_to(Vec3::new(7.0, 1.6, 17.0), Vec3::new(0.0, 7.0, 0.0), 0.72);
        }
        _ => s.rig.cut_to(eye + Vec3::new(3.0, -1.0, -4.0), look, fov),
    }
    s.rig.aim(eye, look, fov);
}

/// Encuadre de cada momento.
fn frame(g: &Sailing) -> (Vec3, Vec3, f32) {
    match g.step {
        Step::Intro => {
            // De la sirena, a ras de agua, hasta el encuadre de juego, rodeando el barco.
            let k = ((g.t - 0.3) / (INTRO - 1.5)).clamp(0.0, 1.0);
            let k = k * k * (3.0 - 2.0 * k);
            let (a, r) = (-0.95 * (1.0 - k), 14.0 + 15.0 * k);
            (Vec3::new(a.sin() * r, 1.6 + 3.0 * k + 5.0 * k * (1.0 - k), a.cos() * r), Vec3::new(-0.4 * k, 3.4 + 3.3 * k, 3.0 * (1.0 - k)), 0.66 - 0.08 * k)
        }
        Step::Won => (Vec3::new(-2.0, 4.6, 35.0), Vec3::new(0.0, 8.6, 0.0), 0.62),
        Step::Sunk => (Vec3::new(g.tilt.signum() * -3.0, 6.2, 24.0), Vec3::new(g.tilt.signum() * -5.0, 3.4, 0.0), 0.62),
        Step::Place if !g.trial() => {
            // Se acerca un pelín a la verga que toca y se ladea hacia el hueco.
            let y = ship::YARD_Y[g.yards[g.next().min(CREW - 1)] as usize];
            let x = g.aim.map_or(0.0, |k| position(k) as f32 * 0.22);
            (Vec3::new(x, 5.0, 28.2), Vec3::new(x * 0.3 - 0.4, 6.7 + (y - 7.0) * 0.08, 0.0), 0.58)
        }
        _ => (Vec3::new(1.6, 4.6, 29.0), Vec3::new(-0.4, 6.7, 0.0), 0.58),
    }
}

/// Todo lo que se ha pulsado para elegir hueco.
type Hands<'w, 's> = (MessageReader<'w, 's, Pick>, MessageReader<'w, 's, Nav>);

fn play(mut s: Stage, mut g: ResMut<Sailing>, mut records: ResMut<Records>, (mut picks, mut navs): Hands) {
    let dt = s.time.delta_secs();
    g.t += dt;
    let first = g.t <= dt * 1.5;
    let picks: Vec<Pick> = picks.read().copied().collect();
    let navs: Vec<Nav> = navs.read().copied().collect();
    let pressed = s.presses();
    if let Some(c) = s.back_coop() {
        g.deal(c.cleared);
        g.go(Step::Deal);
        let (i, rank) = (g.next(), c.rank.label());
        let names = format!("{} y {}", g.crew[i].name, g.crew[i + 1].name);
        if c.cleared {
            s.say(None, "¡Prueba superada!", format!("Rango {rank}: llegan dos medianos, {names}"), MINT, 3.2);
            s.sound(Sfx::Good);
        } else {
            s.say(None, "¡Uy, por poco!", format!("Os tocan uno pequeño y uno grande: {names}"), CORAL, 3.2);
            s.sound(Sfx::Bad);
        }
        return;
    }
    if matches!(g.step, Step::Deal | Step::Place | Step::Settle) {
        g.waves += dt;
        if capsizes(g.total(), g.voyage) {
            g.go(Step::Sunk);
            g.shown = g.next();
            s.party.tune = Tune::BoatSunk;
            s.party.finale_tune = Some(Tune::BoatSunk);
            s.say(None, "¡¡AL AGUA, PATOS!!", format!("La balanza ha pasado de {}. ¡Y mira que está fría el agua!", limit(g.voyage)), hex(0xe5203c), 5.5);
            s.sound(Sfx::Crumble);
            s.sound(Sfx::Whoosh);
            s.rig.shake = 0.5;
            (0..s.n()).for_each(|i| s.buzz(i, Haptic::Volcano));
            return;
        }
    }
    let (eye, look, fov) = frame(&g);
    s.rig.aim(eye, look, fov);
    match g.step {
        Step::Intro => {
            if first {
                let text = match g.voyage {
                    Voyage::Calm => "Mar en calma. Cada uno cuenta su peso por su distancia al palo: ¡que la balanza no pase de 14!",
                    Voyage::Sunset => "Hay barriles que quitan sitio y el barco vuelca si la balanza pasa de 11",
                    Voyage::Storm => "Olas de más y menos 2, una verga rota y barriles. ¡Vuelca pasando de 8!",
                    Voyage::TimeTrial => "20 personajes seguidos, sin minijuegos y contra el reloj. ¡Vuelca pasando de 11!",
                };
                s.say(None, "Barco balancín", text, SKY, INTRO - 0.4);
                s.sound(Sfx::Bell);
            }
            let skip = g.t > 1.0 && (pressed.contains(&0) || navs.contains(&Nav::Ok));
            if g.t > INTRO || skip {
                s.rig.speed = 1.6;
                if g.trial() {
                    g.shown = 2;
                    s.hush();
                    s.sound(Sfx::Go);
                    g.go(Step::Place);
                } else {
                    g.go(Step::Call);
                }
            }
        }
        Step::Call => {
            if first {
                s.say(None, format!("Ronda {} de {ROUNDS}", g.next() / 2 + 1), "Minijuego en pareja: si lo superáis, vendrán dos medianos", VIOLET, 3.0);
                s.sound(Sfx::Pop);
            }
            if g.t > 2.6 {
                let id = s.any(Filter::Coop);
                s.launch(id, None);
            }
        }
        Step::Deal => {
            if g.t > 3.2 {
                g.go(Step::Place);
            }
        }
        Step::Place => place(&mut s, &mut g, first, &picks, &navs, &pressed),
        Step::Settle => {
            if first {
                g.clock += dt;
                let i = g.next() - 1;
                g.spin -= g.sizes[i] as f32 * position(g.seats[i]) as f32 * 0.016;
                s.sound(Sfx::Whoosh);
            } else if g.next() < CREW {
                g.clock += dt;
            }
            settle(&mut s, &mut g, &mut records, first);
        }
        Step::Won => {
            if first {
                let text = if g.trial() {
                    format!("{} s{}", decimal(g.clock), if g.record { ". ¡Récord nuevo!" } else { "" })
                } else if g.record {
                    "Habéis domado la tormenta: ¡se abre la Contrarreloj!".into()
                } else {
                    "Los 20 sanos, salvos y casi secos".into()
                };
                s.say(None, "¡A PUERTO!", text, GOLD, 8.0);
                s.sound(Sfx::Fanfare);
                (0..s.n()).for_each(|i| s.buzz(i, Haptic::Good));
                let bits = crate::podium::confetti(&mut s.kit, Vec3::new(0.0, 9.0, 4.0), 110, false);
                bits.into_iter().for_each(|e| { s.kit.commands.entity(e).insert((SceneRoot, DespawnOnExit(Screen::Party))); });
            }
            let burst = |t: f32| (t / 0.42) as usize;
            if g.t > 0.5 && g.t < 9.5 && burst(g.t) != burst(g.t - dt) {
                sea::firework(&mut s.kit, burst(g.t));
            }
            if g.t > 10.0 {
                let f = g.finale();
                s.finish(f);
            }
        }
        Step::Sunk => {
            if g.t > 7.0 {
                let f = g.finale();
                s.finish(f);
            }
        }
    }
}

/// Turno de colocar a alguien.
fn place(s: &mut Stage, g: &mut Sailing, first: bool, picks: &[Pick], navs: &[Nav], pressed: &[usize]) {
    let (i, dt) = (g.next(), s.time.delta_secs());
    let who = g.chooser(i) % s.n();
    let (bot, trial, phone) = (s.bot(who), g.trial(), s.seats.0[who].online());
    g.clock += dt;
    if first {
        s.hush();
        s.buzz(who, Haptic::Turn);
        if bot {
            g.bot = expert(&g.boat, &g.queue(), safe(g.voyage));
        }
    }
    let before = g.aim;
    let mut slot = None;
    if bot {
        let (look, go) = if trial { (0.4, 0.95) } else { (1.0, 2.2) };
        if g.t > look {
            g.aim = g.bot;
        }
        if g.t > go {
            slot = g.bot;
        }
    } else {
        // En el móvil, un toque apunta y otro en el mismo sitio lo suelta. Contra el reloj,
        // con uno basta.
        for k in picks.iter().filter(|p| p.0 == who).map(|p| p.1 as usize) {
            if g.boat.free(g.yards[i]).contains(&k) {
                if trial || g.aim == Some(k) {
                    slot = Some(k);
                }
                g.aim = Some(k);
            }
        }
        if phone && pressed.contains(&who) {
            slot = slot.or(g.aim);
        }
        if who == 0 && !phone {
            if let Some(k) = s.digit().filter(|k| g.boat.free(g.yards[i]).contains(k)) {
                g.aim = Some(k);
            }
            for n in navs {
                match n {
                    Nav::Left => g.step_aim(-1),
                    Nav::Right => g.step_aim(1),
                    Nav::Ok => slot = g.aim,
                    _ => {}
                }
            }
            if g.t > 0.25 && pressed.contains(&0) {
                if g.aim.is_none() { g.step_aim(1) } else { slot = g.aim }
            }
        } else if !phone && pressed.contains(&who) {
            g.step_aim(1);
            g.quiet = Some(0.0);
        }
        if let Some(q) = &mut g.quiet {
            *q += dt;
            if *q > QUIET {
                slot = g.aim;
            }
        }
    }
    if g.aim != before && g.aim.is_some() {
        s.sound(Sfx::Tick);
    }
    let left = CLOCK - g.t;
    if slot.is_none() && left < 3.0 && left.max(0.0).ceil() != (left + dt).ceil() {
        s.sound(Sfx::Heart);
        s.buzz(who, Haptic::Hit);
    }
    if slot.is_none() && left <= 0.0 {
        // Sin tiempo: a un hueco libre al azar, aunque estuviera señalando otro.
        slot = random_slot(&g.boat, g.yards[i], &mut rand::rng());
    }
    if let Some(k) = slot
        && g.drop(k)
    {
        s.buzz(who, Haptic::Good);
        if trial {
            g.shown = (g.next() + 2).min(CREW);
        }
    }
}

/// El barco se mece. Cuando se calma, a por el siguiente.
fn settle(s: &mut Stage, g: &mut Sailing, records: &mut Records, first: bool) {
    let done = g.next() == CREW;
    // Con el par tan justo que una ola puede volcarlo, se aguanta la ola entera.
    let risky = g.boat.torque().abs() > safe(g.voyage) && (done || g.next().is_multiple_of(2));
    if !g.trial() && g.t >= 0.55 && g.t - s.time.delta_secs() < 0.55 {
        let name = g.crew[g.next() - 1].name.clone();
        let (text, c) = match zone(g.total(), g.voyage) {
            _ if risky => ("Viene una ola… ¡agarraos fuerte!", CORAL),
            Zone::Steady => ("¡Como una balsa de aceite!", MINT),
            Zone::Shaky => ("Se menea un poquito…", AMBER),
            _ => ("¡Que volcamos, que volcamos!", CORAL),
        };
        s.say(Some(g.chooser(g.next() - 1) % s.n()), format!("¡{name}, a bordo!"), text, c, if risky { 7.0 } else { 1.6 });
        s.sound(if c == CORAL { Sfx::Bad } else { Sfx::Good });
    }
    if first && done {
        (0..s.n()).for_each(|i| s.buzz(i, Haptic::Good));
    }
    let wait = if risky { SWELL_PERIOD + 0.3 } else if g.trial() && !done { 0.45 } else if done { 2.4 } else { SETTLE };
    if g.t < wait {
        return;
    }
    if done {
        // Los récords se apuntan al llegar, antes de la fiesta.
        match g.voyage {
            Voyage::Storm => g.record = !std::mem::replace(&mut records.boat_expert, true),
            Voyage::TimeTrial => {
                let names: Vec<String> = (0..s.n()).map(|i| s.name(i)).collect();
                g.record = improve(&mut records.boat_time, &names.join(" y "), (g.clock * 10.0).round() / 10.0, true);
            }
            _ => {}
        }
        s.party.tune = Tune::BoatWon;
        s.party.finale_tune = Some(Tune::BoatWon);
        g.go(Step::Won);
        s.restage();
    } else if g.next().is_multiple_of(2) && !g.trial() {
        g.go(Step::Call);
    } else {
        g.go(Step::Place);
    }
}

// ---------------------------------------------------------------- Movimiento

/// El barco: muelle amortiguado hacia un ángulo proporcional al par y, al volcar, de costado.
fn rock(time: Res<Time>, mut g: ResMut<Sailing>, mut ships: Query<&mut Transform, With<ship::Ship>>) {
    let (dt, t) = (time.delta_secs().min(0.1), time.elapsed_secs());
    let v = if g.home() { Voyage::Calm } else { g.voyage };
    let g = g.bypass_change_detection();
    let mut sink = 0.0;
    if g.step == Step::Sunk {
        // Cae cada vez más deprisa y se queda tumbado, a medio hundir.
        let side = if g.total() > 0.0 { -1.0 } else { 1.0 };
        let past = side * g.tilt - 1.62;
        g.spin += side * if past < 0.0 { 1.0 + 2.4 * (side * g.tilt).max(0.0) } else { -9.0 * past } * dt;
        g.spin *= (if past < 0.0 { -0.2f32 } else { -3.5 } * dt).exp();
        sink = -1.3 * ((g.t - 1.2) / 3.0).clamp(0.0, 1.0);
    } else {
        let want = if g.home() { 0.0 } else { -g.total() / limit(g.voyage) * LEAN };
        g.spin += ((want - g.tilt) * 7.0 - 0.85 * g.spin) * dt;
    }
    g.tilt += g.spin * dt;
    for mut m in &mut ships {
        let h = |z: f32| sea::height(v, 0.0, z, t);
        m.translation = Vec3::new(0.0, (h(2.0) + h(-3.0)) * 0.4 + sink + 0.05 * (t * 0.8).sin(), 0.0);
        m.rotation = Quat::from_rotation_z(g.tilt + 0.012 * (t * 1.1).sin()) * Quat::from_rotation_x(((h(-3.0) - h(3.0)) * 0.07).clamp(-0.09, 0.09));
    }
}

/// La tripulación: cada uno en su hueco, en el bote, colgando de la grúa o nadando.
fn hands(
    mut kit: Kit,
    time: Res<Time>,
    g: Res<Sailing>,
    ships: Query<&Transform, (With<ship::Ship>, Without<Body>)>,
    mut bodies: Query<(Entity, &mut Body, &mut Transform, &mut AvatarAnim)>,
    roots: Query<Entity, (With<SceneRoot>, With<Children>, Without<Node>, Without<Body>)>,
    mut rope: Query<&mut Transform, (With<Rope>, Without<Body>, Without<ship::Ship>)>,
    mut rings: Query<(&Ring, &mut Transform, &mut MeshMaterial3d<StandardMaterial>), (Without<Body>, Without<Rope>, Without<ship::Ship>)>,
) {
    let (dt, t) = (time.delta_secs(), time.elapsed_secs());
    let Ok(ship) = ships.single() else { return };
    let v = if g.home() { Voyage::Calm } else { g.voyage };
    let next = g.next();
    // Los que faltan por aparecer.
    let have: Vec<usize> = bodies.iter().filter_map(|b| if let Role::Sailor(i) = b.1.role { Some(i) } else { None }).collect();
    if let Some(root) = roots.iter().next() {
        for i in (0..g.shown.max(next)).filter(|i| !have.contains(i)) {
            let landed = i < next;
            let at = if landed { ship::slot_at(g.yards[i] as usize, g.seats[i]) } else { Vec3::ZERO };
            let size = ship::size(g.sizes[i]);
            let e = kit.avatar_playing(&g.crew[i], Transform::from_translation(BOAT_AT + Vec3::new(-6.0, 0.0, 0.0)).with_scale(size), Anim::Idle, i as f32 * 0.83);
            let disc = ship::medal(&mut kit, g.sizes[i]);
            let toy = kit.mats.toy.clone();
            let m = kit.commands.spawn((Mesh3d(disc), MeshMaterial3d(toy), Transform::from_xyz(0.0, 0.4, 0.3).with_scale(size.recip()), NotShadowCaster)).id();
            kit.adopt(e, &[m]);
            kit.commands.entity(e).insert(Body { role: Role::Sailor(i), at, landed, fall: None, wet: false });
            kit.adopt(root, &[e]);
        }
    }
    let danger = zone(g.total(), g.voyage);
    let mut hook = None;
    for (_, mut b, mut m, mut anim) in &mut bodies {
        let b = &mut *b;
        // Al agua: salto, chapuzón y a nadar.
        if let Some(vel) = &mut b.fall {
            let water = sea::height(v, m.translation.x, m.translation.z, t);
            if !b.wet {
                vel.y -= 13.0 * dt;
                m.translation += *vel * dt;
                m.rotation = m.rotation.slerp(Quat::IDENTITY, (2.5 * dt).min(1.0));
                if m.translation.y < water - 0.7 {
                    b.wet = true;
                    splash(&mut kit, m.translation.with_y(water + 0.1));
                }
            } else {
                anim.play(Anim::Swim);
                m.translation.y += (water - 0.95 * m.scale.y - m.translation.y) * (4.0 * dt).min(1.0);
                m.rotation = m.rotation.slerp(Quat::IDENTITY, (6.0 * dt).min(1.0));
            }
            continue;
        }
        let k = match b.role {
            Role::Sailor(i) => i,
            Role::Captain(p) => 40 + p,
        };
        if g.step == Step::Sunk && g.tilt.abs() > 0.5 + 0.035 * (k * 7 % 11) as f32 {
            let side = -g.tilt.signum();
            let d = crate::minigames::decor::dice(k + 5);
            b.fall = Some(Vec3::new(side * (2.0 + 4.0 * d), 0.5 + 2.0 * d, 1.5 + 4.5 * crate::minigames::decor::dice(k + 50)));
            anim.play(Anim::Tumble);
            continue;
        }
        let turn = |a: f32| Quat::from_rotation_y(a);
        match b.role {
            Role::Captain(p) => {
                m.translation = ship.transform_point(b.at);
                m.rotation = ship.rotation * turn(if p == 0 { 0.2 } else { -0.2 });
                m.scale = Vec3::splat(0.8);
                anim.play(match g.step {
                    Step::Won => Anim::Party,
                    Step::Place if g.chooser(next) == p => Anim::LookUp,
                    Step::Sunk => Anim::Fright,
                    Step::Settle if danger >= Zone::Danger => Anim::Fright,
                    Step::Settle | Step::Deal => Anim::Cheer,
                    Step::Intro => Anim::Wave,
                    _ => Anim::Idle,
                });
            }
            Role::Sailor(i) if i < next => {
                let to = ship::slot_at(g.yards[i] as usize, g.seats[i]);
                if !b.landed {
                    // Se suelta de la grúa y cae en su sitio.
                    b.at = b.at + (to - b.at).clamp_length_max(9.0 * dt * (1.0 + g.t * 5.0));
                    if b.at.distance(to) < 0.02 {
                        b.landed = true;
                        let p = ship.transform_point(to);
                        crate::minigames::burst(&mut kit, p + Vec3::Z * 0.4, CREAM, 8, 0.09 * g.sizes[i] as f32, 1.6);
                        sfx(&mut kit.commands, Sfx::Land);
                    }
                } else {
                    b.at = to;
                }
                m.translation = ship.transform_point(b.at);
                m.rotation = ship.rotation * turn(0.12 * (i as f32 * 1.9).sin());
                anim.play(match g.step {
                    _ if !b.landed => Anim::Jump,
                    Step::Won => if i % 3 == 0 { Anim::Party } else { Anim::Cheer },
                    Step::Sunk => Anim::Fright,
                    _ if danger >= Zone::Danger => Anim::Fright,
                    // Todos hacen equilibrio con los brazos si se mueve.
                    _ if danger == Zone::Shaky || g.spin.abs() > 0.09 => Anim::HoldHands,
                    _ if (t * 0.11 + i as f32 * 0.37).fract() < 0.14 => Anim::Wave,
                    _ => Anim::Idle,
                });
            }
            Role::Sailor(i) if i == next && g.step == Step::Place => {
                // Colgado de la grúa, sobre el hueco que señala quien elige.
                let yard = g.yards[i] as usize;
                let to = g.aim.map_or(Vec3::new(0.0, ship::YARD_Y[yard] + 0.75, 1.9), |k| ship::slot_at(yard, k) + Vec3::new(0.0, 0.42, 0.75));
                let now = ship.compute_affine().inverse().transform_point3(m.translation);
                b.at = now.lerp(to, 1.0 - (-if g.trial() { 11.0f32 } else { 6.0 } * dt).exp());
                m.translation = ship.transform_point(b.at);
                m.rotation = Quat::from_rotation_z(0.07 * (t * 2.6).sin() + (to.x - now.x) * 0.05);
                anim.play(Anim::Hang);
                hook = Some(m.translation + m.rotation * Vec3::Y * 2.12 * m.scale.y);
            }
            Role::Sailor(i) => {
                // En el bote, por orden.
                let seat = BOAT_AT + Vec3::new(if i == next { 0.62 } else { -0.62 }, 0.12 + sea::height(v, BOAT_AT.x, BOAT_AT.z, t), 0.0);
                m.translation = m.translation.lerp(seat, 1.0 - (-4.0 * dt).exp());
                m.rotation = turn(0.35);
                anim.play(if i == next { Anim::Wave } else { Anim::Idle });
            }
        }
    }
    for mut r in &mut rope {
        *r = hook.map_or(Transform::from_scale(HIDDEN), Transform::from_translation);
    }
    let yard = (g.step == Step::Place && next < CREW).then(|| g.yards[next] as usize);
    for (r, mut m, mut mat) in &mut rings {
        let free = yard.filter(|y| g.boat.free(*y as u8).contains(&r.0));
        let Some(y) = free else {
            m.scale = HIDDEN;
            continue;
        };
        let aimed = g.aim == Some(r.0);
        m.translation = ship.transform_point(ship::slot_at(y, r.0) + Vec3::Y * 0.62);
        m.rotation = ship.rotation;
        m.scale = Vec3::splat(if aimed { 1.25 + 0.12 * (t * 9.0).sin() } else { 0.86 + 0.07 * (t * 4.0 + r.0 as f32).sin() });
        // Del color de cómo quedaría el barco.
        let c = kit.paint(hud::tint(zone(g.boat.with(g.sailor(next), r.0) as f32, g.voyage)), true);
        if mat.0 != c {
            mat.0 = c;
        }
    }
}

pub fn plugin(app: &mut App) {
    app.init_resource::<Sailing>();
    crate::rehearsal::prop::<Sailing>(app);
    install(app, Mode::BalanceBoat, setup, play, (rock, hands, sea::alive, ship::breeze, hud::draw, hud::live, hud::phones).chain());
}

/// Tarjeta del menú: el velero al atardecer, con media tripulación haciendo equilibrios.
pub fn miniature(kit: &mut Kit, kids: &mut Vec<Entity>) -> (Vec3, Vec3, f32, Color) {
    let vessel = ship::spawn(kit, &Boat::default(), Voyage::Calm);
    let q = Quat::from_rotation_z(-0.13);
    // Es una maqueta: que no la mueva nadie.
    kit.commands.entity(vessel).insert(Transform::from_rotation(q)).remove::<ship::Ship>();
    kids.push(vessel);
    let cast = crowd(&[], 14, &mut <rand::rngs::StdRng as rand::SeedableRng>::seed_from_u64(7));
    for (i, (y, k, w)) in [(0, 1, 2), (0, 2, 1), (0, 4, 3), (0, 6, 2), (1, 0, 1), (1, 3, 2), (1, 5, 3), (1, 6, 1), (2, 2, 3), (2, 4, 1), (2, 7, 2)].into_iter().enumerate() {
        let mut who = cast[i].clone();
        (who.outfit, who.height) = (ship::OUTFIT[y], 2);
        let anim = [Anim::HoldHands, Anim::Cheer, Anim::HoldHands, Anim::Wave][i % 4];
        kids.push(kit.avatar_playing(&who, Transform::from_translation(q * ship::slot_at(y, k)).with_rotation(q).with_scale(ship::size(w)), anim, i as f32 * 0.7));
    }
    sea::card(kit, kids);
    (Vec3::new(-3.0, 4.6, 21.0), Vec3::new(0.0, 6.35, 0.0), 0.62, hex(0xffb27a))
}

#[cfg(test)]
impl Sailing {
    /// Hueco que elegiría la experta, si es ese jugador quien coloca ahora.
    pub fn advice(&self, who: usize) -> Option<u8> {
        (self.step == Step::Place && self.chooser(self.next()) == who).then(|| expert(&self.boat, &self.queue(), safe(self.voyage)).map(|k| k as u8)).flatten()
    }

    /// Partida a medias, para las capturas: `aboard` ya colocados y, si toca, a punto de volcar
    /// o de llegar a puerto.
    pub fn show(&mut self, voyage: Voyage, aboard: usize, end: &str) {
        let players = self.crew[..2].to_vec();
        *self = Self::new(voyage, &players, rand::rng());
        for i in 0..aboard {
            if i % 2 == 0 && voyage != Voyage::TimeTrial {
                self.deal(i % 4 == 0);
            }
            let k = expert(&self.boat, &self.queue(), safe(voyage)).unwrap();
            self.drop(k);
        }
        self.clock = 31.4;
        if aboard < CREW && voyage != Voyage::TimeTrial {
            self.deal(false);
        }
        self.shown = (aboard + 2).min(CREW);
        self.go(match end {
            "hundido" => Step::Settle,
            "puerto" => Step::Won,
            _ => Step::Place,
        });
        if end == "hundido" {
            // Todos los grandes a la derecha, a mala idea.
            for (y, k) in (0..3u8).flat_map(|y| (4..SLOTS).rev().map(move |k| (y, k))) {
                let i = self.next();
                if i < CREW && !capsizes(self.total(), voyage) && self.boat.free(y).contains(&k) {
                    (self.yards[i], self.sizes[i], self.crew[i].outfit) = (y, 3, ship::OUTFIT[y as usize]);
                    self.drop(k);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::network::PhoneViews;

    fn sailing(v: Voyage) -> Sailing {
        Sailing::new(v, &spec::presets()[..2], rand::rng())
    }

    #[test]
    fn everybody_aboard_is_different_and_wears_their_yard() {
        let g = sailing(Voyage::Storm);
        assert_eq!((g.crew.len(), g.yards.len(), g.sizes.len()), (CREW, CREW, CREW));
        let names: std::collections::HashSet<_> = g.crew.iter().map(|c| c.name.clone()).collect();
        assert_eq!(names.len(), CREW);
        assert!(g.crew.iter().zip(&g.yards).all(|(c, y)| c.outfit == ship::OUTFIT[*y as usize]));
    }

    /// Entre los dos colocan lo mismo y en cada ronda uno cada uno.
    #[test]
    fn the_pair_takes_turns() {
        for v in Voyage::ALL {
            let g = sailing(v);
            assert!((0..ROUNDS).all(|r| g.chooser(2 * r) != g.chooser(2 * r + 1)));
        }
    }

    #[test]
    fn one_key_walks_through_the_free_slots() {
        let mut g = sailing(Voyage::Calm);
        let free = g.boat.free(g.yards[0]).len();
        let mut seen = std::collections::HashSet::new();
        for _ in 0..free {
            g.step_aim(1);
            seen.insert(g.aim.unwrap());
        }
        assert_eq!(seen.len(), free);
        let k = g.aim.unwrap();
        assert!(g.drop(k) && g.next() == 1 && g.aim.is_none() && g.step == Step::Settle);
    }

    /// El móvil de quien coloca deja tocar los huecos libres de su verga, y ninguno más.
    #[test]
    fn the_phone_offers_only_free_slots_of_the_right_yard() {
        use bevy::ecs::system::RunSystemOnce;
        let mut g = sailing(Voyage::Storm);
        g.show(Voyage::Storm, 11, "");
        let (who, free) = (g.chooser(g.next()), g.boat.free(g.yards[g.next()]));
        let mut w = World::new();
        let mut seats = Seats::new(&crate::avatar::AvatarLibrary::default());
        (0..2).for_each(|i| { seats.join(i as u64 + 1, ["a", "b"][i]); });
        w.insert_resource(Session { players: (0..2).map(|i| Player { spec: spec::presets()[i].clone(), cpu: false }).collect() });
        w.insert_resource(seats);
        w.insert_resource(g);
        w.init_resource::<Party>();
        w.init_resource::<PhoneViews>();
        w.run_system_once(hud::phones).unwrap();
        let v = w.resource::<PhoneViews>();
        for k in 0..SLOTS {
            assert_eq!(v.0[who].as_ref().unwrap().accepts(k as u8), free.contains(&k));
            assert!(!v.0[1 - who].as_ref().unwrap().accepts(k as u8));
        }
    }

    /// Superar o no el minijuego decide los pesos, y nadie se queda sin sitio.
    #[test]
    fn dealing_keeps_a_seat_for_everyone() {
        for cleared in [true, false] {
            let mut g = sailing(Voyage::Storm);
            for _ in 0..ROUNDS {
                g.deal(cleared);
                let i = g.next();
                assert_eq!(g.sizes[i] + g.sizes[i + 1], 4);
                assert_eq!(g.sizes[i] == 2, cleared);
                for _ in 0..2 {
                    let k = random_slot(&g.boat, g.yards[g.next()], &mut rand::rng());
                    assert!(g.drop(k.expect("no queda sitio")));
                }
            }
            assert_eq!(g.next(), CREW);
        }
    }
}
