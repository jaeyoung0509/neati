//! An agent that waits for the person, as the window sees it (#613).

use crate::domain::agent_waits::WaitKind;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct AgentWait {
    /// Names this wait to the backend while it lasts.
    pub id: String,
    pub tool_id: String,
    pub tool_name: String,
    /// The project folder's name, and the worktree's when it is one.
    pub project: String,
    pub kind: WaitKind,
    #[serde(with = "crate::ipc_numeric::u64")]
    #[specta(type = u64)]
    pub since: u64,
}
