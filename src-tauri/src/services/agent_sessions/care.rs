//! Keeping a copy of a conversation, and deleting one (#588).
//!
//! Both work on sessions the inventory finds now, never on a path. Keeping
//! writes only into neati's own folder. Deleting takes one session at a time,
//! after [`ApprovedSession`] checked twice that nothing uses it, and what the
//! question says about a copy was proven by reading that copy.

use std::path::PathBuf;
use std::sync::Arc;

use neati_platform::{PlatformEnvironment, RemovalBackend};

use crate::agent_leftovers::ProcessTable;
use crate::agent_sessions::inventory::{discover, DiscoveredSession, InventoryLimits};
use crate::agent_sessions::kept::{Kept, KeptCopies};
use crate::agent_sessions::removal::{ApprovedSession, Removal, UseProbe};
use crate::agent_sessions::{SessionCancel, SessionRoots};
use crate::models::{
    SessionDeleteOutcome, SessionDeletePreview, SessionKeepFailure, SessionKeepOutcome,
};
use crate::services::ports::PortFuture;

use super::ports::{DeleteSession, KeepSessions, SessionSelection};
use super::{blocking, kept_copies, resolve_selection};

/// How a deletion observes the machine and removes a file.
#[derive(Clone)]
pub struct RemovalAdapters {
    pub processes: Arc<dyn ProcessTable>,
    pub use_probe: Arc<UseProbe>,
    pub backend: Arc<dyn RemovalBackend>,
}

pub struct SessionCareService {
    environment: Arc<PlatformEnvironment>,
    adapters: RemovalAdapters,
    clock: fn() -> u64,
}

impl SessionCareService {
    pub fn new(environment: Arc<PlatformEnvironment>, adapters: RemovalAdapters) -> Self {
        Self {
            environment,
            adapters,
            clock: neati_platform::unix_timestamp,
        }
    }

    /// The same service at a stated time (tests).
    pub fn with_clock(mut self, clock: fn() -> u64) -> Self {
        self.clock = clock;
        self
    }

    fn copies(&self) -> Result<KeptCopies, String> {
        kept_copies(&self.environment).ok_or_else(|| "neati's own folder is unknown.".to_string())
    }

    fn roots(&self) -> Result<SessionRoots, String> {
        SessionRoots::from_environment(&self.environment).ok_or_else(|| {
            "The home folder is unknown, so agent sessions cannot be found.".to_string()
        })
    }
}

fn chosen(
    roots: &SessionRoots,
    references: Vec<String>,
    cancel: &SessionCancel,
) -> Result<Vec<DiscoveredSession>, String> {
    let discovery = discover(roots, &InventoryLimits::for_copies(), cancel);
    if discovery.cancelled {
        return Err("The session operation was stopped.".to_string());
    }
    resolve_selection(&discovery.sessions, &SessionSelection::Only(references))
}

impl KeepSessions for SessionCareService {
    fn keep(
        &self,
        references: Vec<String>,
        cancel: SessionCancel,
    ) -> PortFuture<'_, Result<SessionKeepOutcome, String>> {
        Box::pin(async move {
            let roots = self.roots()?;
            let copies = self.copies()?;
            let now = (self.clock)();
            blocking(
                move || {
                    let mut outcome = SessionKeepOutcome {
                        kept: 0,
                        already_kept: 0,
                        bytes: 0,
                        failed: Vec::new(),
                    };
                    for session in chosen(&roots, references, &cancel)? {
                        if cancel.is_cancelled() {
                            return Err(format!(
                                "Stopped after keeping {} sessions.",
                                outcome.kept
                            ));
                        }
                        match copies.keep(&session, now, env!("CARGO_PKG_VERSION"), &cancel) {
                            Ok(Kept::Written { bytes }) => {
                                outcome.kept += 1;
                                outcome.bytes = outcome.bytes.saturating_add(bytes);
                            }
                            Ok(Kept::AlreadyCurrent) => outcome.already_kept += 1,
                            Err(message) => outcome.failed.push(SessionKeepFailure {
                                key: session.key,
                                message,
                            }),
                        }
                    }
                    Ok(outcome)
                },
                "agent session copy",
            )
            .await
        })
    }

    fn copy_path(&self, id: &str) -> Result<PathBuf, String> {
        self.copies()?
            .bundle_path(id)
            .ok_or_else(|| "That copy is no longer in neati's folder.".to_string())
    }
}

impl DeleteSession for SessionCareService {
    fn approve(
        &self,
        key: String,
    ) -> PortFuture<'_, Result<(ApprovedSession, SessionDeletePreview), String>> {
        Box::pin(async move {
            let roots = self.roots()?;
            let copies = kept_copies(&self.environment);
            let adapters = self.adapters.clone();
            let now = (self.clock)();
            blocking(
                move || {
                    let cancel = SessionCancel::new();
                    let session = chosen(&roots, vec![key], &cancel)?
                        .pop()
                        .ok_or_else(|| "That conversation is not listed any more.".to_string())?;
                    let mut approved = ApprovedSession::approve(session, &adapters.at(now))?;
                    let copy = match copies {
                        Some(copies) => copies.proven(approved.session(), &cancel)?,
                        None => None,
                    };
                    let kept = copy.as_ref().map(|(state, _)| *state);
                    if let Some((_, bundle)) = copy {
                        approved = approved.with_copy(bundle)?;
                    }
                    let session = approved.session();
                    let preview = SessionDeletePreview {
                        id: uuid::Uuid::nil(),
                        key: session.key.clone(),
                        tool: session.tool,
                        session_id: session.session_id.clone(),
                        title: session.title.clone(),
                        cwd: session.cwd.clone(),
                        last_activity_at: session.last_activity_at,
                        files: u32::try_from(session.files.len()).unwrap_or(u32::MAX),
                        bytes: session.size_bytes(),
                        kept,
                    };
                    Ok((approved, preview))
                },
                "agent session deletion check",
            )
            .await
        })
    }

    fn delete(
        &self,
        approved: ApprovedSession,
    ) -> PortFuture<'_, Result<SessionDeleteOutcome, String>> {
        Box::pin(async move {
            let adapters = self.adapters.clone();
            let now = (self.clock)();
            blocking(
                move || approved.delete(&adapters.at(now)),
                "agent session deletion",
            )
            .await
        })
    }
}

impl RemovalAdapters {
    fn at(&self, now: u64) -> Removal<'_> {
        Removal {
            processes: self.processes.as_ref(),
            use_probe: self.use_probe.as_ref(),
            backend: self.backend.as_ref(),
            now,
        }
    }
}
