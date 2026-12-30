import { beforeEach, describe, expect, it, vi } from 'vitest';
import { render } from 'svelte/server';
import type { ToolReport, ToolUpdate } from '../lib/models/types';

const bridge = vi.hoisted(() => ({ check: vi.fn(), upgrade: vi.fn(), unneeded: vi.fn(), toolchains: vi.fn(), remove: vi.fn() }));
vi.mock('../lib/utils/tauri', async (original) => ({
  ...(await original<object>()),
  tauriCheckDeveloperTools: bridge.check,
  tauriUpgradeDeveloperTool: bridge.upgrade,
  tauriRemoveUnneededTools: bridge.unneeded,
  tauriGetRustToolchains: bridge.toolchains,
  tauriRemoveRustToolchain: bridge.remove,
}));

import DeveloperToolsView from '../routes/dashboard/DeveloperToolsView.svelte';
import { DeveloperToolsStore, developerToolsStore } from '../lib/stores/developerTools.svelte';
import { toolchainFacts, toolchainName } from '../lib/utils/developerTools';

const tool = (name: string, asked_for = true): ToolUpdate => ({ id: name, name, installed: '1', newer: '2', asked_for });
const report = (updates: ToolUpdate[], rest: Partial<ToolReport> = {}): ToolReport =>
  ({ homebrew: true, refreshed: true, updates, pinned: 0, unneeded: null, ...rest });

beforeEach(() => {
  vi.resetAllMocks();
  developerToolsStore.report = null;
  developerToolsStore.asked = null;
});

describe('Developer tools (#614)', () => {
  it('asks Homebrew only when told to', () => {
    const { body } = render(DeveloperToolsView);
    expect(body).toContain('Are your command-line tools up to date?');
    expect(body).toContain('changes nothing yet');
    expect(bridge.check).not.toHaveBeenCalled();
  });

  it('puts what the person installed first and folds the parts', () => {
    developerToolsStore.report = report([tool('git'), tool('abseil', false)], {
      pinned: 1, unneeded: { id: 'u', tools: [{ name: 'icu4c@74', bytes: 1_000_000 }] },
    });
    const { body } = render(DeveloperToolsView);
    expect(body).toContain('1 of your tools has an update');
    expect(body.indexOf('git')).toBeLessThan(body.indexOf('Parts they use'));
    expect(body).toContain('1 part nothing needs any more');
    expect(body).toContain('1 pinned by you stays as it is.');
  });

  it('updates one after another, keeps a failure beside its tool and can stop', async () => {
    const store = new DeveloperToolsStore();
    const tools = [tool('a'), tool('b'), tool('c')];
    store.report = report(tools);
    bridge.upgrade.mockImplementation(async (id: string) => {
      if (id === 'a') throw 'Homebrew stopped: no network';
      store.stop();
      return '2';
    });
    store.ask({ kind: 'update', tools });
    await store.confirm();

    expect(bridge.upgrade.mock.calls).toEqual([['a'], ['b']]);
    expect(store.failures).toEqual({ a: 'Homebrew stopped: no network' });
    expect(store.updated).toBe(1);
    expect(store.report?.updates.map((row) => row.id)).toEqual(['a', 'c']);
    expect(store.busy).toBe(false);
  });

  it('removes exactly the list or the version it asked about', async () => {
    const store = new DeveloperToolsStore();
    const list = { id: 'list-1', tools: [{ name: 'x', bytes: 1 }] };
    store.report = report([], { unneeded: list });
    bridge.unneeded.mockRejectedValueOnce('This list is out of date. Check again.').mockResolvedValueOnce(null);
    store.ask({ kind: 'unneeded', list });
    await store.confirm();
    expect(store.askedError).toContain('out of date');
    await store.confirm();
    expect(bridge.unneeded.mock.calls).toEqual([['list-1'], ['list-1']]);
    expect(store.report?.unneeded).toBeNull();

    const free = { id: 'r1', name: '1.94.0-aarch64-apple-darwin', bytes: 5, used_by: { kind: 'free' } as const };
    store.toolchains = [free];
    store.ask({ kind: 'toolchain', toolchain: free });
    await store.confirm();
    expect(bridge.remove).toHaveBeenCalledWith('r1');
    expect(store.toolchains).toEqual([]);
  });

  it('says who asks for a Rust version and claims no more than it looked at', () => {
    expect(toolchainName('1.94.0-aarch64-apple-darwin')).toBe('1.94.0');
    expect(toolchainName('1.89.0-sbpf-solana-v1.52')).toBe('1.89.0-sbpf-solana-v1.52');
    const facts = (used_by: Parameters<typeof toolchainFacts>[0]['used_by']) => toolchainFacts({ id: '', name: '', bytes: 0, used_by });
    expect(facts({ kind: 'project', name: 'shop' })).toBe('shop asks for it');
    expect(facts({ kind: 'free' })).toBe('No project in your saved folders asks for it');
  });
});
