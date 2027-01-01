//! Claude Code's installed versions (#635).
//!
//! Its installer keeps every version as one program file in
//! `~/.local/share/claude/versions`, and `~/.local/bin/claude` links to the one
//! in use. Only that exact layout is understood: anything else in the folder,
//! or a command that does not lead into it, makes every version `Unknown`.

use std::path::{Path, PathBuf};

use neati_core::domain::identity::ReviewedFileIdentity;
use neati_platform::open_files::{OpenFileProbe, OpenFileState};

use crate::large_files::identity_from_path;
use crate::models::ClaudeVersionUse;

/// `2.1.346`, in the order versions count.
type Number = [u32; 3];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Installed {
    pub version: String,
    pub path: PathBuf,
    pub identity: ReviewedFileIdentity,
    pub used_by: ClaudeVersionUse,
}

/// Every version here with the reason it stays, newest first. Empty when the
/// installer's folder is not there.
pub fn installed(home: &Path, open_files: &dyn OpenFileProbe) -> Vec<Installed> {
    let Some(folder) = versions_folder(home) else {
        return Vec::new();
    };
    let Ok(entries) = std::fs::read_dir(&folder) else {
        return Vec::new();
    };
    let mut understood = true;
    let mut found = Vec::new();
    for entry in entries {
        let Ok(entry) = entry else {
            understood = false;
            continue;
        };
        let name = entry.file_name();
        if name == ".DS_Store" {
            continue;
        }
        match program(&name.to_string_lossy(), entry.path()) {
            Some(version) => found.push(version),
            None => understood = false,
        }
    }
    found.sort_by_key(|(number, _)| std::cmp::Reverse(*number));
    let current = current_version(home, &folder)
        .filter(|current| found.iter().any(|(_, one)| one.version == *current));
    found
        .into_iter()
        .enumerate()
        .map(|(at, (_, mut one))| {
            one.used_by = match &current {
                Some(current) if *current == one.version => ClaudeVersionUse::Current,
                _ if at == 0 => ClaudeVersionUse::Newest,
                Some(_) if understood => match open_files.observe(&one.path) {
                    OpenFileState::Idle => ClaudeVersionUse::Free,
                    OpenFileState::InUse => ClaudeVersionUse::Running,
                    OpenFileState::Unknown => ClaudeVersionUse::Unknown,
                },
                _ => ClaudeVersionUse::Unknown,
            };
            one
        })
        .collect()
}

/// The installer's folder, when every step below the home folder is a real
/// folder. A linked one can be shared with another place.
fn versions_folder(home: &Path) -> Option<PathBuf> {
    let mut folder = home.to_path_buf();
    for step in [".local", "share", "claude", "versions"] {
        folder.push(step);
        if !std::fs::symlink_metadata(&folder).is_ok_and(|found| found.is_dir()) {
            return None;
        }
    }
    Some(folder)
}

fn number(name: &str) -> Option<Number> {
    let mut parts = name.split('.').map(|part| {
        let plain = part.bytes().all(|byte| byte.is_ascii_digit())
            && (part == "0" || !part.starts_with('0'));
        plain.then(|| part.parse().ok()).flatten()
    });
    let number = [parts.next()??, parts.next()??, parts.next()??];
    parts.next().is_none().then_some(number)
}

/// One version as the installer writes it: a plain program file with no other
/// name. A second name means that its bytes would not come back.
fn program(name: &str, path: PathBuf) -> Option<(Number, Installed)> {
    let number = number(name)?;
    let found = std::fs::symlink_metadata(&path).ok()?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if found.nlink() != 1 || found.mode() & 0o100 == 0 {
            return None;
        }
    }
    if !found.is_file() {
        return None;
    }
    Some((
        number,
        Installed {
            version: name.to_string(),
            identity: identity_from_path(&path)?,
            path,
            used_by: ClaudeVersionUse::Unknown,
        },
    ))
}

/// The version the `claude` command starts, when it is a link into `folder`.
fn current_version(home: &Path, folder: &Path) -> Option<String> {
    let command = home.join(".local/bin/claude");
    let target = std::fs::read_link(&command).ok()?;
    let target = command.parent()?.join(target);
    let (parent, name) = (target.parent()?, target.file_name()?);
    (std::fs::canonicalize(parent).ok()? == std::fs::canonicalize(folder).ok()?)
        .then(|| name.to_string_lossy().into_owned())
}

#[cfg(all(test, unix))]
#[path = "claude_code_tests.rs"]
mod tests;
