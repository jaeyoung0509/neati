<script lang="ts">
  import { onMount } from 'svelte';
  import type { LargeFileFilter } from '../../lib/models/types';
  import LoadingActionContent from '../../lib/components/LoadingActionContent.svelte';
  import Button from '../../lib/components/Button.svelte';
  import Card from '../../lib/components/Card.svelte';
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
  import { CheckSquare, FileSearch, FolderOpen, RefreshCw, Square, Trash2, X } from '@lucide/svelte';

  interface Props {
    onBack: () => void;
  }

  let { onBack }: Props = $props();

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

  const RESULT_ROW_HEIGHT = 72;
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
    title="Large Files"
    subtitle={scanFilter === 'installers'
      ? 'Disk images and installers in your folders. Nothing is preselected, and deleting is permanent.'
      : 'Big files in your own folders. Nothing is preselected, and deleting is permanent.'}
  />

  <Card class="p-5 space-y-4">
    <div class="grid grid-cols-1 lg:grid-cols-[1fr_auto] gap-5 items-end">
      <div class="space-y-3">
        <div>
          <div class="text-meta font-medium mb-2">Folders</div>
          <div class="flex flex-wrap gap-2">
            {#each LARGE_FILE_ROOTS as root}
              <label class="inline-flex items-center gap-2 px-3 py-2 rounded-lg border border-border/70 bg-secondary/20 text-meta cursor-pointer hover:bg-secondary/40">
                <input
                  type="checkbox"
                  checked={selectedRoots.includes(root.id)}
                  onchange={() => toggleRoot(root.id)}
                  disabled={review.busy}
                  class="accent-control"
                />
                <span>{root.label}</span>
              </label>
            {/each}
          </div>
        </div>

        <div class="flex flex-wrap items-center gap-3">
          <label for="large-file-filter" class="text-meta font-medium">File type</label>
          <select
            id="large-file-filter"
            value={scanFilter}
            onchange={(event) => changeScanFilter((event.currentTarget as HTMLSelectElement).value as LargeFileFilter)}
            disabled={review.busy}
            class="h-8 rounded-lg border border-border bg-background px-2.5 text-meta"
          >
            <option value="all">All large files</option>
            <option value="installers">Installers &amp; disk images</option>
          </select>
          <label for="large-file-threshold" class="text-meta font-medium">Minimum size</label>
          <select
            id="large-file-threshold"
            bind:value={thresholdMb}
            disabled={review.busy}
            class="h-8 rounded-lg border border-border bg-background px-2.5 text-meta"
          >
            {#if scanFilter === 'installers'}
              <option value={10}>10 MB</option>
              <option value={50}>50 MB</option>
              <option value={100}>100 MB</option>
              <option value={500}>500 MB</option>
            {:else}
              <option value={100}>100 MB</option>
              <option value={500}>500 MB</option>
            {/if}
            <option value={1024}>1 GB</option>
            <option value={2048}>2 GB</option>
            <option value={5120}>5 GB</option>
          </select>
          <span class="text-meta text-muted-foreground">
            Smallest size: {scanFilter === 'installers' ? '10 MB' : '100 MB'}
          </span>
        </div>
      </div>

      <div class="flex items-center gap-2">
        {#if review.isScanning && review.activeScanId}
          <Button variant="outline" size="md" onclick={() => review.cancel()} disabled={review.isStopping} class="gap-1.5">
            <LoadingActionContent busy={review.isStopping} busyLabel="Stopping…" word="working">
              <X size={14} />
              Cancel
            </LoadingActionContent>
          </Button>
        {/if}
        <Button
          variant="primary"
          size="md"
          onclick={scanFiles}
          disabled={review.busy || selectedRoots.length === 0}
          class="gap-1.5 min-w-[120px]"
        >
          <LoadingActionContent busy={review.isScanning} busyLabel="Scanning…" word="scanning">
            <RefreshCw size={14} aria-hidden="true" />Scan Files
          </LoadingActionContent>
        </Button>
      </div>
    </div>

    {#if review.isScanning}
      <div class="pt-3 border-t border-border/60 flex flex-wrap items-center justify-between gap-2 text-meta text-muted-foreground">
        <span>Scanning {review.activeRoot || 'selected folders'}…</span>
        <span class="font-mono">{review.entriesScanned.toLocaleString()} entries · {review.matchesFound} matches</span>
      </div>
    {/if}
  </Card>

  {#if error}
    <InlineNotice variant="destructive" message={error} />
  {/if}

  {#if review.removal}
    <RemovalOutcomeCard result={review.removal} singular="item" plural="items" />
  {/if}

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

  <div class="flex flex-wrap items-center justify-between gap-3">
    <div>
      <h2 class="text-sm font-semibold">Results</h2>
      <p class="text-meta text-muted-foreground mt-0.5">
        {#if review.result}
          {review.items.length} files · {review.entriesScanned.toLocaleString()} entries inspected
          {review.result.cancelled ? ' · scan cancelled' : ''}
        {:else if review.phase === 'loading'}
          Scanning · {review.matchesFound} {review.matchesFound === 1 ? 'match' : 'matches'} so far
        {:else}
          Run a scan to inspect large files in approved personal folders.
        {/if}
      </p>
    </div>

    {#if review.items.length > 0}
      <div class="flex items-center gap-1.5">
        <Button variant="ghost" size="sm" onclick={() => review.selectAll()} disabled={review.busy}>
          <CheckSquare size={13} />
          Select all
        </Button>
        <Button variant="ghost" size="sm" onclick={() => review.deselectAll()} disabled={review.busy}>
          <Square size={13} />
          Clear
        </Button>
        <Button
          variant="primary"
          size="md"
          onclick={() => review.prepare()}
          disabled={review.busy || review.selectedIds.length === 0}
          class="gap-1.5 ml-1"
        >
          <LoadingActionContent busy={review.isPreparing} busyLabel="Reviewing…" word="working">
            <Trash2 size={14} aria-hidden="true" />Review {formatBytes(review.selectedBytes)}
          </LoadingActionContent>
        </Button>
      </div>
    {/if}
  </div>

  {#if review.items.length > 0}
    <!-- svelte-ignore a11y_no_noninteractive_tabindex (keyboard users must be able to scroll the virtualized region) -->
    <div
      class="max-h-[min(60vh,640px)] overflow-y-auto scroll-stable"
      bind:clientHeight={resultsViewportHeight}
      onscroll={(event) => (resultsScrollTop = event.currentTarget.scrollTop)}
      role="region"
      aria-label="Large file results"
      tabindex="0"
    >
      <div style={`height: ${resultWindow.offsetTop}px`}></div>
      <div class="space-y-2">
        {#each visibleItems as item (item.id)}
          <Card class="h-16 p-3.5">
            <div class="flex items-center gap-3">
              <input
                type="checkbox"
                checked={review.selectedIdSet.has(item.id)}
                onchange={() => review.toggle(item.id)}
                disabled={review.busy}
                aria-label={`Select ${item.name}`}
                class="accent-control shrink-0"
              />
              <div class="h-9 w-9 rounded-lg bg-secondary/60 border border-border/60 flex items-center justify-center shrink-0">
                <FileSearch size={16} class="text-muted-foreground" />
              </div>
              <div class="min-w-0 flex-1">
                <div class="flex flex-wrap items-center gap-2">
                  <span class="text-meta font-medium truncate">{item.name}</span>
                  <span class="px-1.5 py-0.5 rounded text-micro bg-secondary text-muted-foreground border border-border/60">
                    {largeFileKindLabel(item.kind)}
                  </span>
                </div>
                <div class="mt-1 flex flex-wrap items-center gap-x-3 gap-y-1 text-caption text-muted-foreground font-mono">
                  <span class="truncate max-w-[520px]">{item.display_parent}</span>
                  {#if item.modified_at}
                    <span>{formatTimeAgo(item.modified_at)}</span>
                  {/if}
                </div>
              </div>
              <div class="text-right shrink-0">
                <div class="text-meta font-semibold tabular-nums">{formatBytes(item.allocated_size)}</div>
                {#if item.logical_size !== item.allocated_size}
                  <div class="text-micro text-muted-foreground tabular-nums">{formatBytes(item.logical_size)} logical</div>
                {/if}
              </div>
              <Button
                variant="ghost"
                size="icon"
                disabled={!canReveal()}
                onclick={() => { revealError = null; void runReveal(() => tauriRevealLargeFile(item.id), (message) => (revealError = message)); }}
                aria-label={`Show ${item.name} in file manager`}
                title={canReveal() ? platformContextStore.revealLabel : revealUnavailableReason()}
              >
                <FolderOpen size={14} />
              </Button>
            </div>
          </Card>
        {/each}
      </div>
      <div style={`height: ${resultWindow.offsetBottom}px`}></div>
    </div>
  {:else if review.phase === 'loading'}
    <!-- No match yet is not "no files matched" until the scan finishes (#491). -->
    <LoadingState word="scanning" message={`Looking for large files in ${review.activeRoot || 'the selected folders'}…`} detail="Matches appear here as they are found." />
  {:else}
    <Card class="py-14 text-center">
      <FileSearch size={26} class="mx-auto text-muted-foreground/50" />
      <p class="mt-3 text-meta text-muted-foreground">
        {review.phase === 'error' ? 'The scan did not finish, so there are no results to show.' : review.result ? 'No files matched this size threshold.' : 'No large-file scan yet.'}
      </p>
    </Card>
  {/if}
</div>
