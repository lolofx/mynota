import type { Signal } from '@angular/core';
import { computed, inject } from '@angular/core';

import { MeetingTagsFacade } from '../../../application/facades/meeting-tags.facade';

/** Tags strip wiring (P4), grouped so `MeetingsShellPage` stays under the `max-lines` cap. */
export interface TagsControls {
  /** False in specs that predate the tags: the strip then stays hidden. */
  readonly available: boolean;
  readonly tags: Signal<readonly string[]>;
  readonly suggestions: Signal<readonly string[]>;
  readonly error: Signal<string | null>;
  readonly onChanged: (tags: readonly string[]) => void;
}

/** The facade is optional like the other shell wiring. */
export function createTagsControls(): TagsControls {
  const facade = inject(MeetingTagsFacade, { optional: true });
  return {
    available: facade !== null,
    tags: computed(() => facade?.tags() ?? []),
    suggestions: computed(() => facade?.suggestions() ?? []),
    error: computed(() => facade?.error() ?? null),
    onChanged: (tags) => void facade?.set(tags),
  };
}
