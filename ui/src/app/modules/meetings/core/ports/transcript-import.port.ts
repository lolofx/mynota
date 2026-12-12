import type { ImportedTranscript } from '../models/imported-transcript.model';
import type { Meeting } from '../models/meeting.model';

/** Transcripts imported from other tools (P7). Maps onto import_transcript and list_imported_transcripts. */
export abstract class TranscriptImportPort {
  /** Imports a .vtt / .txt file into `meetingId`, or into a new meeting without audio when absent. */
  abstract importFile(path: string, meetingId?: string, folderId?: string): Promise<Meeting>;
  abstract list(meetingId: string): Promise<readonly ImportedTranscript[]>;
}
