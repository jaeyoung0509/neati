<script lang="ts">
  import { onMount } from 'svelte';
  import { ChevronRight, RotateCw } from '@lucide/svelte';
  import { CleanFlow } from '../../lib/stores/cleanFlow.svelte';
  import { awakeStore } from '../../lib/stores/awake.svelte';
  import { diskGrowthStore } from '../../lib/stores/diskGrowth.svelte';
  import { memoryStore } from '../../lib/stores/memory.svelte';
  import { platformCapabilitiesStore } from '../../lib/stores/platformCapabilities.svelte';
  import { platformContextStore } from '../../lib/stores/platformContext.svelte';
  import { projectCleanupStore } from '../../lib/stores/projectCleanup.svelte';
  import { scanStore } from '../../lib/stores/scan.svelte';
  import { settingsStore } from '../../lib/stores/settings.svelte';
  import { systemMetricsStore } from '../../lib/stores/systemMetrics.svelte';
  import { usageStore } from '../../lib/stores/usage.svelte';
  import { worktreeStore } from '../../lib/stores/worktrees.svelte';
  import { awakeSessionLabel, awakeSessionRemaining } from '../../lib/utils/awake';
  import { cleanupAvailability } from '../../lib/utils/cleanup';
  import { cleanupSummaryState, scanCompletionNotice } from '../../lib/utils/cleanupSummary';
  import type { CrewName } from '../../lib/utils/crew';
  import { growthHeadline } from '../../lib/utils/diskGrowth';
  import { formatBytes } from '../../lib/utils/format';
  import { memoryPressureLabel } from '../../lib/utils/systemReadings';
  import { usageHeadline } from '../../lib/utils/usageAccounts';
  import { observeWhileVisible } from '../../lib/utils/visiblePolling';
  import AgentConnectDialog from '../../lib/components/agents/AgentConnectDialog.svelte';
  import AgentConnectOffer from '../../lib/components/agents/AgentConnectOffer.svelte';
  import AgentWaits from '../../lib/components/agents/AgentWaits.svelte';
  import AnimatedValue from '../../lib/components/AnimatedValue.svelte';
  import Button from '../../lib/components/Button.svelte';
  import CrewHead from '../../lib/components/CrewHead.svelte';
  import CrewMember from '../../lib/components/CrewMember.svelte';
  import EmptyState from '../../lib/components/EmptyState.svelte';
  import FloatBar from '../../lib/components/FloatBar.svelte';
  import InlineNotice from '../../lib/components/InlineNotice.svelte';
  import LoadingActionContent from '../../lib/components/LoadingActionContent.svelte';
  import ProjectCleanReceipt from '../../lib/components/ProjectCleanReceipt.svelte';
  import TickGauge from '../../lib/components/TickGauge.svelte';
  import CleanFlowDialogs from '../../lib/components/clean/CleanFlowDialogs.svelte';
  import CleanRunStatus from '../../lib/components/clean/CleanRunStatus.svelte';
  import CleanScene from '../../lib/components/clean/CleanScene.svelte';
  import HeldByAppsRow from '../../lib/components/clean/HeldByAppsRow.svelte';
  import ProjectFolderChoice from '../../lib/components/clean/ProjectFolderChoice.svelte';
  import ProjectFolderOffer from '../../lib/components/projects/ProjectFolderOffer.svelte';

  /**
   * Home (#579): how much room this Mac has, what each crew member found, and
   * the one button that cleans caches and project build output together.
   */
  interface Props {
    onNavigateTab?: (tab: string) => void;
  }

  let { onNavigateTab }: Props = $props();

  const regionId = $props.id();
  const flow = new CleanFlow('everything');

  let settings = $derived(settingsStore.settings);
  // Project build output is found only in saved project folders, so say so
  // while none is saved (#486).
  let projectFoldersUnscanned = $derived(
    settingsStore.hasLoaded && (settings.project_folders ?? []).length === 0
  );
  let scan = $derived(scanStore.lastScan);
  let disk = $derived(memoryStore.disk);
  let memory = $derived(memoryStore.memory);
  let cpu = $derived(systemMetricsStore.cpu);
  let awake = $derived(awakeStore.state);
  let now = $state(Date.now());
  let awakeRemaining = $derived(awakeSessionRemaining(awake, now));

  let cleanupAvailable = $derived(platformCapabilitiesStore.isAvailable('cleanup'));
  let memoryAvailable = $derived(platformCapabilitiesStore.isInspectable('memory_metrics'));
  let cpuAvailable = $derived(platformCapabilitiesStore.isInspectable('cpu_metrics'));
  let batteryCapability = $derived(platformCapabilitiesStore.feature('battery_metrics'));
  let appsAvailable = $derived(platformCapabilitiesStore.isAvailable('app_uninstall'));
  let shareAvailable = $derived(platformCapabilitiesStore.isAvailable('file_share'));
  let agentsAvailable = $derived(platformCapabilitiesStore.isAvailable('ai_integrations'));
  let awakeAvailable = $derived(platformCapabilitiesStore.isAvailable('keep_awake'));

  // The number on the button is what the button removes: the current choice.
  let cacheBytes = $derived(cleanupAvailable && scan ? scanStore.reclaimableBytes : 0);
  let projectBytes = $derived(cleanupAvailable ? projectCleanupStore.selectedBytes : 0);
  let readyBytes = $derived(cacheBytes + projectBytes);
  let working = $derived(flow.isWorking || scanStore.isRefreshingAfterClean);

  let cleanupState = $derived(cleanupSummaryState({
    available: cleanupAvailable,
    hasScan: !!scan,
    scanning: scanStore.isScanning,
    cleaning: scanStore.isCleaning,
    freshness: scanStore.freshness,
    discovery: scanStore.discovery,
    cleanableBytes: cacheBytes,
  }));
  let cachesKnown = $derived(['ready', 'clean', 'partial'].includes(cleanupState));
  // Space an open browser or editor still uses is the largest part on many Macs (#601).
  let heldBytes = $derived(cachesKnown && scanStore.canClean ? cleanupAvailability(flow.items).running : 0);
  let needsScan = $derived(['unknown', 'stale', 'failed', 'stopped'].includes(cleanupState));

  let foundDetail = $derived.by(() => {
    switch (cleanupState) {
      case 'unavailable': return platformCapabilitiesStore.feature('cleanup')?.reason ?? 'Cleanup is not available here.';
      case 'unknown': return 'Your crew hasn’t looked around yet.';
      case 'stale': return 'The last look around is out of date.';
      case 'failed': return 'The last scan could not finish.';
      case 'paused':
      case 'stopped': return scanCompletionNotice(scanStore.discovery) ?? '';
      case 'scanning':
      case 'refreshing': return 'Your crew is looking around. Nothing is deleted while it looks.';
      default: return readyBytes > 0 ? null : 'Your crew found nothing to clean.';
    }
  });

  interface Line { who: CrewName; route: string; text: string; amount?: string; working?: boolean }
  let lines = $derived.by((): Line[] => {
    const finished = worktreeStore.finished.length;
    const cacheText = cleanupState === 'scanning' || cleanupState === 'refreshing' ? 'Looking for old caches…'
      : cleanupState === 'paused' ? 'The scan isn’t finished'
      : !cachesKnown ? 'Caches haven’t been checked'
      : cacheBytes > 0 ? 'Old caches your tools can download again' : 'No old caches';
    const projectText = projectFoldersUnscanned || projectCleanupStore.phase === 'idle' ? 'Projects haven’t been checked'
      : projectCleanupStore.phase === 'scanning' ? projectCleanupStore.activity || 'Checking your project folders…'
      : projectCleanupStore.phase === 'error' ? 'Project folders could not be checked'
      : projectBytes > 0 ? 'Build output from your projects' : 'No build output to clear';
    const treeText = worktreeStore.phase === 'scanning' ? 'Checking your worktrees…'
      : !worktreeStore.inventory ? 'Look for finished worktrees'
      : finished > 0 ? `${finished} finished ${finished === 1 ? 'worktree' : 'worktrees'} to clear away` : 'No finished worktrees';
    return [
      { who: 'dusty', route: 'storage', text: cacheText, amount: cachesKnown && cacheBytes > 0 ? formatBytes(cacheBytes) : undefined, working: scanStore.isScanning },
      { who: 'bricks', route: 'developer-artifacts', text: projectText, amount: projectBytes > 0 ? formatBytes(projectBytes) : undefined, working: projectCleanupStore.phase === 'scanning' },
      { who: 'twig', route: 'worktrees', text: treeText, amount: finished > 0 ? formatBytes(worktreeStore.finished.reduce((sum, item) => sum + item.allocated_bytes, 0)) : undefined, working: worktreeStore.phase === 'scanning' },
      { who: 'tally', route: 'projects', text: usageHeadline(usageStore.snapshot?.providers ?? [], now).title },
    ];
  });
  let grew = $derived(growthHeadline(diskGrowthStore.growth));
  $effect(() => {
    if (cleanupAvailable) void diskGrowthStore.load(scan?.scan_id ?? null);
  });

  let pointed = $state<CrewName | null>(null);

  let memoryPercent = $derived(memory && memory.total_bytes > 0 ? (memory.used_bytes / memory.total_bytes) * 100 : null);

  /**
   * Home composes the existing stores. It never mounts a full route to
   * collect data, and it releases the shared CPU/battery poller as soon as the
   * window is hidden.
   */
  onMount(() => {
    void platformContextStore.load();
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
    const stopAwake = observeWhileVisible(() => { now = Date.now(); if (awakeAvailable) void awakeStore.refresh(); }, 30_000);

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
      stopAwake();
      flow.dispose();
    };
  });
</script>

{#snippet scene()}<CleanScene {flow} />{/snippet}

<div id={regionId} role="region" aria-label="Home" tabindex="-1" class="outline-none">
  <CrewHead crew={['dusty', 'bricks', 'twig', 'tally']} scene={working ? scene : undefined}>
    {#snippet title()}
      {#if working}<AnimatedValue value={formatBytes(scanStore.cleanProgress.clearedBytes)} /> cleaned up
      {:else if disk}<AnimatedValue intro value={formatBytes(disk.available_bytes)} /> free
      {:else}Home{/if}
    {/snippet}
    {#snippet detail()}
      {#if working}<CleanRunStatus />
      {:else if foundDetail}<p>{foundDetail}</p>
      {:else}<p>Your crew found <span class="tabular-nums text-foreground">{formatBytes(readyBytes)}</span> more.{#if cleanupState === 'partial'}{' '}Some locations weren’t checked, so there may be more.{/if}</p>{/if}
      {#if grew && !working}<p><button type="button" class="link text-left text-muted-foreground" onclick={() => onNavigateTab?.('disks')}>{grew}</button></p>{/if}
    {/snippet}
    {#snippet tools()}
      {#if cleanupAvailable}
        <Button
          variant="ghost"
          size="sm"
          class="gap-1.5"
          motion="paint"
          id="home-scan-button"
          disabled={scanStore.isScanning || working}
          onclick={() => { void scanStore.runScan(); void projectCleanupStore.refresh(); }}
        >
          <LoadingActionContent busy={scanStore.isScanning} busyLabel="Scanning…" word="scanning">
            <RotateCw size={14} strokeWidth={1.6} aria-hidden="true" /><span>{scan ? 'Scan again' : 'Scan'}</span>
          </LoadingActionContent>
        </Button>
      {/if}
    {/snippet}
  </CrewHead>

  <div class="space-y-7">
    {#if scanStore.error && !working}
      <InlineNotice variant="destructive" message={scanStore.error} />
    {/if}
    {#if flow.projectOutcome && !flow.showResult && projectCleanupStore.phase !== 'cleaning'}
      <ProjectCleanReceipt outcome={flow.projectOutcome} />
    {/if}

    {#if agentsAvailable && !working}<AgentWaits {now} />{/if}

    <section class="rows rise border-y border-border" aria-label="What your crew found">
      {#each lines as line (line.who)}
        <button
          type="button"
          class="row group w-full gap-3.5 rounded-lg py-2 text-left focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
          onclick={() => onNavigateTab?.(line.route)}
          onpointerenter={() => (pointed = line.who)}
          onpointerleave={() => (pointed = null)}
        >
          <CrewMember who={line.who} size={46} active={pointed === line.who || !!line.working} motion={pointed === line.who || line.working ? 'work' : 'idle'} />
          <span class="min-w-0 flex-1 truncate text-body">{line.text}</span>
          {#if line.amount}<span class="shrink-0 text-body tabular-nums"><AnimatedValue value={line.amount} /></span>{/if}
          <ChevronRight size={16} strokeWidth={1.6} class="shrink-0 text-muted-foreground transition-transform duration-fast group-hover:translate-x-0.5" aria-hidden="true" />
        </button>
      {/each}
    </section>

    {#if !working && (projectFoldersUnscanned || heldBytes > 0 || appsAvailable || agentsAvailable)}
      <section class="rows text-body" aria-label="More room">
        {#if projectFoldersUnscanned}<ProjectFolderOffer onChoose={() => onNavigateTab?.('developer-artifacts')} />{/if}
        {#if agentsAvailable}<AgentConnectOffer />{/if}
        {#if heldBytes > 0}<HeldByAppsRow {flow} bytes={heldBytes} />{/if}
        {#if appsAvailable}
          <div class="row">
            <p class="min-w-0 flex-1">Remove an app and the files it keeps</p>
            <Button variant="outline" size="sm" onclick={() => onNavigateTab?.('applications')}>Open Apps</Button>
          </div>
        {/if}
      </section>
    {/if}

    {#if projectCleanupStore.items.length > 0 && !working}
      <ProjectFolderChoice disabled={flow.isPreparing} />
    {/if}

    <section class="readings" aria-label="This Mac">
      {#if disk && disk.total_bytes > 0}
        <button type="button" class="reading" onclick={() => onNavigateTab?.('disks')} aria-label={`Disk, ${Math.round(disk.percent_used ?? 0)}% used, ${formatBytes(disk.available_bytes)} free of ${formatBytes(disk.total_bytes)}, Open disk details`}>
          <span class="reading-name">Disk <b><AnimatedValue value={`${Math.round(disk.percent_used ?? 0)}% used`} /></b></span>
          <TickGauge value={disk.percent_used ?? null} tone={(disk.percent_used ?? 0) >= 95 ? 'critical' : (disk.percent_used ?? 0) >= 85 ? 'warning' : 'default'} />
        </button>
      {/if}
      {#if memoryAvailable}
        <button type="button" class="reading" onclick={() => onNavigateTab?.('memory')} aria-label={memory ? `Memory, ${formatBytes(memory.used_bytes)} of ${formatBytes(memory.total_bytes)}, ${memoryPressureLabel(memory.pressure)} pressure, Open memory details` : memoryStore.error ? 'Memory could not be read, Open memory details' : 'Memory, not read yet, Open memory details'} title={memoryStore.error ? `Memory could not be read. ${memory ? 'This is the last reading.' : ''}` : undefined}>
          <span class="reading-name">Memory <b>{#if memory}<AnimatedValue value={formatBytes(memory.used_bytes)} />{memoryStore.error ? ' · old reading' : ''}{:else}{memoryStore.error ? 'Couldn’t read' : '—'}{/if}</b></span>
          <TickGauge value={memoryPercent} tone={memory?.pressure === 'critical' ? 'critical' : memory?.pressure === 'warning' ? 'warning' : 'default'} />
        </button>
      {/if}
      {#if cpuAvailable}
        <button type="button" class="reading" onclick={() => onNavigateTab?.('cpu')} aria-label={cpu?.usage_percent != null ? `CPU, ${Math.round(cpu.usage_percent)}%${cpu.state === 'stale' ? ', last measured reading' : ''}, Open CPU details` : 'CPU, not read yet, Open CPU details'}>
          <span class="reading-name">CPU <b>{#if cpu?.usage_percent != null}<AnimatedValue value={`${Math.round(cpu.usage_percent)}%`} />{:else}—{/if}</b></span>
          <TickGauge value={cpu?.usage_percent ?? null} />
        </button>
      {/if}
    </section>

    {#if awakeAvailable}
      <div class="row border-t border-border" role="group" aria-label="Keep Awake">
        <p class="min-w-0 flex-1 text-body">
          {awake.is_active ? 'Staying awake' : 'Keep this Mac awake'}
          <span class="block text-caption text-muted-foreground">
            {#if awake.is_active}{awakeSessionLabel(awake)}{awakeRemaining ? ` · ${awakeRemaining}` : ''}
            {:else}{awake.active_rules_count === 0 ? 'It may sleep now' : `${awake.active_rules_count} ${awake.active_rules_count === 1 ? 'rule' : 'rules'} on, nothing matches now`}{/if}
          </span>
        </p>
        <Button variant="ghost" size="sm" onclick={() => onNavigateTab?.('awake')} aria-label="Open Keep Awake">Rules</Button>
        {#if awake.is_active}
          <Button variant="outline" size="sm" disabled={awakeStore.isLoading} aria-busy={awakeStore.pending?.kind === 'stop-manual'} onclick={() => void awakeStore.disableManual()} aria-label="Stop keeping this Mac awake">
            <LoadingActionContent busy={awakeStore.pending?.kind === 'stop-manual'} busyLabel="Stopping…">Stop</LoadingActionContent>
          </Button>
        {:else}
          <Button variant="outline" size="sm" disabled={awakeStore.isLoading} aria-busy={awakeStore.pending?.kind === 'manual'} onclick={() => void awakeStore.setManual(3600, 'prevent_system_sleep').catch(() => undefined)} aria-label="Keep this Mac awake for one hour">
            <LoadingActionContent busy={awakeStore.pending?.kind === 'manual'} busyLabel="Starting…">1 hour</LoadingActionContent>
          </Button>
        {/if}
      </div>
    {/if}

    {#if shareAvailable}
      <div class="row border-t border-border">
        <p class="min-w-0 flex-1 text-body">Send files to another device<span class="block text-caption text-muted-foreground">Over this network, or with a link</span></p>
        <Button variant="outline" size="sm" data-page="share" onclick={() => onNavigateTab?.('share')}>Send files</Button>
      </div>
    {/if}

    {#if !cleanupAvailable && !memoryAvailable && !awakeAvailable && !shareAvailable}
      <EmptyState
        title="Nothing to show on this system"
        description="neati’s features aren’t available here yet."
      />
    {/if}

    {#if cleanupAvailable && !working && !scanStore.isScanning && (readyBytes > 0 || flow.selectedItems.length > 0 || needsScan || cleanupState === 'paused')}
      <FloatBar label="Clean everything">
        <p class="min-w-0 flex-1 text-meta text-muted-foreground">
          {#if needsScan || cleanupState === 'paused'}
            <span class="text-body text-foreground">Look around first</span>
            <span class="block">Nothing is deleted by a scan</span>
          {:else}
            <span class="text-body text-foreground"><AnimatedValue value={formatBytes(readyBytes)} /> ready</span>
            {#if scanStore.manualSelectedCount > 0}<span class="block text-foreground">Something selected in Caches needs its own action first</span>{/if}
            <span class="block">Deleted permanently</span>
          {/if}
        </p>
        {#if cleanupState === 'paused'}
          <!-- A paused scan continues from Caches; starting over here would drop it. -->
          <Button variant="primary" size="lg" onclick={() => onNavigateTab?.('storage')}>Open Caches</Button>
        {:else if needsScan}
          <Button variant="primary" size="lg" onclick={() => { void scanStore.runScan(); void projectCleanupStore.refresh(); }}>{cleanupState === 'unknown' ? 'Scan' : 'Scan again'}</Button>
        {:else}
          <Button
            variant="primary"
            size="lg"
            disabled={flow.isPreparing || projectCleanupStore.phase === 'scanning' || (flow.selectedItems.length === 0 && flow.selectedProjects.length === 0) || scanStore.manualSelectedCount > 0}
            title={projectCleanupStore.phase === 'scanning' ? 'Your project folders are still being checked' : undefined}
            onclick={() => void flow.start()}
          >
            <LoadingActionContent busy={flow.isPreparing} busyLabel="Preparing…">Clean everything</LoadingActionContent>
          </Button>
        {/if}
      </FloatBar>
    {/if}
  </div>
</div>

<AgentConnectDialog />
<CleanFlowDialogs {flow} {regionId} returnFocusId="home-scan-button" />

<style>
  .readings { display: grid; grid-template-columns: repeat(auto-fit, minmax(9.5rem, 1fr)); gap: 12px 28px; }
  .reading { display: block; min-width: 0; padding-block: 4px; border-radius: 6px; text-align: left; }
  .reading:focus-visible { outline: 2px solid hsl(var(--ring)); outline-offset: 4px; }
  .reading-name { display: flex; justify-content: space-between; gap: 8px; margin-bottom: 7px; font-size: var(--text-meta); color: hsl(var(--muted-foreground)); }
  .reading-name b { font-weight: 400; color: hsl(var(--foreground)); }
</style>
