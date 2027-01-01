<script lang="ts">
  import type { Snippet } from 'svelte';
  import ShareCode from '../ShareCode.svelte';

  /** A running link, to scan or to send. A link that no longer works has no code. */
  let { url, works, title, children }: { url: string; works: boolean; title: string; children: Snippet } = $props();
  const id = $props.id();
</script>

<section class="flex flex-wrap items-start gap-x-5 gap-y-3" aria-labelledby={id}>
  {#if works}<ShareCode {url} />{/if}
  <div class="min-w-0 flex-1 basis-72 space-y-2">
    <h2 {id} class="text-body">{works ? title : 'The link'}</h2>
    <p class="inset-surface select-all break-all px-3.5 py-2.5" data-share-link>{url}</p>
    <p class="max-w-prose text-meta text-muted-foreground">{@render children()}</p>
  </div>
</section>
