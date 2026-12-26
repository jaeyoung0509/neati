<script lang="ts">
  import { ChevronDown } from '@lucide/svelte';

  const MENU_WIDTH = 288;
  const EDGE_GAP = 16;

  /**
   * The section's secondary views (#519): one menu instead of more tabs. A
   * native disclosure keeps it keyboard reachable without a custom focus trap.
   */
  interface MenuItem {
    id: string;
    label: string;
    hint?: string;
    badge?: string;
    disabled?: boolean;
    title?: string;
  }

  let {
    items,
    activeId,
    sectionLabel,
    onSelect,
  }: {
    items: MenuItem[];
    activeId: string;
    sectionLabel: string;
    onSelect: (id: string) => void;
  } = $props();

  let menu = $state<HTMLDetailsElement>();
  let list = $state<HTMLUListElement>();
  /** Hangs from the button's right edge when the window has no room (#572). */
  let alignEnd = $state(false);

  function place(event: MouseEvent) {
    const width = list?.offsetWidth || MENU_WIDTH;
    const { left } = (event.currentTarget as HTMLElement).getBoundingClientRect();
    alignEnd = left + width + EDGE_GAP > window.innerWidth;
  }

  function choose(id: string) {
    if (menu) menu.open = false;
    onSelect(id);
  }

  function closeOnEscape(event: KeyboardEvent) {
    if (event.key === 'Escape' && menu?.open) {
      menu.open = false;
      menu.querySelector('summary')?.focus();
    }
  }

  function closeOnFocusLeave(event: FocusEvent) {
    const next = event.relatedTarget;
    if (menu?.open && next instanceof Node && !menu.contains(next)) menu.open = false;
  }

  function closeOnOutsideClick(event: MouseEvent) {
    if (menu?.open && !menu.contains(event.target as Node)) menu.open = false;
  }
</script>

<svelte:window onclick={closeOnOutsideClick} />

<svelte:document onkeydown={closeOnEscape} />

<details bind:this={menu} class="group relative" onfocusout={closeOnFocusLeave}>
  <summary
    onclick={place}
    class="flex cursor-pointer list-none items-center gap-1 rounded-md px-2 py-1.5 text-meta text-muted-foreground hover:text-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring [&::-webkit-details-marker]:hidden"
    aria-label={`More ${sectionLabel} views`}
    title={`More ${sectionLabel} views`}
  >
    More
    <ChevronDown size={13} aria-hidden="true" class="transition-transform group-open:rotate-180" />
  </summary>
  <ul
    bind:this={list}
    class="absolute {alignEnd ? 'right-0' : 'left-0'} z-20 mt-1 w-72 max-w-[calc(100vw-6rem)] rounded-xl border border-border bg-card p-1.5 shadow-lg"
    aria-label={`More ${sectionLabel} views`}
  >
    {#each items as item (item.id)}
      <li>
        <button
          type="button"
          class={`flex w-full items-center justify-between gap-3 rounded-lg px-2.5 py-2 text-left text-meta hover:bg-secondary focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring disabled:cursor-not-allowed disabled:opacity-50 ${item.id === activeId ? 'font-semibold text-foreground' : 'text-foreground'}`}
          aria-current={item.id === activeId ? 'page' : undefined}
          disabled={item.disabled}
          title={item.title}
          onclick={() => choose(item.id)}
        >
          <span class="min-w-0"><span class="block font-medium">{item.label}</span>{#if item.hint}<span class="block text-caption font-normal text-muted-foreground">{item.hint}</span>{/if}</span>
          {#if item.badge}
            <span class="shrink-0 rounded border border-border px-1 text-caption font-normal text-muted-foreground">{item.badge}</span>
          {/if}
        </button>
      </li>
    {/each}
  </ul>
</details>
