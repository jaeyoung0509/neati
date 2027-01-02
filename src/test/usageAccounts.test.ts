import { describe, expect, it } from 'vitest';
import { render } from 'svelte/server';
import AccountUsageRow from '../lib/components/AccountUsageRow.svelte';
import type { AiAccountUsage, AiProviderUsage, LimitScope, UsageWindow } from '../lib/models/types';
import { formatQuickProviderUsage, quickAccountLines, quickProviderUsageWindow, quickUsageReading } from '../lib/utils/quickPanel';
import { accountStanding, accountsOf, mainWindows, spentModels, usageHeadline } from '../lib/utils/usageAccounts';

/** Whole seconds, so that a time reads the same wherever it is rounded. */
const NOW = Math.floor(Date.now() / 1000) * 1000;
const HOUR = 3_600;
const DAY = 24 * HOUR;
const after = (seconds: number) => NOW / 1000 + seconds;

const limit = (label: string, used_percent: number | null, resets_at: number | null = null, scope: LimitScope = { kind: 'account' }): UsageWindow =>
  ({ label, scope, used_percent, resets_at });
const session = (used: number | null, resets_at: number | null = null) => limit('5h', used, resets_at);
const weekly = (used: number | null, resets_at: number | null = null) => limit('Weekly', used, resets_at);
const fable = (used: number, resets_at: number | null = null) => limit('Weekly · Fable', used, resets_at, { kind: 'model', name: 'Fable' });
const credits = (used: number, resets_at: number | null = null) => limit('Credit limit', used, resets_at, { kind: 'credits' });
const gemini = (label: string, used: number, resets_at: number) => limit(`Gemini · ${label}`, used, resets_at, { kind: 'model', name: 'Gemini' });
const claude = (label: string, used: number, resets_at: number) => limit(`Claude/GPT · ${label}`, used, resets_at, { kind: 'model', name: 'Claude/GPT' });
const onCredits = { plan_label: null, continues_on_credits: true, reset_credits: [] };

function tool(windows: UsageWindow[], extra: Partial<AiProviderUsage> = {}): AiProviderUsage {
  return {
    id: 'codex', name: 'Codex', installed: true, connected: true, auth_label: '', status_message: '', collection_status: 'fresh', support: 'live',
    windows, accounts: [], action_url: null,
    summary: { lifetime_tokens: null, last_7d_tokens: null, peak_daily_tokens: null, current_streak_days: null, local_sessions: null, local_cost_usd: null, usage_usd: null, limit_remaining_usd: null },
    ...extra,
  };
}

const account = (label: string, windows: UsageWindow[], extra: Partial<AiAccountUsage> = {}): AiAccountUsage =>
  ({ id: label.toLowerCase(), label, connected: true, collection_status: 'fresh', status_message: '', windows, subscription: null, ...extra });

/** What the Quick Panel's line for the default account says. */
function quickLine(provider: AiProviderUsage) {
  const window = quickProviderUsageWindow(provider, false, false, NOW);
  return window && { used: window.used_percent, ...quickUsageReading(provider, window, NOW) };
}

const row = (provider: AiProviderUsage) =>
  render(AccountUsageRow, { props: { account: accountsOf(provider)[0], provider, now: NOW } }).body.replace(/<!--.*?-->|<[^>]+>/g, ' ').replace(/\s+/g, ' ').replace(/ %/g, '%');

/** Each case reads the same on Home, in Usage and in the Quick Panel. */
const cases: { name: string; provider: AiProviderUsage; home: [string, string]; row: string[]; quick: object | null; text: string }[] = [
  {
    name: 'two spent limits keep the account until the last one resets',
    provider: tool([session(100, after(HOUR)), weekly(100, after(3 * DAY))]),
    home: ['Codex has run out', 'Codex is back in 3d.'],
    row: ['resets in 1h', 'back in 3d'],
    quick: { used: 100, scope: null, value: 'back in 3d', spent: true },
    text: 'Weekly limit reached · Resets in 3d',
  },
  {
    name: 'a spent limit without a stated time promises nothing, whatever the other says',
    provider: tool([session(100, after(HOUR)), weekly(100)]),
    home: ['Codex has run out', 'No reset time is known yet.'],
    row: ['resets in 1h', 'Spent'],
    quick: { used: 100, scope: null, value: 'spent', spent: true },
    text: 'Weekly limit reached · Reset time unavailable',
  },
  {
    name: 'work that continues on credits is not spent, and the credit limit leads',
    provider: tool([credits(87, after(5 * DAY)), weekly(100, after(2 * DAY))], { subscription: onCredits }),
    home: ['Codex has 13% of its credits left', 'The plan is back in 2d.'],
    row: ['Working on credits', '87%', 'resets in 2d'],
    quick: { used: 87, scope: 'credits', value: '87%', spent: false },
    text: 'Weekly limit spent · credits 87% used · Resets in 5d',
  },
  {
    name: 'the spent limit that credits carry on for is shown, however many there are',
    provider: tool([credits(20, after(5 * DAY)), session(40, after(HOUR)), weekly(100, after(2 * DAY))], { subscription: onCredits }),
    home: ['Codex has 80% of its credits left', 'The plan is back in 2d.'],
    row: ['Credit limit 20%', 'Weekly resets in 2d'],
    quick: { used: 20, scope: 'credits', value: '20%', spent: false },
    text: 'Weekly limit spent · credits 20% used · Resets in 5d',
  },
  {
    name: 'credits without a limit of their own are not a spent account either',
    provider: tool([session(100, after(HOUR)), weekly(40, after(2 * DAY))], { subscription: onCredits }),
    home: ['Codex works on credits', 'The plan is back in 1h.'],
    row: ['Working on credits', 'resets in 1h', '40%'],
    quick: { used: 100, scope: null, value: 'on credits', spent: false },
    text: '5h limit spent · work continues on credits · Resets in 1h',
  },
  {
    name: 'a credit limit that is not in use stops nothing',
    provider: tool([weekly(40, after(2 * DAY)), credits(100, after(5 * DAY))]),
    home: ['Codex has 60% left', 'No account has run out.'],
    row: ['40%'],
    quick: { used: 40, scope: null, value: '40%', spent: false },
    text: 'Weekly · 40% used · Resets in 2d',
  },
  {
    name: 'without leave to use credits the plan decides, not the credit limit',
    provider: tool([weekly(100, after(2 * DAY)), credits(100, after(HOUR))]),
    home: ['Codex has run out', 'Codex is back in 2d.'],
    row: ['back in 2d'],
    quick: { used: 100, scope: null, value: 'back in 2d', spent: true },
    text: 'Weekly limit reached · Resets in 2d',
  },
  {
    name: 'a spent model is named while the account goes on',
    provider: tool([session(38), weekly(53, after(2 * DAY)), fable(100, after(2 * DAY))]),
    home: ['Codex has 47% left', 'No account has run out.'],
    row: ['Fable spent', '38%', '53%'],
    quick: { used: 53, scope: 'Fable spent ·', value: '53%', spent: false },
    text: 'Weekly · 53% used · Resets in 2d · Fable spent',
  },
  {
    name: 'a nearly spent limit is never rounded up to spent',
    provider: tool([weekly(99.6, after(2 * DAY))]),
    home: ['Codex has under 1% left', 'No account has run out.'],
    row: ['99%'],
    quick: { used: 99, scope: null, value: '99%', spent: false },
    text: 'Weekly · 99% used · Resets in 2d',
  },
  {
    name: 'a spent limit whose stated reset has passed holds nothing back',
    provider: tool([session(100, NOW / 1000 - 60), weekly(40, after(2 * DAY))]),
    home: ['Codex has 60% left', 'No account has run out.'],
    row: ['—', '40%'],
    quick: { used: 40, scope: null, value: '40%', spent: false },
    text: 'Weekly · 40% used · Resets in 2d',
  },
];

describe('whether work can go on with an account', () => {
  it.each(cases)('$name', ({ provider, home, row: words, quick, text }) => {
    const headline = usageHeadline([provider], NOW);
    expect([headline.title, headline.detail]).toEqual(home);
    const shown = row(provider);
    for (const word of words) expect(shown).toContain(word);
    expect(quickLine(provider)).toEqual(quick);
    expect(formatQuickProviderUsage(provider, false, false, NOW)).toBe(text);
  });

  it('says nothing about an account whose only reading is over', () => {
    const over = tool([weekly(100, NOW / 1000 - 60)]);
    expect(accountStanding(over, NOW).kind).toBe('unknown');
    expect(usageHeadline([over], NOW).title).toBe('What is left on your AI accounts');
    expect(quickLine(over)).toBeNull();
  });

  it('shows two limits at most, in the order the tool states them', () => {
    const shown = (...windows: UsageWindow[]) => mainWindows({ windows }, NOW).map(({ label }) => label);
    const monthly = (used: number) => limit('Monthly', used);
    expect(shown(session(10), weekly(20), monthly(90))).toEqual(['Weekly', 'Monthly']);
    expect(shown(session(100, after(HOUR)), weekly(20), monthly(90))).toEqual(['5h', 'Monthly']);
    // A credit limit that is not in use says less than any limit of the plan.
    expect(shown(credits(100), session(40), weekly(60))).toEqual(['5h', 'Weekly']);
    expect(shown(session(null), weekly(60), credits(10))).toEqual(['5h', 'Weekly']);
  });

  it('counts a model once and waits for the last of its limits', () => {
    const some = tool([gemini('5h', 100, after(HOUR)), gemini('Weekly', 100, after(3 * DAY)), claude('5h', 20, after(HOUR))]);
    expect(spentModels(some, NOW)).toEqual(['Gemini']);
    expect(quickLine(some)).toEqual({ used: 20, scope: 'Claude/GPT', value: '20%', spent: false });
    // Without a limit on the account, the row shows what decides for each model.
    expect(row(some)).toMatch(/Gemini spent.*Gemini · Weekly back in 3d.*Claude\/GPT · 5h 20%/);
    // A model with room left this week still cannot be used this hour.
    const hour = tool([gemini('5h', 100, after(HOUR)), gemini('Weekly', 30, after(3 * DAY)), claude('5h', 20, after(HOUR))]);
    expect(quickLine(hour)?.scope).toBe('Claude/GPT');
    // All spent: the first model back leads, and not before its last limit.
    const all = tool([gemini('5h', 100, after(HOUR)), gemini('Weekly', 100, after(3 * DAY)), claude('5h', 100, after(4 * HOUR))]);
    expect(quickLine(all)).toEqual({ used: 100, scope: 'Claude/GPT', value: 'back in 4h', spent: true });
  });
});

describe('which of several accounts to use', () => {
  it('names the one with the most room and the first spent one back', () => {
    const provider = tool([session(100, after(HOUR)), weekly(100, after(3 * DAY))], {
      accounts: [account('Work', [weekly(27)]), account('Client', [session(100, after(5 * HOUR)), weekly(60)])],
    });
    // Main's session resets first, but its week holds it for three days.
    expect(usageHeadline([provider], NOW)).toEqual({ title: 'Work has the most room', detail: 'Client is back in 5h.' });
  });

  it('says which account works on credits instead of calling it spent', () => {
    const provider = tool([credits(87, after(5 * DAY)), weekly(100, after(2 * DAY))], { subscription: onCredits, accounts: [account('Work', [weekly(27)])] });
    expect(usageHeadline([provider], NOW)).toEqual({ title: 'Work has the most room', detail: 'Codex Main works on credits.' });
    const workSpent = { ...provider, accounts: [account('Work', [weekly(100, after(DAY))])] };
    expect(usageHeadline([workSpent], NOW)).toEqual({
      title: 'Codex Main has the most room', detail: 'Work is back in 1d. Codex Main works on credits.',
    });
  });

  it('says so when all have run out, with the first one back', () => {
    const provider = tool([weekly(100, after(3 * DAY))], { accounts: [account('Work', [weekly(100, after(DAY))]), account('Client', [weekly(100)])] });
    expect(usageHeadline([provider], NOW)).toEqual({ title: 'Every account has run out', detail: 'Work is back in 1d.' });
  });

  it('judges a tool that limits only its models by them', () => {
    const codex = (used: number) => tool([weekly(used, after(2 * DAY))]);
    const antigravity = (...windows: UsageWindow[]) => tool(windows, { id: 'antigravity', name: 'Antigravity' });
    const some = antigravity(gemini('5h', 100, after(HOUR)), claude('5h', 20, after(HOUR)));
    expect(usageHeadline([codex(100), some], NOW)).toEqual({ title: 'Antigravity has the most room', detail: 'Codex is back in 2d.' });
    expect(usageHeadline([some], NOW)).toEqual({ title: 'Antigravity has 80% left for Claude/GPT', detail: 'No account has run out.' });
    const none = antigravity(gemini('5h', 100, after(HOUR)), claude('5h', 100, after(4 * HOUR)));
    expect(usageHeadline([codex(20), none], NOW)).toEqual({ title: 'Codex has the most room', detail: 'Antigravity is back in 1h.' });
    expect(usageHeadline([codex(100), none], NOW)).toEqual({ title: 'Every account has run out', detail: 'Antigravity is back in 1h.' });
  });

  it('speaks of every account only when every one answered', () => {
    const codex = (used: number) => tool([weekly(used, after(2 * DAY))], { accounts: [account('Work', [weekly(used, after(DAY))])] });
    const late = tool([], { id: 'claude', name: 'Claude Code', connected: false, collection_status: 'timeout' });
    const spent = { title: 'Every account neati could read has run out', detail: 'Work is back in 1d.' };
    expect(usageHeadline([codex(100), late], NOW)).toEqual(spent);
    expect(usageHeadline([codex(100)], NOW, true)).toEqual(spent);
    // The other one may have all its room, so this one is not simply the best.
    const most = { title: 'Codex Main has the most room neati knows of', detail: 'No account neati could read has run out.' };
    expect(usageHeadline([codex(40), late], NOW)).toEqual(most);
    expect(usageHeadline([codex(40)], NOW, true)).toEqual(most);
    expect(usageHeadline([codex(40)], NOW).title).toBe('Codex Main has the most room');
    // One whose limit has just reset may have all its room back, and one
    // without any limit never runs out.
    const back = tool([weekly(100, NOW / 1000 - 60)], { id: 'claude', name: 'Claude Code' });
    const open = tool([], { id: 'openrouter', name: 'OpenRouter' });
    for (const other of [back, open]) expect(usageHeadline([codex(100), other], NOW)).toEqual(spent);
    expect(usageHeadline([codex(40), back], NOW)).toEqual(most);
    // Only a limit can be compared, and that one has none.
    expect(usageHeadline([codex(40), open], NOW)).toEqual({ ...most, title: 'Codex Main has the most room' });
    const work = { ...codex(100), accounts: [account('Work', [weekly(100, after(DAY))]), account('Client', [weekly(100, NOW / 1000 - 60)])] };
    expect(usageHeadline([work], NOW)).toEqual(spent);
    // One that is signed out or not here at all has nothing to run out of.
    for (const collection_status of ['signed_out', 'not_installed', 'unsupported_account'] as const) {
      expect(usageHeadline([codex(100), { ...late, collection_status }], NOW).title).toBe('Every account has run out');
    }
  });
});

describe('an account does not answer for another (#579)', () => {
  const late = { connected: false, collection_status: 'timeout' as const, status_message: 'Collection timed out.', windows: [] };
  const lines = (provider: AiProviderUsage) => quickAccountLines(provider).map(({ usage }) => ({
    used: quickProviderUsageWindow(usage, false, false, NOW)?.used_percent ?? null,
    text: formatQuickProviderUsage(usage, false, false, NOW),
  }));
  const reading = { used: 42, text: 'Weekly · 42% used · Resets in 2d' };
  const failure = { used: null, text: 'Collection timed out.' };

  it.each([true, false])('keeps the other account when the default one answers too late (installed: %s)', (installed) => {
    expect(lines(tool([], { ...late, installed, accounts: [account('Work', [weekly(42, after(2 * DAY))])] }))).toEqual([failure, reading]);
  });

  it('keeps the default account when the other one answers too late', () => {
    expect(lines(tool([weekly(42, after(2 * DAY))], { accounts: [account('Work', [], late)] }))).toEqual([reading, failure]);
  });
});
