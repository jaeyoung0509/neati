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
  import PageHeader from '../../lib/components/PageHeader.svelte';
  import RemovalOutcomeCard from '../../lib/components/RemovalOutcomeCard.svelte';
  import InlineNotice from '../../lib/components/InlineNotice.svelte';
  import Badge from '../../lib/components/Badge.svelte';
  import SearchField from '../../lib/components/SearchField.svelte';
  import ToolLogo from '../../lib/components/ToolLogo.svelte';
  import EmptyState from '../../lib/components/EmptyState.svelte';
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
  import { FolderOpen, RotateCw } from '@lucide/svelte';

  interface Props {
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

  const APP_ROW_HEIGHT = 52;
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

  const confidenceTone = { high: 'success', medium: 'warning', shared: 'destructive' } as const;

  function relatedKindLabel(kind: string): string {
    return kind
      .split('_')
      .map((part) => part.charAt(0).toUpperCase() + part.slice(1))
      .join(' ');
  }

  let totalBytes = $derived(review.apps.reduce((sum, app) => sum + app.allocated_size, 0));
  let title = $derived(
    review.apps.length > 0
      ? `${review.apps.length} ${review.apps.length === 1 ? 'app' : 'apps'}, ${review.inventoryQuality === 'fresh' ? '' : '≥ '}${formatBytes(totalBytes)}`
      : 'Apps',
  );
  /** Once an app is chosen, the list moves aside for what is known about it. */
  let hasDetail = $derived(review.isInspecting || review.inspection !== null);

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
    {title}
    subtitle={isUninstallAvailable
      ? 'Choose an app to see the data neati can link to it. Uninstalling deletes both, permanently.'
      : 'Choose an app to see the data neati can link to it.'}
    working={review.busy}
  >
    {#snippet actions()}
      <Button variant="ghost" size="sm" onclick={() => review.load()} disabled={review.busy || !isInstalledAppsInspectable} aria-label="Refresh applications">
        <LoadingActionContent busy={review.isLoading} busyLabel="Reading…" word="scanning">
          <RotateCw size={14} strokeWidth={1.6} aria-hidden="true" /><span>Refresh</span>
        </LoadingActionContent>
      </Button>
    {/snippet}
  </PageHeader>

  {#if platformCapabilitiesStore.error && !platformCapabilitiesStore.capabilities}
    <InlineNotice
      variant="destructive"
      title="Couldn’t check what this Mac supports"
      message={platformCapabilitiesStore.error}
      actionLabel="Retry"
      onAction={() => void platformCapabilitiesStore.load(true)}
    />
  {:else if platformCapabilitiesStore.feature('installed_apps') && !isInstalledAppsInspectable}
    <div class="inset-surface p-3 space-y-1.5 text-meta text-muted-foreground">
      <p class="font-medium text-foreground">Applications unavailable</p>
      <p>{installedAppsReason}</p>
    </div>
  {:else if platformCapabilitiesStore.feature('app_uninstall') && !isUninstallAvailable}
    <div class="inset-surface p-3 space-y-1.5 text-meta text-muted-foreground">
      <p class="font-medium text-foreground">Uninstallation unavailable</p>
      <p>{uninstallReason}</p>
    </div>
  {/if}

  {#if review.inventoryQuality === 'unavailable'}
    <InlineNotice
      variant="destructive"
      title="Couldn’t look for apps"
      message={review.incompleteReasons[0] || 'Application directories could not be read.'}
    />
  {:else if review.inventoryQuality === 'partial'}
    <InlineNotice
      variant="warning"
      title="Some apps weren’t read"
      message={`Some application folders or metadata could not be fully read (${review.skippedEntryCount} skipped item${review.skippedEntryCount === 1 ? '' : 's'}). The application list and sizes below may be incomplete.`}
    />
  {/if}

  {#if review.error}
    <InlineNotice variant="destructive" message={review.error} />
  {/if}

  {#if review.removal}
    <RemovalOutcomeCard result={review.removal} singular="reviewed item" plural="reviewed items" />
  {/if}

  {#if review.apps.length > 8 || query}<SearchField bind:value={query} label="Search applications" class="max-w-72" />{/if}

  <div class="grid items-start gap-7 {hasDetail ? '@xl:grid-cols-[minmax(200px,5fr)_7fr]' : ''}">
    <!-- svelte-ignore a11y_no_noninteractive_tabindex (keyboard users must be able to scroll the virtualized region) -->
    <div
      class="max-h-[calc(100vh-15rem)] min-h-24 overflow-y-auto border-y border-border scroll-stable focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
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
          <EmptyState title="The application inventory could not be read." />
        {:else if review.phase === 'idle'}
          <EmptyState title={platformCapabilitiesStore.capabilities === null ? 'Applications are read once platform capabilities load.' : installedAppsReason} />
        {:else if review.inventoryQuality === 'unavailable'}
          <EmptyState title="Application discovery failed." description="Could not read application directories." />
        {:else if query}
          <EmptyState title={`No applications found matching “${query}”.`} actionLabel="Clear search" onAction={() => (query = '')} />
        {:else if review.inventoryQuality === 'partial'}
          <EmptyState title="No applications discovered." description="Some application locations were inaccessible." />
        {:else}
          <EmptyState title="No applications found." />
        {/if}
      {:else}
        <div style={`height: ${appWindow.offsetTop}px`}></div>
        <ul class="rows">
          {#each visibleApps as app (app.id)}
            {@const open = review.inspection?.app.id === app.id}
            <li>
              <button
                type="button"
                onclick={() => inspectApp(app)}
                disabled={review.busy || app.is_running || app.is_system_protected}
                aria-current={open ? 'true' : undefined}
                title={app.is_running ? `Quit ${app.name} to uninstall it` : undefined}
                class="row h-[52px] w-full rounded-lg px-2 text-left transition-colors duration-fast focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring disabled:cursor-not-allowed disabled:text-muted-foreground {open ? 'bg-foreground/[0.055]' : 'enabled:hover:bg-foreground/[0.035]'}"
              >
                <ToolLogo names={[app.name]} size={22} />
                <span class="min-w-0 flex-1">
                  <span class="block truncate">{app.name}</span>
                  <span class="block truncate text-meta text-muted-foreground">{app.is_running ? 'Running' : app.is_system_protected ? 'Protected by macOS' : app.version ? `Version ${app.version}` : 'Version unknown'}</span>
                </span>
                <span class="shrink-0 text-meta tabular-nums">{observedSize(app.allocated_size, app.size_quality)}</span>
              </button>
            </li>
          {/each}
        </ul>
        <div style={`height: ${appWindow.offsetBottom}px`}></div>
      {/if}
    </div>

    {#if hasDetail}
    <!-- svelte-ignore a11y_no_noninteractive_tabindex (application details have an independent scroller) -->
    <div
      class="enter-page min-w-0 @xl:max-h-[calc(100vh-15rem)] @xl:overflow-y-auto @xl:scroll-stable focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
      role="region"
      aria-label="Application details"
      tabindex="0"
    >
      {#if review.isInspecting}
        <LoadingState message={`Inspecting ${review.inspectingName}…`} detail="Finding the app's related data with exact bundle and name matches." />
      {:else if review.inspection}
        <div class="space-y-4">
          <div class="flex items-start gap-3">
            <ToolLogo names={[review.inspection.app.name]} size={36} />
            <div class="min-w-0 flex-1">
              <h2 class="text-title">{review.inspection.app.name}</h2>
              <p class="text-meta text-muted-foreground">
                {observedSize(review.inspection.app.allocated_size, review.inspection.app.size_quality)} app bundle{review.inspection.app.size_quality === 'partial' ? ' (partial)' : ''}{review.inspection.app.version ? ` · Version ${review.inspection.app.version}` : ''}{review.inspection.app.modified_at ? ` · ${formatTimeAgo(review.inspection.app.modified_at)}` : ''}
              </p>
              <p class="text-meta break-all text-muted-foreground">{review.inspection.app.bundle_id ?? `No ${platformContextStore.appIdentityLabel}`}</p>
            </div>
            <Button
              variant="ghost"
              size="icon"
              class="text-muted-foreground"
              disabled={!canReveal()}
              aria-label={platformContextStore.revealLabel}
              title={canReveal() ? platformContextStore.revealLabel : revealUnavailableReason()}
              onclick={() => {
                revealError = null;
                void runReveal(
                  () => tauriShowInFileManager(review.inspection!.app.display_path),
                  (message) => (revealError = message)
                );
              }}
            >
              <FolderOpen size={15} strokeWidth={1.6} aria-hidden="true" />
            </Button>
          </div>

          {#if revealError}
            <InlineNotice plain variant="destructive" message={revealError} />
          {/if}

          {#if review.inspection.warnings.length > 0 || review.inspection.incomplete}
            <InlineNotice
              variant="warning"
              title="Not everything could be checked"
              message={review.inspection.warnings.join(' ') || 'Some protected or unreadable locations could not be inspected.'}
            />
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
            <div class="flex items-center gap-3 border-y border-border py-3">
              <p class="min-w-0 flex-1 tabular-nums">
                {review.selectedIsLowerBound ? '≥ ' : ''}{formatBytes(review.selectedBytes)} selected
                <span class="block text-meta text-muted-foreground">The app and the {platformContextStore.appDataLabel} chosen below</span>
              </p>
              <Button size="md" onclick={() => review.prepare()} disabled={review.busy}>{review.isPreparing ? 'Preparing…' : 'Review uninstall'}</Button>
            </div>
          {/if}

          <section>
            <div class="flex items-baseline justify-between gap-3">
              <h3 class="text-body">Related {platformContextStore.appDataLabel}</h3>
              <span class="shrink-0 text-meta tabular-nums text-muted-foreground">{review.selectedRelatedIds.length} selected</span>
            </div>
            <p class="text-meta text-muted-foreground">Only exact bundle matches are selected for you.</p>

            {#if review.inspection.related_items.length === 0}
              <p class="py-6 text-meta text-muted-foreground">No related data was found.</p>
            {:else}
              <ul class="rows mt-1.5">
                {#each review.inspection.related_items as item (item.id)}
                  <li>
                    <label class="row cursor-pointer items-start" title={item.evidence}>
                      <input
                        type="checkbox"
                        checked={review.selectedRelatedIds.includes(item.id)}
                        onchange={() => review.toggleRelated(item.id)}
                        disabled={review.busy}
                        class="mt-0.5 accent-control"
                      />
                      <span class="min-w-0 flex-1">
                        <span class="flex flex-wrap items-center gap-x-3">
                          <span class="truncate">{relatedKindLabel(item.kind)}</span>
                          <Badge variant={confidenceTone[item.confidence]}>{confidenceLabel(item.confidence)}</Badge>
                        </span>
                        <span class="block text-meta break-all text-muted-foreground">{item.display_path}</span>
                      </span>
                      <span class="shrink-0 text-meta tabular-nums">{observedSize(item.allocated_size, item.quality)}</span>
                    </label>
                  </li>
                {/each}
              </ul>
            {/if}
          </section>
        </div>
      {/if}
    </div>
    {/if}
  </div>

  {#if isInstalledAppsInspectable}<AppLeftoverReview />{/if}
</div>
