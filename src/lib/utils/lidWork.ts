import type { LidTrip, LidWorkSource, LidWorkState, LidWorkStop } from '../models/types';

/** Words for working with the lid closed (#640). */

/**
 * Whose work can be recognised, by the names the backend knows
 * (`AI_APPS` and `TERMINAL_AGENTS` in `neati_core::domain::lid_work`).
 */
export const LID_WORKERS: readonly { id: string; name: string; word: string; logo?: string }[] = [
  ...['Claude', 'ChatGPT', 'Codex', 'Cursor', 'Antigravity', 'Gemini', 'Windsurf', 'Conductor'].map((name) => ({ id: name, name, word: name, logo: name })),
  { id: 'terminal', name: 'Agents in a terminal', word: 'a terminal agent' },
];

/** Adds or removes one; without any, everyone's work counts again. */
export function toggleLidWorker(chosen: readonly string[], id: string): string[] {
  return chosen.includes(id) ? chosen.filter((other) => other !== id) : [...chosen, id];
}

export function lidWorkSource(source: LidWorkSource | null): string {
  if (!source) return 'Nothing is working';
  if (source.kind === 'app') return `${source.name} is working`;
  return source.kind === 'agent' ? 'A coding agent is working' : 'Keep awake is on';
}

const WHY_IT_SLEEPS: Readonly<Record<LidWorkStop, string>> = {
  nothing_works: 'nothing is working right now',
  too_hot: 'it is too warm',
  heat_unknown: 'its temperature cannot be read',
  low_battery: 'the battery is at your limit',
  battery_unknown: 'its battery cannot be read',
  offline: 'there is no internet',
};

/** What closing the lid does right now, in one line. */
export function lidWorkAnswer(state: LidWorkState): string {
  if (state.ready) return `You can close it. ${lidWorkSource(state.source)} and goes on.`;
  return state.stop ? `Closed, it sleeps: ${WHY_IT_SLEEPS[state.stop]}.` : 'Closed, it sleeps as usual.';
}

const WHY_IT_ENDED: Readonly<Record<LidWorkStop, string>> = {
  nothing_works: 'Then the work was done and it went to sleep.',
  too_hot: 'Then it got too warm and went to sleep.',
  heat_unknown: 'Then its temperature could not be read and it went to sleep.',
  low_battery: 'Then the battery reached your limit and it went to sleep.',
  battery_unknown: 'Then its battery could not be read and it went to sleep.',
  offline: 'Then the internet was gone and it went to sleep.',
};

function length(seconds: number): string {
  const minutes = Math.round(seconds / 60);
  if (minutes < 1) return 'less than a minute';
  if (minutes < 60) return `${minutes} min`;
  return minutes % 60 === 0 ? `${minutes / 60} h` : `${Math.floor(minutes / 60)} h ${minutes % 60} min`;
}

/** What happened the last time the lid was closed. */
export function lidTripSummary(trip: LidTrip): string | null {
  if (trip.ended_at == null) return null;
  const used = trip.battery_at_start != null && trip.battery_at_end != null
    ? trip.battery_at_start - trip.battery_at_end
    : 0;
  const battery = used >= 1 ? ` and used ${Math.round(used)}% of the battery` : '';
  const end = trip.slept_anyway
    ? ' Then macOS put it to sleep, although no limit was reached.'
    : trip.stop ? ` ${WHY_IT_ENDED[trip.stop]}` : '';
  return `Last time it worked for ${length(trip.ended_at - trip.closed_at)}${battery}.${end}`;
}
