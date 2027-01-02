import type {
  DeveloperWorkspace,
  DeveloperWorkspaceRefusal,
  DeveloperWorkspaceSuggestion,
} from '../models/types';
import { describeError } from '../utils/errors';
import {
  tauriAddSuggestedDeveloperWorkspace,
  tauriPickDeveloperWorkspace,
  tauriRegisterDeveloperHomeWorkspace,
  tauriRestoreDeveloperWorkspaces,
  tauriSuggestDeveloperWorkspaces,
} from '../utils/tauri';
import type { ArtifactReviewStore } from './artifactReview.svelte';
import { projectCleanupStore } from './projectCleanup.svelte';
import { settingsStore } from './settings.svelte';

/**
 * Saves `path` as a project folder, so Projects, Worktrees and Clean read it
 * from now on. False when the settings kept their previous folders.
 */
export async function rememberProjectFolder(path: string): Promise<boolean> {
  const saved = settingsStore.settings.project_folders ?? [];
  return saved.includes(path) || saveProjectFolders([...saved, path]);
}

async function saveProjectFolders(folders: string[]): Promise<boolean> {
  const saved = await settingsStore.save({ project_folders: folders });
  if (saved) projectCleanupStore.invalidate();
  return saved;
}

const nativePort = {
  restore: tauriRestoreDeveloperWorkspaces,
  suggest: tauriSuggestDeveloperWorkspaces,
  pick: tauriPickDeveloperWorkspace,
  addSuggested: tauriAddSuggestedDeveloperWorkspace,
  registerHome: tauriRegisterDeveloperHomeWorkspace,
  saved: (): string[] => settingsStore.settings.project_folders ?? [],
  /** False when the settings kept their previous folders. */
  save: saveProjectFolders,
};

export type ProjectFoldersPort = typeof nativePort;

/**
 * The project folders of one visit to Projects (#486, #556): the saved ones,
 * suggestions that are only hints, and saved ones that no longer validate.
 * Adding a folder remembers it and scans; failures show with the scan's.
 */
export class ProjectFoldersStore {
  workspaces = $state<DeveloperWorkspace[]>([]);
  suggestions = $state<DeveloperWorkspaceSuggestion[]>([]);
  /** Saved folders that no longer validate; they stay saved until removed. */
  refusals = $state<DeveloperWorkspaceRefusal[]>([]);
  selectedIds = $state<string[]>([]);
  /** Saved folders are being registered again; the empty hint would mislead. */
  isRestoring = $state(true);
  /** Why the last change to the saved folders will not survive this visit (#572). */
  saveError = $state<string | null>(null);

  constructor(
    private readonly review: ArtifactReviewStore,
    private readonly port: ProjectFoldersPort = nativePort
  ) {}

  private include(added: DeveloperWorkspace[]) {
    const known = new Set(this.workspaces.map((workspace) => workspace.id));
    this.workspaces = [...this.workspaces, ...added.filter((workspace) => !known.has(workspace.id))];
    this.select([...new Set([...this.selectedIds, ...added.map((workspace) => workspace.id)])]);
  }

  /** The chosen folders are what a scan looks through and the review shows. */
  private select(ids: string[]) {
    this.selectedIds = ids;
    const chosen = new Set(ids);
    this.review.limitTo(
      this.workspaces.filter((workspace) => chosen.has(workspace.id)).map((workspace) => workspace.path)
    );
  }

  private async forget(path: string): Promise<boolean> {
    const saved = this.port.saved();
    if (!saved.includes(path)) return true;
    if (await this.port.save(saved.filter((folder) => folder !== path))) return true;
    this.saveError = `${path} is still saved: the settings could not be written.`;
    return false;
  }

  private async refreshSuggestions() {
    try {
      this.suggestions = await this.port.suggest();
    } catch {
      this.suggestions = [];
    }
  }

  async scan(): Promise<void> {
    await this.review.scan(this.selectedIds);
  }

  /**
   * Registers the saved folders again and scans them, so a folder added once
   * is found on every visit without another choice.
   */
  async restore(): Promise<void> {
    let restored = false;
    try {
      const { workspaces, refused } = await this.port.restore();
      this.refusals = refused;
      if (workspaces.length > 0) {
        this.include(workspaces);
        restored = true;
      }
    } catch (cause) {
      this.review.error = describeError(cause);
    } finally {
      this.isRestoring = false;
    }
    await this.refreshSuggestions();
    if (restored && !this.review.result && !this.review.isScanning) await this.scan();
  }

  private async add(choose: () => Promise<DeveloperWorkspace | null>): Promise<void> {
    this.review.error = null;
    this.saveError = null;
    try {
      const workspace = await choose();
      if (!workspace) return;
      this.include([workspace]);
      const saved = this.port.saved();
      if (!saved.includes(workspace.path) && !(await this.port.save([...saved, workspace.path]))) {
        this.saveError = `${workspace.name} is scanned now but could not be remembered, so Clean will not include it. Add it again to retry.`;
      }
      await this.refreshSuggestions();
      await this.scan();
    } catch (cause) {
      this.review.error = describeError(cause);
    }
  }

  choose = () => this.add(() => this.port.pick());

  addSuggested = (path: string) => this.add(() => this.port.addSuggested(path));

  /** Scans the home folder once. It is not remembered and not part of Clean. */
  scanHome = async (): Promise<void> => {
    this.review.error = null;
    try {
      const workspace = await this.port.registerHome();
      this.workspaces = [workspace];
      this.select([workspace.id]);
      await this.scan();
    } catch (cause) {
      this.review.error = describeError(cause);
    }
  };

  toggle(id: string) {
    this.select(
      this.selectedIds.includes(id)
        ? this.selectedIds.filter((selected) => selected !== id)
        : [...this.selectedIds, id]
    );
  }

  async remove(id: string): Promise<void> {
    this.saveError = null;
    const removed = this.workspaces.find((workspace) => workspace.id === id);
    this.workspaces = this.workspaces.filter((workspace) => workspace.id !== id);
    // What was found in it leaves the review now, with any plan that names it.
    this.select(this.selectedIds.filter((selected) => selected !== id));
    if (this.selectedIds.length === 0) this.review.clear();
    if (!removed) return;
    await this.forget(removed.path);
    await this.refreshSuggestions();
  }

  async forgetRefused(path: string): Promise<void> {
    this.saveError = null;
    if (!(await this.forget(path))) return;
    this.refusals = this.refusals.filter((refusal) => refusal.path !== path);
    await this.refreshSuggestions();
  }
}
