<script lang="ts">
  import type { Snippet } from "svelte";
  import Badge from "./Badge.svelte";
  import { usePageHeaderSlot } from "../utils/pageHeaderSlot.svelte";

  interface Props {
    title: string;
    subtitle?: string;
    badge?:
      | string
      | {
          label: string;
          variant?: "default" | "secondary" | "outline" | "success" | "warning" | "ai" | "destructive";
        }
      | Snippet;
    class?: string;
    actions?: Snippet;
  }

  let {
    title,
    subtitle,
    badge,
    class: className = "",
    actions,
  }: Props = $props();

  // Under section tabs the open tab is the visible title and the actions join
  // its row; the heading stays for assistive technology. Server rendering runs
  // no effects, so there the header keeps its actions.
  const slot = usePageHeaderSlot();
  let hosted = $derived(!!slot?.active && typeof window !== "undefined");
  $effect.pre(() => {
    if (!slot || !hosted) return;
    return slot.show(actions);
  });
</script>

{#if hosted}
  <header class="page-header {subtitle || typeof badge === 'function' ? '' : 'm-0!'} {className}">
    <h1 class="sr-only">{title}</h1>
    {#if subtitle || typeof badge === "function"}
      <div class="-mt-2 flex flex-wrap items-center gap-2">
        {#if subtitle}<p class="max-w-prose text-body text-muted-foreground break-words">{subtitle}</p>{/if}
        {#if typeof badge === "function"}{@render (badge as Snippet)()}{/if}
      </div>
    {/if}
  </header>
{:else}
<header class="page-header flex flex-col @2xl:flex-row @2xl:items-center justify-between gap-4 pb-1 {className}">
  <div class="flex items-center gap-3 min-w-0">
    <div class="min-w-0">
      <div class="flex flex-wrap items-center gap-2">
        <h1 class="text-title font-semibold text-foreground tracking-[-0.02em] break-words">{title}</h1>
        {#if typeof badge === "string"}
          <Badge variant="outline">{badge}</Badge>
        {:else if typeof badge === "function"}
          {@render (badge as Snippet)()}
        {:else if badge && "label" in badge}
          <Badge variant={badge.variant ?? "outline"}>{badge.label}</Badge>
        {/if}
      </div>
      {#if subtitle}
        <p class="mt-1 max-w-prose text-body text-muted-foreground break-words">{subtitle}</p>
      {/if}
    </div>
  </div>

  {#if actions}
    <div class="flex flex-wrap items-center gap-2 @2xl:shrink-0">
      {@render actions()}
    </div>
  {/if}
</header>
{/if}
