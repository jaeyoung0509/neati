// @vitest-environment jsdom
import { afterEach, describe, expect, it, vi } from 'vitest';
import { createValueMotion, figureBetween } from '../lib/utils/valueMotion';
import { observeMotion } from '../lib/utils/motionVisibility';

afterEach(() => { vi.restoreAllMocks(); vi.unstubAllGlobals(); vi.useRealTimers(); });

describe('counting numbers (#579)', () => {
  /** A clock and a frame queue the test turns by hand. */
  function counter(intro = false) {
    let time = 0;
    let next: FrameRequestCallback | null = null;
    vi.stubGlobal('requestAnimationFrame', (step: FrameRequestCallback) => { next = step; return 1; });
    vi.stubGlobal('cancelAnimationFrame', () => { next = null; });
    const shown: (string | null)[] = [];
    const motion = createValueMotion((passing) => shown.push(passing), { intro, now: () => time });
    return {
      shown,
      motion,
      wait: (ms: number) => { time += ms; },
      frame: (ms: number) => { time += ms; const step = next; next = null; step?.(time); },
      running: () => next !== null,
    };
  }

  it('changes a live reading in place, however long it keeps changing (#568)', () => {
    const { motion, shown, wait } = counter();
    motion.update('30%', true);
    for (const reading of ['31%', '29%', '33%', '35%']) {
      wait(3_000);
      motion.update(reading, true);
    }
    expect(shown).toEqual([]);
  });

  it('counts to a value that changed after standing still, and ends on the caller\'s own text', () => {
    const { motion, shown, wait, frame, running } = counter();
    motion.update('1.8 GB', true);
    wait(60_000);
    motion.update('2.8 GB', true);
    expect(shown[0]).toBe('1.8 GB');
    frame(100);
    const passing = shown.at(-1)!;
    expect(passing).toMatch(/^2\.\d GB$/);
    frame(2_000);
    expect(shown.at(-1)).toBeNull();
    expect(running()).toBe(false);
  });

  it('stops at once when motion is no longer allowed', () => {
    const { motion, shown, wait, running } = counter();
    motion.update('10', true);
    wait(60_000);
    motion.update('20', true);
    expect(running()).toBe(true);
    motion.update('20', false);
    expect(running()).toBe(false);
    expect(shown.at(-1)).toBeNull();
  });

  it('counts a first reading up only where the page asks for it', () => {
    const plain = counter();
    plain.motion.update('9.7 GB', true);
    expect(plain.running()).toBe(false);
    const intro = counter(true);
    intro.motion.update('9.7 GB', true);
    expect(intro.running()).toBe(true);
  });

  it('never counts while hidden, and never between two different kinds of figure', () => {
    const { motion, shown, wait, running } = counter();
    motion.update('11.7 GB', false);
    wait(60_000);
    motion.update('12.0 GB', false);
    motion.update('12.0 GB', true);
    wait(60_000);
    motion.update('Unavailable', true);
    expect(shown).toEqual([]);
    expect(running()).toBe(false);
    expect(figureBetween('3 of 5', '4 of 5', 0.5)).toBeNull();
    expect(figureBetween('40%', '12 GB', 0.5)).toBeNull();
    expect(figureBetween('900 MB', '1.1 GB', 1)).toBe('1.1 GB');
  });
});

describe('subscriber-owned motion visibility', () => {
  it('shares observation, pauses on preferences/visibility, and releases the last subscriber', () => {
    vi.useFakeTimers();
    let hidden = false;
    vi.spyOn(document, 'hidden', 'get').mockImplementation(() => hidden);
    const media = new Map<string, { matches: boolean; callback?: () => void; removeEventListener: ReturnType<typeof vi.fn> }>();
    vi.stubGlobal('matchMedia', (query: string) => {
      const item = { matches: false, callback: undefined as (() => void) | undefined, addEventListener: vi.fn((_type, callback) => { item.callback = callback; }), removeEventListener: vi.fn() };
      media.set(query, item);
      return item;
    });
    let sendEntries: IntersectionObserverCallback;
    const unobserve = vi.fn();
    const disconnect = vi.fn();
    const construction = vi.fn(function(callback: IntersectionObserverCallback) {
      sendEntries = callback;
      return { observe: vi.fn(), unobserve, disconnect };
    });
    vi.stubGlobal('IntersectionObserver', construction);
    const first = document.createElement('span');
    const second = document.createElement('svg');
    const firstUpdates = vi.fn();
    const secondUpdates = vi.fn();
    const stopFirst = observeMotion(first, firstUpdates);
    const stopSecond = observeMotion(second, secondUpdates);
    expect(construction).toHaveBeenCalledOnce();
    expect(firstUpdates).toHaveBeenLastCalledWith(false);
    sendEntries!([first, second].map(target => ({ target, isIntersecting: true, boundingClientRect: new DOMRect(), intersectionRect: new DOMRect(), intersectionRatio: 1, rootBounds: null, time: 0 })), {} as IntersectionObserver);
    expect(firstUpdates).toHaveBeenLastCalledWith(true);
    const reduced = media.get('(prefers-reduced-motion: reduce)')!;
    reduced.matches = true;
    reduced.callback!();
    expect(secondUpdates).toHaveBeenLastCalledWith(false);
    reduced.matches = false;
    const reducedTransparency = media.get('(prefers-reduced-transparency: reduce)')!;
    reducedTransparency.matches = true;
    reducedTransparency.callback!();
    expect(firstUpdates).toHaveBeenLastCalledWith(false);
    expect(secondUpdates).toHaveBeenLastCalledWith(false);
    reducedTransparency.matches = false;
    reducedTransparency.callback!();
    expect(firstUpdates).toHaveBeenLastCalledWith(true);
    sendEntries!([{ target: first, isIntersecting: false, boundingClientRect: new DOMRect(), intersectionRect: new DOMRect(), intersectionRatio: 0, rootBounds: null, time: 1 }], {} as IntersectionObserver);
    expect(firstUpdates).toHaveBeenLastCalledWith(false);
    expect(secondUpdates).toHaveBeenLastCalledWith(true);
    hidden = true;
    document.dispatchEvent(new Event('visibilitychange'));
    expect(firstUpdates).toHaveBeenLastCalledWith(false);
    hidden = false;
    document.dispatchEvent(new Event('visibilitychange'));
    expect(secondUpdates).toHaveBeenLastCalledWith(true);
    expect(firstUpdates).toHaveBeenLastCalledWith(false);
    stopFirst(); stopFirst();
    expect(unobserve).toHaveBeenCalledTimes(1);
    expect(disconnect).not.toHaveBeenCalled();
    stopSecond();
    expect(disconnect).toHaveBeenCalledOnce();
    for (const item of media.values()) expect(item.removeEventListener).toHaveBeenCalledOnce();
    expect(vi.getTimerCount()).toBe(0);
  });
});
