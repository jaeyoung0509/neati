/**
 * Real marks for the tools neati names (#579). The artwork is one bundled JSON
 * file, loaded on first use; nothing is fetched at runtime. A name without a
 * mark gets a tile in a stable colour of its own with its first letter.
 * Sources and licences: `docs/design/tool-logos.md`.
 */
type LogoRecord = readonly [name: string, hex: string, art: string];

export interface ToolLogoArt {
  name: string;
  /** `null` when the mark brings its own colours in `svg`. */
  path: string | null;
  svg: string | null;
  /** The brand colour, or null when it would vanish on that page. */
  light: string | null;
  dark: string | null;
}

let logos: Readonly<Record<string, LogoRecord>> | null = null;
let loading: Promise<void> | null = null;

export function toolLogosReady(): boolean {
  return logos !== null;
}

export function loadToolLogos(): Promise<void> {
  loading ??= import('../assets/logos/toolLogos.json').then(
    (module) => { logos = module.default as unknown as Record<string, LogoRecord>; },
    // Every tile falls back to its letter; the next page tries again.
    () => { loading = null; },
  );
  return loading;
}

/** Spellings neati, its catalog and its data use for a mark's own key. */
export const ALIASES: Readonly<Record<string, string>> = {
  '1password': 'onepw', 'claude-code': 'claudecode', anthropic: 'claude', 'anthropic-api': 'claude', 'openai-api': 'openai', chatgpt: 'openai',
  'codex-cli': 'codex', 'gemini-cli': 'gemini', copilot: 'githubcopilot', 'github-copilot': 'githubcopilot', 'cursor-agent': 'cursor',
  'grok-build': 'grok', xai: 'grok', 'xai-api': 'grok', 'grok-api': 'grok', 'lm-studio': 'lmstudio', 'hugging-face': 'huggingface', 'huggingface-hub': 'huggingface',
  cargo: 'rust', rustup: 'rust', m2: 'apachemaven', maven: 'apachemaven', sbt: 'scala', chrome: 'googlechrome', chromium: 'googlechrome',
  'chrome-devtools': 'googlechrome', 'google-updater': 'googlechrome', 'google-chrome': 'googlechrome', firefox: 'firefoxbrowser', pip: 'pypi', pyenv: 'python', pyinstaller: 'python',
  mypy: 'python', precommit: 'python', tox: 'python', nox: 'python', venv: 'python', conda: 'anaconda', miniconda: 'anaconda', node: 'nodedotjs', nodejs: 'nodedotjs', 'node-gyp': 'nodedotjs',
  'node-compile-temp': 'nodedotjs', corepack: 'nodedotjs', 'node-modules': 'npm', github: 'github', 'github-cli': 'github', gh: 'github', 'oh-my-zsh': 'zsh', 'visual-studio-code': 'vscode', 'vs-code': 'vscode',
  editor: 'vscode', code: 'vscode', vscode: 'vscode', swiftpm: 'swift', clang: 'c', 'android-studio': 'androidstudio', hex: 'elixir', opam: 'ocaml', nuget: 'dotnet', net: 'dotnet',
  k8s: 'kubernetes', colima: 'docker', orbstack: 'docker', 'docker-desktop': 'docker', container: 'docker', zed: 'zedindustries', torchinductor: 'pytorch', next: 'nextdotjs', 'next-js': 'nextdotjs',
  sveltekit: 'svelte', 'svelte-kit': 'svelte', vue: 'vuedotjs', java: 'openjdk', jdk: 'openjdk', postgres: 'postgresql', postgresql: 'postgresql', turbo: 'turborepo', rollup: 'rollupdotjs',
  unreal: 'unrealengine', godot: 'godotengine', stack: 'haskell', cabal: 'haskell', cloudkit: 'apple', darwin: 'apple', helpd: 'apple', podcasts: 'apple', messages: 'apple', mail: 'apple', tmp: 'gnubash', shell: 'gnubash',
  'xcode-device-support': 'xcode', 'xcode-macos-device-support': 'xcode', 'xcode-tvos-device-support': 'xcode', 'xcode-visionos-device-support': 'xcode', 'xcode-watchos-device-support': 'xcode',
  jetbrains: 'jetbrains', ide: 'jetbrains', iterm: 'iterm2', ghidra: 'openjdk', telegram: 'telegram', ruby: 'ruby', bundler: 'rubygems', gem: 'rubygems', go: 'go', golang: 'go', cplusplus: 'cplusplus',
};

function keyOf(raw: string): string {
  return raw.trim().toLowerCase().replace(/^\./, '').replace(/[\s_./]+/g, '-');
}

function lookup(raw: string): string | null {
  if (!logos) return null;
  const key = keyOf(raw);
  if (!key) return null;
  for (const candidate of [ALIASES[key], key, key.replaceAll('-', '')]) {
    if (candidate && Object.hasOwn(logos, candidate)) return candidate;
  }
  return null;
}

/**
 * Finds the mark for any of the names given, most telling first. A name is a
 * catalog id (`dev.cargo.registry.cache`), a tool name or a sentence that
 * starts with one (`Homebrew downloads`).
 */
export function resolveToolLogo(names: readonly (string | null | undefined)[]): string | null {
  for (const name of names) {
    if (!name) continue;
    if (/^[a-z_]+(\.[a-z0-9_]+)+$/.test(name)) {
      const segments = name.split('.').slice(1);
      for (const segment of segments) {
        const found = lookup(segment) ?? lookup(segment.split('_')[0]);
        if (found) return found;
      }
      continue;
    }
    const whole = lookup(name);
    if (whole) return whole;
    const words = name.trim().split(/[\s·:(/]+/).filter(Boolean);
    for (const count of [3, 2, 1]) {
      const found = words.length > count ? lookup(words.slice(0, count).join(' ')) : null;
      if (found) return found;
    }
  }
  return null;
}

function luminance(hex: string): number {
  const value = Number.parseInt(hex.replace('#', ''), 16);
  return (0.3 * (value >> 16) + 0.59 * ((value >> 8) & 255) + 0.11 * (value & 255)) / 255;
}

export function toolLogoArt(key: string): ToolLogoArt | null {
  const record = logos && Object.hasOwn(logos, key) ? logos[key] : null;
  if (!record) return null;
  const [name, hex, art] = record;
  if (art.startsWith('<svg')) return { name, path: null, svg: art, light: null, dark: null };
  const color = hex.startsWith('#') ? hex : `#${hex}`;
  const lum = luminance(color);
  return { name, path: art, svg: null, light: lum > 0.82 ? null : color, dark: lum < 0.3 ? null : color };
}

/** The same name always gets the same hue. */
export function toolHue(name: string): number {
  return [...name].reduce((sum, letter) => (sum * 31 + letter.charCodeAt(0)) >>> 0, 7) % 360;
}
