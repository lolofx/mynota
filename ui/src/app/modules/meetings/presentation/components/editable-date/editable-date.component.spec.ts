import { TestBed } from '@angular/core/testing';

import { EditableDateComponent, toLocalInputValue } from './editable-date.component';

describe('EditableDateComponent (A1)', () => {
  const create = () => {
    const fixture = TestBed.createComponent(EditableDateComponent);
    fixture.componentRef.setInput('value', new Date(2026, 11, 14, 10, 31));
    fixture.detectChanges();
    return fixture;
  };

  it('formats a date as the local value of a datetime-local input', () => {
    expect(toLocalInputValue(new Date(2026, 0, 5, 9, 4))).toBe('2026-01-05T09:04');
  });

  it('emits the new local date-time once, and nothing for an unchanged value', () => {
    const fixture = create();
    const emitted: string[] = [];
    fixture.componentInstance.dateChanged.subscribe((v) => emitted.push(v));

    fixture.nativeElement.querySelector('.date-trigger').click();
    fixture.detectChanges();
    const input = fixture.nativeElement.querySelector('.date-input') as HTMLInputElement;
    expect(input.value).toBe('2026-12-14T10:31');
    input.value = '2026-12-11T09:45';
    input.dispatchEvent(new Event('input'));
    input.dispatchEvent(new Event('blur'));
    fixture.detectChanges();

    expect(emitted).toEqual(['2026-12-11T09:45']);

    fixture.nativeElement.querySelector('.date-trigger').click();
    fixture.detectChanges();
    (fixture.nativeElement.querySelector('.date-input') as HTMLInputElement).dispatchEvent(new Event('blur'));
    expect(emitted).toEqual(['2026-12-11T09:45']);
  });
});
