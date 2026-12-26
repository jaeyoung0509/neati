<script lang="ts">
  import { onMount, untrack } from 'svelte';
  import { AlertCircle, CheckSquare, Square, Trash2 } from '@lucide/svelte';
  import type { DeveloperArtifactScanResult } from '../../lib/models/types';
  import Button from '../../lib/components/Button.svelte';
  import Card from '../../lib/components/Card.svelte';
  import LoadingActionContent from '../../lib/components/LoadingActionContent.svelte';
  import LoadingState from '../../lib/components/LoadingState.svelte';
  import PageHeader from '../../lib/components/PageHeader.svelte';
  import RemovalOutcomeCard from '../../lib/components/RemovalOutcomeCard.svelte';
  import RemovalPlanCard from '../../lib/components/RemovalPlanCard.svelte';
  import WorktreeReview from '../../lib/components/WorktreeReview.svelte';
  import ArtifactRow from '../../lib/components/projects/ArtifactRow.svelte';
  import ProjectFoldersPanel from '../../lib/components/projects/ProjectFoldersPanel.svelte';
  import UninspectedFoldersNotice from '../../lib/components/projects/UninspectedFoldersNotice.svelte';
  import { ArtifactReviewStore } from '../../lib/stores/artifactReview.svelte';
  import { platformContextStore } from '../../lib/stores/platformContext.svelte';
  import { ProjectFoldersStore } from '../../lib/stores/projectFolders.svelte';
  import { developerArtifactKindLabel, isFrameworkOutput } from '../../lib/utils/developerArtifactKinds';
  import { formatBytes } from '../../lib/utils/format';
  import { countLabel, planSizeLabel } from '../../lib/utils/removalPlan';
  import TemporaryStorageView from './TemporaryStorageView.svelte';

  interface Props {
    onBack: () => void;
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
  let temporaryReviewOpen = $state(false);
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

{#if temporaryReviewOpen}
  <TemporaryStorageView onBack={() => temporaryReviewOpen = false} />
{:else}
<div class="space-y-5">
  <PageHeader
    title="Projects"
    subtitle="Build output and dependencies your tools can recreate. Source code, manifests and lockfiles are never removed."
  >
    {#snippet actions()}
      <Button variant="outline" size="sm" disabled={review.busy} onclick={() => temporaryReviewOpen = true}>Temporary folders</Button>
    {/snippet}
  </PageHeader>

  <ProjectFoldersPanel {folders} {review} {askForFirst} />

  {#if review.error}
    <div class="flex items-center gap-2.5 rounded-xl border status-chip-destructive p-3.5 text-meta text-destructive">
      <AlertCircle size={16} class="shrink-0" />
      <span>{review.error}</span>
    </div>
  {/if}

  {#if revealError}
    <div role="alert" class="flex items-center gap-2.5 rounded-xl border status-chip-destructive p-3.5 text-meta text-destructive">
      <AlertCircle size={16} class="shrink-0" />
      <span>{revealError}</span>
    </div>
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
      title="Generated-folder review ready"
      summary={`${countLabel(review.plan.item_count, 'selected artifact')} · ${planSizeLabel(review.plan)} allocated`}
      confirmLabel="Permanently delete generated folders"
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
      <div class="rounded-lg border border-border/70 bg-background/60 p-3">
        <p class="text-meta text-muted-foreground">Only the exact generated directories below will be permanently deleted. Project source and project configuration stay; verified generated metadata is deleted with its output.</p>
        {#if review.plannedItems.some((item) => isFrameworkOutput(item.kind))}<p class="mt-1 text-meta text-muted-foreground">Deletion cannot be undone from Trash. Rebuild verified generated outputs with their owning tools.</p>{/if}
        <div class="mt-2 max-h-32 space-y-1.5 overflow-y-auto scroll-stable">
          {#each review.plannedItems as item (item.id)}
            <div class="flex items-center justify-between gap-3 text-caption">
              <span class="min-w-0 truncate font-mono" title={item.path}>{item.path}</span>
              <span class="shrink-0 text-muted-foreground">{formatBytes(item.allocated_bytes)}</span>
            </div>
          {/each}
        </div>
      </div>
      {#snippet footer()}
        {#if review.planIsPartial}
          <div class="space-y-2 rounded-lg border status-chip-warning p-3 text-meta text-warning">
            <p class="font-medium">Some selected measurements are partial.</p>
            <p class="text-warning/90">The generated-folder scope and project evidence were verified, but one or more entries could not be measured. The displayed size and file count may be lower than the actual contents. Nested links are not followed.</p>
            <label class="flex items-start gap-2 text-warning">
              <input type="checkbox" bind:checked={review.partialConfirmed} class="mt-0.5 accent-warning" />
              <span>I understand the measurements may be partial and want to permanently delete the verified generated folder(s).</span>
            </label>
          </div>
        {/if}
      {/snippet}
    </RemovalPlanCard>
  {/if}

  {#if !askForFirst}
  <div class="flex flex-wrap items-end justify-between gap-3">
    <div>
      <h2 class="text-sm font-semibold">What neati found</h2>
      <p class="mt-0.5 text-meta text-muted-foreground">
        {#if review.result}
          {review.items.length} {review.items.length === 1 ? 'folder' : 'folders'} · {review.measuredCount} measured{review.uninspected.length > 0 ? ` · ${review.uninspected.length} uninspected` : ''}{review.result.cancelled ? ' · scan cancelled' : ''}{review.result.truncated ? ' · result cap reached' : ''}
        {:else}
          Rust, Node, Python, Java, PHP, Ruby, .NET, C++, Swift, Dart, Elixir, Terraform and Go projects.
        {/if}
      </p>
    </div>
    <div class="flex flex-wrap items-center gap-2">
      <label for="developer-artifact-sort" class="text-meta text-muted-foreground">Sort</label>
      <select id="developer-artifact-sort" bind:value={sortBy} class="h-8 rounded-lg border border-border bg-background px-2.5 text-meta">
        <option value="size">Largest first</option>
        <option value="activity">Most recently changed</option>
        <option value="project">Project name</option>
        <option value="type">Artifact type</option>
      </select>
      {#if review.items.length > 0}
        <Button variant="ghost" size="sm" onclick={() => review.selectAll()} disabled={review.busy}><CheckSquare size={13} /> Select rebuildable</Button>
        <Button variant="ghost" size="sm" onclick={() => review.deselectAll()} disabled={review.busy}><Square size={13} /> Clear</Button>
        <Button variant="primary" size="md" onclick={() => review.prepare()} disabled={review.busy || review.selectedIds.length === 0} class="gap-1.5">
          <LoadingActionContent busy={review.isPreparing} busyLabel="Reviewing…" word="working">
            <Trash2 size={14} aria-hidden="true" />Review {formatBytes(review.selectedBytes)}
          </LoadingActionContent>
        </Button>
      {/if}
    </div>
  </div>

  <details class="text-meta text-muted-foreground">
    <summary class="w-fit cursor-pointer rounded-sm focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring">What can be selected</summary>
    <p class="mt-1 max-w-prose">Choose one whole folder or generated child per directory. Verified framework caches can be deleted as whole units; deployment, offline, custom and unknown output is only observed. System, credential and media folders are never scanned.</p>
  </details>

  {#if sortedItems.length === 0}
    {#if review.isScanning}
      <LoadingState message={review.activity || 'Scanning project folders…'} word="scanning" detail="Build output and dependencies appear here as each project is measured." />
    {:else}
      <Card class="p-8 text-center text-meta text-muted-foreground">{review.result ? 'No build output or dependencies found in these folders.' : 'Scan your folders to see their build output and dependencies.'}</Card>
    {/if}
  {:else}
    <div class="developer-artifact-list overflow-hidden rounded-xl border border-border bg-card divide-y divide-border">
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
  {/if}
  {/if}

  <WorktreeReview />
</div>
{/if}
