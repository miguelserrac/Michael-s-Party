//! Linternas contra Fantasmas.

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
    table.finish_coop(Rank::B, "Provisional");
}

pub fn miniature(kit: &mut Kit, kids: &mut Vec<Entity>) -> (Vec3, Vec3, f32, Color) {
    forbidden_number::miniature(kit, kids)
}

pub fn plugin(app: &mut App) {
    install(app, MinigameId::CoopFlashlight, setup, play);
}
