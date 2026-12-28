//! Reacciones de los móviles: una burbuja que sale de la cabeza del avatar. Las caras se
//! pintan aquí porque la tipografía del juego no trae emojis.

use bevy::prelude::*;

use super::Pawn;
use crate::audio::{Sfx, sfx};
use crate::geo::*;
use crate::minigames::{Actor, Ttl};
use crate::network::Emote;
use crate::state::{PLAYER_COLORS, Screen};
use crate::textures::{Painter, arc, ellipse};
use crate::ui::nav::Spring;
use crate::ui::widgets::*;
use crate::ui::world::WorldLabel;

const INK: Color = hex(0x3a2410);
/// Segundos que dura una burbuja.
const LIFE: f32 = 2.2;

#[derive(Resource)]
pub struct EmoteArt([Handle<Image>; 4]);

/// Burbuja de un jugador: la nueva sustituye a la anterior.
#[derive(Component)]
pub struct Bubble(usize);

fn v(x: f32, y: f32) -> Vec2 {
    Vec2::new(x, y)
}

fn face() -> Painter {
    let mut p = Painter::new(160, Color::NONE);
    p.circle(Vec2::ZERO, 0.92, hex(0xd98a00)).circle(v(0.0, 0.02), 0.87, hex(0xffcb2e)).fill_in(v(0.0, 0.3), v(0.7, 0.5), hex(0xffe27a).with_alpha(0.6), |q| ellipse(q - v(0.0, 0.38), v(0.55, 0.36)));
    p
}

/// Risa con lágrimas, susto, aplauso y fuego.
fn paint(i: usize) -> Painter {
    match i {
        0 => {
            let mut p = face();
            for s in [-1.0, 1.0] {
                p.line(&arc(v(0.38 * s, 0.14), v(0.2, 0.2), 0.04, 0.46), 0.055, INK);
                p.fill_in(v(0.68 * s, -0.08), v(0.2, 0.28), hex(0x3fa9f5), move |q| ellipse(q - v(0.68 * s, -0.12), v(0.14, 0.2)));
            }
            p.fill(INK, |q| ellipse(q - v(0.0, -0.12), v(0.5, 0.54)).max(q.y + 0.12));
            p.fill(hex(0xe8505b), |q| ellipse(q - v(0.0, -0.6), v(0.3, 0.17)).max(ellipse(q - v(0.0, -0.12), v(0.46, 0.5))));
            p.fill(Color::WHITE, |q| ellipse(q - v(0.0, -0.12), v(0.45, 0.5)).max(q.y + 0.14).max(-0.27 - q.y));
            p
        }
        1 => {
            // Azulado por arriba, manos en las mejillas.
            let mut p = face();
            p.fill(hex(0x5aa7e8).with_alpha(0.7), |q| (q.length() - 0.86).max(0.28 - q.y));
            for s in [-1.0, 1.0] {
                p.circle(v(0.32 * s, 0.16), 0.21, Color::WHITE).circle(v(0.32 * s, 0.14), 0.09, INK);
                p.line(&arc(v(0.34 * s, 0.4), v(0.18, 0.12), 0.08, 0.42), 0.035, INK);
                p.ellipse(v(0.7 * s, -0.42), v(0.2, 0.4), hex(0xd98a00)).ellipse(v(0.7 * s, -0.42), v(0.16, 0.36), hex(0xffd95e));
            }
            p.ellipse(v(0.0, -0.44), v(0.22, 0.34), INK).ellipse(v(0.0, -0.6), v(0.13, 0.12), hex(0xe8505b));
            p
        }
        2 => {
            let mut p = Painter::new(160, Color::NONE);
            // Dos manos inclinadas que chocan, con rayitas de ruido.
            for (dx, tilt, skin) in [(0.2, -0.32f32, hex(0xf0b429)), (-0.16, 0.3, hex(0xffcf4a))] {
                let turn = Vec2::from_angle(tilt);
                let put = |q: Vec2| v(dx, -0.2) + turn.rotate(q);
                p.line(&[put(v(0.0, -0.36)), put(v(0.0, 0.0))], 0.31, INK);
                for k in 0..4 {
                    let x = (k as f32 - 1.5) * 0.145;
                    p.line(&[put(v(x, 0.0)), put(v(x, 0.5 - 0.05 * (k as f32 - 1.6).abs()))], 0.115, INK);
                }
                p.line(&[put(v(0.0, -0.36)), put(v(0.0, 0.0))], 0.26, skin);
                for k in 0..4 {
                    let x = (k as f32 - 1.5) * 0.145;
                    p.line(&[put(v(x, 0.0)), put(v(x, 0.5 - 0.05 * (k as f32 - 1.6).abs()))], 0.066, skin);
                }
            }
            for a in [0.9f32, 1.57, 2.24] {
                let d = Vec2::from_angle(a);
                p.line(&[v(0.0, 0.0) + d * 0.66, d * 0.9], 0.045, hex(0xff8a1f));
            }
            p
        }
        _ => {
            let mut p = Painter::new(160, Color::NONE);
            let flame = [v(0.0, 0.92), v(0.2, 0.55), v(0.36, 0.3), v(0.46, 0.44), v(0.62, 0.05), v(0.6, -0.4), v(0.34, -0.8), v(0.0, -0.9), v(-0.36, -0.8), v(-0.62, -0.38), v(-0.56, 0.08), v(-0.36, 0.34), v(-0.26, 0.1), v(-0.16, 0.5)];
            let small = |k: f32, y: f32| flame.map(|q| q * k + v(0.0, y));
            p.polygon_grown(&flame, 0.06, hex(0xb52a0c)).polygon_grown(&flame, 0.01, hex(0xff5a1f));
            p.polygon_grown(&small(0.68, -0.22), 0.02, hex(0xffa21f)).polygon_grown(&small(0.38, -0.44), 0.02, hex(0xffe66b));
            p
        }
    }
}

pub fn install(app: &mut App) {
    let images = std::array::from_fn(|i| app.world_mut().resource_mut::<Assets<Image>>().add(paint(i).image()));
    app.insert_resource(EmoteArt(images));
}

pub fn show(mut commands: Commands, art: Res<EmoteArt>, screen: Res<State<Screen>>, mut events: MessageReader<Emote>, pawns: Query<(Entity, &Pawn)>, actors: Query<(Entity, &Actor)>, old: Query<(Entity, &Bubble)>) {
    for Emote(who, kind) in events.read() {
        // En la isla, sobre su ficha; en un duelo, sobre quien anima desde la grada.
        let body = pawns.iter().find(|p| p.1.i == *who).map(|p| p.0).or_else(|| actors.iter().find(|a| a.1.0 == *who).map(|a| a.0));
        let Some(pawn) = body else { continue };
        old.iter().filter(|b| b.1.0 == *who).for_each(|b| commands.entity(b.0).despawn());
        commands
            .spawn((
                Node { width: px(96.0), height: px(96.0), border: UiRect::all(px(5.0)), border_radius: BorderRadius::MAX, position_type: PositionType::Absolute, ..centered(Node::default()) },
                BackgroundColor(Color::WHITE),
                BorderColor::all(PLAYER_COLORS[*who]),
                soft_shadow(0.4),
                Spring::from(0.1),
                WorldLabel::over(pawn, 3.0),
                Visibility::Hidden,
                GlobalZIndex(16),
                (Ttl(LIFE), Bubble(*who), DespawnOnExit(*screen.get())),
            ))
            .with_children(|p| {
                p.spawn((Node { width: px(72.0), height: px(72.0), ..default() }, ImageNode::new(art.0[*kind].clone())));
            });
        sfx(&mut commands, Sfx::Pop);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::network::protocol::EMOTES;

    #[test]
    fn every_emote_has_its_own_drawing() {
        let all: Vec<Painter> = (0..EMOTES.len()).map(paint).collect();
        for (i, a) in all.iter().enumerate() {
            assert!(a.pixels().iter().filter(|p| p.w > 0.5).count() > 4000, "{i} está casi vacío");
            for b in &all[..i] {
                assert!(a.pixels().iter().zip(b.pixels()).filter(|(x, y)| x.distance(**y) > 0.2).count() > 2000);
            }
        }
    }
}
