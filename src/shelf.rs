//! Estanterías: lo que cuesta construir (mallas, caras, materiales) se guarda por si se vuelve a
//! pedir, y se suelta cuando ya no lo usa nadie. Así una sesión larga ocupa siempre lo mismo.
//!
//! Cada cosa se presta; mientras alguien la lleve puesta, se queda. Después espera un poco: lo de
//! la mesa aguanta mientras se juega su minijuego, para no volver a construirlo a la vuelta; lo de
//! un minijuego se suelta a los pocos segundos de salir de él, y en los menús, todo.

use std::borrow::Borrow;
use std::collections::HashMap;
use std::hash::Hash;
use std::sync::Arc;

use bevy::prelude::*;

use crate::state::Screen;

/// Segundos que aguanta algo que ya nadie usa.
pub const SPARE: f32 = 6.0;
/// Escenas que aguanta lo de la mesa en mitad de una partida: la del minijuego y la vuelta.
const SCENES: u32 = 2;

/// Lo que se puede prestar: sabe si lo tiene alguien más, aparte de las estanterías.
pub trait Lent {
    /// `shelves`, en cuántas estanterías está: los ensayos trabajan con copias de las de verdad.
    fn lent_beyond(&self, shelves: usize) -> bool;

    fn lent(&self) -> bool {
        self.lent_beyond(1)
    }
}

impl<A: Asset> Lent for Handle<A> {
    fn lent_beyond(&self, shelves: usize) -> bool {
        match self {
            Handle::Strong(h) => Arc::strong_count(h) > shelves,
            Handle::Uuid(..) => true,
        }
    }
}

impl<T: Lent, const N: usize> Lent for [T; N] {
    fn lent_beyond(&self, shelves: usize) -> bool {
        self.iter().any(|t| t.lent_beyond(shelves))
    }
}

impl<T: Lent> Lent for Vec<T> {
    fn lent_beyond(&self, shelves: usize) -> bool {
        self.iter().any(|t| t.lent_beyond(shelves))
    }
}

/// En qué momento se está.
#[derive(Resource, Clone, Copy, Default, Debug)]
pub struct Moment {
    seconds: f32,
    /// Escenas de partida montadas hasta ahora.
    scene: u32,
    playing: bool,
    /// Lejos de la mesa, en un minijuego.
    away: bool,
}

struct Kept<V> {
    what: V,
    /// La última vez que alguien lo usaba. Sin apuntar, es ahora mismo.
    seen: Option<Moment>,
    /// Se copia con la estantería, así que dice en cuántas está. Va detrás de `what`: si otro hilo
    /// está copiando a la vez, lo más que puede pasar es que parezca prestado.
    copies: Arc<()>,
    /// Alguien lo ha pedido desde que existe esta copia de la estantería.
    asked: bool,
}

impl<V: Clone> Clone for Kept<V> {
    fn clone(&self) -> Self {
        Self { what: self.what.clone(), seen: self.seen, copies: self.copies.clone(), asked: false }
    }
}

impl<V: Lent> Kept<V> {
    fn new(what: V) -> Self {
        Self { what, seen: None, copies: default(), asked: false }
    }

    fn ask(&mut self) -> V
    where
        V: Clone,
    {
        self.asked = true;
        self.what.clone()
    }

    fn lent(&self) -> bool {
        self.what.lent_beyond(Arc::strong_count(&self.copies))
    }
}

#[derive(Clone)]
pub struct Shelf<K, V>(HashMap<K, Kept<V>>);

impl<K, V> Default for Shelf<K, V> {
    fn default() -> Self {
        Self(HashMap::new())
    }
}

impl<K: Hash + Eq, V: Lent + Clone> Shelf<K, V> {
    pub fn get<Q: Hash + Eq + ?Sized>(&mut self, key: &Q) -> Option<V>
    where
        K: Borrow<Q>,
    {
        self.0.get_mut(key).map(Kept::ask)
    }

    /// Lo que haya con ese nombre; si no hay nada, se hace y se guarda.
    pub fn get_or(&mut self, key: K, make: impl FnOnce() -> V) -> V {
        self.0.entry(key).or_insert_with(|| Kept::new(make())).ask()
    }

    /// Lo que hay aquí y no en `known`.
    pub fn news(&self, known: &Self) -> Vec<(K, V)>
    where
        K: Clone,
    {
        self.0.iter().filter(|(k, _)| !known.0.contains_key(k)).map(|(k, v)| (k.clone(), v.what.clone())).collect()
    }

    /// Lo que ya estaba en `known` y se ha pedido aquí.
    pub fn reused(&self, known: &Self) -> Vec<(K, V)>
    where
        K: Clone,
    {
        self.0.iter().filter(|(k, v)| v.asked && known.0.contains_key(k)).map(|(k, v)| (k.clone(), v.what.clone())).collect()
    }

    /// Devuelve a su sitio lo que se tenía prestado, por si entre tanto se ha soltado de aquí.
    pub fn put_back(&mut self, all: Vec<(K, V)>) -> impl Iterator<Item = V> {
        all.into_iter().map(|(k, v)| self.get_or(k, || v))
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.0.len()
    }

    /// ¿Está? Y, si está, cuenta como recién usado.
    pub fn touch(&mut self, key: &K) -> bool {
        self.0.get_mut(key).map(|k| k.seen = None).is_some()
    }

    pub fn each(&mut self, f: impl Fn(&K, &mut V)) {
        self.0.iter_mut().for_each(|(k, v)| f(k, &mut v.what));
    }

    pub fn drop_if(&mut self, f: impl Fn(&K) -> bool) {
        self.0.retain(|k, _| !f(k));
    }

    /// Suelta ya esto, si no lo está usando nadie.
    pub fn discard(&mut self, key: &K) {
        if self.0.get(key).is_some_and(|k| !k.lent()) {
            self.0.remove(key);
        }
    }

    /// Suelta lo que no usa nadie, y dice qué. En mitad de una partida, lo que salió en la mesa se
    /// queda por si se vuelve a ella; lo de un minijuego, solo hasta salir de él.
    pub fn sweep(&mut self, now: Moment) -> Vec<K> {
        let gone = self.0.extract_if(|_, k| {
            if k.lent() {
                k.seen = None;
            }
            let seen = k.seen.get_or_insert(now);
            let wait = if seen.away { 0 } else { SCENES };
            now.seconds - seen.seconds >= SPARE && !(now.playing && now.scene - seen.scene <= wait)
        });
        gone.map(|g| g.0).collect()
    }
}

pub fn plugin(app: &mut App) {
    app.init_resource::<Moment>().add_systems(Update, tick);
}

fn tick(time: Res<Time<Real>>, screen: Res<State<Screen>>, mut now: ResMut<Moment>, mut last: Local<Option<Screen>>) {
    now.seconds = time.elapsed_secs();
    let screen = *screen.get();
    if last.replace(screen) != Some(screen) {
        now.playing = screen.in_game();
        now.away = screen == Screen::Minigame;
        now.scene += u32::from(now.playing);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone)]
    struct Toy(Arc<()>);

    impl Lent for Toy {
        fn lent_beyond(&self, shelves: usize) -> bool {
            Arc::strong_count(&self.0) > shelves
        }
    }

    /// Un ensayo trabaja con una copia de las estanterías: eso no es usar lo que hay en ellas.
    #[test]
    fn a_copy_of_the_shelf_does_not_count_as_a_loan() {
        let mut s: Shelf<u8, Toy> = default();
        let (kept, _) = (s.get_or(1, || Toy(Arc::new(()))), s.get_or(2, || Toy(Arc::new(()))));
        let (mut copy, known) = (s.clone(), s.clone());
        s.sweep(at(0.0, 1, false));
        assert_eq!(s.sweep(at(7.0, 1, false)), [2]);
        // Lo que se lleva puesto sí, lo lleve quien lo lleve.
        drop(kept);
        let taken = copy.get(&1);
        assert!(s.sweep(at(20.0, 1, false)).is_empty() && s.sweep(at(40.0, 1, false)).is_empty());
        drop(taken);
        s.sweep(at(41.0, 1, false));
        assert_eq!(s.sweep(at(50.0, 1, false)), [1]);
        assert!(copy.get(&1).is_some());
        // Y de la copia se sabe qué se ha pedido: solo eso hay que guardarle.
        assert_eq!(copy.reused(&known).len(), 1);
    }

    /// En una partida, las escenas pares son minijuegos.
    fn at(seconds: f32, scene: u32, playing: bool) -> Moment {
        Moment { seconds, scene, playing, away: playing && scene.is_multiple_of(2) }
    }

    #[test]
    fn unused_things_are_let_go_and_used_ones_stay() {
        let mut s: Shelf<u8, Toy> = default();
        let make = || Toy(Arc::new(()));
        // La mesa y el minijuego, en una partida: en uso, no hay reloj que valga.
        let table = s.get_or(1, make);
        s.sweep(at(0.0, 1, true));
        s.sweep(at(900.0, 1, true));
        assert_eq!(s.len(), 1);
        // Algo que en la mesa sale de vez en cuando no se suelta entre una vez y otra.
        drop(s.get_or(4, make));
        s.sweep(at(900.0, 1, true));
        assert!(s.sweep(at(950.0, 1, true)).is_empty());
        // Se va a un minijuego larguísimo: la mesa espera.
        drop(table);
        let game = s.get_or(2, make);
        s.sweep(at(951.0, 2, true));
        s.sweep(at(1900.0, 2, true));
        assert_eq!(s.len(), 3);
        // Se vuelve a la mesa: lo del minijuego se suelta enseguida, pero no de golpe.
        let table = s.get_or(1, || panic!("la mesa estaba guardada"));
        drop(game);
        assert!(s.sweep(at(1901.0, 3, true)).is_empty());
        assert_eq!(s.sweep(at(1907.0, 3, true)), [2]);
        assert!(s.get(&1).is_some() && s.get(&4).is_some());
        // Lo que no ha vuelto a salir en la mesa no se guarda siempre.
        assert_eq!(s.sweep(at(1950.0, 4, true)), [4]);
        // En los menús se suelta todo.
        drop(table);
        s.sweep(at(1958.0, 5, false));
        assert_eq!(s.len(), 0);
        s.get_or(3, make);
        s.sweep(at(1958.0, 5, false));
        s.sweep(at(1960.0, 5, false));
        assert_eq!(s.len(), 1);
        s.sweep(at(1965.0, 5, false));
        assert_eq!(s.len(), 0);
    }
}
