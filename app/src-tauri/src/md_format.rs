//! Writer of the Markdown file format v2 (ADR 0025, `docs/markdown-format.md`).
//!
//! Pure: it renders a [`DocInput`] (already resolved by
//! `commands::export`: names, local times, summaries) to text. The reader is
//! [`crate::md_parse`]; the two are tested against each other.
//!
//! A file is a front matter, then one marked block per section, always in the
//! same order. Block titles are English; an empty block keeps its markers and
//! carries no title.

use crate::export_link;

/// Value of the `mynota_format` front matter key written by this module.
pub const FORMAT: u32 = 2;

/// Summary models that always get a block, in file order.
pub const CORE_SUMMARIES: [&str; 4] = ["meeting-notes", "action-items", "decisions", "key-points"];

/// One transcript line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub start_sec: u32,
    pub speaker: Option<String>,
    pub text: String,
}

/// A summary pasted by the user.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pasted {
    pub id: u32,
    pub label: String,
    pub markdown: String,
}

/// Everything the file says about a meeting.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DocInput {
    pub id: String,
    pub title: String,
    /// Local time, `YYYY-MM-DDThh:mm:ss`.
    pub date: String,
    /// `hh:mm:ss`, absent without audio.
    pub duration: Option<String>,
    /// Folders of the export tree the file sits in (calculated).
    pub category: Option<String>,
    pub series: Option<String>,
    /// Free tags, already normalized.
    pub tags: Vec<String>,
    pub language: Option<String>,
    pub speakers: Vec<String>,
    /// Transcripts present (`audio`, then imports).
    pub sources: Vec<String>,
    pub status: String,
    /// Generated summaries: model id, Markdown.
    pub summaries: Vec<(String, String)>,
    pub pasted: Vec<Pasted>,
    pub notes: String,
    /// Lines of the `audio` transcript; the block exists when `sources` has `audio`.
    pub transcript: Vec<Line>,
    /// Transcripts imported from other tools: source id, lines. One
    /// `transcript:<source>` block each, after the audio one.
    pub imports: Vec<(String, Vec<Line>)>,
}

/// `hh:mm:ss` for a number of seconds (fractions dropped, negatives as 0).
pub fn clock(seconds: f32) -> String {
    clock_secs(seconds.max(0.0) as u64)
}

pub(crate) fn clock_secs(total: u64) -> String {
    format!(
        "{:02}:{:02}:{:02}",
        total / 3600,
        (total % 3600) / 60,
        total % 60
    )
}

/// A YAML scalar for `value`: plain when that is unambiguous, otherwise a
/// double-quoted string (JSON escaping is valid YAML).
pub fn yaml_scalar(value: &str) -> String {
    let lower = value.to_ascii_lowercase();
    let plain = !value.is_empty()
        && value == value.trim()
        && !value
            .chars()
            .any(|c| c.is_control() || ":#[]{},&*!|>'\"%@`\\".contains(c))
        && !value.starts_with(['-', '?'])
        && !matches!(
            lower.as_str(),
            "true" | "false" | "null" | "yes" | "no" | "on" | "off" | "~"
        )
        && value.parse::<f64>().is_err();
    if plain {
        return value.to_string();
    }
    let mut out = String::from("\"");
    for c in value.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// English title of a summary block.
pub fn summary_title(template: &str) -> String {
    match template {
        "meeting-notes" => "Summary".to_string(),
        "action-items" => "Action items".to_string(),
        "decisions" => "Decisions".to_string(),
        "key-points" => "Key points".to_string(),
        "divergences" => "Divergences".to_string(),
        other => {
            let spaced = other.replace(['-', '_'], " ");
            let mut chars = spaced.chars();
            match chars.next() {
                Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
                None => String::new(),
            }
        }
    }
}

/// Text of a transcript line: `[hh:mm:ss] Name: text`. A line without a
/// speaker is `[hh:mm:ss] text`, or `[hh:mm:ss] ?: text` when its text could
/// be read as a name.
pub fn transcript_line(line: &Line) -> String {
    let text = line.text.split_whitespace().collect::<Vec<_>>().join(" ");
    let stamp = clock_secs(u64::from(line.start_sec));
    match &line.speaker {
        Some(name) => format!("[{stamp}] {name}: {text}"),
        None if crate::md_parse::looks_like_speaker(&text) => format!("[{stamp}] ?: {text}"),
        None => format!("[{stamp}] {text}"),
    }
}

fn titled(title: &str, content: &str) -> String {
    let content = content.trim_end();
    if content.is_empty() {
        String::new()
    } else {
        format!("## {title}\n\n{content}\n")
    }
}

fn front_list(out: &mut String, key: &str, items: &[String]) {
    if items.is_empty() {
        return;
    }
    out.push_str(&format!("{key}:\n"));
    for item in items {
        out.push_str(&format!("  - {}\n", yaml_scalar(item)));
    }
}

/// The front matter of `doc`, closing `---` included.
fn front_matter(doc: &DocInput) -> String {
    let mut out = String::from("---\n");
    out.push_str(&format!("title: {}\n", yaml_scalar(&doc.title)));
    out.push_str(&format!("date: {}\n", doc.date));
    if let Some(duration) = &doc.duration {
        out.push_str(&format!("duration: {duration}\n"));
    }
    if let Some(category) = &doc.category {
        out.push_str(&format!("category: {}\n", yaml_scalar(category)));
    }
    if let Some(series) = &doc.series {
        out.push_str(&format!("series: {}\n", yaml_scalar(series)));
    }
    front_list(&mut out, "tags", &doc.tags);
    // Always there, so two exports of two meetings have the same keys (A9):
    // `auto` is "no language chosen".
    out.push_str(&format!(
        "language: {}\n",
        doc.language.as_deref().unwrap_or("auto")
    ));
    front_list(&mut out, "speakers", &doc.speakers);
    front_list(&mut out, "sources", &doc.sources);
    out.push_str(&format!("status: {}\n", doc.status));
    out.push_str(&format!("{}: {}\n", export_link::ID_KEY, doc.id));
    out.push_str(&format!("mynota_format: {FORMAT}\n"));
    out.push_str("---\n");
    out
}

/// Renders the whole file.
pub fn render(doc: &DocInput) -> String {
    let mut blocks: Vec<(String, String)> = Vec::new();
    let summary_of = |template: &str| {
        doc.summaries
            .iter()
            .rev()
            .find(|(name, _)| name == template)
            .map_or("", |(_, markdown)| markdown.as_str())
    };
    for template in CORE_SUMMARIES {
        blocks.push((
            format!("summary:{template}"),
            titled(&summary_title(template), summary_of(template)),
        ));
    }
    let mut extra: Vec<&str> = Vec::new();
    for (template, _) in &doc.summaries {
        if !CORE_SUMMARIES.contains(&template.as_str()) && !extra.contains(&template.as_str()) {
            extra.push(template);
        }
    }
    for template in extra {
        blocks.push((
            format!("summary:{template}"),
            titled(&summary_title(template), summary_of(template)),
        ));
    }
    blocks.push(("notes".to_string(), titled("Notes", &doc.notes)));
    for pasted in &doc.pasted {
        blocks.push((
            format!("pasted:{}", pasted.id),
            titled(pasted.label.trim(), &pasted.markdown),
        ));
    }
    if doc.sources.iter().any(|s| s == "audio") {
        let lines: Vec<String> = doc.transcript.iter().map(transcript_line).collect();
        blocks.push((
            "transcript:audio".to_string(),
            titled("Transcript (audio)", &lines.join("\n")),
        ));
    }
    for (source, lines) in &doc.imports {
        let lines: Vec<String> = lines.iter().map(transcript_line).collect();
        blocks.push((
            format!("transcript:{source}"),
            titled(&format!("Transcript ({source})"), &lines.join("\n")),
        ));
    }

    let mut out = front_matter(doc);
    for (name, body) in &blocks {
        out.push('\n');
        out.push_str(&export_link::block(name, body));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> DocInput {
        DocInput {
            id: "0b8f".into(),
            title: "Point hebdo: équipe".into(),
            date: "2026-12-11T14:00:00".into(),
            duration: Some("00:52:10".into()),
            language: Some("fr".into()),
            speakers: vec!["Moi".into(), "Alice Martin".into()],
            sources: vec!["audio".into()],
            status: "summarized".into(),
            summaries: vec![("meeting-notes".into(), "Résumé.\n".into())],
            pasted: vec![Pasted {
                id: 2,
                label: "Copilot".into(),
                markdown: "- point".into(),
            }],
            notes: "[00:01:00] une note\n".into(),
            transcript: vec![Line {
                start_sec: 3,
                speaker: Some("Moi".into()),
                text: "Bonjour".into(),
            }],
            ..DocInput::default()
        }
    }

    #[test]
    fn the_location_and_the_tags_come_after_the_duration() {
        let text = render(&DocInput {
            category: Some("Equipe".into()),
            series: Some("Point hebdo".into()),
            tags: vec!["equipe".into(), "client-x".into()],
            ..sample()
        });
        assert!(
            text.contains(
                "duration: 00:52:10\ncategory: Equipe\nseries: Point hebdo\ntags:\n  - equipe\n  - client-x\nlanguage: fr\n"
            ),
            "{text}"
        );
    }

    #[test]
    fn the_language_key_is_always_written_auto_when_none_was_chosen() {
        let text = render(&DocInput {
            language: None,
            ..sample()
        });
        assert!(text.contains("\nlanguage: auto\n"), "{text}");
    }

    #[test]
    fn the_front_matter_uses_block_lists_and_the_format_marker() {
        let text = render(&sample());
        assert!(
            text.starts_with("---\ntitle: \"Point hebdo: équipe\"\n"),
            "{text}"
        );
        assert!(text.contains("speakers:\n  - Moi\n  - Alice Martin\nsources:\n  - audio\n"));
        assert!(text.contains("status: summarized\nmynota_id: 0b8f\nmynota_format: 2\n---\n"));
        assert!(
            !text.contains("category:") && !text.contains("series:") && !text.contains("tags:")
        );
    }

    #[test]
    fn blocks_come_in_the_documented_order_and_empty_ones_keep_their_markers() {
        let text = render(&sample());
        let order: Vec<&str> = text
            .lines()
            .filter_map(|l| l.strip_prefix("<!-- mynota:begin ")?.strip_suffix(" -->"))
            .collect();
        assert_eq!(
            order,
            [
                "summary:meeting-notes",
                "summary:action-items",
                "summary:decisions",
                "summary:key-points",
                "notes",
                "pasted:2",
                "transcript:audio"
            ]
        );
        assert!(text.contains(
            "<!-- mynota:begin summary:action-items -->\n<!-- mynota:end summary:action-items -->\n"
        ));
        assert!(text.contains("## Summary\n\nRésumé.\n"));
        assert!(text.contains("## Copilot\n\n- point\n"));
        assert!(text.contains("## Transcript (audio)\n\n[00:00:03] Moi: Bonjour\n"));
    }

    #[test]
    fn imported_transcripts_follow_the_audio_one() {
        let text = render(&DocInput {
            sources: vec!["audio".into(), "teams".into()],
            imports: vec![(
                "teams".into(),
                vec![Line {
                    start_sec: 3,
                    speaker: Some("Alice".into()),
                    text: "Bonjour".into(),
                }],
            )],
            ..sample()
        });
        assert!(text.contains("sources:\n  - audio\n  - teams\n"));
        let audio = text.find("transcript:audio").unwrap();
        let teams = text.find("transcript:teams").unwrap();
        assert!(audio < teams);
        assert!(text.contains("## Transcript (teams)\n"));
        assert!(text.contains("[00:00:03] Alice: Bonjour"));
    }

    #[test]
    fn a_meeting_without_audio_has_no_transcript_block_nor_duration() {
        let doc = DocInput {
            sources: vec![],
            duration: None,
            ..sample()
        };
        let text = render(&doc);
        assert!(!text.contains("transcript:audio") && !text.contains("duration:"));
    }

    #[test]
    fn a_custom_model_gets_a_block_after_the_core_ones() {
        let mut doc = sample();
        doc.summaries.push(("risk-review".into(), "R".into()));
        let text = render(&doc);
        let key = text.find("begin summary:key-points").unwrap();
        let custom = text.find("begin summary:risk-review").unwrap();
        let notes = text.find("begin notes").unwrap();
        assert!(key < custom && custom < notes);
        assert!(text.contains("## Risk review\n"));
    }

    #[test]
    fn yaml_scalars_are_quoted_only_when_needed() {
        assert_eq!(yaml_scalar("Alice"), "Alice");
        assert_eq!(yaml_scalar("a: b"), "\"a: b\"");
        assert_eq!(yaml_scalar("say \"x\"\n"), "\"say \\\"x\\\"\\n\"");
        assert_eq!(yaml_scalar("12"), "\"12\"");
    }
}
