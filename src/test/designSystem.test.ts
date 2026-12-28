import { readdirSync, readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { describe, expect, it } from 'vitest';

const srcRoot = fileURLToPath(new URL('../', import.meta.url));
const svelteFiles = readdirSync(srcRoot, { recursive: true })
  .filter((path): path is string => typeof path === 'string' && path.endsWith('.svelte'));

function hslToRgb(hue: number, saturation: number, lightness: number): [number, number, number] {
  const s = saturation / 100;
  const l = lightness / 100;
  const chroma = (1 - Math.abs(2 * l - 1)) * s;
  const segment = hue / 60;
  const second = chroma * (1 - Math.abs((segment % 2) - 1));
  const [red, green, blue] = segment < 1
    ? [chroma, second, 0]
    : segment < 2
      ? [second, chroma, 0]
      : segment < 3
        ? [0, chroma, second]
        : segment < 4
          ? [0, second, chroma]
          : segment < 5
            ? [second, 0, chroma]
            : [chroma, 0, second];
  const match = l - chroma / 2;
  return [red + match, green + match, blue + match];
}

function relativeLuminance([red, green, blue]: [number, number, number]): number {
  const linearize = (channel: number) =>
    channel <= 0.03928 ? channel / 12.92 : ((channel + 0.055) / 1.055) ** 2.4;
  return 0.2126 * linearize(red) + 0.7152 * linearize(green) + 0.0722 * linearize(blue);
}

function contrastRatio(first: [number, number, number], second: [number, number, number]): number {
  const firstLuminance = relativeLuminance(first);
  const secondLuminance = relativeLuminance(second);
  const lighter = Math.max(firstLuminance, secondLuminance);
  const darker = Math.min(firstLuminance, secondLuminance);
  return (lighter + 0.05) / (darker + 0.05);
}

function readHslTokens(css: string, selector: ':root' | '.dark'): Map<string, [number, number, number]> {
  const escapedSelector = selector.replace('.', '\\.');
  const block = css.match(new RegExp(`${escapedSelector}\\s*\\{([\\s\\S]*?)\\}`))?.[1];
  if (!block) throw new Error(`Missing ${selector} theme block`);

  return new Map(
    Array.from(block.matchAll(/--([a-z0-9-]+):\s*([\d.]+)\s+([\d.]+)%\s+([\d.]+)%/g), (match) => [
      match[1],
      [Number(match[2]), Number(match[3]), Number(match[4])] as [number, number, number],
    ])
  );
}

describe('design-system source contracts', () => {
  it('uses native body fonts, readable leading, and word-aware wrapping', () => {
    const css = readFileSync(`${srcRoot}/app.css`, 'utf8');
    expect(css).toContain('--font-sans: -apple-system, BlinkMacSystemFont');
    expect(css).toContain('--text-body--line-height: 1.25rem');
    expect(css).toContain('--text-meta--line-height: 1.1875rem');
    expect(css).toContain('word-break: keep-all');
    expect(css).toContain('overflow-wrap: anywhere');
    expect(css).not.toContain('@font-face');
    const header = readFileSync(`${srcRoot}/lib/components/CrewHead.svelte`, 'utf8');
    expect(header).toContain('max-w-prose text-body');
  });
  it('uses semantic colors instead of raw status palette utilities', () => {
    const violations = svelteFiles.filter((path) =>
      /(?:emerald|amber|rose|red)-(?:300|400|500|600)/.test(
        readFileSync(`${srcRoot}/${path}`, 'utf8')
      )
    );

    expect(violations).toEqual([]);
  });

  it('uses named micro type steps instead of arbitrary 9–11px utilities', () => {
    const violations = svelteFiles.filter((path) =>
      /text-\[(?:9|10|11)px\]/.test(readFileSync(`${srcRoot}/${path}`, 'utf8'))
    );

    expect(violations).toEqual([]);
  });

  it('uses the CSS-first Tailwind v4 entrypoint and Vite integration', () => {
    const css = readFileSync(`${srcRoot}/app.css`, 'utf8');
    const vite = readFileSync(`${srcRoot}/../vite.config.ts`, 'utf8');
    expect(css).toContain('@import "tailwindcss" source(none);');
    expect(css).toContain('@source "../index.html";');
    expect(css).toContain('@source "./**/*.{svelte,js,ts}";');
    expect(css).not.toContain('@tailwind base;');
    expect(css).not.toContain('@tailwind components;');
    expect(css).not.toContain('@tailwind utilities;');
    expect(vite).toContain("from '@tailwindcss/vite'");
    expect(vite).toContain('tailwindcss()');
  });

  it('keeps Windows and Korean font fallbacks with a stable scrollbar gutter', () => {
    const css = readFileSync(`${srcRoot}/app.css`, 'utf8');
    const sansStack = css.match(/--font-sans:([^;]+);/)?.[1] ?? '';
    const monoStack = css.match(/--font-mono:([^;]+);/)?.[1] ?? '';

    expect(sansStack).toContain('"Segoe UI"');
    for (const koreanFallback of ['"Apple SD Gothic Neo"', '"Malgun Gothic"', '"Noto Sans KR"']) {
      expect(sansStack).toContain(koreanFallback);
      expect(monoStack).toContain(koreanFallback);
    }
    // WebView2 classic scrollbars consume layout width; without a reserved
    // gutter a scrolling column shifts by the scrollbar width on Windows.
    expect(css).toContain('scrollbar-gutter: stable');
  });

  it('keeps every surface and control in ink and paper, while success stays semantic (#579)', () => {
    const css = readFileSync(`${srcRoot}/app.css`, 'utf8');
    for (const selector of [':root', '.dark'] as const) {
      const tokens = readHslTokens(css, selector);
      const token = (name: string) => {
        const value = tokens.get(name);
        if (!value) throw new Error(`Missing ${selector} --${name} token`);
        return value;
      };
      // Ink and paper: no action, control or surface carries a hue of its own.
      for (const role of ['background', 'foreground', 'primary', 'action', 'control', 'ai', 'ring']) {
        expect(token(role)[1], `${selector} --${role} must stay near neutral`).toBeLessThanOrEqual(16);
      }
      expect(token('success')[0]).toBeGreaterThan(100);
      expect(token('success')[0]).toBeLessThan(180);
    }
    // Colour belongs to the crew, tool logos and states: no retired ramp or gradient gauge.
    expect(css).not.toMatch(/--(?:data-\d|meter-)/);
  });

  it('meets role-based text, action, and focus contrast in both themes', () => {
    const css = readFileSync(`${srcRoot}/app.css`, 'utf8');
    expect(css).toContain('@custom-variant dark');

    for (const selector of [':root', '.dark'] as const) {
      const tokens = readHslTokens(css, selector);
      const contrastFor = (foregroundName: string, surfaceName: string) => {
        const foregroundToken = tokens.get(foregroundName);
        const surfaceToken = tokens.get(surfaceName);
        if (!foregroundToken) throw new Error(`Missing ${selector} --${foregroundName} token`);
        if (!surfaceToken) throw new Error(`Missing ${selector} --${surfaceName} token`);
        return contrastRatio(hslToRgb(...foregroundToken), hslToRgb(...surfaceToken));
      };

      for (const surfaceName of ['background', 'card']) {
        expect(contrastFor('foreground', surfaceName)).toBeGreaterThanOrEqual(4.5);
        expect(contrastFor('muted-foreground', surfaceName)).toBeGreaterThanOrEqual(4.5);
        expect(contrastFor('ring', surfaceName)).toBeGreaterThanOrEqual(3);
      }
      expect(contrastFor('primary-foreground', 'primary')).toBeGreaterThanOrEqual(4.5);
      expect(contrastFor('action-foreground', 'action')).toBeGreaterThanOrEqual(4.5);
      // Gauge ticks: filled ink reads against the page. Amber always comes with its reading in ink.
      expect(contrastFor('foreground', 'background'), `${selector} filled tick`).toBeGreaterThanOrEqual(3);
      // The switch track carries its state by position and marker as well as by colour.
      expect(contrastFor('switch', 'card'), `${selector} switched-on track`).toBeGreaterThanOrEqual(3);
      expect(contrastFor('ai', 'card')).toBeGreaterThanOrEqual(4.5);
      for (const surfaceName of ['background', 'card']) {
        expect(contrastFor('success', surfaceName), `${selector} success status text`).toBeGreaterThanOrEqual(4.5);
        const success = hslToRgb(...tokens.get('success')!);
        const surface = hslToRgb(...tokens.get(surfaceName)!);
        const badgeSurface = surface.map((channel, i) => .9 * channel + .1 * success[i]) as [number, number, number];
        expect(contrastRatio(success, badgeSurface), `${selector} success badge text`).toBeGreaterThanOrEqual(4.5);
      }
      // Checked controls use ink, not success green (#521).
      expect(contrastFor('control-foreground', 'control'), `${selector} checked control mark`).toBeGreaterThanOrEqual(4.5);
      for (const surfaceName of ['background', 'card']) {
        expect(contrastFor('control', surfaceName), `${selector} checked control against ${surfaceName}`).toBeGreaterThanOrEqual(3);
      }
      expect(contrastFor('muted-foreground', 'secondary'), `${selector} unchecked switch marker`).toBeGreaterThanOrEqual(3);
      expect(contrastFor('border-strong', 'card')).toBeGreaterThanOrEqual(3);
    }
  });

  it('keeps frosted panel text readable over black and white backdrops', () => {
    const css = readFileSync(`${srcRoot}/app.css`, 'utf8');
    for (const selector of [':root', '.dark'] as const) {
      const tokens = readHslTokens(css, selector);
      const block = css.match(new RegExp(`${selector.replace('.', '\\.')}\\s*\\{([\\s\\S]*?)\\}`))?.[1] ?? '';
      const opacity = Number(block.match(/--glass-opacity:\s*([\d.]+)/)?.[1]);
      expect(opacity).toBeGreaterThan(0);
      expect(opacity).toBeLessThan(1);
      const surface = hslToRgb(...tokens.get('glass-surface')!);
      for (const backdrop of [0, 1]) {
        const composite = surface.map(channel => channel * opacity + backdrop * (1 - opacity)) as [number, number, number];
        for (const role of ['foreground', 'glass-muted']) {
          expect(contrastRatio(hslToRgb(...tokens.get(role)!), composite), `${selector} ${role} over ${backdrop}`).toBeGreaterThanOrEqual(4.5);
        }
      }
    }
  });

  it('preserves the approved native tint and reduced-transparency override for both windows', () => {
    const css = readFileSync(`${srcRoot}/app.css`, 'utf8').replace(/\/\*[\s\S]*?\*\//g, '');
    const rules = Array.from(css.matchAll(/([^{}]+)\{([^{}]*)\}/g), match => ({
      selectors: match[1].trim().split(',').map(selector => selector.trim()),
      declarations: match[2],
    }));
    for (const selector of [
      ".native-liquid-glass .quick-liquid-shell[data-material='native']",
      '.native-liquid-glass.native-material-window .liquid-sidebar',
    ]) {
      const matching = rules.filter(rule => rule.selectors.includes(selector));
      expect(matching[0]?.declarations).toContain('background-color: hsl(var(--glass-surface) / 0.18)');
      expect(matching.at(-1)?.declarations).toContain('background: hsl(var(--secondary))');
    }
    for (const selector of [
      ".native-liquid-glass.dark .quick-liquid-shell[data-material='native']",
      '.native-liquid-glass.native-material-window.dark .liquid-sidebar',
    ]) {
      const matching = rules.filter(rule => rule.selectors.includes(selector));
      expect(matching[0]?.declarations).toContain('background-color: hsl(var(--glass-surface) / 0.55)');
      expect(matching.at(-1)?.declarations).toContain('background: hsl(var(--secondary))');
    }
  });
});

describe('shared primitive adoption (#430)', () => {
  const read = (path: string) => readFileSync(`${srcRoot}/${path}`, 'utf8');
  const productFiles = svelteFiles.filter((path) => !path.startsWith('test/'));

  it('renders every modal through the shared Dialog primitive', () => {
    const owner = 'lib/components/Dialog.svelte';
    const violations = productFiles.filter((path) => path !== owner && /<dialog[\s>]/.test(read(path)));
    expect(violations).toEqual([]);
    expect(read(owner)).toContain('use:modalDialog');
  });
});

describe('status surface recipes (#430)', () => {
  const read = (path: string) => readFileSync(`${srcRoot}/${path}`, 'utf8');
  const productFiles = svelteFiles.filter((path) => !path.startsWith('test/'));
  it('uses one status-panel or status-chip recipe instead of hand-built tone pairs', () => {
    const pair = /(?<![\w:-])(?:border-(warning|destructive|success|ai)\/\d+ bg-\1\/\d+|bg-(warning|destructive|success|ai)\/\d+ border-\2\/\d+)(?![\w/])/;
    expect(productFiles.filter((path) => pair.test(read(path)))).toEqual([]);
  });
  it('keeps one name per tone in Badge and InlineNotice', () => {
    expect(read('lib/components/Badge.svelte')).not.toMatch(/\bdanger\b/);
    expect(read('lib/components/InlineNotice.svelte')).not.toMatch(/["']error["']/);
  });
});

describe('motion tokens (#430)', () => {
  const read = (path: string) => readFileSync(`${srcRoot}/${path}`, 'utf8');
  it('uses duration and easing tokens instead of literal transition values', () => {
    const literal = /(?<![\w-])(?:duration-\d+|ease-\[)/;
    expect(svelteFiles.filter((path) => !path.startsWith('test/') && literal.test(read(path)))).toEqual([]);
  });
});

describe('Button, focus and Card primitives (#430)', () => {
  const read = (path: string) => readFileSync(`${srcRoot}/${path}`, 'utf8');
  it('keeps Button sizes distinct and forwards native attributes', () => {
    const button = read('lib/components/Button.svelte');
    // No breakpoint decides a control's size.
    expect(button).not.toMatch(/\blg:[a-z[]/);
    expect(button).toContain('{...rest}');
    expect(button).toContain('cn(');
  });
  it('uses one focus recipe instead of the retired .focus-ring helper', () => {
    expect(read('app.css')).not.toContain('.focus-ring');
    expect(svelteFiles.filter((path) => /(?<![\w:-])focus-ring(?![\w-])/.test(read(path)))).toEqual([]);
  });
  it('keeps Card a static surface without click handling', () => {
    const card = read('lib/components/Card.svelte');
    expect(card).not.toContain('onclick');
    expect(card).not.toContain('svelte-ignore');
  });
});

describe('app.css structure (#430)', () => {
  const css = readFileSync(`${srcRoot}/app.css`, 'utf8').replace(/\/\*[\s\S]*?\*\//g, '');
  it('defines each single-selector rule once per media or container context', () => {
    const stack: string[] = [];
    const counts = new Map<string, number>();
    let buffer = '';
    for (const char of css) {
      if (char === '{') { stack.push(buffer.trim()); buffer = ''; continue; }
      if (char === '}') {
        const header = stack.pop() ?? '';
        const inKeyframes = stack.some((entry) => entry.startsWith('@keyframes'));
        if (header && !inKeyframes && !header.startsWith('@') && !header.includes(',')) {
          const context = stack.filter((entry) => /^@(media|container|supports)/.test(entry)).join(' | ');
          const key = `${context} :: ${header}`;
          counts.set(key, (counts.get(key) ?? 0) + 1);
        }
        buffer = '';
        continue;
      }
      buffer += char;
    }
    expect([...counts].filter(([, count]) => count > 1).map(([key]) => key)).toEqual([]);
  });
  it('carries no unused theme tokens', () => {
    expect(css).not.toMatch(/--(?:popover|input|radius):/);
    expect(css).not.toMatch(/--color-(?:popover|input)\b/);
  });
});

describe('motion vocabulary (#568)', () => {
  it('uses the shared enter utilities instead of loops or script transitions', () => {
    const banned = /animate-(?:ping|pulse|bounce|spin)|svelte\/transition/;
    const violations = svelteFiles.filter((path) =>
      !path.startsWith('test/') && banned.test(readFileSync(`${srcRoot}/${path}`, 'utf8'))
    );
    expect(violations).toEqual([]);
  });
  it('fills no enter animation forwards, which would trap fixed descendants', () => {
    const css = readFileSync(`${srcRoot}/app.css`, 'utf8');
    const uses = css.match(/animation: enter-[^;]+;/g) ?? [];
    expect(uses.length).toBeGreaterThan(5);
    expect(uses.filter((rule) => !rule.endsWith('backwards;'))).toEqual([]);
  });
});

describe('typography scale (#430)', () => {
  it('uses only the named type steps from DESIGN.md', () => {
    const offScale = /(?<![\w-])(?:[a-z]+:)?text-(?:xs|base|lg|xl|[2-9]xl)(?![\w-])/;
    const violations = svelteFiles.filter((path) =>
      !path.startsWith('test/') && offScale.test(readFileSync(`${srcRoot}/${path}`, 'utf8'))
    );
    expect(violations).toEqual([]);
  });

  it('keeps to two light weights', () => {
    const heavy = /(?<![\w-])font-(?:semibold|bold|extrabold|black)(?![\w-])/;
    const violations = svelteFiles.filter((path) =>
      !path.startsWith('test/') && heavy.test(readFileSync(`${srcRoot}/${path}`, 'utf8'))
    );
    expect(violations).toEqual([]);
  });
});
