//! Host-side regression tests for the same queue files used by both Android processes.
#[path = "../src/jobs.rs"]
mod jobs;
#[allow(dead_code)]
#[path = "../src/model.rs"]
mod model;

use jobs::Jobs;
use model::{Mode, Saved};
use std::{fs, path::PathBuf};

fn temp(name: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("rustube-{name}-{}", std::process::id()));
    fs::create_dir(&path).unwrap();
    path
}

fn entry(id: usize) -> jobs::Entry {
    (format!("https://youtu.be/{id:011}"), Mode::Best)
}

fn saved(id: usize) -> Saved {
    Saved {
        title: format!("Video {id}"),
        uri: format!("content://downloads/{id}"),
        mime: "video/mp4".into(),
        bytes: 500,
        source: Some(entry(id)),
        favorite: false,
        cover_link: None,
    }
}

#[test]
fn share_while_downloading_survives_window_restart() {
    let root = temp("second");
    let guard = Jobs::worker(&root).unwrap().unwrap();
    Jobs::edit(&root, |j| {
        j.add(entry(1));
        j.claim();
    })
    .unwrap();
    let first = Jobs::load(&root).unwrap().current.unwrap();
    Jobs::edit(&root, |j| {
        assert!(!j.add(entry(1)));
        assert!(j.add(entry(2)));
        assert!(!j.add(entry(2)));
    })
    .unwrap();
    let reopened = Jobs::open(&root, false).unwrap();
    assert_eq!(reopened.count(), 2);
    assert!(!reopened.paused);
    assert_eq!(reopened.current.unwrap().token, first.token);
    let state = Jobs::edit(&root, |j| {
        j.finish(Ok(saved(1)), true);
        j.claim();
        j.cancel(first.token);
    })
    .unwrap();
    let current = state.current.unwrap();
    assert!(!current.cancel);
    assert_eq!(current.link, entry(2).0);
    assert_eq!(state.completed[0].uri, saved(1).uri);
    drop(guard);
    let recovered = Jobs::open(&root, false).unwrap();
    assert!(recovered.paused);
    assert_eq!(recovered.waiting.front().unwrap().0, entry(2).0);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn failed_items_stay_retryable_and_do_not_stop_later_items() {
    let mut jobs = Jobs::default();
    for id in 1..=4 {
        jobs.add(entry(id));
    }
    for _ in 0..2 {
        jobs.claim();
        jobs.finish(Err("Unavailable".into()), true);
    }
    jobs.claim();
    assert_eq!(jobs.current.as_ref().unwrap().link, entry(3).0);
    jobs.finish(Ok(saved(3)), false);
    assert!(jobs.completed.is_empty());
    assert_eq!(jobs.saved_count, 1);
    assert_eq!(jobs.failed.len(), 2);
    jobs.retry(Some(&entry(2)));
    assert_eq!(jobs.failed.len(), 1);
    jobs.retry(None);
    assert_eq!(jobs.count(), 3);
    assert!(jobs.failed.is_empty());
    jobs.change_waiting(&entry(2), true);
    jobs.claim();
    jobs.change_waiting(&entry(2), false); // stale row from before claim
    assert_eq!(jobs.current.unwrap().link, entry(2).0);
    assert_eq!(jobs.waiting.front().unwrap().0, entry(4).0);
}

#[test]
fn hold_and_cancel_survive_process_death() {
    let mut jobs = Jobs::default();
    jobs.add(entry(1));
    jobs.add(entry(2));
    jobs.claim();
    jobs.paused = true;
    jobs.cancel(jobs.current.as_ref().unwrap().token);
    jobs.recover(true);
    jobs.claim();
    assert!(jobs.paused && jobs.current.is_none());
    assert_eq!(jobs.count(), 1);
    assert_eq!(jobs.waiting[0].0, entry(2).0);
}

#[test]
fn legacy_pending_and_held_are_migrated_once() {
    let root = temp("migration");
    let mut invalid = entry(42);
    invalid.0 = "https://example.org/no".into();
    fs::write(
        root.join("queue.json"),
        serde_json::to_vec(&[entry(1), entry(1), invalid]).unwrap(),
    )
    .unwrap();
    fs::write(root.join("held"), []).unwrap();
    let state = Jobs::open(&root, true).unwrap();
    assert!(state.paused);
    assert_eq!(state.count(), 1);
    assert!(!root.join("queue.json").exists());
    assert_eq!(Jobs::open(&root, true).unwrap().count(), 1);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn concurrent_add_and_finish_do_not_lose_either_change() {
    let root = temp("race");
    Jobs::edit(&root, |j| {
        j.add(entry(0));
        j.claim();
    })
    .unwrap();
    std::thread::scope(|s| {
        for i in 1..=30 {
            let path = &root;
            s.spawn(move || {
                Jobs::edit(path, |j| {
                    j.add(entry(i));
                })
                .unwrap();
            });
        }
        Jobs::edit(&root, |j| j.finish(Ok(saved(0)), true)).unwrap();
    });
    let state = Jobs::load(&root).unwrap();
    assert_eq!(state.count(), 30);
    assert_eq!(state.completed.len(), 1);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn late_progress_and_notification_controls_cannot_touch_next_job() {
    let root = temp("progress");
    let old = Jobs::edit(&root, |j| {
        for i in 1..=3 {
            j.add(entry(i));
        }
        j.claim();
    })
    .unwrap()
    .current
    .unwrap();
    let mut report = old.clone();
    report.fraction = 0.55;
    Jobs::report(&root, &report).unwrap();
    assert_eq!(Jobs::load(&root).unwrap().current.unwrap().fraction, 0.55);
    let next = Jobs::edit(&root, |j| {
        j.control(old.token, 2);
        assert!(j.paused);
        j.control(old.token, 3);
        assert!(!j.paused);
        j.control(old.token, 1);
        j.finish(Err("Canceled".into()), true);
        j.claim();
    })
    .unwrap();
    assert!(next.failed.is_empty());
    Jobs::report(&root, &report).unwrap();
    let state = Jobs::edit(&root, |j| {
        j.control(old.token, 1);
        j.control(old.token, 2);
    })
    .unwrap();
    let active = state.current.unwrap();
    assert!(!state.paused && !active.cancel);
    assert_eq!(active.fraction, 0.);
    assert_eq!(active.link, entry(2).0);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn large_batch_keeps_the_latest_hundred_library_entries() {
    let mut state = Jobs::default();
    for id in 0..500 {
        assert!(state.add(entry(id)));
    }
    for id in 0..500 {
        state.claim();
        state.finish(Ok(saved(id)), true);
    }
    assert_eq!(state.count(), 0);
    assert_eq!(state.saved_count, 500);
    assert_eq!(state.completed.len(), 100);
    assert_eq!(state.completed[0].uri, saved(400).uri);
    assert_eq!(state.completed[99].uri, saved(499).uri);
}

#[test]
fn progress_uses_actual_bytes_and_handles_old_reports() {
    let mut transfer = jobs::Transfer {
        bytes: 101,
        total: 400,
        bytes_per_second: 100.,
    };
    assert_eq!(transfer.fraction(), 0.2525);
    assert_eq!(transfer.remaining(), Some(3));
    transfer.bytes_per_second = 0.;
    assert_eq!(transfer.remaining(), None);
    transfer.total = 0;
    assert_eq!(transfer.fraction(), 0.);
    assert_eq!(transfer.remaining(), None);
    let mut jobs = Jobs::default();
    jobs.add(entry(1));
    jobs.claim();
    let mut legacy = serde_json::to_value(jobs.current.unwrap()).unwrap();
    legacy.as_object_mut().unwrap().remove("transfer");
    let job: jobs::Running = serde_json::from_value(legacy).unwrap();
    assert!(job.transfer.is_none());
}
