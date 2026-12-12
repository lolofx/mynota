import { Injectable } from '@angular/core';

import type { FileDialogFilter } from '../../core/ports/file-dialog.port';
import { FileDialogPort } from '../../core/ports/file-dialog.port';

/** In-memory FileDialogPort implementation for specs and the placeholder providers. */
@Injectable()
export class InMemoryFileDialogFake extends FileDialogPort {
  private nextPath: string | null = '/tmp/meeting-export.md';

  override async save(suggestedName: string, extension: string): Promise<string | null> {
    void suggestedName;
    void extension;
    return this.nextPath;
  }

  /** Folder passed to the last `open` call. */
  lastStartIn: string | undefined;

  override async open(filters: readonly FileDialogFilter[], startIn?: string): Promise<string | null> {
    void filters;
    this.lastStartIn = startIn;
    return this.nextPath;
  }

  override async selectDirectory(options?: { readonly startInMynotaFolder?: boolean }): Promise<string | null> {
    void options;
    return this.nextPath;
  }

  /** Test helper: control the next save()/open() result (a path, or null to simulate cancel). */
  seed(path: string | null): void {
    this.nextPath = path;
  }
}
