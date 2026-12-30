import { afterEach, describe, expect, it, vi } from 'vitest';
import { render } from 'svelte/server';
import ApplicationsView from '../routes/dashboard/ApplicationsView.svelte';
import { platformCapabilitiesStore } from '../lib/stores/platformCapabilities.svelte';
import { mockApi } from '../lib/api/mock';

describe('ApplicationsView responsive layout contract', () => {
  afterEach(() => platformCapabilitiesStore.reset());

  it('explains Windows inspection-only support before an app is selected', async () => {
    platformCapabilitiesStore.capabilities = {
      ...await mockApi.getPlatformCapabilities(),
      platform: 'windows',
      app_uninstall: { status: 'unavailable', reason: 'Use Windows Settings to uninstall applications.' },
    };
    const { body } = render(ApplicationsView);
    expect(body).toContain('Use Windows Settings to uninstall applications.');
    expect(body).not.toContain('Moves to Trash, never permanently deletes');
    expect(body).not.toContain('/Applications and ~/Applications');
  });

  it('explains installed applications inventory is unavailable on Windows', async () => {
    platformCapabilitiesStore.capabilities = {
      ...await mockApi.getPlatformCapabilities(),
      platform: 'windows',
      installed_apps: { status: 'unavailable', reason: 'Windows application inventory is not supported. Use Windows Settings.' },
      app_uninstall: { status: 'unavailable', reason: 'Use Windows Settings to uninstall applications.' },
    };
    const { body } = render(ApplicationsView);
    expect(body).toContain('Applications unavailable');
    expect(body).toContain('Windows application inventory is not supported. Use Windows Settings.');
  });

  it('allows inspection when installed_apps is read_only', async () => {
    platformCapabilitiesStore.capabilities = {
      ...await mockApi.getPlatformCapabilities(),
      platform: 'windows',
      installed_apps: { status: 'read_only', reason: 'Inspection only' },
      app_uninstall: { status: 'unavailable', reason: 'Use Windows Settings to uninstall applications.' },
    };
    const { body } = render(ApplicationsView);
    expect(body).not.toContain('Applications unavailable');
    expect(body).toContain('Uninstallation unavailable');
  });
  it('scrolls with the page and asks about nothing until an app is chosen', () => {
    const rendered = render(ApplicationsView, {
      props: {
      },
    });

    // A list with its own scroll took focus on a click and was framed after
    // every dialog (#611).
    expect(rendered.body).not.toContain('tabindex="0"');
    expect(rendered.body).not.toContain('overflow-y-auto');
    expect(rendered.body).not.toContain('<dialog');
  });
});
