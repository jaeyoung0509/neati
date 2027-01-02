<script lang="ts">
  import ConfirmDialog from '../../lib/components/ConfirmDialog.svelte';
  import Select from '../../lib/components/Select.svelte';
  import { onMount, tick, untrack } from 'svelte';
  import type { DeveloperArtifactScanResult } from '../../lib/models/types';
  import Button from '../../lib/components/Button.svelte';
  import EmptyState from '../../lib/components/EmptyState.svelte';
  import FloatBar from '../../lib/components/FloatBar.svelte';
  import LoadingActionContent from '../../lib/components/LoadingActionContent.svelte';
  import LoadingState from '../../lib/components/LoadingState.svelte';
  import PageHeader from '../../lib/components/PageHeader.svelte';
  import RemovalOutcomeCard from '../../lib/components/RemovalOutcomeCard.svelte';
  import ArtifactRow from '../../lib/components/projects/ArtifactRow.svelte';
  import ProjectFoldersPanel from '../../lib/components/projects/ProjectFoldersPanel.svelte';
  import UninspectedFoldersNotice from '../../lib/components/projects/UninspectedFoldersNotice.svelte';
  import { ArtifactReviewStore } from '../../lib/stores/artifactReview.svelte';
  import { platformContextStore } from '../../lib/stores/platformContext.svelte';
  import { ProjectFoldersStore } from '../../lib/stores/projectFolders.svelte';
  import { artifactQuestionRows, developerArtifactKindLabel, removalConsequence } from '../../lib/utils/developerArtifactKinds';
  import { countLabel, formatBytes } from '../../lib/utils/format';
  import { planSizeLabel } from '../../lib/utils/removalPlan';
  import InlineNotice from '../../lib/components/InlineNotice.svelte';

  interface Props {
    /**
     * The last scan result, when the route reopens this view with one. It seeds
     * the review list and the uninspected notice so a partial scan is explained
     * before the next scan finishes.
     */
    initialResult?: DeveloperArtifactScanResult | null;
  }

  let { initialResult = null }: Props = $props();

  type SortKey = 'size' | 'activity' | 'project' | 'type';

  // The last result seeds this visit once; every scan after that owns it.
  const review = new ArtifactReviewStore(untrack(() => initialResult));
  const folders = new ProjectFoldersStore(review);
  let sortBy = $state<SortKey>('size');
  let revealError = $state<string | null>(null);
  let answers = $state<HTMLElement>();

  onMount(() => {
    void platformContextStore.load();
    void folders.restore();
  });

  /** The button floats over a long list; why it asked nothing stands above it. */
  async function ask() {
    await review.prepare();
    if (review.plan) return;
    await tick();
    answers?.scrollIntoView({ block: 'center' });
  }

  /** Nothing saved, scanned or running: ask for the one folder that matters. */
  let askForFirst = $derived(
    folders.workspaces.length === 0 &&
      !folders.isRestoring &&
      !review.isScanning &&
      !review.result &&
      folders.refusals.length === 0
  );
  /** Only a scan can say that a folder holds nothing. */
  let empty = $derived(
    folders.workspaces.length > 0 && folders.selectedIds.length === 0
      ? { title: 'No folder chosen', description: 'Tick the folders to look through.' }
      : review.result && folders.selectedIds.every((id) => review.scannedIds.includes(id))
        ? review.result.cancelled
          ? { title: 'The scan stopped early', description: 'Nothing was found before that. Scan again to look through the rest.' }
          : review.emptied
            ? review.emptied === 'gone'
              ? { title: 'Nothing left here', description: 'Everything neati found in these folders is gone.' }
              : { title: 'Scan again to see what is left', description: 'Folders changed while others were deleted.' }
            : review.uninspected.length > 0
              ? { title: 'Nothing found where neati could look', description: 'The folders above were not checked.' }
              : { title: 'Nothing to rebuild here', description: 'No build output or dependencies found in these folders.' }
        : { title: 'Not scanned yet', description: 'Rust, Node, Python, Java, PHP, Ruby, .NET, C++, Swift, Dart, Elixir, Terraform and Go projects are recognized.' }
  );
  let totalBytes = $derived(review.items.reduce((sum, item) => sum + item.allocated_bytes, 0));
  let title = $derived(
    askForFirst
      ? 'Where do you keep your projects?'
      : totalBytes > 0
        ? `${formatBytes(totalBytes)} your tools can rebuild`
        : review.isScanning ? 'Looking through your projects' : 'Projects',
  );
  let subtitle = $derived(
    askForFirst
      ? 'neati remembers the folder and checks it for build output. Nothing is deleted until you review it.'
      : 'Idle build output is selected for you. neati asks before it takes any file of yours.',
  );
  let sortedItems = $derived(
    [...review.items].sort((left, right) => {
      if (sortBy === 'activity') return (right.newest_mtime ?? 0) - (left.newest_mtime ?? 0);
      if (sortBy === 'project') return left.project_name.localeCompare(right.project_name);
      if (sortBy === 'type') {
        return developerArtifactKindLabel(left.kind).localeCompare(developerArtifactKindLabel(right.kind));
      }
      return right.allocated_bytes - left.allocated_bytes;
    })
  );
</script>

<div class="space-y-5">
  <PageHeader {title} {subtitle} working={review.isScanning || review.isExecuting} />

  <ProjectFoldersPanel {folders} {review} {askForFirst} />

  {#if review.error || (review.leftOut && !review.plan)}
    <div class="space-y-3" bind:this={answers}>
      {#if review.error}<InlineNotice variant="destructive" message={review.error} />{/if}
      {#if review.leftOut && !review.plan}<InlineNotice message={review.leftOut} />{/if}
    </div>
  {/if}

  {#if revealError}
    <InlineNotice variant="destructive" message={revealError} />
  {/if}

  {#if review.uninspected.length > 0}
    <UninspectedFoldersNotice
      entries={review.uninspected}
      scanning={review.isScanning}
      canScan={!review.busy && folders.selectedIds.length > 0}
      onScan={() => folders.scan()}
    />
  {/if}

  {#if review.removal}
    <RemovalOutcomeCard result={review.removal} singular="folder" plural="folders">
      {#if review.relatedScopesChanged}<p class="mt-2 text-meta text-muted-foreground">Scan again to update the folders around it.</p>{/if}
    </RemovalOutcomeCard>
  {/if}

  {#if review.plan}
    <ConfirmDialog
      title={`Delete ${countLabel(review.plan.item_count, 'folder')}?`}
      detail={`This frees ${planSizeLabel(review.plan)}. ${removalConsequence(review.plannedItems)}`}
      items={artifactQuestionRows(review.plannedItems)}
      itemsLabel="What this deletes"
      consents={review.consents}
      tone="destructive" confirmLabel="Delete" busy={review.isExecuting} busyLabel="Deleting…" error={review.error}
      expiresAt={review.plan.expires_at} onExpiryAction={() => { review.dismissPlan(); void folders.scan(); }}
      onCancel={() => review.dismissPlan()}
      onConfirm={() => { review.consented = true; void review.execute(); }}
    >
      {#if review.leftOut}<p class="text-muted-foreground">{review.leftOut}</p>{/if}
    </ConfirmDialog>
  {/if}

  {#if !askForFirst}
    {#if sortedItems.length > 0}
      <section>
        <div class="flex flex-wrap items-center justify-between gap-3 pb-1.5 text-meta text-muted-foreground">
          <span>{countLabel(review.items.length, 'folder')}{review.measuredCount < review.discoveredCount ? ` · ${review.measuredCount} of ${review.discoveredCount} measured` : ''}{review.uninspected.length > 0 ? ` · ${review.uninspected.length} not checked` : ''}{review.result?.cancelled ? ' · scan stopped early' : ''}{review.result?.truncated ? ' · more than one scan can list' : ''}</span>
          <span class="flex items-center gap-1">
            <Button variant="ghost" size="xs" onclick={() => review.selectAll()} disabled={review.busy}>Select rebuildable</Button>
            <Button variant="ghost" size="xs" onclick={() => review.deselectAll()} disabled={review.busy}>Clear</Button>
            <Select
              id="developer-artifact-sort"
              ariaLabel="Sort"
              bind:value={sortBy}
              options={[
                { value: 'size', label: 'Largest first' },
                { value: 'activity', label: 'Most recently changed' },
                { value: 'project', label: 'Project name' },
                { value: 'type', label: 'Kind' },
              ]}
            />
          </span>
        </div>
        <div class="developer-artifact-list rows border-y border-border">
          {#each sortedItems as item (item.id)}
            <ArtifactRow
              {item}
              selected={review.selectedIdSet.has(item.id)}
              busy={review.busy}
              onToggle={() => review.toggle(item)}
              onRevealError={(message) => (revealError = message)}
            />
          {/each}
        </div>
      </section>
    {:else if review.isScanning}
      <LoadingState message={review.activity || 'Looking through your projects…'} word="scanning" detail="Build output and dependencies appear here as each project is measured." />
    {:else}
      <EmptyState title={empty.title} description={empty.description} />
    {/if}

    <details class="text-meta text-muted-foreground">
      <summary class="w-fit rounded-sm focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring">What can be selected</summary>
      <p class="mt-1 max-w-prose">Anything your tools can build or download again. Where a folder has parts, choose the whole folder or one part. Output neati does not recognize, or that a site may be served from, is only shown. System, password and media folders are never scanned.</p>
    </details>

    {#if review.selectedIds.length > 0 && !review.plan}
      <FloatBar label="Selected project folders">
        <p class="min-w-0 flex-1 tabular-nums">{formatBytes(review.selectedBytes)} selected<span class="block text-meta text-muted-foreground">{countLabel(review.selectedIds.length, 'folder')} · Deleted permanently</span></p>
        <Button size="lg" onclick={() => void ask()} disabled={review.busy}>
          <LoadingActionContent busy={review.isPreparing} busyLabel="Reviewing…" word="working">Review</LoadingActionContent>
        </Button>
      </FloatBar>
    {/if}
  {/if}
</div>
