<script lang="ts">
  import { diskGrowthStore } from '../../stores/diskGrowth.svelte';
  import { memoryStore } from '../../stores/memory.svelte';
  import { systemMetricsStore } from '../../stores/systemMetrics.svelte';
  import { growthSpan } from '../../utils/diskGrowth';
  import { formatBytes } from '../../utils/format';
  import { busiestApps, cpuReading, heatDescription, heatReading, heatTone, isTooHot, largestApps, memoryPressureLabel } from '../../utils/systemReadings';
  import AnimatedValue from '../AnimatedValue.svelte';
  import TickGauge from '../TickGauge.svelte';
  import ReadingCard from './ReadingCard.svelte';

  /** Disk, memory and processor on Home, each with what is behind it (#624). */
  interface Props {
    memoryAvailable: boolean;
    cpuAvailable: boolean;
    onNavigateTab?: (tab: string) => void;
  }

  let { memoryAvailable, cpuAvailable, onNavigateTab }: Props = $props();

  let disk = $derived(memoryStore.disk);
  let memory = $derived(memoryStore.memory);
  let cpu = $derived(systemMetricsStore.cpu);
  let growth = $derived(diskGrowthStore.growth);

  let diskUsed = $derived(disk?.percent_used ?? null);
  let memoryPercent = $derived(memory && memory.total_bytes > 0 ? (memory.used_bytes / memory.total_bytes) * 100 : null);
  let busiest = $derived(busiestApps(memory));
  let grown = $derived(growth && growth.grown.length > 0 ? growth.grown.slice(0, 5).map((item) => ({ name: item.name, amount: `+${formatBytes(item.grown_by)}` })) : null);
  let heat = $derived(heatReading(cpu?.heat));
</script>

{#snippet diskNote()}{#if growth}Grew {growthSpan(growth.days)}{/if}{/snippet}

{#snippet memoryNote()}{#if memory}{memoryPressureLabel(memory.pressure)} pressure, {formatBytes(memory.total_bytes)} in all{/if}{/snippet}

{#snippet cpuNote()}
  <span class={isTooHot(cpu?.heat) ? 'text-warning' : ''}>{heat}</span>{#if cpu?.heat?.level && cpu.heat.level !== 'normal'}. {heatDescription(cpu.heat.level)}{/if}
{/snippet}

<section class="readings" aria-label="This Mac">
  {#if disk && disk.total_bytes > 0}
    <ReadingCard
      label={`Disk, ${Math.round(diskUsed ?? 0)}% used, ${formatBytes(disk.available_bytes)} free of ${formatBytes(disk.total_bytes)}`}
      action="Open disk details"
      apps={grown}
      appsLabel="What grew on this disk"
      note={grown ? diskNote : undefined}
      onclick={() => onNavigateTab?.('disks')}
    >
      <span class="reading-name">Disk <b><AnimatedValue value={`${Math.round(diskUsed ?? 0)}% used`} /></b></span>
      <TickGauge value={diskUsed} tone={(diskUsed ?? 0) >= 95 ? 'critical' : (diskUsed ?? 0) >= 85 ? 'warning' : 'default'} />
    </ReadingCard>
  {/if}
  {#if memoryAvailable}
    <ReadingCard
      label={memory ? `Memory, ${formatBytes(memory.used_bytes)} of ${formatBytes(memory.total_bytes)}, ${memoryPressureLabel(memory.pressure)} pressure` : memoryStore.error ? 'Memory could not be read' : 'Memory, not read yet'}
      action="Open memory details"
      apps={memory ? largestApps(memory) : null}
      appsLabel="Apps that use the most memory"
      note={memoryNote}
      title={memoryStore.error ? `Memory could not be read. ${memory ? 'This is the last reading.' : ''}` : undefined}
      onclick={() => onNavigateTab?.('memory')}
    >
      <span class="reading-name">Memory <b>{#if memory}<AnimatedValue value={formatBytes(memory.used_bytes)} />{memoryStore.error ? ' · old reading' : ''}{:else}{memoryStore.error ? 'Couldn’t read' : '—'}{/if}</b></span>
      <TickGauge value={memoryPercent} tone={memory?.pressure === 'critical' ? 'critical' : memory?.pressure === 'warning' ? 'warning' : 'default'} />
    </ReadingCard>
  {/if}
  {#if cpuAvailable}
    <ReadingCard
      label={cpu?.usage_percent != null ? `CPU, ${Math.round(cpu.usage_percent)}%${cpu.state === 'stale' ? ', last measured reading' : ''}${heat ? `, ${heat}` : ''}` : 'CPU, not read yet'}
      action="Open CPU details"
      apps={memoryAvailable ? busiest : null}
      appsLabel="Busiest apps"
      none="No busy app"
      note={heat ? cpuNote : undefined}
      onclick={() => onNavigateTab?.('cpu')}
    >
      <span class="reading-name">CPU <b>{#if cpu?.usage_percent != null}<AnimatedValue value={cpuReading(cpu)} />{:else}—{/if}</b></span>
      <TickGauge value={cpu?.usage_percent ?? null} tone={heatTone(cpu?.heat)} />
    </ReadingCard>
  {/if}
</section>

<style>
  .readings { display: grid; grid-template-columns: repeat(auto-fit, minmax(9.5rem, 1fr)); gap: 12px 28px; }
  .reading-name { display: flex; justify-content: space-between; gap: 8px; margin-bottom: 7px; font-size: var(--text-meta); color: hsl(var(--muted-foreground)); }
  .reading-name b { font-weight: 400; color: hsl(var(--foreground)); white-space: nowrap; }
</style>
