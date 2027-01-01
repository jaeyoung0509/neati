<script lang="ts">
  import type { AwakeBehavior } from '../models/types';
  import { awakeStore } from '../stores/awake.svelte';
  import { awaitingFirstAnswer } from '../utils/loadPhase';
  import LoadingActionContent from './LoadingActionContent.svelte';
  import Switch from './Switch.svelte';

  /**
   * The manual timer as one strip: Off, then how long. One press starts,
   * changes or stops it. Every choice waits while a change saves or before the
   * current state has been read (#491).
   */
  const DURATIONS: readonly { seconds: number | null; label: string }[] = [
    { seconds: 1800, label: '30 min' },
    { seconds: 3600, label: '1 hour' },
    { seconds: 7200, label: '2 hours' },
    { seconds: null, label: 'Until I stop it' },
  ];

  /** What the next timer keeps on; a running one answers for itself. */
  let nextBehavior = $state<AwakeBehavior>('prevent_system_sleep');
  let running = $derived(awakeStore.state.is_active && awakeStore.state.trigger === 'manual');
  let behavior = $derived(running ? awakeStore.state.behavior ?? nextBehavior : nextBehavior);
  let answered = $derived(awakeStore.loadPhase === 'ready');
  let locked = $derived(awakeStore.isLoading || awaitingFirstAnswer(awakeStore.loadPhase));
  let stopping = $derived(awakeStore.pending?.kind === 'stop-manual');

  function isStarting(seconds: number | null): boolean {
    const pending = awakeStore.pending;
    return pending?.kind === 'manual' && pending.durationSecs === seconds;
  }

  // A rejected change is already recorded in the store's error.
  function start(seconds: number | null) {
    void awakeStore.setManual(seconds, behavior).catch(() => undefined);
  }

  function keepDisplay(on: boolean) {
    nextBehavior = on ? 'keep_display_awake' : 'prevent_system_sleep';
    if (running) void awakeStore.setManualBehavior(nextBehavior).catch(() => undefined);
  }
</script>

{#snippet choice(label: string, chosen: boolean, busy: boolean, busyLabel: string, onclick: () => void)}
  <button type="button" class="choice" class:chosen aria-pressed={chosen} aria-busy={busy} disabled={locked} {onclick}>
    <LoadingActionContent {busy} {busyLabel}>{label}</LoadingActionContent>
  </button>
{/snippet}

<section aria-labelledby="manual-heading">
  <h2 id="manual-heading" class="pb-3 text-body">Keep awake now</h2>
  <div class="strip" role="group" aria-labelledby="manual-heading">
    {@render choice('Off', answered && !running, stopping, 'Stopping…', () => { if (running) void awakeStore.disableManual(); })}
    {#each DURATIONS as { seconds, label } (label)}
      {@render choice(label, running && awakeStore.manualDuration === seconds, isStarting(seconds), 'Starting…', () => start(seconds))}
    {/each}
  </div>
  <div class="flex items-center justify-between gap-4 pt-3">
    <span class="text-meta text-muted-foreground">Keep the display on too</span>
    <Switch checked={behavior === 'keep_display_awake'} disabled={locked} ariaLabel="Keep the display on too" onchange={keepDisplay} />
  </div>
</section>

<style>
  .strip { display: grid; grid-template-columns: repeat(6, 1fr); gap: 3px; padding: 4px; border-radius: 14px; background: hsl(var(--foreground) / 0.06); }
  .choice {
    grid-column: span 2;
    height: 2.5rem;
    padding: 0 0.5rem;
    border-radius: 10px;
    white-space: nowrap;
    color: hsl(var(--muted-foreground));
    transition: background-color var(--duration-fast), color var(--duration-fast);
  }
  /* Narrow: three above, two below. */
  .choice:nth-child(n + 4) { grid-column: span 3; }
  @container (min-width: 34rem) {
    .strip { grid-template-columns: repeat(4, 1fr) 1.35fr; }
    .choice, .choice:nth-child(n + 4) { grid-column: auto; }
  }
  .choice:hover:not(:disabled) { color: hsl(var(--foreground)); }
  .choice:focus-visible { outline: none; box-shadow: 0 0 0 2px hsl(var(--ring)); }
  .choice:disabled:not([aria-busy='true']) { opacity: 0.6; }
  .chosen { background: hsl(var(--card)); color: hsl(var(--foreground)); box-shadow: 0 1px 2px hsl(0 0% 0% / 0.1); }
  :global(.dark) .chosen { background: hsl(var(--foreground) / 0.12); box-shadow: none; }
</style>
