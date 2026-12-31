<script lang="ts">
  import { diskGrowthStore } from '../../stores/diskGrowth.svelte';
  import { memoryStore } from '../../stores/memory.svelte';
  import { systemMetricsStore } from '../../stores/systemMetrics.svelte';
  import { growthSpan } from '../../utils/diskGrowth';
  import { formatBytes } from '../../utils/format';
  import { busiestApps, cpuReading, heatDescription, heatReading, heatTone, largestApps, memoryPressureLabel } from '../../utils/systemReadings';
  import AnimatedValue from '../AnimatedValue.svelte';
  import TickGauge from '../TickGauge.svelte';
  import AppUseList from './AppUseList.svelte';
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
  let heat = $derived(heatReading(cpu?.heat));
</script>

{#snippet diskCard()}
  {#if growth}
    <p class="text-body">Grew {growthSpan(growth.days)}</p>
    <AppUseList class="mt-3" label="What grew" apps={growth.grown.slice(0, 5).map((item) => ({ name: item.name, amount: `+${formatBytes(item.grown_by)}` }))} />
  {/if}
{/snippet}

{#snippet memoryCard()}
  {#if memory}
    <p class="flex justify-between gap-3 text-body"><span>Memory</span><span class="tabular-nums">{formatBytes(memory.used_bytes)} of {formatBytes(memory.total_bytes)}</span></p>
    <p class="mt-0.5 text-caption text-muted-foreground">{memoryPressureLabel(memory.pressure)} pressure</p>
    <AppUseList class="mt-3 border-t border-border pt-3" label="Apps that use the most memory" apps={largestApps(memory)} />
    <p class="mt-3 text-caption text-muted-foreground">Open Memory to quit an app.</p>
  {/if}
{/snippet}

{#snippet cpuCard()}
  {#if cpu}
    <p class="flex justify-between gap-3 text-body"><span>CPU</span>{#if cpu.usage_percent != null}<span class="tabular-nums">{Math.round(cpu.usage_percent)}% busy</span>{/if}</p>
    {#if heat}<p class="mt-0.5 text-meta {heatTone(cpu.heat) === 'default' ? 'text-muted-foreground' : 'text-warning'}">{heat}</p>{/if}
    {#if cpu.heat?.level}<p class="mt-0.5 text-caption text-muted-foreground">{heatDescription(cpu.heat.level)}</p>{/if}
    {#if memoryAvailable}
      <div class="mt-3 border-t border-border pt-3">
        {#if !busiest}<p class="text-meta text-muted-foreground">Finding out which apps are busy…</p>
        {:else if busiest.length === 0}<p class="text-meta text-muted-foreground">No app is busy right now.</p>
        {:else}<AppUseList label="Busiest apps" apps={busiest} />{/if}
      </div>
    {/if}
  {/if}
{/snippet}

<section class="readings" aria-label="This Mac">
  {#if disk && disk.total_bytes > 0}
    <ReadingCard
      label={`Disk, ${Math.round(diskUsed ?? 0)}% used, ${formatBytes(disk.available_bytes)} free of ${formatBytes(disk.total_bytes)}, Open disk details`}
      cardLabel="What grew on this disk"
      card={growth && growth.grown.length > 0 ? diskCard : undefined}
      onclick={() => onNavigateTab?.('disks')}
    >
      <span class="reading-name">Disk <b><AnimatedValue value={`${Math.round(diskUsed ?? 0)}% used`} /></b></span>
      <TickGauge value={diskUsed} tone={(diskUsed ?? 0) >= 95 ? 'critical' : (diskUsed ?? 0) >= 85 ? 'warning' : 'default'} />
    </ReadingCard>
  {/if}
  {#if memoryAvailable}
    <ReadingCard
      label={memory ? `Memory, ${formatBytes(memory.used_bytes)} of ${formatBytes(memory.total_bytes)}, ${memoryPressureLabel(memory.pressure)} pressure, Open memory details` : memoryStore.error ? 'Memory could not be read, Open memory details' : 'Memory, not read yet, Open memory details'}
      cardLabel="What uses the memory"
      title={memoryStore.error ? `Memory could not be read. ${memory ? 'This is the last reading.' : ''}` : undefined}
      card={memory && memory.top_processes.length > 0 ? memoryCard : undefined}
      onclick={() => onNavigateTab?.('memory')}
    >
      <span class="reading-name">Memory <b>{#if memory}<AnimatedValue value={formatBytes(memory.used_bytes)} />{memoryStore.error ? ' · old reading' : ''}{:else}{memoryStore.error ? 'Couldn’t read' : '—'}{/if}</b></span>
      <TickGauge value={memoryPercent} tone={memory?.pressure === 'critical' ? 'critical' : memory?.pressure === 'warning' ? 'warning' : 'default'} />
    </ReadingCard>
  {/if}
  {#if cpuAvailable}
    <ReadingCard
      label={cpu?.usage_percent != null ? `CPU, ${Math.round(cpu.usage_percent)}%${cpu.state === 'stale' ? ', last measured reading' : ''}${heat ? `, ${heat}` : ''}, Open CPU details` : 'CPU, not read yet, Open CPU details'}
      cardLabel="What keeps the processor busy"
      card={cpu ? cpuCard : undefined}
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
