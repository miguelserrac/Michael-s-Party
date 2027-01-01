//! Salto a la comba: dos combas gigantes, dos máquinas simpáticas y tres corazones.

use std::f32::consts::TAU;

use super::decor::*;
use super::shared::*;
use super::table::*;
use super::*;
use crate::avatar::{Anim, AvatarAnim};
use crate::booth::dressed;
use crate::props;
use crate::sky::Look;
use crate::textures::Tex;

/// La verbena, con el sol ya bajo y los farolillos encendidos.
pub const LOOK: Look = Look {
    sun: hex(0xffc890),
    lux: 8_600.0,
    ambient: hex(0xd9c4ff),
    brightness: 880.0,
    haze: hex(0xf7a98c),
    fog: (28.0, 120.0),
    ..Look::SUNSET
};

const SECONDS: f32 = 30.0;
const HEARTS: usize = 3;
/// Tamaño de los corazones que flotan sobre cada equipo.
const HEART: f32 = 0.56;
/// Lo que dura un salto y a partir de cuándo libra la comba.
const AIR: f32 = 0.52;
const LIFT: f32 = 0.05;
const TOP: f32 = 1.05;
/// Media comba, altura de su eje y radio.
const SPAN: f32 = 2.75;
const AXIS: f32 = 1.5;
const RADIUS: f32 = 1.46;

/// Vueltas por segundo: acelera y, a ratos, cambia de ritmo.
fn spin(t: f32) -> f32 {
    let base = 0.56 + 0.5 * (t / SECONDS).min(1.0);
    base * (1.0 + 0.16 * (t * 0.75).sin() * (t / 8.0).min(1.0))
}

/// Un equipo saltando, sin escena.
#[derive(Clone, Debug)]
struct Squad {
    hearts: usize,
    /// Pasadas limpias.
    clean: u32,
}

impl Squad {
    /// La comba pasa por el suelo. Por muchos que tropiecen, se pierde un corazón como mucho.
    fn pass(&mut self, airborne: &[bool]) -> bool {
        let ok = airborne.iter().all(|a| *a);
        if ok {
            self.clean += 1;
        } else {
            self.hearts = self.hearts.saturating_sub(1);
        }
        ok
    }
}

/// Quién gana: más corazones y, a igualdad, más saltos limpios.
fn winner(s: &[Squad; 2]) -> Option<usize> {
    let k = |s: &Squad| (s.hearts, s.clean);
    (k(&s[0]) != k(&s[1])).then(|| (k(&s[1]) > k(&s[0])) as usize)
}

/// Con alguien más que pueda tropezar, el equipo grande salta una pizca más.
fn hang(teams: &Teams, side: usize) -> f32 {
    AIR + if teams.members(side).len() > teams.members(1 - side).len() { 0.04 } else { 0.0 }
}

#[derive(Resource)]
struct Yard {
    teams: Teams,
    squads: [Squad; 2],
    /// Vueltas dadas: la comba toca el suelo en cada número entero.
    turns: f32,
    jumped: Vec<f32>,
    tripped: Vec<f32>,
    /// Cuándo saltará cada CPU para la próxima pasada.
    plan: Vec<Option<f32>>,
    ropes: [Entity; 2],
    shades: [Entity; 2],
    cranks: [[Entity; 2]; 2],
    hearts: [Vec<Entity>; 2],
    ended: Option<f32>,
}

fn center(side: usize) -> f32 {
    (side as f32 * 2.0 - 1.0) * 3.9
}

pub fn plugin(app: &mut App) {
    install(app, MinigameId::JumpRope, setup, play);
}

/// Máquina que da a la comba: cuerpo redondo, cara contenta y ruedas.
fn machine(c: Color) -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Metal).lathe(Vec3::ZERO, &[(0.5, 0.0), (0.55, 0.12), (0.46, 0.3), (0.46, 1.9), (0.36, 2.2), (0.0, 2.32)], 26, c);
    g.torus(Vec3::Y * 0.42, 0.48, 0.05, CREAM).torus(Vec3::Y * 1.86, 0.48, 0.05, CREAM);
    for s in [-1.0f32, 1.0] {
        g.tex(Tex::Plain).ellipsoid(Vec3::new(s * 0.17, 1.62, 0.43), Vec3::new(0.12, 0.15, 0.07), Color::WHITE).ball(Vec3::new(s * 0.16, 1.61, 0.49), 0.055, COAL);
        g.ellipsoid(Vec3::new(s * 0.28, 1.4, 0.4), Vec3::new(0.07, 0.04, 0.04), hex(0xff9aa8));
    }
    let smile: Vec<Vec3> = (0..=8).map(|k| { let x = -0.15 + k as f32 * 0.0375; Vec3::new(x, 1.3 + 3.0 * x * x, 0.48) }).collect();
    g.tube(&smile, 0.022, COAL);
    g.tex(Tex::Metal).capsule(Vec3::Y * 2.3, Vec3::Y * 2.6, 0.03, 0.03, hex(0x8a92aa)).tex(Tex::Lamp).ball(Vec3::Y * 2.68, 0.11, GOLD);
    for k in 0..3 {
        g.tex(Tex::Lamp).ball(Vec3::new(-0.16 + 0.16 * k as f32, 0.95, 0.46), 0.055, four(k));
    }
    g
}

/// Comba en arco entre las dos máquinas, girando sobre X. En reposo cuelga hacia abajo.
fn rope(c: Color) -> Geo {
    let mut g = Geo::new();
    let line: Vec<Vec3> = (0..=30)
        .map(|k| {
            let u = k as f32 / 15.0 - 1.0;
            Vec3::new(u * SPAN, -RADIUS * (1.0 - u.powi(4)).powf(0.7), 0.0)
        })
        .collect();
    g.tex(Tex::Cloth).tube(&line, 0.07, c);
    for k in (2..29).step_by(3) {
        let d = (line[k + 1] - line[k - 1]).normalize();
        g.tex(Tex::Plain).torus_oriented(line[k], Quat::from_rotation_arc(Vec3::Y, d), 0.075, 0.03, Color::WHITE);
    }
    g
}

/// Farolillo de papel, colgado de su origen.
fn lantern(c: Color) -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Cloth).capsule(Vec3::ZERO, Vec3::Y * -0.3, 0.012, 0.012, COAL);
    g.tex(Tex::Lamp).lathe(Vec3::Y * -0.9, &[(0.1, 0.0), (0.25, 0.12), (0.3, 0.3), (0.25, 0.48), (0.1, 0.6)], 18, c);
    for y in [-0.3f32, -0.91] {
        g.tex(Tex::Wood).cylinder(Vec3::Y * y, 0.12, 0.05, 0.01, COAL);
    }
    for k in 0..3 {
        g.tex(Tex::Cloth).torus(Vec3::Y * (-0.78 + 0.18 * k as f32), 0.27 + 0.03 * (k % 2) as f32, 0.012, darken(c, 0.25));
    }
    g
}

/// Puesto de feria con toldo a rayas y género en el mostrador.
fn stall(c: Color, seed: usize) -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Wood).rounded_box(Vec3::new(0.0, 0.5, 0.0), Vec3::new(1.35, 0.5, 0.45), 0.05, OAK);
    g.tex(Tex::Cloth).block(Vec3::new(0.0, 0.5, 0.47), Vec3::new(1.2, 0.36, 0.015), mix(c, Color::WHITE, 0.2));
    g.append(&star(0.24, CREAM), xyz(0.0, 0.5, 0.52));
    for s in [-1.0f32, 1.0] {
        g.tex(Tex::Wood).capsule(Vec3::new(s * 1.3, 0.0, 0.4), Vec3::new(s * 1.3, 2.3, 0.4), 0.05, 0.05, WALNUT).capsule(Vec3::new(s * 1.3, 0.0, -0.8), Vec3::new(s * 1.3, 2.8, -0.8), 0.05, 0.05, WALNUT);
    }
    for k in 0..8 {
        let x = -1.4 + 0.4 * k as f32;
        let col = if k % 2 == 0 { c } else { CREAM };
        g.tex(Tex::Cloth).block_q(Vec3::new(x, 2.55, -0.05), Quat::from_rotation_x(0.36), Vec3::new(0.2, 0.03, 0.9), col);
        g.ellipsoid(Vec3::new(x, 2.2, 0.8), Vec3::new(0.2, 0.17, 0.03), col);
    }
    for k in 0..6usize {
        let x = -1.05 + 0.42 * k as f32;
        match seed % 3 {
            // Manzanas de caramelo, nubes de algodón o molinillos de colores.
            0 => { g.tex(Tex::Plain).ball(Vec3::new(x, 1.16, 0.1), 0.15, hex(0xd8242f)).capsule(Vec3::new(x, 1.26, 0.1), Vec3::new(x, 1.55, 0.1), 0.02, 0.02, CREAM); }
            1 => {
                g.tex(Tex::Plain).capsule(Vec3::new(x, 1.0, 0.1), Vec3::new(x, 1.35, 0.1), 0.025, 0.025, CREAM);
                for j in 0..4 {
                    g.tex(Tex::Hair).ball(Vec3::new(x + 0.07 * (j as f32 * 2.0).cos(), 1.48 + 0.07 * j as f32, 0.1 + 0.05 * (j as f32 * 2.0).sin()), 0.15, [hex(0xffb3d9), hex(0xa8dcff)][k % 2]);
                }
            }
            _ => { g.append(&star(0.2, PLAYER_COLORS[k]), xyz(x, 1.5, 0.1)); g.tex(Tex::Wood).capsule(Vec3::new(x, 1.0, 0.1), Vec3::new(x, 1.45, 0.08), 0.02, 0.02, OAK); }
        }
    }
    g.tex(Tex::Lamp).ball(Vec3::new(0.0, 2.15, 0.2), 0.12, hex(0xffe2a0));
    g
}

fn scenery(kit: &mut Kit) -> Vec<Entity> {
    let set = kit.scenery("jump_rope", 0, || {
        let mut g = Geo::new();
        g.tex(Tex::Grass).disc(Vec3::Y * -0.13, 70.0, hex(0x86b85a));
        // Plaza de adoquín con una rosa de colores en el centro y charquitos de luz.
        g.tex(Tex::Cobble).cylinder(Vec3::Y * -0.2, 14.0, 0.2, 0.05, hex(0xe8c4a4));
        g.tex(Tex::Tiles).surface(72, 2, true, |u, v| {
            let a = -u * TAU;
            Vec3::new(a.cos() * (9.6 - 0.5 * v) , 0.008, 1.2 + a.sin() * (4.9 - 0.5 * v))
        }, |p, _| if ((p.x.atan2(p.z) * 11.5) as i32) % 2 == 0 { hex(0xd8694a) } else { hex(0xffe0ac) });
        for (k, c) in TEAM.into_iter().enumerate() {
            // Lona de cada equipo, con su cenefa.
            let x = center(k);
            g.tex(Tex::Cloth).rounded_box(Vec3::new(x, 0.0, 0.0), Vec3::new(SPAN + 0.3, 0.025, 1.6), 0.02, mix(c, Color::WHITE, 0.72));
            g.block(Vec3::new(x, 0.022, 0.0), Vec3::new(SPAN + 0.12, 0.012, 1.42), mix(c, Color::WHITE, 0.18));
            for j in 0..12 {
                for z in [-1.12f32, 1.12] {
                    g.append(&star(0.13, mix(c, Color::WHITE, 0.72)), Transform::from_xyz(x - SPAN + 0.23 + 0.46 * j as f32, 0.036, z).with_rotation(Quat::from_rotation_x(-TAU / 4.0)).with_scale(Vec3::new(1.0, 1.0, 0.1)));
                }
            }
            for s in [-1.0f32, 1.0] {
                g.append(&machine(c), xyz(x + s * (SPAN + 0.62), 0.0, 0.0));
            }
        }
        // Casas de la plaza en media luna y una torre con reloj.
        for k in 0..7usize {
            let c = [hex(0xffb39a), hex(0xffe08a), hex(0xaee0c8), hex(0xffd2a8), hex(0xb8ccff), hex(0xffc2dc), hex(0xd8c4ff)][k];
            let a = (k as f32 - 3.0) * 0.3;
            if k == 3 {
                continue;
            }
            g.append(&house(4.3, 5.0 + 1.8 * dice(k + 2), c, k * 5 + 3), put(a.sin() * 17.0, 0.0, 6.0 - a.cos() * 17.0, -a, 1.0));
        }
        g.tex(Tex::Masonry).block(Vec3::new(0.0, 4.6, -12.6), Vec3::new(1.5, 4.6, 1.3), hex(0xf0dcbc)).rounded_box(Vec3::new(0.0, 9.2, -12.6), Vec3::new(1.75, 0.18, 1.55), 0.06, hex(0xd8b48c));
        g.tex(Tex::Tiles).cone(Vec3::new(0.0, 9.3, -12.6), 2.0, 2.5, hex(0x5a7fa8));
        g.tex(Tex::Lamp).disc_z(Vec3::new(0.0, 7.9, -11.27), 0.85, hex(0xfff0c8));
        g.tex(Tex::Wood).torus_oriented(Vec3::new(0.0, 7.9, -11.26), Quat::from_rotation_x(TAU / 4.0), 0.88, 0.09, WALNUT);
        for k in 0..12 {
            let a = k as f32 / 12.0 * TAU;
            g.ball(Vec3::new(a.sin() * 0.68, 7.9 + a.cos() * 0.68, -11.25), 0.05, WALNUT);
        }
        g.capsule(Vec3::new(0.0, 7.9, -11.22), Vec3::new(0.3, 8.2, -11.22), 0.05, 0.04, WALNUT).capsule(Vec3::new(0.0, 7.9, -11.22), Vec3::new(-0.1, 8.5, -11.22), 0.04, 0.03, WALNUT);
        for s in [-1.0f32, 1.0] {
            string_lights(&mut g, Vec3::new(s * 9.6, 5.4, 1.4), Vec3::new(0.0, 7.0, -11.0), 1.3);
            string_lights(&mut g, Vec3::new(s * 9.6, 5.2, -2.6), Vec3::new(0.0, 7.0, -11.0), 1.1);
            bunting(&mut g, Vec3::new(s * 9.6, 5.3, -2.6), Vec3::new(0.0, 7.0, -11.0), 0.7);
            for (k, z) in [-2.6f32, 1.4].into_iter().enumerate() {
                let c = TEAM[(s > 0.0) as usize];
                g.tex(Tex::Wood).capsule(Vec3::new(s * 9.6, 0.0, z), Vec3::new(s * 9.6, 5.5, z), 0.12, 0.09, CREAM);
                for j in 0..9 {
                    g.tex(Tex::Cloth).torus(Vec3::new(s * 9.6, 0.4 + 0.58 * j as f32, z), 0.105, 0.045, c);
                }
                g.append(&props::bush(hex(0x5fbf54), k as f32), put(s * 10.9, -0.1, z + 1.0, k as f32, 1.0));
            }
            g.append(&stand(5.6, 3, 7 + (s > 0.0) as usize * 33), put(s * 4.4, -0.1, -4.3, -s * 0.06, 1.0));
            g.append(&stall([hex(0xf0535a), hex(0x3f9fd8)][(s > 0.0) as usize], (s > 0.0) as usize), put(s * 9.3, 0.0, -5.0, -s * 0.5, 1.1));
            g.append(&lamp_post(), put(s * 1.0, -0.05, -5.6, 0.0, 1.1));
            // Primer plano: jardineras llenas de flores que enmarcan la plaza.
            for k in 0..2 {
                let at = Vec3::new(s * (3.6 + 3.1 * k as f32), 0.0, 5.0 - 0.7 * k as f32);
                g.tex(Tex::Wood).rounded_box(at + Vec3::Y * 0.22, Vec3::new(1.05, 0.24, 0.3), 0.06, WALNUT);
                for j in 0..7usize {
                    let f = at + Vec3::new(-0.84 + 0.28 * j as f32, 0.44, 0.0);
                    g.append(&props::flowers(PLAYER_COLORS[(j * 3 + k) % 8], j as f32), Transform::from_translation(f).with_scale(Vec3::splat(0.95)));
                    g.tex(Tex::Leaf).ellipsoid_res(f + Vec3::Y * 0.05, Vec3::new(0.2, 0.16, 0.2), mix(hex(0x4fa04a), hex(0x93cc55), dice(j)), 10, 6);
                }
            }
            for k in 0..5usize {
                g.append(&props::tree(mix(hex(0x5aa84c), hex(0xf09a50), dice(k + 6)), k as f32), put(s * (13.0 + 4.0 * dice(k)), -0.1, 4.0 - 4.0 * k as f32, k as f32, 1.8));
            }
        }
        g
    });
    let mut kids = vec![set];
    for s in [-1.0f32, 1.0] {
        for k in 0..5usize {
            // Globos que cabecean y farolillos que se mecen con la brisa.
            let at = Vec3::new(s * (8.1 + 0.4 * k as f32), 2.3 + 0.7 * dice(k), -3.3 - 0.2 * k as f32);
            let e = kit.toy(balloon(PLAYER_COLORS[(k * 2 + (s > 0.0) as usize) % 8]), Transform::from_translation(at).with_scale(Vec3::splat(0.62)));
            kit.commands.entity(e).insert(Bob { base: at, amp: 0.12, speed: 1.3 + 0.2 * k as f32, phase: k as f32 * 1.4 });
            kids.push(e);
            let u = (k as f32 + 0.7) / 5.6;
            let p = Vec3::new(s * 9.6, 5.4, 1.4).lerp(Vec3::new(0.0, 7.0, -11.0), u) - Vec3::Y * (1.3 * 4.0 * u * (1.0 - u) + 0.02);
            let e = kit.toy(lantern([hex(0xff8a5a), hex(0xffd36a), hex(0xff8ac0), hex(0x7fe0d0)][k % 4]), Transform::from_translation(p));
            kit.commands.entity(e).insert((Sway { base: Quat::IDENTITY, axis: Vec3::Z, amp: 0.12, speed: 1.6, phase: k as f32 + s }, NotShadowCaster));
            kids.push(e);
        }
        kids.push(lamp(kit, Vec3::new(s * 5.0, 5.4, 2.6), hex(0xffd09a), 620_000.0, 13.0));
    }
    let e = kit.toy(blimp(hex(0xffc93a)), xyz(8.0, 11.5, -34.0).with_scale(Vec3::splat(1.7)));
    kit.commands.entity(e).insert(Cross { velocity: Vec3::X * -0.8, limit: 26.0 });
    kids.push(e);
    kids.extend(flurry(kit, 44, hex(0xffd8a0), Vec3::new(9.0, 6.0, 5.0), 0.16, 0.03));
    kids.extend(crate::sky::spawn(kit, hex(0xffa860), hex(0xc0509c)));
    kids
}

/// Sitio de cada saltador bajo su comba.
fn spot(teams: &Teams, i: usize) -> Vec3 {
    let side = teams.side(i);
    let m = teams.members(side).len();
    Vec3::new(center(side) + row(m, if m > 3 { 0.98 } else { 1.2 })[teams.seat(i)], 0.0, 0.0)
}

fn setup(mut kit: Kit, session: Res<Session>, run: Res<Run>, mut rig: ResMut<CameraRig>) {
    let root = scene_root(&mut kit);
    let n = session.len();
    let teams = run.teams(n);
    let mut kids = scenery(&mut kit);
    let shade = kit.materials.add(StandardMaterial { base_color: Color::srgba(0.12, 0.08, 0.16, 0.45), unlit: true, alpha_mode: AlphaMode::Blend, ..default() });
    let ropes = [0usize, 1].map(|s| kit.toy(rope(darken(TEAM[s], 0.1)), xyz(center(s), AXIS, 0.0)));
    let shades = [0usize, 1].map(|s| {
        let mut g = Geo::new();
        g.block(Vec3::ZERO, Vec3::new(SPAN * 0.92, 0.002, 0.13), Color::WHITE);
        kit.geo(g, &shade, xyz(center(s), 0.05, 0.0))
    });
    let cranks = [0usize, 1].map(|s| {
        [-1.0f32, 1.0].map(|w| {
            let mut g = Geo::new();
            g.tex(Tex::Metal).ball(Vec3::ZERO, 0.15, GOLD).capsule(Vec3::ZERO, Vec3::Y * -0.4, 0.07, 0.06, hex(0x8a92aa));
            kit.toy(g, xyz(center(s) + w * (SPAN + 0.1), AXIS, 0.0))
        })
    });
    let hearts = [0usize, 1].map(|s| hearts(&mut kit, HEARTS, Vec3::new(center(s), 3.95, -0.4), HEART, mix(TEAM[s], Color::WHITE, 0.12)));
    kids.extend(ropes);
    kids.extend(shades);
    kids.extend(cranks.iter().flatten());
    kids.extend(hearts.iter().flatten());
    for i in 0..n {
        let e = player(&mut kit, &session, i, Transform::from_translation(spot(&teams, i)).with_scale(Vec3::splat(0.95)), Anim::Idle);
        team_mark(&mut kit, e, i, teams.side(i), &session, 2.2);
        kids.push(e);
    }
    kit.adopt(root, &kids);
    rig.cut_to(Vec3::new(0.0, 3.5, 11.6), Vec3::new(0.0, 1.95, 0.0), 0.62);
    // De los farolillos a la plaza, rozando la comba.
    opening(&mut kit, &rig, vec![(Vec3::new(-2.0, 6.4, 1.5), Vec3::new(0.5, 6.4, -10.0), 0.6), (Vec3::new(-5.4, 1.5, 5.2), Vec3::new(-2.0, 1.6, 0.0), 0.66), (Vec3::new(3.2, 1.9, 7.6), Vec3::new(2.2, 1.6, 0.0), 0.64)], 0.02);
    let squad = Squad { hearts: HEARTS, clean: 0 };
    kit.commands.insert_resource(Yard {
        teams, squads: [squad.clone(), squad], turns: 0.35, jumped: vec![-9.0; n], tripped: vec![-9.0; n], plan: vec![None; n], ropes, shades, cranks, hearts, ended: None,
    });
}

fn play(mut kit: Kit, mut table: Table, mut s: ResMut<Yard>, mut actors: Query<(&Actor, &mut Transform, &mut AvatarAnim)>, mut tf: Query<&mut Transform, Without<Actor>>) {
    let s = &mut *s;
    let (n, t, dt, level) = (table.n(), table.t(), table.dt(), table.level());
    let live = s.ended.is_none();
    let mut jumps = table.pressed();
    if live {
        // Cada CPU calcula la próxima pasada en cuanto cae de la anterior.
        let left = (1.0 - s.turns.fract()) / spin(t);
        for i in (0..n).filter(|i| table.bot(*i)) {
            match s.plan[i] {
                None if left < 0.6 && t > s.jumped[i] + AIR => {
                    let asleep = rand::random::<f32>() < by_level(level, [0.035, 0.018, 0.007]);
                    s.plan[i] = Some(t + left - AIR * 0.5 + gauss(0.0, by_level(level, [0.085, 0.062, 0.042])) + if asleep { 0.4 } else { 0.0 });
                }
                Some(at) if t >= at => {
                    s.plan[i] = None;
                    jumps.push(i);
                }
                _ => {}
            }
        }
        for i in jumps {
            if t > s.jumped[i] + hang(&s.teams, s.teams.side(i)) + 0.04 {
                s.jumped[i] = t;
                sfx(&mut kit.commands, Sfx::Hop);
            }
        }
        let before = s.turns;
        s.turns += spin(t) * dt;
        if s.turns.floor() > before.floor() {
            for team in 0..2 {
                let all = s.teams.members(team);
                let air = hang(&s.teams, team);
                let up: Vec<bool> = all.iter().map(|i| (LIFT..air - LIFT).contains(&(t - s.jumped[*i]))).collect();
                if s.squads[team].pass(&up) {
                    burst(&mut kit, Vec3::new(center(team), 0.1, 0.3), hex(0xffe9b8), 5, 0.06, 1.4);
                    continue;
                }
                for (i, ok) in all.iter().zip(&up) {
                    if !ok {
                        s.tripped[*i] = t;
                        jolt(&mut kit, *i);
                    }
                }
                sfx(&mut kit.commands, Sfx::Bonk);
                pop_text(&mut kit, Vec3::new(center(team), 2.9, 0.4), "¡Tropezón!", 40.0, TEAM[team], 0.9);
                if let Some(e) = s.hearts[team].get(s.squads[team].hearts) {
                    burst(&mut kit, Vec3::new(center(team) + (s.squads[team].hearts as f32 - 1.0) * HEART * 1.43, 3.95, -0.4), TEAM[team], 14, 0.12, 2.6);
                    if let Ok(mut h) = tf.get_mut(*e) {
                        h.scale = HIDDEN;
                    }
                }
            }
            sfx(&mut kit.commands, Sfx::Whoosh);
        }
        if t >= SECONDS || s.squads.iter().any(|q| q.hearts == 0) {
            s.ended = Some(t);
            sfx(&mut kit.commands, Sfx::Fanfare);
        }
    }
    let won = winner(&s.squads);
    if live && s.ended.is_some() {
        for team in 0..2 {
            if won.is_none_or(|w| w == team) {
                hooray(&mut kit, Vec3::new(center(team), 2.6, 0.4));
            }
        }
        if let Some(w) = won {
            close_up(&mut table.rig, Vec3::new(center(w), 1.5, 0.0), 7.6);
        }
    }
    // Baja por delante, barre el suelo hacia atrás y sube.
    let a = if s.ended.is_some() { 0.0 } else { s.turns.fract() * TAU };
    let q = Quat::from_rotation_x(a);
    for team in 0..2 {
        if let Ok(mut p) = tf.get_mut(s.ropes[team]) {
            p.rotation = q;
        }
        for e in s.cranks[team] {
            if let Ok(mut p) = tf.get_mut(e) {
                p.rotation = q;
            }
        }
        if let Ok(mut p) = tf.get_mut(s.shades[team]) {
            // La sombra se ensancha cuando la comba está arriba: así se ve venir.
            let low = 0.5 + 0.5 * a.cos();
            p.translation.z = (q * Vec3::NEG_Y).z * RADIUS;
            p.scale = Vec3::new(1.0, 1.0, 1.0 + 2.0 * (1.0 - low));
        }
        for (k, e) in s.hearts[team].iter().enumerate() {
            if k < s.squads[team].hearts && let Ok(mut p) = tf.get_mut(*e) {
                p.scale = Vec3::splat(HEART * 0.55 * (1.0 + 0.06 * (t * 5.0 + k as f32).sin()));
            }
        }
    }
    for (a, mut p, mut anim) in &mut actors {
        let i = a.0;
        let team = s.teams.side(i);
        let home = spot(&s.teams, i);
        let air = hang(&s.teams, team);
        let k = (t - s.jumped[i]) / air;
        let trip = t < s.tripped[i] + 0.5;
        p.translation = home + Vec3::Y * if k < 1.0 && live { TOP * 4.0 * k * (1.0 - k) } else { 0.0 };
        anim.play(if s.ended.is_some() {
            if won.is_none_or(|w| w == team) { Anim::Party } else { Anim::Sad }
        } else if trip {
            Anim::Slip
        } else if k < 1.0 {
            Anim::Jump
        } else {
            Anim::Idle
        });
    }
    table.clock(match s.ended {
        Some(_) => won.map_or("¡Empate!".into(), |w| format!("¡Gana el equipo {}!", TEAM_NAME[w].to_lowercase())),
        None => format!("{}", (SECONDS - t).max(0.0).ceil()),
    });
    for i in 0..n {
        let q = &s.squads[s.teams.side(i)];
        table.score(i, format!("{} · {}", match q.hearts { 0 => "Sin vidas".into(), 1 => "1 vida".into(), h => format!("{h} vidas") }, q.clean));
        table.button(i, if live { "Salta justo antes de que llegue la comba" } else { "¡Mira la tele!" }, live);
    }
    if s.ended.is_some_and(|e| t > e + 2.4) {
        (0..n).for_each(|i| table.record(i, s.squads[s.teams.side(i)].clean as f32));
        let detail = [0usize, 1].map(|k| {
            let q = &s.squads[k];
            format!("{} saltos, {}", q.clean, match q.hearts { 0 => "sin corazones".into(), 1 => "1 corazón".into(), h => format!("{h} corazones") })
        });
        table.run.finish(s.teams.outcomes(won, detail));
    }
}

pub fn miniature(kit: &mut Kit, kids: &mut Vec<Entity>) -> (Vec3, Vec3, f32, Color) {
    kids.extend(scenery(kit));
    // La comba pasa por debajo de cuatro pares de pies.
    kids.push(kit.toy(rope(darken(TEAM[0], 0.1)), xyz(center(0), AXIS, 0.0).with_rotation(Quat::from_rotation_x(-0.12))));
    kids.push(kit.toy(rope(darken(TEAM[1], 0.1)), xyz(center(1), AXIS, 0.0).with_rotation(Quat::from_rotation_x(2.7))));
    for (k, x) in row(3, 1.45).into_iter().enumerate() {
        kids.push(kit.avatar_playing(&dressed(k, [0, 5, 1][k]), xyz(center(0) + x, [0.72, 0.95, 0.68][k], 0.0).with_scale(Vec3::splat(1.05)), Anim::Jump, k as f32 * 0.3));
    }
    (Vec3::new(-3.9, 1.7, 6.5), Vec3::new(-3.7, 1.75, 0.0), 0.62, hex(0xffb884))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pass_costs_one_heart_at_most() {
        let mut q = Squad { hearts: 3, clean: 0 };
        assert!(q.pass(&[true; 4]) && q.hearts == 3 && q.clean == 1);
        assert!(!q.pass(&[false; 4]) && q.hearts == 2, "cuatro tropiezos a la vez son uno");
        assert!(!q.pass(&[true, false]) && q.hearts == 1 && q.clean == 1);
        q.pass(&[false]);
        q.pass(&[false]);
        assert_eq!(q.hearts, 0);
    }

    #[test]
    fn hearts_first_then_clean_jumps() {
        let s = |a: (usize, u32), b: (usize, u32)| winner(&[Squad { hearts: a.0, clean: a.1 }, Squad { hearts: b.0, clean: b.1 }]);
        assert_eq!(s((3, 5), (2, 20)), Some(0));
        assert_eq!(s((2, 19), (2, 20)), Some(1));
        assert_eq!(s((2, 20), (2, 20)), None);
    }

    #[test]
    fn there_is_always_time_to_land_between_turns() {
        assert!(spin(SECONDS) > 1.4 * spin(0.0));
        for k in 0..600 {
            assert!(1.0 / spin(k as f32 * 0.05) > AIR + 0.25, "a los {} s", k as f32 * 0.05);
        }
    }
}
