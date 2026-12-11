//! Rules for recording into a meeting that already exists (P5, plan §1
//! Évolution 3). Pure: the commands gather the facts, these functions decide.

use crate::domain::Meeting;
use crate::error::AppError;

/// Refuses to record into a meeting that already has audio (plan Q11, v1:
/// several takes are a separate piece of work). A purged meeting counts: its
/// audio existed. A transcript also blocks, since stopping would replace it
/// (an imported transcript, P7, must not be lost to a new take).
pub fn guard_record_into(
    has_audio_file: bool,
    audio_purged: bool,
    has_transcript: bool,
) -> Result<(), AppError> {
    if has_audio_file {
        Err(AppError::AlreadyHasAudio("audio recorded".to_string()))
    } else if audio_purged {
        Err(AppError::AlreadyHasAudio("audio purged".to_string()))
    } else if has_transcript {
        Err(AppError::AlreadyHasAudio("transcript present".to_string()))
    } else {
        Ok(())
    }
}

/// Hints chosen at record time on a meeting created earlier: a hint left
/// `None` keeps what the meeting already says (the user may have set the
/// language when creating it).
pub fn merge_hints(meeting: &Meeting, language: Option<&str>, speakers: Option<u8>) -> Meeting {
    let language = language.or(meeting.audio_language.as_deref());
    let speakers = speakers.or(meeting.expected_speakers);
    meeting.with_capture_hints(language, speakers)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_meeting_without_audio_can_be_recorded() {
        assert!(guard_record_into(false, false, false).is_ok());
    }

    #[test]
    fn audio_on_disk_refuses() {
        let err = guard_record_into(true, false, false).unwrap_err();
        assert!(matches!(err, AppError::AlreadyHasAudio(_)));
    }

    #[test]
    fn purged_audio_refuses() {
        assert!(guard_record_into(false, true, false).is_err());
    }

    #[test]
    fn an_existing_transcript_refuses() {
        assert!(guard_record_into(false, false, true).is_err());
    }

    #[test]
    fn merge_keeps_what_the_meeting_says_when_the_hint_is_absent() {
        let meeting = Meeting::new("Point").with_capture_hints(Some("fr"), Some(3));
        let merged = merge_hints(&meeting, None, None);
        assert_eq!(merged.audio_language.as_deref(), Some("fr"));
        assert_eq!(merged.expected_speakers, Some(3));
    }

    #[test]
    fn merge_lets_a_given_hint_win() {
        let meeting = Meeting::new("Point").with_capture_hints(Some("fr"), Some(3));
        let merged = merge_hints(&meeting, Some("en"), None);
        assert_eq!(merged.audio_language.as_deref(), Some("en"));
        assert_eq!(merged.expected_speakers, Some(3));
    }
}
