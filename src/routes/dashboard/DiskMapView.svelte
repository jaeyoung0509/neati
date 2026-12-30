<script lang="ts">
  import { onMount } from 'svelte';
  import type { DiskMapItem } from '../../lib/models/types';
  import AnimatedValue from '../../lib/components/AnimatedValue.svelte';
  import Button from '../../lib/components/Button.svelte';
  import DiskTreemap from '../../lib/components/DiskTreemap.svelte';
  import InlineNotice from '../../lib/components/InlineNotice.svelte';
  import PageHeader from '../../lib/components/PageHeader.svelte';
  import StorageAccessSetup from '../../lib/components/StorageAccessSetup.svelte';
  import { diskMapStore as map } from '../../lib/stores/diskMap.svelte';
  import { platformContextStore } from '../../lib/stores/platformContext.svelte';
  import { placeNote } from '../../lib/utils/diskMap';
  import { formatBytes, formatTimeAgo } from '../../lib/utils/format';
  import { canReveal, revealUnavailableReason, runReveal } from '../../lib/utils/reveal';
  import { tauriRevealDiskMapItem } from '../../lib/utils/tauri';
  import { ChevronRight, File, Folder, FolderOpen, Package, RotateCw } from '@lucide/svelte';

  /** What fills this Mac, folder by folder (#615). It only shows. */
  let { onNavigateTab }: { onNavigateTab: (tab: string) => void } = $props();

  onMount(() => {
    void platformContextStore.load();
    void map.load();
  });

  let marked = $state<string | null>(null);
  let folder = $derived(map.folder);
  let here = $derived(folder ? folder.trail[folder.trail.length - 1] : null);
  let atTop = $derived(folder?.trail.length === 1);
  let note = $derived(placeNote(folder?.known ?? null));
  let title = $derived(
    map.measuring ? 'Measuring this Mac'
      : !folder || !here ? 'What fills this Mac?'
      : atTop ? `${formatBytes(folder.bytes + (folder.elsewhere_bytes ?? 0))} in use`
      : `${formatBytes(folder.bytes)} in ${here.name}`,
  );
  let subtitle = $derived(
    map.measuring ? undefined
      : !folder ? 'Every folder by its size, and what the big ones are. Looking changes nothing.'
      : atTop ? 'A coloured area has a page here that can help with it.' : note?.what,
  );
  const icons = { folder: Folder, package: Package, file: File };

  function open(item: DiskMapItem) {
    marked = null;
    void map.open(item.id);
  }
  function reveal(item: DiskMapItem) {
    map.error = null;
    void runReveal(() => tauriRevealDiskMapItem(item.id), (message) => (map.error = message));
  }
</script>

<div class="space-y-6">
  <PageHeader {title} {subtitle} working={map.measuring}>
    {#snippet actions()}
      {#if map.measuring}
        <Button variant="secondary" size="sm" disabled={map.stopping} onclick={() => void map.stop()}>{map.stopping ? 'Stopping…' : 'Stop'}</Button>
      {:else}
        {#if folder}<span class="text-meta text-muted-foreground">Measured {formatTimeAgo(folder.measured_at).toLowerCase()}</span>{/if}
        <Button variant={folder ? 'ghost' : 'primary'} size="sm" onclick={() => void map.measure()}>
          {#if folder}<RotateCw size={14} strokeWidth={1.6} aria-hidden="true" />{/if}{folder ? 'Measure again' : 'Measure'}
        </Button>
      {/if}
    {/snippet}
  </PageHeader>

  {#if map.error}<InlineNotice variant="destructive" message={map.error} onDismiss={() => (map.error = null)} />{/if}

  {#if map.measuring}
    <p class="text-meta tabular-nums text-muted-foreground" role="status">
      {#if map.progress}<AnimatedValue value={formatBytes(map.progress.bytes)} /> in {map.progress.files.toLocaleString()} files so far{:else}Starting…{/if}
    </p>
  {:else if folder && here}
    {#if !atTop}
      <nav class="-ml-2 flex flex-wrap items-center text-meta" aria-label="Folders above">
        {#each folder.trail as step, index (step.id)}
          {#if index > 0}<ChevronRight size={13} strokeWidth={1.6} class="text-muted-foreground" aria-hidden="true" />{/if}
          {#if index < folder.trail.length - 1}
            <Button variant="ghost" size="xs" class="text-muted-foreground" onclick={() => void map.open(step.id)}>{step.name}</Button>
          {:else}<span class="px-2" aria-current="page">{step.name}</span>{/if}
        {/each}
      </nav>
    {/if}
    {#if note?.page}
      {@const page = note.page}
      <Button variant="secondary" size="sm" onclick={() => onNavigateTab(page.route)}>Open {page.label}</Button>
    {/if}

    {#if folder.items.length > 0}
      <DiskTreemap {folder} bind:marked onOpen={open} />
      <ul class="rows border-y border-border" aria-label={`Largest in ${here.name}`}>
        {#each folder.items as item (item.id)}
          {@const about = placeNote(item.known)}
          {@const Icon = icons[item.kind]}
          <li class="row group min-h-[52px] rounded-md {marked === item.id ? 'bg-secondary' : ''}" onmouseenter={() => (marked = item.id)} onmouseleave={() => (marked = null)}>
            <Icon size={17} strokeWidth={1.5} class="shrink-0 text-muted-foreground" aria-hidden="true" />
            <div class="min-w-0 flex-1">
              {#if item.opens}
                <button type="button" class="block max-w-full truncate rounded-sm text-left hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring" onclick={() => open(item)}>{item.name}</button>
              {:else}<p class="truncate" title={item.name}>{item.name}</p>{/if}
              {#if about}<p class="truncate text-meta text-muted-foreground">{about.what}</p>{/if}
            </div>
            {#if about?.page}
              {@const page = about.page}
              <Button variant="outline" size="xs" aria-label={`Open ${page.label} for ${item.name}`} onclick={() => onNavigateTab(page.route)}>{page.label}</Button>
            {/if}
            <span class="w-20 shrink-0 text-right tabular-nums">{formatBytes(item.bytes)}</span>
            <span class="row-tools mr-0">
              <Button variant="ghost" size="icon" disabled={!canReveal()} aria-label={`Show ${item.name} in file manager`} title={canReveal() ? platformContextStore.revealLabel : revealUnavailableReason()} onclick={() => reveal(item)}>
                <FolderOpen size={15} strokeWidth={1.6} aria-hidden="true" />
              </Button>
            </span>
          </li>
        {/each}
      </ul>
    {:else}
      <p class="border-y border-border py-8 text-center text-meta text-muted-foreground">Only small files in here.</p>
    {/if}

    {#if atTop}
      <details class="text-meta text-muted-foreground">
        <summary class="w-fit rounded-sm focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring">How this is counted</summary>
        <p class="max-w-prose pt-2 text-pretty">Sizes are what files take on the disk. Two copies macOS stores once are counted twice, so folders can add up to more than they free. Files that are only in iCloud count as nothing. Snapshots, macOS and folders only an administrator may read are in “macOS and more”.</p>
      </details>
      {#if folder.unread > 0}
        <p class="text-meta text-muted-foreground">{folder.unread} {folder.unread === 1 ? 'folder' : 'folders'} in your home could not be read.</p>
        <StorageAccessSetup compact />
      {/if}
    {/if}
  {/if}
</div>
