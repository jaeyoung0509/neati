import { lazyComponent } from '../../lib/utils/lazyComponent';
import { sectionRouteLabel, type DashboardView } from '../../lib/utils/dashboardNavigation';

/**
 * Main-window views whose code loads the first time they open (#540). Home (the
 * window's first screen) and Caches stay in the dashboard chunk so neither
 * waits for a download; every other view is its own chunk. Each import below is
 * the only reference to its view, so a static import elsewhere would quietly
 * fold it back into the first chunk.
 */
export const lazyDashboardViews = {
  docker: lazyComponent(sectionRouteLabel('docker'), () => import('./DockerView.svelte')),
  models: lazyComponent(sectionRouteLabel('models'), () => import('./ModelsView.svelte')),
  temporary: lazyComponent(sectionRouteLabel('temporary'), () => import('./TemporaryStorageView.svelte')),
  'developer-artifacts': lazyComponent(
    sectionRouteLabel('developer-artifacts'),
    () => import('./DeveloperArtifactsView.svelte'),
  ),
  'large-files': lazyComponent(sectionRouteLabel('large-files'), () => import('./LargeFilesView.svelte')),
  'disk-map': lazyComponent(sectionRouteLabel('disk-map'), () => import('./DiskMapView.svelte')),
  'identical-files': lazyComponent(sectionRouteLabel('identical-files'), () => import('./IdenticalFilesView.svelte')),
  applications: lazyComponent(sectionRouteLabel('applications'), () => import('./ApplicationsView.svelte')),
  'developer-tools': lazyComponent(sectionRouteLabel('developer-tools'), () => import('./DeveloperToolsView.svelte')),
  'app-updates': lazyComponent(sectionRouteLabel('app-updates'), () => import('./AppUpdatesView.svelte')),
  'startup-items': lazyComponent(sectionRouteLabel('startup-items'), () => import('./StartupItemsView.svelte')),
  share: lazyComponent(sectionRouteLabel('share'), () => import('./ShareView.svelte')),
  worktrees: lazyComponent(sectionRouteLabel('worktrees'), () => import('./WorktreesView.svelte')),
  sessions: lazyComponent(sectionRouteLabel('sessions'), () => import('./AgentSessionsView.svelte')),
  development_servers: lazyComponent(
    sectionRouteLabel('development_servers'),
    () => import('./DevelopmentServersView.svelte'),
  ),
  projects: lazyComponent(sectionRouteLabel('projects'), () => import('./ProjectCockpitView.svelte')),
  performance: lazyComponent(sectionRouteLabel('performance'), () => import('./PerformanceView.svelte')),
  disks: lazyComponent(sectionRouteLabel('disks'), () => import('./DiskView.svelte')),
  awake: lazyComponent(sectionRouteLabel('awake'), () => import('./AwakeView.svelte')),
  ai_control: lazyComponent(sectionRouteLabel('ai_control'), () => import('./AiControlCenterView.svelte')),
  settings: lazyComponent(sectionRouteLabel('settings'), () => import('./SettingsView.svelte')),
} satisfies Partial<Record<DashboardView, unknown>>;

/** Views the dashboard chunk renders without a loading step. */
export const EAGER_DASHBOARD_VIEWS: readonly DashboardView[] = ['overview', 'storage'];

/** A cache category's detail page, opened from Caches or Settings. */
export const lazyCategoryDetailView = lazyComponent('category', () => import('./CategoryDetailView.svelte'));
