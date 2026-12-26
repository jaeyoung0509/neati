<script lang="ts">
  import type { ProjectCleanOutcome } from '../utils/cleanResult';
  import InlineNotice from './InlineNotice.svelte';
  import RemovalOutcomeCard from './RemovalOutcomeCard.svelte';

  /**
   * What the last Clean did to project build output (#547), with the reasons
   * the backend gave for anything it kept.
   */
  let { outcome }: { outcome: ProjectCleanOutcome } = $props();
</script>

{#if outcome.removal}
  <RemovalOutcomeCard result={outcome.removal} singular="project folder" plural="project folders" reasonsOpen />
{:else if outcome.error}
  <InlineNotice variant="destructive" title="Project build output was not removed" message={outcome.error} />
{/if}
