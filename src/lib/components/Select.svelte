<script lang="ts" generics="Value extends string | number">
  import { Select } from 'bits-ui';
  import { Check, ChevronsUpDown } from '@lucide/svelte';
  import { cn } from '../utils/cn';

  /**
   * One choice from a short list. Bits UI owns the listbox: arrow keys,
   * type-ahead, focus return and the room it has on screen.
   */
  interface Props {
    value: Value;
    options: readonly { value: Value; label: string }[];
    onchange?: (value: Value) => void;
    id?: string;
    ariaLabel?: string;
    disabled?: boolean;
    class?: string;
  }

  let { value = $bindable(), options, onchange, id, ariaLabel, disabled = false, class: className = '' }: Props = $props();

  let items = $derived(options.map((option) => ({ value: String(option.value), label: option.label })));
  let current = $derived(options.find((option) => option.value === value)?.label ?? String(value));

  function choose(next: string) {
    const option = options.find((candidate) => String(candidate.value) === next);
    if (!option || option.value === value) return;
    value = option.value;
    onchange?.(option.value);
  }
</script>

<Select.Root type="single" value={String(value)} onValueChange={choose} {items} {disabled}>
  <Select.Trigger
    {id}
    aria-label={ariaLabel ? `${ariaLabel}: ${current}` : undefined}
    class={cn(
      'inline-flex h-8 shrink-0 cursor-default items-center justify-between gap-3 rounded-[9px] bg-background pl-3 pr-2 text-meta shadow-[0_0_0_0.5px_hsl(var(--foreground)/0.18)] text-foreground transition-ui hover:bg-accent focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring disabled:pointer-events-none disabled:opacity-45',
      className,
    )}
  >
    <span class="truncate">{current}</span>
    <ChevronsUpDown size={12} aria-hidden="true" class="shrink-0 text-muted-foreground" />
  </Select.Trigger>
  <Select.Portal>
    <Select.Content
      sideOffset={4}
      collisionPadding={12}
      class="overlay-surface enter-menu origin-(--bits-select-content-transform-origin) z-50 rounded-xl! max-h-(--bits-select-content-available-height) min-w-(--bits-select-anchor-width) overflow-y-auto p-1 text-foreground outline-none"
    >
      <Select.Viewport>
        {#each items as item (item.value)}
          <Select.Item
            value={item.value}
            label={item.label}
            class="flex h-8 cursor-default items-center justify-between gap-4 rounded-lg px-2.5 text-meta outline-none select-none data-[highlighted]:bg-foreground/[0.07]"
          >
            {#snippet children({ selected })}
              <span>{item.label}</span>
              <Check size={13} strokeWidth={2.5} aria-hidden="true" class={selected ? 'text-foreground' : 'invisible'} />
            {/snippet}
          </Select.Item>
        {/each}
      </Select.Viewport>
    </Select.Content>
  </Select.Portal>
</Select.Root>
