//! Podio 3D, confeti y tabla de resultados: lo comparten minijuegos y ceremonia final.

use std::f32::consts::TAU;

use bevy::light::NotShadowCaster;
use bevy::prelude::*;

use crate::avatar::Anim;
use crate::booth::Photos;
use crate::geo::*;
use crate::kit::Kit;
use crate::minigames::{Ttl, sky};
use crate::state::*;
use crate::ui::nav::Spring;
use crate::ui::scenery::CameraRig;
use crate::ui::widgets::*;

#[derive(Component)]
pub struct Confetti {
    velocity: Vec3,
    spin: Vec3,
    /// Altura a la que reaparece; `None` = se queda en el suelo.
    respawn: Option<f32>,
    floor: f32,
}

pub fn plugin(app: &mut App) {
    app.add_systems(Update, fall);
}

fn fall(time: Res<Time>, mut q: Query<(&mut Confetti, &mut Transform)>) {
    let dt = time.delta_secs();
    let now = time.elapsed_secs();
    for (mut c, mut t) in &mut q {
        if t.translation.y <= c.floor {
            match c.respawn {
                Some(y) => {
                    t.translation.y = y;
                    c.velocity = Vec3::NEG_Y;
                }
                None => continue,
            }
        }
        // Frena hasta una velocidad de papel cayendo, con balanceo lateral.
        let sway = Vec3::new((now * 2.0 + c.spin.x * 3.0).sin(), 0.0, (now * 1.7 + c.spin.y * 3.0).cos()) * 0.7;
        let target = Vec3::NEG_Y * 1.7 + sway;
        c.velocity = c.velocity.lerp(target, 1.0 - (-1.8 * dt).exp());
        t.translation += c.velocity * dt;
        t.rotate_local(Quat::from_scaled_axis(c.spin * dt * 5.0));
    }
}

/// Lluvia continua (`rain`) o explosión de confeti desde un punto.
pub fn confetti(kit: &mut Kit, center: Vec3, count: usize, rain: bool) -> Vec<Entity> {
    let glow = kit.mats.glow.clone();
    let meshes: Vec<Handle<Mesh>> = PLAYER_COLORS
        .iter()
        .enumerate()
        .map(|(i, c)| {
            kit.cached_kind("confeti", i, || {
                let mut g = Geo::new();
                g.rounded_box(Vec3::ZERO, Vec3::new(0.075, 0.008, 0.045), 0.006, lighten(*c, 0.15));
                g
            })
        })
        .collect();
    let r = || rand::random::<f32>() * 2.0 - 1.0;
    (0..count)
        .map(|i| {
            let (pos, velocity) = if rain {
                (center + Vec3::new(r() * 7.0, 4.0 + r() * 4.0, r() * 3.0), Vec3::NEG_Y)
            } else {
                let a = rand::random::<f32>() * TAU;
                (center, Vec3::new(a.cos() * 4.0, 5.0 + 4.0 * rand::random::<f32>(), a.sin() * 4.0))
            };
            let e = kit.commands.spawn((
                Mesh3d(meshes[i % meshes.len()].clone()),
                MeshMaterial3d(glow.clone()),
                Transform::from_translation(pos),
                NotShadowCaster,
                Confetti { velocity, spin: Vec3::new(r(), r(), r()), respawn: rain.then_some(center.y + 8.0), floor: 0.02 },
            )).id();
            if !rain {
                kit.commands.entity(e).insert(Ttl(4.0));
            }
            e
        })
        .collect()
}

/// Escena de podio con todos los jugadores; `order` va del primero al último y los
/// `winners` primeros comparten la victoria, aunque no quepan en los escalones.
pub fn spawn(kit: &mut Kit, root: Entity, session: &Session, order: &[usize], winners: usize, rig: &mut CameraRig) {
    sky(kit, root, hex(0xe8ecff), hex(0x9fb2ff), 1.0);
    let mut kids = Vec::new();
    let mut g = Geo::new();
    g.cylinder(Vec3::NEG_Y * 0.2, 60.0, 0.2, 0.01, hex(0xb9c3ee));
    let matte = kit.mats.toy.clone();
    kids.push(kit.geo(g, &matte, Transform::IDENTITY));

    // Rayos de luz tras el ganador.
    let mut rays = Geo::new();
    for i in 0..14 {
        let (a, b) = (i as f32 / 14.0 * TAU, (i as f32 + 0.5) / 14.0 * TAU);
        rays.prism(&[Vec2::ZERO, Vec2::from_angle(a) * 22.0, Vec2::from_angle(b) * 22.0], 0.01, Transform::IDENTITY, hex(0xc9d3ff));
    }
    let glow = kit.mats.glow.clone();
    let e = kit.geo(rays, &glow, Transform::from_xyz(-0.6, 3.6, -14.0));
    kit.commands.entity(e).insert(NotShadowCaster);
    kids.push(e);

    let steps = [(0.0f32, 2.25f32, hex(0xffc93a)), (-1.75, 1.8, hex(0xaab8d6)), (1.75, 1.5, hex(0xe39a5f))];
    let gloss = kit.mats.satin.clone();
    for (x, h, c) in steps {
        let mut g = Geo::new();
        g.rounded_box(Vec3::Y * h / 2.0, Vec3::new(0.84, h / 2.0, 0.75), 0.09, c);
        g.rounded_box(Vec3::Y * (h - 0.03), Vec3::new(0.76, 0.05, 0.67), 0.03, lighten(c, 0.55));
        // Una, dos o tres estrellas en el frente según el puesto.
        let stars = if x == 0.0 { 3 } else if x < 0.0 { 2 } else { 1 };
        for s in 0..stars {
            let sx = (s as f32 - (stars as f32 - 1.0) / 2.0) * 0.42;
            g.prism(&star_outline(5, 0.19, 0.09), 0.06, Transform::from_xyz(sx, h - 0.38, 0.76), Color::WHITE);
        }
        kids.push(kit.geo(g, &gloss, Transform::from_xyz(x, 0.0, 0.0)));
    }
    for (k, &i) in order.iter().enumerate() {
        let (at, anim) = match k {
            0..=2 => (Vec3::new(steps[k].0, steps[k].1, 0.0), [Anim::Party, Anim::Cheer, Anim::Wave][k]),
            _ => {
                // Delante del podio, en los huecos entre escalones para no tapar a nadie.
                let x = [-0.88, 0.88, -2.5, 2.5, 0.0][(k - 3) % 5];
                (Vec3::new(x, 0.0, 1.5), if k < winners { Anim::Cheer } else { Anim::Sad })
            }
        };
        let turn = Quat::from_rotation_y(-at.x * 0.06);
        kids.push(kit.avatar_playing(&session.players[i].spec, Transform::from_translation(at).with_rotation(turn), anim, k as f32 * 0.6));
    }
    kids.extend(confetti(kit, Vec3::new(0.0, 1.0, -0.5), 130, true));
    kit.adopt(root, &kids);
    // El podio queda a la izquierda: la tabla ocupa la derecha.
    rig.speed = 2.0;
    rig.cut_to(Vec3::new(2.7, 3.2, 12.6), Vec3::new(2.45, 2.0, 0.0), 0.56);
}

pub struct Row {
    pub player: usize,
    pub place: usize,
    /// En los cooperativos no hay puesto: hay rango.
    pub rank: Option<crate::minigames::Rank>,
    pub detail: String,
    /// Premio para el tablero.
    pub extra: String,
}

pub fn table(p: &mut Ui, title: &str, rows: &[Row], session: &Session, photos: &mut Photos) {
    let h = if rows.len() > 5 { 57.0 } else { 78.0 };
    let total = 92.0 + rows.len() as f32 * (h + 6.0);
    window(p, 716.0, ((600.0 - total) / 2.0).max(14.0), 532.0, total, |p| {
        p.spawn(centered(at(0.0, 8.0, 526.0, 68.0))).with_children(|p| stroked(p, title, Stroke::title(38.0, INK)));
        for (k, r) in rows.iter().enumerate() {
            let c = PLAYER_COLORS[r.player];
            let y = 80.0 + k as f32 * (h + 6.0);
            let face = photos.portrait(&session.players[r.player].spec);
            p.spawn((
                Node { align_items: AlignItems::Center, column_gap: px(12.0), padding: UiRect::horizontal(px(12.0)), border: UiRect::all(px(3.0)), border_radius: BorderRadius::all(px(16.0)), ..at(14.0, y, 498.0, h) },
                BackgroundColor(if r.place == 1 { hex(0xfff2c2) } else { hex(0xf0f2fb) }),
                BorderColor::all(if r.place == 1 { GOLD } else { hex(0xe2e6f5) }),
                Spring::pop(0.12 * k as f32),
            ))
            .with_children(|p| {
                p.spawn(Node { width: px(54.0), justify_content: JustifyContent::Center, ..default() })
                    .with_children(|p| stroked(p, &r.rank.map_or(format!("{}º", r.place), |k| k.label().into()), Stroke { size: h * 0.48, fill: if let Some(k) = r.rank { k.color() } else if r.place == 1 { hex(0xf0a000) } else { GREY }, outline: Color::WHITE, width: 0.0, shadow: None }));
                portrait(p, h - 14.0, c, face);
                p.spawn(Node { flex_direction: FlexDirection::Column, flex_grow: 1.0, ..default() }).with_children(|p| {
                    label(p, session.name(r.player), 24.0, darken(c, 0.12));
                    label(p, r.detail.clone(), 18.0, INK);
                });
                if !r.extra.is_empty() {
                    p.spawn((
                        Node { padding: UiRect::axes(px(12.0), px(5.0)), border_radius: BorderRadius::MAX, ..default() },
                        BackgroundColor(GOLD),
                    ))
                    .with_children(|p| label(p, r.extra.clone(), 16.0, hex(0x6b4300)));
                }
            });
        }
    });
}
