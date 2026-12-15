//! Opening a note that has no `mynota_id` (P9): a Markdown file chosen in the
//! export folder becomes a meeting without audio. The text stays in place;
//! the file only gains `mynota_id`, `mynota_format` and the blocks it lacks
//! (`note_adopt`). Explicit action only, no automatic detection (Q14).

use std::path::Path;

use tauri::{AppHandle, Manager};
use time::OffsetDateTime;

use crate::auto_export;
use crate::classement;
use crate::commands::meetings::resolve_new_title;
use crate::domain::MeetingId;
use crate::dto::MeetingDto;
use crate::error::AppError;
use crate::export_link::{self, ID_KEY};
use crate::ingest;
use crate::note_adopt::{self, NoteError};
use crate::paths;
use crate::state::AppState;
use crate::store::{FolderStore, MeetingStore};
use crate::tree_sync;

/// Largest note read, in bytes.
const MAX_BYTES: u64 = 5_000_000;

fn failure(code: &str) -> AppError {
    AppError::Store(code.to_string())
}

/// Adopts the Markdown file at `path` (inside the export folder) as a new
/// meeting without audio, filed where the file sits. A file that already
/// carries the `mynota_id` of a known meeting just returns that meeting.
#[tauri::command]
pub async fn open_note(app: AppHandle, path: String) -> Result<MeetingDto, AppError> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let store = state.store.as_ref();
        let root = paths::data_root().map_err(|err| AppError::Path(err.to_string()))?;
        let Some(folder) = auto_export::load(&root).folder else {
            return Err(failure("NOTE_NO_EXPORT_FOLDER"));
        };
        let folder = Path::new(&folder);
        let file = Path::new(&path);
        if !export_link::is_markdown(file) || !file.is_file() {
            return Err(failure("NOTE_NOT_MARKDOWN"));
        }
        let relative = export_link::relative_to(folder, file)?;
        if std::fs::metadata(file)?.len() > MAX_BYTES {
            return Err(failure("NOTE_TOO_LARGE"));
        }
        let id = auto_export::with_export_lock(|| -> Result<MeetingId, AppError> {
            let text = String::from_utf8_lossy(&std::fs::read(file)?).into_owned();
            if let Some(owner) =
                export_link::front_matter_value(&text, ID_KEY).filter(|v| !v.is_empty())
            {
                return owner
                    .parse::<MeetingId>()
                    .ok()
                    .filter(|id| store.get(*id).is_ok())
                    .ok_or_else(|| failure("NOTE_OWNED_BY_UNKNOWN"));
            }
            // The folders of the export tree must exist before the note is filed.
            if let Err(err) = tree_sync::sync(state.folders.as_ref(), store, Some(folder)) {
                eprintln!("myna-app: syncing the folders before opening a note failed: {err}");
            }
            adopt_note_locked(store, state.folders.as_ref(), file, &relative, &text)
        })?;
        // The file now holds its id: the usual export reads it back (title,
        // tags, zones) and keeps every word of the note.
        auto_export::after_save(store, id);
        let meeting = store.get(id)?;
        Ok(MeetingDto::from_meeting(
            meeting,
            ingest::has_audio(&store.audio_path(id)),
            ingest::has_audio(&store.system_track_path(id)),
        ))
    })
    .await
    .unwrap_or_else(|_| Err(failure("open_note worker thread panicked")))
}

/// Turns the note `text` of `file` (a Markdown file without `mynota_id`,
/// `relative` to the export folder) into a meeting without audio: the file
/// gains the id and the blocks it lacks, its text stays. The export lock is
/// held by the caller, and the folders of the export tree already exist.
pub(crate) fn adopt_note_locked(
    store: &dyn MeetingStore,
    folders: &dyn FolderStore,
    file: &Path,
    relative: &str,
    text: &str,
) -> Result<MeetingId, AppError> {
    let stem = file
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or_default();
    let title = resolve_new_title(&note_adopt::title_of(text, stem), OffsetDateTime::now_utc());
    let location = classement::location_of(relative);
    let folder_id = folders
        .list()
        .ok()
        .and_then(|all| tree_sync::folder_at(&all, &location));
    let meeting = store
        .create(&title)?
        .with_location(location.category, location.series)
        .with_folder(folder_id)
        .with_export_path(Some(relative.to_string()));
    store.save(&meeting)?;
    let id = meeting.id;
    let adopted = crate::commands::export::render_contract(store, id).and_then(|(_, fresh)| {
        note_adopt::adopt(text, &fresh, &id.to_string()).map_err(|err| match err {
            NoteError::AlreadyOwned(_) => failure("NOTE_OWNED_BY_UNKNOWN"),
        })
    });
    let written =
        adopted.and_then(
            |adopted| match export_link::write_if_unchanged(file, text, &adopted) {
                Ok(true) => Ok(()),
                Ok(false) => Err(failure("NOTE_CHANGED")),
                Err(err) => Err(AppError::Io(err)),
            },
        );
    if let Err(err) = written {
        let _ = store.delete(id);
        return Err(err);
    }
    Ok(id)
}
