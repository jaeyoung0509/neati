<script lang="ts">
  import { DropdownMenu } from 'bits-ui';
  import { ChevronDown } from '@lucide/svelte';

  /**
   * The section's secondary views (#519): one menu instead of more tabs. Bits
   * UI owns the arrow keys, type-ahead, focus return and the room it has.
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
</script>

<DropdownMenu.Root>
  <DropdownMenu.Trigger
    class="group flex h-7 shrink-0 items-center gap-1 rounded-full bg-foreground/[0.06] pl-3 pr-2 text-meta font-medium text-muted-foreground transition-ui hover:bg-foreground/10 hover:text-foreground data-[state=open]:text-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
    aria-label={`More ${sectionLabel} views`}
  >
    More
    <ChevronDown size={13} aria-hidden="true" class="transition-transform group-data-[state=open]:rotate-180" />
  </DropdownMenu.Trigger>
  <DropdownMenu.Portal>
    <DropdownMenu.Content
      align="start"
      sideOffset={4}
      collisionPadding={16}
      aria-label={`More ${sectionLabel} views`}
      class="overlay-surface enter-reveal z-50 w-72 max-w-[calc(100vw-2rem)] p-1.5 text-foreground focus:outline-none"
    >
      {#each items as item (item.id)}
        <DropdownMenu.Item
          disabled={item.disabled}
          title={item.title}
          aria-current={item.id === activeId ? 'page' : undefined}
          onSelect={() => onSelect(item.id)}
          class="flex cursor-default items-center justify-between gap-3 rounded-lg px-2.5 py-2 text-left outline-none select-none data-[highlighted]:bg-foreground/[0.07] data-[disabled]:opacity-50"
        >
          <span class="min-w-0">
            <span class="block text-body font-medium">{item.label}</span>
            {#if item.hint}<span class="block text-meta text-muted-foreground">{item.hint}</span>{/if}
          </span>
          {#if item.badge}
            <span class="shrink-0 rounded bg-foreground/[0.06] px-1.5 text-caption text-muted-foreground">{item.badge}</span>
          {/if}
        </DropdownMenu.Item>
      {/each}
    </DropdownMenu.Content>
  </DropdownMenu.Portal>
</DropdownMenu.Root>
