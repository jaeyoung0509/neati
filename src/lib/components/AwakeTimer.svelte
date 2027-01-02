<script lang="ts">
  import type { AwakeBehavior } from '../models/types';
  import { awakeStore } from '../stores/awake.svelte';
  import { TIMER_LENGTHS, TIMER_STEP_SECONDS, clockValue, secondsUntilClock, timerEndHint } from '../utils/awakeTimer';
  import { awaitingFirstAnswer } from '../utils/loadPhase';
  import Button from './Button.svelte';
  import LoadingActionContent from './LoadingActionContent.svelte';
  import Switch from './Switch.svelte';

  /**
   * The manual timer: one press for a common length from now, or the clock time
   * it should end. The headline of the page counts down, so nothing here does.
   * Every choice waits while a change saves or before the current state has
   * been read (#491).
   */
  let { now }: { now: number } = $props();

  /** What the next timer keeps on; a running one answers for itself. */
  let nextBehavior = $state<AwakeBehavior>('prevent_system_sleep');
  /** A clock time that is typed but not started. */
  let typed = $state<string | null>(null);

  let locked = $derived(awakeStore.isLoading || awaitingFirstAnswer(awakeStore.loadPhase));
  let running = $derived(awakeStore.state.is_active && awakeStore.state.trigger === 'manual');
  let behavior = $derived(running ? awakeStore.state.behavior ?? nextBehavior : nextBehavior);
  let endsAt = $derived(running && awakeStore.state.manual_expires_at != null ? awakeStore.state.manual_expires_at * 1000 : null);
  let left = $derived(endsAt === null ? null : Math.round((endsAt - now) / 1000));
  let typedSeconds = $derived(typed === null ? null : secondsUntilClock(typed, now));
  let stopping = $derived(awakeStore.pending?.kind === 'stop-manual');

  function isStarting(seconds: number | null): boolean {
    const pending = awakeStore.pending;
    return pending?.kind === 'manual' && pending.durationSecs === seconds;
  }

  // A rejected change is already recorded in the store's error.
  function start(seconds: number | null) {
    typed = null;
    void awakeStore.setManual(seconds, behavior).catch(() => undefined);
  }

  function startTyped() {
    const seconds = typed === null ? null : secondsUntilClock(typed, Date.now());
    if (seconds !== null && !locked) start(seconds);
  }

  function keepDisplay(on: boolean) {
    nextBehavior = on ? 'keep_display_awake' : 'prevent_system_sleep';
    if (running) void awakeStore.setManualBehavior(nextBehavior).catch(() => undefined);
  }
</script>

<section aria-labelledby="manual-heading">
  <div class="flex h-8 items-center justify-between gap-4">
    <h2 id="manual-heading" class="text-body">Keep awake now</h2>
    {#if running}
      <Button size="sm" disabled={locked} aria-busy={stopping} onclick={() => void awakeStore.disableManual()}>
        <LoadingActionContent busy={stopping} busyLabel="Stopping…">Stop</LoadingActionContent>
      </Button>
    {/if}
  </div>

  <div class="lengths" role="group" aria-label="For how long, from now">
    {#each TIMER_LENGTHS as { seconds, label } (label)}
      <Button variant="secondary" size="lg" class="w-full px-2 font-normal" disabled={locked} aria-busy={isStarting(seconds)} onclick={() => start(seconds)}>{label}</Button>
    {/each}
  </div>

  <div class="until">
    <label for="awake-until">{running ? 'Until' : 'Or until'}</label>
    <input
      id="awake-until"
      type="time"
      value={typed ?? (endsAt === null ? '' : clockValue(endsAt))}
      disabled={awaitingFirstAnswer(awakeStore.loadPhase)}
      oninput={(event) => { typed = event.currentTarget.value; }}
      onkeydown={(event) => {
        if (event.key === 'Enter') startTyped();
        else if (event.key === 'Escape') typed = null;
      }}
    />
    {#if typedSeconds !== null}
      <Button size="sm" disabled={locked} onclick={startTyped}>Start</Button>
      <span role="status">{timerEndHint(typedSeconds, now)}</span>
    {:else if left !== null}
      <Button variant="secondary" size="sm" disabled={locked || left <= TIMER_STEP_SECONDS} aria-label="End 15 minutes earlier" onclick={() => start(left - TIMER_STEP_SECONDS)}>−15 min</Button>
      <Button variant="secondary" size="sm" disabled={locked} aria-label="End 15 minutes later" onclick={() => start(left + TIMER_STEP_SECONDS)}>+15 min</Button>
    {/if}
  </div>

  <div class="flex items-center justify-between gap-4 pt-3">
    <span class="text-meta text-muted-foreground">Keep the display on too</span>
    <Switch checked={behavior === 'keep_display_awake'} disabled={locked} ariaLabel="Keep the display on too" onchange={keepDisplay} />
  </div>
</section>

<style>
  .lengths { display: grid; grid-template-columns: repeat(3, 1fr); gap: 0.5rem; padding-top: 0.5rem; }
  @container (min-width: 34rem) { .lengths { grid-template-columns: repeat(6, 1fr); } }
  .until { display: flex; align-items: center; gap: 0.5rem; min-height: 2rem; padding-top: 0.75rem; font-size: 0.8125rem; color: hsl(var(--muted-foreground)); }
  input[type='time'] {
    height: 2rem;
    padding: 0 0.625rem;
    border: 0;
    border-radius: 9px;
    background: hsl(var(--foreground) / 0.06);
    color: hsl(var(--foreground));
    font: inherit;
    font-variant-numeric: tabular-nums;
  }
  input[type='time']:focus-visible { outline: none; box-shadow: 0 0 0 2px hsl(var(--ring)); }
  input[type='time']::-webkit-calendar-picker-indicator { display: none; }
  :global(.dark) input[type='time'] { color-scheme: dark; }
</style>
