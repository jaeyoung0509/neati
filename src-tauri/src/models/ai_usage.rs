use serde::{Deserialize, Serialize};

/// What a spent limit stops. The label is words for people; a rule about which
/// limit holds an account back reads this.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum LimitScope {
    /// Every use of the account's plan.
    Account,
    /// One model or model family; the rest of the plan still works.
    Model { name: String },
    /// Work paid with credits once a plan limit is spent. It stops nothing
    /// while the plan has room.
    Credits,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct UsageWindow {
    pub label: String,
    pub scope: LimitScope,
    pub used_percent: f64,
    #[serde(with = "crate::ipc_numeric::option_u64")]
    #[specta(type = Option<u64>)]
    pub resets_at: Option<u64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, specta::Type)]
pub struct UsageSummary {
    #[serde(with = "crate::ipc_numeric::option_u64")]
    #[specta(type = Option<u64>)]
    pub lifetime_tokens: Option<u64>,
    #[serde(with = "crate::ipc_numeric::option_u64")]
    #[specta(type = Option<u64>)]
    pub last_7d_tokens: Option<u64>,
    #[serde(with = "crate::ipc_numeric::option_u64")]
    #[specta(type = Option<u64>)]
    pub peak_daily_tokens: Option<u64>,
    #[serde(with = "crate::ipc_numeric::option_u64")]
    #[specta(type = Option<u64>)]
    pub current_streak_days: Option<u64>,
    #[serde(with = "crate::ipc_numeric::option_u64")]
    #[specta(type = Option<u64>)]
    pub local_sessions: Option<u64>,
    pub local_cost_usd: Option<f64>,
    pub usage_usd: Option<f64>,
    pub limit_remaining_usd: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum UsageSupport {
    Live,
    Local,
    Manual,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, specta::Type)]
pub enum ProviderId {
    #[serde(rename = "codex")]
    Codex,
    #[serde(rename = "claude")]
    Claude,
    #[serde(rename = "opencode")]
    OpenCode,
    #[serde(rename = "openrouter")]
    OpenRouter,
    #[serde(rename = "antigravity")]
    Antigravity,
    #[serde(rename = "cursor")]
    Cursor,
    #[serde(rename = "grok-build", alias = "grok")]
    GrokBuild,
    #[serde(rename = "xai-api")]
    XaiApi,
    #[serde(rename = "openai-api")]
    OpenAiApi,
    #[serde(rename = "anthropic-api")]
    AnthropicApi,
    #[serde(rename = "muse-code")]
    MuseCode,
    #[serde(rename = "meta-model-api")]
    MetaModelApi,
    #[serde(rename = "mistral-api")]
    MistralApi,
    #[serde(rename = "fireworks-api")]
    FireworksApi,
}

impl ProviderId {
    pub const ALL: &'static [ProviderId] = &[
        ProviderId::Codex,
        ProviderId::Claude,
        ProviderId::OpenCode,
        ProviderId::OpenRouter,
        ProviderId::Antigravity,
        ProviderId::Cursor,
        ProviderId::GrokBuild,
        ProviderId::XaiApi,
        ProviderId::OpenAiApi,
        ProviderId::AnthropicApi,
        ProviderId::MuseCode,
        ProviderId::MetaModelApi,
        ProviderId::MistralApi,
        ProviderId::FireworksApi,
    ];

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Codex => "codex",
            Self::Claude => "claude",
            Self::OpenCode => "opencode",
            Self::OpenRouter => "openrouter",
            Self::Antigravity => "antigravity",
            Self::Cursor => "cursor",
            Self::GrokBuild => "grok-build",
            Self::XaiApi => "xai-api",
            Self::OpenAiApi => "openai-api",
            Self::AnthropicApi => "anthropic-api",
            Self::MuseCode => "muse-code",
            Self::MetaModelApi => "meta-model-api",
            Self::MistralApi => "mistral-api",
            Self::FireworksApi => "fireworks-api",
        }
    }

    pub fn parse_legacy(s: &str) -> Option<Self> {
        match s.trim() {
            "codex" => Some(Self::Codex),
            "claude" => Some(Self::Claude),
            "opencode" => Some(Self::OpenCode),
            "openrouter" => Some(Self::OpenRouter),
            "antigravity" => Some(Self::Antigravity),
            "cursor" => Some(Self::Cursor),
            "grok" | "grok-build" => Some(Self::GrokBuild),
            "xai-api" => Some(Self::XaiApi),
            "openai-api" => Some(Self::OpenAiApi),
            "anthropic-api" => Some(Self::AnthropicApi),
            "muse-code" => Some(Self::MuseCode),
            "meta-model-api" => Some(Self::MetaModelApi),
            "mistral-api" => Some(Self::MistralApi),
            "fireworks-api" => Some(Self::FireworksApi),
            _ => None,
        }
    }
}

impl std::fmt::Display for ProviderId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.as_str())
    }
}

impl std::str::FromStr for ProviderId {
    type Err = UnknownProviderError;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse_legacy(s).ok_or_else(|| UnknownProviderError(s.to_string()))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnknownProviderError(pub String);

impl std::fmt::Display for UnknownProviderError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Unknown AI provider ID: '{}'", self.0)
    }
}

impl std::error::Error for UnknownProviderError {}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum UsageCollectionStatus {
    Fresh,
    SignedOut,
    Unavailable,
    Timeout,
    ProtocolError,
    NotInstalled,
    UnsupportedAccount,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct AiProviderUsage {
    pub id: ProviderId,
    pub name: String,
    pub installed: bool,
    pub connected: bool,
    pub auth_label: String,
    pub status_message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub collection_status: Option<UsageCollectionStatus>,
    pub support: UsageSupport,
    pub windows: Vec<UsageWindow>,
    pub summary: UsageSummary,
    pub action_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model_vendor: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model_identity: Option<String>,
    /// Plan facts beyond the usage windows (#533): whether work continues on
    /// credits after a window is spent, and the free limit resets on hand.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subscription: Option<SubscriptionStatus>,
    /// The extra accounts of this tool the person added in Settings (#579),
    /// in settings order. Every field above is the default account.
    #[serde(default)]
    pub accounts: Vec<AiAccountUsage>,
}

/// Usage of one extra account: a profile folder the person confirmed for a
/// tool that reports usage per account.
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct AiAccountUsage {
    /// Stable for the profile folder, and not the folder itself.
    pub id: String,
    /// The person's name for the account, or one derived from the folder
    /// name. Never read from the account.
    pub label: String,
    pub connected: bool,
    pub collection_status: Option<UsageCollectionStatus>,
    pub status_message: String,
    /// Empty unless the account answered.
    pub windows: Vec<UsageWindow>,
    pub subscription: Option<SubscriptionStatus>,
}

/// What a subscription allows beyond its usage windows, as the provider
/// reports it. Nothing here is inferred from a percentage.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, specta::Type)]
pub struct SubscriptionStatus {
    /// A readable plan name such as `Business` or `Plus`, when known.
    pub plan_label: Option<String>,
    /// A usage window is spent, but the provider still allows ordinary use
    /// because the account has credits.
    pub continues_on_credits: bool,
    /// Free limit resets the person can redeem in the provider's own client.
    pub reset_credits: Vec<ResetCredit>,
}

/// One redeemable limit reset. neati only reports it; redeeming happens in
/// the provider's client.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, specta::Type)]
pub struct ResetCredit {
    pub title: String,
    #[serde(with = "crate::ipc_numeric::option_u64")]
    #[specta(type = Option<u64>)]
    pub expires_at: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct AiUsageSnapshot {
    pub providers: Vec<AiProviderUsage>,
    #[serde(with = "crate::ipc_numeric::u64")]
    #[specta(type = u64)]
    pub fetched_at: u64,
}

impl AiUsageSnapshot {
    pub fn is_fresh_at(&self, now: u64, ttl_secs: u64) -> bool {
        now.saturating_sub(self.fetched_at) < ttl_secs
    }
}

#[cfg(test)]
mod tests {
    use super::{
        AiAccountUsage, AiUsageSnapshot, LimitScope, ResetCredit, SubscriptionStatus, UsageWindow,
    };

    #[test]
    fn a_limit_says_what_it_stops_apart_from_its_words() {
        let as_json = |scope: LimitScope| serde_json::to_value(scope).unwrap();
        assert_eq!(
            as_json(LimitScope::Account),
            serde_json::json!({"kind": "account"})
        );
        assert_eq!(
            as_json(LimitScope::Model {
                name: "Fable".into()
            }),
            serde_json::json!({"kind": "model", "name": "Fable"})
        );
        assert_eq!(
            as_json(LimitScope::Credits),
            serde_json::json!({"kind": "credits"})
        );
    }

    #[test]
    fn account_reset_times_cross_ipc_through_the_guarded_adapter() {
        const LARGEST_SAFE: u64 = (1 << 53) - 1;
        let account = |resets_at, expires_at| AiAccountUsage {
            id: "0123456789abcdef".into(),
            label: "Work".into(),
            connected: true,
            collection_status: None,
            status_message: String::new(),
            windows: vec![UsageWindow {
                label: "5h".into(),
                scope: LimitScope::Account,
                used_percent: 1.0,
                resets_at,
            }],
            subscription: Some(SubscriptionStatus {
                reset_credits: vec![ResetCredit {
                    title: "Limit reset".into(),
                    expires_at,
                }],
                ..SubscriptionStatus::default()
            }),
        };
        let value = serde_json::to_value(account(Some(LARGEST_SAFE), Some(LARGEST_SAFE))).unwrap();
        assert_eq!(value["windows"][0]["resets_at"], LARGEST_SAFE);
        assert_eq!(
            value["subscription"]["reset_credits"][0]["expires_at"],
            LARGEST_SAFE
        );
        assert!(value["collection_status"].is_null());
        assert!(serde_json::to_value(account(Some(LARGEST_SAFE + 1), None)).is_err());
        assert!(serde_json::to_value(account(None, Some(LARGEST_SAFE + 1))).is_err());
    }

    #[test]
    fn snapshot_freshness_honors_ttl_boundary_and_clock_skew() {
        let snapshot = AiUsageSnapshot {
            providers: vec![],
            fetched_at: 100,
        };
        assert!(snapshot.is_fresh_at(159, 60));
        assert!(!snapshot.is_fresh_at(160, 60));
        assert!(snapshot.is_fresh_at(90, 60));
    }
}
