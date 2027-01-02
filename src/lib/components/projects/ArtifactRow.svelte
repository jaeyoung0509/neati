<script lang="ts">
  import Checkbox from '../Checkbox.svelte';
  import RevealButton from '../RevealButton.svelte';
  import type { DeveloperArtifact } from '../../models/types';
  import { cleanInclusionDetail, cleanInclusionLabel, idleDays } from '../../utils/cleanupRules';
  import {
    artifactScopeLabel,
    artifactStatusLabel,
    developerArtifactKindLabel,
    ecosystemLabel,
    otherFilesNote,
  } from '../../utils/developerArtifactKinds';
  import { formatBytes, formatTimeAgo } from '../../utils/format';
  import { tauriShowInFileManager } from '../../utils/tauri';
  import Badge from '../Badge.svelte';
  import ToolLogo from '../ToolLogo.svelte';

  interface Props {
    item: DeveloperArtifact;
    selected: boolean;
    busy: boolean;
    onToggle: () => void;
    onRevealError: (message: string | null) => void;
  }

  let { item, selected, busy, onToggle, onRevealError }: Props = $props();
  let kind = $derived(developerArtifactKindLabel(item.kind));
  /** Omitted when neither time could be read, instead of claiming "never". */
  let lastUse = $derived(
    idleDays(item.project_last_activity) !== null ? `Worked on ${formatTimeAgo(item.project_last_activity ?? undefined)}`
    : item.newest_mtime ? `Changed ${formatTimeAgo(item.newest_mtime)}` : null
  );
  let otherFiles = $derived(otherFilesNote(item));
  /** Partial and observation-only are facts about the reading, not failures. */
  let quiet = $derived(item.status === 'measurement_incomplete' || item.status === 'observation_only');
</script>

<article class="developer-artifact-row row items-start py-3">
  <Checkbox checked={selected} onchange={onToggle} disabled={!item.reviewable || busy} ariaLabel={`Select ${item.project_name} ${kind}${item.status === 'measurement_incomplete' ? ' with partial measurement warning' : ''}`} class="mt-0.5" />
  <ToolLogo names={[ecosystemLabel(item)]} size={20} />
  <div class="min-w-0 flex-1">
    <p class="flex flex-wrap items-center gap-x-3">
      <span>{item.project_name} <span class="text-muted-foreground">{kind}</span></span>
      {#if item.status !== 'complete'}<Badge variant={quiet ? 'secondary' : 'destructive'}>{artifactStatusLabel(item.status)}</Badge>{/if}
      {#if item.clean_inclusion !== 'not_offered' && item.status === 'complete'}
        <span title={cleanInclusionDetail(item.clean_inclusion)} data-clean-inclusion={item.clean_inclusion}><Badge variant={item.clean_inclusion === 'included' ? 'success' : 'secondary'}>{cleanInclusionLabel(item.clean_inclusion)}</Badge></span>
      {/if}
    </p>
    <p class="text-meta text-muted-foreground">
      {lastUse ? `${lastUse} · ` : ''}{item.file_count.toLocaleString()} {item.file_count === 1 ? 'file' : 'files'}
    </p>
    {#if otherFiles}<p class="text-meta break-words">{otherFiles}</p>{/if}
    {#if item.incomplete_reason}<p class="text-meta {quiet ? 'text-muted-foreground' : 'text-foreground'}">{item.incomplete_reason}</p>{/if}
    <details class="mt-0.5 text-meta text-muted-foreground">
      <summary class="w-fit rounded-sm focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring">Where it is and how to rebuild</summary>
      <div class="mt-1 space-y-1">
        <p class="break-all">{item.path}</p>
        {#if item.reviewable}<p>Deletes: {artifactScopeLabel(item)}</p>{/if}
        <p>How neati knows: {item.evidence.join(' · ')}</p>
        {#if item.other_files && item.other_files.length > 3}<p class="break-all">No build wrote: {item.other_files.join(' · ')}</p>{/if}
        {#if item.rebuild_hint}<p>Rebuild: <span class="font-mono text-foreground">{item.rebuild_hint}</span></p>{/if}
      </div>
    </details>
  </div>
  <span class="shrink-0 text-right tabular-nums">{formatBytes(item.allocated_bytes)}</span>
  <span class="row-tools -mt-1.5">
    <RevealButton name={item.path} reveal={() => tauriShowInFileManager(item.path)} onerror={onRevealError} />
  </span>
</article>
