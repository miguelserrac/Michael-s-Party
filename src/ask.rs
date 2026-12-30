//! Preguntas a un jugador en mitad de la partida: el río de la isla, las cartas de Gira
//! mundial, qué personaje llevarse en Trío de colores… Se contesta tocando una celda en el
//! móvil o desde el PC, y nunca se espera para siempre: la CPU decide pronto y a quien no
//! contesta se le acaba el tiempo.

use bevy::prelude::*;

use crate::audio::{Sfx, sfx};
use crate::booth::Photos;
use crate::geo::*;
use crate::input::{DIGITS, KEYS, Nav, Pick, Press};
use crate::minigames::accent;
use crate::network::{Buzz, Cell, Haptic, PhoneView, PhoneViews, Section};
use crate::state::*;
use crate::ui::{canvas, swap};
use crate::ui::nav::Spring;
use crate::ui::widgets::*;

/// Lo que se lo piensa la CPU.
const BOT: f32 = 1.5;
/// Sin móvil y con una sola tecla, la opción marcada vale al dejarla quieta este tiempo.
const SETTLE: f32 = 2.2;
/// Tiempo máximo para contestar.
pub const LIMIT: f32 = 25.0;

pub struct Ask {
    pub who: usize,
    pub title: String,
    pub text: String,
    /// La respuesta es la posición en esta lista.
    pub cells: Vec<Cell>,
    /// Aspecto de las celdas en el móvil y cuántas por fila.
    pub look: &'static str,
    pub cols: usize,
    /// Datos del jugador que conviene tener a la vista al decidir.
    pub stats: Vec<String>,
    pub extra: Vec<Section>,
    /// Lo que contesta la CPU, y también quien agota su tiempo.
    pub bot: usize,
    pub limit: f32,
    t: f32,
    cursor: usize,
    /// Segundos desde la última vez que se movió la marca con las teclas.
    moved: Option<f32>,
    answer: Option<usize>,
}

impl Ask {
    pub fn new(who: usize, title: impl Into<String>, text: impl Into<String>, cells: Vec<Cell>, bot: usize) -> Self {
        let cells: Vec<Cell> = cells.into_iter().enumerate().map(|(i, c)| c.key(i)).collect();
        debug_assert!(cells.iter().any(|c| !c.off), "una pregunta sin respuestas posibles");
        let free = |i: usize| cells.get(i).is_some_and(|c| !c.off);
        let bot = if free(bot) { bot } else { (0..cells.len()).find(|i| free(*i)).unwrap_or(0) };
        let cursor = (0..cells.len()).find(|i| free(*i)).unwrap_or(0);
        let cols = if cells.len() <= 3 { cells.len() } else { 3 };
        Self { who, title: title.into(), text: text.into(), cells, look: "cartas", cols, stats: vec![], extra: vec![], bot, limit: LIMIT, t: 0.0, cursor, moved: None, answer: None }
    }

    pub fn look(mut self, look: &'static str, cols: usize) -> Self {
        (self.look, self.cols) = (look, cols);
        self
    }

    pub fn stats(mut self, stats: Vec<String>) -> Self {
        self.stats = stats;
        self
    }

    pub fn extra(mut self, extra: Vec<Section>) -> Self {
        self.extra = extra;
        self
    }

    /// Mueve la marca a la siguiente opción libre.
    fn step(&mut self, by: isize) {
        let n = self.cells.len() as isize;
        let mut c = self.cursor as isize;
        for _ in 0..n {
            c = (c + by).rem_euclid(n);
            if !self.cells[c as usize].off {
                break;
            }
        }
        self.cursor = c as usize;
        self.moved = Some(0.0);
    }

    fn choose(&mut self, i: usize) {
        if self.cells.get(i).is_some_and(|c| !c.off) {
            self.answer = Some(i);
        }
    }

    /// Avanza un instante. `auto`: contesta la CPU.
    fn tick(&mut self, dt: f32, auto: bool, input: &[Input]) {
        self.t += dt;
        if self.answer.is_some() {
            return;
        }
        if auto {
            if self.t >= BOT {
                self.answer = Some(self.bot);
            }
            return;
        }
        for i in input {
            match *i {
                Input::Step(by) => self.step(by),
                Input::Take(k) => self.choose(k),
                Input::Confirm => self.choose(self.cursor),
            }
        }
        if let Some(t) = &mut self.moved {
            *t += dt;
            if *t >= SETTLE {
                self.choose(self.cursor);
            }
        }
        if self.t >= self.limit && self.answer.is_none() {
            self.answer = Some(self.bot);
        }
    }

    /// Se ha acabado el tiempo sin que nadie diera señales.
    fn timed_out(&self) -> bool {
        self.t >= self.limit
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Input {
    Step(isize),
    Take(usize),
    Confirm,
}

/// La pregunta en curso, si la hay. Quien la hace recoge la respuesta con `answer`.
#[derive(Resource, Default)]
pub struct Question(pub Option<Ask>);

impl Question {
    pub fn put(&mut self, ask: Ask) {
        self.0 = Some(ask);
    }

    /// La respuesta, una sola vez: con ella la pregunta se retira.
    pub fn answer(&mut self) -> Option<usize> {
        let a = self.0.as_ref()?.answer?;
        self.0 = None;
        Some(a)
    }

    pub fn open(&self) -> bool {
        self.0.is_some()
    }
}

/// Opción del panel de la tele, para el ratón.
#[derive(Component)]
pub struct AskOption(usize);

#[derive(Component)]
struct AskPanel;

pub fn plugin(app: &mut App) {
    app.init_resource::<Question>()
        .add_systems(Update, listen.before(crate::ui::UiFlow))
        .add_systems(Update, panel)
        // Después de que el modo haya escrito las vistas de todos.
        .add_systems(PostUpdate, phone.before(crate::network::SendViews));
}

fn listen(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    screen: Res<State<Screen>>,
    session: Res<Session>,
    modal: Res<Modal>,
    mut seats: ResMut<Seats>,
    mut q: ResMut<Question>,
    mut picks: MessageReader<Pick>,
    mut presses: MessageReader<Press>,
    mut navs: MessageReader<Nav>,
    options: Query<(&AskOption, &Interaction), Changed<Interaction>>,
    mut commands: Commands,
) {
    let picks: Vec<Pick> = picks.read().copied().collect();
    let presses: Vec<usize> = presses.read().map(|p| p.0).collect();
    let navs: Vec<Nav> = navs.read().copied().collect();
    if !matches!(screen.get(), Screen::Board | Screen::Party) || modal.is_some() {
        if !screen.get().in_game() && q.0.is_some() {
            q.0 = None;
        }
        return;
    }
    let Some(ask) = &mut q.bypass_change_detection().0 else { return };
    let who = ask.who;
    let phone = seats.0[who].online();
    let mut input: Vec<Input> = picks.iter().filter(|p| p.0 == who).map(|p| Input::Take(p.1 as usize)).collect();
    input.extend(options.iter().filter(|(_, i)| **i == Interaction::Pressed).map(|(o, _)| Input::Take(o.0)));
    if who == 0 {
        for n in &navs {
            input.push(match n {
                Nav::Left => Input::Step(-1),
                Nav::Right => Input::Step(1),
                Nav::Up => Input::Step(-(ask.cols as isize)),
                Nav::Down => Input::Step(ask.cols as isize),
                Nav::Ok => Input::Confirm,
                Nav::Back => continue,
            });
        }
        input.extend((0..9).filter(|d| DIGITS[*d].iter().any(|k| keys.just_pressed(*k))).map(Input::Take));
        if keys.just_pressed(KeyCode::Space) {
            input.push(Input::Confirm);
        }
    } else if !phone && presses.contains(&who) {
        input.push(Input::Step(1));
    }
    if !input.is_empty() && !phone {
        seats.0[who].keyboard = true;
    }
    let cursor = ask.cursor;
    if ask.t == 0.0 && !session.automatic(&seats, who) {
        commands.write_message(Buzz(who, Haptic::Turn));
    }
    // Lo que se pulsó antes de que se viera la pregunta no cuenta.
    let input = if ask.t < 0.3 { &[][..] } else { &input };
    ask.tick(time.delta_secs().max(1e-6), session.automatic(&seats, who), input);
    if ask.answer.is_some() {
        sfx(&mut commands, Sfx::Pop);
        if ask.timed_out() && !phone {
            // Quien no contesta deja su sitio a la CPU hasta que vuelva a pulsar.
            seats.0[who].keyboard = false;
        }
    }
    if ask.cursor != cursor {
        q.set_changed();
    }
}

fn phone(q: Res<Question>, seats: Res<Seats>, modal: Res<Modal>, mut views: ResMut<PhoneViews>) {
    let Some(a) = q.0.as_ref().filter(|a| a.answer.is_none() && modal.is_none() && seats.0[a.who].online()) else { return };
    let mut sections = vec![Section::new(a.look, "", a.cols, a.cells.clone())];
    sections.extend(a.extra.iter().cloned());
    views.0[a.who] = Some(PhoneView::Party { title: a.title.clone(), text: a.text.clone(), stats: a.stats.clone(), sections, action: None });
}

/// Panel de la tele: todos ven qué se está decidiendo.
fn panel(mut commands: Commands, q: Res<Question>, seats: Res<Seats>, session: Res<Session>, mut photos: Photos, old: Query<Entity, With<AskPanel>>, mut shown: Local<Option<(usize, String, usize)>>) {
    let now = q.0.as_ref().filter(|a| a.answer.is_none()).map(|a| (a.who, format!("{}{}", a.title, a.text), a.cursor));
    if *shown == now && old.is_empty() == now.is_none() {
        return;
    }
    let same = matches!((&*shown, &now), (Some(a), Some(b)) if (a.0, &a.1) == (b.0, &b.1));
    *shown = now;
    let Some(a) = q.0.as_ref().filter(|a| a.answer.is_none()) else {
        old.iter().for_each(|e| commands.entity(e).despawn());
        return;
    };
    let n = a.cells.len();
    let phone = seats.0[a.who].online();
    let auto = session.automatic(&seats, a.who);
    let faces = a.cells.iter().any(|c| c.face.is_some());
    // Hasta siete, en una sola fila: con dos, el panel se come más mesa.
    let per_row = if faces { n.min(9) } else if n > 7 { n.div_ceil(2).min(7) } else { n };
    let rows = n.div_ceil(per_row.max(1));
    let gap = 10.0;
    let w = ((1180.0 - gap * (per_row as f32 - 1.0)) / per_row as f32).min(if faces { 118.0 } else { 236.0 });
    let h = if faces { 126.0 } else if rows > 1 { 70.0 } else { 92.0 };
    let wide = (w * per_row as f32 + gap * (per_row as f32 - 1.0) + 40.0).max(640.0);
    let tall = 74.0 + rows as f32 * (h + gap) + 34.0;
    let color = accent(a.who);
    let face = photos.portrait(&session.players[a.who].spec);
    let help = if auto {
        format!("{} se lo está pensando…", session.name(a.who))
    } else if phone {
        "Elige en tu móvil".into()
    } else if a.who == 0 {
        "Flechas e Intro, un número o el ratón".into()
    } else {
        format!("Tu tecla ({}) cambia de opción; déjala quieta para elegir", KEYS[a.who].1)
    };
    // Un cartón se enseña como lo que es, en el hueco que dejan los de los demás.
    if a.look.starts_with("carton") {
        let pick = (!auto && !phone).then_some(a.cursor);
        let e = canvas(&mut commands, 13, |p| ticket(p, a, face, &help, pick, !same, &mut photos));
        commands.entity(e).insert(AskPanel);
        return;
    }
    let e = canvas(&mut commands, 13, |p| {
        p.spawn((
            Node { border: UiRect::all(px(RIM)), border_radius: BorderRadius::all(px(22.0)), ..at((1280.0 - wide) / 2.0, 704.0 - tall, wide, tall) },
            dark_glass(0.86),
            Spring::from(0.7),
        ))
        .with_children(|p| {
            p.spawn(Node { align_items: AlignItems::Center, column_gap: px(12.0), ..at(18.0, 8.0, wide - 36.0, 60.0) }).with_children(|p| {
                portrait(p, 46.0, PLAYER_COLORS[a.who], face);
                p.spawn((Text::new(a.title.clone()), bold(28.0), TextColor(lighten(color, 0.45)), TextLayout::new_with_no_wrap(), Node { flex_shrink: 0.0, ..default() }));
                p.spawn((Text::new(a.text.clone()), font(20.0), TextColor(alpha(Color::WHITE, 0.86)), Node { flex_shrink: 1.0, ..default() }));
            });
            for (i, c) in a.cells.iter().enumerate() {
                let (row, col) = (i / per_row, i % per_row);
                let count = if row == rows - 1 { n - row * per_row } else { per_row };
                let left = (wide - (count as f32 * (w + gap) - gap)) / 2.0;
                let marked = i == a.cursor && !auto && !phone;
                let tint = c.color.as_deref().and_then(|s| Srgba::hex(s).ok()).map_or(hex(0x2c3560), Color::from);
                let ink = on(tint);
                p.spawn((
                    AskOption(i),
                    Interaction::None,
                    Node {
                        flex_direction: FlexDirection::Column,
                        row_gap: px(1.0),
                        border: UiRect::all(px(if marked { 4.0 } else { RIM })),
                        border_radius: BorderRadius::all(px(14.0)),
                        padding: UiRect::axes(px(6.0), px(4.0)),
                        ..centered(at(left + col as f32 * (w + gap), 74.0 + row as f32 * (h + gap), w, h))
                    },
                    BackgroundColor(alpha(tint, if c.off { 0.3 } else { 1.0 })),
                    BorderColor::all(if marked { Color::WHITE } else { alpha(Color::WHITE, 0.28) }),
                ))
                .with_children(|p| {
                    if let Some(f) = &c.face {
                        let image = photos.portrait(f);
                        p.spawn((Node { width: px(78.0), height: px(78.0), flex_shrink: 0.0, ..default() }, ImageNode::new(image)));
                    }
                    let long = c.label.chars().count() as f32;
                    let size = ((w - 14.0) / (long.max(1.0) * 0.56)).clamp(14.0, if faces { 19.0 } else { 26.0 });
                    if !c.label.is_empty() {
                        label(p, c.label.clone(), size, ink);
                    }
                    if !c.sub.is_empty() {
                        p.spawn((Text::new(c.sub.clone()), font(if rows > 1 || faces { 15.0 } else { 18.0 }), TextColor(alpha(ink, 0.85)), TextLayout::new_with_justify(Justify::Center)));
                    }
                });
            }
            p.spawn(centered(at(0.0, tall - 36.0, wide, 28.0))).with_children(|p| {
                p.spawn((Text::new(help), font(19.0), TextColor(alpha(Color::WHITE, 0.72))));
            });
        });
    });
    commands.entity(e).insert(AskPanel);
    // La misma pregunta con otra opción marcada se retoca en su sitio; una nueva entra saltando.
    swap(&mut commands, old.iter(), e, same);
}

/// Las opciones sobre un cartón de bingo, con sus casillas ya selladas.
fn ticket(p: &mut Ui, a: &Ask, face: Handle<Image>, help: &str, pick: Option<usize>, fresh: bool, photos: &mut Photos) {
    const SIDE: f32 = 88.0;
    const STEP: f32 = 92.0;
    let color = PLAYER_COLORS[a.who];
    let (w, h) = (4.0 * STEP + 24.0, 4.0 * STEP + 164.0);
    let mut frame = p.spawn((
        Node { border: UiRect::all(px(6.0)), border_radius: BorderRadius::all(px(26.0)), ..at((1280.0 - w) / 2.0, 110.0, w, h) },
        BackgroundColor(hex(0xfff6e2)),
        BorderColor::all(color),
        soft_shadow(0.6),
    ));
    if fresh {
        frame.insert(Spring::from(0.7));
    }
    frame.with_children(|p| {
        let inner = w - 12.0;
        p.spawn((Node { border_radius: BorderRadius::top(px(18.0)), ..at(0.0, 0.0, inner, 88.0) }, BackgroundColor(color))).with_children(|p| {
            p.spawn(centered(at(8.0, 8.0, 72.0, 72.0))).with_children(|p| portrait(p, 66.0, color, face));
            p.spawn(Node { align_items: AlignItems::Center, ..at(90.0, 6.0, inner - 96.0, 44.0) }).with_children(|p| stroked(p, &a.title, Stroke::title(33.0, on(color))));
            p.spawn(Node { ..at(91.0, 50.0, inner - 96.0, 32.0) }).with_children(|p| label(p, a.text.clone(), 20.0, on(color)));
        });
        for (i, c) in a.cells.iter().enumerate() {
            let (row, col) = (i / 4, i % 4);
            let marked = pick == Some(i);
            let paper = if (row + col).is_multiple_of(2) { hex(0xffe3b4) } else { hex(0xd5ecf4) };
            let edge = if marked { hex(0xe0207c) } else if c.hot && !c.off { hex(0xffb400) } else { hex(0xd3a868) };
            p.spawn((
                AskOption(i),
                Interaction::None,
                Node {
                    border: UiRect::all(px(if marked || c.hot && !c.off { 5.0 } else { 2.0 })),
                    border_radius: BorderRadius::all(px(13.0)),
                    ..at(8.0 + col as f32 * STEP, 94.0 + row as f32 * STEP, SIDE, SIDE)
                },
                BackgroundColor(if c.off { hex(0xf0388f) } else { paper }),
                BorderColor::all(edge),
            ))
            .with_children(|p| {
                if let Some(f) = &c.face {
                    let image = photos.mug(f);
                    p.spawn((Node { width: percent(100.0), height: percent(100.0), ..default() }, ImageNode::new(image).with_color(alpha(Color::WHITE, if c.off { 0.45 } else { 1.0 }))));
                }
            });
        }
        p.spawn(centered(at(6.0, 4.0 * STEP + 92.0, inner - 12.0, 58.0))).with_children(|p| label(p, help, 20.0, INK));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ask(off: &[bool]) -> Ask {
        Ask::new(1, "", "", off.iter().map(|o| Cell::new("x").off(*o)).collect(), 2)
    }

    #[test]
    fn nobody_waits_forever() {
        let mut a = ask(&[false; 4]);
        a.tick(BOT + 0.1, true, &[]);
        assert_eq!(a.answer, Some(2), "la CPU contesta enseguida");
        let mut a = ask(&[false, false, true, false]);
        a.tick(LIMIT + 0.1, false, &[]);
        assert_eq!(a.answer, Some(0), "sin tiempo, una opción que se pueda elegir");
    }

    #[test]
    fn one_key_is_enough_to_choose() {
        let mut a = ask(&[false, true, false]);
        a.tick(0.1, false, &[Input::Step(1)]);
        assert_eq!((a.cursor, a.answer), (2, None), "se salta las que no se pueden elegir");
        a.tick(1.0, false, &[Input::Step(1)]);
        assert_eq!((a.cursor, a.answer), (0, None));
        a.tick(SETTLE, false, &[]);
        assert_eq!(a.answer, Some(0));
    }

    #[test]
    fn phones_and_digits_choose_directly() {
        let mut a = ask(&[false, true, false]);
        a.tick(0.1, false, &[Input::Take(1), Input::Take(9)]);
        assert_eq!(a.answer, None, "ni apagadas ni inventadas");
        a.tick(0.1, false, &[Input::Take(2)]);
        assert_eq!(a.answer, Some(2));
        let mut q = Question(Some(a));
        assert_eq!((q.answer(), q.answer(), q.open()), (Some(2), None, false));
    }
}
