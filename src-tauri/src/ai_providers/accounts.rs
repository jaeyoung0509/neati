//! Usage by account (#579).
//!
//! Someone with several Claude Code or Codex accounts keeps one configuration
//! folder per account and confirms the extra ones in Settings
//! ([`AiToolProfile`]). Each of those tools answers for the account whose
//! folder it is pointed at, so neati asks the same official CLI once per
//! folder. It never opens anything inside a folder itself.
//!
//! This module decides *which* accounts a collection asks and how an answer
//! becomes an [`AiAccountUsage`]; the adapters own how a tool is asked, and
//! [`super::ProviderCollectionService`] owns when.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use neati_platform::PlatformEnvironment;

use crate::models::{
    sanitize_profile_label, AiAccountUsage, AiProfileTool, AiProviderUsage, AiToolProfile,
    AiUsageSnapshot, NeatiSettings, ProviderId, UsageCollectionStatus,
};
use crate::signatures::profiles::{validate_profile, ProfileRefusal, MAX_AI_TOOL_PROFILES};

/// The provider that reports usage per account for `tool`, when there is one.
fn account_provider(tool: AiProfileTool) -> Option<ProviderId> {
    match tool {
        AiProfileTool::Claude => Some(ProviderId::Claude),
        AiProfileTool::Codex => Some(ProviderId::Codex),
        AiProfileTool::Gemini | AiProfileTool::Opencode | AiProfileTool::Cursor => None,
    }
}

/// Which extra account something is about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountIdentity {
    pub provider: ProviderId,
    pub id: String,
    pub label: String,
}

/// The extra accounts the saved profiles name, once each, in settings order.
pub fn identities(profiles: &[AiToolProfile]) -> Vec<AccountIdentity> {
    accounts(profiles)
        .into_iter()
        .map(|(identity, _)| identity)
        .collect()
}

fn accounts(profiles: &[AiToolProfile]) -> Vec<(AccountIdentity, &AiToolProfile)> {
    let mut found: Vec<(AccountIdentity, &AiToolProfile)> = Vec::new();
    for profile in profiles.iter().take(MAX_AI_TOOL_PROFILES) {
        let Some(provider) = account_provider(profile.tool) else {
            continue;
        };
        let identity = AccountIdentity {
            provider,
            id: account_id(profile),
            label: account_label(profile),
        };
        if !found
            .iter()
            .any(|(seen, _)| seen.provider == provider && seen.id == identity.id)
        {
            found.push((identity, profile));
        }
    }
    found
}

/// The checked folder of the extra account `account` names, by id or label.
pub fn folder_of(
    settings: &NeatiSettings,
    environment: &PlatformEnvironment,
    provider: ProviderId,
    account: &str,
) -> Result<PathBuf, String> {
    let mut named = accounts(&settings.ai_tool_profiles)
        .into_iter()
        .filter(|(identity, _)| {
            identity.provider == provider
                && (identity.id == account
                    || identity.label.to_lowercase() == account.to_lowercase())
        });
    let (_, profile) = named
        .next()
        .ok_or_else(|| format!("There is no account named {account} for this tool."))?;
    if named.next().is_some() {
        return Err(format!(
            "More than one account is named {account}. Rename one in Settings."
        ));
    }
    validate_profile(profile, environment).map_err(|refusal| refusal.to_string())
}

/// A short hash of the folder, so an account keeps its identity across
/// renames and restarts without its path leaving the settings.
fn account_id(profile: &AiToolProfile) -> String {
    // Rebuilt from components: a trailing slash is the same folder.
    let folder: PathBuf = Path::new(profile.path.trim()).components().collect();
    crate::hash::sha256_hex(folder.to_string_lossy().as_bytes())[..16].to_string()
}

/// The person's label, or a name from the folder: `.claude-work` is `Work`.
fn account_label(profile: &AiToolProfile) -> String {
    if let Some(label) = profile.label.as_deref().and_then(sanitize_profile_label) {
        return label;
    }
    let folder = Path::new(profile.path.trim())
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    // A folder named after an email address must not put the address on screen.
    let name = folder.split('@').next().unwrap_or_default();
    distinctive_part(name, profile.tool)
        .as_deref()
        .and_then(sanitize_profile_label)
        .or_else(|| sanitize_profile_label(name))
        .unwrap_or_else(|| profile.tool.display_name().to_string())
}

/// What a folder name says beyond the tool's own name, readable as a label.
fn distinctive_part(name: &str, tool: AiProfileTool) -> Option<String> {
    const SEPARATORS: [char; 3] = ['-', '_', '.'];
    let name = name.trim_start_matches('.');
    let tool_name = tool.default_dir_name().trim_start_matches('.');
    if !name.get(..tool_name.len())?.eq_ignore_ascii_case(tool_name) {
        return None;
    }
    let rest = name
        .get(tool_name.len()..)?
        .strip_prefix(SEPARATORS)?
        .replace(SEPARATORS, " ");
    let mut rest = rest.trim().chars();
    let first = rest.next()?;
    Some(first.to_uppercase().chain(rest).collect())
}

/// One extra account a collection asks about.
#[derive(Clone)]
pub struct AccountRequest {
    pub identity: AccountIdentity,
    profile: AiToolProfile,
    environment: Arc<PlatformEnvironment>,
}

impl AccountRequest {
    /// The profile folder, checked again right before it is used: a folder
    /// that was fine when it was saved may since be gone or be a link.
    pub fn validated_folder(&self) -> Result<PathBuf, ProfileRefusal> {
        validate_profile(&self.profile, &self.environment)
    }

    /// The account row for what the adapter answered. Only a connected
    /// account carries windows.
    pub fn answered(&self, usage: AiProviderUsage) -> AiAccountUsage {
        let status_message = match usage.collection_status {
            // The tool's own message names the command for the default
            // account, which would sign in the wrong one.
            Some(UsageCollectionStatus::SignedOut) => format!(
                "Signed out. Sign in to {} with this profile folder, then refresh.",
                self.profile.tool.display_name()
            ),
            _ => usage.status_message,
        };
        let (windows, subscription) = if usage.connected {
            (usage.windows, usage.subscription)
        } else {
            (Vec::new(), None)
        };
        AiAccountUsage {
            id: self.identity.id.clone(),
            label: self.identity.label.clone(),
            connected: usage.connected,
            collection_status: usage.collection_status,
            status_message,
            windows,
            subscription,
        }
    }

    /// The account row when nothing could be asked.
    pub fn unavailable(&self, reason: String) -> AiAccountUsage {
        AiAccountUsage {
            id: self.identity.id.clone(),
            label: self.identity.label.clone(),
            connected: false,
            collection_status: Some(UsageCollectionStatus::Unavailable),
            status_message: reason,
            windows: Vec::new(),
            subscription: None,
        }
    }
}

/// What one usage collection asks: the selected providers in order, and the
/// extra accounts of those providers.
#[derive(Clone, Default)]
pub struct UsageRequest {
    pub providers: Vec<ProviderId>,
    pub accounts: Vec<AccountRequest>,
}

impl UsageRequest {
    /// The default account of each provider and nothing else.
    pub fn default_accounts(providers: Vec<ProviderId>) -> Self {
        Self {
            providers,
            accounts: Vec::new(),
        }
    }

    pub fn from_settings(settings: &NeatiSettings, environment: &Arc<PlatformEnvironment>) -> Self {
        let providers = settings.ai_accounts_quota_providers.clone();
        let accounts = accounts(&settings.ai_tool_profiles)
            .into_iter()
            .filter(|(identity, _)| providers.contains(&identity.provider))
            .map(|(identity, profile)| AccountRequest {
                identity,
                profile: profile.clone(),
                environment: environment.clone(),
            })
            .collect();
        Self {
            providers,
            accounts,
        }
    }

    pub fn accounts_of(&self, provider: ProviderId) -> impl Iterator<Item = &AccountRequest> {
        self.accounts
            .iter()
            .filter(move |account| account.identity.provider == provider)
    }

    /// Whether `snapshot` answers exactly this request: the same providers in
    /// order, each with the same accounts under the same labels.
    pub fn is_answered_by(&self, snapshot: &AiUsageSnapshot) -> bool {
        snapshot.providers.len() == self.providers.len()
            && snapshot
                .providers
                .iter()
                .zip(&self.providers)
                .all(|(provider, selected)| {
                    provider.id == *selected
                        && provider
                            .accounts
                            .iter()
                            .map(|account| (&account.id, &account.label))
                            .eq(self
                                .accounts_of(*selected)
                                .map(|account| (&account.identity.id, &account.identity.label)))
                })
    }

    /// The accounts' part of the single-flight key. Labels are part of the
    /// answer, so they are part of the question; both are hashed.
    pub fn accounts_key(&self) -> String {
        let mut question = String::new();
        for AccountRequest { identity, .. } in &self.accounts {
            question.push_str(identity.provider.as_str());
            question.push('\0');
            question.push_str(&identity.id);
            question.push('\0');
            question.push_str(&identity.label);
            question.push('\0');
        }
        format!(
            "|accounts:{}",
            &crate::hash::sha256_hex(question.as_bytes())[..16]
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profile(tool: AiProfileTool, path: &str, label: Option<&str>) -> AiToolProfile {
        AiToolProfile {
            tool,
            path: path.into(),
            label: label.map(String::from),
        }
    }

    fn derived(tool: AiProfileTool, folder: &str) -> String {
        account_label(&profile(tool, &format!("/Users/person/{folder}"), None))
    }

    #[test]
    fn a_label_is_derived_from_what_the_folder_name_adds() {
        use AiProfileTool::{Claude, Codex};
        for (tool, folder, label) in [
            (Claude, ".claude-work", "Work"),
            (Claude, "claude_client", "Client"),
            (Claude, ".claude.side-job", "Side job"),
            (Claude, ".Claude-Work", "Work"),
            (Codex, ".codex-personal", "Personal"),
            // Nothing beyond the tool's name, or another name altogether.
            (Claude, "claude", "claude"),
            (Claude, ".claude-", ".claude-"),
            (Claude, "claudette", "claudette"),
            (Codex, ".claude-work", ".claude-work"),
            (Claude, "업무", "업무"),
            // Bounded and printable like a chosen label.
            (
                Claude,
                ".claude-abcdefghijklmnopqrstuvwxyz",
                "Abcdefghijklmnopqrstuvwx",
            ),
            (Claude, ".claude-a\u{1b}b", "Ab"),
        ] {
            assert_eq!(derived(tool, folder), label, "{folder}");
        }
    }

    #[test]
    fn a_derived_label_never_shows_an_email_address() {
        assert_eq!(
            derived(AiProfileTool::Claude, ".claude-kim@example.com"),
            "Kim"
        );
        assert_eq!(
            derived(AiProfileTool::Codex, "kim@example.com"),
            "kim",
            "the fallback is cut as well"
        );
        assert_eq!(derived(AiProfileTool::Codex, "@example.com"), "Codex");
    }

    #[test]
    fn a_chosen_label_wins_and_an_empty_one_does_not() {
        let path = "/Users/person/.claude-work";
        let label = |chosen| account_label(&profile(AiProfileTool::Claude, path, Some(chosen)));
        assert_eq!(label(" Acme "), "Acme");
        assert_eq!(label(" \u{7} "), "Work");
    }

    #[test]
    fn an_id_follows_the_folder_and_nothing_else() {
        let id = |path: &str, label| account_id(&profile(AiProfileTool::Claude, path, label));
        let work = id("/Users/person/.claude-work", None);
        // Pinned: the alert record and the interface key accounts by it.
        assert_eq!(
            work,
            crate::hash::sha256_hex(b"/Users/person/.claude-work")[..16]
        );
        assert_eq!(work, id("/Users/person/.claude-work/", Some("Acme")));
        assert_ne!(work, id("/Users/person/.claude-client", None));
        assert!(work.chars().all(|c| c.is_ascii_hexdigit()));
    }

    #[test]
    fn only_tools_with_usage_by_account_and_selected_providers_are_asked() {
        let settings = NeatiSettings {
            ai_accounts_quota_providers: vec![ProviderId::Claude, ProviderId::Cursor],
            ai_tool_profiles: vec![
                profile(AiProfileTool::Gemini, "/Users/person/.gemini-work", None),
                profile(AiProfileTool::Cursor, "/Users/person/.cursor-work", None),
                profile(AiProfileTool::Codex, "/Users/person/.codex-work", None),
                profile(AiProfileTool::Claude, "/Users/person/.claude-b", None),
                profile(AiProfileTool::Claude, "/Users/person/.claude-a", None),
                profile(AiProfileTool::Claude, "/Users/person/.claude-b/", None),
            ],
            ..NeatiSettings::default()
        };
        let environment = Arc::new(PlatformEnvironment::simulated(
            neati_platform::PathFlavor::Posix,
        ));
        let request = UsageRequest::from_settings(&settings, &environment);
        let labels: Vec<_> = request
            .accounts
            .iter()
            .map(|account| (account.identity.provider, account.identity.label.as_str()))
            .collect();
        // Settings order, one row per folder.
        assert_eq!(
            labels,
            [(ProviderId::Claude, "B"), (ProviderId::Claude, "A")]
        );
    }
}
