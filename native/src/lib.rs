#![cfg(target_os = "android")]

mod android;
mod background;
mod covers;
mod engine;
mod jobs;
mod model;
mod service;
mod settings;
mod ui;
#[cfg(feature = "github-updates")]
mod updates;
use android::{Android, Incoming};
use background::Worker;
use jobs::Jobs;
use model::{Mode, Saved};
use settings::Settings;
use std::{
    sync::{
        Mutex, OnceLock,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
use winit::{
    event_loop::EventLoop,
    platform::android::{EventLoopBuilderExtAndroid, activity::AndroidApp},
};
use youtube_extract::client::VideoLinks;
use youtube_extract::playlist::Playlist;

// The singleTask Android window forwards warm shares without rebuilding egui.
static REPAINT: OnceLock<eframe::egui::Context> = OnceLock::new();
static SHARED: Mutex<Option<Incoming>> = Mutex::new(None);
static DESTROYING: AtomicBool = AtomicBool::new(false);

#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_faisaljs_rustube_RustubeActivity_stopUi(
    _: jni::JNIEnv,
    _: jni::objects::JObject,
) {
    DESTROYING.store(true, Ordering::Release);
}

fn deliver(android: &Android) {
    if let Ok(Some(text)) = android.shared() {
        *SHARED.lock().unwrap() = Some(text);
        if let Some(ctx) = REPAINT.get() {
            ctx.request_repaint();
        }
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_faisaljs_rustube_RustubeActivity_receive(
    mut env: jni::JNIEnv,
    activity: jni::objects::JObject,
) {
    if let Ok(android) = Android::from_context(&mut env, &activity) {
        deliver(&android);
    }
}

#[unsafe(no_mangle)]
fn android_main(app: AndroidApp) {
    let android = match Android::new(&app) {
        Ok(a) => a,
        Err(err) => {
            eprintln!("Rustube Android setup: {err}");
            return;
        }
    };
    deliver(&android);
    let mut events = match EventLoop::<eframe::UserEvent>::with_user_event()
        .with_android_app(app)
        .build()
    {
        Ok(events) => events,
        Err(err) => {
            eprintln!("Rustube event loop: {err}");
            return;
        }
    };
    let mut options = eframe::NativeOptions::default();
    ui::configure_renderer(&mut options);
    let mut window = eframe::create_native(
        "Rustube",
        options,
        Box::new(move |cc| {
            let _ = REPAINT.set(cc.egui_ctx.clone());
            ui::fonts(&cc.egui_ctx);
            Ok(Box::new(Rustube::new(android, &cc.egui_ctx)))
        }),
        &events,
    );
    // winit 0.30 consumes Android's Destroy event without requesting exit.
    // NativeActivity's teardown wakes the blocked pump even while suspended.
    // Check between events so shutdown needs neither a redraw nor a poll timer.
    while !DESTROYING.load(Ordering::Acquire) {
        if let eframe::EframePumpStatus::Exit(_) = window.pump_eframe_app(&mut events, None) {
            break;
        }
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
    jobs: Jobs,
    poll_at: Instant,
    check_worker_at: Instant,
    history: Vec<Saved>,
}
impl Rustube {
    fn new(android: Android, ctx: &eframe::egui::Context) -> Self {
        let history = std::fs::read(android.root.join("saved.json"))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        let settings = Settings::load(&android);
        let (jobs, notice) = match Jobs::open(&android.root, settings.auto_resume) {
            Ok(jobs) => (jobs, String::new()),
            Err(_) => (Jobs::default(), "Couldn’t load the saved queue.".into()),
        };
        let mut app = Self {
            view: ui::View::new(&settings, &android, ctx),
            mode: settings.mode,
            system_motion: android.animations_enabled(),
            settings,
            preview: Preview::Idle,
            #[cfg(feature = "github-updates")]
            updater: updates::Updater::new(&android),
            android,
            input: String::new(),
            videos: VideoLinks::default(),
            jobs,
            notice,
            history,
            poll_at: Instant::now(),
            check_worker_at: Instant::now() + Duration::from_secs(6),
        };
        app.merge_completed();
        if app.jobs.current.is_none() {
            covers::prune(&app.android, &app.history);
            app.start();
        }
        app
    }

    fn receive_share(&mut self) {
        let incoming = SHARED.lock().unwrap().take();
        match incoming {
            Some(Incoming::Links(text)) => {
                self.view.show_download();
                self.import_links(&text);
            }
            Some(Incoming::Queue) => self.view.show_queue(),
            Some(Incoming::Library) => self.view.show_library(),
            None => return,
        }
        self.poll_at = Instant::now();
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
        let seed = self.videos.playlist_video.clone();
        self.preview = Preview::Loading(Worker::start(ctx, async move {
            let fetch = async {
                let http = youtube_extract::client::transfer_client()?;
                youtube_extract::playlist::load_with_video(&http, &id, seed.as_deref()).await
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
        let result = Jobs::edit(&self.android.root, |jobs| {
            for link in links {
                let entry = (link, self.mode);
                if self.settings.skip_saved
                    && self
                        .history
                        .iter()
                        .chain(&jobs.completed)
                        .any(|s| s.source.as_ref() == Some(&entry))
                {
                    saved += 1;
                } else if jobs.add(entry) {
                    added += 1;
                }
            }
        });
        let Ok(jobs) = result else {
            self.notice = "Couldn’t save the queue. Check available storage.".into();
            return;
        };
        self.jobs = jobs;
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
        self.input.clear();
        self.videos = VideoLinks::default();
        self.preview = Preview::Idle;
        self.view.show_download();
        self.start();
    }

    fn edit_jobs(&mut self, change: impl FnOnce(&mut Jobs)) {
        match Jobs::edit(&self.android.root, change) {
            Ok(jobs) => self.jobs = jobs,
            Err(_) => self.notice = "Couldn’t change the queue. Check available storage.".into(),
        }
    }

    fn persist_history(android: &Android, history: &[Saved]) -> bool {
        let tmp = android.root.join("saved.tmp");
        serde_json::to_vec(history).is_ok_and(|data| {
            std::fs::write(&tmp, data).is_ok()
                && std::fs::rename(tmp, android.root.join("saved.json")).is_ok()
        })
    }

    fn merge_completed(&mut self) {
        if self.jobs.completed.is_empty() {
            return;
        }
        for saved in &self.jobs.completed {
            if !self.history.iter().any(|old| old.uri == saved.uri) {
                self.history.insert(0, saved.clone());
            }
        }
        self.history.truncate(100);
        if !Self::persist_history(&self.android, &self.history) {
            self.notice = "Couldn’t save download history.".into();
            return;
        }
        let seen = self
            .jobs
            .completed
            .iter()
            .map(|s| s.uri.clone())
            .collect::<Vec<_>>();
        self.edit_jobs(|jobs| jobs.completed.retain(|s| !seen.contains(&s.uri)));
        if self.jobs.current.is_none() && self.jobs.completed.is_empty() {
            covers::prune(&self.android, &self.history);
        }
    }

    fn start(&mut self) {
        if !self.jobs.runnable() {
            return;
        }
        self.poll_at = Instant::now();
        self.check_worker_at = Instant::now() + Duration::from_secs(6);
        if self.android.start_downloads().is_err() {
            self.edit_jobs(|jobs| jobs.paused = true);
            self.notice = "Android couldn’t start downloads. Tap Start in Queue to retry.".into();
        }
    }

    fn update(&mut self) {
        if Instant::now() < self.poll_at
            || (self.jobs.current.is_none()
                && !self.jobs.runnable()
                && self.jobs.completed.is_empty())
        {
            return;
        }
        self.poll_at = Instant::now() + Duration::from_millis(300);
        let root = &self.android.root;
        if let Ok(state) = Jobs::load(root) {
            if state.saved_count != self.jobs.saved_count {
                self.view.saved();
            }
            self.jobs = state;
        }
        self.merge_completed();
        if Instant::now() >= self.check_worker_at {
            self.check_worker_at = Instant::now() + Duration::from_secs(4);
            if (self.jobs.current.is_some() || self.jobs.runnable())
                && let Ok(Some(_idle)) = Jobs::worker(&self.android.root)
            {
                self.edit_jobs(|jobs| jobs.recover(false));
                if self.jobs.paused {
                    self.notice = "Downloads interrupted. Tap Start to continue.".into();
                }
            }
        }
    }
}
