import type { Signal } from '@angular/core';
import { DestroyRef, computed, effect, inject, untracked } from '@angular/core';
import { fromEvent } from 'rxjs';

import { ExportFolderFacade } from '../../../application/facades/export-folder.facade';
import { MeetingNotesFacade } from '../../../application/facades/meeting-notes.facade';
import { ExternalSummariesFacade } from '../../../application/facades/external-summaries.facade';
import { MeetingsFacade } from '../../../application/facades/meetings.facade';
import type { InitialExportProgress } from '../../../core/ports/export-folder.port';
import { FileDialogPort } from '../../../core/ports/file-dialog.port';

/**
 * Reads the exported .md back into the open meeting when it is opened and
 * whenever the window gets the focus back (P3): the knowledge base may have
 * corrected it meanwhile. Reloads only when the backend says something
 * changed, and re-reads what the reload does not carry (notes, pasted
 * summaries, link state). Facades are optional like the other shell wiring.
 */
export function createExportSyncControls(facade: MeetingsFacade): void {
  const exportFolder = inject(ExportFolderFacade, { optional: true });
  const notes = inject(MeetingNotesFacade, { optional: true });
  const pasted = inject(ExternalSummariesFacade, { optional: true });
  const destroyRef = inject(DestroyRef);
  const selection = facade as Partial<Pick<MeetingsFacade, 'selectedMeeting' | 'reloadFromExport' | 'refreshTree'>>;
  const selectedId = computed(() => selection.selectedMeeting?.()?.id ?? null);

  const sync = async (id: string | null): Promise<void> => {
    if (id === null || exportFolder === null || selection.reloadFromExport === undefined) {
      return;
    }
    if (!(await exportFolder.syncFromExport(id))) {
      return;
    }
    await selection.reloadFromExport(id as Parameters<NonNullable<typeof selection.reloadFromExport>>[0]);
    await Promise.all([exportFolder.refreshLink(id), notes?.refresh(), pasted?.load(id)]);
  };

  effect(() => {
    const id = selectedId();
    exportFolder?.folder();
    untracked(() => void sync(id));
  });

  // A11: once the folder is known, read it into the app (moved files, notes
  // written elsewhere, another PC's meetings), then show what came in.
  let folderRead = false;
  effect(() => {
    const folder = exportFolder?.folder();
    if (!folder || folderRead || exportFolder === null) {
      return;
    }
    folderRead = true;
    untracked(() => void exportFolder.rescan(null).then(() => selection.refreshTree?.()));
  });

  const onReturn = (): void => {
    void selection.refreshTree?.();
    void sync(untracked(selectedId));
  };
  const subscriptions = [
    fromEvent(window, 'focus').subscribe(onReturn),
    fromEvent(document, 'visibilitychange').subscribe(() => {
      if (document.visibilityState === 'visible') {
        onReturn();
      }
    }),
  ];
  destroyRef.onDestroy(() => subscriptions.forEach((subscription) => subscription.unsubscribe()));
}

/** Export-folder dialog wiring (Q15), grouped so `MeetingsShellPage` stays under the `max-lines` cap. */
export interface ExportGateControls {
  readonly folder: Signal<string | null | undefined>;
  readonly busy: Signal<boolean>;
  readonly error: Signal<string | null>;
  readonly progress: Signal<InitialExportProgress | null>;
  readonly onChoose: () => void;
  readonly onClose: () => void;
}

/** Loads the folder at boot (starting the first export when due) and wires the blocking dialog. */
export function createExportGateControls(): ExportGateControls {
  const exportFolder = inject(ExportFolderFacade, { optional: true });
  const fileDialog = inject(FileDialogPort, { optional: true });
  void exportFolder?.init();
  return {
    folder: computed(() => exportFolder?.folder()),
    busy: computed(() => exportFolder?.working() ?? false),
    error: computed(() => exportFolder?.error() ?? null),
    progress: computed(() => exportFolder?.progress() ?? null),
    onChoose: () => {
      if (fileDialog === null || exportFolder === null || exportFolder.working()) {
        return;
      }
      void (async () => {
        const directory = await fileDialog.selectDirectory();
        if (directory !== null) {
          await exportFolder.choose(directory);
        }
      })();
    },
    onClose: () => exportFolder?.dismissProgress(),
  };
}
