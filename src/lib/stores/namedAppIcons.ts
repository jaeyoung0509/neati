import { tauriFindAppIcons } from '../utils/tauri';

/** What one `find_app_icons` call may ask (`services/app_identities.rs`). */
export const MOST_APPS = 32;
export const MOST_NAMES = 4;
/** Three bytes a letter at most, which keeps a name below the command's 300. */
const LONGEST_NAME = 100;
/** Icons kept while neati is open. One that was dropped is read again. */
export const MOST_KEPT = 400;

const kept = new Map<string, string | null>();
const asking = new Map<string, Promise<string | null>>();
let queue: { question: string; answer: (icon: string | null) => void }[] = [];

/** The names of one row as one question, the surest first; empty when there is nothing to ask. */
export function iconQuestion(names: readonly (string | null | undefined)[]): string {
  const usable = names.filter((name) => !!name && name.length <= LONGEST_NAME && !name.includes('\n'));
  return [...new Set(usable)].slice(0, MOST_NAMES).join('\n');
}

/** What is already known: an icon, `null` when no installed app has one, `undefined` before anybody asked. */
export function knownAppIcon(question: string): string | null | undefined {
  return question ? kept.get(question) : null;
}

/** The icon of the installed app with one of these names (#643). Rows that ask in the same moment share a call. */
export function readAppIcon(question: string): Promise<string | null> {
  const known = knownAppIcon(question);
  if (known !== undefined) return Promise.resolve(known);
  const open = asking.get(question);
  if (open) return open;
  const answered = new Promise<string | null>((answer) => {
    if (queue.length === 0) queueMicrotask(ask);
    queue.push({ question, answer });
  });
  asking.set(question, answered);
  return answered;
}

function ask() {
  const all = queue;
  queue = [];
  for (let from = 0; from < all.length; from += MOST_APPS) void send(all.slice(from, from + MOST_APPS));
}

async function send(rows: typeof queue) {
  // After a failure a row shows its mark, and asks again when it next appears.
  const icons = await tauriFindAppIcons(rows.map(({ question }) => question.split('\n'))).catch(() => null);
  for (const [at, { question, answer }] of rows.entries()) {
    const icon = icons?.[at] ?? null;
    asking.delete(question);
    if (icons) keep(question, icon);
    answer(icon);
  }
}

function keep(question: string, icon: string | null) {
  kept.set(question, icon);
  for (const oldest of kept.keys()) {
    if (kept.size <= MOST_KEPT) break;
    kept.delete(oldest);
  }
}
