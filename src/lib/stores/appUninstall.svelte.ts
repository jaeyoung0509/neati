import type {
  AppRelatedItem,
  AppUninstallInspection,
  InstalledApp,
  ObservationQuality,
  RemovalPlanPreview,
  RemovalResult,
} from '../models/types';
import { describeError } from '../utils/errors';
import { loadFailed, loadStarted, type LoadPhase } from '../utils/loadPhase';
import {
  defaultRelatedIds,
  isSelectedAppTrashLowerBound,
  selectedAppTrashBytes,
} from '../utils/storageManagement';
import {
  refusalForPreview,
  tauriExecuteRemovalPlan,
  tauriGetInstalledApps,
  tauriInspectAppUninstall,
  tauriPrepareAppUninstall,
} from '../utils/tauri';
import { platformCapabilitiesStore } from './platformCapabilities.svelte';

const nativePort = {
  list: tauriGetInstalledApps,
  inspect: tauriInspectAppUninstall,
  prepare: tauriPrepareAppUninstall,
  execute: tauriExecuteRemovalPlan,
  refusal: refusalForPreview,
  canUninstall: () => platformCapabilitiesStore.isAvailable('app_uninstall'),
};

export type AppUninstallPort = typeof nativePort;

/** What an uninstall plan was made from. */
export interface PlannedUninstall {
  app: InstalledApp;
  related: AppRelatedItem[];
}

export interface AppUninstallSeed {
  /** A seeded inventory counts as an answer; without one the first read is pending. */
  apps?: InstalledApp[];
  inventoryQuality?: ObservationQuality;
  skippedEntryCount?: number;
  incompleteReasons?: string[];
  inspection?: AppUninstallInspection | null;
  plan?: RemovalPlanPreview | null;
  removal?: RemovalResult | null;
}

/**
 * One visit to Apps: the inventory, the inspected app, its related data, the
 * one-shot plan and its result (#561). While one step runs, nothing can change
 * what it covers, so a plan always belongs to the app on screen.
 */
export class AppUninstallStore {
  apps = $state<InstalledApp[]>([]);
  // An empty list is "No applications found" only after the inventory answers (#491).
  phase = $state<LoadPhase>('idle');
  inventoryQuality = $state<ObservationQuality>('fresh');
  skippedEntryCount = $state(0);
  incompleteReasons = $state<string[]>([]);

  inspection = $state<AppUninstallInspection | null>(null);
  selectedRelatedIds = $state<string[]>([]);
  plan = $state<RemovalPlanPreview | null>(null);
  /** What the plan was made from; the confirmation names exactly these. */
  planned = $state.raw<PlannedUninstall | null>(null);
  removal = $state<RemovalResult | null>(null);

  isLoading = $state(false);
  isInspecting = $state(false);
  inspectingName = $state('');
  isPreparing = $state(false);
  isExecuting = $state(false);
  error = $state<string | null>(null);

  readonly busy = $derived(this.isLoading || this.isInspecting || this.isPreparing || this.isExecuting);
  readonly selectedBytes = $derived(
    this.inspection ? selectedAppTrashBytes(this.inspection, this.selectedRelatedIds) : 0
  );
  readonly selectedIsLowerBound = $derived(
    this.inspection ? isSelectedAppTrashLowerBound(this.inspection, this.selectedRelatedIds) : false
  );

  constructor(seed: AppUninstallSeed = {}, private readonly port: AppUninstallPort = nativePort) {
    if (seed.apps) {
      this.apps = seed.apps;
      this.phase = 'ready';
    }
    this.inventoryQuality = seed.inventoryQuality ?? 'fresh';
    this.skippedEntryCount = seed.skippedEntryCount ?? 0;
    this.incompleteReasons = seed.incompleteReasons ?? [];
    if (seed.inspection) this.show(seed.inspection);
    if (seed.plan) {
      this.plan = seed.plan;
      this.planned = this.selection();
    }
    this.removal = seed.removal ?? null;
  }

  private show(inspection: AppUninstallInspection) {
    this.inspection = inspection;
    this.selectedRelatedIds = defaultRelatedIds(inspection);
  }

  private selection(): PlannedUninstall | null {
    if (!this.inspection) return null;
    const selected = new Set(this.selectedRelatedIds);
    return {
      app: this.inspection.app,
      related: this.inspection.related_items.filter((item) => selected.has(item.id)),
    };
  }

  private forgetPlan() {
    this.plan = null;
    this.planned = null;
  }

  dismissPlan() {
    if (this.isExecuting) return;
    this.forgetPlan();
  }

  /** Reads the inventory again; true once it answered. */
  async load(): Promise<boolean> {
    if (this.busy) return false;
    this.isLoading = true;
    this.phase = loadStarted(this.phase);
    this.error = null;
    this.inspection = null;
    this.selectedRelatedIds = [];
    this.forgetPlan();
    this.removal = null;
    try {
      const inventory = await this.port.list();
      this.apps = inventory.apps;
      this.inventoryQuality = inventory.quality;
      this.skippedEntryCount = inventory.skipped_entry_count;
      this.incompleteReasons = inventory.incomplete_reasons;
      this.phase = 'ready';
      return true;
    } catch (cause) {
      this.error = describeError(cause);
      this.phase = loadFailed(this.phase);
      return false;
    } finally {
      this.isLoading = false;
    }
  }

  async inspect(app: InstalledApp): Promise<void> {
    if (this.busy || app.is_running || app.is_system_protected) return;
    this.isInspecting = true;
    this.inspectingName = app.name;
    this.error = null;
    this.forgetPlan();
    this.removal = null;
    try {
      this.show(await this.port.inspect(app.id));
    } catch (cause) {
      this.error = describeError(cause);
    } finally {
      this.isInspecting = false;
    }
  }

  toggleRelated(id: string) {
    if (this.busy) return;
    this.selectedRelatedIds = this.selectedRelatedIds.includes(id)
      ? this.selectedRelatedIds.filter((candidate) => candidate !== id)
      : [...this.selectedRelatedIds, id];
    this.forgetPlan();
    this.removal = null;
  }

  async prepare(): Promise<void> {
    if (!this.inspection || this.busy || !this.port.canUninstall()) return;
    const planned = this.selection();
    if (!planned) return;
    this.isPreparing = true;
    this.error = null;
    this.forgetPlan();
    this.removal = null;
    try {
      const plan = await this.port.prepare(
        this.inspection.inspection_id,
        planned.related.map((item) => item.id)
      );
      this.planned = planned;
      this.plan = plan;
    } catch (cause) {
      this.error = describeError(cause);
    } finally {
      this.isPreparing = false;
    }
  }

  /** An expired plan needs a fresh inventory and a fresh look at the same app. */
  async recoverExpiredPlan(): Promise<void> {
    const appId = this.planned?.app.id;
    if (!appId || this.busy) return;
    if (!(await this.load())) return;
    const app = this.apps.find((candidate) => candidate.id === appId);
    if (!app) {
      this.error = 'The application is no longer available. Refresh applications and choose it again.';
      return;
    }
    await this.inspect(app);
  }

  async execute(): Promise<void> {
    if (!this.plan || !this.planned || this.busy) return;
    const refusal = this.port.refusal('Deleting an application');
    if (refusal) {
      this.error = refusal;
      return;
    }
    this.isExecuting = true;
    this.error = null;
    const appId = this.planned.app.id;
    try {
      const result = await this.port.execute(this.plan.id);
      this.removal = result;
      const removed = new Set(result.items.filter((item) => item.success).map((item) => item.item_id));
      if (removed.has(appId)) {
        this.apps = this.apps.filter((app) => app.id !== appId);
        this.inspection = null;
        this.selectedRelatedIds = [];
      } else if (this.inspection) {
        // The app stayed, so what is left can still be reviewed again.
        this.inspection.related_items = this.inspection.related_items.filter((item) => !removed.has(item.id));
        this.selectedRelatedIds = this.selectedRelatedIds.filter((id) => !removed.has(id));
      }
      this.forgetPlan();
    } catch (cause) {
      this.error = describeError(cause);
    } finally {
      this.isExecuting = false;
    }
  }
}
