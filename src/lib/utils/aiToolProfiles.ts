import type { AiAccountUsage, AiProfileTool, AiProviderUsage, AiToolProfile } from '../models/types';

export const AI_PROFILE_TOOLS: ReadonlyArray<{ id: AiProfileTool; label: string; defaultDir: string }> = [
  { id: 'claude', label: 'Claude Code', defaultDir: '~/.claude' },
  { id: 'codex', label: 'Codex', defaultDir: '~/.codex' },
  { id: 'gemini', label: 'Gemini / Antigravity', defaultDir: '~/.gemini' },
  { id: 'opencode', label: 'OpenCode', defaultDir: '~/.opencode' },
  { id: 'cursor', label: 'Cursor', defaultDir: '~/.cursor' },
];

/** Must match the backend cap; the backend refuses a longer list regardless. */
export const MAX_AI_TOOL_PROFILES = 8;

export function aiProfileToolLabel(tool: AiProfileTool): string {
  return AI_PROFILE_TOOLS.find((entry) => entry.id === tool)?.label ?? tool;
}

export function hasProfile(profiles: readonly AiToolProfile[], candidate: AiToolProfile): boolean {
  return profiles.some((profile) => profile.tool === candidate.tool && profile.path === candidate.path);
}

/**
 * The extra accounts of a tool whose profile is still saved, under the name it
 * has now. A tool lists them in the order of the profiles it was `asked` for;
 * a row that does not line up with those cannot be told apart and shows none.
 */
export function savedAccounts(
  provider: Pick<AiProviderUsage, 'id' | 'accounts'>,
  asked: readonly AiToolProfile[],
  saved: readonly AiToolProfile[],
): AiAccountUsage[] {
  const profiles = asked.filter((profile) => profile.tool === provider.id);
  if (profiles.length !== provider.accounts.length) return [];
  return provider.accounts.flatMap((account, index) => {
    const now = saved.find((profile) => hasProfile([profile], profiles[index]));
    if (!now) return [];
    // A name that was cleared is gone too; the next answer derives one.
    const unnamed = profiles[index].label ? profileFolderName(now.path) : account.label;
    return [{ ...account, label: now.label || unnamed }];
  });
}

/** `/Users/me/.claude-work` → `.claude-work`, for a compact row label. */
export function profileFolderName(path: string): string {
  const parts = path.replace(/[\\/]+$/, '').split(/[\\/]/);
  return parts[parts.length - 1] || path;
}
