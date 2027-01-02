import type { AwakeState, LidTrip, LidWorkSource, LidWorkState, LidWorkStop } from '../models/types';
import { awakeHolder } from './awake';

/** Words for working with the lid closed (#640). */

/** What the backend calls coding agents in a terminal (`TERMINAL_AGENTS`). */
const TERMINAL = 'terminal';

/** Nobody in particular: the work of every AI app counts. */
export const ANY_AI_APP = 'any';

/**
 * Whose work can be recognised, by the names the backend knows
 * (`AI_APPS` and `TERMINAL_AGENTS` in `neati_core::domain::lid_work`).
 */
const WORKERS: readonly { id: string; name: string; word: string; logo?: string }[] = [
  ...['Claude', 'ChatGPT', 'Codex', 'Cursor', 'Antigravity', 'Gemini', 'Windsurf', 'Conductor'].map((name) => ({ id: name, name, word: name, logo: name })),
  { id: TERMINAL, name: 'Terminal agents, like Claude Code', word: 'a terminal agent' },
];

/** What can be chosen: everybody, the AI apps on this Mac, and what was chosen before. */
export function lidWorkers(installed: readonly string[], chosen: readonly string[]) {
  return [{ id: ANY_AI_APP, name: 'Any AI app' }, ...WORKERS.filter(({ id }) => id === TERMINAL || installed.includes(id) || chosen.includes(id))];
}

/** The chosen ones as they read in a sentence. */
export function lidWorkerWords(chosen: readonly string[]): string[] {
  return WORKERS.filter(({ id }) => chosen.includes(id)).map(({ word }) => word);
}

/** Adds or removes one; without any, everyone's work counts again. */
export function toggleLidWorker(chosen: readonly string[], id: string): string[] {
  if (id === ANY_AI_APP) return [];
  return chosen.includes(id) ? chosen.filter((other) => other !== id) : [...chosen, id];
}

/** The usual limits, with the saved one among them. */
export function limitChoices(usual: readonly number[], saved: number, unit: string): { id: number; name: string }[] {
  return [...new Set([...usual, saved])].sort((one, other) => one - other).map((id) => ({ id, name: `${id}${unit}` }));
}

function source(works: LidWorkSource): string {
  if (works.kind === 'app') return `${works.name} is working`;
  return works.kind === 'agent' ? 'a coding agent is working' : 'Keep awake is on';
}

const WHY_IT_SLEEPS: Readonly<Record<LidWorkStop, string>> = {
  nothing_works: 'nothing is working right now',
  too_hot: 'it is too warm',
  heat_unknown: 'its temperature cannot be read',
  low_battery: 'the battery is at your limit',
  battery_unknown: 'its battery cannot be read',
  offline: 'there is no internet',
};

/**
 * What closing the lid does right now, in one line, and whether that is good
 * news; `null` for a reading from before the setting was on. Work and the
 * internet may pause for a few minutes, and a pause that has begun is said. The
 * backend takes an internet it cannot read for none.
 */
export function lidWorkAnswer(state: LidWorkState, needsInternet: boolean): { text: string; good: boolean } | null {
  if (!state.ready) return state.stop && { text: `Closed now, this Mac sleeps: ${WHY_IT_SLEEPS[state.stop]}.`, good: false };
  if (!state.source) return { text: 'Nothing is working any more. Closed now, this Mac sleeps within 3 minutes.', good: false };
  if (needsInternet && !state.online) return { text: 'No internet right now. Closed, this Mac sleeps within 5 minutes unless it comes back.', good: false };
  return { text: `You can close the lid: ${source(state.source)}.`, good: true };
}

/**
 * When a closed Mac sleeps: after the chosen ones are done, or later. What keeps
 * it awake anyway counts besides them, an open app also while it does nothing.
 * A terminal agent does not say that it is done, so it counts for 15 minutes
 * longer.
 */
export function lidWorkersHelp(awake: AwakeState, chosen: readonly string[]): string {
  const holder = awakeHolder(awake);
  const agents = chosen.length === 0 || chosen.includes(TERMINAL);
  return [
    chosen.length === 0 ? 'Pick some, and only those keep it running.' : 'Pick as many as you like.',
    holder
      ? `${holder} keeps this Mac awake now, and that counts too.`
      : `Once their work is done, this Mac sleeps after 3 minutes${agents ? ', or 18 for a terminal agent' : ''}.`,
  ].join(' ');
}

/** How the battery is, to choose its limit by. */
export function batteryHelp(state: LidWorkState): string {
  const percent = state.battery_percent === null ? null : `${Math.round(state.battery_percent)}%`;
  if (!percent && !state.plugged_in) return 'The battery cannot be read right now, so this Mac sleeps when closed.';
  const now = state.plugged_in ? `Plugged in${percent ? `, at ${percent}` : ''}. The limit counts on battery.` : `The battery is at ${percent} now.`;
  const trip = state.last_trip ? lidTripSummary(state.last_trip) : null;
  return trip ? `${now} ${trip}` : now;
}

/** How warm the chip is, to choose its limit by. */
export function heatHelp(state: LidWorkState): string {
  if (state.chip_celsius !== null) return `The chip is at ${Math.round(state.chip_celsius)} °C now. Lower stays cooler in a bag, higher works longer.`;
  return state.heat === null
    ? 'How warm this Mac is cannot be read right now, so it sleeps when closed.'
    : 'This Mac does not tell how warm its chip is. It sleeps when macOS says it is too hot.';
}

export function internetHelp(state: LidWorkState): string {
  const now = state.online === null ? '' : state.online ? 'Online now. ' : 'No internet now. ';
  return `${now}Most AI apps need the internet to work.`;
}

const WHY_IT_ENDED: Readonly<Partial<Record<LidWorkStop, string>>> = {
  too_hot: 'then it was too warm and went to sleep.',
  heat_unknown: 'then its temperature could not be read and it went to sleep.',
  low_battery: 'then the battery was at your limit and it went to sleep.',
  battery_unknown: 'then its battery could not be read and it went to sleep.',
  offline: 'then the internet was gone and it went to sleep.',
};

function length(seconds: number): string {
  const minutes = Math.round(seconds / 60);
  if (minutes < 1) return 'less than a minute';
  if (minutes < 60) return `${minutes} min`;
  return minutes % 60 === 0 ? `${minutes / 60} h` : `${Math.floor(minutes / 60)} h ${minutes % 60} min`;
}

function lastTime(seconds: number): string {
  return `Last time this Mac went on for ${length(seconds)} with the lid closed`;
}

/** How long the last closed time went on, and what it took. */
export function lidTripSummary(trip: LidTrip): string | null {
  if (trip.ended_at == null) return null;
  const used = trip.battery_at_start != null && trip.battery_at_end != null
    ? Math.round(trip.battery_at_start - trip.battery_at_end)
    : 0;
  return used >= 1 ? `Last time, ${length(trip.ended_at - trip.closed_at)} with the lid closed used ${used}%.` : `${lastTime(trip.ended_at - trip.closed_at)}.`;
}

/** How the last closed time ended, if it was cut short: by a limit, or by macOS. */
export function lidTripCutShort(trip: LidTrip): string | null {
  if (trip.ended_at == null) return null;
  const end = trip.slept_anyway
    ? 'then macOS put it to sleep, although no limit was reached.'
    : trip.stop ? WHY_IT_ENDED[trip.stop] : undefined;
  return end ? `${lastTime(trip.ended_at - trip.closed_at)}, ${end}` : null;
}
