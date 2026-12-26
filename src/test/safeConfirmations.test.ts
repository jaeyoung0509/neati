import { describe, expect, it, vi } from 'vitest';
import { render } from 'svelte/server';
import type {
  AppRelatedItem,
  AppUninstallInspection,
  InstalledApp,
  LargeFileItem,
  LargeFileScanEvent,
  LargeFileScanResult,
  RemovalPlanPreview,
  RemovalResult,
} from '../lib/models/types';
import PlanScopeList from '../lib/components/PlanScopeList.svelte';
import ApplicationsView from '../routes/dashboard/ApplicationsView.svelte';
import { AppUninstallStore, type AppUninstallPort } from '../lib/stores/appUninstall.svelte';
import { LargeFilesStore, type LargeFilesPort } from '../lib/stores/largeFiles.svelte';
import { platformCapabilitiesStore } from '../lib/stores/platformCapabilities.svelte';
import { mockApi } from '../lib/api/mock';

function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (cause: unknown) => void;
  const promise = new Promise<T>((done, fail) => { resolve = done; reject = fail; });
  return { promise, resolve, reject };
}

const preview = (count: number): RemovalPlanPreview => ({
  id: 'plan', item_count: count, logical_size: 10, allocated_size: 10,
  expires_at: Math.floor(Date.now() / 1000) + 300, size_is_lower_bound: false,
});

function outcome(items: Record<string, boolean>): RemovalResult {
  const entries = Object.entries(items);
  const removed = entries.filter(([, success]) => success).length;
  return {
    removed_count: removed, failed_count: entries.length - removed, skipped_count: 0, removed_allocated_size: 0,
    items: entries.map(([item_id, success]) => ({ item_id, success, message: success ? 'Removed' : 'In use' })),
    size_is_lower_bound: false,
  };
}

function app(id: string, extra: Partial<InstalledApp> = {}): InstalledApp {
  return {
    id, name: `App ${id}`, bundle_id: `com.test.${id}`, version: '1', display_path: `/Applications/App ${id}.app`,
    executable_name: id, logical_size: 10, allocated_size: 10, modified_at: null, install_source: 'application_bundle',
    is_running: false, is_system_protected: false, quality: 'fresh', size_quality: 'fresh', incomplete_reason: null,
    skipped_entries: 0, ...extra,
  };
}

function related(id: string): AppRelatedItem {
  return {
    id, name: id, display_path: `~/Library/Caches/${id}`, kind: 'cache', confidence: 'high', evidence: 'bundle match',
    logical_size: 5, allocated_size: 5, selected_by_default: true, quality: 'fresh', incomplete_reason: null,
    skipped_entries: 0,
  };
}

function inspected(target: InstalledApp, items: AppRelatedItem[] = []): AppUninstallInspection {
  return { inspection_id: `insp-${target.id}`, app: target, related_items: items, incomplete: false, warnings: [] };
}

function appPort(overrides: Partial<AppUninstallPort> = {}): AppUninstallPort {
  return {
    list: vi.fn(async () => ({ apps: [app('a'), app('b')], quality: 'fresh' as const, skipped_entry_count: 0, incomplete_reasons: [] })),
    inspect: vi.fn(async (id: string) => inspected(app(id))),
    prepare: vi.fn(async (_id: string, ids: string[]) => preview(ids.length + 1)),
    execute: vi.fn(async () => { throw new Error('unexpected'); }),
    refusal: () => null,
    canUninstall: () => true,
    ...overrides,
  };
}

describe('uninstall confirmation (#561)', () => {
  it('keeps the plan with its app when another app is chosen while it is prepared', async () => {
    const answer = deferred<RemovalPlanPreview>();
    const port = appPort({ prepare: vi.fn(() => answer.promise) });
    const store = new AppUninstallStore({ apps: [app('a'), app('b')], inspection: inspected(app('a')) }, port);
    const preparing = store.prepare();
    await store.inspect(app('b'));
    expect(await store.load()).toBe(false);
    answer.resolve(preview(1));
    await preparing;
    expect(port.inspect).not.toHaveBeenCalled();
    expect(store.inspection?.app.id).toBe('a');
    expect(store.planned?.app.id).toBe('a');
  });

  it('ignores related data toggled while the plan is prepared', async () => {
    const answer = deferred<RemovalPlanPreview>();
    const port = appPort({ prepare: vi.fn(() => answer.promise) });
    const store = new AppUninstallStore({ inspection: inspected(app('a'), [related('one'), related('two')]) }, port);
    store.toggleRelated('two');
    const preparing = store.prepare();
    store.toggleRelated('two');
    answer.resolve(preview(2));
    await preparing;
    expect(port.prepare).toHaveBeenCalledWith('insp-a', ['one']);
    expect(store.planned?.related.map((item) => item.id)).toEqual(['one']);
    expect(store.selectedRelatedIds).toEqual(['one']);
  });

  it('keeps the app reviewable when only its data was removed', async () => {
    const port = appPort({ execute: vi.fn(async () => outcome({ a: false, one: true, two: false })) });
    const store = new AppUninstallStore({ apps: [app('a')], inspection: inspected(app('a'), [related('one'), related('two')]) }, port);
    await store.prepare();
    await store.execute();
    expect(store.apps).toHaveLength(1);
    expect(store.inspection?.related_items.map((item) => item.id)).toEqual(['two']);
    expect(store.selectedRelatedIds).toEqual(['two']);
    expect(store.plan).toBeNull();
  });

  it('forgets the app once it is removed', async () => {
    const port = appPort({ execute: vi.fn(async () => outcome({ a: true })) });
    const store = new AppUninstallStore({ apps: [app('a'), app('b')], inspection: inspected(app('a')) }, port);
    await store.prepare();
    await store.execute();
    expect(store.apps.map((item) => item.id)).toEqual(['b']);
    expect(store.inspection).toBeNull();
  });

  it('recovers an expired plan for the same app, or says why not', async () => {
    const port = appPort();
    const store = new AppUninstallStore({ inspection: inspected(app('a')) }, port);
    await store.prepare();
    await store.recoverExpiredPlan();
    expect(store.inspection?.app.id).toBe('a');
    expect(store.plan).toBeNull();

    await store.prepare();
    port.list = vi.fn(async () => { throw new Error('inventory unreadable'); });
    await store.recoverExpiredPlan();
    expect(store.error).toBe('inventory unreadable');
    expect(port.inspect).toHaveBeenCalledTimes(1);

    const gone = new AppUninstallStore({ inspection: inspected(app('gone')) }, appPort());
    await gone.prepare();
    await gone.recoverExpiredPlan();
    expect(gone.error).toContain('no longer available');
  });

  it('does not inspect a running or protected app', async () => {
    const port = appPort();
    const store = new AppUninstallStore({}, port);
    await store.inspect(app('a', { is_running: true }));
    await store.inspect(app('b', { is_system_protected: true }));
    expect(port.inspect).not.toHaveBeenCalled();
  });

  it('names the app and each selected item in the confirmation', async () => {
    platformCapabilitiesStore.capabilities = await mockApi.getPlatformCapabilities();
    const { body } = render(ApplicationsView, {
      props: {
        onBack: vi.fn(), initialApps: [app('a')], initialPlan: preview(2),
        initialInspection: inspected(app('a'), [related('one')]),
      },
    });
    platformCapabilitiesStore.reset();
    expect(body).toContain('Uninstall App a');
    const scope = body.slice(body.indexOf('aria-label="App and data this deletes"'));
    expect(scope).toContain('title="/Applications/App a.app"');
    expect(scope).toContain('title="~/Library/Caches/one"');
  });
});

function file(id: string): LargeFileItem {
  return {
    id, name: `${id}.dmg`, display_parent: '~/Downloads', logical_size: 10, allocated_size: 10, modified_at: null,
    kind: 'disk_image', extension: 'dmg',
  };
}

function files(ids: string[]): LargeFileScanResult {
  return { scan_id: 'scan', items: ids.map(file), entries_scanned: 9, cancelled: false, truncated: false } as LargeFileScanResult;
}

const request = { roots: ['downloads'], min_size_bytes: 1, filter: 'all' as const };

function filePort(overrides: Partial<LargeFilesPort> = {}): LargeFilesPort {
  return {
    scan: vi.fn(async () => files(['a', 'b'])),
    cancel: vi.fn(async () => undefined),
    prepare: vi.fn(async (_scan: string, ids: string[]) => preview(ids.length)),
    execute: vi.fn(async () => { throw new Error('unexpected'); }),
    refusal: () => null,
    ...overrides,
  };
}

describe('large file confirmation (#561)', () => {
  it('names exactly the files the plan was made from', async () => {
    const answer = deferred<RemovalPlanPreview>();
    const port = filePort({ prepare: vi.fn(() => answer.promise) });
    const store = new LargeFilesStore(port);
    await store.scan(request);
    store.toggle('a');
    const preparing = store.prepare();
    store.toggle('b');
    store.selectAll();
    store.clear();
    await store.scan(request);
    answer.resolve(preview(1));
    await preparing;
    expect(port.scan).toHaveBeenCalledTimes(1);
    expect(port.prepare).toHaveBeenCalledWith('scan', ['a']);
    expect(store.plannedItems.map((item) => item.id)).toEqual(['a']);
    expect(store.selectedIds).toEqual(['a']);
  });

  it('drops the plan when the selection changes', async () => {
    const store = new LargeFilesStore(filePort());
    await store.scan(request);
    store.selectAll();
    expect(store.selectedBytes).toBe(20);
    await store.prepare();
    store.toggle('b');
    expect(store.plan).toBeNull();
    expect(store.plannedItems).toEqual([]);
    expect(store.selectedBytes).toBe(10);
  });

  it('keeps what a removal left behind, still selected', async () => {
    const store = new LargeFilesStore(filePort({ execute: vi.fn(async () => outcome({ a: true, b: false })) }));
    await store.scan(request);
    store.selectAll();
    await store.prepare();
    await store.execute();
    expect(store.items.map((item) => item.id)).toEqual(['b']);
    expect(store.selectedIds).toEqual(['b']);
    expect(store.selectedBytes).toBe(10);
  });

  it('streams each match once and lets a failed stop be tried again', async () => {
    const done = deferred<LargeFileScanResult>();
    let emit!: (event: LargeFileScanEvent) => void;
    const cancel = vi.fn(async () => { throw new Error('busy'); });
    const store = new LargeFilesStore(filePort({
      cancel, scan: vi.fn((_request, onEvent) => { emit = onEvent; return done.promise; }),
    }));
    const scanning = store.scan(request);
    emit({ type: 'started', scan_id: 'scan' } as LargeFileScanEvent);
    emit({ type: 'item_found', item: file('a') } as LargeFileScanEvent);
    emit({ type: 'item_found', item: file('a') } as LargeFileScanEvent);
    expect(store.items).toHaveLength(1);
    await store.cancel();
    expect(store.isStopping).toBe(false);
    await store.cancel();
    expect(cancel).toHaveBeenCalledTimes(2);
    done.resolve(files(['a']));
    await scanning;
    emit({ type: 'item_found', item: file('late') } as LargeFileScanEvent);
    expect(store.items.map((item) => item.id)).toEqual(['a']);
  });
});

describe('plan scope list', () => {
  it('mounts only the rows in view but keeps the height of the whole scope', () => {
    const rows = Array.from({ length: 10_000 }, (_, index) => ({ id: `${index}`, path: `/p/${index}`, size: '1 MB' }));
    const { body } = render(PlanScopeList, { props: { rows, label: 'Files this deletes' } });
    expect(body).toContain('title="/p/0"');
    const mounted = body.match(/title="\/p\//g)?.length ?? 0;
    expect(mounted).toBeLessThan(30);
    expect(body).toContain(`height: ${(10_000 - mounted) * 22}px`);
  });
});
