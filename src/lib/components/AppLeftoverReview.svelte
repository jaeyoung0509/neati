<script lang="ts">
  import { describeError } from '../utils/errors';
  import type { AppLeftoverClassification, AppLeftoverInventory } from '../models/types';
  import Button from './Button.svelte';
  import Checkbox from './Checkbox.svelte';
  import InlineNotice from './InlineNotice.svelte';
  import { FolderOpen, RefreshCw } from '@lucide/svelte';
  import { formatBytes } from '../utils/format';
  import { tauriGetAppLeftovers, tauriShowInFileManager } from '../utils/tauri';
  import { canReveal, revealUnavailableReason, runReveal } from '../utils/reveal';
  import { platformContextStore } from '../stores/platformContext.svelte';

  interface Props { initialInventory?: AppLeftoverInventory | null; initialOpen?: boolean; }
  let { initialInventory = null, initialOpen = false }: Props = $props();
  // svelte-ignore state_referenced_locally
  let inventory = $state<AppLeftoverInventory | null>(initialInventory);
  let loading = $state(false);
  let error = $state<string | null>(null);
  let revealError = $state<string | null>(null);
  // svelte-ignore state_referenced_locally
  let opened = $state(initialOpen);
  let showInstalled = $state(false);
  let visibleItems = $derived(inventory?.items.filter(item => showInstalled || item.classification !== 'installed_owner') ?? []);
  const labels: Record<AppLeftoverClassification, string> = {
    installed_owner: 'Installed owner found',
    possible_removed_owner: 'Possible removed owner',
    ambiguous_shared_owner: 'Owner uncertain or shared',
    incomplete_inventory: 'Owner check incomplete',
    protected_state: 'Protected state',
  };
  async function refresh() {
    if (loading) return;
    loading = true;
    error = null;
    try { inventory = await tauriGetAppLeftovers(); }
    catch (cause) { error = describeError(cause); }
    finally { loading = false; }
  }
</script>

<details open={opened} class="group/leftovers" ontoggle={(event) => {
  opened = event.currentTarget.open;
  if (opened && !inventory && !loading && !error) void refresh();
}}>
  <summary class="w-fit rounded-sm focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring">
    What deleted apps may have left behind
    <span class="ml-1 text-meta text-muted-foreground">Look only</span>
  </summary>
  {#if opened}
    <div class="space-y-3 pt-3">
      <div class="flex flex-wrap items-start justify-between gap-3">
        <p class="max-w-prose text-meta text-muted-foreground">Files in your Library named after an app that may be gone.</p>
        <Button variant="secondary" size="sm" onclick={() => void refresh()} disabled={loading}>
          <RefreshCw size={14} aria-hidden="true" />{loading ? 'Looking…' : 'Look again'}
        </Button>
      </div>
      {#if error}<InlineNotice variant="destructive" title="Couldn’t check what it leaves behind" message={error} />{/if}
      {#if revealError}<InlineNotice variant="destructive" title="Couldn’t show it" message={revealError} />{/if}
      {#if loading}<p class="text-meta text-muted-foreground" role="status">Looking through your Library…</p>{/if}
      {#if inventory}
        {#if loading || error}<p class="text-meta text-muted-foreground">Showing the last result until this one finishes.</p>{/if}
        <p class="text-meta text-muted-foreground">{inventory.limitation}</p>
        {#if inventory.quality !== 'fresh'}
          <InlineNotice variant="info" title={inventory.quality === 'unavailable' ? 'Couldn’t check what it leaves behind' : 'Some leftovers weren’t checked'} message={inventory.incomplete_reasons[0] ?? 'Some places could not be checked, so there may be more.'} />
        {/if}
        <Checkbox checked={showInstalled} onchange={(checked) => { showInstalled = checked; }}
          ariaLabel="Include files of installed apps" label="Include files of installed apps"
          class="w-fit justify-start gap-2 text-muted-foreground" />
        <p class="text-caption text-muted-foreground">{visibleItems.length} {visibleItems.length === 1 ? 'item' : 'items'} in {inventory.observed_roots} places</p>
        {#if visibleItems.length === 0}
          <p class="py-2 text-meta text-muted-foreground">{inventory.quality === 'fresh' ? 'Nothing left behind in the places neati checks.' : 'Nothing found, but some places could not be checked.'}</p>
        {:else}
          <ul class="rows border-y border-border" aria-label="What deleted apps may have left behind">
            {#each visibleItems as item (item.id)}
              <li class="space-y-1.5 py-3">
                <div class="flex items-start justify-between gap-3">
                  <div class="min-w-0">
                    <p class="break-words text-body">{item.name}</p>
                    <p class="mt-1 text-caption text-muted-foreground">{labels[item.classification]}</p>
                  </div>
                  <span class="shrink-0 whitespace-nowrap text-meta tabular-nums">
                    {item.quality === 'unavailable' ? 'Unknown size' : `${item.quality === 'partial' ? 'At least ' : ''}${formatBytes(item.allocated_size)}`}
                  </span>
                </div>
                <details class="text-meta">
                  <summary class="w-fit cursor-pointer text-muted-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring">Where it is</summary>
                  <div class="mt-2 space-y-2">
                    <p class="max-w-prose text-muted-foreground">{item.evidence}</p>
                    {#if item.owner_names.length}<p class="text-muted-foreground">Matching apps: {item.owner_names.join(', ')}</p>{/if}
                    {#if item.incomplete_reason}<p class="text-muted-foreground">{item.incomplete_reason}</p>{/if}
                    <p class="break-all text-caption text-muted-foreground">{item.display_path}</p>
                    <Button variant="ghost" size="sm" disabled={!canReveal()} title={!canReveal() ? revealUnavailableReason() : undefined}
                      onclick={() => void runReveal(() => tauriShowInFileManager(item.display_path), message => revealError = message)}>
                      <FolderOpen size={14} aria-hidden="true" />{platformContextStore.revealLabel}
                    </Button>
                  </div>
                </details>
              </li>
            {/each}
          </ul>
        {/if}
        {#if inventory.incomplete_reasons.length > 1}
          <details class="text-meta text-muted-foreground"><summary class="cursor-pointer focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring">What couldn’t be checked</summary>
            <ul class="mt-2 list-disc space-y-1 pl-4">{#each inventory.incomplete_reasons as reason}<li>{reason}</li>{/each}</ul>
          </details>
        {/if}
      {/if}
    </div>
  {/if}
</details>
