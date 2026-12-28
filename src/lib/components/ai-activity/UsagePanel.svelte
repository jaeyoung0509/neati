<script lang="ts">
  import { onMount } from 'svelte';
  import AiUsageCards from '../AiUsageCards.svelte';
  import Card from '../Card.svelte';
  import InlineNotice from '../InlineNotice.svelte';
  import LoadingState from '../LoadingState.svelte';
  import { usageStore } from '../../stores/usage.svelte';
  import { awaitingFirstAnswer } from '../../utils/loadPhase';

  // Revalidate the TTL cache while this tab stays open; hidden panels never poll.
  onMount(() => usageStore.observeAutoRefresh());

  let usageSnapshot = $derived(usageStore.snapshot);
  let providers = $derived(usageStore.providers);
</script>

<div
  id="ai-activity-panel-usage"
  role="tabpanel"
  aria-labelledby="ai-activity-tab-usage"
  tabindex="0"
  class="space-y-4 outline-none focus-visible:ring-1 focus-visible:ring-ring"
>
  {#if usageStore.error}
    <InlineNotice variant="destructive" title={usageSnapshot ? 'Usage could not be refreshed' : 'Usage could not be loaded'} message={`${usageSnapshot ? 'The last reading is still shown. ' : ''}${usageStore.error}`} />
  {/if}

  {#if providers.length > 0}
    <AiUsageCards
      providers={providers}
      isProviderLoading={(id) => usageStore.isProviderLoading(id)}
      openRouterAction={usageStore.openRouterAction}
      onConnectOpenRouter={() => usageStore.connectOpenRouter()}
      onDisconnectOpenRouter={() => usageStore.disconnectOpenRouter()}
    />
  {:else if usageStore.isLoading || awaitingFirstAnswer(usageStore.loadPhase)}
    <!-- Before the first snapshot answers, no providers is not a result (#491). -->
    <LoadingState message="Checking account usage…" />
  {:else if usageStore.loadPhase === 'ready'}
    <Card class="p-4 text-meta text-muted-foreground">
      No AI account usage metadata is available yet.
    </Card>
  {/if}
</div>
