/**
 * A meeting created without audio and not recorded yet (P5): no audio file, no
 * duration, no transcript. Audio-only actions (re-transcribe, speaker detection)
 * are hidden for it, and "Record the audio" is offered. A purged meeting is not
 * blank: it has a transcript and the backend refuses a new take (plan Q11).
 */
export const isBlankMeeting = (hasAudio: boolean, durationSec: number, segmentCount: number): boolean =>
  !hasAudio && durationSec === 0 && segmentCount === 0;
