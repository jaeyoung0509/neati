<script lang="ts">
  import CleanupReviewDialog from '../../lib/components/CleanupReviewDialog.svelte';
  import CleanupQuitDialog from '../../lib/components/CleanupQuitDialog.svelte';
  import QuickCleanupDetailsDialog from '../../lib/components/QuickCleanupDetailsDialog.svelte';
  import type { PlanPreview, ScanItem, CleanupQuitPreview, ScanResult } from '../../lib/models/types';
  let { plan, items, quit, scan }: {
    plan: PlanPreview; items: ScanItem[]; quit: CleanupQuitPreview; scan: ScanResult;
  } = $props();
  let kind = $state<string | null>(null);
  export function show(value: string) { kind = value; }
  export function dismiss() { kind = null; }
</script>

{#if kind === 'review'}
  <CleanupReviewDialog {plan} {items} onCancel={dismiss} onConfirm={dismiss} />
{:else if kind === 'quit'}
  <CleanupQuitDialog preview={quit} busy={false} progress="" onCancel={dismiss} onConfirm={dismiss} />
{:else if kind === 'details'}
  <QuickCleanupDetailsDialog {scan} quickEligibleCount={3} onClose={dismiss} onReview={dismiss} onRescan={dismiss} />
{/if}
