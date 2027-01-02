import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { render } from 'svelte/server';
import AppUpdatesView from '../routes/dashboard/AppUpdatesView.svelte';
import { createAppUpdatesMock } from '../lib/api/mocks/apps';
import type { AppUpdate } from '../lib/models/types';
import { AppUpdatesStore, appUpdatesStore } from '../lib/stores/appUpdates.svelte';
import { groupAppUpdates, unclearReason } from '../lib/utils/appUpdates';
import { pagesListedUnder, routeEntry } from '../lib/utils/dashboardNavigation';
import * as ipc from '../lib/utils/tauri';
import { isDisabled } from './fixtures/markup';

const text = (html: string) => html.replace(/<!--.*?-->/g, '').replace(/<[^>]+>/g, ' ').replace(/\s+/g, ' ');
const labelled = (html: string, label: string) => html.match(new RegExp(`<button[^>]*aria-label="${label}"[^>]*>`))?.[0] ?? '';
const app = (over: Partial<AppUpdate>): AppUpdate => ({
  id: 'a', name: 'Tool', installed_version: '1.0', source: 'homebrew',
  status: { kind: 'available', version: '2.0' }, step: { kind: 'homebrew' }, ...over,
});

function reset() {
  Object.assign(appUpdatesStore, { report: null, checkedAt: null, checking: false, error: null, asked: null, upgrading: null, upgradeError: null, updated: null });
}
beforeEach(reset);
afterEach(() => { reset(); vi.restoreAllMocks(); });

describe('app updates (#610)', () => {
  it('is a page of Apps and asks nobody until the button is pressed', () => {
    const check = vi.spyOn(ipc, 'tauriCheckAppUpdates');
    expect(routeEntry('app-updates')?.under).toBe('applications');
    expect(pagesListedUnder('applications').map((page) => page.route)).toEqual(['app-updates', 'developer-tools', 'startup-items']);
    const { body } = render(AppUpdatesView);
    expect(text(body)).toContain('Check for updates');
    expect(text(body)).toContain('stays on this Mac');
    expect(check).not.toHaveBeenCalled();
  });

  it('gives each app its own next step and never calls an unanswered one up to date', async () => {
    vi.useFakeTimers();
    const pending = createAppUpdatesMock().check();
    await vi.runAllTimersAsync();
    vi.useRealTimers();
    appUpdatesStore.report = await pending;
    const { body } = render(AppUpdatesView);
    const page = text(body);
    expect(page).toContain('5 apps have an update');
    for (const label of ['Update Obsidian', 'Open AlDente to update it', 'Open the website of Figma', 'Copy the update command for Docker']) {
      expect(labelled(body, label), label).not.toBe('');
    }
    const groups = groupAppUpdates(appUpdatesStore.report.apps);
    expect(groups.current.map((row) => row.name)).toEqual(['Warp', 'Zed']);
    expect(groups.unclear.map(unclearReason)).toEqual(['Nobody publishes its version where neati can look', '3.0 needs macOS 28.0']);
  });

  it('says so when nothing was found and when the catalogue was missing', () => {
    appUpdatesStore.report = { apps: [], catalogue_read: false };
    const page = text(render(AppUpdatesView).body);
    expect(page).toContain('No updates found');
    expect(page).toContain('Homebrew’s list did not answer');
  });

  it('updates the version it asked about, and keeps the question open when it fails', async () => {
    const store = new AppUpdatesStore();
    store.report = { apps: [app({})], catalogue_read: true };
    const upgrade = vi.spyOn(ipc, 'tauriUpgradeApp').mockRejectedValueOnce(new Error('Quit Tool first, then update it.'));
    store.ask(store.report.apps[0]);
    expect(upgrade).not.toHaveBeenCalled();
    await store.upgrade();
    expect(store.upgradeError).toBe('Quit Tool first, then update it.');
    expect(store.asked?.id).toBe('a');

    upgrade.mockResolvedValueOnce({ app: app({ installed_version: '2.0', status: { kind: 'current' }, step: { kind: 'none' } }), problem: null });
    await store.upgrade();
    expect(upgrade).toHaveBeenLastCalledWith('a', '2.0');
    expect(store.asked).toBeNull();
    expect(store.updated?.installed_version).toBe('2.0');
    expect(store.report?.apps[0].installed_version).toBe('2.0');
  });

  it('shows the version that is really there when Homebrew stopped short of the offered one', async () => {
    const store = new AppUpdatesStore();
    store.report = { apps: [app({})], catalogue_read: true };
    const problem = 'Tool is version 1.5 now, not 2.0.';
    const upgrade = vi.spyOn(ipc, 'tauriUpgradeApp').mockResolvedValueOnce({ app: app({ installed_version: '1.5' }), problem });
    store.ask(store.report.apps[0]);
    await store.upgrade();
    expect(store.updated).toBeNull();
    expect(store.upgradeError).toBe(problem);
    expect(store.asked?.installed_version).toBe('1.5');
    expect(store.report?.apps[0].installed_version).toBe('1.5');

    // A version that cannot be compared leaves nothing to ask again.
    const unclear = app({ installed_version: '2026.1', status: { kind: 'unclear', doubt: 'different_numbers' }, step: { kind: 'none' } });
    upgrade.mockResolvedValueOnce({ app: unclear, problem });
    await store.upgrade();
    expect(store.asked).toBeNull();
    expect(store.updated).toBeNull();
    expect(store.error).toBe(problem);
    expect(groupAppUpdates(store.report!.apps).unclear).toHaveLength(1);
  });

  it('starts one update at a time and no check during it', () => {
    const report = { apps: [app({})], catalogue_read: true };
    Object.assign(appUpdatesStore, { report, upgrading: report.apps[0] });
    appUpdatesStore.ask(report.apps[0]);
    expect(appUpdatesStore.asked).toBeNull();
    expect(isDisabled(labelled(render(AppUpdatesView).body, 'Update Tool'))).toBe(true);
  });
});
