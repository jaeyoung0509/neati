<script lang="ts">
  import type { Snippet } from 'svelte';
  import Card from './Card.svelte';
  import CrewMember from './CrewMember.svelte';
  import StatusMark from './StatusMark.svelte';
  import type { RemovalResult } from '../models/types';
  import { formatBytes } from '../utils/format';
  import { usePageHeaderSlot } from '../utils/pageHeaderSlot.svelte';
  import { removalOutcome } from '../utils/removalOutcome';

  /**
   * The result of a reviewed permanent removal (#528). A run that removed
   * nothing leads with why, instead of a "0 removed" line over folded details.
   */
  let {
    result,
    singular,
    plural,
    sizeNote = '',
    reasonsOpen = false,
    children,
  }: {
    result: RemovalResult;
    singular: string;
    plural: string;
    sizeNote?: string;
    /** Show why items were kept without a click, where that is the news. */
    reasonsOpen?: boolean;
    children?: Snippet;
  } = $props();

  const slot = usePageHeaderSlot();
  const outcome = $derived(removalOutcome(result, singular, plural));
</script>

<Card class="enter-menu p-4">
  <div class="flex items-center gap-3" role="status">
    {#if slot?.crew}<CrewMember who={slot.crew} size={44} class="-my-1.5 -ml-1" />{/if}
    <p class="min-w-0 flex-1">
      <StatusMark tone={outcome.leftCount > 0 ? 'warning' : 'success'} />{outcome.headline}
    </p>
    {#if outcome.tookSomething}<span class="shrink-0 text-meta tabular-nums text-muted-foreground">{result.size_is_lower_bound ? '≥ ' : ''}{formatBytes(result.removed_allocated_size)} removed{sizeNote ? ` · ${sizeNote}` : ''}</span>{/if}
  </div>
  {@render children?.()}
  {#if outcome.reasons.length > 0}
    {#if outcome.nothingRemoved}
      <div class="mt-2 text-meta">
        <p class="text-muted-foreground">Why nothing was removed:</p>
        <ul class="mt-1 space-y-1 text-foreground">
          {#each outcome.reasons as reason (reason.message)}
            <li class="break-words">{reason.message}{reason.count > 1 ? ` (${reason.count})` : ''}</li>
          {/each}
        </ul>
      </div>
    {:else}
      <details class="mt-2 text-meta text-muted-foreground" open={reasonsOpen}>
        <summary class="w-fit cursor-pointer rounded-sm focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring">Why {outcome.leftCount === 1 ? 'one was' : `${outcome.leftCount} were`} {outcome.partlyCount > 0 ? 'not fully removed' : 'kept'}</summary>
        <ul class="mt-1 space-y-1">
          {#each outcome.reasons as reason (reason.message)}
            <li class="break-words">{reason.message}{reason.count > 1 ? ` (${reason.count})` : ''}</li>
          {/each}
        </ul>
      </details>
    {/if}
  {/if}
</Card>
