import type { Signal } from '@angular/core';
import { computed, effect, inject, signal } from '@angular/core';

import type { MeetingsFacade } from '../../../application/facades/meetings.facade';
import { TranscriptImportFacade } from '../../../application/facades/transcript-import.facade';

/** Imported-transcript wiring (P7), grouped so `MeetingsShellPage` stays under the `max-lines` cap. */
export interface ImportedTranscriptControls {
  /** An imported transcript replaces the audio one in the Transcript tab. */
  readonly shown: Signal<boolean>;
  readonly importing: Signal<boolean>;
  /** Asks for a transcript file; into the open meeting, else into a new one without audio. */
  readonly onImport: () => void;
}

export function createImportedTranscriptControls(facade: MeetingsFacade): ImportedTranscriptControls {
  const imported = inject(TranscriptImportFacade, { optional: true });
  if (!imported) {
    return { shown: signal(false).asReadonly(), importing: signal(false).asReadonly(), onImport: () => undefined };
  }
  // Reloads when the meeting changes or is replaced (a re-export read back from the file, an import).
  effect(() => {
    const meeting = (facade as Partial<Pick<MeetingsFacade, 'selectedMeeting'>>).selectedMeeting?.() ?? null;
    void imported.load(meeting?.id ?? null);
  });
  return {
    shown: computed(() => imported.shown() !== null),
    importing: imported.importing,
    onImport: () => {
      const open = (facade as Partial<Pick<MeetingsFacade, 'selectedMeeting'>>).selectedMeeting?.() ?? null;
      void imported.importInto(open !== null);
    },
  };
}
