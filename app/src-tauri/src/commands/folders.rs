//! Folder listing, creation, renaming, deletion, and meeting-assignment
//! commands.
//!
//! Every command here is an `async fn` that hands its store call to
//! [`tauri::async_runtime::spawn_blocking`], mirroring the idiom in
//! `crate::commands::meetings`.

use tauri::{AppHandle, Manager};

use crate::commands::recording::lock_session;
use crate::domain::{FolderId, Meeting, MeetingId};
use crate::dto::{FolderDto, MeetingDto};
use crate::error::AppError;
use crate::ingest;
use crate::session::guard_not_recording;
use crate::state::AppState;
use crate::store::{FolderStore, MeetingStore};
use crate::tree_sync;

/// Maximum length, in Unicode scalar values, a folder name may have.
/// Mirrors `crate::commands::meetings::MAX_TITLE_LENGTH`.
pub const MAX_FOLDER_NAME_LENGTH: usize = 100;

/// Trims and length-caps a proposed folder name.
///
/// Returns `None` when the trimmed name is empty. Otherwise returns the
/// trimmed name, capped at [`MAX_FOLDER_NAME_LENGTH`] Unicode scalar values
/// (`chars()`, not bytes, so multi-byte names are never split
/// mid-character). Mirrors `crate::commands::meetings::normalize_title`.
pub fn normalize_folder_name(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    Some(trimmed.chars().take(MAX_FOLDER_NAME_LENGTH).collect())
}

/// Assigns (or unassigns, when `folder_id` is `None`) the meeting `id` to
/// `folder_id`.
///
/// Refuses with [`AppError::Busy`] when `id` is the meeting the active
/// recording session (if any) is currently recording into — see
/// [`guard_not_recording`]. Idempotent: when the meeting's `folder_id`
/// already matches `folder_id`, this returns the meeting unchanged without
/// writing to disk. Never validates `folder_id` against the folder store —
/// see `crate::domain::meeting::Meeting::folder_id`'s docs for why.
pub fn set_meeting_folder_blocking(
    meetings: &dyn MeetingStore,
    id: MeetingId,
    folder_id: Option<FolderId>,
    active: Option<MeetingId>,
) -> Result<Meeting, AppError> {
    guard_not_recording(active, id)?;

    let meeting = meetings.get(id)?;
    if meeting.folder_id == folder_id {
        return Ok(meeting);
    }
    let updated = meeting.with_folder(folder_id);
    meetings.save(&updated)?;
    Ok(updated)
}

/// Runs `work` on the blocking pool, with a panic turned into an error.
async fn blocking<T: Send + 'static>(
    name: &'static str,
    work: impl FnOnce() -> Result<T, AppError> + Send + 'static,
) -> Result<T, AppError> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .unwrap_or_else(|_| Err(AppError::Store(format!("{name} worker thread panicked"))))
}

/// Lists the folders (categories, then their series) after bringing them in
/// step with the export folder tree: a directory the knowledge base created
/// shows up, a file it moved changes its meeting's folder, and the old flat
/// folders become categories (P4).
#[tauri::command]
pub async fn list_folders(app: AppHandle) -> Result<Vec<FolderDto>, AppError> {
    blocking("list_folders", move || {
        let state = app.state::<AppState>();
        let root = crate::auto_export::configured_folder();
        // The sidebar must still load when the tree cannot be read.
        let synced = crate::auto_export::with_export_lock(|| {
            tree_sync::sync(
                state.folders.as_ref(),
                state.store.as_ref(),
                root.as_deref(),
            )
        });
        if let Err(err) = synced {
            eprintln!("myna-app: reading the export folder tree failed: {err}");
        }
        Ok(state
            .folders
            .list()?
            .into_iter()
            .map(FolderDto::from)
            .collect())
    })
    .await
}

/// Creates a category, or a series of the category `parent_id`; its directory
/// is created in the export folder.
#[tauri::command]
pub async fn create_folder(
    app: AppHandle,
    name: String,
    parent_id: Option<String>,
) -> Result<FolderDto, AppError> {
    let parent = parent_id.as_deref().map(parse_folder_id).transpose()?;
    blocking("create_folder", move || {
        let state = app.state::<AppState>();
        let root = crate::auto_export::configured_folder();
        tree_sync::create_folder(state.folders.as_ref(), root.as_deref(), &name, parent)
            .map(FolderDto::from)
    })
    .await
}

/// Renames the folder `folder_id` and its directory; its meetings follow.
#[tauri::command]
pub async fn rename_folder(
    app: AppHandle,
    folder_id: String,
    name: String,
) -> Result<FolderDto, AppError> {
    let id = parse_folder_id(&folder_id)?;
    blocking("rename_folder", move || {
        let state = app.state::<AppState>();
        let root = crate::auto_export::configured_folder();
        crate::auto_export::with_export_lock(|| {
            tree_sync::rename_folder(
                state.folders.as_ref(),
                state.store.as_ref(),
                root.as_deref(),
                id,
                &name,
            )
        })
        .map(FolderDto::from)
    })
    .await
}

/// Deletes the folder `folder_id` when it is empty (no meeting, no series, an
/// empty directory).
#[tauri::command]
pub async fn delete_folder(app: AppHandle, folder_id: String) -> Result<(), AppError> {
    let id = parse_folder_id(&folder_id)?;
    blocking("delete_folder", move || {
        let state = app.state::<AppState>();
        let root = crate::auto_export::configured_folder();
        tree_sync::delete_folder(
            state.folders.as_ref(),
            state.store.as_ref(),
            root.as_deref(),
            id,
        )
    })
    .await
}

/// Files the meeting `id` under `folder_id` (`None`: the root of the export
/// folder): its file moves there and is rewritten with its new `category` and
/// `series`.
pub(crate) fn file_meeting(
    state: &AppState,
    id: MeetingId,
    folder_id: Option<FolderId>,
) -> Result<Meeting, AppError> {
    let root = crate::auto_export::configured_folder();
    let updated = crate::auto_export::with_export_lock(|| {
        tree_sync::set_meeting_folder(
            state.folders.as_ref(),
            state.store.as_ref(),
            root.as_deref(),
            id,
            folder_id,
        )
    })?;
    crate::auto_export::after_save(state.store.as_ref(), id);
    Ok(state.store.get(id).unwrap_or(updated))
}

/// Assigns (or unassigns) the meeting `meeting_id` to `folder_id`.
#[tauri::command]
pub async fn set_meeting_folder(
    app: AppHandle,
    meeting_id: String,
    folder_id: Option<String>,
) -> Result<MeetingDto, AppError> {
    let id = parse_meeting_id(&meeting_id)?;
    let parsed_folder_id = match folder_id {
        Some(raw) => Some(parse_folder_id(&raw)?),
        None => None,
    };
    blocking("set_meeting_folder", move || {
        let state = app.state::<AppState>();
        let active_meeting_id = lock_session(&state)?
            .as_ref()
            .map(|session| session.meeting_id);
        guard_not_recording(active_meeting_id, id)?;
        let updated = file_meeting(&state, id, parsed_folder_id)?;
        let has_audio = ingest::has_audio(&state.store.audio_path(id));
        let has_system_track = ingest::has_audio(&state.store.system_track_path(id));
        Ok(MeetingDto::from_meeting(
            updated,
            has_audio,
            has_system_track,
        ))
    })
    .await
}

/// Parses a folder id from its string form, surfacing an invalid id as
/// [`AppError::NotFound`] rather than a parse error. Mirrors
/// `crate::commands::meetings::parse_meeting_id`.
fn parse_folder_id(id: &str) -> Result<FolderId, AppError> {
    id.parse().map_err(|_| AppError::NotFound(id.to_string()))
}

/// Parses a meeting id from its string form, surfacing an invalid id as
/// [`AppError::NotFound`] rather than a parse error. Local mirror of the
/// private `crate::commands::meetings::parse_meeting_id` idiom (that
/// function isn't `pub(crate)`, so it can't be reused directly here).
fn parse_meeting_id(id: &str) -> Result<MeetingId, AppError> {
    id.parse().map_err(|_| AppError::NotFound(id.to_string()))
}
