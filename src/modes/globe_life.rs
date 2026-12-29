//! La vida de Gira mundial: aviones con su estela, barcos, ballenas, gaviotas, un globo y nubes
//! que pasean su sombra. Nada de esto cuenta para la partida.

use std::f32::consts::{PI, TAU};

use bevy::light::NotShadowCaster;
use bevy::prelude::*;

use super::globe_atlas::project;
use super::globe_sights as sights;
use crate::geo::*;
use crate::kit::Kit;
use crate::props;
use crate::textures::{Painter, Tex};
use crate::ui::scenery::CameraRig;

#[derive(Component, Clone, Copy)]
pub enum Life {
    /// Vueltas en óvalo: centro, radios, vueltas por segundo (el signo es el sentido) y fase.
    /// Lo que flota cabecea; lo que vuela se inclina en la curva.
    Lap { center: Vec3, r: Vec2, speed: f32, phase: f32, afloat: bool },
    /// Hélices y rotores.
    Spin { axis: Vec3, speed: f32 },
    Whale { home: Vec3, phase: f32 },
    /// El chorro de una ballena.
    Spout { phase: f32 },
    /// Ala de gaviota: 1 la derecha, -1 la izquierda.
    Wing { side: f32, phase: f32 },
    Cloud { home: Vec3, size: f32, phase: f32 },
}

/// Óvalos de los barcos: (longitud, latitud), radios y vueltas por segundo.
const SHIPS: [((f32, f32), (f32, f32), f32); 6] = [
    ((-47.0, 34.0), (2.6, 1.1), 0.030),
    ((-13.0, -22.0), (1.5, 3.0), -0.026),
    ((76.0, -8.0), (3.2, 1.2), 0.026),
    ((-128.0, -41.0), (2.2, 1.0), -0.032),
    ((-146.0, 36.0), (1.6, 1.8), 0.030),
    ((164.0, 14.0), (1.5, 2.6), -0.028),
];
/// Los aviones: óvalo, altura y vueltas por segundo.
const PLANES: [((f32, f32), (f32, f32), f32, f32); 3] = [((-38.0, 30.0), (14.0, 8.0), 7.0, 0.020), ((70.0, 10.0), (17.0, 9.0), 8.2, -0.017), ((-150.0, -10.0), (7.0, 13.0), 6.4, 0.022)];
const WHALES: [(f32, f32); 3] = [(-36.0, 24.0), (66.0, -33.0), (-138.0, 22.0)];
const FLOCKS: [((f32, f32), f32); 4] = [((-34.0, 10.0), 3.4), ((60.0, 4.0), 3.0), ((160.0, 32.0), 2.6), ((2.0, -14.0), 2.8)];
/// Las nubes bajas viven sobre el mar y los hielos, donde no tapan casillas.
const CLOUDS: [((f32, f32), f32); 9] = [
    ((-46.0, 24.0), 1.5), ((-27.0, -26.0), 1.3), ((66.0, -52.0), 1.5), ((-148.0, 50.0), 1.4), ((-150.0, -34.0), 1.2), ((170.0, 47.0), 1.4), ((168.0, -8.0), 1.2), ((40.0, 79.0), 1.6), ((-6.0, 70.0), 1.1),
];

fn at(d: (f32, f32), y: f32) -> Vec3 {
    let p = project(d);
    Vec3::new(p.x, y, p.y)
}

/// Estela: dos trazos que se abren y se borran hacia atrás.
fn trace(gap: f32, open: f32, long: f32, wide: f32) -> Geo {
    let mut g = Geo::new();
    for s in [-1.0f32, 1.0] {
        g.tex(Tex::Plain).surface(1, 8, false, |u, v| {
            let w = wide * (0.35 + v) * (u - 0.5) * 2.0;
            Vec3::new(s * (gap + open * v) - w, 0.0, -long * v)
        }, |p, _| Color::WHITE.with_alpha((1.0 + p.z / long).clamp(0.0, 1.0).powf(0.8)));
        // La misma cara, vista desde abajo.
        g.surface(1, 8, false, |u, v| {
            let w = wide * (0.35 + v) * (u - 0.5) * 2.0;
            Vec3::new(s * (gap + open * v) + w, 0.0, -long * v)
        }, |p, _| Color::WHITE.with_alpha((1.0 + p.z / long).clamp(0.0, 1.0).powf(0.8)));
    }
    g
}

/// Rosa de los vientos, para el rincón más vacío del Pacífico.
fn rose_image() -> Image {
    let v = Vec2::new;
    let (ink, gold) = (hex(0xeafaff), hex(0xffe9a8));
    let mut a = Painter::new(384, ink.with_alpha(0.0));
    let ring = |a: &mut Painter, r: f32, w: f32| {
        a.fill(ink.with_alpha(0.85), |q| (q.length() - r).abs() - w);
    };
    ring(&mut a, 0.72, 0.012);
    ring(&mut a, 0.62, 0.006);
    for k in 0..32 {
        let d = Vec2::from_angle(k as f32 / 32.0 * TAU);
        a.line(&[d * 0.64, d * if k % 4 == 0 { 0.7 } else { 0.67 }], 0.008, ink);
    }
    for (turn, long, wide) in [(PI / 4.0, 0.5, 0.11), (0.0, 0.7, 0.14)] {
        for k in 0..4 {
            let d = Vec2::from_angle(turn + k as f32 * PI / 2.0);
            let (l, r) = (Vec2::from_angle(turn + k as f32 * PI / 2.0 + PI / 4.0) * wide, Vec2::from_angle(turn + k as f32 * PI / 2.0 - PI / 4.0) * wide);
            a.polygon(&[Vec2::ZERO, l, d * long], if turn == 0.0 { gold } else { ink });
            a.polygon(&[Vec2::ZERO, r, d * long], if turn == 0.0 { hex(0xe0a03a) } else { hex(0x7cc4de) });
        }
    }
    a.circle(Vec2::ZERO, 0.055, ink);
    for (t, p) in [("N", v(0.0, 0.86)), ("S", v(0.0, -0.86)), ("E", v(0.86, 0.0)), ("O", v(-0.86, 0.0))] {
        a.text(t, p, 0.0, 0.2, ink);
    }
    a.image()
}

pub fn rose(kit: &mut Kit) -> Handle<StandardMaterial> {
    let image = kit.images.add(rose_image());
    kit.materials.add(StandardMaterial { base_color_texture: Some(image), base_color: Color::WHITE.with_alpha(0.8), alpha_mode: AlphaMode::Blend, unlit: true, ..default() })
}

/// Hélice de un transporte, colgada de él.
pub fn spinner(kit: &mut Kit, parent: Entity, copter: bool) {
    let mesh = if copter { kit.cached("gira: rotor", sights::rotor) } else { kit.cached("gira: hélice", sights::propeller) };
    let toy = kit.mats.toy.clone();
    let (at, axis) = if copter { (Vec3::new(0.0, 2.14, -0.1), Vec3::Y) } else { (Vec3::new(0.0, 0.0, 1.21), Vec3::Z) };
    let e = kit.commands.spawn((Mesh3d(mesh), MeshMaterial3d(toy), Transform::from_translation(at), NotShadowCaster, Life::Spin { axis, speed: if copter { 15.0 } else { 24.0 } })).id();
    kit.adopt(parent, &[e]);
}

/// Estela de espuma o de vapor detrás de algo.
pub fn wake(kit: &mut Kit, parent: Entity, afloat: bool) {
    let mesh = if afloat { kit.cached("gira: estela", || trace(0.3, 0.75, 3.4, 0.13)) } else { kit.cached("gira: vapor", || trace(0.5, 0.06, 6.5, 0.07)) };
    let m = kit.material("gira: estelas", Color::WHITE, |c| StandardMaterial { base_color: c.with_alpha(0.75), alpha_mode: AlphaMode::Blend, unlit: true, ..default() });
    let e = kit.commands.spawn((Mesh3d(mesh), MeshMaterial3d(m), Transform::from_xyz(0.0, if afloat { 0.05 } else { -0.12 }, -0.7), NotShadowCaster)).id();
    kit.adopt(parent, &[e]);
}

/// Puebla el mundo. Devuelve lo que hay que colgar de la escena.
pub fn spawn(kit: &mut Kit, rose: Handle<StandardMaterial>) -> Vec<Entity> {
    let toy = kit.mats.toy.clone();
    let mut all = vec![];
    let mesh = kit.cached("gira: barco", sights::ship);
    for (k, (d, r, speed)) in SHIPS.into_iter().enumerate() {
        let life = Life::Lap { center: at(d, 0.02), r: Vec2::new(r.0, r.1), speed, phase: k as f32 * 0.37, afloat: true };
        let e = kit.commands.spawn((Mesh3d(mesh.clone()), MeshMaterial3d(toy.clone()), Transform::from_scale(Vec3::splat(0.62)), life)).id();
        wake(kit, e, true);
        all.push(e);
    }
    let mesh = kit.cached("gira: avión de línea", sights::airliner);
    for (k, (d, r, y, speed)) in PLANES.into_iter().enumerate() {
        let life = Life::Lap { center: at(d, y), r: Vec2::new(r.0, r.1), speed, phase: k as f32 * 0.31, afloat: false };
        let e = kit.commands.spawn((Mesh3d(mesh.clone()), MeshMaterial3d(toy.clone()), Transform::from_scale(Vec3::splat(0.8)), life)).id();
        wake(kit, e, false);
        all.push(e);
    }
    let (body, drops) = (kit.cached("gira: ballena", sights::whale), kit.cached("gira: chorro", || {
        let mut g = Geo::new();
        for k in 0..16 {
            let (t, a) = (k as f32 / 15.0, k as f32 * 2.4);
            let r = 0.05 + 0.26 * t * t;
            g.tex(Tex::Plain).ball(Vec3::new(a.cos() * r, 0.1 + t * 0.95 - 0.3 * t.powi(4), a.sin() * r), 0.04 + 0.06 * t, Color::WHITE);
        }
        g
    }));
    for (k, d) in WHALES.into_iter().enumerate() {
        let phase = k as f32 * 3.1;
        let e = kit.commands.spawn((Mesh3d(body.clone()), MeshMaterial3d(toy.clone()), Transform::IDENTITY, Life::Whale { home: at(d, 0.0), phase })).id();
        let s = kit.commands.spawn((Mesh3d(drops.clone()), MeshMaterial3d(toy.clone()), Transform::from_scale(Vec3::splat(1e-3)), NotShadowCaster, Life::Spout { phase })).id();
        kit.adopt(e, &[s]);
        all.push(e);
    }
    let (right, left) = (kit.cached("gira: gaviota", || sights::gull(true)), kit.cached("gira: ala", || sights::gull(false)));
    for (k, (d, r)) in FLOCKS.into_iter().enumerate() {
        for i in 0..5usize {
            let (row, side) = ((i as f32 + 1.0) / 2.0, if i % 2 == 0 { 1.0 } else { -1.0 });
            // En uve, detrás de la primera.
            let back = 0.022 * row.floor();
            let r = Vec2::splat(r + side * 0.36 * row.floor());
            let life = Life::Lap { center: at(d, 3.0 + 0.4 * k as f32), r, speed: 0.045, phase: k as f32 * 0.23 - back, afloat: false };
            let e = kit.commands.spawn((Transform::from_scale(Vec3::splat(0.8)), Visibility::default(), life)).id();
            let phase = i as f32 * 0.7 + k as f32;
            let wings = [(right.clone(), 1.0f32), (left.clone(), -1.0)].map(|(m, side)| kit.commands.spawn((Mesh3d(m), MeshMaterial3d(toy.clone()), Transform::IDENTITY, NotShadowCaster, Life::Wing { side, phase })).id());
            kit.adopt(e, &wings);
            all.push(e);
        }
    }
    let mesh = kit.cached("gira: globo", sights::hot_air);
    let life = Life::Lap { center: at((-20.0, 60.0), 3.4), r: Vec2::new(4.0, 1.4), speed: 0.008, phase: 0.1, afloat: true };
    all.push(kit.commands.spawn((Mesh3d(mesh), MeshMaterial3d(toy.clone()), Transform::from_scale(Vec3::splat(0.55)), life)).id());
    let soft = kit.material("gira: nubes", Color::WHITE, |c| StandardMaterial { base_color: c, perceptual_roughness: 1.0, reflectance: 0.0, emissive: LinearRgba::rgb(0.32, 0.36, 0.42), ..default() });
    for (k, (d, size)) in CLOUDS.into_iter().enumerate() {
        let mesh = kit.cached_kind("gira: nube", k % 3, || props::cloud(k % 3));
        let life = Life::Cloud { home: at(d, 4.6 + 0.5 * (k % 3) as f32), size, phase: k as f32 * 1.9 };
        all.push(kit.commands.spawn((Mesh3d(mesh), MeshMaterial3d(soft.clone()), Transform::from_scale(Vec3::splat(size)), life)).id());
    }
    let plate = kit.cached("gira: lámina", || {
        let mut g = Geo::new();
        g.disc(Vec3::ZERO, 1.0, Color::WHITE);
        g.map_uv(|p| Vec2::new(0.5 + p.x / 2.0, 0.5 + p.z / 2.0));
        g
    });
    all.push(kit.commands.spawn((Mesh3d(plate), MeshMaterial3d(rose), Transform::from_translation(at((-139.0, -3.0), 0.06)).with_scale(Vec3::splat(3.1)), NotShadowCaster)).id());
    all
}

/// Segundos entre dos saltos de una ballena, y lo que dura cada uno.
const DIVE: (f32, f32) = (11.0, 4.4);

pub fn live(time: Res<Time>, rig: Res<CameraRig>, mut q: Query<(&Life, &mut Transform)>) {
    let now = time.elapsed_secs();
    for (life, mut t) in &mut q {
        match *life {
            Life::Lap { center, r, speed, phase, afloat } => {
                let a = (now * speed + phase) * TAU;
                t.translation = center + Vec3::new(a.cos() * r.x, 0.0, a.sin() * r.y);
                let d = Vec2::new(-a.sin() * r.x, a.cos() * r.y) * speed.signum();
                let yaw = Quat::from_rotation_y(d.x.atan2(d.y));
                t.rotation = if afloat {
                    t.translation.y += 0.03 * (now * 1.7 + phase * 9.0).sin();
                    yaw * Quat::from_rotation_z(0.05 * (now * 1.3 + phase * 7.0).sin()) * Quat::from_rotation_x(0.04 * (now * 1.7 + phase * 5.0).cos())
                } else {
                    // Que ningún avión se plante delante de la cámara.
                    t.scale = Vec3::splat(0.8 * ((t.translation.distance(rig.eye) - 7.0) / 5.0).clamp(1e-3, 1.0));
                    yaw * Quat::from_rotation_z(0.28 * speed.signum())
                };
            }
            Life::Spin { axis, speed } => t.rotation = Quat::from_axis_angle(axis, (now * speed) % TAU),
            Life::Whale { home, phase } => {
                let c = (now + phase) % DIVE.0;
                let k = (c / DIVE.1).min(1.0);
                // Asoma, sopla y se zambulle enseñando la cola.
                let arc = (k * PI).sin();
                let lap = ((now + phase) / DIVE.0).floor() * 1.9;
                let yaw = Quat::from_rotation_y(lap);
                t.translation = home + yaw * Vec3::Z * (k * 2.6 - 1.3) + Vec3::Y * (arc * 0.72 - 0.8);
                t.rotation = yaw * Quat::from_rotation_x((k - 0.42) * 1.35);
                t.scale = Vec3::splat(0.85);
            }
            Life::Spout { phase } => {
                let k = (((now + phase) % DIVE.0) / DIVE.1 - 0.24) / 0.34;
                let s = if (0.0..1.0).contains(&k) { (k * PI).sin().powf(0.6) } else { 0.0 };
                t.translation = Vec3::new(0.0, 0.3, 0.45);
                t.scale = Vec3::new(0.6 + 0.4 * k.clamp(0.0, 1.0), 1.0, 0.6 + 0.4 * k.clamp(0.0, 1.0)) * s.max(1e-3);
            }
            Life::Wing { side, phase } => {
                // Baten un rato y planean otro.
                let beat = 0.25 + 0.75 * (0.5 + 0.5 * (now * 0.6 + phase).sin());
                t.rotation = Quat::from_rotation_z(side * (0.12 + 0.5 * beat * (now * 9.0 + phase).sin()));
            }
            Life::Cloud { home, size, phase } => {
                t.translation = home + Vec3::new(2.2 * (now * 0.07 + phase).sin(), 0.15 * (now * 0.4 + phase).sin(), 0.5 * (now * 0.05 + phase).cos());
                // Si se pone entre la cámara y lo que se mira, se aparta encogiéndose.
                let (eye, look) = (rig.eye, rig.look);
                let line = look - eye;
                let k = ((t.translation - eye).dot(line) / line.length_squared().max(1e-4)).clamp(0.0, 1.0);
                let near = (eye + line * k).distance(t.translation);
                let want = size * if eye.y < 30.0 { ((near - 2.0) / 3.0).clamp(0.0, 1.0) } else { 1.0 };
                let s = t.scale.x + (want - t.scale.x) * (time.delta_secs() * 5.0).min(1.0);
                t.scale = Vec3::splat(s.max(1e-3));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modes::globe_atlas::shore;

    #[test]
    fn ships_and_whales_stay_at_sea() {
        for (d, r, _) in SHIPS {
            for k in 0..24 {
                let a = k as f32 / 24.0 * TAU;
                let p = project(d) + Vec2::new(a.cos() * r.0, a.sin() * r.1);
                assert!(shore(p) < -0.35, "el barco de {d:?} encalla en {p}");
            }
        }
        for d in WHALES {
            for k in 0..12 {
                let p = project(d) + Vec2::from_angle(k as f32 / 12.0 * TAU) * 1.7;
                assert!(shore(p) < -0.3, "la ballena de {d:?} vara en {p}");
            }
        }
    }
}
