//! Lo que se puede saltar en la isla: las acrobacias de las casillas y los duelos entre dos CPU,
//! antes de jugarlos o a medias. Se salta con el botón de la tele, con Tabulador o desde el
//! móvil 1; las acrobacias, además, con Espacio, Intro o un clic, como la presentación.

use bevy::prelude::*;

use super::rules::{LOST, Tile, WON};
use super::{Board, INTRO, Pawn, Phase, stunts};
use crate::catalog::Filter;
use crate::geo::*;
use crate::input::Press;
use crate::minigames::{self, Run, accent, shared, shout};
use crate::state::*;
use crate::transition::Transit;
use crate::ui::nav::{Focusable, Spring};
use crate::ui::widgets::*;
use crate::ui::{Activate, UiAction, canvas, swap};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum What {
    /// Un duelo entre dos CPU.
    Duel,
    /// La acrobacia que se está viendo.
    Stunt,
}

impl What {
    pub fn label(self) -> &'static str {
        match self {
            What::Duel => "Saltar duelo",
            What::Stunt => "Saltar",
        }
    }
}

/// Lo que se ofrece saltar ahora mismo.
#[derive(Resource, Default, Clone, Copy, PartialEq)]
pub struct Offer(pub Option<What>);

#[derive(Component)]
struct SkipHud;

/// Segundos que se ve quién ha ganado antes de moverle la ficha.
const VERDICT: f32 = 1.5;

pub fn plugin(app: &mut App) {
    app.init_resource::<Offer>()
        .add_systems(Update, (offer.after(minigames::MinigameSet::Play).before(minigames::Finale), draw).chain())
        .add_systems(OnExit(Screen::Board), withdraw)
        .add_systems(OnExit(Screen::Minigame), withdraw);
}

fn withdraw(mut offer: ResMut<Offer>) {
    offer.0 = None;
}

/// Mira qué se puede saltar y, si lo piden, lo salta.
#[allow(clippy::too_many_arguments)]
pub fn offer(
    mut commands: Commands,
    screen: Res<State<Screen>>,
    modal: Res<Modal>,
    transit: Option<Res<Transit>>,
    session: Res<Session>,
    seats: Res<Seats>,
    keys: Res<ButtonInput<KeyCode>>,
    mut offer: ResMut<Offer>,
    mut b: ResMut<Board>,
    mut run: ResMut<Run>,
    mut next: ResMut<NextState<Screen>>,
    mut presses: MessageReader<Press>,
    mut actions: MessageReader<Activate>,
    pawns: Query<&Pawn>,
) {
    let mut asked = keys.just_pressed(KeyCode::Tab);
    let mut tapped = presses.read().count() > 0;
    for a in actions.read() {
        asked |= a.0 == UiAction::Skip;
        tapped |= matches!(a.0, UiAction::Default | UiAction::Continue);
    }
    if b.hurry {
        b.hurry = false;
    }
    let bots = |pair: [usize; 2]| pair[0] != pair[1] && pair.iter().all(|i| *i < session.len() && session.automatic(&seats, *i));
    let what = match screen.get() {
        // Con el telón echado manda él.
        _ if modal.is_some() || transit.is_some_and(|t| !t.idle()) => None,
        Screen::Board => {
            let pair = b.event.as_ref().filter(|e| e.tile == Tile::Duel && b.reto.is_some()).and_then(|e| Some([e.who, e.other?]));
            if b.phase == Phase::Event && b.result.is_none() && b.t > 0.0 && pair.is_some_and(bots) {
                Some(What::Duel)
            } else {
                // Un instante de margen: la pulsación que paró el dado no se la salta.
                let on = pawns.iter().any(|p| p.t > 0.5 && p.legs.front().is_some_and(stunts::is));
                on.then_some(What::Stunt)
            }
        }
        Screen::Minigame => {
            let duel = run.challenge && run.id.family() == Filter::Duels && run.phase != minigames::Phase::Results;
            (duel && bots(run.duelists())).then_some(What::Duel)
        }
        _ => None,
    };
    offer.set_if_neq(Offer(what));
    match what {
        Some(What::Stunt) if asked || tapped => b.hurry = true,
        Some(What::Duel) if asked => {
            let pair = if *screen.get() == Screen::Board { b.event.as_ref().map_or([0, 0], |e| [e.who, e.other.unwrap_or(e.who)]) } else { run.duelists() };
            let k = rand::random_range(0..2);
            let name = |k: usize| session.name(pair[k]).to_string();
            shout(&mut commands, &format!("¡Gana {}!", name(k)), accent(pair[k]), VERDICT);
            if *screen.get() == Screen::Board {
                b.result = Some(if k == 0 { WON } else { LOST });
                b.t = INTRO - VERDICT;
            } else {
                // Sin podio: el telón cuenta quién ha ganado y la isla le da el premio.
                run.outcomes = shared::duel(session.len(), pair, Some(k), [0, 1].map(|i| if i == k { "Gana el duelo".into() } else { "Pierde el duelo".into() }));
                run.skip_podium();
                b.challenge_done(&run.outcomes);
                next.set(Screen::Board);
            }
            offer.0 = None;
        }
        _ => {}
    }
}

fn draw(mut commands: Commands, offer: Res<Offer>, screen: Res<State<Screen>>, old: Query<Entity, With<SkipHud>>, mut last: Local<Option<What>>) {
    if *last == offer.0 && old.is_empty() == offer.0.is_none() {
        return;
    }
    *last = offer.0;
    let Some(what) = offer.0 else {
        old.iter().for_each(|e| commands.entity(e).despawn());
        return;
    };
    let e = canvas(&mut commands, 14, |p| {
        // En la isla, bajo la clasificación; en el duelo, junto a los demás botones.
        let (y, hint, w) = if *screen.get() == Screen::Board { (660.0, 264.0, 1002.0) } else { (14.0, 250.0, 900.0) };
        p.spawn((
            Node { border: UiRect::all(px(2.0)), border_radius: BorderRadius::all(px(15.0)), column_gap: px(10.0), ..centered(at(w, y, hint, 46.0)) },
            BackgroundColor(alpha(NIGHT, 0.78)),
            BorderColor::all(alpha(Color::WHITE, 0.7)),
            soft_shadow(0.45),
            Spring::pop(0.0),
            Outline::new(px(4.0), px(1.0), Color::NONE),
            Focusable::mouse(UiAction::Skip),
            Interaction::None,
        ))
        .with_children(|p| {
            label(p, what.label(), 22.0, Color::WHITE);
            label(p, if what == What::Duel { "Tabulador" } else { "Espacio" }, 18.0, hex(0xffd76a));
        });
    });
    commands.entity(e).insert(SkipHud);
    swap(&mut commands, old.iter(), e, false);
}
