//! Partidas completas sin ventana ni tarjeta gráfica, con el tiempo simulado.
//! Detectan lo que el compilador no ve: sistemas incompatibles, fases que no avanzan…

use std::collections::HashMap;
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
use crate::rehearsal::Rehearsal;
use crate::state::*;
use crate::storage::Records;
use crate::transition::Transit;
use crate::ui::world::WorldLabel;
use crate::ui::{Activate, Keyed, UiAction};

pub struct Playtest {
    pub app: App,
    seconds: f32,
    /// Segundos por fotograma.
    dt: f32,
}

impl Playtest {
    pub fn new() -> Self {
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
        // Desde el menú se entra directo; el telón de los modos sí se juega entero.
        app.world_mut().resource_mut::<Transit>().menus = false;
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
        if self.screen() == Screen::Minigame && run.phase == Phase::Instructions && run.t > 1.0 && self.app.world().resource::<Transit>().idle() {
            self.app.world_mut().write_message(Activate(UiAction::Begin));
        }
        self.step();
    }

    /// Quiénes juegan, por su avatar.
    fn cast(&self) -> Vec<crate::avatar::AvatarSpec> {
        self.app.world().resource::<Session>().players.iter().map(|p| p.spec.clone()).collect()
    }

    /// Piezas del marcador (y rótulos sueltos) que se ven ahora, cada una con lo que la
    /// distingue: su nombre propio, su rectángulo o el punto del mundo al que va pegada.
    fn pieces(&mut self) -> HashMap<String, Entity> {
        type Piece<'a> = (Entity, &'a Node, Option<&'a WorldLabel>, Option<&'a Keyed>, Option<&'a Text>);
        self.app.world_mut().run_system_once(|roots: Query<(Entity, Option<&GlobalZIndex>, Has<WorldLabel>), (With<Node>, Without<ChildOf>)>, kids: Query<&Children>, q: Query<Piece>| {
            let mut found: HashMap<String, Vec<Entity>> = HashMap::new();
            for (root, z, sign) in roots.iter().filter(|r| r.2 || r.1.is_some_and(|z| z.0 == 8)) {
                let mut todo = vec![(root, format!("{:?}", z.map(|z| z.0)))];
                while let Some((e, mut path)) = todo.pop() {
                    let Ok((_, n, label, key, _)) = q.get(e) else { continue };
                    if let Some(k) = key {
                        path += &format!("/{k:?}");
                    }
                    let px = |v: Val| matches!(v, Val::Px(_));
                    if let Some(l) = label {
                        let text = kids.iter_descendants(e).filter_map(|d| q.get(d).ok()?.4).last().map_or("", |t| t.0.as_str());
                        found.entry(format!("{path} rótulo {:?} {:?} {}", l.at, l.follow, if sign { text } else { "" })).or_default().push(e);
                    } else if n.position_type == PositionType::Absolute && px(n.left) && px(n.top) && px(n.width) {
                        found.entry(format!("{path} caja {:?}", (n.left, n.top, n.width, n.height))).or_default().push(e);
                    }
                    todo.extend(kids.get(e).into_iter().flatten().map(|c| (*c, path.clone())));
                }
            }
            // Lo que no se distingue de otro (los contornos de una letra) no sirve de testigo.
            found.into_iter().filter(|(_, v)| v.len() == 1).map(|(k, v)| (k, v[0])).collect::<HashMap<String, Entity>>()
        }).unwrap()
    }

    /// Nada de lo que sigue a la vista se ha borrado y vuelto a crear desde el fotograma anterior:
    /// eso es lo que se ve como un parpadeo. Solo cuenta la mesa, y no cuando la escena entera
    /// se acaba de montar.
    fn steady(&mut self, before: &mut HashMap<String, Entity>) {
        let staged = self.app.world().resource::<Messages<StateTransitionEvent<Screen>>>().iter_current_update_messages().next().is_some();
        if staged || !matches!(self.screen(), Screen::Party | Screen::Board) {
            before.clear();
            return;
        }
        let now = self.pieces();
        for (what, e) in &now {
            assert!(before.get(what).is_none_or(|b| b == e), "parpadea a los {:.1} s: {what}", self.seconds);
        }
        *before = now;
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

/// Cada partida nueva trae otras CPU, también con «¡Jugar ya!»; se ven ya en la sala, no
/// cambian mientras se juega ni con «Otra vez», y la que se viste a mano se queda como está.
#[test]
fn every_game_brings_new_cpus() {
    let mut g = Playtest::new();
    let game = Game::Minigame(MinigameId::MentalCount);
    let play = |g: &mut Playtest| {
        g.run(0.5);
        g.act(UiAction::Begin);
        g.until(40.0, "resultados", |g| g.phase() == Phase::Results);
        g.run(1.5);
    };
    let seats = |g: &Playtest, n: usize| g.app.world().resource::<Seats>().0[..n].iter().map(|s| s.spec.clone()).collect::<Vec<_>>();
    let different = |v: &[crate::avatar::AvatarSpec]| (0..v.len()).all(|i| (0..i).all(|j| !v[i].twin(&v[j])));
    let mut last = seats(&g, 4);
    for k in 0..4 {
        if k % 2 == 0 {
            g.act(UiAction::AcceptGame(game));
            g.act(UiAction::SetPlayers(4));
            let lobby = seats(&g, 4);
            g.act(UiAction::Start);
            assert_eq!(g.cast(), lobby, "juegan las que se veían en la sala");
        } else {
            g.act(UiAction::Quick(game));
        }
        let cast = g.cast();
        assert!(cast.len() == 4 && different(&cast));
        assert_eq!(cast[0], last[0], "la persona es siempre la misma");
        assert!(cast[1..].iter().all(|a| !last[1..].contains(a)), "las CPU son otras");
        play(&mut g);
        g.act(UiAction::Again);
        assert_eq!((g.phase(), g.cast()), (Phase::Instructions, cast.clone()));
        g.act(UiAction::ExitToMenu);
        last = cast;
    }
    // Una CPU elegida a mano se respeta, en esta partida y en las siguientes.
    g.act(UiAction::AcceptGame(game));
    g.act(UiAction::SetPlayers(4));
    let mine = crate::avatar::spec::presets()[12].clone();
    g.act(UiAction::SeatAvatar(2, mine.id.clone()));
    let lobby = seats(&g, 8);
    assert!(lobby[2] == mine && different(&lobby));
    g.act(UiAction::Start);
    assert_eq!(g.cast(), lobby[..4]);
    g.act(UiAction::ExitToMenu);
    g.act(UiAction::Quick(game));
    assert!(g.cast()[2] == mine && different(&g.cast()) && g.cast()[1] != lobby[1]);
    // Y si en la sala alguien se pone lo que lleva una CPU, es la CPU la que cambia.
    g.act(UiAction::ExitToMenu);
    g.act(UiAction::AcceptGame(game));
    let wanted = seats(&g, 4)[1].id.clone();
    g.act(UiAction::SeatAvatar(0, wanted.clone()));
    let lobby = seats(&g, 8);
    assert!(lobby[0].id == wanted && different(&lobby));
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
        // Jugando de verdad, el ensayo de un reto acaba antes de que se cierre el telón.
        g.app.world().resource::<Rehearsal>().settle();
        if g.screen() == Screen::Board {
            time += 1.0 / 30.0;
            let b = g.app.world().resource::<Board>();
            rounds = b.round;
            let now = format!("{:?}{:?}", b.phase(), b.world.runners);
            waiting = if now == last { waiting + 1.0 / 30.0 } else { 0.0 };
            last = now;
            // La presentación dura diez segundos y no mueve a nadie, un desempate puede dar
            // varias vueltas y la bola del dragón tarda en llegar abajo.
            let limit = match b.phase() {
                crate::board::Phase::Intro => 11.0,
                crate::board::Phase::Playoff => 20.0,
                crate::board::Phase::Outcome => 11.0,
                _ => 7.0,
            };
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
    let (cast, mut seen) = (g.cast(), HashMap::new());
    while g.screen() != Screen::Ceremony {
        assert!(g.seconds < end, "la partida no termina");
        g.step_and_begin();
        g.steady(&mut seen);
    }
    g.run(0.5);
    let b = g.app.world().resource::<Board>();
    assert_eq!(b.world.runners[b.standings()[0]].place, Place::Isle(GOAL));
    assert!((3..80).contains(&b.round), "{} rondas", b.round);
    assert_eq!(g.app.world().resource::<Records>().island_games, 1);
    g.act(UiAction::Again);
    assert_eq!(g.screen(), Screen::Board);
    assert_eq!(g.cast(), cast, "la revancha es entre los mismos");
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
    let (cast, mut seen) = (g.cast(), HashMap::new());
    while g.screen() != Screen::Ceremony {
        g.step_and_begin();
        g.steady(&mut seen);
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
    assert_eq!(g.cast(), cast, "la revancha es entre los mismos");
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

/// Tablero preparado, con su escena recién montada.
fn stage_board(players: usize, movement: Movement, prepare: impl Fn(&mut Board)) -> Playtest {
    let mut g = Playtest::new();
    g.act(UiAction::AcceptGame(Game::Mode(Mode::Island)));
    g.act(UiAction::SetPlayers(players));
    g.act(UiAction::SetMovement(movement));
    g.act(UiAction::Start);
    let mut b = Board::new(players);
    prepare(&mut b);
    *g.app.world_mut().resource_mut::<Board>() = b;
    g.app.world_mut().resource_mut::<NextState<Screen>>().set(Screen::Title);
    g.run(0.2);
    g.app.world_mut().resource_mut::<NextState<Screen>>().set(Screen::Board);
    g
}

/// Un duelo entre dos CPU se salta antes de jugarlo o a medias: hay un ganador, avanza cinco y la
/// partida sigue. Si se bate una persona, no se ofrece.
#[test]
fn duels_between_bots_can_be_skipped_before_and_during() {
    use crate::board::{Phase, skip::{Offer, What}};
    let offered = |g: &Playtest| g.app.world().resource::<Offer>().0;
    let stage = |bots: bool| {
        stage_board(4, Movement::Classic, move |b| {
            let who = usize::from(bots);
            [24, 27, 24, 1].into_iter().enumerate().for_each(|(i, p)| b.put(i, Place::Isle(p)));
            b.put(who, Place::Isle(27));
            b.put(1 - who, Place::Isle(if bots { 1 } else { 24 }));
            b.force(who, 1);
        })
    };
    for during in [false, true] {
        let mut g = stage(true);
        g.until(12.0, "la oferta", |g| offered(g) == Some(What::Duel));
        assert_eq!(g.screen(), Screen::Board, "se ofrece ya antes de ir a jugarlo");
        if during {
            g.until(12.0, "el duelo", |g| g.screen() == Screen::Minigame && offered(g) == Some(What::Duel));
        }
        let played = g.app.world().resource::<crate::storage::Records>().minigames_played;
        g.act(UiAction::Skip);
        g.until(8.0, "resultado", |g| g.screen() == Screen::Board && g.app.world().resource::<Board>().phase() == Phase::Outcome);
        let b = g.app.world().resource::<Board>();
        let at = [1, 2].map(|i| b.world.runners[i].place);
        assert!([[33, 24], [28, 29]].iter().any(|w| at == w.map(Place::Isle)), "{at:?}");
        assert_eq!(g.app.world().resource::<crate::storage::Records>().minigames_played, played, "saltárselo no cuenta como jugado");
        g.until(20.0, "que siga la partida", |g| g.app.world().resource::<Board>().phase() != Phase::Outcome);
    }
    let mut g = stage(false);
    while g.screen() == Screen::Board {
        assert_ne!(offered(&g), Some(What::Duel), "se bate una persona");
        g.run(0.1);
        assert!(g.seconds < 40.0);
    }
}

/// Cualquier acrobacia se puede saltar: la ficha aparece ya en su casilla y no queda nadie suelto.
#[test]
fn stunts_can_be_skipped() {
    use crate::board::{Pawn, Phase, skip::{Offer, What}};
    for (from, to) in [(22, 39..=41), (67, 50..=52)] {
        let mut g = stage_board(2, Movement::Classic, |b| {
            b.put(0, Place::Isle(from));
            b.put(1, Place::Isle(1));
            b.force(0, 1);
        });
        g.until(12.0, "la acrobacia", |g| g.app.world().resource::<Offer>().0 == Some(What::Stunt));
        g.act(UiAction::Skip);
        g.run(0.2);
        let Place::Isle(n) = g.app.world().resource::<Board>().world.runners[0].place else { panic!("en la isla") };
        assert!(to.contains(&n), "{n}");
        assert_eq!(g.app.world().resource::<Offer>().0, None);
        let want = crate::board::terrain::point(Place::Isle(n));
        let w = g.app.world_mut();
        assert!(w.query_filtered::<&Transform, With<Pawn>>().iter(w).any(|t| t.translation.distance(want) < 0.9), "la ficha ya está en la {n}");
        g.until(6.0, "que siga la partida", |g| g.app.world().resource::<Board>().phase() != Phase::Outcome);
    }
}

/// Los ocho en la cuesta y el dragón despierto: acaban todos en la misma casilla, sin pisarse,
/// y la partida sigue. Por turnos y en paralelo.
#[test]
fn dragon_ball_sweeps_eight_players_on_the_real_board() {
    use crate::board::{Pawn, Phase, rules::REFUGE};
    for movement in [Movement::Classic, Movement::Parallel] {
        let mut g = stage_board(8, movement, |b| {
            [62, 60, 57, 53, 59, 55, 52, 51].into_iter().enumerate().for_each(|(i, p)| b.put(i, Place::Isle(p)));
            b.force(0, 1);
        });
        g.until(6.0, "la bola", |g| g.app.world().resource::<Board>().phase() == Phase::Outcome);
        g.until(12.0, "el final de la bola", |g| g.app.world().resource::<Board>().phase() != Phase::Outcome);
        let b = g.app.world().resource::<Board>();
        assert!(b.world.runners.iter().all(|r| r.place == Place::Isle(REFUGE)));
        let w = g.app.world_mut();
        let at: Vec<Vec3> = w.query_filtered::<&Transform, With<Pawn>>().iter(w).map(|t| t.translation).collect();
        assert!((0..8).all(|i| (0..i).all(|j| at[i].distance(at[j]) > 0.6)), "se pisan: {at:?}");
    }
}

/// Un empate con dado en juego se desempata solo aunque la persona que empata no conteste.
#[test]
fn ties_are_settled_even_if_nobody_answers() {
    use crate::board::Phase;
    use crate::minigames::Outcome;
    for press in [false, true] {
        let mut g = stage_board(4, Movement::Classic, |b| {
            b.minigame_done(&[1, 1, 3, 4].map(|place| Outcome { place, detail: String::new() }), Movement::Classic);
            b.load(vec![vec![4, 4, 1, 1], vec![2, 5, 1, 1]]);
        });
        g.run(0.5);
        let start = g.seconds;
        assert_eq!(g.app.world().resource::<Board>().phase(), Phase::Playoff);
        while g.app.world().resource::<Board>().phase() == Phase::Playoff {
            assert!(g.seconds - start < if press { 11.0 } else { 17.0 }, "el desempate se ha parado");
            if press {
                g.app.world_mut().write_message(Press(0));
            }
            g.run(1.0 / 30.0);
        }
        let b = g.app.world().resource::<Board>();
        assert_eq!((b.phase(), b.order.as_slice()), (Phase::Roll, &[1, 0, 2, 3][..]));
        use crate::board::rules::Medal::*;
        assert_eq!(b.prizes(), [Some(Silver), Some(Gold), Some(Bronze), Some(None)]);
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

/// El telón entre pantallas: tapa antes de cambiar, no se alarga, se puede saltar y mientras está
/// echado no se mueve nada de lo que hay detrás.
#[test]
fn curtains_cover_every_change_of_screen() {
    let busy = |g: &Playtest| !g.app.world().resource::<Transit>().idle();
    // Un minijuego suelto, desde el menú, dejándolo terminar.
    let mut g = Playtest::new();
    g.app.world_mut().resource_mut::<Transit>().menus = true;
    g.act(UiAction::AcceptGame(Game::Minigame(MinigameId::BridgeTraps)));
    g.act(UiAction::SetPlayers(8));
    g.act(UiAction::Start);
    assert!(busy(&g) && g.screen() != Screen::Minigame, "ha cambiado sin taparse");
    let start = g.seconds;
    g.until(1.0, "cambio tapado", |g| g.screen() == Screen::Minigame);
    assert!(busy(&g) && !g.app.world().resource::<Transit>().settled());
    g.until(3.0, "telón fuera", |g| !busy(g));
    assert!(g.seconds - start < 3.0, "dura {} s", g.seconds - start);
    // «Otra vez» no espera a ningún telón.
    g.act(UiAction::Begin);
    let n = 8;
    g.app.world_mut().resource_mut::<Run>().finish(vec![crate::minigames::Outcome { place: 1, detail: String::new() }; n]);
    g.run(1.2);
    g.act(UiAction::Again);
    assert!(!busy(&g) && g.phase() == Phase::Instructions);
    g.act(UiAction::ExitToMenu);

    // Desde un modo, saltándolo a la ida y a la vuelta.
    for mode in [Mode::Island, Mode::Bingo] {
        g.act(UiAction::AcceptGame(Game::Mode(mode)));
        g.act(UiAction::SetPlayers(4));
        g.act(UiAction::Start);
        let table = g.screen();
        g.run(1.0);
        *g.app.world_mut().resource_mut::<Run>() = Run::new(MinigameId::Barrels, true);
        g.app.world_mut().resource_mut::<NextState<Screen>>().set(Screen::Minigame);
        g.run(0.4);
        assert!(busy(&g) && g.screen() == table);
        g.app.world_mut().write_message(Press(0));
        g.until(1.3, "ida saltada", |g| !busy(g));
        assert_eq!((g.screen(), g.phase()), (Screen::Minigame, Phase::Instructions));
        g.act(UiAction::Begin);
        g.app.world_mut().resource_mut::<Run>().finish((1..5).map(|k| crate::minigames::Outcome { place: k, detail: String::new() }).collect());
        g.run(1.2);
        g.act(UiAction::Continue);
        assert!(busy(&g));
        g.run(0.2);
        g.app.world_mut().write_message(crate::input::Nav::Ok);
        g.until(1.3, "vuelta saltada", |g| !busy(g));
        assert_eq!(g.screen(), table);
        // Si el escenario desaparece, se cambia de pantalla sin esperar a nadie.
        g.app.world_mut().resource_mut::<NextState<Screen>>().set(Screen::Minigame);
        g.run(0.2);
        let mut stages = g.app.world_mut().query_filtered::<Entity, With<crate::transition::Backstage>>();
        let gone: Vec<Entity> = stages.iter(g.app.world()).collect();
        assert!(busy(&g) && !gone.is_empty());
        gone.into_iter().for_each(|e| {
            g.app.world_mut().despawn(e);
        });
        g.run(0.2);
        assert!(!busy(&g) && g.screen() == Screen::Minigame, "el telón sin escenario se queda esperando");
        g.act(UiAction::Begin);
        g.app.world_mut().resource_mut::<Run>().finish((1..5).map(|k| crate::minigames::Outcome { place: k, detail: String::new() }).collect());
        g.run(1.2);
        g.act(UiAction::Continue);
        g.until(3.0, "vuelta", |g| !busy(g));
        assert_eq!(g.screen(), table);
        // Salir a mitad de camino no deja el telón colgado.
        g.app.world_mut().resource_mut::<NextState<Screen>>().set(Screen::Minigame);
        g.run(0.2);
        assert!(busy(&g));
        g.act(UiAction::ExitToMenu);
        assert!(!busy(&g) && g.screen() == Screen::MainMenu);
    }
}

/// Lo que pesa todo lo que hay guardado, en mallas y en texturas. Sin tarjeta gráfica no se sube
/// nada, así que sigue todo a la vista.
fn held(g: &Playtest) -> u64 {
    let w = g.app.world();
    let meshes: usize = w.resource::<Assets<Mesh>>().iter().map(|(_, m)| m.get_vertex_buffer_size() + m.get_index_buffer_bytes().map_or(0, <[u8]>::len)).sum();
    let images: usize = w.resource::<Assets<Image>>().iter().map(|(_, i)| i.data.as_ref().map_or(0, Vec::len)).sum();
    (meshes + images) as u64 >> 20
}

/// Lo mismo, desglosado por tamaños: para saber qué se ha quedado.
fn inventory(g: &Playtest) -> String {
    let w = g.app.world();
    let mut kinds: std::collections::BTreeMap<String, (usize, usize)> = default();
    for (_, i) in w.resource::<Assets<Image>>().iter() {
        let k = kinds.entry(format!("{}x{}x{}", i.width(), i.height(), i.texture_descriptor.size.depth_or_array_layers)).or_default();
        *k = (k.0 + 1, k.1 + i.data.as_ref().map_or(0, Vec::len));
    }
    for (_, m) in w.resource::<Assets<Mesh>>().iter() {
        let k = kinds.entry("mallas".into()).or_default();
        *k = (k.0 + 1, k.1 + m.get_vertex_buffer_size() + m.get_index_buffer_bytes().map_or(0, <[u8]>::len));
    }
    let mut kinds: Vec<_> = kinds.into_iter().collect();
    kinds.sort_by_key(|k| std::cmp::Reverse(k.1.1));
    kinds.iter().take(9).map(|(name, (n, bytes))| format!("{name}: {n} en {} MB", bytes >> 20)).collect::<Vec<_>>().join(" · ")
}

/// Quien entra al bingo nada más abrir el juego, con las fotos de la casa a medio hacer, ve todas
/// las caras de los cartones enseguida.
#[test]
fn bingo_faces_arrive_even_right_after_boot() {
    let mut g = Playtest::new();
    g.act(UiAction::AcceptGame(Game::Mode(Mode::Bingo)));
    g.act(UiAction::SetPlayers(8));
    g.act(UiAction::Start);
    g.until(4.0, "el bingo", |g| g.screen() == Screen::Party);
    assert!(crate::booth::faces_due(g.app.world()) > 0, "ya estaban todas: esto no prueba nada");
    // Se hacen en otro hilo, así que aquí se va al paso del reloj.
    let end = g.seconds + 20.0;
    while crate::booth::faces_due(g.app.world()) > 0 {
        assert!(g.seconds < end, "faltan {} caras", crate::booth::faces_due(g.app.world()));
        std::thread::sleep(std::time::Duration::from_millis(20));
        g.step();
    }
    println!("caras listas a los {:.1} s", g.seconds + 20.0 - end);
    assert_eq!(g.screen(), Screen::Party);
}

/// Encadena partidas de modos distintos, cada una con dos minijuegos, sus idas y vueltas y caras
/// nuevas, y vuelve siempre al menú: lo que se usó en una no se puede quedar para siempre.
#[test]
fn memory_does_not_grow_party_after_party() {
    use crate::minigames::Outcome;
    let mut g = Playtest::new().coarse(10.0);
    g.act(UiAction::Goto(Screen::MainMenu));
    // Hasta que todas las tarjetas del menú tienen su foto. El reloj de la prueba corre mucho más
    // que los hilos que las preparan: se les espera.
    let (mut after, mut peak, mut steps) = (vec![], (0, String::new()), 0);
    while !crate::booth::all_taken(g.app.world()) {
        std::thread::sleep(std::time::Duration::from_millis(2));
        g.step();
        steps += 1;
        if steps % 20 == 0 && held(&g) > peak.0 {
            peak = (held(&g), format!("las fotos: {}", inventory(&g)));
        }
    }
    println!("con las fotos de las tarjetas, como mucho {} MB", peak.0);
    for mode in [Mode::Bingo, Mode::Island, Mode::ColorTrio, Mode::WorldTour, Mode::LuckyWheel, Mode::Pairs, Mode::ColorTrio] {
        g.act(UiAction::AcceptGame(Game::Mode(mode)));
        let people = if mode == Mode::Pairs { 2 } else { 8 };
        g.act(UiAction::SetPlayers(people));
        g.act(UiAction::Start);
        let end = g.seconds + 1500.0;
        let (mut played, mut before) = (0, Screen::MainMenu);
        // Un bingo con suerte puede acabar antes.
        while g.screen() != Screen::Ceremony && (played < 2 || g.screen() == Screen::Minigame || !g.app.world().resource::<Transit>().idle()) {
            assert!(g.seconds < end, "{mode:?}: no llegan los minijuegos ({played})");
            g.step_and_begin();
            if ((g.seconds * 10.0) as usize).is_multiple_of(31) {
                g.app.world_mut().write_message(Press(0));
            }
            let now = g.screen();
            if now != before {
                played += usize::from(now == Screen::Minigame);
                if held(&g) > peak.0 {
                    peak = (held(&g), format!("{mode:?}, {now:?}: {}", inventory(&g)));
                }
            }
            before = now;
            // Con un rato de juego basta.
            let mut run = g.app.world_mut().resource_mut::<Run>();
            if now == Screen::Minigame && run.phase == Phase::Play && run.t > 3.0 {
                run.finish((0..people).map(|i| Outcome { place: i + 1, detail: String::new() }).collect());
            }
        }
        g.act(UiAction::ExitToMenu);
        // También se espera a los ensayos que hayan quedado a medias.
        while g.app.world().resource::<Rehearsal>().rehearsing() {
            std::thread::sleep(std::time::Duration::from_millis(5));
            g.step();
        }
        g.run(12.0);
        assert_eq!(g.screen(), Screen::MainMenu);
        after.push(held(&g));
        println!("{mode:?}: {} MB · {}", held(&g), inventory(&g));
    }
    println!("en el menú, tras cada partida: {after:?} MB; como mucho: {} MB · {}", peak.0, peak.1);
    assert!(after.iter().all(|a| *a <= after[0] + 30), "{after:?}");
    assert!(peak.0 < 700, "como mucho: {} MB · {}", peak.0, peak.1);
}
