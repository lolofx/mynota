import { Injectable } from '@angular/core';

import type { ExportLink, ExportSyncResult, InitialExportProgress } from '../../core/ports/export-folder.port';
import { ExportFolderPort } from '../../core/ports/export-folder.port';
import { invokeCommand } from './ipc';

/**
 * `ExportFolderPort` implementation backed by the Tauri IPC command surface.
 * Reaches the runtime exclusively through `invokeCommand`, so the Tauri
 * boundary stays inside the two allowlisted files.
 */
@Injectable()
export class TauriExportFolderAdapter extends ExportFolderPort {
  override async get(): Promise<string | null> {
    const prefs = await invokeCommand('get_export_prefs', {});
    return prefs.folder;
  }

  override async set(folder: string | null): Promise<void> {
    await invokeCommand('set_export_folder', { folder });
  }

  override async getAdoptFolder(): Promise<string | null> {
    const prefs = await invokeCommand('get_export_prefs', {});
    return prefs.adoptFolder ?? null;
  }

  override async setAdoptFolder(folder: string | null): Promise<void> {
    await invokeCommand('set_adopt_folder', { folder });
  }

  override async exportMeeting(meetingId: string): Promise<string> {
    return invokeCommand('export_meeting_to_folder', { meetingId });
  }

  override async getLink(meetingId: string): Promise<ExportLink> {
    return invokeCommand('get_export_link', { meetingId });
  }

  override async relink(meetingId: string, file: string): Promise<void> {
    await invokeCommand('relink_export', { meetingId, file });
  }

  override async recreate(meetingId: string): Promise<string> {
    return invokeCommand('recreate_export', { meetingId });
  }

  override async unlink(meetingId: string): Promise<void> {
    await invokeCommand('unlink_export', { meetingId });
  }

  override async rescan(): Promise<number> {
    return invokeCommand('rescan_export_folder', {});
  }

  override async syncFromExport(meetingId: string): Promise<ExportSyncResult> {
    return invokeCommand('sync_meeting_from_export', { meetingId });
  }

  override async initialExportDone(): Promise<boolean> {
    const prefs = await invokeCommand('get_export_prefs', {});
    return prefs.initialExportDone === true;
  }

  override async startInitialExport(): Promise<void> {
    await invokeCommand('start_initial_export', {});
  }

  override async initialExportProgress(): Promise<InitialExportProgress> {
    return invokeCommand('initial_export_progress', {});
  }
}
