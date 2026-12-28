<script lang="ts">
  import { platformContextStore } from '../../stores/platformContext.svelte';
  import { scanStore } from '../../stores/scan.svelte';
  import type { CleanFlow } from '../../stores/cleanFlow.svelte';
  import { formatBytes } from '../../utils/format';
  import Button from '../Button.svelte';
  import LoadingActionContent from '../LoadingActionContent.svelte';

  /** Caches an open app still uses, and the reviewed way to close it (#601). */
  let { flow, bytes }: { flow: CleanFlow; bytes: number } = $props();
</script>

<div class="row">
  <p class="min-w-0 flex-1">{formatBytes(bytes)} is held by open apps</p>
  {#if platformContextStore.context?.platform === 'macos'}
    <Button variant="outline" size="sm" disabled={!scanStore.canClean || flow.isPreparing || flow.quitBusy} onclick={() => void flow.previewQuit()}>
      <LoadingActionContent busy={flow.isPreviewingQuit} busyLabel="Checking apps…">Review apps…</LoadingActionContent>
    </Button>
  {/if}
</div>
