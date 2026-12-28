<script lang="ts">
  import Select from '../../lib/components/Select.svelte';
  import type { CategoryResult, PlanPreview } from '../../lib/models/types';
  import CleanProgressCard from '../../lib/components/CleanProgressCard.svelte';
  import { scanStore } from '../../lib/stores/scan.svelte';
  import { formatBytes } from '../../lib/utils/format';
  import { cleanupEstimateLabels } from '../../lib/utils/cleanupView';
  import { scanCompletionNotice } from '../../lib/utils/cleanupSummary';
  import {
    cleanableBytes,
    emptyCategoryMessage,
    filterAndSortCleanupItems,
    isActionable,
    summarizeCategory,
    type CleanupSortMode,
  } from '../../lib/utils/cleanup';
  import Button from '../../lib/components/Button.svelte';
  import ItemRow from '../../lib/components/ItemRow.svelte';
  import CleanResultModal from '../../lib/components/CleanResultModal.svelte';
  import CleanupReviewDialog from '../../lib/components/CleanupReviewDialog.svelte';
  import LoadingActionContent from '../../lib/components/LoadingActionContent.svelte';
  import InlineNotice from '../../lib/components/InlineNotice.svelte';
  import ScanFreshnessNotice from '../../lib/components/ScanFreshnessNotice.svelte';
  import { ArrowLeft } from '@lucide/svelte';
  import EmptyState from '../../lib/components/EmptyState.svelte';
  import FloatBar from '../../lib/components/FloatBar.svelte';
  import PageHeader from '../../lib/components/PageHeader.svelte';
  import SearchField from '../../lib/components/SearchField.svelte';

  interface Props {
    categoryResult: CategoryResult;
    onBack: () => void;
    onNavigateTab?: (tab: 'models' | 'docker') => void;
  }

  let { categoryResult, onBack, onNavigateTab }: Props = $props();

  let searchQuery = $state('');
  let sortMode = $state<CleanupSortMode>('size');
  let showResultModal = $state(false);
  let review = $state<{ scanId: string; plan: PlanPreview } | null>(null);
  let isPreparingReview = $state(false);

  let filteredItems = $derived.by(() => {
    return filterAndSortCleanupItems(
      categoryResult.items,
      'all',
      searchQuery,
      sortMode
    );
  });

  let cleanableFilteredItems = $derived(filteredItems.filter(isActionable));

  let noCleanableReason = $derived.by(() => {
    if (filteredItems.length === 0) return 'No matching items.';
    if (cleanableFilteredItems.length > 0) return null;
    return emptyCategoryMessage(
      summarizeCategory(filteredItems, scanStore.selectedMap),
      categoryResult.quality,
      categoryResult.category
    );
  });
  let selectFilteredTitle = $derived.by(() => {
    if (!scanStore.canClean) return scanCompletionNotice(scanStore.discovery) ?? 'Run a fresh scan before changing the selection.';
    return noCleanableReason ?? undefined;
  });

  let allFilteredSelected = $derived.by(() => {
    if (cleanableFilteredItems.length === 0) return false;
    return cleanableFilteredItems.every((i) => scanStore.selectedMap[i.id]);
  });

  let summary = $derived(summarizeCategory(categoryResult.items, scanStore.selectedMap));
  let estimateLabels = $derived(cleanupEstimateLabels(scanStore.freshness, scanStore.discovery));
  let presentedCount = $derived(summary.visible_count);

  let categorySelectedBytes = $derived(summary.selected_bytes);

  function toggleAllFiltered() {
    if (cleanableFilteredItems.length === 0) return;
    const next = !allFilteredSelected;
    for (const item of cleanableFilteredItems) {
      scanStore.setItemSelected(item.id, next);
    }
  }

  async function cleanSelected() {
    const scan = scanStore.lastScan;
    if (!scan || !scanStore.canClean) return;
    const items = categoryResult.items.filter(
      (item) => scanStore.selectedMap[item.id] && isActionable(item)
    );
    if (items.length === 0) return;
    const scanId = scan.scan_id;
    isPreparingReview = true;
    try {
      const plan = await scanStore.prepareCleanup(items);
      if (plan && scanStore.lastScan?.scan_id === scanId && scanStore.canClean) {
        if (plan.requires_confirmation) {
          review = { scanId, plan };
        } else {
          const result = await scanStore.executePreparedPlan(plan, false);
          if (result) showResultModal = true;
        }
      }
    } finally {
      isPreparingReview = false;
    }
  }

  function confirmCleanup() {
    if (!review || review.scanId !== scanStore.lastScan?.scan_id || !scanStore.canClean) return;
    const plan = review.plan;
    review = null;
    scanStore.executePreparedPlan(plan, true).then((result) => {
      if (result) showResultModal = true;
    });
  }

  let amount = $derived(
    summary.cleanable_bytes > 0
      ? `${formatBytes(summary.cleanable_bytes)} ${estimateLabels.current ? 'can be cleaned' : estimateLabels.categoryLabel.toLowerCase()}`
      : summary.cleanable_count > 0 ? 'Reclaim size not estimated' : emptyCategoryMessage(summary, categoryResult.quality, categoryResult.category),
  );
</script>

<div class="space-y-5">
  <PageHeader
    title={categoryResult.display_name}
    subtitle={`${presentedCount} ${presentedCount === 1 ? 'item' : 'items'} · ${amount}`}
    working={scanStore.isCleaning}
  >
    {#snippet actions()}
      <Button variant="ghost" size="sm" onclick={onBack} title="Back to Clean"><ArrowLeft size={14} strokeWidth={1.6} aria-hidden="true" />Back</Button>
    {/snippet}
  </PageHeader>
  <ScanFreshnessNotice />

  <!-- Stateful resources belong to their own pages. -->
  {#if categoryResult.category === 'model' || categoryResult.category === 'container'}
    {@const models = categoryResult.category === 'model'}
    <InlineNotice
      message={models
        ? 'Local models are kept until you choose. Look at them, or delete them, under Models.'
        : 'Docker and OrbStack data can hold your work, so neati only reports its size here. Clean it under Containers.'}
      actionLabel={onNavigateTab ? (models ? 'Open Models' : 'Open Containers') : undefined}
      onAction={() => onNavigateTab?.(models ? 'models' : 'docker')}
    />
  {/if}

  {#if scanStore.isCleaning}
    <CleanProgressCard progress={scanStore.cleanProgress} startedAt={scanStore.cleanStartedAt} compact />
  {/if}

  {#if scanStore.error}<InlineNotice variant="destructive" message={scanStore.error} />{/if}

  <div class="flex flex-wrap items-center gap-2">
    <SearchField bind:value={searchQuery} label="Filter by name or path" class="w-full @md:w-72" />
    <span class="ml-auto flex items-center gap-1.5">
      <Button
        variant="ghost"
        size="sm"
        disabled={cleanableFilteredItems.length === 0 || !scanStore.canClean}
        title={selectFilteredTitle}
        onclick={toggleAllFiltered}
      >{allFilteredSelected ? 'Deselect' : 'Select all'}</Button>
      <Select
        bind:value={sortMode}
        ariaLabel="Sort cleanup items"
        options={[
          { value: 'size', label: 'Largest first' },
          { value: 'modified', label: 'Recently modified' },
          { value: 'name', label: 'Name A–Z' },
        ]}
      />
    </span>
  </div>

  {#if filteredItems.length > 0}
    {#if noCleanableReason}<p class="text-meta text-muted-foreground">{noCleanableReason}</p>{/if}
    <div class="rows border-y border-border">
      {#each filteredItems as item (item.id)}<ItemRow {item} />{/each}
    </div>
  {:else}
    <EmptyState title={searchQuery ? `Nothing matches “${searchQuery}”` : 'Nothing here'} />
  {/if}

  {#if summary.selected_count > 0 && !scanStore.isCleaning}
    <FloatBar label="Selected caches">
      <p class="min-w-0 flex-1 tabular-nums">{categorySelectedBytes > 0 ? `${formatBytes(categorySelectedBytes)} selected` : `${summary.selected_count} selected`}<span class="block text-meta text-muted-foreground">Deleted permanently. Your tools rebuild or download it when needed.</span></p>
      <Button size="lg" disabled={!scanStore.canClean || isPreparingReview} onclick={cleanSelected}>
        <LoadingActionContent busy={isPreparingReview} busyLabel="Preparing…" word="working">Clean</LoadingActionContent>
      </Button>
    </FloatBar>
  {/if}

  {#if review}
    <CleanupReviewDialog
      plan={review.plan}
      items={categoryResult.items}
      disabled={review.scanId !== scanStore.lastScan?.scan_id || !scanStore.canClean}
      onCancel={() => (review = null)}
      onConfirm={confirmCleanup}
    />
  {/if}

  {#if showResultModal && scanStore.lastCleanResult}
    <CleanResultModal
      result={scanStore.lastCleanResult}
      onClose={() => {
        showResultModal = false;
        onBack();
      }}
    />
  {/if}
</div>
