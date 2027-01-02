import { readdirSync, readFileSync } from 'node:fs';
import { beforeAll, describe, expect, it, vi } from 'vitest';
import { chooseLogo, loadMoreToolLogos, loadToolLogos, resolveToolLogo } from '../lib/utils/toolLogos';

beforeAll(async () => { await loadToolLogos(); await loadMoreToolLogos(); });

const app = (name: string) => resolveToolLogo([name], true);

describe('two files of marks (#643)', () => {
  it('says that it cannot tell yet, and never "none", while a file is missing', async () => {
    vi.resetModules();
    const fresh = await import('../lib/utils/toolLogos');
    expect(fresh.resolveToolLogo(['Docker'])).toBeUndefined();
    await fresh.loadToolLogos();
    // The first page needs the first file alone.
    expect(fresh.moreToolLogosReady()).toBe(false);
    expect(fresh.resolveToolLogo(['Docker'])).toBe('docker');
    expect(fresh.resolveToolLogo(['KakaoTalk'])).toBeUndefined();
    expect(fresh.resolveToolLogo(['nobody ships this'])).toBeUndefined();
    // neati's own drawing of a place is enough, so a page of caches does not ask for the second file.
    expect(fresh.resolveToolLogo(['system.intensive.user_app_caches', 'nobody ships this'])).toBe('neati-apps');
    await fresh.loadMoreToolLogos();
    expect(fresh.resolveToolLogo(['KakaoTalk'])).toBe('kakaotalk');
    expect(fresh.resolveToolLogo(['nobody ships this'])).toBeNull();
    expect(fresh.toolLogoArt('kakaotalk')?.name).toBe('KakaoTalk');
  });

  it('gives every entry of the catalog a mark, but for the tools that publish none', () => {
    const folder = new URL('../../signatures/', import.meta.url);
    const entries = readdirSync(folder).filter((file) => file.endsWith('.toml')).flatMap((file) =>
      readFileSync(new URL(file, folder), 'utf8').split(/\n\[\[/).slice(1).map((block) => {
        const value = (key: string) => block.match(new RegExp(`^${key}\\s*=\\s*"([^"]+)"`, 'm'))?.[1];
        return { id: value('id')!, names: [value('provider'), value('id'), value('owner'), value('name')] };
      }));
    expect(entries.length).toBeGreaterThan(170);
    expect(entries.filter(({ names }) => !resolveToolLogo(names)).map(({ id }) => id)).toEqual([
      'ai.aider.cache', 'ai.llamacpp.opencl.windows', 'ai.llamacpp.opencl.macos', 'dev.dotslash.stale_artifacts', 'dev.mise.cache_clear',
    ]);
    expect(resolveToolLogo(['system.advisory.trash'])).toBe('neati-trash');
  });
});

describe('the name of an app finds its mark only whole (#643)', () => {
  it('knows the apps people install most, by the names they have on a Mac', () => {
    for (const [name, mark] of [
      ['ChatGPT', 'openai'], ['Claude', 'claude'], ['Codex', 'codex'], ['Antigravity', 'antigravity'], ['Grok Build', 'grok'], ['OpenCode', 'opencode'],
      ['Ollama', 'ollama'], ['LM Studio', 'lmstudio'], ['Devin', 'devin'], ['zoom.us', 'zoom'], ['draw.io', 'diagramsdotnet'], ['OBS', 'obsstudio'],
      ['Adobe Photoshop 2026', 'photoshop'], ['Microsoft Teams', 'microsoft'], ['DeepSeek Harness', 'deepseek'],
    ]) expect(app(name), name).toBe(mark);
  });

  it('knows every name the memory list gives a process itself', () => {
    const source = readFileSync(new URL('../../src-tauri/src/metrics/memory_processes.rs', import.meta.url), 'utf8');
    const own = source.slice(source.indexOf('fn normalize_process_name'), source.indexOf('fn installed_app_name'));
    const names = [...own.matchAll(/"([^"]+)"\.to_string\(\)/g)].map(([, name]) => name);
    expect(names).toContain('Node.js');
    // Terminal has its own icon on every Mac.
    expect(names.filter((name) => !app(name))).toEqual(['Terminal']);
    for (const [name, mark] of [['rustc', 'rust'], ['tsserver', 'typescript'], ['next-server', 'nextdotjs'], ['redis-server', 'redis'], ['python3.12', 'python']]) expect(app(name), name).toBe(mark);
  });

  it('puts the mark of whoever has one before a drawing of the place', () => {
    const inCaches = (name: string) => resolveToolLogo(['system.intensive.user_app_caches', name]);
    expect(inCaches('typescript')).toBe('typescript');
    expect(inCaches('GeoServices')).toBe('neati-apps');
    expect(inCaches('com.apple.DeviceCheck')).toBe('apple');
    expect(inCaches('macOS DeviceCheck')).toBe('apple');
    // A name with a dot can look like an id of the catalog.
    expect(resolveToolLogo(['zoom.us'])).toBe('zoom');
  });

  it('looks past an edition, a version and the legal form of a maker', () => {
    for (const [name, mark] of [
      ['Firefox Developer Edition', 'firefoxbrowser'], ['Google Chrome Canary', 'googlechrome'], ['Visual Studio Code - Insiders', 'vscode'], ['Slack (Code Cache)', 'slack'],
      ['python3.12', 'python'], ['Docker Inc', 'docker'], ['Google LLC', 'google'], ['Orca updater', null],
    ] as const) expect(app(name), name).toBe(mark);
    expect(resolveToolLogo(['python@3.14'])).toBe('python');
  });

  it('shows no mark of somebody else', () => {
    // Each of these begins with, or is, a word that names another product.
    for (const name of ['Hex', 'Hex Fiend', 'Copilot', 'Swift Quit', 'Flux', 'Spark', 'Spark Desktop', 'Gemini 2', 'Pi', 'Vault', 'Helium', 'Nano', 'Container', 'Editor']) {
      expect(app(name), name).toBeNull();
    }
    expect(app('Zed Attack Proxy')).toBe('zap');
    // In a sentence of neati's own the first word still counts.
    expect(resolveToolLogo(['Hex Cache'])).toBe('elixir');
  });

  it('keeps the Apple mark for what belongs to macOS and is no app', () => {
    expect(resolveToolLogo(['com.apple.parsecd', 'macOS parsecd'], true)).toBe('apple');
    expect(resolveToolLogo(['com.apple.dt.Xcode', 'Xcode'], true)).toBe('xcode');
    expect(resolveToolLogo(['com.example.paperboat', 'Paperboat'], true)).toBeNull();
    // Programs of macOS that have no icon and often lead the lists of memory and processor use.
    for (const name of ['WindowServer', 'kernel_task', 'mds_stores', 'com.apple.WebKit.WebContent']) expect(app(name), name).toBe('apple');
  });
});

describe('which picture a row shows (#643)', () => {
  it('puts an app\'s own icon first and a tool\'s mark first', () => {
    expect(chooseLogo(true, 'icon', 'mark')).toEqual({ icon: 'icon', mark: null });
    expect(chooseLogo(true, null, 'mark')).toEqual({ icon: null, mark: 'mark' });
    expect(chooseLogo(false, 'icon', 'mark')).toEqual({ icon: null, mark: 'mark' });
    expect(chooseLogo(false, 'icon', null)).toEqual({ icon: 'icon', mark: null });
  });

  it('waits instead of showing one picture and then another', () => {
    expect(chooseLogo(true, undefined, 'mark')).toEqual({ icon: undefined, mark: null });
    expect(chooseLogo(false, 'icon', undefined)).toEqual({ icon: null, mark: undefined });
    // Only these two nulls draw the letter.
    expect(chooseLogo(true, null, null)).toEqual(chooseLogo(false, null, null));
  });

  it('keeps the icons of apps out of the list of command line tools', () => {
    // Homebrew's `dash` is a shell, and Dash is an app.
    const page = readFileSync(new URL('../routes/dashboard/DeveloperToolsView.svelte', import.meta.url), 'utf8');
    expect(page).toContain('<ToolLogo names={[commandOf(tool)]} command ');
  });

  it('renders markup from the bundled files alone, and an icon only as an image', () => {
    const source = readFileSync(new URL('../lib/components/ToolLogo.svelte', import.meta.url), 'utf8');
    expect(source.match(/\{@html [^}]+\}/g)).toEqual(['{@html shown.mark.svg}']);
    expect(source).toContain('<img src={shown.icon}');
  });
});
