import type { AgentIntegrationInfo, AgentIntegrationResult, AgentWait } from '../../models/types';

/** Browser-preview fixtures for agents that wait for the person (#613). */
export function createAgentWaitsMock() {
  const started = Math.floor(Date.now() / 1000);
  const waits: AgentWait[] = [
    { id: 'claude:preview-1', tool_id: 'claude', tool_name: 'Claude Code', project: 'storefront', kind: 'approval', since: started - 190 },
    { id: 'codex:preview-2', tool_id: 'codex', tool_name: 'Codex', project: 'design-system · dark-mode', kind: 'answered', since: started - 720 },
  ];
  const connected = new Set<string>(['antigravity']);
  const tool = (tool_id: string, display_name: string, supported: boolean, installed: boolean, config_path: string | null): AgentIntegrationInfo =>
    ({ tool_id, display_name, supported, installed, integration_active: connected.has(tool_id), config_path, description: '' });
  return {
    async list(): Promise<AgentWait[]> {
      return connected.has('claude') || connected.has('codex') ? waits.map((wait) => ({ ...wait })) : [];
    },
    async show(): Promise<void> {},
    async integrations(): Promise<AgentIntegrationInfo[]> {
      return [
        tool('claude', 'Claude Code', true, true, '~/.claude/settings.json'),
        tool('codex', 'Codex', true, true, '~/.codex/hooks.json'),
        tool('antigravity', 'Antigravity', false, true, '~/.gemini/antigravity/hooks.json'),
        tool('cursor', 'Cursor Agent CLI', false, false, '~/.cursor/hooks.json'),
        tool('grok', 'Grok Build', false, false, '~/.grok/hooks.json'),
        tool('copilot', 'GitHub Copilot CLI', false, false, '~/.copilot/hooks.json'),
        tool('gemini', 'Gemini CLI', false, false, null),
        tool('opencode', 'OpenCode', false, false, null),
      ];
    },
    async connect(tool_id: string): Promise<AgentIntegrationResult> {
      await new Promise((resolve) => setTimeout(resolve, 400));
      connected.add(tool_id);
      return { tool_id, success: true, message: 'Connected.' };
    },
    async disconnect(tool_id: string): Promise<AgentIntegrationResult> {
      connected.delete(tool_id);
      return { tool_id, success: true, message: 'Disconnected.' };
    },
  };
}
