import { ComponentFixture, TestBed } from '@angular/core/testing';

import type { ExportLink } from '../../../core/ports/export-folder.port';
import { ExportLinkStripComponent } from './export-link-strip.component';

describe('ExportLinkStripComponent', () => {
  let fixture: ComponentFixture<ExportLinkStripComponent>;

  function render(link: ExportLink | null, error: string | null = null): HTMLElement {
    fixture.componentRef.setInput('link', link);
    fixture.componentRef.setInput('error', error);
    fixture.detectChanges();
    return fixture.nativeElement as HTMLElement;
  }

  beforeEach(() => {
    fixture = TestBed.createComponent(ExportLinkStripComponent);
  });

  it('renders nothing while exporting is off or the state is unknown', () => {
    expect(render(null).querySelector('.export-link-strip')).toBeNull();
    expect(render({ state: 'noFolder', path: null }).querySelector('.export-link-strip')).toBeNull();
  });

  it('shows the linked file with relink and unlink', () => {
    const el = render({ state: 'linked', path: '/notes/a.md' });

    expect(el.querySelector('.path')?.textContent).toContain('/notes/a.md');
    expect(el.querySelector('.relink')).not.toBeNull();
    expect(el.querySelector('.unlink')).not.toBeNull();
    expect(el.querySelector('.recreate')).toBeNull();
  });

  it('a missing file offers relink, recreate and unlink and says so', () => {
    const el = render({ state: 'missing', path: null });

    expect(el.querySelector('.export-link-strip')?.classList).toContain('is-missing');
    expect(el.querySelector('.relink')).not.toBeNull();
    expect(el.querySelector('.recreate')).not.toBeNull();
    expect(el.querySelector('.unlink')).not.toBeNull();
  });

  it('emits one request per button', () => {
    const el = render({ state: 'missing', path: null });
    const seen: string[] = [];
    fixture.componentInstance.rescanRequested.subscribe(() => seen.push('rescan'));
    fixture.componentInstance.relinkRequested.subscribe(() => seen.push('relink'));
    fixture.componentInstance.recreateRequested.subscribe(() => seen.push('recreate'));
    fixture.componentInstance.unlinkRequested.subscribe(() => seen.push('unlink'));

    (el.querySelector('.rescan') as HTMLButtonElement).click();
    (el.querySelector('.relink') as HTMLButtonElement).click();
    (el.querySelector('.recreate') as HTMLButtonElement).click();
    (el.querySelector('.unlink') as HTMLButtonElement).click();

    expect(seen).toEqual(['rescan', 'relink', 'recreate', 'unlink']);
  });

  it('disables the buttons while busy and shows a failed action', () => {
    fixture.componentRef.setInput('busy', true);
    const el = render({ state: 'missing', path: null }, 'this file belongs to another meeting');

    expect((el.querySelector('.relink') as HTMLButtonElement).disabled).toBe(true);
    expect(el.querySelector('.error')?.textContent).toContain('another meeting');
  });

  it('says which zones were edited in the knowledge base and are left alone', () => {
    const el = render({
      state: 'linked',
      path: '/notes/a.md',
      unmarked: false,
      modified: ['block:summary', 'key:status'],
    });

    const banner = el.querySelector('.modified');
    expect(banner).not.toBeNull();
    expect(banner?.querySelectorAll('li').length).toBe(2);
    expect(el.querySelector('.unmarked')).toBeNull();
  });

  it('warns when the linked file lost its markers and is therefore left untouched', () => {
    const el = render({ state: 'linked', path: '/notes/a.md', unmarked: true, modified: [] });

    expect(el.querySelector('.unmarked')).not.toBeNull();
    expect(el.querySelector('.modified')).toBeNull();
  });

  it('says a file in the old format is left as it is', () => {
    const el = render({ state: 'linked', path: '/notes/a.md', unmarked: false, modified: [], legacy: true });

    expect(el.querySelector('.legacy')).not.toBeNull();
    expect(el.querySelector('.unmarked')).toBeNull();
  });

  it('names a summary block of the new format with its model', () => {
    const el = render({
      state: 'linked',
      path: '/notes/a.md',
      modified: ['block:summary:decisions', 'block:pasted:2', 'block:transcript:audio'],
    });

    expect(el.querySelectorAll('.modified li').length).toBe(3);
  });

  it('shows no warning for a file that is up to date', () => {
    const el = render({ state: 'linked', path: '/notes/a.md', unmarked: false, modified: [] });

    expect(el.querySelector('.modified')).toBeNull();
    expect(el.querySelector('.unmarked')).toBeNull();
  });
});
