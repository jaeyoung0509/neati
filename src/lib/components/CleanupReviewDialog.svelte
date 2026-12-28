<script lang="ts">
  import type { DeveloperArtifact, PlanPreview, ScanItem } from '../models/types';
  import { developerArtifactKindLabel } from '../utils/developerArtifactKinds';
  import { summarizeCleanupReview } from '../utils/cleanupReview';
  import { formatBytes } from '../utils/format';
  import Button from './Button.svelte';
  import Dialog from './Dialog.svelte';
  import { isFocusable } from '../utils/focus';
  import { platformContextStore } from '../stores/platformContext.svelte';

  let { plan, items = [], projects = [], disabled = false, onCancel, onConfirm, returnFocusTarget }: {
    /** Null when the confirmation covers project folders only. */
    plan: PlanPreview | null;
    items?: ScanItem[];
    /** Project build output the same confirmation deletes (#547). */
    projects?: DeveloperArtifact[];
    disabled?: boolean;
    onCancel: () => void;
    onConfirm: () => void;
    returnFocusTarget?: HTMLElement | null;
  } = $props();
  const id = $props.id();
  let targets = $derived(plan?.targets ?? []);
  let mode = $derived(plan?.mode ?? 'permanent_delete');
  let summary = $derived(summarizeCleanupReview(targets, items));
  let projectBytes = $derived(projects.reduce((total, item) => total + item.allocated_bytes, 0));
  let deletedBytes = $derived(summary.deletedBytes + projectBytes);
  let count = $derived(targets.length + projects.length);
  let deletesEverything = $derived(mode !== 'trash' && mode !== 'mixed');
  let hasRebuild = $derived(summary.groups.some(group => !group.consequence
    && group.targets.some(target => target.risk === 'rebuild')));
  let actionSummary = $derived(mode === 'trash' && projects.length === 0
    ? `Move to ${platformContextStore.trashLabel}`
    : mode === 'mixed' || mode === 'trash'
      ? `Some items move to ${platformContextStore.trashLabel}; others are deleted`
      : 'Delete permanently');
  let isConfirmed = false;

  function handleConfirm() {
    isConfirmed = true;
    onConfirm();
  }

  function handleCancel() {
    onCancel();
  }
</script>

<Dialog
  onCancel={handleCancel}
  returnFocusTarget={() => (isFocusable(returnFocusTarget) ? returnFocusTarget : null)}
  restoreFocusOnClose={() => !isConfirmed}
  layout="flex"
  id={id + '-dialog'}
  aria-labelledby={id + '-title'}
  aria-describedby={id + '-description'}
>
  <header class="shrink-0 border-b border-border p-5">
  <h2 id={id + '-title'} class="text-title font-semibold tracking-tight">{deletesEverything ? 'Delete' : 'Clean'} {count} {count === 1 ? 'item' : 'items'}?</h2>
  <p id={id + '-description'} class="mt-2 text-body text-muted-foreground">
    {#if deletesEverything}Deletes permanently. neati can't restore these items.{:else}{actionSummary}.{/if}
  </p>
  </header>
  <div class="min-h-0 overflow-y-auto scroll-stable px-5 py-4">
  <dl class="space-y-2 text-body">
    {#if projects.length > 0 || targets.some(target => target.mode === 'permanent_delete')}
      <div class="flex flex-wrap justify-between gap-2"><dt>Delete permanently</dt><dd class="tabular-nums">{deletedBytes > 0 ? formatBytes(deletedBytes) + ' estimated' : 'Not estimated'}</dd></div>
    {/if}
    {#if targets.some(target => target.mode === 'trash')}
      <div class="flex flex-wrap justify-between gap-2"><dt>Move to {platformContextStore.trashLabel}</dt><dd class="tabular-nums">{summary.trashBytes > 0 ? formatBytes(summary.trashBytes) + ' estimated' : 'Not estimated'}</dd></div>
    {/if}
  </dl>
  {#if summary.unestimated > 0}
    <p class="mt-2 text-meta text-muted-foreground">{summary.unestimated} {summary.unestimated === 1 ? 'action has' : 'actions have'} no size estimate. The tool decides what it can remove; this is not included in the measured amounts.</p>
  {/if}
  {#if targets.some(target => target.mode === 'trash')}
    <p class="mt-2 text-meta text-muted-foreground">Items in {platformContextStore.trashLabel} still use disk space until it is emptied.</p>
  {/if}
  {#if hasRebuild}
    <p class="mt-2 text-meta text-warning">Some items may download or build again later.</p>
  {/if}
  <ul class="mt-4 divide-y divide-border">
    {#each summary.groups as group}
      <li class="py-3 text-body">
        <div class="flex flex-wrap justify-between gap-2">
          <span class="min-w-0 break-words font-medium">{group.label}</span>
          <span class="tabular-nums">{group.bytes > 0 ? formatBytes(group.bytes) : 'Not estimated'}{group.bytes > 0 && group.unestimated > 0 ? ' + unestimated' : ''}</span>
        </div>
        <p class="mt-1 text-meta text-muted-foreground">{group.mode === 'trash' ? `Move to ${platformContextStore.trashLabel}` : group.mode === 'permanent_delete' ? 'Delete permanently' : actionSummary}</p>
        {#if group.consequence}<p class="mt-1 text-meta text-muted-foreground">{group.consequence}</p>{/if}
        <details class="mt-2">
          <summary class="w-fit cursor-pointer rounded text-meta text-primary focus-visible:outline focus-visible:outline-2 focus-visible:outline-ring">View {group.targets.length} {group.targets.length === 1 ? 'item' : 'items'} and locations</summary>
          <ul class="mt-2 space-y-3 rounded-lg bg-secondary p-3">
            {#each group.targets as target (target.item_id)}
              <li class="min-w-0 text-meta">
                <div class="flex flex-wrap justify-between gap-2"><span class="break-words">{target.name}</span><span class="tabular-nums">{target.expected_bytes > 0 ? formatBytes(target.expected_bytes) : 'Not estimated'}</span></div>
                <span class="mt-1 block text-muted-foreground [overflow-wrap:anywhere]">{target.path}</span>
              </li>
            {/each}
          </ul>
        </details>
      </li>
    {/each}
    {#if projects.length > 0}
      <li class="py-3 text-body" data-review-projects>
        <div class="flex flex-wrap justify-between gap-2">
          <span class="min-w-0 break-words font-medium">Project build output</span>
          <span class="tabular-nums">{formatBytes(projectBytes)}</span>
        </div>
        <p class="mt-1 text-meta text-muted-foreground">Delete permanently</p>
        <p class="mt-1 text-meta text-muted-foreground">Your tools rebuild or reinstall it the next time you work on the project.</p>
        <details class="mt-2">
          <summary class="w-fit cursor-pointer rounded text-meta text-primary focus-visible:outline focus-visible:outline-2 focus-visible:outline-ring">View {projects.length} {projects.length === 1 ? 'folder' : 'folders'} and locations</summary>
          <ul class="mt-2 space-y-3 rounded-lg bg-secondary p-3">
            {#each projects as item (item.id)}
              <li class="min-w-0 text-meta">
                <div class="flex flex-wrap justify-between gap-2"><span class="break-words">{item.project_name} · {developerArtifactKindLabel(item.kind)}</span><span class="tabular-nums">{formatBytes(item.allocated_bytes)}</span></div>
                <span class="mt-1 block text-muted-foreground [overflow-wrap:anywhere]">{item.path}</span>
              </li>
            {/each}
          </ul>
        </details>
      </li>
    {/if}
  </ul>
  </div>
  <footer class="shrink-0 border-t border-border bg-card px-5 py-4">
  {#if disabled}
    <p role="status" class="mb-3 text-meta text-warning">This selection expired. Scan again.</p>
  {/if}
  <div class="flex flex-wrap justify-end gap-2">
    <Button variant="secondary" onclick={handleCancel}>Cancel</Button>
    <Button variant="destructive" disabled={disabled || count === 0} onclick={handleConfirm}>{deletesEverything ? 'Delete permanently' : 'Clean items'}</Button>
  </div>
  </footer>
</Dialog>
