/** Keep Awake in the preview. */
import type {
  AwakeBehavior,
  AwakeState,
  SelectedApplication,
} from '../../models/types';

export const keepAwakeMock = {
  async pickKeepAwakeApplication(): Promise<SelectedApplication | null> {
    return {
      name: 'Blender',
      executable_pattern: 'Blender',
      path: '/Applications/Blender.app',
    };
  },

  async getAwakeState(): Promise<AwakeState> {
    return {
      is_active: false,
      behavior: null,
      trigger: null,
      active_process_name: null,
      active_rule_id: null,
      manual_expires_at: null,
      active_rules_count: 2,
      power_source: 'ac',
      last_error: null,
      rule_evaluations: [
        {
          rule_id: 'rule.codex',
          status: 'waiting_process',
          is_process_running: false,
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
  },

  async setManualAwake(
    _durationSecs: number | null,
    _behavior: AwakeBehavior
  ): Promise<void> {
    // No-op in browser mock
  },

  async disableManualAwake(): Promise<void> {
    // No-op in browser mock
  },
};
