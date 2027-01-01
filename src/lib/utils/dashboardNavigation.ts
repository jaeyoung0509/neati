import type { PlatformCapabilities } from '../models/types';
import type { CrewName } from './crew';

/**
 * Navigation model (#579, simplified in #606): Home, one section for each of
 * the five crew members, and Settings. A section has at most three tabs: the
 * places people go back and forth between. Every other view is a page `under`
 * the tab someone would look in for it, opened from a row there and left
 * through one Back control. Route ids are unchanged, so the tray, the Quick
 * Panel and saved deep links keep working.
 */
export type SectionId = 'home' | 'caches' | 'projects' | 'worktrees' | 'usage' | 'awake' | 'settings';

export interface SectionRoute {
  /** The route this tab or page opens. */
  route: string;
  label: string;
  /** The tab this page opens from; a route without one is a tab. */
  under?: string;
  /**
   * What the page is for, on its row under the tab. A page without a note has
   * its own row in that tab's view, with a live reading.
   */
  note?: string;
  /** Who works on this page, when it is not the section's own member. */
  crew?: CrewName;
  /**
   * The capability this page cannot work without; a page without one always
   * opens. `memory` needs what This Mac needs, because it is that page's detail.
   */
  needs?: PageCapability;
  /** What must also be readable, for the pages about installed apps. */
  reads?: PageCapability;
}

type PageCapability = keyof Omit<PlatformCapabilities, 'platform'>;

export interface SectionDef {
  id: SectionId;
  label: string;
  /** Who does this section's work. */
  crew?: { who: CrewName; name: string };
  routes: readonly SectionRoute[];
}

export const SECTIONS: readonly SectionDef[] = [
  {
    id: 'home',
    label: 'Home',
    routes: [
      { route: 'overview', label: 'Home' },
      { route: 'share', label: 'Send & receive', under: 'overview', crew: 'bricks', needs: 'file_share' },
    ],
  },
  {
    id: 'caches',
    label: 'Caches',
    crew: { who: 'dusty', name: 'Dusty' },
    routes: [
      { route: 'storage', label: 'Caches', needs: 'cleanup' },
      { route: 'docker', label: 'Containers', under: 'storage', note: 'Images and volumes Docker keeps', needs: 'docker' },
      { route: 'models', label: 'Models', under: 'storage', note: 'AI models downloaded to this Mac', needs: 'local_models' },
      { route: 'temporary', label: 'Temporary folders', under: 'storage', note: 'What tools and agents left behind', needs: 'cleanup' },
    ],
  },
  {
    id: 'projects',
    label: 'Apps & projects',
    crew: { who: 'bricks', name: 'Bricks' },
    routes: [
      { route: 'applications', label: 'Apps', needs: 'cleanup', reads: 'installed_apps' },
      { route: 'app-updates', label: 'Updates', under: 'applications', note: 'Which apps have a newer version', needs: 'cleanup', reads: 'installed_apps' },
      { route: 'developer-tools', label: 'Developer tools', under: 'applications', note: 'Command-line tools, Rust and Claude Code versions', needs: 'cleanup', reads: 'installed_apps' },
      { route: 'startup-items', label: 'Opens at login', under: 'applications', note: 'What starts by itself, and turning it off', needs: 'cleanup', reads: 'installed_apps' },
      { route: 'developer-artifacts', label: 'Projects', needs: 'developer_artifacts' },
      { route: 'large-files', label: 'Large files', needs: 'cleanup' },
      { route: 'disk-map', label: 'Disk map', under: 'large-files', note: 'What fills this Mac, folder by folder', needs: 'cleanup' },
      { route: 'identical-files', label: 'Identical files', under: 'large-files', note: 'Copies that can share one place on the disk', needs: 'cleanup' },
    ],
  },
  {
    id: 'worktrees',
    label: 'Worktrees',
    crew: { who: 'twig', name: 'Twig' },
    routes: [
      { route: 'worktrees', label: 'Worktrees', needs: 'developer_artifacts' },
      { route: 'sessions', label: 'Sessions', needs: 'ai_integrations' },
    ],
  },
  {
    id: 'usage',
    label: 'Usage',
    crew: { who: 'tally', name: 'Tally' },
    routes: [
      { route: 'projects', label: 'Usage', needs: 'ai_integrations' },
      { route: 'performance', label: 'This Mac', needs: 'memory_metrics' },
      { route: 'workspaces', label: 'Workspaces', under: 'projects', note: 'Projects your agents worked in', needs: 'ai_integrations' },
      { route: 'ai_control', label: 'Controls', under: 'projects', note: 'Budgets, alerts and safety checks', needs: 'ai_integrations' },
      { route: 'cpu', label: 'CPU', under: 'performance', needs: 'cpu_metrics' },
      { route: 'memory', label: 'Memory', under: 'performance', needs: 'memory_metrics' },
      { route: 'battery', label: 'Battery', under: 'performance', needs: 'battery_metrics' },
      { route: 'disks', label: 'Disks', under: 'performance', needs: 'cleanup' },
      { route: 'development_servers', label: 'Ports', under: 'performance', note: 'Servers still listening, and what started them', needs: 'development_ports' },
    ],
  },
  {
    id: 'awake',
    label: 'Keep awake',
    crew: { who: 'hoot', name: 'Hoot' },
    routes: [{ route: 'awake', label: 'Keep awake', needs: 'keep_awake' }],
  },
  { id: 'settings', label: 'Settings', routes: [{ route: 'settings', label: 'Settings' }] },
];

const ROUTES: ReadonlyMap<string, SectionRoute> = new Map(
  SECTIONS.flatMap((section) => section.routes.map((entry) => [entry.route, entry] as const)),
);

/** The tab or page that shows `route`, after legacy ids are normalized. */
export function routeEntry(route: string): SectionRoute | undefined {
  const normalized = normalizeDashboardTab(route);
  return ROUTES.get(normalized === 'usage' ? 'projects' : normalized);
}

/** A section's tabs, in order. */
export function sectionTabs(section: SectionDef): SectionRoute[] {
  return section.routes.filter((entry) => !entry.under);
}

/** The pages listed on a tab as rows. */
export function pagesListedUnder(tab: string): SectionRoute[] {
  return [...ROUTES.values()].filter((entry) => entry.under === tab && entry.note);
}

/** The section tab that shows `route` or lists the page it opens. */
export function sectionTabForRoute(route: string): string {
  const entry = routeEntry(route);
  return entry?.under ?? entry?.route ?? route;
}

export function sectionForRoute(route: string): SectionDef {
  const tab = sectionTabForRoute(route);
  return SECTIONS.find((section) => section.routes.some((entry) => entry.route === tab)) ?? SECTIONS[0];
}

/**
 * Where a section opens: the tab last used there when it is still available,
 * otherwise its first available tab, and a page only when no tab can open.
 */
export function sectionEntryRoute(
  section: SectionDef,
  lastTab: string | undefined,
  isAvailable: (route: string) => boolean,
): string | null {
  const tabs = sectionTabs(section);
  if (lastTab && tabs.some((entry) => entry.route === lastTab) && isAvailable(lastTab)) return lastTab;
  return [...tabs, ...section.routes].find((entry) => isAvailable(entry.route))?.route ?? null;
}

export type DashboardStage = 'core' | 'beta';

/**
 * v1 is storage cleanup, the readings that explain it, and Keep Awake. The
 * destinations below work, but their data is advisory or depends on tools
 * neati only observes, so they are labelled Beta rather than hidden.
 */
const BETA_ROUTES: ReadonlySet<string> = new Set([
  'projects',
  'usage',
  'sessions',
  'ai_control',
  'docker',
  'models',
  'development_servers',
  'workspaces',
]);

export const BETA_NOTE = 'Beta: this view works, but its data depends on other tools and may be incomplete.';

export function dashboardStage(tab: string): DashboardStage {
  return BETA_ROUTES.has(normalizeDashboardTab(tab)) ? 'beta' : 'core';
}

/** Names the backend and saved settings use for a page that has another id here. */
const ROUTE_ALIASES: Readonly<Record<string, string>> = {
  disk: 'disks',
  developer_artifacts: 'developer-artifacts',
  large_files: 'large-files',
};

/** The id of the page a backend route, saved tab or deep link names. */
export function normalizeDashboardTab(tab: string): string {
  return Object.hasOwn(ROUTE_ALIASES, tab) ? ROUTE_ALIASES[tab] : tab;
}

/** Home first; otherwise the first tab this platform can open, then any page. */
export function initialDashboardRoute(isAvailable: (route: string) => boolean): string {
  const entries = [...SECTIONS.flatMap(sectionTabs), ...ROUTES.values()];
  return entries.find((entry) => entry.route !== 'settings' && isAvailable(entry.route))?.route ?? 'settings';
}

/** The name a route shows under, so loading copy uses the same one. */
export function sectionRouteLabel(route: string): string {
  return routeEntry(route)?.label ?? route;
}

/** The page component that renders a route in the main window. */
export type DashboardView =
  | 'overview'
  | 'storage'
  | 'docker'
  | 'models'
  | 'temporary'
  | 'developer-artifacts'
  | 'large-files'
  | 'disk-map'
  | 'identical-files'
  | 'applications'
  | 'app-updates'
  | 'developer-tools'
  | 'startup-items'
  | 'share'
  | 'worktrees'
  | 'sessions'
  | 'development_servers'
  | 'projects'
  | 'performance'
  | 'disks'
  | 'awake'
  | 'ai_control'
  | 'settings';

/** Routes that open inside another route's page. */
const VIEW_OWNER: Readonly<Record<string, DashboardView>> = {
  memory: 'performance',
  cpu: 'performance',
  battery: 'performance',
  usage: 'projects',
  workspaces: 'projects',
};

/** The view that renders a shell route. Unknown ids render nothing. */
export function dashboardViewForRoute(route: string): DashboardView | null {
  if (Object.hasOwn(VIEW_OWNER, route)) return VIEW_OWNER[route];
  return ROUTES.has(route) ? (route as DashboardView) : null;
}
