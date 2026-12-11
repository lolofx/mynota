//! Classification of meetings by the export folder tree (P4, ADR 0025).
//!
//! Level 1 of the tree is the category, level 2 the series:
//! `<root>/<category>/<series>/<file>.md`. A meeting of a category alone sits
//! at `<root>/<category>/<file>.md`, an unclassified one at `<root>/<file>.md`.
//!
//! Pure: names, locations and tags. The file-system and store work is in
//! [`crate::tree_sync`].

use std::fs;
use std::path::Path;

/// Longest folder name, in characters.
pub const MAX_SEGMENT_CHARS: usize = 60;
/// Longest path under the export folder, root included, that is still safe
/// on Windows (260 characters minus a margin for temporary file names).
pub const MAX_PATH_CHARS: usize = 240;
/// Longest tag, in characters.
pub const MAX_TAG_CHARS: usize = 60;

const FORBIDDEN: &str = "<>:\"/\\|?*";
const RESERVED: [&str; 22] = [
    "con", "prn", "aux", "nul", "com1", "com2", "com3", "com4", "com5", "com6", "com7", "com8",
    "com9", "lpt1", "lpt2", "lpt3", "lpt4", "lpt5", "lpt6", "lpt7", "lpt8", "lpt9",
];

/// A folder name that is safe on Windows and in a path: forbidden characters
/// and control characters become a space, then trimmed, trailing dots removed,
/// capped. `None` when nothing usable is left or the name is reserved
/// (`CON`, `NUL`, `.`, `..`...).
pub fn sanitize_segment(raw: &str) -> Option<String> {
    let cleaned: String = raw
        .chars()
        .map(|c| {
            if c.is_control() || FORBIDDEN.contains(c) {
                ' '
            } else {
                c
            }
        })
        .collect();
    let collapsed = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    let capped: String = collapsed.chars().take(MAX_SEGMENT_CHARS).collect();
    let name = capped.trim().trim_end_matches('.').trim().to_string();
    if name.is_empty() || name.starts_with('.') {
        return None;
    }
    let stem = name.split('.').next().unwrap_or("").to_lowercase();
    if RESERVED.contains(&stem.as_str()) {
        return None;
    }
    Some(name)
}

/// Where a meeting sits in the tree.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Location {
    pub category: Option<String>,
    pub series: Option<String>,
}

impl Location {
    /// A location from names; a series without a category is dropped.
    pub fn new(category: Option<&str>, series: Option<&str>) -> Self {
        let category = category.and_then(sanitize_segment);
        let series = category.as_ref().and(series).and_then(sanitize_segment);
        Self { category, series }
    }

    /// The folder holding the file, relative to the export folder, `/`
    /// separated; empty at the root.
    pub fn dir(&self) -> String {
        match (&self.category, &self.series) {
            (Some(c), Some(s)) => format!("{c}/{s}"),
            (Some(c), None) => c.clone(),
            _ => String::new(),
        }
    }

    /// `dir/file_name`, or the bare name at the root.
    pub fn file(&self, file_name: &str) -> String {
        let dir = self.dir();
        if dir.is_empty() {
            file_name.to_string()
        } else {
            format!("{dir}/{file_name}")
        }
    }
}

/// The location of an exported file from its path relative to the export
/// folder (`/` separated). Anything deeper than category/series/file counts
/// as inside its series (the first two levels decide).
pub fn location_of(relative: &str) -> Location {
    let parts: Vec<&str> = relative.split('/').filter(|p| !p.is_empty()).collect();
    match parts.len() {
        0 | 1 => Location::default(),
        2 => Location {
            category: Some(parts[0].to_string()),
            series: None,
        },
        _ => Location {
            category: Some(parts[0].to_string()),
            series: Some(parts[1].to_string()),
        },
    }
}

/// The file name of a relative path.
pub fn file_name_of(relative: &str) -> &str {
    relative.rsplit('/').next().unwrap_or(relative)
}

/// Checks that `relative` under `root` stays within the Windows path limit.
pub fn check_length(root: &Path, relative: &str) -> Result<(), String> {
    let total = root.to_string_lossy().chars().count() + 1 + relative.chars().count();
    if total > MAX_PATH_CHARS {
        Err(format!(
            "path too long ({total} characters, {MAX_PATH_CHARS} at most): shorten a folder name or the export folder"
        ))
    } else {
        Ok(())
    }
}

/// `relative` with its folder prefix `old` replaced by `new` (both `/`
/// separated, possibly empty = root). `None` when `relative` is not under
/// `old`.
pub fn rebase(relative: &str, old: &str, new: &str) -> Option<String> {
    let rest = if old.is_empty() {
        relative
    } else {
        relative.strip_prefix(old)?.strip_prefix('/')?
    };
    Some(if new.is_empty() {
        rest.to_string()
    } else {
        format!("{new}/{rest}")
    })
}

/// A tag as Obsidian writes it: no leading `#`, lowercase, spaces become
/// dashes, characters that cannot be in a tag dropped. Letters (accents
/// included), digits, `_`, `-` and nested `/` are kept. A tag with no letter
/// (only digits) is refused, as Obsidian does.
pub fn normalize_tag(raw: &str) -> Option<String> {
    let mut out = String::new();
    let mut dash = false;
    for c in raw.trim().trim_start_matches('#').chars() {
        if c.is_alphanumeric() || c == '_' || c == '/' {
            if dash && !out.is_empty() && !out.ends_with('/') {
                out.push('-');
            }
            dash = false;
            out.extend(c.to_lowercase());
        } else if c == '-' || c.is_whitespace() {
            dash = true;
        }
    }
    let tag: String = out
        .trim_matches(|c| c == '/' || c == '-')
        .chars()
        .take(MAX_TAG_CHARS)
        .collect();
    let tag = tag.trim_end_matches(['/', '-']).to_string();
    (tag.chars().any(char::is_alphabetic)).then_some(tag)
}

/// Normalizes a list of tags, dropping the unusable and the duplicates (first
/// occurrence wins, order kept).
pub fn normalize_tags(raw: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for tag in raw.iter().filter_map(|t| normalize_tag(t)) {
        if !out.contains(&tag) {
            out.push(tag);
        }
    }
    out
}

/// Categories with their series, from the folders of `root`, sorted by name.
/// Hidden entries are skipped; only two levels are read.
pub fn scan_tree(root: &Path) -> Vec<(String, Vec<String>)> {
    let mut categories: Vec<(String, Vec<String>)> = dirs_of(root)
        .into_iter()
        .map(|name| {
            let series = dirs_of(&root.join(&name));
            (name, series)
        })
        .collect();
    categories.sort_by_key(|(name, _)| name.to_lowercase());
    categories
}

fn dirs_of(dir: &Path) -> Vec<String> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| !n.starts_with('.'))
        .collect();
    names.sort_by_key(|n| n.to_lowercase());
    names
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_segment_loses_what_windows_forbids() {
        assert_eq!(
            sanitize_segment("  Équipe / R&D:  "),
            Some("Équipe R&D".into())
        );
        assert_eq!(sanitize_segment("a<b>c"), Some("a b c".into()));
        assert_eq!(sanitize_segment("Point."), Some("Point".into()));
    }

    #[test]
    fn unusable_segments_are_refused() {
        for bad in [
            "", "   ", "..", ".", ".cache", "CON", "nul.txt", "???", "Com1",
        ] {
            assert_eq!(sanitize_segment(bad), None, "{bad}");
        }
        assert_eq!(sanitize_segment("Console"), Some("Console".into()));
    }

    #[test]
    fn a_segment_is_capped() {
        let long = "é".repeat(100);
        assert_eq!(
            sanitize_segment(&long).unwrap().chars().count(),
            MAX_SEGMENT_CHARS
        );
    }

    #[test]
    fn a_location_builds_its_folder() {
        let l = Location::new(Some("Equipe"), Some("Point hebdo"));
        assert_eq!(l.dir(), "Equipe/Point hebdo");
        assert_eq!(l.file("a.md"), "Equipe/Point hebdo/a.md");
        assert_eq!(
            Location::new(Some("Equipe"), None).file("a.md"),
            "Equipe/a.md"
        );
        assert_eq!(Location::new(None, None).file("a.md"), "a.md");
    }

    #[test]
    fn a_series_needs_a_category() {
        assert_eq!(Location::new(None, Some("Point")), Location::default());
        assert_eq!(
            Location::new(Some("CON"), Some("Point")),
            Location::default()
        );
    }

    #[test]
    fn the_location_comes_from_the_path() {
        assert_eq!(location_of("a.md"), Location::default());
        assert_eq!(
            location_of("Equipe/a.md"),
            Location::new(Some("Equipe"), None)
        );
        assert_eq!(
            location_of("Equipe/Point/a.md"),
            Location::new(Some("Equipe"), Some("Point"))
        );
        assert_eq!(
            location_of("Equipe/Point/archive/a.md"),
            Location::new(Some("Equipe"), Some("Point"))
        );
    }

    #[test]
    fn a_too_long_path_is_refused() {
        let root = Path::new("C:/kb");
        assert!(check_length(root, "a/b/c.md").is_ok());
        assert!(check_length(root, &"x".repeat(300)).is_err());
    }

    #[test]
    fn a_prefix_is_rebased() {
        assert_eq!(rebase("A/B/x.md", "A", "C"), Some("C/B/x.md".into()));
        assert_eq!(rebase("A/B/x.md", "A/B", ""), Some("x.md".into()));
        assert_eq!(rebase("x.md", "", "A"), Some("A/x.md".into()));
        assert_eq!(rebase("AB/x.md", "A", "C"), None);
    }

    #[test]
    fn tags_are_written_the_obsidian_way() {
        assert_eq!(normalize_tag("#Client X"), Some("client-x".into()));
        assert_eq!(normalize_tag("  Équipe  RH "), Some("équipe-rh".into()));
        assert_eq!(normalize_tag("projet/Alpha"), Some("projet/alpha".into()));
        assert_eq!(normalize_tag("a,b!"), Some("ab".into()));
        assert_eq!(normalize_tag("-x-"), Some("x".into()));
        assert_eq!(normalize_tag("2026"), None);
        assert_eq!(normalize_tag("#"), None);
        assert_eq!(normalize_tag("y1991"), Some("y1991".into()));
    }

    #[test]
    fn tags_are_deduplicated_in_order() {
        let raw: Vec<String> = ["B", "a", "#b", "", "A"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert_eq!(normalize_tags(&raw), vec!["b", "a"]);
    }

    #[test]
    fn the_tree_lists_two_levels_without_hidden_folders() {
        let dir = std::env::temp_dir().join(format!("classement-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("Equipe/Point/deep")).unwrap();
        fs::create_dir_all(dir.join("Client")).unwrap();
        fs::create_dir_all(dir.join(".obsidian")).unwrap();
        fs::write(dir.join("x.md"), "").unwrap();
        assert_eq!(
            scan_tree(&dir),
            vec![
                ("Client".to_string(), vec![]),
                ("Equipe".to_string(), vec!["Point".to_string()]),
            ]
        );
        let _ = fs::remove_dir_all(&dir);
    }
}
