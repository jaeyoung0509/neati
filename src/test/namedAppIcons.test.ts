import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

type Store = typeof import('../lib/stores/namedAppIcons');
const ask = vi.fn<(apps: string[][]) => Promise<(string | null)[]>>();
vi.mock('../lib/utils/tauri', () => ({ tauriFindAppIcons: (apps: string[][]) => ask(apps) }));

let store: Store;
beforeEach(async () => {
  vi.resetModules();
  ask.mockReset().mockImplementation(async (apps) => apps.map(([name]) => (name.startsWith('No') ? null : `icon of ${name}`)));
  store = await import('../lib/stores/namedAppIcons');
});
afterEach(() => { vi.unstubAllGlobals(); });

describe('icons of the apps in a list (#643)', () => {
  it('asks once for all rows that come near the screen together', async () => {
    const found = await Promise.all(['Orca', 'Spotify', 'Orca', 'Nothing'].map((name) => store.readAppIcon(name)));
    expect(found).toEqual(['icon of Orca', 'icon of Spotify', 'icon of Orca', null]);
    expect(ask.mock.calls).toEqual([[[['Orca'], ['Spotify'], ['Nothing']]]]);
    // What is known, also that there is none, is not asked again.
    expect(store.knownAppIcon('Nothing')).toBeNull();
    expect(store.knownAppIcon('Somebody')).toBeUndefined();
    await store.readAppIcon('Orca');
    expect(ask).toHaveBeenCalledOnce();
  });

  it('stays within what one call may ask', async () => {
    await Promise.all(Array.from({ length: store.MOST_APPS * 2 + 1 }, (_, index) => store.readAppIcon(`App ${index}`)));
    expect(ask.mock.calls.map(([apps]) => apps.length)).toEqual([store.MOST_APPS, store.MOST_APPS, 1]);
    expect(store.iconQuestion([null, 'a', 'a', '', undefined, 'b\nc', 'x'.repeat(101), 'd', 'e', 'f', 'g'])).toBe('a\nd\ne\nf');
    expect(store.iconQuestion([null, ''])).toBe('');
    expect(store.knownAppIcon('')).toBeNull();
  });

  it('keeps a bounded number of icons', async () => {
    for (let from = 0; from < store.MOST_KEPT + 10; from += 10) {
      await Promise.all(Array.from({ length: 10 }, (_, index) => store.readAppIcon(`App ${from + index}`)));
    }
    expect(store.knownAppIcon('App 0')).toBeUndefined();
    expect(store.knownAppIcon(`App ${store.MOST_KEPT + 9}`)).toBe(`icon of App ${store.MOST_KEPT + 9}`);
  });

  it('shows the mark after a failure and asks again later', async () => {
    ask.mockRejectedValueOnce(new Error('busy'));
    expect(await store.readAppIcon('Orca')).toBeNull();
    expect(store.knownAppIcon('Orca')).toBeUndefined();
    expect(await store.readAppIcon('Orca')).toBe('icon of Orca');
  });
});

describe('a picture is read only near the screen (#643)', () => {
  it('waits for the row, calls once and shares one observer', async () => {
    const watched = new Set<Element>();
    let made = 0;
    let report: (entries: { target: Element; isIntersecting: boolean }[]) => void = () => {};
    vi.stubGlobal('IntersectionObserver', class {
      constructor(callback: typeof report) { made += 1; report = callback; }
      observe(node: Element) { watched.add(node); }
      unobserve(node: Element) { watched.delete(node); }
    });
    const { whenNear } = await import('../lib/utils/nearScreen');
    const [first, second] = [{}, {}] as Element[];
    const seen = vi.fn();
    whenNear(first, () => seen('first'));
    const stop = whenNear(second, () => seen('second'));
    expect(seen).not.toHaveBeenCalled();
    report([{ target: first, isIntersecting: false }, { target: second, isIntersecting: false }]);
    expect(seen).not.toHaveBeenCalled();
    report([{ target: first, isIntersecting: true }]);
    report([{ target: first, isIntersecting: true }]);
    expect(seen.mock.calls).toEqual([['first']]);
    stop();
    report([{ target: second, isIntersecting: true }]);
    expect(seen).toHaveBeenCalledOnce();
    expect(watched.size).toBe(0);
    expect(made).toBe(1);
  });
});
