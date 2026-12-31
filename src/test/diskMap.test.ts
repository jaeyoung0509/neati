import { beforeEach, describe, expect, it, vi } from 'vitest';
import { render } from 'svelte/server';
import type { DiskMapFolder, DiskMapItem } from '../lib/models/types';

const bridge = vi.hoisted(() => ({ start: vi.fn(), cancel: vi.fn(), get: vi.fn(), open: vi.fn() }));
vi.mock('../lib/utils/tauri', async (original) => ({
  ...(await original<object>()),
  tauriStartDiskMap: bridge.start,
  tauriCancelDiskMap: bridge.cancel,
  tauriGetDiskMap: bridge.get,
  tauriOpenDiskMapFolder: bridge.open,
}));

import DiskMapView from '../routes/dashboard/DiskMapView.svelte';
import { DiskMapStore, diskMapStore } from '../lib/stores/diskMap.svelte';
import { HUES, RING_SIZE, piecePath, ringPieces, ringStep, spanDuring } from '../lib/utils/diskRing';
import { pagesListedUnder } from '../lib/utils/dashboardNavigation';

const item = (name: string, bytes: number, rest: Partial<DiskMapItem> = {}): DiskMapItem =>
  ({ id: name, name, kind: 'folder', bytes, known: null, opens: true, inside: [], ...rest }) as DiskMapItem;
const folder = (names: string[], items: DiskMapItem[], rest: Partial<DiskMapFolder> = {}): DiskMapFolder => ({
  trail: names.map((name) => ({ id: name, name })), bytes: items.reduce((sum, row) => sum + row.bytes, 0), known: null,
  items, rest_bytes: 0, unread: 0, elsewhere_bytes: null, measured_at: 1, ...rest,
});

beforeEach(() => {
  vi.resetAllMocks();
  diskMapStore.folder = null;
});

describe('Disk map (#615)', () => {
  it('is a page under Large files and measures only when asked', () => {
    expect(pagesListedUnder('large-files').map((page) => page.route)).toEqual(['disk-map', 'identical-files']);
    const { body } = render(DiskMapView, { props: { onNavigateTab: () => {} } });
    expect(body).toContain('What fills this Mac?');
    expect(body).toContain('Looking changes nothing');
    expect(bridge.start).not.toHaveBeenCalled();
  });

  it('says what a big folder is and which page can help', () => {
    diskMapStore.folder = folder(['This Mac'], [item('.ollama', 16e9, { known: 'models' }), item('talk.mov', 5e9, { kind: 'file', opens: false })], { elsewhere_bytes: 20e9, unread: 2 });
    const { body } = render(DiskMapView, { props: { onNavigateTab: () => {} } });
    expect(body).toContain('AI models downloaded to this Mac');
    expect(body).toContain('Open Models for .ollama');
    expect(body).toContain('macOS and more');
    expect(body).toContain('data-hue="0"');
    expect(body).toContain('2 folders in your home could not be read.');
  });

  it('gives every large item its share of the ring, and what is in it the same place farther out', () => {
    const deep = item('deep', 20, { inside: [] });
    const mac = folder(['This Mac'], [item('a', 60, { inside: [item('b', 40, { inside: [deep] }), item('splinter', 0.1)] }), item('c', 20), item('d', 0.5)], { bytes: 90, rest_bytes: 9.5, elsewhere_bytes: 10 });
    const pieces = ringPieces(mac);
    const level = pieces.filter((piece) => piece.level === 0);
    expect(level.map((piece) => piece.name)).toEqual(['a', 'c', 'Smaller things', 'macOS and more']);
    expect(level.map((piece) => +(piece.to - piece.from).toFixed(6))).toEqual([0.6, 0.2, 0.1, 0.1]);
    expect(level.at(-1)?.to).toBeCloseTo(1, 9);
    const inside = pieces.filter((piece) => piece.level > 0);
    expect(inside.map((piece) => [piece.name, piece.level, piece.branch, piece.hue])).toEqual([['b', 1, 'a', 0], ['deep', 2, 'a', 0]]);
    for (const piece of inside) expect(piece.to).toBeLessThanOrEqual(0.6 + 1e-9);
    // More items than colours are one piece, not a colour used twice.
    const many = ringPieces(folder(['This Mac'], Array.from({ length: 12 }, (_, at) => item(`f${at}`, 10))));
    expect(many.map((piece) => piece.hue)).toEqual([...Array(HUES).keys(), null]);
    expect(ringPieces(folder(['This Mac'], []))).toEqual([]);
  });

  it('draws every piece inside the picture, a whole turn included', () => {
    for (const [from, to] of [[0, 1], [0, 0.6], [0.97, 1], [0.2, 0.225]]) {
      for (const level of [0, 1, 2]) {
        const path = piecePath({ from, to, level });
        expect(path).toMatch(/^M.*Z$/);
        expect(path).not.toContain('NaN');
        for (const [, x, y] of path.matchAll(/(-?[\d.]+) (-?[\d.]+)(?=[A-Z]|$)/g)) {
          expect(Math.hypot(Number(x) - RING_SIZE / 2, Number(y) - RING_SIZE / 2)).toBeLessThanOrEqual(RING_SIZE / 2);
        }
      }
    }
    expect(piecePath({ from: 0.5, to: 0.5, level: 0 })).toBe('');
  });

  it('opens a folder out of its own piece and folds it back into it', () => {
    const inner = item('b', 40);
    const mac = { id: 'mac', pieces: ringPieces(folder(['mac'], [item('a', 60, { inside: [inner] }), item('c', 40)])) };
    const a = { id: 'a', pieces: ringPieces(folder(['mac', 'a'], [inner], { bytes: 60, rest_bytes: 20 })) };
    const into = ringStep(mac, a);
    expect(into.kind).toBe('into');
    const first = spanDuring(a.pieces[0], into, 0);
    expect([first.from, +first.to.toFixed(6), first.level]).toEqual([0, 0.4, 1]);
    expect(spanDuring(a.pieces[0], into, 1)).toBe(a.pieces[0]);
    const out = ringStep(a, mac);
    const back = spanDuring(mac.pieces.find((piece) => piece.id === 'b')!, out, 0);
    expect([back.from, +back.to.toFixed(6), back.level]).toEqual([0, 0.666667, 0]);
    expect(ringStep(null, mac).kind).toBe('new');
  });

  it('keeps the old map when the person stops, and says so when it fails', async () => {
    const store = new DiskMapStore();
    const old = folder(['This Mac'], []);
    store.folder = old;
    let fail: (reason: string) => void = () => {};
    bridge.start.mockReturnValueOnce(new Promise((_, reject) => (fail = reject)));
    const measuring = store.measure();
    await store.stop();
    expect(bridge.cancel).toHaveBeenCalledOnce();
    fail('Stopped. Nothing was changed.');
    await measuring;
    expect([store.error, store.measuring, store.folder?.measured_at]).toEqual([null, false, 1]);

    bridge.start.mockRejectedValueOnce('worker panicked');
    await store.measure();
    expect(store.error).toBeTruthy();
  });

  it('shows the folder asked for last, whichever answers first', async () => {
    const store = new DiskMapStore();
    let slow: (value: DiskMapFolder) => void = () => {};
    bridge.open.mockReturnValueOnce(new Promise((resolve) => (slow = resolve))).mockResolvedValueOnce(folder(['This Mac', 'b'], []));
    const first = store.open('a');
    await store.open('b');
    slow(folder(['This Mac', 'a'], []));
    await first;
    expect(store.folder?.trail.at(-1)?.id).toBe('b');
  });
});
