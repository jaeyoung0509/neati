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
    expect(body).toContain('free reset');
    expect(body).toContain('last time neati read your usage');
    expect(body).toContain('does not check by itself');
    expect(body).toContain('aria-label="Notify about usage"');
    expect(body).not.toMatch(/<input[^>]*checked/);
  });
});
