//! Rebuilds the app from the export folder (A11, A12): the folder is the data,
//! the store only a cache. Run at start and on demand:
//!
//! 1. a meeting whose file moved or was renamed is relinked by its `mynota_id`;
//! 2. the folders of the sidebar follow the tree on disk;
//! 3. a file that carries the `mynota_id` of a meeting this installation does
//!    not know (another PC, a wiped cache) becomes that meeting again, read
//!    back from the file;
//! 4. a note written outside Mynota (no `mynota_id`) is adopted like "Open a
//!    note…" does: it gains the id and the blocks it lacks, its text stays.
//!    Only in the dedicated adoption folder chosen in Settings (a folder inside
//!    the export folder); with no such folder nothing is ever adopted.

use std::collections::HashSet;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use crate::auto_export;
use crate::classement;
use crate::commands::open_note::adopt_note_locked;
use crate::domain::{Meeting, MeetingId};
use crate::error::AppError;
use crate::export_link;
use crate::md_import;
use crate::store::{FolderStore, MeetingStore};
use crate::tree_sync;

/// Largest note adopted, in bytes (same cap as "Open a note…").
const MAX_NOTE_BYTES: u64 = 5_000_000;

/// File of the data root listing the meetings the user deleted in the app, so
/// the file they left in the export folder is not turned into a meeting again.
const DELETED_FILE: &str = "deleted-meetings.txt";

/// Notes whose adoption failed in this session, keyed by path, size and
/// modification time: a failing note is not retried (and logged) at every
/// rescan until it changes.
static FAILED_ADOPTIONS: Mutex<Option<HashSet<String>>> = Mutex::new(None);

fn failure_key(folder: &Path, relative: &str) -> String {
    let stamp = fs::metadata(folder.join(relative))
        .ok()
        .map(|m| {
            let secs = m
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map_or(0, |d| d.as_nanos());
            format!("{}:{secs}", m.len())
        })
        .unwrap_or_default();
    format!("{relative}|{stamp}")
}

fn already_failed(key: &str) -> bool {
    FAILED_ADOPTIONS
        .lock()
        .ok()
        .and_then(|guard| guard.as_ref().map(|set| set.contains(key)))
        .unwrap_or(false)
}

fn remember_failure(key: String) {
    if let Ok(mut guard) = FAILED_ADOPTIONS.lock() {
        guard.get_or_insert_with(HashSet::new).insert(key);
    }
}

fn deleted_path(root: &Path) -> PathBuf {
    root.join(DELETED_FILE)
}

/// Remembers that `id` was deleted (best effort: a failure only means the
/// leftover file may come back at the next start).
pub fn mark_deleted(root: &Path, id: MeetingId) {
    let written = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(deleted_path(root))
        .and_then(|mut file| writeln!(file, "{id}"));
    if let Err(err) = written {
        eprintln!("myna-app: remembering a deleted meeting failed: {err}");
    }
}

/// Ids of the meetings deleted in the app.
pub fn deleted_ids(root: &Path) -> HashSet<String> {
    fs::read_to_string(deleted_path(root))
        .map(|text| text.lines().map(|l| l.trim().to_string()).collect())
        .unwrap_or_default()
}

/// What a pass did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FolderImport {
    /// Meetings whose moved file was found again.
    pub relinked: usize,
    /// Meetings rebuilt from a file whose id the store did not know.
    pub rebuilt: usize,
    /// Notes without `mynota_id` that became meetings.
    pub adopted: usize,
}

impl FolderImport {
    /// How many meetings were created or relinked.
    pub fn total(&self) -> usize {
        self.relinked + self.rebuilt + self.adopted
    }
}

/// Reads `folder` into the stores. `adopt_under` is the relative directory
/// whose notes without id are adopted (see [`adoption_scope`]); `None` adopts
/// nothing. A file that cannot be read or adopted is logged and skipped, never
/// fatal.
pub fn import_folder(
    store: &dyn MeetingStore,
    folders: &dyn FolderStore,
    folder: &Path,
    deleted: &HashSet<String>,
    adopt_under: Option<&str>,
) -> Result<FolderImport, AppError> {
    auto_export::with_export_lock(|| {
        let mut report = FolderImport {
            relinked: auto_export::relink_by_scan(store, folder)?,
            ..Default::default()
        };
        tree_sync::sync(folders, store, Some(folder))?;

        let mut known: HashSet<String> = store
            .list()?
            .iter()
            .map(|meeting| meeting.id.to_string())
            .collect();
        for (id, relative) in export_link::scan(folder) {
            if known.contains(&id) || deleted.contains(&id) {
                continue;
            }
            let Ok(meeting_id) = id.parse::<MeetingId>() else {
                continue;
            };
            match rebuild(store, folders, folder, meeting_id, &relative) {
                Ok(()) => {
                    known.insert(id);
                    report.rebuilt += 1;
                }
                Err(err) => {
                    eprintln!("myna-app: rebuilding {relative} from the folder failed: {err}")
                }
            }
        }

        if let Some(sub) = adopt_under {
            for relative in export_link::scan_untagged_under(folder, sub) {
                let key = failure_key(folder, &relative);
                if already_failed(&key) {
                    continue;
                }
                match adopt(store, folders, folder, &relative) {
                    Ok(true) => report.adopted += 1,
                    Ok(false) => {}
                    Err(err) => {
                        eprintln!("myna-app: adopting {relative} failed: {err}");
                        remember_failure(key);
                    }
                }
            }
        }
        Ok(report)
    })
}

/// A meeting with the id of `relative`, filed where the file sits, then read
/// back from the file (title, date, notes, transcript, summaries, tags).
fn rebuild(
    store: &dyn MeetingStore,
    folders: &dyn FolderStore,
    folder: &Path,
    id: MeetingId,
    relative: &str,
) -> Result<(), AppError> {
    let location = classement::location_of(relative);
    let folder_id = folders
        .list()
        .ok()
        .and_then(|all| tree_sync::folder_at(&all, &location));
    let stem = Path::new(relative)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("meeting");
    let mut meeting = Meeting::new(stem);
    meeting.id = id;
    let meeting = meeting
        .with_location(location.category, location.series)
        .with_folder(folder_id)
        .with_export_path(Some(relative.to_string()));
    store.save(&meeting)?;
    if let Err(err) = md_import::sync_locked(store, id, folder, false) {
        let _ = store.delete(id);
        return Err(err);
    }
    Ok(())
}

/// Adopts one untagged note; `false` when it was skipped (too large, changed).
fn adopt(
    store: &dyn MeetingStore,
    folders: &dyn FolderStore,
    folder: &Path,
    relative: &str,
) -> Result<bool, AppError> {
    let file = export_link::resolve(folder, relative)?;
    if std::fs::metadata(&file)?.len() > MAX_NOTE_BYTES {
        return Ok(false);
    }
    let text = String::from_utf8_lossy(&std::fs::read(&file)?).into_owned();
    // Another pass may have given it an id meanwhile.
    if export_link::front_matter_value(&text, export_link::ID_KEY).is_some_and(|v| !v.is_empty()) {
        return Ok(false);
    }
    let id = adopt_note_locked(store, folders, &file, relative, &text)?;
    md_import::sync_locked(store, id, folder, false)?;
    Ok(true)
}
