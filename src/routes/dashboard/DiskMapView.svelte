<script lang="ts">
  import { onMount } from 'svelte';
  import type { DiskMapItem } from '../../lib/models/types';
  import AnimatedValue from '../../lib/components/AnimatedValue.svelte';
  import Button from '../../lib/components/Button.svelte';
  import DiskRing from '../../lib/components/DiskRing.svelte';
  import InlineNotice from '../../lib/components/InlineNotice.svelte';
  import PageHeader from '../../lib/components/PageHeader.svelte';
  import StorageAccessSetup from '../../lib/components/StorageAccessSetup.svelte';
  import { diskMapStore as map } from '../../lib/stores/diskMap.svelte';
  import { platformContextStore } from '../../lib/stores/platformContext.svelte';
  import { insideNote, placeNote } from '../../lib/utils/diskMap';
  import { ringPieces } from '../../lib/utils/diskRing';
  import { formatBytes, formatTimeAgo } from '../../lib/utils/format';
  import { canReveal, revealUnavailableReason, runReveal } from '../../lib/utils/reveal';
  import { tauriRevealDiskMapItem } from '../../lib/utils/tauri';
  import { ChevronRight, FolderOpen, RotateCw } from '@lucide/svelte';

  /** What fills this Mac, folder by folder (#615, #618). It only shows. */
  let { onNavigateTab }: { onNavigateTab: (tab: string) => void } = $props();

  onMount(() => {
    void platformContextStore.load();
    void map.load();
  });

  /** The piece the pointer is on, in the ring or in the list. */
  let marked = $state<string | null>(null);
  let asked = $state(false);
  let folder = $derived(map.folder);
  let here = $derived(folder ? folder.trail[folder.trail.length - 1] : null);
  let atTop = $derived(folder?.trail.length === 1);
  let note = $derived(placeNote(folder?.known ?? null));
  let title = $derived(
    map.measuring ? 'Measuring this Mac'
      : !folder || !here ? 'What fills this Mac?'
      : atTop ? 'What fills this Mac'
      : here.name,
  );
  let subtitle = $derived(
    map.measuring ? undefined
      : !folder ? 'Every folder by its size, and what the big ones are. Looking changes nothing.'
      : atTop ? 'Press a piece to look inside it.' : note?.what,
  );
  let pieces = $derived(folder ? ringPieces(folder) : []);
  let branch = $derived(pieces.find((piece) => piece.id === marked)?.branch ?? null);
  /** The ring's own pieces first; the small ones wait until asked for. */
  let large = $derived(pieces.filter((piece) => piece.level === 0));
  let small = $derived(folder ? folder.items.slice(large.filter((piece) => piece.item).length) : []);

  /** Where nothing is large, the small things are the answer. */
  let everything = $derived(asked || !large.some((piece) => piece.item));

  function open(id: string) {
    marked = null;
    asked = false;
    void map.open(id);
  }
  function reveal(item: DiskMapItem) {
    map.error = null;
    void runReveal(() => tauriRevealDiskMapItem(item.id), (message) => (map.error = message));
  }
</script>

{#snippet row(item: DiskMapItem, hue: number | null)}
  {@const about = placeNote(item.known)}
  {@const line = about?.what ?? insideNote(item)}
  <li class="row relative min-h-[48px] rounded-md {branch === item.id ? 'bg-secondary' : ''}" onmouseenter={() => (marked = item.id)} onmouseleave={() => (marked = null)}>
    <span class="dot" data-hue={hue ?? 'plain'} aria-hidden="true"></span>
    <div class="min-w-0 flex-1">
      {#if item.opens}
        <button type="button" class="block max-w-full truncate rounded-sm text-left hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring" onclick={() => open(item.id)}>{item.name}</button>
      {:else}<p class="truncate" title={item.name}>{item.name}</p>{/if}
      {#if line}<p class="truncate text-meta text-muted-foreground" title={line}>{line}</p>{/if}
    </div>
    <span class="row-tools tools">
      {#if about?.page}
        {@const page = about.page}
        <Button variant="outline" size="xs" aria-label={`Open ${page.label} for ${item.name}`} onclick={() => onNavigateTab(page.route)}>{page.label}</Button>
      {/if}
      <Button variant="ghost" size="icon" disabled={!canReveal()} aria-label={`Show ${item.name} in file manager`} title={canReveal() ? platformContextStore.revealLabel : revealUnavailableReason()} onclick={() => reveal(item)}>
        <FolderOpen size={15} strokeWidth={1.6} aria-hidden="true" />
      </Button>
    </span>
    <span class="w-[4.5rem] shrink-0 text-right tabular-nums">{formatBytes(item.bytes)}</span>
  </li>
{/snippet}

{#snippet above()}
  <nav class="-ml-1.5 flex flex-wrap items-center" aria-label="Folders above">
    {#each folder?.trail.slice(0, -1) ?? [] as step, index (step.id)}
      {#if index > 0}<ChevronRight size={13} strokeWidth={1.6} aria-hidden="true" />{/if}
      <button type="button" class="rounded-sm px-1.5 hover:text-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring" onclick={() => open(step.id)}>{step.name}</button>
    {/each}
  </nav>
{/snippet}

<div class="page-wide space-y-5">
  <PageHeader {title} {subtitle} badge={folder && !atTop && !map.measuring ? above : undefined} working={map.measuring}>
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
    {#if folder.items.length > 0}
      <div class="map">
        <div class="picture"><DiskRing {folder} {pieces} bind:marked onOpen={(item) => open(item.id)} onBack={open} /></div>
        <div class="list">
          <ul class="rows" aria-label={`Largest in ${here.name}`}>
            {#each large as piece (piece.id)}
              {#if piece.item}{@render row(piece.item, piece.hue)}
              {:else}
                <li class="row min-h-[48px] rounded-md {branch === piece.id ? 'bg-secondary' : ''}" onmouseenter={() => (marked = piece.id)} onmouseleave={() => (marked = null)}>
                  <span class="dot" data-hue="plain" aria-hidden="true"></span>
                  <span class="min-w-0 flex-1 truncate text-muted-foreground">{piece.name}</span>
                  {#if piece.id === 'smaller' && small.length > 0 && small.length < folder.items.length}
                    <Button variant="ghost" size="xs" aria-expanded={everything} onclick={() => (asked = !asked)}>{everything ? 'Show less' : 'Show'}</Button>
                  {/if}
                  <span class="shrink-0 text-right tabular-nums text-muted-foreground">{formatBytes(piece.bytes)}</span>
                </li>
                {#if piece.id === 'smaller' && everything}{#each small as item (item.id)}{@render row(item, null)}{/each}{/if}
              {/if}
            {/each}
          </ul>
          {#if note?.page}
            {@const page = note.page}
            <Button variant="secondary" size="sm" class="ml-2.5 mt-4" onclick={() => onNavigateTab(page.route)}>Open {page.label}</Button>
          {/if}
        </div>
      </div>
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

<style>
  .map { display: grid; gap: 28px; align-items: start; }
  .list { min-width: 0; margin-inline: -10px; }
  .list :global(.row) { padding-inline: 10px; }
  .picture { width: min(100%, 24rem); margin-inline: auto; }
  /* What can be done with a row lies over its text while the row is pointed at. */
  .tools { position: absolute; right: 6rem; padding-left: 10px; margin: 0; opacity: 0; background: hsl(var(--secondary)); }
  .row:is(:hover, :focus-within) .tools { opacity: 1; }
  .row:focus-within { background: hsl(var(--secondary)); }
  .dot { width: 11px; height: 11px; flex: none; border-radius: 4.5px; background: var(--hue); }
  @container (min-width: 34rem) {
    .map { grid-template-columns: minmax(0, 1.08fr) minmax(0, 1fr); gap: clamp(24px, 5cqw, 52px); }
    /* The list can be long; the picture stays beside it. */
    .picture { width: 100%; position: sticky; top: 12px; }
  }
</style>
