<script lang="ts">
  import { lidWorkStore } from '../stores/lidWork.svelte';
  import { settingsStore } from '../stores/settings.svelte';
  import { shortList } from '../utils/awake';
  import { LID_WORKERS, lidTripSummary, lidWorkAnswer, toggleLidWorker } from '../utils/lidWork';
  import InlineNotice from './InlineNotice.svelte';
  import LimitGauge from './LimitGauge.svelte';
  import SentenceValue from './SentenceValue.svelte';
  import SettingSentence from './SettingSentence.svelte';
  import StatusMark from './StatusMark.svelte';
  import Switch from './Switch.svelte';
  import ToolLogo from './ToolLogo.svelte';

  /**
   * Working with the lid closed (#640) as one sentence: whose work counts and
   * where it stops. Each limit opens beside the reading it is compared with.
   */
  let open = $state<'apps' | 'limits' | null>(null);
  let reading = $derived(lidWorkStore.state);
  let limits = $derived(lidWorkStore.limits);
  let trip = $derived(reading?.last_trip ? lidTripSummary(reading.last_trip) : null);
  let percent = $derived(reading?.battery_percent ?? null);
  let celsius = $derived(reading?.chip_celsius ?? null);
  let locked = $derived(!settingsStore.hasLoaded);
  let who = $derived(shortList(LID_WORKERS.filter(({ id }) => limits.apps.includes(id)).map(({ word }) => word)) || 'any AI app');

  function toggle(panel: 'apps' | 'limits') {
    open = open === panel ? null : panel;
  }
</script>

{#snippet control()}
  <Switch checked={limits.enabled} disabled={locked} ariaLabel="Keep working with the lid closed" onchange={(enabled) => void lidWorkStore.save({ enabled })} />
{/snippet}

{#snippet now()}
  {#if reading}
    <p role="status">{#if reading.ready}<StatusMark tone="success" />{/if}{lidWorkAnswer(reading)} A bag makes it warm, so leave it some air.</p>
  {/if}
{/snippet}

{#snippet panel()}
  {#if open === 'apps'}
    <div class="flex flex-wrap gap-1.5" role="group" aria-label="Whose work goes on with the lid closed">
      <button type="button" class="worker" aria-pressed={limits.apps.length === 0} disabled={locked} onclick={() => void lidWorkStore.save({ apps: [] })}>Any AI app</button>
      {#each LID_WORKERS as worker (worker.id)}
        <button type="button" class="worker" aria-pressed={limits.apps.includes(worker.id)} disabled={locked} onclick={() => void lidWorkStore.save({ apps: toggleLidWorker(limits.apps, worker.id) })}>
          {#if worker.logo}<ToolLogo names={[worker.logo]} size={14} />{/if}{worker.name}
        </button>
      {/each}
    </div>
    <p class="pt-3 text-meta text-muted-foreground">A running timer counts too, and so do the apps you pick below.</p>
  {:else if reading}
    <div class="limits">
      <div class="min-w-0">
        <LimitGauge name="Battery" now={percent === null ? 'Unknown' : `${Math.round(percent)}% now`} label="Sleep when the battery reaches" value={percent} limit={limits.min_battery_percent} sleeps="below" scale={[0, 100]} range={[10, 90]} unit="%" reached={reading.stop === 'low_battery'} disabled={locked} onchange={(min_battery_percent) => lidWorkStore.save({ min_battery_percent })} />
      </div>
      <div class="min-w-0">
        <LimitGauge name="Heat" now={celsius === null ? 'No reading' : `${Math.round(celsius)} °C now`} label="Sleep when the chip reaches" value={celsius} limit={limits.max_chip_celsius} sleeps="above" scale={[20, 100]} range={[60, 100]} unit=" °C" reached={reading.stop === 'too_hot'} disabled={locked} onchange={(max_chip_celsius) => lidWorkStore.save({ max_chip_celsius })} />
      </div>
    </div>
    <div class="flex items-center justify-between gap-4 pt-4">
      <span>Sleep after 5 minutes without internet</span>
      <Switch checked={limits.needs_internet} disabled={locked} ariaLabel="Sleep without internet" onchange={(needs_internet) => void lidWorkStore.save({ needs_internet })} />
    </div>
    {#if trip}<p class="pt-3 text-meta text-pretty text-muted-foreground">{trip}</p>{/if}
  {/if}
{/snippet}

{#if reading?.has_lid}
  <div>
    <SettingSentence heading="With the lid closed" off={!limits.enabled} {control} line={limits.enabled ? now : undefined} panel={open ? panel : undefined}>
      With the lid closed, go on while <SentenceValue text={who} label="Choose whose work counts" open={open === 'apps'} onclick={() => toggle('apps')} /> works, until the battery is at <SentenceValue text={`${limits.min_battery_percent}%`} label="Change the battery limit" open={open === 'limits'} onclick={() => toggle('limits')} /> or the chip reaches <SentenceValue text={`${limits.max_chip_celsius} °C`} label="Change the heat limit" open={open === 'limits'} onclick={() => toggle('limits')} />.
    </SettingSentence>
    {#if limits.enabled && reading.error}<InlineNotice class="mt-3" variant="destructive" title="macOS would put this Mac to sleep" message={reading.error} />{/if}
    {#if lidWorkStore.error}<InlineNotice class="mt-3" variant="warning" message={lidWorkStore.error} />{/if}
  </div>
{/if}

<style>
  .limits { display: grid; gap: 1rem 2.5rem; }
  @container (min-width: 34rem) { .limits { grid-template-columns: 1fr 1fr; } }
  .worker { display: inline-flex; align-items: center; gap: 0.4rem; height: 2rem; padding: 0 0.8rem; border-radius: 999px; font-size: var(--text-meta); color: hsl(var(--muted-foreground)); background: hsl(var(--foreground) / 0.05); transition: background-color var(--duration-fast), color var(--duration-fast); }
  .worker:hover:not(:disabled) { color: hsl(var(--foreground)); }
  .worker[aria-pressed='true'] { color: hsl(var(--foreground)); background: hsl(var(--switch) / 0.16); box-shadow: inset 0 0 0 1px hsl(var(--switch) / 0.7); }
  .worker:focus-visible { outline: none; box-shadow: 0 0 0 2px hsl(var(--ring)); }
  .worker:disabled { opacity: 0.6; }
</style>
