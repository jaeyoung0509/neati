import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { CleanFlow } from '../lib/stores/cleanFlow.svelte';
import { cleanReportStore } from '../lib/stores/cleanReport.svelte';
import { memoryStore } from '../lib/stores/memory.svelte';
import { projectCleanupStore } from '../lib/stores/projectCleanup.svelte';
import { scanStore } from '../lib/stores/scan.svelte';
import * as tauri from '../lib/utils/tauri';

const plan = (ids: string[]) =>
  ({ requires_confirmation: false, targets: ids.map((item_id) => ({ item_id })) }) as never;
const project = (id: string, project_name = id) => ({ id, project_name, path: `/p/${project_name}`, kind: 'cargo_target' }) as never;
const changed = (item_id: string) => ({ item_id, status: 'skipped', message: 'It changed.' });
/** What the backend agreed to remove, as the store hands it on. */
const held = (items: readonly { id: string }[], scanId = 'projects-1', leftOut: readonly { id: string }[] = []) =>
  ({
    scanId, items, chosen: [...items, ...leftOut],
    plan: { id: `plan-${scanId}`, left_out: leftOut.map(({ id }) => changed(id)) },
  }) as never;

/** What a person approves is what a Clean removes, no more and no less (#547). */
describe('one Clean, from the button to its result', () => {
  let selectedProjects: never[];
  let outdated: boolean;
  const prepareProjects = vi.fn();
  const renewProjects = vi.fn();
  const cleanProjects = vi.fn();
  const refreshProjects = vi.fn();
  const executePlan = vi.fn();
  const preparePlan = vi.fn();

  beforeEach(() => {
    selectedProjects = [project('p1')];
    outdated = false;
    prepareProjects.mockReset().mockImplementation(async () => (selectedProjects.length > 0 ? held(selectedProjects) : null));
    renewProjects.mockReset().mockImplementation(async (prepared: unknown) => prepared);
    refreshProjects.mockReset().mockResolvedValue(undefined);
    cleanProjects.mockReset().mockResolvedValue({ items: [], removed_count: 0, partial_count: 0, failed_count: 0, skipped_count: 0, removed_allocated_size: 0 });
    executePlan.mockReset().mockResolvedValue({ items: [] });
    preparePlan.mockReset().mockResolvedValue(plan(['c1']));
    scanStore.lastScan = { scan_id: 'scan-1', categories: [] } as never;
    vi.spyOn(scanStore, 'canClean', 'get').mockReturnValue(true);
    vi.spyOn(scanStore, 'prepareCleanup').mockImplementation(preparePlan);
    vi.spyOn(scanStore, 'executePreparedPlan').mockImplementation(executePlan);
    vi.spyOn(projectCleanupStore, 'selectedItems', 'get').mockImplementation(() => selectedProjects);
    vi.spyOn(projectCleanupStore, 'items', 'get').mockImplementation(() => selectedProjects);
    vi.spyOn(projectCleanupStore, 'isOutdated', 'get').mockImplementation(() => outdated);
    vi.spyOn(projectCleanupStore, 'refresh').mockImplementation(refreshProjects);
    vi.spyOn(projectCleanupStore, 'prepare').mockImplementation(prepareProjects);
    vi.spyOn(projectCleanupStore, 'renew').mockImplementation(renewProjects);
    vi.spyOn(projectCleanupStore, 'execute').mockImplementation(cleanProjects);
    vi.spyOn(memoryStore, 'refreshDisk').mockResolvedValue();
    vi.spyOn(CleanFlow.prototype, 'selectedItems', 'get').mockReturnValue([{ id: 'c1' }] as never);
  });
  afterEach(() => {
    vi.restoreAllMocks();
    scanStore.lastScan = null;
    projectCleanupStore.error = null;
    cleanReportStore.clear();
  });

  it('names caches and projects first on Home, and deletes nothing before the answer', async () => {
    const flow = new CleanFlow('everything');
    await flow.start();
    expect(flow.review?.projects?.items.map((item) => item.id)).toEqual(['p1']);
    expect(executePlan).not.toHaveBeenCalled();
    expect(cleanProjects).not.toHaveBeenCalled();
    flow.cancelReview();
    expect(await flow.confirmReview()).toBe(false);
    expect(executePlan).not.toHaveBeenCalled();
  });

  it('keeps the window from the first removal to the report, and lets it go after a failure too', async () => {
    const working = vi.spyOn(tauri, 'tauriSetMainWindowWorking').mockResolvedValue();
    cleanProjects.mockImplementation(async () => {
      expect(working.mock.calls).toEqual([[true]]);
      throw new Error('stopped');
    });
    const flow = new CleanFlow('everything');
    await flow.start();
    expect(working).not.toHaveBeenCalled();
    await expect(flow.confirmReview()).rejects.toThrow('stopped');
    expect(working.mock.calls).toEqual([[true], [false]]);
  });

  it('removes the projects the review named, not the ones selected since', async () => {
    const flow = new CleanFlow('everything');
    const named = held(selectedProjects);
    await flow.start();
    selectedProjects = [project('p1'), project('later')];
    expect(await flow.confirmReview()).toBe(true);
    expect(cleanProjects).toHaveBeenCalledExactlyOnceWith(named);
  });

  it('looks at the project folders again before it asks about an old list', async () => {
    outdated = true;
    refreshProjects.mockImplementation(async () => { selectedProjects = [project('found-now')]; });
    const flow = new CleanFlow('everything');
    await flow.start();
    expect(refreshProjects).toHaveBeenCalledOnce();
    expect(flow.review?.projects?.items.map((item) => item.id)).toEqual(['found-now']);
    expect(flow.review?.projectsLeftOut, 'it was on screen when Clean was pressed').toBe('p1 stays. neati did not find it this time.');
  });

  it('looks once more when Projects has replaced the list, and asks about what it finds', async () => {
    prepareProjects.mockResolvedValueOnce(null);
    const flow = new CleanFlow('everything');
    await flow.start();
    expect(refreshProjects).toHaveBeenCalledOnce();
    expect(flow.review?.projects?.scanId).toBe('projects-1');
    expect(flow.review?.projectsLeftOut).toBeNull();
  });

  it('looks once more when a project changed, and then asks about all of them', async () => {
    selectedProjects = [project('p1'), project('p2')];
    prepareProjects.mockResolvedValueOnce(held([project('p1')], 'projects-1', [project('p2')]));
    const flow = new CleanFlow('everything');
    await flow.start();
    expect(refreshProjects).toHaveBeenCalledOnce();
    expect(flow.review?.projects?.items.map((item) => item.id)).toEqual(['p1', 'p2']);
    expect(flow.review?.projectsLeftOut).toBeNull();
  });

  it('says which project stays when it keeps changing, removes the others, and reports it by name', async () => {
    selectedProjects = [project('p1', 'web'), project('p2', 'app')];
    const rest = held([selectedProjects[0]], 'projects-1', [selectedProjects[1]]);
    prepareProjects.mockResolvedValue(rest);
    cleanProjects.mockResolvedValue({
      removed_count: 1, partial_count: 0, failed_count: 0, skipped_count: 1, removed_allocated_size: 7, size_is_lower_bound: false,
      items: [{ item_id: 'p1', status: 'success', message: 'Permanently removed' }, changed('p2')],
    });
    const flow = new CleanFlow('everything');
    await flow.start();
    expect(refreshProjects).toHaveBeenCalledOnce();
    expect(flow.review?.projectsLeftOut).toBe('app stays. It changed.');
    expect(await flow.confirmReview()).toBe(true);
    expect(cleanProjects).toHaveBeenCalledExactlyOnceWith(rest);
    expect(cleanReportStore.view?.kept).toMatchObject([{ reason: 'It changed.', names: ['app · Rust build output'] }]);
    expect(cleanReportStore.view?.removed[0].items).toMatchObject([{ name: 'web · Rust build output' }]);
  });

  it('says why a folder stays that the second look no longer offers', async () => {
    const [web, app] = [project('p1', 'web'), project('p2', 'app')];
    selectedProjects = [web, app];
    prepareProjects.mockResolvedValueOnce(held([web], 'projects-1', [app]));
    // Every look names the folders its own way.
    refreshProjects.mockImplementation(async () => { selectedProjects = [project('p3', 'web')]; });
    const flow = new CleanFlow('everything');
    await flow.start();
    expect(flow.review?.projects?.items.map((item) => item.id)).toEqual(['p3']);
    expect(flow.review?.projectsLeftOut).toBe('app stays. It changed.');
  });

  it('asks about the caches, or about nothing, when the only folder stays, and says why', async () => {
    const only = project('p1', 'web');
    const offersNoneAfterwards = async () => { selectedProjects = []; };
    prepareProjects.mockImplementation(async () => (selectedProjects.length > 0 ? held([], 'projects-1', [only]) : null));
    refreshProjects.mockImplementation(offersNoneAfterwards);
    selectedProjects = [only];
    const withCaches = new CleanFlow('everything');
    await withCaches.start();
    expect(withCaches.review?.projects).toBeNull();
    expect(withCaches.review?.projectsLeftOut).toBe('Your project folders are not part of this. web stays. It changed.');
    expect(withCaches.refusal).toBeNull();

    vi.spyOn(CleanFlow.prototype, 'selectedItems', 'get').mockReturnValue([]);
    for (const after of [offersNoneAfterwards, async () => {}]) {
      selectedProjects = [only];
      refreshProjects.mockImplementation(after);
      const alone = new CleanFlow('everything');
      await alone.start();
      expect(alone.review).toBeNull();
      expect(alone.refusal).toBe('web stays. It changed.');
    }
  });

  it('blames an unfinished cache clean only for what was going to be removed', async () => {
    selectedProjects = [project('p1', 'web'), project('p2', 'app')];
    prepareProjects.mockResolvedValue(held([selectedProjects[0]], 'projects-1', [selectedProjects[1]]));
    executePlan.mockResolvedValue(null);
    const flow = new CleanFlow('everything');
    await flow.start();
    expect(await flow.confirmReview()).toBe(false);
    expect(cleanReportStore.view?.kept).toMatchObject([{ names: ['web · Rust build output'] }]);
  });

  it('forgets why a run did not start once it looks around again', async () => {
    vi.spyOn(scanStore, 'runScan').mockResolvedValue(undefined as never);
    renewProjects.mockResolvedValue(null);
    const flow = new CleanFlow('everything');
    await flow.start();
    await flow.confirmReview();
    expect(flow.refusal).not.toBeNull();
    flow.lookAgain();
    expect(flow.refusal).toBeNull();
    expect(scanStore.runScan).toHaveBeenCalledOnce();
    expect(refreshProjects).toHaveBeenCalledOnce();
  });

  it('asks about the caches alone, and says why, when the project folders cannot be held', async () => {
    prepareProjects.mockResolvedValue(null);
    projectCleanupStore.error = 'This folder is locked.';
    const flow = new CleanFlow('everything');
    await flow.start();
    expect(flow.review?.projects).toBeNull();
    expect(flow.review?.projectsLeftOut).toBe('Your project folders are not part of this. This folder is locked.');
    expect(await flow.confirmReview()).toBe(true);
    expect(cleanProjects).not.toHaveBeenCalled();
  });

  it('deletes nothing at all when an approved project list can no longer run', async () => {
    renewProjects.mockResolvedValue(null);
    const flow = new CleanFlow('everything');
    await flow.start();
    projectCleanupStore.error = 'The list is too old.';
    expect(await flow.confirmReview()).toBe(false);
    expect(executePlan).not.toHaveBeenCalled();
    expect(cleanProjects).not.toHaveBeenCalled();
    expect(flow.refusal).toBe('Nothing was deleted. The list is too old.');
    expect(cleanReportStore.current).toBeNull();
  });

  it('refuses a review that a newer scan has retired', async () => {
    const flow = new CleanFlow('everything');
    await flow.start();
    scanStore.lastScan = { scan_id: 'scan-2', categories: [] } as never;
    expect(flow.reviewExpired).toBe(true);
    expect(await flow.confirmReview()).toBe(false);
    expect(executePlan).not.toHaveBeenCalled();
    expect(cleanProjects).not.toHaveBeenCalled();
  });

  it('keeps the projects and says so when cleaning caches does not finish', async () => {
    executePlan.mockResolvedValue(null);
    const flow = new CleanFlow('everything');
    await flow.start();
    expect(await flow.confirmReview()).toBe(false);
    expect(cleanProjects).not.toHaveBeenCalled();
    expect(cleanReportStore.current?.projects?.error).toContain('kept');
    // Nothing finished, so the page keeps its own headline over the reason.
    expect(cleanReportStore.view).toMatchObject({ removedBytes: null, headline: null, keptCount: 1 });
  });

  it('keeps a report until the person cleans again or leaves, and a running one past the page', async () => {
    let finish: (value: unknown) => void = () => {};
    executePlan.mockReturnValue(new Promise((resolve) => { finish = resolve; }));
    const flow = new CleanFlow('caches');
    const run = flow.start();
    await vi.waitFor(() => expect(flow.isRunning).toBe(true));
    // The page closes mid-run: the report still arrives, for the next page.
    flow.dispose();
    finish({ items: [], total_reclaimed_bytes: 5, actual_disk_free_delta: null });
    await run;
    expect(flow.isRunning).toBe(false);
    expect(cleanReportStore.view?.removedBytes).toBe(5);
    flow.dispose();
    expect(cleanReportStore.view).toBeNull();
  });

  it('never touches projects from the Caches page', async () => {
    const flow = new CleanFlow('caches');
    await flow.start();
    expect(executePlan).toHaveBeenCalledOnce();
    expect(cleanProjects).not.toHaveBeenCalled();
    expect(cleanReportStore.current?.projects).toBeNull();
  });
});

/** Each kind of cache has its own page, and that page's Clean stops there. */
describe('a Clean from one kind of cache', () => {
  const item = (id: string) => ({
    id, signature_id: id, exists: true, risk: 'safe', size: { logical: 10, allocated: 10 }, owner_running: false,
    disposition: { eligibility: 'auto_cleanable', reason: null, cleanable_bytes: 10 },
  });
  const node = [item('node-1'), item('node-2')];
  const browser = [item('browser-1')];
  const preparePlan = vi.fn();

  beforeEach(() => {
    preparePlan.mockReset().mockResolvedValue(plan(['node-1']));
    scanStore.lastScan = { scan_id: 'scan-1', categories: [{ items: node }, { items: browser }] } as never;
    scanStore.selectedMap = { 'node-1': true, 'node-2': false, 'browser-1': true };
    vi.spyOn(scanStore, 'canClean', 'get').mockReturnValue(true);
    vi.spyOn(scanStore, 'prepareCleanup').mockImplementation(preparePlan);
    vi.spyOn(scanStore, 'executePreparedPlan').mockResolvedValue({ items: [] } as never);
  });
  afterEach(() => {
    vi.restoreAllMocks();
    scanStore.lastScan = null;
    scanStore.selectedMap = {};
  });

  const planned = () => preparePlan.mock.calls.map(([items]) => items.map((entry: { id: string }) => entry.id));

  it('leaves what is selected in every other kind', async () => {
    await new CleanFlow('caches', () => node as never).start();
    expect(planned()).toEqual([['node-1']]);
  });

  it('asks for nothing when only another kind has a selection', async () => {
    scanStore.selectedMap = { 'browser-1': true };
    await new CleanFlow('caches', () => node as never).start();
    expect(preparePlan).not.toHaveBeenCalled();
  });

  it('takes the whole selection from the Caches page itself', async () => {
    await new CleanFlow('caches').start();
    expect(planned()).toEqual([['node-1', 'browser-1']]);
  });
});
