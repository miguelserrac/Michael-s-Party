//! Catálogo de modos y de los 25 minijuegos del roadmap: textos, duración y estado.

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
            title, minutes, players, range, text, playable: self == Mode::Island,
        };
        const PARTY: (&str, (usize, usize)) = ("De 1 a 8 jugadores", (1, 8));
        const PAIR: (&str, (usize, usize)) = ("1 o 2 jugadores", (1, 2));
        const HOME: (&str, (usize, usize)) = ("De 2 a 8 jugadores", (2, 8));
        match self {
            Mode::Island => m("Isla Aventura", "20", PARTY.0, PARTY.1,
                "¿Quién llegará primero a la cima dorada? ¡Gana minijuegos para conseguir mejores dados y corona la isla antes que nadie!"),
            Mode::WorldTour => m("Gira mundial", "45", PARTY.0, PARTY.1,
                "¡Da la vuelta al mundo y colecciona fotos de recuerdo de cada destino que visites!"),
            Mode::ColorTrio => m("Trío de colores", "25", PARTY.0, PARTY.1,
                "Intercambia avatares hasta formar dos líneas de tres vestidos del mismo color."),
            Mode::LuckyWheel => m("La rueda de la suerte", "25", PARTY.0, PARTY.1,
                "¡Gira la rueda, arrasa en los minijuegos y llévate el mayor botín de monedas!"),
            Mode::Bingo => m("El bingo", "15", PARTY.0, PARTY.1,
                "Un bingo muy particular: en lugar de números, ¡salen las caras de vuestros avatares!"),
            Mode::Friendship => m("Test de la amistad", "5", "2 jugadores", (2, 2),
                "Responded a la vez y sin mirar. ¿De verdad os conocéis tan bien como creéis?"),
            Mode::BalanceBoat => m("Barco balancín", "10", PAIR.0, PAIR.1,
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Category {
    FreeForAll,
    OneVsMany,
    Teams,
    Duel,
    Luck,
}

impl Category {
    pub const ALL: [Category; 5] = [
        Category::FreeForAll, Category::OneVsMany, Category::Teams, Category::Duel, Category::Luck,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Category::FreeForAll => "Todos contra todos",
            Category::OneVsMany => "1 contra todos",
            Category::Teams => "Por equipos",
            Category::Duel => "1 contra 1",
            Category::Luck => "Azar",
        }
    }
}

pub struct MinigameEntry {
    pub title: &'static str,
    pub category: Category,
    /// `Some` si ya se puede jugar.
    pub id: Option<MinigameId>,
}

/// Roadmap oficial de minijuegos. Al implementar uno basta con darle su `MinigameId`.
pub const MINIGAMES: [MinigameEntry; 25] = {
    use Category::*;
    const fn e(title: &'static str, category: Category) -> MinigameEntry {
        MinigameEntry { title, category, id: None }
    }
    const fn ready(title: &'static str, category: Category, id: MinigameId) -> MinigameEntry {
        MinigameEntry { title, category, id: Some(id) }
    }
    [
        ready("Barriles", FreeForAll, MinigameId::Barrels),
        ready("Cuenta mental", FreeForAll, MinigameId::MentalCount),
        ready("Ring sísmico", FreeForAll, MinigameId::SeismicRing),
        e("Cortar verduras", FreeForAll),
        e("Dormir al bebé", FreeForAll),
        e("Torre de regalos", FreeForAll),
        e("Trineo de pingüinos", FreeForAll),
        e("Feria de vaqueros", FreeForAll),
        e("Balance", FreeForAll),
        e("Liana trepadora", FreeForAll),
        e("Fotografía perfecta", FreeForAll),
        e("Simón dice", FreeForAll),
        e("Pasajeros al tren", FreeForAll),
        e("El gigante dormilón", OneVsMany),
        e("Lluvia de sandías", OneVsMany),
        e("El faro vigilante", OneVsMany),
        e("Remo a dos bandas", Teams),
        e("Sube la carpa", Teams),
        e("Relevos con tarta", Teams),
        e("Duelo de almohadas", Duel),
        e("Sumo de gelatina", Duel),
        e("Escaleras traicioneras", Luck),
        e("Cohetes", Luck),
        e("50/50", Luck),
        e("Número prohibido", Luck),
    ]
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roadmap_is_complete() {
        for c in Category::ALL {
            assert!(MINIGAMES.iter().any(|m| m.category == c), "{} vacía", c.label());
        }
        let ready: Vec<_> = MINIGAMES.iter().filter_map(|m| m.id).collect();
        assert_eq!(ready, MinigameId::ALL);
        assert_eq!(Mode::all().count(), 13);
        assert_eq!(Mode::all().filter(|m| m.info().playable).count(), 1);
    }
}
