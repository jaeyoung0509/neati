import type { AiAccountUsage, AiProviderUsage, UsageWindow } from '../models/types';
import { formatTimeUntil } from './format';

/** One account of one tool, the default one or an extra profile (#579). */
export interface UsageAccount {
  /** Unique among every account on the page. */
  key: string;
  toolId: string;
  toolName: string;
  /** Null for the only account of a tool: the tool's name says enough. */
  label: string | null;
  plan: string | null;
  connected: boolean;
  signedOut: boolean;
  message: string;
  windows: readonly UsageWindow[];
  subscription: AiAccountUsage['subscription'];
}

/** The account a tool uses unless it is told otherwise. */
export const DEFAULT_ACCOUNT_LABEL = 'Main';

export function accountsOf(provider: AiProviderUsage): UsageAccount[] {
  const extra = provider.accounts ?? [];
  const base = { toolId: provider.id, toolName: provider.name };
  return [
    {
      ...base,
      key: `${provider.id}:default`,
      label: extra.length > 0 ? DEFAULT_ACCOUNT_LABEL : null,
      plan: provider.subscription?.plan_label ?? null,
      connected: provider.connected,
      signedOut: provider.collection_status === 'signed_out',
      message: provider.status_message,
      windows: provider.windows,
      subscription: provider.subscription ?? null,
    },
    ...extra.map((account) => ({
      ...base,
      key: `${provider.id}:${account.id}`,
      label: account.label,
      plan: account.subscription?.plan_label ?? null,
      connected: account.connected,
      signedOut: account.collection_status === 'signed_out',
      message: account.status_message,
      windows: account.windows,
      subscription: account.subscription,
    })),
  ];
}

const PERIOD = /^(\d+\s?h|daily|weekly|monthly)$/i;

/**
 * `Weekly · Fable` and `Gemini · Weekly` limit one model or model family only;
 * the rest of the plan still works.
 */
export function windowModel(window: Pick<UsageWindow, 'label'>): string | null {
  const [first, ...rest] = window.label.split(' · ');
  if (rest.length === 0) return null;
  return PERIOD.test(first) ? rest.join(' · ') : first;
}

export function windowName(window: Pick<UsageWindow, 'label'>): string {
  const hours = /^(\d+)\s?h$/i.exec(window.label);
  return hours ? `${hours[1]} hours` : window.label;
}

export function usedPercent(window: UsageWindow): number | null {
  return window.used_percent != null && Number.isFinite(window.used_percent) ? window.used_percent : null;
}

export function isSpent(window: UsageWindow): boolean {
  return (usedPercent(window) ?? 0) >= 100;
}

/** The limits that stop the whole account, at most two for a row. */
export function mainWindows(account: Pick<UsageAccount, 'windows'>): UsageWindow[] {
  return account.windows.filter((window) => windowModel(window) === null).slice(0, 2);
}

/** Models whose own limit is spent while the account still works. */
export function spentModels(account: Pick<UsageAccount, 'windows'>): string[] {
  return account.windows.filter(isSpent).map(windowModel).filter((model): model is string => model !== null);
}

/** What is left before the first account-wide limit; null without a reading. */
export function roomLeft(account: Pick<UsageAccount, 'windows'>): number | null {
  const used = account.windows
    .filter((window) => windowModel(window) === null)
    .map(usedPercent)
    .filter((percent): percent is number => percent !== null);
  return used.length > 0 ? Math.max(0, 100 - Math.max(...used)) : null;
}

/** `Work` beside its siblings, `Codex` when a tool has one account. */
export function accountName(account: Pick<UsageAccount, 'label' | 'toolName'>): string {
  return account.label ?? account.toolName;
}

/** Which account to use next, and when a spent one is back. */
export function usageHeadline(providers: readonly AiProviderUsage[], now = Date.now()): { title: string; detail: string } {
  const measured = providers
    .flatMap(accountsOf)
    .map((account) => ({ account, room: roomLeft(account) }))
    .filter((entry): entry is { account: UsageAccount; room: number } => entry.room !== null);
  if (measured.length === 0) {
    return { title: 'What is left on your AI accounts', detail: 'Limits from the tools you are signed in to.' };
  }
  const sameLabel = (name: string) => measured.filter((entry) => accountName(entry.account) === name).length > 1;
  const nameOf = (account: UsageAccount) => {
    const name = accountName(account);
    return account.label && (account.label === DEFAULT_ACCOUNT_LABEL || sameLabel(name)) ? `${account.toolName} ${name}` : name;
  };
  const best = measured.reduce((a, b) => (b.room > a.room ? b : a));
  const back = measured
    .flatMap(({ account }) => account.windows
      .filter((window) => windowModel(window) === null && isSpent(window) && window.resets_at != null && window.resets_at * 1000 > now)
      .map((window) => ({ account, at: window.resets_at! })))
    .sort((a, b) => a.at - b.at)[0];
  const title = best.room === 0 ? 'Every limit is spent'
    : measured.length === 1 ? `${nameOf(best.account)} has ${Math.round(best.room)}% left`
    : `${nameOf(best.account)} has the most room`;
  const detail = back ? `${nameOf(back.account)} is back in ${formatTimeUntil(back.at, now)}.`
    : best.room === 0 ? 'No reset time is known yet.' : 'No account has run out.';
  return { title, detail };
}
