import { describeError } from '../utils/errors';
import type { AiProviderUsage, AiToolProfile, AiUsageSnapshot, ProviderDescriptor, ProviderId } from '../models/types';
import {
  refusalForPreview,
  tauriConnectOpenRouter,
  tauriDisconnectAiProvider,
  tauriGetAiProviderDescriptors,
  tauriGetAiUsage,
} from '../utils/tauri';
import { settingsStore } from './settings.svelte';
import { observeWhileVisible } from '../utils/visiblePolling';
import { loadFailed, loadStarted, type LoadPhase } from '../utils/loadPhase';
import type { OpenRouterAction } from '../utils/providerSignIn';
import { SharedSubscription } from '../utils/sharedSubscription';
import { hasProfile, savedAccounts } from '../utils/aiToolProfiles';

const USAGE_CACHE_TTL_MS = 60_000;
const USAGE_RECHECK_INTERVAL_MS = 10_000;
const USAGE_DISPLAY_MAX_AGE_MS = 300_000;

const PROVIDER_SHELLS: readonly AiProviderUsage[] = [
  providerShell('codex', 'Codex', 'ChatGPT OAuth'),
  providerShell('claude', 'Claude Code', 'Claude.ai OAuth'),
  providerShell('opencode', 'OpenCode', 'Local providers'),
  providerShell('openrouter', 'OpenRouter', 'OAuth PKCE'),
  providerShell('antigravity', 'Antigravity', 'Google OAuth'),
  providerShell('cursor', 'Cursor', 'Cursor account'),
  providerShell('grok-build', 'Grok Build', 'xAI account'),
  providerShell('xai-api', 'xAI API', 'API Key'),
  providerShell('openai-api', 'OpenAI API', 'API Key'),
  providerShell('anthropic-api', 'Anthropic API', 'API Key'),
  providerShell('muse-code', 'Muse Code', 'Meta CLI'),
  providerShell('meta-model-api', 'Meta Model API', 'API Key'),
  providerShell('mistral-api', 'Mistral API', 'API Key'),
  providerShell('fireworks-api', 'Fireworks API', 'API Key'),
];

function providerShell(id: ProviderId, name: string, authLabel: string): AiProviderUsage {
  return {
    id,
    name,
    installed: false,
    connected: false,
    auth_label: authLabel,
    status_message: 'Loading usage metadata…',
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

/** Settings from an older version still say `grok`. */
const currentId = (id: ProviderId | string): ProviderId => (id === 'grok' ? 'grok-build' : id as ProviderId);

export function projectProviderSlots(
  providers: readonly AiProviderUsage[],
  isLoading: boolean,
  providerIds: readonly (ProviderId | string)[] = PROVIDER_SHELLS.map((provider) => provider.id),
  descriptors: readonly ProviderDescriptor[] = []
): AiProviderUsage[] {
  return providerIds
    .map((id) => {
      const canonicalId = currentId(id);
      const provider = providers.find((candidate) => candidate.id === canonicalId || (candidate.id as string) === id);
      if (provider || !isLoading) return provider;
      const desc = descriptors.find((d) => d.id === canonicalId);
      if (desc) {
        return providerShell(
          desc.id,
          desc.display_name,
          desc.credential_kind === 'api_key' ? 'API Key' : 'Account'
        );
      }
      return PROVIDER_SHELLS.find((shell) => shell.id === canonicalId || (shell.id as string) === id);
    })
    .filter((provider): provider is AiProviderUsage => Boolean(provider));
}

/** What a collection asks about; an answer is shown only while the settings still ask it. */
interface UsageQuestion {
  providers: readonly ProviderId[];
  profiles: readonly AiToolProfile[];
}

function currentQuestion(): UsageQuestion {
  const { ai_accounts_quota_providers, ai_tool_profiles } = settingsStore.settings;
  return {
    providers: [...ai_accounts_quota_providers],
    profiles: (ai_tool_profiles ?? []).map(({ tool, path, label }) => ({ tool, path, label: label ?? undefined })),
  };
}

const isSame = <T>(a: T, b: T) => JSON.stringify(a) === JSON.stringify(b);

export class UsageStore {
  snapshot = $state<AiUsageSnapshot | null>(null);
  descriptors = $state<ProviderDescriptor[]>([]);
  loadingProviders = $state<ProviderId[]>([]);
  isLoading = $state(false);
  /** Until the first snapshot answers, an empty provider list is not final (#491). */
  loadPhase = $state<LoadPhase>('idle');
  error = $state<string | null>(null);
  /** One OpenRouter sign-in or disconnect at a time, with when it started. */
  openRouterAction = $state<{ kind: OpenRouterAction; startedAt: number } | null>(null);
  private refreshPromise: Promise<void> | null = null;
  /** The running collection began before something it reads was changed. */
  private askAgain = false;
  /** The profiles each shown row was asked for. */
  private askedProfiles: Partial<Record<ProviderId, readonly AiToolProfile[]>> = {};
  private readonly autoRefresh = new SharedSubscription((ttlMs: number, intervalMs: number) =>
    observeWhileVisible(() => { if (!this.error) void this.refreshIfStale(ttlMs); }, intervalMs));
  private providerReceivedAt = $state<Partial<Record<ProviderId, number>>>({});

  /**
   * Visible-only auto-refresh (#128): revalidate the TTL cache while a
   * subscriber surface stays open instead of leaving stale usage data.
   * Failed snapshots stay manual until the user retries explicitly.
   */
  observeAutoRefresh(ttlMs = USAGE_CACHE_TTL_MS, intervalMs = USAGE_RECHECK_INTERVAL_MS): () => void {
    return this.autoRefresh.hold(ttlMs, intervalMs);
  }

  get providers(): AiProviderUsage[] {
    return projectProviderSlots(
      this.snapshot?.providers ?? [],
      this.isLoading,
      settingsStore.settings.ai_accounts_quota_providers,
      this.descriptors
    );
  }

  isProviderLoading(id: ProviderId | string): boolean {
    return this.isLoading && this.loadingProviders.includes(id as ProviderId);
  }

  isProviderUsageStale(id: ProviderId, now = Date.now()): boolean {
    const receivedAt = this.providerReceivedAt[id] ?? (this.snapshot?.fetched_at ?? 0) * 1000;
    return now - receivedAt > USAGE_DISPLAY_MAX_AGE_MS;
  }

  /**
   * The readings that may still be stated, and whether they are all there are:
   * every chosen tool has answered lately, for the accounts in Settings.
   */
  current(now = Date.now()): { providers: AiProviderUsage[]; complete: boolean } {
    const isRecent = ({ id }: AiProviderUsage) => !this.isProviderUsageStale(id, now);
    const { providers: chosen, profiles } = currentQuestion();
    const answers = this.snapshot?.providers.filter(isRecent) ?? [];
    const hasAnswered = (id: ProviderId) =>
      answers.some((answer) => answer.id === id) && isSame(this.askedProfiles[id] ?? profiles, profiles);
    return {
      providers: this.providers.filter(isRecent),
      complete: this.loadPhase === 'ready' && chosen.map(currentId).every(hasAnswered),
    };
  }

  async refresh(force = false) {
    this.followProfiles();
    this.refreshPromise ??= this.collectUntilCurrent(force);
    return this.refreshPromise;
  }

  /**
   * For a change to the accounts or to how a tool is signed in. A collection
   * already running began before it, so another one follows right after.
   */
  async refreshAfterChange() {
    this.askAgain = true;
    await this.refresh(true);
  }

  async refreshIfStale(ttlMs = USAGE_CACHE_TTL_MS) {
    const fetchedAt = (this.snapshot?.fetched_at ?? 0) * 1000;
    const { providers: selectedIds, profiles } = currentQuestion();
    const snapshotMatchesSettings =
      this.snapshot?.providers.length === selectedIds.length &&
      this.snapshot.providers.every(({ id }, index) =>
        id === selectedIds[index] && isSame(this.askedProfiles[id] ?? profiles, profiles));
    if (this.snapshot && snapshotMatchesSettings && Date.now() - fetchedAt < ttlMs) return;
    await this.refresh(false);
  }

  /** A removed account leaves the window now, not when the tools have answered. */
  private followProfiles() {
    const { profiles } = currentQuestion();
    for (const provider of this.snapshot?.providers ?? []) {
      const asked = this.askedProfiles[provider.id];
      // A plain refresh takes nothing away, not even from a half read row.
      if (!asked || isSame(asked, profiles) || provider.accounts.length === 0) continue;
      provider.accounts = savedAccounts(provider, asked, profiles);
      this.askedProfiles[provider.id] = asked.filter((profile) => hasProfile(profiles, profile));
    }
  }

  /** One collection at a time; a change during one is asked again after it. */
  private async collectUntilCurrent(force: boolean) {
    try {
      for (;;) {
        this.askAgain = false;
        const question = currentQuestion();
        await this.performRefresh(force, question);
        if (!this.askAgain && isSame(question, currentQuestion())) return;
        force = this.askAgain;
      }
    } finally {
      this.refreshPromise = null;
    }
  }

  async loadDescriptors(): Promise<ProviderDescriptor[]> {
    if (this.descriptors.length > 0) return this.descriptors;
    try {
      this.descriptors = await tauriGetAiProviderDescriptors();
    } catch {
      // Keep empty if unavailable
    }
    return this.descriptors;
  }

  get quickPanelProviderOptions() {
    return this.descriptors
      .filter((d) => d.supports_quick_panel)
      .map((d) => ({
        id: d.id,
        label: d.display_name,
      }));
  }

  get accountProviderOptions() {
    return this.descriptors.map((d) => ({
      id: d.id,
      label: d.display_name,
      description: d.description,
    }));
  }

  private async performRefresh(force: boolean, question: UsageQuestion) {
    if (!settingsStore.hasLoaded || settingsStore.isLoading) return;
    const isCurrent = () => isSame(question, currentQuestion());
    this.isLoading = true;
    this.loadPhase = loadStarted(this.loadPhase);
    this.error = null;
    void this.loadDescriptors();
    this.loadingProviders = [...question.providers];
    try {
      const snapshot = await tauriGetAiUsage(force, (provider) => {
        if (!isCurrent() || !question.providers.includes(provider.id)) return;
        const canonicalId = currentId(provider.id);
        // A completed provider must not inherit the old aggregate timestamp
        // while another provider is still being collected.
        this.providerReceivedAt[canonicalId] = Date.now();
        this.askedProfiles[canonicalId] = question.profiles;
        this.loadingProviders = this.loadingProviders.filter((id) => id !== canonicalId);
        const normalizedProvider: AiProviderUsage = {
          ...provider,
          id: canonicalId,
        };
        if (!this.snapshot) {
          this.snapshot = {
            fetched_at: Math.floor(Date.now() / 1000),
            providers: [normalizedProvider],
          };
        } else {
          const index = this.snapshot.providers.findIndex((p) => p.id === canonicalId);
          if (index >= 0) {
            this.snapshot.providers[index] = normalizedProvider;
          } else {
            this.snapshot.providers.push(normalizedProvider);
          }
        }
      });
      if (!isCurrent()) return;
      this.snapshot = snapshot;
      this.askedProfiles = Object.fromEntries(snapshot.providers.map(({ id }) => [id, question.profiles]));
      this.providerReceivedAt = {};
      this.loadPhase = 'ready';
    } catch (error) {
      if (!isCurrent()) return;
      this.error = describeError(error, 'Could not load AI usage');
      this.loadPhase = loadFailed(this.loadPhase);
    } finally {
      this.loadingProviders = [];
      this.isLoading = false;
    }
  }

  /**
   * Waits for the browser OAuth callback. The backend owns the wait and its
   * timeout; a second request while one is open is ignored rather than
   * starting another listener.
   */
  async connectOpenRouter() {
    if (this.openRouterAction) return;
    this.openRouterAction = { kind: 'connecting', startedAt: Date.now() };
    this.error = null;
    try {
      await tauriConnectOpenRouter();
      await this.refreshAfterChange();
    } catch (error) {
      this.error = describeError(error, 'OpenRouter sign-in failed');
    } finally {
      this.openRouterAction = null;
    }
  }

  async disconnectOpenRouter() {
    if (this.openRouterAction) return;
    const refusal = refusalForPreview('Disconnecting a provider');
    if (refusal) {
      this.error = refusal;
      return;
    }
    this.openRouterAction = { kind: 'disconnecting', startedAt: Date.now() };
    this.error = null;
    try {
      await tauriDisconnectAiProvider('openrouter');
      await this.refreshAfterChange();
    } catch (error) {
      // The credential is removed locally even when provider revocation fails;
      // surface the message and refresh so the UI shows the disconnected state.
      const message = describeError(error, 'OpenRouter disconnect failed');
      await this.refreshAfterChange();
      this.error = message;
    } finally {
      this.openRouterAction = null;
    }
  }
}

export const usageStore = new UsageStore();
