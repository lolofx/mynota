import { ChangeDetectionStrategy, Component, computed, input, output } from '@angular/core';
import { TranslocoPipe } from '@jsverse/transloco';

import type { InitialExportProgress } from '../../../core/ports/export-folder.port';

/**
 * Blocking dialog of the Markdown export folder (P3, Q15). While no folder is
 * set it asks for one; once one is chosen it follows the first export of
 * every meeting (`done / total`, failures with title and message) until the
 * user closes the report. Purely presentational: the shell owns the state.
 * `folder` is `undefined` while still loading, which shows nothing.
 */
@Component({
  selector: 'app-export-folder-gate',
  imports: [TranslocoPipe],
  changeDetection: ChangeDetectionStrategy.OnPush,
  templateUrl: './export-folder-gate.component.html',
  styleUrl: './export-folder-gate.component.scss',
})
export class ExportFolderGateComponent {
  readonly folder = input<string | null | undefined>(undefined);
  readonly busy = input(false);
  readonly error = input<string | null>(null);
  readonly progress = input<InitialExportProgress | null>(null);

  readonly chooseRequested = output<void>();
  readonly closeRequested = output<void>();

  protected readonly needsFolder = computed(() => this.folder() === null);
  protected readonly showProgress = computed(() => this.folder() !== null && this.folder() !== undefined && this.progress() !== null);
  protected readonly canClose = computed(() => this.progress()?.finished === true);
  protected readonly percent = computed(() => {
    const progress = this.progress();
    return progress && progress.total > 0 ? Math.round((progress.done / progress.total) * 100) : 0;
  });
}
