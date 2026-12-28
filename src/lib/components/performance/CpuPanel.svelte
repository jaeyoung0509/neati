<script lang="ts">
  import type { CpuSampleState } from '../../models/types';
  import { systemMetricsStore } from '../../stores/systemMetrics.svelte';
  import { cpuStateDescription, cpuStateLabel } from '../../utils/systemReadings';
  import { formatTimeAgo } from '../../utils/format';
  import MetricSparkline from '../metrics/MetricSparkline.svelte';
  import AnimatedValue from '../AnimatedValue.svelte';
  import InlineNotice from '../InlineNotice.svelte';

  let cpu = $derived(systemMetricsStore.cpu);
  let history = $derived(systemMetricsStore.cpuHistory);

  /**
   * A missing reading with a failed probe is a failure, not a warm-up; every
   * other absent value is the backend's own warm-up state.
   */
  let readingState = $derived<CpuSampleState>(
    cpu?.state ?? (systemMetricsStore.cpuError ? 'failed' : 'warmup')
  );
  let percent = $derived(cpu?.usage_percent ?? null);
  let stateLabel = $derived(cpuStateLabel(readingState));
  let stateNote = $derived(cpuStateDescription(readingState, cpu?.reason ?? null));
  let sampledAgo = $derived(
    cpu?.sampled_at != null ? formatTimeAgo(Math.floor(cpu.sampled_at / 1000)) : null
  );
  let samplingWindow = $derived(
    cpu?.sample_interval_ms != null ? `${(cpu.sample_interval_ms / 1000).toFixed(1)} s` : 'Not measured yet'
  );
</script>

<div class="space-y-5">
  {#if systemMetricsStore.cpuError}
    <InlineNotice
      variant="destructive"
      title="Couldn’t read the processor"
      message={systemMetricsStore.cpuError}
      onDismiss={() => (systemMetricsStore.cpuError = null)}
    />
  {/if}

  <div>
    <div class="flex min-h-10 flex-wrap items-baseline gap-x-3">
      {#if percent != null}
        <!-- The value is only ever a measured pair of readings; the state stays beside it. -->
        <span class="text-display tabular-nums"><AnimatedValue value={percent.toFixed(1)} class="min-w-[3ch]" />%</span>
        <span class="text-muted-foreground">of the processor is busy{readingState === 'fresh' ? '' : ` · ${stateLabel}`}</span>
      {:else}
        <span class="text-title text-muted-foreground">{stateLabel}</span>
      {/if}
    </div>
    {#if readingState !== 'fresh'}<p class="mt-1 text-meta text-muted-foreground">{stateNote}</p>{/if}
  </div>

  <div>
    <MetricSparkline samples={history} endAt={systemMetricsStore.cpuHistoryEndAt} />
    <p class="mt-1.5 flex justify-between gap-3 text-caption text-muted-foreground">
      <span>Last 2m 30s. Gaps show periods without a recorded reading.</span>
      <span class="tabular-nums">{history.length} {history.length === 1 ? 'sample' : 'samples'}</span>
    </p>
  </div>

  <dl class="rows border-y border-border">
    {#each [['Logical cores', cpu ? String(cpu.cores) : '—'], ['Sampling window', samplingWindow], ['Last reading', sampledAgo ?? 'No reading yet']] as [name, value] (name)}
      <div class="row justify-between"><dt>{name}</dt><dd class="tabular-nums text-muted-foreground">{value}</dd></div>
    {/each}
  </dl>
  <p class="text-meta text-muted-foreground">The share covers all logical cores over one sampling window, so it is not the sum of per-process values.</p>
</div>
