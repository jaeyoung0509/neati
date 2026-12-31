<script lang="ts">
  import NeatiWordmark from '../../lib/components/NeatiWordmark.svelte';
  import { onMount, tick } from 'svelte';
  import { navigationInbox } from '../../lib/utils/navigationInbox';
  import type { CategoryResult, DashboardRoute, DashboardTab, PlatformCapabilities } from '../../lib/models/types';
  import { scanStore } from '../../lib/stores/scan.svelte';
  import { projectCleanupStore } from '../../lib/stores/projectCleanup.svelte';
  import { worktreeStore } from '../../lib/stores/worktrees.svelte';
  import { agentActivityStore } from '../../lib/stores/agentActivity.svelte';
  import { awakeStore } from '../../lib/stores/awake.svelte';
  import { settingsStore } from '../../lib/stores/settings.svelte';
  import { settingsPageStore } from '../../lib/stores/settingsPage.svelte';
  import { updateStore } from '../../lib/stores/updates.svelte';
  import OnboardingDialog from '../../lib/components/OnboardingDialog.svelte';
  import { platformCapabilitiesStore } from '../../lib/stores/platformCapabilities.svelte';
  import { platformContextStore } from '../../lib/stores/platformContext.svelte';
  import Sidebar from './Sidebar.svelte';
  // The first screens (Home and Caches) render from this
  // chunk; every other view loads on first use (#540).
  import StorageView from './StorageView.svelte';
  import OverviewView from './OverviewView.svelte';
  import LazyView from '../../lib/components/LazyView.svelte';
  import { lazyCategoryDetailView, lazyDashboardViews } from './dashboardViews';
  import { APP_VERSION, formatVersion } from '../../lib/utils/version';
  import { formatBytes } from '../../lib/utils/format';
  import { routeEntry, sectionForRoute, sectionRouteLabel, sectionTabForRoute, sectionTabs, sectionEntryRoute, dashboardStage, dashboardViewForRoute, BETA_NOTE, initialDashboardRoute, normalizeDashboardTab, type SectionDef, type SectionId } from '../../lib/utils/dashboardNavigation';
  import { providePageHeaderSlot } from '../../lib/utils/pageHeaderSlot.svelte';
  import MorePages from '../../lib/components/MorePages.svelte';
  import SegmentedTabs from '../../lib/components/SegmentedTabs.svelte';
  import { isTauri, tauriStartWindowDrag, tauriTakePendingNavigation, observeDashboardNavigation } from '../../lib/utils/tauri';
  import LoadingActionContent from '../../lib/components/LoadingActionContent.svelte';
  import Button from '../../lib/components/Button.svelte';
  import { ChevronLeft, RotateCw } from '@lucide/svelte';

  /** Routes the shell can show: persisted routes plus the views only it opens. */
  type Tab =
    | DashboardRoute
    | 'large-files'
    | 'disk-map'
    | 'identical-files'
    | 'applications'
    | 'app-updates'
    | 'developer-tools'
    | 'startup-items'
    | 'developer-artifacts'
    | 'disks'
    | 'temporary'
    | 'worktrees'
    | 'cpu'
    | 'battery'
    | 'sessions'
    | 'workspaces';

  let currentTab = $state<Tab>('overview');
  let selectedCategory = $state<CategoryResult | null>(null);
  // SSR has no side effects, so render the existing dashboard shape for
  // snapshot tests. Browser mounts wait for the backend capability response
  // before mounting any platform-sensitive child route.
  let capabilitiesReady = $state(typeof window === 'undefined');
  // Derived from the store rather than a local flag so a failed query and an
  // unsupported platform can never be confused with each other.
  let capabilitiesFailed = $derived(
    platformCapabilitiesStore.error !== null && platformCapabilitiesStore.capabilities === null
  );
  let disposed = false;
  let workflowsMounted = false;
  let stopFreshness: (() => void) | undefined;
  let settings = $derived(settingsStore.settings);
  // Only the platform that actually draws an overlay title bar reserves the top
  // band or gets a drag strip; a native caption bar would otherwise show dead
  // pixels below it.
  let overlayTitleBar = $derived(platformContextStore.overlayTitleBar);

  type DashboardCapability = keyof Omit<PlatformCapabilities, 'platform'>;

  /** The tab each section last showed, so returning to it resumes there. */
  let lastRouteBySection = $state<Partial<Record<SectionId, string>>>({});
  /** The scrolling content column; a new view always starts at its top. */
  let contentColumn = $state<HTMLElement>();
  // Runs after the new view is in the DOM, so the old view's scroll offset is
  // never applied to it.
  $effect(() => {
    void currentTab;
    void selectedCategory;
    contentColumn?.scrollTo({ top: 0 });
  });
  let currentView = $derived(dashboardViewForRoute(currentTab));
  let currentSection = $derived(sectionForRoute(currentTab));
  let currentSectionTab = $derived(sectionTabForRoute(currentTab));
  let currentPage = $derived(routeEntry(currentTab));
  /** Where the open page was opened from, when that is not its own tab. */
  let openedFrom = $state<Tab | null>(null);
  // A page under a tab, a cache category or a workspace shows one Back control
  // where the tabs were, so there is never more than one row to choose from.
  let back = $derived.by((): { label: string; leave: () => void } | null => {
    if (selectedCategory) return { label: sectionRouteLabel(currentTab), leave: () => (selectedCategory = null) };
    if (!currentPage?.under) return null;
    if (currentTab === 'workspaces' && agentActivityStore.selectedProject) {
      return { label: currentPage.label, leave: () => agentActivityStore.selectProject(null) };
    }
    // Never a way back to a tab this system cannot open; the tabs show instead.
    const target = [openedFrom, currentPage.under].find((route) => route && isRouteAvailable(route));
    return target ? { label: sectionRouteLabel(target), leave: () => leavePage(target) } : null;
  });
  let backButton = $state<HTMLElement>();
  const headerSlot = providePageHeaderSlot();
  $effect.pre(() => {
    headerSlot.active = true;
    headerSlot.crew = currentPage?.crew ?? currentSection.crew?.who;
  });
  let tabs = $derived(sectionTabs(currentSection).map((entry) => ({
    id: entry.route,
    label: entry.label,
    disabled: !isRouteAvailable(entry.route),
    title: routeUnavailableReason(entry.route) ?? (dashboardStage(entry.route) === 'beta' ? BETA_NOTE : undefined),
  })));

  /** What each crew member has found, beside its name. */
  let notes = $derived.by((): Partial<Record<SectionId, string>> => {
    const finished = worktreeStore.finished.length;
    return {
      caches: scanStore.reclaimableBytes > 0 ? formatBytes(scanStore.reclaimableBytes) : undefined,
      projects: projectCleanupStore.readyBytes > 0 ? formatBytes(projectCleanupStore.readyBytes) : undefined,
      worktrees: finished > 0 ? String(finished) : undefined,
    };
  });
  let working = $derived.by((): SectionId | null => {
    if (scanStore.isCleaning) return 'caches';
    if (projectCleanupStore.phase === 'cleaning') return 'projects';
    return worktreeStore.phase === 'removing' ? 'worktrees' : null;
  });

  /**
   * One capability per destination. A route whose adapter is missing stays
   * closed, and `memory` shares the Performance page's adapter because it is
   * that page's Memory detail.
   */
  const routeCapabilities: Record<string, DashboardCapability | null> = {
    overview: null,
    settings: null,
    storage: 'cleanup',
    'large-files': 'cleanup',
    'disk-map': 'cleanup',
    'identical-files': 'cleanup',
    applications: 'cleanup',
    'app-updates': 'cleanup',
    'developer-tools': 'cleanup',
    'startup-items': 'cleanup',
    'developer-artifacts': 'developer_artifacts',
    disks: 'cleanup',
    temporary: 'cleanup',
    worktrees: 'developer_artifacts',
    performance: 'memory_metrics',
    memory: 'memory_metrics',
    cpu: 'cpu_metrics',
    battery: 'battery_metrics',
    docker: 'docker',
    models: 'local_models',
    development_servers: 'development_ports',
    projects: 'ai_integrations',
    usage: 'ai_integrations',
    sessions: 'ai_integrations',
    ai_control: 'ai_integrations',
    workspaces: 'ai_integrations',
    awake: 'keep_awake',
    share: 'file_share',
  };

  /** Pages about the installed apps, which need that list to be readable. */
  const APP_ROUTES: ReadonlySet<string> = new Set(['applications', 'app-updates', 'developer-tools', 'startup-items']);

  /** Whether a destination can run on this platform right now. */
  function isRouteAvailable(route: string): boolean {
    if (!capabilitiesReady || capabilitiesFailed) return false;
    if (APP_ROUTES.has(route) && !platformCapabilitiesStore.isInspectable('installed_apps')) return false;
    const page = normalizeDashboardTab(route);
    if (!Object.hasOwn(routeCapabilities, page)) return false;
    const capability = routeCapabilities[page];
    return !capability || platformCapabilitiesStore.isAvailable(capability);
  }

  /** Why a route is closed on this platform, when it is. */
  function routeUnavailableReason(route: string): string | undefined {
    if (isRouteAvailable(route)) return undefined;
    const capabilityName = APP_ROUTES.has(route) ? 'installed_apps' : routeCapabilities[normalizeDashboardTab(route)];
    const reason = capabilityName ? platformCapabilitiesStore.feature(capabilityName)?.reason : undefined;
    return reason ?? 'Unavailable on this platform';
  }

  function isSectionAvailable(section: SectionDef): boolean {
    return section.routes.some((entry) => isRouteAvailable(entry.route));
  }

  function selectSection(section: SectionDef) {
    const route = sectionEntryRoute(section, lastRouteBySection[section.id], isRouteAvailable);
    if (route) selectTab(route);
  }

  /**
   * Loads the backend capability matrix and, once it is known, mounts the
   * platform-sensitive workflows. Retrying after a failure repeats the same
   * path, so a transient IPC error cannot leave the dashboard permanently
   * gated and identical to an unsupported platform.
   */
  async function refreshCapabilities(force: boolean) {
    await platformCapabilitiesStore.load(force);
    if (disposed) return;

    capabilitiesReady = true;
    if (capabilitiesFailed || workflowsMounted) return;
    workflowsMounted = true;

    const cleanupAvailable = platformCapabilitiesStore.isAvailable('cleanup');
    const awakeAvailable = platformCapabilitiesStore.isAvailable('keep_awake');

    // Do not mount or invoke platform-sensitive workflows until the backend
    // has told us that the corresponding adapter is available.
    if (cleanupAvailable) {
      stopFreshness = scanStore.observeFreshness();
      // Show the cached scan immediately; the freshness timer (#128)
      // auto-rescans within ~1s if it is stale, so no deferred scan here.
      void scanStore.init();
    }
    if (awakeAvailable) void awakeStore.refresh();

    // A persisted tab may have become unavailable after an upgrade or on a
    // different platform. Start on the first available tab instead of
    // mounting an unsupported route.
    currentTab = initialDashboardRoute(isRouteAvailable) as Tab;
  }

  onMount(() => {
    let stopNavigation: (() => void) | undefined;
    const navigation = navigationInbox(tauriTakePendingNavigation, selectTab);
    void platformContextStore.load();
    void (async () => {
      if (isTauri()) {
        const stop = await observeDashboardNavigation(() => { void navigation.wake(); });
        if (disposed) { stop(); return; }
        stopNavigation = stop;
      }
      await refreshCapabilities(false);
      // The opt-in launch update check runs once per main-window lifetime.
      await settingsStore.load();
      if (!disposed) void updateStore.checkOnLaunch(settingsStore.settings.check_updates_on_launch);
      // Subscribe before the initial drain: no mount/listen race, and warm
      // windows consume later requests even when already focused.
      if (isTauri()) await navigation.activate();
    })();

    return () => {
      disposed = true;
      navigation.dispose();
      stopNavigation?.();
      stopFreshness?.();
    };
  });

  /** The page Settings was opened from; leaving Settings returns there. */
  let beforeSettings: Tab = 'overview';

  /** Settings on its Updates page (#598). */
  function openUpdates() {
    settingsPageStore.current = 'updates';
    selectTab('settings');
  }

  function selectTab(tab: Tab | string) {
    if (tab === 'updates') {
      // "Check for Updates…" in the menu bar menu is the person's own check.
      openUpdates();
      void updateStore.checkNow();
      return;
    }
    tab = normalizeDashboardTab(tab);
    if (!isRouteAvailable(tab)) return;
    if (tab === 'settings' && currentTab !== 'settings') beforeSettings = currentTab;
    // A page remembers who opened it: Memory goes back to Home from Home and to
    // This Mac from This Mac. One page opening another goes back to that page.
    if (tab !== currentTab) openedFrom = routeEntry(tab)?.under && currentTab !== 'settings' ? currentTab : null;
    currentTab = tab as Tab;
    selectedCategory = null;
    lastRouteBySection[sectionForRoute(tab).id] = sectionTabForRoute(tab);
  }

  /** Opens a page from its row, and hands the keyboard to the way back. */
  async function openPage(route: string) {
    selectTab(route);
    await tick();
    backButton?.focus();
  }

  /** Returns to where the page was opened from, on the row that opened it. */
  async function leavePage(target: string) {
    const left = currentTab;
    selectTab(target);
    openedFrom = null;
    await tick();
    contentColumn?.querySelector<HTMLElement>(`[data-page="${left}"]`)?.focus({ preventScroll: true });
  }

  function handleWindowDrag(event: MouseEvent) {
    if (event.button !== 0) return;
    const target = event.target;
    if (target instanceof Element && target.closest('.no-drag')) return;
    void tauriStartWindowDrag().catch(() => undefined);
  }
</script>

{#snippet more()}<MorePages tab={currentTab} heading={currentTab === 'storage' ? 'Not in this list' : undefined} onOpen={openPage} closedReason={routeUnavailableReason} />{/snippet}

<div class="dashboard-shell relative flex h-screen w-full overflow-hidden bg-secondary font-sans text-foreground select-none">
  <aside class="liquid-sidebar flex w-53 shrink-0 flex-col" aria-label="neati">
    <!-- The window's own buttons sit here; the rest of the band drags it. -->
    <div
      role="presentation"
      class="flex shrink-0 items-center px-5 {overlayTitleBar ? 'titlebar-drag-region h-13 justify-end' : 'h-13'}"
      onmousedown={overlayTitleBar ? handleWindowDrag : undefined}
    ><NeatiWordmark /></div>
    <Sidebar
      current={currentSection.id}
      isAvailable={isSectionAvailable}
      {notes}
      {working}
      updateVersion={updateStore.available?.version}
      onOpenUpdate={openUpdates}
      onSelect={selectSection}
      onBack={() => selectTab(beforeSettings)}
    />
  </aside>

  <div class="page-sheet flex min-w-0 flex-1 flex-col overflow-hidden">
  <header
    role="presentation"
    class="flex h-12 shrink-0 items-center gap-4 pr-3 pl-4 {overlayTitleBar ? 'titlebar-drag-region' : ''}"
    onmousedown={overlayTitleBar ? handleWindowDrag : undefined}
  >
    {#if capabilitiesReady && !capabilitiesFailed && back}
      <button
        bind:this={backButton}
        type="button"
        class="no-drag group -ml-1 inline-flex h-7 shrink-0 items-center gap-1 rounded-lg pr-2 pl-1 text-body text-muted-foreground transition-colors duration-fast hover:text-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
        aria-label={`Back to ${back.label}`}
        onclick={back.leave}
      ><ChevronLeft size={16} strokeWidth={1.6} class="transition-transform duration-fast group-hover:-translate-x-0.5" aria-hidden="true" />{back.label}</button>
    {:else if capabilitiesReady && !capabilitiesFailed && tabs.length > 1}
      <SegmentedTabs
        {tabs}
        activeTab={currentSectionTab}
        onSelect={(route) => selectTab(route)}
        ariaLabel={`${currentSection.label} views`}
        appearance="title"
        class="no-drag min-w-0"
      />
    {/if}
    {#if headerSlot.actions}
      <div class="no-drag ml-auto flex shrink-0 items-center gap-1">{@render headerSlot.actions()}</div>
    {/if}
  </header>

  <main bind:this={contentColumn} class="@container min-h-0 w-full flex-1 overflow-y-auto scroll-stable scroll-pb-24">
    {#if !capabilitiesReady}
      <div class="flex h-full items-center justify-center text-body text-muted-foreground p-4 @2xl:p-6">Loading platform capabilities…</div>
    {:else if capabilitiesFailed}
      <div class="flex h-full items-center justify-center p-4 @2xl:p-6">
        <div class="max-w-md space-y-3 text-center">
          <div class="space-y-1">
            <h2 class="text-title text-foreground">Platform capabilities unavailable</h2>
            <p class="text-body text-muted-foreground break-words">
              {platformCapabilitiesStore.error ?? 'neati could not read this platform\'s capability matrix from the backend.'}
            </p>
            <p class="text-meta text-muted-foreground">
              Tabs stay closed until the backend answers so no native action runs on an unverified platform.
            </p>
          </div>
          <Button
            variant="outline"
            size="sm"
            disabled={platformCapabilitiesStore.isLoading}
            onclick={() => void refreshCapabilities(true)}
            class="mx-auto gap-1.5"
          >
            <LoadingActionContent busy={platformCapabilitiesStore.isLoading} busyLabel="Retrying…">
              <RotateCw size={14} aria-hidden="true" /><span>Retry</span>
            </LoadingActionContent>
          </Button>
        </div>
      </div>
    {:else}
      <div class="page-inset">
        {#key selectedCategory ? selectedCategory.category : currentTab}
          <div class="enter-page">
            {#if selectedCategory}
              <LazyView view={lazyCategoryDetailView} label={selectedCategory.display_name}>
                {#snippet children(CategoryDetailView)}
                  <CategoryDetailView
                    categoryResult={scanStore.lastScan?.categories.find((category) => category.category === selectedCategory?.category) ?? { ...selectedCategory!, items: [], total_bytes: 0, safe_bytes: 0, rebuild_bytes: 0, manual_bytes: 0 }}
                    onBack={() => (selectedCategory = null)}
                    onNavigateTab={(tab) => selectTab(tab)}
                  />
                {/snippet}
              </LazyView>
            {:else if currentView === 'overview'}
              <OverviewView onNavigateTab={openPage} />
            {:else if currentView === 'storage'}
              <StorageView {more} onNavigateTab={selectTab} onSelectCategory={(category) => (selectedCategory = category)} />
            {:else if currentView === 'temporary'}
              <LazyView view={lazyDashboardViews.temporary}>
                {#snippet children(TemporaryStorageView)}<TemporaryStorageView />{/snippet}
              </LazyView>
            {:else if currentView === 'developer-artifacts'}
              <LazyView view={lazyDashboardViews['developer-artifacts']}>
                {#snippet children(DeveloperArtifactsView)}<DeveloperArtifactsView />{/snippet}
              </LazyView>
            {:else if currentView === 'large-files'}
              <LazyView view={lazyDashboardViews['large-files']}>
                {#snippet children(LargeFilesView)}<LargeFilesView {more} />{/snippet}
              </LazyView>
            {:else if currentView === 'identical-files'}
              <LazyView view={lazyDashboardViews['identical-files']}>
                {#snippet children(IdenticalFilesView)}<IdenticalFilesView />{/snippet}
              </LazyView>
            {:else if currentView === 'disk-map'}
              <LazyView view={lazyDashboardViews['disk-map']}>
                {#snippet children(DiskMapView)}<DiskMapView onNavigateTab={(tab) => selectTab(tab)} />{/snippet}
              </LazyView>
            {:else if currentView === 'applications'}
              <LazyView view={lazyDashboardViews.applications}>
                {#snippet children(ApplicationsView)}<ApplicationsView {more} />{/snippet}
              </LazyView>
            {:else if currentView === 'app-updates'}
              <LazyView view={lazyDashboardViews['app-updates']}>
                {#snippet children(AppUpdatesView)}<AppUpdatesView />{/snippet}
              </LazyView>
            {:else if currentView === 'developer-tools'}
              <LazyView view={lazyDashboardViews['developer-tools']}>
                {#snippet children(DeveloperToolsView)}<DeveloperToolsView />{/snippet}
              </LazyView>
            {:else if currentView === 'startup-items'}
              <LazyView view={lazyDashboardViews['startup-items']}>
                {#snippet children(StartupItemsView)}<StartupItemsView onNavigateTab={(tab) => selectTab(tab)} />{/snippet}
              </LazyView>
            {:else if currentView === 'worktrees'}
              <LazyView view={lazyDashboardViews.worktrees}>
                {#snippet children(WorktreesView)}<WorktreesView onNavigateTab={(tab) => selectTab(tab)} />{/snippet}
              </LazyView>
            {:else if currentView === 'disks'}
              <LazyView view={lazyDashboardViews.disks}>
                {#snippet children(DiskView)}
                  <DiskView onOpenMap={() => selectTab('disk-map')} onReviewCategory={(category) => { selectTab('storage'); selectedCategory = category; }} />
                {/snippet}
              </LazyView>
            {:else if currentView === 'performance'}
              <LazyView view={lazyDashboardViews.performance} label={sectionRouteLabel(currentTab)}>
                {#snippet children(PerformanceView)}
                  <PerformanceView
                    {more}
                    reading={currentTab === 'cpu' || currentTab === 'memory' || currentTab === 'battery' ? currentTab : undefined}
                    onNavigateTab={openPage}
                    closedReason={routeUnavailableReason}
                  />
                {/snippet}
              </LazyView>
            {:else if currentView === 'docker'}
              <LazyView view={lazyDashboardViews.docker}>
                {#snippet children(DockerView)}<DockerView />{/snippet}
              </LazyView>
            {:else if currentView === 'models'}
              <LazyView view={lazyDashboardViews.models}>
                {#snippet children(ModelsView)}<ModelsView />{/snippet}
              </LazyView>
            {:else if currentView === 'projects'}
              <LazyView view={lazyDashboardViews.projects} label={sectionRouteLabel(currentTab)}>
                {#snippet children(ProjectCockpitView)}<ProjectCockpitView {more} page={currentTab === 'workspaces' ? 'workspaces' : 'usage'} onNavigateTab={(tab) => selectTab(tab)} />{/snippet}
              </LazyView>
            {:else if currentView === 'sessions'}
              <LazyView view={lazyDashboardViews.sessions}>
                {#snippet children(AgentSessionsView)}<AgentSessionsView />{/snippet}
              </LazyView>
            {:else if currentView === 'ai_control'}
              <LazyView view={lazyDashboardViews.ai_control}>
                {#snippet children(AiControlCenterView)}<AiControlCenterView onNavigateTab={(tab) => selectTab(tab)} />{/snippet}
              </LazyView>
            {:else if currentView === 'development_servers'}
              <LazyView view={lazyDashboardViews.development_servers}>
                {#snippet children(DevelopmentServersView)}<DevelopmentServersView />{/snippet}
              </LazyView>
            {:else if currentView === 'awake'}
              <LazyView view={lazyDashboardViews.awake}>
                {#snippet children(AwakeView)}<AwakeView />{/snippet}
              </LazyView>
            {:else if currentView === 'share'}
              <LazyView view={lazyDashboardViews.share}>{#snippet children(ShareView)}<ShareView />{/snippet}</LazyView>
            {:else if currentView === 'settings'}
              <LazyView view={lazyDashboardViews.settings}>
                {#snippet children(SettingsView)}
                  <SettingsView onCategory={(category) => { selectTab('storage'); selectedCategory = category; }} onNavigate={selectTab} />
                {/snippet}
              </LazyView>
            {/if}
          </div>
        {/key}
      </div>
    {/if}
  </main>
  </div>
</div>

<!-- First-run guide. The store defaults to completed until settings load, so
     it never flashes for someone who already finished it. -->
{#if !settings.onboarding_completed}
  <OnboardingDialog onFinish={() => void settingsStore.save({ onboarding_completed: true })} />
{/if}
