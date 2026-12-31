import { vi } from 'vitest';

/** A page that can be hidden and shown; undo it with `vi.unstubAllGlobals()`. */
export function visiblePage(visibilityState: 'visible' | 'hidden' = 'visible') {
  const page = Object.assign(new EventTarget(), { visibilityState });
  vi.stubGlobal('document', page);
  return {
    show(next: 'visible' | 'hidden') {
      page.visibilityState = next;
      page.dispatchEvent(new Event('visibilitychange'));
    },
  };
}
