<script lang="ts">
  import type { Snippet } from 'svelte';

  interface Props {
    variant?: 'default' | 'secondary' | 'outline' | 'success' | 'warning' | 'destructive' | 'ai';
    class?: string;
    children?: Snippet;
  }

  let {
    variant = 'default',
    class: className = '',
    children,
  }: Props = $props();

  /** A state gets one coloured mark; a plain fact gets none. */
  const marks = {
    default: null,
    secondary: null,
    outline: null,
    success: 'text-success',
    warning: 'text-[hsl(var(--warning-fill))]',
    destructive: 'text-destructive',
    ai: 'text-switch',
  };
</script>

<span class="inline-flex shrink-0 items-center gap-1.5 whitespace-nowrap text-meta text-muted-foreground {className}">
  {#if marks[variant]}<i class="status-mark {marks[variant]}" aria-hidden="true"></i>{/if}
  {#if children}
    {@render children()}
  {/if}
</span>
