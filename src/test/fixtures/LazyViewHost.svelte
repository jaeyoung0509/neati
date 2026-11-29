<script lang="ts">
  import LazyView from '../../lib/components/LazyView.svelte';
  import type { LazyComponent } from '../../lib/utils/lazyComponent';

  // Renders a lazily loaded fixture view with a prop, as the dashboard does.
  let { view, label, greeting = 'Hello' }: {
    view: LazyComponent<{ greeting: string }>;
    label?: string;
    greeting?: string;
  } = $props();
</script>

<LazyView {view} {label}>
  {#snippet children(Loaded)}<Loaded {greeting} />{/snippet}
</LazyView>
