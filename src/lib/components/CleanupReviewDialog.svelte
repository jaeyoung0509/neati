<script lang="ts">
  import type { DeveloperArtifact, PlanPreview, ScanItem } from '../models/types';
  import { cleanupReviewRows, summarizeCleanupReview } from '../utils/cleanupReview';
  import { countLabel, formatBytes } from '../utils/format';
  import { isFocusable } from '../utils/focus';
  import { platformContextStore } from '../stores/platformContext.svelte';
  import ConfirmDialog from './ConfirmDialog.svelte';

  let { plan, items = [], projects = [], projectsLeftOut = null, disabled = false, onCancel, onConfirm, returnFocusTarget }: {
    /** Null when the confirmation covers project folders only. */
    plan: PlanPreview | null;
    items?: readonly ScanItem[];
    /** Project build output the same confirmation deletes (#547). */
    projects?: readonly DeveloperArtifact[];
    /** Why the chosen project folders are not among them. */
    projectsLeftOut?: string | null;
    disabled?: boolean;
    onCancel: () => void;
    onConfirm: () => void;
    returnFocusTarget?: HTMLElement | null;
  } = $props();

  let targets = $derived(plan?.targets ?? []);
  let summary = $derived(summarizeCleanupReview(targets, items));
  let rows = $derived(cleanupReviewRows(targets, items, projects));
  let deletedBytes = $derived(summary.deletedBytes + projects.reduce((total, item) => total + item.allocated_bytes, 0));
  let consequences = $derived([...new Set([
    ...summary.groups.map((group) => group.consequence),
    targets.some((target) => target.risk === 'rebuild') ? 'Your tools download or build again what they still need.' : '',
  ])].filter(Boolean));
  let detail = $derived([
    deletedBytes > 0 ? `This frees about ${formatBytes(deletedBytes)}.` : null,
    `Deleting is permanent, so nothing goes to ${platformContextStore.trashLabel}.`,
  ].filter(Boolean).join(' '));
  let isConfirmed = false;

  function handleConfirm() {
    isConfirmed = true;
    onConfirm();
  }
</script>

<ConfirmDialog
  crew="dusty" size="lg" title={`Delete ${countLabel(rows.length, 'item')}?`} {detail}
  items={rows} itemsLabel="Items this deletes"
  tone="destructive" confirmLabel="Delete"
  confirmDisabled={disabled || rows.length === 0}
  error={disabled ? 'This selection expired. Scan again.' : null}
  returnFocusTarget={() => (isFocusable(returnFocusTarget) ? returnFocusTarget! : null)}
  restoreFocusOnClose={() => !isConfirmed}
  {onCancel} onConfirm={handleConfirm}
>
  {#if projectsLeftOut}
    <p class="text-muted-foreground">Your project folders are not part of this. {projectsLeftOut}</p>
  {/if}
  {#if summary.unestimated > 0}
    <p class="text-muted-foreground">{countLabel(summary.unestimated, 'item has', 'items have')} no size yet. Its own tool decides what to remove, so it is not in the total.</p>
  {/if}
  {#if consequences.length > 0 || projects.length > 0}
    <details class="text-muted-foreground">
      <summary class="w-fit rounded focus-visible:outline focus-visible:outline-2 focus-visible:outline-ring">What happens afterwards</summary>
      <ul class="mt-2 space-y-1.5">
        {#each consequences as consequence (consequence)}<li>{consequence}</li>{/each}
        {#if projects.length > 0}<li>Your tools build project output again the next time you work on the project.</li>{/if}
      </ul>
    </details>
  {/if}
</ConfirmDialog>
