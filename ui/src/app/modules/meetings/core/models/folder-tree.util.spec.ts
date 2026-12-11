import { toFolderId } from './folder.model';
import type { Folder } from './folder.model';
import { folderPath, orderFolderTree } from './folder-tree.util';

const folder = (id: string, name: string, position: number, parentId?: string): Folder => ({
  id: toFolderId(id),
  name,
  createdAt: new Date(0),
  position,
  ...(parentId ? { parentId: toFolderId(parentId) } : {}),
});

describe('orderFolderTree', () => {
  it('puts each series right after its category, both in position order', () => {
    const folders = [
      folder('s2', 'Suivi', 5, 'c1'),
      folder('c2', 'Client', 1),
      folder('s1', 'Point', 2, 'c1'),
      folder('c1', 'Equipe', 0),
    ];

    const nodes = orderFolderTree(folders).map((n) => `${n.depth}:${n.folder.name}`);

    expect(nodes).toEqual(['0:Equipe', '1:Point', '1:Suivi', '0:Client']);
  });

  it('shows a series with an unknown category as a category', () => {
    const nodes = orderFolderTree([folder('s1', 'Orphan', 0, 'gone')]);

    expect(nodes).toEqual([{ folder: folder('s1', 'Orphan', 0, 'gone'), depth: 0 }]);
  });
});

describe('folderPath', () => {
  it('joins a series to its category', () => {
    const folders = [folder('c1', 'Equipe', 0), folder('s1', 'Point', 1, 'c1')];

    expect(folderPath(folders, folders[1]!)).toBe('Equipe / Point');
    expect(folderPath(folders, folders[0]!)).toBe('Equipe');
  });
});
