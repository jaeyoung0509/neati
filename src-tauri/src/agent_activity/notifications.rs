//! Tells the person about an agent that seems to have stopped working.
//!
//! What an agent says itself, that it waits or finished, is
//! [`crate::services::agent_waits`]'s.

use crate::models::{AgentActivitySnapshot, AgentActivityStatus, AgentNotificationPreferences};
use std::collections::HashSet;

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

/// The advisories `snapshot` calls for, as (title, body), each session once.
pub fn process_advisories(
    snapshot: &AgentActivitySnapshot,
    prefs: &AgentNotificationPreferences,
    filter: &mut NotificationFilter,
) -> Vec<(String, String)> {
    snapshot
        .projects
        .iter()
        .flat_map(|project| {
            let name = project.identity.display_name.as_str();
            project.sessions.iter().map(move |session| (session, name))
        })
        .chain(
            snapshot
                .unassigned_sessions
                .iter()
                .map(|session| (session, "an unassigned project")),
        )
        .filter(|(session, _)| session.status == AgentActivityStatus::PossiblyInactive)
        .filter(|(session, _)| filter.first_time(&session.id))
        .map(|(session, project_name)| {
            let project = if prefs.hide_project_basename {
                "an active project"
            } else {
                project_name
            };
            (
                session.tool_name.clone(),
                format!("Possibly inactive in {project}."),
            )
        })
        .collect()
}

/// Whether the person asked for these advisories.
pub fn wants_process_advisories(prefs: &AgentNotificationPreferences) -> bool {
    prefs.enabled && prefs.notify_on_possibly_inactive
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
