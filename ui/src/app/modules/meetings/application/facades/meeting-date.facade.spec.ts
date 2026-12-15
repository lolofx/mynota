import { TestBed } from '@angular/core/testing';

import type { Meeting } from '../../core/models/meeting.model';
import { toMeetingId } from '../../core/models/meeting.model';
import { MeetingRepositoryPort } from '../../core/ports/meeting-repository.port';
import { AppInfoPort } from '../../core/ports/app-info.port';
import { ExportFolderPort } from '../../core/ports/export-folder.port';
import { FileDialogPort } from '../../core/ports/file-dialog.port';
import { ModelsStatusPort } from '../../core/ports/models-status.port';
import { PreferencesPort } from '../../core/ports/preferences.port';
import { RecorderPort } from '../../core/ports/recorder.port';
import { SummarizerPort } from '../../core/ports/summarizer.port';
import { TemplateRepositoryPort } from '../../core/ports/template-repository.port';
import { TranscriberPort } from '../../core/ports/transcriber.port';
import { provideMeetings } from '../../meetings.providers';
import { MeetingsStore } from '../stores/meetings.store';
import { InMemoryAppInfoFake } from '../testing/in-memory-app-info.fake';
import { InMemoryExportFolderFake } from '../testing/in-memory-export-folder.fake';
import { InMemoryFileDialogFake } from '../testing/in-memory-file-dialog.fake';
import { InMemoryModelsStatusFake } from '../testing/in-memory-models-status.fake';
import { InMemoryPreferencesFake } from '../testing/in-memory-preferences.fake';
import { InMemoryRecorderFake } from '../testing/in-memory-recorder.fake';
import { InMemorySummarizerFake } from '../testing/in-memory-summarizer.fake';
import { InMemoryTemplateRepositoryFake } from '../testing/in-memory-template-repository.fake';
import { InMemoryTranscriberFake } from '../testing/in-memory-transcriber.fake';
import { InMemoryMeetingRepositoryFake } from '../testing/in-memory-meeting-repository.fake';
import { MeetingDateFacade } from './meeting-date.facade';

const meeting: Meeting = {
  id: toMeetingId('m1'),
  title: 'Meeting 14 Dec 10:31',
  createdAt: new Date(2026, 11, 14, 10, 31),
  durationSec: 0,
  summaries: [],
  archived: false,
  hasAudio: false,
  hasSystemTrack: false,
  droppedAudioChunks: 0,
};

describe('MeetingDateFacade (A1)', () => {
  let facade: MeetingDateFacade;
  let store: MeetingsStore;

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
        { provide: FileDialogPort, useClass: InMemoryFileDialogFake },
        { provide: ExportFolderPort, useClass: InMemoryExportFolderFake },
      ],
    });
    (TestBed.inject(MeetingRepositoryPort) as InMemoryMeetingRepositoryFake).seed([meeting]);
    store = TestBed.inject(MeetingsStore);
    store.setMeetings([meeting]);
    store.setSelectedMeeting(meeting);
    facade = TestBed.inject(MeetingDateFacade);
  });

  it('puts the new date on the list and on the open meeting', async () => {
    await facade.set(meeting.id, '2026-12-11T09:45');

    expect(store.meetings()[0]?.createdAt).toEqual(new Date('2026-12-11T09:45'));
    expect(store.selectedMeeting()?.createdAt).toEqual(new Date('2026-12-11T09:45'));
  });

  it('reports a failure and keeps the old date', async () => {
    await facade.set(toMeetingId('unknown'), '2026-12-11T09:45');

    expect(store.error()).not.toBeNull();
    expect(store.meetings()[0]?.createdAt).toEqual(meeting.createdAt);
  });
});
