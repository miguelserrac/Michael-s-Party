//! Lo que se lee: la balanza de abajo, a quién le toca, cuánta gente queda y los móviles.

use super::*;
use crate::network::{PhoneView, PhoneViews, Section};

/// Verde, ámbar y rojo: lo cerca que está de volcar.
pub fn tint(z: Zone) -> Color {
    match z {
        Zone::Steady => hex(0x35c477),
        Zone::Shaky => hex(0xffb52e),
        Zone::Danger => hex(0xf2483f),
        Zone::Over => hex(0x8e1230),
    }
}

/// Media balanza, en píxeles, y lo que cabe en ella: algo más que el límite.
const HALF: f32 = 300.0;
const OVERFLOW: f32 = 1.18;

fn along(total: f32, v: Voyage) -> f32 {
    HALF * (total / limit(v) / OVERFLOW).clamp(-1.0, 1.0)
}

/// Piezas que se mueven sin redibujar el panel.
#[derive(Component)]
pub enum Live {
    /// Burbuja del nivel, con lo que marca ahora.
    Bubble,
    Count,
    /// Dónde quedaría la burbuja con el hueco marcado.
    Ghost,
    GhostCount,
    /// Lo que queda para colocar.
    Clock,
    Fuse,
    Stopwatch,
}

pub fn draw(mut commands: Commands, g: Res<Sailing>, session: Res<Session>, seats: Res<Seats>, mut photos: Photos, old: Query<Entity, With<PartyHud>>, mut last: Local<String>) {
    let i = g.next();
    let playing = matches!(g.step, Step::Call | Step::Deal | Step::Place | Step::Settle);
    let turn = (g.step == Step::Place && i < CREW).then(|| g.chooser(i) % session.len());
    let phone = turn.is_some_and(|w| seats.0[w].online());
    let key = format!("{playing}{i}{turn:?}{phone}{:?}{:?}", &g.yards[i.min(g.yards.len())..], &g.sizes[..g.shown.min(g.sizes.len())]);
    redraw(&mut commands, &mut last, key, &old, |p| {
        if !playing {
            return;
        }
        if g.trial() {
            corner(p, format!("Contrarreloj\nA bordo: {i}/{CREW}"));
        } else {
            corner(p, format!("Ronda {} de {ROUNDS}\nA bordo: {i}/{CREW}", (i / 2 + 1).min(ROUNDS)));
        }
        crew_left(p, &g);
        balance(p, g.voyage);
        if g.trial() {
            p.spawn((Node { border_radius: BorderRadius::MAX, ..centered(at(20.0, 252.0, 178.0, 50.0)) }, dark_glass(0.74)))
                .with_children(|p| { p.spawn((Text::new(""), bold(27.0), TextColor(hex(0xffe08a)), Live::Stopwatch)); });
        }
        if let Some(who) = turn {
            banner(p, &g, &session, &mut photos, who);
            let auto = session.automatic(&seats, who);
            if !auto {
                let text = if phone { "Elige hueco en tu móvil" } else if who == 0 { "Flechas o 1 a 8 para apuntar, Intro para soltar" } else { "Tu tecla cambia de hueco: déjala quieta y se suelta" };
                p.spawn(centered(at(330.0, 102.0, 620.0, 32.0))).with_children(|p| chip(p, text, 18.0, alpha(NIGHT, 0.72), Color::WHITE));
            }
        }
    });
}

/// Cuántos quedan de cada color, en el mismo orden que las vergas.
fn crew_left(p: &mut Ui, g: &Sailing) {
    p.spawn((Node { border: UiRect::all(px(RIM)), border_radius: BorderRadius::all(px(16.0)), ..at(20.0, 102.0, 178.0, 140.0) }, dark_glass(0.74))).with_children(|p| {
        p.spawn(centered(at(0.0, 5.0, 174.0, 28.0))).with_children(|p| label(p, "Por subir", 19.0, hex(0xc9d2ee)));
        for (row, y) in (0..YARDS).rev().enumerate() {
            let n = g.yards[g.next()..].iter().filter(|c| **c as usize == y).count();
            let (free, top) = (g.boat.free(y as u8).len(), 36.0 + 32.0 * row as f32);
            p.spawn((Node { border_radius: BorderRadius::all(px(9.0)), ..centered(at(10.0, top, 46.0, 27.0)) }, BackgroundColor(ship::YARD[y]))).with_children(|p| label(p, n.to_string(), 20.0, if y == 1 { INK } else { Color::WHITE }));
            p.spawn(Node { align_items: AlignItems::Center, ..at(66.0, top, 106.0, 27.0) }).with_children(|p| label(p, plural(free, "hueco"), 18.0, Color::WHITE));
        }
    });
}

/// La balanza: una regla de colores con su burbuja, como un nivel de carpintero.
fn balance(p: &mut Ui, v: Voyage) {
    let (w, x0) = (HALF * 2.0 + 60.0, 640.0 - HALF - 30.0);
    p.spawn((Node { border: UiRect::all(px(RIM)), border_radius: BorderRadius::all(px(24.0)), ..at(x0, 610.0, w, 96.0) }, dark_glass(0.8))).with_children(|p| {
        let mid = w / 2.0 - RIM;
        // De fuera adentro: cada color tapa el centro del anterior.
        for (reach, z) in [(OVERFLOW, Zone::Over), (1.0, Zone::Danger), (0.75, Zone::Shaky), (0.45, Zone::Steady)] {
            let half = HALF * reach / OVERFLOW;
            p.spawn((Node { border_radius: BorderRadius::all(px(if z == Zone::Over { 13.0 } else { 0.0 })), ..at(mid - half, 42.0, half * 2.0, 26.0) }, vertical(lighten(tint(z), 0.12), darken(tint(z), 0.1))));
        }
        for k in -(limit(v) as i32)..=limit(v) as i32 {
            let tall = if k == 0 { 26.0 } else if k % 2 == 0 { 9.0 } else { 5.0 };
            p.spawn((at(mid + along(k as f32, v) - 1.0, 68.0 - tall, 2.0, tall), BackgroundColor(alpha(Color::WHITE, if k == 0 { 0.9 } else { 0.55 }))));
        }
        for s in [-1.0f32, 1.0] {
            let x = mid + along(s * limit(v), v);
            p.spawn((at(x - 2.0, 36.0, 4.0, 38.0), BackgroundColor(Color::WHITE)));
            p.spawn(centered(at(x - 30.0, 72.0, 60.0, 20.0))).with_children(|p| label(p, format!("{}", limit(v)), 17.0, Color::WHITE));
        }
        for (x, t) in [(mid - 190.0, "Izquierda"), (mid + 90.0, "Derecha")] {
            p.spawn(centered(at(x, 71.0, 100.0, 20.0))).with_children(|p| label(p, t, 15.0, hex(0xc9d2ee)));
        }
        p.spawn((Node { border: UiRect::all(px(3.0)), border_radius: BorderRadius::all(px(12.0)), ..centered(at(0.0, 8.0, 52.0, 30.0)) }, BackgroundColor(alpha(NIGHT, 0.9)), BorderColor::all(Color::WHITE), Visibility::Hidden, Live::Ghost))
            .with_children(|p| { p.spawn((Text::new(""), bold(18.0), TextColor(Color::WHITE), Live::GhostCount)); });
        p.spawn((Node { border: UiRect::all(px(4.0)), border_radius: BorderRadius::MAX, ..centered(at(0.0, 33.0, 60.0, 44.0)) }, vertical(Color::WHITE, hex(0xdfe8ff)), BorderColor::all(INK), soft_shadow(0.5), Live::Bubble))
            .with_children(|p| { p.spawn((Text::new("0"), bold(24.0), TextColor(INK), Live::Count)); });
    });
}

/// Quién coloca, a quién y cuánto pesa.
fn banner(p: &mut Ui, g: &Sailing, session: &Session, photos: &mut Photos, who: usize) {
    let i = g.next();
    let (y, w, c) = (g.yards[i] as usize, g.sizes[i], PLAYER_COLORS[who]);
    let faces = [photos.portrait(&session.players[who].spec), photos.portrait(&g.crew[i])];
    p.spawn((Node { border: UiRect::left(px(8.0)), border_radius: BorderRadius::all(px(20.0)), overflow: Overflow::clip(), ..at(330.0, 12.0, 620.0, 86.0) }, BackgroundColor(alpha(Color::WHITE, 0.96)), BorderColor::all(c), soft_shadow(0.45), Spring::from(0.7))).with_children(|p| {
        let [mine, theirs] = faces;
        p.spawn(centered(at(8.0, 5.0, 70.0, 70.0))).with_children(|p| portrait(p, 64.0, c, mine));
        p.spawn(centered(at(84.0, 5.0, 70.0, 70.0))).with_children(|p| portrait(p, 64.0, ship::YARD[y], theirs));
        let title = format!("{}: sube a {}", session.name(who), g.crew[i].name);
        p.spawn(Node { align_items: AlignItems::Center, ..at(166.0, 4.0, 360.0, 36.0) }).with_children(|p| label(p, title.clone(), (640.0 / title.chars().count() as f32).clamp(16.0, 26.0), INK));
        p.spawn(Node { align_items: AlignItems::Center, column_gap: px(8.0), ..at(166.0, 41.0, 360.0, 34.0) }).with_children(|p| {
            chip(p, format!("{}: pesa {w}", size_name(w)), 18.0, INK, Color::WHITE);
            chip(p, format!("Verga {}", ship::YARD_NAME[y]), 18.0, ship::YARD[y], if y == 1 { INK } else { Color::WHITE });
        });
        p.spawn((Node { border_radius: BorderRadius::MAX, ..centered(at(534.0, 9.0, 62.0, 62.0)) }, BackgroundColor(INK))).with_children(|p| {
            p.spawn((Text::new(""), bold(32.0), TextColor(Color::WHITE), Live::Clock));
        });
        p.spawn((at(0.0, 80.0, 612.0, 6.0), BackgroundColor(tint(Zone::Steady)), Live::Fuse));
    });
}

type Piece<'a> = (&'a Live, Option<&'a mut Node>, Option<&'a mut Text>, Option<&'a mut Visibility>, Option<&'a mut BackgroundColor>, Option<&'a mut BorderColor>);

/// Burbuja, sombra del hueco marcado y relojes, sin volver a montar nada.
pub fn live(g: Res<Sailing>, time: Res<Time>, mut shown: Local<f32>, mut q: Query<Piece>) {
    let v = g.voyage;
    *shown += (g.total() - *shown) * (1.0 - (-7.0 * time.delta_secs()).exp());
    let mid = HALF + 30.0 - RIM;
    let ghost = (g.step == Step::Place && g.next() < CREW).then_some(g.aim).flatten().map(|k| g.boat.with(g.sailor(g.next()), k) as f32);
    let left = (CLOCK - g.t).max(0.0);
    let hot = left < 3.0;
    for (what, node, text, vis, back, edge) in &mut q {
        let put = |t: Option<Mut<Text>>, s: String| if let Some(mut t) = t && t.0 != s { t.0 = s };
        match what {
            Live::Bubble => {
                if let Some(mut n) = node { n.left = px(mid + along(*shown, v) - 30.0) }
                if let Some(mut e) = edge { *e = BorderColor::all(darken(tint(zone(g.total(), v)), 0.25)) }
            }
            Live::Count => put(text, format!("{:.0}", shown.abs())),
            Live::Ghost => {
                if let Some(mut n) = node && let Some(x) = ghost { n.left = px(mid + along(x, v) - 26.0) }
                if let Some(mut s) = vis { s.set_if_neq(if ghost.is_some() { Visibility::Inherited } else { Visibility::Hidden }); }
                if let Some(mut b) = back && let Some(x) = ghost { b.set_if_neq(BackgroundColor(darken(tint(zone(x, v)), 0.12))); }
            }
            Live::GhostCount => put(text, ghost.map_or(String::new(), |x| format!("{:.0}", x.abs()))),
            Live::Clock => put(text, format!("{:.0}", left.ceil())),
            Live::Fuse => {
                if let Some(mut n) = node { n.width = px(612.0 * left / CLOCK) }
                if let Some(mut b) = back { b.set_if_neq(BackgroundColor(tint(if hot { Zone::Danger } else if left < 6.0 { Zone::Shaky } else { Zone::Steady }))); }
            }
            Live::Stopwatch => put(text, format!("{} s", decimal(g.clock))),
        }
    }
}

// ---------------------------------------------------------------- Móviles

/// Las tres vergas en pequeño, como en la tele: caras de los de a bordo y huecos.
fn overview(g: &Sailing) -> Section {
    let cells = (0..YARDS).rev().flat_map(|y| (0..SLOTS).map(move |k| (y, k))).map(|(y, k)| match g.boat.yards[y][k] {
        Spot::Taken(s) => Cell::face(&g.crew[s.who as usize]).color(ship::YARD[y]),
        Spot::Free => Cell::default().color(ship::YARD[y]),
        Spot::Barrel => Cell::default().icon("🛢️").color(ship::YARD[y]),
        Spot::Broken => Cell::default().icon("✕").color(ship::YARD[y]),
    });
    Section::new("carton mini", format!("El barco: {}", lean_text(g.boat.torque()).to_lowercase()), SLOTS, cells.collect())
}

/// Los huecos de su verga, en el mismo orden que en la tele y con lo que marcaría la balanza.
fn slots(g: &Sailing) -> Vec<Section> {
    let who = g.sailor(g.next());
    let cell = |k: usize| match g.boat.yards[who.yard as usize][k] {
        Spot::Free => {
            let par = g.boat.with(who, k);
            let mut c = Cell::default().icon(position(k).unsigned_abs().to_string()).color(tint(zone(par as f32, g.voyage))).key(k);
            c.sub = match par { 0 => "recto".into(), p => format!("{} {}", p.abs(), if p < 0 { "izq." } else { "der." }) };
            c.picked = g.aim == Some(k);
            c
        }
        Spot::Taken(s) => Cell::face(&g.crew[s.who as usize]).color(ship::YARD[who.yard as usize]).key(k).off(true),
        Spot::Barrel => Cell::new("Barril").icon("🛢️").color(hex(0x6b7180)).key(k).off(true),
        Spot::Broken => Cell::new("Rota").icon("✕").color(hex(0x6b7180)).key(k).off(true),
    };
    vec![Section::new("cartas", "Izquierda", 4, (0..4).map(cell).collect()), Section::new("cartas", "Derecha", 4, (4..SLOTS).map(cell).collect())]
}

pub fn phones(g: Res<Sailing>, party: Res<Party>, session: Res<Session>, seats: Res<Seats>, mut views: ResMut<PhoneViews>) {
    let next = g.next();
    for i in (0..session.len()).filter(|i| seats.0[*i].online()) {
        let stats = if g.trial() { vec![format!("A bordo: {next} de {CREW}")] } else { vec![format!("Ronda {} de {ROUNDS}", (next / 2 + 1).min(ROUNDS)), format!("A bordo: {next} de {CREW}"), format!("Vuelca al pasar de {}", limit(g.voyage))] };
        let line = party.line();
        let wait = |title: &str, text: String| PhoneView::Party { title: title.into(), text, stats: stats.clone(), sections: vec![overview(&g)], action: None };
        views.0[i] = Some(match g.step {
            Step::Place if next < CREW && g.chooser(next) == i => {
                let s = g.sailor(next);
                let how = if g.trial() { "Toca su hueco, ¡corre!" } else if g.aim.is_some() { "Toca otra vez el mismo hueco para soltarlo" } else { "Toca un hueco para apuntar" };
                let mut sections = slots(&g);
                sections.push(overview(&g));
                PhoneView::Party { title: format!("¡Sube a {}!", g.crew[next].name), text: format!("{}, pesa {}, en la verga {}. {how}", size_name(s.weight), s.weight, ship::YARD_NAME[s.yard as usize]), stats, sections, action: None }
            }
            Step::Place if next < CREW => wait(&format!("Turno de {}", session.name(g.chooser(next) % session.len())), format!("Va a colocar a {}. ¡Aconséjale!", g.crew[next].name)),
            Step::Won => wait("¡A puerto!", line.unwrap_or("Los 20, sanos y salvos".into())),
            Step::Sunk => wait("¡Al agua, patos!", line.unwrap_or("Glu, glu, glu…".into())),
            _ => wait("Barco balancín", line.unwrap_or("Mira la tele: ¡que no vuelque!".into())),
        });
    }
}
