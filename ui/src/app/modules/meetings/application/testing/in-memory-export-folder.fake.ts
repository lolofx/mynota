import { Injectable } from '@angular/core';

import type { ExportLink, ExportSyncResult, InitialExportProgress } from '../../core/ports/export-folder.port';
import { ExportFolderPort } from '../../core/ports/export-folder.port';

/** In-memory ExportFolderPort implementation for specs. */
@Injectable()
export class InMemoryExportFolderFake extends ExportFolderPort {
  private folder: string | null = null;
  /** Meeting ids passed to `exportMeeting`, in call order. */
  readonly exported: string[] = [];
  /** When set, `set` rejects with this message (simulates an unusable folder). */
  failSetWith: string | null = null;

  override async get(): Promise<string | null> {
    return this.folder;
  }

  override async set(folder: string | null): Promise<void> {
    if (this.failSetWith !== null) {
      throw new Error(this.failSetWith);
    }
    if (folder !== this.folder) {
      this.adoptFolder = null;
    }
    this.folder = folder;
  }

  private adoptFolder: string | null = null;
  /** When set, `setAdoptFolder` rejects with this message. */
  failAdoptWith: string | null = null;

  override async getAdoptFolder(): Promise<string | null> {
    return this.adoptFolder;
  }

  override async setAdoptFolder(folder: string | null): Promise<void> {
    if (this.failAdoptWith !== null) {
      throw new Error(this.failAdoptWith);
    }
    this.adoptFolder = folder;
  }

  override async exportMeeting(meetingId: string): Promise<string> {
    if (this.folder === null) {
      throw new Error('no export folder is configured');
    }
    this.exported.push(meetingId);
    return `${this.folder}/${meetingId}.md`;
  }

  /** Link state per meeting id; a meeting without an entry reads as not exported. */
  readonly links = new Map<string, ExportLink>();
  /** Calls to the link commands, as `command:meetingId[:file]`, in order. */
  readonly linkCalls: string[] = [];
  /** When set, `relink` rejects with this message. */
  failRelinkWith: string | null = null;

  override async getLink(meetingId: string): Promise<ExportLink> {
    if (this.folder === null) {
      return { state: 'noFolder', path: null };
    }
    return this.links.get(meetingId) ?? { state: 'notExported', path: null };
  }

  override async relink(meetingId: string, file: string): Promise<void> {
    this.linkCalls.push(`relink:${meetingId}:${file}`);
    if (this.failRelinkWith !== null) {
      throw new Error(this.failRelinkWith);
    }
    this.links.set(meetingId, { state: 'linked', path: file });
  }

  override async recreate(meetingId: string): Promise<string> {
    this.linkCalls.push(`recreate:${meetingId}`);
    const path = `${this.folder}/${meetingId}.md`;
    this.links.set(meetingId, { state: 'linked', path });
    return path;
  }

  override async unlink(meetingId: string): Promise<void> {
    this.linkCalls.push(`unlink:${meetingId}`);
    this.links.set(meetingId, { state: 'notExported', path: null });
  }

  override async rescan(): Promise<number> {
    this.linkCalls.push('rescan');
    return 0;
  }

  /** Result `syncFromExport` returns next; meeting ids passed to it are recorded in `synced`. */
  syncResult: ExportSyncResult = { changed: false, zones: [] };
  readonly synced: string[] = [];
  /** Whether the first export of every meeting is already done. */
  initialDone = true;
  /** Number of `startInitialExport` calls. */
  initialStarts = 0;
  /** What `initialExportProgress` returns. */
  progress: InitialExportProgress = { running: false, total: 0, done: 0, failed: [], finished: true };

  override async syncFromExport(meetingId: string): Promise<ExportSyncResult> {
    this.synced.push(meetingId);
    if (this.failSync) {
      throw new Error('sync failed');
    }
    return this.syncResult;
  }

  override async initialExportDone(): Promise<boolean> {
    return this.initialDone;
  }

  override async startInitialExport(): Promise<void> {
    this.initialStarts += 1;
  }

  /** Successive progress readings; once empty, `progress` is returned. */
  readonly progressQueue: InitialExportProgress[] = [];
  /** When true, `syncFromExport` rejects. */
  failSync = false;

  override async initialExportProgress(): Promise<InitialExportProgress> {
    return this.progressQueue.shift() ?? this.progress;
  }

  /** Test helper: replace the stored folder. */
  seed(folder: string | null): void {
    this.folder = folder;
  }
}
