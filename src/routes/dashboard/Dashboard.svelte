<script lang="ts">
  import NeatiWordmark from '../../lib/components/NeatiWordmark.svelte';
  import { onMount } from 'svelte';
  import { navigationInbox } from '../../lib/utils/navigationInbox';
  import type { CategoryResult, DashboardRoute, DashboardTab, PlatformCapabilities } from '../../lib/models/types';
  import { scanStore } from '../../lib/stores/scan.svelte';
  import { projectCleanupStore } from '../../lib/stores/projectCleanup.svelte';
  import { awakeStore } from '../../lib/stores/awake.svelte';
  import { settingsStore } from '../../lib/stores/settings.svelte';
  import { updateStore } from '../../lib/stores/updates.svelte';
  import OnboardingDialog from '../../lib/components/OnboardingDialog.svelte';
  import { platformCapabilitiesStore } from '../../lib/stores/platformCapabilities.svelte';
  import { platformContextStore } from '../../lib/stores/platformContext.svelte';
  import PreviewModeIndicator from '../../lib/components/PreviewModeIndicator.svelte';
  // The first screens (Clean → Caches, Home → Overview) render from this
  // chunk; every other view loads on first use (#540).
  import StorageView from './StorageView.svelte';
  import OverviewView from './OverviewView.svelte';
  import LazyView from '../../lib/components/LazyView.svelte';
  import { lazyCategoryDetailView, lazyDashboardViews } from './dashboardViews';
  import { APP_VERSION, formatVersion } from '../../lib/utils/version';
  import { formatBytes } from '../../lib/utils/format';
  import { SECTIONS, sectionForRoute, sectionTabForRoute, sectionEntryRoute, dashboardNavigationOwner, dashboardStage, dashboardViewForRoute, BETA_NOTE, initialDashboardRoute, normalizeDashboardTab, visibleSectionRoutes, moreSectionRoutes, type SectionDef, type SectionId, type SectionRoute } from '../../lib/utils/dashboardNavigation';
  import { providePageHeaderSlot } from '../../lib/utils/pageHeaderSlot.svelte';
  import SectionMoreMenu from '../../lib/components/SectionMoreMenu.svelte';
  import SegmentedTabs from '../../lib/components/SegmentedTabs.svelte';
  import { isTauri, tauriStartWindowDrag, tauriTakePendingNavigation, observeDashboardNavigation } from '../../lib/utils/tauri';
  import LoadingActionContent from '../../lib/components/LoadingActionContent.svelte';
  import Button from '../../lib/components/Button.svelte';
  import BrandIcon from '../../lib/components/BrandIcon.svelte';
  import Card from '../../lib/components/Card.svelte';
  import {
    AlertCircle,
    Brush,
    House,
    RotateCw,
    Settings,
    Sparkles,
  } from '@lucide/svelte';

  /** Routes the shell can show: persisted routes plus the storage sub-views and
   * the Performance local tabs the Overview links into. */
  type Tab =
    | DashboardRoute
    | 'large-files'
    | 'applications'
    | 'developer-artifacts'
    | 'disks'
    | 'cpu'
    | 'battery'
    | 'sessions';

  let currentTab = $state<Tab>('storage');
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

  const sectionIcons: Record<SectionId, typeof House> = {
    home: House,
    clean: Brush,
    ai: Sparkles,
    settings: Settings,
  };
  /** The window bar's sections; Settings keeps its own place at the end. */
  const mainSections = SECTIONS.filter((section) => section.id !== 'settings');
  /** The route each section last showed, so returning to it resumes there. */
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
  // A focused detail (Memory opened on its own, a cache category) hides the
  // section tabs so the page keeps one selector, as before.
  let showSectionTabs = $derived(
    currentSection.routes.length > 1 && !selectedCategory && currentTab !== 'memory'
  );
  const headerSlot = providePageHeaderSlot();
  $effect.pre(() => { headerSlot.active = showSectionTabs; });
  function sectionTabItem(entry: SectionRoute) {
    return {
      id: entry.route,
      label: entry.label,
      hint: entry.hint,
      badge: dashboardStage(entry.route) === 'beta' ? 'Beta' : undefined,
      disabled: !isRouteAvailable(entry.route),
      title: routeUnavailableReason(entry.route) ?? (dashboardStage(entry.route) === 'beta' ? BETA_NOTE : undefined),
    };
  }
  // At most two primary tabs; the rest wait in one More menu (#519).
  let sectionTabs = $derived(visibleSectionRoutes(currentSection, currentSectionTab).map(sectionTabItem));
  let sectionMoreItems = $derived(moreSectionRoutes(currentSection).map(sectionTabItem));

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
    applications: 'cleanup',
    'developer-artifacts': 'developer_artifacts',
    disks: 'cleanup',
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
    awake: 'keep_awake',
  };

  /** Whether a destination can run on this platform right now. */
  function isRouteAvailable(route: string): boolean {
    if (!capabilitiesReady || capabilitiesFailed) return false;
    if (route === 'applications' && !platformCapabilitiesStore.isInspectable('installed_apps')) return false;
    const capability = routeCapabilities[normalizeDashboardTab(route)] ?? null;
    return !capability || platformCapabilitiesStore.isAvailable(capability);
  }

  /** Why a route is closed on this platform, when it is. */
  function routeUnavailableReason(route: string): string | undefined {
    if (isRouteAvailable(route)) return undefined;
    const capabilityName = route === 'applications' ? 'installed_apps' : routeCapabilities[normalizeDashboardTab(route)];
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

  function selectTab(tab: Tab | string) {
    if (!isRouteAvailable(tab)) return;

    // The former `memory` route is the Memory detail of the Performance page,
    // so it keeps its own destination instead of collapsing into the default
    // CPU detail.
    if (tab === 'memory') {
      currentTab = 'memory';
      selectedCategory = null;
      return;
    }

    tab = normalizeDashboardTab(tab);
    if (tab === 'developer_artifacts' || tab === 'developer-artifacts') {
      currentTab = 'developer-artifacts';
    } else if (tab === 'large_files' || tab === 'large-files') {
      currentTab = 'large-files';
    } else if (tab === 'applications') {
      currentTab = 'applications';
    } else if (tab === 'disks') {
      currentTab = 'disks';
    } else if (tab === 'cpu' || tab === 'battery') {
      currentTab = tab;
    } else if (tab === 'settings') {
      currentTab = 'settings';
    } else {
      currentTab = tab as Tab;
    }
    selectedCategory = null;
    lastRouteBySection[sectionForRoute(currentTab).id] = currentTab;
  }

  function handleWindowDrag(event: MouseEvent) {
    if (event.button !== 0) return;
    const target = event.target;
    if (target instanceof Element && target.closest('.no-drag')) return;
    void tauriStartWindowDrag().catch(() => undefined);
  }
</script>

<div class="dashboard-shell flex h-screen w-full flex-col overflow-hidden bg-background font-sans text-foreground select-none">
  <!-- The window bar (#579): sections in the middle, the window's own controls
       at its ends. Its empty space drags the window. -->
  <header
    role="presentation"
    class="window-bar relative grid h-13 shrink-0 grid-cols-[1fr_auto_1fr] items-center gap-4 pr-3 {overlayTitleBar ? 'titlebar-drag-region pl-22' : 'pl-5'}"
    onmousedown={overlayTitleBar ? handleWindowDrag : undefined}
  >
    <span class="flex min-w-0 items-center"><NeatiWordmark /></span>

    <nav class="no-drag flex items-center gap-0.5 rounded-full bg-foreground/[0.06] p-[3px]" aria-label="Main Navigation">
      {#each mainSections as section (section.id)}
        {@const Icon = sectionIcons[section.id]}
        {@const available = isSectionAvailable(section)}
        {@const active = currentSection.id === section.id}
        {@const reclaimable = section.id === 'clean' ? scanStore.reclaimableBytes + projectCleanupStore.readyBytes : 0}
        <button
          type="button"
          onclick={() => selectSection(section)}
          disabled={!available}
          aria-current={active ? 'page' : undefined}
          aria-label={reclaimable > 0 ? `${section.label}, ${formatBytes(reclaimable)} reclaimable` : section.label}
          title={available ? undefined : `${section.label} is unavailable on this platform`}
          data-section={section.id}
          class="flex h-7 items-center gap-1.5 rounded-full px-3.5 text-body font-medium whitespace-nowrap transition-ui focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring {active
            ? 'text-foreground'
            : available
              ? 'text-muted-foreground hover:text-foreground'
              : 'cursor-not-allowed text-muted-foreground/50'}"
        >
          <Icon size={14} strokeWidth={2} class="shrink-0" aria-hidden="true" />
          {section.label}
          {#if reclaimable > 0}
            <span class="text-meta tabular-nums text-muted-foreground" title="Reclaimable storage available">{formatBytes(reclaimable)}</span>
          {/if}
        </button>
      {/each}
    </nav>

    <div class="flex items-center justify-end gap-2">
      <PreviewModeIndicator class="no-drag" />
      <nav class="no-drag" aria-label="Preferences">
        <button
          type="button"
          onclick={() => selectTab('settings')}
          aria-current={currentTab === 'settings' ? 'page' : undefined}
          aria-label="Settings"
          title="Settings"
          class="flex h-8 w-8 items-center justify-center rounded-full text-muted-foreground transition-ui hover:bg-foreground/[0.06] hover:text-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
        >
          <Settings size={16} strokeWidth={1.75} aria-hidden="true" />
        </button>
      </nav>
    </div>
  </header>

  <!-- Main Content Area with fluid native transition -->
  <main bind:this={contentColumn} class="@container min-h-0 w-full flex-1 overflow-y-auto scroll-stable scroll-pb-24">
    {#if !capabilitiesReady}
      <div class="flex h-full items-center justify-center text-body text-muted-foreground p-4 @2xl:p-6">Loading platform capabilities…</div>
    {:else if capabilitiesFailed}
      <div class="flex h-full items-center justify-center p-4 @2xl:p-6">
        <Card class="max-w-md p-6 space-y-3 text-center">
          <div class="mx-auto h-9 w-9 rounded-lg bg-destructive/10 text-destructive flex items-center justify-center">
            <AlertCircle size={18} />
          </div>
          <div class="space-y-1">
            <h2 class="text-sm font-semibold text-foreground">Platform capabilities unavailable</h2>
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
        </Card>
      </div>
    {:else}
      <div class="page-inset">
        {#if showSectionTabs}
          <!-- The tabs are the page title, so no view repeats its name. -->
          <div class="mb-5 flex min-h-9 flex-wrap items-center gap-x-5 gap-y-3">
            <SegmentedTabs
              tabs={sectionTabs}
              activeTab={currentSectionTab}
              onSelect={(route) => selectTab(route)}
              ariaLabel={`${currentSection.label} views`}
              appearance="title"
              class="min-w-0"
            />
            {#if sectionMoreItems.length > 0}
              <SectionMoreMenu
                items={sectionMoreItems}
                activeId={currentSectionTab}
                sectionLabel={currentSection.label}
                onSelect={(route) => selectTab(route)}
              />
            {/if}
            {#if headerSlot.actions}
              <div class="ml-auto flex flex-wrap items-center gap-2">{@render headerSlot.actions()}</div>
            {/if}
          </div>
        {/if}
        {#key selectedCategory ? selectedCategory.category : dashboardNavigationOwner(currentTab) === 'storage' ? 'storage' : currentTab}
          <!-- Clean plays the same motion per tab, inside its own view. -->
          <div class={currentView === 'storage' && !selectedCategory ? undefined : 'enter-page'}>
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
              <OverviewView onNavigateTab={(tab) => selectTab(tab)} />
            {:else if currentView === 'storage'}
              <StorageView
                onNavigateTab={selectTab}
                initialTab={currentTab === 'storage' ? 'cleanup' : currentTab as 'developer-artifacts' | 'large-files' | 'applications' | 'disks'}
                onSelectWorkflow={(tab) => selectTab(tab === 'cleanup' ? 'storage' : tab)}
                onSelectCategory={(cat) => (selectedCategory = cat)}
              />
            {:else if currentView === 'performance'}
              <LazyView view={lazyDashboardViews.performance} label={currentTab === 'memory' ? 'Memory' : undefined}>
                {#snippet children(PerformanceView)}
                  <PerformanceView
                    standaloneMemory={currentTab === 'memory'}
                    initialTab={currentTab === 'memory' ? 'memory' : currentTab === 'battery' ? 'battery' : 'cpu'}
                    onNavigateTab={(tab) => selectTab(tab)}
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
              <LazyView view={lazyDashboardViews.projects}>
                {#snippet children(ProjectCockpitView)}<ProjectCockpitView onNavigateTab={(tab) => selectTab(tab)} />{/snippet}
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

<!-- First-run guide. The store defaults to completed until settings load, so
     it never flashes for someone who already finished it. -->
{#if !settings.onboarding_completed}
  <OnboardingDialog onFinish={() => void settingsStore.save({ onboarding_completed: true })} />
{/if}
