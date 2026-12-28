<script lang="ts">
  import type { TemporaryReviewStore } from '../../stores/temporaryReview.svelte';
  import { formatBytes } from '../../utils/format';
  import { isTauri } from '../../utils/tauri';
  import Button from '../Button.svelte';
  import Dialog from '../Dialog.svelte';
  import InlineNotice from '../InlineNotice.svelte';
  import LoadingActionContent from '../LoadingActionContent.svelte';

  /** Names every folder, asks for what neati cannot know, then deletes exactly those. */
  interface Props {
    review: TemporaryReviewStore;
    returnFocusTarget: () => HTMLElement | null;
  }

  let { review, returnFocusTarget }: Props = $props();

  const id = $props.id();
  let acceptUnknown = $state(false);
  let acceptSource = $state(false);
  let preview = $derived(review.preview!);
  let result = $derived(review.result);
  let deleting = $derived(review.busy === 'execute');
  let kept = $derived(result?.items.filter((item) => !item.success) ?? []);
  let consented = $derived((!preview.has_unknown_usage || acceptUnknown) && (!preview.has_whole_folders || acceptSource));
  const folders = (count: number) => `${count} ${count === 1 ? 'folder' : 'folders'}`;
  let title = $derived.by(() => {
    if (!result) return `Delete ${folders(preview.selected.length)} permanently?`;
    if (!isTauri()) return `Would delete ${folders(result.removed_count)}`;
    return result.removed_count > 0 ? `Deleted ${folders(result.removed_count)}` : 'Nothing was deleted';
  });

  function close() {
    if (deleting) { void review.stop(); return; }
    // The list still names what was just deleted, so look again.
    const finished = !!result;
    review.dismiss();
    if (finished) void review.scan();
  }
</script>

<Dialog onCancel={close} {returnFocusTarget} size="lg" layout="flex" class="p-5" aria-labelledby={`${id}-title`} aria-describedby={`${id}-detail`}>
  <h2 id={`${id}-title`} class="text-title">{title}</h2>
  <p id={`${id}-detail`} class="mt-1.5 text-body text-muted-foreground">
    {#if result}
      {result.size_is_lower_bound ? 'At least ' : ''}{formatBytes(result.removed_allocated_size)}{kept.length > 0 ? `. ${folders(kept.length)} stayed.` : '.'}{isTauri() ? '' : ' This is a preview, so no files changed.'}
    {:else}
      {preview.unknown_estimates > 0 ? 'At least ' : ''}{formatBytes(preview.known_allocated_bytes)}. {preview.warnings.join(' ')}
    {/if}
  </p>

  <div class="mt-3 min-h-0 flex-1 overflow-y-auto">
    {#if result}
      <ul class="rows text-meta">
        {#each kept as item (item.item_id)}
          <li class="py-2">
            <span class="block break-all">{preview.selected.find((option) => option.id === item.item_id)?.path}</span>
            <span class="text-muted-foreground">{item.message}</span>
          </li>
        {/each}
      </ul>
    {:else}
      <ul class="rows text-meta">
        {#each preview.selected as option (option.id)}
          <li class="flex items-baseline gap-4 py-2">
            <span class="min-w-0 flex-1 break-all">{option.path}</span>
            <span class="shrink-0 tabular-nums text-muted-foreground">{option.allocated_bytes === null ? 'Size unknown' : formatBytes(option.allocated_bytes)}</span>
          </li>
        {/each}
      </ul>
    {/if}
    {#if review.error}<InlineNotice plain variant="destructive" message={review.error} class="mt-3" />{/if}
  </div>

  {#if !result}
    <div class="mt-3 space-y-2 text-body">
      {#if preview.has_whole_folders}
        <label class="flex items-start gap-2"><input type="checkbox" bind:checked={acceptSource} disabled={deleting} class="mt-1 accent-control" /><span>I don’t need anything that exists only in these folders, such as code, Git history or files a session saved.</span></label>
      {/if}
      {#if preview.has_unknown_usage}
        <label class="flex items-start gap-2"><input type="checkbox" bind:checked={acceptUnknown} disabled={deleting} class="mt-1 accent-control" /><span>neati couldn’t tell whether some of these are in use. Delete them anyway.</span></label>
      {/if}
    </div>
  {/if}

  <div class="mt-5 flex justify-end gap-2">
    <Button variant="ghost" onclick={close}>{deleting ? 'Stop' : result ? 'Done' : 'Cancel'}</Button>
    {#if !result}
      <Button variant="destructive" disabled={!!review.busy || !consented || !!review.error} onclick={() => void review.execute(acceptUnknown, acceptSource)}>
        <LoadingActionContent busy={deleting} busyLabel="Deleting…" word="working">Delete permanently</LoadingActionContent>
      </Button>
    {/if}
  </div>
</Dialog>
