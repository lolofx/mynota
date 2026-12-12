//! Reads the exported file back into the meeting (P3, ADR 0025, plan Q2).
//!
//! The file is the data: what the knowledge base wrote in a zone replaces
//! what the app had. This module is pure. It turns a parsed file and the list
//! of zones found changed (see [`crate::export_link::Merged::modified`]) into
//! [`Import`]s, and reconciles the transcript lines of the file with the
//! stored segments. `crate::md_import` applies the result to the store.

use std::collections::BTreeMap;

use myna_stt::{Speaker, SpeakerRole, Transcript, TranscriptSegment};

use crate::md_format::{summary_title, Line};
use crate::md_parse::{self, Block, Parsed};

/// What to take from the file into the meeting.
#[derive(Debug, Clone, PartialEq)]
pub enum Import {
    Title(String),
    /// Local time `YYYY-MM-DDThh:mm:ss`, checked for shape only.
    Date(String),
    /// `None` when the key was removed.
    Language(Option<String>),
    Archived(bool),
    Tags(Vec<String>),
    /// A generated summary written in the file; empty Markdown removes it.
    Summary {
        template: String,
        markdown: String,
    },
    Notes(String),
    /// A pasted summary; an empty label keeps the one the app has.
    Pasted {
        id: u32,
        label: String,
        markdown: String,
    },
    /// The lines of the `audio` transcript.
    Transcript(Vec<Line>),
    /// The lines of a transcript imported from another tool.
    Imported {
        source: String,
        lines: Vec<Line>,
    },
}

impl Import {
    /// The zone of the file this was read from (`None` for the tags, which
    /// are a key of the knowledge base, not a zone of the app).
    pub fn zone(&self) -> Option<String> {
        Some(match self {
            Import::Title(_) => "key:title".to_string(),
            Import::Date(_) => "key:date".to_string(),
            Import::Language(_) => "key:language".to_string(),
            Import::Archived(_) => "key:status".to_string(),
            Import::Summary { template, .. } => summary_zone(template),
            Import::Notes(_) => "block:notes".to_string(),
            Import::Pasted { id, .. } => format!("block:pasted:{id}"),
            Import::Transcript(_) => TRANSCRIPT_ZONE.to_string(),
            Import::Imported { source, .. } => format!("block:transcript:{source}"),
            Import::Tags(_) => return None,
        })
    }
}

/// Zone of the audio transcript, the one a re-transcribe or a speaker
/// detection replaces.
pub const TRANSCRIPT_ZONE: &str = "block:transcript:audio";

/// Zone of the generated summary of `template`.
pub fn summary_zone(template: &str) -> String {
    format!("block:summary:{template}")
}

/// The text of a block as the app stores it: the body, with a title that is
/// not the expected one put back (it was content, not our title).
fn content(block: &Block, expected_title: &str) -> String {
    match &block.title {
        Some(title) if title != expected_title => format!("## {title}\n\n{}", block.body),
        _ => block.body.clone(),
    }
}

/// Whether `value` looks like `YYYY-MM-DDThh:mm:ss`.
fn is_local_date(value: &str) -> bool {
    let b = value.as_bytes();
    b.len() == 19
        && b.iter().enumerate().all(|(i, c)| match i {
            4 | 7 => *c == b'-',
            10 => *c == b'T',
            13 | 16 => *c == b':',
            _ => c.is_ascii_digit(),
        })
}

/// What the file says that the app must take, for the zones that changed.
/// Tags come every time (they are a key of the knowledge base, not a zone of
/// the app). Nothing is read from a file in format 1.
pub fn imports(parsed: &Parsed, modified: &[String], only_notes: bool) -> Vec<Import> {
    if !md_parse::is_current(&parsed.front) {
        return Vec::new();
    }
    let mut out = Vec::new();
    for zone in modified {
        if let Some(key) = zone.strip_prefix("key:") {
            if only_notes {
                continue;
            }
            let value = parsed.front.scalar(key).map(str::trim);
            match (key, value) {
                ("title", Some(v)) if !v.is_empty() => out.push(Import::Title(v.to_string())),
                ("date", Some(v)) if is_local_date(v) => out.push(Import::Date(v.to_string())),
                ("language", v) => out.push(Import::Language(
                    v.filter(|v| !v.is_empty()).map(str::to_string),
                )),
                // Any other status is the knowledge base's own: left alone.
                ("status", Some("archived")) => out.push(Import::Archived(true)),
                ("status", Some("to-summarize" | "summarized")) => {
                    out.push(Import::Archived(false))
                }
                _ => {}
            }
        } else if let Some(id) = zone.strip_prefix("block:") {
            let Some(block) = parsed.block(id) else {
                continue;
            };
            if id == "notes" {
                out.push(Import::Notes(content(block, "Notes")));
            } else if only_notes {
            } else if let Some(template) = id.strip_prefix("summary:") {
                out.push(Import::Summary {
                    template: template.to_string(),
                    markdown: content(block, &summary_title(template)),
                });
            } else if let Some(n) = id.strip_prefix("pasted:").and_then(|n| n.parse().ok()) {
                out.push(Import::Pasted {
                    id: n,
                    label: block.title.clone().unwrap_or_default(),
                    markdown: block.body.clone(),
                });
            } else if id == "transcript:audio" {
                out.push(Import::Transcript(md_parse::parse_transcript(&block.body)));
            } else if let Some(source) = id.strip_prefix("transcript:") {
                out.push(Import::Imported {
                    source: source.to_string(),
                    lines: md_parse::parse_transcript(&block.body),
                });
            }
        }
    }
    if !only_notes && parsed.front.get("tags").is_some() {
        out.push(Import::Tags(parsed.front.list("tags")));
    }
    out
}

/// The name a speaker label is shown under: its display name, else the name
/// of its role (`Me`, `Others`, `Others 2`), `None` when unknown.
pub fn speaker_display_name(speaker: &Speaker, names: &BTreeMap<String, String>) -> Option<String> {
    if let Some(name) = names.get(speaker.as_str()) {
        return Some(name.clone());
    }
    match speaker.role() {
        SpeakerRole::Unknown => None,
        SpeakerRole::Me => Some("Me".to_string()),
        SpeakerRole::Others => Some(match speaker.sub_id() {
            Some(id) => format!("Others {id}"),
            None => "Others".to_string(),
        }),
    }
}

/// Transcript and speaker names after reading the file.
#[derive(Debug, Clone, PartialEq)]
pub struct TranscriptSync {
    pub transcript: Transcript,
    pub names: BTreeMap<String, String>,
    /// Segments whose text changed, were added or removed, or whose speaker
    /// changed: the audio-derived data of these lines is dropped.
    pub changed: usize,
}

fn collapse(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The label for `name`: a speaker already shown under it, a role name, or a
/// new `others:<n>` label (recorded in `names`). `None` is the unknown speaker.
fn resolve_speaker(
    name: Option<&str>,
    shown: &[(Speaker, Option<String>)],
    names: &mut BTreeMap<String, String>,
) -> Speaker {
    let Some(name) = name else {
        return Speaker::unknown();
    };
    if let Some((speaker, _)) = shown.iter().find(|(_, n)| n.as_deref() == Some(name)) {
        return speaker.clone();
    }
    if let Some((label, _)) = names.iter().find(|(_, n)| n.as_str() == name) {
        return Speaker::parse(label);
    }
    match name {
        "Me" => return Speaker::me(),
        "Others" => return Speaker::others(),
        _ => {}
    }
    if let Some(id) = name.strip_prefix("Others ") {
        let speaker = Speaker::others_id(&id.to_ascii_lowercase());
        if speaker.sub_id().is_some() {
            return speaker;
        }
    }
    let used = |n: u32| {
        let label = format!("others:{n}");
        names.contains_key(&label) || shown.iter().any(|(s, _)| s.as_str() == label)
    };
    let next = (1..).find(|n| !used(*n)).unwrap_or(1);
    let speaker = Speaker::others_id(&next.to_string());
    names.insert(speaker.as_str().to_string(), name.to_string());
    speaker
}

/// Reads the lines of the file into the stored transcript. A line is matched
/// to a stored segment by its timestamp (to the second), then by order among
/// segments sharing it. A matched line with another text updates the segment
/// (`edited`, `original_text` kept from the decoder); another speaker
/// reassigns it (a known name) or creates one; a stored segment without a
/// line is removed; a line without a segment is created.
pub fn sync_transcript(
    current: &Transcript,
    names: &BTreeMap<String, String>,
    lines: &[Line],
) -> TranscriptSync {
    // Same order as the export: by start, ties keep the stored order.
    let mut order: Vec<usize> = (0..current.segments.len()).collect();
    order.sort_by(|a, b| {
        current.segments[*a]
            .start_sec
            .partial_cmp(&current.segments[*b].start_sec)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let mut shown: Vec<(Speaker, Option<String>)> = Vec::new();
    for segment in &current.segments {
        if !shown.iter().any(|(s, _)| *s == segment.speaker) {
            shown.push((
                segment.speaker.clone(),
                speaker_display_name(&segment.speaker, names),
            ));
        }
    }
    let mut names = names.clone();
    let mut used = vec![false; current.segments.len()];
    let mut changed = 0;
    let mut segments: Vec<TranscriptSegment> = Vec::with_capacity(lines.len());

    for (index, line) in lines.iter().enumerate() {
        let matched = order.iter().copied().find(|i| {
            !used[*i] && current.segments[*i].start_sec.max(0.0) as u32 == line.start_sec
        });
        let name = line.speaker.as_deref();
        match matched {
            Some(i) => {
                used[i] = true;
                let mut segment = current.segments[i].clone();
                let shown_as = speaker_display_name(&segment.speaker, &names);
                let mut touched = false;
                if collapse(&segment.text) != line.text {
                    // Back to the decoder's own text: not an edit any more.
                    let original = segment
                        .original_text
                        .clone()
                        .unwrap_or_else(|| segment.text.clone());
                    if collapse(&original) == line.text {
                        segment.text = original;
                        segment.original_text = None;
                        segment.edited = false;
                    } else {
                        segment.original_text = Some(original);
                        segment.text = line.text.clone();
                        segment.edited = true;
                    }
                    segment.suspect_reasons.clear();
                    touched = true;
                }
                if shown_as.as_deref() != name {
                    segment.speaker = resolve_speaker(name, &shown, &mut names);
                    segment.speaker_pinned = true;
                    touched = true;
                }
                changed += usize::from(touched);
                segments.push(segment);
            }
            None => {
                let start = line.start_sec as f32;
                let end = lines
                    .get(index + 1)
                    .map(|next| next.start_sec as f32)
                    .filter(|end| *end > start)
                    .unwrap_or(start + 1.0);
                changed += 1;
                segments.push(TranscriptSegment {
                    start_sec: start,
                    end_sec: end,
                    text: line.text.clone(),
                    speaker: resolve_speaker(name, &shown, &mut names),
                    speaker_pinned: name.is_some(),
                    suspect_reasons: Vec::new(),
                    original_text: None,
                    edited: false,
                });
            }
        }
    }
    changed += used.iter().filter(|u| !**u).count();
    TranscriptSync {
        transcript: Transcript { segments },
        names,
        changed,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::md_format::{render, DocInput, Pasted};

    fn seg(start: f32, text: &str, speaker: Speaker) -> TranscriptSegment {
        TranscriptSegment {
            start_sec: start,
            end_sec: start + 2.5,
            text: text.to_string(),
            speaker,
            speaker_pinned: false,
            suspect_reasons: Vec::new(),
            original_text: None,
            edited: false,
        }
    }

    fn line(start: u32, speaker: Option<&str>, text: &str) -> Line {
        Line {
            start_sec: start,
            speaker: speaker.map(str::to_string),
            text: text.to_string(),
        }
    }

    fn stored() -> (Transcript, BTreeMap<String, String>) {
        let mut names = BTreeMap::new();
        names.insert("others:1".to_string(), "Alice".to_string());
        (
            Transcript {
                segments: vec![
                    seg(1.2, "Bonjour tout le monde", Speaker::me()),
                    seg(5.0, "Salut", Speaker::others_id("1")),
                    seg(9.0, "On commence", Speaker::me()),
                ],
            },
            names,
        )
    }

    fn lines_of(t: &Transcript, names: &BTreeMap<String, String>) -> Vec<Line> {
        t.segments
            .iter()
            .map(|s| Line {
                start_sec: s.start_sec as u32,
                speaker: speaker_display_name(&s.speaker, names),
                text: s.text.clone(),
            })
            .collect()
    }

    #[test]
    fn a_file_that_matches_changes_nothing() {
        let (t, names) = stored();
        let out = sync_transcript(&t, &names, &lines_of(&t, &names));
        assert_eq!(out.transcript, t);
        assert_eq!(out.changed, 0);
    }

    #[test]
    fn a_corrected_text_is_an_edit_that_keeps_the_decoder_text() {
        let (t, names) = stored();
        let mut lines = lines_of(&t, &names);
        lines[1].text = "Salut à tous".into();
        let out = sync_transcript(&t, &names, &lines);
        let s = &out.transcript.segments[1];
        assert_eq!(s.text, "Salut à tous");
        assert_eq!(s.original_text.as_deref(), Some("Salut"));
        assert!(s.edited);
        assert_eq!(out.changed, 1);

        // A second correction keeps the first original; putting it back clears the edit.
        let mut again = lines_of(&out.transcript, &out.names);
        again[1].text = "Salut encore".into();
        let twice = sync_transcript(&out.transcript, &out.names, &again);
        assert_eq!(
            twice.transcript.segments[1].original_text.as_deref(),
            Some("Salut")
        );
        let mut back = lines_of(&twice.transcript, &twice.names);
        back[1].text = "Salut".into();
        let undone = sync_transcript(&twice.transcript, &twice.names, &back);
        assert!(!undone.transcript.segments[1].edited);
        assert_eq!(undone.transcript.segments[1].original_text, None);
    }

    #[test]
    fn the_file_wraps_and_collapses_whitespace_without_counting_as_an_edit() {
        let t = Transcript {
            segments: vec![seg(1.0, "deux  lignes\nici", Speaker::me())],
        };
        let out = sync_transcript(
            &t,
            &BTreeMap::new(),
            &[line(1, Some("Me"), "deux lignes ici")],
        );
        assert_eq!(out.changed, 0);
        assert_eq!(out.transcript.segments[0].text, "deux  lignes\nici");
    }

    #[test]
    fn a_known_name_reassigns_the_segment_and_pins_it() {
        let (t, names) = stored();
        let mut lines = lines_of(&t, &names);
        lines[0].speaker = Some("Alice".into());
        let out = sync_transcript(&t, &names, &lines);
        let s = &out.transcript.segments[0];
        assert_eq!(s.speaker, Speaker::others_id("1"));
        assert!(s.speaker_pinned);
        assert_eq!(out.names, names);
    }

    #[test]
    fn an_unknown_name_creates_a_speaker_with_that_display_name() {
        let (t, names) = stored();
        let mut lines = lines_of(&t, &names);
        lines[1].speaker = Some("Bob".into());
        lines[2].speaker = Some("Bob".into());
        let out = sync_transcript(&t, &names, &lines);
        let a = &out.transcript.segments[1];
        let b = &out.transcript.segments[2];
        assert_eq!(a.speaker, b.speaker);
        assert_ne!(a.speaker, Speaker::others_id("1"));
        assert_eq!(
            out.names.get(a.speaker.as_str()).map(String::as_str),
            Some("Bob")
        );
        assert_eq!(out.changed, 2);
        // Round trip: exporting this gives the same names.
        assert_eq!(lines_of(&out.transcript, &out.names), lines);
    }

    #[test]
    fn a_question_mark_is_the_unknown_speaker() {
        let (t, names) = stored();
        let mut lines = lines_of(&t, &names);
        lines[0].speaker = None;
        let out = sync_transcript(&t, &names, &lines);
        assert_eq!(out.transcript.segments[0].speaker, Speaker::unknown());
    }

    #[test]
    fn a_deleted_line_removes_its_segment_and_an_added_line_creates_one() {
        let (t, names) = stored();
        let mut lines = lines_of(&t, &names);
        lines.remove(1);
        lines.insert(1, line(7, Some("Alice"), "Une ligne de plus"));
        lines.remove(0);
        let out = sync_transcript(&t, &names, &lines);
        let texts: Vec<_> = out
            .transcript
            .segments
            .iter()
            .map(|s| s.text.as_str())
            .collect();
        assert_eq!(texts, ["Une ligne de plus", "On commence"]);
        let added = &out.transcript.segments[0];
        assert_eq!(added.start_sec, 7.0);
        assert_eq!(added.end_sec, 9.0);
        assert_eq!(added.speaker, Speaker::others_id("1"));
        // two removed (1.2 and 5.0) + one added
        assert_eq!(out.changed, 3);
    }

    #[test]
    fn segments_sharing_a_second_are_matched_in_order() {
        let t = Transcript {
            segments: vec![
                seg(3.1, "micro", Speaker::me()),
                seg(3.6, "système", Speaker::others()),
            ],
        };
        let lines = [
            line(3, Some("Me"), "micro corrigé"),
            line(3, Some("Others"), "système"),
        ];
        let out = sync_transcript(&t, &BTreeMap::new(), &lines);
        assert_eq!(out.transcript.segments[0].text, "micro corrigé");
        assert_eq!(out.transcript.segments[1].text, "système");
        assert_eq!(out.changed, 1);
        // Same stamp, one line fewer: the later segment goes.
        let out = sync_transcript(&t, &BTreeMap::new(), &lines[..1]);
        assert_eq!(out.transcript.segments.len(), 1);
        assert_eq!(out.changed, 2);
    }

    #[test]
    fn an_edit_drops_the_audio_hints_of_the_line() {
        let mut t = Transcript {
            segments: vec![seg(1.0, "x x x x", Speaker::me())],
        };
        t.segments[0].suspect_reasons = vec![myna_stt::suspect::SuspectReason::RepetitionLoop];
        let out = sync_transcript(&t, &BTreeMap::new(), &[line(1, Some("Me"), "ok")]);
        assert!(out.transcript.segments[0].suspect_reasons.is_empty());
    }

    #[test]
    fn a_transcript_without_segments_is_built_from_the_lines() {
        let out = sync_transcript(
            &Transcript::default(),
            &BTreeMap::new(),
            &[line(0, Some("Zoé"), "Salut"), line(4, None, "Suite")],
        );
        assert_eq!(out.transcript.segments.len(), 2);
        assert_eq!(out.transcript.segments[0].end_sec, 4.0);
        assert_eq!(out.transcript.segments[1].speaker, Speaker::unknown());
        assert_eq!(out.names.values().collect::<Vec<_>>(), ["Zoé"]);
    }

    // --- imports ---

    fn doc() -> DocInput {
        DocInput {
            id: "1".into(),
            title: "Point".into(),
            date: "2026-12-11T14:00:00".into(),
            status: "to-summarize".into(),
            sources: vec!["audio".into()],
            summaries: vec![("meeting-notes".into(), "Résumé".into())],
            pasted: vec![Pasted {
                id: 2,
                label: "Copilot".into(),
                markdown: "- a".into(),
            }],
            notes: "[00:00:05] note".into(),
            transcript: vec![line(3, Some("Me"), "Bonjour")],
            ..DocInput::default()
        }
    }

    fn zones(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn modified_zones_become_imports() {
        let text = render(&doc())
            .replace("title: Point", "title: Nouveau")
            .replace("status: to-summarize", "status: archived")
            .replace("Résumé", "Résumé corrigé")
            .replace("[00:00:05] note", "ma note")
            .replace("- a", "- b")
            .replace("Bonjour", "Salut");
        let parsed = md_parse::parse(&text).expect("parse");
        let all = zones(&[
            "key:title",
            "key:status",
            "block:summary:meeting-notes",
            "block:notes",
            "block:pasted:2",
            "block:transcript:audio",
        ]);
        let got = imports(&parsed, &all, false);
        assert!(got.contains(&Import::Title("Nouveau".into())));
        assert!(got.contains(&Import::Archived(true)));
        assert!(got.contains(&Import::Summary {
            template: "meeting-notes".into(),
            markdown: "Résumé corrigé".into()
        }));
        assert!(got.contains(&Import::Notes("ma note".into())));
        assert!(got.contains(&Import::Pasted {
            id: 2,
            label: "Copilot".into(),
            markdown: "- b".into()
        }));
        assert!(got.contains(&Import::Transcript(vec![line(3, Some("Me"), "Salut")])));
    }

    #[test]
    fn a_modified_imported_transcript_is_read_by_source() {
        let text = render(&DocInput {
            sources: vec!["audio".into(), "teams".into()],
            imports: vec![("teams".into(), vec![line(4, Some("Alice"), "Oui")])],
            ..doc()
        })
        .replace("Oui", "Non");
        let parsed = md_parse::parse(&text).expect("parse");
        let got = imports(&parsed, &zones(&["block:transcript:teams"]), false);
        assert_eq!(
            got,
            vec![Import::Imported {
                source: "teams".into(),
                lines: vec![line(4, Some("Alice"), "Non")]
            }]
        );
        assert_eq!(got[0].zone().as_deref(), Some("block:transcript:teams"));
        assert!(!got.iter().any(|i| matches!(i, Import::Tags(_))));
    }

    #[test]
    fn a_zone_that_did_not_change_is_not_imported_and_tags_are_always_read() {
        let text = render(&doc()).replace("status:", "tags:\n  - x\n  - y\nstatus:");
        let parsed = md_parse::parse(&text).expect("parse");
        let got = imports(&parsed, &[], false);
        assert_eq!(got, vec![Import::Tags(vec!["x".into(), "y".into()])]);
    }

    #[test]
    fn while_recording_only_the_notes_come_in() {
        let text = render(&doc())
            .replace("title: Point", "title: Nouveau")
            .replace("[00:00:05] note", "ma note")
            .replace("Bonjour", "Salut")
            .replace("status:", "tags:\n  - x\nstatus:");
        let parsed = md_parse::parse(&text).expect("parse");
        let all = zones(&["key:title", "block:notes", "block:transcript:audio"]);
        assert_eq!(
            imports(&parsed, &all, true),
            vec![Import::Notes("ma note".into())]
        );
    }

    #[test]
    fn a_block_without_our_title_keeps_its_first_heading_as_content() {
        let text = render(&doc()).replace("## Notes\n\n[00:00:05] note", "## Plan\n\n- un\n- deux");
        let parsed = md_parse::parse(&text).expect("parse");
        let got = imports(&parsed, &zones(&["block:notes"]), false);
        assert_eq!(got, vec![Import::Notes("## Plan\n\n- un\n- deux".into())]);
    }

    #[test]
    fn a_removed_language_and_a_bad_date_are_handled() {
        let text = render(&DocInput {
            language: Some("fr".into()),
            ..doc()
        })
        .replace("language: fr\n", "")
        .replace("date: 2026-12-11T14:00:00", "date: demain");
        let parsed = md_parse::parse(&text).expect("parse");
        let got = imports(&parsed, &zones(&["key:language", "key:date"]), false);
        assert_eq!(got, vec![Import::Language(None)]);
    }

    #[test]
    fn a_status_of_the_kb_is_left_alone_and_a_known_one_sets_the_archive() {
        let text = render(&doc()).replace("status: to-summarize", "status: traité-par-kb");
        let parsed = md_parse::parse(&text).expect("parse");
        assert!(imports(&parsed, &zones(&["key:status"]), false).is_empty());
        let text = render(&doc()).replace("status: to-summarize", "status: summarized");
        let parsed = md_parse::parse(&text).expect("parse");
        assert_eq!(
            imports(&parsed, &zones(&["key:status"]), false),
            vec![Import::Archived(false)]
        );
    }

    #[test]
    fn an_import_names_its_zone() {
        assert_eq!(
            Import::Notes(String::new()).zone().as_deref(),
            Some("block:notes")
        );
        assert_eq!(
            Import::Summary {
                template: "decisions".into(),
                markdown: String::new()
            }
            .zone()
            .as_deref(),
            Some("block:summary:decisions")
        );
        assert_eq!(Import::Tags(vec![]).zone(), None);
    }

    #[test]
    fn a_format_1_file_is_not_read() {
        let text = "---\ntitle: T\nmynota_id: 1\n---\n\n<!-- mynota:begin notes -->\nx\n<!-- mynota:end notes -->\n";
        let parsed = md_parse::parse(text).expect("parse");
        assert!(imports(&parsed, &zones(&["key:title", "block:notes"]), false).is_empty());
    }
}
