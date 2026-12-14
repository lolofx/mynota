/** Where a meeting's exported file stands (ADR 0022). `noFolder`: exporting is off. */
export type ExportLinkState = 'linked' | 'missing' | 'notExported' | 'noFolder';

export interface ExportLink {
  readonly state: ExportLinkState;
  /** Absolute path of the file, only while `state` is `linked`. */
  readonly path: string | null;
  /** The linked file lost its Mynota markers: the app refuses to write into it. */
  readonly unmarked?: boolean;
  /** Zones of the file edited outside Mynota (`block:summary`, `key:status`...) and left alone. */
  readonly modified?: readonly string[];
  /** The file is in the old format (before ADR 0025) and is left as it is. */
  readonly legacy?: boolean;
}

/** Outcome of reading the exported file back into a meeting. */
export interface ExportSyncResult {
  readonly changed: boolean;
  readonly zones: readonly string[];
}

/** Progress of the one-off export of every meeting, polled. */
export interface InitialExportProgress {
  readonly running: boolean;
  readonly total: number;
  readonly done: number;
  readonly failed: readonly { readonly title: string; readonly message: string }[];
  readonly finished: boolean;
}

/**
 * The folder every meeting is exported to as one Markdown file (PRD R5).
 * Maps onto the Rust commands get_export_prefs, set_export_folder and
 * export_meeting_to_folder. Exporting happens automatically once a folder is
 * set; there is no separate on/off switch.
 */
export abstract class ExportFolderPort {
  /** The configured absolute folder, or `null` while exporting is off. */
  abstract get(): Promise<string | null>;
  /**
   * Sets the export folder (created when missing), or turns exporting off
   * with `null`. Rejects when the path is not absolute or cannot be used;
   * the stored setting is untouched on failure.
   */
  abstract set(folder: string | null): Promise<void>;
  /** The dedicated folder whose notes without `mynota_id` are adopted as meetings, or `null` (default: adopts nothing). */
  abstract getAdoptFolder(): Promise<string | null>;
  /** Sets the adoption folder (an existing folder inside the export folder), or `null` to adopt nothing. Rejects when it is not usable. */
  abstract setAdoptFolder(folder: string | null): Promise<void>;
  /** Exports one meeting into the folder now and resolves with the file path. */
  abstract exportMeeting(meetingId: string): Promise<string>;
  /** Whether the meeting's exported file is linked, missing or never exported. */
  abstract getLink(meetingId: string): Promise<ExportLink>;
  /** Makes the meeting adopt `file`, a Markdown file inside the export folder. Rejects when it cannot. */
  abstract relink(meetingId: string, file: string): Promise<void>;
  /** Writes a fresh file for the meeting, links it and resolves with its path. */
  abstract recreate(meetingId: string): Promise<string>;
  /** Forgets the stored link without touching the file. */
  abstract unlink(meetingId: string): Promise<void>;
  /** Scans the folder for moved files and resolves with the number of meetings relinked. */
  abstract rescan(): Promise<number>;
  /** Reads the meeting's .md back into the meeting; `changed` is false when nothing differed. */
  abstract syncFromExport(meetingId: string): Promise<ExportSyncResult>;
  /** Whether every meeting was already exported into the current folder. */
  abstract initialExportDone(): Promise<boolean>;
  /** Starts exporting every meeting; follow it with `initialExportProgress`. */
  abstract startInitialExport(): Promise<void>;
  abstract initialExportProgress(): Promise<InitialExportProgress>;
}
