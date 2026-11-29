import { readdirSync, readFileSync, statSync } from 'node:fs';
import { join } from 'node:path';

const assetsDir = join(process.cwd(), 'dist', 'assets');
const cssFiles = readdirSync(assetsDir).filter((file) => file.endsWith('.css'));
if (cssFiles.length === 0) {
  throw new Error('Tailwind verification could not find a generated CSS asset');
}

const css = cssFiles.map((file) => readFileSync(join(assetsDir, file), 'utf8')).join('\n');
const required = [
  '.duration-fast',
  '.status-panel-warning',
  '.focus-visible\\:ring-2',
  '.bg-background',
  '.liquid-sidebar',
  '.overview-hero',
  '--background:',
  '--ring:',
];
const missing = required.filter((marker) => !css.includes(marker));
if (missing.length > 0) {
  throw new Error(`Tailwind production CSS is missing: ${missing.join(', ')}`);
}

console.log(`Verified Tailwind utilities in ${cssFiles.length} production CSS asset(s).`);

// Preview fixtures must stay in their own lazily loaded chunk (#432): the
// entry and view chunks the packaged app always loads carry no fixture data.
const scripts = readdirSync(assetsDir).filter((file) => file.endsWith('.js'));
const fixtureMarker = '/Users/preview/';
const fixtureChunks = scripts.filter((file) =>
  readFileSync(join(assetsDir, file), 'utf8').includes(fixtureMarker),
);
if (fixtureChunks.length === 0) {
  throw new Error('Preview fixture chunk is missing; the fixture marker may have changed');
}
const leaked = fixtureChunks.filter((file) => !/^mock-/.test(file));
if (leaked.length > 0) {
  throw new Error(`Preview fixtures leaked into always-loaded chunks: ${leaked.join(', ')}`);
}
console.log(`Verified preview fixtures stay in ${fixtureChunks.join(', ')}.`);

// Main-window views load on first use (#540): each view the registry imports
// lazily is its own chunk, so the first screen never parses the rest. A static
// import elsewhere would fold the view back into the dashboard chunk.
const registry = readFileSync(join(process.cwd(), 'src', 'routes', 'dashboard', 'dashboardViews.ts'), 'utf8');
const lazyViews = [...registry.matchAll(/import\('\.\/(\w+)\.svelte'\)/g)].map((match) => match[1]);
if (lazyViews.length === 0) {
  throw new Error('No lazily loaded dashboard views found; the registry format may have changed');
}
const missingViews = lazyViews.filter((view) => !scripts.some((file) => file.startsWith(`${view}-`)));
if (missingViews.length > 0) {
  throw new Error(`Dashboard views are not split into their own chunks: ${missingViews.join(', ')}`);
}
// Vite's own warning limit, enforced so a regression fails instead of warning.
const chunkLimit = 500 * 1024;
const oversized = scripts.filter((file) => statSync(join(assetsDir, file)).size > chunkLimit);
if (oversized.length > 0) {
  throw new Error(`JavaScript chunks exceed ${chunkLimit / 1024} KiB: ${oversized.join(', ')}`);
}
console.log(`Verified ${lazyViews.length} dashboard views load on first use and no chunk exceeds ${chunkLimit / 1024} KiB.`);
