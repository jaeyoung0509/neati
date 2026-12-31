import type { AiControlPreferences, BudgetPeriod } from '../models/types';

/** New preferences, or why the typed values cannot be used. */
export type PlannedPreferences = { preferences: AiControlPreferences } | { problem: string };

const usd = (amount: number) => ({ micros: Math.round(amount * 1_000_000), currency: 'USD' });

/** A typed dollar amount: `12`, `12.50` or `$12.50`. */
function amount(typed: string): number | null {
  const text = typed.trim().replace(/^\$/, '');
  const value = Number(text);
  return text !== '' && Number.isFinite(value) && value >= 0 ? value : null;
}

/** The preferences with this provider's alert for the period set to `limit`. */
export function withBudget(
  preferences: AiControlPreferences,
  { provider, period, limit }: { provider: string; period: BudgetPeriod; limit: string },
): PlannedPreferences {
  const dollars = amount(limit);
  if (!dollars) return { problem: 'Type an amount above zero, such as 20.' };
  return {
    preferences: {
      ...preferences,
      budgets: [
        ...(preferences.budgets ?? []).filter((budget) => budget.provider_id !== provider || budget.period !== period),
        { id: `budget-${period}-${provider}`, provider_id: provider, period, limit: usd(dollars), threshold_percents: [50, 80, 100], enabled: true },
      ],
    },
  };
}

/** The preferences with this provider's typed-in spending replaced. */
export function withManualUsage(
  preferences: AiControlPreferences,
  { provider, spent, limit }: { provider: string; spent: string; limit: string },
  now: number,
): PlannedPreferences {
  const used = amount(spent);
  if (used === null) return { problem: 'Type what you spent, such as 12.50.' };
  const allowed = limit.trim() === '' ? undefined : amount(limit);
  if (allowed === null || allowed === 0) return { problem: 'Type a limit above zero, or leave it empty.' };
  return {
    preferences: {
      ...preferences,
      manual_usage: [
        ...(preferences.manual_usage ?? []).filter((entry) => entry.provider_id !== provider),
        { provider_id: provider, spent: usd(used), limit: allowed === undefined ? null : usd(allowed), resets_at: null, entered_at: Math.floor(now / 1000) },
      ],
    },
  };
}
