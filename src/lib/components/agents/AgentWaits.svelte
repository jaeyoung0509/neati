<script lang="ts">
  import { onMount } from 'svelte';
  import { agentWaitsStore as store } from '../../stores/agentWaits.svelte';
  import { waitFacts, waitSentence } from '../../utils/agentWaits';
  import Button from '../Button.svelte';
  import ToolLogo from '../ToolLogo.svelte';

  /** The agents that wait for the person, each with a way to its window (#613). */
  interface Props {
    /** Fewer rows with smaller type, for the menu bar panel. */
    compact?: boolean;
    /** Milliseconds; the view's own clock. */
    now?: number;
  }

  let { compact = false, now = Date.now() }: Props = $props();

  onMount(() => store.observe());

  let limit = $derived(compact ? 3 : 6);
  let shown = $derived(store.waits.slice(0, limit));
  let hidden = $derived(store.waits.length - shown.length);
  // A new wait is newer than the view's clock.
  let seconds = $derived(Math.max(Math.floor(now / 1000), ...store.waits.map((wait) => wait.since)));
</script>

{#if store.waits.length > 0}
  <section class={compact ? 'quick-list-section' : 'rows rise border-y border-border'} aria-label="Agents waiting for you" aria-live="polite">
    {#each shown as wait (wait.id)}
      <div class={compact ? 'flex min-w-0 items-center gap-2.5 px-1 py-1' : 'row gap-3.5'}>
        <ToolLogo names={[wait.tool_id, wait.tool_name]} size={compact ? 20 : 26} />
        <p class="min-w-0 flex-1 {compact ? 'text-meta' : 'text-body'} {wait.kind === 'answered' ? 'text-muted-foreground' : ''}">
          <span class="block truncate">{waitSentence(wait)}</span>
          <span class="block truncate text-caption text-muted-foreground">{waitFacts(wait, seconds)}</span>
        </p>
        <Button variant={wait.kind === 'answered' ? 'ghost' : 'outline'} size="sm" onclick={() => void store.show(wait)} aria-label={`Open the window of ${wait.tool_name} in ${wait.project}`}>Open</Button>
      </div>
    {/each}
    {#if hidden > 0}<p class="px-1 py-1 text-caption text-muted-foreground">{hidden} more</p>{/if}
    {#if store.error}<p class="px-1 py-1 text-caption text-warning" role="alert">{store.error}</p>{/if}
  </section>
{/if}
