//! The one-time export of every existing meeting into the export folder (P3,
//! plan Q15). The file is the data, so each meeting needs its file before the
//! app can display from it. It runs on a background thread; the UI polls
//! [`progress`].

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use serde::Serialize;

use crate::auto_export;
use crate::domain::MeetingId;
use crate::error::AppError;
use crate::paths;
use crate::store::fs_store::FsMeetingStore;
use crate::store::MeetingStore;

/// A meeting that could not be exported.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Failure {
    pub title: String,
    pub message: String,
}

/// Where the initial export stands.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    pub running: bool,
    pub total: usize,
    pub done: usize,
    pub failed: Vec<Failure>,
    /// The last run went through every meeting.
    pub finished: bool,
}

static PROGRESS: Mutex<Progress> = Mutex::new(Progress {
    running: false,
    total: 0,
    done: 0,
    failed: Vec::new(),
    finished: false,
});

fn lock() -> std::sync::MutexGuard<'static, Progress> {
    PROGRESS.lock().unwrap_or_else(|e| e.into_inner())
}

/// The current state of the export.
pub fn progress() -> Progress {
    lock().clone()
}

/// Exports every meeting but `skip` (the one being recorded) into `folder`,
/// newest first, updating [`progress`] after each. A meeting that fails is
/// reported and the others go on.
pub fn run(
    store: &dyn MeetingStore,
    folder: &Path,
    skip: Option<MeetingId>,
) -> Result<(), AppError> {
    let meetings: Vec<_> = store
        .list()?
        .into_iter()
        .filter(|m| Some(m.id) != skip)
        .collect();
    *lock() = Progress {
        running: true,
        total: meetings.len(),
        ..Progress::default()
    };
    for meeting in meetings {
        let result = auto_export::export_to_folder(store, meeting.id, folder);
        let mut state = lock();
        state.done += 1;
        if let Err(err) = result {
            state.failed.push(Failure {
                title: meeting.title.clone(),
                message: err.to_string(),
            });
        }
    }
    let mut state = lock();
    state.running = false;
    state.finished = true;
    Ok(())
}

/// Starts the export on a background thread. Refuses when one is running or
/// no folder is configured. Marks the initial export done in the preferences
/// when every meeting went through.
pub fn start(store: Arc<FsMeetingStore>, skip: Option<MeetingId>) -> Result<(), AppError> {
    let folder: PathBuf = auto_export::configured_folder().ok_or_else(|| {
        AppError::Path("no export folder is configured: choose one in Settings".to_string())
    })?;
    {
        let mut state = lock();
        if state.running {
            return Err(AppError::Busy("the initial export is already running"));
        }
        // Claimed before the thread starts, so a second call sees it.
        *state = Progress {
            running: true,
            ..Progress::default()
        };
    }
    std::thread::spawn(move || {
        if let Err(err) = run(store.as_ref(), &folder, skip) {
            eprintln!("myna-app: initial export failed: {err}");
            let mut state = lock();
            state.running = false;
            state.finished = false;
            return;
        }
        if lock().failed.is_empty() {
            if let Ok(root) = paths::data_root() {
                let mut prefs = auto_export::load(&root);
                prefs.initial_done = true;
                if let Err(err) = auto_export::save(&root, &prefs) {
                    eprintln!("myna-app: could not remember the initial export: {err}");
                }
            }
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use myna_stt::{Speaker, Transcript, TranscriptSegment};

    fn meeting(store: &FsMeetingStore, title: &str) -> MeetingId {
        let created = store.create(title).expect("create");
        let updated = created.with_transcript(Transcript {
            segments: vec![TranscriptSegment {
                start_sec: 1.0,
                end_sec: 2.0,
                text: "Bonjour".into(),
                speaker: Speaker::me(),
                speaker_pinned: false,
                suspect_reasons: Vec::new(),
                original_text: None,
                edited: false,
            }],
        });
        store.save(&updated).expect("save");
        created.id
    }

    #[test]
    fn every_meeting_but_the_skipped_one_gets_a_file_and_progress_counts_them() {
        let dir = tempfile::tempdir().expect("tempdir");
        let store = FsMeetingStore::new(dir.path());
        let a = meeting(&store, "Un");
        let b = meeting(&store, "Deux");
        let skipped = meeting(&store, "Trois");
        let out = dir.path().join("kb");

        run(&store, &out, Some(skipped)).expect("run");

        let state = progress();
        assert_eq!((state.total, state.done, state.finished), (2, 2, true));
        assert!(state.failed.is_empty(), "{:?}", state.failed);
        for id in [a, b] {
            let linked = store.get(id).expect("get").export_path.expect("link");
            assert!(out.join(linked).is_file());
        }
        assert!(store.get(skipped).expect("get").export_path.is_none());
    }
}
