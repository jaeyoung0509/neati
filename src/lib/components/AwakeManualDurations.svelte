<script lang="ts">
  import type { AwakeBehavior } from '../models/types';
  import { awakeStore } from '../stores/awake.svelte';
  import { awaitingFirstAnswer } from '../utils/loadPhase';
  import Button from './Button.svelte';
  import LoadingActionContent from './LoadingActionContent.svelte';
  import SegmentedChoice from './SegmentedChoice.svelte';

  /**
   * Manual Keep Awake durations. One request at a time: every duration is
   * disabled while a Keep Awake change saves or before the current state has
   * been read, and the chosen one says it is starting (#491).
   */
  const DURATIONS: readonly { minutes: number | null; label: string }[] = [
    { minutes: 30, label: '30 min' },
    { minutes: 60, label: '1 hour' },
    { minutes: 120, label: '2 hours' },
    { minutes: null, label: 'Until I stop it' },
  ];

  // Manual timer behavior is intentionally separate from automatic rules.
  let manualBehavior = $state<AwakeBehavior>('prevent_system_sleep');
  let locked = $derived(awakeStore.isLoading || awaitingFirstAnswer(awakeStore.loadPhase));

  function isStarting(minutes: number | null): boolean {
    const pending = awakeStore.pending;
    return pending?.kind === 'manual' && pending.durationSecs === (minutes === null ? null : minutes * 60);
  }

  function start(minutes: number | null) {
    // A rejected start is already recorded in the store's error.
    void awakeStore.setManual(minutes === null ? null : minutes * 60, manualBehavior).catch(() => undefined);
  }
</script>

<section aria-labelledby="manual-heading">
  <div class="flex flex-wrap items-center justify-between gap-3 pb-3">
    <h2 id="manual-heading" class="text-body">Keep it awake for</h2>
    <SegmentedChoice
      label="What stays awake"
      bind:value={manualBehavior}
      options={[
        { value: 'prevent_system_sleep', label: 'Mac only', title: 'Work continues while you are away; the display may turn off' },
        { value: 'keep_display_awake', label: 'Mac and display', title: 'Keeps both the computer and display awake while idle' },
      ]}
    />
  </div>
  <div class="grid grid-cols-2 gap-2 @md:grid-cols-4">
    {#each DURATIONS as duration (duration.label)}
      {@const starting = isStarting(duration.minutes)}
      <Button variant="secondary" size="lg" onclick={() => start(duration.minutes)} disabled={locked} aria-busy={starting} class="px-2">
        <LoadingActionContent busy={starting} busyLabel="Starting…">{duration.label}</LoadingActionContent>
      </Button>
    {/each}
  </div>
</section>
