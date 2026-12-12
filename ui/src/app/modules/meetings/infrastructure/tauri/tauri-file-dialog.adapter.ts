import { Injectable } from '@angular/core';
import { homeDir, join } from '@tauri-apps/api/path';
import { open, save } from '@tauri-apps/plugin-dialog';

import type { FileDialogFilter } from '../../core/ports/file-dialog.port';
import { FileDialogPort } from '../../core/ports/file-dialog.port';

/**
 * The second (and last) file in `ui/src` allowed to import a Tauri
 * package directly, alongside `ipc.ts`. The dialog plugin's JS client
 * (`@tauri-apps/plugin-dialog`) issues its own `invoke()` call under the
 * hood, entirely separate from this module's `ipc.ts` command surface, so
 * it cannot be routed through {@link invokeCommand}.
 */
@Injectable()
export class TauriFileDialogAdapter extends FileDialogPort {
  override async save(suggestedName: string, extension: string): Promise<string | null> {
    return save({
      defaultPath: `${suggestedName}.${extension}`,
      filters: [{ name: extension.toUpperCase(), extensions: [extension] }],
    });
  }

  override async open(filters: readonly FileDialogFilter[], startIn?: string): Promise<string | null> {
    const result = await open({
      ...(startIn ? { defaultPath: startIn } : {}),
      multiple: false,
      directory: false,
      filters: filters.map((filter) => ({ name: filter.name, extensions: [...filter.extensions] })),
    });
    return Array.isArray(result) ? (result[0] ?? null) : result;
  }

  override async selectDirectory(options?: { readonly startInMynotaFolder?: boolean }): Promise<string | null> {
    const startIn = options?.startInMynotaFolder === true ? { defaultPath: await join(await homeDir(), 'mynota') } : {};
    const result = await open({ multiple: false, directory: true, ...startIn });
    return Array.isArray(result) ? (result[0] ?? null) : result;
  }
}
