import { Injectable } from '@angular/core';
import { TestBed } from '@angular/core/testing';

import type { Meeting } from '../../core/models/meeting.model';
import { toMeetingId } from '../../core/models/meeting.model';
import { AppInfoPort } from '../../core/ports/app-info.port';
import { ExportFolderPort } from '../../core/ports/export-folder.port';
import { FileDialogPort } from '../../core/ports/file-dialog.port';
import { MeetingRepositoryPort } from '../../core/ports/meeting-repository.port';
import { ModelsStatusPort } from '../../core/ports/models-status.port';
import { NoteOpenPort } from '../../core/ports/note-open.port';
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
import { InMemoryMeetingRepositoryFake } from '../testing/in-memory-meeting-repository.fake';
import { InMemoryModelsStatusFake } from '../testing/in-memory-models-status.fake';
import { InMemoryPreferencesFake } from '../testing/in-memory-preferences.fake';
import { InMemoryRecorderFake } from '../testing/in-memory-recorder.fake';
import { InMemorySummarizerFake } from '../testing/in-memory-summarizer.fake';
import { InMemoryTemplateRepositoryFake } from '../testing/in-memory-template-repository.fake';
import { InMemoryTranscriberFake } from '../testing/in-memory-transcriber.fake';
import { NoteOpenFacade } from './note-open.facade';

@Injectable()
class FakeNoteOpenPort extends NoteOpenPort {
  readonly paths: string[] = [];
  failWith: Error | null = null;

  override async open(path: string): Promise<Meeting> {
    if (this.failWith) {
      throw this.failWith;
    }
    this.paths.push(path);
    return {
      id: toMeetingId('note-1'),
      title: 'Ma note',
      createdAt: new Date(),
      durationSec: 0,
      summaries: [],
      archived: false,
      hasAudio: false,
      hasSystemTrack: false,
      droppedAudioChunks: 0,
    };
  }
}

describe('NoteOpenFacade', () => {
  let facade: NoteOpenFacade;
  let port: FakeNoteOpenPort;
  let store: MeetingsStore;
  let dialog: InMemoryFileDialogFake;
  let folder: InMemoryExportFolderFake;

  beforeEach(async () => {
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
        { provide: NoteOpenPort, useClass: FakeNoteOpenPort },
        { provide: FileDialogPort, useClass: InMemoryFileDialogFake },
        { provide: ExportFolderPort, useClass: InMemoryExportFolderFake },
      ],
    });
    facade = TestBed.inject(NoteOpenFacade);
    store = TestBed.inject(MeetingsStore);
    port = TestBed.inject(NoteOpenPort) as FakeNoteOpenPort;
    dialog = TestBed.inject(FileDialogPort) as InMemoryFileDialogFake;
    folder = TestBed.inject(ExportFolderPort) as InMemoryExportFolderFake;
    await folder.set('/export');
    dialog.seed('/export/Equipe/ma-note.md');
  });

  it('opens the dialog on the export folder, adopts the note and selects the meeting', async () => {
    const meeting = await facade.open();

    expect(dialog.lastStartIn).toBe('/export');
    expect(port.paths).toEqual(['/export/Equipe/ma-note.md']);
    expect(meeting?.id).toBe(toMeetingId('note-1'));
    expect(store.selectedMeeting()?.id).toBe(toMeetingId('note-1'));
    expect(store.meetings().length).toBe(1);
  });

  it('does not duplicate a meeting that is already listed', async () => {
    await facade.open();
    await facade.open();

    expect(store.meetings().length).toBe(1);
  });

  it('a cancelled dialog does nothing', async () => {
    dialog.seed(null);

    expect(await facade.open()).toBeNull();
    expect(port.paths).toEqual([]);
  });

  it('refuses to start without an export folder', async () => {
    await folder.set(null);

    expect(await facade.open()).toBeNull();
    expect(port.paths).toEqual([]);
    expect(store.error()?.message).toContain('dossier d’export');
  });

  it('a refused note shows a readable message and adds nothing', async () => {
    port.failWith = new Error('NOTE_NOT_MARKDOWN');

    expect(await facade.open()).toBeNull();
    expect(store.error()?.message).toBe('Choisis un fichier Markdown (.md).');
    expect(store.meetings().length).toBe(0);
    expect(facade.opening()).toBe(false);
  });
});
