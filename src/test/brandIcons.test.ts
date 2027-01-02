import { readFileSync } from 'node:fs';
import { beforeAll, describe, expect, it } from 'vitest';
import { render } from 'svelte/server';
import ToolLogo from '../lib/components/ToolLogo.svelte';
import { BRAND_IDENTITIES, resolveBrandIdentity, type BrandIdentity } from '../lib/utils/brandIcons';
import { ALIASES, loadMoreToolLogos, loadToolLogos, resolveToolLogo, toolHue, toolLogoArt } from '../lib/utils/toolLogos';

const registry = Object.entries(BRAND_IDENTITIES) as Array<[BrandIdentity, { label: string; aliases: readonly string[] }]>;
type Marks = Record<string, [name: string, hex: string, art: string]>;
const logoFile = readFileSync(new URL('../lib/assets/logos/toolLogos.json', import.meta.url), 'utf8');
const logos = JSON.parse(logoFile) as Marks;
const moreFile = readFileSync(new URL('../lib/assets/logos/moreToolLogos.json', import.meta.url), 'utf8');
const more = JSON.parse(moreFile) as { marks: Marks; names: Record<string, string> };

beforeAll(async () => { await loadToolLogos(); await loadMoreToolLogos(); });

describe('bundled tool marks (#579)', () => {
  it('covers the tools people use and stays small enough to load with a page', () => {
    expect(Object.keys(logos).length).toBeGreaterThan(200);
    expect(logoFile.length).toBeLessThan(400 * 1024);
    // The second file (#643) is a chunk of its own, and no chunk may pass 500 KiB.
    expect(moreFile.length).toBeLessThan(450 * 1024);
  });

  it('holds only static vector artwork: no script, no raster, no remote reference', () => {
    for (const [key, [name, hex, art]] of [...Object.entries(logos), ...Object.entries(more.marks)]) {
      expect(name, key).not.toBe('');
      // A mark that brings its own colours has none to state here.
      expect(hex, key).toMatch(art.startsWith('<svg') ? /^(#?[0-9a-fA-F]{6})?$/ : /^#?[0-9a-fA-F]{6}$/);
      const plain = art.replaceAll('xmlns="http://www.w3.org/2000/svg"', '').replaceAll('xmlns:xlink="http://www.w3.org/1999/xlink"', '');
      if (!art.startsWith('<svg')) expect(art, `${key} is a path`).toMatch(/^[MmLlHhVvCcSsQqTtAaZzEe0-9\s,.+-]+$/);
      for (const forbidden of ['<script', 'http:', 'https:', '@import', '<image', '<foreignObject', 'data:', 'base64', 'javascript:']) {
        expect(plain, `${key} must not contain ${forbidden}`).not.toContain(forbidden);
      }
      expect(plain, `${key} carries no event handler`).not.toMatch(/\son[a-z]+=/i);
    }
  });

  it('leaves out a new mark that comes with terms of its own (#643)', () => {
    // simple-icons is CC0, but notes another licence for these. An installed app shows its own icon anyway.
    const others = [
      'anki', 'apacheairflow', 'apachespark', 'deluge', 'flux', 'floorp', 'gimp', 'gnuprivacyguard', 'inkscape', 'kicad', 'kitty', 'kiwix', 'luanti', 'pandoc', 'webex',
    ];
    expect(others.filter((key) => Object.hasOwn(more.marks, key))).toEqual([]);
  });

  it('finds a mark from a catalog id, a tool name or a sentence that starts with one', () => {
    expect(resolveToolLogo(['dev.cargo.registry.cache'])).toBe('rust');
    expect(resolveToolLogo(['Claude Code'])).toBe('claudecode');
    expect(resolveToolLogo(['Homebrew downloads'])).toBe('homebrew');
    expect(resolveToolLogo([null, 'something nobody ships', 'Docker'])).toBe('docker');
    expect(resolveToolLogo(['something nobody ships'])).toBeNull();
    // A prototype member is not a tool.
    expect(resolveToolLogo(['constructor'])).toBeNull();
    expect(toolLogoArt('constructor')).toBeNull();
  });

  it('has the artwork every alias points to', () => {
    expect(Object.entries(ALIASES).filter(([, key]) => !Object.hasOwn(logos, key))).toEqual([]);
    expect(Object.entries(more.names).filter(([, key]) => !Object.hasOwn(logos, key) && !Object.hasOwn(more.marks, key))).toEqual([]);
    // A mark kept twice would be two drawings to keep the same.
    expect(Object.keys(more.marks).filter((key) => Object.hasOwn(logos, key))).toEqual([]);
    expect(resolveToolLogo(['Visual Studio Code'])).toBe('vscode');
  });

  it('gives a tool without a mark its first letter in a colour of its own', async () => {
    void render(ToolLogo, { props: { names: ['Docker'] } }).body;
    await loadToolLogos();
    await new Promise((settle) => setTimeout(settle, 0));
    const { body } = render(ToolLogo, { props: { names: ['Quillworks'] } });
    expect(body).toContain('aria-hidden="true"');
    expect(body).toContain('Q');
    expect(body).not.toContain('<img');
    expect(toolHue('Quillworks')).toBe(toolHue('Quillworks'));
  });

  it('never fetches a mark at runtime', () => {
    for (const relative of ['lib/utils/toolLogos.ts', 'lib/components/ToolLogo.svelte', 'lib/utils/brandIcons.ts']) {
      const source = readFileSync(new URL(`../${relative}`, import.meta.url), 'utf8');
      for (const forbidden of ['fetch(', 'XMLHttpRequest', 'http://', 'https://']) {
        expect(source, `${relative} must not contain ${forbidden}`).not.toContain(forbidden);
      }
    }
  });
});

describe('brand identity resolution', () => {
  it('resolves canonical ids whether they are typed in any case', () => {
    for (const [identity] of registry) {
      expect(resolveBrandIdentity(identity)).toBe(identity);
      expect(resolveBrandIdentity(identity.toUpperCase())).toBe(identity);
      expect(resolveBrandIdentity(` ${identity} `)).toBe(identity);
    }
  });

  it('resolves aliases the app and datasets use', () => {
    for (const [identity, record] of registry) {
      for (const alias of record.aliases) {
        expect(resolveBrandIdentity(alias), `${alias} must reach ${identity}`).toBe(identity);
      }
    }

    expect(resolveBrandIdentity('gro k-build')).toBeNull();
    expect(resolveBrandIdentity('Grok_Build')).toBe('grok');
    expect(resolveBrandIdentity('xai-api')).toBe('grok');
    expect(resolveBrandIdentity('anthropic-api')).toBe('claude');
    expect(resolveBrandIdentity('openai-api')).toBe('codex');
    expect(resolveBrandIdentity('GitHub  Copilot')).toBe('copilot');
    expect(resolveBrandIdentity('visual studio code')).toBe('vscode');
    expect(resolveBrandIdentity('lm_studio')).toBe('lmstudio');
  });

  it('returns null for identities outside the reviewed registry', () => {
    expect(resolveBrandIdentity('')).toBeNull();
    expect(resolveBrandIdentity('   ')).toBeNull();
    expect(resolveBrandIdentity(null)).toBeNull();
    expect(resolveBrandIdentity(undefined)).toBeNull();
    expect(resolveBrandIdentity('definitely-not-a-brand')).toBeNull();
    // Provider ids with no review row fall back rather than borrowing a mark.
    expect(resolveBrandIdentity('mistral-api')).toBeNull();
    expect(resolveBrandIdentity('muse-code')).toBeNull();
  });
});
