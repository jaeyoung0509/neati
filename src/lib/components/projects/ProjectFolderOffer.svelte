<script lang="ts">
  import { onMount } from 'svelte';
  import { projectFolderOfferStore as defaultStore, type ProjectFolderOfferStore } from '../../stores/projectFolderOffer.svelte';
  import { suggestionFacts } from '../../utils/developerArtifactKinds';
  import Button from '../Button.svelte';
  import LoadingActionContent from '../LoadingActionContent.svelte';

  /** "Is this where your code lives?" with the folder neati found (#597). */
  interface Props {
    store?: ProjectFolderOfferStore;
    /** Opens the page where any other folder can be chosen. */
    onChoose: () => void;
  }

  let { store = defaultStore, onChoose }: Props = $props();

  onMount(() => void store.load());
</script>

{#if store.suggestion}
  {@const folder = store.suggestion}
  <section class="row enter-fade" aria-label="Your code folder">
    <div class="min-w-0 flex-1">
      <p class="truncate text-body">Is your code in {folder.display_path}?</p>
      <p class="truncate text-caption text-muted-foreground">{suggestionFacts(folder)}</p>
      {#if store.error}<p class="text-caption text-warning" role="alert">{store.error}</p>{/if}
    </div>
    <Button variant="ghost" size="sm" disabled={store.isAdding} onclick={onChoose}>Another folder…</Button>
    <Button variant="outline" size="sm" disabled={store.isAdding} onclick={() => void store.accept()} aria-label={`Add ${folder.display_path}`}>
      <LoadingActionContent busy={store.isAdding} busyLabel="Adding…">Add</LoadingActionContent>
    </Button>
  </section>
{:else}
  <Button variant="secondary" size="sm" onclick={onChoose}>Add a project folder</Button>
{/if}
