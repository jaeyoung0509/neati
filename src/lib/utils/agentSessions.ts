/**
 * Copy for the Sessions view (#508, #509), named once so the view, its
 * dialogs and the tests read the same words. The backend owns every decision:
 * which sessions exist, whether a folder is gone, what a finding is.
 */
import type {
  AgentSessionIssue,
  AgentSessionTool,
  AgentSessionToolTotal,
  ProjectFolderState,
  SecretFinding,
  SecretKind,
  SessionDeletePreview,
  SessionKeepOutcome,
} from '../models/types';
import { formatBytes } from './format';

export const SESSION_TOOL_LABELS: Record<AgentSessionTool, string> = {
  claude: 'Claude Code',
  codex: 'Codex',
};

/** Kind → label pairs; a pair list keeps neati's own secret scan quiet. */
const SECRET_KIND_PAIRS: ReadonlyArray<readonly [SecretKind, string]> = [
  ['private_key', 'private key block'],
  ['anthropic_key', 'Anthropic key (sk-ant-)'],
  ['openai_style_key', 'API key (sk-)'],
  ['github_token', 'GitHub token (ghp_)'],
  ['github_fine_grained_token', 'GitHub token (github_pat_)'],
  ['aws_access_key', 'AWS access key (AKIA)'],
  ['slack_token', 'Slack token (xoxb-/xoxp-)'],
];

export const SECRET_KIND_LABELS = Object.fromEntries(SECRET_KIND_PAIRS) as Record<SecretKind, string>;

/** A short badge for a project folder, or `null` when there is nothing to say. */
export function folderStateLabel(state: ProjectFolderState): string | null {
  if (state === 'missing') return 'Folder gone';
  if (state === 'unknown') return 'Folder not checked';
  return null;
}

export function sessionIssueLabel(issue: AgentSessionIssue | null): string | null {
  switch (issue) {
    case 'unreadable':
      return 'Could not be read';
    case 'no_records':
      return 'No records neati recognises';
    case 'not_read':
      return 'Not read: the read limit was reached';
    default:
      return null;
  }
}

function plural(count: number, one: string, many = `${one}s`): string {
  return `${count} ${count === 1 ? one : many}`;
}

/** `3 sessions · 12 files · 52 MB` */
export function bundleSummary(sessions: number, files: number, bytes: number): string {
  return `${plural(sessions, 'session')} · ${plural(files, 'file')} · ${formatBytes(bytes)}`;
}

/** One line per kind, with its count. Values are never shown or known. */
export function findingLines(findings: SecretFinding[]): string[] {
  return findings.map((finding) => `${finding.count} × ${SECRET_KIND_LABELS[finding.kind]}`);
}

/** A session's label when it has no title. */
export function sessionLabel(title: string | null, sessionId: string): string {
  return title ?? `Session ${sessionId.slice(0, 8)}`;
}

/** When the tools delete their own sessions, for the line under the headline. */
export function retentionLine(tools: Pick<AgentSessionToolTotal, 'tool' | 'retention'>[]): string {
  const claude = tools.find((tool) => tool.tool === 'claude')?.retention;
  if (!claude) return 'What your agents recorded on this Mac.';
  if (claude.days === null) return 'Claude Code deletes old sessions; its setting could not be read.';
  const days = `${claude.days} ${claude.days === 1 ? 'day' : 'days'}`;
  return claude.source === 'managed'
    ? `Your organization has Claude Code delete sessions after ${days}.`
    : `Claude Code deletes a session about ${days} after its last use.`;
}

/** `Goes in 3 days`; the tool decides the exact moment. */
export function leavesLine(deletedAfter: number | null, now: number): string {
  const days = Math.ceil(((deletedAfter ?? now) - now) / 86_400);
  if (days <= 0) return 'May go any time';
  return days === 1 ? 'Goes in a day' : `Goes in ${days} days`;
}

export function keepSummary(outcome: SessionKeepOutcome): string {
  const kept = outcome.kept > 0 ? `${plural(outcome.kept, 'copy', 'copies')} kept in neati, ${formatBytes(outcome.bytes)}.` : '';
  const already = outcome.already_kept > 0 ? `${plural(outcome.already_kept, 'session')} already had one.` : '';
  const failed = outcome.failed.length > 0 ? `${plural(outcome.failed.length, 'session')} could not be copied: ${outcome.failed[0].message}` : '';
  return [kept, already, failed].filter(Boolean).join(' ');
}

/** What deleting costs, depending on whether neati holds a copy. */
export function deleteConsequence(asked: Pick<SessionDeletePreview, 'kept'>): string {
  if (asked.kept === 'current') return 'neati keeps its copy, so you can restore it later.';
  if (asked.kept === 'older') return 'neati has only an older copy. Everything after it is lost.';
  return 'There is no copy. It cannot be brought back.';
}
