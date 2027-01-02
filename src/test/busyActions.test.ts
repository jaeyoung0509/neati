import { readFileSync } from 'node:fs';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { render } from 'svelte/server';
import AiUsageCards from '../lib/components/AiUsageCards.svelte';
import AwakeAppList from '../lib/components/AwakeAppList.svelte';
import AwakeView from '../routes/dashboard/AwakeView.svelte';
import { UsageStore } from '../lib/stores/usage.svelte';
import { AwakeStore, awakeStore } from '../lib/stores/awake.svelte';
import { OpenRow } from '../lib/utils/openRow.svelte';
import { SettingsStore, settingsStore } from '../lib/stores/settings.svelte';
import { OPENROUTER_SIGN_IN_TIMEOUT_SECONDS, openRouterWaitHint } from '../lib/utils/providerSignIn';
import {
  tauriConnectOpenRouter,
  tauriGetAwakeState,
  tauriSetManualAwake,
} from '../lib/utils/tauri';
import type { AiProviderUsage, AwakeState } from '../lib/models/types';
import { buttonTag, inputTags, isDisabled } from './fixtures/markup';

vi.mock('../lib/utils/tauri', async (importOriginal) => {
  const actual = await importOriginal<typeof import('../lib/utils/tauri')>();
  return {
    ...actual,
    tauriConnectOpenRouter: vi.fn(),
    tauriGetAwakeState: vi.fn(),
    tauriSetManualAwake: vi.fn(),
  };
});

const T0 = 1_800_000_000_000;

function deferred() {
  let resolve!: () => void;
  const promise = new Promise<void>((done) => { resolve = done; });
  return { promise, resolve };
}

const openRouter: AiProviderUsage = {
  id: 'openrouter',
  name: 'OpenRouter',
  installed: true,
  connected: false,
  auth_label: 'OAuth PKCE',
  status_message: 'Connect to read usage.',
  support: 'manual',
  accounts: [],
  windows: [],
  summary: {
    lifetime_tokens: null, last_7d_tokens: null, peak_daily_tokens: null, current_streak_days: null,
    local_sessions: null, local_cost_usd: null, usage_usd: null, limit_remaining_usd: null,
  },
  action_url: null,
};

// A browser OAuth wait and Keep Awake saves no longer look frozen (#491).
describe('OpenRouter sign-in wait', () => {
  afterEach(() => vi.useRealTimers());

  it('names the backend timeout it waits under', () => {
    const rust = readFileSync(new URL('../../src-tauri/src/ai_providers/openrouter.rs', import.meta.url), 'utf8');
    const seconds = Number(rust.match(/const OAUTH_TIMEOUT: Duration = Duration::from_secs\((\d+)\);/)?.[1]);
    expect(seconds).toBe(OPENROUTER_SIGN_IN_TIMEOUT_SECONDS);
    expect(openRouterWaitHint()).toBe('Finish sign-in in your browser. neati stops waiting after 3 min.');
  });

  it('ignores a second connect while the browser wait is open', async () => {
    vi.useFakeTimers();
    vi.setSystemTime(T0);
    const wait = deferred();
    vi.mocked(tauriConnectOpenRouter).mockReturnValue(wait.promise);
    const store = new UsageStore();
    const first = store.connectOpenRouter();
    expect(store.openRouterAction).toEqual({ kind: 'connecting', startedAt: T0 });
    await store.connectOpenRouter();
    await store.disconnectOpenRouter();
    expect(tauriConnectOpenRouter).toHaveBeenCalledTimes(1);
    wait.resolve();
    await first;
    expect(store.openRouterAction).toBeNull();
  });

  it('shows the wait with elapsed seconds and a disabled connect button', () => {
    vi.useFakeTimers();
    vi.setSystemTime(T0 + 12_000);
    const body = render(AiUsageCards, {
      props: {
        providers: [openRouter],
        openRouterAction: { kind: 'connecting', startedAt: T0 },
        onConnectOpenRouter: () => undefined,
      },
    }).body;
    expect(body).toContain('Waiting for OpenRouter…');
    expect(body).toContain('12 s');
    expect(body).toContain('neati stops waiting after 3 min.');
    const connect = buttonTag(body, 'Connect with OpenRouter');
    expect(isDisabled(connect)).toBe(true);
    expect(connect).toContain('aria-busy="true"');
    expect(body).toContain('Waiting for browser…');
  });

  it('shows no wait before connect is pressed', () => {
    const body = render(AiUsageCards, {
      props: { providers: [openRouter], openRouterAction: null, onConnectOpenRouter: () => undefined },
    }).body;
    expect(body).not.toContain('Waiting for OpenRouter…');
    expect(isDisabled(buttonTag(body, 'Connect with OpenRouter'))).toBe(false);
  });
});

const awakeIdle: AwakeState = {
  is_active: false, behavior: null, trigger: null, active_process_name: null, active_rule_id: null,
  manual_expires_at: null, active_rules_count: 0, power_source: 'ac', last_error: null, lid_ready: false, rule_evaluations: [],
  evaluation_health: { status: 'healthy', last_completed_at: null, last_failed_at: null, last_failure_reason: null },
};

describe('Keep Awake busy states', () => {
  beforeEach(() => {
    vi.mocked(tauriGetAwakeState).mockResolvedValue(awakeIdle);
  });
  afterEach(() => {
    vi.restoreAllMocks();
    awakeStore.pending = null;
    awakeStore.loadPhase = 'idle';
    awakeStore.readError = null;
    awakeStore.error = null;
    settingsStore.hasLoaded = false;
  });

  it('runs one manual change at a time', async () => {
    const start = deferred();
    vi.mocked(tauriSetManualAwake).mockReturnValue(start.promise);
    const store = new AwakeStore();
    const first = store.setManual(1800);
    expect(store.pending).toEqual({ kind: 'manual', durationSecs: 1800 });
    expect(store.isLoading).toBe(true);
    await store.setManual(3600);
    await store.disableManual();
    expect(tauriSetManualAwake).toHaveBeenCalledTimes(1);
    start.resolve();
    await first;
    expect(store.pending).toBeNull();
    expect(store.loadPhase).toBe('ready');
  });

  it('keeps every app that is switched while an earlier one still saves, and while the timer does', async () => {
    const before = settingsStore.settings;
    const first = deferred();
    const written: string[][] = [];
    const backend = new SettingsStore(async () => before, async (next) => {
      written.push(next.awake_rules.filter((rule) => rule.enabled).map((rule) => rule.id));
      if (written.length === 1) await first.promise;
    });
    await backend.load();
    vi.spyOn(settingsStore, 'save').mockImplementation(async (next) => {
      const saved = backend.save(next);
      settingsStore.settings = backend.settings;
      return saved;
    });
    const store = new AwakeStore();
    store.pending = { kind: 'manual', durationSecs: 3600 };
    const changes = [store.toggleRule('rule.codex'), store.toggleRule('rule.claude'), store.toggleRule('rule.codex')];
    expect(settingsStore.settings.awake_rules.filter((rule) => rule.enabled).map((rule) => rule.id)).toEqual(['rule.claude']);
    first.resolve();
    expect(await Promise.all(changes)).toEqual([true, true, true]);
    expect(written).toEqual([['rule.codex'], ['rule.codex', 'rule.claude'], ['rule.claude']]);
    settingsStore.settings = before;
  });

  it('keeps the first state read from reading as final', () => {
    awakeStore.loadPhase = 'idle';
    const body = render(AwakeView).body;
    expect(body).toContain('Reading what keeps this Mac awake.');
    expect(body).not.toContain('sleeps as usual');
    // The timer waits for the current state before it can start.
    expect(isDisabled(buttonTag(body, 'Start'))).toBe(true);

    awakeStore.loadPhase = 'ready';
    const ready = render(AwakeView).body;
    expect(ready).toContain('sleeps as usual');
    expect(ready).not.toContain('Reading what keeps this Mac awake.');
    expect(isDisabled(buttonTag(ready, 'Start'))).toBe(false);
  });

  it('keeps a failed first read apart from a failed change', async () => {
    vi.mocked(tauriGetAwakeState).mockRejectedValueOnce(new Error('power assertion query failed'));
    const store = new AwakeStore();
    await store.refresh();
    expect(store.loadPhase).toBe('error');
    expect(store.readError).toContain('power assertion query failed');
    expect(store.error).toBeNull();
    await store.refresh();
    expect(store.loadPhase).toBe('ready');
    expect(store.readError).toBeNull();

    awakeStore.loadPhase = 'error';
    awakeStore.readError = 'power assertion query failed';
    const body = render(AwakeView).body;
    expect(body).toContain('Keep awake state unknown');
    expect(body).toContain('power assertion query failed');
    expect(body).not.toContain('sleeps as usual');
  });

  it('waits with Start while a timer is being saved', () => {
    awakeStore.loadPhase = 'ready';
    awakeStore.pending = { kind: 'manual', durationSecs: 3600 };
    const start = buttonTag(render(AwakeView).body, 'Start');
    expect(isDisabled(start)).toBe(true);
    expect(start).toContain('aria-busy="true"');
  });

  it('locks the switches of the apps until settings load, and not while the timer saves', () => {
    const switches = () => inputTags(render(AwakeAppList, { props: { row: new OpenRow<'apps' | 'power' | 'list'>() } }).body, /^Keep awake for /);
    settingsStore.hasLoaded = false;
    expect(switches().length).toBeGreaterThan(0);
    expect(switches().every(isDisabled)).toBe(true);
    settingsStore.hasLoaded = true;
    awakeStore.pending = { kind: 'manual', durationSecs: 3600 };
    expect(switches().some(isDisabled)).toBe(false);
  });

  it('adds a picked app switched on, and turns on one that is listed instead of listing it twice', async () => {
    const before = settingsStore.settings;
    const save = vi.spyOn(settingsStore, 'save').mockImplementation(async (next) => {
      settingsStore.settings = { ...settingsStore.settings, ...next } as typeof settingsStore.settings;
      return true;
    });
    const store = new AwakeStore();
    const blender = { name: 'Blender', executable_pattern: 'Blender', path: '/Applications/Blender.app' };
    const count = before.awake_rules.length;
    await store.addApplication(blender);
    const added = settingsStore.settings.awake_rules.at(-1)!;
    expect(added).toMatchObject({ app_name: 'Blender', enabled: true, power_condition: 'ac_power_only', application: { path: blender.path } });
    await store.toggleRule(added.id);
    await store.addApplication(blender);
    expect(settingsStore.settings.awake_rules).toHaveLength(count + 1);
    expect(settingsStore.settings.awake_rules.at(-1)!.enabled).toBe(true);
    expect(save).toHaveBeenCalledTimes(3);

    // What is chosen next counts like the chosen ones, so the sentence stays true for all.
    await store.setPower('always');
    await store.switchOn(settingsStore.settings.awake_rules.find((rule) => rule.id === 'rule.codex')!);
    await store.addApplication({ name: 'Figma', executable_pattern: 'Figma', path: '/Applications/Figma.app' });
    const chosen = settingsStore.settings.awake_rules.filter((rule) => rule.enabled);
    expect(chosen.map((rule) => [rule.app_name, rule.power_condition])).toEqual([['Codex', 'always'], ['Blender', 'always'], ['Figma', 'always']]);
    expect(settingsStore.settings.awake_rules.find((rule) => rule.id === 'rule.claude')!.power_condition).toBe('ac_power_only');
    settingsStore.settings = before;
  });

  it('keeps the end of a running timer when the screen choice changes', async () => {
    const expiresAt = Math.floor(Date.now() / 1000) + 3600;
    const running: AwakeState = { ...awakeIdle, is_active: true, trigger: 'manual', behavior: 'prevent_system_sleep', manual_expires_at: expiresAt };
    vi.mocked(tauriGetAwakeState).mockResolvedValue(running);
    vi.mocked(tauriSetManualAwake).mockReset().mockResolvedValue(undefined);
    const save = vi.spyOn(settingsStore, 'save').mockResolvedValue(true);
    const store = new AwakeStore();
    await store.refresh();
    await store.setTimerBehavior('keep_display_awake');
    const [left, behavior] = vi.mocked(tauriSetManualAwake).mock.lastCall!;
    expect(left).toBeGreaterThan(3590);
    expect(left).toBeLessThanOrEqual(3600);
    expect(behavior).toBe('keep_display_awake');
    expect(save).toHaveBeenCalledWith({ awake_timer: { minutes: 60, behavior: 'keep_display_awake' } });
  });

  it('remembers the length of a timer that started, and not of one macOS refused', async () => {
    vi.mocked(tauriSetManualAwake).mockReset().mockResolvedValueOnce(undefined).mockResolvedValueOnce(undefined).mockRejectedValueOnce(new Error('refused'));
    const save = vi.spyOn(settingsStore, 'save').mockResolvedValue(true);
    const store = new AwakeStore();
    expect(await store.startTimer()).toBe(true);
    expect(tauriSetManualAwake).toHaveBeenLastCalledWith(3600, 'prevent_system_sleep');
    expect(save).not.toHaveBeenCalled();
    expect(await store.startTimer(null)).toBe(true);
    expect(tauriSetManualAwake).toHaveBeenLastCalledWith(null, 'prevent_system_sleep');
    expect(save).toHaveBeenLastCalledWith({ awake_timer: { minutes: null, behavior: 'prevent_system_sleep' } });
    expect(await store.startTimer(120)).toBe(false);
    expect(save).toHaveBeenCalledTimes(1);
    expect(store.error).toContain('refused');
  });
});
