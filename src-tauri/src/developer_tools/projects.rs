//! Which Rust versions the projects in the saved folders ask for (#614).
//!
//! "No project asks for it" is true only after every folder was read and every
//! toolchain file understood. Anything less is no answer, and a toolchain that
//! something may ask for stays.

use std::collections::BTreeSet;
use std::io;
use std::path::{Path, PathBuf};

use super::rustup::{asked_for_in, Asks};
use crate::developer_artifacts::by_hand::is_made_by_a_tool;

/// Folders looked into before the saved ones count as too large to check.
pub const MOST_FOLDERS: usize = 50_000;

/// More folders only a tool writes, and nobody builds Rust in.
const TOOL_FOLDERS: &[&str] = &[
    ".git",
    ".hg",
    ".svn",
    ".jj",
    ".gradle",
    ".build",
    ".terraform",
];

/// What was found out about the saved folders.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Asked {
    /// A folder, and the toolchain its file names.
    pub toolchains: Vec<(PathBuf, String)>,
    /// Every folder was read, and every file understood.
    pub complete: bool,
}

/// Looks through `saved` and everything below it, `most` folders at most.
pub fn asked_for_below(saved: &[PathBuf], most: usize) -> Asked {
    let mut asked = Asked {
        toolchains: Vec::new(),
        complete: true,
    };
    let mut waiting = outermost(saved);
    let mut looked = 0;
    while let Some(folder) = waiting.pop() {
        looked += 1;
        if looked > most {
            asked.complete = false;
            break;
        }
        match asked_for_in(&folder) {
            Asks::For(channel) => asked.toolchains.push((folder.clone(), channel)),
            Asks::Unclear => asked.complete = false,
            Asks::Nothing => {}
        }
        match subfolders(&folder) {
            Ok(inside) => waiting.extend(inside),
            // It is locked, or on a disk that is not connected.
            Err(_) => asked.complete = false,
        }
    }
    asked
}

/// `folders` without those another one already contains.
fn outermost(folders: &[PathBuf]) -> Vec<PathBuf> {
    let sorted: BTreeSet<&PathBuf> = folders.iter().collect();
    let mut kept: Vec<PathBuf> = Vec::new();
    for folder in sorted {
        if !kept.iter().any(|other| folder.starts_with(other)) {
            kept.push(folder.clone());
        }
    }
    kept
}

/// The real folders in `folder`, hidden ones too: agents keep checkouts there.
fn subfolders(folder: &Path) -> io::Result<Vec<PathBuf>> {
    let mut inside = Vec::new();
    for entry in std::fs::read_dir(folder)? {
        let entry = entry?;
        if entry.file_type()?.is_dir() && !is_written_by_a_tool(&entry.path()) {
            inside.push(entry.path());
        }
    }
    Ok(inside)
}

fn is_written_by_a_tool(folder: &Path) -> bool {
    let Some(name) = folder.file_name().map(|name| name.to_string_lossy()) else {
        return false;
    };
    let holds = |file: &str| {
        std::fs::symlink_metadata(folder.join(file)).is_ok_and(|found| found.is_file())
    };
    TOOL_FOLDERS.contains(&&*name)
        || is_made_by_a_tool(&name)
        // Cargo and others mark what they write, whatever it is called.
        || holds("CACHEDIR.TAG")
        || holds("pyvenv.cfg")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    const FILE: &str = "rust-toolchain.toml";

    fn asks_for(folder: &Path, channel: &str) {
        fs::create_dir_all(folder).unwrap();
        fs::write(
            folder.join(FILE),
            format!("[toolchain]\nchannel = \"{channel}\""),
        )
        .unwrap();
    }

    #[test]
    fn a_project_is_found_however_deep_it_lies() {
        let home = tempfile::tempdir().unwrap();
        let code = home.path().join("code");
        let deep = code.join("work/client/shop/services/api/native");
        let checkout = code.join("work/client/shop/.claude/worktrees/new-design");
        asks_for(&deep, "1.95.0");
        asks_for(&checkout, "1.96.0");
        // A saved folder inside another one is not looked through twice.
        let asked = asked_for_below(&[code.clone(), code.join("work")], MOST_FOLDERS);
        let mut found = asked.toolchains;
        found.sort();
        assert_eq!(
            found,
            [(checkout, "1.96.0".into()), (deep, "1.95.0".into())]
        );
        assert!(asked.complete);
    }

    #[test]
    fn what_a_tool_wrote_asks_for_nothing() {
        let home = tempfile::tempdir().unwrap();
        for folder in ["node_modules/napi", ".git/modules/x"] {
            asks_for(&home.path().join(folder), "1.80.0");
        }
        asks_for(&home.path().join("target/package/app"), "1.80.0");
        fs::write(home.path().join("target/CACHEDIR.TAG"), "Signature").unwrap();
        let asked = asked_for_below(&[home.path().to_path_buf()], MOST_FOLDERS);
        assert_eq!(
            asked,
            Asked {
                toolchains: vec![],
                complete: true
            }
        );

        // A folder a person called the same is looked into.
        fs::remove_file(home.path().join("target/CACHEDIR.TAG")).unwrap();
        let asked = asked_for_below(&[home.path().to_path_buf()], MOST_FOLDERS);
        assert_eq!(asked.toolchains.len(), 1);
    }

    #[test]
    fn a_folder_that_was_not_read_leaves_the_answer_open() {
        let home = tempfile::tempdir().unwrap();
        let code = home.path().join("code");
        asks_for(&code.join("a"), "1.95.0");
        fs::create_dir_all(code.join("b/c")).unwrap();
        assert!(asked_for_below(std::slice::from_ref(&code), 4).complete);
        assert!(!asked_for_below(std::slice::from_ref(&code), 3).complete);

        // A disk that is not connected.
        let gone = home.path().join("Volumes/work");
        assert!(!asked_for_below(&[code.clone(), gone], MOST_FOLDERS).complete);

        fs::write(code.join("b").join(FILE), "[toolchain\nchannel = ").unwrap();
        let asked = asked_for_below(&[code], MOST_FOLDERS);
        assert!(!asked.complete);
        assert_eq!(asked.toolchains.len(), 1, "what was read still counts");
    }

    #[cfg(unix)]
    #[test]
    fn a_locked_folder_leaves_the_answer_open() {
        use std::os::unix::fs::PermissionsExt;
        let home = tempfile::tempdir().unwrap();
        let locked = home.path().join("client/locked");
        fs::create_dir_all(&locked).unwrap();
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();
        let asked = asked_for_below(&[home.path().to_path_buf()], MOST_FOLDERS);
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();
        assert!(!asked.complete);
    }
}
