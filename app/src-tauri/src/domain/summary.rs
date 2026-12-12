//! Summaries generated from a meeting's transcript via a JSON template.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

/// Pointer to a persisted summary: which template produced it, when, and
/// where its markdown lives on disk.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct SummaryRef {
    pub template: String,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    pub path: PathBuf,
    /// Output language code (e.g. `"en"`, `"fr"`). Defaults to
    /// `myna_llm::DEFAULT_SUMMARY_LANGUAGE` when deserializing a
    /// `meeting.json` written before this field existed.
    #[serde(default = "default_summary_language")]
    pub language: String,
    /// Whether this summary was generated from a transcript that has since
    /// been replaced (e.g. by a re-transcribe, which marks every existing
    /// summary via `Meeting::with_all_summaries_stale`). The markdown
    /// itself is never deleted when this flips to `true` — only the flag
    /// changes, so the UI can warn without silently destroying
    /// user-visible content. Defaults to `false` when deserializing a
    /// `meeting.json` written before this field existed. Mirrors
    /// `SummaryRefDto.stale`.
    #[serde(default)]
    pub stale: bool,
}

impl SummaryRef {
    /// Returns a copy of this summary ref with `stale` replaced.
    pub fn with_stale(&self, stale: bool) -> Self {
        Self {
            stale,
            ..self.clone()
        }
    }
}

/// A generated summary's content, loaded from disk.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Summary {
    pub template: String,
    pub markdown: String,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    pub language: String,
}

/// Default used by [`SummaryRef::language`] when absent from stored JSON.
fn default_summary_language() -> String {
    myna_llm::DEFAULT_SUMMARY_LANGUAGE.to_string()
}

/// A summary the user pasted from outside the app (for example the answer of
/// an assistant), kept under a label of their choice. It is never generated,
/// regenerated or marked stale, and "delete generated summaries" does not
/// reach it: it lives apart from the meeting's generated summaries.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct ExternalSummary {
    /// Stable id within the meeting (`1`, `2`, ...), never reused.
    pub id: u32,
    pub label: String,
    pub markdown: String,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
}

/// One line of a transcript imported from another tool.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct ImportedLine {
    pub start_sec: u32,
    pub speaker: Option<String>,
    pub text: String,
}

/// A transcript imported from another tool (Teams...), kept apart from the
/// meeting so a long transcript never travels in its DTO. `source` is the id
/// of its `transcript:<source>` block in the exported file.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct ImportedTranscript {
    pub source: String,
    pub lines: Vec<ImportedLine>,
}
