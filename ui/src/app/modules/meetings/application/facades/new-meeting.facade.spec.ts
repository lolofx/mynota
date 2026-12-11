import { TestBed } from '@angular/core/testing';
import { vi } from 'vitest';

import type { Meeting } from '../../core/models/meeting.model';
import { AppInfoPort } from '../../core/ports/app-info.port';
import { FileDialogPort } from '../../core/ports/file-dialog.port';
import { MeetingRepositoryPort } from '../../core/ports/meeting-repository.port';
import { ModelsStatusPort } from '../../core/ports/models-status.port';
import { PreferencesPort } from '../../core/ports/preferences.port';
import { RecorderPort } from '../../core/ports/recorder.port';
import { SummarizerPort } from '../../core/ports/summarizer.port';
import { TemplateRepositoryPort } from '../../core/ports/template-repository.port';
import { TranscriberPort } from '../../core/ports/transcriber.port';
import { provideMeetings } from '../../meetings.providers';
import { InMemoryAppInfoFake } from '../testing/in-memory-app-info.fake';
import { InMemoryFileDialogFake } from '../testing/in-memory-file-dialog.fake';
import { InMemoryMeetingRepositoryFake } from '../testing/in-memory-meeting-repository.fake';
import { InMemoryModelsStatusFake } from '../testing/in-memory-models-status.fake';
import { InMemoryPreferencesFake } from '../testing/in-memory-preferences.fake';
import { InMemoryRecorderFake } from '../testing/in-memory-recorder.fake';
import { InMemorySummarizerFake } from '../testing/in-memory-summarizer.fake';
import { InMemoryTemplateRepositoryFake } from '../testing/in-memory-template-repository.fake';
import { InMemoryTranscriberFake } from '../testing/in-memory-transcriber.fake';
import { MeetingsFacade } from './meetings.facade';
import { NewMeetingFacade } from './new-meeting.facade';

/** P5: a meeting without audio, then audio recorded into it. */
describe('NewMeetingFacade and recording into an existing meeting', () => {
  let meetings: MeetingsFacade;
  let created: NewMeetingFacade;
  let recorder: InMemoryRecorderFake;

  beforeEach(() => {
    TestBed.configureTestingModule({
      providers: [
        provideMeetings(),
        { provide: MeetingRepositoryPort, useClass: InMemoryMeetingRepositoryFake },
        { provide: RecorderPort, useClass: InMemoryRecorderFake },
        { provide: SummarizerPort, useClass: InMemorySummarizerFake },
        { provide: TranscriberPort, useClass: InMemoryTranscriberFake },
        { provide: TemplateRepositoryPort, useClass: InMemoryTemplateRepositoryFake },
        { provide: ModelsStatusPort, useClass: InMemoryModelsStatusFake },
        { provide: FileDialogPort, useClass: InMemoryFileDialogFake },
        { provide: PreferencesPort, useClass: InMemoryPreferencesFake },
        { provide: AppInfoPort, useClass: InMemoryAppInfoFake },
      ],
    });
    meetings = TestBed.inject(MeetingsFacade);
    created = TestBed.inject(NewMeetingFacade);
    recorder = TestBed.inject(RecorderPort) as InMemoryRecorderFake;
  });

  it('creates a meeting without audio, lists it and selects it', async () => {
    const meeting = await created.create();

    expect(meeting).not.toBeNull();
    expect(recorder.createdMeetings.length).toBe(1);
    expect(meetings.meetings().map((m) => m.id)).toEqual([meeting!.id]);
    expect(meetings.selectedMeeting()?.id).toBe(meeting?.id);
    expect(meetings.selectedMeeting()?.hasAudio).toBe(false);
    expect(created.creating()).toBe(false);
  });

  it('reports a refused creation in the store and returns null', async () => {
    vi.spyOn(recorder, 'createMeeting').mockRejectedValue(new Error('boom'));

    expect(await created.create()).toBeNull();
    expect(meetings.error()?.code).toBe('UNKNOWN');
    expect(meetings.meetings()).toEqual([]);
    expect(created.creating()).toBe(false);
  });

  it('records into the given meeting without sending the hints of the next recording', async () => {
    const meeting = (await created.create()) as Meeting;

    await meetings.startRecording('', undefined, meeting.id);

    expect(recorder.requestedMeetingId()).toBe(meeting.id);
    expect(recorder.getLastRequestedHints()).toBeUndefined();
    expect(meetings.meetings().filter((m) => m.id === meeting.id).length).toBe(1);
  });

  it('keeps the meeting when a take made into it is cancelled', async () => {
    const meeting = (await created.create()) as Meeting;
    const repository = TestBed.inject(MeetingRepositoryPort);
    vi.spyOn(repository, 'get').mockResolvedValue(meeting);
    await meetings.startRecording('', undefined, meeting.id);

    await meetings.cancelRecording();

    expect(meetings.meetings().map((m) => m.id)).toEqual([meeting.id]);
    expect(meetings.selectedMeeting()?.id).toBe(meeting.id);
  });

  it('still drops a new meeting whose recording is cancelled', async () => {
    await meetings.startRecording('Standup');
    expect(meetings.meetings().length).toBe(1);

    await meetings.cancelRecording();

    expect(meetings.meetings()).toEqual([]);
    expect(meetings.selectedMeeting()).toBeUndefined();
  });
});
