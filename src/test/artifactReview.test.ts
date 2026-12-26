import { describe, expect, it, vi } from 'vitest';
import type {
  DeveloperArtifact,
  DeveloperArtifactScanEvent,
  DeveloperArtifactScanResult,
  DeveloperWorkspace,
  RemovalResult,
} from '../lib/models/types';
import { ArtifactReviewStore, type ArtifactReviewPort } from '../lib/stores/artifactReview.svelte';
import { ProjectFoldersStore, type ProjectFoldersPort } from '../lib/stores/projectFolders.svelte';

function artifact(id: string, extra: Partial<DeveloperArtifact> = {}): DeveloperArtifact {
  return {
    id, workspace_id: 'w', project_name: id, ecosystem: 'rust', kind: 'cargo_target', path: `/p/${id}/target`,
    logical_bytes: 10, allocated_bytes: 10, file_count: 1, newest_mtime: null, rebuild_hint: null, evidence: [],
    ownership: { state: 'verified_generated' }, status: 'complete', incomplete_reason: null,
    selected_by_default: false, reviewable: true, project_last_activity: null, clean_inclusion: 'not_offered',
    ...extra,
  };
}

function scanned(items: DeveloperArtifact[], extra: Partial<DeveloperArtifactScanResult> = {}): DeveloperArtifactScanResult {
  return {
    scan_id: 'scan', items, discovered_count: items.length, measured_count: items.length, skipped_entries: 0,
    cancelled: false, truncated: false, uninspected: [], ...extra,
  };
}

function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (cause: unknown) => void;
  const promise = new Promise<T>((done, fail) => { resolve = done; reject = fail; });
  return { promise, resolve, reject };
}

const plan = (count: number) => ({
  id: 'plan', item_count: count, logical_size: 10, allocated_size: 10, expires_at: 0, size_is_lower_bound: false,
});

function port(overrides: Partial<ArtifactReviewPort> = {}): ArtifactReviewPort {
  return {
    scan: vi.fn(async () => scanned([])),
    cancel: vi.fn(async () => undefined),
    prepare: vi.fn(async (_scan: string, ids: string[]) => plan(ids.length)),
    execute: vi.fn(async () => { throw new Error('unexpected'); }),
    refusal: () => null,
    removed: vi.fn(),
    ...overrides,
  };
}

describe('artifact review (#556)', () => {
  it('follows scripted scan events and ends on the command result', async () => {
    const done = deferred<DeveloperArtifactScanResult>();
    let emit!: (event: DeveloperArtifactScanEvent) => void;
    const store = new ArtifactReviewStore(null, port({
      scan: vi.fn((_ids: string[], onEvent: typeof emit) => { emit = onEvent; return done.promise; }),
    }));
    const scan = store.scan(['w']);
    emit({ type: 'started', scan_id: 'scan', workspace_count: 1 });
    expect(store.activeScanId).toBe('scan');
    emit({ type: 'artifact_measurement_started', artifact_id: 'a', project_name: 'a', kind: 'cargo_target' });
    expect(store.activity).toBe('Measuring a · Rust build output');
    emit({ type: 'artifact_found', artifact: artifact('a') });
    emit({ type: 'artifact_found', artifact: artifact('a') });
    expect(store.items).toHaveLength(1);
    const refused = { path: '/p/x', name: 'x', reason: 'permission_denied' as const, retryable: true };
    emit({ type: 'uninspected', ...refused });
    expect(store.uninspected).toEqual([refused]);

    // The `finished` event never arrived; the result alone preselects.
    done.resolve(scanned([artifact('a', { selected_by_default: true }), artifact('b')]));
    await scan;
    expect(store.selectedIds).toEqual(['a']);
    expect(store.isScanning).toBe(false);

    store.deselectAll();
    emit({ type: 'finished', result: scanned([artifact('a', { selected_by_default: true })]) });
    expect(store.selectedIds, 'a late event keeps the selection').toEqual([]);
  });

  it('selects only what the backend says may be reviewed', async () => {
    const blocked = artifact('blocked', { selected_by_default: true, reviewable: false });
    const partial = artifact('partial', { status: 'measurement_incomplete' });
    const store = new ArtifactReviewStore(null, port({ scan: async () => scanned([blocked, partial, artifact('a')]) }));
    await store.scan(['w']);
    expect(store.selectedIds).toEqual([]);
    store.toggle(blocked);
    expect(store.selectedIds).toEqual([]);
    store.selectAll();
    expect(store.selectedIds).toEqual(['a']);
    store.toggle(partial);
    expect(store.selectedIds).toEqual(['a', 'partial']);
  });

  it('stops once, and can be asked again when stopping failed', async () => {
    const done = deferred<DeveloperArtifactScanResult>();
    const cancel = vi.fn<ArtifactReviewPort['cancel']>()
      .mockRejectedValueOnce(new Error('not running'))
      .mockResolvedValue(undefined);
    const store = new ArtifactReviewStore(null, port({
      cancel,
      scan: vi.fn((_ids: string[], emit: (event: DeveloperArtifactScanEvent) => void) => {
        emit({ type: 'started', scan_id: 'scan', workspace_count: 1 });
        return done.promise;
      }),
    }));
    const scan = store.scan(['w']);
    await store.cancel();
    expect(store.error).toBe('not running');
    expect(store.isStopping).toBe(false);
    await store.cancel();
    await store.cancel();
    expect(cancel).toHaveBeenCalledTimes(2);
    done.resolve(scanned([artifact('a', { status: 'scan_cancelled', reviewable: false })], { cancelled: true }));
    await scan;
    expect(store.isStopping).toBe(false);
    expect(store.selectedIds).toEqual([]);
  });

  it('confirms exactly what the plan was made from', async () => {
    const prepared = deferred<ReturnType<typeof plan>>();
    const prepare = vi.fn(() => prepared.promise);
    const store = new ArtifactReviewStore(scanned([artifact('a'), artifact('b')]), port({ prepare }));
    store.toggle(store.items[0]);
    const review = store.prepare();
    // A click while the plan is being made must not change what it names.
    store.toggle(store.items[1]);
    store.deselectAll();
    prepared.resolve(plan(1));
    await review;
    expect(prepare).toHaveBeenCalledWith('scan', ['a']);
    expect(store.plannedItems.map((item) => item.id)).toEqual(['a']);
    expect(store.selectedIds).toEqual(['a']);

    store.toggle(store.items[1]);
    expect(store.plan, 'a new selection drops the old plan').toBeNull();
    expect(store.plannedItems).toEqual([]);
  });

  it('keeps what a partly failed removal left behind', async () => {
    const removed = vi.fn();
    const result: RemovalResult = {
      removed_count: 1, failed_count: 1, skipped_count: 0, removed_allocated_size: 10, size_is_lower_bound: false,
      items: [
        { item_id: 'a', success: true, message: 'Removed' },
        { item_id: 'b', success: false, message: 'In use' },
      ],
    };
    const child = artifact('child', { path: '/p/a/target/types' });
    const store = new ArtifactReviewStore(
      scanned([artifact('a'), artifact('b'), child]),
      port({ execute: async () => result, removed })
    );
    store.toggle(store.items[0]);
    store.toggle(store.items[1]);
    await store.prepare();
    await store.execute();
    expect(store.items.map((item) => item.id)).toEqual(['b']);
    expect(store.selectedIds).toEqual(['b']);
    expect(store.relatedScopesChanged).toBe(true);
    expect(store.removal).toEqual(result);
    expect(store.plan).toBeNull();
    expect(removed).toHaveBeenCalledOnce();
  });

  it('asks about a partial size before deleting', async () => {
    const execute = vi.fn<ArtifactReviewPort['execute']>();
    const store = new ArtifactReviewStore(
      scanned([artifact('a', { status: 'measurement_incomplete' })]),
      port({ execute })
    );
    store.toggle(store.items[0]);
    await store.prepare();
    await store.execute();
    expect(execute).not.toHaveBeenCalled();
    expect(store.error).toContain('partial-measurement');
  });
});

describe('project folders (#486, #556)', () => {
  const folder = (id: string): DeveloperWorkspace => ({ id, name: id, path: `/p/${id}`, display_path: `~/${id}` }) as DeveloperWorkspace;

  function world(saved: string[]) {
    const review = new ArtifactReviewStore(null, port({ scan: vi.fn(async () => scanned([artifact('a')])) }));
    const save = vi.fn(async (next: string[]) => { saved = next; return true; });
    const folderPort: ProjectFoldersPort = {
      restore: async () => ({
        workspaces: saved.filter((path) => path !== '/p/gone').map((path) => folder(path.slice(3))),
        refused: saved.includes('/p/gone') ? [{ path: '/p/gone', reason: 'It is gone.' }] : [],
      }),
      suggest: async () => [],
      pick: async () => folder('new'),
      addSuggested: async (path) => folder(path.slice(3)),
      registerHome: async () => folder('home'),
      saved: () => saved,
      save,
    };
    return { review, save, folders: new ProjectFoldersStore(review, folderPort) };
  }

  it('scans saved folders on arrival and remembers a chosen one', async () => {
    const { folders, review, save } = world(['/p/one', '/p/gone']);
    await folders.restore();
    expect(review.items).toHaveLength(1);
    expect(folders.refusals).toHaveLength(1);
    await folders.choose();
    expect(save).toHaveBeenLastCalledWith(['/p/one', '/p/gone', '/p/new']);
    expect(folders.selectedIds).toEqual(['one', 'new']);
    await folders.forgetRefused('/p/gone');
    expect(save).toHaveBeenLastCalledWith(['/p/one', '/p/new']);
    expect(folders.refusals).toEqual([]);
  });

  it('says when a folder could not be remembered, and keeps it for this visit (#572)', async () => {
    const { folders, review, save } = world(['/p/gone']);
    await folders.restore();
    save.mockResolvedValue(false);
    await folders.choose();
    expect(folders.saveError).toContain('could not be remembered');
    expect(folders.selectedIds).toEqual(['new']);
    expect(review.items).toHaveLength(1);
    await folders.forgetRefused('/p/gone');
    expect(folders.saveError).toContain('/p/gone is still saved');
    expect(folders.refusals).toHaveLength(1);
  });

  it('never remembers the one-off home scan', async () => {
    const { folders, save } = world([]);
    await folders.scanHome();
    expect(folders.selectedIds).toEqual(['home']);
    expect(save).not.toHaveBeenCalled();
  });

  it('drops an open plan with the last folder it came from', async () => {
    const { folders, review } = world(['/p/one']);
    await folders.restore();
    review.toggle(review.items[0]);
    await review.prepare();
    expect(review.plan).not.toBeNull();
    await folders.remove('one');
    expect(review.items).toEqual([]);
    expect(review.plan).toBeNull();
  });
});
