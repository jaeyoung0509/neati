import type { IdenticalGroup, IdenticalReport, IdenticalSearchProgress, KeptCopy } from '../models/types';
import { describeError } from '../utils/errors';
import { tauriCancelIdenticalFiles, tauriFindIdenticalFiles, tauriShareIdenticalFiles } from '../utils/tauri';

/** What sharing did, over every group of one confirmation. */
export interface SharedSummary {
  shared: number;
  saved: number;
  kept: KeptCopy[];
  /** Groups that could not be tried, with the reason. */
  failed: string[];
}

/**
 * Identical files that share one copy (#616). Groups run one after another,
 * so the person can stop between them.
 */
export class IdenticalFilesStore {
  report = $state<IdenticalReport | null>(null);
  progress = $state<IdenticalSearchProgress | null>(null);
  looking = $state(false);
  stopping = $state(false);
  error = $state<string | null>(null);
  /** The question on the page, with exactly the groups it is about. */
  asked = $state<IdenticalGroup[] | null>(null);
  sharing = $state<{ at: number; of: number } | null>(null);
  summary = $state<SharedSummary | null>(null);

  get busy(): boolean {
    return this.looking || this.sharing !== null;
  }

  async find(): Promise<void> {
    if (this.busy) return;
    this.looking = true;
    this.stopping = false;
    this.error = null;
    this.summary = null;
    this.progress = null;
    try {
      this.report = await tauriFindIdenticalFiles((progress) => (this.progress = progress));
    } catch (error) {
      if (!this.stopping) this.error = describeError(error, 'neati could not look for identical files.');
    } finally {
      this.looking = false;
      this.stopping = false;
      this.progress = null;
    }
  }

  /** Stops looking at once, or sharing after the group it is on. */
  async stop(): Promise<void> {
    if (!this.busy || this.stopping) return;
    this.stopping = true;
    if (!this.looking) return;
    try {
      await tauriCancelIdenticalFiles();
    } catch (error) {
      this.stopping = false;
      this.error = describeError(error, 'It could not be stopped.');
    }
  }

  ask(groups: IdenticalGroup[]): void {
    if (!this.busy && groups.length > 0) this.asked = groups;
  }

  dismiss(): void {
    this.asked = null;
  }

  async confirm(): Promise<void> {
    const groups = this.asked;
    if (!groups || this.busy) return;
    this.asked = null;
    this.stopping = false;
    this.error = null;
    const summary: SharedSummary = { shared: 0, saved: 0, kept: [], failed: [] };
    for (const [index, group] of groups.entries()) {
      if (this.stopping) break;
      this.sharing = { at: index + 1, of: groups.length };
      try {
        const outcome = await tauriShareIdenticalFiles(group.id);
        summary.shared += outcome.shared;
        summary.saved += outcome.saved;
        summary.kept.push(...outcome.kept);
      } catch (error) {
        summary.failed.push(describeError(error, 'One group was left as it was.'));
      }
      // A group is used once, whatever came of it.
      if (this.report) this.report = { ...this.report, groups: this.report.groups.filter((row) => row.id !== group.id) };
    }
    this.sharing = null;
    this.stopping = false;
    this.summary = summary;
  }
}

export const identicalFilesStore = new IdenticalFilesStore();
