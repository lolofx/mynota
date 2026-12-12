export interface FileDialogFilter {
  readonly name: string;
  readonly extensions: readonly string[];
}

/**
 * Maps onto the native OS save/open dialogs (backed by the
 * `tauri-plugin-dialog` crate). Both `save()` and `open()` return the
 * chosen absolute path, or `null` when the user cancels the dialog — never
 * throws for a cancellation.
 */
export abstract class FileDialogPort {
  abstract save(suggestedName: string, extension: string): Promise<string | null>;
  /** `startIn`: folder the dialog opens on. */
  abstract open(filters: readonly FileDialogFilter[], startIn?: string): Promise<string | null>;
  /**
   * Maps onto the native OS directory picker (the dialog plugin's open
   * entry with directory selection enabled). Returns the chosen absolute
   * directory path, or `null` when the user cancels — never throws for a
   * cancellation. `startInMynotaFolder` opens the picker on `~/mynota`.
   */
  abstract selectDirectory(options?: { readonly startInMynotaFolder?: boolean }): Promise<string | null>;
}
