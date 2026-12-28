<script lang="ts">
  import type { ScanItem } from '../models/types';
  import { formatBytes, formatTimeAgo } from '../utils/format';
  import { cleanableBytes, isActionable, isAdvisory } from '../utils/cleanup';
  import { scanStore } from '../stores/scan.svelte';
  import { platformContextStore } from '../stores/platformContext.svelte';
  import { canReveal, revealUnavailableReason, runReveal } from '../utils/reveal';
  import { tauriShowInFileManager } from '../utils/tauri';
  import Button from './Button.svelte';
  import ToolLogo from './ToolLogo.svelte';
  import Checkbox from './Checkbox.svelte';
  import { FolderOpen } from '@lucide/svelte';

  interface Props {
    item: ScanItem;
  }

  let { item }: Props = $props();

  let cacheMetadata = $derived(item.cache_metadata ?? {
    provider: 'neati',
    management_mode: 'neati' as const,
    artifact_kind: 'temporary' as const,
    consequence: '',
    size_semantics: 'physical_reclaimable' as const,
    last_used_confidence: 'unknown' as const,
  });
  let cleanable = $derived(isActionable(item));
  let unestimated = $derived(cleanable && cleanableBytes(item) === 0);
  let isAdvisoryItem = $derived(isAdvisory(item));
  let isSelected = $derived(!!scanStore.selectedMap[item.id] && cleanable);
  let blockedReason = $derived(item.disposition?.reason ?? item.incomplete_reason ?? 'Cleanup blocked');
  // A refusal names this row and stays non-blocking: the row keeps its own
  // eligibility, and the reason states what the last cleanup did not cover.
  let refusalReason = $derived(scanStore.refusedItems[item.id] ?? null);

  // An item that cannot be cleaned must not present a reclaimable amount: its
  // size is informational, exactly like an `informational` size semantics.
  let sizePrefix = $derived.by(() => {
    if (!cleanable || cacheMetadata.size_semantics === 'informational') return '~ ';
    if (item.quality === 'partial' || cacheMetadata.size_semantics === 'conservative_lower_bound') {
      return '≥ ';
    }
    return '';
  });
  let sizeLabel = $derived(
    item.quality !== 'fresh' && (item.size.allocated ?? item.size.logical) === 0
      ? 'Unknown'
      : `${sizePrefix}${formatBytes(item.size.allocated ?? item.size.logical)}`
  );
  let revealError = $state<string | null>(null);

  function handleToggle() {
    if (!cleanable) return;
    scanStore.toggleItem(item.id);
  }

  function handleReveal(e: MouseEvent) {
    e.stopPropagation();
    revealError = null;
    void runReveal(() => tauriShowInFileManager(item.path), (message) => (revealError = message));
  }
</script>

<div class="row">
  {#if isAdvisoryItem}
    <span class="w-4 shrink-0" aria-hidden="true"></span>
  {:else}
    <Checkbox
      checked={isSelected}
      disabled={!scanStore.canClean || !cleanable}
      onchange={handleToggle}
      ariaLabel={!cleanable ? `${item.name}: ${blockedReason}` : `Select ${item.name}`}
      title={!cleanable ? blockedReason : undefined}
      class="shrink-0"
    />
  {/if}
  <ToolLogo names={[cacheMetadata.provider, item.name]} size={20} />

  <div class="min-w-0 flex-1">
    <p class="break-words">{item.name}</p>
    {#if refusalReason ?? item.disposition?.reason ?? item.incomplete_reason}
      {@const reason = refusalReason ?? item.disposition?.reason ?? item.incomplete_reason}
      <p class="line-clamp-1 text-meta" title={reason}><i class="status-mark mr-1.5 mb-0.5 text-[hsl(var(--warning-fill))]" aria-hidden="true"></i>{reason}</p>
    {/if}
    <p class="truncate text-meta text-muted-foreground" title={item.path}>
      {#if item.risk === 'rebuild' && cleanable && !refusalReason}May download or build again{' · '}{/if}{item.path}{#if item.file_count > 0}{' · '}{item.file_count.toLocaleString()} files{/if}{#if item.last_modified}{' · '}modified {formatTimeAgo(item.last_modified)}{/if}
    </p>
    {#if unestimated}
      <p class="text-meta text-muted-foreground">{cacheMetadata.provider} decides what is unused. Reclaim size is not estimated; {formatBytes(item.size.allocated ?? item.size.logical)} is the observed store size.</p>
    {/if}
    {#if revealError}<p role="alert" class="text-meta text-destructive">{revealError}</p>{/if}
  </div>

  <span class="shrink-0 text-right whitespace-nowrap tabular-nums {cleanable ? '' : 'text-muted-foreground'}">{unestimated ? 'Not estimated' : sizeLabel}</span>
  <span class="row-tools">
    <Button
      variant="ghost"
      size="icon"
      disabled={!canReveal()}
      onclick={handleReveal}
      aria-label={`Show ${item.name} in file manager`}
      title={canReveal() ? platformContextStore.revealLabel : revealUnavailableReason()}
    >
      <FolderOpen size={15} strokeWidth={1.6} aria-hidden="true" />
    </Button>
  </span>
</div>
