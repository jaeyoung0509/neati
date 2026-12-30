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
import { treemap } from '../lib/utils/treemap';
import { pagesListedUnder } from '../lib/utils/dashboardNavigation';

const item = (name: string, bytes: number, rest: Partial<DiskMapItem> = {}): DiskMapItem =>
  ({ id: name, name, kind: 'folder', bytes, known: null, opens: true, ...rest });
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
    expect(body).toContain('data-crew="dusty"');
    expect(body).toContain('2 folders in your home could not be read.');
  });

  it('gives every item an area of its share inside the box, without overlap', () => {
    const sizes = [60, 25, 9, 4, 1, 1, 0];
    const tiles = treemap(sizes, (size) => size, 2.5);
    expect(tiles).toHaveLength(6);
    for (const tile of tiles) {
      expect((tile.width * tile.height) / 100).toBeCloseTo(tile.item, 6);
      expect(tile.x).toBeGreaterThanOrEqual(-1e-6);
      expect(tile.x + tile.width).toBeLessThanOrEqual(100 + 1e-6);
      expect(tile.y + tile.height).toBeLessThanOrEqual(100 + 1e-6);
    }
    for (const [index, one] of tiles.entries()) {
      for (const other of tiles.slice(index + 1)) {
        const wide = Math.min(one.x + one.width, other.x + other.width) - Math.max(one.x, other.x);
        const high = Math.min(one.y + one.height, other.y + other.height) - Math.max(one.y, other.y);
        expect(wide > 1e-6 && high > 1e-6).toBe(false);
      }
    }
    expect(treemap([], () => 0, 2)).toEqual([]);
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
