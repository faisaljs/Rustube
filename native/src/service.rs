//! Sole consumer of the file-backed queue, running in Android's :downloads process.
use crate::{
    Android, Settings,
    engine::{Job, Update},
    jobs::{Jobs, Running},
};
use anyhow::{Result, ensure};
use jni::{JNIEnv, objects::JObject};
use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, RecvTimeoutError},
    },
    time::{Duration, Instant},
};

static CONTROLS: Mutex<Vec<(u64, i32)>> = Mutex::new(Vec::new());

#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_faisaljs_rustube_DownloadService_command(
    _: JNIEnv,
    _: JObject,
    token: i64,
    action: i32,
) {
    CONTROLS.lock().unwrap().push((token as u64, action));
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_faisaljs_rustube_DownloadService_drain(
    mut env: JNIEnv,
    context: JObject,
) {
    let Ok(android) = Android::from_context(&mut env, &context) else {
        let _ = env.exception_clear();
        return;
    };
    if drain(&android).is_err() {
        summary(
            &android,
            "Queue interrupted. Open Rustube to check your downloads.",
            false,
        );
    }
}

fn apply_controls(jobs: &mut Jobs) {
    for (token, command) in std::mem::take(&mut *CONTROLS.lock().unwrap()) {
        jobs.control(token, command);
    }
}

fn stopped(android: &Android) -> bool {
    android
        .call(|e, service| Ok(e.get_field(service, "stopped", "Z")?.z()?))
        .unwrap_or(true)
}

fn summary(android: &Android, text: &str, library: bool) {
    if !Settings::load(android).notify_results {
        return;
    }
    let _ = android.call(|e, service| {
        let message = e.new_string(text)?;
        e.call_method(
            service,
            "showResult",
            "(Ljava/lang/String;Z)V",
            &[(&message).into(), library.into()],
        )?;
        Ok(())
    });
}

fn progress(android: &Android, state: &Jobs, job: &Running) {
    let _ = android.call(|e, service| {
        let title = e.new_string(&job.title)?;
        let stage = e.new_string(&job.stage)?;
        let cancelable = !job.cancel && !job.stage.starts_with("Saving");
        e.call_method(
            service,
            "showProgress",
            "(Ljava/lang/String;Ljava/lang/String;IJIZZ)V",
            &[
                (&title).into(),
                (&stage).into(),
                ((job.fraction * 100.) as i32).into(),
                (job.token as i64).into(),
                (state.waiting.len() as i32).into(),
                state.paused.into(),
                cancelable.into(),
            ],
        )?;
        Ok(())
    });
}

fn drain(android: &Android) -> Result<()> {
    let root = &android.root;
    let Some(_guard) = Jobs::worker(root)? else {
        return Ok(());
    };
    if stopped(android) {
        return Ok(());
    }
    // Any current job here was abandoned by a previous service process.
    let mut state = Jobs::edit(root, |jobs| {
        jobs.recover(true);
        jobs.claim();
    })?;
    if state.current.is_none() {
        return Ok(());
    }
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .thread_stack_size(8 << 20)
        .enable_all()
        .build()?;
    // Reuse the TLS connection pool across all entries in this batch.
    let http = youtube_extract::client::transfer_client()?;
    let mut saved = 0;
    let mut failed = 0;
    while let Some(job) = state.current.take() {
        progress(android, &state, &job);
        let token = job.token;
        let result = transfer(android, &rt, &http, job)?;
        let interrupted = stopped(android);
        let keep_history = Settings::load(android).keep_history;
        state = Jobs::edit(root, |jobs| {
            apply_controls(jobs);
            let Some(active) = &jobs.current else { return };
            if active.token != token {
                return;
            }
            if interrupted && result.is_err() {
                jobs.recover(false);
                return;
            }
            if result.is_ok() {
                saved += 1;
            } else if !active.cancel {
                failed += 1;
            }
            jobs.finish(result, keep_history);
            if interrupted {
                jobs.recover(false);
            } else {
                jobs.claim();
            }
        })?;
        if interrupted {
            break;
        }
    }
    rt.shutdown_timeout(Duration::from_secs(1));
    if saved + failed > 0 || state.paused {
        let mut parts = Vec::new();
        if saved > 0 {
            parts.push(format!("{saved} saved"));
        }
        if failed > 0 {
            parts.push(format!("{failed} failed"));
        }
        if state.paused {
            parts.push(format!("{} on hold", state.waiting.len()));
        }
        if failed > 0 {
            parts.push("Tap to retry in Queue".into());
        }
        let library = failed == 0 && !state.paused && Settings::load(android).keep_history;
        summary(android, &parts.join(" · "), library);
    }
    Ok(())
}

fn transfer(
    android: &Android,
    rt: &tokio::runtime::Runtime,
    http: &reqwest::Client,
    mut running: Running,
) -> Result<std::result::Result<crate::Saved, String>> {
    let (tx, rx) = mpsc::channel();
    let cancel = Arc::new(AtomicBool::new(false));
    let settings = Settings::load(android);
    let job = Job {
        http: http.clone(),
        link: running.link.clone(),
        mode: running.mode,
        events: tx,
        cancel: cancel.clone(),
        covers: settings.keep_history && settings.covers,
    };
    std::thread::scope(|scope| {
        let worker = std::thread::Builder::new()
            .stack_size(8 << 20)
            .spawn_scoped(scope, move || job.run(android, rt))?;
        let result = (|| {
            let mut next_poll = Instant::now();
            let mut next_notification = Instant::now() + Duration::from_millis(700);
            let mut dirty = false;
            loop {
                match rx.recv_timeout(Duration::from_millis(180)) {
                    Ok(Update::Title(title)) => {
                        running.title = title;
                        dirty = true;
                    }
                    Ok(Update::Transfer(text, stats)) => {
                        running.stage = text;
                        running.fraction = stats.fraction();
                        running.transfer = Some(stats);
                        dirty = true;
                    }
                    Ok(Update::Stage(text)) => {
                        running.stage = text;
                        running.fraction = 0.;
                        running.transfer = None;
                        dirty = true;
                    }
                    Ok(Update::Saved(saved)) => return Ok(Ok(saved)),
                    Ok(Update::Failed(reason)) => return Ok(Err(reason)),
                    Ok(Update::Done) | Err(RecvTimeoutError::Disconnected) => {
                        return Ok(Err("Download interrupted.".into()));
                    }
                    Err(RecvTimeoutError::Timeout) => (),
                }
                if Instant::now() < next_poll {
                    continue;
                }
                next_poll = Instant::now() + Duration::from_millis(260);
                if dirty {
                    Jobs::report(&android.root, &running)?;
                    dirty = false;
                }
                let state = if CONTROLS.lock().unwrap().is_empty() {
                    Jobs::load(&android.root)?
                } else {
                    Jobs::edit(&android.root, apply_controls)?
                };
                let Some(active) = state.current.as_ref() else {
                    anyhow::bail!("Job removed")
                };
                ensure!(active.token == running.token, "Job changed");
                if active.cancel || stopped(android) {
                    cancel.store(true, Ordering::Relaxed);
                }
                if Instant::now() >= next_notification {
                    progress(android, &state, active);
                    next_notification = Instant::now() + Duration::from_millis(900);
                }
            }
        })();
        if result.is_err() {
            cancel.store(true, Ordering::Relaxed);
        }
        let _ = worker.join();
        result
    })
}
