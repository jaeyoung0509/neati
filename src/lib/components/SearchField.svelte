<script lang="ts">
  import { Search, X } from '@lucide/svelte';

  /** The one text filter above a list. */
  interface Props {
    value: string;
    /** What is searched; also the accessible name. */
    label: string;
    class?: string;
  }

  let { value = $bindable(), label, class: className = '' }: Props = $props();
  let input: HTMLInputElement;
</script>

<label class="field flex h-8 items-center gap-2 px-2.5 text-muted-foreground focus-within:ring-2 focus-within:ring-ring {className}">
  <Search size={14} strokeWidth={1.6} aria-hidden="true" class="flex-none" />
  <input
    bind:this={input}
    type="search"
    bind:value
    placeholder={label}
    aria-label={label}
    class="w-full min-w-0 bg-transparent text-body text-foreground outline-none placeholder:text-muted-foreground [&::-webkit-search-cancel-button]:hidden"
  />
  {#if value}
    <button type="button" class="flex-none rounded-sm hover:text-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring" aria-label="Clear search" title="Clear search" onclick={() => { value = ''; input.focus(); }}>
      <X size={14} strokeWidth={1.6} aria-hidden="true" />
    </button>
  {/if}
</label>
