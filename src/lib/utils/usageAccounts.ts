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

/** `Fable` when the limit is on that model only; null when it is on the account. */
export function windowModel(window: Pick<UsageWindow, 'scope'>): string | null {
  return window.scope.kind === 'model' ? window.scope.name : null;
}

export function windowName(window: Pick<UsageWindow, 'label'>): string {
  const hours = /^(\d+)\s?h$/i.exec(window.label);
  return hours ? `${hours[1]} hours` : window.label;
}

/**
 * How much of a limit is used, or null without a reading. A spent limit whose
 * stated reset has passed is no reading any more.
 */
export function usedPercent(window: Pick<UsageWindow, 'used_percent' | 'resets_at'>, now = Date.now()): number | null {
  const used = window.used_percent;
  if (used == null || !Number.isFinite(used)) return null;
  return used >= 100 && window.resets_at != null && window.resets_at * 1000 <= now ? null : used;
}

export function isSpent(window: Pick<UsageWindow, 'used_percent' | 'resets_at'>, now = Date.now()): boolean {
  return (usedPercent(window, now) ?? 0) >= 100;
}

/** A whole percentage that never rounds a nearly spent limit up to spent. */
export function wholePercent(window: Pick<UsageWindow, 'used_percent' | 'resets_at'>, now = Date.now()): number | null {
  const used = usedPercent(window, now);
  if (used === null) return null;
  return used >= 100 ? 100 : Math.min(99, Math.max(0, Math.round(used)));
}

/** What decides about one account; both an account and a provider have it. */
type Limits = { windows: readonly UsageWindow[]; subscription?: UsageAccount['subscription'] };

/** An unknown reset time counts as the last: nothing earlier can be promised. */
const resetTime = (limit: UsageWindow) => limit.resets_at ?? Infinity;
const closer = (a: UsageWindow, b: UsageWindow) => (b.used_percent! > a.used_percent! ? b : a);

/**
 * The limit that decides for limits that must all have room: the last of the
 * spent ones to reset, or else the one closest to being spent.
 */
function decidingLimit(limits: readonly UsageWindow[], now: number): UsageWindow | null {
  const spent = limits.filter((limit) => isSpent(limit, now));
  if (spent.length > 0) return spent.reduce((a, b) => (resetTime(b) > resetTime(a) ? b : a));
  const measured = limits.filter((limit) => usedPercent(limit, now) !== null);
  return measured.length > 0 ? measured.reduce(closer) : null;
}

/** Whether work can go on with an account, and the limit that says so. */
export type AccountStanding =
  /** The tool stated no limit on the whole account. */
  | { kind: 'unknown' }
  /** The plan has room. */
  | { kind: 'open'; limit: UsageWindow; left: number }
  /** A plan limit is spent and work goes on with credits, `left` of them when that is limited. */
  | { kind: 'credits'; spent: UsageWindow; limit: UsageWindow | null; left: number | null }
  /** Nothing goes on until `backAt`; null when no time was stated. */
  | { kind: 'spent'; limit: UsageWindow; backAt: number | null };

/**
 * One rule for Home, Usage and the Quick Panel. A spent plan limit stops the
 * account until every spent one has reset, unless the tool itself says that
 * work continues on credits. A model's own limit stops that model only, and a
 * credit limit stops nothing while the plan has room.
 */
export function accountStanding(account: Limits, now = Date.now()): AccountStanding {
  const limit = decidingLimit(account.windows.filter((window) => window.scope.kind === 'account'), now);
  if (!limit) return { kind: 'unknown' };
  if (!isSpent(limit, now)) return { kind: 'open', limit, left: 100 - Math.max(0, limit.used_percent!) };
  if (!account.subscription?.continues_on_credits) return { kind: 'spent', limit, backAt: limit.resets_at };
  const credits = account.windows.find((window) => window.scope.kind === 'credits' && usedPercent(window, now) !== null) ?? null;
  return { kind: 'credits', spent: limit, limit: credits, left: credits && Math.max(0, 100 - credits.used_percent!) };
}

/** The deciding limit of each model that has one of its own. */
function modelLimits(account: Limits, now: number): { model: string; limit: UsageWindow }[] {
  const byModel = new Map<string, UsageWindow[]>();
  for (const window of account.windows) {
    const model = windowModel(window);
    if (model !== null) byModel.set(model, [...(byModel.get(model) ?? []), window]);
  }
  return [...byModel].flatMap(([model, windows]) => {
    const limit = decidingLimit(windows, now);
    return limit ? [{ model, limit }] : [];
  });
}

/** Models whose own limit is spent. */
export function spentModels(account: Limits, now = Date.now()): string[] {
  return modelLimits(account, now).filter(({ limit }) => isSpent(limit, now)).map(({ model }) => model);
}

/**
 * The one limit a single line shows: what holds the account back, or else the
 * limit closest to its end, a model's own included (#548). A spent model does
 * not lead while the rest still works.
 */
export function leadingLimit(account: Limits, now = Date.now()): UsageWindow | null {
  const standing = accountStanding(account, now);
  if (standing.kind === 'spent') return standing.limit;
  if (standing.kind === 'credits') return standing.limit ?? standing.spent;
  const models = modelLimits(account, now).map(({ limit }) => limit);
  const open = models.filter((limit) => !isSpent(limit, now));
  if (standing.kind === 'open') open.unshift(standing.limit);
  if (open.length > 0) return open.reduce(closer);
  // Only models have limits here, and all are spent: the first one back.
  return models.length > 0 ? models.reduce((a, b) => (resetTime(b) < resetTime(a) ? b : a)) : null;
}

/**
 * At most two limits for a row: those on the whole account, or the deciding one
 * of each model when the tool states no other.
 */
export function mainWindows(account: Limits, now = Date.now()): UsageWindow[] {
  const whole = account.windows.filter((window) => windowModel(window) === null);
  return (whole.length > 0 ? whole : modelLimits(account, now).map(({ limit }) => limit)).slice(0, 2);
}

/**
 * A spent limit in a row of limits: `back in 3d` for the one the account waits
 * for, `resets in 1h` for another that alone brings nothing back.
 */
export function spentWindowWords(account: Limits, window: UsageWindow, now = Date.now()): string {
  if (window.resets_at == null) return 'Spent';
  const standing = accountStanding(account, now);
  const waitsForIt = windowModel(window) !== null || (standing.kind === 'spent' && standing.limit === window);
  return `${waitsForIt ? 'back' : 'resets'} in ${formatTimeUntil(window.resets_at, now)}`;
}

/** `Work` beside its siblings, `Codex` when a tool has one account. */
export function accountName(account: Pick<UsageAccount, 'label' | 'toolName'>): string {
  return account.label ?? account.toolName;
}

const percentLeft = (left: number) => (left < 1 ? 'under 1%' : `${Math.round(left)}%`);

/** More is better: credits without a known limit come just before nothing. */
function room(standing: AccountStanding): number {
  if (standing.kind === 'open') return standing.left;
  return standing.kind === 'credits' ? standing.left ?? 0 : -1;
}

/** Which account to use next, and when a spent one is back. */
export function usageHeadline(providers: readonly AiProviderUsage[], now = Date.now()): { title: string; detail: string } {
  const known = providers.flatMap(accountsOf).flatMap((account) => {
    const standing = accountStanding(account, now);
    return standing.kind === 'unknown' ? [] : [{ account, standing }];
  });
  if (known.length === 0) {
    return { title: 'What is left on your AI accounts', detail: 'Limits from the tools you are signed in to.' };
  }
  const sameLabel = (name: string) => known.filter((entry) => accountName(entry.account) === name).length > 1;
  const nameOf = (account: UsageAccount) => {
    const name = accountName(account);
    return account.label && (account.label === DEFAULT_ACCOUNT_LABEL || sameLabel(name)) ? `${account.toolName} ${name}` : name;
  };
  const best = known.reduce((a, b) => (room(b.standing) > room(a.standing) ? b : a));
  const name = nameOf(best.account);
  const alone = known.length === 1;
  const { standing } = best;
  const title = standing.kind === 'spent' ? (alone ? `${name} has run out` : 'Every account has run out')
    : !alone ? `${name} has the most room`
    : standing.kind === 'open' ? `${name} has ${percentLeft(standing.left)} left`
    : standing.left === null ? `${name} works on credits`
    : `${name} has ${percentLeft(standing.left)} of its credits left`;

  const waiting = known.flatMap(({ account, standing }) =>
    standing.kind === 'spent' ? [{ name: nameOf(account), at: standing.backAt }]
    : standing.kind === 'credits' && alone ? [{ name: 'The plan', at: standing.spent.resets_at }] : []);
  const first = waiting.filter(({ at }) => at !== null).sort((a, b) => a.at! - b.at!)[0];
  const onCredits = alone ? [] : known.filter(({ standing }) => standing.kind === 'credits').map(({ account }) => nameOf(account));
  const facts = [
    ...(first ? [`${first.name} is back in ${formatTimeUntil(first.at!, now)}.`] : waiting.length > 0 ? ['No reset time is known yet.'] : []),
    ...(onCredits.length > 0 ? [`${onCredits.join(' and ')} ${onCredits.length === 1 ? 'works' : 'work'} on credits.`] : []),
  ];
  return { title, detail: facts.length > 0 ? facts.join(' ') : 'No account has run out.' };
}
