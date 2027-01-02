//! Deleting one named conversation (#588).
//!
//! The only way a session file is ever removed. The person names one session
//! and confirms it; the approved files are frozen here with their identity,
//! size and date. Right before removal the same files are looked up again and
//! must be exactly those: an added, changed or replaced file, a link, an agent
//! working in the session's folder, or a use neati cannot rule out refuses the
//! whole deletion. So does a change of the kept copy the person was told about.
//! Nothing is preselected, and Clean never reaches this.

use std::path::{Path, PathBuf};

use neati_platform::open_files::OpenFileState;
use neati_platform::RemovalBackend;

use crate::agent_leftovers::{ObservedProcess, ProcessTable};
use crate::models::{AgentSessionTool, ReviewedFileIdentity, SessionDeleteOutcome};

use super::inventory::DiscoveredSession;

/// A file an agent wrote this recently may still be written to.
const SETTLED_AFTER: u64 = 10 * 60;

/// Observes whether files are open, as [`neati_platform::open_files`] does.
pub type UseProbe = dyn Fn(&[PathBuf]) -> Vec<OpenFileState> + Send + Sync;

/// What a deletion checks and removes with.
pub struct Removal<'a> {
    pub processes: &'a dyn ProcessTable,
    pub use_probe: &'a UseProbe,
    pub backend: &'a dyn RemovalBackend,
    pub now: u64,
}

/// One session as the person confirmed it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApprovedSession {
    session: DiscoveredSession,
    identities: Vec<(PathBuf, ReviewedFileIdentity)>,
    /// Claude's side folder, when the session has one.
    side_folder: Option<(PathBuf, ReviewedFileIdentity)>,
    /// The kept copy the question named.
    copy: Option<(PathBuf, ReviewedFileIdentity)>,
}

const CHANGED: &str =
    "The conversation changed after you were asked. Nothing was deleted; review it again.";
const COPY_CHANGED: &str =
    "neati's copy of this conversation changed after you were asked. Nothing was deleted; review it again.";

impl ApprovedSession {
    /// Freezes `session`, or says why it may not be deleted now.
    pub fn approve(session: DiscoveredSession, checks: &Removal<'_>) -> Result<Self, String> {
        refuse_if_used(&session, checks)?;
        let identities = session
            .files
            .iter()
            .map(|file| Some((file.path.clone(), identity(&file.path)?)))
            .collect::<Option<Vec<_>>>()
            .ok_or_else(|| "A file of this conversation could not be checked.".to_string())?;
        let side_folder = match side_folder(&session) {
            Some(folder) => {
                refuse_unlisted(&folder, &session)?;
                let identity = identity(&folder)
                    .ok_or_else(|| "The conversation's folder could not be checked.".to_string())?;
                Some((folder, identity))
            }
            None => None,
        };
        Ok(Self {
            session,
            identities,
            side_folder,
            copy: None,
        })
    }

    /// Ties the deletion to the kept copy the question names. That copy was
    /// compared with the session's files, so they must still be the same.
    pub fn with_copy(mut self, bundle: PathBuf) -> Result<Self, String> {
        let identity = identity(&bundle).ok_or_else(|| COPY_CHANGED.to_string())?;
        self.copy = Some((bundle, identity));
        self.unchanged()?;
        Ok(self)
    }

    pub fn session(&self) -> &DiscoveredSession {
        &self.session
    }

    /// Checks everything again, then removes exactly the approved files. The
    /// side folder goes first, so a failure leaves the conversation listed.
    pub fn delete(&self, checks: &Removal<'_>) -> Result<SessionDeleteOutcome, String> {
        refuse_if_used(&self.session, checks)?;
        self.unchanged()?;
        if let Some((folder, approved)) = &self.side_folder {
            checks
                .backend
                .remove_checked(folder, approved.entity(), &|_| self.unchanged())
                .map_err(|error| format!("The conversation was not deleted: {error}"))?;
        }
        let (main, approved) = self.identities.first().ok_or_else(|| CHANGED.to_string())?;
        checks
            .backend
            .remove_checked(main, approved.entity(), &|_| {
                (identity(main).as_ref() == Some(approved))
                    .then_some(())
                    .ok_or_else(|| CHANGED.to_string())
            })
            .map_err(|error| {
                if self.side_folder.is_some() {
                    format!("The conversation's side files were deleted, but not its main file: {error}")
                } else {
                    format!("The conversation was not deleted: {error}")
                }
            })?;
        Ok(SessionDeleteOutcome {
            files: u32::try_from(self.identities.len()).unwrap_or(u32::MAX),
            bytes: self.session.size_bytes(),
        })
    }

    /// Every approved file is still the same file with the same content date,
    /// nothing was added beside them, and the copy is the one that was named.
    fn unchanged(&self) -> Result<(), String> {
        if let Some((bundle, approved)) = &self.copy {
            if identity(bundle).as_ref() != Some(approved) {
                return Err(COPY_CHANGED.to_string());
            }
        }
        let same = self
            .identities
            .iter()
            .all(|(path, approved)| identity(path).as_ref() == Some(approved));
        let folder = side_folder(&self.session);
        let same_folder = match (&self.side_folder, &folder) {
            (None, None) => true,
            (Some((approved, id)), Some(now)) => {
                approved == now && identity(now).is_some_and(|now| now.same_entity(id))
            }
            _ => false,
        };
        if !same || !same_folder {
            return Err(CHANGED.to_string());
        }
        match &folder {
            Some(folder) => refuse_unlisted(folder, &self.session).map_err(|_| CHANGED.to_string()),
            None => Ok(()),
        }
    }
}

fn identity(path: &Path) -> Option<ReviewedFileIdentity> {
    crate::large_files::identity_from_path(path)
}

/// Claude keeps subagents and tool results in `<session>/` beside the file.
fn side_folder(session: &DiscoveredSession) -> Option<PathBuf> {
    if session.tool != AgentSessionTool::Claude {
        return None;
    }
    let main = &session.files.first()?.path;
    let folder = main.with_file_name(main.file_stem()?);
    std::fs::symlink_metadata(&folder).is_ok().then_some(folder)
}

/// The side folder may hold only folders and the files the person was shown.
fn refuse_unlisted(folder: &Path, session: &DiscoveredSession) -> Result<(), String> {
    let refuse = || {
        Err(
            "This conversation's folder holds files neati did not list, so it is left alone."
                .to_string(),
        )
    };
    if !std::fs::symlink_metadata(folder).is_ok_and(|metadata| metadata.is_dir()) {
        return refuse();
    }
    for entry in walkdir::WalkDir::new(folder)
        .follow_links(false)
        .min_depth(1)
    {
        let Ok(entry) = entry else {
            return refuse();
        };
        let listed = entry.file_type().is_dir()
            || (entry.file_type().is_file()
                && session.files.iter().any(|file| file.path == entry.path()));
        if !listed {
            return refuse();
        }
    }
    Ok(())
}

fn refuse_if_used(session: &DiscoveredSession, checks: &Removal<'_>) -> Result<(), String> {
    let settled = session.files.iter().all(|file| match modified(&file.path) {
        Some(modified) => checks.now.saturating_sub(modified) >= SETTLED_AFTER,
        None => false,
    });
    if !settled {
        return Err(
            "This conversation was written to in the last few minutes. Try again when it is over."
                .to_string(),
        );
    }
    let processes = checks.processes.observe()?;
    if processes.iter().any(|process| may_use(process, session)) {
        return Err(format!(
            "{} may be working on this conversation. Close it first.",
            session.tool.label()
        ));
    }
    let paths: Vec<PathBuf> = session.files.iter().map(|file| file.path.clone()).collect();
    let states = (checks.use_probe)(&paths);
    if states.len() == paths.len() && states.iter().all(|state| *state == OpenFileState::Idle) {
        Ok(())
    } else {
        Err("A program has this conversation open, or neati could not tell.".to_string())
    }
}

/// An agent may own a session it could have started in that folder. An
/// unknown folder on either side counts as a match.
fn may_use(process: &ObservedProcess, session: &DiscoveredSession) -> bool {
    if !process.own_user || !(process.is_agent || process.is_claude) {
        return false;
    }
    match (&process.working_directory, &session.cwd) {
        (Some(working), Some(cwd)) => {
            let cwd = Path::new(cwd);
            working.starts_with(cwd) || cwd.starts_with(working)
        }
        _ => true,
    }
}

fn modified(path: &Path) -> Option<u64> {
    std::fs::symlink_metadata(path)
        .ok()
        .and_then(|found| neati_platform::modified_seconds(&found))
}
