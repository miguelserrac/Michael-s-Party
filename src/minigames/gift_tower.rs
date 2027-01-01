//! Torre de regalos: un péndulo invertido en brazos. El viento y una bici con prisa
//! empujan la torre, y hay que inclinar al lado contrario.

use super::decor::*;
use super::shared::{blimp, flurry};
use super::table::*;
use crate::props;
use super::*;
use crate::avatar::{Anim, AvatarAnim};
use crate::booth::dressed;
use crate::network::Pad;
use crate::textures::Tex;

const GAP: f32 = 2.15;
const LIMIT: f32 = 30.0;
/// Inclinación a la que se cae todo.
const FALL: f32 = 0.5;
/// Fuerza de quien compensa inclinando a tope.
const GRIP: f32 = 3.6;
/// Cada cuánto cae otro regalo.
const EVERY: f32 = 2.5;
const START: usize = 3;
/// Altura de los brazos y distancia al pecho.
const HANDS: Vec3 = Vec3::new(0.47, 0.98, 0.34);
/// Se ponen algo de lado para que la torre no les tape la cara.
const YAW: f32 = 0.95;
/// Pasadas de la bicicleta: instante en que cruza el centro y sentido.
const BIKES: [(f32, f32); 2] = [(12.6, 1.0), (23.6, -1.0)];
const PEDAL: f32 = 7.5;

/// Ráfaga: igual para todos, para que sea justo.
#[derive(Clone, Copy, Debug)]
struct Gust {
    at: f32,
    push: f32,
}

const BLOW: f32 = 1.0;

fn gusts(mut side: impl FnMut() -> bool) -> Vec<Gust> {
    (0..8)
        .map(|k| Gust { at: 3.4 + k as f32 * 3.4, push: (1.3 + 0.21 * k as f32) * if side() { 1.0 } else { -1.0 } })
        .collect()
}

/// Empujón del ambiente en un instante, para quien está en `x`.
fn weather(gusts: &[Gust], t: f32, x: f32) -> f32 {
    let wind: f32 = gusts
        .iter()
        .map(|g| {
            let k = (t - g.at) / BLOW;
            if (0.0..1.0).contains(&k) { g.push * (k * std::f32::consts::PI).sin() } else { 0.0 }
        })
        .sum();
    let bike: f32 = BIKES
        .iter()
        .map(|(at, dir)| {
            let d = (t - at) * PEDAL * dir - x;
            2.8 * dir * (1.0 - (d / 1.7).abs()).max(0.0)
        })
        .sum();
    wind + bike
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Tower {
    lean: f32,
    speed: f32,
    fell: Option<f32>,
}

impl Tower {
    fn step(&mut self, input: f32, push: f32, dt: f32, t: f32) {
        if self.fell.is_some() {
            return;
        }
        // Cuanto más tarde, más alta y más nerviosa.
        let heavy = 1.7 + 0.03 * t;
        self.speed += (heavy * self.lean + push + GRIP * input.clamp(-1.0, 1.0) - 0.9 * self.speed) * dt;
        self.lean += self.speed * dt;
        if self.lean.abs() > FALL {
            self.fell = Some(t);
        }
    }
}

/// Pulso de la CPU: compensa bien, pero con temblor y algún despiste.
#[derive(Clone, Copy, Debug, Default)]
struct Hand {
    wobble: f32,
    phase: f32,
    asleep: f32,
    seen: usize,
}

impl Hand {
    fn input(&mut self, w: &Tower, gusts: &[Gust], t: f32, dt: f32, level: Difficulty) -> f32 {
        self.asleep -= dt;
        // Al empezar cada ráfaga puede pillarle distraído.
        let blown = gusts.iter().filter(|g| t > g.at).count();
        if blown > self.seen {
            self.seen = blown;
            if rand::random::<f32>() < by_level(level, [0.42, 0.2, 0.06]) {
                self.asleep = 0.45 + 0.75 * rand::random::<f32>();
            }
        }
        if self.asleep > 0.0 {
            return 0.0;
        }
        let shake = self.wobble * (t * 1.9 + self.phase).sin();
        (-(3.4 * w.lean + 1.7 * w.speed) / GRIP * 1.35 + shake).clamp(-1.0, 1.0)
    }
}

#[derive(Resource)]
struct Gifts {
    towers: Vec<Tower>,
    hands: Vec<Hand>,
    gusts: Vec<Gust>,
    boxes: usize,
    blown: usize,
    bikes: usize,
    done: Option<f32>,
}

/// Regalo de una torre: dueño, puesto y momento en que empezó a caer del cielo.
#[derive(Component)]
struct Gift {
    who: usize,
    k: usize,
    born: f32,
}

pub fn plugin(app: &mut App) {
    install(app, MinigameId::GiftTower, setup, play);
}

/// Medio alto y medio ancho del regalo `k`.
fn half(k: usize) -> Vec3 {
    let w = [0.36, 0.31, 0.28, 0.33, 0.25, 0.3][k % 6];
    Vec3::new(w, [0.17, 0.14, 0.19, 0.13, 0.15, 0.12][k % 6], w * 0.86)
}

fn wrapped(k: usize, who: usize) -> Geo {
    const RIBBON: [Color; 3] = [hex(0xfff3c4), hex(0xffd23a), hex(0xffffff)];
    gift(half(k), PLAYER_COLORS[(who + k * 3) % 8], RIBBON[k % 3])
}

/// Postura del regalo `k` con la torre inclinada: se dobla más cuanto más arriba.
fn pose(k: usize, lean: f32) -> (Vec3, Quat) {
    let (mut p, mut a) = (Vec3::ZERO, 0.0);
    for j in 0..=k {
        a = lean * (0.35 + 0.16 * j as f32).min(1.6);
        if j < k {
            p += Vec3::new(a.sin(), a.cos(), 0.0) * half(j).y * 2.06;
        }
    }
    (p, Quat::from_rotation_z(-a))
}

/// Plaza en fiestas: adoquines, casitas, farolas, fuente, banderines y árboles.
/// Paloma de plaza de cara a +X, con el origen en las patas.
fn pigeon(c: Color) -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Hair).ellipsoid(Vec3::Y * 0.2, Vec3::new(0.2, 0.11, 0.11), c).capsule(Vec3::new(0.12, 0.25, 0.0), Vec3::new(0.19, 0.39, 0.0), 0.075, 0.06, mix(c, hex(0x4fa08a), 0.45));
    g.ellipsoid_res(Vec3::new(-0.25, 0.21, 0.0), Vec3::new(0.12, 0.03, 0.06), darken(c, 0.25), 10, 6);
    for s in [-1.0f32, 1.0] {
        g.tex(Tex::Hair).ellipsoid_res(Vec3::new(-0.04, 0.22, s * 0.09), Vec3::new(0.17, 0.07, 0.035), darken(c, 0.15), 12, 7);
        g.tex(Tex::Plain).ball(Vec3::new(0.215, 0.41, s * 0.045), 0.014, hex(0xff7a3a)).capsule(Vec3::new(0.0, 0.11, s * 0.04), Vec3::new(0.02, 0.0, s * 0.05), 0.01, 0.012, hex(0xff8a7a));
    }
    g.tex(Tex::Plain).capsule(Vec3::new(0.24, 0.385, 0.0), Vec3::new(0.3, 0.365, 0.0), 0.016, 0.006, hex(0x5a5058));
    g
}

/// Jardinera de piedra con flores a rebosar.
fn planter(seed: usize) -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Masonry).rounded_box(Vec3::Y * 0.3, Vec3::new(1.05, 0.3, 0.42), 0.06, hex(0xf3e4cc));
    g.rounded_box(Vec3::Y * 0.6, Vec3::new(1.12, 0.06, 0.48), 0.04, hex(0xfff2dc));
    for k in 0..7usize {
        let x = -0.85 + 0.283 * k as f32;
        g.append(&props::bush(mix(hex(0x5fae4e), hex(0x9bd65a), dice(k + seed)), k as f32), put(x, 0.6, 0.1 * (k % 2) as f32, 0.0, 0.5));
        for j in 0..3 {
            let at = Vec3::new(x + 0.16 * (dice(k * 3 + j + seed) - 0.5), 0.88 + 0.14 * dice(k + j * 5), 0.22 - 0.16 * j as f32);
            g.tex(Tex::Cloth).ellipsoid_res(at, Vec3::new(0.1, 0.075, 0.1), [hex(0xff5f8a), hex(0xffc83a), hex(0xfff4f0), hex(0xb57aff)][(k + j + seed) % 4], 12, 8);
        }
    }
    g
}

fn scenery(kit: &mut Kit) -> Vec<Entity> {
    let set = kit.scenery("gift_tower", 0, || {
        let mut g = Geo::new();
        ground(&mut g, Tex::Cobble, 0.0, 60.0, hex(0xf2dfc4));
        // Corro de piedra clara en el centro.
        let mut d = Geo::new();
        d.tex(Tex::Masonry).lathe(Vec3::Y * 0.015, &[(1.0, 0.0), (0.86, 0.0)], 72, hex(0xfff1d8));
        g.append(&d, Transform::from_xyz(0.0, 0.0, 0.2).with_scale(Vec3::new(11.0, 1.0, 4.2)));
        let tones = [0xffc9b5, 0xbfe3d0, 0xffe39a, 0xc9d6f7, 0xf7c6dc, 0xd9efb0, 0xffd6a0, 0xcfe6f5];
        let mut x = -23.0;
        for k in 0..12usize {
            let (w, h) = (3.4 + 0.9 * dice(k), 4.0 + 2.6 * dice(k + 40));
            g.append(&house(w, h, hex(tones[k % 8]), k), xyz(x + w / 2.0, 0.0, -8.0 - 0.7 * dice(k + 9)));
            x += w + 0.12;
        }
        // Ayuntamiento con torre y reloj asomando por detrás.
        g.append(&house(6.5, 8.2, hex(0xfff0d6), 1), xyz(0.6, 0.0, -11.5));
        g.tex(Tex::Concrete).block(Vec3::new(0.6, 6.5, -13.5), Vec3::new(1.2, 6.5, 1.2), hex(0xffe6c0));
        g.tex(Tex::Brick).cone(Vec3::new(0.6, 13.0, -13.5), 2.0, 3.0, hex(0xff9a80));
        g.append(&props::clock(), put(0.6, 11.4, -12.2, 0.0, 0.5));
        for s in [-1.0f32, 1.0] {
            g.append(&lamp_post(), xyz(s * 4.6, 0.0, -4.2));
            g.append(&lamp_post(), xyz(s * 11.2, 0.0, -2.6));
            g.append(&bench(), xyz(s * 7.4, 0.0, -4.6));
            for (k, x) in [9.6, 13.4, 16.8].into_iter().enumerate() {
                g.append(&props::tree(hex([0x79b648, 0x8cc152, 0x5fa24a][k]), k as f32 + s), put(s * x, 0.0, -5.4 + 0.6 * k as f32, s, 1.35));
                g.tex(Tex::Masonry).torus(Vec3::new(s * x, 0.05, -5.4 + 0.6 * k as f32), 0.75, 0.13, hex(0xe8d8c0));
            }
            // Puesto de regalos con toldo.
            let x = s * 10.4;
            g.tex(Tex::Wood).block(Vec3::new(x, 0.5, -5.6), Vec3::new(1.2, 0.5, 0.45), OAK);
            g.tex(Tex::Stripes).block_q(Vec3::new(x, 2.35, -5.4), Quat::from_rotation_x(0.35), Vec3::new(1.45, 0.05, 0.85), Color::WHITE);
            g.tex(Tex::Wood);
            for c in [-1.0f32, 1.0] {
                g.capsule(Vec3::new(x + c * 1.25, 0.0, -5.2), Vec3::new(x + c * 1.25, 2.3, -5.2), 0.05, 0.05, WALNUT);
            }
            for k in 0..4 {
                g.append(&wrapped(k, k + 2), xyz(x - 0.9 + k as f32 * 0.6, 1.0, -5.5));
            }
            for k in 0..5 {
                g.append(&props::flowers(PLAYER_COLORS[(k * 2 + 1) % 8], k as f32), xyz(s * (5.8 + k as f32 * 0.7), 0.0, -3.4 - 0.3 * dice(k)));
            }
            for (a, b) in [((0.0, 7.4), (4.6, 3.6)), ((4.6, 3.6), (11.2, 3.9))] {
                bunting(&mut g, Vec3::new(s * a.0, a.1, -5.0), Vec3::new(s * b.0, b.1, -3.4), 0.7);
            }
            string_lights(&mut g, Vec3::new(s * 1.0, 6.3, -6.9), Vec3::new(s * 13.0, 5.4, -6.5), 1.2);
        }
        // Fuente.
        g.tex(Tex::Masonry).lathe(Vec3::new(0.0, 0.0, -4.4), &[(1.5, 0.0), (1.6, 0.5), (1.4, 0.55), (1.35, 0.3), (0.0, 0.3)], 40, hex(0xefe2cc));
        g.lathe(Vec3::new(0.0, 0.3, -4.4), &[(0.2, 0.0), (0.13, 0.8), (0.65, 1.05), (0.6, 1.1), (0.0, 1.0)], 32, hex(0xefe2cc));
        g.tex(Tex::Plain).disc(Vec3::new(0.0, 0.42, -4.4), 1.36, hex(0x7fd3ee));
        for k in 0..10 {
            let d = Vec2::from_angle(k as f32 * 0.628);
            let p = |r: f32, y: f32| Vec3::new(d.x * r, y, -4.4 + d.y * r);
            g.tube(&[p(0.1, 1.5), p(0.3, 1.85), p(0.62, 1.6), p(0.95, 0.45)], 0.025, hex(0xd6f3fb));
        }
        g
    });
    let mut kids = vec![set];
    kids.extend(crate::sky::spawn(kit, hex(0xe9f6ff), hex(0x4aa8ee)));
    // Globos que se mecen sobre la plaza.
    for k in 0..6usize {
        let at = Vec3::new([-8.6, -7.9, 8.2, 8.9, -13.5, 13.9][k], 3.9 + 0.8 * dice(k), -3.0 - dice(k + 3));
        let mut b = balloon(PLAYER_COLORS[k]);
        b.tex(Tex::Plain).tube(&[Vec3::ZERO, Vec3::new(0.1, -2.0, 0.0), Vec3::new(-0.05, -4.0, 0.0)], 0.02, Color::WHITE);
        let e = kit.toy(b, Transform::from_translation(at).with_scale(Vec3::splat(0.42)));
        kit.commands.entity(e).insert(Bob { base: at, amp: 0.14, speed: 1.1, phase: k as f32 });
        kids.push(e);
    }
    // Palomas que picotean junto a la fuente.
    for (k, (x, z, yaw)) in [(-2.4f32, -2.5f32, 0.5f32), (-3.2, -3.1, 2.4), (1.9, -2.2, 3.5), (2.7, -2.9, 0.2), (-6.4, -1.9, 1.0), (6.0, -2.1, 2.9), (3.6, -2.0, 4.4)].into_iter().enumerate() {
        let base = Quat::from_rotation_y(yaw);
        let e = kit.toy(pigeon([hex(0xaab4c8), hex(0xf2ece4), hex(0x8f98b4)][k % 3]), Transform::from_xyz(x, 0.0, z).with_rotation(base).with_scale(Vec3::splat(1.25)));
        kit.commands.entity(e).insert(Sway { base: base * Quat::from_rotation_z(-0.35), axis: Vec3::Z, amp: 0.4, speed: 3.4 + 0.5 * dice(k), phase: k as f32 * 1.3 });
        kids.push(e);
    }
    // Dirigible de paseo por encima de los tejados y pétalos al aire.
    let e = kit.toy(blimp(hex(0xff8f70)), put(-14.0, 9.6, -22.0, std::f32::consts::PI, 1.5));
    kit.commands.entity(e).insert(Cross { velocity: Vec3::X * 0.9, limit: 24.0 });
    kids.push(e);
    kids.extend(flurry(kit, 30, hex(0xffb0c8), Vec3::new(10.0, 7.0, 5.0), 0.35, 0.04));
    kids
}

/// Jardineras y paquetes en las esquinas, delante de todos.
fn foreground(half: f32) -> Geo {
    let mut g = Geo::new();
    for s in [-1.0f32, 1.0] {
        g.append(&planter((s > 0.0) as usize * 5), put(s * (half + 0.35), 0.0, 2.7, -0.3 * s, 0.72));
        g.append(&gift(Vec3::new(0.34, 0.24, 0.34), if s < 0.0 { hex(0xffb52e) } else { hex(0x4f9df0) }, CREAM), put(s * (half - 0.75), 0.0, 2.9, 0.5, 0.8));
    }
    g
}

fn setup(mut kit: Kit, session: Res<Session>, mut rig: ResMut<CameraRig>) {
    let root = scene_root(&mut kit);
    let n = session.len();
    let mut kids = scenery(&mut kit);
    let mut g = Geo::new();
    for (i, x) in row(n, GAP).into_iter().enumerate() {
        kids.push(player(&mut kit, &session, i, put(x, 0.0, 0.0, YAW, 1.0), Anim::Carry));
        halo(&mut g, Vec3::new(x + 0.2, 0.02, 0.15), 0.85, i);
        for k in 0..START {
            let (p, _) = pose(k, 0.0);
            let e = kit.toy(wrapped(k, i), Transform::from_translation(HANDS + p + Vec3::X * x));
            kit.commands.entity(e).insert(Gift { who: i, k, born: -9.0 });
            kids.push(e);
        }
    }
    kids.push(kit.toy(g, Transform::IDENTITY));
    kit.adopt(root, &kids);
    front_camera(&mut rig, n as f32 * GAP + 1.6, 11.5, Vec3::new(0.0, 2.55, 0.0), 0.9);
    // Las esquinas del encuadre, a la profundidad de las jardineras.
    let e = kit.toy(foreground((rig.eye.z - 2.7) * 0.55 - 0.7), Transform::IDENTITY);
    kit.adopt(root, &[e]);
    // Del reloj del ayuntamiento a la plaza.
    opening(&mut kit, &rig, vec![
        (Vec3::new(3.2, 8.6, 0.6), Vec3::new(0.4, 9.6, -12.0), 0.78),
        (Vec3::new(2.4, 5.0, 7.0), Vec3::new(0.0, 3.4, -3.0), 0.7),
    ], 0.012);
    let hands = (0..n).map(|_| Hand { wobble: 0.1 + 0.12 * rand::random::<f32>(), phase: 6.0 * rand::random::<f32>(), ..default() }).collect();
    kit.commands.insert_resource(Gifts { towers: vec![Tower::default(); n], hands, gusts: gusts(rand::random), boxes: START, blown: 0, bikes: 0, done: None });
}

/// Estelas y hojas que cruzan la plaza en el sentido del viento.
fn wind(kit: &mut Kit, dir: f32) {
    sfx(&mut kit.commands, Sfx::Wind);
    let glow = kit.mats.glow.clone();
    let streak = kit.cached("estela", || {
        let mut g = Geo::new();
        g.tube_tapered(&(0..=14).map(|i| { let k = i as f32 / 14.0; Vec3::new(k * 2.6 - 1.3, 0.12 * (k * 7.0).sin(), 0.0) }).collect::<Vec<_>>(), |k| 0.022 * (k * std::f32::consts::PI).sin().max(0.05), Color::WHITE);
        g
    });
    let leaf = kit.cached("hoja", || {
        let mut g = Geo::new();
        g.tex(Tex::Leaf).ellipsoid_res(Vec3::ZERO, Vec3::new(0.13, 0.02, 0.07), hex(0xe89a3a), 10, 6);
        g
    });
    let toy = kit.mats.toy.clone();
    for k in 0..26usize {
        let r = rand::random::<f32>;
        let (y, z) = (0.5 + 4.6 * r(), 2.6 - 4.5 * r());
        let from = Vec3::new(-dir * (13.0 + 7.0 * r()), y, z);
        let at = Transform::from_translation(from);
        let e = if k % 2 == 0 {
            kit.commands.spawn((Mesh3d(streak.clone()), MeshMaterial3d(glow.clone()), at, NotShadowCaster)).id()
        } else {
            kit.commands.spawn((Mesh3d(leaf.clone()), MeshMaterial3d(toy.clone()), at.with_scale(Vec3::splat(1.0 + r())))).id()
        };
        let spin = if k % 2 == 0 { Vec3::ZERO } else { Vec3::new(9.0 * r(), 9.0 * r(), 12.0) };
        kit.commands.entity(e).insert(Toss { from, to: from + Vec3::new(dir * 34.0, 0.6 - 1.2 * r(), 0.0), height: 0.3 * r(), spin, t: 0.0, seconds: 1.3 + 0.9 * r(), vanish: true });
        loose(kit, e);
    }
}

fn ride(kit: &mut Kit, dir: f32) {
    sfx(&mut kit.commands, Sfx::Bell);
    let z = 1.75;
    let from = Vec3::new(-dir * PEDAL * 2.6, 0.0, z);
    let bike = kit.toy(bicycle(), Transform::from_translation(from).with_rotation(Quat::from_rotation_y(if dir > 0.0 { 0.0 } else { std::f32::consts::PI })));
    for x in [-0.55, 0.55] {
        let w = kit.toy(wheel(), xyz(x, 0.36, 0.0));
        kit.commands.entity(w).insert(Spin(Vec3::NEG_Z * PEDAL / 0.36));
        kit.adopt(bike, &[w]);
    }
    let rider = kit.avatar_playing(&dressed(6, 3), xyz(-0.3, 0.17, 0.0).with_rotation(Quat::from_rotation_y(std::f32::consts::FRAC_PI_2)), Anim::Sit, 0.0);
    kit.adopt(bike, &[rider]);
    kit.commands.entity(bike).insert((Cross { velocity: Vec3::X * dir * PEDAL, limit: 99.0 }, Ttl(5.6)));
    loose(kit, bike);
}

fn play(mut kit: Kit, mut table: Table, mut s: ResMut<Gifts>, mut boxes: Query<(Entity, &Gift, &mut Transform)>, mut actors: Query<(&Actor, &mut AvatarAnim)>) {
    let s = &mut *s;
    let (n, t, dt, level) = (table.n(), table.t(), table.dt(), table.level());
    let xs = row(n, GAP);
    let left = |s: &Gifts| s.towers.iter().filter(|w| w.fell.is_none()).count();

    // Otro regalo para quienes siguen en pie.
    if t > (s.boxes - START + 1) as f32 * EVERY && t < LIMIT - 1.0 {
        for i in (0..n).filter(|i| s.towers[*i].fell.is_none()) {
            let e = kit.toy(wrapped(s.boxes, i), xyz(xs[i], 20.0, 0.0));
            kit.commands.entity(e).insert(Gift { who: i, k: s.boxes, born: t });
            loose(&mut kit, e);
        }
        s.boxes += 1;
        sfx(&mut kit.commands, Sfx::Pop);
    }
    if s.gusts.get(s.blown).is_some_and(|g| t > g.at - 0.35) {
        wind(&mut kit, s.gusts[s.blown].push.signum());
        s.blown += 1;
    }
    if BIKES.get(s.bikes).is_some_and(|b| t > b.0 - 2.6) {
        ride(&mut kit, BIKES[s.bikes].1);
        s.bikes += 1;
    }
    for i in 0..n {
        if s.towers[i].fell.is_some() {
            continue;
        }
        let input = if table.bot(i) { s.hands[i].input(&s.towers[i], &s.gusts, t, dt, level) } else { table.tilt(i).x };
        s.towers[i].step(input, weather(&s.gusts, t, xs[i]), dt, t);
        if s.towers[i].fell.is_some() {
            table.rig.shake = 0.2;
            sfx(&mut kit.commands, Sfx::Crumble);
            jolt(&mut kit, i);
            table.record(i, t);
            pop_text(&mut kit, Vec3::new(xs[i], 2.5, 0.4), "¡Patapum!", 34.0, accent(i), 1.6);
        }
    }
    for (e, b, mut at) in &mut boxes {
        let w = &s.towers[b.who];
        let (p, q) = pose(b.k, w.lean);
        let target = HANDS + p + Vec3::X * xs[b.who];
        if w.fell.is_some() {
            let side = w.lean.signum();
            let r = rand::random::<f32>;
            let up = b.k as f32;
            kit.commands.entity(e).remove::<Gift>().insert(Debris {
                velocity: Vec3::new(side * (1.2 + 0.35 * up) + r() - 0.5, 0.6 + 1.2 * r(), 0.6 + 1.6 * r()),
                spin: Vec3::new(3.0 * r(), 2.0 * r(), -side * (2.0 + 3.0 * r())),
                floor: Some(0.03),
            });
            continue;
        }
        let k = ((t - b.born) / 0.55).clamp(0.0, 1.0);
        at.translation = target + Vec3::Y * 6.5 * (1.0 - k * k);
        at.rotation = q;
    }
    for (a, mut anim) in &mut actors {
        let w = &s.towers[a.0];
        anim.play(match w.fell {
            Some(at) if t - at < 1.2 => Anim::LookUp,
            Some(_) => Anim::Sad,
            None => Anim::Carry,
        });
    }
    table.clock(decimal((LIMIT - t).max(0.0), 0));
    for i in 0..n {
        let on = s.towers[i].fell.is_none();
        table.score(i, match s.towers[i].fell {
            Some(at) => format!("{} s", decimal(at, 1)),
            None => format!("{} regalos", s.boxes),
        });
        table.pad(i, if on { "Compensa hacia el otro lado" } else { "¡Se te ha caído todo!" }, on, Pad::Tilt { flat: true });
    }
    // Acaba al cumplirse el tiempo, o poco después de quedar solo uno (o nadie).
    if s.done.is_none() && (t >= LIMIT || left(s) == 0 || (n > 1 && left(s) == 1)) {
        s.done = Some(t);
        if let (Some(i), true) = ((0..n).find(|i| s.towers[*i].fell.is_none()), left(s) == 1) {
            close_up(&mut table.rig, Vec3::new(xs[i] + 0.2, 2.1, 0.0), 8.0);
        }
        for i in (0..n).filter(|i| s.towers[*i].fell.is_none()) {
            table.record(i, t.min(LIMIT));
            hooray(&mut kit, Vec3::new(xs[i], 3.4, 0.4));
        }
    }
    if s.done.is_some_and(|at| t > at + 1.3) {
        let fell: Vec<_> = s.towers.iter().map(|w| w.fell.filter(|f| *f <= s.done.unwrap_or(LIMIT))).collect();
        table.run.finish(outcomes(&fell, s.done.unwrap_or(LIMIT)));
    }
}

/// Gana quien sigue en pie y, después, quien más aguantó.
fn outcomes(fell: &[Option<f32>], end: f32) -> Vec<Outcome> {
    let score: Vec<f32> = fell.iter().map(|f| f.map_or(-1e3, |t| -t)).collect();
    places(&score)
        .into_iter()
        .zip(fell)
        .map(|(place, f)| Outcome {
            place,
            detail: match f {
                Some(t) => format!("{} s", decimal(*t, 1)),
                None => format!("¡Sin tirarla! {} s", decimal(end.min(LIMIT), 1)),
            },
        })
        .collect()
}

pub fn miniature(kit: &mut Kit, kids: &mut Vec<Entity>) -> (Vec3, Vec3, f32, Color) {
    kids.extend(scenery(kit));
    for (i, x) in row(2, 2.3).into_iter().enumerate() {
        kids.push(kit.avatar_playing(&dressed([0, 7][i], [2, 6][i]), put(x, 0.0, 0.0, YAW, 1.0), Anim::Carry, i as f32));
        let lean = [0.2, -0.13][i];
        for k in 0..[7, 6][i] {
            let (p, q) = pose(k, lean);
            kids.push(kit.toy(wrapped(k, i), Transform::from_translation(HANDS + p + Vec3::X * x).with_rotation(q)));
        }
    }
    (Vec3::new(0.0, 2.6, 8.6), Vec3::new(0.0, 1.95, 0.0), 0.55, hex(0xbfe6ff))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn survive(level: Difficulty) -> f32 {
        // Con unos cientos, el azar mueve el resultado más que la propia CPU.
        let runs = 3000;
        let held = (0..runs)
            .filter(|_| {
                let gusts = gusts(rand::random);
                let mut hand = Hand { wobble: 0.1 + 0.12 * rand::random::<f32>(), phase: 6.0 * rand::random::<f32>(), ..default() };
                let mut w = Tower::default();
                for k in 0..(LIMIT * 60.0) as usize {
                    let t = k as f32 / 60.0;
                    let input = hand.input(&w, &gusts, t, 1.0 / 60.0, level);
                    w.step(input, weather(&gusts, t, 0.0), 1.0 / 60.0, t);
                }
                w.fell.is_none()
            })
            .count();
        held as f32 / runs as f32
    }

    #[test]
    fn bots_hold_better_with_the_level() {
        let [easy, medium, hard] = [Difficulty::Easy, Difficulty::Medium, Difficulty::Hard].map(survive);
        assert!(easy < medium && medium < hard, "{easy} {medium} {hard}");
        assert!(easy < 0.4 && hard > 0.5, "{easy} {medium} {hard}");
    }

    #[test]
    fn standing_still_drops_the_tower() {
        let g = gusts(|| true);
        let mut w = Tower::default();
        for k in 0..1800 {
            let t = k as f32 / 60.0;
            w.step(0.0, weather(&g, t, 0.0), 1.0 / 60.0, t);
        }
        assert!(w.fell.is_some_and(|t| t < 10.0), "{w:?}");
    }

    #[test]
    fn wind_pushes_and_leaning_back_compensates() {
        let (mut a, mut b) = (Tower::default(), Tower::default());
        for _ in 0..30 {
            a.step(0.0, 2.0, 1.0 / 60.0, 1.0);
            b.step(-2.0 / GRIP, 2.0, 1.0 / 60.0, 1.0);
        }
        assert!(a.lean > 0.1 && b.lean.abs() < 0.01, "{} {}", a.lean, b.lean);
        // La bici empuja a cada uno cuando le pasa por delante, y en su sentido.
        let g: [Gust; 0] = [];
        assert!(weather(&g, BIKES[0].0, 0.0) > 2.0 && weather(&g, BIKES[1].0, 0.0) < -2.0);
        assert!(weather(&g, BIKES[0].0 + 0.5, PEDAL * 0.5) > 2.0);
    }

    #[test]
    fn whoever_never_drops_it_shares_first_place() {
        let o = outcomes(&[Some(12.0), None, Some(20.0), None], 30.0);
        assert_eq!(o.iter().map(|o| o.place).collect::<Vec<_>>(), [4, 1, 3, 1]);
    }
}
