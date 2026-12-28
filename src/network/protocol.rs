//! Protocolo JSON por WebSocket entre móvil y PC. Documentado en `CLAUDE.md`.

use serde::{Deserialize, Serialize};

use crate::avatar::build::{OutfitLook, css, outfit_looks};
use crate::avatar::{AvatarSpec, Field, face};
use crate::ui::UiAction;

/// Mensajes del móvil al PC.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum ClientMsg {
    /// Primer mensaje. `token` vacío la primera vez; después, el recibido en `welcome`.
    Hello {
        #[serde(default)]
        token: String,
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
    /// Acelerómetro con gravedad, en m/s².
    Motion { x: f32, y: f32, z: f32 },
    /// Orientación en grados.
    Orientation { alpha: f32, beta: f32, gamma: f32 },
    Ping { ts: f64 },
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
    },
    /// Trazado de la isla y qué es cada casilla. Una vez por conexión.
    BoardMap(BoardMap),
    /// Situación de la partida; cada vez que cambia.
    BoardState(BoardState),
    /// Vibración, en milisegundos: vibra, para, vibra…
    Buzz { pattern: &'static [u16] },
    Pong { ts: f64 },
    /// No quedan asientos.
    Full,
}

impl ServerMsg {
    pub fn json(&self) -> String {
        serde_json::to_string(self).expect("los mensajes propios siempre son serializables")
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
    /// Clase de color de la web: "", "azul", "verde", "oro", "gris" o "grande".
    pub style: &'static str,
    /// Opción elegida.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub on: bool,
    /// Aún no se puede jugar.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub soon: bool,
    /// Lo que hace en el PC. Sin acción, lo resuelve el propio móvil (elegir avatar).
    #[serde(skip)]
    pub action: Option<UiAction>,
}

impl Button {
    pub fn new(id: impl Into<String>, label: impl Into<String>, action: UiAction) -> Self {
        Self { id: id.into(), label: label.into(), style: "", on: false, soon: false, action: Some(action) }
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
    /// Color del iris según los ojos (fila) y el pelo (columna).
    iris: Vec<Vec<String>>,
}

pub fn look_info() -> LookInfo {
    let iris = |eyes: usize| (0..Field::HairColor.count()).map(|h| css(face::iris(&AvatarSpec { eyes: eyes as u8, hair_color: h as u8, ..Default::default() }))).collect();
    LookInfo { outfits: outfit_looks(), iris: (0..Field::Eyes.count()).map(iris).collect() }
}

/// Trazado de la isla visto desde arriba, en unidades del mundo.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct BoardMap {
    /// Centro de las casillas 0 a 73.
    pub isle: Vec<[f32; 2]>,
    /// Y de las 10 del Inframundo.
    pub under: Vec<[f32; 2]>,
    /// Casilla de la isla en la que desemboca el Inframundo.
    pub exit: usize,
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
        Field::Skin => "skin",
        Field::Hair => "hair",
        Field::HairColor => "hair_color",
        Field::Eyes => "eyes",
        Field::Brows => "brows",
        Field::Nose => "nose",
        Field::Mouth => "mouth",
        Field::Hat => "hat",
        Field::Outfit => "outfit",
        Field::Height => "height",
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
    Roll { title: String, text: String },
    /// Mando de minijuego: un botón de acción a medida.
    Play {
        title: String,
        text: String,
        button: String,
        enabled: bool,
        /// Indica que un segundo toque hace algo distinto.
        double: bool,
    },
    Result { title: String, place: usize, text: String, buttons: Vec<Button> },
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
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(s: &str) -> ClientMsg {
        serde_json::from_str(s).unwrap()
    }

    #[test]
    fn client_messages_parse() {
        assert_eq!(parse(r#"{"t":"hello"}"#), ClientMsg::Hello { token: "".into() });
        assert_eq!(parse(r#"{"t":"press"}"#), ClientMsg::Press);
        assert_eq!(parse(r#"{"t":"nav","dir":"left"}"#), ClientMsg::Nav { dir: NavDir::Left });
        assert_eq!(parse(r#"{"t":"motion","x":1,"y":2.5,"z":-9.8}"#), ClientMsg::Motion { x: 1.0, y: 2.5, z: -9.8 });
        let ClientMsg::Avatar { avatar } = parse(r#"{"t":"avatar","avatar":{"name":"Eva","hair":3}}"#) else {
            panic!()
        };
        assert_eq!((avatar.name.as_str(), avatar.hair), ("Eva", 3));
    }

    #[test]
    fn bad_messages_are_errors_not_panics() {
        for s in ["", "{}", "[]", r#"{"t":"rm"}"#, r#"{"t":"nav","dir":"x"}"#, r#"{"t":"avatar","avatar":{"skin":999}}"#] {
            assert!(serde_json::from_str::<ClientMsg>(s).is_err(), "{s}");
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
        let v = |view, tools| ServerMsg::View { view, tools, board: false }.json();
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
        let state = BoardState { volcano: Some(2), turn: vec![1], tiles: vec!["start"], ..Default::default() };
        assert_eq!(ServerMsg::BoardState(state).json(), r#"{"t":"board_state","round":0,"tiles":["start"],"under":[],"players":[],"turn":[1],"volcano":2}"#);
        assert_eq!(ServerMsg::Buzz { pattern: Haptic::Turn.pattern() }.json(), r#"{"t":"buzz","pattern":[45,60,45]}"#);
        assert_eq!(ServerMsg::Full.json(), r#"{"t":"full"}"#);
    }

    #[test]
    fn look_covers_every_trait() {
        let l = look_info();
        assert_eq!((l.outfits.len(), l.iris.len(), l.iris[0].len()), (Field::Outfit.count(), Field::Eyes.count(), Field::HairColor.count()));
        assert!(l.iris.iter().flatten().all(|c| c.len() == 7 && c.starts_with('#')));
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
