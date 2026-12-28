<script lang="ts">
  import LoadingState from '../../lib/components/LoadingState.svelte';
  import { onMount } from 'svelte';
  import { dockerStore } from '../../lib/stores/docker.svelte';
  import { platformContextStore } from '../../lib/stores/platformContext.svelte';
  import { formatBytes } from '../../lib/utils/format';
  import { withMinimumDuration } from '../../lib/utils/async';
  import Dialog from '../../lib/components/Dialog.svelte';
  import Button from '../../lib/components/Button.svelte';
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

  let title = $derived.by(() => {
    if (!overview || !status?.is_running) return 'Containers';
    // Volumes may hold data, so they are never part of what Docker can spare.
    const spare = overview.build_cache.reclaimable_bytes + overview.images.reclaimable_bytes + overview.containers.reclaimable_bytes;
    return spare > 0 ? `Docker can spare ${formatBytes(spare)}` : 'Docker is tidy';
  });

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
  <PageHeader {title} subtitle={status?.is_running && status.version ? `Running · ${status.version}` : 'Build cache, images, containers and volumes that Docker keeps.'} working={dockerStore.isPruning || dockerStore.isLoading}>
    {#snippet actions()}
      <Button
        variant="ghost"
        size="sm"
        disabled={isRefreshing || dockerStore.isLoading || dockerStore.isPruning}
        onclick={handleRefresh}
      >
        <LoadingActionContent busy={isRefreshing || dockerStore.isLoading} busyLabel="Refreshing…">
          <RotateCw size={14} strokeWidth={1.6} aria-hidden="true" /><span>Refresh</span>
        </LoadingActionContent>
      </Button>
    {/snippet}
  </PageHeader>

  {#if dockerStore.error}
    <InlineNotice
      variant="destructive"
      message={dockerStore.error}
      onDismiss={() => (dockerStore.error = null)}
    />
  {/if}

  {#if !status && !dockerStore.error}
    <LoadingState message="Checking Docker…" word="scanning" />
  {:else if !status?.is_running}
    <EmptyState
      title={status && !status.is_available ? 'Docker isn’t installed' : 'Docker isn’t running'}
      description={platformContextStore.containerRuntimeHint
        ? `Start ${platformContextStore.containerRuntimeHint} to see what it keeps.`
        : 'Start a container runtime to see what it keeps.'}
    />
  {:else if overview}
    <ul class="rows border-y border-border" aria-label="Docker storage">
      {#each groups as group (group.id)}
        {@const Icon = group.icon}
        <li class="row">
          <Icon size={18} strokeWidth={1.5} class="shrink-0 text-muted-foreground" aria-hidden="true" />
          <div class="min-w-0 flex-1">
            <p class="text-body">{group.name}</p>
            <p class="text-meta text-muted-foreground">
              {group.detail} · <span class={group.risk.tone}>{group.risk.label}</span>
            </p>
          </div>
          <span class="shrink-0 text-body tabular-nums">{group.amount}</span>
          <Button
            variant="secondary"
            size="sm"
            disabled={dockerStore.isPruning || !group.ready}
            onclick={group.onclean}
            class="min-w-[84px] shrink-0 {group.id === 'volumes' ? 'danger' : ''}"
            aria-label={`${group.action} ${group.name.toLowerCase()}`}
          >
            <LoadingActionContent busy={dockerStore.isPruning} busyLabel="Pruning…" word="cleaning">
              {group.action}
            </LoadingActionContent>
          </Button>
        </li>
      {/each}
    </ul>

    {#if status?.containers && status.containers.length > 0}
      <section class="pt-3">
        <h2 class="pb-2 text-body">{status.containers.length} {status.containers.length === 1 ? 'container' : 'containers'}</h2>
        <ul class="rows border-y border-border">
          {#each status.containers as container}
            <li class="row">
              <div class="min-w-0 flex-1">
                <p class="truncate">{container.name}</p>
                <p class="truncate text-meta text-muted-foreground">{container.image}</p>
              </div>
              <Badge variant={container.is_running ? 'success' : 'secondary'}>{container.state}</Badge>
              <span class="w-20 shrink-0 text-right tabular-nums">{formatBytes(container.size_bytes)}</span>
            </li>
          {/each}
        </ul>
      </section>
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
