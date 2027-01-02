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
  'Warp + Codex/OMP (compound)': 'Warp with a coding agent',
  'Terminal / iTerm2 / Ghostty': 'Terminal, iTerm2 or Ghostty',
  // Not a rule: the setting that keeps this Mac awake for a verified session.
  'AI Control Center': 'A coding agent',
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
  return awakeRuleName(rule).replace(/ with a coding agent$/, '');
}

/** What the built-in rules look for, and what has to run as well; the same as in `models/awake.rs`. */
const BUILT_IN_PROGRAMS: Readonly<Record<string, readonly [programs: string, also?: string]>> = {
  'rule.codex': ['codex'],
  'rule.claude': ['claude'],
  'rule.warp': ['warp'],
  'rule.opencode': ['opencode'],
  'rule.omp': ['omp'],
  'rule.warp-codex': ['warp', 'codex|opencode|omp|claude'],
  'rule.docker': ['com.docker.backend'],
  'rule.terminal': ['Terminal|iTerm2|ghostty'],
};

/** It still looks for what it came with, which are whole names of programs. What somebody typed can be a part of a name or a command. */
export function namesPrograms(rule: Pick<AwakeRule, 'id' | 'executable_pattern' | 'requires_process_pattern'>): boolean {
  const came = BUILT_IN_PROGRAMS[rule.id];
  return came !== undefined && rule.executable_pattern === came[0] && (rule.requires_process_pattern || undefined) === came[1];
}

/** The one built-in rule that stands for several apps, until somebody changes what it looks for. */
function isAnyTerminal(rule: AwakeRule): boolean {
  return rule.app_name === 'Terminal / iTerm2 / Ghostty' && namesPrograms(rule);
}
const TERMINALS = ['terminal', 'iterm', 'iterm2', 'ghostty'];

/** The app of a rule as it reads in a sentence. */
function appWord(rule: AwakeRule): string {
  return isAnyTerminal(rule) ? 'a terminal' : awakeRuleName(rule);
}

/** What has to be open for a rule, as it reads in a sentence. */
export function awakeRuleWord(rule: AwakeRule): string {
  return (rule.agent_ids ?? []).length > 0 ? `${appWord(rule)} with a coding agent` : appWord(rule);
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
  const some = [...new Set(byRuleName(rules.filter((rule) => rule.enabled && rulePower(rule) === 'always')).map(appWord))];
  return `on battery only for ${some.length > 2 ? 'some' : listed(some, 'and')}`;
}

/** The chosen apps, to pick the ones that use the battery; an app that two entries stand for is one. */
export function batteryChoices(chosen: readonly AwakeRule[]): { id: string; name: string; logo: string; rules: AwakeRule[]; on: boolean }[] {
  return [...new Set(chosen.map(awakeRuleName))].map((name) => {
    const rules = chosen.filter((rule) => awakeRuleName(rule) === name);
    return { id: name, name, logo: awakeRuleLogo(rules[0]), rules, on: rules.every((rule) => rulePower(rule) === 'always') };
  });
}

/**
 * A rule that came with neati for one app and still looks for the program it
 * came with. That program can be a tool of the same name as well, so picking
 * the app itself says better what is meant. What somebody typed stays.
 */
export function isAsItCame(rule: AwakeRule): boolean {
  return !rule.application && !rule.requires_process_pattern && rule.id === `rule.${rule.executable_pattern}`;
}

/** The rules that stand for an app: its own, and those that only have its name. */
export function rulesOfApp(rules: readonly AwakeRule[], path: string, name: string): AwakeRule[] {
  const wanted = plainName(name).toLowerCase();
  return rules.filter((rule) => (rule.application ? rule.application.path === path : awakeRuleName(rule).toLowerCase() === wanted));
}

/** An app that can be picked, with every rule that stands for it; `app` is set while it is open. */
export type AwakeAppChoice = { id: string; name: string; logo: string; rules: AwakeRule[]; app: SelectedApplication | null };

/**
 * The apps to choose from: open now, chosen, added before, or switched off
 * just now (`kept`). Each is offered once, whatever stands for it, and keeps its
 * id, and with it its place and the focus, when picking it makes a rule of it.
 */
export function awakeAppChoices(rules: readonly AwakeRule[], open: readonly SelectedApplication[], kept: readonly string[]): AwakeAppChoice[] {
  const choices = new Map<string, AwakeAppChoice>();
  const offer = (id: string, name: string, standing: AwakeRule[], app: SelectedApplication | null) => {
    const [rule] = standing;
    choices.set(id, { id, name: rule ? awakeRuleName(rule) : name, logo: rule ? awakeRuleLogo(rule) : name, rules: standing, app });
  };
  const counts = (rule: AwakeRule) => rule.enabled || kept.includes(rule.id);
  const anyTerminal = rules.some((rule) => isAnyTerminal(rule) && counts(rule));
  for (const app of open) {
    if (anyTerminal && TERMINALS.includes(app.name.toLowerCase())) continue;
    offer(app.path, app.name, rulesOfApp(rules, app.path, app.name), app);
  }
  for (const { application } of rules) {
    if (application && !choices.has(application.path)) offer(application.path, application.display_name, rulesOfApp(rules, application.path, application.display_name), null);
  }
  for (const rule of rules) {
    if (counts(rule) && ![...choices.values()].some((choice) => choice.rules.includes(rule))) offer(rule.id, rule.app_name, [rule], null);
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
  const said = (status: AwakeRuleStatus, what: string) => {
    const names = rules
      .filter((rule) => rule.enabled && state.rule_evaluations.some((evaluation) => evaluation.rule_id === rule.id && evaluation.status === status))
      .map(awakeRuleName);
    return names.length > 0 ? `${listed(names, 'and')} ${names.length > 1 ? 'are' : 'is'} ${what}.` : '';
  };
  const holder = state.trigger === 'rule' ? awakeHolder(state) : null;
  const plugged = state.power_source === 'unknown' ? 'neati cannot tell whether this Mac is plugged in' : 'this Mac is not plugged in';
  return [
    holder ? `${holder} keeps this Mac awake now.` : '',
    state.is_active ? '' : said('waiting_power', `open, but ${plugged}`),
    state.is_active ? '' : said('waiting_agent', 'open, but no coding agent runs'),
    said('invalid_application', 'not on this Mac any more'),
  ].filter(Boolean).join(' ');
}

const WAITING: Readonly<Record<AwakeRuleStatus, string>> = {
  active: 'Open now',
  waiting_application: 'Waiting for it to open',
  waiting_process: 'Waiting for it to open',
  waiting_agent: 'Open, waiting for a coding agent',
  waiting_power: 'Open, but counts only when plugged in',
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
    agents.length > 0 ? `only while ${agents.length < AWAKE_AGENT_OPTIONS.length ? listed(agents) : 'a coding agent'} runs too` : '',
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
  const now = Math.floor(nowMs / 1000);
  const left = state.manual_expires_at - now;
  // A started minute counts as a whole one, like in the big number of its page.
  return left <= 0 ? 'ending now' : `${formatTimeUntil(now + (left < 60 ? left : Math.ceil(left / 60) * 60), nowMs)} left`;
}
