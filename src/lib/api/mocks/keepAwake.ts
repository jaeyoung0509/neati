/** Keep Awake in the preview. */
import type {
  AwakeBehavior,
  AwakeState,
  SelectedApplication,
} from '../../models/types';
import { settingsMock } from './settings';

let manual: { behavior: AwakeBehavior; expiresAt: number | null } | null = null;

export const keepAwakeMock = {
  async pickKeepAwakeApplication(): Promise<SelectedApplication | null> {
    return {
      name: 'Blender',
      executable_pattern: 'Blender',
      path: '/Applications/Blender.app',
    };
  },

  async getAwakeState(): Promise<AwakeState> {
    const rules = (await settingsMock.getSettings()).awake_rules;
    return {
      is_active: manual !== null,
      behavior: manual?.behavior ?? null,
      trigger: manual ? 'manual' : null,
      active_process_name: null,
      active_rule_id: null,
      manual_expires_at: manual?.expiresAt ?? null,
      active_rules_count: rules.filter((rule) => rule.enabled).length,
      power_source: 'ac',
      last_error: null,
      rule_evaluations: rules.map((rule) => ({
        rule_id: rule.id,
        status: !rule.enabled ? 'disabled' : rule.application ? 'waiting_application' : 'waiting_process',
        is_process_running: false,
        is_power_eligible: true,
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
