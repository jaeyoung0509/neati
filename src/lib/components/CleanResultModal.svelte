<script lang="ts">
  import type { CleanResult } from '../models/types';
  import { formatBytes } from '../utils/format';
  import { cleanItemAmounts, combinedCleanOutcome, diskFreeChange, wasAlreadyGone, type ProjectCleanOutcome } from '../utils/cleanResult';
  import CleanResultGroups from './CleanResultGroups.svelte';
  import ProjectCleanReceipt from './ProjectCleanReceipt.svelte';
  import Button from './Button.svelte';
  import { X } from '@lucide/svelte';
  import CrewMember from './CrewMember.svelte';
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
  let skippedItems = $derived(result.items.filter((i) => i.status === 'skipped' && !wasAlreadyGone(i)));
  let goneCount = $derived(result.items.filter(wasAlreadyGone).length);
  let failedItems = $derived(
    result.items.filter((i) => i.status !== 'skipped' && (!i.success || i.status === 'failed'))
  );
  let partialItems = $derived(
    result.items.filter((i) => i.status !== 'skipped' && i.success && i.status === 'partial')
  );
  let fullSuccessItems = $derived(
    result.items.filter((i) => i.success && i.status === 'success')
  );
  // A finished target whose note says entries stayed did what cleaning promises,
  // but the headline must not claim that everything is gone.
  let keptByPolicy = $derived(fullSuccessItems.some((i) => i.error_message));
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
    [
      [partialCount, 'partly cleaned'],
      [failedCount, 'failed'],
      [skippedCount, 'skipped'],
    ]
      .filter(([count]) => Number(count) > 0)
      .map(([count, label]) => `${count} ${label}`)
      .join(' · ')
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
  <div class="sticky top-0 z-10 flex items-center justify-between bg-[hsl(var(--overlay))] pb-3">
    <div class="flex items-center gap-3">
      <CrewMember who="dusty" size={52} class="-my-2" />
      <div>
        <h3 id={id + '-title'} class="text-title">
          {outcome === 'success'
            ? 'All tidy'
            : outcome === 'partial'
              ? 'Some items were kept'
              : 'Nothing was cleaned'}
        </h3>
        <p id={id + '-description'} class="text-meta text-muted-foreground">
          {outcome === 'success'
            ? movedOnly
              ? `Items were moved to ${platformContextStore.trashLabel}`
              : movedToTrashBytes > 0
                ? `Items were cleaned or moved to ${platformContextStore.trashLabel}`
                : keptByPolicy
                  ? 'Files that apps still need were left in place'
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
    <div>
      <div class="text-display tabular-nums">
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
      {#if targetCounts}
        <div class="mt-1 text-meta tabular-nums text-muted-foreground">
          {targetCounts}
        </div>
      {/if}
    </div>

    {#if !movedOnly && movedToTrashBytes > 0}
      <div>
        <div class="text-title tabular-nums">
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
        <p><i class="status-mark mr-2 mb-0.5 text-destructive" aria-hidden="true"></i>{failedCount} {failedCount === 1 ? 'item' : 'items'} failed</p>
        <CleanResultGroups items={failedItems} fallback="Could not be cleaned" />
      </div>
    {/if}

    <!-- Skipped Items: not removed, and nothing failed -->
    {#if skippedItems.length > 0}
      <div class="space-y-1.5">
        <p><i class="status-mark mr-2 mb-0.5 text-muted-foreground" aria-hidden="true"></i>{skippedCount} {skippedCount === 1 ? 'item' : 'items'} skipped</p>
        <CleanResultGroups items={skippedItems} fallback="Nothing was removed here" />
      </div>
    {/if}

    <!-- Partial Items -->
    {#if partialItems.length > 0}
      <div class="space-y-1.5">
        <p><i class="status-mark mr-2 mb-0.5 text-[hsl(var(--warning-fill))]" aria-hidden="true"></i>{partialCount} {partialCount === 1 ? 'item needs' : 'items need'} attention</p>
        <CleanResultGroups items={partialItems} fallback="Some files were locked or in use" />
      </div>
    {/if}

    {#if goneCount > 0}
      <p class="text-meta text-muted-foreground">{goneCount} {goneCount === 1 ? 'item was' : 'items were'} already gone.</p>
    {/if}

    <!-- Fully Cleaned Items -->
    {#if fullSuccessItems.length > 0}
      <!-- What was kept needs attention; the finished list folds away beside it. -->
      <details class="space-y-1.5" open={outcome === 'success'}>
        <summary class="w-fit cursor-pointer rounded-sm text-meta text-muted-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring">Done ({fullSuccessItems.length})</summary>
        <div class="rows mt-1.5 border-y border-border">
          {#each fullSuccessItems as item}
            <div class="py-2 text-meta">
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
