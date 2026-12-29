import type { CrewName } from './crew';

/**
 * Navigation model (#579, owner direction 2026-12-27; supersedes #519): Home,
 * one section for each of the four crew members, and Settings. A section names
 * the one job its member does; its routes are tabs at the top of the page, so
 * nothing waits in a menu. Route ids are unchanged, so the tray, the Quick
 * Panel and saved deep links keep working.
 */
export type SectionId = 'home' | 'caches' | 'projects' | 'worktrees' | 'usage' | 'settings';

export interface SectionRoute {
  /** The route a section tab opens. */
  route: string;
  label: string;
}

export interface SectionDef {
  id: SectionId;
  label: string;
  /** Who does this section's work. */
  crew?: { who: CrewName; name: string };
  routes: readonly SectionRoute[];
}

export const SECTIONS: readonly SectionDef[] = [
  { id: 'home', label: 'Home', routes: [{ route: 'overview', label: 'Home' }] },
  {
    id: 'caches',
    label: 'Caches',
    crew: { who: 'dusty', name: 'Dusty' },
    routes: [
      { route: 'storage', label: 'Caches' },
      { route: 'docker', label: 'Containers' },
      { route: 'models', label: 'Models' },
      { route: 'temporary', label: 'Temporary' },
    ],
  },
  {
    id: 'projects',
    label: 'Apps & projects',
    crew: { who: 'bricks', name: 'Bricks' },
    routes: [
      { route: 'applications', label: 'Apps' },
      { route: 'developer-artifacts', label: 'Projects' },
      { route: 'large-files', label: 'Large files' },
      { route: 'share', label: 'Send files' },
    ],
  },
  {
    id: 'worktrees',
    label: 'Worktrees',
    crew: { who: 'twig', name: 'Twig' },
    routes: [
      { route: 'worktrees', label: 'Worktrees' },
      { route: 'sessions', label: 'Sessions' },
      { route: 'development_servers', label: 'Ports' },
    ],
  },
  {
    id: 'usage',
    label: 'Usage',
    crew: { who: 'tally', name: 'Tally' },
    routes: [
      { route: 'projects', label: 'Usage' },
      { route: 'performance', label: 'This Mac' },
      { route: 'disks', label: 'Disks' },
      { route: 'awake', label: 'Keep awake' },
      { route: 'ai_control', label: 'Controls' },
    ],
  },
  { id: 'settings', label: 'Settings', routes: [{ route: 'settings', label: 'Settings' }] },
];

/** Detail routes that live inside a section tab's view. */
const ROUTE_TAB_OWNER: Readonly<Record<string, string>> = {
  memory: 'performance',
  cpu: 'performance',
  battery: 'performance',
  usage: 'projects',
};

/** The section tab that shows `route`, after legacy ids are normalized. */
export function sectionTabForRoute(route: string): string {
  if (route === 'memory') return 'performance';
  const normalized = normalizeDashboardTab(route);
  return ROUTE_TAB_OWNER[normalized] ?? normalized;
}

export function sectionForRoute(route: string): SectionDef {
  const tab = sectionTabForRoute(route);
  return SECTIONS.find((section) => section.routes.some((entry) => entry.route === tab)) ?? SECTIONS[0];
}

/**
 * Where a section opens: the route last shown there when it is still
 * available, otherwise its first available tab.
 */
export function sectionEntryRoute(
  section: SectionDef,
  lastRoute: string | undefined,
  isAvailable: (route: string) => boolean,
): string | null {
  if (lastRoute && sectionForRoute(lastRoute).id === section.id && isAvailable(lastRoute)) {
    return lastRoute;
  }
  return section.routes.find((entry) => isAvailable(entry.route))?.route ?? null;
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
]);

export const BETA_NOTE = 'Beta: this view works, but its data depends on other tools and may be incomplete.';

export function dashboardStage(tab: string): DashboardStage {
  return BETA_ROUTES.has(normalizeDashboardTab(tab)) ? 'beta' : 'core';
}

/**
 * Normalizes a persisted dashboard tab id. `disk` predates the Disks sub-tab
 * and `memory` predates the Performance page, so both keep working for saved
 * settings and deep links.
 */
export function normalizeDashboardTab(tab: string): string {
  if (tab === 'disk') return 'disks';
  if (tab === 'memory') return 'performance';
  return tab;
}

/** Home first; otherwise the first route this platform can open. */
export function initialDashboardRoute(isAvailable: (route: string) => boolean): string {
  for (const section of SECTIONS) {
    const route = section.routes.find((entry) => isAvailable(entry.route))?.route;
    if (route) return route;
  }
  return 'settings';
}

/** The tab label a route shows under, so loading copy uses the same name. */
export function sectionRouteLabel(route: string): string {
  const tab = sectionTabForRoute(route);
  for (const section of SECTIONS) {
    const entry = section.routes.find((candidate) => candidate.route === tab);
    if (entry) return entry.label;
  }
  return tab;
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
  | 'applications'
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
};

/** The view that renders a shell route. Unknown ids render nothing. */
export function dashboardViewForRoute(route: string): DashboardView | null {
  if (Object.hasOwn(VIEW_OWNER, route)) return VIEW_OWNER[route];
  return SECTIONS.some((section) => section.routes.some((entry) => entry.route === route)) ? (route as DashboardView) : null;
}
