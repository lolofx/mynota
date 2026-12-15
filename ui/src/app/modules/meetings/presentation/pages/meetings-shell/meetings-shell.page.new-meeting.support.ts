import type { Signal } from '@angular/core';
import { inject, signal } from '@angular/core';

import { NewMeetingFacade } from '../../../application/facades/new-meeting.facade';
import { MeetingDateFacade } from '../../../application/facades/meeting-date.facade';
import { NoteOpenFacade } from '../../../application/facades/note-open.facade';
import type { MeetingsFacade } from '../../../application/facades/meetings.facade';
import type { SystemAudioGuardFacade } from '../../../application/facades/system-audio-guard.facade';

/** "New meeting" and "Record the audio" wiring (P5), grouped so `MeetingsShellPage` stays under the `max-lines` cap. */
export interface NewMeetingControls {
  readonly creating: Signal<boolean>;
  /** Grows each time the notes must open; read by `app-notes-panel`. */
  readonly openNotesRequest: Signal<number>;
  /** Creates a meeting without audio and opens its notes. */
  readonly onNew: () => void;
  /** Asks for a note of the export folder and opens it as a meeting without audio (P9). */
  readonly onOpenNote: () => void;
  /** Sets the date and time (`YYYY-MM-DDThh:mm`, local) of the open meeting (A1). */
  readonly onSetDate: (local: string) => void;
  /** Records audio into the open meeting; the system-audio guard still runs first. */
  readonly onRecordAudio: () => void;
}

export function createNewMeetingControls(facade: MeetingsFacade, guard: SystemAudioGuardFacade): NewMeetingControls {
  const newMeeting = inject(NewMeetingFacade, { optional: true });
  const noteOpen = inject(NoteOpenFacade, { optional: true });
  const meetingDate = inject(MeetingDateFacade, { optional: true });
  const openNotesRequest = signal(0);
  return {
    creating: newMeeting?.creating ?? signal(false).asReadonly(),
    openNotesRequest: openNotesRequest.asReadonly(),
    onNew: () => {
      void newMeeting?.create().then((meeting) => {
        if (meeting) {
          openNotesRequest.update((value) => value + 1);
        }
      });
    },
    onOpenNote: () => {
      void noteOpen?.open().then((meeting) => {
        if (meeting) {
          openNotesRequest.update((value) => value + 1);
        }
      });
    },
    onSetDate: (local) => {
      const meeting = facade.selectedMeeting();
      if (meeting) {
        void meetingDate?.set(meeting.id, local);
      }
    },
    onRecordAudio: () => {
      const meeting = facade.selectedMeeting();
      if (meeting) {
        void guard.startGuarded(() => facade.startRecording('', facade.selectedDevice()?.name, meeting.id));
      }
    },
  };
}
