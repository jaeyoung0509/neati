<script lang="ts">
  import type { IconComponent } from '../models/icons';
  import Button from "./Button.svelte";

  interface Props {
    icon?: IconComponent;
    title: string;
    description?: string;
    actionLabel?: string;
    onAction?: () => void;
    class?: string;
  }

  let {
    icon: Icon,
    title,
    description,
    actionLabel,
    onAction,
    class: className = "",
  }: Props = $props();
</script>

<div class="flex flex-col items-center justify-center gap-3 surface p-8 text-center {className}">
  {#if Icon}
    <div class="h-10 w-10 rounded-full bg-foreground/[0.06] flex items-center justify-center text-muted-foreground">
      <Icon size={18} aria-hidden="true" />
    </div>
  {/if}
  <div class="max-w-sm space-y-1">
    <h3 class="text-body font-semibold text-foreground">{title}</h3>
    {#if description}
      <p class="text-meta text-muted-foreground">{description}</p>
    {/if}
  </div>
  {#if actionLabel && onAction}
    <Button variant="outline" size="sm" onclick={onAction}>
      {actionLabel}
    </Button>
  {/if}
</div>
