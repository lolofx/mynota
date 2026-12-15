//! Meeting export: writes a meeting's transcript and every persisted
//! summary to a user-chosen destination path.
//!
//! The Angular UI owns the native "save file" dialog — this command only
//! ever receives an already-chosen `dest` path and writes to it.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use myna_stt::{Speaker, TranscriptSegment};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use crate::auto_export;
use crate::domain::{ExternalSummary, ImportedTranscript, Meeting, MeetingId, Summary};
use crate::error::AppError;
use crate::export_link::LinkState;
use crate::md_format;
use crate::md_sync::speaker_display_name;
use crate::paths;
use crate::state::AppState;
use crate::store::MeetingStore;
use crate::transcript_import::is_unresolved_speaker;

/// Export output format requested by the UI.
#[derive(Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ExportFormat {
    Markdown,
    Text,
    Json,
}

/// Writes `meeting_id`'s transcript and every persisted summary to `dest`,
/// formatted per `format`.
///
/// `async fn`: reads every persisted summary plus the transcript, then
/// writes the rendered document to `dest` — filesystem I/O whose size scales
/// with the meeting, so it runs inside
/// [`tauri::async_runtime::spawn_blocking`] rather than the main thread.
#[tauri::command]
pub async fn export_meeting(
    app: AppHandle,
    meeting_id: String,
    format: ExportFormat,
    dest: PathBuf,
) -> Result<(), AppError> {
    let id = parse_meeting_id(&meeting_id)?;
    let store = app.state::<AppState>().store.clone();
    tauri::async_runtime::spawn_blocking(move || {
        export_meeting_blocking(store.as_ref(), id, format, &dest)
    })
    .await
    .unwrap_or_else(|_| {
        Err(AppError::Store(
            "export_meeting worker thread panicked".to_string(),
        ))
    })
}

/// Export settings as the UI sees them.
#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ExportPrefsDto {
    /// Absolute export folder, or `None` when exporting is off.
    pub folder: Option<String>,
    /// Every meeting was exported once into this folder.
    pub initial_export_done: bool,
    /// Dedicated folder (inside the export folder) whose notes without
    /// `mynota_id` are adopted; `None` adopts nothing.
    pub adopt_folder: Option<String>,
}

/// Reads the export folder setting.
#[tauri::command]
pub fn get_export_prefs() -> Result<ExportPrefsDto, AppError> {
    let root = paths::data_root().map_err(|err| AppError::Path(err.to_string()))?;
    let prefs = auto_export::load(&root);
    Ok(ExportPrefsDto {
        folder: prefs.folder,
        initial_export_done: prefs.initial_done,
        adopt_folder: prefs.adopt_folder,
    })
}

/// Sets the export folder, or turns exporting off with `None` or a blank
/// value. The folder is created when it does not exist yet.
#[tauri::command]
pub fn set_export_folder(folder: Option<String>) -> Result<(), AppError> {
    let root = paths::data_root().map_err(|err| AppError::Path(err.to_string()))?;
    let folder = match folder.as_deref().map(str::trim) {
        None | Some("") => None,
        Some(raw) => Some(auto_export::prepare_folder(raw)?),
    };
    let before = auto_export::load(&root);
    // A new folder starts empty: the initial export is due again.
    let initial_done = before.folder == folder && before.initial_done;
    // The adoption folder lives inside the export folder: a new one resets it.
    let adopt_folder = if before.folder == folder {
        before.adopt_folder
    } else {
        None
    };
    auto_export::save(
        &root,
        &auto_export::ExportPrefs {
            folder,
            initial_done,
            adopt_folder,
        },
    )
}

/// Sets the folder whose notes without `mynota_id` are adopted as meetings, or
/// turns adoption off with `None` or a blank value (the default). The folder
/// must exist and sit strictly inside the export folder.
#[tauri::command]
pub fn set_adopt_folder(folder: Option<String>) -> Result<(), AppError> {
    let root = paths::data_root().map_err(|err| AppError::Path(err.to_string()))?;
    let mut prefs = auto_export::load(&root);
    prefs.adopt_folder = match folder.as_deref().map(str::trim) {
        None | Some("") => None,
        Some(raw) => {
            let export = prefs
                .folder
                .clone()
                .ok_or_else(|| AppError::Path("choose the export folder first".to_string()))?;
            crate::export_link::adoption_scope(Path::new(&export), Some(raw)).ok_or_else(|| {
                AppError::Path(
                    "the adoption folder must be an existing folder inside the export folder"
                        .to_string(),
                )
            })?;
            Some(raw.to_string())
        }
    };
    auto_export::save(&root, &prefs)
}

/// Exports one meeting into the configured folder right now and returns the
/// file's path. Fails with a readable message when no folder is configured.
#[tauri::command]
pub async fn export_meeting_to_folder(
    app: AppHandle,
    meeting_id: String,
) -> Result<String, AppError> {
    let id = parse_meeting_id(&meeting_id)?;
    let store = app.state::<AppState>().store.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let root = paths::data_root().map_err(|err| AppError::Path(err.to_string()))?;
        let folder = auto_export::load(&root).folder.ok_or_else(|| {
            AppError::Path("no export folder is configured: choose one in Settings".to_string())
        })?;
        let path = auto_export::export_to_folder(store.as_ref(), id, Path::new(&folder))?;
        Ok(path.display().to_string())
    })
    .await
    .unwrap_or_else(|_| {
        Err(AppError::Store(
            "export_meeting_to_folder worker thread panicked".to_string(),
        ))
    })
}

/// What a read of the exported file changed, as the UI shows it (P3).
#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SyncDto {
    /// The displayed meeting changed: the UI reloads it.
    pub changed: bool,
    /// Zones read from the file.
    pub zones: Vec<String>,
}

/// Reads the exported file of a meeting into the app (on opening it and when
/// the window gets the focus). While this meeting is being recorded only its
/// notes come in.
#[tauri::command]
pub async fn sync_meeting_from_export(
    app: AppHandle,
    meeting_id: String,
) -> Result<SyncDto, AppError> {
    let id = parse_meeting_id(&meeting_id)?;
    let state = app.state::<AppState>();
    let recording = crate::commands::recording::lock_session(&state)?
        .as_ref()
        .is_some_and(|s| s.meeting_id == id);
    let store = state.store.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let report = auto_export::sync_from_file(store.as_ref(), id, recording)?;
        Ok(SyncDto {
            changed: report.changed(),
            zones: report.imported,
        })
    })
    .await
    .unwrap_or_else(|_| {
        Err(AppError::Store(
            "sync_meeting_from_export worker thread panicked".to_string(),
        ))
    })
}

/// Starts the one-time export of every existing meeting (Q15).
#[tauri::command]
pub fn start_initial_export(app: AppHandle) -> Result<(), AppError> {
    let state = app.state::<AppState>();
    let active = crate::commands::recording::lock_session(&state)?
        .as_ref()
        .map(|s| s.meeting_id);
    crate::initial_export::start(state.store.clone(), active)
}

/// Progress of the initial export, polled by the UI.
#[tauri::command]
pub fn initial_export_progress() -> crate::initial_export::Progress {
    crate::initial_export::progress()
}

/// Where a meeting's exported file stands, as the UI shows it (ADR 0022).
#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ExportLinkDto {
    /// `"linked"`, `"missing"`, `"notExported"` or `"noFolder"` (exporting is
    /// off, so there is nothing to link).
    pub state: &'static str,
    /// Absolute path of the linked file, only when `state` is `"linked"`.
    pub path: Option<String>,
    /// The linked file lost its markers: the app refuses to write into it.
    pub unmarked: bool,
    /// Zones of the linked file edited elsewhere (`block:summary`,
    /// `key:status`...) that the app leaves alone.
    pub modified: Vec<String>,
    /// The file is in the old format (before ADR 0025) and is left as it is.
    pub legacy: bool,
}

/// The configured export folder, or a readable error when exporting is off.
fn export_folder() -> Result<PathBuf, AppError> {
    let root = paths::data_root().map_err(|err| AppError::Path(err.to_string()))?;
    auto_export::load(&root)
        .folder
        .map(PathBuf::from)
        .ok_or_else(|| {
            AppError::Path("no export folder is configured: choose one in Settings".to_string())
        })
}

/// Runs `work` on a blocking thread with the store and the export folder.
async fn on_export_worker<T: Send + 'static>(
    app: &AppHandle,
    name: &'static str,
    work: impl FnOnce(&dyn MeetingStore, &Path) -> Result<T, AppError> + Send + 'static,
) -> Result<T, AppError> {
    let store = app.state::<AppState>().store.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let folder = export_folder()?;
        work(store.as_ref(), &folder)
    })
    .await
    .unwrap_or_else(|_| Err(AppError::Store(format!("{name} worker thread panicked"))))
}

/// Reads whether `meeting_id`'s file is linked, missing or never exported.
#[tauri::command]
pub async fn get_export_link(
    app: AppHandle,
    meeting_id: String,
) -> Result<ExportLinkDto, AppError> {
    let id = parse_meeting_id(&meeting_id)?;
    let root = paths::data_root().map_err(|err| AppError::Path(err.to_string()))?;
    if auto_export::load(&root).folder.is_none() {
        return Ok(ExportLinkDto {
            state: "noFolder",
            path: None,
            unmarked: false,
            modified: Vec::new(),
            legacy: false,
        });
    }
    on_export_worker(&app, "get_export_link", move |store, folder| {
        let (state, path) = auto_export::export_state(store, id, folder)?;
        let health = match state {
            LinkState::Linked => auto_export::export_health(store, id, folder)?,
            _ => auto_export::ExportHealth::default(),
        };
        Ok(ExportLinkDto {
            state: match state {
                LinkState::Linked => "linked",
                LinkState::Missing => "missing",
                LinkState::NotExported => "notExported",
            },
            path: path.map(|p| p.display().to_string()),
            unmarked: health.unmarked,
            modified: health.modified,
            legacy: health.legacy,
        })
    })
    .await
}

/// Makes the meeting adopt `file`, a Markdown file inside the export folder.
#[tauri::command]
pub async fn relink_export(
    app: AppHandle,
    meeting_id: String,
    file: PathBuf,
) -> Result<(), AppError> {
    let id = parse_meeting_id(&meeting_id)?;
    on_export_worker(&app, "relink_export", move |store, folder| {
        auto_export::relink(store, id, folder, &file)
    })
    .await
}

/// Writes a fresh file for the meeting and links it; returns its path.
#[tauri::command]
pub async fn recreate_export(app: AppHandle, meeting_id: String) -> Result<String, AppError> {
    let id = parse_meeting_id(&meeting_id)?;
    on_export_worker(&app, "recreate_export", move |store, folder| {
        Ok(auto_export::recreate(store, id, folder)?
            .display()
            .to_string())
    })
    .await
}

/// Forgets the stored link; the file is left where it is.
#[tauri::command]
pub async fn unlink_export(app: AppHandle, meeting_id: String) -> Result<(), AppError> {
    let id = parse_meeting_id(&meeting_id)?;
    let store = app.state::<AppState>().store.clone();
    tauri::async_runtime::spawn_blocking(move || auto_export::unlink(store.as_ref(), id))
        .await
        .unwrap_or_else(|_| {
            Err(AppError::Store(
                "unlink_export worker thread panicked".to_string(),
            ))
        })
}

/// Reads the export folder (A11): relinks moved files, rebuilds the meetings
/// of unknown ids, adopts the notes without id of the adoption folder (none by
/// default), and follows the tree for the
/// sidebar; returns how many meetings that touched. Also runs once at start.
#[tauri::command]
pub async fn rescan_export_folder(app: AppHandle) -> Result<usize, AppError> {
    let state = app.state::<AppState>();
    let folders = state.folders.clone();
    on_export_worker(&app, "rescan_export_folder", move |store, folder| {
        let root = paths::data_root().ok();
        let deleted = root
            .as_deref()
            .map(crate::folder_import::deleted_ids)
            .unwrap_or_default();
        let adopt_folder = root
            .as_deref()
            .and_then(|r| auto_export::load(r).adopt_folder);
        let scope = crate::export_link::adoption_scope(folder, adopt_folder.as_deref());
        crate::folder_import::import_folder(
            store,
            folders.as_ref(),
            folder,
            &deleted,
            scope.as_deref(),
        )
        .map(|report| report.total())
    })
    .await
}

pub fn export_meeting_blocking(
    store: &dyn MeetingStore,
    id: MeetingId,
    format: ExportFormat,
    dest: &PathBuf,
) -> Result<(), AppError> {
    let home = paths::home_dir_for_export().map_err(|err| AppError::Path(err.to_string()))?;
    export_meeting_confined(store, id, format, dest, &home)
}

/// Core of [`export_meeting_blocking`], parameterized on the confinement
/// root (`$HOME` in production, via [`export_meeting_blocking`]) rather than
/// resolving it internally, so integration tests can exercise real
/// rendering against an isolated `tempfile::tempdir()` destination without
/// writing into the real user home directory -- the same
/// resolve-the-real-thing-at-the-edge, parameterize-the-core pattern
/// `paths::resolve_models_root` uses.
pub fn export_meeting_confined(
    store: &dyn MeetingStore,
    id: MeetingId,
    format: ExportFormat,
    dest: &PathBuf,
    allowed_root: &Path,
) -> Result<(), AppError> {
    validate_export_destination(dest, allowed_root)?;

    let meeting = store.get(id)?;
    let summaries = load_summaries(store, id, &meeting)?;
    let notes = store.read_notes(id)?;
    let external = store.read_external_summaries(id)?;
    let imported = store.read_imported_transcripts(id)?;

    let contents = match format {
        ExportFormat::Markdown => Ok(render_markdown(
            &meeting, &summaries, &external, &imported, &notes,
        )),
        ExportFormat::Text => Ok(render_text(&meeting, &summaries)),
        ExportFormat::Json => render_json(&meeting, &summaries),
    }?;

    fs::write(dest, contents)?;
    Ok(())
}

/// Confines an export destination to somewhere under `home` (the user's
/// home directory), rejecting anything under `home/Library` (macOS's
/// app-support/cache tree, which a native save dialog rooted at the user's
/// home should never resolve into, but which is worth an explicit
/// belt-and-braces reject). This is defence-in-depth, not a live-exploit
/// mitigation: the CSP is `default-src 'self'` and there is no
/// HTML-injection sink in the UI that could smuggle an attacker-controlled
/// `dest` past the native save dialog the caller always uses.
///
/// `dest` frequently does not exist yet -- the user is about to create the
/// file -- so this canonicalizes `dest`'s *parent* directory rather than
/// `dest` itself. Both `home` and the resolved parent are canonicalized
/// before comparison so a symlinked home directory (or a symlinked
/// destination directory) can't be used to escape the confinement check;
/// a canonicalization failure on either side is a typed [`AppError::Path`],
/// never a panic.
///
/// Takes `home` as a parameter (rather than resolving it internally) so
/// every branch is unit-testable against a `tempfile::tempdir()` standing
/// in for `$HOME`, without mutating the real process environment (which
/// `std::env::set_var` requires `unsafe` for, and this workspace forbids
/// `unsafe_code` outright).
fn validate_export_destination(dest: &Path, home: &Path) -> Result<(), AppError> {
    let parent = dest.parent().ok_or_else(|| {
        AppError::Path(format!(
            "export destination has no parent directory: {}",
            dest.file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_else(|| "<unknown>".to_string())
        ))
    })?;
    let canonical_parent = parent.canonicalize().map_err(|err| {
        AppError::Path(format!(
            "failed to resolve the export destination's directory: {err}"
        ))
    })?;
    let canonical_home = home
        .canonicalize()
        .map_err(|err| AppError::Path(format!("failed to resolve the home directory: {err}")))?;

    if !canonical_parent.starts_with(&canonical_home) {
        return Err(AppError::Path(
            "export destination must be inside your home directory".to_string(),
        ));
    }

    let library = canonical_home.join("Library");
    if canonical_parent.starts_with(&library) {
        return Err(AppError::Path(
            "export destination cannot be inside your Library directory".to_string(),
        ));
    }

    Ok(())
}

/// Loads every summary referenced by `meeting`'s [`SummaryRef`](crate::domain::SummaryRef) list.
fn load_summaries(
    store: &dyn MeetingStore,
    id: MeetingId,
    meeting: &Meeting,
) -> Result<Vec<Summary>, AppError> {
    meeting
        .summaries
        .iter()
        .map(|summary_ref| store.read_summary(id, &summary_ref.template, &summary_ref.language))
        .collect()
}

/// Loads `id` and renders it as the Markdown export contract. Shared by the
/// save-dialog export and the export folder (see [`crate::auto_export`]).
pub fn render_contract(
    store: &dyn MeetingStore,
    id: MeetingId,
) -> Result<(Meeting, String), AppError> {
    let meeting = store.get(id)?;
    let summaries = load_summaries(store, id, &meeting)?;
    let notes = store.read_notes(id)?;
    let external = store.read_external_summaries(id)?;
    let imported = store.read_imported_transcripts(id)?;
    let markdown = render_markdown(&meeting, &summaries, &external, &imported, &notes);
    Ok((meeting, markdown))
}

/// Renders `meeting` as the Markdown file of format 2 (ADR 0025,
/// `docs/markdown-format.md`): a front matter, then one marked block per
/// section, so a re-export can rewrite each without touching text the user or
/// the knowledge base added around it.
///
/// The front matter only carries what the app really knows. `language` is
/// written only when the user chose one for the meeting.
fn render_markdown(
    meeting: &Meeting,
    summaries: &[Summary],
    external: &[ExternalSummary],
    imported: &[ImportedTranscript],
    notes: &str,
) -> String {
    let mut segments: Vec<&TranscriptSegment> = meeting
        .transcript
        .as_ref()
        .map(|transcript| transcript.segments.iter().collect())
        .unwrap_or_default();
    // Stable: simultaneous segments of the two tracks keep their stored order.
    segments.sort_by(|a, b| {
        a.start_sec
            .partial_cmp(&b.start_sec)
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    let mut speakers: Vec<String> = Vec::new();
    let mut transcript: Vec<md_format::Line> = Vec::new();
    for segment in &segments {
        let speaker = speaker_display_name(&segment.speaker, &meeting.speaker_names);
        if let Some(name) = &speaker {
            if !speakers.contains(name) {
                speakers.push(name.clone());
            }
        }
        transcript.push(md_format::Line {
            start_sec: segment.start_sec.max(0.0) as u32,
            speaker,
            text: segment.text.clone(),
        });
    }

    // Imported transcripts: names as people, `@1` placeholders (a speaker the
    // export could not name) stay in the lines but are not listed (A5).
    for name in imported
        .iter()
        .flat_map(|t| t.lines.iter().filter_map(|l| l.speaker.as_deref()))
    {
        if !is_unresolved_speaker(name) && !speakers.iter().any(|s| s == name) {
            speakers.push(name.to_string());
        }
    }

    // An imported transcript has no audio: its length is its last time stamp (A6).
    let imported_end = imported
        .iter()
        .flat_map(|t| t.lines.iter().map(|l| l.start_sec))
        .max()
        .map_or(0.0, |sec| sec as f32);
    let duration_sec = if meeting.duration_sec > 0.0 {
        meeting.duration_sec
    } else {
        let audio = meeting
            .transcript
            .as_ref()
            .map_or(0.0, |transcript| transcript.duration().as_secs_f32());
        audio.max(imported_end)
    };
    let has_audio = meeting.transcript.is_some();

    md_format::render(&md_format::DocInput {
        id: meeting.id.to_string(),
        title: meeting.title.clone(),
        date: local_timestamp(meeting.created_at),
        duration: (has_audio || duration_sec > 0.0).then(|| clock(duration_sec)),
        category: meeting.category.clone(),
        series: meeting.series.clone(),
        tags: meeting.tags.clone(),
        language: meeting.audio_language.clone(),
        speakers,
        sources: has_audio
            .then(|| "audio".to_string())
            .into_iter()
            .chain(imported.iter().map(|t| t.source.clone()))
            .collect(),
        // An archived meeting says so; its file stays in the vault.
        status: if meeting.archived {
            "archived"
        } else if !has_summary_text(summaries, external) {
            // Empty summary blocks do not make a summarized meeting (A7).
            "to-summarize"
        } else {
            "summarized"
        }
        .to_string(),
        summaries: summaries
            .iter()
            .map(|s| (s.template.clone(), s.markdown.clone()))
            .collect(),
        pasted: external
            .iter()
            .map(|e| md_format::Pasted {
                id: e.id,
                label: e.label.clone(),
                markdown: e.markdown.clone(),
            })
            .collect(),
        notes: notes.to_string(),
        transcript,
        imports: imported
            .iter()
            .map(|t| {
                let lines = t
                    .lines
                    .iter()
                    .map(|l| md_format::Line {
                        start_sec: l.start_sec,
                        speaker: l.speaker.clone(),
                        text: l.text.clone(),
                    })
                    .collect();
                (t.source.clone(), lines)
            })
            .collect(),
    })
}

/// Whether any summary (generated or pasted) holds text.
fn has_summary_text(summaries: &[Summary], external: &[ExternalSummary]) -> bool {
    summaries.iter().any(|s| !s.markdown.trim().is_empty())
        || external.iter().any(|e| !e.markdown.trim().is_empty())
}

pub(crate) use crate::md_format::clock;

/// `at` expressed in the machine's local time zone, or UTC when the
/// platform cannot tell (the `time` crate refuses in some multi-threaded
/// Unix cases).
pub(crate) fn to_local(at: time::OffsetDateTime) -> time::OffsetDateTime {
    match time::UtcOffset::local_offset_at(at) {
        Ok(offset) => at.to_offset(offset),
        Err(_) => at,
    }
}

/// Local wall-clock time as `YYYY-MM-DDThh:mm:ss`, without an offset: the
/// reader (a person or a model) wants the time the meeting happened on the
/// user's clock.
fn local_timestamp(at: time::OffsetDateTime) -> String {
    let local = to_local(at);
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}",
        local.year(),
        u8::from(local.month()),
        local.day(),
        local.hour(),
        local.minute(),
        local.second()
    )
}

fn render_text(meeting: &Meeting, summaries: &[Summary]) -> String {
    let mut out = format!("{}\n\nTranscript:\n", meeting.title);

    if let Some(transcript) = &meeting.transcript {
        for (speaker, run) in group_by_speaker(&transcript.segments) {
            if let Some(name) = speaker_display_name(&speaker, &meeting.speaker_names) {
                out.push_str(&format!("{name}:\n"));
            }
            for segment in run {
                out.push_str(&segment.text);
                out.push('\n');
            }
        }
    }
    out.push('\n');

    for summary in summaries {
        out.push_str(&format!(
            "Summary ({}):\n{}\n\n",
            summary.template, summary.markdown
        ));
    }

    out
}

/// Groups `segments` into runs of consecutive segments sharing the same
/// [`Speaker`] — the same grouping [`myna_stt::Transcript::attributed_text`]
/// uses — so a renderer emits one speaker header per run instead of one per
/// segment.
fn group_by_speaker(segments: &[TranscriptSegment]) -> Vec<(Speaker, Vec<&TranscriptSegment>)> {
    let mut groups: Vec<(Speaker, Vec<&TranscriptSegment>)> = Vec::new();
    for segment in segments {
        match groups.last_mut() {
            Some((speaker, run)) if *speaker == segment.speaker => run.push(segment),
            _ => groups.push((segment.speaker.clone(), vec![segment])),
        }
    }
    groups
}

/// The shape written by [`ExportFormat::Json`]: the raw meeting plus its
/// resolved summary contents.
#[derive(Serialize)]
struct ExportJson<'a> {
    meeting: &'a Meeting,
    summaries: &'a [Summary],
}

/// Renders `meeting` and `summaries` as pretty-printed JSON.
fn render_json(meeting: &Meeting, summaries: &[Summary]) -> Result<String, AppError> {
    serde_json::to_string_pretty(&ExportJson { meeting, summaries })
        .map_err(|err| AppError::Store(err.to_string()))
}

/// Parses a meeting id from its string form, surfacing an invalid id as
/// [`AppError::NotFound`] rather than a parse error.
fn parse_meeting_id(id: &str) -> Result<MeetingId, AppError> {
    id.parse().map_err(|_| AppError::NotFound(id.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_front_matter_names_the_language_only_when_the_user_chose_one() {
        let plain = Meeting::new("Weekly");
        let tagged = plain.with_capture_hints(Some("en"), None);

        assert!(!render_markdown(&plain, &[], &[], &[], "").contains("language:"));
        assert!(render_markdown(&tagged, &[], &[], &[], "").contains("\nlanguage: en\n"));
    }

    fn teams_import() -> Vec<ImportedTranscript> {
        let line = |start_sec: u32, speaker: &str, text: &str| crate::domain::ImportedLine {
            start_sec,
            speaker: Some(speaker.to_string()),
            text: text.to_string(),
        };
        vec![ImportedTranscript {
            source: "teams".into(),
            lines: vec![
                line(3, "André", "Café &#233;"),
                line(61, "@1", "Oui."),
                line(3606, "André", "Fin."),
            ],
        }]
    }

    #[test]
    fn an_imported_transcript_has_decoded_text_listed_people_and_a_duration() {
        let md = render_markdown(&Meeting::new("Teams"), &[], &[], &teams_import(), "");

        // Entities are decoded once, at import: the export writes text as stored.
        assert!(md.contains("Café &#233;"), "{md}");
        assert!(md.contains("speakers:\n  - André\n"), "{md}");
        assert!(!md.contains("  - @1"), "{md}");
        assert!(md.contains("\nduration: 01:00:06\n"), "{md}");
    }

    #[test]
    fn empty_summaries_do_not_make_a_summarized_meeting() {
        let empty = Summary {
            template: "key-points".into(),
            markdown: "  \n".into(),
            created_at: time::OffsetDateTime::UNIX_EPOCH,
            language: "fr".into(),
        };
        let full = Summary {
            markdown: "Points".into(),
            ..empty.clone()
        };
        let meeting = Meeting::new("T");

        assert!(render_markdown(&meeting, &[empty.clone()], &[], &[], "")
            .contains("status: to-summarize"));
        assert!(
            render_markdown(&meeting, &[empty, full], &[], &[], "").contains("status: summarized")
        );
    }

    // --- validate_export_destination: at-rest confinement (security
    // hardening) --------------------------------------------------------

    #[test]
    fn validate_export_destination_rejects_a_dest_outside_the_home_directory() {
        // Arrange: `home` and `dest` are two unrelated tempdirs, so `dest`'s
        // parent can never resolve under `home`. Confirmed this fails
        // against the pre-fix code, which had no confinement check at all
        // and would have happily written to any destination the caller
        // supplied.
        let home = tempfile::tempdir().expect("tempdir");
        let outside = tempfile::tempdir().expect("tempdir");
        let dest = outside.path().join("meeting-export.md");
        std::fs::write(&dest, b"placeholder").expect("seed dest so its parent exists");

        // Act
        let result = validate_export_destination(&dest, home.path());

        // Assert
        assert!(
            matches!(result, Err(AppError::Path(_))),
            "expected AppError::Path for a destination outside the home directory, got: {result:?}"
        );
    }

    #[test]
    fn validate_export_destination_rejects_a_dest_inside_library() {
        // Arrange: `dest`'s parent is `home/Library/Caches`, which must be
        // refused even though it is technically "inside home".
        let home = tempfile::tempdir().expect("tempdir");
        let library_caches = home.path().join("Library").join("Caches");
        std::fs::create_dir_all(&library_caches).expect("create Library/Caches fixture");
        let dest = library_caches.join("meeting-export.md");

        // Act
        let result = validate_export_destination(&dest, home.path());

        // Assert
        assert!(
            matches!(result, Err(AppError::Path(_))),
            "expected AppError::Path for a destination under ~/Library, got: {result:?}"
        );
    }

    #[test]
    fn validate_export_destination_accepts_a_dest_directly_under_home() {
        // Arrange: an ordinary save-dialog destination, e.g. ~/Downloads.
        let home = tempfile::tempdir().expect("tempdir");
        let downloads = home.path().join("Downloads");
        std::fs::create_dir_all(&downloads).expect("create Downloads fixture");
        let dest = downloads.join("meeting-export.md");

        // Act
        let result = validate_export_destination(&dest, home.path());

        // Assert
        assert!(
            result.is_ok(),
            "an ordinary destination under home must be accepted, got: {result:?}"
        );
    }
}
