//! Los otros modos de fiesta: Gira mundial, Trío de colores, La rueda de la suerte y El bingo.
//! Aquí vive lo que comparten: ir a un minijuego y volver con su resultado, los carteles, el
//! marcador, los objetos que vuelan de un sitio a otro y el final. Cada modo guarda su partida
//! en su propio recurso, así que al volver de un minijuego solo hay que montar otra vez la
//! escena.

pub mod balance_boat;
pub mod bingo;
pub mod color_trio;
pub mod friend_connection;
mod globe_atlas;
mod globe_life;
pub mod globe_map;
pub mod globe_sights;
pub mod globe_trot;
pub mod match_up;
pub mod spin_cast;
pub mod spin_off;
pub mod spin_stage;

use std::f32::consts::TAU;

use bevy::ecs::system::{ScheduleSystem, SystemParam};
use bevy::light::NotShadowCaster;
use bevy::prelude::*;
use rand::rngs::StdRng;
use rand::seq::SliceRandom;
use rand::{Rng, SeedableRng};

use crate::ask::{Ask, Question};
use crate::audio::{Sfx, sfx};
use crate::avatar::{Anim, AvatarAnim, AvatarSpec, spec};
use crate::booth::Photos;
use crate::catalog::{Filter, Mode};
use crate::geo::*;
use crate::input::{DIGITS, Press};
use crate::kit::Kit;
use crate::minigames::decor::light_material;
use crate::minigames::{Coop, MinigameId, Outcome, Run, accent};
use crate::music::Tune;
use crate::network::{Buzz, Cell, Haptic};
use crate::state::*;
use crate::textures::Tex;
use crate::ui::nav::Spring;
use crate::ui::scenery::{CameraRig, SceneRoot};
use crate::ui::widgets::*;
use crate::ui::world::{WorldLabel, tag};
use crate::ui::{Keyed, Tally, UiFlow, canvas, swap};

/// Partida en curso de cualquiera de estos modos.
#[derive(Resource)]
pub struct Party {
    pub mode: Mode,
    /// Aún no ha empezado: el modo reparte al montar su escena.
    pub fresh: bool,
    /// El azar del reparto (`Lobby::luck`).
    luck: u64,
    pub tune: Tune,
    recent: Vec<MinigameId>,
    back: Option<Vec<Outcome>>,
    coop: Option<Coop>,
    notice: Option<(Notice, f32)>,
    pub finale: Option<Finale>,
    /// Música de la ceremonia, si el modo tiene la suya.
    pub finale_tune: Option<Tune>,
}

impl Default for Party {
    fn default() -> Self {
        Self::new(Mode::Bingo, 0)
    }
}

/// Cartel grande de lo que acaba de pasar.
#[derive(Clone, Debug, PartialEq)]
pub struct Notice {
    pub who: Option<usize>,
    pub title: String,
    pub text: String,
    pub color: Color,
}

/// Cómo ha acabado todo, para la ceremonia.
#[derive(Clone, Debug, Default)]
pub struct Finale {
    /// Puesto de cada jugador, desde 1. Los empates lo comparten.
    pub places: Vec<usize>,
    pub details: Vec<String>,
}

impl Finale {
    /// Del primero al último.
    pub fn order(&self) -> Vec<usize> {
        let mut v: Vec<usize> = (0..self.places.len()).collect();
        v.sort_by_key(|i| self.places[*i]);
        v
    }

    pub fn winners(&self) -> usize {
        self.places.iter().filter(|p| **p == 1).count()
    }
}

impl Party {
    pub fn new(mode: Mode, luck: u64) -> Self {
        let tune = match mode {
            Mode::WorldTour => Tune::WorldTour,
            Mode::ColorTrio => Tune::ColorTrio,
            Mode::LuckyWheel => Tune::LuckyWheel,
            Mode::Friendship => Tune::Friendship,
            Mode::BalanceBoat => Tune::Boat(0),
            Mode::Pairs => Tune::Pairs,
            _ => Tune::Bingo,
        };
        Self { mode, fresh: true, luck, tune, recent: vec![], back: None, coop: None, notice: None, finale: None, finale_tune: (mode == Mode::LuckyWheel).then_some(Tune::WheelResults) }
    }

    /// Con qué se reparte al empezar: igual en el ensayo que de verdad.
    pub fn dice(&self) -> StdRng {
        StdRng::seed_from_u64(self.luck)
    }

    /// El minijuego que se acaba de jugar deja aquí su resultado.
    pub fn minigame_done(&mut self, outcomes: &[Outcome], coop: Option<Coop>) {
        self.coop = coop;
        self.back = Some(outcomes.to_vec());
    }

    /// Unos cuantos minijuegos distintos entre los que elegir, sin repetir los recientes.
    fn offer(&mut self, family: Filter, k: usize) -> Vec<MinigameId> {
        let mut rng = rand::rng();
        let mut all: Vec<MinigameId> = family.games().collect();
        all.shuffle(&mut rng);
        let keep = (all.len() / 2).min(13);
        let from = self.recent.len().saturating_sub(keep);
        // Los recientes, al final: solo salen si no queda otra cosa.
        all.sort_by_key(|id| self.recent[from..].contains(id));
        all.truncate(k);
        all
    }
}

/// Todo lo que un modo necesita para avanzar.
#[derive(SystemParam)]
pub struct Stage<'w, 's> {
    pub kit: Kit<'w, 's>,
    pub time: Res<'w, Time>,
    pub session: Res<'w, Session>,
    pub seats: Res<'w, Seats>,
    pub lobby: Res<'w, Lobby>,
    pub party: ResMut<'w, Party>,
    pub question: ResMut<'w, Question>,
    pub rig: ResMut<'w, CameraRig>,
    run: ResMut<'w, Run>,
    next: ResMut<'w, NextState<Screen>>,
    keys: Res<'w, ButtonInput<KeyCode>>,
    presses: MessageReader<'w, 's, Press>,
}

impl Stage<'_, '_> {
    pub fn n(&self) -> usize {
        self.session.len()
    }

    pub fn name(&self, i: usize) -> String {
        self.session.name(i).to_string()
    }

    /// ¿Lo lleva la CPU?
    pub fn bot(&self, i: usize) -> bool {
        self.session.automatic(&self.seats, i)
    }

    /// Quién ha pulsado su botón desde el último fotograma.
    pub fn presses(&mut self) -> Vec<usize> {
        self.presses.read().map(|p| p.0).collect()
    }

    /// Número pulsado en el teclado del PC, desde 0.
    pub fn digit(&self) -> Option<usize> {
        (0..9).find(|d| DIGITS[*d].iter().any(|k| self.keys.just_pressed(*k)))
    }

    pub fn say(&mut self, who: Option<usize>, title: impl Into<String>, text: impl Into<String>, color: Color, seconds: f32) {
        self.party.notice = Some((Notice { who, title: title.into(), text: text.into(), color }, seconds));
    }

    pub fn hush(&mut self) {
        self.party.notice = None;
    }

    pub fn ask(&mut self, ask: Ask) {
        self.party.notice = None;
        self.question.put(ask);
    }

    pub fn answer(&mut self) -> Option<usize> {
        self.question.answer()
    }

    pub fn sound(&mut self, s: Sfx) {
        sfx(&mut self.kit.commands, s);
    }

    pub fn buzz(&mut self, i: usize, h: Haptic) {
        self.kit.commands.write_message(Buzz(i, h));
    }

    /// Pregunta a alguien a qué se juega. La respuesta es la posición en la lista devuelta.
    pub fn ask_minigame(&mut self, who: usize, why: &str) -> Vec<MinigameId> {
        let list = self.party.offer(Filter::Everyone, 6);
        let cells = list.iter().map(|m| Cell::new(m.info().title).color(hex(0x3a57c4))).collect();
        self.ask(Ask::new(who, "Elige minijuego", why, cells, rand::random_range(0..6)));
        list
    }

    /// Un minijuego al azar de esa clase.
    pub fn any(&mut self, family: Filter) -> MinigameId {
        self.party.offer(family, 1)[0]
    }

    /// Se va a jugar; al acabar se vuelve a este modo y `back` da el resultado.
    pub fn launch(&mut self, id: MinigameId, roles: Option<(usize, usize)>) {
        self.party.recent.push(id);
        self.party.notice = None;
        self.party.back = None;
        *self.run = match roles {
            Some(r) => Run::challenge(id, r),
            None => Run::new(id, true),
        };
        self.next.set(Screen::Minigame);
    }

    /// Resultado del minijuego, una sola vez.
    pub fn back(&mut self) -> Option<Vec<Outcome>> {
        self.party.back.take()
    }

    /// Rango del último cooperativo, también una sola vez.
    pub fn back_coop(&mut self) -> Option<Coop> {
        self.party.back.take()?;
        self.party.coop.take()
    }

    /// Monta otra vez la escena de este modo.
    pub fn restage(&mut self) {
        self.next.set(Screen::Party);
    }

    pub fn finish(&mut self, finale: Finale) {
        self.party.finale = Some(finale);
        self.next.set(Screen::Ceremony);
    }

    /// Raíz de la escena: se borra entera al salir.
    pub fn root(&mut self) -> Entity {
        let e = self.kit.root(Transform::IDENTITY);
        self.kit.commands.entity(e).insert((SceneRoot, DespawnOnExit(Screen::Party)));
        e
    }

    /// Avatar de un jugador, colgado de la escena.
    pub fn player(&mut self, root: Entity, i: usize, at: Transform, anim: Anim) -> Entity {
        let spec = self.session.players[i].spec.clone();
        let e = self.kit.avatar_playing(&spec, at, anim, i as f32 * 0.7);
        self.kit.commands.entity(e).insert(crate::minigames::Actor(i));
        self.kit.adopt(root, &[e]);
        e
    }
}

/// Rótulo flotante, que se va con la escena.
pub fn sign(kit: &mut Kit, at: WorldLabel, text: &str, size: f32, fill: Color, outline: Color) -> Entity {
    let e = tag(&mut kit.commands, at, text, size, fill, outline);
    kit.commands.entity(e).insert((SceneRoot, DespawnOnExit(Screen::Party)));
    e
}

// ---------------------------------------------------------------- Vuelos

/// Lleva algo de un sitio a otro con un arco. Con `t` negativo, espera antes de salir.
#[derive(Component)]
pub struct Fly {
    from: Transform,
    to: Transform,
    t: f32,
    dur: f32,
    arc: f32,
    gone: bool,
}

impl Fly {
    pub fn new(from: Transform, to: Transform, dur: f32, arc: f32) -> Self {
        Self { from, to, t: 0.0, dur, arc, gone: false }
    }

    pub fn after(mut self, wait: f32) -> Self {
        self.t = -wait;
        self
    }

    /// Desaparece al llegar.
    pub fn vanish(mut self) -> Self {
        self.gone = true;
        self
    }
}

fn fly(mut commands: Commands, time: Res<Time>, mut q: Query<(Entity, &mut Fly, &mut Transform, Option<&mut AvatarAnim>)>) {
    for (e, mut f, mut t, anim) in &mut q {
        f.t += time.delta_secs();
        let k = (f.t / f.dur).clamp(0.0, 1.0);
        let s = k * k * (3.0 - 2.0 * k);
        t.translation = f.from.translation.lerp(f.to.translation, s) + Vec3::Y * f.arc * 4.0 * k * (1.0 - k);
        t.rotation = f.from.rotation.slerp(f.to.rotation, s);
        t.scale = f.from.scale.lerp(f.to.scale, s);
        if let Some(mut a) = anim
            && f.arc > 0.0
        {
            a.play(if k > 0.0 && k < 1.0 { Anim::Jump } else { Anim::Idle });
        }
        if k >= 1.0 {
            if f.gone {
                commands.entity(e).despawn();
            } else {
                commands.entity(e).remove::<Fly>();
            }
        }
    }
}

// ---------------------------------------------------------------- Carteles y marcador

#[derive(Component)]
struct NoticeHud;
/// Marcador del modo.
#[derive(Component)]
pub struct PartyHud;

fn notice(mut commands: Commands, time: Res<Time>, mut party: ResMut<Party>, question: Res<Question>, session: Res<Session>, mut photos: Photos, old: Query<Entity, With<NoticeHud>>, mut last: Local<Option<Notice>>) {
    if let Some((_, t)) = &mut party.bypass_change_detection().notice {
        *t -= time.delta_secs();
        if *t <= 0.0 {
            party.notice = None;
        }
    }
    let now = party.notice.as_ref().map(|n| n.0.clone()).filter(|_| !question.open());
    if *last == now && old.is_empty() == now.is_none() {
        return;
    }
    // Si solo cambia el texto, el cartel se queda donde está; uno distinto entra con su salto.
    let same = matches!((&*last, &now), (Some(a), Some(b)) if a.title == b.title && a.who == b.who);
    *last = now.clone();
    let Some(x) = now else {
        old.iter().for_each(|e| commands.entity(e).despawn());
        return;
    };
    let face = x.who.map(|i| (i, photos.portrait(&session.players[i].spec)));
    if party.mode == Mode::Bingo {
        let e = bingo::ribbon(&mut commands, &x, face, !same);
        commands.entity(e).insert((NoticeHud, DespawnOnExit(Screen::Party)));
        return;
    }
    let e = canvas(&mut commands, 13, |p| {
        p.spawn((
            Node { border: UiRect::left(px(8.0)), border_radius: BorderRadius::all(px(24.0)), ..at(236.0, 14.0, 740.0, 132.0) },
            BackgroundColor(alpha(Color::WHITE, 0.96)),
            BorderColor::all(x.color),
            soft_shadow(0.45),
            Spring::from(0.5),
        ))
        .with_children(|p| {
            let left = if let Some((i, face)) = face {
                p.spawn(centered(at(12.0, 12.0, 104.0, 104.0))).with_children(|p| portrait(p, 96.0, PLAYER_COLORS[i], face));
                130.0
            } else {
                28.0
            };
            p.spawn(Node { align_items: AlignItems::Center, ..at(left, 6.0, 724.0 - left, 58.0) }).with_children(|p| {
                stroked(p, &x.title, Stroke::title((1060.0 / x.title.chars().count().max(24) as f32).min(42.0), darken(x.color, 0.18)));
            });
            p.spawn(Node { align_items: AlignItems::Center, ..at(left + 2.0, 62.0, 716.0 - left, 60.0) }).with_children(|p| {
                let size = if x.text.chars().count() > 56 { 21.0 } else { 25.0 };
                p.spawn((Text::new(x.text.clone()), font(size), TextColor(INK), Node { max_width: px(712.0 - left), ..default() }));
            });
        });
    });
    commands.entity(e).insert((NoticeHud, DespawnOnExit(Screen::Party)));
    swap(&mut commands, old.iter(), e, same);
}

impl Party {
    /// Lo que dice el cartel, para los móviles.
    pub fn line(&self) -> Option<String> {
        self.notice.as_ref().map(|(n, _)| if n.text.is_empty() {
            n.title.clone()
        } else if MODES.contains(&n.title.as_str()) {
            // El nombre del modo ya es el título del móvil.
            n.text.clone()
        } else { format!("{}: {}", n.title, n.text) })
    }
}

const MODES: [&str; 7] = ["Gira mundial", "Trío de colores", "La rueda de la suerte", "El bingo", "Test de la amistad", "Barco balancín", "Emparejados"];

/// Una línea del marcador: quién, su cifra grande y un dato pequeño.
pub struct Line {
    pub who: usize,
    pub main: String,
    pub sub: String,
}

/// Panel lateral con todos los jugadores, del primero al último.
pub fn scores(p: &mut Ui, session: &Session, photos: &mut Photos, lines: &[Line], active: Option<usize>) {
    const ROW: f32 = 50.0;
    p.spawn((Node { border_radius: BorderRadius::all(px(20.0)), ..at(994.0, 74.0, 272.0, ROW * lines.len() as f32 + 12.0) }, dark_glass(0.62))).with_children(|p| {
        for (k, l) in lines.iter().enumerate() {
            let (c, on) = (PLAYER_COLORS[l.who], active == Some(l.who));
            let face = photos.portrait(&session.players[l.who].spec);
            p.spawn((
                // La fila es de su jugador: si adelanta a otro, se desliza hasta su nuevo puesto.
                Keyed("fila", l.who),
                Node { border: UiRect::left(px(6.0)), border_radius: BorderRadius::all(px(14.0)), align_items: AlignItems::Center, column_gap: px(7.0), padding: UiRect::horizontal(px(6.0)), ..at(6.0, 8.0 + ROW * k as f32, 260.0, ROW - 4.0) },
                BackgroundColor(alpha(Color::WHITE, if on { 0.97 } else { 0.1 })),
                BorderColor::all(c),
            ))
            .with_children(|p| {
                portrait(p, 36.0, c, face);
                let name = session.name(l.who);
                p.spawn(Node { flex_grow: 1.0, flex_basis: px(0.0), min_width: px(0.0), flex_direction: FlexDirection::Column, overflow: Overflow::clip(), ..default() }).with_children(|p| {
                    let size = (132.0 / name.chars().count().max(7) as f32).clamp(12.0, 19.0);
                    p.spawn((Text::new(name), bold(size), TextColor(if on { darken(c, 0.2) } else { Color::WHITE }), TextLayout::new_with_no_wrap()));
                    if !l.sub.is_empty() {
                        p.spawn((Text::new(l.sub.clone()), font(14.5), TextColor(if on { GREY } else { hex(0xc3cbe8) }), TextLayout::new_with_no_wrap()));
                    }
                });
                figure(p, l.main.clone(), 22.0, if on { INK } else { hex(0xffe08a) });
            });
        }
    });
}

/// Rótulo de la esquina: «Ronda 3 de 10».
pub fn corner(p: &mut Ui, text: impl Into<String>) {
    let text = text.into();
    let w = 34.0 + text.lines().map(|l| l.chars().count()).max().unwrap_or(0) as f32 * 12.6;
    let h = 20.0 + 28.0 * text.lines().count() as f32;
    p.spawn((Keyed("esquina", 0), Tally(text.clone()), Node { border: UiRect::all(px(RIM)), border_radius: BorderRadius::all(px(16.0)), ..centered(at(20.0, 16.0, w, h)) }, dark_glass(0.74)))
        .with_children(|p| label(p, text, 23.0, Color::WHITE));
}

/// Aviso de abajo: «¡Pulsa tu botón para girar la rueda!».
pub fn hint(p: &mut Ui, text: &str) {
    p.spawn((Keyed("aviso", 0), Node { border_radius: BorderRadius::MAX, ..centered(at(370.0, 648.0, 540.0, 50.0)) }, dark_glass(0.8), Spring::pop(0.0)))
        .with_children(|p| label(p, text, 24.0, Color::WHITE));
}

/// Pone el marcador al día solo si ha cambiado algo de lo que enseña, y sin borrarlo: se retoca
/// en su sitio, así que lo que no cambia ni se inmuta. Lo que lleva `Keyed` o `figure` sabe
/// además deslizarse a otro puesto o dar un bote con su dato nuevo.
pub fn redraw(commands: &mut Commands, last: &mut String, key: String, old: &Query<Entity, With<PartyHud>>, body: impl FnOnce(&mut Ui)) {
    if *last == key && !old.is_empty() {
        return;
    }
    *last = key;
    let e = canvas(commands, 8, body);
    commands.entity(e).insert((PartyHud, DespawnOnExit(Screen::Party)));
    swap(commands, old.iter(), e, true);
}

// ---------------------------------------------------------------- Personajes

const NAMES: [(&str, u8); 48] = [
    ("Álex", 0), ("Bruno", 0), ("Carla", 1), ("Dani", 0), ("Elsa", 1), ("Fito", 0), ("Gala", 1), ("Hugo", 0), ("Irene", 1), ("Jaime", 0),
    ("Kira", 1), ("Lola", 1), ("Mateo", 0), ("Nerea", 1), ("Óscar", 0), ("Paula", 1), ("Quique", 0), ("Rocío", 1), ("Saúl", 0), ("Triana", 1),
    ("Unai", 0), ("Vera", 1), ("Xavi", 0), ("Yago", 0), ("Zoe", 1), ("Adela", 1), ("Berto", 0), ("Celia", 1), ("Diego", 0), ("Emma", 1),
    ("Félix", 0), ("Greta", 1), ("Íker", 0), ("Julia", 1), ("Koldo", 0), ("Lidia", 1), ("Manu", 0), ("Nico", 0), ("Olga", 1), ("Pepa", 1),
    ("Rubén", 0), ("Sara", 1), ("Tomás", 0), ("Úrsula", 1), ("Víctor", 0), ("Wanda", 1), ("Yolanda", 1), ("Gonzalo", 0),
];

/// `n` personajes de cara y nombre distintos. Los primeros son los que se le den: los de la
/// mesa, por ejemplo.
pub fn crowd(first: &[AvatarSpec], n: usize, rng: &mut impl Rng) -> Vec<AvatarSpec> {
    let mut all: Vec<AvatarSpec> = Vec::with_capacity(n);
    let fits = |all: &[AvatarSpec], a: &AvatarSpec| {
        // La ropa y la altura no cuentan: en un retrato no se distinguen.
        let face = |s: &AvatarSpec| AvatarSpec { outfit: 0, cut: 0, height: 0, ..s.clone() }.look_key();
        all.iter().all(|b| b.name != a.name && face(b) != face(a))
    };
    for a in first.iter().cloned().chain(spec::presets()) {
        if all.len() < n && fits(&all, &a) {
            all.push(a);
        }
    }
    let mut names = NAMES.to_vec();
    names.shuffle(rng);
    while all.len() < n {
        let Some((name, body)) = names.pop() else { break };
        let a = AvatarSpec { name: name.into(), body, id: format!("x-{}", all.len()), height: rng.random_range(1..4), ..AvatarSpec::random_as(rng, body) };
        if fits(&all, &a) {
            all.push(a);
        }
    }
    all
}

/// Color de los carteles de un jugador.
pub fn tint(i: usize) -> Color {
    accent(i)
}

/// «1 moneda», «3 monedas».
pub fn plural(n: usize, one: &str) -> String {
    format!("{n} {one}{}", if n == 1 { "" } else { "s" })
}

/// Puestos con puntuación en la que más es mejor.
pub fn places_by<T: Ord>(scores: &[T]) -> Vec<usize> {
    scores.iter().map(|s| 1 + scores.iter().filter(|o| *o > s).count()).collect()
}

// ---------------------------------------------------------------- Montaje

#[derive(SystemSet, Clone, Debug, PartialEq, Eq, Hash)]
pub enum PartySet {
    Setup,
    Play,
    Show,
}

/// Registra un modo: montar su escena, avanzar la partida y enseñarla.
pub fn install<A: 'static, B, C>(app: &mut App, mode: Mode, setup: impl IntoSystem<(), (), A> + Clone + Send + Sync + 'static, play: impl IntoScheduleConfigs<ScheduleSystem, B>, show: impl IntoScheduleConfigs<ScheduleSystem, C>) {
    let on = move |p: Res<Party>| p.mode == mode;
    crate::rehearsal::learn(app, Game::Mode(mode), setup.clone());
    app.add_systems(OnEnter(Screen::Party), setup.in_set(PartySet::Setup).run_if(on))
        .add_systems(Update, play.in_set(PartySet::Play).run_if(on))
        .add_systems(Update, show.in_set(PartySet::Show).run_if(on));
}

fn enter(mut commands: Commands, old: Query<Entity, With<SceneRoot>>, mut question: ResMut<Question>, mut party: ResMut<Party>) {
    old.iter().for_each(|e| commands.entity(e).despawn());
    question.0 = None;
    party.notice = None;
}

pub fn plugin(app: &mut App) {
    app.init_resource::<Party>()
        .configure_sets(OnEnter(Screen::Party), PartySet::Setup.after(enter))
        .configure_sets(Update, PartySet::Play.run_if(crate::transition::settled))
        .configure_sets(Update, (PartySet::Play, PartySet::Show).chain().after(UiFlow).run_if(in_state(Screen::Party)))
        .add_systems(OnEnter(Screen::Party), enter)
        .add_systems(Update, (fly, notice.after(PartySet::Show).run_if(in_state(Screen::Party))));
    bingo::plugin(app);
    color_trio::plugin(app);
    spin_off::plugin(app);
    globe_trot::plugin(app);
    friend_connection::plugin(app);
    balance_boat::plugin(app);
    match_up::plugin(app);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crowd_has_no_twins() {
        let mut rng = rand::rng();
        let mine = spec::presets()[2..5].to_vec();
        let all = crowd(&mine, 36, &mut rng);
        assert_eq!(all.len(), 36);
        assert_eq!(all[0], mine[0]);
        let mut names: Vec<_> = all.iter().map(|a| a.name.clone()).collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), 36);
    }

    #[test]
    fn offered_minigames_are_different_and_avoid_the_recent_ones() {
        let mut p = Party::new(Mode::Bingo, 0);
        for _ in 0..60 {
            let list = p.offer(Filter::Everyone, 6);
            let mut unique = list.clone();
            unique.dedup();
            assert_eq!((list.len(), unique.len()), (6, 6));
            assert!(list.iter().all(|m| !p.recent[p.recent.len().saturating_sub(13)..].contains(m)));
            p.recent.push(list[0]);
        }
        assert_eq!(p.offer(Filter::OneVsAll, 1).len(), 1);
    }
}
