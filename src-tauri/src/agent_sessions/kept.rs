//! neati's own copies of sessions a person chose to keep (#588).
//!
//! A copy is an ordinary verified bundle of one session, written by
//! [`super::bundle::write_bundle`] into a folder only this person can read.
//! The tool's file is not touched. A copy is named after the session and the
//! moment its file last changed, so keeping it again after more work writes a
//! second bundle instead of replacing the first.
//!
//! A copy counts as current only when it holds every file of the session as it
//! is now, the side files too: those can change while the session's own file
//! does not. A list compares names, sizes and dates. Before a deletion the copy
//! and the session are read in full.
//!
//! `index.json` beside the bundles holds what a list needs to name a copy
//! after the original is gone. It is a cache: an entry whose bundle is missing
//! is not listed, and a bundle nobody lists is left alone.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::models::{AgentSessionTool, KeptCopyState, KeptSession};

use super::bundle::{self, Manifest, ManifestFile};
use super::inventory::DiscoveredSession;
use super::{SessionCancel, SessionRoots};

pub const FOLDER: &str = "kept-sessions";
const INDEX: &str = "index.json";
const MAX_INDEX_BYTES: u64 = 8 * 1024 * 1024;
const MAX_COPIES: usize = 10_000;
/// Copies of one session whose own file did not change in between.
const MAX_AT_ONE_MOMENT: usize = 100;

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

/// Where a session is kept.
enum Place {
    /// This copy already holds it as it is.
    Holds(String),
    /// A new copy gets this name.
    New(String),
}

fn file_name(session: &DiscoveredSession, modified: u64, number: usize) -> String {
    let number = match number {
        1 => String::new(),
        _ => format!("-{number}"),
    };
    format!(
        "{}-{}-{modified}{number}.{}",
        session.tool.slug(),
        session.key,
        bundle::EXTENSION
    )
}

/// The files a copy lists, by path, when they are the files `session` has now,
/// each with its size. A session that could not be listed whole never matches.
fn same_files<'a>(
    manifest: &'a Manifest,
    session: &DiscoveredSession,
) -> Option<BTreeMap<&'a str, &'a ManifestFile>> {
    let [copied] = manifest.sessions.as_slice() else {
        return None;
    };
    let listed: BTreeMap<&str, &ManifestFile> = copied
        .files
        .iter()
        .map(|file| (file.path.as_str(), file))
        .collect();
    let same = session.whole
        && listed.len() == session.files.len()
        && session.files.iter().all(|file| {
            listed
                .get(file.relative.as_str())
                .is_some_and(|copy| copy.size == file.size)
        });
    same.then_some(listed)
}

/// Whether a copy should still hold `session` as it is now, by names, sizes
/// and dates.
fn looks_current(entry: &Entry, manifest: &Manifest, session: &DiscoveredSession) -> bool {
    // `kept_at` is from before the copy was made, so a later change shows.
    let as_copied = |path: &Path| {
        std::fs::symlink_metadata(path)
            .ok()
            .and_then(|found| neati_platform::modified_seconds(&found))
            .is_some_and(|modified| modified < entry.kept_at)
    };
    Some(entry.modified) == session.modified
        && same_files(manifest, session).is_some()
        && session
            .files
            .iter()
            .skip(1)
            .all(|file| as_copied(&file.path))
}

/// Whether a copy whose checksums were verified holds `session` exactly as it
/// is now. Reads every file of the session.
fn holds(
    manifest: &Manifest,
    session: &DiscoveredSession,
    cancel: &SessionCancel,
) -> Result<bool, String> {
    let Some(listed) = same_files(manifest, session) else {
        return Ok(false);
    };
    for file in &session.files {
        let copy = listed[file.relative.as_str()];
        let (size, sha256) = bundle::content_of(file, cancel)?;
        if size != copy.size || sha256 != copy.sha256 {
            return Ok(false);
        }
    }
    Ok(true)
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

    /// Whether `session` has a copy, and whether that copy is of every file as
    /// it is now. A list asks this for each session, so no content is read; a
    /// deletion asks [`Self::proven`].
    pub fn states(&self) -> impl Fn(&DiscoveredSession) -> Option<KeptCopyState> + '_ {
        let copies = self.present();
        move |session| {
            let mut state = None;
            for entry in copies.iter().filter(|entry| entry.key == session.key) {
                let manifest = self
                    .bundle_path(&entry.file)
                    .and_then(|path| bundle::read_manifest(&path).ok());
                match manifest {
                    Some(manifest) if looks_current(entry, &manifest, session) => {
                        return Some(KeptCopyState::Current)
                    }
                    Some(_) => state = Some(KeptCopyState::Older),
                    // A copy that does not open is none.
                    None => {}
                }
            }
            state
        }
    }

    /// The copy to name when a person is asked about deleting `session`, proven
    /// by reading it in full and comparing it with the session's files. A copy
    /// that cannot be read is none.
    pub fn proven(
        &self,
        session: &DiscoveredSession,
        cancel: &SessionCancel,
    ) -> Result<Option<(KeptCopyState, PathBuf)>, String> {
        let mut own: Vec<Entry> = self
            .present()
            .into_iter()
            .filter(|entry| entry.key == session.key)
            .collect();
        own.sort_by_key(|entry| std::cmp::Reverse(entry.kept_at));
        let mut older = None;
        for path in own.iter().filter_map(|entry| self.bundle_path(&entry.file)) {
            let may_be_current = bundle::read_manifest(&path)
                .is_ok_and(|manifest| same_files(&manifest, session).is_some());
            // Of the older ones, the newest that can be read is enough.
            if older.is_some() && !may_be_current {
                continue;
            }
            match bundle::read_bundle(&path, cancel) {
                Ok(copy) if holds(&copy.manifest, session, cancel)? => {
                    return Ok(Some((KeptCopyState::Current, path)))
                }
                Ok(_) => {
                    older.get_or_insert(path);
                }
                Err(error) if cancel.is_cancelled() => return Err(error),
                Err(_) => {}
            }
        }
        Ok(older.map(|path| (KeptCopyState::Older, path)))
    }

    /// Looks for a copy that holds `session` as it is now, among those of the
    /// same moment, or finds the name for a new one.
    fn place_for(
        &self,
        session: &DiscoveredSession,
        modified: u64,
        cancel: &SessionCancel,
    ) -> Result<Place, String> {
        let mut new = None;
        for number in 1..=MAX_AT_ONE_MOMENT {
            let file = file_name(session, modified, number);
            let Some(path) = self.bundle_path(&file) else {
                new.get_or_insert(file);
                break;
            };
            match bundle::read_bundle(&path, cancel) {
                Ok(copy) if holds(&copy.manifest, session, cancel)? => {
                    return Ok(Place::Holds(file))
                }
                // An earlier state of the side files. It stays.
                Ok(_) => {}
                Err(error) if cancel.is_cancelled() => return Err(error),
                // Not whole: a new copy takes its place.
                Err(_) => {
                    new.get_or_insert(file);
                }
            }
        }
        new.map(Place::New)
            .ok_or_else(|| "There are too many copies of this session.".to_string())
    }

    /// Whether the session a copy was made of is gone from the tool's folder.
    /// Only its own missing file says so: a list leaves out sessions that are
    /// there, and a folder that cannot be read is not an empty one.
    fn original_is_gone(&self, entry: &Entry, roots: &SessionRoots) -> bool {
        let manifest = self
            .bundle_path(&entry.file)
            .and_then(|path| bundle::read_manifest(&path).ok());
        let Some(file) = manifest
            .as_ref()
            .and_then(|manifest| manifest.sessions.first()?.main_file())
        else {
            return false;
        };
        let original = roots.tool_root(entry.tool).join(&file.path);
        std::fs::symlink_metadata(original)
            .is_err_and(|error| error.kind() == std::io::ErrorKind::NotFound)
    }

    /// Every copy, newest first. `sessions` are those a list found.
    pub fn list(&self, sessions: &[DiscoveredSession], roots: &SessionRoots) -> Vec<KeptSession> {
        let listed: BTreeSet<&str> = sessions.iter().map(|one| one.key.as_str()).collect();
        let mut copies: Vec<KeptSession> = self
            .present()
            .into_iter()
            .map(|entry| KeptSession {
                original_present: listed.contains(entry.key.as_str())
                    || !self.original_is_gone(&entry, roots),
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

    /// Writes a copy of `session`, or finds that one already holds it. Both
    /// are proven by reading the copy before it is listed.
    pub fn keep(
        &self,
        session: &DiscoveredSession,
        now: u64,
        neati_version: &str,
        cancel: &SessionCancel,
    ) -> Result<Kept, String> {
        if !session.whole {
            return Err(
                "It has files neati could not list, so a copy would not be whole.".to_string(),
            );
        }
        let modified = session
            .modified
            .ok_or_else(|| "The session file's date could not be read.".to_string())?;
        self.prepare_folder()?;
        let file = match self.place_for(session, modified, cancel)? {
            Place::Holds(file) => {
                restrict(&self.folder.join(&file), 0o600)?;
                self.record(session, &file, modified, now)?;
                return Ok(Kept::AlreadyCurrent);
            }
            Place::New(file) => file,
        };
        let destination = self.folder.join(&file);
        // Made and read back in a private folder that goes by itself, so only
        // a whole copy ever gets the name a list looks for.
        let making = tempfile::Builder::new()
            .prefix(".making-")
            .tempdir_in(&self.folder)
            .map_err(|error| format!("The copy could not be started: {error}"))?;
        let made = making.path().join(&file);
        // The copy never leaves this Mac or this person's account, so likely
        // secrets do not hold it back the way they hold back an export.
        let written =
            bundle::write_bundle(&[session.to_export()], &made, true, neati_version, cancel)?;
        restrict(&made, 0o600)?;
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
        let earlier = index.copies.iter().position(|entry| entry.file == file);
        let earlier = earlier.map(|at| index.copies.remove(at));
        if index.copies.len() >= MAX_COPIES {
            return Err("There are too many kept copies to list another one.".to_string());
        }
        index.copies.push(Entry {
            file: file.to_string(),
            key: session.key.clone(),
            tool: session.tool,
            session_id: session.session_id.clone(),
            // What was known once stays known.
            title: known(&session.title, earlier.as_ref().map(|entry| &entry.title)),
            cwd: known(&session.cwd, earlier.as_ref().map(|entry| &entry.cwd)),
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

fn known(now: &Option<String>, earlier: Option<&Option<String>>) -> Option<String> {
    now.clone().or_else(|| earlier.cloned().flatten())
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
