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

const nativePort = {
  restore: tauriRestoreDeveloperWorkspaces,
  suggest: tauriSuggestDeveloperWorkspaces,
  pick: tauriPickDeveloperWorkspace,
  addSuggested: tauriAddSuggestedDeveloperWorkspace,
  registerHome: tauriRegisterDeveloperHomeWorkspace,
  saved: (): string[] => settingsStore.settings.project_folders ?? [],
  save: async (folders: string[]): Promise<void> => {
    if (await settingsStore.save({ project_folders: folders })) projectCleanupStore.invalidate();
  },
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

  constructor(
    private readonly review: ArtifactReviewStore,
    private readonly port: ProjectFoldersPort = nativePort
  ) {}

  private include(added: DeveloperWorkspace[]) {
    const known = new Set(this.workspaces.map((workspace) => workspace.id));
    this.workspaces = [...this.workspaces, ...added.filter((workspace) => !known.has(workspace.id))];
    this.selectedIds = [...new Set([...this.selectedIds, ...added.map((workspace) => workspace.id)])];
  }

  private async forget(path: string) {
    const saved = this.port.saved();
    if (saved.includes(path)) await this.port.save(saved.filter((folder) => folder !== path));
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
    try {
      const workspace = await choose();
      if (!workspace) return;
      this.include([workspace]);
      const saved = this.port.saved();
      if (!saved.includes(workspace.path)) await this.port.save([...saved, workspace.path]);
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
      this.selectedIds = [workspace.id];
      await this.scan();
    } catch (cause) {
      this.review.error = describeError(cause);
    }
  };

  toggle(id: string) {
    this.selectedIds = this.selectedIds.includes(id)
      ? this.selectedIds.filter((selected) => selected !== id)
      : [...this.selectedIds, id];
  }

  async remove(id: string): Promise<void> {
    const removed = this.workspaces.find((workspace) => workspace.id === id);
    this.workspaces = this.workspaces.filter((workspace) => workspace.id !== id);
    this.selectedIds = this.selectedIds.filter((selected) => selected !== id);
    // Nothing is left to review, so a plan made from it must not stay either.
    if (this.selectedIds.length === 0) this.review.clear();
    if (!removed) return;
    await this.forget(removed.path);
    await this.refreshSuggestions();
  }

  async forgetRefused(path: string): Promise<void> {
    await this.forget(path);
    this.refusals = this.refusals.filter((refusal) => refusal.path !== path);
    await this.refreshSuggestions();
  }
}
