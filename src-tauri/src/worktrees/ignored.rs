//! Files Git ignores and removes with a worktree without a word.
//!
//! `git worktree remove` refuses untracked files but not ignored ones, so a
//! local `.env` goes with the checkout. What a build or an install makes again
//! is no loss, and neither is a copy of a file that stays. Everything else is
//! named before anyone agrees to a removal, also when it lies in a folder with
//! a build folder's name.

use crate::developer_artifacts::by_hand::{self, ByHand};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};

/// A copy larger than this is not compared; it counts as only here.
const MAX_COMPARED_BYTES: u64 = 1024 * 1024;
/// Files of one named folder that count towards its print.
const MOST_PRINTED: usize = 200_000;

/// What would be lost with a worktree, by its path in the checkout. A folder
/// ends in `/`. The number changes with the names, sizes and times in it.
pub(crate) type OnlyHere = BTreeMap<String, u64>;

/// What `git status --porcelain=v1 -z --ignored=matching` says.
pub(super) enum Status {
    /// Modified or untracked files.
    Changed,
    /// Nothing but ignored entries, by their paths in the checkout.
    Ignored(Vec<String>),
}

pub(super) fn parse(status: &[u8]) -> Status {
    let mut ignored = Vec::new();
    for entry in status.split(|byte| *byte == 0).filter(|e| !e.is_empty()) {
        match entry.strip_prefix(b"!! ") {
            Some(path) => ignored.push(String::from_utf8_lossy(path).into_owned()),
            None => return Status::Changed,
        }
    }
    Status::Ignored(ignored)
}

/// The ignored entries of `worktree` that would be lost with it.
pub(super) fn only_here(repository: &Path, worktree: &Path, ignored: &[String]) -> OnlyHere {
    let listed = Listed::new(ignored);
    let mut lost = Vec::new();
    let mut build_folders = BTreeSet::new();
    let mut sources = HashMap::new();
    for entry in ignored {
        if by_hand::is_made_by_a_tool(entry) {
            match by_hand::among_packages(worktree, entry) {
                ByHand::Named(clones) => {
                    lost.extend(clones.into_iter().map(|clone| format!("{entry}{clone}")));
                }
                ByHand::Unclear => lost.push(entry.clone()),
            }
            continue;
        }
        // A folder of sources can have a build folder's name. What Git ignores
        // in one was singled out, so it speaks for itself.
        let build_folder = by_hand::build_folders(entry).find(|folder| {
            !*sources
                .entry(*folder)
                .or_insert_with(|| listed.leaves_sources_in(worktree, folder))
        });
        match build_folder {
            Some(folder) => {
                build_folders.insert(folder);
            }
            None => lost.push(entry.clone()),
        }
    }
    for folder in build_folders {
        if worktree.join(folder).is_symlink() {
            continue;
        }
        match by_hand::in_build_folder(&worktree.join(folder)) {
            ByHand::Unclear => lost.push(format!("{folder}/")),
            ByHand::Named(names) => lost.extend(
                names
                    .into_iter()
                    .map(|name| format!("{folder}/{name}"))
                    // Git keeps what it does not ignore.
                    .filter(|name| listed.covers(name))
                    .filter(|name| !is_a_copy(worktree, folder, name)),
            ),
        }
    }
    lost.into_iter()
        .filter(|entry| {
            let name = entry.trim_end_matches('/');
            !worktree.join(name).is_symlink()
                && !same_file(&repository.join(name), &worktree.join(name))
        })
        .map(|entry| {
            let print = print_of(&worktree.join(entry.trim_end_matches('/')));
            (entry, print)
        })
        .collect()
}

/// Whether everything in `now` was agreed to, and is as it was then.
pub(super) fn was_agreed_to(now: &OnlyHere, agreed: &OnlyHere) -> bool {
    now.iter()
        .all(|(name, print)| agreed.get(name) == Some(print))
}

/// The ignored entries of a checkout, as Git lists them.
struct Listed<'a> {
    entries: &'a [String],
    names: HashSet<&'a str>,
}

impl<'a> Listed<'a> {
    fn new(entries: &'a [String]) -> Self {
        Self {
            entries,
            names: entries
                .iter()
                .map(|entry| entry.trim_end_matches('/'))
                .collect(),
        }
    }

    /// Whether `name` is ignored itself, lies in an ignored folder or, as a
    /// folder, holds something that is ignored.
    fn covers(&self, name: &str) -> bool {
        let path = name.trim_end_matches('/');
        let mut ends = path.match_indices('/').map(|(end, _)| end);
        self.names.contains(path)
            || ends.any(|end| self.names.contains(&path[..end]))
            || (name.ends_with('/') && self.entries.iter().any(|entry| entry.starts_with(name)))
    }

    /// Whether Git keeps anything in `folder` but the file that makes it keep
    /// the folder.
    fn leaves_sources_in(&self, worktree: &Path, folder: &str) -> bool {
        !self.covers(folder)
            && fs::read_dir(worktree.join(folder))
                .into_iter()
                .flatten()
                .flatten()
                .map(|entry| entry.file_name().to_string_lossy().into_owned())
                .filter(|name| {
                    !matches!(
                        name.as_str(),
                        ".gitkeep" | ".keep" | ".gitignore" | ".DS_Store"
                    )
                })
                .any(|name| !self.names.contains(format!("{folder}/{name}").as_str()))
    }
}

/// Builds copy files such as a `README.md` from the project around them, where
/// Git has them or they are named themselves.
fn is_a_copy(worktree: &Path, folder: &str, name: &str) -> bool {
    let project = match folder.rsplit_once('/') {
        Some((project, _)) => worktree.join(project),
        None => worktree.to_path_buf(),
    };
    let inside = &name[folder.len() + 1..];
    ["", "public", "static", "src"]
        .iter()
        .any(|source| same_file(&project.join(source).join(inside), &worktree.join(name)))
}

fn same_file(kept: &Path, copy: &Path) -> bool {
    use neati_platform::file_ops::read_regular;
    let same_size = match (fs::metadata(kept), fs::metadata(copy)) {
        (Ok(kept), Ok(copy)) => kept.is_file() && copy.is_file() && kept.len() == copy.len(),
        _ => false,
    };
    same_size
        && matches!(
            (read_regular(kept, MAX_COMPARED_BYTES), read_regular(copy, MAX_COMPARED_BYTES)),
            (Ok(kept), Ok(copy)) if kept == copy
        )
}

fn print_of(path: &Path) -> u64 {
    print_within(path, MOST_PRINTED)
}

fn print_within(path: &Path, mut left: usize) -> u64 {
    let mut hasher = DefaultHasher::new();
    let mut open = vec![path.to_path_buf()];
    while let Some(path) = open.pop() {
        let Ok(metadata) = fs::symlink_metadata(&path) else {
            continue;
        };
        if !metadata.is_dir() {
            path.hash(&mut hasher);
            metadata.len().hash(&mut hasher);
            metadata.modified().ok().hash(&mut hasher);
            continue;
        }
        let mut inside: Vec<PathBuf> = fs::read_dir(&path)
            .into_iter()
            .flatten()
            .flatten()
            // Finder writes this one when somebody only looks.
            .filter(|entry| entry.file_name() != ".DS_Store")
            .map(|entry| entry.path())
            .take(left + 1)
            .collect();
        if inside.len() > left {
            // Too many to look at each. What comes or goes in the folder still
            // changes its own time.
            left = 0;
            path.hash(&mut hasher);
            metadata.modified().ok().hash(&mut hasher);
            continue;
        }
        left -= inside.len();
        inside.sort();
        open.extend(inside);
    }
    hasher.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_print_follows_names_sizes_and_times() {
        let temp = tempfile::tempdir().unwrap();
        let notes = temp.path().join("notes");
        fs::create_dir_all(notes.join("old")).unwrap();
        fs::write(notes.join("old/a.md"), "1").unwrap();
        let before = print_of(&notes);
        fs::write(notes.join(".DS_Store"), "Finder").unwrap();
        assert_eq!(print_of(&notes), before);
        fs::write(notes.join("old/a.md"), "12").unwrap();
        let longer = print_of(&notes);
        assert_ne!(longer, before);
        fs::write(notes.join("b.md"), "").unwrap();
        assert_ne!(print_of(&notes), longer);
    }

    #[test]
    fn a_folder_with_too_many_files_still_tells_of_a_new_one() {
        let temp = tempfile::tempdir().unwrap();
        let notes = temp.path().join("notes");
        fs::create_dir_all(notes.join("large")).unwrap();
        for name in ["a.md", "large/1", "large/2", "large/3"] {
            fs::write(notes.join(name), "1").unwrap();
        }
        let old = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_000);
        let large = fs::File::open(notes.join("large")).unwrap();
        large.set_modified(old).unwrap();
        // Room for `a.md` and `large`, and for two of the three in it.
        let print = || print_within(&notes, 4);
        let before = print();
        assert_eq!(print(), before);
        fs::write(notes.join("large/4"), "only here").unwrap();
        assert_ne!(print(), before);
        large.set_modified(old).unwrap();
        assert_eq!(print(), before);
        // The files beside it count as before.
        fs::write(notes.join("a.md"), "12").unwrap();
        assert_ne!(print(), before);
    }
}
