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
    /// Segundos por fotograma.
    dt: f32,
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
        let mut g = Self { app, seconds: 0.0, dt: 1.0 / 30.0 };
        g.run(1.0);
        g
    }

    /// Fotogramas más largos, para partidas enteras.
    fn coarse(mut self, fps: f32) -> Self {
        self.dt = 1.0 / fps;
        self.app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(self.dt)));
        self
    }

    fn step(&mut self) {
        self.app.update();
        self.seconds += self.dt;
    }

    fn run(&mut self, seconds: f32) {
        for _ in 0..(seconds / self.dt).ceil() as usize {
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

    fn phase(&self) -> Phase {
        self.app.world().resource::<Run>().phase
    }

    /// Avanza un fotograma y, si se han quedado en las instrucciones, pulsa «¡Comenzar!».
    fn step_and_begin(&mut self) {
        let run = self.app.world().resource::<Run>();
        if self.screen() == Screen::Minigame && run.phase == Phase::Instructions && run.t > 1.0 {
            self.app.world_mut().write_message(Activate(UiAction::Begin));
        }
        self.step();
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
    for o in details.chain([Overlay::Qr, Overlay::PickAvatar(1), Overlay::Pause, Overlay::Soon, Overlay::Music, Overlay::MusicPrompt, Overlay::NeedTwo]) {
        g.act(UiAction::Open(o));
        assert!(g.count::<crate::ui::nav::ModalRoot>() == 1, "{o:?}");
        g.act(UiAction::CloseOverlay);
    }
}

/// La ventana de música ni parpadea ni cambia de tamaño: pase lo que pase con sus datos, sus
/// piezas son siempre las mismas y miden siempre lo mismo. Y lo mismo las demás ventanas.
#[test]
fn windows_are_updated_in_place() {
    use crate::music::Settings;
    use crate::ui::nav::ModalRoot;
    type Piece = (Entity, Vec2);
    fn pieces<M: Component>(g: &mut Playtest) -> Vec<Piece> {
        g.app.world_mut().run_system_once(|roots: Query<Entity, With<M>>, kids: Query<&Children>, nodes: Query<(&Node, &ComputedNode)>| {
            // Los textos sí cambian de ancho; las cajas que los llevan, no: miden lo que dice su nodo.
            let root = roots.single().unwrap();
            kids.iter_descendants(root)
                .filter_map(|e| nodes.get(e).ok().map(|(n, c)| (e, if matches!((n.width, n.height), (Val::Px(_), Val::Px(_))) { c.size() } else { Vec2::ZERO })))
                .collect::<Vec<Piece>>()
        }).unwrap()
    }
    let boxes = |v: &[Piece]| v.iter().filter(|p| p.1 != Vec2::ZERO).copied().collect::<Vec<_>>();
    let mut g = Playtest::new();
    // Con una carpeta puesta, que es cuando se veía el fallo.
    let dir = std::env::temp_dir().join(format!("mp-ventana-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    g.app.world_mut().resource_mut::<Settings>().music_folder = Some(dir.to_string_lossy().into());
    g.act(UiAction::Goto(Screen::MainMenu));
    g.act(UiAction::Open(Overlay::Music));
    // El rato que tarda en mirar la carpeta.
    std::thread::sleep(Duration::from_millis(200));
    g.run(1.0);
    let before = pieces::<ModalRoot>(&mut g);
    assert!(before.len() > 40 && before.iter().any(|p| p.1.x > 700.0), "la ventana no se ha maquetado");
    for _ in 0..60 {
        g.step();
        assert_eq!(pieces::<ModalRoot>(&mut g), before);
    }
    // Volumen, foco y ratón, fotograma a fotograma.
    for k in 0..60 {
        match k {
            5 | 15 => { g.app.world_mut().write_message(Activate(UiAction::MusicVolume(-1))); }
            25 => { g.app.world_mut().write_message(Activate(UiAction::SfxVolume(1))); }
            30 => { g.app.world_mut().write_message(Activate(UiAction::CycleVolume)); }
            35 | 40 => { g.app.world_mut().write_message(crate::input::Nav::Down); }
            45 => {
                let e = g.app.world_mut().query_filtered::<Entity, With<Interaction>>().iter(g.app.world()).last().unwrap();
                g.app.world_mut().entity_mut(e).insert(Interaction::Hovered);
            }
            _ => {}
        }
        g.step();
        let now = pieces::<ModalRoot>(&mut g);
        assert_eq!(now.iter().map(|p| p.0).collect::<Vec<_>>(), before.iter().map(|p| p.0).collect::<Vec<_>>(), "fotograma {k}");
        assert_eq!(boxes(&now), boxes(&before), "fotograma {k}");
    }
    assert!((g.app.world().resource::<Settings>().music_volume - 0.45).abs() < 0.01);
    // Al silenciar del todo se apaga su botón, pero nadie se mueve de sitio.
    (0..8).for_each(|_| g.act(UiAction::MusicVolume(-1)));
    assert_eq!(boxes(&pieces::<ModalRoot>(&mut g)), boxes(&before));
    g.act(UiAction::CloseOverlay);
    std::fs::remove_dir_all(&dir).ok();
    // Llega un móvil o se guarda un récord con otras ventanas y pantallas delante.
    for o in [Overlay::Pause, Overlay::Qr, Overlay::Detail(Game::Mode(Mode::Island)), Overlay::MusicPrompt, Overlay::Soon] {
        g.act(UiAction::Open(o));
        g.run(0.5);
        let before = pieces::<ModalRoot>(&mut g);
        g.app.world_mut().resource_mut::<Seats>().join(7, "a");
        g.app.world_mut().resource_mut::<Records>().minigames_played += 1;
        g.run(0.2);
        g.app.world_mut().resource_mut::<Seats>().leave(7);
        g.run(0.2);
        assert_eq!(boxes(&pieces::<ModalRoot>(&mut g)), boxes(&before), "{o:?}");
        g.act(UiAction::CloseOverlay);
    }
    for s in [Screen::MainMenu, Screen::Records, Screen::Config, Screen::MinigameSelect] {
        g.act(UiAction::Goto(s));
        g.run(0.5);
        let before = pieces::<crate::ui::ScreenRoot>(&mut g);
        g.app.world_mut().resource_mut::<Records>().minigames_played += 1;
        g.app.world_mut().resource_mut::<Lobby>().difficulty = Difficulty::Hard;
        g.run(0.2);
        assert_eq!(boxes(&pieces::<crate::ui::ScreenRoot>(&mut g)), boxes(&before), "{s:?}");
    }
}

/// Los 67, repartidos en ocho pruebas que corren a la vez.
const PARTS: usize = 8;

macro_rules! podiums {
    ($($name:ident $part:expr),+) => {$(
        #[test]
        fn $name() {
            to_the_podium($part);
        }
    )+};
}

podiums!(podium_1 0, podium_2 1, podium_3 2, podium_4 3, podium_5 4, podium_6 5, podium_7 6, podium_8 7);

fn to_the_podium(part: usize) {
    let mut g = Playtest::new();
    // Para probar solo unos cuantos: `ONLY=hide_and_peek,log_duel cargo test podium`.
    let only = std::env::var("ONLY").ok();
    let wanted = |id: &MinigameId| only.as_ref().is_none_or(|o| o.split(',').any(|s| s == id.slug()));
    let mine: Vec<MinigameId> = MinigameId::ALL.into_iter().filter(wanted).skip(part).step_by(PARTS).collect();
    for id in mine.clone() {
        for people in [id.min_players(), id.max_players()] {
            g.act(UiAction::AcceptGame(Game::Minigame(id)));
            g.act(UiAction::SetPlayers(people));
            g.act(UiAction::Start);
            assert_eq!(g.screen(), Screen::Minigame);
            // Nadie empieza de golpe: las reglas esperan lo que haga falta, aunque se
            // aporreen los botones de juego.
            for _ in 0..10 {
                g.run(3.0);
                g.app.world_mut().write_message(Press(0));
                assert_eq!(g.phase(), Phase::Instructions, "{id:?} ha empezado solo");
            }
            g.act(UiAction::Begin);
            assert_eq!(g.phase(), Phase::Countdown);
            g.until(2.7, "¡YA!", |g| g.phase() == Phase::Play);
            // La persona machaca el botón de vez en cuando; no debe romper nada.
            let end = g.seconds + 120.0;
            while g.phase() != Phase::Results {
                assert!(g.seconds < end, "{id:?} no termina");
                g.run(0.7);
                g.app.world_mut().write_message(Press(0));
            }
            g.run(0.3);
            let run = g.app.world().resource::<Run>();
            assert_eq!(run.outcomes.len(), people);
            // Un cooperativo se puede fallar entre los dos, pero siempre deja su rango.
            let coop = id.family() == crate::catalog::Filter::Coop;
            assert!(run.coop.is_some() == coop && (coop || run.outcomes.iter().any(|o| o.place == 1)));
            g.run(1.2);
            g.act(UiAction::ExitToMenu);
            assert_eq!(g.screen(), Screen::MinigameSelect);
        }
    }
    assert_eq!(g.app.world().resource::<Records>().minigames_played, 2 * mine.len() as u32);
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
        g.run(0.5);
        g.act(UiAction::Begin);
        g.until(limit, "resultados", |g| g.phase() == Phase::Results);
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
        g.step_and_begin();
        if g.screen() == Screen::Board {
            time += 1.0 / 30.0;
            let b = g.app.world().resource::<Board>();
            rounds = b.round;
            let now = format!("{:?}{:?}", b.phase(), b.world.runners);
            waiting = if now == last { waiting + 1.0 / 30.0 } else { 0.0 };
            last = now;
            // El vuelo de presentación dura diez segundos y no mueve a nadie.
            let limit = if b.phase() == crate::board::Phase::Intro { 11.0 } else { 7.0 };
            assert!(waiting < limit, "el tablero se ha parado en {last}");
        }
    }
    println!("{:.1} s de tablero por ronda", time / rounds as f32);
    let round = time / rounds as f32;
    assert!((15.0..55.0).contains(&round), "{time} s para {rounds} rondas");
}

#[test]
fn island_adventure_by_turns() {
    island(4, Movement::Classic);
}

#[test]
fn island_adventure_in_parallel() {
    island(6, Movement::Parallel);
}

/// De la salida a la ceremonia, revancha, pausa y vuelta al menú.
fn island(people: usize, movement: Movement) {
    let mut g = Playtest::new().coarse(12.0);
    g.act(UiAction::AcceptGame(Game::Mode(Mode::Island)));
    g.act(UiAction::SetPlayers(people));
    g.act(UiAction::SetMovement(movement));
    g.act(UiAction::Start);
    assert_eq!(g.screen(), Screen::Board);
    let end = g.seconds + 12000.0;
    while g.screen() != Screen::Ceremony {
        assert!(g.seconds < end, "la partida no termina");
        g.step_and_begin();
    }
    g.run(0.5);
    let b = g.app.world().resource::<Board>();
    assert_eq!(b.world.runners[b.standings()[0]].place, Place::Isle(GOAL));
    assert!((3..80).contains(&b.round), "{} rondas", b.round);
    assert_eq!(g.app.world().resource::<Records>().island_games, 1);
    g.act(UiAction::Again);
    assert_eq!(g.screen(), Screen::Board);
    g.act(UiAction::Back);
    assert!(g.app.world().resource::<Time<Virtual>>().is_paused());
    g.act(UiAction::ExitToMenu);
    assert_eq!(g.screen(), Screen::MainMenu);
    g.until(1.0, "reanudar", |g| !g.app.world().resource::<Time<Virtual>>().is_paused());
}

macro_rules! parties {
    ($($name:ident $mode:ident $people:expr),+) => {$(
        #[test]
        fn $name() {
            party(Mode::$mode, $people);
        }
    )+};
}

parties!(
    world_tour_for_two WorldTour 2, world_tour_for_eight WorldTour 8, color_trio_for_two ColorTrio 2, color_trio_for_eight ColorTrio 8,
    lucky_wheel_for_two LuckyWheel 2, lucky_wheel_for_eight LuckyWheel 8, bingo_for_two Bingo 2, bingo_for_eight Bingo 8,
    friendship_test Friendship 2, balance_boat BalanceBoat 2, matching_pairs Pairs 2
);

/// Los demás modos, enteros: todos los llevan a su ceremonia, con revancha, pausa y salida.
fn party(mode: Mode, people: usize) {
    use crate::modes::Party;
    let mut g = Playtest::new().coarse(12.0);
    g.act(UiAction::AcceptGame(Game::Mode(mode)));
    if mode == Mode::Friendship {
        // Se hace entre dos personas: la segunda, con su tecla.
        g.act(UiAction::Start);
        assert_ne!(g.screen(), Screen::Party);
        g.act(UiAction::CloseOverlay);
        g.app.world_mut().resource_mut::<Seats>().0[1].keyboard = true;
    }
    g.act(UiAction::SetPlayers(people));
    g.act(UiAction::Start);
    assert_eq!(g.screen(), Screen::Party);
    let (mut table, mut games) = (0.0, 0);
    let mut before = Screen::Party;
    while g.screen() != Screen::Ceremony {
        g.step_and_begin();
        // La persona del asiento 1 pulsa de vez en cuando, y a veces ni eso.
        if ((g.seconds * 12.0) as usize).is_multiple_of(31) {
            g.app.world_mut().write_message(Press(0));
        }
        let now = g.screen();
        games += (now == Screen::Minigame && before != now) as usize;
        table += if now == Screen::Party { g.dt } else { 0.0 };
        before = now;
        assert!(table < 9000.0, "{mode:?} no termina");
    }
    println!("{mode:?} con {people}: {:.0} min de mesa y {games} minijuegos", table / 60.0);
    g.run(0.5);
    let f = g.app.world().resource::<Party>().finale.clone().unwrap();
    assert_eq!((f.places.len(), f.details.len()), (people, people));
    // En el barco se gana o se pierde a la vez: si vuelca, nadie queda primero.
    assert!((f.winners() >= 1 || mode == Mode::BalanceBoat) && f.places.iter().all(|p| (1..=people).contains(p)));
    g.act(UiAction::Again);
    assert_eq!(g.screen(), Screen::Party);
    assert!(g.app.world().resource::<Party>().finale.is_none());
    g.act(UiAction::Back);
    assert!(g.app.world().resource::<Time<Virtual>>().is_paused());
    g.act(UiAction::ExitToMenu);
    assert_eq!(g.screen(), Screen::MainMenu);
    assert_eq!(g.count::<crate::minigames::Actor>(), 0, "la escena se queda montada");
}

/// La tormenta y la contrarreloj, hasta el final, con alguien al móvil que sabe lo que hace.
#[test]
fn balance_boat_storm_and_time_trial() {
    use crate::input::Pick;
    use crate::modes::{Party, balance_boat::Sailing};
    for v in [Voyage::Storm, Voyage::TimeTrial] {
        let mut g = Playtest::new().coarse(12.0);
        g.app.world_mut().resource_mut::<Records>().boat_expert = v == Voyage::TimeTrial;
        g.act(UiAction::AcceptGame(Game::Mode(Mode::BalanceBoat)));
        g.act(UiAction::SetVoyage(v));
        g.act(UiAction::Start);
        assert_eq!((g.screen(), g.app.world().resource::<Lobby>().voyage), (Screen::Party, v));
        let (end, mut asked) = (g.seconds + 9000.0, 0.0);
        while g.screen() != Screen::Ceremony {
            assert!(g.seconds < end, "{v:?} no termina");
            g.step_and_begin();
            if g.screen() == Screen::Party && g.seconds > asked {
                asked = g.seconds + 0.6;
                if let Some(k) = g.app.world().resource::<Sailing>().advice(0) {
                    g.app.world_mut().write_message(Pick(0, k));
                }
            }
        }
        let won = g.app.world().resource::<Party>().finale.as_ref().unwrap().winners() == 2;
        let r = g.app.world().resource::<Records>();
        println!("{v:?}: {}", if won { "a puerto" } else { "al agua" });
        // Ganar la tormenta abre la contrarreloj, y la contrarreloj apunta su tiempo.
        match v {
            Voyage::Storm => assert_eq!(r.boat_expert, won),
            _ => assert_eq!(r.boat_time.as_ref().is_some_and(|b| (10.0..200.0).contains(&b.value)), won),
        }
    }
}

/// Las casillas de reto, con el tablero de verdad: llevan a su minijuego, vuelven a la misma
/// casilla con el resultado puesto y la ronda sigue.
#[test]
fn challenge_tiles_play_a_minigame_and_come_back() {
    use crate::catalog::Filter;
    // Desde justo antes de cada casilla, con el rival más cercano a la vista.
    for (from, family) in [(42, Filter::OneVsAll), (27, Filter::Duels)] {
        let mut g = Playtest::new();
        g.act(UiAction::AcceptGame(Game::Mode(Mode::Island)));
        g.act(UiAction::SetPlayers(4));
        g.act(UiAction::SetMovement(Movement::Classic));
        g.act(UiAction::Start);
        let mut b = Board::new(4);
        [from, 24, 1, 1].into_iter().enumerate().for_each(|(i, p)| b.put(i, Place::Isle(p)));
        b.force(0, 1);
        *g.app.world_mut().resource_mut::<Board>() = b;
        g.app.world_mut().resource_mut::<NextState<Screen>>().set(Screen::Title);
        g.run(0.2);
        g.app.world_mut().resource_mut::<NextState<Screen>>().set(Screen::Board);
        g.until(12.0, "reto", |g| g.screen() == Screen::Minigame);
        let run = g.app.world().resource::<Run>();
        assert_eq!((run.id.family(), run.challenge, run.solo()), (family, true, 0));
        assert!(family != Filter::Duels || run.duelists() == [0, 1]);
        let end = g.seconds + 150.0;
        while g.screen() == Screen::Minigame {
            assert!(g.seconds < end, "el reto no termina");
            g.step_and_begin();
        }
        let places: Vec<usize> = g.app.world().resource::<Run>().outcomes.iter().map(|o| o.place).collect();
        let round = g.app.world().resource::<Board>().round;
        g.until(12.0, "resultado", |g| g.app.world().resource::<Board>().phase() == crate::board::Phase::Outcome);
        let at = |i: usize| g.app.world().resource::<Board>().world.runners[i].place;
        let want = match (family, places[0], places[1]) {
            // Del 43, seis más o tres menos.
            (Filter::OneVsAll, 1, _) => (49, 24),
            (Filter::OneVsAll, ..) => (40, 24),
            (_, 1, 1) => (28, 24),
            (_, 1, _) => (33, 24),
            _ => (28, 29),
        };
        assert_eq!((at(0), at(1)), (Place::Isle(want.0), Place::Isle(want.1)), "{places:?}");
        assert_eq!(g.app.world().resource::<Board>().round, round, "un reto no gasta ronda");
    }
}

/// La erupción, con el tablero de verdad: tres tiradas y las casillas vuelven a su sitio.
#[test]
fn volcano_lasts_three_rolls_on_the_real_board() {
    use crate::board::rules::{Tile, VOLCANO_ROLLS};
    let mut g = Playtest::new();
    g.act(UiAction::AcceptGame(Game::Mode(Mode::Island)));
    g.act(UiAction::SetPlayers(4));
    g.act(UiAction::SetMovement(Movement::Classic));
    g.act(UiAction::Start);
    let mut b = Board::new(4);
    [29, 1, 1, 1].into_iter().enumerate().for_each(|(i, p)| b.put(i, Place::Isle(p)));
    b.force(0, 2);
    *g.app.world_mut().resource_mut::<Board>() = b;
    let lit = |g: &Playtest| g.app.world().resource::<Board>().world.lit;
    let left = |g: &Playtest| g.app.world().resource::<Board>().world.volcano_rolls_remaining;
    g.app.world_mut().resource_mut::<NextState<Screen>>().set(Screen::Title);
    g.run(0.2);
    g.app.world_mut().resource_mut::<NextState<Screen>>().set(Screen::Board);
    g.until(8.0, "erupción", |g| lit(g));
    assert_eq!(left(&g), VOLCANO_ROLLS);
    assert_eq!(g.app.world().resource::<Board>().world.tile(Place::Isle(5)), Tile::Minus);
    // Cada tirada la gasta de una en una; en medio puede haber un minijuego.
    let mut seen = vec![3];
    let end = g.seconds + 400.0;
    while lit(&g) {
        assert!(g.seconds < end, "el volcán no se apaga");
        g.step_and_begin();
        // La persona del asiento 1 también tira.
        g.app.world_mut().write_message(Press(0));
        if left(&g) != *seen.last().unwrap() {
            seen.push(left(&g));
        }
    }
    assert_eq!(seen, [3, 2, 1, 0]);
    assert_eq!(left(&g), 0);
    assert_eq!(g.app.world().resource::<Board>().world.tile(Place::Isle(5)), Tile::Tornado);
}

/// Deja el juego en marcha, sin ventana, con el servidor de mandos de verdad, para probar
/// la web con un navegador: `SERVE=60 cargo test serve_phones -- --ignored --nocapture`.
#[test]
#[ignore = "es para probar los móviles a mano"]
fn serve_phones() {
    let seconds: f32 = std::env::var("SERVE").ok().and_then(|s| s.parse().ok()).unwrap_or(60.0);
    // El registro es de todo el proceso: así se ve por qué se abre y se cierra cada conexión.
    App::new().add_plugins(bevy::log::LogPlugin::default());
    let mut g = Playtest::new();
    g.app.insert_resource(TimeUpdateStrategy::Automatic);
    println!("{:?}", g.app.world().resource::<crate::network::NetInfo>().url());
    // `MODE=2` lanza el tercer modo de fiesta cuando ya ha entrado el móvil, y `SPEED` lo acelera.
    let mut mode = std::env::var("MODE").ok().and_then(|s| s.parse::<usize>().ok()).map(|k| Mode::PARTY[k]);
    let speed: f32 = std::env::var("SPEED").ok().and_then(|s| s.parse().ok()).unwrap_or(1.0);
    let start = std::time::Instant::now();
    while start.elapsed().as_secs_f32() < seconds {
        if start.elapsed().as_secs_f32() > 4.0
            && let Some(m) = mode.take()
        {
            g.act(UiAction::AcceptGame(Game::Mode(m)));
            g.act(UiAction::SetPlayers(4));
            g.act(UiAction::Start);
            g.app.world_mut().resource_mut::<Time<Virtual>>().set_relative_speed(speed);
        }
        g.app.update();
        std::thread::sleep(Duration::from_millis(12));
    }
}
