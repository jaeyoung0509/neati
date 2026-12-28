import type {
  AgentLeftover,
  AgentLeftoverStop,
  AgentSessionSummary,
  TaskFinishChoice,
  TaskFinishOutcome,
  TaskFinishPreview,
  WorktreeItem,
} from '../../models/types';

const NOW = Math.floor(Date.now() / 1000);
const HOUR = 3_600;
const MIB = 1024 * 1024;

function leftover(pid: number, overrides: Partial<AgentLeftover>): AgentLeftover {
  return {
    id: `leftover-${pid}`,
    pid,
    kind: 'command',
    name: 'node',
    runs: null,
    folder: null,
    started_at: NOW - 20 * HOUR,
    memory_bytes: 120 * MIB,
    process_count: 1,
    hold: null,
    ...overrides,
  };
}

/** What ended agent sessions left running, and finishing one worktree (#591, #593). */
export function createAgentAftermathMock(
  worktrees: () => Promise<WorktreeItem[]>,
  sessions: () => Promise<AgentSessionSummary[]>,
) {
  let running: AgentLeftover[] = [
    leftover(4120, { runs: 'vite', folder: '~/code/neati-worktrees/scan-speed', memory_bytes: 412 * MIB, process_count: 3 }),
    leftover(4377, { runs: '@playwright/mcp', kind: 'probable_mcp_server', folder: '~/code/neati', started_at: NOW - 52 * HOUR }),
    leftover(5210, { runs: 'next', folder: '~/code/storefront', started_at: NOW - 3 * HOUR, id: null, hold: 'terminal' }),
  ];
  const reviews = new Map<string, TaskFinishPreview>();
  let counter = 0;

  function stop(ids: string[]): AgentLeftoverStop[] {
    const chosen = running.filter((item) => item.id !== null && ids.includes(item.id));
    if (chosen.length !== ids.length) throw new Error('This list is out of date. List the leftovers again.');
    running = running.filter((item) => !chosen.includes(item));
    return chosen.map((item) => ({ pid: item.pid, state: 'stopped', message: null }));
  }

  return {
    async list(): Promise<AgentLeftover[]> {
      return structuredClone(running);
    },
    async stop(ids: string[]): Promise<AgentLeftoverStop[]> {
      return stop(ids);
    },
    async review(worktreeId: string): Promise<TaskFinishPreview> {
      const worktree = (await worktrees()).find((item) => item.id === worktreeId);
      if (!worktree) throw new Error('These worktrees were found by an older scan. Scan again.');
      const preview: TaskFinishPreview = {
        id: `00000000-0000-4000-9000-${String(++counter).padStart(12, '0')}`,
        worktree,
        leftovers: running.filter((item) => item.id !== null).slice(0, 1),
        sessions: (await sessions()).filter((entry) => entry.kept !== 'current').slice(0, 2),
        already_kept: 1,
        folder_stays: worktree.state === 'has_changes' ? 'Skipped because it now has uncommitted or untracked changes.' : null,
      };
      reviews.set(preview.id, preview);
      return structuredClone(preview);
    },
    async finish(previewId: string, choice: TaskFinishChoice): Promise<TaskFinishOutcome> {
      const preview = reviews.get(previewId);
      if (!preview) throw new Error('This review expired or was already used. Prepare it again.');
      reviews.delete(previewId);
      const removed = choice.remove_folder && preview.folder_stays === null;
      return {
        stopped: choice.stop_leftovers ? stop(preview.leftovers.flatMap((item) => item.id ?? [])) : [],
        kept: choice.keep_sessions
          ? { kept: preview.sessions.length, already_kept: 0, bytes: 6 * MIB, failed: [] }
          : null,
        folder_removed: removed,
        removed_bytes: removed ? preview.worktree.allocated_bytes : 0,
        problem: null,
      };
    },
  };
}
