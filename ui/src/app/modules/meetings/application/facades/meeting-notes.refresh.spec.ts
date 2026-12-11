import { TestBed } from '@angular/core/testing';
import { vi } from 'vitest';

import { MeetingNotesPort } from '../../core/ports/meeting-notes.port';
import { MeetingNotesFacade, NOTES_SAVE_DELAY_MS } from './meeting-notes.facade';

class StubNotes extends MeetingNotesPort {
  stored = new Map<string, string>([['m1', 'from the file']]);
  override async get(id: string): Promise<string> {
    return this.stored.get(id) ?? '';
  }
  override async set(id: string, text: string): Promise<void> {
    this.stored.set(id, text);
  }
  override async append(id: string, text: string): Promise<string> {
    return `${this.stored.get(id) ?? ''}${text}`;
  }
}

describe('MeetingNotesFacade.refresh', () => {
  let port: StubNotes;
  let facade: MeetingNotesFacade;

  beforeEach(() => {
    vi.useFakeTimers();
    TestBed.configureTestingModule({ providers: [MeetingNotesFacade, { provide: MeetingNotesPort, useClass: StubNotes }] });
    port = TestBed.inject(MeetingNotesPort) as StubNotes;
    facade = TestBed.inject(MeetingNotesFacade);
  });

  afterEach(() => vi.useRealTimers());

  it('shows what the file now holds, without clearing the panel first', async () => {
    await facade.load('m1');
    port.stored.set('m1', 'corrected in the KB');

    const pending = facade.refresh();
    expect(facade.text()).toBe('from the file');
    await pending;

    expect(facade.text()).toBe('corrected in the KB');
  });

  it('writes what was typed first: typing wins over the file', async () => {
    await facade.load('m1');
    facade.edit('typed just now');
    port.stored.set('m1', 'corrected in the KB');

    await facade.refresh();

    expect(port.stored.get('m1')).toBe('typed just now');
    expect(facade.text()).toBe('typed just now');
    await vi.advanceTimersByTimeAsync(NOTES_SAVE_DELAY_MS);
  });

  it('does nothing without a meeting on screen', async () => {
    await facade.refresh();
    expect(facade.text()).toBe('');
  });
});
