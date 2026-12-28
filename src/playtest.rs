//! Partidas completas sin ventana ni tarjeta gráfica, con el tiempo simulado.
//! Detectan lo que el compilador no ve: sistemas incompatibles, fases que no avanzan…

use std::time::Duration;

use bevy::ecs::system::RunSystemOnce;
use bevy::prelude::*;
use bevy::render::RenderPlugin;
use bevy::render::settings::{RenderCreation, WgpuSettings};
use bevy::time::TimeUpdateStrategy;

use crate::board::Board;
use crate::board::rules::{GOAL, Place};
use crate::catalog::Mode;
use crate::input::Press;
use crate::minigames::{MinigameId, Phase, Run};
use crate::state::*;
use crate::storage::Records;
use crate::ui::{Activate, UiAction};

struct Playtest {
    app: App,
    seconds: f32,
}

impl Playtest {
    fn new() -> Self {
        let mut app = App::new();
        app.add_plugins(
            DefaultPlugins
                .build()
                .disable::<bevy::winit::WinitPlugin>()
                .disable::<bevy::log::LogPlugin>()
                .set(RenderPlugin {
                    render_creation: RenderCreation::Automatic(WgpuSettings { backends: None, ..default() }),
                    ..default()
                }),
        )
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(1.0 / 30.0)));
        crate::build(&mut app, None);
        app.finish();
        app.cleanup();
        let mut g = Self { app, seconds: 0.0 };
        g.run(1.0);
        g
    }

    fn step(&mut self) {
        self.app.update();
        self.seconds += 1.0 / 30.0;
    }

    fn run(&mut self, seconds: f32) {
        for _ in 0..(seconds * 30.0) as usize {
            self.step();
        }
    }

    fn act(&mut self, a: UiAction) {
        self.app.world_mut().write_message(Activate(a));
        self.run(0.2);
    }

    fn screen(&self) -> Screen {
        *self.app.world().resource::<State<Screen>>().get()
    }

    fn until(&mut self, limit: f32, what: &str, done: impl Fn(&Self) -> bool) {
        let end = self.seconds + limit;
        while !done(self) {
            assert!(self.seconds < end, "{what}: no ha llegado en {limit} s ({:?})", self.screen());
            self.step();
        }
    }

    fn count<C: Component>(&mut self) -> usize {
        self.app.world_mut().run_system_once(|q: Query<(), With<C>>| q.iter().count()).unwrap()
    }
}

#[test]
fn every_menu_screen_draws() {
    let mut g = Playtest::new();
    for s in [Screen::MainMenu, Screen::HomeParty, Screen::MinigameSelect, Screen::Tips, Screen::Records, Screen::Studio, Screen::Players, Screen::Avatars, Screen::Config, Screen::Title] {
        g.act(UiAction::Goto(s));
        assert_eq!(g.screen(), s);
        assert!(g.count::<Text>() > 0, "{s:?} está vacía");
    }
    let details = Mode::all().map(|m| Overlay::Detail(Game::Mode(m)));
    for o in details.chain([Overlay::Qr, Overlay::PickAvatar(1), Overlay::Pause, Overlay::Soon]) {
        g.act(UiAction::Open(o));
        assert!(g.count::<crate::ui::nav::ModalRoot>() == 1, "{o:?}");
        g.act(UiAction::CloseOverlay);
    }
}

#[test]
fn every_minigame_plays_to_the_podium() {
    let mut g = Playtest::new();
    for id in MinigameId::ALL {
        for people in [1, 8] {
            g.act(UiAction::AcceptGame(Game::Minigame(id)));
            g.act(UiAction::SetPlayers(people));
            g.act(UiAction::Start);
            assert_eq!(g.screen(), Screen::Minigame);
            // La persona machaca el botón de vez en cuando; no debe romper nada.
            let end = g.seconds + 120.0;
            while g.app.world().resource::<Run>().phase != Phase::Results {
                assert!(g.seconds < end, "{id:?} no termina");
                g.run(0.7);
                g.app.world_mut().write_message(Press(0));
            }
            g.run(0.3);
            let run = g.app.world().resource::<Run>();
            assert_eq!(run.outcomes.len(), people.max(MIN_FILLED));
            assert!(run.outcomes.iter().any(|o| o.place == 1));
            g.run(1.2);
            g.act(UiAction::ExitToMenu);
            assert_eq!(g.screen(), Screen::MinigameSelect);
        }
    }
    assert_eq!(g.app.world().resource::<Records>().minigames_played, 6);
}

/// Se eligen cuatro personas, pero nadie coge un móvil ni toca el teclado: los sitios
/// vacíos los juega la CPU y nada se queda esperando.
#[test]
fn empty_seats_play_by_themselves() {
    let mut g = Playtest::new();
    for (id, limit) in [(MinigameId::Barrels, 26.0), (MinigameId::MentalCount, 24.0), (MinigameId::SeismicRing, 60.0)] {
        g.act(UiAction::AcceptGame(Game::Minigame(id)));
        g.act(UiAction::SetPlayers(4));
        g.act(UiAction::Start);
        g.until(limit, "resultados", |g| g.app.world().resource::<Run>().phase == Phase::Results);
        let o = &g.app.world().resource::<Run>().outcomes;
        for i in 1..4 {
            assert!(!o[i].detail.contains("No pulsó"), "{id:?}: el {i} no ha jugado");
        }
        // El asiento 1 sí espera a su persona, que no ha hecho nada: no puede ganar a todos.
        assert!(o[0].place > 1 || id == MinigameId::SeismicRing, "{id:?}: {o:?}");
        g.run(1.0);
        g.act(UiAction::ExitToMenu);
    }
}

/// Con todo en manos de la CPU, un turno no pasa de unos segundos.
#[test]
fn bots_keep_the_board_moving() {
    let mut g = Playtest::new();
    g.act(UiAction::AcceptGame(Game::Mode(Mode::Island)));
    g.act(UiAction::SetPlayers(4));
    g.act(UiAction::SetMovement(Movement::Classic));
    // El asiento 1 pierde su móvil: también lo lleva la CPU.
    let mut seats = g.app.world_mut().resource_mut::<Seats>();
    seats.join(1, "a");
    seats.leave(1);
    g.act(UiAction::Start);
    let (mut time, mut rounds, mut waiting) = (0.0, 0, 0.0f32);
    let mut last = String::new();
    while rounds < 6 && g.screen() != Screen::Ceremony {
        g.step();
        if g.screen() == Screen::Board {
            time += 1.0 / 30.0;
            let b = g.app.world().resource::<Board>();
            rounds = b.round;
            let now = format!("{:?}{:?}", b.phase(), b.world.runners);
            waiting = if now == last { waiting + 1.0 / 30.0 } else { 0.0 };
            last = now;
            assert!(waiting < 5.0, "el tablero se ha parado en {last}");
        }
    }
    println!("{:.1} s de tablero por ronda", time / rounds as f32);
    assert!(time / (rounds as f32) < 32.0, "{time} s para {rounds} rondas");
}

#[test]
fn island_adventure_by_turns() {
    island(1, Movement::Classic);
}

#[test]
fn island_adventure_in_parallel() {
    island(6, Movement::Parallel);
}

/// De la salida a la ceremonia, revancha, pausa y vuelta al menú.
fn island(people: usize, movement: Movement) {
    let mut g = Playtest::new();
    g.act(UiAction::AcceptGame(Game::Mode(Mode::Island)));
    g.act(UiAction::SetPlayers(people));
    g.act(UiAction::SetMovement(movement));
    g.act(UiAction::Start);
    assert_eq!(g.screen(), Screen::Board);
    let end = g.seconds + 4000.0;
    while g.screen() != Screen::Ceremony {
        assert!(g.seconds < end, "la partida no termina");
        g.step();
    }
    g.run(0.5);
    let b = g.app.world().resource::<Board>();
    assert_eq!(b.world.runners[b.standings()[0]].place, Place::Isle(GOAL));
    assert!((3..60).contains(&b.round), "{} rondas", b.round);
    assert_eq!(g.app.world().resource::<Records>().island_games, 1);
    g.act(UiAction::Again);
    assert_eq!(g.screen(), Screen::Board);
    g.act(UiAction::Back);
    assert!(g.app.world().resource::<Time<Virtual>>().is_paused());
    g.act(UiAction::ExitToMenu);
    assert_eq!(g.screen(), Screen::MainMenu);
    g.until(1.0, "reanudar", |g| !g.app.world().resource::<Time<Virtual>>().is_paused());
}
