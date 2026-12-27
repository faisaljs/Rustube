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
        Box::new(move |cc| {
            ui::fonts(&cc.egui_ctx);
            Ok(Box::new(Rustube::new(android)))
        }),
    ) {
        eprintln!("Rustube UI: {err}");
    }
}

fn links_in(text: &str) -> Vec<String> {
    let mut links = Vec::new();
    for token in text.split_whitespace() {
        let Some(offset) = token.find("https://").or_else(|| token.find("http://")) else {
            continue;
        };
        let raw =
            token[offset..].trim_end_matches(['.', ',', ';', ')', ']', '>', '"', '\'', '!', '。']);
        if raw.len() > 8192 {
            continue;
        }
        let Ok(mut url) = reqwest::Url::parse(raw) else {
            continue;
        };
        if url.scheme() == "http" {
            let _ = url.set_scheme("https");
        }
        if social_extract::validate(&url).is_err() {
            continue;
        }
        let link = url.to_string();
        if !links.contains(&link) {
            links.push(link)
        }
        if links.len() >= 50 {
            break;
        }
    }
    if links.is_empty()
        && let Ok(id) = youtube_extract::client::extract_video_id(text.trim())
    {
        links.push(format!("https://youtu.be/{id}"));
    }
    links
}
fn source(link: &str) -> String {
    let Ok(url) = reqwest::Url::parse(link) else {
        return "YouTube".into();
    };
    match social_extract::platform(&url) {
        "Web" => {
            let host = url.host_str().unwrap_or("Web").trim_start_matches("www.");
            if host.len() > 22 {
                let suffix = host
                    .rmatch_indices('.')
                    .nth(1)
                    .map(|(i, _)| &host[i + 1..])
                    .unwrap_or(host);
                if suffix != host {
                    return format!("…{suffix}");
                }
            }
            host.to_owned()
        }
        name => name.to_owned(),
    }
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
    view: ui::View,
    android: Android,
    input: String,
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
        let queue: VecDeque<(String, Mode)> = std::fs::read(android.root.join("queue.json"))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        let input = links_in(&android.shared().unwrap_or_default()).join(" ");
        Self {
            view: ui::View::default(),
            android,
            input,
            mode: Mode::Best,
            notice: String::new(),
            paused: !queue.is_empty(),
            queue,
            queue_changed: false,
            current: None,
            history,
        }
    }
    fn enqueue(&mut self) {
        let links = links_in(&self.input);
        if links.is_empty() {
            self.notice = "Paste a public post or media link first.".into();
            return;
        }
        let mut added = false;
        for link in links {
            if self
                .queue
                .iter()
                .any(|(s, m)| s == &link && *m == self.mode)
                || self
                    .current
                    .as_ref()
                    .is_some_and(|j| j.link == link && j.mode == self.mode)
            {
                continue;
            }
            self.queue.push_back((link, self.mode));
            added = true;
        }
        if !added {
            self.notice = "Already queued.".into();
            return;
        }
        self.notice.clear();
        self.queue_changed = true;
        self.input.clear();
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
                    self.view.saved();
                    Self::persist_history(&self.android, &self.history);
                }
                Ok(Update::Done) => break,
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
