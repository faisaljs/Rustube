#![cfg(target_os = "android")]

mod android;
mod engine;
mod ui;
use android::Android;
use engine::{Job, Mode, Saved, Update};
use std::{
    collections::VecDeque,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{Receiver, channel},
    },
    time::Duration,
};
use winit::platform::android::activity::AndroidApp;

#[unsafe(no_mangle)]
fn android_main(app: AndroidApp) {
    let android = match Android::new(&app) {
        Ok(a) => a,
        Err(err) => {
            eprintln!("Rustube Android setup: {err}");
            return;
        }
    };
    let options = eframe::NativeOptions {
        android_app: Some(app),
        run_and_return: false,
        ..Default::default()
    };
    if let Err(err) = eframe::run_native(
        "Rustube",
        options,
        Box::new(move |_| Ok(Box::new(Rustube::new(android)))),
    ) {
        eprintln!("Rustube UI: {err}");
    }
}

fn link_in(text: &str) -> String {
    text.split_whitespace()
        .find(|s| s.starts_with("https://") || youtube_extract::client::extract_video_id(s).is_ok())
        .unwrap_or(text.trim())
        .chars()
        .take(4096)
        .collect()
}
struct Running {
    link: String,
    mode: Mode,
    cancel: Arc<AtomicBool>,
    events: Receiver<Update>,
    stage: String,
    fraction: f32,
}
struct Rustube {
    art: Option<eframe::egui::TextureHandle>,
    android: Android,
    input: String,
    mode: Mode,
    notice: String,
    queue: VecDeque<(String, Mode)>,
    current: Option<Running>,
    history: Vec<Saved>,
}
impl Rustube {
    fn new(android: Android) -> Self {
        let history = std::fs::read(android.root.join("saved.json"))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        let input = link_in(&android.shared().unwrap_or_default());
        Self {
            art: None,
            android,
            input,
            mode: Mode::Best,
            notice: String::new(),
            queue: VecDeque::new(),
            current: None,
            history,
        }
    }
    fn enqueue(&mut self) {
        let link = link_in(&self.input);
        if !link.starts_with("https://")
            && youtube_extract::client::extract_video_id(&link).is_err()
        {
            self.notice = "Paste a YouTube link or an HTTPS media URL.".into();
            return;
        }
        if self
            .queue
            .iter()
            .any(|(s, m)| s == &link && *m == self.mode)
            || self
                .current
                .as_ref()
                .is_some_and(|j| j.link == link && j.mode == self.mode)
        {
            self.notice = "This download is already in the queue.".into();
            return;
        }
        self.notice.clear();
        self.queue.push_back((link, self.mode));
        self.input.clear();
        self.start();
    }
    fn start(&mut self) {
        if self.current.is_some() {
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
                Ok(Update::Stage(text, f)) => {
                    job.stage = text;
                    job.fraction = f;
                }
                Ok(Update::Saved(item)) => {
                    self.history.insert(0, item);
                    self.history.truncate(100);
                    let tmp = self.android.root.join("saved.tmp");
                    if let Ok(data) = serde_json::to_vec(&self.history) {
                        if std::fs::write(&tmp, data).is_ok() {
                            let _ = std::fs::rename(tmp, self.android.root.join("saved.json"));
                        }
                    }
                    break;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => return,
                event => {
                    self.notice = match event {
                        Ok(Update::Failed(s)) => s,
                        _ => "Download interrupted.".into(),
                    };
                    if self.input.is_empty() {
                        self.input = job.link.clone();
                        self.mode = job.mode;
                    }
                    break;
                }
            }
        }
        self.current = None;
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
