//! Both the window and the download service can edit this file. Never write a
//! UI snapshot back to disk. Lock, reload, apply one change and atomically rename.
use crate::model::{Mode, Saved};
use serde::{Deserialize, Serialize};
use std::{
    collections::VecDeque,
    fs::{self, File, TryLockError},
    io::{ErrorKind, Result},
    path::Path,
};
use youtube_extract::client::canonical_link;

pub type Entry = (String, Mode);

#[derive(Serialize, Deserialize, Clone, Copy)]
pub struct Transfer {
    pub bytes: u64,
    pub total: u64,
    pub bytes_per_second: f32,
}

impl Transfer {
    pub fn fraction(self) -> f32 {
        if self.total == 0 {
            0.
        } else {
            (self.bytes as f32 / self.total as f32).min(1.)
        }
    }
    pub fn remaining(self) -> Option<u64> {
        (self.bytes_per_second > 0. && self.total > self.bytes)
            .then(|| ((self.total - self.bytes) as f32 / self.bytes_per_second).ceil() as u64)
    }
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Running {
    pub token: u64,
    pub link: String,
    pub mode: Mode,
    pub title: String,
    pub stage: String,
    pub fraction: f32,
    #[serde(default)]
    pub transfer: Option<Transfer>,
    pub cancel: bool,
}

#[derive(Serialize, Deserialize)]
pub struct Failure {
    pub entry: Entry,
    pub title: String,
    pub reason: String,
}

#[derive(Serialize, Deserialize, Default)]
pub struct Jobs {
    pub waiting: VecDeque<Entry>,
    pub current: Option<Running>,
    pub paused: bool,
    pub failed: Vec<Failure>,
    // Only the UI edits the library. Acknowledge these after saving it, so
    // favorites and removals cannot be undone by a background completion.
    pub completed: Vec<Saved>,
    pub saved_count: u64,
    serial: u64,
}

impl Jobs {
    pub fn load(root: &Path) -> Result<Self> {
        match fs::read(root.join("jobs.json")) {
            Ok(data) => {
                let mut jobs: Self = serde_json::from_slice(&data)?;
                // A large playlist needn't be rewritten for each progress tick.
                // Ignore a late report from an earlier job or a canceled worker.
                if let Some(active) = &mut jobs.current
                    && !active.cancel
                    && let Ok(bytes) = fs::read(root.join("progress.json"))
                    && let Ok(report) = serde_json::from_slice::<Running>(&bytes)
                    && report.token == active.token
                {
                    active.title = report.title;
                    active.stage = report.stage;
                    active.fraction = report.fraction;
                    active.transfer = report.transfer;
                }
                Ok(jobs)
            }
            Err(e) if e.kind() == ErrorKind::NotFound => {
                let mut jobs = Self::default();
                match fs::read(root.join("queue.json")) {
                    Ok(data) => {
                        let pending: Vec<Entry> = serde_json::from_slice(&data)?;
                        for (url, mode) in pending {
                            if let Ok(link) = canonical_link(&url) {
                                jobs.add((link, mode));
                            }
                        }
                        jobs.paused = !jobs.waiting.is_empty() && root.join("held").exists();
                    }
                    Err(e) if e.kind() == ErrorKind::NotFound => (),
                    Err(e) => return Err(e),
                }
                Ok(jobs)
            }
            Err(e) => Err(e),
        }
    }

    pub fn report(root: &Path, job: &Running) -> Result<()> {
        let tmp = root.join("progress.tmp");
        fs::write(&tmp, serde_json::to_vec(job)?)?;
        fs::rename(tmp, root.join("progress.json"))
    }

    pub fn edit(root: &Path, change: impl FnOnce(&mut Self)) -> Result<Self> {
        let guard = File::create(root.join("jobs.lock"))?;
        guard.lock()?;
        let mut jobs = Self::load(root)?;
        change(&mut jobs);
        let tmp = root.join("jobs.tmp");
        fs::write(&tmp, serde_json::to_vec(&jobs)?)?;
        fs::rename(tmp, root.join("jobs.json"))?;
        if jobs.current.is_none() {
            let _ = fs::remove_file(root.join("progress.json"));
        }
        Ok(jobs)
    }

    // Held for the lifetime of a single consumer, released even on process death.
    pub fn worker(root: &Path) -> Result<Option<File>> {
        let guard = File::create(root.join("worker.lock"))?;
        match guard.try_lock() {
            Ok(()) => Ok(Some(guard)),
            Err(TryLockError::WouldBlock) => Ok(None),
            Err(TryLockError::Error(e)) => Err(e),
        }
    }

    pub fn open(root: &Path, auto_resume: bool) -> Result<Self> {
        let Some(_idle) = Self::worker(root)? else {
            return Self::load(root);
        };
        let jobs = Self::edit(root, |jobs| jobs.recover(auto_resume))?;
        let _ = fs::remove_file(root.join("queue.json"));
        let _ = fs::remove_file(root.join("held"));
        Ok(jobs)
    }

    pub fn recover(&mut self, auto_resume: bool) {
        if let Some(job) = self.current.take()
            && !job.cancel
        {
            self.waiting.push_front((job.link, job.mode));
        }
        self.paused = !self.waiting.is_empty() && (self.paused || !auto_resume);
    }

    pub fn count(&self) -> usize {
        self.waiting.len() + usize::from(self.current.is_some()) + self.failed.len()
    }

    pub fn runnable(&self) -> bool {
        !self.paused && !self.waiting.is_empty()
    }

    pub fn add(&mut self, entry: Entry) -> bool {
        if self.waiting.contains(&entry)
            || self
                .current
                .as_ref()
                .is_some_and(|j| j.link == entry.0 && j.mode == entry.1)
        {
            return false;
        }
        self.failed.retain(|f| f.entry != entry);
        self.waiting.push_back(entry);
        true
    }

    pub fn retry(&mut self, which: Option<&Entry>) {
        // A held queue stays on hold until the user chooses Start.
        self.failed.retain(|f| {
            if which.is_none_or(|item| item == &f.entry) {
                self.waiting.push_back(f.entry.clone());
                false
            } else {
                true
            }
        });
    }

    pub fn change_waiting(&mut self, entry: &Entry, move_up: bool) {
        if let Some(index) = self.waiting.iter().position(|e| e == entry)
            && let Some(item) = self.waiting.remove(index)
            && move_up
        {
            self.waiting.push_front(item);
        }
        if self.waiting.is_empty() {
            self.paused = false;
        }
    }

    pub fn claim(&mut self) {
        if !self.runnable() || self.current.is_some() {
            return;
        }
        let (link, mode) = self.waiting.pop_front().unwrap();
        self.serial += 1;
        self.current = Some(Running {
            token: self.serial,
            title: link.trim_start_matches("https://").to_owned(),
            link,
            mode,
            cancel: false,
            stage: "Preparing…".into(),
            fraction: 0.,
            transfer: None,
        });
    }

    // Pending intents can outlive a job. Never transfer a stale control to the
    // next video, even if the queue contains a repeat of the same link.
    pub fn control(&mut self, token: u64, command: i32) {
        if self.current.as_ref().is_none_or(|job| job.token != token) {
            return;
        }
        match command {
            1 => self.cancel(token),
            2 | 3 if !self.waiting.is_empty() => self.paused = command == 2,
            _ => (),
        }
    }

    pub fn cancel(&mut self, token: u64) {
        if let Some(job) = &mut self.current
            && job.token == token
            && !job.stage.starts_with("Saving")
        {
            job.cancel = true;
            job.transfer = None;
            job.fraction = 0.;
            job.stage = "Canceling…".into();
        }
    }

    pub fn finish(&mut self, result: std::result::Result<Saved, String>, keep_history: bool) {
        let Some(job) = self.current.take() else {
            return;
        };
        match result {
            Ok(saved) => {
                self.saved_count += 1;
                if keep_history {
                    self.completed.push(saved);
                    if self.completed.len() > 100 {
                        self.completed.remove(0);
                    }
                }
            }
            Err(reason) if !job.cancel => {
                self.failed.push(Failure {
                    entry: (job.link, job.mode),
                    title: job.title,
                    reason,
                });
            }
            Err(_) => {}
        }
        if self.waiting.is_empty() {
            self.paused = false;
        }
    }
}
