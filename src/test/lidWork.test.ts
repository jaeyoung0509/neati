import { render } from 'svelte/server';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import LidWork from '../lib/components/LidWork.svelte';
import LimitGauge from '../lib/components/LimitGauge.svelte';
import type { LidTrip, LidWorkState } from '../lib/models/types';
import { lidWorkStore } from '../lib/stores/lidWork.svelte';
import { settingsStore } from '../lib/stores/settings.svelte';
import { lidTripSummary, lidWorkAnswer, lidWorkSource } from '../lib/utils/lidWork';

const reading: LidWorkState = {
  has_lid: true,
  ready: true,
  source: { kind: 'app', name: 'ChatGPT' },
  stop: null,
  plugged_in: false,
  battery_percent: 64,
  online: true,
  heat: 'normal',
  chip_celsius: 51,
  last_trip: null,
  error: null,
};
const trip: LidTrip = { closed_at: 1000, ended_at: 1000 + 47 * 60, battery_at_start: 91, battery_at_end: 84, stop: null, slept_anyway: false };

describe('Working with the lid closed (#640)', () => {
  beforeEach(() => {
    lidWorkStore.state = reading;
    lidWorkStore.error = null;
    settingsStore.hasLoaded = true;
    settingsStore.settings = { ...settingsStore.settings, lid_work: { enabled: true, min_battery_percent: 30, max_chip_celsius: 85, needs_internet: true } };
  });

  it('shows each limit beside what it is compared with', () => {
    const { body } = render(LidWork);
    expect(body).toContain('Ready. The work goes on when you close the lid.');
    expect(body).toContain('ChatGPT is working');
    for (const words of ['64% now', 'sleeps at 30%', '51 °C now', 'sleeps at 85 °C', 'Connected']) expect(body).toContain(words);
  });

  it('is one switch while off, and nothing on a Mac without a lid', () => {
    settingsStore.settings = { ...settingsStore.settings, lid_work: { enabled: false } };
    const off = render(LidWork).body;
    expect(off).toContain('Keep working with the lid closed');
    expect(off).not.toContain('sleeps at');
    lidWorkStore.state = { ...reading, has_lid: false };
    expect(render(LidWork).body).not.toContain('lid');
  });

  it('names an unread value instead of showing a number', () => {
    lidWorkStore.state = { ...reading, ready: false, stop: 'heat_unknown', chip_celsius: null, battery_percent: null };
    const { body } = render(LidWork);
    expect(body).toContain('No reading');
    expect(body).toContain('Unknown');
    expect(body).toContain('its temperature cannot be read');
  });

  it('asks the machine again after a limit is saved, and not after a failed save', async () => {
    const refresh = vi.spyOn(lidWorkStore, 'refresh').mockResolvedValue();
    const save = vi.spyOn(settingsStore, 'save').mockResolvedValue(true);
    await lidWorkStore.save({ max_chip_celsius: 75 });
    expect(save).toHaveBeenCalledWith({ lid_work: { enabled: true, min_battery_percent: 30, max_chip_celsius: 75, needs_internet: true } });
    expect(refresh).toHaveBeenCalledTimes(1);
    save.mockResolvedValue(false);
    await lidWorkStore.save({ max_chip_celsius: 70 });
    expect(refresh).toHaveBeenCalledTimes(1);
    vi.restoreAllMocks();
  });

  it('says what closing the lid does and how the last time ended', () => {
    expect(lidWorkAnswer({ ...reading, ready: false, stop: 'offline' })).toBe('Closed, it sleeps: there is no internet.');
    expect(lidWorkAnswer({ ...reading, ready: false })).toBe('Closed, it sleeps as usual.');
    expect(lidWorkSource({ kind: 'agent' })).toBe('A coding agent is working');
    expect(lidTripSummary({ ...trip, ended_at: null })).toBeNull();
    expect(lidTripSummary(trip)).toBe('Last time it worked for 47 min and used 7% of the battery.');
    expect(lidTripSummary({ ...trip, stop: 'low_battery', ended_at: 1000 + 7200 })).toBe(
      'Last time it worked for 2 h and used 7% of the battery. Then the battery reached your limit and it went to sleep.',
    );
    expect(lidTripSummary({ ...trip, battery_at_end: null, slept_anyway: true, ended_at: 1010 })).toBe(
      'Last time it worked for less than a minute. Then macOS put it to sleep, although no limit was reached.',
    );
  });

  it('keeps the handle inside what the limit allows, on the scale of the reading', () => {
    const { body } = render(LimitGauge, { props: { label: 'Sleep at', value: 60, limit: 85, scale: [20, 100], range: [60, 100], unit: ' °C', onchange: () => {} } });
    expect(body).toContain('--filled:50%');
    expect(body).toContain('aria-valuetext="85 °C"');
  });
});
