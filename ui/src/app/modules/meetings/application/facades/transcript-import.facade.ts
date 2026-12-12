import { Injectable, computed, inject, signal } from '@angular/core';

import type { ImportedTranscript } from '../../core/models/imported-transcript.model';
import { FileDialogPort } from '../../core/ports/file-dialog.port';
import { TranscriptImportPort } from '../../core/ports/transcript-import.port';
import { MeetingsStore } from '../stores/meetings.store';
import { toErrorInfo } from './meetings-facade.support';

/** Source id of the transcript made by the app from the audio. */
export const AUDIO_SOURCE = 'audio';

const FILTERS = [{ name: 'Transcript (VTT, TXT)', extensions: ['vtt', 'txt'] }] as const;

/**
 * Transcripts imported from other tools (P7). The lines of the open meeting
 * live here, not in the meetings store (a long transcript made the webview
 * run out of memory once). `source` is the transcript shown in the
 * Transcript tab: `audio` or an imported source. Provided at the route injector.
 */
@Injectable()
export class TranscriptImportFacade {
  private readonly port = inject(TranscriptImportPort);
  private readonly store = inject(MeetingsStore);
  private readonly fileDialog = inject(FileDialogPort);
  private readonly listState = signal<readonly ImportedTranscript[]>([]);
  private readonly sourceState = signal(AUDIO_SOURCE);
  private readonly importingState = signal(false);
  private loadedFor: string | null = null;

  readonly importing = this.importingState.asReadonly();
  readonly transcripts = this.listState.asReadonly();
  /** Transcript shown; falls back to `audio` when the chosen source is gone. */
  readonly source = computed(() => {
    const wanted = this.sourceState();
    return wanted === AUDIO_SOURCE || this.listState().some((t) => t.source === wanted) ? wanted : AUDIO_SOURCE;
  });
  /** Lines of the imported transcript shown, `null` for the audio one. */
  readonly shown = computed(() => this.listState().find((t) => t.source === this.source()) ?? null);

  select(source: string): void {
    this.sourceState.set(source);
  }

  /** Reloads the imported transcripts of `meetingId` (`null`: no meeting open). */
  async load(meetingId: string | null): Promise<void> {
    if (meetingId !== this.loadedFor) {
      this.sourceState.set(AUDIO_SOURCE);
    }
    this.loadedFor = meetingId;
    if (meetingId === null) {
      this.listState.set([]);
      return;
    }
    try {
      const list = await this.port.list(meetingId);
      if (this.loadedFor === meetingId) {
        this.listState.set(list);
      }
    } catch {
      this.listState.set([]);
    }
  }

  /** Asks for a file then imports it into the open meeting, or into a new one when `intoOpenMeeting` is false. */
  async importInto(intoOpenMeeting: boolean): Promise<void> {
    const target = intoOpenMeeting ? this.store.selectedMeeting() : null;
    try {
      const path = await this.fileDialog.open(FILTERS);
      if (path === null) {
        return;
      }
      this.importingState.set(true);
      const meeting = await this.port.importFile(path, target?.id, this.store.recordingHints.current().folderId ?? undefined);
      if (target) {
        this.store.updateMeeting(meeting);
      } else {
        this.store.addMeeting(meeting);
        this.store.setSelectedMeeting(meeting);
      }
      this.store.clearError();
      await this.load(meeting.id);
      const last = this.listState().at(-1);
      if (last) {
        this.sourceState.set(last.source);
      }
    } catch (caught) {
      this.store.setError(toErrorInfo(caught));
    } finally {
      this.importingState.set(false);
    }
  }
}
