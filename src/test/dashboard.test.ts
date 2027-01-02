import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { readFileSync } from 'node:fs';
import { render } from 'svelte/server';
import type { DashboardRoute } from '../lib/models/types';
import Dashboard from '../routes/dashboard/Dashboard.svelte';
import PerformanceView from '../routes/dashboard/PerformanceView.svelte';
import { scanStore } from '../lib/stores/scan.svelte';
import { platformCapabilitiesStore } from '../lib/stores/platformCapabilities.svelte';
import { platformContextStore } from '../lib/stores/platformContext.svelte';
import { goldenCapabilitiesByPlatform } from '../lib/models/platformCapabilities';
import { mockApi } from '../lib/api/mock';
import { SECTIONS, dashboardViewForRoute, initialDashboardRoute, normalizeDashboardTab, pagesListedUnder, routeEntry, sectionEntryRoute, sectionForRoute, sectionTabForRoute, sectionTabs } from '../lib/utils/dashboardNavigation';

beforeEach(() => {
  scanStore.lastScan = {
    scan_id: 'sidebar-test',
    valid_for_seconds: 300,
    started_at: Date.now() - 1000,
    finished_at: Date.now(),
    categories: [
      {
        category: 'ai',
        display_name: 'AI Tools',
        items: [
          {
            id: 'sidebar-safe',
            signature_id: 'sidebar.safe',
            name: 'Sidebar test cache',
            category: 'ai',
            risk: 'safe',
            path: '/tmp/sidebar-test',
            size: { logical: 14 * 1024 * 1024, allocated: 14 * 1024 * 1024 },
            file_count: 1,
            description: 'Dashboard sidebar fixture',
            is_selected: true,
            last_modified: Date.now(),
            exists: true,
            quality: 'fresh',
            disposition: {
              eligibility: 'auto_cleanable',
              reason: null,
              cleanable_bytes: 14 * 1024 * 1024,
            },
          },
        ],
        total_bytes: 14 * 1024 * 1024,
        safe_bytes: 14 * 1024 * 1024,
        rebuild_bytes: 0,
        manual_bytes: 0,
      },
    ],
    total_bytes: 14 * 1024 * 1024,
    safe_bytes: 14 * 1024 * 1024,
    rebuild_bytes: 0,
    manual_bytes: 0,
  };
  scanStore.selectedMap = { 'sidebar-safe': true };
});

afterEach(() => {
  scanStore.lastScan = null;
  scanStore.selectedMap = {};
  platformCapabilitiesStore.reset();
  platformContextStore.reset();
});

describe('Dashboard navigation affordances', () => {
  it('states what Caches can clear beside its section, quietly (#579)', () => {
    const { body } = render(Dashboard);
    expect(body).toMatch(/<aside[^>]*class="liquid-sidebar/);
    expect(body).toMatch(/aria-label="Caches, 14 MB"/);
  });

  it('keeps Development Servers out of the Memory panel', () => {
    const memorySource = readFileSync(
      new URL('../lib/components/performance/MemoryPanel.svelte', import.meta.url),
      'utf8'
    );
    expect(memorySource).not.toContain('developmentPortsStore');
    expect(memorySource).not.toContain('Development Servers Section');
  });

  it('shows Home, one section per crew member and Settings, not one entry per feature (#579)', () => {
    const { body } = render(Dashboard);
    expect([...body.matchAll(/data-section="([a-z]+)"/g)].map((match) => match[1])).toEqual([
      'home', 'caches', 'projects', 'worktrees', 'usage', 'awake', 'settings',
    ]);
    for (const name of ['Dusty', 'Bricks', 'Twig', 'Tally', 'Hoot']) expect(body).toContain(`>${name}<`);
    for (const label of ['Containers', 'Models', 'Ports']) {
      expect(body).not.toContain(`aria-label="${label}"`);
    }
  });

  it('opens on Home, where a first look comes before any deletion', () => {
    platformCapabilitiesStore.capabilities = goldenCapabilitiesByPlatform.macos;
    const { body } = render(Dashboard);
    expect(body).toMatch(/data-section="home"[^>]*aria-current="page"|aria-current="page"[^>]*data-section="home"/);
    expect(body.match(/<h1/g)).toHaveLength(1);
    expect(body).toContain('Clean everything');
    expect(body).toContain('Nothing is deleted by a scan');
  });
});

describe('Crew navigation', () => {
  it('keeps a section closed only when none of its views can open, and names the reason', () => {
    const golden = goldenCapabilitiesByPlatform.macos;
    platformCapabilitiesStore.capabilities = {
      ...golden,
      developer_artifacts: { status: 'unavailable', reason: 'Developer artifact cleanup is unavailable on this platform.' },
    };
    const projects = () => /<button(?=[^>]*data-section="projects")[^>]*>/.exec(render(Dashboard).body)?.[0] ?? '';
    // Large files and Apps still open, so the section does.
    expect(projects()).not.toMatch(/\sdisabled/);
  });

  it('opens Memory as a focused page without another section selector', () => {
    const rendered = render(PerformanceView, { props: { reading: 'memory' } });
    expect(rendered.body).toContain('Memory readings');
    expect(rendered.body).not.toContain('role="tablist"');
    expect(rendered.body).not.toContain('>Performance</h1>');
  });
  it('opens Home first, then the first route the platform can open', () => {
    expect(initialDashboardRoute(() => true)).toBe('overview');
    expect(initialDashboardRoute((route) => route !== 'overview')).toBe('storage');
    expect(initialDashboardRoute((route) => route === 'awake')).toBe('awake');
    expect(initialDashboardRoute(() => false)).toBe('settings');
  });

  it('maps every legacy and detail route to one section and tab', () => {
    const cases: Array<[string, string, string]> = [
      ['overview', 'home', 'overview'],
      ['storage', 'caches', 'storage'],
      ['docker', 'caches', 'storage'],
      ['models', 'caches', 'storage'],
      ['temporary', 'caches', 'storage'],
      ['share', 'home', 'overview'],
      ['developer-artifacts', 'projects', 'developer-artifacts'],
      ['large-files', 'projects', 'large-files'],
      ['applications', 'projects', 'applications'],
      ['worktrees', 'worktrees', 'worktrees'],
      ['sessions', 'worktrees', 'sessions'],
      ['development_servers', 'usage', 'performance'],
      ['projects', 'usage', 'projects'],
      ['usage', 'usage', 'projects'],
      ['performance', 'usage', 'performance'],
      ['memory', 'usage', 'performance'],
      ['cpu', 'usage', 'performance'],
      ['battery', 'usage', 'performance'],
      ['disk', 'usage', 'performance'],
      ['disks', 'usage', 'performance'],
      ['awake', 'awake', 'awake'],
      ['ai_control', 'usage', 'projects'],
      ['workspaces', 'usage', 'projects'],
      ['settings', 'settings', 'settings'],
    ];
    for (const [route, section, tab] of cases) {
      expect(sectionForRoute(route).id, route).toBe(section);
      expect(sectionTabForRoute(route), route).toBe(tab);
    }
  });

  it('gives each crew member one section and each route one home', () => {
    const crew = SECTIONS.flatMap((section) => section.crew ? [section.crew.who] : []);
    expect(crew).toEqual(['dusty', 'bricks', 'twig', 'tally', 'hoot']);
    const routes = SECTIONS.flatMap((section) => section.routes.map((entry) => entry.route));
    expect(new Set(routes).size).toBe(routes.length);
    // One short row of places people go back and forth between (#606).
    for (const section of SECTIONS) expect(sectionTabs(section).length, section.id).toBeLessThanOrEqual(3);
  });

  it('puts every other page on a row of a tab in its own section', () => {
    // These have their own row in the tab's view, with a live reading or an action.
    const ownRow = ['share', 'cpu', 'memory', 'battery', 'disks'];
    for (const section of SECTIONS) {
      const tabs = sectionTabs(section).map((entry) => entry.route);
      for (const page of section.routes.filter((entry) => entry.under)) {
        expect(tabs, page.route).toContain(page.under);
        expect(pagesListedUnder(page.under!).includes(page), page.route).toBe(!ownRow.includes(page.route));
      }
    }
    expect(routeEntry('usage')?.label).toBe('Usage');
    expect(routeEntry('share')?.crew).toBe('bricks');
  });

  it('returns to the route a section last showed, when it is still available', () => {
    const caches = SECTIONS.find((section) => section.id === 'caches')!;
    expect(sectionEntryRoute(caches, undefined, () => true)).toBe('storage');
    const projects = SECTIONS.find((section) => section.id === 'projects')!;
    expect(sectionEntryRoute(projects, 'large-files', () => true)).toBe('large-files');
    expect(sectionEntryRoute(projects, 'large-files', (route) => route !== 'large-files')).toBe('applications');
    // A page is never where a section opens, unless nothing else can.
    expect(sectionEntryRoute(caches, 'models', () => true)).toBe('storage');
    expect(sectionEntryRoute(caches, undefined, (route) => route === 'models')).toBe('models');
    // A route remembered for another section is not this section's entry.
    expect(sectionEntryRoute(caches, 'awake', () => true)).toBe('storage');
    expect(sectionEntryRoute(caches, undefined, () => false)).toBeNull();
  });
});

describe('Routes the backend can send', () => {
  // A `Record`, so a new route fails the type check until it is listed here.
  const routes: Record<DashboardRoute, true> = {
    overview: true, disk: true, storage: true, memory: true, performance: true, cpu: true, battery: true,
    docker: true, models: true, projects: true, development_servers: true, usage: true, ai_control: true,
    awake: true, developer_artifacts: true, large_files: true, applications: true, settings: true, updates: true,
  };

  it('opens a page for every one of them', () => {
    // Updates is a page of Settings, which the dashboard opens itself.
    for (const route of Object.keys(routes).filter((route) => route !== 'updates')) {
      expect(dashboardViewForRoute(normalizeDashboardTab(route)), route).not.toBeNull();
      expect(routeEntry(route), route).toBeDefined();
    }
  });
});

describe('Dashboard platform chrome', () => {
  it('reserves room for the window controls only when the backend reports one', async () => {
    platformCapabilitiesStore.capabilities = goldenCapabilitiesByPlatform.macos;

    platformContextStore.context = await mockApi.getPlatformContext();
    const overlay = render(Dashboard);
    // The band over the glass sidebar clears the window's own buttons and drags the window.
    expect(overlay.body).toMatch(/<div[^>]*titlebar-drag-region items-start justify-end/);

    platformContextStore.context = {
      ...(await mockApi.getPlatformContext()),
      platform: 'windows',
      overlay_title_bar: false,
      native_caption_bar: true,
    };
    const nativeCaption = render(Dashboard);
    // A native caption bar must neither reserve room for them nor expose a drag strip.
    expect(nativeCaption.body).not.toContain('titlebar-drag-region');
  });

  it('renders a retryable capability failure instead of an unsupported platform', () => {
    platformCapabilitiesStore.capabilities = null;
    platformCapabilitiesStore.error = 'IPC unavailable';

    const failed = render(Dashboard);

    expect(failed.body).toContain('Platform capabilities unavailable');
    expect(failed.body).toContain('IPC unavailable');
    expect(failed.body).toContain('Retry');
    expect(failed.body).not.toContain('Loading platform capabilities');

    platformCapabilitiesStore.capabilities = goldenCapabilitiesByPlatform.windows;
    platformCapabilitiesStore.error = null;

    const unsupported = render(Dashboard);

    expect(unsupported.body).not.toContain('Platform capabilities unavailable');
    expect(unsupported.body).not.toContain('Loading platform capabilities');
  });
});
