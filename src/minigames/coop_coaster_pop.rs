//! Montaña rusa de globos: los dos en el mismo vagón, cada cual con su mirilla, y globos por
//! todo el recorrido. La cámara va detrás, con el horizonte siempre a nivel: nadie se marea.

use std::f32::consts::{PI, TAU};
use std::sync::OnceLock;

use super::decor::*;
use super::shared::*;
use super::table::*;
use super::*;
use crate::avatar::{Anim, AvatarAnim};
use crate::avatar::rig::smooth;
use crate::booth::dressed;
use crate::network::Pad;
use crate::props;
use crate::textures::Tex;

const RANKS: [f32; 3] = [72.0, 46.0, 25.0];
/// Hasta que la cámara no se coloca detrás, las pistolas llevan el seguro puesto.
const SAFETY: f32 = 2.8;
/// Lo que tarda cada pistola en volver a cargar.
const RELOAD: f32 = 0.3;
const GOLDEN: u32 = 3;
const FOV: f32 = 0.92;
/// Desde cuántos metros se ven venir los globos y cuándo se quedan atrás.
const SIGHT: f32 = 34.0;
const PAST: f32 = 1.5;

// ---------------------------------------------------------------- Vía

/// Por dónde pasa la vía. El último punto vuelve al primero.
const KNOTS: [[f32; 3]; 24] = [
    [0.0, 2.0, 0.0], [0.0, 2.0, -14.0], [0.0, 6.0, -28.0], [0.0, 12.0, -42.0], [2.0, 17.0, -56.0], [10.0, 17.5, -66.0],
    [23.0, 13.0, -70.0], [36.0, 5.5, -66.0], [46.0, 3.5, -54.0], [50.0, 7.5, -40.0], [47.0, 12.0, -26.0], [38.0, 9.0, -15.0],
    [28.0, 4.5, -8.0], [22.0, 3.5, 4.0], [27.0, 7.0, 17.0], [40.0, 10.0, 24.0], [53.0, 7.0, 32.0], [54.0, 3.5, 46.0],
    [42.0, 3.0, 55.0], [28.0, 3.0, 56.0], [14.0, 5.0, 51.0], [3.0, 6.0, 42.0], [0.0, 3.5, 28.0], [0.0, 2.0, 14.0],
];
/// Separación entre muestras de la vía.
const STEP: f32 = 0.5;

struct Track {
    p: Vec<Vec3>,
    /// Segundo en el que el vagón pasa por cada muestra.
    clock: Vec<f32>,
    /// Metros recorridos a los que están la cima, el túnel y su salida.
    top: f32,
    tunnel: [f32; 2],
}

fn track() -> &'static Track {
    static TRACK: OnceLock<Track> = OnceLock::new();
    TRACK.get_or_init(Track::lay)
}

impl Track {
    fn lay() -> Self {
        let n = KNOTS.len();
        let k = |i: usize| Vec3::from(KNOTS[i % n]);
        let mut fine = vec![];
        for i in 0..n {
            let (a, b, c, d) = (k(i + n - 1), k(i), k(i + 1), k(i + 2));
            for j in 0..60 {
                let t = j as f32 / 60.0;
                fine.push(0.5 * (b * 2.0 + (c - a) * t + (a * 2.0 - b * 5.0 + c * 4.0 - d) * t * t + (b * 3.0 - a - c * 3.0 + d) * t * t * t));
            }
        }
        fine.push(k(0));
        // De puntos de la curva a muestras a la misma distancia.
        let mut run = vec![0.0f32];
        for w in fine.windows(2) {
            run.push(run.last().unwrap() + w[0].distance(w[1]));
        }
        let len = *run.last().unwrap();
        let count = (len / STEP).round() as usize;
        let p: Vec<Vec3> = (0..count).map(|i| {
            let s = i as f32 / count as f32 * len;
            let j = run.partition_point(|r| *r <= s).clamp(1, run.len() - 1);
            fine[j - 1].lerp(fine[j], (s - run[j - 1]) / (run[j] - run[j - 1]).max(1e-6))
        }).collect();
        let of = |i: usize| run[i * 60];
        let top = of(5);
        let mut track = Self { p, clock: vec![0.0], top, tunnel: [of(18) - 4.0, of(19) + 5.0] };
        let end = track.len();
        for i in 1..=count {
            let s = i as f32 * STEP;
            let v = track.pace(s, end);
            track.clock.push(track.clock[i - 1] + STEP / v);
        }
        track
    }

    fn len(&self) -> f32 {
        self.p.len() as f32 * STEP
    }

    /// Metros por segundo: la cadena sube despacio y después manda la cuesta.
    fn pace(&self, s: f32, end: f32) -> f32 {
        let fall = (17.5 - self.at(s).y).max(0.0);
        let v = if s < self.top { (1.6 + s * 0.45).min(7.2) } else { (52.0 + 2.0 * 4.6 * fall).sqrt().min(12.4) };
        v.min((5.0 * (end - s).max(0.0) + 0.6).sqrt())
    }

    fn at(&self, s: f32) -> Vec3 {
        let n = self.p.len();
        let x = (s / STEP).rem_euclid(n as f32);
        let i = x as usize % n;
        self.p[i].lerp(self.p[(i + 1) % n], x.fract())
    }

    /// Media de la vía alrededor de un punto: quita los tirones.
    fn soft(&self, s: f32, half: f32) -> Vec3 {
        (-4..=4).map(|k| self.at(s + k as f32 / 4.0 * half)).sum::<Vec3>() / 9.0
    }

    fn nose(&self, s: f32) -> Vec3 {
        (self.at(s + 0.8) - self.at(s - 0.8)).normalize()
    }

    /// Hacia dónde mira el vagón, con su peralte en las curvas.
    fn pose(&self, s: f32) -> Transform {
        let d = self.nose(s);
        let turn = (self.nose(s + 3.0) - self.nose(s - 3.0)) / 6.0;
        let side = d.cross(Vec3::Y).normalize();
        let up = Vec3::Y + side * (turn.dot(side) * 5.0).clamp(-0.6, 0.6);
        Transform::from_translation(self.at(s)).looking_to(d, up)
    }

    /// Metros recorridos a los `t` segundos de salir.
    fn travelled(&self, t: f32) -> f32 {
        let i = self.clock.partition_point(|c| *c <= t);
        if i >= self.clock.len() {
            return self.len();
        }
        let (a, b) = (self.clock[i.max(1) - 1], self.clock[i.max(1)]);
        (i.max(1) as f32 - 1.0 + ((t - a) / (b - a)).clamp(0.0, 1.0)) * STEP
    }

    fn seconds(&self) -> f32 {
        *self.clock.last().unwrap()
    }

    /// Lo que se ve al ir por el metro `s`: ojo y punto de mira.
    fn view(&self, s: f32) -> (Vec3, Vec3) {
        (self.soft(s - 5.0, 2.4) + Vec3::Y * 3.5, self.soft(s + 8.5, 3.6) + Vec3::Y * 1.75)
    }

    /// Distancia en planta de un punto a la vía.
    fn clearance(&self, q: Vec2) -> f32 {
        self.p.iter().step_by(4).map(|p| p.xz().distance(q)).fold(f32::MAX, f32::min)
    }
}

/// Dónde cae un punto en la pantalla, en medias alturas desde el centro, y a qué distancia está.
fn project((eye, look): (Vec3, Vec3), p: Vec3) -> Option<(Vec2, f32)> {
    let f = (look - eye).normalize();
    let r = f.cross(Vec3::Y).normalize();
    let d = p - eye;
    let z = d.dot(f);
    (z > 0.5).then(|| (Vec2::new(d.dot(r), d.dot(r.cross(f))) / (z * (FOV / 2.0).tan()), z))
}

// ---------------------------------------------------------------- Globos

#[derive(Clone, Copy, Debug)]
struct Target {
    /// Metro de la vía junto al que flota.
    s: f32,
    at: Vec3,
    gold: bool,
    kind: usize,
    popped: bool,
}

impl Target {
    fn radius(&self) -> f32 {
        if self.gold { 0.62 } else { 0.8 }
    }

    fn center(&self, t: f32) -> Vec3 {
        self.at + Vec3::Y * 0.3 * (t * 1.7 + self.s).sin()
    }

    fn near(&self, s: f32) -> bool {
        (PAST..SIGHT).contains(&(self.s - s))
    }
}

/// ¿Se ve bien al llegar? Ni fuera de cuadro ni tapado por quienes van en el vagón.
fn in_sight(track: &Track, s: f32, at: Vec3) -> bool {
    (0..5).all(|k| {
        project(track.view(s - 24.0 + 3.5 * k as f32), at).is_some_and(|(q, _)| q.x.abs() < 1.35 && (-0.62..0.8).contains(&q.y) && (q.x.abs() > 0.5 || q.y > -0.12))
    })
}

/// Reparte los globos por todo el recorrido, en grupos y con alguno dorado.
fn balloons(seed: usize) -> Vec<Target> {
    let track = track();
    let mut out: Vec<Target> = vec![];
    let mut s = 26.0;
    let mut k = seed;
    while s < track.len() - 16.0 {
        let group = 2 + (dice(k) * 1.7) as usize;
        let tight = (track.tunnel[0] - 3.0..track.tunnel[1] + 3.0).contains(&s);
        for j in 0..group {
            let side = track.nose(s).cross(Vec3::Y).normalize();
            for a in 0..14 {
                let id = k + j * 17 + a * 5;
                let lat = (dice(id) * 2.0 - 1.0) * if tight { 1.7 } else { 7.0 };
                let up = if tight { 1.6 + 1.2 * dice(id + 1) } else { 1.4 + 4.6 * dice(id + 1) };
                let here = s + 1.6 * j as f32;
                let at = track.at(here) + side * lat + Vec3::Y * up;
                if at.y > 1.6 && in_sight(track, here, at) && out.iter().rev().take(6).all(|o| o.at.distance(at) > 2.3) {
                    let gold = j == 0 && (k - seed).is_multiple_of(3);
                    out.push(Target { s: here, at, gold, kind: id % 6, popped: false });
                    break;
                }
            }
        }
        k += 1;
        s += 8.0;
    }
    out
}

/// Vuelta en marcha, sin escena.
struct Ride {
    targets: Vec<Target>,
    last: [f32; 2],
    points: [u32; 2],
}

impl Ride {
    fn new(seed: usize) -> Self {
        Self { targets: balloons(seed), last: [-9.0; 2], points: [0; 2] }
    }

    fn total(&self) -> u32 {
        self.points[0] + self.points[1]
    }

    /// Dispara al punto `aim` de la pantalla. `None` si aún está cargando; si no, qué globo cae.
    fn shoot(&mut self, i: usize, aim: Vec2, t: f32) -> Option<Option<usize>> {
        if t < SAFETY || t - self.last[i] < RELOAD {
            return None;
        }
        self.last[i] = t;
        let s = track().travelled(t);
        let view = track().view(s);
        let hit = self.targets.iter().enumerate().filter(|(_, b)| !b.popped && b.near(s)).filter_map(|(k, b)| {
            let (q, z) = project(view, b.center(t))?;
            // Un margen para dedos gordos y pulsos temblorosos.
            (q.distance(aim) < b.radius() / (z * (FOV / 2.0).tan()) + 0.045).then_some((k, z))
        }).min_by(|a, b| a.1.total_cmp(&b.1)).map(|h| h.0);
        if let Some(k) = hit {
            self.targets[k].popped = true;
            self.points[i] += if self.targets[k].gold { GOLDEN } else { 1 };
        }
        Some(hit)
    }
}

/// Puntería de la CPU: lleva la mirilla hasta su globo y dispara cuando cree que ya está.
#[derive(Clone, Debug, Default)]
struct Gunner {
    aim: Vec2,
    want: Option<usize>,
    miss: Vec2,
    wait: f32,
}

impl Gunner {
    /// `true` si aprieta el gatillo.
    fn think(&mut self, i: usize, ride: &Ride, other: Option<usize>, t: f32, dt: f32, lv: Difficulty) -> bool {
        let s = track().travelled(t);
        let view = track().view(s);
        let alive = |k: usize| !ride.targets[k].popped && ride.targets[k].near(s);
        self.wait -= dt;
        if t < SAFETY {
            return false;
        }
        if !self.want.is_some_and(alive) {
            self.want = None;
            if self.wait > 0.0 {
                return false;
            }
            // Cada uno mira por su lado; a por los dorados van los dos.
            let side = i as f32 * 2.0 - 1.0;
            self.want = (0..ride.targets.len()).filter(|k| alive(*k) && Some(*k) != other).filter_map(|k| {
                let (q, z) = project(view, ride.targets[k].center(t))?;
                (q.x.abs() < 1.7 && q.y.abs() < 0.95).then(|| (k, q.distance(self.aim) - 0.35 * side * q.x + z * 0.012 - if ride.targets[k].gold { 0.8 } else { 0.0 }))
            }).min_by(|a, b| a.1.total_cmp(&b.1)).map(|x| x.0);
            let sd = by_level(lv, [0.12, 0.085, 0.055]);
            self.miss = Vec2::new(gauss(0.0, sd), gauss(0.0, sd));
            self.wait = by_level(lv, [1.0, 0.75, 0.48]) * (0.7 + 0.6 * rand::random::<f32>());
        }
        let Some((q, _)) = self.want.and_then(|k| project(view, ride.targets[k].center(t))) else { return false };
        let to = q + self.miss - self.aim;
        self.aim += to.clamp_length_max(by_level(lv, [1.5, 2.0, 2.8]) * dt).lerp(to * (1.0 - (-9.0 * dt).exp()), 0.5);
        self.aim = self.aim.clamp(Vec2::new(-16.0 / 9.0, -1.0), Vec2::new(16.0 / 9.0, 1.0));
        let fire = to.length() < 0.06 && self.wait <= 0.0 && t - ride.last[i] >= RELOAD;
        if fire {
            // Si falla, afina y lo vuelve a intentar.
            self.miss *= 0.5;
            self.wait = by_level(lv, [1.0, 0.75, 0.48]);
        }
        fire
    }
}

// ---------------------------------------------------------------- Escena

#[derive(Resource)]
struct Fair {
    ride: Ride,
    guns: [Gunner; 2],
    marks: Vec<Entity>,
    car: Entity,
    click: f32,
    dropped: bool,
    over: bool,
}

/// Mirilla de un jugador en la pantalla.
#[derive(Component)]
struct Sight(usize);

pub fn plugin(app: &mut App) {
    install(app, MinigameId::CoopCoasterPop, setup, (play, sights).chain());
}

const TINTS: [Color; 6] = [hex(0xff5a6e), hex(0x3fa9f5), hex(0x5fd068), hex(0xff8fd0), hex(0xa678f0), hex(0xff9a3c)];

/// Globo centrado en el origen, con su cordel; los dorados llevan estrella.
fn float(kind: usize) -> Geo {
    let mut g = Geo::new();
    let gold = kind == TINTS.len();
    let c = if gold { hex(0xffc928) } else { TINTS[kind] };
    g.append(&balloon(c), xyz(0.0, -1.18, 0.0));
    g.tex(Tex::Cloth).tube(&(0..=6).map(|k| Vec3::new(0.09 * (k as f32 * 1.3).sin(), -1.2 - 0.24 * k as f32, 0.0)).collect::<Vec<_>>(), 0.018, CREAM);
    if gold {
        // Estrellas por los cuatro costados: se reconocen desde cualquier curva.
        for k in 0..4 {
            let q = Quat::from_rotation_y(k as f32 * PI / 2.0);
            g.tex(Tex::Lamp).prism(&star_outline(5, 0.52, 0.24), 0.1, Transform::from_translation(q * Vec3::Z * 0.97).with_rotation(q), hex(0xfff6cf));
        }
        g.tex(Tex::Metal).torus(Vec3::ZERO, 1.42, 0.05, hex(0xffe27a));
    } else {
        g.tex(Tex::Plain).ellipsoid(Vec3::new(-0.42, 0.5, 0.72), Vec3::new(0.13, 0.2, 0.08), lighten(c, 0.75));
    }
    g
}

/// El vagón, con el morro hacia −Z y dos asientos.
fn wagon() -> Geo {
    let mut g = Geo::new();
    let (red, gold, cream) = (hex(0xf0434c), hex(0xffc93a), CREAM);
    g.tex(Tex::Metal).rounded_box(Vec3::new(0.0, 0.42, 0.0), Vec3::new(1.08, 0.2, 1.5), 0.14, darken(red, 0.25));
    for s in [-1.0f32, 1.0] {
        g.tex(Tex::Plain).rounded_box(Vec3::new(s * 1.02, 0.82, 0.05), Vec3::new(0.11, 0.42, 1.45), 0.1, red);
        g.tex(Tex::Metal).capsule(Vec3::new(s * 1.02, 1.26, 1.4), Vec3::new(s * 1.02, 1.26, -1.2), 0.06, 0.06, gold);
        g.tex(Tex::Plain).prism(&star_outline(5, 0.3, 0.14), 0.05, xyz(s * 1.15, 0.82, 0.2).with_rotation(Quat::from_rotation_y(s * PI / 2.0)), cream);
        for z in [-0.95f32, 0.95] {
            let hub = Vec3::new(s * 0.72, 0.17, z);
            g.tex(Tex::Metal).append(Geo::new().tex(Tex::Metal).cylinder(Vec3::ZERO, 0.24, 0.14, 0.03, hex(0x4a5266)), Transform::from_translation(hub).with_rotation(Quat::from_rotation_z(PI / 2.0)));
        }
        g.tex(Tex::Velvet).rounded_box(Vec3::new(s * 0.48, 0.78, 0.6), Vec3::new(0.42, 0.14, 0.4), 0.1, hex(0x3b59c4));
        // Pistolas de corcho sobre el morro.
        let gun = Vec3::new(s * 0.52, 1.36, -1.25);
        g.tex(Tex::Metal).capsule(gun, gun + Vec3::new(0.0, 0.1, -0.55), 0.1, 0.12, PLAYER_COLORS[(s > 0.0) as usize]).capsule(gun - Vec3::Y * 0.4, gun, 0.05, 0.05, gold);
    }
    g.tex(Tex::Plain).rounded_box(Vec3::new(0.0, 0.98, 1.34), Vec3::new(1.05, 0.5, 0.12), 0.1, red);
    g.tex(Tex::Velvet).rounded_box(Vec3::new(0.0, 1.02, 1.2), Vec3::new(0.9, 0.42, 0.08), 0.08, hex(0x3b59c4));
    g.tex(Tex::Plain).prism(&heart_outline(0.36), 0.06, xyz(0.0, 0.95, 1.46), gold);
    // Morro redondo con cara de dragón simpático.
    g.ellipsoid(Vec3::new(0.0, 0.78, -1.45), Vec3::new(1.05, 0.52, 0.75), red).ellipsoid(Vec3::new(0.0, 0.6, -1.72), Vec3::new(0.78, 0.26, 0.6), cream);
    for s in [-1.0f32, 1.0] {
        g.ball(Vec3::new(s * 0.45, 1.18, -1.75), 0.22, Color::WHITE).ball(Vec3::new(s * 0.45, 1.2, -1.92), 0.1, COAL);
        g.cone(Vec3::new(s * 0.75, 1.12, -1.4), 0.12, 0.42, gold).ball(Vec3::new(s * 0.2, 0.86, -2.2), 0.05, COAL);
    }
    g
}

fn seat(i: usize) -> Vec3 {
    Vec3::new(i as f32 * 0.98 - 0.49, 0.62, 0.42)
}

/// Raíles, traviesas y el entramado de madera que lo sostiene todo.
fn rails(track: &Track) -> Geo {
    let mut g = Geo::new();
    let (red, steel) = (hex(0xf2505a), hex(0xb9c2d0));
    let n = (track.len() / 1.0) as usize;
    let frames: Vec<Transform> = (0..=n).map(|k| track.pose(k as f32 * track.len() / n as f32)).collect();
    for x in [-0.72f32, 0.72] {
        g.tex(Tex::Metal).tube(&frames.iter().map(|f| f.transform_point(Vec3::new(x, 0.0, 0.0))).collect::<Vec<_>>(), 0.075, red);
    }
    g.tube(&frames.iter().map(|f| f.transform_point(Vec3::new(0.0, -0.42, 0.0))).collect::<Vec<_>>(), 0.15, steel);
    for (k, f) in frames.iter().enumerate().take(n) {
        g.tex(Tex::Wood).block_q(f.transform_point(Vec3::new(0.0, -0.13, 0.0)), f.rotation, Vec3::new(0.98, 0.05, 0.13), if k % 2 == 0 { OAK } else { lighten(OAK, 0.2) });
        if k % 6 != 0 {
            continue;
        }
        // Caballete: dos patas abiertas, travesaños y aspas.
        let side = (f.rotation * Vec3::X).with_y(0.0).normalize();
        let top = f.translation - Vec3::Y * 0.5;
        let foot = |s: f32, y: f32| (top + side * s * (0.75 + 0.16 * (top.y - y))).with_y(y);
        for s in [-1.0f32, 1.0] {
            g.tex(Tex::Wood).capsule(foot(s, top.y), foot(s, -0.2), 0.13, 0.16, CREAM);
            g.tex(Tex::Concrete).cylinder(foot(s, 0.0) - Vec3::Y * 0.1, 0.38, 0.3, 0.05, hex(0xc9c4bc));
        }
        g.tex(Tex::Wood).capsule(foot(-1.15, top.y), foot(1.15, top.y), 0.12, 0.12, OAK);
        let floors = (top.y / 3.4) as usize;
        for j in 0..floors {
            let (a, b) = (top.y - 3.4 * j as f32, top.y - 3.4 * (j + 1) as f32);
            g.capsule(foot(-1.0, b), foot(1.0, b), 0.08, 0.08, OAK).capsule(foot(-1.0, a), foot(1.0, b), 0.055, 0.055, CREAM).capsule(foot(1.0, a), foot(-1.0, b), 0.055, 0.055, CREAM);
            // Largueros hasta el caballete siguiente.
            if let Some(next) = frames.get(k + 6) {
                let to = (next.translation - Vec3::Y * (0.5 + 3.4 * (j + 1) as f32)).max(Vec3::new(f32::MIN, 0.1, f32::MIN));
                g.capsule(top.with_y(b), to, 0.06, 0.06, OAK);
            }
        }
    }
    g
}

fn castle() -> Geo {
    let mut g = Geo::new();
    let (wall, roof) = (hex(0xffe3ee), [hex(0x5a8df0), hex(0xf0637f), hex(0x8f6be8)]);
    g.tex(Tex::Masonry).block(Vec3::new(0.0, 5.0, 0.0), Vec3::new(9.0, 5.0, 4.0), wall);
    for k in 0..13 {
        g.block(Vec3::new(-8.6 + 1.43 * k as f32, 10.5, 3.7), Vec3::new(0.42, 0.55, 0.4), wall);
    }
    for (k, (x, z, r, h)) in [(-9.0f32, 2.0f32, 2.2f32, 14.0f32), (9.0, 2.0, 2.2, 14.0), (-3.6, -2.0, 1.9, 19.0), (3.6, -2.0, 1.9, 19.0), (0.0, -1.0, 2.6, 24.0)].into_iter().enumerate() {
        g.tex(Tex::Masonry).cylinder(Vec3::new(x, 0.0, z), r, h, 0.1, wall).cylinder(Vec3::new(x, h - 0.5, z), r * 1.18, 0.9, 0.1, CREAM);
        g.tex(Tex::Cloth).cone(Vec3::new(x, h + 0.3, z), r * 1.3, r * 2.7, roof[k % 3]);
        g.append(&flag(PLAYER_COLORS[k % 8], 2.2), xyz(x, h + r * 2.6, z));
        for j in 0..3 {
            g.tex(Tex::Lamp).ellipsoid(Vec3::new(x, h - 3.0 - 3.4 * j as f32, z + r * 0.97), Vec3::new(0.42, 0.72, 0.12), hex(0xffe39a));
        }
    }
    g.tex(Tex::Wood).ellipsoid(Vec3::new(0.0, 0.4, 4.0), Vec3::new(1.9, 4.2, 0.2), WALNUT);
    g
}

/// Carpa de circo a rayas.
fn big_top(c: Color) -> Geo {
    let mut g = Geo::new();
    let n = 16;
    for k in 0..n {
        let col = if k % 2 == 0 { c } else { CREAM };
        let a = |u: f32| -(k as f32 + u) / n as f32 * TAU;
        g.tex(Tex::Cloth).surface(3, 4, false, |u, v| Vec3::new(a(u).cos() * 5.0, 3.0 * (1.0 - v), a(u).sin() * 5.0).with_y(3.0 * v), |_, _| col);
        g.surface(3, 8, false, |u, v| {
            let r = 5.5 * (1.0 - v);
            Vec3::new(a(u).cos() * r, 2.8 + 4.4 * v.powf(1.5), a(u).sin() * r)
        }, |_, _| col);
        g.ball(Vec3::new(a(0.5).cos() * 5.45, 2.7, a(0.5).sin() * 5.45), 0.34, lighten(col, 0.2));
    }
    g.append(&flag(hex(0xffc93a), 2.0), xyz(0.0, 7.1, 0.0));
    g
}

/// Noria sin cabinas, en el plano XY.
fn big_wheel() -> Geo {
    let mut g = Geo::new();
    for z in [-0.7f32, 0.7] {
        g.tex(Tex::Metal).torus_oriented(Vec3::Z * z, Quat::from_rotation_x(PI / 2.0), 9.0, 0.16, hex(0xff8fc0));
        g.torus_oriented(Vec3::Z * z, Quat::from_rotation_x(PI / 2.0), 5.0, 0.1, CREAM);
    }
    for k in 0..12 {
        let a = k as f32 / 12.0 * TAU;
        let d = Vec3::new(a.cos(), a.sin(), 0.0);
        for z in [-0.7f32, 0.7] {
            g.tex(Tex::Metal).capsule(Vec3::Z * z, d * 9.0 + Vec3::Z * z, 0.08, 0.08, CREAM);
            g.tex(Tex::Lamp).ball(d * 7.0 + Vec3::Z * z * 1.2, 0.2, TINTS[k % 6]);
        }
        g.tex(Tex::Metal).capsule(d * 9.0 - Vec3::Z, d * 9.0 + Vec3::Z, 0.1, 0.1, hex(0xffc93a));
        g.tex(Tex::Plain).sphere(d * 9.4, 0.85, TINTS[k % 6]);
    }
    g.tex(Tex::Metal).ball(Vec3::ZERO, 1.1, hex(0xffc93a));
    g
}

fn scenery(kit: &mut Kit) -> Vec<Entity> {
    let track = track();
    // Lago en el hueco de la primera curva.
    let lake = Vec3::new(25.0, 0.0, -42.0);
    let edge = |u: f32| 13.5 + 1.6 * (u * TAU * 3.0).sin() + 0.9 * (u * TAU * 5.0).cos();
    let ring = |r: f32, y: f32, u: f32| lake + Vec3::new((-u * TAU).cos() * r, y, (-u * TAU).sin() * r);
    let set = kit.scenery("feria: parque", 0, || {
        let mut g = Geo::new();
        let mid = xyz(26.0, 0.0, -6.0);
        let mut land = Geo::new();
        meadow(&mut land, Tex::Grass, 0.0, 86.0, 230.0, hex(0x86cf55));
        g.append(&land, mid);
        // Colinas en redondo.
        for k in 0..18usize {
            let a = k as f32 / 18.0 * TAU + 0.2 * dice(k);
            let r = 16.0 + 14.0 * dice(k + 7);
            g.tex(Tex::Grass).ellipsoid(Vec3::new(26.0 + a.cos() * 125.0, -r * 0.2, -6.0 + a.sin() * 125.0), Vec3::new(r * 1.7, r * 0.8, r * 1.4), mix(hex(0x5fae55), hex(0xa4d86a), dice(k + 20)));
        }
        g.tex(Tex::Sand).surface(48, 2, true, |u, v| ring(edge(u) + 1.5 - 2.6 * v, 0.04 + 0.05 * v, u), |_, _| hex(0xffe6b0));
        // El parque: castillo, carpas, casetas, público y globos aerostáticos.
        g.append(&castle(), put(4.0, 0.0, -112.0, 0.0, 1.25));
        for (k, (x, z, s)) in [(14.0f32, -20.0f32, 1.0f32), (12.0, 24.0, 1.2), (66.0, -66.0, 1.3), (38.0, 2.0, 0.9), (72.0, 44.0, 1.2), (28.0, 78.0, 1.3), (-22.0, 40.0, 1.2)].into_iter().enumerate() {
            g.append(&big_top(TINTS[(k * 2 + 1) % 6]), put(x, 0.0, z, k as f32, s));
        }
        for (k, (x, z, a)) in [(-9.0f32, -20.0f32, 1.4f32), (-9.5, -33.0, 1.6), (-10.0, -46.0, 1.5), (-9.0, 22.0, 1.6), (38.0, 40.0, 0.4), (64.0, -20.0, -1.4), (64.0, -32.0, -1.6), (40.0, 68.0, PI), (29.0, 68.0, PI)].into_iter().enumerate() {
            g.append(&house(4.2, 3.2, TINTS[k % 6], k), put(x, 0.0, z, a, 1.25));
        }
        for (k, (x, z, a)) in [(-6.4f32, -9.0f32, 1.35f32), (9.0, 8.0, -1.4), (60.0, 20.0, -1.2), (34.0, 33.0, 2.8)].into_iter().enumerate() {
            g.append(&stand(7.0, 3, 21 + 50 * k), put(x, 0.0, z, a, 1.1));
        }
        // Estación: andén de tablones, marquesina a rayas y banderines.
        for s in [-1.0f32, 1.0] {
            g.tex(Tex::Wood).rounded_box(Vec3::new(s * 2.9, 0.95, 0.0), Vec3::new(1.4, 0.95, 6.5), 0.06, OAK);
            for z in [-5.6f32, 0.0, 5.6] {
                g.tex(Tex::Metal).capsule(Vec3::new(s * 3.9, 1.8, z), Vec3::new(s * 3.9, 6.6, z), 0.13, 0.13, hex(0xf2505a));
            }
            // Por dentro y por fuera.
            for under in [false, true] {
                g.tex(Tex::Stripes).surface(24, 6, false, |u, v| {
                    let u = if (s > 0.0) != under { u } else { 1.0 - u };
                    Vec3::new(s * (4.9 - 4.9 * v), 6.4 + 1.5 * (v * PI / 2.0).sin() - 0.04 * under as u8 as f32, 6.4 - 12.8 * u)
                }, |_, _| Color::WHITE);
            }
            string_lights(&mut g, Vec3::new(s * 4.8, 6.4, 6.4), Vec3::new(s * 4.8, 6.4, -6.4), 0.5);
            bunting(&mut g, Vec3::new(s * 3.9, 6.4, -6.0), Vec3::new(s * 5.2, 5.2, -22.0), 1.2);
            g.append(&lamp_post(), put(s * 5.2, 0.0, -22.0, 0.0, 1.5));
        }
        // Túnel de arcos de bombillas.
        let (from, to) = (track.tunnel[0], track.tunnel[1]);
        let arches = ((to - from) / 2.6) as usize;
        for k in 0..=arches {
            let f = track.pose(from + (to - from) * k as f32 / arches as f32);
            let q = Quat::from_rotation_y(f.rotation.to_euler(EulerRot::YXZ).0);
            let hoop: Vec<Vec3> = (0..=20).map(|j| {
                let a = -0.5 + (PI + 1.0) * j as f32 / 20.0;
                f.translation + q * Vec3::new(a.cos() * 3.7, 1.7 + a.sin() * 3.7, 0.0)
            }).collect();
            g.tex(Tex::Metal).tube(&hoop, 0.16, TINTS[k % 6]);
            for p in hoop.iter().step_by(2) {
                g.tex(Tex::Lamp).ball(*p + (f.translation + Vec3::Y * 1.7 - *p) * 0.07, 0.17, hex(0xfff0a8));
            }
        }
        g
    });
    let mut kids = vec![];
    let mut w = Geo::new();
    w.tex(Tex::Water).surface(48, 10, true, |u, v| ring(edge(u) * (1.0 - v), 0.12, u), |_, _| Color::WHITE);
    w.weigh(|p, _| Vec4::new(smooth(14.5, 8.5, p.distance(lake)) * 0.9 + 0.06, 0.0, 0.0, 1.0));
    let sea = kit.mats.sea.clone();
    kids.push(kit.geo(w, &sea, Transform::IDENTITY));
    for k in 0..4 {
        let at = lake + Vec3::new(-6.0 + 4.0 * k as f32, 0.1, 3.0 * (k as f32 * 2.0).sin());
        let mut b = Geo::new();
        // Barcas con forma de cisne.
        b.tex(Tex::Plain).ellipsoid(Vec3::new(0.0, 0.3, 0.0), Vec3::new(0.8, 0.5, 1.3), Color::WHITE).tube_tapered(&[Vec3::new(0.0, 0.4, 0.9), Vec3::new(0.0, 1.2, 1.35), Vec3::new(0.0, 1.9, 1.1), Vec3::new(0.0, 2.0, 1.35)], |_| 0.17, Color::WHITE);
        b.ball(Vec3::new(0.0, 2.02, 1.35), 0.25, Color::WHITE).cone(Vec3::new(0.0, 1.98, 1.55), 0.09, 0.2, hex(0xff9a3c));
        let e = kit.toy(b, Transform::from_translation(at).with_rotation(Quat::from_rotation_y(k as f32 * 1.9)));
        kit.commands.entity(e).insert(Bob { base: at, amp: 0.08, speed: 1.6, phase: k as f32 });
        kids.push(e);
    }
    kids.push(set);
    kids.push(kit.scenery("feria: raíles", 0, || rails(track)));
    // Noria que gira.
    let hub = Vec3::new(76.0, 11.0, 4.0);
    let turn = Quat::from_rotation_y(-1.1);
    let mut legs = Geo::new();
    for s in [-1.0f32, 1.0] {
        for z in [-1.0f32, 1.0] {
            legs.tex(Tex::Metal).capsule(Vec3::new(0.0, 0.0, z * 1.3), Vec3::new(s * 4.6, -11.0, z * 2.2), 0.2, 0.26, hex(0x5a8df0));
        }
    }
    kids.push(kit.toy(legs, Transform::from_translation(hub).with_rotation(turn)));
    let pivot = kit.root(Transform::from_translation(hub).with_rotation(turn));
    let wheel = kit.toy(big_wheel(), Transform::IDENTITY);
    kit.commands.entity(wheel).insert(Spin(Vec3::Z * 0.22));
    kit.adopt(pivot, &[wheel]);
    kids.push(pivot);
    // Arboleda: pocas mallas, muchas copias.
    let shades = [hex(0x55b04a), hex(0x7cc552), hex(0x9bd04e), hex(0x3f9d58)];
    for k in 0..190usize {
        let p = Vec2::new(-46.0 + 150.0 * dice(k * 3), -104.0 + 200.0 * dice(k * 3 + 1));
        let size = 2.6 + 1.6 * dice(k * 3 + 2);
        if track.clearance(p) < 7.0 + size * 0.7 || p.distance(lake.xz()) < 17.0 || p.distance(hub.xz()) < 14.0 || (p.x.abs() < 14.0 && p.y > -56.0 && p.y < 30.0 && k % 3 > 0) {
            continue;
        }
        let (name, kind, at) = (if k % 4 == 3 { "pino-feria" } else { "arbol-feria" }, k % 4, put(p.x, -0.1, p.y, k as f32, size));
        let mesh = kit.cached_kind(name, kind, || if kind == 3 { props::pine(shades[3], 2.0) } else { props::tree(shades[kind], kind as f32) });
        let m = kit.mats.toy.clone();
        kids.push(kit.commands.spawn((Mesh3d(mesh), MeshMaterial3d(m), at)).id());
    }
    for k in 0..90usize {
        let p = Vec2::new(-14.0 + 84.0 * dice(k * 5 + 1), -84.0 + 152.0 * dice(k * 5 + 2));
        if track.clearance(p) < 3.4 || p.distance(lake.xz()) < 16.5 {
            continue;
        }
        let c = k % 4;
        let mesh = kit.cached_kind("flores-feria", c, || props::flowers([hex(0xff6fa5), hex(0xffd23a), hex(0xff8a3a), Color::WHITE][c], c as f32));
        let m = kit.mats.toy.clone();
        kids.push(kit.commands.spawn((Mesh3d(mesh), MeshMaterial3d(m), put(p.x, 0.0, p.y, k as f32, 2.4))).id());
    }
    for (k, at) in [Vec3::new(-20.0, 26.0, -80.0), Vec3::new(40.0, 34.0, -110.0), Vec3::new(70.0, 24.0, 70.0), Vec3::new(10.0, 30.0, 100.0)].into_iter().enumerate() {
        let e = kit.toy(blimp(TINTS[(k * 2) % 6]), Transform::from_translation(at).with_scale(Vec3::splat(3.4)));
        kit.commands.entity(e).insert(Cross { velocity: Vec3::X * (1.2 - 2.4 * (k % 2) as f32), limit: 110.0 });
        kids.push(e);
    }
    kids.extend(crate::sky::spawn(kit, hex(0xffeed2), hex(0x42aef2)));
    kids
}

/// Encuadre de presentación: el vagón de frente, en la estación.
fn portrait(s: f32) -> (Vec3, Vec3) {
    let p = track().at(s);
    (p + Vec3::new(2.6, 2.3, -7.2), p + Vec3::new(0.0, 1.45, 0.0))
}

/// La cámara de verdad: empieza de frente, rodea el vagón y se coloca detrás; al llegar, vuelve.
fn camera(t: f32) -> (Vec3, Vec3) {
    let track = track();
    let s = track.travelled(t);
    let k = smooth(0.2, SAFETY, t) * (1.0 - smooth(0.0, 1.8, t - track.seconds()));
    let (behind, front) = (track.view(s), portrait(s));
    if k >= 1.0 {
        return behind;
    }
    // Da la vuelta por fuera, sin atravesar a nadie.
    let pivot = track.at(s) + Vec3::Y * 1.6;
    let (a, b) = (front.0 - pivot, behind.0 - pivot);
    let (from, to) = (a.x.atan2(a.z), b.x.atan2(b.z) + if b.x.atan2(b.z) < 0.0 { TAU } else { 0.0 });
    let around = from + (if to > PI { to - TAU } else { to } - from) * k;
    let far = a.xz().length() + (b.xz().length() - a.xz().length()) * k;
    (pivot + Vec3::new(around.sin() * far, a.y + (b.y - a.y) * k, around.cos() * far), front.1.lerp(behind.1, k))
}

fn setup(mut kit: Kit, session: Res<Session>, mut rig: ResMut<CameraRig>) {
    let root = scene_root(&mut kit);
    let mut kids = scenery(&mut kit);
    let ride = Ride::new((rand::random::<f32>() * 900.0) as usize);
    let pose = track().pose(0.0);
    let car = kit.toy(wagon(), pose);
    kids.push(car);
    for i in 0..session.len() {
        let e = player(&mut kit, &session, i, pose * Transform::from_translation(seat(i.min(1))).with_rotation(Quat::from_rotation_y(PI)), Anim::Sit);
        kids.push(e);
    }
    let m = kit.mats.toy.clone();
    let marks: Vec<Entity> = ride.targets.iter().map(|b| {
        let mesh = kit.cached_kind("globo-feria", if b.gold { TINTS.len() } else { b.kind }, || float(if b.gold { TINTS.len() } else { b.kind }));
        kit.commands.spawn((Mesh3d(mesh), MeshMaterial3d(m.clone()), Transform::from_translation(b.at).with_scale(HIDDEN))).id()
    }).collect();
    kids.extend(&marks);
    kit.adopt(root, &kids);
    let (eye, look) = camera(0.0);
    rig.cut_to(eye, look, FOV);
    // Mirillas: anillo, cuatro marcas y un punto, con el color de cada cual.
    let ui = canvas(&mut kit.commands, 6, |p| {
        for i in 0..2 {
            let c = accent(i);
            p.spawn((at(0.0, 0.0, 64.0, 64.0), Visibility::Hidden, Sight(i))).with_children(|p| {
                p.spawn((Node { border: UiRect::all(px(9.0)), border_radius: BorderRadius::MAX, ..at(0.0, 0.0, 64.0, 64.0) }, BorderColor::all(Color::WHITE)));
                p.spawn((Node { border: UiRect::all(px(5.0)), border_radius: BorderRadius::MAX, ..at(2.0, 2.0, 60.0, 60.0) }, BorderColor::all(c)));
                for (x, y, w, h) in [(29.0, -8.0, 6.0, 18.0), (29.0, 54.0, 6.0, 18.0), (-8.0, 29.0, 18.0, 6.0), (54.0, 29.0, 18.0, 6.0)] {
                    p.spawn((Node { border_radius: BorderRadius::all(px(3.0)), ..at(x, y, w, h) }, BackgroundColor(c)));
                }
                p.spawn((Node { border: UiRect::all(px(2.0)), border_radius: BorderRadius::MAX, ..at(27.0, 27.0, 10.0, 10.0) }, BackgroundColor(c), BorderColor::all(Color::WHITE)));
            });
        }
    });
    kit.commands.entity(ui).insert((SceneRoot, DespawnOnExit(Screen::Minigame)));
    kit.commands.insert_resource(Fair { ride, guns: [Gunner { aim: Vec2::new(-0.4, 0.1), ..default() }, Gunner { aim: Vec2::new(0.4, 0.1), ..default() }], marks, car, click: 0.0, dropped: false, over: false });
}

fn sights(s: Res<Fair>, run: Res<Run>, window: Query<&Window>, scale: Res<UiScale>, mut all: Query<(&Sight, &mut Node, &mut Visibility)>) {
    let Ok(w) = window.single() else { return };
    let half = w.height() / scale.0 / 2.0;
    for (m, mut n, mut v) in &mut all {
        *v = if s.over || run.phase != Phase::Play || run.t < SAFETY - 0.6 { Visibility::Hidden } else { Visibility::Inherited };
        let aim = s.guns[m.0].aim;
        (n.left, n.top) = (px(640.0 + aim.x * half - 32.0), px(360.0 - aim.y * half - 32.0));
    }
}

fn play(mut kit: Kit, mut table: Table, mut s: ResMut<Fair>, mut actors: Query<(&Actor, &mut Transform, &mut AvatarAnim)>, mut tf: Query<&mut Transform, Without<Actor>>) {
    let s = &mut *s;
    let track = track();
    let (t, dt, lv) = (table.t(), table.dt(), table.level());
    let run = track.travelled(t);
    let end = track.seconds();
    let view = camera(t);
    table.rig.cut_to(view.0, view.1, FOV);
    let bots = [0, 1].map(|i| table.bot(i));
    let mut fired = table.pressed();
    for i in 0..2 {
        if bots[i] {
            let other = bots[1 - i].then_some(s.guns[1 - i].want).flatten();
            if t < end && s.guns[i].think(i, &s.ride, other, t, dt, lv) {
                fired.push(i);
            }
        } else {
            s.guns[i].aim = table.aim(i) * Vec2::new(16.0 / 9.0, 1.0);
        }
    }
    let pose = track.pose(run);
    for i in fired.into_iter().filter(|i| *i < 2 && t < end) {
        let aim = s.guns[i].aim;
        let Some(hit) = s.ride.shoot(i, aim, t) else { continue };
        let f = (view.1 - view.0).normalize();
        let r = f.cross(Vec3::Y).normalize();
        let ray = f + (r * aim.x + r.cross(f) * aim.y) * (FOV / 2.0).tan();
        let to = hit.map_or(view.0 + ray * 26.0, |k| s.ride.targets[k].center(t));
        // El corcho sale de la pistola de cada uno.
        let cork = kit.cached_kind("corcho", i, || {
            let mut g = Geo::new();
            g.tex(Tex::Wood).capsule(Vec3::NEG_Y * 0.1, Vec3::Y * 0.1, 0.11, 0.13, OAK).tex(Tex::Plain).torus(Vec3::ZERO, 0.13, 0.04, PLAYER_COLORS[i]);
            g
        });
        let from = pose.transform_point(Vec3::new(i as f32 * 1.04 - 0.52, 1.5, -1.9));
        let m = kit.mats.toy.clone();
        let e = kit.commands.spawn((Mesh3d(cork), MeshMaterial3d(m), Transform::from_translation(from), Toss { from, to, height: 0.0, spin: Vec3::X * 9.0, t: 0.0, seconds: 0.14, vanish: true }, NotShadowCaster)).id();
        loose(&mut kit, e);
        let Some(b) = hit.map(|k| s.ride.targets[k]) else {
            sfx(&mut kit.commands, Sfx::Pop);
            continue;
        };
        burst(&mut kit, to, if b.gold { hex(0xffd23a) } else { TINTS[b.kind] }, if b.gold { 26 } else { 14 }, 0.2, if b.gold { 6.0 } else { 4.0 });
        pop_text(&mut kit, to, if b.gold { "+3" } else { "+1" }, if b.gold { 62.0 } else { 40.0 }, accent(i), 0.7);
        sfx(&mut kit.commands, Sfx::Burst);
        if b.gold {
            sfx(&mut kit.commands, Sfx::Good);
            kit.commands.write_message(Buzz(i, Haptic::Good));
        }
    }
    let mut set = |e: Entity, to: Transform| {
        if let Ok(mut p) = tf.get_mut(e) {
            *p = to;
        }
    };
    for (b, e) in s.ride.targets.iter().zip(&s.marks) {
        let ahead = b.s - run;
        let k = if b.popped || ahead < -4.0 { 0.0 } else { smooth(SIGHT + 4.0, SIGHT - 1.0, ahead) };
        set(*e, if k <= 0.0 { Transform::from_scale(HIDDEN) } else { Transform::from_translation(b.center(t)).with_rotation(Quat::from_euler(EulerRot::YXZ, if b.gold { t * 1.6 } else { b.s }, 0.0, 0.1 * (t * 1.3 + b.s).sin())).with_scale(Vec3::splat(b.radius() * k)) });
    }
    set(s.car, pose);
    // La cadena de la subida y el grito de la bajada.
    let climbing = run < track.top;
    s.click += dt;
    if climbing && s.click > 0.42 && t < end {
        s.click = 0.0;
        sfx(&mut kit.commands, Sfx::Tick);
    }
    if !climbing && !s.dropped {
        s.dropped = true;
        sfx(&mut kit.commands, Sfx::Whoosh);
        sfx(&mut kit.commands, Sfx::Wind);
        shout(&mut kit.commands, "¡Agarraos!", hex(0xffd23a), 1.2);
        (0..2).for_each(|i| jolt(&mut kit, i));
    }
    let total = s.ride.total();
    if t >= end && !s.over {
        s.over = true;
        sfx(&mut kit.commands, Sfx::Bell);
        if total as f32 >= RANKS[2] {
            hooray(&mut kit, pose.transform_point(Vec3::Y * 3.0));
        }
    }
    let falling = track.nose(run).y < -0.22;
    for (a, mut p, mut anim) in &mut actors {
        let i = a.0.min(1);
        let lean = if s.over { 0.0 } else { -s.guns[i].aim.x * 0.3 };
        *p = pose * Transform::from_translation(seat(i)).with_rotation(Quat::from_rotation_y(PI + lean)).with_scale(Vec3::splat(0.86));
        anim.play(if s.over {
            if total as f32 >= RANKS[2] { Anim::Cheer } else { Anim::Sad }
        } else if falling && t - s.ride.last[i] > 0.9 {
            Anim::LookUp
        } else {
            Anim::Aim
        });
    }
    table.clock(if s.over { format!("{total} puntos") } else { format!("{} s · {total} {}", (end - t).max(0.0).ceil(), if total == 1 { "punto" } else { "puntos" }) });
    for i in 0..table.n() {
        let n = s.ride.points[i.min(1)];
        table.score(i, format!("{n} {}", if n == 1 { "punto" } else { "puntos" }));
        let text = if s.over {
            "¡Fin del viaje!"
        } else if run < 20.0 {
            "¡Preparaos! Ya se ven los primeros globos"
        } else {
            "Apunta y toca. Los dorados valen 3 puntos"
        };
        let on = !s.over;
        table.pad(i, text, on, Pad::Aim { action: Some("¡DISPARA!".into()) });
    }
    if t >= end + 2.8 {
        let whole: u32 = s.ride.targets.iter().map(|b| if b.gold { GOLDEN } else { 1 }).sum();
        table.record_pair(total as f32);
        table.finish_coop(Rank::above(total as f32, RANKS), format!("{total} de {whole} puntos"));
    }
}

pub fn miniature(kit: &mut Kit, kids: &mut Vec<Entity>) -> (Vec3, Vec3, f32, Color) {
    kids.extend(scenery(kit));
    let s = track().top + 13.0;
    let pose = track().pose(s);
    kids.push(kit.toy(wagon(), pose));
    for i in 0..2usize {
        kids.push(kit.avatar_playing(&dressed(i, [3, 6][i]), pose * Transform::from_translation(seat(i)).with_rotation(Quat::from_rotation_y(PI)), Anim::LookUp, i as f32));
    }
    for (k, (x, y, z)) in [(-2.6f32, 2.9f32, 0.4f32), (2.5, 3.3, 0.6), (-1.7, 4.6, 2.5), (2.6, 0.9, -1.6), (0.7, 4.7, 3.0)].into_iter().enumerate() {
        kids.push(kit.toy(float(if k == 1 { TINTS.len() } else { k }), Transform::from_translation(pose.transform_point(Vec3::new(x, y, z))).with_scale(Vec3::splat(0.8))));
    }
    (pose.transform_point(Vec3::new(1.7, 2.0, -7.2)), pose.transform_point(Vec3::new(0.0, 2.05, 0.0)), 0.74, hex(0x7cc8f4))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ride_is_smooth_and_the_right_length() {
        let track = track();
        let end = track.seconds();
        println!("{} m en {end} s; cima {} túnel {:?}", track.len(), track.top, track.tunnel);
        assert!((34.0..48.0).contains(&end), "{end}");
        assert!(track.travelled(0.0) == 0.0 && track.travelled(end + 1.0) == track.len());
        let dt = 1.0 / 60.0;
        let look = |t: f32| { let (e, l) = camera(t); (e, (l - e).normalize()) };
        let (mut worst, mut hop) = (0.0f32, 0.0f32);
        for k in 0..((end + 2.5) / dt) as usize {
            let ((e0, a), (e1, b)) = (look(k as f32 * dt), look((k + 1) as f32 * dt));
            // Al empezar y al acabar rodea el vagón, que está casi parado.
            if (3.0..end).contains(&(k as f32 * dt)) {
                worst = worst.max(a.angle_between(b) / dt);
            }
            hop = hop.max(e0.distance(e1) / dt);
            assert!(e0.is_finite() && b.is_finite() && e0.y > 1.5);
        }
        println!("giro {worst} rad/s, cámara a {hop} m/s");
        assert!(worst < 1.2 && hop < 16.0, "sin tirones: {worst} rad/s, {hop} m/s");
    }

    #[test]
    fn shots_go_where_the_crosshair_is() {
        let view = (Vec3::new(0.0, 2.0, 10.0), Vec3::new(0.0, 2.0, 0.0));
        let (q, z) = project(view, Vec3::new(0.0, 2.0, 0.0)).unwrap();
        assert!(q.length() < 1e-5 && (z - 10.0).abs() < 1e-4);
        let (q, _) = project(view, Vec3::new(2.0, 4.0, 0.0)).unwrap();
        assert!(q.x > 0.0 && q.y > 0.0, "derecha y arriba");
        assert!(project(view, Vec3::new(0.0, 2.0, 20.0)).is_none(), "detrás no se ve");
        let mut ride = Ride::new(5);
        let k = ride.targets.iter().position(|b| b.gold && b.s > 60.0).unwrap();
        let t = track().clock[((ride.targets[k].s - 15.0) / STEP) as usize];
        let aim = project(track().view(track().travelled(t)), ride.targets[k].center(t)).unwrap().0;
        assert_eq!(ride.shoot(1, aim + Vec2::Y * 3.0, t - 1.0), Some(None));
        assert_eq!(ride.shoot(0, aim, t), Some(Some(k)));
        assert_eq!(ride.shoot(0, aim, t + 0.1), None, "recargando");
        assert_eq!(ride.points, [GOLDEN, 0]);
    }

    #[test]
    fn balloons_can_always_be_seen() {
        for seed in [0, 77, 431] {
            let all = balloons(seed);
            let gold = all.iter().filter(|b| b.gold).count();
            println!("{} globos, {gold} dorados", all.len());
            assert!((60..130).contains(&all.len()) && gold >= 8);
            assert!(all.iter().all(|b| in_sight(track(), b.s, b.at)));
        }
    }

    fn trip(lv: Difficulty, seed: usize) -> u32 {
        let (mut ride, mut guns, mut t) = (Ride::new(seed), [Gunner::default(), Gunner::default()], 0.0);
        while t < track().seconds() {
            for i in 0..2 {
                let other = guns[1 - i].want;
                if guns[i].think(i, &ride, other, t, 1.0 / 30.0, lv) {
                    ride.shoot(i, guns[i].aim, t);
                }
            }
            t += 1.0 / 30.0;
        }
        ride.total()
    }

    #[test]
    fn two_bots_score_and_the_ranks_fit() {
        for lv in [Difficulty::Easy, Difficulty::Medium, Difficulty::Hard] {
            let all: Vec<u32> = (0..60).map(|k| trip(lv, k * 13)).collect();
            let ranks = [Rank::A, Rank::B, Rank::C, Rank::D].map(|r| all.iter().filter(|x| Rank::above(**x as f32, RANKS) == r).count());
            println!("{lv:?}: de {} a {}, media {}, A-D {ranks:?}", all.iter().min().unwrap(), all.iter().max().unwrap(), all.iter().sum::<u32>() / 60);
            if lv == Difficulty::Medium {
                assert!(ranks[1] + ranks[2] >= 50, "{ranks:?}");
            }
        }
        let whole: u32 = balloons(0).iter().map(|b| if b.gold { GOLDEN } else { 1 }).sum();
        println!("en total hay {whole}");
        assert!(whole as f32 > RANKS[0] * 1.25);
    }
}
