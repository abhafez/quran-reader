//! What to remember between runs.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Folder with one sub-folder per sheikh.
    pub library: PathBuf,
    pub reciter: String,
    pub surah: usize,
    /// Milliseconds into the surah.
    pub position: u32,
    /// Connector of the reading screen, such as "eDP-1".
    pub screen: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            library: crate::home().join("Quraan"),
            reciter: String::new(),
            surah: 0,
            position: 0,
            screen: String::new(),
        }
    }
}

fn path() -> PathBuf {
    crate::home().join(".config/quran-reader/settings.json")
}

impl Settings {
    pub fn load() -> Self {
        std::fs::read(path()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }

    pub fn save(&self) {
        let path = path();
        let result = std::fs::create_dir_all(path.parent().unwrap())
            .and_then(|()| std::fs::write(&path, serde_json::to_vec_pretty(self).unwrap()));
        if let Err(e) = result {
            eprintln!("could not save settings: {e}");
        }
    }
}
