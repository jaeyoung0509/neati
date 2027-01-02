<script lang="ts">
  import type { Behind } from '../../utils/systemReadings';
  import AppUse from './AppUse.svelte';

  /** Apps and what each one uses, most first. */
  interface Props {
    apps: readonly Behind[];
    label: string;
    class?: string;
  }

  let { apps, label, class: className = '' }: Props = $props();
</script>

<ul class="space-y-2 {className}" aria-label={label}>
  {#each apps as app (app.name)}<li><AppUse {...app} /></li>{/each}
</ul>
