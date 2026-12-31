import { describe, expect, it, vi } from 'vitest';
import { SharedSubscription } from '../lib/utils/sharedSubscription';

describe('SharedSubscription', () => {
  it('runs once for several holders and stops with the last', () => {
    const stop = vi.fn();
    const start = vi.fn((_interval: number) => stop);
    const shared = new SharedSubscription(start);
    const first = shared.hold(1000);
    const second = shared.hold(5000);
    expect(start).toHaveBeenCalledExactlyOnceWith(1000);

    first();
    first();
    expect(stop).not.toHaveBeenCalled();
    expect(shared.active).toBe(true);
    second();
    expect(stop).toHaveBeenCalledOnce();
    expect(shared.active).toBe(false);
  });

  it('ignores an old release after the work started again', () => {
    const stop = vi.fn();
    const shared = new SharedSubscription(() => stop);
    const old = shared.hold();
    old();
    const current = shared.hold();
    old();
    expect(shared.active).toBe(true);
    expect(stop).toHaveBeenCalledOnce();
    current();
    expect(stop).toHaveBeenCalledTimes(2);
  });
});
