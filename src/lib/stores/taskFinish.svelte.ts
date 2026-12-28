import type { TaskFinishChoice, TaskFinishOutcome, TaskFinishPreview, WorktreeItem } from '../models/types';
import { describeError } from '../utils/errors';
import { refusalForPreview, tauriFinishTask, tauriReviewTaskFinish } from '../utils/tauri';

/**
 * Finishing the task a worktree was made for (#591): one question about its
 * leftover processes, its sessions and its folder. The backend holds the
 * exact units; this store submits the review's id and what stayed checked.
 */
export class TaskFinishStore {
  /** The worktree being asked about; the review may still be loading. */
  worktree = $state<WorktreeItem | null>(null);
  preview = $state<TaskFinishPreview | null>(null);
  choice = $state<TaskFinishChoice>({ stop_leftovers: true, keep_sessions: true, remove_folder: true });
  finishing = $state(false);
  error = $state<string | null>(null);
  outcome = $state<{ name: string; result: TaskFinishOutcome } | null>(null);
  private asked = 0;

  get canStop(): boolean {
    return (this.preview?.leftovers.length ?? 0) > 0;
  }

  get canKeep(): boolean {
    return (this.preview?.sessions.length ?? 0) > 0;
  }

  /** A process still working in the folder would keep it. */
  get canRemove(): boolean {
    return !!this.preview && this.preview.folder_stays === null && (!this.canStop || this.choice.stop_leftovers);
  }

  /** What a click does now, after the steps that cannot apply are left out. */
  get effective(): TaskFinishChoice {
    return {
      stop_leftovers: this.canStop && this.choice.stop_leftovers,
      keep_sessions: this.canKeep && this.choice.keep_sessions,
      remove_folder: this.canRemove && this.choice.remove_folder,
    };
  }

  get hasWork(): boolean {
    return Object.values(this.effective).some(Boolean);
  }

  async open(scanId: string, worktree: WorktreeItem): Promise<void> {
    if (this.finishing) return;
    const asked = ++this.asked;
    this.worktree = worktree;
    this.preview = null;
    this.error = null;
    this.outcome = null;
    this.choice = { stop_leftovers: true, keep_sessions: true, remove_folder: true };
    try {
      const preview = await tauriReviewTaskFinish(scanId, worktree.id);
      if (asked === this.asked) this.preview = preview;
    } catch (error) {
      if (asked === this.asked) this.error = describeError(error, 'This worktree could not be checked.');
    }
  }

  close(): void {
    if (this.finishing) return;
    this.asked += 1;
    this.worktree = null;
    this.preview = null;
    this.error = null;
  }

  /** Runs the confirmed finish; `true` when something may have changed. */
  async finish(): Promise<boolean> {
    const preview = this.preview;
    if (!preview || this.finishing || !this.hasWork) return false;
    this.error = refusalForPreview('Finishing a task');
    if (this.error) return false;
    this.finishing = true;
    try {
      this.outcome = { name: preview.worktree.name, result: await tauriFinishTask(preview.id, this.effective) };
      this.worktree = null;
      this.preview = null;
      return true;
    } catch (error) {
      this.error = describeError(error, 'The task could not be finished.');
      return false;
    } finally {
      this.finishing = false;
    }
  }
}

export const taskFinishStore = new TaskFinishStore();
