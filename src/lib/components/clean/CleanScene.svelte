<script lang="ts">
  import type { CleanFlow } from '../../stores/cleanFlow.svelte';
  import { projectCleanupStore } from '../../stores/projectCleanup.svelte';
  import { scanStore } from '../../stores/scan.svelte';
  import { developerArtifactKindLabel } from '../../utils/developerArtifactKinds';
  import CrateScene from '../scenes/CrateScene.svelte';
  import VacuumScene from '../scenes/VacuumScene.svelte';

  /** The run that is under way: caches first, then project folders. */
  let { flow }: { flow: CleanFlow } = $props();
  let kinds = $derived(flow.selectedProjects.slice(0, 1).map((item) => developerArtifactKindLabel(item.kind)));
</script>

{#if projectCleanupStore.phase === 'cleaning'}
  <CrateScene names={kinds} />
{:else}
  <VacuumScene piles={flow.piles} percent={scanStore.cleanProgress.percent} />
{/if}
