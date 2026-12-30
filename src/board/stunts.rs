//! Las acrobacias de las casillas: el muelle, el tótem que lanza, el pterodáctilo, el T-Rex, las
//! volteretas cuesta abajo y la caída al Inframundo. Como la bola del dragón (`chase`), todo sale
//! del reloj de cada una: la ficha, quien la mueve y la cámara se calculan para cualquier
//! instante, y así se pueden probar enteras y saltar cuando se quiera.

use std::f32::consts::{PI, TAU};

use bevy::light::NotShadowCaster;
use bevy::prelude::*;

use super::fx::{self, Sample, along, vault};
use super::rules::{CLIFF, GOAL, Move, Place, Style};
use super::scene::{Flap, idol_spot};
use super::terrain::{self, heading, isle, outward, point, smooth};
use super::{Board, PAWN_SCALE, Pawn, models};
use crate::audio::{Sfx, sfx};
use crate::avatar::Anim;
use crate::avatar::build::HIP;
use crate::geo::*;
use crate::kit::Kit;
use crate::ui::scenery::{CameraRig, SceneRoot};

/// Altura de la cintura de una ficha: sobre ella giran las piruetas.
pub const WAIST: f32 = HIP * PAWN_SCALE;
/// Tras aterrizar: se aplasta, se endereza y respira.
const SETTLE: f32 = 0.55;

/// ¿Es uno de los movimientos que se cuentan aquí?
pub fn is(m: &Move) -> bool {
    matches!(m.style, Style::Launch | Style::Soar | Style::Toss | Style::Drag | Style::Flee | Style::Fall)
}

fn ramp(a: f32, b: f32, t: f32) -> f32 {
    ((t - a) / (b - a)).clamp(0.0, 1.0)
}

/// Con impulso: se pasa un poco y vuelve.
fn springy(k: f32) -> f32 {
    let x = k - 1.0;
    1.0 + 2.7 * x * x * x + 1.7 * x * x
}

fn arch(k: f32) -> f32 {
    4.0 * k * (1.0 - k)
}

/// Parte de las casillas que se lleva andada al recorrer `x` de los metros: así no se acelera en
/// el río ni en el hueco del puente, donde hay más trecho de una a otra.
fn even(from: Place, m: &Move, x: f32) -> f32 {
    let (Place::Isle(a), Some(Place::Isle(b))) = (from, m.path.last()) else { return x };
    if a == *b || x <= 0.0 || x >= 1.0 {
        return x.clamp(0.0, 1.0);
    }
    let (a, b) = (a as f32, *b as f32);
    let (la, lb) = (terrain::length_at(a), terrain::length_at(b));
    (tile_at(la + (lb - la) * x) - a) / (b - a)
}

/// Casilla, con decimales, que queda a esos metros de la salida.
fn tile_at(length: f32) -> f32 {
    let (mut lo, mut hi) = (0.0, GOAL as f32);
    for _ in 0..22 {
        let k = (lo + hi) / 2.0;
        if terrain::length_at(k) < length { lo = k } else { hi = k }
    }
    (lo + hi) / 2.0
}

/// Punto del recorrido, con `x` de 0 a 1 en metros.
fn road(from: Place, m: &Move, x: f32) -> Vec3 {
    if from_below(from, m) {
        // De la gruta a la isla se vuela en línea recta.
        return point(from).lerp(point(m.path[m.path.len() - 1]), x.clamp(0.0, 1.0));
    }
    along(from, m, even(from, m, x))
}

/// Sentido de la marcha en ese punto del recorrido, a ras de suelo.
fn course(from: Place, m: &Move, x: f32) -> Vec3 {
    (road(from, m, x + 0.03) - road(from, m, x - 0.03)).with_y(0.0).normalize_or(Vec3::Z)
}

/// ¿Sale volando de la gruta?
fn from_below(from: Place, m: &Move) -> bool {
    matches!((from, m.path.last()), (Place::Under(_), Some(Place::Isle(_))))
}

// ---------------------------------------------------------------- Tiempos

/// El muelle asoma, se comprime y suelta.
const POP: f32 = 0.5;
const SQUEEZE: f32 = 1.3;
const RELEASE: f32 = 1.42;
/// El tótem despierta, agarra, levanta, coge impulso y suelta.
const WAKE: f32 = 0.55;
const GRAB: f32 = 1.2;
const LIFT: f32 = 1.95;
const WIND_UP: f32 = 2.35;
const THROW: f32 = 2.58;
/// El pterodáctilo llega de lejos, agarra, vuela y suelta.
const SWOOP: f32 = 3.0;
const CLUTCH: f32 = 3.3;
const CARRY: f32 = 3.7;
const LET_GO: f32 = CLUTCH + CARRY;
/// Pisotones con los que se acerca el T-Rex, y cuándo ruge y echan a correr.
const STOMPS: [f32; 4] = [0.35, 0.9, 1.45, 2.0];
const ROAR: f32 = 2.1;
const BOLT: f32 = 2.6;
/// Segundos por casilla huyendo.
const PACE: f32 = 0.36;
/// Pierde pie, rueda, se queda tendido y se levanta.
const SLIP: f32 = 0.45;
const DOWN: f32 = 0.35;
const RISE: f32 = 0.6;
/// Se abre el suelo, un instante en el aire, cae, cambia el plano y llega abajo.
const OPEN: f32 = 0.7;
const DROP: f32 = 1.1;
pub const CUT: f32 = 1.75;
const RAIN: f32 = 2.15;
const LAND: f32 = 2.85;

fn rolling(m: &Move) -> f32 {
    0.7 + 0.29 * m.path.len() as f32
}

/// Cuándo toca la ficha su casilla.
pub fn touch(from: Place, m: &Move) -> f32 {
    let n = m.path.len() as f32;
    match m.style {
        Style::Launch => RELEASE + 1.35 + 0.08 * n + if from_below(from, m) { 1.6 } else { 0.0 },
        Style::Toss => THROW + 3.8,
        Style::Soar => LET_GO + 0.34,
        Style::Flee => BOLT + PACE * n,
        Style::Drag => SLIP + rolling(m),
        _ => LAND,
    }
}

pub fn duration(from: Place, m: &Move) -> f32 {
    touch(from, m)
        + match m.style {
            Style::Drag => DOWN + RISE,
            Style::Flee => 0.75,
            Style::Fall => 1.2,
            _ => SETTLE,
        }
}

/// Lo que se queda después quien ha movido a la ficha, mientras se marcha.
fn encore(m: &Move) -> f32 {
    match m.style {
        Style::Soar => 2.0,
        Style::Flee => 2.4,
        Style::Toss => 0.6,
        _ => 0.0,
    }
}

// ---------------------------------------------------------------- La ficha

/// Aterrizaje: se aplasta y se endereza.
fn landing(s: &mut Sample, since: f32) {
    let k = ramp(0.0, 0.42, since);
    s.stretch = 1.0 - 0.24 * (k * PI).sin() * (1.0 - 0.4 * k);
    s.anim = if since < 0.2 { Anim::Slam } else { Anim::Idle };
}

pub fn sample(from: Place, m: &Move, t: f32) -> Sample {
    let end = m.path.last().copied().unwrap_or(from);
    let mut s = Sample { at: point(end), dir: Vec3::ZERO, anim: Anim::Idle, spin: 0.0, flip: 0.0, pivot: WAIST, scale: 1.0, stretch: 1.0 };
    let since = t - touch(from, m);
    s.dir = course(from, m, 1.0);
    match m.style {
        Style::Launch => spring(from, m, t, since, &mut s),
        Style::Toss => toss(from, m, t, since, &mut s),
        Style::Soar => soar(from, m, t, since, &mut s),
        Style::Flee => flee(from, m, t, since, &mut s),
        Style::Drag => tumble(from, m, t, &mut s),
        _ => fall(from, t, since, &mut s),
    }
    s
}

/// Altura del muelle: asoma, se comprime temblando, suelta y se queda oscilando.
fn coil(t: f32) -> f32 {
    const REST: f32 = 0.72;
    const LOW: f32 = 0.2;
    if t < POP {
        return REST * springy(ramp(0.08, POP, t));
    }
    if t < RELEASE {
        return REST + (LOW - REST) * smooth(POP, SQUEEZE, t) + 0.012 * (t * 60.0).sin() * smooth(0.9, SQUEEZE, t);
    }
    let s = t - RELEASE;
    let bounce = REST + (LOW - REST) * (-4.5 * s).exp() * (s * 24.0).cos() + 0.3 * (-6.0 * s).exp() * (s * 24.0).sin();
    bounce * (1.0 - smooth(0.9, 1.25, s))
}

fn spring(from: Place, m: &Move, t: f32, since: f32, s: &mut Sample) {
    let start = point(from);
    // El tirón del muelle lo suelta en lo alto, no al arrancar.
    const SHOVE: f32 = 0.07;
    if t < RELEASE + SHOVE {
        let up = if t < RELEASE { coil(t) } else { coil(RELEASE) + (0.95 - coil(RELEASE)) * ramp(0.0, SHOVE, t - RELEASE) };
        s.at = start + Vec3::Y * up.max(0.0);
        s.dir = if t < 0.25 { Vec3::ZERO } else { course(from, m, 0.0) };
        (s.anim, s.stretch) = if t < POP + 0.1 { (Anim::Teeter, 1.0) } else { (Anim::Slam, 1.0 - 0.13 * smooth(POP, SQUEEZE, t)) };
        if t >= RELEASE {
            (s.anim, s.stretch) = (Anim::Jump, 1.18);
        }
        return;
    }
    if since >= 0.0 {
        return landing(s, since);
    }
    let begin = RELEASE + SHOVE;
    let u = (t - begin) / (touch(from, m) - begin);
    let high = if from_below(from, m) { 9.0 } else { 2.3 + 0.24 * m.path.len() as f32 };
    s.at = road(from, m, u) + Vec3::Y * (0.95 * (1.0 - u) + high * arch(u));
    s.dir = course(from, m, u);
    // Un mortal hacia delante, recogido, y se estira para caer de pie.
    let k = ramp(0.2, 0.8, u);
    s.flip = if (0.0..1.0).contains(&k) { TAU * k * k * (3.0 - 2.0 * k) } else { 0.0 };
    s.anim = if (0.24..0.72).contains(&u) { Anim::Slam } else { Anim::Jump };
    s.stretch = 1.0 + 0.14 * (1.0 - ramp(0.0, 0.2, u)) + 0.08 * ramp(0.85, 1.0, u);
}

/// Dónde está el tótem, hacia dónde lanza y por dónde lleva la cintura de quien ha cogido.
fn grip(from: Place, m: &Move, t: f32) -> Vec3 {
    let (base, _) = idol_spot(!backwards(from, m));
    let fwd = course(from, m, 0.0);
    let low = point(from) + Vec3::Y * WAIST;
    let back = base.with_y(low.y) + Vec3::Y * 2.75 - fwd * 1.15;
    let out = base.with_y(low.y) + Vec3::Y * 2.7 + fwd * 1.5;
    if t < GRAB {
        return low;
    }
    if t < LIFT {
        let k = smooth(GRAB, LIFT, t);
        return low.lerp(back, k) + Vec3::Y * 0.7 * arch(k);
    }
    if t < WIND_UP {
        // Coge impulso: un poco más atrás, temblando del esfuerzo.
        let k = smooth(LIFT, WIND_UP, t);
        return back - fwd * 0.45 * k - Vec3::Y * 0.3 * k + Vec3::Y * 0.02 * (t * 70.0).sin() * k;
    }
    let k = ramp(WIND_UP, THROW, t);
    (back - fwd * 0.45 - Vec3::Y * 0.3).lerp(out, k * k) + Vec3::Y * 0.55 * arch(k * k)
}

/// ¿Lanza hacia la salida, como el tótem rojo?
fn backwards(from: Place, m: &Move) -> bool {
    matches!((from, m.path.last()), (Place::Isle(a), Some(Place::Isle(b))) if *b < a)
}

fn toss(from: Place, m: &Move, t: f32, since: f32, s: &mut Sample) {
    let red = backwards(from, m);
    let fwd = course(from, m, 0.0);
    let (idol, _) = idol_spot(!red);
    // El rojo lo lanza de espaldas, y va dando tumbos; el azul, como un superhéroe.
    let face = |d: Vec3| if red { -d } else { d };
    if t < THROW {
        s.at = grip(from, m, t) - Vec3::Y * WAIST;
        // Lo ve despertar y no se lo cree.
        s.dir = if t < 0.2 { Vec3::ZERO } else if t < GRAB { idol - point(from) } else { face(fwd) };
        s.anim = if t < 0.3 { Anim::Idle } else { Anim::Fright };
        if t > GRAB {
            s.dir = (idol - point(from)).with_y(0.0).normalize_or(Vec3::Z).lerp(face(fwd), smooth(GRAB, LIFT, t));
            // Se tumba hacia atrás con el impulso y sale por delante.
            let lean = smooth(LIFT - 0.2, WIND_UP, t) * (1.0 - ramp(WIND_UP, THROW, t));
            s.flip = if red { 0.55 } else { -0.55 } * lean;
        }
        return;
    }
    if since >= 0.0 {
        return landing(s, since);
    }
    let u = (t - THROW) / (touch(from, m) - THROW);
    let away = grip(from, m, THROW) - point(from) - Vec3::Y * WAIST;
    s.at = road(from, m, u) + away * (1.0 - u) * (1.0 - u) + Vec3::Y * 6.4 * arch(u);
    s.dir = face(course(from, m, u));
    if red {
        let k = u * (2.0 - u) * 0.5 + u * 0.5;
        s.flip = if u < 0.97 { -TAU * 3.0 * k } else { 0.0 };
        s.anim = Anim::Panic;
    } else {
        s.flip = 1.25 * smooth(0.0, 0.14, u) * (1.0 - smooth(0.72, 0.95, u));
        s.anim = if u < 0.82 { Anim::Hang } else { Anim::Jump };
    }
    s.stretch = 1.0 + 0.12 * (1.0 - ramp(0.0, 0.25, u));
}

/// De las manos de quien cuelga a las garras, y de las garras al centro del pterodáctilo.
const REACH: f32 = 1.66;
const TALONS: f32 = 1.12;
/// Lo que mide respecto a su molde.
const BIRD: f32 = 1.55;

/// Altura a la que lo lleva sobre el camino.
fn cruise(t: f32) -> f32 {
    let bob = 0.12 * (t * 5.2).sin() * smooth(CLUTCH, CLUTCH + 0.5, t);
    (3.4 + bob) * smooth(CLUTCH - 0.1, CLUTCH + 1.0, t) * (1.0 - smooth(LET_GO - 1.1, LET_GO, t)) + 0.62 * smooth(LET_GO - 1.1, LET_GO, t)
}

/// Parte del camino que ha recorrido por el aire.
fn flown(t: f32) -> f32 {
    smooth(CLUTCH + 0.1, LET_GO, t)
}

fn soar(from: Place, m: &Move, t: f32, since: f32, s: &mut Sample) {
    if t < CLUTCH {
        s.dir = if t < 0.5 { Vec3::ZERO } else { course(from, m, 0.0) };
        s.at = point(from);
        s.anim = if t < 0.5 { Anim::Idle } else if t < SWOOP - 0.55 { Anim::LookUp } else if t < SWOOP - 0.1 { Anim::Fright } else { Anim::Hang };
        return;
    }
    if since >= 0.0 {
        return landing(s, since);
    }
    let x = flown(t);
    s.at = road(from, m, x) + Vec3::Y * cruise(t);
    s.dir = course(from, m, x);
    if t < LET_GO {
        // Cuelga de las garras: las piernas se quedan atrás con la velocidad.
        let speed = arch(ramp(CLUTCH + 0.1, LET_GO, t));
        s.flip = 0.42 * speed + 0.1 * (t * 4.2).sin() * smooth(CLUTCH, CLUTCH + 0.5, t) * (1.0 - smooth(LET_GO - 0.4, LET_GO, t));
        s.pivot = REACH;
        s.anim = Anim::Hang;
    } else {
        let k = ramp(LET_GO, LET_GO + 0.34, t);
        s.at = point(*m.path.last().unwrap_or(&from)) + Vec3::Y * 0.62 * (1.0 - k * k);
        s.anim = Anim::Jump;
    }
}

/// Lo recorrido huyendo, de 0 a 1: arranca de golpe y derrapa al llegar.
fn fled(from: Place, m: &Move, t: f32) -> f32 {
    let k = ramp(BOLT, touch(from, m), t);
    let x = k * k * (3.0 - 2.0 * k);
    0.78 * k + 0.22 * x
}

fn flee(from: Place, m: &Move, t: f32, since: f32, s: &mut Sample) {
    let run = course(from, m, 0.0);
    if t < BOLT {
        s.at = point(from);
        // Tiembla el suelo, mira alrededor y lo ve venir.
        let near = STOMPS.iter().filter(|a| t >= **a).map(|a| (1.0 - (t - a) / 0.22).max(0.0)).fold(0.0, f32::max);
        s.at.y += 0.13 * arch(1.0 - near).max(0.0) * near;
        s.dir = if t < 0.6 { Vec3::ZERO } else { -run };
        s.anim = if t < STOMPS[0] { Anim::Idle } else if t < 1.1 { Anim::Teeter } else { Anim::Fright };
        return;
    }
    if since >= 0.0 {
        // A salvo: sin aliento, y se vuelve a mirar.
        s.dir = if since < 0.25 { course(from, m, 1.0) } else { -course(from, m, 1.0) };
        s.anim = Anim::Pant;
        return;
    }
    let x = fled(from, m, t);
    s.at = road(from, m, x) + Vec3::Y * (vault(from, m, even(from, m, x)) + 0.07 * (t * 2.9 * TAU).cos().abs());
    s.dir = course(from, m, x);
    s.anim = Anim::Panic;
}

/// Vueltas que da rodando: las que pide la distancia, y siempre acaba boca abajo.
fn turns(from: Place, m: &Move) -> f32 {
    let far: f32 = (0..12).map(|i| road(from, m, i as f32 / 12.0).distance(road(from, m, (i + 1) as f32 / 12.0))).sum();
    (far / 3.0 + 0.25).round().max(1.0)
}

/// Lo rodado, de 0 a 1: coge velocidad enseguida y la va perdiendo contra el suelo.
fn rolled(m: &Move, t: f32) -> f32 {
    let k = ramp(SLIP, SLIP + rolling(m), t).powf(0.78);
    k * k * (3.0 - 2.0 * k)
}

/// Bote de cada golpe contra el suelo, cada vez más bajo.
fn bump(k: f32) -> f32 {
    [(0.1, 0.34, 0.5), (0.34, 0.54, 0.3), (0.54, 0.7, 0.14)].into_iter().find(|(a, b, _)| (*a..*b).contains(&k)).map_or(0.0, |(a, b, h)| h * arch((k - a) / (b - a)))
}

/// Momentos en los que pega contra el suelo, de 0 a 1 de lo que rueda.
const THUDS: [f32; 5] = [0.1, 0.34, 0.54, 0.7, 0.98];

fn tumble(from: Place, m: &Move, t: f32, s: &mut Sample) {
    let k = ramp(SLIP, SLIP + rolling(m), t);
    let x = rolled(m, t);
    // De cara al frente aunque vaya hacia atrás.
    s.dir = -course(from, m, x);
    let whole = TAU * turns(from, m);
    // Hecho un ovillo, lo que levanta la cintura depende de qué parte toca el suelo.
    let round = |a: f32, legs: f32| {
        let c = a.cos();
        Vec2::new(c * if c > 0.0 { legs } else { 0.62 }, 0.33 * a.sin()).length()
    };
    if t < SLIP {
        // Resbala, manotea y se va hacia atrás.
        let lean = smooth(0.12, SLIP, t);
        if t < 0.08 {
            s.dir = Vec3::ZERO;
        }
        s.at = point(from);
        (s.flip, s.anim) = (-0.5 * lean * lean, Anim::Teeter);
        return;
    }
    let over = SLIP + rolling(m) + DOWN;
    if t < over {
        s.flip = -0.5 - (whole - PI / 2.0 - 0.5) * x;
        let legs = WAIST + (0.42 - WAIST) * smooth(0.0, 0.2, k);
        s.at = road(from, m, x) + Vec3::Y * (round(s.flip, legs) - WAIST + bump(k) + vault(from, m, even(from, m, x)));
        s.anim = Anim::Slam;
        return;
    }
    // Tendido boca abajo: empuja con las manos y se pone en pie.
    let up = smooth(over, over + RISE * 0.8, t);
    s.flip = if up < 1.0 { -whole + PI / 2.0 * (1.0 - up) } else { 0.0 };
    s.at = point(*m.path.last().unwrap_or(&from)) + Vec3::Y * (round(s.flip, WAIST) - WAIST).min(0.0);
    s.anim = Anim::Pant;
}

/// ¿Se ha caído por el hueco del puente, y no por una calavera?
fn off_the_bridge(from: Place) -> bool {
    from == Place::Isle(CLIFF)
}

fn fall(from: Place, t: f32, since: f32, s: &mut Sample) {
    let start = point(from);
    let out = outward(start);
    if t < CUT {
        s.dir = if t < 0.1 { Vec3::ZERO } else { out };
        s.at = start;
        let sink = (t - DROP).max(0.0);
        if off_the_bridge(from) {
            // Salta, no llega, se queda un instante en el aire y cae al barranco.
            let gap = isle(CLIFF as f32 + 0.52);
            let k = ramp(0.3, 0.85, t);
            s.at = start.lerp(gap, k) + Vec3::Y * 1.5 * (k * PI / 2.0).sin();
            s.dir = heading(CLIFF as f32);
            s.anim = if t < 0.3 { Anim::Slam } else { Anim::Panic };
            s.stretch = if t < 0.3 { 0.88 } else { 1.0 };
        } else {
            s.anim = if t < 0.2 { Anim::Idle } else if t < OPEN - 0.15 { Anim::Teeter } else { Anim::Panic };
            // Ya no pisa nada, pero todavía no se ha enterado.
            s.at.y += 0.12 * smooth(OPEN - 0.1, OPEN + 0.1, t);
        }
        s.at.y -= 11.0 * sink * sink;
        s.stretch += 0.16 * ramp(0.0, 0.3, sink);
        return;
    }
    // Abajo: entra por el techo de la gruta, de cuerpo entero.
    s.dir = Vec3::Z;
    if since < 0.0 {
        let k = ramp(RAIN, LAND, t);
        s.at.y += 11.0 * (1.0 - k * k);
        s.anim = Anim::Panic;
        s.stretch = 1.0 + 0.12 * k;
        return;
    }
    // Golpe, un bote y se queda hecho un ovillo antes de levantarse.
    let hop = ramp(0.06, 0.4, since);
    let crouch = smooth(0.0, 0.09, since) * (1.0 - smooth(0.62, 0.95, since));
    s.at.y += 0.42 * arch(hop) - 0.36 * crouch;
    s.stretch = 1.0 - 0.22 * (1.0 - ramp(0.0, 0.12, since)) - 0.08 * (ramp(0.4, 0.5, since) * PI).sin();
    s.anim = if since < 0.7 { Anim::Slam } else { Anim::Pant };
}

// ---------------------------------------------------------------- Quienes los mueven

/// Sitio del pterodáctilo, hacia dónde mira y cuánto cabecea.
fn bird(plan: &Plan, t: f32) -> (Vec3, Vec3, f32) {
    let (from, m) = (plan.from, &plan.m);
    let over = |t: f32| sample(from, m, t).at + Vec3::Y * (REACH + TALONS);
    let spot = |t: f32| {
        if t < SWOOP {
            // De un punto lejano, en curva, hasta quedarse encima.
            let k = ramp(0.0, SWOOP, t);
            let k = 0.35 * k + 0.65 * k * k * (3.0 - 2.0 * k);
            let (a, c) = (plan.entry, point(from) + Vec3::Y * (REACH + TALONS));
            let b = c + Vec3::Y * 3.6 - course(from, m, 0.0) * 6.0;
            return a.lerp(b, k).lerp(b.lerp(c, k), k);
        }
        if t < LET_GO {
            return over(t.max(CLUTCH)) + Vec3::Y * 0.1 * (t * 9.0).sin() * (1.0 - smooth(CLUTCH - 0.1, CLUTCH, t));
        }
        // Remonta y se pierde de vista mar adentro.
        let s = t - LET_GO;
        let last = over(LET_GO - 1e-3);
        let away = (course(from, m, 1.0) + outward(last) * 0.35).normalize();
        last + away * (1.4 * s + 3.6 * s * s) + Vec3::Y * (1.0 * s + 1.7 * s * s)
    };
    let at = spot(t);
    let d = spot(t + 0.05) - spot((t - 0.05).max(0.0));
    let fast = smooth(0.05, 0.4, d.with_y(0.0).length());
    let dir = d.with_y(0.0).normalize_or(Vec3::Z).lerp(course(from, m, flown(t)), 1.0 - fast);
    (at, dir, -(d.y.atan2(d.with_y(0.0).length().max(0.35))).clamp(-0.6, 0.6) * fast)
}

/// Metros de una casilla a la siguiente.
const STEP: f32 = 2.8;
/// Lo grande que es el T-Rex respecto a su molde.
const BEAST: f32 = 1.75;

/// Cuánto camino le saca la presa al T-Rex, en casillas.
fn lead(from: Place, m: &Move, t: f32) -> f32 {
    const NEAR: f32 = 1.62;
    if t < STOMPS[3] {
        // Un paso con cada pisotón.
        let k: f32 = STOMPS.iter().map(|a| smooth(a - 0.36, *a, t) / 4.0).sum();
        return 3.7 + (NEAR - 3.7) * k;
    }
    let end = touch(from, m);
    // Arranca tarde, le pisa los talones a mitad de la carrera y al final se rinde.
    let chase = NEAR + 0.35 * arch(ramp(BOLT, BOLT + 0.7, t)) - 0.36 * smooth(BOLT + 0.35, BOLT + 0.45 + 0.35 * (end - BOLT), t);
    chase + 0.55 * smooth(end - 0.45, end + 0.1, t) + 2.4 * walk_off(t - end)
}

/// Lo que se ha alejado ya, después de darse la vuelta.
fn walk_off(since: f32) -> f32 {
    let s = (since - 1.35).max(0.0);
    (s * s / 0.8).min(s) * 1.05
}

/// Sitio del T-Rex, hacia dónde mira, cuánto se encabrita y por dónde lleva la zancada.
fn beast(from: Place, m: &Move, t: f32) -> (Vec3, Vec3, f32, f32) {
    let Place::Isle(start) = from else { return (point(from), Vec3::Z, 0.0, 0.0) };
    // En metros, para que no pegue tirones en el río.
    let (la, lb) = (terrain::length_at(start as f32), terrain::length_at((start - m.path.len()) as f32));
    let at = tile_at(la - (la - lb) * fled(from, m, t) + lead(from, m, t) * STEP);
    let end = touch(from, m);
    let turn = smooth(end + 0.8, end + 1.35, t) * PI;
    let dir = Quat::from_rotation_y(turn) * -heading(at);
    let howl = |a: f32| (ramp(a, a + 0.6, t) * PI).sin().max(0.0);
    let rear = 0.24 * (howl(ROAR) + howl(end + 0.15));
    // La zancada va con lo andado, para que no patine: media vuelta, un paso.
    let phase = if t < STOMPS[3] {
        STOMPS.iter().map(|a| smooth(a - 0.5, *a, t)).sum::<f32>() * PI
    } else {
        let far = (la - lb) * fled(from, m, t) - (lead(from, m, t) - lead(from, m, STOMPS[3])) * STEP;
        far.abs() / 1.75 * PI
    };
    let hop = fx::hurdle(at);
    (isle(at) + Vec3::Y * (hop + 0.1 * phase.sin().abs() * f32::from(rear < 0.02)), dir, rear, phase)
}

// ---------------------------------------------------------------- La cámara

/// Todo lo que hace falta para rodar una acrobacia, calculado una vez al empezar.
pub struct Plan {
    from: Place,
    m: Move,
    /// De dónde sale el pterodáctilo.
    entry: Vec3,
    /// De lo que se mira a la cámara, en puntos repartidos por el recorrido.
    offsets: Vec<Vec3>,
    /// Los planos ya limados, a `RATE` por segundo.
    reel: Vec<(Vec3, Vec3)>,
}

/// Fotogramas por segundo con los que se prepara la cámara, y cuántos se promedian a cada lado.
const RATE: f32 = 40.0;
const BLUR: i32 = 14;

impl Plan {
    pub fn new(from: Place, m: &Move) -> Self {
        let n = (m.path.len() / 2).max(2);
        let mut offsets: Vec<Vec3> = (0..=n).map(|i| { let (eye, look) = super::frame(&[road(from, m, i as f32 / n as f32)]); eye - look }).collect();
        // Los extremos son los planos de siempre; por el medio se liman los cambios de ángulo.
        for _ in 0..3 {
            let was = offsets.clone();
            for i in 1..n {
                offsets[i] = (was[i - 1] + was[i] * 2.0 + was[i + 1]) / 4.0;
            }
        }
        let mut plan = Self { from, m: m.clone(), entry: Vec3::ZERO, offsets, reel: Vec::new() };
        if m.style == Style::Soar {
            plan.entry = plan.horizon();
        }
        let end = ((duration(from, m) + 0.5) * RATE) as i32;
        let raw: Vec<(Vec3, Vec3)> = (0..=end).map(|i| plan.raw(i as f32 / RATE)).collect();
        // Promedia los planos vecinos sin mezclar los de un lado y otro del corte.
        let half = |i: i32| m.style == Style::Fall && i as f32 / RATE >= CUT;
        plan.reel = (0..=end)
            .map(|i| {
                let mut sum = (Vec3::ZERO, Vec3::ZERO, 0.0);
                for d in -BLUR..=BLUR {
                    let mut j = (i + d).clamp(0, end);
                    if half(j) != half(i) {
                        j = i;
                    }
                    let w = 1.0 + (d as f32 / (BLUR + 1) as f32 * PI).cos();
                    let (eye, look) = raw[j as usize];
                    sum = (sum.0 + eye * w, sum.1 + look * w, sum.2 + w);
                }
                (sum.0 / sum.2, sum.1 / sum.2)
            })
            .collect();
        plan
    }

    /// De dónde viene el pterodáctilo: de lejos, camino arriba, por delante de los riscos y por
    /// encima de los árboles. Así cruza la pantalla entera antes de dar la vuelta y agarrar.
    fn horizon(&self) -> Vec3 {
        let p = point(self.from);
        let yaw = 1.15f32;
        p + (course(self.from, &self.m, 0.0) * yaw.sin() - outward(p) * yaw.cos()) * 36.0 + Vec3::Y * 8.0
    }

    /// ¿Se ve ese punto en ese momento, sin salirse ni tener el monte delante?
    #[cfg(test)]
    fn sees(&self, t: f32, p: Vec3) -> bool {
        let (eye, look) = self.shot(t);
        let q = super::onscreen(eye, look, p);
        q.x.abs() < 0.94 && (-0.94..0.62).contains(&q.y) && terrain::visible(eye, p)
    }

    /// De lo que se mira a la cámara, a esa altura del recorrido.
    fn offset(&self, x: f32) -> Vec3 {
        let n = self.offsets.len() - 1;
        let x = x.clamp(0.0, 1.0) * n as f32;
        let i = (x as usize).min(n - 1);
        self.offsets[i].lerp(self.offsets[i + 1], smooth(0.0, 1.0, x - i as f32))
    }

    /// Plano de cada momento, sin tirones.
    pub fn shot(&self, t: f32) -> (Vec3, Vec3) {
        let x = (t.max(0.0) * RATE).min((self.reel.len() - 1) as f32);
        let i = x as usize;
        let (a, b) = (self.reel[i], self.reel[(i + 1).min(self.reel.len() - 1)]);
        if self.m.style == Style::Fall && (t >= CUT) != ((i + 1) as f32 / RATE >= CUT) {
            return a;
        }
        if self.m.style == Style::Fall && t >= CUT && (i as f32 / RATE) < CUT {
            return b;
        }
        (a.0.lerp(b.0, x.fract()), a.1.lerp(b.1, x.fract()))
    }

    /// Plano en bruto: acompaña a la ficha sin saltos, y acaba en el encuadre normal de
    /// su casilla. Solo corta al caer al Inframundo, porque cambia de sitio.
    fn raw(&self, t: f32) -> (Vec3, Vec3) {
        let (from, m) = (self.from, &self.m);
        let end = touch(from, m);
        let done = |lag: f32| smooth(end - lag, end + 0.45, t);
        // Por dónde va, cuánto sube la mirada con la ficha y cuánto se aleja la cámara.
        let (x, up, far, aside) = match m.style {
            Style::Launch => {
                let u = ramp(RELEASE, end, t);
                let high = sample(from, m, t).at.y - road(from, m, u).y;
                (0.85 * u + 0.15 * smooth(0.0, 1.0, u), 0.5 * high * smooth(RELEASE, RELEASE + 0.4, t), 1.0 - 0.12 * smooth(0.0, POP, t) + 0.42 * smooth(RELEASE - 0.35, RELEASE + 0.45, t) - 0.3 * done(0.5), Vec3::ZERO)
            }
            Style::Toss => {
                let u = ramp(THROW, end, t);
                let high = 2.1 * smooth(GRAB - 0.2, LIFT, t) * (1.0 - smooth(THROW, THROW + 1.0, t)) + 0.78 * 6.4 * arch(u);
                (0.7 * u + 0.3 * smooth(0.0, 1.0, u), high, 1.0 + 0.2 * smooth(0.0, WAKE, t) + 0.45 * smooth(WIND_UP - 0.3, THROW + 0.7, t) - 0.65 * done(0.9), Vec3::ZERO)
            }
            Style::Soar => {
                let k = smooth(0.0, 0.5, t) * (1.0 - smooth(SWOOP - 0.8, SWOOP + 0.2, t));
                (flown(t), 1.9 * k + 0.75 * cruise(t) * (1.0 - done(1.0)) + 0.6 * smooth(SWOOP - 0.8, CLUTCH, t) * (1.0 - done(1.0)), 1.0 + 0.75 * smooth(0.0, 0.7, t) - 0.75 * done(1.0), Vec3::ZERO)
            }
            Style::Flee => {
                // Entre la presa y la fiera, para que se vean las dos.
                let both = smooth(0.1, 1.2, t) * (1.0 - done(0.2));
                (fled(from, m, t), 0.55 * both, 1.0 + 0.5 * both, -course(from, m, fled(from, m, t)) * 1.7 * both)
            }
            Style::Drag => (rolled(m, t), 0.0, 1.0 - 0.1 * smooth(0.0, SLIP, t) + 0.1 * done(0.4), Vec3::ZERO),
            _ => return self.plunge(t),
        };
        let look = road(from, m, x) + aside + Vec3::Y * (0.7 + up);
        let mut off = self.offset(x) * far;
        if m.style == Style::Soar {
            // Más bajo mientras viene, para que quepa el horizonte.
            off.y *= 1.0 - 0.5 * smooth(0.0, 0.7, t) * (1.0 - smooth(SWOOP - 0.8, SWOOP + 0.5, t));
        }
        let lift = Vec3::Y * off.length() * 0.085;
        let mut eye = look + off + lift;
        // Nunca por dentro del monte.
        eye.y = eye.y.max(terrain::height(eye.xz()) + 1.5);
        (eye, look + lift)
    }

    /// La caída: de cerca y desde arriba, para ver el agujero; y, tras el corte, la gruta, con la
    /// mirada bajando con quien llega.
    fn plunge(&self, t: f32) -> (Vec3, Vec3) {
        if t < CUT {
            let (eye, look) = if off_the_bridge(self.from) { super::portrait_of(super::Tile::Cliff).unwrap_or_default() } else { super::frame(&[point(self.from)]) };
            let k = smooth(0.0, 0.8, t);
            let off = eye - look;
            let down = -1.1 * smooth(DROP, CUT, t);
            let look = look + Vec3::Y * (0.085 * off.length() * (1.0 - 0.5 * k) + down);
            return (look + off * (1.0 - 0.2 * k) + Vec3::Y * 1.8 * k, look);
        }
        let (eye, look) = super::frame(&[point(Place::Under(1))]);
        let off = eye - look;
        let up = 1.7 * (1.0 - smooth(LAND - 0.35, LAND + 0.7, t));
        let look = look + Vec3::Y * (0.085 * off.length() + up);
        (look + off * (1.0 + 0.12 * (1.0 - smooth(LAND, LAND + 0.9, t))) - Vec3::Y * up * 0.5, look)
    }
}

/// Una acrobacia en marcha, con su reloj.
#[derive(Component)]
pub struct Act {
    who: Entity,
    plan: Plan,
    t: f32,
    /// La ficha sigue en ello: la cámara es suya.
    live: bool,
    /// Plano del que se viene; de él se pasa al primero sin saltos.
    start: Option<(Vec3, Vec3)>,
}

impl Act {
    pub fn live(&self) -> bool {
        self.live
    }

    /// Plano de ahora mismo, enlazado con el que hubiera al empezar.
    pub fn camera(&mut self, rig: &CameraRig) -> (Vec3, Vec3) {
        let (eye, look) = self.plan.shot(self.t);
        let first = *self.start.get_or_insert((rig.eye, rig.look));
        // Si la cámara estaba en la otra punta, corta.
        let near = first.0.distance(self.plan.shot(0.0).0) < 14.0 && first.1.distance(self.plan.shot(0.0).1) < 9.0;
        let k = if near { smooth(0.0, 0.9, self.t) } else { 1.0 };
        if k < 1.0 { (first.0.lerp(eye, k), first.1.lerp(look, k)) } else { (eye, look) }
    }
}

// ---------------------------------------------------------------- En escena

/// Piezas que se mueven por separado.
#[derive(Component, Clone, Copy)]
pub enum Piece {
    Coil,
    Cap,
    /// Pata del T-Rex; el signo la desfasa.
    Leg(f32),
}

pub fn begin(kit: &mut Kit, who: Entity, from: Place, m: &Move) {
    let toy = kit.mats.toy.clone();
    let mut kids = Vec::new();
    match m.style {
        Style::Launch => {
            for (piece, name, make) in [(Piece::Coil, "muelle", models::coil as fn() -> Geo), (Piece::Cap, "tapa del muelle", models::coil_cap)] {
                let mesh = kit.cached(name, make);
                kids.push(kit.commands.spawn((Mesh3d(mesh), MeshMaterial3d(toy.clone()), Transform::from_scale(Vec3::splat(1e-3)), piece)).id());
            }
        }
        Style::Soar => {
            let mesh = kit.cached("pterodactilo", models::ptero);
            kids.push(kit.commands.spawn((Mesh3d(mesh), MeshMaterial3d(toy.clone()), Transform::IDENTITY)).id());
            let mesh = kit.cached("ala de pterodactilo", models::wing);
            for side in [1.0, -1.0] {
                // Reflejada en X y no girada, para que el borde de ataque quede delante.
                kids.push(kit.commands.spawn((Mesh3d(mesh.clone()), MeshMaterial3d(toy.clone()), Transform::from_xyz(side * 0.15, 0.05, 0.0), Flap { side, speed: 9.0, angle: 0.62 })).id());
            }
        }
        Style::Flee => {
            let mesh = kit.cached("t-rex", models::trex);
            kids.push(kit.commands.spawn((Mesh3d(mesh), MeshMaterial3d(toy.clone()), Transform::IDENTITY)).id());
            let mesh = kit.cached("pata de t-rex", models::trex_leg);
            for side in [1.0, -1.0] {
                kids.push(kit.commands.spawn((Mesh3d(mesh.clone()), MeshMaterial3d(toy.clone()), Transform::from_xyz(side * 0.32, 1.08, -0.05), Piece::Leg(side))).id());
            }
        }
        Style::Fall if !off_the_bridge(from) => {
            let mesh = kit.cached("agujero", models::pit);
            kids.push(kit.commands.spawn((Mesh3d(mesh), MeshMaterial3d(toy.clone()), Transform::IDENTITY, NotShadowCaster)).id());
        }
        _ => {}
    }
    let root = kit.root(Transform::from_translation(point(from)).with_scale(Vec3::splat(1e-3)));
    kit.adopt(root, &kids);
    kit.commands.entity(root).insert((SceneRoot, DespawnOnExit(crate::state::Screen::Board), Act { who, plan: Plan::new(from, m), t: 0.0, live: true, start: None }));
}

/// Agujero que se abre y se cierra para que asome quien vuelve del Inframundo.
#[derive(Component)]
pub struct Burrow(f32);

pub fn burrow(kit: &mut Kit, at: Vec3) {
    let (mesh, stone, toy) = (kit.cached("agujero", models::pit), kit.cached("cascote", models::chunk), kit.mats.toy.clone());
    kit.commands.spawn((Mesh3d(mesh), MeshMaterial3d(toy), Transform::from_translation(at + Vec3::Y * 0.02).with_scale(Vec3::splat(1e-3)), Burrow(0.0), NotShadowCaster, SceneRoot, DespawnOnExit(crate::state::Screen::Board)));
    fx::burst(kit, at + Vec3::Y * 0.15, stone, Color::WHITE, 8, 0.4, 3.0);
    let puff = kit.ball();
    fx::burst(kit, at + Vec3::Y * 0.15, puff, hex(0x8a4fd0), 10, 0.16, 2.4);
}

pub fn burrows(mut commands: Commands, time: Res<Time>, mut all: Query<(Entity, &mut Burrow, &mut Transform)>) {
    for (e, mut b, mut t) in &mut all {
        b.0 += time.delta_secs();
        let k = (springy(ramp(0.0, 0.22, b.0)) * (1.0 - smooth(0.62, 1.0, b.0))).max(1e-3);
        t.scale = Vec3::new(k, 1.0, k);
        if b.0 > 1.0 {
            commands.entity(e).despawn();
        }
    }
}

fn turned(d: Vec3) -> Quat {
    Quat::from_rotation_y(d.x.atan2(d.z))
}

/// Mueve a los que mueven, con su polvo, sus temblores y sus ruidos. Va detrás de las fichas y
/// lleva su mismo reloj.
#[allow(clippy::type_complexity)]
pub fn perform(mut kit: Kit, time: Res<Time>, board: Res<Board>, mut rig: ResMut<CameraRig>, pawns: Query<&Pawn>, mut acts: Query<(Entity, &mut Act, &mut Transform, Option<&Children>), Without<Piece>>, mut pieces: Query<(&Piece, &mut Transform), Without<Act>>) {
    let dt = time.delta_secs();
    for (e, mut a, mut root, kids) in &mut acts {
        let (from, m) = (a.plan.from, a.plan.m.clone());
        let total = duration(from, &m);
        let was = a.t;
        let playing = pawns.get(a.who).ok().filter(|p| p.at == from && p.legs.front() == Some(&m)).map(|p| (p.t - dt).max(0.0));
        if a.live && board.hurry {
            // Se la han saltado: directamente al último plano.
            let (eye, look) = a.plan.shot(total);
            rig.cut_to(eye, look, 0.7);
            kit.commands.entity(e).despawn();
            continue;
        }
        a.live = playing.is_some() || was == 0.0;
        a.t = playing.unwrap_or(was + dt);
        let t = a.t;
        if t > total + encore(&m) {
            kit.commands.entity(e).despawn();
            continue;
        }
        let crossed = |at: f32| was < at && t >= at;
        let (start, dest) = (point(from), point(*m.path.last().unwrap_or(&from)));
        let touch = touch(from, &m);
        let puff = kit.ball();
        let mut shake = |k: f32| rig.shake = rig.shake.max(k);
        let earth = hex(0xc9ad7e);
        match m.style {
            Style::Launch => {
                *root = Transform::from_translation(start);
                let high = coil(t).max(0.0);
                for k in kids.into_iter().flatten() {
                    let Ok((piece, mut p)) = pieces.get_mut(*k) else { continue };
                    let wide = (high * 4.0).clamp(1e-3, 1.0);
                    match piece {
                        Piece::Coil => *p = Transform::from_scale(Vec3::new(wide, high.max(1e-3), wide)),
                        _ => *p = Transform::from_xyz(0.0, high - 0.05, 0.0).with_scale(Vec3::splat(wide)),
                    }
                }
                if crossed(0.1) {
                    fx::dust(&mut kit, start, true);
                    sfx(&mut kit.commands, Sfx::Pop);
                }
                if crossed(RELEASE) {
                    fx::burst(&mut kit, start + Vec3::Y * 0.4, puff.clone(), hex(0x8fc8ff), 14, 0.13, 3.4);
                    fx::dust(&mut kit, start, true);
                    sfx(&mut kit.commands, Sfx::Whoosh);
                    shake(0.1);
                }
                if crossed(touch) {
                    fx::burst(&mut kit, dest + Vec3::Y * 0.1, puff, earth, 8, 0.2, 1.8);
                    shake(0.12);
                }
            }
            Style::Toss => {
                let hands = grip(from, &m, t);
                if crossed(0.05) || crossed(0.35) {
                    fx::burst(&mut kit, idol_spot(!backwards(from, &m)).0 + Vec3::Y * 0.2, puff.clone(), earth, 10, 0.26, 1.8);
                    sfx(&mut kit.commands, Sfx::Quake);
                    shake(0.16);
                }
                if crossed(GRAB) {
                    fx::burst(&mut kit, hands, puff.clone(), earth, 8, 0.14, 1.8);
                    sfx(&mut kit.commands, Sfx::Bonk);
                    shake(0.08);
                }
                if crossed(THROW) {
                    fx::burst(&mut kit, hands, puff.clone(), if backwards(from, &m) { hex(0xff5f55) } else { hex(0x6fd0ff) }, 24, 0.18, 4.4);
                    sfx(&mut kit.commands, Sfx::Whoosh);
                    shake(0.24);
                }
                // Una estela que se queda atrás.
                if (THROW..touch).contains(&t) && (was * 14.0) as i32 != (t * 14.0) as i32 {
                    let at = sample(from, &m, t).at + Vec3::Y * WAIST;
                    fx::burst(&mut kit, at, puff.clone(), Color::WHITE, 2, 0.16, 0.5);
                }
                if crossed(touch) {
                    fx::burst(&mut kit, dest + Vec3::Y * 0.1, puff, earth, 16, 0.2, 2.8);
                    sfx(&mut kit.commands, Sfx::Quake);
                    shake(0.26);
                }
            }
            Style::Soar => {
                let (at, dir, pitch) = bird(&a.plan, t);
                *root = Transform::from_translation(at).with_rotation(turned(dir) * Quat::from_rotation_x(pitch)).with_scale(Vec3::splat(BIRD));
                if crossed(0.5) || crossed(LET_GO + 0.2) {
                    sfx(&mut kit.commands, Sfx::Whoosh);
                }
                if crossed(SWOOP) {
                    // El aire de las alas levanta polvo.
                    fx::dust(&mut kit, start, true);
                    fx::burst(&mut kit, start + Vec3::Y * 0.1, puff.clone(), earth, 10, 0.24, 2.2);
                    sfx(&mut kit.commands, Sfx::Whoosh);
                    shake(0.1);
                }
                if crossed(CLUTCH) {
                    sfx(&mut kit.commands, Sfx::Hop);
                }
                if crossed(touch) {
                    fx::burst(&mut kit, dest + Vec3::Y * 0.1, puff, earth, 6, 0.18, 1.6);
                }
            }
            Style::Flee => {
                let (at, dir, rear, phase) = beast(from, &m, t);
                *root = Transform::from_translation(at).with_rotation(turned(dir) * Quat::from_rotation_x(-rear)).with_scale(Vec3::splat(BEAST));
                for k in kids.into_iter().flatten() {
                    let Ok((piece, mut p)) = pieces.get_mut(*k) else { continue };
                    if let Piece::Leg(side) = piece {
                        p.rotation = Quat::from_rotation_x(0.62 * phase.sin() * side + rear);
                    }
                }
                // Cada media zancada, un pisotón que se nota en el suelo.
                if (beast(from, &m, was).3 / PI) as i32 != (phase / PI + 1e-3) as i32 {
                    fx::burst(&mut kit, at + Vec3::Y * 0.15, puff.clone(), earth, 7, 0.2, 2.0);
                    sfx(&mut kit.commands, Sfx::Quake);
                    let early = t < STOMPS[3] + 0.1;
                    shake(if early { 0.12 + 0.05 * t } else if t < touch { 0.18 } else { 0.06 });
                }
                if crossed(ROAR) || crossed(touch + 0.15) {
                    sfx(&mut kit.commands, Sfx::Volcano);
                    shake(0.3);
                }
                if (BOLT..touch).contains(&t) && (was * 7.0) as i32 != (t * 7.0) as i32 {
                    fx::dust(&mut kit, sample(from, &m, t).at, false);
                }
            }
            Style::Drag => {
                let s = sample(from, &m, t);
                let floor = road(from, &m, rolled(&m, t));
                for (i, k) in THUDS.iter().enumerate() {
                    if crossed(SLIP + rolling(&m) * k) {
                        // Cada golpe levanta menos polvo que el anterior.
                        let hard = 1.0 - 0.14 * i as f32;
                        fx::dust(&mut kit, floor, true);
                        fx::burst(&mut kit, floor + Vec3::Y * 0.1, puff.clone(), earth, 9 - i, 0.15 * hard, 2.4 * hard);
                        sfx(&mut kit.commands, if i == 0 { Sfx::Bonk } else { Sfx::Hop });
                        shake(0.17 * hard);
                    }
                }
                if (SLIP + 0.15..touch - 0.1).contains(&t) && (was * 15.0) as i32 != (t * 15.0) as i32 {
                    fx::dust(&mut kit, floor, false);
                }
                if crossed(touch + DOWN + RISE * 0.7) {
                    // Se sacude el polvo.
                    fx::burst(&mut kit, s.at + Vec3::Y * WAIST, puff, earth, 6, 0.12, 1.4);
                }
            }
            _ => {
                // El suelo cede por el centro y se va tragando la casilla.
                let k = if t < CUT { springy(ramp(0.12, OPEN, t)) } else { 0.0 };
                *root = Transform::from_translation(start + Vec3::Y * 0.02).with_scale(Vec3::new(k.max(1e-3), 1.0, k.max(1e-3)));
                let stone = kit.cached("cascote", models::chunk);
                if crossed(0.12) && !off_the_bridge(from) {
                    fx::burst(&mut kit, start + Vec3::Y * 0.15, stone.clone(), Color::WHITE, 10, 0.5, 3.0);
                    fx::burst(&mut kit, start + Vec3::Y * 0.15, puff.clone(), hex(0x8a4fd0), 14, 0.2, 2.4);
                    sfx(&mut kit.commands, Sfx::Crumble);
                    shake(0.22);
                }
                if crossed(DROP) {
                    sfx(&mut kit.commands, Sfx::Whoosh);
                }
                if crossed(CUT + 0.04) {
                    // Primero llegan los cascotes; detrás, quien los ha tirado.
                    fx::burst(&mut kit, dest + Vec3::Y * 6.5, stone.clone(), Color::WHITE, 12, 0.5, 1.2);
                    fx::burst(&mut kit, dest + Vec3::Y * 6.5, puff.clone(), earth, 10, 0.18, 1.0);
                }
                if crossed(touch) {
                    fx::burst(&mut kit, dest + Vec3::Y * 0.1, puff, earth, 18, 0.2, 3.0);
                    sfx(&mut kit.commands, Sfx::Quake);
                    shake(0.32);
                }
            }
        }
    }
}

// ---------------------------------------------------------------- Los tótems

/// Pieza de uno de los dos tótems, que siempre están en su sitio.
#[derive(Component, Clone, Copy)]
pub struct Limb {
    pub good: bool,
    pub part: Part,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Part {
    Body,
    /// Del hombro al codo, y del codo a la mano; el signo es el lado.
    Upper(f32),
    Fore(f32),
    Hand(f32),
}

/// Largo de cada tramo del brazo, y lo que mide el cuerpo respecto a su molde.
const ARM: f32 = 1.2;
const BULK: f32 = 1.25;

/// Cuerpo y manos del tótem en un momento de su lanzamiento, o en reposo.
struct Idol {
    base: Vec3,
    turn: Quat,
    lean: f32,
    /// Sitio de cada mano y su lado: primero la derecha de quien lo mira.
    hands: [Vec3; 2],
    side: Vec3,
    /// Cuánto tienen de estar agarrando, de 0 a 1.
    held: f32,
}

fn idol(good: bool, act: Option<(Place, &Move, f32)>) -> Idol {
    let (base, out) = idol_spot(good);
    let face = turned(out);
    let side = face * Vec3::X;
    let rest = [1.0, -1.0].map(|s| base + side * s * 1.1 + out * 0.35 + Vec3::Y * 0.55);
    let Some((from, m, t)) = act else { return Idol { base, turn: face, lean: 0.0, hands: rest, side, held: 0.0 } };
    let back = 1.0 - smooth(THROW + 0.5, THROW + 1.5, t);
    let fwd = course(from, m, 0.0);
    // Se gira hacia donde va a lanzar mientras levanta.
    let turn = face.slerp(turned(fwd), smooth(GRAB, LIFT, t) * back);
    let side = turn * Vec3::X;
    let hold = grip(from, m, t.min(THROW));
    // Las manos se abren a los lados y se cierran sobre él; al soltar, siguen el gesto.
    let wide = 0.5 + 0.72 * (1.0 - smooth(WAKE + 0.35, GRAB, t)) + 0.5 * smooth(THROW, THROW + 0.18, t);
    let follow = (fwd * 0.5 - Vec3::Y * 0.7) * smooth(THROW, THROW + 0.4, t);
    let k = smooth(0.15, WAKE + 0.4, t) * back;
    let hands = [0, 1].map(|i| rest[i].lerp(hold + follow + side * [wide, -wide][i], k));
    let swing = smooth(GRAB, WIND_UP, t) * -0.3 * (1.0 - ramp(WIND_UP, THROW, t)) + 0.32 * ramp(WIND_UP, THROW, t) * back;
    let wake = 0.05 * (t * 38.0).sin() * (1.0 - smooth(0.4, WAKE, t));
    // Se inclina a por él y se echa atrás para lanzar.
    let bow = 0.2 * smooth(WAKE, GRAB, t) * (1.0 - smooth(GRAB, LIFT, t));
    Idol { base, turn, lean: swing + bow + wake, hands, side, held: k }
}

pub fn idols(acts: Query<&Act>, mut limbs: Query<(&Limb, &mut Transform)>) {
    let act = acts.iter().find(|a| a.plan.m.style == Style::Toss);
    for (l, mut t) in &mut limbs {
        let now = act.filter(|a| backwards(a.plan.from, &a.plan.m) != l.good).map(|a| (a.plan.from, &a.plan.m, a.t));
        t.set_if_neq(pose(l, now));
    }
}

fn pose(l: &Limb, act: Option<(Place, &Move, f32)>) -> Transform {
    let i = idol(l.good, act);
    let body = i.turn * Quat::from_rotation_x(i.lean);
    let (Part::Upper(s) | Part::Fore(s) | Part::Hand(s)) = l.part else {
        return Transform::from_translation(i.base).with_rotation(body).with_scale(Vec3::splat(BULK));
    };
    let shoulder = i.base + body * Vec3::new(s * 0.46, 1.32, 0.0) * BULK;
    let hand = i.hands[usize::from(s < 0.0)];
    if let Part::Hand(_) = l.part {
        // La palma mira a la otra mano; los dedos, hacia donde apunta el brazo.
        let reach = (hand - shoulder).normalize_or(Vec3::Z);
        let x = i.side * s;
        let z = (reach - x * reach.dot(x)).normalize_or(i.turn * Vec3::Z);
        let grab = Quat::from_mat3(&Mat3::from_cols(x, z.cross(x), z));
        let rest = i.turn * if s > 0.0 { Quat::IDENTITY } else { Quat::from_rotation_z(PI) };
        return Transform::from_translation(hand).with_rotation(rest.slerp(grab, i.held));
    }
    // Codo hacia fuera y algo hacia atrás; si no llega, los tramos se estiran.
    let line = hand - shoulder;
    let half = line.length() / 2.0;
    let bend = (ARM * ARM - half * half).max(0.0).sqrt();
    let away = i.side * s - Vec3::Y * 0.35 - i.turn * Vec3::Z * 0.4;
    let along = line.normalize_or(Vec3::Y);
    let elbow = shoulder + line / 2.0 + (away - along * away.dot(along)).normalize_or(Vec3::Y) * bend;
    let (a, b) = if matches!(l.part, Part::Upper(_)) { (shoulder, elbow) } else { (elbow, hand) };
    let d = b - a;
    Transform::from_translation(a).with_rotation(Quat::from_rotation_arc(Vec3::Y, d.normalize_or(Vec3::Y))).with_scale(Vec3::new(1.0, d.length(), 1.0))
}

/// Monta los dos tótems con sus brazos.
pub fn spawn_idols(kit: &mut Kit, kids: &mut Vec<Entity>) {
    let toy = kit.mats.toy.clone();
    for good in [true, false] {
        for part in [Part::Body, Part::Upper(1.0), Part::Upper(-1.0), Part::Fore(1.0), Part::Fore(-1.0), Part::Hand(1.0), Part::Hand(-1.0)] {
            let kind = usize::from(good);
            let mesh = match part {
                Part::Body => kit.cached_kind("totem", kind, || models::idol(good)),
                Part::Hand(_) => kit.cached_kind("mano de totem", kind, || models::idol_hand(good)),
                _ => kit.cached_kind("brazo de totem", kind, || models::idol_arm(good)),
            };
            let limb = Limb { good, part };
            kids.push(kit.commands.spawn((Mesh3d(mesh), MeshMaterial3d(toy.clone()), pose(&limb, None), limb)).id());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::rules::{Tile, UNDER_LEN, tile};

    /// Todas las acrobacias que pueden salir en la isla.
    fn all() -> Vec<(Place, Move)> {
        use Place::Isle;
        let go = |from: usize, to: usize, style| {
            let path = if to > from { (from + 1..=to).map(Isle).collect() } else { (to..from).rev().map(Isle).collect() };
            (Isle(from), Move { who: 0, path, style })
        };
        let mut v = Vec::new();
        for n in 1..GOAL {
            match tile(Isle(n)) {
                Tile::Plus(k) => v.push(go(n, n + k as usize, Style::Launch)),
                Tile::Versus => v.extend([go(n, n + 6, Style::Launch), go(n, n - 3, Style::Drag)]),
                Tile::Duel => v.push(go(n, n + 5, Style::Launch)),
                Tile::Rocket => v.extend((16..=18).map(|k| go(n, n + k, Style::Toss))),
                Tile::Totem => v.extend((16..=18).map(|k| go(n, n - k, Style::Toss))),
                Tile::Dino => v.extend((4..=9).map(|k| go(n, n - k, Style::Flee)).chain([go(n, n + 10, Style::Soar)])),
                Tile::Skull | Tile::Cliff => v.push((Isle(n), Move { who: 0, path: vec![Place::Under(1)], style: Style::Fall })),
                _ => {}
            }
            // Con el volcán encendido, casi cualquiera puede ser un «-4».
            if n > 4 && tile(Isle(n)) != Tile::Cliff {
                v.push(go(n, n - 4, Style::Drag));
            }
        }
        // Un premio en un duelo pilla a su ganador en la gruta.
        v.push((Place::Under(8), Move { who: 0, path: [9, UNDER_LEN].map(Place::Under).into_iter().chain([44, 45, 46].map(Isle)).collect(), style: Style::Launch }));
        v
    }

    const DT: f32 = 1.0 / 60.0;

    fn frames(from: Place, m: &Move) -> impl Iterator<Item = f32> {
        let n = (duration(from, m) / DT) as usize;
        (0..n).map(|i| i as f32 * DT)
    }

    /// Cambio de plano: el único corte que hay, al caer al Inframundo.
    fn cut(m: &Move, t: f32) -> bool {
        m.style == Style::Fall && t < CUT && t + DT >= CUT
    }

    #[test]
    fn pawns_never_jump_and_end_standing_on_their_tile() {
        for (from, m) in all() {
            let tag = format!("{from:?} {:?} {}", m.style, m.path.len());
            for t in frames(from, &m) {
                let (a, b) = (sample(from, &m, t), sample(from, &m, t + DT));
                assert!(a.at.is_finite() && a.flip.is_finite() && a.stretch > 0.6 && a.scale == 1.0, "{tag} en {t}");
                assert!(cut(&m, t) || a.at.distance(b.at) < 0.75, "{tag} salta en {t}: {}", a.at.distance(b.at));
                assert!(a.at.y > point(from).y.min(point(*m.path.last().unwrap()).y) - 12.0, "{tag} en {t}");
            }
            let s = sample(from, &m, duration(from, &m));
            assert!(s.at.distance(point(*m.path.last().unwrap())) < 0.02 && s.flip.abs() < 0.01 && (s.stretch - 1.0).abs() < 0.03, "{tag}: acaba en {:?}, girado {}", s.at, s.flip);
            assert!((2.0..8.5).contains(&duration(from, &m)), "{tag}: {}", duration(from, &m));
        }
    }

    /// La cámara va suave, no se entierra y no pierde de vista a quien vuela.
    #[test]
    fn camera_follows_smoothly_and_never_loses_the_pawn() {
        let mut bad = Vec::new();
        for (from, m) in all() {
            let tag = format!("{from:?} {:?} {}", m.style, m.path.len());
            let plan = Plan::new(from, &m);
            let (mut lost, mut total, mut fast, mut spin, mut low) = (0, 0, 0f32, 0f32, f32::MAX);
            for t in frames(from, &m) {
                let ((eye, look), (next, onto)) = (plan.shot(t), plan.shot(t + DT));
                if !cut(&m, t) {
                    fast = fast.max(eye.distance(next).max(look.distance(onto)) / DT);
                    spin = spin.max((look - eye).angle_between(onto - next) / DT);
                }
                low = low.min(eye.y - terrain::height(eye.xz()));
                // Entre que se lo traga la tierra y llega abajo no hay a quién ver.
                if m.style == Style::Fall && (DROP + 0.25..RAIN + 0.35).contains(&t) {
                    continue;
                }
                let p = sample(from, &m, t).at + Vec3::Y * 0.8;
                let q = crate::board::onscreen(eye, look, p);
                total += 1;
                if q.x.abs() > 0.92 || q.y.abs() > 0.92 || !terrain::visible(eye, p + Vec3::Y * 0.3) {
                    lost += 1;
                }
            }
            // Un tótem o un vuelo desde la gruta cruzan media isla.
            let limit = if m.style == Style::Toss || from_below(from, &m) { 34.0 } else { 22.0 };
            if lost * 14 > total || fast > limit || spin > 1.25 || low < 1.0 {
                bad.push(format!("{tag}: perdida {lost}/{total}, {fast:.1} m/s, {spin:.2} rad/s, a {low:.1} del suelo"));
            }
        }
        assert!(bad.is_empty(), "{} malas:\n{}", bad.len(), bad.join("\n"));
    }

    /// Al pterodáctilo se le ve venir, y el T-Rex persigue sin llegar a pisar a nadie.
    #[test]
    fn beasts_are_seen_and_never_reach_their_prey() {
        for (from, m) in all() {
            let plan = Plan::new(from, &m);
            if m.style == Style::Soar {
                let seen = (0..20).filter(|i| { let t = 1.0 + *i as f32 * 0.1; plan.sees(t, bird(&plan, t).0) }).count();
                assert!(seen >= 16, "{from:?}: solo se ve {seen} de 20, desde {}", plan.entry);
                assert!(plan.entry.distance(point(from)) > 35.0);
            }
            if m.style == Style::Flee {
                for t in frames(from, &m) {
                    let (at, ..) = beast(from, &m, t);
                    let gap = at.with_y(0.0).distance(sample(from, &m, t).at.with_y(0.0));
                    assert!(gap > 2.3, "{from:?} {}: a {gap} en {t}", m.path.len());
                    let (next, ..) = beast(from, &m, t + DT);
                    assert!(at.distance(next) < 0.4, "{from:?}: salta en {t}");
                }
            }
        }
    }
}
