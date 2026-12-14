import { ChangeDetectionStrategy, Component, input, output, signal } from '@angular/core';
import { TranslocoPipe } from '@jsverse/transloco';

/** `YYYY-MM-DDThh:mm` of `date` on the user's clock, the value format of `<input type="datetime-local">`. */
export const toLocalInputValue = (date: Date): string => {
  const pad = (n: number): string => String(n).padStart(2, '0');
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}T${pad(date.getHours())}:${pad(date.getMinutes())}`;
};

/**
 * The date and time of a meeting that was not recorded live (A1): a small
 * button next to the heading date opens a date-time input; a valid, changed
 * value is emitted as `YYYY-MM-DDThh:mm` on the user's clock. Injects nothing.
 */
@Component({
  selector: 'app-editable-date',
  imports: [TranslocoPipe],
  changeDetection: ChangeDetectionStrategy.OnPush,
  template: `
    @if (editing()) {
      <input
        type="datetime-local"
        class="date-input"
        [attr.aria-label]="'meetings.editDate' | transloco"
        [value]="draft()"
        (input)="onInput($event)"
        (keydown.enter)="commit()"
        (keydown.escape)="editing.set(false)"
        (blur)="commit()"
      />
    } @else {
      <button type="button" class="date-trigger" [attr.aria-label]="'meetings.editDate' | transloco" (click)="begin()">✎</button>
    }
  `,
  styles: `
    :host { display: inline-block; }
    .date-trigger { border: none; background: transparent; cursor: pointer; color: inherit; opacity: 0.6; }
    .date-trigger:hover, .date-trigger:focus-visible { opacity: 1; }
  `,
})
export class EditableDateComponent {
  readonly value = input.required<Date>();
  readonly dateChanged = output<string>();

  protected readonly editing = signal(false);
  protected readonly draft = signal('');

  protected begin(): void {
    this.draft.set(toLocalInputValue(this.value()));
    this.editing.set(true);
  }

  protected onInput(event: Event): void {
    this.draft.set((event.target as HTMLInputElement).value);
  }

  protected commit(): void {
    if (!this.editing()) {
      return;
    }
    this.editing.set(false);
    const next = this.draft();
    if (next.length >= 16 && next !== toLocalInputValue(this.value())) {
      this.dateChanged.emit(next);
    }
  }
}
