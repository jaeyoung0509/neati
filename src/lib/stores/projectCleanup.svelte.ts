import { describeError } from '../utils/errors';
import type {
  DeveloperArtifact,
  DeveloperArtifactScanEvent,
  DeveloperArtifactScanResult,
  RemovalPlanPreview,
  RemovalResult,
} from '../models/types';
import {
  refusalForPreview,
  tauriExecuteRemovalPlan,
  tauriPrepareDeveloperArtifactCleanup,
  tauriRestoreDeveloperWorkspaces,
  tauriStartDeveloperArtifactScan,
} from '../utils/tauri';
import {
  artifactPathsOverlap,
  nonOverlappingArtifactIds,
  remainingArtifactScopes,
} from '../utils/developerArtifactSelection';
import { developerArtifactKindLabel } from '../utils/developerArtifactKinds';
import { cleanInclusionDetail } from '../utils/cleanupRules';
import { outdatedIds } from '../utils/removalOutcome';
import { leftOutNote, withoutLeftOut } from '../utils/removalPlan';
import { settingsStore } from './settings.svelte';

export type ProjectCleanupPhase = 'idle' | 'scanning' | 'ready' | 'cleaning' | 'error';

/** The folders a person is asked about, held by the backend as one plan (#547). */
export interface PreparedProjects {
  readonly scanId: string;
  /** Everything that was asked for, also what the plan leaves out. */
  readonly chosen: readonly DeveloperArtifact[];
  /**
   * What the plan removes, nothing when every folder stays. `plan.left_out`
   * says what it leaves alone, and why.
   */
  readonly items: readonly DeveloperArtifact[];
  readonly plan: RemovalPlanPreview;
}

/** The backend forgets a check after 15 minutes; the question needs some too. */
const RECHECK_AFTER_MS = 10 * 60_000;
/** A plan about to expire is made again instead of being raced. */
const LEAST_PLAN_SECONDS = 30;

/**
 * Project build output for one-button Clean (#494).
 *
 * The backend decides what is preselected (idle, verified compiler build
 * output in saved project folders); this store only scans the saved folders,
 * keeps the person's choice, and removes the chosen units through the same
 * one-shot developer-artifact plan the Projects view uses. Preparing and
 * removing are two steps, so Clean knows both of its halves can run before it
 * deletes anything.
 */
export class ProjectCleanupStore {
  phase = $state<ProjectCleanupPhase>('idle');
  result = $state<DeveloperArtifactScanResult | null>(null);
  selectedIds = $state<string[]>([]);
  activity = $state('');
  error = $state<string | null>(null);
  /** The saved folders or their contents changed since the last check (#548). */
  needsRefresh = $state(true);
  private generation = 0;
  private checkedAt = 0;
  /** Folders the person unticked. A new check never ticks one again. */
  private readonly excludedPaths = new Set<string>();

  /** Build outputs the backend offered for one-button Clean, none inside another. */
  readonly items = $derived.by((): DeveloperArtifact[] => {
    const offered = (this.result?.items ?? []).filter((item) => item.selected_by_default);
    const outermost = new Set(nonOverlappingArtifactIds(offered));
    return offered.filter((item) => outermost.has(item.id));
  });

  /** The preview must never pretend to delete; tests may state otherwise. */
  constructor(
    private readonly refusal: (action: string) => string | null = refusalForPreview
  ) {}

  get selectedItems(): DeveloperArtifact[] {
    const selected = new Set(this.selectedIds);
    return this.items.filter((item) => selected.has(item.id));
  }

  get selectedBytes(): number {
    return this.selectedItems.reduce((total, item) => total + item.allocated_bytes, 0);
  }

  /** What Clean could remove here, selected or not. */
  get readyBytes(): number {
    if (this.phase !== 'ready') return 0;
    return this.items.reduce((total, item) => total + item.allocated_bytes, 0);
  }

  get hasSavedFolders(): boolean {
    return (settingsStore.settings.project_folders ?? []).length > 0;
  }

  /** Why the newest list does not offer a folder that an earlier one did; null when it does. */
  whyNotOffered(path: string): string | null {
    if (this.items.some((item) => artifactPathsOverlap(item.path, path))) return null;
    const found = this.result?.items.find((item) => item.path === path);
    return found ? cleanInclusionDetail(found.clean_inclusion) : 'neati did not find it this time.';
  }

  /** Whether the list is too old, or known to be wrong, to ask about it. */
  get isOutdated(): boolean {
    return this.needsRefresh || (this.hasSavedFolders && Date.now() - this.checkedAt > RECHECK_AFTER_MS);
  }

  /** Scans the saved project folders. Nothing happens without one. */
  async refresh(): Promise<void> {
    if (this.phase === 'cleaning') {
      // Looking while folders disappear would list what is already going.
      this.needsRefresh = true;
      return;
    }
    const generation = ++this.generation;
    this.error = null;
    this.needsRefresh = false;
    this.checkedAt = Date.now();
    if (!this.hasSavedFolders) {
      this.reset();
      return;
    }
    this.phase = 'scanning';
    this.activity = '';
    try {
      const restore = await tauriRestoreDeveloperWorkspaces();
      if (generation !== this.generation) return;
      const workspaceIds = restore.workspaces.map((workspace) => workspace.id);
      if (workspaceIds.length === 0) {
        this.reset();
        return;
      }
      const result = await tauriStartDeveloperArtifactScan(workspaceIds, (event) =>
        this.observe(generation, event)
      );
      if (generation !== this.generation) return;
      this.result = result;
      this.selectedIds = this.items.filter((item) => !this.isExcluded(item)).map((item) => item.id);
      this.phase = 'ready';
    } catch (cause) {
      if (generation !== this.generation) return;
      // A check that failed offers nothing: the list before it may be wrong.
      this.result = null;
      this.selectedIds = [];
      this.error = describeError(cause);
      this.needsRefresh = true;
      this.phase = 'error';
    } finally {
      if (generation === this.generation) this.activity = '';
    }
  }

  /** Another view changed the folders; the next visit to Clean checks again. */
  invalidate() {
    this.needsRefresh = true;
    if (this.phase !== 'cleaning') this.forgetUnsaved();
  }

  /** No saved folder, nothing to clean: what a check found in one goes along. */
  private forgetUnsaved() {
    if (this.hasSavedFolders) return;
    this.generation += 1;
    this.error = null;
    this.reset();
  }

  toggle(id: string, selected: boolean) {
    const item = this.items.find((candidate) => candidate.id === id);
    if (!item) return;
    if (selected) this.excludedPaths.delete(item.path);
    else this.excludedPaths.add(item.path);
    const others = this.selectedIds.filter((candidate) => candidate !== id);
    this.selectedIds = selected ? [...others, id] : others;
  }

  /** A folder inside or around an unticked one would take a part of it along. */
  private isExcluded(item: DeveloperArtifact): boolean {
    return [...this.excludedPaths].some((path) => artifactPathsOverlap(path, item.path));
  }

  /**
   * Holds what is selected now, before anyone is asked about it, without a
   * folder that changed since the check. Null when nothing is selected, or when
   * the backend refused the whole question; `error` says why it did.
   */
  async prepare(): Promise<PreparedProjects | null> {
    const chosen = this.selectedItems;
    if (!this.result || chosen.length === 0) return null;
    this.error = null;
    const prepared = await this.hold(this.result.scan_id, chosen);
    return prepared && { ...prepared, chosen };
  }

  /**
   * The approved folders with time left to remove them, or null when refused.
   * One that was left out of the question never joins again. Folders that are
   * gone by now are done; of the others one must still be removable.
   */
  async renew(prepared: PreparedProjects): Promise<PreparedProjects | null> {
    if (prepared.plan.expires_at - Date.now() / 1000 > LEAST_PLAN_SECONDS) return prepared;
    const renewed = await this.hold(prepared.scanId, prepared.items);
    if (renewed && renewed.items.length === 0 && renewed.plan.left_out.some((item) => !item.already_gone)) {
      this.error = leftOutNote(prepared.items, renewed.plan);
      return null;
    }
    return renewed && { ...renewed, chosen: prepared.chosen };
  }

  private async hold(scanId: string, items: readonly DeveloperArtifact[]): Promise<Omit<PreparedProjects, 'chosen'> | null> {
    try {
      const plan = await tauriPrepareDeveloperArtifactCleanup(scanId, items.map((item) => item.id), true);
      const going = withoutLeftOut(items, plan);
      // A list that is wrong about every folder is not asked about again.
      if (going.length === 0) this.needsRefresh = true;
      return { scanId, items: going, plan };
    } catch (cause) {
      this.error = describeError(cause);
      this.needsRefresh = true;
      return null;
    }
  }

  /**
   * Permanently removes exactly what was prepared: what the person saw when
   * they were asked (#547). A selection made afterwards never joins. The
   * backend asks the person's rules again, re-derives ownership and repeats
   * the open-file check right before each removal.
   */
  async execute(approved: PreparedProjects): Promise<RemovalResult | null> {
    if (this.phase === 'cleaning') return null;
    const refused = this.refusal('Deleting project build output');
    if (refused) {
      this.error = refused;
      return null;
    }
    // A check still running would list what this is about to remove.
    if (this.phase === 'scanning') this.needsRefresh = true;
    this.generation += 1;
    this.phase = 'cleaning';
    this.error = null;
    try {
      // The caches before it may have taken longer than the plan lasts.
      const prepared = await this.renew(approved);
      if (!prepared) return null;
      const removal = await tauriExecuteRemovalPlan(prepared.plan.id);
      const outdated = outdatedIds(removal);
      this.forget(prepared.chosen.filter((item) => outdated.has(item.id)));
      return removal;
    } catch (cause) {
      this.error = describeError(cause);
      this.needsRefresh = true;
      return null;
    } finally {
      this.phase = this.result ? 'ready' : 'idle';
      // The last saved folder may have left the list meanwhile.
      if (this.needsRefresh) this.forgetUnsaved();
    }
  }

  /** Every check names folders its own way, so what is gone goes by its path. */
  private forget(removed: readonly DeveloperArtifact[]) {
    if (!this.result || removed.length === 0) return;
    const gone = this.result.items.filter((item) => removed.some((other) => other.path === item.path));
    const items = remainingArtifactScopes(this.result.items, new Set(gone.map((item) => item.id)));
    this.result = { ...this.result, items };
    const remaining = new Set(items.map((item) => item.id));
    this.selectedIds = this.selectedIds.filter((id) => remaining.has(id));
  }

  private observe(generation: number, event: DeveloperArtifactScanEvent) {
    if (generation !== this.generation) return;
    if (event.type === 'project_discovered') this.activity = `Found ${event.project_name}`;
    if (event.type === 'artifact_measurement_started') {
      this.activity = `Measuring ${event.project_name} · ${developerArtifactKindLabel(event.kind)}`;
    }
  }

  private reset() {
    this.phase = 'idle';
    this.result = null;
    this.selectedIds = [];
    this.activity = '';
  }
}

export const projectCleanupStore = new ProjectCleanupStore();
