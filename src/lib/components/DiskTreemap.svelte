<script lang="ts">
  import type { DiskMapFolder, DiskMapItem } from '../models/types';
  import { crewFor } from '../utils/diskMap';
  import { formatBytes } from '../utils/format';
  import { treemap } from '../utils/treemap';

  /** One folder's contents as areas. The list beside it says the same in rows. */
  interface Props {
    folder: DiskMapFolder;
    /** The item the pointer is on, here or in the list. */
    marked?: string | null;
    onOpen: (item: DiskMapItem) => void;
  }

  let { folder, marked = $bindable(null), onOpen }: Props = $props();

  const ASPECT = 2.5;
  /** More areas than this are specks nobody can point at. */
  const MOST = 24;

  interface Area { id: string; name: string; bytes: number; item: DiskMapItem | null }
  let areas = $derived.by((): Area[] => {
    const shown = folder.items.slice(0, MOST);
    const hidden = folder.items.slice(MOST).reduce((sum, item) => sum + item.bytes, 0) + folder.rest_bytes;
    const areas: Area[] = shown.map((item) => ({ id: item.id, name: item.name, bytes: item.bytes, item }));
    if (hidden > 0) areas.push({ id: 'rest', name: 'Smaller things', bytes: hidden, item: null });
    if (folder.elsewhere_bytes) areas.push({ id: 'elsewhere', name: 'macOS and more', bytes: folder.elsewhere_bytes, item: null });
    return areas.sort((left, right) => right.bytes - left.bytes);
  });
  let tiles = $derived(treemap(areas, (area) => area.bytes, ASPECT));
</script>

<div class="relative w-full overflow-hidden rounded-xl" style={`aspect-ratio: ${ASPECT}`} role="group" aria-label={`What is in ${folder.trail[folder.trail.length - 1].name}, by size`}>
  {#each tiles as tile (tile.item.id)}
    {@const area = tile.item}
    {@const named = tile.width > 8 && tile.height > 9}
    {@const sized = tile.width > 10 && tile.height > 17}
    {@const crew = crewFor(area.item?.known ?? null)}
    <div class="absolute p-[1.5px]" style={`left:${tile.x}%;top:${tile.y}%;width:${tile.width}%;height:${tile.height}%`}>
      <svelte:element
        this={area.item?.opens ? 'button' : 'div'}
        type={area.item?.opens ? 'button' : undefined}
        role={area.item?.opens ? undefined : 'img'}
        class="tile flex size-full flex-col items-start overflow-hidden rounded-md px-2.5 py-2 text-left {area.item ? '' : 'tile-rest'} {marked === area.id ? 'tile-marked' : ''} focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
        data-crew={crew}
        aria-label={`${area.name}, ${formatBytes(area.bytes)}`}
        title={`${area.name} · ${formatBytes(area.bytes)}`}
        onmouseenter={() => (marked = area.id)}
        onmouseleave={() => (marked = null)}
        onclick={area.item?.opens ? () => onOpen(area.item!) : undefined}
      >
        {#if named}<span class="block max-w-full truncate text-meta">{area.name}</span>{/if}
        {#if sized}<span class="block max-w-full truncate text-meta tabular-nums opacity-80">{formatBytes(area.bytes)}</span>{/if}
      </svelte:element>
    </div>
  {/each}
</div>

<style>
  /* Plain areas are the person's own. A colour is the crew member whose page
     can do something about it. */
  .tile {
    --tint: hsl(var(--foreground));
    --strength: 11%;
    background: color-mix(in oklab, var(--tint) var(--strength), transparent);
    transition: background-color 120ms ease-out;
  }
  .tile[data-crew='dusty'] { --tint: #9d94dd; --strength: 46%; }
  .tile[data-crew='bricks'] { --tint: #ea8558; --strength: 46%; }
  .tile[data-crew='twig'] { --tint: #7cc878; --strength: 46%; }
  .tile-rest { --strength: 4%; }
  .tile-marked { filter: brightness(0.93); }
</style>
