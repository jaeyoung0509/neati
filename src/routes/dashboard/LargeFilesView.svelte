<script lang="ts">
  import Select from '../../lib/components/Select.svelte';
  import { onMount } from 'svelte';
  import type { LargeFileFilter } from '../../lib/models/types';
  import LoadingActionContent from '../../lib/components/LoadingActionContent.svelte';
  import Button from '../../lib/components/Button.svelte';
  import EmptyState from '../../lib/components/EmptyState.svelte';
  import FloatBar from '../../lib/components/FloatBar.svelte';
  import PageHeader from '../../lib/components/PageHeader.svelte';
  import InlineNotice from '../../lib/components/InlineNotice.svelte';
  import RemovalOutcomeCard from '../../lib/components/RemovalOutcomeCard.svelte';
  import LoadingState from '../../lib/components/LoadingState.svelte';
  import PlanScopeList from '../../lib/components/PlanScopeList.svelte';
  import RemovalPlanCard from '../../lib/components/RemovalPlanCard.svelte';
  import { formatBytes, formatTimeAgo } from '../../lib/utils/format';
  import { countLabel, planSizeLabel } from '../../lib/utils/removalPlan';
  import { getVirtualWindow } from '../../lib/utils/virtualList';
  import {
    LARGE_FILE_DEFAULT_THRESHOLD_BYTES,
    INSTALLER_FILE_MIN_BYTES,
    LARGE_FILE_ROOTS,
    clampLargeFileThreshold,
    largeFileKindLabel,
  } from '../../lib/utils/storageManagement';
  import { LargeFilesStore } from '../../lib/stores/largeFiles.svelte';
  import { tauriRevealLargeFile } from '../../lib/utils/tauri';
  import { platformContextStore } from '../../lib/stores/platformContext.svelte';
  import { canReveal, revealUnavailableReason, runReveal } from '../../lib/utils/reveal';
  import { FolderOpen, X } from '@lucide/svelte';

  onMount(() => {
    void platformContextStore.load();
  });

  const MIB = 1024 * 1024;

  const review = new LargeFilesStore();
  let selectedRoots = $state<string[]>(LARGE_FILE_ROOTS.map((root) => root.id));
  let scanFilter = $state<LargeFileFilter>('all');
  let thresholdMb = $state(LARGE_FILE_DEFAULT_THRESHOLD_BYTES / MIB);
  let thresholdBytes = $derived(clampLargeFileThreshold(thresholdMb * MIB, scanFilter));
  let revealError = $state<string | null>(null);
  let error = $derived(review.error ?? revealError);

  const RESULT_ROW_HEIGHT = 52;
  let resultsScrollTop = $state(0);
  let resultsViewportHeight = $state(480);
  let resultWindow = $derived(
    getVirtualWindow(review.items.length, RESULT_ROW_HEIGHT, resultsScrollTop, resultsViewportHeight)
  );
  let visibleItems = $derived(review.items.slice(resultWindow.start, resultWindow.end));
  let plannedRows = $derived(review.plannedItems.map((item) => ({
    id: item.id,
    path: `${item.name} · ${item.display_parent}`,
    size: formatBytes(item.allocated_size),
  })));

  let totalBytes = $derived(review.items.reduce((sum, item) => sum + item.allocated_size, 0));
  let noun = $derived(scanFilter === 'installers' ? 'installers' : 'large files');
  let title = $derived(review.items.length > 0 ? `${formatBytes(totalBytes)} in ${review.items.length.toLocaleString()} ${noun}` : 'Large files');

  function toggleRoot(root: string) {
    selectedRoots = selectedRoots.includes(root)
      ? selectedRoots.filter((candidate) => candidate !== root)
      : [...selectedRoots, root];
  }

  function changeScanFilter(value: LargeFileFilter) {
    scanFilter = value;
    thresholdMb = value === 'installers'
      ? INSTALLER_FILE_MIN_BYTES / MIB
      : LARGE_FILE_DEFAULT_THRESHOLD_BYTES / MIB;
    revealError = null;
    resultsScrollTop = 0;
    review.clear();
  }

  function scanFiles() {
    revealError = null;
    resultsScrollTop = 0;
    void review.scan({ roots: selectedRoots, min_size_bytes: thresholdBytes, filter: scanFilter });
  }
</script>

<div class="space-y-5">
  <PageHeader
    {title}
    subtitle={scanFilter === 'installers'
      ? 'Disk images and installers in your folders. Nothing is preselected, and deleting is permanent.'
      : 'Big files in your own folders. Nothing is preselected, and deleting is permanent.'}
    working={review.isScanning}
  />

  <div class="flex flex-wrap items-center gap-x-1.5 gap-y-2.5">
    <div class="flex flex-wrap gap-1.5" role="group" aria-label="Folders to look in">
      {#each LARGE_FILE_ROOTS as root}
        {@const on = selectedRoots.includes(root.id)}
        <Button variant={on ? 'secondary' : 'ghost'} size="sm" motion="paint" aria-pressed={on} class={on ? '' : 'text-muted-foreground'} disabled={review.busy} onclick={() => toggleRoot(root.id)}>{root.label}</Button>
      {/each}
    </div>
    <div class="ml-auto flex items-center gap-1.5">
      <Select
        id="large-file-filter"
        ariaLabel="File type"
        value={scanFilter}
        onchange={changeScanFilter}
        disabled={review.busy}
        options={[
          { value: 'all', label: 'All files' },
          { value: 'installers', label: 'Installers & disk images' },
        ] satisfies { value: LargeFileFilter; label: string }[]}
      />
      <Select
        id="large-file-threshold"
        ariaLabel="Minimum size"
        bind:value={thresholdMb}
        disabled={review.busy}
        options={(scanFilter === 'installers' ? [10, 50, 100, 500, 1024, 2048, 5120] : [100, 500, 1024, 2048, 5120])
          .map((mb) => ({ value: mb, label: `Over ${mb < 1024 ? `${mb} MB` : `${mb / 1024} GB`}` }))}
      />
      {#if review.isScanning && review.activeScanId}
        <Button variant="secondary" size="sm" onclick={() => review.cancel()} disabled={review.isStopping} class="min-w-20">
          <LoadingActionContent busy={review.isStopping} busyLabel="Stopping…" word="working"><X size={14} strokeWidth={1.6} aria-hidden="true" />Stop</LoadingActionContent>
        </Button>
      {:else}
        <Button size="sm" onclick={scanFiles} disabled={review.busy || selectedRoots.length === 0} class="min-w-20">{review.result ? 'Scan again' : 'Scan'}</Button>
      {/if}
    </div>
  </div>

  {#if error}<InlineNotice variant="destructive" message={error} />{/if}
  {#if review.removal}<RemovalOutcomeCard result={review.removal} singular="item" plural="items" />{/if}
  {#if review.result?.truncated}
    <InlineNotice variant="warning" title="More than 10,000 files matched" message="Results show the 10,000 largest files." />
  {/if}

  {#if review.plan}
    <RemovalPlanCard
      plan={review.plan}
      title="Permanent deletion review ready"
      summary={`These files cannot be restored from Trash. ${countLabel(review.plan.item_count, 'selected item')} · ${planSizeLabel(review.plan)} allocated`}
      confirmLabel="Permanently delete files"
      note="neati revalidates file identity and scope before each permanent deletion."
      showExpiryTime
      expiredMessage="Plan expired. Inventory is valid for 15 min — scan again to refresh."
      expiryActionId="large-files-expiry-action"
      expiryActionLabel="Scan again"
      onExpiryAction={() => { review.dismissPlan(); scanFiles(); }}
      onDismiss={() => review.dismissPlan()}
      expiredTitle="Plan expired — prepare again"
      executing={review.isExecuting}
      onConfirm={() => review.execute()}
      onCancel={() => review.dismissPlan()}
    >
      <PlanScopeList rows={plannedRows} label="Files this deletes" />
    </RemovalPlanCard>
  {/if}

  {#if review.items.length > 0}
    <section>
      <div class="flex items-center justify-between gap-3 pb-1.5 text-meta text-muted-foreground">
        <span class="tabular-nums">
          {review.isScanning ? `Still looking · ${review.matchesFound.toLocaleString()} so far` : `${review.entriesScanned.toLocaleString()} files and folders looked at`}{review.result?.cancelled ? ' · scan stopped early' : ''}
        </span>
        <span class="-mr-2 flex">
          <Button variant="ghost" size="xs" class="text-muted-foreground" onclick={() => review.selectAll()} disabled={review.busy}>Select all</Button>
          <Button variant="ghost" size="xs" class="text-muted-foreground" onclick={() => review.deselectAll()} disabled={review.busy || review.selectedIds.length === 0}>Clear</Button>
        </span>
      </div>
      <!-- svelte-ignore a11y_no_noninteractive_tabindex (keyboard users must be able to scroll the virtualized region) -->
      <div
        class="max-h-[min(60vh,640px)] overflow-y-auto border-y border-border scroll-stable focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
        bind:clientHeight={resultsViewportHeight}
        onscroll={(event) => (resultsScrollTop = event.currentTarget.scrollTop)}
        role="region"
        aria-label="Large file results"
        tabindex="0"
      >
        <div style={`height: ${resultWindow.offsetTop}px`}></div>
        <ul class="rows">
          {#each visibleItems as item (item.id)}
            <li class="row h-[52px]">
              <input
                type="checkbox"
                checked={review.selectedIdSet.has(item.id)}
                onchange={() => review.toggle(item.id)}
                disabled={review.busy}
                aria-label={`Select ${item.name}`}
                class="accent-control"
              />
              <div class="min-w-0 flex-1">
                <p class="truncate">{item.name}</p>
                <p class="truncate text-meta text-muted-foreground" title={item.display_parent}>{largeFileKindLabel(item.kind)} · {item.display_parent}{item.modified_at ? ` · ${formatTimeAgo(item.modified_at)}` : ''}</p>
              </div>
              <span class="shrink-0 text-right tabular-nums" title={item.logical_size !== item.allocated_size ? `${formatBytes(item.logical_size)} logical` : undefined}>{formatBytes(item.allocated_size)}</span>
              <span class="row-tools mr-0">
                <Button
                  variant="ghost"
                  size="icon"
                  disabled={!canReveal()}
                  onclick={() => { revealError = null; void runReveal(() => tauriRevealLargeFile(item.id), (message) => (revealError = message)); }}
                  aria-label={`Show ${item.name} in file manager`}
                  title={canReveal() ? platformContextStore.revealLabel : revealUnavailableReason()}
                >
                  <FolderOpen size={15} strokeWidth={1.6} aria-hidden="true" />
                </Button>
              </span>
            </li>
          {/each}
        </ul>
        <div style={`height: ${resultWindow.offsetBottom}px`}></div>
      </div>
    </section>
  {:else if review.phase === 'loading'}
    <!-- No match yet is not "no files matched" until the scan finishes (#491). -->
    <LoadingState
      word="scanning"
      message={`Looking for ${noun} in ${review.activeRoot || 'the selected folders'}…`}
      detail={`${review.entriesScanned.toLocaleString()} looked at. Matches appear here as they are found.`}
    />
  {:else}
    <EmptyState
      title={review.phase === 'error' ? 'The scan did not finish' : review.result ? `No ${noun} over ${formatBytes(thresholdBytes)}` : 'Nothing scanned yet'}
      description={review.phase === 'error' ? 'There are no results to show.' : review.result ? 'Try a smaller size or another folder.' : 'neati looks only in the folders you pick, and only when you ask.'}
    />
  {/if}

  {#if review.selectedIds.length > 0 && !review.plan}
    <FloatBar label="Selected files">
      <p class="min-w-0 flex-1 tabular-nums">{formatBytes(review.selectedBytes)} selected<span class="block text-meta text-muted-foreground">{countLabel(review.selectedIds.length, 'file')} · Deleted permanently</span></p>
      <Button size="lg" onclick={() => review.prepare()} disabled={review.busy}>
        <LoadingActionContent busy={review.isPreparing} busyLabel="Reviewing…" word="working">Review</LoadingActionContent>
      </Button>
    </FloatBar>
  {/if}
</div>
