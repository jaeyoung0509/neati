//! Tells the person about an agent that seems to have stopped working.
//!
//! What an agent says itself, that it waits or finished, is
//! [`crate::services::agent_waits`]'s.

use crate::models::{AgentActivitySnapshot, AgentActivityStatus, AgentNotificationPreferences};
use std::collections::HashSet;
use tauri::plugin::PermissionState;
use tauri::AppHandle;
use tauri_plugin_notification::NotificationExt;

/// The sessions already announced.
#[derive(Debug, Default)]
pub struct NotificationFilter {
    announced: HashSet<String>,
}

impl NotificationFilter {
    fn first_time(&mut self, session_id: &str) -> bool {
        self.announced.insert(session_id.to_string())
    }
}

pub fn emit_process_advisories(
    app: &AppHandle,
    snapshot: &AgentActivitySnapshot,
    prefs: &AgentNotificationPreferences,
    filter: &mut NotificationFilter,
) -> Vec<String> {
    if !prefs.enabled || !prefs.notify_on_possibly_inactive {
        return Vec::new();
    }
    let notification = app.notification();
    if notification.permission_state().ok() != Some(PermissionState::Granted) {
        return vec!["Notification permission is not granted".to_string()];
    }
    snapshot
        .projects
        .iter()
        .flat_map(|project| {
            project.sessions.iter().filter_map(move |session| {
                (session.status == AgentActivityStatus::PossiblyInactive)
                    .then_some((session, project.identity.display_name.as_str()))
            })
        })
        .chain(snapshot.unassigned_sessions.iter().filter_map(|session| {
            (session.status == AgentActivityStatus::PossiblyInactive)
                .then_some((session, "an unassigned project"))
        }))
        .filter(|(session, _)| filter.first_time(&session.id))
        .filter_map(|(session, project_name)| {
            let project = if prefs.hide_project_basename {
                "an active project"
            } else {
                project_name
            };
            notification
                .builder()
                .title(&session.tool_name)
                .body(format!("Possibly inactive in {project}."))
                .show()
                .err()
                .map(|error| format!("Native notification failed: {error}"))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_session_is_announced_once() {
        let mut filter = NotificationFilter::default();
        assert!(filter.first_time("one"));
        assert!(!filter.first_time("one"));
        assert!(filter.first_time("two"));
    }
}
