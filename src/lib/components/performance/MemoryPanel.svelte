<script lang="ts">
  import Dialog from '../Dialog.svelte';
  import type { ProcessMemory } from '../../models/types';
  import { memoryStore } from '../../stores/memory.svelte';
  import { platformCapabilitiesStore } from '../../stores/platformCapabilities.svelte';
  import { formatBytes, formatTimeAgo } from '../../utils/format';
  import { withMinimumDuration } from '../../utils/async';
  import { filterProcesses } from '../../utils/memory';
  import { memoryPressureLabel } from '../../utils/systemReadings';
  import LoadingActionContent from '../LoadingActionContent.svelte';
  import Button from '../Button.svelte';
  import Badge from '../Badge.svelte';
  import TickGauge from '../TickGauge.svelte';
  import ByteValue from '../ByteValue.svelte';
  import AnimatedValue from '../AnimatedValue.svelte';
  import InlineNotice from '../InlineNotice.svelte';
  import LoadingState from '../LoadingState.svelte';
  import EmptyState from '../EmptyState.svelte';
  import SearchField from '../SearchField.svelte';
  import ToolLogo from '../ToolLogo.svelte';
  import { RotateCw } from '@lucide/svelte';

  let { compact = false }: { compact?: boolean } = $props();
  let returnFocus: HTMLElement | null = null;

  let memory = $derived(memoryStore.memory);
  let pendingProcess = $state<ProcessMemory | null>(null);
  let forceAuthorized = $state(false);
  let isRefreshing = $state(false);
  let searchQuery = $state('');
  let isWindows = $derived(platformCapabilitiesStore.capabilities?.platform === 'windows');

  function openTerminationDialog(proc: ProcessMemory) {
    returnFocus = document.activeElement as HTMLElement | null;
    pendingProcess = proc;
    forceAuthorized = isWindows;
  }

  let filteredProcesses = $derived(
    filterProcesses(memory?.top_processes ?? [], searchQuery)
  );

  let topReclaimableApp = $derived(
    memory?.top_processes.find((p) => p.can_terminate && p.memory_bytes > 400 * 1024 * 1024)
  );

  /**
   * One shared presentation of the system's own pressure verdict. Pressure is
   * the kernel's assessment of memory demand; it is not the used percentage, so
   * the two readings are never collapsed into one.
   */
  const pressureTone = { normal: 'success', warning: 'warning', critical: 'destructive' } as const;

  /** Operational advice, and only while the system itself reports pressure. */
  let pressureAdvice = $derived.by(() => {
    if (!memory || memory.pressure === 'normal') return null;
    if (topReclaimableApp) {
      return `Closing ${topReclaimableApp.name} could recover ~${formatBytes(topReclaimableApp.memory_bytes)}.`;
    }
    return 'Consider closing background developer apps to reduce memory demand.';
  });

  async function handleRefresh() {
    if (isRefreshing) return;
    isRefreshing = true;
    try {
      await withMinimumDuration(memoryStore.refreshMemory(), 600);
    } finally {
      isRefreshing = false;
    }
  }

  async function terminatePending(mode: 'graceful' | 'force') {
    if (!pendingProcess) return;
    const proc = pendingProcess;
    const leaseId = proc.termination_lease_id;
    if (!leaseId) {
      memoryStore.error = `Could not terminate ${proc.name}: termination snapshot expired; refresh and try again.`;
      pendingProcess = null;
      return;
    }
    pendingProcess = null;
    forceAuthorized = false;
    const result = await memoryStore.terminateMemoryGroup(leaseId, mode, proc.name);
    // Preserve the exact force-authorized lease returned by the graceful
    // attempt; the store refresh intentionally creates ordinary leases.
    if (result?.outcome === 'still_listening' && result.fresh_lease_id) {
      pendingProcess = { ...proc, termination_lease_id: result.fresh_lease_id };
      forceAuthorized = true;
    }
  }

  function handleKeydown(event: KeyboardEvent) {
    if (event.key === 'Escape') {
      if (pendingProcess) {
        pendingProcess = null;
        forceAuthorized = false;
      }
    }
  }
</script>

<svelte:window onkeydown={handleKeydown} />

<div class="space-y-5">
  {#if memoryStore.error}
    <InlineNotice
      variant="destructive"
      message={memoryStore.error}
      onDismiss={() => (memoryStore.error = null)}
    />
  {:else if memoryStore.lastAction}
    <InlineNotice
      variant="success"
      message={`${memoryStore.lastAction} The operating system may retain some memory as reusable cache.`}
      onDismiss={() => (memoryStore.lastAction = null)}
    />
  {/if}

  {#if memory}
    {#if !compact}
    <!-- Pressure first: the system's own verdict, before any percentage. -->
    <div class="space-y-4">
      <div class="flex flex-wrap items-start justify-between gap-3">
        <div class="min-w-0">
          <p class="flex min-h-10 flex-wrap items-baseline gap-x-3">
            <span class="text-display tabular-nums"><AnimatedValue value={formatBytes(memory.used_bytes)} class="min-w-[5ch]" /></span>
            <span class="text-muted-foreground">of <ByteValue bytes={memory.total_bytes} /> in use</span>
          </p>
          <p class="mt-1 text-meta text-muted-foreground" title="Pressure is the system's own assessment of memory demand, separate from the share in use.">
            <Badge variant={pressureTone[memory.pressure]}>Memory pressure: {memoryPressureLabel(memory.pressure)}</Badge>
            · Updated {formatTimeAgo(memory.timestamp)}
          </p>
          {#if pressureAdvice}<p class="mt-1 text-meta">{pressureAdvice}</p>{/if}
        </div>
        <Button variant="ghost" size="sm" disabled={isRefreshing || memoryStore.isLoading} onclick={handleRefresh}>
          <LoadingActionContent busy={isRefreshing || memoryStore.isLoading} busyLabel="Refreshing…">
            <RotateCw size={14} strokeWidth={1.6} aria-hidden="true" /><span>Refresh</span>
          </LoadingActionContent>
        </Button>
      </div>
      <TickGauge value={(memory.used_bytes / memory.total_bytes) * 100} height={18} />
      <!-- Supporting facts only: no second verdict. -->
      <dl class="rows border-y border-border">
        <div class="row justify-between"><dt>Available</dt><dd class="tabular-nums text-muted-foreground"><ByteValue bytes={memory.available_bytes} /></dd></div>
        <div class="row justify-between"><dt>Free</dt><dd class="tabular-nums text-muted-foreground"><ByteValue bytes={memory.free_bytes} /></dd></div>
        <div class="row justify-between" title="Compression can reduce slower disk swap activity."><dt>Compressed</dt><dd class="tabular-nums text-muted-foreground"><ByteValue bytes={memory.compressed_bytes} /></dd></div>
        <div class="row justify-between"><dt>Swap used</dt><dd class="tabular-nums text-muted-foreground"><ByteValue bytes={memory.swap_used_bytes} />{#if memory.swap_total_bytes > 0} of <ByteValue bytes={memory.swap_total_bytes} />{/if}</dd></div>
      </dl>
    </div>
    {/if}

    <section>
      <div class="flex flex-wrap items-center justify-between gap-3 pb-2">
        <div>
          <h3 class="text-body">Apps using memory</h3>
          <p class="text-meta text-muted-foreground">Quit is offered only for processes neati has verified it may stop.</p>
        </div>
        <SearchField bind:value={searchQuery} label="Search processes by name, PID, or parent process" class="w-full @md:w-60" />
      </div>

      {#if filteredProcesses.length > 0}
        <ul class="rows border-y border-border">
          {#each filteredProcesses as proc (proc.name)}
            <li data-process-row class="row">
              <ToolLogo names={[proc.name]} size={20} />
              <div class="min-w-0 flex-1">
                <!-- Korean app names break at their own word boundaries, never mid-word. -->
                <p class="break-keep [overflow-wrap:anywhere]">{proc.name}</p>
                <p class="text-meta text-muted-foreground" title={proc.pids && proc.pids.length > 1 ? `PIDs: ${proc.pids.join(', ')}` : undefined}>
                  {proc.process_count > 1 ? `${proc.process_count} processes` : `PID ${proc.pid}`}{proc.parent_process_names?.length ? ` · from ${proc.parent_process_names.join(', ')}` : ''}{proc.ownership === 'neati_child' ? ' · Started by neati' : ''}
                </p>
              </div>
              <ByteValue bytes={proc.memory_bytes} class="shrink-0 text-right" />
              <span class="row-tools w-[60px] justify-end">
                {#if proc.can_terminate && proc.termination_lease_id}
                  <Button
                    variant="ghost"
                    size="sm"
                    class="danger"
                    disabled={memoryStore.terminating !== null}
                    aria-label={`Quit ${proc.name}`}
                    title={`Review quit options for ${proc.name}`}
                    onclick={() => openTerminationDialog(proc)}
                  >
                    <LoadingActionContent busy={memoryStore.terminating === proc.name} busyLabel="Quitting" word="working">Quit</LoadingActionContent>
                  </Button>
                {/if}
              </span>
            </li>
          {/each}
        </ul>
      {:else if searchQuery.trim()}
        <EmptyState title={`Nothing matches “${searchQuery}”`} actionLabel="Clear search" onAction={() => (searchQuery = '')} />
      {:else}
        <EmptyState title="Nothing is using much memory" />
      {/if}
    </section>
  {:else}
    <LoadingState message="Reading memory…" />
  {/if}

  <!-- Quit Process Group Modal -->
  {#if pendingProcess}
    <Dialog onCancel={() => { pendingProcess = null; forceAuthorized = false; }} returnFocusTarget={() => returnFocus} size="md" class="space-y-4" aria-labelledby="terminate-title">
          <div>
            <h3 id="terminate-title" class="text-title">Quit {pendingProcess.name}?</h3>
            <p class="mt-1 text-meta leading-relaxed text-muted-foreground">
              This group contains {pendingProcess.process_count} processes using approximately {formatBytes(pendingProcess.memory_bytes)}. Unsaved work, active downloads, or running tasks may be lost.
            </p>
          </div>

        <div class="inset-surface px-3 py-2.5 text-meta leading-relaxed text-muted-foreground">
          {#if isWindows}
            Windows does not provide a safe generic graceful action for this process group. Force Quit stops every verified process immediately.
          {:else if forceAuthorized}
            The normal quit request did not stop every process. Force Quit immediately stops only the members that still match the verified snapshot.
          {:else}
            Try normal Quit first. Force Quit becomes available only if the verified processes do not respond.
          {/if}
        </div>

        <div class="flex justify-end gap-2 pt-1">
          <Button variant="ghost" size="sm" onclick={() => { pendingProcess = null; forceAuthorized = false; }}>Cancel</Button>
          {#if !forceAuthorized}
            <Button size="sm" onclick={() => terminatePending('graceful')}>Quit</Button>
          {:else}
            <Button variant="destructive" size="sm" onclick={() => terminatePending('force')}>Force quit</Button>
          {/if}
        </div>
    </Dialog>
  {/if}
</div>
