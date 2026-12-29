import { describe, expect, it } from 'vitest';
import type { InstalledApp } from '../lib/models/types';
import { appFacts, observedSize, shortPath, sortApps } from '../lib/utils/installedApps';

const now = Math.floor(Date.now() / 1000);
const app = (name: string, extra: Partial<InstalledApp> = {}) => ({
  id: name, name, version: null, allocated_size: 1, last_opened_at: null, is_running: false, is_system_protected: false, ...extra,
} as InstalledApp);

describe('installed apps (#604)', () => {
  const apps = [
    app('Undated', { allocated_size: 5 }),
    app('Recent', { allocated_size: 9, last_opened_at: now - 60 }),
    app('Forgotten', { allocated_size: 2, last_opened_at: now - 86_400 * 400 }),
    app('Running', { allocated_size: 7, last_opened_at: now - 86_400 * 500, is_running: true }),
  ];
  const order = (by: Parameters<typeof sortApps>[1]) => sortApps(apps, by).map((item) => item.name);

  it('sorts by size, name and by how long an app was left closed', () => {
    expect(order('size')).toEqual(['Recent', 'Running', 'Undated', 'Forgotten']);
    expect(order('name')).toEqual(['Forgotten', 'Recent', 'Running', 'Undated']);
    // No record is not proof of disuse, and an open app is in use whatever its date.
    expect(order('unused')).toEqual(['Forgotten', 'Recent', 'Undated', 'Running']);
    expect(apps[0].name).toBe('Undated');
  });

  it('says when an app was last opened, and when macOS does not know', () => {
    expect(appFacts(apps[3])).toBe('Open now');
    expect(appFacts(apps[0])).toBe('No record of it being opened');
    expect(appFacts(app('New', { version: '1.2', last_opened_at: now - 60 }))).toMatch(/^Opened .+ · Version 1\.2$/);
    expect(appFacts(app('neati', { is_system_protected: true }))).toBe('This is neati');
  });

  it('never states a partial size as whole', () => {
    expect(observedSize(1024, 'fresh')).toBe('1 KB');
    expect(observedSize(1024, 'partial')).toBe('≥ 1 KB');
    expect(observedSize(0, 'unavailable')).toBe('Size unavailable');
  });

  it('shortens only the home folder', () => {
    expect(shortPath('/Users/sam/Library/Caches/x')).toBe('~/Library/Caches/x');
    expect(shortPath('/Applications/X.app')).toBe('/Applications/X.app');
  });
});
