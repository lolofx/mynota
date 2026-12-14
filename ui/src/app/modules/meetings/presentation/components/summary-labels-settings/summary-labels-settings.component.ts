import { ChangeDetectionStrategy, Component, inject, signal } from '@angular/core';
import type { OnInit } from '@angular/core';
import { TranslocoPipe } from '@jsverse/transloco';

import { I18n } from '../../../../../i18n/i18n.service';
import { DEFAULT_LABEL_LANGUAGE, SummaryLabelsPort } from '../../../core/ports/summary-labels.port';
import type { LabelLanguageCode } from '../../../core/ports/summary-labels.port';

/**
 * Language of the fixed labels the summaries use (`Acté` / `Settled`,
 * `Qui :` / `Owner:`...). Independent of the summary language; French by
 * default. Renders nothing when the port is not provided.
 */
@Component({
  selector: 'app-summary-labels-settings',
  imports: [TranslocoPipe],
  changeDetection: ChangeDetectionStrategy.OnPush,
  templateUrl: './summary-labels-settings.component.html',
  styleUrl: './summary-labels-settings.component.scss',
})
export class SummaryLabelsSettingsComponent implements OnInit {
  private readonly port = inject(SummaryLabelsPort, { optional: true });
  private readonly i18n = inject(I18n);

  protected readonly available = this.port !== null;
  protected readonly code = signal<LabelLanguageCode>(DEFAULT_LABEL_LANGUAGE);
  protected readonly message = signal<{ readonly kind: 'ok' | 'error'; readonly text: string } | null>(null);

  async ngOnInit(): Promise<void> {
    if (this.port === null) {
      return;
    }
    try {
      this.code.set(await this.port.get());
    } catch {
      this.code.set(DEFAULT_LABEL_LANGUAGE);
    }
  }

  protected async onChange(event: Event): Promise<void> {
    if (this.port === null) {
      return;
    }
    const wanted: LabelLanguageCode = (event.target as HTMLSelectElement).value === 'en' ? 'en' : 'fr';
    try {
      await this.port.save(wanted);
      this.code.set(wanted);
      this.message.set({ kind: 'ok', text: this.i18n.t('settings.summaryLabels.saved') });
    } catch (error) {
      this.message.set({ kind: 'error', text: error instanceof Error ? error.message : String(error) });
    }
  }
}
