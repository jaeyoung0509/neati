<script lang="ts">
  import { Minus, Plus } from '@lucide/svelte';
  import { awakeStore } from '../stores/awake.svelte';
  import { settingsStore } from '../stores/settings.svelte';
  import { SCREEN_CHOICES } from '../utils/awake';
  import { TIMER_LENGTHS, clockLabel, clockValue, secondsUntilClock, stepTimer, timerLength, timerNumber } from '../utils/awakeTimer';
  import { awaitingFirstAnswer } from '../utils/loadPhase';
  import { OpenRow } from '../utils/openRow.svelte';
  import Button from './Button.svelte';
  import ChoiceRow from './ChoiceRow.svelte';
  import CrewMember from './CrewMember.svelte';
  import LoadingActionContent from './LoadingActionContent.svelte';
  import SentenceValue from './SentenceValue.svelte';

  /**
   * The timer: one number, − and + beside it, and one button. The number is how
   * long it will run, or the time left once it does, and everything that changes
   * it works the same in both. It starts with what the last timer had. Nothing
   * starts before the current state has been read (#491).
   */
  let { now, working }: { now: number; working: boolean } = $props();

  const row = new OpenRow<'length' | 'screen'>();
  const id = $props.id();

  /** What the next timer runs for, once it was changed here: a length, or up to a clock time. */
  let next = $state.raw<{ minutes: number | null } | { until: string } | null>(null);
  /** A clock time typed for the running timer, which is not disturbed by every key. */
  let typed = $state<string | null>(null);
  /** The length after − or +, for assistive technology. */
  let announced = $state('');

  let unread = $derived(awaitingFirstAnswer(awakeStore.loadPhase));
  let running = $derived(awakeStore.timerRuns);
  let asked = $derived(running ? awakeStore.asked : null);
  let length = $derived(next ?? { minutes: awakeStore.nextTimer.minutes });
  let behavior = $derived((running ? (asked ?? awakeStore.state).behavior : null) ?? awakeStore.nextTimer.behavior);
  /** How long it still runs, and when that ends; `null` has no end. */
  let time = $derived.by((): { seconds: number; endsAt: number } | null => {
    const expiresAt = awakeStore.state.manual_expires_at ?? null;
    if (running && !asked) return expiresAt === null ? null : { seconds: Math.max(0, Math.floor(expiresAt - now / 1000)), endsAt: expiresAt * 1000 };
    const seconds = asked ? asked.seconds : 'until' in length ? secondsUntilClock(length.until, now) : length.minutes === null ? null : length.minutes * 60;
    return seconds === null ? null : { seconds, endsAt: now + seconds * 1000 };
  });
  /** A length is said with its end, so that nobody reads "1:00" as a minute. */
  let said = $derived.by((): { before?: string; word: string; after?: string } => {
    if (!time) return { word: 'until you stop it' };
    const end = clockLabel(time.endsAt, now);
    return running || 'until' in length ? { before: 'until ', word: end } : { before: 'for ', word: timerLength(length.minutes), after: `until ${end}.` };
  });
  /** The number in words: "1:00" alone can be a minute or a clock. */
  let inFull = $derived(timerLength(time && Math.ceil(time.seconds / 60)));
  let shorter = $derived(stepTimer(time?.seconds ?? null, -1));
  let longer = $derived(stepTimer(time?.seconds ?? null, 1));
  /** It starts or stops. A change to the running timer shows by itself. */
  let busy = $derived(awakeStore.pending?.kind === 'stop-manual' || (!running && awakeStore.pending !== null));

  $effect(() => {
    if (row.name !== 'length' || !running) typed = null;
  });

  function set(minutes: number | null) {
    if (running) void awakeStore.changeTimer({ seconds: minutes === null ? null : minutes * 60 });
    else next = { minutes };
  }

  function take(minutes: number) {
    set(minutes);
    announced = timerLength(minutes);
  }

  function endAt(clock: string) {
    if (running) typed = clock;
    // An empty field is one that is still being typed.
    else if (clock) next = { until: clock };
  }

  /** The clock time is the one that was meant. */
  function takeTyped() {
    if (running) {
      const seconds = typed ? secondsUntilClock(typed, Date.now()) : null;
      if (seconds === null) return;
      void awakeStore.changeTimer({ seconds });
    }
    row.close();
  }

  async function start() {
    row.close();
    const started = 'until' in length
      ? await awakeStore.setManual(secondsUntilClock(length.until, Date.now()), behavior)
      : await awakeStore.startTimer(length.minutes);
    // What comes after this one is what this one had.
    if (started) next = null;
  }

  function startOrStop() {
    if (!busy) void (running ? awakeStore.disableManual() : start());
  }
</script>

<!-- A disabled button loses the focus, so the buttons pressed here stay what they are and do nothing. -->
{#snippet step(minutes: number | null, label: string, Icon: typeof Minus)}
  <button type="button" class="step" aria-label={label} title={minutes === null ? label : timerLength(minutes)} disabled={unread} aria-disabled={minutes === null} onclick={() => { if (minutes !== null) take(minutes); }}><Icon size={18} strokeWidth={1.5} aria-hidden="true" /></button>
{/snippet}

<section aria-label="Timer" class="text-center">
  <div class="flex justify-center"><CrewMember who="hoot" size={116} active motion={working ? 'work' : 'idle'} /></div>

  <div class="flex items-center justify-center gap-3 pt-2">
    {@render step(shorter, 'Shorter', Minus)}
    <button type="button" class="number" class:running aria-label={`${inFull}. Choose how long`} aria-expanded={row.name === 'length'} title={inFull} disabled={unread} onclick={(event) => row.press('length', event)}>{timerNumber(time?.seconds ?? null)}</button>
    {@render step(longer, 'Longer', Plus)}
  </div>
  <p class="sr-only" role="status">{announced}</p>

  <p class="text-muted-foreground">
    {#if unread}
      Reading what keeps this Mac awake.
    {:else}
      {running ? 'Awake' : 'Stay awake'} {said.before}<SentenceValue {row} name="length" text={said.word} label="Choose how long" then={said.after ? ',' : '.'} /> {said.after} The screen <SentenceValue {row} name="screen" text={behavior === 'keep_display_awake' ? 'stays on' : 'turns off as usual'} label="Choose whether the screen stays on" then="." />
    {/if}
  </p>

  {#if row.name === 'length'}
    <div class="pt-3">
      <ChoiceRow {row} centered label="How long" choices={TIMER_LENGTHS} chosen={running ? (time ? [] : [null]) : 'minutes' in length ? [length.minutes] : []} stays={!running} disabled={unread} onchoose={set}>
        <span class="end" class:chosen={!running && 'until' in length}>
          <label for={`${id}-end`}>End at</label>
          <input
            id={`${id}-end`}
            type="time"
            value={typed ?? (time ? clockValue(time.endsAt) : '')}
            oninput={(event) => endAt(event.currentTarget.value)}
            onkeydown={(event) => { if (event.key === 'Enter') takeTyped(); }}
          />
        </span>
        {#if typed}<Button variant="secondary" size="sm" onclick={takeTyped}>Set</Button>{/if}
      </ChoiceRow>
    </div>
  {:else if row.name === 'screen'}
    <div class="pt-3">
      <ChoiceRow {row} centered label="The screen" choices={SCREEN_CHOICES} chosen={[behavior]} disabled={unread || !settingsStore.hasLoaded} onchoose={(next) => void awakeStore.setTimerBehavior(next)} />
    </div>
  {/if}

  <div class="pt-5">
    <Button size="lg" class="min-w-28 rounded-full px-7" disabled={unread} aria-busy={busy} onclick={startOrStop}>
      <LoadingActionContent {busy} busyLabel="">{running ? 'Stop' : 'Start'}</LoadingActionContent>
    </Button>
  </div>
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
  .step:hover:not(:disabled, [aria-disabled='true']) { background: hsl(var(--foreground) / 0.1); }
  .step:active:not(:disabled, [aria-disabled='true']) { scale: 0.94; }
  .step:disabled, .step[aria-disabled='true'] { opacity: 0.4; cursor: default; }
  .step:focus-visible, .number:focus-visible { outline: none; box-shadow: 0 0 0 2px hsl(var(--ring)); }
  /* A clock time is one more choice in the row, and typed right in its place. */
  .end { display: inline-flex; align-items: center; gap: 0.35rem; height: 2rem; padding: 0 0.7rem; border-radius: 999px; transition: background-color var(--duration-fast); }
  .end.chosen { background: hsl(var(--switch) / 0.14); }
  .end:focus-within { box-shadow: 0 0 0 2px hsl(var(--ring)); }
  input[type='time'] { border: 0; background: none; color: inherit; font: inherit; font-variant-numeric: tabular-nums; }
  input[type='time']:focus-visible { outline: none; }
  input[type='time']::-webkit-calendar-picker-indicator { display: none; }
  :global(.dark) input[type='time'] { color-scheme: dark; }
  @container (max-width: 30rem) { .number { min-width: 11rem; font-size: 4rem; } }
</style>
