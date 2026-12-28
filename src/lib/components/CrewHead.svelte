<script lang="ts">
  import type { Snippet } from 'svelte';
  import type { CrewName } from '../utils/crew';
  import { usePageHeaderSlot } from '../utils/pageHeaderSlot.svelte';
  import CrewMember from './CrewMember.svelte';

  /**
   * A page's head: one plain headline, one quiet line under it, and whoever
   * does this page's work standing on the line at the right. `scene` takes
   * the crew's place while there is real work to show.
   */
  interface Props {
    title: Snippet | string;
    detail?: Snippet | string;
    crew?: readonly CrewName[];
    working?: boolean;
    scene?: Snippet;
    actions?: Snippet;
    /** Quiet page tools (scan again, sort); they sit in the band above. */
    tools?: Snippet;
  }

  let { title, detail, crew = [], working = false, scene, actions, tools }: Props = $props();

  // Server rendering runs no effects, so there the head keeps its tools.
  const slot = usePageHeaderSlot();
  let hosted = $derived(!!slot?.active && typeof window !== 'undefined');
  $effect.pre(() => {
    if (!slot || !hosted) return;
    return slot.show(tools);
  });
</script>

<header class="crew-head" data-view-title>
  {#if scene}<div class="mb-4">{@render scene()}</div>{/if}
  <div class="flex items-end justify-between gap-6">
    <div class="min-w-0 flex-1 self-start pb-1">
      <h1 class="text-display">
        {#if typeof title === 'string'}{title}{:else}{@render title()}{/if}
      </h1>
      {#if detail}
        <div class="mt-1.5 max-w-prose text-body text-pretty text-muted-foreground">
          {#if typeof detail === 'string'}{detail}{:else}{@render detail()}{/if}
        </div>
      {/if}
      {#if actions || (tools && !hosted)}
        <div class="mt-3 flex flex-wrap items-center gap-2">{@render actions?.()}{#if !hosted}{@render tools?.()}{/if}</div>
      {/if}
    </div>
    {#if crew.length > 0 && !scene}
      <div class="standing" aria-hidden="true">
        {#each crew as who (who)}
          <CrewMember {who} size={crew.length > 1 ? 58 : 88} active motion={working ? 'work' : 'idle'} />
        {/each}
      </div>
    {/if}
  </div>
</header>

<style>
  .crew-head { padding: 30px 0 18px; }
  h1 { letter-spacing: -0.032em; text-wrap: balance; }
  .standing { display: flex; flex: none; border-bottom: 1.5px solid hsl(var(--foreground)); padding-inline: 6px; }
  .standing > :global(.crew) { margin-bottom: -2px; }
  @container (max-width: 34rem) { .standing { display: none; } }
</style>
