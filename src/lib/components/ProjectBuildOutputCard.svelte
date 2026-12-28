<script lang="ts">
  import { Hammer } from '@lucide/svelte';
  import Button from './Button.svelte';
  import Checkbox from './Checkbox.svelte';
  import LoadingIndicator from './LoadingIndicator.svelte';
  import { projectCleanupStore } from '../stores/projectCleanup.svelte';
  import { formatBytes } from '../utils/format';
  import { developerArtifactKindLabel } from '../utils/developerArtifactKinds';

  /**
   * Project build output as one more row of Clean (#494): idle, verified
   * compiler output from saved project folders, removed by the same Clean
   * action as caches. Everything else stays in Projects for review.
   */
  let { disabled = false, onOpenProjects, tone, dimmed = false, onhover }: {
    disabled?: boolean;
    onOpenProjects?: () => void;
    tone?: string;
    dimmed?: boolean;
    onhover?: (hovering: boolean) => void;
  } = $props();

  let store = projectCleanupStore;
  let items = $derived(store.items);
  let selected = $derived(new Set(store.selectedIds));
  let allSelected = $derived(items.length > 0 && items.every((item) => selected.has(item.id)));
  let someSelected = $derived(items.some((item) => selected.has(item.id)));
  let totalBytes = $derived(items.reduce((total, item) => total + item.allocated_bytes, 0));

  function toggleAll(checked: boolean) {
    for (const item of items) store.toggle(item.id, checked);
  }
</script>

<div
  class="category-row transition-ui {dimmed ? 'opacity-50' : ''}"
  data-project-build-output
  role="presentation"
  onmouseenter={() => onhover?.(true)}
  onmouseleave={() => onhover?.(false)}
>
  <div class="flex min-h-12 min-w-0 items-center gap-3 pr-1">
    {#if store.phase === 'ready' && items.length > 0}
      <div class="shrink-0">
      <Checkbox
        class="h-8 w-8"
        checked={allSelected}
        indeterminate={!allSelected && someSelected}
        disabled={disabled}
        onchange={toggleAll}
        ariaLabel="Select all project leftovers"
      />
      </div>
    {:else}
      <div class="flex h-8 w-8 shrink-0 items-center justify-center text-meta text-muted-foreground" aria-hidden="true">-</div>
    {/if}
    <span class="share-tile ml-1 {tone ?? 'share-off'}" aria-hidden="true"><Hammer size={16} strokeWidth={1.75} /></span>
    <div class="min-w-0 flex-1">
      <p class="text-body font-semibold text-foreground">Project folders</p>
      {#if !store.hasSavedFolders}
        <p class="text-meta text-muted-foreground">Add the folder that holds your projects to clean its build output too.</p>
      {:else if store.phase === 'scanning'}
        <p class="flex items-center gap-1.5 text-meta text-muted-foreground" role="status" aria-live="polite">
          <LoadingIndicator size="xs" word="scanning" class="text-primary" />
          <span class="truncate">{store.activity || 'Scanning project folders…'}</span>
        </p>
      {:else if store.phase === 'cleaning'}
        <p class="flex items-center gap-1.5 text-meta text-muted-foreground" role="status" aria-live="polite">
          <LoadingIndicator size="xs" word="cleaning" class="text-primary" />
          <span>Removing project leftovers…</span>
        </p>
      {:else if store.phase === 'error'}
        <p class="text-meta text-destructive" role="alert">{store.error}</p>
      {:else if items.length === 0}
        <p class="text-meta text-muted-foreground">Nothing in your project folders matches your cleanup rules right now.</p>
      {:else}
        <p class="text-meta text-muted-foreground">{items.length} {items.length === 1 ? 'folder' : 'folders'} · rebuilt by the next build</p>
      {/if}
    </div>
    {#if store.phase === 'ready' && items.length > 0}
      <span class="shrink-0 text-body font-semibold tabular-nums text-foreground">{formatBytes(totalBytes)}</span>
    {:else if !store.hasSavedFolders || items.length === 0}
      <Button variant="ghost" size="sm" class="shrink-0" onclick={() => onOpenProjects?.()}>
        {store.hasSavedFolders ? 'Review in Projects' : 'Add folder'}
      </Button>
    {/if}
  </div>
  {#if store.phase === 'ready' && items.length > 0}
    <ul class="mt-1 space-y-0.5 pb-1.5 pl-12" aria-label="Project leftovers">
      {#each items as item (item.id)}
        <li class="flex items-center gap-3 pr-1">
          <Checkbox
            class="h-7 w-7 shrink-0"
            checked={selected.has(item.id)}
            disabled={disabled}
            onchange={(checked) => store.toggle(item.id, checked)}
            ariaLabel={`Select ${item.project_name} ${developerArtifactKindLabel(item.kind)}`}
          />
          <div class="min-w-0 flex-1">
            <p class="truncate text-meta font-medium text-foreground">{item.project_name} · {developerArtifactKindLabel(item.kind)}</p>
            <p class="truncate font-mono text-caption text-muted-foreground">{item.path}</p>
          </div>
          <span class="shrink-0 text-meta tabular-nums text-muted-foreground">{formatBytes(item.allocated_bytes)}</span>
        </li>
      {/each}
    </ul>
  {/if}
</div>
