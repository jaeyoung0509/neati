<script lang="ts">
  import { lidWorkStore } from '../stores/lidWork.svelte';
  import { settingsStore } from '../stores/settings.svelte';
  import { lidTripSummary, lidWorkAnswer, lidWorkSource } from '../utils/lidWork';
  import InlineNotice from './InlineNotice.svelte';
  import LimitGauge from './LimitGauge.svelte';
  import StatusMark from './StatusMark.svelte';
  import Switch from './Switch.svelte';
  import ToolLogo from './ToolLogo.svelte';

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
          For when you are on the move. Claude, ChatGPT and coding agents go on until their work is done or a limit is reached.
        </p>
      </div>
      <Switch checked={limits.enabled} disabled={locked} ariaLabel="Keep working with the lid closed" onchange={(enabled) => void lidWorkStore.save({ enabled })} />
    </div>

    {#if limits.enabled}
      <div class="border-y border-border">
        <p class="row text-body" role="status">
          <span>{#if reading.ready}<StatusMark tone="success" />{/if}{lidWorkAnswer(reading)}</span>
        </p>

        <div class="row">
          <span class="name">Work</span>
          <span class="flex min-w-0 flex-1 items-center gap-2 text-muted-foreground">
            {#if reading.source?.kind === 'app'}<ToolLogo names={[reading.source.name]} size={18} />{/if}
            {lidWorkSource(reading.source)}
          </span>
        </div>

        <div class="row">
          <span class="name">Battery</span>
          <div class="min-w-0 flex-1">
            <LimitGauge label="Sleep when the battery reaches" value={percent} limit={limits.min_battery_percent} scale={[0, 100]} range={[10, 90]} unit="%" reached={reading.stop === 'low_battery'} disabled={locked} onchange={(min_battery_percent) => void lidWorkStore.save({ min_battery_percent })} />
          </div>
          <span class="says">{percent === null ? 'Unknown' : reading.plugged_in ? `${Math.round(percent)}%, plugged in` : `${Math.round(percent)}% now`}<br />sleeps at {limits.min_battery_percent}%</span>
        </div>

        <div class="row">
          <span class="name">Heat</span>
          <div class="min-w-0 flex-1">
            <LimitGauge label="Sleep when the chip reaches" value={celsius} limit={limits.max_chip_celsius} scale={[20, 100]} range={[60, 100]} unit=" °C" reached={reading.stop === 'too_hot'} disabled={locked} onchange={(max_chip_celsius) => void lidWorkStore.save({ max_chip_celsius })} />
          </div>
          <span class="says">{celsius === null ? 'No reading' : `${Math.round(celsius)} °C now`}<br />sleeps at {limits.max_chip_celsius} °C</span>
        </div>

        <div class="row">
          <span class="name">Internet</span>
          <span class="min-w-0 flex-1 text-muted-foreground">
            {reading.online === null ? 'Unknown' : reading.online ? 'Connected' : 'Not connected'}{limits.needs_internet ? ' · sleeps after 5 minutes without it' : ' · works on without it'}
          </span>
          <Switch checked={limits.needs_internet} disabled={locked} ariaLabel="Only with internet" onchange={(needs_internet) => void lidWorkStore.save({ needs_internet })} />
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
  .row { display: flex; align-items: center; gap: 1rem; min-height: 3.25rem; }
  .row + .row { border-top: 1px solid hsl(var(--border)); }
  .name { width: 4.5rem; flex: none; }
  .says { width: 6.75rem; flex: none; text-align: right; font-size: var(--text-meta); line-height: 1.125rem; font-variant-numeric: tabular-nums; color: hsl(var(--muted-foreground)); }
</style>
