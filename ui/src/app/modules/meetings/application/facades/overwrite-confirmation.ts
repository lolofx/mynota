import { signal } from '@angular/core';

import { MeetingsError } from '../../core/models/recording-state.model';

/** What the action about to be repeated would replace: a transcript or a summary corrected in the exported file. */
export type OverwriteKind = 'transcript' | 'summary';

/**
 * Holds the one action the backend refused with `EDITED_IN_FILE` (P3, plan
 * Q16) until the user decides: `confirm()` repeats it with `confirmOverwrite`,
 * `cancel()` drops it. A plain class (no DI) so `MeetingsFacade` owns it
 * without a new provider.
 */
export class OverwriteConfirmation {
  private readonly state = signal<OverwriteKind | null>(null);
  private retry: (() => Promise<void>) | null = null;

  /** The kind of zone waiting for a decision; `null` when nothing is pending. */
  readonly pending = this.state.asReadonly();

  /** True for the error the backend raises when a zone came from the file. */
  static isEditedInFile(error: unknown): boolean {
    return error instanceof MeetingsError && error.code === 'EDITED_IN_FILE';
  }

  /** Remembers the refused action; `retry` repeats it confirmed. */
  ask(kind: OverwriteKind, retry: () => Promise<void>): void {
    this.retry = retry;
    this.state.set(kind);
  }

  async confirm(): Promise<void> {
    const retry = this.retry;
    this.cancel();
    await retry?.();
  }

  cancel(): void {
    this.retry = null;
    this.state.set(null);
  }
}
