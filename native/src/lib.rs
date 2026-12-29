#![cfg(target_os = "android")]

mod android;
mod background;
mod engine;
mod settings;
mod ui;
#[cfg(feature = "github-updates")]
mod updates;
use android::Android;
use engine::{Job, Mode, Saved, Update};
use std::{
    collections::VecDeque,
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicBool, Ordering},
        mpsc::{Receiver, channel},
    },
    time::Duration,
};
use winit::platform::android::activity::AndroidApp;
use youtube_extract::client::{VideoLinks, canonical_link};

use background::Worker;
use settings::Settings;
use youtube_extract::playlist::Playlist;

// NativeActivity creates a fresh android_main for each SEND, but winit only
// permits one event loop per process. Hand the payload to the existing UI.
static WINDOW_TASK: OnceLock<i32> = OnceLock::new();
static REPAINT: OnceLock<eframe::egui::Context> = OnceLock::new();
static SHARED: Mutex<Option<String>> = Mutex::new(None);

#[unsafe(no_mangle)]
fn android_main(app: AndroidApp) {
    let android = match Android::new(&app) {
        Ok(a) => a,
        Err(err) => {
            eprintln!("Rustube Android setup: {err}");
            return;
        }
    };
    let (task, root) = android.task().unwrap_or((-1, true));
    let incoming = android.shared().unwrap_or_else(|_| Some(String::new()));
    let is_share = incoming.is_some();
    if let Some(text) = incoming {
        *SHARED.lock().unwrap() = Some(text);
        if let Some(ctx) = REPAINT.get() {
            ctx.request_repaint();
        }
    }
    // Even a cold SEND with NEW_TASK must leave MAIN as the task root.
    // Otherwise Android can reuse that SEND for later shares via onNewIntent,
    // which the framework NativeActivity never forwards to Rust.
    if is_share && WINDOW_TASK.get().is_none() && android.show_launcher(root).is_ok() {
        return;
    }
    if WINDOW_TASK.set(task).is_err() {
        if is_share && WINDOW_TASK.get() != Some(&task) {
            let _ = android.show_launcher(false);
        }
        return;
    }
    let options = eframe::NativeOptions {
        android_app: Some(app),
        run_and_return: false,
        ..Default::default()
    };
    if let Err(err) = eframe::run_native(
        "Rustube",
        options,
        Box::new(move |cc| {
            let _ = REPAINT.set(cc.egui_ctx.clone());
            ui::fonts(&cc.egui_ctx);
            Ok(Box::new(Rustube::new(android)))
        }),
    ) {
        eprintln!("Rustube UI: {err}");
    }
}

const LINK_HELP: &str = "Paste a YouTube video, Short or public playlist link.";

#[derive(Default)]
enum Preview {
    #[default]
    Idle,
    Loading(Worker<Result<Playlist, String>>),
    Ready(Playlist, Vec<bool>),
}

struct Running {
    title: String,
    link: String,
    mode: Mode,
    cancel: Arc<AtomicBool>,
    events: Receiver<Update>,
    stage: String,
    fraction: f32,
}
struct Rustube {
    view: ui::View,
    settings: Settings,
    system_motion: bool,
    preview: Preview,
    #[cfg(feature = "github-updates")]
    updater: updates::Updater,
    android: Android,
    input: String,
    videos: VideoLinks,
    mode: Mode,
    notice: String,
    queue: VecDeque<(String, Mode)>,
    current: Option<Running>,
    queue_changed: bool,
    paused: bool,
    history: Vec<Saved>,
}
impl Rustube {
    fn new(android: Android) -> Self {
        let history = std::fs::read(android.root.join("saved.json"))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        let pending: VecDeque<(String, Mode)> = std::fs::read(android.root.join("queue.json"))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        // Earlier versions saved arbitrary URLs. Revalidate before a restored job can start.
        let mut queue = VecDeque::new();
        for (url, mode) in &pending {
            if let Ok(link) = canonical_link(url) {
                let entry = (link, *mode);
                if !queue.contains(&entry) {
                    queue.push_back(entry);
                }
            }
        }
        let settings = Settings::load(&android);
        let paused =
            !queue.is_empty() && (!settings.auto_resume || android.root.join("held").exists());
        let mut app = Self {
            view: ui::View::default(),
            mode: settings.mode,
            system_motion: android.animations_enabled(),
            settings,
            preview: Preview::Idle,
            #[cfg(feature = "github-updates")]
            updater: updates::Updater::new(&android),
            android,
            input: String::new(),
            videos: VideoLinks::default(),
            notice: String::new(),
            paused,
            queue_changed: queue != pending,
            queue,
            current: None,
            history,
        };
        if pending.len() > app.queue.len() {
            app.notice = "Skipped unsupported or duplicate links in the saved queue.".into();
        }
        app.start();
        app
    }

    fn receive_share(&mut self) {
        let incoming = SHARED.lock().unwrap().take();
        if let Some(text) = incoming {
            self.view.show_download();
            self.import_links(&text);
        }
    }

    fn import_links(&mut self, text: &str) {
        self.preview = Preview::Idle;
        self.videos = VideoLinks::parse(text);
        self.input = if self.videos.playlist.is_some() {
            text.trim().chars().take(65536).collect()
        } else {
            self.videos.links.join(" ")
        };
        self.notice = if self.input.is_empty() {
            LINK_HELP.into()
        } else {
            String::new()
        };
    }

    fn load_playlist(&mut self, ctx: &eframe::egui::Context) {
        let Some(id) = self.videos.playlist.clone() else {
            return;
        };
        self.notice.clear();
        self.preview = Preview::Loading(Worker::start(ctx, async move {
            let fetch = async {
                let http = youtube_extract::client::transfer_client()?;
                youtube_extract::playlist::load(&http, &id).await
            };
            match fetch.await {
                Ok(list) => Ok(list),
                Err(youtube_extract::ExtractError::Api(s)) => Err(s),
                Err(_) => {
                    Err("Couldn’t load the playlist. Check your connection and try again.".into())
                }
            }
        }));
    }

    fn poll_playlist(&mut self) {
        let Preview::Loading(worker) = &self.preview else {
            return;
        };
        let result = match worker.poll() {
            Ok(value) => value,
            Err(std::sync::mpsc::TryRecvError::Empty) => return,
            Err(_) => Err("Playlist loading was interrupted.".into()),
        };
        self.preview = match result {
            Ok(mut list) => {
                // Include separately pasted videos in the preview so deselecting
                // every row can never leave hidden downloads in the batch.
                if self.videos.explicit_playlist || self.videos.links.len() > 1 {
                    for link in &self.videos.links {
                        if !list.entries.iter().any(|e| e.link == *link) {
                            list.entries.push(youtube_extract::playlist::Entry {
                                title: link.trim_start_matches("https://").to_owned(),
                                link: link.clone(),
                            });
                        }
                    }
                }
                let selected = vec![true; list.entries.len()];
                Preview::Ready(list, selected)
            }
            Err(message) => {
                self.notice = message;
                Preview::Idle
            }
        };
    }

    fn selected_links(&self) -> Vec<String> {
        let Preview::Ready(list, selected) = &self.preview else {
            return self.videos.links.clone();
        };
        list.entries
            .iter()
            .zip(selected)
            .filter(|(_, on)| **on)
            .map(|(item, _)| item.link.clone())
            .collect()
    }

    fn enqueue(&mut self) {
        let links = self.selected_links();
        if links.is_empty() {
            self.notice = if matches!(self.preview, Preview::Ready(..)) {
                "Select at least one video.".into()
            } else {
                LINK_HELP.into()
            };
            return;
        }
        let mut added = 0;
        let mut saved = 0;
        for link in links {
            let entry = (link, self.mode);
            if self.queue.contains(&entry)
                || self
                    .current
                    .as_ref()
                    .is_some_and(|j| j.link == entry.0 && j.mode == entry.1)
            {
                continue;
            }
            if self.settings.skip_saved
                && self
                    .history
                    .iter()
                    .any(|s| s.source.as_ref() == Some(&entry))
            {
                saved += 1;
                continue;
            }
            self.queue.push_back(entry);
            added += 1;
        }
        self.notice = if saved > 0 {
            format!("Skipped {saved} already in Downloads.")
        } else if added == 0 {
            "Already queued.".into()
        } else {
            String::new()
        };
        if added == 0 {
            return;
        }
        self.queue_changed = true;
        self.input.clear();
        self.videos = VideoLinks::default();
        self.preview = Preview::Idle;
        self.view.show_download();
        self.start();
    }
    fn persist_history(android: &Android, history: &[Saved]) {
        let tmp = android.root.join("saved.tmp");
        if let Ok(data) = serde_json::to_vec(history)
            && std::fs::write(&tmp, data).is_ok()
        {
            let _ = std::fs::rename(tmp, android.root.join("saved.json"));
        }
    }
    fn persist_queue(&mut self) {
        if !self.queue_changed {
            return;
        }
        self.queue_changed = false;
        let held = self.android.root.join("held");
        if self.paused && !self.queue.is_empty() {
            let _ = std::fs::write(held, []);
        } else {
            let _ = std::fs::remove_file(held);
        }
        let jobs = self
            .current
            .iter()
            .filter(|job| !job.cancel.load(Ordering::Relaxed))
            .map(|job| (&job.link, job.mode))
            .chain(self.queue.iter().map(|(link, mode)| (link, *mode)))
            .collect::<Vec<_>>();
        let tmp = self.android.root.join("queue.tmp");
        if let Ok(bytes) = serde_json::to_vec(&jobs)
            && std::fs::write(&tmp, bytes).is_ok()
            && std::fs::rename(tmp, self.android.root.join("queue.json")).is_ok()
        {
            return;
        }
        self.notice = "Could not save this queue for next launch.".into();
    }
    fn start(&mut self) {
        if self.paused || self.current.is_some() {
            return;
        }
        let Some((link, mode)) = self.queue.pop_front() else {
            return;
        };
        let (tx, events) = channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let android = self.android.clone();
        let job = Job {
            link: link.clone(),
            mode,
            cancel: cancel.clone(),
            events: tx,
        };
        self.current = Some(Running {
            title: link.trim_start_matches("https://").to_owned(),
            link,
            mode,
            events,
            cancel,
            stage: "Preparing…".into(),
            fraction: 0.,
        });
        let _ = std::thread::Builder::new()
            .stack_size(8 << 20)
            .spawn(move || {
                if let Ok(rt) = tokio::runtime::Builder::new_multi_thread()
                    .worker_threads(2)
                    .thread_stack_size(8 << 20)
                    .enable_all()
                    .build()
                {
                    job.run(&android, &rt);
                    rt.shutdown_timeout(Duration::from_secs(1));
                }
            });
    }
    fn update(&mut self) {
        let Some(job) = self.current.as_mut() else {
            return;
        };
        loop {
            match job.events.try_recv() {
                Ok(Update::Title(title)) => job.title = title,
                Ok(Update::Stage(text, f)) => {
                    job.stage = text;
                    job.fraction = f;
                }
                Ok(Update::Saved(item)) => {
                    self.view.saved();
                    if !self.settings.keep_history {
                        continue;
                    }
                    self.history.insert(0, item);
                    self.history.truncate(100);
                    Self::persist_history(&self.android, &self.history);
                }
                Ok(Update::Done) => break,
                Ok(Update::Failed(_)) if job.cancel.load(Ordering::Relaxed) => break,
                Err(std::sync::mpsc::TryRecvError::Empty) => return,
                event => {
                    self.notice = match event {
                        Ok(Update::Failed(s)) => s,
                        _ => "Download interrupted.".into(),
                    };
                    if self.input.is_empty() {
                        self.input = job.link.clone();
                        self.videos = VideoLinks::parse(&self.input);
                        self.mode = job.mode;
                    }
                    break;
                }
            }
        }
        self.current = None;
        self.queue_changed = true;
        self.start();
    }
}
impl Drop for Rustube {
    fn drop(&mut self) {
        if let Some(job) = &self.current {
            job.cancel.store(true, Ordering::Relaxed);
        }
    }
}
