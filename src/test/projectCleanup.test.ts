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

/** Lets the next check find the folder it found before and another one beside it. */
async function withASecondFolder(store: ProjectCleanupStore) {
  const [first] = store.items;
  const second = { ...first, id: 'second', path: '/Users/mock/Myproject/second/target' };
  vi.spyOn(mockStorageApi, 'startDeveloperArtifactScan').mockResolvedValue({ ...store.result!, items: [first, second] });
  await store.refresh();
  return { first, second };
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

  it('forgets what it found when the last saved folder leaves the list', async () => {
    stubPreviewSettings(['/Users/mock/Myproject']);
    await withProjectFolders(['/Users/mock/Myproject'], async () => {
      const store = new ProjectCleanupStore(() => null);
      await store.refresh();
      expect(store.selectedBytes).toBeGreaterThan(0);
      const running = store.refresh();

      settingsStore.settings = { ...settingsStore.settings, project_folders: [] };
      store.invalidate();
      expect(store.items).toEqual([]);
      expect(store.readyBytes + store.selectedBytes).toBe(0);
      expect(await store.prepare()).toBeNull();
      await running;
      expect(store.items, 'a check that still ran brings nothing back').toEqual([]);
    });
  });

  it('forgets the rest when the last saved folder leaves the list during a removal', async () => {
    stubPreviewSettings(['/Users/mock/Myproject']);
    await withProjectFolders(['/Users/mock/Myproject'], async () => {
      const store = new ProjectCleanupStore(() => null);
      await store.refresh();
      const { second } = await withASecondFolder(store);
      store.toggle(second.id, false);
      const prepared = await store.prepare();
      const removal = store.execute(prepared!);
      settingsStore.settings = { ...settingsStore.settings, project_folders: [] };
      store.invalidate();
      expect(store.items, 'the list stays until the removal is done').toHaveLength(2);
      expect((await removal)?.removed_count).toBe(1);
      expect(store.items).toEqual([]);
      expect(store.phase).toBe('idle');
    });
  });

  it('asks only about the folders the backend still removes', async () => {
    stubPreviewSettings(['/Users/mock/Myproject']);
    await withProjectFolders(['/Users/mock/Myproject'], async () => {
      const store = new ProjectCleanupStore(() => null);
      await store.refresh();
      const { first, second } = await withASecondFolder(store);
      const plan = {
        id: 'plan', item_count: 1, logical_size: 1, allocated_size: 1, expires_at: 0, size_is_lower_bound: false,
        left_out: [{ item_id: second.id, status: 'skipped' as const, message: 'Skipped because it changed.' }],
      };
      vi.spyOn(mockStorageApi, 'prepareDeveloperArtifactCleanup').mockResolvedValue(plan);
      const prepared = await store.prepare();
      expect(prepared?.items.map((item) => item.id)).toEqual([first.id]);
      expect(prepared?.chosen.map((item) => item.id)).toEqual([first.id, second.id]);
      expect(prepared?.plan).toEqual(plan);
    });
  });

  it('says why a newer look does not offer a folder any more', async () => {
    stubPreviewSettings(['/Users/mock/Myproject']);
    await withProjectFolders(['/Users/mock/Myproject'], async () => {
      const store = new ProjectCleanupStore(() => null);
      await store.refresh();
      const { path } = store.selectedItems[0];
      expect(store.whyNotOffered(path)).toBeNull();
      store.toggle(store.items[0].id, false);
      expect(store.whyNotOffered(path), 'unticked is still offered').toBeNull();
      const scan = mockStorageApi.startDeveloperArtifactScan;
      const change = vi.spyOn(mockStorageApi, 'startDeveloperArtifactScan').mockImplementation(async (...args) => {
        const result = await scan(...args);
        const items = result.items.map((item) => (item.path === path ? { ...item, selected_by_default: false, clean_inclusion: 'in_use' as const } : item));
        return { ...result, items };
      });
      await store.refresh();
      expect(store.whyNotOffered(path)).toBe('A running process has files open in it.');
      change.mockImplementation(async (...args) => ({ ...(await scan(...args)), items: [] }));
      await store.refresh();
      expect(store.whyNotOffered(path)).toBe('neati did not find it this time.');
    });
  });

  it('removes nothing, and names every folder that stays, when none of them can go', async () => {
    stubPreviewSettings(['/Users/mock/Myproject']);
    await withProjectFolders(['/Users/mock/Myproject'], async () => {
      const store = new ProjectCleanupStore(() => null);
      await store.refresh();
      const { first, second } = await withASecondFolder(store);
      const stay = {
        id: 'plan', item_count: 0, logical_size: 0, allocated_size: 0, expires_at: 0, size_is_lower_bound: false,
        left_out: [
          { item_id: first.id, status: 'skipped' as const, message: 'It changed.' },
          { item_id: second.id, status: 'skipped' as const, message: 'It holds notes.' },
        ],
      };
      vi.spyOn(mockStorageApi, 'prepareDeveloperArtifactCleanup').mockResolvedValue(stay);
      const prepared = (await store.prepare())!;
      expect(prepared.items).toEqual([]);
      expect(prepared.plan).toEqual(stay);
      expect(store.error, 'whoever asks says why').toBeNull();
      expect(store.isOutdated).toBe(true);
      // Once somebody agreed to both, and the plan had to be made again.
      expect(await store.renew({ ...prepared, items: prepared.chosen })).toBeNull();
      expect(store.error).toBe(`${first.project_name} stays. It changed. ${second.project_name} stays. It holds notes.`);
    });
  });

  it('goes on when what was approved went away in the meantime', async () => {
    stubPreviewSettings(['/Users/mock/Myproject']);
    await withProjectFolders(['/Users/mock/Myproject'], async () => {
      const store = new ProjectCleanupStore(() => null);
      await store.refresh();
      const prepared = (await store.prepare())!;
      const gone = prepared.items.map((item) => ({ item_id: item.id, status: 'skipped' as const, message: 'It was already gone.', already_gone: true }));
      vi.useFakeTimers({ now: (prepared.plan.expires_at + 1) * 1000, toFake: ['Date'] });
      vi.spyOn(mockStorageApi, 'prepareDeveloperArtifactCleanup').mockResolvedValue({ ...prepared.plan, item_count: 0, left_out: gone });
      const renewed = await store.renew(prepared);
      expect(renewed?.items).toEqual([]);
      expect(renewed?.chosen, 'the report still names them').toEqual(prepared.chosen);
      vi.spyOn(mockStorageApi, 'executeRemovalPlan').mockResolvedValue({
        removed_count: 0, partial_count: 0, failed_count: 0, skipped_count: 0, removed_allocated_size: 0, size_is_lower_bound: false, items: gone,
      });
      await store.execute(prepared);
      expect(store.error).toBeNull();
      expect(store.items, 'what is gone is not offered again').toEqual([]);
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
      expect(store.error).toContain('Scan them again');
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
