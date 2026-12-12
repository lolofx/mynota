import { Injectable } from '@angular/core';

import type { Meeting } from '../../core/models/meeting.model';
import { NoteOpenPort } from '../../core/ports/note-open.port';
import { mapMeetingDtoToDomain } from '../mappers/meeting.mapper';
import { invokeCommand } from './ipc';

/** `NoteOpenPort` backed by the Tauri IPC command surface. */
@Injectable()
export class TauriNoteOpenAdapter extends NoteOpenPort {
  override async open(path: string): Promise<Meeting> {
    return mapMeetingDtoToDomain(await invokeCommand('open_note', { path }));
  }
}
