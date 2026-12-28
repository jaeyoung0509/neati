<script lang="ts">
  import InlineNotice from '../../lib/components/InlineNotice.svelte';
  import { onDestroy, onMount, untrack } from 'svelte';
  import PageHeader from '../../lib/components/PageHeader.svelte';
  import Button from '../../lib/components/Button.svelte';
  import FloatBar from '../../lib/components/FloatBar.svelte';
  import LoadingState from '../../lib/components/LoadingState.svelte';
  import EmptyState from '../../lib/components/EmptyState.svelte';
  import Dialog from '../../lib/components/Dialog.svelte';
  import LoadingActionContent from '../../lib/components/LoadingActionContent.svelte';
  import { TemporaryReviewStore } from '../../lib/stores/temporaryReview.svelte';
  import { platformContextStore } from '../../lib/stores/platformContext.svelte';
  import { formatBytes, formatTimeAgo } from '../../lib/utils/format';
  import { isTauri } from '../../lib/utils/tauri';
  import type { TemporaryStorageInventory, TemporaryUsageState, TemporaryContentKind } from '../../lib/models/types';
  import { RotateCw } from '@lucide/svelte';
  let { initialResult = null }: { initialResult?: TemporaryStorageInventory | null } = $props();
  const review = new TemporaryReviewStore(untrack(() => initialResult));
  let acceptUnknown = $state(false);
  let acceptSource = $state(false);
  let previous: HTMLElement | null = null;
  const id = $props.id();
  const usageLabels: Record<TemporaryUsageState, string> = { in_use: 'In use', no_use_detected: 'No use detected', unable_to_determine: 'Unable to determine use' };
  const contentLabels: Record<TemporaryContentKind, string> = { build_output: 'Build output', source_checkout: 'Source checkout', git_metadata: 'Git / worktree metadata', browser_or_session_data: 'Browser or session data', unknown: 'Unclassified contents' };
  let options = $derived(review.inventory?.items.flatMap(item => item.options) ?? []);
  let selected = $derived(options.filter(option => review.selectedIds.includes(option.id)));
  let selectedBytes = $derived(selected.reduce((sum, option) => sum + (option.allocated_bytes ?? 0), 0));
  let unknownSelected = $derived(selected.filter(option => option.allocated_bytes === null || option.partial).length);
  const scopeCount = (count: number) => `${count} ${count === 1 ? 'scope' : 'scopes'}`;
  let title = $derived.by(() => {
    const inventory = review.inventory;
    if (!inventory?.available || inventory.items.length === 0) return 'Temporary folders';
    return `${inventory.partial && !inventory.physical_overlap ? '≥ ' : ''}${formatBytes(inventory.observed_allocated_bytes)} in temporary folders`;
  });
  async function prepare() {
    previous = document.activeElement as HTMLElement | null;
    acceptUnknown = false; acceptSource = false;
    await review.prepare();
  }
  function close() {
    if (review.busy === 'execute') { void review.stop(); return; }
    review.dismiss();
  }
  onMount(() => { void platformContextStore.load(); });
  onDestroy(() => review.dispose());
</script>

<div class="space-y-5" data-testid="temporary-review">
  <PageHeader {title} subtitle="Build folders, checkouts and scratch data that apps left behind. You choose every one." working={review.busy === 'scan'}>
    {#snippet actions()}
      {#if review.inventory}
        <Button variant="ghost" size="sm" motion="paint" disabled={!!review.busy} onclick={() => review.scan()}>
          <LoadingActionContent busy={review.busy === 'scan'} busyLabel="Looking…" word="scanning"><RotateCw size={14} strokeWidth={1.6} aria-hidden="true" />Scan again</LoadingActionContent>
        </Button>
      {/if}
    {/snippet}
  </PageHeader>

  {#if review.error && !review.preview}<InlineNotice variant="destructive" message={review.error} />{/if}

  {#if review.busy === 'scan'}
    <LoadingState message="Looking through temporary folders…" word="scanning" />
    <div class="flex justify-center"><Button variant="secondary" size="sm" onclick={() => review.stop()}>Stop</Button></div>
  {:else if !review.inventory}
    <Button size="lg" disabled={!!review.busy} onclick={() => review.scan()}>Scan temporary folders</Button>
    {#if !isTauri()}<p role="status" class="text-meta text-muted-foreground">This preview lists sample folders; looking at real ones needs the desktop app.</p>{/if}
  {:else if !review.inventory.available}
    <p role="status">{review.inventory.unavailable_reason}</p>
  {:else}
    <p class="text-meta text-muted-foreground">
      {review.result ? 'Previous review · ' : ''}{review.inventory.items.length} folders{review.inventory.unknown_estimates > 0 ? ` · ${review.inventory.unknown_estimates} not fully measured` : ''}{review.inventory.partial ? ' · Partial inventory' : ''}{review.inventory.physical_overlap ? ' · Some storage is shared, so the total may count it twice' : ''}. Not part of what Clean removes.
    </p>
    {#if review.inventory.items.length === 0}
      <EmptyState title={review.inventory.partial ? 'Nothing measured yet' : 'No temporary folders left'} description={review.inventory.partial ? 'Some locations could not be inspected.' : 'Apps have cleaned up after themselves.'} />
    {:else}
      <ul class="rows border-y border-border">
        {#each review.inventory.items as item (item.id)}
          <li class="space-y-2.5 py-3.5" aria-label={item.name}>
            <div class="flex items-baseline justify-between gap-4">
              <p class="min-w-0 truncate" title={item.path}>{item.name}</p>
              <p class="shrink-0 tabular-nums">{item.allocated_bytes === null ? 'Not estimated' : `${item.partial ? '≥ ' : ''}${formatBytes(item.allocated_bytes)}`}</p>
            </div>
            <p class="text-meta text-muted-foreground">
              <span class={item.usage.state === 'in_use' ? 'text-warning' : 'text-foreground'}>{usageLabels[item.usage.state]}</span> · {item.contents.map(kind => contentLabels[kind]).join(' · ')} · {item.newest_activity ? formatTimeAgo(item.newest_activity) : 'Latest activity unavailable'}
            </p>
            {#each item.options as option}
              <label class="flex items-start gap-2.5">
                <input type="checkbox" class="mt-0.5 accent-control" checked={review.selectedIds.includes(option.id)} disabled={!!option.blocked_reason || !!review.busy || !!review.result} onchange={event => review.choose(item.id, option.id, event.currentTarget.checked)} />
                <span class="min-w-0">
                  {option.mode === 'whole_folder' ? 'Entire temporary folder' : 'Generated subtree only'}{#if option.mode === 'whole_folder'}<span class="text-muted-foreground">{' '}· may include source and Git data</span>{/if}
                  {#if option.mode === 'generated_subtree'}<span class="block break-all text-meta text-muted-foreground">{option.path} · {option.allocated_bytes === null ? 'Not estimated' : formatBytes(option.allocated_bytes)}</span>{/if}
                  {#if option.blocked_reason}<span class="block text-meta text-muted-foreground">{option.blocked_reason}</span>{/if}
                </span>
              </label>
            {/each}
            <details class="text-meta text-muted-foreground"><summary>Location and evidence</summary><p class="mt-2 break-all">{item.path}</p><p class="mt-2">{item.usage.probe} · observed {new Date(item.usage.observed_at * 1000).toLocaleTimeString()}</p><ul class="mt-1 space-y-1">{#each item.usage.evidence as evidence}<li class="break-all">{evidence}</li>{/each}</ul><p class="mt-2">{item.usage.limitation}</p></details>
          </li>
        {/each}
      </ul>
    {/if}
    {#if review.result}
      <InlineNotice variant="success" message={`${isTauri() ? `Permanently removed ${review.result.removed_count} units` : `Previewed ${review.result.removed_count} removals; no files changed`} · ${review.result.skipped_count + review.result.failed_count} kept. Scan again to refresh.`} />
    {/if}
  {/if}

  <details class="text-meta text-muted-foreground">
    <summary>What “no use detected” means, and what is looked at</summary>
    <div class="mt-2 space-y-2">
      <p><span class="text-foreground">No use detected</span> is a probe result. It does not prove abandonment or that source, Git or session data can be recovered.</p>
      <p>Only direct units under the platform’s user and shared temporary roots are inventoried. Age informs your decision. Access, current-user ownership, stable identity and no-follow boundaries remain required. Usage uncertainty can be accepted only in this review.</p>
      {#if review.inventory}
        <ul class="space-y-1">{#each review.inventory.roots as root}<li class="break-all">{root}</li>{/each}{#each review.inventory.notes as note}<li>{note}</li>{/each}</ul>
      {/if}
    </div>
  </details>

  {#if selected.length}
    <FloatBar label="Selected temporary folders">
      <p class="min-w-0 flex-1">{formatBytes(selectedBytes)} selected<span class="block text-meta text-muted-foreground">{scopeCount(selected.length)}{unknownSelected ? ` · ${unknownSelected} not fully measured` : ''} · Deleted permanently</span></p>
      <Button size="lg" disabled={!!review.busy} onclick={prepare}>{review.busy === 'prepare' ? 'Preparing…' : 'Review'}</Button>
    </FloatBar>
  {/if}
</div>

{#if review.preview}
  <Dialog onCancel={close} returnFocusTarget={() => previous} size="xl" aria-labelledby={id + '-title'} aria-describedby={id + '-description'}>
    <h2 id={id + '-title'} class="text-title">{review.result ? 'Temporary review result' : 'Permanently delete these exact scopes?'}</h2>
    <p id={id + '-description'} class="mt-2 text-body">{scopeCount(review.preview.selected.length)} · {formatBytes(review.preview.known_allocated_bytes)} known bytes · {review.preview.unknown_estimates} partial or unknown estimates. This cannot be undone from Trash. Removed bytes are not a measured free-space change.</p>
    <ul class="mt-3 space-y-2 text-meta">{#each review.preview.selected as option}<li><strong>{option.mode === 'whole_folder' ? 'Whole folder' : 'Generated subtree'}</strong><span class="block break-all">{option.path}</span></li>{/each}</ul>
    <ul class="mt-3 space-y-2 text-body text-muted-foreground">{#each review.preview.warnings as warning}<li>{warning}</li>{/each}</ul>
    {#if !review.result}
      {#if review.preview.has_unknown_usage}<label class="mt-4 flex items-start gap-2 text-body"><input type="checkbox" bind:checked={acceptUnknown} disabled={review.busy === 'execute'} class="mt-1 accent-control" /><span>I accept that use could not be determined for these reviewed temporary scopes.</span></label>{/if}
      {#if review.preview.has_whole_folders}<label class="mt-3 flex items-start gap-2 text-body"><input type="checkbox" bind:checked={acceptSource} disabled={review.busy === 'execute'} class="mt-1 accent-control" /><span>I understand that source, Git/worktree metadata, unpublished work and session data may be lost from whole folders.</span></label>{/if}
      <p class="mt-3 text-caption text-muted-foreground">One-shot review expires at {new Date(review.preview.expires_at * 1000).toLocaleTimeString()}. New active use or changed contents blocks that unit.</p>
    {:else}<ul class="mt-3 space-y-2 text-body">{#each review.result.items as item}<li class="break-all">{item.message}</li>{/each}</ul>{/if}
    {#if review.error}<InlineNotice plain variant="destructive" message={review.error} class="mt-3" />{/if}
    <div class="sticky bottom-0 mt-5 flex justify-end gap-2 bg-[hsl(var(--overlay))] py-2"><Button variant="ghost" onclick={close}>{review.busy === 'execute' ? 'Stop' : review.result ? 'Done' : 'Cancel'}</Button>{#if !review.result}<Button variant="destructive" disabled={!!review.busy || (review.preview.has_unknown_usage && !acceptUnknown) || (review.preview.has_whole_folders && !acceptSource) || !!review.error} onclick={() => review.execute(acceptUnknown, acceptSource)}>{review.busy === 'execute' ? 'Deleting reviewed scopes…' : isTauri() ? 'Permanently delete reviewed scopes' : 'Preview reviewed deletions'}</Button>{/if}</div>
  </Dialog>
{/if}
