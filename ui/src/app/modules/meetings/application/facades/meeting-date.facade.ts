import { Injectable, inject } from '@angular/core';

import type { MeetingId } from '../../core/models/meeting.model';
import { MeetingRepositoryPort } from '../../core/ports/meeting-repository.port';
import { MeetingsStore } from '../stores/meetings.store';
import { toErrorInfo } from './meetings-facade.support';

/**
 * Sets the date and time of a meeting that was not recorded live (A1), e.g.
 * an imported Teams transcript: the exported `date` and the file name follow
 * on the backend. Never optimistic. Provided at the route injector.
 */
@Injectable()
export class MeetingDateFacade {
  private readonly repository = inject(MeetingRepositoryPort);
  private readonly store = inject(MeetingsStore);

  /** `local` is `YYYY-MM-DDThh:mm` on the user's clock. */
  async set(id: MeetingId, local: string): Promise<void> {
    try {
      const updated = await this.repository.setDate(id, local);
      this.store.updateMeeting(updated);
      this.store.clearError();
    } catch (caught) {
      this.store.setError(toErrorInfo(caught));
    }
  }
}
