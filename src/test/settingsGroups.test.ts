import { afterEach, describe, expect, it } from 'vitest';
import { render } from 'svelte/server';
import SettingsView from '../routes/dashboard/SettingsView.svelte';
import { SETTINGS_GROUPS, findSettings, settingsPageStore, type SettingsPage } from '../lib/stores/settingsPage.svelte';

const PAGES = SETTINGS_GROUPS.flatMap((group) => group.pages);

/** Text each page must show, and only that page. */
const MARKERS: Record<SettingsPage, string[]> = {
  rules: ['In your project folders'],
  schedule: ['Clean automatically'],
  access: ['Coverage'],
  history: [],
  accounts: [],
  alerts: [],
  'command-line': [],
  appearance: ['aria-label="Theme"'],
  'quick-panel': [],
  updates: ['Open source, no analytics'],
  diagnostics: ['Logs on this Mac'],
};

describe('Settings as one page per subject (#579)', () => {
  afterEach(() => { settingsPageStore.current = 'rules'; });

  it('lists every page once, in three groups', () => {
    expect(SETTINGS_GROUPS.map((group) => group.label)).toEqual(['Cleanup', 'Agents', 'App']);
    expect(new Set(PAGES.map((page) => page.id)).size).toBe(PAGES.length);
    expect(PAGES.map((page) => page.id).sort()).toEqual(Object.keys(MARKERS).sort());
  });

  it('shows each page under its own title, and each setting on exactly one page', () => {
    for (const page of PAGES) {
      const { body } = render(SettingsView, { props: { page: page.id } });
      expect(body, page.id).toMatch(new RegExp(`<h1[^>]*>(?:<!--.*?-->)*${page.label}(?:<!--.*?-->)*</h1>`));
      for (const [owner, markers] of Object.entries(MARKERS)) {
        for (const marker of markers) {
          if (owner === page.id) expect(body, `${marker} on ${page.id}`).toContain(marker);
          else expect(body, `${marker} not on ${page.id}`).not.toContain(`>${marker}<`);
        }
      }
    }
  });

  it('finds a page by a word its label does not say', () => {
    const found = (query: string) => findSettings(query).flatMap((group) => group.pages.map((page) => page.id));
    expect(found('node_modules')).toEqual(['rules']);
    expect(found('full disk')).toEqual(['access']);
    expect(found('OPENROUTER')).toEqual(['accounts']);
    expect(found('')).toHaveLength(PAGES.length);
    expect(found('no such setting')).toEqual([]);
  });
});
