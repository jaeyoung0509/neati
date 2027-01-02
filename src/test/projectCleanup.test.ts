import { afterEach, describe, expect, it, vi } from 'vitest';
import { mockStorageApi } from '../lib/api/mocks/storage';
import { ProjectCleanupStore, projectCleanupStore } from '../lib/stores/projectCleanup.svelte';
import { settingsStore } from '../lib/stores/settings.svelte';

function stubPreviewSettings(projectFolders: string[]) {
  const values = new Map([['neati.settings', JSON.stringify({ project_folders: projectFolders })]]);
  vi.stubGlobal('localStorage', {
    getItem: (key: string) => values.get(key) ?? null,
    setItem: (key: string, value: string) => values.set(key, value),
    removeItem: (key: string) => values.delete(key),
  });
}

async function withProjectFolders(folders: string[], body: () => Promise<void>): Promise<void> {
  const previous = settingsStore.settings;
  try {
    settingsStore.settings = { ...previous, project_folders: folders };
    // The folders stay saved until the body is done, not only until it waits.
    await body();
  } finally {
    settingsStore.settings = previous;
  }
}

/** Every approved folder removed through the same two steps Clean takes. */
async function removeSelected(store: ProjectCleanupStore) {
  const prepared = await store.prepare();
  return prepared && store.execute(prepared);
}

afterEach(() => {
  vi.restoreAllMocks();
  vi.useRealTimers();
  vi.unstubAllGlobals();
  projectCleanupStore.phase = 'idle';
  projectCleanupStore.result = null;
  projectCleanupStore.selectedIds = [];
});

describe('one-button Clean with project build output (#494)', () => {
  it('scans saved folders and keeps only the backend-preselected build output selected', async () => {
    stubPreviewSettings(['/Users/mock/Myproject']);
    await withProjectFolders(['/Users/mock/Myproject'], async () => {
      const store = new ProjectCleanupStore();
      await store.refresh();
      expect(store.phase).toBe('ready');
      expect(store.items.length).toBeGreaterThan(0);
      expect(store.items.every((item) => item.selected_by_default)).toBe(true);
      expect(store.items.some((item) => item.kind === 'node_modules')).toBe(false);
      expect(store.selectedIds.length).toBe(store.items.length);
      expect(store.selectedBytes).toBeGreaterThan(0);

      const first = store.items[0];
      store.toggle(first.id, false);
      expect(store.selectedIds).not.toContain(first.id);
    });
  });

  it('does nothing without a saved projects folder', async () => {
    await withProjectFolders([], async () => {
      const store = new ProjectCleanupStore();
      await store.refresh();
      expect(store.phase).toBe('idle');
      expect(store.items).toEqual([]);
      expect(store.isOutdated).toBe(false);
      expect(await store.prepare()).toBeNull();
      expect(store.error).toBeNull();
    });
  });

  it('removes the selected build output through the one-shot plan', async () => {
    stubPreviewSettings(['/Users/mock/Myproject']);
    await withProjectFolders(['/Users/mock/Myproject'], async () => {
      const store = new ProjectCleanupStore(() => null);
      await store.refresh();
      const before = store.items.length;
      const removal = await removeSelected(store);
      expect(removal?.removed_count).toBeGreaterThan(0);
      expect(store.items.length).toBeLessThan(before);
      expect(store.phase).toBe('ready');
    });
  });

  it('removes exactly what was approved, whatever is selected afterwards (#547)', async () => {
    stubPreviewSettings(['/Users/mock/Myproject']);
    await withProjectFolders(['/Users/mock/Myproject'], async () => {
      const store = new ProjectCleanupStore(() => null);
      await store.refresh();
      const [approved, ...others] = store.items;
      for (const item of others) store.toggle(item.id, false);
      const prepared = await store.prepare();
      for (const item of others) store.toggle(item.id, true);
      const removal = await store.execute(prepared!);
      expect(removal?.items.map((item) => item.item_id)).toEqual([approved.id]);
      expect(store.selectedItems.map((item) => item.path)).toEqual(others.map((item) => item.path));
    });
  });

  it('tells the backend that the person’s rules chose these folders', async () => {
    stubPreviewSettings(['/Users/mock/Myproject']);
    await withProjectFolders(['/Users/mock/Myproject'], async () => {
      const prepare = vi.spyOn(mockStorageApi, 'prepareDeveloperArtifactCleanup');
      const store = new ProjectCleanupStore(() => null);
      await store.refresh();
      await store.prepare();
      expect(prepare).toHaveBeenCalledExactlyOnceWith(store.result!.scan_id, store.selectedIds, true);
    });
  });

  it('removes the approved folders although another check has listed them since', async () => {
    stubPreviewSettings(['/Users/mock/Myproject']);
    await withProjectFolders(['/Users/mock/Myproject'], async () => {
      const store = new ProjectCleanupStore(() => null);
      await store.refresh();
      const prepared = await store.prepare();
      const asked = prepared!.scanId;
      vi.setSystemTime(Date.now() + 5);
      await store.refresh();
      expect(store.result!.scan_id).not.toBe(asked);
      const removal = await store.execute(prepared!);
      expect(removal?.removed_count).toBe(prepared!.items.length);
      // The newer list names them in its own way; what is gone is gone there too.
      expect(store.items).toEqual([]);
    });
  });

  it('holds the same folders again when cleaning caches took longer than the plan lasts', async () => {
    stubPreviewSettings(['/Users/mock/Myproject']);
    await withProjectFolders(['/Users/mock/Myproject'], async () => {
      const prepare = vi.spyOn(mockStorageApi, 'prepareDeveloperArtifactCleanup');
      const store = new ProjectCleanupStore(() => null);
      await store.refresh();
      const prepared = await store.prepare();
      expect(await store.renew(prepared!)).toBe(prepared);
      vi.useFakeTimers({ now: (prepared!.plan.expires_at + 1) * 1000, toFake: ['Date'] });
      const removal = await store.execute(prepared!);
      expect(removal?.items.map((item) => item.item_id)).toEqual(prepared!.items.map((item) => item.id));
      expect(prepare).toHaveBeenCalledTimes(2);
      expect(prepare.mock.calls[1]).toEqual(prepare.mock.calls[0]);
    });
  });

  it('keeps the folders a person unticked out of the next check', async () => {
    stubPreviewSettings(['/Users/mock/Myproject']);
    await withProjectFolders(['/Users/mock/Myproject'], async () => {
      const store = new ProjectCleanupStore(() => null);
      await store.refresh();
      const kept = store.items[0];
      store.toggle(kept.id, false);
      await store.refresh();
      expect(store.items.map((item) => item.path)).toContain(kept.path);
      expect(store.selectedItems.map((item) => item.path)).not.toContain(kept.path);
      const again = store.items.find((item) => item.path === kept.path)!;
      store.toggle(again.id, true);
      await store.refresh();
      expect(store.selectedItems.map((item) => item.path)).toContain(kept.path);
    });
  });

  it('never ticks a folder that lies inside or around an unticked one', async () => {
    stubPreviewSettings(['/Users/mock/Myproject']);
    await withProjectFolders(['/Users/mock/Myproject'], async () => {
      const store = new ProjectCleanupStore(() => null);
      await store.refresh();
      const scan = { ...store.result! };
      const whole = { ...store.items[0], id: 'whole', path: '/Users/mock/Myproject/app/target' };
      const part = { ...whole, id: 'part', path: `${whole.path}/debug` };
      const start = vi.spyOn(mockStorageApi, 'startDeveloperArtifactScan');
      start.mockResolvedValue({ ...scan, items: [part, whole] });
      await store.refresh();
      expect(store.items.map((item) => item.id), 'one folder is offered once').toEqual(['whole']);
      store.toggle('whole', false);
      start.mockResolvedValue({ ...scan, items: [part] });
      await store.refresh();
      expect(store.items.map((item) => item.id)).toEqual(['part']);
      expect(store.selectedIds).toEqual([]);
    });
  });

  it('offers nothing after a check that failed, and looks again next time', async () => {
    stubPreviewSettings(['/Users/mock/Myproject']);
    await withProjectFolders(['/Users/mock/Myproject'], async () => {
      const store = new ProjectCleanupStore(() => null);
      await store.refresh();
      vi.spyOn(mockStorageApi, 'startDeveloperArtifactScan').mockRejectedValue(new Error('The disk went away'));
      await store.refresh();
      expect(store.phase).toBe('error');
      expect(store.items).toEqual([]);
      expect(await store.prepare()).toBeNull();
      expect(store.error).toBe('The disk went away');
      expect(store.isOutdated).toBe(true);
    });
  });

  it('calls a list old before the backend forgets it', async () => {
    stubPreviewSettings(['/Users/mock/Myproject']);
    await withProjectFolders(['/Users/mock/Myproject'], async () => {
      const store = new ProjectCleanupStore(() => null);
      await store.refresh();
      expect(store.isOutdated).toBe(false);
      vi.useFakeTimers({ now: Date.now() + 11 * 60_000, toFake: ['Date'] });
      expect(store.isOutdated).toBe(true);
    });
  });

  it('does not look while it removes', async () => {
    stubPreviewSettings(['/Users/mock/Myproject']);
    await withProjectFolders(['/Users/mock/Myproject'], async () => {
      const store = new ProjectCleanupStore(() => null);
      await store.refresh();
      const prepared = await store.prepare();
      const scan = vi.spyOn(mockStorageApi, 'startDeveloperArtifactScan');
      const removal = store.execute(prepared!);
      await store.refresh();
      expect(scan).not.toHaveBeenCalled();
      await removal;
      expect(store.phase).toBe('ready');
      expect(store.needsRefresh).toBe(true);
    });
  });

  it('removes nothing when the backend no longer holds the reviewed list (#547)', async () => {
    stubPreviewSettings(['/Users/mock/Myproject']);
    await withProjectFolders(['/Users/mock/Myproject'], async () => {
      const store = new ProjectCleanupStore(() => null);
      await store.refresh();
      const before = store.items.length;
      const prepared = await store.prepare();
      const forgotten = { ...prepared!, scanId: 'an-older-scan', plan: { ...prepared!.plan, expires_at: 0 } };
      expect(await store.renew(forgotten)).toBeNull();
      expect(await store.execute(forgotten)).toBeNull();
      expect(store.error).toContain('Scan again');
      expect(store.items).toHaveLength(before);
      expect(store.needsRefresh).toBe(true);
    });
  });

  it('asks for a new check after another view changed the folders (#548)', async () => {
    const store = new ProjectCleanupStore(() => null);
    await store.refresh();
    expect(store.needsRefresh).toBe(false);
    store.invalidate();
    expect(store.needsRefresh).toBe(true);
  });

  it('refuses to delete while neati shows preview data', async () => {
    stubPreviewSettings(['/Users/mock/Myproject']);
    await withProjectFolders(['/Users/mock/Myproject'], async () => {
      const store = new ProjectCleanupStore();
      await store.refresh();
      expect(await removeSelected(store)).toBeNull();
      expect(store.error).toBeTruthy();
      expect(store.items.length).toBeGreaterThan(0);
    });
  });
});
