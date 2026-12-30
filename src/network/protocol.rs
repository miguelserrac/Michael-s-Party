//! Protocolo JSON por WebSocket entre móvil y PC. Documentado en `CLAUDE.md`.

use serde::{Deserialize, Serialize};

use crate::avatar::build::{OutfitLook, css, outfit_looks};
use crate::avatar::spec::{BOY_CUTS, CUT_NAMES};
use crate::avatar::{AvatarSpec, Field};
use crate::ui::UiAction;

/// Mensajes del móvil al PC.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum ClientMsg {
    /// Primer mensaje. `token` vacío la primera vez; después, el recibido en `welcome`.
    Hello {
        #[serde(default)]
        token: String,
        /// La página no está a la vista: recupera su sitio si está libre, pero no se lo quita
        /// a otra pestaña del mismo móvil.
        #[serde(default)]
        hidden: bool,
    },
    /// Guardar el avatar editado en el móvil y usarlo.
    Avatar { avatar: AvatarSpec },
    /// Usar un avatar existente de la biblioteca.
    Choose { id: String },
    Nav { dir: NavDir },
    /// Uno de los botones que el PC ha puesto en la pantalla de este móvil.
    Action { id: String },
    /// Reacción rápida en el tablero: índice en `EMOTES`.
    Emote { id: u8 },
    Ready { ready: bool },
    /// Botón de acción principal (parar, saltar, tirar el dado…).
    Press,
    /// Alternativa a `press` al agitar el móvil; `power` en m/s².
    Shake {
        #[serde(default)]
        power: f32,
    },
    /// Una tecla del mando que hay en pantalla: color, lado, hueco o elección secreta.
    Pick { key: u8 },
    /// Movimiento del móvil, ya suavizado, a unos 25 mensajes por segundo. Llega igual si
    /// sale de los sensores que si es del mando táctil que los sustituye.
    Sensors {
        /// Inclinación de -1 a 1: a la derecha y hacia delante son positivas.
        #[serde(default)]
        tilt_x: f32,
        #[serde(default)]
        tilt_y: f32,
        /// Fuerza con la que se agita, en m/s².
        #[serde(default)]
        shake_intensity: f32,
        /// Acaba de dar una sacudida.
        #[serde(default)]
        shake_pulse: bool,
    },
    /// Dónde está el dedo en el mapa de `TouchArenaPad`, de -1 a 1. `tap`: acaba de tocar.
    Aim {
        x: f32,
        y: f32,
        #[serde(default)]
        tap: bool,
    },
    /// Botón de mantener: pulsado o suelto.
    Hold { on: bool },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NavDir {
    Up,
    Down,
    Left,
    Right,
    Ok,
    Back,
}

/// Mensajes del PC al móvil.
#[derive(Clone, Debug, Serialize)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum ServerMsg {
    Welcome {
        seat: usize,
        color: &'static str,
        token: String,
        fields: Vec<FieldInfo>,
        look: LookInfo,
        /// Puerto de la página HTTPS, para pasar a ella y tener sensores.
        #[serde(skip_serializing_if = "Option::is_none")]
        secure: Option<u16>,
    },
    /// Avatar actual del asiento y biblioteca completa para elegir.
    Avatars { mine: AvatarSpec, library: Vec<AvatarSpec> },
    View {
        view: PhoneView,
        /// Atajos del anfitrión durante la partida: pausa, ver la isla…
        #[serde(skip_serializing_if = "Vec::is_empty")]
        tools: Vec<Button>,
        /// Se está en el tablero: minimapa y reacciones.
        board: bool,
        /// Mira un duelo desde la grada: solo las reacciones, para animar.
        #[serde(skip_serializing_if = "std::ops::Not::not")]
        cheer: bool,
    },
    /// Trazado de la isla y qué es cada casilla. Una vez por conexión.
    BoardMap(BoardMap),
    /// Situación de la partida; cada vez que cambia.
    BoardState(BoardState),
    /// Vibración, en milisegundos: vibra, para, vibra…
    Buzz { pattern: &'static [u16] },
    /// No quedan asientos.
    Full,
}

impl ServerMsg {
    pub fn json(&self) -> String {
        serde_json::to_string(self).expect("los mensajes propios siempre son serializables")
    }
}

/// Respuesta a un latido `{"type":"ping","t":…}`, o `None` si el mensaje es otra cosa. La da el
/// servidor en su propio hilo, sin pasar por el juego: aunque la partida esté cargando, el
/// móvil sabe que el PC sigue ahí. También entiende el latido de la web anterior, por si
/// queda alguna pestaña abierta de entonces.
pub fn pong(text: &str) -> Option<String> {
    use serde_json::{Value, json};
    if text.len() > 96 || !text.contains("\"ping\"") {
        return None;
    }
    let v: Value = serde_json::from_str(text).ok()?;
    if v["type"] == "ping" {
        Some(json!({ "type": "pong", "t": v["t"] }).to_string())
    } else if v["t"] == "ping" {
        Some(json!({ "t": "pong", "ts": v["ts"] }).to_string())
    } else {
        None
    }
}

/// Reacciones rápidas, en el orden de sus botones.
pub const EMOTES: [&str; 4] = ["😂", "😱", "👏", "🔥"];

/// Motivo por el que vibra un móvil.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Haptic {
    /// Te toca.
    Turn,
    Good,
    Bad,
    Volcano,
    /// Impacto en un minijuego.
    Hit,
}

impl Haptic {
    pub fn pattern(self) -> &'static [u16] {
        match self {
            Haptic::Turn => &[45, 60, 45],
            Haptic::Good => &[30],
            Haptic::Bad => &[140],
            Haptic::Volcano => &[70, 40, 70, 40, 220],
            Haptic::Hit => &[90, 40, 160],
        }
    }
}

/// Botón de un móvil. Pulsarlo hace lo mismo que su gemelo de la tele.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Button {
    pub id: String,
    pub label: String,
    /// Clase de color de la web: "" (rosa), "coral", "azul", "morado", "verde", "oro", "gris" o "grande".
    pub style: &'static str,
    /// Opción elegida.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub on: bool,
    /// Aún no se puede jugar.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub soon: bool,
    /// Ahora mismo no se puede elegir.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub off: bool,
    /// Lo que hace en el PC. Sin acción, lo resuelve el propio móvil (elegir avatar).
    #[serde(skip)]
    pub action: Option<UiAction>,
}

impl Button {
    pub fn new(id: impl Into<String>, label: impl Into<String>, action: UiAction) -> Self {
        Self { id: id.into(), label: label.into(), style: "", on: false, soon: false, off: false, action: Some(action) }
    }

    /// Abre la elección de avatar del propio móvil.
    pub fn avatar(label: &str) -> Self {
        Self { action: None, style: "azul", ..Self::new("avatar", label, UiAction::Default) }
    }

    pub fn style(mut self, s: &'static str) -> Self {
        self.style = s;
        self
    }

    pub fn on(mut self, on: bool) -> Self {
        self.on = on;
        self
    }

    pub fn soon(mut self, soon: bool) -> Self {
        self.soon = soon;
        self
    }

    pub fn off(mut self, off: bool) -> Self {
        self.off = off;
        self
    }
}

/// Botones bajo un mismo título.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Group {
    pub title: String,
    pub buttons: Vec<Button>,
}

/// Datos de dibujo de los avatares 3D que no son rasgos editables.
#[derive(Clone, Debug, Serialize)]
pub struct LookInfo {
    /// Prendas de cada color de ropa.
    outfits: Vec<OutfitLook>,
    /// Prenda que pone cada opción del rasgo `cut`; con la primera decide el color de ropa.
    cuts: [&'static str; CUT_NAMES.len()],
    /// Cuántas de esas opciones, desde la primera, son también para Chico.
    boy_cuts: usize,
}

pub fn look_info() -> LookInfo {
    LookInfo { outfits: outfit_looks(), cuts: ["", "long", "shorts", "skirt", "dress"], boy_cuts: BOY_CUTS }
}

/// Trazado de la isla visto desde arriba, en unidades del mundo.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct BoardMap {
    /// Centro de las casillas 0 a 76.
    pub isle: Vec<[f32; 2]>,
    /// Orillas de la isla y de sus islotes: polígonos cerrados, la isla grande el primero.
    pub coast: Vec<Vec<[f32; 2]>>,
    /// Lo mismo para la montaña, a media altura.
    pub peaks: Vec<Vec<[f32; 2]>>,
    /// Centro del cráter del volcán.
    pub volcano: [f32; 2],
    /// Y de las 10 del Inframundo.
    pub under: Vec<[f32; 2]>,
    pub kinds: std::collections::BTreeMap<&'static str, KindInfo>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct KindInfo {
    pub icon: &'static str,
    pub color: String,
    pub text: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct BoardState {
    pub round: u32,
    /// Tipo actual de cada casilla, volcán incluido.
    pub tiles: Vec<&'static str>,
    pub under: Vec<&'static str>,
    pub players: Vec<BoardPlayer>,
    /// A quién le toca; en paralelo pueden ser varios.
    pub turn: Vec<usize>,
    /// Tiradas que le quedan al volcán, si está en erupción.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub volcano: Option<u8>,
    /// Lo que pide el dragón al próximo que llegue; va en el `{n}` del texto de su casilla.
    pub dragon: i32,
}

impl BoardState {
    /// ¿Solo se han movido las fichas?
    pub fn only_moved(&self, old: &BoardState) -> bool {
        (self.round, &self.tiles, &self.under, &self.turn, self.volcano, self.dragon) == (old.round, &old.tiles, &old.under, &old.turn, old.volcano, old.dragon)
    }
}

/// Dado de premio en la vista `roll`: su color, su cara más alta y si aquí no vale.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct BonusDie {
    pub color: String,
    pub faces: u8,
    pub lost: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct BoardPlayer {
    pub name: String,
    pub color: String,
    pub under: bool,
    pub at: usize,
}

/// Describe un rasgo editable para que el editor del móvil se construya solo.
#[derive(Clone, Debug, Serialize)]
pub struct FieldInfo {
    pub key: &'static str,
    pub label: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub names: Option<&'static [&'static str]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub colors: Option<Vec<String>>,
}

pub fn field_infos() -> Vec<FieldInfo> {
    Field::ALL
        .map(|f| FieldInfo {
            key: field_key(f),
            label: f.label(),
            names: f.names(),
            colors: f.palette().map(|p| p.iter().map(|c| format!("#{c:06x}")).collect()),
        })
        .to_vec()
}

fn field_key(f: Field) -> &'static str {
    match f {
        Field::Body => "body",
        Field::EyeColor => "eye_color",
        Field::Detail => "detail",
        Field::Skin => "skin",
        Field::Hair => "hair",
        Field::HairColor => "hair_color",
        Field::Eyes => "eyes",
        Field::Brows => "brows",
        Field::Nose => "nose",
        Field::Mouth => "mouth",
        Field::Hat => "hat",
        Field::Outfit => "outfit",
        Field::Cut => "cut",
        Field::Height => "height",
    }
}

/// Mandos a medida de los minijuegos. Cada uno se maneja también con el teclado del PC.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Pad {
    /// `MashButton`: botón enorme y elástico con las pulsaciones por segundo.
    Mash { label: String },
    /// `FourColorPad`: rojo, azul, verde y amarillo; `lit` es el que se ilumina.
    Colors { lit: Option<u8> },
    /// `LeftRightPad`: la pantalla partida en dos mitades.
    Sides,
    /// `ShakePad`: medidor de agitación y zona para deslizar arriba y abajo. Con `rhythm`,
    /// además late un corazón.
    Shake { rhythm: Option<Rhythm> },
    /// `TiltPad`: nivel de burbuja y palanca táctil. `flat` deja solo izquierda y derecha.
    Tilt { flat: bool },
    /// `SecretChoice`: opciones que solo ve quien elige.
    Secret { options: Vec<Choice>, picked: Option<u8> },
    /// `TargetTap`: los huecos de la caseta, por filas. 0 vacío, 1 vaquero, 2 princesa y
    /// 3 tablilla recién tumbada.
    Targets { cols: u8, holes: Vec<u8> },
    /// `JoystickPad`: palanca analógica y, si el juego lo pide, un botón de empujar o saltar.
    /// `ready` lo apaga mientras se recarga.
    Joystick { action: Option<String>, ready: bool },
    /// `TouchArenaPad`: el escenario visto desde arriba, para arrastrar el dedo o tocar un
    /// punto. `marks` son los obstáculos, de -1 a 1.
    Arena { round: bool, hint: String, marks: Vec<[f32; 2]> },
    /// `DirectionPad4`: arriba, abajo, izquierda y derecha.
    Dirs { picked: Option<u8> },
    /// `HoldBalance`: mantener para correr, soltar para equilibrar.
    Hold { label: String },
    /// `GyroFlickUp`: levantar el móvil de golpe, o tocar la zona grande. Con `balance`, además
    /// hay que mantener el equilibrio a los lados.
    Flick { label: String, balance: bool },
    /// `SteerPad`: se conduce inclinando el móvil (o con la palanca táctil, que entra sola) y un
    /// botón grande. `hold`: el botón se mantiene, además de pulsarse. `flat`: solo a los lados.
    /// `gauge`: depósito que se gasta, de 0 a 100.
    Steer { action: Option<String>, ready: bool, hold: bool, flat: bool, gauge: Option<u8> },
    /// `TiltPad` de un solo eje: arriba y abajo.
    Upright,
    /// `PointerPad`: el móvil señala un punto de la tele, moviéndolo o arrastrando el dedo. Con
    /// `action`, un botón (o un toque) dispara.
    Aim { action: Option<String> },
    /// `GridPad`: cuadrícula de casillas que se tocan.
    Grid { cols: u8, cells: Vec<Square>, hint: String },
    /// `BidPad`: puja secreta de 0 a `max`, sin pasar de `money`. Manda la cantidad como tecla.
    Bid { max: u8, money: u8, picked: Option<u8> },
    /// `DashPad`: agitar para correr, o mantener el botón. Con `stop` se pone en rojo: ¡quieto!
    Dash { label: String, stop: bool },
    /// `TwinPad`: palanca y dos botones grandes, que mandan las teclas 0 y 1. El segundo también
    /// sale al agitar el móvil. `ready` apaga el que se está recargando y `charge`, de 0 a 100,
    /// llena el primero, que vibra al llegar arriba.
    Twin {
        actions: [String; 2],
        ready: [bool; 2],
        #[serde(skip_serializing_if = "Option::is_none")]
        charge: Option<u8>,
    },
    /// `PowerPad`: botones grandes que se recargan después de usarse.
    Powers { list: Vec<Power> },
    /// `RopePad`: cada cuerda es una zona que se toca (o se tira con un gesto) al compás y se
    /// mantiene para aguantar. Con `both` lleva las dos. `wind`: 0 calma, 1 se acerca una racha
    /// y 2 sopla. `high`: qué lado va alto y tiene que esperar.
    Rope { both: bool, rhythm: Rhythm, wind: u8, high: [bool; 2] },
    /// `BrawlPad`: dos golpes arriba y dos defensas abajo, cada cual con su texto y su color, y el
    /// aliento que queda, de 0 a 100. Con sensores, un latigazo con el móvil de pie es la tecla 0 y
    /// con el móvil tumbado, la 1. `tired`: sin aliento, no responde.
    Brawl { keys: Vec<Choice>, breath: u8, tired: bool },
}

/// Botón de `Pad::Powers`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Power {
    pub label: &'static str,
    /// Dibujo de la web: `soplo`, `mano`, `barriga` o `pie`.
    pub icon: &'static str,
    /// Recarga, de 0 a 100: solo se puede pulsar llena.
    pub charge: u8,
}

/// Casilla de `Pad::Grid`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Square {
    #[serde(skip_serializing_if = "String::is_empty")]
    pub label: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<&'static str>,
    /// No se puede tocar.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub off: bool,
    /// Resaltada: elegida o a punto.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub lit: bool,
}

impl Square {
    pub fn new(label: impl Into<String>, color: &'static str) -> Self {
        Self { label: label.into(), color: Some(color), ..Self::default() }
    }

    pub fn off(mut self, off: bool) -> Self {
        self.off = off;
        self
    }

    pub fn lit(mut self, lit: bool) -> Self {
        self.lit = lit;
        self
    }
}

/// Latido que el móvil dibuja a la vez que la tele: cada vez que cambia `beat`, late.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Rhythm {
    pub beat: u32,
    pub bpm: u16,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Choice {
    pub label: String,
    pub color: &'static str,
    /// Ya no se puede elegir.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub off: bool,
}

impl Choice {
    pub fn new(label: impl Into<String>, color: &'static str) -> Self {
        Self { label: label.into(), color, off: false }
    }

    pub fn off(mut self, off: bool) -> Self {
        self.off = off;
        self
    }
}

impl Pad {
    /// ¿Existe esa tecla y se puede pulsar?
    pub fn accepts(&self, key: u8) -> bool {
        match self {
            Pad::Colors { .. } | Pad::Dirs { .. } => key < 4,
            Pad::Sides | Pad::Twin { .. } | Pad::Rope { both: true, .. } => key < 2,
            Pad::Secret { options, .. } | Pad::Brawl { keys: options, .. } => options.get(key as usize).is_some_and(|o| !o.off),
            Pad::Targets { holes, .. } => (key as usize) < holes.len(),
            Pad::Grid { cells, .. } => cells.get(key as usize).is_some_and(|c| !c.off),
            Pad::Powers { list } => list.get(key as usize).is_some_and(|p| p.charge >= 100),
            Pad::Bid { max, money, picked } => picked.is_none() && key <= *max.min(money),
            Pad::Mash { .. } | Pad::Shake { .. } | Pad::Tilt { .. } | Pad::Joystick { .. } | Pad::Arena { .. } | Pad::Hold { .. } | Pad::Flick { .. } => false,
            Pad::Steer { .. } | Pad::Upright | Pad::Aim { .. } | Pad::Dash { .. } | Pad::Rope { .. } => false,
        }
    }

    /// ¿Lleva un botón de los que se mantienen?
    pub fn holds(&self) -> bool {
        matches!(self, Pad::Hold { .. } | Pad::Steer { hold: true, .. } | Pad::Dash { .. } | Pad::Rope { .. })
    }

    /// ¿Señala un punto?
    pub fn aims(&self) -> bool {
        matches!(self, Pad::Arena { .. } | Pad::Aim { .. })
    }

    /// El mismo mando sin lo que cambia a cada instante: el nivel de un depósito.
    fn still(&self) -> Pad {
        match self {
            Pad::Steer { action, ready, hold, flat, gauge: Some(g) } => Pad::Steer { action: action.clone(), ready: *ready, hold: *hold, flat: *flat, gauge: Some(u8::from(*g > 0)) },
            Pad::Brawl { keys, tired, .. } => Pad::Brawl { keys: keys.clone(), breath: 0, tired: *tired },
            p => p.clone(),
        }
    }
}

/// Una celda de los modos de fiesta: una carta, una cara, un destino…
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Cell {
    /// Tecla que manda al tocarla. Sin ella, solo se mira.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub key: Option<u8>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub icon: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub label: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub sub: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub face: Option<Box<AvatarSpec>>,
    /// Boca abajo.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub back: bool,
    /// Casilla tachada del cartón o recuerdo ya conseguido.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub marked: bool,
    /// Resaltada: está en la línea buena.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub hot: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub picked: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub off: bool,
}

impl Cell {
    pub fn new(label: impl Into<String>) -> Self {
        Self { label: label.into(), ..Self::default() }
    }

    pub fn face(spec: &AvatarSpec) -> Self {
        Self { face: Some(Box::new(spec.clone())), ..Self::default() }
    }

    pub fn icon(mut self, s: impl Into<String>) -> Self {
        self.icon = s.into();
        self
    }

    pub fn label(mut self, s: impl Into<String>) -> Self {
        self.label = s.into();
        self
    }

    pub fn sub(mut self, s: impl Into<String>) -> Self {
        self.sub = s.into();
        self
    }

    pub fn color(mut self, c: bevy::color::Color) -> Self {
        self.color = Some(css(c));
        self
    }

    pub fn key(mut self, k: usize) -> Self {
        self.key = Some(k as u8);
        self
    }

    pub fn off(mut self, off: bool) -> Self {
        self.off = off;
        self
    }
}

/// Celdas bajo un mismo título. `look`: "cartas", "caras", "carton" (con "papel", el de
/// bingo, y "mini"), "lista" o "".
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Section {
    pub title: String,
    pub look: &'static str,
    pub cols: u8,
    pub cells: Vec<Cell>,
}

impl Section {
    pub fn new(look: &'static str, title: impl Into<String>, cols: usize, cells: Vec<Cell>) -> Self {
        Self { title: title.into(), look, cols: cols.max(1) as u8, cells }
    }
}

/// Qué debe mostrar cada móvil. Se deduce del estado del juego y se envía al cambiar.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "screen", rename_all = "snake_case")]
pub enum PhoneView {
    /// Los botones de la pantalla de la tele, para el anfitrión. `nav` enseña además la
    /// cruceta sin tener que desplegarla.
    Menu { title: String, text: String, groups: Vec<Group>, nav: bool },
    Wait { title: String, text: String, edit: bool },
    /// Sala, para quien no es el anfitrión.
    Lobby { title: String, text: String, ready: bool },
    /// Reglas antes de un minijuego. Solo el anfitrión lleva el botón de empezar.
    Instructions { title: String, text: String, how: String, wait: String, buttons: Vec<Button> },
    /// Botón gigante de dado.
    Roll {
        title: String,
        text: String,
        /// Dado de premio que se dibuja junto al normal.
        #[serde(skip_serializing_if = "Option::is_none")]
        bonus: Option<BonusDie>,
        /// El del dinosaurio: caras con dibujos en vez de números.
        #[serde(skip_serializing_if = "std::ops::Not::not")]
        dino: bool,
    },
    /// Mando de minijuego: un botón de acción a medida.
    Play {
        title: String,
        text: String,
        button: String,
        enabled: bool,
        /// Indica que un segundo toque hace algo distinto.
        double: bool,
    },
    /// Mando de minijuego con más de un botón.
    Pad { title: String, text: String, enabled: bool, pad: Pad },
    Result { title: String, place: usize, text: String, buttons: Vec<Button> },
    /// Los modos de fiesta: datos del jugador, celdas para mirar o tocar y, si hace falta, un
    /// botón enorme (`action`), que también se pulsa agitando.
    Party { title: String, text: String, stats: Vec<String>, sections: Vec<Section>, action: Option<String> },
}

impl PhoneView {
    /// Todos los botones que llevan a una acción del PC.
    pub fn buttons(&self) -> Vec<&Button> {
        match self {
            PhoneView::Menu { groups, .. } => groups.iter().flat_map(|g| &g.buttons).collect(),
            PhoneView::Instructions { buttons, .. } | PhoneView::Result { buttons, .. } => buttons.iter().collect(),
            _ => vec![],
        }
    }

    /// ¿Tiene ahora mismo esa tecla y se puede pulsar?
    pub fn accepts(&self, key: u8) -> bool {
        match self {
            PhoneView::Pad { pad, enabled, .. } => *enabled && pad.accepts(key),
            PhoneView::Party { sections, .. } => sections.iter().flat_map(|s| &s.cells).any(|c| c.key == Some(key) && !c.off),
            _ => false,
        }
    }

    /// ¿Vale agitar el móvil como si se pulsara el botón?
    pub fn shakes(&self) -> bool {
        matches!(self, PhoneView::Roll { .. } | PhoneView::Party { action: Some(_), .. })
    }

    /// ¿Solo ha cambiado el texto de un mando? Un marcador que corre puede esperar un instante;
    /// lo demás (otra pantalla, encender un botón, un color que se ilumina) sale en el acto.
    pub fn only_text_changed(&self, old: &PhoneView) -> bool {
        use PhoneView::{Pad, Play};
        match (self, old) {
            (Play { title: a, button: b, enabled: c, double: d, .. }, Play { title, button, enabled, double, .. }) => (a, b, c, d) == (title, button, enabled, double),
            (Pad { title: a, enabled: b, pad: c, .. }, Pad { title, enabled, pad, .. }) => (a, b) == (title, enabled) && (c == pad || c.still() == pad.still()),
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(s: &str) -> ClientMsg {
        serde_json::from_str(s).unwrap()
    }

    #[test]
    fn client_messages_parse() {
        assert_eq!(parse(r#"{"t":"hello"}"#), ClientMsg::Hello { token: "".into(), hidden: false });
        assert_eq!(parse(r#"{"t":"hello","token":"a","hidden":true}"#), ClientMsg::Hello { token: "a".into(), hidden: true });
        assert_eq!(parse(r#"{"t":"press"}"#), ClientMsg::Press);
        assert_eq!(parse(r#"{"t":"nav","dir":"left"}"#), ClientMsg::Nav { dir: NavDir::Left });
        assert_eq!(parse(r#"{"t":"pick","key":3}"#), ClientMsg::Pick { key: 3 });
        let moved = ClientMsg::Sensors { tilt_x: 0.25, tilt_y: -1.0, shake_intensity: 14.5, shake_pulse: true };
        assert_eq!(parse(r#"{"t":"sensors","tilt_x":0.25,"tilt_y":-1,"shake_intensity":14.5,"shake_pulse":true}"#), moved);
        // El mando táctil manda solo lo que tiene.
        let slid = ClientMsg::Sensors { tilt_x: 0.5, tilt_y: 0.0, shake_intensity: 0.0, shake_pulse: false };
        assert_eq!(parse(r#"{"t":"sensors","tilt_x":0.5}"#), slid);
        assert_eq!(parse(r#"{"t":"aim","x":0.5,"y":-1,"tap":true}"#), ClientMsg::Aim { x: 0.5, y: -1.0, tap: true });
        assert_eq!(parse(r#"{"t":"hold","on":true}"#), ClientMsg::Hold { on: true });
        let ClientMsg::Avatar { avatar } = parse(r#"{"t":"avatar","avatar":{"name":"Eva","hair":3}}"#) else {
            panic!()
        };
        assert_eq!((avatar.name.as_str(), avatar.hair), ("Eva", 3));
    }

    #[test]
    fn bad_messages_are_errors_not_panics() {
        for s in ["", "{}", "[]", r#"{"t":"rm"}"#, r#"{"t":"nav","dir":"x"}"#, r#"{"t":"pick","key":-1}"#, r#"{"t":"pick","key":300}"#, r#"{"t":"avatar","avatar":{"skin":999}}"#] {
            assert!(serde_json::from_str::<ClientMsg>(s).is_err(), "{s}");
        }
    }

    #[test]
    fn pings_are_echoed_and_nothing_else_is() {
        assert_eq!(pong(r#"{ "type": "ping", "t": 1766900000123 }"#).unwrap(), r#"{"t":1766900000123,"type":"pong"}"#);
        assert_eq!(pong(r#"{"t":"ping","ts":81.5}"#).unwrap(), r#"{"t":"pong","ts":81.5}"#, "la web anterior");
        for s in ["", "[]", "\"ping\"", r#"{"t":"press"}"#, r#"{"type":"pong","t":1}"#, r#"{"t":"action","id":"ping"}"#] {
            assert_eq!(pong(s), None, "{s}");
        }
    }

    #[test]
    fn new_client_messages_parse() {
        assert_eq!(parse(r#"{"t":"action","id":"begin"}"#), ClientMsg::Action { id: "begin".into() });
        assert_eq!(parse(r#"{"t":"emote","id":3}"#), ClientMsg::Emote { id: 3 });
        assert!(serde_json::from_str::<ClientMsg>(r#"{"t":"emote","id":-1}"#).is_err());
    }

    #[test]
    fn server_messages_have_stable_shape() {
        let v = |view, tools| ServerMsg::View { view, tools, board: false, cheer: false }.json();
        let lobby = PhoneView::Lobby { title: "Sala".into(), text: "".into(), ready: true };
        assert_eq!(v(lobby, vec![]), r#"{"t":"view","view":{"screen":"lobby","title":"Sala","text":"","ready":true},"board":false}"#);
        // La acción se queda en el PC: al móvil solo le llega con qué identificador pedirla.
        let menu = PhoneView::Menu {
            title: "Sala".into(),
            text: "".into(),
            nav: false,
            groups: vec![Group { title: "Jugadores".into(), buttons: vec![Button::new("n:2", "2", UiAction::SetPlayers(2)).on(true)] }],
        };
        let json = v(menu, vec![]);
        assert!(json.contains(r#""groups":[{"title":"Jugadores","buttons":[{"id":"n:2","label":"2","style":"","on":true}]}]"#), "{json}");
        let state = BoardState { volcano: Some(2), dragon: 4, turn: vec![1], tiles: vec!["start"], ..Default::default() };
        assert_eq!(ServerMsg::BoardState(state).json(), r#"{"t":"board_state","round":0,"tiles":["start"],"under":[],"players":[],"turn":[1],"volcano":2,"dragon":4}"#);
        assert_eq!(ServerMsg::Buzz { pattern: Haptic::Turn.pattern() }.json(), r#"{"t":"buzz","pattern":[45,60,45]}"#);
        assert_eq!(ServerMsg::Full.json(), r#"{"t":"full"}"#);
    }

    #[test]
    fn pads_have_stable_shape_and_know_their_keys() {
        let v = |pad| serde_json::to_string(&PhoneView::Pad { title: "T".into(), text: "".into(), enabled: true, pad }).unwrap();
        assert_eq!(v(Pad::Colors { lit: Some(2) }), r#"{"screen":"pad","title":"T","text":"","enabled":true,"pad":{"kind":"colors","lit":2}}"#);
        assert!(v(Pad::Shake { rhythm: Some(Rhythm { beat: 7, bpm: 96 }) }).contains(r#""rhythm":{"beat":7,"bpm":96}"#));
        let secret = Pad::Secret { options: vec![Choice::new("1", "#fff"), Choice::new("3", "#fff").off(true)], picked: None };
        assert_eq!([0, 1, 2].map(|k| secret.accepts(k)), [true, false, false]);
        assert!(v(secret).contains(r##""options":[{"label":"1","color":"#fff"},{"label":"3","color":"#fff","off":true}],"picked":null"##));
        assert!(Pad::Sides.accepts(1) && !Pad::Sides.accepts(2) && !Pad::Colors { lit: None }.accepts(4));
        assert!(Pad::Targets { cols: 3, holes: vec![0; 9] }.accepts(8));
        assert!(!Pad::Mash { label: "".into() }.accepts(0));
        let brawl = |breath, tired| Pad::Brawl { keys: vec![Choice::new("Alto", "#ff5d8f"); 4], breath, tired };
        assert!(brawl(50, false).accepts(3) && !brawl(50, false).accepts(4));
        assert!(brawl(50, false).still() == brawl(85, false).still() && brawl(0, true).still() != brawl(0, false).still());
        assert!(Pad::Dirs { picked: None }.accepts(3) && !Pad::Dirs { picked: None }.accepts(4));
        assert!(v(Pad::Joystick { action: Some("¡EMPUJA!".into()), ready: true }).contains(r#""pad":{"kind":"joystick","action":"¡EMPUJA!","ready":true}"#));
        assert!(v(Pad::Arena { round: true, hint: "".into(), marks: vec![[0.5, -1.0]] }).contains(r#""kind":"arena","round":true,"hint":"","marks":[[0.5,-1.0]]"#));
        assert!(v(Pad::Flick { label: "".into(), balance: true }).contains(r#""kind":"flick","label":"","balance":true"#));
        assert!(v(Pad::Hold { label: "¡CORRE!".into() }).contains(r#""kind":"hold""#));
        let steer = |g| Pad::Steer { action: Some("¡SALTA!".into()), ready: true, hold: true, flat: false, gauge: Some(g) };
        assert!(v(steer(80)).contains(r#""kind":"steer","action":"¡SALTA!","ready":true,"hold":true,"flat":false,"gauge":80"#));
        assert!(steer(1).holds() && steer(80).still() == steer(20).still() && steer(80).still() != steer(0).still());
        assert!(v(Pad::Upright).contains(r#""kind":"upright""#));
        let rope = |both| Pad::Rope { both, rhythm: Rhythm { beat: 3, bpm: 80 }, wind: 1, high: [true, false] };
        assert!(v(rope(true)).contains(r#""pad":{"kind":"rope","both":true,"rhythm":{"beat":3,"bpm":80},"wind":1,"high":[true,false]}"#));
        assert!(rope(true).accepts(1) && !rope(true).accepts(2) && !rope(false).accepts(0) && rope(false).holds());
        let grid = Pad::Grid { cols: 2, cells: vec![Square::new("A", "#fff").lit(true), Square::default().off(true)], hint: "".into() };
        assert_eq!([0, 1, 2].map(|k| grid.accepts(k)), [true, false, false]);
        assert!(v(grid).contains(r##""cells":[{"label":"A","color":"#fff","lit":true},{"off":true}]"##));
        let powers = Pad::Powers { list: vec![Power { label: "Patada", icon: "pie", charge: 100 }, Power { label: "Ronquido", icon: "soplo", charge: 40 }] };
        assert_eq!([0, 1, 2].map(|k| powers.accepts(k)), [true, false, false]);
        assert!(v(powers).contains(r#""kind":"powers","list":[{"label":"Patada","icon":"pie","charge":100}"#));
        let bid = |money, picked| Pad::Bid { max: 50, money, picked };
        assert!(bid(100, None).accepts(50) && !bid(100, None).accepts(51) && !bid(30, None).accepts(31) && !bid(100, Some(3)).accepts(3));
        assert!(Pad::Aim { action: None }.aims() && Pad::Dash { label: "".into(), stop: true }.holds());
        let twin = Pad::Twin { actions: ["¡A!".into(), "¡B!".into()], ready: [true, false], charge: None };
        assert!(twin.accepts(1) && !twin.accepts(2) && v(twin).contains(r#""pad":{"kind":"twin","actions":["¡A!","¡B!"],"ready":[true,false]}"#));
        assert!(v(Pad::Twin { actions: ["A".into(), "B".into()], ready: [true; 2], charge: Some(40) }).contains(r#""charge":40"#));
    }

    #[test]
    fn party_cells_have_stable_shape_and_know_their_keys() {
        let cells = vec![Cell::new("Tren 4").icon("🚆").sub("5 monedas").key(0), Cell::new("Taxi").key(1).off(true), Cell { back: true, ..Cell::default() }];
        let view = PhoneView::Party { title: "T".into(), text: "".into(), stats: vec!["10".into()], sections: vec![Section::new("cartas", "Tu mano", 3, cells)], action: None };
        assert_eq!([0, 1, 2].map(|k| view.accepts(k)), [true, false, false]);
        assert!(!view.shakes());
        let json = serde_json::to_string(&view).unwrap();
        assert!(json.contains(r#""sections":[{"title":"Tu mano","look":"cartas","cols":3,"cells":[{"key":0,"icon":"🚆","label":"Tren 4","sub":"5 monedas"},{"key":1,"label":"Taxi","off":true},{"back":true}]}],"action":null"#), "{json}");
    }

    #[test]
    fn look_covers_every_trait() {
        assert_eq!(look_info().outfits.len(), Field::Outfit.count());
        assert_eq!(field_infos().len(), Field::ALL.len());
    }

    #[test]
    fn field_keys_match_the_avatar_json() {
        let json = serde_json::to_value(AvatarSpec::default()).unwrap();
        for f in field_infos() {
            assert!(json.get(f.key).is_some(), "{}", f.key);
            assert!(f.names.is_some() != f.colors.is_some());
        }
    }
}
