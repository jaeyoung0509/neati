<script lang="ts">
  import { onMount, untrack, type Snippet } from 'svelte';
  import { systemMetricsStore } from '../../lib/stores/systemMetrics.svelte';
  import { memoryStore } from '../../lib/stores/memory.svelte';
  import PageHeader from '../../lib/components/PageHeader.svelte';
  import MacReadings from '../../lib/components/performance/MacReadings.svelte';
  import CpuPanel from '../../lib/components/performance/CpuPanel.svelte';
  import MemoryPanel from '../../lib/components/performance/MemoryPanel.svelte';
  import BatteryPanel from '../../lib/components/performance/BatteryPanel.svelte';

  interface Props {
    /** One reading in full. Without it, the page is every reading on one line each. */
    reading?: 'cpu' | 'memory' | 'battery';
    onNavigateTab?: (route: string) => void;
    closedReason?: (route: string) => string | undefined;
    /** The pages that open from here, after the readings. */
    more?: Snippet;
  }

  let { reading, onNavigateTab, closedReason, more }: Props = $props();

  // The shell remounts this page per route, so what it polls never changes.
  const wantsMemory = untrack(() => (!reading || reading === 'memory') && !closedReason?.('memory'));
  const wantsSystem = untrack(() => reading !== 'memory');

  const names = { cpu: 'CPU', memory: 'Memory', battery: 'Battery' } as const;
  let headline = $derived.by(() => {
    switch (memoryStore.memory?.pressure) {
      case 'normal': return 'This Mac has room to work';
      case 'warning': return 'Memory is getting tight';
      case 'critical': return 'Memory is running out';
      default: return 'This Mac';
    }
  });

  /** Readings are taken only while someone can see them. */
  onMount(() => {
    let polling = false;
    const sync = () => {
      const visible = document.visibilityState === 'visible';
      if (visible === polling) return;
      polling = visible;
      if (wantsSystem) visible ? systemMetricsStore.startPolling(2500) : systemMetricsStore.stopPolling();
      if (wantsMemory) visible ? memoryStore.startPolling(2500) : memoryStore.stopPolling();
    };
    if (!reading) void memoryStore.refreshDisk();
    sync();
    document.addEventListener('visibilitychange', sync);
    return () => {
      document.removeEventListener('visibilitychange', sync);
      if (!polling) return;
      if (wantsSystem) systemMetricsStore.stopPolling();
      if (wantsMemory) memoryStore.stopPolling();
    };
  });
</script>

{#if reading}
  <div class="space-y-5">
    <PageHeader title={names[reading]} />
    <section aria-label={`${names[reading]} readings`}>
      {#if reading === 'cpu'}<CpuPanel />
      {:else if reading === 'memory'}<MemoryPanel />
      {:else}<BatteryPanel />{/if}
    </section>
  </div>
{:else}
  <div class="space-y-7">
    <PageHeader title={headline} subtitle="Read while you look. Open a line to see what is behind it." />
    <MacReadings onOpen={onNavigateTab} {closedReason} />
    {@render more?.()}
  </div>
{/if}
