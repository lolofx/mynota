import { Injectable } from '@angular/core';

import type { Meeting } from '../../core/models/meeting.model';
import { MeetingTagsPort } from '../../core/ports/meeting-tags.port';
import { mapMeetingDtoToDomain } from '../mappers/meeting.mapper';
import { invokeCommand } from './ipc';

/** `MeetingTagsPort` backed by the Tauri IPC command surface. */
@Injectable()
export class TauriMeetingTagsAdapter extends MeetingTagsPort {
  override async set(meetingId: string, tags: readonly string[]): Promise<Meeting> {
    return mapMeetingDtoToDomain(await invokeCommand('set_meeting_tags', { meetingId, tags }));
  }
}
