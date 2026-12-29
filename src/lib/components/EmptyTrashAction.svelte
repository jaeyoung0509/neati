<script lang="ts">
  import { describeError } from '../utils/errors';
  import { onDestroy } from 'svelte';
  import ConfirmDialog from './ConfirmDialog.svelte';
  import Button from './Button.svelte';
  import { formatBytes } from '../utils/format';
  import { folderName } from '../utils/temporaryFolders';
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
<Button variant="ghost" size="sm" disabled={disabled || loading} onclick={review} aria-label="Review Trash" title="See what is in the Trash and empty it">{loading ? 'Reading…' : 'Trash'}</Button>
{#if error && !preview}
  <ConfirmDialog
    crew="dusty" title={needsAccess ? 'Allow access to the Trash' : 'Trash could not be read'} detail={error}
    cancelLabel="Close" confirmLabel="Open System Settings" returnFocusTarget={() => previous}
    onCancel={closeFailure} onConfirm={needsAccess ? openSettings : undefined}
  />
{/if}
{#if preview}
  <ConfirmDialog
    crew="dusty" title={result ? (result.cancelled ? 'Stopped before the end' : 'Trash emptied') : 'Empty the Trash?'}
    detail={result
      ? `${result.removed_entries} ${result.removed_entries === 1 ? 'item' : 'items'} deleted, ${formatBytes(result.removed_bytes)} in all. Free space can change by a different amount.`
      : `This deletes ${preview.entry_count} ${preview.entry_count === 1 ? 'item' : 'items'}, ${formatBytes(preview.observed_bytes)} in all, permanently. The Trash of other disks stays as it is.`}
    items={result
      ? result.items.map((item) => ({ id: item.path, name: folderName(item.path), detail: item.message }))
      : preview.items.map((path) => ({ id: path, name: folderName(path), detail: path }))}
    itemsLabel={result ? 'What happened to each item' : 'Items this deletes'}
    tone="destructive" confirmLabel="Empty Trash" cancelLabel={result ? 'Done' : 'Cancel'}
    {busy} busyLabel="Emptying…" stopLabel="Stop" confirmDisabled={preview.entry_count === 0 || !!error} error={error || null}
    returnFocusTarget={() => previous} onCancel={close} onConfirm={result ? undefined : execute}
  />
{/if}
