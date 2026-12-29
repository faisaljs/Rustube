use crate::{Android, Mode};
use serde::{Deserialize, Serialize};

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub mode: Mode,
    pub auto_resume: bool,
    pub skip_saved: bool,
    pub reduce_motion: bool,
    pub keep_history: bool,
    #[cfg(feature = "github-updates")]
    pub auto_update: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            mode: Mode::Best,
            auto_resume: false,
            skip_saved: false,
            reduce_motion: false,
            keep_history: true,
            #[cfg(feature = "github-updates")]
            auto_update: true,
        }
    }
}

impl Settings {
    pub fn load(android: &Android) -> Self {
        std::fs::read(android.root.join("settings.json"))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }
    pub fn save(&self, android: &Android) -> std::io::Result<()> {
        let tmp = android.root.join("settings.tmp");
        std::fs::write(&tmp, serde_json::to_vec(self)?)?;
        std::fs::rename(tmp, android.root.join("settings.json"))
    }
}
