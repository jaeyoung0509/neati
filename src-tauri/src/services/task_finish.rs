//! Finishing a task: one review of what an agent's worktree left behind, and
//! one confirmation that acts on exactly that (#591).
//!
//! The use case only composes. Stopping goes through the leftover port,
//! copying through the session port and removing through the worktree
//! service, each with its own fresh checks. The order is stop, keep, remove,
//! so nothing is removed after an earlier step failed. Conversations are
//! never deleted here, and neither is the branch.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use uuid::Uuid;

use crate::agent_sessions::SessionCancel;
use crate::models::{
    AgentLeftoverStop, KeptCopyState, LeftoverStopState, TaskFinishChoice, TaskFinishOutcome,
    TaskFinishPreview,
};
use crate::services::agent_leftovers::LeftoverProcesses;
use crate::services::agent_sessions::ports::{KeepSessions, SessionLibrary};
use crate::services::held::{expired, Held, HELD_TTL};
use crate::services::ports::PortFuture;
use crate::services::WorktreeService;
use crate::worktrees::WorktreeRecord;

/// The worktree side of a finish.
pub trait TaskWorktrees: Send + Sync {
    fn record(&self, scan_id: &str, id: &str) -> Result<WorktreeRecord, String>;
    /// Why the folder could not go even with nothing running inside it.
    fn blocked(&self, record: WorktreeRecord) -> PortFuture<'_, Result<Option<String>, String>>;
    fn remove(&self, record: WorktreeRecord) -> PortFuture<'_, Result<u64, String>>;
}

impl TaskWorktrees for WorktreeService {
    fn record(&self, scan_id: &str, id: &str) -> Result<WorktreeRecord, String> {
        WorktreeService::record(self, scan_id, id)
    }
    fn blocked(&self, record: WorktreeRecord) -> PortFuture<'_, Result<Option<String>, String>> {
        Box::pin(self.blocked_without_processes(record))
    }
    fn remove(&self, record: WorktreeRecord) -> PortFuture<'_, Result<u64, String>> {
        Box::pin(self.remove_confirmed(record))
    }
}

/// The exact units one confirmation names.
#[derive(Debug, Clone)]
struct Approved {
    record: WorktreeRecord,
    leftovers: Vec<String>,
    sessions: Vec<String>,
    folder_stays: bool,
}

pub struct TaskFinish {
    worktrees: Arc<dyn TaskWorktrees>,
    leftovers: Arc<dyn LeftoverProcesses>,
    sessions: Arc<dyn SessionLibrary>,
    copies: Arc<dyn KeepSessions>,
    reviews: Held<Approved>,
}

impl TaskFinish {
    pub fn new(
        worktrees: Arc<dyn TaskWorktrees>,
        leftovers: Arc<dyn LeftoverProcesses>,
        sessions: Arc<dyn SessionLibrary>,
        copies: Arc<dyn KeepSessions>,
    ) -> Self {
        Self {
            worktrees,
            leftovers,
            sessions,
            copies,
            reviews: Held::new(HELD_TTL),
        }
    }

    /// What finishing the worktree `worktree_id` of scan `scan_id` would do.
    pub async fn review(
        &self,
        scan_id: &str,
        worktree_id: &str,
    ) -> Result<TaskFinishPreview, String> {
        let record = self.worktrees.record(scan_id, worktree_id)?;
        let inside = self.leftovers.inside(record.path.clone()).await?;
        let blocked = self.worktrees.blocked(record.clone()).await?;
        let folder_stays = match inside.others {
            0 => blocked,
            1 => Some("Another program is working in it.".to_string()),
            count => Some(format!("{count} other programs are working in it.")),
        };
        let inventory = self.sessions.inventory(SessionCancel::new()).await?;
        let (kept, sessions): (Vec<_>, Vec<_>) = inventory
            .projects
            .into_iter()
            .filter(|project| {
                project
                    .cwd
                    .as_deref()
                    .is_some_and(|cwd| is_inside(cwd, &record.path))
            })
            .flat_map(|project| project.sessions)
            .partition(|session| session.kept == Some(KeptCopyState::Current));
        let leftovers: Vec<crate::models::AgentLeftover> =
            inside.leftovers.into_iter().map(Into::into).collect();
        let id = self.reviews.insert(Approved {
            record: record.clone(),
            leftovers: leftovers
                .iter()
                .filter_map(|leftover| leftover.id.clone())
                .collect(),
            sessions: sessions.iter().map(|session| session.key.clone()).collect(),
            folder_stays: folder_stays.is_some(),
        });
        Ok(TaskFinishPreview {
            id,
            worktree: record.item,
            leftovers,
            sessions,
            already_kept: u32::try_from(kept.len()).unwrap_or(u32::MAX),
            folder_stays,
        })
    }

    /// Does what the person left checked, for exactly the reviewed units.
    pub async fn finish(
        &self,
        id: Uuid,
        choice: TaskFinishChoice,
    ) -> Result<TaskFinishOutcome, String> {
        let approved = self.reviews.take(&id).ok_or_else(expired)?;
        let mut outcome = TaskFinishOutcome::default();
        if choice.stop_leftovers && !approved.leftovers.is_empty() {
            outcome.stopped = self
                .leftovers
                .stop(approved.leftovers)
                .await?
                .into_iter()
                .map(AgentLeftoverStop::from)
                .collect();
            if outcome.stopped.iter().any(|stop| !ended(stop.state)) {
                outcome.problem =
                    Some("A process did not stop, so nothing else was done.".to_string());
                return Ok(outcome);
            }
        }
        if choice.keep_sessions && !approved.sessions.is_empty() {
            match self
                .copies
                .keep(approved.sessions, SessionCancel::new())
                .await
            {
                Ok(kept) => {
                    let failed = !kept.failed.is_empty();
                    outcome.kept = Some(kept);
                    if failed {
                        outcome.problem = Some(
                            "A conversation could not be copied, so the folder was left alone."
                                .to_string(),
                        );
                        return Ok(outcome);
                    }
                }
                Err(message) => {
                    outcome.problem = Some(message);
                    return Ok(outcome);
                }
            }
        }
        if choice.remove_folder && !approved.folder_stays {
            match self.worktrees.remove(approved.record).await {
                Ok(bytes) => {
                    outcome.folder_removed = true;
                    outcome.removed_bytes = bytes;
                }
                Err(message) => outcome.problem = Some(message),
            }
        }
        Ok(outcome)
    }
}

fn ended(state: LeftoverStopState) -> bool {
    matches!(
        state,
        LeftoverStopState::Stopped | LeftoverStopState::AlreadyGone
    )
}

fn is_inside(cwd: &str, folder: &Path) -> bool {
    PathBuf::from(cwd).starts_with(folder)
}

#[cfg(test)]
mod tests;
