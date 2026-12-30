//! Ficha de cada minijuego: textos, categoría, marca que se guarda, ambiente y mando.

use bevy::prelude::Color;

use crate::catalog::Filter;
use crate::geo::hex;
use crate::network::{Choice, Pad, PhoneView, Square};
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
    BumperBalls,
    SkiJump,
    BookSquirm,
    SpotlightFight,
    ZombieTag,
    BombDetonator,
    PenguinStampede,
    SodaShake,
    HideAndPeek,
    SpotlightHunter,
    TrapRain,
    ColossalTug,
    PoseMaster,
    SuperKeeper,
    SequenceTug,
    SyncRowing,
    PizzaTower,
    JumpRope,
    MinecartPump,
    HotBombTeam,
    WildWestDuel,
    DontLook,
    LogDuel,
    DeliveryDuel,
    VaultRush,
    MoonLanding,
    RedLightGreenLight,
    PearlPlunder,
    BlindAuction,
    MeteorDodge,
    TurfPaint,
    GiantBowling,
    BridgeTraps,
    LightningPong,
    MiniBattleship,
    CoopRiverBoat,
    CoopTripleShots,
    CoopCoasterPop,
    CoopTwoLevelTemple,
    CoopColorFactory,
    CoopFlashlight,
    CoopTiltMaze,
    CoopSyncPress,
    SleepingGiant,
    RaiseTent,
    CakeRelay,
    PillowDuel,
    JellySumo,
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
    pub const ALL: [MinigameId; 67] = {
        use MinigameId::*;
        [
            Barrels, MentalCount, SeismicRing, ChopVeggies, RockBaby, GiftTower, BalanceBall, PenguinSled, CowboyGallery, VineClimb,
            ButtonMash, ColorFlash, PerfectPhoto, SimonSays, TrainCount, StrategySteps, RocketPick, FiftyFifty, ForbiddenNumber,
            BumperBalls, SkiJump, BookSquirm, SpotlightFight, ZombieTag, BombDetonator,
            PenguinStampede, SodaShake, HideAndPeek, SpotlightHunter, TrapRain, ColossalTug,
            PoseMaster, SuperKeeper, SequenceTug, SyncRowing, PizzaTower, JumpRope,
            MinecartPump, HotBombTeam, WildWestDuel, DontLook, LogDuel, DeliveryDuel,
            VaultRush,
            MoonLanding, RedLightGreenLight, PearlPlunder, BlindAuction, MeteorDodge, TurfPaint,
            GiantBowling, BridgeTraps, LightningPong, MiniBattleship,
            CoopRiverBoat, CoopTripleShots, CoopCoasterPop, CoopTwoLevelTemple, CoopColorFactory, CoopFlashlight, CoopTiltMaze, CoopSyncPress,
            SleepingGiant, RaiseTent, CakeRelay, PillowDuel, JellySumo,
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
            MinigameId::BumperBalls => "bumper_balls",
            MinigameId::SkiJump => "ski_jump",
            MinigameId::BookSquirm => "book_squirm",
            MinigameId::SpotlightFight => "spotlight_fight",
            MinigameId::ZombieTag => "zombie_tag",
            MinigameId::BombDetonator => "bomb_detonator",
            MinigameId::PenguinStampede => "penguin_stampede",
            MinigameId::SodaShake => "soda_shake",
            MinigameId::HideAndPeek => "hide_and_peek",
            MinigameId::SpotlightHunter => "spotlight_hunter",
            MinigameId::TrapRain => "trap_rain",
            MinigameId::ColossalTug => "colossal_tug",
            MinigameId::PoseMaster => "pose_master",
            MinigameId::SuperKeeper => "super_keeper",
            MinigameId::SequenceTug => "sequence_tug",
            MinigameId::SyncRowing => "sync_rowing",
            MinigameId::PizzaTower => "pizza_tower",
            MinigameId::JumpRope => "jump_rope",
            MinigameId::MinecartPump => "minecart_pump",
            MinigameId::HotBombTeam => "hot_bomb_team",
            MinigameId::WildWestDuel => "wild_west_duel",
            MinigameId::DontLook => "dont_look",
            MinigameId::LogDuel => "log_duel",
            MinigameId::DeliveryDuel => "delivery_duel",
            MinigameId::VaultRush => "vault_rush",
            MinigameId::MoonLanding => "moon_landing",
            MinigameId::RedLightGreenLight => "red_light_green_light",
            MinigameId::PearlPlunder => "pearl_plunder",
            MinigameId::BlindAuction => "blind_auction",
            MinigameId::MeteorDodge => "meteor_dodge",
            MinigameId::TurfPaint => "turf_paint",
            MinigameId::GiantBowling => "giant_bowling",
            MinigameId::BridgeTraps => "bridge_traps",
            MinigameId::LightningPong => "lightning_pong",
            MinigameId::MiniBattleship => "mini_battleship",
            MinigameId::CoopRiverBoat => "coop_river_boat",
            MinigameId::CoopTripleShots => "coop_triple_shots",
            MinigameId::CoopCoasterPop => "coop_coaster_pop",
            MinigameId::CoopTwoLevelTemple => "coop_two_level_temple",
            MinigameId::CoopColorFactory => "coop_color_factory",
            MinigameId::CoopFlashlight => "coop_flashlight",
            MinigameId::CoopTiltMaze => "coop_tilt_maze",
            MinigameId::CoopSyncPress => "coop_sync_press",
            MinigameId::SleepingGiant => "sleeping_giant",
            MinigameId::RaiseTent => "raise_tent",
            MinigameId::CakeRelay => "cake_relay",
            MinigameId::PillowDuel => "pillow_duel",
            MinigameId::JellySumo => "jelly_sumo",
        }
    }

    pub fn family(self) -> Filter {
        use MinigameId::*;
        match self {
            HideAndPeek | SpotlightHunter | TrapRain | ColossalTug | PoseMaster | SuperKeeper | GiantBowling | BridgeTraps | SleepingGiant => Filter::OneVsAll,
            SequenceTug | SyncRowing | PizzaTower | JumpRope | MinecartPump | HotBombTeam | RaiseTent | CakeRelay => Filter::Teams,
            WildWestDuel | DontLook | LogDuel | DeliveryDuel | VaultRush | LightningPong | MiniBattleship | PillowDuel | JellySumo => Filter::Duels,
            CoopRiverBoat | CoopTripleShots | CoopCoasterPop | CoopTwoLevelTemple | CoopColorFactory | CoopFlashlight | CoopTiltMaze | CoopSyncPress => Filter::Coop,
            _ => Filter::Everyone,
        }
    }

    /// Con uno solo no hay con quién coincidir ni a quién ganar.
    pub fn min_players(self) -> usize {
        match self {
            MinigameId::StrategySteps | MinigameId::RocketPick | MinigameId::ForbiddenNumber | MinigameId::BumperBalls | MinigameId::BombDetonator | MinigameId::BlindAuction | MinigameId::TurfPaint => 2,
            _ if self.family() != Filter::Everyone => 2,
            _ => 1,
        }
    }

    /// Los cooperativos son cosa de dos; en los demás cabe todo el mundo.
    pub fn max_players(self) -> usize {
        if self.family() == Filter::Coop { 2 } else { crate::state::MAX_PLAYERS }
    }

    /// Qué hace cada uno de la pareja, en dos o tres palabras.
    pub fn coop_role(self, i: usize) -> &'static str {
        let pair = match self {
            MinigameId::CoopRiverBoat => ["Remo izquierdo", "Remo derecho"],
            MinigameId::CoopTwoLevelTemple => ["Piso de arriba", "Piso de abajo"],
            MinigameId::CoopTiltMaze => ["Izquierda y derecha", "Arriba y abajo"],
            MinigameId::CoopColorFactory => ["Primeras compuertas", "Últimas compuertas"],
            _ => ["En pareja", "En pareja"],
        };
        pair[i.min(1)]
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
            MinigameId::BumperBalls => m("s en pie", "s en pie", 1, false),
            MinigameId::SkiJump => m("m", "m", 1, false),
            MinigameId::BookSquirm => m("s en pie", "s en pie", 1, false),
            MinigameId::SpotlightFight => m("punto", "puntos", 0, false),
            MinigameId::ZombieTag => m("s en pie", "s en pie", 1, false),
            MinigameId::BombDetonator => m("ronda superada", "rondas superadas", 0, false),
            MinigameId::PenguinStampede => m("s en pie", "s en pie", 1, false),
            MinigameId::SodaShake => m("m", "m", 1, false),
            MinigameId::HideAndPeek => m("descubierto", "descubiertos", 0, false),
            MinigameId::SpotlightHunter => m("s sin luz", "s sin luz", 1, false),
            MinigameId::TrapRain => m("s a bordo", "s a bordo", 1, false),
            MinigameId::ColossalTug => m("s", "s", 1, true),
            MinigameId::PoseMaster => m("pose clavada", "poses clavadas", 0, false),
            MinigameId::SuperKeeper => m("gol", "goles", 0, false),
            MinigameId::SequenceTug => m("acierto", "aciertos", 0, false),
            MinigameId::SyncRowing => m("s", "s", 1, true),
            MinigameId::PizzaTower => m("piso", "pisos", 0, false),
            MinigameId::JumpRope => m("salto", "saltos", 0, false),
            MinigameId::MinecartPump => m("s", "s", 1, true),
            MinigameId::HotBombTeam => m("devolución", "devoluciones", 0, false),
            MinigameId::WildWestDuel => m("s de reflejos", "s de reflejos", 2, true),
            MinigameId::DontLook => m("corazón", "corazones", 0, false),
            MinigameId::LogDuel => m("asalto", "asaltos", 0, false),
            MinigameId::DeliveryDuel => m("s", "s", 1, true),
            MinigameId::VaultRush => m("s", "s", 1, true),
            MinigameId::MoonLanding => m("m/s al posarse", "m/s al posarse", 2, true),
            MinigameId::RedLightGreenLight => m("s", "s", 1, true),
            MinigameId::PearlPlunder | MinigameId::BlindAuction => m("punto", "puntos", 0, false),
            MinigameId::MeteorDodge => m("s en pie", "s en pie", 1, false),
            MinigameId::TurfPaint => m("% del suelo", "% del suelo", 0, false),
            MinigameId::GiantBowling => m("bolo", "bolos", 0, false),
            MinigameId::BridgeTraps => m("s", "s", 1, true),
            MinigameId::LightningPong => m("golpe seguido", "golpes seguidos", 0, false),
            MinigameId::MiniBattleship => m("disparo", "disparos", 0, true),
            MinigameId::CoopRiverBoat | MinigameId::CoopTwoLevelTemple | MinigameId::CoopTiltMaze => m("s", "s", 1, true),
            MinigameId::CoopTripleShots => m("triple", "triples", 0, false),
            MinigameId::CoopCoasterPop => m("punto", "puntos", 0, false),
            MinigameId::CoopColorFactory => m("caja", "cajas", 0, false),
            MinigameId::CoopFlashlight => m("fantasma", "fantasmas", 0, false),
            MinigameId::CoopSyncPress => m("al unísono", "al unísono", 0, false),
            MinigameId::SleepingGiant => m("moneda", "monedas", 0, false),
            MinigameId::RaiseTent => m("s", "s", 1, true),
            MinigameId::CakeRelay => m("piso", "pisos", 0, false),
            MinigameId::PillowDuel => m("s", "s", 1, true),
            MinigameId::JellySumo => m("s", "s", 1, true),
            _ => m("s", "s", 2, true),
        }
    }

    pub fn look(self) -> Look {
        match self {
            // Anochecer de cuento, con el cielo entre rosa y añil.
            MinigameId::MentalCount => Look { sun: hex(0xffe2f0), lux: 7_400.0, ambient: hex(0xd3c4ff), brightness: 1_000.0, haze: hex(0xc79af0), fog: (32.0, 120.0), tint: Color::WHITE, graded: true, reach: 95.0 },
            // En las alturas: la bruma azul aleja el valle.
            MinigameId::BalanceBall => Look { sun: hex(0xffecc8), lux: 11_800.0, ambient: hex(0xdde9ff), brightness: 780.0, haze: hex(0xbfe0ff), fog: (44.0, 190.0), tint: Color::srgb(1.05, 1.15, 1.3), graded: true, reach: 95.0 },
            // Laguna volcánica: sol de tarde y bruma rosada.
            MinigameId::SeismicRing => Look { sun: hex(0xffe0b0), lux: 12_000.0, ambient: hex(0xffe4dc), brightness: 780.0, haze: hex(0xffc4a8), fog: (34.0, 120.0), tint: Color::srgb(1.1, 1.1, 1.2), graded: true, reach: 95.0 },
            // La granja, a media tarde.
            MinigameId::Barrels => Look { sun: hex(0xffdca2), lux: 12_500.0, ambient: hex(0xffeedd), brightness: 820.0, haze: hex(0xffe2b4), fog: (48.0, 170.0), tint: Color::srgb(1.12, 1.16, 1.22), graded: true, reach: 95.0 },
            MinigameId::SequenceTug => super::sequence_tug::LOOK,
            MinigameId::SyncRowing => super::sync_rowing::LOOK,
            MinigameId::JumpRope => super::jump_rope::LOOK,
            MinigameId::MinecartPump => super::minecart_pump::LOOK,
            MinigameId::WildWestDuel => super::wild_west_duel::LOOK,
            MinigameId::DeliveryDuel => super::delivery_duel::LOOK,
            MinigameId::VaultRush => super::vault_rush::LOOK,
            MinigameId::SleepingGiant => super::sleeping_giant::LOOK,
            MinigameId::RaiseTent => super::raise_tent::LOOK,
            MinigameId::CakeRelay => super::cake_relay::LOOK,
            MinigameId::PillowDuel => super::pillow_duel::LOOK,
            MinigameId::JellySumo => super::jelly_sumo::LOOK,
            MinigameId::ChopVeggies | MinigameId::PerfectPhoto | MinigameId::BookSquirm | MinigameId::PizzaTower => Look::INDOOR,
            MinigameId::RockBaby | MinigameId::ZombieTag | MinigameId::SpotlightHunter | MinigameId::CoopFlashlight => Look::NIGHT,
            MinigameId::MoonLanding | MinigameId::MeteorDodge => Look::SPACE,
            MinigameId::BlindAuction | MinigameId::CoopColorFactory | MinigameId::CoopTiltMaze => Look::INDOOR,
            MinigameId::GiantBowling | MinigameId::LightningPong | MinigameId::CoopSyncPress => Look::STAGE,
            MinigameId::BridgeTraps | MinigameId::RocketPick | MinigameId::StrategySteps => Look::SUNSET,
            MinigameId::CoopRiverBoat | MinigameId::CoopTwoLevelTemple => Look::JUNGLE,
            MinigameId::PenguinSled | MinigameId::SkiJump | MinigameId::BumperBalls | MinigameId::PenguinStampede => Look::ARCTIC,
            MinigameId::CowboyGallery | MinigameId::TrainCount | MinigameId::BombDetonator | MinigameId::ColossalTug => Look::SUNSET,
            MinigameId::VineClimb | MinigameId::LogDuel => Look::JUNGLE,
            MinigameId::ColorFlash | MinigameId::SimonSays | MinigameId::ForbiddenNumber | MinigameId::SpotlightFight | MinigameId::PoseMaster | MinigameId::HotBombTeam | MinigameId::DontLook => Look::STAGE,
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
            MinigameId::SuperKeeper => Pad::Secret { options: super::super_keeper::zones(), picked: None },
            MinigameId::LogDuel => Pad::Secret { options: super::log_duel::moves(), picked: None },
            MinigameId::BumperBalls => Pad::Tilt { flat: false },
            MinigameId::SkiJump => Pad::Flick { label: info.button.into(), balance: true },
            MinigameId::BookSquirm => Pad::Joystick { action: None, ready: true },
            MinigameId::SpotlightFight => Pad::Joystick { action: Some(info.button.into()), ready: true },
            MinigameId::ZombieTag => Pad::Joystick { action: None, ready: true },
            MinigameId::PenguinStampede => Pad::Joystick { action: None, ready: true },
            MinigameId::SodaShake => Pad::Shake { rhythm: None },
            MinigameId::SpotlightHunter => Pad::Joystick { action: None, ready: true },
            MinigameId::TrapRain => Pad::Joystick { action: None, ready: true },
            MinigameId::ColossalTug => Pad::Shake { rhythm: None },
            MinigameId::PoseMaster => Pad::Dirs { picked: None },
            MinigameId::SequenceTug => Pad::Colors { lit: None },
            MinigameId::SyncRowing => Pad::Sides,
            MinigameId::PizzaTower => Pad::Joystick { action: Some(info.button.into()), ready: true },
            MinigameId::MinecartPump => Pad::Mash { label: info.button.into() },
            MinigameId::WildWestDuel => Pad::Flick { label: info.button.into(), balance: false },
            MinigameId::DontLook => Pad::Dirs { picked: None },
            MinigameId::DeliveryDuel => Pad::Hold { label: info.button.into() },
            MinigameId::VaultRush => Pad::Colors { lit: None },
            MinigameId::MoonLanding => Pad::Steer { action: Some(info.button.into()), ready: true, hold: true, flat: true, gauge: Some(100) },
            MinigameId::RedLightGreenLight => Pad::Dash { label: info.button.into(), stop: false },
            MinigameId::PearlPlunder | MinigameId::MeteorDodge | MinigameId::TurfPaint => Pad::Steer { action: Some(info.button.into()), ready: true, hold: false, flat: false, gauge: None },
            MinigameId::BlindAuction => Pad::Bid { max: 50, money: 100, picked: None },
            MinigameId::GiantBowling | MinigameId::BridgeTraps => Pad::Joystick { action: None, ready: true },
            MinigameId::LightningPong => Pad::Tilt { flat: true },
            MinigameId::MiniBattleship => Pad::Grid { cols: 4, cells: vec![Square::default(); 16], hint: String::new() },
            MinigameId::CoopRiverBoat => Pad::Shake { rhythm: None },
            MinigameId::CoopTripleShots => Pad::Flick { label: info.button.into(), balance: false },
            MinigameId::CoopCoasterPop => Pad::Aim { action: Some(info.button.into()) },
            MinigameId::CoopTwoLevelTemple => Pad::Joystick { action: Some(info.button.into()), ready: true },
            MinigameId::CoopColorFactory => Pad::Sides,
            MinigameId::CoopFlashlight => Pad::Aim { action: None },
            MinigameId::CoopTiltMaze => Pad::Tilt { flat: true },
            MinigameId::CoopSyncPress => Pad::Shake { rhythm: None },
            MinigameId::SleepingGiant => Pad::Joystick { action: None, ready: true },
            MinigameId::RaiseTent => Pad::Rope { both: false, rhythm: super::raise_tent::RHYTHM, wind: 0, high: [false; 2] },
            MinigameId::CakeRelay => Pad::Steer { action: Some(info.button.into()), ready: true, hold: true, flat: true, gauge: None },
            MinigameId::PillowDuel => super::pillow_duel::brawl_pad(100.0, false),
            MinigameId::JellySumo => super::jelly_sumo::pad([true; 2], 1.0),
            // Las opciones dependen de cuántos juegan: salen al empezar.
            _ => return play_view(self, info.how, false),
        };
        PhoneView::Pad { title: info.title.into(), text: info.how.into(), enabled: false, pad }
    }

    /// El mando del solitario puede ser otro: el mapa para mover el foco o lanzar trampas. En el
    /// Laberinto, el del segundo de la pareja, que inclina el otro eje.
    pub fn resting_view_as(self, solo: bool) -> PhoneView {
        match self {
            MinigameId::CoopTiltMaze if solo => {
                let info = self.info();
                PhoneView::Pad { title: info.title.into(), text: info.how.into(), enabled: false, pad: Pad::Upright }
            }
            MinigameId::SpotlightHunter | MinigameId::TrapRain if solo => {
                let info = self.info();
                let pad = Pad::Arena { round: false, hint: String::new(), marks: vec![] };
                PhoneView::Pad { title: info.title.into(), text: info.how.into(), enabled: false, pad }
            }
            MinigameId::SleepingGiant if solo => {
                let info = self.info();
                PhoneView::Pad { title: info.title.into(), text: "Eres el gigante: suelta la sacudida justo cuando los tengas encima.".into(), enabled: false, pad: super::sleeping_giant::resting_pad() }
            }
            MinigameId::GiantBowling | MinigameId::BridgeTraps if solo => {
                let info = self.info();
                let pad = if self == MinigameId::GiantBowling {
                    Pad::Flick { label: "¡LANZA!".into(), balance: true }
                } else {
                    Pad::Grid { cols: 2, cells: vec![Square::default(); 10], hint: String::new() }
                };
                PhoneView::Pad { title: info.title.into(), text: info.how.into(), enabled: false, pad }
            }
            _ => self.resting_view(),
        }
    }

    /// Personas que caben ante un mismo teclado. Los mandos de varias teclas no dan para más.
    pub fn keyboard_seats(self) -> usize {
        match self.resting_view() {
            PhoneView::Pad { pad: Pad::Targets { .. } | Pad::Grid { .. } | Pad::Bid { .. } | Pad::Aim { .. }, .. } => 1,
            PhoneView::Pad { pad: Pad::Colors { .. } | Pad::Sides | Pad::Dirs { .. } | Pad::Tilt { .. } | Pad::Upright | Pad::Steer { .. } | Pad::Joystick { .. } | Pad::Twin { .. } | Pad::Flick { balance: true, .. }, .. } => 2,
            _ => 8,
        }
    }

    /// Teclas de un papel concreto, si no son las de siempre; `i` es el asiento.
    pub fn role_keys(self, i: usize, solo: bool) -> Option<&'static str> {
        match (self, solo) {
            (MinigameId::SleepingGiant, true) => ["Teclas 1 a 4", "Teclas 7 a 0"].get(i).copied(),
            (MinigameId::SleepingGiant, false) => ["Teclas WASD", "Teclas IJKL"].get(i).copied(),
            _ => None,
        }
    }

    pub fn info(self) -> Info {
        const ONE_KEY: &str = "Lo mismo, con la tecla que sale en tu ficha. El jugador 1, con Espacio o un clic.";
        const SECRET: &str = "Teclas 1, 2, 3… o haz clic en tu opción. También puedes ir pasando con tu tecla.";
        const ARROWS: &str = "Jugador 1: flechas o WASD. Jugador 2: IJKL.";
        const SHOVE: &str = "Jugador 1: flechas o WASD, y Espacio para empujar. Jugador 2: IJKL y su tecla.";
        const MASH: &str = "Machaca tu tecla. El jugador 1, Espacio, un clic o flechas arriba y abajo.";
        const AIM: &str = "Con el mapa, mueve el ratón y haz clic. Si huyes, flechas o WASD; jugador 2, IJKL.";
        const DIRS: &str = "Jugador 1: flechas o WASD. Jugador 2: IJKL.";
        const COLORS: &str = "Jugador 1: teclas 1 (rojo), 2 (azul), 3 (verde) y 4 (amarillo). Jugador 2: 7, 8, 9 y 0.";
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
                rules: "Elige un número en secreto: si coincides con alguien, ¡calambrazo y una de tus 3 vidas menos! Gana el último en pie o quien más guarde tras 6 rondas. Si caéis a la vez, ¡muerte súbita!",
                how: "Elige número en tu pantalla: nadie más lo ve.",
                pc: SECRET,
                button: "",
            },
            MinigameId::BumperBalls => Info {
                title: "Bolas chocadoras",
                text: "Dentro de una bola, sobre el hielo y con siete rivales con muy malas intenciones.",
                rules: "Rueda por la isla helada y embiste a los demás para tirarlos al agua. El hielo resbala cada vez más. ¡Gana el último que quede en pie!",
                how: "Inclina el móvil hacia donde quieras rodar, o usa la palanca táctil.",
                pc: ARROWS,
                button: "",
            },
            MinigameId::SkiJump => Info {
                title: "Salto de esquí",
                text: "Baja la rampa en equilibrio y despega justo en el borde. ¡A volar!",
                rules: "Mantén el equilibrio en la rampa: cuanto más recto, más velocidad. Despega lo más cerca que puedas del borde, pero ni un metro más allá. ¡Gana quien vuele más lejos!",
                how: "Inclina a los lados y levanta el móvil de golpe en el borde, o usa el dedo.",
                pc: "Equilibrio con flechas o A y D. Para saltar, tu tecla (Espacio para el jugador 1).",
                button: "¡SALTA!",
            },
            MinigameId::BookSquirm => Info {
                title: "El libro aplastante",
                text: "Las páginas de este libro se pasan solas… y pesan una barbaridad.",
                rules: "Las páginas caen del cielo con huecos recortados. Fíjate en la sombra y corre a meterte en un hueco. Cada página cae más deprisa: ¡gana quien no acabe planchado!",
                how: "Mueve la palanca para correr hasta un hueco.",
                pc: ARROWS,
                button: "",
            },
            MinigameId::SpotlightFight => Info {
                title: "Lucha de focos",
                text: "Solo hay un foco y todo el mundo quiere ser la estrella.",
                rules: "Dentro de la luz sumas puntos sin parar. El foco cambia de rumbo cuando le da la gana, y a empujones se hace sitio cualquiera. ¡Gana quien más brille en 30 segundos!",
                how: "Muévete con la palanca y aparta a los demás con el botón.",
                pc: SHOVE,
                button: "¡EMPUJA!",
            },
            MinigameId::ZombieTag => Info {
                title: "Pilla-pilla zombi",
                text: "Son lentos, son torpes y te han cogido muchísimo cariño.",
                rules: "Los zombis entran por todas partes y cada vez corren más. Si uno te toca, quedas fuera. ¡Aguanta 30 segundos o sé el último en pie!",
                how: "Mueve la palanca para esquivarlos.",
                pc: ARROWS,
                button: "",
            },
            MinigameId::BombDetonator => Info {
                title: "Detonador explosivo",
                text: "Varios botones, una bomba enorme y muy mala suerte repartida.",
                rules: "Por turnos, cada uno aprieta un pulsador. Uno de ellos, en secreto, hace estallar la bomba y elimina a quien lo toca. Se repite hasta que solo quede uno.",
                how: "Cuando sea tu turno, elige qué pulsador apretar.",
                pc: SECRET,
                button: "",
            },
            MinigameId::PenguinStampede => Info {
                title: "Avalancha de pingüinos",
                text: "Tienen prisa, vienen en manada y no piensan frenar.",
                rules: "Una estampida de pingüinos cruza el puente helado. Cuélate por los huecos: si te arrollan, vas al agua. ¡Aguanta 30 segundos o sé el último en pie!",
                how: "Mueve la palanca para colarte por los huecos.",
                pc: ARROWS,
                button: "",
            },
            MinigameId::SodaShake => Info {
                title: "Agitar el refresco",
                text: "Agita, agita y agita… y luego apártate, que salpica.",
                rules: "Tienes 10 segundos para agitar tu botella gigante. Al acabar se destapan todas a la vez y el chorro sale disparado. ¡Gana el que llegue más alto!",
                how: "Agita el móvil sin parar, o desliza el dedo arriba y abajo muy deprisa.",
                pc: MASH,
                button: "¡AGITA!",
            },
            MinigameId::HideAndPeek => Info {
                title: "¡Escondite explosivo!",
                text: "Uno busca y los demás se esconden. Pero hay un escondite que se ve desde la tele…",
                rules: "Escondeos en secreto. Quien busca tiene un intento más que escondidos y ha de pillar a todos. Si alguien se mete en el escondite visible, tendrá que gastar ahí un intento.",
                how: "Elige tu escondite o, si buscas, dónde mirar.",
                pc: SECRET,
                button: "",
            },
            MinigameId::SpotlightHunter => Info {
                title: "El foco cazador",
                text: "Alguien maneja el foco de la torre. Los demás, a correr por la sombra.",
                rules: "Uno mueve el foco y los demás corren por la plaza. Si la luz te sigue 0,7 segundos, quedas fuera; tras una estatua aguantas más. Si alguien aguanta 25 segundos, gana el grupo.",
                how: "Con el foco, arrastra el dedo por el mapa. Si huyes, usa la palanca.",
                pc: AIM,
                button: "",
            },
            MinigameId::TrapRain => Info {
                title: "Lluvia de trampas",
                text: "Sandías desde un dirigible sobre una balsa con demasiada gente.",
                rules: "Uno lanza bombas y sandías desde el dirigible; los demás esquivan en la balsa. El círculo rojo avisa 0,7 segundos antes. Si alguien sigue a bordo a los 25 segundos, gana el grupo.",
                how: "Para lanzar, toca el mapa. Para esquivar, usa la palanca.",
                pc: AIM,
                button: "",
            },
            MinigameId::ColossalTug => Info {
                title: "Tira y afloja colosal",
                text: "Un robot gigante contra todos los demás. Y un foso de barro en medio.",
                rules: "Uno tira a los mandos de un robot y el resto tira del otro lado de la cuerda. La fuerza está igualada, seáis los que seáis. ¡Gana quien arrastre al rival al foso!",
                how: "Agita el móvil sin parar, o toca muy rápido.",
                pc: MASH,
                button: "¡TIRA!",
            },
            MinigameId::PoseMaster => Info {
                title: "Maestro de poses",
                text: "Inventa un baile imposible y que los demás lo sigan. Si pueden.",
                rules: "En cada una de las 3 rondas, uno baila 4 poses y los demás las repiten en orden. Quien falla queda fuera. Si al final sobrevive alguien, gana el grupo.",
                how: "Pulsa las flechas: para crear el baile o para copiarlo.",
                pc: DIRS,
                button: "",
            },
            MinigameId::SuperKeeper => Info {
                title: "Portero imbatible",
                text: "Una portería, cinco rincones y una lluvia de penaltis.",
                rules: "Los demás eligen en secreto dónde chutar y el portero, dónde tirarse. Son 3 tandas. Gana el portero si para bastantes tiros; si no, ganan los delanteros.",
                how: "Elige una de las cinco zonas de la portería: nadie más lo ve.",
                pc: SECRET,
                button: "",
            },
            MinigameId::SequenceTug => Info {
                title: "Soga-tira de secuencia",
                text: "Tirar de la cuerda no va de fuerza: va de reflejos. Y de no caer al barro.",
                rules: "Se te enciende un color: púlsalo rápido y tu equipo pega un tirón. Si te equivocas, tropiezas y perdéis fuerza. ¡Gana quien arrastre al rival al barro!",
                how: "Toca el botón que se ilumina. Cada vez es uno distinto.",
                pc: COLORS,
                button: "",
            },
            MinigameId::SyncRowing => Info {
                title: "Remo sincronizado",
                text: "Izquierda, derecha, izquierda… o acabaréis dando vueltas.",
                rules: "Cada uno rema por un lado de la canoa. Si los dos lados reman a la par, salís disparados; si no, la canoa se tuerce y choca con la orilla. ¡Gana quien cruce antes la meta!",
                how: "Rema por tu lado a la vez que el otro. Si vas solo, usa los dos.",
                pc: "Tu tecla para tu lado. Si vas solo, flechas izquierda y derecha, o A y D.",
                button: "¡REMA!",
            },
            MinigameId::PizzaTower => Info {
                title: "Torre de pizzas",
                text: "Masa, tomate, queso… y otra más encima. ¿Qué puede salir mal?",
                rules: "Unos mueven la bandeja y otros sueltan los ingredientes. Lo que cae centrado hace crecer la torre; lo que cae fuera, no. ¡Gana la pizza más alta en 30 segundos!",
                how: "Mueve la bandeja con la palanca o suelta el ingrediente con el botón.",
                pc: "Bandeja con flechas o A y D. Para soltar, tu tecla (Espacio para el jugador 1).",
                button: "¡SUELTA!",
            },
            MinigameId::JumpRope => Info {
                title: "Salto a la comba",
                text: "Una comba gigante, dos máquinas simpáticas y mucho sentido del ritmo.",
                rules: "Salta cuando la comba pase por el suelo. Cada tropiezo le quita a tu equipo uno de sus 3 corazones, y la comba no para de acelerar. ¡Gana quien más conserve en 30 segundos!",
                how: "Pulsa para saltar justo antes de que llegue la comba.",
                pc: ONE_KEY,
                button: "¡SALTA!",
            },
            MinigameId::MinecartPump => Info {
                title: "Vagoneta a toda pastilla",
                text: "Una palanca, dos raíles y ni un solo freno.",
                rules: "Bombead por turnos: solo empuja quien tenga la palanca iluminada. Encadenad bombeos rápidos y la vagoneta volará. ¡Gana el equipo que llegue antes a la salida!",
                how: "Pulsa en cuanto te salga «¡TU TURNO!».",
                pc: ONE_KEY,
                button: "¡BOMBEA!",
            },
            MinigameId::HotBombTeam => Info {
                title: "Patata caliente en equipo",
                text: "Va, viene, se hincha y chisporrotea. Que no os explote a vosotros.",
                rules: "La bomba vuela de un campo a otro, cada vez más rápido. Cuando llegue al vuestro, pulsad en la zona verde para devolverla. Si os explota, punto para el rival. ¡Al mejor de 3!",
                how: "Pulsa cuando la bomba esté en la zona verde de tu campo.",
                pc: ONE_KEY,
                button: "¡FUERA!",
            },
            MinigameId::WildWestDuel => Info {
                title: "Duelo en el Oeste",
                text: "Dos sombreros, una calle vacía y una bola de paja que pasa rodando.",
                rules: "Espera a que suene el gong. Puede haber alguna señal falsa: ni caso. Quien reaccione antes gana, pero si te adelantas al gong pierdes al instante.",
                how: "Tras el gong, levanta el móvil de golpe o toca la pantalla.",
                pc: ONE_KEY,
                button: "¡YA!",
            },
            MinigameId::DontLook => Info {
                title: "¡No mires!",
                text: "Te señalan para un lado. Pase lo que pase, tú no mires.",
                rules: "Uno elige en secreto hacia dónde señalar y el otro, hacia dónde mirar. Si coincidís, quien mira pierde uno de sus 3 corazones. Luego cambiáis los papeles.",
                how: "Elige una dirección en la cruceta: nadie más la ve.",
                pc: DIRS,
                button: "",
            },
            MinigameId::LogDuel => Info {
                title: "Pelea en el tronco",
                text: "Un tronco, un río muy frío y sitio para uno solo.",
                rules: "Elegid en secreto: el empujón gana a la finta, la finta gana al esquive y el esquive gana al empujón. Quien pierde, al agua. ¡Al mejor de 3!",
                how: "Elige empujar, esquivar o hacer una finta: nadie más lo ve.",
                pc: SECRET,
                button: "",
            },
            MinigameId::DeliveryDuel => Info {
                title: "Reparto peligroso",
                text: "Paquetería urgente. Muy urgente. Y muy mal apilada.",
                rules: "Corre hasta la meta con una torre de cajas. Cuanto más corres, más se inclina: suelta para enderezarla. Si se cae, pierdes 2 segundos en recogerla.",
                how: "Mantén pulsado para correr y suelta para equilibrar.",
                pc: "Mantén pulsada tu tecla. El jugador 1, Espacio o el ratón.",
                button: "¡CORRE!",
            },
            MinigameId::VaultRush => Info {
                title: "Cerradura relámpago",
                text: "Un tesoro pirata tras tres candados y alguien con la misma idea que tú.",
                rules: "Tu cofre muestra 5 símbolos: púlsalos en orden para abrirlo. Un fallo y el candado vuelve a empezar. ¡Gana quien abra antes 3 cofres!",
                how: "Pulsa los símbolos en el orden que ves en tu cofre.",
                pc: COLORS,
                button: "",
            },
            MinigameId::MoonLanding => Info {
                title: "Aterrizaje Lunar",
                text: "Un pequeño frenazo para un módulo y un gran susto para su piloto.",
                rules: "Tu módulo cae hacia la Luna y el combustible es limitado. Céntrate sobre tu plataforma y frena a tiempo: si llegas muy rápido, te estrellas. ¡Gana el aterrizaje más suave!",
                how: "Inclina el móvil para moverte y mantén pulsado el propulsor.",
                pc: "Flechas o A y D, y mantén tu tecla (Espacio) para el propulsor. Jugador 2: J y L, y la I.",
                button: "PROPULSOR",
            },
            MinigameId::RedLightGreenLight => Info {
                title: "¡Luz Verde, Luz Roja!",
                text: "Un robot gigante, un jardín de muñecos y prohibido hasta pestañear.",
                rules: "Corre a la meta mientras el robot no mira. Cuando se gire con los ojos rojos, quédate quieto del todo: si te ve moverte, te manda hacia atrás. ¡Gana quien llegue antes!",
                how: "Agita el móvil para correr, o mantén el botón. En rojo, ¡ni respires!",
                pc: "Mantén pulsada tu tecla para correr y suéltala en cuanto se gire.",
                button: "¡CORRE!",
            },
            MinigameId::PearlPlunder => Info {
                title: "Caza de Perlas",
                text: "Las almejas abren la boca, enseñan su tesoro… y muerden.",
                rules: "Bucea por el arrecife y coge perlas de las almejas abiertas: blanca, 1 punto; dorada, 3. Si te pilla un cangrejo, pierdes 2 y te quedas aturdido. ¡Tienes 30 segundos!",
                how: "Inclina el móvil para bucear y toca para coger la perla.",
                pc: "Jugador 1: flechas o WASD, y Espacio para coger. Jugador 2: IJKL y su tecla.",
                button: "¡COGE!",
            },
            MinigameId::BlindAuction => Info {
                title: "Subasta a Ciegas",
                text: "Cofres cerrados, sonrisas falsas y Michael con el mazo en la mano.",
                rules: "Salen 5 cofres y tenéis 100 monedas cada uno. Pujad en secreto: la puja más alta paga y se lo lleva, pero si hay empate arriba, se anula. Ojo: alguno es una trampa de 15 puntos menos.",
                how: "Elige cuánto pujas, de 0 a 50, y confirma: nadie más lo ve.",
                pc: "Clic en la puja, o números del 1 al 9 (de 5 a 45). Tu tecla, para no pujar.",
                button: "¡PUJO!",
            },
            MinigameId::MeteorDodge => Info {
                title: "Lluvia de Meteoritos",
                text: "Bonitas vistas, poca gravedad y un tiempo francamente malo.",
                rules: "Los meteoritos avisan con su sombra y rompen el suelo donde caen. Esquívalos y salta los agujeros, que aquí se flota. ¡Gana el último que quede en pie!",
                how: "Inclina el móvil para moverte y toca para saltar.",
                pc: "Jugador 1: flechas o WASD, y Espacio para saltar. Jugador 2: IJKL y su tecla.",
                button: "¡SALTA!",
            },
            MinigameId::TurfPaint => Info {
                title: "Pinta el Suelo",
                text: "Cada zapatilla, un color. Y el suelo, recién fregado.",
                rules: "Cada uno va por libre: pintas las baldosas que pisas y robas las ajenas. El acelerón pinta más ancho y los cubos salpican. A los 30 segundos, ¡gana quien tenga más suelo!",
                how: "Inclina el móvil para correr y toca para acelerar.",
                pc: "Jugador 1: flechas o WASD, y Espacio para acelerar. Jugador 2: IJKL y su tecla.",
                button: "¡ACELERA!",
            },
            MinigameId::GiantBowling => Info {
                title: "Bolera Humana",
                text: "Una bola enorme, una pista brillante y vosotros haciendo de bolos.",
                rules: "Uno lanza bolas gigantes y los demás son los bolos: esquivad al fondo de la pista. Quien lanza tiene 4 tiros. Si queda alguien en pie, gana el grupo.",
                how: "Para lanzar, apunta inclinando y haz el gesto. Los bolos usan la palanca.",
                pc: "Si lanzas, flechas para apuntar y arriba o Espacio para lanzar. Los bolos, flechas o IJKL.",
                button: "¡LANZA!",
            },
            MinigameId::BridgeTraps => Info {
                title: "Puente de Trampillas",
                text: "Las tablas crujen, y no es por el peso: hay alguien con los botones.",
                rules: "Cruzad el puente mientras uno abre las trampillas con sus botones. Si el suelo tiembla, ¡cambiad de carril! Caer cuesta una vida. Si alguien llega al otro lado en 30 s, gana el grupo.",
                how: "Corre con la palanca. Si llevas las trampillas, toca la que quieras abrir.",
                pc: "Para correr, flechas o WASD. Las trampillas, teclas 1 a 9 o el ratón.",
                button: "",
            },
            MinigameId::LightningPong => Info {
                title: "Ping-Pong Relámpago",
                text: "Una bola de energía que cada vez tiene más prisa.",
                rules: "Mueve tu pala para devolver la esfera. Con cada golpe va más rápida, y según dónde le des sale con más ángulo. ¡Gana quien llegue antes a 5 puntos!",
                how: "Inclina el móvil a los lados, o desliza el dedo, para mover la pala.",
                pc: "Jugador 1: flechas o A y D. Jugador 2: J y L.",
                button: "",
            },
            MinigameId::MiniBattleship => Info {
                title: "Batalla Naval Exprés",
                text: "Tres barquitos, dieciséis casillas y muy mala puntería.",
                rules: "Coloca en secreto tus 3 barcos en la cuadrícula: tienes 8 segundos. Después disparáis por turnos, y si das repites. ¡Gana quien hunda antes la flota rival!",
                how: "Toca las casillas para colocar tus barcos y para disparar.",
                pc: "Con el ratón, sobre la cuadrícula. También con las teclas 1 a 9.",
                button: "",
            },
            MinigameId::CoopRiverBoat => Info {
                title: "Barca Remadora",
                text: "Dos remos, un río con mal genio y una sola barca.",
                rules: "Cada uno rema por su lado: si solo rema uno, la barca gira hacia el lado contrario. Esquivad rocas, troncos y remolinos. ¡Cruzad la meta cuanto antes!",
                how: "Haz el gesto de remar con el móvil, o toca la pantalla.",
                pc: "Jugador 1: Espacio. Jugador 2: L.",
                button: "¡REMA!",
            },
            MinigameId::CoopTripleShots => Info {
                title: "Triples en Pareja",
                text: "Una canasta, dos balones y muy poca coordinación.",
                rules: "Los dos tiráis al mismo aro, que no para quieto: tirad justo cuando vaya a frenar. Si tiráis a la vez, los balones chocan y no entra ninguno. ¡Turnaos y encestad todo lo que podáis en 30 segundos!",
                how: "Levanta el móvil como si tiraras a canasta, o desliza hacia arriba.",
                pc: "Jugador 1: Espacio. Jugador 2: L. ¡Nunca a la vez!",
                button: "¡TIRA!",
            },
            MinigameId::CoopCoasterPop => Info {
                title: "Montaña Rusa de Globos",
                text: "Manos arriba, no: manos al mando, que vienen globos.",
                rules: "Viajáis en el mismo vagón y salen globos por todas partes. Apuntad y reventadlos antes de pasar de largo. Los dorados valen mucho más, ¡y hay que llegar a la estación con botín!",
                how: "Mueve el móvil para apuntar, o arrastra el dedo, y toca para disparar.",
                pc: "Jugador 1: mueve el ratón y haz clic, o flechas y Espacio.",
                button: "¡DISPARA!",
            },
            MinigameId::CoopTwoLevelTemple => Info {
                title: "Templo en Dos Niveles",
                text: "Lo que pisa uno arriba le cambia la vida al otro abajo.",
                rules: "Uno recorre el piso de arriba y otro el de abajo. Los interruptores, rocas y palancas de un piso abren el camino en el otro. Superad las 3 salas y abrid el gran cofre.",
                how: "Muévete con la palanca y usa lo que tengas al lado con el botón.",
                pc: "Jugador 1: flechas o WASD y Espacio. Jugador 2: IJKL y su tecla.",
                button: "¡USAR!",
            },
            MinigameId::CoopColorFactory => Info {
                title: "Fábrica de Colores",
                text: "Cajas rojas, azules y doradas. Y una cinta sin botón de parar.",
                rules: "Las cajas bajan por la cinta y cada uno mueve sus compuertas. Mandad cada caja a la tolva de su color. Si se cuela donde no es, resta. ¡Aguantad el ritmo hasta el final!",
                how: "Inclina el móvil o toca un lado para mover tus compuertas.",
                pc: "Jugador 1: flechas o A y D. Jugador 2: J y L.",
                button: "",
            },
            MinigameId::CoopFlashlight => Info {
                title: "Linternas contra Fantasmas",
                text: "Os quieren abrazar. A los dos. Muy fuerte.",
                rules: "Los fantasmas se acercan al centro del patio: apuntadles con la linterna hasta que se esfumen. Los grandes solo se van si los alumbráis los dos a la vez.",
                how: "Mueve el móvil para apuntar la linterna, o arrastra el dedo.",
                pc: "Jugador 1: el ratón o las flechas. El compañero, mejor con móvil.",
                button: "",
            },
            MinigameId::CoopTiltMaze => Info {
                title: "Laberinto Inclinado",
                text: "Un tablero, una bola dorada y dos cabezas que no se ponen de acuerdo.",
                rules: "Uno inclina el tablero a izquierda y derecha; el otro, arriba y abajo. Guiad la bola hasta la meta sin que caiga por los agujeros. ¡Las monedas suben la nota!",
                how: "Inclina el móvil en tu dirección, o usa el deslizador.",
                pc: "Jugador 1: flechas izquierda y derecha. Jugador 2: I y K.",
                button: "",
            },
            MinigameId::CoopSyncPress => Info {
                title: "Pulso Sincronizado",
                text: "Dos corazones, un ritmo y una zona dorada muy estrecha.",
                rules: "Las ondas bajan al compás. Sacudid o pulsad los dos a la vez cuando lleguen a la zona dorada. Cada acierto al unísono alarga vuestro combo. ¡No perdáis el ritmo!",
                how: "Sacude el móvil, o toca, justo cuando lo haga tu pareja.",
                pc: "Jugador 1: Espacio. Jugador 2: L. ¡A la vez!",
                button: "¡AHORA!",
            },
            MinigameId::SleepingGiant => Info {
                title: "El gigante dormilón",
                text: "Ronca como un trueno y duerme encima de un dineral. ¿Quién se atreve a subirse?",
                rules: "Corretead sobre el gigante, coged oro y llenad el saco antes de que despierte. Quien va solo es el gigante y suelta sacudidas en sueños. ¡A quien pilla sale volando y lo pierde todo!",
                how: "Corre con la palanca y huye de los lunares rojos. Si eres el gigante, elige sacudida.",
                pc: "Flechas o WASD; jugador 2, IJKL. El gigante, teclas 1 a 4 (jugador 2: 7 a 0).",
                button: "",
            },
            MinigameId::RaiseTent => Info {
                title: "Sube la carpa",
                text: "Dos circos, dos carpas y un viento con muy mala idea.",
                rules: "Tirad de las cuerdas a cada golpe de tambor, menos cuando el oso se calle. Cuando sople el viento, ¡aguantad! Gana quien ice antes su bandera.",
                how: "Toca, o da un tirón con el móvil, en cada golpe. Mantén el dedo para aguantar el viento.",
                pc: "Tu tecla tira y, si la mantienes, aguanta. El jugador 1, Espacio.",
                button: "¡TIRA!",
            },
            MinigameId::CakeRelay => Info {
                title: "Relevos con tarta",
                text: "Cinco pisos de tarta y muy pocas ganas de ir despacio.",
                rules: "Relevos con una tarta que se tambalea al correr. Si se cae entera, se repite el tramo. Quien espera echa nata a la suya o merengue a la rival. Un punto por piso y otro por llegar antes.",
                how: "Mantén para correr e inclina para equilibrar. Al esperar, toca nata o merengue.",
                pc: "J1: flechas y Espacio; esperando, 1 y 2. J2: J y L, correr con I; esperando, 7 y 8.",
                button: "¡CORRE!",
            },
            MinigameId::PillowDuel => Info {
                title: "Duelo de almohadas",
                text: "Dos camas, dos almohadas y nadie con sueño.",
                rules: "Fíjate en la almohada del rival: si la sube, bloquea; si la baja, esquiva de un salto. ¡Y contraataca! Aporrear te deja sin aliento y esperar te lleva al borde. Al tercer golpe limpio, ¡cama abajo!",
                how: "Toca el golpe o la defensa. También puedes pegar con un latigazo del móvil.",
                pc: "J1: flechas. J2: IJKL. Arriba y abajo, golpes; izquierda, bloqueo; derecha, esquiva.",
                button: "¡ZAS!",
            },
            MinigameId::JellySumo => Info {
                title: "Sumo de gelatina",
                text: "Dos luchadores, una tarta que tiembla y ningún sitio firme.",
                rules: "Tira al rival a la nata. La embestida se carga sola: a medias apenas empuja, y si chocáis gana la más cargada. Bota para esquivar y lanzar ondas, y no te pares, que te hundes. ¡Al mejor de tres!",
                how: "Palanca y dos botones. Embiste con el botón lleno: a medias apenas empuja.",
                pc: "Jugador 1: flechas o WASD; Espacio embiste y E bota. Jugador 2: IJKL; U embiste y O bota.",
                button: "¡EMBISTE!",
            },
        }
    }
}
