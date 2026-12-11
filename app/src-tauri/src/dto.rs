//! Serde DTOs that cross the Tauri IPC boundary.
//!
//! Every shape here is `#[serde(rename_all = "camelCase")]` so the Angular
//! UI never has to translate field names, and every timestamp is rendered
//! as an RFC 3339 string rather than a native `OffsetDateTime`.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use time::OffsetDateTime;

use myna_audio::{SystemAudioSource, SystemAudioStatus};
use myna_stt::{Speaker, SuspectReason, Transcript, TranscriptSegment};

use crate::domain::{Folder, Meeting, Summary, SummaryRef};
use crate::state::ActiveSummary;

/// [`SystemAudioSource`], IPC-facing: a pickable system-audio capture
/// source — either the synthetic all-output source or one running
/// application — surfaced both by `list_audio_sources` and, as the
/// *effective* source actually captured, on [`crate::events::RecordingStatePayload`].
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AudioSourceDto {
    pub id: String,
    pub name: String,
}

impl From<SystemAudioSource> for AudioSourceDto {
    fn from(source: SystemAudioSource) -> Self {
        Self {
            id: source.id,
            name: source.name,
        }
    }
}

/// [`SystemAudioStatus`], IPC-facing: same `kind`-tagged shape, but with
/// `camelCase` field names within each variant so the Angular UI never has
/// to translate.
///
/// `reason` carries provenance, not permission copy: macOS reports its
/// OS-version gate here, Windows a missing render endpoint, and worker
/// panics their own message. The UI derives the permission-denied
/// wording per platform from `kind`; `Unavailable` reasons pass through
/// as backend diagnostics.
#[derive(Serialize, Clone, Debug)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SystemAudioStatusDto {
    Available,
    #[serde(rename_all = "camelCase")]
    PermissionDenied {
        restart_required: bool,
    },
    Unavailable {
        reason: String,
    },
    /// Mirrors [`SystemAudioStatus::Unknown`]: permission state genuinely
    /// cannot be determined without attempting a capture (macOS exposes
    /// no preflight query for `kTCCServiceAudioCapture`). The UI treats
    /// this as "not yet known", never as denied: the system/mixed options
    /// stay selectable so choosing one is what surfaces the OS prompt.
    /// Windows loopback capture needs no grant and never reports this
    /// variant — only `Available` or `Unavailable`.
    Unknown,
}

impl From<SystemAudioStatus> for SystemAudioStatusDto {
    fn from(status: SystemAudioStatus) -> Self {
        match status {
            SystemAudioStatus::Available => Self::Available,
            SystemAudioStatus::PermissionDenied { restart_required } => {
                Self::PermissionDenied { restart_required }
            }
            SystemAudioStatus::Unavailable { reason } => Self::Unavailable { reason },
            SystemAudioStatus::Unknown => Self::Unknown,
        }
    }
}

/// A single transcript segment, IPC-facing.
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct TranscriptSegmentDto {
    pub start_sec: f32,
    pub end_sec: f32,
    pub text: String,
    /// The flat stored speaker label (e.g. `"me"`, `"others"`,
    /// `"others:2"`, `"unknown"`) — see [`myna_stt::Speaker`]. Any code that
    /// parses this back from the UI must route it through
    /// [`myna_stt::Speaker::parse`] so a malformed label degrades to
    /// `"unknown"` rather than erroring.
    pub speaker: String,
    /// Audit hints from the decode-time suspect scorer, as their flat
    /// variant names (e.g. `"RepetitionLoop"`) — see
    /// [`myna_stt::SuspectReason`]. Empty for clean segments.
    pub suspect_reasons: Vec<String>,
    /// Whether a human has manually corrected this segment's `text`.
    pub edited: bool,
    /// The decoder's original text before any human correction (`None`
    /// until the first edit).
    pub original_text: Option<String>,
}

impl From<TranscriptSegment> for TranscriptSegmentDto {
    fn from(segment: TranscriptSegment) -> Self {
        Self {
            start_sec: segment.start_sec,
            end_sec: segment.end_sec,
            speaker: segment.speaker.as_str().to_string(),
            text: segment.text,
            suspect_reasons: segment
                .suspect_reasons
                .iter()
                .map(|reason| format!("{reason:?}"))
                .collect(),
            edited: segment.edited,
            original_text: segment.original_text,
        }
    }
}

/// A full transcript, IPC-facing.
#[derive(Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct TranscriptDto {
    pub segments: Vec<TranscriptSegmentDto>,
}

impl From<Transcript> for TranscriptDto {
    fn from(transcript: Transcript) -> Self {
        Self {
            segments: transcript.segments.into_iter().map(Into::into).collect(),
        }
    }
}

/// Wire name of [`SuspectReason::WrongLanguage`].
const WRONG_LANGUAGE_LABEL: &str = "WrongLanguage";

impl TranscriptDto {
    /// Builds the DTO of a meeting's transcript, marking the segments that
    /// read as another language than `language` (the meeting's, when the
    /// user gave one). The mark is derived here on every presentation and
    /// never stored: it follows the meeting's language if that changes, and
    /// a segment the user corrects stops being marked.
    pub fn for_language(transcript: Transcript, language: Option<&str>) -> Self {
        let mut dto = Self::from(transcript);
        if let Some(language) = language {
            for segment in &mut dto.segments {
                if myna_stt::is_wrong_language(&segment.text, language) {
                    segment
                        .suspect_reasons
                        .push(WRONG_LANGUAGE_LABEL.to_string());
                }
            }
        }
        dto
    }
}

/// A transcript segment passed FROM the UI as an invoke argument — the
/// inbound counterpart to [`TranscriptSegmentDto`], consumed by
/// `restore_transcript_segments`. Unlike the outbound DTO, `speaker_pinned`
/// is REQUIRED here: the backend must know the explicit pin state of every
/// restored segment and cannot default a value the user never sent. A
/// missing or malformed `speaker` degrades to [`Speaker::unknown`] via
/// [`Speaker::parse`] — the codebase's documented data-loss gate.
///
/// `suspect_reasons`, `edited`, and `original_text` round-trip the
/// decode-time audit fields the outbound DTO reports (see
/// [`TranscriptSegmentDto`]); each defaults so payloads written before these
/// fields existed still deserialize. An unknown reason string is dropped
/// rather than erroring — the same degrade-don't-fail gate as `speaker`.
#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct TranscriptSegmentInput {
    pub start_sec: f32,
    pub end_sec: f32,
    pub text: String,
    #[serde(default)]
    pub speaker: Option<String>,
    pub speaker_pinned: bool,
    #[serde(default)]
    pub suspect_reasons: Vec<String>,
    #[serde(default)]
    pub edited: bool,
    #[serde(default)]
    pub original_text: Option<String>,
}

impl From<TranscriptSegmentInput> for TranscriptSegment {
    fn from(input: TranscriptSegmentInput) -> Self {
        Self {
            start_sec: input.start_sec,
            end_sec: input.end_sec,
            text: input.text,
            speaker: input
                .speaker
                .map(|label| Speaker::parse(&label))
                .unwrap_or_else(Speaker::unknown),
            speaker_pinned: input.speaker_pinned,
            suspect_reasons: input
                .suspect_reasons
                .iter()
                .filter_map(|label| parse_suspect_reason(label))
                .collect(),
            original_text: input.original_text,
            edited: input.edited,
        }
    }
}

/// Parses a [`SuspectReason`] from its [`TranscriptSegmentDto`] wire name
/// (the variant's `Debug` form — see the outbound `From` impl above).
/// Returns `None` for unknown strings so a reason minted by a newer backend
/// never breaks an older restore path; callers drop those entries.
fn parse_suspect_reason(label: &str) -> Option<SuspectReason> {
    match label {
        "RepetitionLoop" => Some(SuspectReason::RepetitionLoop),
        "LanguageDriftHint" => Some(SuspectReason::LanguageDriftHint),
        "LowSpeechEnergy" => Some(SuspectReason::LowSpeechEnergy),
        "TimingAnomaly" => Some(SuspectReason::TimingAnomaly),
        "DegenerateLength" => Some(SuspectReason::DegenerateLength),
        // Derived when a meeting is presented (see
        // `TranscriptDto::for_language`), never stored: dropping it here
        // keeps a round trip through the UI from freezing the mark.
        WRONG_LANGUAGE_LABEL => None,
        _ => None,
    }
}

/// Per-request summary instructions passed FROM the UI as an optional
/// `summarize_meeting` argument — the inbound counterpart to
/// [`myna_llm::SummaryInstructions`]. `specific` is the free-text focus for
/// this one generation; `include_general` decides whether the persisted
/// general guidelines (`summary_prefs`) join the prompt. It defaults to
/// `true` so a payload that omits the flag keeps the pre-existing
/// guidelines-always-apply behavior. Trimming, capping, and the
/// both-empty collapse happen in `commands::summary::resolve_instructions`,
/// not here — this shape is wire-only.
#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct SummarizeInstructionsDto {
    #[serde(default)]
    pub specific: Option<String>,
    #[serde(default = "default_true")]
    pub include_general: bool,
}

fn default_true() -> bool {
    true
}

/// A language available for generated summary output, IPC-facing.
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct SummaryLanguageDto {
    pub code: String,
    pub label: String,
}

/// Pointer to a generated summary, IPC-facing.
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct SummaryRefDto {
    pub template: String,
    pub created_at: String,
    pub path: String,
    pub language: String,
    /// Whether the transcript this summary was generated from has since
    /// been replaced (e.g. by a re-transcribe). The markdown at `path` is
    /// still readable — this only flags that it may no longer reflect the
    /// current transcript.
    pub stale: bool,
}

impl From<SummaryRef> for SummaryRefDto {
    fn from(summary_ref: SummaryRef) -> Self {
        Self {
            template: summary_ref.template,
            created_at: rfc3339(summary_ref.created_at),
            path: summary_ref.path.to_string_lossy().into_owned(),
            language: summary_ref.language,
            stale: summary_ref.stale,
        }
    }
}

/// The outcome of a combined report: the summaries saved, the requested tabs
/// the report left out, and the sections whose name matches no template.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CombinedResultDto {
    pub saved: Vec<SummaryDto>,
    pub missing: Vec<String>,
    pub ignored: Vec<String>,
}

/// The summary being generated now, IPC-facing.
#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ActiveSummaryDto {
    pub meeting_id: String,
    pub template: String,
    pub language: String,
    pub templates: Vec<String>,
}

impl From<ActiveSummary> for ActiveSummaryDto {
    fn from(active: ActiveSummary) -> Self {
        Self {
            meeting_id: active.meeting_id,
            template: active.template,
            language: active.language,
            templates: active.templates,
        }
    }
}

/// A generated [`Summary`]'s content, IPC-facing.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SummaryDto {
    pub template: String,
    pub markdown: String,
    pub created_at: String,
    pub language: String,
}

impl From<Summary> for SummaryDto {
    fn from(summary: Summary) -> Self {
        Self {
            template: summary.template,
            markdown: summary.markdown,
            created_at: rfc3339(summary.created_at),
            language: summary.language,
        }
    }
}

/// A [`Meeting`], IPC-facing.
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct MeetingDto {
    pub id: String,
    pub title: String,
    pub created_at: String,
    pub duration_sec: f32,
    pub audio_path: Option<String>,
    pub transcript: Option<TranscriptDto>,
    pub summaries: Vec<SummaryRefDto>,
    pub archived: bool,
    /// Count of audio chunks silently dropped during recording (see
    /// `crate::session::DecodeChannel`). Non-zero means the transcript may
    /// be missing audio even though the recording itself is intact — the
    /// signal the UI uses to proactively offer a re-transcribe.
    pub dropped_audio_chunks: u32,
    /// Whether this meeting has recorded/imported audio on disk. Derived
    /// from the filesystem (`crate::ingest::has_audio`), not from
    /// `meeting.audio_path` — see that function's docs for why. Defaults to
    /// `false` on the plain [`From<Meeting>`] impl below; callers that know
    /// the meeting's on-disk audio state should build via
    /// [`MeetingDto::from_meeting`] instead.
    pub has_audio: bool,
    /// Whether this meeting has a captured system-audio STT track
    /// (`track-system.wav`) on disk. Derived from the filesystem
    /// (`crate::ingest::has_audio`, applied to
    /// `crate::store::MeetingStore::system_track_path`) exactly the way
    /// `has_audio` is — same computation point, same default-`false`
    /// fallback on the plain [`From<Meeting>`] impl below. Gates the
    /// "Detect speakers" action in the UI: a mic-only recording (or a
    /// legacy/imported meeting with no track separation) genuinely has
    /// nothing for diarization to analyze. Callers that know the meeting's
    /// on-disk track state should build via [`MeetingDto::from_meeting`]
    /// instead.
    pub has_system_track: bool,
    /// The folder this meeting is filed under, if any, as its string id.
    /// Always serialized (key-or-null), never omitted, so the UI can rely
    /// on the key's presence.
    pub folder_id: Option<String>,
    /// Display names keyed by flat speaker label (e.g. `"others:1"` ->
    /// `"Jean"`) — see [`Meeting::speaker_names`]. Always serialized
    /// (empty map when unnamed), so the speakers panel can render the
    /// name registry without a second round-trip.
    pub speaker_names: BTreeMap<String, String>,
    /// True right after a capture-only recording stopped: audio is saved but
    /// not yet transcribed, and the UI should start the transcription (the
    /// same path as "Re-transcribe"). `false` for every other meeting.
    pub transcription_pending: bool,
    /// Language the user said the meeting is in, or `null` when unspecified.
    pub audio_language: Option<String>,
    /// Remote speaker count announced before recording, or `null`.
    pub expected_speakers: Option<u8>,
    /// Tags read from the exported file.
    pub tags: Vec<String>,
    /// Category and series (names of the folders of the export tree).
    pub category: Option<String>,
    pub series: Option<String>,
    /// Zones last written in the exported file and not rewritten since
    /// (`block:transcript:audio`, `block:summary:<model>`): replacing one
    /// needs the user's confirmation.
    pub file_edited: Vec<String>,
}

impl MeetingDto {
    /// Builds a full DTO including the filesystem-derived `has_audio` and
    /// `has_system_track` flags.
    pub fn from_meeting(meeting: Meeting, has_audio: bool, has_system_track: bool) -> Self {
        Self {
            has_audio,
            has_system_track,
            ..Self::from(meeting)
        }
    }

    /// Marks the meeting as awaiting its deferred transcription.
    pub fn with_transcription_pending(mut self, pending: bool) -> Self {
        self.transcription_pending = pending;
        self
    }
}

impl From<Meeting> for MeetingDto {
    fn from(meeting: Meeting) -> Self {
        Self {
            id: meeting.id.to_string(),
            title: meeting.title,
            created_at: rfc3339(meeting.created_at),
            duration_sec: meeting.duration_sec,
            audio_path: meeting
                .audio_path
                .map(|path| path.to_string_lossy().into_owned()),
            transcript: meeting.transcript.map(|transcript| {
                TranscriptDto::for_language(transcript, meeting.audio_language.as_deref())
            }),
            summaries: meeting.summaries.into_iter().map(Into::into).collect(),
            archived: meeting.archived,
            dropped_audio_chunks: meeting.dropped_audio_chunks,
            has_audio: false,
            has_system_track: false,
            folder_id: meeting.folder_id.map(|id| id.to_string()),
            speaker_names: meeting.speaker_names,
            transcription_pending: false,
            audio_language: meeting.audio_language,
            expected_speakers: meeting.expected_speakers,
            tags: meeting.tags,
            category: meeting.category,
            series: meeting.series,
            file_edited: meeting.file_edited.into_iter().collect(),
        }
    }
}

/// One playable segment of a meeting's audio, IPC-facing.
///
/// Mirrors the UI's `get_meeting_audio_chunks` wire shape (`camelCase`):
/// an absolute filesystem `path` plus its position on the meeting's global
/// timeline (`start_sec`) and its length (`duration_sec`; `0.0` when the
/// backend could not determine it — see the UI's `AudioChunk` port).
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct AudioChunkDto {
    pub path: String,
    pub start_sec: f32,
    pub duration_sec: f32,
}

/// A [`Folder`], IPC-facing.
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct FolderDto {
    pub id: String,
    pub name: String,
    pub created_at: String,
    pub position: u32,
    /// Id of the category this folder is a series of; `null` for a category.
    pub parent_id: Option<String>,
}

impl From<Folder> for FolderDto {
    fn from(folder: Folder) -> Self {
        Self {
            id: folder.id.to_string(),
            name: folder.name,
            created_at: rfc3339(folder.created_at),
            position: folder.position,
            parent_id: folder.parent_id.map(|id| id.to_string()),
        }
    }
}

/// Outcome tag for [`UpdateCheckDto`]. `up-to-date` covers both "checked,
/// nothing newer" and "the manifest has no matching platform key for this
/// machine" — the latter must never read as an error to the user (see
/// `commands::updates::map_check_result`).
#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum UpdateCheckStatus {
    Available,
    UpToDate,
    Skipped,
    Failed,
}

/// Why a `check_for_update` call was skipped without ever reaching the
/// network — populated only when [`UpdateCheckDto::status`] is
/// [`UpdateCheckStatus::Skipped`].
///
/// `Throttled` is retained for wire compatibility (older backends could
/// emit it; the UI still accepts it) but is no longer emitted: every
/// consented, idle call checks on every app start.
#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum UpdateSkipReason {
    NoConsent,
    Throttled,
    Recording,
}

/// Result of a `check_for_update` call, IPC-facing.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct UpdateCheckDto {
    pub status: UpdateCheckStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub download_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<UpdateSkipReason>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

/// Formats `at` as an RFC 3339 string, falling back to its `Display` form
/// in the practically-impossible case formatting fails.
fn rfc3339(at: OffsetDateTime) -> String {
    at.format(&time::format_description::well_known::Rfc3339)
        .unwrap_or_else(|_| at.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use myna_stt::TranscriptSegment;

    fn transcript(texts: &[&str]) -> Transcript {
        Transcript {
            segments: texts
                .iter()
                .enumerate()
                .map(|(index, text)| TranscriptSegment {
                    start_sec: index as f32,
                    end_sec: index as f32 + 1.0,
                    speaker: Speaker::others(),
                    text: (*text).to_string(),
                    suspect_reasons: Vec::new(),
                    edited: false,
                    original_text: None,
                    speaker_pinned: false,
                })
                .collect(),
        }
    }

    #[test]
    fn a_segment_in_the_wrong_language_is_marked() {
        let dto = TranscriptDto::for_language(transcript(&["Let's see.", "Voilà."]), Some("fr"));

        assert_eq!(dto.segments[0].suspect_reasons, vec!["WrongLanguage"]);
        assert!(dto.segments[1].suspect_reasons.is_empty());
    }

    #[test]
    fn nothing_is_marked_without_a_meeting_language() {
        let dto = TranscriptDto::for_language(transcript(&["Let's see."]), None);

        assert!(dto.segments[0].suspect_reasons.is_empty());
    }

    #[test]
    fn the_mark_is_never_read_back_from_the_ui() {
        assert_eq!(
            format!("{:?}", SuspectReason::WrongLanguage),
            WRONG_LANGUAGE_LABEL
        );
        assert_eq!(parse_suspect_reason(WRONG_LANGUAGE_LABEL), None);
        assert_eq!(
            parse_suspect_reason("RepetitionLoop"),
            Some(SuspectReason::RepetitionLoop)
        );
    }
}
