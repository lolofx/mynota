import { Injectable, inject, signal } from '@angular/core';

import type { Meeting } from '../../core/models/meeting.model';
import { RecorderPort } from '../../core/ports/recorder.port';
import { MeetingsStore } from '../stores/meetings.store';
import { toErrorInfo } from './meetings-facade.support';
import { proposedTitle } from './meetings-facade-recording.support';

/**
 * "New meeting" (P5): a meeting without audio whose exported file exists at
 * once. The user starts in the notes and may record the audio later. Uses the
 * language, speaker count and folder chosen for the next meeting, like a
 * recording does. Provided at the route injector.
 */
@Injectable()
export class NewMeetingFacade {
  private readonly recorder = inject(RecorderPort);
  private readonly store = inject(MeetingsStore);
  private readonly creatingState = signal(false);

  readonly creating = this.creatingState.asReadonly();

  /** Creates and opens the meeting; resolves with it, or `null` when the backend refused (the error is in the store). */
  async create(title = ''): Promise<Meeting | null> {
    this.creatingState.set(true);
    try {
      const hints = this.store.recordingHints.current();
      const meeting = await this.recorder.createMeeting(
        title.trim() === '' ? proposedTitle(this.store.folders(), hints.folderId ?? null) : title,
        hints,
      );
      this.store.recordingHints.clearNextRecording();
      this.store.addMeeting(meeting);
      this.store.setSelectedMeeting(meeting);
      this.store.clearError();
      return meeting;
    } catch (caught) {
      this.store.setError(toErrorInfo(caught));
      return null;
    } finally {
      this.creatingState.set(false);
    }
  }
}
