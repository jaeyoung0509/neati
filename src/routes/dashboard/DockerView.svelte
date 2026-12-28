<script lang="ts">
  import LoadingState from '../../lib/components/LoadingState.svelte';
  import { onMount } from 'svelte';
  import { dockerStore } from '../../lib/stores/docker.svelte';
  import { platformContextStore } from '../../lib/stores/platformContext.svelte';
  import { formatBytes } from '../../lib/utils/format';
  import { withMinimumDuration } from '../../lib/utils/async';
  import Dialog from '../../lib/components/Dialog.svelte';
  import Button from '../../lib/components/Button.svelte';
  import ShareBar, { shareTone, type SharePart } from '../../lib/components/ShareBar.svelte';
  import Badge from '../../lib/components/Badge.svelte';
  import LoadingActionContent from '../../lib/components/LoadingActionContent.svelte';
  import PageHeader from '../../lib/components/PageHeader.svelte';
  import InlineNotice from '../../lib/components/InlineNotice.svelte';
  import EmptyState from '../../lib/components/EmptyState.svelte';
  import {
    Container,
    RotateCw,
    Layers,
    Server,
    HardDrive,
    AlertCircle,
  } from '@lucide/svelte';

  let status = $derived(dockerStore.status);
  let overview = $derived(status?.overview);
  let confirmVolumePrune = $state(false);

  onMount(() => {
    void platformContextStore.load();
    void dockerStore.refresh();
  });

  async function pruneVolumes() {
    confirmVolumePrune = false;
    await dockerStore.pruneTarget('container.docker.unused_volumes');
  }

  let danglingImages = $derived(status?.images?.filter((i) => i.is_dangling) ?? []);
  let danglingBytes = $derived(danglingImages.reduce((sum, i) => sum + i.size_bytes, 0));

  const RISKS = {
    safe: { label: 'Safe to remove', tone: '' },
    rebuild: { label: 'Rebuilt when needed', tone: '' },
    data: { label: 'May hold your data', tone: 'text-destructive' },
  };

  interface StorageGroup {
    id: string;
    name: string;
    detail: string;
    icon: typeof Container;
    risk: { label: string; tone: string };
    bytes: number;
    amount: string;
    ready: boolean;
    action: string;
    onclean: () => void;
  }

  let groups = $derived.by((): StorageGroup[] => {
    if (!overview) return [];
    const { build_cache, images, containers, volumes } = overview;
    const prune = (target: string) => () => void dockerStore.pruneTarget(target);
    const sized = (bytes: number) => ({ bytes, amount: formatBytes(bytes), ready: bytes > 0 });
    return [
      { id: 'build-cache', name: 'Build cache', detail: 'Unused BuildKit layers', icon: Layers, risk: RISKS.safe, ...sized(build_cache.reclaimable_bytes), action: 'Prune', onclean: prune('container.docker.builder') },
      {
        id: 'dangling', name: 'Dangling images', detail: 'Untagged layers', icon: Container, risk: RISKS.safe,
        bytes: danglingBytes,
        amount: danglingBytes === 0 && danglingImages.length > 0 ? `${danglingImages.length} images` : formatBytes(danglingBytes),
        ready: danglingImages.length > 0,
        action: 'Prune', onclean: prune('container.docker.dangling_images'),
      },
      { id: 'images', name: 'Unused images', detail: 'No container uses them', icon: Container, risk: RISKS.rebuild, ...sized(images.reclaimable_bytes), action: 'Remove', onclean: prune('container.docker.unused_images') },
      { id: 'containers', name: 'Stopped containers', detail: 'Exited container data', icon: Server, risk: RISKS.rebuild, ...sized(containers.reclaimable_bytes), action: 'Prune', onclean: prune('container.docker.stopped_containers') },
      { id: 'volumes', name: 'Unused volumes', detail: `of ${formatBytes(volumes.total_bytes)} total`, icon: HardDrive, risk: RISKS.data, ...sized(volumes.reclaimable_bytes), action: 'Prune…', onclean: () => (confirmVolumePrune = true) },
    ];
  });

  // Volumes may hold data, so they take their room in grey.
  let parts = $derived<SharePart[]>(
    groups
      .filter((group) => group.bytes > 0)
      .map(({ id, bytes }) => ({ id, bytes, off: id === 'volumes' }))
      .sort((a, b) => Number(a.off) - Number(b.off) || b.bytes - a.bytes)
  );
  let hoveredPart = $state<string | null>(null);

  let isRefreshing = $state(false);

  async function handleRefresh() {
    if (isRefreshing) return;
    isRefreshing = true;
    try {
      await withMinimumDuration(dockerStore.refresh(), 600);
    } finally {
      isRefreshing = false;
    }
  }
</script>

<div class="space-y-6">
  <!-- Page Header -->
  <PageHeader
    title="Containers"
    subtitle={status?.version || 'Inspect and safely prune Docker containers, build cache, and dangling images.'}
  >
    {#snippet badge()}
      {#if status?.is_running}
        <Badge variant="success">Daemon Running</Badge>
      {:else if status?.is_available}
        <Badge variant="warning">Daemon Stopped</Badge>
      {:else if status}
        <Badge variant="secondary">Not Installed</Badge>
      {/if}
    {/snippet}

    {#snippet actions()}
      <Button
        variant="outline"
        size="sm"
        disabled={isRefreshing || dockerStore.isLoading || dockerStore.isPruning}
        onclick={handleRefresh}
        class="gap-1.5 text-meta"
      >
        <LoadingActionContent busy={isRefreshing || dockerStore.isLoading} busyLabel="Refreshing…">
          <RotateCw size={13} aria-hidden="true" /><span>Refresh</span>
        </LoadingActionContent>
      </Button>
    {/snippet}
  </PageHeader>

  {#if dockerStore.error}
    <InlineNotice
      variant="destructive"
      title="Docker Error"
      message={dockerStore.error}
      onDismiss={() => (dockerStore.error = null)}
    />
  {/if}

  {#if !status && !dockerStore.error}
    <LoadingState message="Checking Docker…" word="scanning" />
  {:else if !status?.is_running}
    <EmptyState
      icon={Container}
      title="Docker Daemon is Inactive"
      description={platformContextStore.containerRuntimeHint
        ? `Start ${platformContextStore.containerRuntimeHint} to inspect images, containers, and build cache storage.`
        : 'Start a container runtime to inspect images, containers, and build cache storage.'}
    />
  {:else if overview}
    <ShareBar {parts} active={hoveredPart} onhover={(id) => (hoveredPart = id)} />

    <ul class="surface divide-y divide-border overflow-hidden" aria-label="Docker storage">
      {#each groups as group (group.id)}
        {@const Icon = group.icon}
        {@const rank = parts.findIndex((part) => part.id === group.id)}
        <li class="flex items-center gap-3 px-4 py-2.5 transition-opacity {hoveredPart !== null && hoveredPart !== group.id ? 'opacity-50' : ''}">
          <span class="share-tile {shareTone(rank === -1 ? 0 : rank, rank === -1)}"><Icon size={16} aria-hidden="true" /></span>
          <div class="min-w-0 flex-1">
            <p class="text-body font-medium text-foreground">{group.name}</p>
            <p class="text-meta text-muted-foreground">
              {group.detail} · <span class={group.risk.tone}>{group.risk.label}</span>
            </p>
          </div>
          <span class="shrink-0 text-body font-semibold tabular-nums text-foreground">{group.amount}</span>
          <Button
            variant="outline"
            size="sm"
            disabled={dockerStore.isPruning || !group.ready}
            onclick={group.onclean}
            class="min-w-[84px] shrink-0 {group.id === 'volumes' ? 'text-destructive hover:text-destructive' : ''}"
            aria-label={`${group.action} ${group.name.toLowerCase()}`}
          >
            <LoadingActionContent busy={dockerStore.isPruning} busyLabel="Pruning…" word="cleaning">
              {group.action}
            </LoadingActionContent>
          </Button>
        </li>
      {/each}
    </ul>

    <!-- Active Containers & Images Table -->
    {#if status?.containers && status.containers.length > 0}
      <div class="space-y-3 pt-2">
        <h3 class="text-meta font-semibold text-muted-foreground tracking-normal">
          Detected Containers ({status.containers.length})
        </h3>
        <div class="surface divide-y divide-border max-h-60 overflow-y-auto scroll-stable">
          {#each status.containers as container}
            <div class="flex items-center justify-between px-4 py-2.5 text-meta">
              <div class="space-y-0.5">
                <div class="flex items-center gap-2 font-medium text-foreground">
                  <span>{container.name}</span>
                  <span class="text-muted-foreground font-mono text-caption">({container.image})</span>
                </div>
                <div class="flex items-center gap-2 text-meta text-muted-foreground">
                  <span class={container.is_running ? 'text-success font-medium' : 'text-muted-foreground'}>
                    ● {container.state}
                  </span>
                </div>
              </div>
              <span class="tabular-nums text-muted-foreground">
                {formatBytes(container.size_bytes)}
              </span>
            </div>
          {/each}
        </div>
      </div>
    {/if}
  {/if}

  {#if confirmVolumePrune}
    <Dialog
      onCancel={() => (confirmVolumePrune = false)} initialFocus="#volume-prune-cancel"
      aria-labelledby="volume-prune-title" aria-describedby="volume-prune-description"
      size="sm" class="space-y-4"
      >
        <div class="flex items-start gap-3">
          <div class="mt-0.5 text-destructive"><AlertCircle size={20} /></div>
          <div>
            <h3 id="volume-prune-title" class="text-sm font-semibold">Prune unused Docker volumes?</h3>
            <p id="volume-prune-description" class="mt-1 text-meta leading-relaxed text-muted-foreground">
              Docker reports {formatBytes(overview?.volumes.reclaimable_bytes ?? 0)} as reclaimable. Volumes may contain persistent application data and cannot be restored by neati.
            </p>
          </div>
        </div>
        <div class="flex justify-end gap-2">
          <Button id="volume-prune-cancel" variant="ghost" size="sm" onclick={() => (confirmVolumePrune = false)}>Cancel</Button>
          <Button variant="destructive" size="sm" onclick={pruneVolumes}>Prune Volumes</Button>
        </div>
    </Dialog>
  {/if}
</div>
