<script lang="ts" generics="T extends { id: string }">
  import type { Snippet } from 'svelte';
  import { getVirtualWindow } from '../utils/virtualList';

  /**
   * A scrolling list that mounts only the rows in view, for lists that can hold
   * thousands. Every row is exactly `rowHeight` tall; `row` draws the `<li>`.
   */
  interface Props {
    items: readonly T[];
    rowHeight: number;
    /** What a screen reader calls the scrolling region. */
    label: string;
    row: Snippet<[T]>;
    /** Rows assumed visible until the region is measured. */
    initialRows?: number;
    /** Whether the keyboard can reach the region to scroll it. */
    focusable?: boolean;
    listClass?: string;
    class?: string;
  }

  let { items, rowHeight, label, row, initialRows = 10, focusable = true, listClass = '', class: className = '' }: Props = $props();

  let scrollTop = $state(0);
  let measuredHeight = $state(0);
  let shown = $derived(getVirtualWindow(items.length, rowHeight, scrollTop, measuredHeight || initialRows * rowHeight));
</script>

<!-- svelte-ignore a11y_no_noninteractive_tabindex (keyboard users must be able to scroll the list) -->
<div
  class="overflow-y-auto focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring {className}"
  bind:clientHeight={measuredHeight}
  onscroll={(event) => (scrollTop = event.currentTarget.scrollTop)}
  role="region"
  aria-label={label}
  tabindex={focusable ? 0 : -1}
>
  <div style={`height:${shown.offsetTop}px`}></div>
  <ul class={listClass}>
    {#each items.slice(shown.start, shown.end) as item (item.id)}{@render row(item)}{/each}
  </ul>
  <div style={`height:${shown.offsetBottom}px`}></div>
</div>
