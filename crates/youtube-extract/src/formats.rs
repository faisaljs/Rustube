use crate::error::{ExtractError, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Format {
    pub itag: u32,
    pub mime_type: String,
    pub quality_label: Option<String>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub fps: Option<u32>,
    pub bitrate: Option<u64>,
    pub content_length: Option<u64>,
    pub has_video: bool,
    pub has_audio: bool,
    pub url: Option<String>,
}

impl Format {
    /// A portrait Short at 720 × 1280 belongs in the same tier as 1280 × 720.
    pub fn resolution(&self) -> Option<u32> {
        match (self.width, self.height) {
            (Some(w), Some(h)) => Some(w.min(h)),
            (_, h) => h,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VideoInfo {
    pub id: String,
    pub title: String,
    pub author: String,
    pub duration_seconds: Option<u32>,
    pub thumbnail: String,
    pub formats: Vec<Format>,
}

pub fn parse_video_info(video_id: &str, player: &Value) -> Result<VideoInfo> {
    let status = player
        .get("playabilityStatus")
        .and_then(|s| s.get("status"))
        .and_then(|s| s.as_str())
        .unwrap_or("");

    if status != "OK" {
        let reason = player
            .get("playabilityStatus")
            .and_then(|s| s.get("reason"))
            .and_then(|r| r.as_str())
            .unwrap_or("unknown");
        return Err(ExtractError::Api(reason.to_owned()));
    }

    let details = player
        .get("videoDetails")
        .ok_or_else(|| ExtractError::Api("missing videoDetails".into()))?;
    if details["isLive"].as_bool() == Some(true) {
        return Err(ExtractError::Api(
            "Wait for the live broadcast to finish.".into(),
        ));
    }

    let title = details
        .get("title")
        .and_then(|v| v.as_str())
        .unwrap_or("Untitled")
        .to_string();
    let author = details
        .get("author")
        .and_then(|v| v.as_str())
        .unwrap_or("Unknown")
        .to_string();
    let duration_seconds = details
        .get("lengthSeconds")
        .and_then(|v| v.as_str())
        .and_then(|s| s.parse::<u32>().ok());

    let thumbnail = details
        .get("thumbnail")
        .and_then(|t| t.get("thumbnails"))
        .and_then(|t| t.as_array())
        .and_then(|arr| arr.last())
        .and_then(|t| t.get("url"))
        .and_then(|u| u.as_str())
        .map(|s| s.to_string())
        .unwrap_or_else(|| format!("https://i.ytimg.com/vi/{}/hqdefault.jpg", video_id));

    let mut formats: Vec<Format> = Vec::new();

    let streaming = player.get("streamingData");

    if let Some(fmts) = streaming
        .and_then(|s| s.get("formats"))
        .and_then(|f| f.as_array())
    {
        for f in fmts {
            if let Some(fmt) = parse_format(f, true, true) {
                formats.push(fmt);
            }
        }
    }

    if let Some(fmts) = streaming
        .and_then(|s| s.get("adaptiveFormats"))
        .and_then(|f| f.as_array())
    {
        let has_default = fmts
            .iter()
            .any(|f| f["audioTrack"]["audioIsDefault"] == true);
        for f in fmts {
            if has_default
                && f.get("audioTrack").is_some()
                && f["audioTrack"]["audioIsDefault"] != true
            {
                continue;
            }
            let has_video = f
                .get("mimeType")
                .and_then(|m| m.as_str())
                .map(|m| m.starts_with("video/"))
                .unwrap_or(false);
            let has_audio = f
                .get("mimeType")
                .and_then(|m| m.as_str())
                .map(|m| m.starts_with("audio/"))
                .unwrap_or(false);
            if let Some(fmt) = parse_format(f, has_video, has_audio) {
                formats.push(fmt);
            }
        }
    }

    formats.retain(|f| {
        f.url
            .as_deref()
            .is_some_and(|url| url.starts_with("https://"))
            && (f.has_audio || f.has_video)
    });
    let mut seen = std::collections::HashSet::new();
    formats.retain(|f| seen.insert(f.itag));
    if formats.is_empty() {
        return Err(ExtractError::NoFormats);
    }

    let info = VideoInfo {
        id: video_id.to_string(),
        title,
        author,
        duration_seconds,
        thumbnail,
        formats,
    };

    Ok(info)
}

fn parse_format(f: &Value, has_video: bool, has_audio: bool) -> Option<Format> {
    if f.get("drmFamilies").is_some() || f.get("drmTrackType").is_some() {
        return None;
    }
    let itag = f.get("itag").and_then(|v| v.as_u64())? as u32;
    let mime_type = f
        .get("mimeType")
        .and_then(|v| v.as_str())
        .unwrap_or("application/octet-stream")
        .to_string();

    let url = f.get("url").and_then(|v| v.as_str()).map(|s| s.to_string());

    let quality_label = f
        .get("qualityLabel")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .or_else(|| {
            f.get("quality")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string())
        });

    let width = f.get("width").and_then(|v| v.as_u64()).map(|v| v as u32);
    let height = f.get("height").and_then(|v| v.as_u64()).map(|v| v as u32);
    let fps = f.get("fps").and_then(|v| v.as_u64()).map(|v| v as u32);
    let bitrate = f.get("bitrate").and_then(|v| v.as_u64());
    let content_length = f
        .get("contentLength")
        .and_then(|v| v.as_str())
        .and_then(|s| s.parse::<u64>().ok())
        .or_else(|| f.get("contentLength").and_then(|v| v.as_u64()));

    Some(Format {
        itag,
        mime_type,
        quality_label,
        width,
        height,
        fps,
        bitrate,
        content_length,
        has_video,
        has_audio,
        url,
    })
}
