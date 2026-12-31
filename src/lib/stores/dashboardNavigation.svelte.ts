import type { CategoryResult } from '../models/types';
import {
  initialDashboardRoute,
  normalizeDashboardTab,
  routeEntry,
  sectionEntryRoute,
  sectionForRoute,
  sectionRouteLabel,
  sectionTabForRoute,
  type SectionDef,
  type SectionId,
} from '../utils/dashboardNavigation';
import { agentActivityStore } from './agentActivity.svelte';
import { platformCapabilitiesStore } from './platformCapabilities.svelte';

export interface WayBack {
  label: string;
  leave: () => void;
}

/**
 * Where the main window is, what it may open, and the way back. The window
 * itself only draws this and moves the focus.
 */
export class DashboardNavigation {
  tab = $state('overview');
  /** The kind of cache opened from Caches, over its tab. */
  category = $state<CategoryResult | null>(null);
  // SSR has no side effects, so render the existing dashboard shape for
  // snapshot tests. Browser mounts wait for the backend capability response
  // before mounting any platform-sensitive child route.
  ready = $state(typeof window === 'undefined');
  /** Where the open page was opened from, when that is not its own tab. */
  private openedFrom = $state<string | null>(null);
  /** The tab each section last showed, so returning to it resumes there. */
  private lastTab = $state<Partial<Record<SectionId, string>>>({});
  /** The page Settings was opened from; leaving Settings returns there. */
  private beforeSettings = 'overview';

  /**
   * Derived from the store rather than a local flag so a failed query and an
   * unsupported platform can never be confused with each other.
   */
  get failed(): boolean {
    return platformCapabilitiesStore.error !== null && platformCapabilitiesStore.capabilities === null;
  }

  /** Whether a destination can run on this platform right now. */
  isAvailable = (route: string): boolean => {
    if (!this.ready || this.failed) return false;
    const entry = routeEntry(route);
    if (!entry) return false;
    if (entry.reads && !platformCapabilitiesStore.isInspectable(entry.reads)) return false;
    return !entry.needs || platformCapabilitiesStore.isAvailable(entry.needs);
  };

  /** Why a route is closed on this platform, when it is. */
  closedReason = (route: string): string | undefined => {
    if (this.isAvailable(route)) return undefined;
    const entry = routeEntry(route);
    const capability = entry?.reads ?? entry?.needs;
    return (capability && platformCapabilitiesStore.feature(capability)?.reason) ?? 'Unavailable on this platform';
  };

  isSectionAvailable = (section: SectionDef): boolean =>
    section.routes.some((entry) => this.isAvailable(entry.route));

  /**
   * A page under a tab, a cache category or a workspace shows one Back control
   * where the tabs were, so there is never more than one row to choose from.
   * `leaveTo` returns to a tab; the window moves the focus with it.
   */
  back(leaveTo: (route: string) => void): WayBack | null {
    if (this.category) return { label: sectionRouteLabel(this.tab), leave: () => (this.category = null) };
    const page = routeEntry(this.tab);
    if (!page?.under) return null;
    if (this.tab === 'workspaces' && agentActivityStore.selectedProject) {
      return { label: page.label, leave: () => agentActivityStore.selectProject(null) };
    }
    // Never a way back to a tab this system cannot open; the tabs show instead.
    const target = [this.openedFrom, page.under].find((route) => route && this.isAvailable(route));
    return target ? { label: sectionRouteLabel(target), leave: () => leaveTo(target) } : null;
  }

  /** The first page this platform can open; an unsupported one never mounts. */
  start() {
    this.tab = initialDashboardRoute(this.isAvailable);
  }

  open(route: string) {
    const tab = normalizeDashboardTab(route);
    if (!this.isAvailable(tab)) return;
    if (tab === 'settings' && this.tab !== 'settings') this.beforeSettings = this.tab;
    // A page remembers who opened it: Memory goes back to Home from Home and to
    // This Mac from This Mac. One page opening another goes back to that page.
    if (tab !== this.tab) this.openedFrom = routeEntry(tab)?.under && this.tab !== 'settings' ? this.tab : null;
    this.tab = tab;
    this.category = null;
    this.lastTab[sectionForRoute(tab).id] = sectionTabForRoute(tab);
  }

  /** Returns to a page without leaving a trail to the one being left. */
  returnTo(route: string) {
    this.open(route);
    this.openedFrom = null;
  }

  openSection = (section: SectionDef) => {
    const route = sectionEntryRoute(section, this.lastTab[section.id], this.isAvailable);
    if (route) this.open(route);
  };

  openCategory(category: CategoryResult) {
    this.open('storage');
    this.category = category;
  }

  leaveSettings = () => this.open(this.beforeSettings);
}
