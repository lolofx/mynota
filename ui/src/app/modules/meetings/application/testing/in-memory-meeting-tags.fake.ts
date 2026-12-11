import { Injectable } from '@angular/core';

import type { Meeting } from '../../core/models/meeting.model';
import { MeetingTagsPort } from '../../core/ports/meeting-tags.port';

/** In-memory `MeetingTagsPort`: normalizes like the backend does, over a seeded meeting. */
@Injectable()
export class InMemoryMeetingTagsFake extends MeetingTagsPort {
  meeting: Meeting | null = null;
  calls: (readonly string[])[] = [];

  override async set(_meetingId: string, tags: readonly string[]): Promise<Meeting> {
    this.calls.push(tags);
    if (this.meeting === null) {
      throw new Error('no meeting seeded');
    }
    this.meeting = { ...this.meeting, tags: [...tags] };
    return this.meeting;
  }
}
