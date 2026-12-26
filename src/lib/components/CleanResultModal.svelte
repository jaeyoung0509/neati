<script lang="ts">
  import type { CleanResult } from '../models/types';
  import { formatBytes } from '../utils/format';
  import { cleanItemAmounts, combinedCleanOutcome, diskFreeChange, type ProjectCleanOutcome } from '../utils/cleanResult';
  import ProjectCleanReceipt from './ProjectCleanReceipt.svelte';
  import Button from './Button.svelte';
  import { CheckCircle2, AlertTriangle, X, AlertCircle, CircleMinus } from '@lucide/svelte';
  import Dialog from './Dialog.svelte';
  import { platformContextStore } from '../stores/platformContext.svelte';

  interface Props {
    result: CleanResult;
    /** Project build output removed by the same Clean (#547). */
    projects?: ProjectCleanOutcome | null;
    onClose: () => void;
    returnFocusTarget?: HTMLElement | null;
    returnFocusTargetId?: string;
  }

  let { result, projects = null, onClose, returnFocusTarget, returnFocusTargetId }: Props = $props();
  const id = $props.id();

  let outcome = $derived(combinedCleanOutcome(result, projects));
  let projectBytes = $derived(projects?.removal?.removed_allocated_size ?? 0);
  let freeChange = $derived(diskFreeChange(result));
  // A skipped target was not removed and did not fail, so it belongs to
  // neither the failure list nor the cleaned list.
  let skippedItems = $derived(result.items.filter((i) => i.status === 'skipped'));
  let failedItems = $derived(
    result.items.filter((i) => i.status !== 'skipped' && (!i.success || i.status === 'failed'))
  );
  let partialItems = $derived(
    result.items.filter((i) => i.status !== 'skipped' && i.success && i.status === 'partial')
  );
  let fullSuccessItems = $derived(
    result.items.filter((i) => i.success && i.status === 'success')
  );
  // The backend counts every target it could not fully clean, so the summary
  // reports its verdict instead of re-deriving one from the item list.
  let partialCount = $derived(result.partial_count ?? partialItems.length);
  let failedCount = $derived(result.failed_count ?? failedItems.length);
  let skippedCount = $derived(result.skipped_count ?? skippedItems.length);
  let movedToTrashBytes = $derived(
    result.total_moved_to_trash_bytes ??
      result.items.reduce((total, item) => total + (item.moved_to_trash_bytes ?? 0), 0)
  );
  let removedBytes = $derived(result.total_reclaimed_bytes + projectBytes);
  let movedOnly = $derived(movedToTrashBytes > 0 && removedBytes === 0);
  // One string, so the summary line reads as a single sentence rather than
  // three fragments stitched by conditional markup.
  let targetCounts = $derived(
    `${partialCount} partly cleaned · ${failedCount} failed · ${skippedCount} skipped`
  );

  function explicitReturnTarget(): HTMLElement | null {
    return (returnFocusTargetId ? document.getElementById(returnFocusTargetId) : returnFocusTarget) ?? null;
  }

  function handleKeydown(event: KeyboardEvent) {
    if (event.key === 'Escape') {
      event.preventDefault();
      event.stopPropagation();
      onClose();
      return;
    }
  }

  function handleBackdropClick(event: MouseEvent) {
    const dialog = event.currentTarget;
    if (dialog instanceof HTMLDialogElement && event.target === dialog) {
      const rect = dialog.getBoundingClientRect();
      const isInDialog =
        rect.top <= event.clientY &&
        event.clientY <= rect.top + rect.height &&
        rect.left <= event.clientX &&
        event.clientX <= rect.left + rect.width;
      if (!isInDialog) {
        onClose();
      }
    }
  }
</script>

<Dialog
  onCancel={onClose}
  returnFocusTarget={explicitReturnTarget}
  size="md"
  id={id + '-dialog'}
  aria-labelledby={id + '-title'}
  aria-describedby={id + '-description'}
  onclick={handleBackdropClick}
  onkeydown={handleKeydown}
>
  <div class="sticky top-0 z-10 bg-card flex items-center justify-between pb-3 border-b border-border">
    <div class="flex items-center gap-2">
      <div
        class={`h-8 w-8 rounded-full flex items-center justify-center ${
          outcome === 'success'
            ? 'bg-success/20 text-success'
            : outcome === 'partial'
              ? 'bg-warning/20 text-warning'
              : 'bg-destructive/20 text-destructive'
        }`}
      >
        {#if outcome === 'success'}
          <CheckCircle2 size={18} />
        {:else if outcome === 'partial'}
          <AlertTriangle size={18} />
        {:else}
          <AlertCircle size={18} />
        {/if}
      </div>
      <div>
        <h3 id={id + '-title'} class="text-title font-semibold tracking-tight text-foreground">
          {outcome === 'success'
            ? 'Cleanup complete'
            : outcome === 'partial'
              ? 'Some items were kept'
              : 'Cleanup failed'}
        </h3>
        <p id={id + '-description'} class="text-meta text-muted-foreground">
          {outcome === 'success'
            ? movedOnly
              ? `Items were moved to ${platformContextStore.trashLabel}`
              : movedToTrashBytes > 0
                ? `Items were cleaned or moved to ${platformContextStore.trashLabel}`
                : 'Everything you selected was permanently removed'
            : outcome === 'partial'
              ? movedToTrashBytes > 0
                ? `Some items were cleaned or moved to ${platformContextStore.trashLabel}; review the remaining items`
                : 'Review the items that were kept or could not be cleaned'
              : 'Review the errors below before trying again'}
        </p>
      </div>
    </div>
    <Button variant="ghost" size="icon" onclick={onClose} aria-label="Close cleanup result" title="Close">
      <X size={16} />
    </Button>
  </div>

  <div class="py-4 space-y-4">
    <div class="rounded-xl bg-secondary p-3 text-center">
      <div class="text-metric font-semibold tabular-nums text-foreground">
        {formatBytes(movedOnly ? movedToTrashBytes : removedBytes)}
      </div>
      <div class="mt-0.5 text-meta text-muted-foreground">
        {movedOnly ? `Moved to ${platformContextStore.trashLabel}` : projects ? `Permanently removed · Caches ${formatBytes(result.total_reclaimed_bytes)} · Projects ${formatBytes(projectBytes)}` : 'Permanently removed'}
      </div>
      {#if freeChange !== null}
        <p class="mt-2 text-meta text-muted-foreground">Disk free space change: {freeChange > 0 ? '+' : freeChange < 0 ? '−' : ''}{formatBytes(Math.abs(freeChange))}. Other activity can affect this reading.</p>
      {/if}
      {#if movedOnly}
        <div class="mt-1 text-meta text-muted-foreground">
          Disk space is reclaimed after {platformContextStore.trashLabel} is emptied.
        </div>
      {/if}
      {#if partialCount > 0 || failedCount > 0 || skippedCount > 0}
        <div class="mt-1 text-meta tabular-nums text-muted-foreground">
          {targetCounts}
        </div>
      {/if}
    </div>

    {#if !movedOnly && movedToTrashBytes > 0}
      <div class="rounded-xl bg-secondary p-3 text-center">
        <div class="text-title font-semibold tabular-nums text-foreground">
          {formatBytes(movedToTrashBytes)}
        </div>
        <div class="mt-0.5 text-meta text-muted-foreground">
          Moved to {platformContextStore.trashLabel}; disk space is freed when it is emptied
        </div>
      </div>
    {/if}

    {#if projects}
      <ProjectCleanReceipt outcome={projects} />
    {/if}

    <!-- Failed Items -->
    {#if failedItems.length > 0}
      <div class="space-y-1.5">
        <div class="flex items-center gap-1.5 text-meta font-medium text-destructive">
          <AlertCircle size={14} />
          <span>{failedCount} {failedCount === 1 ? 'item' : 'items'} failed</span>
        </div>
        <div class="divide-y divide-destructive/15 rounded-xl border status-panel-destructive">
          {#each failedItems as item}
            <div class="p-2.5 text-meta">
              <div class="font-medium text-foreground">{item.name}</div>
              <div class="mt-0.5 text-meta text-muted-foreground">
                {item.error_message || 'Could not clean item'}
              </div>
            </div>
          {/each}
        </div>
      </div>
    {/if}

    <!-- Skipped Items: not removed, and nothing failed -->
    {#if skippedItems.length > 0}
      <div class="space-y-1.5">
        <div class="flex items-center gap-1.5 text-meta font-medium text-muted-foreground">
          <CircleMinus size={14} />
          <span>{skippedCount} {skippedCount === 1 ? 'item' : 'items'} skipped</span>
        </div>
        <div class="divide-y divide-border rounded-xl border border-border bg-secondary">
          {#each skippedItems as item}
            <div class="p-2.5 text-meta">
              <div class="font-medium text-foreground">{item.name}</div>
              <div class="mt-0.5 text-meta text-muted-foreground">
                {item.error_message || 'Nothing was removed for this target'}
              </div>
            </div>
          {/each}
        </div>
      </div>
    {/if}

    <!-- Partial Items -->
    {#if partialItems.length > 0}
      <div class="space-y-1.5">
        <div class="flex items-center gap-1.5 text-meta font-medium text-warning">
          <AlertTriangle size={14} />
          <span>{partialCount} {partialCount === 1 ? 'item needs' : 'items need'} attention</span>
        </div>
        <div class="divide-y divide-warning/15 rounded-xl border status-panel-warning">
          {#each partialItems as item}
            <div class="p-2.5 text-meta">
              <div class="flex items-center justify-between gap-2">
                <span class="font-medium text-foreground">{item.name}</span>
                <span class="shrink-0 text-right tabular-nums text-meta text-warning">{#if cleanItemAmounts(item).removed > 0}<span class="block">{formatBytes(cleanItemAmounts(item).removed)} removed</span>{/if}
                  {#if cleanItemAmounts(item).moved > 0}<span class="block">{formatBytes(cleanItemAmounts(item).moved)} moved</span>{/if}
                  {#if cleanItemAmounts(item).removed === 0 && cleanItemAmounts(item).moved === 0}No measured removal{/if}</span>
              </div>
              <div class="mt-0.5 text-meta text-warning">
                {item.error_message || 'Some files were locked or in use'}
              </div>
            </div>
          {/each}
        </div>
      </div>
    {/if}

    <!-- Fully Cleaned Items -->
    {#if fullSuccessItems.length > 0}
      <!-- What was kept needs attention; the finished list folds away beside it. -->
      <details class="space-y-1.5" open={outcome === 'success'}>
        <summary class="w-fit cursor-pointer rounded-sm text-meta font-medium text-muted-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring">Completed items ({fullSuccessItems.length})</summary>
        <div class="mt-1.5 divide-y divide-border rounded-xl border border-border">
          {#each fullSuccessItems as item}
            <div class="px-2.5 py-2 text-meta">
              <div class="flex items-center justify-between gap-2">
                <span class="min-w-0 break-words text-foreground">{item.name}</span>
                <span class="shrink-0 text-right tabular-nums text-muted-foreground">
                  {#if cleanItemAmounts(item).removed > 0}<span class="block">{formatBytes(cleanItemAmounts(item).removed)} removed</span>{/if}
                  {#if cleanItemAmounts(item).moved > 0}<span class="block">{formatBytes(cleanItemAmounts(item).moved)} moved</span>{/if}
                  {#if cleanItemAmounts(item).removed === 0 && cleanItemAmounts(item).moved === 0}No measured removal{/if}
                </span>
              </div>
              {#if item.error_message}
                <!-- A run that verified the target was already in the state the
                     action promises carries its note here rather than nowhere. -->
                <div class="mt-0.5 text-meta text-muted-foreground">{item.error_message}</div>
              {/if}
            </div>
          {/each}
        </div>
      </details>
    {/if}
  </div>

  <div class="pt-2 flex justify-end">
    <Button id={id + '-done-button'} variant="primary" size="md" onclick={onClose} class="w-full">
      Done
    </Button>
  </div>
</Dialog>
