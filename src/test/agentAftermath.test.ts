import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { render } from 'svelte/server';
import * as tauri from '../lib/utils/tauri';
import { AgentLeftoversStore, agentLeftoversStore } from '../lib/stores/agentLeftovers.svelte';
import { AgentSessionsStore } from '../lib/stores/agentSessions.svelte';
import { TaskFinishStore } from '../lib/stores/taskFinish.svelte';
import AgentLeftovers from '../lib/components/AgentLeftovers.svelte';
import { finishSummary, stopSummary } from '../lib/utils/agentAftermath';
import { deleteConsequence, importQuestion, importSummary, keepSummary, leavesLine, retentionLine } from '../lib/utils/agentSessions';
import { mockApi } from '../lib/api/mock';
import type { AgentLeftover, SessionDeletePreview, SessionImportOutcome, TaskFinishPreview, WorktreeItem } from '../lib/models/types';

const DAY = 86_400;

function leftover(id: string | null, overrides: Partial<AgentLeftover> = {}): AgentLeftover {
  return {
    id, pid: 10, kind: 'command', name: 'node', runs: 'vite', folder: '~/app', started_at: 1, memory_bytes: 1024,
    process_count: 1, hold: id ? null : 'terminal', ...overrides,
  };
}

const worktree = { id: 'worktree:1', name: 'app-task', branch: 'task', allocated_bytes: 2048, measurement_complete: true, state: 'recently_active' } as WorktreeItem;

function preview(overrides: Partial<TaskFinishPreview> = {}): TaskFinishPreview {
  return { id: 'review', worktree, leftovers: [leftover('one')], sessions: [], already_kept: 0, folder_stays: null, ...overrides };
}

beforeEach(() => {
  // The preview refuses every change; these tests drive the packaged path.
  vi.spyOn(tauri, 'refusalForPreview').mockReturnValue(null);
});
afterEach(() => vi.restoreAllMocks());

describe('Leftover processes (#593)', () => {
  it('stops exactly what the question named, not what the list says later', async () => {
    const stop = vi.spyOn(tauri, 'tauriStopAgentLeftovers').mockResolvedValue([{ pid: 10, state: 'stopped', message: null }]);
    vi.spyOn(tauri, 'tauriListAgentLeftovers').mockResolvedValue([]);
    const store = new AgentLeftoversStore();
    store.items = [leftover('one')];
    store.ask(store.stoppable);
    store.items = [leftover('one'), leftover('two', { pid: 11 })];
    await store.stop();
    expect(stop).toHaveBeenCalledWith(['one']);
    expect(store.asked).toBeNull();
  });

  it('shows a held leftover with its reason and no way to stop it', async () => {
    agentLeftoversStore.items = await mockApi.listAgentLeftovers();
    const body = render(AgentLeftovers).body;
    expect(body).toContain('aria-label="Stop vite"');
    expect(body).not.toContain('aria-label="Stop next"');
    expect(body).toContain('It is open in a terminal');
    expect(body).toContain('Stop all 2…');
  });

  it('says what did not stop', () => {
    expect(stopSummary([{ pid: 1, state: 'stopped', message: null }, { pid: 2, state: 'already_gone', message: null }])).toEqual({ ok: true, text: '2 processes stopped.' });
    const partial = stopSummary([{ pid: 1, state: 'stopped', message: null }, { pid: 2, state: 'changed', message: null }]);
    expect(partial.ok).toBe(false);
    expect(partial.text).toContain('PID 2 changed');
  });
});

describe('Finishing a task (#591)', () => {
  it('submits only steps that apply', async () => {
    vi.spyOn(tauri, 'tauriReviewTaskFinish').mockResolvedValue(preview());
    const finish = vi.spyOn(tauri, 'tauriFinishTask').mockResolvedValue({ stopped: [], kept: null, folder_removed: true, removed_bytes: 2048, problem: null });
    const store = new TaskFinishStore();
    await store.open('scan', worktree);
    await store.finish();
    expect(finish).toHaveBeenCalledWith('review', { stop_leftovers: true, keep_sessions: false, remove_folder: true });
    expect(store.outcome?.name).toBe('app-task');
  });

  it('keeps the folder while a leftover is left running in it', async () => {
    vi.spyOn(tauri, 'tauriReviewTaskFinish').mockResolvedValue(preview());
    const store = new TaskFinishStore();
    await store.open('scan', worktree);
    store.choice = { ...store.choice, stop_leftovers: false };
    expect(store.effective.remove_folder).toBe(false);
    expect(store.hasWork).toBe(false);
  });

  it('ignores the answer about a worktree the person closed', async () => {
    let answer: (value: TaskFinishPreview) => void = () => {};
    vi.spyOn(tauri, 'tauriReviewTaskFinish').mockReturnValue(new Promise((resolve) => (answer = resolve)));
    const store = new TaskFinishStore();
    const opened = store.open('scan', worktree);
    store.close();
    answer(preview());
    await opened;
    expect(store.preview).toBeNull();
  });

  it('reports every part of a finish, and why it ended early', () => {
    const text = finishSummary({
      stopped: [{ pid: 1, state: 'stopped', message: null }],
      kept: { kept: 1, already_kept: 0, bytes: 1, failed: [] },
      folder_removed: false,
      removed_bytes: 0,
      problem: 'Skipped because it now has uncommitted or untracked changes.',
    });
    expect(text).toContain('1 process stopped.');
    expect(text).toContain('1 session kept.');
    expect(text).toContain('uncommitted');
  });
});

describe('Keeping and deleting a session (#588)', () => {
  it('counts a session as leaving only while it has no current copy', async () => {
    const store = new AgentSessionsStore();
    await store.load();
    expect(store.leavingSoon.map((entry) => entry.title)).toEqual(['Why the menu bar icon disappears after sleep']);
    await store.keep(store.leavingSoon.map((entry) => entry.key));
    expect(store.keepResult?.kept).toBe(1);
    expect(store.leavingSoon).toEqual([]);
  });

  it('deletes only the session the question named', async () => {
    const remove = vi.spyOn(tauri, 'tauriDeleteAgentSession').mockResolvedValue({ files: 1, bytes: 1 });
    const store = new AgentSessionsStore();
    await store.load();
    await store.confirmDelete();
    expect(remove).not.toHaveBeenCalled();
    await store.askDelete(store.sessions[0].key);
    await store.confirmDelete();
    expect(remove).toHaveBeenCalledTimes(1);
    expect(store.deletion).toBeNull();
    expect(store.deleted).toBe(store.sessions[0].title);
  });

  it('asks about one session at a time, however slow its check is', async () => {
    const answers: ((value: SessionDeletePreview) => void)[] = [];
    const check = vi.spyOn(tauri, 'tauriPrepareAgentSessionDelete').mockImplementation(() => new Promise((resolve) => answers.push(resolve)));
    const store = new AgentSessionsStore();
    const first = store.askDelete('a');
    expect(store.asking).toBe('a');
    await store.askDelete('b');
    expect(check).toHaveBeenCalledTimes(1);
    answers[0]({ id: '1', key: 'a', tool: 'claude', session_id: 'a', title: 'A', cwd: null, last_activity_at: null, files: 1, bytes: 1, kept: null });
    await first;
    expect(store.asking).toBeNull();
    expect(store.deletion?.key).toBe('a');
    // The question is open now; another press changes nothing in it.
    await store.askDelete('b');
    expect(store.deletion?.key).toBe('a');
    store.closeDelete();
    check.mockRejectedValue('It may be in use.');
    await store.askDelete('b');
    expect(store.asking).toBeNull();
    expect(store.careError).toBe('It may be in use.');
  });

  it('reads once more after a change that a running read may have missed', async () => {
    const before = await mockApi.getAgentSessions();
    const answers: (() => void)[] = [];
    const read = vi.spyOn(tauri, 'tauriGetAgentSessions').mockImplementation(() => new Promise((resolve) => answers.push(() => resolve(before))));
    vi.spyOn(tauri, 'tauriKeepAgentSessions').mockResolvedValue({ kept: 1, already_kept: 0, bytes: 1, failed: [] });
    const store = new AgentSessionsStore();
    const opened = store.load();
    const kept = store.keep([before.projects[0].sessions[0].key]);
    await vi.waitFor(() => expect(store.keepResult?.kept).toBe(1));
    expect(read).toHaveBeenCalledTimes(1);
    answers[0]();
    await opened;
    await vi.waitFor(() => expect(read).toHaveBeenCalledTimes(2));
    answers[1]();
    await kept;
    expect(store.keeping).toBe(false);
  });

  it('asks about a kept copy as what it is, and not as a file from somebody', async () => {
    const store = new AgentSessionsStore();
    await store.load();
    const copy = store.onlyHere[0];
    await store.restore(copy);
    expect(store.importStep).toBe('review');
    expect(store.bundle?.sessions).toHaveLength(1);
    const restore = importQuestion(store.bundle!, store.restoring);
    expect(restore.title).toBe('Restore this session?');
    expect(restore.detail).toBe('It goes back where Claude Code looks for it. Files you already have are kept.');
    store.closeImport();
    await store.openBundle();
    expect(importQuestion(store.bundle!, store.restoring).detail).toContain('someone you trust');
  });

  it('says what an import wrote and what it left alone', () => {
    const outcome = { written_files: 1, kept_existing: [], rewritten_files: 0, sessions: 1, bytes: 1 } as unknown as SessionImportOutcome;
    expect(importSummary(outcome, null)).toEqual({ title: 'Sessions imported', message: '1 file written.' });
    expect(importSummary({ ...outcome, written_files: 2, kept_existing: ['a'], rewritten_files: 2 }, null).message).toBe(
      '2 files written. 1 file you already had was kept, not replaced. The project folder was updated in 2 files.',
    );
    expect(importSummary(outcome, { tool: 'codex', title: 'Plan' })).toEqual({
      title: 'Session restored', message: '“Plan” is back where Codex looks for it.',
    });
  });

  it('states a date only when the setting is known', () => {
    const tool = (days: number | null, source: 'default' | 'managed' | 'unreadable') => [{ tool: 'claude' as const, retention: { days, source } }];
    expect(retentionLine(tool(30, 'default'))).toContain('about 30 days');
    expect(retentionLine(tool(14, 'managed'))).toContain('Your organization');
    expect(retentionLine(tool(null, 'unreadable'))).not.toMatch(/\d/);
    expect(leavesLine(3 * DAY, 0)).toBe('Goes in 3 days');
    expect(leavesLine(DAY, 0)).toBe('Goes in a day');
    expect(leavesLine(0, DAY)).toBe('May go any time');
  });

  it('names what deleting costs', () => {
    expect(deleteConsequence({ kept: 'current' })).toContain('restore');
    expect(deleteConsequence({ kept: 'older' })).toContain('older copy');
    expect(deleteConsequence({ kept: null })).toContain('no copy');
    expect(keepSummary({ kept: 0, already_kept: 1, bytes: 0, failed: [{ key: 'k', message: 'disk full' }] })).toContain('disk full');
  });
});
