import { beforeEach, describe, expect, it, vi } from 'vitest';
import { render } from 'svelte/server';
import type { IdenticalGroup } from '../lib/models/types';

const bridge = vi.hoisted(() => ({ find: vi.fn(), cancel: vi.fn(), share: vi.fn() }));
vi.mock('../lib/utils/tauri', async (original) => ({
  ...(await original<object>()),
  tauriFindIdenticalFiles: bridge.find,
  tauriCancelIdenticalFiles: bridge.cancel,
  tauriShareIdenticalFiles: bridge.share,
}));

import IdenticalFilesView from '../routes/dashboard/IdenticalFilesView.svelte';
import { IdenticalFilesStore, identicalFilesStore } from '../lib/stores/identicalFiles.svelte';

const group = (id: string, copies = 2): IdenticalGroup =>
  ({ id, bytes: 1_000_000_000, saves: 1_000_000_000 * (copies - 1), copies: Array.from({ length: copies }, (_, index) => ({ name: id, folder: `~/${index}` })) });

beforeEach(() => {
  vi.resetAllMocks();
  identicalFilesStore.report = null;
  identicalFilesStore.summary = null;
  identicalFilesStore.asked = null;
});

describe('Identical files (#616)', () => {
  it('looks only when asked and says that nothing is deleted', () => {
    const { body } = render(IdenticalFilesView);
    expect(body).toContain('Keep every copy, store it once');
    expect(body).toContain('No file is deleted or moved.');
    expect(bridge.find).not.toHaveBeenCalled();
  });

  it('shares the groups it asked about, one at a time, and stops between them', async () => {
    const store = new IdenticalFilesStore();
    store.report = { groups: [group('a'), group('b', 3), group('c')], files: 9 };
    bridge.share.mockImplementation(async (id: string) => {
      if (id === 'a') return { shared: 1, saved: 1e9, kept: [] };
      void store.stop();
      return { shared: 1, saved: 0, kept: [{ copy: { name: 'b', folder: '~/2' }, reason: 'open', other: null }] };
    });
    store.ask(store.report.groups);
    expect(bridge.share).not.toHaveBeenCalled();
    await store.confirm();
    expect(bridge.share.mock.calls).toEqual([['a'], ['b']]);
    expect(store.summary).toMatchObject({ shared: 2, saved: 1e9, failed: [] });
    expect(store.report?.groups.map((row) => row.id)).toEqual(['c']);
    expect(bridge.cancel).not.toHaveBeenCalled();
    expect(store.busy).toBe(false);
  });

  it('names what stayed and never reports a gain that is not there', () => {
    identicalFilesStore.report = { groups: [], files: 10 };
    identicalFilesStore.summary = {
      shared: 0, saved: 0, failed: [],
      kept: [
        { copy: { name: 'film.mov', folder: '~' }, reason: 'changed', other: null },
        { copy: { name: 'song.wav', folder: '~' }, reason: 'beside', other: 'song (kept by neati).wav' },
      ],
    };
    const { body } = render(IdenticalFilesView);
    expect(body).toContain('Nothing was changed');
    expect(body).not.toContain('Nothing is stored twice');
    expect(body).toContain('film.mov');
    expect(body).toContain('It changed since neati looked');
    expect(body).toContain('the other one is “song (kept by neati).wav”');
    expect(body).not.toContain('which saves');
  });
});
