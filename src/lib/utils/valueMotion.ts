import { formatBytes } from './format';

/**
 * Counting numbers (#579). A figure that changes after standing still counts
 * from the old reading to the new one; what it says at rest is always the
 * caller's own text, never something computed here.
 */

/**
 * How long a value must have stood still before a change is worth pointing at.
 * Live readings (CPU, memory) change on every poll, well within this, so they
 * update in place instead of twitching (#568).
 */
const SETTLED_MS = 10_000;
const COUNT_MS = 680;
/** About 30 updates a second: smooth for digits, half the work of every frame. */
const FRAME_MS = 32;

const UNITS = ['B', 'KB', 'MB', 'GB', 'TB', 'PB'];
const FIGURE = /^(\D*?)(\d[\d,]*(?:\.\d+)?)(.*)$/;

interface Figure { prefix: string; amount: number; decimals: number; unit: string | null; suffix: string }

function parseFigure(text: string): Figure | null {
  const match = FIGURE.exec(text);
  if (!match || /\d/.test(match[3])) return null;
  const digits = match[2].replaceAll(',', '');
  const unit = /^\s?(PB|TB|GB|MB|KB|B)\b(.*)$/.exec(match[3]);
  return {
    prefix: match[1],
    amount: unit ? Number(digits) * 1024 ** UNITS.indexOf(unit[1]) : Number(digits),
    decimals: digits.split('.')[1]?.length ?? 0,
    unit: unit ? unit[1] : null,
    suffix: unit ? unit[2] : match[3],
  };
}

/** The figure a fraction of the way from one text to another, or null when the two are not the same kind of figure. */
export function figureBetween(from: string | null, to: string, share: number): string | null {
  const end = parseFigure(to);
  if (!end) return null;
  const start = from === null ? { ...end, amount: 0 } : parseFigure(from);
  if (!start || start.prefix !== end.prefix || start.suffix !== end.suffix) return null;
  if ((start.unit === null) !== (end.unit === null) && start.amount !== 0) return null;
  const amount = start.amount + (end.amount - start.amount) * share;
  if (end.unit !== null) {
    // A steady decimal place, so the figure does not jump sideways on whole numbers.
    const text = formatBytes(Math.max(1, Math.round(amount)));
    return `${end.prefix}${/\.| B$| KB$/.test(text) ? text : text.replace(' ', '.0 ')}${end.suffix}`;
  }
  const decimals = Math.max(start.decimals, end.decimals);
  return `${end.prefix}${amount.toLocaleString('en-US', { minimumFractionDigits: decimals, maximumFractionDigits: decimals })}${end.suffix}`;
}

const easeOut = (share: number) => 1 - (1 - share) ** 4;

/**
 * Runs one count at a time. `show` receives the passing text, and null when the
 * real value stands. `intro` counts the first reading up from nothing.
 */
export function createValueMotion(
  show: (passing: string | null) => void,
  { intro = false, now = () => performance.now() }: { intro?: boolean; now?: () => number } = {},
) {
  let previous: string | null = null;
  let shown: string | null = null;
  let lastChange = -Infinity;
  let frame = 0;

  function stop() {
    if (!frame) return;
    cancelAnimationFrame(frame);
    frame = 0;
    shown = null;
    show(null);
  }

  function count(from: string | null, to: string) {
    const startedAt = now();
    let drawnAt = startedAt;
    const step = () => {
      const at = now();
      const share = Math.min(1, (at - startedAt) / COUNT_MS);
      if (share >= 1) {
        frame = 0;
        shown = null;
        show(null);
        return;
      }
      if (at - drawnAt >= FRAME_MS) {
        drawnAt = at;
        shown = figureBetween(from, to, easeOut(share));
        show(shown);
      }
      frame = requestAnimationFrame(step);
    };
    shown = figureBetween(from, to, 0);
    show(shown);
    frame = requestAnimationFrame(step);
  }

  return {
    update(value: string, allowed: boolean) {
      if (previous === value) {
        if (!allowed) stop();
        return;
      }
      const before = previous;
      const passing = shown;
      previous = value;
      stop();
      const at = now();
      const settled = at - lastChange >= SETTLED_MS;
      const first = before === null || !/\d/.test(before);
      if (/\d/.test(value)) lastChange = at;
      if (!allowed || (first && !intro) || (!first && !settled && passing === null)) return;
      const from = first ? null : passing ?? before;
      if (figureBetween(from, value, 0) !== null) count(from, value);
    },
    stop,
  };
}
