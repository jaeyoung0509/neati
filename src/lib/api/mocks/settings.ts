/** Settings the preview keeps in the browser. */
import type {
  AutomaticCleanStatus,
  UpdateCheck,
  LaunchAtLogin,
  AiToolProfileSuggestion,
  NeatiSettings,
  NeatiSettings_Serialize,
} from '../../models/types';
import { mockControlPreferences } from './aiControlCenter';

export const settingsMock = {
  async getSettings(): Promise<NeatiSettings_Serialize> {
    const raw = typeof localStorage !== 'undefined' ? localStorage.getItem('neati.settings') : null;
    if (raw) {
      try {
        return JSON.parse(raw);
      } catch {
        // Fallback
      }
    }
    return {
      launch_at_login: false,
      onboarding_completed: true,
      agent_offer_closed: false,
      check_updates_on_launch: false,
      ai_tool_profiles: [],
      project_folders: [],
      clean_ai_tools: true,
      clean_developer_tools: true,
      clean_docker: true,
      include_rebuild_caches: false,
      cleanup_rules: { build_output_min_idle_days: 0, dependency_stores: { enabled: false, idle_days: 30 }, worktrees: { enabled: false, idle_days: 14 }, stale_build_units: { enabled: false, idle_days: 3 } },
    automatic_clean: { enabled: false, interval: 'weekly' },
      usage_alerts: false,
      disk_alerts: { enabled: false, below_gb: 20 },
      lid_work: { enabled: false, min_battery_percent: 30, max_chip_celsius: 85, needs_internet: true, apps: [] },
      awake_timer: { minutes: 60, behavior: 'prevent_system_sleep' },
      intensive_cleanup: true,
      theme: 'light',
      excluded_signatures: [],
      quick_panel_sections: ['cleanup', 'cpu', 'memory', 'battery', 'storage', 'agent_activity', 'awake'],
      quick_panel_ai_providers: ['codex', 'claude', 'opencode', 'openrouter', 'antigravity'],
      ai_accounts_quota_providers: ['codex', 'claude', 'opencode', 'openrouter', 'antigravity'],
      dashboard_tabs: [
        'overview',
        'storage',
        'performance',
        'projects',
        'docker',
        'models',
        'development_servers',
        'awake',
      ],
      dashboard_tabs_revision: 6,
      sidebar_collapsed: false,
      // The rules neati comes with, all off.
      awake_rules: ([
        ['rule.codex', 'Codex', 'codex', null],
        ['rule.claude', 'Claude Code / Claude Desktop', 'claude', null],
        ['rule.warp', 'Warp', 'warp', null],
        ['rule.opencode', 'Opencode', 'opencode', null],
        ['rule.omp', 'OMP (Opencode)', 'omp', null],
        ['rule.warp-codex', 'Warp + Codex/OMP (compound)', 'warp', 'codex|opencode|omp|claude'],
        ['rule.docker', 'Docker Desktop', 'com.docker.backend', null],
        ['rule.terminal', 'Terminal / iTerm2 / Ghostty', 'Terminal|iTerm2|ghostty', null],
      ] as const).map(([id, app_name, executable_pattern, requires_process_pattern]) => ({
        id,
        app_name,
        executable_pattern,
        requires_process_pattern,
        application: null,
        agent_ids: [],
        behavior: 'prevent_system_sleep' as const,
        power_condition: 'ac_power_only' as const,
        enabled: false,
      })),
      ai_control: mockControlPreferences,
      agent_notifications: {
        enabled: false,
        notify_on_turn_completed: true,
        notify_on_approval_or_input: true,
        notify_on_possibly_inactive: false,
        hide_project_basename: false,
        inactivity_threshold_minutes: 15,
      },
    };
  },

  async saveSettings(settings: NeatiSettings): Promise<void> {
    if (typeof localStorage !== 'undefined') {
      localStorage.setItem('neati.settings', JSON.stringify(settings));
    }
  },

  async pickAiToolProfile(): Promise<string | null> {
    return '/Users/mock/.claude-client';
  },

  async suggestAiToolProfiles(): Promise<AiToolProfileSuggestion[]> {
    return [
      { tool: 'claude', path: '/Users/preview/.claude-work' },
      { tool: 'codex', path: '/Users/preview/.codex-personal' },
    ];
  },

  async getAutomaticCleanStatus(): Promise<AutomaticCleanStatus> {
    // Mirrors the backend's shape; the preview never schedules anything.
    const saved = await this.getSettings();
    const settings = { enabled: false, interval: 'weekly' as const, ...(saved.automatic_clean ?? {}) };
    const lastRun = Math.floor(Date.now() / 1000) - 3 * 86_400;
    return {
      settings,
      last_run: settings.enabled
        ? { at: lastRun, reclaimed_bytes: 12_884_901_888, removed: 14, failed: 0, error: null }
        : null,
      next_due_at: settings.enabled ? lastRun + 7 * 86_400 : null,
      waiting: settings.enabled ? 'not_due' : 'disabled',
      available: true,
    };
  },

  async getLaunchAtLogin(): Promise<LaunchAtLogin> {
    return { status: 'unavailable', reason: 'Start at login is set in the desktop app, not the browser preview.' };
  },

  async setLaunchAtLogin(): Promise<LaunchAtLogin> {
    throw new Error('The browser preview cannot change login items.');
  },

  async checkForUpdate(): Promise<UpdateCheck> {
    // The preview never contacts the release manifest.
    return {
      status: 'unavailable',
      reason: 'The browser preview does not check for updates. Use the desktop app.',
    };
  },

  async installUpdate(): Promise<void> {
    throw new Error('The browser preview cannot install updates.');
  },
};
