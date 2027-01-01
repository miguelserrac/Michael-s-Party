//! Fotografía perfecta: siete modelos que no paran quietos y un único disparo.

use super::decor::*;
use super::shared::flurry;
use super::table::*;
use super::*;
use crate::avatar::{Anim, AvatarAnim, AvatarSpec};
use crate::booth::{cast, dressed};
use crate::textures::Tex;

const MODELS: usize = 7;
const SECONDS: f32 = 10.0;
/// Entre foto y foto, al enseñarlas.
const REVEAL: f32 = 0.5;

/// Cuándo sonríe cada modelo: tramos `(desde, hasta)` mirando a cámara.
#[derive(Clone, Debug)]
struct Script(Vec<Vec<(f32, f32)>>);

impl Script {
    /// Cada uno va a su aire, salvo en un par de momentos de oro en que casi todos miran.
    fn new(mut r: impl FnMut() -> f32) -> Self {
        let golden = [2.6 + 2.2 * r(), 6.2 + 2.4 * r()];
        let models = (0..MODELS).map(|_| {
            let mut v = vec![];
            let mut t = -r();
            while t < SECONDS {
                let smile = 0.55 + 1.05 * r();
                v.push((t, t + smile));
                t += smile + 0.5 + 0.95 * r();
            }
            for g in golden {
                if r() < 0.88 {
                    v.push((g - 0.12 * r(), g + 0.6 + 0.35 * r()));
                }
            }
            v
        });
        Self(models.collect())
    }

    fn smiles(&self, k: usize, t: f32) -> bool {
        self.0[k].iter().any(|(a, b)| (*a..*b).contains(&t))
    }

    fn count(&self, t: f32) -> usize {
        (0..MODELS).filter(|k| self.smiles(*k, t)).count()
    }

    /// Cuándo dispara una CPU: cuanto mejor es, más momentos compara antes de decidirse.
    fn plan(&self, level: Difficulty) -> f32 {
        let tries = by_level(level, [1, 4, 12]);
        let best = (0..tries)
            .map(|_| 0.8 + rand::random::<f32>() * (SECONDS - 1.6))
            .max_by_key(|t| self.count(*t))
            .unwrap_or(5.0);
        (best + gauss(0.12, 0.09).max(0.0)).min(SECONDS - 0.1)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Shot {
    at: f32,
    smiles: [bool; MODELS],
}

impl Shot {
    fn count(&self) -> usize {
        self.smiles.iter().filter(|s| **s).count()
    }
}

#[derive(Resource)]
struct Session7 {
    script: Script,
    plans: Vec<f32>,
    shots: Vec<Option<Shot>>,
    shown: usize,
    done: f32,
}

#[derive(Component)]
struct Model(usize);

pub fn plugin(app: &mut App) {
    install(app, MinigameId::PerfectPhoto, setup, play);
}

/// Los siete de la foto: ninguno se repite con los jugadores de la CPU.
fn model(k: usize) -> AvatarSpec {
    AvatarSpec {
        id: String::new(),
        skin: [0, 4, 2, 5, 1, 3, 2][k],
        hair: [5, 1, 7, 4, 2, 8, 6][k],
        hair_color: [2, 0, 5, 1, 3, 4, 0][k],
        eyes: [2, 3, 5, 0, 3, 2, 5][k],
        brows: 0,
        nose: (k % 4) as u8,
        mouth: 1,
        hat: [5, 1, 4, 2, 0, 0, 3][k],
        outfit: [3, 6, 1, 2, 4, 0, 5][k],
        height: 2,
        ..cast(k)
    }
}

/// Tres arriba y cuatro abajo.
fn spot(k: usize) -> Vec3 {
    if k < 3 { Vec3::new((k as f32 - 1.0) * 1.42, 1.42, -2.5) } else { Vec3::new((k as f32 - 4.5) * 1.36, 0.42, -1.35) }
}

/// Cámara de fuelle sobre su trípode, mirando a -Z.
fn old_camera(c: Color) -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Wood);
    for a in [0.6f32, 2.7, 4.7] {
        g.capsule(Vec3::Y * 1.25, Vec3::new(a.cos() * 0.62, 0.0, a.sin() * 0.62), 0.045, 0.035, WALNUT);
    }
    g.rounded_box(Vec3::Y * 1.62, Vec3::new(0.42, 0.36, 0.3), 0.06, c);
    g.tex(Tex::Velvet).surface(8, 40, true, |u, v| {
        let a = -u * std::f32::consts::TAU + std::f32::consts::FRAC_PI_4;
        let r = (0.44 - 0.12 * v) * (1.0 + 0.09 * (v * 44.0).sin().signum());
        Vec3::new(a.cos() * r, 1.62 + a.sin() * r * 0.8, -0.28 - v * 0.42)
    }, |_, _| hex(0x3a2c34));
    g.tex(Tex::Metal).cylinder_z(Vec3::new(0.0, 1.62, -0.68), 0.21, 0.24, hex(0xd9b45a));
    g.tex(Tex::Plain).ellipsoid_res(Vec3::new(0.0, 1.62, -0.92), Vec3::new(0.16, 0.16, 0.05), hex(0x24364f), 20, 9);
    g.tex(Tex::Cloth).ellipsoid(Vec3::new(0.0, 1.72, 0.28), Vec3::new(0.46, 0.4, 0.3), hex(0x2f2a3d));
    g
}

/// Foco softbox: trípode, tela blanca que da luz y faldón negro. Mira a +Z.
fn softbox(tilt: f32) -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Metal);
    for a in [0.4f32, 2.5, 4.6] {
        g.capsule(Vec3::Y * 0.7, Vec3::new(a.cos() * 0.6, 0.0, a.sin() * 0.6), 0.03, 0.025, hex(0x3a3f4c));
    }
    g.capsule(Vec3::Y * 0.5, Vec3::Y * 2.9, 0.035, 0.03, hex(0x3a3f4c));
    let mut b = Geo::new();
    b.tex(Tex::Cloth).surface(4, 2, true, |u, v| {
        let a = -u * std::f32::consts::TAU - std::f32::consts::FRAC_PI_4;
        let r = 0.25 + 0.85 * v;
        Vec3::new(a.cos() * r, a.sin() * r * 1.25, -0.55 + v * 0.55)
    }, |_, _| hex(0x2c2a36));
    b.tex(Tex::Lamp).block(Vec3::ZERO, Vec3::new(0.75, 0.94, 0.02), hex(0xfff4dc));
    b.tex(Tex::Cloth);
    for s in [-1.0f32, 1.0] {
        b.block(Vec3::new(s * 0.77, 0.0, 0.03), Vec3::new(0.035, 0.98, 0.07), hex(0x2c2a36));
        b.block(Vec3::new(0.0, s * 0.96, 0.03), Vec3::new(0.8, 0.035, 0.07), hex(0x2c2a36));
    }
    g.append(&b, Transform::from_xyz(0.0, 3.0, 0.1).with_rotation(Quat::from_rotation_x(tilt)));
    g
}

/// Estudio: tarima, alfombra roja, fondo de papel, guirnaldas, focos y trastos.
fn scenery(kit: &mut Kit) -> Vec<Entity> {
    let set = kit.scenery("perfect_photo", 0, || {
        let mut g = Geo::new();
        g.tex(Tex::Parquet).block(Vec3::new(0.0, -0.1, 0.0), Vec3::new(14.0, 0.1, 12.0), Color::WHITE);
        wall(&mut g, Tex::Brick, hex(0xffe6d2), 0.0, 0.0, -5.6, 28.0, 9.0);
        g.tex(Tex::Wood).block(Vec3::new(0.0, 0.18, -5.5), Vec3::new(14.0, 0.18, 0.08), Color::WHITE);
        // Rollo de papel de fondo, con un sol de rayos pintado y estrellas.
        g.tex(Tex::Cloth).surface(2, 24, false, |u, v| {
            let k = v * 1.35;
            let (y, z) = if k < 0.35 { (0.02, -2.6 - k * 5.0) } else { (0.02 + (k - 0.35) * 5.6, -4.35 - 0.15 * ((k - 0.35) * 8.0).min(1.0)) };
            Vec3::new((u - 0.5) * 8.4, y, z)
        }, |_, _| hex(0x35a9dc));
        for k in 0..14 {
            let a = k as f32 / 14.0 * std::f32::consts::TAU;
            let d = |r: f32, da: f32| Vec2::new((a + da).cos() * r, (a + da).sin() * r);
            g.tex(Tex::Cloth).prism(&[d(1.0, -0.11), d(4.0, -0.13), d(4.0, 0.13), d(1.0, 0.11)], 0.012, xyz(0.0, 2.9, -4.44), hex(0x6fcdf0));
        }
        for (x, y, r) in [(-3.6, 4.6, 0.26), (3.5, 4.7, 0.3), (-3.3, 1.5, 0.2), (3.55, 1.9, 0.22), (-2.0, 5.1, 0.18), (1.9, 5.15, 0.2)] {
            g.tex(Tex::Plain).prism(&star_outline(5, r, r * 0.48), 0.05, xyz(x, y, -4.38), hex(0xffc93a));
        }
        g.tex(Tex::Metal).capsule(Vec3::new(-4.6, 5.65, -4.5), Vec3::new(4.6, 5.65, -4.5), 0.16, 0.16, hex(0xd6dce6));
        for s in [-1.0f32, 1.0] {
            g.capsule(Vec3::new(s * 4.5, 0.0, -4.6), Vec3::new(s * 4.5, 5.7, -4.6), 0.06, 0.06, hex(0x59616f));
            bunting(&mut g, Vec3::new(0.0, 5.35, -4.1), Vec3::new(s * 6.8, 5.9, -4.6), 0.55);
            string_lights(&mut g, Vec3::new(0.0, 5.75, -4.0), Vec3::new(s * 8.0, 6.0, -5.2), 0.7);
            if s < 0.0 {
                g.append(&softbox(0.35), put(-4.75, 0.0, -2.5, 0.75, 1.05));
            }
            g.append(&softbox(0.2), put(s * 6.6, 0.0, -2.9, -s * 0.6, 1.2));
            // Cortinas, plantas, baúl de disfraces y perchero.
            g.append(&curtain(2.8, 7.4, hex(0xb8304a)), xyz(s * 8.6, 0.0, -5.0));
            g.tex(Tex::Concrete).lathe(Vec3::new(s * 5.7, 0.0, -4.4), &[(0.0, 0.0), (0.3, 0.0), (0.42, 0.7), (0.34, 0.7), (0.3, 0.6), (0.0, 0.6)], 24, hex(0xe8a05a));
            for k in 0..9 {
                let a = k as f32 * 0.7;
                let mut leaf = Geo::new();
                leaf.tex(Tex::Leaf).ellipsoid_res(Vec3::ZERO, Vec3::new(0.5, 0.05, 0.16), hex(0x5cae52), 16, 9);
                let at = Vec3::new(s * 5.7 + a.cos() * 0.35, 1.1 + 0.12 * (k % 3) as f32, -4.4 + a.sin() * 0.35);
                g.append(&leaf, Transform::from_translation(at).with_rotation(Quat::from_rotation_y(-a) * Quat::from_rotation_z(0.9)));
            }
        }
        // Retratos enmarcados en la pared.
        for k in 0..8usize {
            let x = if k < 4 { -13.0 + k as f32 * 1.35 } else { 8.95 + (k - 4) as f32 * 1.35 };
            let y = 2.6 + 1.7 * (k % 2) as f32;
            g.tex(Tex::Wood).rounded_box(Vec3::new(x, y, -5.45), Vec3::new(0.55, 0.68, 0.05), 0.03, OAK);
            g.tex(Tex::Plain).block(Vec3::new(x, y, -5.39), Vec3::new(0.44, 0.57, 0.02), PLAYER_COLORS[k]);
            g.ellipsoid_res(Vec3::new(x, y + 0.06, -5.38), Vec3::new(0.2, 0.24, 0.04), CREAM, 18, 9);
            g.ellipsoid_res(Vec3::new(x, y - 0.42, -5.38), Vec3::new(0.32, 0.18, 0.04), CREAM, 18, 9);
        }
        // Alfombra roja y las dos gradas.
        g.tex(Tex::Velvet).block(Vec3::new(0.0, 0.02, 3.2), Vec3::new(1.7, 0.02, 4.0), hex(0xd6283c));
        for s in [-1.0f32, 1.0] {
            g.tex(Tex::Plain).block(Vec3::new(s * 1.62, 0.03, 3.2), Vec3::new(0.05, 0.02, 4.0), hex(0xf2c14e));
            for k in 0..3 {
                let at = Vec3::new(s * 2.1, 0.0, 1.0 + k as f32 * 1.9);
                g.tex(Tex::Metal).cylinder(at, 0.2, 0.07, 0.03, hex(0xf2c14e)).capsule(at, at + Vec3::Y * 0.85, 0.035, 0.035, hex(0xf2c14e)).ball(at + Vec3::Y * 0.9, 0.08, hex(0xf2c14e));
                if k < 2 {
                    let b = at + Vec3::new(0.0, 0.8, 0.0);
                    g.tex(Tex::Velvet).tube(&(0..=10).map(|i| { let v = i as f32 / 10.0; b + Vec3::new(0.0, -0.32 * 4.0 * v * (1.0 - v), 1.9 * v) }).collect::<Vec<_>>(), 0.045, hex(0xb8203a));
                }
            }
        }
        for (y, z, w, d) in [(0.42, -1.35, 3.05, 0.55), (1.42, -2.55, 2.55, 0.65)] {
            g.tex(Tex::Wood).rounded_box(Vec3::new(0.0, y / 2.0, z), Vec3::new(w, y / 2.0, d), 0.04, hex(0xe8c08a));
            g.tex(Tex::Velvet).block(Vec3::new(0.0, y + 0.012, z), Vec3::new(w - 0.06, 0.012, d - 0.05), hex(0xd6283c));
            for k in 0..((w * 2.0 / 0.42) as usize) {
                g.tex(Tex::Lamp).ball(Vec3::new(-w + 0.22 + k as f32 * 0.42, y - 0.13, z + d), 0.045, hex(0xffd98a));
            }
        }
        g
    });
    let mut kids = vec![set];
    kids.extend(flurry(kit, 34, hex(0xfff0c8), Vec3::new(6.0, 6.0, 4.0), -0.12, 0.022));
    for (x, c) in [(-4.4, hex(0xffc98a)), (4.4, hex(0xffe8d0))] {
        kids.push(lamp(kit, Vec3::new(x, 3.2, 0.6), c, 420_000.0, 11.0));
    }
    kids
}

/// Cada fotógrafo, a los lados de la alfombra, con su cámara de su color; si son muchos, en abanico.
fn photographer(i: usize, n: usize) -> Transform {
    let side = if i.is_multiple_of(2) { -1.0f32 } else { 1.0 };
    let deep = (i / 2) as f32;
    if n > 4 { put(side * (2.6 + deep * 0.78), 0.0, 1.5 - deep * 0.9, side * -2.35, 0.86) } else { put(side * (2.95 + deep * 0.5), 0.0, 0.95 - deep * 0.72, side * -2.35, 0.92) }
}

fn handheld(c: Color) -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Metal).rounded_box(Vec3::ZERO, Vec3::new(0.17, 0.11, 0.07), 0.03, c);
    g.cylinder_z(Vec3::new(0.0, 0.0, 0.06), 0.085, 0.1, hex(0x2f3340));
    g.tex(Tex::Plain).ellipsoid_res(Vec3::new(0.0, 0.0, 0.165), Vec3::new(0.065, 0.065, 0.02), hex(0x9fd8ff), 14, 7);
    g.tex(Tex::Lamp).block(Vec3::new(0.09, 0.135, 0.0), Vec3::new(0.05, 0.03, 0.04), hex(0xfff6d8));
    g
}

fn setup(mut kit: Kit, session: Res<Session>, lobby: Res<Lobby>, mut rig: ResMut<CameraRig>) {
    let root = scene_root(&mut kit);
    let n = session.len();
    let mut kids = scenery(&mut kit);
    kids.push(kit.toy(old_camera(hex(0xb5793f)), put(4.5, 0.0, -2.7, 1.2, 1.3)));
    for k in 0..MODELS {
        let e = kit.avatar_playing(&model(k), Transform::from_translation(spot(k)), Anim::Distracted, k as f32 * 0.9);
        kit.commands.entity(e).insert(Model(k));
        kids.push(e);
    }
    for i in 0..n {
        let at = photographer(i, n);
        kids.push(player(&mut kit, &session, i, at, Anim::Aim));
        kids.push(kit.toy(handheld(PLAYER_COLORS[i]), at * xyz(0.0, 1.3, 0.62)));
        let mut h = Geo::new();
        halo(&mut h, at.translation, 0.45, i);
        kids.push(kit.toy(h, Transform::IDENTITY));
    }
    kit.adopt(root, &kids);
    let home = (if n > 4 { Vec3::new(0.0, 3.0, 9.0) } else { Vec3::new(0.0, 2.75, 7.7) }, Vec3::new(0.0, 1.62, -1.6), 0.56);
    premiere(&mut kit, &mut rig, &[(Vec3::new(2.9, 2.1, 2.4), Vec3::new(0.7, 1.9, -2.0), 0.56), (Vec3::new(-2.2, 1.9, 4.2), Vec3::new(-0.3, 1.75, -1.6), 0.58)], home);
    let script = Script::new(rand::random);
    let plans = (0..n).map(|_| script.plan(lobby.difficulty)).collect();
    kit.commands.insert_resource(Session7 { script, plans, shots: vec![None; n], shown: 0, done: 0.0 });
}

fn play(mut kit: Kit, mut table: Table, mut s: ResMut<Session7>, mut photos: Photos, mut models: Query<(&Model, &mut AvatarAnim), Without<Actor>>, mut actors: Query<(&Actor, &mut AvatarAnim), Without<Model>>) {
    let s = &mut *s;
    let (n, t, dt) = (table.n(), table.t(), table.dt());
    let open = t < SECONDS && s.shots.iter().any(Option::is_none);
    for (m, mut a) in &mut models {
        let smile = s.done > 0.0 || s.script.smiles(m.0, t);
        a.eyes = Some(smile);
        a.play(if !smile { Anim::Distracted } else if m.0 % 3 == 1 && s.done == 0.0 { Anim::Wave } else { Anim::Idle });
    }
    if open {
        let mut taps = table.pressed();
        taps.extend((0..n).filter(|i| table.bot(*i) && t >= s.plans[*i]));
        for i in taps {
            if s.shots[i].is_some() {
                continue;
            }
            s.shots[i] = Some(Shot { at: t, smiles: std::array::from_fn(|k| s.script.smiles(k, t)) });
            sfx(&mut kit.commands, Sfx::Shutter);
            let at = photographer(i, n) * Vec3::new(0.1, 1.45, 0.6);
            let flash = lamp(&mut kit, at, Color::WHITE, 5_000_000.0, 14.0);
            loose(&mut kit, flash);
            kit.commands.entity(flash).insert(Ttl(0.1));
            let glow = kit.mats.glow.clone();
            let mut g = Geo::new();
            g.prism(&star_outline(8, 0.62, 0.2), 0.02, Transform::IDENTITY, Color::WHITE);
            let e = kit.geo(g, &glow, Transform::from_translation(at));
            loose(&mut kit, e);
            kit.commands.entity(e).insert((Ttl(0.14), NotShadowCaster));
            pop_text(&mut kit, at + Vec3::Y * 0.6, "¡Clic!", 34.0, accent(i), 0.9);
        }
        table.clock(decimal((SECONDS - t).max(0.0), 0));
        for i in 0..n {
            let shot = s.shots[i].is_some();
            table.score(i, if shot { "¡Foto hecha!" } else { "Enfocando…" });
            table.button(i, if shot { "¡Foto hecha! A ver qué ha salido…" } else { "Solo tienes un disparo. ¡Espera el momento!" }, !shot);
        }
        return;
    }
    // Revelado: una foto detrás de otra.
    s.done += dt;
    table.clock("¡A revelar!");
    table.rig.aim(Vec3::new(0.0, 2.9, 8.4), Vec3::new(0.0, 2.1, -1.6), 0.56);
    while s.shown < n && s.done > 0.6 + REVEAL * s.shown as f32 {
        let i = s.shown;
        s.shown += 1;
        let c = s.shots[i].map_or(0, |x| x.count());
        sfx(&mut kit.commands, Sfx::Note((c / 2).min(3) as u8));
        let face = photos.portrait(&table.session.players[i].spec);
        polaroid(&mut kit.commands, i, n, table.session.name(i), face, s.shots[i]);
        table.score(i, smiles(c));
        table.button(i, if s.shots[i].is_some() { format!("Tu foto: {} de {MODELS}", c) } else { "¡Te has quedado sin foto!".into() }, false);
        if let Some(x) = s.shots[i] {
            table.record(i, x.count() as f32);
        }
    }
    for (a, mut anim) in &mut actors {
        if a.0 < s.shown {
            let best = s.shots.iter().map(|x| x.map_or(0, |x| x.count())).max().unwrap_or(0);
            let mine = s.shots[a.0].map_or(0, |x| x.count());
            anim.play(if mine == best && mine > 0 { Anim::Party } else { Anim::Idle });
        }
    }
    if s.done > 0.6 + REVEAL * n as f32 + 2.2 {
        table.run.finish(outcomes(&s.shots));
    }
}

/// Foto instantánea con las siete caras en su sitio: amarillas si sonreían.
fn polaroid(commands: &mut Commands, i: usize, n: usize, name: &str, face: Handle<Image>, shot: Option<Shot>) {
    let per = if n > 4 { n.div_ceil(2) } else { n };
    let (w, h, gap) = (232.0, 226.0, 16.0);
    let rows = n.div_ceil(per);
    let (row, col) = (i / per, i % per);
    let here = if row + 1 == rows { n - per * row } else { per };
    let x = 640.0 + (col as f32 - (here as f32 - 1.0) / 2.0) * (w + gap) - w / 2.0;
    let y = 88.0 + if rows == 1 { 150.0 } else { row as f32 * (h + 14.0) };
    let e = canvas(commands, 12, |p| {
        p.spawn((
            Node { flex_direction: FlexDirection::Column, align_items: AlignItems::Center, padding: UiRect::all(px(10.0)), row_gap: px(4.0), border_radius: BorderRadius::all(px(8.0)), ..at(x, y, w, h) },
            BackgroundColor(Color::WHITE),
            UiTransform::from_rotation(Rot2::radians(((i * 7) % 5) as f32 * 0.022 - 0.044)),
            Spring::from(0.4),
            soft_shadow(0.45),
        ))
        .with_children(|p| {
            p.spawn((Node { width: percent(100.0), height: px(136.0), flex_direction: FlexDirection::Column, row_gap: px(8.0), border_radius: BorderRadius::all(px(5.0)), ..centered(Node::default()) }, BackgroundColor(if shot.is_some() { hex(0x8fd4f0) } else { hex(0x4a4458) }))).with_children(|p| {
                let Some(shot) = shot else {
                    label(p, "Sin foto", 24.0, Color::WHITE);
                    return;
                };
                for ks in [0..3, 3..MODELS] {
                    p.spawn(Node { column_gap: px(8.0), ..default() }).with_children(|p| {
                        for k in ks {
                            smiley(p, shot.smiles[k]);
                        }
                    });
                }
            });
            p.spawn(Node { column_gap: px(8.0), align_items: AlignItems::Center, height: px(64.0), ..default() }).with_children(|p| {
                portrait(p, 44.0, PLAYER_COLORS[i], face);
                p.spawn(Node { flex_direction: FlexDirection::Column, ..default() }).with_children(|p| {
                    label(p, name, 17.0, darken(PLAYER_COLORS[i], 0.3));
                    label(p, shot.map_or("0 de 7".into(), |s| format!("{} de {MODELS}", s.count())), 25.0, INK);
                });
            });
        });
    });
    commands.entity(e).insert((SceneRoot, DespawnOnExit(Screen::Minigame), Ttl(12.0)));
}

/// Carita hecha con recuadros: contenta, o gris y con los ojos cerrados.
fn smiley(p: &mut Ui, happy: bool) {
    p.spawn((Node { width: px(44.0), height: px(44.0), border_radius: BorderRadius::MAX, ..default() }, BackgroundColor(if happy { hex(0xffd23a) } else { hex(0xaab3c2) }))).with_children(|p| {
        let ink = BackgroundColor(hex(0x4a3420));
        for x in [11.0, 27.0] {
            p.spawn((Node { border_radius: BorderRadius::MAX, ..if happy { at(x, 13.0, 6.0, 8.0) } else { at(x - 1.0, 17.0, 8.0, 3.0) } }, ink));
        }
        if happy {
            p.spawn((Node { border_radius: BorderRadius { top_left: px(2.0), top_right: px(2.0), bottom_left: px(11.0), bottom_right: px(11.0) }, ..at(11.0, 25.0, 22.0, 11.0) }, ink));
        } else {
            p.spawn((Node { border_radius: BorderRadius::MAX, ..at(16.0, 30.0, 12.0, 3.0) }, ink));
        }
    });
}

fn smiles(c: usize) -> String {
    if c == 1 { "1 sonrisa".into() } else { format!("{c} sonrisas") }
}

/// Más sonrisas gana; a igualdad, el disparo más rápido.
fn outcomes(shots: &[Option<Shot>]) -> Vec<Outcome> {
    let score: Vec<(i32, f32)> = shots.iter().map(|s| s.map_or((1, 0.0), |s| (-(s.count() as i32), s.at))).collect();
    places(&score)
        .into_iter()
        .zip(shots)
        .map(|(place, s)| Outcome { place, detail: s.map_or("Sin foto".into(), |s| format!("{} · {} s", smiles(s.count()), decimal(s.at, 2))) })
        .collect()
}

pub fn miniature(kit: &mut Kit, kids: &mut Vec<Entity>) -> (Vec3, Vec3, f32, Color) {
    kids.extend(scenery(kit));
    for k in 0..MODELS {
        let anim = if k == 1 { Anim::Distracted } else if k % 3 == 0 { Anim::Wave } else { Anim::Idle };
        kids.push(kit.avatar_playing(&model(k), Transform::from_translation(spot(k)), anim, k as f32));
    }
    let at = put(-2.6, 0.0, 1.6, 2.6, 0.95);
    kids.push(kit.avatar_playing(&dressed(3, 5), at, Anim::Aim, 0.4));
    kids.push(kit.toy(handheld(PLAYER_COLORS[3]), at * xyz(0.0, 1.3, 0.62)));
    (Vec3::new(0.3, 2.4, 6.4), Vec3::new(0.0, 1.75, -1.6), 0.58, hex(0xf0cfae))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shot(at: f32, n: usize) -> Option<Shot> {
        Some(Shot { at, smiles: std::array::from_fn(|k| k < n) })
    }

    #[test]
    fn most_smiles_win_and_speed_breaks_ties() {
        let o = outcomes(&[shot(2.0, 4), shot(9.0, 6), None, shot(5.0, 6)]);
        assert_eq!(o.iter().map(|o| o.place).collect::<Vec<_>>(), [3, 2, 4, 1]);
        assert_eq!(o[3].detail, "6 sonrisas · 5,00 s");
        // Una foto sin sonrisas sigue siendo mejor que no hacerla.
        assert_eq!(outcomes(&[None, shot(9.0, 0)])[1].place, 1);
    }

    #[test]
    fn models_come_and_go_with_golden_moments() {
        for _ in 0..40 {
            let s = Script::new(rand::random);
            let counts: Vec<usize> = (0..100).map(|k| s.count(k as f32 * 0.1)).collect();
            assert!(counts.iter().any(|c| *c >= 5) && counts.iter().any(|c| *c <= 4), "{counts:?}");
            for k in 0..MODELS {
                let on = (0..100).filter(|t| s.smiles(k, *t as f32 * 0.1)).count();
                assert!((25..95).contains(&on), "{on}");
            }
        }
    }

    #[test]
    fn better_bots_take_better_photos() {
        let avg = |l| (0..400).map(|_| { let s = Script::new(rand::random); s.count(s.plan(l)) }).sum::<usize>() as f32 / 400.0;
        assert!(avg(Difficulty::Hard) > avg(Difficulty::Easy) + 0.8);
    }
}
