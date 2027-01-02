//! Removing old Claude Code versions (#635).
//!
//! The window sends an id from the last answer and never a path. The whole
//! judgement is made again after the file was inspected and right before it is
//! removed, so an update, a new session or a changed link keeps the version.

use std::sync::{Arc, Mutex, MutexGuard};

use neati_core::domain::identity::ReviewedFileIdentity;
use neati_platform::open_files::OpenFileProbe;
use neati_platform::{PlatformEnvironment, RemovalBackend};
use uuid::Uuid;

use crate::developer_tools::claude_code::{installed, Installed};
use crate::models::{ClaudeVersion, ClaudeVersionUse};
use crate::operation_gate::StorageOperationGate;

const OLD_LIST: &str = "This list is out of date. Open the page again.";

struct Shown {
    id: String,
    version: String,
    identity: ReviewedFileIdentity,
}

pub struct ClaudeVersions {
    environment: Arc<PlatformEnvironment>,
    open_files: Arc<dyn OpenFileProbe>,
    backend: Arc<dyn RemovalBackend>,
    gate: StorageOperationGate,
    shown: Mutex<Vec<Shown>>,
}

impl ClaudeVersions {
    pub fn new(
        environment: Arc<PlatformEnvironment>,
        open_files: Arc<dyn OpenFileProbe>,
        backend: Arc<dyn RemovalBackend>,
        gate: StorageOperationGate,
    ) -> Self {
        Self {
            environment,
            open_files,
            backend,
            gate,
            shown: Mutex::default(),
        }
    }

    pub fn list(&self) -> Vec<ClaudeVersion> {
        let (shown, answer) = self
            .installed()
            .into_iter()
            .map(|one| {
                let id = Uuid::new_v4().to_string();
                let bytes = crate::scanner::size::get_allocated_size(&one.path).unwrap_or(0);
                (
                    Shown {
                        id: id.clone(),
                        version: one.version.clone(),
                        identity: one.identity,
                    },
                    ClaudeVersion {
                        id,
                        version: one.version,
                        bytes,
                        used_by: one.used_by,
                    },
                )
            })
            .unzip();
        *self.shown() = shown;
        answer
    }

    /// Permanently removes one version, if it is still the one that was shown
    /// and still free.
    pub fn remove(&self, id: &str) -> Result<(), String> {
        let (version, identity) = self
            .shown()
            .iter()
            .find(|shown| shown.id == id)
            .map(|shown| (shown.version.clone(), shown.identity.clone()))
            .ok_or(OLD_LIST)?;
        self.gate.run_write(|| {
            let free = self.still_free(&version, &identity)?;
            self.backend
                .remove_checked(&free.path, identity.entity(), &|_| {
                    self.still_free(&version, &identity).map(drop)
                })
                .map_err(|error| error.to_string())
        })?;
        self.shown().retain(|shown| shown.id != id);
        Ok(())
    }

    fn still_free(
        &self,
        version: &str,
        identity: &ReviewedFileIdentity,
    ) -> Result<Installed, String> {
        let now = self
            .installed()
            .into_iter()
            .find(|one| one.version == version && one.identity == *identity)
            .ok_or(OLD_LIST)?;
        match now.used_by {
            ClaudeVersionUse::Free => Ok(now),
            ClaudeVersionUse::Unknown => Err(format!(
                "neati could not rule out that something needs {version}, so it stays."
            )),
            _ => Err(format!("{version} is in use now, so it stays.")),
        }
    }

    fn installed(&self) -> Vec<Installed> {
        self.environment
            .user_home()
            .map(|home| installed(&home, self.open_files.as_ref()))
            .unwrap_or_default()
    }

    fn shown(&self) -> MutexGuard<'_, Vec<Shown>> {
        // A disposable reading.
        self.shown
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

#[cfg(all(test, unix))]
#[path = "claude_versions_tests.rs"]
mod tests;
