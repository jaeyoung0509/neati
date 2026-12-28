<script lang="ts">
  import Select from '../../lib/components/Select.svelte';
  import { onMount, untrack } from 'svelte';
  import type { DeveloperArtifactScanResult } from '../../lib/models/types';
  import Button from '../../lib/components/Button.svelte';
  import EmptyState from '../../lib/components/EmptyState.svelte';
  import FloatBar from '../../lib/components/FloatBar.svelte';
  import LoadingActionContent from '../../lib/components/LoadingActionContent.svelte';
  import LoadingState from '../../lib/components/LoadingState.svelte';
  import PageHeader from '../../lib/components/PageHeader.svelte';
  import RemovalOutcomeCard from '../../lib/components/RemovalOutcomeCard.svelte';
  import PlanScopeList from '../../lib/components/PlanScopeList.svelte';
  import RemovalPlanCard from '../../lib/components/RemovalPlanCard.svelte';
  import ArtifactRow from '../../lib/components/projects/ArtifactRow.svelte';
  import ProjectFoldersPanel from '../../lib/components/projects/ProjectFoldersPanel.svelte';
  import UninspectedFoldersNotice from '../../lib/components/projects/UninspectedFoldersNotice.svelte';
  import { ArtifactReviewStore } from '../../lib/stores/artifactReview.svelte';
  import { platformContextStore } from '../../lib/stores/platformContext.svelte';
  import { ProjectFoldersStore } from '../../lib/stores/projectFolders.svelte';
  import { developerArtifactKindLabel, isFrameworkOutput } from '../../lib/utils/developerArtifactKinds';
  import { formatBytes } from '../../lib/utils/format';
  import { countLabel, planSizeLabel } from '../../lib/utils/removalPlan';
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

  onMount(() => {
    void platformContextStore.load();
    void folders.restore();
  });

  /** Nothing saved, scanned or running: ask for the one folder that matters. */
  let askForFirst = $derived(
    folders.workspaces.length === 0 &&
      !folders.isRestoring &&
      !review.isScanning &&
      !review.result &&
      folders.refusals.length === 0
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
      : 'Idle build output is selected for you. Source code, manifests and lockfiles are never removed.',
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

  {#if review.error}
    <InlineNotice variant="destructive" message={review.error} />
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
    <RemovalOutcomeCard result={review.removal} singular="artifact" plural="artifacts" sizeNote="free-space change not measured">
      {#if review.relatedScopesChanged}<p class="mt-2 text-meta text-muted-foreground">Scan again to refresh related parent and child output scopes.</p>{/if}
    </RemovalOutcomeCard>
  {/if}

  {#if review.plan}
    <RemovalPlanCard
      plan={review.plan}
      title="Ready to delete"
      summary={`${countLabel(review.plan.item_count, 'selected artifact')} · ${planSizeLabel(review.plan)} allocated`}
      confirmLabel="Delete permanently"
      note="One-shot plan. neati rechecks workspace identity, markers, exact artifact type, symlinks, and filesystem identity before each permanent deletion."
      expiredMessage="Plan expired. Scan again to refresh the inventory."
      expiryActionId="developer-artifact-expiry-action"
      expiryActionLabel="Scan again"
      onExpiryAction={() => { review.dismissPlan(); void folders.scan(); }}
      executing={review.isExecuting}
      confirmBlocked={review.planIsPartial && !review.partialConfirmed}
      onConfirm={() => review.execute()}
      onCancel={() => review.dismissPlan()}
    >
      <div class="space-y-2 text-meta text-muted-foreground">
        <p>Only the exact generated folders below are deleted, permanently. Project source and project configuration stay; verified generated metadata goes with its output.</p>
        {#if review.plannedItems.some((item) => isFrameworkOutput(item.kind))}<p>Deletion cannot be undone from Trash. Rebuild verified generated outputs with their owning tools.</p>{/if}
        <PlanScopeList
          rows={review.plannedItems.map((item) => ({ id: item.id, path: item.path, size: formatBytes(item.allocated_bytes) }))}
          label="Generated folders this deletes"
        />
      </div>
      {#snippet footer()}
        {#if review.planIsPartial}
          <div class="inset-surface space-y-2 p-3.5 text-meta">
            <p class="text-body"><i class="status-mark mr-2 mb-0.5 text-[hsl(var(--warning-fill))]" aria-hidden="true"></i>Some selected measurements are partial.</p>
            <p class="text-muted-foreground">The generated-folder scope and project evidence were verified, but one or more entries could not be measured. The displayed size and file count may be lower than the actual contents. Nested links are not followed.</p>
            <label class="flex items-start gap-2">
              <input type="checkbox" bind:checked={review.partialConfirmed} class="mt-0.5 accent-control" />
              <span>I understand the measurements may be partial and want to permanently delete the verified generated folder(s).</span>
            </label>
          </div>
        {/if}
      {/snippet}
    </RemovalPlanCard>
  {/if}

  {#if !askForFirst}
    {#if sortedItems.length > 0}
      <section>
        <div class="flex flex-wrap items-center justify-between gap-3 pb-1.5 text-meta text-muted-foreground">
          <span>{review.items.length} {review.items.length === 1 ? 'folder' : 'folders'} · {review.measuredCount} measured{review.uninspected.length > 0 ? ` · ${review.uninspected.length} uninspected` : ''}{review.result?.cancelled ? ' · scan cancelled' : ''}{review.result?.truncated ? ' · result cap reached' : ''}</span>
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
                { value: 'type', label: 'Artifact type' },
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
      <EmptyState title={review.result ? 'Nothing to rebuild here' : 'Not scanned yet'} description={review.result ? 'No build output or dependencies found in these folders.' : 'Rust, Node, Python, Java, PHP, Ruby, .NET, C++, Swift, Dart, Elixir, Terraform and Go projects are recognized.'} />
    {/if}

    <details class="text-meta text-muted-foreground">
      <summary class="w-fit rounded-sm focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring">What can be selected</summary>
      <p class="mt-1 max-w-prose">Choose one whole folder or generated child per directory. Verified framework caches can be deleted as whole units; deployment, offline, custom and unknown output is only observed. System, credential and media folders are never scanned.</p>
    </details>

    {#if review.selectedIds.length > 0 && !review.plan}
      <FloatBar label="Selected project folders">
        <p class="min-w-0 flex-1 tabular-nums">{formatBytes(review.selectedBytes)} selected<span class="block text-meta text-muted-foreground">{countLabel(review.selectedIds.length, 'folder')} · Deleted permanently</span></p>
        <Button size="lg" onclick={() => review.prepare()} disabled={review.busy}>
          <LoadingActionContent busy={review.isPreparing} busyLabel="Reviewing…" word="working">Review</LoadingActionContent>
        </Button>
      </FloatBar>
    {/if}
  {/if}
</div>
