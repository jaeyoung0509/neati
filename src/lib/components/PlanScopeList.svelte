<script lang="ts">
  import { getVirtualWindow } from '../utils/virtualList';

  /**
   * Every unit a removal plan covers, by name (#547, #561). A plan can hold
   * thousands of files, so only the rows in view are mounted; the count above
   * the list and its scroll height still state the whole scope.
   */
  export interface PlanScopeRow {
    id: string;
    /** Where the unit is, shown in full on hover. */
    path: string;
    size: string;
  }

  let { rows, label }: { rows: PlanScopeRow[]; label: string } = $props();

  const ROW_HEIGHT = 22;
  let scrollTop = $state(0);
  let viewportHeight = $state(128);
  let shown = $derived(getVirtualWindow(rows.length, ROW_HEIGHT, scrollTop, viewportHeight));
</script>

<!-- svelte-ignore a11y_no_noninteractive_tabindex (keyboard users must be able to scroll the list) -->
<div
  class="max-h-32 overflow-y-auto scroll-stable focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
  bind:clientHeight={viewportHeight}
  onscroll={(event) => (scrollTop = event.currentTarget.scrollTop)}
  role="region"
  aria-label={label}
  tabindex="0"
>
  <div style={`height: ${shown.offsetTop}px`}></div>
  {#each rows.slice(shown.start, shown.end) as row (row.id)}
    <div class="flex h-[22px] items-center justify-between gap-3 text-caption">
      <span class="min-w-0 truncate font-mono" title={row.path}>{row.path}</span>
      <span class="shrink-0 text-muted-foreground">{row.size}</span>
    </div>
  {/each}
  <div style={`height: ${shown.offsetBottom}px`}></div>
</div>
