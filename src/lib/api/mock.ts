import type {
  AgentActivitySnapshot,
  AiControlCenterSnapshot,
  AiControlPreferences,
  AiProviderUsage,
  AiUsageSnapshot,
  AwakeBehavior,
  AwakeState,
  BackgroundLoopHealth,
  BatteryMetrics,
  Category,
  CategoryResult,
  CleanEvent,
  OneButtonActivity,
  AgentSkillInstall,
  AgentSkillTarget,
  CommandLineStatus,
  AutomaticCleanStatus,
  AgentSessionInventory,
  AgentLeftover,
  AgentLeftoverStop,
  SessionDeleteOutcome,
  SessionDeletePreview,
  SessionKeepOutcome,
  TaskFinishChoice,
  TaskFinishOutcome,
  TaskFinishPreview,
  SessionBundlePreview,
  SessionExportOutcome,
  SessionExportPreview,
  SessionImportOutcome,
  SessionRemap,
  ActiveShare,
  AppUpdate,
  AppUpdateReport,
  StartupInventory,
  StartupItem,
  FileShareStatus,
  ShareConfirmation,
  ShareSelection,
  ShareTerms,
  OneButtonOutcome,
  OneButtonPreview,
  CleanItemResult,
  CleanResult,
  CpuMetrics,
  DashboardRoute,
  AgentIntegrationInfo,
  AgentIntegrationResult,
  AgentQuickSummary,
  IngestedAgentEvent,
  DiagnosticsSnapshot,
  EnvironmentReport,
  DiskGrowth,
  DiskVolume,
  DockerStatus,
  LocalModelInventory,
  MemoryMetrics,
  PlanPreview,
  CleanupQuitPreview,
  PlatformCapabilities,
  PlatformContext,
  UpdateCheck,
  LaunchAtLogin,
  AiToolProfileSuggestion,
  CleanupHistoryEntry,
  ProviderDescriptor,
  ProviderId,
  PublishedScan,
  RecommendationPreview,
  SafetySnapshot,
  ScanDiscovery,
  ScanEvent,
  ScanItem,
  ScanResult,
  SelectedApplication,
  NeatiSettings,
  NeatiSettings_Serialize,
} from '../models/types';
import type { nativeApi } from './native';
import * as emptyTrashMock from './mocks/emptyTrash';
import { createDevelopmentPortsMock } from './mocks/developmentPorts';
import { createOneButtonCleanMock } from './mocks/oneButtonClean';
import { createCommandLineMock } from './mocks/commandLine';
import { createAgentAftermathMock } from './mocks/agentAftermath';
import { createAgentSessionsMock } from './mocks/agentSessions';
import { createAppUpdatesMock, createStartupItemsMock } from './mocks/apps';
import { createFileShareMock } from './mocks/fileShare';
import { previewPlatform } from './mocks/previewPlatform';
import { goldenCapabilitiesByPlatform } from '../models/platformCapabilities';
import { goldenPlatformContextByPlatform } from '../models/platformContext';
import { cleanableBytes, isAutoCleanable, isCleanable, observedBytes } from '../utils/cleanup';

type NeatiApi = typeof nativeApi;

/** Every eligibility state, in the order an aggregate reports its buckets. */
const ELIGIBILITY_ORDER = [
  'auto_cleanable',
  'reviewable',
  'recent',
  'policy_gated',
  'advisory',
  'blocked',
] as const;

/**
 * The eligibility breakdown an aggregate carries, summed from the very items
 * the fixture reports, so the buckets and the rows can never disagree.
 */
function eligibilityFor(items: ScanItem[]): NonNullable<CategoryResult['eligibility']> {
  return {
    buckets: ELIGIBILITY_ORDER.map((eligibility) => {
      const matching = items.filter(
        (item) => (item.disposition?.eligibility ?? 'blocked') === eligibility
      );
      return {
        eligibility,
        observed_bytes: matching.reduce((acc, item) => acc + observedBytes(item), 0),
        cleanable_bytes: matching.reduce((acc, item) => acc + cleanableBytes(item), 0),
        items: matching.length,
      };
    }),
  };
}

const MOCK_PROVIDER_DESCRIPTORS: ProviderDescriptor[] = [
  {
    id: 'codex',
    display_name: 'Codex',
    scope: 'subscription',
    credential_kind: 'oauth',
    source_kind: 'live_quota',
    supports_quick_panel: true,
    model_vendor: 'OpenAI',
    model_identity: null,
    description: 'The limits of your ChatGPT plan.',
    default_quota_provider: true,
  },
  {
    id: 'claude',
    display_name: 'Claude Code',
    scope: 'subscription',
    credential_kind: 'cli',
    source_kind: 'live_quota',
    supports_quick_panel: true,
    model_vendor: 'Anthropic',
    model_identity: null,
    description: "The limits of your Claude plan.",
    default_quota_provider: true,
  },
  {
    id: 'opencode',
    display_name: 'OpenCode',
    scope: 'local_sessions',
    credential_kind: 'cli',
    source_kind: 'local_estimate',
    supports_quick_panel: true,
    model_vendor: null,
    model_identity: null,
    description: 'Sessions and cost on this Mac.',
    default_quota_provider: true,
  },
  {
    id: 'openrouter',
    display_name: 'OpenRouter',
    scope: 'api_key',
    credential_kind: 'oauth',
    source_kind: 'live_authoritative',
    supports_quick_panel: true,
    model_vendor: null,
    model_identity: null,
    description: 'What your key has used.',
    default_quota_provider: true,
  },
  {
    id: 'antigravity',
    display_name: 'Antigravity',
    scope: 'subscription',
    credential_kind: 'oauth',
    source_kind: 'live_quota',
    supports_quick_panel: true,
    model_vendor: 'Google',
    model_identity: null,
    description: 'Gemini, Claude and GPT limits of your plan.',
    default_quota_provider: true,
  },
  {
    id: 'cursor',
    display_name: 'Cursor',
    scope: 'subscription',
    credential_kind: 'none',
    source_kind: 'manual',
    supports_quick_panel: false,
    model_vendor: null,
    model_identity: null,
    description: 'Whether it is installed. Limits are in Cursor.',
    default_quota_provider: false,
  },
  {
    id: 'grok-build',
    display_name: 'Grok Build',
    scope: 'subscription',
    credential_kind: 'none',
    source_kind: 'manual',
    supports_quick_panel: false,
    model_vendor: 'xAI',
    model_identity: null,
    description: 'Whether it is installed. Limits are in its own app.',
    default_quota_provider: false,
  },
  {
    id: 'xai-api',
    display_name: 'xAI API',
    scope: 'organization',
    credential_kind: 'api_key',
    source_kind: 'live_authoritative',
    supports_quick_panel: false,
    model_vendor: 'xAI',
    model_identity: null,
    description: 'Whether your key works.',
    default_quota_provider: false,
  },
  {
    id: 'openai-api',
    display_name: 'OpenAI API',
    scope: 'organization',
    credential_kind: 'api_key',
    source_kind: 'live_authoritative',
    supports_quick_panel: false,
    model_vendor: 'OpenAI',
    model_identity: null,
    description: 'Whether your key works.',
    default_quota_provider: false,
  },
  {
    id: 'anthropic-api',
    display_name: 'Anthropic API',
    scope: 'organization',
    credential_kind: 'api_key',
    source_kind: 'live_authoritative',
    supports_quick_panel: false,
    model_vendor: 'Anthropic',
    model_identity: null,
    description: 'Whether your key works.',
    default_quota_provider: false,
  },
  {
    id: 'muse-code',
    display_name: 'Muse Code',
    scope: 'subscription',
    credential_kind: 'cli',
    source_kind: 'manual',
    supports_quick_panel: false,
    model_vendor: 'Meta',
    model_identity: 'Muse Spark',
    description: 'Meta’s coding agent.',
    default_quota_provider: false,
  },
  {
    id: 'meta-model-api',
    display_name: 'Meta Model API',
    scope: 'api_key',
    credential_kind: 'api_key',
    source_kind: 'local_estimate',
    supports_quick_panel: false,
    model_vendor: 'Meta',
    model_identity: 'Muse Spark 1.3',
    description: 'Your key, kept in the keychain. Not checked.',
    default_quota_provider: false,
  },
  {
    id: 'mistral-api',
    display_name: 'Mistral API',
    scope: 'organization',
    credential_kind: 'api_key',
    source_kind: 'live_authoritative',
    supports_quick_panel: false,
    model_vendor: 'Mistral',
    model_identity: null,
    description: 'Whether your key works.',
    default_quota_provider: false,
  },
  {
    id: 'fireworks-api',
    display_name: 'Fireworks API',
    scope: 'organization',
    credential_kind: 'api_key',
    source_kind: 'live_authoritative',
    supports_quick_panel: false,
    model_vendor: 'Fireworks',
    model_identity: null,
    description: 'Whether your key works.',
    default_quota_provider: false,
  },
];

const developmentPortsMock = createDevelopmentPortsMock();
const commandLineMock = createCommandLineMock();
const agentSessionsMock = createAgentSessionsMock();
const agentAftermathMock = createAgentAftermathMock(
  async () => (await (await import('./mocks/storage')).mockStorageApi.scanWorktrees()).items,
  async () => (await agentSessionsMock.inventory()).projects.flatMap((project) => project.sessions),
);
const fileShareMock = createFileShareMock();
const appUpdatesMock = createAppUpdatesMock();
const startupItemsMock = createStartupItemsMock();
// The ready caches are the mock scan's; the module itself holds no rule.
const oneButtonCleanMock = createOneButtonCleanMock(() =>
  (lastMockScan?.result.categories ?? [])
    .flatMap((category) => category.items)
    .filter((item) => isAutoCleanable(item) && cleanableBytes(item) > 0)
);

let mockControlPreferences: AiControlPreferences = {
  budgets: [],
  manual_usage: [],
  autopilot: {
    keep_awake_for_verified_sessions: false,
    keep_awake_ac_only: true,
    notify_on_battery: false,
    notify_on_memory_pressure: false,
    notify_on_session_completion: false,
    recommendation_cooldown_seconds: 900,
  },
  dismissed_findings: [],
  audit_retention_days: 30,
};

function mockControlSnapshot(): AiControlCenterSnapshot {
  const now = Math.floor(Date.now() / 1000);
  return {
    observed_at: now,
    providers: [
      {
        provider_id: 'codex-subscription', display_name: 'Codex subscription',
        source_kind: 'live_quota', source_id: 'codex-app-server', scope: 'subscription',
        observed_at: now, period: { starts_at: null, ends_at: now + 172800, resets_at: now + 172800, label: 'Weekly' },
        fresh_for_seconds: 300, quality: 'fresh', installed: true, connected: true,
        status_message: 'Live subscription window from Codex.',
        metrics: [{ label: 'Weekly usage', tokens: null, cost: null, used_basis_points: 7000 }],
        action_url: null, partial_error: null,
      },
      {
        provider_id: 'opencode-local', display_name: 'OpenCode local activity',
        source_kind: 'local_estimate', source_id: 'opencode-stats', scope: 'local_sessions',
        observed_at: now, period: { starts_at: now - 604800, ends_at: now, resets_at: null, label: 'Last 7 days' },
        fresh_for_seconds: 300, quality: 'fresh', installed: true, connected: true,
        status_message: 'Local estimate; not a provider bill.',
        metrics: [{ label: 'Local estimate', tokens: 1280000, cost: { micros: 1420000, currency: 'USD' }, used_basis_points: null }],
        action_url: null, partial_error: null,
      },
      ...['openai-api', 'openrouter', 'anthropic-api', 'claude-individual', 'cursor-individual', 'antigravity', 'gemini-enterprise', 'xai-api', 'grok-individual'].map((provider_id) => ({
        provider_id, display_name: provider_id.replaceAll('-', ' '), source_kind: 'manual' as const,
        source_id: 'manual-entry', scope: provider_id.includes('individual') || provider_id === 'antigravity' ? 'subscription' as const : 'api_key' as const,
        observed_at: now, period: { starts_at: null, ends_at: null, resets_at: null, label: 'Not reported' },
        fresh_for_seconds: 0, quality: 'unavailable' as const, installed: false, connected: false,
        status_message: 'No authoritative usage source is connected.', metrics: [], action_url: null, partial_error: null,
      })),
    ],
    budget_statuses: [],
    resources: [{ session_id: 'session-codex-preview', project_id: 'project-neati-preview', tool_name: 'Codex CLI', cpu_percent: 6.4, memory_bytes: 490733568, process_count: 1, duration_seconds: 1320, open_dev_ports: 1, power_eligible: true, confidence: 'verified', reason: 'Canonical session and project identity matched.', mutable_actions_allowed: true }],
    recommendations: [{ id: 'recommendation-port-preview', kind: 'development_port', title: 'Review open development port', message: 'A verified project session has an open development listener.', created_at: now, cooldown_until: now + 900, session_id: 'session-codex-preview', project_id: 'project-neati-preview', action_label: 'Preview', destination: 'development_servers' }],
    safety: { observed_at: now, quality: 'unavailable', findings: [], scanned_files: 0, skipped_files: 0, inspected_roots: [], unreached_roots: [], status_message: 'Run an explicit bounded inspection.' },
    git_summaries: [{ project_id: 'project-neati-preview', baseline_head: 'abc1234', current_head: 'abc1234', baseline_at: now - 1200, added: 0, modified: 2, deleted: 0, renamed: 0, untracked: 1, changed_paths: ['src/routes/dashboard/AiControlCenterView.svelte', 'src-tauri/src/ai_control_center/mod.rs'], available: true, status_message: '3 paths changed after the neati baseline.' }],
    audit: [],
    quick_summary: { observed_at: now, active_sessions: 1, budget_alerts: 0, safety_findings: 0, quality: 'fresh' },
    keep_awake_active: false,
    runtime_health: {
      status: 'healthy',
      last_completed_at: now,
      last_failed_at: null,
      last_failure_reason: null,
    },
    partial_errors: [],
  };
}

let lastMockScan: (PublishedScan & { discovery: ScanDiscovery }) | null = null;

/** The preview scan a `cancelScan` call can still stop. */
let activeMockScanId: string | null = null;
let mockScanCancelled = false;

/**
 * What a stopped preview scan reports: only the categories the walk had
 * reached, and — as natively — the durable reason it is incomplete and the
 * `cancelled` flag. The preview must never state a tree the walk never read.
 */
function cancelledMockScan(scanId: string, reached: CategoryResult[]): ScanResult {
  const total = (pick: (category: CategoryResult) => number) =>
    reached.reduce((sum, category) => sum + pick(category), 0);
  return {
    scan_id: scanId,
    valid_for_seconds: 300,
    started_at: Math.floor(Date.now() / 1000) - 1,
    finished_at: Math.floor(Date.now() / 1000),
    categories: reached,
    total_bytes: total((category) => category.total_bytes),
    cleanable_bytes: total((category) => category.cleanable_bytes ?? 0),
    safe_bytes: total((category) => category.safe_bytes),
    rebuild_bytes: total((category) => category.rebuild_bytes),
    manual_bytes: total((category) => category.manual_bytes),
    quality: 'partial',
    incomplete_reasons: ['Scan was cancelled before completion'],
    gaps: [{ kind: 'cancelled', count: 1 }],
    skipped_entry_count: total((category) => category.skipped_entry_count ?? 0),
    incomplete_item_count: total((category) => category.incomplete_item_count ?? 0),
    eligibility: eligibilityFor(reached.flatMap((category) => category.items as ScanItem[])),
    suppressed_duplicate_count: 0,
    suppressed_duplicate_bytes: 0,
    suppressed_overlap_count: 0,
    suppressed_overlap_bytes: 0,
    ambiguous_overlap_count: 0,
    ambiguous_overlap_bytes: 0,
    cancelled: true,
  };
}

export const mockApi = {
  async getPlatformCapabilities(): Promise<PlatformCapabilities> {
    return goldenCapabilitiesByPlatform[previewPlatform()];
  },

  async getPlatformContext(): Promise<PlatformContext> {
    return goldenPlatformContextByPlatform[previewPlatform()];
  },

  async getProjectContext(_force = false): Promise<AgentActivitySnapshot> {
    const observedAt = Math.floor(Date.now() / 1000);
    return {
      observed_at: observedAt,
      quality: 'fresh',
      projects: [
        {
          identity: {
            id: 'project-neati-preview',
            display_name: 'neati',
            location_hint: 'Myproject/clean1',
            display_path: '~/Myproject/clean1',
            repository_id: 'repository-neati-preview',
            worktree_id: null,
            is_worktree: false,
            branch: 'feature/75-agent-project-cockpit',
            is_dirty: true,
            is_detached: false,
          },
          sessions: [
            {
              id: 'session-antigravity-preview',
              tool_id: 'antigravity',
              tool_name: 'Antigravity',
              status: 'working',
              attention_reason: null,
              evidence: 'process_observed',
              observed_at: observedAt,
              started_at: observedAt - 1320,
              elapsed_seconds: 1320,
              cpu_percent: 6.4,
              memory_bytes: 468 * 1024 * 1024,
              project_id: 'project-neati-preview',
              worktree_id: null,
              detail: 'Process observed · detailed status unavailable',
              can_stop: true,
              stop_lease_id: 'lease-antigravity-mock',
            },
          ],
          last_seen_at: observedAt,
          dev_ports: [5173],
          artifact_size_bytes: 1024 * 1024 * 50,
        },
        {
          identity: {
            id: 'project-design-preview',
            display_name: 'design-system',
            location_hint: 'worktrees/design-system',
            display_path: '~/worktrees/design-system',
            repository_id: 'repository-design-preview',
            worktree_id: 'worktree-design-preview',
            is_worktree: true,
            branch: 'feature/token-audit',
            is_dirty: false,
            is_detached: false,
          },
          sessions: [
            {
              id: 'session-claude-preview',
              tool_id: 'claude',
              tool_name: 'Claude Code',
              status: 'working',
              attention_reason: null,
              evidence: 'process_observed',
              observed_at: observedAt,
              started_at: observedAt - 420,
              elapsed_seconds: 420,
              cpu_percent: 2.1,
              memory_bytes: 224 * 1024 * 1024,
              project_id: 'project-design-preview',
              worktree_id: 'worktree-design-preview',
              detail: 'Process observed · detailed status unavailable',
              can_stop: true,
              stop_lease_id: 'lease-claude-mock',
            },
          ],
          last_seen_at: observedAt,
          dev_ports: [3000],
          artifact_size_bytes: 1024 * 1024 * 120,
        },
      ],
      unassigned_sessions: [],
      adapters: [
        { tool_id: 'antigravity', display_name: 'Antigravity', state: 'process_only', evidence: 'process_observed', message: 'Process observed · detailed status unavailable.', installed_version: '2.0.0' },
        { tool_id: 'claude', display_name: 'Claude Code', state: 'process_only', evidence: 'process_observed', message: 'Process observed · detailed status unavailable.', installed_version: '1.0.0' },
        { tool_id: 'cursor', display_name: 'Cursor Agent CLI', state: 'not_installed', evidence: null, message: 'Not installed in a supported location.', installed_version: null },
        { tool_id: 'grok', display_name: 'Grok Build', state: 'not_installed', evidence: null, message: 'Not installed in a supported location.', installed_version: null },
        { tool_id: 'copilot', display_name: 'GitHub Copilot CLI', state: 'not_installed', evidence: null, message: 'Not installed in a supported location.', installed_version: null },
        { tool_id: 'gemini', display_name: 'Gemini CLI (legacy / enterprise)', state: 'process_only', evidence: null, message: 'Process-only observation.', installed_version: null },
        { tool_id: 'codex', display_name: 'Codex CLI', state: 'process_only', evidence: null, message: 'Process-only observation.', installed_version: null },
        { tool_id: 'opencode', display_name: 'OpenCode', state: 'process_only', evidence: null, message: 'Process-only baseline.', installed_version: null },
      ],
      partial_errors: [],
    };
  },

  async requestStopAgentSession(_sessionId: string, _leaseId: string): Promise<void> {
    // Mock successful stop
  },

  async getAgentIntegrations(): Promise<AgentIntegrationInfo[]> {
    return [
      { tool_id: 'antigravity', display_name: 'Antigravity', supported: true, installed: true, integration_active: true, config_path: '~/.gemini/antigravity/hooks.json', description: 'Legacy neati marker detected; removal only.' },
      { tool_id: 'claude', display_name: 'Claude Code', supported: true, installed: true, integration_active: false, config_path: '~/.claude/settings.json', description: 'Process-only observation; no verified bridge.' },
      { tool_id: 'cursor', display_name: 'Cursor Agent CLI', supported: true, installed: false, integration_active: false, config_path: '~/.cursor/hooks.json', description: 'Process-only observation; no verified bridge.' },
      { tool_id: 'grok', display_name: 'Grok Build', supported: true, installed: false, integration_active: false, config_path: '~/.grok/hooks.json', description: 'Process-only observation; no verified bridge.' },
      { tool_id: 'copilot', display_name: 'GitHub Copilot CLI', supported: true, installed: false, integration_active: false, config_path: '~/.copilot/hooks.json', description: 'Process-only observation; no verified bridge.' },
      { tool_id: 'gemini', display_name: 'Gemini CLI (legacy / enterprise)', supported: false, installed: false, integration_active: false, config_path: null, description: 'Process-only observation.' },
      { tool_id: 'codex', display_name: 'Codex CLI', supported: false, installed: false, integration_active: false, config_path: null, description: 'Process-only observation.' },
      { tool_id: 'opencode', display_name: 'OpenCode', supported: false, installed: false, integration_active: false, config_path: null, description: 'Process-only observation.' },
    ];
  },

  async setupAgentIntegration(toolId: string): Promise<AgentIntegrationResult> {
    throw new Error(`Integration for ${toolId} requires a verified event bridge.`);
  },

  async removeAgentIntegration(toolId: string): Promise<AgentIntegrationResult> {
    return { tool_id: toolId, success: true, message: `Integration for ${toolId} removed.` };
  },

  async getAgentQuickSummary(): Promise<AgentQuickSummary | null> {
    return {
      active_count: 2,
      attention_count: 0,
      sessions: [
        {
          session_id: 'session-antigravity-preview',
          tool_name: 'Antigravity',
          project_name: 'neati',
          status: 'working',
          evidence: 'process_observed',
          elapsed_seconds: 1320,
        },
        {
          session_id: 'session-claude-preview',
          tool_name: 'Claude Code',
          project_name: 'design-system',
          status: 'working',
          evidence: 'process_observed',
          elapsed_seconds: 420,
        },
      ],
    };
  },

  async postAgentEvent(_event: IngestedAgentEvent): Promise<void> {
    // Mock event receipt
  },

  async openProjectInTerminal(_projectId: string): Promise<void> {
    // Mock open project in terminal
  },

  async getAiUsage(
    _force = false,
    onProvider?: (provider: AiProviderUsage) => void
  ): Promise<AiUsageSnapshot> {
    const providers: AiProviderUsage[] = [
        {
          id: 'codex',
          name: 'Codex',
          installed: true,
          connected: true,
          auth_label: 'ChatGPT sign-in',
          status_message: 'Live account limits from the official Codex app-server.',
          accounts: [
            { id: 'codex-work', label: 'Work', connected: true, collection_status: 'fresh', status_message: '', subscription: { plan_label: 'Plus', continues_on_credits: false, reset_credits: [] }, windows: [{ label: 'Weekly', used_percent: 27, resets_at: Math.floor(Date.now() / 1000) + 518400 }] },
          ],
          support: 'live',
          windows: [
            { label: 'Credit limit', used_percent: 87, resets_at: Math.floor(Date.now() / 1000) + 190800 },
            { label: 'Weekly', used_percent: 100, resets_at: Math.floor(Date.now() / 1000) + 172800 },
          ],
          subscription: {
            plan_label: 'Business',
            continues_on_credits: true,
            reset_credits: [
              { title: 'Full reset', expires_at: Math.floor(Date.now() / 1000) + 345600 },
              { title: 'Full reset', expires_at: Math.floor(Date.now() / 1000) + 2419200 },
            ],
          },
          summary: {
            lifetime_tokens: 7111812241,
            last_7d_tokens: 452818756,
            peak_daily_tokens: null,
            current_streak_days: 3,
            local_sessions: null,
            local_cost_usd: null,
            usage_usd: null,
            limit_remaining_usd: null,
          },
          action_url: null,
        },
        {
          id: 'claude',
          name: 'Claude Code',
          installed: true,
          connected: true,
          auth_label: 'Claude.ai sign-in',
          status_message: 'Live limits from Claude Code (/usage).',
          accounts: [
            { id: 'claude-work', label: 'Work', connected: true, collection_status: 'fresh', status_message: '', subscription: { plan_label: 'Team', continues_on_credits: false, reset_credits: [] }, windows: [{ label: '5h', used_percent: 12, resets_at: Math.floor(Date.now() / 1000) + 15000 }, { label: 'Weekly', used_percent: 34, resets_at: Math.floor(Date.now() / 1000) + 432000 }, { label: 'Weekly · Fable', used_percent: 41, resets_at: Math.floor(Date.now() / 1000) + 432000 }] },
            { id: 'claude-client', label: 'Client', connected: true, collection_status: 'fresh', status_message: '', subscription: { plan_label: 'Pro', continues_on_credits: false, reset_credits: [] }, windows: [{ label: '5h', used_percent: 46, resets_at: Math.floor(Date.now() / 1000) + 7200 }, { label: 'Weekly', used_percent: 78, resets_at: Math.floor(Date.now() / 1000) + 259200 }, { label: 'Weekly · Fable', used_percent: 100, resets_at: Math.floor(Date.now() / 1000) + 259200 }] },
          ],
          support: 'live',
          windows: [
            { label: '5h', used_percent: 38, resets_at: Math.floor(Date.now() / 1000) + 12600 },
            { label: 'Weekly', used_percent: 53, resets_at: Math.floor(Date.now() / 1000) + 158400 },
            { label: 'Weekly · Fable', used_percent: 81, resets_at: Math.floor(Date.now() / 1000) + 158400 },
          ],
          summary: {
            lifetime_tokens: null,
            last_7d_tokens: null,
            peak_daily_tokens: null,
            current_streak_days: null,
            local_sessions: null,
            local_cost_usd: null,
            usage_usd: null,
            limit_remaining_usd: null,
          },
          action_url: null,
        },
        {
          id: 'opencode',
          name: 'OpenCode',
          installed: true,
          connected: true,
          auth_label: '4 OAuth providers',
          status_message: 'Local activity from opencode stats.',
          accounts: [],
          support: 'local',
          windows: [],
          summary: {
            lifetime_tokens: null,
            last_7d_tokens: null,
            peak_daily_tokens: null,
            current_streak_days: null,
            local_sessions: 18,
            local_cost_usd: 1.42,
            usage_usd: null,
            limit_remaining_usd: null,
          },
          action_url: null,
        },
        {
          id: 'openrouter',
          name: 'OpenRouter',
          installed: true,
          connected: false,
          auth_label: 'OAuth PKCE',
          status_message: 'No neati OAuth session is connected yet.',
          accounts: [],
          support: 'live',
          windows: [],
          summary: {
            lifetime_tokens: null,
            last_7d_tokens: null,
            peak_daily_tokens: null,
            current_streak_days: null,
            local_sessions: null,
            local_cost_usd: null,
            usage_usd: null,
            limit_remaining_usd: null,
          },
          action_url: null,
        },
        {
          id: 'antigravity',
          name: 'Antigravity',
          installed: true,
          connected: true,
          auth_label: 'Google OAuth',
          status_message: 'Live limits from Antigravity CLI (/usage).',
          accounts: [],
          support: 'live',
          windows: [
            {
              label: 'Gemini · Weekly',
              used_percent: 21,
              resets_at: Math.floor(Date.now() / 1000) + 316800,
            },
            {
              label: 'Gemini · 5h',
              used_percent: 1,
              resets_at: Math.floor(Date.now() / 1000) + 18000,
            },
            {
              label: 'Claude/GPT · Weekly',
              used_percent: 0,
              resets_at: Math.floor(Date.now() / 1000) + 604800,
            },
            {
              label: 'Claude/GPT · 5h',
              used_percent: 0,
              resets_at: Math.floor(Date.now() / 1000) + 18000,
            },
          ],
          summary: {
            lifetime_tokens: null,
            last_7d_tokens: null,
            peak_daily_tokens: null,
            current_streak_days: null,
            local_sessions: null,
            local_cost_usd: null,
            usage_usd: null,
            limit_remaining_usd: null,
          },
          action_url: null,
        },
        {
          id: 'cursor',
          name: 'Cursor',
          installed: true,
          connected: false,
          auth_label: 'Cursor account',
          status_message: 'Cursor does not expose account quota to neati; check usage in Cursor settings.',
          accounts: [],
          support: 'manual',
          windows: [],
          summary: {
            lifetime_tokens: null,
            last_7d_tokens: null,
            peak_daily_tokens: null,
            current_streak_days: null,
            local_sessions: null,
            local_cost_usd: null,
            usage_usd: null,
            limit_remaining_usd: null,
          },
          action_url: null,
        },
        {
          id: 'grok-build',
          name: 'Grok Build',
          installed: true,
          connected: false,
          auth_label: 'xAI account',
          status_message: 'Grok Build does not expose account quota to neati; check usage in the provider client.',
          accounts: [],
          support: 'manual',
          windows: [],
          summary: {
            lifetime_tokens: null,
            last_7d_tokens: null,
            peak_daily_tokens: null,
            current_streak_days: null,
            local_sessions: null,
            local_cost_usd: null,
            usage_usd: null,
            limit_remaining_usd: null,
          },
          action_url: null,
        },
    ];
    const defaultProviderIds = ['codex', 'claude', 'opencode', 'openrouter', 'antigravity'];
    let selectedProviderIds = defaultProviderIds;
    if (typeof localStorage !== 'undefined') {
      try {
        const saved = JSON.parse(localStorage.getItem('neati.settings') ?? '{}');
        if (Array.isArray(saved.ai_accounts_quota_providers)) {
          selectedProviderIds = saved.ai_accounts_quota_providers;
        }
      } catch {
        // Keep deterministic defaults for malformed preview settings.
      }
    }
    const snapshot: AiUsageSnapshot = {
      fetched_at: Math.floor(Date.now() / 1000),
      providers: selectedProviderIds
        .map((id) => providers.find((provider) => provider.id === (id === 'grok' ? 'grok-build' : id)))
        .filter((provider): provider is AiProviderUsage => Boolean(provider)),
    };
    if (onProvider) {
      for (const provider of snapshot.providers) {
        onProvider(provider);
      }
    }
    return snapshot;
  },

  async getAiProviderDescriptors(): Promise<ProviderDescriptor[]> {
    return MOCK_PROVIDER_DESCRIPTORS;
  },

  async getAiControlCenter(_force = false): Promise<AiControlCenterSnapshot> {
    return mockControlSnapshot();
  },

  async getAiRuntimeHealth(): Promise<BackgroundLoopHealth> {
    return mockControlSnapshot().runtime_health;
  },

  async saveAiControlPreferences(preferences: AiControlPreferences): Promise<void> {
    mockControlPreferences = structuredClone(preferences);
  },

  async runAiSafetyScan(): Promise<SafetySnapshot> {
    const snapshot = mockControlSnapshot().safety;
    return {
      ...snapshot,
      quality: 'fresh',
      scanned_files: 12,
      inspected_roots: ['neati-preview'],
      unreached_roots: [],
      status_message: 'Bounded inspection complete.',
    };
  },

  async dismissAiSafetyFinding(_findingId: string): Promise<void> {},

  async previewAiRecommendation(recommendationId: string): Promise<RecommendationPreview> {
    return { id: `preview-${recommendationId}`, recommendation_id: recommendationId, title: 'Review open development port', explanation: 'This opens the existing Development Servers workflow. No process is changed by this preview.', destination: 'development_servers', action_label: 'Open Development Servers', expires_at: Math.floor(Date.now() / 1000) + 120 };
  },

  async consumeAiRecommendationPreview(previewId: string): Promise<RecommendationPreview> {
    if (!previewId.startsWith('preview-')) throw new Error('Preview expired or already used');
    return { id: previewId, recommendation_id: previewId.slice(8), title: 'Review', explanation: 'Validated once.', destination: 'development_servers', action_label: 'Open Development Servers', expires_at: Math.floor(Date.now() / 1000) + 120 };
  },

  async getAiControlGitDiff(_projectId: string): Promise<string> {
    return 'diff --git a/src/example.ts b/src/example.ts\n+// Explicit, ephemeral preview';
  },

  async connectOpenRouter(): Promise<void> {
    // No-op in browser mock
  },

  async deleteAiProviderCredential(_provider: ProviderId): Promise<void> {
    // No credential store exists in the browser preview.
  },

  async startScan(
    onEvent: (event: ScanEvent) => void,
    _categories?: Category[]
  ): Promise<PublishedScan> {
    return new Promise((resolve) => {
      const scanId = 'mock-scan-' + Date.now();
      activeMockScanId = scanId;
      mockScanCancelled = false;
      onEvent({ type: 'Started', scan_id: scanId });
      // The categories the walk has finished, so a stopped scan reports what it
      // read instead of the whole tree.
      const reached: Category[] = [];

      setTimeout(() => {
        if (mockScanCancelled) return;
        reached.push('ai');
        // The walk names the root it is reading before it reports what is in
        // it, so the preview states the same progress the backend streams.
        onEvent({ type: 'CategoryStarted', category: 'ai' });
        onEvent({
          type: 'RootStarted',
          category: 'ai',
          signature_id: 'ai.cursor.cache',
          name: 'Cursor Editor Cache',
          root: '~/Library/Caches/Cursor',
        });

        onEvent({
          type: 'ItemFound',
          item: {
            id: 'ai.cursor.cache',
            signature_id: 'ai.cursor.cache',
            name: 'Cursor Editor Cache',
            category: 'ai',
            risk: 'safe',
            path: '~/Library/Caches/Cursor',
            size: { logical: 2.1 * 1024 * 1024 * 1024, allocated: 2.1 * 1024 * 1024 * 1024 },
            file_count: 3200,
            description: 'Compiled code and page data Cursor makes again when it opens.',
            cache_metadata: { provider: 'Cursor', management_mode: 'neati', artifact_kind: 'temporary', consequence: '', size_semantics: 'physical_reclaimable', last_used_confidence: 'unknown' },
            is_selected: true,
            last_modified: null,
            exists: true,
            quality: 'fresh',
            disposition: {
              eligibility: 'auto_cleanable',
              reason: null,
              cleanable_bytes: 2.1 * 1024 * 1024 * 1024,
            },
          },
        });
        onEvent({
          type: 'ItemFound',
          item: {
            id: 'ai.claude.logs',
            signature_id: 'ai.claude.logs',
            name: 'Claude Code Logs',
            category: 'ai',
            risk: 'safe',
            path: '~/.claude/logs',
            size: { logical: 1.1 * 1024 * 1024 * 1024, allocated: 1.1 * 1024 * 1024 * 1024 },
            file_count: 140,
            description: 'Logs from Claude Code and its MCP servers.',
            cache_metadata: { provider: 'Claude Code', management_mode: 'neati', artifact_kind: 'temporary', consequence: '', size_semantics: 'physical_reclaimable', last_used_confidence: 'unknown' },
            is_selected: true,
            last_modified: null,
            exists: true,
            quality: 'fresh',
            disposition: {
              eligibility: 'auto_cleanable',
              reason: null,
              cleanable_bytes: 1.1 * 1024 * 1024 * 1024,
            },
          },
        });
        onEvent({ type: 'CategoryFinished', category: 'ai', bytes: 3.2 * 1024 * 1024 * 1024, item_count: 2 });
      }, 150);

      setTimeout(() => {
        if (mockScanCancelled) return;
        reached.push('developer');
        onEvent({ type: 'CategoryStarted', category: 'developer' });
        onEvent({
          type: 'RootStarted',
          category: 'developer',
          signature_id: 'dev.go.build',
          name: 'Go Build Cache',
          root: '~/Library/Caches/go-build',
        });

        onEvent({
          type: 'ItemFound',
          item: {
            id: 'dev.go.build',
            signature_id: 'dev.go.build',
            name: 'Go Build Cache',
            category: 'developer',
            risk: 'safe',
            path: '~/Library/Caches/go-build',
            size: { logical: 3.1 * 1024 * 1024 * 1024, allocated: 3.1 * 1024 * 1024 * 1024 },
            file_count: 12000,
            description: 'Compiled packages. The next Go build compiles them again.',
            cache_metadata: { provider: 'Go', management_mode: 'neati', artifact_kind: 'build_artifact', consequence: 'Packages will compile again.', size_semantics: 'physical_reclaimable', last_used_confidence: 'unknown' },
            is_selected: true,
            last_modified: null,
            exists: true,
            quality: 'fresh',
            disposition: {
              eligibility: 'auto_cleanable',
              reason: null,
              cleanable_bytes: 3.1 * 1024 * 1024 * 1024,
            },
          },
        });
        onEvent({
          type: 'ItemFound',
          item: {
            id: 'dev.cargo.registry.cache',
            signature_id: 'dev.cargo.registry.cache',
            name: 'Cargo Registry Cache',
            category: 'developer',
            risk: 'rebuild',
            path: '~/.cargo/registry/cache',
            size: { logical: 2.0 * 1024 * 1024 * 1024, allocated: 2.0 * 1024 * 1024 * 1024 },
            file_count: 850,
            description: 'Crate downloads. Cargo fetches them again when a build needs them.',
            cache_metadata: { provider: 'Cargo', management_mode: 'neati', artifact_kind: 'download_cache', consequence: 'Crates will download again.', size_semantics: 'physical_reclaimable', last_used_confidence: 'unknown' },
            is_selected: true,
            last_modified: null,
            exists: true,
            quality: 'fresh',
            disposition: {
              eligibility: 'auto_cleanable',
              reason: null,
              cleanable_bytes: 2.0 * 1024 * 1024 * 1024,
            },
          },
        });
        onEvent({ type: 'CategoryFinished', category: 'developer', bytes: 5.1 * 1024 * 1024 * 1024, item_count: 2 });
      }, 300);

      setTimeout(() => {
        // A scan stopped by cancellation still finishes: what follows states
        // what it read instead of the tree it never walked.
        const cancelled = mockScanCancelled;
        const intensiveBytes = 1.4 * 1024 * 1024 * 1024;
        const blockedBytes = 198.6 * 1024 * 1024;
        const recentBytes = 640 * 1024 * 1024;
        const namespaceRoot = '~/Library/Caches';
        const intensiveItem: ScanItem = {
          id: 'system.intensive.user_app_caches.com.apple.python',
          signature_id: 'system.intensive.user_app_caches',
          name: 'Application Cache (Apple Python)',
          category: 'system',
          risk: 'safe',
          path: '~/Library/Caches/com.apple.python',
          size: { logical: intensiveBytes, allocated: intensiveBytes },
          file_count: 2400,
          description: 'Files the app makes or downloads again.',
          cache_metadata: { provider: 'neati', management_mode: 'neati', artifact_kind: 'temporary', consequence: '', size_semantics: 'physical_reclaimable', last_used_confidence: 'approximate' },
          disposition: {
            eligibility: 'auto_cleanable',
            cleanable_bytes: intensiveBytes,
            reason: null,
          },
          unit: {
            kind: 'child_namespace',
            root: namespaceRoot,
            path: '~/Library/Caches/com.apple.python',
          },
          ownership: { owner: 'com.apple.python', confidence: 'inferred' },
          entry_kind: 'directory',
          gate: 'open',
          is_selected: true,
          last_modified: Math.floor(Date.now() / 1000) - 8 * 86400,
          exists: true,
          quality: 'fresh',
        };
        const blockedItem: ScanItem = {
          id: 'system.intensive.user_app_caches.mock-bundled',
          signature_id: 'system.intensive.user_app_caches',
          name: 'Application Cache (Mock Bundled App)',
          category: 'system',
          risk: 'safe',
          path: '~/Library/Caches/com.example.bundled-cache',
          size: { logical: blockedBytes, allocated: blockedBytes },
          file_count: 0,
          description: 'An embedded application bundle is protected regardless of age.',
          cache_metadata: {
            provider: 'neati',
            management_mode: 'neati',
            artifact_kind: 'temporary',
            consequence: '',
            size_semantics: 'informational',
            last_used_confidence: 'approximate',
          },
          disposition: {
            eligibility: 'blocked',
            cleanable_bytes: null,
            reason:
              'Protected application bundle encountered in ~/Library/Caches/com.example.bundled-cache/nested/Tool.app',
          },
          unit: {
            kind: 'child_namespace',
            root: namespaceRoot,
            path: '~/Library/Caches/com.example.bundled-cache',
          },
          ownership: { owner: 'com.example.bundled-cache', confidence: 'inferred' },
          structured_state: 'application_bundle',
          entry_kind: 'directory',
          gate: 'open',
          is_selected: false,
          last_modified: Math.floor(Date.now() / 1000) - 9 * 86400,
          exists: true,
          quality: 'unavailable',
          incomplete_reason:
            'Protected application bundle encountered in ~/Library/Caches/com.example.bundled-cache/nested/Tool.app',
          skipped_entry_count: 1,
        };
        // A broad temporary-workspace hint: discovered and measured, but kept
        // advisory because prefix and age do not prove ownership. It stays
        // visible without enabling the opt-in broader scan.
        const recentItem: ScanItem = {
          id: 'system.developer_temp.0.vite-cache-8f3c',
          signature_id: 'system.developer_temp',
          name: 'vite-cache-8f3c',
          category: 'system',
          risk: 'safe',
          path: '$TMPDIR/vite-cache-8f3c',
          size: { logical: recentBytes, allocated: recentBytes },
          file_count: 410,
          description: 'Developer-tool temporary workspace requiring review',
          cache_metadata: { provider: 'neati', management_mode: 'advisory', artifact_kind: 'temporary', consequence: '', size_semantics: 'informational', last_used_confidence: 'approximate' },
          disposition: {
            eligibility: 'advisory',
            cleanable_bytes: null,
            reason:
              'Temporary developer workspace requires review in Developer Artifacts',
          },
          unit: {
            kind: 'child_namespace',
            root: '$TMPDIR',
            path: '$TMPDIR/vite-cache-8f3c',
          },
          ownership: { owner: 'vite-cache-8f3c', confidence: 'inferred' },
          age: {
            min_age_days: 3,
            newest_modified: Math.floor(Date.now() / 1000) - 2 * 86400,
            satisfied: false,
          },
          entry_kind: 'directory',
          gate: 'open',
          is_selected: false,
          last_modified: Math.floor(Date.now() / 1000) - 2 * 86400,
          exists: true,
          quality: 'fresh',
        };
        const systemItems: ScanItem[] = [recentItem, intensiveItem, blockedItem];
        const systemCategory: ScanResult['categories'][number] = {
          category: 'system',
          display_name: 'System',
          items: systemItems,
          // Detected bytes retain the age-gated and blocked observations while
          // cleanable and Safe buckets contain only actionable bytes.
          total_bytes: recentBytes + intensiveBytes + blockedBytes,
          cleanable_bytes: intensiveBytes,
          safe_bytes: intensiveBytes,
          rebuild_bytes: 0,
          manual_bytes: 0,
          skipped_entry_count: 1,
          incomplete_item_count: 1,
          quality: 'partial',
          eligibility: eligibilityFor(systemItems),
          suppressed_duplicate_count: 0,
          suppressed_duplicate_bytes: 0,
          suppressed_overlap_count: 0,
          suppressed_overlap_bytes: 0,
          ambiguous_overlap_count: 0,
          ambiguous_overlap_bytes: 0,
        };

        if (!cancelled) {
          onEvent({ type: 'CategoryStarted', category: 'system' });
          onEvent({
            type: 'RootStarted',
            category: 'system',
            signature_id: 'system.intensive.user_app_caches',
            name: 'Application Caches',
            root: '~/Library/Caches',
          });

          for (const item of systemItems) {
            onEvent({ type: 'ItemFound', item });
          }
          onEvent({
            type: 'CategoryFinished',
            category: 'system',
            bytes: systemCategory.total_bytes,
            item_count: systemItems.length,
          });
        }

        const aiItems: ScanItem[] = [
          {
            id: 'ai.cursor.cache',
            signature_id: 'ai.cursor.cache',
            name: 'Cursor Editor Cache',
            category: 'ai',
            risk: 'safe',
            path: '~/Library/Caches/Cursor',
            size: { logical: 2.1 * 1024 * 1024 * 1024, allocated: 2.1 * 1024 * 1024 * 1024 },
            file_count: 3200,
            description: 'Compiled code and page data Cursor makes again when it opens.',
            // The listed row carries what the progress event carried: the real
            // scan result states the same facts the streamed item did, and the
            // preview must not be a thinner shape than the backend's.
            cache_metadata: { provider: 'Cursor', management_mode: 'neati', artifact_kind: 'temporary', consequence: '', size_semantics: 'physical_reclaimable', last_used_confidence: 'unknown' },
            unit: { kind: 'fixed_path', root: '~/Library/Caches/Cursor', path: '~/Library/Caches/Cursor' },
            ownership: { owner: 'Cursor', confidence: 'declared' },
            entry_kind: 'directory',
            gate: 'open',
            disposition: {
              eligibility: 'auto_cleanable',
              cleanable_bytes: 2.1 * 1024 * 1024 * 1024,
              reason: null,
            },
            is_selected: true,
            last_modified: null,
            exists: true,
            quality: 'fresh',
          },
          {
            id: 'ai.claude.logs',
            signature_id: 'ai.claude.logs',
            name: 'Claude Code Logs',
            category: 'ai',
            risk: 'safe',
            path: '~/.claude/logs',
            size: { logical: 1.1 * 1024 * 1024 * 1024, allocated: 1.1 * 1024 * 1024 * 1024 },
            file_count: 140,
            description: 'Logs from Claude Code and its MCP servers.',
            cache_metadata: { provider: 'Claude Code', management_mode: 'neati', artifact_kind: 'log', consequence: '', size_semantics: 'physical_reclaimable', last_used_confidence: 'unknown' },
            unit: { kind: 'fixed_path', root: '~/.claude/logs', path: '~/.claude/logs' },
            ownership: { owner: 'Claude Code', confidence: 'declared' },
            entry_kind: 'directory',
            gate: 'open',
            disposition: {
              eligibility: 'auto_cleanable',
              cleanable_bytes: 1.1 * 1024 * 1024 * 1024,
              reason: null,
            },
            is_selected: true,
            last_modified: null,
            exists: true,
            quality: 'fresh',
          },
        ];
        const developerItems: ScanItem[] = [
          {
            id: 'dev.go.build',
            signature_id: 'dev.go.build',
            name: 'Go Build Cache',
            category: 'developer',
            risk: 'safe',
            path: '~/Library/Caches/go-build',
            size: { logical: 3.1 * 1024 * 1024 * 1024, allocated: 3.1 * 1024 * 1024 * 1024 },
            file_count: 12000,
            description: 'Compiled packages. The next Go build compiles them again.',
            cache_metadata: { provider: 'Go', management_mode: 'neati', artifact_kind: 'build_artifact', consequence: 'Packages will compile again.', size_semantics: 'physical_reclaimable', last_used_confidence: 'unknown' },
            unit: { kind: 'fixed_path', root: '~/Library/Caches/go-build', path: '~/Library/Caches/go-build' },
            ownership: { owner: 'Go toolchain', confidence: 'declared' },
            entry_kind: 'directory',
            gate: 'open',
            disposition: {
              eligibility: 'auto_cleanable',
              cleanable_bytes: 3.1 * 1024 * 1024 * 1024,
              reason: null,
            },
            is_selected: true,
            last_modified: null,
            exists: true,
            quality: 'fresh',
          },
          {
            id: 'dev.cargo.registry.cache',
            signature_id: 'dev.cargo.registry.cache',
            name: 'Cargo Registry Cache',
            category: 'developer',
            risk: 'rebuild',
            path: '~/.cargo/registry/cache',
            size: { logical: 2.0 * 1024 * 1024 * 1024, allocated: 2.0 * 1024 * 1024 * 1024 },
            file_count: 850,
            description: 'Crate downloads. Cargo fetches them again when a build needs them.',
            cache_metadata: { provider: 'Cargo', management_mode: 'neati', artifact_kind: 'download_cache', consequence: 'Crates will download again.', size_semantics: 'physical_reclaimable', last_used_confidence: 'unknown' },
            unit: { kind: 'fixed_path', root: '~/.cargo/registry/cache', path: '~/.cargo/registry/cache' },
            ownership: { owner: 'Cargo', confidence: 'declared' },
            entry_kind: 'directory',
            gate: 'open',
            disposition: {
              eligibility: 'auto_cleanable',
              cleanable_bytes: 2.0 * 1024 * 1024 * 1024,
              reason: null,
            },
            is_selected: true,
            last_modified: null,
            exists: true,
            quality: 'fresh',
          },
        ];
        const categories: ScanResult['categories'] = [
          {
            category: 'ai',
            display_name: 'AI Tools',
            items: aiItems,
            total_bytes: 3.2 * 1024 * 1024 * 1024,
            cleanable_bytes: 3.2 * 1024 * 1024 * 1024,
            safe_bytes: 3.2 * 1024 * 1024 * 1024,
            rebuild_bytes: 0,
            manual_bytes: 0,
            skipped_entry_count: 0,
            incomplete_item_count: 0,
            quality: 'fresh',
            eligibility: eligibilityFor(aiItems),
            suppressed_duplicate_count: 0,
            suppressed_duplicate_bytes: 0,
            suppressed_overlap_count: 0,
            suppressed_overlap_bytes: 0,
          ambiguous_overlap_count: 0,
          ambiguous_overlap_bytes: 0,
          },
          {
            category: 'developer',
            display_name: 'Developer',
            items: developerItems,
            total_bytes: 5.1 * 1024 * 1024 * 1024,
            cleanable_bytes: 5.1 * 1024 * 1024 * 1024,
            safe_bytes: 3.1 * 1024 * 1024 * 1024,
            rebuild_bytes: 2.0 * 1024 * 1024 * 1024,
            manual_bytes: 0,
            skipped_entry_count: 0,
            incomplete_item_count: 0,
            quality: 'fresh',
            eligibility: eligibilityFor(developerItems),
            suppressed_duplicate_count: 0,
            suppressed_duplicate_bytes: 0,
            suppressed_overlap_count: 0,
            suppressed_overlap_bytes: 0,
          ambiguous_overlap_count: 0,
          ambiguous_overlap_bytes: 0,
          },
          systemCategory,
        ];
        if (cancelled) {
          const stopped = cancelledMockScan(
            scanId,
            categories.filter((category) => reached.includes(category.category))
          );
          activeMockScanId = null;
          lastMockScan = { result: stopped, discovery: { status: 'stopped', reason: 'Scan was cancelled.' } };
          onEvent({ type: 'Finished', result: stopped });
          resolve(lastMockScan);
          return;
        }

        const result: ScanResult = {
          scan_id: scanId,
          valid_for_seconds: 300,
          started_at: Math.floor(Date.now() / 1000) - 1,
          finished_at: Math.floor(Date.now() / 1000),
          categories,
          total_bytes: 8.3 * 1024 * 1024 * 1024 + recentBytes + intensiveBytes + blockedBytes,
          cleanable_bytes: 8.3 * 1024 * 1024 * 1024 + intensiveBytes,
          safe_bytes: 6.3 * 1024 * 1024 * 1024 + intensiveBytes,
          rebuild_bytes: 2.0 * 1024 * 1024 * 1024,
          manual_bytes: 0,
          skipped_entry_count: 1,
          incomplete_item_count: 1,
          // The real response always states the scan's observation quality and
          // the durable reasons behind it; the preview states them too so a
          // partial scan is presented the same way it is natively.
          quality: 'partial',
          incomplete_reasons: [
            'Protected application bundle encountered in ~/Library/Caches/com.example.bundled-cache/nested/Tool.app',
          ],
          gaps: [{ kind: 'io_error', count: 1 }],
          // The preview states the same completion contract as the backend:
          // this scan ran to the end, so it was not cancelled.
          cancelled: false,
          // Buckets sum to `total_bytes` over the observed column: what the scan
          // found, and how much of it the current policy would reclaim.
          eligibility: eligibilityFor(
            categories.flatMap((category) => category.items as ScanItem[])
          ),
          suppressed_duplicate_count: 0,
          suppressed_duplicate_bytes: 0,
          suppressed_overlap_count: 0,
          suppressed_overlap_bytes: 0,
          ambiguous_overlap_count: 0,
          ambiguous_overlap_bytes: 0,
        };

        activeMockScanId = null;
        lastMockScan = { result, discovery: { status: 'exhausted' } };
        onEvent({ type: 'Finished', result });
        resolve(lastMockScan);
      }, 450);
    });
  },

  async resumeScan(
    _onEvent: (event: ScanEvent) => void,
    _scanId: string,
    _continuationId: string
  ): Promise<PublishedScan> {
    throw new Error('The preview scan has no retained continuation. Start a new scan.');
  },

  async cancelScan(scanId: string): Promise<void> {
    // Cancelling a scan that already finished is not an error: the result is
    // what states whether it was cancelled, so an id that is not running the
    // preview scan is a no-op.
    if (activeMockScanId === scanId) mockScanCancelled = true;
  },

  async getLastScan(): Promise<PublishedScan | null> {
    return lastMockScan;
  },

  previewEmptyTrash: emptyTrashMock.previewEmptyTrash,
  executeEmptyTrash: emptyTrashMock.executeEmptyTrash,
  cancelEmptyTrash: emptyTrashMock.cancelEmptyTrash,
  async previewCleanupQuit(scanId: string, itemIds: string[]): Promise<CleanupQuitPreview> {
    return { scan_id: scanId, apps: itemIds.length ? [{ name: 'Google Chrome', lease_id: 'mock-lease-cleanup-chrome', item_ids: itemIds }] : [], unavailable: [] };
  },

  async createPlan(_scanId: string, items: ScanItem[]): Promise<PlanPreview> {
    if (items.length === 0 || items.some((item) => !isCleanable(item))) {
      throw new Error('Selected item is not eligible for cleanup');
    }
    const bytesFor = (item: ScanItem) => cleanableBytes(item);
    return {
      id: 'mock-plan-1',
      targets: items.map((i) => ({
        item_id: i.id,
        name: i.name,
        path: i.path,
        mode: 'permanent_delete',
        requires_confirmation: i.requires_confirmation ?? false,
        expected_bytes: bytesFor(i),
        risk: i.risk,
      })),
      refused: [],
      expected_reclaim_bytes: items.reduce((acc, i) => acc + bytesFor(i), 0),
      requires_confirmation: items.some((i) => i.requires_confirmation ?? false),
      risk: {
        safe_count: items.filter((i) => i.risk === 'safe').length,
        rebuild_count: items.filter((i) => i.risk === 'rebuild').length,
        manual_count: items.filter((i) => i.risk === 'manual').length,
        safe_bytes: items
          .filter((i) => i.risk === 'safe')
          .reduce((acc, i) => acc + bytesFor(i), 0),
        rebuild_bytes: items
          .filter((i) => i.risk === 'rebuild')
          .reduce((acc, i) => acc + bytesFor(i), 0),
        manual_bytes: items
          .filter((i) => i.risk === 'manual')
          .reduce((acc, i) => acc + bytesFor(i), 0),
      },
      expires_at: Math.floor(Date.now() / 1000) + 300,
      mode: 'permanent_delete',
    };
  },

  async executeClean(
    plan: PlanPreview,
    confirmed: boolean,
    onEvent: (event: CleanEvent) => void
  ): Promise<CleanResult> {
    if (plan.requires_confirmation && !confirmed) {
      throw new Error('This cleanup requires explicit confirmation');
    }
    return new Promise((resolve) => {
      onEvent({
        type: 'Started',
        plan_id: plan.id,
        total_targets: plan.targets.length,
        expected_bytes: plan.expected_reclaim_bytes,
      });

      const items: CleanItemResult[] = [];
      const movedToTrashBytes = plan.targets
        .filter((target) => target.mode === 'trash')
        .reduce((total, target) => total + target.expected_bytes, 0);
      const reclaimedBytes = plan.expected_reclaim_bytes - movedToTrashBytes;
      plan.targets.forEach((t, i) => {
        setTimeout(() => {
          onEvent({
            type: 'ItemStarted',
            item_id: t.item_id,
            name: t.name,
            index: i + 1,
            total: plan.targets.length,
          });

          setTimeout(() => {
            const movedToTrash = t.mode === 'trash';
            onEvent({
              type: 'ItemFinished',
              item_id: t.item_id,
              name: t.name,
              status: 'success',
              success: true,
              reclaimed_bytes: movedToTrash ? 0 : t.expected_bytes,
              error: null,
            });
            items.push({
              item_id: t.item_id,
              name: t.name,
              path: '',
              status: 'success',
              success: true,
              estimated_bytes: t.expected_bytes,
              bytes_reclaimed: movedToTrash ? 0 : t.expected_bytes,
              moved_to_trash_bytes: movedToTrash ? t.expected_bytes : 0,
              failure_reason: null,
              error_message: null,
            });

            if (items.length === plan.targets.length) {
              const res: CleanResult = {
                plan_id: plan.id,
                started_at: plan.expires_at - 300,
                finished_at: Math.floor(Date.now() / 1000),
                total_reclaimed_bytes: reclaimedBytes,
                total_moved_to_trash_bytes: movedToTrashBytes,
                total_failed_bytes: 0,
                partial_count: 0,
                failed_count: 0,
                skipped_count: 0,
                items,
                actual_disk_free_delta: reclaimedBytes,
              };
              onEvent({ type: 'Finished', result: res });
              resolve(res);
            }
          }, 100);
        }, i * 200);
      });
    });
  },

  async previewOneButtonClean(
    onEvent: (event: OneButtonActivity) => void
  ): Promise<OneButtonPreview> {
    return oneButtonCleanMock.preview(onEvent);
  },

  async executeOneButtonClean(
    previewId: string,
    onEvent: (event: OneButtonActivity) => void
  ): Promise<OneButtonOutcome> {
    return oneButtonCleanMock.execute(previewId, onEvent);
  },

  async getMemoryMetrics(): Promise<MemoryMetrics> {
    return {
      total_bytes: 16 * 1024 * 1024 * 1024,
      used_bytes: 11.8 * 1024 * 1024 * 1024,
      available_bytes: 4.2 * 1024 * 1024 * 1024,
      free_bytes: 1.2 * 1024 * 1024 * 1024,
      compressed_bytes: 2.1 * 1024 * 1024 * 1024,
      swap_used_bytes: 650 * 1024 * 1024,
      swap_total_bytes: 2 * 1024 * 1024 * 1024,
      pressure: 'normal',
      top_processes: [
        { pid: 102, pids: [102, 106, 107, 108], name: 'Google Chrome', memory_bytes: 6.9 * 1024 * 1024 * 1024, process_count: 109, can_terminate: true, termination_lease_id: 'mock-lease-chrome' },
        { pid: 101, pids: [101, 109], name: 'Cursor', memory_bytes: 2.8 * 1024 * 1024 * 1024, process_count: 14, can_terminate: true, termination_lease_id: 'mock-lease-cursor' },
        { pid: 103, pids: [103, 110, 111, 112], name: 'Docker Desktop', memory_bytes: 1.6 * 1024 * 1024 * 1024, process_count: 4, can_terminate: true, termination_lease_id: 'mock-lease-docker' },
        { pid: 104, pids: [104, 113], name: 'Claude', memory_bytes: 840 * 1024 * 1024, process_count: 2, can_terminate: true, termination_lease_id: 'mock-lease-claude' },
        { pid: 105, pids: [105, 114, 115], name: 'Xcode', memory_bytes: 1.4 * 1024 * 1024 * 1024, process_count: 6, can_terminate: true, termination_lease_id: 'mock-lease-xcode' },
      ],
      timestamp: Math.floor(Date.now() / 1000),
    };
  },

  async getCpuMetrics(): Promise<CpuMetrics> {
    // Preview data, labelled as such by the preview-data indicator. The shape
    // is the real one, so the interface exercises every field it renders.
    const sampledAt = Date.now();
    const wave = Math.sin(sampledAt / 9000);
    return {
      state: 'fresh',
      usage_percent: Math.round((22 + wave * 14) * 10) / 10,
      sample_interval_ms: 2500,
      sampled_at: sampledAt,
      stale_after_ms: 3000,
      cores: 8,
      reason: null,
    };
  },

  async getBatteryMetrics(): Promise<BatteryMetrics> {
    return {
      presence: 'present',
      charge_state: 'discharging',
      percent: 76,
      time_remaining_seconds: 3 * 3600 + 25 * 60,
      power_source: 'battery',
      sampled_at: Date.now(),
      reason: null,
    };
  },

  async terminateMemoryGroup(
    leaseId: string,
    mode: 'graceful' | 'force'
  ): Promise<{ terminated_count: number; outcome: 'released' | 'still_listening' | 'ownership_changed'; fresh_lease_id: string | null }> {
    if (!leaseId.startsWith('mock-lease-')) {
      throw new Error('Termination snapshot expired; refresh and try again.');
    }
    // Simulate a graceful attempt on Cursor that needs force escalation.
    if (leaseId === 'mock-lease-cursor' && mode === 'graceful') {
      return {
        terminated_count: 1,
        outcome: 'still_listening',
        fresh_lease_id: `mock-lease-cursor-force-${Date.now()}`,
      };
    }
    return {
      terminated_count: leaseId.includes('chrome') ? 109 : 1,
      outcome: 'released',
      fresh_lease_id: null,
    };
  },

  async pickKeepAwakeApplication(): Promise<SelectedApplication | null> {
    return {
      name: 'Blender',
      executable_pattern: 'Blender',
      path: '/Applications/Blender.app',
    };
  },

  async getDiskGrowth(): Promise<DiskGrowth | null> {
    const now = Math.floor(Date.now() / 1000);
    return {
      since: now - 7 * 86_400,
      until: now,
      days: 7,
      free_before: 214_000_000_000,
      free_after: 187_000_000_000,
      grown: [
        {
          signature_id: 'ai.claude_desktop.vm',
          name: 'Claude Desktop virtual machine',
          description: 'The disk image Claude Desktop runs Cowork in. It grows with use and does not shrink by itself. It can hold work in progress, so neati never removes it.',
          bytes: 19_400_000_000,
          grown_by: 11_800_000_000,
        },
        {
          signature_id: 'dev.xcode.derived_data',
          name: 'Xcode DerivedData',
          description: 'Build output and indexes Xcode makes again for each project.',
          bytes: 14_200_000_000,
          grown_by: 6_100_000_000,
        },
      ],
    };
  },

  async getDiskVolumes(): Promise<DiskVolume[]> {
    return [
      {
        name: 'Primary Volume',
        mount_point: '/',
        file_system: 'APFS',
        disk_type: 'SSD',
        total_bytes: 228.3 * 1024 * 1024 * 1024,
        used_bytes: 190.5 * 1024 * 1024 * 1024,
        available_bytes: 37.8 * 1024 * 1024 * 1024,
        percent_used: 83.5,
        is_removable: false,
        is_primary: true,
      },
      {
        name: 'Developer SSD',
        mount_point: '/Volumes/Developer SSD',
        file_system: 'APFS',
        disk_type: 'SSD',
        total_bytes: 1_000 * 1024 * 1024 * 1024,
        used_bytes: 642 * 1024 * 1024 * 1024,
        available_bytes: 358 * 1024 * 1024 * 1024,
        percent_used: 64.2,
        is_removable: true,
        is_primary: false,
      },
    ];
  },

  async openStorageSettings(): Promise<void> {
    // No-op in browser mock
  },

  async openFullDiskAccessSettings(): Promise<void> {
    // No-op in browser mock
  },

  async getDockerStatus(): Promise<DockerStatus> {
    return {
      is_available: true,
      is_running: true,
      version: 'Docker version 27.0.3',
      error_message: null,
      overview: {
        images: { total_bytes: 7.2 * 1024 * 1024 * 1024, reclaimable_bytes: 2.1 * 1024 * 1024 * 1024 },
        build_cache: { total_bytes: 8.1 * 1024 * 1024 * 1024, reclaimable_bytes: 8.1 * 1024 * 1024 * 1024 },
        containers: { total_bytes: 1.4 * 1024 * 1024 * 1024, reclaimable_bytes: 1.4 * 1024 * 1024 * 1024 },
        volumes: { total_bytes: 1.6 * 1024 * 1024 * 1024, reclaimable_bytes: 600 * 1024 * 1024 },
        total_bytes: 18.3 * 1024 * 1024 * 1024,
        total_reclaimable_bytes: 12.2 * 1024 * 1024 * 1024,
        safe_cleanable_bytes: 10.2 * 1024 * 1024 * 1024,
      },
      images: [],
      containers: [],
      volumes: [],
    };
  },

  async pruneDocker(_signatureId: string): Promise<number> {
    return 1024 * 1024 * 1024;
  },

  async getLocalModels(): Promise<LocalModelInventory> {
    return {
      items: [
        {
          id: 'ollama.llama3:70b',
          name: 'llama3:70b',
          source: 'ollama',
          path: '~/.ollama/models/manifests/registry.ollama.ai/library/llama3/70b',
          size_bytes: 18.2 * 1024 * 1024 * 1024,
          format: 'GGUF',
          parameter_size: null,
          quantization: null,
          last_modified: Math.floor(Date.now() / 1000) - 86400 * 3,
          quality: 'fresh',
          incomplete_reason: null,
          skipped_entries: 0,
        },
        {
          id: 'ollama.qwen2.5-coder:32b',
          name: 'qwen2.5-coder:32b',
          source: 'ollama',
          path: '~/.ollama/models/manifests/registry.ollama.ai/library/qwen2.5-coder/32b',
          size_bytes: 9.8 * 1024 * 1024 * 1024,
          format: 'GGUF',
          parameter_size: null,
          quantization: null,
          last_modified: Math.floor(Date.now() / 1000) - 86400 * 1,
          quality: 'fresh',
          incomplete_reason: null,
          skipped_entries: 0,
        },
        {
          id: 'hf.meta-llama/Llama-3.2-3B',
          name: 'meta-llama/Llama-3.2-3B',
          source: 'huggingface',
          path: '~/.cache/huggingface/hub/models--meta-llama--Llama-3.2-3B',
          size_bytes: 4.2 * 1024 * 1024 * 1024,
          format: 'safetensors',
          parameter_size: null,
          quantization: null,
          last_modified: Math.floor(Date.now() / 1000) - 86400 * 5,
          quality: 'fresh',
          incomplete_reason: null,
          skipped_entries: 0,
        },
      ],
      quality: 'fresh',
      skipped_entry_count: 0,
      incomplete_reasons: [],
    };
  },

  async deleteLocalModel(_modelId: string): Promise<number | null> {
    return 4.2 * 1024 * 1024 * 1024;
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
      awake_rules: [
        {
          id: 'rule.codex',
          app_name: 'Codex',
          executable_pattern: 'codex',
          application: null,
          agent_ids: [],
          behavior: 'prevent_system_sleep',
          power_condition: 'ac_power_only',
          enabled: false,
        },
        {
          id: 'rule.claude',
          app_name: 'Claude Code',
          executable_pattern: 'claude',
          application: null,
          agent_ids: [],
          behavior: 'prevent_system_sleep',
          power_condition: 'ac_power_only',
          enabled: false,
        },
      ],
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

  async showInFileManager(_path: string): Promise<void> {
    // No-op in browser mock
  },

  async openDashboard(route: DashboardRoute | null = null): Promise<void> {
    if (typeof window !== 'undefined') {
      // The browser preview cannot hand a route to a second window, so it
      // records the request and jumps to the dashboard view.
      if (route) window.sessionStorage?.setItem('neati.pending-navigation', route);
      window.location.hash = '#dashboard';
    }
  },

  async takePendingNavigation(): Promise<DashboardRoute | null> {
    if (typeof window === 'undefined') return null;
    const route = window.sessionStorage?.getItem('neati.pending-navigation') ?? null;
    window.sessionStorage?.removeItem('neati.pending-navigation');
    return (route as DashboardRoute | null) ?? null;
  },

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

  async getCleanupHistory(): Promise<CleanupHistoryEntry[]> {
    return [
      { finished_at: 1795300000, item_count: 6, removed_bytes: 4_812_000_000, partial_count: 0, failed_count: 0, skipped_count: 0 },
      { finished_at: 1794900000, item_count: 3, removed_bytes: 912_400_000, partial_count: 1, failed_count: 0, skipped_count: 1 },
      { finished_at: 1794300000, item_count: 9, removed_bytes: 12_300_000_000, partial_count: 0, failed_count: 2, skipped_count: 0 },
    ];
  },

  async suggestAiToolProfiles(): Promise<AiToolProfileSuggestion[]> {
    return [
      { tool: 'claude', path: '/Users/preview/.claude-work' },
      { tool: 'codex', path: '/Users/preview/.codex-personal' },
    ];
  },

  async getCommandLineStatus(): Promise<CommandLineStatus> {
    return commandLineMock.status();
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

  async installAgentSkill(target: AgentSkillTarget): Promise<AgentSkillInstall> {
    return commandLineMock.install(target);
  },

  async getAgentSessions(): Promise<AgentSessionInventory> {
    return agentSessionsMock.inventory();
  },

  async keepAgentSessions(keys: string[]): Promise<SessionKeepOutcome> {
    return agentSessionsMock.keep(keys);
  },

  async openKeptSession(id: string): Promise<SessionBundlePreview> {
    return agentSessionsMock.openKept(id);
  },

  async prepareAgentSessionDelete(key: string): Promise<SessionDeletePreview> {
    return agentSessionsMock.prepareDelete(key);
  },

  async deleteAgentSession(previewId: string): Promise<SessionDeleteOutcome> {
    return agentSessionsMock.deleteSession(previewId);
  },

  async listAgentLeftovers(): Promise<AgentLeftover[]> {
    return agentAftermathMock.list();
  },

  async stopAgentLeftovers(ids: string[]): Promise<AgentLeftoverStop[]> {
    return agentAftermathMock.stop(ids);
  },

  async reviewTaskFinish(_scanId: string, worktreeId: string): Promise<TaskFinishPreview> {
    return agentAftermathMock.review(worktreeId);
  },

  async finishTask(previewId: string, choice: TaskFinishChoice): Promise<TaskFinishOutcome> {
    return agentAftermathMock.finish(previewId, choice);
  },

  async openAiAccount(): Promise<void> {
    throw new Error('The browser preview cannot open Terminal.');
  },

  async aiAccountCommand(provider: ProviderId, accountId: string | null): Promise<string> {
    const program = provider === 'codex' ? 'codex' : 'claude';
    if (!accountId) return program;
    return `env ${program === 'codex' ? 'CODEX_HOME' : 'CLAUDE_CONFIG_DIR'}='/Users/mock/.${program}-work' ${program}`;
  },

  async prepareSessionExport(keys: string[]): Promise<SessionExportPreview> {
    return agentSessionsMock.prepareExport(keys);
  },

  async exportSessionBundle(previewId: string, allowSecrets: boolean): Promise<SessionExportOutcome | null> {
    return agentSessionsMock.exportBundle(previewId, allowSecrets);
  },

  async openSessionBundle(): Promise<SessionBundlePreview | null> {
    return agentSessionsMock.openBundle();
  },

  async pickSessionProjectFolder(): Promise<string | null> {
    return agentSessionsMock.pickProjectFolder();
  },

  async importSessionBundle(previewId: string, remaps: SessionRemap[]): Promise<SessionImportOutcome> {
    return agentSessionsMock.importBundle(previewId, remaps);
  },

  async cancelSessionOperation(): Promise<void> {},

  async checkAppUpdates(): Promise<AppUpdateReport> {
    return appUpdatesMock.check();
  },

  async upgradeApp(updateId: string, version: string): Promise<AppUpdate> {
    return appUpdatesMock.upgrade(updateId, version);
  },

  async openAppUpdate(updateId: string): Promise<void> {
    return appUpdatesMock.open(updateId);
  },

  async getAppUpdateIcon(): Promise<string | null> {
    return appUpdatesMock.icon();
  },

  async getStartupItems(): Promise<StartupInventory> {
    return startupItemsMock.list();
  },

  async setStartupItemEnabled(itemId: string, enabled: boolean): Promise<StartupItem> {
    return startupItemsMock.setEnabled(itemId, enabled);
  },

  async removeStartupLeftover(itemId: string): Promise<void> {
    return startupItemsMock.remove(itemId);
  },

  async revealStartupItem(itemId: string): Promise<void> {
    return startupItemsMock.reveal(itemId);
  },

  async openLoginItemsSettings(): Promise<void> {
    // No-op in browser mock
  },

  async getFileShareStatus(): Promise<FileShareStatus> {
    return fileShareMock.status();
  },

  async chooseShareFiles(): Promise<ShareSelection | null> {
    return fileShareMock.choose();
  },

  async prepareFileShare(selectionId: string, terms: ShareTerms): Promise<ShareConfirmation> {
    return fileShareMock.prepare(selectionId, terms);
  },

  async startFileShare(): Promise<ActiveShare> {
    return fileShareMock.start();
  },

  async stopFileShare(): Promise<void> {
    return fileShareMock.stop();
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

  async listDevelopmentListeners() {
    return developmentPortsMock.list();
  },

  async releaseDevelopmentListener(id, mode) {
    return developmentPortsMock.release(id, mode);
  },

  async hideCurrentWindow(): Promise<void> {
    // No-op in browser mock
  },
} satisfies NeatiApi;
