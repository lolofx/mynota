import { ChangeDetectionStrategy, Component, HostListener, input, output } from '@angular/core';
import { TranslocoPipe } from '@jsverse/transloco';

import type { OverwriteKind } from '../../../application/facades/overwrite-confirmation';

/**
 * Asks before the app replaces a transcript or a summary that was corrected
 * in the exported .md file (P3, Q16). Purely presentational: the shell shows
 * it while `kind()` is non-null and wires both outputs to the facade.
 */
@Component({
  selector: 'app-overwrite-confirm-dialog',
  imports: [TranslocoPipe],
  changeDetection: ChangeDetectionStrategy.OnPush,
  templateUrl: './overwrite-confirm-dialog.component.html',
  styleUrl: './overwrite-confirm-dialog.component.scss',
})
export class OverwriteConfirmDialogComponent {
  readonly kind = input<OverwriteKind | null>(null);

  readonly confirmed = output<void>();
  readonly cancelled = output<void>();

  @HostListener('document:keydown.escape')
  onEscape(): void {
    if (this.kind() !== null) {
      this.cancelled.emit();
    }
  }
}
