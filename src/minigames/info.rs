//! Ficha de cada minijuego: textos, categoría, marca que se guarda, ambiente y mando.

use crate::catalog::Filter;
use crate::network::{Choice, Pad, PhoneView};
use crate::sky::Look;

use super::{decimal, play_view};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum MinigameId {
    #[default]
    Barrels,
    MentalCount,
    SeismicRing,
    ChopVeggies,
    RockBaby,
    GiftTower,
    BalanceBall,
    PenguinSled,
    CowboyGallery,
    VineClimb,
    ButtonMash,
    ColorFlash,
    PerfectPhoto,
    SimonSays,
    TrainCount,
    StrategySteps,
    RocketPick,
    FiftyFifty,
    ForbiddenNumber,
}

pub struct Info {
    pub title: &'static str,
    /// Una frase para el catálogo.
    pub text: &'static str,
    /// Objetivo y reglas, en dos o tres frases.
    pub rules: &'static str,
    /// Cómo se maneja con el móvil, en una frase.
    pub how: &'static str,
    /// Y con el teclado o el ratón.
    pub pc: &'static str,
    /// Rótulo del botón del móvil.
    pub button: &'static str,
}

/// Unidad de la mejor marca de un minijuego.
#[derive(Clone, Copy, Debug)]
pub struct Mark {
    one: &'static str,
    many: &'static str,
    digits: usize,
    /// Menos es mejor.
    pub lower: bool,
}

impl Mark {
    pub fn format(&self, v: f32) -> String {
        let unit = if v == 1.0 { self.one } else { self.many };
        format!("{} {unit}", decimal(v, self.digits))
    }
}

/// Colores de los cuatro botones, en su orden: rojo, azul, verde y amarillo.
pub const FOUR: [&str; 4] = ["#f5464f", "#2f9bff", "#35c065", "#ffc928"];

impl MinigameId {

    /// Orden del menú y de la hoja de ruta.
    pub const ALL: [MinigameId; 19] = {
        use MinigameId::*;
        [
            Barrels, MentalCount, SeismicRing, ChopVeggies, RockBaby, GiftTower, BalanceBall, PenguinSled, CowboyGallery, VineClimb,
            ButtonMash, ColorFlash, PerfectPhoto, SimonSays, TrainCount, StrategySteps, RocketPick, FiftyFifty, ForbiddenNumber,
        ]
    };

    /// Nombre con el que se guarda en `records.json`: no debe cambiar nunca.
    pub fn slug(self) -> &'static str {
        match self {
            MinigameId::Barrels => "barrels",
            MinigameId::MentalCount => "mental_count",
            MinigameId::SeismicRing => "seismic_ring",
            MinigameId::ChopVeggies => "chop_veggies",
            MinigameId::RockBaby => "rock_baby",
            MinigameId::GiftTower => "gift_tower",
            MinigameId::BalanceBall => "balance_ball",
            MinigameId::PenguinSled => "penguin_sled",
            MinigameId::CowboyGallery => "cowboy_gallery",
            MinigameId::VineClimb => "vine_climb",
            MinigameId::ButtonMash => "button_mash",
            MinigameId::ColorFlash => "color_flash",
            MinigameId::PerfectPhoto => "perfect_photo",
            MinigameId::SimonSays => "simon_says",
            MinigameId::TrainCount => "train_count",
            MinigameId::StrategySteps => "strategy_steps",
            MinigameId::RocketPick => "rocket_pick",
            MinigameId::FiftyFifty => "fifty_fifty",
            MinigameId::ForbiddenNumber => "forbidden_number",
        }
    }

    pub fn family(self) -> Filter {
        use MinigameId::*;
        match self {
            ChopVeggies | RockBaby | GiftTower | BalanceBall => Filter::Sensors,
            Barrels | SeismicRing | PenguinSled | CowboyGallery | VineClimb | ButtonMash | ColorFlash => Filter::Skill,
            MentalCount | PerfectPhoto | SimonSays | TrainCount => Filter::Memory,
            StrategySteps | RocketPick | FiftyFifty | ForbiddenNumber => Filter::Luck,
        }
    }

    /// Con uno solo no hay con quién coincidir ni a quién ganar.
    pub fn min_players(self) -> usize {
        match self {
            MinigameId::StrategySteps | MinigameId::RocketPick | MinigameId::ForbiddenNumber => 2,
            _ => 1,
        }
    }

    pub fn mark(self) -> Mark {
        let m = |one, many, digits, lower| Mark { one, many, digits, lower };
        match self {
            MinigameId::Barrels => m("cm", "cm", 1, true),
            MinigameId::MentalCount => m("s de error", "s de error", 2, true),
            MinigameId::SeismicRing | MinigameId::GiftTower => m("s", "s", 1, false),
            MinigameId::PenguinSled => m("m", "m", 2, true),
            MinigameId::CowboyGallery => m("punto", "puntos", 0, false),
            MinigameId::PerfectPhoto => m("sonrisa", "sonrisas", 0, false),
            MinigameId::SimonSays | MinigameId::ForbiddenNumber => m("ronda", "rondas", 0, false),
            MinigameId::TrainCount => m("de error", "de error", 0, true),
            MinigameId::StrategySteps => m("ronda", "rondas", 0, true),
            MinigameId::RocketPick => m("km", "km", 0, false),
            MinigameId::FiftyFifty => m("vida", "vidas", 0, false),
            _ => m("s", "s", 2, true),
        }
    }

    pub fn look(self) -> Look {
        match self {
            MinigameId::MentalCount => Look::MENU,
            MinigameId::ChopVeggies | MinigameId::PerfectPhoto => Look::INDOOR,
            MinigameId::RockBaby => Look::NIGHT,
            MinigameId::PenguinSled => Look::ARCTIC,
            MinigameId::CowboyGallery | MinigameId::TrainCount => Look::SUNSET,
            MinigameId::VineClimb => Look::JUNGLE,
            MinigameId::ColorFlash | MinigameId::SimonSays | MinigameId::ForbiddenNumber => Look::STAGE,
            _ => Look::DAY,
        }
    }

    /// Mando que se enseña, apagado, durante la cuenta atrás: así cada cual coloca los dedos.
    pub fn resting_view(self) -> PhoneView {
        let info = self.info();
        let pad = match self {
            MinigameId::ChopVeggies | MinigameId::RockBaby => Pad::Shake { rhythm: None },
            MinigameId::GiftTower => Pad::Tilt { flat: true },
            MinigameId::BalanceBall => Pad::Tilt { flat: false },
            MinigameId::CowboyGallery => Pad::Targets { cols: 3, holes: vec![0; 9] },
            MinigameId::VineClimb => Pad::Sides,
            MinigameId::ButtonMash => Pad::Mash { label: info.button.into() },
            MinigameId::ColorFlash | MinigameId::SimonSays => Pad::Colors { lit: None },
            MinigameId::StrategySteps => Pad::Secret { options: ["1", "3", "5"].map(|t| Choice::new(t, "#c98a3c")).into(), picked: None },
            MinigameId::FiftyFifty => Pad::Secret { options: vec![Choice::new("Rojo", FOUR[0]), Choice::new("Azul", FOUR[1])], picked: None },
            // Las opciones dependen de cuántos juegan: salen al empezar.
            _ => return play_view(self, info.how, false),
        };
        PhoneView::Pad { title: info.title.into(), text: info.how.into(), enabled: false, pad }
    }

    /// Personas que caben ante un mismo teclado. Los mandos de varias teclas no dan para más.
    pub fn keyboard_seats(self) -> usize {
        match self.resting_view() {
            PhoneView::Pad { pad: Pad::Targets { .. }, .. } => 1,
            PhoneView::Pad { pad: Pad::Colors { .. } | Pad::Sides | Pad::Tilt { .. }, .. } => 2,
            _ => 8,
        }
    }

    pub fn info(self) -> Info {
        const ONE_KEY: &str = "Lo mismo, con la tecla que sale en tu ficha. El jugador 1, con Espacio o un clic.";
        const SECRET: &str = "Teclas 1, 2, 3… o haz clic en tu opción. También puedes ir pasando con tu tecla.";
        match self {
            MinigameId::Barrels => Info {
                title: "Barriles",
                text: "¡Te cae un barril encima! Frénalo lo más cerca posible de tu cabeza… sin que te aplaste.",
                rules: "Tu barril cae de golpe. Frénalo lo más cerca posible de tu cabeza, pero si te aplasta no puntúas. Son 3 rondas: cuanto más apures, más puntos.",
                how: "Pulsa una sola vez para frenar tu barril.",
                pc: ONE_KEY,
                button: "¡PARA!",
            },
            MinigameId::MentalCount => Info {
                title: "Cuenta mental",
                text: "El reloj se esconde a los dos segundos. ¿Sabrás clavar el tiempo contando mentalmente?",
                rules: "Sale un tiempo objetivo y el reloj se pone en marcha, pero a los dos segundos lo tapan las nubes. Sigue contando de cabeza: gana quien más se acerque.",
                how: "Pulsa una sola vez cuando creas que se ha cumplido el tiempo.",
                pc: ONE_KEY,
                button: "¡AHORA!",
            },
            MinigameId::SeismicRing => Info {
                title: "Ring sísmico",
                text: "Salta las ondas de los demás y lanza las tuyas con un buen salto bomba. ¡El último en pie gana!",
                rules: "Cada salto bomba lanza una onda por la lona. Salta las de los demás y derriba a tus rivales con las tuyas. Quien se queda en el suelo acaba en el agua: ¡gana el último en pie!",
                how: "Un toque para saltar. Otro toque en el aire: ¡salto bomba!",
                pc: ONE_KEY,
                button: "¡SALTA!",
            },
            MinigameId::ChopVeggies => Info {
                title: "Cortar verduras",
                text: "Cuchillo en mano y a toda velocidad: gana quien deje antes su verdura en rodajas.",
                rules: "Tienes delante una verdura larguísima. Cada sacudida corta una rodaja. ¡Gana quien termine antes de cortar las 35!",
                how: "Agita el móvil sin parar, o desliza el dedo arriba y abajo muy deprisa.",
                pc: "Machaca tu tecla. El jugador 1, Espacio, un clic o flechas arriba y abajo.",
                button: "¡CORTA!",
            },
            MinigameId::RockBaby => Info {
                title: "Dormir al bebé",
                text: "Mece la cuna al ritmo de su corazón hasta que se quede frito. ¡Sin prisas!",
                rules: "Mece a tu bebé justo en cada latido. Si vas a compás, se calma y el corazón late más despacio; si no, se altera. Gana quien lo duerma antes.",
                how: "Mece el móvil, o toca la pantalla, justo cuando lata el corazón.",
                pc: "Pulsa tu tecla en cada latido. El jugador 1, con Espacio o un clic.",
                button: "¡MECE!",
            },
            MinigameId::GiftTower => Info {
                title: "Torre de regalos",
                text: "Cada vez más regalos en brazos, viento y una bici con mucha prisa. ¡Que no se caiga!",
                rules: "Lleva en equilibrio una torre de regalos que no para de crecer. Compensa las ráfagas y el paso de la bici inclinando al lado contrario. Gana quien aguante más, ¡hasta 30 segundos!",
                how: "Inclina el móvil a los lados, o arrastra la burbuja con el dedo.",
                pc: "Jugador 1: flechas, A y D, o mantén pulsado el ratón. Jugador 2: J y L.",
                button: "",
            },
            MinigameId::BalanceBall => Info {
                title: "Bola en equilibrio",
                text: "Dentro de una bola y sobre las nubes. Llega a la meta sin salirte de la pasarela.",
                rules: "Rueda por la pasarela hasta la meta. En los tramos sin barandilla, un descuido y te vas a las nubes: vuelves al último arco. ¡Gana quien cruce primero!",
                how: "Inclina el móvil hacia donde quieras rodar, o usa la palanca táctil.",
                pc: "Jugador 1: flechas, WASD o mantén pulsado el ratón. Jugador 2: IJKL.",
                button: "",
            },
            MinigameId::PenguinSled => Info {
                title: "Trineo de pingüinos",
                text: "A toda pastilla hacia el precipicio. ¿Quién se atreve a frenar más tarde?",
                rules: "Fíjate bien en el recorrido: verás el glaciar desde el borde hasta la salida. Luego frena una sola vez, que sobre hielo se patina. Gana quien pare más cerca del borde… sin caerse.",
                how: "Pulsa una sola vez para frenar. ¡El trineo resbala muchos metros!",
                pc: ONE_KEY,
                button: "¡FRENA!",
            },
            MinigameId::CowboyGallery => Info {
                title: "Feria de vaqueros",
                text: "Corchazos en la caseta de tiro: tumba vaqueros y ni se te ocurra darle a una princesa.",
                rules: "Por los huecos asoman vaqueros y princesas de madera. Cada vaquero suma un punto y cada princesa lo resta. ¡Quien le da primero, se lo lleva! Tienes 25 segundos.",
                how: "Toca en tu pantalla el hueco del vaquero. Es la misma cuadrícula de la tele.",
                pc: "Haz clic en el vaquero, o usa las teclas del 1 al 9.",
                button: "",
            },
            MinigameId::VineClimb => Info {
                title: "Liana trepadora",
                text: "Izquierda, derecha, izquierda… Sigue las hojas y llega el primero a la copa.",
                rules: "Cada hoja de tu liana está a un lado. Pulsa el suyo para trepar; si te equivocas, resbalas una hoja. ¡Gana quien suba las 30 antes!",
                how: "Toca la mitad izquierda o derecha, según dónde esté la siguiente hoja.",
                pc: "Jugador 1: flechas izquierda y derecha, A y D, o clic a cada lado. Jugador 2: J y L.",
                button: "",
            },
            MinigameId::ButtonMash => Info {
                title: "¡A toda mecha!",
                text: "Bombea como si no hubiera un mañana hasta que reviente tu globo gigante.",
                rules: "Cada pulsación mete aire en tu globo. Con 60 bombazos… ¡pum! Gana quien lo reviente primero.",
                how: "Pulsa el botón lo más rápido que puedas.",
                pc: "Machaca tu tecla. El jugador 1, con Espacio o un clic.",
                button: "¡BOMBEA!",
            },
            MinigameId::ColorFlash => Info {
                title: "Teclas relámpago",
                text: "Cuatro colores y uno encendido. Acierta y corre; falla y retrocede.",
                rules: "Se enciende un color: púlsalo y avanzas una baldosa. Si te equivocas, tropiezas y retrocedes otra. ¡Gana quien cruce primero la meta, a 25 baldosas!",
                how: "Toca el botón que se ilumina. Cada vez es uno distinto.",
                pc: "Jugador 1: teclas 1 (rojo), 2 (azul), 3 (verde) y 4 (amarillo). Jugador 2: 7, 8, 9 y 0.",
                button: "",
            },
            MinigameId::PerfectPhoto => Info {
                title: "Fotografía perfecta",
                text: "Siete modelos que no paran quietos y un solo disparo. ¡Patata!",
                rules: "Los siete modelos sonríen o se despistan cuando les da la gana. En 10 segundos tienes una única foto: gana quien saque más sonrisas y, si hay empate, la más rápida.",
                how: "Pulsa una sola vez, cuando más gente mire a cámara.",
                pc: ONE_KEY,
                button: "¡FOTO!",
            },
            MinigameId::SimonSays => Info {
                title: "Simón dice",
                text: "Michael baila y tú repites. Cada ronda, un paso más. ¿Hasta dónde llegas?",
                rules: "Mira la secuencia de colores de Michael y repítela en orden. Cada ronda añade un paso, y quien falla queda fuera. ¡Gana quien aguante más, hasta 10 rondas!",
                how: "Cuando te toque, pulsa los colores en el mismo orden.",
                pc: "Jugador 1: teclas 1 (rojo), 2 (azul), 3 (verde) y 4 (amarillo). Jugador 2: 7, 8, 9 y 0.",
                button: "",
            },
            MinigameId::TrainCount => Info {
                title: "Pasajeros al tren",
                text: "Pasa un tren a toda velocidad. ¿Cuánta gente iba dentro?",
                rules: "Cuenta a los pasajeros que ves por las ventanillas: van de 0 a 3 en cada vagón. Pulsa una vez por cada persona. Gana quien más se acerque al número exacto.",
                how: "Un toque por pasajero. Tu cuenta solo la ves tú.",
                pc: ONE_KEY,
                button: "¡UNO MÁS!",
            },
            MinigameId::StrategySteps => Info {
                title: "Escaleras traicioneras",
                text: "Uno, tres o cinco escalones. Si eliges lo mismo que otro, no sube nadie.",
                rules: "En cada ronda eliges en secreto 1, 3 o 5 escalones. Subes lo que hayas elegido, salvo que alguien elija lo mismo: entonces no sube ninguno. ¡Gana quien llegue antes al 17!",
                how: "Elige en tu pantalla: nadie más lo ve.",
                pc: SECRET,
                button: "",
            },
            MinigameId::RocketPick => Info {
                title: "Elegir cohetes",
                text: "Todos los cohetes despegan a la vez, pero no todos llevan el depósito lleno.",
                rules: "Elige un cohete antes de que te lo quiten. Nadie sabe cuánto combustible lleva cada uno. Despegan juntos y van cayendo: ¡gana quien llegue más alto!",
                how: "Toca el cohete que quieras. El primero que lo toca, se lo queda.",
                pc: SECRET,
                button: "",
            },
            MinigameId::FiftyFifty => Info {
                title: "50/50",
                text: "Rojo o azul. Una nube aguanta y la otra es de mentira. ¡Tres pisos y dos vidas!",
                rules: "En cada piso, elige rojo o azul. Se abren las compuertas: bajo un color hay una nube blandita y bajo el otro, nada. Cada fallo cuesta una de tus 2 vidas. Supera los 3 pisos.",
                how: "Elige color en tu pantalla antes de que acabe el tiempo.",
                pc: SECRET,
                button: "",
            },
            MinigameId::ForbiddenNumber => Info {
                title: "Número prohibido",
                text: "Elige un número que nadie más elija. Los repetidos se llevan un calambrazo.",
                rules: "En cada ronda eliges un número en secreto. Si alguien coincide contigo, ¡calambrazo! y los dos perdéis una de vuestras 3 vidas. Gana el último en pie, o quien más vidas guarde tras 6 rondas.",
                how: "Elige número en tu pantalla: nadie más lo ve.",
                pc: SECRET,
                button: "",
            },
        }
    }
}
