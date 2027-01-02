import { readFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { describe, expect, it } from 'vitest';

const SRC = join(__dirname, '..');
const read = (path: string) => readFileSync(path, 'utf8');

/** Every component a window shows, from its first one. */
function shownFrom(entry: string, seen = new Set<string>()): Set<string> {
  if (seen.has(entry)) return seen;
  seen.add(entry);
  for (const [, path] of read(entry).matchAll(/from '(\.[^']*\/[A-Z]\w*\.svelte)'/g)) shownFrom(resolve(dirname(entry), path), seen);
  return seen;
}

/** The functions of a file, class or object by name, as far as their indentation says. */
function functionsIn(source: string, start: string, indent: string): Map<string, string> {
  const found = new Map<string, string>();
  for (const [text, name] of source.matchAll(new RegExp(`^${start}(\\w+)\\([\\s\\S]*?^${indent}\\}`, 'gm'))) found.set(name, text);
  return found;
}

const wrappers = functionsIn(read(join(SRC, 'lib/utils/tauri.ts')), 'export (?:async )?function ', '');
const bridge = functionsIn(read(join(SRC, 'lib/api/native.ts')), '  (?:async )?', '  ');
const commands = new Map(
  [...read(join(SRC, 'lib/bindings/tauri.ts')).matchAll(/^\t(\w+): \((?:(?!^\t\w+: \()[\s\S])*?__TAURI_INVOKE(?:<[\s\S]*?>)?\("(\w+)"/gm)]
    .map(([, client, command]) => [client, command]),
);

/** The commands behind a wrapper of `utils/tauri.ts`. */
function commandsOf(wrapper: string): string[] {
  const calls = [...(wrappers.get(wrapper) ?? '').matchAll(/\bapi\.(\w+)/g)].map(([, name]) => bridge.get(name) ?? '');
  return calls.flatMap((code) => [...code.matchAll(/\bcommands\.(\w+)/g)].map(([, client]) => commands.get(client) ?? client));
}

/** The file of a store, by the name of its one instance. */
function storeSource(name: string): string | null {
  try {
    return read(join(SRC, 'lib/stores', `${name.replace(/Store$/, '')}.svelte.ts`));
  } catch {
    return null;
  }
}

/**
 * The commands some code can send: through a wrapper it names, or through what
 * it uses of a store, and so on from there.
 */
function sentBy(code: string, own: string | null = null, seen = new Map<string, Set<string>>()): Set<string> {
  const sent = new Set([...code.matchAll(/\b(tauri[A-Z]\w+)/g)].flatMap(([, wrapper]) => commandsOf(wrapper)));
  const aliases = new Map([...code.matchAll(/\bconst (\w+) = (\w+Store);/g)].map(([, alias, store]) => [alias, store]));
  for (const [, object, member] of code.matchAll(/\b(\w+)\.(\w+)/g)) {
    const store = object === 'this' ? own : object.endsWith('Store') ? object : aliases.get(object);
    if (!store || seen.has(`${store}.${member}`)) continue;
    const body = functionsIn(storeSource(store) ?? '', '  (?:private |async |get )*', '  ').get(member);
    if (!body) continue;
    const further = new Set<string>();
    seen.set(`${store}.${member}`, further);
    for (const command of sentBy(body, store, seen)) further.add(command);
  }
  for (const further of seen.values()) for (const command of further) sent.add(command);
  return sent;
}

/** In a store that both windows share, and never sent from here: `get_last_scan` gives this window no paused scan. */
const OUT_OF_REACH = ['resume_scan'];

/**
 * The tests of the backend know what a window may do. This one knows what its
 * buttons try to do: the Keep awake button of the Quick Panel was refused for
 * months, because nobody had allowed it.
 */
describe('the Quick Panel may do what it offers', () => {
  it('has a permission for every command its components can send', () => {
    const panel = [...shownFrom(join(SRC, 'routes/quick/QuickPanel.svelte'))].map(read).join('\n');
    const sent = [...sentBy(panel)];
    const { permissions } = JSON.parse(read(join(SRC, '../src-tauri/capabilities/quick.json'))) as { permissions: string[] };

    // The reading below follows the code only while it finds what is known to be there.
    expect(sent).toEqual(expect.arrayContaining(['get_ai_usage', 'execute_one_button_clean', 'set_manual_awake', 'disable_manual_awake']));
    const refused = sent.filter((command) => !permissions.includes(`allow-${command.replaceAll('_', '-')}`));
    expect(refused).toEqual(OUT_OF_REACH);
  });
});
