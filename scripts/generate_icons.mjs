#!/usr/bin/env node
/** Generate neati's own icon family. Third-party brand assets are not inputs. */
import { spawnSync } from 'node:child_process';
import { mkdtempSync, readFileSync, writeFileSync, mkdirSync, readdirSync, rmSync, existsSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = fileURLToPath(new URL('../', import.meta.url));
const check = process.argv.includes('--check');
// Two masters: the clay n baked by design/crew/bake.mjs, and its flat outline
// for the monochrome menu-bar template.
const clay = `data:image/png;base64,${readFileSync(join(root, 'src-tauri/icons/neati-clay.png')).toString('base64')}`;
const outline = readFileSync(join(root, 'src-tauri/icons/neati-mark.svg'), 'utf8').match(/<path\b[^>]*\/>/g);
if (outline?.length !== 1 || !outline[0].includes('fill="#000"')) throw new Error('The neati outline must be one black filled path.');

const palette = { top: '#fffdf8', bottom: '#f1ede4', edge: '#e4dfd4', shadow: '#2a2622' };
const svg = (size, content, viewBox = `0 0 ${size} ${size}`) =>
  `<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="${size}" height="${size}" viewBox="${viewBox}">\n${content}\n</svg>\n`;
const gradient = '<linearGradient id="tile" x1="0" y1="0" x2="0" y2="1">' +
  `<stop stop-color="${palette.top}"/><stop offset="1" stop-color="${palette.bottom}"/></linearGradient>`;
const mark = (x, y, size) => `<image x="${x}" y="${y}" width="${size}" height="${size}" xlink:href="${clay}"/>`;
const app = svg(1024, `<defs>${gradient}
    <filter id="shadow" x="32" y="48" width="960" height="944" filterUnits="userSpaceOnUse">
      <feDropShadow dx="0" dy="14" stdDeviation="16" flood-color="${palette.shadow}" flood-opacity=".2"/>
    </filter></defs>
  <rect x="96" y="96" width="832" height="832" rx="188" fill="url(#tile)" stroke="${palette.edge}" stroke-width="2" filter="url(#shadow)"/>
  ${mark(142, 142, 740)}`);
// Compact artwork omits the app bundle's outer padding and drop shadow.
const compact = svg(512, `<defs>${gradient}</defs>
  <rect x="6" y="6" width="500" height="500" rx="118" fill="url(#tile)" stroke="${palette.edge}" stroke-width="4"/>
  ${mark(18, 18, 476)}`);
const bare = svg(512, mark(0, 0, 512));
const tray = svg(44, outline[0], '7 5 52 56');
const temp = mkdtempSync(join(tmpdir(), 'neati-icons-'));
const generated = new Map();
const add = (relative, content) => generated.set(relative, Buffer.from(content));

// The ICNS encoder emits its size records from an unordered map. Sort records
// without changing their image payloads so regeneration has stable bytes.
function canonicalIcns(bytes) {
  const records = [];
  for (let offset = 8; offset < bytes.length;) {
    const length = bytes.readUInt32BE(offset + 4);
    if (length < 8 || offset + length > bytes.length) throw new Error('Invalid ICNS record');
    records.push(bytes.subarray(offset, offset + length));
    offset += length;
  }
  records.sort((first, second) => Buffer.compare(first.subarray(0, 4), second.subarray(0, 4)));
  return Buffer.concat([bytes.subarray(0, 8), ...records]);
}

function runIcon(input, output, sizes = []) {
  const cli = resolve(root, 'node_modules/@tauri-apps/cli/tauri.js');
  const args = [cli, 'icon', input, '--output', output, ...sizes.flatMap(size => ['--png', String(size)])];
  const result = spawnSync(process.execPath, args, { cwd: root, encoding: 'utf8' });
  if (result.status !== 0) throw new Error(result.stderr || result.stdout || 'Tauri icon generation failed');
}

try {
  const appSource = join(temp, 'app.svg');
  const compactSource = join(temp, 'compact.svg');
  const traySource = join(temp, 'tray.svg');
  const bareSource = join(temp, 'bare.svg');
  writeFileSync(appSource, app);
  writeFileSync(compactSource, compact);
  writeFileSync(traySource, tray);
  writeFileSync(bareSource, bare);
  runIcon(appSource, join(temp, 'bundle'));
  runIcon(compactSource, join(temp, 'web'), [32, 512]);
  runIcon(traySource, join(temp, 'tray'), [44]);
  runIcon(bareSource, join(temp, 'bare'), [96]);
  for (const file of readdirSync(join(temp, 'bundle'), { recursive: true })) {
    if (!/\.(png|ico|icns|xml)$/.test(file)) continue;
    const bytes = readFileSync(join(temp, 'bundle', file));
    generated.set(`src-tauri/icons/${file}`, file.endsWith('.icns') ? canonicalIcns(bytes) : bytes);
  }
  add('src-tauri/icons/tray-icon.svg', tray);
  generated.set('src/lib/assets/neati.png', readFileSync(join(temp, 'bare/96x96.png')));
  generated.set('src-tauri/icons/tray-icon.png', readFileSync(join(temp, 'tray/44x44.png')));
  // Explicitly regenerate the historical 64 px desktop asset as well.
  runIcon(appSource, join(temp, 'desktop'), [64]);
  generated.set('src-tauri/icons/64x64.png', readFileSync(join(temp, 'desktop/64x64.png')));
  generated.set('public/favicon.png', readFileSync(join(temp, 'web/32x32.png')));
  generated.set('public/icon.png', readFileSync(join(temp, 'web/512x512.png')));
  const drift = [];
  for (const [relative, bytes] of generated) {
    const target = join(root, relative);
    if (check) {
      if (!existsSync(target) || !readFileSync(target).equals(bytes)) drift.push(relative);
    } else {
      mkdirSync(dirname(target), { recursive: true });
      writeFileSync(target, bytes);
    }
  }
  if (drift.length) throw new Error(`Generated icon drift:\n${drift.join('\n')}\nRun pnpm icons:generate.`);
  console.log(`${check ? 'Verified' : 'Generated'} ${generated.size} neati icon assets.`);
} finally {
  rmSync(temp, { recursive: true, force: true });
}
