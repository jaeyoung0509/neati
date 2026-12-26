<script lang="ts">
  import { FolderOpen } from '@lucide/svelte';
  import type { DeveloperArtifact } from '../../models/types';
  import { platformContextStore } from '../../stores/platformContext.svelte';
  import { cleanInclusionDetail, cleanInclusionLabel, idleDays } from '../../utils/cleanupRules';
  import {
    artifactScopeLabel,
    artifactStatusLabel,
    developerArtifactKindLabel,
    ecosystemLabel,
  } from '../../utils/developerArtifactKinds';
  import { formatBytes, formatTimeAgo } from '../../utils/format';
  import { canReveal, revealUnavailableReason, runReveal } from '../../utils/reveal';
  import { tauriShowInFileManager } from '../../utils/tauri';
  import Button from '../Button.svelte';

  interface Props {
    item: DeveloperArtifact;
    selected: boolean;
    busy: boolean;
    onToggle: () => void;
    onRevealError: (message: string | null) => void;
  }

  let { item, selected, busy, onToggle, onRevealError }: Props = $props();
  let kind = $derived(developerArtifactKindLabel(item.kind));
</script>

<article
  class={`developer-artifact-row flex items-start gap-3 border-l-2 px-4 py-3 transition-colors ${selected ? 'bg-accent/75' : 'hover:bg-secondary/55'} ${selected ? 'border-l-primary' : 'border-l-transparent'}`}
>
  <input
    type="checkbox"
    checked={selected}
    onchange={onToggle}
    disabled={!item.reviewable || busy}
    aria-label={`Select ${item.project_name} ${kind}${item.status === 'measurement_incomplete' ? ' with partial measurement warning' : ''}`}
    class="mt-1 accent-control"
  />
  <div class="min-w-0 flex-1 space-y-1">
    <div class="flex flex-wrap items-center gap-2">
      <span class="text-meta font-semibold">{item.project_name}</span>
      <span class="text-caption text-muted-foreground">{ecosystemLabel(item)} · {kind}</span>
      {#if item.status !== 'complete'}
        <span class={`rounded border px-1.5 py-0.5 text-caption ${item.status === 'measurement_incomplete' || item.status === 'observation_only' ? 'border-border bg-secondary/60 text-muted-foreground' : 'status-chip-destructive text-destructive'}`}>{artifactStatusLabel(item.status)}</span>
      {/if}
      {#if item.clean_inclusion !== 'not_offered' && item.status === 'complete'}
        <span
          class={`rounded border px-1.5 py-0.5 text-caption ${item.clean_inclusion === 'included' ? 'border-primary/40 bg-primary/10 text-foreground' : 'border-border bg-secondary/60 text-muted-foreground'}`}
          title={cleanInclusionDetail(item.clean_inclusion)}
          data-clean-inclusion={item.clean_inclusion}
        >{cleanInclusionLabel(item.clean_inclusion)}</span>
      {/if}
    </div>
    <div class="truncate font-mono text-caption text-muted-foreground" title={item.path}>{item.path}</div>
    <div class="flex flex-wrap gap-x-3 gap-y-1 text-meta text-muted-foreground">
      <span>{item.file_count.toLocaleString()} files</span>
      <span>Last changed {formatTimeAgo(item.newest_mtime ?? undefined)}</span>
      {#if idleDays(item.project_last_activity) !== null}
        <span>Project last worked on {formatTimeAgo(item.project_last_activity ?? undefined)}</span>
      {/if}
      <span>Observed unit: <span class="font-mono text-foreground">{artifactScopeLabel(item)}</span></span>
    </div>
    {#if item.incomplete_reason}
      <p class={`text-caption ${item.status === 'measurement_incomplete' || item.status === 'observation_only' ? 'text-muted-foreground' : 'text-destructive'}`}>
        {item.incomplete_reason}
      </p>
    {/if}
    <details class="text-caption text-muted-foreground">
      <summary class="w-fit cursor-pointer rounded-sm py-0.5 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring">
        Evidence and rebuild details
      </summary>
      <div class="mt-1 space-y-1 pl-2">
        <p>Evidence: {item.evidence.join(' · ')}</p>
        {#if item.rebuild_hint}<p>Rebuild: <span class="font-mono text-foreground">{item.rebuild_hint}</span></p>{/if}
      </div>
    </details>
  </div>
  <div class="min-w-16 shrink-0 pt-0.5 text-right">
    <span class="block text-body font-semibold tabular-nums text-foreground">{formatBytes(item.allocated_bytes)}</span>
    <span class="text-caption text-muted-foreground">allocated</span>
  </div>
  <Button
    variant="ghost"
    size="icon"
    class="h-7 w-7 shrink-0"
    disabled={!canReveal()}
    onclick={() => void runReveal(() => tauriShowInFileManager(item.path), onRevealError)}
    aria-label={`Show ${item.path} in file manager`}
    title={canReveal() ? platformContextStore.revealLabel : revealUnavailableReason()}
  >
    <FolderOpen size={13} />
  </Button>
</article>
