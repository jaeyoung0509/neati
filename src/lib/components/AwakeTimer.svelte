<script lang="ts">
  import type { AwakeBehavior } from '../models/types';
  import { awakeStore } from '../stores/awake.svelte';
  import { NO_END, TIMER_MARKS, clockLabel, clockValue, secondsUntilClock, timerLength, timerLengthLabel, timerPosition } from '../utils/awakeTimer';
  import { awaitingFirstAnswer } from '../utils/loadPhase';
  import SliderBar from './SliderBar.svelte';
  import Switch from './Switch.svelte';

  /**
   * The manual timer as one bar that empties as time passes. Drag it, press a
   * length under it, or give the clock time it should end. Nothing can be set
   * before the current state has been read (#491).
   */
  let { now }: { now: number } = $props();

  /** What the next timer keeps on; a running one answers for itself. */
  let nextBehavior = $state<AwakeBehavior>('prevent_system_sleep');
  let dragged = $state<number | null>(null);
  /** The clock time being typed, until Return or leaving the field. */
  let typed = $state<string | null>(null);

  let unread = $derived(awaitingFirstAnswer(awakeStore.loadPhase));
  let locked = $derived(awakeStore.isLoading || unread);
  let running = $derived(awakeStore.state.is_active && awakeStore.state.trigger === 'manual');
  let behavior = $derived(running ? awakeStore.state.behavior ?? nextBehavior : nextBehavior);
  let endsAt = $derived(running && awakeStore.state.manual_expires_at != null ? awakeStore.state.manual_expires_at * 1000 : null);
  let rest = $derived(!running ? 0 : timerPosition(endsAt === null ? null : Math.max(0, (endsAt - now) / 1000)));
  // A running timer is never Off, however little is left of it.
  let value = $derived(running ? Math.max(1, Math.round(rest)) : 0);

  let words = $derived.by(() => {
    if (unread) return '';
    const seconds = dragged === null ? null : timerLength(dragged);
    if (dragged === null ? !running : seconds === 0) return 'Off';
    if (dragged === null) return endsAt === null ? 'Until you stop it' : `Until ${clockLabel(endsAt, now)}`;
    return seconds === null ? 'Until you stop it' : `${timerLengthLabel(seconds)}, until ${clockLabel(now + seconds * 1000, now)}`;
  });

  // A rejected change is already recorded in the store's error.
  function start(seconds: number | null): Promise<unknown> {
    return awakeStore.setManual(seconds, behavior).catch(() => undefined);
  }

  function choose(stop: number): Promise<unknown> | undefined {
    const seconds = timerLength(stop);
    if (seconds !== 0) return start(seconds);
    return running ? awakeStore.disableManual() : undefined;
  }

  function endAtTyped() {
    const seconds = typed === null ? null : secondsUntilClock(typed, Date.now());
    typed = null;
    if (seconds !== null) void start(seconds);
  }

  function keepDisplay(on: boolean) {
    nextBehavior = on ? 'keep_display_awake' : 'prevent_system_sleep';
    if (running) void awakeStore.setManualBehavior(nextBehavior).catch(() => undefined);
  }

  function busy(stop: number): boolean {
    const pending = awakeStore.pending;
    return stop === 0 ? pending?.kind === 'stop-manual' : pending?.kind === 'manual' && pending.durationSecs === timerLength(stop);
  }
</script>

<section aria-labelledby="manual-heading">
  <div class="flex items-baseline justify-between gap-4 pb-1">
    <h2 id="manual-heading" class="text-body">Keep awake now</h2>
    <span class="text-meta tabular-nums">{words}</span>
  </div>
  <SliderBar min={0} max={NO_END} {value} {rest} bind:dragged fill={[0, dragged ?? rest]} label="Keep this Mac awake for" valueText={words} disabled={unread} onchange={choose} />
  <div class="marks" role="group" aria-label="Common lengths">
    {#each TIMER_MARKS as { stop, label } (stop)}
      <button
        type="button"
        class:chosen={!unread && (dragged ?? (stop === 0 || stop === NO_END ? rest : null)) === stop}
        style="left:{(stop / NO_END) * 100}%"
        aria-busy={busy(stop)}
        disabled={locked}
        onclick={() => void choose(stop)}
      >{label}</button>
    {/each}
  </div>

  <div class="row">
    <label for="awake-until">Or until a set time</label>
    <input
      id="awake-until"
      type="time"
      value={typed ?? (endsAt === null ? '' : clockValue(endsAt))}
      disabled={unread}
      oninput={(event) => { typed = event.currentTarget.value; }}
      onblur={endAtTyped}
      onkeydown={(event) => {
        if (event.key === 'Enter') endAtTyped();
        else if (event.key === 'Escape') typed = null;
      }}
    />
  </div>
  <div class="row">
    <span>Keep the display on too</span>
    <Switch checked={behavior === 'keep_display_awake'} disabled={locked} ariaLabel="Keep the display on too" onchange={keepDisplay} />
  </div>
</section>

<style>
  .marks { position: relative; height: 1.75rem; margin-bottom: 0.5rem; font-size: 0.8125rem; }
  .marks button {
    position: absolute;
    height: 100%;
    padding: 0 0.5rem;
    border-radius: 8px;
    translate: -50%;
    white-space: nowrap;
    color: hsl(var(--muted-foreground));
    transition: color var(--duration-fast), background-color var(--duration-fast);
  }
  /* The ends line up with the ends of the bar. */
  .marks button:first-child { translate: 0; margin-left: -0.5rem; }
  .marks button:last-child { translate: -100%; margin-left: 0.5rem; }
  .marks button:hover:not(:disabled) { color: hsl(var(--foreground)); background: hsl(var(--foreground) / 0.06); }
  .marks button:focus-visible { outline: none; box-shadow: 0 0 0 2px hsl(var(--ring)); }
  .marks .chosen { color: hsl(var(--foreground)); font-weight: 500; }
  .row { display: flex; align-items: center; justify-content: space-between; gap: 1rem; min-height: 2.5rem; font-size: 0.8125rem; color: hsl(var(--muted-foreground)); }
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
