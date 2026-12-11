//! Free tags of a meeting (P4): normalized the Obsidian way, written to the
//! `tags` key of the exported file, and read back from it (see
//! [`crate::md_import`]).

use tauri::{AppHandle, Manager};

use crate::classement;
use crate::commands::recording::lock_session;
use crate::dto::MeetingDto;
use crate::error::AppError;
use crate::ingest;
use crate::session::guard_not_recording;
use crate::state::AppState;
use crate::store::MeetingStore;

/// Most tags on one meeting.
pub const MAX_TAGS: usize = 30;

/// Replaces the tags of meeting `meeting_id` with the normalized `tags`; the
/// exported file is rewritten (its `tags` key, unless the knowledge base
/// changed it since the app last wrote it).
#[tauri::command]
pub async fn set_meeting_tags(
    app: AppHandle,
    meeting_id: String,
    tags: Vec<String>,
) -> Result<MeetingDto, AppError> {
    let id = meeting_id
        .parse()
        .map_err(|_| AppError::NotFound(meeting_id.clone()))?;
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let active = lock_session(&state)?
            .as_ref()
            .map(|session| session.meeting_id);
        guard_not_recording(active, id)?;
        let mut tags = classement::normalize_tags(&tags);
        tags.truncate(MAX_TAGS);
        let meeting = state.store.get(id)?;
        let updated = if meeting.tags == tags {
            meeting
        } else {
            let updated = meeting.with_tags(tags);
            state.store.save(&updated)?;
            crate::auto_export::after_save(state.store.as_ref(), id);
            state.store.get(id).unwrap_or(updated)
        };
        let has_audio = ingest::has_audio(&state.store.audio_path(id));
        let has_system_track = ingest::has_audio(&state.store.system_track_path(id));
        Ok(MeetingDto::from_meeting(
            updated,
            has_audio,
            has_system_track,
        ))
    })
    .await
    .unwrap_or_else(|_| {
        Err(AppError::Store(
            "set_meeting_tags worker thread panicked".to_string(),
        ))
    })
}
