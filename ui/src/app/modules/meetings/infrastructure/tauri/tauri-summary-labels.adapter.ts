import { Injectable } from '@angular/core';

import { SummaryLabelsPort } from '../../core/ports/summary-labels.port';
import type { LabelLanguageCode } from '../../core/ports/summary-labels.port';
import { invokeCommand } from './ipc';

/** `SummaryLabelsPort` backed by the Tauri IPC command surface. */
@Injectable()
export class TauriSummaryLabelsAdapter extends SummaryLabelsPort {
  override async get(): Promise<LabelLanguageCode> {
    return (await invokeCommand('get_label_language', {})) === 'en' ? 'en' : 'fr';
  }

  override async save(code: LabelLanguageCode): Promise<void> {
    await invokeCommand('set_label_language', { code });
  }
}
