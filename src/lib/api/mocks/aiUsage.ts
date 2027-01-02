/** What each AI provider reports in the preview. */
import type {
  AiProviderUsage,
  AiUsageSnapshot,
  ProviderDescriptor,
  ProviderId,
} from '../../models/types';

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

export const aiUsageMock = {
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
            { id: 'codex-work', label: 'Work', connected: true, collection_status: 'fresh', status_message: '', subscription: { plan_label: 'Plus', continues_on_credits: false, reset_credits: [] }, windows: [{ label: 'Weekly', scope: { kind: 'account' }, used_percent: 27, resets_at: Math.floor(Date.now() / 1000) + 518400 }] },
          ],
          support: 'live',
          windows: [
            { label: 'Credit limit', scope: { kind: 'credits' }, used_percent: 87, resets_at: Math.floor(Date.now() / 1000) + 190800 },
            { label: 'Weekly', scope: { kind: 'account' }, used_percent: 100, resets_at: Math.floor(Date.now() / 1000) + 172800 },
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
            { id: 'claude-work', label: 'Work', connected: true, collection_status: 'fresh', status_message: '', subscription: { plan_label: 'Team', continues_on_credits: false, reset_credits: [] }, windows: [{ label: '5h', scope: { kind: 'account' }, used_percent: 12, resets_at: Math.floor(Date.now() / 1000) + 15000 }, { label: 'Weekly', scope: { kind: 'account' }, used_percent: 34, resets_at: Math.floor(Date.now() / 1000) + 432000 }, { label: 'Weekly · Fable', scope: { kind: 'model', name: 'Fable' }, used_percent: 41, resets_at: Math.floor(Date.now() / 1000) + 432000 }] },
            { id: 'claude-client', label: 'Client', connected: true, collection_status: 'fresh', status_message: '', subscription: { plan_label: 'Pro', continues_on_credits: false, reset_credits: [] }, windows: [{ label: '5h', scope: { kind: 'account' }, used_percent: 46, resets_at: Math.floor(Date.now() / 1000) + 7200 }, { label: 'Weekly', scope: { kind: 'account' }, used_percent: 78, resets_at: Math.floor(Date.now() / 1000) + 259200 }, { label: 'Weekly · Fable', scope: { kind: 'model', name: 'Fable' }, used_percent: 100, resets_at: Math.floor(Date.now() / 1000) + 259200 }] },
          ],
          support: 'live',
          windows: [
            { label: '5h', scope: { kind: 'account' }, used_percent: 38, resets_at: Math.floor(Date.now() / 1000) + 12600 },
            { label: 'Weekly', scope: { kind: 'account' }, used_percent: 53, resets_at: Math.floor(Date.now() / 1000) + 158400 },
            { label: 'Weekly · Fable', scope: { kind: 'model', name: 'Fable' }, used_percent: 81, resets_at: Math.floor(Date.now() / 1000) + 158400 },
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
              scope: { kind: 'model', name: 'Gemini' },
              used_percent: 21,
              resets_at: Math.floor(Date.now() / 1000) + 316800,
            },
            {
              label: 'Gemini · 5h',
              scope: { kind: 'model', name: 'Gemini' },
              used_percent: 1,
              resets_at: Math.floor(Date.now() / 1000) + 18000,
            },
            {
              label: 'Claude/GPT · Weekly',
              scope: { kind: 'model', name: 'Claude/GPT' },
              used_percent: 0,
              resets_at: Math.floor(Date.now() / 1000) + 604800,
            },
            {
              label: 'Claude/GPT · 5h',
              scope: { kind: 'model', name: 'Claude/GPT' },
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

  async connectOpenRouter(): Promise<void> {
    // No-op in browser mock
  },

  async deleteAiProviderCredential(_provider: ProviderId): Promise<void> {
    // No credential store exists in the browser preview.
  },

  async openAiAccount(): Promise<void> {
    throw new Error('The browser preview cannot open Terminal.');
  },

  async aiAccountCommand(provider: ProviderId, accountId: string | null): Promise<string> {
    const program = provider === 'codex' ? 'codex' : 'claude';
    if (!accountId) return program;
    return `env ${program === 'codex' ? 'CODEX_HOME' : 'CLAUDE_CONFIG_DIR'}='/Users/mock/.${program}-work' ${program}`;
  },
};
