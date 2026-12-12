import { ChangeDetectionStrategy, Component, inject } from '@angular/core';
import { TranslocoPipe } from '@jsverse/transloco';

import { AUDIO_SOURCE, TranscriptImportFacade } from '../../../application/facades/transcript-import.facade';

/**
 * Source choice of the Transcript tab (P7): the audio transcript or one of the
 * transcripts imported from other tools, shown read-only (they are corrected
 * in the exported file). Renders nothing while the meeting has no import.
 * Projected by the shell into the detail pane (`slot=imported`).
 */
@Component({
  selector: 'app-imported-transcripts',
  imports: [TranslocoPipe],
  changeDetection: ChangeDetectionStrategy.OnPush,
  templateUrl: './imported-transcripts.component.html',
  styleUrl: './imported-transcripts.component.scss',
})
export class ImportedTranscriptsComponent {
  protected readonly facade = inject(TranscriptImportFacade, { optional: true });
  protected readonly audio = AUDIO_SOURCE;

  protected clock(seconds: number): string {
    const pad = (n: number): string => String(n).padStart(2, '0');
    return `${pad(Math.floor(seconds / 3600))}:${pad(Math.floor((seconds % 3600) / 60))}:${pad(seconds % 60)}`;
  }
}
