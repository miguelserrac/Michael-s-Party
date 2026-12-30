//! Redibujado sin parpadeos: en vez de borrar lo que había y volver a crearlo, se comparan los
//! dos árboles y se retoca el antiguo en su sitio.
//!
//! Las pantallas siguen siendo funciones puras `datos -> nodos`, pero un cambio de datos ya no
//! destruye nada: los paneles y los botones son siempre las mismas entidades, así que conservan
//! el foco, el muelle y el tamaño. Solo se crea o se borra lo que de verdad aparece o se va.

use bevy::ecs::component::Mutable;
use bevy::prelude::*;
use bevy::text::LineHeight;

use super::nav::{Focusable, Glint, ModalRoot, Spring};
use super::world::WorldLabel;

/// Quién es una pieza entre sus hermanas: la fila de un jugador es siempre la misma, aunque
/// cambie de puesto, y una pregunta nueva no aprovecha la caja de la anterior.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Keyed(pub &'static str, pub usize);

/// Dato que da un pequeño bote cuando cambia, y solo entonces.
#[derive(Component, Clone, Debug, PartialEq, Eq)]
#[require(Spring)]
pub struct Tally(pub String);

/// Pieza que ha cambiado de sitio y va hacia él: lo que le falta por recorrer.
#[derive(Component)]
pub struct Glide(Vec2);

pub fn glides(mut commands: Commands, time: Res<Time<Real>>, mut q: Query<(Entity, &mut Glide, &mut UiTransform)>) {
    let k = (-11.0 * time.delta_secs().min(1.0 / 30.0)).exp();
    for (e, mut g, mut t) in &mut q {
        g.0 *= k;
        if g.0.length() < 0.6 {
            g.0 = Vec2::ZERO;
            commands.entity(e).remove::<Glide>();
        }
        t.translation = Val2::px(g.0.x, g.0.y);
    }
}

/// Sustituye el árbol `old` por `new`, recién creado, tocando lo menos posible. `new` desaparece.
pub fn morph(commands: &mut Commands, old: Entity, new: Entity) {
    commands.queue(move |world: &mut World| {
        merge(world, old, new);
        world.despawn(new);
        if world.get::<ModalRoot>(old).is_some() {
            raise(world, old);
        }
    });
}

/// Los botones de una ventana van en la capa de arriba, también los recién llegados.
fn raise(world: &mut World, e: Entity) {
    if let Some(mut f) = world.get_mut::<Focusable>(e)
        && f.layer != 1
    {
        f.layer = 1;
    }
    for c in children(world, e) {
        raise(world, c);
    }
}

fn children(world: &World, e: Entity) -> Vec<Entity> {
    world.get::<Children>(e).map(|c| c.to_vec()).unwrap_or_default()
}

/// Qué clase de pieza es. Un texto no se puede convertir en una foto: ahí sí hay que cambiarla.
fn kind(world: &World, e: Entity) -> [bool; 5] {
    let e = world.entity(e);
    [e.contains::<Text>(), e.contains::<ImageNode>(), e.contains::<Glint>(), e.contains::<WorldLabel>(), e.contains::<Spring>()]
}

/// Su caja, si se coloca a mano: dos piezas en el mismo rectángulo son la misma.
fn frame(world: &World, e: Entity) -> Option<[Val; 4]> {
    let n = world.get::<Node>(e)?;
    let placed = n.position_type == PositionType::Absolute && [n.left, n.top].iter().all(|v| *v != Val::Auto);
    (placed && world.get::<WorldLabel>(e).is_none()).then_some([n.left, n.top, n.width, n.height])
}

/// Empareja cada pieza nueva con la que ya había: por su nombre; si no lo tiene, por su
/// rectángulo y, si no, por orden entre las de su clase.
fn pair(world: &World, before: &[Entity], after: &[Entity]) -> Vec<Option<Entity>> {
    let mut free = before.to_vec();
    let mut out = vec![None; after.len()];
    let key = |e: Entity| world.get::<Keyed>(e).copied();
    let rules: [&dyn Fn(Entity, Entity) -> bool; 3] = [
        &|_, b| key(b).is_some(),
        &|a, b| frame(world, b).is_some() && frame(world, a) == frame(world, b),
        &|_, _| true,
    ];
    for same in rules {
        for (slot, &b) in out.iter_mut().zip(after).filter(|(s, _)| s.is_none()) {
            if let Some(k) = free.iter().position(|&a| key(a) == key(b) && kind(world, a) == kind(world, b) && same(a, b)) {
                *slot = Some(free.remove(k));
            }
        }
    }
    out
}

fn merge(world: &mut World, old: Entity, new: Entity) {
    retouch(world, old, new);
    let (before, after) = (children(world, old), children(world, new));
    if before.is_empty() && after.is_empty() {
        return;
    }
    let pairs = pair(world, &before, &after);
    for &a in before.iter().filter(|a| !pairs.contains(&Some(**a))) {
        world.despawn(a);
    }
    let mut now = Vec::with_capacity(after.len());
    for (&b, a) in after.iter().zip(pairs) {
        if let Some(a) = a {
            merge(world, a, b);
        } else {
            // Hay que soltarla antes de su árbol, o desaparecería con él.
            world.entity_mut(b).remove::<ChildOf>();
        }
        now.push(a.unwrap_or(b));
    }
    if children(world, old) != now {
        world.entity_mut(old).replace_children(&now);
    }
}

/// Copia un componente solo si ha cambiado: así no se vuelve a maquetar lo que sigue igual.
fn copy<C: Component<Mutability = Mutable> + Clone>(world: &mut World, old: Entity, new: Entity, same: impl Fn(&C, &C) -> bool) {
    match (world.get::<C>(new).cloned(), world.get_mut::<C>(old)) {
        (Some(n), Some(mut o)) => {
            if !same(&o, &n) {
                *o = n;
            }
        }
        (Some(n), None) => {
            world.entity_mut(old).insert(n);
        }
        (None, Some(_)) => {
            world.entity_mut(old).remove::<C>();
        }
        (None, None) => {}
    }
}

/// Todo lo que las piezas de `widgets.rs` pueden llevar puesto.
fn retouch(world: &mut World, old: Entity, new: Entity) {
    macro_rules! equal {
        ($($c:ty),+) => { $( copy::<$c>(world, old, new, |a, b| a == b); )+ };
    }
    if world.get::<WorldLabel>(new).is_some() {
        // El sitio de un rótulo lo decide la cámara, no la maqueta.
        let at = world.get::<Node>(old).map(|n| (n.left, n.top));
        if let (Some((left, top)), Some(mut n)) = (at, world.get_mut::<Node>(new)) {
            (n.left, n.top) = (left, top);
        }
    }
    // Quien cambia de puesto no aparece de golpe en el otro: se desliza.
    if world.get::<Keyed>(new).is_some()
        && let (Some(a), Some(b)) = (frame(world, old), frame(world, new))
        && let ([Val::Px(ax), Val::Px(ay), ..], [Val::Px(bx), Val::Px(by), ..]) = (a, b)
        && (ax, ay) != (bx, by)
    {
        let rest = world.get::<Glide>(old).map_or(Vec2::ZERO, |g| g.0) + Vec2::new(ax - bx, ay - by);
        world.entity_mut(old).insert(Glide(rest));
        if let Some(mut t) = world.get_mut::<UiTransform>(old) {
            t.translation = Val2::px(rest.x, rest.y);
        }
    }
    if let (Some(a), Some(b)) = (world.get::<Tally>(old), world.get::<Tally>(new).cloned())
        && *a != b
    {
        world.entity_mut(old).insert(b);
        if let Some(mut s) = world.get_mut::<Spring>(old) {
            s.nudge();
        }
    }
    equal!(Node, BackgroundColor, BorderColor, BorderGradient, BoxShadow, TextColor, TextFont, TextShadow, LineHeight, ZIndex, WorldLabel);
    copy::<TextLayout>(world, old, new, |a, b| a.justify == b.justify && a.linebreak == b.linebreak);
    copy::<Text>(world, old, new, |a, b| a.0 == b.0);
    copy::<ImageNode>(world, old, new, |a, b| a.image == b.image && a.rect == b.rect && a.color == b.color);
    copy::<Focusable>(world, old, new, |a, b| a.action == b.action && a.mouse == b.mouse);
    if world.get::<Glint>(new).is_none() {
        // El destello pinta su propio fondo.
        equal!(BackgroundGradient);
    }
    // Un botón que se enciende o se apaga.
    match (world.get::<Interaction>(old).is_some(), world.get::<Interaction>(new).is_some()) {
        (false, true) => {
            world.entity_mut(old).insert(Interaction::None);
        }
        (true, false) => {
            world.entity_mut(old).remove::<Interaction>();
        }
        _ => {}
    }
    // De la postura, la escala es cosa del muelle.
    if world.get::<Glide>(old).is_none()
        && let Some(n) = world.get::<UiTransform>(new).copied()
        && let Some(mut o) = world.get_mut::<UiTransform>(old)
        && (o.rotation, o.translation) != (n.rotation, n.translation)
    {
        (o.rotation, o.translation) = (n.rotation, n.translation);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::Overlay;
    use crate::ui::UiAction;
    use crate::ui::widgets::*;

    fn tree(world: &mut World, body: impl Fn(&mut Ui)) -> Entity {
        let mut q = bevy::ecs::world::CommandQueue::default();
        let e = Commands::new(&mut q, world).spawn(Node::default()).with_children(|p| body(p)).id();
        q.apply(world);
        e
    }

    fn all(world: &World, e: Entity) -> Vec<Entity> {
        children(world, e).into_iter().flat_map(|c| [vec![c], all(world, c)].concat()).collect()
    }

    #[test]
    fn only_what_changes_is_touched() {
        let mut world = World::new();
        let make = |text: &'static str, on: bool, extra: usize| {
            move |p: &mut Ui| {
                btn(text, PINK, UiAction::Open(Overlay::Pause), at(0.0, 0.0, 100.0, 50.0)).enabled(on).spawn(p);
                (0..extra).for_each(|i| label(p, i.to_string(), 20.0, INK));
            }
        };
        let old = tree(&mut world, make("Uno", true, 2));
        let before = all(&world, old);
        let new = tree(&mut world, make("Dos", false, 3));
        let mut q = bevy::ecs::world::CommandQueue::default();
        morph(&mut Commands::new(&mut q, &world), old, new);
        q.apply(&mut world);
        let now = all(&world, old);
        assert_eq!(now[..before.len()], before[..], "las piezas siguen siendo las mismas");
        assert!(now.iter().all(|e| world.get_entity(*e).is_ok()), "lo que llega se queda");
        assert_eq!(now.len(), before.len() + 1);
        assert!(world.get_entity(new).is_err());
        let texts: Vec<&str> = now.iter().filter_map(|e| world.get::<Text>(*e)).map(|t| t.0.as_str()).collect();
        assert_eq!(texts, ["Dos", "0", "1", "2"]);
        assert!(world.get::<Focusable>(now[0]).is_none() && world.get::<Interaction>(now[0]).is_none());
    }

    fn redo(world: &mut World, old: Entity, body: impl Fn(&mut Ui)) {
        let new = tree(world, body);
        let mut q = bevy::ecs::world::CommandQueue::default();
        morph(&mut Commands::new(&mut q, world), old, new);
        q.apply(world);
    }

    /// Un aviso que aparece en medio no cambia a los demás, y quien cambia de puesto se lleva
    /// su fila puesta.
    #[test]
    fn pieces_are_recognised_wherever_they_are() {
        let mut world = World::new();
        let make = |notice: bool, order: [usize; 3]| {
            move |p: &mut Ui| {
                p.spawn(at(0.0, 0.0, 90.0, 30.0));
                if notice {
                    p.spawn(at(0.0, 300.0, 90.0, 30.0));
                }
                p.spawn(at(200.0, 0.0, 90.0, 200.0)).with_children(|p| {
                    for (k, i) in order.into_iter().enumerate() {
                        p.spawn((Keyed("fila", i), at(0.0, 40.0 * k as f32, 90.0, 40.0)));
                    }
                });
            }
        };
        let old = tree(&mut world, make(false, [0, 1, 2]));
        let before = all(&world, old);
        redo(&mut world, old, make(true, [2, 0, 1]));
        let now = all(&world, old);
        assert_eq!((now.len(), now[0], now[2]), (6, before[0], before[1]));
        assert_eq!(now[3..], [before[4], before[2], before[3]]);
        assert_eq!(world.get::<Node>(before[4]).unwrap().top, px(0.0));
        assert_eq!(world.get::<Glide>(before[4]).unwrap().0, Vec2::new(0.0, 80.0));
        redo(&mut world, old, make(false, [2, 0, 1]));
        assert_eq!(all(&world, old), [before[0], before[1], before[4], before[2], before[3]]);
    }

    /// Los puntos dan un bote solo si cambian, y siguen siendo la misma pieza.
    #[test]
    fn only_a_new_figure_bounces() {
        let mut world = World::new();
        let make = |a: u32, b: u32| move |p: &mut Ui| {
            for v in [a, b] {
                p.spawn((Tally(v.to_string()), Node::default())).with_children(|p| label(p, v.to_string(), 20.0, INK));
            }
        };
        let old = tree(&mut world, make(3, 5));
        let before = all(&world, old);
        redo(&mut world, old, make(3, 6));
        assert_eq!(all(&world, old), before);
        let moving = [0, 2].map(|k| world.get::<Spring>(before[k]).unwrap().moving());
        assert_eq!(moving, [false, true]);
    }
}
