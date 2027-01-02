/** Keep Awake in the preview: a Mac on battery with a few apps open. */
import type {
  AwakeBehavior,
  AwakeRule,
  AwakeRuleStatus,
  AwakeState,
  SelectedApplication,
} from '../../models/types';
import { machineMock } from './machine';
import { settingsMock } from './settings';

let manual: { behavior: AwakeBehavior; expiresAt: number | null } | null = null;

function application(name: string, program = name): SelectedApplication {
  return { name, executable_pattern: program, path: `/Applications/${name}.app` };
}

const open = [
  application('Claude'),
  application('Docker', 'com.docker.backend'),
  application('Figma'),
  application('Google Chrome'),
  application('Slack'),
  application('Terminal'),
];

function isOpen(rule: AwakeRule): boolean {
  const programs = rule.executable_pattern.toLowerCase().split('|');
  return open.some((app) => (rule.application ? app.path === rule.application.path : programs.includes(app.executable_pattern.toLowerCase())));
}

function statusOf(rule: AwakeRule): AwakeRuleStatus {
  if (!rule.enabled) return 'disabled';
  if (!isOpen(rule)) return rule.application ? 'waiting_application' : 'waiting_process';
  return rule.power_condition === 'ac_power_only' ? 'waiting_power' : 'active';
}

export const keepAwakeMock = {
  async pickKeepAwakeApplication(): Promise<SelectedApplication | null> {
    return application('Blender');
  },

  async listOpenApplications(): Promise<SelectedApplication[]> {
    return open;
  },

  async getAwakeState(): Promise<AwakeState> {
    const rules = (await settingsMock.getSettings()).awake_rules;
    const holding = rules.find((rule) => statusOf(rule) === 'active');
    return {
      is_active: manual !== null || holding !== undefined,
      behavior: manual?.behavior ?? holding?.behavior ?? null,
      trigger: manual ? 'manual' : holding ? 'rule' : null,
      active_process_name: holding?.app_name ?? null,
      active_rule_id: holding?.id ?? null,
      manual_expires_at: manual?.expiresAt ?? null,
      active_rules_count: rules.filter((rule) => rule.enabled).length,
      power_source: 'battery',
      last_error: null,
      lid_ready: (await machineMock.getLidWork()).ready,
      rule_evaluations: rules.map((rule) => ({
        rule_id: rule.id,
        status: statusOf(rule),
        is_process_running: isOpen(rule),
        is_power_eligible: rule.power_condition === 'always',
      })),
    };
  },

  async setManualAwake(durationSecs: number | null, behavior: AwakeBehavior): Promise<void> {
    manual = { behavior, expiresAt: durationSecs === null ? null : Math.floor(Date.now() / 1000) + durationSecs };
  },

  async disableManualAwake(): Promise<void> {
    manual = null;
  },
};
