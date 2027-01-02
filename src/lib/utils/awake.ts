import type { AwakeAgentId, AwakeBehavior, AwakeRule, AwakeRuleStatus, AwakeState, PowerCondition, SelectedApplication } from '../models/types';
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

/** When an app counts, and what the screen does meanwhile: the same two questions everywhere. */
export const POWER_CHOICES: readonly { id: PowerCondition; name: string }[] = [
  { id: 'ac_power_only', name: 'Only when plugged in' },
  { id: 'always', name: 'On battery too' },
];
export const SCREEN_CHOICES: readonly { id: AwakeBehavior; name: string }[] = [
  { id: 'prevent_system_sleep', name: 'Turns off as usual' },
  { id: 'keep_display_awake', name: 'Stays on' },
];

/** Names stored by the built-in rules that read like settings, not like apps. */
const BUILT_IN_NAMES: Readonly<Record<string, string>> = {
  'Claude Code / Claude Desktop': 'Claude',
  'Docker Desktop': 'Docker',
  Opencode: 'OpenCode',
  'OMP (Opencode)': 'OMP',
  'Warp + Codex/OMP (compound)': 'Warp with an agent',
  'Terminal / iTerm2 / Ghostty': 'Terminal, iTerm2 or Ghostty',
};

function plainName(name: string): string {
  return BUILT_IN_NAMES[name] ?? name;
}

/** What a rule is called on screen. */
export function awakeRuleName(rule: AwakeRule): string {
  return plainName(rule.application?.display_name?.trim() || rule.app_name);
}

/** Whose mark stands beside a rule. */
export function awakeRuleLogo(rule: AwakeRule): string {
  return awakeRuleName(rule).replace(/ with an agent$/, '');
}

/** The app of a rule as it reads in a sentence. */
function appWord(rule: AwakeRule): string {
  return rule.app_name === 'Terminal / iTerm2 / Ghostty' ? 'a terminal' : awakeRuleName(rule);
}

/** What has to be open for a rule, as it reads in a sentence. */
export function awakeRuleWord(rule: AwakeRule): string {
  return (rule.agent_ids ?? []).length > 0 ? `${appWord(rule)} with an agent` : appWord(rule);
}

/** Rules in the order of their names, which stays when one is switched. */
export function byRuleName(rules: readonly AwakeRule[]): AwakeRule[] {
  return [...rules].sort((one, other) => awakeRuleName(one).localeCompare(awakeRuleName(other), 'en'));
}

/** When a rule counts; the backend reads a missing value as `always`. */
export function rulePower(rule: AwakeRule): PowerCondition {
  return rule.power_condition ?? 'always';
}

/** When the chosen apps count: the same for all, `mixed`, or `null` while none is chosen. */
export function chosenPower(rules: readonly AwakeRule[]): PowerCondition | 'mixed' | null {
  const conditions = new Set(rules.filter((rule) => rule.enabled).map(rulePower));
  return conditions.size > 1 ? 'mixed' : ([...conditions][0] ?? null);
}

/** The same as the end of their sentence; where they differ it names the ones that use the battery. */
export function chosenPowerWords(rules: readonly AwakeRule[]): string {
  const power = chosenPower(rules);
  if (power !== 'mixed') return power === 'always' ? 'on battery too' : 'only when plugged in';
  const some = byRuleName(rules.filter((rule) => rule.enabled && rulePower(rule) === 'always')).map(appWord);
  return `on battery only ${some.length > 2 ? 'some' : listed(some, 'and')}`;
}

/** An app that can be picked: one with a rule, or one that is open and has none yet. */
export type AwakeAppChoice = { id: string; name: string; logo: string; rule: AwakeRule | null; app: SelectedApplication | null };

/**
 * The apps to choose from: open now, chosen, added before, or switched off
 * just now (`kept`). An open app that a rule stands for already is that rule,
 * so nothing is offered twice. An added app keeps its id, and with it its
 * place and the focus, when picking it makes a rule of it.
 */
export function awakeAppChoices(rules: readonly AwakeRule[], open: readonly SelectedApplication[], kept: readonly string[]): AwakeAppChoice[] {
  const choices = new Map<string, AwakeAppChoice>();
  const offer = (rule: AwakeRule) => {
    const id = rule.application?.path ?? rule.id;
    choices.set(id, { id, name: awakeRuleName(rule), logo: awakeRuleLogo(rule), rule, app: null });
  };
  for (const rule of rules) {
    if (rule.enabled || rule.application || kept.includes(rule.id)) offer(rule);
  }
  for (const app of open) {
    const rule = rules.find(({ application }) => application?.path === app.path)
      ?? rules.find((candidate) => !candidate.application && awakeRuleName(candidate).toLowerCase() === plainName(app.name).toLowerCase());
    if (rule) offer(rule);
    else choices.set(app.path, { id: app.path, name: app.name, logo: app.name, rule: null, app });
  }
  return [...choices.values()].sort((one, other) => one.name.localeCompare(other.name, 'en'));
}

function listed(words: readonly string[], last = 'or'): string {
  return words.length < 2 ? words.join('') : `${words.slice(0, -1).join(', ')} ${last} ${words.at(-1)}`;
}

/** What keeps this Mac awake right now, to begin a sentence with; `null` while nothing does. */
export function awakeHolder(state: AwakeState): string | null {
  if (!state.is_active) return null;
  if (state.trigger === 'manual') return 'The timer';
  return state.active_process_name ? plainName(state.active_process_name) : 'An app';
}

/** What the apps do right now: which one keeps this Mac awake, or why an open one does not. Empty while none is open. */
export function awakeAppsNote(rules: readonly AwakeRule[], state: AwakeState): string {
  const named = (status: AwakeRuleStatus) => rules
    .filter((rule) => rule.enabled && state.rule_evaluations.some((evaluation) => evaluation.rule_id === rule.id && evaluation.status === status))
    .map(awakeRuleName);
  const holder = state.trigger === 'rule' ? awakeHolder(state) : null;
  const waiting = state.is_active ? [] : named('waiting_power');
  const gone = named('invalid_application');
  return [
    holder ? `${holder} keeps this Mac awake now.` : '',
    waiting.length > 0 ? `${listed(waiting, 'and')} ${waiting.length > 1 ? 'are' : 'is'} open, but this Mac is not plugged in.` : '',
    gone.length > 0 ? `${listed(gone, 'and')} ${gone.length > 1 ? 'are' : 'is'} not on this Mac any more.` : '',
  ].filter(Boolean).join(' ');
}

const WAITING: Readonly<Record<AwakeRuleStatus, string>> = {
  active: 'Open now',
  waiting_application: 'Waiting for it to open',
  waiting_process: 'Waiting for it to open',
  waiting_agent: 'Open, waiting for an agent to work',
  waiting_power: 'Open, but not plugged in',
  invalid_application: 'This app is gone. Remove it, or add it again.',
  disabled: '',
};

/**
 * The line under a rule: what it does now, then only what differs from the
 * usual (plugged in, screen may turn off), so a list of apps stays quiet.
 */
export function awakeRuleLine(rule: AwakeRule, status: AwakeRuleStatus | undefined, holding: boolean): string {
  const agents = (rule.agent_ids ?? []).map(awakeAgentLabel);
  const now = !rule.enabled || !status ? '' : holding ? 'Keeping this Mac awake' : WAITING[status];
  return [
    now,
    agents.length > 0 ? `only while ${agents.length < AWAKE_AGENT_OPTIONS.length ? `${listed(agents)} works` : 'an agent works in it'}` : '',
    rule.power_condition === 'always' ? 'on battery too' : '',
    rule.behavior === 'keep_display_awake' ? 'screen stays on' : '',
  ].filter(Boolean).join(' · ').replace(/^./, (first) => first.toUpperCase());
}

/** "Claude", "Claude or Codex", "Claude, Codex or 2 more"; empty for none. */
export function shortList(names: readonly string[]): string {
  return listed(names.length > 3 ? [...names.slice(0, 2), `${names.length - 2} more`] : names);
}

export function typedAwakeRule(rule: AwakeRule): boolean {
  return Boolean(rule.application);
}

/** What keeps this Mac awake, for a compact row; `null` while it sleeps as usual. */
export function awakeSessionLabel(state: AwakeState): string | null {
  if (!state.is_active) return state.lid_ready ? 'You can close the lid' : null;
  if (state.trigger === 'manual') return state.manual_expires_at == null ? 'Until you stop it' : 'Timer';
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
