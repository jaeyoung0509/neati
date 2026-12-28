<script lang="ts">
  import InlineNotice from './InlineNotice.svelte';
  import { describeError } from '../utils/errors';
  import { onDestroy } from 'svelte';
  import Button from './Button.svelte';
  import Dialog from './Dialog.svelte';
  import { formatBytes } from '../utils/format';
  import { emptyReviewedTrash } from '../utils/emptyTrash';
  import { CleanupRefusalError } from '../api/native';
  import { tauriPreviewEmptyTrash, tauriCancelEmptyTrash, tauriOpenFullDiskAccessSettings } from '../utils/tauri';
  import type { EmptyTrashPreview, EmptyTrashResult } from '../models/types';
  let { disabled = false }: { disabled?: boolean } = $props();
  let preview = $state<EmptyTrashPreview | null>(null);
  let result = $state<EmptyTrashResult | null>(null);
  let error = $state('');
  // macOS refused the Trash itself, which the person can allow (#576).
  let needsAccess = $state(false);
  let busy = $state(false);
  let loading = $state(false);
  let previous: HTMLElement | null = null;
  let disposed = false;
  const id = $props.id();
  async function review() {
    previous = document.activeElement as HTMLElement | null;
    loading = true; error = ''; needsAccess = false; result = null;
    try {
      const next = await tauriPreviewEmptyTrash();
      if (disposed) { void tauriCancelEmptyTrash(next.plan_id).catch(() => {}); return; }
      preview = next;
    } catch (cause) {
      needsAccess = cause instanceof CleanupRefusalError && cause.scope === 'permission';
      error = describeError(cause, 'The Trash could not be read.');
    }
    finally { loading = false; }
  }
  async function execute() {
    if (!preview || busy) return;
    busy = true; error = '';
    try { result = await emptyReviewedTrash(preview); }
    catch (cause) { error = describeError(cause); }
    finally { busy = false; }
  }
  async function openSettings() {
    try { await tauriOpenFullDiskAccessSettings(); closeFailure(); }
    catch (cause) { needsAccess = false; error = describeError(cause); }
  }
  function closeFailure() { error = ''; needsAccess = false; }
  function close() {
    if (preview) void tauriCancelEmptyTrash(preview.plan_id).catch(cause => { error = describeError(cause); });
    if (busy) return;
    preview = null; result = null;
  }
  onDestroy(() => { disposed = true; if (preview) void tauriCancelEmptyTrash(preview.plan_id).catch(() => {}); });
</script>
<Button variant="outline" size="sm" disabled={disabled || loading} onclick={review}>{loading ? 'Reading Trash…' : 'Review Trash'}</Button>
{#if error && !preview}
  <Dialog onCancel={closeFailure} returnFocusTarget={() => previous} aria-labelledby={id + '-failure-title'} aria-describedby={id + '-failure'}>
    <h2 id={id + '-failure-title'} class="text-title font-semibold">{needsAccess ? 'Allow access to the Trash' : 'Trash could not be read'}</h2>
    <p id={id + '-failure'} class="mt-2 text-body text-muted-foreground">{error}</p>
    <div class="mt-5 flex justify-end gap-2">
      <Button variant="outline" onclick={closeFailure}>Close</Button>
      {#if needsAccess}<Button variant="primary" onclick={openSettings}>Open System Settings</Button>{/if}
    </div>
  </Dialog>
{/if}
{#if preview}
  <Dialog onCancel={close} returnFocusTarget={() => previous} aria-labelledby={id + '-title'} aria-describedby={id + '-description'}>
    <h2 id={id + '-title'} class="text-title font-semibold">{result ? 'Trash cleanup result' : 'Empty home Trash?'}</h2>
    <p id={id + '-description'} class="mt-2 text-body text-muted-foreground">This permanently removes the reviewed items. You cannot put them back afterward. Other volumes’ Trash stays intact.</p>
    <p class="mt-3 break-all text-meta text-muted-foreground">{preview.scope}</p>
    {#if result}
      <p role="status" class="mt-3 text-body">{result.removed_entries} entries removed · {formatBytes(result.removed_bytes)} removed file data{result.cancelled ? ' · Stopped before completion' : ''}</p>
      <p class="mt-2 text-meta text-muted-foreground">Removed file data is not a measurement of increased free disk space. Scan again to refresh storage totals.</p>
      <details class="mt-3 text-meta"><summary>Per-item results</summary>
        <ul class="mt-2 space-y-1">{#each result.items as item}<li class="break-all">{item.path}: {item.message}</li>{/each}</ul>
      </details>
    {:else}
      <p class="mt-3 text-body">{preview.entry_count} entries · {formatBytes(preview.observed_bytes)} observed</p>
      <details class="mt-3 text-meta"><summary>Review items</summary>
        <ul class="mt-2 space-y-1">{#each preview.items as item}<li class="break-all">{item}</li>{/each}</ul>
      </details>
    {/if}
    {#if error}<InlineNotice plain variant="destructive" message={error} class="mt-3" />{/if}
    {#if busy}<p role="status" class="mt-3 text-body">Emptying reviewed items… Stop preserves entries that have not been removed yet.</p>{/if}
    <div class="sticky bottom-0 mt-5 flex justify-end gap-2 bg-card py-2">
      <Button variant="outline" onclick={close}>{busy ? 'Stop' : result ? 'Done' : 'Cancel'}</Button>
      {#if !result}<Button variant="destructive" disabled={busy || preview.entry_count === 0 || !!error} onclick={execute}>Empty reviewed Trash</Button>{/if}
    </div>
  </Dialog>
{/if}
