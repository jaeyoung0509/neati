//! What the window may know about a leftover agent process (#593).

use serde::{Deserialize, Serialize};

use crate::agent_leftovers::{Hold, StartedAs, StopOutcome};
use crate::services::agent_leftovers::{Leftover, StopReport};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum LeftoverKind {
    Command,
    ProbableMcpServer,
}

/// Why a leftover is shown but cannot be stopped here.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum LeftoverHold {
    AgentSession,
    SessionMayBeRunning,
    Terminal,
    Application,
    Protected,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct AgentLeftover {
    /// Stops exactly this leftover, once. `null` when it is held.
    pub id: Option<String>,
    /// For display only; nothing accepts it back.
    pub pid: u32,
    pub kind: LeftoverKind,
    pub name: String,
    pub runs: Option<String>,
    pub folder: Option<String>,
    #[serde(with = "crate::ipc_numeric::u64")]
    #[specta(type = u64)]
    pub started_at: u64,
    #[serde(with = "crate::ipc_numeric::u64")]
    #[specta(type = u64)]
    pub memory_bytes: u64,
    pub process_count: u32,
    pub hold: Option<LeftoverHold>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum LeftoverStopState {
    Stopped,
    AlreadyGone,
    /// It is no longer what was shown, so nothing was signalled.
    Changed,
    StillRunning,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct AgentLeftoverStop {
    pub pid: u32,
    pub state: LeftoverStopState,
    pub message: Option<String>,
}

impl From<Leftover> for AgentLeftover {
    fn from(item: Leftover) -> Self {
        Self {
            id: item.id,
            pid: item.pid,
            kind: match item.started_as {
                StartedAs::Command => LeftoverKind::Command,
                StartedAs::ProbableMcpServer => LeftoverKind::ProbableMcpServer,
            },
            name: item.name,
            runs: item.runs,
            folder: item.folder,
            started_at: item.started_at,
            memory_bytes: item.memory_bytes,
            process_count: u32::try_from(item.process_count).unwrap_or(u32::MAX),
            hold: item.hold.map(|hold| match hold {
                Hold::AgentSession => LeftoverHold::AgentSession,
                Hold::SessionMayBeRunning => LeftoverHold::SessionMayBeRunning,
                Hold::Terminal => LeftoverHold::Terminal,
                Hold::Application => LeftoverHold::Application,
                Hold::Protected => LeftoverHold::Protected,
            }),
        }
    }
}

impl From<StopReport> for AgentLeftoverStop {
    fn from(report: StopReport) -> Self {
        let (state, message) = match report.result {
            Ok(StopOutcome::Stopped) => (LeftoverStopState::Stopped, None),
            Ok(StopOutcome::AlreadyGone) => (LeftoverStopState::AlreadyGone, None),
            Ok(StopOutcome::Changed) => (LeftoverStopState::Changed, None),
            Ok(StopOutcome::StillRunning { remaining }) => (
                LeftoverStopState::StillRunning,
                Some(format!(
                    "{remaining} {} still running after it was asked to exit.",
                    if remaining == 1 {
                        "process is"
                    } else {
                        "processes are"
                    }
                )),
            ),
            Err(message) => (LeftoverStopState::Failed, Some(message)),
        };
        Self {
            pid: report.pid,
            state,
            message,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leftover_integers_beyond_javascript_precision_are_refused() {
        let too_big = crate::ipc_numeric::MAX_SAFE_INTEGER + 1;
        let leftover = |started_at, memory_bytes| AgentLeftover {
            id: None,
            pid: 1,
            kind: LeftoverKind::Command,
            name: "node".into(),
            runs: None,
            folder: None,
            started_at,
            memory_bytes,
            process_count: 1,
            hold: Some(LeftoverHold::Terminal),
        };
        assert!(serde_json::to_string(&leftover(1, 1)).is_ok());
        assert!(serde_json::to_string(&leftover(too_big, 1)).is_err());
        assert!(serde_json::to_string(&leftover(1, too_big)).is_err());
    }
}
