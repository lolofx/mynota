import type { MeetingId } from '../../core/models/meeting.model';
import type { MeetingsStore } from '../stores/meetings.store';
import type { OpenMeetingUseCase } from '../use-cases/open-meeting.usecase';

/**
 * Replaces the open meeting with what the backend now holds after the
 * exported file changed it. Does nothing when `id` is no longer selected (the
 * user moved on while the read ran). Summary tabs of the meeting are dropped
 * from the cache so the pane fetches them again; the list entry is updated.
 */
export async function runReloadFromExport(store: MeetingsStore, openMeetingUseCase: OpenMeetingUseCase, id: MeetingId): Promise<void> {
  const previous = store.selectedMeeting();
  if (previous?.id !== id) {
    return;
  }
  const fresh = await openMeetingUseCase.open(id);
  if (store.selectedMeeting()?.id !== id) {
    return;
  }
  for (const summary of [...previous.summaries, ...fresh.summaries]) {
    store.clearSummaryCacheEntry(id, summary.template, summary.language);
  }
  store.updateMeeting(fresh);
  store.setSelectedMeeting(fresh);
}
