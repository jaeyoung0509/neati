<script lang="ts">
  import { onMount } from 'svelte';
  import type { LocalModelItem } from '../../lib/models/types';
  import { localModelsStore } from '../../lib/stores/models.svelte';
  import { platformContextStore } from '../../lib/stores/platformContext.svelte';
  import { formatBytes, formatTimeAgo } from '../../lib/utils/format';
  import { canReveal, revealUnavailableReason, runReveal } from '../../lib/utils/reveal';
  import { withMinimumDuration } from '../../lib/utils/async';
  import { tauriShowInFileManager } from '../../lib/utils/tauri';
  import Button from '../../lib/components/Button.svelte';
  import Dialog from '../../lib/components/Dialog.svelte';
  import Badge from '../../lib/components/Badge.svelte';
  import LoadingIndicator from '../../lib/components/LoadingIndicator.svelte';
  import LoadingActionContent from '../../lib/components/LoadingActionContent.svelte';
  import PageHeader from '../../lib/components/PageHeader.svelte';
  import InlineNotice from '../../lib/components/InlineNotice.svelte';
  import EmptyState from '../../lib/components/EmptyState.svelte';
  import {
    Boxes,
    RotateCw,
    FolderOpen,
    Search,
  } from '@lucide/svelte';

  let models = $derived(localModelsStore.models);
  let totalBytes = $derived(localModelsStore.totalBytes);

  let searchQuery = $state('');
  let modelToDelete = $state<LocalModelItem | null>(null);
  let revealError = $state<string | null>(null);

  onMount(() => {
    if (!platformContextStore.context) void platformContextStore.load();
    void localModelsStore.refresh();
  });

  let filteredModels = $derived.by(() => {
    if (!searchQuery.trim()) return models;
    const q = searchQuery.toLowerCase();
    return models.filter(
      (m) =>
        m.name.toLowerCase().includes(q) ||
        m.source.toLowerCase().includes(q) ||
        m.path.toLowerCase().includes(q)
    );
  });

  const sourceLabels: Record<string, string> = {
    ollama: 'Ollama',
    huggingface: 'HuggingFace',
    lmstudio: 'LM Studio',
    mlx: 'Apple MLX',
  };

  function confirmDelete(model: LocalModelItem) {
    modelToDelete = model;
  }

  async function executeDeleteModel() {
    if (!modelToDelete) return;
    await localModelsStore.deleteModel(modelToDelete);
    modelToDelete = null;
  }

  let isRefreshing = $state(false);

  async function handleRefresh() {
    if (isRefreshing) return;
    isRefreshing = true;
    try {
      await withMinimumDuration(localModelsStore.refresh(), 600);
    } finally {
      isRefreshing = false;
    }
  }
</script>

<div class="space-y-6">
  <!-- Page Header -->
  <PageHeader
    title="Models"
    subtitle="Ollama, HuggingFace Hub, LM Studio, and Apple MLX downloaded model weights."
  >
    {#snippet badge()}
      <Badge variant="outline" class="tabular-nums">
        {#if localModelsStore.isUnavailable}
          Unavailable
        {:else if localModelsStore.isPartial}
          ≥ {formatBytes(totalBytes)}
        {:else}
          {formatBytes(totalBytes)}
        {/if}
      </Badge>
    {/snippet}

    {#snippet actions()}
      <Button
        variant="outline"
        size="sm"
        disabled={isRefreshing || localModelsStore.isLoading}
        onclick={handleRefresh}
        class="gap-1.5 text-meta"
      >
        <LoadingActionContent busy={isRefreshing || localModelsStore.isLoading} busyLabel="Discovering…" word="scanning">
          <RotateCw size={13} aria-hidden="true" /><span>Rescan Models</span>
        </LoadingActionContent>
      </Button>
    {/snippet}
  </PageHeader>

  {#if localModelsStore.error}
    <InlineNotice
      variant="destructive"
      title="Model Scanner Error"
      message={localModelsStore.error}
      onDismiss={() => (localModelsStore.error = null)}
    />
  {/if}

  {#if localModelsStore.isUnavailable}
    <InlineNotice
      variant="destructive"
      title="Model discovery unavailable"
      message={localModelsStore.incompleteReasons[0] || 'Local model directories could not be read.'}
    />
  {:else if localModelsStore.isPartial}
    <InlineNotice
      variant="warning"
      title="Partial model discovery"
      message={`Some model directories or files could not be read (${localModelsStore.skippedEntryCount} skipped item${localModelsStore.skippedEntryCount === 1 ? '' : 's'}). Displayed model sizes are lower bounds.`}
    />
  {/if}

  <!-- Search Toolbar -->
  <div class="relative w-full sm:w-80">
    <Search
      size={14}
      class="absolute left-3 top-1/2 -translate-y-1/2 text-muted-foreground pointer-events-none"
    />
    <input
      type="text"
      bind:value={searchQuery}
      placeholder="Search local models..."
      class="w-full h-8 pl-8 pr-3 text-meta field"
    />
  </div>

  <!-- Models List -->
  {#if localModelsStore.isLoading}
    <div class="py-16 text-center text-meta text-muted-foreground space-y-2" role="status">
      <LoadingIndicator size="md" word="scanning" class="text-primary" />
      <p>Discovering installed local models...</p>
    </div>
  {:else if filteredModels.length > 0}
    {#if revealError}
      <InlineNotice
        variant="destructive"
        title="Reveal failed"
        message={revealError}
        onDismiss={() => (revealError = null)}
      />
    {/if}
    <div class="surface divide-y divide-border overflow-hidden">
      {#each filteredModels as model (model.id)}
        <div
          class="group flex flex-col gap-3 px-4 py-3 @2xl:flex-row @2xl:items-center @2xl:justify-between"
        >
          <div class="min-w-0 flex-1 space-y-1">
            <div class="flex flex-wrap items-center gap-2">
              <span class="min-w-0 break-words text-body font-medium text-foreground">{model.name}</span>
              <Badge variant="outline">{sourceLabels[model.source] ?? model.source}</Badge>
              {#if model.format}<span class="text-meta text-muted-foreground">{model.format}</span>{/if}
            </div>

            <div class="flex min-w-0 flex-wrap items-center gap-x-2 gap-y-0.5 text-meta text-muted-foreground">
              <span class="block max-w-full truncate font-mono text-caption" title={model.path}>{model.path}</span>
              {#if model.last_modified}
                <span class="whitespace-nowrap">Modified {formatTimeAgo(model.last_modified)}</span>
              {/if}
            </div>
          </div>

          <div class="flex shrink-0 items-center justify-end gap-3">
            <span class="text-body font-semibold tabular-nums text-foreground">
              {#if model.quality === 'partial'}
                ≥ {formatBytes(model.size_bytes)}
              {:else if model.quality === 'unavailable'}
                Unavailable
              {:else}
                {formatBytes(model.size_bytes)}
              {/if}
            </span>

            <Button
              variant="ghost"
              size="icon"
              class="h-7 w-7 text-muted-foreground"
              disabled={!canReveal()}
              onclick={() =>
                void runReveal(
                  () => tauriShowInFileManager(model.path),
                  (message) => (revealError = message)
                )}
              aria-label={`Show ${model.name} in file manager`}
              title={canReveal() ? platformContextStore.revealLabel : revealUnavailableReason()}
            >
              <FolderOpen size={13} />
            </Button>

            <Button
              variant="outline"
              size="sm"
              class="h-7 px-2 text-meta text-destructive hover:text-destructive"
              onclick={() => confirmDelete(model)}
            >
              Delete
            </Button>
          </div>
        </div>
      {/each}
    </div>
  {:else}
    {#if localModelsStore.isUnavailable}
      <EmptyState
        icon={Boxes}
        title="Local model discovery unavailable"
        description="Could not access local model directories. Check file permissions and retry."
      />
    {:else if searchQuery.trim()}
      <EmptyState
        icon={Boxes}
        title="No matching models"
        description={`No local models found matching "${searchQuery}".`}
      />
    {:else if localModelsStore.isPartial}
      <EmptyState
        icon={Boxes}
        title="No complete models discovered"
        description="Some model directories were unreadable or skipped during discovery."
      />
    {:else}
      <EmptyState
        icon={Boxes}
        title="No local models detected"
        description="Ollama, HuggingFace Hub, or LM Studio model weights will appear here once downloaded."
      />
    {/if}
  {/if}

  {#if modelToDelete}
    <Dialog
      onCancel={() => { if (!localModelsStore.isDeleting) modelToDelete = null; }} initialFocus="#model-delete-cancel"
      aria-labelledby="model-delete-title" aria-describedby="model-delete-description"
      size="sm" class="space-y-4"
    >
      <h3 id="model-delete-title" class="text-title font-semibold">Delete {modelToDelete.name}?</h3>
      <p id="model-delete-description" class="text-meta leading-relaxed text-muted-foreground">
        {formatBytes(modelToDelete.size_bytes)} of model weights are deleted permanently. Using this model again means downloading it again.
      </p>
      <div class="flex justify-end gap-2">
        <Button id="model-delete-cancel" variant="ghost" size="sm" disabled={localModelsStore.isDeleting} onclick={() => (modelToDelete = null)}>Cancel</Button>
        <Button variant="destructive" size="sm" disabled={localModelsStore.isDeleting} onclick={executeDeleteModel} class="min-w-[95px]">
          <LoadingActionContent busy={localModelsStore.isDeleting} busyLabel="Deleting…" word="cleaning">Delete model</LoadingActionContent>
        </Button>
      </div>
    </Dialog>
  {/if}
</div>
