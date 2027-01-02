<script lang="ts">
  import { untrack } from 'svelte';
  import type { LidWorkSettings } from '../models/types';
  import { awakeStore } from '../stores/awake.svelte';
  import { lidWorkStore } from '../stores/lidWork.svelte';
  import { settingsStore } from '../stores/settings.svelte';
  import { shortList } from '../utils/awake';
  import { ANY_AI_APP, batteryHelp, heatHelp, internetHelp, lidTripCutShort, lidWorkerWords, lidWorkers, lidWorkersHelp, limitChoices, toggleLidWorker } from '../utils/lidWork';
  import { OpenRow } from '../utils/openRow.svelte';
  import ChoiceRow from './ChoiceRow.svelte';
  import InlineNotice from './InlineNotice.svelte';
  import SentenceValue from './SentenceValue.svelte';
  import SettingSentence from './SettingSentence.svelte';
  import StatusMark from './StatusMark.svelte';
  import Switch from './Switch.svelte';

  /**
   * Working with the lid closed (#640) as one sentence: whose work counts and
   * where it stops. While a word is open, the line under its choices tells the
   * reading the limit is compared with. Setting a word switches nothing on, and
   * a timer does not hold a closed Mac while this is off, so the line under the
   * sentence says that it is. The apps say it in a line of their own.
   */
  const row = new OpenRow<'apps' | 'battery' | 'heat' | 'internet'>();
  let reading = $derived(lidWorkStore.state);
  let limits = $derived(lidWorkStore.limits);
  let locked = $derived(!settingsStore.hasLoaded);
  let who = $derived(shortList(lidWorkerWords(limits.apps)));
  let cutShort = $derived(reading?.last_trip ? lidTripCutShort(reading.last_trip) : null);
  let answer = $derived(lidWorkStore.answer);
  /** Something was chosen while the switch is off. */
  let chosen = $state(false);
  /** Chosen when the choices opened: one of them that is not on this Mac can be taken back. */
  let before = $state.raw<readonly string[]>([]);

  $effect(() => {
    if (row.name === 'apps') before = untrack(() => limits.apps);
  });

  function choose(next: LidWorkSettings) {
    chosen = !limits.enabled;
    void lidWorkStore.save(next);
  }

  function switchTo(enabled: boolean) {
    chosen = false;
    void lidWorkStore.save({ enabled });
  }
</script>

{#snippet control()}
  <Switch checked={limits.enabled} disabled={locked} ariaLabel="Keep working with the lid closed" onchange={switchTo} />
{/snippet}

{#snippet choices()}
  {#if reading && row.name === 'apps'}
    <ChoiceRow {row} several label="Who keeps it running with the lid closed" choices={lidWorkers(reading.ai_apps, [...limits.apps, ...before])} chosen={limits.apps.length > 0 ? limits.apps : [ANY_AI_APP]} disabled={locked} help={lidWorkersHelp(awakeStore.state, limits.apps)} onchoose={(id) => choose({ apps: toggleLidWorker(limits.apps, id) })} />
  {:else if reading && row.name === 'battery'}
    <ChoiceRow {row} label="Sleep when the battery is at" choices={limitChoices([10, 20, 30, 40, 50], limits.min_battery_percent, '%')} chosen={[limits.min_battery_percent]} disabled={locked} help={batteryHelp(reading)} onchoose={(min_battery_percent) => choose({ min_battery_percent })} />
  {:else if reading && row.name === 'heat'}
    <ChoiceRow {row} label="Sleep when the chip reaches" choices={limitChoices([75, 80, 85, 90, 95], limits.max_chip_celsius, ' °C')} chosen={[limits.max_chip_celsius]} disabled={locked} help={heatHelp(reading)} onchoose={(max_chip_celsius) => choose({ max_chip_celsius })} />
  {:else if reading && row.name === 'internet'}
    <ChoiceRow {row} label="Without internet" choices={[{ id: 'sleep', name: 'Sleep after 5 minutes without it' }, { id: 'go-on', name: 'Keep running without it' }]} chosen={[limits.needs_internet ? 'sleep' : 'go-on']} disabled={locked} help={internetHelp(reading)} onchoose={(id) => choose({ needs_internet: id === 'sleep' })} />
  {/if}
{/snippet}

{#snippet now()}
  {#if !limits.enabled}
    <p role="status">{#if chosen || row.name}<span class="text-body text-foreground">This is off. Turn on the switch to use it.</span>{:else}This is off, so closing the lid puts this Mac to sleep as usual.{/if}</p>
  {:else if reading}
    {#if answer}<p role="status"><span class="text-body text-foreground">{#if answer.good}<StatusMark tone="success" />{/if}{answer.text}</span> Keep this Mac out of a closed bag: it gets hot there.</p>{/if}
    {#if cutShort}<p>{cutShort}</p>{/if}
  {/if}
{/snippet}

{#if reading?.has_lid}
  <div>
    <SettingSentence heading="With the lid closed" off={!limits.enabled} {control} choices={row.name ? choices : undefined} line={limits.enabled || row.name || chosen || awakeStore.timerRuns ? now : undefined}>
      With the lid closed, keep this Mac running while <SentenceValue {row} name="apps" text={who || 'any AI app'} label="Choose whose work counts" /> {limits.apps.length > 3 ? 'work' : 'works'}, until the battery is at <SentenceValue {row} name="battery" text={`${limits.min_battery_percent}%`} label="Change the battery limit" then={limits.needs_internet ? ',' : ''} /> {limits.needs_internet ? '' : 'or '}the chip reaches <SentenceValue {row} name="heat" text={`${limits.max_chip_celsius} °C`} label="Change the heat limit" then={limits.needs_internet ? '' : ','} /> {limits.needs_internet ? 'or ' : ''}<SentenceValue {row} name="internet" text={limits.needs_internet ? 'there is no internet' : 'even without internet'} label="Choose what happens without internet" then="." />
    </SettingSentence>
    {#if limits.enabled && reading.error}<InlineNotice class="mt-3" variant="destructive" title="macOS would put this Mac to sleep" message={reading.error} />{/if}
    {#if lidWorkStore.error}<InlineNotice class="mt-3" variant="warning" message={lidWorkStore.error} />{/if}
  </div>
{/if}
