import type { AwakeAgentId, AwakeRule, AwakeRuleStatus, AwakeState } from '../models/types';
import { formatTimeUntil } from './format';

export const AWAKE_AGENT_OPTIONS: ReadonlyArray<{
  id: AwakeAgentId;
  label: string;
  hint: string;
}> = [
  { id: 'codex', label: 'Codex', hint: 'Codex CLI activity' },
  { id: 'claude', label: 'Claude Code', hint: 'Claude Code activity' },
  { id: 'antigravity', label: 'Antigravity', hint: 'agy / antigravity activity' },
  { id: 'opencode', label: 'OpenCode / OMP', hint: 'opencode / omp activity' },
];

const agentLabels = new Map<AwakeAgentId, string>(
  AWAKE_AGENT_OPTIONS.map((agent) => [agent.id, agent.label])
);

export function awakeAgentLabel(agentId: AwakeAgentId): string {
  return agentLabels.get(agentId) ?? agentId;
}

export function toggleAwakeAgent(
  selected: readonly AwakeAgentId[],
  agentId: AwakeAgentId
): AwakeAgentId[] {
  return selected.includes(agentId)
    ? selected.filter((candidate) => candidate !== agentId)
    : [...selected, agentId];
}

/** Names stored by the built-in rules that read like settings, not like apps. */
const BUILT_IN_NAMES: Readonly<Record<string, string>> = {
  'Claude Code / Claude Desktop': 'Claude',
  Opencode: 'OpenCode',
  'OMP (Opencode)': 'OMP',
  'Warp + Codex/OMP (compound)': 'Agents in Warp',
  'Terminal / iTerm2 / Ghostty': 'Terminal, iTerm2 or Ghostty',
};

function plainName(name: string): string {
  return BUILT_IN_NAMES[name] ?? name;
}

/** What a rule is called on screen. */
export function awakeRuleName(rule: AwakeRule): string {
  return plainName(rule.application?.display_name?.trim() || rule.app_name);
}

function listed(words: readonly string[]): string {
  return words.length < 2 ? words.join('') : `${words.slice(0, -1).join(', ')} or ${words.at(-1)}`;
}

const WAITING: Readonly<Record<AwakeRuleStatus, string>> = {
  active: 'Open now',
  waiting_application: 'Waiting for it to open',
  waiting_process: 'Waiting for it to open',
  waiting_agent: 'Open, waiting for an agent to work',
  waiting_power: 'Open, starts when plugged in',
  invalid_application: 'This app is gone. Remove it, or add it again.',
  disabled: '',
};

/**
 * The line under a rule: what it does now, then only what differs from the
 * usual (plugged in, display may sleep), so a list of apps stays quiet.
 */
export function awakeRuleLine(rule: AwakeRule, status: AwakeRuleStatus | undefined, holding: boolean): string {
  const agents = (rule.agent_ids ?? []).map(awakeAgentLabel);
  const now = !rule.enabled || !status ? '' : holding ? 'Keeping this Mac awake' : WAITING[status];
  return [
    now,
    agents.length > 0 ? `only while ${listed(agents)} works` : '',
    rule.power_condition === 'always' ? 'on battery too' : '',
    rule.behavior === 'keep_display_awake' ? 'display stays on' : '',
  ].filter(Boolean).join(' · ').replace(/^./, (first) => first.toUpperCase());
}

/** "Claude", "Claude or Codex", "Claude, Codex or 2 more"; empty for none. */
export function shortList(names: readonly string[]): string {
  return listed(names.length > 3 ? [...names.slice(0, 2), `${names.length - 2} more`] : names);
}

export function typedAwakeRule(rule: AwakeRule): boolean {
  return Boolean(rule.application);
}

/** What keeps the computer awake, for a compact row. */
export function awakeSessionLabel(state: AwakeState): string {
  if (state.trigger === 'manual') return 'Manual session';
  return state.active_process_name ? plainName(state.active_process_name) : 'An app needs it';
}

/**
 * Time left in a timed manual session, or `null` when nothing ends by itself.
 * `manual_expires_at` is in epoch seconds (#549).
 */
export function awakeSessionRemaining(state: AwakeState, nowMs: number = Date.now()): string | null {
  if (state.trigger !== 'manual' || state.manual_expires_at == null) return null;
  return state.manual_expires_at * 1000 <= nowMs
    ? 'ending now'
    : `${formatTimeUntil(state.manual_expires_at, nowMs)} left`;
}
