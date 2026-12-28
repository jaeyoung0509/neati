<script lang="ts">
  import { projectCleanupStore } from '../../stores/projectCleanup.svelte';
  import { scanStore } from '../../stores/scan.svelte';
  import { cleanPhaseLabel } from '../../utils/cleanProgress';
  import ElapsedTime from '../ElapsedTime.svelte';

  /**
   * A running cleanup in words (#491): the target being removed, its place in
   * the plan and the elapsed time. Nothing here estimates time remaining.
   */
  let progress = $derived(scanStore.cleanProgress);
</script>

<p aria-busy="true" data-clean-progress>
  <span role="status" aria-live="polite">
    {#if scanStore.isCleaning}{cleanPhaseLabel(progress.currentItem, progress.index, progress.total)}
    {:else if projectCleanupStore.phase === 'cleaning'}Removing project build output…
    {:else}Checking what is left…{/if}
  </span>
  {#if scanStore.isCleaning && scanStore.cleanStartedAt !== null}<span> · <ElapsedTime since={scanStore.cleanStartedAt} /></span>{/if}
</p>
