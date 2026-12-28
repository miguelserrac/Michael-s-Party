//! Catálogo de modos y de minijuegos: textos, duración, categorías y lo que está por llegar.

use crate::minigames::MinigameId;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Mode {
    Island,
    WorldTour,
    ColorTrio,
    LuckyWheel,
    Bingo,
    Friendship,
    BalanceBoat,
    Pairs,
    OddPets,
    HideSeek,
    ExplosivePhone,
    PassBomb,
    Protagonist,
}

pub struct ModeInfo {
    pub title: &'static str,
    pub minutes: &'static str,
    pub players: &'static str,
    /// Rango de jugadores, para dibujar los iconos y recomendar.
    pub range: (usize, usize),
    pub text: &'static str,
    pub playable: bool,
}

impl Mode {
    pub const PARTY: [Mode; 5] = [Mode::Island, Mode::WorldTour, Mode::ColorTrio, Mode::LuckyWheel, Mode::Bingo];
    pub const PAIR: [Mode; 3] = [Mode::Friendship, Mode::BalanceBoat, Mode::Pairs];
    pub const HOME: [Mode; 5] = [Mode::OddPets, Mode::HideSeek, Mode::ExplosivePhone, Mode::PassBomb, Mode::Protagonist];

    pub fn all() -> impl Iterator<Item = Mode> {
        Self::PARTY.into_iter().chain(Self::PAIR).chain(Self::HOME)
    }

    pub fn info(self) -> ModeInfo {
        let m = |title, minutes, players, range, text| ModeInfo {
            title, minutes, players, range, text, playable: !Self::HOME.contains(&self),
        };
        const PARTY: (&str, (usize, usize)) = ("De 1 a 8 jugadores", (1, 8));
        const RIVALS: (&str, (usize, usize)) = ("De 2 a 8 jugadores", (2, 8));
        const PAIR: (&str, (usize, usize)) = ("1 o 2 jugadores", (1, 2));
        const HOME: (&str, (usize, usize)) = ("De 2 a 8 jugadores", (2, 8));
        match self {
            Mode::Island => m("Isla Aventura", "45", PARTY.0, PARTY.1,
                "¿Quién llegará primero a la cima dorada? ¡Gana minijuegos para conseguir mejores dados y corona la isla antes que nadie!"),
            Mode::WorldTour => m("Gira mundial", "60", RIVALS.0, RIVALS.1,
                "¡Da la vuelta al mundo y colecciona fotos de recuerdo de cada destino que visites!"),
            Mode::ColorTrio => m("Trío de colores", "40", RIVALS.0, RIVALS.1,
                "Intercambia avatares hasta formar dos líneas de tres vestidos del mismo color."),
            Mode::LuckyWheel => m("La rueda de la suerte", "40", RIVALS.0, RIVALS.1,
                "¡Gira la rueda, arrasa en los minijuegos y llévate el mayor botín de medallas!"),
            Mode::Bingo => m("El bingo", "15", RIVALS.0, RIVALS.1,
                "Un bingo muy particular: en lugar de números, ¡salen las caras de vuestros avatares!"),
            Mode::Friendship => m("Test de la amistad", "5", "2 jugadores", (2, 2),
                "Responded a la vez y sin mirar. ¿De verdad os conocéis tan bien como creéis?"),
            Mode::BalanceBoat => m("Barco balancín", "5-15", PAIR.0, PAIR.1,
                "Colocad a toda la tripulación en equilibrio sobre el mástil sin que nadie acabe en el agua."),
            Mode::Pairs => m("Emparejados", "15", PAIR.0, PAIR.1,
                "Pon a prueba tu memoria y reúne parejas de avatares del mismo color."),
            Mode::OddPets => m("Extrañas mascotas", "10", HOME.0, HOME.1,
                "Cada móvil se convierte en un animalito con mucho carácter. ¡Cuídalo mejor que nadie!"),
            Mode::HideSeek => m("El escondite", "10", HOME.0, HOME.1,
                "Esconded los móviles por la habitación y seguid su sonido para encontrarlos."),
            Mode::ExplosivePhone => m("El mando explosivo", "5", HOME.0, HOME.1,
                "Pasaos el móvil con muchísimo cuidado: si lo mueves demasiado… ¡bum!"),
            Mode::PassBomb => m("Pasa la bomba", "5", HOME.0, HOME.1,
                "Responde rápido y pasa la bomba al siguiente antes de que se acabe la mecha."),
            Mode::Protagonist => m("Tú eres el protagonista", "15", "De 3 a 8 jugadores", (3, 8),
                "Todas las preguntas tratan sobre uno de vosotros. ¿Quién conoce mejor al protagonista?"),
        }
    }
}

/// Pestañas del menú «Minijuegos», según cómo se reparte la gente. Cada minijuego pertenece a
/// una sola, además de `All`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Filter {
    All,
    /// Todos contra todos.
    Everyone,
    /// Uno contra el resto.
    OneVsAll,
    /// Rojo contra azul.
    Teams,
    /// Dos se baten y los demás animan.
    Duels,
    /// Dos en el mismo bando: se llevan un rango de A a D.
    Coop,
}

impl Filter {
    pub const ALL: [Filter; 6] = [Filter::All, Filter::Everyone, Filter::OneVsAll, Filter::Teams, Filter::Duels, Filter::Coop];

    pub fn label(self) -> String {
        let name = match self {
            Filter::All => "Todos",
            Filter::Everyone => "Todos contra todos",
            Filter::OneVsAll => "1 contra Todos",
            Filter::Teams => "Por Equipos",
            Filter::Duels => "Duelos 1v1",
            Filter::Coop => "Cooperativos",
        };
        format!("{name} ({})", self.games().count())
    }

    pub fn games(self) -> impl Iterator<Item = MinigameId> {
        MinigameId::ALL.into_iter().filter(move |m| self == Filter::All || m.family() == self)
    }

    /// Lo que llegará en próximas versiones.
    pub fn soon(self) -> impl Iterator<Item = &'static str> {
        SOON.into_iter().filter(move |s| self == Filter::All || s.1 == self).map(|s| s.0)
    }
}

/// Minijuegos decididos que aún no se pueden jugar. Al implementar uno, sale de aquí y entra en
/// `MinigameId`.
pub const SOON: [(&str, Filter); 5] = [
    ("El gigante dormilón", Filter::OneVsAll),
    ("Sube la carpa", Filter::Teams),
    ("Relevos con tarta", Filter::Teams),
    ("Duelo de almohadas", Filter::Duels),
    ("Sumo de gelatina", Filter::Duels),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_is_complete() {
        assert_eq!(MinigameId::ALL.len(), 62);
        let labels = Filter::ALL.map(|f| f.label());
        assert_eq!(labels, ["Todos (62)", "Todos contra todos (33)", "1 contra Todos (8)", "Por Equipos (6)", "Duelos 1v1 (7)", "Cooperativos (8)"]);
        // Las demás pestañas se reparten todos, sin repetir ninguno.
        let split: Vec<_> = Filter::ALL[1..].iter().flat_map(|f| f.games()).collect();
        assert_eq!(split.len(), 62);
        assert!(MinigameId::ALL.iter().all(|m| split.contains(m)));
        // Nada figura a la vez como listo y como pendiente.
        assert!(MinigameId::ALL.iter().all(|m| SOON.iter().all(|s| s.0 != m.info().title)));
        assert_eq!(Mode::all().count(), 13);
        assert_eq!(Mode::all().filter(|m| m.info().playable).count(), 8);
    }
}
