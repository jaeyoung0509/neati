import type { StartupItem } from '../models/types';

/** Words for what opens at login (#611). The backend decides what may be done. */

export function isOn(item: StartupItem): boolean {
  return item.state === 'running' || item.state === 'ready';
}

const WAITING: Record<StartupItem['trigger'], string> = {
  login: 'Opens at login',
  schedule: 'Runs on a schedule',
  when_needed: 'Starts when needed',
};

export function startupStateLabel(item: StartupItem): string {
  if (item.program === 'missing') return 'Its program is gone';
  switch (item.state) {
    case 'running': return 'Running now';
    case 'ready': return WAITING[item.trigger];
    case 'off': return 'Off';
    case 'not_loaded': return 'Off in macOS';
    case 'unknown': return 'macOS did not say';
  }
}

/** The state, who made it, and its own name when two rows share one. */
export function startupFacts(item: StartupItem, all: readonly StartupItem[]): string {
  const shared = all.some((other) => other.id !== item.id && other.name === item.name);
  const facts = [startupStateLabel(item), item.maker !== item.name ? item.maker : null, shared ? item.label : null];
  return facts.filter(Boolean).join(' · ');
}
