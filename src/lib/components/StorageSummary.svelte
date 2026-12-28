<script lang="ts">
  import LoadingActionContent from './LoadingActionContent.svelte';
  import Badge from './Badge.svelte';
  import Button from './Button.svelte';
  import AnimatedValue from './AnimatedValue.svelte';
  import { scanStore } from '../stores/scan.svelte';
  import { projectCleanupStore } from '../stores/projectCleanup.svelte';
  import { cleanupAvailability, observedByteRange, summarizeCategory } from '../utils/cleanup';
  import { formatBytes } from '../utils/format';
  import { cleanupView } from '../utils/cleanupView';

  interface Props {
    onQuit?: () => void;
    onReview?: () => void;
    actionsDisabled?: boolean;
    /** The quit review is being prepared (#491). */
    quitBusy?: boolean;
  }
  let { onQuit, onReview, actionsDisabled = false, quitBusy = false }: Props = $props();
  let scan = $derived(scanStore.lastScan);
  let presentation = $derived(cleanupView(scan, scanStore.freshness, scanStore.discovery, !!scanStore.error));
  let summary = $derived(summarizeCategory(presentation.items));
  let availability = $derived(cleanupAvailability(presentation.items));
  let observed = $derived(observedByteRange(scan?.total_bytes ?? 0, scan?.ambiguous_overlap_bytes));
  let isCurrent = $derived(presentation.current);
  // One Clean removes both, so one number leads and the split follows (#579).
  let projectBytes = $derived(projectCleanupStore.readyBytes);
</script>

<section class="storage-summary" aria-label="Storage scan summary">
  <div class="summary-primary">
    <div class="flex flex-wrap items-center gap-2">
      <p class="text-meta font-medium text-muted-foreground">{scan ? presentation.estimateLabel : 'Available to clean'}</p>
      {#if scanStore.freshness === 'partial'}<Badge variant="outline">Partial scan</Badge>{/if}
    </div>
    <p class="headline-value mt-2 tabular-nums text-foreground">
      <AnimatedValue value={scan && presentation.hasMeasuredResults ? formatBytes(availability.ready + projectBytes) : '—'} />
    </p>
    {#if projectBytes > 0 && scan && presentation.hasMeasuredResults}
      <p class="mt-2 text-meta text-muted-foreground"><span class="font-medium tabular-nums text-foreground">{formatBytes(availability.ready)}</span> in caches · <span class="font-medium tabular-nums text-foreground">{formatBytes(projectBytes)}</span> in project folders</p>
    {/if}
    {#if !scan || !presentation.hasMeasuredResults || (!isCurrent && scanStore.discovery.status === 'exhausted')}
      <p class="mt-2 text-meta text-muted-foreground">
        {#if !scan}Scan caches to see what can be cleaned.
        {:else if !presentation.hasMeasuredResults}Unread locations remain unknown.
        {:else}Scan again to verify these results.{/if}
      </p>
    {/if}

  </div>
  <div class="summary-context text-meta text-muted-foreground">
    <p>Found in caches</p>
    <p class="mt-0.5 text-body font-medium tabular-nums text-foreground">
      {#if !scan || !presentation.hasMeasuredResults}—
      {:else if observed.isAmbiguous}{formatBytes(observed.lower)}–{formatBytes(observed.upper)}
      {:else}{formatBytes(observed.upper)}{/if}
    </p>
    {#if observed.isAmbiguous && presentation.hasMeasuredResults}<p class="mt-1">Overlapping observations</p>{/if}
  </div>
    {#if isCurrent && presentation.hasMeasuredResults && (availability.running > 0 || availability.review > 0 || summary.unestimated_count > 0)}
      <div class="summary-actions flex flex-wrap items-center gap-x-4 gap-y-1 text-meta text-muted-foreground">
        {#if availability.running > 0}
          <div class="flex flex-wrap items-center gap-1">
            <span>{formatBytes(availability.running)} requires idle apps</span>
            {#if onQuit}<Button variant="ghost" size="xs" disabled={!scanStore.canClean || actionsDisabled} onclick={onQuit}><LoadingActionContent busy={quitBusy} busyLabel="Checking apps…">Review apps…</LoadingActionContent></Button>{/if}
          </div>
        {/if}
        {#if availability.review > 0}
          <div class="flex flex-wrap items-center gap-1">
            <span>{formatBytes(availability.review)} needs review</span>
            {#if onReview}<Button variant="ghost" size="xs" onclick={onReview}>Review items</Button>{/if}
          </div>
        {/if}
        {#if summary.unestimated_count > 0}
          <div class="flex flex-wrap items-center gap-1">
            <span>{summary.unestimated_count} {summary.unestimated_count === 1 ? 'action' : 'actions'} · Not estimated</span>
            {#if availability.review === 0 && onReview}<Button variant="ghost" size="xs" onclick={onReview}>Review items</Button>{/if}
          </div>
        {/if}
      </div>
    {/if}
</section>

<style>
  /* The page's one headline sits on the page itself, not in a card (#579). */
  .storage-summary {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    align-items: end;
    gap: 12px 24px;
  }
  .summary-primary { min-width: 0; }
  .summary-context { text-align: right; }
  .summary-actions { grid-column: 1 / -1; }
  @container (max-width: 460px) {
    .storage-summary { grid-template-columns: minmax(0, 1fr); }
    .summary-context { text-align: left; }
  }
</style>
