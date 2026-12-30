//! El reparto de La rueda de la suerte: dónde está cada cual, cómo se agarra y se tira de la
//! rueda, y qué cara pone cada uno mientras gira y cuando para. La física del giro empieza aquí:
//! mientras hay manos en el pomo o en la palanca, rueda y manos se mueven a la vez.

use std::f32::consts::PI;

use bevy::prelude::*;

use super::spin_off::{Sector, Step, Wheel};
use super::spin_stage::{self, DECK, KNOB_R, LEVER_END, LEVER_R, LEVER_REST, POSTS};
use super::*;
use crate::avatar::drama::{Act, TUGS};
use crate::avatar::ik::{Grasp, Reach};
use crate::avatar::rig::ELBOW;
use crate::avatar::{Anim, AvatarAnim, anim::AvatarParts};
use crate::minigames::Actor;

/// Los avatares, algo más grandes: el tambor es enorme.
pub const SIZE: f32 = 1.4;
/// Dónde espera y dónde reacciona quien gira: delante, justo detrás del puntero.
const FRONT: Vec3 = Vec3::new(0.0, DECK, 3.15);
/// Lo que tarda en recomponerse quien ha tirado.
const FOLLOW: f32 = 1.0;

// ---------------------------------------------------------------- Tirones

/// Una manera de tirar. Los tiempos son segundos; los ángulos, radianes de la rueda.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pull {
    /// Agarrar y coger impulso, y tirar.
    pub wind: f32,
    pub heave: f32,
    /// Lo que gira la rueda con las manos puestas, y lo que cede hacia atrás al coger impulso.
    pub arc: f32,
    pub back: f32,
    /// Velocidad con la que se suelta.
    pub speed: f32,
    /// Hacia dónde mira: a favor del giro y hacia fuera.
    face: Vec2,
    /// Cuánto va por delante del pomo al agarrarlo, con el impulso cogido y al soltarlo.
    lead: [f32; 3],
    /// Cuánto se queda hacia dentro.
    inset: f32,
    /// Lo que se le va el cuerpo al soltar.
    coast: f32,
}

/// Arrastrar, empujar, latigazo y remolcar: en el orden de `Act::Tug`.
pub const PULLS: [Pull; TUGS as usize] = [
    Pull { wind: 0.72, heave: 0.66, arc: 1.00, back: 0.07, speed: 3.7, face: Vec2::new(-0.85, 0.5), lead: [0.42, 0.36, 0.52], inset: 0.24, coast: 0.75 },
    Pull { wind: 0.72, heave: 0.62, arc: 1.05, back: 0.13, speed: 4.0, face: Vec2::new(0.88, 0.48), lead: [-0.44, -0.50, -0.62], inset: 0.20, coast: 0.65 },
    Pull { wind: 0.66, heave: 0.50, arc: 0.95, back: 0.16, speed: 4.3, face: Vec2::new(0.0, 1.0), lead: [0.40, 0.44, -0.46], inset: 0.38, coast: 0.25 },
    Pull { wind: 0.76, heave: 0.72, arc: 1.10, back: 0.05, speed: 3.7, face: Vec2::new(0.95, 0.30), lead: [0.36, 0.30, 0.52], inset: 0.10, coast: 0.80 },
];

impl Pull {
    /// Cuándo suelta.
    pub fn release(&self) -> f32 {
        self.wind + self.heave
    }

    /// Lo que ha girado la rueda mientras hay manos puestas.
    pub fn held(&self, t: f32) -> f32 {
        let ready = -self.back * ease(0.45 * self.wind, 0.95 * self.wind, t);
        if t <= self.wind {
            return ready;
        }
        // Arranca de parada y llega a la velocidad de suelta justo al final.
        let u = ((t - self.wind) / self.heave.max(1e-3)).min(1.0);
        ready + self.arc * u.powf(self.speed * self.heave / self.arc)
    }
}

fn ease(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Quién tira, de dónde y cómo: se decide al llegarle el turno.
#[derive(Clone, Copy, Debug, Default)]
pub struct Turn {
    pub style: usize,
    /// Pomo del que tira; en el tambor dorado, la palanca.
    pub knob: usize,
    pub lever: bool,
    /// Ya está en su sitio, con las manos listas.
    pub ready: bool,
    /// Ha pulsado y sale disparado hacia el pomo.
    pub eager: bool,
    /// Largo de la palanca, a su medida.
    pub len: f32,
    /// Cuánto se aparta del centro para esperar el resultado entre dos pomos.
    pub gap: f32,
}

impl Turn {
    /// Un tirón distinto del anterior, y el pomo que mejor le viene con la rueda en `angle`.
    pub fn new(last: usize, lever: bool, angle: f32, tall: f32) -> Self {
        Self::with((last + rand::random_range(1..TUGS as usize)) % TUGS as usize, lever, angle, tall)
    }

    pub fn with(style: usize, lever: bool, angle: f32, tall: f32) -> Self {
        // A mitad de tirón, el pomo tiene que pasar por delante.
        let want = PULLS[style].arc * 0.5 - PULLS[style].back + 0.08;
        let off = |k: &usize| ((spin_stage::knob(*k, angle).1 - want).abs() * 1000.0) as i32;
        Self { style, knob: (0..POSTS).min_by_key(off).unwrap_or(0), lever, len: 0.924 * tall, ..default() }
    }

    pub fn pull(&self) -> Pull {
        PULLS[self.style]
    }

    /// Con la rueda parada en `angle`, busca el hueco entre pomos que quede más en el centro,
    /// para que ninguno tape a quien ha tirado.
    pub fn settle(&mut self, angle: f32) {
        let step = std::f32::consts::TAU / POSTS as f32;
        let mid = (0..POSTS).map(|k| spin_stage::knob(k, angle).1 + step * 0.5).min_by(|a, b| a.abs().total_cmp(&b.abs())).unwrap_or(0.0);
        self.gap = 4.4 * mid.sin() * 0.775;
    }

    /// Ya ha soltado y ha vuelto atrás: la palanca se puede guardar.
    pub fn done(&self, t: f32) -> bool {
        t > self.pull().release() + FOLLOW
    }

    /// Lo que se agarra en ese instante, hacia dónde se mueve y hacia dónde queda fuera.
    /// `angle` es el de la rueda y `moved` lo que lleva girado desde que la cogió.
    fn grip(&self, angle: f32, moved: f32) -> (Vec3, Vec3, Vec3) {
        if self.lever {
            return (spin_stage::lever_ball(self.tilt(moved), self.len), Vec3::NEG_X, Vec3::Z);
        }
        let (at, a) = spin_stage::knob(self.knob, angle);
        (at, Vec3::new(-a.cos(), 0.0, a.sin()), Vec3::new(a.sin(), 0.0, a.cos()))
    }

    /// Inclinación de la palanca: la mueve la misma mano que el tambor.
    fn tilt(&self, moved: f32) -> f32 {
        let p = self.pull();
        LEVER_REST + (LEVER_END - LEVER_REST) * moved / (p.arc - p.back)
    }

    /// Inclinación de la palanca en cualquier momento: al soltarla rebota y vuelve a subir.
    pub fn lever(&self, t: f32) -> f32 {
        let after = t - self.pull().release();
        if after <= 0.0 {
            return self.tilt(self.pull().held(t));
        }
        LEVER_END + 0.10 * (after * 19.0).sin() * (-after * 5.0).exp() + (LEVER_REST - LEVER_END) * ease(1.2, 2.6, after)
    }

    /// Colocación de quien tira, `t` segundos después de pulsar, con la rueda en `from` al
    /// empezar. `tall` es su talla en la escena.
    pub fn stand(&self, from: f32, t: f32, tall: f32) -> (Vec3, f32) {
        let p = self.pull();
        let rel = p.release();
        let moved = p.held(t.min(rel));
        let (at, along, out) = self.grip(from + moved, moved);
        let done = if t > p.wind { ((moved + p.back) / p.arc).clamp(0.0, 1.0) } else { 0.0 };
        let lead = p.lead[0] + (p.lead[1] - p.lead[0]) * ease(0.4 * p.wind, p.wind, t) + (p.lead[2] - p.lead[1]) * done;
        let after = (t - rel).max(0.0);
        // El brazo de la palanca barre el suelo: nadie se queda en medio.
        let inset = p.inset + if self.lever { 0.16 } else { 0.0 };
        let mut pos = at + (along * (lead + p.coast * (1.0 - (-after / 0.24).exp())) - out * (inset + 0.40 * ease(0.1, 0.8, after))) * tall;
        // Nunca se sale de la tarima.
        let r = pos.with_y(0.0).length();
        pos *= (4.18 / r).min(1.0);
        pos.y = DECK;
        // De frente, hacia lo que toca y otra vez de frente.
        let way = along * p.face.x + out * p.face.y;
        let (facing, rest) = (way.x.atan2(way.z), out.x.atan2(out.z));
        let turn = (facing - rest + PI).rem_euclid(TAU) - PI;
        let k = ease(0.0, 0.42 * p.wind, t);
        (pos, rest + turn * k * (1.0 - ease(0.35, 0.95, after)) - rest * ease(0.35, 0.95, after))
    }

    /// Las dos manos en el pomo, desde `root`.
    pub fn hands(&self, root: &Transform, from: f32, t: f32, tall: f32) -> Reach {
        let p = self.pull();
        let after = t - p.release();
        let w = ease(0.12 * p.wind, 0.42 * p.wind, t) * (1.0 - ease(0.0, 0.10, after));
        if w <= 0.0 {
            return Reach::default();
        }
        let moved = p.held(t.min(p.release()));
        let at = self.grip(from + moved, moved).0;
        let r = if self.lever { LEVER_R } else { KNOB_R };
        let right = root.rotation * Vec3::X;
        let to = (at - root.translation).with_y(0.0).normalize_or(Vec3::Z);
        // Una mano a cada lado, cruzadas respecto a la dirección en la que queda el pomo.
        let side = Vec3::Y.cross(to);
        let side = side * if side.dot(right) < 0.0 { -1.0 } else { 1.0 };
        let elbow = if self.style == 3 { Vec3::Y * 0.2 } else { Vec3::NEG_Y };
        Reach([1.0, -1.0].map(|s: f32| Grasp::world(root, at + side * s * (r + PALM * tall) - to * 0.03, elbow + right * s * 0.6, -side * s, w)))
    }
}

/// Medio grosor de una mano.
const PALM: f32 = 0.022;

// ---------------------------------------------------------------- Caras

/// Lo que le ha tocado a quien gira, que manda en cómo reacciona cada uno.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fate {
    /// Se lleva el bote entero.
    Jackpot,
    /// Medallas para su bolsillo.
    Prize,
    /// El bote sube, para quien se lo lleve.
    Pot,
    /// El bote se multiplica.
    Boom,
    /// Paga.
    Loss,
    /// Adiós a la mitad.
    Ruin,
    /// Nada de nada.
    Blank,
    /// Minijuego de todos.
    Fight,
    Duel,
    /// Al tambor dorado.
    Lucky,
}

impl Fate {
    pub fn of(s: Sector, mine: i64) -> Self {
        match s {
            Sector::Bank(_) => Fate::Pot,
            Sector::Times(_) => Fate::Boom,
            Sector::Win => Fate::Prize,
            Sector::Lose if mine == 0 => Fate::Blank,
            Sector::Lose => Fate::Loss,
            Sector::Half => Fate::Ruin,
            Sector::Lucky => Fate::Lucky,
            Sector::Battle | Sector::Versus => Fate::Fight,
            Sector::Duel => Fate::Duel,
        }
    }

    /// Cómo se lo toma quien ha girado.
    fn star(self) -> &'static [Anim] {
        use Act::*;
        use Anim::Act as A;
        match self {
            Fate::Jackpot => &[A(Jackpot)],
            Fate::Prize => &[A(Punch), Anim::Cheer, A(Punch)],
            Fate::Pot => &[A(Clap), A(Proud), A(Punch)],
            Fate::Boom => &[A(Punch), A(Awe), Anim::Party],
            Fate::Loss => &[A(Facepalm), A(Stomp), Anim::Sad],
            Fate::Ruin => &[A(Collapse)],
            Fate::Blank => &[A(Shrug), A(Facepalm)],
            Fate::Fight => &[A(Guard)],
            Fate::Duel => &[A(Dare)],
            Fate::Lucky => &[A(Jackpot), A(Awe)],
        }
    }

    /// Y los demás, que no siempre se alegran.
    fn crowd(self) -> &'static [Anim] {
        use Act::*;
        use Anim::Act as A;
        match self {
            Fate::Jackpot => &[A(Awe), A(Folded), A(Clap), A(Facepalm), A(Stomp)],
            Fate::Prize => &[A(Folded), A(Clap), A(Shrug), A(Facepalm), Anim::Think],
            Fate::Pot => &[A(Clap), Anim::Cheer, A(Ready(0)), A(Proud), A(Clap)],
            Fate::Boom => &[Anim::Party, A(Awe), A(Clap), Anim::Cheer, A(Ready(0))],
            Fate::Loss => &[A(Laugh), A(Clap), A(Shrug), A(Laugh), Anim::Think],
            Fate::Ruin => &[A(Laugh), A(Awe), A(Facepalm), A(Laugh), A(Cover)],
            Fate::Blank => &[A(Laugh), A(Clap), A(Shrug), Anim::Cheer],
            Fate::Fight => &[A(Guard), A(Ready(2)), A(Dare), A(Ready(1)), A(Punch)],
            Fate::Duel => &[Anim::Fright, A(Guard), A(Shrug), A(Folded), A(Nails)],
            Fate::Lucky => &[A(Awe), A(Folded), A(Clap), A(Plead), Anim::Think],
        }
    }
}

/// Lo que se hace mientras la rueda frena.
const TENSION: [Act; 6] = [Act::Peek, Act::Cross, Act::Cover, Act::Nails, Act::Plead, Act::Urge];

/// El gesto de una lista que le toca a alguien: los vecinos nunca coinciden si hay bastantes.
fn pick(list: &[Anim], who: usize, salt: usize) -> Anim {
    list[(who + salt) % list.len()]
}

/// Quien gira va variando: dos gestos distintos por giro, y otros en el siguiente.
fn nerves(spins: usize, late: bool) -> Act {
    let k = spins * 5 + spins / TENSION.len() * 2;
    TENSION[(k + if late { 2 + spins % 3 } else { 0 }) % TENSION.len()]
}

/// Lo que hace cada uno en este momento, si está quieto en su sitio.
fn mood(g: &Wheel, i: usize, best: &[usize]) -> Anim {
    use Anim::Act as A;
    let (mine, salt) = (i == g.turn, g.spins * 3);
    // Cada cual reacciona un poco antes o un poco después.
    let t = g.t - if mine { 0.0 } else { 0.07 + 0.13 * ((i * 5 + g.spins) % 4) as f32 };
    match g.step {
        Step::Round | Step::Intro => [Anim::Wave, Anim::Cheer, A(Act::Clap), A(Act::Proud)][(i + g.round) % 4],
        Step::Change => [A(Act::Awe), Anim::LookUp, A(Act::Clap), Anim::Cheer][(i + g.round) % 4],
        Step::Turn | Step::Lucky if mine => A(Act::Ready(g.cast.style as u8)),
        Step::Turn => pick(&[A(Act::Folded), Anim::Idle, A(Act::Clap), Anim::Think, A(Act::Proud), Anim::Idle], i, salt),
        Step::Lucky => pick(&[A(Act::Clap), A(Act::Folded), Anim::Cheer, A(Act::Plead), A(Act::Nails)], i, salt),
        Step::Spinning | Step::Luck => {
            let p = g.cast.pull();
            let k = (t - p.release()) / g.spin.free.max(0.1);
            // Al parar, el tambor dorado ya ha dicho lo que hay.
            if let (Step::Luck, Some(f), true) = (g.step, g.fate, k > 1.0) {
                return if mine { pick(f.star(), g.spins, 0) } else { pick(f.crowd(), i, salt) };
            }
            if mine {
                return A(if k < 0.38 { [Act::Dust, Act::Proud, Act::Urge][g.spins % 3] } else { nerves(g.spins, k > 0.70) });
            }
            if t < p.wind {
                pick(&[Anim::Idle, A(Act::Clap), A(Act::Urge), A(Act::Folded)], i, salt)
            } else if k < 0.36 {
                pick(&[Anim::Cheer, A(Act::Clap), A(Act::Urge), A(Act::Folded), Anim::Wave, A(Act::Proud)], i, salt)
            } else {
                A(TENSION[(i * 5 + g.spins + if k > 0.72 { 2 } else { 0 }) % TENSION.len()])
            }
        }
        Step::Result | Step::Choose | Step::Rival | Step::Launch => match g.fate {
            Some(f) if t >= 0.0 => if mine { pick(f.star(), g.spins, 0) } else { pick(f.crowd(), i, salt) },
            Some(_) => A(Act::Nails),
            None => Anim::Idle,
        },
        Step::After if g.winners.is_empty() => pick(&[A(Act::Shrug), A(Act::Facepalm), A(Act::Folded), Anim::Think], i, salt),
        Step::After if g.winners.contains(&i) => pick(&[A(Act::Jackpot), A(Act::Punch), Anim::Party], i, salt),
        Step::After => pick(&[A(Act::Clap), Anim::Sad, A(Act::Folded), A(Act::Facepalm), A(Act::Stomp)], i, salt),
        Step::Over => if best.get(i) == Some(&1) { A(Act::Jackpot) } else { pick(&[A(Act::Clap), Anim::Sad, A(Act::Clap), A(Act::Shrug)], i, salt) },
    }
}

// ---------------------------------------------------------------- En escena

/// Peana de luz de un jugador, que va con él.
#[derive(Component)]
pub struct Pad(pub usize);
/// Pila de medallas de un jugador, sobre su peana.
#[derive(Component)]
pub struct Heap(pub usize);
/// Dedos cruzados de un jugador: solo se ven cuando los cruza.
#[derive(Component)]
pub struct Fingers(usize);

/// Dónde aparta sus monedas quien tira.
const ASIDE: Vec3 = Vec3::new(2.75, DECK, 1.75);

/// Sitio de cada cual sobre la tarima: delante y en el centro, quien gira; los demás, detrás en
/// dos alas que dejan libre el hueco del medio.
pub fn spot(i: usize, turn: usize, n: usize) -> Vec3 {
    if i == turn {
        return FRONT;
    }
    // Puesto entre los que esperan, siempre en el mismo orden.
    let k = (i + n - turn - 1) % n;
    let (side, wing) = if k.is_multiple_of(2) { (-1.0, n / 2) } else { (1.0, (n - 1) / 2) };
    // De fuera adentro, en un arco abierto: cada cara en su columna y la del centro, libre.
    let u = if wing > 1 { (k / 2) as f32 / (wing - 1) as f32 } else { 0.5 };
    let tight = 0.15 * (4 - wing.min(4)) as f32;
    let x = (3.35 - tight) + (1.3 - 3.35 + 2.0 * tight) * u;
    Vec3::new(side * x, DECK, 0.28 * x * x - 2.9)
}

/// Lo ancho que es el cuadro por cada unidad de alto.
const WIDE_SCREEN: f32 = 16.0 / 9.0;

/// Contraplano de quien ha girado, apartado `gap` del centro: se le mira por el hueco entre
/// pomos y entre las dos alas del público, y todo se corre a la izquierda del marcador, más
/// cuantos más nombres tenga.
pub fn portrait(gap: f32, n: usize) -> (Vec3, Vec3, f32) {
    let (eye, fov) = (Vec3::new(3.0 * gap, 6.1, 11.4), 0.52f32);
    let shift = 0.19 * (0.4 + 0.1 * (n.max(2) - 2) as f32) * (fov * 0.5).tan() * WIDE_SCREEN;
    let far = eye.z + 1.0;
    (eye, Vec3::new(-0.26 * gap + shift * far, 5.49, -1.0), fov)
}

/// El final del giro: el puntero entero abajo, el sector y quien ha tirado, todo a la vez.
pub fn finish(gap: f32) -> (Vec3, Vec3, f32) {
    (Vec3::new(gap, 6.6, 18.6), Vec3::new(0.3 * gap, 2.7, 4.6), 0.66)
}

/// Los dedos cruzados de un jugador, uno por mano, colgados del antebrazo.
pub fn fingers(kit: &mut Kit, avatar: Entity, i: usize, spec: &AvatarSpec) {
    let c = if spec.is_michael() { Color::WHITE } else { hex(spec::SKINS[spec.skin as usize % spec::SKINS.len()]) };
    for hand in 0..2 {
        let mesh = kit.cached_kind("dedos cruzados", (hand * 1000) + spec.skin as usize + if spec.is_michael() { 500 } else { 0 }, || {
            let mut g = Geo::new();
            let side = if hand == 0 { 1.0 } else { -1.0 };
            for (z, x) in [(1.0f32, 0.010f32), (-1.0, -0.010)] {
                let base = Vec3::new(-side * 0.004, -0.275, z * 0.020);
                g.tex(Tex::Skin).capsule(base, base + Vec3::new(side * x, -0.125, -z * 0.044), 0.0165, 0.0135, c);
            }
            g
        });
        let toy = kit.mats.toy.clone();
        let e = kit.commands.spawn((Mesh3d(mesh), MeshMaterial3d(toy), Transform::IDENTITY, Visibility::Hidden, Fingers(i))).id();
        kit.commands.queue(move |world: &mut World| {
            let Some(arm) = world.get::<AvatarParts>(avatar).map(|p| p.joints[ELBOW + hand]) else { return };
            if let Ok(mut arm) = world.get_entity_mut(arm) {
                arm.add_child(e);
            }
        });
    }
}

/// Los jugadores: van a su sitio andando, tiran de la rueda y ponen la cara que toca.
#[allow(clippy::type_complexity)]
pub fn alive(
    time: Res<Time>,
    mut g: ResMut<Wheel>,
    session: Res<Session>,
    mut actors: Query<(&Actor, &mut Transform, &mut AvatarAnim, &mut Reach), (Without<Pad>, Without<Heap>)>,
    mut pads: Query<(&Pad, &mut Transform), Without<Heap>>,
    mut heaps: Query<(&Heap, &mut Transform)>,
    mut fingers: Query<(&Fingers, &mut Visibility)>,
) {
    let (dt, n) = (time.delta_secs(), g.money.medals.len());
    if n == 0 {
        return;
    }
    for (h, mut t) in &mut heaps {
        let k = g.money.medals.get(h.0).map_or(0.0, |m| (*m as f32 / 2600.0).powf(0.6)).clamp(0.02, 2.2);
        t.scale.y += (k - t.scale.y) * (dt * 5.0).min(1.0);
        // Quien tira aparta sus monedas, que para eso se necesitan los dos pies.
        let away = h.0 == g.turn && matches!(g.step, Step::Turn | Step::Spinning | Step::Result | Step::Lucky | Step::Luck);
        let base = pads.iter().find(|p| p.0.0 == h.0).map_or(Vec3::ZERO, |p| p.1.translation);
        // Las del ala derecha, por dentro: por fuera pasan los pomos.
        let goal = if away { ASIDE - base } else { Vec3::new(if base.x > 0.5 { -0.78 } else { 0.78 }, 0.0, 0.05) };
        let k = if away && g.step != Step::Turn { 1.0 } else { (dt * 4.0).min(1.0) };
        let step = (goal - t.translation) * k;
        t.translation += step;
    }
    let best = places_by(&g.money.medals);
    let mut ready = false;
    for (a, mut at, mut anim, mut reach) in &mut actors {
        let i = a.0;
        let mine = i == g.turn;
        let tall = SIZE * session.players.get(i).map_or(1.0, |p| p.spec.scale());
        let spinning = matches!(g.step, Step::Spinning | Step::Luck);
        reach.set_if_neq(Reach::default());
        if mine && spinning && g.t < g.cast.pull().release() + FOLLOW {
            // Manos a la obra: el cuerpo va a la par de la rueda, al milímetro.
            let (p, t) = (g.cast.pull(), g.t);
            let (pos, yaw) = g.cast.stand(g.spin.from, t, tall);
            (at.translation, at.rotation) = (pos, Quat::from_rotation_y(yaw));
            *reach = g.cast.hands(&at, g.spin.from, t, tall);
            let k = if t < p.wind { t / p.wind } else if t < p.release() { 1.0 + (t - p.wind) / p.heave } else { 2.0 + (t - p.release()) / FOLLOW };
            anim.play_at(Anim::Act(Act::Tug(g.cast.style as u8)), k);
        } else {
            let grab = mine && matches!(g.step, Step::Turn | Step::Lucky);
            let (goal, face) = if grab {
                g.cast.stand(if g.cast.lever { g.small } else { g.angle }, 0.0, tall)
            } else {
                let goal = spot(i, g.turn, n) + if mine { Vec3::X * g.cast.gap } else { Vec3::ZERO };
                // Los demás, medio vueltos hacia quien gira.
                let to = FRONT - goal;
                (goal, if mine { 0.0 } else { to.x.atan2(to.z) * 0.35 })
            };
            let way = goal - at.translation;
            let far = way.length();
            // Al ir a tirar corre; para volver a su sitio, sin prisas.
            let pace = if grab { if g.cast.eager { 8.5 } else { 4.2 } } else if spinning { 2.2 } else { 3.4 };
            if far > 0.02 {
                at.translation += way * ((pace + far) * dt / far).min(1.0);
            }
            ready |= grab && far < 0.08;
            let yaw = if far > 0.25 { way.x.atan2(way.z) } else { face };
            at.rotation = at.rotation.slerp(Quat::from_rotation_y(yaw), (dt * 9.0).min(1.0));
            anim.play(if far > 0.25 { if pace < 3.0 { Anim::Act(Act::Walk) } else { Anim::Run } } else { mood(&g, i, &best) });
        }
        if let Some((_, mut p)) = pads.iter_mut().find(|p| p.0.0 == i) {
            p.translation = at.translation;
        }
        let crossed = anim.now() == Anim::Act(Act::Cross);
        for (_, mut seen) in fingers.iter_mut().filter(|f| f.0.0 == i) {
            seen.set_if_neq(if crossed { Visibility::Inherited } else { Visibility::Hidden });
        }
    }
    if g.cast.ready != ready {
        g.cast.ready = ready;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Mientras hay manos, la rueda sale de parada, cede un poco y acaba a la velocidad de suelta.
    #[test]
    fn hands_and_wheel_start_together() {
        for p in PULLS {
            assert_eq!(p.held(0.0), 0.0);
            assert!((p.held(p.wind) + p.back).abs() < 1e-4 && (p.held(p.release()) - p.arc + p.back).abs() < 1e-4);
            let h = 1e-3;
            assert!((p.held(p.wind + h) - p.held(p.wind)) / h < 0.2, "arranca de golpe");
            let v = (p.held(p.release()) - p.held(p.release() - h)) / h;
            assert!((v - p.speed).abs() < 0.1, "suelta a {v} y no a {}", p.speed);
        }
    }

    /// El pomo elegido siempre pasa por delante, y nadie se sale de la tarima ni da saltos.
    #[test]
    fn the_pull_happens_in_front() {
        for style in 0..PULLS.len() {
            for i in 0..60 {
                let from = i as f32 * 0.21;
                for lever in [false, true] {
                    let c = Turn::with(style, lever, from, SIZE);
                    let (mut last, rel) = (c.stand(from, 0.0, SIZE).0, c.pull().release());
                    for k in 0..=80 {
                        let t = k as f32 * 0.03;
                        let (at, yaw) = c.stand(from, t, SIZE);
                        assert!(at.with_y(0.0).length() < 4.2 && at.z > 1.2, "{style}: {at}");
                        assert!(at.distance(last) < 0.75 && yaw.is_finite(), "{style} en {t}: salta de {last} a {at}");
                        last = at;
                    }
                    let (a, b) = (c.grip(from, 0.0).0, c.grip(from + c.pull().held(rel), c.pull().held(rel)).0);
                    assert!(a.x > 0.0 && b.x < 0.0, "{style}: de {a} a {b}");
                }
            }
        }
    }

    /// Las palmas, pegadas a lo que mueven desde que lo cogen hasta que lo sueltan, con cualquier
    /// tirón y cualquier talla, en la rueda y en la palanca.
    #[test]
    fn palms_stay_on_what_they_move() {
        for style in 0..PULLS.len() {
            for from in [0.0, 0.13, 0.31, 0.5] {
                for (lever, r) in [(false, KNOB_R), (true, LEVER_R)] {
                    for (girl, scale) in [(true, 0.84), (false, 0.84), (true, 1.0), (false, 1.16)] {
                        let c = Turn::with(style, lever, from, SIZE * scale);
                        let p = c.pull();
                        for i in 0..=24 {
                            let t = p.wind * 0.45 + (p.release() - p.wind * 0.45) * i as f32 / 24.0;
                            let (pos, yaw) = c.stand(from, t, SIZE * scale);
                            let root = Transform { translation: pos, rotation: Quat::from_rotation_y(yaw), scale: Vec3::splat(SIZE) };
                            let k = if t < p.wind { t / p.wind } else { 1.0 + (t - p.wind) / p.heave };
                            let reach = c.hands(&root, from, t, SIZE * scale);
                            let ball = c.grip(from + p.held(t), p.held(t)).0;
                            for h in crate::avatar::drama::palms(Act::Tug(style as u8), k, &reach, girl, scale) {
                                let gap = root.transform_point(h).distance(ball) - r;
                                assert!((-0.02..0.08).contains(&gap), "tirón {style}, palanca {lever}, talla {scale}, {t}: a {gap}");
                            }
                        }
                    }
                }
            }
        }
    }

    /// Punto de la escena en la pantalla, de −1 a 1 en los dos ejes.
    fn seen((eye, look, fov): (Vec3, Vec3, f32), p: Vec3) -> Vec2 {
        let q = Transform::from_translation(eye).looking_at(look, Vec3::Y).rotation.inverse() * (p - eye);
        let half = (fov * 0.5).tan();
        Vec2::new(q.x / (-q.z * half * WIDE_SCREEN), q.y / (-q.z * half))
    }

    /// En el plano del resultado se ven todas las caras: dentro de cuadro, a la izquierda del
    /// marcador y sin que las tape quien ha girado ni las unas a las otras.
    #[test]
    fn every_face_is_seen_in_the_portrait() {
        for n in 2..=8 {
            for m in -10..=10 {
                let gap = 1.25 * m as f32 / 10.0 * 0.775;
                let view = portrait(gap, n);
                let star = seen(view, FRONT + Vec3::new(gap, 2.2, 0.0));
                let mut xs: Vec<f32> = (1..n).map(|i| seen(view, spot(i, 0, n) + Vec3::Y * 2.2)).inspect(|p| assert!(p.y.abs() < 0.55, "{n}: {p}")).map(|p| p.x).collect();
                xs.sort_by(f32::total_cmp);
                let board = 994.0 / 640.0 - 1.0;
                assert!(xs[0] > -0.94 && xs[xs.len() - 1] < if n > 4 { board - 0.05 } else { 0.85 }, "{n}, hueco {gap}: {xs:?}");
                assert!(xs.windows(2).all(|w| w[1] - w[0] > 0.085), "{n}, hueco {gap}: {xs:?}");
                assert!(xs.iter().all(|x| (x - star.x).abs() > 0.10), "{n}, hueco {gap}: {xs:?} y {star}");
            }
        }
    }

    /// Al abrirse la cámara, el puntero cabe entero y no llega a las letras del sector.
    #[test]
    fn the_pointer_is_whole_and_clear_of_the_text() {
        for m in -10..=10 {
            let gap = 0.097 * m as f32;
            let view = finish(gap);
            let (tip, foot) = spin_stage::pointer_ends();
            assert!(seen(view, foot).y > -0.98, "pie en {}", seen(view, foot));
            assert!(seen(view, tip).y < seen(view, spin_stage::text_foot()).y, "la punta pisa las letras");
            assert!(seen(view, FRONT + Vec3::new(gap, 3.1, 0.0)).y < 0.98);
        }
    }

    /// Dos giros seguidos nunca se viven igual, y los vecinos no hacen lo mismo.
    #[test]
    fn there_is_variety() {
        for s in 0..60 {
            assert_ne!(nerves(s, false), nerves(s, true));
            assert_ne!(nerves(s, false), nerves(s + 1, false));
        }
        assert!((0..12).map(|s| nerves(s, false)).fold(vec![], |mut v, a| { if !v.contains(&a) { v.push(a); } v }).len() == TENSION.len());
        let mut last = 0;
        for _ in 0..40 {
            let c = Turn::new(last, false, 1.0, SIZE);
            assert_ne!(c.style, last);
            last = c.style;
        }
        for f in [Fate::Jackpot, Fate::Prize, Fate::Pot, Fate::Boom, Fate::Loss, Fate::Ruin, Fate::Blank, Fate::Fight, Fate::Duel, Fate::Lucky] {
            assert!(!f.star().is_empty() && f.crowd().len() >= 4);
        }
    }
}
