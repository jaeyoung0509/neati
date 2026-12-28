//! AI usage alerts (#536, owner direction 2026-11-29).
//!
//! A driving adapter, like Automatic Clean: a desktop-only timer that reads
//! the usage snapshot neati already holds in its cache and announces what
//! [`decide::due`] says is due. It never starts a provider collection and
//! never runs a provider CLI, so a check costs a lock and a comparison. The
//! alerts are only as current as the last time the person looked at their
//! usage; the reset notice is the exception, because a stated reset time
//! needs no new reading to pass.
//!
//! Off by default (`NeatiSettings.usage_alerts`). What was already said and
//! the windows last seen nearly used are kept in a small state file next to
//! the settings, written atomically and only when it changed.

pub mod decide;

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::models::AiUsageSnapshot;
use crate::services::SettingsAuthority;
use decide::{AlertState, UsageAlert};

/// Name of the state file in the app's configuration directory.
pub const STATE_FILE_NAME: &str = "usage-alerts.json";
/// A state file larger than this is not one neati wrote; it is ignored.
const MAX_STATE_FILE_BYTES: u64 = 256 * 1024;
/// How often the app checks. A check reads the setting and, while alerts are
/// off, does nothing else.
pub const CHECK_INTERVAL: Duration = Duration::from_secs(5 * 60);

/// The usage neati already collected. Implementations must not collect.
pub trait CachedUsage: Send + Sync {
    fn cached_usage(&self) -> Option<AiUsageSnapshot>;
}

impl CachedUsage for crate::services::AiService {
    fn cached_usage(&self) -> Option<AiUsageSnapshot> {
        self.cached_usage_snapshot()
    }
}

/// Where the person hears an alert.
pub trait Notifier: Send + Sync {
    fn notify(&self, title: &str, body: &str);
}

pub struct UsageAlerts {
    usage: Arc<dyn CachedUsage>,
    settings: Arc<SettingsAuthority>,
    notifier: Arc<dyn Notifier>,
    state_file: Option<PathBuf>,
    state: Mutex<AlertState>,
}

impl UsageAlerts {
    pub fn new(
        usage: Arc<dyn CachedUsage>,
        settings: Arc<SettingsAuthority>,
        notifier: Arc<dyn Notifier>,
        state_file: Option<PathBuf>,
    ) -> Self {
        let state = state_file.as_deref().map(load_state).unwrap_or_default();
        Self {
            usage,
            settings,
            notifier,
            state_file,
            state: Mutex::new(state),
        }
    }

    /// One check: announces the alerts due at `now` and returns them.
    pub fn tick(&self, now: u64) -> Vec<UsageAlert> {
        let Some(settings) = self
            .settings
            .snapshot()
            .ok()
            .filter(|settings| settings.usage_alerts)
        else {
            return Vec::new();
        };
        let accounts = crate::ai_providers::accounts::identities(&settings.ai_tool_profiles);
        let snapshot = self.usage.cached_usage();
        let decision = {
            // The state is a disposable record: a poisoned lock is recovered.
            let mut state = self
                .state
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            let known = state.clone().for_accounts(&accounts);
            let decision = decide::due(snapshot.as_ref(), &known, now);
            if decision.state != *state {
                *state = decision.state.clone();
                self.persist(&state);
            }
            decision
        };
        for alert in &decision.alerts {
            self.notifier.notify(&alert.title, &alert.body);
        }
        decision.alerts
    }

    fn persist(&self, state: &AlertState) {
        let Some(path) = &self.state_file else {
            return;
        };
        let written = serde_json::to_vec_pretty(state)
            .map_err(|error| error.to_string())
            .and_then(|bytes| {
                neati_platform::file_ops::atomic_write(path, &bytes)
                    .map_err(|error| error.to_string())
            });
        if let Err(error) = written {
            crate::diagnostics::log_error(
                "usage-alerts",
                &format!("The usage alert record could not be saved: {error}"),
            );
        }
    }
}

/// The saved state, or an empty one when the file is missing, oversized or
/// unreadable. An empty state can only repeat an alert, never lose a setting.
fn load_state(path: &std::path::Path) -> AlertState {
    // A link is not a file neati wrote, so it is not followed.
    let small = std::fs::symlink_metadata(path)
        .map(|metadata| metadata.is_file() && metadata.len() <= MAX_STATE_FILE_BYTES)
        .unwrap_or(false);
    if !small {
        return AlertState::default();
    }
    std::fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice::<AlertState>(&bytes).ok())
        .map(AlertState::sanitize)
        .unwrap_or_default()
}

/// Starts the app's periodic check. Only the desktop app calls this; the CLI
/// never schedules anything.
pub fn spawn(alerts: Arc<UsageAlerts>) {
    tauri::async_runtime::spawn(async move {
        loop {
            tokio::time::sleep(CHECK_INTERVAL).await;
            let alerts = alerts.clone();
            // The check may write the small state file.
            let _ = tauri::async_runtime::spawn_blocking(move || {
                alerts.tick(neati_platform::unix_timestamp());
            })
            .await;
        }
    });
}

#[cfg(test)]
mod tests;
