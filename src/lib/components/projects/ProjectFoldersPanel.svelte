<script lang="ts">
  import { FolderOpen, RefreshCw, X } from '@lucide/svelte';
  import type { DeveloperWorkspaceSuggestion } from '../../models/types';
  import type { ArtifactReviewStore } from '../../stores/artifactReview.svelte';
  import type { ProjectFoldersStore } from '../../stores/projectFolders.svelte';
  import { suggestionFacts } from '../../utils/developerArtifactKinds';
  import Button from '../Button.svelte';
  import Card from '../Card.svelte';
  import InlineNotice from '../InlineNotice.svelte';
  import LoadingActionContent from '../LoadingActionContent.svelte';
  import LoadingIndicator from '../LoadingIndicator.svelte';

  interface Props {
    folders: ProjectFoldersStore;
    review: ArtifactReviewStore;
    /** Nothing saved, scanned or running: ask for the one folder that matters. */
    askForFirst: boolean;
  }

  let { folders, review, askForFirst }: Props = $props();

  function suggestionTitle(suggestion: DeveloperWorkspaceSuggestion): string {
    return `Add ${suggestion.display_path} and scan it. ${suggestionFacts(suggestion)}`;
  }
</script>

{#if folders.saveError}
  <InlineNotice variant="warning" title="Project folders were not saved" message={folders.saveError} onDismiss={() => (folders.saveError = null)} />
{/if}

{#if askForFirst}
  <!-- One obvious start (#548): a remembered folder is what both this view and
       one-button Clean read. Everything else waits until there is one. -->
  <Card class="space-y-4 p-6">
    <div>
      <h2 class="text-title font-semibold tracking-tight">Where do you keep your projects?</h2>
      <p class="mt-1 text-body text-muted-foreground">neati remembers the folder and checks it for build output. Nothing is deleted until you review it.</p>
    </div>
    {#if folders.suggestions.length > 0}
      {@const [top, ...others] = folders.suggestions}
      <div class="flex flex-wrap items-center gap-2" aria-label="Suggested project folders">
        <Button variant="primary" size="md" onclick={() => folders.addSuggested(top.path)} disabled={review.busy} class="max-w-full gap-1.5" title={suggestionTitle(top)}>
          <FolderOpen size={14} aria-hidden="true" /><span class="truncate">Add {top.display_path}</span>
        </Button>
        <Button variant="outline" size="md" onclick={folders.choose} disabled={review.busy}>Choose another folder…</Button>
      </div>
      <p class="text-meta text-muted-foreground">{suggestionFacts(top)}</p>
      {#if others.length > 0}
        <div class="flex flex-wrap items-center gap-2">
          <span class="text-meta text-muted-foreground">Also found</span>
          {#each others as suggestion (suggestion.path)}
            <Button variant="outline" size="sm" onclick={() => folders.addSuggested(suggestion.path)} disabled={review.busy} class="max-w-full" title={suggestionTitle(suggestion)}>
              <span class="truncate font-mono">{suggestion.display_path}</span>
            </Button>
          {/each}
        </div>
      {/if}
    {:else}
      <Button variant="primary" size="md" onclick={folders.choose} disabled={review.busy} class="gap-1.5"><FolderOpen size={14} aria-hidden="true" />Choose folder…</Button>
    {/if}
    <p class="border-t border-border pt-3 text-meta text-muted-foreground">
      Not sure? <button type="button" class="rounded font-medium text-primary hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring" onclick={folders.scanHome}>Scan your home folder once</button>. It is not remembered and is not part of Clean.
    </p>
  </Card>
{:else}
  <Card class="p-5 space-y-4">
    <div class="flex flex-wrap items-start justify-between gap-3">
      <div>
        <h2 class="text-sm font-semibold">Project folders</h2>
        <p class="mt-1 text-meta text-muted-foreground">Idle build output is preselected. You review before anything is deleted.</p>
      </div>
      <div class="flex flex-wrap items-center gap-2">
        {#if review.isScanning && review.activeScanId}
          <Button variant="outline" size="md" onclick={() => review.cancel()} disabled={review.isStopping} class="gap-1.5">
            <LoadingActionContent busy={review.isStopping} busyLabel="Stopping…" word="working">
              <X size={14} />
              Cancel
            </LoadingActionContent>
          </Button>
        {/if}
        <Button variant="outline" size="md" onclick={folders.choose} disabled={review.busy} class="gap-1.5">
          <FolderOpen size={14} />
          Add folder
        </Button>
        <Button variant="secondary" size="md" onclick={() => folders.scan()} disabled={review.busy || folders.selectedIds.length === 0} class="gap-1.5">
          <LoadingActionContent busy={review.isScanning} busyLabel="Scanning…" word="scanning">
            <RefreshCw size={14} aria-hidden="true" />{folders.selectedIds.length === folders.workspaces.length ? 'Scan again' : 'Scan selected'}
          </LoadingActionContent>
        </Button>
      </div>
    </div>

    {#if folders.suggestions.length > 0}
      <div class="flex flex-wrap items-center gap-2" aria-label="Suggested project folders">
        <span class="text-meta text-muted-foreground">Suggested</span>
        {#each folders.suggestions as suggestion (suggestion.path)}
          <Button
            variant="outline"
            size="sm"
            onclick={() => folders.addSuggested(suggestion.path)}
            disabled={review.busy}
            class="max-w-full gap-1.5"
            title={suggestionTitle(suggestion)}
          >
            <FolderOpen size={13} aria-hidden="true" />
            <span class="truncate font-mono">{suggestion.display_path}</span>
            <span class="shrink-0 text-muted-foreground">· {suggestion.project_count} {suggestion.project_count === 1 ? 'project' : 'projects'}</span>
            {#if suggestion.agent_sessions > 0}
              <span class="shrink-0 text-muted-foreground">· {suggestion.agent_sessions} agent {suggestion.agent_sessions === 1 ? 'session' : 'sessions'}</span>
            {/if}
          </Button>
        {/each}
      </div>
    {/if}

    {#if folders.refusals.length > 0}
      <div class="status-panel-warning space-y-1 rounded-lg border p-3 text-meta" role="status">
        {#each folders.refusals as refusal (refusal.path)}
          <div class="flex flex-wrap items-center justify-between gap-2">
            <span class="min-w-0 break-all"><span class="font-mono">{refusal.path}</span> · {refusal.reason}</span>
            <Button variant="ghost" size="sm" onclick={() => folders.forgetRefused(refusal.path)}>Forget</Button>
          </div>
        {/each}
      </div>
    {/if}

    {#if folders.isRestoring && folders.workspaces.length === 0}
      <div class="flex items-center gap-2 rounded-lg border border-dashed border-border/80 p-4 text-meta text-muted-foreground" role="status">
        <LoadingIndicator size="xs" class="text-primary" />
        Restoring saved project folders…
      </div>
    {:else}
      <div class="grid gap-2 sm:grid-cols-2">
        {#each folders.workspaces as workspace (workspace.id)}
          <div class="flex items-center gap-2 rounded-lg border border-border/70 bg-secondary/20 px-3 py-2">
            <input
              type="checkbox"
              checked={folders.selectedIds.includes(workspace.id)}
              onchange={() => folders.toggle(workspace.id)}
              disabled={review.busy}
              aria-label={`Scan ${workspace.name}`}
              class="accent-control"
            />
            <div class="min-w-0 flex-1">
              <div class="truncate text-meta font-medium">{workspace.name}</div>
              <div class="truncate font-mono text-caption text-muted-foreground">{workspace.display_path}</div>
            </div>
            <Button variant="ghost" size="icon" class="h-7 w-7" onclick={() => folders.remove(workspace.id)} disabled={review.busy} aria-label={`Remove ${workspace.name}`} title="Remove workspace">
              <X size={13} />
            </Button>
          </div>
        {/each}
      </div>
    {/if}

    {#if review.isScanning}
      <div class="flex flex-wrap items-center justify-between gap-2 border-t border-border/60 pt-3 text-meta text-muted-foreground">
        <span class="flex min-w-0 items-center gap-2" role="status" aria-live="polite">
          <LoadingIndicator size="xs" word="scanning" class="shrink-0 text-primary" />
          <span class="truncate">{review.activity || 'Scanning selected workspaces…'}</span>
        </span>
        <span class="font-mono">{review.measuredCount} / {review.discoveredCount} measured · {review.skippedEntries} skipped</span>
      </div>
    {/if}
  </Card>
{/if}
