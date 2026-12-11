//! Reader of the Markdown file format v2 (ADR 0025, `docs/markdown-format.md`).
//!
//! Pure and forgiving: the file may have been edited by hand or by the
//! knowledge base. It never fails on content, it only returns what it finds.
//! Not wired to the display yet (P3); tested against [`crate::md_format`].

use crate::md_format::{Line, FORMAT};

const BEGIN: &str = "<!-- mynota:begin ";
const END: &str = "<!-- mynota:end ";
const CLOSE: &str = " -->";

/// A front matter value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value {
    Scalar(String),
    List(Vec<String>),
}

/// The front matter, key by key, in file order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Front {
    pub entries: Vec<(String, Value)>,
}

impl Front {
    pub fn get(&self, key: &str) -> Option<&Value> {
        self.entries.iter().find(|(k, _)| k == key).map(|(_, v)| v)
    }

    /// A scalar value; a one-item list counts as its item.
    pub fn scalar(&self, key: &str) -> Option<&str> {
        match self.get(key)? {
            Value::Scalar(s) => Some(s),
            Value::List(items) if items.len() == 1 => Some(&items[0]),
            Value::List(_) => None,
        }
    }

    /// A list value; a scalar counts as a one-item list (empty = none).
    pub fn list(&self, key: &str) -> Vec<String> {
        match self.get(key) {
            Some(Value::List(items)) => items.clone(),
            Some(Value::Scalar(s)) if !s.is_empty() => vec![s.clone()],
            _ => Vec::new(),
        }
    }

    /// `mynota_format`, 1 when absent (files written before format 2).
    pub fn format(&self) -> u32 {
        self.scalar("mynota_format")
            .and_then(|v| v.parse().ok())
            .unwrap_or(1)
    }
}

/// A marked block: `<!-- mynota:begin id -->` … `<!-- mynota:end id -->`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
    pub id: String,
    /// The `## title` line that opens the content, when there is one.
    pub title: Option<String>,
    /// The content after the title, surrounding blank lines removed.
    pub body: String,
}

/// A parsed file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Parsed {
    pub front: Front,
    pub blocks: Vec<Block>,
    /// Text outside the blocks, after the front matter (the KB's own text).
    pub outside: String,
}

impl Parsed {
    pub fn block(&self, id: &str) -> Option<&Block> {
        self.blocks.iter().find(|b| b.id == id)
    }
}

/// A transcript line read back.
pub type TranscriptLine = Line;

fn unquote(raw: &str) -> String {
    let raw = raw.trim();
    if let Some(rest) = raw.strip_prefix('"') {
        let mut out = String::new();
        let mut chars = rest.chars();
        while let Some(c) = chars.next() {
            match c {
                '"' => break,
                '\\' => match chars.next() {
                    Some('n') => out.push('\n'),
                    Some('r') => out.push('\r'),
                    Some('t') => out.push('\t'),
                    Some('u') => {
                        let hex: String = chars.by_ref().take(4).collect();
                        if let Some(ch) =
                            u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32)
                        {
                            out.push(ch);
                        }
                    }
                    Some(other) => out.push(other),
                    None => break,
                },
                c => out.push(c),
            }
        }
        return out;
    }
    if let Some(rest) = raw.strip_prefix('\'') {
        let mut out = String::new();
        let mut chars = rest.chars().peekable();
        while let Some(c) = chars.next() {
            if c != '\'' {
                out.push(c);
            } else if chars.peek() == Some(&'\'') {
                chars.next();
                out.push('\'');
            } else {
                break;
            }
        }
        return out;
    }
    match raw.find(" #") {
        Some(at) => raw[..at].trim_end().to_string(),
        None => raw.to_string(),
    }
}

/// Splits `a, "b, c", d` on the commas that are not inside quotes.
fn split_inline(inner: &str) -> Vec<String> {
    let mut items = Vec::new();
    let mut current = String::new();
    let mut quote: Option<char> = None;
    let mut escaped = false;
    for c in inner.chars() {
        match quote {
            Some(q) => {
                current.push(c);
                if escaped {
                    escaped = false;
                } else if c == '\\' && q == '"' {
                    escaped = true;
                } else if c == q {
                    quote = None;
                }
            }
            None if c == '"' || c == '\'' => {
                quote = Some(c);
                current.push(c);
            }
            None if c == ',' => items.push(std::mem::take(&mut current)),
            None => current.push(c),
        }
    }
    items.push(current);
    items
        .iter()
        .map(|i| unquote(i))
        .filter(|i| !i.is_empty())
        .collect()
}

fn parse_front(lines: &[&str]) -> Front {
    let mut front = Front::default();
    let mut index = 0;
    while index < lines.len() {
        let line = lines[index];
        index += 1;
        if line.starts_with([' ', '\t', '#']) || line.trim().is_empty() {
            continue;
        }
        let Some((key, rest)) = line.split_once(':') else {
            continue;
        };
        let key = key.trim().to_string();
        let rest = rest.trim();
        if rest.is_empty() || rest.starts_with('#') {
            let mut items = Vec::new();
            while index < lines.len() {
                let next = lines[index].trim_start();
                let Some(item) = next
                    .strip_prefix("- ")
                    .or_else(|| next.strip_prefix('-').filter(|r| r.is_empty()))
                else {
                    break;
                };
                items.push(unquote(item));
                index += 1;
            }
            front.entries.push(if items.is_empty() {
                (key, Value::Scalar(String::new()))
            } else {
                (key, Value::List(items))
            });
        } else if let Some(inner) = rest.strip_prefix('[').and_then(|r| r.split(']').next()) {
            front.entries.push((key, Value::List(split_inline(inner))));
        } else {
            front.entries.push((key, Value::Scalar(unquote(rest))));
        }
    }
    front
}

fn marker<'a>(line: &'a str, prefix: &str) -> Option<&'a str> {
    let id = line
        .trim()
        .strip_prefix(prefix)?
        .strip_suffix(CLOSE)?
        .trim();
    (!id.is_empty()).then_some(id)
}

fn parse_block(id: &str, lines: &[&str]) -> Block {
    let mut lines = lines;
    while lines.first().is_some_and(|l| l.trim().is_empty()) {
        lines = &lines[1..];
    }
    let title = lines
        .first()
        .and_then(|l| l.strip_prefix("## "))
        .map(|t| t.trim().to_string());
    if title.is_some() {
        lines = &lines[1..];
    }
    while lines.first().is_some_and(|l| l.trim().is_empty()) {
        lines = &lines[1..];
    }
    while lines.last().is_some_and(|l| l.trim().is_empty()) {
        lines = &lines[..lines.len() - 1];
    }
    Block {
        id: id.to_string(),
        title,
        body: lines.join("\n"),
    }
}

/// Reads a document. `None` when it does not open with a closed front matter.
/// A block whose end marker is missing is ignored; its lines count as outside text.
pub fn parse(doc: &str) -> Option<Parsed> {
    let doc = doc
        .strip_prefix('\u{feff}')
        .unwrap_or(doc)
        .replace("\r\n", "\n");
    let mut lines = doc.split('\n');
    if lines.next()? != "---" {
        return None;
    }
    let mut front_lines = Vec::new();
    let mut closed = false;
    for line in lines.by_ref() {
        if line.trim_end() == "---" {
            closed = true;
            break;
        }
        front_lines.push(line);
    }
    if !closed {
        return None;
    }
    let body: Vec<&str> = lines.collect();
    let mut blocks = Vec::new();
    let mut outside: Vec<&str> = Vec::new();
    let mut index = 0;
    while index < body.len() {
        let Some(id) = marker(body[index], BEGIN) else {
            outside.push(body[index]);
            index += 1;
            continue;
        };
        let close = body[index + 1..]
            .iter()
            .position(|l| marker(l, END) == Some(id));
        match close {
            Some(offset) => {
                let end = index + 1 + offset;
                blocks.push(parse_block(id, &body[index + 1..end]));
                index = end + 1;
            }
            None => {
                outside.push(body[index]);
                index += 1;
            }
        }
    }
    Some(Parsed {
        front: parse_front(&front_lines),
        blocks,
        outside: outside.join("\n").trim().to_string(),
    })
}

/// `[hh:mm:ss]` at the start of `line`: the seconds and the rest of the line.
pub fn timestamp(line: &str) -> Option<(u32, &str)> {
    let rest = line.trim_start().strip_prefix('[')?;
    let (stamp, after) = rest.split_once(']')?;
    let mut parts = stamp.split(':');
    let h: u32 = parts.next()?.parse().ok()?;
    let m: u32 = parts.next()?.parse().ok()?;
    let s: u32 = parts.next()?.parse().ok()?;
    if parts.next().is_some() || m > 59 || s > 59 {
        return None;
    }
    Some((h * 3600 + m * 60 + s, after.trim_start()))
}

/// Whether `text` starts like `Name: …` and would be read as a speaker.
pub fn looks_like_speaker(text: &str) -> bool {
    text.split_once(": ")
        .is_some_and(|(name, _)| !name.is_empty() && name.chars().count() <= 60)
}

/// Reads the lines of a `transcript:<source>` block. A line without a
/// timestamp continues the previous line; blank lines and lines before the
/// first timestamp are dropped.
pub fn parse_transcript(body: &str) -> Vec<TranscriptLine> {
    let mut out: Vec<TranscriptLine> = Vec::new();
    for raw in body.lines() {
        if let Some((start_sec, rest)) = timestamp(raw) {
            let (speaker, text) = match rest.split_once(": ") {
                Some((name, text)) if looks_like_speaker(rest) => {
                    let name = name.trim();
                    ((name != "?").then(|| name.to_string()), text.trim())
                }
                _ => (None, rest.trim()),
            };
            out.push(Line {
                start_sec,
                speaker,
                text: text.to_string(),
            });
        } else if let Some(last) = out.last_mut() {
            let more = raw.trim();
            if !more.is_empty() {
                if !last.text.is_empty() {
                    last.text.push(' ');
                }
                last.text.push_str(more);
            }
        }
    }
    out
}

/// Whether the file declares format 2 or later.
pub fn is_current(front: &Front) -> bool {
    front.format() >= FORMAT
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::md_format::{render, DocInput, Pasted};

    fn doc() -> DocInput {
        DocInput {
            id: "0b8f".into(),
            title: "Revue: \"Q3\"".into(),
            date: "2026-12-11T14:00:00".into(),
            duration: Some("00:52:10".into()),
            language: Some("fr".into()),
            speakers: vec!["Moi".into(), "Alice Martin".into()],
            sources: vec!["audio".into()],
            status: "summarized".into(),
            summaries: vec![
                (
                    "meeting-notes".into(),
                    "Résumé\n\n## Sous-titre\n\ntexte\n".into(),
                ),
                ("decisions".into(), "- Go".into()),
            ],
            pasted: vec![Pasted {
                id: 1,
                label: "Copilot".into(),
                markdown: "Collé".into(),
            }],
            notes: "[00:01:00] une note\nlibre".into(),
            transcript: vec![
                Line {
                    start_sec: 3,
                    speaker: Some("Moi".into()),
                    text: "Bonjour à tous".into(),
                },
                Line {
                    start_sec: 4000,
                    speaker: Some("Alice Martin".into()),
                    text: "Oui: voilà".into(),
                },
                Line {
                    start_sec: 4010,
                    speaker: None,
                    text: "Sans nom".into(),
                },
                Line {
                    start_sec: 4020,
                    speaker: None,
                    text: "Note: ambigu".into(),
                },
            ],
            ..DocInput::default()
        }
    }

    #[test]
    fn writing_then_reading_gives_the_same_content() {
        let input = doc();
        let parsed = parse(&render(&input)).expect("parses");
        assert_eq!(parsed.front.scalar("title"), Some("Revue: \"Q3\""));
        assert_eq!(parsed.front.scalar("date"), Some("2026-12-11T14:00:00"));
        assert_eq!(parsed.front.scalar("duration"), Some("00:52:10"));
        assert_eq!(parsed.front.scalar("mynota_id"), Some("0b8f"));
        assert_eq!(parsed.front.format(), 2);
        assert_eq!(parsed.front.list("speakers"), input.speakers);
        assert_eq!(parsed.front.list("sources"), ["audio"]);
        assert_eq!(parsed.outside, "");

        let notes = parsed.block("summary:meeting-notes").expect("summary");
        assert_eq!(notes.title.as_deref(), Some("Summary"));
        assert_eq!(notes.body, "Résumé\n\n## Sous-titre\n\ntexte");
        assert_eq!(
            parsed.block("summary:action-items").expect("empty").body,
            ""
        );
        assert_eq!(parsed.block("summary:action-items").unwrap().title, None);
        assert_eq!(
            parsed.block("notes").unwrap().body,
            "[00:01:00] une note\nlibre"
        );
        let pasted = parsed.block("pasted:1").unwrap();
        assert_eq!(
            (pasted.title.as_deref(), pasted.body.as_str()),
            (Some("Copilot"), "Collé")
        );

        let transcript = parse_transcript(&parsed.block("transcript:audio").unwrap().body);
        assert_eq!(transcript, input.transcript);
    }

    #[test]
    fn a_transcript_edited_by_hand_is_read_as_the_new_content() {
        let body = "[00:00:03] Moi: Bonjour tout le monde\n\
                    [00:00:09] Alice Martin: Une phrase\nqui continue ici\n\
                    [00:00:20] Alice: nom corrigé\n\
                    [00:00:30] Bob: ligne ajoutée\n";
        let lines = parse_transcript(body);
        assert_eq!(lines.len(), 4);
        assert_eq!(lines[0].text, "Bonjour tout le monde");
        assert_eq!(lines[1].text, "Une phrase qui continue ici");
        assert_eq!(lines[2].speaker.as_deref(), Some("Alice"));
        assert_eq!(
            (lines[3].start_sec, lines[3].speaker.as_deref()),
            (30, Some("Bob"))
        );
    }

    #[test]
    fn a_deleted_line_is_a_deleted_segment_and_text_before_the_first_stamp_is_dropped() {
        let lines = parse_transcript("orphelin\n[00:00:01] A: un\n[00:00:05] A: trois\n");
        assert_eq!(
            lines.iter().map(|l| l.start_sec).collect::<Vec<_>>(),
            [1, 5]
        );
    }

    #[test]
    fn front_matter_reads_inline_lists_comments_and_quotes() {
        let text = "---\ntitle: 'It''s'\ntags: [a, \"b, c\", d]\nstatus: summarized # note\nspeakers:\n  - \"Jean: Éric\"\n  - Alice\nempty:\n---\n";
        let parsed = parse(text).expect("parses");
        assert_eq!(parsed.front.scalar("title"), Some("It's"));
        assert_eq!(parsed.front.list("tags"), ["a", "b, c", "d"]);
        assert_eq!(parsed.front.scalar("status"), Some("summarized"));
        assert_eq!(parsed.front.list("speakers"), ["Jean: Éric", "Alice"]);
        assert_eq!(parsed.front.format(), 1);
        assert!(parsed.front.list("empty").is_empty());
    }

    #[test]
    fn text_outside_the_blocks_is_reported_and_an_unclosed_block_is_not_a_block() {
        let text = "---\ntitle: x\n---\n\nIntro de la KB\n\n<!-- mynota:begin notes -->\n## Notes\n\nN\n<!-- mynota:end notes -->\n<!-- mynota:begin summary:x -->\nsans fin\n";
        let parsed = parse(text).expect("parses");
        assert_eq!(parsed.blocks.len(), 1);
        assert!(parsed.outside.starts_with("Intro de la KB"));
        assert!(parsed.outside.contains("sans fin"));
    }

    #[test]
    fn crlf_and_a_bom_are_tolerated_and_a_file_without_front_matter_is_none() {
        let text = "\u{feff}---\r\ntitle: x\r\n---\r\n<!-- mynota:begin notes -->\r\nN\r\n<!-- mynota:end notes -->\r\n";
        let parsed = parse(text).expect("parses");
        assert_eq!(parsed.block("notes").unwrap().body, "N");
        assert!(parse("pas de front matter\n").is_none());
    }
}
