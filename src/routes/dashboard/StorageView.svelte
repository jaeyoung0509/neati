<script lang="ts">
  import { onMount, tick, type Snippet } from 'svelte';
  import { RotateCw } from '@lucide/svelte';
  import type { CategoryResult, DashboardTab } from '../../lib/models/types';
  import { CleanFlow } from '../../lib/stores/cleanFlow.svelte';
  import { cleanReportStore } from '../../lib/stores/cleanReport.svelte';
  import { platformContextStore } from '../../lib/stores/platformContext.svelte';
  import { scanStore } from '../../lib/stores/scan.svelte';
  import { cleanableBytes, cleanupAvailability, isActionable, isBulkSelectable, sharedNames, summarizeCategory } from '../../lib/utils/cleanup';
  import { cleanupView } from '../../lib/utils/cleanupView';
  import { countLabel, formatBytes } from '../../lib/utils/format';
  import AnimatedValue from '../../lib/components/AnimatedValue.svelte';
  import Button from '../../lib/components/Button.svelte';
  import CategoryCard from '../../lib/components/CategoryCard.svelte';
  import Checkbox from '../../lib/components/Checkbox.svelte';
  import CleanupGuidanceList from '../../lib/components/CleanupGuidanceList.svelte';
  import CrewHead from '../../lib/components/CrewHead.svelte';
  import EmptyState from '../../lib/components/EmptyState.svelte';
  import EmptyTrashAction from '../../lib/components/EmptyTrashAction.svelte';
  import FloatBar from '../../lib/components/FloatBar.svelte';
  import InlineNotice from '../../lib/components/InlineNotice.svelte';
  import LoadingActionContent from '../../lib/components/LoadingActionContent.svelte';
  import ScanFreshnessNotice from '../../lib/components/ScanFreshnessNotice.svelte';
  import StorageScanDetails from '../../lib/components/StorageScanDetails.svelte';
  import StorageScanProgress from '../../lib/components/StorageScanProgress.svelte';
  import CacheRow from '../../lib/components/clean/CacheRow.svelte';
  import CleanFlowDialogs from '../../lib/components/clean/CleanFlowDialogs.svelte';
  import CleanReport from '../../lib/components/clean/CleanReport.svelte';
  import CleanRunStatus from '../../lib/components/clean/CleanRunStatus.svelte';
  import HeldByAppsRow from '../../lib/components/clean/HeldByAppsRow.svelte';
  import CleanScene from '../../lib/components/clean/CleanScene.svelte';

  /** Dusty's page (#579): caches tools can download again, and nothing else. */
  interface Props {
    onSelectCategory: (category: CategoryResult) => void;
    onNavigateTab?: (tab: DashboardTab) => void;
    /** The pages that open from Caches. */
    more?: Snippet;
  }

  let { onSelectCategory, onNavigateTab, more }: Props = $props();

  /** Rows before "Show all": what matters is the largest. */
  const FIRST_ROWS = 10;
  const regionId = $props.id();
  const flow = new CleanFlow('caches');

  let showAll = $state(false);
  let itemDetailsOpen = $state(false);

  let scan = $derived(scanStore.lastScan);
  let presentation = $derived(cleanupView(scan, scanStore.freshness, scanStore.discovery, !!scanStore.error));
  let availability = $derived(cleanupAvailability(presentation.items));
  let summary = $derived(summarizeCategory(presentation.items, scanStore.selectedMap));
  let ready = $derived(presentation.items.filter(isBulkSelectable).sort((a, b) => cleanableBytes(b) - cleanableBytes(a)));
  let rows = $derived(showAll ? ready : ready.slice(0, FIRST_ROWS));
  let shared = $derived(sharedNames(ready));
  let categories = $derived(
    [...(scan?.categories ?? [])].sort((a, b) => summarizeCategory(b.items).cleanable_bytes - summarizeCategory(a.items).cleanable_bytes)
  );
  let working = $derived(scanStore.isCleaning || scanStore.isRefreshingAfterClean);
  let settled = $derived(!scanStore.isScanning && !working);
  // A finished clean keeps the headline it counted up to (#628).
  let report = $derived(settled ? cleanReportStore.view : null);
  let cleaned = $derived(working ? scanStore.cleanProgress.clearedBytes : report?.removedBytes ?? null);
  let measured = $derived(!!scan && presentation.hasMeasuredResults);
  let canQuit = $derived(platformContextStore.context?.platform === 'macos');

  let headline = $derived.by(() => {
    if (scanStore.isScanning) return 'Looking for old caches';
    if (!measured) return presentation.title;
    if (presentation.kind === 'retained') return 'Nothing to clean right now';
    return null;
  });

  onMount(() => {
    void platformContextStore.load();
    return () => flow.dispose();
  });

  function openItemDetails() {
    itemDetailsOpen = true;
    void tick().then(() => {
      const control = document.getElementById(`${regionId}-item-details`);
      control?.scrollIntoView({ block: 'center' });
      control?.focus({ preventScroll: true });
    });
  }
</script>

{#snippet scene()}<CleanScene {flow} />{/snippet}

<div id={regionId} role="region" aria-label="Caches" tabindex="-1" class="outline-none">
  <CrewHead crew={['dusty']} working={scanStore.isScanning} scene={working ? scene : undefined}>
    {#snippet title()}
      {#if cleaned !== null}<AnimatedValue value={formatBytes(cleaned)} /> cleaned up
      {:else if report?.headline}{report.headline}
      {:else if headline}{headline}
      {:else}<AnimatedValue intro value={formatBytes(availability.ready)} /> of old caches{/if}
    {/snippet}
    {#snippet detail()}
      {#if working}<CleanRunStatus />
      {:else if scanStore.isScanning}<p>Nothing is deleted while neati looks.</p>
      {:else if report && (report.removedBytes !== null || report.headline)}
        <p>{report.sentence}{#if presentation.current && availability.ready > 0}{' '}<span class="tabular-nums">{formatBytes(availability.ready)}</span> is still ready to clean.{/if}</p>
      {:else if !measured || presentation.kind === 'retained'}<p>{presentation.description}</p>
      {:else if !presentation.current}<p>{scanStore.discovery.status === 'exhausted' ? 'These results are out of date. Scan again before cleaning.' : presentation.description}</p>
      {:else}<p>Your tools download these again when they need them.</p>{/if}
    {/snippet}
    {#snippet tools()}
      {#if canQuit}<EmptyTrashAction disabled={!settled} />{/if}
      {#if scanStore.isRefreshingAfterClean && scanStore.isScanning}
        <Button variant="ghost" size="sm" motion="paint" disabled={scanStore.isCancelling || !scanStore.scanId} onclick={() => void scanStore.cancelScan()} aria-label={scanStore.isCancelling ? 'Stopping scan' : 'Stop scan'}>{scanStore.isCancelling ? 'Stopping…' : 'Stop'}</Button>
      {/if}
      <Button
        variant="ghost"
        size="sm"
        disabled={!settled}
        onclick={() => void scanStore.runScan()}
        class="gap-1.5"
        id="storage-scan-button"
        motion="paint"
      >
        <LoadingActionContent busy={scanStore.isScanning} busyLabel="Scanning…" word="scanning">
          <RotateCw size={14} strokeWidth={1.6} aria-hidden="true" /><span>{scan ? 'Scan again' : 'Scan'}</span>
        </LoadingActionContent>
      </Button>
    {/snippet}
  </CrewHead>

  <div class="space-y-5">
    {#if scanStore.isScanning && !working}<StorageScanProgress />{/if}

    {#if scanStore.error}
      <InlineNotice variant="destructive" message={scanStore.error} />
    {/if}

    {#if report}<CleanReport />{/if}

    {#if settled}
      {#if scan && ((scanStore.freshness !== 'fresh' && scanStore.freshness !== 'failed') || scanStore.discovery.status !== 'exhausted')}
        <ScanFreshnessNotice compact showRetry={false} />
      {/if}

      {#if !measured}
        <Button variant="primary" size="lg" onclick={() => void scanStore.runScan()}>{scan ? 'Scan again' : 'Scan caches'}</Button>
      {/if}

      {#if measured && ready.length > 0}
        <section aria-labelledby={`${regionId}-ready`}>
          <div class="flex min-h-9 items-center gap-3 border-b border-border text-meta text-muted-foreground">
            <Checkbox
              class="h-8 w-6 shrink-0"
              checked={scanStore.bulkSelection.all}
              indeterminate={scanStore.bulkSelection.mixed}
              disabled={!scanStore.canClean || flow.isPreparing}
              ariaLabel="Select all available cleanup items"
              onchange={(checked) => scanStore.setAllSelected(checked)}
            />
            <h2 id={`${regionId}-ready`}>{presentation.estimateLabel}</h2>
            <span class="ml-auto">Largest first</span>
          </div>
          <ul class="rows rise">
            {#each rows as item (item.id)}<CacheRow {item} placed={shared.has(item.name)} disabled={!scanStore.canClean || flow.isPreparing} />{/each}
          </ul>
          {#if ready.length > FIRST_ROWS}
            <Button variant="ghost" size="sm" class="mt-1 -ml-2" aria-expanded={showAll} onclick={() => (showAll = !showAll)}>
              {showAll ? 'Show fewer' : `Show all ${ready.length}`}
            </Button>
          {/if}
        </section>
      {/if}

      {#if presentation.current && measured && (availability.running > 0 || availability.review > 0 || summary.unestimated_count > 0)}
        <section class="rows text-body" aria-label="Needs you first">
          {#if availability.running > 0}<HeldByAppsRow {flow} bytes={availability.running} />{/if}
          {#if availability.review > 0 || summary.unestimated_count > 0}
            <div class="row">
              <p class="min-w-0 flex-1">
                {#if availability.review > 0}{formatBytes(availability.review)} needs review{/if}{#if availability.review > 0 && summary.unestimated_count > 0}{' · '}{/if}{#if summary.unestimated_count > 0}{countLabel(summary.unestimated_count, 'action')} without a size estimate{/if}
              </p>
              <Button variant="outline" size="sm" onclick={openItemDetails}>Review items</Button>
            </div>
          {/if}
        </section>
      {/if}

      {@render more?.()}

      {#if scan && categories.length > 0}
        <section aria-labelledby={`${regionId}-kinds`}>
          <h2 id={`${regionId}-kinds`} class="border-b border-border pb-2 text-meta text-muted-foreground">By kind</h2>
          <div class="rows">
            {#each categories as category (category.category)}
              <CategoryCard categoryResult={category} {onSelectCategory} />
            {/each}
          </div>
        </section>
      {:else if scan && !scanStore.error}
        <EmptyState title={presentation.title} description={presentation.description} class="py-10" />
      {/if}

      {#if scan}
        <!-- Explanations wait below the list, closed; the decision comes first. -->
        <div>
          <StorageScanDetails {scan} discovery={scanStore.discovery} />
          <CleanupGuidanceList {scan} bind:open={itemDetailsOpen} summaryId={`${regionId}-item-details`} onCategory={onSelectCategory} onQuit={canQuit ? () => void flow.previewQuit() : undefined} onNavigate={onNavigateTab} current={scanStore.canClean} />
        </div>
      {/if}

      <!-- The action follows the list in both visual and keyboard order. -->
      {#if scan && presentation.items.some(isActionable)}
        <FloatBar label="Cleanup selection and actions">
          <p class="min-w-0 flex-1 text-meta text-muted-foreground">
            <span class="text-body text-foreground">
              {#if scanStore.selectedCount === 0}Nothing selected
              {:else if scanStore.reclaimableBytes > 0}<AnimatedValue value={formatBytes(scanStore.reclaimableBytes)} /> selected
              {:else}{scanStore.selectedCount} selected, size not estimated{/if}
            </span>
            {#if scanStore.manualSelectedCount > 0}<span class="block text-foreground">{countLabel(scanStore.manualSelectedCount, 'item needs', 'items need')} a separate action. Deselect {scanStore.manualSelectedCount === 1 ? 'it' : 'them'} to clean the rest.</span>{/if}
            <span class="block">Deleted permanently{#if scanStore.reclaimableBytes > 0 && summary.selected_unestimated_count > 0} · {summary.selected_unestimated_count} without a size estimate{/if}</span>
          </p>
          <Button
            variant="primary"
            size="lg"
            disabled={!scanStore.canClean || flow.selectedItems.length === 0 || flow.isPreparing || scanStore.manualSelectedCount > 0}
            title={scanStore.manualSelectedCount > 0 ? 'These items need a separate action' : undefined}
            onclick={() => void flow.start()}
          >
            <LoadingActionContent busy={flow.isPreparing} busyLabel="Preparing…">Clean caches</LoadingActionContent>
          </Button>
        </FloatBar>
      {/if}
    {/if}
  </div>
</div>

<CleanFlowDialogs {flow} {regionId} />
