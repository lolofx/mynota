import { vi } from 'vitest';
import { Component } from '@angular/core';
import { TestBed } from '@angular/core/testing';

import type { Meeting } from '../../../core/models/meeting.model';
import { toMeetingId } from '../../../core/models/meeting.model';
import type { SummaryTemplate } from '../../../core/models/summary-template.model';
import { transcriptSegment } from '../../../application/testing/transcript-segment.factory';
import { setViewportWidth } from '../../../application/testing/viewport.helper';
import { MeetingsFacade } from '../../../application/facades/meetings.facade';
import { MeetingDetailPaneComponent } from './meeting-detail-pane.component';

@Component({
  selector: 'app-host',
  imports: [MeetingDetailPaneComponent],
  template: `
    <app-meeting-detail-pane
      [modelsReady]="true"
      recordingState="idle"
      captureSource="microphone"
      selectedSummaryLanguage="en"
      [templates]="templates"
      [meeting]="meeting"
      [hasAudio]="hasAudio"
      [showNotesTab]="true"
      [showPastedTab]="true"
      [showCombined]="true"
    >
      <div slot="notes" class="probe-notes">notes</div>
      <div slot="pasted" class="probe-pasted">pasted</div>
      <div slot="combined" class="probe-combined">combined</div>
    </app-meeting-detail-pane>
  `,
})
class HostComponent {
  templates: SummaryTemplate[] = [
    { name: 'meeting-notes', description: 'd', prompt: 'p', label: 'Minutes', emoji: '📝' },
    { name: 'decisions', description: 'd', prompt: 'p', label: 'Decisions', emoji: '⚖️' },
  ];
  hasAudio = true;
  meeting: Meeting = {
    id: toMeetingId('m1'),
    title: 'Standup',
    createdAt: new Date(2026, 7, 27, 14, 2),
    durationSec: 600,
    transcript: { segments: [transcriptSegment({ startSec: 1, endSec: 2, text: 'Bonjour.' })] },
    summaries: [],
    archived: false,
    hasAudio: true,
    hasSystemTrack: false,
    droppedAudioChunks: 0,
  };
}

describe('MeetingDetailPaneComponent tabs (P6)', () => {
  beforeEach(() => {
    TestBed.configureTestingModule({
      providers: [{ provide: MeetingsFacade, useValue: { getAudioUrl: vi.fn().mockResolvedValue(null) } }],
    });
  });
  afterEach(() => setViewportWidth(1024));

  const create = (mutate?: (host: HostComponent) => void) => {
    const fixture = TestBed.createComponent(HostComponent);
    mutate?.(fixture.componentInstance);
    fixture.detectChanges();
    return fixture;
  };
  const tabs = (el: HTMLElement): string[] =>
    Array.from(el.querySelectorAll('.tab-row .tab')).map((tab) => tab.textContent?.trim() ?? '');

  it('lists My notes before the summary templates and Pasted summaries last (wide)', () => {
    setViewportWidth(1400);
    const labels = tabs(create().nativeElement);
    expect(labels[0]).toContain('My notes');
    expect(labels.at(-1)).toContain('Pasted summaries');
    expect(labels.some((label) => label.includes('Minutes'))).toBe(true);
  });

  it('opens the summary tab for a meeting with audio', () => {
    const el: HTMLElement = create().nativeElement;
    expect(el.querySelector('.tab.active')?.textContent).toContain('Minutes');
    expect(el.querySelector('.probe-notes')).toBeNull();
  });

  it('opens My notes for a meeting without audio nor transcript', () => {
    const el: HTMLElement = create((host) => {
      host.hasAudio = false;
      host.meeting = { ...host.meeting, hasAudio: false, durationSec: 0, transcript: { segments: [] } };
    }).nativeElement;
    expect(el.querySelector('.tab.active')?.textContent).toContain('My notes');
    expect(el.querySelector('.probe-notes')).toBeTruthy();
  });

  it('shows the projected pasted summaries when their tab is selected', () => {
    const fixture = create();
    const pasted = fixture.nativeElement.querySelector('.tab-pasted') as HTMLButtonElement;
    pasted.click();
    fixture.detectChanges();
    expect(fixture.nativeElement.querySelector('.probe-pasted')).toBeTruthy();
  });

  it('keeps the transcript beside the active tab in the wide layout', () => {
    setViewportWidth(1400);
    const fixture = create();
    (fixture.nativeElement.querySelector('.tab-notes') as HTMLButtonElement).click();
    fixture.detectChanges();
    expect(fixture.nativeElement.querySelector('app-transcript-view')).toBeTruthy();
    expect(fixture.nativeElement.querySelector('.probe-notes')).toBeTruthy();
  });

  it('opens the combined report from the Generate… action', () => {
    const fixture = create();
    expect(fixture.nativeElement.querySelector('.probe-combined')).toBeNull();
    (fixture.nativeElement.querySelector('.combined-toggle') as HTMLButtonElement).click();
    fixture.detectChanges();
    expect(fixture.nativeElement.querySelector('.probe-combined')).toBeTruthy();
  });

  it('marks the tabs whose zone was modified in the file', () => {
    const el: HTMLElement = create((host) => {
      host.meeting = { ...host.meeting, fileEdited: ['block:summary:decisions', 'block:notes'] };
    }).nativeElement;
    const marked = Array.from(el.querySelectorAll('.tab-row .tab'))
      .filter((tab) => tab.querySelector('.edited-dot') !== null)
      .map((tab) => tab.textContent?.trim() ?? '');
    expect(marked.length).toBe(2);
    expect(marked.some((label) => label.includes('Decisions'))).toBe(true);
    expect(marked.some((label) => label.includes('My notes'))).toBe(true);
  });
});
