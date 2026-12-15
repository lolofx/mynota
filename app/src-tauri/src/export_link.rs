//! The link between a meeting and its exported Markdown file (ADR 0022).
//!
//! Pure file logic with no dependency on the rest of the app, so it can be
//! tested alone. A meeting remembers the path of its file *relative to the
//! export folder*; the file carries the meeting id (`mynota_id`) in its front
//! matter, so a file moved inside the vault can be found again.
//!
//! The generated parts of the file sit between HTML comment markers
//! (`<!-- mynota:begin transcript -->` ... `<!-- mynota:end transcript -->`).
//! A re-export rewrites only those blocks and the front matter keys it owns;
//! whatever the user typed outside them is kept. A zone (block or key) that no
//! longer holds what the app wrote last is never rewritten (see
//! [`crate::export_zones`]), and an existing file is never replaced whole.

use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};

pub use crate::export_zones::ExportBase;
use crate::export_zones::{self, Decision, OWNED_KEYS};

/// Blocks of a format 1 file (before ADR 0025). The first two were required.
pub const V1_BLOCKS: [&str; 3] = ["transcript", "summary", "notes"];

/// Front matter key holding the meeting id.
pub const ID_KEY: &str = "mynota_id";

/// Deepest sub-folder level the scan looks into.
const MAX_SCAN_DEPTH: usize = 8;

/// Most Markdown files the scan opens, so a huge vault cannot stall start-up.
const MAX_SCAN_FILES: usize = 20_000;

/// How much of a file the scan reads: the front matter is at the top.
const HEAD_BYTES: u64 = 8 * 1024;

/// Why a linked export could not be written or adopted.
#[derive(Debug)]
pub enum LinkError {
    /// The file has no front matter or lacks a marker pair; overwriting it
    /// could destroy text the app did not write.
    MarkersMissing,
    /// The file belongs to another meeting.
    OtherMeeting,
    /// The path is not a Markdown file inside the export folder.
    BadPath(String),
    Io(io::Error),
}

impl std::fmt::Display for LinkError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::MarkersMissing => write!(
                f,
                "the exported file has no Mynota markers: relink it to another file or recreate the export"
            ),
            Self::OtherMeeting => write!(f, "this file belongs to another meeting"),
            Self::BadPath(reason) => write!(f, "{reason}"),
            Self::Io(err) => write!(f, "{err}"),
        }
    }
}

impl From<io::Error> for LinkError {
    fn from(err: io::Error) -> Self {
        Self::Io(err)
    }
}

/// Where a meeting's export stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkState {
    /// The linked file exists.
    Linked,
    /// A path is stored but the file is gone.
    Missing,
    /// Never exported.
    NotExported,
}

/// `<!-- mynota:begin name -->\nbody\n<!-- mynota:end name -->\n`.
pub fn block(name: &str, body: &str) -> String {
    let body = body.trim_end_matches('\n');
    if body.is_empty() {
        format!("{}\n{}\n", begin(name), end(name))
    } else {
        format!("{}\n{body}\n{}\n", begin(name), end(name))
    }
}

pub(crate) fn begin(name: &str) -> String {
    format!("<!-- mynota:begin {name} -->")
}

pub(crate) fn end(name: &str) -> String {
    format!("<!-- mynota:end {name} -->")
}

/// Byte range of the text between the markers of `name`, markers excluded.
pub(crate) fn block_range(doc: &str, name: &str) -> Option<(usize, usize)> {
    let open = begin(name);
    let close = end(name);
    let start = doc.find(&open)? + open.len();
    let stop = start + doc[start..].find(&close)?;
    Some((start, stop))
}

/// A UTF-8 byte order mark some editors put first.
pub(crate) const BOM: char = '\u{feff}';

/// Splits a document into its front matter lines and the rest. `None` when
/// the document does not open with a closed `---` front matter.
pub(crate) fn split_front_matter(doc: &str) -> Option<(Vec<&str>, &str)> {
    let rest = doc.strip_prefix(BOM).unwrap_or(doc).strip_prefix("---\n")?;
    let mut offset = 0;
    let mut lines = Vec::new();
    for line in rest.split_inclusive('\n') {
        offset += line.len();
        if line.trim_end() == "---" {
            return Some((lines, &rest[offset..]));
        }
        lines.push(line.trim_end_matches('\n'));
    }
    None
}

/// The value of `key` in the front matter, without surrounding quotes.
pub fn front_matter_value(doc: &str, key: &str) -> Option<String> {
    let doc = doc.replace("\r\n", "\n");
    let (lines, _) = split_front_matter(&doc)?;
    let prefix = format!("{key}:");
    lines.iter().find_map(|line| {
        let value = line.strip_prefix(&prefix)?.trim();
        Some(value.trim_matches(|c| c == '"' || c == '\'').to_string())
    })
}

/// Names of the marked blocks of `doc` (pairs of markers), in file order.
pub fn block_names(doc: &str) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for line in doc.lines() {
        let Some(name) = line
            .trim()
            .strip_prefix("<!-- mynota:begin ")
            .and_then(|rest| rest.strip_suffix(" -->"))
        else {
            continue;
        };
        let name = name.trim();
        if !name.is_empty() && !names.iter().any(|n| n == name) && block_range(doc, name).is_some()
        {
            names.push(name.to_string());
        }
    }
    names
}

/// Whether `doc` has a front matter and at least one marker pair.
pub fn has_markers(doc: &str) -> bool {
    let doc = doc.replace("\r\n", "\n");
    split_front_matter(&doc).is_some() && !block_names(&doc).is_empty()
}

/// `mynota_format` of a front matter, 1 when absent.
fn format_of(front: &[&str]) -> u32 {
    front
        .iter()
        .find_map(|line| line.strip_prefix("mynota_format:"))
        .and_then(|v| v.trim().parse().ok())
        .unwrap_or(1)
}

/// Result of [`merge`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Merged {
    /// The file as it should now be.
    pub text: String,
    /// Fingerprints of what the app wrote last, zone by zone.
    pub base: ExportBase,
    /// Zones that hold something the app did not write and were left alone.
    pub modified: Vec<String>,
    /// The file is in format 1 and was left as it is (ADR 0025, Q7): it has
    /// text outside the markers or a block edited elsewhere.
    pub legacy: bool,
}

/// Collects the decision for one zone: which text to put, the fingerprint to
/// remember, and the zones found modified.
struct Zones<'a> {
    base: &'a ExportBase,
    next: ExportBase,
    modified: Vec<String>,
}

impl Zones<'_> {
    /// `Some(text)` when `new` must replace `current` (`text` may be `None`
    /// to remove the zone); `None` when the file keeps what it has.
    fn resolve(
        &mut self,
        zone: String,
        current: Option<&str>,
        new: Option<&str>,
    ) -> Option<Option<String>> {
        let last = self.base.get(&zone).map(String::as_str);
        let decision = match export_zones::decide(current, new, last) {
            // The app computes these: an edit elsewhere is overwritten.
            // The location keys also go when the file left its folder.
            Decision::Modified
                if export_zones::is_calculated(&zone)
                    && (new.is_some() || export_zones::is_location(&zone)) =>
            {
                Decision::Write
            }
            other => other,
        };
        match decision {
            Decision::UpToDate => {
                self.remember(&zone, new);
                None
            }
            Decision::Write => {
                self.remember(&zone, new);
                Some(new.map(str::to_string))
            }
            Decision::Modified => {
                if let Some(last) = last {
                    self.next.insert(zone.clone(), last.to_string());
                }
                self.modified.push(zone);
                None
            }
        }
    }

    fn remember(&mut self, zone: &str, text: Option<&str>) {
        if let Some(text) = text {
            self.next
                .insert(zone.to_string(), export_zones::fingerprint(text));
        }
    }
}

/// The front matter lines of the merged file: each owned key follows the
/// decision of its zone, every other line is kept as it is.
fn merge_front(old_front: &[&str], new_front: &[&str], zones: &mut Zones) -> Vec<String> {
    let new_groups = export_zones::parse_groups(new_front);
    let new_of = |key: &str| new_groups.iter().find(|g| g.key.as_deref() == Some(key));
    let mut front: Vec<String> = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    for group in export_zones::parse_groups(old_front) {
        let owned = group
            .key
            .as_deref()
            .filter(|k| OWNED_KEYS.contains(k) && !seen.iter().any(|s| s == k));
        let Some(key) = owned else {
            front.extend(group.lines);
            continue;
        };
        seen.push(key.to_string());
        let fresh_text = new_of(key).map(export_zones::Group::text);
        let current = group.text();
        // The same tags in another notation (`[a, b]` against a block list,
        // other case) are the same: the file keeps its own text.
        if key == "tags"
            && fresh_text
                .as_deref()
                .is_some_and(|f| same_tags(&current, f))
        {
            zones.remember(&export_zones::key_zone(key), Some(&current));
            front.extend(group.lines);
            continue;
        }
        // Tags the app does not know (none in its cache, none written by it
        // before) are the knowledge base's: kept, not flagged as modified.
        if key == "tags"
            && fresh_text.is_none()
            && !zones.base.contains_key(&export_zones::key_zone(key))
        {
            front.extend(group.lines);
            continue;
        }
        match zones.resolve(
            export_zones::key_zone(key),
            Some(&current),
            fresh_text.as_deref(),
        ) {
            Some(Some(_)) => front.extend(new_of(key).map(|g| g.lines.clone()).unwrap_or_default()),
            Some(None) => {}
            None => front.extend(group.lines),
        }
    }
    for key in OWNED_KEYS {
        if seen.iter().any(|s| s == key) {
            continue;
        }
        let Some(group) = new_of(key) else {
            continue;
        };
        let text = group.text();
        if let Some(Some(_)) = zones.resolve(export_zones::key_zone(key), None, Some(&text)) {
            front.extend(group.lines.clone());
        }
    }
    front
}

/// The tags of a `tags:` front matter group, normalized.
fn tag_list(group: &str) -> Vec<String> {
    let doc = format!("---\n{group}\n---\n");
    let tags = crate::md_parse::parse(&doc)
        .map(|parsed| parsed.front.list("tags"))
        .unwrap_or_default();
    crate::classement::normalize_tags(&tags)
}

/// Whether two `tags:` groups hold the same tags, whatever the notation.
fn same_tags(a: &str, b: &str) -> bool {
    tag_list(a) == tag_list(b)
}

/// Puts a block that the file lacks at its rank: after the nearest block
/// before it, else before the nearest block after it, else at the end.
pub(crate) fn insert_block(body: &mut String, names: &[String], index: usize, inner: &str) {
    let name = &names[index];
    let whole = format!("{}{inner}{}", begin(name), end(name));
    for previous in names[..index].iter().rev() {
        if let Some((_, stop)) = block_range(body, previous) {
            body.insert_str(stop + end(previous).len(), &format!("\n\n{whole}"));
            return;
        }
    }
    for next in &names[index + 1..] {
        if let Some((start, _)) = block_range(body, next) {
            body.insert_str(start - begin(next).len(), &format!("{whole}\n\n"));
            return;
        }
    }
    if !body.ends_with('\n') {
        body.push('\n');
    }
    body.push('\n');
    body.push_str(&whole);
    body.push('\n');
}

pub(crate) fn assemble(bom: bool, crlf: bool, front: &[String], body: &str) -> String {
    let mut out = String::new();
    if bom {
        out.push(BOM);
    }
    out.push_str("---\n");
    for line in front {
        out.push_str(line);
        out.push('\n');
    }
    out.push_str("---\n");
    out.push_str(body);
    if crlf {
        out.replace('\n', "\r\n")
    } else {
        out
    }
}

/// Moves a format 1 file to format 2 when that loses nothing: no text outside
/// the markers and every block still as the app wrote it. The new body is the
/// fresh one; front matter keys of the KB are kept. Otherwise the file is
/// left as it is.
fn migrate(
    existing: &str,
    old_front: &[&str],
    old_body: &str,
    new_front: &[&str],
    new_body: &str,
    base: &ExportBase,
    (bom, crlf): (bool, bool),
) -> Merged {
    let untouched = || Merged {
        text: existing.to_string(),
        base: base.clone(),
        modified: Vec::new(),
        legacy: true,
    };
    let mut rest = old_body.to_string();
    for name in block_names(old_body) {
        let Some((start, stop)) = block_range(old_body, &name) else {
            return untouched();
        };
        let unchanged = V1_BLOCKS.contains(&name.as_str())
            && base
                .get(&export_zones::block_zone(&name))
                .map(String::as_str)
                == Some(export_zones::fingerprint(&old_body[start..stop]).as_str());
        if !unchanged {
            return untouched();
        }
        if let Some((s, e)) = block_range(&rest, &name) {
            rest.replace_range(s - begin(&name).len()..e + end(&name).len(), "");
        }
    }
    if !rest.trim().is_empty() {
        return untouched();
    }

    let mut zones = Zones {
        base,
        next: ExportBase::new(),
        modified: Vec::new(),
    };
    let front = merge_front(old_front, new_front, &mut zones);
    for name in block_names(new_body) {
        if let Some((start, stop)) = block_range(new_body, &name) {
            zones.remember(
                &export_zones::block_zone(&name),
                Some(&new_body[start..stop]),
            );
        }
    }
    Merged {
        text: assemble(bom, crlf, &front, new_body),
        base: zones.next,
        modified: zones.modified,
        legacy: false,
    }
}

/// Writes `fresh` into `existing`. Each zone is rewritten only when it still
/// holds what the app wrote last (`base`), or nothing; a zone changed
/// elsewhere is kept and reported in [`Merged::modified`]. Front matter is
/// merged by key groups, so lists and multi-line values stay whole; text
/// outside the zones is kept as is. A block the file lacks is added at its
/// rank. A format 1 file is moved to format 2 only when nothing is lost
/// (see [`migrate`]).
pub fn merge(existing: &str, fresh: &str, base: &ExportBase) -> Result<Merged, LinkError> {
    let crlf = existing.contains("\r\n");
    let bom = existing.starts_with(BOM);
    let old = existing.replace("\r\n", "\n");
    let new = fresh.replace("\r\n", "\n");

    let (old_front, old_body) = split_front_matter(&old).ok_or(LinkError::MarkersMissing)?;
    let (new_front, new_body) = split_front_matter(&new).ok_or(LinkError::MarkersMissing)?;
    if block_names(old_body).is_empty() {
        return Err(LinkError::MarkersMissing);
    }
    let fresh_v2 = format_of(&new_front) >= 2;
    if fresh_v2 && format_of(&old_front) < 2 {
        return Ok(migrate(
            existing,
            &old_front,
            old_body,
            &new_front,
            new_body,
            base,
            (bom, crlf),
        ));
    }
    // A format 1 render needs both of its first blocks in the file.
    if !fresh_v2 {
        for name in &V1_BLOCKS[..2] {
            if block_range(old_body, name).is_none() || block_range(new_body, name).is_none() {
                return Err(LinkError::MarkersMissing);
            }
        }
    }
    let mut zones = Zones {
        base,
        next: ExportBase::new(),
        modified: Vec::new(),
    };
    let front = merge_front(&old_front, &new_front, &mut zones);

    let names = block_names(new_body);
    let mut body = old_body.to_string();
    for (index, name) in names.iter().enumerate() {
        let Some((new_start, new_stop)) = block_range(new_body, name) else {
            continue;
        };
        let fresh_inner = &new_body[new_start..new_stop];
        let zone = export_zones::block_zone(name);
        match block_range(&body, name) {
            Some((start, stop)) => {
                let current = body[start..stop].to_string();
                if zones
                    .resolve(zone, Some(&current), Some(fresh_inner))
                    .is_some()
                {
                    body.replace_range(start..stop, fresh_inner);
                }
            }
            None => {
                if zones.resolve(zone, None, Some(fresh_inner)).is_some() {
                    insert_block(&mut body, &names, index, fresh_inner);
                }
            }
        }
    }

    Ok(Merged {
        text: assemble(bom, crlf, &front, &body),
        base: zones.next,
        modified: zones.modified,
        legacy: false,
    })
}

/// Current text of `zone` (`block:<name>` or `key:<key>`) in `doc`, `None`
/// when the file has no such zone.
pub fn zone_text(doc: &str, zone: &str) -> Option<String> {
    let doc = doc.replace("\r\n", "\n");
    let (front, body) = split_front_matter(&doc)?;
    if let Some(name) = zone.strip_prefix("block:") {
        let (start, stop) = block_range(body, name)?;
        return Some(body[start..stop].to_string());
    }
    let key = zone.strip_prefix("key:")?;
    export_zones::parse_groups(&front)
        .into_iter()
        .find(|g| g.key.as_deref() == Some(key))
        .map(|g| g.text())
}

/// Resolves a stored relative path under `folder`, refusing anything that
/// could leave it.
pub fn resolve(folder: &Path, relative: &str) -> Result<PathBuf, LinkError> {
    let path = Path::new(relative);
    let clean =
        !relative.is_empty() && path.components().all(|c| matches!(c, Component::Normal(_)));
    if !clean {
        return Err(LinkError::BadPath(format!(
            "invalid export path: {relative}"
        )));
    }
    Ok(folder.join(path))
}

/// `file` as a `/`-separated path relative to `folder`. The file must exist
/// and live under the folder.
pub fn relative_to(folder: &Path, file: &Path) -> Result<String, LinkError> {
    let folder = folder.canonicalize()?;
    let file = file.canonicalize()?;
    let inside = file
        .strip_prefix(&folder)
        .map_err(|_| LinkError::BadPath("the file is outside the export folder".to_string()))?;
    let parts: Vec<String> = inside
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect();
    Ok(parts.join("/"))
}

/// State of a stored link.
pub fn state(folder: &Path, relative: Option<&str>) -> LinkState {
    match relative {
        None => LinkState::NotExported,
        Some(rel) => match resolve(folder, rel) {
            Ok(path) if path.is_file() => LinkState::Linked,
            _ => LinkState::Missing,
        },
    }
}

pub(crate) fn is_markdown(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("md"))
}

fn read_head(path: &Path) -> io::Result<String> {
    use io::Read;
    let mut buf = Vec::new();
    fs::File::open(path)?
        .take(HEAD_BYTES)
        .read_to_end(&mut buf)?;
    Ok(String::from_utf8_lossy(&buf).into_owned())
}

/// Every Markdown file under `folder` whose front matter has a `mynota_id`,
/// as `(id, relative path)`. Hidden entries are skipped; depth and file count
/// are capped.
pub fn scan(folder: &Path) -> Vec<(String, String)> {
    scan_all(folder)
        .into_iter()
        .filter_map(|(id, relative)| id.map(|id| (id, relative)))
        .collect()
}

/// Relative paths of the Markdown files under `folder` that carry no
/// `mynota_id` (notes written outside Mynota).
pub fn scan_untagged(folder: &Path) -> Vec<String> {
    scan_all(folder)
        .into_iter()
        .filter_map(|(id, relative)| id.is_none().then_some(relative))
        .collect()
}

/// The adoption folder as a path relative to `export`, when it is a real
/// directory strictly inside the export folder; `None` otherwise (nothing is
/// adopted).
pub fn adoption_scope(export: &Path, adopt: Option<&str>) -> Option<String> {
    let adopt = adopt.map(str::trim).filter(|a| !a.is_empty())?;
    let export = export.canonicalize().ok()?;
    let adopt = Path::new(adopt).canonicalize().ok()?;
    if !adopt.is_dir() || adopt == export {
        return None;
    }
    let inside = adopt.strip_prefix(&export).ok()?;
    let parts: Vec<String> = inside
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect();
    (!parts.is_empty()).then(|| parts.join("/"))
}

/// Like [`scan_untagged`] but only under `sub`, a relative directory of
/// `folder` (the dedicated adoption folder). Paths stay relative to `folder`.
pub fn scan_untagged_under(folder: &Path, sub: &str) -> Vec<String> {
    let start = folder.join(sub);
    let mut found = Vec::new();
    let mut opened = 0;
    scan_dir(folder, &start, 0, &mut opened, &mut found);
    found
        .into_iter()
        .filter_map(|(id, relative)| id.is_none().then_some(relative))
        .collect()
}

fn scan_all(folder: &Path) -> Vec<(Option<String>, String)> {
    let mut found = Vec::new();
    let mut opened = 0;
    scan_dir(folder, folder, 0, &mut opened, &mut found);
    found
}

fn scan_dir(
    root: &Path,
    dir: &Path,
    depth: usize,
    opened: &mut usize,
    found: &mut Vec<(Option<String>, String)>,
) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<_> = entries.flatten().collect();
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        if *opened >= MAX_SCAN_FILES {
            return;
        }
        if entry.file_name().to_string_lossy().starts_with('.') {
            continue;
        }
        let path = entry.path();
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_dir() {
            if depth < MAX_SCAN_DEPTH {
                scan_dir(root, &path, depth + 1, opened, found);
            }
        } else if kind.is_file() && is_markdown(&path) {
            *opened += 1;
            let Ok(head) = read_head(&path) else {
                continue;
            };
            let id = front_matter_value(&head, ID_KEY).filter(|v| !v.is_empty());
            if let Ok(rel) = relative_to(root, &path) {
                found.push((id, rel));
            }
        }
    }
}

/// How many times a write starts over when the file changes under it.
const MAX_WRITE_TRIES: usize = 5;

/// Atomic write: a hidden temporary file, then a rename, so a tool watching
/// the folder never reads half a file.
fn write_atomic(path: &Path, contents: &str) -> io::Result<()> {
    let temporary = write_temporary(path, contents)?;
    fs::rename(&temporary, path).inspect_err(|_| {
        let _ = fs::remove_file(&temporary);
    })
}

fn write_temporary(path: &Path, contents: &str) -> io::Result<PathBuf> {
    let dir = path.parent().unwrap_or(Path::new("."));
    fs::create_dir_all(dir)?;
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let temporary = dir.join(format!(".{name}.tmp"));
    fs::write(&temporary, contents)?;
    Ok(temporary)
}

/// Replaces `path` by `contents` only if it still holds `expected`: the file is
/// read again just before the rename. `Ok(false)` means it changed meanwhile
/// and nothing was written.
pub(crate) fn write_if_unchanged(path: &Path, expected: &str, contents: &str) -> io::Result<bool> {
    let temporary = write_temporary(path, contents)?;
    if fs::read_to_string(path).ok().as_deref() != Some(expected) {
        let _ = fs::remove_file(&temporary);
        return Ok(false);
    }
    fs::rename(&temporary, path).inspect_err(|_| {
        let _ = fs::remove_file(&temporary);
    })?;
    Ok(true)
}

/// What a write did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportOutcome {
    /// Path of the file relative to the export folder.
    pub relative: String,
    /// Fingerprints of what the app wrote last in that file.
    pub base: ExportBase,
    /// Zones left alone because they were edited elsewhere.
    pub modified: Vec<String>,
    /// A format 1 file left as it is (see [`Merged::legacy`]).
    pub legacy: bool,
}

/// Every zone of a document the app just rendered, fingerprinted.
fn base_of(fresh: &str) -> ExportBase {
    let doc = fresh.replace("\r\n", "\n");
    let mut base = ExportBase::new();
    if let Some((front, _)) = split_front_matter(&doc) {
        for group in export_zones::parse_groups(&front) {
            if let Some(key) = group.key.as_deref().filter(|k| OWNED_KEYS.contains(k)) {
                base.insert(
                    export_zones::key_zone(key),
                    export_zones::fingerprint(&group.text()),
                );
            }
        }
    }
    for name in &block_names(&doc) {
        if let Some((start, stop)) = block_range(&doc, name) {
            base.insert(
                export_zones::block_zone(name),
                export_zones::fingerprint(&doc[start..stop]),
            );
        }
    }
    base
}

/// Merges `fresh` into the existing file `relative`. The file is read again
/// right before the rename and the merge starts over if it changed.
fn merge_into(
    folder: &Path,
    relative: &str,
    fresh: &str,
    base: &ExportBase,
) -> Result<ExportOutcome, LinkError> {
    let path = resolve(folder, relative)?;
    for _ in 0..MAX_WRITE_TRIES {
        let existing = fs::read_to_string(&path)?;
        let merged = merge(&existing, fresh, base)?;
        // Nothing to change: leave the file (and its date) alone.
        if merged.text == existing || write_if_unchanged(&path, &existing, &merged.text)? {
            return Ok(ExportOutcome {
                relative: relative.to_string(),
                base: merged.base,
                modified: merged.modified,
                legacy: merged.legacy,
            });
        }
    }
    Err(LinkError::Io(io::Error::other(
        "the exported file keeps changing: try again in a moment",
    )))
}

/// The file of meeting `id` inside `folder` (the knowledge base may have moved
/// or renamed it): one that still carries the markers first, else any file that
/// carries the id, so a note whose markers were lost is found, not duplicated.
pub fn find_owned(folder: &Path, id: &str) -> Option<String> {
    let candidates: Vec<String> = scan(folder)
        .into_iter()
        .filter(|(owner, _)| owner == id)
        .map(|(_, relative)| relative)
        .collect();
    pick_marked(folder, &candidates).or_else(|| candidates.into_iter().next())
}

/// The first of `candidates` (relative paths) whose file carries the markers.
pub fn pick_marked(folder: &Path, candidates: &[String]) -> Option<String> {
    candidates
        .iter()
        .find(|relative| {
            resolve(folder, relative)
                .ok()
                .and_then(|path| fs::read_to_string(path).ok())
                .is_some_and(|text| has_markers(&text))
        })
        .cloned()
}

/// Writes the export of meeting `id`, never replacing a whole existing file.
///
/// - A linked file that exists is merged zone by zone (see [`merge`]); without
///   markers the write is refused and the file is untouched.
/// - A linked file that is gone, or a meeting that was never linked, is looked
///   for by `mynota_id` in the folder (the knowledge base may have moved or
///   renamed it) and followed there; a file that lost its markers is found
///   too, and the write is refused (no duplicate).
/// - Otherwise a new file is created at `default_name`. A file already there
///   is merged only when it carries this meeting's id *and* the markers; any
///   other file is left alone and the export goes to a numbered name.
pub fn write_export(
    folder: &Path,
    linked: Option<&str>,
    id: &str,
    default_name: &str,
    fresh: &str,
    base: &ExportBase,
) -> Result<ExportOutcome, LinkError> {
    fs::create_dir_all(folder)?;

    if let Some(rel) = linked {
        if resolve(folder, rel)?.is_file() {
            return merge_into(folder, rel, fresh, base);
        }
    }
    // Moved, renamed, or never linked (another PC, a lost link): the id finds it.
    if let Some(owned) = find_owned(folder, id) {
        return merge_into(folder, &owned, fresh, base);
    }

    let (stem, ext) = match default_name.rsplit_once('.') {
        Some((stem, ext)) => (stem.to_string(), format!(".{ext}")),
        None => (default_name.to_string(), String::new()),
    };
    for n in 1..1000 {
        let name = if n == 1 {
            default_name.to_string()
        } else {
            format!("{stem}-{n}{ext}")
        };
        let path = folder.join(&name);
        if !path.exists() {
            write_atomic(&path, fresh)?;
            return Ok(ExportOutcome {
                relative: name,
                base: base_of(fresh),
                modified: Vec::new(),
                legacy: false,
            });
        }
        let existing = fs::read_to_string(&path).unwrap_or_default();
        let ours = front_matter_value(&existing, ID_KEY).as_deref() == Some(id);
        if ours {
            // With or without markers: never a second file for the same meeting.
            return merge_into(folder, &name, fresh, base);
        }
    }
    Err(LinkError::BadPath(
        "no free file name in the export folder".to_string(),
    ))
}

/// Whether `stem` starts like a name Mynota gave: `YYYY-MM-DD_hh-mm_`.
fn is_generated_stem(stem: &str) -> bool {
    let b = stem.as_bytes();
    b.len() > 17
        && b[..17].iter().enumerate().all(|(i, c)| match i {
            4 | 7 | 13 => *c == b'-',
            10 | 16 => *c == b'_',
            _ => c.is_ascii_digit(),
        })
}

/// Renames the file at `relative` to `wanted` (a bare file name), in the same
/// folder, when Mynota named it itself (`YYYY-MM-DD_hh-mm_title.md`): a
/// renamed meeting or a corrected date then shows in the name too. A file the
/// user or the knowledge base named differently is left alone, and a name
/// already taken gets a number. Returns the new relative path, `None` when
/// nothing moved.
pub fn follow_name(
    folder: &Path,
    relative: &str,
    wanted: &str,
) -> Result<Option<String>, LinkError> {
    let current = resolve(folder, relative)?;
    let Some(current_name) = current.file_name().and_then(|n| n.to_str()) else {
        return Ok(None);
    };
    let stem = current_name
        .rsplit_once('.')
        .map_or(current_name, |(s, _)| s);
    if current_name == wanted || !is_generated_stem(stem) || wanted.contains(['/', '\\']) {
        return Ok(None);
    }
    let (want_stem, ext) = match wanted.rsplit_once('.') {
        Some((stem, ext)) => (stem.to_string(), format!(".{ext}")),
        None => (wanted.to_string(), String::new()),
    };
    let dir = current.parent().unwrap_or(folder);
    for n in 1..100 {
        let name = if n == 1 {
            wanted.to_string()
        } else {
            format!("{want_stem}-{n}{ext}")
        };
        if name == current_name {
            return Ok(None);
        }
        let target = dir.join(&name);
        if target.exists() {
            continue;
        }
        fs::rename(&current, &target)?;
        let parent = Path::new(relative)
            .parent()
            .filter(|p| !p.as_os_str().is_empty());
        return Ok(Some(match parent {
            Some(p) => format!("{}/{name}", p.to_string_lossy().replace('\\', "/")),
            None => name,
        }));
    }
    Ok(None)
}

/// Checks that `file` can be adopted by meeting `id` and returns its path
/// relative to `folder`: a Markdown file inside the folder, with the marker
/// pairs, not owned by another meeting.
pub fn adopt(folder: &Path, file: &Path, id: &str) -> Result<String, LinkError> {
    if !is_markdown(file) || !file.is_file() {
        return Err(LinkError::BadPath("choose a Markdown file".to_string()));
    }
    let rel = relative_to(folder, file)?;
    let text = fs::read_to_string(file)?;
    if let Some(owner) = front_matter_value(&text, ID_KEY) {
        if owner != id {
            return Err(LinkError::OtherMeeting);
        }
    }
    if !has_markers(&text) {
        return Err(LinkError::MarkersMissing);
    }
    Ok(rel)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn doc(id: &str, title: &str, transcript: &str, summary: &str) -> String {
        format!(
            "---\ntitle: {title}\nstatus: to-summarize\n{ID_KEY}: {id}\n---\n\n{}\n{}",
            block("transcript", transcript),
            block("summary", summary)
        )
    }

    /// A re-export of a file the app itself wrote last.
    fn rewrite(existing: &str, fresh: &str) -> Result<String, LinkError> {
        merge(existing, fresh, &base_of(existing)).map(|m| m.text)
    }

    /// A re-export of a file with no fingerprint (exported before they existed).
    fn merge_text(existing: &str, fresh: &str) -> Result<String, LinkError> {
        merge(existing, fresh, &ExportBase::new()).map(|m| m.text)
    }

    fn export(
        folder: &Path,
        linked: Option<&str>,
        id: &str,
        name: &str,
        fresh: &str,
    ) -> Result<String, LinkError> {
        let base = linked
            .and_then(|rel| fs::read_to_string(folder.join(rel)).ok())
            .map(|text| base_of(&text))
            .unwrap_or_default();
        write_export(folder, linked, id, name, fresh, &base).map(|o| o.relative)
    }

    fn read(path: &Path) -> String {
        fs::read_to_string(path).expect("read")
    }

    #[test]
    fn block_wraps_the_body_and_an_empty_block_keeps_its_markers() {
        assert_eq!(
            block("summary", "x\n"),
            "<!-- mynota:begin summary -->\nx\n<!-- mynota:end summary -->\n"
        );
        assert_eq!(
            block("summary", ""),
            "<!-- mynota:begin summary -->\n<!-- mynota:end summary -->\n"
        );
    }

    #[test]
    fn front_matter_value_unquotes_and_ignores_the_body() {
        let text = "---\ntitle: \"A: b\"\nmynota_id: abc\n---\n\nmynota_id: other\n";
        assert_eq!(front_matter_value(text, "title").as_deref(), Some("A: b"));
        assert_eq!(front_matter_value(text, ID_KEY).as_deref(), Some("abc"));
        assert_eq!(front_matter_value("no front matter", ID_KEY), None);
    }

    #[test]
    fn merge_replaces_blocks_and_keeps_text_outside_them() {
        let old = format!(
            "{}\nMy remark before.\n",
            doc("1", "Old title", "[00:00:01] old", "")
        )
        .replace(
            "<!-- mynota:begin summary -->",
            "Between.\n\n<!-- mynota:begin summary -->",
        );
        let fresh = doc("1", "New title", "[00:00:01] new", "## Summary: x\n\nbody");

        let merged = rewrite(&old, &fresh).expect("merge");

        assert!(merged.contains("title: New title\n"), "{merged}");
        assert!(merged.contains("[00:00:01] new"), "{merged}");
        assert!(!merged.contains("[00:00:01] old"), "{merged}");
        assert!(merged.contains("## Summary: x"), "{merged}");
        assert!(merged.contains("Between.\n"), "{merged}");
        assert!(merged.ends_with("My remark before.\n"), "{merged}");
    }

    #[test]
    fn merge_keeps_front_matter_keys_it_does_not_own_and_drops_stale_speakers() {
        let old = "---\ntitle: T\nspeakers: [Me]\nproject: [work]\nmynota_id: 1\n---\n\n\
                   <!-- mynota:begin transcript -->\n<!-- mynota:end transcript -->\n\
                   <!-- mynota:begin summary -->\n<!-- mynota:end summary -->\n";
        let fresh = doc("1", "T", "", "");

        let merged = rewrite(old, &fresh).expect("merge");

        assert!(merged.contains("project: [work]\n"), "{merged}");
        assert!(!merged.contains("speakers:"), "{merged}");
        assert!(merged.contains("status: to-summarize\n"), "{merged}");
    }

    #[test]
    fn merge_adds_the_notes_block_to_a_file_that_predates_it_and_then_rewrites_it() {
        let old = doc("1", "T", "a", "");
        let with_notes = format!("{}\n{}", doc("1", "T", "b", ""), block("notes", "mine"));

        let first = rewrite(&old, &with_notes).expect("merge");
        assert!(
            first.contains("<!-- mynota:begin notes -->\nmine\n<!-- mynota:end notes -->"),
            "{first}"
        );

        let again = rewrite(
            &first,
            &format!("{}\n{}", doc("1", "T", "b", ""), block("notes", "changed")),
        )
        .expect("merge again");
        assert!(again.contains("changed"), "{again}");
        assert!(!again.contains("mine"), "{again}");
        assert_eq!(again.matches("mynota:begin notes").count(), 1);
    }

    #[test]
    fn merge_refuses_a_file_without_markers_or_front_matter() {
        let fresh = doc("1", "T", "a", "");
        assert!(matches!(
            rewrite("---\ntitle: T\n---\n\nhand written\n", &fresh),
            Err(LinkError::MarkersMissing)
        ));
        assert!(matches!(
            rewrite("just text", &fresh),
            Err(LinkError::MarkersMissing)
        ));
        let one_pair = "---\ntitle: T\n---\n\n<!-- mynota:begin transcript -->\n<!-- mynota:end transcript -->\n";
        assert!(matches!(
            rewrite(one_pair, &fresh),
            Err(LinkError::MarkersMissing)
        ));
    }

    #[test]
    fn merge_keeps_windows_line_endings() {
        let old = doc("1", "T", "old", "").replace('\n', "\r\n");
        let merged = rewrite(&old, &doc("1", "T", "new", "")).expect("merge");
        assert!(merged.contains("\r\n"));
        assert!(!merged.replace("\r\n", "").contains('\n'), "{merged:?}");
        assert!(merged.contains("new"));
    }

    #[test]
    fn resolve_refuses_paths_that_leave_the_folder() {
        let folder = Path::new("/vault");
        assert!(resolve(folder, "a/b.md").is_ok());
        assert!(resolve(folder, "../b.md").is_err());
        assert!(resolve(folder, "/etc/passwd").is_err());
        assert!(resolve(folder, "").is_err());
    }

    #[test]
    fn first_export_creates_the_default_file_and_a_renamed_title_keeps_one_file() {
        let dir = tempfile::tempdir().expect("tempdir");

        let first =
            export(dir.path(), None, "1", "d_old.md", &doc("1", "Old", "a", "")).expect("first");
        // The title changed, so the default name changed; the link wins.
        let second = export(
            dir.path(),
            Some(&first),
            "1",
            "d_new.md",
            &doc("1", "New", "b", ""),
        )
        .expect("second");

        assert_eq!(first, "d_old.md");
        assert_eq!(second, first);
        let files: Vec<_> = fs::read_dir(dir.path()).expect("dir").collect();
        assert_eq!(files.len(), 1);
        assert!(read(&dir.path().join("d_old.md")).contains("\nb\n"));
    }

    #[test]
    fn a_missing_linked_file_is_recreated_at_the_default_name() {
        let dir = tempfile::tempdir().expect("tempdir");
        assert_eq!(
            state(dir.path(), Some("gone.md")),
            LinkState::Missing,
            "a stored path with no file"
        );

        let rel = export(
            dir.path(),
            Some("gone.md"),
            "1",
            "d.md",
            &doc("1", "T", "a", ""),
        )
        .expect("recreate");

        assert_eq!(rel, "d.md");
        assert_eq!(state(dir.path(), Some(&rel)), LinkState::Linked);
        assert_eq!(state(dir.path(), None), LinkState::NotExported);
    }

    #[test]
    fn a_moved_file_is_found_again_by_the_scan() {
        let dir = tempfile::tempdir().expect("tempdir");
        let rel = export(dir.path(), None, "42", "d.md", &doc("42", "T", "a", "")).expect("export");
        fs::create_dir_all(dir.path().join("Projects/2026")).expect("mkdir");
        fs::rename(
            dir.path().join(&rel),
            dir.path().join("Projects/2026/moved.md"),
        )
        .expect("move");
        fs::write(dir.path().join("plain.md"), "no front matter").expect("plain");
        fs::create_dir_all(dir.path().join(".obsidian")).expect("hidden");
        fs::write(dir.path().join(".obsidian/x.md"), doc("99", "T", "", "")).expect("hidden file");

        let found = scan(dir.path());

        assert_eq!(
            found,
            vec![("42".to_string(), "Projects/2026/moved.md".to_string())]
        );
        assert_eq!(
            state(dir.path(), Some("Projects/2026/moved.md")),
            LinkState::Linked
        );
    }

    #[test]
    fn untagged_notes_are_scanned_only_under_the_adoption_folder() {
        let dir = tempfile::tempdir().expect("tempdir");
        for rel in ["README.md", "Equipe/a.md", "Inbox/b.md", "Inbox/sub/c.md"] {
            let path = dir.path().join(rel);
            fs::create_dir_all(path.parent().expect("parent")).expect("mkdir");
            fs::write(path, "plain note").expect("note");
        }
        fs::write(dir.path().join("Inbox/tagged.md"), doc("7", "T", "", "")).expect("tagged");
        fs::create_dir_all(dir.path().join("Inbox/.obsidian")).expect("hidden");
        fs::write(dir.path().join("Inbox/.obsidian/h.md"), "hidden").expect("hidden file");

        let mut found = scan_untagged_under(dir.path(), "Inbox");
        found.sort();

        assert_eq!(found, vec!["Inbox/b.md", "Inbox/sub/c.md"]);
        assert_eq!(scan_untagged(dir.path()).len(), 4);
    }

    #[test]
    fn the_adoption_scope_is_a_folder_strictly_inside_the_export_folder() {
        let dir = tempfile::tempdir().expect("tempdir");
        let export = dir.path().join("kb");
        fs::create_dir_all(export.join("Inbox/deep")).expect("mkdir");
        fs::create_dir_all(dir.path().join("elsewhere")).expect("mkdir");
        fs::write(export.join("file.md"), "x").expect("file");
        let adopt = |p: &Path| adoption_scope(&export, p.to_str());

        assert_eq!(adopt(&export.join("Inbox")), Some("Inbox".to_string()));
        assert_eq!(
            adopt(&export.join("Inbox/deep")),
            Some("Inbox/deep".to_string())
        );
        // The whole export folder, a missing folder, a file, a folder outside
        // it and a `..` escape adopt nothing.
        assert_eq!(adopt(&export), None);
        assert_eq!(adopt(&export.join("Nope")), None);
        assert_eq!(adopt(&export.join("file.md")), None);
        assert_eq!(adopt(&dir.path().join("elsewhere")), None);
        assert_eq!(adopt(&export.join("Inbox/../../elsewhere")), None);
        // Empty or unset: nothing (the default).
        assert_eq!(adoption_scope(&export, None), None);
        assert_eq!(adoption_scope(&export, Some("  ")), None);
    }

    #[test]
    fn text_added_outside_the_markers_survives_a_re_export() {
        let dir = tempfile::tempdir().expect("tempdir");
        let rel = export(dir.path(), None, "1", "d.md", &doc("1", "T", "a", "")).expect("export");
        let path = dir.path().join(&rel);
        let edited = format!("{}\nMy own paragraph.\n", read(&path));
        fs::write(&path, edited).expect("edit");

        export(dir.path(), Some(&rel), "1", "d.md", &doc("1", "T", "b", "")).expect("again");

        let text = read(&path);
        assert!(text.contains("My own paragraph."), "{text}");
        assert!(text.contains('b'), "{text}");
    }

    #[test]
    fn an_export_over_a_linked_file_without_markers_is_refused_and_untouched() {
        let dir = tempfile::tempdir().expect("tempdir");
        fs::write(
            dir.path().join("mine.md"),
            "---\ntitle: T\n---\n\nprecious\n",
        )
        .expect("seed");

        let result = export(
            dir.path(),
            Some("mine.md"),
            "1",
            "d.md",
            &doc("1", "T", "a", ""),
        );

        assert!(matches!(result, Err(LinkError::MarkersMissing)));
        assert_eq!(
            read(&dir.path().join("mine.md")),
            "---\ntitle: T\n---\n\nprecious\n"
        );
    }

    #[test]
    fn a_file_written_before_markers_or_by_another_meeting_is_left_alone() {
        let dir = tempfile::tempdir().expect("tempdir");
        // What the beta exports looked like: front matter, no id, no markers.
        let legacy = "---\ntitle: T\nstatus: summarized\n---\n\n[00:00:01] old\n";
        fs::write(dir.path().join("d.md"), legacy).expect("legacy");

        let rel = export(dir.path(), None, "1", "d.md", &doc("1", "T", "a", "")).expect("export");
        assert_eq!(rel, "d-2.md");
        assert_eq!(read(&dir.path().join("d.md")), legacy);

        // Another meeting's file with the same name stays untouched too.
        let other = export(dir.path(), None, "2", "d.md", &doc("2", "T", "z", "")).expect("other");
        assert_eq!(other, "d-3.md");
        assert!(read(&dir.path().join("d-2.md")).contains("mynota_id: 1"));
    }

    #[test]
    fn a_file_named_by_mynota_follows_the_title_and_the_date() {
        let dir = tempfile::tempdir().expect("tempdir");
        fs::create_dir_all(dir.path().join("cat/serie")).expect("mkdir");
        fs::write(
            dir.path()
                .join("cat/serie/2026-12-14_10-31_Meeting-14-Dec.md"),
            "x",
        )
        .expect("seed");

        let moved = follow_name(
            dir.path(),
            "cat/serie/2026-12-14_10-31_Meeting-14-Dec.md",
            "2026-12-11_09-45_Meeting-11-Dec.md",
        )
        .expect("follow");

        assert_eq!(
            moved.as_deref(),
            Some("cat/serie/2026-12-11_09-45_Meeting-11-Dec.md")
        );
        assert!(dir
            .path()
            .join("cat/serie/2026-12-11_09-45_Meeting-11-Dec.md")
            .is_file());
        assert!(!dir
            .path()
            .join("cat/serie/2026-12-14_10-31_Meeting-14-Dec.md")
            .exists());
    }

    #[test]
    fn a_file_named_by_someone_else_or_already_right_keeps_its_name() {
        let dir = tempfile::tempdir().expect("tempdir");
        fs::write(dir.path().join("compte-rendu.md"), "x").expect("seed");
        fs::write(dir.path().join("2026-12-11_09-45_Same.md"), "y").expect("seed");

        assert_eq!(
            follow_name(dir.path(), "compte-rendu.md", "2026-12-11_09-45_Other.md").expect("a"),
            None
        );
        assert_eq!(
            follow_name(
                dir.path(),
                "2026-12-11_09-45_Same.md",
                "2026-12-11_09-45_Same.md"
            )
            .expect("b"),
            None
        );
        assert!(dir.path().join("compte-rendu.md").is_file());
    }

    #[test]
    fn a_taken_name_gets_a_number_and_nothing_is_overwritten() {
        let dir = tempfile::tempdir().expect("tempdir");
        fs::write(dir.path().join("2026-12-14_10-31_A.md"), "mine").expect("seed");
        fs::write(dir.path().join("2026-12-11_09-45_B.md"), "other").expect("seed");

        let moved = follow_name(dir.path(), "2026-12-14_10-31_A.md", "2026-12-11_09-45_B.md")
            .expect("follow");

        assert_eq!(moved.as_deref(), Some("2026-12-11_09-45_B-2.md"));
        assert_eq!(read(&dir.path().join("2026-12-11_09-45_B.md")), "other");
        assert_eq!(read(&dir.path().join("2026-12-11_09-45_B-2.md")), "mine");
    }

    #[test]
    fn adopt_accepts_a_marked_file_and_refuses_the_others() {
        let dir = tempfile::tempdir().expect("tempdir");
        fs::create_dir_all(dir.path().join("sub")).expect("mkdir");
        let mine = dir.path().join("sub/mine.md");
        fs::write(&mine, doc("1", "T", "a", "")).expect("mine");
        let foreign = dir.path().join("foreign.md");
        fs::write(&foreign, doc("2", "T", "a", "")).expect("foreign");
        let bare = dir.path().join("bare.md");
        fs::write(&bare, "---\ntitle: T\n---\n\ntext\n").expect("bare");
        let outside = tempfile::tempdir().expect("outside");
        let stranger = outside.path().join("s.md");
        fs::write(&stranger, doc("1", "T", "a", "")).expect("stranger");

        assert_eq!(adopt(dir.path(), &mine, "1").expect("adopt"), "sub/mine.md");
        assert!(matches!(
            adopt(dir.path(), &foreign, "1"),
            Err(LinkError::OtherMeeting)
        ));
        assert!(matches!(
            adopt(dir.path(), &bare, "1"),
            Err(LinkError::MarkersMissing)
        ));
        assert!(matches!(
            adopt(dir.path(), &stranger, "1"),
            Err(LinkError::BadPath(_))
        ));
        assert!(matches!(
            adopt(dir.path(), &dir.path().join("none.txt"), "1"),
            Err(LinkError::BadPath(_))
        ));
    }

    // --- bug 8: what the app did not write is never overwritten ---

    fn kb_edited() -> String {
        "---\ntitle: Point\nstatus: traité-par-kb\ntags:\n  - client-x\nspeakers:\n  - Alice\nmynota_id: 1\n---\n\n\
         <!-- mynota:begin transcript -->\n[00:00:01] Me: Bonjour\n<!-- mynota:end transcript -->\n\
         <!-- mynota:begin summary -->\n## Résumé KB\nTexte de la KB\n<!-- mynota:end summary -->\n"
            .to_string()
    }

    #[test]
    fn a_summary_filled_by_the_kb_is_not_emptied_and_its_front_matter_lists_stay_whole() {
        let fresh = "---\ntitle: Point\nstatus: to-summarize\nmynota_id: 1\n---\n\n".to_string()
            + &block("transcript", "[00:00:01] Me: Bonjour")
            + &block("summary", "");

        let merged = merge_text(&kb_edited(), &fresh).expect("merge");

        assert!(merged.contains("## Résumé KB\nTexte de la KB"), "{merged}");
        assert!(merged.contains("status: traité-par-kb\n"), "{merged}");
        assert!(merged.contains("tags:\n  - client-x\n"), "{merged}");
        assert!(merged.contains("speakers:\n  - Alice\n"), "{merged}");
        assert!(!merged.contains("tags: ["), "{merged}");
    }

    #[test]
    fn a_file_with_our_id_but_no_markers_is_never_rewritten_nor_duplicated() {
        let dir = tempfile::tempdir().expect("tempdir");
        let kb =
            "---\ntitle: Point\nmynota_id: 1\n---\n# Note réécrite par la KB\nContenu précieux\n";
        fs::write(dir.path().join("d.md"), kb).expect("seed");

        let result = export(dir.path(), None, "1", "d.md", &doc("1", "Point", "a", ""));

        assert!(matches!(result, Err(LinkError::MarkersMissing)));
        assert_eq!(read(&dir.path().join("d.md")), kb);
        assert!(!dir.path().join("d-2.md").exists());
    }

    #[test]
    fn an_unlinked_meeting_finds_its_file_by_id_wherever_the_kb_put_it() {
        let dir = tempfile::tempdir().expect("tempdir");
        fs::create_dir_all(dir.path().join("series")).expect("mkdir");
        fs::write(
            dir.path().join("series/renamed-by-obsidian.md"),
            doc("1", "Old", "a", ""),
        )
        .expect("seed");

        let rel = export(dir.path(), None, "1", "d.md", &doc("1", "New", "b", "")).expect("export");

        assert_eq!(rel, "series/renamed-by-obsidian.md");
        assert!(!dir.path().join("d.md").exists());
    }

    #[test]
    fn a_renamed_file_that_lost_its_markers_is_found_and_left_alone() {
        let dir = tempfile::tempdir().expect("tempdir");
        let kb = "---\ntitle: T\nmynota_id: 1\n---\ncompte rendu\n";
        fs::write(dir.path().join("elsewhere.md"), kb).expect("seed");

        let result = export(
            dir.path(),
            Some("gone.md"),
            "1",
            "d.md",
            &doc("1", "T", "a", ""),
        );

        assert!(matches!(result, Err(LinkError::MarkersMissing)));
        assert_eq!(read(&dir.path().join("elsewhere.md")), kb);
        assert!(!dir.path().join("d.md").exists());
    }

    #[test]
    fn a_summary_filled_in_the_kb_survives_an_export_without_fingerprint() {
        let dir = tempfile::tempdir().expect("tempdir");
        let kb = doc("1", "T", "a", "Compte rendu versé hors mynota");
        fs::write(dir.path().join("n.md"), &kb).expect("seed");

        let rel = export(dir.path(), None, "1", "d.md", &doc("1", "T", "a", "")).expect("export");

        assert_eq!(rel, "n.md");
        assert!(read(&dir.path().join("n.md")).contains("Compte rendu versé hors mynota"));
        assert!(!dir.path().join("d-2.md").exists());
    }

    #[test]
    fn a_kb_note_with_the_same_name_is_never_rewritten() {
        let dir = tempfile::tempdir().expect("tempdir");
        let kb = "---\ntitle: Réunion créée par la KB\n---\nNotes manuscrites\n";
        fs::write(dir.path().join("d.md"), kb).expect("seed");

        let rel = export(dir.path(), None, "1", "d.md", &doc("1", "T", "a", "")).expect("export");

        assert_eq!(read(&dir.path().join("d.md")), kb);
        assert_eq!(rel, "d-2.md");
    }

    #[test]
    fn a_utf8_bom_is_tolerated_and_kept() {
        let with_bom = format!("\u{feff}{}", doc("1", "Old", "a", ""));
        assert!(has_markers(&with_bom));
        assert_eq!(front_matter_value(&with_bom, ID_KEY).as_deref(), Some("1"));

        let merged = rewrite(&with_bom, &doc("1", "New", "b", "")).expect("merge");

        assert!(merged.starts_with('\u{feff}'), "{merged:?}");
        assert!(merged.contains("title: New\n"), "{merged}");

        let dir = tempfile::tempdir().expect("tempdir");
        fs::write(dir.path().join("b.md"), &with_bom).expect("seed");
        assert_eq!(
            scan(dir.path()),
            vec![("1".to_string(), "b.md".to_string())]
        );
    }

    // --- fingerprints, moved files, optimistic lock ---

    fn fresh_with(status: &str, summary: &str, notes: &str) -> String {
        format!(
            "---\ntitle: Point\nstatus: {status}\n{ID_KEY}: 1\n---\n\n{}\n{}\n{}",
            block("transcript", "[00:00:01] Me: Bonjour"),
            block("summary", summary),
            block("notes", notes)
        )
    }

    #[test]
    fn a_zone_edited_in_the_kb_is_never_rewritten_but_the_others_follow() {
        let dir = tempfile::tempdir().expect("tempdir");
        let first = write_export(
            dir.path(),
            None,
            "1",
            "d.md",
            &fresh_with("to-summarize", "", ""),
            &ExportBase::new(),
        )
        .expect("first");
        let path = dir.path().join(&first.relative);
        let edited = read(&path)
            .replace("status: to-summarize", "status: traité-par-kb")
            .replace(
                "<!-- mynota:begin summary -->\n",
                "<!-- mynota:begin summary -->\nRésumé de la KB\n",
            );
        fs::write(&path, edited).expect("kb edit");

        let second = write_export(
            dir.path(),
            Some(&first.relative),
            "1",
            "d.md",
            &fresh_with("summarized", "## Summary: x", "## My notes\n\nune note"),
            &first.base,
        )
        .expect("second");

        let text = read(&path);
        assert!(text.contains("status: traité-par-kb\n"), "{text}");
        assert!(text.contains("Résumé de la KB"), "{text}");
        assert!(!text.contains("## Summary: x"), "{text}");
        assert!(text.contains("une note"), "{text}");
        assert_eq!(second.modified, vec!["key:status", "block:summary"]);

        // Still modified on the next pass, and fixed once the KB agrees again.
        let third = write_export(
            dir.path(),
            Some(&first.relative),
            "1",
            "d.md",
            &fresh_with("summarized", "## Summary: x", "## My notes\n\nune note"),
            &second.base,
        )
        .expect("third");
        assert_eq!(third.modified, vec!["key:status", "block:summary"]);
    }

    #[test]
    fn without_a_fingerprint_a_zone_equal_to_the_render_is_up_to_date_and_any_other_is_modified() {
        let old = fresh_with("to-summarize", "mine", "");
        let fresh = fresh_with("to-summarize", "", "## My notes\n\nnew");

        let merged = merge(&old, &fresh, &ExportBase::new()).expect("merge");

        assert_eq!(merged.modified, vec!["block:summary"]);
        assert!(merged.text.contains("mine"));
        assert!(merged.text.contains("new"), "an empty zone is still filled");
        assert_eq!(
            merged.base.get("key:title"),
            Some(&export_zones::fingerprint("title: Point"))
        );
        assert!(!merged.base.contains_key("block:summary"));
    }

    #[test]
    fn an_unchanged_export_does_not_touch_the_file() {
        let dir = tempfile::tempdir().expect("tempdir");
        let fresh = fresh_with("to-summarize", "", "");
        let first =
            write_export(dir.path(), None, "1", "d.md", &fresh, &ExportBase::new()).expect("first");
        let path = dir.path().join("d.md");
        let before = fs::metadata(&path)
            .expect("meta")
            .modified()
            .expect("mtime");

        let again = write_export(dir.path(), Some("d.md"), "1", "d.md", &fresh, &first.base)
            .expect("again");

        assert_eq!(
            fs::metadata(&path)
                .expect("meta")
                .modified()
                .expect("mtime"),
            before
        );
        assert_eq!(again.base, first.base);
        assert!(again.modified.is_empty());
    }

    #[test]
    fn a_file_moved_by_the_kb_is_followed_instead_of_duplicated() {
        let dir = tempfile::tempdir().expect("tempdir");
        let old = doc("1", "Old", "a", "");
        let first = export(dir.path(), None, "1", "d.md", &old).expect("first");
        fs::create_dir_all(dir.path().join("Clients")).expect("mkdir");
        fs::rename(dir.path().join(&first), dir.path().join("Clients/moved.md")).expect("move");

        let outcome = write_export(
            dir.path(),
            Some(&first),
            "1",
            "d.md",
            &doc("1", "New", "b", ""),
            &base_of(&old),
        )
        .expect("follow");

        assert_eq!(outcome.relative, "Clients/moved.md");
        assert!(read(&dir.path().join("Clients/moved.md")).contains("\nb\n"));
        assert!(!dir.path().join("d.md").exists());
    }

    #[test]
    fn a_file_changed_between_read_and_rename_is_not_overwritten() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("f.md");
        fs::write(&path, "kb wrote this").expect("seed");

        assert!(!write_if_unchanged(&path, "what we read", "ours").expect("write"));
        assert_eq!(read(&path), "kb wrote this");
        assert!(!dir.path().join(".f.md.tmp").exists());

        assert!(write_if_unchanged(&path, "kb wrote this", "ours").expect("write"));
        assert_eq!(read(&path), "ours");
    }

    #[test]
    fn a_kb_edit_survives_windows_line_endings_and_a_bom() {
        let dir = tempfile::tempdir().expect("tempdir");
        let fresh = fresh_with("to-summarize", "", "");
        let first =
            write_export(dir.path(), None, "1", "d.md", &fresh, &ExportBase::new()).expect("first");
        let edited = format!(
            "\u{feff}{}",
            read(&dir.path().join("d.md"))
                .replace(
                    "<!-- mynota:begin summary -->\n",
                    "<!-- mynota:begin summary -->\nKB\n"
                )
                .replace('\n', "\r\n")
        );
        fs::write(dir.path().join("d.md"), edited).expect("edit");

        let merged = merge(
            &read(&dir.path().join("d.md")),
            &fresh_with("to-summarize", "x", ""),
            &first.base,
        )
        .expect("merge");

        assert!(merged.text.starts_with('\u{feff}'));
        assert!(merged.text.contains("KB\r\n"), "{:?}", merged.text);
        assert_eq!(merged.modified, vec!["block:summary"]);
    }

    // --- format 2 (ADR 0025) ---

    use crate::md_format::{self, DocInput, Line};

    #[test]
    fn zone_text_reads_a_block_and_a_key_group() {
        let doc = "---\ntitle: T\ntags:\n  - a\n  - b\n---\n\n<!-- mynota:begin notes -->\nhello\n<!-- mynota:end notes -->\n";
        assert_eq!(zone_text(doc, "block:notes").as_deref(), Some("\nhello\n"));
        assert_eq!(
            zone_text(doc, "key:tags").as_deref(),
            Some("tags:\n  - a\n  - b")
        );
        assert_eq!(zone_text(doc, "key:nope"), None);
        assert_eq!(zone_text(doc, "block:nope"), None);
    }

    #[test]
    fn a_calculated_key_edited_in_the_kb_is_recomputed() {
        let base = ExportBase::new();
        let fresh = "---\ntitle: T\nduration: 00:10:00\nspeakers:\n  - Me\nstatus: x\nmynota_id: 1\nmynota_format: 2\n---\n\n<!-- mynota:begin notes -->\n<!-- mynota:end notes -->\n";
        let first = merge(fresh, fresh, &base).expect("first");
        let edited = fresh
            .replace("00:10:00", "99:99:99")
            .replace("  - Me\n", "  - Moi\n  - Zed\n")
            .replace("title: T", "title: Changed");
        let second = merge(&edited, fresh, &first.base).expect("second");
        assert!(
            second.text.contains("duration: 00:10:00"),
            "{}",
            second.text
        );
        assert!(second.text.contains("  - Me\n"), "{}", second.text);
        assert!(!second.text.contains("Zed"), "{}", second.text);
        // A key the KB may edit is still left alone.
        assert!(second.text.contains("title: Changed"), "{}", second.text);
        assert_eq!(second.modified, vec!["key:title"]);
    }

    fn v2(summary: &str, notes: &str, audio: bool) -> String {
        md_format::render(&DocInput {
            id: "1".into(),
            title: "Point".into(),
            date: "2026-12-11T14:00:00".into(),
            status: "to-summarize".into(),
            sources: if audio { vec!["audio".into()] } else { vec![] },
            summaries: if summary.is_empty() {
                vec![]
            } else {
                vec![("meeting-notes".into(), summary.into())]
            },
            notes: notes.into(),
            transcript: vec![Line {
                start_sec: 1,
                speaker: Some("Me".into()),
                text: "Bonjour".into(),
            }],
            ..DocInput::default()
        })
    }

    #[test]
    fn a_file_written_before_the_language_key_gets_it_without_losing_anything() {
        let fresh = v2("Résumé écrit", "", true);
        assert!(fresh.contains("\nlanguage: auto\n"));
        // The same document as an earlier export wrote it: no `language` line.
        let old = fresh.replace("language: auto\n", "");
        let merged = merge(&old, &fresh, &base_of(&old)).expect("merge");

        assert!(
            merged.text.contains("\nlanguage: auto\n"),
            "{}",
            merged.text
        );
        assert!(merged.text.contains("Résumé écrit"), "{}", merged.text);
        assert!(merged.modified.is_empty(), "{:?}", merged.modified);
    }

    /// What a format 1 export looked like.
    fn v1_file(extra: &str) -> String {
        format!(
            "---\ntitle: Point\nspeakers: [Me]\nstatus: to-summarize\n{ID_KEY}: 1\nproject: [client-x]\n---\n{extra}\n{}\n{}\n{}",
            block("transcript", "[00:00:01] Me: Bonjour"),
            block("summary", ""),
            block("notes", "")
        )
    }

    #[test]
    fn a_v2_zone_edited_in_the_kb_is_kept_and_the_others_follow() {
        let first = v2("", "", true);
        let edited = first.replace(
            "<!-- mynota:begin summary:decisions -->\n",
            "<!-- mynota:begin summary:decisions -->\n## Decisions\n\n- KB\n",
        );
        let merged = merge(&edited, &v2("Résumé", "n", true), &base_of(&first)).expect("merge");
        assert!(merged.text.contains("- KB"), "{}", merged.text);
        assert!(
            merged.text.contains("## Summary\n\nRésumé"),
            "{}",
            merged.text
        );
        assert_eq!(merged.modified, vec!["block:summary:decisions"]);
        assert!(!merged.legacy);
    }

    #[test]
    fn a_block_the_file_lacks_is_inserted_at_its_rank() {
        let without = v2("", "", false);
        let with_audio = v2("", "", true);
        let merged = merge(&without, &with_audio, &base_of(&without)).expect("merge");
        let begin_notes = merged.text.find("begin notes").expect("notes");
        let begin_transcript = merged
            .text
            .find("begin transcript:audio")
            .expect("transcript");
        assert!(begin_notes < begin_transcript);
        assert_eq!(block_names(&merged.text).len(), 6);

        // Before its next neighbour when nothing precedes it.
        let stripped = merged.text.replace(
            "<!-- mynota:begin summary:meeting-notes -->\n<!-- mynota:end summary:meeting-notes -->\n\n",
            "",
        );
        let mut base = base_of(&with_audio);
        base.remove("block:summary:meeting-notes");
        let again = merge(&stripped, &with_audio, &base).expect("again");
        assert_eq!(block_names(&again.text), block_names(&with_audio));
    }

    #[test]
    fn a_v1_file_without_outside_text_moves_to_v2_and_keeps_the_kb_keys() {
        let old = v1_file("");
        let merged = merge(&old, &v2("R", "", true), &base_of(&old)).expect("merge");
        assert!(!merged.legacy);
        let text = &merged.text;
        assert!(text.contains("mynota_format: 2\n"), "{text}");
        assert!(text.contains("project: [client-x]\n"), "{text}");
        assert!(!text.contains("speakers: [Me]"), "{text}");
        assert!(
            text.contains("<!-- mynota:begin transcript:audio -->"),
            "{text}"
        );
        assert!(!text.contains("mynota:begin transcript -->"), "{text}");
        // The next pass is an ordinary v2 merge: nothing to change.
        let next = merge(text, &v2("R", "", true), &merged.base).expect("next");
        assert_eq!(next.text, *text);
        assert!(next.modified.is_empty());
    }

    #[test]
    fn a_v1_file_with_text_outside_the_markers_or_an_edited_block_is_left_as_it_is() {
        let with_text = v1_file("\nMes notes perso\n");
        let merged = merge(&with_text, &v2("R", "", true), &base_of(&with_text)).expect("merge");
        assert!(merged.legacy);
        assert_eq!(merged.text, with_text);

        let clean = v1_file("");
        let edited = clean.replace(
            "<!-- mynota:begin summary -->\n",
            "<!-- mynota:begin summary -->\nRésumé KB\n",
        );
        let merged = merge(&edited, &v2("R", "", true), &base_of(&clean)).expect("merge");
        assert!(merged.legacy);
        assert_eq!(merged.text, edited);
        // No fingerprints at all: cannot prove nothing is lost.
        let merged = merge(&clean, &v2("R", "", true), &ExportBase::new()).expect("merge");
        assert!(merged.legacy);
        assert_eq!(merged.base, ExportBase::new());
    }

    // --- P4: location and tags ---

    fn with_front(extra: &str, id: &str) -> String {
        format!(
            "---\ntitle: T\n{extra}status: to-summarize\n{ID_KEY}: {id}\n---\n\n{}\n{}\n",
            block("transcript", ""),
            block("summary", "")
        )
    }

    #[test]
    fn the_same_tags_in_another_notation_are_left_as_they_are() {
        let old = with_front("tags: [Client-X, equipe]\n", "1");
        let fresh = with_front("tags:\n  - client-x\n  - equipe\n", "1");
        let merged = merge(&old, &fresh, &ExportBase::new()).expect("merge");
        assert!(
            merged.text.contains("tags: [Client-X, equipe]\n"),
            "{}",
            merged.text
        );
        assert!(
            !merged.modified.contains(&"key:tags".to_string()),
            "{:?}",
            merged.modified
        );
    }

    #[test]
    fn tags_the_app_never_wrote_are_kept_without_a_warning() {
        let old = with_front("tags:\n  - kb\n", "1");
        let fresh = with_front("", "1");
        let merged = merge(&old, &fresh, &ExportBase::new()).expect("merge");
        assert!(merged.text.contains("tags:\n  - kb\n"), "{}", merged.text);
        assert!(merged.modified.is_empty(), "{:?}", merged.modified);
    }

    #[test]
    fn tags_changed_in_the_app_are_written_unless_the_kb_changed_them() {
        let first = with_front("tags:\n  - a\n", "1");
        let base = base_of(&first);
        let fresh = with_front("tags:\n  - a\n  - b\n", "1");
        let merged = merge(&first, &fresh, &base).expect("merge");
        assert!(
            merged.text.contains("tags:\n  - a\n  - b\n"),
            "{}",
            merged.text
        );

        let kb = first.replace("  - a\n", "  - z\n");
        let kept = merge(&kb, &fresh, &base).expect("merge");
        assert!(kept.text.contains("tags:\n  - z\n"), "{}", kept.text);
        assert!(kept.modified.contains(&"key:tags".to_string()));

        let emptied = merge(&first, &with_front("", "1"), &base).expect("merge");
        assert!(!emptied.text.contains("tags:"), "{}", emptied.text);
    }

    #[test]
    fn category_follows_the_file_even_when_it_disappears() {
        let first = with_front("category: Equipe\n", "1");
        let base = base_of(&first);
        let moved = merge(&first, &with_front("category: Client\n", "1"), &base).expect("merge");
        assert!(moved.text.contains("category: Client\n"), "{}", moved.text);
        let unclassified = merge(&first, &with_front("", "1"), &base).expect("merge");
        assert!(
            !unclassified.text.contains("category:"),
            "{}",
            unclassified.text
        );
        let hand_edited = first.replace("category: Equipe", "category: Autre");
        let fixed = merge(&hand_edited, &first, &base).expect("merge");
        assert!(fixed.text.contains("category: Equipe\n"), "{}", fixed.text);
        assert!(fixed.modified.is_empty(), "{:?}", fixed.modified);
    }

    #[test]
    fn an_old_series_key_and_a_different_category_lose_nothing_else() {
        // A v2 file written before the single level: `series` is no longer
        // owned, so its line stays where it is; `category` is recomputed from
        // the folder; the rest of the file is byte for byte the same.
        let old = with_front("category: Autre\nseries: Point\ncustom: kept\n", "1");
        let fresh = with_front("category: Equipe\n", "1");
        let merged = merge(&old, &fresh, &ExportBase::new()).expect("merge");
        assert!(
            merged.text.contains("category: Equipe\n"),
            "{}",
            merged.text
        );
        assert!(!merged.text.contains("category: Autre"), "{}", merged.text);
        assert!(merged.text.contains("series: Point\n"), "{}", merged.text);
        assert!(merged.text.contains("custom: kept\n"), "{}", merged.text);
        assert_eq!(
            merged.text.replace("category: Equipe", "category: Autre"),
            old,
            "only the category line changes"
        );
    }
}
