<script lang="ts">
  import type { CleanFlow } from '../../stores/cleanFlow.svelte';
  import { projectCleanupStore } from '../../stores/projectCleanup.svelte';
  import { scanStore } from '../../stores/scan.svelte';
  import { artifactLogo } from '../../utils/developerArtifactKinds';
  import CrateScene from '../scenes/CrateScene.svelte';
  import VacuumScene from '../scenes/VacuumScene.svelte';

  /** The run that is under way: caches first, then project folders. */
  let { flow }: { flow: CleanFlow } = $props();
  let crate = $derived(flow.selectedProjects.slice(0, 1).flatMap(artifactLogo));
</script>

{#if projectCleanupStore.phase === 'cleaning'}
  <CrateScene names={crate} />
{:else}
  <VacuumScene piles={flow.piles} percent={scanStore.cleanProgress.percent} />
{/if}
