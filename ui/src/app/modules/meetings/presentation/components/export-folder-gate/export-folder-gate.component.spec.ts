import { TestBed } from '@angular/core/testing';
import { describe, expect, it } from 'vitest';

import type { InitialExportProgress } from '../../../core/ports/export-folder.port';
import { ExportFolderGateComponent } from './export-folder-gate.component';

const progress = (patch: Partial<InitialExportProgress>): InitialExportProgress => ({
  running: true,
  total: 4,
  done: 1,
  failed: [],
  finished: false,
  ...patch,
});

describe('ExportFolderGateComponent', () => {
  const create = (inputs: Record<string, unknown>) => {
    const fixture = TestBed.createComponent(ExportFolderGateComponent);
    for (const [name, value] of Object.entries(inputs)) {
      fixture.componentRef.setInput(name, value);
    }
    fixture.detectChanges();
    return fixture;
  };
  const dialog = (root: HTMLElement) => root.querySelector('.gate-dialog');

  it('shows nothing while the folder is still loading', () => {
    expect(dialog(create({ folder: undefined }).nativeElement)).toBeNull();
  });

  it('blocks with a folder request while no folder is set, and emits the choose request', () => {
    const fixture = create({ folder: null });
    const events: string[] = [];
    fixture.componentInstance.chooseRequested.subscribe(() => events.push('choose'));

    expect(dialog(fixture.nativeElement)?.getAttribute('role')).toBe('alertdialog');
    fixture.nativeElement.querySelector('.choose').click();

    expect(events).toEqual(['choose']);
  });

  it('shows the export error of a refused folder in the request', () => {
    const fixture = create({ folder: null, error: 'unusable' });
    expect(fixture.nativeElement.querySelector('.error').textContent).toContain('unusable');
  });

  it('shows done / total while the first export runs, without a close button', () => {
    const fixture = create({ folder: '/notes', progress: progress({ done: 1, total: 4 }) });

    expect(fixture.nativeElement.querySelector('.count').textContent).toContain('1 / 4');
    expect(fixture.nativeElement.querySelector('.close')).toBeNull();
  });

  it('lists the failures with title and message once finished, and can be closed', () => {
    const fixture = create({
      folder: '/notes',
      progress: progress({ done: 4, finished: true, failed: [{ title: 'Weekly', message: 'disk full' }] }),
    });
    const closed: string[] = [];
    fixture.componentInstance.closeRequested.subscribe(() => closed.push('close'));

    const item = fixture.nativeElement.querySelector('.failures li');
    expect(item.textContent).toContain('Weekly');
    expect(item.textContent).toContain('disk full');
    fixture.nativeElement.querySelector('.close').click();
    expect(closed).toEqual(['close']);
  });

  it('shows nothing once a folder is set and no export is being followed', () => {
    expect(dialog(create({ folder: '/notes', progress: null }).nativeElement)).toBeNull();
  });
});
