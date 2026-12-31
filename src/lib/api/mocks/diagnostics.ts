/** The preview's diagnostics. */
import type {
  DiagnosticsSnapshot,
  EnvironmentReport,
} from '../../models/types';

export const diagnosticsMock = {
  async getDiagnostics(): Promise<DiagnosticsSnapshot> {
    return {
      app_version: typeof __APP_VERSION__ !== 'undefined' ? __APP_VERSION__ : '0.1.4',
      os_version: 'Browser Preview',
      os_build: null,
      arch: 'aarch64',
      native_arch: 'aarch64',
      emulated: false,
      webview_version: 'preview',
      elevated: false,
      locale: 'en-US',
      log_failure: null,
      log_path: '~/Library/Logs/Neati/neati.log',
      enabled_features: [
        'dashboard_tabs: Overview, Storage, Performance, Projects, Docker, LocalModel, DevelopmentServers, Awake',
        'quick_panel_sections: Cleanup, Cpu, Memory, Battery, Storage, AgentActivity, Awake',
        'clean_categories: ai=true, dev=true, docker=false, models=false',
        'awake_rules: total=2, active=0',
      ],
      recent_errors: [],
      settings_corrupt_recovered: false,
    };
  },

  /**
   * Preview data for the environment self-check.
   *
   * The preview runs on the browser's platform, not on a machine with a
   * Windows drive layout, so this reports what the preview session actually
   * is instead of inventing a native fingerprint. The shape matches the
   * backend response; the values are preview-only.
   */
  async runEnvironmentSelfCheck(): Promise<EnvironmentReport> {
    return {
      platform: 'macos',
      fingerprint: [
        'flavor: posix',
        'profile_shape: posix_home',
        'known_folder_redirected: false',
        'temp_inside_profile: false',
        'volume_identity: false',
        'missing_tools: none',
      ],
      checks: [
        { name: 'normalize_is_idempotent', outcome: 'pass', detail: '14 fixtures' },
        { name: 'home_resolves', outcome: 'pass', detail: 'absolute, not a root' },
        { name: 'signature_catalog_platforms', outcome: 'pass', detail: '0 findings' },
      ],
      failures: 0,
    };
  },

  async openLogsFolder(): Promise<void> {
    // No-op in browser mock
  },
};
