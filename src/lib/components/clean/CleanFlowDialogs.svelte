<script lang="ts">
  import type { CleanFlow } from '../../stores/cleanFlow.svelte';
  import { scanStore } from '../../stores/scan.svelte';
  import CleanResultModal from '../CleanResultModal.svelte';
  import CleanupQuitDialog from '../CleanupQuitDialog.svelte';
  import CleanupReviewDialog from '../CleanupReviewDialog.svelte';

  /** Every dialog one Clean can open. */
  interface Props {
    flow: CleanFlow;
    /** The page region that keeps focus while the run works. */
    regionId: string;
    /** Receives focus when the result closes. */
    returnFocusId?: string;
    /** Called when the person closes the result. */
    onResultClose?: () => void;
  }

  let { flow, regionId, returnFocusId, onResultClose }: Props = $props();

  const focusRegion = () => document.getElementById(regionId)?.focus({ preventScroll: true });

  function closeResult() {
    flow.showResult = false;
    onResultClose?.();
  }

  function confirm() {
    // The trigger becomes disabled during cleanup. Focus the page region while
    // work runs; restoring to a tab made WebKit draw a prominent focus
    // rectangle around something the person had not chosen.
    queueMicrotask(focusRegion);
    void flow.confirmReview().then((finished) => { if (!finished) focusRegion(); });
  }
</script>

{#if flow.review}
  <CleanupReviewDialog
    plan={flow.review.plan}
    items={flow.items}
    projects={flow.review.projects}
    disabled={flow.reviewExpired}
    onCancel={() => flow.cancelReview()}
    onConfirm={confirm}
  />
{/if}

{#if flow.showResult && scanStore.lastCleanResult}
  <CleanResultModal
    result={scanStore.lastCleanResult}
    projects={flow.projectOutcome}
    onClose={closeResult}
    returnFocusTargetId={returnFocusId}
  />
{/if}

{#if flow.quitPreview}
  <CleanupQuitDialog preview={flow.quitPreview} busy={flow.quitBusy} progress={flow.quitProgress} onCancel={() => flow.cancelQuit()} onConfirm={() => void flow.confirmQuit()} />
{/if}
