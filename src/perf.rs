//! Medidas de memoria y de fluidez con el motor gráfico real y sin ventana, para comparar dos
//! versiones del juego. Como las capturas, no van con el resto de pruebas:
//!
//! `cargo test perf_memory -- --ignored --nocapture` encadena diez partidas de modos distintos y
//! dice lo que ocupa el juego al volver al menú tras cada una. `perf_boot` mide los fotogramas del
//! arranque, con las miniaturas a medio hacer, y `perf_entry`, la entrada a cada modo.
//!
//! Lo que se dibuja en cada plano lo dicen las propias capturas (`shots.rs`).

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use bevy::prelude::*;
use bevy::render::render_resource::{PipelineCache, PipelineDescriptor};
use bevy::render::{Render, RenderApp, RenderSystems};
use bevy::time::TimeUpdateStrategy;

use crate::catalog::Mode;
use crate::meter::{Gauge, memory};
use crate::minigames::{MinigameId, Outcome, Phase, Rank, Run};
use crate::shots::Studio;
use crate::state::*;
use crate::ui::UiAction;

/// Los sombreadores que se han tenido que compilar: cada uno es un tirón la primera vez.
#[derive(Resource, Clone, Default)]
struct Compiled(Arc<Mutex<Vec<String>>>);

fn compiled(cache: Res<PipelineCache>, c: Res<Compiled>) {
    let mut c = c.0.lock().unwrap();
    for p in cache.pipelines().skip(c.len()) {
        c.push(match &p.descriptor {
            PipelineDescriptor::RenderPipelineDescriptor(d) => {
                let defs = d.fragment.as_ref().map_or(vec![], |f| f.shader_defs.iter().map(|s| format!("{s:?}")).collect());
                let flags: Vec<&str> = defs.iter().filter_map(|d| d.split('"').nth(1)).filter(|d| ["TONEMAP", "FOG", "SKINNED", "VERTEX_", "BLEND", "MAY_DISCARD", "ALPHA", "MSAA", "MULTI"].iter().any(|k| d.contains(k))).collect();
                let blend = d.fragment.as_ref().and_then(|f| f.targets.first()?.as_ref()?.blend).is_some();
                let atr = d.vertex.buffers.first().map_or(0, |b| b.attributes.len());
                format!("{} ({atr} atributos, {:?}, x{}, mezcla {blend}) {}", d.label.as_deref().unwrap_or("?"), d.primitive.cull_mode, d.multisample.count, flags.join(" "))
            }
            PipelineDescriptor::ComputePipelineDescriptor(d) => format!("cálculo: {}", d.label.as_deref().unwrap_or("?")),
        });
    }
}

/// Lo que han tardado los dos mundos en el último fotograma, sin contar lo que dibuja la tarjeta.
#[derive(Resource, Clone, Default)]
struct Work(Arc<Mutex<(Option<Instant>, f32, Option<Instant>, f32)>>);

fn clocks() -> (Studio, Work) {
    let w = Work::default();
    (Studio::with(|app| wind(app, &w)), w)
}

fn wind(app: &mut App, w: &Work) {
    app.insert_resource(w.clone())
        .add_systems(First, |w: Res<Work>| w.0.lock().unwrap().0 = Some(Instant::now()))
        .add_systems(Last, |w: Res<Work>| {
            let mut w = w.0.lock().unwrap();
            w.1 = w.0.map_or(0.0, |t| t.elapsed().as_secs_f32() * 1000.0);
        });
    // Del mundo de dibujo, solo preparar lo nuevo: con un controlador por software, el resto es
    // pintar y no dice nada de un PC.
    let c = Compiled::default();
    app.insert_resource(c.clone());
    app.sub_app_mut(RenderApp).insert_resource(w.clone()).insert_resource(c).add_systems(Render, compiled.in_set(RenderSystems::Cleanup))
        .add_systems(Render, (|w: Res<Work>| w.0.lock().unwrap().2 = Some(Instant::now())).in_set(RenderSystems::ExtractCommands))
        .add_systems(Render, (|w: Res<Work>| {
            let mut w = w.0.lock().unwrap();
            w.3 = w.2.map_or(0.0, |t| t.elapsed().as_secs_f32() * 1000.0);
        }).in_set(RenderSystems::Queue));
}

fn mb(b: u64) -> u64 {
    b >> 20
}

fn report(s: &mut Studio, what: &str) {
    s.frames(3, true);
    let g = s.app.world().resource::<Gauge>().read();
    let (meshes, images) = (s.app.world().resource::<Assets<Mesh>>().len(), s.app.world().resource::<Assets<Image>>().len());
    println!("{what}: RAM {} MB · mallas {} MB en {meshes} · texturas {} MB en {images}", mb(memory().unwrap_or(0)), mb(g.meshes), mb(g.images));
}

/// Una partida resumida: entra, juega `games` minijuegos con sus idas y vueltas y sale al menú. La
/// mesa sigue su curso; los minijuegos se acaban a los pocos segundos.
fn party(s: &mut Studio, mode: Mode, people: usize, games: usize) {
    s.act(UiAction::AcceptGame(Game::Mode(mode)));
    s.app.world_mut().resource_mut::<Seats>().0[1].keyboard = mode == Mode::Friendship;
    s.act(UiAction::SetPlayers(people));
    s.run(0.5);
    s.act(UiAction::Start);
    s.pace(0.1);
    s.frames(20, false);
    s.frames(2, true);
    let (mut played, mut before) = (0, Screen::MainMenu);
    for _ in 0..9_000 {
        let screen = *s.app.world().resource::<State<Screen>>().get();
        if screen == Screen::Ceremony || (played == games && screen != Screen::Minigame) {
            break;
        }
        // La mesa, otra vez montada.
        s.frames(1, screen != before);
        played += usize::from(screen == Screen::Minigame && before != screen);
        before = screen;
        if screen != Screen::Minigame {
            continue;
        }
        let run = s.app.world().resource::<Run>();
        match run.phase {
            Phase::Instructions if run.t > 0.5 => s.act(UiAction::Begin),
            Phase::Play if run.t > 3.0 => {
                let coop = run.id.family() == crate::catalog::Filter::Coop;
                s.frames(2, true);
                let mut run = s.app.world_mut().resource_mut::<Run>();
                if coop {
                    run.finish_coop(Rank::B, 2, "14 canastas".into());
                } else {
                    run.finish((0..people).map(|i| Outcome { place: i + 1, detail: "12 puntos".into() }).collect());
                }
            }
            Phase::Results if run.t > 1.0 => s.act(UiAction::Continue),
            _ => {}
        }
    }
    s.frames(5, false);
    s.frames(2, true);
    s.pace(1.0 / 20.0);
    s.act(UiAction::ExitToMenu);
    // Para soltar lo que ya no se usa hacen falta unos segundos.
    s.run(10.0);
}

/// Diez partidas seguidas de modos distintos. Con `LAPS=2`, el doble.
#[test]
#[ignore = "necesita una tarjeta gráfica o un controlador por software"]
fn perf_memory() {
    let mut s = Studio::new();
    s.act(UiAction::Goto(Screen::MainMenu));
    // Mientras se hacen las fotos de las tarjetas, y con todas ya hechas.
    for k in 0..10 {
        s.run(3.0);
        report(&mut s, &format!("arranque, {} s", (k + 1) * 3));
    }
    report(&mut s, "menú");
    let laps: usize = std::env::var("LAPS").ok().and_then(|l| l.parse().ok()).unwrap_or(1);
    for lap in 0..laps {
        for (mode, people, games) in [
            (Mode::ColorTrio, 8, 3), (Mode::Bingo, 8, 2), (Mode::Island, 8, 3), (Mode::WorldTour, 8, 2), (Mode::LuckyWheel, 8, 2),
            (Mode::Friendship, 2, 1), (Mode::BalanceBoat, 2, 3), (Mode::Pairs, 2, 1), (Mode::Island, 4, 3), (Mode::ColorTrio, 8, 3),
        ] {
            party(&mut s, mode, people, games);
            report(&mut s, &format!("vuelta {lap}, tras {mode:?} con {people}"));
        }
    }
}

/// Corre a tiempo real y apunta lo que tarda cada fotograma.
fn film(s: &mut Studio, w: &Work, what: &str, seconds: f32) {
    let start = Instant::now();
    let (mut logic, mut upload) = (vec![], vec![]);
    while start.elapsed().as_secs_f32() < seconds {
        let t = Instant::now();
        s.app.update();
        let now = w.0.lock().unwrap();
        logic.push(now.1);
        upload.push(now.3);
        drop(now);
        std::thread::sleep(Duration::from_secs_f32(1.0 / 60.0).saturating_sub(t.elapsed()));
    }
    let worst = |v: &[f32]| { let mut v = v.to_vec(); v.sort_by(|a, b| b.total_cmp(a)); v[..v.len().min(6)].iter().map(|m| format!("{m:.0}")).collect::<Vec<_>>().join(" ") };
    let over = |v: &[f32], ms: f32| v.iter().filter(|m| **m > ms).count();
    println!("{what}: {} fotogramas · juego: peores {} ms, {} de más de 16 y {} de más de 50 · preparar: peores {} ms, {} de más de 16",
        logic.len(), worst(&logic), over(&logic, 16.7), over(&logic, 50.0), worst(&upload), over(&upload, 16.7));
}

/// Los fotogramas del arranque, con las miniaturas a medio hacer.
#[test]
#[ignore = "necesita una tarjeta gráfica o un controlador por software"]
fn perf_boot() {
    let t = Instant::now();
    let (mut s, w) = clocks();
    println!("hasta el primer fotograma: {:.1} s", t.elapsed().as_secs_f32());
    s.app.insert_resource(TimeUpdateStrategy::Automatic);
    film(&mut s, &w, "portada", 6.0);
    s.app.world_mut().write_message(crate::ui::Activate(UiAction::Goto(Screen::MainMenu)));
    for k in 0..6 {
        film(&mut s, &w, &format!("menú, de {} a {} s", 6 + k * 10, 16 + k * 10), 10.0);
    }
    report(&mut s, "al acabar");
}

/// Lo que cuesta entrar en cada modo y en unos cuantos minijuegos, la primera vez y la segunda.
#[test]
#[ignore = "necesita una tarjeta gráfica o un controlador por software"]
fn perf_entry() {
    use MinigameId::*;
    let (mut s, w) = clocks();
    crate::booth::skip_cards(s.app.world_mut());
    s.act(UiAction::Goto(Screen::MainMenu));
    s.run(4.0);
    for turn in ["primera", "segunda"] {
        for mode in Mode::PARTY.into_iter().chain([Mode::Friendship, Mode::BalanceBoat, Mode::Pairs]) {
            s.act(UiAction::AcceptGame(Game::Mode(mode)));
            s.app.world_mut().resource_mut::<Seats>().0[1].keyboard = mode == Mode::Friendship;
            s.act(UiAction::SetPlayers(8));
            let lobby = wait(&mut s, &w);
            entry(&mut s, &w, &format!("{mode:?}, {turn}"), lobby);
        }
        for id in [Barrels, SeismicRing, PearlPlunder, TurfPaint, CakeRelay, SleepingGiant] {
            s.act(UiAction::AcceptGame(Game::Minigame(id)));
            s.act(UiAction::SetPlayers(8));
            let lobby = wait(&mut s, &w);
            entry(&mut s, &w, &format!("{id:?}, {turn}"), lobby);
        }
    }
}

/// Lo que se tarda, como poco, en elegir jugadores y darle a jugar: dos segundos de verdad.
/// Devuelve lo peor que se ha notado mientras tanto.
fn wait(s: &mut Studio, w: &Work) -> (f32, f32) {
    let mut worst = (0.0f32, 0.0f32);
    for _ in 0..40 {
        s.frames(1, false);
        let now = *w.0.lock().unwrap();
        worst = (worst.0.max(now.1), worst.1.max(now.3));
        std::thread::sleep(Duration::from_millis(50));
    }
    worst
}

fn entry(s: &mut Studio, w: &Work, what: &str, lobby: (f32, f32)) {
    let before = s.app.world().resource::<Compiled>().0.lock().unwrap().len();
    s.app.world_mut().write_message(crate::ui::Activate(UiAction::Start));
    let (mut logic, mut upload) = (0.0f32, 0.0f32);
    // Con las cámaras apagadas: dibujar por software ocupa todos los núcleos y tapa lo demás.
    for _ in 0..20 {
        s.frames(1, false);
        let now = w.0.lock().unwrap();
        (logic, upload) = (logic.max(now.1), upload.max(now.3));
    }
    println!("{what}: montarla, {logic:.0} ms; subirla, {upload:.0} ms; en la sala, {:.0} y {:.0} ms", lobby.0, lobby.1);
    s.frames(3, true);
    for p in &s.app.world().resource::<Compiled>().0.lock().unwrap()[before..] {
        println!("    compila {p}");
    }
    s.act(UiAction::ExitToMenu);
    s.run(0.5);
}

/// Lo que cuesta montar cada miniatura, de la más cara a la más barata.
#[test]
#[ignore = "solo mide"]
fn perf_cards() {
    use bevy::ecs::system::RunSystemOnce;
    use crate::kit::Kit;
    let mut app = App::new();
    app.add_plugins(DefaultPlugins.build().disable::<bevy::winit::WinitPlugin>().set(bevy::render::RenderPlugin {
        render_creation: bevy::render::settings::WgpuSettings { backends: None, ..default() }.into(),
        ..default()
    }));
    crate::build(&mut app, None);
    crate::booth::skip_cards(app.world_mut());
    app.finish();
    app.cleanup();
    (0..40).for_each(|_| app.update());
    let mut all = vec![];
    for card in Mode::all().map(Ok).chain(MinigameId::ALL.into_iter().map(Err)) {
        let t = Instant::now();
        app.world_mut().run_system_once(move |mut kit: Kit| {
            let mut kids = vec![];
            match card {
                Ok(m) => crate::booth::mode_diorama(&mut kit, m, &mut kids),
                Err(m) => crate::minigames::miniature(&mut kit, m, &mut kids),
            };
            kids.into_iter().for_each(|e| kit.commands.entity(e).despawn());
        }).unwrap();
        all.push((t.elapsed().as_secs_f32() * 1000.0, card.map_or_else(|m| format!("{m:?}"), |m| format!("{m:?}"))));
    }
    println!("en total, {:.0} ms", all.iter().map(|a| a.0).sum::<f32>());
    all.sort_by(|a, b| b.0.total_cmp(&a.0));
    println!("{}", all.iter().map(|a| format!("{} {:.0}", a.1, a.0)).collect::<Vec<_>>().join(" · "));
}
