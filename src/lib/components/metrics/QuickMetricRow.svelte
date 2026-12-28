<script lang="ts">
  import { Cpu, MemoryStick, HardDrive, Gauge } from '@lucide/svelte';

  import type { BatteryChargeState } from '../../models/types';
  import BatteryIndicator from './BatteryIndicator.svelte';
  import AnimatedValue from '../AnimatedValue.svelte';
  import TickGauge from '../TickGauge.svelte';

  interface Props {
    label: string;
    batteryState?: BatteryChargeState;
    batteryPercent?: number | null;
    value: string;
    detail?: string | null;
    /** The detail is news (an old reading, a missing one), so it is shown. */
    notable?: boolean;
    actionLabel: string;
    onclick: () => void;
    tone?: 'default' | 'warning' | 'critical';
    meter?: number | null;
    active?: boolean;
  }

  let {
    label,
    batteryState,
    batteryPercent = null,
    value,
    detail = null,
    notable = false,
    actionLabel,
    onclick,
    tone = 'default',
    meter = null,
    active = true,
  }: Props = $props();
  let MetricIcon = $derived(label === 'CPU' ? Cpu : label === 'Memory' ? MemoryStick : label === 'Disk' ? HardDrive : Gauge);
  let meterValue = $derived(
    meter == null || !Number.isFinite(meter) ? null : Math.min(100, Math.max(0, meter))
  );
</script>

<button
  type="button"
  {onclick}
  aria-label={[label, value, detail, actionLabel].filter(Boolean).join(', ')}
  title={detail}
  class="quick-data-row group flex w-full min-w-0 items-center gap-2.5 text-left focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
>
  <span class="quick-metric-icon flex h-7 w-7 shrink-0 items-center justify-center text-foreground" aria-hidden="true">
    {#if label === 'Battery'}
      <BatteryIndicator percent={batteryPercent} chargeState={batteryState ?? 'unknown'} class="max-w-[27px]" />
    {:else}
      <MetricIcon size={17} strokeWidth={1.5} />
    {/if}
  </span>
  <span class="w-[62px] shrink-0 text-meta">{label}</span>
  <span class="min-w-0 flex-1">
    {#if notable && detail}
      <span class="block truncate text-caption text-muted-foreground">{detail}</span>
    {:else if meterValue !== null}
      <TickGauge value={meterValue} height={10} tone={tone === 'default' ? 'default' : 'warning'} />
    {/if}
  </span>
  <span class="quick-data-value min-w-[64px] shrink-0 text-right tabular-nums"><AnimatedValue {value} {active} /></span>
</button>
