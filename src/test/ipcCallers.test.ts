import { readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { describe, expect, it } from 'vitest';

const SRC = join(__dirname, '..');

function sources(dir: string): string[] {
  return readdirSync(dir, { withFileTypes: true }).flatMap((entry) => {
    const path = join(dir, entry.name);
    if (entry.isDirectory()) return ['test', 'bindings'].includes(entry.name) ? [] : sources(path);
    return /\.(ts|svelte)$/.test(entry.name) ? [path] : [];
  });
}

/**
 * A command nobody calls is authority without a purpose, and two of the ones
 * this found could delete (#551).
 */
const WITHOUT_A_CALLER: Record<string, string> = {
  tauriPostAgentEvent: 'the only way in for hook events; kept until the owner decides that feature (#551)',
};

describe('every IPC wrapper has a caller in the app', () => {
  it('finds one outside the tests for each wrapper in utils/tauri.ts', () => {
    const files = sources(SRC).filter((path) => !path.endsWith(join('utils', 'tauri.ts')));
    const code = files.map((path) => readFileSync(path, 'utf8')).join('\n');
    const wrappers = [...readFileSync(join(SRC, 'lib/utils/tauri.ts'), 'utf8')
      .matchAll(/^export (?:async )?function (tauri\w+)/gm)].map((match) => match[1]);

    expect(wrappers.length).toBeGreaterThan(50);
    const unused = wrappers.filter((name) => !new RegExp(`\\b${name}\\b`).test(code));
    expect(unused).toEqual(Object.keys(WITHOUT_A_CALLER));
  });

  it('finds a bridge call behind every generated command', () => {
    const native = [...sources(join(SRC, 'lib/api')), join(SRC, 'lib/utils/tauri.ts')]
      .map((path) => readFileSync(path, 'utf8')).join('\n');
    const bindings = readFileSync(join(SRC, 'lib/bindings/tauri.ts'), 'utf8');
    const block = bindings.slice(bindings.indexOf('export const commands = {'), bindings.indexOf('\n};'));
    // Each command is reached through the generated client or by its own name.
    const commands = [...block.matchAll(/^\t(\w+): .*__TAURI_INVOKE(?:<.*?>)?\("(\w+)"/gm)]
      .map((match) => ({ client: `commands.${match[1]}(`, name: `invoke('${match[2]}'` }));

    expect(commands.length).toBeGreaterThan(50);
    expect(commands.filter(({ client, name }) => !native.includes(client) && !native.includes(name))).toEqual([]);
  });
});

describe('every component is used by the app', () => {
  it('finds an import outside the tests for each Svelte file', () => {
    const files = sources(SRC);
    const code = files.map((path) => readFileSync(path, 'utf8')).join('\n');
    const unused = files
      .filter((path) => path.endsWith('.svelte'))
      .map((path) => path.split(/[\\/]/).at(-1)!)
      .filter((name) => !new RegExp(`/${name.replace('.', '\\.')}['"]`).test(code));
    expect(unused).toEqual([]);
  });
});
