import { Injectable } from '@angular/core';

import type { ImportedTranscript } from '../../core/models/imported-transcript.model';
import type { Meeting } from '../../core/models/meeting.model';
import { TranscriptImportPort } from '../../core/ports/transcript-import.port';
import { mapMeetingDtoToDomain } from '../mappers/meeting.mapper';
import { invokeCommand } from './ipc';

/** `TranscriptImportPort` backed by the Tauri IPC command surface. */
@Injectable()
export class TauriTranscriptImportAdapter extends TranscriptImportPort {
  override async importFile(path: string, meetingId?: string, folderId?: string): Promise<Meeting> {
    const dto = await invokeCommand('import_transcript', {
      path,
      ...(meetingId !== undefined ? { meetingId } : {}),
      ...(folderId ? { folderId } : {}),
    });
    return mapMeetingDtoToDomain(dto);
  }

  override async list(meetingId: string): Promise<readonly ImportedTranscript[]> {
    return invokeCommand('list_imported_transcripts', { meetingId });
  }
}
