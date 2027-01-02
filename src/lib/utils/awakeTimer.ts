/**
 * The scale of the Keep awake timer. Short times are close together and long
 * ones far apart, so 20 minutes is as easy to hit as 6 hours; the last stop has
 * no end.
 */
const MINUTE = 60;
const HOUR = 60 * MINUTE;

const STOPS: readonly number[] = [
  0, 5 * MINUTE, 10 * MINUTE, 20 * MINUTE,
  30 * MINUTE, 40 * MINUTE, 45 * MINUTE, 50 * MINUTE,
  HOUR, 1.25 * HOUR, 1.5 * HOUR, 1.75 * HOUR,
  2 * HOUR, 2.5 * HOUR, 3 * HOUR, 3.5 * HOUR,
  4 * HOUR, 5 * HOUR, 6 * HOUR, 7 * HOUR,
  8 * HOUR, 10 * HOUR, 12 * HOUR, 24 * HOUR,
];

/** The stop behind the last length: awake until the person stops it. */
export const NO_END = STOPS.length;

/** The stops with a name under the scale, evenly spaced. */
export const TIMER_MARKS: readonly { stop: number; label: string }[] = [
  { stop: 0, label: 'Off' },
  { stop: 4, label: '30 min' },
  { stop: 8, label: '1 hour' },
  { stop: 12, label: '2 hours' },
  { stop: 16, label: '4 hours' },
  { stop: 20, label: '8 hours' },
  { stop: NO_END, label: 'No end' },
];

/** The length of a stop in seconds; 0 is off and `null` has no end. */
export function timerLength(stop: number): number | null {
  return stop >= NO_END ? null : STOPS[Math.max(0, Math.round(stop))];
}

/** Where a time left stands on the scale, between two stops if need be. */
export function timerPosition(seconds: number | null): number {
  if (seconds === null) return NO_END;
  const next = STOPS.findIndex((length) => length >= seconds);
  if (next < 0) return STOPS.length - 1;
  if (next === 0) return 0;
  return next - 1 + (seconds - STOPS[next - 1]) / (STOPS[next] - STOPS[next - 1]);
}

export function timerLengthLabel(seconds: number): string {
  const minutes = Math.round(seconds / MINUTE);
  const hours = Math.floor(minutes / 60);
  const rest = minutes % 60;
  return [hours > 0 ? `${hours} h` : '', rest > 0 || hours === 0 ? `${rest} min` : ''].filter(Boolean).join(' ');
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
