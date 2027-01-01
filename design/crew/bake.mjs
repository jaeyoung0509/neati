#!/usr/bin/env node
/**
 * Bakes neati's clay artwork. Everything 3D happens here, at authoring time:
 * the app ships still frames and never opens a WebGL context.
 *
 *   node design/crew/bake.mjs sprites   src/lib/assets/crew/*  (add a name to bake only that member)
 *   node design/crew/bake.mjs logo      src-tauri/icons/neati-clay.png
 *   node design/crew/bake.mjs film      docs/media/neati-intro.webp (needs ffmpeg)
 *
 * Needs Google Chrome; set CHROME to use another Chromium build.
 */
import { spawn, spawnSync } from 'node:child_process';
import { createServer } from 'node:http';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { extname, join, normalize } from 'node:path';
import { fileURLToPath } from 'node:url';

const here = fileURLToPath(new URL('./', import.meta.url));
const root = join(here, '../../');
const work = mkdtempSync(join(tmpdir(), 'neati-crew-'));
const chromePath = process.env.CHROME ?? '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome';
const types = { '.html': 'text/html', '.js': 'text/javascript', '.json': 'application/json', '.png': 'image/png', '.webp': 'image/webp' };

/** Serves this folder, the frames baked so far, and the shipped logo set. */
const server = createServer((request, response) => {
  const name = normalize(new URL(request.url, 'http://localhost').pathname).replace(/^[/.]+/, '');
  if (name === 'bake.html') {
    response.writeHead(200, { 'content-type': 'text/html' }).end('<!doctype html><meta charset=utf8><script src=crew.js></script><script src=room.js></script>');
    return;
  }
  const file = name === 'toolLogos.json'
    ? join(root, 'src/lib/assets/logos/toolLogos.json')
    : [join(work, name), join(here, name)].find(existsSync);
  if (!file) { response.writeHead(404).end(); return; }
  response.writeHead(200, { 'content-type': types[extname(file)] ?? 'application/octet-stream' }).end(readFileSync(file));
});

async function openPage(url, width, height, scale) {
  const profile = join(work, 'chrome');
  const chrome = spawn(chromePath, ['--headless=new', '--remote-debugging-port=0', `--user-data-dir=${profile}`, '--no-first-run', '--hide-scrollbars', 'about:blank']);
  const endpoint = await new Promise((resolve) => chrome.stderr.on('data', (data) => {
    const match = /ws:\/\/\S+/.exec(data);
    if (match) resolve(match[0]);
  }));
  const targets = await (await fetch(`http://${new URL(endpoint).host}/json`)).json();
  const socket = new WebSocket(targets.find((target) => target.type === 'page').webSocketDebuggerUrl);
  await new Promise((resolve) => { socket.onopen = resolve; });
  const waiting = new Map();
  let id = 0;
  socket.onmessage = (message) => {
    const data = JSON.parse(message.data);
    waiting.get(data.id)?.(data);
    waiting.delete(data.id);
  };
  const send = (method, params = {}) => new Promise((resolve) => {
    waiting.set(++id, resolve);
    socket.send(JSON.stringify({ id, method, params }));
  });
  const run = async (expression) => {
    const { result } = await send('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true });
    if (result.exceptionDetails) throw new Error(JSON.stringify(result.exceptionDetails).slice(0, 600));
    return result.result.value;
  };
  await send('Page.enable');
  await send('Emulation.setDeviceMetricsOverride', { width, height, deviceScaleFactor: scale, mobile: false });
  await send('Page.navigate', { url });
  await new Promise((resolve) => setTimeout(resolve, 1200));
  return {
    send,
    run,
    close: async () => {
      socket.close();
      chrome.kill();
      await new Promise((resolve) => chrome.on('exit', resolve));
    },
  };
}

const save = (path, dataUrl) => {
  const bytes = Buffer.from(dataUrl.split(',')[1], 'base64');
  writeFileSync(path, bytes);
  console.log(`${path.replace(root, '')} ${Math.round(bytes.length / 1024)} KB`);
};

/** 12-frame strips; each member's own work and its idle loop. */
async function bakeSprites(page) {
  const out = join(root, 'src/lib/assets/crew');
  const strips = [
    ['dusty-walk', 'dusty', { yaw: -0.92, A: 1, X: 0.08, zoom: 1.1 }],
    ['twig-walk', 'twig', { yaw: -0.62, A: 1, zoom: 1.2, X: 0.1 }],
    ['bricks-empty', 'bricks', { yaw: -0.62, A: 1, zoom: 1.2, C: 0 }],
    ['dusty-idle', 'dusty', { I: 1, X: 0.04, zoom: 1.1, yaw: -0.7 }],
    ['bricks-idle', 'bricks', { I: 1, zoom: 1.22 }],
    ['twig-idle', 'twig', { I: 1, zoom: 1.22, X: 0.09 }],
    ['tally-idle', 'tally', { I: 1, zoom: 1.22, X: 0.14 }],
    ['tally-count', 'tally', { yaw: -0.35, A: 0.6, I: 1, zoom: 1.2, X: 0.14 }],
    ['hoot-idle', 'hoot', { I: 1, zoom: 1.16, yaw: -0.3, X: 0.1, C: 0 }],
    ['hoot-watch', 'hoot', { I: 1, zoom: 1.1, yaw: -0.35, X: 0.06 }],
  ].filter(([, who]) => !only || who === only);
  for (const [file, who, pose] of strips) save(join(out, `${file}.webp`), await page.run(`strip('${who}',96,${JSON.stringify(pose)})`));
  if (!only) save(join(out, 'crate.png'), await page.run(`crew('crate',96,{yaw:-.62,zoom:1.2})`));
}

const LOGO_POSE = '{yaw:-.3,zoom:1.5}';

async function bakeLogo(page) {
  save(join(root, 'src-tauri/icons/neati-clay.png'), await page.run(`crew('n',512,${LOGO_POSE})`));
}

async function bakeFilm(page) {
  save(join(work, 'h-room.png'), await page.run('room(2000,1126)'));
  save(join(work, 'h-n.png'), await page.run(`crew('n',150,${LOGO_POSE})`));
  for (const colour of ['red', 'amber', 'blue', 'clay', 'violet', 'ink', 'green']) {
    for (const shape of ['cube', 'ball']) save(join(work, `h-${shape}-${colour}.png`), await page.run(`crew('${shape}-${colour}',40,{yaw:-.35,zoom:1.35})`));
  }
  save(join(work, 'h-weed.png'), await page.run(`crew('weed',160,{yaw:-.2,zoom:1.12})`));
  save(join(work, 'h-crate.png'), await page.run(`crew('crate',150,{yaw:-.62,zoom:1.2})`));
  const strips = [
    ['dusty-walk', 'dusty', { yaw: -0.92, A: 1, X: 0.08, zoom: 1.1 }],
    ['twig-walk', 'twig', { yaw: -0.62, A: 1, zoom: 1.2, X: 0.1 }],
    ['tally-walk', 'tally', { yaw: -0.5, A: 1, zoom: 1.2, X: 0.14 }],
    ['bricks-empty', 'bricks', { yaw: -0.62, A: 1, zoom: 1.2, C: 0 }],
    ['dusty-idle', 'dusty', { I: 1, X: 0.04, zoom: 1.1, yaw: -0.7 }],
    ['bricks-idle', 'bricks', { I: 1, zoom: 1.2, C: 0, yaw: -0.2 }],
    ['twig-idle', 'twig', { I: 1, zoom: 1.2, X: 0.09 }],
    ['tally-idle', 'tally', { I: 1, zoom: 1.2, X: 0.14 }],
  ];
  for (const [file, who, pose] of strips) save(join(work, `h-${file}.webp`), await page.run(`strip('${who}',150,${JSON.stringify(pose)})`));
}

async function recordFilm(origin) {
  const frames = join(work, 'frames');
  mkdirSync(frames);
  const page = await openPage(`${origin}/film.html?manual`, 1000, 563, 1.6);
  await page.run('new Promise(function wait(done){window.ready?setTimeout(done,400):setTimeout(()=>wait(done),50)})');
  for (let frame = 0; frame < Math.round(11.6 * 20); frame += 1) {
    await page.run(`seek(${frame / 20})`);
    const shot = await page.send('Page.captureScreenshot', { format: 'png' });
    writeFileSync(join(frames, `${String(frame).padStart(4, '0')}.png`), Buffer.from(shot.result.data, 'base64'));
  }
  await page.close();
  const target = join(root, 'docs/media/neati-intro.webp');
  const encoded = spawnSync('ffmpeg', ['-v', 'error', '-y', '-framerate', '20', '-i', join(frames, '%04d.png'), '-vf', 'scale=1200:-1:flags=lanczos', '-c:v', 'libwebp_anim', '-q:v', '80', '-compression_level', '4', '-loop', '0', target], { stdio: 'inherit' });
  if (encoded.status !== 0) throw new Error('ffmpeg could not encode the film');
  console.log(target.replace(root, ''));
}

const job = process.argv[2];
const only = process.argv[3];
if (!['sprites', 'logo', 'film'].includes(job)) {
  console.error('Usage: node design/crew/bake.mjs sprites|logo|film');
  process.exit(2);
}
await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve));
const origin = `http://127.0.0.1:${server.address().port}`;
try {
  const page = await openPage(`${origin}/bake.html`, 800, 600, 1);
  try {
    if (job === 'sprites') await bakeSprites(page);
    if (job === 'logo') await bakeLogo(page);
    if (job === 'film') await bakeFilm(page);
  } finally {
    await page.close();
  }
  if (job === 'film') {
    rmSync(join(work, 'chrome'), { recursive: true, force: true });
    await recordFilm(origin);
  }
} finally {
  server.close();
  rmSync(work, { recursive: true, force: true });
}
