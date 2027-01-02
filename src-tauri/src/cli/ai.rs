//! `neati ai`: the AI tool usage the app shows, derived data only.
//!
//! Provider secrets stay where the app keeps them; the snapshot carries
//! percentages, token counts and status text, never a credential.

use super::text::say;
use std::sync::Arc;

use serde::Serialize;

use crate::models::{
    AiProviderUsage, AiUsageSnapshot, ProviderId, UsageCollectionStatus, UsageSupport, UsageWindow,
};
use crate::services::account_launch::OpenAccounts;
use crate::services::insights::InsightQueries;
use crate::services::ports::{Activity, ActivityPort};

use super::output::{print_json, Progress};

#[derive(Serialize)]
struct AiReport {
    #[serde(flatten)]
    snapshot: AiUsageSnapshot,
}

pub fn ai(
    insights: &dyn InsightQueries,
    progress: Arc<Progress>,
    refresh: bool,
    json: bool,
) -> Result<i32, String> {
    progress.report(Activity::Checking {
        source: "AI tools".to_string(),
    });
    let snapshot = tauri::async_runtime::block_on(insights.ai_usage(refresh, progress.clone()));
    progress.clear();
    let snapshot = snapshot?;
    if json {
        print_json("ai", AiReport { snapshot })?;
        return Ok(0);
    }
    for line in lines(&snapshot) {
        say!("{line}");
    }
    Ok(0)
}

/// Starts the tool in this terminal as one account. On success this process
/// becomes the tool and never returns.
pub fn open(
    accounts: &dyn OpenAccounts,
    tool: ProviderId,
    account: Option<&str>,
    arguments: &[String],
) -> Result<i32, String> {
    let account = accounts.command(tool, account)?;
    let mut command = std::process::Command::new(account.program);
    command.args(arguments);
    if let Some(folder) = &account.folder {
        command.env(account.variable, folder);
    }
    #[cfg(unix)]
    let error = std::os::unix::process::CommandExt::exec(&mut command);
    #[cfg(not(unix))]
    let error = match command.status() {
        Ok(status) => return Ok(status.code().unwrap_or(1)),
        Err(error) => error,
    };
    Err(format!("{} could not be started: {error}", account.program))
}

/// The text answer: each tool's default account, then its extra accounts
/// (#579) under the names the app shows.
fn lines(snapshot: &AiUsageSnapshot) -> Vec<String> {
    let shown: Vec<_> = snapshot
        .providers
        .iter()
        .filter(|provider| is_listed(provider))
        .collect();
    if shown.is_empty() {
        return vec![
            "No supported AI tool was found. Configure providers in neati (AI → Accounts).".into(),
        ];
    }
    let mut lines = Vec::new();
    for provider in shown {
        lines.push(format!("{} · {}", provider.name, state_label(provider)));
        push_windows(&mut lines, &provider.windows, &provider.status_message);
        if let Some(tokens) = provider.summary.last_7d_tokens {
            lines.push(format!("  {:<18} {tokens} tokens", "last 7 days"));
        }
        if let Some(cost) = provider.summary.local_cost_usd {
            lines.push(format!("  {:<18} ${cost:.2} (local estimate)", "spend"));
        }
        for account in &provider.accounts {
            lines.push(format!("{} · {}", provider.name, account.label));
            push_windows(&mut lines, &account.windows, &account.status_message);
        }
    }
    lines
}

/// A tool that is there, or that has an account of its own to show. One that
/// could not be read is listed too, so that its failure is seen.
pub(super) fn is_listed(provider: &AiProviderUsage) -> bool {
    provider.installed
        || provider.connected
        || !provider.accounts.is_empty()
        || state_label(provider) == NOT_READ
}

/// Less than all of a limit never reads as all of it: `most` is the last
/// number before 100 that is printed.
pub(super) fn used_percent(window: &UsageWindow, most: f64) -> f64 {
    let used = window.used_percent.clamp(0.0, 100.0);
    if used < 100.0 {
        used.min(most)
    } else {
        used
    }
}

/// The measured windows, or why there are none.
fn push_windows(lines: &mut Vec<String>, windows: &[UsageWindow], status_message: &str) {
    if windows.is_empty() && !status_message.is_empty() {
        lines.push(format!("  {status_message}"));
    }
    for window in windows {
        lines.push(format!(
            "  {:<18} {:>5.1}% used",
            window.label,
            used_percent(window, 99.9)
        ));
    }
}

const NOT_READ: &str = "not read";

/// Where a tool's numbers come from, or why there are none this time.
pub(super) fn state_label(provider: &AiProviderUsage) -> &'static str {
    use UsageCollectionStatus::*;
    match (&provider.collection_status, &provider.support) {
        (Some(SignedOut), _) => "signed out",
        (Some(NotInstalled), _) => "not installed",
        // Billed by use: there is no plan whose limits could be shown.
        (Some(UnsupportedAccount), _) => "no plan limits",
        (Some(Unavailable | Timeout | ProtocolError), _) => NOT_READ,
        (Some(Fresh) | None, UsageSupport::Live) => "live",
        (Some(Fresh) | None, UsageSupport::Local) => "local logs",
        (Some(Fresh) | None, UsageSupport::Manual) => "manual",
    }
}

#[cfg(test)]
pub(super) mod fixtures {
    use crate::ai_providers::support::base_provider;
    use crate::models::{
        AiAccountUsage, AiUsageSnapshot, LimitScope, ProviderId, UsageCollectionStatus,
        UsageSupport, UsageWindow,
    };

    /// Claude Code with its default account and two more, one signed out.
    pub(in crate::cli) fn three_accounts() -> AiUsageSnapshot {
        let window = |used_percent| UsageWindow {
            label: "5h".into(),
            scope: LimitScope::Account,
            used_percent,
            resets_at: None,
        };
        let mut claude = base_provider(ProviderId::Claude, "Claude Code", "CLI");
        claude.installed = true;
        claude.connected = true;
        claude.windows = vec![window(36.0)];
        claude.accounts = vec![
            AiAccountUsage {
                id: "aaaa".into(),
                label: "Work".into(),
                connected: true,
                collection_status: None,
                status_message: "Live".into(),
                windows: vec![window(81.0)],
                subscription: None,
            },
            AiAccountUsage {
                id: "bbbb".into(),
                label: "Client".into(),
                connected: false,
                collection_status: Some(UsageCollectionStatus::SignedOut),
                status_message: "Signed out.".into(),
                windows: Vec::new(),
                subscription: None,
            },
        ];
        AiUsageSnapshot {
            providers: vec![claude],
            fetched_at: 1,
        }
    }

    /// The same, when the default account answered too late, as the service
    /// reports that.
    pub(in crate::cli) fn late_default_account() -> AiUsageSnapshot {
        let mut snapshot = three_accounts();
        let claude = &mut snapshot.providers[0];
        claude.connected = false;
        claude.support = UsageSupport::Manual;
        claude.collection_status = Some(UsageCollectionStatus::Timeout);
        claude.status_message = "Collection timed out.".into();
        claude.windows.clear();
        snapshot
    }
}

#[cfg(test)]
mod tests {
    use super::fixtures::{late_default_account, three_accounts};
    use super::*;

    #[test]
    fn the_text_lists_every_account_under_its_label() {
        assert_eq!(
            lines(&three_accounts()),
            [
                "Claude Code · live",
                "  5h                  36.0% used",
                "Claude Code · Work",
                "  5h                  81.0% used",
                "Claude Code · Client",
                "  Signed out.",
            ]
        );
    }

    #[test]
    fn a_late_default_account_says_so_and_keeps_the_others() {
        assert_eq!(
            lines(&late_default_account())[..4],
            [
                "Claude Code · not read",
                "  Collection timed out.",
                "Claude Code · Work",
                "  5h                  81.0% used",
            ]
        );
    }

    #[test]
    fn a_tool_that_could_not_be_read_is_listed_and_one_that_is_not_here_is_not() {
        let mut snapshot = late_default_account();
        let claude = &mut snapshot.providers[0];
        claude.accounts.clear();
        claude.installed = false;
        assert_eq!(
            lines(&snapshot),
            ["Claude Code · not read", "  Collection timed out."]
        );
        for status in [
            UsageCollectionStatus::NotInstalled,
            UsageCollectionStatus::SignedOut,
        ] {
            snapshot.providers[0].collection_status = Some(status);
            assert!(lines(&snapshot)[0].starts_with("No supported AI tool"));
        }
    }

    #[test]
    fn a_nearly_spent_limit_does_not_read_as_spent() {
        let mut snapshot = three_accounts();
        for (used, printed) in [(99.97, " 99.9% used"), (100.0, "100.0% used")] {
            snapshot.providers[0].windows[0].used_percent = used;
            let line = &lines(&snapshot)[1];
            assert!(line.ends_with(printed), "{line}");
        }
    }

    #[test]
    fn json_keeps_the_provider_fields_and_adds_accounts() {
        let report = serde_json::to_value(AiReport {
            snapshot: three_accounts(),
        })
        .unwrap();
        let claude = &report["providers"][0];
        assert_eq!(claude["id"], "claude");
        assert_eq!(claude["windows"][0]["used_percent"], 36.0);
        assert_eq!(claude["windows"][0]["scope"]["kind"], "account");
        assert_eq!(claude["accounts"][0]["label"], "Work");
        assert_eq!(claude["accounts"][1]["collection_status"], "signed_out");
        assert_eq!(claude["accounts"][1]["windows"], serde_json::json!([]));
    }
}
