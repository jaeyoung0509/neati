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
  expires_at: Math.floor(Date.now() / 1000) + 300, size_is_lower_bound: false, left_out: [],
});

const released = { terminated_count: 1, outcome: 'released' as const, fresh_lease_id: null };

function outcome(items: Record<string, boolean>): RemovalResult {
  const entries = Object.entries(items);
  const removed = entries.filter(([, gone]) => gone).length;
  return {
    removed_count: removed, partial_count: 0, failed_count: entries.length - removed, skipped_count: 0, removed_allocated_size: 0,
    items: entries.map(([item_id, gone]) => ({ item_id, status: gone ? 'success' : 'failed', message: gone ? 'Removed' : 'In use' })),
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
    previewQuit: vi.fn(async (id: string) => ({ name: id, lease_ids: [`lease-${id}`] })),
    quit: vi.fn(async () => released),
    refusal: () => null,
    canUninstall: () => true,
    ...overrides,
  };
}

describe('uninstall confirmation (#561, #604)', () => {
  it('prepares and deletes exactly what was ticked when the person answered', async () => {
    const answer = deferred<RemovalPlanPreview>();
    const port = appPort({ prepare: vi.fn(() => answer.promise), execute: vi.fn(async () => outcome({ a: true, one: true })) });
    const store = new AppUninstallStore({ apps: [app('a'), app('b')], inspection: inspected(app('a'), [related('one'), related('two')]) }, port);
    store.toggleRelated('two');
    const running = store.uninstall();
    store.toggleRelated('two');
    store.dismiss();
    await store.ask(app('b'));
    expect(await store.load()).toBe(false);
    answer.resolve(preview(2));
    await running;
    expect(port.prepare).toHaveBeenCalledWith('insp-a', ['one']);
    expect(port.execute).toHaveBeenCalledTimes(1);
    expect(port.inspect).not.toHaveBeenCalled();
    expect(store.apps.map((item) => item.id)).toEqual(['b']);
    expect(store.asked).toBeNull();
    expect(store.removal?.removed_count).toBe(2);
  });

  it('deletes nothing when the plan covers something else than the question', async () => {
    const port = appPort({ prepare: vi.fn(async () => preview(3)) });
    const store = new AppUninstallStore({ apps: [app('a')], inspection: inspected(app('a'), [related('one')]) }, port);
    await store.uninstall();
    expect(port.execute).not.toHaveBeenCalled();
    expect(store.error).toContain('Some of these files changed');
    expect(store.asked?.id).toBe('a');
  });

  it('keeps an app in the list when only its data was removed', async () => {
    const port = appPort({ execute: vi.fn(async () => outcome({ a: false, one: true })) });
    const store = new AppUninstallStore({ apps: [app('a')], inspection: inspected(app('a'), [related('one')]) }, port);
    await store.uninstall();
    expect(store.apps).toHaveLength(1);
    expect(store.removal?.failed_count).toBe(1);
  });

  it('ticks only data that is certainly the app’s own', async () => {
    const doubtful = { ...related('maybe'), confidence: 'medium' as const, selected_by_default: false };
    const store = new AppUninstallStore({}, appPort({ inspect: vi.fn(async () => inspected(app('a'), [related('one'), doubtful])) }));
    await store.ask(app('a'));
    expect(store.selectedRelatedIds).toEqual(['one']);
  });

  it('forgets an answer that arrives after the question was closed', async () => {
    const answer = deferred<AppUninstallInspection>();
    const store = new AppUninstallStore({}, appPort({ inspect: vi.fn(() => answer.promise) }));
    const asking = store.ask(app('a'));
    store.dismiss();
    answer.resolve(inspected(app('a')));
    await asking;
    expect(store.asked).toBeNull();
    expect(store.inspection).toBeNull();
  });

  it('quits a running app as its own question and deletes nothing for it', async () => {
    const port = appPort({
      list: vi.fn(async () => ({ apps: [app('new-id', { display_path: '/Applications/App a.app' })], quality: 'fresh' as const, skipped_entry_count: 0, incomplete_reasons: [] })),
    });
    const store = new AppUninstallStore({}, port);
    await store.ask(app('a', { is_running: true }));
    expect(store.quitting?.app.id).toBe('a');
    expect(port.inspect).not.toHaveBeenCalled();
    expect(port.quit).not.toHaveBeenCalled();
    await store.quitAndAsk();
    expect(port.quit).toHaveBeenCalledTimes(1);
    expect(store.quitting).toBeNull();
    expect(port.inspect).toHaveBeenCalledWith('new-id');
    expect(port.prepare).not.toHaveBeenCalled();
    expect(port.execute).not.toHaveBeenCalled();
  });

  it('stays on the quit question when the app does not close', async () => {
    const port = appPort({ quit: vi.fn(async () => ({ ...released, outcome: 'still_listening' as const })) });
    const store = new AppUninstallStore({}, port);
    await store.ask(app('a', { is_running: true }));
    await store.quitAndAsk();
    expect(store.error).toContain('still running');
    expect(store.quitting).not.toBeNull();
    expect(port.list).not.toHaveBeenCalled();
  });

  it('never asks about a protected app or where uninstalling is unavailable', async () => {
    const port = appPort();
    await new AppUninstallStore({}, port).ask(app('b', { is_system_protected: true }));
    await new AppUninstallStore({}, { ...port, canUninstall: () => false }).ask(app('a'));
    expect(port.inspect).not.toHaveBeenCalled();
  });

  it('names the app and each file in the confirmation', async () => {
    platformCapabilitiesStore.capabilities = await mockApi.getPlatformCapabilities();
    const { body } = render(ApplicationsView, {
      props: { initialApps: [app('a')], initialInspection: inspected(app('a'), [related('one')]) },
    });
    platformCapabilitiesStore.reset();
    const scope = body.slice(body.indexOf('Uninstall App a?'));
    expect(scope).toContain('/Applications/App a.app');
    expect(scope).toContain('~/Library/Caches/one');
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
