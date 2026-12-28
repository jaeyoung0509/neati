<script lang="ts">
  import type { DeveloperArtifactUninspected } from '../../models/types';
  import { uninspectedReasonLabel, uninspectedStatusLabel } from '../../utils/developerArtifactKinds';
  import Button from '../Button.svelte';
  import Badge from '../Badge.svelte';
  import LoadingActionContent from '../LoadingActionContent.svelte';

  interface Props {
    entries: DeveloperArtifactUninspected[];
    scanning: boolean;
    canScan: boolean;
    onScan: () => void;
  }

  let { entries, scanning, canScan, onScan }: Props = $props();
</script>

<section class="space-y-2" role="status" data-testid="developer-artifact-uninspected-notice">
  <div class="flex flex-wrap items-center justify-between gap-3">
    <div>
      <p><i class="status-mark mr-2 mb-0.5 text-[hsl(var(--warning-fill))]" aria-hidden="true"></i>{entries.length} folder{entries.length === 1 ? '' : 's'} could not be inspected</p>
      <p class="text-meta text-muted-foreground">Result is partial: projects inside were not measured, so their build output and dependencies are missing here.</p>
    </div>
    <Button variant="secondary" size="sm" onclick={onScan} disabled={!canScan}>
      <LoadingActionContent busy={scanning} busyLabel="Scanning…" word="scanning">Scan again</LoadingActionContent>
    </Button>
  </div>
  <ul class="rows border-y border-border">
    {#each entries as entry (entry.path)}
      <li class="py-2.5">
        <p class="flex flex-wrap items-center gap-x-3">{entry.name}<Badge variant={entry.retryable ? 'warning' : 'secondary'}>{uninspectedStatusLabel(entry)}</Badge></p>
        <p class="text-meta text-muted-foreground">{uninspectedReasonLabel(entry.reason)}{entry.retryable ? ' Allow access, then scan again.' : ''}</p>
        <p class="truncate text-meta text-muted-foreground" title={entry.path}>{entry.path}</p>
      </li>
    {/each}
  </ul>
  {#if entries.some((entry) => entry.retryable && entry.reason === 'permission_denied')}
    <p class="text-meta text-muted-foreground">On macOS, allow neati under System Settings → Privacy &amp; Security → Files and Folders, then scan again.</p>
  {/if}
</section>
