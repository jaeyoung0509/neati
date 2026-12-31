<script lang="ts">
  import InlineNotice from '../../lib/components/InlineNotice.svelte';
  import { diskGrowthStore } from '../../lib/stores/diskGrowth.svelte';
  import { freeSpaceLine, growthSpan } from '../../lib/utils/diskGrowth';
  import { describeError } from '../../lib/utils/errors';
  import { onMount } from 'svelte';
  import type { CategoryResult, DiskVolume } from '../../lib/models/types';
  import { scanStore } from '../../lib/stores/scan.svelte';
  import { platformContextStore } from '../../lib/stores/platformContext.svelte';
  import { canReveal, revealUnavailableReason, runReveal } from '../../lib/utils/reveal';
  import {
    tauriGetDiskVolumes,
    tauriOpenStorageSettings,
    tauriShowInFileManager,
  } from '../../lib/utils/tauri';
  import { formatBytes } from '../../lib/utils/format';
  import { observedByteRange } from '../../lib/utils/cleanup';
  import LoadingActionContent from '../../lib/components/LoadingActionContent.svelte';
  import Button from '../../lib/components/Button.svelte';
  import LoadingState from '../../lib/components/LoadingState.svelte';
  import TickGauge from '../../lib/components/TickGauge.svelte';
  import ToolLogo from '../../lib/components/ToolLogo.svelte';
  import PageHeader from '../../lib/components/PageHeader.svelte';
  import { ChevronRight, FolderOpen, RotateCw } from '@lucide/svelte';

  interface Props {
    onReviewCategory: (category: CategoryResult) => void;
    /** Opens the map of what fills the disk. */
    onOpenMap: () => void;
  }

  let { onReviewCategory, onOpenMap }: Props = $props();
  let volumes = $state<DiskVolume[]>([]);
  let isLoading = $state(false);
  let error = $state<string | null>(null);
  let openError = $state<string | null>(null);

  let primary = $derived(volumes.find((volume) => volume.is_primary) ?? volumes[0]);
  let growth = $derived(diskGrowthStore.growth);
  $effect(() => {
    void diskGrowthStore.load(scanStore.lastScan?.scan_id ?? null);
  });
  let scanObservedRange = $derived(
    observedByteRange(
      scanStore.lastScan?.total_bytes ?? 0,
      scanStore.lastScan?.ambiguous_overlap_bytes ?? 0
    )
  );
  let opportunities = $derived.by(() =>
    (scanStore.lastScan?.categories ?? [])
      .filter((category) => category.total_bytes > 0)
      .toSorted((left, right) => right.total_bytes - left.total_bytes)
  );

  // Detected bytes the scan reports but will not remove, summed over the
  // eligibility states. Stated next to the detected total so the figure never
  // stands without saying how much of it is not cleanable.
  let notCleanableBytes = $derived.by(() =>
    (scanStore.lastScan?.eligibility?.buckets ?? []).reduce(
      (sum, bucket) => sum + Math.max(0, bucket.observed_bytes - bucket.cleanable_bytes),
      0
    )
  );

  async function refresh() {
    if (isLoading) return;
    isLoading = true;
    error = null;
    try {
      volumes = await tauriGetDiskVolumes();
      // The storage scan takes much longer than reading volumes; start it
      // without holding Refresh, and show its own progress below (#491).
      if (!scanStore.lastScan && !scanStore.isScanning) void scanStore.runScan();
    } catch (cause) {
      error = describeError(cause, 'Could not inspect disks');
    } finally {
      isLoading = false;
    }
  }

  async function openStorageSettings() {
    openError = null;
    try {
      await tauriOpenStorageSettings();
    } catch (cause) {
      openError = describeError(cause, 'Storage settings could not be opened.');
    }
  }

  onMount(() => {
    void platformContextStore.load();
    void refresh();
  });

  function categoryAmount(category: CategoryResult): string {
    const overlap = category.ambiguous_overlap_bytes ?? 0;
    return overlap > 0
      ? `${formatBytes(observedByteRange(category.total_bytes, overlap).lower)} – ${formatBytes(category.total_bytes)}`
      : formatBytes(category.total_bytes);
  }
</script>

<div class="space-y-6">
  <PageHeader
    title={primary ? `${formatBytes(primary.available_bytes)} free` : 'Disks'}
    subtitle={primary ? `Of ${formatBytes(primary.total_bytes)} on ${primary.name || 'this Mac'}.` : 'Every disk this Mac can write to.'}
    working={isLoading}
  >
    {#snippet actions()}
      <Button variant="ghost" size="sm" onclick={onOpenMap}>What fills it</Button>
      <Button variant="ghost" size="sm" onclick={openStorageSettings}>Storage settings</Button>
      <Button variant="ghost" size="sm" disabled={isLoading} onclick={refresh}>
        <LoadingActionContent busy={isLoading} busyLabel="Reading…">
          <RotateCw size={14} strokeWidth={1.6} aria-hidden="true" />Refresh
        </LoadingActionContent>
      </Button>
    {/snippet}
  </PageHeader>

  {#if error}
    <InlineNotice variant="destructive" message={error} />
  {:else if isLoading && volumes.length === 0}
    <LoadingState message="Reading disks…" word="scanning" />
  {/if}
  {#if openError}<InlineNotice variant="destructive" title="Couldn’t open it" message={openError} onDismiss={() => (openError = null)} />{/if}

  {#if volumes.length > 0}
    <ul class="rows border-y border-border" aria-label="Disks">
      {#each volumes as volume (volume.mount_point)}
        <li class="row py-3.5">
          <div class="min-w-0 flex-1">
            <div class="flex items-baseline justify-between gap-4">
              <p class="min-w-0 truncate" title={volume.mount_point}>{volume.name || volume.mount_point}<span class="text-meta text-muted-foreground">{' '}· {volume.is_removable ? 'External' : 'Internal'} {volume.disk_type} · {volume.file_system}</span></p>
              <p class="shrink-0 tabular-nums">{formatBytes(volume.available_bytes)} free<span class="text-muted-foreground">{' '}of {formatBytes(volume.total_bytes)}</span></p>
            </div>
            <TickGauge value={volume.percent_used ?? null} height={14} class="mt-2.5" />
          </div>
          <span class="row-tools">
            <Button
              variant="ghost"
              size="icon"
              disabled={!canReveal()}
              aria-label={`Show ${volume.name || volume.mount_point} in file manager`}
              title={canReveal() ? platformContextStore.revealLabel : revealUnavailableReason()}
              onclick={() => void runReveal(() => tauriShowInFileManager(volume.mount_point), (message) => (openError = message))}
            >
              <FolderOpen size={15} strokeWidth={1.6} aria-hidden="true" />
            </Button>
          </span>
        </li>
      {/each}
    </ul>
  {/if}

  {#if growth && growth.grown.length > 0}
    <section aria-labelledby="growth-title">
      <header class="border-b border-border pb-2.5">
        <h2 id="growth-title" class="text-title">What grew {growthSpan(growth.days)}</h2>
        <p class="text-meta text-muted-foreground">{freeSpaceLine(growth)}</p>
      </header>
      <ul class="rows">
        {#each growth.grown as place (place.signature_id)}
          <li class="row">
            <ToolLogo names={[place.name]} size={20} />
            <div class="min-w-0 flex-1">
              <p class="truncate">{place.name}</p>
              <p class="text-meta text-pretty text-muted-foreground">{place.description}</p>
            </div>
            <p class="shrink-0 text-right tabular-nums">+{formatBytes(place.grown_by)}<span class="block text-meta text-muted-foreground">{formatBytes(place.bytes)}</span></p>
          </li>
        {/each}
      </ul>
    </section>
  {/if}

  <section>
    <div class="flex items-baseline justify-between gap-4 pb-2">
      <h2 class="text-body">What neati can see</h2>
      <p class="text-meta tabular-nums text-muted-foreground">
        {!scanStore.lastScan && scanStore.isScanning ? 'Scanning…' : scanObservedRange.isAmbiguous ? `${formatBytes(scanObservedRange.lower)} – ${formatBytes(scanObservedRange.upper)} observed` : `${formatBytes(scanObservedRange.upper)} detected`}
        {#if notCleanableBytes > 0}<span title="Discovered bytes neati will not remove with the current settings"> · {scanObservedRange.isAmbiguous ? 'up to ' : ''}{formatBytes(notCleanableBytes)} not cleanable</span>{/if}
      </p>
    </div>
    {#if opportunities.length > 0}
      <ul class="rows border-y border-border">
        {#each opportunities as category (category.category)}
          <li>
            <button type="button" onclick={() => onReviewCategory(category)} class="row group w-full rounded-md text-left focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring">
              <span class="min-w-0 flex-1">
                <span class="block">{category.display_name}</span>
                <span class="block text-meta text-muted-foreground">{formatBytes(category.safe_bytes)} safe · {formatBytes(category.rebuild_bytes)} rebuilt when needed</span>
              </span>
              <span class="shrink-0 tabular-nums">{categoryAmount(category)}</span>
              <ChevronRight size={15} strokeWidth={1.6} aria-hidden="true" class="shrink-0 text-muted-foreground transition-transform duration-fast group-hover:translate-x-0.5" />
            </button>
          </li>
        {/each}
      </ul>
    {:else if scanStore.isScanning}
      <LoadingState message="Scanning storage…" word="scanning" />
    {:else}
      <p class="border-y border-border py-8 text-center text-meta text-muted-foreground">Scan caches to see what fills this disk.</p>
    {/if}
  </section>
</div>
