import { describeError } from '../utils/errors';
import { loadFailed, loadStarted, type LoadPhase } from '../utils/loadPhase';
import type {
  AgentSessionInventory,
  AgentSessionSummary,
  KeptSession,
  SessionBundlePreview,
  SessionDeletePreview,
  SessionExportOutcome,
  SessionExportPreview,
  SessionImportOutcome,
  SessionKeepOutcome,
  SessionRemap,
} from '../models/types';
import {
  refusalForPreview,
  tauriCancelSessionOperation,
  tauriDeleteAgentSession,
  tauriExportSessionBundle,
  tauriGetAgentSessions,
  tauriImportSessionBundle,
  tauriKeepAgentSessions,
  tauriOpenKeptSession,
  tauriOpenSessionBundle,
  tauriPickSessionProjectFolder,
  tauriPrepareAgentSessionDelete,
  tauriPrepareSessionExport,
} from '../utils/tauri';

export type ExportStep = 'idle' | 'preparing' | 'review' | 'writing';
export type ImportStep = 'idle' | 'opening' | 'review' | 'importing';

/** Sessions the tool deletes by itself within this many days are called out. */
const SOON_DAYS = 7;

/**
 * The Sessions view's state (#508, #509, #588). An export, an import and a
 * deletion each hold one backend preview id. The window never
 * submits a path: bundles and folders come from system dialogs the backend
 * opens.
 */
export class AgentSessionsStore {
  inventory = $state<AgentSessionInventory | null>(null);
  phase = $state<LoadPhase>('idle');
  /** A read is running, the first or a refresh. */
  reading = $state(false);
  error = $state<string | null>(null);
  selected = $state<string[]>([]);
  private chosen = $derived(new Set(this.selected));

  exportStep = $state<ExportStep>('idle');
  exportPreview = $state<SessionExportPreview | null>(null);
  exportError = $state<string | null>(null);
  exportResult = $state<SessionExportOutcome | null>(null);

  importStep = $state<ImportStep>('idle');
  bundle = $state<SessionBundlePreview | null>(null);
  /** The kept copy this import brings back; null for a bundle from elsewhere. */
  restoring = $state<KeptSession | null>(null);
  remaps = $state<Record<string, string>>({});
  importError = $state<string | null>(null);
  importResult = $state<SessionImportOutcome | null>(null);

  /** Copies are being written. */
  keeping = $state(false);
  keepResult = $state<SessionKeepOutcome | null>(null);
  /** The session that is checked before the person is asked about it. */
  asking = $state<string | null>(null);
  /** The one session the person is being asked about. */
  deletion = $state<SessionDeletePreview | null>(null);
  deleting = $state(false);
  /** The title of the session that was deleted last. */
  deleted = $state<string | null>(null);
  /** Why keeping or deleting did not work. */
  careError = $state<string | null>(null);

  private loading: Promise<void> | null = null;

  get sessions(): AgentSessionSummary[] {
    return this.inventory?.projects.flatMap((project) => project.sessions) ?? [];
  }

  /** Without a copy, and gone within a week unless one is made. */
  get leavingSoon(): AgentSessionSummary[] {
    const limit = (this.inventory?.observed_at ?? 0) + SOON_DAYS * 86_400;
    return this.sessions.filter((entry) => entry.kept !== 'current' && entry.deleted_after !== null && entry.deleted_after <= limit);
  }

  /** Copies whose session the tool no longer has. */
  get onlyHere(): KeptSession[] {
    return this.inventory?.kept_copies.filter((copy) => !copy.original_present) ?? [];
  }

  /**
   * A question is open, or what it needs is being read. One at a time: the
   * next one would open over it, with another answer under the cursor.
   */
  private get asksAlready(): boolean {
    return this.exportStep !== 'idle' || this.importStep !== 'idle' || this.asking !== null || this.deletion !== null || this.deleting;
  }

  /** Session keys the current inventory still lists. */
  private known(): Set<string> {
    return new Set(this.sessions.map((entry) => entry.key));
  }

  load(): Promise<void> {
    if (this.loading) return this.loading;
    const pending = this.read();
    this.loading = pending;
    void pending.finally(() => {
      if (this.loading === pending) this.loading = null;
    });
    return pending;
  }

  /**
   * For after a change. A read that was running may have looked before it, so
   * that one is waited for and another one follows.
   */
  private async readAgain(): Promise<void> {
    await this.loading;
    await this.load();
  }

  private async read(): Promise<void> {
    this.phase = loadStarted(this.phase);
    this.reading = true;
    this.error = null;
    try {
      this.inventory = await tauriGetAgentSessions();
      this.phase = 'ready';
      const known = this.known();
      this.selected = this.selected.filter((key) => known.has(key));
    } catch (error) {
      this.error = describeError(error, 'Agent sessions could not be read.');
      this.phase = loadFailed(this.phase);
    } finally {
      this.reading = false;
    }
  }

  isSelected(key: string): boolean {
    return this.chosen.has(key);
  }

  setSelected(keys: string[], on: boolean): void {
    const next = new Set(this.selected);
    for (const key of keys) {
      if (on) next.add(key);
      else next.delete(key);
    }
    this.selected = [...next];
  }

  get selectedBytes(): number {
    return this.sessions.filter((entry) => this.chosen.has(entry.key)).reduce((sum, entry) => sum + entry.size_bytes, 0);
  }

  /** Copies `keys` into neati's own folder; the tools' files stay as they are. */
  async keep(keys: string[]): Promise<void> {
    if (keys.length === 0 || this.keeping) return;
    this.careError = refusalForPreview('Keeping a copy');
    if (this.careError) return;
    this.keeping = true;
    this.keepResult = null;
    try {
      this.keepResult = await tauriKeepAgentSessions(keys);
      this.selected = [];
      await this.readAgain();
    } catch (error) {
      this.careError = describeError(error, 'The copy could not be made.');
    } finally {
      this.keeping = false;
    }
  }

  /** Verifies a kept copy, then asks before it goes back. */
  async restore(copy: KeptSession): Promise<void> {
    await this.reviewBundle(() => tauriOpenKeptSession(copy.id), copy);
  }

  /** Asks the backend to check one session, then asks the person. */
  async askDelete(key: string): Promise<void> {
    if (this.asksAlready) return;
    this.asking = key;
    this.careError = null;
    this.deleted = null;
    try {
      this.deletion = await tauriPrepareAgentSessionDelete(key);
    } catch (error) {
      this.careError = describeError(error, 'The session could not be checked.');
    } finally {
      this.asking = null;
    }
  }

  closeDelete(): void {
    if (!this.deleting) this.deletion = null;
  }

  async confirmDelete(): Promise<void> {
    const asked = this.deletion;
    if (!asked || this.deleting) return;
    this.careError = refusalForPreview('Deleting a session');
    if (this.careError) {
      this.deletion = null;
      return;
    }
    this.deleting = true;
    try {
      await tauriDeleteAgentSession(asked.id);
      this.deleted = asked.title ?? asked.session_id.slice(0, 8);
      await this.readAgain();
    } catch (error) {
      this.careError = describeError(error, 'The session was not deleted.');
    } finally {
      this.deleting = false;
      this.deletion = null;
    }
  }

  /** Counts likely secrets in the selection before anything is written. */
  async prepareExport(): Promise<void> {
    if (this.selected.length === 0 || this.asksAlready) return;
    this.exportStep = 'preparing';
    this.exportError = null;
    this.exportResult = null;
    try {
      this.exportPreview = await tauriPrepareSessionExport([...this.selected]);
      this.exportStep = 'review';
    } catch (error) {
      this.exportError = describeError(error, 'The export could not be prepared.');
      this.exportStep = 'idle';
    }
  }

  closeExport(): void {
    if (this.exportStep === 'writing') return;
    this.exportStep = 'idle';
    this.exportPreview = null;
    this.exportError = null;
  }

  /** Asks where to save and writes the bundle. A closed dialog keeps the review open. */
  async exportBundle(allowSecrets: boolean): Promise<void> {
    const preview = this.exportPreview;
    if (!preview || this.exportStep !== 'review') return;
    const refusal = refusalForPreview('Writing a session bundle');
    if (refusal) {
      this.exportError = refusal;
      return;
    }
    this.exportStep = 'writing';
    this.exportError = null;
    try {
      const outcome = await tauriExportSessionBundle(preview.id, allowSecrets);
      if (!outcome) {
        this.exportStep = 'review';
        return;
      }
      this.exportResult = outcome;
      this.exportPreview = null;
      this.exportStep = 'idle';
    } catch (error) {
      this.exportError = describeError(error, 'The bundle could not be written.');
      this.exportStep = 'review';
    }
  }

  /** Asks for a bundle and verifies it. */
  async openBundle(): Promise<void> {
    await this.reviewBundle(tauriOpenSessionBundle);
  }

  private async reviewBundle(
    open: () => Promise<SessionBundlePreview | null>,
    restoring: KeptSession | null = null,
  ): Promise<void> {
    if (this.asksAlready) return;
    this.importStep = 'opening';
    this.restoring = restoring;
    this.importError = null;
    this.importResult = null;
    try {
      const bundle = await open();
      this.bundle = bundle;
      this.remaps = {};
      this.importStep = bundle ? 'review' : 'idle';
    } catch (error) {
      this.importError = describeError(error, 'The bundle could not be read.');
      this.importStep = 'idle';
    }
  }

  closeImport(): void {
    if (this.importStep === 'importing') return;
    this.importStep = 'idle';
    this.bundle = null;
    this.remaps = {};
    this.importError = null;
  }

  async chooseRemap(originalCwd: string): Promise<void> {
    try {
      const folder = await tauriPickSessionProjectFolder();
      if (folder) this.remaps = { ...this.remaps, [originalCwd]: folder };
    } catch (error) {
      this.importError = describeError(error, 'The folder dialog could not be opened.');
    }
  }

  clearRemap(originalCwd: string): void {
    const next = { ...this.remaps };
    delete next[originalCwd];
    this.remaps = next;
  }

  async importBundle(): Promise<void> {
    const bundle = this.bundle;
    if (!bundle || this.importStep !== 'review') return;
    const refusal = refusalForPreview('Importing sessions');
    if (refusal) {
      this.importError = refusal;
      return;
    }
    this.importStep = 'importing';
    this.importError = null;
    const remaps: SessionRemap[] = Object.entries(this.remaps).map(([from, to]) => ({ from, to }));
    try {
      this.importResult = await tauriImportSessionBundle(bundle.id, remaps);
      this.bundle = null;
      this.remaps = {};
      this.importStep = 'idle';
      await this.readAgain();
    } catch (error) {
      this.importError = describeError(error, 'The sessions could not be imported.');
      this.importStep = 'review';
    }
  }

  /** Stops the running read, export or import. */
  async stop(): Promise<void> {
    await tauriCancelSessionOperation();
  }
}

export const agentSessionsStore = new AgentSessionsStore();
