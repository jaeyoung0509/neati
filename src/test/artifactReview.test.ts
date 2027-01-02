import { describe, expect, it, vi } from 'vitest';
import type {
  DeveloperArtifact,
  DeveloperArtifactScanEvent,
  DeveloperArtifactScanResult,
  DeveloperWorkspace,
  RemovalPlanPreview,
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
    other_files: [], ...extra,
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

const plan = (count: number): RemovalPlanPreview => ({
  id: 'plan', item_count: count, logical_size: 10, allocated_size: 10, expires_at: 0, size_is_lower_bound: false, left_out: [],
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

  it('asks only about what still goes, and says what stays', async () => {
    const message = 'Skipped because it changed.';
    const store = new ArtifactReviewStore(scanned([artifact('a'), artifact('b'), artifact('c')]), port({
      prepare: async () => ({ ...plan(1), left_out: ['b', 'c'].map((item_id) => ({ item_id, status: 'skipped' as const, message })) }),
    }));
    store.selectAll();
    await store.prepare();
    expect(store.plannedItems.map((item) => item.id)).toEqual(['a']);
    expect(store.leftOut).toBe('b and c stay. Skipped because it changed.');
    store.dismissPlan();
    expect(store.leftOut).toBeNull();
  });

  const gone = (item_id: string) => ({ item_id, status: 'skipped' as const, message: 'It was already gone.', already_gone: true });

  it('asks nothing when every folder stays, and says why for each', async () => {
    const stays = (item_id: string, message: string) => ({ item_id, status: 'skipped' as const, message });
    const store = new ArtifactReviewStore(scanned([artifact('a'), artifact('b')]), port({
      prepare: async () => ({ ...plan(0), left_out: [stays('a', 'It changed.'), stays('b', 'It holds notes.')] }),
    }));
    store.selectAll();
    await store.prepare();
    expect(store.plan).toBeNull();
    expect(store.leftOut).toBe('a stays. It changed. b stays. It holds notes.');
    expect(store.selectedIds, 'the choice is still there').toEqual(['a', 'b']);
    store.toggle(store.items[0]);
    expect(store.leftOut, 'another choice is another question').toBeNull();
  });

  it('takes what is gone off the list instead of calling it kept', async () => {
    const removed = vi.fn();
    const store = new ArtifactReviewStore(scanned([artifact('a'), artifact('b')]), port({
      prepare: async () => ({ ...plan(1), left_out: [gone('a')] }), removed,
    }));
    store.selectAll();
    await store.prepare();
    expect(store.plannedItems.map((item) => item.id)).toEqual(['b']);
    expect(store.leftOut).toBe('a is already gone.');
    expect(store.items.map((item) => item.id)).toEqual(['b']);
    expect(removed, 'Home offers it no longer either').toHaveBeenCalledOnce();
  });

  it('asks for a new scan also when one folder was gone before the question', async () => {
    const units = artifact('units', { path: '/p/b/target/old units' });
    const store = new ArtifactReviewStore(scanned([artifact('a'), units, artifact('whole', { path: '/p/b/target' })]), port({
      prepare: async () => ({ ...plan(1), left_out: [gone('a')] }),
      execute: async () => ({
        removed_count: 1, partial_count: 0, failed_count: 0, skipped_count: 0, removed_allocated_size: 10, size_is_lower_bound: false,
        items: [{ item_id: 'units', status: 'success', message: 'Removed' }, gone('a')],
      }),
    }));
    store.toggle(store.items[0]);
    store.toggle(store.items[1]);
    await store.prepare();
    expect(store.items.map((item) => item.id)).toEqual(['units', 'whole']);
    await store.execute();
    // The whole folder lost a part and left the list with it. It is still there.
    expect(store.items).toEqual([]);
    expect(store.relatedScopesChanged).toBe(true);
    expect(store.emptied).toBe('unclear');
  });

  it('tells a list that everything left from one that never held anything', async () => {
    const answer = (extra: Partial<RemovalResult>): RemovalResult => ({
      removed_count: 0, partial_count: 0, failed_count: 0, skipped_count: 0, removed_allocated_size: 0, size_is_lower_bound: false, items: [], ...extra,
    });
    const finished = async (items: DeveloperArtifact[], result: RemovalResult) => {
      const store = new ArtifactReviewStore(scanned(items), port({ execute: async () => result }));
      store.toggle(items[0]);
      await store.prepare();
      await store.execute();
      return store;
    };
    const success = { item_id: 'a', status: 'success' as const, message: 'Removed' };
    const all = await finished([artifact('a')], answer({ removed_count: 1, items: [success] }));
    expect(all.emptied).toBe('gone');
    expect((await finished([artifact('a')], answer({ items: [gone('a')] }))).emptied).toBe('gone');
    // Some of it may still be there, so only a scan can tell.
    const half = await finished([artifact('a')], answer({ partial_count: 1, items: [{ ...success, status: 'partial' }] }));
    expect(half.emptied).toBe('unclear');
    const around = await finished([artifact('a', { path: '/p/a/target/types' }), artifact('whole', { path: '/p/a/target' })], answer({ removed_count: 1, items: [success] }));
    expect(around.emptied).toBe('unclear');
    // A folder out of view says nothing about the ones in view.
    all.limitTo(['/p/other']);
    expect(all.emptied).toBeNull();
    expect(new ArtifactReviewStore(scanned([]), port()).emptied).toBeNull();
  });

  it('keeps what a partly failed removal left behind', async () => {
    const removed = vi.fn();
    const result: RemovalResult = {
      removed_count: 1, partial_count: 0, failed_count: 1, skipped_count: 0, removed_allocated_size: 10, size_is_lower_bound: false,
      items: [
        { item_id: 'a', status: 'success', message: 'Removed' },
        { item_id: 'b', status: 'failed', message: 'In use' },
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

  it.each([
    ['a size that is only partly known', { status: 'measurement_incomplete' as const }, ['partial']],
    ['files that no build wrote', { other_files: ['notes.md'] }, ['other-files']],
    ['a folder nobody could look through', { other_files: null }, ['unclear']],
  ])('asks about %s before deleting', async (_what, extra, asked) => {
    const execute = vi.fn<ArtifactReviewPort['execute']>();
    const store = new ArtifactReviewStore(scanned([artifact('a', extra)]), port({ execute }));
    store.toggle(store.items[0]);
    await store.prepare();
    expect(store.consents.map((consent) => consent.id)).toEqual(asked);
    await store.execute();
    expect(execute).not.toHaveBeenCalled();
    expect(store.error).toContain('Agree');
    store.consented = true;
    await store.execute();
    expect(execute).toHaveBeenCalledOnce();
  });
});

describe('project folders (#486, #556)', () => {
  const folder = (id: string): DeveloperWorkspace => ({ id, name: id, path: `/p/${id}`, display_path: `~/${id}` }) as DeveloperWorkspace;

  /** Every scanned folder holds one build output. */
  function world(saved: string[]) {
    const review = new ArtifactReviewStore(null, port({
      scan: vi.fn(async (ids: string[]) =>
        scanned(ids.map((id) => artifact(id, { workspace_id: id, path: `/p/${id}/target` })))),
    }));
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

  async function twoFolders() {
    const { folders, review } = world(['/p/one', '/p/two']);
    await folders.restore();
    review.selectAll();
    return { folders, review };
  }

  it('takes a removed folder out of the selection and the next plan', async () => {
    const { folders, review } = await twoFolders();
    expect(review.selectedIds).toEqual(['one', 'two']);
    await folders.remove('one');
    expect(review.items.map((item) => item.id)).toEqual(['two']);
    expect(review.selectedIds).toEqual(['two']);
    expect(review.selectedBytes).toBe(10);
    await review.prepare();
    expect(review.plannedItems.map((item) => item.id)).toEqual(['two']);

    await folders.remove('two');
    expect(review.items).toEqual([]);
    expect(review.selectedIds).toEqual([]);
    expect(review.plan).toBeNull();
    await review.prepare();
    expect(review.plan, 'nothing is left to prepare').toBeNull();
  });

  it('drops a plan that names a folder which left the list', async () => {
    const { folders, review } = await twoFolders();
    await review.prepare();
    expect(review.plannedItems).toHaveLength(2);
    await folders.remove('one');
    expect(review.plan).toBeNull();
    expect(review.plannedItems).toEqual([]);
  });

  it('drops a plan that arrives after its folder left', async () => {
    const answer = deferred<ReturnType<typeof plan>>();
    const review = new ArtifactReviewStore(
      scanned([artifact('a', { path: '/p/one/target' })]),
      port({ prepare: () => answer.promise })
    );
    review.toggle(review.items[0]);
    const prepared = review.prepare();
    review.limitTo([]);
    answer.resolve(plan(1));
    await prepared;
    expect(review.plan).toBeNull();
  });

  it('shows and deletes only what the ticked folders hold, and forgets no tick', async () => {
    const { folders, review } = await twoFolders();
    folders.toggle('one');
    expect(review.items.map((item) => item.id)).toEqual(['two']);
    expect(review.selectedIds).toEqual(['two']);
    folders.toggle('one');
    expect(review.selectedIds).toEqual(['one', 'two']);
  });

  it('keeps what another listed folder also holds', async () => {
    const { folders, review } = world(['/p/one', '/p/one/app']);
    await folders.restore();
    await folders.remove('one/app');
    expect(review.items.map((item) => item.path)).toEqual(['/p/one/target', '/p/one/app/target']);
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
