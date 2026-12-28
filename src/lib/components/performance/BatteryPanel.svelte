<script lang="ts">
  import type { PowerSourceType } from '../../models/types';
  import { systemMetricsStore } from '../../stores/systemMetrics.svelte';
  import {
    batteryChargeStateLabel,
    batteryPresenceLabel,
    formatRemainingTime,
  } from '../../utils/systemReadings';
  import { formatTimeAgo } from '../../utils/format';
  import BatteryIndicator from '../metrics/BatteryIndicator.svelte';
  import LoadingState from '../LoadingState.svelte';
  import AnimatedValue from '../AnimatedValue.svelte';
  import EmptyState from '../EmptyState.svelte';
  import InlineNotice from '../InlineNotice.svelte';

  /** The backend's tri-state power source, in the platform's own words. */
  const POWER_SOURCE_LABELS: Record<PowerSourceType, string> = {
    ac: 'AC power',
    battery: 'Battery',
    unknown: 'Not reported',
  };

  let battery = $derived(systemMetricsStore.battery);
  let percent = $derived(battery?.percent ?? null);
  // Absent, zero, and "unlimited" all stay absent: only a real estimate is shown.
  let remaining = $derived(formatRemainingTime(battery?.time_remaining_seconds ?? null));
  let sampledAgo = $derived(
    battery?.sampled_at != null ? formatTimeAgo(Math.floor(battery.sampled_at / 1000)) : null
  );
</script>

<div class="space-y-5">
  {#if systemMetricsStore.batteryError}
    <InlineNotice
      variant="destructive"
      title="Couldn’t read the battery"
      message={systemMetricsStore.batteryError}
      onDismiss={() => (systemMetricsStore.batteryError = null)}
    />
  {/if}

  {#if !battery}
    <LoadingState message="Reading the battery…" />
  {:else if battery.presence === 'absent'}
    <EmptyState
      title="No battery"
      description="This machine reports no internal battery."
    />
  {:else if battery.presence === 'unavailable'}
    <EmptyState
      title={batteryPresenceLabel('unavailable')}
      description={battery.reason ?? 'The platform did not return a battery reading.'}
    />
  {:else}
    <div class="flex min-h-10 flex-wrap items-center gap-x-3">
      {#if percent != null}
        <span class="text-display tabular-nums"><AnimatedValue value={String(Math.round(percent))} class="min-w-[2ch]" />%</span>
      {:else}
        <span class="text-title text-muted-foreground">Charge level unavailable</span>
      {/if}
      <BatteryIndicator percent={percent} chargeState={battery.charge_state} />
      <span class="text-muted-foreground">{batteryChargeStateLabel(battery.charge_state)}</span>
    </div>
    <dl class="rows border-y border-border">
      <div class="row justify-between"><dt>Battery</dt><dd class="text-muted-foreground">{batteryPresenceLabel(battery.presence)}</dd></div>
      <div class="row justify-between"><dt>Power source</dt><dd class="text-muted-foreground">{POWER_SOURCE_LABELS[battery.power_source]}</dd></div>
      {#if remaining}
        <!-- An estimate is attributed to the platform that produced it. -->
        <div class="row justify-between"><dt>Platform estimate</dt><dd class="text-muted-foreground">{remaining}</dd></div>
      {/if}
      <div class="row justify-between"><dt>Last reading</dt><dd class="text-muted-foreground">{sampledAgo ?? 'Not reported'}</dd></div>
    </dl>
  {/if}
</div>
