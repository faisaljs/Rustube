use crate::android::Android;
use crate::model::{Mode, Saved};
use anyhow::{Context, Result, bail, ensure};
use std::{
    fs::{self, File},
    path::Path,
    process::{Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::Sender,
    },
    time::Duration,
};
use youtube_extract::client;

pub struct Selection<'a> {
    audio: &'a youtube_extract::Format,
    video: Option<&'a youtube_extract::Format>,
    pub quality: String,
    need_audio: bool,
    pub total: u64,
}

impl Mode {
    pub fn select(self, info: &youtube_extract::VideoInfo) -> Result<Selection<'_>> {
        let audio = info
            .formats
            .iter()
            .filter(|f| {
                f.has_audio
                    && (self != Mode::M4a || (!f.has_video && f.mime_type.starts_with("audio/mp4")))
            })
            .max_by_key(|f| {
                (
                    !f.has_video,
                    self != Mode::Audio && f.mime_type.starts_with("audio/mp4"),
                    f.bitrate,
                )
            })
            .context(if self == Mode::M4a {
                "No original M4A track available. Try MP3."
            } else {
                "YouTube did not return a usable audio track."
            })?;
        let video = if matches!(self, Mode::Audio | Mode::M4a) {
            None
        } else {
            Some(
                info.formats
                    .iter()
                    .filter(|f| {
                        f.has_video
                            && (f.has_audio || !audio.has_video)
                            && self.accepts(f.resolution())
                    })
                    .max_by_key(|f| {
                        (
                            f.resolution(),
                            f.mime_type.contains("avc1"),
                            f.fps,
                            f.has_audio,
                            f.bitrate,
                        )
                    })
                    .context("No public video stream at this quality. Try Best video.")?,
            )
        };
        let need_audio = video.is_none_or(|v| !v.has_audio);
        let quality = video
            .and_then(|v| v.resolution())
            .map(|pixels| format!("{pixels}p"))
            .unwrap_or_else(|| self.label().to_owned());
        let total = match (video, need_audio) {
            (Some(v), true) => v
                .content_length
                .zip(audio.content_length)
                .and_then(|(v, a)| v.checked_add(a)),
            (Some(v), false) => v.content_length,
            (None, _) => audio.content_length,
        }
        .unwrap_or_default();
        Ok(Selection {
            audio,
            video,
            quality,
            need_audio,
            total,
        })
    }

    fn accepts(self, height: Option<u32>) -> bool {
        let limit = match self {
            Self::Best => return true,
            Self::FullHd => 1080,
            Self::Hd => 720,
            Self::Sd => 480,
            Self::Audio | Self::M4a => return false,
        };
        height.is_some_and(|h| h <= limit)
    }
}
pub enum Update {
    Title(String),
    Stage(String),
    Transfer(String, crate::jobs::Transfer),
    Saved(Saved),
    Done,
    Failed(String),
}

pub struct Job {
    pub http: reqwest::Client,
    pub link: String,
    pub mode: Mode,
    pub cancel: Arc<AtomicBool>,
    pub events: Sender<Update>,
    pub covers: bool,
}

impl Job {
    fn report(&self, text: impl Into<String>) {
        let _ = self.events.send(Update::Stage(text.into()));
    }
    fn check(&self) -> Result<()> {
        ensure!(!self.cancel.load(Ordering::Relaxed), "Canceled");
        Ok(())
    }

    pub fn run(&self, android: &Android, rt: &tokio::runtime::Runtime) {
        let dir = android.root.join("transfer");
        let result = (|| -> Result<()> {
            if dir.exists() {
                fs::remove_dir_all(&dir)?;
            }
            fs::create_dir_all(&dir)?;
            self.check()?;
            let id = client::extract_video_id(&self.link)
                .context("Use a YouTube video or Shorts link.")?;
            self.report("Finding video and audio…");
            let (title, ext, mime) =
                rt.block_on(self.cancelable(self.public_stream(&id, &dir, android)))?;
            self.publish(android, &dir, &title, ext, mime)
        })();
        let _ = fs::remove_dir_all(dir);
        let _ = self.events.send(match result {
            Ok(()) => Update::Done,
            Err(e) => Update::Failed(if self.check().is_err() {
                "Canceled".into()
            } else {
                e.to_string()
            }),
        });
    }
    fn publish(
        &self,
        android: &Android,
        dir: &Path,
        title: &str,
        ext: &str,
        mime: &str,
    ) -> Result<()> {
        self.check()?;
        self.report("Saving to Downloads…");
        let output = dir.join(format!("output.{ext}"));
        let name = format!("{}.{}", stem(title), ext);
        let bytes = output.metadata()?.len();
        let uri = android.publish(&output, &name, mime)?;
        crate::covers::store(android, &self.link, dir);
        let _ = self.events.send(Update::Saved(Saved {
            title: name,
            favorite: false,
            cover_link: None,
            uri,
            mime: mime.to_owned(),
            bytes,
            source: Some((self.link.clone(), self.mode)),
        }));
        Ok(())
    }
    // Drop pending HTTP work on cancel even while the server has stopped sending bytes.
    async fn cancelable<T>(&self, task: impl Future<Output = Result<T>>) -> Result<T> {
        tokio::pin!(task);
        loop {
            tokio::select! {
                completed=&mut task=>return completed,
                _=tokio::time::sleep(Duration::from_millis(150))=>self.check()?,
            }
        }
    }

    async fn public_stream(
        &self,
        id: &str,
        dir: &Path,
        android: &Android,
    ) -> Result<(String, &'static str, &'static str)> {
        use youtube_extract::ExtractError;
        use youtube_extract::decode::streams;
        let http = &self.http;
        let request = || tokio::time::timeout(Duration::from_secs(18), streams(http, id));
        let mut result = request().await;
        // Retry only a transient player lookup. Track requests already resume
        // at their last byte and publishing a file must never run twice.
        if result.is_err()
            || matches!(&result, Ok(Err(ExtractError::Http(e)))
            if e.is_connect() || e.is_timeout() || e.status().is_some_and(|s| s.is_server_error()))
        {
            self.report("Connection interrupted. Retrying…");
            tokio::time::sleep(Duration::from_secs(2)).await;
            result = request().await;
        }
        let info = result
            .context("YouTube took too long to respond.")?
            .map_err(|e| match e {
                ExtractError::Api(reason) => anyhow::anyhow!("{}", reason),
                ExtractError::NoFormats => {
                    anyhow::anyhow!("No supported public YouTube streams are available.")
                }
                ExtractError::Http(e)
                    if e.status() == Some(reqwest::StatusCode::TOO_MANY_REQUESTS) =>
                {
                    anyhow::anyhow!("YouTube is limiting requests. Wait before retrying.")
                }
                _ => anyhow::anyhow!(
                    "Could not reach the YouTube player. Check your connection and retry."
                ),
            })?;
        let _ = self.events.send(Update::Title(info.title.clone()));
        let media = self.prepare_media(http, &info, dir, android);
        tokio::pin!(media);
        // Artwork must never delay or fail a download, even on a slow network.
        tokio::select! {
            result = &mut media => result,
            _ = crate::covers::fetch(http, id, dir), if self.covers => media.await,
        }
    }

    async fn prepare_media(
        &self,
        http: &reqwest::Client,
        info: &youtube_extract::VideoInfo,
        dir: &Path,
        android: &Android,
    ) -> Result<(String, &'static str, &'static str)> {
        use youtube_extract::transfer::copy_track;
        self.check()?;
        let Selection {
            audio,
            video,
            quality,
            need_audio,
            total,
        } = self.mode.select(info)?;
        let mut counts = [0u64; 2];
        let started = std::time::Instant::now();
        let mut tick = started;
        let mut report = |index: usize, n: u64| {
            counts[index] = n;
            if tick.elapsed().as_millis() >= 180 {
                let bytes = counts[0] + counts[1];
                let stats = crate::jobs::Transfer {
                    bytes,
                    total,
                    bytes_per_second: bytes as f32 / started.elapsed().as_secs_f32(),
                };
                let stage = format!(
                    "{quality} · {:.1} MB · {:.1} MB/s",
                    bytes as f32 / 1e6,
                    stats.bytes_per_second / 1e6
                );
                let _ = self.events.send(Update::Transfer(stage, stats));
                tick = std::time::Instant::now();
            }
        };
        self.report(format!("Downloading {quality}…"));
        // Both futures are polled on this worker. Keep a single aggregate progress counter.
        let progress = std::cell::RefCell::new(&mut report);
        let picture = async {
            if let Some(v) = video {
                copy_track(http, v, File::create(dir.join("video"))?, |n| {
                    progress.borrow_mut()(0, n)
                })
                .await?;
            }
            Ok::<_, anyhow::Error>(())
        };
        let sound = async {
            if need_audio {
                copy_track(http, audio, File::create(dir.join("audio"))?, |n| {
                    progress.borrow_mut()(1, n)
                })
                .await?;
            }
            Ok::<_, anyhow::Error>(())
        };
        tokio::try_join!(picture, sound)?;
        self.check()?;
        if self.mode == Mode::M4a {
            fs::rename(dir.join("audio"), dir.join("output.m4a"))?;
            return Ok((info.title.clone(), "m4a", "audio/mp4"));
        }
        let Some(v) = video else {
            self.ffmpeg(
                android,
                dir,
                &[
                    "-i",
                    "audio",
                    "-vn",
                    "-c:a",
                    "libmp3lame",
                    "-q:a",
                    "2",
                    "output.mp3",
                ],
            )?;
            return Ok((info.title.clone(), "mp3", "audio/mpeg"));
        };
        let mp4 = v.mime_type.starts_with("video/mp4")
            && (!need_audio || audio.mime_type.starts_with("audio/mp4"));
        let (ext, mime) = if mp4 {
            ("mp4", "video/mp4")
        } else if v.has_audio && v.mime_type.starts_with("video/webm") {
            ("webm", "video/webm")
        } else {
            ("mkv", "video/x-matroska")
        };
        let output = format!("output.{ext}");
        if need_audio {
            self.ffmpeg(
                android,
                dir,
                &[
                    "-i", "video", "-i", "audio", "-map", "0:v:0", "-map", "1:a:0", "-c", "copy",
                    &output,
                ],
            )?;
        } else {
            fs::rename(dir.join("video"), dir.join(output))?;
        }
        Ok((info.title.clone(), ext, mime))
    }

    fn ffmpeg(&self, android: &Android, dir: &Path, args: &[&str]) -> Result<()> {
        self.check()?;
        self.report(if self.mode == Mode::Audio {
            "Converting to MP3…"
        } else {
            "Joining video and audio…"
        });
        let mut child = Command::new(android.libs.join("libffmpeg.so"))
            .current_dir(dir)
            .args([
                "-nostdin",
                "-hide_banner",
                "-loglevel",
                "error",
                "-protocol_whitelist",
                "file,pipe",
            ])
            .args(args)
            .stdin(Stdio::null())
            .spawn()?;
        loop {
            if let Some(status) = child.try_wait()? {
                ensure!(status.success(), "Could not process these media tracks.");
                return Ok(());
            }
            if self.check().is_err() {
                let _ = child.kill();
                let _ = child.wait();
                bail!("Canceled");
            }
            std::thread::sleep(Duration::from_millis(150));
        }
    }
}

fn stem(title: &str) -> String {
    let mut out = String::new();
    for c in title.chars() {
        if out.len() + c.len_utf8() > 160 {
            break;
        }
        out.push(if c.is_control() || "/\\:*?\"<>|".contains(c) {
            '_'
        } else {
            c
        });
    }
    let s = out.trim_matches([' ', '.']);
    if s.is_empty() {
        "Media".into()
    } else {
        s.into()
    }
}
