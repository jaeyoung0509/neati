<script lang="ts">
  import { AlertCircle, RefreshCw } from '@lucide/svelte';
  import type { DeveloperArtifactUninspected } from '../../models/types';
  import { uninspectedReasonLabel, uninspectedStatusLabel } from '../../utils/developerArtifactKinds';
  import Button from '../Button.svelte';
  import Card from '../Card.svelte';
  import LoadingActionContent from '../LoadingActionContent.svelte';

  interface Props {
    entries: DeveloperArtifactUninspected[];
    scanning: boolean;
    canScan: boolean;
    onScan: () => void;
  }

  let { entries, scanning, canScan, onScan }: Props = $props();
</script>

<div role="status" data-testid="developer-artifact-uninspected-notice">
  <Card class="space-y-3 status-panel-warning p-4">
    <div class="flex items-start gap-2.5">
      <AlertCircle size={16} class="mt-0.5 shrink-0 text-warning" />
      <div class="min-w-0 flex-1 space-y-2">
        <div class="flex flex-wrap items-center justify-between gap-2">
          <span class="text-meta font-medium text-warning">
            {entries.length} folder{entries.length === 1 ? '' : 's'} could not be inspected
          </span>
          <span class="text-meta text-warning/90">Result is partial</span>
        </div>
        <p class="text-meta text-muted-foreground">
          Projects inside these folders were not measured, so their build output and dependencies are missing from this result.
        </p>
        <div class="space-y-1.5">
          {#each entries as entry (entry.path)}
            <div class="rounded-lg border border-border/70 bg-background/60 p-2.5 text-caption">
              <div class="flex flex-wrap items-center justify-between gap-2">
                <span class="font-medium text-foreground">{entry.name}</span>
                <span class={`rounded border px-1.5 py-0.5 ${entry.retryable ? 'status-chip-warning text-warning' : 'border-border bg-secondary text-muted-foreground'}`}>
                  {uninspectedStatusLabel(entry)}
                </span>
              </div>
              <div class="mt-1 truncate font-mono text-muted-foreground" title={entry.path}>{entry.path}</div>
              <p class="mt-1 text-muted-foreground">
                {uninspectedReasonLabel(entry.reason)}
                {entry.retryable ? ' Allow access, then scan again.' : ''}
              </p>
            </div>
          {/each}
        </div>
        {#if entries.some((entry) => entry.retryable && entry.reason === 'permission_denied')}
          <p class="text-meta text-muted-foreground">
            On macOS, allow neati under System Settings → Privacy &amp; Security → Files and Folders, then scan again.
          </p>
        {/if}
        <Button
          variant="outline"
          size="sm"
          class="gap-1.5"
          onclick={onScan}
          disabled={!canScan}
        >
          <LoadingActionContent busy={scanning} busyLabel="Scanning…" word="scanning">
            <RefreshCw size={13} aria-hidden="true" />Scan again
          </LoadingActionContent>
        </Button>
      </div>
    </div>
  </Card>
</div>
