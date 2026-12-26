import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { SessionStopStore } from '../lib/stores/sessionStop.svelte';
import type { AgentSession } from '../lib/models/types';

const session = (id: string, over: Partial<AgentSession> = {}) => ({
  id, tool_name: `Tool ${id}`, can_stop: true, stop_lease_id: `lease-${id}`, ...over,
}) as AgentSession;

describe('stopping an agent session (#566)', () => {
  beforeEach(() => { vi.useFakeTimers(); });
  afterEach(() => { vi.useRealTimers(); });

  it('keeps the second result for its full time', async () => {
    const store = new SessionStopStore({ stop: async () => undefined, forcedStop: () => false });
    await store.stop(session('a'));
    vi.advanceTimersByTime(4000);
    await store.stop(session('b'));
    vi.advanceTimersByTime(4000);
    expect(store.feedback).toBe('Sent graceful stop (SIGTERM) to Tool b.');
    vi.advanceTimersByTime(1000);
    expect(store.feedback).toBeNull();
  });

  it('reports a failed stop and sends each stop once', async () => {
    let fail!: (cause: Error) => void;
    const stop = vi.fn(() => new Promise<void>((_, reject) => { fail = reject; }));
    const store = new SessionStopStore({ stop, forcedStop: () => false });
    const first = store.stop(session('a'));
    await store.stop(session('a'));
    expect(store.isStopping('a')).toBe(true);
    expect(stop).toHaveBeenCalledTimes(1);
    expect(stop).toHaveBeenCalledWith('a', 'lease-a');
    fail(new Error('lease expired'));
    await first;
    expect(store.feedback).toBe('Stop failed: lease expired');
    expect(store.isStopping('a')).toBe(false);
  });

  it('refuses a session without a lease and leaves no timer behind', async () => {
    const stop = vi.fn(async () => undefined);
    const store = new SessionStopStore({ stop, forcedStop: () => true });
    await store.stop(session('a', { stop_lease_id: null }));
    expect(stop).not.toHaveBeenCalled();
    await store.stop(session('b'));
    expect(store.feedback).toContain('cannot be guaranteed graceful');
    store.dispose();
    expect(vi.getTimerCount()).toBe(0);
  });
});
