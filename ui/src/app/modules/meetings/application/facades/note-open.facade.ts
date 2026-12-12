import { Injectable, inject, signal } from '@angular/core';

import type { Meeting } from '../../core/models/meeting.model';
import { ExportFolderPort } from '../../core/ports/export-folder.port';
import { FileDialogPort } from '../../core/ports/file-dialog.port';
import { NoteOpenPort } from '../../core/ports/note-open.port';
import { MeetingsStore } from '../stores/meetings.store';
import { toErrorInfo } from './meetings-facade.support';

const FILTERS = [{ name: 'Markdown', extensions: ['md'] }] as const;

const MESSAGES: Readonly<Record<string, string>> = {
  NOTE_NO_EXPORT_FOLDER: 'Choisis d’abord le dossier d’export : une note s’ouvre depuis ce dossier.',
  NOTE_NOT_MARKDOWN: 'Choisis un fichier Markdown (.md).',
  NOTE_TOO_LARGE: 'Ce fichier est trop volumineux (5 Mo au plus).',
  NOTE_CHANGED: 'Le fichier a changé pendant l’ouverture ; réessaie.',
  NOTE_OWNED_BY_UNKNOWN: 'Ce fichier appartient à une autre réunion (mynota_id inconnu de cette installation).',
};

/** The message of a refused open: a known backend code becomes a sentence. */
export function noteOpenMessage(raw: string): string {
  const code = Object.keys(MESSAGES).find((known) => raw.includes(known));
  return code ? (MESSAGES[code] ?? raw) : raw;
}

/**
 * "Open a note…" (P9): an explicit action, never an automatic detection
 * (Q14). The note is chosen in the export folder; it becomes a meeting
 * without audio, filed where the file sits, and its text stays in place.
 * Provided at the route injector.
 */
@Injectable()
export class NoteOpenFacade {
  private readonly port = inject(NoteOpenPort);
  private readonly exportFolder = inject(ExportFolderPort);
  private readonly fileDialog = inject(FileDialogPort);
  private readonly store = inject(MeetingsStore);
  private readonly openingState = signal(false);

  readonly opening = this.openingState.asReadonly();

  /** Asks for a file then opens it; resolves with the meeting, `null` when cancelled or refused (the error is in the store). */
  async open(): Promise<Meeting | null> {
    try {
      const folder = await this.exportFolder.get();
      if (folder === null) {
        this.store.setError({ code: 'UNKNOWN', message: noteOpenMessage('NOTE_NO_EXPORT_FOLDER') });
        return null;
      }
      const path = await this.fileDialog.open(FILTERS, folder);
      if (path === null) {
        return null;
      }
      this.openingState.set(true);
      const meeting = await this.port.open(path);
      if (this.store.meetings().some((m) => m.id === meeting.id)) {
        this.store.updateMeeting(meeting);
      } else {
        this.store.addMeeting(meeting);
      }
      this.store.setSelectedMeeting(meeting);
      this.store.clearError();
      return meeting;
    } catch (caught) {
      const info = toErrorInfo(caught);
      this.store.setError({ ...info, message: noteOpenMessage(info.message) });
      return null;
    } finally {
      this.openingState.set(false);
    }
  }
}
