<script lang="ts">
  import type { ScanItem } from '../../models/types';
  import { scanStore } from '../../stores/scan.svelte';
  import { cacheNames } from '../../utils/cachePiles';
  import { cleanableBytes } from '../../utils/cleanup';
  import { formatBytes } from '../../utils/format';
  import Checkbox from '../Checkbox.svelte';
  import ToolLogo from '../ToolLogo.svelte';

  /** One cache: whose it is, what it is, and what removing it gives back. */
  let { item, disabled = false }: { item: ScanItem; disabled?: boolean } = $props();
  let bytes = $derived(cleanableBytes(item));
  let consequence = $derived(item.cache_metadata?.consequence?.trim() || item.description);
</script>

<li class="row" data-cache-item={item.id}>
  <Checkbox
    class="h-8 w-6 shrink-0"
    checked={!!scanStore.selectedMap[item.id]}
    {disabled}
    ariaLabel={`Select ${item.name}, ${bytes > 0 ? formatBytes(bytes) : 'size not estimated'}`}
    onchange={(checked) => scanStore.setItemSelected(item.id, checked)}
  />
  <ToolLogo names={cacheNames(item)} size={20} />
  <span class="min-w-0 flex-1" title={item.path}>
    <span class="block truncate text-body">{item.name}</span>
    {#if consequence}<span class="block truncate text-caption text-muted-foreground">{consequence}</span>{/if}
  </span>
  <span class="shrink-0 text-body tabular-nums {bytes > 0 ? '' : 'text-muted-foreground'}">{bytes > 0 ? formatBytes(bytes) : 'Not estimated'}</span>
</li>
