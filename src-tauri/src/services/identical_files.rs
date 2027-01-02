//! Identical files that share one copy on the disk (#616).
//!
//! Nothing is deleted: every file keeps its name, folder and content. The
//! window names a group by the id of the last search, and each file is
//! compared again, byte by byte, at the moment it is replaced.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use neati_platform::open_files::OpenFileProbe;
use neati_platform::shared_blocks::{share, Kept};
use neati_platform::PlatformEnvironment;
use uuid::Uuid;

use super::progress::IdenticalSearchSink;
use super::SettingsAuthority;
use crate::developer_artifacts::validate_workspace_root;
use crate::execution_budget::{install_shared, ExecutionBudgets};
use crate::identical_files::{Found, Group, Search};
use crate::models::{
    IdenticalCopy, IdenticalGroup, IdenticalReport, IdenticalSearchProgress, KeptCopy, KeptReason,
    SharedOutcome,
};
use crate::operation_gate::StorageOperationGate;

const OLD_LIST: &str = "This list is out of date. Look again.";
const RUNNING: &str = "neati is already looking for identical files.";
const STOPPED: &str = "Stopped. Nothing was changed.";
const PROGRESS_EVERY: Duration = Duration::from_millis(200);
/// Nobody reads further, and the largest savings come first.
const MOST_GROUPS: usize = 300;
/// The person's own folders, by the names the environment knows them by.
const CONTENT_FOLDERS: &[&str] = &["downloads", "desktop", "documents", "movies"];

pub struct IdenticalFiles {
    environment: Arc<PlatformEnvironment>,
    settings: Arc<SettingsAuthority>,
    open_files: Arc<dyn OpenFileProbe>,
    operation_gate: StorageOperationGate,
    budgets: Arc<ExecutionBudgets>,
    groups: Mutex<HashMap<String, Group>>,
    running: Mutex<Option<Arc<Search>>>,
}

impl IdenticalFiles {
    pub fn new(
        environment: Arc<PlatformEnvironment>,
        settings: Arc<SettingsAuthority>,
        open_files: Arc<dyn OpenFileProbe>,
        operation_gate: StorageOperationGate,
        budgets: Arc<ExecutionBudgets>,
    ) -> Self {
        Self {
            environment,
            settings,
            open_files,
            operation_gate,
            budgets,
            groups: Mutex::default(),
            running: Mutex::default(),
        }
    }

    pub async fn find(
        self: &Arc<Self>,
        progress: Arc<dyn IdenticalSearchSink>,
    ) -> Result<IdenticalReport, String> {
        let search = Arc::new(Search::default());
        {
            let mut running = lock(&self.running);
            if running.is_some() {
                return Err(RUNNING.to_string());
            }
            *running = Some(search.clone());
        }
        let _running = Running(self.clone());
        let permit = self.budgets.acquire_storage_read().await?;
        let service = self.clone();
        crate::blocking::run_blocking(
            move || {
                let _permit = permit;
                let roots = service.roots();
                service.operation_gate.run_read(|| {
                    super::watch::while_running(
                        PROGRESS_EVERY,
                        || {
                            progress.emit(IdenticalSearchProgress {
                                files: search.files.load(Ordering::Relaxed),
                                bytes: search.bytes.load(Ordering::Relaxed),
                            });
                        },
                        || service.look(&search, &roots),
                    )
                })
            },
            "Identical file search worker panicked",
        )
        .await
    }

    pub fn cancel(&self) {
        if let Some(search) = lock(&self.running).as_ref() {
            search.cancelled.store(true, Ordering::Relaxed);
        }
    }

    fn look(&self, search: &Search, roots: &[PathBuf]) -> Result<IdenticalReport, String> {
        let work = || search.run(roots);
        let mut found = install_shared(work, work);
        if search.cancelled.load(Ordering::Relaxed) {
            return Err(STOPPED.to_string());
        }
        found.truncate(MOST_GROUPS);
        let mut held = HashMap::new();
        let groups = found
            .into_iter()
            .map(|group| {
                let id = Uuid::new_v4().to_string();
                let shown = IdenticalGroup {
                    id: id.clone(),
                    bytes: group.bytes,
                    saves: group.saves(),
                    copies: group
                        .copies
                        .iter()
                        .flatten()
                        .map(|found| self.copy(&found.path))
                        .collect(),
                };
                held.insert(id, group);
                shown
            })
            .collect();
        *lock(&self.groups) = held;
        Ok(IdenticalReport {
            groups,
            files: search.files.load(Ordering::Relaxed),
        })
    }

    /// Lets one group share a single copy. A group is used once.
    pub fn share(&self, id: &str) -> Result<SharedOutcome, String> {
        let group = lock(&self.groups).remove(id).ok_or(OLD_LIST)?;
        Ok(self.operation_gate.run_write(|| self.share_group(&group)))
    }

    fn share_group(&self, group: &Group) -> SharedOutcome {
        let mut outcome = SharedOutcome {
            shared: 0,
            saved: 0,
            kept: Vec::new(),
        };
        let mut sources = group.copies[0].iter();
        let Some(mut source) = sources.next() else {
            return outcome;
        };
        for together in &group.copies[1..] {
            let mut stayed = false;
            for target in together {
                let mut result = self.share_one(source, target);
                // The first copy may have changed; another one of its kind can
                // stand in, and nothing is lost by trying.
                while result == Err(Kept::Changed) && !is_still(source) {
                    let Some(next) = sources.next() else { break };
                    source = next;
                    result = self.share_one(source, target);
                }
                match result {
                    Ok(()) => outcome.shared += 1,
                    Err(kept) => {
                        stayed = true;
                        outcome.kept.push(self.kept(target, &kept));
                    }
                }
            }
            // Space is free only when the last file that used it has moved.
            if !stayed {
                outcome.saved += group.bytes;
            }
        }
        outcome
    }

    fn share_one(&self, source: &Found, target: &Found) -> Result<(), Kept> {
        share(
            &source.path,
            source.state,
            &target.path,
            target.state,
            &*self.open_files,
        )
    }

    /// The person's own folders and the project folders they saved.
    fn roots(&self) -> Vec<PathBuf> {
        let home = self.environment.user_home();
        let saved = self
            .settings
            .snapshot()
            .map(|settings| settings.project_folders)
            .unwrap_or_default();
        CONTENT_FOLDERS
            .iter()
            .filter_map(|name| self.environment.content_dir(name))
            .chain(
                saved
                    .iter()
                    .map(|folder| match (folder.strip_prefix("~/"), &home) {
                        (Some(rest), Some(home)) => home.join(rest),
                        _ => PathBuf::from(folder),
                    })
                    // The list is a file anything may have written to: only
                    // folders that could be saved in the app are read.
                    .filter(|folder| {
                        home.as_ref() == Some(folder)
                            || validate_workspace_root(&self.environment, folder).is_ok()
                    }),
            )
            .collect()
    }

    fn kept(&self, target: &Found, kept: &Kept) -> KeptCopy {
        KeptCopy {
            copy: self.copy(&target.path),
            reason: reason_of(kept),
            other: match kept {
                Kept::Beside(path) => Some(self.copy(path).name),
                _ => None,
            },
        }
    }

    fn copy(&self, path: &Path) -> IdenticalCopy {
        let folder = path.parent().unwrap_or(path);
        let below = self
            .environment
            .user_home()
            .and_then(|home| folder.strip_prefix(home).ok().map(Path::to_path_buf));
        IdenticalCopy {
            name: path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default(),
            folder: match below {
                Some(below) if below.as_os_str().is_empty() => "~".to_string(),
                Some(below) => format!("~/{}", below.display()),
                None => folder.display().to_string(),
            },
        }
    }
}

fn is_still(found: &Found) -> bool {
    std::fs::symlink_metadata(&found.path)
        .ok()
        .and_then(|now| neati_platform::shared_blocks::sharable(&now))
        .is_some_and(|now| now == found.state)
}

fn reason_of(kept: &Kept) -> KeptReason {
    match kept {
        Kept::Changed => KeptReason::Changed,
        Kept::Open => KeptReason::Open,
        Kept::Different => KeptReason::Different,
        Kept::Special => KeptReason::Special,
        Kept::Refused => KeptReason::Refused,
        Kept::Beside(_) => KeptReason::Beside,
    }
}

struct Running(Arc<IdenticalFiles>);

impl Drop for Running {
    fn drop(&mut self) {
        if let Some(search) = lock(&self.0.running).take() {
            search.cancelled.store(true, Ordering::Relaxed);
        }
    }
}

fn lock<T>(value: &Mutex<T>) -> MutexGuard<'_, T> {
    // Every value here is a disposable reading.
    value
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[cfg(test)]
#[path = "identical_files_tests.rs"]
mod tests;
