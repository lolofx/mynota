import type { MeetingId } from '../../core/models/meeting.model';
import type { FileDialogPort } from '../../core/ports/file-dialog.port';
import type { DiarizeMeetingUseCase } from '../use-cases/diarize-meeting.usecase';
import type { RetranscribeMeetingUseCase } from '../use-cases/retranscribe-meeting.usecase';
import type { MeetingsStore } from '../stores/meetings.store';
import { AUDIO_IMPORT_FILTERS, toErrorInfo } from './meetings-facade.support';
import { OverwriteConfirmation } from './overwrite-confirmation';

/**
 * Re-runs transcription for an already-imported/recorded meeting. When
 * `replaceAudio` is true, the user picks a new source file first — a
 * cancelled dialog is a silent no-op, mirroring `runImportAudio`. Never
 * optimistic: the store only ever reflects the meeting the backend actually
 * persisted.
 */
export async function runRetranscribeMeeting(
  store: MeetingsStore,
  fileDialog: FileDialogPort,
  retranscribeMeetingUseCase: RetranscribeMeetingUseCase,
  id: MeetingId,
  replaceAudio: boolean,
  overwrite?: OverwriteConfirmation,
): Promise<void> {
  let path: string | undefined;
  if (replaceAudio) {
    const dest = await fileDialog.open(AUDIO_IMPORT_FILTERS);
    if (dest === null) {
      return;
    }
    path = dest;
  }
  await retranscribeAt(store, retranscribeMeetingUseCase, id, path, overwrite, false);
}

/** One re-transcription; a refusal because the transcript was corrected in the file asks `overwrite`, which repeats it confirmed. */
async function retranscribeAt(
  store: MeetingsStore,
  retranscribeMeetingUseCase: RetranscribeMeetingUseCase,
  id: MeetingId,
  path: string | undefined,
  overwrite: OverwriteConfirmation | undefined,
  confirmed: boolean,
): Promise<void> {
  store.resetLiveTranscript();
  store.setImporting(true);
  try {
    store.updateMeeting(await retranscribeMeetingUseCase.retranscribe(id, path, confirmed));
    store.clearError();
  } catch (caught) {
    if (overwrite && OverwriteConfirmation.isEditedInFile(caught)) {
      overwrite.ask('transcript', () => retranscribeAt(store, retranscribeMeetingUseCase, id, path, overwrite, true));
      return;
    }
    const errorInfo = toErrorInfo(caught);
    if (errorInfo.code !== 'CANCELLED') {
      store.setError(errorInfo);
    }
  } finally {
    store.setImporting(false);
    store.resetImport();
  }
}

/**
 * Runs speaker detection over `id`'s system-audio track. Shares the exact
 * same `IMPORTING`/`resetImport` store slots `runRetranscribeMeeting` does
 * — the backend's `guard_import` treats diarize/import/re-transcribe as one
 * mutually-exclusive resource (all three load models and contend for the
 * same CPU cores), so the UI must disable the same controls while any one
 * of them runs. Never optimistic: the store only ever reflects the meeting
 * the backend actually persisted.
 */
export async function runDiarizeMeeting(
  store: MeetingsStore,
  diarizeMeetingUseCase: DiarizeMeetingUseCase,
  id: MeetingId,
  overwrite?: OverwriteConfirmation,
  confirmed = false,
): Promise<void> {
  store.setImporting(true);
  try {
    store.updateMeeting(await diarizeMeetingUseCase.diarize(id, confirmed));
    store.clearError();
  } catch (caught) {
    if (overwrite && OverwriteConfirmation.isEditedInFile(caught)) {
      overwrite.ask('transcript', () => runDiarizeMeeting(store, diarizeMeetingUseCase, id, overwrite, true));
      return;
    }
    const errorInfo = toErrorInfo(caught);
    if (errorInfo.code !== 'CANCELLED') {
      store.setError(errorInfo);
    }
  } finally {
    store.setImporting(false);
    store.resetImport();
  }
}

