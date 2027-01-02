/** @vitest-environment jsdom */

import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

// Tests load the Svelte that renders text. These pictures are read after a row
// is on the page, so this file takes the one a window uses.
// @ts-expect-error Svelte has no types for the files behind its entry points.
vi.mock('svelte', () => import('../../node_modules/svelte/src/index-client.js'));
// @ts-expect-error The same.
vi.mock('svelte/reactivity', () => import('../../node_modules/svelte/src/reactivity/index-client.js'));
const findIcons = vi.fn<(apps: string[][]) => Promise<(string | null)[]>>();
vi.mock('../lib/utils/tauri', () => ({ tauriFindAppIcons: (apps: string[][]) => findIcons(apps) }));

import { flushSync, mount, unmount } from 'svelte';
import AppIcon from '../lib/components/apps/AppIcon.svelte';
import ToolLogo from '../lib/components/ToolLogo.svelte';
import type { AppIconSource } from '../lib/stores/appIcons.svelte';
import { loadMoreToolLogos, loadToolLogos } from '../lib/utils/toolLogos';

// A window says that a row is near the screen after the row was made, and not while it is.
type Report = (entries: { target: Element; isIntersecting: boolean }[]) => void;
vi.stubGlobal('IntersectionObserver', class {
  report: Report;
  constructor(report: Report) { this.report = report; }
  observe(target: Element) { setTimeout(() => this.report([{ target, isIntersecting: true }]), 0); }
  unobserve() {}
});

const ICON = 'data:image/png;base64,AAAA';
let rows: object[] = [];

beforeEach(async () => {
  await loadToolLogos();
  await loadMoreToolLogos();
  findIcons.mockReset().mockImplementation(async (apps) => apps.map(([name]) => (name.startsWith('Installed') ? `${ICON}${btoa(name)}` : null)));
});
afterEach(async () => {
  await Promise.all(rows.splice(0).map((row) => unmount(row)));
  document.body.replaceChildren();
});

/** What a row shows once everything it asked for has arrived. */
async function settled() {
  for (let turn = 0; turn < 5; turn++) {
    flushSync();
    await Promise.resolve();
    await new Promise((done) => setTimeout(done, 0));
  }
  return document.body;
}

function show(props: { names: string[]; app?: boolean; command?: boolean }) {
  document.body.replaceChildren();
  rows.push(mount(ToolLogo, { target: document.body, props }));
  return settled();
}

describe('the picture of a row (#643)', () => {
  it('is an app\'s own icon, its mark when there is none, and a letter at last', async () => {
    const own = await show({ names: ['Installed Paper Boat'], app: true });
    expect(own.querySelector('img')?.getAttribute('src')).toBe(`${ICON}${btoa('Installed Paper Boat')}`);
    const mark = await show({ names: ['Docker'], app: true });
    expect([!!mark.querySelector('img'), !!mark.querySelector('svg path')]).toEqual([false, true]);
    const letter = await show({ names: ['Quillworks'], app: true });
    expect(letter.querySelector('svg, img')).toBeNull();
    expect(letter.textContent?.trim()).toBe('Q');
    expect(findIcons.mock.calls.flat(2)).toEqual([['Installed Paper Boat'], ['Docker'], ['Quillworks']]);
  });

  it('asks for the icon of an app only when a tool has no mark', async () => {
    expect((await show({ names: ['Docker'] })).querySelector('svg path')).not.toBeNull();
    expect(findIcons).not.toHaveBeenCalled();
    expect((await show({ names: ['Installed Kite'] })).querySelector('img')).not.toBeNull();
  });

  it('never gives a command the icon of an app with the same name', async () => {
    const shown = await show({ names: ['Installed Dash'], command: true });
    expect(shown.querySelector('img')).toBeNull();
    expect(shown.textContent?.trim()).toBe('I');
    expect(findIcons).not.toHaveBeenCalled();
  });
});

describe('the picture on a page about apps (#643)', () => {
  it('is read again for another version of the app', async () => {
    const read = vi.fn(async (version: string): Promise<string | null> => (version === '2' ? null : `${ICON}${version}`));
    const source = (version: string): AppIconSource => ({ key: `boat@${version}`, name: 'Paper Boat', read: () => read(version) });
    const props = $state({ source: source('1') });
    rows.push(mount(AppIcon, { target: document.body, props }));
    expect((await settled()).querySelector('img')?.getAttribute('src')).toBe(`${ICON}1`);
    // One version has no icon to read, and the next one has.
    for (const version of ['2', '3']) {
      props.source = source(version);
      await settled();
    }
    expect(read.mock.calls).toEqual([['1'], ['2'], ['3']]);
    expect(document.body.querySelector('img')?.getAttribute('src')).toBe(`${ICON}3`);
  });
});
