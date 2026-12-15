import { Injectable, inject, signal } from '@angular/core';

import type { ExportLink, InitialExportProgress } from '../../core/ports/export-folder.port';
import { ExportFolderPort } from '../../core/ports/export-folder.port';

/** Pause between two reads of the first-export progress. */
export const INITIAL_EXPORT_POLL_MS = 500;

/**
 * State and actions for the Markdown export folder (PRD R5). Kept apart from
 * `MeetingsFacade`, which is already large, so this small concern does not
 * grow it further.
 *
 * Never optimistic: the folder signal changes only after the write succeeded,
 * so a rejected path leaves the previous setting on screen for another try.
 * Provided at the route injector next to the other facades, like them never
 * `providedIn: 'root'`.
 */
@Injectable()
export class ExportFolderFacade {
  private readonly port = inject(ExportFolderPort);

  private readonly folderState = signal<string | null | undefined>(undefined);
  private readonly adoptState = signal<string | null | undefined>(undefined);
  private readonly errorState = signal<string | null>(null);
  private readonly workingState = signal(false);
  private readonly linkState = signal<ExportLink | null>(null);
  private readonly linkErrorState = signal<string | null>(null);
  /** Latest link request; an older answer for a meeting no longer shown is dropped. */
  private linkRequest = 0;

  /** `undefined` until loaded, `null` while exporting is off, else the absolute folder. */
  readonly folder = this.folderState.asReadonly();
  /** Dedicated folder whose untagged notes are adopted: `undefined` until loaded, `null` (default) adopts nothing. */
  readonly adoptFolder = this.adoptState.asReadonly();
  /** Message of the last failed load or write; `null` once the next one starts. */
  readonly error = this.errorState.asReadonly();
  /** True while a load or write is in flight. */
  readonly working = this.workingState.asReadonly();

  /** Export state of the meeting on screen; `null` while unknown or when no meeting is shown. */
  readonly link = this.linkState.asReadonly();
  /** Message of the last failed relink, recreate or unlink; `null` once the next one starts. */
  readonly linkError = this.linkErrorState.asReadonly();

  private readonly initialDoneState = signal<boolean | undefined>(undefined);
  private readonly progressState = signal<InitialExportProgress | null>(null);
  private syncing = false;
  private polling = false;

  /** Whether every meeting was exported to the current folder; `undefined` until read. */
  readonly initialDone = this.initialDoneState.asReadonly();
  /** Progress of the first export of every meeting; `null` when none ran in this session. */
  readonly progress = this.progressState.asReadonly();

  /**
   * Reads the exported file of `meetingId` back into the meeting. Resolves
   * true only when the meeting changed (the caller then reloads it). One read
   * at a time; a failure counts as "no change" so a missing file never
   * disturbs the screen.
   */
  async syncFromExport(meetingId: string): Promise<boolean> {
    if (this.syncing || !this.folderState()) {
      return false;
    }
    this.syncing = true;
    try {
      return (await this.port.syncFromExport(meetingId)).changed;
    } catch {
      return false;
    } finally {
      this.syncing = false;
    }
  }

  /** Reads the folder and whether the first export is done; starts it when a folder is set but nothing was exported yet. */
  async init(): Promise<void> {
    await this.load();
    if (this.folderState()) {
      this.initialDoneState.set(await this.safeInitialDone());
      if (this.initialDoneState() === false) {
        await this.startInitialExport();
      }
    }
  }

  /** Starts exporting every meeting and follows it until it finishes; failures stay listed in `progress`. */
  async startInitialExport(): Promise<void> {
    if (this.polling) {
      return;
    }
    this.polling = true;
    try {
      await this.port.startInitialExport();
      let current = await this.port.initialExportProgress();
      this.progressState.set(current);
      while (!current.finished) {
        await new Promise((resolve) => setTimeout(resolve, INITIAL_EXPORT_POLL_MS));
        current = await this.port.initialExportProgress();
        this.progressState.set(current);
      }
      this.initialDoneState.set(true);
    } catch (error) {
      this.errorState.set(error instanceof Error ? error.message : String(error));
    } finally {
      this.polling = false;
    }
  }

  /** Closes the finished first-export report. */
  dismissProgress(): void {
    this.progressState.set(null);
  }

  private async safeInitialDone(): Promise<boolean> {
    try {
      return await this.port.initialExportDone();
    } catch {
      return true;
    }
  }

  /** Reads the export state of `meetingId`; `null` clears it (no meeting shown). */
  async refreshLink(meetingId: string | null): Promise<void> {
    const request = ++this.linkRequest;
    if (meetingId === null) {
      this.linkState.set(null);
      return;
    }
    try {
      const link = await this.port.getLink(meetingId);
      if (request === this.linkRequest) {
        this.linkState.set(link);
      }
    } catch {
      if (request === this.linkRequest) {
        this.linkState.set(null);
      }
    }
  }

  /** The meeting adopts `file`; the state is read back, a refusal shows as the error. */
  relink(meetingId: string, file: string): Promise<void> {
    return this.runLinkAction(meetingId, () => this.port.relink(meetingId, file));
  }

  /** Writes a fresh file for the meeting and links it. */
  recreate(meetingId: string): Promise<void> {
    return this.runLinkAction(meetingId, async () => {
      await this.port.recreate(meetingId);
    });
  }

  /** Forgets the link; the file stays where it is. */
  unlink(meetingId: string): Promise<void> {
    return this.runLinkAction(meetingId, () => this.port.unlink(meetingId));
  }

  /** Scans the folder for moved files, then re-reads the state of `meetingId`. */
  rescan(meetingId: string | null): Promise<void> {
    return this.run(async () => {
      await this.port.rescan();
      await this.refreshLink(meetingId);
    });
  }

  private async runLinkAction(meetingId: string, action: () => Promise<void>): Promise<void> {
    this.workingState.set(true);
    this.linkErrorState.set(null);
    try {
      await action();
    } catch (error) {
      this.linkErrorState.set(error instanceof Error ? error.message : String(error));
    } finally {
      this.workingState.set(false);
    }
    await this.refreshLink(meetingId);
  }

  load(): Promise<void> {
    return this.run(async () => {
      this.folderState.set(await this.port.get());
      this.adoptState.set(await this.port.getAdoptFolder());
    });
  }

  /**
   * Sets the folder whose notes without `mynota_id` are adopted (inside the
   * export folder), or `null` to adopt nothing. A new folder is read at once.
   */
  async chooseAdoptFolder(folder: string | null): Promise<void> {
    await this.run(async () => {
      await this.port.setAdoptFolder(folder);
      this.adoptState.set(await this.port.getAdoptFolder());
      if (folder !== null) {
        await this.port.rescan();
      }
    });
  }

  /** Sets the folder, or turns exporting off with `null`; a new folder starts the first export of every meeting. */
  async choose(folder: string | null): Promise<void> {
    await this.run(async () => {
      await this.port.set(folder);
      // Read back: the backend stores the trimmed, validated form.
      this.folderState.set(await this.port.get());
      this.adoptState.set(await this.port.getAdoptFolder());
    });
    if (folder !== null && this.errorState() === null) {
      this.initialDoneState.set(await this.safeInitialDone());
      if (this.initialDoneState() === false) {
        await this.startInitialExport();
      }
    }
  }

  private async run(action: () => Promise<void>): Promise<void> {
    this.workingState.set(true);
    this.errorState.set(null);
    try {
      await action();
    } catch (error) {
      this.errorState.set(error instanceof Error ? error.message : String(error));
    } finally {
      this.workingState.set(false);
    }
  }
}
