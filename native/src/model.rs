use serde::{Deserialize, Serialize};

#[derive(Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Mode {
    #[default]
    Best,
    FullHd,
    Hd,
    Sd,
    Audio,
    M4a,
}
impl Mode {
    pub const ALL: [Mode; 6] = [
        Self::Best,
        Self::FullHd,
        Self::Hd,
        Self::Sd,
        Self::Audio,
        Self::M4a,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::Best => "Best video",
            Self::FullHd => "1080p",
            Self::Hd => "720p",
            Self::Sd => "480p",
            Self::M4a => "M4A",
            Self::Audio => "MP3",
        }
    }
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Saved {
    pub title: String,
    pub uri: String,
    pub mime: String,
    pub bytes: u64,
    #[serde(default)]
    pub source: Option<(String, Mode)>,
    #[serde(default)]
    pub favorite: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cover_link: Option<String>,
}
impl Saved {
    pub fn artwork(&self) -> Option<&str> {
        self.cover_link
            .as_deref()
            .or_else(|| self.source.as_ref().map(|s| s.0.as_str()))
    }
}
