//! What a summary reads (P8): the transcript sources of a meeting, each under
//! its own header, then the user's notes in a section of their own (Q13).
//! The result goes into the `{transcript}` slot: templates keep their four
//! placeholders. Pure text work: no model, no I/O.

use crate::domain::{ImportedLine, ImportedTranscript};

/// Header of the transcript made by the app from the audio.
pub const AUDIO_SOURCE: &str = "audio";

/// Template that compares the sources; offered with two or more of them.
pub const DIVERGENCES_TEMPLATE: &str = "divergences";

/// Header line of the notes section.
const NOTES_HEADER: &str = "=== User's notes (written by the user during or after the meeting; \
                            not a transcript) ===";

/// The text a summary reads and how many transcript sources it holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SummaryInput {
    pub text: String,
    pub sources: usize,
}

/// `mm:ss` (or `h:mm:ss`) of a line's offset.
fn clock(sec: u32) -> String {
    let (h, m, s) = (sec / 3600, (sec % 3600) / 60, sec % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m:02}:{s:02}")
    }
}

fn line_text(line: &ImportedLine) -> String {
    match line
        .speaker
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(speaker) => format!(
            "[{}] {speaker}: {}",
            clock(line.start_sec),
            line.text.trim()
        ),
        None => format!("[{}] {}", clock(line.start_sec), line.text.trim()),
    }
}

/// Text of one imported transcript, one line per cue.
pub fn imported_text(transcript: &ImportedTranscript) -> String {
    transcript
        .lines
        .iter()
        .map(line_text)
        .collect::<Vec<_>>()
        .join("\n")
}

/// Joins the sources and the notes. `audio` is the app's own transcript text
/// (`None` or blank: the meeting has none). A single source without notes is
/// returned bare, as before P8; two or more sources each get a
/// `=== Source: <id> ===` header. Notes are added last, under their own
/// header, whatever the number of sources.
pub fn compose(audio: Option<&str>, imports: &[ImportedTranscript], notes: &str) -> SummaryInput {
    let mut parts: Vec<(String, String)> = Vec::new();
    if let Some(text) = audio.map(str::trim).filter(|t| !t.is_empty()) {
        parts.push((AUDIO_SOURCE.to_string(), text.to_string()));
    }
    for transcript in imports {
        let text = imported_text(transcript);
        if !text.trim().is_empty() {
            parts.push((transcript.source.clone(), text));
        }
    }
    let sources = parts.len();
    let mut text = if sources == 1 {
        parts.remove(0).1
    } else {
        parts
            .iter()
            .map(|(id, body)| format!("=== Source: {id} ===\n{body}"))
            .collect::<Vec<_>>()
            .join("\n\n")
    };
    let notes = notes.trim();
    if !notes.is_empty() {
        if !text.is_empty() {
            text.push_str("\n\n");
        }
        text.push_str(NOTES_HEADER);
        text.push('\n');
        text.push_str(notes);
    }
    SummaryInput { text, sources }
}

/// Length of the meeting for the prompt: the recorded duration, or the offset
/// of the last imported line when that is longer (an import has no recording:
/// its duration is 0).
pub fn effective_duration_sec(recorded: f32, imports: &[ImportedTranscript]) -> f32 {
    let last = imports
        .iter()
        .flat_map(|t| t.lines.iter())
        .map(|l| l.start_sec)
        .max()
        .unwrap_or(0);
    recorded.max(last as f32)
}

/// True when `names` ask for the comparison of sources.
pub fn wants_divergences(names: &[String]) -> bool {
    names.iter().any(|n| n == DIVERGENCES_TEMPLATE)
}

/// Refusal of a divergences run that has fewer than two sources.
pub const NEEDS_TWO_SOURCES: &str =
    "divergences compare at least two transcript sources: import another transcript first";

/// Refusal of a divergences run that does not fit one local pass (Q10).
pub const NEEDS_SINGLE_PASS: &str = "divergences cannot be computed by the local engine on a \
    transcript this long: cutting it would separate the sources. Use the summary server or the \
    external request instead";

#[cfg(test)]
mod tests {
    use super::*;

    fn import(source: &str, speaker: Option<&str>, text: &str) -> ImportedTranscript {
        ImportedTranscript {
            source: source.to_string(),
            lines: vec![ImportedLine {
                start_sec: 65,
                speaker: speaker.map(str::to_string),
                text: text.to_string(),
            }],
        }
    }

    #[test]
    fn one_source_without_notes_stays_bare() {
        let input = compose(Some("Me: hello"), &[], "");
        assert_eq!(input.text, "Me: hello");
        assert_eq!(input.sources, 1);
    }

    #[test]
    fn two_sources_get_headers() {
        let input = compose(Some("Me: hi"), &[import("teams", Some("Ana"), "salut")], "");
        assert_eq!(
            input.text,
            "=== Source: audio ===\nMe: hi\n\n=== Source: teams ===\n[01:05] Ana: salut"
        );
        assert_eq!(input.sources, 2);
    }

    #[test]
    fn imports_alone_count_and_a_single_one_is_bare() {
        let input = compose(None, &[import("teams", None, "ok")], "");
        assert_eq!(input.text, "[01:05] ok");
        assert_eq!(input.sources, 1);
    }

    #[test]
    fn notes_get_their_own_section_last() {
        let input = compose(Some("Me: hi"), &[], "  call Bob \n");
        assert!(input.text.starts_with("Me: hi\n\n=== User's notes"));
        assert!(input.text.ends_with("not a transcript) ===\ncall Bob"));
        assert_eq!(input.sources, 1);
    }

    #[test]
    fn notes_alone_have_no_source() {
        let input = compose(None, &[], "x");
        assert_eq!(input.sources, 0);
        assert!(input.text.starts_with("=== User's notes"));
    }

    #[test]
    fn blank_sources_are_skipped() {
        let input = compose(
            Some("  "),
            &[ImportedTranscript {
                source: "t".into(),
                lines: vec![],
            }],
            "",
        );
        assert_eq!(input.sources, 0);
        assert_eq!(input.text, "");
    }

    #[test]
    fn hour_offsets_show_hours() {
        assert_eq!(clock(3725), "1:02:05");
    }

    #[test]
    fn an_import_without_recording_takes_its_last_timestamp_as_duration() {
        let imports = [import("teams", None, "ok")];
        assert_eq!(effective_duration_sec(0.0, &imports), 65.0);
        assert_eq!(effective_duration_sec(120.0, &imports), 120.0);
        assert_eq!(effective_duration_sec(0.0, &[]), 0.0);
    }

    #[test]
    fn divergences_detected_by_name() {
        assert!(wants_divergences(&[
            "key-points".into(),
            "divergences".into()
        ]));
        assert!(!wants_divergences(&["key-points".into()]));
    }
}
