//! Opening a note that has no `mynota_id` (P9, plan §1 Évolution 10).
//!
//! Pure. The note's text stays exactly where it is: the front matter keeps
//! its keys, the body is not moved, rewritten or wrapped. The file only gains
//! `mynota_id`, `mynota_format` and the marked blocks it lacks, added at the
//! end of the body (or at their rank when some blocks already exist).

use crate::export_link::{
    assemble, block_names, block_range, insert_block, split_front_matter, BOM, ID_KEY,
};
use crate::md_format::FORMAT;

/// Why a note cannot be adopted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NoteError {
    /// The file already carries a `mynota_id` (the id is returned).
    AlreadyOwned(String),
}

fn key_of(line: &str) -> Option<&str> {
    if line.starts_with(' ') || line.starts_with('\t') || line.starts_with('-') {
        return None;
    }
    line.split_once(':').map(|(key, _)| key.trim())
}

/// `existing` (a note without `mynota_id`) turned into a file the app can
/// link to meeting `id`. `fresh` is what the app renders for that meeting
/// (empty blocks included).
pub fn adopt(existing: &str, fresh: &str, id: &str) -> Result<String, NoteError> {
    let crlf = existing.contains("\r\n");
    let bom = existing.starts_with(BOM);
    let old = existing.replace("\r\n", "\n");
    let new = fresh.replace("\r\n", "\n");
    let (fresh_front, fresh_body) = split_front_matter(&new).unwrap_or((Vec::new(), ""));

    let (mut front, mut body): (Vec<String>, String) = match split_front_matter(&old) {
        Some((lines, body)) => {
            for line in &lines {
                if key_of(line) == Some(ID_KEY) {
                    let owner = line.split_once(':').map_or("", |(_, v)| v).trim();
                    if !owner.is_empty() {
                        return Err(NoteError::AlreadyOwned(owner.to_string()));
                    }
                }
            }
            (
                lines.iter().map(|l| l.to_string()).collect(),
                body.to_string(),
            )
        }
        // No (closed) front matter: the whole text is the body.
        None => (
            fresh_front.iter().map(|l| l.to_string()).collect(),
            old.strip_prefix(BOM).unwrap_or(&old).to_string(),
        ),
    };
    front.retain(|l| !matches!(key_of(l), Some(k) if k == ID_KEY || k == "mynota_format"));
    front.push(format!("{ID_KEY}: {id}"));
    front.push(format!("mynota_format: {FORMAT}"));

    let names = block_names(fresh_body);
    for (index, name) in names.iter().enumerate() {
        if block_range(&body, name).is_some() {
            continue;
        }
        if let Some((start, stop)) = block_range(fresh_body, name) {
            insert_block(&mut body, &names, index, &fresh_body[start..stop]);
        }
    }
    Ok(assemble(bom, crlf, &front, &body))
}

/// The title of a note: `title` of its front matter, else its first `# `
/// heading, else `fallback` (the file name).
pub fn title_of(existing: &str, fallback: &str) -> String {
    let doc = existing.replace("\r\n", "\n");
    let (front, body) = match split_front_matter(&doc) {
        Some((lines, body)) => (lines, body.to_string()),
        None => (
            Vec::new(),
            doc.strip_prefix(BOM).unwrap_or(&doc).to_string(),
        ),
    };
    let clean = |raw: &str| {
        raw.trim()
            .trim_matches(|c| c == '"' || c == '\'')
            .trim()
            .to_string()
    };
    let from_front = front
        .iter()
        .find(|l| key_of(l) == Some("title"))
        .and_then(|l| l.split_once(':'))
        .map(|(_, v)| clean(v))
        .filter(|t| !t.is_empty());
    from_front
        .or_else(|| {
            body.lines()
                .find_map(|l| l.strip_prefix("# "))
                .map(clean)
                .filter(|t| !t.is_empty())
        })
        .unwrap_or_else(|| fallback.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::export_link::{self, ExportBase};
    use crate::md_format::{render, DocInput};
    use crate::md_parse;

    fn fresh(id: &str) -> String {
        render(&DocInput {
            id: id.into(),
            title: "Titre".into(),
            date: "2026-12-12T10:00:00".into(),
            status: "to-summarize".into(),
            ..DocInput::default()
        })
    }

    #[test]
    fn the_body_stays_in_place_and_the_blocks_come_after_it() {
        let note = "---\ntitle: Ma note\ntags:\n  - a\n---\n# Ma note\n\nTexte libre.\n- point\n";
        let out = adopt(note, &fresh("x1"), "x1").unwrap();
        assert!(out.starts_with("---\ntitle: Ma note\ntags:\n  - a\nmynota_id: x1\nmynota_format: 2\n---\n# Ma note\n\nTexte libre.\n- point\n"), "{out}");
        let parsed = md_parse::parse(&out).unwrap();
        assert_eq!(parsed.outside, "# Ma note\n\nTexte libre.\n- point");
        assert!(parsed.block("notes").is_some());
        assert!(parsed.block("summary:meeting-notes").is_some());
        assert_eq!(parsed.front.scalar("mynota_id"), Some("x1"));
        assert_eq!(parsed.front.format(), 2);
    }

    #[test]
    fn a_note_without_front_matter_gets_the_fresh_one() {
        let out = adopt("Juste du texte\n", &fresh("x2"), "x2").unwrap();
        assert!(out.starts_with("---\ntitle: Titre\n"), "{out}");
        let parsed = md_parse::parse(&out).unwrap();
        assert_eq!(parsed.outside, "Juste du texte");
        assert_eq!(parsed.front.scalar("mynota_id"), Some("x2"));
    }

    #[test]
    fn an_owned_note_is_refused_and_an_empty_id_is_replaced() {
        let owned = "---\nmynota_id: abc\n---\ntexte\n";
        assert_eq!(
            adopt(owned, &fresh("x"), "x"),
            Err(NoteError::AlreadyOwned("abc".into()))
        );
        let empty = "---\nmynota_id:\nmynota_format: 1\n---\ntexte\n";
        let out = adopt(empty, &fresh("x"), "x").unwrap();
        assert_eq!(out.matches("mynota_id").count(), 1);
        assert_eq!(out.matches("mynota_format").count(), 1);
        assert!(out.contains("mynota_format: 2"));
    }

    #[test]
    fn existing_blocks_are_kept_and_missing_ones_take_their_rank() {
        let note = "---\ntitle: T\n---\n<!-- mynota:begin notes -->\nmes notes\n<!-- mynota:end notes -->\n";
        let out = adopt(note, &fresh("x3"), "x3").unwrap();
        let parsed = md_parse::parse(&out).unwrap();
        assert_eq!(parsed.block("notes").unwrap().body, "mes notes");
        let names = export_link::block_names(&out);
        assert_eq!(names.last().map(String::as_str), Some("notes"));
        assert_eq!(names[0], "summary:meeting-notes");
    }

    #[test]
    fn bom_and_crlf_are_kept() {
        let note = "\u{feff}---\r\ntitle: T\r\n---\r\ntexte\r\n";
        let out = adopt(note, &fresh("x4"), "x4").unwrap();
        assert!(out.starts_with('\u{feff}'));
        assert!(out.contains("\r\nmynota_id: x4\r\n"));
        assert!(!out.replace("\r\n", "").contains('\n'));
    }

    #[test]
    fn the_app_can_rewrite_the_adopted_file_without_touching_the_text() {
        let note = "---\ntitle: Ma note\n---\nTexte à moi.\n";
        let out = adopt(note, &fresh("x5"), "x5").unwrap();
        let again = export_link::merge(&out, &fresh("x5"), &ExportBase::new()).unwrap();
        assert!(again.text.contains("Texte à moi."), "{}", again.text);
        assert!(again.text.contains("title: Ma note"));
        assert!(!again.legacy);
    }

    #[test]
    fn the_title_comes_from_the_front_matter_then_the_heading_then_the_file() {
        assert_eq!(
            title_of("---\ntitle: \"A: b\"\n---\n# Autre\n", "f"),
            "A: b"
        );
        assert_eq!(title_of("---\nx: 1\n---\n# Titre h1\n", "f"), "Titre h1");
        assert_eq!(title_of("# Direct\ntexte", "f"), "Direct");
        assert_eq!(title_of("texte", "fichier"), "fichier");
    }
}
