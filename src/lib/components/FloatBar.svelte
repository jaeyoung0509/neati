<script lang="ts">
  import type { Snippet } from 'svelte';

  /** The one action of a page, floating over the rows it acts on. */
  let { label, children }: { label: string; children: Snippet } = $props();
</script>

<div class="float-bar overlay-surface enter-bar" role="group" aria-label={label}>
  {@render children()}
</div>
