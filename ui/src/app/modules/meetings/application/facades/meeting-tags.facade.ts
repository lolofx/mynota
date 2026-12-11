import { Injectable, computed, inject, signal } from '@angular/core';

import { MeetingTagsPort } from '../../core/ports/meeting-tags.port';
import { MeetingsStore } from '../stores/meetings.store';

/**
 * Tags of the open meeting (P4): the ones in use across every meeting feed the
 * autocomplete, a change is written by the backend (which normalizes them and
 * rewrites the exported file) and mirrored into the store. Provided at the
 * route injector.
 */
@Injectable()
export class MeetingTagsFacade {
  private readonly port = inject(MeetingTagsPort);
  private readonly store = inject(MeetingsStore);
  private readonly errorState = signal<string | null>(null);

  /** Message of the last failed change; `null` once the next one starts. */
  readonly error = this.errorState.asReadonly();

  /** Tags of the open meeting. */
  readonly tags = computed(() => this.store.selectedMeeting()?.tags ?? []);

  /** Every tag in use, for the autocomplete. */
  readonly suggestions = computed(() => {
    const all = new Set<string>();
    for (const meeting of this.store.meetings()) {
      meeting.tags?.forEach((tag) => all.add(tag));
    }
    return [...all].sort((a, b) => a.localeCompare(b));
  });

  /** Replaces the tags of the open meeting. */
  async set(tags: readonly string[]): Promise<void> {
    const meeting = this.store.selectedMeeting();
    if (!meeting) {
      return;
    }
    this.errorState.set(null);
    try {
      this.store.updateMeeting(await this.port.set(meeting.id, tags));
    } catch (error) {
      this.errorState.set(error instanceof Error ? error.message : String(error));
    }
  }
}
