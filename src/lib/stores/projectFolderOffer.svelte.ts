import type { DeveloperWorkspaceSuggestion } from '../models/types';
import { describeError } from '../utils/errors';
import { tauriAddSuggestedDeveloperWorkspace, tauriSuggestDeveloperWorkspaces } from '../utils/tauri';
import { projectCleanupStore } from './projectCleanup.svelte';
import { rememberProjectFolder } from './projectFolders.svelte';
import { worktreeStore } from './worktrees.svelte';

const nativePort = {
  suggest: tauriSuggestDeveloperWorkspaces,
  add: tauriAddSuggestedDeveloperWorkspace,
  remember: rememberProjectFolder,
  /** What a saved folder feeds: project output and worktrees, both read-only. */
  check: () => {
    void projectCleanupStore.refresh();
    void worktreeStore.scan();
  },
};

/**
 * The project folder neati offers before one is saved (#597). Projects,
 * Worktrees and Clean all stay empty without one, and neati already knows
 * likely folders, so one click replaces a trip to a file dialog. It is only a
 * hint: nothing is saved or scanned until the person adds it.
 */
export class ProjectFolderOfferStore {
  suggestion = $state<DeveloperWorkspaceSuggestion | null>(null);
  isAdding = $state(false);
  error = $state<string | null>(null);
  private loading: Promise<void> | null = null;

  constructor(private readonly port: typeof nativePort = nativePort) {}

  /** Looks once; Home and Worktrees share the answer. */
  load(): Promise<void> {
    this.loading ??= this.port
      .suggest()
      .then((suggestions) => { this.suggestion = suggestions[0] ?? null; })
      // No hint is not a failure: the page still offers its own way to add one.
      .catch(() => { this.loading = null; });
    return this.loading;
  }

  async accept(): Promise<void> {
    const offered = this.suggestion;
    if (!offered || this.isAdding) return;
    this.isAdding = true;
    this.error = null;
    try {
      const folder = await this.port.add(offered.path);
      if (!(await this.port.remember(folder.path))) {
        this.error = 'The folder could not be saved. Try again.';
        return;
      }
      this.suggestion = null;
      this.loading = null;
      this.port.check();
    } catch (cause) {
      this.error = describeError(cause);
    } finally {
      this.isAdding = false;
    }
  }
}

export const projectFolderOfferStore = new ProjectFolderOfferStore();
