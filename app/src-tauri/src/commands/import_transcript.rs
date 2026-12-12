//! Transcripts imported from other tools (P7): a WebVTT or text file becomes
//! a `transcript:<source>` block of a meeting, either a new one without audio
//! or an existing one (even days later).

use std::path::Path;

use serde::Serialize;
use tauri::{AppHandle, Manager};
use time::OffsetDateTime;

use crate::commands::meetings::resolve_new_title;
use crate::commands::recording::place_in_folder;
use crate::domain::{FolderId, ImportedLine, ImportedTranscript, MeetingId};
use crate::dto::MeetingDto;
use crate::error::AppError;
use crate::ingest;
use crate::state::AppState;
use crate::store::MeetingStore;
use crate::transcript_import::{self, Cue, ImportError};

/// Largest transcript file read, in bytes.
const MAX_BYTES: u64 = 5_000_000;

/// An imported transcript as the UI sees it.
#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ImportedTranscriptDto {
    pub source: String,
    pub lines: Vec<ImportedLineDto>,
}

/// One line of an imported transcript.
#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ImportedLineDto {
    pub start_sec: u32,
    pub speaker: Option<String>,
    pub text: String,
}

impl From<ImportedTranscript> for ImportedTranscriptDto {
    fn from(t: ImportedTranscript) -> Self {
        Self {
            source: t.source,
            lines: t
                .lines
                .into_iter()
                .map(|l| ImportedLineDto {
                    start_sec: l.start_sec,
                    speaker: l.speaker,
                    text: l.text,
                })
                .collect(),
        }
    }
}

/// Puts `cues` in the list under `source`: replaces a transcript imported
/// earlier under the same name, else appends (import order is file order).
pub fn with_transcript(
    mut list: Vec<ImportedTranscript>,
    source: &str,
    cues: &[Cue],
) -> Vec<ImportedTranscript> {
    let lines: Vec<ImportedLine> = cues
        .iter()
        .map(|c| ImportedLine {
            start_sec: c.start_sec,
            speaker: c.speaker.clone(),
            text: c.text.clone(),
        })
        .collect();
    match list.iter_mut().find(|t| t.source == source) {
        Some(existing) => existing.lines = lines,
        None => list.push(ImportedTranscript {
            source: source.to_string(),
            lines,
        }),
    }
    list
}

fn read_cues(path: &Path) -> Result<Vec<Cue>, AppError> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_lowercase)
        .unwrap_or_default();
    if !matches!(ext.as_str(), "vtt" | "txt") {
        return Err(AppError::Store(format!(
            "IMPORT_FORMAT: .{ext} (attendu : .vtt ou .txt)"
        )));
    }
    let size = std::fs::metadata(path)?.len();
    if size > MAX_BYTES {
        return Err(AppError::Store("IMPORT_TOO_LARGE".to_string()));
    }
    let bytes = std::fs::read(path)?;
    let text = String::from_utf8_lossy(&bytes);
    transcript_import::parse(&text).map_err(|err| {
        AppError::Store(match err {
            ImportError::Empty => "IMPORT_EMPTY".to_string(),
            ImportError::Unrecognized => "IMPORT_UNRECOGNIZED".to_string(),
        })
    })
}

/// Imports the transcript file at `path`. With `meeting_id`, adds it to that
/// meeting; without, creates a meeting without audio (titled `title`, else the
/// file name) filed in `folder_id`. `source` names the block (`teams` by
/// default); importing the same source again replaces it.
#[tauri::command]
pub async fn import_transcript(
    app: AppHandle,
    path: String,
    source: Option<String>,
    meeting_id: Option<String>,
    title: Option<String>,
    folder_id: Option<String>,
) -> Result<MeetingDto, AppError> {
    let folder = folder_id
        .as_deref()
        .and_then(|raw| raw.parse::<FolderId>().ok());
    let target = meeting_id
        .as_deref()
        .map(|raw| {
            raw.parse::<MeetingId>()
                .map_err(|_| AppError::NotFound(raw.to_string()))
        })
        .transpose()?;
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let file = Path::new(&path);
        let cues = read_cues(file)?;
        let source = transcript_import::source_id(source.as_deref().unwrap_or("teams"));
        let store = state.store.as_ref();
        let id = match target {
            Some(id) => {
                store.get(id)?;
                id
            }
            None => {
                let fallback = file
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or_default();
                let wanted = title.as_deref().unwrap_or(fallback);
                let meeting =
                    store.create(&resolve_new_title(wanted, OffsetDateTime::now_utc()))?;
                let meeting = match folder {
                    Some(folder) => place_in_folder(&state, meeting, folder)?,
                    None => meeting,
                };
                store.save(&meeting)?;
                meeting.id
            }
        };
        let list = with_transcript(store.read_imported_transcripts(id)?, &source, &cues);
        store.write_imported_transcripts(id, &list)?;
        // A new meeting is exported at once; an existing one is re-exported
        // (the block is added, the KB's text around it is kept).
        crate::auto_export::after_save(store, id);
        let meeting = store.get(id)?;
        Ok(MeetingDto::from_meeting(
            meeting,
            ingest::has_audio(&store.audio_path(id)),
            ingest::has_audio(&store.system_track_path(id)),
        ))
    })
    .await
    .unwrap_or_else(|_| {
        Err(AppError::Store(
            "import_transcript worker thread panicked".to_string(),
        ))
    })
}

/// The transcripts imported into `meeting_id`, in import order.
#[tauri::command]
pub async fn list_imported_transcripts(
    app: AppHandle,
    meeting_id: String,
) -> Result<Vec<ImportedTranscriptDto>, AppError> {
    let id = meeting_id
        .parse::<MeetingId>()
        .map_err(|_| AppError::NotFound(meeting_id.clone()))?;
    let store = app.state::<AppState>().store.clone();
    tauri::async_runtime::spawn_blocking(move || {
        Ok(store
            .read_imported_transcripts(id)?
            .into_iter()
            .map(Into::into)
            .collect())
    })
    .await
    .unwrap_or_else(|_| {
        Err(AppError::Store(
            "list_imported_transcripts worker thread panicked".to_string(),
        ))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cue(text: &str) -> Cue {
        Cue {
            start_sec: 1,
            speaker: Some("Alice".into()),
            text: text.into(),
        }
    }

    #[test]
    fn a_new_source_is_appended_and_the_same_source_replaced() {
        let one = with_transcript(Vec::new(), "teams", &[cue("a")]);
        let two = with_transcript(one, "zoom", &[cue("b")]);
        let again = with_transcript(two, "teams", &[cue("c")]);
        assert_eq!(
            again.iter().map(|t| t.source.as_str()).collect::<Vec<_>>(),
            ["teams", "zoom"]
        );
        assert_eq!(again[0].lines[0].text, "c");
    }
}
