import type { Meeting } from '../models/meeting.model';

/** Opening a note that has no `mynota_id` (P9). Maps onto open_note. */
export abstract class NoteOpenPort {
  /**
   * Adopts a Markdown file of the export folder as a meeting without audio;
   * the text stays where it is. Resolves with the meeting (the existing one
   * when the file already carries a known id).
   */
  abstract open(path: string): Promise<Meeting>;
}
