import { afterEach, describe, expect, it } from 'vitest';
import { render } from 'svelte/server';
import SettingsDiskAlerts from '../lib/components/settings/SettingsDiskAlerts.svelte';
import { settingsStore, SettingsStore } from '../lib/stores/settings.svelte';

describe('Disk alerts (#632)', () => {
  const initial = settingsStore.settings;
  afterEach(() => { settingsStore.settings = initial; });

  it('start off, and say that nothing is removed', () => {
    expect(new SettingsStore().settings.disk_alerts).toEqual({ enabled: false, below_gb: 20 });
    const body = render(SettingsDiskAlerts).body;
    expect(body).toContain('Nothing is removed');
    expect(body).not.toContain('When free space is under');
  });

  it('show the limit once on, even one that is not a listed choice', () => {
    settingsStore.settings = { ...initial, disk_alerts: { enabled: true, below_gb: 35 } };
    const body = render(SettingsDiskAlerts).body;
    expect(body).toContain('When free space is under');
    expect(body).toContain('35 GB');
  });
});
