import { describe, expect, it, vi } from 'vitest';
import { UpdateStore } from '../lib/stores/updates.svelte';
import { updateStatusCopy } from '../lib/utils/updateCopy';
import type { UpdateCheck } from '../lib/models/types';

const available: UpdateCheck = {
  status: 'available',
  current_version: '0.3.110',
  version: '0.3.111',
  notes: 'Fixes',
  published_at: '2026-11-22T00:00:00Z',
};

describe('UpdateStore', () => {
  it('makes no request at launch unless the person opted in', async () => {
    const check = vi.fn(async () => available);
    const store = new UpdateStore(check, vi.fn());
    await store.checkOnLaunch(false);
    expect(check).not.toHaveBeenCalled();
  });

  it('runs the opted-in launch check once per window', async () => {
    const check = vi.fn(async () => available);
    const store = new UpdateStore(check, vi.fn());
    await store.checkOnLaunch(true);
    await store.checkOnLaunch(true);
    expect(check).toHaveBeenCalledOnce();
    expect(store.available?.version).toBe('0.3.111');
  });

  it('installs only the version it was shown', async () => {
    const install = vi.fn(async () => {});
    const store = new UpdateStore(async () => available, install);
    await store.installAvailable();
    expect(install).not.toHaveBeenCalled();
    await store.checkNow();
    await store.installAvailable();
    expect(install).toHaveBeenCalledWith('0.3.111');
  });

  it('checks a long-shown update again and never installs a different one unasked', async () => {
    vi.useFakeTimers();
    try {
      const install = vi.fn(async () => {});
      let found: UpdateCheck = available;
      const check = vi.fn(async () => found);
      const store = new UpdateStore(check, install);
      await store.checkNow();
      vi.advanceTimersByTime(26 * 60_000);
      await store.installAvailable();
      expect(check).toHaveBeenCalledTimes(2);
      expect(install).toHaveBeenCalledWith('0.3.111');

      found = { ...available, version: '0.3.112' };
      vi.advanceTimersByTime(26 * 60_000);
      await store.installAvailable();
      expect(install).toHaveBeenCalledOnce();
      expect(store.available?.version).toBe('0.3.112');
    } finally {
      vi.useRealTimers();
    }
  });

  it('keeps a failed install visible and returns to idle', async () => {
    const store = new UpdateStore(async () => available, async () => { throw new Error('signature mismatch'); });
    await store.checkNow();
    await store.installAvailable();
    expect(store.error).toContain('signature mismatch');
    expect(store.phase).toBe('idle');
  });

  describe('after a failed install', () => {
    /** What the backend does: a checked update can be installed once. */
    function backend() {
      let checked: string | null = null;
      let offered: UpdateCheck = available;
      let broken = true;
      const installed: string[] = [];
      const check = vi.fn(async () => {
        checked = offered.status === 'available' ? offered.version : null;
        return offered;
      });
      const install = vi.fn(async (version: string) => {
        if (checked !== version) throw new Error('Check for updates before installing.');
        checked = null;
        if (broken) throw new Error('The download stopped.');
        installed.push(version);
      });
      return {
        check, install, installed,
        offer: (next: UpdateCheck) => { offered = next; },
        mend: () => { broken = false; },
      };
    }

    async function failedOnce() {
      const tool = backend();
      const store = new UpdateStore(tool.check, tool.install);
      await store.checkNow();
      await store.installAvailable();
      expect(store.error).toBe('The download stopped.');
      expect(store.available?.version).toBe('0.3.111');
      tool.mend();
      return { tool, store };
    }

    it('checks again and installs the same version on the next try', async () => {
      const { tool, store } = await failedOnce();
      await store.installAvailable();
      expect(tool.check).toHaveBeenCalledTimes(2);
      expect(tool.installed).toEqual(['0.3.111']);
      expect(store.error).toBe('');
    });

    it('shows a newer version instead of installing it unasked', async () => {
      const { tool, store } = await failedOnce();
      tool.offer({ ...available, version: '0.3.112' });
      await store.installAvailable();
      expect(tool.installed).toEqual([]);
      expect(store.available?.version).toBe('0.3.112');
      await store.installAvailable();
      expect(tool.installed).toEqual(['0.3.112']);
      expect(tool.check).toHaveBeenCalledTimes(2);
    });

    it('keeps the update and says why when it cannot be checked again', async () => {
      const { tool, store } = await failedOnce();
      tool.offer({ status: 'failed', message: 'Could not reach the release manifest.' });
      await store.installAvailable();
      expect(tool.install).toHaveBeenCalledOnce();
      expect(store.error).toBe('Could not reach the release manifest.');
      expect(store.available?.version).toBe('0.3.111');
      // Back online, the same button works.
      tool.offer(available);
      await store.installAvailable();
      expect(tool.installed).toEqual(['0.3.111']);
    });
  });

  it('reports a thrown check as a failed result instead of a stale one', async () => {
    const store = new UpdateStore(async () => { throw new Error('offline'); }, vi.fn());
    await store.checkNow();
    expect(store.result).toEqual({ status: 'failed', message: 'offline' });
  });
});

describe('updateStatusCopy', () => {
  it('words each backend outcome without inventing reasons', () => {
    expect(updateStatusCopy(null)).toBe('');
    expect(updateStatusCopy({ status: 'up_to_date', current_version: '0.3.110' })).toContain('newest');
    expect(updateStatusCopy(available)).toContain('0.3.111');
    expect(updateStatusCopy({ status: 'unavailable', reason: 'No key' })).toBe('No key');
    expect(updateStatusCopy({ status: 'failed', message: 'Offline' })).toBe('Offline');
  });
});
