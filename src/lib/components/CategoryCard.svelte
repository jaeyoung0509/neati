<script lang="ts">
  import type { CategoryResult } from '../models/types';
  import { formatBytes } from '../utils/format';
  import { cleanupAvailability, emptyCategoryMessage, isBulkSelectable, presentedItems, summarizeCategory } from '../utils/cleanup';
  import { scanStore } from '../stores/scan.svelte';
  import { cleanupEstimateLabels } from '../utils/cleanupView';
  import Checkbox from './Checkbox.svelte';
  import {
    Bot,
    Code2,
    Container,
    Cpu,
    Boxes,
    ChevronRight,
  } from '@lucide/svelte';

  interface Props {
    categoryResult: CategoryResult;
    onSelectCategory?: (category: CategoryResult) => void;
    /** The part this row has in the share bar, as its `share-*` class. */
    tone?: string;
    /** Another part of the share bar is being pointed at. */
    dimmed?: boolean;
    onhover?: (hovering: boolean) => void;
  }

  let { categoryResult, onSelectCategory, tone, dimmed = false, onhover }: Props = $props();

  const icons = {
    ai: Bot,
    developer: Code2,
    container: Container,
    model: Boxes,
    system: Cpu,
  };

  let Icon = $derived(icons[categoryResult.category] || Boxes);

  // The card and its detail view read the same presented set, so a card can
  // never advertise a location the detail view omits (or vice versa).
  let presented = $derived(presentedItems(categoryResult.items));

  let cleanableItems = $derived(categoryResult.items.filter(isBulkSelectable));
  let summary = $derived(summarizeCategory(categoryResult.items, scanStore.selectedMap));
  let availability = $derived(cleanupAvailability(categoryResult.items));
  let estimateLabels = $derived(cleanupEstimateLabels(scanStore.freshness, scanStore.discovery));
  let emptyMessage = $derived(emptyCategoryMessage(summary, categoryResult.quality, categoryResult.category));

  let allSelected = $derived.by(() => {
    if (cleanableItems.length === 0) return false;
    return cleanableItems.every((i) => scanStore.selectedMap[i.id]);
  });

  function handleToggleCheckbox(checked: boolean) {
    if (cleanableItems.length === 0) return;
    scanStore.toggleCategory(categoryResult.category, checked);
  }
</script>

<div
  class="category-row group transition-ui hover:bg-foreground/[0.03] {dimmed ? 'opacity-50' : ''}"
  role="presentation"
  onmouseenter={() => onhover?.(true)}
  onmouseleave={() => onhover?.(false)}
>
  <div
    data-category-card-layout="stable"
    class="flex min-w-0 items-center gap-3"
  >
    <!-- Custom Checkbox (only for cleanable categories) -->
    {#if cleanableItems.length > 0}
      <div class="shrink-0">
        <Checkbox
          class="h-8 w-8"
          checked={allSelected}
          indeterminate={!allSelected && cleanableItems.some(item => scanStore.selectedMap[item.id])}
          disabled={!scanStore.canClean}
          onchange={handleToggleCheckbox}
          ariaLabel={`Select all ${categoryResult.display_name} items`}
        />
      </div>
    {:else}
      <div
        class="shrink-0 h-8 w-8 flex items-center justify-center text-meta text-muted-foreground"
        aria-label="No selectable items"
      >
        -
      </div>
    {/if}

    <button
      type="button"
      class="category-detail flex min-w-0 flex-1 items-center gap-3 rounded-lg text-left focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring cursor-pointer"
      aria-label={`Open ${categoryResult.display_name} category`}
      onclick={() => onSelectCategory?.(categoryResult)}
    >
    <span class="share-tile {tone ?? 'share-off'}" aria-hidden="true"><Icon size={16} strokeWidth={1.75} /></span>

    <div data-region="identity" class="min-w-0 flex-1">
      <h3 class="text-body font-semibold leading-5 text-foreground tracking-tight break-normal [overflow-wrap:normal]">
        {categoryResult.display_name}
      </h3>
      <p data-region="metadata" class="text-meta text-muted-foreground">
        {presented.length} {presented.length === 1 ? 'item' : 'items'}
        {#if availability.running > 0} · {formatBytes(availability.running)} requires idle apps{/if}
        {#if availability.review > 0} · {formatBytes(availability.review)} needs review{/if}
        {#if summary.unestimated_count > 0} · {summary.unestimated_count} tool-managed{/if}
        {#if emptyMessage} · {emptyMessage}{/if}
      </p>
    </div>

    <div
      data-region="metrics"
      class="shrink-0 text-right category-amount"
    >
      <span class="block whitespace-nowrap text-body font-semibold tabular-nums text-foreground">
        {formatBytes(availability.ready)}
      </span>
      <span class="block whitespace-nowrap text-caption text-muted-foreground">
        {estimateLabels.categoryLabel}
      </span>
    </div>

    <ChevronRight
      size={16}
      class="shrink-0 text-muted-foreground"
      aria-hidden="true"
    />
    </button>
  </div>
</div>

<style>
  .category-detail { min-height: 48px; padding: 2px 4px; scroll-margin-block: 16px 112px; }
  .category-amount { width: 96px; }
</style>
