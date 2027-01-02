<script lang="ts">
  import type { TemporaryReviewStore } from '../../stores/temporaryReview.svelte';
  import { countLabel, formatBytes } from '../../utils/format';
  import { takenLabel } from '../../utils/removalOutcome';
  import { plannedFolder } from '../../utils/temporaryFolders';
  import { isTauri } from '../../utils/tauri';
  import ConfirmDialog, { type ConfirmConsent } from '../ConfirmDialog.svelte';

  /** Names every folder, asks for what neati cannot know, then deletes exactly those. */
  interface Props {
    review: TemporaryReviewStore;
    returnFocusTarget: () => HTMLElement | null;
  }

  let { review, returnFocusTarget }: Props = $props();

  let preview = $derived(review.preview!);
  let result = $derived(review.result);
  let deleting = $derived(review.busy === 'execute');
  let kept = $derived(result?.items.filter((item) => item.status !== 'success') ?? []);
  const name = (id: string) => plannedFolder(review.inventory?.items ?? [], preview.selected, id);
  const folders = (count: number) => `${countLabel(count, 'folder')}`;

  let title = $derived.by(() => {
    if (!result) return preview.selected.length === 1 ? `Delete ${name(preview.selected[0].id).name}?` : `Delete ${folders(preview.selected.length)}?`;
    if (!isTauri()) return `Would delete ${folders(result.removed_count)}`;
    const taken = takenLabel(result.removed_count, result.partial_count, 'folder');
    return taken ? `Deleted ${taken}` : 'Nothing was deleted';
  });
  let detail = $derived(result
    ? `${result.size_is_lower_bound ? 'At least ' : ''}${formatBytes(result.removed_allocated_size)}${kept.length > 0 ? `. ${folders(kept.length)} stayed.` : '.'}${isTauri() ? '' : ' This is a preview, so no files changed.'}`
    : `This frees ${preview.unknown_estimates > 0 ? 'at least ' : ''}${formatBytes(preview.known_allocated_bytes)}. Deleting is permanent, so nothing goes to the Trash.`);
  let items = $derived(result
    ? kept.map((item) => ({ ...name(item.item_id), id: item.item_id, detail: item.message }))
    : preview.selected.map((option) => ({
        ...name(option.id), id: option.id, detail: option.path,
        size: option.allocated_bytes === null ? 'Size unknown' : formatBytes(option.allocated_bytes),
      })));
  let consents = $derived<ConfirmConsent[]>(result ? [] : [
    ...(preview.has_whole_folders ? [{ id: 'source', label: 'I don’t need any code, Git history or saved files in here' }] : []),
    ...(preview.has_unknown_usage ? [{ id: 'usage', label: 'Delete even if a program might be using it' }] : []),
  ]);

  function close() {
    if (deleting) { void review.stop(); return; }
    // The list still names what was just deleted, so look again.
    const finished = !!result;
    review.dismiss();
    if (finished) void review.scan();
  }
</script>

<!-- The confirm waits for every consent above, so each one shown was given. -->
<ConfirmDialog
  {title} {detail} {items} {consents} {returnFocusTarget}
  itemsLabel={result ? 'Folders that stayed' : 'Folders this deletes'}
  tone="destructive" confirmLabel="Delete" cancelLabel={result ? 'Done' : 'Cancel'}
  busy={deleting} busyLabel="Deleting…" stopLabel="Stop"
  confirmDisabled={!!review.busy || !!review.error} error={review.error || null}
  onCancel={close}
  onConfirm={result ? undefined : () => void review.execute(preview.has_unknown_usage, preview.has_whole_folders)}
/>
