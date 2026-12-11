import { TestBed } from '@angular/core/testing';
import { setViewportWidth } from '../../../application/testing/viewport.helper';

import type { Meeting } from '../../../core/models/meeting.model';
import { toMeetingId } from '../../../core/models/meeting.model';
import type { SummaryTemplate } from '../../../core/models/summary-template.model';
import { MeetingDetailPaneComponent } from './meeting-detail-pane.component';
import { isBlankMeeting } from './blank-meeting.util';

const templates: SummaryTemplate[] = [{ name: 'key-points', description: 'Key points', prompt: 'p' }];

const meeting = (over: Partial<Meeting> = {}): Meeting => ({
  id: toMeetingId('m-1'),
  title: 'Point',
  createdAt: new Date(),
  durationSec: 0,
  summaries: [],
  archived: false,
  hasAudio: false,
  hasSystemTrack: false,
  droppedAudioChunks: 0,
  ...over,
});

describe('isBlankMeeting', () => {
  it('is true only without audio, duration and transcript', () => {
    expect(isBlankMeeting(false, 0, 0)).toBe(true);
    expect(isBlankMeeting(true, 0, 0)).toBe(false);
    expect(isBlankMeeting(false, 12, 0)).toBe(false);
    expect(isBlankMeeting(false, 0, 3)).toBe(false);
  });
});

/** P5: a meeting created without audio hides the audio-only actions and offers to record. */
describe('MeetingDetailPaneComponent without audio', () => {
  // P6: the narrow default tab is no longer the transcript; the wide layout shows both columns.
  beforeEach(() => setViewportWidth(1400));
  afterEach(() => setViewportWidth(1024));

  const create = (selected: Meeting, recordingState = 'idle') => {
    const fixture = TestBed.createComponent(MeetingDetailPaneComponent);
    fixture.componentRef.setInput('modelsReady', true);
    fixture.componentRef.setInput('recordingState', recordingState);
    fixture.componentRef.setInput('captureSource', 'microphone');
    fixture.componentRef.setInput('templates', templates);
    fixture.componentRef.setInput('selectedSummaryLanguage', 'en');
    fixture.componentRef.setInput('meeting', selected);
    fixture.componentRef.setInput('hasAudio', selected.hasAudio);
    fixture.detectChanges();
    return fixture;
  };

  it('hides re-transcribe and speaker detection, shows "Record the audio"', () => {
    const el: HTMLElement = create(meeting()).nativeElement;

    expect(el.querySelector('.retranscribe')).toBeNull();
    expect(el.querySelector('.detect-speakers')).toBeNull();
    expect(el.querySelector('.record-audio')).not.toBeNull();
  });

  it('asks for the recording when the button is pressed', () => {
    const fixture = create(meeting());
    let asked = 0;
    fixture.componentInstance.recordAudioRequested.subscribe(() => asked++);

    (fixture.nativeElement.querySelector('.record-audio') as HTMLButtonElement).click();

    expect(asked).toBe(1);
  });

  it('does not offer the recording while one is in progress', () => {
    const el: HTMLElement = create(meeting(), 'recording').nativeElement;

    expect(el.querySelector('.record-audio')).toBeNull();
  });

  it('keeps the audio actions for a meeting already recorded (audio freed or not), and offers no second take', () => {
    const el: HTMLElement = create(meeting({ durationSec: 60 })).nativeElement;

    expect(el.querySelector('.retranscribe')).not.toBeNull();
    expect(el.querySelector('.detect-speakers')).not.toBeNull();
    expect(el.querySelector('.record-audio')).toBeNull();
  });
});
