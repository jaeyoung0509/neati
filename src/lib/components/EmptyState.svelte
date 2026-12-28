<script lang="ts">
  import Button from './Button.svelte';

  /** Nothing to list: what that means, and the one next step if there is one. */
  interface Props {
    title: string;
    description?: string;
    actionLabel?: string;
    onAction?: () => void;
    class?: string;
  }

  let { title, description, actionLabel, onAction, class: className = '' }: Props = $props();
</script>

<div class="flex flex-col items-center px-6 py-16 text-center {className}">
  <h3 class="text-body text-foreground">{title}</h3>
  {#if description}<p class="mt-1 max-w-sm text-meta text-balance text-muted-foreground">{description}</p>{/if}
  {#if actionLabel && onAction}<Button variant="secondary" size="sm" class="mt-4" onclick={onAction}>{actionLabel}</Button>{/if}
</div>
