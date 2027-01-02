import type {
  DeveloperArtifact,
  DeveloperArtifactScanEvent,
  DeveloperArtifactScanResult,
  DeveloperArtifactUninspected,
  RemovalPlanPreview,
  RemovalResult,
} from '../models/types';
import { developerArtifactKindLabel, removalConsents } from '../utils/developerArtifactKinds';
import {
  isInFolder,
  nonOverlappingArtifactIds,
  remainingArtifactScopes,
  toggleArtifactSelection,
} from '../utils/developerArtifactSelection';
import { describeError } from '../utils/errors';
import { goneIds, outdatedIds } from '../utils/removalOutcome';
import { leftOutNote, withoutLeftOut } from '../utils/removalPlan';
import {
  refusalForPreview,
  tauriCancelDeveloperArtifactScan,
  tauriExecuteRemovalPlan,
  tauriPrepareDeveloperArtifactCleanup,
  tauriStartDeveloperArtifactScan,
} from '../utils/tauri';
import { projectCleanupStore } from './projectCleanup.svelte';

const nativePort = {
  scan: tauriStartDeveloperArtifactScan,
  cancel: tauriCancelDeveloperArtifactScan,
  /** The person judged each folder here, so no rule is asked again. */
  prepare: (scanId: string, ids: string[]) => tauriPrepareDeveloperArtifactCleanup(scanId, ids, false),
  execute: tauriExecuteRemovalPlan,
  refusal: refusalForPreview,
  /** Clean's own project scan is out of date once a folder here is gone. */
  removed: () => projectCleanupStore.invalidate(),
};

export type ArtifactReviewPort = typeof nativePort;

/**
 * One visit to Projects: the scan, the person's selection, the one-shot plan
 * and its result (#556). The backend decides what may be selected
 * (`reviewable`) and what starts selected (`selected_by_default`). A folder
 * the person took off the list takes everything found in it along: it is
 * neither shown nor deleted, whatever was ticked before.
 */
export class ArtifactReviewStore {
  result = $state<DeveloperArtifactScanResult | null>(null);
  /** The folders the last scan looked through. */
  scannedIds = $state<string[]>([]);
  private found = $state<DeveloperArtifact[]>([]);
  private notChecked = $state<DeveloperArtifactUninspected[]>([]);
  private ticked = $state<string[]>([]);
  /** The folders in view; null until somebody chooses among them. */
  private folders = $state<readonly string[] | null>(null);

  readonly items = $derived(this.found.filter((item) => this.isInView(item.path)));
  readonly uninspected = $derived(this.notChecked.filter((entry) => this.isInView(entry.path)));
  discoveredCount = $state(0);
  measuredCount = $state(0);
  skippedEntries = $state(0);

  readonly selectedIds = $derived.by(() => {
    const shown = new Set(this.items.map((item) => item.id));
    return this.ticked.filter((id) => shown.has(id));
  });
  plan = $state<RemovalPlanPreview | null>(null);
  /** What the plan removes; the confirmation names exactly these. */
  plannedItems = $state<DeveloperArtifact[]>([]);
  /** Which chosen folders there is no question about, and why. */
  leftOut = $state<string | null>(null);
  /** The person agreed to everything in `consents`. */
  consented = $state(false);
  removal = $state<RemovalResult | null>(null);
  /** The removal also took out listed parents or children of what it removed. */
  relatedScopesChanged = $state(false);
  /** What left the list may still be there, whole or in part: only a scan can tell. */
  private listIsShort = $state(false);
  /** Whether everything the scan found in the folders in view has left the list. */
  readonly emptied = $derived.by((): 'gone' | 'unclear' | null => {
    const found = this.result?.items.some((item) => this.isInView(item.path)) ?? false;
    if (!found || this.items.length > 0) return null;
    return this.listIsShort ? 'unclear' : 'gone';
  });

  isScanning = $state(false);
  // Stop is acknowledged at once; the scan ends when the backend confirms.
  isStopping = $state(false);
  isPreparing = $state(false);
  isExecuting = $state(false);
  activeScanId = $state<string | null>(null);
  /** What the scan is doing now, so a long measurement never looks idle. */
  activity = $state('');
  error = $state<string | null>(null);

  readonly busy = $derived(this.isScanning || this.isPreparing || this.isExecuting);
  readonly selectedIdSet = $derived(new Set(this.selectedIds));
  readonly selectedBytes = $derived(
    this.items.reduce((total, item) => (this.selectedIdSet.has(item.id) ? total + item.allocated_bytes : total), 0)
  );
  /** What the plan takes along that its list does not show. */
  readonly consents = $derived(removalConsents(this.plannedItems));

  constructor(
    seed: DeveloperArtifactScanResult | null = null,
    private readonly port: ArtifactReviewPort = nativePort
  ) {
    if (seed) this.show(seed);
  }

  private isInView(path: string): boolean {
    return this.folders === null || this.folders.some((folder) => isInFolder(path, folder));
  }

  /**
   * Shows only what lies in `folders` from now on. Ticks in a folder that
   * leaves count again if it comes back; a plan that names it does not.
   */
  limitTo(folders: readonly string[]) {
    this.folders = folders;
    if (this.plannedItems.some((item) => !this.isInView(item.path))) this.dismissPlan();
  }

  private show(result: DeveloperArtifactScanResult) {
    this.result = result;
    this.found = result.items;
    this.notChecked = result.uninspected ?? [];
    this.discoveredCount = result.discovered_count;
    this.measuredCount = result.measured_count;
    this.skippedEntries = result.skipped_entries;
  }

  /** Shows a finished scan and selects what the backend preselected (#494). */
  private finish(result: DeveloperArtifactScanResult) {
    this.show(result);
    this.ticked = nonOverlappingArtifactIds(
      result.items.filter((item) => item.selected_by_default && item.reviewable)
    );
  }

  /** Forgets the scan, its selection and any plan made from it. */
  clear() {
    this.result = null;
    this.scannedIds = [];
    this.found = [];
    this.notChecked = [];
    this.discoveredCount = 0;
    this.measuredCount = 0;
    this.skippedEntries = 0;
    this.ticked = [];
    this.listIsShort = false;
    this.resetReview();
  }

  private resetReview() {
    this.dismissPlan();
    this.removal = null;
    this.relatedScopesChanged = false;
  }

  dismissPlan() {
    this.plan = null;
    this.plannedItems = [];
    this.leftOut = null;
    this.consented = false;
  }

  async scan(workspaceIds: string[]): Promise<void> {
    if (this.busy) return;
    if (workspaceIds.length === 0) {
      this.error = 'Add at least one workspace before scanning.';
      return;
    }
    this.isScanning = true;
    this.error = null;
    this.clear();
    this.scannedIds = [...workspaceIds];
    this.activity = '';
    this.activeScanId = null;
    try {
      // Channel delivery is best-effort; the command result is authoritative.
      this.finish(await this.port.scan(workspaceIds, (event) => this.receive(event)));
    } catch (cause) {
      this.error = describeError(cause);
    } finally {
      this.isScanning = false;
      this.isStopping = false;
      this.activeScanId = null;
      this.activity = '';
    }
  }

  private receive(event: DeveloperArtifactScanEvent) {
    // An event delivered after its scan returned must not undo a selection.
    if (!this.isScanning) return;
    switch (event.type) {
      case 'started':
        this.activeScanId = event.scan_id;
        break;
      case 'workspace_started':
        this.activity = `Scanning ${event.workspace.display_path}…`;
        break;
      case 'project_discovered':
        this.activity = `Found ${event.project_name}`;
        break;
      case 'artifact_measurement_started':
        this.activity = `Measuring ${event.project_name} · ${developerArtifactKindLabel(event.kind)}`;
        break;
      case 'artifact_found':
        if (!this.found.some((item) => item.id === event.artifact.id)) {
          this.found = [...this.found, event.artifact];
        }
        break;
      case 'progress':
        this.discoveredCount = event.discovered_count;
        this.measuredCount = event.measured_count;
        this.skippedEntries = event.skipped_entries;
        break;
      case 'uninspected':
        if (!this.notChecked.some((entry) => entry.path === event.path)) {
          const { path, name, reason, retryable } = event;
          this.notChecked = [...this.notChecked, { path, name, reason, retryable }];
        }
        break;
      case 'finished':
        this.finish(event.result);
        break;
      case 'workspace_finished':
      case 'cancelled':
        break;
    }
  }

  async cancel(): Promise<void> {
    if (!this.activeScanId || this.isStopping) return;
    this.isStopping = true;
    try {
      await this.port.cancel(this.activeScanId);
    } catch (cause) {
      this.error = describeError(cause);
      this.isStopping = false;
    }
  }

  toggle(item: DeveloperArtifact) {
    if (!item.reviewable || this.busy) return;
    this.ticked = toggleArtifactSelection(this.ticked, item, this.found);
    this.resetReview();
  }

  /** Everything fully measured; a partial size is only ever chosen one by one. */
  selectAll() {
    if (this.busy) return;
    this.ticked = nonOverlappingArtifactIds(
      this.items.filter((item) => item.status === 'complete' && item.reviewable)
    );
    this.resetReview();
  }

  deselectAll() {
    if (this.busy) return;
    this.ticked = [];
    this.resetReview();
  }

  async prepare(): Promise<void> {
    if (!this.result || this.selectedIds.length === 0 || this.busy) return;
    this.isPreparing = true;
    this.error = null;
    this.dismissPlan();
    const planned = this.items.filter((item) => this.selectedIdSet.has(item.id));
    try {
      const plan = await this.port.prepare(this.result.scan_id, planned.map((item) => item.id));
      // A folder that left the list meanwhile takes the plan with it.
      if (planned.some((item) => !this.isInView(item.path))) return;
      this.forget(goneIds(plan.left_out));
      this.leftOut = leftOutNote(planned, plan);
      // With nothing to remove there is nothing to ask.
      if (plan.item_count === 0) return;
      this.plannedItems = withoutLeftOut(planned, plan);
      this.plan = plan;
    } catch (cause) {
      this.error = describeError(cause);
    } finally {
      this.isPreparing = false;
    }
  }

  /** Takes folders off the list, and with each what is listed in or around it. */
  private forget(ids: ReadonlySet<string>): boolean {
    if (ids.size === 0) return false;
    this.port.removed();
    const remaining = remainingArtifactScopes(this.found, ids);
    // A folder that was gone already left the list when the person was asked.
    const named = this.found.filter((item) => ids.has(item.id)).length;
    const others = this.found.length - remaining.length > named;
    this.found = remaining;
    this.listIsShort ||= others;
    return others;
  }

  async execute(): Promise<void> {
    if (!this.plan || this.busy) return;
    const refusal = this.port.refusal('Deleting artifacts');
    if (refusal) {
      this.error = refusal;
      return;
    }
    if (this.consents.length > 0 && !this.consented) {
      this.error = 'Agree to what these folders take along before they are deleted.';
      return;
    }
    this.isExecuting = true;
    this.error = null;
    try {
      const result = await this.port.execute(this.plan.id);
      this.removal = result;
      this.relatedScopesChanged = this.forget(outdatedIds(result));
      this.listIsShort ||= result.partial_count > 0;
      this.dismissPlan();
    } catch (cause) {
      this.error = describeError(cause);
    } finally {
      this.isExecuting = false;
    }
  }
}
