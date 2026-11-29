import { describe, expect, it } from 'vitest';
import { render } from 'svelte/server';
import SettingsUsageAlerts from '../lib/components/settings/SettingsUsageAlerts.svelte';
import { SettingsStore } from '../lib/stores/settings.svelte';

describe('Usage alerts (#536)', () => {
  it('start off', () => {
    expect(new SettingsStore().settings.usage_alerts).toBe(false);
  });

  it('say what they notify about and that they only read collected usage', () => {
    const body = render(SettingsUsageAlerts).body;
    expect(body).toContain('Usage alerts');
    expect(body).toContain('90%');
    expect(body).toContain('free limit reset');
    expect(body).toContain('already collected');
    expect(body).toContain('never checks a provider');
    expect(body).toContain('aria-label="Notify about AI usage"');
    expect(body).not.toMatch(/<input[^>]*checked/);
  });
});
