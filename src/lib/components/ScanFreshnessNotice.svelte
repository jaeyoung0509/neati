<script lang="ts">
  import { scanStore } from '../stores/scan.svelte';
  import Button from './Button.svelte';
  import { scanInspectionDetails } from '../utils/scanInspectionDetails';
  import { scanCompletionNotice } from '../utils/cleanupSummary';
  import StorageAccessSetup from './StorageAccessSetup.svelte';

  let { compact = false, showRetry = true }: { compact?: boolean; showRetry?: boolean } = $props();

  let fullDiskAccessGapCount = $derived(
    scanStore.lastScan?.gaps
      ?.filter((gap) => gap.kind === 'full_disk_access')
      .reduce((total, gap) => total + gap.count, 0) ?? 0
  );
  let inspectionDetails = $derived(scanStore.lastScan ? scanInspectionDetails(scanStore.lastScan) : []);
  let hasFullDiskAccessGap = $derived(fullDiskAccessGapCount > 0);

</script>

{#if scanStore.freshness !== 'fresh' || scanStore.discovery.status !== 'exhausted'}
  <div class="flex flex-wrap items-center justify-between gap-3 text-meta {compact ? 'text-muted-foreground' : 'border-b border-border pb-4'}" role="status">
    <div class="min-w-0 flex-1">
      {#if scanStore.freshness === 'refreshing'}
        Checking storage…
      {:else if scanStore.discovery.status !== 'exhausted'}
        {scanCompletionNotice(scanStore.discovery)}
      {:else if scanStore.freshness === 'partial' && scanStore.cancelledScanNotice}
        {scanStore.cancelledScanNotice}
      {:else if scanStore.freshness === 'partial' && compact}
        neati couldn’t read every location, so there may be more.
      {:else if scanStore.freshness === 'partial'}
        {#if hasFullDiskAccessGap}
          macOS kept some locations closed, so there may be more.
        {:else}
          neati couldn’t read every location, so there may be more.
        {/if}
      {:else if scanStore.freshness === 'unavailable' && compact}
        neati couldn’t read your storage.
      {:else if scanStore.freshness === 'unavailable'}
        {#if hasFullDiskAccessGap}
          macOS kept these locations closed. You can allow access below.
        {:else}
          neati couldn’t read your storage. Try scanning again.
        {/if}
      {:else if scanStore.lastScan}
        Results are out of date. Scan again.
      {:else}
        Scan to see what can go.
      {/if}
      {#if !compact && (scanStore.freshness === 'partial' || scanStore.freshness === 'unavailable') && !scanStore.isScanning && inspectionDetails.length > 0}
        <ul class="mt-2 space-y-1">
          {#each inspectionDetails as detail (detail.kind)}
            <li>{detail.label} · {detail.count}</li>
          {/each}
        </ul>
      {/if}
    </div>
    {#if hasFullDiskAccessGap && compact}<StorageAccessSetup contextual compact />{/if}
    <span class="flex shrink-0 flex-wrap items-center gap-2">
      {#if showRetry && !scanStore.canContinue && !hasFullDiskAccessGap}
        <Button size="sm" variant="outline" disabled={scanStore.isScanning || scanStore.isCleaning} onclick={() => scanStore.runScan()}>
          {scanStore.isScanning ? 'Scanning…' : 'Scan again'}
        </Button>
      {/if}
    </span>
  </div>
{/if}

{#if hasFullDiskAccessGap && !compact}
  <div class="mt-3">
    <StorageAccessSetup contextual />
  </div>
{/if}
