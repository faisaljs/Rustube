use crate::{Android, Mode};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Theme {
    System,
    #[default]
    Midnight,
    Oled,
    Light,
}
#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Intensity {
    Subtle,
    #[default]
    Standard,
    Expressive,
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub mode: Mode,
    pub theme: Theme,
    pub intensity: Intensity,
    pub battery_saver: bool,
    pub glass: bool,
    pub media_preview: bool,
    pub auto_resume: bool,
    pub notify_results: bool,
    pub skip_saved: bool,
    pub reduce_motion: bool,
    pub launch_animation: bool,
    pub keep_history: bool,
    pub grid: bool,
    pub covers: bool,
    pub show_recent: bool,
    pub start_in_library: bool,
    #[cfg(feature = "github-updates")]
    pub auto_update: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            mode: Mode::Best,
            theme: Theme::default(),
            intensity: Intensity::default(),
            battery_saver: false,
            glass: true,
            media_preview: true,
            auto_resume: false,
            notify_results: true,
            skip_saved: false,
            reduce_motion: false,
            launch_animation: true,
            keep_history: true,
            grid: true,
            covers: true,
            show_recent: true,
            start_in_library: false,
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
