import { beforeEach, describe, expect, it, vi } from 'vitest';
import { render } from 'svelte/server';
import type { ClaudeVersion, ClaudeVersionUse, ToolReport, ToolUpdate } from '../lib/models/types';

const bridge = vi.hoisted(() => ({ check: vi.fn(), upgrade: vi.fn(), unneeded: vi.fn(), toolchains: vi.fn(), remove: vi.fn(), claude: vi.fn() }));
vi.mock('../lib/utils/tauri', async (original) => ({
  ...(await original<object>()),
  tauriCheckDeveloperTools: bridge.check,
  tauriUpgradeDeveloperTool: bridge.upgrade,
  tauriRemoveUnneededTools: bridge.unneeded,
  tauriGetRustToolchains: bridge.toolchains,
  tauriRemoveRustToolchain: bridge.remove,
  tauriRemoveClaudeVersion: bridge.claude,
}));

import DeveloperToolsView from '../routes/dashboard/DeveloperToolsView.svelte';
import { DeveloperToolsStore, developerToolsStore } from '../lib/stores/developerTools.svelte';
import { toolchainFacts, toolchainName } from '../lib/utils/developerTools';
import { loadToolLogos, toolLogoArt } from '../lib/utils/toolLogos';

const tool = (name: string, asked_for = true): ToolUpdate => ({ id: name, name, installed: '1', newer: '2', asked_for });
const report = (updates: ToolUpdate[], rest: Partial<ToolReport> = {}): ToolReport =>
  ({ homebrew: true, refreshed: true, updates, pinned: 0, unneeded: null, ...rest });

beforeEach(() => {
  vi.resetAllMocks();
  developerToolsStore.report = null;
  developerToolsStore.asked = null;
  developerToolsStore.claudeVersions = [];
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

  it('shows the mark of a tool that comes from somebody else\'s list (#643)', async () => {
    developerToolsStore.report = report([tool('anomalyco/tap/opencode')]);
    void render(DeveloperToolsView).body;
    await loadToolLogos();
    await new Promise((settle) => setTimeout(settle, 0));
    expect(render(DeveloperToolsView).body).toContain(`d="${toolLogoArt('opencode')!.path}"`);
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

  it('offers only old Claude Code versions, and a failure leaves the rest of the question (#635)', async () => {
    const version = (id: string, used_by: ClaudeVersionUse): ClaudeVersion => ({ id, version: id, bytes: 1_000_000, used_by });
    const all = [version('3.0.0', 'newest'), version('2.9.0', 'current'), version('2.8.0', 'running'), version('1.1.0', 'free'), version('1.0.0', 'free')];
    developerToolsStore.claudeVersions = all;
    const { body } = render(DeveloperToolsView);
    expect(body.match(/aria-label="Remove Claude Code /g)).toHaveLength(2);
    expect(body).toContain('The one you use');

    const store = new DeveloperToolsStore();
    store.claudeVersions = all;
    bridge.claude.mockResolvedValueOnce(undefined).mockRejectedValueOnce('1.0.0 is in use now, so it stays.');
    store.ask({ kind: 'claude', versions: all.slice(3) });
    await store.confirm();
    expect(bridge.claude.mock.calls).toEqual([['1.1.0'], ['1.0.0']]);
    expect(store.askedError).toContain('in use now');
    expect(store.asked).toMatchObject({ kind: 'claude', versions: [{ id: '1.0.0' }] });
    expect(store.claudeVersions.map((row) => row.id)).toEqual(['3.0.0', '2.9.0', '2.8.0', '1.0.0']);
  });

  it('says who asks for a Rust version and claims no more than it looked at', () => {
    expect(toolchainName('1.94.0-aarch64-apple-darwin')).toBe('1.94.0');
    expect(toolchainName('1.89.0-sbpf-solana-v1.52')).toBe('1.89.0-sbpf-solana-v1.52');
    const facts = (used_by: Parameters<typeof toolchainFacts>[0]['used_by']) => toolchainFacts({ id: '', name: '', bytes: 0, used_by });
    expect(facts({ kind: 'project', name: 'shop' })).toBe('shop asks for it');
    expect(facts({ kind: 'free' })).toBe('No project in your saved folders asks for it');
  });
});
