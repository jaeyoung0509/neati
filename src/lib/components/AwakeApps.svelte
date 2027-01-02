<script lang="ts">
  import { Plus } from '@lucide/svelte';
  import type { AwakeRule, PowerCondition, SelectedApplication } from '../models/types';
  import { awakeStore } from '../stores/awake.svelte';
  import { lidWorkStore } from '../stores/lidWork.svelte';
  import { settingsStore } from '../stores/settings.svelte';
  import { POWER_CHOICES, awakeAppChoices, awakeAppsNote, awakeRuleWord, batteryChoices, byRuleName, chosenPower, chosenPowerWords, shortList } from '../utils/awake';
  import { describeError } from '../utils/errors';
  import { OpenRow, intoView } from '../utils/openRow.svelte';
  import { tauriListOpenApplications, tauriPickKeepAwakeApplication } from '../utils/tauri';
  import AwakeAppList from './AwakeAppList.svelte';
  import ChoiceRow from './ChoiceRow.svelte';
  import InlineNotice from './InlineNotice.svelte';
  import LoadingIndicator from './LoadingIndicator.svelte';
  import SentenceValue from './SentenceValue.svelte';
  import SettingSentence from './SettingSentence.svelte';
  import StatusMark from './StatusMark.svelte';

  /**
   * The apps this Mac stays awake for (#640), as one sentence. Its first word
   * offers what is open right now, so an app is one press; the full list with
   * everything about each app is behind "More options".
   */
  const row = new OpenRow<'apps' | 'power' | 'list'>();

  let rules = $derived(settingsStore.settings.awake_rules);
  let chosen = $derived(byRuleName(rules.filter((rule) => rule.enabled)));
  let words = $derived([...new Set(chosen.map(awakeRuleWord))]);
  let power = $derived(chosenPower(rules));
  let locked = $derived(!settingsStore.hasLoaded);
  /** What the apps do right now, also as soon as one is picked. In the list each has a line of its own. */
  let note = $derived(row.name === 'list' ? '' : awakeAppsNote(chosen, awakeStore.state));
  let holds = $derived(awakeStore.state.is_active && !awakeStore.timerRuns);
  /** An open app holds a Mac that is closed no more than a timer does. */
  let closes = $derived(lidWorkStore.state?.has_lid === true && !lidWorkStore.limits.enabled);
  /** The apps that are open, read each time the choices open; `null` until then. */
  let openApps = $state.raw<readonly SelectedApplication[] | null>(null);
  let unreadable = $state(false);
  /** What was switched off while the choices are open, as it was: it keeps its place, and a slip is one press to undo. */
  let before = $state.raw<readonly AwakeRule[]>([]);
  let choices = $derived(awakeAppChoices(rules, openApps ?? [], before.map(({ id }) => id)));
  let help = $derived.by(() => {
    if (unreadable) return 'The apps that are open could not be read.';
    return openApps?.length ? 'Open now, or added before. Pick as many as you like.' : 'No other app is open right now.';
  });
  /** Asks which apps use the battery, until these choices close. */
  let some = $state(false);
  let battery = $derived(batteryChoices(chosen));
  let picking = $state(false);
  let problem = $state<string | null>(null);

  $effect(() => {
    if (row.name !== 'power') some = false;
  });

  $effect(() => {
    if (row.name !== 'apps') return;
    let wanted = true;
    unreadable = false;
    problem = null;
    before = [];
    tauriListOpenApplications().then(
      (apps) => { if (wanted) openApps = apps; },
      () => { if (wanted) { openApps = []; unreadable = true; } },
    );
    return () => { wanted = false; openApps = null; };
  });

  function choose(id: string) {
    const choice = choices.find((candidate) => candidate.id === id);
    if (!choice) return;
    const ids = choice.rules.map((rule) => rule.id);
    const on = choice.rules.filter((rule) => rule.enabled);
    const was = before.filter((rule) => ids.includes(rule.id));
    if (on.length > 0) {
      before = [...before.filter((rule) => !was.includes(rule)), ...on];
      void awakeStore.switchOff(on.map((rule) => rule.id));
    } else if (was.length > 0) void awakeStore.putBack(was);
    else if (choice.app) void awakeStore.addApplication(choice.app);
    else void awakeStore.switchOn(ids.slice(0, 1));
  }

  function choosePower(id: PowerCondition | 'some') {
    some = id === 'some';
    if (id !== 'some') void awakeStore.setPower(id);
  }

  function chooseBattery(id: string) {
    const choice = battery.find((candidate) => candidate.id === id);
    if (choice) void awakeStore.setPower(choice.on ? 'ac_power_only' : 'always', choice.rules.map((rule) => rule.id));
  }

  async function pick() {
    if (picking) return;
    picking = true;
    problem = null;
    try {
      const app = await tauriPickKeepAwakeApplication();
      if (app) await awakeStore.addApplication(app);
    } catch (error) {
      problem = describeError(error) || 'The app could not be added.';
    } finally {
      picking = false;
    }
  }
</script>

{#snippet panel()}
  {#if row.name === 'apps'}
    {#if openApps}
      <ChoiceRow {row} several label="Apps that keep this Mac awake" {choices} chosen={choices.filter((choice) => choice.rules.some((rule) => rule.enabled)).map((choice) => choice.id)} disabled={locked} {help} onchoose={choose}>
        <button type="button" class="another" disabled={locked} aria-busy={picking} onclick={() => void pick()}><Plus size={14} strokeWidth={1.6} aria-hidden="true" />Another app…</button>
        {#snippet further()}<button type="button" class="link" onclick={(event) => row.show('list', event)}>More options</button>{/snippet}
      </ChoiceRow>
      {#if problem}<InlineNotice class="mt-3" variant="destructive" message={problem} />{/if}
    {:else}
      <p class="enter-late flex h-8 items-center" role="status"><LoadingIndicator size="sm" /><span class="sr-only">Looking at the apps that are open</span></p>
    {/if}
  {:else if row.name === 'power'}
    {@const asks = battery.length > 1 && (some || power === 'mixed')}
    <ChoiceRow {row} label="When they count" choices={battery.length > 1 ? [...POWER_CHOICES, { id: 'some' as const, name: 'Only some on battery' }] : POWER_CHOICES} chosen={asks ? ['some'] : power && power !== 'mixed' ? [power] : []} stays={some} disabled={locked} onchoose={choosePower} />
    {#if asks}
      <div class="enter-reveal pt-2" {@attach intoView}>
        <ChoiceRow several label="Apps that count on battery too" choices={battery} chosen={battery.filter(({ on }) => on).map(({ id }) => id)} disabled={locked} help="Pick the ones that count on battery too." onchoose={chooseBattery} />
      </div>
    {/if}
  {:else if row.name === 'list'}
    <AwakeAppList {row} />
  {/if}
{/snippet}

{#snippet line()}
  {#if holds}<p><span class="text-body text-foreground"><StatusMark tone="success" />{note}</span>{closes ? ' With the lid closed, this Mac sleeps as usual.' : ''}</p>{:else}{note}{/if}
{/snippet}

<SettingSentence heading="Apps that keep it awake" off={chosen.length === 0} choices={row.name ? panel : undefined} line={note ? line : undefined}>
  Stay awake while <SentenceValue {row} name="apps" text={shortList(words) || 'an app you pick'} label="Choose apps" /> {words.length > 3 ? 'are' : 'is'} open{#if power}, {power === 'mixed' ? 'but ' : ''}<SentenceValue {row} name="power" text={chosenPowerWords(rules)} label="Choose when they count" then="." />{:else}.{/if}
</SettingSentence>

<style>
  .another { display: inline-flex; align-items: center; gap: 0.4rem; height: 2rem; padding: 0 0.7rem; border-radius: 999px; transition: background-color var(--duration-fast); }
  .another:hover:not(:disabled) { background: hsl(var(--switch) / 0.07); }
  .another:focus-visible { outline: none; box-shadow: 0 0 0 2px hsl(var(--ring)); }
  .another:disabled, .another[aria-busy='true'] { opacity: 0.6; }
</style>
