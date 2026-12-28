<script lang="ts">
  import type { OneButtonOutcome } from '../models/types';
  import { formatBytes } from '../utils/format';
  import { oneButtonOutcomeState } from '../utils/oneButtonClean';
  import Button from './Button.svelte';
  import Dialog from './Dialog.svelte';

  /** The result of one-button Clean (#500): caches and project build output together. */
  interface Props {
    outcome: OneButtonOutcome;
    onClose: () => void;
    returnFocusTargetId?: string;
  }

  let { outcome, onClose, returnFocusTargetId }: Props = $props();
  const id = $props.id();
  let resultState = $derived(oneButtonOutcomeState(outcome));
</script>

<Dialog
  onCancel={onClose}
  size="sm"
  density="compact"
  aria-labelledby={id + '-title'}
  aria-describedby={id + '-description'}
  returnFocusTarget={() => (returnFocusTargetId ? document.getElementById(returnFocusTargetId) : null)}
>
  <p class="text-display tabular-nums">{formatBytes(outcome.reclaimed_bytes)}</p>
  <h3 id={id + '-title'} class="mt-1 text-title">
    {resultState === 'success' ? 'Cleaned up' : resultState === 'partial' ? 'Some items could not be cleaned' : 'Cleanup failed'}
  </h3>
  <p id={id + '-description'} class="text-meta text-muted-foreground">
    {outcome.removed} {outcome.removed === 1 ? 'item' : 'items'} permanently removed{outcome.skipped > 0 ? ` · ${outcome.skipped} already gone` : ''}
  </p>

  {#if outcome.failed.length > 0}
    <ul class="rows mt-3 border-y border-border" aria-label="Items that were not removed">
      {#each outcome.failed as failure (failure.reference)}
        <li class="py-2 text-meta">
          <p>{failure.name}</p>
          <p class="text-muted-foreground">{failure.message}</p>
        </li>
      {/each}
    </ul>
  {/if}

  <div class="mt-4 flex justify-end">
    <Button variant="primary" size="sm" onclick={onClose}>Done</Button>
  </div>
</Dialog>
