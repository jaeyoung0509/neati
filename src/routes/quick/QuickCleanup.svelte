<script lang="ts">
  import InlineNotice from '../../lib/components/InlineNotice.svelte';
  import { untrack } from 'svelte';
  import type { DashboardRoute } from '../../lib/models/types';
  import { oneButtonCleanStore } from '../../lib/stores/oneButtonClean.svelte';
  import { platformCapabilitiesStore } from '../../lib/stores/platformCapabilities.svelte';
  import { scanStore } from '../../lib/stores/scan.svelte';
  import { settingsStore } from '../../lib/stores/settings.svelte';
  import { cleanupSummaryState, scanCompletionNotice } from '../../lib/utils/cleanupSummary';
  import { formatBytes } from '../../lib/utils/format';
  import { oneButtonResult } from '../../lib/utils/oneButtonClean';
  import { quickCleanupUnavailableReason } from '../../lib/utils/quickCleanupDetails';
  import AnimatedValue from '../../lib/components/AnimatedValue.svelte';
  import Button from '../../lib/components/Button.svelte';
  import ElapsedTime from '../../lib/components/ElapsedTime.svelte';
  import LoadingIndicator from '../../lib/components/LoadingIndicator.svelte';
  import QuickCleanKept from '../../lib/components/QuickCleanKept.svelte';
  import QuickCleanupDetailsDialog from '../../lib/components/QuickCleanupDetailsDialog.svelte';
  import CrewMember from '../../lib/components/CrewMember.svelte';
  import { ArrowRight } from '@lucide/svelte';

  /**
   * One-button Clean in the Quick Panel (#500): the backend previews caches
   * plus idle build output and executes exactly that preview; the panel holds
   * no rule.
   */
  interface Props {
    /** The panel is on screen; a hidden one asks for no preview. */
    active: boolean;
    onOpenRoute: (route: DashboardRoute) => void;
  }

  let { active, onOpenRoute }: Props = $props();

  const oneButton = oneButtonCleanStore;
  let showCleanupDetails = $state(false);

  let scan = $derived(scanStore.lastScan);
  let cleanupCapability = $derived(platformCapabilitiesStore.feature('cleanup'));
  let cleanupAvailable = $derived(cleanupCapability?.status === 'available');
  // Before the first capability answer, "Unavailable" would read as final.
  let capabilitiesPending = $derived(
    platformCapabilitiesStore.capabilities === null && platformCapabilitiesStore.error === null
  );
  // The cleanup total covers caches only; project build output needs a saved
  // projects folder (#486).
  let projectFoldersUnscanned = $derived(
    settingsStore.hasLoaded && (settingsStore.settings.project_folders ?? []).length === 0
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

  let cleanupTotal = $derived(
    projectBuildBytes > 0 ? `${formatBytes(projectBuildBytes)} of this is from your projects. ${cleanupDetail}` : cleanupDetail
  );

  // Each new scan gets one preview of the one-button set, while the panel is
  // visible; the backend reuses that scan instead of scanning again.
  $effect(() => {
    const scanId = scan?.scan_id;
    const settled = active && cleanupAvailable && !!scanId
      && !scanStore.isScanning && !scanStore.isCleaning && scanStore.canClean;
    if (!settled || !scanId) return;
    untrack(() => void oneButton.previewScan(scanId));
  });

  async function handleCleanSafe() {
    if (!scan || !scanStore.canClean || quickItemCount === 0) return;
    const outcome = await oneButton.clean();
    if (outcome) {
      // Measure again; the new scan gets its own preview.
      void scanStore.runScan();
    }
  }

  function scanAgain() {
    oneButton.clearOutcome();
    void scanStore.runScan();
  }

  // The result stays in the panel until the person has seen it and closed it
  // (#634). One that arrives while the panel is hidden waits for the next look.
  let result = $derived(oneButton.outcome ? oneButtonResult(oneButton.outcome) : null);
  // It takes the headline until there is something to clean again.
  let resultLeads = $derived(result !== null && quickItemCount === 0);
  $effect(() => {
    if (!active) return;
    return () => untrack(() => oneButton.clearOutcome());
  });
</script>

<section id="quick-cleanup-summary" tabindex="-1" class="quick-list-section quick-cleanup-summary outline-none" aria-label="Cleanup">
  <div class="flex items-center justify-between gap-3">
    <div class="flex min-w-0 items-center gap-2.5">
      <span class="quick-crew" aria-hidden="true"><CrewMember who="dusty" size={60} {active} motion={cleanupState === 'cleaning' ? 'work' : 'idle'} /></span>
      <div class="min-w-0" aria-busy={cleanupBusy} title={cleanupDetail}>
        <p class="sr-only">Cleanup</p>
        <div class="quick-cleanup-state min-h-5">
        {#if result && resultLeads}
          <p class="quick-cleanup-value whitespace-nowrap tabular-nums text-foreground">{result.headline}</p>
        {/if}
        {#if cleanupBusy}
          <p class="quick-cleanup-status mt-0.5 flex items-center gap-1.5 text-caption text-muted-foreground" role="status">
            <LoadingIndicator active={active && !scanStore.isCancelling} size="xs" class="text-primary" />
            <span class="truncate">{cleanupState === 'cleaning' ? (oneButton.activity || 'Cleaning') : scanStore.isRefreshingAfterClean ? 'Checking the result' : oneButton.phase === 'checking' ? (oneButton.activity || 'Checking project folders') : 'Checking storage'}</span>
            {#if (oneButton.phase === 'cleaning' || oneButton.phase === 'checking') && oneButton.startedAt !== null}
              <span aria-hidden="true">·</span><ElapsedTime since={oneButton.startedAt} class="shrink-0" />
            {/if}
          </p>
        {:else if result && resultLeads}
          <p class="text-caption text-muted-foreground">{result.detail}</p>
        {:else if cleanupState === 'ready' || (cleanupState === 'partial' && quickCleanableBytes > 0)}
          <!-- The panel's one headline (#548): what Clean would free. -->
          <p class="quick-cleanup-value whitespace-nowrap tabular-nums text-foreground"><AnimatedValue value={cleanupValue} active={active} />{#if cleanupState === 'partial'}<span class="ml-1.5 align-middle text-caption text-muted-foreground" title={cleanupDetail} aria-label="Partial scan">Partial</span>{/if}</p>
          <!-- One click deletes, so the consequence stays in sight (#548). -->
          <p class="text-caption text-muted-foreground">Deletes permanently</p>
        {:else}
          <p class="mt-0.5 text-caption text-muted-foreground">{cleanupState === 'clean' ? 'No caches to clean' : cleanupState === 'failed' ? 'Scan failed' : cleanupState === 'stopped' ? 'Scan stopped' : cleanupState === 'paused' ? 'Scan incomplete' : cleanupState === 'unavailable' ? (capabilitiesPending ? 'Checking…' : 'Unavailable') : cleanupState === 'partial' ? 'Partial scan' : 'Scan needed'}</p>
        {/if}
        </div>
      </div>
    </div>
    {#if cleanupAvailable && (cleanupState === 'stale' || cleanupState === 'unknown' || cleanupState === 'failed' || cleanupState === 'stopped')}
      <Button variant="secondary" size="sm" onclick={scanAgain} title={cleanupDetail} class="shrink-0">
        {cleanupState === 'unknown' ? 'Scan Now' : 'Scan Again'}
      </Button>
    {:else if cleanupState === 'ready' || (cleanupState === 'partial' && quickItemCount > 0)}
      <span class="flex shrink-0 items-center gap-1">
      <Button variant="ghost" size="sm" onclick={() => onOpenRoute('storage')} aria-label="Review what Clean deletes in the main window">Review</Button>
      <Button variant="primary" size="sm" disabled={!scanStore.canClean || oneButton.phase !== 'ready'} onclick={handleCleanSafe} title={cleanupTotal} class="shrink-0">Clean</Button>
      </span>
    {:else if cleanupState === 'partial' || cleanupState === 'clean'}
      <Button variant="secondary" size="sm" disabled title={scan ? quickCleanupUnavailableReason(scan) : cleanupDetail} class="shrink-0">Clean</Button>
    {:else}
      <Button variant="ghost" size="sm" class="gap-1 shrink-0 text-meta text-primary" disabled={!cleanupAvailable} onclick={() => onOpenRoute('storage')} aria-label={`${cleanupActionLabel} in the main window`} title={cleanupDetail}>
        <span>{cleanupActionLabel}</span>
        <ArrowRight size={12} aria-hidden="true" />
      </Button>
    {/if}
  </div>
  <!-- Always here, so a result that arrives is announced once. -->
  <p class="sr-only" role="status">{result ? `${result.headline}. ${result.detail}` : ''}</p>
  {#if result}
    {#if !resultLeads}
      <p class="mt-2 text-caption tabular-nums text-muted-foreground">{result.headline} · {result.detail}</p>
    {/if}
    <QuickCleanKept {result} />
  {/if}
  {#if scan && !cleanupBusy && !result && quickItemCount === 0 && (cleanupState === 'partial' || cleanupState === 'clean')}
    <div class="mt-2 flex items-center justify-between gap-2 text-caption text-muted-foreground">
      <p>{quickCleanupUnavailableReason(scan)}</p>
      <Button variant="ghost" size="xs" onclick={() => (showCleanupDetails = true)} class="shrink-0">Details</Button>
    </div>
  {/if}
  {#if projectFoldersUnscanned && !cleanupBusy && quickItemCount === 0}
    <!-- After the row's actions, so the summary's first control stays its action. -->
    <button
      type="button"
      class="quick-project-folders-hint mt-1 link inline-flex min-h-7 items-center text-left text-caption"
      onclick={() => onOpenRoute('developer_artifacts')}
    >Add your projects folder to clean build output</button>
  {/if}
  {#if (scanStore.error || oneButton.error) && !cleanupBusy}
    <InlineNotice plain variant="destructive" message={scanStore.error ?? oneButton.error ?? ''} class="mt-2" />
  {/if}
</section>

{#if showCleanupDetails && scan}
  <QuickCleanupDetailsDialog
    {scan}
    quickEligibleCount={quickItemCount}
    busy={cleanupBusy}
    onClose={() => (showCleanupDetails = false)}
    onReview={() => { showCleanupDetails = false; onOpenRoute('storage'); }}
    onRescan={() => { showCleanupDetails = false; scanAgain(); }}
  />
{/if}
