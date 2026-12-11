import type { Folder } from './folder.model';

/** A folder with its depth in the export folder tree: 0 for a category, 1 for a series. */
export interface FolderNode {
  readonly folder: Folder;
  readonly depth: 0 | 1;
}

const byPosition = (a: Folder, b: Folder): number => a.position - b.position;

/**
 * The folders in display order: each category (by `position`) followed by its
 * series. A series whose category is unknown is shown as a category rather than lost.
 */
export const orderFolderTree = (folders: readonly Folder[]): readonly FolderNode[] => {
  const ids = new Set(folders.map((folder) => folder.id));
  const isSeries = (folder: Folder): boolean => folder.parentId !== undefined && ids.has(folder.parentId);
  const out: FolderNode[] = [];
  for (const category of folders.filter((folder) => !isSeries(folder)).sort(byPosition)) {
    out.push({ folder: category, depth: 0 });
    for (const series of folders.filter((folder) => folder.parentId === category.id).sort(byPosition)) {
      out.push({ folder: series, depth: 1 });
    }
  }
  return out;
};

/** `Category / Series` for a series, the plain name for a category. */
export const folderPath = (folders: readonly Folder[], folder: Folder): string => {
  const parent = folder.parentId ? folders.find((candidate) => candidate.id === folder.parentId) : undefined;
  return parent ? `${parent.name} / ${folder.name}` : folder.name;
};
