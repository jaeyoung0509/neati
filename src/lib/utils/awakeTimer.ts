/** Words and arithmetic for the Keep awake timer. */
const MINUTE = 60;
const HOUR = 60 * MINUTE;

/** The lengths one press starts, counted from now; `null` has no end. */
export const TIMER_LENGTHS: readonly { seconds: number | null; label: string }[] = [
  { seconds: 30 * MINUTE, label: '30 min' },
  { seconds: HOUR, label: '1 hour' },
  { seconds: 2 * HOUR, label: '2 hours' },
  { seconds: 4 * HOUR, label: '4 hours' },
  { seconds: 8 * HOUR, label: '8 hours' },
  { seconds: null, label: 'No end' },
];

/** How far one press moves the end of a running timer. */
export const TIMER_STEP_SECONDS = 15 * MINUTE;

export function timerLengthLabel(seconds: number): string {
  const minutes = Math.round(seconds / MINUTE);
  const hours = Math.floor(minutes / 60);
  const rest = minutes % 60;
  return [hours > 0 ? `${hours} h` : '', rest > 0 || hours === 0 ? `${rest} min` : ''].filter(Boolean).join(' ');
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

/** What ending after this long means: "in 2 h 30 min", or "tomorrow, in 14 h". */
export function timerEndHint(seconds: number, nowMs: number): string {
  const tomorrow = new Date(nowMs + seconds * 1000).getDate() !== new Date(nowMs).getDate();
  return `${tomorrow ? 'tomorrow, ' : ''}in ${timerLengthLabel(seconds)}`;
}
