//! Datos de un avatar: índices a paletas y estilos. Es lo que viaja por la red y se
//! guarda en `avatars.json`.

use bevy::prelude::*;
use rand::Rng;
use serde::{Deserialize, Serialize};

pub const NAME_MAX: usize = 12;
/// Tope de avatares guardados, para que un móvil no pueda llenar el disco.
pub const LIBRARY_MAX: usize = 60;

pub const SKINS: [u32; 6] = [0xffe3cc, 0xfbcfa4, 0xe9b07f, 0xc98a58, 0x99603a, 0x6b4129];
pub const HAIR_COLORS: [u32; 8] = [
    0x2b2320, 0x5a3a26, 0x8f5a2f, 0xd9a24a, 0xf3d98b, 0xc7502e, 0xb9bcc4, 0xf28ac0,
];
pub const OUTFITS: [u32; 14] = [
    0x2f9bff, 0xf5464f, 0x35c065, 0xffc928, 0x9b5cf0, 0xff8a2a, 0x1fc8c0, 0xff6fb5, 0x3d4a66,
    0xf7f7fa, 0x8a5a3c, 0xa6e04a, 0xaec3d6, 0x262733,
];

/// Iris: marrón, azul, verde, avellana, gris, ámbar, negro y violeta.
pub const EYE_COLORS: [u32; 8] = [0x7b4a2a, 0x2f7fd0, 0x3d9a5a, 0x8a7a3a, 0x7d8b9c, 0xd08a24, 0x2e2630, 0x7a4fd0];

/// Los nuevos van al final: el número es lo que se guarda en `avatars.json`.
pub const HAIR_NAMES: [&str; 17] = [
    "Calvo", "Corto clásico", "Flequillo moderno", "Despeinado", "Rizos", "Largo liso", "Coletas dobles", "Moño", "Cresta",
    "Tupé", "Media melena", "Coleta alta", "Afro", "Melena ondulada", "Pañuelo", "Gorro de lana", "Rapado",
];
pub const EYE_NAMES: [&str; 6] = ["Redondos", "Ovalados", "Grandes", "Risueños", "Con sueño", "Brillantes"];
pub const BROW_NAMES: [&str; 5] = ["Suaves", "Rectas", "Decididas", "Preocupadas", "Pobladas"];
pub const NOSE_NAMES: [&str; 4] = ["Botón", "Redonda", "Larga", "Chata"];
pub const MOUTH_NAMES: [&str; 6] = ["Sonrisa", "Risa", "Pícara", "Serena", "Sorpresa", "Dientes"];
pub const HAT_NAMES: [&str; 10] = ["Nada", "Chistera", "Gorra", "Corona", "Gafas", "Lazo", "Auriculares", "Gafas de sol", "Sombrero de paja", "Diadema"];
pub const DETAIL_NAMES: [&str; 8] = ["Ninguno", "Pecas", "Colorete", "Bigote", "Barba corta", "Perilla", "Lunar", "Pecas y colorete"];
/// Decide la silueta, las pestañas y el bono «Chicos/Chicas» de Trío de colores.
pub const BODY_NAMES: [&str; 2] = ["Chico", "Chica"];
pub const HEIGHT_NAMES: [&str; 5] = ["Muy bajito", "Bajito", "Normal", "Alto", "Altísimo"];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AvatarSpec {
    pub id: String,
    pub name: String,
    pub skin: u8,
    pub hair: u8,
    pub hair_color: u8,
    pub eyes: u8,
    pub brows: u8,
    pub nose: u8,
    pub mouth: u8,
    pub hat: u8,
    pub outfit: u8,
    pub height: u8,
    pub eye_color: u8,
    pub detail: u8,
    pub body: u8,
}

impl Default for AvatarSpec {
    fn default() -> Self {
        Self::preset("", "Jugador", [1, 1, 1, 0, 0, 0, 0, 0, 0, 2, 0, 0, 0])
    }
}

/// Rasgos editables, en el orden en que los muestra el Estudio.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Field {
    Body,
    Skin,
    Hair,
    HairColor,
    Eyes,
    EyeColor,
    Brows,
    Nose,
    Mouth,
    Detail,
    Hat,
    Outfit,
    Height,
}

impl Field {
    pub const ALL: [Field; 13] = [
        Field::Body, Field::Skin, Field::Hair, Field::HairColor, Field::Eyes, Field::EyeColor, Field::Brows,
        Field::Nose, Field::Mouth, Field::Detail, Field::Hat, Field::Outfit, Field::Height,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Field::Body => "Estilo base",
            Field::Skin => "Piel",
            Field::Hair => "Peinado",
            Field::HairColor => "Color de pelo",
            Field::Eyes => "Ojos",
            Field::EyeColor => "Color de ojos",
            Field::Brows => "Cejas",
            Field::Nose => "Nariz",
            Field::Mouth => "Boca",
            Field::Detail => "Detalles",
            Field::Hat => "Complemento",
            Field::Outfit => "Ropa",
            Field::Height => "Altura",
        }
    }

    pub fn count(self) -> usize {
        match self {
            Field::Body => BODY_NAMES.len(),
            Field::Detail => DETAIL_NAMES.len(),
            Field::EyeColor => EYE_COLORS.len(),
            Field::Skin => SKINS.len(),
            Field::Hair => HAIR_NAMES.len(),
            Field::HairColor => HAIR_COLORS.len(),
            Field::Eyes => EYE_NAMES.len(),
            Field::Brows => BROW_NAMES.len(),
            Field::Nose => NOSE_NAMES.len(),
            Field::Mouth => MOUTH_NAMES.len(),
            Field::Hat => HAT_NAMES.len(),
            Field::Outfit => OUTFITS.len(),
            Field::Height => HEIGHT_NAMES.len(),
        }
    }

    pub fn names(self) -> Option<&'static [&'static str]> {
        Some(match self {
            Field::Body => &BODY_NAMES,
            Field::Detail => &DETAIL_NAMES,
            Field::Hair => &HAIR_NAMES,
            Field::Eyes => &EYE_NAMES,
            Field::Brows => &BROW_NAMES,
            Field::Nose => &NOSE_NAMES,
            Field::Mouth => &MOUTH_NAMES,
            Field::Hat => &HAT_NAMES,
            Field::Height => &HEIGHT_NAMES,
            Field::Skin | Field::HairColor | Field::EyeColor | Field::Outfit => return None,
        })
    }

    pub fn palette(self) -> Option<&'static [u32]> {
        Some(match self {
            Field::Skin => &SKINS,
            Field::HairColor => &HAIR_COLORS,
            Field::EyeColor => &EYE_COLORS,
            Field::Outfit => &OUTFITS,
            _ => return None,
        })
    }
}

impl AvatarSpec {
    /// `look`: piel, pelo, color de pelo, ojos, cejas, nariz, boca, complemento, ropa, altura,
    /// color de ojos, detalles y estilo base.
    pub fn preset(id: &str, name: &str, look: [u8; 13]) -> Self {
        let [skin, hair, hair_color, eyes, brows, nose, mouth, hat, outfit, height, eye_color, detail, body] = look;
        Self {
            id: id.into(),
            name: name.into(),
            skin, hair, hair_color, eyes, brows, nose, mouth, hat, outfit, height, eye_color, detail, body,
        }
    }

    pub fn is_girl(&self) -> bool {
        self.body == 1
    }

    pub fn random(rng: &mut impl Rng) -> Self {
        let mut a = Self::default();
        for f in Field::ALL {
            *a.field_mut(f) = rng.random_range(0..f.count()) as u8;
        }
        a
    }

    pub fn field(&self, f: Field) -> u8 {
        match f {
            Field::Body => self.body,
            Field::Detail => self.detail,
            Field::EyeColor => self.eye_color,
            Field::Skin => self.skin,
            Field::Hair => self.hair,
            Field::HairColor => self.hair_color,
            Field::Eyes => self.eyes,
            Field::Brows => self.brows,
            Field::Nose => self.nose,
            Field::Mouth => self.mouth,
            Field::Hat => self.hat,
            Field::Outfit => self.outfit,
            Field::Height => self.height,
        }
    }

    pub fn field_mut(&mut self, f: Field) -> &mut u8 {
        match f {
            Field::Body => &mut self.body,
            Field::Detail => &mut self.detail,
            Field::EyeColor => &mut self.eye_color,
            Field::Skin => &mut self.skin,
            Field::Hair => &mut self.hair,
            Field::HairColor => &mut self.hair_color,
            Field::Eyes => &mut self.eyes,
            Field::Brows => &mut self.brows,
            Field::Nose => &mut self.nose,
            Field::Mouth => &mut self.mouth,
            Field::Hat => &mut self.hat,
            Field::Outfit => &mut self.outfit,
            Field::Height => &mut self.height,
        }
    }

    /// Avanza o retrocede un rasgo dando la vuelta al llegar al final.
    pub fn step(&mut self, f: Field, delta: i32) {
        let n = f.count() as i32;
        let v = self.field_mut(f);
        *v = (*v as i32 + delta).rem_euclid(n) as u8;
    }

    /// Deja el avatar en un estado siempre dibujable, venga de donde venga.
    pub fn sanitize(&mut self) {
        for f in Field::ALL {
            let max = f.count() as u8 - 1;
            let v = self.field_mut(f);
            *v = (*v).min(max);
        }
        self.name = clean_name(&self.name);
        if self.name.is_empty() {
            self.name = "Jugador".into();
        }
        self.id.retain(|c| c.is_ascii_alphanumeric() || c == '-');
        self.id.truncate(40);
    }

    /// Clave de aspecto: dos avatares con la misma clave se ven igual.
    pub fn look_key(&self) -> [u8; 13] {
        Field::ALL.map(|f| self.field(f))
    }

    pub fn scale(&self) -> f32 {
        0.84 + 0.08 * self.height as f32
    }

    /// Michael, el anfitrión. No aparece en la biblioteca.
    pub fn michael() -> Self {
        Self::preset("michael", "Michael", [1, 2, 1, 1, 0, 1, 1, 1, 4, 3, 0, 0, 0])
    }

    pub fn is_michael(&self) -> bool {
        self.id == "michael"
    }
}

/// Solo caracteres que la fuente incluida sabe dibujar.
pub fn clean_name(raw: &str) -> String {
    let ok = |c: &char| {
        c.is_ascii_alphanumeric() || " .-_'!áéíóúüñçàèòïÁÉÍÓÚÜÑÇÀÈÒ".contains(*c)
    };
    let s: String = raw.chars().filter(ok).collect();
    s.trim_start().chars().take(NAME_MAX).collect::<String>().trim_end().to_string()
}

#[derive(Resource, Clone, Debug, Serialize, Deserialize)]
pub struct AvatarLibrary {
    pub avatars: Vec<AvatarSpec>,
    /// Con qué reparto de fábrica se guardó. Los archivos de antes no lo llevan.
    #[serde(default)]
    pub cast: u32,
}

/// Versión de `presets`: al subirla, las bibliotecas guardadas reciben los personajes nuevos.
const CAST: u32 = 2;

impl Default for AvatarLibrary {
    fn default() -> Self {
        Self { avatars: presets(), cast: CAST }
    }
}

impl AvatarLibrary {
    /// Inserta o actualiza por `id`. Devuelve `false` si la biblioteca está llena.
    pub fn upsert(&mut self, spec: AvatarSpec) -> bool {
        if let Some(a) = self.avatars.iter_mut().find(|a| a.id == spec.id) {
            *a = spec;
        } else if self.avatars.len() < LIBRARY_MAX {
            self.avatars.push(spec);
        } else {
            return false;
        }
        true
    }

    /// Repara un archivo editado a mano: valores fuera de rango, ids repetidos o lista vacía.
    pub fn sanitize(&mut self) {
        let mut seen = std::collections::HashSet::new();
        for a in &mut self.avatars {
            a.sanitize();
        }
        self.avatars.retain(|a| !a.id.is_empty() && seen.insert(a.id.clone()));
        self.avatars.truncate(LIBRARY_MAX);
        if self.avatars.is_empty() {
            *self = Self::default();
        }
        if self.cast < CAST {
            self.update_cast();
        }
    }

    /// Una biblioteca de la versión anterior: los de fábrica que nadie ha tocado estrenan
    /// aspecto y se suman los nuevos. Los avatares de cada cual no cambian.
    fn update_cast(&mut self) {
        self.cast = CAST;
        for new in presets() {
            let room = self.avatars.len() < LIBRARY_MAX;
            match self.avatars.iter_mut().find(|a| a.id == new.id) {
                Some(old) if old.name == new.name => *old = new,
                Some(_) => {}
                None if room => self.avatars.push(new),
                None => {}
            }
        }
    }

    /// Primer avatar que no esté ya en uso.
    pub fn first_free(&self, used: &[String]) -> AvatarSpec {
        self.avatars
            .iter()
            .find(|a| !used.contains(&a.id))
            .cloned()
            // Con la biblioteca agotada se tira de los de fábrica: nadie va repetido.
            .or_else(|| presets().into_iter().find(|a| !used.contains(&a.id)))
            .or(self.avatars.first().cloned())
            .unwrap_or_default()
    }
}

/// Reparto de fábrica: ocho chicos y ocho chicas.
pub fn presets() -> Vec<AvatarSpec> {
    [
        ("Paquito", [1, 3, 1, 0, 2, 1, 1, 0, 0, 2, 2, 1, 0]),
        ("Croqueta", [2, 7, 6, 1, 0, 1, 0, 4, 4, 0, 0, 2, 1]),
        ("Turbo", [4, 8, 5, 2, 2, 0, 5, 0, 5, 3, 5, 0, 0]),
        ("Lola Mento", [0, 13, 7, 5, 0, 0, 1, 5, 6, 2, 7, 7, 1]),
        ("Capi Churro", [3, 1, 0, 1, 4, 2, 2, 2, 1, 4, 0, 4, 0]),
        ("Rizos", [5, 12, 0, 2, 0, 3, 5, 9, 3, 1, 0, 0, 1]),
        ("Rey Gazpacho", [1, 9, 3, 1, 4, 1, 3, 3, 2, 1, 1, 3, 0]),
        ("DJ Tortilla", [2, 6, 2, 0, 1, 0, 1, 6, 7, 3, 3, 1, 1]),
        ("Don Picante", [2, 9, 1, 0, 2, 2, 2, 7, 11, 3, 3, 5, 0]),
        ("Vega", [3, 11, 0, 5, 0, 0, 5, 0, 8, 3, 5, 0, 1]),
        ("Tío Fideo", [0, 0, 6, 4, 4, 2, 3, 4, 10, 4, 4, 3, 0]),
        ("Martina", [1, 10, 2, 2, 0, 0, 0, 0, 9, 2, 2, 1, 1]),
        ("Bruno", [4, 16, 0, 1, 1, 3, 0, 0, 2, 3, 6, 4, 0]),
        ("Greta", [0, 5, 4, 0, 2, 0, 1, 8, 0, 1, 1, 0, 1]),
        ("Leo Polar", [5, 15, 0, 0, 0, 1, 5, 0, 5, 2, 0, 0, 0]),
        ("Carmina", [2, 14, 1, 5, 2, 0, 2, 0, 1, 2, 0, 6, 1]),
    ]
    .iter()
    .enumerate()
    .map(|(i, (name, look))| AvatarSpec::preset(&format!("pre-{}", i + 1), name, *look))
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_are_sixteen_valid_and_balanced() {
        let p = presets();
        assert_eq!(p.len(), 16);
        assert_eq!(p.iter().filter(|a| a.is_girl()).count(), 8);
        let looks: std::collections::HashSet<_> = p.iter().map(AvatarSpec::look_key).collect();
        assert_eq!(looks.len(), 16);
        for a in &p {
            let mut b = a.clone();
            b.sanitize();
            assert_eq!(&b, a, "el predefinido {} no es válido", a.name);
        }
        let mut lib = AvatarLibrary::default();
        lib.sanitize();
        assert_eq!(lib.avatars.len(), 16);
    }

    #[test]
    fn sanitize_fixes_hostile_values() {
        let mut a = AvatarSpec {
            id: "../../etc/passwd".into(),
            name: "  <script>alert(1)</script>ñandú".into(),
            skin: 200, hair: 255, hat: 99,
            ..default()
        };
        a.sanitize();
        assert!(!a.name.contains('<') && a.name.chars().count() <= NAME_MAX);
        assert!(!a.id.contains('/') && !a.id.contains('.'));
        assert!((a.skin as usize) < SKINS.len() && (a.hair as usize) < HAIR_NAMES.len());
        a.name = "😀😀".into();
        a.sanitize();
        assert_eq!(a.name, "Jugador");
        assert_eq!(clean_name(" Íñigo Ñu "), "Íñigo Ñu");
        assert_eq!(clean_name("Begoña"), "Begoña");
    }

    #[test]
    fn step_wraps_around() {
        let mut a = AvatarSpec::default();
        for f in Field::ALL {
            let start = a.field(f);
            (0..f.count()).for_each(|_| a.step(f, 1));
            assert_eq!(a.field(f), start);
            a.step(f, -1);
            a.step(f, 1);
            assert_eq!(a.field(f), start);
        }
    }

    #[test]
    fn json_roundtrip_and_missing_fields() {
        let a = presets().remove(3);
        let s = serde_json::to_string(&a).unwrap();
        assert_eq!(serde_json::from_str::<AvatarSpec>(&s).unwrap(), a);
        let partial: AvatarSpec = serde_json::from_str(r#"{"id":"x","name":"Ana"}"#).unwrap();
        assert_eq!(partial.name, "Ana");
        // Un avatar guardado antes de que hubiera color de ojos, detalles y estilo base.
        let old: AvatarSpec = serde_json::from_str(r#"{"id":"m-1","name":"Eva","skin":2,"hair":8,"hat":6,"height":4}"#).unwrap();
        assert_eq!((old.hair, old.hat, old.eye_color, old.detail, old.body), (8, 6, 0, 0, 0));
    }

    #[test]
    fn old_libraries_get_the_new_cast_once() {
        let old = r#"{"avatars":[{"id":"pre-1","name":"Paquito","hair":1},{"id":"pre-2","name":"Mi yaya"},{"id":"m-1","name":"Eva","hair":4}]}"#;
        let mut lib: AvatarLibrary = serde_json::from_str(old).unwrap();
        lib.sanitize();
        assert_eq!(lib.avatars.len(), 17);
        assert_eq!(lib.avatars[0], presets()[0]);
        assert_eq!((lib.avatars[1].name.as_str(), lib.avatars[2].hair), ("Mi yaya", 4), "lo de cada cual no se toca");
        lib.avatars.retain(|a| a.id != "pre-9");
        lib.sanitize();
        assert_eq!(lib.avatars.len(), 16, "lo borrado después no vuelve");
    }

    #[test]
    fn creator_has_the_promised_choices() {
        assert!(HAIR_NAMES.len() >= 15 && EYE_COLORS.len() == 8 && BODY_NAMES == ["Chico", "Chica"]);
    }

    #[test]
    fn library_upsert_and_free() {
        let mut lib = AvatarLibrary::default();
        let mut a = lib.avatars[0].clone();
        a.name = "Nuevo".into();
        assert!(lib.upsert(a));
        assert_eq!(lib.avatars.len(), 16);
        assert_eq!(lib.avatars[0].name, "Nuevo");
        let used = vec![lib.avatars[0].id.clone()];
        assert_eq!(lib.first_free(&used).id, "pre-2");
        for i in 0..200 {
            lib.upsert(AvatarSpec { id: format!("m-{i}"), ..default() });
        }
        assert_eq!(lib.avatars.len(), LIBRARY_MAX);
    }
}
