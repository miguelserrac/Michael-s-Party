//! La bola del dragón: la escupe, baja rodando por el camino, todos huyen por delante, se
//! apartan ante el puente roto y ella sigue recta y se despeña por el hueco. Todo sale del
//! reloj de la bola, así que cada instante se puede calcular y probar.
//!
//! Los sitios se dan en metros de camino desde la primera casilla tras el puente (`REFUGE`):
//! positivos cuesta arriba y negativos sobre el vacío.

use std::f32::consts::TAU;
use std::sync::LazyLock;

use bevy::prelude::*;

use super::fx::{self, Sample};
use super::models;
use super::rules::{DRAGON, Flight, REFUGE};
use super::scene::GATE;
use super::terrain::{self, dragon_den, heading, isle, outward};
use crate::audio::{Sfx, sfx};
use crate::avatar::Anim;
use crate::geo::*;
use crate::kit::Kit;
use crate::ui::scenery::{CameraRig, SceneRoot};

/// Metros de camino entre dos casillas de la cuesta.
const UNIT: f32 = 2.85;
/// Radio de la bola.
const R: f32 = 1.12;
/// El dragón coge aire, y lo que tarda la bola en caer de la boca al camino.
const SPIT: f32 = 0.9;
const LAND: f32 = SPIT + 0.38;
/// Dónde cae, a qué velocidad echa a rodar, cuánto acelera y hasta dónde.
const START: f32 = 12.45 * UNIT;
const ROLL: (f32, f32, f32) = (5.5, 2.2, 10.5);
/// Dónde se queda sin suelo, la velocidad que le dejan las tablas al partirse y dónde da
/// contra la pared de enfrente.
const EDGE: f32 = -1.5;
const SLOWED: f32 = 5.5;
const FAR: f32 = -3.35;
const GRAVITY: f32 = 30.0;
/// Velocidad de quienes huyen, y cuándo se aparta el último.
const FLEE: f32 = 8.3;
const ASIDE: f32 = 4.6;
/// Diferencia entre uno y el siguiente al apartarse, y lo que dura ese salto.
const STAGGER: f32 = 0.09;
const LEAP: f32 = 0.32;
/// Lo que se separan del centro del camino corriendo: a cada lado hay dos calles.
const LANES: [f32; 2] = [0.32, 1.0];
/// Lo que espera cada uno a que arranque el de delante.
const QUEUE: f32 = 0.07;
/// Dónde se aparta cada uno: metros de camino y lo que se separa de él, positivo hacia el mar
/// y negativo hacia el monte. Por orden de preferencia; junto al hueco, del lado del mar no hay
/// suelo que pisar.
const VERGE: f32 = 1.72;
const SPOTS: [(f32, f32); 8] = [(0.97, -VERGE), (1.85, VERGE), (0.15, -VERGE), (2.68, VERGE), (1.8, -VERGE), (3.5, VERGE), (2.63, -VERGE), (3.46, -VERGE)];
/// Fondo del barranco, donde burbujea la lava.
const BOTTOM: f32 = 3.75;
/// Tras el golpe final: susto, respiro, reacción y, tras un corte, todos ya en la casilla.
const REST: f32 = 0.45;
const REACT: f32 = 1.25;
const BACK: f32 = 1.95;
/// Todo recogido.
const DONE: f32 = 3.15;

/// Momentos en los que la bola toca el camino, contados desde que cae, con la altura del
/// bote que viene después: primero tres botes que se apagan y luego los que dan las piedras.
const HOPS: [(f32, f32); 7] = [(0.0, 0.52), (0.52, 0.36), (0.88, 0.24), (1.75, 0.34), (2.09, 0.2), (2.95, 0.36), (3.31, 0.2)];

fn metres(tile: usize) -> f32 {
    (tile as f32 - REFUGE as f32) * UNIT
}

/// Punto del camino a esos metros, a ras de casilla. Más allá del puente, todo recto.
fn track(m: f32) -> Vec3 {
    if m < 0.0 {
        return isle(REFUGE as f32) + heading(REFUGE as f32) * m;
    }
    // De la boca del dragón en adelante, las casillas están más separadas.
    let top = metres(DRAGON);
    isle(if m > top { DRAGON as f32 + (m - top) / (1.5 * UNIT) } else { REFUGE as f32 + m / UNIT })
}

fn tile_at(m: f32) -> f32 {
    REFUGE as f32 + m.max(0.0) / UNIT
}

/// Hacia el lado del mar, perpendicular al camino.
fn aside(m: f32) -> Vec3 {
    let h = heading(tile_at(m).max(REFUGE as f32 + 0.15));
    let side = Vec3::new(h.z, 0.0, -h.x);
    if side.dot(outward(track(m))) > 0.0 { side } else { -side }
}

/// Un punto a un lado del camino, con los pies en el suelo de verdad.
fn beside(m: f32, lateral: f32) -> Vec3 {
    let p = track(m) + aside(m) * lateral;
    let off = ((lateral.abs() - 0.95) / 0.3).clamp(0.0, 1.0);
    p.with_y(p.y + (terrain::height(p.xz()) - p.y) * off)
}

/// Lo que ha rodado la bola `t` segundos después de tocar el camino.
fn rolled(t: f32) -> f32 {
    let (v, a, max) = ROLL;
    let top = (max - v) / a;
    if t < top { v * t + 0.5 * a * t * t } else { v * top + 0.5 * a * top * top + max * (t - top) }
}

/// Cuándo llega a la orilla del hueco.
fn edge() -> f32 {
    let (v, a, max) = ROLL;
    let top = (max - v) / a;
    LAND + top + (START - EDGE - rolled(top)) / max
}

/// Cuándo da contra la pared de enfrente.
fn clash() -> f32 {
    edge() + (EDGE - FAR) / SLOWED
}

/// Lo que ha caído al dar contra la pared, y la velocidad que le queda hacia abajo.
fn dropped() -> (f32, f32) {
    let t = clash() - edge();
    (0.5 * GRAVITY * t * t, GRAVITY * t * 0.35)
}

/// Golpe final contra el fondo.
pub fn boom() -> f32 {
    let (drop, v) = dropped();
    let high = track(EDGE).y + R - drop - BOTTOM - R * 0.4;
    clash() + ((v * v + 2.0 * GRAVITY * high).sqrt() - v) / GRAVITY
}

pub fn end() -> f32 {
    boom() + DONE
}

/// ¿Taparía el golpe final algo plantado ahí, así de ancho y con la punta a esa altura? Lo
/// pregunta `flora` antes de poner una roca o una mata en la boca del barranco.
pub fn in_the_way(at: Vec2, wide: f32, top: f32) -> bool {
    static SIGHT: LazyLock<(Vec3, Vec3)> = LazyLock::new(|| (shot(boom()).0, ball(boom())));
    let (eye, hit) = *SIGHT;
    let line = hit.xz() - eye.xz();
    // Lo que hay ya junto a la bola no estorba: es la pared contra la que da.
    let k = (at - eye.xz()).dot(line) / line.length_squared();
    let sight = eye.lerp(hit, k);
    (0.0..0.97).contains(&k) && sight.xz().distance(at) < wide + R * 1.1 && top > sight.y - R * 1.1
}

/// Dónde está el centro de la bola.
fn ball(t: f32) -> Vec3 {
    let (den, aim) = dragon_den();
    let mouth = den + (aim * 2.2 + Vec3::Y * 2.3) * GATE;
    if t < SPIT {
        // Se asoma despacio desde el fondo de la garganta y sale de golpe.
        let k = t / SPIT;
        return (den + (aim * 0.5 + Vec3::Y * 2.1) * GATE).lerp(mouth, k * k * k);
    }
    if t < LAND {
        let k = (t - SPIT) / (LAND - SPIT);
        return mouth.lerp(track(START) + Vec3::Y * R, k) + Vec3::Y * 4.0 * k * (1.0 - k) * 0.45;
    }
    if t < edge() {
        let s = t - LAND;
        let hop = HOPS.iter().find(|(at, long)| (*at..at + long).contains(&s)).map_or(0.0, |(at, long)| 8.0 * (s - at) * (at + long - s));
        return track(START - rolled(s)) + Vec3::Y * (R + hop);
    }
    let from = track(EDGE) + Vec3::Y * R;
    let down = heading(REFUGE as f32);
    if t < clash() {
        let s = t - edge();
        return from + down * (-SLOWED * s) - Vec3::Y * 0.5 * GRAVITY * s * s;
    }
    // Rebota en la pared y cae a plomo.
    let ((drop, v), s) = (dropped(), (t - clash()).min(boom() - clash()));
    let sink = (t - boom()).max(0.0);
    from + down * (FAR - EDGE + 0.9 * (1.0 - (-3.0 * s).exp())) - Vec3::Y * (drop + v * s + 0.5 * GRAVITY * s * s + 2.4 * sink)
}

/// Huida de uno: dónde se aparta, a qué lado, cuándo sale y a qué velocidad.
struct Dash {
    spot: f32,
    side: f32,
    lane: f32,
    /// Se planta en su sitio y salta a un lado.
    there: f32,
    leave: f32,
    speed: f32,
}

/// Lo que tarda en coger velocidad.
const START_UP: f32 = 0.36;

fn dash(from: usize, f: Flight) -> Dash {
    let (rank, of) = (f.rank as usize, f.of as usize);
    // Los primeros llegan hasta el borde; los de detrás se van apartando antes.
    let mut spots = SPOTS[..of.clamp(1, 8)].to_vec();
    spots.sort_by(|a, b| a.0.total_cmp(&b.0));
    let (spot, lateral) = spots[rank.min(spots.len() - 1)];
    let there = ASIDE - STAGGER * of.saturating_sub(rank + 1) as f32;
    let far = (metres(from) - spot).max(0.0);
    let leave = (there - far / FLEE - START_UP / 2.0).max(0.05 + QUEUE * rank as f32);
    let ahead = spots.iter().take(rank).filter(|s| s.1 * lateral > 0.0).count();
    Dash { spot, side: lateral.signum(), lane: LANES[ahead % 2], there, leave, speed: far / (there - leave - START_UP / 2.0).max(0.1) }
}

impl Dash {
    /// Metros a los que va, antes de apartarse.
    fn at(&self, from: usize, t: f32) -> f32 {
        let s = (t - self.leave).max(0.0);
        let run = if s < START_UP { s * s / (2.0 * START_UP) } else { s - START_UP / 2.0 };
        let start = metres(from);
        if start <= self.spot { start } else { (start - self.speed * run).max(self.spot) }
    }
}

/// ¿Sigue quieto en su casilla, sin haber echado a correr?
pub fn planted(from: usize, f: Flight, t: f32) -> bool {
    t < dash(from, f).leave
}

/// Casillas del camino que ya ha dejado atrás.
pub fn passed(from: usize, f: Flight, t: f32) -> usize {
    if t >= boom() {
        return (from - REFUGE).max(1);
    }
    if from <= REFUGE {
        return 0;
    }
    let m = dash(from, f).at(from, t);
    let left = (m / UNIT - 0.1).ceil().max(0.0) as usize;
    (from - REFUGE).saturating_sub(left)
}

/// Quien huye, a los `t` segundos.
pub fn runner(from: usize, f: Flight, t: f32) -> Sample {
    let d = dash(from, f);
    let mut s = Sample { at: isle(from as f32), dir: Vec3::ZERO, anim: Anim::Fright, spin: 0.0, flip: 0.0, pivot: super::stunts::WAIST, scale: 1.0, stretch: 1.0 };
    let uphill = |m: f32| heading(tile_at(m).max(REFUGE as f32 + 0.15));
    if t < d.leave {
        // Ve venir la bola y no se lo cree.
        s.dir = uphill(metres(from));
        return s;
    }
    let lane = d.lane * ((t - d.leave) / 0.45).clamp(0.0, 1.0);
    if t < d.there {
        let m = d.at(from, t);
        s.at = beside(m, d.side * lane) + Vec3::Y * 0.1 * ((t * 2.4 + f.rank as f32 * 0.3) * TAU).sin().abs();
        s.dir = -uphill(m);
        s.anim = if metres(from) <= d.spot { Anim::Fright } else { Anim::Panic };
        return s;
    }
    let (from_here, out) = (beside(d.at(from, d.there), d.side * lane), beside(d.spot, d.side * VERGE));
    let to_ball = -aside(d.spot) * d.side;
    let k = (t - d.there) / LEAP;
    if k < 1.0 {
        // Salto a un lado, justo a tiempo.
        s.at = from_here.lerp(out, 1.0 - (1.0 - k) * (1.0 - k)) + Vec3::Y * 4.0 * k * (1.0 - k) * 0.62;
        s.dir = -uphill(d.spot);
        s.anim = Anim::Jump;
        s.stretch = 1.0 + 0.12 * (k * TAU).sin();
        return s;
    }
    s.at = out;
    let bang = boom();
    let edge = edge();
    if t < bang {
        // Mira pasar la bola y, después, se asoma al hueco.
        s.dir = if t < edge { to_ball + uphill(0.0) * 0.6 } else { to_ball - uphill(0.0) * (1.2 + d.spot * 0.4) };
        return s;
    }
    let late = 0.05 * f.rank as f32;
    let x = t - bang;
    s.dir = to_ball - uphill(0.0) * 0.8;
    if x < REST {
        // El golpe hace dar un respingo a todos.
        let j = (x / 0.34).min(1.0);
        s.at.y += 4.0 * j * (1.0 - j) * 0.34;
    } else if x < REACT + late {
        // Sin aliento, de cara a la cámara.
        s.dir = outward(track(0.0)) - uphill(0.0) * 0.3 * d.side;
        s.anim = Anim::Pant;
    } else {
        s.dir = outward(track(0.0));
        s.anim = if f.rank + 1 == f.of && f.of > 1 { Anim::Sad } else { [Anim::Cheer, Anim::Pant, Anim::Wave][f.rank as usize % 3] };
        if x >= BACK {
            // Con el cambio de plano, cada uno está ya en su sitio de la casilla.
            s.at = isle(REFUGE as f32) + lineup(f.seat as usize, f.of as usize);
            s.dir = facing();
        }
    }
    s
}

/// Hacia la cámara, en el plano final.
fn facing() -> Vec3 {
    (outward(isle(REFUGE as f32)) + heading(REFUGE as f32) * 0.45).with_y(0.0).normalize()
}

/// ¿En qué fila, de cuántas y en qué puesto de ella posa cada uno? La 0 es la de delante.
fn rows(k: usize, n: usize) -> (usize, usize, usize) {
    let front = if n > 3 { n / 2 } else { n };
    if k < front { (0, k, front) } else { (1, k - front, n - front) }
}

/// Qué hueco de la foto le toca a cada uno: el reparto que menos obliga a moverse para volver
/// luego al corro. Así nadie atraviesa a nadie.
fn slot(k: usize, n: usize) -> usize {
    static BEST: LazyLock<Vec<Vec<usize>>> = LazyLock::new(|| {
        (0..=8)
            .map(|n| {
                let cost: Vec<Vec<f32>> = (0..n).map(|k| (0..n).map(|s| spot(s, n).distance_squared(super::ring(k, n))).collect()).collect();
                let mut best = (f32::MAX, Vec::new());
                share(&cost, &mut Vec::new(), 0.0, &mut best);
                best.1
            })
            .collect()
    });
    BEST[n][k]
}

/// Prueba todos los repartos y se queda con el más barato. Son ocho como mucho.
fn share(cost: &[Vec<f32>], taken: &mut Vec<usize>, sum: f32, best: &mut (f32, Vec<usize>)) {
    if sum >= best.0 {
        return;
    }
    if taken.len() == cost.len() {
        *best = (sum, taken.clone());
        return;
    }
    for s in 0..cost.len() {
        if !taken.contains(&s) {
            let more = cost[taken.len()][s];
            taken.push(s);
            share(cost, taken, sum + more, best);
            taken.pop();
        }
    }
}

/// Foto de familia al final, en la casilla: dónde posa cada uno.
pub fn lineup(k: usize, n: usize) -> Vec3 {
    if n < 2 { Vec3::ZERO } else { spot(slot(k, n), n) }
}

/// Hasta tres, en una fila; si son más, en dos, con los de detrás en los huecos de los de delante.
fn spot(s: usize, n: usize) -> Vec3 {
    let (row, i, of) = rows(s, n);
    let front = facing();
    let side = Vec3::new(front.z, 0.0, -front.x);
    let deep = if n > 3 { [0.56, -0.56][row] } else { 0.0 };
    let shift = if n > 3 && n.is_multiple_of(2) { [-0.15, 0.15][row] } else { 0.0 };
    side * ((i as f32 - (of as f32 - 1.0) / 2.0) * 0.6 + shift) + front * deep
}

/// Altura de su nombre en ese plano: los de delante, a los pies; los de detrás, sobre la
/// cabeza; y a dos alturas, para que no se pisen.
pub fn caption(k: usize, n: usize) -> f32 {
    let (row, i, _) = rows(slot(k, n), n);
    let step = 0.34 * (i % 2) as f32;
    if row == 0 && n > 3 { -0.3 - step } else { 2.05 + step }
}

/// Plano de cada momento: de cara al dragón, delante de quienes huyen y, por último, el
/// puente visto desde el mar, con el hueco a un lado y la cuesta al otro.
pub fn shot(t: f32) -> (Vec3, Vec3) {
    let (den, aim) = dragon_den();
    if t < CUTS.0 {
        let look = den.lerp(track(START), 0.55) + Vec3::Y * 3.0;
        let away = 16.3 - 0.6 * t;
        return (look + (aim + outward(den) * 0.45).normalize() * away + Vec3::Y * 4.2, look);
    }
    if t < CUTS.1 {
        // La mirada va entre la bola y el último que corre; la cámara, por delante, marcha atrás.
        let m = START - rolled(t - LAND) - 4.2;
        let lead = m - 9.5;
        let base = track(lead.max(-1.0));
        let eye = base + aside(lead.max(0.0)) * 6.4 + Vec3::Y * 4.4;
        return (eye, track(m) + Vec3::Y * 0.9);
    }
    if t >= boom() + BACK {
        // Todos juntos en la casilla, más de cerca.
        let k = (t - boom() - BACK) / (DONE - BACK);
        let look = isle(REFUGE as f32) + Vec3::Y * 0.9;
        return (look + facing() * (7.4 - 0.4 * k) + Vec3::Y * 5.0, look);
    }
    // Se acerca despacio y, al caer la bola, se abre y baja hasta que se ve el fondo.
    let k = ((t - CUTS.1) / (end() - CUTS.1)).clamp(0.0, 1.0);
    let ease = |a: f32, b: f32| { let x = ((t - a) / (b - a)).clamp(0.0, 1.0); x * x * (3.0 - 2.0 * x) };
    let down = ease(edge() - 0.4, boom() - 0.12) * (1.0 - ease(boom() + 0.45, boom() + 1.45));
    let home = ease(boom() + 0.45, boom() + 1.7);
    let look = track(0.6 + 0.6 * home) + Vec3::Y * (1.1 - 4.0 * down);
    let out = outward(track(0.0));
    (track(0.4) + (out - heading(REFUGE as f32) * 0.24).normalize() * (13.4 - 1.2 * k - 2.2 * home + 3.6 * down) + Vec3::Y * (6.2 - 0.5 * k), look)
}

/// Segundos en los que se corta de un plano a otro. El último corte, a la casilla, va con `BACK`.
const CUTS: (f32, f32) = (1.6, 4.05);

/// La bola, con su reloj. Sigue ahí, ya hundida, hasta que todos vuelven a su sitio: mientras
/// exista, la cámara es suya.
#[derive(Component)]
pub struct Boulder(pub f32);

impl Boulder {
    /// ¿Va ya cuesta abajo, con todos corriendo?
    pub fn running(&self) -> bool {
        self.0 > CUTS.0
    }

    /// ¿Se ve ya el plano final, con todos en la casilla?
    pub fn over(&self) -> bool {
        self.0 >= boom() + BACK
    }

    /// ¿Sigue siendo un peligro?
    pub fn loose(&self) -> bool {
        self.0 < boom() + REST
    }
}

pub fn spit(kit: &mut Kit) {
    let mesh = kit.cached("bola del dragon", models::boulder);
    let m = kit.mats.toy.clone();
    kit.commands.spawn((Mesh3d(mesh), MeshMaterial3d(m), Transform::from_translation(ball(0.0)).with_scale(Vec3::splat(0.05)), Boulder(0.0), SceneRoot, DespawnOnExit(crate::state::Screen::Board)));
}

/// Mueve la bola y va dejando polvo, chispas, astillas y temblores a su paso.
pub fn boulders(mut kit: Kit, time: Res<Time>, mut rig: ResMut<CameraRig>, mut q: Query<(Entity, &mut Boulder, &mut Transform)>) {
    let dt = time.delta_secs();
    for (e, mut b, mut t) in &mut q {
        let was = b.0;
        b.0 += dt;
        let now = b.0;
        if now > end() {
            kit.commands.entity(e).despawn();
            continue;
        }
        let crossed = |at: f32| was < at && now >= at;
        let (a, z) = (ball(was), ball(now));
        t.translation = z;
        t.scale = Vec3::splat((now / SPIT).clamp(0.05, 1.0) * 1.12 * if now > boom() + 1.0 { 1e-3 } else { 1.0 });
        // Gira lo justo para lo que avanza.
        let d = (z - a).with_y(0.0);
        if d.length() > 1e-4 {
            t.rotate(Quat::from_axis_angle(Vec3::Y.cross(d.normalize()), d.length() / R));
        }
        let ground = z - Vec3::Y * R;
        let puff = kit.ball();
        if crossed(SPIT) {
            fx::burst(&mut kit, z, puff.clone(), hex(0xff8a1f), 16, 0.16, 4.0);
            fx::burst(&mut kit, z, puff.clone(), hex(0x8d7f78), 10, 0.5, 2.2);
            sfx(&mut kit.commands, Sfx::Burst);
            rig.shake = rig.shake.max(0.25);
        }
        for (i, (at, _)) in HOPS.iter().enumerate() {
            if crossed(LAND + at) {
                // Cada bote, un golpe: el primero, el más fuerte.
                fx::dust(&mut kit, ground, true);
                fx::burst(&mut kit, ground, puff.clone(), hex(0xe8d8bc), if i == 0 { 14 } else { 7 }, 0.3, if i == 0 { 3.4 } else { 2.2 });
                sfx(&mut kit.commands, Sfx::Quake);
                rig.shake = rig.shake.max(if i == 0 { 0.5 } else { 0.28 });
            }
        }
        if (LAND..edge()).contains(&now) {
            // Rodando tiembla todo, cada vez más.
            rig.shake = rig.shake.max(0.07 + 0.06 * rolled(now - LAND) / START);
            if (was * 16.0) as i32 != (now * 16.0) as i32 {
                fx::burst(&mut kit, ground + Vec3::Y * 0.25, puff.clone(), hex(0xe8d8bc), 3, 0.34, 1.2);
                fx::burst(&mut kit, ground + Vec3::Y * 0.4, puff.clone(), hex(0xff8a1f), 2, 0.08, 2.4);
            }
        }
        if crossed(edge()) || crossed(clash()) {
            let splinter = kit.cached("astilla", || {
                let mut g = Geo::new();
                g.tex(crate::textures::Tex::Wood).rounded_box(Vec3::ZERO, Vec3::new(0.5, 0.08, 0.14), 0.03, hex(0xc48f58));
                g
            });
            fx::burst(&mut kit, z - Vec3::Y * 0.6, splinter, Color::WHITE, 16, 0.8, 4.4);
            fx::burst(&mut kit, z, puff.clone(), hex(0xe8d8bc), 10, 0.36, 2.6);
            sfx(&mut kit.commands, if crossed(edge()) { Sfx::Crumble } else { Sfx::Bonk });
            rig.shake = rig.shake.max(0.34);
        }
        if crossed(boom()) {
            // Golpe en el fondo: salpica la lava y sube una columna de polvo.
            let stone = kit.cached("cascote", models::chunk);
            let floor = z.with_y(BOTTOM + 0.2);
            fx::burst(&mut kit, floor, stone, Color::WHITE, 14, 0.9, 7.0);
            fx::burst(&mut kit, floor, puff.clone(), hex(0xff7a1a), 30, 0.3, 11.0);
            fx::burst(&mut kit, floor + Vec3::Y * 2.5, puff.clone(), hex(0xffc24a), 16, 0.16, 11.0);
            fx::burst(&mut kit, floor + Vec3::Y * 3.5, puff, hex(0xb9a994), 22, 0.42, 6.5);
            sfx(&mut kit.commands, Sfx::Burst);
            sfx(&mut kit.commands, Sfx::Quake);
            rig.shake = 0.65;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Reparto de una estampida desde esas casillas, de la más cercana al puente a la más alta.
    fn herd(from: &[usize]) -> Vec<(usize, Flight)> {
        from.iter().enumerate().map(|(k, at)| (*at, Flight { rank: k as u8, seat: k as u8, of: from.len() as u8 })).collect()
    }

    fn herds() -> Vec<Vec<(usize, Flight)>> {
        [
            &[62][..],
            &[56, 62],
            &[62, 62],
            &[50, 53, 59, 62],
            &[51, 52, 53, 55, 57, 59, 61, 62],
            &[50, 50, 50, 62],
            &[52, 52, 52, 60, 60, 62, 62, 62],
            &[62; 8],
        ].map(herd).into()
    }

    #[test]
    fn metres_match_the_real_path() {
        for n in REFUGE..=DRAGON {
            assert!(track(metres(n)).distance(isle(n as f32)) < 0.05, "{n}");
        }
        for k in 0..300 {
            let (a, b) = (track(k as f32 * 0.1 - 3.0), track(k as f32 * 0.1 - 2.9));
            assert!((0.085..0.115).contains(&a.distance(b)), "{k}: {}", a.distance(b));
        }
    }

    /// Al deshacerse la foto, cada uno vuelve a su sitio del corro sin atravesar a nadie.
    #[test]
    fn nobody_walks_through_anybody_after_the_photo() {
        for n in 2..=8 {
            for step in 0..=20 {
                let at: Vec<Vec3> = (0..n).map(|k| lineup(k, n).lerp(super::super::ring(k, n), step as f32 / 20.0)).collect();
                for i in 0..n {
                    for j in 0..i {
                        assert!(at[i].distance(at[j]) > 0.33, "{n}: {i} y {j} a {}", at[i].distance(at[j]));
                    }
                }
            }
        }
    }

    /// Nada de lo que se planta en la isla tapa el golpe final.
    #[test]
    fn nothing_grows_in_front_of_the_final_blow() {
        for t in super::super::flora::garden() {
            let (at, big) = (t.at.translation, t.at.scale.x);
            assert!(!in_the_way(at.xz(), 0.5 * big, at.y + 0.4 * big), "{:?} tapa la bola", t.kind);
        }
        // Lo que está a medio camino, y alto, estorba; lo que queda por debajo o a un lado, no.
        let (eye, hit) = (shot(boom()).0, ball(boom()));
        let mid = eye.lerp(hit, 0.8);
        assert!(in_the_way(mid.xz(), 0.5, mid.y) && !in_the_way(mid.xz(), 0.5, mid.y - 3.0));
        assert!(!in_the_way(mid.xz() + Vec2::new(-(hit - eye).z, (hit - eye).x).normalize() * 4.0, 0.5, mid.y));
    }

    /// Acelera, no da saltos, no se hunde en el suelo ni flota, y acaba en el fondo.
    #[test]
    fn ball_rolls_with_weight_and_ends_at_the_bottom() {
        let dt = 1.0 / 60.0;
        let steps = (end() / dt) as usize;
        let speed = |t: f32| ball(t + 0.01).distance(ball(t)) / 0.01;
        for i in 0..steps {
            let t = i as f32 * dt;
            assert!(ball(t).distance(ball(t + dt)) < 0.45, "salto en {t}");
            if (LAND..edge() - 0.05).contains(&t) {
                let p = ball(t);
                let floor = terrain::height(p.xz()).max(p.y - 3.0);
                let gap = p.y - R - floor;
                assert!((0.0..1.0).contains(&gap), "en {t} va a {gap} del suelo");
            }
        }
        assert!(speed(4.9) > 1.6 * speed(LAND + 0.05) - 2.0 && speed(4.9) > 10.0);
        assert!((3.0..5.0).contains(&ball(boom()).y));
        assert!(terrain::height(ball(boom()).xz()) < 4.5, "cae dentro del barranco");
        assert!((5.0..6.0).contains(&edge()) && (7.5..9.5).contains(&end()), "{} {}", edge(), end());
        // En los botes toca de verdad el suelo.
        assert!(HOPS.iter().all(|(at, _)| (ball(LAND + at).y - R - track(START - rolled(*at)).y).abs() < 1e-3));
    }

    /// La bola pisa los talones, pero no toca a nadie; y nadie atraviesa a nadie.
    #[test]
    fn everyone_runs_ahead_and_nobody_gets_run_over() {
        for h in herds() {
            let mut closest = f32::MAX;
            for i in 0..(end() * 30.0) as usize {
                let t = i as f32 / 30.0;
                let at: Vec<Vec3> = h.iter().map(|(from, f)| runner(*from, *f, t).at).collect();
                for (k, p) in at.iter().enumerate() {
                    let d = p.xz().distance(ball(t).xz());
                    if (LAND..edge()).contains(&t) {
                        closest = closest.min(d);
                        assert!(d > R + 0.3, "{t}: la bola a {d} del {k} de {h:?}");
                    }
                    // Los que salen de la misma casilla se abren sobre la marcha.
                    let running = |k: usize| t > dash(h[k].0, h[k].1).leave + 0.5;
                    for j in (0..k).filter(|j| running(*j) && running(k)) {
                        assert!(p.distance(at[j]) > 0.45, "{t}: {j} y {k} a {} en {h:?}", p.distance(at[j]));
                    }
                }
            }
            assert!(closest < 4.2, "sin emoción: {closest}");
        }
    }

    #[test]
    fn runners_start_on_their_tile_and_end_on_their_seat() {
        for h in herds() {
            let n = h.len();
            for (from, f) in h {
                assert_eq!(runner(from, f, 0.0).at, isle(from as f32));
                let last = runner(from, f, end()).at;
                assert!(last.distance(isle(REFUGE as f32) + lineup(f.seat as usize, n)) < 1e-3);
                // Sin tirones y siempre con los pies en el suelo.
                for i in 0..(end() * 60.0) as usize {
                    let t = i as f32 / 60.0;
                    let (a, b) = (runner(from, f, t).at, runner(from, f, t + 1.0 / 60.0).at);
                    let cut = (t..t + 1.0 / 60.0 + 1e-4).contains(&(boom() + BACK));
                    assert!(cut || a.distance(b) < 0.3, "{t}: {}", a.distance(b));
                    assert!(a.y > terrain::height(a.xz()) - 0.12, "{t}: enterrado {} de {}", a.y, terrain::height(a.xz()));
                }
                let steps: Vec<usize> = (0..100).map(|i| passed(from, f, end() * i as f32 / 99.0 + 1e-3)).collect();
                assert!(steps.windows(2).all(|w| w[0] <= w[1]));
                assert_eq!((steps[0], steps[99]), (0, (from - REFUGE).max(1)));
            }
        }
    }

    /// En el plano final se ven todas las caras, seamos los que seamos, y ningún nombre las tapa.
    #[test]
    fn every_face_is_seen_in_the_family_photo() {
        let (eye, look) = shot(boom() + BACK + 0.5);
        let at = |p: Vec3| { let q = super::super::onscreen(eye, look, p); Vec2::new(q.x * 640.0, q.y * 360.0) };
        for n in 1..=8 {
            let feet: Vec<Vec3> = (0..n).map(|k| isle(REFUGE as f32) + lineup(k, n)).collect();
            for k in 0..n {
                let face = at(feet[k] + Vec3::Y * 1.2);
                for j in (0..n).filter(|j| *j != k) {
                    let nearer = eye.distance(feet[j]) < eye.distance(feet[k]);
                    let (top, base) = (at(feet[j] + Vec3::Y * 1.62), at(feet[j]));
                    let covered = (face.x - top.x).abs() < 34.0 && (base.y..top.y + 8.0).contains(&face.y);
                    assert!(!(nearer && covered), "{n}: {j} tapa a {k}");
                }
                for j in 0..n {
                    let tag = at(feet[j] + Vec3::Y * caption(j, n));
                    assert!((tag.y - face.y).abs() > 32.0 || (tag.x - face.x).abs() > 90.0, "{n}: el nombre de {j} tapa a {k}");
                }
            }
        }
    }

    /// La cámara no se mete en el monte y siempre se ve lo que importa.
    #[test]
    fn camera_follows_the_whole_stampede() {
        for i in 0..(end() * 30.0) as usize {
            let t = i as f32 / 30.0;
            let (eye, look) = shot(t);
            assert!(eye.y > terrain::height(eye.xz()) + 1.0, "{t}: cámara enterrada");
            let view = Transform::from_translation(eye).looking_at(look, Vec3::Y).to_matrix().inverse();
            let clip = Mat4::perspective_rh(0.7, 16.0 / 9.0, 0.1, 480.0) * view;
            let seen = |p: Vec3| { let q = clip.project_point3(p); q.x.abs() < 0.98 && q.y.abs() < 0.98 && q.z < 1.0 };
            if (SPIT..boom()).contains(&t) {
                assert!(seen(ball(t)), "{t}: la bola se sale");
            }
            // El golpe: la bola entera, la lava y, arriba, la gente.
            if (boom() - 0.1..boom() + 0.35).contains(&t) {
                let low = track(FAR + 0.6).with_y(BOTTOM);
                let sides = [Vec3::Y, Vec3::NEG_Y, Vec3::X, Vec3::NEG_X].map(|d| ball(t.min(boom())) + d * R);
                assert!(sides.into_iter().chain([low]).all(|p| { let q = clip.project_point3(p); q.x.abs() < 0.92 && q.y.abs() < 0.92 }), "{t}: golpe cortado");
                assert!(terrain::visible(eye, low + Vec3::Y * 0.8), "{t}: no se ve el fondo");
            }
            for (from, f) in herd(&[51, 52, 53, 55, 57, 59, 61, 62]) {
                let p = runner(from, f, t).at + Vec3::Y * 0.8;
                if t > CUTS.1 + 0.2 || (from == DRAGON && t > CUTS.0) {
                    assert!(seen(p) && terrain::visible(eye, p + Vec3::Y * 0.4), "{t}: no se ve al {}", f.rank);
                }
            }
            if let Some(cut) = [CUTS.0, CUTS.1, boom() + BACK].iter().find(|c| (1e-4..1.0 / 30.0 + 1e-4).contains(&(*c - t))) {
                assert!(shot(*cut).0.distance(eye) > 3.0, "corte de verdad");
            } else {
                assert!(shot(t + 1.0 / 30.0).0.distance(eye) < 0.6, "{t}: tirón de cámara");
            }
        }
    }
}
