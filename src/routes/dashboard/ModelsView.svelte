<script lang="ts">
  import { onMount } from 'svelte';
  import type { LocalModelItem } from '../../lib/models/types';
  import ConfirmDialog from '../../lib/components/ConfirmDialog.svelte';
  import { localModelsStore } from '../../lib/stores/models.svelte';
  import { platformContextStore } from '../../lib/stores/platformContext.svelte';
  import { formatBytes, formatTimeAgo } from '../../lib/utils/format';
  import { canReveal, revealUnavailableReason, runReveal } from '../../lib/utils/reveal';
  import { withMinimumDuration } from '../../lib/utils/async';
  import { tauriShowInFileManager } from '../../lib/utils/tauri';
  import Button from '../../lib/components/Button.svelte';
  import LoadingState from '../../lib/components/LoadingState.svelte';
  import SearchField from '../../lib/components/SearchField.svelte';
  import ToolLogo from '../../lib/components/ToolLogo.svelte';
  import LoadingActionContent from '../../lib/components/LoadingActionContent.svelte';
  import PageHeader from '../../lib/components/PageHeader.svelte';
  import InlineNotice from '../../lib/components/InlineNotice.svelte';
  import EmptyState from '../../lib/components/EmptyState.svelte';
  import { FolderOpen, RotateCw } from '@lucide/svelte';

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
    huggingface: 'Hugging Face',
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

  /** A measured size, qualified when some of it could not be read. */
  function measured(bytes: number, quality?: string): string {
    if (quality === 'unavailable') return 'Unknown size';
    return `${quality === 'partial' ? '≥ ' : ''}${formatBytes(bytes)}`;
  }

  let title = $derived.by(() => {
    if (localModelsStore.isUnavailable) return 'Models';
    if (models.length === 0) return localModelsStore.isLoading ? 'Looking for models' : 'No models here';
    return `${measured(totalBytes, localModelsStore.isPartial ? 'partial' : 'fresh')} of models`;
  });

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

<div class="space-y-5">
  <PageHeader
    {title}
    subtitle="Weights that Ollama, Hugging Face, LM Studio and MLX downloaded."
    working={localModelsStore.isLoading}
  >
    {#snippet actions()}
      <Button variant="ghost" size="sm" disabled={isRefreshing || localModelsStore.isLoading} onclick={handleRefresh}>
        <LoadingActionContent busy={isRefreshing || localModelsStore.isLoading} busyLabel="Looking…" word="scanning">
          <RotateCw size={14} strokeWidth={1.6} aria-hidden="true" /><span>Look again</span>
        </LoadingActionContent>
      </Button>
    {/snippet}
  </PageHeader>

  {#if localModelsStore.error}
    <InlineNotice variant="destructive" message={localModelsStore.error} onDismiss={() => (localModelsStore.error = null)} />
  {/if}
  {#if localModelsStore.isUnavailable}
    <InlineNotice
      variant="destructive"
      title="Couldn’t look for models"
      message={localModelsStore.incompleteReasons[0] || 'Local model directories could not be read.'}
    />
  {:else if localModelsStore.isPartial}
    <InlineNotice
      variant="warning"
      title="Some models weren’t read"
      message={`${localModelsStore.skippedEntryCount} ${localModelsStore.skippedEntryCount === 1 ? 'item was' : 'items were'} skipped, so sizes are at least what is shown.`}
    />
  {/if}
  {#if revealError}
    <InlineNotice variant="destructive" title="Couldn’t show it" message={revealError} onDismiss={() => (revealError = null)} />
  {/if}

  {#if localModelsStore.isLoading && models.length === 0}
    <LoadingState message="Looking for models…" word="scanning" />
  {:else if models.length > 0}
    {#if models.length > 5 || searchQuery}<SearchField bind:value={searchQuery} label="Search models" class="max-w-72" />{/if}
    <ul class="rows border-y border-border" aria-label="Local models">
      {#each filteredModels as model (model.id)}
        <li class="row group">
          <ToolLogo names={[model.source, sourceLabels[model.source] ?? model.source]} size={20} />
          <div class="min-w-0 flex-1">
            <p class="truncate" title={model.name}>{model.name}</p>
            <p class="truncate text-meta text-muted-foreground" title={model.path}>
              {sourceLabels[model.source] ?? model.source}{model.format ? ` · ${model.format}` : ''}{model.last_modified ? ` · ${formatTimeAgo(model.last_modified)}` : ''}
            </p>
          </div>
          <span class="shrink-0 tabular-nums">{measured(model.size_bytes, model.quality)}</span>
          <span class="row-tools">
            <Button
              variant="ghost"
              size="icon"
              disabled={!canReveal()}
              onclick={() => void runReveal(() => tauriShowInFileManager(model.path), (message) => (revealError = message))}
              aria-label={`Show ${model.name} in file manager`}
              title={canReveal() ? platformContextStore.revealLabel : revealUnavailableReason()}
            >
              <FolderOpen size={15} strokeWidth={1.6} aria-hidden="true" />
            </Button>
            <Button variant="ghost" size="sm" class="danger" onclick={() => confirmDelete(model)} aria-label={`Delete ${model.name}`}>Delete</Button>
          </span>
        </li>
      {:else}
        <li class="py-10 text-center text-meta text-muted-foreground">Nothing matches “{searchQuery}”.</li>
      {/each}
    </ul>
  {:else if !localModelsStore.isUnavailable}
    <EmptyState
      title={localModelsStore.isPartial ? 'No model could be read in full' : 'No local models'}
      description={localModelsStore.isPartial ? 'Some model folders were unreadable or skipped.' : 'Weights from Ollama, Hugging Face, LM Studio and MLX appear here once you download them.'}
    />
  {/if}

  {#if modelToDelete}
    <ConfirmDialog
      title={`Delete ${modelToDelete.name}?`}
      detail={`This frees ${formatBytes(modelToDelete.size_bytes)}. Deleting is permanent. To use this model again, you download it again.`}
      tone="destructive" confirmLabel="Delete" busy={localModelsStore.isDeleting} busyLabel="Deleting…"
      onCancel={() => (modelToDelete = null)} onConfirm={executeDeleteModel}
    />
  {/if}
</div>
