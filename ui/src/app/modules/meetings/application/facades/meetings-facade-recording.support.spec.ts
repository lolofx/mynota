import { toFolderId } from '../../core/models/folder.model';
import type { Folder } from '../../core/models/folder.model';
import { proposedTitle } from './meetings-facade-recording.support';

const folder = (id: string, name: string, parentId?: string): Folder => ({
  id: toFolderId(id),
  name,
  createdAt: new Date(0),
  position: 0,
  ...(parentId ? { parentId: toFolderId(parentId) } : {}),
});

describe('proposedTitle', () => {
  const folders = [folder('c1', 'Equipe'), folder('s1', 'Point hebdo', 'c1')];
  const now = new Date(2026, 11, 3, 14, 0);

  it('names a meeting of a series after the series and the date', () => {
    expect(proposedTitle(folders, toFolderId('s1'), now)).toBe('Point hebdo 2026-12-03');
  });

  it('leaves the title to the backend for a category, no folder or an unknown folder', () => {
    expect(proposedTitle(folders, toFolderId('c1'), now)).toBe('');
    expect(proposedTitle(folders, null, now)).toBe('');
    expect(proposedTitle(folders, toFolderId('gone'), now)).toBe('');
  });
});
