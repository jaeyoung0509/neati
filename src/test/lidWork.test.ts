import { readFileSync } from 'node:fs';
import { render } from 'svelte/server';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import LidWork from '../lib/components/LidWork.svelte';
import type { LidTrip, LidWorkState } from '../lib/models/types';
import { lidWorkStore } from '../lib/stores/lidWork.svelte';
import { settingsStore } from '../lib/stores/settings.svelte';
import {
  ANY_AI_APP, batteryHelp, heatHelp, internetHelp, lidTripCutShort, lidTripSummary, lidWorkAnswer, lidWorkers, lidWorkersHelp, limitChoices, toggleLidWorker,
} from '../lib/utils/lidWork';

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
  ai_apps: ['Claude', 'ChatGPT'],
};
const trip: LidTrip = { closed_at: 1000, ended_at: 1000 + 47 * 60, battery_at_start: 91, battery_at_end: 84, stop: null, slept_anyway: false };

describe('Working with the lid closed (#640)', () => {
  beforeEach(() => {
    lidWorkStore.state = reading;
    lidWorkStore.error = null;
    settingsStore.hasLoaded = true;
    settingsStore.settings = { ...settingsStore.settings, lid_work: { enabled: true, min_battery_percent: 30, max_chip_celsius: 85, needs_internet: true, apps: [] } };
  });

  const page = () => render(LidWork).body.replace(/<!--.*?-->/g, '').replace(/<[^>]+>/g, '').replace(/\s+/g, ' ');
  const set = (lid_work: Partial<NonNullable<typeof settingsStore.settings.lid_work>>) => {
    settingsStore.settings = { ...settingsStore.settings, lid_work: { ...settingsStore.settings.lid_work!, ...lid_work } };
  };

  it('says in one sentence whose work goes on and where it stops', () => {
    expect(page()).toContain('With the lid closed, keep this Mac running while any AI app works, until the battery is at 30%, the chip reaches 85 °C or there is no internet.');
    expect(page()).toContain('You can close the lid: ChatGPT is working. Bags get hot: leave the zip open.');
    set({ apps: ['terminal', 'Claude'], needs_internet: false, min_battery_percent: 20 });
    expect(page()).toContain('keep this Mac running while Claude or a terminal agent works, until the battery is at 20% or the chip reaches 85 °C, even without internet.');
  });

  it('claims nothing while off, and is nothing on a Mac without a lid', () => {
    set({ enabled: false });
    const off = render(LidWork).body;
    expect(off).toContain('Keep working with the lid closed');
    expect(off).not.toContain('You can close the lid');
    lidWorkStore.state = { ...reading, has_lid: false };
    expect(render(LidWork).body).not.toContain('lid');
  });

  it('says at rest that macOS slept anyway, and keeps a good trip for the battery choices', () => {
    lidWorkStore.state = { ...reading, last_trip: { ...trip, slept_anyway: true } };
    expect(page()).toContain('Last time this Mac went on for 47 min with the lid closed, then macOS put it to sleep, although no limit was reached.');
    lidWorkStore.state = { ...reading, last_trip: trip };
    expect(page()).not.toContain('Last time');
    expect(batteryHelp(lidWorkStore.state)).toBe('The battery is at 64% now. Last time, 47 min with the lid closed used 7%.');
  });

  it('offers the AI apps on this Mac and the chosen ones, no other', () => {
    expect(lidWorkers(['Claude', 'ChatGPT'], ['Cursor']).map(({ name }) => name)).toEqual(['Any AI app', 'Claude', 'ChatGPT', 'Cursor', 'Agents in a terminal']);
    expect(lidWorkers([], []).map(({ name }) => name)).toEqual(['Any AI app', 'Agents in a terminal']);
  });

  it('knows every name the backend knows, so a chosen app is never missing from the sentence', () => {
    const rust = readFileSync(new URL('../../crates/neati-core/src/domain/lid_work.rs', import.meta.url), 'utf8');
    const names = [...rust.match(/pub const AI_APPS[^=]*= &?\[([\s\S]*?)\];/)![1].matchAll(/"([^"]+)"/g)].map(([, name]) => name);
    const terminal = rust.match(/pub const TERMINAL_AGENTS: &str = "([^"]+)"/)![1];
    expect(names.length).toBeGreaterThan(3);
    expect(lidWorkers(names, []).map(({ id }) => id).sort()).toEqual([ANY_AI_APP, terminal, ...names].sort());
  });

  it('counts everyone again once the last chosen app is taken away', () => {
    expect(toggleLidWorker([], 'Claude')).toEqual(['Claude']);
    expect(toggleLidWorker(['Claude', 'Codex'], 'Claude')).toEqual(['Codex']);
    expect(toggleLidWorker(['Codex'], 'Codex')).toEqual([]);
    expect(toggleLidWorker(['Claude', 'Codex'], ANY_AI_APP)).toEqual([]);
  });

  it('names what else keeps a closed Mac going only while it does', () => {
    const done = 'Any of them, or only the ones you pick. Once they are done, this Mac sleeps after 3 minutes.';
    expect(lidWorkersHelp(null, ['Claude'])).toBe(done);
    expect(lidWorkersHelp('The timer', ['Claude'])).toBe('Any of them, or only the ones you pick. The timer keeps it running too.');
    expect(lidWorkersHelp('Claude', ['Claude'])).toBe(done);
  });

  it('offers the usual limits with the saved one among them', () => {
    expect(limitChoices([10, 20, 30], 20, '%').map(({ name }) => name)).toEqual(['10%', '20%', '30%']);
    expect(limitChoices([75, 80, 85], 82, ' °C').map(({ name }) => name)).toEqual(['75 °C', '80 °C', '82 °C', '85 °C']);
  });

  it('asks the machine again after a limit is saved, and not after a failed save', async () => {
    const refresh = vi.spyOn(lidWorkStore, 'refresh').mockResolvedValue();
    const save = vi.spyOn(settingsStore, 'save').mockResolvedValue(true);
    await lidWorkStore.save({ max_chip_celsius: 75 });
    expect(save).toHaveBeenCalledWith({ lid_work: { enabled: true, min_battery_percent: 30, max_chip_celsius: 75, needs_internet: true, apps: [] } });
    expect(refresh).toHaveBeenCalledTimes(1);
    save.mockResolvedValue(false);
    await lidWorkStore.save({ max_chip_celsius: 70 });
    expect(refresh).toHaveBeenCalledTimes(1);
    vi.restoreAllMocks();
  });

  it('says what closing the lid does', () => {
    expect(lidWorkAnswer({ ...reading, source: { kind: 'agent' } })).toBe('You can close the lid: a coding agent is working.');
    expect(lidWorkAnswer({ ...reading, source: { kind: 'keep_awake' } })).toBe('You can close the lid: Keep awake is on.');
    expect(lidWorkAnswer({ ...reading, ready: false, stop: 'offline' })).toBe('Closed now, this Mac sleeps: there is no internet.');
    expect(lidWorkAnswer({ ...reading, ready: false })).toBe('Closed now, this Mac sleeps as usual.');
  });

  it('helps to choose a limit with the reading it is compared with', () => {
    expect(batteryHelp(reading)).toBe('The battery is at 64% now.');
    expect(batteryHelp({ ...reading, plugged_in: true })).toBe('Plugged in, at 64%. The limit counts on battery.');
    expect(batteryHelp({ ...reading, battery_percent: null })).toContain('cannot be read');
    expect(heatHelp(reading)).toBe('The chip is at 51 °C now. Lower stays cooler in a bag, higher works longer.');
    expect(heatHelp({ ...reading, chip_celsius: null })).toContain('does not tell how warm');
    expect(internetHelp({ ...reading, online: false })).toMatch(/^No internet now\./);
    expect(internetHelp({ ...reading, online: null })).toBe('Most AI apps need the internet to work.');
  });

  it('says how long the last time went on, and why it was cut short', () => {
    expect(lidTripSummary({ ...trip, ended_at: null })).toBeNull();
    expect(lidTripCutShort({ ...trip, ended_at: null, slept_anyway: true })).toBeNull();
    expect(lidTripSummary(trip)).toBe('Last time, 47 min with the lid closed used 7%.');
    expect(lidTripSummary({ ...trip, battery_at_end: null, ended_at: 1010 })).toBe('Last time this Mac went on for less than a minute with the lid closed.');
    expect(lidTripCutShort(trip)).toBeNull();
    // Nothing left to do is how it should end.
    expect(lidTripCutShort({ ...trip, stop: 'nothing_works' })).toBeNull();
    expect(lidTripCutShort({ ...trip, stop: 'low_battery', ended_at: 1000 + 7200 })).toBe(
      'Last time this Mac went on for 2 h with the lid closed, then the battery was at your limit and it went to sleep.',
    );
  });
});
