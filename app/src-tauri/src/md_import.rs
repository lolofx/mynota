//! Applies what [`crate::md_sync`] read from the exported file to the stored
//! meeting (P3): the file is the data, `meeting.json` and the files next to it
//! are the cache the app displays from.
//!
//! The caller holds the export lock (see `auto_export`).

use std::fs;
use std::path::Path;

use time::{OffsetDateTime, PrimitiveDateTime, UtcOffset};

use crate::domain::{ExternalSummary, ImportedLine, ImportedTranscript, MeetingId, SummaryRef};
use crate::error::AppError;
use crate::md_sync::{self, Import};
use crate::store::MeetingStore;
use crate::{export_link, export_zones, md_parse};

/// What a pass over the file did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SyncReport {
    /// Zones read from the file into the meeting.
    pub imported: Vec<String>,
    /// The tags of the file differ from the cached ones.
    pub tags_changed: bool,
}

impl SyncReport {
    /// Whether the displayed meeting changed.
    pub fn changed(&self) -> bool {
        !self.imported.is_empty() || self.tags_changed
    }
}

/// `YYYY-MM-DDThh:mm:ss` on the user's clock, as an instant.
pub(crate) fn parse_local(value: &str) -> Option<OffsetDateTime> {
    let format =
        time::format_description::parse("[year]-[month]-[day]T[hour]:[minute]:[second]").ok()?;
    let naive = PrimitiveDateTime::parse(value, &format).ok()?;
    let offset = UtcOffset::local_offset_at(naive.assume_utc()).unwrap_or(UtcOffset::UTC);
    Some(naive.assume_offset(offset))
}

/// A line read from the file, as the cache of an imported transcript keeps it.
fn imported_line(line: &crate::md_format::Line) -> ImportedLine {
    ImportedLine {
        start_sec: line.start_sec,
        speaker: line.speaker.clone(),
        text: line.text.clone(),
    }
}

/// Reads the linked file of `id` and takes into the meeting every zone the
/// knowledge base changed since the app last wrote it. The base fingerprint of
/// a zone that was read becomes the file's own, so the app may rewrite it
/// after an action of the user. With `only_notes` (a recording is running)
/// nothing but the notes comes in.
pub fn sync_locked(
    store: &dyn MeetingStore,
    id: MeetingId,
    folder: &Path,
    only_notes: bool,
) -> Result<SyncReport, AppError> {
    let none = Ok(SyncReport::default());
    let (meeting, fresh) = crate::commands::export::render_contract(store, id)?;
    let Some(rel) = meeting.export_path.clone() else {
        return none;
    };
    let Ok(text) = fs::read_to_string(export_link::resolve(folder, &rel)?) else {
        return none;
    };
    let Some(parsed) = md_parse::parse(&text) else {
        return none;
    };
    let Ok(merged) = export_link::merge(&text, &fresh, &meeting.export_base) else {
        return none;
    };
    if merged.legacy {
        return none;
    }
    let mut imports = md_sync::imports(&parsed, &merged.modified, only_notes);
    // Tags come on every pass: only a change is worth a write.
    imports.retain(
        |i| !matches!(i, Import::Tags(t) if crate::classement::normalize_tags(t) == meeting.tags),
    );
    if imports.is_empty() {
        return none;
    }

    let mut report = SyncReport::default();
    let mut base = meeting.export_base.clone();
    let mut file_edited: Vec<String> = Vec::new();
    let (mut title, mut date, mut language, mut archived) = (None, None, None, None);
    let mut tags = None;
    let mut transcript = None;
    let mut refs: Vec<SummaryRef> = Vec::new();
    let mut externals: Option<Vec<ExternalSummary>> = None;
    let mut imported: Option<Vec<ImportedTranscript>> = None;
    let mut dropped: Vec<(String, String)> = Vec::new();

    // Notes typed in the app and not written yet win over the file's: the
    // zone stays "modified in the KB" and the app leaves it alone (bug 8).
    let notes_unsaved = meeting.export_base.get("block:notes").is_some_and(|last| {
        export_link::zone_text(&fresh, "block:notes")
            .is_some_and(|now| export_zones::fingerprint(&now) != *last)
    });

    for import in imports {
        let zone = import.zone();
        let mut done = true;
        if notes_unsaved && matches!(import, Import::Notes(_)) {
            continue;
        }
        match import {
            Import::Title(value) => title = Some(value),
            Import::Date(value) => match parse_local(&value) {
                Some(at) => date = Some(at),
                None => done = false,
            },
            Import::Language(value) => language = Some(value),
            Import::Archived(value) => {
                if value == meeting.archived {
                    // The file says nothing new about the archive: its status stays the KB's.
                    done = false;
                } else {
                    archived = Some(value);
                }
            }
            Import::Tags(value) => {
                // Written by hand in the file: same notation as the app's own.
                let value = crate::classement::normalize_tags(&value);
                if value != meeting.tags {
                    tags = Some(value);
                    report.tags_changed = true;
                }
            }
            Import::Notes(markdown) => store.write_notes(id, &markdown)?,
            Import::Summary { template, markdown } => {
                let existing = meeting.summaries.iter().find(|s| s.template == template);
                let language = existing.map_or_else(
                    || myna_llm::DEFAULT_SUMMARY_LANGUAGE.to_string(),
                    |s| s.language.clone(),
                );
                if markdown.trim().is_empty() {
                    if existing.is_some() {
                        dropped.push((template, language));
                    }
                } else {
                    let path = store.save_summary(id, &template, &language, &markdown)?;
                    refs.push(SummaryRef {
                        template,
                        created_at: OffsetDateTime::now_utc(),
                        path,
                        language,
                        stale: false,
                    });
                    file_edited.extend(zone.clone());
                }
            }
            Import::Pasted {
                id: pasted_id,
                label,
                markdown,
            } => {
                if externals.is_none() {
                    externals = Some(store.read_external_summaries(id)?);
                }
                let Some(list) = externals.as_mut() else {
                    continue;
                };
                list.retain(|e| e.id != pasted_id || !markdown.trim().is_empty());
                if !markdown.trim().is_empty() {
                    match list.iter_mut().find(|e| e.id == pasted_id) {
                        Some(e) => {
                            e.markdown = markdown;
                            if !label.is_empty() {
                                e.label = label;
                            }
                        }
                        None => list.push(ExternalSummary {
                            id: pasted_id,
                            label: if label.is_empty() {
                                format!("#{pasted_id}")
                            } else {
                                label
                            },
                            markdown,
                            created_at: OffsetDateTime::now_utc(),
                        }),
                    }
                }
            }
            Import::Imported { source, lines } => {
                if imported.is_none() {
                    imported = Some(store.read_imported_transcripts(id)?);
                }
                let Some(list) = imported.as_mut() else {
                    continue;
                };
                // A block the app does not know (the knowledge base added it)
                // is not a transcript of this meeting: left to the file.
                match list.iter_mut().find(|t| t.source == source) {
                    Some(t) => t.lines = lines.iter().map(imported_line).collect(),
                    None => done = false,
                }
            }
            Import::Transcript(lines) => {
                let current = meeting.transcript.clone().unwrap_or_default();
                let sync = md_sync::sync_transcript(&current, &meeting.speaker_names, &lines);
                if sync.changed > 0 {
                    transcript = Some((sync.transcript, sync.names));
                    file_edited.extend(zone.clone());
                }
            }
        }
        if done {
            if let Some(zone) = zone {
                if let Some(now) = export_link::zone_text(&text, &zone) {
                    base.insert(zone.clone(), export_zones::fingerprint(&now));
                }
                report.imported.push(zone);
            }
        }
    }

    for (template, language) in dropped {
        // Removes the summary and its entry in the meeting's list.
        store.delete_summary(id, &template, &language)?;
    }
    if let Some(list) = externals {
        store.write_external_summaries(id, &list)?;
    }

    if let Some(list) = imported {
        store.write_imported_transcripts(id, &list)?;
    }

    // Reloaded: deleting a summary saved the meeting on its own.
    let mut updated = store
        .get(id)?
        .with_file_header(title, date, language, archived)
        .with_export_base(base);
    for summary in refs {
        updated = updated.with_summary(summary);
    }
    if let Some(tags) = tags {
        updated = updated.with_tags(tags);
    }
    if let Some((transcript, names)) = transcript {
        updated = updated
            .with_transcript(transcript)
            .with_speaker_names(names);
    }
    for zone in file_edited {
        updated = updated.with_file_edited(&zone, true);
    }
    store.save(&updated)?;
    Ok(report)
}

/// Refuses an action that would replace `zones` while one of them was last
/// written in the exported file (plan Q16), unless the user confirmed. The
/// file is read first, so a correction made just now counts.
pub fn guard_overwrite(
    store: &dyn MeetingStore,
    id: MeetingId,
    zones: &[String],
    confirmed: bool,
) -> Result<(), AppError> {
    if confirmed {
        return Ok(());
    }
    if let Err(err) = crate::auto_export::sync_from_file(store, id, false) {
        eprintln!("myna-app: reading the export failed: {err}");
    }
    guard_overwrite_with(store, id, zones, confirmed)
}

/// [`guard_overwrite`] without reading the file first (it was just read).
pub fn guard_overwrite_with(
    store: &dyn MeetingStore,
    id: MeetingId,
    zones: &[String],
    confirmed: bool,
) -> Result<(), AppError> {
    if confirmed {
        return Ok(());
    }
    let meeting = store.get(id)?;
    let edited: Vec<String> = zones
        .iter()
        .filter(|zone| meeting.file_edited.contains(*zone))
        .cloned()
        .collect();
    if edited.is_empty() {
        Ok(())
    } else {
        Err(AppError::EditedInFile(edited))
    }
}

/// Forgets that `zones` came from the file: the app replaced them.
pub fn clear_file_edited(store: &dyn MeetingStore, id: MeetingId, zones: &[String]) {
    let Ok(meeting) = store.get(id) else {
        return;
    };
    if !zones.iter().any(|z| meeting.file_edited.contains(z)) {
        return;
    }
    let cleared = zones
        .iter()
        .fold(meeting, |m, zone| m.with_file_edited(zone, false));
    if let Err(err) = store.save(&cleared) {
        eprintln!("myna-app: could not clear the edited-in-file marks: {err}");
    }
}
