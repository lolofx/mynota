//! A meeting created without audio (P5): its exported file exists at once and
//! the Notes tab is where the user starts. Audio can be recorded into it
//! later (`start_recording` with a `meeting_id`).

use tauri::{AppHandle, Manager};
use time::OffsetDateTime;

use crate::classement;
use crate::commands::meetings::resolve_new_title;
use crate::commands::recording::place_in_folder;
use crate::domain::FolderId;
use crate::dto::MeetingDto;
use crate::error::AppError;
use crate::ingest;
use crate::state::AppState;
use crate::store::MeetingStore;

/// Most tags on one meeting; same cap as `set_meeting_tags`.
const MAX_TAGS: usize = crate::commands::tags::MAX_TAGS;

/// Creates a meeting with no audio and no transcript, files it in `folder_id`
/// (category or series), and exports its file immediately when an export
/// folder is set. `title` empty: a timestamp title.
#[tauri::command]
pub async fn create_meeting(
    app: AppHandle,
    title: String,
    language: Option<String>,
    speakers: Option<u8>,
    folder_id: Option<String>,
    tags: Option<Vec<String>>,
) -> Result<MeetingDto, AppError> {
    let folder = folder_id
        .as_deref()
        .and_then(|raw| raw.parse::<FolderId>().ok());
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let title = resolve_new_title(
            &title,
            crate::commands::export::to_local(OffsetDateTime::now_utc()),
        );
        let created = state.store.create(&title)?;
        let mut meeting = created.with_capture_hints(language.as_deref(), speakers);
        if let Some(folder) = folder {
            meeting = place_in_folder(&state, meeting, folder)?;
        }
        let mut tags = classement::normalize_tags(&tags.unwrap_or_default());
        tags.truncate(MAX_TAGS);
        meeting = meeting.with_tags(tags);
        state.store.save(&meeting)?;
        crate::auto_export::after_save(state.store.as_ref(), meeting.id);
        let id = meeting.id;
        let meeting = state.store.get(id).unwrap_or(meeting);
        Ok(MeetingDto::from_meeting(
            meeting,
            ingest::has_audio(&state.store.audio_path(id)),
            ingest::has_audio(&state.store.system_track_path(id)),
        ))
    })
    .await
    .unwrap_or_else(|_| {
        Err(AppError::Store(
            "create_meeting worker thread panicked".to_string(),
        ))
    })
}
