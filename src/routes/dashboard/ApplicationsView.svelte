<script lang="ts">
  import { FolderOpen, RotateCw } from '@lucide/svelte';
  import { onMount, untrack } from 'svelte';
  import type { AppUninstallInspection, InstalledApp, ObservationQuality, RemovalResult } from '../../lib/models/types';
  import AppLeftoverReview from '../../lib/components/AppLeftoverReview.svelte';
  import Button from '../../lib/components/Button.svelte';
  import ConfirmDialog from '../../lib/components/ConfirmDialog.svelte';
  import EmptyState from '../../lib/components/EmptyState.svelte';
  import InlineNotice from '../../lib/components/InlineNotice.svelte';
  import LoadingActionContent from '../../lib/components/LoadingActionContent.svelte';
  import LoadingState from '../../lib/components/LoadingState.svelte';
  import PageHeader from '../../lib/components/PageHeader.svelte';
  import RemovalOutcomeCard from '../../lib/components/RemovalOutcomeCard.svelte';
  import SearchField from '../../lib/components/SearchField.svelte';
  import Select from '../../lib/components/Select.svelte';
  import AppIcon from '../../lib/components/apps/AppIcon.svelte';
  import UninstallDialog from '../../lib/components/apps/UninstallDialog.svelte';
  import { AppUninstallStore } from '../../lib/stores/appUninstall.svelte';
  import { platformCapabilitiesStore } from '../../lib/stores/platformCapabilities.svelte';
  import { platformContextStore } from '../../lib/stores/platformContext.svelte';
  import { formatBytes } from '../../lib/utils/format';
  import { APP_SORTS, appFacts, observedSize, sortApps, type AppSort } from '../../lib/utils/installedApps';
  import { awaitingFirstAnswer } from '../../lib/utils/loadPhase';
  import { canReveal, revealUnavailableReason, runReveal } from '../../lib/utils/reveal';
  import { tauriShowInFileManager } from '../../lib/utils/tauri';
  import { getVirtualWindow } from '../../lib/utils/virtualList';

  interface Props {
    /** A seeded inventory counts as an answer; without one the first read is pending. */
    initialApps?: InstalledApp[];
    initialInventoryQuality?: ObservationQuality;
    initialSkippedEntryCount?: number;
    initialIncompleteReasons?: string[];
    initialInspection?: AppUninstallInspection | null;
    initialRemovalResult?: RemovalResult | null;
  }

  let {
    initialApps,
    initialInventoryQuality = 'fresh',
    initialSkippedEntryCount = 0,
    initialIncompleteReasons = [],
    initialInspection = null,
    initialRemovalResult = null,
  }: Props = $props();

  // The seed starts this visit once; the store owns everything after it.
  const review = new AppUninstallStore(untrack(() => ({
    apps: initialApps,
    inventoryQuality: initialInventoryQuality,
    skippedEntryCount: initialSkippedEntryCount,
    incompleteReasons: initialIncompleteReasons,
    inspection: initialInspection,
    removal: initialRemovalResult,
  })));
  let query = $state('');
  let sortBy = $state<AppSort>('size');
  let revealError = $state<string | null>(null);

  let isInstalledAppsInspectable = $derived(
    platformCapabilitiesStore.isInspectable('installed_apps')
  );
  let installedAppsReason = $derived(
    platformCapabilitiesStore.feature('installed_apps')?.reason ??
      'neati can’t list apps on this system.'
  );

  // Capabilities decide whether the inventory is read at all; until they and
  // the first read answer, the list is waiting, not empty.
  let waitingForApps = $derived(
    review.isLoading || (awaitingFirstAnswer(review.phase) && (
      platformCapabilitiesStore.capabilities === null
        ? platformCapabilitiesStore.error === null
        : isInstalledAppsInspectable
    ))
  );

  let isUninstallAvailable = $derived(
    platformCapabilitiesStore.isAvailable('app_uninstall')
  );
  let uninstallReason = $derived(
    platformCapabilitiesStore.feature('app_uninstall')?.reason ??
      'Application uninstallation is not supported on this platform.'
  );

  let shownApps = $derived.by(() => {
    const needle = query.trim().toLowerCase();
    return sortApps(needle
      ? review.apps.filter((app) => [app.name, app.bundle_id, app.display_path].some((text) => text?.toLowerCase().includes(needle)))
      : review.apps, sortBy);
  });

  const ROW_HEIGHT = 60;
  let scrollTop = $state(0);
  let viewportHeight = $state(480);
  let appWindow = $derived(getVirtualWindow(shownApps.length, ROW_HEIGHT, scrollTop, viewportHeight));

  let totalBytes = $derived(review.apps.reduce((sum, app) => sum + app.allocated_size, 0));
  let title = $derived(
    review.apps.length > 0
      ? `${review.apps.length} ${review.apps.length === 1 ? 'app' : 'apps'}, ${review.inventoryQuality === 'fresh' ? '' : '≥ '}${formatBytes(totalBytes)}`
      : 'Apps',
  );

  let asker: HTMLElement | null = null;
  function ask(app: InstalledApp) {
    asker = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    revealError = null;
    void review.ask(app);
  }

  function reveal(app: InstalledApp) {
    revealError = null;
    void runReveal(() => tauriShowInFileManager(app.display_path), (message) => (revealError = message));
  }

  onMount(() => {
    void platformContextStore.load();
    void platformCapabilitiesStore.load().then(() => {
      if (platformCapabilitiesStore.isInspectable('installed_apps')) void review.load();
    });
  });
</script>

<div class="space-y-5">
  <PageHeader
    {title}
    subtitle={isUninstallAvailable ? 'Uninstalling takes an app and the files it keeps with it.' : 'What is installed on this computer.'}
    working={review.busy}
  >
    {#snippet actions()}
      <Button variant="ghost" size="sm" onclick={() => void review.load()} disabled={review.busy || !isInstalledAppsInspectable} aria-label="Refresh applications">
        <LoadingActionContent busy={review.isLoading} busyLabel="Reading…" word="scanning">
          <RotateCw size={14} strokeWidth={1.6} aria-hidden="true" /><span>Refresh</span>
        </LoadingActionContent>
      </Button>
    {/snippet}
  </PageHeader>

  {#if platformCapabilitiesStore.error && !platformCapabilitiesStore.capabilities}
    <InlineNotice
      variant="destructive"
      title="Couldn’t check what this Mac supports"
      message={platformCapabilitiesStore.error}
      actionLabel="Retry"
      onAction={() => void platformCapabilitiesStore.load(true)}
    />
  {:else if platformCapabilitiesStore.feature('installed_apps') && !isInstalledAppsInspectable}
    <div class="inset-surface p-3 space-y-1.5 text-meta text-muted-foreground">
      <p class="font-medium text-foreground">Applications unavailable</p>
      <p>{installedAppsReason}</p>
    </div>
  {:else if platformCapabilitiesStore.feature('app_uninstall') && !isUninstallAvailable}
    <div class="inset-surface p-3 space-y-1.5 text-meta text-muted-foreground">
      <p class="font-medium text-foreground">Uninstallation unavailable</p>
      <p>{uninstallReason}</p>
    </div>
  {/if}

  {#if review.inventoryQuality === 'unavailable'}
    <InlineNotice
      variant="destructive"
      title="Couldn’t look for apps"
      message={review.incompleteReasons[0] || 'Application directories could not be read.'}
    />
  {:else if review.inventoryQuality === 'partial'}
    <InlineNotice
      variant="warning"
      title="Some apps weren’t read"
      message={`Some application folders or metadata could not be fully read (${review.skippedEntryCount} skipped item${review.skippedEntryCount === 1 ? '' : 's'}). The application list and sizes below may be incomplete.`}
    />
  {/if}

  {#if review.error && !review.asked && !review.quitting}
    <InlineNotice variant="destructive" message={review.error} />
  {/if}

  {#if revealError}<InlineNotice variant="destructive" message={revealError} />{/if}

  {#if review.removal}
    <RemovalOutcomeCard result={review.removal} singular="reviewed item" plural="reviewed items" />
  {/if}

  {#if review.apps.length > 1}
    <div class="flex items-center gap-3">
      <SearchField bind:value={query} label="Search applications" class="max-w-72" />
      <Select ariaLabel="Sort" class="ml-auto" bind:value={sortBy} options={APP_SORTS} />
    </div>
  {/if}

  <!-- svelte-ignore a11y_no_noninteractive_tabindex (keyboard users must be able to scroll the virtualized region) -->
  <div
    class="max-h-[calc(100vh-15rem)] min-h-24 overflow-y-auto border-y border-border scroll-stable focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
    bind:clientHeight={viewportHeight}
    onscroll={(event) => (scrollTop = event.currentTarget.scrollTop)}
    role="region"
    aria-label="Installed applications"
    tabindex="0"
  >
    {#if waitingForApps}
      <LoadingState message="Reading your apps…" />
    {:else if shownApps.length === 0}
      {#if review.phase === 'error'}
        <EmptyState title="Couldn’t read your apps." />
      {:else if review.phase === 'idle'}
        <EmptyState title={platformCapabilitiesStore.capabilities === null ? 'Getting ready…' : installedAppsReason} />
      {:else if review.inventoryQuality === 'unavailable'}
        <EmptyState title="Couldn’t read your apps" description="neati could not open the Applications folders." />
      {:else if query}
        <EmptyState title={`No apps match “${query}”`} actionLabel="Clear search" onAction={() => (query = '')} />
      {:else if review.inventoryQuality === 'partial'}
        <EmptyState title="No apps found" description="Some folders could not be opened." />
      {:else}
        <EmptyState title="No apps found" />
      {/if}
    {:else}
      <div style={`height: ${appWindow.offsetTop}px`}></div>
      <ul class="rows">
        {#each shownApps.slice(appWindow.start, appWindow.end) as app (app.id)}
          <li class="row h-[60px]">
            <AppIcon {app} />
            <div class="min-w-0 flex-1">
              <p class="truncate">{app.name}</p>
              <p class="truncate text-meta text-muted-foreground">{appFacts(app)}</p>
            </div>
            <span class="shrink-0 text-meta tabular-nums text-muted-foreground">{observedSize(app.allocated_size, app.size_quality)}</span>
            <Button
              variant="ghost" size="icon" class="text-muted-foreground" disabled={!canReveal()}
              aria-label={`${platformContextStore.revealLabel}: ${app.name}`}
              title={canReveal() ? platformContextStore.revealLabel : revealUnavailableReason()}
              onclick={() => reveal(app)}
            ><FolderOpen size={15} strokeWidth={1.6} aria-hidden="true" /></Button>
            {#if isUninstallAvailable}
              <span class="w-[92px] shrink-0">
                {#if !app.is_system_protected}
                  <Button variant="secondary" size="sm" class="danger w-full" disabled={review.busy} aria-label={`Uninstall ${app.name}`} onclick={() => ask(app)}>Uninstall</Button>
                {/if}
              </span>
            {/if}
          </li>
        {/each}
      </ul>
      <div style={`height: ${appWindow.offsetBottom}px`}></div>
    {/if}
  </div>

  {#if isInstalledAppsInspectable}<AppLeftoverReview />{/if}
</div>

{#if review.quitting}
  {@const running = review.quitting.app}
  {#snippet picture()}<AppIcon app={running} size={52} />{/snippet}
  <ConfirmDialog
    title={`Quit ${running.name} first?`} {picture}
    detail="It has to be closed before it can be uninstalled, so save your work. Nothing is deleted yet: neati asks again once it is closed."
    confirmLabel="Quit and continue" busy={review.isQuitting || review.isLoading} busyLabel="Quitting…" error={review.error}
    returnFocusTarget={() => asker} restoreFocusOnClose={() => !review.asked}
    onCancel={() => review.dismiss()} onConfirm={() => void review.quitAndAsk()}
  />
{:else if review.asked}
  <UninstallDialog {review} returnFocusTarget={() => asker} />
{/if}
