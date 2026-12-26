use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use futures_util::StreamExt;
use serde::Serialize;
use tauri::{AppHandle, Emitter};
use tokio::fs::{File, OpenOptions};
use tokio::io::AsyncWriteExt;
use tokio_util::sync::CancellationToken;

#[derive(Debug, thiserror::Error)]
pub enum DownloadError {
    #[error("http error: {0}")]
    Http(#[from] reqwest::Error),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("cancelled")]
    Cancelled,
    #[error("no content length and no partial file to resume from")]
    UnknownLength,
}

#[derive(Debug, Clone, Serialize)]
pub struct ProgressPayload {
    pub video_id: String,
    pub itag: u32,
    pub downloaded: u64,
    pub total: u64,
    pub percent: f64,
    pub speed_bps: f64,
}

pub struct Downloader {
    token: Option<CancellationToken>,
    active: Arc<AtomicBool>,
}

impl Downloader {
    pub fn new() -> Self {
        Self {
            token: None,
            active: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn begin(&mut self) -> Result<CancellationToken, DownloadError> {
        if self.active.load(Ordering::SeqCst) {
            return Err(DownloadError::Io(std::io::Error::new(
                std::io::ErrorKind::AlreadyExists,
                "download already in progress",
            )));
        }
        let token = CancellationToken::new();
        self.token = Some(token.clone());
        self.active.store(true, Ordering::SeqCst);
        Ok(token)
    }

    pub fn finish(&mut self) {
        self.token = None;
        self.active.store(false, Ordering::SeqCst);
    }

    pub fn cancel(&self) {
        if let Some(t) = &self.token {
            t.cancel();
        }
    }
}

pub async fn download_file(
    app: &AppHandle,
    cancel: CancellationToken,
    url: &str,
    output_path: PathBuf,
    video_id: &str,
    itag: u32,
) -> Result<PathBuf, DownloadError> {
    let client = reqwest::Client::builder()
        .user_agent("Mozilla/5.0 (Linux; Android 14) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Mobile Safari/537.36")
        .connect_timeout(Duration::from_secs(15))
        .read_timeout(Duration::from_secs(45))
        .build()?;

    let existing_len = if output_path.exists() {
        tokio::fs::metadata(&output_path).await?.len()
    } else {
        0
    };

    let mut req = client.get(url);
    if existing_len > 0 {
        req = req.header("Range", format!("bytes={}-", existing_len));
    }

    let resp = req.send().await?;
    let status = resp.status();

    let (mut downloaded, total, mut file) = if status == reqwest::StatusCode::PARTIAL_CONTENT {
        let total = resp
            .headers()
            .get("content-range")
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.rsplit('/').next())
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or(existing_len);
        let file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&output_path)
            .await?;
        (existing_len, total, file)
    } else if status.is_success() {
        let total = resp.content_length().unwrap_or(0);
        let file = File::create(&output_path).await?;
        (0, total, file)
    } else if status == reqwest::StatusCode::RANGE_NOT_SATISFIABLE {
        return Ok(output_path);
    } else {
        return Err(DownloadError::Io(std::io::Error::new(
            std::io::ErrorKind::Other,
            format!("unexpected status: {}", status),
        )));
    };

    let mut stream = resp.bytes_stream();
    let started = Instant::now();
    let mut last_emit = Instant::now() - Duration::from_secs(1);
    let mut last_bytes = downloaded;

    loop {
        tokio::select! {
            _ = cancel.cancelled() => {
                file.flush().await?;
                return Err(DownloadError::Cancelled);
            }
            chunk = stream.next() => {
                match chunk {
                    Some(Ok(bytes)) => {
                        file.write_all(&bytes).await?;
                        downloaded += bytes.len() as u64;

                        let now = Instant::now();
                        if now.duration_since(last_emit) >= Duration::from_millis(200) {
                            let elapsed = now.duration_since(started).as_secs_f64().max(0.001);
                            let delta = downloaded.saturating_sub(last_bytes) as f64;
                            let speed = delta / now.duration_since(last_emit).as_secs_f64().max(0.001);
                            let percent = if total > 0 {
                                (downloaded as f64 / total as f64) * 100.0
                            } else {
                                0.0
                            };
                            let _ = app.emit(
                                "download-progress",
                                ProgressPayload {
                                    video_id: video_id.to_string(),
                                    itag,
                                    downloaded,
                                    total,
                                    percent,
                                    speed_bps: speed,
                                },
                            );
                            last_emit = now;
                            last_bytes = downloaded;
                            let _ = elapsed;
                        }
                    }
                    Some(Err(e)) => return Err(DownloadError::Http(e)),
                    None => break,
                }
            }
        }
    }

    file.flush().await?;
    file.sync_all().await?;

    let percent = if total > 0 {
        (downloaded as f64 / total as f64) * 100.0
    } else {
        100.0
    };
    let _ = app.emit(
        "download-progress",
        ProgressPayload {
            video_id: video_id.to_string(),
            itag,
            downloaded,
            total,
            percent: percent.min(100.0),
            speed_bps: 0.0,
        },
    );

    Ok(output_path)
}

pub fn _path_exists(p: &Path) -> bool {
    p.exists()
}
