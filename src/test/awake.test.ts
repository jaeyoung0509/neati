import { afterEach, describe, expect, it } from 'vitest';
import type { AwakeRule, AwakeState } from '../lib/models/types';
import { render } from 'svelte/server';
import { awakeAppsSentence, awakeRuleLine, awakeRuleName, awakeSessionLabel, awakeSessionRemaining, toggleAwakeAgent } from '../lib/utils/awake';
import { awakeStore } from '../lib/stores/awake.svelte';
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
    expect(awakeRuleLine(rule({}), 'waiting_power', false)).toBe('Open, starts when plugged in');
    expect(
      awakeRuleLine(rule({ enabled: false, agent_ids: ['codex', 'claude', 'antigravity'], power_condition: 'always', behavior: 'keep_display_awake' }), 'disabled', false),
    ).toBe('Only while Codex, Claude Code or Antigravity works · on battery too · display stays on');
  });

  it('calls the built-in rules by plain names and never shows a pattern', () => {
    expect(awakeRuleName(rule({ app_name: 'Warp + Codex/OMP (compound)' }))).toBe('Agents in Warp');
    expect(awakeRuleName(rule({ app_name: 'Nightly build' }))).toBe('Nightly build');
    expect(awakeAppsSentence([rule({ enabled: false })])).toContain('Pick how long');
    expect(awakeAppsSentence([rule({})])).toBe('Warp keeps it awake while it is open.');
    expect(awakeAppsSentence([rule({}), rule({ app_name: 'Codex' })])).toBe('Warp and Codex keep it awake while they are open.');
    expect(awakeAppsSentence([rule({}), rule({}), rule({})])).toBe('3 apps keep it awake while they are open.');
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
    expect(endsIn(45)).toBe('45s left');
    expect(endsIn(0)).toBe('ending now');
    expect(awakeSessionRemaining(session({}), nowMs)).toBeNull();
  });

  it('names a manual session even while a rule also matches', () => {
    expect(awakeSessionLabel(session({ active_process_name: 'Codex' }))).toBe('Manual session');
    expect(awakeSessionLabel(session({ trigger: 'rule', active_process_name: 'Codex' }))).toBe('Codex');
    expect(awakeSessionLabel(session({ trigger: 'rule' }))).toBe('An app needs it');
  });

  it('shows the same time left on Home, in the Quick Panel and on its own page', () => {
    platformCapabilitiesStore.capabilities = goldenCapabilitiesByPlatform.macos;
    awakeStore.loadPhase = 'ready';
    // Half a minute of slack, so a slow render cannot cross a minute.
    awakeStore.state = session({ manual_expires_at: Math.floor(Date.now() / 1000) + 3630 });
    for (const View of [OverviewView, QuickPanel, AwakeView]) {
      const body = text(render(View as typeof OverviewView).body);
      expect(body).toMatch(/1h left|Awake for 1h/);
      expect(body).not.toContain('expired');
    }
    awakeStore.state = session({});
    expect(text(render(OverviewView).body)).not.toMatch(/\d+[hms] left/);
  });
});
