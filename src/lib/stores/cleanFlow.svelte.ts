import type { CleanResult, CleanupQuitPreview, DeveloperArtifact, PlanPreview, ScanItem } from '../models/types';
import { isActionable } from '../utils/cleanup';
import type { ProjectCleanOutcome } from '../utils/cleanResult';
import { quitAndRescan } from '../utils/cleanupQuit';
import { describeError } from '../utils/errors';
import { tauriPreviewCleanupQuit, tauriSetMainWindowWorking, tauriTerminateMemoryGroup } from '../utils/tauri';
import { cachePiles, type Pile } from '../utils/cachePiles';
import { cleanSources, projectNames } from '../utils/cleanReport';
import { leftOutNote } from '../utils/removalPlan';
import { cleanReportStore } from './cleanReport.svelte';
import { memoryStore } from './memory.svelte';
import { projectCleanupStore, type PreparedProjects } from './projectCleanup.svelte';
import { scanStore } from './scan.svelte';

interface Review {
  /** The scan the plan came from; null when only project folders are deleted. */
  scanId: string | null;
  plan: PlanPreview | null;
  /** The project folders in this question, already held by the backend. */
  projects: PreparedProjects | null;
  /** Which chosen project folders are not in it, and why. */
  projectsLeftOut: string | null;
}

const everyScannedItem = (): ScanItem[] =>
  scanStore.lastScan?.categories.flatMap((category) => category.items) ?? [];

/** Closing the window while it runs a Clean only hides it (#633). */
function keepWindow(working: boolean): void {
  // Without it a closed window ends the run early; the run itself still works.
  void tauriSetMainWindowWorking(working).catch(() => {});
}

/**
 * One Clean, from the button to its result (#579). Home cleans caches and
 * project build output together and always names them first; Caches, and each
 * kind of cache, clean what is selected on their own page. Either way a run
 * deletes exactly what was frozen when the person asked (#547), never the
 * selection at a later moment, and it deletes nothing until the backend has
 * agreed to both of its halves.
 */
export class CleanFlow {
  review = $state<Review | null>(null);
  isPreparing = $state(false);
  /** Why an approved run stopped before it deleted anything. */
  refusal = $state<string | null>(null);
  /** From the first removal to the finished report, both halves included. */
  isRunning = $state(false);
  /** The tools whose caches this run removes, for its scene. */
  piles = $state.raw<Pile[]>([]);

  quitPreview = $state<CleanupQuitPreview | null>(null);
  quitBusy = $state(false);
  quitProgress = $state('');
  isPreviewingQuit = $state(false);
  private quitCancelled = false;

  /**
   * `reach` names the items this flow may touch. A page that shows part of the
   * scan passes its own, so a selection made elsewhere never joins its run.
   */
  constructor(
    private readonly scope: 'everything' | 'caches',
    private readonly reach: () => readonly ScanItem[] = everyScannedItem
  ) {}

  get items(): readonly ScanItem[] {
    return this.reach();
  }

  /** The cache items this run would remove. */
  get selectedItems(): ScanItem[] {
    return this.items.filter((item) => scanStore.selectedMap[item.id] && isActionable(item));
  }

  /** The project folders this run would remove. */
  get selectedProjects(): DeveloperArtifact[] {
    return this.scope === 'everything' ? projectCleanupStore.selectedItems : [];
  }

  get runningItems(): ScanItem[] {
    return this.items.filter((item) => item.owner_running && isActionable(item));
  }

  get isWorking(): boolean {
    return this.isRunning || scanStore.isCleaning || projectCleanupStore.phase === 'cleaning';
  }

  /** Whether the open review can still run: a newer scan retires its plan. */
  get reviewExpired(): boolean {
    const review = this.review;
    if (!review) return false;
    return review.plan !== null && (review.scanId !== scanStore.lastScan?.scan_id || !scanStore.canClean);
  }

  async start(): Promise<void> {
    if (this.isPreparing || this.isWorking) return;
    this.isPreparing = true;
    this.refusal = null;
    try {
      const projects = await this.prepareProjects();
      const projectsLeftOut = this.projectsLeftOut(projects);
      const items = this.selectedItems;
      if (items.length === 0) {
        if (projects) this.review = { scanId: null, plan: null, projects, projectsLeftOut };
        return;
      }
      const scanId = scanStore.lastScan?.scan_id;
      if (!scanId || !scanStore.canClean) return;
      const plan = await scanStore.prepareCleanup(items);
      if (!plan || scanStore.lastScan?.scan_id !== scanId || !scanStore.canClean) return;
      if (plan.requires_confirmation || this.scope === 'everything') {
        this.review = { scanId, plan, projects, projectsLeftOut };
      } else await this.run(plan, false, projects);
    } finally {
      this.isPreparing = false;
    }
  }

  /**
   * Holds the chosen project folders from a list recent enough to act on.
   * Projects may have looked at other folders since, or somebody worked in
   * one, so what is refused is worth one new look: nobody has been asked yet,
   * and the question names what it finds.
   */
  private async prepareProjects(): Promise<PreparedProjects | null> {
    if (this.scope !== 'everything') return null;
    if (projectCleanupStore.isOutdated) await projectCleanupStore.refresh();
    const prepared = await projectCleanupStore.prepare();
    if (prepared && prepared.plan.left_out.length === 0) return prepared;
    if (projectCleanupStore.selectedItems.length === 0) return prepared;
    await projectCleanupStore.refresh();
    return projectCleanupStore.prepare();
  }

  private projectsLeftOut(prepared: PreparedProjects | null): string | null {
    if (this.scope !== 'everything') return null;
    if (prepared) return leftOutNote(projectCleanupStore.selectedItems, prepared.plan);
    const { error } = projectCleanupStore;
    return error && `Your project folders are not part of this. ${error}`;
  }

  /** Looks around again. Why the last run did not start is no news then. */
  lookAgain() {
    this.refusal = null;
    void scanStore.runScan();
    void projectCleanupStore.refresh();
  }

  cancelReview() {
    this.review = null;
  }

  /** Runs only the reviewed units, even if more were selected meanwhile. */
  async confirmReview(): Promise<boolean> {
    if (!this.review || this.reviewExpired) return false;
    const { plan, projects } = this.review;
    this.review = null;
    return this.run(plan, true, projects);
  }

  /** Caches first, then project output, then one report for both. */
  private async run(plan: PlanPreview | null, confirmed: boolean, approved: PreparedProjects | null): Promise<boolean> {
    this.isRunning = true;
    keepWindow(true);
    cleanReportStore.clear();
    try {
      // Both halves were approved together, so neither starts alone.
      const prepared = approved && (await projectCleanupStore.renew(approved));
      if (approved && !prepared) {
        this.refusal = `Nothing was deleted. ${projectCleanupStore.error ?? 'The project folders changed.'}`;
        return false;
      }
      const projects = approved?.items ?? [];
      const planned = new Set(plan?.targets.map((target) => target.item_id));
      const items = this.items.filter((item) => planned.has(item.id));
      // The scan after the clean replaces these, and with them whose cache it was.
      const frozen = { sources: cleanSources(items), projectNames: projectNames(projects) };
      let caches: CleanResult | null = null;
      if (plan) {
        this.piles = cachePiles(items);
        caches = await scanStore.executePreparedPlan(plan, confirmed);
        if (!caches) {
          // The person approved both parts, so say what did not happen too.
          if (projects.length > 0) {
            cleanReportStore.show({ ...frozen, caches, projects: { removal: null, error: 'Project build output was kept, because cleaning caches did not finish.' } });
          }
          return false;
        }
      }
      cleanReportStore.show({ ...frozen, caches, projects: await this.cleanProjects(prepared) });
      void memoryStore.refreshDisk();
      return true;
    } finally {
      this.isRunning = false;
      keepWindow(false);
    }
  }

  private async cleanProjects(prepared: PreparedProjects | null): Promise<ProjectCleanOutcome | null> {
    if (!prepared) return null;
    const removal = await projectCleanupStore.execute(prepared);
    return removal
      ? { removal, error: null }
      : { removal: null, error: projectCleanupStore.error ?? 'Project build output was not removed.' };
  }

  async previewQuit(): Promise<void> {
    const scan = scanStore.lastScan;
    // Both the summary and the guidance list can ask; one review at a time.
    if (!scan || !scanStore.canClean || this.isPreparing) return;
    this.isPreparing = true;
    this.isPreviewingQuit = true;
    try {
      this.quitProgress = '';
      this.quitPreview = await tauriPreviewCleanupQuit(scan.scan_id, this.runningItems.map((item) => item.id));
    } catch (error) {
      scanStore.error = describeError(error);
    } finally {
      this.isPreparing = false;
      this.isPreviewingQuit = false;
    }
  }

  cancelQuit() {
    this.quitCancelled = true;
    if (!this.quitBusy) this.quitPreview = null;
  }

  async confirmQuit(): Promise<void> {
    const preview = this.quitPreview;
    if (!preview || preview.scan_id !== scanStore.lastScan?.scan_id || !scanStore.canClean) {
      this.quitProgress = 'The scan changed. Close this dialog and try again.';
      return;
    }
    this.quitBusy = true;
    this.quitCancelled = false;
    try {
      const items = await quitAndRescan(preview, {
        quit: (lease) => tauriTerminateMemoryGroup(lease, 'graceful'),
        scan: () => scanStore.runScan(),
        cancelled: () => this.quitCancelled,
        progress: (message) => { this.quitProgress = message; },
      });
      if (this.quitCancelled) { this.quitPreview = null; return; }
      if (!items.length) { this.quitProgress = 'No reviewed caches are ready. Check the latest scan.'; return; }
      const scanId = scanStore.lastScan?.scan_id;
      // Provider units can still require review after their owner exits and
      // therefore are not preselected by the fresh scan.
      for (const item of items) scanStore.setItemSelected(item.id, true);
      const plan = await scanStore.prepareCleanup(items);
      if (this.quitCancelled) { this.quitPreview = null; return; }
      if (plan && scanId && scanStore.lastScan?.scan_id === scanId && scanStore.canClean) {
        this.quitPreview = null;
        // Always review newly available targets after a quit; the original
        // dialog authorized app shutdown, not an unseen deletion plan. It named
        // only these apps' caches, so project output never joins here (#547).
        this.review = { scanId, plan, projects: null, projectsLeftOut: null };
      } else {
        this.quitProgress = scanStore.error ?? 'The caches changed. Close this dialog and check the latest scan.';
      }
    } catch (error) {
      this.quitProgress = describeError(error);
    } finally {
      this.quitBusy = false;
    }
  }

  /**
   * The page closed: a quit that is still running stops at its next step, and
   * a report the person has seen goes with the page. A run that is still
   * working reports on whichever page is open when it ends.
   */
  dispose() {
    this.quitCancelled = true;
    if (!this.isRunning) cleanReportStore.clear();
  }
}
