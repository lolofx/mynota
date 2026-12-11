//! The zones of an exported file and their fingerprints (bug 8).
//!
//! A *zone* is a part of the file the app writes: a marked block (`transcript`,
//! `summary`, `notes`) or a front matter key (`title`, `status`, ...). For each
//! zone the app remembers the fingerprint of what it wrote last
//! ([`ExportBase`]). A zone whose current text no longer matches that
//! fingerprint was edited elsewhere (the knowledge base): it is never rewritten.
//!
//! Front matter is read by *groups*, not line by line: a top-level key and the
//! indented or `- ` lines that belong to it. The YAML is never re-serialized.

use std::collections::BTreeMap;

/// Zone name -> fingerprint of the text the app wrote there last. Stored in
/// `meeting.json`; empty for files exported before fingerprints existed.
pub type ExportBase = BTreeMap<String, String>;

/// Front matter keys the app writes and may rewrite.
pub const OWNED_KEYS: [&str; 12] = [
    "title",
    "date",
    "duration",
    "category",
    "series",
    "tags",
    "language",
    "speakers",
    "sources",
    "status",
    "mynota_id",
    "mynota_format",
];

/// Owned keys the app computes itself (P3): an edit in the file is ignored and
/// the computed value written back. The other owned keys are read from the
/// file when it changes (`title`, `date`, `language`, `status`, `tags`).
pub const CALCULATED_KEYS: [&str; 5] = ["duration", "category", "series", "speakers", "sources"];

/// Whether `zone` is the zone of a [`CALCULATED_KEYS`] key.
pub fn is_calculated(zone: &str) -> bool {
    zone.strip_prefix("key:")
        .is_some_and(|key| CALCULATED_KEYS.contains(&key))
}

/// Whether `zone` is the zone of `category` or `series`.
pub fn is_location(zone: &str) -> bool {
    matches!(zone, "key:category" | "key:series")
}

/// Zone name of a marked block.
pub fn block_zone(name: &str) -> String {
    format!("block:{name}")
}

/// Zone name of a front matter key.
pub fn key_zone(key: &str) -> String {
    format!("key:{key}")
}

/// FNV-1a 64-bit fingerprint, 16 hex digits. Stable across builds (unlike the
/// standard hasher), line endings and a trailing blank space do not count.
pub fn fingerprint(text: &str) -> String {
    let normalized = text.replace("\r\n", "\n");
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in normalized.trim_matches('\n').trim_end().bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{hash:016x}")
}

/// A top-level front matter key with its continuation lines, or lines that
/// belong to no key (comments, blank lines), kept verbatim.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    pub key: Option<String>,
    pub lines: Vec<String>,
}

impl Group {
    /// The group's text, as compared and fingerprinted.
    pub fn text(&self) -> String {
        self.lines.join("\n")
    }
}

fn key_of(line: &str) -> Option<String> {
    if line.starts_with([' ', '\t', '#']) || line.starts_with("- ") || line == "-" {
        return None;
    }
    let (key, _) = line.split_once(':')?;
    let key = key.trim();
    (!key.is_empty()).then(|| key.to_string())
}

fn continues(line: &str) -> bool {
    line.starts_with([' ', '\t']) || line.starts_with("- ") || line == "-"
}

/// Splits front matter lines into groups.
pub fn parse_groups(lines: &[&str]) -> Vec<Group> {
    let mut groups: Vec<Group> = Vec::new();
    for line in lines {
        if let Some(key) = key_of(line) {
            groups.push(Group {
                key: Some(key),
                lines: vec![(*line).to_string()],
            });
            continue;
        }
        match groups.last_mut() {
            Some(last) if last.key.is_some() && continues(line) => {
                last.lines.push((*line).to_string());
            }
            _ => groups.push(Group {
                key: None,
                lines: vec![(*line).to_string()],
            }),
        }
    }
    groups
}

/// What to do with one zone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    /// The file already holds the new text.
    UpToDate,
    /// The file holds what the app wrote last (or nothing): write the new text.
    Write,
    /// The file holds something else: leave it.
    Modified,
}

/// Compares the text in the file (`current`) with the freshly rendered one
/// (`new`), given the fingerprint of what the app wrote last.
///
/// Without a fingerprint (file exported before they existed), a zone equal to
/// the render is up to date, an empty one is filled, and any other present
/// zone counts as modified.
pub fn decide(current: Option<&str>, new: Option<&str>, last_written: Option<&str>) -> Decision {
    let same = |a: &str, b: &str| fingerprint(a) == fingerprint(b);
    match (current, new) {
        (None, None) => Decision::UpToDate,
        (Some(c), Some(n)) if same(c, n) => Decision::UpToDate,
        (None, Some(_)) if last_written.is_none() => Decision::Write,
        // An empty block has nothing to lose.
        (Some(c), Some(_)) if last_written.is_none() && c.trim().is_empty() => Decision::Write,
        (Some(c), _) if last_written.is_some_and(|h| fingerprint(c) == h) => Decision::Write,
        _ => Decision::Modified,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_keep_a_key_with_its_indented_and_dash_lines() {
        let lines = [
            "title: T",
            "tags:",
            "  - a",
            "  - b",
            "speakers:",
            "- Alice",
            "# a comment",
            "",
            "status: x",
        ];
        let groups = parse_groups(&lines);
        let keys: Vec<_> = groups.iter().map(|g| g.key.as_deref()).collect();
        assert_eq!(
            keys,
            vec![
                Some("title"),
                Some("tags"),
                Some("speakers"),
                None,
                None,
                Some("status")
            ]
        );
        assert_eq!(groups[1].text(), "tags:\n  - a\n  - b");
        assert_eq!(groups[2].lines, vec!["speakers:", "- Alice"]);
    }

    #[test]
    fn fingerprint_ignores_line_endings_and_trailing_blanks_only() {
        assert_eq!(fingerprint("a\r\nb\n"), fingerprint("a\nb"));
        assert_eq!(fingerprint("\nx\n"), fingerprint("x"));
        assert_ne!(fingerprint("a"), fingerprint("b"));
        assert_eq!(fingerprint("").len(), 16);
    }

    #[test]
    fn decide_covers_each_case() {
        let h = fingerprint("old");
        assert_eq!(decide(Some("n"), Some("n"), None), Decision::UpToDate);
        assert_eq!(decide(Some("old"), Some("n"), Some(&h)), Decision::Write);
        assert_eq!(decide(Some("kb"), Some("n"), Some(&h)), Decision::Modified);
        assert_eq!(decide(Some("kb"), Some("n"), None), Decision::Modified);
        assert_eq!(decide(Some("old"), None, Some(&h)), Decision::Write);
        assert_eq!(decide(Some("kb"), None, None), Decision::Modified);
        assert_eq!(decide(None, Some("n"), None), Decision::Write);
        assert_eq!(decide(Some("\n"), Some("n"), None), Decision::Write);
        assert_eq!(decide(None, Some("n"), Some(&h)), Decision::Modified);
        assert_eq!(decide(None, None, Some(&h)), Decision::UpToDate);
    }
}
