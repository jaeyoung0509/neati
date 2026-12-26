<script lang="ts">
  import LoadingState from '../../lib/components/LoadingState.svelte';
  import { onMount, untrack } from 'svelte';
  import type {
    AppRelatedConfidence,
    AppUninstallInspection,
    InstalledApp,
    ObservationQuality,
    RemovalPlanPreview,
    RemovalResult,
  } from '../../lib/models/types';
  import LoadingActionContent from '../../lib/components/LoadingActionContent.svelte';
  import Button from '../../lib/components/Button.svelte';
  import Card from '../../lib/components/Card.svelte';
  import PageHeader from '../../lib/components/PageHeader.svelte';
  import RemovalOutcomeCard from '../../lib/components/RemovalOutcomeCard.svelte';
  import InlineNotice from '../../lib/components/InlineNotice.svelte';
  import AppLeftoverReview from '../../lib/components/AppLeftoverReview.svelte';
  import PlanScopeList from '../../lib/components/PlanScopeList.svelte';
  import RemovalPlanCard from '../../lib/components/RemovalPlanCard.svelte';
  import { formatBytes, formatTimeAgo } from '../../lib/utils/format';
  import { countLabel, planSizeLabel } from '../../lib/utils/removalPlan';
  import { awaitingFirstAnswer } from '../../lib/utils/loadPhase';
  import { getVirtualWindow } from '../../lib/utils/virtualList';
  import { AppUninstallStore } from '../../lib/stores/appUninstall.svelte';
  import { tauriShowInFileManager } from '../../lib/utils/tauri';
  import { platformCapabilitiesStore } from '../../lib/stores/platformCapabilities.svelte';
  import { platformContextStore } from '../../lib/stores/platformContext.svelte';
  import { canReveal, revealUnavailableReason, runReveal } from '../../lib/utils/reveal';
  import { AppWindow, FolderOpen, RefreshCw, Search, ShieldAlert, ShieldCheck } from '@lucide/svelte';

  interface Props {
    onBack: () => void;
    /** A seeded inventory counts as an answer; without one the first read is pending. */
    initialApps?: InstalledApp[];
    initialInventoryQuality?: ObservationQuality;
    initialSkippedEntryCount?: number;
    initialIncompleteReasons?: string[];
    initialInspection?: AppUninstallInspection | null;
    initialPlan?: RemovalPlanPreview | null;
    initialRemovalResult?: RemovalResult | null;
  }

  let {
    onBack,
    initialApps,
    initialInventoryQuality = 'fresh',
    initialSkippedEntryCount = 0,
    initialIncompleteReasons = [],
    initialInspection = null,
    initialPlan = null,
    initialRemovalResult = null,
  }: Props = $props();

  // The seed starts this visit once; the store owns everything after it.
  const review = new AppUninstallStore(untrack(() => ({
    apps: initialApps,
    inventoryQuality: initialInventoryQuality,
    skippedEntryCount: initialSkippedEntryCount,
    incompleteReasons: initialIncompleteReasons,
    inspection: initialInspection,
    plan: initialPlan,
    removal: initialRemovalResult,
  })));
  let query = $state('');
  let revealError = $state<string | null>(null);

  let isInstalledAppsInspectable = $derived(
    platformCapabilitiesStore.isInspectable('installed_apps')
  );
  let installedAppsReason = $derived(
    platformCapabilitiesStore.feature('installed_apps')?.reason ??
      'Installed application inventory is not supported on this platform.'
  );

  // Capabilities decide whether the inventory is read at all; until they and
  // the first read answer, the list is waiting, not empty.
  let waitingForApps = $derived(
    review.isLoading || (awaitingFirstAnswer(review.phase) && (
      platformCapabilitiesStore.capabilities === null
        ? platformCapabilitiesStore.error === null
        : isInstalledAppsInspectable
    ))
  );

  let isUninstallAvailable = $derived(
    platformCapabilitiesStore.isAvailable('app_uninstall')
  );
  let uninstallReason = $derived(
    platformCapabilitiesStore.feature('app_uninstall')?.reason ??
      'Application uninstallation is not supported on this platform.'
  );

  let filteredApps = $derived(
    review.apps.filter((app) => {
      const needle = query.trim().toLowerCase();
      if (!needle) return true;
      return (
        app.name.toLowerCase().includes(needle) ||
        app.bundle_id?.toLowerCase().includes(needle) ||
        app.display_path.toLowerCase().includes(needle)
      );
    })
  );

  const APP_ROW_HEIGHT = 64;
  let appListScrollTop = $state(0);
  let appListViewportHeight = $state(360);
  let appWindow = $derived(
    getVirtualWindow(filteredApps.length, APP_ROW_HEIGHT, appListScrollTop, appListViewportHeight)
  );
  let visibleApps = $derived(filteredApps.slice(appWindow.start, appWindow.end));

  let plannedRows = $derived(review.planned
    ? [
        { id: review.planned.app.id, path: review.planned.app.display_path, size: observedSize(review.planned.app.allocated_size, review.planned.app.size_quality) },
        ...review.planned.related.map((item) => ({ id: item.id, path: item.display_path, size: observedSize(item.allocated_size, item.quality) })),
      ]
    : []);

  /** A measured size, `≥`-qualified or named unavailable when it is not whole. */
  function observedSize(bytes: number, quality?: ObservationQuality): string {
    if (quality === 'unavailable') return 'Size unavailable';
    return `${quality === 'partial' ? '≥ ' : ''}${formatBytes(bytes)}`;
  }

  function confidenceLabel(confidence: AppRelatedConfidence): string {
    switch (confidence) {
      case 'high':
        return 'High confidence';
      case 'medium':
        return 'Review';
      case 'shared':
        return 'Shared';
    }
  }

  function confidenceClass(confidence: AppRelatedConfidence): string {
    switch (confidence) {
      case 'high':
        return 'bg-success/10 text-success border-success/20';
      case 'medium':
        return 'bg-warning/10 text-warning border-warning/20';
      case 'shared':
        return 'bg-destructive/10 text-destructive border-destructive/20';
    }
  }

  function relatedKindLabel(kind: string): string {
    return kind
      .split('_')
      .map((part) => part.charAt(0).toUpperCase() + part.slice(1))
      .join(' ');
  }

  function inspectApp(app: InstalledApp) {
    revealError = null;
    void review.inspect(app);
  }

  onMount(() => {
    void platformContextStore.load();
    void platformCapabilitiesStore.load().then(() => {
      if (platformCapabilitiesStore.isInspectable('installed_apps')) {
        void review.load();
      }
    });
  });
</script>

<div class="space-y-5">
  <PageHeader
    title="Apps"
    subtitle={isUninstallAvailable
      ? 'Installed apps and the data neati can link to them. Uninstalling deletes the app and the data you select, permanently.'
      : 'Installed apps and the data neati can link to them.'}
  />

  {#if platformCapabilitiesStore.error && !platformCapabilitiesStore.capabilities}
    <InlineNotice
      variant="destructive"
      title="Platform capabilities unavailable"
      message={platformCapabilitiesStore.error}
      actionLabel="Retry"
      onAction={() => void platformCapabilitiesStore.load(true)}
    />
  {:else if platformCapabilitiesStore.feature('installed_apps') && !isInstalledAppsInspectable}
    <div class="rounded-xl border border-border bg-secondary/40 p-3 space-y-1.5 text-meta text-muted-foreground">
      <p class="font-medium text-foreground">Applications unavailable</p>
      <p>{installedAppsReason}</p>
    </div>
  {:else if platformCapabilitiesStore.feature('app_uninstall') && !isUninstallAvailable}
    <div class="rounded-xl border border-border bg-secondary/40 p-3 space-y-1.5 text-meta text-muted-foreground">
      <p class="font-medium text-foreground">Uninstallation unavailable</p>
      <p>{uninstallReason}</p>
    </div>
  {/if}

  {#if isInstalledAppsInspectable}
    <AppLeftoverReview />
  {/if}

  {#if review.inventoryQuality === 'unavailable'}
    <InlineNotice
      variant="destructive"
      title="Application discovery unavailable"
      message={review.incompleteReasons[0] || 'Application directories could not be read.'}
    />
  {:else if review.inventoryQuality === 'partial'}
    <InlineNotice
      variant="warning"
      title="Partial application discovery"
      message={`Some application folders or metadata could not be fully read (${review.skippedEntryCount} skipped item${review.skippedEntryCount === 1 ? '' : 's'}). The application list and sizes below may be incomplete.`}
    />
  {/if}

  {#if review.error}
    <InlineNotice variant="destructive" message={review.error} />
  {/if}

  {#if review.removal}
    <RemovalOutcomeCard result={review.removal} singular="reviewed item" plural="reviewed items" />
  {/if}

  <div class="grid grid-cols-1 md:grid-cols-[minmax(220px,1fr)_minmax(0,1.1fr)] gap-4 items-start">
    <Card class="p-4 space-y-3 md:flex md:max-h-[calc(100vh-5rem)] md:min-h-0 md:flex-col md:overflow-hidden md:sticky md:top-0">
      <div class="flex items-center justify-between gap-2">
        <div>
          <h2 class="text-sm font-semibold">Installed apps</h2>
          <p class="text-caption text-muted-foreground mt-0.5">Configured application folders</p>
        </div>
        <Button variant="ghost" size="sm" class="w-24 shrink-0" onclick={() => review.load()} disabled={review.busy || !isInstalledAppsInspectable} aria-label="Refresh applications" title="Refresh applications">
          <LoadingActionContent busy={review.isLoading} busyLabel="" word="scanning">
            <RefreshCw size={14} aria-hidden="true" /><span>Refresh</span>
          </LoadingActionContent>
        </Button>
      </div>

      <div class="relative">
        <Search size={13} class="absolute left-2.5 top-2.5 text-muted-foreground" />
        <input
          type="search"
          bind:value={query}
          placeholder="Search applications"
          aria-label="Search applications"
          class="focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring w-full h-8 rounded-lg border border-border bg-background pl-8 pr-3 text-meta outline-none focus:border-ring"
        />
      </div>

      <!-- svelte-ignore a11y_no_noninteractive_tabindex (keyboard users must be able to scroll the virtualized region) -->
      <div
        class="focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring max-h-[calc(100vh-245px)] overflow-y-auto scroll-stable md:min-h-0 md:max-h-none md:flex-1"
        bind:clientHeight={appListViewportHeight}
        onscroll={(event) => (appListScrollTop = event.currentTarget.scrollTop)}
        role="region"
        aria-label="Installed applications"
        tabindex="0"
      >
        {#if waitingForApps}
          <LoadingState message="Loading applications…" />
        {:else if filteredApps.length === 0}
          {#if review.phase === 'error'}
            <div class="py-10 text-center text-meta text-destructive">The application inventory could not be read.</div>
          {:else if review.phase === 'idle'}
            <div class="py-10 text-center text-meta text-muted-foreground">
              {platformCapabilitiesStore.capabilities === null ? 'Applications are read once platform capabilities load.' : installedAppsReason}
            </div>
          {:else if review.inventoryQuality === 'unavailable'}
            <div class="py-10 text-center text-meta text-destructive">
              Application discovery failed. Could not read application directories.
            </div>
          {:else if query}
            <div class="py-10 text-center text-meta text-muted-foreground">No applications found matching "{query}".</div>
          {:else if review.inventoryQuality === 'partial'}
            <div class="py-10 text-center text-meta text-warning">
              No applications discovered. Some application locations were inaccessible.
            </div>
          {:else}
            <div class="py-10 text-center text-meta text-muted-foreground">No applications found.</div>
          {/if}
        {:else}
          <div style={`height: ${appWindow.offsetTop}px`}></div>
          <div class="space-y-1">
            {#each visibleApps as app (app.id)}
              <button
                type="button"
                onclick={() => inspectApp(app)}
                disabled={review.busy || app.is_running || app.is_system_protected}
                class="h-[60px] w-full p-2.5 rounded-lg border text-left transition-colors disabled:opacity-50 disabled:cursor-not-allowed {review.inspection?.app.id === app.id
                  ? 'border-primary/40 bg-primary/5'
                  : 'border-transparent hover:border-border hover:bg-secondary/40'}"
              >
                <div class="flex items-center gap-2.5">
                  <div class="h-8 w-8 rounded-lg bg-secondary/70 border border-border/60 flex items-center justify-center shrink-0">
                    <AppWindow size={15} class="text-muted-foreground" />
                  </div>
                  <div class="min-w-0 flex-1">
                    <div class="flex items-center gap-2">
                      <span class="text-meta font-medium truncate">{app.name}</span>
                      {#if app.is_running}
                        <span class="px-1.5 py-0.5 rounded text-micro bg-warning/10 text-warning border border-warning/20">Running</span>
                      {/if}
                    </div>
                    <div class="text-caption text-muted-foreground font-mono truncate mt-0.5">
                      {observedSize(app.allocated_size, app.size_quality)}
                      {app.version ? ` · ${app.version}` : ''}
                    </div>
                  </div>
                </div>
              </button>
            {/each}
          </div>
          <div style={`height: ${appWindow.offsetBottom}px`}></div>
        {/if}
      </div>
    </Card>

    <!-- svelte-ignore a11y_no_noninteractive_tabindex (application details have an independent scroller) -->
    <div
      class="focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring space-y-4 min-w-0 md:max-h-[calc(100vh-5rem)] md:overflow-y-auto md:scroll-stable"
      role="region"
      aria-label="Application details"
      tabindex="0"
    >
      {#if review.isInspecting}
        <LoadingState message={`Inspecting ${review.inspectingName}…`} detail="Finding the app's related data with exact bundle and name matches." />
      {:else if review.inspection}
        <Card class="p-5 space-y-4">
          <div class="flex flex-col sm:flex-row sm:items-start justify-between gap-3">
            <div class="min-w-0">
              <div class="flex flex-wrap items-center gap-2">
                <h2 class="text-sm font-semibold">{review.inspection.app.name}</h2>
                {#if review.inspection.app.version}
                  <span class="px-1.5 py-0.5 rounded text-micro border border-border bg-secondary/50 text-muted-foreground">v{review.inspection.app.version}</span>
                {/if}
              </div>
              <p class="mt-1 text-caption text-muted-foreground font-mono break-all">
                {review.inspection.app.bundle_id ?? `No ${platformContextStore.appIdentityLabel}`}
              </p>
              <div class="mt-2 flex flex-wrap gap-x-3 gap-y-1 text-caption text-muted-foreground">
                <span>
                  {#if review.inspection.app.size_quality === 'partial'}
                    ≥ {formatBytes(review.inspection.app.allocated_size)} app bundle (partial)
                  {:else if review.inspection.app.size_quality === 'unavailable'}
                    App bundle size unavailable
                  {:else}
                    {formatBytes(review.inspection.app.allocated_size)} app bundle
                  {/if}
                </span>
                {#if review.inspection.app.modified_at}
                  <span>Modified {formatTimeAgo(review.inspection.app.modified_at)}</span>
                {/if}
              </div>
            </div>
            <Button
              variant="ghost"
              size="sm"
              disabled={!canReveal()}
              title={canReveal() ? platformContextStore.revealLabel : revealUnavailableReason()}
              onclick={() => {
                revealError = null;
                void runReveal(
                  () => tauriShowInFileManager(review.inspection!.app.display_path),
                  (message) => (revealError = message)
                );
              }}
              class="gap-1.5"
            >
              <FolderOpen size={13} />
              {platformContextStore.revealLabel}
            </Button>
          </div>

          {#if revealError}
            <p role="alert" class="text-caption text-destructive">{revealError}</p>
          {/if}

          {#if review.inspection.warnings.length > 0 || review.inspection.incomplete}
            <div class="rounded-lg border status-panel-warning p-3 space-y-1.5 text-meta text-warning">
              <div class="flex items-center gap-1.5 font-medium">
                <ShieldAlert size={14} />
                Inspection warnings
              </div>
              {#each review.inspection.warnings as warning}
                <p>{warning}</p>
              {/each}
              {#if review.inspection.incomplete && review.inspection.warnings.length === 0}
                <p>Some protected or unreadable locations could not be inspected.</p>
              {/if}
            </div>
          {/if}

          {#if !isUninstallAvailable}
            <p class="text-meta text-muted-foreground">Application details are available for inspection only.</p>
          {:else if review.plan && review.planned}
            <RemovalPlanCard
              plan={review.plan}
              compact
              title={`Uninstall ${review.planned.app.name}`}
              summary={`This cannot be undone from Trash. App bundle plus reviewed data: ${countLabel(review.plan.item_count, 'item')} · ${planSizeLabel(review.plan)}`}
              confirmLabel="Permanently delete app"
              note={`neati rechecks the app and each selected ${platformContextStore.appDataLabel} item immediately before permanently deleting them. This cannot be undone from Trash.`}
              showExpiryTime
              expiredMessage="Plan expired — refresh and re-inspect to create a new 5 min review window."
              expiryActionId="applications-expiry-action"
              expiryActionLabel="Refresh and re-inspect"
              onExpiryAction={() => void review.recoverExpiredPlan()}
              onDismiss={() => review.dismissPlan()}
              expiredTitle="Plan expired — review again"
              executing={review.isExecuting}
              onConfirm={() => review.execute()}
              onCancel={() => review.dismissPlan()}
            >
              <PlanScopeList rows={plannedRows} label="App and data this deletes" />
            </RemovalPlanCard>
          {:else}
            <div class="rounded-xl border border-primary/30 bg-primary/5 p-3 space-y-3">
              <div>
                <div class="text-meta font-medium">Ready to review this uninstall?</div>
                <p class="text-meta text-muted-foreground mt-1">
                  {review.selectedIsLowerBound ? '≥ ' : ''}{formatBytes(review.selectedBytes)} selected for review. You can adjust related {platformContextStore.appDataLabel} below before creating the one-shot permanent-deletion plan.
                </p>
              </div>
              <Button
                variant="primary"
                size="md"
                onclick={() => review.prepare()}
                disabled={review.busy}
                class="gap-1.5 w-full"
              >
                <ShieldCheck size={14} />
                {review.isPreparing ? 'Preparing…' : 'Review Uninstall'}
              </Button>
            </div>
          {/if}

          <div class="pt-3 border-t border-border/60 space-y-2">
            <div class="flex items-center justify-between gap-3">
              <div>
                <h3 class="text-meta font-semibold">Related {platformContextStore.appDataLabel}</h3>
                <p class="text-caption text-muted-foreground mt-0.5">
                  Only high-confidence exact bundle matches are selected by default.
                </p>
              </div>
              <span class="text-caption text-muted-foreground font-mono">
                {review.selectedRelatedIds.length} selected
              </span>
            </div>

            {#if review.inspection.related_items.length === 0}
              <div class="py-6 text-center text-meta text-muted-foreground border border-dashed border-border rounded-lg">
                No related data matched the constrained resolver.
              </div>
            {:else}
              <div class="space-y-2">
                {#each review.inspection.related_items as item (item.id)}
                  <label class="block p-3 rounded-lg border border-border/70 bg-secondary/15 cursor-pointer hover:bg-secondary/30">
                    <div class="flex items-start gap-3">
                      <input
                        type="checkbox"
                        checked={review.selectedRelatedIds.includes(item.id)}
                        onchange={() => review.toggleRelated(item.id)}
                        disabled={review.busy}
                        class="mt-0.5 accent-control"
                      />
                      <div class="min-w-0 flex-1">
                        <div class="flex flex-wrap items-center gap-2">
                          <span class="text-meta font-medium truncate">{item.name}</span>
                          <span class={`px-1.5 py-0.5 rounded text-micro border ${confidenceClass(item.confidence)}`}>
                            {confidenceLabel(item.confidence)}
                          </span>
                          <span class="px-1.5 py-0.5 rounded text-micro border border-border bg-secondary/50 text-muted-foreground">
                            {relatedKindLabel(item.kind)}
                          </span>
                        </div>
                        <p class="text-caption text-muted-foreground font-mono break-all mt-1">{item.display_path}</p>
                        <p class="text-caption text-muted-foreground mt-1">{item.evidence}</p>
                      </div>
                      <span class="text-caption font-mono shrink-0">
                        {observedSize(item.allocated_size, item.quality)}
                      </span>
                    </div>
                  </label>
                {/each}
              </div>
            {/if}
          </div>
        </Card>
      {:else}
        <Card class="py-20 text-center">
          <AppWindow size={28} class="mx-auto text-muted-foreground/50" />
          <p class="mt-3 text-sm font-medium">Choose an application</p>
          <p class="mt-1 text-meta text-muted-foreground max-w-md mx-auto px-8">
            Running apps are intentionally blocked. neati first builds a backend-owned inventory, then resolves related data with exact bundle or exact app-name matches only.
          </p>
        </Card>
      {/if}
    </div>
  </div>
</div>
