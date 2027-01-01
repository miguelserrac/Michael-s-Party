//! Reparto peligroso: dos repartidores, dos torres de cajas y muchos adoquines.

use std::f32::consts::{FRAC_PI_2, PI};

use super::decor::*;
use super::shared::*;
use super::table::*;
use super::*;
use crate::avatar::{Anim, AvatarAnim};
use crate::booth::dressed;
use crate::network::Pad;
use crate::props;
use crate::sky::Look;
use crate::textures::Tex;

/// Primera hora de la tarde en el barrio: sol dorado y sombras largas.
pub const LOOK: Look = Look {
    sun: hex(0xffe0a8),
    lux: 11_500.0,
    ambient: hex(0xe0dcff),
    brightness: 880.0,
    haze: hex(0xffd8a0),
    fog: (26.0, 120.0),
    ..Look::DAY
};

const LENGTH: f32 = 72.0;
const LIMIT: f32 = 50.0;
const PICKUP: f32 = 2.0;
/// Inclinación a la que se cae la torre.
const FALL: f32 = 1.0;
const WALK: f32 = 1.15;
const RUN: f32 = 6.0;
const LANE: f32 = 1.75;
const BOXES: usize = 6;

/// Un repartidor, sin escena.
#[derive(Clone, Debug, Default)]
struct Runner {
    z: f32,
    speed: f32,
    lean: f32,
    /// Hasta cuándo está recogiendo cajas.
    down: f32,
    falls: u32,
}

impl Runner {
    /// Avanza un instante. `gust` es lo irregular que está el suelo. Devuelve si se cae.
    fn step(&mut self, run: bool, gust: f32, t: f32, dt: f32) -> bool {
        if t < self.down {
            self.speed = 0.0;
            self.lean = 0.0;
            return false;
        }
        let goal = if run { RUN } else { WALK };
        self.speed += (goal - self.speed) * (1.0 - (-if run { 2.6 } else { 5.0 } * dt).exp());
        self.z += self.speed * dt;
        // Corriendo se va venciendo, cada vez más deprisa; soltando, se endereza.
        let grow = if run { 0.26 + 0.5 * self.lean + 0.3 * gust } else { -1.15 };
        self.lean = (self.lean + grow * dt).max(0.0);
        if self.lean >= FALL {
            self.falls += 1;
            self.down = t + PICKUP;
            return true;
        }
        false
    }
}

#[derive(Resource)]
struct Street {
    pair: [usize; 2],
    run: [Runner; 2],
    /// Inclinación a la que suelta y a la que vuelve a correr cada CPU.
    nerve: [(f32, f32); 2],
    going: [bool; 2],
    piles: [Entity; 2],
    boxes: [Vec<Entity>; 2],
    done: [Option<f32>; 2],
    ended: Option<f32>,
}

fn lane(k: usize) -> f32 {
    (k as f32 * 2.0 - 1.0) * LANE
}

pub fn plugin(app: &mut App) {
    install(app, MinigameId::DeliveryDuel, setup, play);
}

/// Una caja de cartón con su cinta y su lazo de color.
fn parcel(k: usize, c: Color) -> Geo {
    let mut g = Geo::new();
    let s = 0.36 - 0.012 * k as f32;
    let h = 0.19;
    g.tex(Tex::Cloth).rounded_box(Vec3::Y * h, Vec3::new(s, h, s * 0.9), 0.03, [hex(0xd9a066), hex(0xe2b27c), hex(0xcf9558)][k % 3]);
    g.block(Vec3::Y * h, Vec3::new(s + 0.006, h + 0.004, 0.05), if k.is_multiple_of(2) { c } else { CREAM });
    if k % 3 == 1 {
        g.tex(Tex::Plain).append(&star(0.09, PINK), xyz(0.16, h, s * 0.9 + 0.01));
    }
    g
}

fn cone() -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Plain).rounded_box(Vec3::Y * 0.04, Vec3::new(0.28, 0.04, 0.28), 0.03, hex(0xf0702c));
    g.lathe(Vec3::Y * 0.07, &[(0.21, 0.0), (0.15, 0.24)], 20, hex(0xff7f36)).lathe(Vec3::Y * 0.31, &[(0.15, 0.0), (0.105, 0.16)], 20, Color::WHITE).lathe(Vec3::Y * 0.47, &[(0.105, 0.0), (0.05, 0.22), (0.0, 0.23)], 20, hex(0xff7f36));
    g
}

/// Tienda con toldo, escaparate y macetas.
fn shop(k: usize) -> Geo {
    let c = [hex(0xffb8a0), hex(0xb8e0c8), hex(0xffe09a), hex(0xc4d0ff), hex(0xffc8e0), hex(0xd8f0a8)][k % 6];
    let t = [hex(0xe8504c), hex(0x2f9f78), hex(0xf09a28), hex(0x4a78e0), hex(0xd8589c), hex(0x5aa838)][k % 6];
    let mut g = Geo::new();
    let h = 4.6 + 1.6 * dice(k + 5);
    g.tex(if k.is_multiple_of(4) { Tex::Brick } else { Tex::Concrete }).block(Vec3::new(0.0, h / 2.0, 0.0), Vec3::new(2.45, h / 2.0, 0.6), c);
    // Tejado a dos aguas con buhardilla o chimenea.
    g.tex(Tex::Brick).prism(&[Vec2::new(-1.6, 0.0), Vec2::new(1.1, 0.0), Vec2::new(-0.25, 1.5)], 5.2, Transform::from_xyz(0.0, h + 0.12, 0.0).with_rotation(Quat::from_rotation_y(-FRAC_PI_2)), mix(t, hex(0xe8906a), 0.5));
    if k.is_multiple_of(3) {
        g.tex(Tex::Masonry).block(Vec3::new(1.4, h + 1.2, -0.2), Vec3::new(0.28, 0.75, 0.28), hex(0xe0c8b0)).block(Vec3::new(1.4, h + 1.98, -0.2), Vec3::new(0.35, 0.07, 0.35), hex(0xc0a088));
    } else {
        g.tex(Tex::Concrete).block(Vec3::new(-0.7, h + 0.75, 0.45), Vec3::new(0.55, 0.55, 0.4), c);
        g.tex(Tex::Lamp).block(Vec3::new(-0.7, h + 0.75, 0.87), Vec3::new(0.32, 0.34, 0.02), hex(0xffe3a0));
        g.tex(Tex::Tiles).prism(&[Vec2::new(-0.72, 0.0), Vec2::new(0.72, 0.0), Vec2::new(0.0, 0.6)], 1.1, xyz(-0.7, h + 1.3, 0.4), t);
    }
    g.tex(Tex::Wood).rounded_box(Vec3::new(0.0, h, 0.1), Vec3::new(2.6, 0.14, 0.75), 0.05, CREAM);
    // Escaparate con luz y género.
    g.rounded_box(Vec3::new(-0.6, 1.25, 0.62), Vec3::new(1.5, 0.92, 0.07), 0.05, darken(t, 0.2));
    g.tex(Tex::Lamp).block(Vec3::new(-0.6, 1.25, 0.67), Vec3::new(1.36, 0.78, 0.04), hex(0xfff0c8));
    for j in 0..5usize {
        let x = -1.65 + 0.52 * j as f32;
        match k % 3 {
            0 => { g.tex(Tex::Plain).ball(Vec3::new(x, 0.78, 0.8), 0.2, PLAYER_COLORS[(j + k) % 8]); }
            1 => { g.append(&gift(Vec3::splat(0.18), PLAYER_COLORS[(j + k) % 8], CREAM), xyz(x, 0.56, 0.82)); }
            _ => { g.tex(Tex::Cloth).lathe(Vec3::new(x, 0.56, 0.8), &[(0.14, 0.0), (0.18, 0.2), (0.07, 0.42), (0.0, 0.44)], 14, PLAYER_COLORS[(j + k) % 8]); }
        }
    }
    g.tex(Tex::Wood).rounded_box(Vec3::new(1.65, 1.1, 0.62), Vec3::new(0.52, 1.1, 0.08), 0.05, t).tex(Tex::Plain).ball(Vec3::new(1.3, 1.1, 0.74), 0.06, GOLD);
    for j in 0..10 {
        let x = -2.25 + 0.5 * j as f32;
        g.tex(Tex::Cloth).block_q(Vec3::new(x, 2.6, 1.15), Quat::from_rotation_x(0.42), Vec3::new(0.25, 0.04, 0.72), if j % 2 == 0 { t } else { Color::WHITE });
        g.ellipsoid(Vec3::new(x, 2.28, 1.78), Vec3::new(0.25, 0.13, 0.04), if j % 2 == 0 { t } else { Color::WHITE });
    }
    for x in [-1.3f32, 0.0, 1.3] {
        g.tex(Tex::Wood).rounded_box(Vec3::new(x, 3.6, 0.6), Vec3::new(0.42, 0.55, 0.06), 0.04, CREAM);
        g.tex(Tex::Lamp).block(Vec3::new(x, 3.6, 0.65), Vec3::new(0.33, 0.45, 0.03), hex(0xffe3a0));
        g.append(&props::flowers(PLAYER_COLORS[(k + 3) % 8], x), put(x, 3.02, 0.8, 0.0, 0.7));
    }
    g
}

/// Gato rechoncho sentado; vigila desde las jardineras.
fn cat(c: Color) -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Hair).ellipsoid(Vec3::Y * 0.22, Vec3::new(0.17, 0.23, 0.19), c).ball(Vec3::new(0.0, 0.52, 0.06), 0.16, c).tube(&[Vec3::new(0.1, 0.06, -0.15), Vec3::new(0.3, 0.05, -0.05), Vec3::new(0.28, 0.08, 0.18)], 0.045, darken(c, 0.15));
    g.ellipsoid(Vec3::new(0.0, 0.2, 0.12), Vec3::new(0.1, 0.15, 0.1), CREAM);
    for s in [-1.0f32, 1.0] {
        g.tex(Tex::Hair).cone(Vec3::new(s * 0.095, 0.62, 0.05), 0.06, 0.13, c).tex(Tex::Plain).ball(Vec3::new(s * 0.06, 0.55, 0.2), 0.025, COAL);
    }
    g.ball(Vec3::new(0.0, 0.5, 0.215), 0.02, PINK);
    g
}

fn scenery(kit: &mut Kit) -> Vec<Entity> {
    let set = kit.scenery("delivery_duel", 0, || {
        let mut g = Geo::new();
        let end = -LENGTH - 14.0;
        let (mid, half) = ((14.0 + end) / 2.0, (14.0 - end) / 2.0);
        g.tex(Tex::Cobble).block(Vec3::new(0.0, -0.1, mid), Vec3::new(3.9, 0.1, half), hex(0xe2cdb4));
        for s in [-1.0f32, 1.0] {
            g.tex(Tex::Tiles).block(Vec3::new(s * 6.0, -0.02, mid), Vec3::new(2.1, 0.16, half), hex(0xd8c8b8));
            g.tex(Tex::Masonry).block(Vec3::new(s * 3.95, 0.02, mid), Vec3::new(0.12, 0.14, half), CREAM);
            for k in 0..17usize {
                let z = 8.0 - 5.35 * k as f32;
                g.append(&shop(k * 2 + (s > 0.0) as usize), put(s * 8.4, 0.0, z, -s * FRAC_PI_2, 1.0));
                if k % 2 == 0 {
                    g.append(&lamp_post(), xyz(s * 4.5, 0.1, z - 2.6));
                } else {
                    let at = Vec3::new(s * 4.6, 0.14, z - 2.6);
                    g.tex(Tex::Wood).rounded_box(at + Vec3::Y * 0.3, Vec3::new(0.34, 0.3, 0.8), 0.05, OAK);
                    g.append(&props::bush(hex(0x5fbf54), k as f32), Transform::from_translation(at + Vec3::Y * 0.5).with_scale(Vec3::splat(0.6)));
                    g.append(&props::flowers(PLAYER_COLORS[k % 8], k as f32), Transform::from_translation(at + Vec3::Y * 0.75));
                }
                if k % 4 == 1 {
                    g.append(&cat([hex(0xf0a050), hex(0x5a5a6a), hex(0xf4e6d4)][k % 3]), put(s * 4.6, 0.72, z - 1.95, -s * 0.9, 1.1));
                }
                if k % 4 == 2 {
                    g.append(&bicycle(), put(s * 5.3, 0.14, z + 0.4, s * 0.25 + FRAC_PI_2, 1.0));
                }
                if k % 3 == 1 {
                    g.append(&bench(), put(s * 5.6, 0.12, z - 1.0, -s * FRAC_PI_2, 0.9));
                }
            }
        }
        for k in 0..15usize {
            let z = -3.0 - 4.8 * k as f32;
            g.append(&cone(), xyz(0.12 * (k as f32 * 2.0).sin(), 0.0, z));
            g.tex(Tex::Plain).block(Vec3::new(0.0, 0.006, z - 2.4), Vec3::new(0.06, 0.006, 0.9), Color::WHITE);
            if k % 3 == 0 {
                let y = 5.9;
                bunting(&mut g, Vec3::new(-7.8, y, z), Vec3::new(7.8, y, z), 0.9);
            }
            for (j, x) in [-3.4f32, 3.4].into_iter().enumerate() {
                if (k + j) % 3 == 0 {
                    g.append(&crate_box(0.6, Some([hex(0xe8504c), hex(0xf0b040), hex(0x5aa838)][k % 3])), put(x, 0.0, z, 0.3 * k as f32, 1.0));
                }
            }
        }
        checkers(&mut g, Vec3::new(0.0, 0.02, -LENGTH), 12, 2, 0.6);
        g.append(&finish_arch(8.2, 4.8), xyz(0.0, 0.0, -LENGTH));
        g.append(&house(7.0, 8.0, hex(0xffd7a8), 8), xyz(0.0, 0.0, end));
        // Por detrás de la salida, la plaza de la que vienen: se ve en el plano de entrada.
        for (k, x) in [-5.4f32, 0.0, 5.4].into_iter().enumerate() {
            g.append(&house(5.2, 6.0 + 1.6 * dice(k + 3), [hex(0xffc2dc), hex(0xffe08a), hex(0xaee0c8)][k], k + 4), put(x, 0.0, 15.0, PI, 1.0));
            g.append(&props::tree(mix(hex(0x5cb850), hex(0xa4d85c), dice(k)), k as f32), put(x + 2.7, 0.0, 12.6, k as f32, 1.1));
        }
        g.append(&stand(3.2, 2, 14), put(-5.6, 0.1, -LENGTH - 2.8, 1.2, 1.0));
        g.append(&stand(3.2, 2, 44), put(5.6, 0.1, -LENGTH - 2.8, -1.2, 1.0));
        ground(&mut g, Tex::Grass, -0.25, 120.0, hex(0x8ad46a));
        g
    });
    let mut kids = vec![set];
    // Ropa tendida de lado a lado, que se mece, y palomas que cruzan la calle.
    for k in 0..6usize {
        let z = -9.0 - 11.5 * k as f32;
        let mut w = Geo::new();
        w.tex(Tex::Cloth).capsule(Vec3::X * -7.6, Vec3::X * 7.6, 0.02, 0.02, CREAM);
        for j in 0..9usize {
            let (x, c) = (-5.6 + 1.4 * j as f32, PLAYER_COLORS[(j * 3 + k) % 8]);
            match (j + k) % 3 {
                0 => { w.rounded_box(Vec3::new(x, -0.42, 0.0), Vec3::new(0.3, 0.4, 0.03), 0.02, lighten(c, 0.35)); }
                1 => { w.rounded_box(Vec3::new(x, -0.36, 0.0), Vec3::new(0.26, 0.32, 0.04), 0.03, c).rounded_box(Vec3::new(x, -0.14, 0.0), Vec3::new(0.46, 0.11, 0.04), 0.03, c); }
                _ => { w.capsule(Vec3::new(x - 0.12, -0.05, 0.0), Vec3::new(x - 0.12, -0.45, 0.02), 0.06, 0.07, c).capsule(Vec3::new(x + 0.12, -0.05, 0.0), Vec3::new(x + 0.12, -0.45, 0.02), 0.06, 0.07, c); }
            }
        }
        let e = kit.toy(w, xyz(0.0, 6.3, z));
        kit.commands.entity(e).insert(Sway { base: Quat::IDENTITY, axis: Vec3::X, amp: 0.2, speed: 1.5, phase: k as f32 * 1.3 });
        kids.push(e);
        let b = kit.toy(gull(), put(-5.0 + 2.0 * k as f32, 4.2 + 0.8 * dice(k), z - 4.0, 0.0, 0.6));
        kit.commands.entity(b).insert(Cross { velocity: Vec3::X * (1.6 + dice(k + 5)), limit: 8.0 });
        kids.push(b);
    }
    for (k, x) in [-9.0f32, 12.0].into_iter().enumerate() {
        let e = kit.toy(blimp([hex(0xff7a5a), hex(0x4fb0e8)][k]), xyz(x, 15.0 + 3.0 * k as f32, -LENGTH - 24.0).with_scale(Vec3::splat(2.0)));
        kit.commands.entity(e).insert(Cross { velocity: Vec3::X * [0.8, -0.6][k], limit: 30.0 });
        kids.push(e);
    }
    kids.extend(crate::sky::spawn(kit, hex(0xc4eaff), hex(0x2f90f0)));
    kids
}

fn setup(mut kit: Kit, session: Res<Session>, lobby: Res<Lobby>, run: Res<Run>, mut rig: ResMut<CameraRig>) {
    let root = scene_root(&mut kit);
    let pair = run.duelists();
    let mut kids = scenery(&mut kit);
    let mut boxes: [Vec<Entity>; 2] = default();
    let piles = [0usize, 1].map(|k| kit.root(xyz(lane(k), 0.98, -0.52)));
    for (k, i) in pair.into_iter().enumerate() {
        let e = player(&mut kit, &session, i, put(lane(k), 0.0, 0.0, PI, 1.05), Anim::Carry);
        // El nombre va por encima de la torre.
        name_over(&mut kit, e, i, &session, 4.0);
        kids.push(e);
        for j in 0..BOXES {
            let b = kit.toy(parcel(j, PLAYER_COLORS[i]), xyz(0.0, 0.38 * j as f32, 0.0));
            boxes[k].push(b);
        }
        kit.adopt(piles[k], &boxes[k]);
        kids.push(piles[k]);
    }
    // El público espera en la meta.
    kids.extend(audience(&mut kit, &session, pair, |k| {
        let s = if k % 2 == 0 { -1.0 } else { 1.0 };
        put(s * (4.5 + 0.1 * (k / 2) as f32), 0.14, -LENGTH + 2.0 + 1.3 * (k / 2) as f32, -s * 0.9, 1.0)
    }));
    kit.adopt(root, &kids);
    let (eye, look, fov) = chase(0.0);
    rig.cut_to(eye, look, fov);
    // De frente, viéndoles sudar tras las cajas, y media vuelta hasta la espalda.
    opening(&mut kit, &rig, vec![(Vec3::new(0.5, 1.2, -6.4), Vec3::new(0.0, 1.9, 0.0), 0.62), (Vec3::new(5.0, 2.4, -2.4), Vec3::new(0.0, 1.7, 0.0), 0.66), (Vec3::new(4.0, 3.2, 4.4), Vec3::new(0.0, 1.6, -1.0), 0.64)], 0.0);
    let level = lobby.difficulty;
    let nerve = [0, 1].map(|_| (gauss(by_level(level, [0.5, 0.66, 0.8]), 0.05).clamp(0.3, 0.92), gauss(by_level(level, [0.12, 0.1, 0.05]), 0.03).max(0.01)));
    kit.commands.insert_resource(Street { pair, run: default(), nerve, going: [true; 2], piles, boxes, done: [None; 2], ended: None });
}

/// Cámara de persecución: a la altura de las torres, para ver cómo se vencen.
fn chase(z: f32) -> (Vec3, Vec3, f32) {
    (Vec3::new(0.0, 3.4, 7.2 - z), Vec3::new(0.0, 1.95, -3.0 - z), 0.64)
}

/// Baches del suelo: iguales para los dos.
fn bumps(z: f32) -> f32 {
    0.5 + 0.5 * (z * 0.9).sin() * (z * 0.37 + 1.0).cos()
}

fn play(mut kit: Kit, mut table: Table, mut s: ResMut<Street>, mut actors: Query<(&Actor, &mut Transform, &mut AvatarAnim)>, mut tf: Query<&mut Transform, Without<Actor>>) {
    let s = &mut *s;
    let (n, t, dt, level) = (table.n(), table.t(), table.dt(), table.level());
    let live = s.ended.is_none();
    for k in 0..2 {
        let i = s.pair[k];
        let lean = s.run[k].lean;
        let hold = if table.bot(i) {
            let (max, min) = s.nerve[k];
            if s.going[k] && lean > max || !s.going[k] && lean <= min {
                s.going[k] = !s.going[k];
                // Con los nervios, cada vez apura un poco distinto; a veces, demasiado.
                s.nerve[k].0 = gauss(by_level(level, [0.5, 0.66, 0.8]), by_level(level, [0.2, 0.13, 0.08])).clamp(0.25, 1.1);
            }
            s.going[k]
        } else {
            table.holding(i)
        };
        if s.done[k].is_some() || !live {
            s.run[k].speed *= 1.0 - 2.5 * dt;
            s.run[k].z += s.run[k].speed * dt;
            s.run[k].lean = (s.run[k].lean - dt).max(0.0);
            continue;
        }
        let at = Vec3::new(lane(k), 0.0, -s.run[k].z);
        if s.run[k].step(hold, bumps(s.run[k].z), t, dt) {
            s.going[k] = true;
            sfx(&mut kit.commands, Sfx::Crumble);
            pop_text(&mut kit, at + Vec3::Y * 3.0, "¡Las cajas!", 38.0, TEAM[0], 1.3);
            jolt(&mut kit, i);
            for j in 0..BOXES {
                let e = kit.toy(parcel(j, PLAYER_COLORS[i]), Transform::from_translation(at + Vec3::new(0.0, 1.2 + 0.38 * j as f32, -0.5)));
                kit.commands.entity(e).insert((Debris { velocity: Vec3::new(rand::random_range(-1.6..1.6), 1.0, -1.0 - 0.7 * j as f32), spin: Vec3::new(-3.0, 1.0, 2.0) * rand::random::<f32>(), floor: Some(0.0) }, Ttl(PICKUP - 0.1)));
                loose(&mut kit, e);
            }
        }
        if s.run[k].z >= LENGTH {
            s.done[k] = Some(t);
            hooray(&mut kit, Vec3::new(lane(k), 3.2, -LENGTH));
        }
    }
    if live && (s.done.iter().any(Option::is_some) || t > LIMIT) {
        s.ended = Some(t);
        sfx(&mut kit.commands, Sfx::Fanfare);
    }
    let z = [s.run[0].z, s.run[1].z];
    let winner = match s.done {
        [Some(_), None] => Some(0),
        [None, Some(_)] => Some(1),
        _ => (z[0] != z[1]).then_some((z[1] > z[0]) as usize),
    };
    for (a, mut p, mut anim) in &mut actors {
        let Some(k) = s.pair.iter().position(|i| *i == a.0) else { continue };
        let r = &s.run[k];
        let down = t < r.down;
        p.translation = Vec3::new(lane(k), 0.0, -r.z);
        let over = s.ended.is_some_and(|e| t > e + 0.8);
        p.rotation = Quat::from_rotation_y(if over { 0.0 } else { PI });
        anim.play(if over {
            if winner.is_none_or(|w| w == k) { Anim::Party } else { Anim::Sad }
        } else if down {
            if r.down - t > PICKUP - 0.5 { Anim::Shock } else { Anim::Pump }
        } else {
            Anim::Carry
        });
        if let Ok(mut q) = tf.get_mut(s.piles[k]) {
            // La torre va delante, en los brazos: se vence hacia un lado y hacia delante.
            q.translation = p.translation + if over { Vec3::new(lane(k).signum() * 1.0, 0.0, 0.3) } else { Vec3::new(0.0, 0.98 + 0.03 * (r.z * 5.0).sin(), -0.52) };
            q.scale = if down { HIDDEN } else { Vec3::ONE };
        }
        for (j, e) in s.boxes[k].iter().enumerate() {
            if let Ok(mut q) = tf.get_mut(*e) {
                let bend = (j as f32 / BOXES as f32).powf(1.6);
                let way = if k == 0 { -1.0 } else { 1.0 };
                let wobble = 0.05 * r.lean * (t * 11.0 + j as f32).sin();
                q.translation = Vec3::new(way * 0.95 * r.lean * bend + wobble, 0.38 * j as f32, -0.45 * r.lean * bend);
                q.rotation = Quat::from_rotation_z(-way * 0.5 * r.lean * bend) * Quat::from_rotation_y(0.15 * (j as f32 * 2.0).sin());
            }
        }
    }
    let (first, second) = (z[0].max(z[1]).min(LENGTH + 1.0), z[0].min(z[1]));
    let focus = (first * 0.6 + second * 0.4).max(first - 4.5);
    if let (Some(_), Some(w)) = (s.ended, winner) {
        // Quien gana suelta la torre, se gira y lo celebra a cámara.
        let at = Vec3::new(lane(w), 1.4, -z[w]);
        table.rig.speed = 1.7;
        table.rig.aim(at + Vec3::new(-lane(w).signum() * 2.2, 0.9, 5.6), at, 0.6);
    } else {
        let (eye, look, fov) = chase(focus);
        table.rig.speed = 5.0;
        table.rig.aim(eye, look, fov);
    }
    table.clock(match (s.ended, winner) {
        (Some(_), Some(w)) => format!("¡Gana {}!", table.session.name(s.pair[w])),
        (Some(_), None) => "¡Empate!".into(),
        _ => format!("Faltan {} m", (LENGTH - z[0].max(z[1])).max(0.0).ceil()),
    });
    for i in 0..n {
        let Some(k) = s.pair.iter().position(|p| *p == i) else {
            table.score(i, "Animando");
            table.button(i, "¡Anima a los duelistas!", false);
            continue;
        };
        let r = &s.run[k];
        let down = t < r.down;
        table.score(i, format!("{} m", r.z.min(LENGTH) as u32));
        let text = if !live || s.done[k].is_some() { "¡Mira la tele!" } else if down { "¡A recoger! Qué desastre…" } else if r.lean > 0.65 { "¡SUELTA, que se cae!" } else { "Mantén para correr, suelta para equilibrar" };
        table.pad(i, text, live && !down && s.done[k].is_none(), Pad::Hold { label: "¡CORRE!".into() });
    }
    if s.ended.is_some_and(|e| t > e + 2.8) {
        for k in 0..2 {
            if let Some(d) = s.done[k] {
                table.record(s.pair[k], d);
            }
        }
        let detail = [0usize, 1].map(|k| s.done[k].map_or(format!("{} de {} m", z[k] as u32, LENGTH as u32), |d| format!("{} s", decimal(d, 1))));
        table.run.finish(duel(n, s.pair, winner, detail));
    }
}

pub fn miniature(kit: &mut Kit, kids: &mut Vec<Entity>) -> (Vec3, Vec3, f32, Color) {
    kids.extend(scenery(kit));
    // De perfil, para que se les vea la cara de apuro junto a la torre.
    for k in 0..2usize {
        let way = k as f32 * 2.0 - 1.0;
        let at = Vec3::new(way * 2.75, 0.0, 0.6);
        kids.push(kit.avatar_playing(&dressed(k, [6, 1][k]), put(at.x, 0.0, at.z, -way * 0.95, 1.3), Anim::Carry, 0.4 + k as f32));
        for j in 0..BOXES {
            let bend = (j as f32 / BOXES as f32).powf(1.6) * [0.25, 0.75][k];
            kids.push(kit.toy(parcel(j, PLAYER_COLORS[k]), Transform::from_translation(at + Vec3::new(-way * (0.78 - 0.9 * bend), 1.12 + 0.4 * j as f32, 0.42)).with_rotation(Quat::from_rotation_z(-way * 0.45 * bend) * Quat::from_rotation_y(-way * 0.5)).with_scale(Vec3::splat(1.05))));
        }
    }
    (Vec3::new(0.0, 2.3, 7.9), Vec3::new(0.0, 1.85, 0.0), 0.62, hex(0xffb070))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Corre hasta que la torre se inclina `max` y suelta hasta que baja a `min`.
    fn time(max: f32, min: f32) -> (f32, u32) {
        let mut r = Runner::default();
        let (mut t, mut go) = (0.0, true);
        while r.z < LENGTH && t < 200.0 {
            if go && r.lean > max || !go && r.lean < min {
                go = !go;
            }
            r.step(go, bumps(r.z), t, 0.02);
            t += 0.02;
        }
        (t, r.falls)
    }

    #[test]
    fn holding_all_the_time_drops_the_boxes() {
        let (greedy, falls) = time(9.0, 0.0);
        let (careful, none) = time(0.75, 0.08);
        let (slow, _) = time(0.15, 0.05);
        assert!(falls > 2 && none == 0, "{falls} {none}");
        assert!(careful < greedy && careful < slow, "{careful} {greedy} {slow}");
        assert!(careful < 32.0 && slow < LIMIT, "{careful} {slow}");
    }

    #[test]
    fn a_fall_costs_two_seconds() {
        let mut r = Runner { lean: 0.999, z: 10.0, speed: RUN, ..default() };
        assert!(r.step(true, 1.0, 5.0, 0.02));
        let z = r.z;
        assert!(!r.step(true, 1.0, 6.9, 0.02) && r.z == z && r.falls == 1);
        r.step(true, 1.0, 7.05, 0.02);
        assert!(r.z > z);
    }
}
