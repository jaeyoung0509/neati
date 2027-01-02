<script lang="ts">
  import { Minus, Plus } from '@lucide/svelte';
  import type { AwakeBehavior } from '../models/types';
  import { awakeStore } from '../stores/awake.svelte';
  import { awakeSessionLabel } from '../utils/awake';
  import { TIMER_LENGTHS, clockLabel, clockValue, secondsUntilClock, stepTimer, timerNumber } from '../utils/awakeTimer';
  import { awaitingFirstAnswer } from '../utils/loadPhase';
  import Button from './Button.svelte';
  import CrewMember from './CrewMember.svelte';
  import LoadingActionContent from './LoadingActionContent.svelte';
  import SentenceValue from './SentenceValue.svelte';
  import Switch from './Switch.svelte';

  /**
   * The timer: one number, − and + beside it, and one button. The number is how
   * long it will run, or the time left once it does, and everything that changes
   * it works the same in both. Nothing starts before the current state has been
   * read, and one change is saved at a time (#491).
   */
  let { now, working }: { now: number; working: boolean } = $props();

  /** What the next timer runs for: a length, or up to a clock time. */
  let next = $state<{ seconds: number | null } | { until: string }>({ seconds: 3600 });
  /** What the next timer keeps on; a running one answers for itself. */
  let nextBehavior = $state<AwakeBehavior>('prevent_system_sleep');
  let open = $state(false);
  /** A clock time that is typed but not taken over. */
  let typed = $state<string | null>(null);

  let unread = $derived(awaitingFirstAnswer(awakeStore.loadPhase));
  let running = $derived(awakeStore.state.is_active && awakeStore.state.trigger === 'manual');
  let behavior = $derived(running ? awakeStore.state.behavior ?? nextBehavior : nextBehavior);
  let seconds = $derived.by(() => {
    if (!running) return 'until' in next ? secondsUntilClock(next.until, now) : next.seconds;
    const expiresAt = awakeStore.state.manual_expires_at ?? null;
    return expiresAt === null ? null : Math.max(0, expiresAt - now / 1000);
  });
  let end = $derived(seconds === null ? 'you stop it' : clockLabel(now + seconds * 1000, now));
  let busy = $derived(awakeStore.pending?.kind === 'manual' || awakeStore.pending?.kind === 'stop-manual');

  // A rejected change is already recorded in the store's error.
  function start(length: number | null) {
    void awakeStore.setManual(length === null ? null : Math.ceil(length), behavior).catch(() => undefined);
  }

  function set(length: number | null) {
    typed = null;
    if (running) start(length);
    else next = { seconds: length };
  }

  function step(direction: -1 | 1) {
    if (seconds !== null) set(stepTimer(seconds, direction));
  }

  function takeTyped() {
    const length = typed === null ? null : secondsUntilClock(typed, Date.now());
    if (typed === null || length === null) return;
    if (running) start(length);
    else next = { until: typed };
    typed = null;
  }

  function startOrStop() {
    if (running) void awakeStore.disableManual();
    else {
      takeTyped();
      start('until' in next ? secondsUntilClock(next.until, Date.now()) : next.seconds);
    }
    open = false;
  }

  function keepDisplay(on: boolean) {
    nextBehavior = on ? 'keep_display_awake' : 'prevent_system_sleep';
    if (running) void awakeStore.setManualBehavior(nextBehavior).catch(() => undefined);
  }
</script>

<section aria-label="Timer" class="text-center">
  <div class="flex justify-center"><CrewMember who="hoot" size={116} active motion={working ? 'work' : 'idle'} /></div>

  <div class="flex items-center justify-center gap-3 pt-2">
    <button type="button" class="step" aria-label="Shorter" title="Shorter" disabled={unread || seconds === null} onclick={() => step(-1)}><Minus size={18} strokeWidth={1.5} aria-hidden="true" /></button>
    <button type="button" class="number" class:running aria-label={`${timerNumber(seconds)}. Choose how long`} aria-expanded={open} disabled={unread} onclick={() => (open = !open)}>{timerNumber(seconds)}</button>
    <button type="button" class="step" aria-label="Longer" title="Longer" disabled={unread || seconds === null} onclick={() => step(1)}><Plus size={18} strokeWidth={1.5} aria-hidden="true" /></button>
  </div>

  <p class="text-muted-foreground">
    {#if unread}
      Reading what keeps this Mac awake.
    {:else}
      {running ? 'Awake until' : 'Stay awake until'} <SentenceValue text={end} label="Choose how long" {open} onclick={() => (open = !open)} />
    {/if}
  </p>

  {#if open}
    <div class="enter-reveal mx-auto max-w-[30rem] pt-4">
      <div class="flex flex-wrap justify-center gap-1" role="group" aria-label="Common lengths">
        {#each TIMER_LENGTHS as length (length.label)}
          <Button variant="ghost" size="sm" disabled={unread} onclick={() => set(length.seconds)}>{length.label}</Button>
        {/each}
      </div>
      <div class="flex flex-wrap items-center justify-center gap-x-7 gap-y-2 pt-3 text-meta text-muted-foreground">
        <span class="flex items-center gap-2">
          <label for="awake-until">End at</label>
          <input
            id="awake-until"
            type="time"
            value={typed ?? (seconds === null ? '' : clockValue(now + seconds * 1000))}
            oninput={(event) => { typed = event.currentTarget.value; }}
            onkeydown={(event) => {
              if (event.key === 'Enter') takeTyped();
              else if (event.key === 'Escape') typed = null;
            }}
          />
          {#if typed}<Button variant="secondary" size="sm" onclick={takeTyped}>Set</Button>{/if}
        </span>
        <span class="flex items-center gap-2">
          Display stays on
          <Switch checked={behavior === 'keep_display_awake'} disabled={unread || busy} ariaLabel="Keep the display on too" onchange={keepDisplay} />
        </span>
      </div>
    </div>
  {/if}

  <div class="pt-5">
    <Button size="lg" class="min-w-28 rounded-full px-7" disabled={unread || awakeStore.isLoading} aria-busy={busy} onclick={startOrStop}>
      <LoadingActionContent {busy} busyLabel="">{running ? 'Stop' : 'Start'}</LoadingActionContent>
    </Button>
  </div>
  {#if !running && awakeStore.state.is_active}
    <p class="pt-3 text-meta text-muted-foreground">{awakeSessionLabel(awakeStore.state)} keeps it awake now.</p>
  {/if}
</section>

<style>
  .number {
    min-width: 15rem;
    font-size: 4.75rem;
    line-height: 5.5rem;
    font-weight: 300;
    letter-spacing: -0.045em;
    font-variant-numeric: tabular-nums;
    border-radius: 18px;
    color: hsl(var(--muted-foreground));
    transition: color var(--duration-normal);
  }
  .number.running, .number:hover:not(:disabled) { color: hsl(var(--foreground)); }
  .step {
    display: grid;
    place-items: center;
    width: 2.75rem;
    height: 2.75rem;
    border-radius: 50%;
    background: hsl(var(--foreground) / 0.06);
    transition: background-color var(--duration-fast), scale var(--duration-fast) var(--ease-out-cubic);
  }
  .step:hover:not(:disabled) { background: hsl(var(--foreground) / 0.1); }
  .step:active:not(:disabled) { scale: 0.94; }
  .step:disabled { opacity: 0.4; }
  .step:focus-visible, .number:focus-visible { outline: none; box-shadow: 0 0 0 2px hsl(var(--ring)); }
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
  @container (max-width: 30rem) { .number { min-width: 11rem; font-size: 4rem; } }
</style>
