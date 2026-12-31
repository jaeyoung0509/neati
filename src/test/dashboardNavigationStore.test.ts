import { beforeEach, afterEach, describe, expect, it, vi } from 'vitest';
import { DashboardNavigation } from '../lib/stores/dashboardNavigation.svelte';
import { platformCapabilitiesStore } from '../lib/stores/platformCapabilities.svelte';
import { goldenCapabilitiesByPlatform } from '../lib/models/platformCapabilities';
import type { CategoryResult } from '../lib/models/types';
import { SECTIONS } from '../lib/utils/dashboardNavigation';

const category = { category: 'node', display_name: 'Node', items: [] } as unknown as CategoryResult;

describe('DashboardNavigation', () => {
  let nav: DashboardNavigation;
  beforeEach(() => {
    platformCapabilitiesStore.capabilities = structuredClone(goldenCapabilitiesByPlatform.macos);
    nav = new DashboardNavigation();
    nav.start();
  });
  afterEach(() => platformCapabilitiesStore.reset());

  it('goes back to the page that opened this one, then to its own tab', () => {
    nav.open('memory');
    const leave = vi.fn();
    nav.back(leave)?.leave();
    expect(leave).toHaveBeenCalledExactlyOnceWith('overview');

    nav.open('performance');
    nav.open('memory');
    expect(nav.back(leave)?.label).toBe('This Mac');
    nav.returnTo('performance');
    expect(nav.back(leave)).toBeNull();
  });

  it('closes an open kind of cache before anything else', () => {
    nav.openCategory(category);
    expect(nav.tab).toBe('storage');
    const back = nav.back(vi.fn());
    expect(back?.label).toBe('Caches');
    back?.leave();
    expect(nav.category).toBeNull();
    nav.openCategory(category);
    nav.open('models');
    expect(nav.category).toBeNull();
  });

  it('returns to the tab a section last showed, and out of Settings to where it was opened', () => {
    nav.open('developer-artifacts');
    nav.open('settings');
    nav.leaveSettings();
    expect(nav.tab).toBe('developer-artifacts');
    nav.open('overview');
    nav.openSection(SECTIONS.find((section) => section.id === 'projects')!);
    expect(nav.tab).toBe('developer-artifacts');
  });

  it('never opens a page this platform cannot run, and says why', () => {
    platformCapabilitiesStore.capabilities!.docker = { status: 'unavailable', reason: 'No adapter here.' };
    nav.open('docker');
    expect(nav.tab).toBe('overview');
    expect(nav.closedReason('docker')).toBe('No adapter here.');
    platformCapabilitiesStore.capabilities!.installed_apps = { status: 'unavailable', reason: 'No app list.' };
    expect(nav.isAvailable('applications')).toBe(false);
    expect(nav.closedReason('applications')).toBe('No app list.');
    expect(nav.isAvailable('large-files')).toBe(true);
    expect(nav.isAvailable('constructor')).toBe(false);
  });

  it('keeps every page closed until the platform answered', () => {
    nav.ready = false;
    expect(nav.isAvailable('overview')).toBe(false);
    nav.ready = true;
    platformCapabilitiesStore.capabilities = null;
    platformCapabilitiesStore.error = 'IPC failed';
    expect(nav.isAvailable('overview')).toBe(false);
  });

  it('states what each page needs, except the ones that always open', () => {
    const open = SECTIONS.flatMap((section) => section.routes).filter((entry) => !entry.needs).map((entry) => entry.route);
    expect(open).toEqual(['overview', 'settings']);
  });
});
