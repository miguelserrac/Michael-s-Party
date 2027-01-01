//! Salto de esquí: rampa en paralelo, despegue en el borde y a volar.

use super::decor::*;
use super::shared::*;
use super::table::*;
use super::*;
use crate::avatar::{Anim, AvatarAnim};
use super::penguin_sled::snowy_pine;
use crate::booth::dressed;
use crate::network::Pad;
use crate::textures::Tex;

/// Metros de rampa y a cuántos del borde ya se puede saltar.
const RAMP: f32 = 110.0;
const ZONE: f32 = 22.0;
/// Unidades de escena por metro.
const M: f32 = 0.36;
const LANE: f32 = 1.35;
/// Altura de la rampa en la salida y en el borde.
const TOP: f32 = 17.0;
const LIP: f32 = 3.0;

/// Altura de la rampa a `d` metros de la salida: empinada y casi llana al final.
fn ramp(d: f32) -> f32 {
    let k = (d / RAMP).clamp(0.0, 1.0);
    LIP + (TOP - LIP) * (1.0 - k).powf(1.55)
}

/// Altura de la ladera a `m` metros del borde.
fn hill(m: f32) -> f32 {
    let k = (m / 175.0).clamp(0.0, 1.0);
    -0.6 - 15.0 * k * k * (3.0 - 2.0 * k)
}

fn x_of(d: f32) -> f32 {
    (d - RAMP) * M
}

/// Metros de vuelo según la velocidad de despegue y lo que faltaba para el borde.
fn flight(speed: f32, gap: Option<f32>) -> f32 {
    let base = 22.0 + 2.5 * (speed - 10.0).max(0.0);
    match gap {
        // Clavarlo suma casi la mitad del salto.
        Some(g) => base + 58.0 * (1.0 - g / ZONE).clamp(0.0, 1.0).powf(1.6),
        // Sin saltar: te caes del borde.
        None => base * 0.55,
    }
}

#[derive(Clone, Debug, Default)]
struct Skier {
    /// Metros recorridos en la rampa.
    d: f32,
    speed: f32,
    lean: f32,
    sway: f32,
    /// Lo que faltaba para el borde al saltar.
    gap: Option<f32>,
    /// Vuelo: metros, duración y segundos en el aire.
    jump: Option<(f32, f32, f32)>,
    landed: bool,
}

impl Skier {
    /// Baja un instante. `tilt` es la corrección del jugador, de -1 a 1.
    fn slide(&mut self, tilt: f32, gust: f32, dt: f32) {
        self.sway += (self.lean * 2.6 + gust + tilt * 5.2 - self.sway * 1.6) * dt;
        self.lean = (self.lean + self.sway * dt).clamp(-1.0, 1.0);
        if self.lean.abs() >= 1.0 {
            self.sway *= -0.2;
        }
        // Recto se corre mucho más.
        let pull = 9.5 * (1.0 - 0.72 * self.lean.abs());
        self.speed = (self.speed + (pull - self.speed * 0.22) * dt).max(5.0);
        self.d += self.speed * dt;
    }

    fn take_off(&mut self) {
        let m = flight(self.speed, self.gap);
        self.jump = Some((m, 1.5 + m / 52.0, 0.0));
    }
}

/// Racha de lado a lado, distinta para cada uno.
fn gust(i: usize, t: f32) -> f32 {
    1.5 * (t * 1.3 + i as f32 * 1.9).sin() + 1.0 * (t * 2.9 + i as f32).cos()
}

#[derive(Resource)]
struct Slope {
    all: Vec<Skier>,
    /// A cuántos metros del borde salta cada CPU y cuánto tarda en corregirse.
    plan: Vec<(f32, f32)>,
    cam: f32,
    ended: Option<f32>,
}

pub fn plugin(app: &mut App) {
    install(app, MinigameId::SkiJump, setup, play);
}

fn scenery(kit: &mut Kit, n: usize) -> Vec<Entity> {
    let half = n as f32 * LANE / 2.0 + 0.6;
    let set = kit.scenery("ski_jump", n, || {
        let mut g = Geo::new();
        // Rampa de nieve con surcos, en un andamio de madera.
        g.tex(Tex::Snow).surface(70, 6, false, |u, v| {
            let d = u * RAMP;
            Vec3::new(x_of(d), ramp(d), half - v * 2.0 * half)
        }, |p, _| if ((p.z + 50.0 * LANE) / LANE * 2.0).fract() < 0.5 { hex(0xf7fcff) } else { hex(0xe3f0fb) });
        for z in row(n, LANE) {
            for s in [-0.16f32, 0.16] {
                g.tex(Tex::Ice).tube(&(0..=30).map(|k| { let d = k as f32 / 30.0 * RAMP; Vec3::new(x_of(d), ramp(d) + 0.005, z + s) }).collect::<Vec<_>>(), 0.035, hex(0xa9d4f0));
            }
        }
        for s in [-1.0f32, 1.0] {
            let side = |lift: f32| (0..=30).map(|k| { let d = k as f32 / 30.0 * RAMP; Vec3::new(x_of(d), ramp(d) + lift, s * (half + 0.08)) }).collect::<Vec<_>>();
            g.tex(Tex::Wood).tube(&side(0.12), 0.12, hex(0xe0524c));
            g.tube(&side(-0.3), 0.16, WALNUT);
            g.tube(&side(0.62), 0.05, Color::WHITE);
            for k in 0..=14 {
                let d = k as f32 / 14.0 * RAMP;
                let top = Vec3::new(x_of(d), ramp(d), s * (half + 0.08));
                g.tex(Tex::Wood).capsule(Vec3::new(top.x, hill(0.0) - 3.0, top.z), top, 0.13, 0.11, WALNUT);
                g.capsule(top, top + Vec3::Y * 0.62, 0.05, 0.05, Color::WHITE);
                if k % 2 == 0 {
                    g.append(&flag(PLAYER_COLORS[(k / 2) % 8], 1.9), put(top.x, top.y, top.z + s * 0.1, 0.0, 1.0));
                }
            }
        }
        // El borde: franja roja y zona de despegue en verde.
        for (a, b, c) in [(RAMP - ZONE, RAMP - 6.0, hex(0xbdf0c8)), (RAMP - 6.0, RAMP - 1.5, hex(0x5fd47c)), (RAMP - 1.5, RAMP, hex(0xff4f4a))] {
            g.tex(Tex::Snow).surface(8, 2, false, |u, v| { let d = a + (b - a) * u; Vec3::new(x_of(d), ramp(d) + 0.012, half - 0.05 - v * (2.0 * half - 0.1)) }, |_, _| c);
        }
        // Caseta de salida.
        g.append(&house(half * 1.3, 2.6, hex(0xffb35a), 3), put(x_of(0.0) - 2.6, TOP - 0.1, 0.0, std::f32::consts::FRAC_PI_2, 1.0));
        // Ladera de aterrizaje, con marcas cada 10 metros.
        let wide = half + 3.0;
        g.tex(Tex::Snow).surface(80, 24, false, |u, v| {
            let (m, z) = (-90.0 + u * 330.0, wide + 14.0 - v * (2.0 * wide + 50.0));
            let bank = ((z.abs() - wide) / 9.0).clamp(0.0, 1.6);
            let up = if z < 0.0 { 3.4 } else { 0.5 };
            Vec3::new(m * M, hill(m) + bank * bank * up + 0.3 * bank * (m * 0.12 + z * 0.5).sin() - if m < 0.0 { 2.4 * (-m / 60.0).min(1.0) } else { 0.0 }, z)
        }, |_, _| Color::WHITE);
        for m in (20..=170).step_by(10) {
            let (x, y) = (m as f32 * M, hill(m as f32) + 0.02);
            let main = m % 50 == 0;
            let c = if main { hex(0xff5a4a) } else if m % 20 == 0 { hex(0x4aa8f0) } else { hex(0xaacbe6) };
            g.tex(Tex::Snow).block_q(Vec3::new(x, y, 0.0), Quat::from_rotation_z(((hill(m as f32 + 2.0) - hill(m as f32 - 2.0)) / (4.0 * M)).atan()), Vec3::new(if main { 0.16 } else { 0.08 }, 0.02, wide), c);
            for s in [-1.0f32, 1.0] {
                g.tex(Tex::Wood).capsule(Vec3::new(x, y, s * wide), Vec3::new(x, y + 1.0, s * wide), 0.05, 0.05, CREAM);
                g.tex(Tex::Cloth).prism(&[Vec2::ZERO, Vec2::new(0.0, -0.42), Vec2::new(0.62, -0.21)], 0.03, xyz(x, y + 1.0, s * wide), c);
            }
        }
        // Gradas con público y pinos nevados por toda la ladera.
        for m in [48.0f32, 74.0, 100.0, 126.0] {
            g.append(&stand(7.0, 3, m as usize), put(m * M, hill(m) + 0.4, -wide - 1.4, 0.0, 1.0));
        }
        for k in 0..60usize {
            let m = -85.0 + 310.0 * dice(k + 11);
            let z = -wide - 7.0 - 24.0 * dice(k + 90);
            let bank = ((z.abs() - wide) / 9.0).clamp(0.0, 1.6);
            g.append(&snowy_pine(k), put(m * M, hill(m) + bank * bank * 3.4 - 0.5, z, k as f32, 1.4 + 1.1 * dice(k + 5)));
            if k % 5 == 0 {
                g.append(&snowy_pine(k + 3), put(m * M, hill(m) + 0.3, wide + 6.0 + 3.0 * dice(k), k as f32, 1.0));
            }
        }
        // Público junto al trampolín, arco de meta en la zona de despegue y pueblo iluminado.
        for (m, k) in [(-62.0f32, 0usize), (-34.0, 1), (-6.0, 2), (22.0, 3)] {
            g.append(&stand(7.5, 4, 300 + k * 40), put(m * M, hill(m) + 0.3, -wide - 3.4, 0.0, 1.0));
        }
        g.append(&finish_arch(half * 2.0 + 0.9, 3.4), put(x_of(RAMP - ZONE), ramp(RAMP - ZONE) - 0.1, 0.0, std::f32::consts::FRAC_PI_2, 1.0));
        for k in 0..9usize {
            let m = 40.0 + 22.0 * k as f32;
            let z = -wide - 14.0 - 6.0 * dice(k + 70);
            let bank = ((z.abs() - wide) / 9.0).clamp(0.0, 1.6);
            let (w, h) = (3.0 + dice(k), 2.2);
            let y = hill(m) + bank * bank * 3.4 - 0.2;
            g.append(&house(w, h, [hex(0xd98a5a), hex(0xb8604a), hex(0xe0b070)][k % 3], k + 20), xyz(m * M, y, z));
            g.tex(Tex::Snow).ellipsoid(Vec3::new(m * M, y + h + 1.15, z), Vec3::new(w * 0.36, 0.28, 0.9), Color::WHITE);
        }
        for s in [-1.0f32, 1.0] {
            let edge = |d: f32| Vec3::new(x_of(d), ramp(d) + 0.95, s * (half + 0.08));
            for k in 0..6 {
                string_lights(&mut g, edge(k as f32 * RAMP / 6.0), edge((k + 1) as f32 * RAMP / 6.0), 0.18);
            }
        }
        // Montañas.
        for k in 0..14usize {
            let x = -70.0 + k as f32 * 15.0;
            let (h, r) = (22.0 + 20.0 * dice(k + 5), 17.0 + 9.0 * dice(k + 6));
            let mut m = Geo::new();
            m.tex(Tex::Snow).surface(22, 9, true, |u, v| {
                let a = -u * std::f32::consts::TAU;
                let rr = (1.0 - v) * (1.0 + 0.2 * (a * 3.0 + k as f32).sin() + 0.12 * (a * 7.0).cos());
                Vec3::new(a.cos() * rr, v.powf(1.15), a.sin() * rr)
            }, |p, nn| if nn.y > 0.35 || p.y > 0.6 { Color::WHITE } else { hex(0x8fb3d6) });
            g.append(&m, Transform::from_xyz(x, -14.0, -70.0 - 16.0 * dice(k)).with_scale(Vec3::new(r, h, r)));
        }
        g
    });
    let mut kids = vec![set];
    kids.extend(flurry(kit, 90, Color::WHITE, Vec3::new(50.0, 24.0, 12.0), 1.1, 0.06));
    kids.extend(crate::sky::spawn(kit, hex(0xd8ecff), hex(0x3f88e4)));
    let z = kit.toy(blimp(hex(0xff8a5a)), xyz(6.0, 9.0, -20.0).with_scale(Vec3::splat(1.5)));
    kit.commands.entity(z).insert(Cross { velocity: Vec3::X * 1.1, limit: 40.0 });
    kids.push(z);
    kids
}

/// Dos esquís y sus botas, bajo los pies.
fn skis(c: Color) -> Geo {
    let mut g = Geo::new();
    for x in [-0.14f32, 0.14] {
        g.tex(Tex::Wood).tube(&[Vec3::new(x, 0.03, -0.75), Vec3::new(x, 0.03, 0.75), Vec3::new(x, 0.1, 0.98), Vec3::new(x, 0.24, 1.12)], 0.055, c);
        g.tex(Tex::Plain).rounded_box(Vec3::new(x, 0.1, 0.0), Vec3::new(0.07, 0.05, 0.15), 0.03, COAL);
    }
    g
}

fn camera(x: f32, y: f32, n: usize) -> (Vec3, Vec3) {
    let k = n as f32 * 0.42;
    (Vec3::new(x + 5.0, y + 3.4 + k * 0.7, 10.5 + k * 1.7), Vec3::new(x + 1.6, y + 0.9, 0.0))
}

fn setup(mut kit: Kit, session: Res<Session>, lobby: Res<Lobby>, mut rig: ResMut<CameraRig>) {
    let root = scene_root(&mut kit);
    let n = session.len();
    let mut kids = scenery(&mut kit, n);
    for (i, z) in row(n, LANE).into_iter().enumerate() {
        let e = player(&mut kit, &session, i, put(x_of(0.0), TOP, z, std::f32::consts::FRAC_PI_2, 0.95), Anim::Slam);
        let s = kit.toy(skis(PLAYER_COLORS[i]), Transform::IDENTITY);
        kit.adopt(e, &[s]);
        name_over(&mut kit, e, i, &session, 2.2);
        kids.push(e);
    }
    kit.adopt(root, &kids);
    let (eye, look) = camera(x_of(0.0), TOP, n);
    premiere(&mut kit, &mut rig, &[(Vec3::new(9.0, 1.6, 7.0), Vec3::new(-3.0, 4.6, 0.0), 0.8), (Vec3::new(x_of(45.0), ramp(45.0) + 2.4, 9.0), Vec3::new(x_of(20.0), ramp(20.0), 0.0), 0.72)], (eye, look, 0.66));
    let level = lobby.difficulty;
    kit.commands.insert_resource(Slope {
        all: vec![Skier { speed: 5.0, ..default() }; n],
        plan: (0..n).map(|_| (gauss(by_level(level, [9.0, 5.0, 2.6]), by_level(level, [5.0, 3.0, 1.5])), by_level(level, [0.45, 0.75, 1.0]))).collect(),
        cam: 0.0,
        ended: None,
    });
}

fn play(mut kit: Kit, mut table: Table, mut s: ResMut<Slope>, mut actors: Query<(&Actor, &mut Transform, &mut AvatarAnim)>) {
    let s = &mut *s;
    let (n, t, dt) = (table.n(), table.t(), table.dt());
    let mut jumps: Vec<usize> = table.pressed();
    for i in 0..n {
        let bot = table.bot(i);
        let tilt = if bot { (-(s.all[i].lean * 1.5 + s.all[i].sway * 0.7) * s.plan[i].1).clamp(-1.0, 1.0) } else { table.tilt(i).x };
        let k = &mut s.all[i];
        if k.jump.is_none() {
            k.slide(tilt, gust(i, t), dt);
            if bot && RAMP - k.d <= s.plan[i].0 && RAMP - k.d > 0.0 && k.gap.is_none() {
                jumps.push(i);
            }
            if jumps.contains(&i) && k.gap.is_none() && (0.0..ZONE).contains(&(RAMP - k.d)) {
                k.gap = Some(RAMP - k.d);
            }
            if k.gap.is_some() || k.d >= RAMP {
                let text = match k.gap {
                    Some(g) if g < 2.5 => "¡Perfecto!",
                    Some(g) if g < 8.0 => "¡Buen salto!",
                    Some(_) => "¡Muy pronto!",
                    None => "¡Se te pasó!",
                };
                k.take_off();
                pop_text(&mut kit, Vec3::new(x_of(k.d), ramp(k.d) + 2.6, row(n, LANE)[i]), text, 34.0, accent(i), 1.2);
                sfx(&mut kit.commands, Sfx::Whoosh);
                jolt(&mut kit, i);
            }
        }
    }
    let zs = row(n, LANE);
    for (a, mut at, mut anim) in &mut actors {
        let i = a.0;
        let k = &mut s.all[i];
        if let Some((m, secs, air)) = &mut k.jump {
            *air += dt;
            let q = (*air / *secs).clamp(0.0, 1.0);
            let from = k.gap.map_or(RAMP, |g| RAMP - g);
            let x0 = x_of(from);
            let x = x0 + (*m * M - x0) * q;
            let ground = hill(x / M);
            let y = ramp(from).lerp(hill(*m), q * q) + 0.12 * *m * M * 4.0 * q * (1.0 - q) * 0.55;
            at.translation = Vec3::new(x, y.max(ground), zs[i]);
            // En el aire se echa hacia delante, como los buenos.
            at.rotation = Quat::from_rotation_y(std::f32::consts::FRAC_PI_2) * Quat::from_rotation_x(if q < 1.0 { 0.75 * (q * 5.0).min(1.0) * (1.0 - q * q * 0.7) } else { 0.1 });
            anim.play(if q < 1.0 { Anim::Hang } else if *m > 90.0 { Anim::Party } else { Anim::Cheer });
            if q >= 1.0 && !k.landed {
                k.landed = true;
                burst(&mut kit, at.translation, Color::WHITE, 22, 0.17, 4.0);
                sfx(&mut kit.commands, Sfx::Skid);
                jolt(&mut kit, i);
                pop_text(&mut kit, at.translation + Vec3::Y * 2.5, &format!("{} m", decimal(*m, 1)), 42.0, accent(i), 2.6);
            }
        } else {
            let y = ramp(k.d);
            let pitch = ((ramp(k.d - 1.0) - ramp((k.d + 1.0).min(RAMP))) / (2.0 * M)).atan();
            at.translation = Vec3::new(x_of(k.d), y, zs[i]);
            at.rotation = Quat::from_rotation_y(std::f32::consts::FRAC_PI_2) * Quat::from_rotation_x(pitch) * Quat::from_rotation_z(-k.lean * 0.6);
            anim.play(if k.lean.abs() > 0.65 { Anim::Slip } else { Anim::Slam });
            if (t * 9.0 + i as f32) as i32 % 3 == 0 && (t * 60.0) as i32 % 4 == 0 {
                burst(&mut kit, at.translation, Color::WHITE, 2, 0.08, 1.1);
            }
        }
    }
    // La cámara sigue la bajada y, después, al que vuela más lejos.
    let lead = |k: &Skier| k.jump.map_or(k.d, |(m, secs, air)| RAMP + m * (air / secs).min(1.0));
    let far = s.all.iter().map(lead).fold(0.0, f32::max);
    s.cam += (far - s.cam) * (1.0 - (-4.0 * dt).exp());
    let y = if s.cam < RAMP { ramp(s.cam) } else { hill(s.cam - RAMP).max(LIP - 16.0) + 2.0 };
    let (eye, look) = camera(x_of(s.cam), y, n);
    if s.ended.is_some() {
        // Al final, de cerca con quien ha volado más.
        let best = (0..n).max_by(|a, b| lead(&s.all[*a]).total_cmp(&lead(&s.all[*b]))).unwrap_or(0);
        let x = (lead(&s.all[best]) - RAMP) * M;
        gather(&mut table.rig, &[Vec3::new(x, hill(x / M), zs[best])], Vec3::new(0.75, 0.3, 1.0), 6.4);
    } else {
        table.rig.speed = 5.0;
        table.rig.aim(eye, look, 0.66);
    }

    let left = RAMP - s.all.iter().map(|k| k.d).fold(0.0, f32::max);
    table.clock(if left > ZONE { "¡Mantén el equilibrio!" } else if left > 0.0 { "¡Prepara el salto!" } else { "¡A volar!" });
    for i in 0..n {
        let k = &s.all[i];
        let label = MinigameId::SkiJump.info().button;
        let (score, text) = match k.jump {
            Some((m, ..)) if k.landed => (format!("{} m", decimal(m, 1)), "¡Aterrizaje!"),
            Some((m, secs, air)) => (format!("{} m", decimal(m * (air / secs).min(1.0), 0)), "¡Estás volando!"),
            None => (format!("{} km/h", (k.speed * 3.6) as i32), if RAMP - k.d < ZONE { "¡Salta lo más cerca del borde que puedas!" } else { "Endereza: recto se corre más" }),
        };
        table.score(i, score);
        table.pad(i, text, k.jump.is_none(), Pad::Flick { label: label.into(), balance: true });
    }
    if s.ended.is_none() && s.all.iter().all(|k| k.landed) {
        s.ended = Some(t);
        let top = s.all.iter().map(|k| k.jump.map_or(0.0, |j| j.0)).fold(0.0, f32::max);
        hooray(&mut kit, Vec3::new(top * M, hill(top) + 2.0, 0.0));
    }
    if s.ended.is_some_and(|e| t > e + 2.2) {
        let m: Vec<f32> = s.all.iter().map(|k| (k.jump.map_or(0.0, |j| j.0) * 10.0).round() / 10.0).collect();
        (0..n).for_each(|i| table.record(i, m[i]));
        let place = places(&m.iter().map(|m| -m).collect::<Vec<_>>());
        table.run.finish((0..n).map(|i| Outcome { place: place[i], detail: format!("{} m", decimal(m[i], 1)) }).collect());
    }
}

pub fn miniature(kit: &mut Kit, kids: &mut Vec<Entity>) -> (Vec3, Vec3, f32, Color) {
    kids.extend(scenery(kit, 3));
    for (i, (x, y)) in [(3.4f32, 5.6f32), (0.6, 5.0), (-3.4, 0.0)].into_iter().enumerate() {
        let y = if i == 2 { ramp(RAMP + x / M) } else { y };
        let at = put(x, y, row(3, LANE)[i], std::f32::consts::FRAC_PI_2, 1.0) * Transform::from_rotation(Quat::from_rotation_x(if i == 2 { 0.15 } else { 0.7 }));
        let e = kit.avatar_playing(&dressed(i, [0, 5, 6][i]), at, if i == 2 { Anim::Slam } else { Anim::Hang }, i as f32);
        let s = kit.toy(skis(PLAYER_COLORS[i]), Transform::IDENTITY);
        kit.adopt(e, &[s]);
        kids.push(e);
    }
    (Vec3::new(8.6, 7.2, 9.0), Vec3::new(0.4, 4.0, 0.0), 0.62, hex(0x6ab4f0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_perfect_edge_flies_furthest() {
        let at = |g| flight(28.0, g);
        assert!(at(Some(0.5)) > at(Some(5.0)) && at(Some(5.0)) > at(Some(15.0)) && at(Some(15.0)) > at(None));
        assert!(flight(30.0, Some(1.0)) > flight(20.0, Some(1.0)), "más velocidad, más lejos");
        assert!((100.0..150.0).contains(&flight(30.0, Some(0.0))));
    }

    #[test]
    fn balance_gives_speed() {
        let ride = |skill: f32| {
            let mut k = Skier { speed: 5.0, ..default() };
            let mut t = 0.0;
            while k.d < RAMP && t < 40.0 {
                let fix = (-(k.lean * 1.5 + k.sway * 0.7) * skill).clamp(-1.0, 1.0);
                k.slide(fix, gust(1, t), 0.016);
                t += 0.016;
            }
            (k.speed, t)
        };
        let (good, bad) = (ride(1.0), ride(0.0));
        assert!(good.0 > bad.0 + 5.0, "{good:?} {bad:?}");
        assert!(bad.1 < 20.0, "hasta el peor llega abajo");
        // Rampa y ladera bajan sin escalones.
        assert!((1..110).all(|d| ramp(d as f32) <= ramp(d as f32 - 1.0)) && (1..170).all(|m| hill(m as f32) <= hill(m as f32 - 1.0)));
    }
}
