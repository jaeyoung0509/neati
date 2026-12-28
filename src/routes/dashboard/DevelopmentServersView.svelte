<script lang="ts">
  import LoadingState from '../../lib/components/LoadingState.svelte';
  import { onMount } from 'svelte';
  import type { DevelopmentListener } from '../../lib/models/types';
  import {
    developmentPortsStore,
    filterDevelopmentListeners,
  } from '../../lib/stores/developmentPorts.svelte';
  import { agentLeftoversStore } from '../../lib/stores/agentLeftovers.svelte';
  import { platformCapabilitiesStore } from '../../lib/stores/platformCapabilities.svelte';
  import { formatProcessAge } from '../../lib/utils/format';
  import { withMinimumDuration } from '../../lib/utils/async';
  import Dialog from '../../lib/components/Dialog.svelte';
  import LoadingActionContent from '../../lib/components/LoadingActionContent.svelte';
  import Button from '../../lib/components/Button.svelte';
  import PageHeader from '../../lib/components/PageHeader.svelte';
  import InlineNotice from '../../lib/components/InlineNotice.svelte';
  import SearchField from '../../lib/components/SearchField.svelte';
  import ToolLogo from '../../lib/components/ToolLogo.svelte';
  import AgentLeftovers from '../../lib/components/AgentLeftovers.svelte';
  import EmptyState from '../../lib/components/EmptyState.svelte';
  import { RotateCw } from '@lucide/svelte';

  let searchQuery = $state('');
  let isRefreshing = $state(false);
  let pendingReleaseListener = $state<DevelopmentListener | null>(null);
  let pendingForceListener = $state<DevelopmentListener | null>(null);
  let releaseReturnFocusId = $state<string | null>(null);
  let isWindows = $derived(platformCapabilitiesStore.capabilities?.platform === 'windows');

  let filteredListeners = $derived(
    filterDevelopmentListeners(developmentPortsStore.listeners, searchQuery)
  );

  let count = $derived(developmentPortsStore.listeners.length);
  let exposed = $derived(developmentPortsStore.listeners.filter((listener) => listener.exposure !== 'loopback').length);
  let leftRunning = $derived(agentLeftoversStore.stoppable.length);
  let portsLine = $derived(!developmentPortsStore.hasLoaded ? 'Ports' : count === 0 ? 'Every port is free' : `${count} ${count === 1 ? 'port' : 'ports'} in use`);
  let title = $derived(leftRunning > 0 ? `${leftRunning} ${leftRunning === 1 ? 'process is' : 'processes are'} left running` : portsLine);
  let subtitle = $derived(
    leftRunning > 0
      ? 'Agents started them, and those sessions have ended.'
      : exposed > 0
      ? `${exposed} can be reached from other devices on your network.`
      : 'Servers and test browsers that your projects left listening.',
  );

  /** Who can reach a listener, in the words of someone sharing a network. */
  const reach = { all_interfaces: 'Open to your network', network: 'Open to your network', loopback: 'This Mac only' } as const;

  onMount(() => {
    let stopPolling: (() => void) | null = null;
    function updatePolling() {
      if (typeof document !== 'undefined' && document.visibilityState === 'visible') {
        stopPolling ??= developmentPortsStore.observePolling(15000);
      } else {
        stopPolling?.();
        stopPolling = null;
      }
    }

    updatePolling();
    document.addEventListener('visibilitychange', updatePolling);

    return () => {
      document.removeEventListener('visibilitychange', updatePolling);
      stopPolling?.();
    };
  });

  async function handleRefresh() {
    if (isRefreshing) return;
    isRefreshing = true;
    try {
      await withMinimumDuration(Promise.all([developmentPortsStore.refresh(), agentLeftoversStore.load()]), 500);
    } finally {
      isRefreshing = false;
    }
  }

  async function handleReleaseNormally() {
    if (!pendingReleaseListener) return;
    const listener = pendingReleaseListener;
    pendingReleaseListener = null;

    try {
      const result = await developmentPortsStore.release(listener, 'graceful');
      if (result.outcome === 'still_listening' && result.listener) {
        pendingForceListener = result.listener;
      }
    } catch {
      // The store exposes the error in the page-level status message.
    }
  }

  async function handleForceRelease() {
    if (!pendingForceListener) return;
    const listener = pendingForceListener;
    pendingForceListener = null;

    try {
      await developmentPortsStore.release(listener, 'force');
    } catch {
      // The store exposes the error in the page-level status message.
    }
  }

  function releaseButtonId(listener: DevelopmentListener) {
    const address = listener.bind_address.replace(/[^a-zA-Z0-9]/g, '-');
    return `release-port-${listener.pid}-${listener.port}-${address}`;
  }

  function openReleaseDialog(listener: DevelopmentListener) {
    releaseReturnFocusId = releaseButtonId(listener);
    pendingReleaseListener = isWindows ? null : listener;
    pendingForceListener = isWindows ? listener : null;
  }

  function releaseFocusTarget() {
    return releaseReturnFocusId ? document.getElementById(releaseReturnFocusId) : null;
  }

  function closeDialogs() {
    pendingReleaseListener = null;
    pendingForceListener = null;
  }
</script>

<div class="space-y-6">
  <PageHeader {title} {subtitle} working={developmentPortsStore.isLoading && !developmentPortsStore.hasLoaded}>
    {#snippet actions()}
      <Button variant="ghost" size="sm" disabled={isRefreshing || developmentPortsStore.isLoading} onclick={handleRefresh} title="Check the ports again">
        <LoadingActionContent busy={isRefreshing || developmentPortsStore.isLoading} busyLabel="Checking…">
          <RotateCw size={14} strokeWidth={1.6} aria-hidden="true" /><span>Check again</span>
        </LoadingActionContent>
      </Button>
    {/snippet}
  </PageHeader>

  {#if developmentPortsStore.error}
    <InlineNotice variant="destructive" message={developmentPortsStore.error} onDismiss={() => developmentPortsStore.clearError()} />
  {:else if developmentPortsStore.lastAction}
    <InlineNotice variant="success" message={developmentPortsStore.lastAction} onDismiss={() => developmentPortsStore.clearLastAction()} />
  {/if}

  <AgentLeftovers />

  {#if agentLeftoversStore.items.length > 0 || count > 5 || searchQuery}
    <div class="flex min-h-9 items-center justify-between gap-3">
      {#if agentLeftoversStore.items.length > 0}<h2 class="text-title">{portsLine}</h2>{/if}
      {#if count > 5 || searchQuery}<SearchField bind:value={searchQuery} label="Search ports" class="max-w-60" />{/if}
    </div>
  {/if}

  {#if filteredListeners.length > 0}
    <ul class="rows border-y border-border" aria-label="Listening ports">
      {#each filteredListeners as listener (listener.id)}
        <li class="row">
          <ToolLogo names={[listener.server_name]} size={20} />
          <div class="min-w-0 flex-1">
            <p class="truncate">{listener.server_name}{#if listener.project_name}<span class="text-muted-foreground">{' '}in {listener.project_name}</span>{/if}</p>
            <p class="truncate text-meta text-muted-foreground" title={`${listener.bind_address} · PID ${listener.pid}${listener.working_directory ? ` · ${listener.working_directory}` : ''}`}>
              {#if listener.exposure !== 'loopback'}<i class="status-mark mr-1.5 mb-0.5 text-[hsl(var(--warning-fill))]" aria-hidden="true"></i>{/if}{reach[listener.exposure]} · {formatProcessAge(listener.started_at)} · PID {listener.pid}
            </p>
          </div>
          <span class="shrink-0 tabular-nums">{listener.port}</span>
          <span class="row-tools w-[84px] justify-end">
            {#if listener.can_release}
              <Button
                id={releaseButtonId(listener)}
                variant="ghost"
                size="sm"
                class="danger"
                disabled={developmentPortsStore.releasingId !== null}
                onclick={() => openReleaseDialog(listener)}
                aria-label={`Release port ${listener.port}`}
              >
                <LoadingActionContent busy={developmentPortsStore.releasingId === listener.id} busyLabel="" word="working">Release</LoadingActionContent>
              </Button>
            {:else}
              <span class="cursor-help px-3 text-meta text-muted-foreground" title={listener.blocked_reason || 'Protected process cannot be released'}>Protected</span>
            {/if}
          </span>
        </li>
      {/each}
    </ul>
  {:else if searchQuery.trim()}
    <EmptyState title={`Nothing matches “${searchQuery}”`} actionLabel="Clear search" onAction={() => (searchQuery = '')} />
  {:else if !developmentPortsStore.hasLoaded}
    <LoadingState message="Checking ports…" word="scanning" />
  {:else}
    <EmptyState title="Nothing is listening" description="Vite, Next.js, agent-browser and other local servers appear here while they run." />
  {/if}

  {#if pendingReleaseListener}
    <Dialog
      onCancel={closeDialogs} initialFocus="#release-cancel" returnFocusTarget={releaseFocusTarget}
      aria-labelledby="release-title"
      size="md" class="space-y-4"
      >
        <div>
            <h3 id="release-title" class="text-title">Release {pendingReleaseListener.server_name} on {pendingReleaseListener.bind_address}:{pendingReleaseListener.port}?</h3>
            <p class="mt-1 text-meta leading-relaxed text-muted-foreground">
              This will request graceful termination (SIGTERM) for PID {pendingReleaseListener.pid}{#if pendingReleaseListener.project_name} belonging to project <span class="font-semibold text-foreground">{pendingReleaseListener.project_name}</span>{/if}.
            </p>
          </div>
        <div class="inset-surface px-3 py-2.5 text-meta leading-relaxed text-muted-foreground">Active browser tabs, hot module reload sessions, or in-flight HTTP requests to this server will stop. neati will check if the port is freed.</div>
        <div class="flex justify-end gap-2 pt-1">
          <Button id="release-cancel" variant="ghost" size="sm" onclick={closeDialogs}>Cancel</Button>
          <Button size="sm" disabled={developmentPortsStore.releasingId !== null} onclick={handleReleaseNormally}>Release</Button>
        </div>
    </Dialog>
  {/if}

  {#if pendingForceListener}
    <Dialog
      onCancel={closeDialogs} initialFocus="#force-release-cancel" returnFocusTarget={releaseFocusTarget}
      aria-labelledby="force-release-title"
      size="md" tone="destructive" class="space-y-4"
      >
        <div>
            <h3 id="force-release-title" class="text-title">Force port {pendingForceListener.port} free?</h3>
            <p class="mt-1 text-meta leading-relaxed text-muted-foreground">
              <span class="font-semibold text-foreground">{pendingForceListener.server_name}</span> (PID {pendingForceListener.pid})
              {isWindows ? ' can only be forcefully terminated on Windows.' : ' did not exit after the graceful stop request.'}
            </p>
          </div>
        <div class="inset-surface px-3 py-2.5 text-meta leading-relaxed">Force release {isWindows ? 'terminates the process immediately' : 'sends SIGKILL immediately'}. Unsaved work or open database transactions in this server process may not shut down cleanly.</div>
        <div class="flex justify-end gap-2 pt-1">
          <Button id="force-release-cancel" variant="ghost" size="sm" onclick={closeDialogs}>Cancel</Button>
          <Button variant="destructive" size="sm" disabled={developmentPortsStore.releasingId !== null} onclick={handleForceRelease}>Force release</Button>
        </div>
    </Dialog>
  {/if}
</div>
