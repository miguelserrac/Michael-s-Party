//! Persistencia en JSON junto al ejecutable: `avatars.json`, `records.json` y, si se toca
//! algún ajuste de sonido, `settings.json`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use bevy::prelude::*;
use serde::{Deserialize, Serialize, de::DeserializeOwned};

use crate::avatar::AvatarLibrary;
use crate::minigames::MinigameId;
use crate::music::Settings;

/// Carpeta de datos: la del ejecutable, o la actual si no se puede escribir en ella.
pub fn data_dir() -> PathBuf {
    let exe = std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf));
    match exe {
        Some(dir) if writable(&dir) => dir,
        _ => PathBuf::from("."),
    }
}

fn writable(dir: &Path) -> bool {
    let probe = dir.join(".michaels-party-prueba");
    let ok = std::fs::write(&probe, b"").is_ok();
    let _ = std::fs::remove_file(probe);
    ok
}

/// Lee un JSON. Si está dañado lo aparta como `.bak` para no perder datos del usuario.
fn load<T: DeserializeOwned + Default>(path: &Path) -> T {
    load_with(path, |s| serde_json::from_str(s))
}

fn load_with<T: Default>(path: &Path, parse: impl Fn(&str) -> serde_json::Result<T>) -> T {
    let Ok(text) = std::fs::read_to_string(path) else {
        return T::default();
    };
    parse(&text).unwrap_or_else(|e| {
        warn!("{} está dañado ({e}); se guarda copia y se empieza de cero", path.display());
        let _ = std::fs::rename(path, path.with_extension("json.bak"));
        T::default()
    })
}

/// Escribe en un temporal y renombra, para no dejar archivos a medias.
fn save<T: Serialize>(path: &Path, value: &T) {
    let tmp = path.with_extension("json.tmp");
    let result = serde_json::to_string_pretty(value)
        .map_err(std::io::Error::other)
        .and_then(|s| std::fs::write(&tmp, s))
        .and_then(|_| std::fs::rename(&tmp, path));
    if let Err(e) = result {
        error!("No se pudo guardar {}: {e}", path.display());
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Best {
    pub name: String,
    pub value: f32,
}

#[derive(Resource, Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Records {
    pub island_games: u32,
    /// Victorias en Isla Aventura por nombre de avatar.
    pub island_wins: BTreeMap<String, u32>,
    /// Menor número de rondas para coronar la isla.
    pub island_rounds: Option<Best>,
    pub minigames_played: u32,
    pub minigame_wins: BTreeMap<String, u32>,
    /// Centímetros (menos es mejor).
    pub barrels_cm: Option<Best>,
    /// Segundos de error (menos es mejor).
    pub mental_error: Option<Best>,
    /// Segundos en pie (más es mejor).
    pub ring_seconds: Option<Best>,
    /// Mejor marca de los demás minijuegos, por su identificador (`MinigameId::slug`).
    pub marks: BTreeMap<String, Best>,
    /// Test de la amistad: mejor nota, de 0 a 100, con los nombres de la pareja.
    pub friendship: Option<Best>,
    /// Barco balancín: se ha superado Experto y está abierta la contrarreloj.
    pub boat_expert: bool,
    /// Y su mejor tiempo, en segundos.
    pub boat_time: Option<Best>,
    /// Emparejados: más puntos en una partida.
    pub pairs: Option<Best>,
}

impl Records {
    /// Mejor marca de un minijuego.
    pub fn best(&self, id: MinigameId) -> Option<&Best> {
        match id {
            MinigameId::Barrels => self.barrels_cm.as_ref(),
            MinigameId::MentalCount => self.mental_error.as_ref(),
            MinigameId::SeismicRing => self.ring_seconds.as_ref(),
            _ => self.marks.get(id.slug()),
        }
    }

    /// Apunta una marca si mejora la que había.
    pub fn mark(&mut self, id: MinigameId, name: &str, value: f32) -> bool {
        let lower = id.mark().lower;
        match id {
            MinigameId::Barrels => improve(&mut self.barrels_cm, name, value, lower),
            MinigameId::MentalCount => improve(&mut self.mental_error, name, value, lower),
            MinigameId::SeismicRing => improve(&mut self.ring_seconds, name, value, lower),
            _ => {
                let mut slot = self.marks.remove(id.slug());
                let new = improve(&mut slot, name, value, lower);
                self.marks.extend(slot.map(|b| (id.slug().to_string(), b)));
                new
            }
        }
    }
}

/// Actualiza una marca y dice si es un récord nuevo.
pub fn improve(slot: &mut Option<Best>, name: &str, value: f32, lower_is_better: bool) -> bool {
    let better = slot.as_ref().is_none_or(|b| {
        if lower_is_better { value < b.value } else { value > b.value }
    });
    if better {
        *slot = Some(Best { name: name.into(), value });
    }
    better
}

pub fn top(wins: &BTreeMap<String, u32>, n: usize) -> Vec<(&str, u32)> {
    let mut v: Vec<_> = wins.iter().map(|(k, w)| (k.as_str(), *w)).collect();
    v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
    v.truncate(n);
    v
}

#[derive(Resource)]
struct DataDir(PathBuf);

/// Carga y guarda en la carpeta indicada; con `None` (pruebas) todo queda en memoria.
pub struct StoragePlugin(pub Option<PathBuf>);

impl Plugin for StoragePlugin {
    fn build(&self, app: &mut App) {
        let Some(dir) = &self.0 else {
            // En las pruebas no se pregunta por la música.
            app.init_resource::<AvatarLibrary>().init_resource::<Records>().insert_resource(Settings { music_prompt_shown: true, ..default() });
            return;
        };
        let mut library: AvatarLibrary = load(&dir.join("avatars.json"));
        library.sanitize();
        app.insert_resource(library)
            .insert_resource(load::<Records>(&dir.join("records.json")))
            .insert_resource(load_with(&dir.join("settings.json"), Settings::parse))
            .insert_resource(DataDir(dir.clone()))
            .add_systems(Last, persist);
    }
}

fn persist(dir: Res<DataDir>, library: Res<AvatarLibrary>, records: Res<Records>, settings: Res<Settings>) {
    if settings.is_changed() && !settings.is_added() {
        save(&dir.0.join("settings.json"), &*settings);
    }
    if library.is_changed() {
        save(&dir.0.join("avatars.json"), &*library);
    }
    if records.is_changed() {
        save(&dir.0.join("records.json"), &*records);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("mp-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn records_roundtrip() {
        let p = temp("records").join("records.json");
        let mut r = Records::default();
        assert!(improve(&mut r.barrels_cm, "Ana", 4.2, true));
        assert!(!improve(&mut r.barrels_cm, "Leo", 5.0, true));
        assert!(improve(&mut r.ring_seconds, "Leo", 20.0, false));
        assert!(improve(&mut r.ring_seconds, "Ana", 30.0, false));
        r.island_wins.insert("Ana".into(), 3);
        save(&p, &r);
        assert_eq!(load::<Records>(&p), r);
        assert_eq!(r.barrels_cm.unwrap().name, "Ana");
    }

    #[test]
    fn corrupt_file_is_kept_as_backup() {
        let p = temp("corrupt").join("avatars.json");
        std::fs::write(&p, "{ esto no es json").unwrap();
        let lib: AvatarLibrary = load(&p);
        assert_eq!(lib.avatars.len(), 16);
        assert!(p.with_extension("json.bak").exists());
    }

    #[test]
    fn top_sorts_by_wins_then_name() {
        let w = BTreeMap::from([("Bea".into(), 2), ("Ana".into(), 2), ("Leo".into(), 5)]);
        assert_eq!(top(&w, 2), [("Leo", 5), ("Ana", 2)]);
    }
}
