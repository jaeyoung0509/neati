<script lang="ts">
  import NeatiWordmark from '../../lib/components/NeatiWordmark.svelte';
  import { onMount, untrack } from 'svelte';
  import type {
    DashboardRoute,
    AgentQuickSummary,
    QuickPanelSection,
  } from '../../lib/models/types';
  import { scanStore } from '../../lib/stores/scan.svelte';
  import { memoryStore } from '../../lib/stores/memory.svelte';
  import { systemMetricsStore } from '../../lib/stores/systemMetrics.svelte';
  import { awakeStore } from '../../lib/stores/awake.svelte';
  import { settingsStore } from '../../lib/stores/settings.svelte';
  import { platformCapabilitiesStore } from '../../lib/stores/platformCapabilities.svelte';
  import { platformContextStore } from '../../lib/stores/platformContext.svelte';
  import { usageStore } from '../../lib/stores/usage.svelte';
  import { formatBytes, formatTimeAgo } from '../../lib/utils/format';
  import { awakeSessionLabel, awakeSessionRemaining } from '../../lib/utils/awake';
  import { nextTimerButton, nextTimerLabel, nextTimerNote } from '../../lib/utils/awakeTimer';
  import { batteryChargeStateLabel, memoryPressureLabel } from '../../lib/utils/systemReadings';
  import {
    isAcceleratorPressed,
    isQuickPanelDismissShortcut,
    platformAccelerator,
  } from '../../lib/utils/quickPanel';
  import { createQuickPanelSizer } from '../../lib/utils/quickPanelSizing';
  import {
    attachQuickPanel,
    loadCurrentPanelWindow,
    type PanelWindow,
  } from '../../lib/utils/quickPanelWindow';
  import AgentWaits from '../../lib/components/agents/AgentWaits.svelte';
  import QuickAiActivity from './QuickAiActivity.svelte';
  import QuickCleanup from './QuickCleanup.svelte';
  import {
    isTauri,
    tauriHideCurrentWindow,
    tauriGetAgentQuickSummary,
    tauriOpenDashboard,
    tauriStartWindowDrag,
  } from '../../lib/utils/tauri';
  import { APP_VERSION, formatVersion } from '../../lib/utils/version';
  import Button from '../../lib/components/Button.svelte';
  import neatiMark from '../../lib/assets/neati.png';
  import QuickMetricRow from '../../lib/components/metrics/QuickMetricRow.svelte';
  import { oneButtonCleanStore } from '../../lib/stores/oneButtonClean.svelte';
  import InlineNotice from '../../lib/components/InlineNotice.svelte';
  import PreviewModeIndicator from '../../lib/components/PreviewModeIndicator.svelte';
  import { ArrowRight, Moon, RefreshCw, Settings, X } from '@lucide/svelte';

  let panelActive = $state(false);
  let panelDataReady = $state(false);
  let activation = 0;
  let usageNow = $state(Date.now());
  let usageClock: ReturnType<typeof setInterval> | undefined;
  let agentSummary = $state<AgentQuickSummary | null>(null);
  let settings = $derived(settingsStore.settings);
  let disk = $derived(memoryStore.disk);
  let memory = $derived(memoryStore.memory);
  let cpu = $derived(systemMetricsStore.cpu);
  let battery = $derived(systemMetricsStore.battery);
  let scan = $derived(scanStore.lastScan);
  let awakeState = $derived(awakeStore.state);
  let cleanupCapability = $derived(platformCapabilitiesStore.feature('cleanup'));
  let awakeCapability = $derived(platformCapabilitiesStore.feature('keep_awake'));
  let aiCapability = $derived(platformCapabilitiesStore.feature('ai_integrations'));
  let cpuCapability = $derived(platformCapabilitiesStore.feature('cpu_metrics'));
  let batteryCapability = $derived(platformCapabilitiesStore.feature('battery_metrics'));
  let cleanupAvailable = $derived(cleanupCapability?.status === 'available');
  let memoryAvailable = $derived(platformCapabilitiesStore.isInspectable('memory_metrics'));
  let cpuAvailable = $derived(cpuCapability?.status === 'available' || cpuCapability?.status === 'read_only');
  let awakeAvailable = $derived(awakeCapability?.status === 'available');
  let aiAvailable = $derived(aiCapability?.status === 'available');
  // A capability query failure is not an unsupported platform: the quick panel
  // must offer a retry instead of claiming the feature does not exist.
  let capabilitiesFailed = $derived(
    platformCapabilitiesStore.error !== null && platformCapabilitiesStore.capabilities === null
  );

  function hasSection(section: QuickPanelSection) {
    return settings.quick_panel_sections.includes(section);
  }

  let stopFreshness: (() => void) | undefined;
  let panelShell: HTMLDivElement;
  let panelHeader: HTMLDivElement;
  let panelFooter: HTMLDivElement;
  let panelContent: HTMLDivElement;
  let panelSizer = $state<ReturnType<typeof createQuickPanelSizer>>();

  $effect(() => {
    const ready = panelDataReady && settingsStore.hasLoaded && !settingsStore.isLoading
      && (platformCapabilitiesStore.capabilities !== null || capabilitiesFailed);
    const layout = JSON.stringify([
      settings.quick_panel_sections,
      settings.quick_panel_ai_providers,
      settings.ai_accounts_quota_providers,
      settings.ai_tool_profiles,
      platformCapabilitiesStore.capabilities,
      capabilitiesFailed,
    ]);
    panelSizer?.configure(panelActive && ready, layout);
  });

  $effect(() => {
    const ready = panelActive && panelDataReady;
    const wantsMemory = ready && hasSection('memory') && memoryAvailable;
    const wantsMetrics = ready && ((hasSection('cpu') && cpuAvailable) || hasSection('battery'));
    // Tie each subscription to this activation's visible sections, rather than
    // consulting possibly changed preferences when the panel is hidden.
    const stopMemory = wantsMemory ? untrack(() => memoryStore.observePolling(3000)) : undefined;
    const stopMetrics = wantsMetrics ? untrack(() => systemMetricsStore.observePolling(3000, 30_000)) : undefined;
    return () => {
      stopMemory?.();
      stopMetrics?.();
    };
  });

  $effect(() => {
    const wantsUsage = panelActive && panelDataReady && aiAvailable
      && (hasSection('agent_activity') || hasSection('categories'))
      && settings.quick_panel_ai_providers.length > 0;
    if (!wantsUsage) return;
    return untrack(() => {
      void usageStore.refreshIfStale();
      return usageStore.observeAutoRefresh();
    });
  });

  async function activatePanel() {
    if (panelActive) return;
    panelActive = true;
    activation += 1;
    usageNow = Date.now();
    usageClock = setInterval(() => {
      usageNow = Date.now();
      // A timed session can end while the panel is open.
      if (awakeState.trigger === 'manual') void awakeStore.refresh();
    }, 30_000);
    await refreshPanelData();
  }

  /** Runs (or re-runs, after a capability failure) the panel's data loads. */
  async function refreshPanelData() {
    const currentActivation = activation;
    const stillActive = () => panelActive && currentActivation === activation;
    if (!stillActive()) return;
    panelDataReady = false;
    await settingsStore.load(true);
    if (!settingsStore.hasLoaded || !stillActive()) return;
    await platformCapabilitiesStore.load(true);
    if (!stillActive()) return;
    await platformContextStore.load(true);
    if (!stillActive()) return;
    panelDataReady = true;
    if (awakeAvailable) void awakeStore.refresh();
    if (hasSection('storage') && cleanupAvailable) void memoryStore.refreshDisk();
    if (hasSection('agent_activity') && aiAvailable) {
      void tauriGetAgentQuickSummary().then((summary) => {
        if (stillActive()) agentSummary = summary;
      });
    }
    if ((hasSection('cleanup') || hasSection('categories')) && cleanupAvailable) {
      stopFreshness?.();
      stopFreshness = scanStore.observeFreshness();
      await scanStore.init();
      if (stillActive() && scanStore.isStale()) void scanStore.runScan();
    }
  }

  function deactivatePanel() {
    if (!panelActive) return;
    panelActive = false;
    panelDataReady = false;
    activation += 1;
    panelSizer?.configure(false, '');
    if (usageClock !== undefined) clearInterval(usageClock);
    usageClock = undefined;
    stopFreshness?.();
    stopFreshness = undefined;
    // A hidden panel holds no preview; the next activation checks again.
    oneButtonCleanStore.reset();
  }

  /** Fits the window to the panel's layout and hears about width changes. */
  function startSizing(panel: PanelWindow) {
    const sizer = createQuickPanelSizer({
      measure: () => panelShell && panelHeader && panelFooter && panelContent ? {
        width: panelShell.getBoundingClientRect().width,
        height: panelShell.getBoundingClientRect().height,
        contentHeight: panelContent.scrollHeight,
        chromeHeight: panelHeader.offsetHeight + panelFooter.offsetHeight + 20,
      } : null,
      maximumHeight: panel.maximumHeight,
      resize: panel.setSize,
    });
    panelSizer = sizer;
    // Observe the shell for width/display changes, never telemetry content.
    const observer = new ResizeObserver(() => sizer.viewportChanged());
    if (panelShell) observer.observe(panelShell);
    return {
      viewportChanged: () => sizer.viewportChanged(),
      dispose: () => {
        observer.disconnect();
        sizer.dispose();
        panelSizer = undefined;
      },
    };
  }

  onMount(() => attachQuickPanel(
    { events: window, document, loadWindow: isTauri() ? loadCurrentPanelWindow : null },
    {
      activate: activatePanel,
      deactivate: deactivatePanel,
      close: handleClose,
      isDismissShortcut: (event) => isQuickPanelDismissShortcut(
        event.key,
        isAcceleratorPressed(event, platformAccelerator(platformContextStore.context?.primary_accelerator))
      ),
      startSizing,
    }
  ));

  function handleOpenDashboard() {
    deactivatePanel();
    void tauriOpenDashboard();
  }

  function handleOpenRoute(route: DashboardRoute) {
    deactivatePanel();
    void tauriOpenDashboard(route);
  }

  function handleClose() {
    deactivatePanel();
    void tauriHideCurrentWindow();
  }

  /** Retries a failed capability query without reloading the whole panel. */
  async function retryCapabilities() {
    await platformCapabilitiesStore.load(true);
    if (platformCapabilitiesStore.capabilities) await refreshPanelData();
  }

  function handleWindowDrag(event: MouseEvent) {
    if (event.button !== 0) return;
    const target = event.target;
    if (target instanceof Element && target.closest('.no-drag')) return;
    void tauriStartWindowDrag().catch(() => undefined);
  }

  let awakeRemaining = $derived(awakeSessionRemaining(awakeState, usageNow));
</script>

<div bind:this={panelShell} data-material={isTauri() && platformContextStore.context?.platform === 'macos' ? 'native' : 'web'} class="quick-liquid-shell w-full h-full rounded-2xl flex flex-col select-none text-foreground font-sans overflow-hidden relative">
  <!-- Header — draggable, buttons are no-drag -->
  <div
    bind:this={panelHeader}
    class="quick-liquid-chrome flex shrink-0 items-center justify-between gap-2 px-4 py-2.5 border-b border-border relative titlebar-drag-region"
    role="presentation"
    onmousedown={handleWindowDrag}
  >
    <div class="flex items-center gap-2 min-w-0">
      <img src={neatiMark} alt="" width="22" height="22" draggable="false" />
      <NeatiWordmark />
    </div>
    <div class="flex items-center gap-1 no-drag shrink-0">
      <Button
        variant="ghost"
        size="icon"
        class="h-7 w-7 text-muted-foreground hover:text-foreground hover:bg-accent"
        onclick={() => handleOpenRoute('settings')}
        aria-label="Open Settings"
        title="Open Settings"
      >
        <Settings size={15} aria-hidden="true" />
      </Button>
      <Button
        variant="ghost"
        size="icon"
        class="h-7 w-7 text-muted-foreground hover:text-foreground hover:bg-accent"
        onclick={handleClose}
        aria-label="Close quick panel"
        title="Close quick panel (Esc)"
      >
        <X size={15} aria-hidden="true" />
      </Button>
    </div>
  </div>

  <!-- Body Content — the panel's single scrolling region -->
  <div class="min-h-0 flex-1 overflow-y-auto scroll-stable px-3 py-2">
    <div bind:this={panelContent} class="quick-panel-content">
      {#if capabilitiesFailed}
        <!-- A failed capability query is not an unsupported platform: offer a retry
             instead of reporting missing features. -->
        <InlineNotice
          variant="destructive"
          title="Couldn’t check what this Mac supports"
          message={platformCapabilitiesStore.error ?? 'neati could not read this platform\'s capability matrix from the backend.'}
          actionLabel="Retry"
          onAction={() => void retryCapabilities()}
        />
      {:else}
        {#each settings.quick_panel_sections as section (section)}
          {@render sectionCell(section)}
        {/each}
      {/if}
    </div>
  </div>

  <!-- Footer -->
  <div bind:this={panelFooter} class="quick-liquid-chrome shrink-0 pt-2 border-t px-4 pb-2 flex items-center justify-between gap-2">
    <div class="flex items-center gap-1.5 text-caption text-muted-foreground min-w-0">
      <button
        id="quick-storage-scan-button"
        type="button"
        disabled={!cleanupAvailable || scanStore.isScanning || scanStore.isCleaning}
        onclick={() => {
          if (cleanupAvailable) void scanStore.runScan();
        }}
        class="flex h-7 w-7 items-center justify-center rounded-md hover:bg-accent text-muted-foreground hover:text-foreground transition-colors duration-fast disabled:opacity-50 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
        aria-label="Refresh storage scan"
        title={cleanupAvailable ? 'Rescan storage' : (cleanupCapability?.reason ?? 'Storage cleanup is unavailable on this platform.')}
      >
        <span class="inline-flex items-center justify-center shrink-0 w-3.5 h-3.5">
          <RefreshCw size={12} aria-hidden="true" />
        </span>
      </button>
    </div>
    <div class="flex items-center gap-1.5 shrink-0">
      <PreviewModeIndicator />
      <Button
        variant="secondary"
        size="sm"
        id="quick-open-neati-button"
        onclick={handleOpenDashboard}
        title={`neati ${formatVersion(APP_VERSION)}`}
      >
        <span>Open neati</span>
        <ArrowRight size={13} aria-hidden="true" />
      </Button>
    </div>
  </div>

</div>

{#snippet sectionCell(section: QuickPanelSection)}
  {#if section === 'cleanup'}
    <QuickCleanup active={panelActive} onOpenRoute={handleOpenRoute} />
  {:else if section === 'cpu'}
    <QuickMetricRow
      active={panelActive}
      label="CPU"
      meter={cpu?.usage_percent}
      notable={!!cpu && cpu.state !== 'fresh'}
      value={cpu?.usage_percent != null ? `${Math.round(cpu.usage_percent)}%` : cpuAvailable ? 'Warming up' : 'Unavailable'}
      detail={cpu && cpu.state !== 'fresh'
        ? cpu.state === 'stale'
          ? 'Last reading · paused'
          : cpu.state === 'warmup'
            ? 'Waiting for a second reading'
            : cpu.reason ?? cpuCapability?.reason ?? 'CPU isn’t available here.'
        : cpu
          ? `All ${cpu.cores} cores · ${cpu.sampled_at != null ? formatTimeAgo(Math.floor(cpu.sampled_at / 1000)) : 'Reading'}`
          : cpuCapability?.reason ?? null}
      actionLabel="Open CPU detail"
      onclick={() => handleOpenRoute('cpu')}
    />
  {:else if section === 'memory'}
    <QuickMetricRow
      active={panelActive}
      label="Memory"
      meter={memory ? (memory.used_bytes / memory.total_bytes) * 100 : null}
      notable={!!memory && memory.pressure !== 'normal'}
      value={memory ? formatBytes(memory.used_bytes) : memoryAvailable ? 'Reading…' : 'Unavailable'}
      tone={memory?.pressure === 'critical' ? 'critical' : memory?.pressure === 'warning' ? 'warning' : 'default'}
      detail={memory
        ? `${memoryPressureLabel(memory.pressure)} pressure · of ${formatBytes(memory.total_bytes)}`
        : platformCapabilitiesStore.feature('memory_metrics')?.reason ?? null}
      actionLabel="Open memory detail"
      onclick={() => handleOpenRoute('memory')}
    />
  {:else if section === 'battery'}
    {@const batteryPresent = battery?.presence === 'present'}
    {#if !battery || batteryPresent || battery.presence === 'unavailable'}
      <QuickMetricRow
      active={panelActive}
        label="Battery"
        batteryState={battery?.charge_state}
        batteryPercent={batteryPresent ? battery?.percent ?? null : null}
        meter={batteryPresent ? battery?.percent : null}
        notable={battery?.presence === 'unavailable'}
        value={batteryPresent && battery?.percent != null ? `${Math.round(battery.percent)}%` : battery ? batteryChargeStateLabel(battery.charge_state) : 'Reading…'}
        detail={batteryPresent
          ? batteryChargeStateLabel(battery!.charge_state)
          : battery?.reason ?? batteryCapability?.reason ?? 'No battery reported.'}
        actionLabel="Open battery detail"
        onclick={() => handleOpenRoute('battery')}
      />
    {/if}
  {:else if section === 'storage'}
    <QuickMetricRow
      active={panelActive}
      label="Disk"
      value={disk ? `${formatBytes(disk.available_bytes)} free` : 'Reading…'}
      meter={disk?.percent_used}
      detail={disk
        ? `${Math.round(disk.percent_used ?? 0)}% of ${formatBytes(disk.total_bytes)} used`
        : cleanupCapability?.reason ?? null}
      actionLabel="Open storage"
      onclick={() => handleOpenRoute('storage')}
    />
  {:else if section === 'categories'}
    {#if scan && !scanStore.isScanning && !scanStore.isCleaning && !scanStore.isRefreshingAfterClean}
      <section class="quick-list-section divide-y divide-border" aria-label="Storage categories">
        {#each scan.categories as cat (cat.category)}
          <div class="flex items-center justify-between gap-2 px-3 py-2 text-meta">
            <span class="truncate text-foreground">{cat.display_name}</span>
            <span class="tabular-nums text-muted-foreground whitespace-nowrap">{formatBytes(cat.total_bytes)}</span>
          </div>
        {/each}
      </section>
    {:else if scanStore.isScanning || scanStore.isCleaning || scanStore.isRefreshingAfterClean}
      <div class="px-1 py-2 text-caption text-muted-foreground">
        Categories will appear when the scan finishes.
      </div>
    {/if}
  {:else if section === 'agent_activity'}
    {#if panelActive && aiAvailable}<AgentWaits compact now={usageNow} />{/if}
    <QuickAiActivity active={panelActive} now={usageNow} summary={agentSummary} onOpen={() => handleOpenRoute('projects')} />
  {:else if section === 'awake'}
    <section class="quick-data-row flex items-center gap-2.5" aria-label="Keep Awake">
      <span class="flex h-7 w-7 shrink-0 items-center justify-center" aria-hidden="true"><Moon size={17} strokeWidth={1.5} /></span>
      <span class="shrink-0 text-meta">Keep awake</span>
      <span class="min-w-0 flex-1 truncate text-right text-caption text-muted-foreground">
        {#if !awakeAvailable}{awakeCapability?.reason ?? 'Unavailable on this platform.'}{:else}{awakeRemaining ?? awakeSessionLabel(awakeState) ?? nextTimerNote(awakeStore.nextTimer)}{/if}
      </span>
      {#if awakeAvailable}
        <Button
          variant="secondary"
          size="sm"
          class="text-meta shrink-0"
          disabled={awakeStore.isLoading}
          onclick={() => void (awakeStore.timerRuns ? awakeStore.disableManual() : awakeStore.startTimer())}
          aria-label={awakeStore.timerRuns ? 'Stop keeping this Mac awake' : nextTimerLabel(awakeStore.nextTimer)}
          title={awakeStore.timerRuns ? undefined : nextTimerLabel(awakeStore.nextTimer)}
        >
          <span>{awakeStore.timerRuns ? 'Stop' : nextTimerButton(awakeStore.nextTimer)}</span>
        </Button>
      {/if}
    </section>
    {#if awakeStore.error}<InlineNotice plain variant="destructive" message={awakeStore.error} />{/if}
  {/if}
{/snippet}
