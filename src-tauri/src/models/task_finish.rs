//! Finishing the task a worktree was made for (#591).

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::{
    AgentLeftover, AgentLeftoverStop, AgentSessionSummary, SessionKeepOutcome, WorktreeItem,
};

/// Everything around one worktree, held for one confirmed finish.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct TaskFinishPreview {
    pub id: Uuid,
    pub worktree: WorktreeItem,
    /// Processes its sessions left running, which a finish stops.
    pub leftovers: Vec<AgentLeftover>,
    /// Conversations held in it that have no current copy.
    pub sessions: Vec<AgentSessionSummary>,
    /// Conversations held in it that neati already keeps a current copy of.
    pub already_kept: u32,
    /// Why the folder stays, when it cannot be removed.
    pub folder_stays: Option<String>,
}

/// What the person left checked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct TaskFinishChoice {
    pub stop_leftovers: bool,
    pub keep_sessions: bool,
    pub remove_folder: bool,
}

/// What each step did. A step that fails ends the finish before the next one.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, specta::Type)]
pub struct TaskFinishOutcome {
    pub stopped: Vec<AgentLeftoverStop>,
    pub kept: Option<SessionKeepOutcome>,
    pub folder_removed: bool,
    /// The measured size of the removed folder, not a free-space delta.
    #[serde(with = "crate::ipc_numeric::u64")]
    #[specta(type = u64)]
    pub removed_bytes: u64,
    /// Why the finish ended early, or why the folder stayed.
    pub problem: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn removed_bytes_cross_ipc_within_the_javascript_safe_range() {
        let outcome = |removed_bytes| TaskFinishOutcome {
            removed_bytes,
            ..TaskFinishOutcome::default()
        };
        let max = crate::ipc_numeric::MAX_SAFE_INTEGER;
        assert!(serde_json::to_string(&outcome(max)).is_ok());
        assert!(serde_json::to_string(&outcome(max + 1)).is_err());
    }
}
