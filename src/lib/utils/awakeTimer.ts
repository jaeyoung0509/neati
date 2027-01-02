/** Words and arithmetic for the Keep awake timer. */
const MINUTE = 60;
const HOUR = 60 * MINUTE;
const SHORTEST = 15 * MINUTE;
const LONGEST = 24 * HOUR;

/** The common lengths; `null` has no end. */
export const TIMER_LENGTHS: readonly { seconds: number | null; label: string }[] = [
  { seconds: 30 * MINUTE, label: '30 min' },
  { seconds: HOUR, label: '1 hour' },
  { seconds: 2 * HOUR, label: '2 hours' },
  { seconds: 4 * HOUR, label: '4 hours' },
  { seconds: 8 * HOUR, label: '8 hours' },
  { seconds: null, label: 'No end' },
];

/** One press of − or +: small steps for short times, larger ones for long. */
export function stepTimer(seconds: number, direction: -1 | 1): number {
  // Going down from a boundary takes the step that led up to it.
  const at = direction < 0 ? seconds - 1 : seconds;
  const step = at < 2 * HOUR ? 15 * MINUTE : at < 6 * HOUR ? 30 * MINUTE : HOUR;
  return Math.min(LONGEST, Math.max(SHORTEST, seconds + direction * step));
}

/** `1:30`, counting a started minute as a whole one; `∞` without an end. */
export function timerNumber(seconds: number | null): string {
  if (seconds === null) return '∞';
  const minutes = Math.max(0, Math.ceil(seconds / MINUTE));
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
