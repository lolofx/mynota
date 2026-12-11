import { TestBed } from '@angular/core/testing';

import { MeetingTagsComponent } from './meeting-tags.component';

describe('MeetingTagsComponent', () => {
  const create = (tags: readonly string[] = ['equipe'], suggestions: readonly string[] = ['client-x']) => {
    const fixture = TestBed.createComponent(MeetingTagsComponent);
    fixture.componentRef.setInput('tags', tags);
    fixture.componentRef.setInput('suggestions', suggestions);
    const changes: (readonly string[])[] = [];
    fixture.componentInstance.tagsChanged.subscribe((value) => changes.push(value));
    fixture.detectChanges();
    return { fixture, changes, el: fixture.nativeElement as HTMLElement };
  };

  const type = (el: HTMLElement, value: string): HTMLInputElement => {
    const input = el.querySelector('.tag-input') as HTMLInputElement;
    input.value = value;
    input.dispatchEvent(new Event('input'));
    return input;
  };

  it('shows a chip per tag and offers the tags in use', () => {
    const { el } = create(['equipe', 'rh']);

    expect([...el.querySelectorAll('.chip-text')].map((c) => c.textContent)).toEqual(['equipe', 'rh']);
    expect([...el.querySelectorAll('option')].map((o) => o.getAttribute('value'))).toEqual(['client-x']);
  });

  it('adds typed tags on Enter, split on commas, # dropped', () => {
    const { el, changes } = create(['equipe']);

    const input = type(el, '#Client X, rh');
    input.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter' }));

    expect(changes).toEqual([['equipe', 'Client X', 'rh']]);
  });

  it('ignores a blank draft', () => {
    const { el, changes } = create();

    type(el, '  ').dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter' }));

    expect(changes).toEqual([]);
  });

  it('removes a tag with its cross', () => {
    const { el, changes } = create(['a', 'b']);

    (el.querySelectorAll('.chip-remove')[0] as HTMLButtonElement).click();

    expect(changes).toEqual([['b']]);
  });
});
