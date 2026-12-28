<script lang="ts">
  import { projectCleanupStore } from '../../lib/stores/projectCleanup.svelte';
  import { onMount } from 'svelte';
  import { settingsStore } from '../../lib/stores/settings.svelte';
  import { scanStore } from '../../lib/stores/scan.svelte';
  import { memoryStore } from '../../lib/stores/memory.svelte';
  import { systemMetricsStore } from '../../lib/stores/systemMetrics.svelte';
  import { awakeStore } from '../../lib/stores/awake.svelte';
  import { platformCapabilitiesStore } from '../../lib/stores/platformCapabilities.svelte';
  import { formatBytes, formatTimeAgo } from '../../lib/utils/format';
  import { awakeSessionLabel, awakeSessionRemaining } from '../../lib/utils/awake';
  import { observeWhileVisible } from '../../lib/utils/visiblePolling';
  import { cleanupSummaryState, scanCompletionNotice } from '../../lib/utils/cleanupSummary';
  import {
    memoryPressureLabel,
  } from '../../lib/utils/systemReadings';
  import PageHeader from '../../lib/components/PageHeader.svelte';
  import LoadingIndicator from '../../lib/components/LoadingIndicator.svelte';
  import LoadingActionContent from '../../lib/components/LoadingActionContent.svelte';
  import Button from '../../lib/components/Button.svelte';
  import ProgressBar from '../../lib/components/ProgressBar.svelte';
  import EmptyState from '../../lib/components/EmptyState.svelte';
  import MetricTile from '../../lib/components/metrics/MetricTile.svelte';
  import MetricSparkline from '../../lib/components/metrics/MetricSparkline.svelte';
  import AnimatedValue from '../../lib/components/AnimatedValue.svelte';
  import { Moon, RefreshCw } from '@lucide/svelte';

  interface Props {
    onNavigateTab?: (tab: string) => void;
  }

  let { onNavigateTab }: Props = $props();

  let refreshing = $state(false);
  let disk = $derived(memoryStore.disk);

  async function refreshReadings() {
    if (refreshing) return;
    refreshing = true;
    try {
      await Promise.all([systemMetricsStore.refresh(), memoryStore.refresh()]);
    } finally { refreshing = false; }
  }


  let settings = $derived(settingsStore.settings);
  // Clean covers application and tool caches. Project build output is found
  // only in saved project folders, so say so while none is saved (#486).
  let projectFoldersUnscanned = $derived(
    settingsStore.hasLoaded && (settings.project_folders ?? []).length === 0
  );
  let scan = $derived(scanStore.lastScan);
  let memory = $derived(memoryStore.memory);
  let cpu = $derived(systemMetricsStore.cpu);
  let awake = $derived(awakeStore.state);
  let now = $state(Date.now());
  let awakeRemaining = $derived(awakeSessionRemaining(awake, now));

  let cleanupAvailable = $derived(platformCapabilitiesStore.isAvailable('cleanup'));
  let memoryAvailable = $derived(platformCapabilitiesStore.isInspectable('memory_metrics'));
  let cpuAvailable = $derived(platformCapabilitiesStore.isInspectable('cpu_metrics'));
  let batteryCapability = $derived(platformCapabilitiesStore.feature('battery_metrics'));
  let awakeAvailable = $derived(platformCapabilitiesStore.isAvailable('keep_awake'));

  let quickCleanableBytes = $derived(
    cleanupAvailable && scan ? scanStore.quickCleanableBytes(settings) : 0
  );
  // One Clean removes both, so Home counts both (#579).
  let projectReadyBytes = $derived(cleanupAvailable ? projectCleanupStore.selectedBytes : 0);
  let readyBytes = $derived(quickCleanableBytes + projectReadyBytes);
  let scannedAgo = $derived(scan ? formatTimeAgo(scan.finished_at) : null);
  let cleanupState = $derived(cleanupSummaryState({
    available: cleanupAvailable,
    hasScan: !!scan,
    scanning: scanStore.isScanning,
    cleaning: scanStore.isCleaning,
    freshness: scanStore.freshness,
    discovery: scanStore.discovery,
    cleanableBytes: quickCleanableBytes,
  }));
  let cleanupBusy = $derived(
    cleanupState === 'scanning' || cleanupState === 'refreshing' || cleanupState === 'cleaning'
  );
  /**
   * The one action of Home (#548): review what can be cleaned, or get a scan
   * when there is nothing current to review.
   */
  let cleanupAction = $derived.by((): { label: string; run: () => void } => {
    const open = () => onNavigateTab?.('storage');
    if (cleanupState === 'cleaning') return { label: 'View cleanup', run: open };
    if (cleanupBusy) return { label: 'View scan', run: open };
    if (cleanupState === 'ready' || (cleanupState === 'partial' && readyBytes > 0)) {
      return { label: 'Review and clean', run: open };
    }
    // A paused scan can continue from Clean; starting over here would drop it.
    if (['unknown', 'stale', 'failed', 'stopped'].includes(cleanupState)) {
      return { label: cleanupState === 'unknown' ? 'Scan storage' : 'Scan again', run: () => void scanStore.runScan() };
    }
    return { label: 'Open Clean', run: open };
  });

  let hasReadyAmount = $derived(
    cleanupState === 'ready' || cleanupState === 'clean' || (cleanupState === 'partial' && readyBytes > 0)
  );
  // The estimate is part of what is in use, and only a current one is drawn.
  let diskReadyBytes = $derived(disk && hasReadyAmount && !cleanupBusy
    ? Math.min(readyBytes, Math.max(0, disk.total_bytes - disk.available_bytes)) : 0);
  let keptBytes = $derived(disk ? Math.max(0, disk.total_bytes - disk.available_bytes - diskReadyBytes) : 0);

  let cleanupValue = $derived.by(() => {
    switch (cleanupState) {
      case 'unavailable': return 'Unavailable';
      case 'unknown':
      case 'stale': return 'Scan needed';
      case 'failed': return 'Scan failed';
      case 'paused': return 'Scan incomplete';
      case 'stopped': return 'Scan stopped';
      case 'partial': return readyBytes > 0 ? formatBytes(readyBytes) : 'Partial scan';
      case 'ready':
      case 'clean': return formatBytes(readyBytes);
      default: return '';
    }
  });

  let cleanupDetail = $derived.by(() => {
    switch (cleanupState) {
      case 'unavailable': return platformCapabilitiesStore.feature('cleanup')?.reason ?? 'Cleanup is not available here.';
      case 'unknown': return 'No storage inventory has been measured yet.';
      case 'stale': return 'The last scan is out of date.';
      case 'failed': return 'Scan could not finish. Open Clean for details.';
      case 'paused':
      case 'stopped': return scanCompletionNotice(scanStore.discovery) ?? '';
      case 'partial': return readyBytes > 0
        ? 'Some locations weren’t checked, so there may be more.'
        : 'Some locations weren’t checked.';
      case 'ready': return 'Safe development and app caches neati can reclaim.';
      case 'clean': return 'Nothing verifiably cleanable in the last measured inventory.';
      default: return '';
    }
  });

  let cpuFreshness = $derived(
    cpu?.sampled_at != null ? formatTimeAgo(Math.floor(cpu.sampled_at / 1000)) : null
  );
  let memoryFreshness = $derived(
    memory?.timestamp != null ? formatTimeAgo(memory.timestamp) : null
  );


  /**
   * Overview composes the existing stores. It never mounts a full route to
   * collect data, and it releases the shared CPU/battery poller as soon as the
   * window is hidden.
   */
  onMount(() => {
    let stopFreshness: (() => void) | undefined;
    let polling = false;
    // Saved project folders feed one-button Clean (#494); scan them once.
    if (projectCleanupStore.needsRefresh && projectCleanupStore.hasSavedFolders) {
      void projectCleanupStore.refresh();
    }

    if (cleanupAvailable) {
      stopFreshness = scanStore.observeFreshness();
      void scanStore.init();
    }
    if (memoryAvailable) void memoryStore.refresh();
    // A timed session counts down and ends while Home is open (#549).
    const stopAwake = awakeAvailable
      ? observeWhileVisible(() => { now = Date.now(); void awakeStore.refresh(); }, 30_000)
      : undefined;

    const startMetrics = () => {
      if (polling) return;
      if (!cpuAvailable && !batteryCapability && !memoryAvailable) return;
      polling = true;
      systemMetricsStore.startPolling(2500);
      if (memoryAvailable) memoryStore.startPolling(2500);
    };
    const stopMetrics = () => {
      if (!polling) return;
      polling = false;
      systemMetricsStore.stopPolling();
      if (memoryAvailable) memoryStore.stopPolling();
    };

    const onVisibilityChange = () => {
      if (document.visibilityState === 'hidden') stopMetrics();
      else startMetrics();
    };

    if (document.visibilityState !== 'hidden') startMetrics();
    document.addEventListener('visibilitychange', onVisibilityChange);

    return () => {
      document.removeEventListener('visibilitychange', onVisibilityChange);
      stopMetrics();
      stopFreshness?.();
      stopAwake?.();
    };
  });
</script>

<div class="space-y-4">
  <PageHeader
    title="Overview"
  >
    {#snippet actions()}
      <Button
        variant="outline"
        size="sm"
        class="gap-1.5"
        aria-label="Refresh system readings"
        disabled={refreshing}
        onclick={() => void refreshReadings()}
      >
        <LoadingActionContent busy={refreshing} busyLabel="Refreshing…">
          <RefreshCw size={14} aria-hidden="true" /><span>Refresh</span>
        </LoadingActionContent>
      </Button>
    {/snippet}
  </PageHeader>

  <!-- One question, one picture, one action: how full is this Mac, and how
       much of that can go. -->
  <section class="surface p-6" aria-label="Cleanup summary">
    <div class="flex flex-wrap items-end justify-between gap-x-6 gap-y-4">
      <div class="min-w-0">
        <div class="flex items-center gap-2">
          <span class="text-meta font-medium text-muted-foreground">Ready to clean</span>
          {#if scannedAgo && !cleanupBusy && cleanupState !== 'stale' && cleanupState !== 'failed'}
            <span class="text-meta text-muted-foreground/80">Scanned {scannedAgo.toLowerCase()}</span>
          {/if}
        </div>
        {#if cleanupBusy}
          <p class="mt-2 flex min-h-14 items-center gap-2 text-body font-medium text-foreground" role="status" aria-live="polite">
            <LoadingIndicator size="sm" word={cleanupState === 'cleaning' ? 'cleaning' : 'scanning'} class="text-primary" />
            <span class="min-w-0">{cleanupState === 'cleaning' ? 'Cleaning safe caches…' : scanStore.isRefreshingAfterClean ? 'Checking storage after cleanup…' : 'Checking storage…'}</span>
          </p>
        {:else}
          <p class="mt-2 {hasReadyAmount ? 'headline-value' : 'text-title font-semibold'} tabular-nums text-foreground"><AnimatedValue value={cleanupValue} /></p>
        {/if}
      </div>
      <div class="flex flex-wrap items-center gap-1">
        <Button variant="ghost" size="md" disabled={!memoryAvailable} onclick={() => onNavigateTab?.('memory')}>
          Running apps…
        </Button>
        <Button variant="primary" size="md" disabled={!cleanupAvailable} onclick={cleanupAction.run}>
          {cleanupAction.label}
        </Button>
      </div>
    </div>

    {#if disk && disk.total_bytes > 0}
      <button
        type="button"
        class="group mt-6 block w-full rounded-lg text-left focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-4 focus-visible:ring-offset-card"
        aria-label={`Disk, ${Math.round(disk.percent_used ?? 0)}% used, ${formatBytes(disk.available_bytes)} free of ${formatBytes(disk.total_bytes)}, Open disk details`}
        onclick={() => onNavigateTab?.('disks')}
      >
        <span class="gauge-groove" aria-hidden="true">
          <span class="gauge-solid share-off" style="flex-grow: {keptBytes}"></span>
          {#if diskReadyBytes > 0}<span class="gauge-solid share-1" style="flex-grow: {diskReadyBytes}"></span>{/if}
          <span class="disk-room" style="flex-grow: {disk.available_bytes}"></span>
        </span>
        <span class="mt-3 flex flex-wrap items-center gap-x-5 gap-y-1 text-meta text-muted-foreground" aria-hidden="true">
          <span class="disk-key"><i class="share-off"></i>In use <b>{formatBytes(keptBytes)}</b></span>
          {#if diskReadyBytes > 0}<span class="disk-key"><i class="share-1"></i>Can be cleaned <b>{formatBytes(diskReadyBytes)}</b></span>{/if}
          <span class="disk-key"><i class="disk-empty"></i>Free <b>{formatBytes(disk.available_bytes)}</b></span>
          <span class="ml-auto transition-ui group-hover:text-foreground">{formatBytes(disk.total_bytes)} disk</span>
        </span>
      </button>
    {/if}

    {#if !cleanupBusy || projectFoldersUnscanned || projectCleanupStore.phase === 'scanning'}
      <div class="mt-4 flex flex-wrap items-center gap-x-4 gap-y-1 text-meta text-muted-foreground">
        {#if !cleanupBusy}<p class="break-words">{cleanupDetail}</p>{/if}
        {#if !cleanupBusy && projectReadyBytes > 0}
          <p>Includes <span class="font-medium tabular-nums text-foreground">{formatBytes(projectReadyBytes)}</span> of build output in your projects.</p>
        {/if}
        {#if !projectFoldersUnscanned && projectCleanupStore.phase === 'scanning'}
          <p class="flex items-center gap-1.5" role="status">
            <LoadingIndicator size="xs" word="scanning" class="text-primary" />
            Checking project folders…
          </p>
        {/if}
        {#if projectFoldersUnscanned && !cleanupBusy}
          <p class="flex flex-wrap items-center gap-x-1">
            Build output in your projects isn’t counted yet.
            <Button variant="ghost" size="xs" class="underline underline-offset-2" onclick={() => onNavigateTab?.('developer-artifacts')}>Add a projects folder</Button>
          </p>
        {/if}
      </div>
    {/if}
  </section>

  <!-- What this Mac is doing now. -->
  <section class="grid gap-4 sm:grid-cols-3" aria-label="System readings">
    <MetricTile
      label="CPU"
      value={cpu?.usage_percent != null ? `${Math.round(cpu.usage_percent)}%` : '—'}
      valueClass={cpu?.usage_percent != null ? 'text-foreground' : 'text-muted-foreground'}
      freshness={cpuFreshness}
      detail={cpu && cpu.state !== 'fresh'
        ? cpu.state === 'stale'
          ? 'Last measured reading; sampling is paused.'
          : cpu.state === 'warmup'
            ? 'Waiting for a second reading.'
            : cpu.reason ?? 'CPU readings are not available on this platform.'
        : cpu
          ? `All ${cpu.cores} logical cores over ${(cpu.sample_interval_ms ?? 0) / 1000}s`
          : 'No CPU reading yet.'}
      actionLabel="Open Performance CPU detail"
      onclick={() => onNavigateTab?.('cpu')}
    >
      {#snippet visual()}
        {#if systemMetricsStore.cpuHistory.length > 0}
          <MetricSparkline samples={systemMetricsStore.cpuHistory} endAt={systemMetricsStore.cpuHistoryEndAt} compact />
        {:else}
          <span class="text-caption text-muted-foreground">No history recorded yet</span>
        {/if}
      {/snippet}
    </MetricTile>

    <MetricTile
      label="Memory"
      value={memory ? formatBytes(memory.used_bytes) : '—'}
      tone={memory?.pressure === 'critical' ? 'critical' : memory?.pressure === 'warning' ? 'warning' : 'default'}
      freshness={memoryFreshness}
      detail={memory
        ? `${formatBytes(memory.total_bytes)} total${memory.swap_used_bytes > 0 ? ` · ${formatBytes(memory.swap_used_bytes)} swap` : ''}`
        : memoryStore.error ?? (memoryAvailable ? 'Reading memory…' : platformCapabilitiesStore.feature('memory_metrics')?.reason ?? 'Memory readings are not available on this platform.')}
      actionLabel="Open Performance memory detail"
      onclick={() => onNavigateTab?.('memory')}
    >
      {#snippet visual()}
        {#if memory && memory.total_bytes > 0}
          <span class="flex w-full flex-col gap-1.5">
            <span class="memory-pressure text-caption font-medium {memory.pressure === 'critical' ? 'text-destructive' : memory.pressure === 'warning' ? 'text-warning' : 'text-muted-foreground'}">
              <span class="memory-pressure-dot" aria-hidden="true"></span>
              {`${memoryPressureLabel(memory.pressure)} pressure`}
            </span>
            <ProgressBar
              value={(memory.used_bytes / memory.total_bytes) * 100}
              height="h-2.5"
              color={memory.pressure === 'critical' ? 'bg-destructive' : memory.pressure === 'warning' ? 'bg-warning' : 'bg-primary'}
            />
          </span>
        {/if}
      {/snippet}
    </MetricTile>

    <div class="surface flex min-w-0 flex-col gap-2 p-5" role="group" aria-label="Keep Awake">
      <div class="flex items-center justify-between gap-2">
        <span class="text-meta font-medium text-muted-foreground">Keep Awake</span>
        <Moon size={14} class="text-muted-foreground" aria-hidden="true" />
      </div>
      <p class="min-h-8 text-title font-semibold tracking-[-0.025em] text-foreground">{awakeAvailable && awake.is_active ? 'On' : 'Off'}</p>
      <p class="min-w-0 text-meta text-muted-foreground">
          {#if !awakeAvailable}
            {platformCapabilitiesStore.feature('keep_awake')?.reason ?? 'Keep Awake is unavailable on this platform.'}
          {:else if awake.is_active}
            {awakeSessionLabel(awake)}{awakeRemaining ? ` · ${awakeRemaining}` : ''}
          {:else}
            {awake.active_rules_count === 0 ? 'No rules enabled; sleep is allowed.' : `${awake.active_rules_count} ${awake.active_rules_count === 1 ? 'rule' : 'rules'} on; nothing matches now.`}
          {/if}
      </p>
      <div class="mt-auto flex items-center gap-1 pt-1">
      {#if awakeAvailable && awake.is_active}
        <Button variant="secondary" size="sm" disabled={awakeStore.isLoading} aria-busy={awakeStore.pending?.kind === 'stop-manual'} onclick={() => void awakeStore.disableManual()} aria-label="Stop keeping this Mac awake">
          <LoadingActionContent busy={awakeStore.pending?.kind === 'stop-manual'} busyLabel="Stopping…"><span>Stop</span></LoadingActionContent>
        </Button>
      {:else}
        <Button
          variant="secondary"
          size="sm"
          disabled={!awakeAvailable || awakeStore.isLoading}
          aria-busy={awakeStore.pending?.kind === 'manual'}
          onclick={() => void awakeStore.setManual(3600, 'prevent_system_sleep').catch(() => undefined)}
          aria-label="Keep this Mac awake for one hour"
        >
          <LoadingActionContent busy={awakeStore.pending?.kind === 'manual'} busyLabel="Starting…"><span>Keep awake 1 h</span></LoadingActionContent>
        </Button>
      {/if}
        <Button variant="ghost" size="sm" onclick={() => onNavigateTab?.('awake')} aria-label="Open Keep Awake">
          <span>Rules</span>
        </Button>
      </div>
    </div>
  </section>

  {#if !cleanupAvailable && !memoryAvailable && !awakeAvailable}
    <EmptyState
      title="No platform adapters are available"
      description="This platform has no implementing adapter for the inspected features, so Overview reports nothing instead of an empty success."
    />
  {/if}
</div>

<style>
  /* Free space is the empty end of the groove (#579). */
  .disk-room { flex-basis: 0; transition: flex-grow var(--duration-overlay) var(--ease-out-cubic); }
  .disk-key { display: inline-flex; align-items: center; gap: 6px; }
  .disk-key i { width: 9px; height: 9px; border-radius: 50%; background: var(--share); }
  .disk-key .share-off { box-shadow: 0 0 0 0.5px hsl(var(--foreground) / 0.2), 0 1px 2px hsl(var(--foreground) / 0.25); }
  .disk-key .disk-empty { background: hsl(var(--foreground) / 0.12); }
  .disk-key b { font-weight: 500; font-variant-numeric: tabular-nums; color: hsl(var(--foreground)); }
</style>
