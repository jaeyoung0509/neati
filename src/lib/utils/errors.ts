/**
 * Text for something that was thrown. A `catch` variable is `unknown`: the
 * native bridge throws an `Error`, browser failures do too, and a rejected
 * promise can carry anything.
 *
 * Returns the bare message, without the "Error: " a plain `String(error)` adds
 * (#553), or `fallback` when nothing usable was thrown.
 */
export function describeError(error: unknown, fallback = ''): string {
  if (error === null || error === undefined) return fallback;
  if (typeof error !== 'object') return String(error) || fallback;
  const message = (error as { message?: unknown }).message;
  if (typeof message === 'string') return message || fallback;
  return fallback || String(error);
}
