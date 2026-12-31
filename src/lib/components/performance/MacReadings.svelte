<script lang="ts">
  import { ChevronRight } from '@lucide/svelte';
  import { memoryStore } from '../../stores/memory.svelte';
  import { systemMetricsStore } from '../../stores/systemMetrics.svelte';
  import { formatBytes } from '../../utils/format';
  import { batteryChargeStateLabel, cpuReading, cpuStateLabel, heatTone } from '../../utils/systemReadings';
  import AnimatedValue from '../AnimatedValue.svelte';
  import TickGauge from '../TickGauge.svelte';

  /** What this Mac is using, one line per reading; a line opens its page. */
  interface Props {
    onOpen?: (route: string) => void;
    closedReason?: (route: string) => string | undefined;
  }

  let { onOpen, closedReason = () => undefined }: Props = $props();

  type Tone = 'default' | 'warning' | 'critical';
  interface Reading { route: string; name: string; value: string; share: number | null; tone?: Tone }

  let readings = $derived.by((): Reading[] => {
    const { memory, disk } = memoryStore;
    const { cpu, battery } = systemMetricsStore;
    const diskUsed = disk?.percent_used ?? null;
    const lines: Reading[] = [
      {
        route: 'memory',
        name: 'Memory',
        value: memory ? `${formatBytes(memory.used_bytes)} of ${formatBytes(memory.total_bytes)}` : memoryStore.error ? 'Couldn’t read' : '—',
        share: memory && memory.total_bytes > 0 ? (memory.used_bytes / memory.total_bytes) * 100 : null,
        tone: memory?.pressure === 'critical' ? 'critical' : memory?.pressure === 'warning' ? 'warning' : 'default',
      },
      {
        route: 'cpu',
        name: 'CPU',
        // A value only when one was measured; otherwise the backend's own state.
        value: cpu?.usage_percent != null ? cpu.state === 'stale' ? `${Math.round(cpu.usage_percent)}% · old reading` : cpuReading(cpu) : systemMetricsStore.cpuError ? 'Couldn’t read' : cpu ? cpuStateLabel(cpu.state) : '—',
        share: cpu?.usage_percent ?? null,
        tone: heatTone(cpu?.heat),
      },
      {
        route: 'disks',
        name: 'Disk',
        value: disk ? `${formatBytes(disk.available_bytes)} free` : memoryStore.error ? 'Couldn’t read' : '—',
        share: diskUsed,
        tone: (diskUsed ?? 0) >= 95 ? 'critical' : (diskUsed ?? 0) >= 85 ? 'warning' : 'default',
      },
    ];
    // A Mac without a battery has nothing to say about one.
    if (battery?.presence !== 'absent') {
      lines.push({
        route: 'battery',
        name: 'Battery',
        value: battery?.percent != null ? `${Math.round(battery.percent)}% · ${batteryChargeStateLabel(battery.charge_state)}` : systemMetricsStore.batteryError ? 'Couldn’t read' : battery ? 'Not reported' : '—',
        share: battery?.percent ?? null,
      });
    }
    return lines;
  });
</script>

<ul class="rows border-y border-border" aria-label="Readings">
  {#each readings as reading (reading.route)}
    {@const reason = closedReason(reading.route)}
    <li>
      <button
        type="button"
        class="row group w-full gap-4 rounded-md py-3 text-left focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring disabled:opacity-45"
        data-page={reading.route}
        disabled={!!reason}
        title={reason}
        aria-label={`${reading.name}, ${reason ?? reading.value}`}
        onclick={() => onOpen?.(reading.route)}
      >
        <span class="w-20 shrink-0 text-body">{reading.name}</span>
        <span class="min-w-0 flex-1"><TickGauge value={reason ? null : reading.share} tone={reading.tone} height={14} /></span>
        <span class="w-40 shrink-0 truncate text-right text-body tabular-nums">{#if reason}Unavailable{:else}<AnimatedValue value={reading.value} />{/if}</span>
        <ChevronRight size={16} strokeWidth={1.6} class="shrink-0 text-muted-foreground transition-transform duration-fast group-hover:translate-x-0.5" aria-hidden="true" />
      </button>
    </li>
  {/each}
</ul>
