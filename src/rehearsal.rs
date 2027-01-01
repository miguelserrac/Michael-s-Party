//! Ensayo general. Montar una escena es, sobre todo, levantar mallas y pintar caras: décimas de
//! segundo en las que no se mueve nada en pantalla. Aquí se monta antes, entera, en un mundo de
//! mentira y en otro hilo; lo que ha costado construir se trae a las estanterías de `Kit`, y al
//! entrar de verdad ya está hecho.
//!
//! Se ensaya la partida que se está preparando en la sala, el minijuego al que lleva el telón y
//! las miniaturas de las tarjetas. Si un ensayo sale mal no pasa nada: la escena se construye al
//! llegar, como siempre.

use std::collections::HashMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;

use bevy::ecs::system::{RunSystemOnce, SystemParam};
use bevy::prelude::*;
use bevy::tasks::{AsyncComputeTaskPool, Task, block_on, poll_once};

use crate::ask::Question;
use crate::audio::Play;
use crate::input::Press;
use crate::kit::{Goods, Kit, Shelves};
use crate::minigames::{self, MinigameId, Run};
use crate::modes::Party;
use crate::network::Buzz;
use crate::sky::Mood;
use crate::state::*;
use crate::transition::Transit;
use crate::ui::scenery::CameraRig;

/// Lo que se ensaya: qué, para cuántos, con qué azar y en qué travesía.
type Call = (Game, usize, u64, Voyage);
type Scene = Arc<dyn Fn(&mut World) -> Result<(), String> + Send + Sync>;

#[derive(Resource)]
pub struct Rehearsal {
    /// Apagado, todo se construye al llegar.
    pub on: bool,
    scenes: HashMap<Game, Scene>,
    /// Lo que cada escena espera encontrar en el mundo.
    props: Vec<fn(&mut World)>,
    running: Option<(Call, Task<Goods>)>,
    /// Terminado, y trayéndose poco a poco.
    arriving: Option<(Call, Goods)>,
    /// Lo último ensayado. Se guarda aquí para que no lo recojan antes de estrenarlo.
    ready: Option<(Call, Goods)>,
}

impl Default for Rehearsal {
    fn default() -> Self {
        Self { on: true, scenes: default(), props: vec![], running: None, arriving: None, ready: None }
    }
}

impl Rehearsal {
    pub fn rehearsing(&self) -> bool {
        self.running.is_some() || self.arriving.is_some()
    }

    fn underway(&self) -> Option<Call> {
        self.running.as_ref().map(|r| r.0).or(self.arriving.as_ref().map(|a| a.0))
    }

    /// Espera a que acabe el ensayo en marcha: las pruebas van mucho más deprisa que el reloj, y el
    /// otro hilo, no.
    #[cfg(test)]
    pub fn settle(&self) {
        let start = std::time::Instant::now();
        while self.running.as_ref().is_some_and(|(_, t)| !t.is_finished()) {
            assert!(start.elapsed().as_secs() < 60, "el ensayo no acaba");
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
    }

    /// ¿Queda algo que esperar antes de entrar en este minijuego?
    pub fn busy(&self, id: MinigameId) -> bool {
        self.underway().is_some_and(|c| c.0 == Game::Minigame(id))
    }
}

/// Apunta cómo se monta una escena. Lo hacen los `install` de minijuegos y modos.
pub fn learn<M: 'static>(app: &mut App, what: Game, setup: impl IntoSystem<(), (), M> + Clone + Send + Sync + 'static) {
    let scene = move |w: &mut World| w.run_system_once(setup.clone()).map_err(|e| e.to_string());
    app.world_mut().get_resource_or_init::<Rehearsal>().scenes.insert(what, Arc::new(scene));
}

/// Un modo guarda su partida en un recurso suyo: en el ensayo estrena uno.
pub fn prop<R: Resource + Default>(app: &mut App) {
    app.world_mut().get_resource_or_init::<Rehearsal>().props.push(|w| { w.init_resource::<R>(); });
}

pub fn plugin(app: &mut App) {
    app.init_resource::<Rehearsal>().add_systems(Update, rehearse);
}

/// Monta lo que sea en un mundo aparte, con las estanterías que hay, y vuelve con lo nuevo.
pub fn behind_the_scenes(shelves: Shelves, act: impl FnOnce(&mut World) + Send + 'static) -> Task<Goods> {
    AsyncComputeTaskPool::get().spawn(async move {
        let known = shelves.clone();
        let mut world = World::new();
        shelves.furnish(&mut world);
        if catch_unwind(AssertUnwindSafe(|| act(&mut world))).is_err() {
            return Goods::default();
        }
        Goods::collect(&mut world, &known)
    })
}

/// Lo que ha terminado una tarea, si ha terminado.
pub fn finished(task: &mut Task<Goods>) -> Option<Goods> {
    block_on(poll_once(task))
}

#[derive(SystemParam)]
struct Company<'w> {
    lobby: Res<'w, Lobby>,
    seats: Res<'w, Seats>,
    session: Res<'w, Session>,
    run: Res<'w, Run>,
}

/// Lo que va a hacer falta dentro de nada, y con qué gente.
fn coming(screen: Screen, modal: &Modal, transit: &Transit, c: &Company) -> Option<(Game, Session, u64)> {
    if transit.bound() == Some(Screen::Minigame) {
        return Some((Game::Minigame(c.run.id), c.session.clone(), c.run.luck));
    }
    let game = match modal.0 {
        Some(Overlay::Detail(g)) if !screen.in_game() => g,
        _ if matches!(screen, Screen::Players | Screen::Avatars | Screen::Config) => c.lobby.game,
        _ => return None,
    };
    let lobby = Lobby { game, players: c.lobby.total_for(game, &c.seats), ..c.lobby.clone() };
    Some((game, Session::start(&lobby, &c.seats), lobby.luck))
}

fn rehearse(mut r: ResMut<Rehearsal>, mut kit: Kit, screen: Res<State<Screen>>, modal: Res<Modal>, transit: Res<Transit>, company: Company, assets: Res<AssetServer>) {
    if !r.on {
        return;
    }
    let r = &mut *r;
    if let Some((what, task)) = &mut r.running && let Some(goods) = finished(task) {
        r.arriving = Some((*what, goods));
        r.running = None;
    }
    if r.arriving.as_mut().is_some_and(|a| a.1.unpack(&mut kit)) {
        r.ready = r.arriving.take();
    }
    let Some((game, session, luck)) = coming(*screen.get(), &modal, &transit, &company) else {
        // Ya se ha estrenado, o no se va a jugar.
        if transit.idle() {
            (r.arriving, r.ready) = (None, None);
        }
        return;
    };
    let what = (game, session.len(), luck, company.lobby.voyage);
    if r.ready.as_ref().is_some_and(|x| x.0 == what) || r.underway() == Some(what) {
        return;
    }
    let Some(scene) = r.scenes.get(&game).cloned() else { return };
    let (props, mut lobby, roles, challenge) = (r.props.clone(), company.lobby.clone(), company.run.roles, company.run.challenge);
    lobby.luck = luck;
    let assets = assets.clone();
    let task = behind_the_scenes(kit.shelves(), move |w| {
        crate::booth::stand_in(w, assets);
        set_the_stage(w, game, lobby, session, roles, challenge);
        props.iter().for_each(|p| p(w));
        if let Err(e) = scene(w) {
            warn!("No se ha podido ensayar {game:?}: {e}");
        }
    });
    r.arriving = None;
    r.running = Some((what, task));
}

/// Todo lo que lee el montaje de una escena.
fn set_the_stage(w: &mut World, game: Game, lobby: Lobby, session: Session, roles: Option<(usize, usize)>, challenge: bool) {
    let n = session.len();
    if let Game::Minigame(id) = game {
        let roles = roles.filter(|_| challenge).or_else(|| minigames::shared::cast(id.family(), n, &vec![false; n], |k| rand::random_range(0..k)));
        w.insert_resource(Run { roles, challenge, luck: lobby.luck, ..Run::new(id, false) });
    } else {
        w.init_resource::<Run>();
    }
    w.insert_resource(match game {
        Game::Mode(m) => Party::new(m, lobby.luck),
        Game::Minigame(_) => Party::default(),
    });
    w.insert_resource(crate::board::Board::new(n));
    w.insert_resource(Seats::new(&default()));
    w.insert_resource(lobby);
    w.insert_resource(session);
    w.init_resource::<CameraRig>();
    w.init_resource::<Mood>();
    w.init_resource::<Question>();
    w.init_resource::<Time>();
    w.init_resource::<State<Screen>>();
    w.init_resource::<NextState<Screen>>();
    w.init_resource::<ButtonInput<KeyCode>>();
    w.init_resource::<Messages<Press>>();
    w.init_resource::<Messages<Buzz>>();
    w.init_resource::<Messages<Play>>();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::playtest::Playtest;

    /// Todas las escenas se pueden montar en el mundo de mentira, con cualquier número de gente, y
    /// traen algo que aquí no estaba.
    #[test]
    fn every_scene_can_be_rehearsed() {
        let mut g = Playtest::new();
        let w = g.app.world_mut();
        let (scenes, props) = { let r = w.resource::<Rehearsal>(); (r.scenes.clone(), r.props.clone()) };
        assert_eq!(scenes.len(), MinigameId::ALL.len() + crate::catalog::Mode::PARTY.len() + 3);
        let shelves = w.run_system_once(|kit: Kit| kit.shelves()).unwrap();
        let assets = w.resource::<AssetServer>().clone();
        let mut idle = vec![];
        for (game, scene) in scenes {
            for n in [1, 2, 5, 8] {
                let lobby = Lobby { game, players: n.clamp(game.min_players(), game.max_players()), ..default() };
                let session = Session::start(&lobby, w.resource::<Seats>());
                let mut mock = World::new();
                shelves.clone().furnish(&mut mock);
                crate::booth::stand_in(&mut mock, assets.clone());
                set_the_stage(&mut mock, game, lobby, session, None, false);
                props.iter().for_each(|p| p(&mut mock));
                scene(&mut mock).unwrap_or_else(|e| panic!("{game:?} con {n}: {e}"));
                // De dos en adelante hay, por lo menos, alguien a quien vestir.
                if n > 1 && Goods::collect(&mut mock, &shelves).len() == 0 {
                    idle.push((game, n));
                }
            }
        }
        assert!(idle.is_empty(), "el ensayo no les sirve de nada: {idle:?}");
    }
}
