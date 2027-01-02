import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { AiProviderUsage, AiToolProfile, AiUsageSnapshot, ProviderId } from '../lib/models/types';
import { UsageStore, projectProviderSlots } from '../lib/stores/usage.svelte';
import { tauriConnectOpenRouter, tauriDisconnectAiProvider, tauriGetAiProviderDescriptors, tauriGetAiUsage } from '../lib/utils/tauri';
import { settingsStore } from '../lib/stores/settings.svelte';

vi.mock('../lib/utils/tauri', async (importOriginal) => {
  const actual = await importOriginal<typeof import('../lib/utils/tauri')>();
  return {
    ...actual,
    tauriGetAiUsage: vi.fn(),
    tauriGetAiProviderDescriptors: vi.fn(),
    tauriConnectOpenRouter: vi.fn(),
    tauriDisconnectAiProvider: vi.fn(),
    refusalForPreview: vi.fn(() => null),
  };
});

function provider(id: ProviderId, name: string): AiProviderUsage {
  return {
    id,
    name,
    installed: true,
    connected: false,
    auth_label: 'Account',
    status_message: 'Manual quota check.',
    support: 'manual',
    accounts: [],
    windows: [],
    summary: {
      lifetime_tokens: null,
      last_7d_tokens: null,
      peak_daily_tokens: null,
      current_streak_days: null,
      local_sessions: null,
      local_cost_usd: null,
      usage_usd: null,
      limit_remaining_usd: null,
    },
    action_url: null,
  };
}

describe('AI Accounts & Quota provider projection', () => {
  it('shows only selected providers in configured order', () => {
    const providers = [provider('codex', 'Codex'), provider('cursor', 'Cursor'), provider('grok-build', 'Grok Build')];

    expect(projectProviderSlots(providers, false, ['grok', 'cursor']).map((item) => item.id)).toEqual([
      'grok-build',
      'cursor',
    ]);
  });

  it('creates loading shells only for selected providers', () => {
    const projected = projectProviderSlots([], true, ['cursor', 'grok']);

    expect(projected.map((item) => item.id)).toEqual(['cursor', 'grok-build']);
    expect(projected.map((item) => item.name)).toEqual(['Cursor', 'Grok Build']);
  });
});

const AUTO_REFRESH_IDS: ProviderId[] = ['codex', 'claude', 'opencode', 'openrouter', 'antigravity'];

function autoSnapshot(fetchedAt: number): AiUsageSnapshot {
  return {
    fetched_at: fetchedAt,
    providers: AUTO_REFRESH_IDS.map((id) => provider(id, id)),
  };
}

describe('AI usage auto-refresh while visible', () => {
  beforeEach(() => {
    settingsStore.hasLoaded = true;
    settingsStore.isLoading = false;
    settingsStore.settings.ai_accounts_quota_providers = [...AUTO_REFRESH_IDS];
    vi.useFakeTimers();
    vi.setSystemTime(1000_000);
    vi.stubGlobal('document', Object.assign(new EventTarget(), { visibilityState: 'visible' }));
    vi.resetAllMocks();
    vi.mocked(tauriGetAiProviderDescriptors).mockResolvedValue([]);
    vi.mocked(tauriGetAiUsage).mockImplementation(async () =>
      autoSnapshot(Math.floor(Date.now() / 1000))
    );
  });
  afterEach(() => {
    vi.useRealTimers();
    vi.unstubAllGlobals();
  });

  it('refreshes once on subscribe when there is no snapshot', async () => {
    const store = new UsageStore();
    const stop = store.observeAutoRefresh();
    await vi.advanceTimersByTimeAsync(0);
    expect(tauriGetAiUsage).toHaveBeenCalledTimes(1);
    expect(store.snapshot?.providers.map((item) => item.id)).toEqual(AUTO_REFRESH_IDS);
    stop();
  });

  it('does not request providers from unconfirmed default settings', async () => {
    settingsStore.hasLoaded = false;
    const store = new UsageStore();
    await store.refresh();
    expect(tauriGetAiUsage).not.toHaveBeenCalled();
    expect(store.snapshot).toBeNull();
  });

  it('never shows an answer the settings no longer ask for, and asks again', async () => {
    const store = new UsageStore();
    const asked = collections();
    const pending = store.refresh();
    settingsStore.settings.ai_accounts_quota_providers = ['claude'];
    asked[0].emit(provider('claude', 'Claude Code'));
    asked[0].complete(autoSnapshot(1000));
    await vi.advanceTimersByTimeAsync(0);
    expect(store.snapshot).toBeNull();
    expect(store.isLoading).toBe(true);
    expect(asked).toHaveLength(2);
    asked[1].complete({ fetched_at: 1000, providers: [provider('claude', 'Claude Code')] });
    await pending;
    expect(store.snapshot?.providers.map(({ id }) => id)).toEqual(['claude']);
    expect(store.isLoading).toBe(false);
  });

  it('keeps an answer when a setting it does not depend on changes meanwhile', async () => {
    const store = new UsageStore();
    const asked = collections();
    const pending = store.refresh();
    settingsStore.revision++;
    settingsStore.settings.sidebar_collapsed = !settingsStore.settings.sidebar_collapsed;
    asked[0].complete(autoSnapshot(1000));
    await pending;
    expect(asked).toHaveLength(1);
    expect(store.snapshot?.providers).toHaveLength(AUTO_REFRESH_IDS.length);
  });

  it('revalidates when the TTL lapses while visible and stays quiet when fresh', async () => {
    const store = new UsageStore();
    store.snapshot = autoSnapshot(1000);
    const stop = store.observeAutoRefresh();
    await vi.advanceTimersByTimeAsync(0);
    expect(tauriGetAiUsage).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(60_000);
    expect(tauriGetAiUsage).toHaveBeenCalledTimes(1);
    await vi.advanceTimersByTimeAsync(30_000);
    expect(tauriGetAiUsage).toHaveBeenCalledTimes(1);
    stop();
  });

  it('pauses timers while hidden and revalidates immediately when visible', async () => {
    const page = Object.assign(new EventTarget(), { visibilityState: 'hidden' });
    vi.stubGlobal('document', page);
    const store = new UsageStore();
    store.snapshot = autoSnapshot(500);
    const stop = store.observeAutoRefresh();
    expect(vi.getTimerCount()).toBe(0);
    await vi.advanceTimersByTimeAsync(60_000);
    expect(tauriGetAiUsage).not.toHaveBeenCalled();
    page.visibilityState = 'visible';
    page.dispatchEvent(new Event('visibilitychange'));
    await vi.advanceTimersByTimeAsync(0);
    expect(tauriGetAiUsage).toHaveBeenCalledTimes(1);
    expect(vi.getTimerCount()).toBe(1);
    page.dispatchEvent(new Event('visibilitychange'));
    expect(vi.getTimerCount()).toBe(1);
    page.visibilityState = 'hidden';
    page.dispatchEvent(new Event('visibilitychange'));
    expect(vi.getTimerCount()).toBe(0);
    stop();
    page.visibilityState = 'visible';
    page.dispatchEvent(new Event('visibilitychange'));
    expect(vi.getTimerCount()).toBe(0);
    expect(tauriGetAiUsage).toHaveBeenCalledTimes(1);
  });

  it('leaves failed snapshots for an explicit manual retry', async () => {
    const store = new UsageStore();
    store.snapshot = autoSnapshot(500);
    store.error = 'Could not load AI usage';
    const stop = store.observeAutoRefresh();
    await vi.advanceTimersByTimeAsync(120_000);
    expect(tauriGetAiUsage).not.toHaveBeenCalled();
    stop();
  });

  it('marks streamed providers fresh independently while a slower provider is pending', async () => {
    const store = new UsageStore();
    store.snapshot = autoSnapshot(500);
    let emit!: (value: AiProviderUsage) => void;
    let complete!: (value: AiUsageSnapshot) => void;
    vi.mocked(tauriGetAiUsage).mockImplementation((_force, onProvider) => {
      emit = onProvider!;
      return new Promise(resolve => { complete = resolve; });
    });
    const pending = store.refresh();
    expect(store.isProviderUsageStale('codex')).toBe(true);
    emit(provider('codex', 'Codex'));
    expect(store.isProviderLoading('codex')).toBe(false);
    expect(store.isProviderUsageStale('codex')).toBe(false);
    expect(store.isProviderLoading('antigravity')).toBe(true);
    expect(store.isProviderUsageStale('antigravity')).toBe(true);
    expect(store.snapshot?.fetched_at).toBe(500);
    complete(autoSnapshot(1000));
    await pending;
    expect(store.isProviderUsageStale('antigravity')).toBe(false);
    await vi.advanceTimersByTimeAsync(300_001);
    expect(store.isProviderUsageStale('codex')).toBe(true);
  });

  it('hands on only what was read a moment ago to a page that asks no tool', async () => {
    const store = new UsageStore();
    expect(store.current()).toEqual({ providers: [], complete: false });
    await store.refresh();
    expect(store.current().providers.map(({ id }) => id)).toEqual(AUTO_REFRESH_IDS);
    expect(store.current().complete).toBe(true);
    settingsStore.settings.ai_accounts_quota_providers = ['codex'];
    expect(store.current().providers.map(({ id }) => id), 'a tool that was turned off').toEqual(['codex']);
    expect(store.current().complete).toBe(true);
    settingsStore.settings.ai_accounts_quota_providers = ['codex', 'cursor'];
    expect(store.current().providers.map(({ id }) => id), 'nobody asked the new one yet').toEqual(['codex']);
    expect(store.current().complete).toBe(false);
    settingsStore.settings.ai_accounts_quota_providers = ['codex'];
    vi.setSystemTime(1000_000 + 300_001);
    expect(store.current()).toEqual({ providers: [], complete: false });
  });

  it('retains only received provider freshness if aggregate collection fails', async () => {
    const store = new UsageStore();
    store.snapshot = autoSnapshot(500);
    vi.mocked(tauriGetAiUsage).mockImplementation(async (_force, onProvider) => {
      onProvider?.(provider('codex', 'Codex'));
      throw new Error('Collection interrupted');
    });
    await store.refresh();
    expect(store.error).toContain('Collection interrupted');
    expect(store.isProviderUsageStale('codex')).toBe(false);
    expect(store.isProviderUsageStale('antigravity')).toBe(true);
    await vi.advanceTimersByTimeAsync(300_001);
    expect(store.isProviderUsageStale('codex')).toBe(true);
  });

  it('shares one timer across subscribers and stops after the last dispose', async () => {
    const store = new UsageStore();
    store.snapshot = autoSnapshot(1000);
    const first = store.observeAutoRefresh();
    const second = store.observeAutoRefresh();
    expect(vi.getTimerCount()).toBe(1);
    await vi.advanceTimersByTimeAsync(60_000);
    expect(tauriGetAiUsage).toHaveBeenCalledTimes(1);
    first();
    first();
    expect(vi.getTimerCount()).toBe(1);
    second();
    expect(vi.getTimerCount()).toBe(0);
  });
});

/** Collections answered by hand, in the order the store asked for them. */
function collections() {
  const asked: { force: boolean; emit: (value: AiProviderUsage) => void; complete: (value: AiUsageSnapshot) => void; fail: (cause: Error) => void }[] = [];
  vi.mocked(tauriGetAiUsage).mockImplementation((force, onProvider) =>
    new Promise((resolve, reject) => { asked.push({ force: force ?? false, emit: onProvider!, complete: resolve, fail: reject }); }));
  return asked;
}

describe('accounts changed while usage is being read', () => {
  const profile = (folder: string, label?: string): AiToolProfile => ({ tool: 'claude', path: `/Users/me/${folder}`, ...(label ? { label } : {}) });
  const work = profile('.claude-work', 'Work');
  const client = profile('.claude-client', 'Client');
  const answer = (...labels: string[]): AiUsageSnapshot => ({
    fetched_at: Math.floor(Date.now() / 1000),
    providers: [{
      ...provider('claude', 'Claude Code'),
      accounts: labels.map((label) => ({ id: label.toLowerCase(), label, connected: true, collection_status: 'fresh', status_message: '', windows: [], subscription: null })),
    }],
  });
  const labels = (store: UsageStore) => store.snapshot?.providers[0].accounts.map(({ label }) => label);

  beforeEach(() => {
    vi.resetAllMocks();
    vi.mocked(tauriGetAiProviderDescriptors).mockResolvedValue([]);
    settingsStore.hasLoaded = true;
    settingsStore.isLoading = false;
    settingsStore.settings.ai_accounts_quota_providers = ['claude'];
    settingsStore.settings.ai_tool_profiles = [work, client];
  });
  afterEach(() => { settingsStore.settings.ai_tool_profiles = []; });

  /** A store that shows both accounts and is reading them again. */
  async function readingAgain() {
    const store = new UsageStore();
    const asked = collections();
    const first = store.refresh();
    asked[0].complete(answer('Work', 'Client'));
    await first;
    const pending = store.refresh(true);
    return { store, asked, pending };
  }

  it('has not read every account until a new one answered', async () => {
    const { store, asked, pending } = await readingAgain();
    expect(store.current().complete, 'the last answers still stand').toBe(true);
    settingsStore.settings.ai_tool_profiles = [work, client, profile('.claude-home', 'Home')];
    expect(store.current().complete).toBe(false);
    const changed = store.refreshAfterChange();
    asked[1].complete(answer('Work', 'Client'));
    await vi.waitFor(() => expect(asked).toHaveLength(3));
    expect(store.current().complete, 'that collection began before it').toBe(false);
    asked[2].complete(answer('Work', 'Client', 'Home'));
    await Promise.all([pending, changed]);
    expect(store.current().complete).toBe(true);
  });

  it('takes a removed account off at once, and the running answer does not bring it back', async () => {
    const { store, asked, pending } = await readingAgain();
    settingsStore.settings.ai_tool_profiles = [work];
    const changed = store.refreshAfterChange();
    expect(labels(store)).toEqual(['Work']);

    asked[1].emit(answer('Work', 'Client').providers[0]);
    expect(labels(store)).toEqual(['Work']);
    asked[1].complete(answer('Work', 'Client'));
    await vi.waitFor(() => expect(asked).toHaveLength(3));
    expect(labels(store)).toEqual(['Work']);
    expect(store.isLoading).toBe(true);
    expect(asked[2].force).toBe(true);

    asked[2].complete(answer('Work'));
    await Promise.all([pending, changed]);
    expect(labels(store)).toEqual(['Work']);
    expect(store.isLoading).toBe(false);
    expect(asked).toHaveLength(3);
  });

  it('shows a new name at once, and the running answer does not bring the old one back', async () => {
    const { store, asked, pending } = await readingAgain();
    settingsStore.settings.ai_tool_profiles = [work, { ...client, label: 'Acme' }];
    const changed = store.refreshAfterChange();
    expect(labels(store)).toEqual(['Work', 'Acme']);
    asked[1].complete(answer('Work', 'Client'));
    await vi.waitFor(() => expect(asked).toHaveLength(3));
    asked[2].complete(answer('Work', 'Acme'));
    await Promise.all([pending, changed]);
    expect(labels(store)).toEqual(['Work', 'Acme']);
  });

  it('takes a cleared name off at once as well', async () => {
    const { store, asked, pending } = await readingAgain();
    settingsStore.settings.ai_tool_profiles = [work, profile('.claude-client')];
    const changed = store.refreshAfterChange();
    expect(labels(store)).toEqual(['Work', '.claude-client']);
    asked[1].complete(answer('Work', 'Client'));
    await vi.waitFor(() => expect(asked).toHaveLength(3));
    asked[2].complete(answer('Work', 'Client'));
    await Promise.all([pending, changed]);
  });

  it('keeps what a half read row shows when it is only read again', async () => {
    const store = new UsageStore();
    const asked = collections();
    const pending = store.refresh();
    asked[0].emit(answer('Work').providers[0]);
    expect(labels(store)).toEqual(['Work']);
    void store.refreshIfStale();
    expect(labels(store)).toEqual(['Work']);
    asked[0].complete(answer('Work', 'Client'));
    await pending;
    expect(labels(store)).toEqual(['Work', 'Client']);
  });

  it('asks again when the running collection fails after the change', async () => {
    const { store, asked, pending } = await readingAgain();
    settingsStore.settings.ai_tool_profiles = [work];
    const changed = store.refreshAfterChange();
    asked[1].fail(new Error('Interrupted'));
    await vi.waitFor(() => expect(asked).toHaveLength(3));
    asked[2].complete(answer('Work'));
    await Promise.all([pending, changed]);
    expect(store.error).toBeNull();
    expect(labels(store)).toEqual(['Work']);
  });

  it('shows no extra account of a row that was only half read', async () => {
    const store = new UsageStore();
    const asked = collections();
    const pending = store.refresh();
    asked[0].emit(answer('Client').providers[0]);
    settingsStore.settings.ai_tool_profiles = [work];
    const changed = store.refreshAfterChange();
    // One account of two: which one is not known, so neither is shown.
    expect(labels(store)).toEqual([]);
    asked[0].complete(answer('Work', 'Client'));
    await vi.waitFor(() => expect(asked).toHaveLength(2));
    asked[1].complete(answer('Work'));
    await Promise.all([pending, changed]);
    expect(labels(store)).toEqual(['Work']);
  });

  it('does not wait for the reading to age when another window changed the accounts', async () => {
    const store = new UsageStore();
    const asked = collections();
    const first = store.refresh();
    asked[0].complete(answer('Work', 'Client'));
    await first;
    await store.refreshIfStale();
    expect(asked).toHaveLength(1);
    settingsStore.settings.ai_tool_profiles = [client];
    const again = store.refreshIfStale();
    expect(labels(store)).toEqual(['Client']);
    expect(asked).toHaveLength(2);
    expect(asked[1].force).toBe(false);
    asked[1].complete(answer('Client'));
    await again;
  });

  it('reads again after a sign-in that a running collection began before', async () => {
    const store = new UsageStore();
    const asked = collections();
    vi.mocked(tauriConnectOpenRouter).mockResolvedValue(undefined);
    const pending = store.refresh();
    const connected = store.connectOpenRouter();
    await vi.waitFor(() => expect(tauriConnectOpenRouter).toHaveBeenCalled());
    asked[0].complete(answer('Work', 'Client'));
    await vi.waitFor(() => expect(asked).toHaveLength(2));
    expect(store.openRouterAction?.kind).toBe('connecting');
    asked[1].complete(answer('Work', 'Client'));
    await Promise.all([pending, connected]);
    expect(store.openRouterAction).toBeNull();
  });

  it('keeps the reason when signing out failed, next to what was read after it', async () => {
    const store = new UsageStore();
    const asked = collections();
    vi.mocked(tauriDisconnectAiProvider).mockRejectedValue(new Error('Revocation failed'));
    const done = store.disconnectOpenRouter();
    await vi.waitFor(() => expect(asked).toHaveLength(1));
    asked[0].complete(answer('Work', 'Client'));
    await done;
    expect(store.error).toContain('Revocation failed');
  });
});

describe('provider descriptor registry integration', () => {
  it('loads provider descriptors and derives provider options', async () => {
    const store = new UsageStore();
    const mockDescriptors = [
      {
        id: 'codex' as ProviderId,
        display_name: 'Codex',
        scope: 'subscription' as const,
        credential_kind: 'oauth' as const,
        source_kind: 'live_quota' as const,
        supports_quick_panel: true,
        model_vendor: 'OpenAI',
        model_identity: null,
        description: 'ChatGPT OAuth',
        default_quota_provider: true,
      },
      {
        id: 'xai-api' as ProviderId,
        display_name: 'xAI API',
        scope: 'organization' as const,
        credential_kind: 'api_key' as const,
        source_kind: 'live_authoritative' as const,
        supports_quick_panel: false,
        model_vendor: 'xAI',
        model_identity: null,
        description: 'Official xAI API',
        default_quota_provider: false,
      },
    ];
    vi.mocked(tauriGetAiProviderDescriptors).mockResolvedValue(mockDescriptors);

    await store.loadDescriptors();
    expect(store.descriptors).toEqual(mockDescriptors);
    expect(store.quickPanelProviderOptions).toEqual([{ id: 'codex', label: 'Codex' }]);
    expect(store.accountProviderOptions).toEqual([
      { id: 'codex', label: 'Codex', description: 'ChatGPT OAuth' },
      { id: 'xai-api', label: 'xAI API', description: 'Official xAI API' },
    ]);
  });

  it('transparently matches grok-build when legacy grok ID is requested', () => {
    const providers = [provider('grok-build', 'Grok Build')];
    const projected = projectProviderSlots(providers, false, ['grok']);
    expect(projected.length).toBe(1);
    expect(projected[0].id).toBe('grok-build');
    expect(projected[0].name).toBe('Grok Build');
  });
});
