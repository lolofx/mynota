import { Injectable } from '@angular/core';
import { TestBed } from '@angular/core/testing';

import type { ImportedTranscript } from '../../core/models/imported-transcript.model';
import type { Meeting } from '../../core/models/meeting.model';
import { AppInfoPort } from '../../core/ports/app-info.port';
import { MeetingRepositoryPort } from '../../core/ports/meeting-repository.port';
import { ModelsStatusPort } from '../../core/ports/models-status.port';
import { PreferencesPort } from '../../core/ports/preferences.port';
import { RecorderPort } from '../../core/ports/recorder.port';
import { SummarizerPort } from '../../core/ports/summarizer.port';
import { TemplateRepositoryPort } from '../../core/ports/template-repository.port';
import { TranscriberPort } from '../../core/ports/transcriber.port';
import { provideMeetings } from '../../meetings.providers';
import { InMemoryAppInfoFake } from '../testing/in-memory-app-info.fake';
import { InMemoryMeetingRepositoryFake } from '../testing/in-memory-meeting-repository.fake';
import { InMemoryModelsStatusFake } from '../testing/in-memory-models-status.fake';
import { InMemoryPreferencesFake } from '../testing/in-memory-preferences.fake';
import { InMemoryRecorderFake } from '../testing/in-memory-recorder.fake';
import { InMemorySummarizerFake } from '../testing/in-memory-summarizer.fake';
import { InMemoryTemplateRepositoryFake } from '../testing/in-memory-template-repository.fake';
import { InMemoryTranscriberFake } from '../testing/in-memory-transcriber.fake';
import { FileDialogPort } from '../../core/ports/file-dialog.port';
import { TranscriptImportPort } from '../../core/ports/transcript-import.port';
import { toMeetingId } from '../../core/models/meeting.model';
import { MeetingsStore } from '../stores/meetings.store';
import { InMemoryFileDialogFake } from '../testing/in-memory-file-dialog.fake';
import { TranscriptImportFacade } from './transcript-import.facade';

const line = { startSec: 3, speaker: 'Alice', text: 'Bonjour' };

@Injectable()
class FakeTranscriptImportPort extends TranscriptImportPort {
  readonly imported: ImportedTranscript[] = [];
  readonly calls: { path: string; meetingId?: string }[] = [];
  failWith: Error | null = null;

  override async importFile(path: string, meetingId?: string): Promise<Meeting> {
    if (this.failWith) {
      throw this.failWith;
    }
    this.calls.push({ path, ...(meetingId !== undefined ? { meetingId } : {}) });
    this.imported.push({ source: this.imported.length === 0 ? 'teams' : 'zoom', lines: [line] });
    return {
      id: toMeetingId(meetingId ?? 'new'),
      title: 'Point',
      createdAt: new Date(),
      durationSec: 0,
      summaries: [],
      archived: false,
      hasAudio: false,
      hasSystemTrack: false,
      droppedAudioChunks: 0,
    };
  }

  override async list(): Promise<readonly ImportedTranscript[]> {
    return [...this.imported];
  }
}

describe('TranscriptImportFacade', () => {
  let facade: TranscriptImportFacade;
  let port: FakeTranscriptImportPort;
  let store: MeetingsStore;
  let dialog: InMemoryFileDialogFake;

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
        { provide: PreferencesPort, useClass: InMemoryPreferencesFake },
        { provide: AppInfoPort, useClass: InMemoryAppInfoFake },
        { provide: TranscriptImportPort, useClass: FakeTranscriptImportPort },
        { provide: FileDialogPort, useClass: InMemoryFileDialogFake },
      ],
    });
    facade = TestBed.inject(TranscriptImportFacade);
    store = TestBed.inject(MeetingsStore);
    port = TestBed.inject(TranscriptImportPort) as FakeTranscriptImportPort;
    dialog = TestBed.inject(FileDialogPort) as InMemoryFileDialogFake;
    dialog.seed('/tmp/teams.vtt');
  });

  it('imports into a new meeting, selects it and shows the imported source', async () => {
    await facade.importInto(false);

    expect(port.calls).toEqual([{ path: '/tmp/teams.vtt' }]);
    expect(store.selectedMeeting()?.id).toBe(toMeetingId('new'));
    expect(facade.transcripts().map((t) => t.source)).toEqual(['teams']);
    expect(facade.source()).toBe('teams');
    expect(facade.shown()?.lines[0]?.text).toBe('Bonjour');
  });

  it('adds to the open meeting without changing the selection', async () => {
    const open = await port.importFile('/x.vtt', 'm1');
    port.imported.length = 0;
    store.addMeeting(open);
    store.setSelectedMeeting(open);

    await facade.importInto(true);

    expect(port.calls.at(-1)?.meetingId).toBe('m1');
    expect(store.meetings().length).toBe(1);
  });

  it('a cancelled dialog does nothing', async () => {
    dialog.seed(null);

    await facade.importInto(false);

    expect(port.calls).toEqual([]);
    expect(store.selectedMeeting()).toBeUndefined();
  });

  it('a refused import is reported and nothing is added', async () => {
    port.failWith = new Error('IMPORT_UNRECOGNIZED');

    await facade.importInto(false);

    expect(store.error()).not.toBeNull();
    expect(store.meetings().length).toBe(0);
    expect(facade.importing()).toBe(false);
  });

  it('falls back to the audio transcript when the chosen source is gone, and on another meeting', async () => {
    port.imported.push({ source: 'teams', lines: [line] });
    await facade.load('m1');
    facade.select('teams');
    expect(facade.source()).toBe('teams');

    port.imported.length = 0;
    await facade.load('m1');
    expect(facade.source()).toBe('audio');

    port.imported.push({ source: 'teams', lines: [line] });
    await facade.load('m1');
    facade.select('teams');
    await facade.load('m2');
    expect(facade.source()).toBe('audio');
  });
});
