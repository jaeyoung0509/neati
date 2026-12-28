<script lang="ts">
  import type { ScanDiscovery, ScanResult } from '../models/types';
  import { retainedByteGroups, summarizeCategory } from '../utils/cleanup';
  import { scanInspectionDetails } from '../utils/scanInspectionDetails';
  import { formatBytes } from '../utils/format';

  let { scan, discovery }: { scan: ScanResult; discovery: ScanDiscovery } = $props();
  let items = $derived(scan.categories.flatMap(category => category.items));
  let retained = $derived(retainedByteGroups(items));
  let summary = $derived(summarizeCategory(items));
  let inspectionDetails = $derived(scanInspectionDetails(scan));
</script>

<details class="text-meta text-muted-foreground" data-storage-scan-details>
  <summary class="w-fit cursor-pointer rounded-sm py-1 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring">Scan details</summary>
  <div class="mt-2 space-y-3 surface p-3">
    {#if discovery.status === 'stopped'}<p>{discovery.reason}</p>{/if}
    <p>Only what this scan measured can be cleaned. Anything it could not read is left out of the totals.</p>
    {#if (scan.ambiguous_overlap_bytes ?? 0) > 0}
      <p>Up to {formatBytes(scan.ambiguous_overlap_bytes ?? 0)} may be counted twice, because some locations overlap.</p>
    {/if}
    {#if summary.unestimated_count > 0}
      <p>{summary.unestimated_count} tool-managed {summary.unestimated_count === 1 ? 'cleanup has' : 'cleanups have'} no size, because the tool decides what is unused.</p>
    {/if}
    {#if retained.length > 0}
      <div>
        <h3 class="text-foreground">What stays, and why</h3>
        <dl class="mt-2 space-y-1" aria-label="Retained bytes by reason">
          {#each retained as group (group.kind)}
            <div class="flex flex-wrap justify-between gap-x-3"><dt>{group.label}</dt><dd class="tabular-nums text-foreground">{formatBytes(group.bytes)}</dd></div>
          {/each}
        </dl>
      </div>
    {/if}
    {#if inspectionDetails.length > 0}
      <div>
        <h3 class="text-foreground">What neati couldn’t check</h3>
        <ul class="mt-2 space-y-1">
          {#each inspectionDetails as detail (detail.kind)}
            <li>{detail.label} · {detail.count}</li>
          {/each}
        </ul>
      </div>
    {/if}
  </div>
</details>
