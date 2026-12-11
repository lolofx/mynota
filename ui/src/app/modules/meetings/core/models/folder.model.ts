export type FolderId = string & { readonly __brand: 'FolderId' };

export const toFolderId = (id: string): FolderId => id as FolderId;

export interface Folder {
  readonly id: FolderId;
  readonly name: string;
  readonly createdAt: Date;
  readonly position: number;
  /** The category this folder is a series of. Absent for a category (level 1 of the export folder tree). */
  readonly parentId?: FolderId;
}

export const withName = (folder: Folder, name: string): Folder => ({
  ...folder,
  name,
});
