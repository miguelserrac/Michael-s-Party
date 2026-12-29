//! Barco balancín.

mod rules;

use super::*;

fn setup(mut s: Stage) {
    s.party.fresh = false;
    s.root();
}

fn play(mut s: Stage) {
    let n = s.n();
    s.finish(Finale { places: vec![1; n], details: vec!["Provisional".into(); n] });
}

fn hud() {}

pub fn plugin(app: &mut App) {
    install(app, Mode::BalanceBoat, setup, play, hud);
}
