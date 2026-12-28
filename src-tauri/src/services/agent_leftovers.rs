//! The leftover-process use case and its driving port.
//!
//! An interface lists leftovers and, for the ones that may be stopped, gets a
//! random one-shot id. It stops by id only: it can never name a PID.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use neati_core::domain::LeaseStore;

use crate::agent_leftovers::{
    rule, stop_unit, Hold, LeftoverUnit, ObservedProcess, ProcessTable, StartedAs, StopOutcome,
};
use crate::services::ports::PortFuture;

/// Long enough to answer for a list one by one. Every fact is checked again
/// right before a signal, whatever the age of the id.
const ID_LIFETIME: Duration = Duration::from_secs(600);
const MAX_IDS: usize = 256;

/// What an interface may show about one leftover.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Leftover {
    /// Stops exactly this leftover, once. `None` when it is held.
    pub id: Option<String>,
    /// The topmost process, for display and for choosing among this list.
    pub pid: u32,
    pub started_as: StartedAs,
    pub name: String,
    pub runs: Option<String>,
    /// Its working folder, with the home folder shortened.
    pub folder: Option<String>,
    pub started_at: u64,
    pub memory_bytes: u64,
    pub process_count: usize,
    pub hold: Option<Hold>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StopReport {
    pub pid: u32,
    pub result: Result<StopOutcome, String>,
}

/// What runs inside one folder (#591).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Inside {
    /// Leftovers that may be stopped, each with its one-shot id.
    pub leftovers: Vec<Leftover>,
    /// Other processes working there, which only their owner may end.
    pub others: usize,
}

pub trait LeftoverProcesses: Send + Sync {
    /// The leftovers working inside `folder`, and how much else does.
    fn inside(&self, folder: PathBuf) -> PortFuture<'_, Result<Inside, String>>;
    fn list(&self) -> PortFuture<'_, Result<Vec<Leftover>, String>>;
    /// Stops the leftovers behind `ids`. An unknown, used or expired id
    /// refuses the whole request before anything is signalled.
    fn stop(&self, ids: Vec<String>) -> PortFuture<'_, Result<Vec<StopReport>, String>>;
}

pub struct AgentLeftovers {
    table: Arc<dyn ProcessTable>,
    home: Option<PathBuf>,
    offered: Mutex<LeaseStore<LeftoverUnit, Instant, Duration>>,
}

impl AgentLeftovers {
    pub fn new(table: Arc<dyn ProcessTable>, home: Option<PathBuf>) -> Self {
        Self {
            table,
            home,
            offered: Mutex::new(LeaseStore::new(MAX_IDS, ID_LIFETIME)),
        }
    }

    fn offer(&self, unit: LeftoverUnit) -> Leftover {
        let id = unit
            .hold
            .is_none()
            .then(|| uuid::Uuid::new_v4().to_string());
        let shown = Leftover {
            id: id.clone(),
            pid: unit.top.pid,
            started_as: unit.started_as,
            name: unit.name.clone(),
            runs: unit.runs.clone(),
            folder: unit.working_directory.as_deref().map(|folder| {
                crate::privacy::paths::display_path_with_home(folder, self.home.as_deref())
            }),
            started_at: unit.started_at,
            memory_bytes: unit.memory_bytes,
            process_count: unit.members.len(),
            hold: unit.hold,
        };
        if let Some(id) = id {
            self.leases().insert(id, unit, Instant::now());
        }
        shown
    }

    fn redeem(&self, ids: &[String]) -> Result<Vec<LeftoverUnit>, String> {
        let now = Instant::now();
        let mut leases = self.leases();
        if ids.iter().any(|id| leases.peek(id, now).is_none()) {
            return Err("This list is out of date. List the leftovers again.".to_string());
        }
        Ok(ids.iter().filter_map(|id| leases.take(id, now)).collect())
    }

    fn leases(&self) -> std::sync::MutexGuard<'_, LeaseStore<LeftoverUnit, Instant, Duration>> {
        self.offered
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

/// The stoppable leftovers with a member working in `folder`, and the count
/// of processes there that belong to none of them.
fn split_inside(
    processes: &[ObservedProcess],
    own_pid: u32,
    folder: &Path,
) -> (Vec<LeftoverUnit>, usize) {
    let mut inside: HashSet<u32> = processes
        .iter()
        .filter(|process| {
            process.working_directory.as_ref().is_some_and(|working| {
                crate::developer_artifacts::has_working_process(
                    folder,
                    std::slice::from_ref(working),
                )
            })
        })
        .map(|process| process.pid)
        .collect();
    let units = rule::find(processes, own_pid)
        .into_iter()
        .filter(|unit| {
            let here = unit.hold.is_none()
                && unit
                    .members
                    .iter()
                    .any(|member| inside.contains(&member.pid));
            if here {
                for member in &unit.members {
                    inside.remove(&member.pid);
                }
            }
            here
        })
        .collect();
    (units, inside.len())
}

impl LeftoverProcesses for AgentLeftovers {
    fn list(&self) -> PortFuture<'_, Result<Vec<Leftover>, String>> {
        Box::pin(async move {
            let table = self.table.clone();
            let units = crate::blocking::run_blocking(
                move || Ok::<_, String>(rule::find(&table.observe()?, table.own_pid())),
                "Leftover process worker panicked",
            )
            .await?;
            // At the cap, an offer would silently evict an earlier one.
            Ok(units
                .into_iter()
                .take(MAX_IDS)
                .map(|unit| self.offer(unit))
                .collect())
        })
    }

    fn inside(&self, folder: PathBuf) -> PortFuture<'_, Result<Inside, String>> {
        Box::pin(async move {
            let table = self.table.clone();
            let (units, others) = crate::blocking::run_blocking(
                move || Ok::<_, String>(split_inside(&table.observe()?, table.own_pid(), &folder)),
                "Leftover process worker panicked",
            )
            .await?;
            Ok(Inside {
                leftovers: units.into_iter().map(|unit| self.offer(unit)).collect(),
                others,
            })
        })
    }

    fn stop(&self, ids: Vec<String>) -> PortFuture<'_, Result<Vec<StopReport>, String>> {
        Box::pin(async move {
            let units = self.redeem(&ids)?;
            let table = self.table.clone();
            crate::blocking::run_blocking(
                move || {
                    Ok(units
                        .iter()
                        .map(|unit| StopReport {
                            pid: unit.top.pid,
                            result: stop_unit(unit, table.as_ref()),
                        })
                        .collect())
                },
                "Leftover process worker panicked",
            )
            .await
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent_leftovers::rule::SessionMarks;

    /// One leftover that exits when asked.
    struct OneLeftover(Mutex<Vec<ObservedProcess>>);

    impl OneLeftover {
        fn new(has_terminal: bool) -> Self {
            Self(Mutex::new(vec![ObservedProcess {
                pid: 10,
                parent: Some(1),
                own_user: true,
                started_at: 1_000,
                name: "node".into(),
                executable: Some("/opt/tools/node".into()),
                working_directory: Some("/Users/me/app".into()),
                has_terminal: Some(has_terminal),
                memory_bytes: 5,
                is_agent: false,
                is_claude: false,
                marks: SessionMarks {
                    in_session: true,
                    session_pid: Some(700),
                    child_session: true,
                    project: None,
                },
                runs: Some("vite".into()),
            }]))
        }
    }

    impl ProcessTable for OneLeftover {
        fn observe(&self) -> Result<Vec<ObservedProcess>, String> {
            Ok(self.0.lock().unwrap().clone())
        }
        fn request_stop(&self, pid: u32) -> Result<(), String> {
            self.0.lock().unwrap().retain(|item| item.pid != pid);
            Ok(())
        }
        fn pause(&self, _: Duration) {}
        fn own_pid(&self) -> u32 {
            9_000
        }
    }

    fn service(has_terminal: bool) -> AgentLeftovers {
        AgentLeftovers::new(
            Arc::new(OneLeftover::new(has_terminal)),
            Some("/Users/me".into()),
        )
    }

    fn list(service: &AgentLeftovers) -> Vec<Leftover> {
        tauri::async_runtime::block_on(service.list()).expect("a readable table")
    }

    #[test]
    fn an_id_stops_its_leftover_once() {
        let service = service(false);
        let listed = list(&service);
        assert_eq!(listed[0].folder.as_deref(), Some("~/app"));
        let id = listed[0].id.clone().expect("a stoppable leftover");

        let stopped = tauri::async_runtime::block_on(service.stop(vec![id.clone()]));
        assert_eq!(
            stopped,
            Ok(vec![StopReport {
                pid: 10,
                result: Ok(StopOutcome::Stopped)
            }])
        );
        assert!(tauri::async_runtime::block_on(service.stop(vec![id])).is_err());
    }

    #[test]
    fn one_unknown_id_refuses_the_whole_request() {
        let service = service(false);
        let id = list(&service)[0].id.clone().expect("a stoppable leftover");
        let refused = tauri::async_runtime::block_on(service.stop(vec![id, "10".into()]));
        assert!(refused.is_err());
        assert_eq!(list(&service).len(), 1, "nothing was signalled");
    }

    #[test]
    fn a_held_leftover_gets_no_id() {
        let listed = list(&service(true));
        assert_eq!(listed[0].hold, Some(Hold::Terminal));
        assert_eq!(listed[0].id, None);
    }

    #[test]
    fn inside_counts_what_a_leftover_does_not_explain() {
        let table = OneLeftover::new(false);
        let mut processes = table.observe().unwrap();
        let mut editor = processes[0].clone();
        editor.pid = 11;
        editor.marks = SessionMarks::default();
        editor.working_directory = Some("/Users/me/app/web".into());
        let mut elsewhere = editor.clone();
        elsewhere.pid = 12;
        elsewhere.working_directory = Some("/Users/me/app-2".into());
        processes.extend([editor, elsewhere]);
        let split = |folder: &str| {
            let (units, others) = split_inside(&processes, 9_000, Path::new(folder));
            (units.len(), others)
        };
        assert_eq!(split("/Users/me/app"), (1, 1));
        assert_eq!(split("/Users/me/app-2"), (0, 1));
        assert_eq!(split("/Users/me/app-3"), (0, 0));
        // A held leftover is somebody's work, not something to stop.
        let held = OneLeftover::new(true).observe().unwrap();
        let (units, others) = split_inside(&held, 9_000, Path::new("/Users/me/app"));
        assert_eq!((units.len(), others), (0, 1));
    }
}
