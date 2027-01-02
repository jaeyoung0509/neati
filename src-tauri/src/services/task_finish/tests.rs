//! Finishing a task through its ports, without a process or a repository.

use std::sync::Mutex;

use super::*;
use crate::agent_leftovers::{StartedAs, StopOutcome};
use crate::models::{
    AgentSessionInventory, AgentSessionProject, AgentSessionSummary, AgentSessionTool,
    ProjectFolderState, SessionExportOutcome, SessionImportOutcome, SessionKeepFailure,
    SessionKeepOutcome, SessionRemap, WorktreeItem, WorktreeState,
};
use crate::services::agent_leftovers::{Inside, Leftover, StopReport};
use crate::services::agent_sessions::ports::{BundleReview, ExportSelection, SessionSelection};

const FOLDER: &str = "/Users/me/app-task";

/// Every port of a finish, writing down what it was asked to do.
#[derive(Default)]
struct World {
    log: Mutex<Vec<String>>,
    others: usize,
    blocked: Option<String>,
    stop_fails: bool,
    keep_fails: bool,
    kept: Option<KeptCopyState>,
}

impl World {
    fn did(&self, what: impl Into<String>) {
        self.log.lock().unwrap().push(what.into());
    }
}

struct Port(Arc<World>);

fn ready<T: Send + 'static>(value: T) -> PortFuture<'static, T> {
    Box::pin(async move { value })
}

impl TaskWorktrees for Port {
    fn record(&self, scan_id: &str, _: &str) -> Result<WorktreeRecord, String> {
        if scan_id != "scan" {
            return Err("older scan".into());
        }
        Ok(WorktreeRecord {
            item: WorktreeItem {
                id: "worktree:1".into(),
                repository: "/Users/me/app".into(),
                path: FOLDER.into(),
                name: "app-task".into(),
                branch: Some("task".into()),
                head: "abc1234".into(),
                agent: None,
                allocated_bytes: 7,
                file_count: 1,
                measurement_complete: true,
                last_activity: None,
                state: WorktreeState::RecentlyActive,
                reason: None,
                ignored_files: Vec::new(),
                selected_by_default: false,
            },
            repository: "/Users/me/app".into(),
            path: FOLDER.into(),
            identity: None,
            only_here: Default::default(),
        })
    }
    fn blocked(&self, _: WorktreeRecord) -> PortFuture<'_, Result<Option<String>, String>> {
        ready(Ok(self.0.blocked.clone()))
    }
    fn remove(&self, record: WorktreeRecord) -> PortFuture<'_, Result<u64, String>> {
        self.0.did(format!("remove {}", record.path.display()));
        ready(Ok(7))
    }
}

impl LeftoverProcesses for Port {
    fn inside(&self, folder: PathBuf) -> PortFuture<'_, Result<Inside, String>> {
        assert_eq!(folder, PathBuf::from(FOLDER));
        ready(Ok(Inside {
            leftovers: vec![Leftover {
                id: Some("one".into()),
                pid: 10,
                started_as: StartedAs::Command,
                name: "node".into(),
                runs: Some("vite".into()),
                folder: Some("~/app-task".into()),
                started_at: 1,
                memory_bytes: 1,
                process_count: 1,
                hold: None,
            }],
            others: self.0.others,
        }))
    }
    fn list(&self) -> PortFuture<'_, Result<Vec<Leftover>, String>> {
        unreachable!("a finish looks at one folder")
    }
    fn stop(&self, ids: Vec<String>) -> PortFuture<'_, Result<Vec<StopReport>, String>> {
        self.0.did(format!("stop {}", ids.join(",")));
        let result = if self.0.stop_fails {
            StopOutcome::StillRunning { remaining: 1 }
        } else {
            StopOutcome::Stopped
        };
        ready(Ok(vec![StopReport {
            pid: 10,
            result: Ok(result),
        }]))
    }
}

impl SessionLibrary for Port {
    fn inventory(&self, _: SessionCancel) -> PortFuture<'_, Result<AgentSessionInventory, String>> {
        let project = |key: &str, cwd: &str, kept| AgentSessionProject {
            key: key.into(),
            cwd: Some(cwd.into()),
            display_name: key.into(),
            folder: ProjectFolderState::Present,
            total_bytes: 1,
            last_activity_at: None,
            sessions: vec![AgentSessionSummary {
                key: key.into(),
                tool: AgentSessionTool::Claude,
                session_id: key.into(),
                cwd: Some(cwd.into()),
                title: None,
                started_at: None,
                last_activity_at: None,
                dates_from_records: false,
                size_bytes: 1,
                file_count: 1,
                archived: false,
                issue: None,
                deleted_after: None,
                kept,
            }],
        };
        ready(Ok(AgentSessionInventory {
            observed_at: 1,
            projects: vec![
                project("here", FOLDER, self.0.kept),
                project(
                    "deeper",
                    "/Users/me/app-task/web",
                    Some(KeptCopyState::Older),
                ),
                project("beside", "/Users/me/app-task-2", None),
                project("main", "/Users/me/app", None),
            ],
            tools: vec![],
            kept_copies: vec![],
            truncated: false,
            cancelled: false,
            incomplete_reasons: vec![],
        }))
    }
    fn prepare_export(
        &self,
        _: SessionSelection,
        _: SessionCancel,
    ) -> PortFuture<'_, Result<ExportSelection, String>> {
        unreachable!()
    }
    fn export(
        &self,
        _: ExportSelection,
        _: PathBuf,
        _: crate::services::agent_sessions::ports::ExportConsent,
        _: SessionCancel,
    ) -> PortFuture<'_, Result<SessionExportOutcome, String>> {
        unreachable!()
    }
    fn open_bundle(
        &self,
        _: PathBuf,
        _: SessionCancel,
    ) -> PortFuture<'_, Result<BundleReview, String>> {
        unreachable!()
    }
    fn import(
        &self,
        _: BundleReview,
        _: Vec<SessionRemap>,
        _: SessionCancel,
    ) -> PortFuture<'_, Result<SessionImportOutcome, String>> {
        unreachable!()
    }
}

impl KeepSessions for Port {
    fn keep(
        &self,
        references: Vec<String>,
        _: SessionCancel,
    ) -> PortFuture<'_, Result<SessionKeepOutcome, String>> {
        self.0.did(format!("keep {}", references.join(",")));
        ready(Ok(SessionKeepOutcome {
            kept: 1,
            already_kept: 0,
            bytes: 1,
            failed: if self.0.keep_fails {
                vec![SessionKeepFailure {
                    key: "here".into(),
                    message: "disk full".into(),
                }]
            } else {
                vec![]
            },
        }))
    }
    fn copy_path(&self, _: &str) -> Result<PathBuf, String> {
        unreachable!()
    }
}

const ALL: TaskFinishChoice = TaskFinishChoice {
    stop_leftovers: true,
    keep_sessions: true,
    remove_folder: true,
};

fn finish(
    world: World,
    choice: TaskFinishChoice,
) -> (TaskFinishPreview, TaskFinishOutcome, Vec<String>) {
    let world = Arc::new(world);
    let port = || Arc::new(Port(world.clone()));
    let service = TaskFinish::new(port(), port(), port(), port());
    tauri::async_runtime::block_on(async {
        assert!(service.review("another", "worktree:1").await.is_err());
        let preview = service.review("scan", "worktree:1").await.unwrap();
        assert!(
            world.log.lock().unwrap().is_empty(),
            "a review does nothing"
        );
        let outcome = service.finish(preview.id, choice).await.unwrap();
        assert!(service.finish(preview.id, choice).await.is_err());
        let log = world.log.lock().unwrap().clone();
        (preview, outcome, log)
    })
}

#[test]
fn a_finish_stops_keeps_and_removes_exactly_what_was_shown_in_that_order() {
    let (preview, outcome, log) = finish(World::default(), ALL);
    let keys: Vec<&str> = preview.sessions.iter().map(|s| s.key.as_str()).collect();
    assert_eq!(keys, ["here", "deeper"]);
    assert_eq!(preview.folder_stays, None);
    assert_eq!(
        log,
        ["stop one", "keep here,deeper", "remove /Users/me/app-task"]
    );
    assert!(outcome.folder_removed && outcome.problem.is_none());
    assert_eq!(outcome.removed_bytes, 7);
}

#[test]
fn a_current_copy_is_not_made_again() {
    let (preview, _, log) = finish(
        World {
            kept: Some(KeptCopyState::Current),
            ..World::default()
        },
        ALL,
    );
    assert_eq!(preview.already_kept, 1);
    assert_eq!(log[1], "keep deeper");
}

#[test]
fn a_step_that_fails_ends_the_finish() {
    let (_, outcome, log) = finish(
        World {
            stop_fails: true,
            ..World::default()
        },
        ALL,
    );
    assert_eq!(log, ["stop one"]);
    assert!(outcome.problem.is_some() && !outcome.folder_removed);

    let (_, outcome, log) = finish(
        World {
            keep_fails: true,
            ..World::default()
        },
        ALL,
    );
    assert_eq!(log, ["stop one", "keep here,deeper"]);
    assert!(outcome.problem.is_some() && !outcome.folder_removed);
}

#[test]
fn a_folder_that_must_stay_is_never_removed() {
    for world in [
        World {
            others: 1,
            ..World::default()
        },
        World {
            blocked: Some("It has uncommitted changes.".into()),
            ..World::default()
        },
    ] {
        let (preview, outcome, log) = finish(world, ALL);
        assert!(preview.folder_stays.is_some());
        assert_eq!(log, ["stop one", "keep here,deeper"]);
        assert!(!outcome.folder_removed);
    }
}

#[test]
fn an_unchecked_step_is_left_out() {
    let (_, outcome, log) = finish(
        World::default(),
        TaskFinishChoice {
            stop_leftovers: false,
            keep_sessions: false,
            remove_folder: true,
        },
    );
    assert_eq!(log, ["remove /Users/me/app-task"]);
    assert!(outcome.kept.is_none() && outcome.stopped.is_empty());
}
