use std::path::PathBuf;
use tauri::{AppHandle, Manager, State};
use youtube_extract::{Format, VideoInfo, decode};

use crate::AppState;
use crate::download;

#[tauri::command]
pub async fn fetch_formats(url: String) -> Result<VideoInfo, String> {
    decode::extract(&url).await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn download_video(
    app: AppHandle,
    state: State<'_, AppState>,
    video_id: String,
    title: String,
    format: Format,
) -> Result<String, String> {
    let url = format
        .url
        .clone()
        .ok_or_else(|| "format has no url".to_string())?;

    let base_dir = app.path().app_data_dir().map_err(|e| e.to_string())?;
    let downloads_dir = base_dir.join("downloads");
    tokio::fs::create_dir_all(&downloads_dir)
        .await
        .map_err(|e| e.to_string())?;

    let ext = extension_for_mime(&format.mime_type);
    let filename = format!("{}-{}.{}", sanitize(&title), format.itag, ext);
    let output_path = unique_path(&downloads_dir, &filename);

    let cancel_flag = {
        let mut d = state.downloader.lock().await;
        d.begin().map_err(|e| e.to_string())?
    };

    let result = download::download_file(
        &app,
        cancel_flag,
        &url,
        output_path.clone(),
        &video_id,
        format.itag,
    )
    .await;

    {
        let mut d = state.downloader.lock().await;
        d.finish();
    }

    let path = result.map_err(|e| e.to_string())?;
    Ok(path.to_string_lossy().to_string())
}

#[tauri::command]
pub async fn cancel_download(state: State<'_, AppState>) -> Result<(), String> {
    let d = state.downloader.lock().await;
    d.cancel();
    Ok(())
}

fn sanitize(title: &str) -> String {
    let cleaned: String = title
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == ' ' || c == '-' || c == '_' || c == '.' {
                c
            } else {
                '_'
            }
        })
        .take(80)
        .collect();
    let trimmed = cleaned.trim().trim_matches('.').to_string();
    if trimmed.is_empty() {
        "video".to_string()
    } else {
        trimmed
    }
}

fn extension_for_mime(mime: &str) -> &'static str {
    let base = mime.split(';').next().unwrap_or(mime).trim();
    match base {
        "video/mp4" => "mp4",
        "video/webm" => "webm",
        "video/3gpp" => "3gp",
        "audio/mp4" => "m4a",
        "audio/webm" => "weba",
        _ => "bin",
    }
}

fn unique_path(dir: &PathBuf, filename: &str) -> PathBuf {
    let candidate = dir.join(filename);
    if !candidate.exists() {
        return candidate;
    }
    let stem = filename
        .rsplit_once('.')
        .map(|(s, _)| s)
        .unwrap_or(filename);
    let ext = filename.rsplit_once('.').map(|(_, e)| e).unwrap_or("");
    for n in 1..1000 {
        let next = if ext.is_empty() {
            dir.join(format!("{}-{}.{}", stem, n, "bin"))
        } else {
            dir.join(format!("{}-{}.{}", stem, n, ext))
        };
        if !next.exists() {
            return next;
        }
    }
    candidate
}
