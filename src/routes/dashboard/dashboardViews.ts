import { lazyComponent } from '../../lib/utils/lazyComponent';
import { sectionRouteLabel, type DashboardView } from '../../lib/utils/dashboardNavigation';

/**
 * Main-window views whose code loads the first time they open (#540). Clean →
 * Caches (the window's first screen) and Home → Overview stay in the
 * dashboard chunk so neither waits for a download; every other view is its
 * own chunk. Each import below is the only reference to its view, so a static
 * import elsewhere would quietly fold it back into the first chunk.
 */
export const lazyDashboardViews = {
  performance: lazyComponent(sectionRouteLabel('performance'), () => import('./PerformanceView.svelte')),
  docker: lazyComponent(sectionRouteLabel('docker'), () => import('./DockerView.svelte')),
  models: lazyComponent(sectionRouteLabel('models'), () => import('./ModelsView.svelte')),
  projects: lazyComponent(sectionRouteLabel('projects'), () => import('./ProjectCockpitView.svelte')),
  sessions: lazyComponent(sectionRouteLabel('sessions'), () => import('./AgentSessionsView.svelte')),
  ai_control: lazyComponent(sectionRouteLabel('ai_control'), () => import('./AiControlCenterView.svelte')),
  development_servers: lazyComponent(
    sectionRouteLabel('development_servers'),
    () => import('./DevelopmentServersView.svelte'),
  ),
  awake: lazyComponent(sectionRouteLabel('awake'), () => import('./AwakeView.svelte')),
  share: lazyComponent(sectionRouteLabel('share'), () => import('./ShareView.svelte')),
  settings: lazyComponent(sectionRouteLabel('settings'), () => import('./SettingsView.svelte')),
} satisfies Partial<Record<DashboardView, unknown>>;

/** Views the dashboard chunk renders without a loading step. */
export const EAGER_DASHBOARD_VIEWS: readonly DashboardView[] = ['overview', 'storage'];

/** A cache category's detail page, opened from Caches or Settings. */
export const lazyCategoryDetailView = lazyComponent('category', () => import('./CategoryDetailView.svelte'));

/** Clean's workflows beside Caches; StorageView shows one at a time. */
export const lazyStorageViews = {
  'developer-artifacts': lazyComponent(
    sectionRouteLabel('developer-artifacts'),
    () => import('./DeveloperArtifactsView.svelte'),
  ),
  'large-files': lazyComponent(sectionRouteLabel('large-files'), () => import('./LargeFilesView.svelte')),
  applications: lazyComponent(sectionRouteLabel('applications'), () => import('./ApplicationsView.svelte')),
  disks: lazyComponent(sectionRouteLabel('disks'), () => import('./DiskView.svelte')),
};
