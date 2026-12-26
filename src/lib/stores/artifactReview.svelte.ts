import type {
  DeveloperArtifact,
  DeveloperArtifactScanEvent,
  DeveloperArtifactScanResult,
  DeveloperArtifactUninspected,
  RemovalPlanPreview,
  RemovalResult,
} from '../models/types';
import { developerArtifactKindLabel } from '../utils/developerArtifactKinds';
import {
  nonOverlappingArtifactIds,
  remainingArtifactScopes,
  toggleArtifactSelection,
} from '../utils/developerArtifactSelection';
import { describeError } from '../utils/errors';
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
  prepare: tauriPrepareDeveloperArtifactCleanup,
  execute: tauriExecuteRemovalPlan,
  refusal: refusalForPreview,
  /** Clean's own project scan is out of date after a removal here. */
  removed: () => projectCleanupStore.invalidate(),
};

export type ArtifactReviewPort = typeof nativePort;

/**
 * One visit to Projects: the scan, the person's selection, the one-shot plan
 * and its result (#556). The backend decides what may be selected
 * (`reviewable`) and what starts selected (`selected_by_default`).
 */
export class ArtifactReviewStore {
  items = $state<DeveloperArtifact[]>([]);
  result = $state<DeveloperArtifactScanResult | null>(null);
  uninspected = $state<DeveloperArtifactUninspected[]>([]);
  discoveredCount = $state(0);
  measuredCount = $state(0);
  skippedEntries = $state(0);

  selectedIds = $state<string[]>([]);
  plan = $state<RemovalPlanPreview | null>(null);
  /** What the plan was made from; the confirmation names exactly these. */
  plannedItems = $state<DeveloperArtifact[]>([]);
  partialConfirmed = $state(false);
  removal = $state<RemovalResult | null>(null);
  /** The removal also took out listed parents or children of what it removed. */
  relatedScopesChanged = $state(false);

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
  readonly planIsPartial = $derived(this.plannedItems.some((item) => item.status === 'measurement_incomplete'));

  constructor(
    seed: DeveloperArtifactScanResult | null = null,
    private readonly port: ArtifactReviewPort = nativePort
  ) {
    if (seed) this.show(seed);
  }

  private show(result: DeveloperArtifactScanResult) {
    this.result = result;
    this.items = result.items;
    this.uninspected = result.uninspected ?? [];
    this.discoveredCount = result.discovered_count;
    this.measuredCount = result.measured_count;
    this.skippedEntries = result.skipped_entries;
  }

  /** Shows a finished scan and selects what the backend preselected (#494). */
  private finish(result: DeveloperArtifactScanResult) {
    this.show(result);
    this.selectedIds = nonOverlappingArtifactIds(
      result.items.filter((item) => item.selected_by_default && item.reviewable)
    );
  }

  /** Forgets the scan, its selection and any plan made from it. */
  clear() {
    this.result = null;
    this.items = [];
    this.uninspected = [];
    this.discoveredCount = 0;
    this.measuredCount = 0;
    this.skippedEntries = 0;
    this.selectedIds = [];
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
    this.partialConfirmed = false;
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
        if (!this.items.some((item) => item.id === event.artifact.id)) {
          this.items = [...this.items, event.artifact];
        }
        break;
      case 'progress':
        this.discoveredCount = event.discovered_count;
        this.measuredCount = event.measured_count;
        this.skippedEntries = event.skipped_entries;
        break;
      case 'uninspected':
        if (!this.uninspected.some((entry) => entry.path === event.path)) {
          const { path, name, reason, retryable } = event;
          this.uninspected = [...this.uninspected, { path, name, reason, retryable }];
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
    this.selectedIds = toggleArtifactSelection(this.selectedIds, item, this.items);
    this.resetReview();
  }

  /** Everything fully measured; a partial size is only ever chosen one by one. */
  selectAll() {
    if (this.busy) return;
    this.selectedIds = nonOverlappingArtifactIds(
      this.items.filter((item) => item.status === 'complete' && item.reviewable)
    );
    this.resetReview();
  }

  deselectAll() {
    if (this.busy) return;
    this.selectedIds = [];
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
      this.plannedItems = planned;
      this.plan = plan;
    } catch (cause) {
      this.error = describeError(cause);
    } finally {
      this.isPreparing = false;
    }
  }

  async execute(): Promise<void> {
    if (!this.plan || this.busy) return;
    const refusal = this.port.refusal('Deleting artifacts');
    if (refusal) {
      this.error = refusal;
      return;
    }
    if (this.planIsPartial && !this.partialConfirmed) {
      this.error = 'Confirm the partial-measurement warning before permanently deleting these artifacts.';
      return;
    }
    this.isExecuting = true;
    this.error = null;
    try {
      const result = await this.port.execute(this.plan.id);
      this.removal = result;
      this.port.removed();
      const removed = new Set(result.items.filter((item) => item.success).map((item) => item.item_id));
      const remaining = remainingArtifactScopes(this.items, removed);
      this.relatedScopesChanged = this.items.length - remaining.length > removed.size;
      this.items = remaining;
      const remainingIds = new Set(remaining.map((item) => item.id));
      this.selectedIds = this.selectedIds.filter((id) => remainingIds.has(id));
      this.dismissPlan();
    } catch (cause) {
      this.error = describeError(cause);
    } finally {
      this.isExecuting = false;
    }
  }
}
