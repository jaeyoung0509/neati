import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { render } from 'svelte/server';
import StartupItemsView from '../routes/dashboard/StartupItemsView.svelte';
import { createStartupItemsMock } from '../lib/api/mocks/apps';
import type { StartupItem } from '../lib/models/types';
import { StartupItemsStore, startupItemsStore } from '../lib/stores/startupItems.svelte';
import { startupFacts } from '../lib/utils/startupItems';
import * as ipc from '../lib/utils/tauri';

const text = (html: string) => html.replace(/<!--.*?-->/g, '').replace(/<[^>]+>/g, ' ').replace(/\s+/g, ' ');

function reset() {
  Object.assign(startupItemsStore, { inventory: null, phase: 'idle', reading: false, error: null, note: null, changing: null, asked: null, removing: false, removeError: null });
}
beforeEach(reset);
afterEach(() => { reset(); vi.restoreAllMocks(); });

async function loaded(store: StartupItemsStore): Promise<StartupItem[]> {
  const mock = createStartupItemsMock();
  vi.spyOn(ipc, 'tauriGetStartupItems').mockImplementation(() => mock.list());
  await store.load();
  return store.inventory!.items;
}
const named = (items: StartupItem[], id: string) => items.find((item) => item.id === id)!;

describe('what opens at login (#611)', () => {
  it('has a switch only for what neati may change', async () => {
    await loaded(startupItemsStore);
    const { body } = render(StartupItemsView);
    const page = text(body);
    expect(page).toContain('5 things start by themselves');
    expect(body.match(/type="checkbox"/g)).toHaveLength(5);
    expect(body).toContain('Remove what Old Sync left behind');
    expect(body).not.toContain('AlDente starts by itself');
    expect(page).toContain('listed only there');
  });

  it('tells two entries of one app apart by their own names', async () => {
    const items = await loaded(new StartupItemsStore());
    expect(startupFacts(named(items, 'startup-nxkey-user'), items)).toBe('Off · RaonSecure Co., Ltd. · com.raon.touchen.UserAgent');
    expect(startupFacts(named(items, 'startup-delfino'), items)).toBe('Running now · WIZVERA Co., Ltd.');
    expect(startupFacts(named(items, 'startup-old'), items)).toBe('Its program is gone');
  });

  it('puts a switch back when macOS keeps the item off, and says where to allow it', async () => {
    const store = new StartupItemsStore();
    const item = named(await loaded(store), 'startup-nxkey-user');
    vi.spyOn(ipc, 'tauriSetStartupItemEnabled').mockImplementation(async () => {
      expect(store.shownOn(item)).toBe(true);
      return { ...item, state: 'not_loaded' };
    });
    await store.setEnabled(item, true);
    expect(store.shownOn(named(store.inventory!.items, item.id))).toBe(false);
    expect(store.note).toMatchObject({ inSystemSettings: true });
  });

  it('changes nothing on screen when macOS refuses', async () => {
    const store = new StartupItemsStore();
    const item = named(await loaded(store), 'startup-delfino');
    vi.spyOn(ipc, 'tauriSetStartupItemEnabled').mockRejectedValue(new Error('macOS did not let neati turn this off.'));
    await store.setEnabled(item, false);
    expect(store.error).toBe('macOS did not let neati turn this off.');
    expect(store.shownOn(item)).toBe(true);
  });

  it('removes a leftover only after the question, and exactly that one', async () => {
    const store = new StartupItemsStore();
    const item = named(await loaded(store), 'startup-old');
    const remove = vi.spyOn(ipc, 'tauriRemoveStartupLeftover').mockResolvedValue();
    await store.remove();
    expect(remove).not.toHaveBeenCalled();
    store.askToRemove(item);
    await store.remove();
    expect(remove).toHaveBeenCalledExactlyOnceWith('startup-old');
    expect(store.inventory!.items.some((row) => row.id === 'startup-old')).toBe(false);
  });
});
