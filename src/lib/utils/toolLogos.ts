/**
 * Real marks for the tools and apps neati names (#579, #643). The artwork is
 * two bundled JSON files, and nothing is fetched at runtime: the first loads
 * with the first logo on a page, the second only for a name the first does not
 * have. Sources and licences: `docs/design/tool-logos.md`.
 */
type LogoRecord = readonly [name: string, hex: string, art: string];
type Marks = Readonly<Record<string, LogoRecord>>;

export interface ToolLogoArt {
  name: string;
  /** `null` when the mark brings its own colours in `svg`. */
  path: string | null;
  svg: string | null;
  /** The brand colour, or null when it would vanish on that page. */
  light: string | null;
  dark: string | null;
}

/** The names a logo is looked up by, most telling first. */
export type LogoNames = readonly (string | null | undefined)[];

let logos: Marks | null = null;
let more: { readonly marks: Marks; readonly names: Readonly<Record<string, string>> } | null = null;
let loading: Promise<void> | null = null;
let loadingMore: Promise<void> | null = null;

export function toolLogosReady(): boolean {
  return logos !== null;
}

export function moreToolLogosReady(): boolean {
  return more !== null;
}

export function loadToolLogos(): Promise<void> {
  loading ??= import('../assets/logos/toolLogos.json').then(
    (module) => { logos = module.default as unknown as Marks; },
    // Every tile falls back to its letter; the next page tries again.
    () => { loading = null; },
  );
  return loading;
}

export function loadMoreToolLogos(): Promise<void> {
  loadingMore ??= import('../assets/logos/moreToolLogos.json').then(
    (module) => { more = module.default as unknown as typeof more; },
    () => { loadingMore = null; },
  );
  return loadingMore;
}

/** Spellings neati, its catalog and its data use for a mark's own key. */
export const ALIASES: Readonly<Record<string, string>> = {
  '1password': 'onepw', 'claude-code': 'claudecode', anthropic: 'claude', 'anthropic-api': 'claude', 'openai-api': 'openai', chatgpt: 'openai',
  'codex-cli': 'codex', 'gemini-cli': 'gemini', copilot: 'githubcopilot', 'github-copilot': 'githubcopilot', 'cursor-agent': 'cursor',
  'grok-build': 'grok', xai: 'grok', 'xai-api': 'grok', 'grok-api': 'grok', 'lm-studio': 'lmstudio', 'ollama-server': 'ollama', agy: 'antigravity', 'hugging-face': 'huggingface', 'huggingface-hub': 'huggingface',
  cargo: 'rust', rustup: 'rust', m2: 'apachemaven', maven: 'apachemaven', sbt: 'scala', chrome: 'googlechrome', chromium: 'googlechrome',
  'chrome-devtools': 'googlechrome', 'google-updater': 'googlechrome', 'google-chrome': 'googlechrome', firefox: 'firefoxbrowser', pip: 'pypi', pyenv: 'python', pyinstaller: 'python',
  mypy: 'python', tox: 'python', nox: 'python', venv: 'python', conda: 'anaconda', miniconda: 'anaconda', node: 'nodedotjs', nodejs: 'nodedotjs', 'node-js': 'nodedotjs', 'node-gyp': 'nodedotjs',
  'node-compile-temp': 'nodedotjs', corepack: 'nodedotjs', 'node-modules': 'npm', github: 'github', 'github-cli': 'github', gh: 'github', 'oh-my-zsh': 'zsh', 'visual-studio-code': 'vscode', 'vs-code': 'vscode',
  editor: 'vscode', code: 'vscode', vscode: 'vscode', swiftpm: 'swift', clang: 'c', 'android-studio': 'androidstudio', hex: 'elixir', opam: 'ocaml', nuget: 'dotnet', net: 'dotnet',
  k8s: 'kubernetes', colima: 'docker', orbstack: 'docker', 'docker-desktop': 'docker', container: 'docker', zed: 'zedindustries', torchinductor: 'pytorch', next: 'nextdotjs', 'next-js': 'nextdotjs',
  sveltekit: 'svelte', 'svelte-kit': 'svelte', vue: 'vuedotjs', java: 'openjdk', jdk: 'openjdk', postgres: 'postgresql', postgresql: 'postgresql', turbo: 'turborepo', rollup: 'rollupdotjs',
  unreal: 'unrealengine', godot: 'godotengine', bloop: 'scala', metals: 'scala', stack: 'haskell', cabal: 'haskell', cloudkit: 'apple', darwin: 'apple', helpd: 'apple', podcasts: 'apple', messages: 'apple', mail: 'apple', tmp: 'gnubash', shell: 'gnubash',
  'xcode-device-support': 'xcode', 'xcode-macos-device-support': 'xcode', 'xcode-tvos-device-support': 'xcode', 'xcode-visionos-device-support': 'xcode', 'xcode-watchos-device-support': 'xcode',
  jetbrains: 'jetbrains', ide: 'jetbrains', iterm: 'iterm2', ghidra: 'openjdk', telegram: 'telegram', ruby: 'ruby', bundler: 'rubygems', gem: 'rubygems', go: 'go', golang: 'go', cplusplus: 'cplusplus',
  composer: 'php', emacs: 'gnuemacs', obs: 'obsstudio', vlc: 'vlcmediaplayer', 'vlc-media-player': 'vlcmediaplayer', comfy: 'comfyui', pgadmin: 'postgresql', 'unity-hub': 'unity', 'jetbrains-toolbox': 'jetbrains',
  'mongodb-compass': 'mongodb', 'mysql-workbench': 'mysql', 'notion-calendar': 'notion', 'zoom-workplace': 'zoom', 'zoom-us': 'zoom',
  // What belongs to no one app. The drawings are neati's own.
  'macos-system-caches': 'apple', 'device-backups': 'apple', 'darwin-user-cache': 'apple', suggestions: 'apple', help: 'apple', 'simulator-devices': 'xcode',
  'user-app-caches': 'neati-apps', 'app-support-cache-segments': 'neati-apps', 'app-support-partition-cache-segments': 'neati-apps', 'containers-caches': 'neati-apps', 'group-containers-caches': 'neati-apps',
  'application-gpu-caches': 'neati-apps', 'application-logs': 'neati-report', 'crash-reports': 'neati-report', 'saved-application-state': 'neati-window', trash: 'neati-trash', 'recycle-bin': 'neati-trash',
  downloads: 'neati-download', updater: 'neati-download', 'developer-temp': 'neati-folder', temp: 'neati-folder',
};

/** Words that stand for a tool in neati's own sentences and for something else, or for several things, as an app. */
const NOT_AN_APP = new Set([
  'container', 'copilot', 'editor', 'flux', 'gemini-2', 'help', 'hex', 'ide', 'net', 'next', 'nomad', 'pi', 'shell', 'stack', 'task', 'temp', 'tmp', 'updater', 'vault',
]);

/** How neati's own drawings are called. They say what kind of place it is, and nobody's name. */
const DRAWING = 'neati-';

/** What belongs to macOS and is no app of its own. */
const OF_MACOS = /(?:^|\.)com\.apple\.|^macOS /i;

/** What may follow the name of an app or its maker without making it another one. */
const EDITION = /^(?:v?\d[\d.]*|alpha|app|beta|browser|canary|ce|client|community|desktop|dev|developer|eap|edition|enterprise|esr|for|helper|ide|insiders|lite|lts|mac|macos|nightly|preview|pro|professional|stable|ultimate|updater|(?:co|corp|corporation|gmbh|inc|llc|ltd)[.,]*)$/i;

function keyOf(raw: string): string {
  return raw.trim().toLowerCase().replace(/^\./, '').replace(/[\s_./]+/g, '-');
}

function lookup(raw: string): string | null {
  const key = keyOf(raw);
  if (!logos || !key) return null;
  for (const candidate of [ALIASES[key], key, key.replaceAll('-', '')]) {
    if (candidate && Object.hasOwn(logos, candidate)) return candidate;
  }
  return null;
}

/** The second file is asked with letters and digits alone: "draw.io" is `drawio`. Its names may mean a mark of the first. */
function lookupMore(raw: string): string | null {
  const key = raw.toLowerCase().replace(/[^\p{L}\p{N}]+/gu, '');
  if (!more || !key) return null;
  if (Object.hasOwn(more.names, key)) return more.names[key];
  return Object.hasOwn(more.marks, key) ? key : null;
}

/** "Firefox Developer Edition", "Slack (Code Cache)" and "python3.12" by the app alone. */
function withoutEdition(name: string): string {
  const words = name.replace(/\s*\([^()]*\)\s*$/, '').replace(/@[\w.]+$/, '').split(/[\s–-]+/).filter(Boolean);
  while (words.length > 1 && EDITION.test(words[words.length - 1])) words.pop();
  return words.join(' ').replace(/(?<=\p{L}{3})\d[\d.]*$/u, '');
}

/** A name that has to match whole, but for its edition. "Zed Attack Proxy" is not Zed. */
function whole(name: string, app: boolean, find: (raw: string) => string | null): string | null {
  const ways = [name, withoutEdition(name)];
  return app && ways.some((way) => NOT_AN_APP.has(keyOf(way))) ? null : first(ways, find);
}

/** The parts of a catalog id (`dev.cargo.registry.cache`) that can name a tool, or null for any other name. */
function catalogParts(name: string): string[] | null {
  if (!/^[a-z_]+(\.[a-z0-9_]+)+$/.test(name)) return null;
  // A last `.windows` or `.macos` says where, not whose.
  return name.replace(/\.(?:windows|macos)$/, '').split('.').slice(1).flatMap((segment) => [segment, segment.split('_')[0]]);
}

function first<T>(values: readonly T[], find: (value: T) => string | null): string | null {
  for (const value of values) {
    const found = find(value);
    if (found) return found;
  }
  return null;
}

/** A tool's name, its catalog id, or a sentence that starts with it (`Homebrew downloads`). */
function toolMark(name: string): string | null {
  const words = name.trim().split(/[\s·:(/]+/).filter(Boolean);
  return first(catalogParts(name) ?? [], lookup)
    ?? lookup(name)
    ?? first([3, 2, 1], (count) => (words.length > count ? lookup(words.slice(0, count).join(' ')) : null))
    ?? lookup(withoutEdition(name))
    ?? (OF_MACOS.test(name) ? 'apple' : null);
}

/**
 * Finds the mark for any of the names given, most telling first. `null` when
 * there is none, `undefined` while only a file that is not loaded can tell.
 * The names of an `app` match only whole.
 */
export function resolveToolLogo(names: LogoNames, app = false): string | null | undefined {
  if (!logos) return undefined;
  const given = names.filter((name) => !!name) as string[];
  const marks = given.map((name) => (app ? whole(name, app, lookup) : toolMark(name))).filter((mark) => mark !== null);
  // Whoever has a mark of their own comes before a drawing of the place.
  const found = marks.find((mark) => !mark.startsWith(DRAWING)) ?? marks[0];
  if (found) return found;
  if (!more) return undefined;
  return first(given, (name) => first((app ? null : catalogParts(name)) ?? [], lookupMore) ?? whole(name, app, lookupMore))
    ?? (app && given.some((name) => OF_MACOS.test(name)) ? 'apple' : null);
}

function luminance(hex: string): number {
  const value = Number.parseInt(hex.replace('#', ''), 16);
  return (0.3 * (value >> 16) + 0.59 * ((value >> 8) & 255) + 0.11 * (value & 255)) / 255;
}

export function toolLogoArt(key: string): ToolLogoArt | null {
  const record = [logos, more?.marks].find((marks) => marks && Object.hasOwn(marks, key))?.[key];
  if (!record) return null;
  const [name, hex, art] = record;
  if (art.startsWith('<svg')) return { name, path: null, svg: art, light: null, dark: null };
  const color = hex.startsWith('#') ? hex : `#${hex}`;
  const lum = luminance(color);
  return { name, path: art, svg: null, light: lum > 0.82 ? null : color, dark: lum < 0.3 ? null : color };
}

/**
 * Which picture a row shows: an app's own icon before its mark, a tool's mark
 * before an icon, and its first letter when both are `null`. `undefined` is
 * what nobody knows yet. Nothing is drawn for it, so that no row changes its
 * picture a moment later.
 */
export function chooseLogo<Mark>(app: boolean, icon: string | null | undefined, mark: Mark | null | undefined) {
  return app ? { icon, mark: icon === null ? mark : null } : { icon: mark === null ? icon : null, mark };
}

/** The same name always gets the same hue. */
export function toolHue(name: string): number {
  return [...name].reduce((sum, letter) => (sum * 31 + letter.charCodeAt(0)) >>> 0, 7) % 360;
}
