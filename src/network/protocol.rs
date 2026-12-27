//! Protocolo JSON por WebSocket entre móvil y PC. Documentado en `CLAUDE.md`.

use serde::{Deserialize, Serialize};

use crate::avatar::{AvatarSpec, Field};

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
    },
    /// Avatar actual del asiento y biblioteca completa para elegir.
    Avatars { mine: AvatarSpec, library: Vec<AvatarSpec> },
    View { view: PhoneView },
    Pong { ts: f64 },
    /// No quedan asientos.
    Full,
}

impl ServerMsg {
    pub fn json(&self) -> String {
        serde_json::to_string(self).expect("los mensajes propios siempre son serializables")
    }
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
    /// Cruceta para navegar por los menús (jugador 1).
    Nav { title: String },
    Wait { title: String, text: String, edit: bool },
    /// Sala. `host` añade la cruceta.
    Lobby { title: String, ready: bool, host: bool },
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
    Result { title: String, place: usize, text: String, host: bool },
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
    fn server_messages_have_stable_shape() {
        let v = ServerMsg::View {
            view: PhoneView::Lobby { title: "Sala".into(), ready: true, host: false },
        };
        assert_eq!(v.json(), r#"{"t":"view","view":{"screen":"lobby","title":"Sala","ready":true,"host":false}}"#);
        assert_eq!(ServerMsg::Full.json(), r#"{"t":"full"}"#);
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
