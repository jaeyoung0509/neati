<script lang="ts">
  import { describeError } from '../../lib/utils/errors';
  import EmptyTrashAction from "../../lib/components/EmptyTrashAction.svelte";
  import CleanupQuitDialog from '../../lib/components/CleanupQuitDialog.svelte';
  import { quitAndRescan } from '../../lib/utils/cleanupQuit';
  import CleanupReviewDialog from '../../lib/components/CleanupReviewDialog.svelte';
  import InlineNotice from '../../lib/components/InlineNotice.svelte';
  import ScanFreshnessNotice from '../../lib/components/ScanFreshnessNotice.svelte';
  import { onMount, tick, untrack } from 'svelte';
  import type { CategoryResult, DashboardTab, PlanPreview, CleanupQuitPreview, DeveloperArtifact } from '../../lib/models/types';
  import { scanStore } from '../../lib/stores/scan.svelte';
  import { platformContextStore } from '../../lib/stores/platformContext.svelte';
  import { platformCapabilitiesStore } from '../../lib/stores/platformCapabilities.svelte';
  import {
    tauriOpenStorageSettings, tauriPreviewCleanupQuit, tauriTerminateMemoryGroup,
  } from '../../lib/utils/tauri';
  import Button from '../../lib/components/Button.svelte';
  import PageHeader from '../../lib/components/PageHeader.svelte';
  import CleanProgressCard from '../../lib/components/CleanProgressCard.svelte';
  import CategoryCard from '../../lib/components/CategoryCard.svelte';
  import Checkbox from '../../lib/components/Checkbox.svelte';
  import ShareBar, { shareTone, type SharePart } from '../../lib/components/ShareBar.svelte';
  import StorageSummary from '../../lib/components/StorageSummary.svelte';
  import StorageScanProgress from '../../lib/components/StorageScanProgress.svelte';
  import StorageScanDetails from '../../lib/components/StorageScanDetails.svelte';
  import CleanupGuidanceList from '../../lib/components/CleanupGuidanceList.svelte';
  import EmptyState from '../../lib/components/EmptyState.svelte';
  import { cleanupView } from '../../lib/utils/cleanupView';
  import CleanResultModal from '../../lib/components/CleanResultModal.svelte';
  import ProjectCleanReceipt from '../../lib/components/ProjectCleanReceipt.svelte';
  import type { ProjectCleanOutcome } from '../../lib/utils/cleanResult';
  import LoadingActionContent from '../../lib/components/LoadingActionContent.svelte';
  import SelectionToolbar from '../../lib/components/SelectionToolbar.svelte';
  import ProjectBuildOutputCard from '../../lib/components/ProjectBuildOutputCard.svelte';
  import { projectCleanupStore } from '../../lib/stores/projectCleanup.svelte';
  import { formatBytes } from '../../lib/utils/format';
  // Caches renders from the dashboard chunk; the other Clean workflows load
  // on first use (#540).
  import LazyView from '../../lib/components/LazyView.svelte';
  import { lazyStorageViews } from './dashboardViews';
  import { cleanupAvailability, isActionable, summarizeCategory } from '../../lib/utils/cleanup';
  import { RotateCw, HardDrive, ExternalLink } from '@lucide/svelte';

  const PROJECTS_PART = 'project-folders';

  interface Props {
    onSelectCategory: (category: CategoryResult) => void;
    onNavigateTab?: (tab: DashboardTab) => void;
    initialTab?: 'cleanup' | 'developer-artifacts' | 'large-files' | 'applications' | 'disks';
    onSelectWorkflow?: (tab: 'cleanup' | 'developer-artifacts' | 'large-files' | 'applications' | 'disks') => void;
  }

  let {
    onSelectCategory,
    onNavigateTab,
    initialTab = 'cleanup',
    onSelectWorkflow,
  }: Props = $props();

  let activeSecondaryTab = $state<'cleanup' | 'developer-artifacts' | 'large-files' | 'applications' | 'disks'>('cleanup');

  onMount(() => {
    void platformCapabilitiesStore.load();
    void platformContextStore.load();
    return () => { quitCancelled = true; };
  });

  let isApplicationsInspectable = $derived(
    platformCapabilitiesStore.isInspectable('installed_apps')
  );

  $effect(() => {
    if (initialTab === 'applications' && !isApplicationsInspectable) {
      activeSecondaryTab = 'cleanup';
    } else {
      activeSecondaryTab = initialTab;
    }
  });
  // Project build output is part of Clean (#494): check the saved folders when
  // Clean is shown and Projects changed them since the last check (#548).
  $effect(() => {
    if (activeSecondaryTab === 'cleanup' && projectCleanupStore.needsRefresh && projectCleanupStore.hasSavedFolders) {
      untrack(() => void projectCleanupStore.refresh());
    }
  });
  let scan = $derived(scanStore.lastScan);
  let presentation = $derived(cleanupView(scan, scanStore.freshness, scanStore.discovery, !!scanStore.error));
  let orderedCategories = $derived(
    [...(scan?.categories ?? [])].sort((a, b) =>
      summarizeCategory(b.items).cleanable_bytes - summarizeCategory(a.items).cleanable_bytes
    )
  );
  /** The list and the share bar show the same parts in the same order (#579). */
  let shareParts = $derived.by((): SharePart[] => {
    const parts: SharePart[] = orderedCategories.map((category) => ({
      id: category.category,
      bytes: cleanupAvailability(category.items).ready,
      off: !category.items.some((item) => scanStore.selectedMap[item.id]),
    }));
    parts.push({ id: PROJECTS_PART, bytes: projectCleanupStore.readyBytes, off: projectCleanupStore.selectedIds.length === 0 });
    return parts.filter((part) => part.bytes > 0).sort((a, b) => b.bytes - a.bytes);
  });
  let tones = $derived(new Map(shareParts.map((part, rank) => [part.id, shareTone(rank, part.off)])));
  let rowIds = $derived.by(() => {
    const ranked = shareParts.map((part) => part.id);
    const rest = [...orderedCategories.map((category) => category.category as string), PROJECTS_PART];
    return [...ranked, ...rest.filter((id) => !ranked.includes(id))];
  });
  let hoveredPart = $state<string | null>(null);
  let hasSelectedAction = $derived(
    scan?.categories.some(category => category.items.some(
      item => scanStore.selectedMap[item.id] && isActionable(item)
    )) ?? false
  );
  let projectSelection = $derived(projectCleanupStore.selectedItems);
  /** What happened to project build output in the last Clean (#547). */
  let projectOutcome = $state<ProjectCleanOutcome | null>(null);

  function rescanAll() {
    void scanStore.runScan();
    void projectCleanupStore.refresh();
  }

  /**
   * The one Clean action also removes project build output (#494): exactly the
   * units that were on screen when the person asked, never the selection at
   * the moment the caches finish (#547).
   */
  async function cleanProjects(items: readonly DeveloperArtifact[]): Promise<void> {
    if (items.length === 0) return;
    const removal = await projectCleanupStore.clean(items.map((item) => item.id));
    projectOutcome = removal
      ? { removal, error: null }
      : { removal: null, error: projectCleanupStore.error ?? 'Project build output was not removed.' };
  }
  let showResultModal = $state(false);
  let review = $state<{ scanId: string; plan: PlanPreview; projects: DeveloperArtifact[] } | null>(null);
  let isPreparingReview = $state(false);
  let quitPreview = $state<CleanupQuitPreview | null>(null);
  let quitBusy = $state(false);
  let quitProgress = $state('');
  let quitCancelled = false;
  let itemDetailsOpen = $state(false);
  let runningItems = $derived(scan?.categories.flatMap(category => category.items)
    .filter(item => item.owner_running && isActionable(item)) ?? []);

  let isPreviewingQuit = $state(false);

  async function previewQuit() {
    // Both the summary and the guidance list can ask; one review at a time.
    if (!scan || !scanStore.canClean || isPreparingReview) return;
    isPreparingReview = true;
    isPreviewingQuit = true;
    try {
      quitProgress = '';
      quitPreview = await tauriPreviewCleanupQuit(scan.scan_id, runningItems.map(item => item.id));
    } catch (error) { scanStore.error = describeError(error); }
    finally { isPreparingReview = false; isPreviewingQuit = false; }
  }

  function cancelQuit() {
    quitCancelled = true;
    if (!quitBusy) quitPreview = null;
  }

  async function confirmQuit() {
    if (!quitPreview || quitPreview.scan_id !== scan?.scan_id || !scanStore.canClean) {
      quitProgress = 'The scan changed. Close this dialog and try again.';
      return;
    }
    quitBusy = true;
    quitCancelled = false;
    try {
      const items = await quitAndRescan(quitPreview, {
        quit: lease => tauriTerminateMemoryGroup(lease, 'graceful'),
        scan: () => scanStore.runScan(),
        cancelled: () => quitCancelled,
        progress: message => { quitProgress = message; },
      });
      if (quitCancelled) { quitPreview = null; return; }
      if (!items.length) { quitProgress = 'No reviewed caches are ready. Check the latest scan.'; return; }
      const scanId = scanStore.lastScan?.scan_id;
      // Provider units can still require review after their owner exits and
      // therefore are not preselected by the fresh scan.
      for (const item of items) scanStore.setItemSelected(item.id, true);
      const plan = await scanStore.prepareCleanup(items);
      if (quitCancelled) { quitPreview = null; return; }
      if (plan && scanId && scanStore.lastScan?.scan_id === scanId && scanStore.canClean) {
        quitPreview = null;
        // Always review newly available targets after a quit; the original
        // dialog authorized app shutdown, not an unseen deletion plan. It named
        // only these apps' caches, so project output never joins here (#547).
        review = { scanId, plan, projects: [] };
      } else { quitProgress = scanStore.error ?? 'The caches changed. Close this dialog and check the latest scan.'; }
    } catch (error) { quitProgress = describeError(error); }
    finally { quitBusy = false; }
  }

  const storagePanelId = $props.id();
  function openItemDetails() {
    itemDetailsOpen = true;
    void tick().then(() => {
      const control = document.getElementById(`${storagePanelId}-item-details`);
      control?.scrollIntoView({ block: 'center' });
      control?.focus({ preventScroll: true });
    });
  }
  const baseStorageTabs = [
    { id: 'cleanup', label: 'Cleanup' },
    { id: 'developer-artifacts', label: 'Developer Artifacts' },
    { id: 'large-files', label: 'Large Files' },
    { id: 'applications', label: 'Applications' },
    { id: 'disks', label: 'Disks' },
  ];
  let storageTabs = $derived(
    baseStorageTabs.filter((tab) => tab.id !== 'applications' || isApplicationsInspectable)
  );

  async function handleCleanSelected() {
    if (!scan || !scanStore.canClean) return;
    projectOutcome = null;
    const projects = [...projectSelection];
    if (!hasSelectedAction) {
      await cleanProjects(projects);
      return;
    }
    const scanId = scan.scan_id;
    const items = scan.categories.flatMap(category => category.items)
      .filter(item => scanStore.selectedMap[item.id] && isActionable(item));
    isPreparingReview = true;
    try {
      const plan = await scanStore.prepareCleanup(items);
      if (plan && scanStore.lastScan?.scan_id === scanId && scanStore.canClean) {
        if (plan.requires_confirmation) {
          review = { scanId, plan, projects };
        } else {
          await runClean(plan, false, projects);
        }
      }
    } finally {
      isPreparingReview = false;
    }
  }

  /** Caches first, then project output, then one result for both. */
  async function runClean(plan: PlanPreview, confirmed: boolean, projects: readonly DeveloperArtifact[]) {
    const result = await scanStore.executePreparedPlan(plan, confirmed);
    if (!result) return false;
    await cleanProjects(projects);
    showResultModal = true;
    return true;
  }

  function confirmCleanup() {
    if (!review || review.scanId !== scan?.scan_id || !scanStore.canClean) return;
    const { plan, projects } = review;
    review = null;
    projectOutcome = null;
    // The review trigger becomes disabled during cleanup. Focus the active
    // panel itself while work runs; restoring to the tab made WebKit draw a
    // prominent blue focus rectangle around a tab the user had not selected.
    queueMicrotask(() => document.getElementById(storagePanelId)?.focus());
    // Execute only the reviewed selection, even if another consumer selected
    // additional items while the review was open. Backend plans revalidate it.
    void runClean(plan, true, projects).then((finished) => {
      if (!finished) document.getElementById(storagePanelId)?.focus();
    });
  }

  function handleTabClick(tab: 'cleanup' | 'developer-artifacts' | 'large-files' | 'applications' | 'disks') {
    if (tab === 'applications' && !isApplicationsInspectable) {
      return;
    }
    if (onSelectWorkflow) {
      onSelectWorkflow(tab);
      void tick().then(() => document.getElementById(storagePanelId)?.focus());
      return;
    }
    activeSecondaryTab = tab;
    void tick().then(() => document.getElementById(storagePanelId)?.focus());
  }
</script>


<div class="storage-workspace">
  {#key activeSecondaryTab}
  <div class="enter-page space-y-4">
  {#if activeSecondaryTab === 'cleanup'}
  <PageHeader title="Caches" class="storage-header">
    {#snippet actions()}
      {#if platformContextStore.context?.platform === "macos"}
        <EmptyTrashAction disabled={scanStore.isScanning || scanStore.isCleaning} />
      {/if}
      <Button
        variant="outline"
        size="sm"
        disabled={scanStore.isScanning || scanStore.isCleaning}
        onclick={rescanAll}
        class="gap-1.5"
        id="storage-scan-button"
        motion="paint"
      >
        <LoadingActionContent busy={scanStore.isScanning} busyLabel="Scanning…" word="scanning">
          <RotateCw size={13} aria-hidden="true" /><span>Scan Storage</span>
        </LoadingActionContent>
      </Button>
    {/snippet}
  </PageHeader>
  {/if}

  {#if platformCapabilitiesStore.error !== null && platformCapabilitiesStore.capabilities === null}
    <InlineNotice
      variant="destructive"
      message={`Could not verify installed-application inspection: ${platformCapabilitiesStore.error}. Retry to restore Applications.`}
      actionLabel="Retry"
      onAction={() => void platformCapabilitiesStore.load(true)}
    />
  {/if}

  <div
    class="space-y-4 rounded-xl outline-none"
    id={storagePanelId}
    role="region"
    aria-label={storageTabs.find(tab => tab.id === activeSecondaryTab)?.label}
    tabindex="-1"
  >
  {#if activeSecondaryTab === 'developer-artifacts'}
    <LazyView view={lazyStorageViews['developer-artifacts']}>
      {#snippet children(DeveloperArtifactsView)}<DeveloperArtifactsView />{/snippet}
    </LazyView>
  {:else if activeSecondaryTab === 'large-files'}
    <LazyView view={lazyStorageViews['large-files']}>
      {#snippet children(LargeFilesView)}<LargeFilesView />{/snippet}
    </LazyView>
  {:else if activeSecondaryTab === 'applications'}
    <LazyView view={lazyStorageViews.applications}>
      {#snippet children(ApplicationsView)}<ApplicationsView />{/snippet}
    </LazyView>
  {:else if activeSecondaryTab === 'disks'}
    <LazyView view={lazyStorageViews.disks}>
      {#snippet children(DiskView)}
        <DiskView
          onReviewCategory={(cat) => {
            activeSecondaryTab = 'cleanup';
            onSelectCategory(cat);
          }}
        />
      {/snippet}
    </LazyView>
  {:else}
    {#if !scanStore.isScanning && !scanStore.isCleaning && !scanStore.isRefreshingAfterClean}
      <StorageSummary onQuit={platformContextStore.context?.platform === 'macos' ? previewQuit : undefined} onReview={openItemDetails} actionsDisabled={isPreparingReview || quitBusy} quitBusy={isPreviewingQuit} />
    {/if}

    <!-- No old inventory or selection is exposed while the new scan runs. -->
    {#if scanStore.isScanning}
      <StorageScanProgress />
    {/if}

    <!-- Cleaning In Progress Bar -->
    {#if scanStore.isCleaning}
      <CleanProgressCard progress={scanStore.cleanProgress} startedAt={scanStore.cleanStartedAt} />
    {/if}

    <!-- Error Alert -->
    {#if scanStore.error}
      <InlineNotice
        variant="destructive"
        title="Storage check needs attention"
        message={scanStore.error}
      />
    {/if}

    <!-- Scan freshness / remediation notice -->
    {#if scan && !scanStore.isScanning && !scanStore.isCleaning && !scanStore.isRefreshingAfterClean}
    {#if (scanStore.freshness !== 'fresh' && scanStore.freshness !== 'failed') || scanStore.discovery.status !== 'exhausted'}
      <ScanFreshnessNotice compact showRetry={false} />
    {/if}
    {/if}

    <!-- Categories Section -->
    {#if !scanStore.isScanning && !scanStore.isCleaning && !scanStore.isRefreshingAfterClean}
    <div class="space-y-3">
      <h2 class="sr-only">Choose what to clean</h2>
      {#if scan && presentation.items.length > 0}
        {#if presentation.kind === 'retained'}
          <p class="text-body text-muted-foreground">{presentation.description}</p>
        {/if}
        {#if shareParts.length > 1}
          <ShareBar parts={shareParts} active={hoveredPart} onhover={(id) => (hoveredPart = id)} />
        {/if}
        <div class="category-list surface overflow-hidden">
          {#if scanStore.canClean && scanStore.bulkSelection.count > 0}
          <div class="flex flex-wrap items-center gap-x-2 border-b border-border py-1 pl-2 pr-4">
            <Checkbox
              class="min-h-8 gap-3 px-2"
              label="Select all"
              checked={scanStore.bulkSelection.all}
              indeterminate={scanStore.bulkSelection.mixed}
              disabled={!scanStore.canClean || isPreparingReview || scanStore.bulkSelection.count === 0}
              ariaLabel="Select all available cleanup items"
              onchange={(checked) => scanStore.setAllSelected(checked)}
            />
            <span class="text-meta text-muted-foreground">{scanStore.bulkSelection.count} available · running apps excluded</span>
            <span class="ml-auto text-meta text-muted-foreground">Largest first</span>
          </div>
          {/if}
          {#each rowIds as id (id)}
            {@const categoryResult = orderedCategories.find((category) => category.category === id)}
            {@const dimmed = hoveredPart !== null && hoveredPart !== id}
            {#if categoryResult}
              <CategoryCard
                {categoryResult}
                tone={tones.get(id)}
                {dimmed}
                onhover={(hovering) => (hoveredPart = hovering && tones.has(id) ? id : null)}
                onSelectCategory={(cat) => onSelectCategory(cat)}
              />
            {:else}
              <ProjectBuildOutputCard
                tone={tones.get(id)}
                {dimmed}
                onhover={(hovering) => (hoveredPart = hovering && tones.has(id) ? id : null)}
                disabled={!scanStore.canClean || isPreparingReview || scanStore.isCleaning}
                onOpenProjects={() => handleTabClick('developer-artifacts')}
              />
            {/if}
          {/each}
        </div>
      {:else}
        <EmptyState icon={HardDrive} title={presentation.title} description={presentation.description} class="py-10" />
      {/if}
    </div>
    {/if}
    {#if projectOutcome && !showResultModal && projectCleanupStore.phase !== 'cleaning'}
      <ProjectCleanReceipt outcome={projectOutcome} />
    {/if}
    {#if scan && !scanStore.isScanning && !scanStore.isCleaning && !scanStore.isRefreshingAfterClean}
      <!-- Explanations wait below the list, closed; the decision comes first. -->
      <div class="flex flex-wrap items-start justify-between gap-2">
        <div class="min-w-0 flex-1">
          <StorageScanDetails {scan} discovery={scanStore.discovery} />
          <CleanupGuidanceList {scan} bind:open={itemDetailsOpen} summaryId={`${storagePanelId}-item-details`} onCategory={onSelectCategory} onQuit={platformContextStore.context?.platform === 'macos' ? previewQuit : undefined} onNavigate={onNavigateTab} current={scanStore.canClean} />
        </div>
        <Button variant="ghost" size="xs" onclick={() => tauriOpenStorageSettings()} class="shrink-0 gap-1.5 text-muted-foreground">
          <ExternalLink size={12} aria-hidden="true" />Storage Settings
        </Button>
      </div>
    {/if}
    <!-- Review follows the list in both visual and keyboard order. -->
      {#if scan && (presentation.items.some(isActionable) || projectSelection.length > 0) && !scanStore.isScanning && !scanStore.isCleaning && !scanStore.isRefreshingAfterClean}
      <div class="storage-selection overlay-surface">
      <SelectionToolbar
        selectedCount={scanStore.selectedCount + projectSelection.length}
        selectedBytes={scanStore.reclaimableBytes + projectCleanupStore.selectedBytes}
        unestimatedCount={summarizeCategory(scan?.categories.flatMap(category => category.items) ?? [], scanStore.selectedMap).selected_unestimated_count}
        manualCount={scanStore.manualSelectedCount}
        actionLabel="Clean selected"
        onAction={handleCleanSelected}
        isActionDisabled={!scanStore.canClean || (!hasSelectedAction && projectSelection.length === 0) || isPreparingReview || projectCleanupStore.phase === 'cleaning'}
        isActionLoading={scanStore.isCleaning || isPreparingReview || projectCleanupStore.phase === 'cleaning'}
        isSelectionDisabled={!scanStore.canClean}
      >
      </SelectionToolbar>
      </div>
      {/if}

  {/if}

  </div>
  </div>
  {/key}

  {#if review}
    <CleanupReviewDialog
      plan={review.plan}
      items={scan?.categories.flatMap(category => category.items) ?? []}
      projects={review.projects}
      disabled={review.scanId !== scan?.scan_id || !scanStore.canClean}
      onCancel={() => (review = null)}
      onConfirm={confirmCleanup}
    />
  {/if}

  {#if showResultModal && scanStore.lastCleanResult}
    <CleanResultModal
      result={scanStore.lastCleanResult}
      projects={projectOutcome}
      onClose={() => (showResultModal = false)}
      returnFocusTargetId="storage-scan-button"
    />
  {/if}
</div>

<style>
  /* Hallmark: modern-minimal workbench; DESIGN.md; designed-as-app. */
  .storage-workspace { container-type: inline-size; }
  @container (min-width: 480px) {
    .storage-workspace :global(.storage-header) { flex-direction: row; align-items: center; }
  }
  /* The one action floats over the rows it acts on, always in reach (#579). */
  .storage-selection {
    position: sticky;
    bottom: 16px;
    z-index: 2;
    padding: 10px 10px 10px 20px;
    border-radius: 1.75rem;
  }
</style>

{#if quitPreview}
  <CleanupQuitDialog preview={quitPreview} busy={quitBusy} progress={quitProgress} onCancel={cancelQuit} onConfirm={confirmQuit} />
{/if}
