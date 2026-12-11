import type { Meeting } from '../models/meeting.model';

/** The free tags of a meeting (P4). Maps onto the Rust command set_meeting_tags. */
export abstract class MeetingTagsPort {
  /** Replaces the tags; the backend normalizes them (Obsidian style) and returns the meeting as stored. */
  abstract set(meetingId: string, tags: readonly string[]): Promise<Meeting>;
}
