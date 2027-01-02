import type { AwakeBehavior } from '../models/types';

/** Words and arithmetic for the Keep awake timer. */
const MINUTE = 60;
const HOUR_MS = 60 * MINUTE * 1000;

/** Where − and + stop, in minutes: 15 apart below an hour, 30 up to three, then whole hours. */
const STOPS = [15, 30, 45, 60, 90, 120, 150, ...Array.from({ length: 22 }, (_, index) => (index + 3) * 60)];

/** The common lengths in minutes; `null` has no end. */
export const TIMER_LENGTHS: readonly { id: number | null; name: string }[] =
  [30, 60, 120, 240, 480, null].map((minutes) => ({ id: minutes, name: timerLength(minutes) }));

/** "30 min", "1 hour", "1 h 30 min", or "No end". */
export function timerLength(minutes: number | null): string {
  if (minutes === null) return 'No end';
  const hours = Math.floor(minutes / 60);
  if (hours === 0) return `${minutes} min`;
  if (minutes % 60 > 0) return `${hours} h ${minutes % 60} min`;
  return hours === 1 ? '1 hour' : `${hours} hours`;
}

type NextTimer = { minutes: number | null; behavior: AwakeBehavior };

/** The one button that starts the next timer where there is no room to set it. */
export function nextTimerButton({ minutes }: NextTimer): string {
  return minutes === null ? 'Start' : timerLength(minutes);
}

/** The same button in full. */
export function nextTimerLabel({ minutes, behavior }: NextTimer): string {
  const length = minutes === null ? 'until you stop it' : `for ${timerLength(minutes)}`;
  return `Keep this Mac ${behavior === 'keep_display_awake' ? 'and its screen on' : 'awake'} ${length}`;
}

/** What that button does not say: that the screen stays on, or that it has no end. */
export function nextTimerNote({ minutes, behavior }: NextTimer): string {
  return [minutes === null ? 'Until you stop it' : '', behavior === 'keep_display_awake' ? 'Screen stays on' : ''].filter(Boolean).join(' · ');
}

/** What is left as the person reads it: a started minute counts as a whole one. */
function shownMinutes(seconds: number): number {
  return Math.max(0, Math.ceil(seconds / MINUTE));
}

/** One press of − or +, in minutes: the next stop that way, or `null` at the end. */
export function stepTimer(seconds: number | null, direction: -1 | 1): number | null {
  if (seconds === null) return null;
  const shown = shownMinutes(seconds);
  return (direction > 0 ? STOPS.find((stop) => stop > shown) : STOPS.findLast((stop) => stop < shown)) ?? null;
}

/** `1:30`, or `∞` without an end. */
export function timerNumber(seconds: number | null): string {
  if (seconds === null) return '∞';
  const minutes = shownMinutes(seconds);
  return `${Math.floor(minutes / 60)}:${String(minutes % 60).padStart(2, '0')}`;
}

/** "6:30 PM", "6:30 AM tomorrow" or "midnight", which is always the next one. */
export function clockLabel(atMs: number, nowMs: number): string {
  const clock = clockName(atMs, '2-digit');
  return clock === 'midnight' || new Date(atMs).getDate() === new Date(nowMs).getDate() ? clock : `${clock} tomorrow`;
}

/** Nobody has to think about which twelve is which. */
function clockName(atMs: number, minute?: '2-digit'): string {
  const at = new Date(atMs);
  if (at.getMinutes() === 0 && at.getHours() % 12 === 0) return at.getHours() === 0 ? 'midnight' : 'noon';
  return new Intl.DateTimeFormat('en', { hour: 'numeric', minute }).format(at);
}

/** The next whole hours to end at, such as "9 PM", without one that is nearly there. The id is the clock time as `HH:MM`. */
export function nextHours(nowMs: number): { id: string; name: string }[] {
  const hours = new Map<string, string>();
  // An hour that comes twice, in the night the clocks go back, is offered once.
  for (let at = new Date(nowMs + HOUR_MS / 4).setMinutes(0, 0, 0) + HOUR_MS; hours.size < 5; at += HOUR_MS) {
    hours.set(clockValue(at), clockName(at).replace(/^./, (first) => first.toUpperCase()));
  }
  return [...hours].map(([id, name]) => ({ id, name }));
}

/** A clock time as `HH:MM`. */
export function clockValue(atMs: number): string {
  const at = new Date(atMs);
  return [at.getHours(), at.getMinutes()].map((part) => String(part).padStart(2, '0')).join(':');
}

/** Seconds until a clock time next comes round, or `null` for no time. */
export function secondsUntilClock(value: string, nowMs: number): number | null {
  const match = /^(\d{2}):(\d{2})/.exec(value);
  if (!match) return null;
  const at = new Date(nowMs);
  at.setHours(Number(match[1]), Number(match[2]), 0, 0);
  if (at.getTime() <= nowMs) at.setDate(at.getDate() + 1);
  return Math.ceil((at.getTime() - nowMs) / 1000);
}

/**
 * A clock time as people type it, as `HH:MM`: "11:30", "1130", "7 pm", "23".
 * Without am or pm it is the next time a clock shows it.
 */
export function readClock(text: string, nowMs: number): string | null {
  const match = /^(\d{1,2})[:.]?(\d{2})?\s*(?:([ap])\.?(?:m\.?)?)?$/i.exec(text.trim());
  if (!match) return null;
  const hour = Number(match[1]), minute = match[2] ?? '00', half = match[3]?.toLowerCase();
  if (Number(minute) > 59 || hour > (half ? 12 : 23) || (half && hour === 0)) return null;
  const hours = half ? [(hour % 12) + (half === 'p' ? 12 : 0)] : hour === 0 || hour > 12 ? [hour] : [hour % 12, (hour % 12) + 12];
  const clocks = hours.map((at) => `${String(at).padStart(2, '0')}:${minute}`);
  return clocks.sort((a, b) => secondsUntilClock(a, nowMs)! - secondsUntilClock(b, nowMs)!)[0];
}
