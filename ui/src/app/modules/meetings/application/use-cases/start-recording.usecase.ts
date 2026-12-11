import { Injectable, inject } from '@angular/core';

import type { CaptureSource } from '../../core/models/capture-source.model';
import type { Meeting, MeetingId } from '../../core/models/meeting.model';
import type { RecordingHints } from '../../core/models/recording-hints.model';
import { MeetingsError } from '../../core/models/recording-state.model';
import { RecorderPort } from '../../core/ports/recorder.port';

@Injectable()
export class StartRecordingUseCase {
  private readonly recorder = inject(RecorderPort);

  async with(
    title: string,
    deviceName?: string,
    source?: CaptureSource,
    systemSource?: string,
    hints?: RecordingHints,
    meetingId?: MeetingId,
  ): Promise<Meeting> {
    const snapshot = await this.recorder.state();
    if (snapshot.state !== 'idle') {
      throw new MeetingsError('BUSY', 'A recording is already in progress.');
    }
    return this.recorder.start(title, deviceName, source, systemSource, hints, meetingId);
  }
}
