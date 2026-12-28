<script lang="ts">
  import { RotateCw, X } from '@lucide/svelte';
  import type { DeveloperWorkspaceSuggestion } from '../../models/types';
  import type { ArtifactReviewStore } from '../../stores/artifactReview.svelte';
  import type { ProjectFoldersStore } from '../../stores/projectFolders.svelte';
  import { suggestionFacts } from '../../utils/developerArtifactKinds';
  import Button from '../Button.svelte';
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
  <section class="space-y-4">
    {#if folders.suggestions.length > 0}
      <ul class="rows border-y border-border" aria-label="Suggested project folders">
        {#each folders.suggestions as suggestion, index (suggestion.path)}
          <li class="row">
            <div class="min-w-0 flex-1">
              <p class="truncate" title={suggestionTitle(suggestion)}>{suggestion.display_path}</p>
              <p class="text-meta text-muted-foreground">{suggestionFacts(suggestion)}</p>
            </div>
            <Button variant={index === 0 ? 'primary' : 'secondary'} size="md" onclick={() => folders.addSuggested(suggestion.path)} disabled={review.busy} aria-label={`Add ${suggestion.display_path}`}>Add</Button>
          </li>
        {/each}
      </ul>
      <Button variant="secondary" size="md" onclick={folders.choose} disabled={review.busy}>Choose another folder…</Button>
    {:else}
      <Button variant="primary" size="lg" onclick={folders.choose} disabled={review.busy}>Choose folder…</Button>
    {/if}
    <p class="text-meta text-muted-foreground">
      Not sure? <button type="button" class="link" onclick={folders.scanHome}>Scan your home folder once</button>. It is not remembered and is not part of Clean.
    </p>
  </section>
{:else}
  <section class="space-y-3">
    <div class="flex flex-wrap items-center justify-between gap-3">
      <h2 class="text-body">Your project folders</h2>
      <div class="-mr-2 flex flex-wrap items-center gap-1.5">
        {#if review.isScanning && review.activeScanId}
          <Button variant="ghost" size="sm" onclick={() => review.cancel()} disabled={review.isStopping}>
            <LoadingActionContent busy={review.isStopping} busyLabel="Stopping…" word="working">Stop</LoadingActionContent>
          </Button>
        {/if}
        <Button variant="ghost" size="sm" onclick={folders.choose} disabled={review.busy}>Add folder…</Button>
        <Button variant="ghost" size="sm" onclick={() => folders.scan()} disabled={review.busy || folders.selectedIds.length === 0}>
          <LoadingActionContent busy={review.isScanning} busyLabel="Scanning…" word="scanning">
            <RotateCw size={14} strokeWidth={1.6} aria-hidden="true" />{folders.selectedIds.length === folders.workspaces.length ? 'Scan again' : 'Scan selected'}
          </LoadingActionContent>
        </Button>
      </div>
    </div>

    {#if folders.isRestoring && folders.workspaces.length === 0}
      <p class="flex items-center gap-2 border-y border-border py-4 text-meta text-muted-foreground" role="status"><LoadingIndicator size="xs" />Reading your saved folders…</p>
    {:else if folders.workspaces.length > 0}
      <ul class="rows border-y border-border">
        {#each folders.workspaces as workspace (workspace.id)}
          <li class="row">
            <input
              type="checkbox"
              checked={folders.selectedIds.includes(workspace.id)}
              onchange={() => folders.toggle(workspace.id)}
              disabled={review.busy}
              aria-label={`Scan ${workspace.name}`}
              class="accent-control"
            />
            <p class="min-w-0 flex-1 truncate" title={workspace.display_path}>{workspace.name} <span class="text-meta text-muted-foreground">{workspace.display_path}</span></p>
            <span class="row-tools">
              <Button variant="ghost" size="icon" onclick={() => folders.remove(workspace.id)} disabled={review.busy} aria-label={`Remove ${workspace.name}`} title="Stop looking here. Nothing is deleted.">
                <X size={15} strokeWidth={1.6} aria-hidden="true" />
              </Button>
            </span>
          </li>
        {/each}
      </ul>
    {/if}

    {#if folders.suggestions.length > 0}
      <div class="flex flex-wrap items-center gap-1.5" aria-label="Suggested project folders">
        <span class="mr-1 text-meta text-muted-foreground">Also yours?</span>
        {#each folders.suggestions as suggestion (suggestion.path)}
          <Button variant="secondary" size="sm" onclick={() => folders.addSuggested(suggestion.path)} disabled={review.busy} class="max-w-full" title={suggestionTitle(suggestion)} aria-label={`Add ${suggestion.display_path}`}>
            <span class="truncate">{suggestion.display_path}</span>
          </Button>
        {/each}
      </div>
    {/if}

    {#if folders.refusals.length > 0}
      <ul class="rows border-y border-border" role="status">
        {#each folders.refusals as refusal (refusal.path)}
          <li class="row">
            <div class="min-w-0 flex-1"><p class="break-all"><i class="status-mark mr-2 mb-0.5 text-[hsl(var(--warning-fill))]" aria-hidden="true"></i>{refusal.path}</p><p class="text-meta text-muted-foreground">{refusal.reason}</p></div>
            <Button variant="ghost" size="sm" onclick={() => folders.forgetRefused(refusal.path)}>Forget</Button>
          </li>
        {/each}
      </ul>
    {/if}

    {#if review.isScanning}
      <p class="flex flex-wrap items-center justify-between gap-2 text-meta text-muted-foreground">
        <span class="min-w-0 truncate" role="status" aria-live="polite">{review.activity || 'Looking through your projects…'}</span>
        <span class="tabular-nums">{review.measuredCount} of {review.discoveredCount} measured{review.skippedEntries > 0 ? ` · ${review.skippedEntries} skipped` : ''}</span>
      </p>
    {/if}
  </section>
{/if}
