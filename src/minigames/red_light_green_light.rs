//! ¡Luz Verde, Luz Roja!.

use super::table::*;
use super::*;

fn setup(mut kit: Kit, mut rig: ResMut<CameraRig>) {
    scene_root(&mut kit);
    front_camera(&mut rig, 8.0, 9.0, Vec3::Y, 2.0);
}

fn play(mut table: Table) {
    if table.t() < 1.0 {
        return;
    }
    let n = table.n();
    table.run.finish((0..n).map(|i| Outcome { place: i + 1, detail: "Provisional".into() }).collect());
}

pub fn miniature(kit: &mut Kit, kids: &mut Vec<Entity>) -> (Vec3, Vec3, f32, Color) {
    forbidden_number::miniature(kit, kids)
}

pub fn plugin(app: &mut App) {
    install(app, MinigameId::RedLightGreenLight, setup, play);
}
