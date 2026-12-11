import { TestBed } from '@angular/core/testing';
import { vi } from 'vitest';

import type { Meeting, MeetingId } from '../../core/models/meeting.model';
import { toMeetingId } from '../../core/models/meeting.model';
import { MeetingsError } from '../../core/models/recording-state.model';
import { AudioImportPort } from '../../core/ports/audio-import.port';
import { FileDialogPort } from '../../core/ports/file-dialog.port';
import { MeetingRepositoryPort } from '../../core/ports/meeting-repository.port';
import { ModelsStatusPort } from '../../core/ports/models-status.port';
import { PreferencesPort } from '../../core/ports/preferences.port';
import { RecorderPort } from '../../core/ports/recorder.port';
import { SummarizerPort } from '../../core/ports/summarizer.port';
import { TemplateRepositoryPort } from '../../core/ports/template-repository.port';
import { TranscriberPort } from '../../core/ports/transcriber.port';
import { AppInfoPort } from '../../core/ports/app-info.port';
import { provideMeetings } from '../../meetings.providers';
import { MeetingsStore } from '../stores/meetings.store';
import { InMemoryAppInfoFake } from '../testing/in-memory-app-info.fake';
import { InMemoryAudioImportFake } from '../testing/in-memory-audio-import.fake';
import { InMemoryFileDialogFake } from '../testing/in-memory-file-dialog.fake';
import { InMemoryMeetingRepositoryFake } from '../testing/in-memory-meeting-repository.fake';
import { InMemoryModelsStatusFake } from '../testing/in-memory-models-status.fake';
import { InMemoryPreferencesFake } from '../testing/in-memory-preferences.fake';
import { InMemoryRecorderFake } from '../testing/in-memory-recorder.fake';
import { InMemorySummarizerFake } from '../testing/in-memory-summarizer.fake';
import { InMemoryTemplateRepositoryFake } from '../testing/in-memory-template-repository.fake';
import { InMemoryTranscriberFake } from '../testing/in-memory-transcriber.fake';
import { MeetingsFacade } from './meetings.facade';

const ID: MeetingId = toMeetingId('m-1');
const MEETING: Meeting = {
  id: ID,
  title: 'Weekly',
  createdAt: new Date(),
  durationSec: 60,
  summaries: [],
  archived: false,
  hasAudio: true,
  hasSystemTrack: true,
  droppedAudioChunks: 0,
};
const EDITED = new MeetingsError('EDITED_IN_FILE', 'edited in the exported file: ["block:transcript:audio"]');

/** Refuses with EDITED_IN_FILE until the call is confirmed (P3, Q16). */
class RefusingAudioImport extends InMemoryAudioImportFake {
  override async retranscribe(id: MeetingId, path?: string, confirmOverwrite?: boolean): Promise<Meeting> {
    if (confirmOverwrite !== true) {
      throw EDITED;
    }
    return super.retranscribe(id, path, confirmOverwrite);
  }

  override async diarize(id: MeetingId, confirmOverwrite?: boolean): Promise<Meeting> {
    if (confirmOverwrite !== true) {
      throw EDITED;
    }
    return super.diarize(id, confirmOverwrite);
  }
}

describe('MeetingsFacade overwrite confirmation (EDITED_IN_FILE)', () => {
  let facade: MeetingsFacade;
  let store: MeetingsStore;
  let audioImport: InMemoryAudioImportFake;
  let summarizer: InMemorySummarizerFake;

  beforeEach(() => {
    vi.useFakeTimers();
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
        { provide: AudioImportPort, useClass: RefusingAudioImport },
      ],
    });
    facade = TestBed.inject(MeetingsFacade);
    store = TestBed.inject(MeetingsStore);
    audioImport = TestBed.inject(AudioImportPort) as InMemoryAudioImportFake;
    summarizer = TestBed.inject(SummarizerPort) as InMemorySummarizerFake;
    audioImport.seed({ ...MEETING, title: 'Re-transcribed' });
    store.setSelectedMeeting(MEETING);
  });

  afterEach(() => vi.useRealTimers());

  it('re-transcribing a transcript corrected in the file asks first, without raising an error', async () => {
    await facade.retranscribeMeeting(ID, false);

    expect(facade.overwrite.pending()).toBe('transcript');
    expect(facade.error()).toBeUndefined();
    expect(facade.importing()).toBe(false);
    expect(facade.selectedMeeting()?.title).toBe('Weekly');
  });

  it('confirming repeats the call with confirmOverwrite and applies the result', async () => {
    await facade.retranscribeMeeting(ID, false);
    await facade.overwrite.confirm();

    expect(audioImport.lastConfirmOverwrite).toBe(true);
    expect(facade.overwrite.pending()).toBeNull();
    expect(facade.selectedMeeting()?.title).toBe('Re-transcribed');
  });

  it('cancelling drops the request and changes nothing', async () => {
    await facade.retranscribeMeeting(ID, false);
    facade.overwrite.cancel();
    await facade.overwrite.confirm();

    expect(facade.overwrite.pending()).toBeNull();
    expect(facade.selectedMeeting()?.title).toBe('Weekly');
  });

  it('detecting speakers asks the same transcript question, then repeats confirmed', async () => {
    await facade.diarizeMeeting(ID);
    expect(facade.overwrite.pending()).toBe('transcript');

    await facade.overwrite.confirm();
    expect(audioImport.lastConfirmOverwrite).toBe(true);
    expect(facade.selectedMeeting()?.title).toBe('Re-transcribed');
  });

  it('regenerating a summary edited in the file asks about the summary, then repeats confirmed', async () => {
    summarizer.summarizeError = EDITED;
    const template = { name: 'meeting-notes', description: 'Notes', prompt: 'p' };

    await facade.summarizeMeeting(ID, template);
    expect(facade.overwrite.pending()).toBe('summary');
    expect(facade.error()).toBeUndefined();
    expect(facade.summarizingKey()).toBeNull();

    summarizer.summarizeError = undefined;
    await facade.overwrite.confirm();
    expect(summarizer.lastConfirmOverwrite).toBe(true);
  });

  it('any other failure still surfaces as an error and asks nothing', async () => {
    audioImport.seedError(new Error('disk full'));
    const failing = TestBed.inject(AudioImportPort) as InMemoryAudioImportFake;
    failing.retranscribe = async () => {
      throw new MeetingsError('IO', 'disk full');
    };

    await facade.retranscribeMeeting(ID, false);

    expect(facade.overwrite.pending()).toBeNull();
    expect(facade.error()?.code).toBe('IO');
  });
});

describe('MeetingsFacade.reloadFromExport', () => {
  let facade: MeetingsFacade;
  let store: MeetingsStore;
  let repository: InMemoryMeetingRepositoryFake;

  beforeEach(() => {
    vi.useFakeTimers();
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
        { provide: AudioImportPort, useClass: InMemoryAudioImportFake },
      ],
    });
    facade = TestBed.inject(MeetingsFacade);
    store = TestBed.inject(MeetingsStore);
    repository = TestBed.inject(MeetingRepositoryPort) as InMemoryMeetingRepositoryFake;
  });

  afterEach(() => vi.useRealTimers());

  it('replaces the open meeting and its list entry with the stored one, and drops its summary cache', async () => {
    const stale = { template: 'notes', markdown: 'old', createdAt: new Date(), language: 'en', stale: false };
    repository.seed([{ ...MEETING, title: 'From the file', summaries: [stale] }]);
    store.setMeetings([MEETING]);
    store.setSelectedMeeting({ ...MEETING, summaries: [stale] });
    store.setSummaryCacheResult(ID, 'notes', 'en', stale);

    await facade.reloadFromExport(ID);

    expect(facade.selectedMeeting()?.title).toBe('From the file');
    expect(facade.meetings()[0]?.title).toBe('From the file');
    expect(store.getSummaryCacheEntry(ID, 'notes', 'en')).toBeUndefined();
  });

  it('does nothing when another meeting is open by now', async () => {
    repository.seed([{ ...MEETING, title: 'From the file' }]);
    store.setSelectedMeeting({ ...MEETING, id: toMeetingId('other'), title: 'Other' });

    await facade.reloadFromExport(ID);

    expect(facade.selectedMeeting()?.title).toBe('Other');
  });
});
