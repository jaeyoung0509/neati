/** Projects and agent sessions that look alive in the preview. */
import type {
  AgentActivitySnapshot,
  AgentQuickSummary,
} from '../../models/types';

export const agentActivityMock = {
  async getProjectContext(_force = false): Promise<AgentActivitySnapshot> {
    const observedAt = Math.floor(Date.now() / 1000);
    return {
      observed_at: observedAt,
      quality: 'fresh',
      projects: [
        {
          identity: {
            id: 'project-neati-preview',
            display_name: 'neati',
            location_hint: 'Myproject/clean1',
            display_path: '~/Myproject/clean1',
            repository_id: 'repository-neati-preview',
            worktree_id: null,
            is_worktree: false,
            branch: 'feature/75-agent-project-cockpit',
            is_dirty: true,
            is_detached: false,
          },
          sessions: [
            {
              id: 'session-antigravity-preview',
              tool_id: 'antigravity',
              tool_name: 'Antigravity',
              status: 'working',
              attention_reason: null,
              evidence: 'process_observed',
              observed_at: observedAt,
              started_at: observedAt - 1320,
              elapsed_seconds: 1320,
              cpu_percent: 6.4,
              memory_bytes: 468 * 1024 * 1024,
              project_id: 'project-neati-preview',
              worktree_id: null,
              detail: 'Process observed · detailed status unavailable',
              can_stop: true,
              stop_lease_id: 'lease-antigravity-mock',
            },
          ],
          last_seen_at: observedAt,
          dev_ports: [5173],
          artifact_size_bytes: 1024 * 1024 * 50,
        },
        {
          identity: {
            id: 'project-design-preview',
            display_name: 'design-system',
            location_hint: 'worktrees/design-system',
            display_path: '~/worktrees/design-system',
            repository_id: 'repository-design-preview',
            worktree_id: 'worktree-design-preview',
            is_worktree: true,
            branch: 'feature/token-audit',
            is_dirty: false,
            is_detached: false,
          },
          sessions: [
            {
              id: 'session-claude-preview',
              tool_id: 'claude',
              tool_name: 'Claude Code',
              status: 'working',
              attention_reason: null,
              evidence: 'process_observed',
              observed_at: observedAt,
              started_at: observedAt - 420,
              elapsed_seconds: 420,
              cpu_percent: 2.1,
              memory_bytes: 224 * 1024 * 1024,
              project_id: 'project-design-preview',
              worktree_id: 'worktree-design-preview',
              detail: 'Process observed · detailed status unavailable',
              can_stop: true,
              stop_lease_id: 'lease-claude-mock',
            },
          ],
          last_seen_at: observedAt,
          dev_ports: [3000],
          artifact_size_bytes: 1024 * 1024 * 120,
        },
      ],
      unassigned_sessions: [],
      adapters: [
        { tool_id: 'antigravity', display_name: 'Antigravity', state: 'process_only', evidence: 'process_observed', message: 'Process observed · detailed status unavailable.', installed_version: '2.0.0' },
        { tool_id: 'claude', display_name: 'Claude Code', state: 'process_only', evidence: 'process_observed', message: 'Process observed · detailed status unavailable.', installed_version: '1.0.0' },
        { tool_id: 'cursor', display_name: 'Cursor Agent CLI', state: 'not_installed', evidence: null, message: 'Not installed in a supported location.', installed_version: null },
        { tool_id: 'grok', display_name: 'Grok Build', state: 'not_installed', evidence: null, message: 'Not installed in a supported location.', installed_version: null },
        { tool_id: 'copilot', display_name: 'GitHub Copilot CLI', state: 'not_installed', evidence: null, message: 'Not installed in a supported location.', installed_version: null },
        { tool_id: 'gemini', display_name: 'Gemini CLI (legacy / enterprise)', state: 'process_only', evidence: null, message: 'Process-only observation.', installed_version: null },
        { tool_id: 'codex', display_name: 'Codex CLI', state: 'process_only', evidence: null, message: 'Process-only observation.', installed_version: null },
        { tool_id: 'opencode', display_name: 'OpenCode', state: 'process_only', evidence: null, message: 'Process-only baseline.', installed_version: null },
      ],
      partial_errors: [],
    };
  },

  async requestStopAgentSession(_sessionId: string, _leaseId: string): Promise<void> {
    // Mock successful stop
  },

  async getAgentQuickSummary(): Promise<AgentQuickSummary | null> {
    return {
      active_count: 2,
      attention_count: 0,
      sessions: [
        {
          session_id: 'session-antigravity-preview',
          tool_name: 'Antigravity',
          project_name: 'neati',
          status: 'working',
          evidence: 'process_observed',
          elapsed_seconds: 1320,
        },
        {
          session_id: 'session-claude-preview',
          tool_name: 'Claude Code',
          project_name: 'design-system',
          status: 'working',
          evidence: 'process_observed',
          elapsed_seconds: 420,
        },
      ],
    };
  },

  async openProjectInTerminal(_projectId: string): Promise<void> {
    // Mock open project in terminal
  },
};
