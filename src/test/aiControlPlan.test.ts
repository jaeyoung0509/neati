import { describe, expect, it } from 'vitest';
import type { AiControlPreferences } from '../lib/models/types';
import { withBudget, withManualUsage } from '../lib/utils/aiControlPlan';

const NOW = 1_700_000_000_000;
const saved = {
  budgets: [
    { id: 'budget-monthly-openrouter', provider_id: 'openrouter', period: 'monthly', limit: { micros: 5_000_000, currency: 'USD' }, threshold_percents: [50, 80, 100], enabled: true },
    { id: 'budget-weekly-openrouter', provider_id: 'openrouter', period: 'weekly', limit: { micros: 1_000_000, currency: 'USD' }, threshold_percents: [50, 80, 100], enabled: true },
  ],
  manual_usage: [],
} as unknown as AiControlPreferences;

describe('Typed amounts in Controls', () => {
  it('replaces the alert of the same provider and period only', () => {
    const plan = withBudget(saved, { provider: 'openrouter', period: 'monthly', limit: ' $12.50 ' });
    if (!('preferences' in plan)) throw new Error(plan.problem);
    expect(plan.preferences.budgets?.map((budget) => [budget.period, budget.limit?.micros])).toEqual([
      ['weekly', 1_000_000],
      ['monthly', 12_500_000],
    ]);
  });

  it('says why an amount cannot be used', () => {
    for (const limit of ['', '0', '-3', 'twenty', 'Infinity']) {
      expect(withBudget(saved, { provider: 'openrouter', period: 'weekly', limit }), limit).toHaveProperty('problem');
    }
    const usage = { provider: 'openai-api', spent: '3', limit: '' };
    expect(withManualUsage(saved, { ...usage, spent: '' }, NOW)).toHaveProperty('problem');
    expect(withManualUsage(saved, { ...usage, limit: '0' }, NOW)).toHaveProperty('problem');
    expect(withManualUsage(saved, usage, NOW)).toMatchObject({
      preferences: { manual_usage: [{ spent: { micros: 3_000_000 }, limit: null, entered_at: 1_700_000_000 }] },
    });
  });
});
