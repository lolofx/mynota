import { describeStorageScopeError } from './storage-scope-error';

const t = (key: string, params?: Record<string, unknown>): string =>
  `${key}|${String(params?.['path'])}|${String(params?.['allowed'])}`;

describe('describeStorageScopeError', () => {
  it('fills the rejected path and lists the allowed folders', () => {
    const text = describeStorageScopeError('D:\\stock|C:\\Users\\a\\mynota|C:\\Users\\a\\AppData\\Roaming\\app', t);
    expect(text).toBe(
      'settings.storage.outOfScope|D:\\stock|C:\\Users\\a\\mynota ; C:\\Users\\a\\AppData\\Roaming\\app',
    );
  });

  it('degrades to the raw message when the payload has no allowed folder', () => {
    expect(describeStorageScopeError('boom', t)).toBe('boom');
  });
});
