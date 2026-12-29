//! Stable GitHub builds only. The F-Droid variant omits this entire module.
use crate::{Android, Worker};
use aws_lc_rs::digest;
use eframe::egui::Context;
use semver::Version;
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{Read, Write},
    sync::mpsc::TryRecvError,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const DAY: u64 = 86400;
const ERROR: &str = "Couldn’t reach GitHub. Rustube will try again later.";
const INVALID: &str = "Couldn’t verify this update. Installation stopped.";
const MIME: &str = "application/vnd.android.package-archive";

pub fn sha256(bytes: &[u8]) -> String {
    hex(digest::digest(&digest::SHA256, bytes))
}
fn hex(digest: digest::Digest) -> String {
    digest.as_ref().iter().map(|b| format!("{b:02x}")).collect()
}
fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    assets: Vec<Asset>,
}
#[derive(Deserialize)]
struct Asset {
    name: String,
    size: u64,
    digest: Option<String>,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Ready {
    pub version: String,
    uri: String,
    digest: String,
}

impl Ready {
    fn intact(&self, android: &Android) -> bool {
        let Ok(mut file) = android.read_update(&self.uri) else {
            return false;
        };
        let mut buf = [0u8; 65536];
        let mut hash = digest::Context::new(&digest::SHA256);
        loop {
            match file.read(&mut buf) {
                Ok(0) => return hex(hash.finish()) == self.digest,
                Ok(n) => hash.update(&buf[..n]),
                Err(_) => return false,
            }
        }
    }
}
type Outcome = Result<Option<Ready>, &'static str>;

async fn fetch(android: Android, cached: Option<Ready>) -> Outcome {
    let http = youtube_extract::client::transfer_client().map_err(|_| ERROR)?;
    let agent = concat!("Rustube/", env!("CARGO_PKG_VERSION"));
    let response = http
        .get("https://api.github.com/repos/faisaljs/Rustube/releases/latest")
        .header("User-Agent", agent)
        .header("Accept", "application/vnd.github+json")
        .timeout(Duration::from_secs(15))
        .send()
        .await
        .map_err(|_| ERROR)?
        .error_for_status()
        .map_err(|_| ERROR)?;
    let release: Release = response.json().await.map_err(|_| ERROR)?;
    let version =
        Version::parse(release.tag_name.strip_prefix('v').ok_or(INVALID)?).map_err(|_| INVALID)?;
    if release.draft || release.prerelease || !version.pre.is_empty() || !version.build.is_empty() {
        return Err(INVALID);
    }
    if version <= Version::parse(env!("CARGO_PKG_VERSION")).map_err(|_| INVALID)? {
        return Ok(None);
    }
    let asset = release
        .assets
        .into_iter()
        .find(|asset| {
            asset.name == "Rustube-universal.apk" && (1..=100_000_000).contains(&asset.size)
        })
        .ok_or(INVALID)?;
    let expected = asset
        .digest
        .as_deref()
        .and_then(|s| s.strip_prefix("sha256:"))
        .ok_or(INVALID)?;
    if let Some(ready) = cached
        && ready.version == version.to_string()
        && ready.digest == expected
        && ready.intact(&android)
    {
        return Ok(Some(ready));
    }
    let mut response = http
        .get(format!(
            "https://github.com/faisaljs/Rustube/releases/download/v{version}/Rustube-universal.apk"
        ))
        .header("User-Agent", agent)
        .timeout(Duration::from_secs(180))
        .send()
        .await
        .map_err(|_| ERROR)?
        .error_for_status()
        .map_err(|_| ERROR)?;
    let path = android.root.join("update.apk");
    let write_error = "Couldn’t save the update. Check free space.";
    let mut file = fs::File::create(&path).map_err(|_| write_error)?;
    let mut hash = digest::Context::new(&digest::SHA256);
    let mut total = 0;
    while let Some(chunk) = response.chunk().await.map_err(|_| ERROR)? {
        total += chunk.len() as u64;
        if total > asset.size {
            return Err(INVALID);
        }
        hash.update(&chunk);
        file.write_all(&chunk).map_err(|_| write_error)?;
    }
    drop(file);
    if total != asset.size || hex(hash.finish()) != expected {
        return Err(INVALID);
    }
    android
        .verify_update(&path, &version.to_string())
        .map_err(|_| INVALID)?;
    let name = format!("Rustube-{version}.apk");
    let uri = android
        .publish(&path, &name, MIME)
        .map_err(|_| write_error)?;
    Ok(Some(Ready {
        version: version.to_string(),
        digest: expected.to_owned(),
        uri,
    }))
}

#[derive(Default, Serialize, Deserialize)]
struct State {
    checked: u64,
    ready: Option<Ready>,
}
pub struct Updater {
    state: State,
    pub production: bool,
    worker: Option<Worker<Outcome>>,
    prompt: bool,
    verifying: Option<Worker<bool>>,
    retry: u64,
    pub message: &'static str,
}
impl Updater {
    pub fn new(android: &Android) -> Self {
        let mut state: State = fs::read(android.root.join("update.json"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        state.ready = state.ready.filter(|r| {
            Version::parse(&r.version).ok() > Version::parse(env!("CARGO_PKG_VERSION")).ok()
        });
        let _ = fs::remove_file(android.root.join("update.apk"));
        let message = if state.ready.is_some() {
            "Update ready"
        } else if state.checked > 0 {
            "You’re up to date."
        } else {
            ""
        };
        Self {
            state,
            production: android.production(),
            worker: None,
            prompt: false,
            verifying: None,
            retry: 0,
            message,
        }
    }

    pub fn ready(&self) -> Option<&Ready> {
        self.state.ready.as_ref()
    }

    fn persist(&self, android: &Android) {
        let path = android.root.join("update.tmp");
        if let Ok(bytes) = serde_json::to_vec(&self.state)
            && fs::write(&path, bytes).is_ok()
        {
            let _ = fs::rename(path, android.root.join("update.json"));
        }
    }

    pub fn tick(&mut self, ctx: &Context, android: &Android, enabled: bool, idle: bool) {
        if !enabled || !self.production {
            self.worker = None;
            self.prompt = false;
            self.verifying = None;
            return;
        }
        let time = now();
        if let Some(worker) = &self.verifying {
            let result = worker.poll();
            if matches!(result, Err(TryRecvError::Empty)) {
                return;
            }
            self.verifying = None;
            if !matches!(result, Ok(true)) {
                self.message = "The update file changed or was removed. Downloading it again.";
                self.state = State::default();
                self.persist(android);
            } else if let Some(ready) = self.ready() {
                self.message = if android.open(&ready.uri, MIME).is_ok() {
                    "Update ready"
                } else {
                    "Open the verified update in Downloads/Rustube to install."
                };
            }
        }
        if let Some(worker) = &self.worker {
            let value = match worker.poll() {
                Err(TryRecvError::Empty) => return,
                Err(_) => Err(ERROR),
                Ok(value) => value,
            };
            self.worker = None;
            let _ = fs::remove_file(android.root.join("update.apk"));
            match value {
                Ok(ready) => {
                    self.prompt = ready
                        .as_ref()
                        .is_some_and(|new| self.ready().is_none_or(|old| old.uri != new.uri));
                    self.state = State {
                        checked: time,
                        ready,
                    };
                    self.message = if self.ready().is_some() {
                        "Update ready"
                    } else {
                        "You’re up to date."
                    };
                    self.persist(android);
                }
                Err(message) => {
                    self.message = message;
                    self.retry = time + 3600;
                }
            }
        }
        if self.prompt && idle {
            self.install(ctx, android);
        }
        let due = if self.state.checked > time {
            time
        } else {
            self.state.checked + DAY
        };
        let due = due.max(self.retry);
        if time < due {
            ctx.request_repaint_after(Duration::from_secs(due - time));
        } else {
            self.message = "Checking GitHub and downloading any update…";
            self.worker = Some(Worker::start(
                ctx,
                fetch(android.clone(), self.state.ready.clone()),
            ));
        }
    }

    pub fn install(&mut self, ctx: &Context, android: &Android) {
        self.prompt = false;
        if self.worker.is_some() || self.verifying.is_some() {
            return;
        }
        if let Some(ready) = self.ready().cloned() {
            self.message = "Verifying update…";
            let android = android.clone();
            self.verifying = Some(Worker::start(ctx, async move { ready.intact(&android) }));
        }
    }
}
