//! Cover requests run alongside a new download. Browsing history stays offline.
use crate::{Android, Saved};
use anyhow::{Result, ensure};
use eframe::egui::ColorImage;
use std::{
    fs,
    io::Cursor,
    path::{Path, PathBuf},
    time::Duration,
};
use youtube_extract::client::extract_video_id;

fn path(android: &Android, link: &str) -> Option<PathBuf> {
    let id = extract_video_id(link).ok()?;
    Some(android.root.join("covers").join(format!("{id}.jpg")))
}

fn decode(data: &[u8]) -> Option<ColorImage> {
    let mut reader = image::ImageReader::with_format(Cursor::new(data), image::ImageFormat::Jpeg);
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(480);
    limits.max_image_height = Some(360);
    limits.max_alloc = Some(4 << 20);
    reader.limits(limits);
    let rgb = reader.decode().ok()?.into_rgb8();
    Some(ColorImage::from_rgb(
        [rgb.width() as usize, rgb.height() as usize],
        &rgb,
    ))
}

pub async fn fetch(http: &reqwest::Client, id: &str, dir: &Path) -> Result<()> {
    let bytes = download(http, id).await?;
    fs::write(dir.join("cover.jpg"), bytes)?;
    Ok(())
}

async fn download(http: &reqwest::Client, id: &str) -> Result<Vec<u8>> {
    let mut response = http
        .get(format!("https://i.ytimg.com/vi/{id}/mqdefault.jpg"))
        .timeout(Duration::from_secs(4))
        .send()
        .await?
        .error_for_status()?;
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        ensure!(bytes.len() + chunk.len() <= 256 * 1024, "Oversized cover");
        bytes.extend_from_slice(&chunk);
    }
    ensure!(decode(&bytes).is_some(), "Invalid cover");
    Ok(bytes)
}

pub async fn preview(http: &reqwest::Client, id: &str) -> Option<ColorImage> {
    let data = download(http, id).await.ok()?;
    decode(&data)
}

pub async fn from_link(link: &str) -> Result<Vec<u8>> {
    let id = extract_video_id(link)?;
    let http = youtube_extract::client::transfer_client()?;
    download(&http, &id).await
}

pub fn replace(android: &Android, link: &str, bytes: &[u8]) -> Result<()> {
    let dest = path(android, link).ok_or_else(|| anyhow::anyhow!("Invalid cover link"))?;
    fs::create_dir_all(android.root.join("covers"))?;
    let tmp = android.root.join("cover.tmp");
    fs::write(&tmp, bytes)?;
    fs::rename(tmp, dest)?;
    Ok(())
}

pub fn store(android: &Android, link: &str, dir: &Path) {
    let staged = dir.join("cover.jpg");
    if staged.is_file()
        && let Some(dest) = path(android, link)
    {
        let _ = fs::create_dir_all(android.root.join("covers"));
        let _ = fs::rename(staged, dest);
    }
}

pub fn read(android: &Android, link: &str) -> Option<ColorImage> {
    let bytes = fs::read(path(android, link)?).ok()?;
    decode(&bytes)
}

// A video and its audio can share artwork. Only discard unreferenced covers.
pub fn prune(android: &Android, history: &[Saved]) {
    let Ok(files) = fs::read_dir(android.root.join("covers")) else {
        return;
    };
    // A background save may not have reached the UI's library yet.
    let Ok(jobs) = crate::jobs::Jobs::load(&android.root) else {
        return;
    };
    let keep: std::collections::HashSet<_> = history
        .iter()
        .chain(&jobs.completed)
        .filter_map(|item| path(android, item.artwork()?))
        .chain(
            jobs.current
                .iter()
                .filter_map(|job| path(android, &job.link)),
        )
        .collect();
    for entry in files.flatten() {
        let file = entry.path();
        if !keep.contains(&file) {
            let _ = fs::remove_file(file);
        }
    }
}
