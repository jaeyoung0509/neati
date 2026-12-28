<script lang="ts">
  import type { Snippet } from 'svelte';
  import AnimatedValue from '../AnimatedValue.svelte';

  interface Props {
    label: string;
    /** The current reading, or a named state when there is no reading. */
    value: string;
    valueClass?: string;
    /** Supporting fact; never a duplicated verdict. */
    detail?: string | null;
    /** When the reading was taken, if the backend gave a timestamp. */
    freshness?: string | null;
    tone?: 'default' | 'warning' | 'critical';
    onclick?: () => void;
    /** Accessible name for the whole tile when it navigates. */
    actionLabel?: string;
    /** Visual for the reading: a sparkline, a battery outline, a bar. */
    visual?: Snippet;
    class?: string;
  }

  let {
    label,
    value,
    valueClass = 'text-foreground',
    detail = null,
    freshness = null,
    tone = 'default',
    onclick,
    actionLabel,
    visual,
    class: className = '',
  }: Props = $props();

  const toneClass = {
    default: '',
    warning: 'bg-warning/5',
    critical: 'bg-destructive/5',
  };
</script>

<svelte:element
  this={onclick ? 'button' : 'div'}
  type={onclick ? 'button' : undefined}
  role={onclick ? 'button' : undefined}
  onclick={onclick}
  aria-label={onclick ? [label, value, detail, actionLabel].filter(Boolean).join(', ') : undefined}
  class="metric-tile surface group flex flex-col min-w-0 w-full text-left p-5 space-y-2 {onclick
    ? 'transition-[background-color] duration-fast hover:bg-accent focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring'
    : ''} {toneClass[tone]} {className}"
>
  <span class="flex items-center justify-between gap-2">
    <span class="text-meta font-medium text-muted-foreground">{label}</span>
    <span class="flex items-center gap-1.5">
      {#if freshness}
        <span class="text-caption text-muted-foreground whitespace-nowrap">{freshness}</span>
      {/if}
    </span>
  </span>
  <span class="block min-h-8 text-title font-sans tabular-nums font-semibold tracking-tight whitespace-nowrap {valueClass}"><AnimatedValue {value} /></span>
  {#if visual}
    <span class="flex h-8 shrink-0 items-center">
      {@render visual()}
    </span>
  {/if}
  {#if detail}
    <span class="block text-meta text-muted-foreground [overflow-wrap:normal] break-words">{detail}</span>
  {/if}
</svelte:element>
