import { TestBed } from '@angular/core/testing';

import { SummaryLabelsPort } from '../../../core/ports/summary-labels.port';
import type { LabelLanguageCode } from '../../../core/ports/summary-labels.port';
import { SummaryLabelsSettingsComponent } from './summary-labels-settings.component';

class FakePort extends SummaryLabelsPort {
  saved: LabelLanguageCode | null = null;
  saveError: Error | null = null;
  getError: Error | null = null;
  constructor(private stored: LabelLanguageCode = 'fr') {
    super();
  }
  override get(): Promise<LabelLanguageCode> {
    return this.getError ? Promise.reject(this.getError) : Promise.resolve(this.stored);
  }
  override save(code: LabelLanguageCode): Promise<void> {
    if (this.saveError) {
      return Promise.reject(this.saveError);
    }
    this.saved = code;
    return Promise.resolve();
  }
}

describe('SummaryLabelsSettingsComponent', () => {
  const create = async (port: SummaryLabelsPort | null) => {
    if (port) {
      TestBed.configureTestingModule({ providers: [{ provide: SummaryLabelsPort, useValue: port }] });
    }
    const fixture = TestBed.createComponent(SummaryLabelsSettingsComponent);
    fixture.detectChanges();
    await fixture.whenStable();
    fixture.detectChanges();
    return fixture;
  };
  const select = (f: { nativeElement: HTMLElement }) => f.nativeElement.querySelector('.labels-language') as HTMLSelectElement;
  const pick = async (f: Awaited<ReturnType<typeof create>>, value: string) => {
    const el = select(f);
    el.value = value;
    el.dispatchEvent(new Event('change'));
    await f.whenStable();
    f.detectChanges();
  };

  it('renders nothing when the port is not provided', async () => {
    const fixture = await create(null);

    expect(fixture.nativeElement.querySelector('.summary-labels')).toBeNull();
  });

  it('defaults to French', async () => {
    const fixture = await create(new FakePort());

    expect(select(fixture).value).toBe('fr');
  });

  it('shows the saved language', async () => {
    const fixture = await create(new FakePort('en'));

    expect(select(fixture).value).toBe('en');
  });

  it('falls back to French when the saved language cannot be read', async () => {
    const port = new FakePort('en');
    port.getError = new Error('boom');

    const fixture = await create(port);

    expect(select(fixture).value).toBe('fr');
  });

  it('saves the choice at once', async () => {
    const port = new FakePort();
    const fixture = await create(port);

    await pick(fixture, 'en');

    expect(port.saved).toBe('en');
    expect(fixture.nativeElement.querySelector('.message')).not.toBeNull();
  });

  it('shows the error and keeps the previous choice when saving fails', async () => {
    const port = new FakePort();
    port.saveError = new Error('disk full');
    const fixture = await create(port);

    await pick(fixture, 'en');

    expect(fixture.nativeElement.querySelector('.message.error')?.textContent).toContain('disk full');
    expect(port.saved).toBeNull();
  });
});
