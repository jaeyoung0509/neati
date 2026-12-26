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
  import { cleanupSummaryState, scanCompletionNotice } from '../../lib/utils/cleanupSummary';
  import { quickCleanupUnavailableReason } from '../../lib/utils/quickCleanupDetails';
  import { batteryChargeStateLabel, memoryPressureLabel } from '../../lib/utils/systemReadings';
  import {
    handleQuickPanelFocusChanged,
    isAcceleratorPressed,
    isQuickPanelDismissShortcut,
    platformAccelerator,
    projectAiProviders,
    projectQuickAiRows,
    formatQuickProviderUsage,
    quickProviderUsageWindow,
    resetCreditSummary,
  } from '../../lib/utils/quickPanel';
  import { createQuickPanelSizer } from '../../lib/utils/quickPanelSizing';
  import {
    isTauri,
    tauriHideCurrentWindow,
    tauriGetAgentQuickSummary,
    tauriOpenDashboard,
    tauriStartWindowDrag,
  } from '../../lib/utils/tauri';
  import { APP_VERSION, formatVersion } from '../../lib/utils/version';
  import Button from '../../lib/components/Button.svelte';
  import ProgressBar from '../../lib/components/ProgressBar.svelte';
  import BrandIcon from '../../lib/components/BrandIcon.svelte';
  import AnimatedValue from '../../lib/components/AnimatedValue.svelte';
  import QuickMetricRow from '../../lib/components/metrics/QuickMetricRow.svelte';
  import OneButtonResultModal from '../../lib/components/OneButtonResultModal.svelte';
  import ElapsedTime from '../../lib/components/ElapsedTime.svelte';
  import { oneButtonCleanStore } from '../../lib/stores/oneButtonClean.svelte';
  import QuickCleanupDetailsDialog from '../../lib/components/QuickCleanupDetailsDialog.svelte';
  import LoadingIndicator from '../../lib/components/LoadingIndicator.svelte';
  import InlineNotice from '../../lib/components/InlineNotice.svelte';
  import PreviewModeIndicator from '../../lib/components/PreviewModeIndicator.svelte';
  import {
    ArrowRight,
    HardDrive,
    Moon,
    RefreshCw,
    Settings,
    Trash2,
    X,
  } from '@lucide/svelte';

  /** Keep the panel useful without turning it into an agent inventory. */
  const AI_ROW_LIMIT = 5;

  let panelActive = $state(false);
  let panelDataReady = $state(false);
  let activation = 0;
  let showResultModal = $state(false);
  // One-button Clean (#500): the backend previews caches plus idle build
  // output and executes exactly that preview; the panel holds no rule.
  let oneButton = oneButtonCleanStore;
  let previewedScanId = '';
  let showCleanupDetails = $state(false);
  let usageNow = $state(Date.now());
  let usageClock: ReturnType<typeof setInterval> | undefined;
  let agentSummary = $state<AgentQuickSummary | null>(null);
  let settings = $derived(settingsStore.settings);
  // The cleanup total covers caches only; project build output needs a saved
  // projects folder (#486).
  let projectFoldersUnscanned = $derived(
    settingsStore.hasLoaded && (settings.project_folders ?? []).length === 0
  );
  let disk = $derived(memoryStore.disk);
  let memory = $derived(memoryStore.memory);
  let cpu = $derived(systemMetricsStore.cpu);
  let battery = $derived(systemMetricsStore.battery);
  let scan = $derived(scanStore.lastScan);
  let awakeState = $derived(awakeStore.state);
  let selectedProviders = $derived(
    projectAiProviders(
      settingsStore.hasLoaded ? settings.quick_panel_ai_providers : [],
      usageStore.snapshot?.providers,
      usageStore.isLoading,
      settings.ai_accounts_quota_providers
    )
  );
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
  // Before the first capability answer, "Unavailable" would read as final.
  let capabilitiesPending = $derived(
    platformCapabilitiesStore.capabilities === null && platformCapabilitiesStore.error === null
  );

  let quickCleanableBytes = $derived(oneButton.totalBytes);
  let quickItemCount = $derived(oneButton.itemCount);
  // Project leftovers and finished worktrees (#504, #505), both from projects.
  let projectBuildBytes = $derived(
    (oneButton.preview?.project_bytes ?? 0) + (oneButton.preview?.worktree_bytes ?? 0)
  );

  let cleanupState = $derived(cleanupSummaryState({
    available: cleanupAvailable,
    hasScan: !!scan,
    // The preview is part of checking: until it answers, no total is final.
    scanning: scanStore.isScanning || oneButton.phase === 'checking',
    cleaning: scanStore.isCleaning || oneButton.phase === 'cleaning',
    freshness: scanStore.freshness,
    discovery: scanStore.discovery,
    cleanableBytes: quickCleanableBytes,
  }));

  let cleanupValue = $derived(formatBytes(quickCleanableBytes));

  let cleanupBusy = $derived(
    cleanupState === 'scanning' || cleanupState === 'refreshing' || cleanupState === 'cleaning'
  );

  let cleanupActionLabel = $derived(
    cleanupState === 'cleaning'
      ? 'View cleanup'
      : cleanupBusy
        ? 'View scan'
        : 'Open Clean'
  );

  let cleanupDetail = $derived.by(() => {
    switch (cleanupState) {
      case 'unknown':
        return 'Scan application and development caches.';
      case 'unavailable':
        return cleanupCapability?.reason ?? 'Storage cleanup is unavailable here.';
      case 'scanning':
      case 'refreshing':
      case 'cleaning':
        return '';
      case 'stale':
        return 'Scan again to update cleanup.';
      case 'failed':
        return 'Scan could not finish. Open Clean for details.';
      case 'paused':
      case 'stopped':
        return scanCompletionNotice(scanStore.discovery) ?? '';
      case 'partial':
        return 'Some folders could not be checked. Verified caches can still be permanently deleted.';
      case 'ready':
        return projectBuildBytes > 0
          ? 'Permanently delete verified caches and the project leftovers your cleanup rules include. They are downloaded or rebuilt again when needed.'
          : 'Permanently delete verified caches. Some may be downloaded or rebuilt again.';
      case 'clean':
        return 'Nothing verifiably cleanable was measured.';
    }
  });


  function hasSection(section: QuickPanelSection) {
    return settings.quick_panel_sections.includes(section);
  }

  let aiRows = $derived(projectQuickAiRows(selectedProviders, agentSummary?.sessions ?? []));
  let visibleAiRows = $derived(aiRows.slice(0, AI_ROW_LIMIT));
  let hiddenAiCount = $derived(Math.max(0, aiRows.length - AI_ROW_LIMIT));
  let activeCount = $derived(agentSummary?.active_count ?? 0);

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
    oneButton.reset();
    previewedScanId = '';
  }

  onMount(() => {
    let disposed = false;
    let unlistenFocus: (() => void) | undefined;
    let cleanupResize: (() => void) | undefined;

    const closeOnShortcut = (event: KeyboardEvent) => {
      // Let the active native dialog consume Escape before dismissing its window.
      if (event.key === 'Escape' && document.querySelector('dialog[open]')) return;
      const accelerator = platformAccelerator(platformContextStore.context?.primary_accelerator);
      if (
        isQuickPanelDismissShortcut(event.key, isAcceleratorPressed(event, accelerator))
      ) {
        event.preventDefault();
        event.stopImmediatePropagation();
        handleClose();
      }
    };
    window.addEventListener('keydown', closeOnShortcut, true);

    const onVisibilityChange = () => {
      if (document.visibilityState === 'hidden') deactivatePanel();
    };
    document.addEventListener('visibilitychange', onVisibilityChange);

    if (!isTauri()) {
      void activatePanel();
    } else {
      void Promise.all([
        import('@tauri-apps/api/webviewWindow'),
        import('@tauri-apps/api/dpi'),
        import('@tauri-apps/api/window'),
      ]).then(async ([{ getCurrentWebviewWindow }, { LogicalSize }, { currentMonitor }]) => {
        if (disposed) return;
        const currentWindow = getCurrentWebviewWindow();
        const sizer = createQuickPanelSizer({
          measure: () => panelShell && panelHeader && panelFooter && panelContent ? {
            width: panelShell.getBoundingClientRect().width,
            height: panelShell.getBoundingClientRect().height,
            contentHeight: panelContent.scrollHeight,
            chromeHeight: panelHeader.offsetHeight + panelFooter.offsetHeight + 20,
          } : null,
          maximumHeight: async () => {
            const monitor = await currentMonitor();
            return monitor ? Math.floor(monitor.workArea.size.height / monitor.scaleFactor - 24) : 740;
          },
          resize: (width, height) => currentWindow.setSize(new LogicalSize(width, height)),
        });
        panelSizer = sizer;
        // Observe the shell for width/display changes, never telemetry content.
        const observer = new ResizeObserver(() => sizer.viewportChanged());
        if (panelShell) observer.observe(panelShell);
        let unlistenMove = () => {};
        let unlistenScale = () => {};
        cleanupResize = () => {
          observer.disconnect();
          unlistenMove();
          unlistenScale();
          sizer.dispose();
          panelSizer = undefined;
        };
        unlistenMove = await currentWindow.onMoved(() => sizer.viewportChanged());
        if (disposed) { cleanupResize(); return; }
        unlistenScale = await currentWindow.onScaleChanged(() => sizer.viewportChanged());
        if (disposed) { cleanupResize(); return; }

        const unlisten = await currentWindow.onFocusChanged(({ payload: focused }) => {
          handleQuickPanelFocusChanged(focused, {
            activate: activatePanel,
            deactivate: deactivatePanel,
          });
        });
        if (disposed) {
          unlisten();
          cleanupResize?.();
          return;
        }
        unlistenFocus = unlisten;
        const visible = await currentWindow.isVisible();
        if (!disposed && visible) void activatePanel();
      });
    }

    return () => {
      disposed = true;
      unlistenFocus?.();
      cleanupResize?.();
      window.removeEventListener('keydown', closeOnShortcut, true);
      document.removeEventListener('visibilitychange', onVisibilityChange);
      deactivatePanel();
    };
  });

  // Each new scan gets one preview of the one-button set, while the panel is
  // visible; the backend reuses that scan instead of scanning again.
  $effect(() => {
    const scanId = scan?.scan_id;
    const settled = panelActive && cleanupAvailable && !!scanId
      && !scanStore.isScanning && !scanStore.isCleaning && scanStore.canClean;
    if (!settled || !scanId || scanId === previewedScanId) return;
    previewedScanId = scanId;
    untrack(() => void oneButton.refresh());
  });

  async function handleCleanSafe() {
    if (!scan || !scanStore.canClean || quickItemCount === 0) return;
    const outcome = await oneButton.clean();
    if (outcome) {
      showResultModal = true;
      // Measure again; the new scan gets its own preview.
      previewedScanId = '';
      void scanStore.runScan();
    }
  }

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
      <BrandIcon identity="neati" label="neati" size={20} />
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
          title="Platform capabilities unavailable"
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
      <span class="quick-version text-caption font-mono text-muted-foreground select-none">{formatVersion(APP_VERSION)}</span>
      <Button
        variant="secondary"
        size="sm"
        id="quick-open-neati-button"
        onclick={handleOpenDashboard}
        class="gap-1.5 text-meta"
      >
        <span>Open neati</span>
        <ArrowRight size={13} aria-hidden="true" />
      </Button>
    </div>
  </div>

  {#if showResultModal && oneButton.outcome}
    <OneButtonResultModal
      outcome={oneButton.outcome}
      onClose={() => (showResultModal = false)}
      returnFocusTargetId="quick-open-neati-button"
    />
  {/if}
  {#if showCleanupDetails && scan}
    <QuickCleanupDetailsDialog
      {scan}
      quickEligibleCount={quickItemCount}
      busy={cleanupBusy}
      onClose={() => (showCleanupDetails = false)}
      onReview={() => { showCleanupDetails = false; handleOpenRoute('storage'); }}
      onRescan={() => { showCleanupDetails = false; void scanStore.runScan(); }}
    />
  {/if}
</div>

{#snippet sectionCell(section: QuickPanelSection)}
  {#if section === 'cleanup'}
    <section id="quick-cleanup-summary" tabindex="-1" class="quick-list-section quick-cleanup-summary outline-none" aria-label="Cleanup">
      <div class="flex items-center justify-between gap-3">
        <div class="flex min-w-0 items-center gap-2.5">
          <span class="metric-icon-surface flex h-8 w-8 shrink-0 items-center justify-center rounded-lg text-primary" aria-hidden="true"><HardDrive size={16} strokeWidth={1.75} /></span>
          <div class="min-w-0" aria-busy={cleanupBusy} title={cleanupDetail}>
            <p class="text-meta font-semibold text-foreground">Cleanup</p>
            <div class="quick-cleanup-state min-h-5">
            {#if cleanupBusy}
              <p class="quick-cleanup-status mt-0.5 flex items-center gap-1.5 text-caption text-muted-foreground" role="status">
                <LoadingIndicator active={panelActive && !scanStore.isCancelling} size="xs" class="text-primary" />
                <span class="truncate">{cleanupState === 'cleaning' ? (oneButton.activity || 'Cleaning') : scanStore.isRefreshingAfterClean ? 'Checking the result' : oneButton.phase === 'checking' ? (oneButton.activity || 'Checking project folders') : 'Checking storage'}</span>
                {#if (oneButton.phase === 'cleaning' || oneButton.phase === 'checking') && oneButton.startedAt !== null}
                  <span aria-hidden="true">·</span><ElapsedTime since={oneButton.startedAt} class="shrink-0" />
                {/if}
              </p>
            {:else if cleanupState === 'ready' || (cleanupState === 'partial' && quickCleanableBytes > 0)}
              <!-- The panel's one headline (#548): what Clean would free. -->
              <p class="quick-cleanup-value font-semibold tabular-nums text-foreground"><AnimatedValue value={cleanupValue} active={panelActive} /></p>
              <p class="text-caption text-muted-foreground">Ready to clean{projectBuildBytes > 0 ? ` · ${formatBytes(projectBuildBytes)} from projects` : ''}{cleanupState === 'partial' ? ' · Partial scan' : ''}</p>
            {:else}
              <p class="mt-0.5 text-caption text-muted-foreground">{cleanupState === 'clean' ? 'No caches to clean' : cleanupState === 'failed' ? 'Scan failed' : cleanupState === 'stopped' ? 'Scan stopped' : cleanupState === 'paused' ? 'Scan incomplete' : cleanupState === 'unavailable' ? (capabilitiesPending ? 'Checking…' : 'Unavailable') : cleanupState === 'partial' ? 'Partial scan · No eligible caches' : 'Scan needed'}</p>
            {/if}
            </div>
          </div>
        </div>
        {#if cleanupAvailable && (cleanupState === 'stale' || cleanupState === 'unknown' || cleanupState === 'failed' || cleanupState === 'stopped')}
          <Button variant="secondary" size="sm" onclick={() => void scanStore.runScan()} title={cleanupDetail} class="shrink-0">
            {cleanupState === 'unknown' ? 'Scan Now' : 'Scan Again'}
          </Button>
        {:else if cleanupState === 'ready' || (cleanupState === 'partial' && quickItemCount > 0)}
          <Button variant="primary" size="sm" disabled={!scanStore.canClean || oneButton.phase !== 'ready'} onclick={handleCleanSafe} title={cleanupDetail} class="shrink-0 gap-1.5"><Trash2 size={14} /><span>Clean</span></Button>
        {:else if cleanupState === 'partial' || cleanupState === 'clean'}
          <Button variant="secondary" size="sm" disabled title={scan ? quickCleanupUnavailableReason(scan) : cleanupDetail} class="shrink-0 gap-1.5"><Trash2 size={14} /><span>Clean</span></Button>
        {:else}
          <Button variant="ghost" size="sm" class="gap-1 shrink-0 text-meta text-primary" disabled={!cleanupAvailable} onclick={() => handleOpenRoute('storage')} aria-label={`${cleanupActionLabel} in the main window`} title={cleanupDetail}>
            <span>{cleanupActionLabel}</span>
            <ArrowRight size={12} aria-hidden="true" />
          </Button>
        {/if}
      </div>
      {#if !cleanupBusy && (cleanupState === 'ready' || (cleanupState === 'partial' && quickItemCount > 0))}
        <!-- One click deletes, so the consequence and the way to look first sit
             beside it rather than in a tooltip (#548). -->
        <div class="mt-1.5 flex min-h-7 items-center justify-between gap-2 text-caption text-muted-foreground">
          <p>Clean deletes permanently.</p>
          <Button variant="ghost" size="xs" class="shrink-0" onclick={() => handleOpenRoute('storage')} aria-label="Review what Clean deletes in the main window">Review first</Button>
        </div>
      {/if}
      {#if scan && !cleanupBusy && quickItemCount === 0 && (cleanupState === 'partial' || cleanupState === 'clean')}
        <div class="mt-2 flex items-center justify-between gap-2 text-caption text-muted-foreground">
          <p>{quickCleanupUnavailableReason(scan)}</p>
          <Button variant="ghost" size="xs" onclick={() => (showCleanupDetails = true)} class="shrink-0">Details</Button>
        </div>
      {/if}
      {#if projectFoldersUnscanned && !cleanupBusy}
        <!-- After the row's actions, so the summary's first control stays its action. -->
        <button
          type="button"
          class="quick-project-folders-hint mt-1 inline-flex min-h-7 items-center rounded text-left text-caption text-primary hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
          onclick={() => handleOpenRoute('developer_artifacts')}
        >Add your projects folder to clean build output</button>
      {/if}
      {#if (scanStore.error || oneButton.error) && !cleanupBusy}
        <p class="mt-2 text-caption leading-snug text-destructive" role="alert">{scanStore.error ?? oneButton.error}</p>
      {/if}
    </section>
  {:else if section === 'cpu'}
    <QuickMetricRow
      active={panelActive}
      label="CPU"
      value={cpu?.usage_percent != null ? `${Math.round(cpu.usage_percent)}%` : cpuAvailable ? 'Warming up' : 'Unavailable'}
      detail={cpu && cpu.state !== 'fresh'
        ? cpu.state === 'stale'
          ? 'Last reading · paused'
          : cpu.state === 'warmup'
            ? 'Waiting for a second reading'
            : cpu.reason ?? cpuCapability?.reason ?? 'No CPU adapter here.'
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
      value={memory ? formatBytes(memory.used_bytes) : memoryAvailable ? 'Reading…' : 'Unavailable'}
      tone={memory?.pressure === 'critical' ? 'critical' : memory?.pressure === 'warning' ? 'warning' : 'default'}
      detail={memory
        ? `of ${formatBytes(memory.total_bytes)} · ${memoryPressureLabel(memory.pressure)} pressure`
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
      value={disk ? `${Math.round(disk.percent_used ?? 0)}% used` : 'Reading…'}
      meter={disk?.percent_used}
      detail={disk
        ? `${formatBytes(disk.available_bytes)} free of ${formatBytes(disk.total_bytes)}`
        : cleanupCapability?.reason ?? null}
      actionLabel="Open storage"
      onclick={() => handleOpenRoute('storage')}
    />
  {:else if section === 'categories'}
    {#if scan && !scanStore.isScanning && !scanStore.isCleaning && !scanStore.isRefreshingAfterClean}
      <section class="quick-list-section divide-y divide-border" aria-label="Storage categories">
        {#each scan.categories as cat (cat.category)}
          <div class="flex items-center justify-between gap-2 px-3 py-2 text-meta">
            <span class="truncate text-foreground font-medium">{cat.display_name}</span>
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
    <section class="quick-list-section" aria-label="Active AI and services">
      <div class="flex items-center justify-between gap-2 px-1 pb-1">
        <span class="inline-flex items-center gap-1.5 text-meta font-semibold text-foreground">
          <span class="accent-marker h-3.5 w-0.5 rounded-full" aria-hidden="true"></span>
          AI Activity{activeCount > 0 ? ` · ${activeCount} active` : ''}
        </span>
        <button
          type="button"
          class="inline-flex min-h-7 shrink-0 items-center gap-1 rounded px-1 text-caption text-muted-foreground hover:text-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
          onclick={() => handleOpenRoute('projects')}
          aria-label="Open AI Activity in the main window"
        >
          Open <ArrowRight size={11} aria-hidden="true" />
        </button>
      </div>

      {#if !aiAvailable}
        <p class="px-1 text-caption text-muted-foreground">{aiCapability?.reason ?? 'AI integrations are unavailable on this platform.'}</p>
      {:else if settingsStore.isLoading && !settingsStore.hasLoaded}
        <p class="px-1 text-caption text-muted-foreground" role="status">Loading your provider preferences…</p>
      {:else if !settingsStore.hasLoaded}
        <p class="px-1 text-caption text-muted-foreground" role="status">Provider preferences could not be loaded. Reopen the panel to retry.</p>
      {:else if aiRows.length === 0}
        <p class="px-1 text-caption text-muted-foreground">No connected providers or observed sessions.</p>
      {:else}
        <ul class="quick-ai-list">
          {#each visibleAiRows as row (row.id)}
            {@const loading = row.provider ? usageStore.isProviderLoading(row.provider.id) : false}
            {@const stale = row.provider ? usageStore.isProviderUsageStale(row.provider.id, usageNow) : false}
            {@const usageWindow = row.provider ? quickProviderUsageWindow(row.provider, loading, stale) : null}
            <li class="min-w-0 px-1 py-1">
              <div class="min-w-0">
                <div class="flex min-w-0 items-baseline justify-between gap-2">
                  <span class="min-w-0 break-words text-meta font-medium text-foreground">{row.name}</span>
                  <span class="flex shrink-0 items-baseline gap-2">
                    {#if row.provider && !loading && !stale}
                      {@const resets = resetCreditSummary(row.provider, Math.floor(usageNow / 1000))}
                      {#if resets}
                        <span class="rounded-full border border-border px-1.5 text-caption tabular-nums text-muted-foreground" title={resets.description} aria-label={resets.description}>{resets.label}</span>
                      {/if}
                    {/if}
                    {#if row.sessions.length > 0}
                      <span class="text-caption font-medium text-primary">{row.sessions.length} active</span>
                    {/if}
                  </span>
                </div>
                <p class="flex min-h-5 items-center text-caption leading-snug text-muted-foreground">
                  {#if row.provider}
                    <span class="inline-flex items-center gap-1.5">
                      {#if loading}<LoadingIndicator active={panelActive} size="xs" class="text-primary" />{/if}
                      <span>{formatQuickProviderUsage(row.provider, loading, stale)}</span>
                      {#if (stale || (row.provider.collection_status && row.provider.collection_status !== 'fresh')) && !loading}
                        <button
                          type="button"
                          disabled={usageStore.isLoading}
                          onclick={() => void usageStore.refresh(true)}
                          class="-my-1 flex h-7 w-7 items-center justify-center rounded text-primary hover:bg-accent focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring disabled:opacity-50"
                          aria-label="Refresh AI usage"
                          title="Refresh AI usage"
                        ><RefreshCw size={12} aria-hidden="true" /></button>
                      {/if}
                    </span>
                  {:else}
                    {row.sessions.length} observed session{row.sessions.length === 1 ? '' : 's'}
                  {/if}
                </p>
                <div class="quick-ai-gauge-slot mt-1.5 mb-1 min-h-1">
                  {#if usageWindow}
                    <div
                      role="meter"
                      aria-label={`${row.name} ${usageWindow.label} usage`}
                      aria-valuemin="0"
                      aria-valuemax="100"
                      aria-valuenow={usageWindow.used_percent}
                      aria-valuetext={`${usageWindow.used_percent}% used`}
                      title={`${usageWindow.label} · ${usageWindow.used_percent}% used`}
                    >
                      <ProgressBar value={usageWindow.used_percent} height="h-1" color={usageWindow.used_percent >= 100 ? 'bg-warning' : 'bg-primary'} />
                    </div>
                  {/if}
                </div>
              </div>
            </li>
          {/each}
          {#if hiddenAiCount > 0}
            <li class="px-1 pt-1.5 text-caption text-muted-foreground">+{hiddenAiCount} more in AI Activity</li>
          {/if}
        </ul>
      {/if}
    </section>
  {:else if section === 'awake'}
    <section class="quick-list-section flex items-center justify-between gap-2" aria-label="Keep Awake">
      <div class="flex items-center gap-2 min-w-0">
        <Moon size={15} class="text-muted-foreground shrink-0" aria-hidden="true" />
        <div class="min-w-0">
          <p class="text-meta font-medium text-foreground">Keep Awake</p>
          <p class="text-caption text-muted-foreground truncate">
            {#if !awakeAvailable}
              {awakeCapability?.reason ?? 'Unavailable on this platform.'}
            {:else if awakeState.is_active}
              {awakeSessionLabel(awakeState)}{awakeRemaining ? ` · ${awakeRemaining}` : ''}
            {:else}
              Inactive
            {/if}
          </p>
        </div>
      </div>
      {#if awakeAvailable}
        <Button
          variant="secondary"
          size="sm"
          class="text-meta shrink-0"
          disabled={awakeStore.isLoading}
          onclick={() => (awakeState.is_active ? awakeStore.disableManual() : awakeStore.setManual(3600, 'prevent_system_sleep'))}
          aria-label={awakeState.is_active ? 'Stop keeping this Mac awake' : 'Keep this Mac awake for one hour'}
        >
          <span>{awakeState.is_active ? 'Stop' : '1 h'}</span>
        </Button>
      {/if}
    </section>
  {/if}
{/snippet}
