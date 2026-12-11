import { Injectable, inject } from '@angular/core';

import type { Folder, FolderId } from '../../core/models/folder.model';
import { FolderRepositoryPort } from '../../core/ports/folder-repository.port';

@Injectable()
export class CreateFolderUseCase {
  private readonly repository = inject(FolderRepositoryPort);

  async execute(name: string, parentId?: FolderId): Promise<Folder> {
    return parentId === undefined ? this.repository.create(name) : this.repository.create(name, parentId);
  }
}
