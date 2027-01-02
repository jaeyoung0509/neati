import { readFileSync } from 'node:fs';
import { afterEach, describe, expect, it } from 'vitest';
import type { AwakeRule, AwakeState } from '../lib/models/types';
import { render } from 'svelte/server';
import {
  awakeAppChoices, awakeAppsNote, awakeHolder, awakeRuleLine, awakeRuleLogo, awakeRuleName, awakeRuleWord, awakeSessionLabel, awakeSessionRemaining, batteryChoices, byRuleName, chosenPower, chosenPowerWords,
  isAsItCame, namesPrograms, shortList, toggleAwakeAgent,
} from '../lib/utils/awake';
import { awakeStore } from '../lib/stores/awake.svelte';
import { settingsStore } from '../lib/stores/settings.svelte';
import { platformCapabilitiesStore } from '../lib/stores/platformCapabilities.svelte';
import { goldenCapabilitiesByPlatform } from '../lib/models/platformCapabilities';
import OverviewView from '../routes/dashboard/OverviewView.svelte';
import AwakeView from '../routes/dashboard/AwakeView.svelte';
import QuickPanel from '../routes/quick/QuickPanel.svelte';

describe('awake models and state handling', () => {
  it('correctly models power conditions and evaluations', () => {
    const state: AwakeState = {
      is_active: true,
      behavior: 'prevent_system_sleep',
      trigger: 'rule',
      active_process_name: 'Codex',
      active_rule_id: 'rule.codex',
      manual_expires_at: null,
      active_rules_count: 2,
      power_source: 'ac',
      last_error: null,
      rule_evaluations: [
        {
          rule_id: 'rule.codex',
          status: 'active',
          is_process_running: true,
          is_power_eligible: true,
        },
        {
          rule_id: 'rule.claude',
          status: 'waiting_process',
          is_process_running: false,
          is_power_eligible: true,
        },
      ],
    };

    expect(state.is_active).toBe(true);
    expect(state.power_source).toBe('ac');
    expect(state.rule_evaluations.length).toBe(2);
    expect(state.rule_evaluations[0].status).toBe('active');
  });

  it('supports AC power only and always rules', () => {
    const acRule: AwakeRule = {
      id: 'rule.codex',
      app_name: 'Codex',
      executable_pattern: 'codex',
      application: null,
      agent_ids: [],
      behavior: 'prevent_system_sleep',
      power_condition: 'ac_power_only',
      enabled: true,
    };

    const alwaysRule: AwakeRule = {
      id: 'rule.render',
      app_name: 'Render Farm',
      executable_pattern: 'blender',
      application: null,
      agent_ids: [],
      behavior: 'keep_display_awake',
      power_condition: 'always',
      enabled: true,
    };

    expect(acRule.power_condition).toBe('ac_power_only');
    expect(alwaysRule.power_condition).toBe('always');
  });

  it('distinguishes active trigger rule from other rules', () => {
    const state: AwakeState = {
      is_active: true,
      behavior: 'prevent_system_sleep',
      trigger: 'rule',
      active_process_name: 'Codex',
      active_rule_id: 'rule.codex',
      manual_expires_at: null,
      active_rules_count: 2,
      power_source: 'ac',
      last_error: null,
      rule_evaluations: [
        {
          rule_id: 'rule.codex',
          status: 'active',
          is_process_running: true,
          is_power_eligible: true,
        },
        {
          rule_id: 'rule.claude',
          status: 'active',
          is_process_running: true,
          is_power_eligible: true,
        },
      ],
    };

    expect(state.active_rule_id).toBe('rule.codex');
    expect(state.active_rule_id === 'rule.codex').toBe(true);
    expect(state.active_rule_id === 'rule.claude').toBe(false);
  });

  it('accurately represents manual failure state without phantom expiration', () => {
    const failedState: AwakeState = {
      is_active: false,
      behavior: null,
      trigger: null,
      active_process_name: null,
      active_rule_id: null,
      manual_expires_at: null,
      active_rules_count: 2,
      power_source: 'ac',
      last_error: 'IOKit power assertion failed with return code: 5',
      rule_evaluations: [],
    };

    expect(failedState.is_active).toBe(false);
    expect(failedState.manual_expires_at).toBeNull();
    expect(failedState.last_error).toContain('IOKit power assertion failed');
  });

  it('supports keyboard-friendly chip selection and removal semantics', () => {
    const selected = toggleAwakeAgent([], 'codex');
    expect(selected).toEqual(['codex']);
    expect(toggleAwakeAgent(selected, 'opencode')).toEqual(['codex', 'opencode']);
    expect(toggleAwakeAgent(['codex', 'opencode'], 'codex')).toEqual(['opencode']);
  });

  const rule = (extra: Partial<AwakeRule>): AwakeRule => ({
    id: 'rule.warp', app_name: 'Warp', executable_pattern: 'warp|stable', application: null, agent_ids: [],
    behavior: 'prevent_system_sleep', power_condition: 'ac_power_only', enabled: true, ...extra,
  });

  it('says what an app does now, and only what differs from the usual', () => {
    expect(awakeRuleLine(rule({ enabled: false }), 'disabled', false)).toBe('');
    expect(awakeRuleLine(rule({}), undefined, false)).toBe('');
    expect(awakeRuleLine(rule({}), 'waiting_process', false)).toBe('Waiting for it to open');
    expect(awakeRuleLine(rule({}), 'active', true)).toBe('Keeping this Mac awake');
    expect(awakeRuleLine(rule({}), 'waiting_power', false)).toBe('Open, but counts only when plugged in');
    expect(
      awakeRuleLine(rule({ enabled: false, agent_ids: ['codex', 'claude', 'antigravity'], power_condition: 'always', behavior: 'keep_display_awake' }), 'disabled', false),
    ).toBe('Only while Codex, Claude Code or Antigravity runs too · on battery too · screen stays on');
    expect(awakeRuleLine(rule({ agent_ids: ['codex', 'claude', 'antigravity', 'opencode'] }), undefined, false)).toBe('Only while a coding agent runs too');
  });

  it('calls the built-in rules by plain names and never shows a pattern', () => {
    const warpWithAgent = rule({ app_name: 'Warp + Codex/OMP (compound)' });
    expect([awakeRuleName(warpWithAgent), awakeRuleWord(warpWithAgent), awakeRuleLogo(warpWithAgent)]).toEqual(['Warp with a coding agent', 'Warp with a coding agent', 'Warp']);
    expect(awakeRuleName(rule({ app_name: 'Nightly build' }))).toBe('Nightly build');
    expect(shortList([])).toBe('');
    expect(shortList(['Warp', 'Codex'])).toBe('Warp or Codex');
    expect(shortList(['Warp', 'Codex', 'Claude'])).toBe('Warp, Codex or Claude');
    expect(shortList(['Warp', 'Codex', 'Claude', 'Cursor'])).toBe('Warp, Codex or 2 more');
    // In the sentence "Stay awake while … is open".
    expect(awakeRuleWord(rule({ id: 'rule.terminal', app_name: 'Terminal / iTerm2 / Ghostty', executable_pattern: 'Terminal|iTerm2|ghostty' }))).toBe('a terminal');
    expect(awakeRuleWord(rule({ agent_ids: ['codex'] }))).toBe('Warp with a coding agent');
  });

  const opened = (name: string) => ({ name, executable_pattern: name, path: `/Applications/${name}.app` });
  const picked = (name: string, extra: Partial<AwakeRule> = {}) =>
    rule({ id: `rule.${name}`, app_name: name, application: { display_name: name, executable_name: name, path: `/Applications/${name}.app` }, ...extra });

  it('offers what is open, chosen or added once each, and a built-in rule for its app', () => {
    const rules = [
      rule({ id: 'rule.claude', app_name: 'Claude Code / Claude Desktop', enabled: false }),
      rule({ id: 'rule.docker', app_name: 'Docker Desktop', enabled: false }),
      rule({ id: 'rule.opencode', app_name: 'Opencode', enabled: false }),
      rule({ id: 'rule.codex', app_name: 'Codex' }),
      picked('Figma', { enabled: false }),
    ];
    const choices = awakeAppChoices(rules, [opened('Docker'), opened('Claude'), opened('zoom.us'), opened('Figma')], []);
    expect(choices.map(({ name, rules: standing }) => [name, standing.map(({ id }) => id).join()])).toEqual([
      ['Claude', 'rule.claude'], ['Codex', 'rule.codex'], ['Docker', 'rule.docker'], ['Figma', 'rule.Figma'], ['zoom.us', ''],
    ]);
    expect(choices.at(-1)!.app).toEqual(opened('zoom.us'));
    expect(awakeAppChoices(rules, [], ['rule.opencode']).map(({ name }) => name)).toEqual(['Codex', 'Figma', 'OpenCode']);
  });

  it('offers an app once when two rules stand for it, one of them only by its name', () => {
    const byName = rule({ id: 'rule.claude', app_name: 'Claude Code / Claude Desktop' });
    for (const open of [[], [opened('Claude')]]) {
      const choices = awakeAppChoices([byName, picked('Claude', { id: 'rule.1' }), picked('Claude', { id: 'rule.2' })], open, []);
      expect(choices.map(({ id, rules: standing }) => [id, standing.length])).toEqual([['/Applications/Claude.app', 3]]);
    }
  });

  it('offers the terminal that is open, until the entry for any terminal is chosen', () => {
    const any = rule({ id: 'rule.terminal', app_name: 'Terminal / iTerm2 / Ghostty', executable_pattern: 'Terminal|iTerm2|ghostty' });
    const names = (rules: AwakeRule[], kept: string[] = []) => awakeAppChoices(rules, [opened('Terminal'), opened('iTerm'), opened('Zed')], kept).map(({ name }) => name);
    expect(names([{ ...any, enabled: false }])).toEqual(['iTerm', 'Terminal', 'Zed']);
    expect(names([any])).toEqual(['Terminal, iTerm2 or Ghostty', 'Zed']);
    // Switched off just now, it is still there to take back.
    expect(names([{ ...any, enabled: false }], ['rule.terminal'])).toEqual(['Terminal, iTerm2 or Ghostty', 'Zed']);
    // Changed to look for something else, it does not stand for the terminal that is open.
    const changed = { ...any, executable_pattern: 'ghostty' };
    expect(names([changed])).toEqual(['iTerm', 'Terminal', 'Terminal, iTerm2 or Ghostty', 'Zed']);
    expect(awakeRuleWord(changed)).toBe('Terminal, iTerm2 or Ghostty');
  });

  it('knows the rules that mean one app by how they came, and leaves what was typed', () => {
    const rust = readFileSync(new URL('../../src-tauri/src/models/awake.rs', import.meta.url), 'utf8').match(/const BUILT_IN_RULES[\s\S]*?\n\];/)![0];
    const came = [...rust.matchAll(/\(\s*"(rule\.[^"]+)",\s*"([^"]+)",\s*"([^"]+)",\s*(?:None|Some\("([^"]+)"\))/g)].map(([, id, app_name, executable_pattern, also]) =>
      rule({ id, app_name, executable_pattern, requires_process_pattern: also ?? null }));
    expect(came).toHaveLength(8);
    expect(came.filter(isAsItCame).map(awakeRuleName)).toEqual(['Codex', 'Claude', 'Warp', 'OpenCode', 'OMP']);
    expect(came.map(awakeRuleWord)).toContain('a terminal');
    expect(isAsItCame({ ...came[1], executable_pattern: 'claude|node' })).toBe(false);
    expect(isAsItCame({ ...came[1], id: 'rule.1700000000000' })).toBe(false);
    // Whole names of programs, as the backend compares them, until somebody types.
    expect(came.every(namesPrograms)).toBe(true);
    for (const typed of [{ id: 'rule.1700000000000' }, { executable_pattern: 'claude|node' }, { requires_process_pattern: 'node' }]) {
      expect(came.some((one) => namesPrograms({ ...one, ...typed }))).toBe(false);
    }
  });

  it('keeps the id of an app that becomes a rule, and the order when one is switched', () => {
    expect(awakeAppChoices([], [opened('Figma')], [])[0].id).toBe(awakeAppChoices([picked('Figma')], [opened('Figma')], [])[0].id);
    // One that came with neati is that very app once it is picked.
    const claude = rule({ id: 'rule.claude', app_name: 'Claude Code / Claude Desktop', enabled: false });
    expect(awakeAppChoices([claude], [opened('Claude')], [])[0].id).toBe(awakeAppChoices([{ ...claude, application: picked('Claude').application }], [opened('Claude')], [])[0].id);
    const rules = [rule({ id: 'b', app_name: 'Warp' }), rule({ id: 'a', app_name: 'Codex', enabled: false })];
    expect(byRuleName(rules).map(({ id }) => id)).toEqual(['a', 'b']);
    expect(byRuleName(rules.map((other) => ({ ...other, enabled: !other.enabled }))).map(({ id }) => id)).toEqual(['a', 'b']);
  });

  it('reads when the chosen apps count as one word, whatever the others say', () => {
    expect(chosenPower([rule({ enabled: false })])).toBeNull();
    expect(chosenPower([rule({}), rule({ enabled: false, power_condition: 'always' })])).toBe('ac_power_only');
    expect(chosenPower([rule({}), rule({ power_condition: 'always' })])).toBe('mixed');
    // A rule saved before there was a choice counts on battery too.
    expect(chosenPower([rule({ power_condition: undefined })])).toBe('always');
  });

  it('names the apps that use the battery when the others do not', () => {
    const onBattery = (name: string, enabled = true) => picked(name, { power_condition: 'always', enabled, agent_ids: ['codex'] });
    const claude = picked('Claude');
    expect(chosenPowerWords([claude, picked('Figma')])).toBe('only when plugged in');
    expect(chosenPowerWords([onBattery('Slack'), onBattery('Figma')])).toBe('on battery too');
    expect(chosenPowerWords([claude, onBattery('Slack'), onBattery('Zed', false)])).toBe('on battery only for Slack');
    expect(chosenPowerWords([onBattery('Slack'), claude, onBattery('Figma')])).toBe('on battery only for Figma and Slack');
    expect(chosenPowerWords([onBattery('Slack'), claude, onBattery('Figma'), onBattery('Zed')])).toBe('on battery only for some');
  });

  it('asks once for an app that two entries stand for', () => {
    const slack = (id: string, power_condition: AwakeRule['power_condition']) => picked('Slack', { id, power_condition });
    const both = [slack('rule.1', 'always'), slack('rule.2', 'always')];
    expect(chosenPowerWords([...both, picked('Figma')])).toBe('on battery only for Slack');
    const asked = (rules: AwakeRule[]) => batteryChoices(rules).map(({ name, rules, on }) => [name, rules.map(({ id }) => id), on]);
    expect(asked([...both, picked('Figma')])).toEqual([['Slack', ['rule.1', 'rule.2'], true], ['Figma', ['rule.Figma'], false]]);
    // It is on only when all of it is, so the next press makes it so.
    expect(asked([slack('rule.1', 'always'), slack('rule.2', 'ac_power_only')])).toEqual([['Slack', ['rule.1', 'rule.2'], false]]);
  });

  it('says which app keeps this Mac awake, or why an open one does not', () => {
    const rules = [picked('Claude'), picked('Figma'), picked('Old'), picked('Slack', { enabled: false })];
    const note = (statuses: Record<string, AwakeState['rule_evaluations'][number]['status']>, extra: Partial<AwakeState> = {}) => awakeAppsNote(rules, {
      ...awakeStore.state,
      power_source: 'battery',
      rule_evaluations: Object.entries(statuses).map(([name, status]) => ({ rule_id: `rule.${name}`, status, is_process_running: true, is_power_eligible: false })),
      ...extra,
    });
    expect(note({ Claude: 'waiting_application', Slack: 'waiting_power' })).toBe('');
    expect(note({ Claude: 'waiting_power' })).toBe('Claude is open, but this Mac is not plugged in.');
    expect(note({ Claude: 'waiting_power', Figma: 'waiting_power', Old: 'invalid_application' })).toBe(
      'Claude and Figma are open, but this Mac is not plugged in. Old is not on this Mac any more.',
    );
    // Nothing is claimed that nobody could read.
    expect(note({ Claude: 'waiting_power' }, { power_source: 'unknown' })).toBe('Claude is open, but neati cannot tell whether this Mac is plugged in.');
    expect(note({ Claude: 'waiting_agent' })).toBe('Claude is open, but no coding agent runs.');
    const byRule = { is_active: true, trigger: 'rule', active_process_name: 'Claude Code / Claude Desktop' } as const;
    expect(note({ Claude: 'active', Figma: 'waiting_power' }, byRule)).toBe('Claude keeps this Mac awake now.');
    // The timer says so itself.
    expect(note({ Claude: 'active', Figma: 'waiting_power' }, { ...byRule, trigger: 'manual' })).toBe('');
    expect(awakeHolder({ ...awakeStore.state, ...byRule, trigger: 'manual' })).toBe('The timer');
    expect(awakeHolder({ ...awakeStore.state, ...byRule, active_process_name: null })).toBe('An app');
    // The setting under Usage that holds for a verified session has no rule here.
    expect(note({}, { ...byRule, active_process_name: 'AI Control Center' })).toBe('A coding agent keeps this Mac awake now.');
    expect(awakeHolder({ ...awakeStore.state, is_active: false })).toBeNull();
  });
});

describe('one reading of the Keep Awake session (#549)', () => {
  const idle: AwakeState = awakeStore.state;
  const session = (extra: Partial<AwakeState>): AwakeState => ({
    ...idle, is_active: true, behavior: 'prevent_system_sleep', trigger: 'manual', manual_expires_at: null, ...extra,
  });
  const text = (html: string) => html.replace(/<!--.*?-->/g, '').replace(/<[^>]+>/g, ' ').replace(/\s+/g, ' ');

  afterEach(() => {
    awakeStore.state = idle;
    awakeStore.loadPhase = 'idle';
    platformCapabilitiesStore.reset();
  });

  it('reads the end of a session in epoch seconds', () => {
    const nowMs = 1_800_000_000_000;
    const endsIn = (seconds: number) => awakeSessionRemaining(session({ manual_expires_at: nowMs / 1000 + seconds }), nowMs);
    expect(endsIn(5400)).toBe('1h 30m left');
    // A started minute counts as a whole one, like in the big number.
    expect(endsIn(5399)).toBe('1h 30m left');
    expect(endsIn(3541)).toBe('1h left');
    expect(endsIn(60)).toBe('1m left');
    expect(endsIn(45)).toBe('45s left');
    expect(endsIn(0)).toBe('ending now');
    expect(awakeSessionRemaining(session({}), nowMs)).toBeNull();
  });

  it('names the timer even while a rule also matches', () => {
    expect(awakeSessionLabel(session({ active_process_name: 'Codex' }))).toBe('Until you stop it');
    expect(awakeSessionLabel(session({ active_process_name: 'Codex', manual_expires_at: 1_800_000_000 }))).toBe('Timer');
    expect(awakeSessionLabel(session({ trigger: 'rule', active_process_name: 'Codex' }))).toBe('Codex');
    expect(awakeSessionLabel(session({ trigger: 'rule' }))).toBe('An app needs it');
    expect(awakeSessionLabel(idle)).toBeNull();
  });

  it('says on Home and in the Quick Panel that the lid can be closed (#640)', () => {
    platformCapabilitiesStore.capabilities = goldenCapabilitiesByPlatform.macos;
    awakeStore.loadPhase = 'ready';
    const said = (View: unknown) => text(render(View as typeof OverviewView).body);
    for (const View of [OverviewView, QuickPanel]) expect(said(View)).not.toContain('You can close the lid');
    expect(said(OverviewView)).toContain('It may sleep now');
    expect(said(OverviewView)).not.toContain('can keep it awake');
    // An app that is open can still wait for power, so nobody is said to need nothing.
    awakeStore.state = { ...idle, active_rules_count: 1 };
    expect(said(OverviewView)).toContain('It may sleep now · 1 app can keep it awake');

    awakeStore.state = { ...idle, lid_ready: true };
    for (const View of [OverviewView, QuickPanel]) expect(said(View)).toContain('You can close the lid');
    expect(said(OverviewView)).not.toContain('It may sleep now');
    // A timer is what the button beside it stops, so it is named first.
    awakeStore.state = session({ lid_ready: true });
    for (const View of [OverviewView, QuickPanel]) expect(said(View)).toContain('Until you stop it');
  });

  it('shows the same time left on Home, in the Quick Panel and on its own page', () => {
    platformCapabilitiesStore.capabilities = goldenCapabilitiesByPlatform.macos;
    awakeStore.loadPhase = 'ready';
    // Half a minute of slack, so a slow render cannot cross a minute.
    awakeStore.state = session({ manual_expires_at: Math.floor(Date.now() / 1000) + 3570 });
    for (const View of [OverviewView, QuickPanel, AwakeView]) {
      const body = text(render(View as typeof OverviewView).body);
      expect(body).toMatch(/1h left|Awake for 1h/);
      expect(body).not.toContain('expired');
    }
    awakeStore.state = session({});
    expect(text(render(OverviewView).body)).not.toMatch(/\d+[hms] left/);
  });

  it('starts the remembered timer from Home and the Quick Panel, and stops only a timer', () => {
    const before = settingsStore.settings;
    platformCapabilitiesStore.capabilities = goldenCapabilitiesByPlatform.macos;
    awakeStore.loadPhase = 'ready';
    settingsStore.settings = { ...before, awake_timer: { minutes: 120, behavior: 'keep_display_awake' } };
    for (const View of [OverviewView, QuickPanel]) {
      awakeStore.state = idle;
      expect(render(View as typeof OverviewView).body).toContain('aria-label="Keep this Mac and its screen on for 2 hours"');
      // An app keeps it awake: there is no timer to stop, and one can still be started.
      awakeStore.state = session({ trigger: 'rule', active_process_name: 'Codex' });
      const byApp = render(View as typeof OverviewView).body;
      expect(byApp).toContain('aria-label="Keep this Mac and its screen on for 2 hours"');
      expect(text(byApp)).not.toMatch(/ Stop /);
      awakeStore.state = session({});
      expect(text(render(View as typeof OverviewView).body)).toMatch(/ Stop /);
    }
    settingsStore.settings = before;
  });
});
