import { accountsOf, windowModel, type UsageAccount } from './usageAccounts';
import { formatTimeUntil } from './format';
import type { AgentQuickSessionRow, AiProviderUsage, ProviderId, UsageWindow } from '../models/types';
import { resolveBrandIdentity } from './brandIcons';

export function quickPanelHeight(
  contentHeight: number,
  chromeHeight: number,
  maximumHeight = 740,
  minimumHeight = 300
): number {
  const measuredHeight = Math.ceil(contentHeight + chromeHeight);
  return Math.min(maximumHeight, Math.max(minimumHeight, measuredHeight));
}

export function toggleOrdered<T>(items: T[], item: T, keepOne = false): T[] {
  if (!items.includes(item)) return [...items, item];
  if (keepOne && items.length === 1) return items;
  return items.filter((candidate) => candidate !== item);
}

export function moveOrdered<T>(items: T[], item: T, direction: -1 | 1): T[] {
  const next = [...items];
  const index = next.indexOf(item);
  const destination = index + direction;
  if (index < 0 || destination < 0 || destination >= next.length) return items;
  [next[index], next[destination]] = [next[destination], next[index]];
  return next;
}

export function reorderOrdered<T>(items: T[], dragged: T, target: T): T[] {
  const next = [...items];
  const from = next.indexOf(dragged);
  const to = next.indexOf(target);
  if (from < 0 || to < 0 || from === to) return items;
  next.splice(from, 1);
  next.splice(to, 0, dragged);
  return next;
}

export function isQuickPanelDismissShortcut(key: string, acceleratorPressed: boolean): boolean {
  return key === 'Escape' || (acceleratorPressed && key.toLowerCase() === 'w');
}

/**
 * The platform's primary shortcut modifier. Windows and Linux send `ctrl`;
 * macOS sends `meta`. An unknown context keeps the macOS behavior, which is
 * also the only modifier a webview preview can exercise.
 */
export function platformAccelerator(
  primaryAccelerator: 'meta' | 'ctrl' | null | undefined
): 'meta' | 'ctrl' {
  return primaryAccelerator === 'ctrl' ? 'ctrl' : 'meta';
}

export function isAcceleratorPressed(
  event: Pick<KeyboardEvent, 'metaKey' | 'ctrlKey'>,
  accelerator: 'meta' | 'ctrl'
): boolean {
  return accelerator === 'ctrl' ? event.ctrlKey : event.metaKey;
}
export interface QuickPanelFocusActions {
  activate: () => void | Promise<void>;
  deactivate: () => void;
}

export function handleQuickPanelFocusChanged(
  focused: boolean,
  actions: QuickPanelFocusActions
): void {
  if (focused) {
    void actions.activate();
  } else {
    actions.deactivate();
  }
}

const KNOWN_PROVIDER_NAMES: Record<string, string> = {
  codex: 'Codex',
  antigravity: 'Antigravity',
  claude: 'Claude Code',
  opencode: 'OpenCode',
  openrouter: 'OpenRouter',
  cursor: 'Cursor',
  'grok-build': 'Grok Build',
  grok: 'Grok Build',
  'xai-api': 'xAI API',
  'openai-api': 'OpenAI API',
  'anthropic-api': 'Anthropic API',
  'muse-code': 'Muse Code',
  'meta-model-api': 'Meta Model API',
  'mistral-api': 'Mistral API',
  'fireworks-api': 'Fireworks API',
};

export function projectAiProviders(
  configuredIds: readonly (ProviderId | string)[],
  providers: readonly AiProviderUsage[] | undefined,
  isLoading = false,
  collectedIds: readonly (ProviderId | string)[] = configuredIds
): AiProviderUsage[] {
  configuredIds = configuredIds.filter(id => collectedIds.includes(id));
  if (!configuredIds.length) return [];
  return configuredIds.map((id) => {
    const canonicalId: ProviderId = ((id === 'grok' ? 'grok-build' : id) as ProviderId);
    const existing = providers?.find((provider) => provider.id === canonicalId || (provider.id as string) === id);
    if (existing) return existing;
    return {
      id: canonicalId,
      name: KNOWN_PROVIDER_NAMES[id] || id,
      installed: false,
      connected: false,
      auth_label: '',
      status_message: isLoading ? 'Loading live usage...' : 'Usage not loaded',
      collection_status: isLoading ? null : 'unavailable',
      support: 'live',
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
  });
}

export function formatQuickReset(resetsAt: number | null | undefined, now = Math.floor(Date.now() / 1000)): string {
  if (resetsAt == null || !Number.isFinite(resetsAt) || resetsAt <= 0) return 'Reset time unavailable';
  if (resetsAt <= now) return 'Resets soon';
  const remaining = Math.ceil(resetsAt - now);
  if (remaining < 60) return `Resets in ${remaining}s`;
  if (remaining < 3600) return `Resets in ${Math.ceil(remaining / 60)}m`;
  if (remaining < 86400) {
    const hours = Math.floor(remaining / 3600);
    const minutes = Math.floor((remaining % 3600) / 60);
    return `Resets in ${hours}h${minutes ? ` ${minutes}m` : ''}`;
  }
  const days = Math.floor(remaining / 86400);
  const hours = Math.floor((remaining % 86400) / 3600);
  return `Resets in ${days}d${hours ? ` ${hours}h` : ''}`;
}

/**
 * The window that decides whether work can go on (#548): the one closest to
 * its limit. While a spent window continues on credits, the credit limit the
 * backend lists first is the one that binds.
 */
export function quickProviderUsageWindow(provider: AiProviderUsage, loading: boolean, stale = false) {
  if (loading || stale || !provider.installed || !provider.connected) return null;
  if (provider.collection_status && provider.collection_status !== 'fresh') return null;
  const measured = provider.windows.filter(entry => entry.used_percent != null && Number.isFinite(entry.used_percent));
  const window = provider.subscription?.continues_on_credits
    ? measured[0]
    : measured.reduce<UsageWindow | undefined>((closest, entry) =>
        closest == null || entry.used_percent! > closest.used_percent! ? entry : closest, undefined);
  if (window?.used_percent == null) return null;
  return { ...window, used_percent: Math.round(Math.min(100, Math.max(0, window.used_percent))) };
}

/** "Weekly" reads as "Weekly limit"; "Credit limit" already does. */
function limitName(label: string): string {
  return /limit$/i.test(label) ? label : `${label} limit`;
}

export function formatQuickProviderUsage(provider: AiProviderUsage, loading: boolean, stale = false): string {
  if (loading) return 'Updating usage…';
  if (provider.collection_status && provider.collection_status !== 'fresh') {
    return provider.status_message;
  }
  if (stale) return 'Usage needs refresh';
  if (!provider.installed) return 'Not installed';
  if (!provider.connected) return 'Not connected';

  const window = quickProviderUsageWindow(provider, loading, stale);
  if (window) {
    const reset = formatQuickReset(window.resets_at);
    // A spent window that continues on credits says so (#533): "100% used"
    // alone reads as blocked when work is still allowed.
    const spent = provider.subscription?.continues_on_credits
      ? provider.windows.find(entry => entry.label !== window.label && entry.used_percent != null && entry.used_percent >= 100)
      : undefined;
    if (spent) return `${limitName(spent.label)} spent · credits ${window.used_percent}% used · ${reset}`;
    // The window is named: a bare percentage does not say whether it is the
    // session, the week or a credit limit (#531).
    if (window.used_percent >= 100) return `${limitName(window.label)} reached · ${reset}`;
    return `${window.label} · ${window.used_percent}% used · ${reset}`;
  }
  if (provider.summary.local_sessions != null) return `${provider.summary.local_sessions} local sessions`;
  if (provider.summary.usage_usd != null) return `$${provider.summary.usage_usd.toFixed(2)} local usage`;
  return provider.support === 'manual' ? 'Manual data' : 'Usage unavailable';
}

export interface QuickAccountLine {
  key: string;
  /** Null for the only account of a tool. */
  label: string | null;
  /** The account's own reading, in the shape the usage texts take. */
  usage: AiProviderUsage;
  account: UsageAccount;
}

/**
 * The closest limit in two words: which one, when it is not the whole
 * account's, and how much of it is used or when a spent one is back.
 */
export function quickUsageReading(
  provider: AiProviderUsage,
  window: Pick<UsageWindow, 'label' | 'used_percent' | 'resets_at'>,
  now = Date.now(),
): { scope: string | null; value: string; spent: boolean } {
  const used = window.used_percent;
  const scope = windowModel(window) ?? (provider.subscription?.continues_on_credits ? 'credits' : null);
  // A window without a reading is not an unused one.
  if (used === null) return { scope, value: '—', spent: false };
  const back = used >= 100 && window.resets_at ? formatTimeUntil(window.resets_at, now) : '';
  return { scope, value: back ? `back in ${back}` : `${used}%`, spent: used >= 100 };
}

/** Every account of a tool, one line each (#579). */
export function quickAccountLines(provider: AiProviderUsage): QuickAccountLine[] {
  return accountsOf(provider).map((account, index) => ({
    key: account.key,
    label: account.label,
    account,
    usage: index === 0 ? provider : {
      ...provider,
      connected: account.connected,
      status_message: account.message,
      collection_status: provider.accounts[index - 1].collection_status,
      windows: [...account.windows],
      subscription: account.subscription,
      summary: { ...provider.summary, local_sessions: null, usage_usd: null },
    },
  }));
}

export interface ResetCreditSummary {
  count: number;
  /** Compact chip text, e.g. "2 resets". */
  label: string;
  /** Full sentence for the tooltip and assistive technology. */
  description: string;
}

/**
 * Free limit resets the provider says can still be redeemed (#533). neati
 * only reports them; redeeming happens in the provider's own client.
 */
export function resetCreditSummary(provider: AiProviderUsage, now = Math.floor(Date.now() / 1000)): ResetCreditSummary | null {
  const credits = (provider.subscription?.reset_credits ?? [])
    .filter(credit => credit.expires_at == null || credit.expires_at > now);
  if (!provider.connected || credits.length === 0) return null;
  const expiries = credits.map(credit => credit.expires_at).filter((value): value is number => value != null);
  const next = expiries.length ? Math.min(...expiries) : null;
  const noun = credits.length === 1 ? 'reset' : 'resets';
  const expiry = next == null ? '' : ` The next one expires in ${formatQuickReset(next, now).replace(/^Resets in /, '')}.`;
  return {
    count: credits.length,
    label: `${credits.length} ${noun}`,
    description: `${credits.length} free limit ${noun} available. Redeem in ${provider.name}.${expiry}`,
  };
}

export interface QuickAiRow {
  id: string;
  name: string;
  provider: AiProviderUsage | null;
  sessions: AgentQuickSessionRow[];
}

/** One identity row combines the configured provider with observed sessions. */
export function projectQuickAiRows(
  providers: readonly AiProviderUsage[],
  sessions: readonly AgentQuickSessionRow[]
): QuickAiRow[] {
  const rows: QuickAiRow[] = [];
  const byIdentity = new Map<string, QuickAiRow>();
  for (const provider of providers) {
    const identity = resolveBrandIdentity(provider.id) ?? provider.id.toLowerCase();
    if (byIdentity.has(identity)) continue;
    const row: QuickAiRow = {
      id: `provider-${identity}`,
      name: provider.name,
      provider,
      sessions: [],
    };
    rows.push(row);
    byIdentity.set(identity, row);
  }
  for (const session of sessions) {
    const identity = resolveBrandIdentity(session.tool_name) ?? session.tool_name.trim().toLowerCase();
    const existing = byIdentity.get(identity);
    if (existing) {
      existing.sessions.push(session);
      continue;
    }
    const row: QuickAiRow = {
      id: `session-${identity}`,
      name: session.tool_name,
      provider: null,
      sessions: [session],
    };
    rows.push(row);
    byIdentity.set(identity, row);
  }
  return rows;
}
