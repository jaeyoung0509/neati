//! neati's own copies of sessions a person chose to keep (#588).
//!
//! A copy is an ordinary verified bundle of one session, written by
//! [`super::bundle::write_bundle`] into a folder only this person can read.
//! The tool's file is not touched. A copy is named after the session and the
//! moment its file last changed, so keeping it again after more work writes a
//! second bundle instead of replacing the first.
//!
//! `index.json` beside the bundles holds what a list needs to name a copy
//! after the original is gone. It is a cache: an entry whose bundle is missing
//! is not listed, and a bundle nobody lists is left alone.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::models::{AgentSessionTool, KeptCopyState, KeptSession};

use super::bundle::{self, ExportSession};
use super::inventory::DiscoveredSession;
use super::SessionCancel;

pub const FOLDER: &str = "kept-sessions";
const INDEX: &str = "index.json";
const MAX_INDEX_BYTES: u64 = 8 * 1024 * 1024;
const MAX_COPIES: usize = 10_000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Entry {
    file: String,
    key: String,
    tool: AgentSessionTool,
    session_id: String,
    title: Option<String>,
    cwd: Option<String>,
    modified: u64,
    kept_at: u64,
    bytes: u64,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Index {
    copies: Vec<Entry>,
}

/// The kept copies in one folder.
#[derive(Debug, Clone)]
pub struct KeptCopies {
    folder: PathBuf,
}

/// What keeping one session did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kept {
    Written {
        bytes: u64,
    },
    /// A copy of the file as it is now already existed.
    AlreadyCurrent,
}

fn file_name(session: &DiscoveredSession, modified: u64) -> String {
    format!(
        "{}-{}-{modified}.{}",
        session.tool.slug(),
        session.key,
        bundle::EXTENSION
    )
}

impl KeptCopies {
    pub fn new(folder: PathBuf) -> Self {
        Self { folder }
    }

    pub fn folder(&self) -> &Path {
        &self.folder
    }

    fn index(&self) -> Index {
        let path = self.folder.join(INDEX);
        let readable = std::fs::symlink_metadata(&path)
            .is_ok_and(|metadata| metadata.is_file() && metadata.len() <= MAX_INDEX_BYTES);
        if !readable {
            return Index::default();
        }
        std::fs::read(&path)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    /// Entries whose bundle is really there.
    fn present(&self) -> Vec<Entry> {
        self.index()
            .copies
            .into_iter()
            .filter(|entry| self.bundle_path(&entry.file).is_some())
            .collect()
    }

    /// The bundle `file` names, when it is a plain name of a regular file in
    /// this folder.
    pub fn bundle_path(&self, file: &str) -> Option<PathBuf> {
        let plain = file.ends_with(bundle::EXTENSION)
            && file
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '.'))
            && !file.starts_with('.');
        let path = self.folder.join(file);
        (plain && std::fs::symlink_metadata(&path).is_ok_and(|metadata| metadata.is_file()))
            .then_some(path)
    }

    /// Whether `session` has a copy, and whether that copy is of the file as
    /// it is now.
    pub fn states(&self) -> impl Fn(&DiscoveredSession) -> Option<KeptCopyState> {
        let copies: Vec<(String, u64)> = self
            .present()
            .into_iter()
            .map(|entry| (entry.key, entry.modified))
            .collect();
        move |session| {
            let mut own = copies
                .iter()
                .filter(|(key, _)| *key == session.key)
                .map(|(_, modified)| Some(*modified))
                .peekable();
            own.peek()?;
            Some(if own.any(|modified| modified == session.modified) {
                KeptCopyState::Current
            } else {
                KeptCopyState::Older
            })
        }
    }

    /// Every copy, newest first.
    pub fn list(&self, sessions: &[DiscoveredSession]) -> Vec<KeptSession> {
        let mut copies: Vec<KeptSession> = self
            .present()
            .into_iter()
            .map(|entry| KeptSession {
                original_present: sessions.iter().any(|session| session.key == entry.key),
                id: entry.file,
                tool: entry.tool,
                title: entry.title,
                cwd: entry.cwd,
                last_activity_at: entry.modified,
                kept_at: entry.kept_at,
                bytes: entry.bytes,
            })
            .collect();
        copies.sort_by(|left, right| {
            right
                .kept_at
                .cmp(&left.kept_at)
                .then_with(|| left.id.cmp(&right.id))
        });
        copies
    }

    /// Writes a copy of `session` and reads it back before listing it.
    pub fn keep(
        &self,
        session: &DiscoveredSession,
        now: u64,
        neati_version: &str,
        cancel: &SessionCancel,
    ) -> Result<Kept, String> {
        let modified = session
            .modified
            .ok_or_else(|| "The session file's date could not be read.".to_string())?;
        self.prepare_folder()?;
        let file = file_name(session, modified);
        let destination = self.folder.join(&file);
        if self.bundle_path(&file).is_some() {
            if self.index().copies.iter().any(|entry| entry.file == file) {
                return Ok(Kept::AlreadyCurrent);
            }
            // An unlisted copy was never read back: neati stopped in between,
            // or the read failed. It counts only once it proves whole.
            match bundle::read_bundle(&destination, cancel) {
                Ok(_) => {
                    restrict(&destination, 0o600)?;
                    self.record(session, &file, modified, now)?;
                    return Ok(Kept::AlreadyCurrent);
                }
                Err(error) if cancel.is_cancelled() => return Err(error),
                // Not whole: the copy made below takes its place.
                Err(_) => {}
            }
        }
        // Made and read back in a private folder that goes by itself, so only
        // a whole copy ever gets the name a list looks for.
        let making = tempfile::Builder::new()
            .prefix(".making-")
            .tempdir_in(&self.folder)
            .map_err(|error| format!("The copy could not be started: {error}"))?;
        let made = making.path().join(&file);
        // The copy never leaves this Mac or this person's account, so likely
        // secrets do not hold it back the way they hold back an export.
        let written = bundle::write_bundle(
            &[ExportSession {
                tool: session.tool,
                session_id: session.session_id.clone(),
                original_cwd: session.cwd.clone(),
                files: session.files.clone(),
            }],
            &made,
            true,
            neati_version,
            cancel,
        )?;
        restrict(&made, 0o600)?;
        bundle::read_bundle(&made, cancel)
            .map_err(|error| format!("The copy could not be read back: {error}"))?;
        neati_platform::file_ops::atomic_replace(&made, &destination)
            .map_err(|error| format!("The copy could not be saved: {error}"))?;
        self.record(session, &file, modified, now)?;
        Ok(Kept::Written {
            bytes: written.archive_bytes,
        })
    }

    fn record(
        &self,
        session: &DiscoveredSession,
        file: &str,
        modified: u64,
        now: u64,
    ) -> Result<(), String> {
        let mut index = self.index();
        index.copies.retain(|entry| entry.file != file);
        if index.copies.len() >= MAX_COPIES {
            return Err("There are too many kept copies to list another one.".to_string());
        }
        index.copies.push(Entry {
            file: file.to_string(),
            key: session.key.clone(),
            tool: session.tool,
            session_id: session.session_id.clone(),
            title: session.title.clone(),
            cwd: session.cwd.clone(),
            modified,
            kept_at: now,
            bytes: std::fs::metadata(self.folder.join(file))
                .map(|metadata| metadata.len())
                .unwrap_or(0),
        });
        let bytes = serde_json::to_vec(&index).map_err(|error| error.to_string())?;
        let path = self.folder.join(INDEX);
        neati_platform::file_ops::atomic_write(&path, &bytes)
            .map_err(|error| format!("The list of kept copies could not be written: {error}"))?;
        restrict(&path, 0o600)
    }

    fn prepare_folder(&self) -> Result<(), String> {
        let parent = self
            .folder
            .parent()
            .ok_or_else(|| "neati's own folder is unknown.".to_string())?;
        std::fs::create_dir_all(parent)
            .map_err(|error| format!("neati's own folder could not be created: {error}"))?;
        match std::fs::symlink_metadata(&self.folder) {
            Ok(metadata) if metadata.is_dir() => {}
            Ok(_) => {
                return Err(
                    "The folder for kept copies is a link or a file. Nothing was written."
                        .to_string(),
                )
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                std::fs::create_dir(&self.folder).map_err(|error| {
                    format!("The folder for kept copies could not be created: {error}")
                })?;
            }
            Err(error) => {
                return Err(format!(
                    "The folder for kept copies could not be checked: {error}"
                ))
            }
        }
        restrict(&self.folder, 0o700)
    }
}

/// Only this person may read a copy: a transcript can hold anything.
fn restrict(path: &Path, mode: u32) -> Result<(), String> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode))
            .map_err(|error| format!("The copy could not be made private: {error}"))
    }
    #[cfg(not(unix))]
    {
        let _ = (path, mode);
        Ok(())
    }
}
