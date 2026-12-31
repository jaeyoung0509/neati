//! Native notifications adapted onto the Tauri notification plugin.

use tauri::plugin::PermissionState;
use tauri::AppHandle;
use tauri_plugin_notification::NotificationExt;

use crate::agent_activity::notifications::{
    process_advisories, wants_process_advisories, NotificationFilter,
};
use crate::models::{
    AgentActivitySnapshot, AgentNotificationPreferences, Recommendation, RecommendationKind,
};
use crate::services::desktop_notifications::DesktopNotifications;

/// Delivers notifications through the plugin registered by the desktop shell.
pub struct TauriNotifications {
    app: AppHandle,
}

impl TauriNotifications {
    pub fn new(app: AppHandle) -> Self {
        Self { app }
    }
}

impl DesktopNotifications for TauriNotifications {
    fn request_permission(&self) -> Result<(), String> {
        let notification = self.app.notification();
        if notification
            .permission_state()
            .map_err(|error| error.to_string())?
            == PermissionState::Prompt
        {
            notification
                .request_permission()
                .map_err(|error| error.to_string())?;
        }
        Ok(())
    }

    fn emit_recommendations(&self, recommendations: &[Recommendation]) -> Vec<String> {
        let eligible = recommendations
            .iter()
            .filter(|item| is_notification_kind(item.kind))
            .map(|item| (item.title.clone(), item.message.clone()))
            .collect::<Vec<_>>();
        if eligible.is_empty() {
            return Vec::new();
        }
        self.show_each(|| eligible)
    }

    fn emit_process_advisories(
        &self,
        snapshot: &AgentActivitySnapshot,
        preferences: &AgentNotificationPreferences,
        filter: &mut NotificationFilter,
    ) -> Vec<String> {
        if !wants_process_advisories(preferences) {
            return Vec::new();
        }
        self.show_each(|| process_advisories(snapshot, preferences, filter))
    }
}

impl TauriNotifications {
    /// Shows every message, returning one line per failure. `messages` runs
    /// only once notifications are allowed, so nothing is marked as announced
    /// while the system would have dropped it.
    fn show_each(&self, messages: impl FnOnce() -> Vec<(String, String)>) -> Vec<String> {
        let notification = self.app.notification();
        if notification.permission_state().ok() != Some(PermissionState::Granted) {
            return vec!["Notification permission is not granted".into()];
        }
        messages()
            .into_iter()
            .filter_map(|(title, body)| {
                notification
                    .builder()
                    .title(title)
                    .body(body)
                    .show()
                    .err()
                    .map(|error| format!("Native notification failed: {error}"))
            })
            .collect()
    }
}

fn is_notification_kind(kind: RecommendationKind) -> bool {
    matches!(
        kind,
        RecommendationKind::Battery
            | RecommendationKind::Memory
            | RecommendationKind::SessionCompleted
    )
}

/// What automatic Clean (#507) tells the person, through the same plugin.
pub struct TauriAutomaticCleanNotifier {
    app: AppHandle,
}

impl TauriAutomaticCleanNotifier {
    pub fn new(app: AppHandle) -> Self {
        Self { app }
    }
}

impl crate::automatic_clean::Notifier for TauriAutomaticCleanNotifier {
    fn notify(&self, title: &str, body: &str) {
        show_if_permitted(&self.app, "automatic-clean", title, body);
    }
}

/// What usage alerts (#536) tell the person, through the same plugin.
pub struct TauriUsageAlertNotifier {
    app: AppHandle,
}

impl TauriUsageAlertNotifier {
    pub fn new(app: AppHandle) -> Self {
        Self { app }
    }
}

impl crate::usage_alerts::Notifier for TauriUsageAlertNotifier {
    fn notify(&self, title: &str, body: &str) {
        show_if_permitted(&self.app, "usage-alerts", title, body);
    }
}

/// Shows one notification when the person has allowed them; otherwise says
/// nothing, because the setting that asked for it already asked for the
/// permission.
pub(super) fn show_if_permitted(app: &AppHandle, source: &str, title: &str, body: &str) {
    let notification = app.notification();
    if notification.permission_state().ok() != Some(PermissionState::Granted) {
        return;
    }
    if let Err(error) = notification.builder().title(title).body(body).show() {
        crate::diagnostics::log_error(source, &format!("Native notification failed: {error}"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_explicit_notification_kinds_are_eligible() {
        assert!(is_notification_kind(RecommendationKind::Battery));
        assert!(is_notification_kind(RecommendationKind::Memory));
        assert!(is_notification_kind(RecommendationKind::SessionCompleted));
        assert!(!is_notification_kind(RecommendationKind::DevelopmentPort));
        assert!(!is_notification_kind(RecommendationKind::CleanupReview));
        assert!(!is_notification_kind(RecommendationKind::OrphanProcess));
    }
}
