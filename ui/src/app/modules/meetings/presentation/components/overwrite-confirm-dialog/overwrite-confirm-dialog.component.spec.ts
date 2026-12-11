import { TestBed } from '@angular/core/testing';
import { describe, expect, it } from 'vitest';

import type { OverwriteKind } from '../../../application/facades/overwrite-confirmation';
import { OverwriteConfirmDialogComponent } from './overwrite-confirm-dialog.component';

describe('OverwriteConfirmDialogComponent', () => {
  const create = (kind: OverwriteKind | null) => {
    const fixture = TestBed.createComponent(OverwriteConfirmDialogComponent);
    fixture.componentRef.setInput('kind', kind);
    fixture.detectChanges();
    return fixture;
  };

  it('renders nothing while nothing is pending', () => {
    expect(create(null).nativeElement.querySelector('.overwrite-dialog')).toBeNull();
  });

  it('says what the transcript replacement would lose', () => {
    const body = create('transcript').nativeElement.querySelector('#overwrite-body');
    expect(body.textContent).toContain('transcript');
    expect(body.textContent).toContain('.md');
  });

  it('says what the summary replacement would lose', () => {
    const body = create('summary').nativeElement.querySelector('#overwrite-body');
    expect(body.textContent).toContain('summary');
  });

  it('emits confirmed or cancelled from its two buttons, and cancelled on Escape', () => {
    const fixture = create('transcript');
    const events: string[] = [];
    fixture.componentInstance.confirmed.subscribe(() => events.push('confirmed'));
    fixture.componentInstance.cancelled.subscribe(() => events.push('cancelled'));

    fixture.nativeElement.querySelector('.confirm').click();
    fixture.nativeElement.querySelector('.cancel').click();
    document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }));

    expect(events).toEqual(['confirmed', 'cancelled', 'cancelled']);
  });
});
