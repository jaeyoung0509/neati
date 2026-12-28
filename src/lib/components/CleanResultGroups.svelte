<script lang="ts">
  import type { CleanItemResult } from '../models/types';
  import { cleanItemAmounts, groupByReason } from '../utils/cleanResult';
  import { formatBytes } from '../utils/format';

  /** Targets a run did not fully remove, one entry per reason (#574). */
  interface Props {
    items: CleanItemResult[];
    fallback: string;
    class?: string;
  }

  let { items, fallback, class: className = '' }: Props = $props();
  let groups = $derived(groupByReason(items, fallback));
</script>

<div class="divide-y rounded-xl border {className}">
  {#each groups as group (group.reason)}
    <div class="space-y-1 p-2.5 text-meta">
      {#each group.items as item (item.item_id)}
        {@const amounts = cleanItemAmounts(item)}
        <div class="flex items-center justify-between gap-2">
          <span class="min-w-0 break-words font-medium text-foreground">{item.name}</span>
          {#if amounts.removed > 0 || amounts.moved > 0}
            <span class="shrink-0 text-right tabular-nums text-muted-foreground">
              {#if amounts.removed > 0}<span class="block">{formatBytes(amounts.removed)} removed</span>{/if}
              {#if amounts.moved > 0}<span class="block">{formatBytes(amounts.moved)} moved</span>{/if}
            </span>
          {/if}
        </div>
      {/each}
      <p class="break-words text-muted-foreground">{group.reason}</p>
      {#if group.details.length > 0}
        <details class="text-muted-foreground">
          <summary class="w-fit cursor-pointer rounded-sm focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring">Details</summary>
          <ul class="mt-1 space-y-1">
            {#each group.details as detail (detail.id)}
              <li class="break-all">{group.items.length > 1 ? `${detail.name}: ` : ''}{detail.message}</li>
            {/each}
          </ul>
        </details>
      {/if}
    </div>
  {/each}
</div>
