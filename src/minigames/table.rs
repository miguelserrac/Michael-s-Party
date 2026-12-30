//! `Table`: lo que casi todo minijuego necesita de la partida, en un solo parámetro. Y,
//! para todos por igual, el marcador de abajo, el reloj, el mando que se dibuja en la tele
//! para quien juega en el PC y los movimientos sencillos de los objetos.

use bevy::ecs::system::SystemParam;

use super::*;
use crate::avatar::Anim;
use crate::input::{Motion, Pick};
use crate::network::Pad;
use crate::textures::Tex;
use crate::ui::nav::Focusable;

/// Textos del marcador que cambian durante la partida.
#[derive(Component, Clone, Copy, PartialEq, Eq)]
pub enum Readout {
    Score(usize),
    Clock,
}

/// Ancho disponible: el texto encoge para caber en su tarjeta.
#[derive(Component)]
pub struct Fit(f32);

#[derive(SystemParam)]
pub struct Table<'w, 's> {
    time: Res<'w, Time>,
    pub session: Res<'w, Session>,
    seats: Res<'w, Seats>,
    lobby: Res<'w, Lobby>,
    pub run: ResMut<'w, Run>,
    records: ResMut<'w, Records>,
    views: ResMut<'w, PhoneViews>,
    motion: Res<'w, Motion>,
    press: MessageReader<'w, 's, Press>,
    pick: MessageReader<'w, 's, Pick>,
    texts: Query<'w, 's, (&'static Readout, &'static mut Text, &'static mut TextFont, Option<&'static Fit>)>,
    pub rig: ResMut<'w, CameraRig>,
    pub mood: ResMut<'w, Mood>,
}

impl Table<'_, '_> {
    pub fn n(&self) -> usize {
        self.session.len()
    }

    /// Con un tope: tras un tirón, nada atraviesa paredes.
    pub fn dt(&self) -> f32 {
        self.time.delta_secs().min(0.1)
    }

    /// Segundos desde «¡YA!».
    pub fn t(&self) -> f32 {
        self.run.t
    }

    /// ¿A este lo lleva la CPU?
    pub fn bot(&self, i: usize) -> bool {
        self.run.bot(&self.session, &self.seats, i)
    }

    pub fn level(&self) -> Difficulty {
        self.lobby.difficulty
    }

    /// Pulsaciones de las personas en este fotograma; quien pulsa dos veces sale dos veces.
    pub fn pressed(&mut self) -> Vec<usize> {
        let v: Vec<usize> = self.press.read().map(|p| p.0).collect();
        v.into_iter().filter(|i| *i < self.n() && !self.bot(*i)).collect()
    }

    /// Teclas de mando de las personas: (jugador, tecla).
    pub fn picked(&mut self) -> Vec<(usize, u8)> {
        let v: Vec<Pick> = self.pick.read().copied().collect();
        v.into_iter().filter(|p| p.0 < self.n() && !self.bot(p.0)).map(|p| (p.0, p.1)).collect()
    }

    /// Punto del mapa que señala quien lleva `Pad::Arena`, de -1 a 1.
    pub fn aim(&self, i: usize) -> Vec2 {
        self.motion.aim[i]
    }

    /// ¿Mantiene pulsado el botón de `Pad::Hold`?
    pub fn holding(&self, i: usize) -> bool {
        self.motion.hold[i]
    }

    /// Con cuánta fuerza está agitando el móvil, en m/s². En reposo ronda el 0.
    pub fn shaking(&self, i: usize) -> f32 {
        self.motion.shake[i]
    }

    pub fn tilt(&self, i: usize) -> Vec2 {
        self.motion.tilt[i]
    }

    fn write(&mut self, what: Readout, text: String) {
        for (r, mut t, mut font, fit) in &mut self.texts {
            if *r == what && t.0 != text {
                t.0.clone_from(&text);
                if let Some(Fit(room)) = fit {
                    font.font_size = (room * 1.68 / text.chars().count().max(1) as f32).min(23.0);
                }
            }
        }
    }

    pub fn score(&mut self, i: usize, text: impl Into<String>) {
        self.write(Readout::Score(i), text.into());
    }

    pub fn clock(&mut self, text: impl Into<String>) {
        self.write(Readout::Clock, text.into());
    }

    /// Enseña en el móvil el mando de este minijuego.
    pub fn pad(&mut self, i: usize, text: impl Into<String>, enabled: bool, pad: Pad) {
        let title = self.run.id.info().title.into();
        self.views.0[i] = Some(PhoneView::Pad { title, text: text.into(), enabled, pad });
    }

    /// O el botón gigante de siempre.
    pub fn button(&mut self, i: usize, text: impl Into<String>, enabled: bool) {
        self.views.0[i] = Some(play_view(self.run.id, text, enabled));
    }

    /// Fin de un cooperativo: los dos comparten rango.
    pub fn finish_coop(&mut self, rank: Rank, detail: impl Into<String>) {
        let n = self.n();
        self.run.finish_coop(rank, n, detail.into());
    }

    /// Marca de la pareja, con los dos nombres.
    pub fn record_pair(&mut self, value: f32) {
        if self.session.players.iter().any(|p| !p.cpu) {
            let id = self.run.id;
            let names: Vec<&str> = (0..self.n()).map(|i| self.session.name(i)).collect();
            self.records.mark(id, &names.join(" y "), value);
        }
    }

    pub fn record(&mut self, i: usize, value: f32) {
        let id = self.run.id;
        record(&mut self.records, &self.session, i, id, value);
    }
}

// ---------------------------------------------------------------- Movimientos

/// Vuela en parábola de un sitio a otro.
#[derive(Component)]
pub struct Toss {
    pub from: Vec3,
    pub to: Vec3,
    pub height: f32,
    pub spin: Vec3,
    pub t: f32,
    pub seconds: f32,
    /// Al llegar, desaparece.
    pub vanish: bool,
}

/// Cae con su peso, rebota y rueda.
#[derive(Component)]
pub struct Debris {
    pub velocity: Vec3,
    pub spin: Vec3,
    /// Altura del suelo; sin suelo, cae hasta perderse.
    pub floor: Option<f32>,
}

/// Gira sin parar sobre un eje: radianes por segundo.
#[derive(Component)]
pub struct Spin(pub Vec3);

/// Se balancea alrededor de su postura.
#[derive(Component)]
pub struct Sway {
    pub base: Quat,
    pub axis: Vec3,
    pub amp: f32,
    pub speed: f32,
    pub phase: f32,
}

/// Flota arriba y abajo.
#[derive(Component)]
pub struct Bob {
    pub base: Vec3,
    pub amp: f32,
    pub speed: f32,
    pub phase: f32,
}

/// Cruza el cielo y vuelve a empezar.
#[derive(Component)]
pub struct Cross {
    pub velocity: Vec3,
    pub limit: f32,
}

fn movers(
    mut commands: Commands,
    time: Res<Time>,
    mut toss: Query<(Entity, &mut Toss, &mut Transform)>,
    mut debris: Query<(&mut Debris, &mut Transform), Without<Toss>>,
    mut spin: Query<(&Spin, &mut Transform), (Without<Toss>, Without<Debris>)>,
    mut sway: Query<(&Sway, &mut Transform), (Without<Toss>, Without<Debris>, Without<Spin>)>,
    mut bob: Query<(&Bob, &mut Transform), (Without<Toss>, Without<Debris>, Without<Spin>, Without<Sway>)>,
    mut cross: Query<(&Cross, &mut Transform), (Without<Toss>, Without<Debris>, Without<Spin>, Without<Sway>, Without<Bob>)>,
) {
    let (dt, now) = (time.delta_secs(), time.elapsed_secs());
    for (e, mut m, mut t) in &mut toss {
        m.t += dt;
        let k = (m.t / m.seconds).clamp(0.0, 1.0);
        t.translation = m.from.lerp(m.to, k) + Vec3::Y * m.height * 4.0 * k * (1.0 - k);
        t.rotation = Quat::from_scaled_axis(m.spin * k);
        if k >= 1.0 {
            if m.vanish {
                commands.entity(e).despawn();
            } else {
                commands.entity(e).remove::<Toss>();
            }
        }
    }
    for (mut d, mut t) in &mut debris {
        d.velocity.y -= 13.0 * dt;
        t.translation += d.velocity * dt;
        t.rotate(Quat::from_scaled_axis(d.spin * dt));
        if let Some(y) = d.floor.filter(|y| t.translation.y < *y) {
            t.translation.y = y;
            d.velocity *= Vec3::new(0.6, -0.35, 0.6);
            d.spin *= 0.5;
        }
    }
    for (s, mut t) in &mut spin {
        t.rotate(Quat::from_scaled_axis(s.0 * dt));
    }
    for (s, mut t) in &mut sway {
        t.rotation = s.base * Quat::from_axis_angle(s.axis, s.amp * (now * s.speed + s.phase).sin());
    }
    for (b, mut t) in &mut bob {
        t.translation = b.base + Vec3::Y * b.amp * (now * b.speed + b.phase).sin();
    }
    for (c, mut t) in &mut cross {
        t.translation += c.velocity * dt;
        if t.translation.x.abs() > c.limit {
            t.translation.x = -c.limit * c.velocity.x.signum();
        }
    }
}

/// Algo suelto creado en plena partida: se va con la escena.
pub fn loose(kit: &mut Kit, e: Entity) -> Entity {
    kit.commands.entity(e).insert((SceneRoot, DespawnOnExit(Screen::Minigame)));
    e
}

/// El avatar de un jugador, dentro de la escena.
pub fn player(kit: &mut Kit, session: &Session, i: usize, at: Transform, anim: Anim) -> Entity {
    let e = kit.avatar_playing(&session.players[i].spec, at, anim, i as f32 * 1.3);
    kit.commands.entity(e).insert(Actor(i));
    e
}

/// Bombilla de verdad, que ilumina lo que tiene alrededor.
pub fn lamp(kit: &mut Kit, at: Vec3, color: Color, power: f32, range: f32) -> Entity {
    kit.commands.spawn((PointLight { color, intensity: power, range, shadows_enabled: false, ..default() }, Transform::from_translation(at))).id()
}

/// Posiciones en fila, centradas y separadas `gap`.
pub fn row(n: usize, gap: f32) -> Vec<f32> {
    (0..n).map(|i| (i as f32 - (n as f32 - 1.0) / 2.0) * gap).collect()
}

/// Nombre sobre la cabeza de un avatar.
pub fn name_over(kit: &mut Kit, e: Entity, i: usize, session: &Session, height: f32) {
    // Con mucha gente, los nombres largos encogen para no pisarse.
    let size = if session.len() > 5 { (150.0 / session.name(i).chars().count().max(1) as f32).clamp(14.0, 20.0) } else { 20.0 };
    let t = crate::ui::world::tag(&mut kit.commands, crate::ui::world::WorldLabel::over(e, height), session.name(i), size, accent(i), Color::WHITE);
    kit.commands.entity(t).insert(DespawnOnExit(Screen::Minigame));
}

/// Reparte por nivel: principiante, intermedio y avanzado.
pub fn by_level<T>(level: Difficulty, [easy, medium, hard]: [T; 3]) -> T {
    match level {
        Difficulty::Easy => easy,
        Difficulty::Medium => medium,
        Difficulty::Hard => hard,
    }
}

/// Celebra a quien acaba de lograrlo.
pub fn hooray(kit: &mut Kit, at: Vec3) {
    for e in podium::confetti(kit, at, 60, false) {
        loose(kit, e);
        kit.commands.entity(e).insert(Ttl(4.0));
    }
    sfx(&mut kit.commands, Sfx::Good);
}

/// Rótulo que salta en un punto y se va solo.
pub fn pop_text(kit: &mut Kit, at: Vec3, text: &str, size: f32, color: Color, seconds: f32) {
    let t = crate::ui::world::tag(&mut kit.commands, crate::ui::world::WorldLabel::point(at), text, size, color, Color::WHITE);
    kit.commands.entity(t).insert((Ttl(seconds), SceneRoot, DespawnOnExit(Screen::Minigame)));
}

/// Aro de color en el suelo, a los pies de cada uno.
pub fn halo(g: &mut Geo, at: Vec3, r: f32, i: usize) {
    g.tex(Tex::Lamp).lathe(at + Vec3::Y * 0.02, &[(r, 0.0), (r * 0.8, 0.0)], 32, PLAYER_COLORS[i]);
}

// ---------------------------------------------------------------- Marcador

#[derive(Component)]
struct Strip;
#[derive(Component)]
struct PcPad;
/// Burbuja del nivel que se dibuja en la tele.
#[derive(Component)]
struct Bubble;

pub fn plugin(app: &mut App) {
    app.add_systems(Update, movers).add_systems(
        Update,
        (strip, pc_pad, bubble).chain().after(MinigameSet::Play).before(super::results).run_if(in_state(Screen::Minigame)),
    );
}

/// Los tres primeros minijuegos llevan sus propios rótulos.
fn own_hud(id: MinigameId) -> bool {
    matches!(id, MinigameId::Barrels | MinigameId::MentalCount | MinigameId::SeismicRing)
}

/// Fila de tarjetas con lo que lleva cada uno y, arriba, el reloj.
fn strip(mut commands: Commands, run: Res<Run>, session: Res<Session>, mut photos: Photos, old: Query<Entity, With<Strip>>) {
    let on = matches!(run.phase, Phase::Countdown | Phase::Play) && !own_hud(run.id);
    if !on {
        old.iter().for_each(|e| commands.entity(e).despawn());
        return;
    }
    if !old.is_empty() {
        return;
    }
    let n = session.len();
    let w = (1240.0 / n as f32 - 8.0).min(218.0);
    let face_size = if n > 6 { 38.0 } else { 48.0 };
    let room = w - face_size - 28.0;
    let e = canvas(&mut commands, 8, |p| {
        p.spawn(Node { column_gap: px(8.0), ..centered(at(0.0, 642.0, 1280.0, 68.0)) }).with_children(|p| {
            for (i, pl) in session.players.iter().enumerate() {
                let face = photos.portrait(&pl.spec);
                p.spawn((
                    Node { width: px(w), height: px(64.0), align_items: AlignItems::Center, column_gap: px(6.0), padding: UiRect::left(px(5.0)), border: UiRect::left(px(6.0)), border_radius: BorderRadius::all(px(16.0)), ..default() },
                    BackgroundColor(alpha(NIGHT, 0.74)),
                    BorderColor::all(PLAYER_COLORS[i]),
                    soft_shadow(0.3),
                ))
                .with_children(|p| {
                    portrait(p, face_size, PLAYER_COLORS[i], face);
                    p.spawn(Node { flex_direction: FlexDirection::Column, align_items: AlignItems::FlexStart, width: px(room), ..default() }).with_children(|p| {
                        label(p, pl.spec.name.clone(), (room * 1.75 / pl.spec.name.chars().count().max(6) as f32).min(18.0), mix(PLAYER_COLORS[i], Color::WHITE, 0.55));
                        p.spawn((Text::new(""), bold(24.0), TextColor(Color::WHITE), TextLayout::new_with_no_wrap(), Readout::Score(i), Fit(room)));
                    });
                });
            }
        });
        p.spawn(centered(at(0.0, 12.0, 1280.0, 60.0))).with_children(|p| {
            p.spawn((Node { min_width: px(110.0), height: px(56.0), padding: UiRect::horizontal(px(22.0)), border: UiRect::all(px(RIM)), border_radius: BorderRadius::all(px(18.0)), ..centered(Node::default()) }, dark_glass(0.78)))
                .with_children(|p| {
                    p.spawn((Text::new(run.id.info().title), bold(30.0), TextColor(Color::WHITE), TextLayout::new_with_no_wrap(), Readout::Clock));
                });
        });
    });
    commands.entity(e).insert((Strip, SceneRoot, DespawnOnExit(Screen::Minigame)));
}

/// Mando en pantalla para el jugador 1 cuando no tiene móvil: enseña qué tecla es cada cosa
/// y también se puede pulsar con el ratón.
fn pc_pad(
    mut commands: Commands,
    run: Res<Run>,
    session: Res<Session>,
    seats: Res<Seats>,
    views: Res<PhoneViews>,
    mut actions: MessageReader<Activate>,
    mut pick: MessageWriter<Pick>,
    old: Query<Entity, With<PcPad>>,
    mut drawn: Local<Option<(Pad, bool)>>,
) {
    let on = matches!(run.phase, Phase::Countdown | Phase::Play) && !run.bot(&session, &seats, 0) && !seats.0[0].online();
    let now = match &views.0[0] {
        Some(PhoneView::Pad { pad, enabled, .. }) if on => {
            for a in actions.read() {
                if let UiAction::Pad(k) = a.0 && *enabled && pad.accepts(k) {
                    pick.write(Pick(0, k));
                }
            }
            Some((pad.clone(), *enabled))
        }
        _ => {
            actions.clear();
            None
        }
    };
    // Los latidos y los huecos de la caseta cambian sin parar, pero aquí no se dibujan.
    let now = now.filter(|(p, _)| matches!(p, Pad::Colors { .. } | Pad::Sides | Pad::Tilt { .. } | Pad::Twin { .. } | Pad::Secret { .. } | Pad::Dirs { .. } | Pad::Flick { balance: true, .. } | Pad::Upright | Pad::Steer { .. } | Pad::Grid { .. } | Pad::Bid { .. } | Pad::Powers { .. } | Pad::Brawl { .. }))
        // El depósito tampoco: cada juego lo enseña a su manera.
        .map(|(p, on)| (match p {
            Pad::Steer { hold, flat, .. } => Pad::Steer { action: None, ready: true, hold, flat, gauge: None },
            Pad::Twin { actions, .. } => Pad::Twin { actions, ready: [true; 2], charge: None },
            Pad::Powers { mut list } => {
                // De la recarga solo importa si ya está lista.
                list.iter_mut().for_each(|p| p.charge = p.charge / 100 * 100);
                Pad::Powers { list }
            }
            Pad::Brawl { keys, .. } => Pad::Brawl { keys, breath: 0, tired: false },
            p => p,
        }, on));
    if *drawn == now && (now.is_none() || !old.is_empty()) {
        return;
    }
    old.iter().for_each(|e| commands.entity(e).despawn());
    drawn.clone_from(&now);
    let Some((pad, enabled)) = now else { return };
    // Con más gente mirando la tele, lo elegido no se enseña.
    let alone = (1..session.len()).all(|i| run.bot(&session, &seats, i));
    // En una pelea, abajo: arriba taparía el aviso del golpe que viene.
    let top = if matches!(pad, Pad::Brawl { .. }) { 552.0 } else { 78.0 };
    let e = canvas(&mut commands, 9, |p| {
        let frame = |p: &mut Ui, w: f32, h: f32, body: &mut dyn FnMut(&mut Ui)| {
            p.spawn((
                Node { column_gap: px(8.0), border: UiRect::all(px(3.0)), border_radius: BorderRadius::all(px(22.0)), ..centered(at(1264.0 - w, top, w, h)) },
                BackgroundColor(alpha(Color::WHITE, 0.82)),
                BorderColor::all(PLAYER_COLORS[0]),
                soft_shadow(0.3),
            ))
            .with_children(|p| body(p));
        };
        let key = |p: &mut Ui, k: usize, w: f32, text: &str, color: Color, lit: bool, on: bool| {
            p.spawn((
                Node { width: px(w), height: px(62.0), flex_direction: FlexDirection::Column, border: UiRect::all(px(4.0)), border_radius: BorderRadius::all(px(16.0)), ..centered(Node::default()) },
                BackgroundColor(if on { color } else { GREY }),
                BorderColor::all(if lit { hex(0xfff27a) } else { alpha(Color::WHITE, 0.7) }),
                Spring::default(),
                Outline::new(px(4.0), px(1.0), Color::NONE),
                Focusable::mouse(UiAction::Pad(k as u8)),
                Interaction::None,
            ))
            .with_children(|p| stroked(p, text, Stroke::light(if text.chars().count() > 6 { 19.0 } else { 25.0 }, darken(color, 0.5))));
        };
        match &pad {
            Pad::Colors { lit } => frame(p, 316.0, 84.0, &mut |p| {
                for k in 0..4 {
                    let on = lit.is_none_or(|l| l as usize == k);
                    let c = crate::minigames::decor::four(k);
                    key(p, k, 66.0, &(k + 1).to_string(), if on { c } else { darken(c, 0.55) }, *lit == Some(k as u8), enabled);
                }
            }),
            Pad::Sides => frame(p, 316.0, 84.0, &mut |p| {
                for (k, t) in ["Izquierda", "Derecha"].into_iter().enumerate() {
                    key(p, k, 142.0, t, MINT, false, enabled);
                }
            }),
            // Qué tecla es cada botón; con el ratón también se pueden tocar.
            Pad::Twin { actions, .. } => frame(p, 372.0, 84.0, &mut |p| {
                for (k, name) in ["Espacio", "E"].into_iter().enumerate() {
                    key(p, k, [202.0, 128.0][k], &format!("{name}: {}", actions[k].trim_matches(['¡', '!']).to_lowercase()), [PINK, VIOLET][k], false, enabled);
                }
            }),
            Pad::Secret { options, picked } => {
                let long = options.iter().map(|o| o.label.chars().count()).max().unwrap_or(1);
                let w = if long > 3 { (1206.0 / options.len() as f32 - 8.0).min(118.0) } else { 52.0 };
                frame(p, options.len() as f32 * (w + 8.0) + 22.0, 84.0, &mut |p| {
                    for (k, o) in options.iter().enumerate() {
                        let c = Srgba::hex(o.color).map_or(PINK, Color::Srgba);
                        let text = if long > 3 { format!("{} {}", k + 1, o.label) } else { o.label.clone() };
                        key(p, k, w, &text, c, alone && *picked == Some(k as u8), enabled && !o.off);
                    }
                });
            }
            Pad::Dirs { picked } => frame(p, 456.0, 84.0, &mut |p| {
                for (k, t) in ["Arriba", "Abajo", "Izda.", "Dcha."].into_iter().enumerate() {
                    key(p, k, 102.0, t, VIOLET, alone && *picked == Some(k as u8), enabled);
                }
            }),
            Pad::Powers { list } => frame(p, list.len() as f32 * 132.0 + 18.0, 84.0, &mut |p| {
                for (k, w) in list.iter().enumerate() {
                    key(p, k, 124.0, &format!("{} {}", k + 1, w.label), hex(0xff7a4a), false, enabled && w.charge >= 100);
                }
            }),
            Pad::Brawl { keys, .. } => frame(p, 548.0, 84.0, &mut |p| {
                for (k, o) in keys.iter().enumerate() {
                    let arrow = ["arriba", "abajo", "izda.", "dcha."][k % 4];
                    key(p, k, 125.0, &format!("{}\n{arrow}", o.label), Srgba::hex(o.color).map_or(PINK, Color::Srgba), false, enabled);
                }
            }),
            Pad::Bid { max, money, picked } => frame(p, 636.0, 84.0, &mut |p| {
                for k in 0..=max / 5 {
                    let v = k * 5;
                    key(p, v as usize, 48.0, &v.to_string(), hex(0xf0a000), alone && *picked == Some(v), enabled && pad.accepts(v) && v <= *money);
                }
            }),
            Pad::Grid { cols, cells, .. } => {
                // Con más gente delante no se enseña dónde va cada cosa.
                let (cols, rows) = (*cols as usize, cells.len().div_ceil((*cols).max(1) as usize));
                let s = (420.0 / rows as f32).min(58.0);
                p.spawn((
                    Node { border: UiRect::all(px(3.0)), border_radius: BorderRadius::all(px(20.0)), ..at(1244.0 - cols as f32 * s, 78.0, cols as f32 * s + 20.0, rows as f32 * s + 20.0) },
                    BackgroundColor(alpha(Color::WHITE, 0.86)),
                    BorderColor::all(PLAYER_COLORS[0]),
                    soft_shadow(0.3),
                ))
                .with_children(|p| {
                    for (k, c) in cells.iter().enumerate() {
                        let color = c.color.filter(|_| alone || c.off).and_then(|c| Srgba::hex(c).ok()).map_or(hex(0x7fc4ff), Color::Srgba);
                        p.spawn((
                            Node { border: UiRect::all(px(3.0)), border_radius: BorderRadius::all(px(10.0)), ..centered(at(7.0 + (k % cols) as f32 * s, 7.0 + (k / cols) as f32 * s, s - 5.0, s - 5.0)) },
                            BackgroundColor(if enabled && !c.off { color } else { mix(color, GREY, 0.6) }),
                            BorderColor::all(if c.lit && alone { hex(0xfff27a) } else { alpha(Color::WHITE, 0.7) }),
                            Outline::new(px(4.0), px(1.0), Color::NONE),
                            Focusable::mouse(UiAction::Pad(k as u8)),
                            Interaction::None,
                        ))
                        .with_children(|p| {
                            if alone && !c.label.is_empty() {
                                stroked(p, &c.label, Stroke::light(18.0, INK));
                            }
                        });
                    }
                });
            }
            Pad::Tilt { .. } | Pad::Flick { .. } | Pad::Upright | Pad::Steer { .. } => {
                p.spawn((
                    Node { border: UiRect::all(px(5.0)), border_radius: BorderRadius::MAX, ..centered(at(1148.0, 78.0, 116.0, 116.0)) },
                    BackgroundColor(alpha(hex(0xc9f7d8), 0.9)),
                    BorderColor::all(PLAYER_COLORS[0]),
                    soft_shadow(0.3),
                ))
                .with_children(|p| {
                    p.spawn((Node { border: UiRect::all(px(2.0)), border_radius: BorderRadius::MAX, ..at(33.0, 33.0, 40.0, 40.0) }, BorderColor::all(alpha(INK, 0.4))));
                    p.spawn((Node { border_radius: BorderRadius::MAX, ..at(37.0, 37.0, 32.0, 32.0) }, BackgroundColor(hex(0x35c065)), Bubble));
                });
            }
            _ => {}
        }
    });
    commands.entity(e).insert((PcPad, SceneRoot, DespawnOnExit(Screen::Minigame)));
}

fn bubble(motion: Res<Motion>, mut q: Query<&mut Node, With<Bubble>>) {
    let t = motion.tilt[0].clamp_length_max(1.0) * 34.0;
    for mut n in &mut q {
        (n.left, n.top) = (px(37.0 + t.x), px(37.0 - t.y));
    }
}
