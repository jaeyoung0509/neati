<script lang="ts">
  import { tick } from 'svelte';
  import type { CleanFlow } from '../../stores/cleanFlow.svelte';
  import { cleanReportStore } from '../../stores/cleanReport.svelte';
  import CleanupQuitDialog from '../CleanupQuitDialog.svelte';
  import CleanupReviewDialog from '../CleanupReviewDialog.svelte';

  /** Every question one Clean can ask. Its result is on the page (#628). */
  interface Props {
    flow: CleanFlow;
    /** The page region that keeps focus while the run works. */
    regionId: string;
  }

  let { flow, regionId }: Props = $props();

  const focusRegion = () => document.getElementById(regionId)?.focus({ preventScroll: true });

  // The button that started a run leaves the page with it, and the run and its
  // result are at the top. Nothing scrolls or moves focus when it ends.
  $effect(() => {
    if (!flow.isRunning) return;
    void tick().then(() => {
      focusRegion();
      document.getElementById(regionId)?.closest('main')?.scrollTo({ top: 0 });
    });
  });

  function confirm() {
    // The trigger becomes disabled during cleanup. Focus the page region while
    // work runs; restoring to a tab made WebKit draw a prominent focus
    // rectangle around something the person had not chosen.
    queueMicrotask(focusRegion);
    void flow.confirmReview().then((finished) => { if (!finished) focusRegion(); });
  }
</script>

<!-- Always here, so a result that arrives later is announced once. -->
<p class="sr-only" role="status">{cleanReportStore.view?.announcement ?? ''}</p>

{#if flow.review}
  <CleanupReviewDialog
    plan={flow.review.plan}
    items={flow.items}
    projects={flow.review.projects?.items}
    projectsLeftOut={flow.review.projectsLeftOut}
    disabled={flow.reviewExpired}
    onCancel={() => flow.cancelReview()}
    onConfirm={confirm}
  />
{/if}

{#if flow.quitPreview}
  <CleanupQuitDialog preview={flow.quitPreview} busy={flow.quitBusy} progress={flow.quitProgress} onCancel={() => flow.cancelQuit()} onConfirm={() => void flow.confirmQuit()} />
{/if}
