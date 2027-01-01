//! 50/50: tres pisos entre las nubes, rojo o azul, y dos vidas.

use super::decor::*;
use super::shared::{flurry, gull};
use super::rocket_pick::walk;
use super::table::*;
use super::vote::Vote;
use super::*;
use crate::avatar::{Anim, AvatarAnim};
use crate::booth::dressed;
use crate::network::Choice;
use crate::props;
use crate::textures::Tex;

const FLOORS: usize = 3;
const LIVES: u8 = 2;
const THINK: f32 = 6.0;
/// Suspense antes de abrir, y lo que dura la caída hasta el piso siguiente.
const DRUMS: f32 = 1.7;
const DROP: f32 = 2.9;
/// Metros entre pisos.
const STORY: f32 = 8.0;
const WIDE: f32 = 5.4;
const DEEP: f32 = 2.3;

/// Estado de cada jugador: vidas y pisos superados.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Climber {
    lives: u8,
    floors: u8,
}

/// Resuelve un piso: quien no esté en el lado bueno pierde una vida; sin vidas, fuera.
/// Devuelve quiénes han fallado.
fn resolve(all: &mut [Climber], picks: &[Option<u8>], safe: u8) -> Vec<usize> {
    let mut missed = vec![];
    for (i, c) in all.iter_mut().enumerate() {
        if c.lives == 0 {
            continue;
        }
        if picks[i] != Some(safe) {
            c.lives -= 1;
            missed.push(i);
        }
        if c.lives > 0 {
            c.floors += 1;
        }
    }
    missed
}

/// Primero quien conserva más vidas; entre los eliminados, quien llegó más lejos.
fn outcomes(all: &[Climber]) -> Vec<Outcome> {
    places(&all.iter().map(|c| (-(c.lives as i32), -(c.floors as i32))).collect::<Vec<_>>())
        .into_iter()
        .zip(all)
        .map(|(place, c)| Outcome {
            place,
            detail: match c.lives {
                0 => format!("Cayó en el piso {}", c.floors + 1),
                1 => "Llegó con 1 vida".into(),
                l => format!("Llegó con {l} vidas"),
            },
        })
        .collect()
}

#[derive(Clone, Copy, PartialEq)]
enum Stage {
    Vote,
    Drums,
    Fall,
    End,
}

#[derive(Resource)]
struct Tower {
    all: Vec<Climber>,
    vote: Vote,
    floor: usize,
    safe: u8,
    stage: Stage,
    t: f32,
    missed: Vec<usize>,
    /// Desde dónde cae cada uno.
    from: Vec<Vec3>,
    hit: bool,
    beat: u32,
}

#[derive(Component, Clone, Copy)]
enum Part {
    /// Hoja de compuerta: piso, lado y si es la de dentro.
    Hatch(usize, u8, bool),
    /// Nube bajo una compuerta.
    Pad(usize, u8),
    Heart(usize, u8),
    Lamp(usize, u8),
}

pub fn plugin(app: &mut App) {
    install(app, MinigameId::FiftyFifty, setup, play);
}

fn level(floor: usize) -> f32 {
    -(floor as f32) * STORY
}

/// Sitio de cada jugador en un lado (o en el centro, sin decidir).
fn slot(i: usize, n: usize, side: Option<u8>) -> Vec3 {
    let (col, line) = ((i % 4) as f32, (i / 4) as f32);
    let cols = n.min(4) as f32;
    let front = if n > 4 { 0.55 - line * 1.35 } else { 0.0 };
    match side {
        None => Vec3::new((col - (cols - 1.0) / 2.0) * 0.95, 0.0, front),
        Some(k) => Vec3::new(if k == 0 { -1.0 } else { 1.0 } * (0.95 + (if k == 0 { cols - 1.0 - col } else { col }) * 1.1), 0.0, front),
    }
}

/// Tarima flotante: marco de piedra y oro, con sus arcos, y los huecos de las compuertas.
fn deck(f: usize) -> Geo {
    let mut g = Geo::new();
    let stone = hex(0xf3e8d4);
    g.tex(Tex::Masonry);
    for z in [-1.0f32, 1.0] {
        g.rounded_box(Vec3::new(0.0, -0.25, z * (DEEP + 0.32)), Vec3::new(WIDE + 0.75, 0.28, 0.32), 0.06, stone);
    }
    for x in [-1.0f32, 1.0] {
        g.rounded_box(Vec3::new(x * (WIDE + 0.42), -0.25, 0.0), Vec3::new(0.34, 0.28, DEEP + 0.6), 0.06, stone);
    }
    g.tex(Tex::Metal).rounded_box(Vec3::new(0.0, -0.2, 0.0), Vec3::new(0.09, 0.2, DEEP), 0.03, hex(0xf2c14e));
    g.rounded_box(Vec3::new(0.0, 0.0, DEEP + 0.65), Vec3::new(WIDE + 0.7, 0.06, 0.03), 0.02, hex(0xf2c14e));
    // Engranajes de las compuertas.
    for x in [-1.0f32, 1.0] {
        for (r, dx, dy) in [(0.42f32, 0.0, -0.3), (0.28, 0.62, -0.42)] {
            let teeth: Vec<Vec2> = (0..40).map(|k| Vec2::from_angle(k as f32 / 40.0 * std::f32::consts::TAU) * if k % 4 < 2 { r } else { r * 0.82 }).collect();
            g.tex(Tex::Metal).prism(&teeth, 0.09, xyz(x * (WIDE + 0.1 - dx), dy, DEEP + 0.72), if dx == 0.0 { hex(0xd9a04a) } else { hex(0xb8bcc8) });
            g.cylinder_z(Vec3::new(x * (WIDE + 0.1 - dx), dy, DEEP + 0.8), r * 0.3, 0.05, hex(0x7a5a34));
        }
    }
    // Arco celestial al fondo, con cortina de estrellas.
    for x in [-1.0f32, 1.0] {
        g.append(&column(3.4, 0.27, stone), xyz(x * (WIDE + 0.35), 0.0, -DEEP - 0.35));
        let at = Vec3::new(x * (WIDE + 0.4), 0.0, DEEP + 0.32);
        g.append(&props::torch(), Transform::from_translation(at));
        g.tex(Tex::Lamp).lathe(at + Vec3::Y * 1.05, &[(0.0, 0.0), (0.1, 0.05), (0.12, 0.14), (0.06, 0.32), (0.0, 0.46)], 16, hex(0xffa238));
    }
    let arch: Vec<Vec3> = (0..=30).map(|k| { let a = k as f32 / 30.0 * std::f32::consts::PI; Vec3::new(a.cos() * (WIDE + 0.35), 3.4 + a.sin() * 1.5, -DEEP - 0.35) }).collect();
    g.tex(Tex::Masonry).tube(&arch, 0.27, stone);
    for k in (2..30).step_by(4) {
        let p = arch[k];
        g.append(&star(0.23, [hex(0xffd23a), hex(0xfff0b0)][k / 4 % 2]), Transform::from_translation(p + Vec3::Z * 0.3));
        g.tex(Tex::Metal).capsule(p, p - Vec3::Y * (0.5 + 0.25 * dice(k)), 0.012, 0.012, hex(0xf2c14e));
    }
    // Número de piso.
    for k in 0..FLOORS {
        g.append(&star(0.2, if k <= f { hex(0xffd23a) } else { hex(0x8a8fa8) }), xyz((k as f32 - 1.0) * 0.55, -0.27, DEEP + 0.68));
    }
    g
}

/// Media compuerta, con la bisagra en el origen y extendida hacia +X.
fn leaf(c: Color, sym: usize) -> Geo {
    let w = WIDE / 4.0 - 0.05;
    let mut g = Geo::new();
    g.tex(Tex::Metal).rounded_box(Vec3::new(w, -0.07, 0.0), Vec3::new(w, 0.07, DEEP - 0.02), 0.03, darken(c, 0.12));
    g.tex(Tex::Wood);
    for k in 0..6 {
        g.rounded_box(Vec3::new(w, 0.01, (k as f32 - 2.5) * 0.74), Vec3::new(w - 0.08, 0.03, 0.34), 0.02, mix(c, lighten(c, 0.25), dice(k + sym * 9)));
    }
    g
}

/// Nube mullida que recoge (o no) a quien cae.
fn puff() -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Snow);
    for k in 0..15usize {
        let a = k as f32 * 2.4;
        let d = (k as f32 / 15.0).sqrt();
        g.ellipsoid(Vec3::new(a.cos() * d * 1.75, 0.16 * (1.0 - d), a.sin() * d * 1.15), Vec3::new(0.9, 0.52, 0.72) * (1.05 - 0.3 * d), hex(0xf6faff));
    }
    g
}

fn scenery(kit: &mut Kit) -> Vec<Entity> {
    let mut kids = crate::sky::spawn(kit, hex(0x9fd6ff), hex(0x3f82f0));
    // Mar de nubes, islotes con cascadas de estrellas y arcos lejanos.
    let set = kit.scenery("fifty_fifty", 0, || {
        let mut g = Geo::new();
        for k in 0..46usize {
            let f = k % 4;
            let side = if k % 2 == 0 { -1.0f32 } else { 1.0 };
            let at = Vec3::new(side * (9.0 + 14.0 * dice(k)), level(f) - 3.4 + 5.0 * dice(k + 9), -4.0 - 16.0 * dice(k + 3));
            g.append(&props::cloud(k), Transform::from_translation(at).with_scale(Vec3::splat(1.5 + 1.9 * dice(k + 5))));
        }
        for k in 0..9usize {
            let at = Vec3::new((dice(k + 40) - 0.5) * 54.0, level(k % 4) - 2.0, -26.0 - 8.0 * dice(k));
            g.append(&props::cloud(k + 3), Transform::from_translation(at).with_scale(Vec3::splat(4.4)));
        }
        for (k, f) in (0..5).map(|k| (k, k as f32 * 0.8)) {
            let s = if k % 2 == 0 { -1.0f32 } else { 1.0 };
            let at = Vec3::new(s * (10.8 + k as f32 * 0.7), -f * STORY + 0.4, -7.0 - k as f32);
            g.tex(Tex::Rock).lathe(at, &[(0.0, -3.0), (0.9, -2.0), (2.0, -0.6), (2.3, 0.0)], 22, hex(0xd8b89a));
            g.tex(Tex::Grass).lathe(at, &[(2.35, -0.05), (2.3, 0.16), (0.0, 0.26)], 24, hex(0xb8e08a));
            g.append(&props::tree(hex(0xff9ac0), k as f32), put(at.x - 0.5, at.y + 0.2, at.z, 0.0, 1.0));
            g.append(&column(2.0 + 0.5 * dice(k as usize), 0.2, hex(0xf3e8d4)), xyz(at.x + 1.0, at.y + 0.2, at.z + 0.4));
            g.append(&props::flowers(hex(0xffd23a), k as f32), put(at.x + 0.4, at.y + 0.2, at.z + 1.2, 0.0, 1.0));
        }
        g
    });
    kids.push(set);
    // Globos aerostáticos que suben y bajan, gaviotas y pétalos.
    for k in 0..6usize {
        let s = if k % 2 == 0 { 1.0f32 } else { -1.0 };
        let c = [hex(0xff7a6a), hex(0xffc24a), hex(0x8a6ae8)][k % 3];
        let mut b = Geo::new();
        b.tex(Tex::Cloth).surface(32, 14, true, |u, v| { let d = sphere_dir(u, v); let pinch = 1.0 - 0.45 * (0.5 - 0.5 * d.y).powi(2); Vec3::new(d.x * pinch, 2.6 + d.y * 1.25, d.z * pinch) * Vec3::new(1.15, 1.0, 1.15) }, |p, _| if ((p.x.atan2(p.z) / std::f32::consts::TAU + 1.0) * 10.0) as i32 % 2 == 0 { c } else { CREAM });
        b.tex(Tex::Wood).lathe(Vec3::Y * 0.1, &[(0.0, 0.0), (0.26, 0.0), (0.34, 0.4), (0.28, 0.4), (0.0, 0.1)], 18, OAK);
        for q in 0..4 {
            let a = Vec2::from_angle(q as f32 * 1.571 + 0.785);
            b.capsule(Vec3::new(a.x * 0.3, 0.5, a.y * 0.3), Vec3::new(a.x * 0.6, 1.62, a.y * 0.6), 0.02, 0.02, WALNUT);
        }
        let at = Vec3::new(s * (7.6 + 1.3 * k as f32), 1.6 - k as f32 * 5.0, -8.5 - 1.5 * k as f32);
        let e = kit.toy(b, Transform::from_translation(at).with_scale(Vec3::splat(1.15)));
        kit.commands.entity(e).insert(Bob { base: at, amp: 0.5, speed: 0.6 + 0.1 * k as f32, phase: k as f32 * 1.3 });
        kids.push(e);
        let e = kit.toy(gull(), put(-10.0 + 4.0 * k as f32, 3.2 - 4.5 * k as f32, -7.0, if s > 0.0 { 0.0 } else { std::f32::consts::PI }, 1.1));
        kit.commands.entity(e).insert(Cross { velocity: Vec3::X * s * (1.4 + dice(k)), limit: 18.0 });
        kids.push(e);
    }
    kids.extend(flurry(kit, 36, hex(0xffc4dc), Vec3::new(9.0, 9.0, 5.0), 0.6, 0.06));
    // Arcoíris al fondo.
    let light = light_material(kit);
    let mut r = Geo::new();
    for (k, c) in [hex(0xff6a6a), hex(0xffa84a), hex(0xffe05a), hex(0x6ade7a), hex(0x5ab4ff), hex(0xa07aff)].into_iter().enumerate() {
        let (a, b) = (30.0 - k as f32 * 1.1, 31.1 - k as f32 * 1.1);
        r.surface(48, 1, false, |u, v| { let t = std::f32::consts::PI * (1.0 - u); Vec3::new(t.cos() * (a + (b - a) * v), t.sin() * (a + (b - a) * v), 0.0) }, |_, _| darken(c, 0.72));
    }
    let e = kit.geo(r, &light, xyz(6.0, -20.0, -46.0));
    kit.commands.entity(e).insert(NotShadowCaster);
    kids.push(e);
    kids
}

/// Un piso completo: marco, cuatro hojas y las dos nubes de debajo.
fn story(kit: &mut Kit, f: usize) -> Vec<(Entity, Option<Part>)> {
    let y = level(f);
    let mut v = vec![(kit.toy(deck(f), xyz(0.0, y, 0.0)), None)];
    for side in 0..2u8 {
        let s = if side == 0 { -1.0f32 } else { 1.0 };
        for inner in [true, false] {
            let x = s * if inner { 0.1 } else { WIDE + 0.06 };
            let flip = (s > 0.0) != inner;
            let at = Transform::from_xyz(x, y, 0.0).with_rotation(Quat::from_rotation_y(if flip { std::f32::consts::PI } else { 0.0 }));
            v.push((kit.toy(leaf(four(side as usize), side as usize), at), Some(Part::Hatch(f, side, inner))));
        }
        v.push((kit.toy(puff(), xyz(s * WIDE / 2.0, y - 3.7, 0.0)), Some(Part::Pad(f, side))));
        // Farol del color, que parpadea durante el suspense.
        let mut l = Geo::new();
        l.tex(Tex::Lamp).append(&{ let mut b = Geo::new(); b.tex(Tex::Lamp).sphere(Vec3::ZERO, 0.3, four(side as usize)); b }, Transform::IDENTITY);
        v.push((kit.toy(l, xyz(s * (WIDE + 0.35), y + 3.75, -DEEP - 0.35)), Some(Part::Lamp(f, side))));
    }
    v
}

fn camera(floor: f32, n: usize) -> (Vec3, Vec3) {
    let y = -floor * STORY;
    (Vec3::new(0.0, y + 4.6, if n > 4 { 14.6 } else { 13.6 }), Vec3::new(0.0, y + 0.75, 0.0))
}

fn setup(mut kit: Kit, session: Res<Session>, mut rig: ResMut<CameraRig>) {
    let root = scene_root(&mut kit);
    let n = session.len();
    let mut kids = scenery(&mut kit);
    for f in 0..FLOORS {
        for (e, p) in story(&mut kit, f) {
            if let Some(p) = p {
                kit.commands.entity(e).insert(p);
            }
            kids.push(e);
        }
    }
    // Abajo del todo, la isla de la victoria.
    let y = level(FLOORS);
    let mut g = Geo::new();
    g.tex(Tex::Rock).lathe(Vec3::new(0.0, y, 0.0), &[(0.0, -4.0), (3.4, -2.2), (6.2, -0.7), (6.6, -0.1)], 40, hex(0xd8b89a));
    g.tex(Tex::Grass).lathe(Vec3::new(0.0, y - 0.1, 0.0), &[(6.7, -0.1), (6.6, 0.08), (0.0, 0.1)], 40, hex(0xb8e08a));
    g.append(&trophy(), xyz(0.0, y, -3.2).with_scale(Vec3::splat(1.9)));
    g.append(&finish_arch(9.4, 4.4), xyz(0.0, y, -3.9));
    for k in 0..10usize {
        let a = k as f32 / 10.0 * std::f32::consts::TAU;
        g.append(&props::flowers(PLAYER_COLORS[k % 8], k as f32), put(a.cos() * 5.6, y, a.sin() * 4.6 - 0.6, 0.0, 1.1));
    }
    kids.push(kit.toy(g, Transform::IDENTITY));
    let heart = kit.meshes.add({ let mut h = Geo::new(); h.tex(Tex::Plain).prism(&heart_outline(0.21), 0.13, Transform::IDENTITY, hex(0xff3f5f)); h }.build());
    let toy = kit.mats.toy.clone();
    for i in 0..n {
        kids.push(player(&mut kit, &session, i, Transform::from_translation(slot(i, n, None)), Anim::Think));
        for k in 0..LIVES {
            kids.push(kit.commands.spawn((Mesh3d(heart.clone()), MeshMaterial3d(toy.clone()), Transform::IDENTITY, Part::Heart(i, k))).id());
        }
    }
    kit.adopt(root, &kids);
    let (eye, look) = camera(0.0, n);
    let low = level(FLOORS);
    premiere(&mut kit, &mut rig, &[(Vec3::new(-8.0, low + 4.0, 12.0), Vec3::new(0.0, low + 1.5, -2.0), 0.66), (Vec3::new(-6.5, low * 0.45, 13.0), Vec3::new(0.0, low * 0.42, 0.0), 0.66)], (eye, look, 0.6));
    kit.commands.insert_resource(Tower {
        all: vec![Climber { lives: LIVES, floors: 0 }; n],
        vote: Vote::new(n, THINK, false),
        floor: 0,
        safe: rand::random_range(0..2),
        stage: Stage::Vote,
        t: 0.0,
        missed: vec![],
        from: vec![Vec3::ZERO; n],
        hit: false,
        beat: 0,
    });
}

fn play(mut kit: Kit, mut table: Table, mut s: ResMut<Tower>, mut parts: Query<(&Part, &mut Transform), Without<Actor>>, mut actors: Query<(&Actor, &mut Transform, &mut AvatarAnim), Without<Part>>) {
    let s = &mut *s;
    let (n, dt, clock) = (table.n(), table.dt(), table.t());
    s.t += dt;
    let y = level(s.floor);
    let able: Vec<bool> = s.all.iter().map(|c| c.lives > 0).collect();
    match s.stage {
        Stage::Vote => {
            let options = [Choice::new("Rojo", info::FOUR[0]), Choice::new("Azul", info::FOUR[1])];
            let text = format!("Piso {} de {FLOORS}. ¿Rojo o azul?", s.floor + 1);
            if s.vote.run(&mut table, &mut kit, &options, &able, &text, |_| rand::random_range(0..2)) {
                (s.stage, s.t, s.beat) = (Stage::Drums, 0.0, 0);
            }
        }
        Stage::Drums => {
            table.clock("¿Rojo… o azul?");
            // El redoble se acelera.
            let b = (s.t * s.t * 4.2 + s.t * 3.0) as u32;
            if b > s.beat {
                s.beat = b;
                sfx(&mut kit.commands, Sfx::Tick);
            }
            for i in 0..n {
                if able[i] {
                    table.button(i, if s.vote.picked[i] == Some(0) { "Estás en rojo. ¡Agárrate!" } else { "Estás en azul. ¡Agárrate!" }, false);
                }
            }
            if s.t > DRUMS {
                (s.stage, s.t, s.hit) = (Stage::Fall, 0.0, false);
                s.missed = resolve(&mut s.all, &s.vote.picked, s.safe);
                for (a, at, _) in &actors {
                    s.from[a.0] = at.translation;
                }
                sfx(&mut kit.commands, Sfx::Crumble);
                sfx(&mut kit.commands, Sfx::Whoosh);
                table.rig.shake = 0.15;
            }
        }
        Stage::Fall => {
            table.clock(if s.safe == 0 { "¡Era el rojo!" } else { "¡Era el azul!" });
            if s.t > 0.75 && !s.hit {
                s.hit = true;
                sfx(&mut kit.commands, Sfx::Land);
                // La nube de mentira se deshace.
                let x = if s.safe == 0 { WIDE / 2.0 } else { -WIDE / 2.0 };
                for k in 0..5 {
                    burst(&mut kit, Vec3::new(x + (k as f32 - 2.0) * 0.8, y - 3.5, 0.0), Color::WHITE, 10, 0.32, 2.6);
                }
                for i in s.missed.clone() {
                    let at = Vec3::new(s.from[i].x, y - 2.0, 1.4);
                    pop_text(&mut kit, at, if s.all[i].lives == 0 { "¡Eliminado!" } else { "-1 vida" }, 30.0, accent(i), 1.5);
                    burst(&mut kit, at, hex(0xff3f5f), 8, 0.1, 2.6);
                    jolt(&mut kit, i);
                }
                if !s.missed.is_empty() {
                    sfx(&mut kit.commands, Sfx::Bad);
                }
            }
            for i in 0..n {
                let text = if s.missed.contains(&i) { if s.all[i].lives == 0 { "¡Te has quedado sin vidas!" } else { "¡Nube de mentira! Pierdes una vida" } } else { "¡Nube blandita! Al piso siguiente" };
                if able[i] || s.missed.contains(&i) {
                    table.button(i, text, false);
                }
            }
            if s.t > DROP {
                s.floor += 1;
                s.t = 0.0;
                s.missed.clear();
                let left = s.all.iter().filter(|c| c.lives > 0).count();
                if s.floor == FLOORS || left == 0 {
                    s.stage = Stage::End;
                    for i in 0..n {
                        if s.all[i].lives > 0 {
                            table.record(i, s.all[i].lives as f32);
                            hooray(&mut kit, slot(i, n, None) + Vec3::Y * (level(s.floor) + 1.8));
                        }
                    }
                } else {
                    s.stage = Stage::Vote;
                    s.safe = rand::random_range(0..2);
                    s.vote = Vote::new(n, THINK, false);
                }
            }
        }
        Stage::End => {
            table.clock("¡Se acabó!");
            if s.t > 2.0 {
                table.run.finish(outcomes(&s.all));
                return;
            }
        }
    }
    for i in 0..n {
        if s.stage != Stage::Vote || !able[i] {
            table.score(i, match s.all[i].lives { 0 => "Eliminado".into(), 1 => "1 vida".into(), l => format!("{l} vidas") });
        }
        if !able[i] && s.missed.is_empty() {
            table.button(i, "Te has quedado sin vidas. ¡A animar!", false);
        }
    }
    // Avatares: corren al lado elegido, y luego caen en la nube o de largo.
    let mut heads = vec![None; n];
    for (a, mut at, mut anim) in &mut actors {
        let i = a.0;
        let alive = s.all[i].lives > 0;
        let missed = s.missed.contains(&i);
        if !alive && !missed {
            at.scale = Vec3::splat(0.001);
            continue;
        }
        match s.stage {
            Stage::Vote => {
                at.translation.y = y;
                let side = s.vote.picked[i];
                walk(&mut at, &mut anim, slot(i, n, side) + Vec3::Y * y, dt, if side.is_some() { Anim::Idle } else { Anim::Think });
            }
            Stage::Drums => {
                let goal = slot(i, n, s.vote.picked[i]) + Vec3::Y * y;
                walk(&mut at, &mut anim, goal, dt, Anim::LookUp);
            }
            Stage::Fall => {
                let from = s.from[i];
                let below = slot(i, n, None) + Vec3::Y * level(s.floor + 1);
                let t = s.t;
                at.rotation = at.rotation.slerp(Quat::IDENTITY, 1.0 - (-6.0 * dt).exp());
                let fall = from.y - 6.6 * t * t;
                if missed {
                    if t < 1.5 {
                        // Atraviesa la nube falsa y sigue de largo, por delante.
                        at.translation = Vec3::new(from.x, fall, from.z + 2.6 * t * t);
                        anim.play(Anim::Tumble);
                        at.rotation = Quat::from_rotation_z(t * 3.0 * if i % 2 == 0 { 1.0 } else { -1.0 });
                    } else if alive {
                        // Y vuelve por arriba, algo despeinado.
                        let k = ((t - 1.5) / (DROP - 1.6)).clamp(0.0, 1.0);
                        at.translation = below + Vec3::Y * 5.0 * (1.0 - k) * (1.0 - k);
                        at.rotation = Quat::IDENTITY;
                        anim.play(if k < 1.0 { Anim::Hang } else { Anim::Sad });
                    } else {
                        at.scale = Vec3::splat(0.001);
                    }
                } else {
                    let cloud = y - 3.3;
                    let hit = ((from.y - cloud) / 6.6).sqrt();
                    if t < hit {
                        at.translation = from.with_y(fall);
                        anim.play(Anim::Jump);
                    } else {
                        // Rebota en la nube y salta al piso siguiente.
                        let k = ((t - hit - 0.12) / 1.25).clamp(0.0, 1.0);
                        at.translation = Vec3::new(from.x, cloud, from.z).lerp(below, k) + Vec3::Y * 1.6 * 4.0 * k * (1.0 - k);
                        anim.play(if k >= 1.0 { Anim::Cheer } else { Anim::Jump });
                    }
                }
            }
            Stage::End => anim.play(Anim::Party),
        }
        heads[i] = Some(at.translation);
    }
    for (p, mut at) in &mut parts {
        match *p {
            Part::Hatch(f, side, inner) => {
                let open = if f < s.floor { 1.0 } else if f == s.floor && s.stage == Stage::Fall { (s.t / 0.32).clamp(0.0, 1.0) } else { 0.0 };
                let right = side == 1;
                let turned = right != inner;
                at.rotation = Quat::from_rotation_y(if turned { std::f32::consts::PI } else { 0.0 }) * Quat::from_rotation_z(-1.5 * open * open);
            }
            Part::Pad(f, side) => {
                if f == s.floor && s.stage == Stage::Fall && s.t > 0.7 {
                    let k = ((s.t - 0.7) / 0.35).clamp(0.0, 1.0);
                    // La buena se hunde y rebota; la falsa se esfuma.
                    at.scale = if side == s.safe { Vec3::new(1.0, 1.0 - 0.4 * (k * std::f32::consts::PI).sin(), 1.0) } else { Vec3::splat((1.0 - k).max(0.001)) };
                }
            }
            Part::Lamp(f, side) => {
                let on = match s.stage {
                    Stage::Drums if f == s.floor => ((s.t * s.t * 4.2 + s.t * 3.0) as u32 % 2) as u8 == side,
                    Stage::Fall if f == s.floor => side == s.safe,
                    _ => false,
                };
                at.scale = Vec3::splat(if on { 1.7 } else { 1.0 });
            }
            Part::Heart(i, k) => match heads[i] {
                Some(h) if k < s.all[i].lives => {
                    at.translation = h + Vec3::new((k as f32 - (s.all[i].lives as f32 - 1.0) / 2.0) * 0.44, 2.2 + 0.03 * (clock * 4.0 + k as f32).sin(), 0.0);
                    at.rotation = Quat::from_rotation_y(0.35 * (clock * 2.0 + k as f32).sin());
                    at.scale = Vec3::ONE;
                }
                _ => at.scale = Vec3::splat(0.001),
            },
        }
    }
    let falling = if s.stage == Stage::Fall { ((s.t - 0.35) / 1.5).clamp(0.0, 1.0) } else { 0.0 };
    let (eye, look) = camera(s.floor as f32 + falling * falling * (3.0 - 2.0 * falling), n);
    let saved: Vec<Vec3> = (0..n).filter(|i| s.all[*i].lives > 0).filter_map(|i| heads[i]).collect();
    if s.stage == Stage::End && !saved.is_empty() {
        gather(&mut table.rig, &saved, Vec3::new(0.0, 0.18, 1.0), 7.0);
    } else {
        table.rig.aim(eye, look, 0.6);
        table.rig.speed = 7.0;
    }
}

pub fn miniature(kit: &mut Kit, kids: &mut Vec<Entity>) -> (Vec3, Vec3, f32, Color) {
    kids.extend(scenery(kit));
    for f in 0..2 {
        kids.extend(story(kit, f).into_iter().map(|(e, _)| e));
    }
    for (i, side) in [(1, 0u8), (2, 0), (0, 1)] {
        let p = slot(i, 3, Some(side));
        kids.push(kit.avatar_playing(&dressed(i + 2, [4, 1, 6][i]), Transform::from_translation(p).with_scale(Vec3::splat(1.2)), [Anim::Cheer, Anim::Think, Anim::Wave][i], i as f32));
        for k in 0..2 {
            let mut h = Geo::new();
            h.prism(&heart_outline(0.25), 0.15, Transform::IDENTITY, hex(0xff3f5f));
            kids.push(kit.toy(h, Transform::from_translation(p + Vec3::new((k as f32 - 0.5) * 0.52, 2.6, 0.0))));
        }
    }
    (Vec3::new(0.0, 4.0, 11.0), Vec3::new(0.0, 0.9, 0.0), 0.6, hex(0x9fd0ff))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_lives_and_three_floors() {
        let mut all = [Climber { lives: LIVES, floors: 0 }; 3];
        // El primero acierta siempre, el segundo falla una vez y el tercero, siempre.
        assert_eq!(resolve(&mut all, &[Some(0), Some(1), Some(1)], 0), [1, 2]);
        assert_eq!(all.map(|c| c.lives), [2, 1, 1]);
        assert_eq!(resolve(&mut all, &[Some(1), Some(1), Some(0)], 1), [2]);
        assert_eq!(all[2], Climber { lives: 0, floors: 1 });
        assert_eq!(resolve(&mut all, &[Some(0), Some(0), None], 0), Vec::<usize>::new(), "los eliminados ya no juegan");
        assert_eq!(all.map(|c| c.floors), [FLOORS as u8, FLOORS as u8, 1]);
        let o = outcomes(&all);
        assert_eq!(o.iter().map(|o| o.place).collect::<Vec<_>>(), [1, 2, 3]);
        assert_eq!(o[2].detail, "Cayó en el piso 2");
    }

    #[test]
    fn everyone_fits_on_either_side() {
        for n in 1..=8 {
            for side in [None, Some(0), Some(1)] {
                let v: Vec<Vec3> = (0..n).map(|i| slot(i, n, side)).collect();
                assert!(v.iter().all(|p| p.x.abs() < WIDE - 0.4 && p.z.abs() < DEEP - 0.3), "{v:?}");
                for i in 0..n {
                    assert!((0..i).all(|j| v[i].distance(v[j]) > 0.9), "{n}: {v:?}");
                }
                if let Some(k) = side {
                    assert!(v.iter().all(|p| (p.x > 0.0) == (k == 1)));
                }
            }
        }
    }
}
