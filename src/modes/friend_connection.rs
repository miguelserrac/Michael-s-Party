//! Test de la amistad: cinco preguntas en secreto, un minijuego en pareja y una nota de 0 a 100.
//! Todo pasa ante un gran corazón que late, con un marco de bombillas que hace de medidor.

use super::*;
use crate::input::{KEYS, Pick};
use crate::minigames::decor::*;
use crate::minigames::{Rank, Ttl};
use crate::network::{PhoneView, PhoneViews, Section};
use crate::sky::{Look, Mood};
use crate::storage::{Records, improve};

// ---------------------------------------------------------------- Reglas

/// Una pregunta: el texto y sus opciones, con el dibujo que se ve en el móvil.
struct Quiz {
    text: &'static str,
    options: &'static [(&'static str, &'static str)],
}

/// La bolsa de 17: nueve de dos opciones, cuatro de tres y cuatro de cuatro.
const BAG: [Quiz; 17] = [
    Quiz { text: "Vacaciones pagadas. ¿Adónde vais?", options: &[("A la playa", "🏖️"), ("A la montaña", "🏔️")] },
    Quiz { text: "La tortilla de patatas, ¿cómo va?", options: &[("Con cebolla", "🧅"), ("Sin cebolla", "🥔")] },
    Quiz { text: "Hay nieve hasta las rodillas. Tú te pides…", options: &[("Esquís", "⛷️"), ("Snowboard", "🏂")] },
    Quiz { text: "¿Cuándo funcionas de verdad?", options: &[("De madrugón", "🌅"), ("De madrugada", "🌙")] },
    Quiz { text: "Hay una araña en el baño. ¿Qué haces?", options: &[("La saco yo", "🦸"), ("Me mudo", "🏃")] },
    Quiz { text: "Suena tu canción en una boda. ¿Dónde estás?", options: &[("En la pista", "💃"), ("En el bufé", "🍤")] },
    Quiz { text: "El papel higiénico cuelga…", options: &[("Por delante", "🧻"), ("Por detrás", "🙃")] },
    Quiz { text: "Cine en casa. ¿De qué son las palomitas?", options: &[("Saladas", "🍿"), ("Dulces", "🍬")] },
    Quiz { text: "Adoptáis una mascota. ¿Cuál?", options: &[("Un perro", "🐶"), ("Un gato", "🐱")] },
    Quiz { text: "Coges la mochila y sales. ¿Hacia dónde?", options: &[("Al norte", "🧭"), ("Al sur", "🌞"), ("Donde haya wifi", "📶")] },
    Quiz { text: "Piña en la pizza. ¿Veredicto?", options: &[("Que venga más", "🍍"), ("Ni hablar", "🙅"), ("Si invitan, sí", "🤝")] },
    Quiz { text: "Os perdéis en el monte. ¿Tu plan?", options: &[("Mirar el mapa", "🗺️"), ("Seguir a una cabra", "🐐"), ("Gritar muy fuerte", "📣")] },
    Quiz { text: "El grupo del móvil echa humo. ¿Y tú?", options: &[("Contesto a todo", "💬"), ("Mando memes", "😹"), ("Lo silencio", "🔕")] },
    Quiz { text: "Te regalan un superpoder. ¿Cuál quieres?", options: &[("Volar", "🦅"), ("Ser invisible", "👻"), ("Parar el tiempo", "⏱️"), ("Hablar con bichos", "🦜")] },
    Quiz { text: "Falta gente para el fútbol. ¿Dónde te pones?", options: &[("En la portería", "🧤"), ("En defensa", "🛡️"), ("En el centro", "🎯"), ("En la delantera", "⚽")] },
    Quiz { text: "Isla desierta y un solo objeto. ¿Qué te llevas?", options: &[("Un buen libro", "📖"), ("Una hamaca", "😴"), ("Una navaja", "🔪"), ("Mi almohada", "🛏️")] },
    Quiz { text: "Hoy cocináis en casa. ¿Qué cae?", options: &[("Pasta", "🍝"), ("Tacos", "🌮"), ("Sushi", "🍣"), ("Pedimos algo", "🛵")] },
];

/// Preguntas de una partida.
const ROUNDS: usize = 5;
/// Opciones de cada una…
const SIZES: [usize; ROUNDS] = [2, 2, 2, 3, 4];
/// …y lo que vale coincidir.
const WORTH: [u32; ROUNDS] = [8, 8, 8, 14, 20];

type Answers = [[Option<u8>; ROUNDS]; 2];

fn matched(a: &Answers, k: usize) -> bool {
    a[0][k].is_some() && a[0][k] == a[1][k]
}

/// Puntos de las preguntas: 58 como mucho.
fn quiz_points(a: &Answers) -> u32 {
    (0..ROUNDS).filter(|k| matched(a, *k)).map(|k| WORTH[k]).sum()
}

pub fn rank_points(r: Rank) -> u32 {
    match r {
        Rank::A => 42,
        Rank::B => 30,
        Rank::C => 18,
        Rank::D => 0,
    }
}

fn title(score: u32) -> &'static str {
    match score {
        100.. => "Mejores amigos",
        90.. => "Uña y carne",
        80.. => "Tal para cual",
        60.. => "Amigos",
        40.. => "Compinches",
        20.. => "Cordiales",
        1.. => "Desconocidos",
        0 => "De mundos distintos",
    }
}

/// Lo que se le dice a la pareja con cada título.
fn verdict(score: u32) -> &'static str {
    match score {
        100.. => "Ni ensayando. ¿Compartís cerebro?",
        90.. => "Os acabáis las frases y las patatas",
        80.. => "Hechos con el mismo molde",
        60.. => "De los que se llaman sin motivo",
        40.. => "Para una travesura, los mejores",
        20.. => "Os saludáis en el ascensor",
        1.. => "¿Os han presentado ya?",
        0 => "Ni en el mismo sistema solar",
    }
}

/// Saca cinco preguntas con las opciones que tocan, dejando para el final las ya vistas.
fn draw(used: &mut Vec<usize>, rng: &mut impl Rng) -> [usize; ROUNDS] {
    let mut picked: Vec<usize> = vec![];
    for size in SIZES {
        let of = |k: &usize| BAG[*k].options.len() == size;
        let free = |used: &[usize], picked: &[usize]| (0..BAG.len()).filter(of).filter(|k| !used.contains(k) && !picked.contains(k)).collect::<Vec<_>>();
        let mut left = free(used, &picked);
        if left.is_empty() {
            used.retain(|k| !of(k));
            left = free(used, &picked);
        }
        picked.push(left[rng.random_range(0..left.len())]);
    }
    used.extend(&picked);
    std::array::from_fn(|k| picked[k])
}

// ---------------------------------------------------------------- Partida

/// Lo que hay para contestar, y lo que se espera a quien ya dejó pasar una.
const LIMIT: f32 = 20.0;
const NAP: f32 = 9.0;
/// Con una sola tecla se pulsa tantas veces como el número de la opción, y se espera esto.
const SETTLE: f32 = 1.4;

#[derive(Clone, Copy, Debug, PartialEq, Default)]
enum Step {
    #[default]
    Intro,
    Ask,
    Locked,
    /// Se anuncia el minijuego.
    Together,
    Launch,
    /// Las respuestas de los dos, una a una.
    Reveal,
    Rank,
    /// Redoble y título.
    Title,
    Table,
}

#[derive(Resource, Default)]
pub struct Friends {
    ask: [usize; ROUNDS],
    answers: Answers,
    /// Contestó el azar.
    forced: [[bool; ROUNDS]; 2],
    /// Pulsaciones de una sola tecla y cuánto hace de la última.
    taps: [(usize, f32); 2],
    due: [f32; 2],
    asleep: [bool; 2],
    q: usize,
    rank: Option<Rank>,
    /// Lo que marca el corazón y lo que tiene que marcar.
    meter: f32,
    goal: f32,
    record: bool,
    used: Vec<usize>,
    step: Step,
    t: f32,
}

impl Friends {
    fn new(mut used: Vec<usize>, rng: &mut impl Rng) -> Self {
        Self { ask: draw(&mut used, rng), used, ..default() }
    }

    fn go(&mut self, s: Step) {
        (self.step, self.t) = (s, 0.0);
    }

    fn quiz(&self, k: usize) -> &'static Quiz {
        &BAG[self.ask[k]]
    }

    fn option(&self, i: usize, k: usize) -> &'static str {
        self.answers[i][k].map_or("—", |a| self.quiz(k).options[a as usize].0)
    }

    fn total(&self) -> u32 {
        quiz_points(&self.answers) + self.rank.map_or(0, rank_points)
    }

    fn done(&self, i: usize) -> bool {
        self.answers[i][self.q].is_some()
    }

    fn limit(&self) -> f32 {
        if (0..2).all(|i| self.asleep[i] || self.done(i)) { NAP } else { LIMIT }
    }

    /// Momento en que se destapa cada cosa de la pregunta actual: respuestas y veredicto. Las
    /// últimas, que valen más, se hacen de rogar.
    fn beats(&self) -> [f32; 3] {
        let slow = 1.0 + 0.16 * self.q.saturating_sub(2) as f32;
        [0.9, 2.3 * slow, 2.3 * slow + 0.5]
    }

    /// Preguntas cuyo resultado ya se ha visto.
    fn seen(&self) -> usize {
        match self.step {
            Step::Reveal => self.q + (self.t >= self.beats()[2]) as usize,
            Step::Rank | Step::Title | Step::Table => ROUNDS,
            _ => 0,
        }
    }
}

// ---------------------------------------------------------------- Escena

/// El corazón de la escena y cada uno de los pequeños que laten con él.
#[derive(Component)]
struct Beat(Vec3);
/// Bombilla del medidor, por orden.
#[derive(Component)]
struct Bulb(usize);
/// Globo que se mece: sitio y fase.
#[derive(Component)]
struct Bob(Vec3, f32);
/// Pétalo que cae y vuelve a empezar.
#[derive(Component)]
struct Petal(f32);

const BULBS: usize = 50;
const LIT: Color = hex(0xffe04a);
const HEART: Vec3 = Vec3::new(0.0, 3.55, -2.3);
const ROSE: Color = hex(0xff4d7e);

/// Corazón mullido, de frente a +Z.
pub fn puffy(size: f32, depth: f32, c: Color) -> Geo {
    let mut g = Geo::new();
    swell(&mut g, size, depth, c);
    g
}

fn swell(g: &mut Geo, size: f32, depth: f32, c: Color) {
    g.surface(72, 26, true, |u, v| {
        let (t, b) = (-u * TAU, (v - 0.5) * std::f32::consts::PI);
        let p = Vec2::new(16.0 * t.sin().powi(3), 13.0 * t.cos() - 5.0 * (2.0 * t).cos() - 2.0 * (3.0 * t).cos() - (4.0 * t).cos() + 2.0) / 17.0;
        // Hacia el centro el contorno se redondea: así no queda una arista de arriba abajo.
        let c = b.cos().max(0.0);
        let p = (p.normalize_or_zero() * 0.72).lerp(p, c * c);
        (p * size * c.powf(0.62)).extend(depth * b.sin())
    }, |p, n| mix(darken(c, 0.2), lighten(c, 0.22), (0.45 + 0.3 * p.y / size + 0.3 * n.y).clamp(0.0, 1.0)));
}

/// Sitio de cada pedestal.
fn spot(i: usize) -> Vec3 {
    Vec3::new(if i == 0 { -3.25 } else { 3.25 }, 0.86, 0.7)
}

fn stand_at(i: usize) -> Transform {
    Transform::from_translation(spot(i)).with_rotation(Quat::from_rotation_y(if i == 0 { 0.32 } else { -0.32 })).with_scale(Vec3::splat(1.18))
}

/// Jardín del amor: terraza de azulejo, arco de rosas, setos, corazones podados y colinas.
fn garden(kit: &mut Kit) -> Vec<Entity> {
    let colors = [PLAYER_COLORS[0], PLAYER_COLORS[1]];
    vec![kit.scenery("amistad: jardín", 0, || {
        let mut g = Geo::new();
        ground(&mut g, Tex::Grass, -0.16, 90.0, hex(0x8fd06a));
        hills(&mut g, Tex::Grass, -1.0, -44.0, hex(0x9ad67c));
        grove(&mut g, 46, 11, [-34.0, 34.0, -34.0, -11.0], 2.1, false, |p| p.x.abs() < 3.0 && p.y > -16.0);
        // Terraza de dos escalones, con un anillo de corazones de piedra.
        g.tex(Tex::Masonry).cylinder(Vec3::Y * -0.3, 9.6, 0.2, 0.05, hex(0xf3dccb));
        g.cylinder(Vec3::Y * -0.14, 8.9, 0.14, 0.05, hex(0xfbeadd));
        g.tex(Tex::Tiles).disc(Vec3::Y * 0.008, 8.5, hex(0xffe9ec));
        g.tex(Tex::Plain).torus(Vec3::Y * 0.0, 8.5, 0.07, hex(0xe9a7b4));
        let flat = Quat::from_rotation_x(-TAU / 4.0);
        for k in 0..26 {
            let a = k as f32 / 26.0 * TAU;
            let at = Transform::from_xyz(a.sin() * 7.8, 0.014, a.cos() * 7.8).with_rotation(Quat::from_rotation_y(a + TAU / 2.0) * flat);
            g.tex(Tex::Plain).prism(&heart_outline(0.36), 0.02, at, if k % 2 == 0 { hex(0xff8fa8) } else { hex(0xffc2cf) });
        }
        // Alfombra en forma de corazón que une los dos pedestales.
        g.tex(Tex::Velvet).prism(&heart_outline(3.5), 0.04, Transform::from_xyz(0.0, 0.02, 1.9).with_rotation(flat), hex(0xe8446f));
        g.prism(&heart_outline(3.05), 0.05, Transform::from_xyz(0.0, 0.024, 1.9).with_rotation(flat), hex(0xff6f92));
        // Pedestales de cada jugador.
        for (i, c) in colors.into_iter().enumerate() {
            let p = spot(i) * Vec3::new(1.0, 0.0, 1.0);
            g.tex(Tex::Masonry).cylinder(p, 1.35, 0.3, 0.05, hex(0xfff2e6));
            g.tex(Tex::Plain).cylinder(p + Vec3::Y * 0.3, 1.12, 0.38, 0.05, c);
            g.tex(Tex::Masonry).cylinder(p + Vec3::Y * 0.68, 1.2, 0.12, 0.05, hex(0xfff2e6));
            g.tex(Tex::Velvet).cylinder(p + Vec3::Y * 0.8, 1.0, 0.055, 0.02, lighten(c, 0.35));
            for k in 0..12 {
                let a = k as f32 / 12.0 * TAU;
                let at = Transform::from_translation(p + Vec3::new(a.sin() * 1.13, 0.49, a.cos() * 1.13)).with_rotation(Quat::from_rotation_y(a));
                g.tex(Tex::Plain).prism(&heart_outline(0.15), 0.07, at, Color::WHITE);
            }
        }
        // Peana del corazón, con gradas y su lazo de flores.
        let base = HEART * Vec3::new(1.0, 0.0, 1.0);
        for (r, y, h) in [(2.1, 0.0, 0.28), (1.55, 0.28, 0.28), (0.95, 0.56, 0.34)] {
            g.tex(Tex::Masonry).cylinder(base + Vec3::Y * y, r, h, 0.06, hex(0xfff2e6));
        }
        g.tex(Tex::Plain).lathe(base + Vec3::Y * 0.9, &[(0.5, 0.0), (0.3, 0.25), (0.22, 0.6), (0.34, 0.85), (0.0, 0.95)], 28, hex(0xf5c25a));
        for k in 0..22 {
            let a = k as f32 / 22.0 * TAU;
            g.append(&crate::props::flowers([hex(0xff7fa5), Color::WHITE, hex(0xffc94a)][k % 3], k as f32), put(base.x + a.sin() * 1.84, 0.28, base.z + a.cos() * 1.84, a, 1.15));
        }
        // Arco de rosas: celosía, hojas y flores.
        let arch = |k: f32| {
            // De un pie al otro: poste, medio punto y poste.
            let (r, foot) = (4.75, 3.1);
            if k < 0.2 { Vec3::new(-r, foot * k / 0.2, -3.5) } else if k > 0.8 { Vec3::new(r, foot * (1.0 - k) / 0.2, -3.5) } else {
                let a = std::f32::consts::PI * (1.0 - (k - 0.2) / 0.6);
                Vec3::new(a.cos() * r, foot + a.sin() * 3.75, -3.5)
            }
        };
        for z in [-0.28f32, 0.28] {
            g.tex(Tex::Wood).tube(&(0..=48).map(|k| arch(k as f32 / 48.0) + Vec3::Z * z).collect::<Vec<_>>(), 0.075, Color::WHITE);
        }
        for k in 0..86 {
            let p = arch((k as f32 + 0.5) / 86.0);
            let j = |n: usize| dice(k * 5 + n) - 0.5;
            g.tex(Tex::Leaf).ellipsoid_res(p + Vec3::new(j(0) * 0.3, j(1) * 0.3, j(2) * 0.4), Vec3::splat(0.27 + 0.12 * dice(k + 9)), mix(hex(0x4f9f45), hex(0x86c95a), dice(k)), 10, 7);
            for n in 0..2 {
                let c = [hex(0xff5f8c), hex(0xffa9c0), hex(0xfff4f0), hex(0xe83a63)][(k + n * 3) % 4];
                let at = p + Vec3::new(j(3 + n) * 0.62, j(5 + n) * 0.5, 0.33 + 0.1 * j(7));
                g.tex(Tex::Cloth).ellipsoid_res(at, Vec3::new(0.125, 0.125, 0.09), c, 9, 6);
                g.ellipsoid_res(at + Vec3::Z * 0.06, Vec3::splat(0.062), darken(c, 0.14), 7, 5);
            }
        }
        // Setos con flores alrededor, y delante dos macizos que enmarcan la vista.
        for k in 0..40 {
            let a = 1.02 + k as f32 / 39.0 * 4.24;
            let at = Vec3::new(a.sin() * 8.5, 0.0, a.cos() * 8.5);
            g.append(&crate::props::bush(mix(hex(0x4a9a45), hex(0x7cc254), dice(k + 50)), k as f32), put(at.x, 0.0, at.z, a, 2.1));
            if k % 2 == 0 {
                g.append(&crate::props::flowers([hex(0xff8fb0), hex(0xfff0f4), hex(0xffd257), hex(0xb48aff)][k / 2 % 4], k as f32), put(at.x * 0.93, 0.0, at.z * 0.93, a, 2.0));
            }
        }
        for s in [-1.0f32, 1.0] {
            for k in 0..9 {
                let (x, z) = (s * (4.6 + 0.42 * k as f32), 5.5 - 0.42 * k as f32 + 0.5 * dice(k));
                g.append(&crate::props::flowers([hex(0xff6f98), hex(0xffd257), hex(0xffffff)][k % 3], k as f32 * s), put(x, 0.0, z, 0.0, 2.6 + dice(k + 5)));
            }
            // Setos podados en forma de corazón, en su macetón.
            g.tex(Tex::Masonry).lathe(Vec3::new(s * 6.7, 0.0, -1.2), &[(0.42, 0.0), (0.5, 0.1), (0.62, 0.62), (0.7, 0.66), (0.7, 0.78), (0.0, 0.76)], 24, hex(0xf0c9a8));
            g.tex(Tex::Bark).capsule(Vec3::new(s * 6.7, 0.7, -1.2), Vec3::new(s * 6.7, 1.5, -1.2), 0.1, 0.08, hex(0x8a6848));
            let mut top = Geo::new();
            top.tex(Tex::Leaf);
            swell(&mut top, 1.05, 0.55, hex(0x5cb04c));
            g.append(&top, Transform::from_xyz(s * 6.7, 2.4, -1.2).with_rotation(Quat::from_rotation_y(-s * 0.35)));
            g.append(&lamp_post(), put(s * 8.0, 0.0, 2.0, 0.0, 1.25));
            g.append(&bench(), put(s * 6.6, 0.0, 1.9, -s * 0.95, 1.15));
            string_lights(&mut g, Vec3::new(s * 4.75, 4.7, -3.4), Vec3::new(s * 8.0, 4.2, 2.0), 0.55);
        }
        g
    })]
}

/// El corazón con su medidor alrededor.
fn heart(kit: &mut Kit) -> Vec<Entity> {
    let toy = kit.mats.toy.clone();
    let big = kit.cached("corazón gigante", || puffy(2.0, 0.85, ROSE));
    let e = kit.commands.spawn((Mesh3d(big), MeshMaterial3d(toy), Transform::from_translation(HEART), Beat(Vec3::ONE))).id();
    let mut frame = Geo::new();
    let rim: Vec<Vec3> = heart_outline(2.62).iter().chain(heart_outline(2.62).first()).map(|p| HEART + Vec3::new(p.x, p.y + 0.02, -0.35)).collect();
    frame.tex(Tex::Plain).tube(&rim, 0.19, hex(0xb8285a));
    let mut all = vec![e, kit.toy(frame, Transform::IDENTITY)];
    let ball = kit.ball();
    let (dark, lit) = (kit.paint(hex(0x7d2147), false), kit.paint(LIT, true));
    // Media silueta, de la punta de abajo al hoyuelo, a pasos iguales.
    let side = &heart_outline(2.62)[..=20];
    let long: f32 = side.windows(2).map(|w| w[0].distance(w[1])).sum();
    let along = |mut d: f32| {
        for w in side.windows(2).rev() {
            let l = w[0].distance(w[1]);
            if d <= l {
                return w[1].lerp(w[0], d / l);
            }
            d -= l;
        }
        side[0]
    };
    for k in 0..BULBS {
        // Por los dos lados a la vez. La punta la tapa la peana: se empieza algo más arriba.
        let p = along(long * (0.1 + 0.88 * (k / 2) as f32 / (BULBS / 2 - 1) as f32)) * Vec2::new(if k % 2 == 0 { 1.0 } else { -1.0 }, 1.0);
        all.push(kit.commands.spawn((Mesh3d(ball.clone()), MeshMaterial3d(if k % 4 < 2 { lit.clone() } else { dark.clone() }), Transform::from_translation(HEART + p.extend(-0.16)).with_scale(Vec3::splat(0.13)), NotShadowCaster, Bulb(k))).id());
    }
    all
}

/// Globos de corazón, atados o a su aire, y pétalos.
fn floating(kit: &mut Kit) -> Vec<Entity> {
    let toy = kit.mats.toy.clone();
    let mut all = vec![];
    for (k, (x, y, z)) in [(-6.3f32, 4.7f32, -3.4f32), (-7.3, 5.6, -4.6), (-5.6, 6.2, -5.2), (6.3, 4.9, -3.6), (7.4, 5.5, -4.4), (5.7, 6.4, -5.4), (-10.5, 7.0, -9.0), (11.0, 7.6, -10.0)].into_iter().enumerate() {
        let c = [hex(0xff6f98), hex(0xffc94a), hex(0x8f7bff), hex(0xff8a5c), hex(0x4fc3e8), hex(0xff5f8c)][k % 6];
        let m = kit.cached_kind("globo corazón", k % 6, || {
            let mut g = puffy(0.62, 0.32, c);
            g.cone(Vec3::Y * -0.62, 0.07, 0.12, darken(c, 0.2));
            g.tube(&(0..=8).map(|j| Vec3::new(0.05 * (j as f32 * 0.9).sin(), -0.6 - j as f32 * 0.24, 0.0)).collect::<Vec<_>>(), 0.012, Color::WHITE);
            g
        });
        let at = Vec3::new(x, y, z);
        all.push(kit.commands.spawn((Mesh3d(m), MeshMaterial3d(toy.clone()), Transform::from_translation(at), Bob(at, k as f32 * 1.7))).id());
    }
    let ball = kit.ball();
    for k in 0..34 {
        let m = kit.paint([hex(0xff9db6), hex(0xffd3de), hex(0xffffff)][k % 3], false);
        let at = Vec3::new(dice(k) * 17.0 - 8.5, dice(k + 40) * 7.0, dice(k + 80) * 9.0 - 5.0);
        all.push(kit.commands.spawn((Mesh3d(ball.clone()), MeshMaterial3d(m), Transform::from_translation(at).with_scale(Vec3::new(0.085, 0.014, 0.055)), NotShadowCaster, Petal(k as f32))).id());
    }
    all
}

const EYE: Vec3 = Vec3::new(0.0, 3.35, 12.6);
const LOOK: Vec3 = Vec3::new(0.0, 2.65, -0.6);
/// Con un cartel arriba, desde más atrás y mirando más alto: el corazón queda entero debajo.
const FAR: (Vec3, Vec3) = (Vec3::new(0.0, 3.9, 15.0), Vec3::new(0.0, 3.4, -0.6));

fn setup(mut s: Stage, mut g: ResMut<Friends>, mut mood: ResMut<Mood>) {
    if std::mem::take(&mut s.party.fresh) {
        let used = std::mem::take(&mut g.used);
        *g = Friends::new(used, &mut rand::rng());
    }
    mood.cut(Look::DAY);
    let root = s.root();
    let kit = &mut s.kit;
    let mut kids = crate::sky::spawn(kit, hex(0xe2f2ff), hex(0x4aa6f5));
    kids.extend(garden(kit));
    kids.extend(heart(kit));
    kids.extend(floating(kit));
    kit.adopt(root, &kids);
    for i in 0..s.n().min(2) {
        s.player(root, i, stand_at(i), Anim::Wave);
    }
    if g.step == Step::Intro {
        s.rig.cut_to(Vec3::new(-1.2, 1.5, 3.4), HEART + Vec3::Y * 0.2, 0.7);
    } else {
        s.rig.cut_to(FAR.0, FAR.1, 0.6);
    }
}

type Moves<'w, 's, T, F> = Query<'w, 's, (&'static mut Transform, &'static T), F>;

/// Todo lo que se mueve solo: latido, globos, pétalos y bombillas.
fn lively(
    time: Res<Time>,
    g: Res<Friends>,
    mut kit: Kit,
    mut beats: Moves<Beat, (Without<Bob>, Without<Petal>, Without<Bulb>)>,
    mut bobs: Moves<Bob, (Without<Beat>, Without<Petal>, Without<Bulb>)>,
    mut petals: Moves<Petal, (Without<Beat>, Without<Bob>, Without<Bulb>)>,
    mut bulbs: Query<(&mut Transform, &Bulb, &mut MeshMaterial3d<StandardMaterial>), (Without<Beat>, Without<Bob>, Without<Petal>)>,
) {
    let now = time.elapsed_secs();
    let tense = matches!(g.step, Step::Reveal if g.t < g.beats()[2]) || (g.step == Step::Title && g.t < DRUM);
    let pulse = thump(now, if tense { 1.9 } else { 1.05 });
    for (mut t, b) in &mut beats {
        t.scale = b.0 * (1.0 + if tense { 0.09 } else { 0.065 } * pulse);
        t.rotation = Quat::from_rotation_y(0.16 * (now * 0.6).sin());
    }
    for (mut t, b) in &mut bobs {
        t.translation = b.0 + Vec3::new(0.18 * (now * 0.5 + b.1).sin(), 0.26 * (now * 0.8 + b.1).sin(), 0.0);
        t.rotation = Quat::from_rotation_z(0.1 * (now * 0.7 + b.1).sin()) * Quat::from_rotation_y(0.3 * (now * 0.4 + b.1).sin());
    }
    let dt = time.delta_secs();
    for (mut t, p) in &mut petals {
        t.translation += Vec3::new(0.35 * (now * 1.3 + p.0).sin(), -0.55 - 0.2 * (p.0 * 2.1).sin(), 0.2 * (now + p.0).cos()) * dt;
        t.rotate_local(Quat::from_scaled_axis(Vec3::new(1.4, 0.6, 0.9 * p.0.sin()) * dt));
        if t.translation.y < 0.05 {
            t.translation.y = 7.5;
        }
    }
    let (on, off) = (kit.paint(LIT, true), kit.paint(hex(0x7d2147), false));
    let drum = g.step == Step::Title && g.t < DRUM;
    let idle = matches!(g.step, Step::Intro | Step::Ask | Step::Locked | Step::Together | Step::Launch);
    for (mut t, b, mut m) in &mut bulbs {
        let lit = if drum || idle { (b.0 / 2 + (now * if drum { 14.0 } else { 3.0 }) as usize).is_multiple_of(4) } else { g.meter >= (b.0 + 1) as f32 * 100.0 / BULBS as f32 };
        let want = if lit { &on } else { &off };
        if m.0 != *want {
            m.0 = want.clone();
        }
        t.scale = Vec3::splat(if lit { 0.15 + 0.02 * pulse } else { 0.11 });
    }
}

/// Latido doble, de 0 a 1.
fn thump(t: f32, rate: f32) -> f32 {
    let k = (t * rate).rem_euclid(1.0);
    let hit = |at: f32, w: f32| (-((k - at) / w).powi(2)).exp();
    hit(0.12, 0.07) + 0.6 * hit(0.36, 0.08)
}

/// Corazoncitos que vuelan de cada jugador al corazón grande.
fn sparks(s: &mut Stage) {
    let toy = s.kit.mats.toy.clone();
    let m = s.kit.cached("corazoncito", || puffy(0.2, 0.11, hex(0xff6f98)));
    for i in 0..2 {
        for k in 0..6 {
            let from = Transform::from_translation(spot(i) + Vec3::new(0.0, 1.6 + 0.15 * k as f32, 0.4)).with_scale(Vec3::splat(0.5));
            let to = Transform::from_translation(HEART + Vec3::new(0.3 * (k as f32 - 2.5), 0.1 * k as f32, 0.6)).with_scale(Vec3::splat(1.3));
            s.kit.commands.spawn((Mesh3d(m.clone()), MeshMaterial3d(toy.clone()), from, SceneRoot, DespawnOnExit(Screen::Party), Fly::new(from, to, 0.75, 0.5).after(0.07 * k as f32).vanish()));
        }
    }
}

/// Nubecita gris sobre cada uno cuando no coinciden.
fn gloom(s: &mut Stage) {
    let (ball, m) = (s.kit.ball(), s.kit.paint(hex(0x9aa3bd), false));
    for i in 0..2 {
        for k in 0..5 {
            let a = k as f32 * 1.26;
            let from = Transform::from_translation(spot(i) + Vec3::new(a.sin() * 0.3, 2.35, a.cos() * 0.25)).with_scale(Vec3::splat(0.2));
            let to = Transform { translation: from.translation + Vec3::new(a.sin() * 0.7, 0.75, 0.0), scale: Vec3::splat(0.02), ..from };
            s.kit.commands.spawn((Mesh3d(ball.clone()), MeshMaterial3d(m.clone()), from, NotShadowCaster, SceneRoot, DespawnOnExit(Screen::Party), Ttl(1.4), Fly::new(from, to, 1.0, 0.0).vanish()));
        }
    }
}

fn party_bits(s: &mut Stage, at: Vec3, n: usize) {
    let bits = crate::podium::confetti(&mut s.kit, at, n, false);
    bits.into_iter().for_each(|e| { s.kit.commands.entity(e).insert((SceneRoot, DespawnOnExit(Screen::Party))); });
}

// ---------------------------------------------------------------- Pasos

/// Redoble antes del título.
const DRUM: f32 = 2.2;

/// Opción de la tele que se puede tocar con el ratón.
#[derive(Component)]
struct Choice(usize);

#[derive(SystemParam)]
struct Hands<'w, 's> {
    picks: MessageReader<'w, 's, Pick>,
    mouse: Res<'w, ButtonInput<MouseButton>>,
    choices: Query<'w, 's, (&'static Choice, &'static Interaction), Changed<Interaction>>,
}

fn play(mut s: Stage, mut g: ResMut<Friends>, mut hands: Hands, mut records: ResMut<Records>, mut actors: Query<(&crate::minigames::Actor, &mut AvatarAnim)>) {
    let dt = s.time.delta_secs();
    if s.n() < 2 {
        return s.finish(Finale { places: vec![1; s.n()], details: vec![String::new(); s.n()] });
    }
    g.t += dt;
    let first = g.t <= dt * 1.5;
    let mut rng = rand::rng();
    let picks: Vec<Pick> = hands.picks.read().copied().collect();
    let clicked = hands.mouse.just_pressed(MouseButton::Left);
    // Un clic no es la tecla del jugador 1: lo que cuenta es la opción que toca.
    let taps: Vec<usize> = s.presses().into_iter().filter(|i| *i < 2 && !(*i == 0 && clicked)).collect();
    let touched = hands.choices.iter().find(|(_, i)| **i == Interaction::Pressed).map(|c| c.0.0);
    let tune = match g.step {
        Step::Intro | Step::Together | Step::Launch => Tune::Friendship,
        Step::Title | Step::Table => Tune::FriendshipResult(g.total() as u8),
        _ => Tune::FriendshipQuiz,
    };
    if s.party.tune != tune {
        s.party.tune = tune;
    }
    // El medidor sube a su paso, con una nota de vez en cuando.
    if g.meter < g.goal {
        let old = g.meter;
        g.meter = (g.meter + 24.0 * dt).min(g.goal);
        if (old / 5.0) as u32 != (g.meter / 5.0) as u32 {
            s.sound(Sfx::Note((g.meter / 26.0) as u8));
        }
    }
    let mut pose = [None; 2];
    match g.step {
        Step::Intro => {
            if first {
                let text = format!("{} y {}: cinco preguntas en secreto y un minijuego a dúo. ¿Cuánto os conocéis?", s.name(0), s.name(1));
                s.say(None, "Test de la amistad", text, hex(0xe83a6f), 6.2);
                s.sound(Sfx::Heart);
            }
            // Del corazón a la plaza entera.
            if g.t > 0.7 && s.rig.eye != FAR.0 {
                s.rig.speed = 0.7;
                s.rig.aim(FAR.0, FAR.1, 0.6);
            }
            pose = [Some(Anim::Wave); 2];
            if g.t > 6.4 {
                s.rig.speed = 1.5;
                g.go(Step::Ask);
            }
        }
        Step::Ask => {
            let k = g.q;
            let n = SIZES[k];
            if first {
                s.hush();
                s.sound(Sfx::Bell);
                g.taps = default();
                for i in 0..2 {
                    g.due[i] = rng.random_range(1.8..4.8);
                    s.buzz(i, Haptic::Turn);
                }
                let side = if k.is_multiple_of(2) { 1.0 } else { -1.0 };
                s.rig.aim(FAR.0 + Vec3::X * side * 1.5, FAR.1, 0.6);
            }
            for i in 0..2 {
                let phone = s.seats.0[i].online();
                let mut pick = picks.iter().filter(|p| p.0 == i && (p.1 as usize) < n).map(|p| p.1).next_back();
                if s.bot(i) {
                    if g.t > g.due[i] && !g.done(i) {
                        pick = Some(rng.random_range(0..n) as u8);
                    }
                } else if !phone {
                    if i == 0 {
                        pick = pick.or(touched.or(s.digit()).filter(|d| *d < n).map(|d| d as u8));
                    }
                    let hits = taps.iter().filter(|p| **p == i).count();
                    g.taps[i] = if hits > 0 { (g.taps[i].0 + hits, 0.0) } else { (g.taps[i].0, g.taps[i].1 + dt) };
                    if g.taps[i].0 > 0 && g.taps[i].1 > SETTLE {
                        pick = pick.or(Some(((g.taps[i].0 - 1) % n) as u8));
                        g.taps[i].0 = 0;
                    }
                }
                if let Some(p) = pick {
                    if !g.done(i) {
                        s.sound(Sfx::Pop);
                        s.buzz(i, Haptic::Good);
                    }
                    g.answers[i][k] = Some(p);
                    g.asleep[i] = false;
                }
                pose[i] = Some(if g.done(i) { Anim::Idle } else { Anim::Think });
            }
            let left = g.limit() - g.t;
            if (0.0..5.0).contains(&left) && left.ceil() != (left + dt).ceil() {
                s.sound(Sfx::Tick);
            }
            if left <= 0.0 {
                // Nadie se queda esperando: contesta el azar.
                for i in 0..2 {
                    if !g.done(i) {
                        g.answers[i][k] = Some(rng.random_range(0..n) as u8);
                        (g.forced[i][k], g.asleep[i]) = (true, true);
                    }
                }
            }
            if g.done(0) && g.done(1) {
                g.go(Step::Locked);
            }
        }
        Step::Locked => {
            if first {
                s.sound(Sfx::Land);
                let k = g.q;
                let text = match [g.forced[0][k], g.forced[1][k]] {
                    [true, true] => "Se acabó el tiempo: ha contestado el azar por los dos".into(),
                    [false, false] => "Bajo llave hasta el final. ¡Y sin chivatazos!".into(),
                    [a, _] => format!("Se acabó el tiempo: ha contestado el azar por {}", s.name(if a { 0 } else { 1 })),
                };
                s.say(None, "¡Respuestas guardadas!", text, hex(0xe83a6f), 1.9);
            }
            if g.t > 2.0 {
                if g.q + 1 < ROUNDS {
                    g.q += 1;
                    g.go(Step::Ask);
                } else {
                    g.go(Step::Together);
                }
            }
        }
        Step::Together => {
            if first {
                s.say(None, "¡Y ahora, a dúo!", "Un minijuego en equipo vale hasta 42 puntos. Aquí no vale echarse la culpa", hex(0x7857ea), 3.6);
                s.sound(Sfx::Fanfare);
                s.rig.aim(FAR.0 - Vec3::new(0.0, 0.4, 0.8), FAR.1, 0.6);
            }
            pose = [Some(Anim::Cheer); 2];
            if g.t > 3.7 {
                g.go(Step::Launch);
            }
        }
        Step::Launch => {
            if let Some(c) = s.back_coop() {
                (g.rank, g.q) = (Some(c.rank), 0);
                g.go(Step::Reveal);
            } else if first {
                let id = s.any(Filter::Coop);
                s.launch(id, None);
            } else if g.t > 3.0 {
                // Si el resultado se ha perdido por el camino, no se espera por él.
                (g.rank, g.q) = (Some(Rank::D), 0);
                g.go(Step::Reveal);
            }
        }
        Step::Reveal => {
            let (k, [a, b, c]) = (g.q, g.beats());
            // Algo más bajo que en las preguntas: abajo van las dos respuestas.
            let low = FAR.1 - Vec3::Y * 0.45;
            let clock = g.t;
            let now = |at: f32| clock >= at && clock - dt < at;
            if first {
                s.hush();
                s.sound(Sfx::Whoosh);
                s.rig.speed = 1.9;
                s.rig.aim(FAR.0, low, 0.6);
            }
            if now(a) {
                s.sound(Sfx::Pop);
                s.rig.aim(FAR.0 + Vec3::new(-1.8, -0.3, -1.6), low + Vec3::new(-0.6, -0.1, 0.0), 0.6);
            }
            for beat in 0..4 {
                if now(a + 0.35 + beat as f32 * 0.36) && a + 0.35 + (beat as f32 * 0.36) < b - 0.1 {
                    s.sound(Sfx::Heart);
                    s.buzz(0, Haptic::Hit);
                    s.buzz(1, Haptic::Hit);
                }
            }
            if now(b) {
                s.sound(Sfx::Pop);
                s.rig.speed = 2.6;
                s.rig.aim(FAR.0, low, 0.6);
            }
            let same = matched(&g.answers, k);
            if now(c) {
                if same {
                    g.goal += WORTH[k] as f32;
                    s.sound(Sfx::Good);
                    sparks(&mut s);
                } else {
                    s.sound(Sfx::Bad);
                    gloom(&mut s);
                }
                (0..2).for_each(|i| s.buzz(i, if same { Haptic::Good } else { Haptic::Bad }));
            }
            pose = [Some(if g.t < c { Anim::LookUp } else if same { Anim::Party } else { Anim::Sad }); 2];
            if g.t > c + 1.9 {
                if k + 1 < ROUNDS {
                    g.q += 1;
                    g.go(Step::Reveal);
                } else {
                    g.go(Step::Rank);
                }
            }
        }
        Step::Rank => {
            let r = g.rank.unwrap_or(Rank::D);
            if first {
                let text = match r {
                    Rank::A => "¡42 puntos! Como un reloj suizo",
                    Rank::B => "¡30 puntos! Os entendéis con la mirada",
                    Rank::C => "18 puntos. Se intuía un plan",
                    Rank::D => "0 puntos. Al menos os reísteis, ¿no?",
                };
                s.say(None, format!("Minijuego a dúo: rango {}", r.label()), text, r.color(), 3.4);
                s.sound(if r == Rank::D { Sfx::Bad } else { Sfx::Fanfare });
                if r != Rank::D {
                    sparks(&mut s);
                }
                g.goal += rank_points(r) as f32;
            }
            pose = [Some(if r == Rank::D { Anim::Sad } else { Anim::Party }); 2];
            if g.t > 3.6 && g.meter >= g.goal {
                g.go(Step::Title);
            }
        }
        Step::Title => {
            let n = g.total();
            let clock = g.t;
            let now = |at: f32| clock >= at && clock - dt < at;
            if first {
                s.hush();
                s.rig.speed = 0.9;
                s.rig.aim(Vec3::new(0.0, 2.2, 8.4), HEART - Vec3::Y * 0.5, 0.6);
            }
            for k in 0..5 {
                if now(0.1 + 0.4 * k as f32) {
                    s.sound(Sfx::Heart);
                    s.buzz(k % 2, Haptic::Hit);
                }
            }
            if now(DRUM) {
                g.meter = n as f32;
                let names = format!("{} y {}", s.name(0), s.name(1));
                // Con la CPU en medio no hay amistad que apuntar.
                g.record = !s.bot(0) && !s.bot(1) && improve(&mut records.friendship, &names, n as f32, false);
                s.sound(if n >= 40 { Sfx::Fanfare } else { Sfx::Good });
                (0..2).for_each(|i| s.buzz(i, Haptic::Volcano));
                if n >= 20 {
                    party_bits(&mut s, HEART + Vec3::new(0.0, 0.6, 1.2), 40 + n as usize);
                }
                s.rig.speed = 2.2;
                s.rig.aim(EYE + Vec3::new(0.0, 0.2, -0.6), LOOK + Vec3::Y * 0.1, 0.6);
            }
            if n >= 80 && now(DRUM + 1.3) {
                party_bits(&mut s, spot(0) + Vec3::Y * 2.0, 45);
                party_bits(&mut s, spot(1) + Vec3::Y * 2.0, 45);
                s.sound(Sfx::Burst);
            }
            pose = [Some(if g.t < DRUM { Anim::Fright } else { mood_for(n) }); 2];
            if g.t > DRUM + 5.0 {
                g.go(Step::Table);
            }
        }
        Step::Table => {
            let n = g.total();
            if first {
                s.sound(Sfx::Whoosh);
            }
            pose = [Some(mood_for(n)); 2];
            if g.t > 10.0 || (g.t > 2.5 && (!taps.is_empty() || clicked)) {
                let detail = format!("{n} de 100: {}", title(n));
                s.party.finale_tune = Some(Tune::FriendshipResult(n as u8));
                s.finish(Finale { places: vec![1; 2], details: vec![detail; 2] });
            }
        }
    }
    for (a, mut anim) in &mut actors {
        if let Some(p) = pose.get(a.0).copied().flatten() {
            anim.play(p);
        }
    }
}

fn mood_for(n: u32) -> Anim {
    match n {
        60.. => Anim::Party,
        20.. => Anim::Wave,
        _ => Anim::Distracted,
    }
}

// ---------------------------------------------------------------- Tele

/// Corazón blanco para la interfaz: cada cual lo tiñe.
#[derive(Resource)]
pub struct HeartIcon(pub Handle<Image>);

fn heart_image() -> Image {
    let mut p = crate::textures::Painter::new(96, Color::srgba(1.0, 1.0, 1.0, 0.0));
    p.polygon_grown(&heart_outline(0.86).iter().map(|v| *v - Vec2::Y * 0.02).collect::<Vec<_>>(), 0.06, Color::WHITE);
    p.image()
}

/// Un corazón de la interfaz.
pub fn heart_node(p: &mut Ui, icon: &HeartIcon, s: f32, c: Color) {
    p.spawn((Node { width: px(s), height: px(s), flex_shrink: 0.0, ..default() }, ImageNode::new(icon.0.clone()).with_color(c)));
}

const TINTS: [Color; 4] = [hex(0x2f7fe0), hex(0xe8483f), hex(0x1f9d57), hex(0xe08a00)];
const FADED: Color = hex(0xb9bfd4);

/// Lo que queda para contestar.
#[derive(Component)]
struct Countdown;

fn countdown(g: Res<Friends>, mut q: Query<(&mut Node, &mut BackgroundColor), With<Countdown>>) {
    for (mut n, mut c) in &mut q {
        let k = (1.0 - g.t / g.limit()).clamp(0.0, 1.0);
        n.width = Val::Percent(k * 100.0);
        c.0 = if k < 0.25 { hex(0xf5464f) } else { hex(0xff6f98) };
    }
}

fn hud(mut commands: Commands, g: Res<Friends>, session: Res<Session>, seats: Res<Seats>, icon: Res<HeartIcon>, mut photos: Photos, old: Query<Entity, With<PartyHud>>, mut last: Local<String>) {
    if session.len() < 2 {
        return;
    }
    let after = |k: usize| g.t >= g.beats()[k];
    let shown = match g.step {
        Step::Reveal => [after(0), after(1), after(2)].iter().filter(|x| **x).count(),
        Step::Title => (g.t >= DRUM) as usize,
        _ => 0,
    };
    let key = format!("{:?}{}{shown}{}{:?}", g.step, g.q, g.meter as u32, [0, 1].map(|i| g.done(i)));
    redraw(&mut commands, &mut last, key, &old, |p| match g.step {
        Step::Ask => {
            let quiz = g.quiz(g.q);
            // Cada pregunta estrena panel y opciones: entran con su salto.
            p.spawn((Keyed("pregunta", g.q), at(0.0, 0.0, 0.0, 0.0))).with_children(|p| window(p, 210.0, 16.0, 860.0, 130.0, |p| {
                p.spawn(centered(at(0.0, 10.0, 857.0, 34.0))).with_children(|p| {
                    p.spawn(Node { column_gap: px(10.0), ..default() }).with_children(|p| {
                        chip(p, format!("Pregunta {} de {ROUNDS}", g.q + 1), 20.0, hex(0xe83a6f), Color::WHITE);
                        chip(p, format!("Coincidir vale {}", WORTH[g.q]), 20.0, hex(0xffe3ea), hex(0xb3194a));
                    });
                });
                p.spawn(centered(at(10.0, 46.0, 837.0, 56.0))).with_children(|p| stroked(p, quiz.text, Stroke::title(if quiz.text.chars().count() > 40 { 33.0 } else { 38.0 }, INK)));
                p.spawn((Node { border_radius: BorderRadius::MAX, overflow: Overflow::clip(), ..at(30.0, 108.0, 797.0, 9.0) }, BackgroundColor(hex(0xe4e7f4)))).with_children(|p| {
                    p.spawn((Countdown, Node { height: Val::Percent(100.0), border_radius: BorderRadius::MAX, ..default() }, BackgroundColor(ROSE)));
                });
            }));
            let n = quiz.options.len();
            let (w, gap) = ([0.0, 0.0, 380.0, 350.0, 292.0][n], 14.0);
            let left = (1280.0 - w * n as f32 - gap * (n as f32 - 1.0)) / 2.0;
            for (k, (name, _)) in quiz.options.iter().enumerate() {
                p.spawn((
                    Keyed("opción", g.q * 8 + k),
                    Choice(k),
                    Interaction::None,
                    Node { border: UiRect::all(px(3.0)), border_radius: BorderRadius::all(px(22.0)), column_gap: px(12.0), ..centered(at(left + k as f32 * (w + gap), 560.0, w, 86.0)) },
                    BackgroundColor(TINTS[k]),
                    BorderColor::all(alpha(Color::WHITE, 0.75)),
                    soft_shadow(0.4),
                    Spring::pop(0.08 * k as f32),
                ))
                .with_children(|p| {
                    p.spawn((Node { border_radius: BorderRadius::MAX, flex_shrink: 0.0, ..centered(Node { width: px(42.0), height: px(42.0), ..default() }) }, BackgroundColor(Color::WHITE))).with_children(|p| label(p, format!("{}", k + 1), 27.0, TINTS[k]));
                    stroked(p, name, Stroke::light(((w - 84.0) * 1.85 / name.chars().count() as f32).min(32.0), darken(TINTS[k], 0.5)));
                });
            }
            let keys = [0, 1].map(|i| !seats.0[i].online() && !session.automatic(&seats, i));
            let text = match keys {
                [false, false] => "Contestad en el móvil, ¡y sin mirar el del otro!".to_string(),
                [true, false] => format!("{}: pulsa el número de tu opción en el teclado", session.name(0)),
                [false, true] => format!("{}: pulsa la {} tantas veces como el número de tu opción", session.name(1), KEYS[1].1),
                [true, true] => format!("{}: teclas 1 a {n}. {}: la {}, tantas veces como tu número", session.name(0), session.name(1), KEYS[1].1),
            };
            p.spawn((Node { border_radius: BorderRadius::MAX, ..centered(at(230.0, 660.0, 820.0, 42.0)) }, dark_glass(0.78))).with_children(|p| label(p, text, 21.0, Color::WHITE));
            for i in 0..2 {
                bubble(p, i, if g.done(i) { "¡Ya está!" } else { "Pensando…" }, g.done(i));
            }
        }
        Step::Reveal => {
            let quiz = g.quiz(g.q);
            window(p, 210.0, 16.0, 860.0, 96.0, |p| {
                p.spawn(centered(at(10.0, 6.0, 837.0, 50.0))).with_children(|p| stroked(p, quiz.text, Stroke::title(33.0, INK)));
                p.spawn(centered(at(0.0, 56.0, 857.0, 30.0))).with_children(|p| label(p, format!("Pregunta {} de {ROUNDS}: {} puntos en juego", g.q + 1, WORTH[g.q]), 21.0, hex(0xb3194a)));
            });
            let same = matched(&g.answers, g.q);
            for i in 0..2 {
                let open = shown > i;
                let x = if i == 0 { 90.0 } else { 790.0 };
                let c = PLAYER_COLORS[i];
                let face = photos.portrait(&session.players[i].spec);
                p.spawn((
                    // Da un bote al destaparse.
                    Keyed("respuesta", i),
                    Tally(open.to_string()),
                    Node { border: UiRect::all(px(4.0)), border_radius: BorderRadius::all(px(24.0)), align_items: AlignItems::Center, column_gap: px(14.0), padding: UiRect::horizontal(px(14.0)), ..at(x, 516.0, 400.0, 104.0) },
                    BackgroundColor(if open { Color::WHITE } else { darken(c, 0.35) }),
                    BorderColor::all(if shown == 3 { if same { hex(0xff4d7e) } else { FADED } } else { c }),
                    soft_shadow(0.4),
                ))
                .with_children(|p| {
                    portrait(p, 74.0, c, face);
                    p.spawn(Node { flex_direction: FlexDirection::Column, ..default() }).with_children(|p| {
                        label(p, session.name(i), 20.0, if open { darken(c, 0.25) } else { lighten(c, 0.6) });
                        let text = if open { g.option(i, g.q) } else { "¿ … ?" };
                        stroked(p, text, Stroke::title((500.0 / text.chars().count().max(8) as f32).min(36.0), if open { INK } else { Color::WHITE }));
                    });
                });
            }
            if shown == 3 {
                let (text, c) = if same { (format!("+{}", WORTH[g.q]), ROSE) } else { ("+0".into(), hex(0x6c7590)) };
                p.spawn((centered(at(540.0, 508.0, 200.0, 120.0)), Spring::from(0.2))).with_children(|p| {
                    p.spawn((Node { position_type: PositionType::Absolute, width: px(136.0), height: px(136.0), ..default() }, ImageNode::new(icon.0.clone()).with_color(c)));
                    stroked(p, &text, Stroke::light(42.0, darken(c, 0.5)));
                });
                let line = if same { "¡Coincidís!" } else { "Cada uno a lo suyo" };
                p.spawn((centered(at(340.0, 462.0, 600.0, 46.0)), Spring::from(0.4))).with_children(|p| stroked(p, line, Stroke::hero(38.0, c)));
            }
            track(p, &g, &icon);
            number(p, g.meter as u32, 72.0);
        }
        Step::Rank => {
            track(p, &g, &icon);
            number(p, g.meter as u32, 84.0);
        }
        Step::Title => {
            if shown == 0 {
                p.spawn((centered(at(140.0, 600.0, 1000.0, 70.0)), Spring::pop(0.0))).with_children(|p| stroked(p, "Y vuestra nota es…", Stroke::hero(54.0, hex(0xe83a6f))));
                return;
            }
            let n = g.total();
            number(p, n, 124.0);
            p.spawn((centered(at(60.0, 24.0, 1160.0, 110.0)), Spring::from(0.3))).with_children(|p| stroked(p, title(n), Stroke::hero(88.0, hex(0xe83a6f))));
            p.spawn((Node { border_radius: BorderRadius::MAX, ..centered(at(290.0, 604.0, 700.0, 58.0)) }, dark_glass(0.8), Spring::pop(0.4))).with_children(|p| label(p, verdict(n), 29.0, Color::WHITE));
            if g.record {
                p.spawn((centered(at(440.0, 666.0, 400.0, 42.0)), Spring::pop(0.9))).with_children(|p| chip(p, "¡Récord de la casa!", 24.0, GOLD, INK));
            }
        }
        Step::Table => table(p, &g, &session, &mut photos, &icon),
        _ => {}
    });
}

/// Estado de cada uno sobre su cabeza.
fn bubble(p: &mut Ui, i: usize, text: &str, on: bool) {
    p.spawn((
        Keyed("bocadillo", i),
        Tally(text.into()),
        WorldLabel::point(spot(i) + Vec3::Y * 2.5),
        Visibility::Hidden,
        Node { position_type: PositionType::Absolute, border: UiRect::all(px(3.0)), padding: UiRect::axes(px(16.0), px(5.0)), border_radius: BorderRadius::all(px(18.0)), ..default() },
        BackgroundColor(if on { hex(0x1f9d57) } else { Color::WHITE }),
        BorderColor::all(if on { Color::WHITE } else { PLAYER_COLORS[i] }),
    ))
    .with_children(|p| label(p, text, 24.0, if on { Color::WHITE } else { INK }));
}

/// La nota, en el centro del corazón.
fn number(p: &mut Ui, n: u32, size: f32) {
    p.spawn((Keyed("nota", 0), WorldLabel::point(HEART + Vec3::new(0.0, 0.12, 0.8)), Visibility::Hidden, Node { position_type: PositionType::Absolute, ..default() }))
        .with_children(|p| stroked(p, &n.to_string(), Stroke::hero(size, hex(0xb3194a))));
}

/// Las cinco preguntas y el minijuego: qué ha sumado cada cosa.
fn track(p: &mut Ui, g: &Friends, icon: &HeartIcon) {
    p.spawn((Node { border_radius: BorderRadius::MAX, column_gap: px(16.0), ..centered(at(320.0, 640.0, 640.0, 62.0)) }, dark_glass(0.78))).with_children(|p| {
        for k in 0..ROUNDS {
            let (c, text) = if k >= g.seen() { (alpha(Color::WHITE, 0.25), String::new()) } else if matched(&g.answers, k) { (ROSE, format!("+{}", WORTH[k])) } else { (hex(0x6c7590), "0".into()) };
            p.spawn(centered(Node { width: px(66.0), height: px(58.0), ..default() })).with_children(|p| {
                p.spawn((Node { position_type: PositionType::Absolute, width: px(60.0), height: px(60.0), ..default() }, ImageNode::new(icon.0.clone()).with_color(c)));
                label(p, text, 22.0, Color::WHITE);
            });
        }
        let r = g.rank.filter(|_| g.step != Step::Reveal);
        chip(p, r.map_or("Dúo: ?".into(), |r| format!("Dúo: {} +{}", r.label(), rank_points(r))), 23.0, r.map_or(alpha(Color::WHITE, 0.2), Rank::color), Color::WHITE);
    });
}

/// Todo de un vistazo: las respuestas de los dos, lado a lado.
fn table(p: &mut Ui, g: &Friends, session: &Session, photos: &mut Photos, icon: &HeartIcon) {
    let n = g.total();
    window(p, 110.0, 36.0, 1060.0, 648.0, |p| {
        for i in 0..2 {
            let face = photos.portrait(&session.players[i].spec);
            let x = if i == 0 { 26.0 } else { 731.0 };
            p.spawn(Node { align_items: AlignItems::Center, justify_content: if i == 0 { JustifyContent::Start } else { JustifyContent::End }, column_gap: px(12.0), flex_direction: if i == 0 { FlexDirection::Row } else { FlexDirection::RowReverse }, ..at(x, 16.0, 300.0, 84.0) }).with_children(|p| {
                portrait(p, 78.0, PLAYER_COLORS[i], face);
                label(p, session.name(i), 27.0, darken(PLAYER_COLORS[i], 0.25));
            });
        }
        p.spawn(centered(at(330.0, 10.0, 397.0, 94.0))).with_children(|p| {
            p.spawn(Node { flex_direction: FlexDirection::Column, align_items: AlignItems::Center, ..default() }).with_children(|p| {
                stroked(p, title(n), Stroke::title(37.0, hex(0xd42860)));
                label(p, format!("{n} de 100"), 30.0, INK);
            });
        });
        for k in 0..ROUNDS {
            let same = matched(&g.answers, k);
            p.spawn((
                Node { border_radius: BorderRadius::all(px(18.0)), ..at(22.0, 112.0 + 84.0 * k as f32, 1013.0, 76.0) },
                BackgroundColor(if same { hex(0xffe0e8) } else { hex(0xeceff8) }),
                Spring::pop(0.12 * k as f32),
            ))
            .with_children(|p| {
                p.spawn(centered(at(0.0, 5.0, 1013.0, 26.0))).with_children(|p| label(p, g.quiz(k).text, 20.0, hex(0x59617d)));
                for i in 0..2 {
                    let text = g.option(i, k);
                    p.spawn(Node { justify_content: if i == 0 { JustifyContent::End } else { JustifyContent::Start }, align_items: AlignItems::Center, ..at(if i == 0 { 20.0 } else { 573.0 }, 31.0, 420.0, 40.0) }).with_children(|p| label(p, text, 28.0, darken(PLAYER_COLORS[i], 0.32)));
                }
                p.spawn(centered(at(472.0, 26.0, 69.0, 48.0))).with_children(|p| {
                    p.spawn((Node { position_type: PositionType::Absolute, width: px(56.0), height: px(56.0), ..default() }, ImageNode::new(icon.0.clone()).with_color(if same { ROSE } else { FADED })));
                    label(p, if same { format!("+{}", WORTH[k]) } else { "0".into() }, 20.0, Color::WHITE);
                });
            });
        }
        let r = g.rank.unwrap_or(Rank::D);
        p.spawn((Node { border_radius: BorderRadius::all(px(18.0)), column_gap: px(18.0), ..centered(at(22.0, 536.0, 1013.0, 62.0)) }, BackgroundColor(alpha(r.color(), 0.22)), Spring::pop(0.6))).with_children(|p| {
            label(p, "Minijuego a dúo", 26.0, INK);
            chip(p, format!("Rango {}", r.label()), 24.0, darken(r.color(), 0.1), Color::WHITE);
            label(p, format!("+{}", rank_points(r)), 28.0, INK);
        });
        let text = if g.record { "¡Es vuestro mejor resultado: a los récords!".to_string() } else { verdict(n).to_string() };
        p.spawn(centered(at(0.0, 602.0, 1057.0, 36.0))).with_children(|p| label(p, text, 23.0, hex(0xb3194a)));
    });
}

// ---------------------------------------------------------------- Móvil

fn phones(g: Res<Friends>, party: Res<Party>, session: Res<Session>, seats: Res<Seats>, mut views: ResMut<PhoneViews>) {
    if session.len() < 2 {
        return;
    }
    let row = |i: usize, k: usize| {
        let same = matched(&g.answers, k);
        let mut c = Cell::new(g.quiz(k).text).sub(format!("Tú: {} · {}: {}", g.option(i, k), session.name(1 - i), g.option(1 - i, k))).icon(if same { "💗" } else { "💔" }).color(if same { ROSE } else { FADED });
        c.hot = same;
        c
    };
    for i in (0..2).filter(|i| seats.0[*i].online()) {
        let mate = session.name(1 - i);
        let (mut head, mut text) = ("Test de la amistad".to_string(), party.line().unwrap_or("Mira la pantalla".into()));
        let mut stats = vec![];
        let mut sections = vec![];
        match g.step {
            Step::Ask => {
                let quiz = g.quiz(g.q);
                head = quiz.text.into();
                text = if g.done(i) { format!("¡Guardada! Puedes cambiarla mientras {mate} se decide") } else { format!("Que {mate} no te vea la pantalla") };
                stats = vec![format!("Pregunta {} de {ROUNDS}", g.q + 1), format!("Vale {} puntos", WORTH[g.q])];
                let cells = quiz.options.iter().enumerate().map(|(k, (name, icon))| {
                    let mut c = Cell::new(*name).icon(*icon).color(TINTS[k]).key(k);
                    c.picked = g.answers[i][g.q] == Some(k as u8);
                    c
                }).collect();
                sections.push(Section::new("cartas", "", if quiz.options.len() == 3 { 1 } else { 2 }, cells));
            }
            Step::Reveal => {
                text = if g.t < g.beats()[2] { "Mira la tele y cruza los dedos…".into() } else if matched(&g.answers, g.q) { "¡Habéis dicho lo mismo!".into() } else { "Esta vez, cada uno a lo suyo".into() };
                stats = vec![format!("{} puntos", g.goal as u32)];
                sections.push(Section::new("lista", "Hasta ahora", 1, (0..g.seen()).map(|k| row(i, k)).collect()));
            }
            Step::Rank => stats = vec![format!("{} puntos", g.goal as u32)],
            Step::Title if g.t < DRUM => (head, text) = ("Y la nota es…".into(), "¡Redoble de tambores!".into()),
            Step::Title | Step::Table => {
                let n = g.total();
                (head, text) = (title(n).into(), format!("{} y {mate}: {}", session.name(i), verdict(n)));
                stats = vec![format!("{n} de 100"), format!("Minijuego: rango {}", g.rank.unwrap_or(Rank::D).label())];
                if g.record {
                    stats.push("¡Récord!".into());
                }
                sections.push(Section::new("lista", "Vuestras respuestas", 1, (0..ROUNDS).map(|k| row(i, k)).collect()));
            }
            _ => {}
        }
        views.0[i] = Some(PhoneView::Party { title: head, text, stats, sections, action: None });
    }
}

// ---------------------------------------------------------------- Tarjeta

/// La foto de su tarjeta en el menú.
pub fn miniature(kit: &mut Kit, kids: &mut Vec<Entity>) -> crate::booth::View {
    use crate::booth::dressed;
    kids.extend(garden(kit));
    kids.extend(heart(kit));
    for (i, (who, outfit)) in [(0, 0u8), (3, 1)].into_iter().enumerate() {
        let x = if i == 0 { -1.05 } else { 1.05 };
        let at = Transform::from_xyz(x, 0.06, 2.3).with_rotation(Quat::from_rotation_y(-x * 0.2)).with_scale(Vec3::splat(1.45));
        kids.push(kit.avatar_playing(&dressed(who, outfit), at, if i == 0 { Anim::HoldHands } else { Anim::Cheer }, 0.35));
    }
    (Vec3::new(0.0, 2.6, 10.6), Vec3::new(0.0, 2.75, 0.0), 0.62, hex(0xbfe4ff))
}

pub fn plugin(app: &mut App) {
    let icon = app.world().resource::<AssetServer>().add(heart_image());
    app.insert_resource(HeartIcon(icon)).init_resource::<Friends>();
    crate::rehearsal::prop::<Friends>(app);
    install(app, Mode::Friendship, setup, play, (lively, hud, countdown, phones).chain());
}

#[cfg(test)]
impl Friends {
    /// Salta a un momento de la partida, para las capturas.
    pub fn show(&mut self, what: u8) {
        self.answers = [[Some(0), Some(1), Some(0), Some(2), Some(3)], [Some(0), Some(0), Some(0), Some(2), Some(3)]];
        self.rank = Some(Rank::A);
        match what {
            0 => {
                self.q = 4;
                self.answers[0][4] = None;
                self.answers[1][4] = None;
                self.go(Step::Ask);
            }
            1 => {
                (self.q, self.goal, self.meter) = (3, 16.0, 16.0);
                self.go(Step::Reveal);
            }
            _ => {
                (self.goal, self.meter) = (92.0, 92.0);
                self.go(Step::Title);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bag_has_seventeen_questions_of_the_right_sizes() {
        assert_eq!(BAG.len(), 17);
        let of = |n: usize| BAG.iter().filter(|q| q.options.len() == n).count();
        assert_eq!((of(2), of(3), of(4)), (9, 4, 4));
        for (k, q) in BAG.iter().enumerate() {
            assert!(q.text.chars().count() <= 48, "{}", q.text);
            assert!(BAG[..k].iter().all(|o| o.text != q.text));
            assert!(q.options.iter().all(|o| o.0.chars().count() <= 20 && !o.1.is_empty()), "{}", q.text);
        }
    }

    #[test]
    fn a_perfect_pair_scores_a_hundred() {
        let same: Answers = [[Some(1); ROUNDS]; 2];
        assert_eq!(WORTH.iter().sum::<u32>(), 58);
        assert_eq!(quiz_points(&same), 58);
        assert_eq!(quiz_points(&same) + rank_points(Rank::A), 100);
        assert_eq!([Rank::A, Rank::B, Rank::C, Rank::D].map(rank_points), [42, 30, 18, 0]);
        // Solo suma lo que coincide, y no contestar no es coincidir.
        let some: Answers = [[Some(0), Some(1), Some(0), Some(2), None], [Some(0), Some(0), Some(1), Some(2), None]];
        assert_eq!(quiz_points(&some), 8 + 14);
        assert_eq!(quiz_points(&default()), 0);
    }

    #[test]
    fn titles_change_exactly_at_their_marks() {
        for (from, to, name) in [
            (100, 100, "Mejores amigos"), (90, 99, "Uña y carne"), (80, 89, "Tal para cual"), (60, 79, "Amigos"),
            (40, 59, "Compinches"), (20, 39, "Cordiales"), (1, 19, "Desconocidos"), (0, 0, "De mundos distintos"),
        ] {
            assert!((from..=to).all(|n| title(n) == name), "{name}");
        }
    }

    #[test]
    fn games_do_not_repeat_questions_until_the_bag_is_empty() {
        let mut rng = rand::rng();
        let mut used = vec![];
        let games: Vec<_> = (0..3).map(|_| draw(&mut used, &mut rng)).collect();
        let mut all: Vec<usize> = games.iter().flatten().copied().collect();
        all.sort();
        all.dedup();
        assert_eq!(all.len(), 15);
        for _ in 0..40 {
            let g = draw(&mut used, &mut rng);
            assert_eq!(g.map(|k| BAG[k].options.len()), SIZES);
            assert!((0..ROUNDS).all(|k| !g[..k].contains(&g[k])));
        }
    }
}
