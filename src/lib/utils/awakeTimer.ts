import type { AwakeBehavior } from '../models/types';

/** Words and arithmetic for the Keep awake timer. */
const MINUTE = 60;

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

/** "6:30 PM", or "6:30 AM tomorrow". */
export function clockLabel(atMs: number, nowMs: number): string {
  const clock = new Intl.DateTimeFormat('en', { hour: 'numeric', minute: '2-digit' }).format(atMs);
  return new Date(atMs).getDate() === new Date(nowMs).getDate() ? clock : `${clock} tomorrow`;
}

/** The value of a time field, `HH:MM`. */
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
