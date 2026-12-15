import { Injector, runInInjectionContext, signal } from '@angular/core';
import { TestBed } from '@angular/core/testing';
import { vi } from 'vitest';

import { ExportFolderFacade } from '../../../application/facades/export-folder.facade';
import { MeetingNotesFacade } from '../../../application/facades/meeting-notes.facade';
import type { MeetingsFacade } from '../../../application/facades/meetings.facade';
import { InMemoryExportFolderFake } from '../../../application/testing/in-memory-export-folder.fake';
import { ExportFolderPort } from '../../../core/ports/export-folder.port';
import { MeetingNotesPort } from '../../../core/ports/meeting-notes.port';
import { createExportSyncControls } from './meetings-shell.page.export-sync.support';

class StubNotes extends MeetingNotesPort {
  override async get(): Promise<string> {
    return 'notes';
  }
  override async set(): Promise<void> {
    return undefined;
  }
  override async append(): Promise<string> {
    return 'notes';
  }
}

describe('createExportSyncControls (P3)', () => {
  let fake: InMemoryExportFolderFake;
  let selected: ReturnType<typeof signal<{ id: string } | undefined>>;
  let reloads: string[];
  let notes: MeetingNotesFacade;

  const settle = async (): Promise<void> => {
    for (let i = 0; i < 6; i++) {
      await Promise.resolve();
    }
  };

  beforeEach(async () => {
    TestBed.configureTestingModule({
      providers: [
        ExportFolderFacade,
        MeetingNotesFacade,
        { provide: ExportFolderPort, useClass: InMemoryExportFolderFake },
        { provide: MeetingNotesPort, useClass: StubNotes },
      ],
    });
    fake = TestBed.inject(ExportFolderPort) as InMemoryExportFolderFake;
    fake.seed('/notes');
    await TestBed.inject(ExportFolderFacade).load();
    notes = TestBed.inject(MeetingNotesFacade);
    vi.spyOn(notes, 'refresh');
    selected = signal<{ id: string } | undefined>(undefined);
    reloads = [];
    const facade = {
      selectedMeeting: selected,
      reloadFromExport: async (id: string) => void reloads.push(id),
    } as unknown as MeetingsFacade;
    runInInjectionContext(TestBed.inject(Injector), () => createExportSyncControls(facade));
  });

  it('reads the export folder into the app once the folder is known (A11)', async () => {
    TestBed.tick();
    await settle();

    expect(fake.linkCalls).toContain('rescan');
    expect(fake.linkCalls.filter((call) => call === 'rescan').length).toBe(1);
  });

  it('reads the file when a meeting is opened, and reloads nothing when it did not change', async () => {
    selected.set({ id: 'm1' });
    TestBed.tick();
    await settle();

    expect(fake.synced).toEqual(['m1']);
    expect(reloads).toEqual([]);
    expect(notes.refresh).not.toHaveBeenCalled();
  });

  it('reads the file again when the window gets the focus back, and reloads when it changed', async () => {
    selected.set({ id: 'm1' });
    TestBed.tick();
    await settle();
    fake.syncResult = { changed: true, zones: ['block:transcript:audio'] };

    window.dispatchEvent(new Event('focus'));
    await settle();

    expect(fake.synced).toEqual(['m1', 'm1']);
    expect(reloads).toEqual(['m1']);
    expect(notes.refresh).toHaveBeenCalledTimes(1);
  });

  it('also reads the file when the page becomes visible again', async () => {
    selected.set({ id: 'm1' });
    TestBed.tick();
    await settle();

    document.dispatchEvent(new Event('visibilitychange'));
    await settle();

    expect(fake.synced.length).toBe(2);
  });

  it('does nothing without an open meeting', async () => {
    window.dispatchEvent(new Event('focus'));
    await settle();

    expect(fake.synced).toEqual([]);
  });
});
