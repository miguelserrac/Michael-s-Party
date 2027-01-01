//! Pulso Sincronizado: ondas de luz que bajan por una pantalla gigante hasta la zona dorada.
//! Solo cuentan si los dos pulsan a la vez.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use super::decor::*;
use super::shared::*;
use super::table::*;
use super::*;
use crate::avatar::{Anim, AvatarAnim};
use crate::booth::dressed;
use crate::network::{Pad, Rhythm};
use crate::textures::Tex;

// ---------------------------------------------------------------- Reglas

/// Margen con la onda y, dentro de él, entre los dos.
const WINDOW: f32 = 0.21;
const TOGETHER: f32 = 0.165;
/// Clavado: los dos casi en el centro y casi a la vez.
const SHARP: f32 = 0.09;
/// Quien pulsa mucho antes de tiempo se queda sin esa onda: aporrear no sirve.
const HASTY: f32 = 0.3;
/// El rebote de la misma sacudida.
const ECHO: f32 = 0.17;
/// Lo que tarda una onda en bajar.
const FALL: f32 = 2.1;
const COMBO: u32 = 10;
/// Ondas al unísono para A, B y C.
const BARS: [f32; 3] = [43.0, 31.0, 20.0];

/// Compases de 8 tiempos: velocidad y en qué medios tiempos hay onda.
const SONG: [(f32, &str); 8] = [
    (96.0, "x...x...x...x..."),
    (100.0, "x...x...x.x.x..."),
    (106.0, "x..x..x.x...x.x."),
    (112.0, "x...x.x.x.x.x..."),
    (118.0, "x..x..x.x..x..x."),
    (124.0, "x.x.x...x.x.x.x."),
    (130.0, "x..x..x.x.x.x.x."),
    (134.0, "x.x.x..x..x.x..."),
];

/// Segundos en los que cae cada onda y pulso de cada momento.
fn chart() -> Vec<(f32, f32)> {
    let mut t = 2.6;
    let mut out = vec![];
    for (bpm, bar) in SONG {
        for c in bar.bytes() {
            if c == b'x' {
                out.push((t, bpm));
            }
            t += 30.0 / bpm;
        }
    }
    out
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Verdict {
    Sharp,
    Good,
    /// Los dos a tiempo, pero cada uno por su lado.
    Apart,
    Miss,
}

/// Qué pasa con una onda según el desfase de cada uno (en segundos; nada si no pulsó).
fn judge(off: [Option<f32>; 2]) -> Verdict {
    let [Some(a), Some(b)] = off else { return Verdict::Miss };
    let (far, gap) = (a.abs().max(b.abs()), (a - b).abs());
    if far > WINDOW {
        Verdict::Miss
    } else if gap > TOGETHER {
        Verdict::Apart
    } else if far <= SHARP && gap <= SHARP {
        Verdict::Sharp
    } else {
        Verdict::Good
    }
}

#[derive(Clone, Debug)]
struct Wave {
    at: f32,
    off: [Option<f32>; 2],
    done: Option<(f32, Verdict)>,
}

#[derive(Clone, Debug)]
struct Track {
    waves: Vec<Wave>,
    last: [f32; 2],
    combo: u32,
    best: u32,
    hits: u32,
}

impl Track {
    fn new() -> Self {
        Self { waves: chart().into_iter().map(|(at, _)| Wave { at, off: [None; 2], done: None }).collect(), last: [-9.0; 2], combo: 0, best: 0, hits: 0 }
    }

    /// Uno pulsa. Devuelve su desfase con la onda que le tocaba, si había alguna cerca.
    fn press(&mut self, i: usize, t: f32) -> Option<f32> {
        if t - self.last[i] < ECHO {
            return None;
        }
        let w = self.waves.iter_mut().filter(|w| w.done.is_none() && w.off[i].is_none()).min_by(|a, b| (a.at - t).abs().total_cmp(&(b.at - t).abs()))?;
        let off = t - w.at;
        if off.abs() > HASTY {
            return None;
        }
        self.last[i] = t;
        w.off[i] = Some(off);
        Some(off)
    }

    /// Cierra las ondas que ya no esperan a nadie.
    fn advance(&mut self, t: f32) -> Vec<(usize, Verdict)> {
        let mut out = vec![];
        for (k, w) in self.waves.iter_mut().enumerate() {
            if w.done.is_some() || !(w.off.iter().all(Option::is_some) || t > w.at + WINDOW) {
                continue;
            }
            let v = judge(w.off);
            w.done = Some((t, v));
            if matches!(v, Verdict::Sharp | Verdict::Good) {
                self.combo += 1;
                self.hits += 1;
                self.best = self.best.max(self.combo);
            } else {
                self.combo = 0;
            }
            out.push((k, v));
        }
        out
    }

    fn end(&self) -> f32 {
        self.waves[self.waves.len() - 1].at
    }
}

/// Desfase con el que pulsa una CPU.
fn slip(level: Difficulty) -> f32 {
    gauss(0.0, by_level(level, [0.125, 0.094, 0.042]))
}

// ---------------------------------------------------------------- Escena

const GILT: Color = hex(0xffc22e);
/// Centro de la zona dorada y de dónde salen las ondas.
const ZONE: f32 = 3.25;
const TOP: f32 = 8.6;
const WALL: f32 = -2.3;
const HALF: f32 = 5.0;
const SPOT: f32 = 2.5;
const POOL: usize = 9;

#[derive(Component, Clone, Copy)]
enum Part {
    Wave(usize),
    /// Resplandor de la zona dorada.
    Zone,
    /// Diana de cada uno, en su lado de la zona.
    Target(usize),
    /// Bombillas del combo: se encienden de una en una hasta diez.
    Pip(u32),
    Bar(usize),
    Cone,
    Ripple(usize),
    Beam(usize),
}

#[derive(Resource)]
struct Concert {
    track: Track,
    /// Cuándo pulsa cada CPU las próximas ondas.
    plan: [Vec<f32>; 2],
    pressed: [f32; 2],
    good: [bool; 2],
    pulse: f32,
    beat: u32,
    party: f32,
    miss: f32,
}

/// Onda de luz, mitad de cada color, de lado a lado de la pantalla.
fn wave_geo(colors: [Color; 2]) -> Geo {
    let mut g = Geo::new();
    for s in [-1.0f32, 1.0] {
        let c = colors[(s > 0.0) as usize];
        for (r, tone) in [(0.2, c), (0.085, lighten(c, 0.8))] {
            let z = if r < 0.1 { 0.15 } else { 0.0 };
            let pts: Vec<Vec3> = (0..=40).map(|i| { let u = i as f32 / 40.0; let x = s * (0.12 + u * (HALF - 0.45)); Vec3::new(x, 0.3 * (u * TAU * 2.5).sin() * (u * PI).sin().max(0.0).powf(0.6), z) }).collect();
            g.tube(&pts, r, tone);
        }
    }
    g.append(&crate::props::heart(Color::WHITE), xyz(0.0, 0.0, 0.22).with_scale(Vec3::splat(0.55)));
    g
}

/// Escenario, pantalla, torres de sonido, focos y público.
fn scenery(kit: &mut Kit) -> Vec<Entity> {
    let set = kit.scenery("coop_sync_press", 0, || {
        let mut g = Geo::new();
        let deck = hex(0x3b2a78);
        // Tarima con damero de luces y tres escalones hacia el público.
        g.tex(Tex::Concrete).block(Vec3::new(0.0, -0.35, 0.0), Vec3::new(9.2, 0.35, 3.6), deck);
        for k in 0..3 {
            g.tex(Tex::Concrete).block(Vec3::new(0.0, -0.35 - 0.24 * (k + 1) as f32, 3.6 + 0.35 * k as f32), Vec3::new(9.2 + 0.4 * k as f32, 0.35, 0.36), darken(deck, 0.12 * k as f32));
            g.tex(Tex::Lamp).block(Vec3::new(0.0, -0.09 - 0.24 * k as f32, 3.62 + 0.36 * k as f32), Vec3::new(9.1 + 0.4 * k as f32, 0.035, 0.02), [hex(0xff4fa0), hex(0x8a5cff), hex(0x35cfe8)][k]);
        }
        for i in 0..16 * 6 {
            let (x, z) = ((i % 16) as f32 - 7.5, (i / 16) as f32 - 2.2);
            let d = dice(i + 7);
            let c = [hex(0x5a3fb0), hex(0x47308f), hex(0x6a4cc4)][(i % 16 + i / 16) % 3];
            g.tex(if d > 0.9 { Tex::Lamp } else { Tex::Tiles }).block(Vec3::new(x * 1.12, 0.015, z), Vec3::new(0.52, 0.03, 0.46), if d > 0.9 { hex(0x7a4cff) } else { c });
        }
        // Peanas redondas, una por jugador, con su color.
        for (i, x) in [-SPOT, SPOT].into_iter().enumerate() {
            let at = Vec3::new(x, 0.0, 1.1);
            g.tex(Tex::Concrete).cylinder(at, 1.05, 0.34, 0.06, hex(0xf3ecff));
            g.tex(Tex::Lamp).torus(at + Vec3::Y * 0.2, 1.06, 0.055, PLAYER_COLORS[i]);
            g.lathe(at + Vec3::Y * 0.345, &[(0.95, 0.0), (0.8, 0.0)], 40, PLAYER_COLORS[i]);
            g.tex(Tex::Velvet).lathe(at + Vec3::Y * 0.345, &[(0.78, 0.0), (0.0, 0.0)], 40, darken(PLAYER_COLORS[i], 0.35));
        }
        // Pantalla: fondo oscuro con retícula, marco dorado y neones.
        let mid = (TOP + 0.9) / 2.0;
        g.tex(Tex::Plain).block(Vec3::new(0.0, mid, WALL - 0.12), Vec3::new(HALF + 0.35, mid + 0.35, 0.1), hex(0x1a1147));
        for k in 0..11 {
            let x = (k as f32 - 5.0) * HALF / 5.0;
            g.tex(Tex::Lamp).block(Vec3::new(x, mid, WALL), Vec3::new(if k == 5 { 0.03 } else { 0.014 }, mid, 0.01), if k == 5 { hex(0x6a50d8) } else { hex(0x33237a) });
        }
        for k in 0..9 {
            g.block(Vec3::new(0.0, 0.6 + k as f32, WALL), Vec3::new(HALF, 0.014, 0.01), hex(0x33237a));
        }
        let arch: Vec<Vec3> = (0..=30).map(|i| { let a = i as f32 / 30.0 * PI; Vec3::new((HALF + 0.75) * a.cos(), TOP + 0.35 + 1.5 * a.sin(), WALL + 0.05) }).collect();
        g.tex(Tex::Metal).tube(&arch, 0.24, GILT);
        for s in [-1.0f32, 1.0] {
            g.tex(Tex::Metal).capsule(Vec3::new(s * (HALF + 0.75), 0.0, WALL + 0.05), Vec3::new(s * (HALF + 0.75), TOP + 0.35, WALL + 0.05), 0.24, 0.24, GILT);
            g.tex(Tex::Lamp).capsule(Vec3::new(s * (HALF + 0.42), 0.2, WALL + 0.1), Vec3::new(s * (HALF + 0.42), TOP + 0.2, WALL + 0.1), 0.055, 0.055, PLAYER_COLORS[(s > 0.0) as usize]);
        }
        for i in 0..19 {
            let a = (i as f32 + 0.5) / 19.0 * PI;
            g.tex(Tex::Lamp).ball(Vec3::new((HALF + 0.75) * a.cos(), TOP + 0.35 + 1.5 * a.sin(), WALL + 0.32), 0.12, hex(0xfff0b0));
        }
        g.tex(Tex::Plain).prism(&(0..=20).map(|i| { let a = i as f32 / 20.0 * PI; Vec2::new((HALF + 0.6) * a.cos(), 1.4 * a.sin()) }).collect::<Vec<_>>(), 0.16, xyz(0.0, TOP + 0.35, WALL - 0.1), hex(0x4a2a9c));
        g.append(&crate::props::heart(hex(0xff4f8f)), xyz(0.0, TOP + 1.05, WALL + 0.1).with_scale(Vec3::splat(0.72)));
        for s in [-1.0f32, 1.0] {
            g.append(&star(0.34, GILT), xyz(s * 1.7, TOP + 0.95, WALL + 0.1));
            g.append(&star(0.24, hex(0xfff0b0)), xyz(s * 2.9, TOP + 0.75, WALL + 0.1));
        }
        // Raíles de la zona dorada.
        for y in [ZONE - 0.42, ZONE + 0.42] {
            g.tex(Tex::Metal).capsule(Vec3::new(-HALF - 0.5, y, WALL + 0.12), Vec3::new(HALF + 0.5, y, WALL + 0.12), 0.075, 0.075, GILT);
        }
        // Torres de altavoces y celosía con focos.
        for s in [-1.0f32, 1.0] {
            for k in 0..3 {
                let (w, h) = (1.15 - 0.1 * k as f32, 1.75);
                g.tex(Tex::Wood).rounded_box(Vec3::new(s * 7.6, h * (k as f32 + 0.5), -1.5), Vec3::new(w, h / 2.0 - 0.03, 0.85), 0.08, hex(0x2d2350));
                g.tex(Tex::Metal).torus_oriented(Vec3::new(s * 7.6, h * (k as f32 + 0.44), -0.64), Quat::from_rotation_x(FRAC_PI_2), 0.62, 0.07, [hex(0xff4fa0), GILT, hex(0x35cfe8)][k]);
                g.tex(Tex::Plain).disc_z(Vec3::new(s * 7.6, h * (k as f32 + 0.44), -0.64), 0.6, hex(0x171028));
                for d in [-0.75f32, 0.75] {
                    g.tex(Tex::Metal).ball(Vec3::new(s * 7.6 + d, h * (k as f32 + 0.86), -0.64), 0.08, hex(0xb8a8e8));
                }
            }
            g.append(&stand(9.0, 5, 40 + s as i32 as usize % 7), put(s * 13.4, -1.0, 1.6, -s * 0.85, 1.0));
        }
        g.tex(Tex::Metal);
        for y in [8.4f32, 9.1] {
            g.capsule(Vec3::new(-13.0, y, 1.0), Vec3::new(-6.6, y, 1.0), 0.06, 0.06, hex(0x8f86b8)).capsule(Vec3::new(6.6, y, 1.0), Vec3::new(13.0, y, 1.0), 0.06, 0.06, hex(0x8f86b8));
        }
        for k in 0..12 {
            let s = if k < 6 { -1.0f32 } else { 1.0 };
            let x = s * (6.7 + (k % 6) as f32 * 1.05);
            g.tex(Tex::Metal).capsule(Vec3::new(x, 8.4, 1.0), Vec3::new(x + s * 0.5, 9.1, 1.0), 0.04, 0.04, hex(0x8f86b8));
            if k % 2 == 0 {
                g.append(&spotlight([hex(0xff7fc0), hex(0x8fe0ff), hex(0xffe08a)][k / 2 % 3]), xyz(x, 7.7, 1.1));
            }
        }
        // Primera fila del público, a contraluz y con sus barritas de luz.
        for k in 0..26 {
            let x = (k as f32 - 12.5) * 0.82 + 0.3 * (dice(k) - 0.5);
            let (y, z) = (-1.55 + 0.25 * dice(k + 60), 6.3 + 0.5 * dice(k + 40));
            g.tex(Tex::Cloth).ellipsoid_res(Vec3::new(x, y - 0.45, z), Vec3::new(0.36, 0.5, 0.25), hex(0x2a1d5c), 10, 7);
            g.tex(Tex::Hair).ellipsoid_res(Vec3::new(x, y + 0.2, z), Vec3::new(0.23, 0.26, 0.23), mix(hex(0x3a2874), hex(0x6a4a9c), dice(k + 9)), 10, 7);
            if k % 2 == 0 {
                let top = Vec3::new(x + 0.4, y + 0.75 + 0.3 * dice(k + 5), z - 0.1);
                g.tex(Tex::Cloth).capsule(Vec3::new(x + 0.28, y - 0.3, z), top, 0.08, 0.06, hex(0x3a2874));
                g.tex(Tex::Lamp).capsule(top, top + Vec3::new(0.12 * (dice(k + 3) - 0.5), 0.45, 0.0), 0.05, 0.05, PLAYER_COLORS[k / 2 % 8]);
            }
        }
        ground(&mut g, Tex::Concrete, -1.9, 60.0, hex(0x241a55));
        g
    });
    let mut kids = vec![set, crate::sky::dome(kit, hex(0x5a37b0), hex(0x140c3c))];
    // Bola de espejos.
    let mut b = Geo::new();
    b.tex(Tex::Metal).ellipsoid(Vec3::ZERO, Vec3::splat(0.78), hex(0x9f98d8));
    for r in 0..9 {
        let v = (r as f32 + 0.5) / 9.0;
        let n = (22.0 * (v * PI).sin()).max(3.0) as usize;
        for k in 0..n {
            let d = sphere_dir(k as f32 / n as f32 + 0.02 * r as f32, v);
            let i = r * 31 + k;
            b.tex(if dice(i) > 0.7 { Tex::Lamp } else { Tex::Metal }).block_q(d * 0.79, Quat::from_rotation_arc(Vec3::Z, d), Vec3::new(0.095, 0.115, 0.015), [hex(0xe8e4ff), hex(0xb9b0f0), hex(0xffc4ea), hex(0xbfeaff)][i % 4]);
        }
    }
    for s in [-1.0f32, 1.0] {
        let e = kit.toy(b.clone(), xyz(s * 7.6, 7.0, -1.0));
        kit.commands.entity(e).insert(Spin(Vec3::Y * 0.8 * s));
        kids.push(e);
    }
    kids.extend(flurry(kit, 60, hex(0xffe6a8), Vec3::new(9.0, 9.0, 3.0), 0.25, 0.028));
    kids.push(lamp(kit, Vec3::new(-5.0, 4.5, 3.5), hex(0xff6fc0), 900_000.0, 16.0));
    kids.push(lamp(kit, Vec3::new(5.0, 4.5, 3.5), hex(0x6fb0ff), 900_000.0, 16.0));
    kids
}

/// Lo que late y se mueve con la música.
fn lights(kit: &mut Kit) -> Vec<Entity> {
    let mut kids = vec![];
    let glow = kit.mats.glow.clone();
    let mut add = |kit: &mut Kit, g: Geo, at: Transform, p: Part| {
        let e = kit.geo(g, &glow, at);
        kit.commands.entity(e).insert((p, NotShadowCaster));
        kids.push(e);
    };
    for k in 0..POOL {
        add(kit, wave_geo([PLAYER_COLORS[0], PLAYER_COLORS[1]]), Transform::from_scale(HIDDEN), Part::Wave(k));
    }
    for (i, x) in [-HALF + 0.75, HALF - 0.75].into_iter().enumerate() {
        let mut g = Geo::new();
        g.torus_oriented(Vec3::ZERO, Quat::from_rotation_x(FRAC_PI_2), 0.36, 0.07, Color::WHITE);
        g.disc_z(Vec3::NEG_Z * 0.02, 0.33, PLAYER_COLORS[i]);
        add(kit, g, xyz(x, ZONE, WALL + 0.4), Part::Target(i));
    }
    for k in 0..COMBO {
        let mut g = Geo::new();
        g.append(&star(0.24, hex(0xffe27a)), Transform::IDENTITY);
        add(kit, g, xyz((k as f32 - 4.5) * 0.72, 1.95, WALL + 0.25), Part::Pip(k));
    }
    // Ecualizador, a los pies de la pantalla y por fuera de los altavoces.
    for k in 0..20usize {
        let mut g = Geo::new();
        let c = mix(hex(0xff3f98), hex(0x35cfe8), k as f32 / 19.0);
        g.block(Vec3::Y * 0.5, Vec3::new(0.17, 0.5, 0.06), c);
        add(kit, g, xyz((k as f32 - 9.5) * 0.5, 0.05, WALL + 0.15), Part::Bar(k));
    }
    for k in 0..6usize {
        let s = if k < 3 { -1.0 } else { 1.0 };
        let mut g = Geo::new();
        g.append(Geo::new().lathe(Vec3::ZERO, &[(0.0, 0.0), (0.2, 0.02), (0.44, 0.16), (0.52, 0.16)].map(|(r, y)| (r, 0.2 - y)), 24, hex(0x5a4a9c)), Transform::from_rotation(Quat::from_rotation_x(FRAC_PI_2)));
        g.append(Geo::new().ellipsoid_res(Vec3::ZERO, Vec3::new(0.18, 0.18, 0.1), hex(0xcfc0ff), 14, 8), xyz(0.0, 0.0, 0.18));
        add(kit, g, xyz(s * 7.6, 1.75 * ((k % 3) as f32 + 0.44), -0.62), Part::Cone);
    }
    let light = light_material(kit);
    // Franja dorada translúcida.
    let mut g = Geo::new();
    g.block(Vec3::ZERO, Vec3::new(HALF + 0.3, 0.34, 0.02), hex(0xc9a010));
    let e = kit.geo(g, &light, xyz(0.0, ZONE, WALL + 0.08));
    kit.commands.entity(e).insert((Part::Zone, NotShadowCaster));
    kids.push(e);
    for i in 0..2 {
        let mut g = Geo::new();
        g.lathe(Vec3::ZERO, &[(1.0, 0.0), (0.82, 0.0)], 44, PLAYER_COLORS[i]);
        let e = kit.geo(g, &light, Transform::from_scale(HIDDEN));
        kit.commands.entity(e).insert((Part::Ripple(i), NotShadowCaster));
        kids.push(e);
    }
    for k in 0..6usize {
        let c = [hex(0x7a2f68), hex(0x2f6a86), hex(0x7a662c)][k % 3];
        let mesh = kit.cached_kind("pulso-haz", k % 3, move || beam(c, 13.0, 1.5));
        let s = if k < 3 { -1.0f32 } else { 1.0 };
        kids.push(kit.commands.spawn((Mesh3d(mesh), MeshMaterial3d(light.clone()), xyz(s * (6.7 + (k % 3) as f32 * 2.1), 8.0, 1.2), Part::Beam(k), NotShadowCaster)).id());
    }
    kids
}

pub fn plugin(app: &mut App) {
    install(app, MinigameId::CoopSyncPress, setup, play);
}

const EYE: (Vec3, Vec3, f32) = (Vec3::new(0.0, 4.6, 15.4), Vec3::new(0.0, 3.75, -1.0), 0.65);

fn setup(mut kit: Kit, session: Res<Session>, lobby: Res<Lobby>, mut rig: ResMut<CameraRig>) {
    let root = scene_root(&mut kit);
    let mut kids = scenery(&mut kit);
    kids.extend(lights(&mut kit));
    for i in 0..session.len().min(2) {
        let e = player(&mut kit, &session, i, xyz([-SPOT, SPOT][i], 0.35, 1.1).with_scale(Vec3::splat(1.25)), Anim::Idle);
        kids.push(e);
    }
    kit.adopt(root, &kids);
    rig.cut_to(EYE.0, EYE.1, EYE.2);
    let plan = [0, 1].map(|_| chart().into_iter().map(|(at, _)| at + slip(lobby.difficulty)).rev().collect());
    kit.commands.insert_resource(Concert { track: Track::new(), plan, pressed: [-9.0; 2], good: [false; 2], pulse: -9.0, beat: 0, party: -9.0, miss: -9.0 });
}

fn play(mut kit: Kit, mut table: Table, mut s: ResMut<Concert>, mut parts: Query<(&Part, &mut Transform)>, mut actors: Query<(&Actor, &mut Transform, &mut AvatarAnim), Without<Part>>) {
    let s = &mut *s;
    let (t, dt) = (table.t(), table.dt());
    let mut hits: Vec<(usize, f32)> = table.pressed().into_iter().filter(|i| *i < 2).map(|i| (i, t)).collect();
    for i in 0..2 {
        while s.plan[i].last().is_some_and(|at| *at <= t) {
            // La hora exacta que tenía pensada: así un tirón no le estropea el compás.
            let at = s.plan[i].pop().unwrap_or(t);
            if table.bot(i) {
                hits.push((i, at));
            }
        }
    }
    for (i, at) in hits {
        let off = s.track.press(i, at);
        s.pressed[i] = t;
        s.good[i] = off.is_some_and(|o| o.abs() <= WINDOW);
    }
    // El bombo suena cuando la onda llega.
    let beat = s.track.waves.iter().filter(|w| w.at <= t).count() as u32;
    if beat > s.beat {
        s.beat = beat;
        s.pulse = t;
        sfx(&mut kit.commands, Sfx::Heart);
    }
    for (k, v) in s.track.advance(t) {
        let at = Vec3::new(0.0, ZONE, WALL + 0.5);
        match v {
            Verdict::Sharp | Verdict::Good => {
                sfx(&mut kit.commands, Sfx::Note([0, 2, 1, 3, 2, 0, 3, 1][k % 8]));
                let c = if v == Verdict::Sharp { GILT } else { hex(0x8fe0ff) };
                for x in [-3.0f32, 3.0] {
                    burst(&mut kit, at + Vec3::X * x, c, if v == Verdict::Sharp { 9 } else { 5 }, 0.1, 2.6);
                }
                pop_text(&mut kit, Vec3::new(0.0, ZONE + 1.1, WALL + 0.6), if v == Verdict::Sharp { "¡CLAVADO!" } else { "¡A la vez!" }, if v == Verdict::Sharp { 50.0 } else { 38.0 }, if v == Verdict::Sharp { hex(0xf09a00) } else { hex(0x1fa8d8) }, 0.42);
                for i in 0..2 {
                    kit.commands.write_message(Buzz(i, Haptic::Good));
                }
                if s.track.combo.is_multiple_of(COMBO) {
                    s.party = t;
                    table.rig.shake = 0.25;
                    sfx(&mut kit.commands, Sfx::Fanfare);
                    for x in [-SPOT, SPOT] {
                        hooray(&mut kit, Vec3::new(x, 3.2, 1.5));
                        burst(&mut kit, Vec3::new(x * 1.8, 7.0, WALL + 1.0), [GILT, hex(0xff4fa0)][(x > 0.0) as usize], 26, 0.13, 4.6);
                    }
                    // Abajo, entre los dos: arriba taparía las ondas que vienen.
                    pop_text(&mut kit, Vec3::new(0.0, 1.6, 1.6), &format!("¡Combo x{}!", s.track.combo), 58.0, GILT, 1.1);
                }
            }
            Verdict::Apart | Verdict::Miss => {
                s.miss = t;
                sfx(&mut kit.commands, Sfx::Bad);
                pop_text(&mut kit, Vec3::new(0.0, ZONE + 1.1, WALL + 0.6), if v == Verdict::Apart { "¡Cada uno por su lado!" } else { "¡Se escapó!" }, 34.0, hex(0xe0405a), 0.55);
            }
        }
    }
    let party = t - s.party < 2.2;
    let thump = (-(t - s.pulse) * 7.0).exp();
    for (a, mut at, mut anim) in &mut actors {
        let i = a.0.min(1);
        // Rebota con el bombo, y pega un salto al pulsar.
        let hop = (1.0 - (t - s.pressed[i]) / 0.32).clamp(0.0, 1.0);
        at.translation.y = 0.35 + 0.42 * (hop * PI).sin().max(0.0) + 0.05 * thump;
        anim.play(if party { Anim::Party } else if t - s.pressed[i] < 0.34 { Anim::Strike(i as u8) } else if t - s.miss < 0.7 { Anim::Sad } else { Anim::HoldHands });
    }
    for (p, mut at) in &mut parts {
        match *p {
            Part::Wave(k) => {
                // Cada malla sirve a una de cada nueve ondas.
                let w = s.track.waves.iter().enumerate().find(|(j, w)| j % POOL == k && w.at + 0.45 > t && w.at - FALL < t).map(|(_, w)| w);
                let Some(w) = w else {
                    at.scale = HIDDEN;
                    continue;
                };
                let u = (t - w.at) / FALL;
                let y = ZONE - u * (TOP - ZONE);
                *at = match w.done {
                    Some((when, Verdict::Sharp | Verdict::Good)) => {
                        // Se abre y se funde en la zona.
                        let q = ((t - when) / 0.28).min(1.0);
                        xyz(0.0, ZONE, WALL + 0.3 + 0.8 * q).with_scale(Vec3::new(1.0 + 0.12 * q, (1.0 + 2.6 * q) * (1.0 - q).max(1e-3), 1.0))
                    }
                    Some((when, _)) => {
                        let q = ((t - when) / 0.35).min(1.0);
                        xyz(0.3 * (t * 50.0).sin() * (1.0 - q), y, WALL + 0.25).with_scale(Vec3::new(1.0 - q, 0.5, 1.0).max(HIDDEN))
                    }
                    None => xyz(0.0, y, WALL + 0.3).with_scale(Vec3::new(1.0, ((TOP - y) * 1.2).clamp(0.05, 1.0) * (0.85 + 0.25 * (t * 9.0 + k as f32).sin()), 1.0)),
                };
            }
            Part::Zone => at.scale = Vec3::new(1.0, 0.85 + 0.55 * thump, 1.0),
            Part::Target(i) => {
                let k = (1.0 - (t - s.pressed[i]) / 0.25).clamp(0.0, 1.0);
                at.scale = Vec3::splat(1.0 + if s.good[i] { 0.75 } else { 0.2 } * k);
            }
            Part::Pip(k) => {
                let lit = if party { COMBO } else { s.track.combo % COMBO };
                let want = if k < lit { 1.0 + 0.14 * thump } else { 0.28 };
                at.scale = at.scale.lerp(Vec3::splat(want), 1.0 - (-14.0 * dt).exp());
                at.rotation = if party { Quat::from_rotation_y(t * 6.0 + k as f32) } else { Quat::IDENTITY };
            }
            Part::Bar(k) => {
                let f = k as f32;
                let h = 0.35 + 0.85 * thump * (0.5 + 0.5 * (f * 1.9 + s.beat as f32 * 2.3).sin()) + 0.22 * (t * 5.0 + f * 0.8).sin().abs() + if party { 0.35 } else { 0.0 };
                at.scale.y += (h - at.scale.y) * (1.0 - (-20.0 * dt).exp());
            }
            Part::Cone => at.scale = Vec3::new(1.0 + 0.1 * thump, 1.0 + 0.1 * thump, 1.0 + 0.9 * thump),
            Part::Ripple(i) => {
                let q = (t - s.pressed[i]) / 0.5;
                *at = if (0.0..1.0).contains(&q) { xyz([-SPOT, SPOT][i], 0.4, 1.1).with_scale(Vec3::splat(1.0 + 1.3 * q)) } else { Transform::from_scale(HIDDEN) };
            }
            Part::Beam(k) => {
                let side = if k < 3 { 1.0 } else { -1.0 };
                let f = k as f32 * 1.3;
                at.rotation = Quat::from_rotation_z(side * (0.42 + 0.26 * (t * if party { 3.2 } else { 1.1 } + f).sin())) * Quat::from_rotation_x(0.22 * (t * 0.9 + f).cos());
            }
        }
    }
    // La cámara se acerca un pelín con cada golpe.
    table.rig.speed = 9.0;
    table.rig.aim(EYE.0 - Vec3::Z * (0.22 * thump + if party { 0.9 } else { 0.0 }), EYE.1, EYE.2);
    let left = s.track.waves.iter().filter(|w| w.done.is_none()).count();
    table.clock(if left > 0 { format!("{left} ondas") } else { "¡Bravo!".into() });
    let bpm = chart().get((s.beat as usize).min(s.track.waves.len() - 1)).map_or(100, |w| w.1 as u16);
    for i in 0..2 {
        table.score(i, format!("{} · combo {}", s.track.hits, s.track.combo));
        let text = match s.track.combo {
            _ if t - s.miss < 0.7 => "Se escapó. ¡Miraos y a por la siguiente!",
            0 => "¡Los dos a la vez, en la zona dorada!",
            c if c < 5 => "¡Eso es! Seguid así",
            _ => "¡Un solo corazón!",
        };
        table.pad(i, text, left > 0, Pad::Shake { rhythm: Some(Rhythm { beat: s.beat, bpm }) });
    }
    if t > s.track.end() + 2.2 {
        table.record_pair(s.track.hits as f32);
        table.finish_coop(Rank::above(s.track.hits as f32, BARS), format!("{} de {} al unísono · combo {}", s.track.hits, s.track.waves.len(), s.track.best));
    }
}

pub fn miniature(kit: &mut Kit, kids: &mut Vec<Entity>) -> (Vec3, Vec3, f32, Color) {
    kids.extend(scenery(kit));
    kids.extend(lights(kit));
    let glow = kit.mats.glow.clone();
    for y in [5.1, 6.9] {
        kids.push(kit.geo(wave_geo([PLAYER_COLORS[0], PLAYER_COLORS[1]]), &glow, xyz(0.0, y, WALL + 0.35).with_scale(Vec3::new(1.0, 1.5, 1.5))));
    }
    for i in 0..2 {
        kids.push(kit.avatar_playing(&dressed(i * 3 + 1, [2, 4][i]), put([-1.7, 1.7][i], 0.35, 2.0, [0.25, -0.25][i], 1.5), Anim::Strike(i as u8), 0.5));
    }
    (Vec3::new(0.0, 3.6, 12.4), Vec3::new(0.0, 3.7, 0.0), 0.6, hex(0x3a2390))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_must_press_together_and_on_time() {
        use Verdict::*;
        let j = |a: f32, b: f32| judge([Some(a), Some(b)]);
        assert_eq!([j(0.0, 0.0), j(-0.05, 0.04), j(0.05, 0.12), j(-0.12, 0.12), j(0.3, 0.3)], [Sharp, Sharp, Good, Apart, Miss]);
        assert_eq!(judge([Some(0.0), None]), Miss);
        assert_eq!(judge([None, None]), Miss);
        // Da igual quién de los dos vaya antes.
        assert_eq!(j(0.02, 0.15), j(0.15, 0.02));
        assert_eq!(j(TOGETHER / 2.0, -TOGETHER / 2.0 + 0.001), Good);
    }

    #[test]
    fn the_song_lasts_less_than_a_minute_and_speeds_up() {
        let c = chart();
        assert!((40..56).contains(&c.len()), "{}", c.len());
        assert!(c[c.len() - 1].0 < 50.0, "{}", c[c.len() - 1].0);
        // Entre dos ondas siempre cabe una sacudida entera.
        assert!(c.windows(2).all(|w| w[1].0 - w[0].0 > WINDOW + ECHO && w[1].1 >= w[0].1));
        let showing = |t: f32| c.iter().filter(|w| w.0 + 0.45 > t && w.0 - FALL < t).count();
        assert!((0..500).all(|k| showing(k as f32 * 0.1) <= POOL));
    }

    fn song(mut press: impl FnMut(usize, usize) -> Vec<f32>) -> Track {
        let mut s = Track::new();
        let mut all: Vec<(f32, usize)> = (0..s.waves.len()).flat_map(|k| (0..2).flat_map(|i| press(k, i).into_iter().map(move |t| (t, i))).collect::<Vec<_>>()).collect();
        all.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut next = 0;
        for f in 0..6000 {
            let t = f as f32 * 0.01;
            while all.get(next).is_some_and(|p| p.0 <= t) {
                s.press(all[next].1, all[next].0);
                next += 1;
            }
            s.advance(t);
        }
        s
    }

    #[test]
    fn combos_grow_and_break() {
        let c = chart();
        let perfect = song(|k, _| vec![c[k].0]);
        assert_eq!((perfect.hits as usize, perfect.best as usize), (c.len(), c.len()));
        let slip = song(|k, i| if k == 12 && i == 1 { vec![] } else { vec![c[k].0 + 0.03] });
        assert_eq!((slip.hits as usize, slip.best as usize, slip.combo as usize), (c.len() - 1, c.len() - 13, c.len() - 13));
        // La sacudida que rebota no estropea la onda siguiente.
        let echo = song(|k, _| vec![c[k].0, c[k].0 + 0.1]);
        assert_eq!(echo.hits as usize, c.len());
    }

    #[test]
    fn mashing_never_pays() {
        for rate in [5.0f32, 7.0, 9.0, 12.0] {
            let s = song(|k, i| if k == 0 { (0..(55.0 * rate) as usize).map(|j| (j as f32 + 0.2 * i as f32) / rate).collect() } else { vec![] });
            assert!(s.hits < 26, "{rate}: {}", s.hits);
        }
        assert_eq!(song(|_, _| vec![]).hits, 0);
    }

    #[test]
    fn two_bots_get_a_fair_mark() {
        let c = chart();
        let marks = |level| { let mut v: Vec<u32> = (0..80).map(|_| song(|k, _| vec![c[k].0 + slip(level)]).hits).collect(); v.sort(); v };
        let [easy, medium, hard] = [Difficulty::Easy, Difficulty::Medium, Difficulty::Hard].map(marks);
        println!("{} ondas; fácil {:?} medio {:?} difícil {:?}", c.len(), (easy[4], easy[40], easy[75]), (medium[4], medium[40], medium[75]), (hard[4], hard[40], hard[75]));
        let rank = |h: u32| Rank::above(h as f32, BARS);
        assert!(medium.iter().filter(|h| matches!(rank(**h), Rank::B | Rank::C)).count() >= 72);
        assert!(hard.iter().filter(|h| rank(**h) == Rank::A).count() >= 60);
    }
}
