//! Teclas relámpago: se enciende un color; acertarlo avanza una baldosa y fallar hace
//! retroceder otra.

use super::decor::*;
use super::race::{Race, Tapper};
use super::table::*;
use super::*;
use crate::avatar::{Anim, AvatarAnim};
use crate::booth::dressed;
use crate::network::Pad;
use crate::textures::Tex;

const TILES: u32 = 25;
const TILE: f32 = 0.78;
const LANE: f32 = 1.25;

fn tile_x(k: f32) -> f32 {
    (k - TILES as f32 / 2.0) * TILE
}

/// Otro color al azar, distinto del que había.
fn another(lit: u8) -> u8 {
    (lit + rand::random_range(1..4u8)) % 4
}

/// Pulsa una tecla: `true` si era la encendida.
fn tap(race: &mut Race, lit: &mut u8, i: usize, key: u8) -> bool {
    let right = key == *lit;
    if right {
        race.hit(i);
    } else {
        race.miss(i);
    }
    *lit = another(*lit);
    right
}

#[derive(Resource)]
struct Arcade {
    race: Race,
    lit: Vec<u8>,
    bots: Vec<Tapper>,
    trip: Vec<f32>,
    hop: Vec<f32>,
    x: Vec<f32>,
}

#[derive(Component, Clone, Copy)]
enum Part {
    /// Farol de un color sobre un jugador.
    Orb(usize, u8),
    /// Baldosas ya pisadas.
    Trail(usize),
}

pub fn plugin(app: &mut App) {
    install(app, MinigameId::ColorFlash, setup, play);
}

/// Dónde empieza la grada.
fn back_of(deep: f32) -> f32 {
    -deep / 2.0 - 2.4
}

/// Máquina recreativa, de cara a +Z.
fn cabinet(c: Color) -> Geo {
    let mut m = Geo::new();
    m.tex(Tex::Wood).prism(&[Vec2::new(-0.5, 0.0), Vec2::new(0.55, 0.0), Vec2::new(0.55, 0.95), Vec2::new(0.2, 1.15), Vec2::new(0.1, 1.75), Vec2::new(0.45, 2.15), Vec2::new(-0.5, 2.15)], 0.95, put(0.0, 0.0, 0.0, -1.571, 1.0), c);
    m.tex(Tex::Lamp).block_q(Vec3::new(0.0, 1.42, 0.2), Quat::from_rotation_x(-0.17), Vec3::new(0.38, 0.27, 0.03), hex(0x5fe0ff));
    m.block(Vec3::new(0.0, 2.02, 0.43), Vec3::new(0.42, 0.12, 0.03), hex(0xffe14a));
    m.tex(Tex::Plain).ball(Vec3::new(-0.2, 1.17, 0.42), 0.07, hex(0xff4a5a)).ball(Vec3::new(0.18, 1.1, 0.46), 0.05, hex(0x35c065));
    m
}

/// Circuito de neón: carriles encendidos, arco de meta, público, pantallas y focos.
fn scenery(kit: &mut Kit, n: usize) -> Vec<Entity> {
    let deep = n as f32 * LANE;
    let back = back_of(deep);
    let set = kit.scenery("color_flash", n, || {
        let mut g = Geo::new();
        ground(&mut g, Tex::Concrete, -0.35, 60.0, hex(0x3b2f6e));
        // Rejilla luminosa del suelo.
        for k in 0..23 {
            let p = (k as f32 - 11.0) * 2.4;
            g.tex(Tex::Lamp).block(Vec3::new(p, -0.345, 0.0), Vec3::new(0.022, 0.01, 26.0), hex(0x6a3fd0));
            g.block(Vec3::new(0.0, -0.345, p), Vec3::new(30.0, 0.01, 0.022), hex(0x6a3fd0));
        }
        let half = TILES as f32 * TILE / 2.0;
        g.tex(Tex::Metal).rounded_box(Vec3::new(0.0, -0.17, 0.0), Vec3::new(half + 2.4, 0.15, deep / 2.0 + 0.35), 0.06, hex(0x4b4f78));
        for (i, z) in row(n, LANE).into_iter().enumerate() {
            for k in 0..TILES {
                let x = tile_x(k as f32 + 0.5);
                let c = mix(hex(0x5a5690), PLAYER_COLORS[i], if k % 2 == 0 { 0.16 } else { 0.3 });
                g.tex(Tex::Metal).block(Vec3::new(x, 0.0, z), Vec3::new(TILE / 2.0 - 0.025, 0.035, LANE / 2.0 - 0.09), c);
            }
            for s in [-1.0f32, 1.0] {
                g.tex(Tex::Lamp).block(Vec3::new(0.0, 0.02, z + s * (LANE / 2.0 - 0.045)), Vec3::new(half, 0.03, 0.02), PLAYER_COLORS[i]);
            }
            halo(&mut g, Vec3::new(tile_x(-1.0), 0.0, z), 0.45, i);
        }
        // Meta: suelo a cuadros y arco de neón.
        checkers(&mut g, Vec3::new(half + 0.5, 0.0, 0.0), 3, (deep / 0.33) as usize, 0.33);
        let arc = |r: f32| (0..=28).map(|k| { let a = k as f32 / 28.0 * std::f32::consts::PI; Vec3::new(half + 0.5, a.sin() * (2.4 + r), a.cos() * (deep / 2.0 + 0.45 + r)) }).collect::<Vec<_>>();
        g.tex(Tex::Metal).tube(&arc(0.18), 0.2, hex(0x3a3560));
        for (r, c) in [(0.0, hex(0xff4fa0)), (0.2, hex(0xffe14a)), (0.4, hex(0x3fd8ff))] {
            g.tex(Tex::Lamp).tube(&arc(r).into_iter().map(|p| p - Vec3::X * 0.17).collect::<Vec<_>>(), 0.055, c);
        }
        g.append(&star(0.5, hex(0xffe14a)), put(half + 0.3, 3.3, 0.0, -1.2, 1.0));
        // Frontal de la pista: flechas de luz que empujan hacia la meta.
        let front = deep / 2.0 + 0.36;
        for k in 0..26 {
            let x = -half - 1.2 + k as f32 * 0.88;
            let c = mix(hex(0x5fe0ff), hex(0xff4fa0), k as f32 / 25.0);
            for s in [-1.0f32, 1.0] {
                g.tex(Tex::Lamp).block_q(Vec3::new(x, -0.17 + s * 0.045, front), Quat::from_rotation_z(-s * 0.7), Vec3::new(0.085, 0.022, 0.02), c);
            }
        }
        // Vallas de neón delante, con máquinas recreativas a los lados.
        for s in [-1.0f32, 1.0] {
            for k in 0..4 {
                let at = Vec3::new(s * (13.6 + 0.2 * k as f32), -0.35, back_of(deep) + 5.0 + k as f32 * 1.9);
                g.append(&cabinet(four(k + (s > 0.0) as usize)), put(at.x, at.y, at.z, -s * 1.25, 1.2));
            }
        }
        front_row(&mut g, half + 3.0, -0.85, front + 2.7);
        // Filos de luz en cada peldaño de la grada.
        for r in 0..5 {
            g.tex(Tex::Lamp).block(Vec3::new(0.0, r as f32 * 0.62 + 0.5, back_of(deep) - 1.2 - r as f32 * 0.95 + 0.49), Vec3::new(13.2, 0.05, 0.02), mix(hex(0x5fd8ff), hex(0xff4fa0), r as f32 / 4.0));
        }
        // Público del fondo y panel de pantallas.
        g.append(&stand(26.0, 5, 40), xyz(0.0, 0.1, back - 1.2));
        g.tex(Tex::Lamp).block(Vec3::new(0.0, 0.05, back - 0.65), Vec3::new(13.0, 0.05, 0.03), hex(0xff4fa0));
        for k in 0..5usize {
            let x = (k as f32 - 2.0) * 5.4;
            g.tex(Tex::Metal).rounded_box(Vec3::new(x, 6.1, back - 6.3), Vec3::new(2.45, 1.5, 0.15), 0.12, hex(0x2b2750));
            g.tex(Tex::Lamp).block(Vec3::new(x, 6.1, back - 6.12), Vec3::new(2.25, 1.3, 0.04), hex(0x2a1f66));
            for j in 0..4 {
                let c = four(j + k);
                let p = Vec3::new(x + (j as f32 - 1.5) * 1.05, 6.1, back - 6.02);
                match k % 3 {
                    0 => { g.append(&star(0.42, c), Transform::from_translation(p)); }
                    1 => {
                        let h = 0.35 + 0.75 * dice(j + k * 5);
                        g.tex(Tex::Lamp).block(p + Vec3::Y * (h - 1.1), Vec3::new(0.36, h, 0.03), c);
                    }
                    _ => { g.tex(Tex::Lamp).ellipsoid_res(p, Vec3::new(0.4, 0.4, 0.05), c, 24, 9); }
                }
            }
        }
        // Pórtico de focos.
        g.tex(Tex::Metal);
        for y in [8.6, 9.1] {
            g.capsule(Vec3::new(-14.0, y, back - 2.0), Vec3::new(14.0, y, back - 2.0), 0.06, 0.06, hex(0x8c90b8));
        }
        for k in 0..28 {
            let x = -14.0 + k as f32;
            g.capsule(Vec3::new(x, 8.6, back - 2.0), Vec3::new(x + 0.5, 9.1, back - 2.0), 0.03, 0.03, hex(0x8c90b8));
        }
        for s in [-1.0f32, 1.0] {
            g.block(Vec3::new(s * 14.0, 4.4, back - 2.0), Vec3::new(0.22, 4.8, 0.22), hex(0x5b5f8c));
            // Columnas de altavoces y máquinas recreativas.
            for k in 0..3 {
                let at = Vec3::new(s * 12.6, 0.35 + k as f32 * 1.25, back + 0.5);
                g.tex(Tex::Wood).rounded_box(at, Vec3::new(0.65, 0.6, 0.5), 0.06, hex(0x37305c));
                g.tex(Tex::Velvet).ellipsoid_res(at + Vec3::Z * 0.48, Vec3::new(0.42, 0.42, 0.08), hex(0x1f1b38), 24, 9);
                g.tex(Tex::Lamp).torus_oriented(at + Vec3::Z * 0.52, Quat::from_rotation_x(1.571), 0.45, 0.025, four(k + 1));
            }
        }
        g
    });
    let mut kids = vec![set, crate::sky::dome(kit, hex(0x6d3fc0), hex(0x120c38))];
    // Focos móviles.
    let light = light_material(kit);
    for k in 0..8usize {
        let c = four(k);
        let at = Vec3::new((k as f32 - 3.5) * 3.5, 8.5, back - 1.8);
        let base = Quat::from_rotation_x(0.55 - 0.05 * k as f32);
        let e = kit.toy(spotlight(c), Transform::from_translation(at));
        let b = kit.geo(beam(darken(c, 0.45), 13.0, 1.7), &light, Transform::from_translation(at).with_rotation(base));
        kit.commands.entity(b).insert((NotShadowCaster, Sway { base, axis: Vec3::Z, amp: 0.42, speed: 0.9 + 0.1 * k as f32, phase: k as f32 * 1.3 }));
        kids.extend([e, b]);
    }
    // Bolas de espejos y ecualizadores que no paran.
    let ball = kit.cached("teclas: bola", mirror_ball);
    let toy = kit.mats.toy.clone();
    for x in [-6.4f32, 6.4] {
        let e = kit.commands.spawn((Mesh3d(ball.clone()), MeshMaterial3d(toy.clone()), xyz(x, 6.6, back + 0.4).with_scale(Vec3::splat(0.85)), Spin(Vec3::Y * 0.7))).id();
        kids.push(e);
    }
    for k in 0..26usize {
        let mut b = Geo::new();
        b.tex(Tex::Lamp).block(Vec3::ZERO, Vec3::new(0.3, 0.7, 0.05), four(k / 2));
        let at = Vec3::new((k as f32 - 12.5) * 1.02, -0.55, back - 0.45);
        let e = kit.toy(b, Transform::from_translation(at));
        kit.commands.entity(e).insert((NotShadowCaster, Bob { base: at, amp: 0.34, speed: 5.0 + 3.0 * dice(k), phase: 6.0 * dice(k + 30) }));
        kids.push(e);
    }
    for (x, c) in [(-8.0, hex(0xff5fb0)), (0.0, hex(0x7f9bff)), (8.0, hex(0x5fe0ff))] {
        kids.push(lamp(kit, Vec3::new(x, 4.6, back + 0.6), c, 900_000.0, 16.0));
    }
    kids
}

/// Faroles de los cuatro colores; cada uno con su forma, para no depender del color.
fn orb(k: usize) -> Geo {
    let c = four(k);
    let mut g = Geo::new();
    g.tex(Tex::Lamp);
    match k {
        0 => g.prism(&heart_outline(0.4), 0.16, Transform::IDENTITY, c),
        1 => g.sphere(Vec3::ZERO, 0.3, c),
        2 => g.prism(&[Vec2::new(-0.34, -0.26), Vec2::new(0.34, -0.26), Vec2::new(0.0, 0.36)], 0.18, Transform::IDENTITY, c),
        _ => g.prism(&star_outline(5, 0.4, 0.19), 0.16, Transform::IDENTITY, c),
    };
    g
}

/// Tira de luz de un metro que se estira hasta donde va el jugador.
fn trail(c: Color) -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Lamp).block(Vec3::new(0.5, 0.0, 0.0), Vec3::new(0.5, 0.012, LANE / 2.0 - 0.16), mix(c, hex(0x40386e), 0.35));
    g
}

/// Encuadra desde quien va último (`x`) hasta la meta: la recta final se ve de cerca.
fn camera(n: usize, x: f32) -> Framing {
    let deep = n as f32 * LANE;
    let goal = tile_x(TILES as f32) + 2.4;
    let left = x.clamp(tile_x(-1.0), 0.0) - 2.6;
    let k = ((goal - left) / 23.8).max(0.4 + 0.05 * n as f32);
    let mid = goal - 11.9 * k;
    let look = Vec3::new(mid, (2.3 - (deep - 5.0).max(0.0) * 0.3) * k, -0.4);
    (look + Vec3::new(0.0, 7.9 + deep * 0.3, 18.0 + deep * 0.3) * k, look, 0.6)
}

fn setup(mut kit: Kit, session: Res<Session>, lobby: Res<Lobby>, mut rig: ResMut<CameraRig>) {
    let root = scene_root(&mut kit);
    let n = session.len();
    let mut kids = scenery(&mut kit, n);
    let orbs = [0, 1, 2, 3].map(|k| kit.meshes.add(orb(k).build()));
    let toy = kit.mats.toy.clone();
    for (i, z) in row(n, LANE).into_iter().enumerate() {
        kids.push(player(&mut kit, &session, i, put(tile_x(-1.0), 0.04, z, 1.2, 0.95), Anim::Idle));
        for (k, m) in orbs.iter().enumerate() {
            let e = kit.commands.spawn((Mesh3d(m.clone()), MeshMaterial3d(toy.clone()), xyz(0.0, 0.0, z), Part::Orb(i, k as u8), Visibility::Hidden, NotShadowCaster)).id();
            kids.push(e);
        }
        let e = kit.toy(trail(PLAYER_COLORS[i]), xyz(tile_x(0.0), 0.045, z).with_scale(Vec3::new(0.001, 1.0, 1.0)));
        kit.commands.entity(e).insert(Part::Trail(i));
        kids.push(e);
    }
    kit.adopt(root, &kids);
    let home = camera(n, tile_x(-1.0));
    let goal = tile_x(TILES as f32);
    premiere(&mut kit, &mut rig, &[(Vec3::new(goal + 3.5, 1.5, 5.5), Vec3::new(goal, 2.0, 0.0), 0.7), (Vec3::new(-2.0, 2.6, 9.5), Vec3::new(-7.0, 1.4, 0.0), 0.66)], home);
    let rate = by_level(lobby.difficulty, [1.35, 1.9, 2.65]);
    kit.commands.insert_resource(Arcade {
        race: Race::new(n, TILES, 50.0),
        lit: (0..n).map(|_| rand::random_range(0..4)).collect(),
        bots: (0..n).map(|_| Tapper::new(rate)).collect(),
        trip: vec![-9.0; n],
        hop: vec![-9.0; n],
        x: vec![tile_x(-1.0); n],
    });
}

fn play(
    mut kit: Kit,
    mut table: Table,
    mut s: ResMut<Arcade>,
    mut parts: Query<(&Part, &mut Transform, &mut Visibility), Without<Actor>>,
    mut actors: Query<(&Actor, &mut Transform, &mut AvatarAnim), Without<Part>>,
) {
    let s = &mut *s;
    let (n, t, dt, level) = (table.n(), table.t(), table.dt(), table.level());
    s.race.t = t;
    let lanes = row(n, LANE);
    let mut taps = table.picked();
    for i in 0..n {
        if table.bot(i) && s.race.active(i) && s.bots[i].tap(t) {
            let wrong = rand::random::<f32>() < by_level(level, [0.14, 0.08, 0.03]);
            taps.push((i, if wrong { another(s.lit[i]) } else { s.lit[i] }));
        }
    }
    for (i, key) in taps {
        // Mientras se levanta del tropezón no cuenta nada.
        if !s.race.active(i) || t - s.trip[i] < 0.3 {
            continue;
        }
        let at = Vec3::new(s.x[i], 0.5, lanes[i]);
        if tap(&mut s.race, &mut s.lit[i], i, key) {
            s.hop[i] = t;
            burst(&mut kit, at, four(key as usize), 4, 0.05, 1.4);
            if !table.bot(i) {
                sfx(&mut kit.commands, Sfx::Note(key));
            }
            if !s.race.active(i) {
                table.record(i, t);
                hooray(&mut kit, Vec3::new(tile_x(TILES as f32) + 0.6, 2.2, lanes[i]));
                pop_text(&mut kit, Vec3::new(tile_x(TILES as f32) + 0.6, 2.9, lanes[i]), &format!("{} s", decimal(t, 2)), 32.0, accent(i), 3.0);
            }
        } else {
            s.trip[i] = t;
            s.bots[i].stumble(0.35);
            burst(&mut kit, at + Vec3::Y * 0.5, hex(0xff3a3a), 12, 0.07, 3.2);
            if !table.bot(i) {
                sfx(&mut kit.commands, Sfx::Zap);
                jolt(&mut kit, i);
            }
        }
    }
    let goal = |k: u32| if k == 0 { tile_x(-1.0) } else if k >= TILES { tile_x(TILES as f32) + 0.75 } else { tile_x(k as f32 - 0.5) };
    for i in 0..n {
        s.x[i] += (goal(s.race.steps[i]) - s.x[i]) * (1.0 - (-14.0 * dt).exp());
    }
    for (p, mut at, mut seen) in &mut parts {
        match *p {
            Part::Orb(i, k) => {
                let on = s.race.active(i) && s.lit[i] == k;
                seen.set_if_neq(if on { Visibility::Inherited } else { Visibility::Hidden });
                let pop = 1.0 + 0.45 * (1.0 - ((t - s.hop[i]) / 0.16).clamp(0.0, 1.0));
                at.translation = Vec3::new(s.x[i], 2.3 + 0.05 * (t * 5.0).sin(), lanes[i]);
                at.scale = Vec3::splat(pop * 1.12);
            }
            Part::Trail(i) => at.scale.x = (s.race.steps[i].min(TILES) as f32 * TILE).max(0.001),
        }
    }
    for (a, mut at, mut anim) in &mut actors {
        let i = a.0;
        let k = ((t - s.hop[i]) / 0.2).clamp(0.0, 1.0);
        let done = !s.race.active(i);
        let tripped = t - s.trip[i] < 0.4;
        at.translation = Vec3::new(s.x[i], 0.04 + 0.28 * (k * std::f32::consts::PI).sin(), lanes[i]);
        at.rotation = Quat::from_rotation_y(if done { 0.0 } else { 1.2 });
        anim.play(if done { Anim::Party } else if tripped { Anim::Shock } else if t - s.hop[i] < 0.5 { Anim::Run } else { Anim::Idle });
        anim.speed = if t - s.hop[i] < 0.5 && !done { 1.6 } else { 1.0 };
    }
    let last = s.x.iter().copied().fold(f32::MAX, f32::min);
    let (eye, look, fov) = camera(n, last);
    table.rig.aim(eye, look, fov);
    table.clock(decimal(t, 1));
    for i in 0..n {
        table.score(i, format!("{}/{TILES}", s.race.steps[i]));
        let on = s.race.active(i);
        let ready = on && t - s.trip[i] >= 0.3;
        let text = if !on { "¡Has cruzado la meta!".into() } else if !ready { "¡Uy! Una baldosa atrás".into() } else { format!("Te quedan {} baldosas", TILES - s.race.steps[i]) };
        table.pad(i, text, on, Pad::Colors { lit: ready.then_some(s.lit[i]) });
    }
    if s.race.over() {
        let o = s.race.outcomes("baldosas");
        table.run.finish(o);
    }
}

pub fn miniature(kit: &mut Kit, kids: &mut Vec<Entity>) -> (Vec3, Vec3, f32, Color) {
    kids.extend(scenery(kit, 3));
    for (i, z) in row(3, LANE).into_iter().enumerate() {
        let k = [15.5, 19.5, 12.5][i];
        let e = kit.toy(trail(PLAYER_COLORS[i]), xyz(tile_x(0.0), 0.045, z).with_scale(Vec3::new((k + 0.5) * TILE, 1.0, 1.0)));
        kids.push(e);
        kids.push(kit.avatar_playing(&dressed(i, [0, 5, 6][i]), put(tile_x(k), 0.1, z, 1.1, 0.95), Anim::Run, i as f32 * 0.4));
        kids.push(kit.toy(orb([3, 0, 1][i]), xyz(tile_x(k), 2.35, z).with_scale(Vec3::splat(1.2))));
    }
    (Vec3::new(5.6, 3.9, 8.6), Vec3::new(5.0, 1.45, 0.0), 0.62, hex(0x3a2478))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_lit_key_advances_and_any_other_goes_back() {
        let mut r = Race::new(1, TILES, 50.0);
        let mut lit = 2;
        assert!(tap(&mut r, &mut lit, 0, 2));
        assert_eq!(r.steps[0], 1);
        for _ in 0..50 {
            let now = lit;
            assert!(tap(&mut r, &mut lit, 0, now));
            assert_ne!(lit, now, "al instante se enciende otro");
            let before = r.steps[0];
            if before < TILES {
                let now = lit;
                assert!(!tap(&mut r, &mut lit, 0, (now + 1) % 4));
                assert_eq!(r.steps[0], before - 1, "fallar retrocede una");
                let now = lit;
                tap(&mut r, &mut lit, 0, now);
            }
        }
        assert!(!r.active(0));
    }

    #[test]
    fn tiles_span_the_track() {
        assert_eq!(tile_x(0.0), -tile_x(TILES as f32));
        assert!((tile_x(1.0) - tile_x(0.0) - TILE).abs() < 1e-5);
    }
}
