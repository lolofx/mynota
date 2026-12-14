import { TestBed } from '@angular/core/testing';

import { installTauriInternalsStub, uninstallTauriInternalsStub } from './testing/tauri-internals.stub';
import { TauriSummaryLabelsAdapter } from './tauri-summary-labels.adapter';

describe('TauriSummaryLabelsAdapter', () => {
  let adapter: TauriSummaryLabelsAdapter;

  beforeEach(() => {
    TestBed.configureTestingModule({ providers: [TauriSummaryLabelsAdapter] });
    adapter = TestBed.inject(TauriSummaryLabelsAdapter);
  });

  afterEach(() => uninstallTauriInternalsStub());

  it('get() reads the saved language and falls back to French on anything else', async () => {
    let command: string | undefined;
    installTauriInternalsStub((cmd) => {
      command = cmd;
      return 'en';
    });
    expect(await adapter.get()).toBe('en');
    expect(command).toBe('get_label_language');

    installTauriInternalsStub(() => 'de');
    expect(await adapter.get()).toBe('fr');
  });

  it('save() sends the code', async () => {
    let seen: { command: string; args: unknown } | undefined;
    installTauriInternalsStub((cmd, args) => {
      seen = { command: cmd, args };
      return null;
    });

    await adapter.save('en');

    expect(seen?.command).toBe('set_label_language');
    expect(seen?.args).toEqual({ code: 'en' });
  });
});
