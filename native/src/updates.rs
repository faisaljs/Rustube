//! Manual GitHub release checks. This module is omitted from the F-Droid build.
use semver::Version;
use serde::Deserialize;
use std::{
    sync::mpsc::{self, Receiver, TryRecvError},
    time::Duration,
};

#[derive(Default)]
pub enum Check {
    #[default]
    Idle,
    Pending(Receiver<CheckResult>),
    Ready(Version),
    Message(&'static str),
}

type CheckResult = Result<Version, &'static str>;
const ERROR: &str = "Couldn’t check GitHub. Check your connection and try again.";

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
}

async fn latest() -> CheckResult {
    let http = youtube_extract::client::transfer_client().map_err(|_| ERROR)?;
    let response = http
        .get("https://api.github.com/repos/faisaljs/Rustube/releases/latest")
        .timeout(Duration::from_secs(12))
        .header("User-Agent", concat!("Rustube/", env!("CARGO_PKG_VERSION")))
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|_| ERROR)?;
    match response.status().as_u16() {
        404 => return Err("No public release was found on GitHub."),
        403 | 429 => return Err("GitHub is limiting requests. Try again later."),
        200 => (),
        _ => return Err(ERROR),
    }
    let release: Release = response.json().await.map_err(|_| ERROR)?;
    let version =
        Version::parse(release.tag_name.strip_prefix('v').ok_or(ERROR)?).map_err(|_| ERROR)?;
    if release.draft || release.prerelease || !version.pre.is_empty() || !version.build.is_empty() {
        return Err("No stable release was found.");
    }
    let installed = Version::parse(env!("CARGO_PKG_VERSION")).map_err(|_| ERROR)?;
    if version <= installed {
        return Err("You’re up to date.");
    }
    if !release
        .assets
        .iter()
        .any(|a| a.name == "Rustube-universal.apk" && a.size > 0)
    {
        return Err("The new release has no APK yet. Try again later.");
    }
    Ok(version)
}

impl Check {
    pub fn start(&mut self, ctx: eframe::egui::Context) {
        let (tx, rx) = mpsc::channel();
        let worker = std::thread::Builder::new()
            .name("github-release".into())
            .spawn(move || {
                let value = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .map_err(|_| ERROR)
                    .and_then(|rt| rt.block_on(latest()));
                let _ = tx.send(value);
                ctx.request_repaint();
            });
        *self = if worker.is_ok() {
            Self::Pending(rx)
        } else {
            Self::Message(ERROR)
        };
    }

    pub fn poll(&mut self) {
        if let Self::Pending(rx) = self {
            *self = match rx.try_recv() {
                Ok(Ok(version)) => Self::Ready(version),
                Ok(Err(message)) => Self::Message(message),
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => Self::Message(ERROR),
            };
        }
    }
}
