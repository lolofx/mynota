type Translate = (key: string, params?: Record<string, unknown>) => string;

/**
 * Builds the translated refusal of a storage folder outside the readable
 * scope from the Rust payload `rejected|allowed1|allowed2…`. Falls back to
 * the raw message when the payload is not in that shape.
 */
export function describeStorageScopeError(message: string, t: Translate): string {
  const [path, ...allowed] = message.split('|');
  if (path === undefined || allowed.length === 0) {
    return message;
  }
  return t('settings.storage.outOfScope', { path, allowed: allowed.join(' ; ') });
}
