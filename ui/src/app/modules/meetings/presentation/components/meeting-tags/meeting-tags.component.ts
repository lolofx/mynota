import { ChangeDetectionStrategy, Component, input, output, signal } from '@angular/core';
import { TranslocoPipe } from '@jsverse/transloco';

/**
 * The free tags of the open meeting (P4): removable chips and an input that
 * proposes the tags already in use. Dumb view: the backend normalizes the tags
 * (lowercase, dashes, no `#`), so the chips show what was stored.
 */
@Component({
  selector: 'app-meeting-tags',
  imports: [TranslocoPipe],
  changeDetection: ChangeDetectionStrategy.OnPush,
  templateUrl: './meeting-tags.component.html',
  styleUrl: './meeting-tags.component.scss',
})
export class MeetingTagsComponent {
  readonly tags = input<readonly string[]>([]);
  /** Every tag in use, offered while typing. */
  readonly suggestions = input<readonly string[]>([]);
  readonly error = input<string | null>(null);

  readonly tagsChanged = output<readonly string[]>();

  protected readonly draft = signal('');

  protected onInput(event: Event): void {
    this.draft.set((event.target as HTMLInputElement).value);
  }

  /** Adds the draft (several tags may be typed, separated by commas); a blank draft does nothing. */
  protected add(event: Event): void {
    event.preventDefault();
    const typed = this.draft()
      .split(',')
      .map((part) => part.trim().replace(/^#+/, ''))
      .filter((part) => part.length > 0);
    if (typed.length === 0) {
      return;
    }
    this.draft.set('');
    this.tagsChanged.emit([...this.tags(), ...typed]);
  }

  protected remove(tag: string): void {
    this.tagsChanged.emit(this.tags().filter((existing) => existing !== tag));
  }
}
