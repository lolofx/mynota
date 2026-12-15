//! Export folder (PRD R5): when the user picks a folder, every meeting is
//! written there as one Markdown file as soon as its transcript, speaker
//! labels or summary change, so downstream tooling can pick the file up with
//! no manual step.
//!
//! The folder lives under the `"export"` key of `<data_root>/preferences.json`
//! and mirrors [`crate::summary_prefs`]'s storage contract: reads never fail,
//! writes merge into the existing top-level object.
//!
//! Exporting is a convenience layered on top of operations that already
//! succeeded, so [`after_save`] never returns an error: a full disk or a
//! missing network drive must not fail a transcription.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::classement;
use crate::commands::export::{render_contract, to_local};
use crate::domain::{Meeting, MeetingId};
use crate::error::AppError;
use crate::export_link::{self, LinkState};
use crate::paths;
use crate::store::MeetingStore;

/// One export at a time: a delayed notes export and a summary export for the
/// same meeting must not interleave their read-merge-write.
pub(crate) static EXPORT_LOCK: Mutex<()> = Mutex::new(());

const PREFERENCES_FILE: &str = "preferences.json";
const EXPORT_KEY: &str = "export";

/// Longest title slug, in characters, kept in an exported file name.
const MAX_SLUG_CHARS: usize = 60;

/// Persisted export settings.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ExportPrefs {
    /// Absolute path of the export folder; `None` turns exporting off.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<String>,
    /// Every meeting existing when the folder was chosen was exported once
    /// (P3). Reset when the folder changes.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub initial_done: bool,
    /// Absolute path of the dedicated folder (inside the export folder) whose
    /// notes without `mynota_id` are adopted as meetings. `None` (default)
    /// adopts nothing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub adopt_folder: Option<String>,
}

/// Loads the export settings. Never fails: a missing, unreadable or corrupt
/// file yields the defaults (exporting off).
pub fn load(root: &Path) -> ExportPrefs {
    let Ok(raw) = fs::read_to_string(root.join(PREFERENCES_FILE)) else {
        return ExportPrefs::default();
    };
    serde_json::from_str::<Value>(&raw)
        .ok()
        .and_then(|value| value.get(EXPORT_KEY).cloned())
        .and_then(|export| serde_json::from_value(export).ok())
        .unwrap_or_default()
}

/// Persists `prefs` under the `"export"` key, keeping every other key.
pub fn save(root: &Path, prefs: &ExportPrefs) -> Result<(), AppError> {
    let path = root.join(PREFERENCES_FILE);
    let mut map = fs::read_to_string(&path)
        .ok()
        .and_then(|raw| serde_json::from_str::<Value>(&raw).ok())
        .and_then(|value| match value {
            Value::Object(map) => Some(map),
            _ => None,
        })
        .unwrap_or_default();
    map.insert(
        EXPORT_KEY.to_string(),
        serde_json::to_value(prefs).map_err(|err| AppError::Store(err.to_string()))?,
    );
    paths::create_dir_all_0700(root)?;
    let json = serde_json::to_string_pretty(&Value::Object(map))
        .map_err(|err| AppError::Store(err.to_string()))?;
    paths::write_0600(&path, json.as_bytes())?;
    Ok(())
}

/// Validates a folder chosen in Settings: it must be an absolute path that
/// is, or can become, a directory.
pub fn prepare_folder(raw: &str) -> Result<String, AppError> {
    let folder = raw.trim();
    let path = Path::new(folder);
    if !path.is_absolute() {
        return Err(AppError::Path(
            "the export folder must be an absolute path".to_string(),
        ));
    }
    fs::create_dir_all(path)
        .map_err(|err| AppError::Path(format!("cannot use this export folder: {err}")))?;
    if !path.is_dir() {
        return Err(AppError::Path(
            "the export folder is not a directory".to_string(),
        ));
    }
    Ok(folder.to_string())
}

/// `YYYY-MM-DD_hh-mm_title-slug.md`, in local time.
///
/// The name a first export gets. Once a meeting is exported, its stored link
/// takes over, so a renamed meeting does not leave a second file behind. The date prefix also means the name can
/// never be a reserved Windows device name.
pub fn file_name(meeting: &Meeting) -> String {
    let local = to_local(meeting.created_at);
    format!(
        "{:04}-{:02}-{:02}_{:02}-{:02}_{}.md",
        local.year(),
        u8::from(local.month()),
        local.day(),
        local.hour(),
        local.minute(),
        slug(&meeting.title)
    )
}

/// A file-system-safe rendering of `title`: letters and digits kept
/// (accents included), everything else collapsed into single dashes.
fn slug(title: &str) -> String {
    let mut out = String::new();
    let mut gap = false;
    for c in title.chars() {
        if c.is_alphanumeric() {
            if gap && !out.is_empty() {
                out.push('-');
            }
            gap = false;
            out.push(c);
        } else {
            gap = true;
        }
    }
    let trimmed: String = out.chars().take(MAX_SLUG_CHARS).collect();
    let trimmed = trimmed.trim_end_matches('-');
    if trimmed.is_empty() {
        "meeting".to_string()
    } else {
        trimmed.to_string()
    }
}

/// Writes `id` into `folder` as one Markdown file and returns its path.
///
/// The meeting's stored link wins over the default name, so a renamed meeting
/// keeps one file; the link (and the fingerprints of what was written, see
/// [`crate::export_zones`]) is stored on first export and whenever they
/// change. A file that moved is followed. Text the user added outside the
/// `mynota` markers, and zones edited elsewhere, are kept (see
/// [`crate::export_link`]); an existing file is never replaced whole.
pub fn export_to_folder(
    store: &dyn MeetingStore,
    id: MeetingId,
    folder: &Path,
) -> Result<PathBuf, AppError> {
    let _guard = EXPORT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    export_locked(store, id, folder, true)
}

/// Body of [`export_to_folder`], with [`EXPORT_LOCK`] held. When the file sits
/// in another folder than the meeting says (the knowledge base moved it), the
/// location is updated and the file written once more so its `category` and
/// `series` keys follow.
fn export_locked(
    store: &dyn MeetingStore,
    id: MeetingId,
    folder: &Path,
    again: bool,
) -> Result<PathBuf, AppError> {
    // A meeting whose file moved, was renamed or was never linked finds it by
    // its id before anything is written: the link is stored even when the
    // file lost its markers, so no second file is ever created (A12).
    relink_to_owned_file(store, id, folder)?;
    // The file is the data: read what the knowledge base changed first, so
    // the write below starts from it (P3).
    if let Err(err) = crate::md_import::sync_locked(store, id, folder, false) {
        eprintln!("myna-app: reading the export before writing failed: {err}");
    }
    let (meeting, markdown) = render_contract(store, id)?;
    let target = classement::Location::new(meeting.category.as_deref(), meeting.series.as_deref())
        .file(&file_name(&meeting));
    if meeting.export_path.is_none() {
        classement::check_length(folder, &target).map_err(AppError::Path)?;
    }
    let outcome = export_link::write_export(
        folder,
        meeting.export_path.as_deref(),
        &meeting.id.to_string(),
        &target,
        &markdown,
        &meeting.export_base,
    )?;
    // A file Mynota named follows the title and the date (A3).
    let mut outcome = outcome;
    match export_link::follow_name(folder, &outcome.relative, &file_name(&meeting)) {
        Ok(Some(renamed)) => outcome.relative = renamed,
        Ok(None) => {}
        Err(err) => eprintln!("myna-app: renaming the export after the title failed: {err}"),
    }
    let moved = meeting.export_path.as_deref() != Some(outcome.relative.as_str());
    let located = classement::location_of(&outcome.relative);
    let relocated = located.category != meeting.category || located.series != meeting.series;
    if moved || relocated || meeting.export_base != outcome.base {
        store.save(
            &store
                .get(id)?
                .with_export_path(Some(outcome.relative.clone()))
                .with_export_base(outcome.base)
                .with_location(located.category, located.series),
        )?;
    }
    if relocated && again {
        return export_locked(store, id, folder, false);
    }
    Ok(folder.join(outcome.relative))
}

/// Stores the link to the file that carries `id`'s `mynota_id` when the
/// stored one is missing or gone. Nothing is written in any file.
fn relink_to_owned_file(
    store: &dyn MeetingStore,
    id: MeetingId,
    folder: &Path,
) -> Result<(), AppError> {
    let meeting = store.get(id)?;
    if export_link::state(folder, meeting.export_path.as_deref()) == LinkState::Linked {
        return Ok(());
    }
    if let Some(owned) = export_link::find_owned(folder, &id.to_string()) {
        if meeting.export_path.as_deref() != Some(owned.as_str()) {
            store.save(&meeting.with_export_path(Some(owned)))?;
        }
    }
    Ok(())
}

/// What is wrong with the linked file, as the UI shows it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ExportHealth {
    /// The file lost the markers: the app refuses to write into it.
    pub unmarked: bool,
    /// Zones edited elsewhere (`block:summary`, `key:status`...) that the
    /// app leaves alone.
    pub modified: Vec<String>,
    /// The file is in format 1 and is left as it is (ADR 0025): text outside
    /// the markers, or a block edited elsewhere, so it cannot be moved to
    /// format 2 without losing something.
    pub legacy: bool,
}

/// Compares the linked file with what the app would write now, without
/// writing anything.
pub fn export_health(
    store: &dyn MeetingStore,
    id: MeetingId,
    folder: &Path,
) -> Result<ExportHealth, AppError> {
    let (meeting, markdown) = render_contract(store, id)?;
    let Some(rel) = meeting.export_path.as_deref() else {
        return Ok(ExportHealth::default());
    };
    let Ok(text) = fs::read_to_string(export_link::resolve(folder, rel)?) else {
        return Ok(ExportHealth::default());
    };
    if !export_link::has_markers(&text) {
        return Ok(ExportHealth {
            unmarked: true,
            modified: Vec::new(),
            legacy: false,
        });
    }
    let merged = export_link::merge(&text, &markdown, &meeting.export_base)?;
    Ok(ExportHealth {
        unmarked: false,
        modified: merged.modified,
        legacy: merged.legacy,
    })
}

/// Where a meeting's export stands, and the file's path when it is linked.
pub fn export_state(
    store: &dyn MeetingStore,
    id: MeetingId,
    folder: &Path,
) -> Result<(LinkState, Option<PathBuf>), AppError> {
    let meeting = store.get(id)?;
    let state = export_link::state(folder, meeting.export_path.as_deref());
    let path = match (&state, &meeting.export_path) {
        (LinkState::Linked, Some(rel)) => Some(export_link::resolve(folder, rel)?),
        _ => None,
    };
    Ok((state, path))
}

/// Makes `id` adopt `file`, a Markdown file chosen inside the export folder.
pub fn relink(
    store: &dyn MeetingStore,
    id: MeetingId,
    folder: &Path,
    file: &Path,
) -> Result<(), AppError> {
    let meeting = store.get(id)?;
    let relative = export_link::adopt(folder, file, &meeting.id.to_string())?;
    store.save(
        &meeting
            .with_export_path(Some(relative))
            .with_export_base(Default::default()),
    )
}

/// Forgets the stored link; the file is left alone.
pub fn unlink(store: &dyn MeetingStore, id: MeetingId) -> Result<(), AppError> {
    store.save(
        &store
            .get(id)?
            .with_export_path(None)
            .with_export_base(Default::default()),
    )
}

/// Writes a fresh file for `id` and links it, dropping the old link first so
/// a refused (marker-less) file is not merged into.
pub fn recreate(
    store: &dyn MeetingStore,
    id: MeetingId,
    folder: &Path,
) -> Result<PathBuf, AppError> {
    unlink(store, id)?;
    export_to_folder(store, id, folder)
}

/// Relinks meetings to files that moved inside `folder`: a meeting whose
/// linked file is missing, or that was never linked, adopts the file whose
/// front matter carries its id. Returns how many meetings were relinked.
pub fn relink_by_scan(store: &dyn MeetingStore, folder: &Path) -> Result<usize, AppError> {
    let mut found: HashMap<String, Vec<String>> = HashMap::new();
    for (id, relative) in export_link::scan(folder) {
        found.entry(id).or_default().push(relative);
    }
    if found.is_empty() {
        return Ok(0);
    }
    let mut relinked = 0;
    for meeting in store.list()? {
        let Some(candidates) = found.get(&meeting.id.to_string()) else {
            continue;
        };
        // A copy that lost its markers is not adopted: it would refuse every write.
        let Some(relative) = export_link::pick_marked(folder, candidates) else {
            continue;
        };
        let current = export_link::state(folder, meeting.export_path.as_deref());
        if current == LinkState::Linked || meeting.export_path.as_deref() == Some(relative.as_str())
        {
            continue;
        }
        // The same file, only elsewhere: its fingerprints still hold.
        store.save(&meeting.with_export_path(Some(relative)))?;
        relinked += 1;
    }
    Ok(relinked)
}

/// The configured export folder, when there is one.
pub fn configured_folder() -> Option<PathBuf> {
    let root = paths::data_root().ok()?;
    load(&root).folder.map(PathBuf::from)
}

/// Reads the linked file of `id` into the meeting (P3): what the knowledge
/// base changed since the app last wrote shows in the app. With `only_notes`
/// (a recording is running) nothing but the notes comes in. A meeting
/// without a link, or no export folder, is left as it is.
pub fn sync_from_file(
    store: &dyn MeetingStore,
    id: MeetingId,
    only_notes: bool,
) -> Result<crate::md_import::SyncReport, AppError> {
    let Some(folder) = configured_folder() else {
        return Ok(Default::default());
    };
    sync_from_file_in(store, id, &folder, only_notes)
}

/// [`sync_from_file`] for an explicit export folder.
pub fn sync_from_file_in(
    store: &dyn MeetingStore,
    id: MeetingId,
    folder: &Path,
    only_notes: bool,
) -> Result<crate::md_import::SyncReport, AppError> {
    let _guard = EXPORT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    crate::md_import::sync_locked(store, id, folder, only_notes)
}

/// Runs `work` with the export lock held: no export writes a file while a
/// folder or a meeting is being moved (P4).
pub fn with_export_lock<T>(work: impl FnOnce() -> T) -> T {
    let _guard = EXPORT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    work()
}

/// Exports `id` when an export folder is configured. Call it right after a
/// meeting is saved. Never fails the caller; problems are logged.
pub fn after_save(store: &dyn MeetingStore, id: MeetingId) {
    let Ok(root) = paths::data_root() else {
        return;
    };
    let Some(folder) = load(&root).folder else {
        return;
    };
    if let Err(err) = export_to_folder(store, id, Path::new(&folder)) {
        eprintln!("myna-app: export to folder failed: {err}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::fs_store::FsMeetingStore;
    use myna_stt::{Speaker, Transcript, TranscriptSegment};

    fn segment(start: f32, text: &str, speaker: Speaker) -> TranscriptSegment {
        TranscriptSegment {
            start_sec: start,
            end_sec: start + 1.0,
            text: text.to_string(),
            speaker,
            speaker_pinned: false,
            suspect_reasons: Vec::new(),
            original_text: None,
            edited: false,
        }
    }

    fn saved_meeting(store: &FsMeetingStore, title: &str) -> Meeting {
        let meeting = store.create(title).expect("create");
        let updated = meeting
            .with_transcript(Transcript {
                segments: vec![segment(4.0, "Bonjour.", Speaker::me())],
            })
            .with_duration(42.0);
        store.save(&updated).expect("save");
        updated
    }

    #[test]
    fn slug_keeps_letters_and_digits_and_collapses_the_rest() {
        assert_eq!(slug("Point projet"), "Point-projet");
        assert_eq!(slug("  Réunion: équipe / Q3 !! "), "Réunion-équipe-Q3");
        assert_eq!(slug("a<b>c|d?e*f\"g\\h"), "a-b-c-d-e-f-g-h");
    }

    #[test]
    fn slug_falls_back_when_nothing_usable_is_left() {
        assert_eq!(slug(""), "meeting");
        assert_eq!(slug("???"), "meeting");
    }

    #[test]
    fn slug_is_capped_without_a_trailing_dash() {
        let long = "mot ".repeat(40);
        let out = slug(&long);
        assert!(out.chars().count() <= MAX_SLUG_CHARS);
        assert!(!out.ends_with('-'));
    }

    #[test]
    fn file_name_is_dated_and_markdown() {
        let dir = tempfile::tempdir().expect("tempdir");
        let store = FsMeetingStore::new(dir.path());
        let meeting = saved_meeting(&store, "Point projet");

        let name = file_name(&meeting);

        assert!(name.ends_with("_Point-projet.md"), "{name}");
        let (date, _) = name.split_once('_').expect("date prefix");
        assert_eq!(date.len(), 10, "{name}");
    }

    #[test]
    fn exporting_writes_one_file_and_overwrites_it_on_a_second_export() {
        let dir = tempfile::tempdir().expect("tempdir");
        let store = FsMeetingStore::new(dir.path());
        let meeting = saved_meeting(&store, "Point projet");
        let out = dir.path().join("notes").join("deeper");

        let first = export_to_folder(&store, meeting.id, &out).expect("first export");
        let second = export_to_folder(&store, meeting.id, &out).expect("second export");

        assert_eq!(first, second);
        let entries: Vec<_> = fs::read_dir(&out).expect("read dir").collect();
        assert_eq!(entries.len(), 1, "no temporary file may be left behind");
        let text = fs::read_to_string(&first).expect("read");
        assert!(text.starts_with("---\ntitle: Point projet\n"), "{text}");
        assert!(text.contains("[00:00:04] Me: Bonjour.\n"), "{text}");
    }

    #[test]
    fn prefs_round_trip_and_keep_other_keys() {
        let dir = tempfile::tempdir().expect("tempdir");
        fs::write(
            dir.path().join(PREFERENCES_FILE),
            br#"{"summary":{"guidelines":"Be brief."}}"#,
        )
        .expect("seed");

        save(
            dir.path(),
            &ExportPrefs {
                folder: Some("C:\\notes".into()),
                ..ExportPrefs::default()
            },
        )
        .expect("save");

        assert_eq!(load(dir.path()).folder.as_deref(), Some("C:\\notes"));
        let raw = fs::read_to_string(dir.path().join(PREFERENCES_FILE)).expect("read");
        let value: Value = serde_json::from_str(&raw).expect("json");
        assert_eq!(value["summary"]["guidelines"], "Be brief.");
    }

    #[test]
    fn adopt_folder_is_empty_by_default_and_round_trips() {
        let dir = tempfile::tempdir().expect("tempdir");
        assert_eq!(load(dir.path()).adopt_folder, None);
        // An old preferences file without the key adopts nothing.
        fs::write(
            dir.path().join(PREFERENCES_FILE),
            br#"{"export":{"folder":"/notes"}}"#,
        )
        .expect("seed");
        assert_eq!(load(dir.path()).adopt_folder, None);

        save(
            dir.path(),
            &ExportPrefs {
                folder: Some("/notes".into()),
                adopt_folder: Some("/notes/inbox".into()),
                ..ExportPrefs::default()
            },
        )
        .expect("save");
        assert_eq!(
            load(dir.path()).adopt_folder.as_deref(),
            Some("/notes/inbox")
        );
    }

    #[test]
    fn prefs_default_to_exporting_off_when_the_file_is_missing_or_corrupt() {
        let dir = tempfile::tempdir().expect("tempdir");
        assert_eq!(load(dir.path()), ExportPrefs::default());
        fs::write(dir.path().join(PREFERENCES_FILE), b"{not json").expect("write");
        assert_eq!(load(dir.path()), ExportPrefs::default());
    }

    #[test]
    fn prepare_folder_requires_an_absolute_path_and_creates_it() {
        let dir = tempfile::tempdir().expect("tempdir");
        assert!(prepare_folder("relative/notes").is_err());
        assert!(prepare_folder("").is_err());

        let wanted = dir.path().join("a").join("b");
        let stored = prepare_folder(&format!(" {} ", wanted.display())).expect("prepare");

        assert_eq!(stored, wanted.display().to_string());
        assert!(wanted.is_dir());
    }

    #[test]
    fn a_renamed_meeting_keeps_its_one_file_and_the_link_is_stored() {
        let dir = tempfile::tempdir().expect("tempdir");
        let store = FsMeetingStore::new(dir.path());
        let meeting = saved_meeting(&store, "Point projet");
        let out = dir.path().join("vault");

        let first = export_to_folder(&store, meeting.id, &out).expect("first");
        store
            .save(&store.get(meeting.id).expect("get").with_title("Revue Q3"))
            .expect("rename");
        let second = export_to_folder(&store, meeting.id, &out).expect("second");

        assert_eq!(first, second);
        assert_eq!(fs::read_dir(&out).expect("dir").count(), 1);
        assert!(fs::read_to_string(&second)
            .expect("read")
            .contains("title: Revue Q3\n"));
        let stored = store.get(meeting.id).expect("get").export_path;
        assert_eq!(
            stored.as_deref(),
            first.file_name().and_then(|n| n.to_str())
        );
    }

    #[test]
    fn a_moved_file_is_relinked_by_the_scan_and_a_deleted_one_is_recreated() {
        let dir = tempfile::tempdir().expect("tempdir");
        let store = FsMeetingStore::new(dir.path());
        let meeting = saved_meeting(&store, "Point projet");
        let out = dir.path().join("vault");
        let first = export_to_folder(&store, meeting.id, &out).expect("export");

        fs::create_dir_all(out.join("sub")).expect("mkdir");
        let moved = out.join("sub").join(first.file_name().expect("name"));
        fs::rename(&first, &moved).expect("move");
        assert_eq!(
            export_state(&store, meeting.id, &out).expect("state").0,
            LinkState::Missing
        );

        assert_eq!(relink_by_scan(&store, &out).expect("scan"), 1);
        let (state, path) = export_state(&store, meeting.id, &out).expect("state");
        assert_eq!(state, LinkState::Linked);
        assert_eq!(path.as_deref(), Some(moved.as_path()));
        assert_eq!(relink_by_scan(&store, &out).expect("again"), 0);

        fs::remove_file(&moved).expect("delete");
        let again = recreate(&store, meeting.id, &out).expect("recreate");
        assert_eq!(again, first);
        assert_eq!(
            export_state(&store, meeting.id, &out).expect("state").0,
            LinkState::Linked
        );
    }

    #[test]
    fn unlink_forgets_the_file_and_leaves_it_in_place() {
        let dir = tempfile::tempdir().expect("tempdir");
        let store = FsMeetingStore::new(dir.path());
        let meeting = saved_meeting(&store, "Point projet");
        let out = dir.path().join("vault");
        let file = export_to_folder(&store, meeting.id, &out).expect("export");

        unlink(&store, meeting.id).expect("unlink");

        assert!(file.is_file());
        assert_eq!(
            export_state(&store, meeting.id, &out).expect("state").0,
            LinkState::NotExported
        );
    }

    #[test]
    fn a_meeting_json_without_export_path_still_loads() {
        let dir = tempfile::tempdir().expect("tempdir");
        let store = FsMeetingStore::new(dir.path());
        let meeting = saved_meeting(&store, "Ancienne réunion");
        assert_eq!(store.get(meeting.id).expect("get").export_path, None);
    }

    #[test]
    fn a_summary_edited_in_the_kb_is_read_into_the_app_while_the_title_follows() {
        let dir = tempfile::tempdir().expect("tempdir");
        let store = FsMeetingStore::new(dir.path());
        let meeting = saved_meeting(&store, "Point projet");
        let out = dir.path().join("vault");
        let file = export_to_folder(&store, meeting.id, &out).expect("first");
        assert!(!store.get(meeting.id).expect("get").export_base.is_empty());
        let edited = fs::read_to_string(&file).expect("read").replace(
            "<!-- mynota:begin summary:meeting-notes -->\n",
            "<!-- mynota:begin summary:meeting-notes -->\nRésumé de la KB\n",
        );
        fs::write(&file, edited).expect("kb edit");

        store
            .save(&store.get(meeting.id).expect("get").with_title("Revue Q3"))
            .expect("rename");
        export_to_folder(&store, meeting.id, &out).expect("second");

        let text = fs::read_to_string(&file).expect("read");
        assert!(text.contains("title: Revue Q3\n"), "{text}");
        assert!(text.contains("Résumé de la KB"), "{text}");
        // The file is the data: the app now shows the KB's summary.
        let reloaded = store.get(meeting.id).expect("get");
        let summary = store
            .read_summary(meeting.id, "meeting-notes", &reloaded.summaries[0].language)
            .expect("summary");
        assert_eq!(summary.markdown.trim(), "Résumé de la KB");
        assert!(reloaded.file_edited.contains("block:summary:meeting-notes"));
        let health = export_health(&store, meeting.id, &out).expect("health");
        assert!(health.modified.is_empty(), "{:?}", health.modified);
        assert!(!health.unmarked);
    }

    #[test]
    fn the_kb_can_correct_the_notes_the_transcript_and_the_tags() {
        let dir = tempfile::tempdir().expect("tempdir");
        let store = FsMeetingStore::new(dir.path());
        let meeting = saved_meeting(&store, "Point projet");
        let out = dir.path().join("vault");
        let file = export_to_folder(&store, meeting.id, &out).expect("first");
        let edited = fs::read_to_string(&file)
            .expect("read")
            .replace("Bonjour.", "Bonjour à tous.")
            .replace("Me: ", "Alice: ")
            .replace(
                "<!-- mynota:begin notes -->\n",
                "<!-- mynota:begin notes -->\nma note\n",
            )
            .replace("status:", "tags:\n  - client-x\nstatus:");
        fs::write(&file, edited).expect("kb edit");

        let report = sync_from_file_in(&store, meeting.id, &out, false).expect("sync");

        assert!(report.changed());
        let reloaded = store.get(meeting.id).expect("get");
        let segment = &reloaded.transcript.as_ref().expect("transcript").segments[0];
        assert_eq!(segment.text, "Bonjour à tous.");
        assert_eq!(segment.original_text.as_deref(), Some("Bonjour."));
        assert!(segment.edited && segment.speaker_pinned);
        assert_eq!(
            reloaded
                .speaker_names
                .get(segment.speaker.as_str())
                .map(String::as_str),
            Some("Alice")
        );
        assert_eq!(reloaded.tags, vec!["client-x"]);
        assert!(store
            .read_notes(meeting.id)
            .expect("notes")
            .contains("ma note"));
        assert!(reloaded.file_edited.contains("block:transcript:audio"));

        // Nothing is left to read, and an app write keeps the KB's text.
        assert!(!sync_from_file_in(&store, meeting.id, &out, false)
            .expect("again")
            .changed());
        export_to_folder(&store, meeting.id, &out).expect("write");
        let text = fs::read_to_string(&file).expect("read");
        assert!(text.contains("[00:00:04] Alice: Bonjour à tous."), "{text}");
        assert!(text.contains("  - client-x"), "{text}");
    }

    #[test]
    fn while_recording_only_the_notes_come_in() {
        let dir = tempfile::tempdir().expect("tempdir");
        let store = FsMeetingStore::new(dir.path());
        let meeting = saved_meeting(&store, "Point projet");
        let out = dir.path().join("vault");
        let file = export_to_folder(&store, meeting.id, &out).expect("first");
        let edited = fs::read_to_string(&file)
            .expect("read")
            .replace("Bonjour.", "Autre chose.")
            .replace(
                "<!-- mynota:begin notes -->\n",
                "<!-- mynota:begin notes -->\nune note\n",
            );
        fs::write(&file, edited).expect("kb edit");

        sync_from_file_in(&store, meeting.id, &out, true).expect("sync");

        let reloaded = store.get(meeting.id).expect("get");
        assert_eq!(
            reloaded.transcript.expect("transcript").segments[0].text,
            "Bonjour."
        );
        assert!(store
            .read_notes(meeting.id)
            .expect("notes")
            .contains("une note"));
    }

    #[test]
    fn replacing_a_zone_written_in_the_file_needs_a_confirmation() {
        let dir = tempfile::tempdir().expect("tempdir");
        let store = FsMeetingStore::new(dir.path());
        let meeting = saved_meeting(&store, "Point projet");
        let out = dir.path().join("vault");
        let file = export_to_folder(&store, meeting.id, &out).expect("first");
        let edited = fs::read_to_string(&file)
            .expect("read")
            .replace("Bonjour.", "Bonjour corrigé.");
        fs::write(&file, edited).expect("kb edit");
        sync_from_file_in(&store, meeting.id, &out, false).expect("sync");
        let zones = ["block:transcript:audio".to_string()];

        let refused = crate::md_import::guard_overwrite_with(&store, meeting.id, &zones, false);
        assert!(matches!(refused, Err(AppError::EditedInFile(z)) if z == zones));
        assert!(crate::md_import::guard_overwrite_with(&store, meeting.id, &zones, true).is_ok());

        crate::md_import::clear_file_edited(&store, meeting.id, &zones);
        assert!(crate::md_import::guard_overwrite_with(&store, meeting.id, &zones, false).is_ok());
    }

    #[test]
    fn a_linked_file_that_lost_its_markers_is_reported_and_left_alone() {
        let dir = tempfile::tempdir().expect("tempdir");
        let store = FsMeetingStore::new(dir.path());
        let meeting = saved_meeting(&store, "Point projet");
        let out = dir.path().join("vault");
        let file = export_to_folder(&store, meeting.id, &out).expect("first");
        fs::write(&file, "---\ntitle: x\n---\nrestructured\n").expect("kb rewrite");

        assert!(export_to_folder(&store, meeting.id, &out).is_err());

        assert_eq!(
            fs::read_to_string(&file).expect("read"),
            "---\ntitle: x\n---\nrestructured\n"
        );
        assert!(
            export_health(&store, meeting.id, &out)
                .expect("health")
                .unmarked
        );
    }

    #[test]
    fn unlinking_forgets_the_fingerprints_too() {
        let dir = tempfile::tempdir().expect("tempdir");
        let store = FsMeetingStore::new(dir.path());
        let meeting = saved_meeting(&store, "Point projet");
        export_to_folder(&store, meeting.id, &dir.path().join("vault")).expect("export");

        unlink(&store, meeting.id).expect("unlink");

        assert!(store.get(meeting.id).expect("get").export_base.is_empty());
    }
}
