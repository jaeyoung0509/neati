<script lang="ts">
  import { onDestroy, onMount, untrack } from 'svelte';
  import { RotateCw } from '@lucide/svelte';
  import type { TemporaryStorageInventory } from '../../lib/models/types';
  import { TemporaryReviewStore } from '../../lib/stores/temporaryReview.svelte';
  import { formatBytes } from '../../lib/utils/format';
  import { groupTemporaryItems } from '../../lib/utils/temporaryFolders';
  import Button from '../../lib/components/Button.svelte';
  import EmptyState from '../../lib/components/EmptyState.svelte';
  import FloatBar from '../../lib/components/FloatBar.svelte';
  import InlineNotice from '../../lib/components/InlineNotice.svelte';
  import LoadingActionContent from '../../lib/components/LoadingActionContent.svelte';
  import LoadingState from '../../lib/components/LoadingState.svelte';
  import PageHeader from '../../lib/components/PageHeader.svelte';
  import TemporaryFolderRow from '../../lib/components/temporary/TemporaryFolderRow.svelte';
  import TemporaryReviewDialog from '../../lib/components/temporary/TemporaryReviewDialog.svelte';

  /**
   * Scratch folders apps and agent sessions left behind (#599). Everything here
   * is the person's own choice: nothing is preselected and Clean never takes it.
   */
  let { initialResult = null }: { initialResult?: TemporaryStorageInventory | null } = $props();

  const review = new TemporaryReviewStore(untrack(() => initialResult));
  let trigger: HTMLElement | null = null;
  let inventory = $derived(review.inventory);
  let groups = $derived(groupTemporaryItems(inventory?.items ?? []));
  let selected = $derived(inventory?.items.flatMap((item) => item.options).filter((option) => review.selectedIds.includes(option.id)) ?? []);
  let selectedBytes = $derived(selected.reduce((sum, option) => sum + (option.allocated_bytes ?? 0), 0));
  let title = $derived(inventory?.available && inventory.items.length > 0
    ? `${formatBytes(inventory.observed_allocated_bytes)} in temporary folders` : 'Temporary folders');

  function prepare(event: MouseEvent) {
    trigger = event.currentTarget as HTMLElement;
    void review.prepare();
  }
  // Reading takes a couple of seconds and changes nothing, so opening the page
  // is the request.
  onMount(() => { if (!untrack(() => review.inventory)) void review.scan(); });
  onDestroy(() => review.dispose());
</script>

<div class="space-y-6" data-testid="temporary-review">
  <PageHeader {title} subtitle="Scratch files that apps and agent sessions left behind. Clean never takes these, so you choose each one." working={review.busy === 'scan'}>
    {#snippet actions()}
      {#if inventory}
        <Button variant="ghost" size="sm" motion="paint" disabled={!!review.busy} onclick={() => void review.scan()}>
          <LoadingActionContent busy={review.busy === 'scan'} busyLabel="Looking…" word="scanning"><RotateCw size={14} strokeWidth={1.6} aria-hidden="true" />Scan again</LoadingActionContent>
        </Button>
      {/if}
    {/snippet}
  </PageHeader>

  {#if review.error && !review.preview}<InlineNotice variant="destructive" message={review.error} />{/if}

  {#if review.busy === 'scan'}
    <LoadingState message="Looking through temporary folders…" word="scanning" />
    <div class="flex justify-center"><Button variant="secondary" size="sm" onclick={() => void review.stop()}>Stop</Button></div>
  {:else if !inventory}
    <Button size="lg" variant="primary" disabled={!!review.busy} onclick={() => void review.scan()}>Scan</Button>
  {:else if !inventory.available}
    <p role="status">{inventory.unavailable_reason}</p>
  {:else}
    {#if groups.deletable.length > 0}
      <ul class="rows border-y border-border" aria-label="Folders you can delete">
        {#each groups.deletable as item (item.id)}
          <TemporaryFolderRow {item} selectedIds={review.selectedIds} disabled={!!review.busy} onChoose={(id, checked) => review.choose(item.id, id, checked)} />
        {/each}
      </ul>
    {:else}
      <EmptyState title="Nothing to delete here" description={inventory.partial ? 'Some folders could not be checked.' : 'Apps have cleaned up after themselves.'} />
    {/if}

    {#if groups.staying.length > 0}
      <section aria-label="Folders that stay">
        <h2 class="text-caption text-muted-foreground">These stay for now</h2>
        <ul class="rows">{#each groups.staying as item (item.id)}<TemporaryFolderRow {item} />{/each}</ul>
      </section>
    {/if}

    <div class="space-y-1.5 text-meta text-muted-foreground">
      {#if inventory.small_items > 0}<p>{inventory.small_items.toLocaleString('en')} smaller files and folders, {formatBytes(inventory.small_bytes)} together, aren’t listed.</p>{/if}
      {#if groups.unread.length > 0}
        <details>
          <summary>{groups.unread.length === 1 ? '1 folder' : `${groups.unread.length} folders`} neati couldn’t read</summary>
          <ul class="mt-2 space-y-1">{#each groups.unread as item (item.id)}<li class="break-all">{item.path}<span class="block">{item.options[0]?.blocked_reason}</span></li>{/each}</ul>
        </details>
      {/if}
      {#each inventory.notes as note}<p>{note}</p>{/each}
    </div>
  {/if}

  {#if selected.length > 0}
    <FloatBar label="Selected temporary folders">
      <p class="min-w-0 flex-1 text-meta text-muted-foreground"><span class="block text-body text-foreground">{formatBytes(selectedBytes)} selected</span>Deleted permanently</p>
      <Button size="lg" variant="primary" disabled={!!review.busy} onclick={prepare}>
        <LoadingActionContent busy={review.busy === 'prepare'} busyLabel="Checking…">Review…</LoadingActionContent>
      </Button>
    </FloatBar>
  {/if}
</div>

{#if review.preview}<TemporaryReviewDialog {review} returnFocusTarget={() => trigger} />{/if}
