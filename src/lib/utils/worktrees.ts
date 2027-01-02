import type { WorktreeAgent, WorktreeItem, WorktreeRemovalResult, WorktreeState } from '../models/types';
import { formatBytes } from './format';
import { takenLabel } from './removalOutcome';

/** A few words for a worktree's state. */
export function worktreeStateLabel(state: WorktreeState): string {
  switch (state) {
    case 'finished':
      return 'Finished';
    case 'recently_active':
      return 'Recently worked on';
    case 'activity_unknown':
      return 'Activity unknown';
    case 'has_changes':
      return 'Uncommitted changes';
    case 'has_submodules':
      return 'Has submodules';
    case 'locked':
      return 'Locked';
    case 'commits_only_here':
      return 'Commits only here';
    case 'in_use':
      return 'In use';
    case 'use_unknown':
      return 'Use unknown';
    case 'missing':
      return 'Folder gone';
    case 'refused':
      return 'Not checked';
    default:
      return 'Not checked';
  }
}

/** Why a worktree is or is not removable, for a tooltip or detail line. */
export function worktreeStateDetail(item: WorktreeItem, idleDays: number): string {
  switch (item.state) {
    case 'finished':
      if (item.ignored_files.length > 0) return ignoredFilesNote(item);
      return `Everything is committed and on a branch, nothing uses it, and nobody has worked in it for ${idleDays} days.`;
    case 'recently_active':
      return `Worked on within ${idleDays} days, or a process works inside it.`;
    case 'activity_unknown':
      return 'neati could not tell when it was last worked on.';
    case 'has_changes':
      return 'It has uncommitted or untracked files that exist only here.';
    case 'has_submodules':
      return 'Git does not remove a worktree with submodules without force; neati never forces.';
    case 'locked':
      return 'It is locked with git worktree lock.';
    case 'commits_only_here':
      return 'Its detached commit is on no branch or tag, so removing it could lose that commit.';
    case 'in_use':
      return 'A running process has files open in it.';
    case 'use_unknown':
      return 'neati could not confirm that nothing is using it.';
    case 'missing':
      return 'Git still lists it, but the folder is gone. Nothing to remove here.';
    case 'refused':
      return item.reason ?? 'It could not be checked safely.';
    default:
      return 'It could not be checked safely.';
  }
}

/** Files Git ignores that go with the folder, for the row and the question. */
export function ignoredFilesNote(item: Pick<WorktreeItem, 'ignored_files'>): string {
  const files = item.ignored_files;
  if (files.length === 0) return '';
  const shown = files.slice(0, 3).join(', ');
  return `Only here, not in Git: ${shown}${files.length > 3 ? ` and ${files.length - 3} more` : ''}`;
}

/** What a removal did, and why it left something. Null when there is nothing to say. */
export function worktreeRemovalNotice(result: WorktreeRemovalResult): { variant: 'success' | 'warning'; title: string; message: string } | null {
  const { removed, failed } = result;
  if (removed.length === 0 && failed.length === 0) return null;
  const taken = takenLabel(removed.length, failed.filter((item) => item.status === 'partial').length, 'worktree');
  return {
    variant: failed.length > 0 ? 'warning' : 'success',
    title: taken ? `Removed ${taken}${removed.length > 0 ? ` · ${formatBytes(result.reclaimed_bytes)}` : ''}` : 'Nothing was removed',
    message: failed.length > 0
      ? failed.map((item) => `${item.name}: ${item.message}`).join(' ')
      : 'Their branches and commits are still in the repository.',
  };
}

export function worktreeAgentLabel(agent: WorktreeAgent | null): string | null {
  switch (agent) {
    case 'codex':
      return 'Codex';
    case 'claude_code':
      return 'Claude Code';
    default:
      return null;
  }
}
