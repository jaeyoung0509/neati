import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { CleanFlow } from '../lib/stores/cleanFlow.svelte';
import { projectCleanupStore } from '../lib/stores/projectCleanup.svelte';
import { scanStore } from '../lib/stores/scan.svelte';

const plan = (ids: string[]) =>
  ({ requires_confirmation: false, targets: ids.map((item_id) => ({ item_id })) }) as never;
const project = (id: string) => ({ id }) as never;

/** What a person approves is what a Clean removes, no more and no less (#547). */
describe('one Clean, from the button to its result', () => {
  let selectedProjects: never[];
  const cleanProjects = vi.fn();
  const executePlan = vi.fn();
  const preparePlan = vi.fn();

  beforeEach(() => {
    selectedProjects = [project('p1')];
    cleanProjects.mockReset().mockResolvedValue({ outcomes: [] });
    executePlan.mockReset().mockResolvedValue({ items: [] });
    preparePlan.mockReset().mockResolvedValue(plan(['c1']));
    scanStore.lastScan = { scan_id: 'scan-1', categories: [] } as never;
    vi.spyOn(scanStore, 'canClean', 'get').mockReturnValue(true);
    vi.spyOn(scanStore, 'prepareCleanup').mockImplementation(preparePlan);
    vi.spyOn(scanStore, 'executePreparedPlan').mockImplementation(executePlan);
    vi.spyOn(projectCleanupStore, 'selectedItems', 'get').mockImplementation(() => selectedProjects);
    vi.spyOn(projectCleanupStore, 'clean').mockImplementation(cleanProjects);
    vi.spyOn(CleanFlow.prototype, 'selectedItems', 'get').mockReturnValue([{ id: 'c1' }] as never);
  });
  afterEach(() => {
    vi.restoreAllMocks();
    scanStore.lastScan = null;
  });

  it('names caches and projects first on Home, and deletes nothing before the answer', async () => {
    const flow = new CleanFlow('everything');
    await flow.start();
    expect(flow.review?.projects.map((item) => item.id)).toEqual(['p1']);
    expect(executePlan).not.toHaveBeenCalled();
    expect(cleanProjects).not.toHaveBeenCalled();
    flow.cancelReview();
    expect(await flow.confirmReview()).toBe(false);
    expect(executePlan).not.toHaveBeenCalled();
  });

  it('removes the projects the review named, not the ones selected since', async () => {
    const flow = new CleanFlow('everything');
    await flow.start();
    selectedProjects = [project('p1'), project('later')];
    expect(await flow.confirmReview()).toBe(true);
    expect(cleanProjects).toHaveBeenCalledExactlyOnceWith(['p1']);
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
    expect(flow.projectOutcome?.error).toContain('kept');
  });

  it('never touches projects from the Caches page', async () => {
    const flow = new CleanFlow('caches');
    await flow.start();
    expect(executePlan).toHaveBeenCalledOnce();
    expect(cleanProjects).not.toHaveBeenCalled();
    expect(flow.projectOutcome).toBeNull();
  });
});
