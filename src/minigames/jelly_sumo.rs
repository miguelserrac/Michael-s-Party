//! Sumo de gelatina: Dos luchadores, una tarta que tiembla y ningún sitio firme.

use super::table::*;
use super::*;
use crate::avatar::Anim;

pub const LOOK: Look = Look::DAY;

pub fn plugin(app: &mut App) {
    install(app, MinigameId::JellySumo, setup, play);
}

fn setup(mut kit: Kit, session: Res<Session>, mut rig: ResMut<CameraRig>) {
    let root = scene_root(&mut kit);
    for (i, x) in row(session.len(), 1.2).into_iter().enumerate() {
        let e = player(&mut kit, &session, i, Transform::from_xyz(x, 0.0, 0.0), Anim::Idle);
        kit.adopt(root, &[e]);
    }
    front_camera(&mut rig, 10.0, 9.0, Vec3::Y, 2.0);
}

fn play(mut table: Table) {
    if table.t() > 5.0 {
        let o = (0..table.n()).map(|_| Outcome { place: 1, detail: String::new() }).collect();
        table.run.finish(o);
    }
}

pub fn miniature(kit: &mut Kit, kids: &mut Vec<Entity>) -> (Vec3, Vec3, f32, Color) {
    kids.push(kit.avatar_playing(&crate::booth::dressed(1, 0), Transform::IDENTITY, Anim::Wave, 0.0));
    (Vec3::new(0.0, 2.0, 7.0), Vec3::Y, 0.6, hex(0x9ad0f0))
}
