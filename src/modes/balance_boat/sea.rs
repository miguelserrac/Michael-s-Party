//! La mar de cada travesía: oleaje que avanza, cielo, islas, fauna, lluvia, rayos y el puerto
//! de la llegada.

use super::*;
use crate::audio::Sfx;
use crate::minigames::decor::{beam, bunting, dice, house, lamp_post, lighthouse, star, string_lights};
use crate::minigames::table::lamp;
use crate::minigames::shared::{HIDDEN, blimp, flag, gull};
use crate::props;
use crate::sky::{self, Drift, Look};

/// Distancia entre crestas: la mar es una malla quieta que avanza y vuelve a empezar.
const CRESTS: f32 = 26.0;

pub fn look(v: Voyage) -> Look {
    match v {
        Voyage::Calm => Look::DAY,
        Voyage::Sunset => Look { sun: hex(0xffb26e), lux: 9_800.0, ambient: hex(0xffc9b4), brightness: 900.0, haze: hex(0xffa06e), fog: (60.0, 260.0), ..Look::SUNSET },
        Voyage::Storm => Look { sun: hex(0xa9bcdf), lux: 5_200.0, ambient: hex(0x9fb2d8), brightness: 760.0, haze: hex(0x55647a), fog: (26.0, 150.0), tint: Color::WHITE, graded: true, reach: 95.0 },
        Voyage::TimeTrial => Look { sun: hex(0xfff6e0), fog: (80.0, 280.0), ..Look::DAY },
    }
}

/// Noche clara para los fuegos artificiales.
pub fn harbour_look() -> Look {
    Look { sun: hex(0xc6d0ff), lux: 5_800.0, ambient: hex(0xb4b0ee), brightness: 1_050.0, haze: hex(0x5a4a94), fog: (60.0, 260.0), tint: Color::WHITE, ..Look::NIGHT }
}

pub fn roughness(v: Voyage) -> f32 {
    match v {
        Voyage::Calm => 0.16,
        Voyage::Sunset | Voyage::TimeTrial => 0.22,
        Voyage::Storm => 1.15,
    }
}

fn pace(v: Voyage) -> f32 {
    if v == Voyage::Storm { 5.5 } else { 1.7 }
}

fn ripple(x: f32, z: f32) -> f32 {
    let k = TAU / CRESTS;
    0.55 * (k * z + 0.6 * (x * 0.13).sin()).sin() + 0.3 * (2.0 * k * z + x * 0.21 + 1.0).sin() + 0.18 * (3.0 * k * z - x * 0.33).sin()
}

/// Altura del agua en un punto y un momento.
pub fn height(v: Voyage, x: f32, z: f32, t: f32) -> f32 {
    roughness(v) * ripple(x, z - pace(v) * t)
}

#[derive(Component)]
pub struct Swell;
/// Flota: sube, baja y cabecea con la ola que tenga debajo.
#[derive(Component)]
pub struct Afloat {
    pub at: Vec3,
    pub yaw: f32,
    pub size: f32,
}
/// Delfín que salta de lado a lado cada cierto tiempo.
#[derive(Component)]
pub struct Dolphin(f32);
/// Gota de lluvia.
#[derive(Component)]
pub struct Drop(f32);
/// Rayo escondido hasta que le toca.
#[derive(Component)]
pub struct Bolt(usize);
#[derive(Component)]
pub struct Flash;
/// Destello del sol sobre el agua.
#[derive(Component)]
pub struct Glint(f32);
/// Chispa de los fuegos artificiales.
#[derive(Component)]
pub struct Spark {
    v: Vec3,
    t: f32,
    life: f32,
    size: f32,
}

fn water(kit: &mut Kit, v: Voyage, kids: &mut Vec<Entity>) {
    let a = roughness(v);
    let mut g = Geo::new();
    g.tex(Tex::Water).surface(52, 104, false, |u, w| {
        let s = u * 2.0 - 1.0;
        let (x, z) = (130.0 * (0.3 * s + 0.7 * s * s * s), 60.0 - w * 230.0);
        Vec3::new(x, a * ripple(x, z), z)
    }, |_, _| Color::WHITE);
    // Tierra adentro del mapa no hay: lo claro son las crestas, que rompen en espuma.
    let rough = v == Voyage::Storm;
    g.weigh(move |p, _| {
        let crest = ((p.y / a - 0.42) / 0.45).clamp(0.0, 1.0);
        let hull = 1.0 - ((Vec2::new(p.x * 1.1, p.z * 0.6).length() - 3.0) / 6.0).clamp(0.0, 1.0);
        // En el temporal, agua de plomo que rompe en las crestas y contra el casco.
        if rough { Vec4::new(0.85 - 0.3 * crest, 2.0, (0.9 * crest * crest).max(0.8 * hull * hull), 1.0) } else { Vec4::new((0.62 - 0.2 * crest - 0.2 * hull).max(0.05), 0.0, 0.0, 1.0) }
    });
    let m = kit.mats.sea.clone();
    let e = kit.geo(g, &m, Transform::IDENTITY);
    kit.commands.entity(e).insert(Swell);
    kids.push(e);
    kids.push(crate::minigames::shared::water(kit, -1.1 - a, Vec2::splat(230.0), 1.0));
}

fn afloat(kit: &mut Kit, g: Geo, at: Vec3, yaw: f32, size: f32) -> Entity {
    let e = kit.toy(g, Transform::from_translation(at).with_scale(Vec3::splat(size)));
    kit.commands.entity(e).insert(Afloat { at, yaw, size });
    e
}

/// Islote con sus palmeras, su playa y su monte.
fn islet(seed: usize, c: Color) -> Geo {
    let mut g = Geo::new();
    let d = |k: usize| dice(seed * 31 + k);
    g.tex(Tex::Sand).ellipsoid(Vec3::ZERO, Vec3::new(7.5, 0.75, 4.6), hex(0xffe6b0));
    g.tex(Tex::Grass).ellipsoid(Vec3::new(0.4, 0.3, -0.4), Vec3::new(5.4, 1.4, 3.2), c);
    g.tex(Tex::Rock);
    for k in 0..4 {
        g.append(&props::rock(hex(0xcfc4b4), d(k) * 9.0), Transform::from_xyz(d(k + 9) * 9.0 - 4.5, 0.5, 1.6 + d(k + 5) * 1.6).with_scale(Vec3::splat(0.7 + d(k + 20))));
    }
    g.append(&props::rock(hex(0xb7ab98), 3.0 + d(1)), Transform::from_xyz(-1.2, 1.0, -1.4).with_scale(Vec3::new(3.4, 4.6 + 2.0 * d(3), 2.8)));
    g.tex(Tex::Grass).ellipsoid(Vec3::new(-1.2, 3.4, -1.4), Vec3::new(1.9, 1.0, 1.6), lighten(c, 0.06));
    for k in 0..7 {
        let (a, r) = (d(k + 30) * TAU, 1.4 + 3.0 * d(k + 40));
        g.append(&props::palm(d(k + 50) * 1.4 - 0.7), Transform::from_xyz(a.cos() * r * 1.25 + 1.2, 0.9, a.sin() * r * 0.6 + 0.4).with_scale(Vec3::splat(0.75 + 0.45 * d(k + 60))).with_rotation(Quat::from_rotation_y(a)));
    }
    for k in 0..6 {
        g.append(&props::bush(darken(c, 0.12), d(k + 70) * 5.0), Transform::from_xyz(d(k + 80) * 8.0 - 4.0, 1.2, 0.8 + d(k + 90)).with_scale(Vec3::splat(0.8)));
    }
    g
}

/// Velerito lejano.
fn dinghy(c: Color) -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Wood).ellipsoid(Vec3::Y * 0.1, Vec3::new(1.3, 0.42, 0.45), WALNUT).ellipsoid(Vec3::Y * 0.32, Vec3::new(1.16, 0.2, 0.36), CREAM);
    g.capsule(Vec3::Y * 0.3, Vec3::Y * 3.4, 0.05, 0.03, OAK);
    g.tex(Tex::Cloth);
    for (a, b, c) in [(Vec2::new(0.08, 0.7), Vec2::new(1.35, 0.75), c), (Vec2::new(-0.08, 0.7), Vec2::new(-0.95, 0.85), Color::WHITE)] {
        g.prism(&[a, b, Vec2::new(a.x, 3.2)], 0.05, Transform::IDENTITY, c);
    }
    g
}

pub fn buoy(c: Color) -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Plain).lathe(Vec3::NEG_Y * 0.4, &[(0.0, 0.0), (0.7, 0.1), (0.85, 0.4), (0.7, 0.68), (0.3, 0.8), (0.0, 0.8)], 24, c);
    g.lathe(Vec3::Y * 0.02, &[(0.84, 0.0), (0.87, 0.06), (0.82, 0.16)], 24, Color::WHITE);
    for k in 0..4 {
        let a = k as f32 * PI / 2.0 + 0.4;
        g.tex(Tex::Metal).capsule(Vec3::new(a.cos() * 0.42, 0.3, a.sin() * 0.42), Vec3::new(a.cos() * 0.15, 1.6, a.sin() * 0.15), 0.035, 0.03, hex(0x3b4a52));
    }
    g.torus(Vec3::Y * 0.95, 0.29, 0.03, hex(0x3b4a52)).cylinder(Vec3::Y * 1.58, 0.2, 0.06, 0.02, hex(0x3b4a52));
    g.tex(Tex::Lamp).ellipsoid_res(Vec3::Y * 1.78, Vec3::new(0.13, 0.17, 0.13), hex(0xffc04a), 12, 8);
    g
}

/// Bote en el que esperan los siguientes. La borda queda a 0,55.
pub fn rowboat() -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Wood);
    for k in 0..5 {
        let c = if k == 4 { hex(0x2c84a8) } else if k % 2 == 0 { OAK } else { darken(OAK, 0.1) };
        let (a, b) = (k as f32 / 5.0, (k as f32 + 1.0) / 5.0);
        for inside in [false, true] {
            g.surface(32, 1, true, |u, v| {
                let t = if inside { u } else { -u } * TAU;
                let h = a + (b - a) * v;
                let r = 0.45 + 0.55 * h.sqrt() - if inside { 0.06 } else { 0.0 };
                Vec3::new(t.cos().signum() * t.cos().abs().powf(0.8) * 1.75 * r, -0.35 + 0.95 * h + 0.16 * (t.cos()).powi(4) * h, t.sin() * 0.85 * r)
            }, |_, _| if inside { darken(c, 0.25) } else { c });
        }
    }
    g.block(Vec3::Y * 0.06, Vec3::new(1.2, 0.05, 0.5), hex(0xc58f55));
    for s in [-1.0f32, 1.0] {
        g.capsule(Vec3::new(s * 0.3, 0.55, 0.6), Vec3::new(s * 1.5, -0.1, 1.5), 0.04, 0.04, CREAM).ellipsoid_res(Vec3::new(s * 1.62, -0.16, 1.6), Vec3::new(0.24, 0.04, 0.12), CREAM, 10, 6);
    }
    g
}

fn dolphin() -> Geo {
    let (c, belly) = (hex(0x5d8fb8), hex(0xe6f2f8));
    let mut g = Geo::new();
    g.tex(Tex::Plain).tube_tapered(&(0..=10).map(|k| { let t = k as f32 / 10.0; Vec3::new(0.95 - 2.0 * t, 0.32 * (t * PI).sin(), 0.0) }).collect::<Vec<_>>(), |t| 0.08 + 0.26 * ((t * 1.15 + 0.08).min(1.0) * PI).sin().max(0.0), c);
    g.ellipsoid(Vec3::new(0.12, 0.12, 0.0), Vec3::new(0.62, 0.2, 0.2), belly);
    g.capsule(Vec3::new(0.85, 0.05, 0.0), Vec3::new(1.2, -0.04, 0.0), 0.1, 0.05, c);
    g.prism(&[Vec2::new(-0.35, 0.5), Vec2::new(0.1, 0.52), Vec2::new(-0.32, 0.92)], 0.06, Transform::IDENTITY, darken(c, 0.1));
    for s in [-1.0f32, 1.0] {
        g.ellipsoid_res(Vec3::new(-1.15, 0.0, s * 0.22), Vec3::new(0.16, 0.05, 0.26), darken(c, 0.1), 10, 6).ellipsoid_res(Vec3::new(0.3, 0.02, s * 0.32), Vec3::new(0.2, 0.05, 0.16), darken(c, 0.1), 10, 6);
        g.ball(Vec3::new(0.78, 0.13, s * 0.17), 0.035, INK);
    }
    g
}

/// Rayo en zigzag, con sus ramas.
fn bolt(seed: usize) -> Geo {
    let mut g = Geo::new();
    let mut p = Vec3::Y * 34.0;
    let mut pts = vec![p];
    for k in 0..11 {
        p += Vec3::new((dice(seed * 17 + k) - 0.5) * 6.5, -3.4, 0.0);
        pts.push(p);
        if k % 3 == 1 {
            let s = if dice(seed + k * 3) > 0.5 { 1.0 } else { -1.0 };
            g.tube_tapered(&[p, p + Vec3::new(s * 2.4, -2.0, 0.0), p + Vec3::new(s * 3.2, -4.4, 0.0), p + Vec3::new(s * 5.4, -6.0, 0.0)], |t| 0.26 * (1.0 - t) + 0.03, Color::WHITE);
        }
    }
    g.tube_tapered(&pts, |t| 0.6 - 0.32 * t, Color::WHITE);
    g
}

fn gulls(kit: &mut Kit, n: usize, c: Color, kids: &mut Vec<Entity>) {
    let mesh = kit.cached("gaviota de la mar", gull);
    let m = if c == Color::WHITE { None } else { Some(kit.paint(c, true)) };
    let toy = kit.mats.toy.clone();
    for k in 0..n {
        let s = if k % 2 == 0 { 1.0 } else { -1.0f32 };
        let at = Transform::from_xyz(dice(k + 3) * 50.0 - 25.0, 9.0 + 9.0 * dice(k + 13), -9.0 - 22.0 * dice(k + 23))
            .with_rotation(Quat::from_rotation_y(if s > 0.0 { 0.0 } else { PI }) * Quat::from_rotation_x(0.3))
            .with_scale(Vec3::splat(0.9 + 0.5 * dice(k + 31)));
        let mut e = kit.commands.spawn((Mesh3d(mesh.clone()), at, NotShadowCaster, Drift { speed: s * (1.6 + dice(k)), limit: 34.0 }));
        match &m {
            Some(m) => e.insert(MeshMaterial3d(m.clone())),
            None => e.insert(MeshMaterial3d(toy.clone())),
        };
        kids.push(e.id());
    }
}

/// Todo lo que rodea al barco. `progress` (de 0 a 1) acerca la isla de destino.
pub fn spawn(kit: &mut Kit, v: Voyage, progress: f32) -> Vec<Entity> {
    let (low, high) = match v {
        Voyage::Calm => (hex(0xd8f2ff), hex(0x3f9be8)),
        Voyage::TimeTrial => (hex(0xe4f7ff), hex(0x2f86e0)),
        Voyage::Sunset => (hex(0xffc27a), hex(0x7a4f9c)),
        Voyage::Storm => (hex(0x7c8ba0), hex(0x232c40)),
    };
    let mut kids = if v == Voyage::Storm { vec![sky::dome(kit, low, high)] } else { sky::spawn(kit, low, high) };
    water(kit, v, &mut kids);
    let grass = match v {
        Voyage::Sunset => hex(0x8fa05a),
        Voyage::Storm => hex(0x5b7466),
        _ => hex(0x8edb6a),
    };
    kids.push(kit.scenery("islas", v as usize * 32 + (progress * CREW as f32).round() as usize, || isles(grass, progress)));
    for (x, z, c) in [(-11.0f32, 9.5f32, hex(0xe23a3f)), (12.6, 4.5, hex(0x2fae62))] {
        kids.push(afloat(kit, buoy(c), Vec3::new(x, 0.0, z), x, 1.0));
    }
    match v {
        Voyage::Calm | Voyage::TimeTrial => {
            gulls(kit, 7, Color::WHITE, &mut kids);
            for (k, (x, z, c)) in [(-24.0f32, -34.0f32, CORAL), (20.0, -48.0, hex(0xffc93a)), (4.0, -70.0, hex(0x6fd0c4))].into_iter().enumerate() {
                let e = kit.toy(dinghy(c), Transform::from_xyz(x, 0.0, z).with_scale(Vec3::splat(1.7)).with_rotation(Quat::from_rotation_y(k as f32 * PI)));
                kit.commands.entity(e).insert(Drift { speed: if k == 1 { -0.9 } else { 0.8 }, limit: 60.0 });
                kids.push(e);
            }
            for k in 0..3 {
                let e = kit.toy(dolphin(), Transform::from_scale(HIDDEN));
                kit.commands.entity(e).insert(Dolphin(k as f32));
                kids.push(e);
            }
            if v == Voyage::TimeTrial {
                // Calle de regata: boyas de colores y banderas a cuadros.
                for k in 0..10 {
                    let (side, j) = (if k % 2 == 0 { -1.0 } else { 1.0 }, (k / 2) as f32);
                    let mut g = Geo::new();
                    g.append(&buoy(PLAYER_COLORS[k % 8]), Transform::IDENTITY);
                    g.append(&flag(if k % 4 < 2 { hex(0xffc21a) } else { CORAL }, 2.6), Transform::from_xyz(0.0, 1.6, 0.0));
                    kids.push(afloat(kit, g, Vec3::new(side * (8.6 + j * 2.6), 0.0, -2.0 - j * 9.0), k as f32, 1.0));
                }
                let e = kit.toy(blimp(hex(0xef3e7f)), Transform::from_xyz(-15.0, 12.0, -20.0).with_scale(Vec3::splat(1.5)));
                kit.commands.entity(e).insert(Drift { speed: 0.6, limit: 40.0 });
                kids.push(e);
            }
        }
        Voyage::Sunset => {
            gulls(kit, 6, hex(0x5a2f55), &mut kids);
            // Un sol enorme, medio metido en el agua, con su halo y su camino de luz.
            let light = crate::minigames::decor::light_material(kit);
            let at = Vec3::new(-47.0, 10.5, -165.0);
            let mut halo = Geo::new();
            for k in 0..14 {
                let r = 19.0 + 3.8 * k as f32;
                halo.disc_z(Vec3::Z * r * -0.02, r, hex(0xff9a4a).with_alpha(0.052 - 0.0028 * k as f32));
            }
            let e = kit.geo(halo, &light, Transform::from_translation(at));
            kids.push(e);
            let mut disc = Geo::new();
            disc.disc_z(Vec3::ZERO, 18.0, Color::WHITE);
            // Sin bruma: es lo que más brilla.
            let glow = sun(kit);
            let d = kit.geo(disc, &glow, Transform::from_translation(at + Vec3::Z * 2.0));
            kit.commands.entity(d).insert(NotShadowCaster);
            kids.push(d);
            let glint = kit.cached("destello del ocaso", || {
                let mut g = Geo::new();
                g.ellipsoid_res(Vec3::ZERO, Vec3::new(1.0, 0.02, 0.16), hex(0xffc46a).with_alpha(0.75), 12, 4);
                g
            });
            for k in 0..90 {
                let t = dice(k + 9).powf(0.7);
                let z = 14.0 - 150.0 * t;
                let x = at.x * (0.18 + 0.82 * t) + (dice(k + 200) - 0.5) * (7.0 + 24.0 * t);
                let e = kit.commands.spawn((Mesh3d(glint.clone()), MeshMaterial3d(light.clone()), Transform::from_xyz(x, 0.28, z), NotShadowCaster, Glint(k as f32 + 100.0 * t))).id();
                kids.push(e);
            }
            // Nubes encendidas por debajo.
            for k in 0..6 {
                let c = kit.paint([hex(0xff9d7a), hex(0xd9718a), hex(0xffc08a)][k % 3], true);
                let mesh = kit.cached_kind("nube de ocaso", k % 3, || props::cloud(k % 3));
                let e = kit.commands.spawn((Mesh3d(mesh), MeshMaterial3d(c), Transform::from_xyz(-95.0 + 37.0 * k as f32, 26.0 + 9.0 * dice(k), -150.0).with_scale(Vec3::new(24.0, 3.4, 4.0)), NotShadowCaster, Drift { speed: 0.5, limit: 130.0 })).id();
                kids.push(e);
            }
        }
        Voyage::Storm => storm(kit, &mut kids),
    }
    kids
}

/// Las islas del horizonte y, entre ellas, el destino.
fn isles(grass: Color, progress: f32) -> Geo {
    let mut far = Geo::new();
    for (k, (x, z, s)) in [(-46.0f32, -62.0f32, 1.9f32), (58.0, -84.0, 2.6), (-88.0, -104.0, 3.2)].into_iter().enumerate() {
        far.append(&islet(k + 1, grass), Transform::from_xyz(x, -0.4, z).with_scale(Vec3::splat(s)).with_rotation(Quat::from_rotation_y(k as f32 * 0.8 - 0.5)));
    }
    // El destino, con su faro: cada personaje a bordo lo acerca un poco.
    let goal = Vec3::new(30.0, -0.5, -92.0 + 46.0 * progress);
    far.append(&islet(7, grass), Transform::from_translation(goal).with_scale(Vec3::splat(1.7)));
    far.append(&lighthouse(), Transform::from_translation(goal + Vec3::new(-6.5, 1.2, 4.0)).with_scale(Vec3::splat(1.6)));
    far
}

fn storm(kit: &mut Kit, kids: &mut Vec<Entity>) {
    for k in 0..16 {
        let c = kit.paint([hex(0x4a5468), hex(0x384257), hex(0x5c677c)][k % 3], false);
        let mesh = kit.cached_kind("nubarrón", k % 3, || props::cloud(k % 3));
        let (row, col) = (k / 8, (k % 8) as f32);
        let at = Transform::from_xyz((col - 3.5) * 21.0 + row as f32 * 9.0, 25.0 + 6.0 * dice(k) - row as f32 * 2.0, -40.0 - 34.0 * row as f32).with_scale(Vec3::new(19.0, 9.0, 12.0)).with_rotation(Quat::from_rotation_y(k as f32 * 2.0));
        kids.push(kit.commands.spawn((Mesh3d(mesh), MeshMaterial3d(c), at, NotShadowCaster, Drift { speed: 1.8 + dice(k + 5), limit: 95.0 })).id());
    }
    let drop = kit.cached("gota de tormenta", || {
        let mut g = Geo::new();
        g.capsule(Vec3::ZERO, Vec3::Y, 0.012, 0.006, Color::WHITE);
        g
    });
    let m = kit.material("lluvia", hex(0xcfe0ff), |c| StandardMaterial { base_color: c.with_alpha(0.38), unlit: true, alpha_mode: AlphaMode::Blend, ..default() });
    for k in 0..260 {
        let at = Transform::from_xyz(dice(k) * 40.0 - 18.0, dice(k + 300) * 22.0, 22.0 - 34.0 * dice(k + 600)).with_rotation(Quat::from_rotation_z(-0.3)).with_scale(Vec3::new(1.0, 0.9 + dice(k + 40), 1.0));
        kids.push(kit.commands.spawn((Mesh3d(drop.clone()), MeshMaterial3d(m.clone()), at, NotShadowCaster, Drop(24.0 + 10.0 * dice(k + 7)))).id());
    }
    let white = kit.material("rayo", Color::linear_rgb(6.0, 7.0, 9.0), |c| StandardMaterial { base_color: c, unlit: true, fog_enabled: false, ..default() });
    for k in 0..3 {
        let mesh = kit.cached_kind("rayo", k, || bolt(k + 2));
        let at = Transform::from_xyz([-30.0, 25.0, -21.0][k], -2.0, [-70.0, -86.0, -100.0][k]).with_scale(HIDDEN);
        kids.push(kit.commands.spawn((Mesh3d(mesh), MeshMaterial3d(white.clone()), at, NotShadowCaster, Bolt(k))).id());
    }
    let flash = lamp(kit, Vec3::new(-14.0, 22.0, 16.0), hex(0xd6e2ff), 0.0, 120.0);
    kit.commands.entity(flash).insert(Flash);
    kids.push(flash);
    // Barriles y tablas a la deriva.
    for (k, (x, z)) in [(8.6f32, 11.0f32), (-13.0, 2.0), (15.0, -8.0)].into_iter().enumerate() {
        let mut g = Geo::new();
        g.append(&props::barrel(hex(0x39506e)), Transform::from_xyz(-0.55, 0.0, 0.0).with_rotation(Quat::from_rotation_z(-PI / 2.0)));
        kids.push(afloat(kit, g, Vec3::new(x, 0.1, z), k as f32 * 1.7, 1.1));
    }
}

/// Puerto de noche engalanado: a los dos lados, muelles con casitas; al fondo, el pueblo.
pub fn harbour(kit: &mut Kit) -> Vec<Entity> {
    let mut kids = vec![sky::dome(kit, hex(0xb06aa8), hex(0x1a2262))];
    water(kit, Voyage::Calm, &mut kids);
    let mut g = Geo::new();
    for side in [-1.0f32, 1.0] {
        g.tex(Tex::Masonry).block(Vec3::new(side * 16.5, -0.2, -6.0), Vec3::new(6.0, 1.5, 26.0), hex(0xcabfae));
        for k in 0..9 {
            let z = 16.0 - 5.4 * k as f32;
            g.tex(Tex::Wood).capsule(Vec3::new(side * 10.3, -1.5, z), Vec3::new(side * 10.3, 1.9, z), 0.2, 0.18, WALNUT);
            g.tex(Tex::Bark).torus(Vec3::new(side * 10.3, 1.45, z), 0.21, 0.05, CREAM);
            if k % 2 == 0 {
                g.append(&lamp_post(), Transform::from_xyz(side * 11.4, 1.3, z - 2.0));
            }
        }
        for k in 0..6 {
            let c = [hex(0xffc9a8), hex(0xa8dcd9), hex(0xffe39a), hex(0xf6a8b8), hex(0xc6b8f2), hex(0xfff0dc)][(k + if side > 0.0 { 3 } else { 0 }) % 6];
            let h = house(4.2, 4.2 + 1.8 * dice(k + 4), c, k + if side > 0.0 { 9 } else { 1 });
            g.append(&h, Transform::from_xyz(side * 17.4, 1.3, 11.0 - 6.6 * k as f32).with_rotation(Quat::from_rotation_y(-side * PI / 2.0)));
        }
        string_lights(&mut g, Vec3::new(side * 11.4, 4.5, 14.0), Vec3::new(side * 11.4, 4.5, -22.0), 1.0);
        bunting(&mut g, Vec3::new(side * 14.6, 7.0, 4.0), Vec3::new(side * 6.5, 15.5, -13.0), 1.4);
    }
    // El fondo del puerto: paseo, casas en alto y el faro.
    g.tex(Tex::Masonry).block(Vec3::new(0.0, -0.2, -34.0), Vec3::new(34.0, 1.5, 5.0), hex(0xbfb4a6));
    g.tex(Tex::Grass).ellipsoid(Vec3::new(0.0, 0.0, -52.0), Vec3::new(52.0, 13.0, 17.0), hex(0x5d8f62));
    for k in 0..15 {
        let x = (k as f32 - 7.0) * 5.0;
        let (row, c) = (k % 2, [hex(0xffd9b0), hex(0x9fd4dc), hex(0xf7b0a8), hex(0xffe9a8)][k % 4]);
        g.append(&house(4.0, 4.0 + 2.0 * dice(k), c, k), Transform::from_xyz(x, if row == 0 { 1.2 } else { 7.4 - 0.004 * x * x }, if row == 0 { -33.0 } else { -38.5 }));
    }
    g.append(&lighthouse(), Transform::from_xyz(-24.0, 1.0, -27.0).with_scale(Vec3::splat(2.3)));
    for x in [-1.0f32, 1.0] {
        bunting(&mut g, Vec3::new(0.0, 19.0, -34.0), Vec3::new(x * 30.0, 9.0, -30.0), 2.0);
    }
    kids.push(kit.toy(g, Transform::IDENTITY));
    let mut lights = Geo::new();
    lights.tex(Tex::Plain);
    for k in 0..130 {
        let (a, e) = (dice(k) * PI, 0.16 + 1.1 * dice(k + 140));
        let d = Vec3::new(a.cos() * e.cos(), e.sin(), -a.sin() * e.cos());
        lights.append(&star(0.5 + 0.5 * dice(k + 280), hex(0xfff6d8)), Transform::from_translation(d * 205.0).looking_at(Vec3::ZERO, Vec3::Y));
    }
    let glow = kit.mats.glow.clone();
    let e = kit.geo(lights, &glow, Transform::IDENTITY);
    kit.commands.entity(e).insert(NotShadowCaster);
    kids.push(e);
    let light = crate::minigames::decor::light_material(kit);
    let b = kit.geo(beam(hex(0xfff0b8), 60.0, 7.0), &light, Transform::from_xyz(-24.0, 13.8, -27.0).with_rotation(Quat::from_rotation_z(1.35)));
    kit.commands.entity(b).insert(NotShadowCaster);
    kids.push(b);
    for (x, z) in [(-9.5f32, 8.0f32), (9.5, 8.0), (0.0, 14.0)] {
        kids.push(lamp(kit, Vec3::new(x, 6.5, z), hex(0xffc27a), 1_100_000.0, 32.0));
    }
    for (k, (x, z, c)) in [(-8.4f32, -14.0f32, CORAL), (8.2, -17.0, hex(0x6fd0c4)), (-7.8, 4.0, hex(0xffc93a))].into_iter().enumerate() {
        kids.push(afloat(kit, dinghy(c), Vec3::new(x, 0.0, z), [0.5, 2.7, 0.35][k], 1.25));
    }
    kids
}

/// Más claro que el blanco: así no lo apaga el revelado de la imagen.
fn sun(kit: &mut Kit) -> Handle<StandardMaterial> {
    kit.material("sol del ocaso", Color::linear_rgb(5.0, 3.1, 1.15), |c| StandardMaterial { base_color: c, unlit: true, fog_enabled: false, ..default() })
}

/// Mar, sol y nubes de la tarjeta del menú.
pub fn card(kit: &mut Kit, kids: &mut Vec<Entity>) {
    kids.push(sky::dome(kit, hex(0xffc58a), hex(0x5f6fd0)));
    water(kit, Voyage::Sunset, kids);
    let glow = sun(kit);
    let mut g = Geo::new();
    g.disc_z(Vec3::new(-16.0, 13.0, -88.0), 15.0, Color::WHITE);
    kids.push(kit.geo(g, &glow, Transform::IDENTITY));
    let mut far = Geo::new();
    far.append(&islet(1, hex(0x6fc06a)), Transform::from_xyz(25.0, -0.4, -42.0).with_scale(Vec3::splat(1.6)));
    far.append(&islet(2, hex(0x6fc06a)), Transform::from_xyz(-40.0, -0.4, -58.0).with_scale(Vec3::splat(1.9)));
    kids.push(kit.toy(far, Transform::IDENTITY));
}

/// Un fuego artificial: bola de chispas de dos colores.
pub fn firework(kit: &mut Kit, k: usize) {
    let r = rand::random::<f32>;
    let at = Vec3::new(if k.is_multiple_of(2) { -1.0 } else { 1.0 } * (9.5 + 9.0 * r()), 11.5 + 6.0 * r(), -8.0 - 9.0 * r());
    let mesh = kit.ball();
    let mats = [PLAYER_COLORS[k % 8], PLAYER_COLORS[(k + 3) % 8]].map(|c| kit.paint(lighten(c, 0.3), true));
    const N: usize = 60;
    for i in 0..N {
        let d = sphere_dir(i as f32 * 0.618, ((i as f32 + 0.5) / N as f32 * 2.0 - 1.0).asin() / PI + 0.5);
        let v = d * if i % 3 == 0 { 4.5 } else { 8.5 } * (0.9 + 0.2 * r());
        kit.commands.spawn((Mesh3d(mesh.clone()), MeshMaterial3d(mats[i % 2].clone()), Transform::from_translation(at).with_scale(HIDDEN), Spark { v, t: 0.0, life: 1.5 + 0.5 * r(), size: 0.3 + 0.14 * r() }, NotShadowCaster, SceneRoot, DespawnOnExit(Screen::Party)));
    }
    crate::audio::sfx(&mut kit.commands, if k.is_multiple_of(3) { Sfx::Rocket } else { Sfx::Burst });
}

type Lights<'w, 's> = Query<'w, 's, &'static mut PointLight, With<Flash>>;

/// Mueve la mar y todo lo que hay en ella.
pub fn alive(
    mut commands: Commands,
    time: Res<Time>,
    g: Res<Sailing>,
    mut last: Local<usize>,
    mut lights: Lights,
    mut mood: ResMut<Mood>,
    mut bright: Local<bool>,
    mut all: ParamSet<(
        Query<&mut Transform, With<Swell>>,
        Query<(&Afloat, &mut Transform)>,
        Query<(&Dolphin, &mut Transform)>,
        Query<(&Drop, &mut Transform)>,
        Query<(&Bolt, &mut Transform)>,
        Query<(&Glint, &mut Transform)>,
        Query<(Entity, &mut Spark, &mut Transform)>,
    )>,
) {
    let (dt, t) = (time.delta_secs(), time.elapsed_secs());
    let v = if g.home() { Voyage::Calm } else { g.voyage };
    all.p0().iter_mut().for_each(|mut m| m.translation.z = (pace(v) * t).rem_euclid(CRESTS));
    for (f, mut m) in &mut all.p1() {
        let h = |dx: f32, dz: f32| height(v, f.at.x + dx, f.at.z + dz, t);
        m.translation = f.at + Vec3::Y * h(0.0, 0.0);
        m.rotation = Quat::from_euler(EulerRot::ZXY, (h(0.7, 0.0) - h(-0.7, 0.0)) * 0.5 + 0.06 * (t * 1.3 + f.yaw).sin(), (h(0.0, -0.7) - h(0.0, 0.7)) * 0.5, f.yaw);
        m.scale = Vec3::splat(f.size);
    }
    for (d, mut m) in &mut all.p2() {
        // Saltan en fila, con un rato bajo el agua entre medias.
        let c = (t - d.0 * 0.38).rem_euclid(9.0);
        let round = ((t - d.0 * 0.38) / 9.0).floor();
        let side = if round.rem_euclid(2.0) < 1.0 { 1.0f32 } else { -1.0 };
        let k = c / 1.5;
        m.scale = if k < 1.0 { Vec3::splat(1.05) } else { HIDDEN };
        m.translation = Vec3::new(side * (10.0 + d.0 * 1.5 - 5.0 * k) , -0.7 + 11.0 * k * (1.0 - k), -5.0 - d.0 * 1.6);
        m.rotation = Quat::from_rotation_y(if side > 0.0 { PI } else { 0.0 }) * Quat::from_rotation_z(1.15 * (1.0 - 2.0 * k));
    }
    for (d, mut m) in &mut all.p3() {
        m.translation += Vec3::new(-0.31, -1.0, 0.0) * d.0 * dt;
        if m.translation.y < -0.5 {
            m.translation += Vec3::new(0.31, 1.0, 0.0) * 23.0;
        }
    }
    // Un rayo cada 5 s, con dos fogonazos; el trueno llega un poco después.
    let turn = (t / 5.3) as usize;
    let k = t.rem_euclid(5.3);
    let lit = (k < 0.09) || (0.16..0.34).contains(&k);
    for (b, mut m) in &mut all.p4() {
        m.scale = if lit && b.0 == turn % 3 { Vec3::ONE } else { HIDDEN };
    }
    if lit != *bright && v == Voyage::Storm {
        // El fogonazo aclara el cielo entero.
        *bright = lit;
        let calm = look(v);
        mood.cut(if lit { Look { haze: hex(0xaebcd6), brightness: 1_700.0, tint: Color::linear_rgb(1.9, 1.95, 2.1), ..calm } } else { calm });
    }
    for mut l in &mut lights {
        l.intensity = if lit { 34_000_000.0 } else { l.intensity * (-9.0 * dt).exp() };
        if *last != turn && k > 0.5 {
            *last = turn;
            crate::audio::sfx(&mut commands, Sfx::Quake);
        }
    }
    for (s, mut m) in &mut all.p5() {
        let k = 0.5 + 0.5 * (t * (1.3 + (s.0 * 0.37).fract()) + s.0 * 2.4).sin();
        m.scale = Vec3::new(0.5 + 1.5 * k + s.0 * 0.012, 1.0, 0.6 + k + s.0 * 0.01) * k.max(0.05);
        m.translation.y = 0.12 + height(v, m.translation.x, m.translation.z, t).max(0.0);
    }
    for (e, mut s, mut m) in &mut all.p6() {
        s.t += dt;
        if s.t >= s.life {
            commands.entity(e).despawn();
            continue;
        }
        s.v = s.v * (-1.5 * dt).exp() - Vec3::Y * 2.6 * dt;
        m.translation += s.v * dt;
        m.scale = Vec3::splat(s.size * (1.0 - (s.t / s.life).powi(3)));
    }
}
