<script lang="ts">
  import type { ScanItem } from '../../models/types';
  import { scanStore } from '../../stores/scan.svelte';
  import { cacheLogo } from '../../utils/cacheOwner';
  import { cleanableBytes } from '../../utils/cleanup';
  import { formatBytes } from '../../utils/format';
  import { shortPath } from '../../utils/installedApps';
  import Checkbox from '../Checkbox.svelte';
  import ToolLogo from '../ToolLogo.svelte';

  /** One cache: whose it is, what it is, and what removing it gives back. */
  let { item, disabled = false, placed = false }: {
    item: ScanItem;
    disabled?: boolean;
    /** Another row has the same name, so this one says where it is instead. */
    placed?: boolean;
  } = $props();
  let bytes = $derived(cleanableBytes(item));
  let note = $derived(placed ? shortPath(item.path) : item.description || item.cache_metadata?.consequence);
</script>

<li class="row" data-cache-item={item.id}>
  <Checkbox
    class="h-8 w-6 shrink-0"
    checked={!!scanStore.selectedMap[item.id]}
    {disabled}
    ariaLabel={`Select ${item.name}${placed ? ` in ${note}` : ''}, ${bytes > 0 ? formatBytes(bytes) : 'size not estimated'}`}
    onchange={(checked) => scanStore.setItemSelected(item.id, checked)}
  />
  <ToolLogo {...cacheLogo(item)} size={20} />
  <span class="min-w-0 flex-1" title={item.path}>
    <span class="block truncate text-body">{item.name}</span>
    {#if note}<span class="block truncate text-caption text-muted-foreground">{note}</span>{/if}
  </span>
  <span class="shrink-0 text-body tabular-nums {bytes > 0 ? '' : 'text-muted-foreground'}">{bytes > 0 ? formatBytes(bytes) : 'Not estimated'}</span>
</li>
