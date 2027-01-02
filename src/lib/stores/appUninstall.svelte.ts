import type {
  AppQuitPreview,
  AppUninstallInspection,
  InstalledApp,
  ObservationQuality,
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
  tauriPreviewAppQuit,
  tauriTerminateMemoryGroup,
} from '../utils/tauri';
import { platformCapabilitiesStore } from './platformCapabilities.svelte';

const nativePort = {
  list: tauriGetInstalledApps,
  inspect: tauriInspectAppUninstall,
  prepare: tauriPrepareAppUninstall,
  execute: tauriExecuteRemovalPlan,
  previewQuit: tauriPreviewAppQuit,
  quit: (leaseId: string) => tauriTerminateMemoryGroup(leaseId, 'graceful'),
  refusal: refusalForPreview,
  canUninstall: () => platformCapabilitiesStore.isAvailable('app_uninstall'),
};

export type AppUninstallPort = typeof nativePort;

export interface AppUninstallSeed {
  /** A seeded inventory counts as an answer; without one the first read is pending. */
  apps?: InstalledApp[];
  inventoryQuality?: ObservationQuality;
  skippedEntryCount?: number;
  incompleteReasons?: string[];
  inspection?: AppUninstallInspection | null;
  removal?: RemovalResult | null;
}

/**
 * One visit to Apps (#561, #604): the list, the app being asked about, the
 * data that goes with it and the result. `asked` is the open question. While a
 * step runs nothing can change what it covers, so the answer always belongs to
 * the app and the files on screen.
 */
export class AppUninstallStore {
  apps = $state<InstalledApp[]>([]);
  // An empty list is "No apps found" only after the inventory answers (#491).
  phase = $state<LoadPhase>('idle');
  inventoryQuality = $state<ObservationQuality>('fresh');
  skippedEntryCount = $state(0);
  incompleteReasons = $state<string[]>([]);

  asked = $state.raw<InstalledApp | null>(null);
  inspection = $state<AppUninstallInspection | null>(null);
  selectedRelatedIds = $state<string[]>([]);
  /** A running app that would have to quit first; its own question. */
  quitting = $state.raw<{ app: InstalledApp; preview: AppQuitPreview } | null>(null);
  removal = $state<RemovalResult | null>(null);

  isLoading = $state(false);
  isInspecting = $state(false);
  isQuitting = $state(false);
  isExecuting = $state(false);
  error = $state<string | null>(null);

  readonly busy = $derived(this.isLoading || this.isInspecting || this.isQuitting || this.isExecuting);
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
    if (seed.inspection) {
      this.asked = seed.inspection.app;
      this.show(seed.inspection);
    }
    this.removal = seed.removal ?? null;
  }

  private show(inspection: AppUninstallInspection) {
    this.inspection = inspection;
    this.selectedRelatedIds = defaultRelatedIds(inspection);
  }

  private forget() {
    this.asked = null;
    this.inspection = null;
    this.selectedRelatedIds = [];
    this.quitting = null;
  }

  /** Closes the open question. What already runs is not interrupted. */
  dismiss() {
    if (this.isExecuting || this.isQuitting) return;
    this.forget();
    this.error = null;
  }

  /** Reads the inventory again; true once it answered. */
  async load(): Promise<boolean> {
    if (this.busy) return false;
    this.forget();
    this.removal = null;
    return this.read();
  }

  private async read(): Promise<boolean> {
    this.isLoading = true;
    this.phase = loadStarted(this.phase);
    this.error = null;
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

  /** Opens the question about one app: quit it first, or what goes with it. */
  async ask(app: InstalledApp): Promise<void> {
    if (this.busy || app.is_system_protected || !this.port.canUninstall()) return;
    this.forget();
    this.error = null;
    this.removal = null;
    if (app.is_running) await this.askToQuit(app);
    else await this.inspect(app);
  }

  private async inspect(app: InstalledApp): Promise<void> {
    this.asked = app;
    this.isInspecting = true;
    try {
      const inspection = await this.port.inspect(app.id);
      // Cancel closed the question while the files were being read.
      if (this.asked === app) this.show(inspection);
    } catch (cause) {
      if (this.asked === app) this.error = describeError(cause);
    } finally {
      this.isInspecting = false;
    }
  }

  private async askToQuit(app: InstalledApp): Promise<void> {
    this.isInspecting = true;
    try {
      this.quitting = { app, preview: await this.port.previewQuit(app.id) };
    } catch (cause) {
      this.error = describeError(cause);
    } finally {
      this.isInspecting = false;
    }
  }

  /**
   * Quits the app, reads the list again and goes on to the uninstall question.
   * Quitting never removes anything: that is asked separately.
   */
  async quitAndAsk(): Promise<void> {
    const quitting = this.quitting;
    if (!quitting || this.busy) return;
    const refusal = this.port.refusal('Quitting an app');
    if (refusal) {
      this.error = refusal;
      return;
    }
    const { app, preview } = quitting;
    this.isQuitting = true;
    this.error = null;
    try {
      const [main, ...helpers] = preview.lease_ids;
      const result = await this.port.quit(main);
      if (result.outcome !== 'released') throw new Error(`${app.name} is still running. Quit it yourself, then try again.`);
      // Helpers usually end with their app; one that is gone is not a failure.
      for (const lease of helpers) await this.port.quit(lease).catch(() => undefined);
    } catch (cause) {
      this.error = describeError(cause);
      return;
    } finally {
      this.isQuitting = false;
    }
    if (!(await this.read())) return;
    this.quitting = null;
    const fresh = this.apps.find((candidate) => candidate.display_path === app.display_path);
    if (!fresh) this.error = `${app.name} is no longer installed.`;
    else if (fresh.is_running) this.error = `${app.name} is running again. Quit it yourself, then try again.`;
    else await this.inspect(fresh);
  }

  toggleRelated(id: string) {
    if (this.busy) return;
    this.selectedRelatedIds = this.selectedRelatedIds.includes(id)
      ? this.selectedRelatedIds.filter((candidate) => candidate !== id)
      : [...this.selectedRelatedIds, id];
    this.error = null;
  }

  /** Deletes exactly the app and the data ticked when the person answered. */
  async uninstall(): Promise<void> {
    const inspection = this.inspection;
    if (!inspection || this.busy || !this.port.canUninstall()) return;
    const refusal = this.port.refusal('Deleting an application');
    if (refusal) {
      this.error = refusal;
      return;
    }
    const approved = [...this.selectedRelatedIds];
    const appId = inspection.app.id;
    this.isExecuting = true;
    this.error = null;
    try {
      const plan = await this.port.prepare(inspection.inspection_id, approved);
      if (plan.item_count !== approved.length + 1) {
        throw new Error('Some of these files changed. Close this and choose the app again.');
      }
      const result = await this.port.execute(plan.id);
      // An app that is only partly gone stays listed, so it can be tried again.
      const gone = result.items.some((item) => item.item_id === appId && item.status === 'success');
      if (gone) this.apps = this.apps.filter((app) => app.id !== appId);
      this.removal = result;
      this.forget();
    } catch (cause) {
      this.error = describeError(cause);
    } finally {
      this.isExecuting = false;
    }
  }
}
