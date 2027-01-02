import { readFileSync } from 'node:fs';
import { render } from 'svelte/server';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import LidWork from '../lib/components/LidWork.svelte';
import AwakeView from '../routes/dashboard/AwakeView.svelte';
import type { AwakeState, LidTrip, LidWorkState } from '../lib/models/types';
import { awakeStore } from '../lib/stores/awake.svelte';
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

  const awake = (extra: Partial<AwakeState>): AwakeState => ({ ...awakeStore.state, ...extra });
  const page = () => render(LidWork).body.replace(/<!--.*?-->/g, '').replace(/<[^>]+>/g, '').replace(/\s+/g, ' ');
  const set = (lid_work: Partial<NonNullable<typeof settingsStore.settings.lid_work>>) => {
    settingsStore.settings = { ...settingsStore.settings, lid_work: { ...settingsStore.settings.lid_work!, ...lid_work } };
  };

  it('says in one sentence whose work goes on and where it stops', () => {
    expect(page()).toContain('With the lid closed, keep this Mac running while any AI app works, until the battery is at 30%, the chip reaches 85 °C or there is no internet.');
    expect(page()).toContain('You can close the lid: ChatGPT is working. Keep this Mac out of a closed bag: it gets hot there.');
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
    expect(lidWorkers(['Claude', 'ChatGPT'], ['Cursor']).map(({ name }) => name)).toEqual(['Any AI app', 'Claude', 'ChatGPT', 'Cursor', 'Terminal agents, like Claude Code']);
    expect(lidWorkers([], []).map(({ name }) => name)).toEqual(['Any AI app', 'Terminal agents, like Claude Code']);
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

  it('names what else keeps a closed Mac going, and promises no sleep while it does', () => {
    const help = (extra: Partial<AwakeState>, chosen: string[] = []) => lidWorkersHelp(awake(extra), chosen).replace(/^Pick .*?\. /, '');
    expect(help({}, ['Claude'])).toBe('Once their work is done, this Mac sleeps after 3 minutes.');
    for (const chosen of [[], ['terminal', 'Claude']]) expect(help({}, chosen)).toBe('Once their work is done, this Mac sleeps after 3 minutes, or 18 for a terminal agent.');
    expect(help({ is_active: true, trigger: 'manual' })).toBe('The timer keeps this Mac awake now, and that counts too.');
    // An open app counts also while it does nothing, and also when it is one of the chosen ones.
    const open = { is_active: true, trigger: 'rule', active_process_name: 'Claude Code / Claude Desktop', active_rule_id: 'rule.claude' } as const;
    expect(help(open, ['Claude'])).toBe('Claude keeps this Mac awake now, and that counts too.');
    expect(help({ ...open, active_process_name: 'AI Control Center', active_rule_id: 'ai-control.verified-session' })).toBe('A coding agent keeps this Mac awake now, and that counts too.');
  });

  it('says that a picked app takes the place of any AI app', () => {
    expect(lidWorkersHelp(awake({}), [])).toMatch(/^Pick some, and only those keep it running\. /);
    expect(lidWorkersHelp(awake({}), ['Claude'])).toMatch(/^Pick as many as you like\. /);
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
    const answer = (extra: Partial<LidWorkState>, needsInternet = true) => lidWorkAnswer({ ...reading, ...extra }, needsInternet)?.text ?? null;
    expect(answer({ source: { kind: 'agent' } })).toBe('You can close the lid: a coding agent is working.');
    expect(answer({ source: { kind: 'keep_awake' } })).toBe('You can close the lid: Keep awake is on.');
    expect(answer({ ready: false, stop: 'offline' })).toBe('Closed now, this Mac sleeps: there is no internet.');
    // Read before the setting was on, it says nothing about now.
    expect(answer({ ready: false })).toBeNull();
  });

  it('says it in no other place either while it pauses', () => {
    awakeStore.loadPhase = 'ready';
    const heading = () => render(AwakeView).body.match(/<h1[^>]*>([^<]*)/)![1];
    expect(heading()).toBe('You can close the lid');
    lidWorkStore.state = { ...reading, source: null };
    expect(heading()).toBe('This Mac sleeps as usual');
    lidWorkStore.state = { ...reading, online: false };
    expect(heading()).toBe('This Mac sleeps as usual');
    set({ needs_internet: false });
    expect(heading()).toBe('You can close the lid');
    awakeStore.loadPhase = 'idle';
  });

  it('says that a pause has begun instead of that the lid can be closed', () => {
    const answer = (extra: Partial<LidWorkState>, needsInternet = true) => lidWorkAnswer({ ...reading, ...extra }, needsInternet);
    expect(answer({ source: null })).toEqual({ text: 'Nothing is working any more. Closed now, this Mac sleeps within 3 minutes.', good: false });
    // An internet nobody can read counts as none.
    for (const online of [false, null]) {
      expect(answer({ online })).toEqual({ text: 'No internet right now. Closed, this Mac sleeps within 5 minutes unless it comes back.', good: false });
      expect(answer({ online }, false)).toEqual({ text: 'You can close the lid: ChatGPT is working.', good: true });
    }
    for (const pause of [{ source: null }, { online: false }]) {
      lidWorkStore.state = { ...reading, ...pause };
      expect(render(LidWork).body).not.toContain('text-success');
    }
  });

  it('says the minutes the backend waits', () => {
    const rust = (path: string) => readFileSync(new URL(`../../${path}`, import.meta.url), 'utf8');
    const lid = rust('crates/neati-core/src/domain/lid_work.rs');
    expect(lid).toContain('OFFLINE_GRACE_SECONDS: u64 = 5 * 60');
    expect(lid).toContain('WORK_GRACE_SECONDS: u64 = 3 * 60');
    // 18 for a terminal agent: it counts this long after it last did something, and the 3 come on top.
    expect(rust('src-tauri/src/agent_activity/mod.rs')).toContain('DEFAULT_INACTIVITY_THRESHOLD_SECONDS: u64 = 15 * 60');
  });

  it('helps to choose a limit with the reading it is compared with', () => {
    expect(batteryHelp(reading)).toBe('The battery is at 64% now.');
    expect(batteryHelp({ ...reading, plugged_in: true })).toBe('Plugged in, at 64%. The limit counts on battery.');
    expect(batteryHelp({ ...reading, battery_percent: null })).toContain('cannot be read');
    // The limit is for the battery, so a Mac that is plugged in goes on without it.
    expect(batteryHelp({ ...reading, plugged_in: true, battery_percent: null })).toBe('Plugged in. The limit counts on battery.');
    expect(heatHelp(reading)).toBe('The chip is at 51 °C now. Lower stays cooler in a bag, higher works longer.');
    expect(heatHelp({ ...reading, chip_celsius: null })).toContain('does not tell how warm');
    expect(heatHelp({ ...reading, chip_celsius: null, heat: null })).toBe('How warm this Mac is cannot be read right now, so it sleeps when closed.');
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
