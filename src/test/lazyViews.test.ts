import { afterEach, describe, expect, it, vi } from 'vitest';
import { readFileSync } from 'node:fs';
import { render } from 'svelte/server';
import type { Component } from 'svelte';
import { goldenCapabilitiesByPlatform } from '../lib/models/platformCapabilities';
import { platformCapabilitiesStore } from '../lib/stores/platformCapabilities.svelte';
import {
  SECTIONS,
  dashboardViewForRoute,
  sectionRouteLabel,
  type DashboardView,
} from '../lib/utils/dashboardNavigation';
import { lazyComponent } from '../lib/utils/lazyComponent';
import LazyViewHost from './fixtures/LazyViewHost.svelte';
import LazyViewContent from './fixtures/LazyViewContent.svelte';
import {
  EAGER_DASHBOARD_VIEWS,
  lazyCategoryDetailView,
  lazyDashboardViews,
  lazyStorageViews,
} from '../routes/dashboard/dashboardViews';

// Every route the shell can hold: the section tabs plus the detail routes the
// tray, the Quick Panel, Overview and Settings open directly.
const DETAIL_ROUTES = ['memory', 'cpu', 'battery', 'usage'];
const ALL_ROUTES = [...SECTIONS.flatMap((section) => section.routes.map((entry) => entry.route)), ...DETAIL_ROUTES];

const noop = () => undefined;
/** Props each view needs to render; the titles are the section tab names (#462). */
const VIEW_PROPS: Record<string, Record<string, unknown>> = {
  performance: { onNavigateTab: noop },
  projects: { onNavigateTab: noop },
  ai_control: { onNavigateTab: noop },
  settings: { onCategory: noop, onNavigate: noop },
  'developer-artifacts': { onBack: noop },
  'large-files': { onBack: noop },
  applications: { onBack: noop },
  disks: { onReviewCategory: noop, onBack: noop },
};

afterEach(() => platformCapabilitiesStore.reset());

describe('Dashboard views load on first use (#540)', () => {
  it('renders every shell route through an eager or lazily loaded view', () => {
    for (const route of ALL_ROUTES) {
      const view = dashboardViewForRoute(route);
      expect(view, route).not.toBeNull();
      const lazy = Object.hasOwn(lazyDashboardViews, view!);
      expect(EAGER_DASHBOARD_VIEWS.includes(view!) || lazy, route).toBe(true);
      expect(EAGER_DASHBOARD_VIEWS.includes(view!) && lazy, `${route} is either eager or lazy`).toBe(false);
    }
    // Unknown ids still render nothing rather than a prototype member.
    expect(dashboardViewForRoute('constructor')).toBeNull();
    expect(dashboardViewForRoute('nope')).toBeNull();
  });

  // Importing every view compiles a large part of the app on first use.
  it('loads each lazy view and renders it with the title its tab uses', { timeout: 60_000 }, async () => {
    platformCapabilitiesStore.capabilities = goldenCapabilitiesByPlatform.macos;
    const lazyViews: Array<[string, (typeof lazyDashboardViews)[keyof typeof lazyDashboardViews] | (typeof lazyStorageViews)[keyof typeof lazyStorageViews]]> = [
      ...Object.entries(lazyDashboardViews),
      ...Object.entries(lazyStorageViews),
    ];
    expect(lazyViews.length).toBeGreaterThan(0);
    for (const [route, view] of lazyViews) {
      expect(view.label, route).toBe(sectionRouteLabel(route));
      const component = (await view.load()) as Component<Record<string, unknown>>;
      expect(view.current, route).toBe(component);
      const { body } = render(component, { props: VIEW_PROPS[route] ?? {} });
      expect(body, route).toContain(`${view.label}</h1>`);
    }
  });

  it('loads the category detail page on demand', { timeout: 60_000 }, async () => {
    const component = await lazyCategoryDetailView.load();
    const { body } = render(component, {
      props: {
        categoryResult: { category: 'ai', display_name: 'AI Tools', items: [], total_bytes: 0, safe_bytes: 0, rebuild_bytes: 0, manual_bytes: 0 },
        onBack: noop,
      },
    });
    expect(body).toContain('AI Tools');
  });

  it('keeps lazily loaded views out of the dashboard chunk', () => {
    const shell = readFileSync(new URL('../routes/dashboard/Dashboard.svelte', import.meta.url), 'utf8');
    const storage = readFileSync(new URL('../routes/dashboard/StorageView.svelte', import.meta.url), 'utf8');
    const registry = readFileSync(new URL('../routes/dashboard/dashboardViews.ts', import.meta.url), 'utf8');
    const lazyFiles = [...registry.matchAll(/import\('\.\/(\w+)\.svelte'\)/g)].map((match) => match[1]);
    expect(lazyFiles).toContain('SettingsView');
    expect(lazyFiles).toContain('DeveloperArtifactsView');
    for (const file of lazyFiles) {
      // A static import anywhere in the shell folds the view back into it.
      expect(shell, file).not.toMatch(new RegExp(`import\\s+\\w+\\s+from\\s+'\\./${file}\\.svelte'`));
      expect(storage, file).not.toMatch(new RegExp(`import\\s+\\w+\\s+from\\s+'\\./${file}\\.svelte'`));
    }
    // The first screens stay in the dashboard chunk so they never wait.
    const eager: DashboardView[] = ['overview', 'storage'];
    expect(EAGER_DASHBOARD_VIEWS).toEqual(eager);
    expect(shell).toMatch(/import StorageView from '\.\/StorageView\.svelte'/);
    expect(shell).toMatch(/import OverviewView from '\.\/OverviewView\.svelte'/);
  });
});

describe('LazyView', () => {
  type Content = Component<{ greeting: string }>;

  it('names the view while its code loads and shows nothing of the view yet', () => {
    const loader = vi.fn(() => new Promise<{ default: Content }>(() => undefined));
    const { body } = render(LazyViewHost, { props: { view: lazyComponent('Containers', loader) } });
    expect(body).toContain('role="status"');
    expect(body).toContain('Opening Containers…');
    expect(body).not.toContain('from the loaded view');
  });

  it('uses the caller’s name for the loading state when one is given', () => {
    const view = lazyComponent('Settings', () => new Promise<{ default: Content }>(() => undefined));
    const { body } = render(LazyViewHost, { props: { view, label: 'Preferences' } });
    expect(body).toContain('Opening Preferences…');
  });

  it('renders an already loaded view at once, with the caller’s props', async () => {
    const view = lazyComponent('Models', async () => ({ default: LazyViewContent as Content }));
    await view.load();
    const { body } = render(LazyViewHost, { props: { view, greeting: 'Hi' } });
    expect(body).toContain('Hi from the loaded view');
    expect(body).not.toContain('Opening Models');
  });
});

describe('lazyComponent', () => {
  it('loads once and keeps the component for the next visit', async () => {
    const Fixture = (() => undefined) as unknown as Component<Record<string, never>>;
    const loader = vi.fn(async () => ({ default: Fixture }));
    const view = lazyComponent('Fixture', loader);
    expect(view.current).toBeNull();
    const [first, second] = await Promise.all([view.load(), view.load()]);
    expect(first).toBe(Fixture);
    expect(second).toBe(Fixture);
    expect(await view.load()).toBe(Fixture);
    expect(view.current).toBe(Fixture);
    expect(loader).toHaveBeenCalledTimes(1);
  });

  it('does not remember a failed load', async () => {
    const Fixture = (() => undefined) as unknown as Component<Record<string, never>>;
    const loader = vi
      .fn<() => Promise<{ default: Component<Record<string, never>> }>>()
      .mockRejectedValueOnce(new Error('chunk unavailable'))
      .mockResolvedValueOnce({ default: Fixture });
    const view = lazyComponent('Fixture', loader);
    await expect(view.load()).rejects.toThrow('chunk unavailable');
    expect(view.current).toBeNull();
    expect(await view.load()).toBe(Fixture);
    expect(loader).toHaveBeenCalledTimes(2);
  });
});
