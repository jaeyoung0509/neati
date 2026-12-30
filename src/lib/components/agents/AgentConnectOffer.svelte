<script lang="ts">
  import { onMount } from 'svelte';
  import { agentWaitsStore as store } from '../../stores/agentWaits.svelte';
  import { settingsStore } from '../../stores/settings.svelte';
  import Button from '../Button.svelte';

  /** Offers, once, to say when an agent waits (#613). */
  onMount(() => void store.loadTools());

  let offered = $derived(
    settingsStore.hasLoaded && !settingsStore.settings.agent_offer_closed
      && store.connectable.length > 0 && store.unconnected.length === store.connectable.length
      ? store.unconnected : []
  );
</script>

{#if offered.length > 0}
  <section class="row enter-fade" aria-label="Agents that wait">
    <p class="min-w-0 flex-1 text-body">
      Know when an agent waits for you
      <span class="block truncate text-caption text-muted-foreground">{offered.map((tool) => tool.display_name).join(' and ')}</span>
    </p>
    <Button variant="ghost" size="sm" onclick={() => void settingsStore.save({ agent_offer_closed: true })}>No thanks</Button>
    <Button variant="outline" size="sm" onclick={() => store.ask(offered)}>Connect…</Button>
  </section>
{/if}
