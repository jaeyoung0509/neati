<script lang="ts">
  import { shortNames } from '../utils/cleanReport';
  import { countLabel } from '../utils/format';
  import type { OneButtonResult } from '../utils/oneButtonClean';
  import StatusMark from './StatusMark.svelte';

  /** What the Quick Panel's last Clean left, each reason once (#634). */
  let { result }: { result: OneButtonResult } = $props();
  const SHOWN = 2;
  let hidden = $derived(result.kept.slice(SHOWN).reduce((sum, group) => sum + group.names.length, 0));
</script>

{#if result.keptCount > 0}
  <div class="mt-2 text-caption" data-quick-clean-kept>
    <p><StatusMark />{countLabel(result.keptCount, 'item was', 'items were')} not removed</p>
    <ul class="mt-1 space-y-1 text-muted-foreground">
      {#each result.kept.slice(0, SHOWN) as group (group.reason)}
        <li class="break-words"><span class="text-foreground">{shortNames(group.names)}</span> · {group.reason}</li>
      {/each}
      {#if hidden > 0}<li>And {hidden} more. Scan again in Caches to see them.</li>{/if}
    </ul>
  </div>
{/if}
