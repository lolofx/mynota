import type { Folder, FolderId } from '../models/folder.model';

/**
 * Maps onto the frozen Rust commands list_folders, create_folder,
 * rename_folder and delete_folder.
 */
export abstract class FolderRepositoryPort {
  abstract list(): Promise<readonly Folder[]>;
  /** Creates a category, or a series of the category `parentId`. */
  abstract create(name: string, parentId?: FolderId): Promise<Folder>;
  abstract rename(id: FolderId, name: string): Promise<Folder>;
  abstract delete(id: FolderId): Promise<void>;
}
