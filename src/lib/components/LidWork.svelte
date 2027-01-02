<script lang="ts">
  import { lidWorkStore } from '../stores/lidWork.svelte';
  import { settingsStore } from '../stores/settings.svelte';
  import { lidTripSummary, lidWorkAnswer } from '../utils/lidWork';
  import InlineNotice from './InlineNotice.svelte';
  import LimitGauge from './LimitGauge.svelte';
  import StatusMark from './StatusMark.svelte';
  import Switch from './Switch.svelte';

  /**
   * Working with the lid closed (#640): one switch, then each limit beside the
   * reading it is compared with, so it is plain what closing the lid does.
   */
  let reading = $derived(lidWorkStore.state);
  let limits = $derived(lidWorkStore.limits);
  let trip = $derived(reading?.last_trip ? lidTripSummary(reading.last_trip) : null);
  let percent = $derived(reading?.battery_percent ?? null);
  let celsius = $derived(reading?.chip_celsius ?? null);
  let locked = $derived(!settingsStore.hasLoaded);
</script>

{#if reading?.has_lid}
  <section aria-labelledby="lid-heading">
    <div class="flex items-start justify-between gap-5 pb-3">
      <div class="min-w-0">
        <h2 id="lid-heading" class="text-body">Keep working with the lid closed</h2>
        <p class="text-meta text-pretty text-muted-foreground">
          For when you are on the move. Claude, ChatGPT and coding agents finish their work, then this Mac sleeps.
        </p>
      </div>
      <Switch checked={limits.enabled} disabled={locked} ariaLabel="Keep working with the lid closed" onchange={(enabled) => void lidWorkStore.save({ enabled })} />
    </div>

    {#if limits.enabled}
      <div class="border-y border-border">
        <p class="row" role="status">
          <span class="text-pretty">{#if reading.ready}<StatusMark tone="success" />{/if}{lidWorkAnswer(reading)}</span>
        </p>

        <div class="limits">
          <div class="min-w-0">
            <LimitGauge name="Battery" now={percent === null ? 'Unknown' : `${Math.round(percent)}% now`} label="Sleep when the battery reaches" value={percent} limit={limits.min_battery_percent} sleeps="below" scale={[0, 100]} range={[10, 90]} unit="%" reached={reading.stop === 'low_battery'} disabled={locked} onchange={(min_battery_percent) => lidWorkStore.save({ min_battery_percent })} />
          </div>
          <div class="min-w-0">
            <LimitGauge name="Heat" now={celsius === null ? 'No reading' : `${Math.round(celsius)} °C now`} label="Sleep when the chip reaches" value={celsius} limit={limits.max_chip_celsius} sleeps="above" scale={[20, 100]} range={[60, 100]} unit=" °C" reached={reading.stop === 'too_hot'} disabled={locked} onchange={(max_chip_celsius) => lidWorkStore.save({ max_chip_celsius })} />
          </div>
        </div>

        <div class="row">
          <span class="min-w-0 flex-1">
            <span class="block">Sleep without internet</span>
            <span class="block text-meta text-muted-foreground">{reading.online === null ? 'Connection unknown' : reading.online ? 'Connected now' : 'Not connected now'}{limits.needs_internet ? ' · sleeps after 5 minutes offline' : ' · works on offline'}</span>
          </span>
          <Switch checked={limits.needs_internet} disabled={locked} ariaLabel="Sleep without internet" onchange={(needs_internet) => void lidWorkStore.save({ needs_internet })} />
        </div>
      </div>

      {#if reading.error}<InlineNotice class="mt-3" variant="destructive" title="macOS would put this Mac to sleep" message={reading.error} />{/if}
      <div class="space-y-1 pt-3 text-meta text-pretty text-muted-foreground">
        {#if trip}<p>{trip}</p>{/if}
        <p>A closed Mac gets warm in a tight bag, so leave it some air. Once asleep, it waits for you to open it.</p>
      </div>
    {/if}
    {#if lidWorkStore.error}<InlineNotice class="mt-3" variant="warning" message={lidWorkStore.error} />{/if}
  </section>
{/if}

<style>
  .row { display: flex; align-items: center; gap: 1rem; min-height: 3.25rem; padding: 0.5rem 0; }
  .row + .limits, .limits + .row { border-top: 1px solid hsl(var(--border)); }
  .limits { display: grid; gap: 1rem 2.5rem; padding: 0.875rem 0 0.625rem; }
  @container (min-width: 34rem) { .limits { grid-template-columns: 1fr 1fr; } }
</style>
