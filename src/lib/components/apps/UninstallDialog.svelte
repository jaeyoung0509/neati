<script lang="ts">
  import type { AppUninstallStore } from '../../stores/appUninstall.svelte';
  import { platformContextStore } from '../../stores/platformContext.svelte';
  import { formatBytes } from '../../utils/format';
  import { observedSize, RELATED_DOUBT, relatedKindLabel, shortPath } from '../../utils/installedApps';
  import ConfirmDialog, { type ConfirmItem } from '../ConfirmDialog.svelte';
  import AppIcon from './AppIcon.svelte';
  import { installedAppIcon } from '../../stores/appIcons.svelte';

  /** Names the app and every file that goes with it, then deletes exactly those (#604). */
  let { review, returnFocusTarget }: { review: AppUninstallStore; returnFocusTarget: () => HTMLElement | null } = $props();

  let app = $derived(review.asked!);
  let inspection = $derived(review.inspection);
  let detail = $derived(inspection
    ? `This frees ${review.selectedIsLowerBound ? 'at least ' : ''}${formatBytes(review.selectedBytes)}. Deleting is permanent, so nothing goes to ${platformContextStore.trashLabel}.`
    : review.error ? 'neati could not find out what belongs to it.' : 'Looking for the files it keeps…');
  let items = $derived.by((): ConfirmItem[] => [
    { id: app.id, name: app.name, detail: shortPath(app.display_path), size: observedSize(app.allocated_size, app.size_quality) },
    ...(inspection?.related_items ?? []).map((item) => ({
      id: item.id, name: relatedKindLabel(item.kind),
      detail: [RELATED_DOUBT[item.confidence], shortPath(item.display_path)].filter(Boolean).join(' · '),
      size: observedSize(item.allocated_size, item.quality),
      checked: review.selectedRelatedIds.includes(item.id),
    })),
  ]);
</script>

{#snippet picture()}<AppIcon source={installedAppIcon(app)} size={52} />{/snippet}

<ConfirmDialog
  title={`Uninstall ${app.name}?`} {detail} {items} {picture} {returnFocusTarget}
  itemsLabel="App and data this deletes" onToggle={(id) => review.toggleRelated(id)}
  tone="destructive" confirmLabel="Uninstall" confirmDisabled={!inspection}
  busy={review.isExecuting} busyLabel="Uninstalling…" error={review.error}
  onCancel={() => review.dismiss()} onConfirm={() => void review.uninstall()}
>
  {#if inspection && (inspection.warnings.length > 0 || inspection.incomplete)}
    <p class="text-muted-foreground">{inspection.warnings.join(' ') || 'Some places could not be opened, so there may be more.'}</p>
  {/if}
</ConfirmDialog>
