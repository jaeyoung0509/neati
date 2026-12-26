import type {
  LargeFileItem,
  LargeFileScanEvent,
  LargeFileScanRequest,
  LargeFileScanResult,
  RemovalPlanPreview,
  RemovalResult,
} from '../models/types';
import { describeError } from '../utils/errors';
import type { LoadPhase } from '../utils/loadPhase';
import {
  refusalForPreview,
  tauriCancelLargeFileScan,
  tauriExecuteRemovalPlan,
  tauriPrepareLargeFileRemoval,
  tauriStartLargeFileScan,
} from '../utils/tauri';

const nativePort = {
  scan: tauriStartLargeFileScan,
  cancel: tauriCancelLargeFileScan,
  prepare: tauriPrepareLargeFileRemoval,
  execute: tauriExecuteRemovalPlan,
  refusal: refusalForPreview,
};

export type LargeFilesPort = typeof nativePort;

/**
 * One visit to Large Files: the scan, the person's selection, the one-shot
 * plan and its result (#561). While one step runs, nothing can change what it
 * covers.
 */
export class LargeFilesStore {
  items = $state<LargeFileItem[]>([]);
  result = $state<LargeFileScanResult | null>(null);
  /** Each scan replaces the inventory, so only a finished one is a result (#491). */
  phase = $state<LoadPhase>('idle');
  activeRoot = $state('');
  entriesScanned = $state(0);
  matchesFound = $state(0);

  selectedIds = $state<string[]>([]);
  plan = $state<RemovalPlanPreview | null>(null);
  /** What the plan was made from; the confirmation names exactly these. */
  plannedItems = $state.raw<LargeFileItem[]>([]);
  removal = $state<RemovalResult | null>(null);

  isScanning = $state(false);
  // Stop is acknowledged at once; the scan ends when the backend confirms.
  isStopping = $state(false);
  isPreparing = $state(false);
  isExecuting = $state(false);
  activeScanId = $state<string | null>(null);
  error = $state<string | null>(null);

  // Streaming scans can report thousands of matches; keyed lookups keep each
  // event and each checkbox independent of the inventory's length.
  private bytesById = new Map<string, number>();

  readonly busy = $derived(this.isScanning || this.isPreparing || this.isExecuting);
  readonly selectedIdSet = $derived(new Set(this.selectedIds));
  readonly selectedBytes = $derived(
    this.selectedIds.reduce((total, id) => total + (this.bytesById.get(id) ?? 0), 0)
  );

  constructor(private readonly port: LargeFilesPort = nativePort) {}

  private show(result: LargeFileScanResult) {
    this.result = result;
    this.items = result.items;
    this.bytesById = new Map(result.items.map((item) => [item.id, item.allocated_size]));
    this.entriesScanned = result.entries_scanned;
    this.matchesFound = result.items.length;
  }

  /** Forgets the scan, its selection and any plan made from it. */
  clear() {
    if (this.busy) return;
    this.forget();
  }

  private forget() {
    this.result = null;
    this.phase = 'idle';
    this.items = [];
    this.bytesById = new Map();
    this.selectedIds = [];
    this.activeRoot = '';
    this.entriesScanned = 0;
    this.matchesFound = 0;
    this.error = null;
    this.resetReview();
  }

  private resetReview() {
    this.dismissPlan();
    this.removal = null;
  }

  dismissPlan() {
    if (this.isExecuting) return;
    this.plan = null;
    this.plannedItems = [];
  }

  async scan(request: LargeFileScanRequest): Promise<void> {
    if (this.busy) return;
    if (request.roots.length === 0) {
      this.error = 'Select at least one folder to scan.';
      return;
    }
    this.forget();
    this.isScanning = true;
    this.phase = 'loading';
    this.activeScanId = null;
    try {
      // Channel delivery is best-effort; the command result is authoritative.
      this.show(await this.port.scan(request, (event) => this.receive(event)));
      this.phase = 'ready';
    } catch (cause) {
      this.error = describeError(cause);
      this.phase = 'error';
    } finally {
      this.isScanning = false;
      this.isStopping = false;
      this.activeScanId = null;
      this.activeRoot = '';
    }
  }

  private receive(event: LargeFileScanEvent) {
    // An event delivered after its scan returned must not replace the result.
    if (!this.isScanning) return;
    switch (event.type) {
      case 'started':
      case 'cancelled':
        this.activeScanId = event.scan_id;
        break;
      case 'root_started':
      case 'root_finished':
        this.activeRoot = event.root;
        break;
      case 'progress':
        this.activeRoot = event.root;
        this.entriesScanned = event.entries_scanned;
        this.matchesFound = event.matches_found;
        break;
      case 'item_found':
        if (this.bytesById.has(event.item.id)) break;
        this.bytesById.set(event.item.id, event.item.allocated_size);
        this.items.push(event.item);
        this.matchesFound = this.items.length;
        break;
      case 'finished':
        this.show(event.result);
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

  toggle(id: string) {
    if (this.busy) return;
    this.selectedIds = this.selectedIdSet.has(id)
      ? this.selectedIds.filter((candidate) => candidate !== id)
      : [...this.selectedIds, id];
    this.resetReview();
  }

  selectAll() {
    if (this.busy) return;
    this.selectedIds = this.items.map((item) => item.id);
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
    this.resetReview();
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
    const refusal = this.port.refusal('Deleting files');
    if (refusal) {
      this.error = refusal;
      return;
    }
    this.isExecuting = true;
    this.error = null;
    try {
      const result = await this.port.execute(this.plan.id);
      this.removal = result;
      const removed = new Set(result.items.filter((item) => item.success).map((item) => item.item_id));
      this.items = this.items.filter((item) => !removed.has(item.id));
      this.selectedIds = this.selectedIds.filter((id) => !removed.has(id));
      this.plan = null;
      this.plannedItems = [];
    } catch (cause) {
      this.error = describeError(cause);
    } finally {
      this.isExecuting = false;
    }
  }
}
