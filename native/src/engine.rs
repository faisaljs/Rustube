use crate::android::Android;
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use social_extract::{self as social, Kind};
use std::{
    fs::{self, File},
    io::Write,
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

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Mode {
    Best,
    Hd,
    Audio,
}
impl Mode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Best => "Best video",
            Self::Hd => "720p",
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
}
pub enum Update {
    Stage(String, f32),
    Saved(Saved),
    Done,
    Failed(String),
}

pub struct Job {
    pub link: String,
    pub mode: Mode,
    pub cancel: Arc<AtomicBool>,
    pub events: Sender<Update>,
}

impl Job {
    fn report(&self, text: impl Into<String>, fraction: f32) {
        let _ = self.events.send(Update::Stage(text.into(), fraction));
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
            self.report("Connecting…", 0.);
            self.check()?;
            if let Ok(id) = client::extract_video_id(&self.link) {
                self.report("Finding video and audio…", 0.);
                let (title, ext, mime) =
                    rt.block_on(self.cancelable(self.public_stream(&id, &dir, android)))?;
                self.publish(android, &dir, &title, ext, mime)?;
            } else {
                rt.block_on(self.cancelable(self.post(&dir, android)))?;
            }
            Ok(())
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
        self.report("Saving to Downloads…", 1.);
        let output = dir.join(format!("output.{ext}"));
        let name = format!("{}.{}", stem(title), ext);
        let bytes = output.metadata()?.len();
        let uri = android.publish(&output, &name, mime)?;
        let _ = self.events.send(Update::Saved(Saved {
            title: name,
            uri,
            mime: mime.to_owned(),
            bytes,
        }));
        Ok(())
    }
    async fn post(&self, dir: &Path, android: &Android) -> Result<()> {
        let source = youtube_extract::decode::media_url(&self.link)?;
        let http = client::transfer_client()?;
        self.report("Finding public media…", 0.);
        let mut post = social::resolve(&http, &source).await?;
        if self.mode == Mode::Audio {
            post.assets.retain(|a| a.kind != Kind::Image);
        }
        let count = post.assets.len();
        ensure!(
            count > 0,
            "This post contains photos only. Choose Original."
        );
        for (i, asset) in post.assets.into_iter().enumerate() {
            self.check()?;
            let label = if count == 1 {
                "Downloading".to_owned()
            } else {
                format!("File {} of {count}", i + 1)
            };
            self.report(format!("{label}…"), 0.);
            let response = match asset.response {
                Some(res) => res,
                None => social::request(&http, &asset.url, Some(&source)).await?,
            };
            let stage = dir.join(i.to_string());
            fs::create_dir(&stage)?;
            let (ext, mime) = if social::mime(&response)
                .to_ascii_lowercase()
                .contains("mpegurl")
                || response.url().path().ends_with(".m3u8")
            {
                let separate =
                    social::hls::download(&http, response, &source, &stage, |done, n| {
                        self.report(
                            format!("{label} · {done}/{n} segments"),
                            done as f32 / n as f32,
                        );
                    })
                    .await?;
                if self.mode == Mode::Audio {
                    self.ffmpeg(
                        android,
                        &stage,
                        &[
                            "-i",
                            if separate { "sound" } else { "picture" },
                            "-vn",
                            "-c:a",
                            "libmp3lame",
                            "-q:a",
                            "2",
                            "output.mp3",
                        ],
                    )?;
                    ("mp3", "audio/mpeg")
                } else {
                    let mut args = vec!["-i", "picture"];
                    if separate {
                        args.extend(["-i", "sound", "-map", "0:v:0", "-map", "1:a:0"]);
                    }
                    args.extend(["-c", "copy", "output.mp4"]);
                    self.ffmpeg(android, &stage, &args)?;
                    ("mp4", "video/mp4")
                }
            } else {
                self.direct(response, &stage, android, &label).await?
            };
            let mut title = stem(&post.title);
            if count > 1 {
                title.push_str(&format!(" - {}", i + 1));
            }
            self.publish(android, &stage, &title, ext, mime)?;
            fs::remove_dir_all(stage)?;
        }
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
        use youtube_extract::decode::streams;
        let http = client::transfer_client()?;
        let start = std::time::Instant::now();
        let info = tokio::time::timeout(Duration::from_secs(18), streams(&http, id))
            .await
            .context("YouTube took too long to respond.")?
            .map_err(|e| match e {
                youtube_extract::ExtractError::Api(reason) => anyhow::anyhow!("{}", reason),
                youtube_extract::ExtractError::NoFormats => {
                    anyhow::anyhow!("No supported public YouTube streams are available.")
                }
                _ => anyhow::anyhow!(
                    "Could not reach the YouTube player. Check your connection and retry."
                ),
            })?;
        eprintln!(
            "Rustube formats={} lookup_ms={}",
            info.formats.len(),
            start.elapsed().as_millis()
        );
        self.prepare_media(&http, &info, dir, android).await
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
        let audio = info
            .formats
            .iter()
            .filter(|f| f.has_audio)
            .max_by_key(|f| {
                (
                    !f.has_video,
                    self.mode != Mode::Audio && f.mime_type.starts_with("audio/mp4"),
                    f.bitrate,
                )
            })
            .context("YouTube did not return a usable audio track.")?;
        let video = if self.mode == Mode::Audio {
            None
        } else {
            Some(
                info.formats
                    .iter()
                    .filter(|f| {
                        f.has_video
                            && (f.has_audio || !audio.has_video)
                            && (self.mode == Mode::Best || f.height.is_some_and(|h| h <= 720))
                    })
                    .max_by_key(|f| {
                        (
                            f.height,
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
        let mut counts = [0u64; 2];
        let total = video.and_then(|v| v.content_length).unwrap_or_default()
            + if need_audio {
                audio.content_length.unwrap_or_default()
            } else {
                0
            };
        let mut tick = std::time::Instant::now();
        let mut report = |index: usize, n: u64| {
            counts[index] = n;
            if tick.elapsed().as_millis() >= 180 {
                let bytes = counts[0] + counts[1];
                let fraction = (bytes as f32 / total.max(1) as f32).min(0.96);
                self.report(
                    format!("Downloading   {:.1} MB", bytes as f32 / 1e6),
                    fraction,
                );
                tick = std::time::Instant::now();
            }
        };
        self.report("Downloading…", 0.);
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

    async fn direct(
        &self,
        mut resp: reqwest::Response,
        dir: &Path,
        android: &Android,
        label: &str,
    ) -> Result<(&'static str, &'static str)> {
        let mime = social::mime(&resp).to_ascii_lowercase();
        let (ext, kind) = match mime.as_str() {
            "image/jpeg" | "image/jpg" => ("jpg", "image/jpeg"),
            "image/webp" => ("webp", "image/webp"),
            "image/png" => ("png", "image/png"),
            "image/gif" => ("gif", "image/gif"),
            "image/avif" => ("avif", "image/avif"),
            "image/heic" => ("heic", "image/heic"),
            "audio/aac" => ("aac", "audio/aac"),
            "audio/opus" => ("opus", "audio/opus"),
            "video/mp4" => ("mp4", "video/mp4"),
            "video/webm" => ("webm", "video/webm"),
            "video/quicktime" => ("mov", "video/quicktime"),
            "video/x-matroska" => ("mkv", "video/x-matroska"),
            "audio/mp4" | "audio/x-m4a" => ("m4a", "audio/mp4"),
            "audio/mpeg" => ("mp3", "audio/mpeg"),
            "audio/ogg" => ("ogg", "audio/ogg"),
            "audio/webm" => ("webm", "audio/webm"),
            "audio/wav" | "audio/x-wav" => ("wav", "audio/wav"),
            "audio/flac" => ("flac", "audio/flac"),
            _ => bail!("This link did not return a supported video or audio file."),
        };
        ensure!(
            self.mode != Mode::Audio || !kind.starts_with("image/"),
            "Photos cannot be converted to MP3. Choose Original."
        );
        let total = resp.content_length().unwrap_or_default();
        let mut file = File::create(dir.join(format!("output.{ext}")))?;
        let mut bytes = 0;
        let mut tick = std::time::Instant::now();
        self.report("Downloading…", 0.);
        while let Some(chunk) = resp
            .chunk()
            .await
            .context("Connection interrupted. Try again.")?
        {
            self.check()?;
            file.write_all(&chunk)?;
            bytes += chunk.len() as u64;
            if tick.elapsed().as_millis() > 200 {
                self.report(
                    format!("{label} · {:.1} MB", bytes as f32 / 1e6),
                    if total == 0 {
                        0.
                    } else {
                        bytes as f32 / total as f32
                    },
                );
                tick = std::time::Instant::now();
            }
        }
        ensure!(
            bytes > 0 && (total == 0 || total == bytes),
            "Incomplete media file."
        );
        drop(file);
        if self.mode == Mode::Audio && ext != "mp3" {
            self.ffmpeg(
                android,
                dir,
                &[
                    "-i",
                    &format!("output.{ext}"),
                    "-vn",
                    "-c:a",
                    "libmp3lame",
                    "-q:a",
                    "2",
                    "output.mp3",
                ],
            )?;
            return Ok(("mp3", "audio/mpeg"));
        }
        Ok((ext, kind))
    }

    fn ffmpeg(&self, android: &Android, dir: &Path, args: &[&str]) -> Result<()> {
        self.check()?;
        self.report(
            if self.mode == Mode::Audio {
                "Converting to MP3…"
            } else {
                "Joining video and audio…"
            },
            0.98,
        );
        let path = android
            .root
            .join(format!("ffmpeg-0.18.1-r2-{}", std::env::consts::ARCH));
        if !path.exists() {
            let stage = dir.join("ffmpeg");
            zip::ZipArchive::new(File::open(android.libs.join("libffmpeg.zip.so"))?)?
                .extract(&stage)?;
            fs::rename(stage, &path)?;
        }
        let mut child = Command::new(android.libs.join("libffmpeg.so"))
            .current_dir(dir)
            .env(
                "LD_LIBRARY_PATH",
                std::env::join_paths([android.libs.clone(), path.join("usr/lib")])?,
            )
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
